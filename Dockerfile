# syntax=docker/dockerfile:1
#
# Production image of Nexo: `cargo leptos build --release` in a builder
# stage, then only the server binary and the static site (JS/WASM/CSS) in a
# slim runtime running as a non-root user. Migrations are embedded in the
# binary at compile time (`sqlx::migrate!`) and applied at startup, so the
# runtime needs no `migrations/` directory.
#
#   docker build --build-arg GIT_SHA="$(git rev-parse --short HEAD)" \
#       -t "nexo:$(git rev-parse --short HEAD)" .
#
# GIT_SHA (default "dev") is the release: recorded as the OCI label
# org.opencontainers.image.revision and as NEXO_VERSION (printed by
# `nexo version` and in the startup log). Tag the image with the same value
# and keep previous tags for rollback (README, "Release y rollback").
#
# See README ("Producción con Docker") and docker-compose.prod.yml.

# Same toolchain as rust-toolchain.toml (bump both together).
ARG RUST_VERSION=1.100.1
ARG DEBIAN_RELEASE=trixie

# ---------------------------------------------------------------------------
# Builder
# ---------------------------------------------------------------------------
FROM rust:${RUST_VERSION}-slim-${DEBIAN_RELEASE} AS builder

# cargo-leptos, pinned: prebuilt static (musl) release binary, verified by
# its published SHA-256. cargo-leptos downloads the wasm-bindgen CLI
# matching Cargo.lock, wasm-opt and the Tailwind standalone CLI on first use.
ARG CARGO_LEPTOS_VERSION=0.3.11
ARG CARGO_LEPTOS_SHA256_X86_64=149b88535fd8f44321da0d667fecc445c15af35f62931b2091687445297cc9e0
ARG CARGO_LEPTOS_SHA256_AARCH64=834d34b7bc837ed4bfdc5a26428f7c7b249550a5aecd5e6220b76b702008ab12

RUN set -eux; \
    apt-get update; \
    apt-get install -y --no-install-recommends ca-certificates curl; \
    rm -rf /var/lib/apt/lists/*; \
    arch="$(uname -m)"; \
    case "$arch" in \
        x86_64) sha="$CARGO_LEPTOS_SHA256_X86_64" ;; \
        aarch64) sha="$CARGO_LEPTOS_SHA256_AARCH64" ;; \
        *) echo "unsupported architecture: $arch" >&2; exit 1 ;; \
    esac; \
    name="cargo-leptos-${arch}-unknown-linux-musl"; \
    curl -fsSL -o /tmp/cargo-leptos.tar.gz \
        "https://github.com/leptos-rs/cargo-leptos/releases/download/v${CARGO_LEPTOS_VERSION}/${name}.tar.gz"; \
    echo "${sha}  /tmp/cargo-leptos.tar.gz" | sha256sum -c -; \
    tar -xzf /tmp/cargo-leptos.tar.gz -C /tmp; \
    install -m 0755 "/tmp/${name}/cargo-leptos" /usr/local/cargo/bin/cargo-leptos; \
    rm -rf /tmp/cargo-leptos.tar.gz "/tmp/${name}"; \
    cargo leptos --version

WORKDIR /app

# The toolchain file first: the wasm32 target is installed for exactly that
# toolchain and cached independently of source changes.
COPY rust-toolchain.toml ./
RUN rustup target add wasm32-unknown-unknown && rustup show active-toolchain

# .gitignore keeps Tailwind's automatic source scan out of target/ (the
# cache mount below); without it the scan reads GBs and runs out of memory.
COPY .gitignore Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY public ./public
COPY style ./style

# Parallel rustc jobs per cargo (cargo-leptos builds server and WASM client
# at once). Unset = cargo's default (one per CPU). On a builder with little
# memory (e.g. 2 GiB) pass `--build-arg CARGO_BUILD_JOBS=1` to avoid OOM.
ARG CARGO_BUILD_JOBS=

# Cache mounts keep the registry, the cargo-leptos tool downloads and the
# incremental target dir across builds; the outputs are copied out of the
# cached target dir into /out.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/root/.cache \
    --mount=type=cache,target=/app/target \
    set -eux; \
    if [ -n "${CARGO_BUILD_JOBS}" ]; then export CARGO_BUILD_JOBS; else unset CARGO_BUILD_JOBS; fi; \
    cargo leptos build --release; \
    mkdir -p /out; \
    cp target/release/nexo /out/nexo; \
    cp -r target/site /out/site

# ---------------------------------------------------------------------------
# Runtime
# ---------------------------------------------------------------------------
FROM debian:${DEBIAN_RELEASE}-slim AS runtime

RUN set -eux; \
    groupadd --system --gid 10001 nexo; \
    useradd --system --uid 10001 --gid nexo --home-dir /app --shell /usr/sbin/nologin nexo

WORKDIR /app
COPY --from=builder --chown=root:root /out/nexo /app/nexo
COPY --from=builder --chown=root:root /out/site /app/site

# The release version. Declared in the runtime stage, after the build, so a
# new SHA only changes this metadata and never invalidates the build cache.
ARG GIT_SHA=dev
LABEL org.opencontainers.image.title="nexo" \
      org.opencontainers.image.revision="${GIT_SHA}"

# Leptos settings (the server reads them at startup) and Nexo's environment.
# DATABASE_URL has no default in prod: pass it at runtime (see compose).
ENV LEPTOS_OUTPUT_NAME=nexo \
    LEPTOS_SITE_ROOT=/app/site \
    LEPTOS_SITE_PKG_DIR=pkg \
    LEPTOS_SITE_ADDR=0.0.0.0:8080 \
    LEPTOS_ENV=PROD \
    NEXO_ENV=prod \
    NEXO_VERSION="${GIT_SHA}"

USER nexo:nexo
EXPOSE 8080
# `nexo healthcheck` GETs /healthz on LEPTOS_SITE_ADDR (no curl in this
# image) and fails unless the app answers 200, i.e. can query PostgreSQL.
# docker-compose.prod.yml repeats the same check.
HEALTHCHECK --interval=10s --timeout=5s --start-period=30s --retries=3 \
    CMD ["/app/nexo", "healthcheck"]
CMD ["/app/nexo"]

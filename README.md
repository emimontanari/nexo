# Nexo — Plataforma de RR.HH. en Rust

[![CI](https://github.com/emimontanari/nexo/actions/workflows/ci.yml/badge.svg)](https://github.com/emimontanari/nexo/actions/workflows/ci.yml)

MVP de una plataforma de recursos humanos **100% Rust**: Axum + Leptos (SSR + hidratación WASM) + SQLx sobre PostgreSQL + Tailwind CSS. Funcionalmente inspirada en el catálogo de módulos de Humand y visualmente en ithreexglobal.com/es.

> Backlog vivo de ideas y siguientes pasos: [ROADMAP.md](ROADMAP.md)

## Módulos

- Acceso con roles: admin (RR.HH.), líder y colaborador
- Legajo digital + organigrama
- Vacaciones y permisos con aprobaciones
- Control de asistencia (fichaje web) + turnos
- Comunicación interna: muro (posts, reacciones, comentarios) y noticias institucionales
- Cultura: reconocimientos entre pares con puntos canjeables y celebraciones
- Landing pública

## Requisitos

- Rust 1.100+ con el target `wasm32-unknown-unknown`
- Docker (para PostgreSQL)
- `cargo-leptos`

## Puesta en marcha

```bash
docker compose up -d db   # PostgreSQL en localhost:5433
cargo leptos serve        # http://127.0.0.1:3050
```

Alternativa manual del binario (sin watcher): `LEPTOS_SITE_ADDR=127.0.0.1:3050 ./target/debug/nexo`.

Las migraciones se aplican automáticamente al iniciar el servidor.

## Configuración

El servidor lee variables de entorno y las valida al arrancar ([`src/config.rs`](src/config.rs)): ante un valor inválido imprime `nexo: invalid configuration: <motivo>` y termina con código 1, sin conectarse a la base. El proceso no carga archivos `.env` por su cuenta: exportá las variables (por ejemplo `set -a; . ./.env; set +a`, con un `.env` local que git ignora) o pasalas desde el orquestador. Un valor vacío cuenta como no definido; un valor que no es UTF-8 válido es un error. Los números (tamaño del pool, prefijos CIDR) van solo en dígitos decimales (sin `+`).

| Variable               | Default                                                            | Descripción |
| ---------------------- | ------------------------------------------------------------------ | ----------- |
| `NEXO_ENV`             | `dev`                                                              | Entorno: `dev` o `prod`. |
| `DATABASE_URL`         | dev: `postgres://nexo:nexo@localhost:5433/nexo`; **prod: obligatoria** | URL de PostgreSQL (`postgres://` o `postgresql://`). |
| `NEXO_DB_POOL_SIZE`    | `8`                                                                | Conexiones máximas del pool (1–1000). |
| `NEXO_COOKIE_SECURE`   | dev: `false`; prod: `true`                                         | Atributo `Secure` de la cookie de sesión (`true`/`false`). Activalo si servís dev por HTTPS; en prod solo desactivalo si no hay HTTPS (el servidor lo advierte en el log). |
| `NEXO_TRUSTED_PROXIES` | vacío (ningún proxy)                                               | IPs/CIDRs separados por coma de los reverse proxies de confianza: idealmente las direcciones exactas (`172.18.0.1, 192.168.1.10`) o un CIDR estrecho que contenga solo proxies (`10.0.1.0/28`). Solo si el peer TCP es uno de ellos, el rate-limit de login toma la IP del cliente de `X-Forwarded-For` (la entrada no confiable más a la derecha; las de la izquierda las escribe el cliente y se ignoran). Sin esta variable `X-Forwarded-For` se ignora siempre. Un rango `/0` (`0.0.0.0/0`, `::/0`) se rechaza; un rango IPv4-mapeado (`::ffff:10.0.1.0/124`) equivale a su rango IPv4. |
| `NEXO_DEMO_PASSWORD`   | `nexo-demo123`                                                     | Contraseña de las cuentas demo (solo dev; se usa tal cual, sin recortar espacios). |

La dirección y el resto de los ajustes de Leptos se leen como siempre (`LEPTOS_SITE_ADDR`, `[package.metadata.leptos]` en `Cargo.toml`).

En `prod` el seed demo **nunca** corre (ni siquiera con la organización demo vacía) y la cookie de sesión sale con `Secure`. La cookie siempre lleva `HttpOnly`, `SameSite=Lax` y `Path=/`, también al borrarse en el logout. Detrás de un proxy, configurá `NEXO_TRUSTED_PROXIES`: si no, todos los clientes comparten la IP del proxy en el rate-limit de login.

> **No confíes en rangos amplios** (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fd00::/8`): cualquier host de ese rango que llegue al servidor sin pasar por el proxy (otro contenedor, otra máquina de la red) podría mandar un `X-Forwarded-For` falso y elegir con qué IP lo cuenta el rate-limit de login. Listá solo las direcciones de tus proxies, o el CIDR más chico que las contenga.

## Producción con Docker

El [`Dockerfile`](Dockerfile) es multi-stage: un builder con el toolchain de `rust-toolchain.toml` (1.100.1), el target `wasm32-unknown-unknown` y `cargo-leptos` fijado (0.3.11, binario oficial verificado por SHA-256; descarga wasm-bindgen, wasm-opt y el CLI de Tailwind) corre `cargo leptos build --release`; la imagen final (`debian:trixie-slim`, usuario sin privilegios `nexo`, uid 10001) solo lleva el binario y `target/site` (JS/WASM/CSS). Las migraciones van embebidas en el binario y se aplican al arrancar. La imagen fija `NEXO_ENV=prod`, `LEPTOS_SITE_ADDR=0.0.0.0:8080` y `LEPTOS_SITE_ROOT=/app/site`.

```bash
docker build -t nexo:local .
# Con poca memoria para el builder (p. ej. colima con 2 GiB), un job de rustc por cargo:
docker build --build-arg CARGO_BUILD_JOBS=1 -t nexo:local .
```

[`docker-compose.prod.yml`](docker-compose.prod.yml) levanta la app y PostgreSQL 17 (con healthcheck; la app espera a que la base esté sana; volumen con nombre `nexo_prod_pgdata`; la base no se publica en el host). El `docker-compose.yml` de desarrollo no cambia.

| Variable               | Default            | Descripción |
| ---------------------- | ------------------ | ----------- |
| `POSTGRES_PASSWORD`    | **obligatoria**    | Contraseña de PostgreSQL; compose arma con ella `DATABASE_URL`, así que tiene que ser segura para URL (por ejemplo `openssl rand -hex 32`). Sin ella compose no arranca. |
| `POSTGRES_USER`        | `nexo`             | Usuario de PostgreSQL. |
| `POSTGRES_DB`          | `nexo`             | Base de datos. |
| `NEXO_HTTP_BIND`       | `127.0.0.1`        | Dirección del host donde se publica la app (por defecto solo loopback: poné un reverse proxy con TLS adelante). |
| `NEXO_HTTP_PORT`       | `8080`             | Puerto del host. |
| `NEXO_COOKIE_SECURE`   | vacío → `true`     | Ver [Configuración](#configuración). Con `true`, el login solo funciona por HTTPS. |
| `NEXO_TRUSTED_PROXIES` | vacío → ninguno    | Ver [Configuración](#configuración). Si el proxy corre en el host y publica a `127.0.0.1:8080`, la app ve como peer el gateway de la red de compose (por ejemplo `172.18.0.1`): poné esa dirección exacta. |
| `NEXO_DB_POOL_SIZE`    | vacío → `8`        | Conexiones máximas del pool. |
| `NEXO_IMAGE`           | `nexo:local`       | Imagen de la app. |

```bash
export POSTGRES_PASSWORD="$(openssl rand -hex 32)"   # guardala en tu gestor de secretos
docker compose -f docker-compose.prod.yml up -d
docker compose -f docker-compose.prod.yml ps      # app y db "healthy"
curl -s http://127.0.0.1:8080/healthz              # "ok"
docker compose -f docker-compose.prod.yml logs app  # "demo seed skipped (NEXO_ENV=prod)"
```

### Healthcheck

`GET /healthz` responde `200` con el cuerpo `ok` solo si el servidor puede consultar PostgreSQL (`SELECT 1`, incluida la toma de una conexión del pool, con un límite de 2 s); si la base no responde, falla o tarda más, responde `503` con el cuerpo `unavailable`, sin detalles del error ni la URL de la base. Va fuera de las rutas de Leptos: no lee la sesión, no pasa por el rate-limit de login, no escribe en el log y lleva `Cache-Control: no-store`. Si exponés la app a internet, podés bloquear `/healthz` en el proxy: solo lo necesita el healthcheck.

La imagen no trae curl, así que el chequeo lo hace el propio binario: `nexo healthcheck` pide `/healthz` a la dirección en la que escucha el servidor (`LEPTOS_SITE_ADDR`; `0.0.0.0` se cambia por `127.0.0.1`) y termina con código 0 solo ante un `200` (con 1 y el motivo en stderr si no hay conexión, si no hay respuesta en 3 s o si el estado no es `200`). El `HEALTHCHECK` del `Dockerfile` y el de `docker-compose.prod.yml` lo corren cada 10 s (timeout 5 s, 3 reintentos, 30 s de gracia al arrancar para las migraciones): con la base caída la app pasa a `unhealthy` en unos 30 s, aunque el proceso siga vivo y el puerto abierto.

```bash
docker compose -f docker-compose.prod.yml exec app /app/nexo healthcheck && echo sano
```

En producción no hay usuarios demo: la base arranca solo con la organización demo vacía de la migración 0010. El deploy real (dokploy u otro) queda **fuera de este repositorio** y requiere autorización aparte; no publiques la imagen ni la expongas sin TLS y sin revisar la configuración anterior.

## Tests

```bash
docker compose up -d db
DATABASE_URL=postgres://nexo:nexo@localhost:5433/nexo cargo test --features ssr
```

Los tests de integración (`#[sqlx::test]`) crean bases aisladas por test.

### CI

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) corre en cada push y pull request: `cargo test --features ssr` contra un PostgreSQL 17 como service container, y un chequeo de compilación del cliente WASM (`cargo check --lib --no-default-features --features hydrate --target wasm32-unknown-unknown`). Un job de lint aplica `cargo fmt --all -- --check`, `cargo clippy --features ssr --all-targets -- -D warnings` y `cargo clippy --lib --no-default-features --features hydrate --target wasm32-unknown-unknown -- -D warnings`. El toolchain sale de `rust-toolchain.toml`.

## Usuarios demo (seed automático la primera vez, solo en `NEXO_ENV=dev`)

| Rol         | Email             | Contraseña   |
| ----------- | ----------------- | ------------ |
| Admin RRHH  | hr@nexo.dev       | nexo-demo123 |
| Líder       | lider@nexo.dev    | nexo-demo123 |
| Colaborador | colabora@nexo.dev | nexo-demo123 |

> Entorno de demo: usá tu propio seed y contraseñas fuertes antes de exponer cualquier instancia.

## Estructura

- `src/app.rs` — rutas y shell (Leptos)
- `src/auth.rs` — autenticación, sesiones y guard (`WithAuth`)
- `src/layout.rs` — chrome del panel (sidebar + topbar, móvil primero)
- `src/landing.rs` — landing pública (marketing, mobile-first)
- `src/comms.rs` — comunicación interna (muro + noticias + reacciones + comentarios)
- `src/culture.rs` — cultura (reconocimientos + canjes + celebraciones)
- `src/employees.rs` — legajo digital (CRUD admin + vista propia)
- `src/orgchart.rs` — organigrama (árbol con scoping por área)
- `src/leaves.rs` — vacaciones y permisos (saldos + aprobaciones)
- `src/attendance.rs` — asistencia (fichaje web) + turnos semanales
- `src/config.rs` — configuración por entorno (variables validadas al arrancar, proxies de confianza)
- `src/router.rs` — ensamblado del router de Axum (compartido con los tests HTTP)
- `src/health.rs` — `GET /healthz` (ping a PostgreSQL) y la sonda de `nexo healthcheck`
- `src/tenant.rs` — base multi-tenant (`organizations`; id fijo de la organización demo)
- `src/seed.rs` — seed idempotente (transaccional, serializado entre arranques concurrentes, solo en dev) de usuarios y datos dentro de la organización demo
- `migrations/` — SQL de PostgreSQL (SQLx), 0001–0010 (0010: `organizations` + `tenant_id` en cada tabla de datos)
- `odd/tasks/hr-nucleo-mvp.md` — documento de feature (ODD): specs S1–S8 y logbook completo

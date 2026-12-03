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

El servidor lee variables de entorno y las valida al arrancar ([`src/config.rs`](src/config.rs)): ante un valor inválido imprime `nexo: invalid configuration: <motivo>` y termina con código 1, sin conectarse a la base. El proceso no carga archivos `.env` por su cuenta: exportá las variables (por ejemplo `set -a; . ./.env; set +a`, con un `.env` local que git ignora) o pasalas desde el orquestador. Un valor vacío cuenta como no definido.

| Variable               | Default                                                            | Descripción |
| ---------------------- | ------------------------------------------------------------------ | ----------- |
| `NEXO_ENV`             | `dev`                                                              | Entorno: `dev` o `prod`. |
| `DATABASE_URL`         | dev: `postgres://nexo:nexo@localhost:5433/nexo`; **prod: obligatoria** | URL de PostgreSQL (`postgres://` o `postgresql://`). |
| `NEXO_DB_POOL_SIZE`    | `8`                                                                | Conexiones máximas del pool (1–1000). |
| `NEXO_COOKIE_SECURE`   | dev: `false`; prod: `true`                                         | Atributo `Secure` de la cookie de sesión (`true`/`false`). Activalo si servís dev por HTTPS; en prod solo desactivalo si no hay HTTPS (el servidor lo advierte en el log). |
| `NEXO_TRUSTED_PROXIES` | vacío (ningún proxy)                                               | IPs/CIDRs separados por coma (`10.0.0.0/8, 192.168.1.10`) de los reverse proxies de confianza. Solo si el peer TCP es uno de ellos, el rate-limit de login toma la IP del cliente de `X-Forwarded-For` (la entrada no confiable más a la derecha; las de la izquierda las escribe el cliente y se ignoran). Sin esta variable `X-Forwarded-For` se ignora siempre. |
| `NEXO_DEMO_PASSWORD`   | `nexo-demo123`                                                     | Contraseña de las cuentas demo (solo dev). |

La dirección y el resto de los ajustes de Leptos se leen como siempre (`LEPTOS_SITE_ADDR`, `[package.metadata.leptos]` en `Cargo.toml`).

En `prod` el seed demo **nunca** corre (ni siquiera con la organización demo vacía) y la cookie de sesión sale con `Secure`. La cookie siempre lleva `HttpOnly`, `SameSite=Lax` y `Path=/`, también al borrarse en el logout. Detrás de un proxy, configurá `NEXO_TRUSTED_PROXIES`: si no, todos los clientes comparten la IP del proxy en el rate-limit de login.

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
- `src/tenant.rs` — base multi-tenant (`organizations`; id fijo de la organización demo)
- `src/seed.rs` — seed idempotente (transaccional, serializado entre arranques concurrentes, solo en dev) de usuarios y datos dentro de la organización demo
- `migrations/` — SQL de PostgreSQL (SQLx), 0001–0010 (0010: `organizations` + `tenant_id` en cada tabla de datos)
- `odd/tasks/hr-nucleo-mvp.md` — documento de feature (ODD): specs S1–S8 y logbook completo

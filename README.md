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

## Tests

```bash
docker compose up -d db
DATABASE_URL=postgres://nexo:nexo@localhost:5433/nexo cargo test --features ssr
```

Los tests de integración (`#[sqlx::test]`) crean bases aisladas por test.

### CI

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) corre en cada push y pull request: `cargo test --features ssr` contra un PostgreSQL 17 como service container, y un chequeo de compilación del cliente WASM (`cargo check --lib --no-default-features --features hydrate --target wasm32-unknown-unknown`). Un job de lint aplica `cargo fmt --all -- --check`, `cargo clippy --features ssr --all-targets -- -D warnings` y `cargo clippy --lib --no-default-features --features hydrate --target wasm32-unknown-unknown -- -D warnings`. El toolchain sale de `rust-toolchain.toml`.

## Usuarios demo (seed automático la primera vez)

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
- `src/router.rs` — ensamblado del router de Axum (compartido con los tests HTTP)
- `src/tenant.rs` — base multi-tenant (`organizations`; id fijo de la organización demo)
- `src/seed.rs` — seed idempotente (transaccional) de usuarios y datos dentro de la organización demo
- `migrations/` — SQL de PostgreSQL (SQLx), 0001–0010 (0010: `organizations` + `tenant_id` en cada tabla de datos)
- `odd/tasks/hr-nucleo-mvp.md` — documento de feature (ODD): specs S1–S8 y logbook completo

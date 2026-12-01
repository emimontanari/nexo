# Nexo — Plataforma de RR.HH. en Rust

MVP de una plataforma de recursos humanos **100% Rust**: Axum + Leptos (SSR + hidratación WASM) + SQLx sobre PostgreSQL + Tailwind CSS. Funcionalmente inspirada en el catálogo de módulos de Humand y visualmente en ithreexglobal.com/es.

## Módulos del MVP (núcleo operativo)

- Acceso con roles: admin (RR.HH.), líder y colaborador
- Legajo digital + organigrama
- Vacaciones y permisos con aprobaciones
- Control de asistencia (fichaje web) + turnos
- Landing pública

## Requisitos

- Rust 1.100+ con el target `wasm32-unknown-unknown`
- Docker (para PostgreSQL)
- `cargo-leptos`

## Puesta en marcha

```bash
docker compose up -d db   # PostgreSQL en localhost:5433
cargo leptos serve        # http://127.0.0.1:3000
```

Las migraciones se aplican automáticamente al iniciar el servidor.

## Usuarios demo (seed automático la primera vez)

| Rol         | Email             | Contraseña   |
| ----------- | ----------------- | ------------ |
| Admin RRHH  | hr@nexo.dev       | nexo-demo123 |
| Líder       | lider@nexo.dev    | nexo-demo123 |
| Colaborador | colabora@nexo.dev | nexo-demo123 |

> Entorno de demo: usá tu propio seed y contraseñas fuertes antes de exponer cualquier instancia.

## Estructura

- `src/app.rs` — rutas y shell (Leptos)
- `src/pages/` — vistas por módulo
- `src/server/` — server functions, autenticación y seed
- `migrations/` — SQL de PostgreSQL (SQLx)
- `odd/tasks/hr-nucleo-mvp.md` — documento de feature (ODD)

# Nexo — Plataforma SaaS: CI + multi-tenant + hardening + deploy-ready

Objective: llevar Nexo de demo local a una plataforma multi-empresa lista para producción: CI, aislamiento por tenant, sesiones endurecidas, configuración por entorno y contenedor. Cierra issues #6 (CI/contenedor) y #2 (hardening).
Branch: `feat/plataforma-saas` (base: main @ a4cdf06). Delivery: work-unit commits por tarea; push/PR/deploy son decisión del usuario. Test runner: `docker compose up -d db && DATABASE_URL=postgres://nexo:nexo@localhost:5433/nexo cargo test --features ssr`.

## Specs

S1 — CI. GitHub Actions en cada push y PR: PostgreSQL como service container, `cargo test --features ssr`, `cargo clippy` y `cargo fmt --check` (los gates de lint solo si pasan sobre el código actual; si no, se reporta y se difiere), más chequeo de compilación del cliente WASM (`hydrate`).

S2 — Multi-tenant SaaS (decisión L2). Tabla `organizations`; `tenant_id` (FK) en todas las tablas de datos; el tenant de cada request sale del usuario de la sesión (un usuario pertenece a una sola empresa, decisión L3); todas las server fns filtran y escriben con ese tenant; tests de aislamiento: un usuario de la empresa A no lee ni modifica datos de la empresa B; seed demo dentro de una organización.

S3 — Hardening de sesiones (issue #2). Persistir hash del token de sesión (no plaintext); timing equalizado del login (verificar contra hash dummy si el email no existe); rate-limit en `/api/login`; purga de sesiones expiradas; test HTTP completo del flujo login/logout con cookies.

S4 — Guards pendientes (issue #2). Guard "ya resuelta" en `decide_leave` y `decide_redemption`; rechazo explícito (no silent-success) en `save_employee`/`deactivate_employee` con id inexistente; seed atómico (transacción); filtro de inactivos en el organigrama; bloqueo server-side de reacciones/comentarios sobre posts no visibles; aclarar la semántica de `require_any_role(&[])`.

S5 — Config por entorno. Variables de entorno validadas al arranque (DATABASE_URL obligatoria fuera de dev, tamaño del pool configurable), seed demo solo en dev, cookie de sesión `Secure` cuando corresponde (HTTPS).

S6 — Contenedor. Dockerfile multi-stage (cargo-leptos build release) y compose de producción (app + PostgreSQL). El deploy real en dokploy queda fuera: requiere autorización aparte.

Out of scope: refactor api/repo/ui por módulo, dashboard real de `/panel`, deploy en dokploy, subdominios por tenant, usuarios en varias empresas.

## Tasks

- T1 | S1 | delegado | hecho (ver L5) — CI con GitHub Actions (jobs test + wasm; gates de lint diferidos, ver L4). Risk: item 5.
- T1b | S1 | delegado | hecho (ver L7) — Limpieza mecánica fmt (74 hunks) + clippy (33 errores) y activar ambos gates en CI. Risk: none previsto (mecánico, cubierto por la suite).
- T2 | S2 | delegado | pendiente — Multi-tenant. Risk: items 1, 2.
- T3 | S3 | delegado | pendiente — Hardening de sesiones. Risk: item 2.
- T4 | S4 | delegado | pendiente — Guards pendientes. Risk: item 2.
- T5 | S5 | delegado | pendiente — Config por entorno. Risk: item 5.
- T6 | S6 | delegado | pendiente — Dockerfile + compose prod. Risk: item 5.

## Log

L1 — Pedido original (verbatim): "bueno que sigue desarrollar de este proyecto, en donde estamos, antes que nada podria verificar la arquitectura como esta diagramados ele sistema todo y en base a eso hacemos un analisis de como seguimos"
L2 — Decisiones del usuario (2026-12-02): próximo frente "Plataforma: CI + hardening + deploy (Recomendado)"; modelo "Multi-tenant SaaS".
L3 — Plan T1–T6 propuesto (tenant resuelto por usuario de sesión) y aprobado por el usuario: "vamos nomas".
L4 — T1 worker: ci.yml (postgres:17 service + `cargo test --features ssr`; wasm32 hydrate check). Local: wasm check pasa; actionlint limpio; `cargo fmt --check` falla (74 hunks/10 archivos); `cargo clippy -D warnings` falla (33 errores: 29 needless_question_mark, 2 bool::then, 1 type_complexity, 1 map().flatten()). Gates diferidos → T1b. Sin `query!` macros: la DB solo se necesita al ejecutar tests.
L5 — Spot check del padre: `cargo test --features ssr` contra postgres:17 temporal (5435; el 5433 local lo ocupa otro proyecto) → 39 passed, 0 failed. Nota de entorno: rustup de Homebrew no expone proxies; usar el bin del toolchain 1.100.1.
L6 — Commit T1 589bcf9; revisión nativa (risk+reliability) aprobada, lineage review-b47d56065d8eecb0. Advisory: R1-001 rust-cache por tag v2 no SHA; R3 sin verificación de conteo de tests; toolchain install sin args depende de rust-toolchain.toml (existe, 1.100.1); target add wasm redundante.
L7 — T1b worker: cargo fmt (74 hunks) + 33 clippy ssr + 2 clippy hydrate corregidos sin #[allow]; job `lint` en CI. Tests 39/39 antes y después.

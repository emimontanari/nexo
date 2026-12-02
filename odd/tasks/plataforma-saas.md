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
- T2a | S2 | delegado | hecho (ver L9) — Base multi-tenant: migración 0010 (organizations + tenant_id NOT NULL con backfill a la org demo), AuthUser.tenant_id desde la sesión, seed por org, todas las escrituras llevan tenant_id; suite verde. Risk: items 1, 2.
- T2b1 | S2 | delegado | hecho (ver L12) — Aislamiento employees + orgchart. Risk: item 2.
- T2b2 | S2 | delegado | hecho (ver L14) — Aislamiento leaves. Risk: item 2.
- T2b3 | S2 | delegado | hecho (ver L15) — Aislamiento attendance. Risk: item 2.
- T2b4 | S2 | delegado | hecho (ver L16) — Aislamiento comms. Risk: item 2.
- T2b5 | S2 | delegado | hecho (ver L17) — Aislamiento culture. Risk: item 2.
- T3 | S3 | delegado | hecho (ver L21) — Hardening de sesiones. Risk: item 2.
- T4 | S4 | delegado | pendiente — Guards pendientes (seed atómico ya hecho en T2a; sumar R3-001 de L18, la atomicidad de recognize de L17, y de L19: filtro de tenant en auth.rs:235 con test, y borrar/limitar a cfg(test) employees::ssr::list_departments y get). Risk: item 2.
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
L8 — Diseño T2 (padre): commits 589bcf9 (T1), f6ee6e6 (T1b, revisión nativa aprobada, lineage review-9a363e03d161c375; advisory R2-001..003: comentar cfg de parse_id, default_hire y guard visited en orgchart). Slice boundary: T1+T1b = 898 líneas (mayoría fmt mecánico). T2 se divide en T2a/T2b. Decisiones: users.email sigue único global (un usuario = una empresa, login por email); catálogos (departments, leave_types, shifts, company_values) pasan a ser por tenant; datos existentes se migran a una organización demo; aislamiento por filtro en la app + tests (RLS de Postgres queda como follow-up).
L9 — T2a worker: migración 0010 (organizations, demo org 6e65786f-0000-4000-8000-000000000001, tenant_id NOT NULL+FK en 15 tablas con backfill, unicidad por tenant en departments/leave_types/shifts/company_values), AuthUser.tenant_id, seed atómico en la org demo, todas las escrituras con tenant. RED 5 fallas → GREEN; suite 46/46 (spot check del padre 46/46). Pendiente para T2b: lecturas sin filtrar, UUIDs de escritura sin validar contra tenant, sin FKs compuestas, catálogos de org B en tests, comments/reactions toman el tenant del actor, employees.email global (filtra existencia entre tenants).
L10 — T2a commit 0951c07. Revisión nativa (risk+reliability+resilience, escalada item 1) aprobada, lineage review-f62a1b3f922a48c2; advisory R1-001..005, R3-001..003 (UUIDs sin validar → T2b; seed reaparece si se vacía la org demo / carrera de boots → T5). Verificador independiente: migración segura con datos (md5 idéntico), 15 tablas NOT NULL sin default, escrituras con tenant, tenant no influenciable por cliente, 46/46. S2 parcial (T2b).
L11 — Contrato T2b (padre): cada lectura filtra por tenant del actor; todo UUID recibido del cliente se valida contra el tenant, y uno ajeno se trata igual que inexistente (mismo error, sin escritura, sin filtrar existencia); los upserts no mueven filas entre tenants; tests A/B por server fn. Secuencial por módulo (un crate = una unidad de compilación; worktrees ~19G c/u descartados).
L12 — T2b1 worker: employees+orgchart filtrados por tenant; dept/manager/id ajenos = inexistentes; email cross-tenant → mismo error genérico. RED 5 fallas → GREEN 52/52 (spot check padre). Restan públicas sin scope: employees::ssr::list_departments (usada por comms.rs:79 → T2b4) y get (solo test culture).
L13 — T2b1 commit d15be6d; revisión nativa (risk+reliability, escalada item 2) aprobada, lineage review-d05d5e276e1c46b8. Advisory: R1-001 oráculo global de email (decisión L8, solo admins); R1-002 list_departments sin scope usada por comms → T2b4.
L14 — T2b2 worker: leaves filtrado por tenant (catálogo, saldos, cola, vista de equipo, historial); decide/create con ids ajenos = inexistentes; joins exigen tipo y empleado del mismo tenant. RED 5 → GREEN; suite 57/57 (spot check padre).
L15 — T2b2 commit 0d4be1c; revisión nativa aprobada sin hallazgos (lineage review-3df9eab7ec52719c). T2b3 worker: attendance filtrado por tenant (catálogo, estado, historial, roster, asignables); assign con empleado/turno ajeno = inexistente; upsert no pisa filas de otro tenant (R1-003). RED 4 → GREEN; suite 62/62 (spot check padre).
L16 — T2b3 commit 0313720; revisión nativa aprobada sin hallazgos (lineage review-404416525a7e9fc4). T2b4 worker: comms filtrado por tenant (feeds, comentarios, reacciones, catálogo de audiencia → list_departments_in_tenant, cierra R1-002); post ajeno = inexistente en reacciones/comentarios. RED 4 → GREEN; suite 67/67 (spot check padre). employees::ssr::list_departments queda sin callers.
L17 — T2b5 (worker de la sesión anterior; retomado por el padre el 2026-12-02): culture filtrado por tenant (catálogo de valores, feed, reconocibles, saldos, canjes); valor/empleado/canje ajeno = inexistente; joins exigen mismo tenant; decide_redemption con guard "ya resuelta". Spot check del padre: suite 72/72, fmt y clippy -D warnings limpios. Nota: recognize inserta el reconocimiento y el post del muro sin transacción (preexistente → T4). Con T2b5 queda S2 completo.
L18 — T2b5 commit 2420205; revisión nativa (risk+reliability, escalada item 2) aprobada, lineage review-4c96e39ebfcd2cb5. Advisory R3-001: decide_redemption_for hace check-then-act (SELECT status, luego UPDATE sin `status = 'pending'`); dos decisiones concurrentes pueden pisarse. Preexistente → T4 (UPDATE condicional + test). Slice boundary: 9 commits / ~4466 líneas desde origin/main; la forma de entrega (PR único vs encadenados) se decide al publicar.
L19 — Verificador independiente de S2 (HEAD cd78762): PASS en los 6 requisitos; suite 72/72; sondeo SQL: upsert de shift_assignments con clave de otro tenant escribe 0 filas. Sin bloqueantes. Gaps advisory: (1) medio: sin FKs compuestas (tenant_id, id), la DB acepta vínculos cruzados → follow-up fuera de este feature junto con RLS; (2) oráculo global de email (aceptado en L8); (3) auth.rs:235 lee el nombre del empleado sin filtro de tenant → T4; (4) employees::ssr::list_departments (sin callers) y get (solo tests) sin scope → T4; (5) R3-001 y recognize → T4. S2 cerrado.
L20 — Decisiones T3 (padre): token de sesión persistido como SHA-256 (el token tiene entropía alta, no hace falta argon2); la migración invalida las sesiones existentes (se regeneran con login); rate-limit en memoria del proceso, por email normalizado y por IP del peer, sin confiar en X-Forwarded-For (proxy de confianza → T5); purga de expiradas al crear sesión y al arrancar.
L21 — T3 worker: sessions.token_hash (SHA-256 BYTEA, migración 0011 invalida sesiones); login con verify dummy argon2 si el email no existe; rate-limit en memoria 5 fallos/email y 20 fallos/IP (/64 en IPv6) por ventana deslizante de 15 min, éxito libera cupo, IP vía ConnectInfo (sin XFF); purga de expiradas en login y al arrancar. Dependencia sha2 0.10 (ya en el lock vía sqlx). Test de migración 0010 en tenant.rs ajustado (aprobado por el padre): aplica 0010, verifica, luego >=11 y sessions == 0 con huellas md5 de las 15 tablas intactas. RED 6 → GREEN; suite 80/80 (spot check padre). Riesgos: timing sin test de medición; limiter por proceso (detrás de proxy todos comparten la IP → T5); rechazo por límite responde 500, no 429.

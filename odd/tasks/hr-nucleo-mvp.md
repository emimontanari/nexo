# Nexo — Plataforma de RR.HH. 100% Rust (MVP núcleo operativo)

Objective: MVP de una plataforma web de recursos humanos "Nexo", 100% Rust (Axum + Leptos SSR/hidratación + SQLx/PostgreSQL + Tailwind), funcionalmente inspirada en el catálogo de Humand (+35 mini apps, 8 categorías) y visualmente en ithreexglobal.com/es.
Branch: `feature/nexo-hr-mvp`. Delivery: work-unit commits (~400 líneas autoradas por unidad), estrategia `ask-on-risk` (preguntar cadena de PRs recién al publicar). Test runner: `cargo test` + `cargo check --features ssr` por unidad; smoke manual con `cargo leptos serve`.

## Specs

S1 — Base Leptos full-stack. Repo `nexo` sobre template start-axum reshapeado (SSR + hidratación, Axum, Tailwind). Compila y sirve con `cargo leptos serve`. PostgreSQL 17 vía `docker compose` (puerto host 5433), migraciones automáticas al iniciar (`sqlx::migrate!`), pool compartido vía contexto Leptos. UI en español, mobile-first, navegación lateral por módulos.
Checks: `cargo check --features ssr` sin errores; `docker compose up -d db` healthy; servidor inicia y `GET /` responde HTML.

S2 — Acceso (auth). Login con email corporativo + contraseña (hash argon2), sesión en tabla `sessions` + cookie httpOnly `nexo_session`, logout con expiración de la fila. Guard server-side: toda server fn protegida resuelve `current_user()` desde el pool; sin sesión válida → redirect a `/acceso`. Usuarios demo sembrados en startup (idempotente, documentados en README).
Checks: `cargo test` de hash/verify y sesión válida/expirada; login manual con usuario seed.

S3 — Roles y Permisos. Tres roles: `admin` (RR.HH.: gestiona legajos, usuarios, turnos, aprueba/rechaza), `líder` (aprueba permisos de su equipo, ve organigrama de su área, asigna turnos), `colaborador` (ve su legajo, solicita permisos, ficha). Enforcement server-side en cada server fn + navegación condicionada por rol.
Checks: tests de permisos por rol para: crear empleado (solo admin), aprobar solicitud (admin o líder del solicitante), fichar (cualquier usuario activo).

S4 — Legajo digital. Empleado: nombre, apellido, email, puesto, área, sede, manager (autorreferente), fecha de ingreso, estado (`activo`/`inactivo`), teléfono. CRUD para admin (crear/editar/desactivar, sin borrado físico), vista "Mi legajo" para el colaborador, listado con búsqueda por nombre/email. Seed demo: ~15 empleados, 5 áreas, estructura con managers.
Checks: tests CRUD + búsqueda; flujo manual lista/crea/edita.

S5 — Organigrama. Árbol por líneas de reporte derivado de `manager_id` del legajo (raíz: empleados sin manager). Vista jerárquica expandible (móvil: colapsable), nombre + puesto + área, filtro por área. Un ciclo de managers debe rechazarse al editar (validación).
Checks: test de construcción de árbol y de detección de ciclo; render manual.

S6 — Vacaciones y Permisos. Tipos: Vacaciones (descuenta saldo), Permiso especial, Enfermedad (no descuentan). Solicitud: tipo + rango de fechas + motivo. Saldo: entitlement del año (default 15, overridable) − días aprobados del año (días corridos). Flujo: pendiente → aprobada/rechazada por admin o líder del solicitante; quien aprueba no puede ser el propio solicitante. Historial propio + cola de aprobaciones del líder/admin + calendario mensual del equipo con ausencias aprobadas.
Checks: tests de saldo (15 − 3 = 12), validación de rango, regla de aprobación (auto-aprobación bloqueada, líder ajeno denegado); flujo manual completo.

S7 — Control de asistencia + Turnos. Fichaje web: botón "Fichar entrada"/"Fichar salida" registra eventos `in`/`out` con timestamp; estado del día visible; historial mensual propio; admin ve listado por empleado. Turnos: plantillas (Mañana 09-17, Tarde 14-22, Noche 22-06, Descanso) + asignación semanal por colaborador (admin/líder), vista semanal del equipo.
Checks: tests de fichaje (in→out válido, doble `in` rechazado) y de asignación de turnos (un turno por empleado por día); flujo manual.

S8 — Landing estilo IThreex. `/` pública: hero con promesa propia ("Todo tu equipo, conectado y gestionado en un solo lugar"), cards de las 8 categorías del catálogo, sección de stats, CTA a `/acceso`, footer. Español, Tailwind, azul-tech moderno, mobile-first.
Checks: render manual mobile + desktop; `/` responde sin sesión.

Out of scope MVP (crecimiento por capas): chat, muro/red social, streaming, firma electrónica, reconocimientos, marketplace, agentes IA, reconocimiento facial, apps nativas, nómina.

## Tasks

- T1 | S1 | inline | pendiente | — Scaffold: reshape del template, deps SQLx/argon2/axum-extra, compose+env, migraciones base, README.
- T2 | S2+S3 | inline | pendiente | — Migraciones (users/sessions/employees/departments), argon2, sessions, login/logout, guards, roles.
- T3 | S4 | inline | pendiente | — Legajo digital + seed demo idempotente.
- T4 | S5 | inline | pendiente | — Organigrama + validación de ciclo.
- T5 | S6 | inline | pendiente | — Vacaciones y permisos + aprobaciones.
- T6 | S7 | inline | pendiente | — Asistencia (fichaje) + turnos.
- T7 | S8 | inline | pendiente | — Landing estilo IThreex.
- T8 | S1-S8 | inline | pendiente | — Seam check: suite completa, smoke run, docs finales, cierre de feature.

## Log

- L1 (2026-12-01, usuario, verbatim): "Si, quiro, acer, una applicación de recurso humanos. 100% rust al estilo de https://www.ithreexglobal.com/es https://docs.google.com/presentation/d/1rJbishCH19H3YLDcnP9mLUGPoCRQQFM_cqeqFumFQ88/edit?usp=sharing" + adjunto "Humand & Grupo Intertron - Propuesta.pdf" (propuesta comercial de Humand a Grupo Intertron: US$6/usuario/mes, 60 usuarios).
- L2 (2026-12-01, usuario): eligió "Leptos full-stack" para el frontend y "Núcleo operativo" como alcance del MVP (preguntas interactivas).
- L3 (2026-12-01, evidencia): catálogo funcional del deck "Descripción de módulos" (58 slides, 8 categorías, +35 mini apps); estética de ithreexglobal.com/es (IAaaS: hero, cards azul-tech). Estrategia: backbone + módulos incrementales, nunca clon completo. Entorno: Rust 1.100.1 + wasm32, Docker corriendo, 2 CPUs/8GB. Nombre de trabajo "Nexo" (renombrable). Template start-axum clonado con placeholders sin procesar (corregidos en T1).
- L4 (2026-12-01, asunción marcada): UI, README y textos de producto en español (el usuario referencia explícitamente el sitio /es y el deck [ES]); código, identificadores y comentarios en inglés. Reversible si el usuario pide otro idioma.
- L5 (2026-12-01, evidencia técnica, verificada contra fuente local del registry): stack resuelto: leptos 0.8.23 / leptos_router 0.8.17 / leptos_axum 0.8.10 / sqlx 0.8.6 / argon2 0.5 / axum-extra 0.10. Gotchas encontrados y resueltos: (1) `sqlx::migrate!` requiere el feature "macros" (vive en `src/macros/mod.rs`, no basta "migrate"); features finales de sqlx: migrate+derive+macros+postgres+chrono+uuid+runtime-tokio. (2) El patrón de forms con server fns en leptos 0.8 es `ServerAction::<F>::new()` + `<ActionForm>` (no `Action::server`). (3) Cookies desde server fns: lectura `leptos_axum::extract::<CookieJar>()`, escritura `ResponseOptions::insert_header(SET_COOKIE, …)` (métodos directos, no update). (4) Redirect desde server fn: `leptos_axum::redirect(path)`. (5) El prelude trae Suspend (vía tachys), Children/ChildrenFn, ActionForm, ServerAction y Suspense. (6) `leptos_routes_with_context(&opts, routes, || provide_context(pool), || shell(...))` — orden confirmado contra projects/hexagonal-architecture. (7) cargo-leptos 0.3.11 instalado desde binario precompilado de GitHub (cargo install excedió 15 min en 2 CPUs).

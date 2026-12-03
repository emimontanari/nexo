# Nexo — Deploy readiness: healthcheck real, imagen versionada, backup y rollback

Objective: dejar la imagen y el compose de producción listos para un primer deploy seguro: detectar una app viva pero rota, poder volver a la versión anterior y poder restaurar la base. Sigue a `plataforma-saas` (mergeada en main @ 50c40dc).
Branch: `feat/deploy-readiness` (base: main @ 50c40dc). Delivery: work-unit commits por tarea; push/PR/deploy son decisión del usuario. Test runner: colima + `nexo-ci-pg` (5435), `export PATH="$HOME/.rustup/toolchains/1.100.1-aarch64-apple-darwin/bin:$PATH"`, `DATABASE_URL=postgres://nexo:nexo@localhost:5435/nexo cargo test --features ssr`. Docker build en colima 2 GiB: `--build-arg CARGO_BUILD_JOBS=1`.

## Specs

S1 — Healthcheck real. "Un healthcheck que consulte la base, no solo el puerto" (L1): endpoint HTTP que responde OK solo si la app puede consultar PostgreSQL y error si no; el healthcheck del compose de producción lo usa en lugar del connect TCP.

S2 — Imagen versionada. "Etiquetar la imagen con el SHA del commit en vez de `nexo:local`, así se puede volver a la versión anterior" (L1): el compose de producción usa una imagen con tag explícito; el SHA queda visible en la imagen; procedimiento de release y rollback documentado.

S3 — Backup y restore. "Un backup automático de Postgres y un restore probado" (L1): backups periódicos con retención, restore documentado y ejecutado al menos una vez contra un entorno descartable.

Out of scope: deploy real en dokploy (autorización aparte), `.env.example` (lo crea el usuario), FKs compuestas/RLS, saldo bajo concurrencia.

## Tasks

- T1 | S1 | delegado | hecho (ver L3-L4, L7) — Endpoint de salud con ping a la DB + healthcheck del compose. Risk: item 5.
- T2 | S2 | delegado | hecho (ver L5-L6) — Tag por SHA + procedimiento de release/rollback (+ advisory de L4). Risk: item 5.
- T3 | S3 | delegado | en curso — Backup periódico + restore probado. Risk: items 1, 5.

## Log

L1 — Pedido del usuario (2026-12-03): aprobó con "dale" la recomendación del padre, punto 2 verbatim: "Después, una tarea chica antes de deployar: Backup y rollback: dejar un backup automático de Postgres y un restore probado. Las migraciones se aplican solas al arrancar y no tienen vuelta atrás, así que sin backup un deploy malo te deja sin salida. Imagen versionada: etiquetarla con el SHA del commit en vez de `nexo:local`, así se puede volver a la versión anterior. Healthcheck real: que también consulte la base, para que dokploy detecte cuando la app está viva pero rota. `.env.example`: lo creás vos, que es lo único que me bloquea el harness."
L2 — Cadena plataforma-saas mergeada: #7–#14 en main con merge commits (main @ 50c40dc, contenido idéntico a feat/plataforma-saas). Causa de que Actions no corriera: el workflow nunca había estado en main.
L3 — T1 worker: `GET /healthz` (fuera de las rutas Leptos; `SELECT 1` con tope de 2 s → `200 ok` / `503 unavailable` sin detalles; sin sesión, rate-limit ni log) en src/health.rs; el healthcheck del compose prod y el HEALTHCHECK del Dockerfile usan `nexo healthcheck` (GET local a /healthz solo con std, exit 0 solo con 200; la imagen no tiene curl), interval 10s/timeout 5s/retries 3/start_period 30s. RED 5 → GREEN 5; suite 159/159 (spot check padre tras `colima restart` + `docker start nexo-ci-pg`), fmt y clippy limpios. Smoke en contenedor NO corrido: el dockerd de colima (2 GiB, sin swap) se cayó otra vez durante `docker build` aun con CARGO_BUILD_JOBS=1.
L4 — T1 commit 291dd9d; revisión nativa (resilience+reliability+readability, escalada item 5) aprobada, lineage review-14eefc07c901f470. Advisory → T2: /healthz usa el mismo pool que el tráfico (con pool saturado da 503 y un orquestador que reinicia unhealthy empeora la carga); el 503 no deja rastro de la causa en los logs (log por cambio de estado); PROBE_TIMEOUT es por operación, no un deadline total (comentario y README engañosos); test del timeout con números fijos; dispatch de `nexo healthcheck` en main sin test de proceso.
L5 — T2 worker: compose prod usa `${NEXO_IMAGE:-nexo}:${NEXO_TAG:?…}` (sin NEXO_TAG falla con el mensaje requerido); build local pasa NEXO_TAG como GIT_SHA. Dockerfile: ARG GIT_SHA=dev en runtime → label org.opencontainers.image.revision + ENV NEXO_VERSION; `nexo version` y log de arranque con la versión. README "Release y rollback" (tag = SHA, conservar tags, backup → deploy → /healthz → rollback = tag anterior + restore si hubo migración; migraciones solo hacia adelante). Advisory L4: log de /healthz solo al cambiar de estado, PROBE_TIMEOUT como deadline total, cotas de tests desde constantes, saturación del pool documentada. Dispatch de subcomandos testeado en proceso (test de proceso real requiere tests/cli.rs, fuera de superficie). Suite 165+5 (spot check padre).
L6 — T2 commit 9c35045; revisión nativa aprobada (lineage review-2fba09ebb3cb90da). Advisory: 5 s duplicado entre Dockerfile/compose/test; probe denso (extraer Deadline); Option<Exit> poco expresivo; HealthLog Relaxed = best-effort sin decirlo; tests de timing con márgenes ajustados (posible flakiness en CI). Decisión del usuario (2026-12-03): "Subir colima a 6 GiB (Recomendado)" → colima 6 GiB / 4 CPU.
L7 — Smoke en contenedor de T1+T2 (padre, HEAD 9c35045, colima 6 GiB): build 66 s; label revision = 9c35045, imagen ~41 MB; `nexo version` → "nexo 9c35045"; compose prod healthy, /healthz 200; con db detenida → 503 y contenedor unhealthy; db de nuevo arriba → healthy; logs: "demo seed skipped (NEXO_ENV=prod)", "nexo 9c35045 listening…", una línea "/healthz: unhealthy: …" y una "/healthz: healthy again" (solo transiciones, sin URL); down -v → 0 contenedores.

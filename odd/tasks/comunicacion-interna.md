# Nexo — Comunicación Interna: Muro + Noticias (capa social)

Objective: primera capa social de Nexo — un muro interno (red social ligera: posts, reacciones, comentarios) y un canal institucional de noticias, funcionalmente inspirado en el catálogo de Humand ("Red Social Interna" + "Noticias").
Branch: `feature/comunicacion-interna` (base: main @ ad53655). Delivery: work-unit commits + push al cierre bajo la política del usuario (ya eligió push directo a main para el núcleo; confirmar al cerrar). Test runner: `DATABASE_URL=postgres://nexo:nexo@localhost:5433/nexo cargo test --features ssr`.

## Specs

S1 — Muro (red social interna). Posts de texto de cualquier empleado activo; segmentación "toda la comunidad" (sin área) o dirigidos a un área específica (visibles solo para esa área; admin ve todo). Feed descendente; reacción única tipo toggle (una por empleado por post, UNIQUE en DB); comentarios de cualquier empleado activo. Marca de tiempo renderizada server-side (`to_char`, sin clock en wasm32).
Checks: tests — segmentación (empleado de área X no ve post de área Y; admin sí), reacción toggle (1 → 0 filas al repetir), comentario con cuerpo obligatorio, feed descendente.

S2 — Noticias (canal institucional). Solo admin publica; posts con título, posibilidad de fijar (pinned, aparecen primero); render diferenciado del muro (borde/marcado institucional). Misma vista de feed parametrizada por `kind`.
Checks: tests — publicar noticias exige admin; noticias fijadas primero; muro/noticias no se mezclan por kind.

S3 — Reglas transversales. Cuerpo no vacío y ≤ 2000 caracteres; autor debe tener legajo activo; reacciones y comentarios disponibles para ambos kinds; navegación con "Muro" (todos) y "Noticias" (todos leen, admin escribe).
Checks: smoke manual del padre — publicar como colaborador en el muro, reaccionar y comentar; noticia del admin con pin; segmentación vista desde dos roles.

Out of scope de esta capa: imágenes/videos adjuntos, encuestas, chat, live streaming, programación de publicaciones, notificaciones email/push, IA de tono (todo anotado como roadmap del catálogo).

## Tasks

- T1 | S1+S2+S3 | delegado | hecho (ver L4) | — Módulo de comunicación completo; 33/33 tests (5 checks de spec verbatim).
- T2 | S1-S3 | inline | hecho (ver L4) | — Seam del padre: suite, smoke en vivo con dos roles, README, cierre y publicación.

## Log

- L1 (2026-12-01, usuario): eligió "Solo próximo módulo — la capa de Comunicación Interna (muro + noticias)" como próximo paso del proyecto (pregunta interactiva tras el cierre y publicación del núcleo operativo).
- L2 (2026-12-01, evidencia del catálogo): deck "Descripción de módulos" — Muro: "Conecta a tus colaboradores en un mismo espacio… Publicaciones segmentadas, para llegar a toda la comunidad o a grupos específicos… Interacción medible". Noticias: "Comunicación institucional centralizada, en un espacio exclusivo… Contenido multimedia… Publicaciones programadas y notificadas" (programación/notificaciones quedan OUT de este MVP de capa; se anota como roadmap).
- L3 (2026-12-01, T1 delegado): implementado el módulo de comunicación (S1–S3): migración 0007 (posts por `kind` + comentarios + reacciones con PK (post, empleado)), `src/comms.rs` con feed compartido parametrizado por kind (noticias: fijadas primero), visibilidad comunidad + área propia con admin viendo todo, muro en `/panel/muro` para todos y noticias en `/panel/noticias` con composer admin (título/fijar/área), rutas y nav para todos los roles. TDD observado: RED 28✓/5✗ contra stubs `todo!()`; GREEN 33✓/0✗ (`cargo test --features ssr`); `cargo check --features ssr` limpio; `cargo leptos build` verde en ambos targets (2 warnings preexistentes de employees.rs, archivo no tocado). Gotchas: `ActionForm` no acepta atributos extra (el id del post viaja en un hidden input por form); el test de fijadas siembra la noticia fijada con `created_at` una hora ANTERIOR, así "fijadas primero" queda probado contra la recencia y no pasa de gratis.
- L4 (2026-12-01, seam del padre + CIERRE): suite re-ejecutada: 33 passed / 0 failed. Smoke en vivo OK (check S3): Ana postea en el muro (comunidad) → feed; reacción toggle 1→0 verificado en DB; comentario OK; Ana intenta noticia → "No tenés permisos para esta acción."; admin publica noticia fijada + noticia nueva → pin aparece primero (índices del HTML: pinned 7245 < nueva 8992); post dirigido a Tecnología invisible para Ana (Operaciones) y visible para admin (segmentación en vivo); /panel/muro y /panel/noticias → 200. Badge de audiencia aceptado (el card muestra el destinatario del post, no el dept del autor). Follow-up registrado: reacciones/comentarios por UUID sobre posts no visibles no se bloquean server-side (la UI gobierna; UUIDs inadivinables) — regla futura. README actualizado con el módulo. FEATURE CERRADA; publicación directa a main según el patrón establecido por el usuario.

# Nexo — Muro y shell según el artboard design/muro-humand/01-muro-desktop.html

Objective: implementar en la app real el artboard elegido del diseño `design/muro-humand/` (calco del layout del muro de Humand con identidad Nexo): shell con top bar de ancho completo y sidebar de 280 px, y la página Muro de dos columnas.
Branch: `feat/muro-humand` (base: main @ dce5259). Delivery: commits por tarea; push/PR son decisión del usuario. Test runner: colima + `nexo-ci-pg` (5435), `export PATH="$HOME/.rustup/toolchains/1.100.1-aarch64-apple-darwin/bin:$PATH"`, `DATABASE_URL=postgres://nexo:nexo@localhost:5435/nexo cargo test --features ssr`. Comprobar siempre en navegador real con recarga completa (L15–L17 de ui-foundation).

## Specs

S1 — Pedido del usuario (verbatim, L1): "Implement the design artboard design/muro-humand/01-muro-desktop.html … Use the artboard as the visual spec: map its parts to the project's existing components and styles, and do not copy the artboard HTML verbatim. Take colors, typography, spacing, radius and shadows from design/system.md, the project's token source."

S2 — Pedido previo (verbatim, L2): "utiliza gentle desing para dejarlo lo mas parecido posible a las imagenes entra a https://app.humand.co/feed playwith chequea lo quiero igual".

S3 — Shell (artboard 01, top bar y sidebar): top bar de 72 px a todo el ancho con hamburguesa, marca "N" + nombre de la organización, acciones a la derecha y avatar; sidebar de 280 px debajo de la top bar, filas de 48 px, radio 16, texto 16/600, ícono en x≈24 y rótulo en x=56, píldora activa con 16 px de margen, títulos de grupo legibles (contraste AA). Fondo de la página `canvas`, tarjetas `surface` con borde `line`, radio `card`, sin sombra.

S4 — Muro (artboard 01, contenido): columna central de 600 px y columna derecha de 400 px con 24 px entre columnas, primera tarjeta a 48 px de la top bar. Centro: banner colapsable de comunicados importantes, título "Muro" 32/600, compositor (avatar, audiencia, alcance, campo, botón Publicar de 46 px deshabilitado hasta que haya texto), tarjeta de publicaciones fijadas con contador y "Ver todas", posts con autor, fecha, cuerpo con "Ver más", reacciones y comentarios. Derecha: tarjeta Celebraciones (chips Todas/Cumpleaños/Aniversarios, pestañas de fecha, filas persona + tipo, pie con enlace) y tarjeta Accesos rápidos (círculos de 64 px).

S5 — Regla de alcance (decisión del padre, L3): solo se muestran controles que funcionan con datos y acciones reales de Nexo. Lo que el artboard muestra sin respaldo hoy (buscador global, campana de notificaciones, adjuntos/GIF/encuesta/programar en el compositor, botón de estadísticas del post) no se renderiza y queda como follow-up; no se agregan controles muertos.

## Tasks

- T1 | S1, S3 | delegado | hecho (ver L4) — Shell: top bar de ancho completo + sidebar con las medidas del artboard + ajuste de tokens (ink-subtle AA). Risk: item 3 (shell compartido por todas las páginas).
- T2 | S1, S4, S5 | delegado | hecho (ver L5) — Página Muro en dos columnas con datos reales. Risk: none previsto (UI sobre datos existentes; un server fn de lectura nuevo como mucho).
- T3 | S1-S5 | padre | en curso
- T4 | — | delegado | en curso — Cuelgue intermitente de tests de render de páginas, preexistente en main (L6). Risk: item 4 (concurrencia/async; posible request colgado en producción). — Chequeo en navegador lado a lado con el artboard, handoff "implemented".

## Log

L1 — Pedido del usuario (2026-12-04): implementar `design/muro-humand/01-muro-desktop.html` (texto citado en S1).
L2 — Pedido previo del usuario (texto citado en S2); diseño hecho con gentle-design: `design/muro-humand/` (01 desktop elegido, 02 mobile y 03 estados como alternativas/estados), `design/system.md` sincronizado desde `style/tailwind.css`.
L3 — Decisión del padre (S5): no se renderizan controles sin funcionalidad real; quedan como follow-ups (buscador, notificaciones, adjuntos, GIF, encuesta, programación, estadísticas de post).
L4 — T1 commit 400f3a2: top bar de 72 px a todo el ancho en ambos shells (marca como link al inicio, "Invitar personas" solo admin → /admin/usuarios, conmutador, "Iniciar jornada" → /panel/asistencia solo en la app, menú de avatar <details>; sin buscador/campana/ayuda por S5). Sidebar debajo, sticky en top-topbar, sin bloque de logo: 280 px, 16 px de margen, filas de 48 px, radio 16, 16/600, ícono en x=24 y rótulo en x=56, píldora activa brand-50 con texto slate-900 e ícono brand-600. Contenido sobre canvas. Contraste: títulos de grupo en ink-muted; --color-ink-subtle sin cambios (cambiarlo afectaría deshabilitados y placeholders en todo src/ui). Tests: 1 cambiado, 3 agregados. Spot check padre: el commit solo (worktree aparte) pasa 358 tests. Assess nativo: no due. Pendiente: confirmar en navegador que las clases nuevas de Tailwind generan CSS.
L5 — T2 commit 373241c: Muro en src/muro/ (MuroPage reexportado desde comms): columnas 600 + 24 + 400 desde xl, una columna de 600 debajo; banner de comunicados (noticias fijadas), "Muro" 32/600, compositor (audiencia, alcance con el server fn nuevo audience_reach, Publicar de 46 px deshabilitado mientras esté vacío, vía create_post), tarjeta de fijadas con "Ver todas", posts con "Ver más", reacción con aria-pressed y comentarios colapsables; columna derecha (<div role=complementary>) con Celebraciones (chips, pestañas de fecha con "(hoy)" desde muro_viewer, vacíos) y Accesos rápidos (por rol vía shell::items_for). Omitido por S5: engranaje, adjuntos/GIF/encuesta/programar, cuota, "Ver quiénes", estadísticas, kebab, reacciones extra. Resources para todo Suspense. RED 8 → GREEN 8. Revisión nativa (escalada item 2) aprobada, lineage review-0e306b44f155951f; advisory: "Ver todas" se colapsa al refrescar el feed, error de alcance se ve como "cargando", tipos de celebración como strings, saludo por nombre que mira '@'.
L6 — Hallazgo del padre: la suite cuelga de forma intermitente en tests de render de páginas del router (panel_urls_keep_their_auth_guard_and_role_navigation, suspense_pages_stream_their_data_for_hydration, …). Reproducido en origin/main dce5259 (1 de 6 corridas colgada, en worktree con target aparte y sin otras cargas) y en la rama (1 de 3). La CI pasó por suerte. Puede ser un request de SSR que nunca termina → T4.

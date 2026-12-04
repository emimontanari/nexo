# Nexo — Fase 0: sistema de UI y shell

Objective: construir los tokens, componentes y shells comunes que usan todas las pantallas nuevas o rehechas, siguiendo la estructura del benchmark de Humand con identidad propia de Nexo. Implementa los 24 issues del milestone "Fase 0 — Sistema de UI y shell" (#18–#41).
Branch: `feat/ui-foundation` (base: main @ d6aacb3). Delivery: un commit por issue (`Closes #N`), PRs encadenados al publicar. Test runner: colima + `nexo-ci-pg` (5435), `export PATH="$HOME/.rustup/toolchains/1.100.1-aarch64-apple-darwin/bin:$PATH"`, `DATABASE_URL=postgres://nexo:nexo@localhost:5435/nexo cargo test --features ssr`.

## Specs

S1 — Pedido del usuario (verbatim, L1): "si" a la recomendación del padre: "Mergeo yo la cadena ahora y arranco con el punto 2" → en este contexto: "Mergear #15–#17 y #108. Arrancar la **Fase 0** por F0-01 (tokens) y el shell. Todo lo demás de la UI se apoya en eso."

S2 — Alcance: cada issue F0-xx tal como está escrito en GitHub (#18–#41) y en `research/humand/README.md` §4.2 Fase 0; propuesta de UI en `research/humand/README.md` §3 (identidad propia: azul de Nexo, tokens por rol).

S3 — Decisiones del usuario (L2): tipografía "Inter autoalojada (Recomendado)"; íconos "Lucide (Recomendado)"; home del colaborador "Muro (como Humand)".

S4 — Reglas: no copiar logo, nombre, paleta de marca, íconos propios ni textos de Humand; las referencias a pantallas apuntan a `research/humand/colaborador.md` / `admin.md`.

## Tasks

- T1 | S2-S3 | delegado | hecho (ver L4) — F0-01 #18 Tokens de diseño en Tailwind + Inter autoalojada.
- T2 | S2-S3 | delegado | hecho (ver L6) — F0-02 #19 Set de íconos Lucide y componente `Icon`.
- T3 | S2 | delegado | hecho (ver L5) — F0-19 #36 Shell persistente en el router.
- T4 | S2 | delegado | hecho (ver L7) — F0-03 #20 `Button`, F0-05 #22 `Card`/`StatusPill`/`Chip`, F0-12 #29 `Avatar`/`AvatarStack` + fix de style-file en Cargo.toml.
- T5 | S2 | delegado | hecho (ver L8) — F0-13 #30 controles de formulario, F0-06 #23 PageHeader/Tabs, F0-11 #28 EmptyState/Skeleton, F0-15 #32 StatCard/HubCard.
- T6 | S2 | delegado | en curso — componentes: #21 SplitButton/KebabMenu, #24 SearchInput/FilterBar, #27 pie de listado, #31 Drawer.
- T7 | S2 | delegado | en curso — shell: #37 sidebar clara con íconos y estado activo (base de pruebas propia en 5436).
- T8 | S2 | delegado | pendiente — #25 DataTable, #26 selección, #33 Stepper, #34 CalendarGrid, #35 página de componentes, #38–#41 shell.

## Log

L1 — Recomendación del padre aprobada por el usuario con "si" (2026-12-04): mergear #15–#17 y #108, arrancar Fase 0 por F0-01 y el shell.
L2 — Decisiones del usuario (2026-12-04, en humand-benchmark L7): Inter autoalojada, Lucide, home del colaborador = Muro.
L3 — #15, #16, #17 mergeados a main (merge commit). #108 se mergea al pasar su CI, sin borrar la rama docs/humand-benchmark (los issues enlazan a ella).
L4 — T1 (F0-01 #18) commit fb2d12a: tokens en style/tailwind.css con `@theme static` (se emiten siempre en :root, la marca se puede pisar en runtime): superficies/bordes/texto (canvas, surface, line, ink…), marca azul de Nexo (brand-50/100/600/700, on-brand), estados (success/warning/danger/info/neutral/done con -subtle y -fg), sidebars (sidebar-collab claro, sidebar-admin oscuro), radios (card 1rem, control .5rem, pill), sombras, layout (topbar 4.5rem, sidebar 17.5rem, rail 4.5rem, drawer 37.5rem, content 62.5rem). Inter 4.1 autoalojada en public/fonts (release oficial rsms/inter v4.1, OFL), font-display swap. README "Sistema de UI". Verificado por el worker: build Docker, CSS con tokens y @font-face, /fonts/InterVariable.woff2 200 font/woff2. Assess nativo: no due. Problema preexistente detectado: Cargo.toml tiene style-file y tailwind-input-file apuntando al mismo archivo → nexo.css arranca con el fuente crudo y un @import que da 404 → follow-up (quitar style-file) cuando termine F0-02, que puede tocar Cargo.toml.
L5 — T3 (F0-19 #36) commit 0c3ff5f: ParentRoute "/panel" con PanelLayout = WithAuth + Outlet y las 13 páginas como hijas; se quitaron los envoltorios WithAuth de 12 páginas en 6 módulos (opción A aprobada por el padre; `git diff -w` = 24 líneas borradas, el resto es reindentación); marcador data-shell="panel". Test de preservación (13 URLs: anónimo → 302 /acceso, logueado → 200 con shell, Legajos solo admin, desconocida → 404) verde antes y después; test de un solo shell RED (0) → GREEN (1). Revisión nativa (risk+reliability, escalada item 2) aprobada, lineage review-30a2aba9360994e2. Advisory: el guard corre una vez por sesión de navegación; si la sesión expira mientras se navega del lado del cliente, no redirige a /acceso hasta que falle un server fn → follow-up (redirigir a /acceso ante un error de sesión en cualquier server fn). Pendiente: chequeo manual en navegador de que el shell persiste y la hidratación no tira warnings.
L6 — T2 (F0-02 #19) commit bd287b7: src/ui/{mod.rs,icon.rs,LUCIDE_LICENSE}; componente Icon + enum IconName generado por macro (43 íconos de lucide-static 1.87.0, integridad del tarball verificada, guardados como consts de Rust, sin crate nuevo); decorativo = aria-hidden, con título = role="img" + <title> escapado. RED 0/6 → GREEN 6/6. Spot check padre con los tres cambios: suite 173+5 verde, fmt OK. Assess nativo: no due. Nota: correr suites en paralelo contra 5435 hace chocar las bases de prueba de sqlx → de ahora en más una suite por vez.
L7 — T4: commits a8e5850 (build: sin style-file duplicado; nexo.css ahora es solo salida de Tailwind, sin @import crudo ni @font-face duplicado, verificado con docker build), 66d8f9b (#20 Button + IconButton con label obligatorio en tiempo de compilación), ce5bb43 (#22 Card con slot de acciones, StatusPill por estado, Chip seleccionable/removible accesible), efde741 (#29 Avatar con iniciales/foto/presencia y AvatarStack con "+K"). RED → GREEN por componente; suite 211 lib + 5 + 6 doctests; los commits intermedios compilan solos (cargo check). Assess nativo: no due. Pendiente: chequeo manual en navegador de estados reactivos (Chip, disabled).
L8 — T5: commits 2727b2f (#30 controles de formulario con label/for, ayuda, "(opcional)", error con aria-invalid y describedby, contador UTF-16, toggle role=switch, radio-cards), 8ab5913 (#23 PageHeader + Tabs como links con la pestaña activa en `?tab=`, teclado con flechas/Home/End), 7fe4446 (#28 EmptyState con CTA opcional + Skeleton con aria-busy), b91a750 (#32 StatCard + HubCard). RED → GREEN por componente; suite 249 lib + 5 + 6 doctests (worker); commits intermedios compilan; ui:: 82/82 (spot check padre). Assess nativo: no due. Pendiente en navegador: hidratación de ids generados, foco de Tabs, select con bind:value.
L9 — Paralelismo: dos líneas (componentes en src/ui/ y shell en src/layout.rs/src/shell/) con bases de prueba separadas (nexo-ci-pg en 5435 y nexo-ci-pg2 en 5436) para que las suites no choquen.

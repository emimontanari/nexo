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
- T2 | S2-S3 | delegado | en curso — F0-02 #19 Set de íconos Lucide y componente `Icon`.
- T3 | S2 | delegado | en curso — F0-19 #36 Shell persistente en el router.
- T4 | S2 | delegado | pendiente — F0-03 #20 `Button` (dep T1).
- T5 | S2 | delegado | pendiente — F0-05 #22, F0-12 #29, F0-13 #30 (dep T1).
- T6 | S2 | delegado | pendiente — resto de la Fase 0 según dependencias (#21, #23–#28, #31–#35, #37–#41).

## Log

L1 — Recomendación del padre aprobada por el usuario con "si" (2026-12-04): mergear #15–#17 y #108, arrancar Fase 0 por F0-01 y el shell.
L2 — Decisiones del usuario (2026-12-04, en humand-benchmark L7): Inter autoalojada, Lucide, home del colaborador = Muro.
L3 — #15, #16, #17 mergeados a main (merge commit). #108 se mergea al pasar su CI, sin borrar la rama docs/humand-benchmark (los issues enlazan a ella).
L4 — T1 (F0-01 #18) commit fb2d12a: tokens en style/tailwind.css con `@theme static` (se emiten siempre en :root, la marca se puede pisar en runtime): superficies/bordes/texto (canvas, surface, line, ink…), marca azul de Nexo (brand-50/100/600/700, on-brand), estados (success/warning/danger/info/neutral/done con -subtle y -fg), sidebars (sidebar-collab claro, sidebar-admin oscuro), radios (card 1rem, control .5rem, pill), sombras, layout (topbar 4.5rem, sidebar 17.5rem, rail 4.5rem, drawer 37.5rem, content 62.5rem). Inter 4.1 autoalojada en public/fonts (release oficial rsms/inter v4.1, OFL), font-display swap. README "Sistema de UI". Verificado por el worker: build Docker, CSS con tokens y @font-face, /fonts/InterVariable.woff2 200 font/woff2. Assess nativo: no due. Problema preexistente detectado: Cargo.toml tiene style-file y tailwind-input-file apuntando al mismo archivo → nexo.css arranca con el fuente crudo y un @import que da 404 → follow-up (quitar style-file) cuando termine F0-02, que puede tocar Cargo.toml.

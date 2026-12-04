# Nexo — Mis vacaciones según el artboard design/vacaciones-humand/01-mis-vacaciones.html

Objective: implementar en la app la pantalla "Mis vacaciones" del colaborador siguiendo el artboard elegido (calco del layout de Humand con identidad Nexo): pestañas, tarjetas de saldo por tipo de licencia en carrusel, botón "Solicitar" que abre el drawer de solicitud y tabla de mis solicitudes.
Branch: `feat/vacaciones-humand` (base: la rama del fix de saldos concurrentes, que toca el mismo módulo). Delivery: commits por tarea; push/PR son decisión del usuario. Test runner: colima + `nexo-ci-pg` (5435), `export PATH="$HOME/.rustup/toolchains/1.100.1-aarch64-apple-darwin/bin:$PATH"`, `DATABASE_URL=postgres://nexo:nexo@localhost:5435/nexo cargo test --features ssr`. Verificar siempre en navegador real con recarga completa.

## Specs

S1 — Pedido del usuario (verbatim, L1): "Implement the design artboard design/vacaciones-humand/01-mis-vacaciones.html … Use the artboard as the visual spec: map its parts to the project's existing components and styles, and do not copy the artboard HTML verbatim. Take colors, typography, spacing, radius and shadows from design/system.md, the project's token source."

S2 — Contenido del artboard 01 (tradeoff, verbatim): "Calco del layout de Humand: pestañas de 40 px, tarjetas de saldo de 147 px en carrusel de 4 y tabla de filas de 64 px a todo el ancho. Saldos y solicitudes se ven de un vistazo; las reglas de cada tipo quedan detrás del ícono de info y la tarjeta no descuenta lo que está en trámite."

S3 — Alcance funcional (issues #42, #43, #44, #45): saldo para cada tipo de licencia del tenant (con tope: días u horas disponibles; sin tope, como Enfermedad: lo usado), tarjetas en carrusel con flechas solo cuando sobran tarjetas y botón de info con las reglas del tipo; botón "Solicitar" que abre el drawer de solicitud (tipo, desde, hasta, observaciones con contador 0/250, envío deshabilitado hasta que sea válido, validación de fechas), usando la acción de crear licencia existente; tabla "Mis solicitudes" con tipo, estado (pill), solicitado en, fechas y duración, con estado vacío. Pestaña Calendario: enlace a la vista existente hasta que exista el calendario (#46).

S4 — Regla de alcance (decisión del padre): solo controles con funcionalidad real; los tipos de licencia son los que tiene cada tenant (hoy Vacaciones, Permiso especial y Enfermedad); no se agregan tipos por código.

## Tasks

- T1 | S1-S4 | delegado | en curso — Página Mis vacaciones (saldos, carrusel, drawer, tabla) sobre el kit, ajustando los componentes del kit que el artboard pide (tabla 16 px/filas 64, controles 46 px, drawer). Risk: item 3 (componentes compartidos del kit).
- T2 | S1-S4 | padre | pendiente — Chequeo en navegador lado a lado con el artboard y handoff "implemented".

## Log

L1 — Pedido del usuario (2026-12-04): implementar `design/vacaciones-humand/01-mis-vacaciones.html` (texto citado en S1). Diseño hecho con gentle-design en `design/vacaciones-humand/` (01 elegido; 02 drawer, 03 gestión del líder y 04 calendario como alternativas para tareas siguientes).
L2 — Depende del fix de saldos con pedidos concurrentes (rama fix/leave-balance-race, en curso), que toca src/leaves.rs y src/culture.rs: T1 arranca cuando ese fix esté commiteado, sobre esa rama.
L3 — Fix de saldos concurrentes commiteado en fix/leave-balance-race (97ad2e7): advisory lock por tenant+empleado+tipo de saldo, aprobación de licencias y pedido/aprobación de canjes en una transacción con re-chequeo; RED (las dos aprobaciones pasaban: 20 de 15 días, −10 puntos) → GREEN, 5 repeticiones estables; suite 371 + 5 + 6. Cambio visible: aprobar un canje que ya no entra devuelve "Puntos insuficientes." también en aprobaciones sucesivas. Revisión nativa (escalada item 4) aprobada sin observaciones, lineage review-9922a2759bd52b66. feat/vacaciones-humand sale de esa rama.

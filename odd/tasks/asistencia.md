# Asistencia: reloj, control horario y turnos

Módulo completo de asistencia (issues #56–#66): fichaje de la jornada, control horario del equipo con incidencias y correcciones, y turnos con plantillas y publicación.

## Specs

S1 — Reloj (issue #56): tarjeta de cronómetro. Alcance de la referencia: "Contador en vivo desde la hora de inicio del servidor y un único botón que cambia de estado".

S2 — Historial por día (issue #57): "Selector de mes, fila por día con chip de fecha y total, marcajes al expandir".

S3 — Pausas en la jornada (issue #58): "Pausar y reanudar, descontando las pausas del total del día".

S4 — Fichaje rápido en la top bar (issue #59): "Iniciar o terminar la jornada desde cualquier pantalla".

S5 — Control horario del equipo (issue #60): "Tabla por día: programado (turno) vs. trabajado (fichajes), marcajes, navegación por fecha, alcance del líder".

S6 — Incidencias de asistencia (issue #61): "Detectar ausencia, tardanza y marcaje faltante; filtro por incidencia".

S7 — Correcciones de marcaje con aprobación (issue #62): "Pedido de corrección u horas extra y pestaña de aprobaciones del líder con contador".

S8 — Export de control horario (issue #63): "CSV por rango de fechas".

S9 — Grilla de turnos persona × día (issue #64): "Semana con celdas clicables, color por turno, búsqueda y filtro".

S10 — Plantillas de turno (issue #65): "Repositorio de turnos: nombre, inicio, fin y color".

S11 — Turnos en borrador y publicación (issue #66): "Cambios en borrador con contador y publicación en lote".

S12 — Técnico y coherencia con el resto del producto: toda lectura de "hoy" y todo cálculo de jornada usan la zona horaria de la empresa (`src/leaves/clock.rs`), nunca `CURRENT_DATE` del servidor; multi-empresa por `tenant_id` con FKs compuestas como el resto de las tablas; la autoridad de decisión reutiliza el patrón existente (no se duplica); pruebas sin depender de la fecha ni del año; CSV que Excel abra bien (BOM).

S13 — Horario fijo como opción principal (pedido del usuario, 11/12, verbatim): "imagínate si todas las semanas el recurso humano tiene que dar todos los turnos. [...] no está bien planteado esto. [...] también existen trabajos fijos. O sea que vos laburas de cierto horario, ciertos horarios todos los días. [...] la primera opción tendría que ser trabajo fijo, que es lo más normal, y después esta opción." Y antes: "yo trabajo de lunes a viernes de 8 a 5 siempre va a ser así, hay alguna manera de dejar asentado eso y listo o hay que hacerlo semana a semana". Entonces: lo normal es un horario fijo que se define una vez por día de la semana (con sus días de descanso) y queda vigente sin cargar nada cada semana; los turnos semana a semana (S9, S11) son la segunda opción, para equipos rotativos y para excepciones puntuales sobre el horario fijo. El "programado" de S5 sale del horario fijo salvo que ese día tenga un turno cargado.

Fuera de alcance (otros issues del benchmark): políticas de marcaje F1-26/F1-28 y F2-04, liquidación de horas extra en el recibo, kiosco/terminal físico, aplicación móvil.

## Tasks

- T1 | S1–S4, S9–S11 | padre | hecho — Relevamiento y diseño con gentle-design. Propuesta elegida por el usuario: `design/asistencia/01-tablero-vivo.html` ("Reloj — como la referencia").
- T2 | S1, S2, S3, S12 | worker | hecho — Reloj: arrancar, pausar, reanudar y detener; historial por día con total y marcajes al abrir; totales y "hoy" en la zona horaria de la empresa (commits `12b8b9d`, `1701fa2`, `94f0cba`). Risk: item 1 (migración sobre filas existentes), item 3 (lo que hoy muestra la tarjeta de asistencia).
- T3 | S4 | worker | hecho — Chip con el reloj en vivo y fichaje rápido en la barra superior, con una revisión compartida del reloj para que la barra y la pantalla no se desincronicen (commit `d783231`). Risk: item 3 (barra compartida por todos los perfiles).
- T4 | S10 | worker | pendiente — Plantillas de turno con color (ABM) y su consola admin. Risk: item 3 (contrato de turnos existente).
- T4b | S13 | worker | pendiente (espera el OK del diseño) — Horario fijo: definirlo por día de la semana, horario por defecto de la empresa y asignación a personas o áreas con vigencia. Risk: item 1 (tablas nuevas que pasan a ser la fuente del programado), item 3.
- T5 | S9, S11, S13 | worker | pendiente (después de T4b) — Grilla persona × día que ya viene completa con el horario fijo, con celdas clicables para excepciones y turnos rotativos, y cambios en borrador con publicación en lote. Risk: item 3.
- T6 | S5, S6 | worker | pendiente — Control horario del equipo con programado vs. trabajado e incidencias. Risk: item 2 (alcance del líder).
- T7 | S7 | worker | pendiente — Correcciones y horas extra con aprobación del líder. Risk: item 2 (autoridad).
- T8 | S8 | worker | pendiente — Export CSV por rango de fechas. Risk: item 2 (qué datos salen por persona).

## Log

L1 — Pedido del usuario (verbatim, 10/12): "Lo siguiente es el módulo Asistencia (issues #56 a #66): relevar la referencia en solo lectura, diseñar con gentle-design, esperar mi OK y recién ahí implementar."

L2 — Relevamiento de solo lectura (10/12) del código y de los issues: los cuerpos de #56–#66 no traen criterios de aceptación, solo una línea "Alcance" y el vínculo al benchmark de la referencia. Ya existen de antes `attendance_events(employee_id, event_time, kind in|out)`, `shifts(name, start_time, end_time)` y `shift_assignments(employee_id, date, shift_id)` (migraciones 0004, 0006, 0010), con una grilla semanal de solo lectura en `/panel/turnos` y una tarjeta básica en `src/attendance.rs`. La asistencia todavía usa la fecha del servidor y no la zona de la empresa.

L3 — Diseño `design/asistencia/` (T1): tres direcciones de la pantalla del colaborador (cronómetro, pausas, resumen del día, historial del mes con marcajes y los cuatro estados del reloj), todas con el shell y los tokens de Nexo: `01-tablero-vivo.html` (el contador como héroe y el historial en tabla), `02-linea-de-jornada.html` (la jornada como línea de horas y el historial como lista con mini barra por día) y `03-agenda-compacta.html` (fichaje compacto junto a la semana de turnos e historial denso con los marcajes en columnas). Manifiesto en `design/asistencia/design.json`.

L4 — Referencia del Reloj (capturas del usuario, 10/12). Tarjeta "Tiempo trabajado" con contador grande `00h 03m` + segundos chicos y un único botón rojo "Detener"; debajo "Historial de marcas" con selector de mes arriba a la derecha y una sola tarjeta con una fila por día (chip con día de la semana y número, total del día, flecha para abrir); al abrir un día, subtítulo "Marcajes" y cada marcaje como tarjeta (hora grande, "Entrada · Trabajo remoto" con ícono de notebook; Presencial con ícono de edificio); día sin marcajes muestra estado vacío con ícono de info; avisos flotantes al arrancar y al detener; en la barra superior un chip con el contador en vivo mientras corre. El día actual lleva el chip de fecha teñido. Con esto se rehízo la propuesta 01 con esa estructura y la identidad de Nexo.

L5 — Handoff de implementación (pedido del usuario desde el tablero, 10/12): se implementa `design/asistencia/01-tablero-vivo.html` en la pila real, con el artboard como especificación visual y sin copiar su HTML. Rama `feat/asistencia-reloj`. Orden: T2 (Reloj) y después T3 (barra superior). Decisión del padre dentro del alcance: la asistencia pasa a usar la zona horaria de la empresa (S12), igual que vacaciones. Queda sin definir si el marcaje guarda el lugar (Presencial / Trabajo remoto): el artboard lo muestra; se implementó la columna opcional y se muestra solo cuando tiene valor, sin interfaz para cargarla todavía.

L6 — T2 implementado (10/12) en cuatro commits, porque el conjunto supera el tamaño de una unidad de revisión y el límite se pasa por los tres artboards de diseño, no por el código: `b7e6191` documento y artboards, `12b8b9d` avisos flotantes e íconos en el kit, `1701fa2` migración 0031 y el Reloj completo (módulo `src/attendance/` con `marks`, `format`, `clock`, `page` y sus pruebas), `94f0cba` sondas de esquema actualizadas a la 0031. Suite completa 1.095 + 5 + 6 en verde y `cargo fmt` limpio. Dos sondas de esquema fallaron en la primera vuelta por enumerar columnas y se ajustaron sin aflojar la aserción (fingerprint de `tenant.rs` y lista de columnas permitidas de `verifier_probes.rs`). Forma de entrega a definir al publicar: PR único de la rama o encadenado por tema.

L7 — Revisión nativa de `1701fa2` (lineage `review-dc0693d0fb9a1448`, tres lentes más refuter): un hallazgo CRÍTICO `R4-overnight-totals` — una jornada que cruza la medianoche perdía su tiempo trabajado en todos los totales visibles, porque cada día se calculaba solo con los marcajes de ese día calendario (una jornada de 23:30 a 06:30 daba ~00h 29m el día de entrada y 00h 00m el de salida), y el Reloj repetía la pérdida justo después de detener. Corrección en `aee0346` (190 líneas, el tope del presupuesto): el tiempo trabajado se atribuye por solapamiento de intervalos con la ventana del día en la zona de la empresa (`Span::secs_on`, `spans`, `worked_secs_on` en `marks.rs`; `history()` toma el día anterior para poder cerrar la jornada que viene de ayer y la fila marca `in_course`; `today_clock()` usa el solapamiento en las dos ramas). Suite completa 1.098 + 5 + 6 en verde, `clippy -D warnings` y `fmt --check` limpios. Nueve observaciones no bloqueantes quedaron anotadas para más adelante. **Bloqueo:** el paso de validación acotada de la corrección (`targeted_validation_required`) no se pudo enviar: el binding que emite el proveedor espera un artefacto (`--input={{value}}`) que esta fachada no expone, y fue rechazado dos veces como "missing or stale"; la autoridad queda en `correction_required` y no se reintenta a ciegas.

L8 — T3 implementado en `d783231`: chip en la barra superior solo para el perfil de colaborador (rojo con el tiempo en vivo y detener mientras corre, ámbar congelado en pausa, botón de arrancar cuando está apagado), el mismo timer que la pantalla y el mensaje del Reloj; quien no tiene legajo ve la barra exactamente como antes. El propio worker anotó que fichar desde la pantalla no refrescaba el chip y se corrigió antes de commitear: una revisión compartida del reloj (`ClockRevision`) provista en el layout arriba de la barra y de la página, así que una acción en cualquiera de las dos refresca las dos (sin polling y sin segundo contador). Suite completa 1.109 + 5 + 6 en verde, `fmt` limpio. Pendiente anotado del worker: la barra no rinde el chip sin JavaScript (queda el enlace de siempre) y en `/panel/asistencia` conviven dos regiones de avisos, aunque solo una tiene mensaje a la vez.

L9 — Diseño de turnos `design/turnos/` (S9–S11): `01-grilla-turnos.html` (la semana persona × día con chip de color por turno, celdas clicables con popover, búsqueda y filtros, columna de hoy teñida y franja de cambios sin publicar con Publicar/Descartar, más las variantes publicada y área sin asignar) y `02-plantillas-turno.html` (lista de plantillas con swatch, horario, horas y uso semanal, archivada con pastilla neutral; alta en panel lateral con nombre, seis colores, inicio y fin; y el diálogo de publicación con el detalle de cada cambio). Ajuste posterior: el turno Noche pasó a 22:00–06:00 con la marca "+1 día" y el error del panel pasó a ser "fin igual a inicio", porque los turnos que cruzan la medianoche son válidos y solo se rechaza el rango vacío.

L10 — Cambio de planteo (pedido del usuario, 11/12, verbatim en S13): los turnos semana a semana no pueden ser la opción por defecto. Se suma el horario fijo (el `work_schedules` de F1-27, que había quedado fuera de alcance) como opción principal y pasa antes de la grilla: T4b nueva, T5 reabierta para que la grilla venga completa con el horario fijo y quede para rotativos y excepciones. Las plantillas de turno (T4) no cambian. Diseño en curso en `design/horarios/`; se implementa recién con el OK del usuario. El worker de T4 se había cancelado al cerrarse la sesión y se relanzó para terminar desde lo que quedó en el árbol.

L11 — Traspaso a otra máquina (pedido del usuario, 11/12): el servidor (7 GB, 2 núcleos) dejó de alcanzar: la compilación de las pruebas llega a ~5,8 GB y el sistema la mata, y dos agentes en paralelo se tiraron entre sí. Estado al traspasar: `feat/asistencia-reloj` queda verde hasta T3 (última suite completa 1.109 + 5 + 6, sobre `d783231`). T4 (plantillas de turno) queda SIN TERMINAR en la rama `wip/asistencia-turnos`, apilada sobre la anterior: migración 0032, `src/turnos/{types,server,page,editor,tests}.rs`, entrada en la consola admin, ruta `/admin/turnos`, expectativas de `router.rs` y sondas de esquema ya escritas, pero `src/turnos/server.rs` son stubs a propósito para ver fallar las pruebas (usa `require_user` en lugar de la guarda de admin, no rechaza el rango igual, `create` no valida el nombre ni guarda el color, `set_archived` no hace nada) y esas pruebas nunca llegaron a correrse. Ese commit no compila verde ni es seguro: no se mergea, se termina. De `design/horarios/` solo existe `01-horarios-fijos.html` (sin revisar, sin manifiesto); falta `02-grilla-con-horario.html` y `design.json`. Sin hacer: chequeo en navegador de todo lo nuevo, build de wasm, cierre de la revisión nativa `review-dc0693d0fb9a1448` (trabada en la validación de la corrección). Decisiones del usuario pendientes: OK al diseño de turnos y de horario fijo, quién aprueba correcciones, si el colaborador ve turnos en borrador.

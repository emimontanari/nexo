# Tipos de licencia (admin) — issue #51

Hoy los tipos de licencia (Vacaciones, Permiso especial, Enfermedad) se siembran por migración y nadie los puede cambiar. RR.HH. necesita administrarlos desde la consola.

## Specs

S1 — Pantalla en la consola de administración ("Vacaciones y permisos" → pestaña "Tipos de licencia"), solo para admin y siempre dentro de su empresa. Título, subtítulo y botón "Nuevo tipo". Grilla de tarjetas (cuatro por fila en escritorio, menos en pantallas chicas): ícono de línea, nombre, si descuenta saldo o no, cuántas solicitudes lo usan y menú de tres puntos. Los tipos archivados se ven atenuados con el rótulo "Archivado".

S2 — Crear y editar en un panel lateral: nombre (obligatorio, único en la empresa sin distinguir mayúsculas), ícono elegido de un conjunto fijo de íconos de línea, y "Descuenta del saldo anual" (sí/no) con una ayuda que explica que los días aprobados se restan del saldo anual de la persona. Errores en el lugar, en español.

S3 — Archivar y reactivar: un tipo archivado deja de ofrecerse al pedir días (propio o "por alguien"), pero las solicitudes existentes conservan su nombre, su ícono y sus reglas de saldo. Eliminar solo está disponible cuando ninguna solicitud usa el tipo, con confirmación; si tiene solicitudes, el menú ofrece archivar y no eliminar. No se puede archivar ni eliminar el último tipo activo.

S4 — El colaborador ve el ícono elegido en las tarjetas de saldo de "Mis vacaciones" y los tipos nuevos aparecen en el selector al pedir días sin tocar código.

S5 — Cambiar "Descuenta del saldo anual" de un tipo que ya tiene solicitudes aprobadas cambia el saldo de esas personas: el panel lo advierte antes de guardar ("Hay N solicitudes aprobadas de este tipo: el saldo de esas personas va a cambiar.").

Fuera de alcance (issues propios): tope de días por tipo y políticas por grupo (el saldo anual sigue siendo uno por persona), unidad en horas, plantillas por país, aprobadores, ajustes masivos (#52).

## Tasks

- T1 | S1–S5 | delegado | hecho — Migración (ícono, archivado), server fns de ABM con autorización de admin y tenant, pantalla en la consola, panel de alta/edición, íconos en "Mis vacaciones". Risk: item 1 (migración sobre tabla en uso), item 2 (solo admin, por empresa), item 3 (el flag de saldo afecta saldos existentes).

## Log

L1 — Pedido del usuario (verbatim): "vamos con el 1", sobre la propuesta "Tipos de licencia (#51) — corto, y habilita después feriados (#50) y políticas."
L2 — Referencia relevada (research/humand/admin.md §13): grilla de tarjetas de cuatro por fila con ícono, nombre, uso y menú; botón de alta arriba a la derecha. Decisión del padre: el saldo anual es uno solo por persona (leave_entitlements), así que "con o sin tope" del issue se traduce en "descuenta del saldo anual sí/no"; el tope por tipo queda para políticas.
L3 — Commit dd8af35: pantalla /admin/vacaciones (grupo "Tiempo" de la consola), seis server fns solo-admin por empresa con lock por tenant, migración 0013 (ícono, archivado, índice único por nombre sin distinguir mayúsculas), íconos en "Mis vacaciones", tipos archivados fuera del selector y rechazados al pedir. Revisión nativa aprobada (lineage review-2becb857175d33a6). Verificación independiente (gentle-ai-verify): S1–S5 cumplidas por HTTP; migración correcta desde cero y desde 0012; una advertencia reproducida con prueba (choque de sufijo al renombrar duplicados).
L4 — Commit 1638b1b (correcciones): acciones del menú como enum exhaustivo (ninguna tecla del menú mapea a borrar; un valor desconocido no hace nada); la 0013 se editó en el lugar porque no salió de esta rama: elige un sufijo libre y respeta 60 caracteres; el Drawer compartido escucha Escape y Tab a nivel ventana mientras está abierto (el botón deshabilitado al guardar soltaba el foco a body y el panel dejaba de recibir teclas); tras un guardado fallido el foco vuelve al campo con error; sondeos del verificador adoptados en src/vacaciones/admin/http_probes.rs. Suite 501 + 5 + 6; revisión nativa aprobada (lineage review-0f299cb725d471d6). La base de demo local tenía la 0013 anterior: el padre actualizó su checksum en _sqlx_migrations (mismo esquema resultante, sin duplicados en esa base).
L5 — Chequeo del padre en navegador (imagen 1638b1b): alta, nombre duplicado con error en el campo, edición con el aviso de S5, archivar, menú con Reactivar, confirmación de borrado en la tarjeta, íconos en "Mis vacaciones"; tras un guardado fallido el foco queda en el nombre y Escape cierra; Escape cierra también con el foco en body; en los demás paneles (pedir días, detalle, "por alguien", menú móvil) Escape cierra, Tab queda dentro y el foco vuelve al disparador; sin errores de consola. Follow-ups: la página tiene dos <main> anidados (previo, también en Usuarios); al aparecer la confirmación de borrado las otras tarjetas de la fila se estiran; http_probes.rs supera el tamaño guía de archivo.

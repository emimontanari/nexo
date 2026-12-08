# Políticas de licencias por empresa

Las reglas de vacaciones viven hoy en `LeavePolicy` con los valores de la ley y solo se cambian tocando código. Cada empresa tiene que poder manejarlas según sus políticas.

## Specs

S1 — Una política por empresa, editable solo por admin desde la consola ("Vacaciones y permisos" → pestaña "Políticas"), guardada por empresa; sin política guardada rigen los valores de la ley. Secciones con ayuda en lenguaje claro y un resumen de lo que rige hoy.

S2 — Saldo: regla de arrastre (todos los días / un tercio del período anterior / ninguno) y primer año (proporcional como dice la ley / todos los días desde el ingreso). Un cambio en estas dos reglas rige desde el próximo período: el período en curso y los anteriores se siguen calculando con la regla vigente cuando empezaron. La pantalla dice desde qué período rige cada valor.

S3 — Reglas de pedido, cada una configurable como "no aplica", "avisa" o "impide pedir": empezar un lunes; tramo mínimo (días, editable); pedir dentro de la ventana habitual (fechas editables, por defecto 1/10–30/4); anticipación mínima (días, editable). Rigen de inmediato. Con "impide pedir", el servidor rechaza la solicitud (propia y "por alguien") con el motivo; quien aprueba sigue viendo el aviso. Por defecto todas quedan en "avisa", como hoy.

S4 — Zona horaria de la empresa editable en la misma pantalla (lista de zonas válidas), de efecto inmediato.

S5 — Historial de cambios: cada guardado registra quién, cuándo y qué valor cambió (antes → después); visible para admin en la pantalla.

S6 — Cupo por área: RR.HH. define por área el máximo de personas ausentes a la vez (vacío = sin tope). Al pedir y al aprobar se avisa cuando esa solicitud haría superar el cupo en algún día ("El área Operaciones tendría 3 personas ausentes el 12/1; el máximo es 2."). Solo aviso, no bloquea. Cuentan las ausencias aprobadas y pendientes de cualquier tipo de licencia.

S7 — Fechas bloqueadas: períodos en que la empresa no da vacaciones (nombre, desde, hasta, y si avisa o impide pedir). Aplican a los tipos que descuentan saldo; se ven en los calendarios de ausencias.

S8 — Feriados: lista por empresa y año, con los feriados nacionales de Argentina precargados y editables (agregar, quitar, renombrar, mover). Se muestran en los calendarios de ausencias con su nombre. No cambian el conteo de días (la ley cuenta días corridos) ni las demás reglas. Cierra #50.

Fuera de alcance: políticas distintas por área o grupo, vencimiento del arrastre, feriados en la regla del lunes o en el proporcional, liquidación final, Asistencia.

## Tasks

- T1 | S1–S5 | delegado | pendiente — Política guardada por empresa con vigencia por período, pantalla de edición, reglas de pedido con tres niveles, zona horaria, historial. Risk: item 1 (tablas nuevas), item 2 (solo admin, por empresa), item 3 (la política entra a todos los saldos y a la creación de solicitudes).
- T2 | S6, S7 | delegado | pendiente — Cupo por área y fechas bloqueadas.
- T3 | S8 | delegado | pendiente — Feriados precargados y editables, visibles en calendarios.

## Log

L1 — Pedido del usuario (verbatim): "Vamos con el bloque a estaria bueno antes de arrancas en base a lo que hicimos en este modolu me hagas gillme a ver si podemos meter otra funcionalidad delacionada a esto no nos desviemos".
L2 — Respuestas del usuario a las preguntas del padre: una sola política por empresa; reglas de pedido con apagar/avisar/bloquear por regla; primer año: que cada empresa elija; cupo por área: sí, como aviso; feriados: nacionales precargados + editar; uso de feriados: solo mostrarlos en los calendarios; cambios de política: desde el próximo período; extras: fechas bloqueadas e historial de cambios.
L3 — Lectura del padre: "desde el próximo período" aplica a las reglas que mueven saldos (arrastre, primer año); las reglas de pedido, la zona horaria, el cupo y las fechas bloqueadas rigen de inmediato porque no cambian saldos.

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

- T1 | S1–S5 | delegado | hecho — Política guardada por empresa con vigencia por período, pantalla de edición, reglas de pedido con tres niveles, zona horaria, historial. Risk: item 1 (tablas nuevas), item 2 (solo admin, por empresa), item 3 (la política entra a todos los saldos y a la creación de solicitudes).
- T2 | S6, S7 | delegado | hecho — Cupo por área y fechas bloqueadas.
- T3 | S8 | delegado | pendiente — Feriados precargados y editables, visibles en calendarios.

## Log

L1 — Pedido del usuario (verbatim): "Vamos con el bloque a estaria bueno antes de arrancas en base a lo que hicimos en este modolu me hagas gillme a ver si podemos meter otra funcionalidad delacionada a esto no nos desviemos".
L2 — Respuestas del usuario a las preguntas del padre: una sola política por empresa; reglas de pedido con apagar/avisar/bloquear por regla; primer año: que cada empresa elija; cupo por área: sí, como aviso; feriados: nacionales precargados + editar; uso de feriados: solo mostrarlos en los calendarios; cambios de política: desde el próximo período; extras: fechas bloqueadas e historial de cambios.
L3 — Lectura del padre: "desde el próximo período" aplica a las reglas que mueven saldos (arrastre, primer año); las reglas de pedido, la zona horaria, el cupo y las fechas bloqueadas rigen de inmediato porque no cambian saldos.
L4 — T1 en 60539c9 (política guardada, versionado por período, reglas de tres niveles), d28e51a (pestaña Políticas) y d6168b7 (panel de pedido y consumidores); el commit único original superaba el presupuesto de la revisión nativa y se dividió sin cambiar el árbol. Revisiones nativas aprobadas (lineages review-71a5ac47b9750d36 y review-6dafbe89e6248727; el tercero quedó bajo el umbral). Verificación independiente por HTTP: sin política guardada los saldos son idénticos a la versión anterior (203 líneas comparadas, 0 diferencias); versionado, bloqueos, permisos, historial, zona y migración cumplidos.
L5 — 5a7ef7b: "Hoy rige: X (desde el período N / valor de la ley)", ayuda del lunes sin mención a feriados, CHECK de fecha real en la 0016 (editada en el lugar, sin publicar) con lectura defensiva, textos de límites desde las constantes, sondeos del verificador adoptados. Suite 690 + 5 + 6. Revisión nativa aprobada (lineage review-d18fa45952f8bb37). Navegador (imagen 5a7ef7b): guardar solo arrastre o solo primer año muestra una única línea pendiente con su valor; cancelar vuelve al estado inicial; regla de anticipación en "Impide pedir" deshabilita el envío en el panel; historial con hora local; sin pánicos. Decisión abierta para el usuario: una regla en "Impide pedir" no tiene excepción para RR.HH. al cargar por otra persona.
L6 — T2 en 64eeab5 (reglas y marcas de calendario), 6f8f85f (tarjetas en Políticas), 98aadac (panel, detalle y calendarios) y c3473e2 (ajustes): migración 0017 (departments.max_absent, leave_blocked_dates). Suite 726 + 5 + 6. Revisiones nativas aprobadas de los tres commits de código (lineages review-e922b04605f481b2, review-352ea023f7e0f6e1, review-90fe8672506f9bb5); ajustes bajo el umbral. Verificación independiente por HTTP: conteo del cupo, privacidad (la respuesta nunca trae nombres), bloqueos con bordes, permisos, historial, calendarios y migración cumplidos; sin cupos ni fechas el comportamiento es el anterior. Navegador (98aadac): cupo 1 en Operaciones avisa "tendría 2 personas ausentes el 5/4 (y 1 día más); el máximo es 1" sin bloquear; "Cierre de temporada" en Impide pedir deshabilita el envío y raya sus columnas en el calendario con leyenda. No visto en navegador: el reintento del aviso de cupo de c3473e2 (lógica cubierta por pruebas puras).
L7 — Propuesta del padre pendiente de respuesta del usuario: excepción de RR.HH. al cargar por otra persona (solo admin, casilla explícita, motivo obligatorio, registrada en la solicitud; el saldo nunca se saltea).

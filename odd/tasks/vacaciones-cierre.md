# Cierre del módulo de vacaciones y licencias

Última tanda antes de pasar a otro módulo: lo que falta para que Vacaciones y licencias pueda ir a producción, según la auditoría final y las decisiones del usuario.

## Specs

S1 — Sin superposición propia: una persona no puede tener dos solicitudes pendientes o aprobadas que compartan algún día (de cualquier tipo). El servidor lo rechaza al crear (propia y por otra persona) con "Ya tenés una solicitud para esos días (del d/m al d/m)." y la base lo garantiza.

S2 — Controles al crear en el servidor: comentario de hasta 250 caracteres; no se pueden pedir fechas anteriores a hoy (en la zona de la empresa) salvo un admin cargando por otra persona; una persona con el legajo inactivo no puede pedir ni se le puede pedir; largo máximo de una solicitud 365 días.

S3 — Autor de la carga: toda solicitud guarda quién la creó. Si la cargó otra persona, el detalle lo muestra ("Cargada por <nombre>").

S4 — Rechazo con motivo obligatorio (decisión del usuario): al rechazar, desde la lista, el lote o el detalle, hay que escribir un motivo (hasta 300 caracteres); en lote, un mismo motivo para todas. El colaborador lo ve en el detalle y en su lista.

S5 — Anular una solicitud aprobada (decisión del usuario): el líder directo o un admin pueden anular una solicitud aprobada, con motivo obligatorio. Los días vuelven al saldo, las fechas se liberan del calendario, y queda el rastro (quién, cuándo, por qué) sin pisar quién la había aprobado. El colaborador no la anula por su cuenta: se lo pide a su líder. Se puede anular aunque ya haya empezado (queda registrado).

S6 — Personas inactivas: sus solicitudes pendientes no aparecen para aprobar; las ya resueltas quedan en el historial de Gestión y en el CSV con la marca "Inactivo".

S7 — Avisos dentro de la app (decisión del usuario): campana con contador en la barra superior y lista de avisos; se generan cuando deciden tu solicitud (aprobada, rechazada con su motivo, anulada), cuando alguien de tu equipo pide o cancela (para quien aprueba), y cuando cargan una solicitud a tu nombre. Marcar como leído (uno o todos). Sin correo en esta etapa.

S8 — Aprobadores configurables y sustituto (#54): por defecto aprueba el líder directo; RR.HH. puede fijar otro aprobador por persona o por área, y cada aprobador puede designar un sustituto por un rango de fechas. Si no hay aprobador disponible (sin líder, líder inactivo), aprueba RR.HH. Nadie aprueba lo propio; un admin único puede designar a otra persona como aprobador de sus solicitudes.

S9 — Planillas (#52, #53): RR.HH. sube un archivo para (a) cargar saldos iniciales o ajustes de saldo por persona y (b) cargar vacaciones ya otorgadas, que quedan aprobadas. Con vista previa de lo que se va a aplicar, errores por fila, y nada se aplica si no se confirma.

S10 — Técnico: registro de errores del servidor en las operaciones del módulo; pruebas que no dependan del año en curso; limpieza de operaciones del servidor sin uso; CSV que Excel abra bien (BOM).

S11 — Sin acceso con el legajo inactivo (decisión del usuario, L8): una persona cuyo legajo está inactivo no puede iniciar sesión, y si ya tenía una sesión abierta deja de valer en el siguiente pedido. El mensaje al intentar entrar no revela el motivo más allá de lo necesario ("Tu cuenta está desactivada. Hablá con Recursos Humanos."). Una cuenta sin legajo (por ejemplo un admin de RR.HH. sin legajo) no se ve afectada. Reactivar el legajo devuelve el acceso.

Fuera de alcance (otros módulos o más adelante): correo, políticas por grupo y licencias por horas (#55), vencimiento del arrastre, liquidación final, paginación de las listas.

## Tasks

- T1 | S1, S2, S3, S6, S10 | delegado | hecho (falta chequeo en navegador) — Integridad al crear, autor de la carga, inactivos, técnico. Risk: item 1 (restricción de exclusión sobre datos existentes), item 3.
- T2 | S4, S5 | delegado | hecho (falta verificación independiente y navegador) — Motivo de rechazo y anulación de aprobadas. Risk: item 3 (saldos y estados), item 2.
- T3 | S7 | delegado | pendiente — Avisos dentro de la app. Risk: item 2 (cada aviso solo para su destinatario).
- T4 | S8 | delegado | pendiente — Aprobadores configurables y sustituto. Risk: item 2 (quién puede decidir).
- T5 | S9 | delegado | pendiente — Planillas de saldos y de solicitudes otorgadas. Risk: item 1, item 2.

- T6 | S11 | delegado | hecho (falta verificación independiente y navegador) — Bloquear el inicio de sesión y las sesiones abiertas de legajos inactivos. Risk: item 2 (autenticación).

## Log

L1 — Pedido del usuario (verbatim): "antes de la asistencia estaría bueno hacer un último análisis sobre el bloque de vacaciones, si falta algo, si queda algo. Así vamos por módulo [...] Una vez que lo finalicemos todo el módulo completo, que ya pueda irse a producción, aunque no lo vayamos a poner en producción todavía, pasamos a otro módulo que sería el de asistencia".
L2 — Auditoría de solo lectura (gentle-ai-explore, 2026-12-08) sobre main + excepción de RR.HH.: permisos y zona horaria correctos; huecos: superposición propia sin control (leaves.rs create_with), sin control de fechas pasadas ni de largo del comentario en el servidor, rechazo sin motivo, aprobada sin vuelta atrás, sin aviso al colaborador, inactivos en la lista de Gestión y posiblemente pudiendo pedir, sin autor en la carga por otro, admin único sin quién le apruebe; FKs no compuestas por empresa; sondeos con fechas fijas; operaciones sin uso (my_leave_summary, pending_approvals, team_absences).
L3 — Respuestas del usuario: anular aprobadas: "Líder o admin la anulan, con motivo"; motivo de rechazo: "Obligatorio"; avisos: "Avisos dentro de la app"; paridad que entra: "Aprobadores configurables y sustituto (#54)" y "Planillas: saldos y solicitudes (#52, #53)". No eligió paginación/búsqueda/descarga ni políticas por grupo/licencias por horas: quedan fuera.
L4 — T1 en 51abfed (código, migración 0020 y pruebas) y 3161c2a (orden estable del historial con migración 0021, sondeo de cancelación en la zona de la empresa, sondeos del verificador adoptados). Suite 806 + 5 + 6, corrida completa dos veces seguidas en verde. Verificación independiente por HTTP sobre el contenido previo a la corrección: S1, S2, S3, S6 y S10 cumplidos, sin regresión.
L5 — Revisión nativa. El primer reparto en tres commits dejó un primer commit que no compilaba solo; se unificó en 51abfed (que compila). Ese commit supera el presupuesto del proveedor, así que la revisión se hizo sobre el reparto original, con idéntico contenido salvo la corrección: parte 1 (servidor y migración) revisada con tres lentes, con un hallazgo CRÍTICO corregido (la migración agregaba el CHECK de 250 caracteres sin recortar comentarios previos y podía abortar entera; ahora recorta con left(reason, 250) y tiene prueba) — la corrección no volvió a pasar por el proveedor como commit aislado; parte 2 (pantalla, autor, inactivos) aprobada (lineage review-7fb39ffeee82e7c1); parte 3 (pruebas) bajo el umbral; 3161c2a aprobado (lineage review-49abd1f25d07295d).
L6 — Causa de las pruebas "inestables": sqlx nombra cada base de prueba por la ruta del test, así que dos `cargo test` simultáneos contra el mismo Postgres se pisan las bases. No es del producto. Regla de trabajo: nunca dos suites a la vez contra el mismo Postgres; los verificadores usan un segundo Postgres (contenedor nexo-ci-pg2, puerto 5436).
L7 — Hallazgo para decisión del usuario: una persona con el legajo inactivo todavía puede iniciar sesión (auth no mira employees.status); todas las escrituras de licencias ya la rechazan. Follow-ups de las revisiones: el sondeo t1 de superposición siembra un rango fijo 29/12–3/1 que puede chocar con "hoy + 50 días" algunos días del año; un solicitante sin fila en la consulta de personas se trata como inactivo y su pendiente no aparece; las solicitudes canceladas por la migración 0020 quedan sin "Cancelada por"; el registro de errores distingue rechazos por la mayúscula inicial del mensaje (convención, no tipo).
L8 — Respuesta del usuario a "¿una persona con el legajo inactivo puede seguir iniciando sesión?": "no puede mas".
L9 — T2 en 54a4a21 (código) y 359a445 (pruebas), PR #133: migración 0022 (rejection_reason, estado annulled y su rastro). Suite 826. La revisión del commit de código solo se detuvo porque registra módulos de prueba del commit siguiente; el tramo completo quedó aprobado (lineage review-74f79a7723aefa67). Decisión del worker a confirmar por el usuario: la solicitud aprobada de una persona inactiva no se puede anular. Follow-up de la revisión: la autoridad para anular se lee fuera de la transacción (misma forma que decidir); se cierra con T4.
L10 — T6 en fc408f1 y 1badbe1, PR #134: el login rechaza legajos inactivos después de verificar la contraseña (no revela el estado de la cuenta; el intento cuenta como fallido para el limitador), la búsqueda de sesión es una sola consulta que excluye legajos inactivos, y la baja borra las sesiones en su transacción. Protección agregada por hallazgo de la revisión: un admin no puede desactivar su propio legajo ni dejar a la empresa sin una cuenta de administración que pueda entrar (lock por empresa). Suite 838. Revisiones nativas aprobadas (lineages review-352e0b0e17025bde y review-9064f9c4a63c4f46, esta sin hallazgos). Follow-up: un futuro editor de roles debe reutilizar ese lock y esa regla.
L11 — Orden elegido por el padre a pedido del usuario ("que crees mejor el orden hacelo"): protección del admin, verificación independiente de T2 y T6 en un segundo Postgres (puerto 5436), y luego T3 (avisos), T4 (aprobadores) y T5 (planillas). Chequeo en navegador pendiente: la extensión quedó desconectada tras el reinicio de la máquina.

# Vacaciones — cancelar una solicitud

Completa el circuito de Vacaciones igual que la referencia: hoy el detalle permite ver y resolver, pero el dueño no puede arrepentirse de lo que pidió.

## Specs

S1 — Cancelar desde los dos lugares: el menú de tres puntos de cada fila en "Mis vacaciones" ("Cancelar solicitud") y el pie del panel "Detalle de la solicitud". Solo lo ve y lo puede hacer quien pidió la licencia, y solo mientras la solicitud está pendiente.

S2 — Estado nuevo "cancelada": la solicitud sigue visible en "Mis vacaciones" con su estado, pero deja de contar en todo lo demás — no aparece en el calendario de ausencias, no suma como pendiente en las tarjetas de saldo, no consume saldo del año y no entra en las solicitudes por aprobar de Gestión. En Gestión se puede filtrar por "Canceladas" y el CSV la exporta con ese estado.

S3 — Confirmación antes de cancelar: al elegir "Cancelar solicitud" se pide confirmación ("¿Cancelar esta solicitud?" + "La solicitud va a quedar cancelada y no se puede deshacer." + "Sí, cancelar" / "Volver"), porque es una acción que no se puede deshacer. Después de confirmar, la fila y el panel se actualizan al estado cancelada, y si falla se muestra el error en el lugar del panel sin cerrarlo.

S4 — Nadie más cancela: ni un compañero, ni el líder, ni un admin pueden cancelar la solicitud de otra persona (reciben "No podés cancelar esta solicitud."; para un id inexistente o de otra empresa, el mensaje que ya usa la capa de licencias: "La solicitud no existe."). Una solicitud ya aprobada o rechazada no se puede cancelar.

S5 — Base de datos: el estado se guarda como un valor más de `leave_requests.status`, con su migración de la restricción. Las solicitudes canceladas conservan quién y cuándo (reusar `decided_at` para el momento de la cancelación) para poder auditarlas.

Fuera de alcance (follow-up): cancelar una solicitud ya aprobada y cuyos días todavía no pasaron; avisar por notificación al aprobador (el aviso es textual).

## Tasks

- T1 | S1, S2, S4, S5 | delegado | hecho — Migración del estado `cancelled`, server fn `cancel_leave_request` con autorización de dueño y solo pendientes, y exclusión de canceladas en calendario, saldos, lista de Gestión y CSV. Risk: item 1 (dato nuevo en una restricción), item 3 (el contrato de estados que ya consumen calendario y saldos).
- T2 | S1, S3 | delegado | hecho — "Cancelar solicitud" en el menú de fila y en el pie del detalle, con confirmación y refresco. Risk: item 2 (que nadie cancele lo ajeno).

## Log

L1 — Pedido del usuario (verbatim): "Vamos con la A." sobre la propuesta "Cancelar solicitud. Completa el detalle igual que Humand, pero es más de lo que parece: hay que agregar el estado 'cancelada', decidir quién puede cancelar y en qué momento, y que el calendario, los saldos y las listas dejen de contarla."
L2 — Relevamiento previo en la referencia (solo lectura): el menú de la fila del colaborador ofrece "Ver detalle" y "Cancelar solicitud"; el panel del colaborador tiene un pie con "Cancelar". El aprobador no tiene "Cancelar" en su menú.
L3 — Cambio de copy en la confirmación (revisión nativa R3-cancel-notify-copy, del padre): "Se va a avisar a quien la tiene que aprobar" prometía una notificación que Nexo todavía no tiene. Queda "La solicitud va a quedar cancelada y no se puede deshacer." El aviso al aprobador sigue como follow-up cuando existan notificaciones.
L4 — Verificación independiente (gentle-ai-verify sobre 07d058b): S1 a S5 cumplidas, 460 pruebas en verde, migración probada desde 0011 y desde cero (el estado inválido es rechazado por la restricción, y quedan guardados quién y cuándo). Sin desvíos salvo el mensaje de no encontrado, que se alinea en L3 a favor del texto existente de la capa de licencias. Corrida de ajustes a partir de los hallazgos informativos: refresco de la lista aunque el panel se haya cerrado mientras cancelaba, limpieza del error previo al abrir la confirmación y los sondeos del verificador incorporados como pruebas de regresión.
L5 — Commit ef5582d y revisión nativa aprobada (lineage review-3e4a7dcbf0e563fc, con 4 hallazgos informativos): el copy nuevo se ve en el panel ("¿Cancelar esta solicitud?" / "La solicitud va a quedar cancelada y no se puede deshacer."), la fila cancelada queda "Cancelada" y el saldo intacto, sin errores de consola. Abierto el PR #123. Follow-ups anotados: el refresco re-monta la tabla y cierra el panel abierto (previo, también al aprobar), abrir "Ver detalle" después de un error de cancelación puede mostrar el error anterior, y no hay prueba que una el despacho del menú con la apertura de la confirmación.

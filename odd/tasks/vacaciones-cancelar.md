# Vacaciones — cancelar una solicitud

Completa el circuito de Vacaciones igual que la referencia: hoy el detalle permite ver y resolver, pero el dueño no puede arrepentirse de lo que pidió.

## Specs

S1 — Cancelar desde los dos lugares: el menú de tres puntos de cada fila en "Mis vacaciones" ("Cancelar solicitud") y el pie del panel "Detalle de la solicitud". Solo lo ve y lo puede hacer quien pidió la licencia, y solo mientras la solicitud está pendiente.

S2 — Estado nuevo "cancelada": la solicitud sigue visible en "Mis vacaciones" con su estado, pero deja de contar en todo lo demás — no aparece en el calendario de ausencias, no suma como pendiente en las tarjetas de saldo, no consume saldo del año y no entra en las solicitudes por aprobar de Gestión. En Gestión se puede filtrar por "Canceladas" y el CSV la exporta con ese estado.

S3 — Confirmación antes de cancelar: al elegir "Cancelar solicitud" se pide confirmación ("¿Cancelar esta solicitud? Se va a avisar a quien la tiene que aprobar." + "Sí, cancelar" / "Volver"), porque es una acción que no se puede deshacer. Después de confirmar, la fila y el panel se actualizan al estado cancelada, y si falla se muestra el error en el lugar del panel sin cerrarlo.

S4 — Nadie más cancela: ni un compañero, ni el líder, ni un admin pueden cancelar la solicitud de otra persona (reciben "No encontramos esa solicitud." o "No podés cancelar esta solicitud."). Una solicitud ya aprobada o rechazada no se puede cancelar.

S5 — Base de datos: el estado se guarda como un valor más de `leave_requests.status`, con su migración de la restricción. Las solicitudes canceladas conservan quién y cuándo (reusar `decided_at` para el momento de la cancelación) para poder auditarlas.

Fuera de alcance (follow-up): cancelar una solicitud ya aprobada y cuyos días todavía no pasaron; avisar por notificación al aprobador (el aviso es textual).

## Tasks

- T1 | S1, S2, S4, S5 | delegado | en curso — Migración del estado `cancelled`, server fn `cancel_leave_request` con autorización de dueño y solo pendientes, y exclusión de canceladas en calendario, saldos, lista de Gestión y CSV. Risk: item 1 (dato nuevo en una restricción), item 3 (el contrato de estados que ya consumen calendario y saldos).
- T2 | S1, S3 | delegado | en curso — "Cancelar solicitud" en el menú de fila y en el pie del detalle, con confirmación y refresco. Risk: item 2 (que nadie cancele lo ajeno).

## Log

L1 — Pedido del usuario (verbatim): "Vamos con la A." sobre la propuesta "Cancelar solicitud. Completa el detalle igual que Humand, pero es más de lo que parece: hay que agregar el estado 'cancelada', decidir quién puede cancelar y en qué momento, y que el calendario, los saldos y las listas dejen de contarla."
L2 — Relevamiento previo en la referencia (solo lectura): el menú de la fila del colaborador ofrece "Ver detalle" y "Cancelar solicitud"; el panel del colaborador tiene un pie con "Cancelar". El aprobador no tiene "Cancelar" en su menú.

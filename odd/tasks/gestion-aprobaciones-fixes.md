# Aprobaciones — correcciones de selección, permisos y mensajes

El usuario reportó que en Gestión se pueden seleccionar y "aprobar o rechazar" solicitudes ya resueltas o canceladas, y que al rechazar desde la tabla el cambio parece no impactar.

## Specs

S1 — Permisos al decidir (servidor): solo decide una solicitud un admin de la misma empresa o quien tiene rol de líder y es el líder directo de la persona. Un usuario sin legajo no decide nada; un colaborador que figura como jefe de alguien tampoco. Vale para la decisión individual y para la de lote. Nadie decide su propia solicitud.

S2 — Selección solo de lo decidible: en Gestión → Solicitudes la casilla de una fila que el usuario no puede decidir (aprobada, rechazada, cancelada, propia) está deshabilitada; "seleccionar todo" toma solo las filas decidibles, refleja bien el estado parcial y se deshabilita si no hay ninguna. Nunca se envían al servidor ids de filas no decidibles, y la selección se depura cuando cambian las filas (refresco, decisión desde el panel).

S3 — Resultado claro: después de una acción en lote o desde el menú, el mensaje distingue los tres casos — todo aplicado (neutro), parcial (aviso) y nada aplicado (error con rol de alerta, "No se pudo aprobar/rechazar ninguna solicitud: <motivo>"). El mensaje se borra al cambiar el filtro o la búsqueda. Si se supera el máximo de 200, la selección se conserva.

S4 — Coherencia de la pantalla: una acción desde el menú de una fila no borra la selección de las otras; el número de la pestaña "Solicitudes" cuenta solo lo que el usuario puede decidir; si el panel de detalle intenta decidir algo ya resuelto, muestra el motivo, recarga el detalle (sin Aprobar ni Rechazar) y refresca la lista; el orden por estado es pendiente, aprobada, rechazada, cancelada; la solicitud propia pendiente de un admin ofrece "Cancelar solicitud" también en el menú de la fila de Gestión.

Fuera de alcance (esperan decisión del usuario): cómo se reparten los días de una solicitud que cruza de año; si las solicitudes de personas inactivas se muestran en Gestión.

## Tasks

- T1 | S1 | delegado | pendiente — Corregir la autorización de decidir. Risk: item 2 (límite de privilegios).
- T2 | S2, S3, S4 | delegado | pendiente — Selección, mensajes y coherencia de Gestión.

## Log

L1 — Pedido del usuario (verbatim): "Sobre el tema de aprobar y desaprobar en el flujo S, está habiendo un error porque si está cancelado, está aprobada, todavía se puede seleccionar y podés rechazar o aprobarla cuando el Estado ya es aprobado o rechazado. Quiero que chequees eso. También cuando se rechaza desde la tabla, no se actualiza o no impacta el cambio. Quiero que analices y busques más bugs por esa zona porque me parece que no está funcionando correctamente."
L2 — Reproducción del padre en navegador (admin, imagen 1638b1b): cinco filas ya resueltas o canceladas con casilla habilitada; "seleccionar todo" las toma y la barra ofrece Aprobar/Rechazar; rechazar una aprobada deja la fila igual con "0 rechazadas · 1 sin rechazar: La solicitud ya fue resuelta." en gris; selección mixta rechaza solo la pendiente. Rechazar una pendiente desde el menú de la fila sí actualiza. Ningún dato cambió indebidamente.
L3 — Auditoría de solo lectura (gentle-ai-explore): causa en src/ui/table_select.rs (sin predicado por fila) y src/vacaciones/team_requests.rs; hueco de autorización en leaves.rs (comparación de líder con None == None y sin exigir rol); selección que sobrevive a una decisión desde el panel; contador de pestaña con pendientes propias; orden de estados; panel desactualizado tras un rechazo del servidor.

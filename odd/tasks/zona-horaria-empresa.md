# Zona horaria por empresa

Hoy "hoy" y las fechas mostradas salen del reloj del servidor o de la base (UTC). En Argentina, de 21:00 a 24:00, el sistema ya cree que es el día siguiente.

## Specs

S1 — Cada empresa tiene una zona horaria (nombre IANA). Por defecto, y para las empresas existentes, `America/Argentina/Buenos_Aires`. No hay pantalla para cambiarla todavía (irá en el bloque de políticas); el valor vive con la empresa y hay un único punto de acceso para leerlo.

S2 — "Hoy" es el día en la zona de la empresa en todo el módulo de licencias: período vigente, aviso de anticipación (pedido y detalle), qué solicitudes son futuras al dar de baja un legajo, fecha de ingreso por defecto en un alta, "volvés el…", calendario de ausencias (mes inicial y día resaltado) y cualquier otro cálculo de vacaciones que hoy use el reloj del servidor.

S3 — Las fechas que se muestran a partir de un instante guardado ("Solicitada el", "Cancelada por … el", fecha de decisión, CSV) son el día en la zona de la empresa, no el día UTC.

S4 — Sin cambios de comportamiento fuera de eso: los instantes se siguen guardando como hoy; las fechas de inicio y fin de una licencia son fechas puras y no se convierten.

Fuera de alcance: Asistencia/fichaje (usa `CURRENT_DATE` de la base; se trata con su módulo), Muro y celebraciones, pantalla de configuración, zona por persona.

## Tasks

- T1 | S1–S4 | delegado | hecho — Columna de zona por empresa, "hoy" y fechas mostradas en la zona de la empresa para licencias. Risk: item 1 (migración), item 3 (el "hoy" entra al período vigente, avisos y baja).

## Log

L1 — Pedido del usuario: "b", sobre la propuesta "Zona horaria por empresa. Hoy 'hoy' es la fecha del servidor, que va tres horas adelantada respecto de Argentina. Cerca de la medianoche afecta el aviso de anticipación y qué solicitudes se consideran futuras en una baja."
L2 — Evidencia previa (chequeos del padre en navegador): el aviso dijo "8 días de anticipación" cuando por calendario local eran 9; "Cancelada por … 08/12/2026" siendo 7/12 en Argentina. Puntos de código relevados: `leaves::ssr::today()` y `Local::now()` en src/leaves.rs y src/vacaciones/absences.rs; `created_at::date` / `cancelled_at::date` en src/leaves.rs y src/vacaciones/detail.rs; `o.created_at::date` en src/leaves/balance.rs.
L3 — 1989ebe: migración 0015 (organizations.time_zone, por defecto Buenos Aires), acceso único en src/leaves/clock.rs con validación contra pg_timezone_names y vuelta al valor por defecto; "hoy" y las fechas mostradas del módulo de licencias en la zona de la empresa (conversión en Postgres, sin dependencia nueva). Suite 636 + 5 + 6. Revisión nativa aprobada (lineage review-ec276137905f46d3). 9726e06: una zona desconocida se recuerda 60 s (hallazgo R3-001); suite 641 + 5 + 6; evaluación nativa: revisión no requerida.
L4 — Sin chequeo en navegador: el Docker local perdió el socket del host y la red de la máquina virtual durante la compilación (memoria); recuperarlo requiere reiniciar colima, que corta contenedores ajenos y espera decisión del usuario. El padre reinició por error el servicio docker dentro de la VM, lo que reinició tres contenedores ajenos (volvieron sanos); informado al usuario. Los casos de borde horario quedan cubiertos por pruebas con el instante fijado (01:30Z = día 7 en Buenos Aires).
L5 — Con Docker recuperado (colima reiniciado con 8 GB, con OK del usuario), chequeo del padre en navegador sobre la imagen del PR: Mis vacaciones, calendario (día 8 resaltado), Aprobaciones, Saldos, calendario de Gestión y legajos cargan sin pánicos; el detalle de una solicitud creada a las 22 h del 7/12 muestra "Solicitada el 07/12/2026" (antes 08/12); el alta de legajo propone 2026-12-08. Prueba de la zona: con la empresa demo en Pacific/Kiritimati (UTC+14) el alta propuso 2026-12-09 y el calendario resaltó el 9; restaurada a Buenos Aires.

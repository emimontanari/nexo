# Licencias como la referencia: tipos, bolsa de horas y tarjetas configurables

El módulo funciona pero los tipos de licencia no son los del producto de referencia y las tarjetas no se pueden ajustar a lo que cada empresa (o cada persona) realmente usa.

## Specs

S1 — Tipos de licencia iniciales iguales a la referencia (verificado en app.humand.co/vacations?tab=requests, 2026-12-09): **Vacaciones** (descuenta saldo, 14 días por defecto), **Día de Cumpleaños** (1 día al año, descuenta), **Días de estudio** (descuenta, tope propio), **Licencia por Enfermedad** (no descuenta), **Licencia por maternidad** (no descuenta), **Licencia por Paternidad** (no descuenta), **Licencia por Excedencia** (no descuenta), **Bolsa de horas** (unidad horas, no descuenta saldo de días). "Permiso especial" desaparece del catálogo inicial (las solicitudes existentes de un tipo que se archive conservan su nombre). Cada tipo tiene ícono propio, y los que la ley limita en el tiempo llevan su tope en la unidad que corresponde (ver S4).

S2 — Unidad por tipo: días u horas. Un tipo en horas se pide indicando horas y fecha (o rango de fechas y horas por día); el saldo se muestra en horas. Esto habilita la Bolsa de horas.

S3 — Bolsa de horas: se activa por empresa (interruptor en la política, apagado por defecto). Cuando está apagada, el tipo no aparece en el catálogo ni en las tarjetas. Cuando está encendida: el saldo de cada persona es en horas, arranca en 0 salvo que RR.HH. lo cargue, y **se alimenta de horas extra**: RR.HH. carga horas extra a favor de una persona (horas, fecha, motivo) y eso suma a su bolsa; consumir horas (una solicitud en horas aprobada) las descuenta. El detalle de la bolsa muestra el saldo y los últimos movimientos (fecha, horas, motivo).

S4 — Topes por tipo: además del saldo anual de días, un tipo puede tener un tope propio por período (por ejemplo Enfermedad o Estudio) configurable por empresa con su unidad; sin tope no se controla. Se avisa siempre; bloquear es opcional por tipo, con la misma escala de S3 de políticas (no aplica / avisa / impide pedir).

S5 — Tarjetas configurables: RR.HH. decide qué tipos muestra el carrusel de "Mis vacaciones" (y en qué orden), pudiendo ocultar los que su gente no usa (por ejemplo maternidad en una empresa sin esa situación, o paternidad para quien no la va a usar). Lo oculto sigue existiendo: no se ofrece al pedir ni se muestra en la tarjeta, pero RR.HH. lo puede volver a mostrar cuando quiera. Por defecto se muestran todos los activos.

S6 — Calendario de ausencias comprensible (pedido del usuario: "no me convence, es confuso"): rediseño con gentle-design — una sola lectura clara de quién falta, qué días y con qué estado, con los feriados y las fechas bloqueadas integrados sin ruido, leyenda explícita y navegación de mes evidente.

Fuera de alcance: liquidación de horas extra en el recibo, integración con fichaje (módulo Asistencia), aprobación de horas extra por el líder (por ahora las carga RR.HH.).

### S7 — Panel lateral por tarjeta (pedido del 9/12, segunda parte)

Pedido verbatim: "las tarjetas, como si podés analizar el sistema original, Toda la información [...] hacerle clic a la tarjeta, por ejemplo, solicitar el día de cumpleaños y quiero que sea igual para todas las tarjetas y hay otras también que tienen la opción una vez que se abre el menú. [...] si hacemos clic en Licencia por Paternidad Tenés dos botones, uno de solicitar. y Descripción de la política. Ahí figura como un resumen de la ley. Eso quiero que lo apliquemos a los que corresponden y a los otros no."

Relevado en la referencia (solo lectura, 9/12):
- Clic en cualquier tarjeta abre un panel a la derecha titulado con el tipo, con una tarjeta "Detalle del saldo": Tipo de solicitud, Ciclo actual (desde - hasta), Tiempo utilizado, Tiempo disponible (solo si el tipo tiene saldo), Próximo vencimiento (cuando aplica).
- Pie del panel: botón principal "Solicitar" (siempre) y, solo en los tipos que tienen texto cargado, botón secundario "Descripción de la política".
- "Ver conformación del saldo" (todos menos la bolsa de horas) abre una segunda vista con flecha de volver: pestaña "Saldo actual" (ciclo, estado Activo, saldo inicial, saldo final, "Consumidos: N de M días") y, en los tipos con saldo, pestaña "Saldo proyectado" (ciclo siguiente, disponible proyectado, resumen: acreditación, remanente esperado, tiempo solicitado).
- "Descripción de la política" abre una vista con flecha de volver y un párrafo: resumen de la regla o de la ley.
- Tienen descripción: Vacaciones, Licencia por Paternidad, Licencia por Excedencia, Bolsa de horas. No tienen: Día de Cumpleaños, Días de estudio, Licencia por Enfermedad, Licencia por maternidad.

Para Nexo: mismo comportamiento con textos propios (no copiar los de la referencia). La descripción es un campo opcional del tipo que RR.HH. edita; el botón aparece solo si hay texto. "Solicitar" abre el formulario con ese tipo ya elegido.

### S8 — Ajustes de UI del 10/12

Pedido verbatim: "El calendario cuando hay pocos usuarios no se puede ver bien los feriados porque el calendario está muy corto, digamos. Estaría bueno que tenga un tamaño estándar mínimo, porque por ejemplo si hay dos usuarios yo no puedo leer bien qué feriados hay. El feriado y el fin de semana tienen los mismos colores. Estaría bueno que el feriado tenga un colorcito un poquito distintivo al fin de semana, como para identificarlo un poco más rápido en el calendario."

"las cards que salen en mis saldos. [...] Por lo menos para el perfil de recursos humanos, que es el que estoy viendo, estaría bueno que sean customizables, que el de recursos humanos pueda elegir qué cards aparecen. Porque, por ejemplo, ahí no me pusiste la de vacaciones y la de vacaciones a veces es la más importante [...] Entonces tienen que figurar."

"al lado solicitar también dice ver más y ahí estaría bueno que el tema del flujo de la poder acomodar las cards con un drop down, agregar, sacar, no sé, el de recursos humanos también si quiere puede agregar la licencia"

"el día de cumpleaños [...] depende mucho de la empresa. Hay empresas que las dan y hay empresas que no. Entonces estaría bueno que eso se pueda activar o desactivar [...] que eso quede en manos de la empresa de activarlo o desactivarlo."

"agregar la funcionalidad de que se puedan agregar licencias, porque a veces, no sé, se puede dar licencias por el día para donar sangre, por ejemplo, no es para que pongas esto específico, sino que el de recursos humanos tenga ese poder"

Relevado en la referencia (10/12): "Ver más" junto a "Solicitar" abre un panel "Tipos de solicitudes" con una tarjeta por tipo (ícono, nombre, Tiempo utilizado, Tiempo disponible); cada una abre el detalle de ese tipo.

Ya existía en la Consola admin (visible/oculta, orden, Nuevo tipo) pero no se encontraba desde la pantalla: S8 lo acerca a "Mis saldos".

### S9 — Cierre fino (11/12)

Pedido verbatim: "Cerrar las cuatro mejoras chicas primero (las hago todas juntas) asi ya queda el modulo este cerrado". Las cuatro, tal como se le listaron al usuario:
1. Aviso de "bolsa apagada" en la Consola admin: en "Ver más" ya está; en la grilla de la consola el tipo sigue figurando "Activa" aunque la bolsa esté apagada en Políticas.
2. Movimientos de la bolsa de horas: la lista calcula las horas de nuevo en vez de mostrar lo que se descontó de verdad.
3. Tipos por horas en planillas: hoy no se pueden cargar por archivo.
4. El documento del sistema de diseño no registra el color nuevo de feriado ni el cambio de las flechas de tarjetas.

## Tasks

- T1 | S1, S2, S3 | delegado | pendiente — Catálogo de tipos de la referencia, unidad de horas y bolsa de horas con horas extra. Risk: item 1 (migración de tipos y datos), item 3 (saldos).
- T2 | S4, S5 | delegado | pendiente — Topes por tipo y tarjetas configurables. Risk: item 3.
- T3 | S6 | delegado | pendiente — Rediseño del calendario con gentle-design. Risk: ninguno (solo UI).
| T1b | S7 | worker | panel lateral por tarjeta: detalle del saldo, conformación, descripción de la política, Solicitar |
| T4 | S8 | worker | alto mínimo y color de feriado en el calendario; "Ver más"; administrar tarjetas, activar/desactivar y agregar tipos desde Mis saldos (admin); Vacaciones primera |
| T5 | S9 | worker | las cuatro mejoras del cierre fino |

## Log

L1 — Pedido del usuario (verbatim, 2026-12-09): "la vacaciones que tiene colaborada me las podrias aliminar por que sale que pidio mas dioas de lo que tiene [...] También activé Browse. para que veririques bien el calendario y lo mejoremos por que no me gusta asi es confuzo, no se se bien, no me concevnse usa gentle desing, Igual que el tema de las cards [...] ¿Qué es un permiso especial? También fíjate que te active Browse en el original las cards que tiene y nosotros tendremos que tener por lo menos la misma [...] También hay que agregar la bolsa de horas [...] que la bolsa de horas esta, tenga que ser activado por la empresa, porque capaz que hay empresas que no quieran usar este sistema [...] Estaría bueno que el tablerito de las cards S se pueda customizar, porque, por ejemplo, yo si soy hombre no voy a usar nunca la licencia por maternidad, pero sí la de paternidad [...] copiar en un principio copiar las licencias que están."
L2 — Relevamiento del padre en la referencia (2026-12-09, solo lectura): ocho tarjetas — Bolsa de horas (0 Horas, "Tiempo disponible"), Día de Cumpleaños (1 Día), Días de estudio (9 Días), Licencia por Enfermedad (0 Días, "Tiempo utilizado"), Licencia por maternidad (0 Días, "Tiempo utilizado"), Vacaciones (14 Días, "Tiempo disponible"), Licencia por Excedencia, Licencia por Paternidad (0 Días). Título "Tipos de solicitudes" con "Ver más" y botón "Solicitar"; carrusel con flecha; debajo "Solicitudes realizadas".
L3 — Datos de demo limpiados por el padre: 25 solicitudes eliminadas de la base `nexo_demo` (la colaboradora aparecía con más días pedidos que su saldo).
L4 — Decisión del padre pendiente de confirmación: al ocultar un tipo, se oculta también al pedir (no solo la tarjeta), para no ofrecer algo que la empresa decidió no usar; si el usuario prefiere que se pueda pedir igual, se ajusta.
- L5 (9/12): pedido del panel por tarjeta (S7, verbatim arriba). T4 del cierre en `9f48328`; T1 en `221e180` (942 pruebas; revisión nativa pendiente por partes: el commit excede el presupuesto del revisor).
- L6 (9/12): panel por tarjeta en `a6aa97f` (959 pruebas, visto en navegador); topes y tarjetas configurables en `58ad990` (985 pruebas, revisión aprobada). Calendario: el usuario marcó las cuatro quejas (cuesta leer quién falta, sale vacío, quiere vista de mes clásica, controles desordenados). Diseño en `design/calendario-ausencias/`: 01-almanaque, 02-linea-de-tiempo, 03-mes-y-agenda, 04-estados (estados de la 03). Falta que el usuario elija.
- L7 (9/12): el usuario eligió `design/calendario-ausencias/02-linea-de-tiempo.html` (las otras son alternativas). T3 reabierta como implementación de ese tablero; el máximo cuenta pendientes + aprobadas como en el diseño salvo indicación contraria.
- L8 (10/12): calendario implementado en `8be0841` + retoques `559cd82` (1037 pruebas, revisión aprobada, visto en navegador salvo los retoques). Revisión por partes de `221e180` hecha en un árbol aparte (mismo contenido): parte servidor aprobada con observaciones, corregidas en `f1ddb3e` (siembra solo inserta y nunca pisa tipos propios, horas extra estrictas, `bank_minutes_consumed` en 0030; 1042 pruebas, revisión aprobada). Pendiente: chequeo en navegador de la imagen final (Browse desconectado); la lista de movimientos de la bolsa aún usa horas*60.
- L9 (10/12): PRs #136–#141 abiertos y en verde (prueba de carrera t6 corregida en `fc5b4ab`). Pedido de ajustes de UI (S8, verbatim arriba).
- L10 (11/12): PRs #132–#141 mergeados (main `de55eb8`, luego `f9dbf36` con la memoria). S8 en `ce4017f` + `e5021ed`. Las migraciones 0001–0030 quedan publicadas: toda corrección va en migración nueva. Pedido del cierre fino (S9).
- L11 (11/12): cierre fino (S9) en `8e43c41`: aviso de bolsa sin efecto en la grilla admin (campo `no_effect`), movimientos de la bolsa desde `bank_minutes_consumed`, columna `horas` en la planilla de ausencias con débito de la bolsa (migración 0031), documento de diseño al día. 1060 pruebas; revisión nativa aprobada sin observaciones. Sin chequeo en navegador: la compilación de la imagen se quedó sin memoria en la VM de docker.

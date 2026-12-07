# Vacaciones según la ley argentina — período vacacional, antigüedad y arrastre

Nexo se usa principalmente en Argentina. Hoy el saldo se calcula por año calendario de la fecha de inicio y con 15 días fijos, lo que no coincide con la Ley de Contrato de Trabajo (LCT 20.744, arts. 150–157, 162, 164).

## Specs

S1 — Período vacacional: las vacaciones "del año P" se toman en el período que va del 1 de octubre de P al 30 de septiembre de P+1. Toda solicitud que descuenta saldo se carga al período de su fecha de inicio; una solicitud de diciembre a enero es de un solo período y no se reparte. El período vigente es el que contiene la fecha de hoy. (LCT art. 154: ventana 1/10–30/4; el resto del año queda en el mismo período para no dejar fechas sin período.)

S2 — Días por antigüedad (por defecto, calculados): 14 días corridos hasta 5 años de antigüedad, 21 hasta 10, 28 hasta 20 y 35 con más de 20, con la antigüedad que la persona tendría al 31 de diciembre del año P (art. 150), usando la fecha de ingreso del legajo. Si ingresó durante el año P y trabajó menos de la mitad de los días hábiles de ese año, le corresponde 1 día cada 20 días hábiles trabajados (arts. 151 y 153); si ingresó después del 31/12 de P, 0 días para P. RR.HH. puede fijar a mano los días de una persona para un período (la tabla de asignaciones existente manda sobre el cálculo).

S3 — Arrastre: los días no tomados del período inmediatamente anterior se suman al período vigente, hasta la tercera parte de los días de ese período anterior (art. 164). El arrastre no se encadena más de un período y se consume primero. El colaborador ve el total con el detalle en chico: "20 días" y debajo "6 del período anterior" (solo cuando hay arrastre), además de qué período es y hasta cuándo rige.

S4 — Reglas como política de la empresa: las reglas anteriores (inicio del período, escala por antigüedad, proporcional, tope de arrastre) y las de S5 viven en una única política de licencias por empresa, con los valores de la ley como valor por defecto. Hoy no se edita desde la pantalla, pero el código queda preparado para que cada empresa la configure (pedido del usuario: "cada empresa se va a poder manejar como quiera").

S5 — Avisos, nunca bloqueos: al pedir vacaciones y al aprobarlas se avisa, sin impedir, cuando la solicitud (a) no empieza un lunes o el día hábil siguiente (art. 151), (b) es un tramo menor a 7 días (art. 154), (c) cae fuera de la ventana 1/10–30/4 (art. 154), (d) se pide con menos de 30 días de anticipación (art. 154). Quien aprueba es una persona y decide. Lo único que sigue impidiendo aprobar es que no alcance el saldo.

S6 — Baja de una persona: cuando un legajo pasa a inactivo, sus solicitudes de licencia futuras (pendientes, y aprobadas que todavía no empezaron) se cancelan y dejan de ocupar lugar en el calendario del área; las ya tomadas quedan como historial. El legajo se conserva.

Fuera de alcance: pantalla de configuración de la política (bloque futuro), liquidación de vacaciones al egreso (art. 156), enfermedad durante las vacaciones, verano una vez cada tres años.

## Tasks

- T1 | S1, S2, S3, S4 | delegado | pendiente — Política por empresa con valores de ley, período vacacional, días por antigüedad, arrastre y nueva presentación del saldo. Risk: item 3 (contrato de saldos que consumen aprobación, tarjetas, saldos del equipo y detalle).
- T2 | S5 | delegado | pendiente — Avisos no bloqueantes al pedir y al aprobar.
- T3 | S6 | delegado | pendiente — Cancelación de solicitudes futuras al dar de baja.

## Log

L1 — Pedido del usuario (verbatim, 2026-12-07): "esta aplicación principalmente se utiliza en Argentina. Por lo tanto, hay que leer toda la ley de trabajo argentina con el tema de las vacaciones. Yo tengo entendido que los días se renuevan en octubre. Entonces, si esa persona pide los 15 días después de, por ejemplo, octubre del 2026 [...] y cae diciembre y enero, ya [...] los 15 días de ese año hasta el octubre que viene ya quedan saldados." / "si el usuario pidió vacaciones y fue despedido y las vacaciones todavía no fueron, ese cupo se abre."
L2 — Respuestas del usuario: (1) "lo tendré que calcular, depende de la antigüedad [...] por default, que lo calcule solo y más adelante vamos a agrandar"; (2) "No, no debe impedir eso [...] cada empresa se va a poder manejar como quiera [...] siempre el que lo va a terminar aprobando es [el] líder"; (3) "Se pasan al año siguiente [...] vos tenés 14 días, te quedaron 6 anterior, que te salga 20, pero así como medio chiquitito [...] que te diga que [...] seis fueron [...] del año anterior".
L3 — Relevamiento de la ley (gentle-ai-explore, texto actualizado de la LCT en argentina.gob.ar; Infoleg no respondió): arts. 150, 151, 153, 154 (sustituido por Ley 27.802, B.O. 6/3/2026: aviso de 30 días, goce fuera de ventana por acuerdo, fraccionamiento en tramos de 7 días o más), 155, 156, 157, 162, 164. La ley no dice que el saldo "se renueve en octubre": el derecho es por año y octubre abre la ventana de goce. No es asesoramiento legal.
L4 — Decisiones del padre a confirmar por el usuario: el arrastre por defecto es el tope legal de un tercio (el ejemplo "6 de 14" del usuario lo supera; con la ley serían 4); el día hábil para el proporcional se aproxima a lunes–viernes; la baja conserva el historial de lo ya tomado.

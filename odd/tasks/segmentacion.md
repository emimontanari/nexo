# Segmentación

Módulo "Segmentación" (issues #101 y #102), elegido por el usuario el 23/12. Misma regla que los módulos anteriores: replicar la referencia pantalla por pantalla con identidad Nexo, diseño primero y con OK del usuario.

## Specs

S1 y S2 citan, verbatim, la línea "Alcance" de cada issue (`research/humand/README.md`, líneas 425–426).

S1 — Ejes y valores de segmentación (issue #101, F1-60): "Modelo y ABM en tarjetas con conteo de personas; el área pasa a ser un eje de sistema".

S2 — Selector de audiencia por segmento (issue #102, F1-61): "Componente reusable para muro, noticias y políticas".

S3 — Ejes (decisión del usuario, 23/12, pregunta y opción elegida, verbatim): «Segmentación agrupa a la gente por «ejes» (por ejemplo Área) con sus valores (Comercial, Operaciones…). Hoy Nexo ya guarda área, puesto y sede de cada persona. ¿Con qué ejes arrancamos?» — «Área, Puesto y Sede de sistema + ejes propios (recomendado)». La opción (verbatim): «Los tres que ya existen pasan a ser ejes fijos, y RR.HH. puede crear otros (Turno, Convenio, Proyecto…) con sus valores.»

S4 — Valores (decisión del usuario, 23/12, verbatim): «En un eje propio (por ejemplo «Proyecto»), ¿una persona puede tener más de un valor?» — «Uno solo por eje (recomendado)». La opción (verbatim): «Como área, puesto y sede: cada persona tiene un valor o ninguno. Más simple de entender y de filtrar.»

S5 — Dónde se usa (decisión del usuario, 23/12, verbatim): «El selector de audiencia por segmento es un componente para varios módulos. ¿Dónde lo pongo primero?» — «Muro y Noticias (recomendado)». La opción (verbatim): «Reemplaza el selector de área de hoy: una publicación puede ir a toda la empresa o a una combinación de segmentos, con el alcance en personas. Políticas queda para su propio módulo.»

S6 — Relevamiento de la referencia (decisión del usuario, 23/12, verbatim): «Para replicar la pantalla de Segmentación y el selector necesito verlos en la referencia. ¿Las recorro con Browse como las veces anteriores?» — «Sí, recorrelas con Browse (recomendado)».

## Tasks

- T1 | S1, S2, S6 | padre + worker | en curso — Relevamiento de la referencia y diseño, con OK del usuario.
- T2 | S3 | worker | pendiente — Sedes como catálogo (hoy `employees.location` es texto libre), igual que se hizo con los puestos. Risk: item 1.
- T3 | S1, S3, S4 | worker | pendiente — Modelo de ejes y valores, con Área, Puesto y Sede como ejes de sistema (#101). Risk: item 1 y 2.
- T4 | S1 | worker | pendiente — Pantalla de Segmentación: tarjetas por eje, valores con conteo, personas de un valor (#101).
- T5 | S2, S5 | worker | pendiente — Selector de audiencia y su adopción en Muro y Noticias (#102). Risk: item 1 y 3.

## Log

L1 — Elección del usuario (23/12): el padre preguntó «¿Con qué módulo sigo después?» y el usuario eligió «Segmentación (recomendado)».

L2 — Relevamiento de solo lectura del código (23/12): hoy una audiencia solo puede ser toda la empresa o un área (`posts.department_id`, NULL = todos; el filtro de visibilidad está en `src/comms.rs` y `audience_reach` en `src/muro/data.rs`; el select "Audiencia" y "Alcance: N" del composer están en `src/muro/composer.rs`). `departments` y `positions` son catálogos con claves por organización; `employees.location` es texto libre. Las reglas de aprobación de licencias son por persona o por área (`leave_approver_rules`). El alcance del modelo de permisos es Propio / Equipo / Empresa. No existe ninguna tabla de grupos, segmentos ni audiencias. La migración más alta es la 0045. Ítems posteriores del backlog que dependen de este módulo: F1-14, F2-04, F2-11 y F3-07.

L3 — Relevamiento de la referencia con Browse, solo lectura (23/12), en la consola de administración:
- Página Segmentación: el título "Segmentación" a la izquierda y a la derecha un botón partido "Nueva segmentación" cuya flecha abre un menú (Nueva segmentación, Carga masiva de segmentaciones, Carga masiva de items, Segmentación masiva de usuarios). Debajo, una grilla de tarjetas, tres por fila, una por eje (en la demo: Área, Jerarquía, Ubicación, Unidad de negocio): el nombre del eje en negrita, abajo "Visibilidad: Todos", un menú de tres puntos arriba a la derecha (Editar, Eliminar); después los valores como píldoras redondeadas de ancho completo, una por fila: el nombre a la izquierda y a la derecha un conteo con ícono de personas (es un botón), un lápiz y un tacho; al pie de la tarjeta, un botón primario de ancho completo "Agregar item" con un ícono de más en un círculo. Las tarjetas de una fila comparten el alto de la más alta. La última celda es una tarjeta vacía de borde punteado con un más y "Nueva segmentación".
- Diálogo "Nueva segmentación": "Nombre" (texto) y "Visibilidad" con un ícono de ayuda cuyo tooltip dice "Determina quién verá este campo en el perfil del usuario", un select con "Todos", "Propio usuario y administradores" y "Sólo administradores"; botones Cancelar y Guardar (deshabilitado hasta que haya un nombre). Editar un eje usa el mismo diálogo.
- Diálogos "Nuevo item" y "Editar item": un campo "Nombre", Cancelar / Guardar. Eliminar un item pregunta "¿Estás seguro que deseas eliminar el item?" con Cancelar / Eliminar.
- El conteo de un valor abre el diálogo "Usuarios de Customer Experience": arriba a la derecha un botón de ícono para agregar una persona, un buscador "Buscar por nombre, usuario o email…", una lista de una columna (cabecera "Usuario") con filas de avatar, nombre, email y un botón X para quitar a la persona del valor, paginada ("Filas por página: 10", "1–10 of 36").
- Selector de audiencia (visto en el editor de noticias, sección "Audiencia"): dos radios, "Todos los usuarios" y "Segmentar", y a la derecha un botón píldora "Alcance: N usuarios" (deshabilitado en 0) que abre un diálogo con la gente alcanzada, agrupada por inicial. Con "Segmentar" y nada elegido, una tira de error: "Si la noticia no es pública debes seleccionar quiénes tienen acceso". Después dos filas: "Segmentación por usuarios", con un buscador de personas, y "Segmentación", con una sección plegable por eje: cabecera con fondo suave, nombre del eje, "(2/4)" (elegidos / total) y una flecha, y adentro una grilla de dos columnas de casillas con los valores.
- Semántica medida: Operaciones → 143; más Customer Experience (mismo eje) → 179; más Buenos Aires (otro eje) → 11. Es unión dentro de un eje e intersección entre ejes. Con "Segmentar", la opción "Destacar en el Inicio" queda deshabilitada con "Solo se pueden destacar noticias para todos los usuarios."
- Lo que Nexo deja afuera y por qué: las tres cargas masivas del menú (ningún issue las pide, así que "Nueva segmentación" es un botón simple), "Segmentación por usuarios" (S5 habla de una combinación de segmentos, no de personas sueltas) y "Destacar en el Inicio" (Nexo no tiene esa opción).

L4 — Valores por defecto del padre para lo que los issues dejan abierto, salvo que el usuario diga otra cosa:
- Los ejes de sistema no se renombran ni se eliminan, y sus valores se administran donde ya viven (Áreas y Puestos en Ajustes; Sedes recibe el mismo tipo de catálogo). La pantalla Segmentación los muestra con sus conteos y enlaza ahí.
- Los ejes propios y sus valores se crean, renombran y eliminan en la pantalla Segmentación.
- Eliminar un valor o un eje se rechaza mientras tenga personas o lo use una audiencia (la regla del repo: nunca en cascada), con el conteo en el mensaje.
- Cada eje tiene una visibilidad (Todos / La propia persona y administradores / Solo administradores) que decide quién ve ese valor en el perfil de una persona. Los ejes de sistema son «Todos».
- Los valores de una persona en los ejes propios se asignan desde el diálogo de personas del valor y desde el perfil de usuario del administrador.
- Semántica de la audiencia, como en la referencia: cualquiera de los valores elegidos dentro de un eje y todos los ejes con algo elegido a la vez (O dentro de un eje, Y entre ejes). Las personas inactivas nunca cuentan.
- Una publicación existente para un área pasa a ser una audiencia con ese único valor de Área.
- El selector de audiencia no incluye elegir personas sueltas, ni "Destacar", ni notificaciones por email o push.
- Sin carga masiva.
- Un permiso nuevo, solo de administradores, protege la administración de la segmentación.
- Navegación: Personas › Segmentación en la consola.

L5 — Diseño (23/12): `design/segmentacion/` con cuatro tableros, pendientes del OK del usuario: `01-segmentacion.html`, `02-personas-de-un-valor.html`, `03-selector-de-audiencia.html` y `04-segmentos-en-el-perfil.html`.

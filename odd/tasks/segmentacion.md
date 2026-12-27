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

S7 — Aprobación del diseño (decisión del usuario, 23/12, pregunta y opción elegida, verbatim): «Los cuatro tableros de Segmentación están abiertos en el canvas (pantalla de segmentación, personas de un valor, selector de audiencia y segmentos en el perfil). ¿Los aprobás para implementar?» — «OK, implementá».

S8 — Borrar o archivar un valor (decisión del usuario, 23/12, verbatim): «Hoy en Nexo una publicación no se puede editar ni borrar. Si un valor (por ejemplo «Proyecto Norte») se usó como audiencia de una publicación, ¿se puede borrar después?» — «No se borra, pero se puede archivar (recomendado)». La opción (verbatim): «Un valor archivado deja de ofrecerse para personas y audiencias nuevas, y las publicaciones viejas lo siguen mostrando. Sin personas ni publicaciones, sí se borra.»

S9 — Segmentaciones que puede usar un colaborador (decisión del usuario, 23/12, verbatim): «Cuando un colaborador publica en el Muro, ¿con qué segmentaciones puede armar la audiencia?» — «Solo las visibles para todos (recomendado)». La opción (verbatim): «Las segmentaciones privadas (solo administradores o la propia persona) no se le ofrecen, así no se filtra quién pertenece a cada una.»

S10 — El autor y su publicación (decisión del usuario, 23/12, verbatim): «Si alguien publica para una audiencia en la que no está (por ejemplo RR.HH. publica para Depósito), ¿ve su propia publicación en el Muro?» — «Sí, el autor siempre ve lo suyo (recomendado)». La opción (verbatim): «Evita que parezca que la publicación se perdió.»

## Tasks

- T1 | S1, S2, S6 | padre + worker | hecho (commit `c921078`; tableros aprobados por el usuario el 23/12) — Relevamiento de la referencia y diseño, con OK del usuario.
- T2 | S3 | worker | hecho (commit `cd2951f`) — Sedes como catálogo (hoy `employees.location` es texto libre), igual que se hizo con los puestos. Risk: item 1.
- T3 | S1, S3, S4, S8 | worker | hecho (commit `553542b`) — Modelo de ejes y valores, con Área, Puesto y Sede como ejes de sistema (#101). Risk: item 1 y 2.
- T4 | S1, S8 | worker | hecho (commit `b3add5c`) — Pantalla de Segmentación: tarjetas por eje, valores con conteo, personas de un valor (#101).
- T5 | S2, S5, S9, S10 | worker | hecho (commit `344a3d9`; correcciones `9a25c2f` y `8332483`) — Selector de audiencia y su adopción en Muro y Noticias (#102). Risk: item 1 y 3.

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

L6 — Aprobación y decisiones (23/12): el usuario aprobó los cuatro tableros (S7) y contestó tres preguntas (S8, S9 y S10). Valores por defecto del padre para las dos que no se preguntaron: la lista de personas alcanzadas es para administradores y un colaborador ve solo el número, como hoy; una publicación cuya audiencia usa una segmentación privada muestra «Audiencia segmentada» a quien no puede ver esa segmentación, nunca el nombre del valor. Desvío respecto de los tableros, a implementar en T4: el tablero 01 dibuja el borrado rechazado sin alternativa; con S8, el rechazo ofrece «Archivar».

L7 — T2 (23/12): sedes como catálogo, igual que los puestos (L15 de `odd/tasks/usuarios-roles-ajustes.md`).
- Migración `0046_locations.sql`: catálogo `locations` por empresa, `employees.location_id` con clave compuesta por empresa (sin cascada) y relleno desde `employees.location` con las reglas de la 0041 (sin distinguir mayúsculas ni espacios repetidos; gana la escritura que usan más legajos; empate: la primera en orden de bytes). `employees.location` queda sincronizado como texto para mostrar. A diferencia de los puestos, un texto en blanco pasa a NULL: es "sin sede".
- Se generalizó el catálogo de Áreas y Puestos (`src/settings/catalog.rs`, `catalog_page.rs`) con una tercera lista, sin cambiar el comportamiento de las otras dos. Ajustes suma la pestaña Sedes (`?tab=sedes`, `&sede=nueva`, `&sede=<id>`) con los estados, los textos y el permiso de Puestos; el nombre visible de ese permiso pasa a "Administrar áreas, puestos y sedes" y su clave no cambia.
- El formulario del legajo elige la sede de un select con "Sin sede" (campo `location_id`). Quien manda la sede como texto (`input[location]`) sigue funcionando: una sede del catálogo es esa y otra se suma. Una sede ajena, desconocida o inválida se rechaza con "La sede seleccionada no existe.".
- Usuarios suma el filtro Sede (`?sede=`), que el tablero no dibuja: lo necesita el enlace a las personas de una sede, y vale también para el CSV.
- El perfil público lee el mismo texto y no cambió. El directorio, el organigrama y las columnas del CSV no muestran la sede, y el alta de usuario no la pide: no se agregó en ninguno. La semilla de demo usa sedes del catálogo.
- Abierto: archivar una sede en uso (S8) queda para T3 y T4; hoy el borrado se rechaza como en Puestos.
- Para revisar en el navegador: crear, renombrar y eliminar una sede; el rechazo por estar en uso y su enlace a las personas; el select de sede en el perfil de usuario; el filtro Sede en Usuarios (abrir, buscar, Aplicar y Limpiar) y que la fila de filtros, con un botón más, entre bien en pantallas angostas.

L8 — T3 (23/12): el modelo de ejes y valores y sus funciones de servidor, sin pantallas.
- Review `review-601ad34bce901774` de `cd2951f`: aprobada el 23/12, después de corregir la configuración de los modelos revisores, con tres sugerencias que se cierran acá:
  - R2-001: en `src/settings/catalog.rs`, la búsqueda interna de la entrada de un legajo recibe un tipo que solo tiene Puesto y Sede; con un área no compila.
  - R2-002: los filtros Puesto y Sede de Usuarios se validan con una sola función.
  - R3-001: esos filtros aceptan un nombre de cualquier largo. Las columnas de los catálogos no tienen tope y las migraciones 0041 y 0046 trajeron los nombres como estaban, así que se quitó el tope de 200 caracteres por nombre (y sus dos mensajes); sigue el de 50 nombres por filtro.
- La unidad la empezó un worker, quedó interrumpida al cerrarse la sesión del padre y la terminó otro sobre ese árbol sin verificar: compilaba y sus tests enfocados pasaban. Se conservó. Se agregaron el cierre de las tres sugerencias y el test de una asignación que espera a que se archive o borre su valor; los tests de concurrencia pasaron de esperar un tiempo fijo a esperar el bloqueo en la base.
- Migración `0047_segments.sql`, aditiva, tres tablas vacías: `segment_axes` (nombre, visibilidad, posición), `segment_values` (nombre, posición, `archived_at`) y `employee_segments`, cuya clave primaria es empresa, persona y eje: un valor por eje (S4). Todas las claves llevan la empresa, y la del valor también su eje; nada borra en cascada desde un eje, un valor o una persona. Área, Puesto y Sede no se copian: siguen en `departments`, `positions` y `locations`.
- `src/segments.rs`: un modelo de lectura único (`ssr::axes`) con claves tipadas (`AxisKey`, `ValueKey`): Área, Puesto, Sede y después los ejes propios por posición. Los valores de sistema van por nombre, como en Ajustes; los propios, por posición, con los archivados al final.
- Regla de conteo: `people_total` cuenta todos los legajos con el valor, activos o no (lo mismo que muestra Ajustes, y lo que impide borrar); `people_active`, solo los activos (a quienes llega una audiencia).
- Permiso nuevo `usuarios.segmentacion`, en el módulo Usuarios, solo de Administrador: "Administrar la segmentación" — "Crea, edita, archiva y borra segmentaciones y sus valores, y define el valor de cada persona.". Protege las once funciones de servidor. La migración no lo inserta: Administrador tiene todos los permisos por definición y nunca se guardan.
- Quién ve: `may_see` es la única regla y `ssr::person_segments` la aplica; lo que no se puede ver no viene en la respuesta. Un líder es un colega más. Sin el permiso del directorio, una persona ve solo lo suyo.
- Decisiones que las specs no fijan:
  - nombres de hasta 60 caracteres, como los catálogos de Ajustes;
  - el nombre de un valor archivado sigue ocupado, y un valor archivado se puede renombrar;
  - borrar un eje sin personas borra también sus valores;
  - quitar a una persona de un valor que ya no tiene se rechaza, sin tocar el que tenga;
  - los valores de una persona desactivada los ve solo Administrador: para los demás no está, igual que en el directorio.
- Queda para T4: la pantalla, la entrada en la navegación, el rechazo que ofrece «Archivar», y los segmentos en el perfil (`person_segments` todavía no tiene función de servidor). Queda para T5: que `value_in_use` cuente también las publicaciones, y los textos de rechazo que las nombren; la semántica de audiencia; y no ofrecer valores archivados.

L9 — T4 (23/12): la pantalla de Segmentación, las personas de un valor y los segmentos en los dos perfiles. Falta la revisión en un navegador.
- Página `/admin/segmentacion` (`src/segments/page.rs`), en Personas › Segmentación, solo con `usuarios.segmentacion`: una tarjeta por eje (Área, Puesto y Sede con «De sistema» y el enlace a su pestaña de Ajustes; después los propios), seis valores y «Ver N más», y la tarjeta punteada. Los diálogos de crear, editar y eliminar llaman a las funciones de T3 y muestran el rechazo en el lugar. Un valor archivado lleva la marca «Archivado» y «Desarchivar», después de los activos.
- Conteo: cada valor muestra `people_total` (L8), una línea de la página lo dice, y donde hay personas desactivadas lo dicen el nombre accesible del conteo y el diálogo («12 personas, 1 desactivada»).
- Personas de un valor (`src/segments/people_dialog.rs`), en la URL: `?ver=<valor>`, `&agregar=si`, `&buscar=<texto>`. El valor se escribe `area.<id>`, `puesto.<id>`, `sede.<id>` o `<id del eje>.<id del valor>`. Quien ya tiene otro valor del eje se pasa después de confirmar; un valor de sistema es de solo lectura y lleva al perfil de cada persona; a uno archivado no se le agrega a nadie.
- Perfil de la consola: la tarjeta «Segmentación» en Trabajo (`&editar=segmentacion`), con un cambio por eje; un rechazo se ve en su select y no frena a los demás. Perfil público: la tarjeta aparece solo si hay algo que quien mira puede ver.
- Tres funciones de servidor nuevas: `value_candidates` y `person_axes` (con `usuarios.segmentacion`) y `public_segments` (con `usuarios.ver_directorio`). La última responde `null` donde el perfil no muestra a nadie, y lo que quien mira no puede ver no viene en la respuesta.
- Kit: `DialogPanel` (diálogo con su propia composición, a pantalla completa en el teléfono). Con un diálogo sobre otro, Escape y Tab los atiende solo el de arriba, y cerrar ese no libera el desplazamiento de la página. Escape en un buscador con texto lo borra sin cerrar el diálogo.
- Desvíos de los tableros:
  - 01: el borrado rechazado de un valor ofrece «Archivar» (S8, L6). La visibilidad es el select del kit, con la ayuda siempre a la vista y el detalle de la opción elegida, en lugar de una lista propia y un globo. Un eje con valores que nadie tiene se puede eliminar y el diálogo dice cuántos se van con él.
  - 02: los textos no declinan el nombre del eje, que lo elige cada empresa: «Sin valor de Convenio», «¿Cambiar el valor de Convenio de Nicolás Paz?», «Cambiar valor». El pie de la lista es el del kit («Cargar más», «10 de 31», «Volver arriba»). Los avisos van dentro del diálogo, no flotando. La búsqueda para agregar muestra diez personas y dice si hay más.
  - 04: en el formulario, la visibilidad va como texto bajo cada select, sin el ícono.
- Decisiones: los diálogos de crear, editar, eliminar y confirmar no están en la URL, como los de borrado de Ajustes. «Cargar más» repite las reglas de la lista del directorio en un tipo propio: `src/people/page.rs` está atado a sus filas y quedaba fuera de lo permitido en esta unidad.
- Abierto: los textos que hablan de publicaciones (subtítulo, conteo, eliminar, cambiar, quitar) valen desde T5. Si alguien recibe otro valor entre la búsqueda y «Agregar», se lo pasa sin el aviso: `assign_person` no recibe qué valor se esperaba.
- Para revisar en el navegador, a 1440 × 900 y a 390 × 844:
  - carga completa sin errores en la consola de `/admin/segmentacion`, `?ver=` (propio, de sistema, vacío, archivado, inexistente), con `&buscar=`, con `&agregar=si` y con las dos; y de `/admin/usuarios?perfil=<id>&seccion=trabajo`, también con `&editar=segmentacion`;
  - crear, renombrar, cambiar la visibilidad, archivar, desarchivar y eliminar; un nombre repetido y su error al seguir escribiendo; Enter en el formulario;
  - «Ver N más» y que siga abierta después de un cambio;
  - buscar, borrar la búsqueda, «Cargar más», «Reintentar», agregar, cambiar y quitar, con el aviso y los conteos nuevos sin recargar;
  - el foco al abrir, al pasar a agregar, al volver, al confirmar y al cerrar; Tab y Escape con un diálogo sobre otro; que la página de atrás no se desplace;
  - Atrás y Adelante entre la página, la lista, la búsqueda y agregar;
  - «Ver las N personas» desde el borrado rechazado;
  - la tarjeta del perfil: guardar varios ejes, un rechazo parcial, dejar «Sin asignar», conservar un valor archivado;
  - el perfil público como compañero, propio y administrador.

L10 — Seguimientos de T4 (23/12), antes de T5. La revisión `review-949174eb443ffbd5` aprobó T3 (`553542b`) sin observaciones.
- `assign_person` recibe el valor con el que quien llama vio a la persona en ese eje (o ninguno). Si cambió cuando se escribe, no mueve a nadie y responde qué tiene ahora: el diálogo de personas vuelve a mostrar el aviso de S4 con ese valor, y la tarjeta del perfil lo dice bajo su select. Con dos asignaciones a la vez queda la primera (antes, la última). Cierra el punto abierto de L9.
- Perfil de la consola: sus dos recursos se crean en la página de Usuarios antes de la lista (`ProfileData`), por el defecto 7 de L16 de `odd/tasks/personas.md`. Una prueba compara los números de los recursos en la página servida; que hidrate solo lo muestra un navegador. El alta de usuario (`?alta=usuario`, `src/employees/new_user_page.rs`) todavía crea el suyo después de la lista: no se tocó.
- `Paging` («Cargar más») pasó a `src/ui/paging.rs` y lo usan el directorio, las personas de un valor y las personas alcanzadas; las pruebas de los dos primeros no cambiaron.
- `src/employees.rs`, `src/settings/catalog.rs` y `src/settings/catalog_tests.rs` se sumaron a lo permitido, con OK del padre: el primero crea los recursos del perfil; los otros dos leían o escribían `posts.department_id`.

L11 — T5 (23/12): audiencias por segmento en Muro y Noticias. Falta la revisión en un navegador.
- Migración `0048_audiences.sql`: `audiences` y `audience_values` (un valor por fila: área, puesto, sede, o un valor propio con su eje; todo con la clave de la empresa) y `posts.audience_id`; NULL es toda la empresa. Cada publicación para un área pasó a una audiencia con ese único valor. Una para un área de otra empresa, que ninguna escritura guardaba, queda en una audiencia sin valores, que no alcanza a nadie. `posts.department_id` se eliminó: la audiencia es la única fuente.
- Un solo predicado (`in_audience`, en `src/segments/audience/ssr.rs`) decide el alcance, la lista de personas y los feeds: alguno de los valores marcados en cada eje con algo marcado; quien no tiene valor en uno de esos ejes queda afuera; solo personas activas.
- Quién lee, reacciona y comenta: las personas de la audiencia, el autor siempre (S10) y el Administrador, que sigue viendo todas las de su empresa, como antes. Una cuenta sin legajo sigue leyendo solo lo que es para toda la empresa.
- Quién elige (S9): el Administrador, cualquier eje; los demás, solo los visibles para todos. Un valor ajeno, desconocido o de un eje privado se rechaza igual («El valor no existe.»); uno archivado, con su motivo; una combinación que no alcanza a nadie no se publica. Un rechazo no escribe nada.
- Qué dice cada publicación: «Toda la empresa», los valores por eje, o «Audiencia segmentada» si usa un eje que no es para todos y quien lee no es Administrador, aunque sea el autor o esté en ella. Los nombres no vienen en la respuesta.
- Un valor o un eje que usa una publicación no se borra y el rechazo dice cuántas son; en Ajustes, lo mismo para áreas, puestos y sedes. El texto de un valor ya archivado no ofrece archivarlo otra vez.
- Selector (`src/segments/audience_picker.rs`): en Noticias, dentro del editor; en el Muro, en un diálogo que se abre desde el botón de la audiencia. El alcance se pide 300 ms después del último cambio y una respuesta de una selección anterior se descarta. La lista de personas es solo del Administrador, de a 50.
- Funciones de servidor: `audience_options` (reemplaza a `community_departments`), `audience_reach` (antes en `src/muro/data.rs`) y `reached_people`.
- Expectativas de pruebas anteriores que cambiaron:
  - Muro: el select de área es un botón con diálogo; «Toda la comunidad» es «Toda la empresa»; el alcance de un área de otra empresa se rechaza (antes, 0); la prueba de `reach_for` por área la reemplaza la tabla de `src/segments/audience_tests.rs`.
  - Publicar a un área ajena o desconocida: «El valor no existe.» (antes, «Esa área no existe.»).
  - Asignaciones a la vez: queda la primera (L10).
  - Permisos: las filas de las funciones que cambiaron de lugar, más `reached_people`.
  - Migraciones: `verifier_probes` acepta que se vaya exactamente `posts.department_id`; `tenant` compara el resto de `posts` y aparte que lo que era para todos siga siéndolo.
- Desvíos del tablero 03: las personas alcanzadas van con «Cargar más». Si el alcance no se puede leer, lo dice y ofrece «Reintentar» (el tablero no lo dibuja). Mientras se calcula, «Alcance: …» y no se puede publicar.
- Decisiones: después de publicar en el Muro queda elegida la misma audiencia, como antes, dicha en su botón; el editor de Noticias vuelve a empezar. Reaccionar en Noticias ya no borra lo que se estaba escribiendo.
- Abierto: una publicación sigue sin poder editarse ni borrarse, así que un valor usado en una no se borra nunca, solo se archiva (S8).
- Para revisar en el navegador, a 1440 × 900 y a 390 × 844 (T2 a T5). De T4, la lista de L9 completa. Además:
  - T2: crear, renombrar y eliminar una sede en Ajustes, el rechazo por personas y por publicaciones, el select de sede del perfil y el filtro Sede de Usuarios;
  - carga completa sin errores en la consola de `/admin/usuarios?perfil=<id>&seccion=trabajo`, con y sin `&editar=segmentacion`, `/panel/muro` y `/panel/noticias`, como administrador y como colaborador;
  - pasar a una persona que cambió de valor en otra pestaña: el aviso vuelve a aparecer con el valor nuevo;
  - Muro: abrir el diálogo, elegir en uno y en dos ejes, el alcance al marcar rápido, nada elegido, nadie, «Usar esta audiencia», Cancelar, Escape y volver a abrir con lo elegido; publicar y leerlo como miembro, como autor de afuera, como otro colaborador y como administrador;
  - Noticias: lo mismo dentro del editor, el motivo junto al botón, y que reaccionar no borre lo escrito;
  - «Ver quiénes»: la lista por inicial, «Cargar más», cerrar y que el foco vuelva; sobre el diálogo del Muro, que Escape cierre solo la lista;
  - un colaborador: sin ejes privados, el alcance como texto y «Audiencia segmentada» en una publicación con un eje privado;
  - radios y casillas con el teclado, secciones que abren y cierran, y el selector a pantalla completa en el teléfono;
  - borrar un valor que solo usa una publicación: el rechazo y «Archivar».

L12 — Suite y revisión nativa de T4 y T5 (23/12).
- Suite completa corrida por el padre sobre `344a3d9`: 1822 + 5 + 6 pruebas pasaron (1 ignorada), 0 fallaron.
- T4 (`b3add5c`) y T5 (`344a3d9`) superaban, cada uno, el presupuesto de contexto del revisor. Se revisaron en partes, con árboles finales idénticos, en un worktree aparte:
  - T4, código: `review-c0124d4c684944ce`, aprobada (3 lentes y 1 validador).
  - T4, pruebas: `review-9b67d61bcb52258e`, aprobada (1 lente).
  - T5, interfaz: `review-443f5be8ad06e6ca`, aprobada (2 lentes).
  - T5, pruebas nuevas: `review-801236d199a2692b`, aprobada (1 lente).
  - T5, servidor: `review-44fe290012d1185b`, queda abierta en `correction_required` (3 lentes y 1 refutador). Su único bloqueo es que la parte del servidor no compila sin la de la interfaz: es un efecto del corte, no del código. Sus otras observaciones no bloqueaban y se corrigieron en `9a25c2f`.

L13 — Primera revisión en un navegador (23/12): Chrome sin ventana, por DevTools, a 1440 × 900 y a 390 × 844, con la imagen de `344a3d9`.
- Las reglas de audiencia, privacidad y permisos se cumplieron.
- Defectos encontrados:
  - `/admin/usuarios?alta=usuario` no responde después de una carga completa (panic al hidratar);
  - el error de nombre repetido no se borra;
  - a 390, `/admin/usuarios` mide 646 px de ancho, los menús de los filtros quedan fuera de la pantalla y la barra superior de la consola mide 420 px;
  - el foco se pierde después de renombrar, eliminar o quitar.

L14 — Correcciones de Segmentación (23/12), commit `9a25c2f`. Revisión `review-acbd15e87145e1d1`, aprobada (2 lentes).
- Una publicación enviada desde una página vieja que nombra un área se rechaza; con el área en blanco, se publica para toda la empresa.
- El editor de Noticias se puede seguir usando cuando no se pueden leer los segmentos.
- Los valores de una audiencia van sin repetidos y con un tope de 200.
- Los pedidos de alcance van numerados, y cada respuesta queda atada al diálogo que la pidió.
- El rechazo por estar en uso se distingue de las demás fallas.
- El error de nombre repetido se borra. Un cambio que no se hizo se avisa después de cerrar el diálogo. El foco vuelve después de renombrar, eliminar y quitar.

L15 — Correcciones de Usuarios (23/12), commit `8332483`. Revisión `review-7f8bdc5205f619a1`, aprobada (2 lentes).
- El recurso del alta se crea antes de la lista (`WizardData` en `LegajosPage`). Cierra lo que L10 dejó sin tocar.
- A 390: los textos ocultos de la tabla de usuarios quedan dentro de su área de desplazamiento, los menús de los filtros, dentro de la pantalla, y la barra superior es más compacta por debajo de `sm`.
- El editor del Muro se puede seguir usando cuando no se pueden leer los segmentos.
- Suite completa corrida por el padre sobre `8332483`: 1839 + 5 + 6 pruebas pasaron (1 ignorada), 0 fallaron.

L16 — Segunda revisión en un navegador (23/12), con la imagen de `8332483`, en los dos tamaños.
- El alta de usuario carga y funciona después de una carga completa, y el error de nombre repetido se borra.
- A 390, Usuarios no desborda (lista, perfil y alta), los menús de los filtros quedan entre x = 49 y x = 353, y la barra superior entra en reposo y con el reloj en marcha. El diálogo de audiencia ocupa los 390 × 844.
- Publicar desde una página vieja se rechaza y no escribe nada.
- La pasada de regresión sobre audiencias y permisos salió limpia. S1 a S5 y S8 a S10 se cumplen.

L17 — Seguimientos abiertos (23/12), sin hacer:
- El foco cae en el cuerpo de la página después de «Desarchivar» (`src/segments/page.rs`) y después de cerrar el alta de usuario con su X.
- Escape no hace nada en un menú de filtro recién abierto con el mouse.
- Después de un rechazo del servidor por estar en uso, un intento fallido de archivar pierde la opción de archivar.
- El Muro descarta la causa cuando no se pueden leer los segmentos (no queda en el log).
- Dos pruebas por reforzar: que quien solo puede publicar noticias publique de verdad, y el paso de `unavailable` desde el editor del Muro al diálogo de audiencia.
- `HoldersPaging` duplica la paginación genérica.
- `posts.department_id` se elimina sin una ventana de compatibilidad: es aceptable porque Nexo nunca estuvo en producción.
- Los rechazos responden HTTP 500.
- Nunca se revisó: «Cargar más» y «Reintentar» en un navegador, Safari, Firefox ni un lector de pantalla.

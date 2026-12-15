# Usuarios, roles y ajustes

Módulo de la consola de administración (issues #98, #99, #100, #103, #104, #105, #106, #107; #101 y #102, segmentación, quedan fuera de alcance), elegido por el usuario el 14/12. Misma regla que Asistencia: replicar la referencia pantalla por pantalla con identidad Nexo, diseño primero y con OK del usuario.

## Specs

Los cuerpos de los issues no traen criterios de aceptación: S1–S8 citan, verbatim, su línea "Alcance".

S1 — Usuarios en la consola admin (issue #98, F1-57): "`/admin/usuarios`: avatar, fechas, estado con fecha de cambio, filtro por estado, total y paginación en el servidor".

S2 — Export del padrón (issue #99, F1-58): "Descarga CSV de usuarios con los filtros aplicados".

S3 — Invitación por email (issue #100, F1-59): "Estado "sin ingresar", token de invitación y recordatorio; split button crear/invitar/recordar".

S4 — Ajustes generales del tenant (issue #103, F1-62): "`/admin/ajustes`: nombre, email de soporte, idioma, zona horaria y barra de guardado fija".

S5 — Áreas y puestos (issue #104, F1-63): "ABM de áreas y tabla de puestos que normaliza el texto libre del legajo".

S6 — Marca de la organización (issue #105, F1-64): "Logo y color primario aplicados vía variables CSS en ambos shells".

S7 — Modelo de roles y permisos (issue #106, F1-65): "Roles con permisos módulo × acción × alcance; los tres roles actuales como roles de sistema".

S8 — Pantalla de roles (issue #107, F1-66): "`/admin/roles`: listado, editor de permisos y miembros".

S9 — Alcance de roles y permisos (decisión del usuario, 14/12, pregunta y opción elegida, verbatim): «Roles y permisos (#106, #107): ¿qué alcance querés? Hoy hay tres roles fijos (Admin, Líder, Colaborador) usados en unos diez módulos. Es la parte de mayor riesgo del módulo.» — «Tres roles de sistema con permisos editables».

S10 — Invitación (decisión del usuario, 14/12, verbatim): «Invitación de usuarios (#100): la app hoy no envía correos ni tiene proveedor configurado. ¿Cómo la resolvemos?» — «Enlace de invitación copiable, sin correo por ahora».

S11 — Marca (decisión del usuario, 14/12, verbatim): «Marca de la organización (#105): la app todavía no tiene dónde guardar archivos. ¿Qué hago con el logo?» — «Solo color de marca ahora, logo después».

S12 — Relevamiento de la referencia (decisión del usuario, 14/12, verbatim): «Para replicar las pantallas necesito ver las de la referencia (usuarios y su detalle, alta, ajustes, roles). La vez pasada el detalle y el alta de usuario no se pudieron capturar. ¿Cómo seguimos?» — «Las recorro yo con Browse en tu navegador».

S13 — Roles acumulativos (decisión del usuario, 14/12, pregunta y opción elegida, verbatim): «¿Los roles se acumulan? Hoy cada usuario tiene un solo rol guardado. La referencia los acumula: todos son Colaborador, quien tiene gente a cargo es además Líder, y Administrador se asigna a mano.» — «Sí, acumulativos y Líder automático».

## Tasks

- T1 | S1–S8, S12 | padre | hecho (commit `886fea9`; relevamiento y ocho tableros en `design/usuarios-roles-ajustes/`, aprobados por el usuario el 14/12) — Relevamiento de la referencia con Browse (solo lectura) y diseño con gentle-design, con OK del usuario.
- T2 | S1 | worker | en curso (handoff del tablero `01-usuarios-lista.html`) — Usuarios en la consola admin (#98): filtros, estado con fecha, paginación en servidor.
- T3 | S2 | worker | en curso (handoff del tablero `01-usuarios-lista.html`) — Export del padrón (#99).
- T4 | S4 | worker | pendiente — Ajustes generales del tenant (#103).
- T5 | S5 | worker | pendiente — Áreas y puestos (#104).
- T6 | S6, S11 | worker | pendiente — Color de marca, sin logo (#105).
- T7 | S7, S9 | worker | pendiente — Modelo de permisos aditivo con los tres roles de sistema (#106). Risk: item 2.
- T8 | S8, S9 | worker | pendiente — Pantalla de roles (#107).
- T9 | S7, S9 | worker | pendiente — Migrar los guards módulo por módulo al modelo nuevo. Risk: item 2 y 3.
- T10 | S3, S10 | worker | pendiente — Invitación con enlace copiable y alta de contraseña (#100). Risk: item 2.

## Log

L1 — Pedido del usuario (verbatim, 14/12): «ok sigue? que otro moduelo? que mas?», y la selección «Usuarios, roles y ajustes».

L2 — Relevamiento de solo lectura (14/12): `/admin/usuarios` existe como `LegajosPage`, con búsqueda en el cliente, sin filtros, paginación ni fecha de estado; `employees.status` solo active/inactive; no hay envío de correo ni configuración SMTP, ni flujo de alta de contraseña; `organizations` tiene name, slug y time_zone (la zona se edita hoy desde la pantalla de políticas de vacaciones); `departments` existe sin ABM y `employees.position` es texto libre; los tokens usan `@theme static`, así que el color de marca se puede pisar en tiempo de ejecución; no hay almacenamiento de archivos; el rol es un enum en `users.role` con un CHECK de tres valores, guard `require_any_role` con bypass de Admin, más comparaciones directas `role == Admin` en varios módulos; las notas de la referencia están en `research/humand/admin.md` §2.1, §15.1 y §15.2 (el detalle y el alta de usuario no se capturaron; la apariencia solo se infirió); todavía no hay diseños para estas pantallas.

L3 — Preguntas abiertas para el usuario: alcance de los permisos (por área, por reportes, por segmento); si la zona horaria pasa a la pantalla de ajustes; idiomas; columnas sensibles en el export; un usuario sin legajo; baja programada; uno o varios roles por usuario.

L4 — Browse estaba desconectado el 14/12 (navegador emparejado sin conexión); el relevamiento espera a que el usuario lo abra.

L5 — Relevamiento de la referencia con Browse (solo lectura, 14/12; 47 capturas locales fuera del repo). Usuarios: título con descripción, botón Nuevo usuario con menú (crear, invitar, enviar recordatorio de ingreso) y un menú de acciones masivas (altas, bajas, asignar áreas, puestos, jefes y aprobadores, eliminar); tarjeta con filtros Estado (Activado, Sin ingresar, Desactivado; Limpiar y Aplicar), Departamento y Puesto con buscador, Más filtros y descarga; buscador por nombre, usuario o email; total; tabla con avatar, nombre, email y usuario, fecha de creación ordenable, fecha de contratación, estado con la fecha del cambio y una ayuda que explica los tres estados; menú de fila Ver perfil, Restablecer contraseña, Desactivar y Eliminar; Cargar más con "10 de N". Alta: asistente de 5 pasos a pantalla completa (obligatoria con usuario y contraseña con Copiar para compartir; general; trabajo con puesto, área, jefe directo, aprobador y métodos de acceso; segmentación; revisión con el avance del perfil y Editar datos), y Crear usuario habilitado desde el paso 1. Invitar: diálogo con un email. Perfil: volver, Acciones sobre el usuario, menú de secciones, cabecera con foto y portada, tarjetas de solo lectura con Editar, trabajo con historial de puestos y Agregar puesto, roles con Todos/Asignados/No asignados y tarjetas con Predefinido. Ajustes: pestañas General, Términos y Condiciones, Permisos, Perfiles, Departamentos y Puestos; General con nombre, email de soporte, idioma, zona horaria, moneda, apariencia (logos y color de la comunidad con vista previa), SSO y Guardar; Departamentos y Puestos con lista, buscador, vacío y formulario a pantalla completa (nombre y descripción opcional con contador). Roles: lista con buscador, filtro de estado, Crear rol personalizado y tutorial; tabla con Predefinido, miembros, estado y fecha; detalle en panel (Asignación y Permisos) y editor a pantalla completa (Información básica, Asignación automática con criterio, Permisos Específicos con interruptor, selección de permisos por módulo con explicación y superficie App o Back office, y alcance sobre reportes directos e indirectos). Nexo replica la estructura, el orden, la densidad y los flujos con su kit y su texto, y deja afuera, por S9–S11 y por no existir en Nexo: segmentación, sedes y regiones, campos personalizados, salario, PIN de kiosco, reconocimiento facial, redes sociales, SSO, Términos y Condiciones, Perfiles, moneda, logo (S11), roles personalizados y su borrado (S9), Más filtros, las acciones masivas (solo queda la descarga CSV de S2), foto y portada del perfil (no hay almacenamiento de archivos) y Eliminar usuario (S1–S3 no lo piden). Cambia de la referencia: el recordatorio por correo pasa a enlace copiable (S10), "Departamentos" se llama "Áreas", el email es el usuario para ingresar, el alta tiene 4 pasos y la página pública para elegir la contraseña se suma al diseño.

L6 — Diseño `design/usuarios-roles-ajustes/` (T1), réplica con identidad Nexo y estados por ancla: `01-usuarios-lista.html`, `02-crear-usuario.html`, `03-invitar-y-acceso.html`, `04-perfil-de-usuario.html`, `05-ajustes-generales.html`, `06-areas-y-puestos.html`, `07-roles-lista.html` y `08-rol-editor.html`. Manifiesto en `design/usuarios-roles-ajustes/design.json`. Cada tablero se abrió en Chrome sin interfaz a 1440×900 en todos sus estados (68), sin errores de consola, sin desborde horizontal ni textos cortados; la página pública de `03` también a 390 px. Espera el OK del usuario; las preguntas que deja abiertas van al usuario por el padre.

L7 — Respuestas del usuario a un formulario de cuatro preguntas (14/12, verbatim, pregunta — respuesta): «Los ocho tableros están en el canvas […] ¿los aprobás para implementar?» — «OK, implementá»; «¿Los roles se acumulan? Hoy cada usuario tiene un solo rol guardado. La referencia los acumula: todos son Colaborador, quien tiene gente a cargo es además Líder, y Administrador se asigna a mano.» — «Sí, acumulativos y Líder automático» (S13); «¿Sobre quién actúa un líder? Hoy en Nexo es solo sus reportes directos. La referencia ofrece además «directos e indirectos» (toda la cadena hacia abajo).» — respuesta libre «no entiendo el alcanza hace pregunta mas detallada y recomendame que seria mejor»; «El perfil de la referencia muestra el historial de puestos de cada persona (puesto, desde, hasta). El issue solo pide el catálogo de puestos. ¿Lo incluyo?» — respuesta libre «tambien explicame mejor y recomendame la mejor opcion». Consecuencias: los diseños quedan aprobados; los roles son acumulativos (todos son Colaborador, Líder se deriva de tener reportes directos y Administrador se asigna a mano), lo que reemplaza en T7 el modelo de un solo valor en `users.role`. Las dos últimas se le explicaron al usuario con una recomendación (por ahora solo reportes directos; solo el puesto actual, sin historial) y siguen esperando respuesta: hasta entonces T5 construye solo lo que comparten las dos opciones y T7 mantiene "reportes directos".

L8 — Valores por defecto del padre para las preguntas menores que dejan los diseños, salvo que el usuario diga otra cosa: los permisos de Administrador son fijos (no se editan), siempre tiene que quedar al menos un administrador y un administrador no puede quitarse su propio rol de Administrador; el enlace de invitación dura 7 días y el de restablecer contraseña 24 horas, los tokens se guardan hasheados, así que "copiar de nuevo" emite un enlace nuevo e invalida el anterior, y la contraseña actual sigue sirviendo hasta que se use un enlace de restablecimiento; la invitación pide nombre, apellido y email; la contraseña tiene un mínimo de 8 caracteres; el campo de idioma se muestra de solo lectura con "Español (Argentina)" hasta que exista un segundo idioma; navegación: Personas › Roles y permisos y Organización › Ajustes. Abiertas: qué pasa con los reportes directos y las aprobaciones pendientes de un líder que se desactiva (hoy solo hay un aviso); unir puestos duplicados que vienen del texto libre.

L9 — Handoff desde el tablero (pedido del usuario, 14/12, verbatim): "Implement the design artboard design/usuarios-roles-ajustes/01-usuarios-lista.html". Es la pantalla de T2/T3, marcada en curso en el canvas. En esta unidad no salen las entradas Crear / Invitar del menú "Nuevo usuario" ni "Restablecer contraseña" (llegan con T10 y el asistente de alta), por "solo controles con funcionalidad real".

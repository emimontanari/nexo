# Humand — lado colaborador: análisis pantalla por pantalla

Benchmark funcional y de UI del lado colaborador de Humand (`app.humand.co`) contra Nexo. Documento de la tarea T2 de [`odd/tasks/humand-benchmark.md`](../../odd/tasks/humand-benchmark.md).

**Criterio (S3).** Se documenta arquitectura de información, layout, densidad, componentes y funcionalidades para reproducirlos en Nexo. No se reproduce la identidad de marca de Humand (logo, nombre, paleta, tipografía, íconos e ilustraciones propias) ni sus textos literales: los rótulos se citan solo cuando son una etiqueta funcional corta (nombre de una pestaña o de una columna). No se nombran personas ni la empresa del tenant: se habla de "colaborador", "líder" y "empresa demo".

**Capturas.** Primera pasada de solo lectura con la sesión de un colaborador que además es líder (por eso ve vistas de manager) y tiene acceso al panel admin. Las capturas viven en `research/humand/screens/collab/` (local, **ignorado por git**: contienen datos personales de un tenant real). Los archivos `deep_*` son capturas de segunda pasada (pestañas, drawers y modales).

**Estado en Nexo.** `ya existe` = Nexo cubre la funcionalidad y la UI equivalente; `parcial` = Nexo tiene el módulo pero le faltan funcionalidades o la UI es más pobre; `falta` = Nexo no tiene el módulo. Referencia de Nexo: `src/layout.rs`, `src/app.rs` (rutas `/panel/*`), `src/comms.rs`, `src/culture.rs`, `src/leaves.rs`, `src/attendance.rs`, `src/employees.rs`, `src/orgchart.rs`.

**Orden.** Las secciones siguen el orden del sidebar. Hasta "Organigrama" el orden se ve en las capturas; el resto sigue el orden de captura, que recorrió el sidebar de arriba abajo.

---

## 0. Shell global

**Ruta y propósito.** Marco común de todas las pantallas autenticadas: barra superior, sidebar de módulos y área de contenido.

**Layout.**
- **Top bar** blanca de altura fija (~72 px) con borde inferior. A la izquierda: botón hamburguesa (colapsa el sidebar a un riel de solo íconos) y el logo de la empresa cliente (white-label). Al centro: buscador global ancho con ícono de lupa. A la derecha, en este orden: botón contorneado para invitar personas, botón contorneado para pasar al panel admin, botón contorneado "Iniciar" (arranca la jornada desde cualquier pantalla), botón destacado del asistente de IA, ícono de ayuda/soporte (abre un menú), campana de notificaciones con contador y avatar circular con iniciales (menú de perfil).
- **Sidebar** izquierdo blanco (~280 px), ítems de ~60 px de alto con ícono de línea + rótulo en negrita media. El ítem activo se marca con una píldora de fondo cálido suave que ocupa todo el ancho. Algunos ítems son grupos colapsables con chevron (en la captura se ve "Vacaciones y permisos"; el árbol de accesibilidad expone además grupos para Grupos, Aprendizaje, Reclutamiento y People Experience). El rótulo largo se trunca con elipsis.
- **Modo riel**: en módulos con panel secundario propio (Librerías, Cursos, Rutas, Sesiones) el sidebar se colapsa solo a una columna de íconos (~72 px) para dejar lugar a una segunda columna de navegación.
- **Contenido** sobre fondo gris muy claro, con tarjetas blancas de bordes redondeados (~16 px) y sombra mínima. Títulos de página grandes en negrita a la izquierda, acción primaria (botón relleno de color de acento) arriba a la derecha.
- **Onboarding de producto**: al entrar por primera vez a un módulo con novedades aparece un modal de dos columnas (ilustración a la izquierda, chip "Novedad", título, descripción y CTA a la derecha) con paginado ("1 de 4") cuando es un tour.
- **Patrones transversales**: chips de filtro tipo "pill" con check en el activo; tabs subrayadas con el color de acento; buscador por pantalla; empty states centrados con ícono en círculo, título y una línea de ayuda; tablas con cabecera gris, orden por columna, scroll horizontal, pie con "Fin del listado" o "Cargar más", contador "N de M" y botón para volver arriba; drawers laterales derechos para formularios.

**Funcionalidades y acciones visibles.** Búsqueda global en toda la plataforma; invitar personas; cambiar a la consola admin; iniciar/detener la jornada sin ir al módulo de reloj; asistente de IA; soporte; notificaciones; menú de perfil; navegación por módulos con grupos colapsables.

**Estado en Nexo: `parcial`.** `src/layout.rs` tiene sidebar oscuro con una lista plana de rótulos sin íconos (filtrada por rol) y una top bar con nombre, rol y botón "Salir"; en mobile la navegación es un scroller horizontal. Para igualarlo:
- UI: sidebar claro con íconos, estado activo en píldora, grupos colapsables y modo riel; top bar con buscador, campana, avatar con menú (perfil, salir) y acción rápida de fichaje; logo configurable por organización (encaja con `organizations`).
- Funcionalidad: búsqueda global (personas, publicaciones, noticias), centro de notificaciones (aprobaciones, reconocimientos, comentarios), invitación de personas, conmutador colaborador/admin en lugar de mezclar ítems admin en el mismo menú, tours de novedades por módulo.
- Componentes base a crear una vez y reusar: chips de filtro, tabs, empty state, tabla con orden/paginado, drawer lateral.

**Screenshot de referencia.** `screens/collab/collab_feed.png` (shell completo), `screens/collab/collab_library.png` (modo riel), `screens/collab/collab_shifts.png` (modal de novedades).

---

## 1. Muro (`/feed`)

**Ruta y propósito.** Home del colaborador: red social interna de la empresa con publicaciones, celebraciones del día y accesos rápidos.

**Layout.** Dos columnas centradas (~600 px + ~400 px).
- Columna principal: banner colapsable de "novedades importantes" (ícono de megáfono + chevron); título "Muro" con botón de engranaje (preferencias del feed); compositor en tarjeta (avatar, nombre, chip de audiencia "toda la organización", indicador de alcance con la cantidad de personas, cuota de adjuntos usada sobre el máximo, campo de texto, barra de íconos para foto, GIF, archivo y encuesta, botón para programar y botón "Publicar"); bloque de publicaciones fijadas con contador en badge y enlace "Ver todas"; luego el feed.
- Tarjeta de publicación: avatar/logo del autor, nombre, fecha y hora larga, ícono de estadísticas, menú de tres puntos; cuerpo con texto enriquecido truncado y "Ver más"; reacciones con emoji y botón para agregar reacción; "Comentar", contador de comentarios y "Visto por N" (confirmación de lectura); comentarios con menú propio, "Responder" y "Mostrar más comentarios".
- Columna derecha: tarjeta "Celebraciones" con chips (todas / aniversarios / cumpleaños), tabs por fecha (hoy y próximos días con celebraciones), lista de personas con avatar y tipo de celebración, y enlace al calendario de celebraciones; debajo, tarjeta "Accesos rápidos" con una grilla de íconos circulares a apps o enlaces externos.
- Densidad media-baja: mucho aire, tarjetas grandes, tipografía de cuerpo 16 px.

**Funcionalidades y acciones visibles.** Publicar con segmentación de audiencia y alcance calculado; adjuntar imágenes, GIF, archivos y encuestas; programar publicación; mejorar el texto con IA; fijar publicaciones; reaccionar con emojis; comentar y responder comentarios; ver quién leyó; menú por publicación (editar/eliminar/reportar, inferido); celebraciones del día con filtro por tipo; accesos rápidos configurables.

**Estado en Nexo: `parcial`.** `/panel/muro` (`src/comms.rs`) tiene publicaciones, reacciones, comentarios y visibilidad por área ("Visible para"); las celebraciones viven en otra página (`/panel/celebraciones`). Para igualarlo:
- UI: layout de dos columnas con panel derecho (celebraciones + accesos rápidos); compositor con chip de audiencia y contador de alcance; tarjeta de publicación con menú, "Ver más" y contadores.
- Funcionalidad: adjuntos (imágenes, archivos, GIF), encuestas en publicaciones, programación, publicaciones fijadas en el muro (hoy solo noticias se fijan), respuestas anidadas a comentarios, confirmación de lectura ("visto por"), banner de comunicados importantes, accesos rápidos administrables, set de reacciones con emojis.

**Screenshot de referencia.** `screens/collab/collab_feed.png`

---

## 2. Grupos (`/groups`)

**Ruta y propósito.** Comunidades dentro de la empresa (por sede, interés, área) con su propio muro.

**Layout.** Tres columnas: sidebar global; panel secundario (~360 px) con buscador de grupos, encabezado "Grupos" con enlace "Administrar" y la lista de grupos del usuario (ícono + nombre); área principal con título y subtítulo, botón primario "Crear grupo" arriba a la derecha y una tarjeta con chips (mis grupos / fijados / descubrir grupos), buscador y lista de filas. Cada fila: ícono del grupo, nombre en negrita, tipo de grupo (abierto o secreto) y cantidad de miembros, botón gris "Fijar" a la derecha.

**Funcionalidades y acciones visibles.** Crear grupo; administrar mis grupos; buscar; descubrir grupos abiertos; fijar grupos; grupos abiertos vs. secretos; contador de miembros. Al entrar a un grupo (no capturado) se infiere un muro propio.

**Estado en Nexo: `falta`.** Nexo segmenta el muro solo por área. Para igualarlo: entidad grupo (nombre, ícono, tipo abierto/secreto, miembros, admins), membresías y fijados por usuario, muro por grupo reutilizando `posts` con un `group_id`, pantalla con panel secundario + lista con chips.

**Screenshot de referencia.** `screens/collab/collab_groups.png`

---

## 3. Noticias (`/news`)

**Ruta y propósito.** Canal institucional de noticias de la empresa, separado del muro social.

**Layout.** Título grande, buscador por título (ancho medio), fila de chips de categorías con "Todas" activa, y grilla de tarjetas de 3 columnas. Cada tarjeta: imagen de portada horizontal, menú de tres puntos superpuesto, título en negrita (2 líneas con elipsis), fecha y hora, chips de etiquetas (opcional), fila de reacciones y separador con "Comentar" y contador de comentarios.

**Funcionalidades y acciones visibles.** Buscar por título; filtrar por categoría (categorías definidas por la empresa: beneficios, equipo, logros, eventos, etc.); reaccionar y comentar cada noticia; menú por noticia; abrir la noticia completa (no capturado).

**Estado en Nexo: `parcial`.** `/panel/noticias` publica noticias (solo admin), con título, cuerpo, fijado y visibilidad por área, en formato lista. Para igualarlo:
- UI: grilla de tarjetas con portada, chips de categoría, buscador.
- Funcionalidad: imagen de portada, categorías/etiquetas administrables, búsqueda por título, vista de detalle de la noticia, reacciones y comentarios por noticia (si no están ya expuestos en la vista de noticias).

**Screenshot de referencia.** `screens/collab/collab_news.png`

---

## 4. Librerías de conocimiento (`/library`)

**Ruta y propósito.** Base de conocimiento interna: artículos organizados por secciones (políticas, beneficios, salud, reservas, plan de carrera, etc.).

**Layout.** Sidebar en modo riel; panel secundario (~360 px) con buscador, encabezado "Artículos" y lista de secciones (ícono de color + nombre + chevron); área principal con un hero de bienvenida (ilustración sobre fondo claro, título y descripción breve del módulo) que se reemplaza por el contenido al elegir una sección.

**Funcionalidades y acciones visibles.** Buscar artículos; navegar por secciones jerárquicas; leer artículos. Las secciones mezclan contenido informativo con accesos a otros flujos (por ejemplo un buzón de sugerencias o reservas).

**Estado en Nexo: `falta`.** Para igualarlo: entidades sección y artículo (título, cuerpo enriquecido, orden, ícono), editor admin, vista lectura con panel de navegación y buscador, visibilidad por audiencia.

**Screenshot de referencia.** `screens/collab/collab_library.png`

---

## 5. Eventos (`/events`)

**Ruta y propósito.** Agenda de eventos de la empresa con invitaciones y confirmación de asistencia.

**Layout.** Título a la izquierda y botón primario "+ Crear evento" a la derecha; tabs (mis eventos / invitaciones / pasados / organizados por mí); tarjeta de contenido. En la captura, empty state centrado (ícono en círculo, título y una línea de ayuda).

**Funcionalidades y acciones visibles.** Crear eventos (también como colaborador); ver próximos eventos a los que asisto; responder invitaciones; historial de eventos pasados; gestionar los eventos que organizo.

**Estado en Nexo: `falta`.** Para igualarlo: entidad evento (título, descripción, fecha/hora, lugar o enlace, organizador, invitados por persona/área/grupo), RSVP, tabs por estado, aviso en notificaciones y en el muro.

**Screenshot de referencia.** `screens/collab/collab_events.png`

---

## 6. Portal de servicios (`/service-portal`)

**Ruta y propósito.** Mesa de ayuda interna: catálogo de servicios (RR.HH., IT, administración) desde el que el colaborador inicia solicitudes con formularios y les hace seguimiento.

**Layout.** Hero ancho con degradé y título del módulo; debajo, tarjeta-enlace al catálogo de servicios (ícono, título, descripción, chevron); tabs (mis solicitudes / borradores); buscador de solicitudes con botón "Filtrar" y contador de filtros; listado. Al primer ingreso aparece el modal de novedades que explica el guardado automático de borradores.

**Funcionalidades y acciones visibles.** Explorar el catálogo y crear una solicitud; seguir el estado de mis solicitudes; retomar borradores (autoguardado); buscar y filtrar solicitudes.

**Estado en Nexo: `falta`.** Para igualarlo: catálogo de servicios con formularios configurables por admin, solicitudes con estados y responsables, borradores autoguardados, historial y comentarios por solicitud. Las solicitudes de vacaciones podrían converger en este motor a futuro.

**Screenshot de referencia.** `screens/collab/collab_service-portal.png`

---

## 7. Reconocimientos (`/acknowledgements`)

**Ruta y propósito.** Reconocimientos públicos entre compañeros asociados a los valores de la empresa, con puntos y ranking.

**Layout.** Dos columnas.
- Principal: título; fila de chips con los valores de la empresa ("Todas" activa) y enlace "Ver todas"; tarjeta-enlace "Categorías de reconocimientos" que abre un drawer lateral; compositor simple (avatar, nombre y campo para enviar un reconocimiento); feed de tarjetas de reconocimiento: cabecera con autor y fecha, banner ilustrado con el color del valor y patrón de confeti, badge "+N puntos" superpuesto, avatares solapados de los reconocidos, nombres, chip del valor, reacciones y comentarios.
- Derecha: tarjeta "Ranking del mes" con botón "Filtrar" y empty state con ícono de trofeo.
- Drawer de categorías (`deep_ack_modal_new.png`): lista vertical de tarjetas, una por categoría, con banner de color, nombre, puntos que otorga y enlace para enviar un reconocimiento de esa categoría. Incluye categorías de ocasión (por ejemplo cumpleaños) además de los valores. Es el punto de entrada del flujo de creación: se elige la categoría primero (con sus puntos ya definidos) y desde ahí se envía el reconocimiento; la otra entrada es el campo del compositor, que abre el mismo flujo. El formulario de envío en sí (destinatarios y mensaje) no quedó capturado: pendiente de la segunda pasada.

**Funcionalidades y acciones visibles.** Enviar reconocimientos (a una o varias personas a la vez) eligiendo categoría; ver qué significa cada categoría; filtrar el feed por valor; reaccionar y comentar; ranking mensual de quienes sumaron más puntos, filtrable.

**Estado en Nexo: `parcial`.** `/panel/reconocimientos` (`src/culture.rs`) tiene reconocimientos entre pares con valores de la empresa y puntos (10/25/50), saldo de puntos y canjes en `/panel/canjes`. Para igualarlo:
- UI: tarjeta con banner por valor (color por categoría, sin replicar la ilustración), avatares solapados, chips de filtro por valor, drawer de categorías, panel derecho con ranking.
- Funcionalidad: varios destinatarios por reconocimiento, puntos definidos por categoría (en lugar de que el emisor elija el monto), categorías de ocasión, reacciones y comentarios en reconocimientos, ranking mensual con filtros (área, período), filtro del feed por valor.

**Screenshot de referencia.** `screens/collab/collab_acknowledgements.png`, `screens/collab/deep_ack_modal_new.png`

---

## 8. Turnos laborales (`/shifts`)

**Ruta y propósito.** Planificador semanal de turnos del equipo (vista de líder) con borrador y publicación.

**Layout.** Título y, a la derecha, dos botones: conflictos (con contador) y publicar (con contador de cambios pendientes). Tarjeta grande con barra de herramientas: selector de sedes, "Filtrar", selector de vista (semanal), menús de acciones sobre celdas y sobre turnos, botón "Repositorio de turnos" y pantalla completa; buscador de colaborador o turno; grilla con una fila por persona y una columna por día (cabecera con día abreviado y número), navegación entre semanas con flechas. Tour de 4 pasos al primer ingreso.

**Funcionalidades y acciones visibles.** Asignar o editar turnos en borrador sin que el equipo los vea; publicar los cambios en lote; detectar conflictos (solapamientos, descansos); filtrar por sede; acciones masivas sobre celdas (copiar, limpiar, inferido); repositorio de plantillas de turno; buscar; vista de pantalla completa.

**Estado en Nexo: `parcial`.** `/panel/turnos` (`src/attendance.rs`) muestra la semana del equipo y permite asignar turnos desde plantillas sembradas (mañana/tarde/noche). Para igualarlo:
- UI: grilla persona × día con celdas clicables y color por turno, toolbar con sede/filtro/vista, pantalla completa.
- Funcionalidad: estado borrador/publicado con contador, detección de conflictos, ABM de plantillas de turno (repositorio), sedes, acciones masivas, búsqueda, notificación al publicar.

**Screenshot de referencia.** `screens/collab/collab_shifts.png`

---

## 9. Reloj (`/clock`)

**Ruta y propósito.** Fichaje del colaborador: iniciar y terminar la jornada y ver el historial de marcajes del mes.

**Layout.** Título; tarjeta superior con "tiempo trabajado" en un contador grande (horas y minutos, segundos en chico) y botón primario ancho "Iniciar"; sección "Historial de marcajes" con selector de mes (flechas y mes/año); lista de filas, una por día del mes: "chip" de fecha (día abreviado arriba, número grande abajo; el día actual resaltado con el color de acento), total de horas del día y chevron para expandir los marcajes del día.

**Funcionalidades y acciones visibles.** Iniciar/pausar/terminar la jornada con cronómetro en vivo; navegar meses; expandir cada día para ver entradas y salidas.

**Estado en Nexo: `parcial`.** `/panel/asistencia` permite fichar entrada y salida, muestra el estado del día y el historial del mes. Para igualarlo:
- UI: tarjeta de cronómetro grande con un único botón de acción que cambia de estado; lista por día con chip de fecha y fila expandible; selector de mes con flechas.
- Funcionalidad: total trabajado por día, pausas, cronómetro en vivo (calculado en el cliente a partir de la hora de inicio que da el servidor), acceso rápido al fichaje desde la top bar.

**Screenshot de referencia.** `screens/collab/collab_clock.png`, `screens/collab/collab_clock_2.png`

---

## 10. Control horario (`/time-tracking/collaborators`)

**Ruta y propósito.** Vista de líder/RR.HH. que compara, por colaborador y por día, las horas programadas contra las trabajadas, con sus marcajes e incidencias, y donde se aprueban las solicitudes de horas (por ejemplo horas extra).

**Layout.**
- Título a la izquierda y botón secundario contorneado "Generar reportes" arriba a la derecha.
- Tabs con contador: colaboradores (cantidad visible sobre el total) y aprobaciones (pendientes).
- Toolbar de filtros con selectores desplegables tipo botón (estados, incidencias y un tercero que en la captura queda tapado), navegador de fecha a la derecha (flechas y la fecha del día con la marca "Hoy") y botón de descarga cuadrado; debajo, buscador de colaborador de ancho completo.
- Tabla densa con cabecera gris: chevron para expandir la fila, avatar (foto o iniciales, con un punto de estado en la esquina), nombre, horas programadas, horas trabajadas, marcajes, incidencias (con ícono de info en la cabecera) y menú de fila. Los valores de horas usan el mismo formato "00h 00m" que el Reloj.
- Al primer ingreso, modal de novedad de dos pasos (paginado "Siguiente") que presenta la pestaña de aprobaciones: maqueta de una fila con persona y botones rechazar/aprobar, más una tarjeta con la fecha y el tipo de solicitud.

**Funcionalidades y acciones visibles.** Ver el día de cada colaborador (programado contra trabajado) y navegar por fecha; expandir una fila para ver el detalle de marcajes; filtrar por estado e incidencias; buscar colaborador; aprobar o rechazar solicitudes de horas según las reglas de gestión de horas de la empresa; descargar la vista y generar reportes.

**Estado en Nexo: `parcial`.** El admin de Nexo puede ver el historial mensual de fichajes de un legajo en `/panel/asistencia`, y los turnos asignados (`/panel/turnos`) ya dan una base para las horas programadas. Para igualarlo:
- UI: tabla de equipo por día con filas expandibles, tabs con contador, toolbar de filtros, navegador de fecha y descarga.
- Funcionalidad: horas programadas derivadas del turno asignado, horas trabajadas calculadas desde los fichajes, detección de incidencias (ausencia, llegada tarde, marcaje faltante), solicitudes de horas (extra o corrección) con aprobación del líder, exportación y reportes, alcance por equipo para líderes.

**Screenshot de referencia.** `screens/collab/collab_time-tracking_collaborators.png`

---

## 11. Vacaciones y permisos — colaborador (`/vacations`)

**Ruta y propósito.** Autogestión de licencias: saldos por tipo de licencia, nueva solicitud, historial y calendario de ausencias de la compañía.

**Layout.**
- Tabs (solicitudes / calendario).
- Pestaña Solicitudes (`collab_vacations.png`): encabezado "Tipos de solicitudes" con enlace "Ver más" y botón primario "Solicitar" a la derecha (abre el drawer); carrusel horizontal de tarjetas, una por política (bolsa de horas, día de cumpleaños, días de estudio, licencia por enfermedad, etc.), con flecha para avanzar; cada tarjeta lleva el nombre de la política, un ícono propio, el número grande con su unidad (días u horas) y debajo si es tiempo disponible o tiempo utilizado (las licencias sin tope, como enfermedad, muestran lo utilizado), más un ícono de info cuando la política tiene reglas que explicar. Sección "Solicitudes realizadas" con tabla de cabecera gris (tipo de solicitud, estado, solicitado en, fechas, duración) y empty state dentro de la tabla (ícono de lupa en círculo, título y una línea de ayuda).
- Drawer "Solicitar vacaciones o permisos" a la derecha (~600 px, overlay oscuro sobre la página, título y cruz de cierre, cuerpo con scroll): bloques con fondo gris claro, uno por pregunta formulada como pregunta (qué tipo, desde cuándo, hasta cuándo); tipo de solicitud en un select con las políticas del usuario; desde y hasta con campo de fecha (placeholder con el formato día/mes/año e ícono de calendario) y una línea de ayuda debajo; observaciones en un textarea con contador de caracteres sobre un máximo de 250; botón ancho "Enviar solicitud" fijo al pie, deshabilitado hasta completar los obligatorios. No se ven mensajes de error inline en la captura: la validación visible es preventiva (botón deshabilitado, ayuda bajo cada campo, contador).
- Pestaña Calendario: título y subtítulo; toolbar con flechas de período, selector de mes con cantidad de días, botón "Hoy", buscador de colaborador, "Filtrar" con contador y pantalla completa; grilla tipo Gantt con la lista de colaboradores a la izquierda (con contador) y una columna por día (inicial del día de la semana y número, el día actual resaltado); leyenda de estados al pie.

**Funcionalidades y acciones visibles.** Ver saldo por política (días u horas, incluidas políticas especiales como día de cumpleaños o bolsa de horas, y lo consumido en licencias sin tope); ver el detalle de todas las políticas; pedir una licencia eligiendo tipo, fechas y observaciones; seguir el estado de las solicitudes; consultar el calendario de ausencias de la compañía para planificar; buscar y filtrar en el calendario.

**Estado en Nexo: `parcial`.** `/panel/vacaciones` (`src/leaves.rs`) tiene nueva solicitud (tipo, desde, hasta, motivo), saldo anual de vacaciones, historial propio y vista mensual de ausencias aprobadas del equipo. Para igualarlo:
- UI: tarjetas de saldo por política en carrusel, tabla de solicitudes, drawer lateral para la solicitud (en lugar del formulario en página), calendario Gantt persona × día con leyenda.
- Funcionalidad: saldos por cada tipo de licencia (hoy solo vacaciones tiene saldo), políticas sin tope que muestran lo utilizado, políticas en horas además de días, columna de duración en el historial, calendario de toda la compañía con búsqueda y filtros, contador de caracteres en observaciones.

**Screenshot de referencia.** `screens/collab/collab_vacations.png`, `screens/collab/deep_vacations_modal_new.png`, `screens/collab/deep_vacations_tab_Calendario.png`

---

## 12. Vacaciones y permisos — líder (`/vacations/manager`)

**Ruta y propósito.** Gestión de las licencias del equipo a cargo: solicitudes, saldos, calendario y carga en nombre de otra persona.

**Layout.**
- Tabs (solicitudes / saldos / calendario); cada pestaña con título, subtítulo y botón primario "Solicitar por alguien" arriba a la derecha.
- Solicitudes: tarjeta con buscador ancho, "Filtrar", "Descargar reporte" y pantalla completa; tabla con checkbox de selección (y "seleccionar todo"), nombre con avatar de iniciales, usuario, tipo de política, estado como chip de color (por ejemplo aprobada en verde), fecha de solicitud, rango de fechas, duración y menú de fila; columnas ordenables con indicador; pie con "Fin del listado", contador y botón para volver arriba.
- Saldos: misma toolbar; tabla con una fila por persona y política: tiempo utilizado, tiempo disponible y por vencer (con la fecha de vencimiento o "sin vencimiento" debajo), menú de fila.
- Calendario: igual al calendario del colaborador pero acotado al equipo, con contador de colaboradores, botón "Descargar" y leyenda (aprobada / en proceso) con total de solicitudes; los feriados se marcan con un ícono en la columna del día.
- Drawer "Solicitar por alguien" (mismo patrón que el del colaborador: panel derecho de ~600 px sobre overlay oscuro, título y cruz de cierre, bloques de fondo gris claro con la pregunta en negrita, botón ancho fijo al pie): primero un buscador de colaborador con foco y borde de acento, después tipo de solicitud (select), desde y hasta (campo de fecha con placeholder de formato y ícono de calendario, más una línea de ayuda debajo que indica qué día elegir) y observaciones (texto libre). El botón de envío queda gris/deshabilitado mientras falten campos obligatorios.

**Funcionalidades y acciones visibles.** Aprobar/rechazar (desde el menú de fila, inferido) y acciones en lote por selección; filtrar por estado, fecha y opciones avanzadas; exportar reporte; ver saldos del equipo por política, incluido lo que vence; calendario del equipo con feriados; cargar una solicitud en nombre de un colaborador.

**Estado en Nexo: `parcial`.** `/panel/aprobaciones` lista solicitudes pendientes del equipo con aprobar/rechazar y las ausencias aprobadas del mes. Para igualarlo:
- UI: pestañas solicitudes/saldos/calendario, tabla densa con selección, chips de estado, orden por columna, toolbar con filtros y exportación, drawer.
- Funcionalidad: historial completo (no solo pendientes), acciones en lote, exportación CSV/XLSX, saldos del equipo por política con vencimientos, feriados en el calendario, "solicitar por alguien".

**Screenshot de referencia.** `screens/collab/collab_vacations_manager.png`, `screens/collab/deep_vacmgr_tab_Saldos.png`, `screens/collab/deep_vacmgr_tab_Calendario.png`, `screens/collab/deep_vacmgr_modal_solicitar.png`

---

## 13. Desempeño (`/performance`)

**Ruta y propósito.** Evaluaciones de desempeño: ciclos asignados al colaborador (autoevaluación, evaluación a reportes, etc.).

**Layout.** Título con ícono en círculo; buscador ancho; sección "Ciclos de evaluación" con empty state en tarjeta (sin ícono, título y una línea).

**Funcionalidades y acciones visibles.** Buscar y abrir los ciclos de evaluación asignados; completar evaluaciones (no visible por falta de ciclos).

**Estado en Nexo: `falta`.** Para igualarlo: ciclos de evaluación (período, participantes, formulario de competencias, tipos: auto, líder, pares), estados por evaluación y resultados; lista de ciclos del usuario con estado y vencimiento.

**Screenshot de referencia.** `screens/collab/collab_performance.png`

---

## 14. Objetivos (`/goals`)

**Ruta y propósito.** Objetivos individuales y de equipo por ciclo, con ponderación y progreso.

**Layout.** Título a la izquierda; a la derecha, selector de ciclo (select con el ciclo vigente) y botón primario "+ Crear objetivo"; tabs (mis objetivos / mi equipo / general); dos tarjetas de resumen lado a lado (persona con avatar y "Progreso general" con barra y porcentaje); buscador de objetivos; sección "Listado" con botón secundario "Editar pesos"; empty state con ícono de diana.

**Funcionalidades y acciones visibles.** Crear objetivos; cambiar de ciclo; ver objetivos propios, del equipo y generales de la empresa; asignar pesos a cada objetivo; seguir el progreso ponderado.

**Estado en Nexo: `falta`.** Para igualarlo: ciclos de objetivos, objetivo (título, descripción, peso, meta, avance, responsable, alineación con objetivo padre), cálculo de progreso ponderado, vistas propia/equipo/general.

**Screenshot de referencia.** `screens/collab/collab_goals.png`

---

## 15. Personas (`/people`)

**Ruta y propósito.** Directorio de toda la empresa visible para cualquier colaborador.

**Layout.** Tabs (personas / organigrama) compartidas con la ruta de organigrama; rótulo "Búsqueda" sobre un buscador por nombre o email; contador grande "N personas encontradas"; tabla de ancho medio con cabecera gris: nombre (avatar de iniciales + nombre en negrita, columna ordenable), email con botón para copiar, fecha de contratación e ícono para ver a la persona en el organigrama; pie con "Cargar más", contador "10 de N" y botón para volver arriba (paginado de 10 en 10).

**Funcionalidades y acciones visibles.** Buscar personas; ordenar por nombre o fecha de contratación; copiar email; saltar al organigrama centrado en la persona; abrir el perfil (inferido al hacer clic en el nombre).

**Estado en Nexo: `parcial`.** Nexo tiene `/panel/colaboradores` (Legajos, solo admin) con búsqueda por nombre, email o puesto y ABM completo; el colaborador solo ve su propio legajo. Para igualarlo: directorio de solo lectura para todos los roles con campos públicos (nombre, puesto, área, email, ingreso), búsqueda, orden, copiar email, enlace al organigrama y al perfil, paginado "cargar más".

**Screenshot de referencia.** `screens/collab/collab_people.png`, `screens/collab/collab_people_2.png`

---

## 16. Organigrama (`/org-chart`)

**Ruta y propósito.** Árbol de reporte de la empresa navegable como lienzo.

**Layout.** Tabs (personas / organigrama) a la izquierda; toolbar a la derecha con buscador, "Resaltar", "Contenido tarjeta", selección de área, pantalla completa, descarga y menú de más opciones. Lienzo con tarjetas grandes conectadas por líneas: avatar circular superpuesto al borde superior, nombre, email, chip de antigüedad (meses/años), ícono con cantidad de reportes directos y enlace para abrir el perfil; la persona propia aparece resaltada con borde de color. Controles flotantes a la derecha: acercar, alejar, centrar y "ir a mí".

**Funcionalidades y acciones visibles.** Buscar y centrar a una persona; resaltar (por área u otro criterio, inferido); configurar qué datos muestran las tarjetas; zoom y desplazamiento; descargar el organigrama; expandir reportes; abrir perfil desde la tarjeta.

**Estado en Nexo: `parcial`.** `/panel/organigrama` (`src/orgchart.rs`) arma el árbol a partir de `manager_id`, con expandir/colapsar por rama y filtro por área (los no admin ven solo su área). Para igualarlo:
- UI: lienzo con tarjetas y conectores, zoom/pan, controles flotantes, resaltado de la persona propia.
- Funcionalidad: búsqueda con centrado, chip de antigüedad y contador de reportes, configuración del contenido de la tarjeta, exportación (PNG/PDF), enlace al perfil, "ir a mí".

**Screenshot de referencia.** `screens/collab/collab_org-chart.png`

---

## 17. Archivos (`/files`)

**Ruta y propósito.** Repositorio de archivos y carpetas compartidos por la empresa (plantillas, seguridad, eventos, sistemas).

**Layout.** Título; buscador ancho con selector de vista lista/grilla a la derecha; tabla con título (ícono de carpeta en círculo + nombre, ordenable), creador, última modificación, tamaño y menú de fila; pie con "Fin del listado" y contador.

**Funcionalidades y acciones visibles.** Buscar; alternar lista/grilla; navegar carpetas; descargar o ver acciones por archivo desde el menú; ordenar por columna.

**Estado en Nexo: `falta`.** Para igualarlo: almacenamiento de archivos por organización (objeto + metadatos), carpetas, permisos por audiencia, vista lista/grilla, menú de acciones (descargar, compartir; subir y mover para admin).

**Screenshot de referencia.** `screens/collab/collab_files.png`

---

## 18. Cursos (`/courses`)

**Ruta y propósito.** Catálogo de capacitaciones (LMS) asignadas u opcionales con avance por persona.

**Layout.** Sidebar en riel; panel secundario de categorías (lista con "Todas" activa en píldora gris y subcategorías colapsables con chevron); área principal con título, tabs (todos / pendientes / en progreso / finalizados), buscador ancho con botón de filtro, y grilla de 3 columnas de tarjetas: imagen de portada, chip superpuesto de obligatorio u opcional, categoría en chico, título en negrita (1 línea con elipsis), barra de progreso con porcentaje y pie con vencimiento, "sin vencimiento" o duración estimada.

**Funcionalidades y acciones visibles.** Navegar por categorías y subcategorías; filtrar por estado de avance; buscar; ver cursos obligatorios con fecha de vencimiento y opcionales; seguir el progreso; abrir un curso (contenido no capturado).

**Estado en Nexo: `falta`.** Para igualarlo: cursos (portada, categoría, duración, obligatoriedad, vencimiento, audiencia), lecciones/contenidos, inscripción y progreso por persona, categorías jerárquicas, vista de grilla con filtros por estado.

**Screenshot de referencia.** `screens/collab/collab_courses.png`, `screens/collab/collab_courses_2.png`

---

## 19. Rutas de aprendizaje (`/paths`)

**Ruta y propósito.** Secuencias de cursos agrupados en un recorrido con vencimiento.

**Layout.** Sidebar en riel; título; tabs (todas / pendientes / en progreso / finalizadas); buscador; grilla de 3 tarjetas: ilustración de portada, línea de metadatos (obligatoria y vencimiento), título, barra de progreso con porcentaje y pie con cantidad de cursos y enlace "Ver ruta".

**Funcionalidades y acciones visibles.** Ver rutas asignadas y su avance; filtrar por estado; buscar; abrir la ruta con sus cursos.

**Estado en Nexo: `falta`.** Para igualarlo: ruta = lista ordenada de cursos con obligatoriedad y vencimiento; progreso agregado. Depende de Cursos.

**Screenshot de referencia.** `screens/collab/collab_paths.png`

---

## 20. Sesiones (`/sessions`)

**Ruta y propósito.** Sesiones de capacitación sincrónicas (presenciales o en vivo) asignadas al colaborador.

**Layout.** Sidebar en riel; título; tabs (próximas / finalizadas); buscador ancho; empty state con ícono de info en círculo.

**Funcionalidades y acciones visibles.** Ver sesiones próximas y pasadas; buscar; abrir el detalle de una sesión (no capturado).

**Estado en Nexo: `falta`.** Para igualarlo: sesión (curso asociado, fecha, lugar o enlace, instructor, cupo), asignación y asistencia. Comparte modelo con Eventos.

**Screenshot de referencia.** `screens/collab/collab_sessions.png`

---

## 21. Empleos — gestión de búsquedas (`/recruiting/offers`)

**Ruta y propósito.** ATS liviano para quien gestiona búsquedas: publicaciones de empleo, estado y candidatos.

**Layout.** Título y subtítulo, botón primario "+ Nuevo empleo" a la derecha; selector desplegable del sitio de empleos; fila con buscador por nombre o departamento, chips de estado (todos / publicado / abierto / cerrado / borrador) y "Filtrar"; tabla con primera columna fija (puesto en negrita + sede y código interno en gris), departamento, estado como chip verde, cantidad de candidatos, canales donde está publicado (sitio externo y portal interno, apilados) y fecha de creación; scroll horizontal.

**Funcionalidades y acciones visibles.** Crear búsquedas; filtrar por estado; buscar; ver candidatos por búsqueda; publicar en sitio de empleos externo y/o portal interno; gestionar el sitio de empleos.

**Estado en Nexo: `falta`.** Para igualarlo: búsqueda laboral (puesto, departamento, sede, código, estado, canales), postulantes y etapas del pipeline, sitio de empleos público por organización.

**Screenshot de referencia.** `screens/collab/collab_recruiting_offers.png`

---

## 22. Empleos — búsquedas internas (`/jobs`)

**Ruta y propósito.** Portal interno donde el colaborador ve las búsquedas abiertas, se postula o refiere a alguien.

**Layout.** Título y subtítulo; buscador por título o departamento con "Filtrar"; contador de empleos disponibles; lista de tarjetas-fila de ancho completo con departamento en chico, puesto en negrita y chevron; paginado "Cargar más".

**Funcionalidades y acciones visibles.** Buscar y filtrar búsquedas abiertas; ver el detalle; postularse internamente; referir a un conocido.

**Estado en Nexo: `falta`.** Para igualarlo: vista pública interna de las búsquedas con canal "portal interno", postulación interna y referidos. Depende del módulo de Empleos.

**Screenshot de referencia.** `screens/collab/collab_jobs.png`

---

## 23. Onboarding (`/employee-lifecycle/onboardings`)

**Ruta y propósito.** Procesos de incorporación: el propio (si el colaborador es nuevo) y los de su equipo (si es líder).

**Layout.** Título; tabs (mi onboarding / mi equipo); buscador por nombre y chips de estado (todos / sin comenzar / en progreso / finalizado); sección "Procesos activos" con empty state.

**Funcionalidades y acciones visibles.** Ver y seguir procesos de onboarding con su estado; filtrar y buscar; como líder, seguir el onboarding de los ingresos de su equipo.

**Estado en Nexo: `falta`.** Para igualarlo: plantillas de proceso (etapas y tareas con responsable y plazo relativo a la fecha de ingreso), instancia por legajo nuevo, estados y vista propia/equipo. Se apoya en `employees.hire_date`.

**Screenshot de referencia.** `screens/collab/collab_employee-lifecycle_onboardings.png`

---

## 24. Mis tareas (`/employee-lifecycle/tasks`)

**Ruta y propósito.** Bandeja de tareas asignadas al colaborador por los procesos de ciclo de vida (onboarding, offboarding, etc.).

**Layout.** Título; tabs (pendientes / completadas); buscador por nombre con botón de filtro cuadrado; encabezado "Listado de tareas" con chips de vencimiento a la derecha (todas / por vencer / vencidas / sin vencimiento); empty state.

**Funcionalidades y acciones visibles.** Ver y completar tareas; filtrar por vencimiento; buscar; historial de completadas.

**Estado en Nexo: `falta`.** Para igualarlo: tareas con responsable, vencimiento y estado generadas por los procesos de onboarding; bandeja con chips por vencimiento. Depende de Onboarding.

**Screenshot de referencia.** `screens/collab/collab_employee-lifecycle_tasks.png`

---

## 25. People Experience — mis encuestas (`/people-experience/surveys`)

**Ruta y propósito.** Encuestas de clima/experiencia lanzadas por RR.HH. que el colaborador tiene que responder.

**Layout.** Contenido centrado con margen amplio; título grande; buscador y chips de estado (todas / pendientes / en progreso / finalizadas); tabla con nombre, lanzamiento y estado; empty state dentro de la tabla.

**Funcionalidades y acciones visibles.** Ver encuestas asignadas y su estado; responder; buscar y filtrar.

**Estado en Nexo: `falta`.** Para igualarlo: encuestas de clima con preguntas tipadas (escala, opción, abierta, eNPS), lanzamiento a una audiencia, estado por respondente, anonimato configurable.

**Screenshot de referencia.** `screens/collab/collab_people-experience_surveys.png`

---

## 26. People Experience — resultados del equipo (`/people-experience/manager/surveys`)

**Ruta y propósito.** Vista de líder con los resultados de las encuestas de clima de su equipo.

**Layout.** Igual a la anterior: título, buscador, chips (todas / activas / finalizadas) y tabla con nombre, lanzamiento, fecha de fin y estado; empty state.

**Funcionalidades y acciones visibles.** Ver encuestas del equipo activas y finalizadas; abrir resultados agregados (no capturado).

**Estado en Nexo: `falta`.** Para igualarlo: tablero de resultados por equipo con umbral mínimo de respuestas para preservar el anonimato. Depende de la pantalla 25.

**Screenshot de referencia.** `screens/collab/collab_people-experience_manager_surveys.png`

---

## 27. Encuestas (`/surveys`)

**Ruta y propósito.** Encuestas y formularios generales (NPS interno, evaluación de beneficios, buzón de sugerencias, canal de denuncias anónimo).

**Layout.** Título; tabs (disponibles con punto indicador de pendientes / completadas); buscador ancho; lista de tarjetas-fila de ancho completo con ícono en círculo (distinto para anónimas), título en negrita y, si corresponde, la marca "Encuesta anónima" debajo.

**Funcionalidades y acciones visibles.** Responder encuestas disponibles; ver completadas; identificar encuestas anónimas; usar formularios permanentes (sugerencias, denuncias).

**Estado en Nexo: `falta`.** Para igualarlo: motor de encuestas/formularios simple compartido con People Experience, con modo anónimo y formularios permanentes; indicador de pendientes en la pestaña.

**Screenshot de referencia.** `screens/collab/collab_surveys.png`

---

## 28. Mis documentos (`/documents`)

**Ruta y propósito.** Documentos personales del colaborador (por ejemplo recibos de sueldo) organizados en carpetas.

**Layout.** Título; sección "Carpetas" con selector de vista grilla/lista a la derecha; tarjetas de carpeta compactas (ícono, nombre y cantidad de archivos).

**Funcionalidades y acciones visibles.** Ver y descargar documentos personales; alternar vista; firma o confirmación de lectura de recibos (inferido, no visible).

**Estado en Nexo: `falta`.** Para igualarlo: documentos asociados al legajo (carga individual o masiva por admin con asignación por persona), carpetas por tipo, descarga, y opcionalmente conformidad/firma del recibo. Visible desde "Mi legajo" o como pantalla propia.

**Screenshot de referencia.** `screens/collab/collab_documents.png`

---

## 29. Marketplace (`/marketplace`)

**Ruta y propósito.** Clasificados internos entre colaboradores (vender o regalar artículos).

**Layout.** Dos columnas, como el Muro.
- Principal: título; compositor en tarjeta (avatar + botón ancho contorneado "Crear publicación para vender" con ícono de lápiz, que abre el formulario); feed de publicaciones con la misma tarjeta del muro: avatar y nombre del vendedor, fecha y hora larga, menú de tres puntos, precio destacado en negrita como primera línea, descripción en texto libre (con emojis) truncada con "Ver más", y debajo las fotos del artículo en un carrusel con indicadores; al pie, reacciones, "Comentar" y contador de comentarios.
- Derecha: tarjeta angosta "Mis publicaciones" con el contador grande de publicaciones propias y el enlace "Ver publicaciones".

**Funcionalidades y acciones visibles.** Publicar artículos con precio, descripción y varias fotos; recorrer las fotos en carrusel; reaccionar y comentar (la conversación entre comprador y vendedor ocurre en los comentarios); menú por publicación; ver y gestionar mis publicaciones.

**Estado en Nexo: `falta`.** Para igualarlo: publicación de tipo marketplace (precio, descripción, fotos múltiples, estado disponible/vendido) reutilizando el modelo de posts, reacciones y comentarios del muro (`posts.kind`) y el componente de tarjeta del muro con carrusel de imágenes; tarjeta lateral con el contador de mis publicaciones. Depende de los adjuntos de imágenes del Muro. Prioridad baja.

**Screenshot de referencia.** `screens/collab/collab_marketplace.png`

---

## 30. Perfil (`/profile/<id>`)

**Ruta y propósito.** Perfil público de una persona (en la captura, el propio) con sus datos y su actividad.

**Layout.** Tarjeta de cabecera ancha con imagen de portada (vacía) y botón "Editar portada"; avatar circular grande superpuesto con botón de cámara; nombre en grande; líneas con ícono para cumpleaños y antigüedad en la organización; a la derecha, botones "Organigrama" y "Editar perfil". Debajo, dos columnas: menú vertical de secciones (información / muro / grupos) con el activo en píldora gris, y tarjeta "Datos" con pares rótulo-valor en grilla (fecha de contratación, PIN de kiosco).

**Funcionalidades y acciones visibles.** Editar portada, foto y perfil; ir a la persona en el organigrama; ver los datos públicos, las publicaciones de la persona y sus grupos.

**Estado en Nexo: `parcial`.** `/panel/legajo` ("Mi legajo") muestra los datos del legajo propio en solo lectura. Para igualarlo:
- UI: cabecera con portada, avatar grande, cumpleaños y antigüedad, botones de acción; menú de secciones + tarjeta de datos en grilla.
- Funcionalidad: perfil público de cualquier persona (no solo el propio), foto y portada editables, campos autoeditables controlados por admin, pestañas con las publicaciones y grupos de la persona, enlace al organigrama, PIN para fichar en kiosco.

**Screenshot de referencia.** `screens/collab/collab_profile_13973460.png`

---

## Resumen de brechas

Conteo por estado en Nexo (31 secciones: shell + 30 rutas): **ya existe 0 · parcial 12 · falta 19**.

| # | Módulo | Estado en Nexo | Prioridad sugerida |
|---|--------|----------------|--------------------|
| 0 | Shell global (top bar, buscador, notificaciones, sidebar con grupos) | parcial | alta |
| 1 | Muro | parcial | alta |
| 2 | Grupos | falta | media |
| 3 | Noticias | parcial | alta |
| 4 | Librerías de conocimiento | falta | media |
| 5 | Eventos | falta | media |
| 6 | Portal de servicios | falta | media |
| 7 | Reconocimientos | parcial | alta |
| 8 | Turnos laborales | parcial | alta |
| 9 | Reloj | parcial | alta |
| 10 | Control horario | parcial | alta |
| 11 | Vacaciones y permisos — colaborador | parcial | alta |
| 12 | Vacaciones y permisos — líder | parcial | alta |
| 13 | Desempeño | falta | media |
| 14 | Objetivos | falta | media |
| 15 | Personas (directorio) | parcial | alta |
| 16 | Organigrama | parcial | alta |
| 17 | Archivos | falta | media |
| 18 | Cursos | falta | media |
| 19 | Rutas de aprendizaje | falta | media |
| 20 | Sesiones | falta | baja |
| 21 | Empleos — gestión | falta | media |
| 22 | Empleos — internos | falta | baja |
| 23 | Onboarding | falta | media |
| 24 | Mis tareas | falta | media |
| 25 | People Experience — mis encuestas | falta | media |
| 26 | People Experience — resultados del equipo | falta | media |
| 27 | Encuestas | falta | media |
| 28 | Mis documentos | falta | media |
| 29 | Marketplace | falta | baja |
| 30 | Perfil | parcial | alta |

Criterio de prioridad: **alta** = núcleo de RR.HH. o comunicación que Nexo ya toca (cerrar la brecha de UI y funcionalidad sobre módulos existentes); **media** = módulo nuevo de valor; **baja** = marginal o dependiente de otro módulo nuevo.

Pendientes de la segunda pasada: la pestaña de aprobaciones de Control horario (10) sin el modal de novedad, el formulario de envío de un reconocimiento (7) y el detalle de publicación, noticia, curso, evento y una solicitud del portal de servicios.

# Humand — Panel de administración, pantalla por pantalla

Benchmark funcional y de UI del lado admin de Humand (`admin.humand.co`), para reproducir en Nexo la arquitectura de información, el layout, los componentes y las funcionalidades. Feature: `odd/tasks/humand-benchmark.md` (T3, S1–S3).

Criterio (S3): se describe estructura y comportamiento con palabras propias. No se copian logo, nombre, paleta ni tipografía de marca, íconos o ilustraciones propias, ni textos largos de la interfaz. No aparecen nombres de personas ni datos del tenant. Los nombres cortos de botones, pestañas y columnas se citan solo cuando hace falta para identificar el componente.

Fuente: 47 capturas de listado (una por ruta) más 16 capturas de pasadas posteriores (`deep_*`, incluidas tres `_v2`) con formularios, pestañas y menús. Cada captura tiene su estructura extraída (títulos, botones, pestañas, columnas, labels y placeholders). En una tercera y una cuarta pasada se recapturaron ya cargadas todas las pantallas que habían quedado en skeleton o spinner. Las pocas partes que siguen sin verse están indicadas, y en esos casos el contenido sale de la estructura extraída:

- El detalle de usuario.
- La parte baja de algunos formularios.
- Las columnas de canjes, porque el tenant no tiene datos.

Screenshots: `screens/admin/` (local, ignorado por git; contienen datos personales del tenant).

Estado en Nexo (lectura de `src/*.rs`, `migrations/` y `README.md` al 2026-12-04):

- **ya existe**: Nexo cubre la funcionalidad del listado y las acciones principales.
- **parcial**: Nexo tiene el dato o una parte del flujo, pero le faltan la pantalla de administración o funciones clave.
- **falta**: no hay nada equivalente.

Contexto de Nexo:

- Un solo panel (`/panel/*`) con ítems según el rol (admin, líder, colaborador). No hay consola de administración separada.
- Admin: legajos (alta, edición y baja lógica, con búsqueda de texto en el cliente) y aprobaciones.
- Datos sembrados sin ABM: áreas (`departments`), tipos de licencia (`leave_types`), turnos (`shifts`) y valores (`company_values`).
- Asistencia: fichaje web entrada/salida, vista mensual, asignación de turno por día y semana del equipo.
- Muro: posts, reacciones, comentarios y audiencia por área. Noticias: solo las publica el admin, se pueden fijar.
- Cultura: reconocimientos con puntos fijos (10/25/50), canjes de texto libre que aprueba el admin y celebraciones.
- Organigrama, multi-tenant (`organizations` + `tenant_id`) y configuración por variables de entorno.

---

## Shell del panel admin

**Ruta y propósito.** Es el contenedor común de todas las rutas de `admin.humand.co`. La consola de administración está separada de la app del colaborador (otro host): el admin entra a un entorno propio, con navegación propia, para configurar la comunidad.

**Layout y componentes.**

- **Header fijo** (alto ~72 px, fondo blanco, borde inferior):
  - Izquierda: botón hamburguesa que colapsa la sidebar, logo del tenant y un badge que dice que estás en la consola admin.
  - Derecha: botón sólido para dar feedback, botón outline de novedades del producto, ícono de ayuda (menú de soporte), selector de idioma (globo) y avatar con iniciales (menú de cuenta).
- **Sidebar izquierda** (~280 px, fondo claro, ítems con ícono de línea y texto):
  - El ítem activo va resaltado con fondo de color suave y bordes redondeados.
  - Hay ítems simples y grupos colapsables con chevron, por ejemplo control de asistencia → políticas de marcaje, terminales kiosk y configuraciones generales. Al expandirse, los subítems quedan dentro de un bloque con fondo.
  - La hamburguesa colapsa la sidebar a un riel de íconos de ~72 px (se ve en librerías y en el catálogo de servicios).
  - Al pie hay un crédito del proveedor y la sidebar tiene scroll propio.
- **Orden observado en la sidebar**: Descubre · Estadísticas · Gana HuCoins · Usuarios · Grupos · Segmentación · Regiones y sedes · Prode · Horarios y turnos · Control de asistencia (▸) · Noticias · Librerías de conocimiento · Formularios y trámites · People Experience (▸) · Aprendizaje (▸) · Gestión de servicios (▸) · Sammy AI (▸) · Archivos · Documentos personales (▸ Documentos, Configuración) · Accesos rápidos · Vacaciones y permisos · Competencias · Desempeño (▸) · Objetivos · Comunicación (▸) · Ajustes (▸) · Apps.
  - El orden es casi plano: no hay encabezados de sección. La agrupación por dominio que usa este documento es una propuesta para Nexo.
- **Área de contenido**: fondo gris muy claro y padding ~24 px. Algunas páginas usan todo el ancho y otras (ajustes, seguridad, people experience, borradores) un contenedor centrado de ~1000 px.

**Patrones comunes de listado y ABM** (se repiten en casi todas las rutas):

1. **Cabecera de página**:
   - Título H1 y, a veces, un subtítulo explicativo de una línea.
   - CTA primario arriba a la derecha (sólido, con ícono "+"). A veces es un *split button* con dropdown: nuevo usuario, nueva segmentación, nuevo tipo de política, nueva encuesta, nuevo horario.
   - Botones secundarios outline al lado (descargar reporte, ver tutorial, ajustes, crear perfil).
   - Menú kebab de página para acciones raras.
2. **Pestañas subrayadas** bajo la cabecera para subsecciones de un mismo módulo. La activa lleva fondo suave y subrayado de color.
3. **Barra de filtros**:
   - Buscador de ancho completo con ícono de lupa.
   - Botón outline para filtrar (abre un panel de filtros), dropdowns de filtro rápido (estado) y botón cuadrado de descarga (exportar).
   - *Chips* de filtro rápido (todas / activas / finalizadas / borradores; ya lanzado / próximamente), con check en el chip activo.
   - En métricas, *chips* de filtro aplicados removibles más un botón para agregar filtro.
4. **Tabla**:
   - Encabezado gris con esquinas redondeadas y filas blancas altas (~60–70 px).
   - Columnas ordenables con flecha y columnas con ícono de ayuda (tooltip).
   - Última columna con kebab de acciones por fila.
   - Checkbox de selección múltiple en archivos y en las pestañas de permisos/colaboradores de reconocimientos, con acción masiva ("cambiar permisos de N usuarios").
5. **Celdas ricas**:
   - Avatar con nombre y email(s) debajo; título con subtítulo gris (tipo de encuesta, cantidad de preguntas y autor).
   - *Pills* de estado: verde = activo, gris = desactivado o borrador, ámbar = en uso, violeta = finalizada.
   - Barra de progreso con porcentaje (participación, respuestas).
   - Toggle inline de estado (accesos rápidos).
   - Control de posición con flechas arriba/abajo y el número de orden (formularios, encuestas, accesos rápidos).
6. **Paginación**, en tres variantes:
   - Clásica: filas por página + "1–7 de 7" + flechas.
   - Infinita: "cargar más" y, al final, una barra que indica el fin del listado con contador "N de N" y un botón para volver arriba.
   - Paginador numérico (períodos de reconocimientos).
7. **Hub de configuración**: grilla o lista de tarjetas (ícono en círculo de color, título, descripción de una o dos líneas y chevron) que llevan a subpantallas. Se usa en ajustes de aprendizaje, gestión de agentes, configuraciones de asistencia, base de conocimiento de IA y configuración de documentos.
8. **Tarjetas de resumen (KPI)** sobre la tabla: medio donut, distribución por tipo y conteo por estado (sesiones, rutas, cursos, estadísticas).
9. **Estados de carga y vacíos**:
   - Skeletons con la misma forma que la tabla o las tarjetas.
   - Empty state centrado con ícono en círculo, frase corta y CTA outline (borradores).
10. **Creación en pantalla completa**: crear grupo y crear categoría de reconocimiento abren una vista *full-screen* que reemplaza el shell.
    - Header propio con título y botón de cerrar.
    - Pie fijo con "Cancelar" (link) a la izquierda y CTA primario a la derecha, deshabilitado hasta que el formulario es válido.
    - Dos formatos: *stepper* horizontal numerado (información básica → segmentación → revisión) o navegación lateral de secciones (configuración / colaboradores).
11. **Onboarding de producto**:
    - *Coachmarks* oscuros anclados a un elemento, con ilustración y botón de confirmación ("los ajustes cambiaron de lugar").
    - Modales de novedad o *upsell* con ilustración a la izquierda y texto con CTA a la derecha.

**Estado en Nexo: parcial.**

- `src/layout.rs` tiene una sidebar oscura de 240 px con lista plana según el rol y un topbar con nombre, rol y botón de salir. En móvil, la navegación es un scroller horizontal.
- No hay consola admin separada, grupos colapsables, riel de íconos, ayuda, idioma, menú de avatar ni badge de contexto.
- Tampoco existen componentes reutilizables de tabla, filtros, paginación, *pills*, hub de tarjetas ni vistas de creación en pantalla completa.

**Qué cambiaría en Nexo:**

- Crear un área `/admin/*` con su propio `AdminShell`:
  - Sidebar clara agrupada por dominio, colapsable a riel de íconos.
  - Header con contexto "Admin", ayuda y menú de cuenta.
  - Acceso solo para el rol admin (y, más adelante, roles personalizados).
- Extraer una librería de componentes Leptos:
  - `PageHeader` (título, subtítulo y acciones), `Tabs`, `SearchBar`, `FilterButton` con panel, `DataTable` (orden, kebab, selección múltiple, skeleton, empty state), `StatusPill`, `Pagination` (clásica e infinita), `ConfigHubCard`, `StatCard`.
  - `FullScreenForm` con `Stepper` y pie fijo de acciones.

**Screenshot de referencia:** `screens/admin/admin_discover-humand.png` (sidebar expandida), `screens/admin/admin_library.png` (sidebar colapsada), `screens/admin/admin_time-tracking_policies.png` (grupo expandido), `screens/admin/admin_documents.png` (parte baja de la sidebar).

---

## 1. General / Estadísticas

### 1.1 Descubre (`/discover-humand`)

**Ruta y propósito.** Es la portada del admin: una vitrina de novedades del producto y un catálogo de apps, con contenido del proveedor y no del tenant.

**Layout y componentes.**

- Contenedor centrado con título y subtítulo, y pestañas para novedades y apps.
- Carrusel grande (imagen a la izquierda, texto con CTA a la derecha, flechas e indicadores de puntos).
- *Chips* de filtro (ya lanzado / próximamente) y un select de app.
- Grilla de tarjetas de novedades (tres por fila), cada una con módulo, estado, título, bajada y "ver más".

**Funcionalidades y acciones visibles.**

- Filtrar las novedades por estado y por módulo.
- Pedir contacto comercial desde el carrusel.
- Abrir el detalle de una novedad.
- Ver en la pestaña de apps el catálogo de módulos habilitables.

**Estado en Nexo: falta.** Nexo no tiene un changelog in-app. Si se quiere, alcanza con una página estática de "novedades" alimentada desde un archivo versionado. Es marketing del proveedor y no tiene valor HR.

**Screenshot de referencia:** `screens/admin/admin_discover-humand.png`

### 1.2 Estadísticas (`/insights`)

**Ruta y propósito.** Tablero de adopción y uso de la plataforma: cuántos usuarios hay, cuántos activaron la cuenta y cuántos la usan con frecuencia.

**Layout y componentes.**

- Pestañas: usuarios, actividad y dashboards.
- Barra de acciones con un toggle para excluir usuarios desactivados y un botón para filtrar.
- Tarjeta con medio donut "usuarios según estado" y leyenda (activados vs. sin ingresar, con una frase explicativa cada uno).
- Tarjeta "resumen de usuarios" con cuatro KPI en columnas (totales, activados con % de activación, activos por mes, más frecuentes), cada uno con ícono de ayuda y la última actualización de los datos.
- Una pestaña de gráficos alterna entre activos por mes y activos por semana.
- Al entrar aparece un *coachmark* que presenta los dashboards.

**Funcionalidades y acciones visibles.**

- Filtrar por segmento.
- Excluir desactivados.
- Ver la serie temporal de activos (mensual o semanal).
- Ver dashboards por módulo (pestaña dashboards).

**Estado en Nexo: falta.**

- Nexo tiene sesiones (`sessions`) y legajos con estado, pero no registra la activación (primer ingreso) ni hay métricas.
- Para igualarlo:
  - Registrar el primer login y el último acceso por usuario.
  - Crear la página `/admin/estadisticas` con KPIs (totales, activados, MAU/WAU) y un medio donut.
  - Filtrar por área o segmento y agregar el toggle de desactivados.
  - Más adelante, sumar dashboards por módulo (fichajes, licencias, reconocimientos).

**Screenshot de referencia:** `screens/admin/admin_insights.png`

---

## 2. Personas

### 2.1 Usuarios (`/users`)

**Ruta y propósito.** Es el padrón de la comunidad: alta, baja, invitación y estado de cada persona.

**Layout y componentes.**

- Cabecera con subtítulo, *split button* "nuevo usuario" y kebab de página.
- Tarjeta contenedora con la etiqueta "filtrar por":
  - Dropdown de estado, botón de más filtros y botón cuadrado de descarga.
  - Buscador por nombre, usuario o email.
  - Contador de cantidad total de usuarios.
- Tabla (captura cargada):
  - Nombre: avatar (foto, o logo en la cuenta técnica de integraciones), nombre en negrita y, debajo en gris, dos líneas con el usuario y el email.
  - Fecha de creación (ordenable, viene ordenada ascendente).
  - Fecha de contratación.
  - Estado: *pill* verde "activo" y, debajo, la fecha desde la que tiene ese estado, con tooltip en el encabezado.
  - Kebab por fila.
  - Filas altas (~95 px) por las tres líneas del nombre.
- Paginación infinita (cargar más / volver arriba).
- En el padrón también aparece una cuenta de sistema (la de las automatizaciones o integraciones) mezclada con las personas.

**Funcionalidades y acciones visibles** (listado y segunda pasada, `deep_users_new`):

- El dropdown de "nuevo usuario" ofrece tres caminos: crear el usuario a mano, invitarlo por email o reenviar un recordatorio de ingreso a quien todavía no entró.
- Filtros por estado (activo/inactivo/no ingresó) y un panel de filtros adicionales (segmentos, fechas).
- Exportar el padrón y ordenar por fechas.
- Por novedades del producto, la desactivación se puede programar a futuro.
- La captura `deep_users_detail` (clic en una fila) mostró el mismo listado con la fila resaltada, sin drawer ni detalle.
- **La página de detalle o edición de usuario no se pudo capturar** en ninguna de las pasadas, y el formulario de alta tampoco (solo el menú de opciones). Los campos del perfil de usuario en el admin quedan sin documentar; para referencia, ver el perfil del lado colaborador y las pestañas de perfiles, departamentos y puestos de ajustes (15.1).

**Estado en Nexo: parcial.**

- `/panel/colaboradores` (admin) lista legajos con búsqueda de texto en el cliente (nombre, email, puesto), alta y edición en formulario (nombre, apellido, email, puesto, área, jefe, ubicación, teléfono, fecha de ingreso) y baja lógica (`status`).
- Faltan: el usuario separado del legajo en la UI (los `users` se crean por seed), la invitación por email con estado "sin ingresar" y recordatorio, los filtros por estado y segmento, el export CSV/Excel, la paginación del servidor, el contador total, la fecha de creación y la de cambio de estado (`status_changed_at`), el avatar, las cuentas de servicio para integraciones y la desactivación programada.
- Para igualarlo:
  - Mover la pantalla a `/admin/usuarios`.
  - Agregar `invited_at`/`activated_at` y un token de invitación, y un *split button* con crear / invitar / recordar.
  - Agregar filtros y export, y paginar en el servidor.

**Screenshot de referencia:** `screens/admin/admin_users.png` (listado cargado), `screens/admin/deep_users_new.png` (menú de alta), `screens/admin/deep_users_detail.png` (clic en fila, sin detalle).

### 2.2 Grupos (`/groups`)

**Ruta y propósito.** Comunidades o espacios dentro de la red social interna (por interés, sede, equipo), cada uno con su nivel de privacidad.

**Layout y componentes.**

- Cabecera con "descargar reporte" (outline) y "crear grupo" (primario).
- Buscador dentro de una tarjeta.
- Tabla con encabezados en mayúsculas pequeñas:
  - Nombre (con ícono del grupo; ordenable).
  - Miembros.
  - Fecha de creación.
  - Tipo de privacidad: ícono con texto (abierto = ojo, secreto = candado, cerrado = círculo tachado).
  - Kebab.
- Paginación clásica.

**Funcionalidades y acciones visibles.**

- Crear, editar y eliminar grupos (kebab).
- Descargar el reporte de grupos.
- Ordenar por nombre, miembros o fecha.
- **Alta de grupo** (`deep_groups_new`), vista *full-screen* con navegación lateral en dos secciones:
  1. **Configuración**: nombre del grupo (input con ayuda debajo), ícono (selector que abre una galería) e imagen de portada (zona de *drag & drop* con link para elegir archivo). Por el layout, más abajo deberían seguir la privacidad y otras opciones; quedan fuera de la captura.
  2. **Colaboradores**: selección de miembros.
  - Pie fijo con cancelar y "crear grupo", deshabilitado hasta completar el nombre.

**Estado en Nexo: falta.** El muro de Nexo solo segmenta por área (`posts.department_id`); no hay grupos ni privacidad. Para igualarlo:

- Crear las tablas `groups` (nombre, ícono, portada, privacidad abierto/cerrado/secreto) y `group_members` (rol miembro/admin).
- Agregar el ABM `/admin/grupos` con creación en pantalla completa.
- Agregar en el muro el feed por grupo y la publicación dirigida a grupos.

**Screenshot de referencia:** `screens/admin/admin_groups.png`, `screens/admin/deep_groups_new.png`

### 2.3 Segmentación (`/segmentation`)

**Ruta y propósito.** Define los ejes con los que se clasifica a las personas (área, jerarquía, ubicación, unidad de negocio, etc.). Esos segmentos se usan después en audiencias, políticas, filtros y permisos de todos los módulos.

**Layout y componentes.**

- Cabecera con *split button* "nueva segmentación".
- Grilla de tarjetas, tres por fila:
  - Cada tarjeta es un eje, con título, visibilidad y kebab (editar, eliminar).
  - Dentro, una lista de *pills* con cada valor, el conteo de personas con ícono, editar (lápiz) y eliminar (tacho).
  - Botón ancho "agregar ítem" al pie de la tarjeta.
- La última tarjeta, con borde punteado y "+", sirve para crear un eje nuevo.

**Funcionalidades y acciones visibles.**

- Crear ejes y valores, renombrar y borrar.
- Ver cuántas personas tiene cada valor.
- Definir la visibilidad del eje (quién lo ve en perfiles).
- El dropdown del CTA sugiere más opciones de creación (por ejemplo, importar o usar un eje predefinido).

**Estado en Nexo: parcial.**

- Nexo tiene un solo eje fijo, el área (`departments`, sin ABM en la UI); la jerarquía sale de `manager_id`, la ubicación es texto libre (`employees.location`) y el rol es fijo.
- Para igualarlo:
  - Crear las tablas `segment_dimensions` (nombre, visibilidad) y `segment_values`, más `employee_segments`.
  - Migrar el área a un eje más (o mantenerla como eje de sistema).
  - Agregar el ABM con tarjetas y conteos.
  - Reutilizar los segmentos como audiencia en el muro, las noticias, las licencias y los turnos.

**Screenshot de referencia:** `screens/admin/admin_segmentation.png`

### 2.4 Regiones y sedes (`/regions`)

**Ruta y propósito.** Catálogo jerárquico de regiones (país · provincia o ciudad) con sus sedes físicas, al que se asignan personas, terminales de fichaje y políticas.

**Layout y componentes.**

- Cabecera con "crear región".
- Una tarjeta-fila de ancho completo por región:
  - Ícono de ubicación en un círculo.
  - Título "país · región" en negrita y, debajo, la cantidad de sedes.
  - A la derecha, una pila de avatares superpuestos (foto o iniciales) con un contador "+N" de las personas asignadas, y kebab.
- No hay buscador ni paginación: la lista es corta.

**Funcionalidades y acciones visibles.**

- Crear, editar y eliminar regiones.
- Gestionar las sedes dentro de cada región (el contador de sedes sugiere que se entra a la región para administrarlas).
- Ver de un vistazo a cuántas personas alcanza cada región.

**Estado en Nexo: falta.** Solo existe el texto libre `employees.location`. Para igualarlo:

- Crear las tablas `regions` (país, nombre) y `sites` (región, nombre, dirección, zona horaria) con FK desde el legajo y desde las terminales.
- Agregar el ABM en lista de tarjetas con conteo de sedes y pila de avatares.

**Screenshot de referencia:** `screens/admin/admin_regions.png`

---

## 3. Control horario

### 3.1 Horarios y turnos (`/work-schedules`)

**Ruta y propósito.** Define horarios fijos (por día de la semana) y asigna horarios o turnos a las personas, con una vista de calendario semanal de la planificación.

**Layout y componentes.**

- Cabecera con título y subtítulo.
- Pestañas: lista de horarios y calendario.
- **Lista de horarios**:
  - Buscador y *split button* "nuevo horario" (outline, con chevron).
  - Tabla con nombre (puede ocupar dos líneas, con el formato "lugar · días") y una columna por día, de lunes a domingo. Cada celda es un *chip*: outline con el rango "HH:MM - HH:MM" en los días laborables, o gris con la marca de día de descanso (truncada) en los no laborables. Kebab por fila.
  - El tenant tiene un único horario fijo de lunes a viernes con fin de semana de descanso.
- **Calendario** (`deep_ws_tab_Calendario`):
  - Buscador, selector de semana (flechas y rango de fechas) y botón para filtrar.
  - Grilla con la primera columna fija para colaboradores (con contador total y avatar o iniciales) y una columna por día con fecha.
  - Cada celda muestra el nombre del horario (truncado) y el rango horario, o la marca de día de descanso en gris.
  - Scroll horizontal.
  - Al pie, checkboxes para mostrar el nombre y mostrar el horario.

**Funcionalidades y acciones visibles.**

- Crear horarios semanales; el dropdown sugiere variantes como horario fijo o turno rotativo.
- Asignarlos a personas o segmentos (sede, área, puesto) y editar o duplicar desde el kebab.
- Navegar por semanas, filtrar por segmento y buscar por persona.

**Estado en Nexo: parcial.**

- `src/attendance.rs` tiene plantillas de turno (`shifts`: nombre, inicio, fin; sembradas, sin ABM), asignación de un turno por persona y día (`shift_assignments`) y una vista semanal del equipo (`/panel/turnos`, scoping por líder).
- Faltan: el horario por día de la semana (plantilla semanal con descansos), el ABM de horarios, la asignación masiva por segmento, la grilla calendario con todas las personas, la búsqueda y los filtros, y las alertas.
- Para igualarlo:
  - Crear `work_schedules` con `work_schedule_days` (día, inicio, fin, descanso) y la asignación persona → horario con vigencia.
  - Construir la vista calendario de semana completa en `/admin/horarios`.

**Screenshot de referencia:** `screens/admin/admin_work-schedules.png` (lista de horarios), `screens/admin/deep_ws_tab_Calendario.png`

### 3.2 Políticas de marcaje (`/time-tracking/policies`)

**Ruta y propósito.** Reglas de fichaje (desde dónde y cómo se puede marcar, tolerancias, geolocalización, quién aprueba las correcciones) y la configuración de aprobadores de marcas.

**Layout y componentes.**

- Cabecera con "nueva política".
- Pestañas: políticas y aprobadores.
- La captura muestra el contenido vacío (probablemente todavía cargando). Está dentro del grupo colapsable de asistencia en la sidebar.

**Funcionalidades y acciones visibles.**

- Crear políticas de marcaje y asignarlas a segmentos.
- Definir el circuito de aprobadores para correcciones o marcas fuera de regla.

**Estado en Nexo: falta.**

- El fichaje web de Nexo es libre: entrada y salida con validación de secuencia, sin políticas, geocerca, tolerancias ni circuito de aprobación de marcas.
- Para igualarlo:
  - Crear `attendance_policies` (canales permitidos web/kiosk/app, tolerancias, geolocalización opcional, requerir aprobación) asignables por segmento.
  - Agregar `attendance_approvers` y las solicitudes de corrección de marca con aprobación, reutilizando el patrón de `/panel/aprobaciones`.

**Screenshot de referencia:** `screens/admin/admin_time-tracking_policies.png`

### 3.3 Terminales kiosk (`/time-tracking/kiosk`)

**Ruta y propósito.** Alta y vinculación de dispositivos compartidos (tablet en una recepción o depósito) donde las personas fichan con PIN.

**Layout y componentes.**

- Cabecera con un subtítulo largo y dos botones, "crear terminal" (primario) y "aprende a vincular" (outline, abre una guía).
- Lista en tarjeta con una fila por terminal: título (sede · punto) en negrita, descripción truncada en una línea, botón outline "vincular" y kebab.

**Funcionalidades y acciones visibles.**

- Crear la terminal con nombre y descripción, y restringirla a los colaboradores de una sede.
- Vincular el dispositivo (probablemente con un código).
- Editar o eliminar desde el kebab.

**Estado en Nexo: falta.** Para igualarlo:

- Crear `kiosk_terminals` (sede, descripción, código de vinculación, token del dispositivo) y un PIN por empleado.
- Construir la ruta pública `/kiosk/<token>` para fichar con PIN (las marcas guardan su origen: web o kiosk).
- Agregar el ABM con flujo de vinculación.

**Screenshot de referencia:** `screens/admin/admin_time-tracking_kiosk.png`

### 3.4 Configuraciones generales de asistencia (`/time-tracking/general-settings`)

**Ruta y propósito.** Ajustes globales del cálculo de horas.

**Layout y componentes.**

- Contenedor centrado.
- Hub de dos tarjetas con chevron: horas categorizadas (categorías de hora trabajada) y bolsa de horas (vencimiento y acumulación de horas extra).
- Separador y una sección con radio-cards para la asignación de horas nocturnas: al día de inicio del turno o a la fecha del calendario, cada opción con una explicación en gris.

**Funcionalidades y acciones visibles.**

- Crear categorías de horas (normal, extra, nocturna, feriado…).
- Configurar la bolsa de horas: vencimiento, tope y destino (liquidación o descarte).
- Elegir el criterio de imputación de las horas nocturnas.

**Estado en Nexo: falta.** Nexo solo calcula las horas trabajadas por día a partir de los pares entrada/salida. Para igualarlo:

- Crear `attendance_settings` por tenant (criterio nocturno), `hour_categories` y reglas de bolsa de horas.
- Calcular las horas categorizadas en el resumen mensual.

**Screenshot de referencia:** `screens/admin/admin_time-tracking_general-settings.png`

---

## 4. Comunicación

### 4.1 Noticias (`/news`)

**Ruta y propósito.** Gestión de las noticias institucionales que los colaboradores ven en la app.

**Layout y componentes.**

- Cabecera con "nueva noticia".
- Tarjeta con buscador de ancho completo y, debajo, una tabla de filas altas sin encabezado gris:
  - Título, truncado con elipsis en una línea.
  - Tópicos: *chips* outline con bordes redondeados (varios por noticia, hacen salto de línea si no entran) o un guion si no tiene.
  - Fecha de publicación.
  - Creador (truncado).
  - Acciones (kebab).
- No hay columna de estado visible en la captura.

**Funcionalidades y acciones visibles.**

- Crear noticias y buscarlas.
- Clasificarlas con tópicos (etiquetas libres, por ejemplo logro, evento, beneficios), que después sirven para filtrar en la app.
- Desde el kebab: editar, eliminar y copiar el enlace de la noticia (la acción de copiar aparece en la estructura extraída).

**Estado en Nexo: parcial.**

- `/panel/noticias`: el admin publica noticias (título y cuerpo, audiencia por área), las puede fijar, y los demás reaccionan y comentan.
- Faltan: un listado admin con búsqueda, editar y eliminar, los tópicos, el enlace directo, la portada, la segmentación fina, los estados (borrador / programada) y las métricas de lectura.
- Para igualarlo:
  - Agregar `/admin/noticias` con tabla (título, tópicos, fecha de publicación, creador) y kebab de editar, duplicar, eliminar y copiar enlace.
  - Crear `news_topics` y `post_topics` para las etiquetas.
  - Agregar la publicación programada.

**Screenshot de referencia:** `screens/admin/admin_news.png`

### 4.2 Librerías de conocimiento (`/library`)

**Ruta y propósito.** Base de artículos internos organizados por librería (políticas, beneficios, salud, reservas, buzón de sugerencias, plan de carrera…), que también alimenta al asistente de IA.

**Layout y componentes.**

- Layout *master-detail*: la sidebar global se colapsa a riel de íconos.
- Panel izquierdo de ~350 px con buscador, encabezado "artículos" y dos íconos: reordenar (arrastrar) y agregar (+).
- Lista de librerías con ícono, punto de estado (verde = publicada, gris = borrador) y chevron para entrar.
- Panel derecho con la vista previa del artículo (portada grande, título y cuerpo), en skeleton en la captura.

**Funcionalidades y acciones visibles.**

- Crear librerías y artículos, reordenarlos y buscar.
- Manejar el estado de borrador o publicado y navegar en jerarquía (librería → artículos).

**Estado en Nexo: falta.** Para igualarlo:

- Crear `knowledge_libraries` (ícono, orden, estado, audiencia) y `knowledge_articles` (cuerpo enriquecido, portada, estado).
- Construir un editor *master-detail* en `/admin/librerias` y la lectura en el panel del colaborador.

**Screenshot de referencia:** `screens/admin/admin_library.png`

### 4.3 Formularios y trámites (`/forms`)

**Ruta y propósito.** Formularios internos que el colaborador completa (postulaciones internas, referidos, altas, reintegro de gastos, incidentes, cambios de turno), con sus respuestas.

**Layout y componentes.**

- Pestañas grandes como título: formularios y respuestas. CTA "nuevo formulario".
- Buscador por título.
- Lista de filas-tarjeta (cada fila es una tarjeta separada con sombra) con:
  - Ícono de documento y título.
  - Estado (*pill* verde activo).
  - Fecha de creación (ordenable).
  - Creador.
  - Posición, con flechas para subir o bajar el orden en que aparecen en la app (ícono de ayuda en el encabezado).
  - Kebab.

**Funcionalidades y acciones visibles.**

- Crear, editar, activar o desactivar y reordenar formularios.
- Ver respuestas en su pestaña y copiar el enlace.
- El kebab ofrece acciones por formulario (editar, duplicar, eliminar, ver respuestas).

**Estado en Nexo: falta.** Para igualarlo:

- Crear un constructor de formularios (`forms` y `form_fields` con tipos texto, opción, fecha, archivo) y `form_responses`.
- Agregar la pestaña de respuestas con export.
- Ordenar con un campo de posición.
- Podría reutilizarse para trámites con aprobación.

**Screenshot de referencia:** `screens/admin/admin_forms.png`

### 4.4 Encuestas (`/surveys`)

**Ruta y propósito.** Encuestas simples (pulso, satisfacción, autoevaluación) distintas de las de People Experience.

**Layout y componentes.**

- Mismo patrón que formularios: CTA "nueva encuesta", buscador por título y filas-tarjeta.
- Columnas: título, una barra de progreso con % y la cantidad de respuestas, estado (*pill* gris desactivado), fecha de creación, creador, posición con flechas y kebab.

**Funcionalidades y acciones visibles.**

- Crear y activar o desactivar encuestas, reordenarlas y seguir el avance de las respuestas.
- Copiar el enlace.

**Estado en Nexo: falta.**

- Puede compartir el motor del constructor de formularios (4.3) con un tipo "encuesta" (respuestas anónimas opcionales y resultados agregados).
- Hay que agregar la barra de progreso de respuestas sobre la audiencia.

**Screenshot de referencia:** `screens/admin/admin_surveys.png`

### 4.5 Borradores para revisar (`/communication/drafts`)

**Ruta y propósito.** Permisos de redacción delegada: qué colaboradores pueden redactar comunicaciones que otro publica (flujo de borrador → revisión → publicación con autor final).

**Layout y componentes.**

- Contenedor centrado con título, subtítulo y CTA "conceder permiso".
- Buscador.
- Tabla con encabezados en mayúscula: nombre, última actualización, autor final y acciones.
- Empty state centrado con ícono de info, frase y botón outline para conceder permiso.

**Funcionalidades y acciones visibles.**

- Conceder o revocar el permiso de redactar borradores.
- Definir quién figura como autor final de lo que se publica.

**Estado en Nexo: falta.** En Nexo solo el admin publica noticias y cualquiera publica en el muro. Para igualarlo:

- Agregar el estado `draft`/`in_review` a `posts`.
- Crear `draft_permissions` (redactor → autor final) y una bandeja de revisión para el admin.

**Screenshot de referencia:** `screens/admin/admin_communication_drafts.png`

---

## 5. People Experience

### 5.1 Encuestas de People Experience (`/people-experience/surveys`)

**Ruta y propósito.** Encuestas de clima y experiencia con banco de preguntas, dimensiones y escalas, lanzadas a segmentos y medidas por participación. Incluye encuestas atadas a flujos (por ejemplo, del onboarding).

**Layout y componentes.**

- Contenedor centrado con título, subtítulo y *split button* "nueva encuesta".
- Buscador y *chips* de filtro: todas, activas, finalizadas y borradores.
- Tabla:
  - Nombre con subtítulo del tipo (tradicional o flujo de trabajo).
  - Creado por (avatar o logo y nombre).
  - Fecha de lanzamiento.
  - Participación (barra y %).
  - Estado: *pill* verde activa o ámbar en uso.
  - Kebab.
- Paginación infinita.

**Funcionalidades y acciones visibles.**

- Crear una encuesta desde cero o desde plantilla (dropdown).
- Filtrar por estado, seguir la participación y ver resultados (kebab).
- Las encuestas de flujo se disparan por eventos del ciclo de vida.

**Estado en Nexo: falta.** Para igualarlo:

- Crear un módulo `px`: `px_surveys` (tipo, audiencia por segmento, ventana de lanzamiento y cierre, anonimato) con `px_questions` y `px_responses`.
- Agregar el listado con *chips* de estado y participación, y el reporte de resultados por dimensión.

**Screenshot de referencia:** `screens/admin/admin_people-experience_surveys.png`

### 5.2 Banco de preguntas (`/people-experience/questions-bank`)

**Ruta y propósito.** Repositorio reutilizable de preguntas agrupadas por dimensión (satisfacción, comunicación, relación con el líder, oportunidades…) con escalas de puntaje.

**Layout y componentes.**

- Pestañas: preguntas, dimensiones y escalas de puntaje.
- Acciones: "crear dimensión" (outline) y "nueva pregunta" (primario).
- Buscador y "filtrar por".
- Tabla con la pregunta (y la dimensión como subtítulo gris), el tipo (por ejemplo, escala tipo Likert) y kebab.
- Paginación con "cargar más".

**Funcionalidades y acciones visibles.**

- ABM de preguntas, dimensiones y escalas.
- Filtrar por dimensión o tipo.

**Estado en Nexo: falta.** Para igualarlo, agregar las tablas `px_dimensions`, `px_scales` y `px_question_bank` con un ABM de tres pestañas.

**Screenshot de referencia:** `screens/admin/admin_people-experience_questions-bank.png`

### 5.3 Plantillas de People Experience (`/people-experience/templates`)

**Ruta y propósito.** Encuestas prearmadas por tema (compromiso, trayectoria profesional, diversidad e inclusión, desarrollo, efectividad del líder, clima, versión corta de clima…) listas para lanzar.

**Layout y componentes.**

- Contenedor centrado con título y descripción larga truncada.
- Lista de filas con título en negrita, la cantidad de preguntas y una descripción de dos líneas truncada con elipsis, y un chevron para abrir el detalle.

**Funcionalidades y acciones visibles.**

- Ver una plantilla y lanzar una encuesta a partir de ella (en el detalle).

**Estado en Nexo: falta.**

- Hay que sembrar plantillas propias (contenido original, no copiado) en `px_templates` y armar la lista con detalle y "usar plantilla".

**Screenshot de referencia:** `screens/admin/admin_people-experience_templates.png`

---

## 6. Aprendizaje

### 6.1 Cursos (`/courses`)

**Ruta y propósito.** Catálogo de cursos e-learning (módulos y lecciones) con categoría, estado y avance.

**Layout y componentes.**

- Cabecera con "crear curso".
- Fila de cuatro tarjetas de KPI, como en rutas (la última, colaboradores que finalizaron), y buscador con "filtrar".
- Tabla con columnas: nombre (fija, con separador vertical), categoría, subcategorías (guión si no tiene), estado, finalizados, última modificación (ordenable) y creado por, más kebab. Se puede copiar un dato al portapapeles (por ejemplo, el ID).
  - Estado: *pill* gris "borrador" o verde "activo".
  - Finalizados: fracción "finalizaron / asignados" (por ejemplo, sobre toda la comunidad o sobre un área), lo que muestra que cada curso tiene su audiencia.
  - Categorías de ejemplo: habilidades blandas, competencias en ventas.
- Al entrar aparece un modal de *upsell* de un add-on de generación de cursos con IA, con ilustración y CTA para pedir una demo. Aparece incluso con la página ya cargada, así que tapa el centro de la tabla en la captura (se ven los bordes y las últimas filas).

**Funcionalidades y acciones visibles.**

- Crear y editar cursos, filtrar por categoría o estado, y ver cuántos lo terminaron.
- La generación asistida por IA es un add-on pago.

**Estado en Nexo: falta.** Para igualarlo:

- Crear un módulo LMS: `courses` (categoría, subcategoría, estado borrador/activo, audiencia), `course_modules`, `lessons` (texto, video, archivo, evaluación) y `enrollments` (avance, finalización).
- Agregar el listado con KPIs y la columna de finalizados sobre asignados.

**Screenshot de referencia:** `screens/admin/admin_courses.png` (cargada, con el modal de *upsell* encima)

### 6.2 Rutas de aprendizaje (`/paths`)

**Ruta y propósito.** Secuencias de cursos y contenidos que se asignan como trayecto.

**Layout y componentes.**

- Mismo patrón que cursos: cabecera con "crear ruta".
- Cuatro tarjetas de KPI en fila, cada una con ícono en círculo, etiqueta chica y número grande: total de rutas, colaboradores asignados, en progreso y que finalizaron.
- Buscador con "filtrar".
- Tabla:
  - Nombre (columna fija con separador vertical).
  - Contenido ("N cursos" con un ícono de info que despliega el detalle).
  - Última modificación (ordenable, viene ordenada).
  - Participación (barra fina con %).
  - Estado (*pill* verde activa).
  - Kebab.
- Barra de fin de listado con contador y botón para volver arriba.

**Funcionalidades y acciones visibles.**

- Crear rutas con cursos ordenados, asignarlas a una audiencia y seguir la participación y la finalización.
- Filtrar por estado y ver qué cursos componen cada ruta.

**Estado en Nexo: falta.** Depende de 6.1: hacen falta `learning_paths` y `learning_path_items` (ordenables), con las métricas de asignados, en progreso y finalizados.

**Screenshot de referencia:** `screens/admin/admin_paths.png`

### 6.3 Sesiones (`/sessions`)

**Ruta y propósito.** Capacitaciones en vivo (presenciales o virtuales) con fecha, convocados, confirmaciones y asistencia.

**Layout y componentes.**

- Cabecera con "crear sesión".
- Tres tarjetas de resumen:
  - Asistencia: medio donut con %.
  - Tipos de sesión: donut virtual vs. presencial.
  - Estado: lista con puntos de color (borrador, publicadas, finalizadas) y conteo.
- Buscador con "filtrar".
- Tabla:
  - Nombre y tipo de sesión.
  - Fecha y hora (ordenable).
  - Confirmados (x/y, con tooltip).
  - Asistencia (x/y, con tooltip).
  - Estado (*pill* violeta finalizada).
  - Kebab.
- Barra de fin de listado con contador y botón para volver arriba.

**Funcionalidades y acciones visibles.**

- Crear sesiones, convocar a una audiencia, registrar confirmaciones y asistencia, y filtrar.
- Según las novedades, también se pueden duplicar sesiones existentes.

**Estado en Nexo: falta.** Para igualarlo:

- Crear `training_sessions` (tipo, fecha, lugar o enlace, audiencia) y `session_attendees` (confirmado, asistió).
- Agregar la toma de asistencia y las tarjetas de resumen.

**Screenshot de referencia:** `screens/admin/admin_sessions.png`

### 6.4 Ajustes de aprendizaje (`/learning/settings`)

**Ruta y propósito.** Configuración del módulo.

**Layout y componentes.** Hub de dos tarjetas en grilla, con ícono, título y descripción: categorías de cursos y certificados.

**Funcionalidades y acciones visibles.**

- ABM de categorías y subcategorías.
- Diseñar y gestionar los certificados de finalización.

**Estado en Nexo: falta.** Depende de 6.1. Para igualarlo, agregar `course_categories` y plantillas de certificado (PDF generado).

**Screenshot de referencia:** `screens/admin/admin_learning_settings.png`

---

## 7. Gestión de servicios (Service management)

### 7.1 Catálogo de servicios (`/service-management/catalog`)

**Ruta y propósito.** Catálogo de servicios internos que los colaboradores pueden pedir (consultas de IT, documentos y certificados, equipos de trabajo, finanzas, indumentaria, jornada laboral, mantenimiento, marketing…), organizado por categorías y asignado a agentes.

**Layout y componentes.**

- La sidebar global se colapsa a riel de íconos para dar lugar a un layout *master-detail*.
- Cabecera con el título y un botón cuadrado con ícono de engranaje (configuración del módulo) arriba a la derecha.
- **Panel izquierdo de categorías** (~250 px):
  - Encabezado con "+" para crear una categoría y un control de orden alfabético.
  - Lista de categorías con ícono de línea, nombre (truncado) y la cantidad de servicios a la derecha.
  - Primero va "todas" (seleccionada, con fondo) con el total, y al pie queda fijo "sin categoría" con su conteo.
- **Panel derecho**:
  - Breadcrumb chico ("servicios") sobre el título de la categoría elegida, y "crear servicio" a la derecha.
  - Buscador, "filtrar" y "columnas" (selector de columnas visibles).
  - Tabla: servicio (columna fija con separador), categoría, estado (*pill* verde activo), asignado a ("N agentes"), fecha de creación (ordenable), última edición y kebab. Tiene scroll horizontal.

**Funcionalidades y acciones visibles.**

- Crear categorías y servicios, y filtrar el catálogo por categoría desde el panel lateral.
- Asignar cada servicio a agentes o grupos de agentes (ver 7.2).
- Activar o desactivar servicios, elegir qué columnas se ven y filtrar (la estructura extraída incluye selects y un *date picker* en el panel de filtros).
- Configurar el módulo desde el engranaje.

**Estado en Nexo: falta.** Para igualarlo:

- Crear un módulo de tickets: `service_categories` (ícono, orden), `services` (categoría, formulario, mesa o agentes responsables, SLA, estado) y `service_requests` (estado, agente, comentarios).
- Construir el *master-detail* con categorías y conteos, y una tabla con selector de columnas.

**Screenshot de referencia:** `screens/admin/admin_service-management_catalog.png`

### 7.2 Gestión de agentes (`/service-management/agent-management`)

**Ruta y propósito.** Quién atiende las solicitudes.

**Layout y componentes.** Hub de dos tarjetas horizontales con chevron: agentes, y mesas de ayuda con grupos de agentes.

**Funcionalidades y acciones visibles.**

- ABM de agentes.
- ABM de mesas de ayuda y de grupos para asignar servicios.

**Estado en Nexo: falta.** Depende de 7.1: hacen falta `help_desks`, `agent_groups` y `agents`.

**Screenshot de referencia:** `screens/admin/admin_service-management_agent-management.png`

### 7.3 Flujos de trabajo (`/service-management/workflows`)

**Ruta y propósito.** Circuitos de aprobación y tareas asociados a cada servicio (por ejemplo, requisición de personal, pedido de materiales, de equipos o de uniformes).

**Layout y componentes.**

- Cabecera con "nuevo flujo" y buscador por nombre del flujo.
- Tabla:
  - Nombre del flujo y servicio asociado, ambos en negrita (en el tenant cada flujo coincide con un servicio del catálogo; el servicio se trunca si es largo).
  - Estado (*pill* verde activo).
  - Última edición: fecha en negrita y, debajo en gris, quién la hizo.
  - Kebab.
- Sin paginación visible: la lista es corta.

**Funcionalidades y acciones visibles.**

- Crear flujos (pasos, aprobadores, condiciones), asociarlos a un servicio y activarlos o desactivarlos.
- Ver quién editó cada flujo por última vez y cuándo.

**Estado en Nexo: falta.**

- Hay que construir un motor de workflow simple (`workflows`, `workflow_steps` con aprobador por rol, persona o jefe directo).
- Podría unificar los circuitos de aprobación que hoy están dispersos (licencias, canjes).

**Screenshot de referencia:** `screens/admin/admin_service-management_workflows.png`

### 7.4 Métricas de servicios (`/service-management/metrics`)

**Ruta y propósito.** Tablero del módulo de servicios.

**Layout y componentes.**

- Barra de filtros con ícono de embudo, un *chip* aplicado (rango de fecha de creación, removible) y un botón para agregar filtro.
- Secciones en tarjeta:
  - Resumen general: KPI a la izquierda y gráfico de solicitudes por estado.
  - Resultados de la encuesta de satisfacción: KPI y gráfico de respuestas por valoración, más una tabla de valoración y comentario.

**Funcionalidades y acciones visibles.**

- Filtrar por rango de fechas y otros campos.
- Ver la distribución por estado y la satisfacción de las solicitudes.

**Estado en Nexo: falta.** Depende de 7.1. El patrón de *chips* de filtro removibles conviene adoptarlo como componente general.

**Screenshot de referencia:** `screens/admin/admin_service-management_metrics.png`

---

## 8. Onboarding

### 8.1 Librería de tareas de onboarding (`/onboarding`)

**Ruta y propósito.** Catálogo de tareas de inducción agrupadas por etapa (bienvenida, primer día, primera semana, primer mes), que después se componen en procesos.

**Layout y componentes.**

- Cabecera con "nueva tarea" y "nueva categoría" (ambos outline con "+").
- Acordeones por categoría, cada uno con:
  - Imagen circular y título.
  - Controles de agregar y filtrar en un toggle verde, y chevron para colapsar.
  - Lista de tareas dentro de la categoría, separadas por líneas finas. Cada tarea muestra:
    - Un ícono o emoji de color y el título (por ejemplo, cargar documentos, completar el avatar, completar la ficha de ingreso, firmar el contrato, coordinar la movilidad, presentar a la persona de referencia del ingresante).
    - Debajo, links chicos: "ver cuestionario" y "descargar reporte" si la tarea tiene un cuestionario asociado, o "asociar cuestionario" si no lo tiene.
    - A la derecha, un ícono de rayo en ámbar (probablemente marca la tarea como automática o con disparador), kebab y un *handle* de arrastre para reordenar.
  - Botones outline al pie para eliminar categoría, editar categoría y agregar tarea, más flechas para reordenar las categorías.

**Funcionalidades y acciones visibles.**

- ABM de categorías y tareas.
- Asociar un cuestionario a cada tarea, verlo y descargar el reporte de respuestas o cumplimiento.
- Reordenar las tareas arrastrando y las categorías con flechas.
- Las tareas cubren pasos administrativos (documentos, contrato, ficha) y de integración (presentaciones, encuestas de los primeros días).

**Estado en Nexo: falta.** Para igualarlo:

- Crear `onboarding_task_categories` (imagen, orden) y `onboarding_tasks` (ícono, descripción, responsable, plazo relativo al ingreso, automática sí/no, cuestionario opcional, orden).
- Reutilizar el constructor de formularios (4.3) para los cuestionarios, con export de respuestas.

**Screenshot de referencia:** `screens/admin/admin_onboarding.png`

### 8.2 Procesos de onboarding (`/employee-lifecycle`)

**Ruta y propósito.** Procesos de inducción (plantillas de proceso) que se asignan a cada ingresante.

**Layout y componentes.**

- Cabecera con subtítulo y "nuevo proceso".
- Sección "lista de procesos" con buscador y una tabla con scroll horizontal:
  - Nombre (columna fija con separador): nombre con emoji y, debajo en gris, una descripción de una línea truncada.
  - Estado: *pill* gris "borrador" o verde "activo".
  - Asignados, no finalizados y finalizados (conteos).
  - Fecha de creación.
  - Última modificación (cortada por el scroll).
  - Kebab fijo a la derecha.
- Barra de fin de listado con contador y botón para volver arriba.
- Hay procesos por público (por área o tipo de puesto, uno general y uno esencial). Solo uno está activo, con personas asignadas en curso; el resto son borradores.

**Funcionalidades y acciones visibles.**

- Crear procesos con tareas de la librería (8.1), dejarlos en borrador o activarlos, y asignarlos a ingresantes.
- Seguir el avance agregado de cada proceso: cuántas personas lo tienen asignado, cuántas lo terminaron y cuántas no.

**Estado en Nexo: falta.** Para igualarlo:

- Crear `onboarding_processes` (nombre, descripción, estado borrador/activo, audiencia, tareas ordenadas con offset de días) y `onboarding_assignments` (ingresante, fecha de inicio, avance por tarea, finalizado).
- Mostrar conteos de asignados, finalizados y no finalizados por proceso.
- Disparar el proceso al dar de alta un legajo con fecha de ingreso futura.

**Screenshot de referencia:** `screens/admin/admin_employee-lifecycle.png`

---

## 9. Reconocimientos (`/acknowledgements`)

**Ruta y propósito.** Configuración del programa de reconocimientos con puntos: categorías (con puntos y color), períodos de canje, canjes realizados, catálogo de productos, permisos para otorgar o recibir, y saldos por colaborador.

**Layout y componentes.**

- Cabecera con un dropdown de ajustes (outline) y "nueva categoría".
- Seis pestañas: categorías, períodos, canjes, productos, permisos y colaboradores. Detalle de la segunda pasada:
  - **Categorías** (`admin_acknowledgements`): tabla con título, puntos (alineado a la derecha), color y acciones (kebab).
    - El color se ve como una muestra rectangular con borde.
    - Las categorías son valores o motivos (trabajo en equipo, compromiso, innovación, integridad, excelencia…) con puntajes distintos.
    - También hay una categoría de cumpleaños con 0 puntos: el saludo de cumpleaños es un reconocimiento sin puntos.
  - **Períodos** (`deep_ack_tab_Perodos`):
    - *Chips* para alternar entre períodos de canje vigentes (con tooltip) y expirados; CTA "nuevo período de canje".
    - Tabla: nombre del período, fecha de inicio (ordenable), fecha de fin, estado (*pill* activo) y kebab.
    - Paginador numérico.
  - **Canjes** (`deep_ack_tab_Canjes_v2`, cargada): CTA "descargar excel" arriba a la derecha y, como el tenant todavía no tiene canjes, un empty state en tarjeta con un ícono de regalo en un círculo y un título corto, sin CTA.
    - Las columnas del listado no se pueden ver sin datos. Mientras cargaba, el skeleton mostraba seis columnas.
    - Por qué se canjea, quién y cuántos puntos sigue sin verificar.
  - **Productos** (`deep_ack_tab_Productos`): CTA "agregar productos" y una tabla con producto, puntos y kebab. El catálogo mezcla objetos físicos, cupones y días libres.
  - **Permisos** (`deep_ack_tab_Permisos`):
    - Buscador, "filtrar por", link para seleccionar todos, botón de acción masiva para cambiar los permisos de N usuarios (deshabilitado sin selección) y "descargar excel".
    - Tabla con checkbox, nombre, usuario, "puede recibir" (checkbox) y cantidad de puntos para otorgar (un cupo numérico por persona).
  - **Colaboradores** (`deep_ack_tab_Colaboradores`):
    - *Chips* para alternar entre colaboradores y reportes; dropdown de más acciones y "filtrar por".
    - Buscador y tabla con checkbox, colaborador, email, puntos recibidos, canjeados, expirados, saldo y kebab.
- **Alta de categoría** (`deep_ack_new_category`), vista *full-screen* con *stepper* de tres pasos: información básica → segmentación → revisión.
  - Paso 1, tarjeta de información básica: nombre (obligatorio), descripción (opcional, marcada así en el label), puntos (numérico, empieza en 0) y color (select con muestra de color y nombre).
  - Paso 1, tarjeta de imagen de portada: toggle de efecto confeti (activado por defecto), toggle para mostrar el puntaje a quien reconoce y una previsualización en vivo de la portada con el color elegido.
  - Pie fijo con cancelar y "continuar", deshabilitado hasta completar los obligatorios.
  - Paso 2: elegir a qué segmentos aplica la categoría. Paso 3: resumen antes de guardar.

**Funcionalidades y acciones visibles.**

- Categorías con puntaje propio, color y portada, segmentadas por audiencia.
- Ventanas de canje con vigencia y canjes exportables a Excel.
- Catálogo de premios con costo en puntos.
- Cupos de puntos por persona y habilitación para recibir, con edición masiva.
- Libro de saldos por colaborador (recibidos, canjeados, expirados, saldo) con reportes.

**Estado en Nexo: parcial.** `src/culture.rs` tiene:

- Valores sembrados, sin ABM (equivalen a categorías sin color ni puntos propios).
- Reconocimientos con puntos elegidos de un set fijo (10/25/50).
- Saldo de puntos por persona.
- Canjes con descripción libre que aprueba o rechaza el admin.
- Celebraciones.

Faltan:

- El ABM de categorías (puntos fijos por categoría, color, portada, confeti, segmentación) con *stepper*.
- Los períodos de canje y el vencimiento de puntos ("expirados").
- El catálogo de productos con costo (hoy el canje es texto libre).
- Los permisos y cupos por persona para otorgar, y el flag de "puede recibir".
- La tabla de saldos por colaborador con export y la acción masiva.

Para igualarlo:

- Crear `recognition_categories` (reemplaza a `company_values` o lo extiende), `redemption_periods`, `reward_products`, `recognition_quotas` y la expiración en el ledger.
- Construir `/admin/reconocimientos` con las seis pestañas.

**Screenshot de referencia:** `screens/admin/admin_acknowledgements.png` (categorías), `screens/admin/deep_ack_tab_Perodos.png`, `screens/admin/deep_ack_tab_Canjes.png` (skeleton), `screens/admin/deep_ack_tab_Canjes_v2.png` (empty state), `screens/admin/deep_ack_tab_Productos.png`, `screens/admin/deep_ack_tab_Permisos.png`, `screens/admin/deep_ack_tab_Colaboradores.png`, `screens/admin/deep_ack_new_category.png`

---

## 10. Sammy AI (asistente de IA)

### 10.1 Base de conocimiento (`/agents/knowledge-base`)

**Ruta y propósito.** Define qué información puede consultar el asistente de IA para responder a los colaboradores.

**Layout y componentes.**

- Contenedor centrado con título, subtítulo y CTA "administrar apps".
- Una tarjeta-fila de archivos internos (PDF, Word, planillas subidos a mano) con chevron.
- Una sección de apps conectadas con tarjetas-fila por fuente (librerías de conocimiento; según la estructura, también vacaciones y permisos).

**Funcionalidades y acciones visibles.**

- Subir documentos y conectar o desconectar módulos como fuente.
- Las novedades mencionan integración con documentos, desempeño y la creación de solicitudes de servicio desde el chat.

**Estado en Nexo: falta.**

- Requiere un pipeline de embeddings o búsqueda sobre el contenido (librerías, políticas de licencia), un proveedor LLM y una UI de chat.
- Se recomienda postergarlo hasta que existan librerías (4.2) y documentos (11.x).

**Screenshot de referencia:** `screens/admin/admin_agents_knowledge-base.png`

### 10.2 Configuración del asistente (`/agents/settings`)

**Ruta y propósito.** Personalidad y mensajes del asistente.

**Layout y componentes.**

- Contenedor centrado con el título de configuración y secciones, cada una con título grande, subtítulo gris y los campos dentro de una tarjeta blanca:
  - **Apariencia**:
    - A la izquierda, un avatar circular grande con la inicial y un ícono de cámara superpuesto para subir o cambiar la foto.
    - A la derecha, el nombre del agente con un texto de ayuda: se muestra junto a la foto en el chat y tiene un máximo de 40 caracteres.
  - **Comportamiento**:
    - Identidad (input de una línea).
    - Objetivo (textarea con contador de caracteres sobre un tope de 200).
    - Instrucciones (textarea más alto, multilínea).
    - Vienen precargados con un *prompt* por defecto en inglés.
- Debajo del corte de la captura siguen los mensajes configurables (inicial, de búsqueda, de lectura, de razonamiento, de cierre y de acceso denegado). Esto sale de la estructura extraída y no está verificado visualmente.

**Funcionalidades y acciones visibles.**

- Personalizar la foto y el nombre del asistente.
- Definir su identidad, objetivo e instrucciones: el *prompt* del sistema en tres partes, con límites de largo y contador.
- Editar los mensajes de estado que ve el usuario mientras el agente trabaja.

**Estado en Nexo: falta.** Depende de 10.1. Si se hace, conviene guardar el *prompt* en tres campos por tenant (identidad, objetivo, instrucciones) con límites de largo, como Humand, en lugar de un texto libre.

**Screenshot de referencia:** `screens/admin/admin_agents_settings.png` (apariencia y comportamiento; los mensajes quedan bajo el corte)

---

## 11. Archivos y documentos

### 11.1 Archivos (`/files`)

**Ruta y propósito.** Repositorio de archivos compartidos de la comunidad (carpetas institucionales: eventos, modelos de descarga, seguridad e higiene…).

**Layout y componentes.**

- Cabecera con "subir archivos" (primario) y "nueva carpeta" (outline).
- Buscador.
- Tabla con checkbox de selección múltiple y columnas: título (ícono de carpeta o archivo), creador, última modificación (ordenable), tamaño y acciones.
- Barra de fin de listado con contador.

**Funcionalidades y acciones visibles.**

- Subir archivos y crear carpetas anidadas.
- Seleccionar varios elementos para acciones masivas (mover, eliminar).
- Ordenar por fecha.

**Estado en Nexo: falta.** Para igualarlo:

- Agregar almacenamiento de objetos (S3 compatible) y las tablas `folders` y `files` (audiencia, creador, tamaño).
- Construir el explorador con selección múltiple.

**Screenshot de referencia:** `screens/admin/admin_files.png`

### 11.2 Documentos personales (`/documents`)

**Ruta y propósito.** Documentos individuales por colaborador (recibos de sueldo, constancias, documentación de onboarding, certificados de licencias), con envío masivo y firma.

**Layout y componentes.**

- Dos tarjetas de acción arriba:
  - Envío de múltiples documentos: carga en lote donde cada persona recibe el suyo.
  - Envío de un único documento compartido con varias personas.
- Pestañas: carpetas, todos los documentos e historial.
- Buscador, "nueva carpeta" y un *toggle* de vista grilla o lista.
- Grilla de carpetas con ícono, nombre, cantidad de archivos y kebab.
- La captura tiene encima un *coachmark* que avisa que los ajustes se movieron a configuración.
- En la sidebar es un grupo colapsable (documentos / configuración).

**Funcionalidades y acciones visibles.**

- Envío masivo con asignación automática por persona (por nombre de archivo o identificador) y envío individual.
- Carpetas por tipo de documento e historial de envíos.
- Alternar la vista entre grilla y lista.

**Estado en Nexo: falta.**

- El legajo de Nexo no tiene adjuntos.
- Para igualarlo:
  - Crear `employee_documents` (tipo, carpeta, archivo, estado de lectura o firma) y un envío masivo que mapee los archivos a legajos.
  - Agregar el historial y la vista "mis documentos" en el panel del colaborador.

**Screenshot de referencia:** `screens/admin/admin_documents.png` (con coachmark encima)

### 11.3 Configuración de documentos (`/documents/configuration`)

**Ruta y propósito.** Ajustes del módulo de documentos personales.

**Layout y componentes.** Hub de tres tarjetas con chevron: tipos de documento (qué tipos existen y a quién se asignan), recordatorios (frecuencia con que se recuerda la tarea pendiente) y firma del colaborador (cómo firma: método y validación). Tiene el mismo *coachmark* encima.

**Funcionalidades y acciones visibles.**

- ABM de tipos de documento.
- Recurrencia de recordatorios.
- Configuración de la firma.

**Estado en Nexo: falta.** Depende de 11.2: hacen falta `document_types`, `document_reminder_settings` y una firma simple (aceptación con registro de IP y fecha) como primera versión.

**Screenshot de referencia:** `screens/admin/admin_documents_configuration.png` (parcialmente tapada por el coachmark)

---

## 12. Accesos rápidos (`/widgets`)

**Ruta y propósito.** Atajos (links externos o internos) que aparecen destacados en la app del colaborador: sitio institucional, canal de video, teléfono de emergencia, descripción de módulos, etc.

**Layout y componentes.**

- Cabecera con "crear acceso rápido" y buscador dentro de una tarjeta.
- Tabla:
  - Título (con ícono o logo).
  - Creador.
  - Estado como toggle inline.
  - Posición: flechas y número, con tooltip; es la columna de orden.
  - Kebab.
- Paginación clásica.

**Funcionalidades y acciones visibles.**

- Crear atajos con ícono, título y URL.
- Activarlos o desactivarlos en línea, reordenarlos, editarlos y eliminarlos.

**Estado en Nexo: falta.** Es simple:

- Tabla `quick_links` (ícono, título, URL, activo, posición, audiencia) con un ABM.
- Bloque de atajos en el escritorio (`/panel`) del colaborador.

**Screenshot de referencia:** `screens/admin/admin_widgets.png`

---

## 13. Vacaciones y permisos (`/vacations`)

**Ruta y propósito.** Configura los tipos de licencia, las políticas (reglas de devengamiento y saldo por población), los aprobadores y los ajustes masivos de saldos.

**Layout y componentes.**

- Sin cabecera global: las pestañas están arriba de todo (tipos de políticas, políticas, aprobadores y ajustes masivos) y cada pestaña tiene su título, subtítulo y CTA.
- **Tipos de políticas** (`deep_vac_tab_Polticas`; a pesar del nombre, esa captura muestra esta pestaña):
  - Grilla de tarjetas, cuatro por fila. Cada tarjeta tiene ícono de línea, nombre del tipo (vacaciones, día de cumpleaños, días de estudio, bolsa de horas, enfermedad, maternidad, paternidad, excedencia), cuántas políticas usa, a cuántas personas alcanza y kebab.
  - *Split button* "nuevo tipo de política" (`deep_vac_new_policy_type`) con tres opciones con ícono y descripción: crear desde cero (paso a paso), usar una plantilla y ajustarla, o crear varios tipos a la vez a partir de varias plantillas.
- **Aprobadores** (`deep_vac_tab_Aprobadores`):
  - Sección de flujo de aprobadores por defecto (tarjeta con un ítem y kebab) y una segunda sección con un selector (parcialmente tapada).
  - Al entrar aparece un modal de novedad: al crear una política se puede partir de campos predefinidos por país, alineados a la legislación local.
- **Políticas** (`deep_vac_tab_Polticas_v2`):
  - Título y subtítulo: cada política fija las reglas de un tipo (días, acreditación, restricciones) para un grupo de colaboradores.
  - A la derecha, "filtrar por" (outline) y un *split button* "nueva política" (el dropdown probablemente repite desde cero / desde plantilla).
  - Tabla: nombre de la política, tipo al que pertenece, colaboradores alcanzados ("N empleados") y kebab.
  - Puede haber varias políticas por tipo; el nombre puede indicar la variante (por ejemplo, vacaciones de un país).
  - Paginador numérico con selector de filas por página.
- **Ajustes masivos** (`deep_vac_tab_Ajustesmasivos_v2`):
  - Título y subtítulo: los cambios masivos se hacen a partir de un archivo Excel.
  - Hub de dos tarjetas con ícono en círculo:
    - Ajuste masivo de saldo: cambia el saldo de muchas personas a la vez; cada una recibe el valor que se le asigna en el archivo.
    - Ajuste masivo de solicitudes: crea solicitudes en bloque para las personas elegidas, que quedan aprobadas automáticamente (sirve, por ejemplo, para cargar vacaciones colectivas o históricas).
  - Los pasos del asistente de importación no se capturaron.

**Funcionalidades y acciones visibles.**

- ABM de tipos con ícono y nombre visible para el colaborador.
- Creación guiada, desde plantilla por país o en lote.
- Políticas por tipo y por grupo de colaboradores, con reglas de días, acreditación y restricciones; filtrables.
- Circuito de aprobadores por defecto y por excepción.
- Ajustes masivos por Excel: saldos individuales y solicitudes preaprobadas en bloque.

**Estado en Nexo: parcial.** `src/leaves.rs` y `migrations/0003`/`0005` tienen:

- Tres tipos sembrados (vacaciones, permiso y enfermedad, con el flag `deducts_balance`), sin ABM.
- Asignación anual de días por persona (`leave_entitlements`, 15 por defecto).
- Solicitud del colaborador con resumen de saldo (disponibles, usados, pendientes).
- Aprobación por líder o admin en `/panel/aprobaciones` y ausencias del equipo.

Faltan:

- El ABM de tipos con ícono, en tarjetas, y los tipos especiales (cumpleaños, estudio, bolsa de horas, maternidad, paternidad).
- Las políticas por segmento (devengamiento mensual o anual, tope, arrastre, antigüedad) y las plantillas por país.
- El circuito de aprobadores configurable (hoy es fijo: jefe directo o admin).
- Los ajustes masivos por planilla: saldo por persona (hoy `leave_entitlements` solo se escribe por seed) y solicitudes preaprobadas en bloque.

Para igualarlo:

- Crear `leave_policies` (tipo, nombre, segmento, reglas de días, acreditación y restricciones; varias por tipo) y `leave_approval_flows`.
- Agregar una importación CSV/XLSX con dos modos: ajuste de saldo y solicitudes aprobadas, con vista previa y reporte de errores por fila.
- Construir `/admin/vacaciones` con las cuatro pestañas y el *split button* de creación.

**Screenshot de referencia:** `screens/admin/admin_vacations.png` (pestaña sin cargar), `screens/admin/deep_vac_tab_Polticas.png` (tipos), `screens/admin/deep_vac_tab_Polticas_v2.png` (políticas), `screens/admin/deep_vac_new_policy_type.png`, `screens/admin/deep_vac_tab_Aprobadores.png`, `screens/admin/deep_vac_tab_Ajustesmasivos_v2.png`

---

## 14. Desempeño, competencias y objetivos

### 14.1 Competencias (`/competencies`)

**Ruta y propósito.** Diccionario de competencias (con descripción y categoría) y perfiles de competencias por puesto, que se usan en las evaluaciones.

**Layout y componentes.**

- Cabecera con "crear perfil" (outline) y "crear competencia" (primario).
- Pestañas: competencias, perfiles de competencias y categorías. Buscador.
- Tabla con nombre, descripción (truncada en una línea), categoría (*pill* con borde de color, por ejemplo liderazgo, conocimiento técnico, adaptabilidad) y kebab.
- Paginación con "cargar más".

**Funcionalidades y acciones visibles.**

- ABM de competencias, categorías y perfiles (conjunto de competencias con nivel esperado por puesto).

**Estado en Nexo: falta.** Para igualarlo, crear `competencies`, `competency_categories`, `competency_profiles` y `competency_profile_items`. El puesto hoy es texto libre en el legajo, así que conviene normalizarlo (ver 15.1).

**Screenshot de referencia:** `screens/admin/admin_competencies.png`

### 14.2 Ciclos de evaluación (`/performance/cycles`)

**Ruta y propósito.** Ciclos de evaluación de desempeño (anual, 360°, autoevaluación) con los tipos de evaluación que incluye cada uno.

**Layout y componentes.**

- Cabecera con "nuevo ciclo de evaluación" y buscador de ancho completo.
- Tabla de dos columnas más kebab:
  - Ciclo: nombre y, debajo en gris, los tipos de evaluación incluidos (autoevaluación; evaluación de los reportes directos; evaluación del líder).
  - Estado: *pill* verde "realizado" o azulada "en progreso".
- Barra de fin de listado con contador y botón para volver arriba.

**Funcionalidades y acciones visibles.**

- Crear ciclos eligiendo los tipos de evaluación (auto, descendente, ascendente o 360°), la población, las fechas y las plantillas.
- Seguir el estado de cada ciclo y abrir sus resultados o acciones desde el kebab.

**Estado en Nexo: falta.** Para igualarlo:

- Crear `review_cycles` (fechas, población por segmento, tipos), `reviews` (evaluador, evaluado, tipo, estado) y las respuestas.
- Reutilizar `manager_id` para armar automáticamente los pares líder–colaborador.

**Screenshot de referencia:** `screens/admin/admin_performance_cycles.png`

### 14.3 Plantillas de evaluación (`/performance/templates`)

**Ruta y propósito.** Formularios de evaluación reutilizables.

**Layout y componentes.**

- Cabecera con "nueva plantilla" y buscador por nombre.
- Tabla:
  - Nombre, con subtítulo de cantidad de preguntas y creador.
  - Estado: *pill* gris borrador o verde en uso.
  - Última actualización.
  - Kebab.
- Paginación con "cargar más".

**Funcionalidades y acciones visibles.**

- Crear, editar y duplicar plantillas.
- Una plantilla en uso no se edita (inferido del estado).

**Estado en Nexo: falta.** Depende de 14.2: hacen falta `review_templates` y `review_template_questions`.

**Screenshot de referencia:** `screens/admin/admin_performance_templates.png`

### 14.4 Preguntas de evaluación (`/performance/questions`)

**Ruta y propósito.** Banco de preguntas de desempeño (abiertas, de opción múltiple y de puntaje con o sin comentario).

**Layout y componentes.**

- Cabecera con "crear pregunta" y buscador.
- Tabla:
  - Pregunta: el enunciado y, debajo en gris, el tipo de respuesta (respuesta múltiple, respuesta única, puntaje o puntaje con comentarios).
  - Estado: *pill* gris "borrador" (las preguntas en uso tienen otro estado).
  - Última actualización.
  - Kebab.
- Las preguntas pueden estar redactadas en segunda persona (para autoevaluación) o sobre el líder (para evaluación ascendente).

**Funcionalidades y acciones visibles.**

- ABM de preguntas con tipo de respuesta y estado.
- Reutilizarlas en las plantillas de evaluación (14.3).

**Estado en Nexo: falta.** Depende de 14.2. Se puede compartir el motor de preguntas con People Experience (5.2), con los tipos única, múltiple, puntaje y puntaje con comentario.

**Screenshot de referencia:** `screens/admin/admin_performance_questions.png`

### 14.5 Objetivos (`/goals/cycles`)

**Ruta y propósito.** Ciclos de objetivos (OKR o metas con resultados medibles) y su configuración.

**Layout y componentes.**

- Cabecera con "nuevo ciclo".
- Pestañas: ciclos y configuración. Buscador por nombre.
- Tabla: ciclo (nombre), fecha de inicio, fecha de fin, cantidad de objetivos cargados y kebab.
- Barra de fin de listado con contador y botón para volver arriba.
- Los ciclos conviven con distintas duraciones (mensual, semestral, anual) y pueden superponerse en el tiempo.

**Funcionalidades y acciones visibles.**

- Crear ciclos con fechas de inicio y fin, con distintas cadencias en paralelo.
- Ver cuántos objetivos tiene cada ciclo.
- Configurar reglas (pestaña de configuración: pesos, tipos, quién crea).
- Las novedades mencionan resultados clave medibles.

**Estado en Nexo: falta.** Para igualarlo, crear `goal_cycles`, `goals` (dueño, peso, progreso) y `key_results`.

**Screenshot de referencia:** `screens/admin/admin_goals_cycles.png`

---

## 15. Ajustes

### 15.1 Ajustes generales (`/settings/general`)

**Ruta y propósito.** Configuración de la comunidad (tenant): identidad, idioma, zona horaria, dominios, personalización visual, términos, permisos, perfiles, departamentos y puestos.

**Layout y componentes.**

- Pestañas: general, términos y condiciones, permisos, perfiles, departamentos y puestos.
- **General**: la recaptura muestra la parte de arriba del formulario cargada. Está en secciones, cada una con un título de sección por fuera y los campos dentro de una tarjeta blanca:
  - **Información general**: nombre de la comunidad y email de soporte para los usuarios, ambos obligatorios (asterisco en el label) y en inputs de ancho completo.
  - **Configuración predeterminada**, con un subtítulo que aclara que es lo que heredan los usuarios por defecto: idioma de la comunidad y zona horaria (obligatorios, selects en dos columnas) y moneda (opcional, select).
  - **Apariencia**: empieza al pie de la captura y no se ve su contenido. Según la estructura extraída (no verificado visualmente): modo claro y modo oscuro (opcional), imagen o logo con cambiar y eliminar, colores (paleta recomendada o personalizada) y una vista previa con carrusel que simula la app, incluida una bandeja de notificaciones.
  - Según la estructura también hay dominios aceptados: un input para escribir el dominio sin "@".
  - Barra inferior fija con "guardar", deshabilitado mientras no haya cambios.

**Funcionalidades y acciones visibles.**

- Editar la identidad del tenant y los dominios de email permitidos para el alta.
- Configurar idioma y zona horaria, y personalizar la marca del tenant en modo claro y oscuro.
- Editar los términos que acepta el usuario.
- ABM de departamentos y puestos, y configuración de perfiles (campos del perfil) y permisos generales.

**Estado en Nexo: parcial.**

- Existe el multi-tenant (`organizations` con nombre e id fijo de demo; `tenant_id` en cada tabla).
- La configuración del servidor va por variables de entorno (`src/config.rs`).
- Las áreas existen como dato, sin ABM; el puesto es texto libre.
- No hay UI de ajustes del tenant (nombre, idioma, zona horaria, dominios, logo, colores), ni términos, ni campos de perfil configurables.

Para igualarlo:

- Agregar a `organizations` la zona horaria, el idioma, el email de soporte, los dominios permitidos, el logo y los colores (theming con CSS variables).
- Construir `/admin/ajustes` con pestañas, el ABM de áreas y puestos (normalizar `position` en una tabla `positions`) y la aceptación de términos versionados.

**Screenshot de referencia:** `screens/admin/admin_settings_general.png` (pestaña general: información general y configuración predeterminada visibles; apariencia fuera de cuadro; contiene datos del tenant: solo local)

### 15.2 Roles y permisos (`/settings/roles`)

**Ruta y propósito.** Roles personalizados con permisos granulares por módulo y la asignación de administradores.

**Layout y componentes.**

- Contenedor centrado con título y subtítulo, "ver tutorial" (outline, con ícono de libro) y "crear rol personalizado" (primario).
- Fila de filtros con labels arriba: búsqueda por nombre de rol y un select de estado del rol (todos por defecto).
- Tabla con scroll propio:
  - Nombre del rol (columna ancha con separador): nombre, un badge gris "predefinido" en los roles de sistema y, debajo, una descripción de una línea truncada.
  - Miembros (cantidad).
  - Estado (*pill* verde activo).
  - Fecha de modificación.
  - Kebab.
- Hay tres roles predefinidos:
  - Un administrador con todos los permisos.
  - Un rol que abarca a todos los usuarios y define los permisos base de la comunidad.
  - Un rol de jefes con alcance sobre sus reportes.
- Debajo aparecen los roles personalizados por equipo o función (comercial, onboarding, operaciones, formación, comunicación interna), con su descripción y una cantidad de miembros chica.

**Funcionalidades y acciones visibles.**

- Crear roles personalizados (permisos por módulo y por acción, alcance por segmento) y asignarles miembros.
- Editar los permisos de los roles predefinidos; por la descripción, el rol de todos los usuarios agrega permisos a toda la comunidad.
- Activar o desactivar roles y filtrar por estado.

**Estado en Nexo: parcial.**

- Hay tres roles fijos en `users.role` (admin, leader, employee) con chequeos en el código (`require_any_role`); no hay roles personalizados ni permisos por módulo.
- Para igualarlo:
  - Crear `roles` y `role_permissions` (módulo × acción × alcance) y la asignación `user_roles`.
  - Migrar los tres roles actuales como roles de sistema. Se corresponden casi uno a uno con los predefinidos de Humand: admin con el administrador, employee con todos los usuarios y leader con jefes (alcance sobre los reportes vía `manager_id`).
  - Reemplazar los chequeos fijos por chequeos de permiso.
  - Construir `/admin/roles` con su editor de permisos.

**Screenshot de referencia:** `screens/admin/admin_settings_roles.png`

### 15.3 Seguridad (`/settings/security`)

**Ruta y propósito.** Auditoría de accesos: registro de inicios y cierres de sesión y de cambios de contraseña.

**Layout y componentes.**

- Contenedor centrado con título y subtítulo.
- Una única pestaña: registro de actividad.
- Tarjeta con título, una descripción de qué datos incluye cada evento, "filtrar" y un botón de descarga.
- Tabla: nombre (avatar, nombre y email), fecha de creación (fecha y hora), evento (inicio de sesión, etc.) y tipo de plataforma (admin, web, app). Paginación con "cargar más".

**Funcionalidades y acciones visibles.**

- Ver y filtrar eventos de autenticación por usuario, tipo, plataforma y fecha, y exportarlos.
- La descripción indica que también se registran el dispositivo y el navegador.

**Estado en Nexo: falta.**

- Nexo guarda sesiones (con token hasheado) y aplica rate-limit de login, pero no tiene un log de eventos consultable.
- Para igualarlo:
  - Crear `auth_events` (usuario, evento login/logout/cambio de contraseña/login fallido, plataforma, user-agent, IP de confianza según `NEXO_TRUSTED_PROXIES`, fecha) escrito desde `src/auth.rs`.
  - Agregar `/admin/seguridad` con filtros y export CSV.

**Screenshot de referencia:** `screens/admin/admin_settings_security.png` (contiene datos personales: solo local)

---

## 16. Apps (`/apps`)

**Ruta y propósito.** Habilitar o deshabilitar los módulos (apps) disponibles para la comunidad.

**Layout y componentes.**

- Contenedor centrado con título y subtítulo.
- Grilla de tarjetas, dos por fila y ordenadas alfabéticamente, una por módulo. Cada tarjeta tiene:
  - Ícono de línea en un círculo gris.
  - Nombre del módulo en negrita y una descripción de dos o tres líneas.
  - A la derecha, un toggle de encendido. Algunos módulos suman un engranaje para abrir su configuración, y los recientes un badge verde "nuevo".
- Módulos visibles en la captura: accesos rápidos, aprendizaje, archivos, celebraciones, chats (apagado), control de asistencia, desempeño, documentos personales, empleos (búsquedas internas) y encuestas; la lista sigue con scroll.
- Barra inferior fija con "guardar", deshabilitado sin cambios.

**Funcionalidades y acciones visibles.**

- Encender o apagar módulos por tenant y guardar los cambios en bloque.
- Acceder a la configuración propia de cada módulo desde su engranaje.
- Aparecen módulos que no tienen ítem propio en la sidebar admin capturada, como chats, celebraciones y empleos.

**Estado en Nexo: falta.** Todos los módulos de Nexo están siempre activos (celebraciones, muro, reconocimientos, etc.). Para igualarlo:

- Agregar `organization_modules` (módulo, habilitado, ajustes) y filtrar con eso la sidebar y las rutas, también en el servidor.
- Construir la grilla de tarjetas con toggle, engranaje y guardado en bloque.
- Es útil para el SaaS multi-tenant (planes y add-ons).

**Screenshot de referencia:** `screens/admin/admin_apps.png`

---

## 17. Prode (`/prode`)

**Ruta y propósito.** Juego de pronósticos deportivos interno (competencias con partidos y ranking) para engagement.

**Layout y componentes.**

- Cabecera con "crear competencia".
- El tenant no tiene competencias, así que se ve el empty state: una tarjeta de ancho completo con ícono de info en un círculo, un título corto que dice que no hay competencias y una línea gris que remite al botón de arriba (en este caso no hay CTA dentro del empty state).

**Funcionalidades y acciones visibles.** Crear competencias de pronósticos. El listado y el detalle de una competencia no se pudieron ver porque no hay datos.

**Estado en Nexo: falta.** Es marginal. Si se quisiera, hacen falta `prediction_contests`, partidos, pronósticos y un ranking. Este empty state es una segunda variante del patrón de vacíos: sin CTA propio, remite al de la cabecera.

**Screenshot de referencia:** `screens/admin/admin_prode.png` (empty state)

---

## 18. Gana HuCoins (`/referral`)

**Ruta y propósito.** Programa de referidos del proveedor: el tenant gana créditos por recomendar la plataforma a otras empresas y los canjea por módulos o servicios.

**Layout y componentes.**

- Contenedor centrado con título y emoji.
- Banner ilustrado, tarjeta de saldo con botón "canjear", texto explicativo de cómo funciona y un link a condiciones.
- Sección de estado de los referidos (con tooltip) y "agregar referido".

**Funcionalidades y acciones visibles.**

- Ver el saldo de créditos y canjearlos.
- Cargar un referido y seguir su estado.

**Estado en Nexo: falta.** No aplica: es marketing del proveedor hacia el cliente. Solo tendría sentido como programa de referidos del SaaS Nexo, fuera del producto HR.

**Screenshot de referencia:** `screens/admin/admin_referral.png`

---

## Resumen de brechas

| Módulo | Estado en Nexo | Prioridad sugerida |
| --- | --- | --- |
| Shell del panel admin (consola separada, sidebar agrupada y colapsable, componentes de listado) | parcial | alta |
| Usuarios (invitación, estados, filtros, export) | parcial | alta |
| Segmentación (ejes y valores reutilizables) | parcial | alta |
| Horarios y turnos (horario semanal, calendario) | parcial | alta |
| Políticas de marcaje y aprobadores de fichaje | falta | alta |
| Noticias (listado admin, tópicos, edición, estados) | parcial | alta |
| Reconocimientos (categorías, períodos, productos, cupos, saldos) | parcial | alta |
| Vacaciones y permisos (tipos, políticas por grupo, aprobadores, ajustes masivos por Excel) | parcial | alta |
| Ajustes generales del tenant (identidad, idioma, zona horaria, marca, áreas y puestos) | parcial | alta |
| Roles y permisos personalizados | parcial | alta |
| Seguridad (registro de actividad) | falta | alta |
| Estadísticas de adopción | falta | media |
| Grupos | falta | media |
| Regiones y sedes | falta | media |
| Terminales kiosk | falta | media |
| Configuración de asistencia (horas categorizadas, bolsa de horas, nocturnas) | falta | media |
| Librerías de conocimiento | falta | media |
| Formularios y trámites | falta | media |
| Encuestas simples | falta | media |
| Borradores para revisar (redacción delegada) | falta | media |
| People Experience (encuestas, banco, plantillas) | falta | media |
| Aprendizaje (cursos, rutas, sesiones, ajustes) | falta | media |
| Gestión de servicios (catálogo, agentes, flujos, métricas) | falta | media |
| Onboarding (librería de tareas, procesos) | falta | media |
| Archivos | falta | media |
| Documentos personales y su configuración | falta | media |
| Competencias, desempeño y objetivos | falta | media |
| Apps (módulos por tenant) | falta | media |
| Asistente de IA (base de conocimiento y configuración) | falta | baja |
| Accesos rápidos | falta | baja |
| Descubre (novedades del producto) | falta | baja |
| Prode | falta | baja |
| Gana HuCoins (referidos del proveedor) | falta (no aplica) | baja |

Conteo por ruta (47 rutas): **ya existe 0 · parcial 8 · falta 39**.

- Parciales: `/users`, `/segmentation`, `/work-schedules`, `/news`, `/acknowledgements`, `/vacations`, `/settings/general` y `/settings/roles`.
- El shell del panel admin también está parcial, pero no es una ruta y no entra en el conteo.
- Ninguna ruta llega a "ya existe": aun donde Nexo tiene el dato y el flujo del colaborador, le falta la pantalla de administración equivalente.
- La recaptura de las 13 pantallas que estaban sin cargar y las capturas `_v2` agregaron detalle, pero no cambiaron ningún estado ni ninguna prioridad.
- La cuarta pasada cargó el listado de usuarios, horarios, cursos, flujos de trabajo, procesos de onboarding, categorías de reconocimientos, la configuración del asistente y la pestaña de canjes. Tampoco cambió ningún estado ni ninguna prioridad.
- Sigue sin verse:
  - La página de detalle o edición de usuario (no se pudo capturar) y el formulario de alta.
  - Las columnas del listado de canjes (el tenant no tiene canjes; se ve el empty state).
  - La sección de apariencia de ajustes generales y los mensajes de la configuración del asistente, porque quedan bajo el corte de la captura.
  - El centro de la tabla de cursos, tapado por el modal de *upsell*.

# Benchmark de Humand: índice, sistema de UI y roadmap para Nexo

Documento de la tarea T4 de [`odd/tasks/humand-benchmark.md`](../../odd/tasks/humand-benchmark.md) (S1–S4). Junta los dos relevamientos pantalla por pantalla, describe el sistema de UI que se repite en Humand, propone el sistema de UI propio de Nexo y consolida las brechas en un roadmap con issues candidatos para la tarea T5.

## 1. Índice

| Documento | Qué cubre | Secciones |
| --- | --- | --- |
| [`colaborador.md`](colaborador.md) | App del colaborador (`app.humand.co`), incluidas las vistas de líder que viven en la misma app | §0 shell + §1–§30 (una por ruta) + resumen de brechas |
| [`admin.md`](admin.md) | Consola de administración (`admin.humand.co`) | §Shell + §1–§18 (47 rutas agrupadas por dominio) + resumen de brechas |
| Este README | Sistema de UI observado, propuesta para Nexo, brechas consolidadas y roadmap | §1–§4 |

En este README las referencias van como `colaborador.md §11` o `admin.md §13`: el número es el de la sección del documento correspondiente.

**Cómo se capturó.**

- Navegación de **solo lectura** con un navegador automatizado sobre la sesión real del usuario, el 2026-12-04. No se creó, editó ni envió nada en Humand.
- La sesión es de un colaborador que además es líder y tiene acceso al panel admin, por eso aparecen vistas de manager del lado colaborador.
- Colaborador: 30 rutas documentadas, 39 capturas (listados + `deep_*` con pestañas, drawers y modales).
- Admin: 47 rutas, 63 capturas, en cuatro pasadas (las últimas recapturaron pantallas que habían quedado en skeleton).
- Viewport de escritorio de 1510 × 855 px. Todas las medidas en px de este README son estimaciones sobre ese viewport.
- Además de la imagen, de cada ruta se extrajo la estructura (títulos, botones, pestañas, columnas, labels y placeholders).

**Qué no se capturó.**

- Admin: detalle y alta de usuario, columnas del listado de canjes (el tenant no tiene datos), sección de apariencia de ajustes generales, mensajes configurables del asistente de IA, centro de la tabla de cursos (tapado por un modal), pasos del asistente de importación de vacaciones, parte baja de algunos formularios (por ejemplo la privacidad del alta de grupo) y el contenido de políticas de marcaje (quedó vacío).
- Colaborador: formulario de envío de un reconocimiento, pestaña de aprobaciones de control horario, detalle de publicación, noticia, curso, evento y solicitud del portal de servicios.
- Transversal: contenido de los menús de avatar, ayuda, notificaciones y resultados de la búsqueda global; estados de hover, foco y error inline (solo se vio un foco en un buscador); comportamiento responsive y app móvil; modo oscuro; animaciones.

**Reglas (S3).**

- Los screenshots viven en `research/humand/screens/{collab,admin}/`, carpeta **local e ignorada por git** (`.gitignore`): contienen datos personales de un tenant real y el repo es público. Por eso este README los nombra como ruta de texto y no los enlaza.
- En los documentos no van nombres de personas ni el nombre de la empresa del tenant ("colaborador", "líder", "empresa demo").
- Se reproduce arquitectura de información, layout, densidad, componentes y funcionalidades. No se copian logo, nombre, paleta ni tipografía de marca, íconos o ilustraciones propias, ni textos literales: los rótulos se citan solo cuando son una etiqueta funcional corta, y los nombres comerciales de módulos del proveedor se reemplazan por una descripción ("asistente de IA", "programa de referidos").

---

## 2. Sistema de UI observado

Lo que sigue es el sistema que se repite en ambas consolas, descrito por roles y proporciones (no por valores de marca). Capturas de referencia (locales): `collab/collab_feed.png`, `collab/collab_people.png`, `collab/collab_vacations.png`, `collab/deep_vacations_modal_new.png`, `collab/deep_vacmgr_tab_Calendario.png`, `collab/collab_courses.png`, `admin/admin_users.png`, `admin/admin_paths.png`, `admin/admin_work-schedules.png`, `admin/admin_acknowledgements.png`, `admin/deep_vac_tab_Polticas.png`, `admin/deep_ack_new_category.png`, `admin/deep_ack_tab_Canjes.png`, `admin/admin_settings_general.png`, `admin/admin_time-tracking_policies.png`.

### 2.1 App shell

- **Top bar** fija de ~72 px, fondo blanco y borde inferior fino.
  - Izquierda: hamburguesa (colapsa la sidebar) y logo de la organización cliente (white-label). En admin, además, un badge de contexto "Admin".
  - Colaborador: buscador global ancho al centro; a la derecha botones outline de acción rápida (invitar personas, ir al admin, iniciar jornada), botón destacado del asistente de IA, ayuda, campana con contador y avatar con iniciales (`colaborador.md §0`).
  - Admin: sin buscador ni campana; a la derecha feedback, novedades del producto, ayuda, idioma y avatar (`admin.md §Shell`).
- **Sidebar** izquierda de ~280 px, fondo claro, scroll propio.
  - Ítem de ~48–60 px: ícono de línea + rótulo en peso medio/semibold; rótulos largos con elipsis.
  - **Activo**: píldora de fondo suave del color de acento, de ancho completo y con radio ~12 px. Sin barra lateral ni texto en color: el fondo es la señal.
  - **Grupos colapsables** con chevron (por ejemplo vacaciones, control de asistencia, documentos). Al abrirse, los subítems quedan dentro de un bloque con fondo propio y el subítem activo con un fondo más marcado.
  - Sin encabezados de sección: el orden es casi plano.
  - **Modo riel** de ~72 px (solo íconos), manual con la hamburguesa o automático en módulos con panel secundario (librerías, cursos, catálogo de servicios).
- **Panel secundario** (master-detail) de ~250–360 px entre la sidebar y el contenido: buscador, encabezado con acciones (+, ordenar) y lista de categorías con conteo o chevron; el activo en píldora gris.
- **Panel derecho** contextual en pantallas sociales (muro, reconocimientos, marketplace): columna de ~400 px con tarjetas (celebraciones, ranking, accesos rápidos, "mis publicaciones").

### 2.2 Grilla y espaciado

- Fondo de contenido gris muy claro con padding ~24 px; separación entre bloques de 16–24 px.
- Tres anchos de página: **completo** (listados y tablas), **contenedor centrado** de ~1000 px (ajustes, seguridad, encuestas, formularios) y **dos columnas** ~600 + ~400 px (muro, reconocimientos, marketplace).
- Cabecera de página: título (y subtítulo opcional) a la izquierda, acciones a la derecha alineadas arriba; pestañas debajo con una línea divisoria a todo el ancho.
- Grillas de tarjetas de 3 columnas (noticias, cursos, rutas) o 4 (tipos de licencia, KPI), con gap ~12–16 px.
- Filas de tabla altas: ~56–70 px con una línea, ~95 px con tres líneas (avatar + nombre + datos).
- Drawer de formulario de ~600 px; formulario a pantalla completa en una columna centrada de ~850 px.
- Densidad: media-baja del lado colaborador (cuerpo 16 px, mucho aire); media del lado admin (tablas, más información por pantalla, mismo tamaño de fuente).

### 2.3 Tarjetas

- Superficie blanca, radio grande (~16 px), borde de 1 px gris muy claro y sombra mínima o nula: la separación la da el contraste con el fondo gris.
- Padding interno ~16–20 px; el título de la tarjeta va dentro, arriba a la izquierda, en semibold.
- Los contenedores de tabla también son tarjetas: cabecera gris con las esquinas superiores redondeadas.
- Bloques de formulario dentro de drawers: fondo gris claro sin borde, radio ~12 px, uno por pregunta.
- Tarjeta-fila de ancho completo con chevron para navegar (hubs, encuestas, búsquedas internas, regiones).

### 2.4 Tipografía (escala relativa, cuerpo = 1 rem = 16 px)

| Rol | Tamaño relativo | Peso |
| --- | --- | --- |
| Número destacado (KPI, saldo, cronómetro) | 1.5–2.5 rem | bold |
| Título de página | ~1.75–2 rem | bold |
| Título de sección | ~1.5 rem | semibold |
| Título de tarjeta / nombre en celda | 1–1.125 rem | semibold |
| Cuerpo, celdas, inputs | 1 rem | regular |
| Cabecera de tabla | 1 rem | semibold, gris oscuro |
| Pestañas, botones, chips | 0.875–0.95 rem | semibold |
| Texto secundario (subtítulos, emails, ayudas) | 0.875 rem | regular, gris |
| Pills de estado, captions, metadatos | 0.75 rem | semibold |

Una sola familia sans-serif humanista, dos pesos dominantes (regular y semibold/bold). Las preguntas de los formularios van en negrita, formuladas como pregunta (desde qué fecha, hasta qué fecha), y la ayuda debajo en regular gris.

### 2.5 Roles de color

Se describen como roles; los valores de marca de Humand no se reproducen.

| Rol | Uso observado |
| --- | --- |
| Fondo neutro | Gris muy claro detrás de todo el contenido. |
| Superficie | Blanco para tarjetas, top bar, sidebar y drawers. |
| Superficie atenuada | Gris claro para cabeceras de tabla, bloques de formulario, inputs rellenos del drawer y botones deshabilitados. |
| Línea | Gris muy claro para bordes de tarjeta y divisores de fila. |
| Texto | Casi negro para títulos y valores; gris medio para secundarios; gris claro para placeholders. |
| Acento / acción primaria | Botón relleno de la acción principal, píldora activa de la sidebar (versión muy suave), subrayado de pestaña activa, chip de filtro activo, día actual en calendarios. **Cada consola usa un acento distinto** (cálido en colaborador, frío en admin), lo que refuerza en qué contexto está el usuario. |
| Secundario / outline | Botones con borde del acento (o gris) y fondo blanco: filtrar, descargar, ajustes, acciones rápidas de la top bar. |
| Destacado especial | Un botón con color propio para el asistente de IA, distinto del acento. |
| Estados (pills) | Verde = activo, aprobado, publicado · gris = borrador, desactivado, día de descanso · ámbar = en uso, en proceso · azulado = en progreso · violeta = finalizado · rojo = error o rechazo (inferido). Fondo muy suave y texto oscuro del mismo tono. |
| Categoría | Colores elegidos por el admin para categorías (reconocimientos) que tiñen banners y muestras. |

### 2.6 Inventario de componentes

| Componente | Anatomía y variantes | Dónde se ve |
| --- | --- | --- |
| Botón | Primario relleno; outline; link/texto; solo ícono cuadrado (descarga, engranaje, pantalla completa); *split button* con dropdown de variantes de alta; deshabilitado gris. Radio ~8 px, alto ~40 px, ícono opcional a la izquierda. | Todas las cabeceras (`admin.md §Shell`) |
| Kebab | Tres puntos verticales al final de cada fila o tarjeta; también como menú de página. | Tablas admin, tarjetas de tipos de licencia |
| Chips / filtros | Pill seleccionable con check en el activo; chip removible de filtro aplicado + "agregar filtro"; chip outline de etiqueta (tópicos); chip de horario "HH:MM - HH:MM". | `colaborador.md §1`, `admin.md §4.1`, `admin.md §3.1`, `admin.md §7.4` |
| Pill de estado | Texto chico semibold sobre fondo suave; puede llevar debajo la fecha desde la que rige. | `admin.md §2.1` |
| Pestañas | Texto semibold; activa con fondo suave + subrayado de acento; contador opcional; también como título grande (formularios/respuestas). | Casi todos los módulos |
| Tabla | Cabecera gris redondeada; orden por columna con flecha; ícono de ayuda en cabecera; primera columna fija con separador; scroll horizontal; celdas ricas (avatar + nombre + subtítulo, barra de progreso, toggle inline, posición con flechas, muestra de color); kebab final; checkbox de selección. | `admin.md §Shell`, `colaborador.md §12` |
| Pie de listado | Paginación clásica (filas por página, rango, flechas); numérica; infinita con "cargar más" y barra de fin de listado con "N de M" y botón para volver arriba. | `admin.md §6.2`, `colaborador.md §15` |
| Buscador | Input ancho con lupa a la izquierda; a veces con label arriba ("Búsqueda") o "Filtrar por:" a la izquierda de los filtros. | Todas las pantallas de listado |
| Fecha | Input con placeholder de formato día/mes/año e ícono de calendario; navegador de período con flechas, selector de mes, botón "hoy". | `colaborador.md §11`, `colaborador.md §10` |
| Drawer | Panel derecho ~600 px sobre overlay oscuro, título y cruz, cuerpo con scroll, botón ancho fijo al pie. | `colaborador.md §11`, `colaborador.md §12`, `colaborador.md §7` |
| Pantalla completa / stepper | Reemplaza el shell: header con título y cruz, stepper horizontal numerado o navegación lateral de secciones, pie fijo con cancelar (link) y continuar. | `admin.md §2.2`, `admin.md §9` |
| Empty state | Ícono en círculo, título corto, una línea de ayuda, CTA outline opcional; también dentro de la tabla. | `colaborador.md §11`, `admin.md §4.5`, `admin.md §17` |
| Skeleton | Bloques grises con la forma exacta de la tabla o tarjetas que van a cargar. | `admin.md §9` (canjes) |
| Avatar | Círculo con foto o iniciales; punto de estado en la esquina; pila superpuesta con "+N". | `admin.md §2.4`, `colaborador.md §10` |
| Tarjeta KPI | Ícono en círculo, etiqueta chica y número grande; variantes con medio donut, donut o lista con puntos de color. | `admin.md §6.2`, `admin.md §6.3`, `admin.md §1.2` |
| Tarjeta de saldo | Nombre de la política, ícono, número grande con unidad (días u horas), "disponible" o "utilizado", ícono de info; en carrusel con flecha. | `colaborador.md §11` |
| Tarjeta de tipo | Ícono de línea, nombre, metadatos ("N políticas, N personas"), kebab; grilla de 4. | `admin.md §13` |
| Hub de configuración | Tarjetas con ícono en círculo, título, descripción y chevron que llevan a subpantallas. | `admin.md §3.4`, `admin.md §6.4`, `admin.md §11.3` |
| Calendario | Grilla tipo Gantt persona × día: columna fija de personas con contador, cabecera con inicial y número del día, día actual resaltado, feriados con ícono, leyenda de estados y total al pie. Variante semanal con celdas de turno/horario. | `colaborador.md §11`, `colaborador.md §12`, `colaborador.md §8`, `admin.md §3.1` |
| Toggle / radio-card | Toggle con título y descripción a la izquierda; radio-cards con explicación gris. | `admin.md §9`, `admin.md §3.4`, `admin.md §16` |
| Barra de guardado fija | Barra inferior con "guardar" deshabilitado mientras no haya cambios. | `admin.md §15.1`, `admin.md §16` |
| Onboarding de producto | Modal de novedad de dos columnas con paginado; coachmark oscuro anclado a un elemento. | `colaborador.md §0`, `admin.md §Shell` |

### 2.7 Patrones de interacción

- **Formularios en drawer** (colaborador): una pregunta por bloque, ayuda debajo de cada campo, contador de caracteres sobre un máximo (por ejemplo 250 en observaciones), botón de envío deshabilitado hasta completar los obligatorios. La validación visible es preventiva; no se vieron errores inline.
- **Formularios de creación a pantalla completa** (admin): stepper "datos → audiencia → revisión" con resumen antes de guardar; "continuar" deshabilitado hasta que el paso es válido; previsualización en vivo (portada de categoría).
- **Ajustes**: secciones con título por fuera y campos dentro de tarjetas; obligatorios con asterisco, opcionales con "(opcional)" en el label; barra de guardado fija.
- **Confirmación por menú**: las acciones destructivas o raras viven en el kebab, no a la vista.
- **Acciones masivas**: checkbox por fila + seleccionar todo + botón "cambiar N" deshabilitado sin selección; también aprobación en lote.
- **Importación por planilla**: hub de dos opciones (ajuste de saldos, solicitudes preaprobadas en bloque) a partir de un Excel; el asistente paso a paso no se capturó.
- **Export**: botón cuadrado de descarga o "descargar reporte/excel" en casi todos los listados.
- **Borrador y publicación**: turnos con cambios en borrador y contador antes de publicar; estados borrador/activo en noticias, procesos, plantillas.
- **Orden manual**: flechas arriba/abajo con número de posición o handle de arrastre.
- **Alta en varias vías**: *split button* (crear a mano, invitar por email, recordatorio; desde cero o desde plantilla).
- **Cargar en nombre de otro**: el líder pide una licencia por un colaborador desde el mismo drawer, con buscador de persona primero.
- **Tours**: modal o coachmark al primer ingreso a un módulo con novedades.

### 2.8 Admin vs. colaborador

| Aspecto | App del colaborador | Consola admin |
| --- | --- | --- |
| Host y entrada | App principal; botón "Admin" en la top bar | Host propio con badge "Admin" junto al logo |
| Top bar | Búsqueda global, acciones rápidas (invitar, fichar), IA, campana | Feedback, novedades del producto, idioma; sin búsqueda ni campana |
| Acento | Cálido | Frío |
| Propósito | Usar: comunicación, autogestión y **vistas de líder** (aprobaciones de licencias, saldos y calendario del equipo, control horario, turnos) | Configurar: catálogos, políticas, permisos, ajustes, métricas |
| Contenido típico | Feeds, tarjetas, carruseles, dos columnas | Tablas ABM, tarjetas KPI, hubs de configuración |
| Formularios | Drawer lateral | Pantalla completa con stepper; ajustes con barra fija |
| Densidad | Media-baja | Media |

La gestión diaria del líder vive en la app del colaborador (pestañas "mi equipo"), no en la consola admin: la consola es para quien configura la organización.

---

## 3. Propuesta de sistema de UI para Nexo

Misma estructura (shell, grilla, componentes, patrones) con identidad propia. Nexo ya tiene una identidad en la landing (`src/landing.rs`: degradés `slate-900 → blue-900` y azul como acento); la propuesta la conserva y la ordena en tokens.

### 3.1 Identidad

- **Marca**: azul Nexo como acento primario en ambas consolas (continuidad con la landing), sobrescribible por organización (white-label, ver F1-64).
- **Diferencia de contexto** sin cambiar de acento: la app del colaborador usa sidebar **clara**; la consola admin conserva la sidebar **oscura** (`slate-900`, el look actual de Nexo) más un badge "Admin". El contraste claro/oscuro reemplaza el cambio de color de Humand.
- **Tipografía**: una sans-serif propia distinta de la del benchmark. Recomendación: Inter autoalojada en `public/` (licencia OFL, sin pedidos a terceros); alternativa sin assets: la pila `system-ui` actual. Decisión abierta para F0-01.
- **Íconos**: set de línea open source (por ejemplo Lucide, licencia ISC) inlineado como SVG; nunca los íconos ni ilustraciones del benchmark. Decisión abierta para F0-02.
- **Estados**: verde = aprobado/activo, ámbar = pendiente/en proceso, rojo = rechazado/vencido, gris = borrador/inactivo, celeste = en progreso, teal = finalizado.

### 3.2 Tokens a agregar en `style/tailwind.css`

Hoy [`style/tailwind.css`](../../style/tailwind.css) solo importa Tailwind v4 y declara `src` como fuente; no hay tokens. Se proponen variables en la directiva `theme` de Tailwind v4 (generan utilidades como `bg-canvas`, `rounded-card`, `w-sidebar`, `max-w-content`). Los tokens de marca van sin la variante `inline` para poder sobrescribirlos por organización en tiempo de ejecución; validar la resolución de referencias al implementar F0-01.

```css
/* Dentro de la directiva theme de Tailwind v4 */
--font-sans: "Inter", ui-sans-serif, system-ui, sans-serif;

/* Superficies y texto */
--color-canvas: var(--color-slate-50);        /* fondo neutro */
--color-surface: var(--color-white);          /* tarjetas, top bar, drawers */
--color-surface-muted: var(--color-slate-100);/* cabecera de tabla, bloques de formulario */
--color-line: var(--color-slate-200);
--color-line-strong: var(--color-slate-300);
--color-ink: var(--color-slate-900);
--color-ink-muted: var(--color-slate-600);
--color-ink-subtle: var(--color-slate-400);

/* Marca (sobrescribible por organización) */
--color-brand-50: var(--color-blue-50);       /* píldora activa, chip activo */
--color-brand-100: var(--color-blue-100);
--color-brand-600: var(--color-blue-600);     /* acción primaria, subrayado de pestaña */
--color-brand-700: var(--color-blue-700);     /* hover */
--color-on-brand: var(--color-white);

/* Contexto admin */
--color-admin-nav: var(--color-slate-900);
--color-admin-nav-active: var(--color-slate-800);

/* Estados: fondo suave + texto */
--color-success-bg: var(--color-emerald-50);  --color-success-fg: var(--color-emerald-700);
--color-warning-bg: var(--color-amber-50);    --color-warning-fg: var(--color-amber-700);
--color-danger-bg: var(--color-red-50);       --color-danger-fg: var(--color-red-700);
--color-info-bg: var(--color-sky-50);         --color-info-fg: var(--color-sky-700);
--color-neutral-bg: var(--color-slate-100);   --color-neutral-fg: var(--color-slate-600);
--color-done-bg: var(--color-teal-50);        --color-done-fg: var(--color-teal-700);

/* Forma */
--radius-card: 1rem;
--radius-control: 0.5rem;
--shadow-card: 0 1px 2px rgb(15 23 42 / 0.04);

/* Medidas de layout */
--spacing-topbar: 4.5rem;
--spacing-sidebar: 17.5rem;
--spacing-rail: 4.5rem;
--spacing-panel: 22rem;
--spacing-drawer: 37.5rem;
--container-content: 62.5rem;
```

Escala tipográfica con las utilidades por defecto: título de página `text-3xl font-bold`, sección `text-xl font-semibold`, título de tarjeta `text-base font-semibold`, cuerpo `text-base`, secundario `text-sm text-ink-muted`, pills `text-xs font-semibold`, números destacados `text-3xl`/`text-4xl font-bold`. Densidad: filas de 56 px (una línea) y 64 px (con subtítulo), un poco más compactas que el benchmark.

### 3.3 Shells y navegación

- **Shell del colaborador** (`/panel/*`): top bar de 72 px (hamburguesa, logo de la organización, búsqueda global cuando exista, fichaje rápido, campana cuando exista, ayuda, avatar con menú); sidebar clara de 280 px con grupos y modo riel de 72 px; en mobile, la sidebar se abre como drawer.
- **Navegación del colaborador** propuesta (con títulos de sección livianos, que el benchmark no usa): *Comunicación* (Muro, Noticias, Reconocimientos) · *Mi trabajo* (Reloj, Turnos, Vacaciones ▸ mis solicitudes / mi equipo, Control horario para líderes) · *Personas* (Directorio, Organigrama, Mi perfil). Canjes pasa a ser una pestaña de Reconocimientos y Celebraciones se integra al panel derecho del Muro.
- **Shell admin** (`/admin/*`, solo rol admin): sidebar oscura agrupada por dominio: *Personas* (Usuarios, Segmentación, Áreas y puestos, Sedes) · *Tiempo* (Horarios y turnos, Políticas de marcaje, Vacaciones) · *Comunicación* (Noticias, Grupos, Librerías) · *Cultura* (Reconocimientos) · *Organización* (Ajustes, Roles, Seguridad, Módulos, Estadísticas). Badge "Admin" y conmutador para volver a la app.

### 3.4 Componentes a construir primero

Orden sugerido (cada uno es un issue de la Fase 0, ver §4.2): tokens → íconos → `Button`/`SplitButton`/`KebabMenu` → `Card`/`StatusPill`/`Chip` → `PageHeader`/`Tabs` → `SearchInput`/`FilterBar` → `DataTable` (+ selección, pie de listado) → `EmptyState`/`Skeleton` → `Avatar`/`AvatarStack` → controles de formulario → `Drawer` + `FormBlock` → `StatCard`/`HubCard` → `Stepper`/`FullScreenForm` → `CalendarGrid` → shell (router anidado, sidebar, riel, mobile, top bar, consola admin). `BalanceCard` se construye en la Fase 1 junto con vacaciones, sobre `Card`.

### 3.5 Qué cambia en el layout actual de Nexo

| Hoy ([`src/layout.rs`](../../src/layout.rs), [`src/app.rs`](../../src/app.rs)) | Propuesta |
| --- | --- |
| Sidebar oscura `w-60`, lista plana de rótulos sin íconos | Colaborador: sidebar clara de 280 px con íconos y grupos; admin: oscura y agrupada |
| Sin estado activo (todos los links iguales) | Píldora `bg-brand-50` según la ruta actual |
| `nav_items` como lista de tuplas (rótulo, ruta) filtrada por rol | Navegación como datos: rótulo, ruta, ícono, grupo y roles |
| Legajos (admin) y Aprobaciones (líder) mezclados en el mismo menú | Legajos pasa a `/admin/usuarios`; Aprobaciones queda en la app como pestaña "mi equipo" de Vacaciones |
| Top bar `h-14` con nombre, rol y botón "Salir" | Top bar de 72 px; "Salir" y el perfil pasan al menú del avatar |
| Mobile: scroller horizontal de links | Hamburguesa + sidebar en drawer |
| Cada página envuelve `WithAuth` → `PanelShell`; rutas planas en `app.rs` | Ruta padre con el shell persistente y las páginas como hijas |
| `main` con `px-6 py-6` sin contenedor | `PageHeader` + ancho según tipo de página (completo, `max-w-content`, dos columnas) |
| Clases sueltas por página (`bg-blue-600`, `slate-*`, `rounded-lg/xl` mezclados) | Tokens y componentes compartidos |
| Escritorio (`/panel`) con texto provisorio | Decisión abierta: usar el Muro como home (como el benchmark) o un escritorio con atajos y pendientes |

### 3.6 Decisiones abiertas para T5

1. Tipografía: Inter autoalojada o `system-ui` (F0-01).
2. Librería de íconos y su licencia (F0-02).
3. Home del colaborador: Muro o Escritorio.
4. Almacenamiento de archivos: disco local o servicio compatible con S3 (F2-05).
5. Envío de email para invitaciones y recordatorios (F1-59).

---

## 4. Brechas consolidadas y roadmap

### 4.1 Brechas por módulo

Une los resúmenes de [`colaborador.md`](colaborador.md) y [`admin.md`](admin.md). Estado: `parcial` = Nexo tiene el módulo con menos funcionalidad o UI más pobre; `falta` = no existe. Prioridad tomada de los documentos (cuando difieren, manda la más alta). Tamaño del módulo completo: S = días, M = una a dos semanas, L = más.

| Módulo | Colaborador | Admin | Estado en Nexo | Prioridad | Tamaño | Depende de |
| --- | --- | --- | --- | --- | --- | --- |
| Sistema de UI y shell | §0 | §Shell | parcial | alta | L | — |
| Notificaciones y búsqueda global | §0 | — | falta | alta | M | shell |
| Muro | §1 | — | parcial | alta | L | UI; almacenamiento (adjuntos) |
| Noticias | §3 | §4.1 | parcial | alta | M | UI; consola admin |
| Reconocimientos y canjes | §7 | §9 | parcial | alta | L | UI; stepper; segmentación |
| Turnos y horarios | §8 | §3.1 | parcial | alta | L | `CalendarGrid` |
| Reloj (fichaje) | §9 | — | parcial | alta | M | UI |
| Control horario y correcciones | §10 | §3.2 (aprobadores) | parcial | alta | M | turnos/horarios |
| Políticas de marcaje | — | §3.2 | falta | alta | M | segmentación |
| Vacaciones y permisos | §11, §12 | §13 | parcial | alta | L | UI; drawer; importador; segmentación |
| Directorio de personas | §15 | — | parcial | alta | M | UI |
| Organigrama | §16 | — | parcial | alta | M | UI |
| Perfil | §30 | — | parcial | alta | M | directorio; almacenamiento (foto) |
| Usuarios | — | §2.1 | parcial | alta | M | consola admin; email |
| Segmentación | — | §2.3 | parcial | alta | L | consola admin |
| Ajustes del tenant (identidad, áreas, puestos, marca) | — | §15.1 | parcial | alta | M | tokens |
| Roles y permisos | — | §15.2 | parcial | alta | L | consola admin |
| Seguridad (registro de actividad) | — | §15.3 | falta | alta | M | consola admin |
| Archivos de la empresa | §17 | §11.1 | falta | media | L | almacenamiento |
| Documentos personales | §28 | §11.2, §11.3 | falta | media | L | almacenamiento |
| Onboarding y tareas | §23, §24 | §8.1, §8.2 | falta | media | L | formularios |
| Formularios y encuestas | §27 | §4.3, §4.4 | falta | media | L | segmentación |
| Eventos | §5 | — | falta | media | M | notificaciones |
| Librerías de conocimiento | §4 | §4.2 | falta | media | L | panel secundario |
| Grupos | §2 | §2.2 | falta | media | L | muro; segmentación |
| Regiones y sedes | — | §2.4 | falta | media | M | consola admin |
| Módulos por tenant (apps) | — | §16 | falta | media | M | shell |
| Estadísticas de adopción | — | §1.2 | falta | media | M | registro de accesos |
| Objetivos | §14 | §14.5 | falta | media | L | — |
| Desempeño y competencias | §13 | §14.1–§14.4 | falta | media | L | formularios (motor de preguntas) |
| People Experience | §25, §26 | §5.1–§5.3 | falta | media | L | formularios; segmentación |
| Aprendizaje (cursos, rutas, sesiones) | §18, §19, §20 | §6.1–§6.4 | falta | media | L | almacenamiento |
| Gestión de servicios | §6 | §7.1–§7.4 | falta | media | L | formularios; flujos |
| Empleos | §21, §22 | — | falta | media | L | — |
| Terminales kiosk | — | §3.3 | falta | media | M | sedes; PIN |
| Configuración de asistencia (horas categorizadas, bolsa) | — | §3.4 | falta | media | M | control horario |
| Borradores para revisar | — | §4.5 | falta | media | M | noticias |
| Accesos rápidos | §1 (panel derecho) | §12 | falta | baja | S | muro |
| Marketplace | §29 | — | falta | baja | M | muro; almacenamiento |
| Asistente de IA | §0 | §10.1, §10.2 | falta | baja | L | librerías; documentos |
| Novedades del producto | — | §1.1 | falta | baja | S | — |
| Prode | — | §17 | falta | baja | M | — (descartado) |
| Programa de referidos del proveedor | — | §18 | no aplica | — | — | — (descartado) |

Totales de origen: colaborador 12 parcial / 19 falta (31 secciones); admin 8 parcial / 39 falta (47 rutas) + shell parcial.

### 4.2 Roadmap por fases e issues candidatos

Entrada para T5. Cada fila es **un issue con un solo entregable revisable**.

- **Título** del issue = columna Título. **Cuerpo** = Alcance + Ref (sección del documento que describe la pantalla) + Depende de.
- **Labels** = `fase:<N>` + `modulo:<Módulo>` + `prioridad:<Prio>` + `tam:<Tam>` + `tipo:<Tipo>` + `lado:<Lado>`. Tipo: `ui`, `funcionalidad` o `tecnico`. Lado: `colaborador`, `admin` o `ambos`. Si los labels no existen en GitHub, T5 los crea.
- Tamaño del issue: S ≤ 2 días, M ≤ 1 semana, L > 1 semana (conviene partirlo al tomarlo).
- Las dependencias citan IDs de esta lista.

#### Fase 0 — Sistema de UI y shell

Objetivo: que toda pantalla nueva o rehecha use los mismos tokens, componentes y shell. Sin cambios de modelo de datos.

| ID | Título | Alcance | Módulo | Ref | Prio | Tam | Tipo / Lado | Depende de |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| F0-01 | Tokens de diseño en Tailwind | Definir colores por rol, marca, estados, radios, sombra, fuente y medidas de layout en `style/tailwind.css` | ui-kit | README §3.2 | alta | S | tecnico / ambos | — |
| F0-02 | Set de íconos y componente `Icon` | Elegir set de línea open source y exponer un componente por nombre con SVG inline | ui-kit | README §3.1 | alta | S | tecnico / ambos | — |
| F0-03 | Componente `Button` | Variantes primario, outline, texto, solo ícono y peligro; deshabilitado; ícono opcional | ui-kit | README §2.6 | alta | S | ui / ambos | F0-01 |
| F0-04 | `SplitButton` y `KebabMenu` | Botón con menú de variantes y menú de tres puntos accesible (teclado, cierre al click afuera) | ui-kit | admin.md §Shell | alta | M | ui / ambos | F0-03 |
| F0-05 | `Card`, `StatusPill` y `Chip` | Contenedor tarjeta; pill por estado semántico; chip seleccionable con check y chip removible | ui-kit | README §2.3, §2.5 | alta | S | ui / ambos | F0-01 |
| F0-06 | `PageHeader` y `Tabs` | Título, subtítulo y acciones; pestañas subrayadas con contador opcional y estado en la URL | ui-kit | admin.md §Shell | alta | S | ui / ambos | F0-03 |
| F0-07 | `SearchInput` y `FilterBar` | Buscador con lupa, botón filtrar con contador de filtros activos, fila de chips aplicados | ui-kit | admin.md §Shell | alta | S | ui / ambos | F0-05 |
| F0-08 | `DataTable` base | Cabecera gris, orden por columna, celdas ricas (avatar + subtítulo), kebab por fila, columna fija y scroll horizontal | ui-kit | admin.md §Shell | alta | M | ui / ambos | F0-04, F0-12 |
| F0-09 | Selección múltiple en `DataTable` | Checkbox por fila, seleccionar todo y barra de acción masiva con contador | ui-kit | colaborador.md §12, admin.md §9 | alta | S | ui / ambos | F0-08 |
| F0-10 | Pie de listado | Paginación clásica (filas por página, rango) y "cargar más" con fin de listado, "N de M" y volver arriba | ui-kit | admin.md §Shell | alta | S | ui / ambos | F0-03 |
| F0-11 | `EmptyState` y `Skeleton` | Vacío con ícono en círculo, título, ayuda y CTA opcional; skeleton de tabla, tarjeta y lista | ui-kit | colaborador.md §11, admin.md §9 | alta | S | ui / ambos | F0-02 |
| F0-12 | `Avatar` y `AvatarStack` | Iniciales o foto, tamaños, punto de estado; pila superpuesta con "+N" | ui-kit | admin.md §2.4 | alta | S | ui / ambos | F0-01 |
| F0-13 | Controles de formulario | Input, select, textarea con contador, campo de fecha, toggle y radio-card, con label, ayuda, "(opcional)" y error | ui-kit | colaborador.md §11, admin.md §15.1 | alta | M | ui / ambos | F0-01 |
| F0-14 | `Drawer` de formulario | Panel derecho con overlay, cierre con Esc o cruz, bloques por pregunta y envío fijo deshabilitado hasta que sea válido | ui-kit | colaborador.md §11 | alta | M | ui / ambos | F0-13 |
| F0-15 | `StatCard` y `HubCard` | Tarjeta KPI (ícono, etiqueta, número) y tarjeta-enlace (ícono, título, descripción, chevron) | ui-kit | admin.md §6.2, §3.4 | media | S | ui / ambos | F0-05 |
| F0-16 | `Stepper` y `FullScreenForm` | Vista de alta a pantalla completa con stepper numerado y pie fijo cancelar/continuar | ui-kit | admin.md §9, §2.2 | media | M | ui / admin | F0-13 |
| F0-17 | `CalendarGrid` persona × día | Columna fija de personas, columnas por día, hoy resaltado, celdas coloreables, leyenda y navegación de período | ui-kit | colaborador.md §11, §12 | alta | M | ui / ambos | F0-12 |
| F0-18 | Página interna de componentes | Ruta solo admin con todos los componentes y sus estados para revisión visual | ui-kit | README §2.6 | media | S | ui / admin | F0-03 a F0-17 |
| F0-19 | Shell persistente en el router | Pasar `/panel/*` a ruta padre con el shell y páginas hijas, en lugar de envolver cada página | shell | README §3.5 | alta | M | tecnico / ambos | — |
| F0-20 | Sidebar clara con íconos y estado activo | 280 px, ícono + rótulo, píldora activa por ruta; navegación como datos (rótulo, ruta, ícono, grupo, roles) | shell | colaborador.md §0 | alta | M | ui / colaborador | F0-02, F0-19 |
| F0-21 | Grupos colapsables y modo riel | Grupos con chevron y colapso a riel de 72 px con la hamburguesa, recordando la preferencia | shell | colaborador.md §0 | alta | M | ui / ambos | F0-20 |
| F0-22 | Navegación mobile en drawer | Reemplazar el scroller horizontal por la sidebar en drawer | shell | README §3.5 | alta | S | ui / ambos | F0-20 |
| F0-23 | Top bar nueva y menú de avatar | 72 px con logo de la organización, ayuda y menú de avatar (mi perfil, salir) | shell | colaborador.md §0 | alta | M | ui / ambos | F0-12, F0-04 |
| F0-24 | Consola admin con `AdminShell` | `/admin/*` solo admin, sidebar oscura agrupada, badge, conmutador con la app; mover Legajos | shell | admin.md §Shell | alta | M | ui / admin | F0-19, F0-21 |

#### Fase 1 — Módulos que Nexo ya tiene en parcial

Objetivo: llevar los módulos existentes a la UI y funcionalidad del benchmark, más las bases admin que esos módulos necesitan (usuarios, segmentación, ajustes, roles).

| ID | Título | Alcance | Módulo | Ref | Prio | Tam | Tipo / Lado | Depende de |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| F1-01 | Saldos para todos los tipos de licencia | Saldo por tipo con unidad días u horas; los tipos sin tope muestran lo utilizado | vacaciones | colaborador.md §11, admin.md §13 | alta | M | funcionalidad / colaborador | — |
| F1-02 | Tarjetas de saldo en carrusel | `BalanceCard` por tipo con número grande, unidad, disponible/utilizado e info | vacaciones | colaborador.md §11 | alta | S | ui / colaborador | F0-05, F1-01 |
| F1-03 | Solicitud de licencia en drawer | Mover el formulario al `Drawer` con ayuda bajo fechas y contador en observaciones | vacaciones | colaborador.md §11 | alta | S | ui / colaborador | F0-14 |
| F1-04 | Tabla de mis solicitudes | Tipo, estado (pill), solicitado en, fechas y duración; empty state | vacaciones | colaborador.md §11 | alta | S | ui / colaborador | F0-08, F0-11 |
| F1-05 | Calendario de ausencias de la compañía | Pestaña calendario con búsqueda, filtro por área y leyenda aprobada/en proceso | vacaciones | colaborador.md §11 | alta | M | funcionalidad / colaborador | F0-17 |
| F1-06 | Vista de líder con pestañas | Solicitudes (historial completo), saldos del equipo y calendario del equipo | vacaciones | colaborador.md §12 | alta | M | funcionalidad / colaborador | F1-01, F1-05 |
| F1-07 | Aprobación en lote y export de solicitudes | Aprobar o rechazar varias a la vez y descargar CSV | vacaciones | colaborador.md §12 | alta | M | funcionalidad / colaborador | F0-09, F1-06 |
| F1-08 | Solicitar por alguien | Drawer del líder/admin con buscador de colaborador para cargar en su nombre | vacaciones | colaborador.md §12 | alta | S | funcionalidad / colaborador | F1-03 |
| F1-09 | Feriados | Feriados por organización, marcados en el calendario y excluidos del conteo de días | vacaciones | colaborador.md §12 | media | M | funcionalidad / ambos | F1-05 |
| F1-10 | Tipos de licencia (admin) | ABM en grilla de tarjetas: ícono, nombre, unidad, con o sin tope, descuenta saldo | vacaciones | admin.md §13 | alta | M | funcionalidad / admin | F0-24, F1-01 |
| F1-11 | Ajuste masivo de saldos por planilla | Importar CSV persona → saldo con vista previa y errores por fila | vacaciones | admin.md §13 | alta | M | funcionalidad / admin | F1-10 |
| F1-12 | Solicitudes preaprobadas por planilla | Carga en bloque de licencias aprobadas (colectivas o históricas) con el mismo importador | vacaciones | admin.md §13 | media | M | funcionalidad / admin | F1-11 |
| F1-13 | Aprobadores de licencias configurables | Flujo por defecto y excepciones (jefe directo, admin, persona) | vacaciones | admin.md §13 | media | M | funcionalidad / admin | F1-10 |
| F1-14 | Políticas de licencia por segmento | Varias políticas por tipo con reglas de días, acreditación y tope por grupo | vacaciones | admin.md §13 | media | L | funcionalidad / admin | F1-10, F1-60 |
| F1-15 | Reloj: tarjeta de cronómetro | Contador en vivo desde la hora de inicio del servidor y un único botón que cambia de estado | asistencia | colaborador.md §9 | alta | S | ui / colaborador | F0-05 |
| F1-16 | Reloj: historial por día | Selector de mes, fila por día con chip de fecha y total, marcajes al expandir | asistencia | colaborador.md §9 | alta | S | ui / colaborador | F0-05 |
| F1-17 | Pausas en la jornada | Pausar y reanudar, descontando las pausas del total del día | asistencia | colaborador.md §9 | media | M | funcionalidad / colaborador | F1-15 |
| F1-18 | Fichaje rápido en la top bar | Iniciar o terminar la jornada desde cualquier pantalla | asistencia | colaborador.md §0, §9 | media | S | ui / colaborador | F0-23, F1-15 |
| F1-19 | Control horario del equipo | Tabla por día: programado (turno) vs. trabajado (fichajes), marcajes, navegación por fecha, alcance del líder | asistencia | colaborador.md §10 | alta | M | funcionalidad / colaborador | F0-08 |
| F1-20 | Incidencias de asistencia | Detectar ausencia, tardanza y marcaje faltante; filtro por incidencia | asistencia | colaborador.md §10 | alta | M | funcionalidad / colaborador | F1-19 |
| F1-21 | Correcciones de marcaje con aprobación | Pedido de corrección u horas extra y pestaña de aprobaciones del líder con contador | asistencia | colaborador.md §10, admin.md §3.2 | alta | M | funcionalidad / colaborador | F1-19 |
| F1-22 | Export de control horario | CSV por rango de fechas | asistencia | colaborador.md §10 | media | S | funcionalidad / colaborador | F1-19 |
| F1-23 | Grilla de turnos persona × día | Semana con celdas clicables, color por turno, búsqueda y filtro | asistencia | colaborador.md §8 | alta | M | ui / colaborador | F0-17 |
| F1-24 | Plantillas de turno (ABM) | Repositorio de turnos: nombre, inicio, fin y color | asistencia | colaborador.md §8, admin.md §3.1 | alta | S | funcionalidad / ambos | — |
| F1-25 | Turnos en borrador y publicación | Cambios en borrador con contador y publicación en lote | asistencia | colaborador.md §8 | media | M | funcionalidad / colaborador | F1-23 |
| F1-26 | Conflictos de turnos | Detectar solapamientos y falta de descanso, con contador | asistencia | colaborador.md §8 | media | M | funcionalidad / colaborador | F1-23 |
| F1-27 | Horarios semanales | Plantilla por día de la semana con descansos y asignación persona → horario con vigencia | asistencia | admin.md §3.1 | alta | M | funcionalidad / admin | F0-24 |
| F1-28 | Calendario admin de horarios | Vista semanal de todas las personas con su horario o turno | asistencia | admin.md §3.1 | media | S | ui / admin | F0-17, F1-27 |
| F1-29 | Muro en dos columnas | Panel derecho con celebraciones del día (chips por tipo, pestañas por fecha) | muro | colaborador.md §1 | alta | M | ui / colaborador | F0-05 |
| F1-30 | Compositor con audiencia y alcance | Chip de audiencia y cantidad de personas alcanzadas | muro | colaborador.md §1 | alta | S | ui / colaborador | F0-05 |
| F1-31 | Tarjeta de publicación | Menú editar/eliminar, "ver más" y contadores de reacciones y comentarios | muro | colaborador.md §1 | alta | S | ui / colaborador | F0-04 |
| F1-32 | Publicaciones fijadas en el muro | Fijar desde el menú; bloque de fijadas con contador | muro | colaborador.md §1 | alta | S | funcionalidad / colaborador | F1-31 |
| F1-33 | Respuestas a comentarios | Un nivel de respuestas con "responder" y "mostrar más" | muro | colaborador.md §1 | media | M | funcionalidad / colaborador | — |
| F1-34 | Confirmación de lectura | Registrar vistas y mostrar "visto por N" | muro | colaborador.md §1 | media | M | funcionalidad / colaborador | — |
| F1-35 | Reacciones con emoji | Set acotado de reacciones y selector | muro | colaborador.md §1 | media | S | funcionalidad / colaborador | — |
| F1-36 | Encuestas en publicaciones | Publicación con opciones de voto y resultados | muro | colaborador.md §1 | media | M | funcionalidad / colaborador | — |
| F1-37 | Publicación programada | Fecha y hora futura de publicación | muro | colaborador.md §1 | media | S | funcionalidad / colaborador | — |
| F1-38 | Banner de comunicados importantes | Bloque colapsable con comunicados destacados arriba del muro | muro | colaborador.md §1 | baja | S | ui / colaborador | — |
| F1-39 | Noticias en grilla de tarjetas | Grilla de 3 columnas con buscador por título | noticias | colaborador.md §3 | alta | S | ui / colaborador | F0-05, F0-07 |
| F1-40 | Tópicos de noticias | ABM de tópicos y chips de filtro en la grilla | noticias | colaborador.md §3, admin.md §4.1 | alta | M | funcionalidad / ambos | F1-39 |
| F1-41 | Detalle de noticia | Página con cuerpo completo, reacciones y comentarios | noticias | colaborador.md §3 | alta | S | funcionalidad / colaborador | — |
| F1-42 | Listado admin de noticias | `/admin/noticias`: título, tópicos, fecha, creador; editar, eliminar y copiar enlace | noticias | admin.md §4.1 | alta | M | funcionalidad / admin | F0-08, F0-24 |
| F1-43 | Noticias en borrador y programadas | Estados borrador y programada | noticias | admin.md §4.1 | media | S | funcionalidad / admin | F1-42 |
| F1-44 | Categorías de reconocimiento | Puntos y color por categoría (reemplaza el monto elegido); alta admin con stepper | reconocimientos | admin.md §9 | alta | M | funcionalidad / admin | F0-16, F0-24 |
| F1-45 | Tarjeta de reconocimiento con banner | Banner con el color de la categoría, avatares de los reconocidos y chip | reconocimientos | colaborador.md §7 | alta | S | ui / colaborador | F0-12, F1-44 |
| F1-46 | Varios destinatarios por reconocimiento | Elegir una o más personas en el mismo envío | reconocimientos | colaborador.md §7 | alta | M | funcionalidad / colaborador | — |
| F1-47 | Filtro por categoría y ranking mensual | Chips en el feed y panel derecho con el ranking del mes | reconocimientos | colaborador.md §7 | media | M | funcionalidad / colaborador | F1-44 |
| F1-48 | Reacciones y comentarios en reconocimientos | Reusar los del muro | reconocimientos | colaborador.md §7 | media | S | funcionalidad / colaborador | — |
| F1-49 | Catálogo de productos de canje | Productos con costo en puntos; el canje elige un producto | reconocimientos | admin.md §9 | media | M | funcionalidad / ambos | F0-24 |
| F1-50 | Períodos de canje y vencimiento | Ventanas de canje y puntos expirados en el ledger | reconocimientos | admin.md §9 | media | M | funcionalidad / admin | F1-49 |
| F1-51 | Cupos para otorgar y habilitación para recibir | Cupo por persona con edición masiva | reconocimientos | admin.md §9 | media | M | funcionalidad / admin | F0-09 |
| F1-52 | Saldos de puntos por colaborador | Tabla recibidos, canjeados, vencidos y saldo, con export | reconocimientos | admin.md §9 | media | S | funcionalidad / admin | F0-08 |
| F1-53 | Directorio de personas | Para todos los roles: nombre, puesto, área, email copiable, ingreso; búsqueda, orden y cargar más | personas | colaborador.md §15 | alta | M | funcionalidad / colaborador | F0-08, F0-10 |
| F1-54 | Perfil público | Cabecera con avatar, cumpleaños y antigüedad, datos públicos y enlace al organigrama | personas | colaborador.md §30 | alta | M | funcionalidad / colaborador | F1-53 |
| F1-55 | Organigrama en lienzo | Tarjetas con conectores, antigüedad, reportes directos y persona propia resaltada | personas | colaborador.md §16 | alta | M | ui / colaborador | F0-12 |
| F1-56 | Zoom, desplazamiento y búsqueda en el organigrama | Controles flotantes, "ir a mí", buscar y centrar | personas | colaborador.md §16 | media | M | funcionalidad / colaborador | F1-55 |
| F1-57 | Usuarios en la consola admin | `/admin/usuarios`: avatar, fechas, estado con fecha de cambio, filtro por estado, total y paginación en el servidor | usuarios | admin.md §2.1 | alta | M | funcionalidad / admin | F0-08, F0-24 |
| F1-58 | Export del padrón | Descarga CSV de usuarios con los filtros aplicados | usuarios | admin.md §2.1 | alta | S | funcionalidad / admin | F1-57 |
| F1-59 | Invitación por email | Estado "sin ingresar", token de invitación y recordatorio; split button crear/invitar/recordar | usuarios | admin.md §2.1 | alta | L | funcionalidad / admin | F1-57, F0-04 |
| F1-60 | Ejes y valores de segmentación | Modelo y ABM en tarjetas con conteo de personas; el área pasa a ser un eje de sistema | segmentacion | admin.md §2.3 | alta | L | funcionalidad / admin | F0-24 |
| F1-61 | Selector de audiencia por segmento | Componente reusable para muro, noticias y políticas | segmentacion | admin.md §2.3 | alta | M | ui / ambos | F1-60 |
| F1-62 | Ajustes generales del tenant | `/admin/ajustes`: nombre, email de soporte, idioma, zona horaria y barra de guardado fija | ajustes | admin.md §15.1 | alta | M | funcionalidad / admin | F0-13, F0-24 |
| F1-63 | Áreas y puestos | ABM de áreas y tabla de puestos que normaliza el texto libre del legajo | ajustes | admin.md §15.1 | alta | M | funcionalidad / admin | F1-62 |
| F1-64 | Marca de la organización | Logo y color primario aplicados vía variables CSS en ambos shells | ajustes | admin.md §15.1 | media | M | funcionalidad / ambos | F0-01, F1-62 |
| F1-65 | Modelo de roles y permisos | Roles con permisos módulo × acción × alcance; los tres roles actuales como roles de sistema | roles | admin.md §15.2 | alta | L | tecnico / admin | — |
| F1-66 | Pantalla de roles | `/admin/roles`: listado, editor de permisos y miembros | roles | admin.md §15.2 | alta | M | funcionalidad / admin | F1-65, F0-08 |

#### Fase 2 — Módulos nuevos de alto valor

Objetivo: los módulos que faltan y que más usan los otros (notificaciones, archivos, formularios) o que cierran el núcleo de RR.HH. y la operación del SaaS.

| ID | Título | Alcance | Módulo | Ref | Prio | Tam | Tipo / Lado | Depende de |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| F2-01 | Centro de notificaciones | Campana con contador y panel; eventos de licencias, reconocimientos y comentarios | notificaciones | colaborador.md §0 | alta | L | funcionalidad / colaborador | F0-23 |
| F2-02 | Búsqueda global | Buscador de la top bar sobre personas, publicaciones y noticias | busqueda | colaborador.md §0 | alta | M | funcionalidad / colaborador | F0-23, F1-53 |
| F2-03 | Registro de actividad de seguridad | Eventos de login, logout y cambio de contraseña con plataforma; `/admin/seguridad` con filtros y CSV | seguridad | admin.md §15.3 | alta | M | funcionalidad / admin | F0-08, F0-24 |
| F2-04 | Políticas de marcaje | Canales permitidos, tolerancias y aprobación requerida, asignables por segmento | asistencia | admin.md §3.2 | alta | L | funcionalidad / admin | F1-60, F1-21 |
| F2-05 | Almacenamiento de archivos | Base técnica: guardar archivos por organización con metadatos y límites | archivos | admin.md §11.1 | alta | L | tecnico / ambos | decisión de almacenamiento |
| F2-06 | Imágenes en el muro y portada de noticias | Adjuntar imágenes a publicaciones y portada a noticias | muro | colaborador.md §1, §3 | alta | M | funcionalidad / colaborador | F2-05 |
| F2-07 | Foto de perfil | Subir y recortar foto; usarla en `Avatar` | personas | colaborador.md §30 | media | S | funcionalidad / colaborador | F2-05, F1-54 |
| F2-08 | Documentos personales y "mis documentos" | Envío individual por admin y vista de carpetas del colaborador con descarga | documentos | colaborador.md §28, admin.md §11.2 | media | M | funcionalidad / ambos | F2-05 |
| F2-09 | Envío masivo de documentos | Carga en lote asignada a cada persona por nombre de archivo o identificador | documentos | admin.md §11.2 | media | M | funcionalidad / admin | F2-08 |
| F2-10 | Tipos de documento y conformidad | Tipos, recordatorios y aceptación con fecha como firma simple | documentos | admin.md §11.3 | media | M | funcionalidad / ambos | F2-08 |
| F2-11 | Archivos de la empresa | Carpetas, vista lista/grilla, permisos por audiencia; subir y mover para admin | archivos | colaborador.md §17, admin.md §11.1 | media | L | funcionalidad / ambos | F2-05, F1-61 |
| F2-12 | Librería de tareas de onboarding | Categorías y tareas con responsable, plazo relativo al ingreso y orden | onboarding | admin.md §8.1 | media | M | funcionalidad / admin | F0-24 |
| F2-13 | Procesos de onboarding | Plantilla de proceso, asignación al ingresante y conteos de avance | onboarding | admin.md §8.2 | media | L | funcionalidad / admin | F2-12 |
| F2-14 | Mi onboarding y mis tareas | Vistas propia y de equipo; bandeja con chips por vencimiento | onboarding | colaborador.md §23, §24 | media | M | funcionalidad / colaborador | F2-13 |
| F2-15 | Motor de formularios | Formularios con campos tipados, respuestas y export | formularios | admin.md §4.3 | media | L | funcionalidad / admin | F0-13 |
| F2-16 | Encuestas simples | Tipo encuesta con anonimato opcional, avance de respuestas y vista del colaborador | formularios | colaborador.md §27, admin.md §4.4 | media | M | funcionalidad / ambos | F2-15 |
| F2-17 | Eventos | Crear eventos, invitar por persona o área, confirmar asistencia y pestañas por estado | eventos | colaborador.md §5 | media | L | funcionalidad / colaborador | F2-01 |
| F2-18 | Librerías de conocimiento | Secciones y artículos con editor admin master-detail y lectura con panel secundario | librerias | colaborador.md §4, admin.md §4.2 | media | L | funcionalidad / ambos | F0-21 |
| F2-19 | Grupos | Grupos abiertos o secretos, membresías, fijados y muro por grupo | grupos | colaborador.md §2, admin.md §2.2 | media | L | funcionalidad / ambos | F1-31 |
| F2-20 | Regiones y sedes | ABM de regiones y sedes y su asignación al legajo | sedes | admin.md §2.4 | media | M | funcionalidad / admin | F0-24 |
| F2-21 | Módulos por organización | Encender o apagar módulos; filtra sidebar y rutas en el servidor | apps | admin.md §16 | media | M | funcionalidad / admin | F0-20 |
| F2-22 | Estadísticas de adopción | Primer ingreso y último acceso; KPIs de usuarios activados y activos | estadisticas | admin.md §1.2 | media | M | funcionalidad / admin | F0-15, F2-03 |

#### Fase 3 — Resto

Objetivo: módulos de talento, aprendizaje, servicios y engagement, más ajustes finos.

| ID | Título | Alcance | Módulo | Ref | Prio | Tam | Tipo / Lado | Depende de |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| F3-01 | Ciclos de objetivos | ABM de ciclos con fechas y cantidad de objetivos | objetivos | admin.md §14.5 | media | M | funcionalidad / admin | F0-24 |
| F3-02 | Objetivos con peso y progreso | Mis objetivos, equipo y generales; pesos y progreso ponderado | objetivos | colaborador.md §14 | media | L | funcionalidad / colaborador | F3-01 |
| F3-03 | Competencias y perfiles | Competencias, categorías y perfiles por puesto | desempeno | admin.md §14.1 | media | M | funcionalidad / admin | F1-63 |
| F3-04 | Preguntas y plantillas de evaluación | Banco de preguntas tipadas y plantillas reutilizables | desempeno | admin.md §14.3, §14.4 | media | M | funcionalidad / admin | F2-15 |
| F3-05 | Ciclos de evaluación | Ciclos con tipos (auto, líder, reportes), población y armado automático de pares | desempeno | admin.md §14.2 | media | L | funcionalidad / admin | F3-04 |
| F3-06 | Completar evaluaciones | Lista de ciclos asignados y formulario de evaluación | desempeno | colaborador.md §13 | media | M | funcionalidad / colaborador | F3-05 |
| F3-07 | Encuestas de clima | Lanzamiento a una audiencia, anonimato, ventana y participación | px | colaborador.md §25, admin.md §5.1 | media | L | funcionalidad / ambos | F2-15, F1-61 |
| F3-08 | Resultados de clima por equipo | Tablero del líder con umbral mínimo de respuestas | px | colaborador.md §26 | media | M | funcionalidad / colaborador | F3-07 |
| F3-09 | Banco de preguntas, dimensiones y escalas | ABM en tres pestañas | px | admin.md §5.2 | media | M | funcionalidad / admin | F3-07 |
| F3-10 | Plantillas de clima propias | Plantillas con contenido original y "usar plantilla" | px | admin.md §5.3 | baja | S | funcionalidad / admin | F3-09 |
| F3-11 | Cursos (admin) | Catálogo con categoría, estado, audiencia, lecciones y KPIs | aprendizaje | admin.md §6.1 | media | L | funcionalidad / admin | F2-05 |
| F3-12 | Cursos (colaborador) | Grilla con filtros por estado, progreso y vencimiento | aprendizaje | colaborador.md §18 | media | M | funcionalidad / colaborador | F3-11 |
| F3-13 | Rutas de aprendizaje | Secuencias de cursos con progreso agregado | aprendizaje | colaborador.md §19, admin.md §6.2 | media | M | funcionalidad / ambos | F3-11 |
| F3-14 | Sesiones de capacitación | Sesiones en vivo con convocados, confirmación y asistencia | aprendizaje | colaborador.md §20, admin.md §6.3 | baja | M | funcionalidad / ambos | F3-11 |
| F3-15 | Categorías de cursos y certificados | Categorías jerárquicas y certificado de finalización | aprendizaje | admin.md §6.4 | baja | M | funcionalidad / admin | F3-11 |
| F3-16 | Catálogo de servicios y solicitudes | Catálogo por categorías y solicitudes con estado y borradores | servicios | colaborador.md §6, admin.md §7.1 | media | L | funcionalidad / ambos | F2-15 |
| F3-17 | Agentes y mesas de ayuda | ABM de agentes, grupos y asignación de servicios | servicios | admin.md §7.2 | media | M | funcionalidad / admin | F3-16 |
| F3-18 | Flujos de aprobación | Pasos y aprobadores por servicio | servicios | admin.md §7.3 | media | L | funcionalidad / admin | F3-16 |
| F3-19 | Métricas de servicios | Solicitudes por estado y satisfacción con filtros removibles | servicios | admin.md §7.4 | baja | M | funcionalidad / admin | F3-16 |
| F3-20 | Búsquedas laborales | ATS liviano: puesto, estado, canales y candidatos | empleos | colaborador.md §21 | media | L | funcionalidad / colaborador | — |
| F3-21 | Portal interno de empleos | Búsquedas abiertas, postulación interna y referidos | empleos | colaborador.md §22 | baja | M | funcionalidad / colaborador | F3-20 |
| F3-22 | Terminales kiosk | Terminal por sede, vinculación y fichaje con PIN | asistencia | admin.md §3.3 | media | M | funcionalidad / admin | F2-20 |
| F3-23 | Horas categorizadas y bolsa de horas | Categorías de hora, bolsa y criterio de horas nocturnas | asistencia | admin.md §3.4 | media | M | funcionalidad / admin | F1-19 |
| F3-24 | Borradores para revisar | Permiso de redacción delegada y bandeja de revisión | comunicacion | admin.md §4.5 | media | M | funcionalidad / admin | F1-43 |
| F3-25 | Accesos rápidos | ABM de atajos con orden y bloque en el muro | accesos-rapidos | colaborador.md §1, admin.md §12 | baja | S | funcionalidad / ambos | F1-29 |
| F3-26 | Marketplace | Publicaciones con precio y fotos, reusando el muro | marketplace | colaborador.md §29 | baja | M | funcionalidad / colaborador | F2-06 |
| F3-27 | Tours de novedades por módulo | Modal o coachmark al primer ingreso | shell | colaborador.md §0, admin.md §Shell | baja | S | ui / ambos | F0-14 |
| F3-28 | Export del organigrama | Descarga PNG o PDF | personas | colaborador.md §16 | baja | S | funcionalidad / colaborador | F1-55 |
| F3-29 | Asistente de IA (exploración) | Spike: fuentes (librerías, políticas), proveedor y prompt en tres campos por organización | ia | admin.md §10.1, §10.2 | baja | M | tecnico / ambos | F2-18 |
| F3-30 | Novedades del producto | Página estática de novedades desde un archivo versionado | shell | admin.md §1.1 | baja | S | ui / admin | F0-24 |

Descartados (sin issue): Prode (`admin.md §17`) y el programa de referidos del proveedor (`admin.md §18`).

**Resumen de issues candidatos**: Fase 0 = 24 · Fase 1 = 66 · Fase 2 = 22 · Fase 3 = 30 · **total 142**.

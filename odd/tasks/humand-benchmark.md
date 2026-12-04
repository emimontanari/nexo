# Nexo — Benchmark de Humand: análisis funcional y de UI, pantalla por pantalla

Objective: documentar cada pantalla y funcionalidad de Humand (lado colaborador y lado admin) para reproducir en Nexo su estructura de UI y sus funcionalidades, y derivar de eso issues organizados por mejora.
Branch: `docs/humand-benchmark` (base: main). Capturas crudas: `/private/tmp/humand/{collab,admin}/` (PNG + `batch*.json` con títulos, botones, pestañas, columnas, labels y placeholders por ruta).

## Specs

S1 — Pedido del usuario (verbatim, L2): "Yo lo que quiero es que obtengas análisis funcionalidad por funcionalidad, pantalla por pantalla e imitemos lo máximo posible la UI y las funcionalidades, las documentemos y también una vez todo documentado que empiezas a crear los issues correspondientes a cada mejora para tener una organización. Pero a mí lo que más me importa es la UI y las funcionalidades de la plataforma."

S2 — Alcance (L1/L2): "Más que todo de admin Y colaborador". Lado colaborador: https://app.humand.co. Lado admin: https://admin.humand.co.

S3 — Criterio acordado por el padre (L3): se reproducen arquitectura de información, layout, densidad, componentes y funcionalidades; no se copian logo, nombre, paleta y tipografía de marca, íconos/ilustraciones propias ni textos literales. Los screenshots contienen datos personales de un tenant real y el repo es público: los screenshots NO se commitean (carpeta ignorada por git); en los documentos no van nombres de personas.

S4 — Issues: una vez documentado, un issue de GitHub por mejora (funcionalidad nueva o cambio de UI), agrupados por módulo, con referencia a la sección del documento.

Out of scope: implementar las mejoras; acciones de escritura en Humand (navegación solo lectura).

## Tasks

- T1 | S1-S3 | padre | hecho (ver L4) — Captura: 29 rutas colaborador + 47 rutas admin (screenshot + estructura).
- T2 | S1-S3 | delegado | hecho (ver L5) — Documento del lado colaborador `research/humand/colaborador.md` + screenshots locales ignorados.
- T3 | S1-S3 | delegado | hecho (ver L5) — Documento del lado admin `research/humand/admin.md`.
- T4 | S1-S3 | delegado | hecho (ver L6) — Índice, sistema de UI observado (layout, navegación, componentes, patrones) y gap contra Nexo `research/humand/README.md`.
- T5 | S4 | padre | hecho (ver L8) — Issues por mejora en GitHub.

## Log

L1 — Pedido inicial (2026-12-04, verbatim): "Yo te voy a brindar los accesos a la aplicación que estamos clonando para que vos mediante playwright y si queres browse, para que navegues por toda la aplicación. Yo ahora lo que más quiero es que tomes screenshot de todas las pantallas y que nosotros podamos imitar lo máximo posible la UI de la aplicación y tomar todas las funcionalidades. Más que todo de admin Y colaborador, pero nos centremos en las funcionalidades y en la UI."
L2 — Segundo mensaje (verbatim): "Vos vas a ver dos diferencias. La principal es que https://app.humand.co/feed es del colaborardor y en otra pestana esta https://admin.humand.co/discover-humand es de admin, Yo lo que quiero es que obtengas análisis funcionalidad por funcionalidad, pantalla por pantalla e imitemos lo máximo posible la UI y las funcionalidades, las documentemos y también una vez todo documentado que empiezas a crear los issues correspondientes a cada mejora para tener una organización. Pero a mí lo que más me importa es la UI y las funcionalidades de la plataforma."
L3 — El padre planteó el criterio de S3 (estructura y funcionalidad sí, identidad de marca no; revisar términos de la demo; screenshots fuera del repo público por datos personales). El usuario no lo objetó y siguió con "listo".
L4 — Captura (padre, Browse sobre la sesión del usuario, solo lectura): colaborador 29 rutas (/feed, /groups, /news, /library, /events, /service-portal, /acknowledgements, /shifts, /clock, /time-tracking/collaborators, /vacations, /vacations/manager, /performance, /goals, /people, /org-chart, /files, /courses, /paths, /sessions, /recruiting/offers, /jobs, /employee-lifecycle/onboardings, /employee-lifecycle/tasks, /people-experience/surveys, /people-experience/manager/surveys, /surveys, /documents, /marketplace, /profile/<id>); admin 47 rutas (ver /private/tmp/humand/admin/batch1-4.json). Primera pasada = vistas de listado; los formularios y modales de los módulos clave van en una segunda pasada.
L5 — Documentos commiteados: research/humand/colaborador.md (31 secciones: shell + 30 rutas; Nexo: parcial 12, falta 19) y research/humand/admin.md (shell + 47 rutas; Nexo: parcial 8, falta 39; prioridades 11 alta, 18 media, 5 baja). Screenshots en research/humand/screens/ (ignorado por git; 39 colaborador + 63 admin). Segunda y tercera pasada de captura (deep_*, recapturas con networkidle) integradas. Sin capturar: detalle/alta de usuario en admin, columnas de canjes (tenant sin datos), formulario de envío de reconocimiento, detalles de post/noticia/curso/evento/solicitud. Chequeo padre: sin '@' de emails, sin nombre del tenant ni personas.
L6 — README (d5c5563): sistema de UI observado, propuesta de UI para Nexo (tokens Tailwind, shells, componentes, cambios en layout.rs/app.rs), brechas por 43 módulos y roadmap de 142 issues candidatos (Fase 0: 24, Fase 1: 66, Fase 2: 22, Fase 3: 30). El primer worker se colgó generando una sola escritura gigante; el segundo lo escribió en 9 partes.
L7 — Decisiones del usuario (2026-12-04): issues "Fase 0 + Fase 1 (90) (Recomendado)"; tipografía "Inter autoalojada (Recomendado)"; íconos "Lucide (Recomendado)"; home del colaborador "Muro (como Humand)". Pendientes para más adelante: almacenamiento de archivos (F2-05) y envío de email (F1-59).
L8 — Issues creados (2026-12-04): 90 de 90, #18–#107 (Fase 0: 24 en el milestone "Fase 0 — Sistema de UI y shell"; Fase 1: 66 en "Fase 1 — Paridad de módulos existentes"). Título "[ID] …", cuerpo con alcance, link a la sección del documento (rama docs/humand-benchmark), dependencias con número de issue, prioridad y tamaño; labels fase/modulo/prioridad/tam/tipo/lado. F0-01 = #18, F1-01 = #42. Mapa ID→issue en /tmp/humand-idmap.json (local). PR de la documentación: #108. Fases 2 y 3 quedan en README §4.2 para crearse más adelante.

//! Line icons for Nexo: a small, vendored subset of Lucide rendered as
//! inline SVG by the [`Icon`] component.
//!
//! Source: `lucide-static` v1.87.0 (npm tarball
//! `https://registry.npmjs.org/lucide-static/-/lucide-static-1.87.0.tgz`,
//! integrity `sha512-PqBn/aXv1MQLE18HqRO9iBzaH7nehke0Yu9B1Js/PFv0penav2j7LcyHr7lf30ssB1cNjW13OkuYmFfOwYGj+g==`),
//! <https://lucide.dev>, <https://github.com/lucide-icons/lucide>.
//! License: ISC (some icons derive from Feather, MIT); full text in
//! `src/ui/LUCIDE_LICENSE`.
//!
//! The markup of each icon is the content of `icons/<slug>.svg` in that
//! release, copied verbatim (whitespace collapsed, one element after the
//! other). To add an icon, append a line to the `lucide_icons!` list below
//! with the variant name, the Lucide slug and the inner markup of its SVG.
//! Only icons Nexo uses are vendored: no runtime or build dependency.
//!
//! The leave-type glyphs added for issue #51 (`tree-palm`, `stethoscope`,
//! `baby`, `graduation-cap`, `cake`, `heart`, `plane`) were copied from the
//! icon nodes of `lucide-react` 1.24.0 (same Lucide set and ISC license),
//! the copy available offline; they may differ in minor path details from
//! `lucide-static` 1.87.0. The glyphs of the shift grid (`layout-list`,
//! `repeat`, `calendar-check`, `circle-plus`, `maximize`, and for T5b
//! `ellipsis`, `copy`, `clipboard`, `square-dashed`) were copied from the
//! Lucide sprite of the approved artboards in `design/turnos/`, and the
//! timesheet's `scale` and the approvals' `square-pen` from the one of
//! `design/control-horario/`, and the settings' `palette` and the roles
//! screen's `shield-check`, `lock` and `user-x`, the access links'
//! `link`, `key` and `circle-check`, and the create-user wizard's
//! `eye-off`, from the one of
//! `design/usuarios-roles-ajustes/`, and the reactions' `smile-plus` from the
//! one of `design/muro-interaccion/`, with the same caveat.

use leptos::prelude::*;

/// Declares [`IconName`] together with its Lucide slug and SVG markup, so
/// the variant list, [`IconName::ALL`] and the match arms cannot drift.
macro_rules! lucide_icons {
    ($( $(#[$doc:meta])* $variant:ident => $slug:literal, $body:literal; )*) => {
        /// Name of a vendored Lucide icon.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IconName {
            $( $(#[$doc])* $variant, )*
        }

        impl IconName {
            /// Every vendored icon, in declaration order.
            pub const ALL: &'static [IconName] = &[$( IconName::$variant, )*];

            /// Lucide slug (file name in `lucide-static/icons/`).
            pub const fn slug(self) -> &'static str {
                match self {
                    $( IconName::$variant => $slug, )*
                }
            }

            /// Inner SVG markup (paths and shapes) on a 24×24 viewBox.
            pub const fn body(self) -> &'static str {
                match self {
                    $( IconName::$variant => $body, )*
                }
            }
        }
    };
}

lucide_icons! {
    /// Muro / inicio.
    House => "house", r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#;
    /// Noticias.
    Newspaper => "newspaper", r#"<path d="M15 18h-5"/><path d="M18 14h-8"/><path d="M4 22h16a2 2 0 0 0 2-2V4a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2v16a2 2 0 0 1-4 0v-9a2 2 0 0 1 2-2h2"/><rect width="8" height="4" x="10" y="6" rx="1"/>"#;
    /// Personas, directorio, grupos.
    Users => "users", r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><path d="M16 3.128a4 4 0 0 1 0 7.744"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><circle cx="9" cy="7" r="4"/>"#;
    /// Organigrama.
    Network => "network", r#"<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"/><path d="M12 12V8"/>"#;
    /// Vacaciones, inputs de fecha.
    Calendar => "calendar", r#"<path d="M8 2v3"/><path d="M16 2v3"/><rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18"/>"#;
    /// Calendario de equipo.
    CalendarDays => "calendar-days", r#"<path d="M8 2v3"/><path d="M16 2v3"/><rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18"/><path d="M8 13h.01"/><path d="M12 13h.01"/><path d="M16 13h.01"/><path d="M8 17h.01"/><path d="M12 17h.01"/><path d="M16 17h.01"/>"#;
    /// Turnos, horarios y turnos.
    CalendarClock => "calendar-clock", r#"<path d="M16 2v3"/><path d="M17 15.5v1.7l1 .625"/><path d="M21 8.936V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3.935"/><path d="M3 9h9.873"/><path d="M8 2v3"/><circle cx="17" cy="17" r="5"/>"#;
    /// Asistencia, reloj, fichaje.
    Clock => "clock", r#"<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>"#;
    /// Reconocimientos.
    Award => "award", r#"<path d="m15.477 12.89 1.515 8.526a.5.5 0 0 1-.81.47l-3.58-2.687a1 1 0 0 0-1.197 0l-3.586 2.686a.5.5 0 0 1-.81-.469l1.514-8.526"/><circle cx="12" cy="8" r="6"/>"#;
    /// Canjes.
    Gift => "gift", r#"<path d="M12 7v14"/><path d="M20 11v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8"/><path d="M7.5 7a1 1 0 0 1 0-5A4.8 8 0 0 1 12 7a4.8 8 0 0 1 4.5-5 1 1 0 0 1 0 5"/><rect x="3" y="7" width="18" height="4" rx="1"/>"#;
    /// Ajustes.
    Settings => "settings", r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>"#;
    /// Cerrar sesión.
    LogOut => "log-out", r#"<path d="m16 17 5-5-5-5"/><path d="M21 12H9"/><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>"#;
    /// Marcaje de entrada.
    LogIn => "log-in", r#"<path d="m10 17 5-5-5-5"/><path d="M15 12H3"/><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/>"#;
    /// Arrancar o reanudar el reloj.
    Play => "play", r#"<path d="M6 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L7.5 3.64A1 1 0 0 0 6 4.5z"/>"#;
    /// Pausar la jornada.
    Pause => "pause", r#"<rect x="14" y="4" width="4" height="16" rx="1"/><rect x="6" y="4" width="4" height="16" rx="1"/>"#;
    /// Volver a empezar: reanudar la jornada.
    RotateCcw => "rotate-ccw", r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>"#;
    /// Detener la jornada.
    Square => "square", r#"<rect width="18" height="18" x="3" y="3" rx="2"/>"#;
    /// Trabajo remoto.
    Laptop => "laptop", r#"<path d="M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16"/>"#;
    /// Día de descanso.
    Bed => "bed", r#"<path d="M2 4v16"/><path d="M2 8h18a2 2 0 0 1 2 2v10"/><path d="M2 17h20"/><path d="M6 8v9"/>"#;
    /// Asa para mover un día de la plantilla.
    GripVertical => "grip-vertical", r#"<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>"#;
    /// Buscador.
    Search => "search", r#"<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>"#;
    /// Notificaciones.
    Bell => "bell", r#"<path d="M10.268 21a2 2 0 0 0 3.464 0"/><path d="M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326"/>"#;
    /// Ayuda (Lucide `circle-question-mark`, antes `help-circle`).
    CircleHelp => "circle-question-mark", r#"<circle cx="12" cy="12" r="10"/><path d="M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5"/><path d="M12 17h.01"/>"#;
    /// Hamburguesa (colapsar la sidebar).
    Menu => "menu", r#"<path d="M4 5h16"/><path d="M4 12h16"/><path d="M4 19h16"/>"#;
    /// Navegación / paginación.
    ChevronLeft => "chevron-left", r#"<path d="m15 18-6-6 6-6"/>"#;
    /// Navegación / hub cards.
    ChevronRight => "chevron-right", r#"<path d="m9 18 6-6-6-6"/>"#;
    /// Grupos colapsables, dropdowns.
    ChevronDown => "chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#;
    /// Grupos colapsables abiertos.
    ChevronUp => "chevron-up", r#"<path d="m18 15-6-6-6 6"/>"#;
    /// Kebab (Lucide `ellipsis-vertical`, antes `more-vertical`).
    EllipsisVertical => "ellipsis-vertical", r#"<circle cx="12" cy="12" r="1"/><circle cx="12" cy="5" r="1"/><circle cx="12" cy="19" r="1"/>"#;
    /// Alta / nuevo.
    Plus => "plus", r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#;
    /// Cerrar (drawer, chip removible).
    X => "x", r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#;
    /// Confirmar, chip seleccionado.
    Check => "check", r#"<path d="M20 6 9 17l-5-5"/>"#;
    /// Filtros (Lucide `funnel`, antes `filter`).
    Funnel => "funnel", r#"<path d="M10 20a1 1 0 0 0 .553.895l2 1A1 1 0 0 0 14 21v-7a2 2 0 0 1 .517-1.341L21.74 4.67A1 1 0 0 0 21 3H3a1 1 0 0 0-.742 1.67l7.225 7.989A2 2 0 0 1 10 14z"/>"#;
    /// Exportar / descargar.
    Download => "download", r#"<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>"#;
    /// Reportes ("Generar reportes").
    FileText => "file-text", r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>"#;
    /// Importar / subir.
    Upload => "upload", r#"<path d="M12 3v12"/><path d="m17 8-5-5-5 5"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>"#;
    /// Editar.
    Pencil => "pencil", r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>"#;
    /// Eliminar (Lucide `trash-2`).
    Trash => "trash-2", r#"<path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#;
    /// Ver detalle.
    Eye => "eye", r#"<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/>"#;
    /// Mi perfil.
    User => "user", r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>"#;
    /// Invitar personas.
    UserPlus => "user-plus", r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><line x1="19" x2="19" y1="8" y2="14"/><line x1="22" x2="16" y1="11" y2="11"/>"#;
    /// Organización / empresa (Lucide `building-2`).
    Building => "building-2", r#"<path d="M10 12h4"/><path d="M10 8h4"/><path d="M14 21v-3a2 2 0 0 0-4 0v3"/><path d="M6 10H4a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-2"/><path d="M6 21V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v16"/>"#;
    /// Áreas y puestos.
    Briefcase => "briefcase", r#"<path d="M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16"/><rect width="20" height="14" x="2" y="6" rx="2"/>"#;
    /// Sedes.
    MapPin => "map-pin", r#"<path d="M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0"/><circle cx="12" cy="10" r="3"/>"#;
    /// Roles, seguridad, consola admin.
    Shield => "shield", r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>"#;
    /// Listados.
    List => "list", r#"<path d="M3 5h.01"/><path d="M3 12h.01"/><path d="M3 19h.01"/><path d="M8 5h13"/><path d="M8 12h13"/><path d="M8 19h13"/>"#;
    /// Estadísticas.
    ChartColumn => "chart-column", r#"<path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="M18 17V9"/><path d="M13 17V5"/><path d="M8 17v-3"/>"#;
    /// Módulos.
    LayoutGrid => "layout-grid", r#"<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>"#;
    /// Ayuda contextual.
    Info => "info", r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#;
    /// Advertencias, estados de error.
    TriangleAlert => "triangle-alert", r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>"#;
    /// Incidencias de asistencia.
    CircleAlert => "circle-alert", r#"<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>"#;
    /// Volver (pantalla completa).
    ArrowLeft => "arrow-left", r#"<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>"#;
    /// Rangos de fechas ("1 mar 2027 → 9 mar 2027").
    ArrowRight => "arrow-right", r#"<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>"#;
    /// Orden por columna.
    ArrowUpDown => "arrow-up-down", r#"<path d="m21 16-4 4-4-4"/><path d="M17 20V4"/><path d="m3 8 4-4 4 4"/><path d="M7 4v16"/>"#;
    /// Reacción "Me gusta".
    ThumbsUp => "thumbs-up", r#"<path d="M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88"/><path d="M7 10v12"/>"#;
    /// Comunicados importantes.
    Megaphone => "megaphone", r#"<path d="M11 6a13 13 0 0 0 8.4-2.8A1 1 0 0 1 21 4v12a1 1 0 0 1-1.6.8A13 13 0 0 0 11 14H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z"/><path d="M6 14a12 12 0 0 0 2.4 7.2 2 2 0 0 0 3.2-2.4A8 8 0 0 1 10 14"/><path d="M8 6v8"/>"#;
    /// Publicaciones fijadas.
    Pin => "pin", r#"<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#;
    /// Desfijar una publicación.
    PinOff => "pin-off", r#"<path d="M12 17v5"/><path d="M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"/><path d="m2 2 20 20"/><path d="M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"/>"#;
    /// Elegir una reacción.
    SmilePlus => "smile-plus", r#"<path d="M22 11v1a10 10 0 1 1-9-10"/><path d="M8 14s1.5 2 4 2 4-2 4-2"/><path d="M9 9h.01"/><path d="M15 9h.01"/><path d="M16 5h6"/><path d="M19 2v6"/>"#;
    /// Tipo de licencia: vacaciones (Lucide `tree-palm`, antes `palmtree`).
    TreePalm => "tree-palm", r#"<path d="M13 8c0-2.76-2.46-5-5.5-5S2 5.24 2 8h2l1-1 1 1h4"/><path d="M13 7.14A5.82 5.82 0 0 1 16.5 6c3.04 0 5.5 2.24 5.5 5h-3l-1-1-1 1h-3"/><path d="M5.89 9.71c-2.15 2.15-2.3 5.47-.35 7.43l4.24-4.25.7-.7.71-.71 2.12-2.12c-1.95-1.96-5.27-1.8-7.42.35"/><path d="M11 15.5c.5 2.5-.17 4.5-1 6.5h4c2-5.5-.5-12-1-14"/>"#;
    /// Tipo de licencia: enfermedad.
    Stethoscope => "stethoscope", r#"<path d="M11 2v2"/><path d="M5 2v2"/><path d="M5 3H4a2 2 0 0 0-2 2v4a6 6 0 0 0 12 0V5a2 2 0 0 0-2-2h-1"/><path d="M8 15a6 6 0 0 0 12 0v-3"/><circle cx="20" cy="10" r="2"/>"#;
    /// Tipo de licencia: maternidad / paternidad.
    Baby => "baby", r#"<path d="M10 16c.5.3 1.2.5 2 .5s1.5-.2 2-.5"/><path d="M15 12h.01"/><path d="M19.38 6.813A9 9 0 0 1 20.8 10.2a2 2 0 0 1 0 3.6 9 9 0 0 1-17.6 0 2 2 0 0 1 0-3.6A9 9 0 0 1 12 3c2 0 3.5 1.1 3.5 2.5s-.9 2.5-2 2.5c-.8 0-1.5-.4-1.5-1"/><path d="M9 12h.01"/>"#;
    /// Tipo de licencia: examen / estudio.
    GraduationCap => "graduation-cap", r#"<path d="M21.42 10.922a1 1 0 0 0-.019-1.838L12.83 5.18a2 2 0 0 0-1.66 0L2.6 9.08a1 1 0 0 0 0 1.832l8.57 3.908a2 2 0 0 0 1.66 0z"/><path d="M22 10v6"/><path d="M6 12.5V16a6 3 0 0 0 12 0v-3.5"/>"#;
    /// Tipo de licencia: cumpleaños.
    Cake => "cake", r#"<path d="M20 21v-8a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8"/><path d="M4 16s.5-1 2-1 2.5 2 4 2 2.5-2 4-2 2.5 2 4 2 2-1 2-1"/><path d="M2 21h20"/><path d="M7 8v3"/><path d="M12 8v3"/><path d="M17 8v3"/><path d="M7 4h.01"/><path d="M12 4h.01"/><path d="M17 4h.01"/>"#;
    /// Tipo de licencia: casamiento / familiar.
    Heart => "heart", r#"<path d="M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5"/>"#;
    /// Tipo de licencia: viaje.
    Plane => "plane", r#"<path d="M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2z"/>"#;
    /// Turno de la grilla: su nombre.
    LayoutList => "layout-list", r#"<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/><path d="M14 4h7"/><path d="M14 9h7"/><path d="M14 15h7"/><path d="M14 20h7"/>"#;
    /// Turno que se repite.
    Repeat => "repeat", r#"<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>"#;
    /// Publicar un turno.
    CalendarCheck => "calendar-check", r#"<path d="M8 2v4"/><path d="M16 2v4"/><rect width="18" height="18" x="3" y="4" rx="2"/><path d="M3 10h18"/><path d="m9 16 2 2 4-4"/>"#;
    /// Asignar (menú de la grilla de turnos).
    CirclePlus => "circle-plus", r#"<circle cx="12" cy="12" r="10"/><path d="M8 12h8"/><path d="M12 8v8"/>"#;
    /// Pantalla completa.
    Maximize => "maximize", r#"<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>"#;
    /// "Más acciones" of the shift grid's toolbar.
    Ellipsis => "ellipsis", r#"<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>"#;
    /// "Copiar" a day of the shift grid.
    Copy => "copy", r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#;
    /// "Pegar" what was copied.
    Clipboard => "clipboard", r#"<rect width="8" height="4" x="8" y="2" rx="1" ry="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#;
    /// "Seleccionar todo" the cells of the shift grid.
    SquareDashed => "square-dashed", r#"<path d="M5 3a2 2 0 0 0-2 2"/><path d="M19 3a2 2 0 0 1 2 2"/><path d="M21 19a2 2 0 0 1-2 2"/><path d="M5 21a2 2 0 0 1-2-2"/><path d="M9 3h1"/><path d="M9 21h1"/><path d="M14 3h1"/><path d="M14 21h1"/><path d="M3 9v1"/><path d="M21 9v1"/><path d="M3 14v1"/><path d="M21 14v1"/>"#;
    /// Balance de la hoja de marcaje.
    Scale => "scale", r#"<path d="m16 16 3-8 3 8c-.87.65-1.92 1-3 1s-2.13-.35-3-1Z"/><path d="m2 16 3-8 3 8c-.87.65-1.92 1-3 1s-2.13-.35-3-1Z"/><path d="M7 21h10"/><path d="M12 3v18"/><path d="M3 7h2c2 0 5-1 7-2 2 1 5 2 7 2h2"/>"#;
    /// Tipo "Corrección de marcaje" de las aprobaciones del control horario.
    SquarePen => "square-pen", r#"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"/>"#;
    /// "Personalizado" among the colours of the organization (Ajustes).
    Palette => "palette", r#"<path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z"/><circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/>"#;
    /// "Roles y permisos" of the console (`design/usuarios-roles-ajustes/`).
    ShieldCheck => "shield-check", r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>"#;
    /// What cannot be changed: a system role's name, Administrador's permissions.
    Lock => "lock", r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>"#;
    /// "Invitar usuario" and "Generar enlace" (access links, T10b).
    Link => "link", r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#;
    /// "Restablecer contraseña".
    Key => "key", r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/><circle cx="16.5" cy="7.5" r=".5" fill="currentColor"/>"#;
    /// "Ocultar la contraseña" (the create-user wizard, T10c).
    EyeOff => "eye-off", r#"<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/>"#;
    /// "Listo: … quedó invitada".
    CircleCheck => "circle-check", r#"<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>"#;
    /// "Quitar" an administrator.
    UserX => "user-x", r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><line x1="17" x2="22" y1="8" y2="13"/><line x1="22" x2="17" y1="8" y2="13"/>"#;
    /// "Escribirle un email" (the public profile, T3 of `personas`).
    Mail => "mail", r#"<rect width="20" height="16" x="2" y="4" rx="2"/><path d="m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7"/>"#;
    /// "Ir al perfil" of a card of the organigrama (T4 of `personas`).
    ArrowUpRight => "arrow-up-right", r#"<path d="M7 7h10v10"/><path d="M7 17 17 7"/>"#;
    /// "Alejar" of the organigrama (T5 of `personas`).
    Minus => "minus", r#"<path d="M5 12h14"/>"#;
    /// "Ver todo el organigrama".
    Scan => "scan", r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/><path d="M17 3h2a2 2 0 0 1 2 2v2"/><path d="M21 17v2a2 2 0 0 1-2 2h-2"/><path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#;
    /// "Ir a mí".
    CircleUser => "circle-user", r#"<circle cx="12" cy="12" r="10"/><circle cx="12" cy="10" r="3"/><path d="M7 20.662V19a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v1.662"/>"#;
}

/// Inline SVG icon.
///
/// Decorative by default (`aria-hidden="true"`). Pass `title` to give it an
/// accessible name: it then renders `role="img"` and a `<title>` child.
#[component]
pub fn Icon(
    /// Which icon to draw.
    name: IconName,
    /// Width and height in px.
    #[prop(default = 20)]
    size: u32,
    /// Extra classes for the `<svg>` (color comes from `currentColor`).
    #[prop(optional, into)]
    class: Option<String>,
    /// Accessible label; when absent or blank the icon is decorative.
    #[prop(optional, into)]
    title: Option<String>,
) -> impl IntoView {
    let title = title.filter(|t| !t.trim().is_empty());
    let labelled = title.is_some();
    view! {
        <svg
            xmlns="http://www.w3.org/2000/svg"
            width=size
            height=size
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
            class=class
            data-icon=name.slug()
            aria-hidden=(!labelled).then_some("true")
            role=labelled.then_some("img")
        >
            {title.map(|t| view! { <title>{t}</title> })}
            // Trusted, compile-time Lucide markup (see module docs).
            <g inner_html=name.body()></g>
        </svg>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(view: impl IntoView) -> String {
        view.into_view().to_html()
    }

    #[test]
    fn decorative_icon_renders_lucide_svg_attributes() {
        let html = render(view! { <Icon name=IconName::Bell/> });

        assert!(html.starts_with("<svg"), "{html}");
        for attr in [
            r#"xmlns="http://www.w3.org/2000/svg""#,
            r#"width="20""#,
            r#"height="20""#,
            r#"viewBox="0 0 24 24""#,
            r#"fill="none""#,
            r#"stroke="currentColor""#,
            r#"stroke-width="2""#,
            r#"stroke-linecap="round""#,
            r#"stroke-linejoin="round""#,
            r#"aria-hidden="true""#,
        ] {
            assert!(html.contains(attr), "missing {attr} in {html}");
        }
        assert!(!html.contains("role="), "{html}");
        assert!(!html.contains("<title"), "{html}");
        assert!(html.contains(IconName::Bell.body()), "{html}");
        assert!(html.trim_end().ends_with("</svg>"), "{html}");
    }

    #[test]
    fn size_and_class_are_applied() {
        let html =
            render(view! { <Icon name=IconName::Search size=16 class="text-blue-600 shrink-0"/> });

        assert!(html.contains(r#"width="16""#), "{html}");
        assert!(html.contains(r#"height="16""#), "{html}");
        assert!(html.contains(r#"class="text-blue-600 shrink-0""#), "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
    }

    #[test]
    fn labelled_icon_has_role_img_and_title() {
        let html = render(view! { <Icon name=IconName::Bell title="Notificaciones"/> });

        assert!(html.contains(r#"role="img""#), "{html}");
        assert!(!html.contains("aria-hidden"), "{html}");
        let title = html
            .find("<title>Notificaciones</title>")
            .unwrap_or_else(|| panic!("missing <title> in {html}"));
        let shapes = html
            .find(IconName::Bell.body())
            .unwrap_or_else(|| panic!("missing shapes in {html}"));
        assert!(title < shapes, "<title> must be the first child: {html}");
    }

    #[test]
    fn title_text_is_escaped() {
        let html = render(view! { <Icon name=IconName::Info title="A & <b>"/> });

        assert!(html.contains("<title>A &amp; &lt;b&gt;</title>"), "{html}");
    }

    #[test]
    fn blank_title_keeps_icon_decorative() {
        let html = render(view! { <Icon name=IconName::Info title="  "/> });

        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
        assert!(!html.contains("role="), "{html}");
        assert!(!html.contains("<title"), "{html}");
    }

    #[test]
    fn every_icon_renders_non_empty_shapes() {
        assert_eq!(IconName::ALL.len(), 90);
        assert!(IconName::ALL.contains(&IconName::ArrowRight));
        assert_eq!(IconName::ArrowRight.slug(), "arrow-right");
        let mut slugs = std::collections::HashSet::new();
        for &name in IconName::ALL {
            assert!(slugs.insert(name.slug()), "duplicate slug {}", name.slug());
            let body = name.body();
            assert!(
                [
                    "<path ",
                    "<circle ",
                    "<rect ",
                    "<line ",
                    "<polyline ",
                    "<ellipse "
                ]
                .iter()
                .any(|shape| body.starts_with(shape)),
                "{name:?} has no shape data: {body:?}"
            );
            assert!(body.ends_with("/>"), "{name:?}: {body:?}");
            let html = render(view! { <Icon name=name/> });
            assert!(html.contains(body), "{name:?} not rendered: {html}");
        }
    }
}

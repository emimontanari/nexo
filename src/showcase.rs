//! Internal component page (F0-18, issue #35): every component of
//! [`crate::ui`] with its main states, for visual review.
//!
//! - Route: `/panel/componentes`, a child of the `/panel` parent route
//!   (anonymous → `/acceso`, like every panel page). It is not in the
//!   navigation: it is reached by URL.
//! - Admin only, enforced on the server like the Legajos page: the page
//!   renders through [`components_access`], a server function guarded by
//!   `consola.ingresar` (only Administrador holds it). A leader or employee gets the same
//!   notice Legajos shows ("No tenés permisos para esta acción.") and none
//!   of the catalog is rendered.
//! - Static demo data only: no other server calls.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::{Datelike, NaiveDate, Weekday};
use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

use crate::ui::{
    use_active_tab, Align, AppliedFilter, Avatar, AvatarItem, AvatarSize, AvatarStack,
    BulkActionBar, Button, ButtonSize, ButtonVariant, CalendarCell, CalendarGrid, CalendarPerson,
    Card, CardActions, Chip, Column, DataTable, DateField, DeltaTone, Drawer, DrawerFooter,
    DrawerSection, DrawerSubmit, EmptyState, FilterBar, FullScreenForm, HubCard, Icon, IconButton,
    IconName, InputKind, KebabMenu, LegendItem, LoadMoreFooter, MenuItem, PageActions, PageHeader,
    Pagination, PersonCell, Presence, RadioCardGroup, RadioCardOption, RowActions, SearchInput,
    SelectField, SelectOption, Selection, Skeleton, SkeletonKind, SortDirection, SortState,
    SplitButton, StatCard, StatusPill, StatusTone, Stepper, Tab, Tabs, TextAreaField, TextField,
    Toggle,
};

/// Admin-only gate of the component page (`consola.ingresar`): `Ok` for
/// an admin, the guard's refusal otherwise (same message as Legajos).
#[server]
pub async fn components_access() -> Result<(), ServerFnError> {
    use crate::permissions::{ssr::require, Permission};

    require(Permission::Console).await.map(|_| ())
}

/// `/panel/componentes`: the catalog for admins, the Legajos-style denied
/// notice for everyone else.
#[component]
pub fn ComponentsPage() -> impl IntoView {
    view! {
        <Await future=components_access() let:access>
            {match access {
                Ok(()) => view! { <Showcase/> }.into_any(),
                Err(e) => view! {
                    <div class="max-w-6xl mx-auto">
                        <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                            {crate::attendance::clock::refusal_text(e)}
                        </p>
                    </div>
                }
                .into_any(),
            }}
        </Await>
    }
}

/// Anchor id and heading of one section.
type Anchor = (&'static str, &'static str);

const TOKENS: Anchor = ("tokens", "Tokens de diseño");
const ICONOS: Anchor = ("iconos", "Íconos");
const BOTONES: Anchor = ("botones", "Botones");
const MENUS: Anchor = ("menus", "Menús");
const TARJETAS: Anchor = ("tarjetas", "Tarjetas, estados y chips");
const AVATARES: Anchor = ("avatares", "Avatares");
const FORMULARIOS: Anchor = ("formularios", "Controles de formulario");
const ENCABEZADO: Anchor = ("encabezado", "Encabezado y pestañas");
const BUSQUEDA: Anchor = ("busqueda", "Búsqueda y filtros");
const VACIOS: Anchor = ("vacios", "Estados vacíos y de carga");
const INDICADORES: Anchor = ("indicadores", "Indicadores y accesos");
const TABLA: Anchor = ("tabla", "Tabla de datos");
const PIE: Anchor = ("pie-de-listado", "Pie de listado");
const DRAWER: Anchor = ("drawer", "Drawer");
const PANTALLA: Anchor = ("pantalla-completa", "Pantalla completa con pasos");
const CALENDARIO: Anchor = ("calendario", "Calendario");

/// The page index, in page order.
const INDEX: [Anchor; 16] = [
    TOKENS,
    ICONOS,
    BOTONES,
    MENUS,
    TARJETAS,
    AVATARES,
    FORMULARIOS,
    ENCABEZADO,
    BUSQUEDA,
    VACIOS,
    INDICADORES,
    TABLA,
    PIE,
    DRAWER,
    PANTALLA,
    CALENDARIO,
];

#[component]
fn Showcase() -> impl IntoView {
    let index = INDEX
        .iter()
        .map(|&(id, title)| {
            view! {
                <li>
                    <a
                        href=format!("#{id}")
                        class="inline-flex rounded-pill border border-line bg-surface px-3 py-1 text-sm text-ink-muted hover:border-brand-600 hover:text-brand-700"
                    >
                        {title}
                    </a>
                </li>
            }
        })
        .collect_view();
    view! {
        <div data-showcase="" class="mx-auto flex max-w-6xl flex-col gap-8">
            <PageHeader
                title="Componentes"
                subtitle="Catálogo interno del sistema de UI de Nexo con sus estados principales. Solo administradores; todos los datos son de ejemplo."
            />
            <nav aria-label="Secciones del catálogo">
                <ul class="flex flex-wrap gap-2">{index}</ul>
            </nav>
            <TokensSection/>
            <IconsSection/>
            <ButtonsSection/>
            <MenusSection/>
            <CardsSection/>
            <AvatarsSection/>
            <FormsSection/>
            <HeaderSection/>
            <SearchSection/>
            <EmptySection/>
            <StatsSection/>
            <TableSection/>
            <FooterSection/>
            <DrawerDemo/>
            <FullScreenDemo/>
            <CalendarSection/>
        </div>
    }
}

/// One catalog section: anchor, `<h2>` and an optional intro line.
#[component]
fn Section(
    anchor: Anchor,
    #[prop(optional)] intro: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    let (id, title) = anchor;
    let heading = format!("{id}-titulo");
    let labelledby = heading.clone();
    view! {
        <section
            id=id
            aria-labelledby=labelledby
            class="flex scroll-mt-6 flex-col gap-5 rounded-card border border-line bg-surface p-6 shadow-card"
        >
            <h2 id=heading class="text-xl font-semibold text-ink">{title}</h2>
            {intro.map(|intro| view! { <p class="-mt-3 text-sm text-ink-muted">{intro}</p> })}
            {children()}
        </section>
    }
}

/// A labelled group of examples inside a section.
#[component]
fn Demo(title: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="flex flex-col gap-3">
            <h3 class="text-sm font-semibold text-ink-muted">{title}</h3>
            {children()}
        </div>
    }
}

/// Polite live line that echoes the last demo interaction.
#[component]
fn Echo(message: RwSignal<String>) -> impl IntoView {
    view! {
        <p role="status" aria-live="polite" class="min-h-5 text-sm text-ink-muted">
            {move || message.get()}
        </p>
    }
}

const ROW: &str = "flex flex-wrap items-center gap-3";

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

/// Color tokens by role: (Tailwind class, token name). The classes are
/// literal so Tailwind generates them.
const COLOR_GROUPS: [(&str, &[(&str, &str)]); 6] = [
    (
        "Superficies",
        &[
            ("bg-canvas", "canvas"),
            ("bg-surface", "surface"),
            ("bg-surface-muted", "surface-muted"),
        ],
    ),
    (
        "Bordes",
        &[("bg-line", "line"), ("bg-line-strong", "line-strong")],
    ),
    (
        "Texto",
        &[
            ("bg-ink", "ink"),
            ("bg-ink-muted", "ink-muted"),
            ("bg-ink-subtle", "ink-subtle"),
        ],
    ),
    (
        "Marca",
        &[
            ("bg-brand-50", "brand-50"),
            ("bg-brand-100", "brand-100"),
            ("bg-brand-600", "brand-600"),
            ("bg-brand-700", "brand-700"),
            ("bg-on-brand", "on-brand"),
        ],
    ),
    (
        "Estados",
        &[
            ("bg-success", "success"),
            ("bg-success-subtle", "success-subtle"),
            ("bg-success-fg", "success-fg"),
            ("bg-warning", "warning"),
            ("bg-warning-subtle", "warning-subtle"),
            ("bg-warning-fg", "warning-fg"),
            ("bg-danger", "danger"),
            ("bg-danger-subtle", "danger-subtle"),
            ("bg-danger-fg", "danger-fg"),
            ("bg-info", "info"),
            ("bg-info-subtle", "info-subtle"),
            ("bg-info-fg", "info-fg"),
            ("bg-neutral", "neutral"),
            ("bg-neutral-subtle", "neutral-subtle"),
            ("bg-neutral-fg", "neutral-fg"),
            ("bg-done", "done"),
            ("bg-done-subtle", "done-subtle"),
            ("bg-done-fg", "done-fg"),
        ],
    ),
    (
        "Barras laterales",
        &[
            ("bg-sidebar-collab", "sidebar-collab"),
            ("bg-sidebar-collab-active", "sidebar-collab-active"),
            ("bg-sidebar-collab-ink", "sidebar-collab-ink"),
            ("bg-sidebar-collab-ink-active", "sidebar-collab-ink-active"),
            ("bg-sidebar-admin", "sidebar-admin"),
            ("bg-sidebar-admin-active", "sidebar-admin-active"),
            ("bg-sidebar-admin-ink", "sidebar-admin-ink"),
            ("bg-sidebar-admin-ink-muted", "sidebar-admin-ink-muted"),
        ],
    ),
];

const RADII: [(&str, &str); 3] = [
    ("rounded-control", "radius-control · 0.5rem"),
    ("rounded-card", "radius-card · 1rem"),
    ("rounded-pill", "radius-pill"),
];

const SHADOWS: [(&str, &str); 2] = [
    ("shadow-card", "shadow-card"),
    ("shadow-overlay", "shadow-overlay"),
];

const TYPE_SCALE: [(&str, &str); 7] = [
    ("text-xs", "xs · 12 px"),
    ("text-sm", "sm · 14 px"),
    ("text-base", "base · 16 px"),
    ("text-lg", "lg · 18 px"),
    ("text-xl", "xl · 20 px"),
    ("text-2xl", "2xl · 24 px"),
    ("text-3xl", "3xl · 30 px"),
];

#[component]
fn TokensSection() -> impl IntoView {
    let colors = COLOR_GROUPS
        .iter()
        .map(|&(group, swatches)| {
            let swatches = swatches
                .iter()
                .map(|&(class, name)| {
                    view! {
                        <li class="flex flex-col gap-1">
                            <span class=format!(
                                "block h-12 rounded-control border border-line {class}",
                            )></span>
                            <code class="text-xs text-ink-muted">{format!("--color-{name}")}</code>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <Demo title=group>
                    <ul class="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">{swatches}</ul>
                </Demo>
            }
        })
        .collect_view();
    let radii = RADII
        .iter()
        .map(|&(class, name)| {
            view! {
                <li class="flex flex-col items-start gap-2">
                    <span class=format!(
                        "block h-16 w-28 border border-line-strong bg-surface-muted {class}",
                    )></span>
                    <code class="text-xs text-ink-muted">{name}</code>
                </li>
            }
        })
        .collect_view();
    let shadows = SHADOWS
        .iter()
        .map(|&(class, name)| {
            view! {
                <li class="flex flex-col items-start gap-2">
                    <span class=format!("block h-16 w-36 rounded-card bg-surface {class}")></span>
                    <code class="text-xs text-ink-muted">{name}</code>
                </li>
            }
        })
        .collect_view();
    let type_scale = TYPE_SCALE
        .iter()
        .map(|&(class, name)| {
            view! {
                <li class="flex items-baseline gap-4">
                    <code class="w-28 shrink-0 text-xs text-ink-muted">{name}</code>
                    <span class=format!("text-ink {class}")>"Personas, equipos y novedades"</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <Section
            anchor=TOKENS
            intro="Colores por rol, radios, sombras y escala tipográfica (Inter) de style/tailwind.css."
        >
            {colors}
            <Demo title="Radios">
                <ul class=ROW>{radii}</ul>
            </Demo>
            <Demo title="Sombras">
                <ul class="flex flex-wrap gap-6 bg-canvas p-4 rounded-card">{shadows}</ul>
            </Demo>
            <Demo title="Escala tipográfica">
                <ul class="flex flex-col gap-2">{type_scale}</ul>
            </Demo>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Icons
// ---------------------------------------------------------------------------

#[component]
fn IconsSection() -> impl IntoView {
    let icons = IconName::ALL
        .iter()
        .map(|&name| {
            view! {
                <li class="flex flex-col items-center gap-2 rounded-control border border-line p-3 text-ink">
                    <Icon name=name size=24/>
                    <code class="text-xs text-ink-muted">{name.slug()}</code>
                </li>
            }
        })
        .collect_view();
    let intro = format!(
        "Los {} íconos Lucide disponibles, con su nombre (slug).",
        IconName::ALL.len()
    );
    view! {
        <Section anchor=ICONOS>
            <p class="-mt-3 text-sm text-ink-muted">{intro}</p>
            <ul class="grid grid-cols-2 gap-3 sm:grid-cols-4 lg:grid-cols-6">{icons}</ul>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

const VARIANTS: [(ButtonVariant, &str); 4] = [
    (ButtonVariant::Primary, "Primario"),
    (ButtonVariant::Outline, "Contorno"),
    (ButtonVariant::Text, "Texto"),
    (ButtonVariant::Danger, "Peligro"),
];

const SIZES: [(ButtonSize, &str); 3] = [
    (ButtonSize::Sm, "Chico"),
    (ButtonSize::Md, "Mediano"),
    (ButtonSize::Lg, "Grande"),
];

#[component]
fn ButtonsSection() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let variants = move |disabled: bool| {
        VARIANTS
            .iter()
            .map(|&(variant, label)| {
                view! {
                    <Button
                        variant=variant
                        disabled=disabled
                        on:click=move |_| echo.set(format!("Botón {label}"))
                    >
                        {label}
                    </Button>
                }
            })
            .collect_view()
    };
    let sizes = SIZES
        .iter()
        .map(|&(size, label)| view! { <Button size=size>{label}</Button> })
        .collect_view();
    let icon_variants = VARIANTS
        .iter()
        .map(|&(variant, label)| {
            view! {
                <IconButton
                    icon=IconName::Pencil
                    label=format!("Editar ({label})")
                    variant=variant
                    on:click=move |_| echo.set(format!("Ícono {label}"))
                />
            }
        })
        .collect_view();
    let icon_sizes = SIZES
        .iter()
        .map(|&(size, label)| {
            view! { <IconButton icon=IconName::Settings label=format!("Ajustes ({label})") size=size/> }
        })
        .collect_view();
    view! {
        <Section anchor=BOTONES intro="Button e IconButton: variantes, tamaños, deshabilitado, con ícono y como enlace.">
            <Demo title="Variantes">
                <div class=ROW>{variants(false)}</div>
            </Demo>
            <Demo title="Deshabilitados">
                <div class=ROW>{variants(true)}</div>
            </Demo>
            <Demo title="Tamaños">
                <div class=ROW>{sizes}</div>
            </Demo>
            <Demo title="Con ícono">
                <div class=ROW>
                    <Button icon=IconName::Plus>"Nueva persona"</Button>
                    <Button variant=ButtonVariant::Outline icon=IconName::Download>"Exportar"</Button>
                    <Button variant=ButtonVariant::Text icon=IconName::Funnel>"Filtrar"</Button>
                    <Button variant=ButtonVariant::Danger icon=IconName::Trash>"Eliminar"</Button>
                </div>
            </Demo>
            <Demo title="Como enlace">
                <div class=ROW>
                    <Button href="#iconos" variant=ButtonVariant::Outline icon=IconName::LayoutGrid>
                        "Ver íconos"
                    </Button>
                    <Button href="#tokens" variant=ButtonVariant::Text>"Volver a los tokens"</Button>
                </div>
            </Demo>
            <Demo title="Botones de ícono">
                <div class=ROW>
                    {icon_variants}
                    {icon_sizes}
                    <IconButton icon=IconName::Trash label="Eliminar (deshabilitado)" disabled=true/>
                    <IconButton icon=IconName::ArrowLeft label="Volver a los botones" href="#botones"/>
                </div>
            </Demo>
            <Echo message=echo/>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Menus
// ---------------------------------------------------------------------------

fn alta_items() -> Vec<MenuItem> {
    vec![
        MenuItem::new("individual", "Alta individual").with_icon(IconName::UserPlus),
        MenuItem::new("planilla", "Importar desde planilla").with_icon(IconName::Upload),
        MenuItem::new("modelo", "Descargar modelo")
            .with_icon(IconName::Download)
            .disabled(),
    ]
}

fn row_items() -> Vec<MenuItem> {
    vec![
        MenuItem::new("ver", "Ver detalle").with_icon(IconName::Eye),
        MenuItem::new("editar", "Editar").with_icon(IconName::Pencil),
        MenuItem::new("archivar", "Archivar").disabled(),
        MenuItem::new("eliminar", "Eliminar")
            .with_icon(IconName::Trash)
            .danger(),
    ]
}

#[component]
fn MenusSection() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let chosen = move |key: String| echo.set(format!("Opción elegida: {key}"));
    view! {
        <Section anchor=MENUS intro="SplitButton y KebabMenu, con ítems con ícono, deshabilitados y destructivos.">
            <Demo title="SplitButton">
                <div class=ROW>
                    <SplitButton
                        items=alta_items()
                        icon=IconName::Plus
                        on_click=move |()| echo.set("Acción principal: Nueva persona".to_owned())
                        on_select=chosen
                        id="demo-split"
                    >
                        "Nueva persona"
                    </SplitButton>
                    <SplitButton
                        items=alta_items()
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        on_select=chosen
                        id="demo-split-chico"
                    >
                        "Agregar"
                    </SplitButton>
                    <SplitButton items=alta_items() disabled=true on_select=chosen id="demo-split-off">
                        "Deshabilitado"
                    </SplitButton>
                </div>
            </Demo>
            <Demo title="KebabMenu">
                <div class=ROW>
                    <KebabMenu items=row_items() on_select=chosen id="demo-kebab"/>
                    <KebabMenu
                        items=row_items()
                        size=ButtonSize::Sm
                        label="Acciones de la fila"
                        on_select=chosen
                        id="demo-kebab-chico"
                    />
                </div>
            </Demo>
            <Echo message=echo/>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Cards, pills and chips
// ---------------------------------------------------------------------------

const TONES: [(StatusTone, &str); 6] = [
    (StatusTone::Success, "Aprobada"),
    (StatusTone::Warning, "Pendiente"),
    (StatusTone::Danger, "Rechazada"),
    (StatusTone::Info, "En revisión"),
    (StatusTone::Neutral, "Borrador"),
    (StatusTone::Done, "Finalizada"),
];

#[component]
fn CardsSection() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let todas = RwSignal::new(true);
    let pendientes = RwSignal::new(false);
    let area_visible = RwSignal::new(true);
    let pills = TONES
        .iter()
        .map(|&(tone, label)| view! { <StatusPill tone=tone>{label}</StatusPill> })
        .collect_view();
    view! {
        <Section anchor=TARJETAS intro="Card (con título, acciones y sin relleno), StatusPill en todos sus tonos y Chip.">
            <Demo title="Card">
                <div class="grid gap-4 bg-canvas p-4 rounded-card md:grid-cols-3">
                    <Card title="Solicitudes del equipo">
                        <CardActions slot>
                            <KebabMenu
                                items=row_items()
                                size=ButtonSize::Sm
                                on_select=move |key: String| echo.set(format!("Tarjeta: {key}"))
                                id="demo-card-kebab"
                            />
                        </CardActions>
                        <p class="text-sm text-ink-muted">"Tres solicitudes esperan tu aprobación."</p>
                    </Card>
                    <Card>
                        <p class="text-sm text-ink-muted">"Tarjeta sin título ni acciones."</p>
                    </Card>
                    <Card title="Sin relleno" flush=true>
                        <ul class="divide-y divide-line text-sm">
                            <li class="px-5 py-3">"Primera fila"</li>
                            <li class="px-5 py-3">"Segunda fila"</li>
                        </ul>
                    </Card>
                </div>
            </Demo>
            <Demo title="StatusPill">
                <div class=ROW>{pills}</div>
            </Demo>
            <Demo title="Chip">
                <div class=ROW>
                    <Chip label="Todas" selected=todas on:click=move |_| todas.update(|on| *on = !*on)/>
                    <Chip
                        label="Pendientes"
                        selected=pendientes
                        on:click=move |_| pendientes.update(|on| *on = !*on)
                    />
                    {move || {
                        if area_visible.get() {
                            view! {
                                <Chip
                                    label="Área: Ventas"
                                    on_remove=move |()| area_visible.set(false)
                                    remove_label="Quitar filtro Área: Ventas"
                                />
                            }
                            .into_any()
                        } else {
                            view! {
                                <Button
                                    variant=ButtonVariant::Text
                                    size=ButtonSize::Sm
                                    on:click=move |_| area_visible.set(true)
                                >
                                    "Restablecer chip"
                                </Button>
                            }
                            .into_any()
                        }
                    }}
                </div>
            </Demo>
            <Echo message=echo/>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Avatars
// ---------------------------------------------------------------------------

const AVATAR_SIZES: [(AvatarSize, &str); 5] = [
    (AvatarSize::Xs, "Ana Pérez"),
    (AvatarSize::Sm, "Bruno Díaz"),
    (AvatarSize::Md, "Carla Gómez"),
    (AvatarSize::Lg, "Diego Ruiz"),
    (AvatarSize::Xl, "Elena Torres"),
];

const PRESENCES: [Presence; 4] = [
    Presence::Online,
    Presence::Away,
    Presence::Busy,
    Presence::Offline,
];

fn equipo(names: &[&str]) -> Vec<AvatarItem> {
    names.iter().map(|&name| AvatarItem::new(name)).collect()
}

#[component]
fn AvatarsSection() -> impl IntoView {
    let sizes = AVATAR_SIZES
        .iter()
        .map(|&(size, name)| view! { <Avatar name=name size=size/> })
        .collect_view();
    let presences = PRESENCES
        .iter()
        .map(|&presence| {
            view! {
                <div class="flex items-center gap-2">
                    <Avatar name="Facundo Sosa" size=AvatarSize::Md presence=presence/>
                    <span class="text-sm text-ink-muted">{presence.label()}</span>
                </div>
            }
        })
        .collect_view();
    view! {
        <Section anchor=AVATARES intro="Avatar con iniciales en cinco tamaños y presencia; AvatarStack con desborde.">
            <Demo title="Tamaños">
                <div class=ROW>{sizes}</div>
            </Demo>
            <Demo title="Presencia">
                <div class="flex flex-wrap items-center gap-6">{presences}</div>
            </Demo>
            <Demo title="AvatarStack">
                <div class="flex flex-wrap items-center gap-8">
                    <AvatarStack avatars=equipo(
                        &[
                            "Ana Pérez",
                            "Bruno Díaz",
                            "Carla Gómez",
                            "Diego Ruiz",
                            "Elena Torres",
                            "Facundo Sosa",
                            "Gabriela Ríos",
                        ],
                    )/>
                    <AvatarStack
                        avatars=equipo(&["Hernán Vidal", "Inés Molina", "Julián Castro"])
                        size=AvatarSize::Md
                        label="Equipo de diseño"
                    />
                </div>
            </Demo>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Form controls
// ---------------------------------------------------------------------------

fn areas() -> Vec<SelectOption> {
    vec![
        SelectOption::new("ventas", "Ventas"),
        SelectOption::new("operaciones", "Operaciones"),
        SelectOption::new("personas", "Personas"),
        SelectOption::new("tecnologia", "Tecnología"),
    ]
}

#[component]
fn FormsSection() -> impl IntoView {
    let nombre = RwSignal::new(String::new());
    let segundo = RwSignal::new(String::new());
    let email = RwSignal::new("ana.perez".to_owned());
    let legajo = RwSignal::new("0042".to_owned());
    let ingreso = RwSignal::new(String::new());
    let area = RwSignal::new(String::new());
    let motivo = RwSignal::new("Necesito el día para un trámite personal.".to_owned());
    let avisos = RwSignal::new(true);
    let ausente = RwSignal::new(false);
    let bloqueado = RwSignal::new(true);
    let carga = RwSignal::new("individual".to_owned());
    let email_error = Signal::derive(move || {
        (!email.get().contains('@'))
            .then(|| "Ingresá un email válido, por ejemplo ana@empresa.com.".to_owned())
    });
    view! {
        <Section anchor=FORMULARIOS intro="Cada control con ayuda, opcional, error, contador, toggle y radio cards.">
            <div class="grid gap-5 md:grid-cols-2">
                <TextField
                    label="Nombre"
                    value=nombre
                    required=true
                    help="Como figura en el documento."
                    placeholder="Ana"
                    id="demo-form-nombre"
                />
                <TextField label="Segundo nombre" value=segundo optional=true id="demo-form-segundo"/>
                <TextField
                    label="Email laboral"
                    value=email
                    kind=InputKind::Email
                    error=email_error
                    help="Lo usamos para el acceso."
                    id="demo-form-email"
                />
                <TextField
                    label="Número de legajo"
                    value=legajo
                    disabled=true
                    help="Se asigna automáticamente."
                    id="demo-form-legajo"
                />
                <DateField
                    label="Fecha de ingreso"
                    value=ingreso
                    min="2020-01-01"
                    max="2027-12-31"
                    help="Formato aaaa-mm-dd."
                    id="demo-form-ingreso"
                />
                <SelectField
                    label="Área"
                    value=area
                    options=areas()
                    placeholder="Seleccioná…"
                    required=true
                    id="demo-form-area"
                />
                <TextAreaField
                    label="Motivo"
                    value=motivo
                    max_length=280
                    optional=true
                    help="Visible para tu líder."
                    id="demo-form-motivo"
                />
                <div class="flex flex-col gap-4">
                    <Toggle
                        label="Avisos por email"
                        checked=avisos
                        description="Recibí un resumen diario de novedades."
                        id="demo-form-avisos"
                    />
                    <Toggle label="Modo ausente" checked=ausente id="demo-form-ausente"/>
                    <Toggle
                        label="Configuración bloqueada"
                        checked=bloqueado
                        description="Toggle deshabilitado."
                        disabled=true
                        id="demo-form-bloqueado"
                    />
                </div>
            </div>
            <RadioCardGroup
                legend="¿Cómo querés sumar personas?"
                value=carga
                options=vec![
                    RadioCardOption::new("individual", "De a una")
                        .with_description("Completás un formulario por persona."),
                    RadioCardOption::new("planilla", "Con una planilla")
                        .with_description("Subís un archivo con varias personas."),
                    RadioCardOption::new("invitacion", "Por invitación")
                        .with_description("Cada persona completa sus datos."),
                ]
                help="Podés cambiarlo más adelante."
                name="demo-form-carga"
            />
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Page header and tabs
// ---------------------------------------------------------------------------

#[component]
fn HeaderSection() -> impl IntoView {
    let tabs = vec![
        Tab::new("todas", "Todas").with_count(24),
        Tab::new("pendientes", "Pendientes").with_count(5),
        Tab::new("aprobadas", "Aprobadas"),
        Tab::new("rechazadas", "Rechazadas").with_count(1),
    ];
    let active = use_active_tab("vista", &tabs);
    view! {
        <Section anchor=ENCABEZADO intro="PageHeader con acciones y Tabs con contador; la pestaña activa vive en ?vista=.">
            <div class="rounded-card border border-dashed border-line-strong p-4">
                <PageHeader title="Solicitudes" subtitle="Ejemplo de encabezado de un listado.">
                    <PageActions slot>
                        <Button variant=ButtonVariant::Outline icon=IconName::Download>"Exportar"</Button>
                        <Button icon=IconName::Plus>"Nueva solicitud"</Button>
                    </PageActions>
                </PageHeader>
            </div>
            <Tabs tabs=tabs label="Estado de las solicitudes" param="vista" panel_id="demo-tabs-panel"/>
            <div id="demo-tabs-panel" role="tabpanel" class="rounded-control bg-surface-muted p-4 text-sm text-ink-muted">
                {move || format!("Pestaña activa: {}", active.get())}
            </div>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Search and filters
// ---------------------------------------------------------------------------

fn default_filters() -> Vec<AppliedFilter> {
    vec![
        AppliedFilter::new("area", "Área: Ventas"),
        AppliedFilter::new("estado", "Estado: Activo"),
    ]
}

#[component]
fn SearchSection() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let query = RwSignal::new(String::new());
    let filters = RwSignal::new(default_filters());
    view! {
        <Section anchor=BUSQUEDA intro="SearchInput con espera al tipear y FilterBar con contador y chips removibles.">
            <FilterBar
                filters=filters
                on_filter=move |()| {
                    filters.update(|list| {
                        if !list.iter().any(|f| f.key == "sede") {
                            list.push(AppliedFilter::new("sede", "Sede: Córdoba"));
                        }
                    })
                }
                on_remove=move |key: String| filters.update(|list| list.retain(|f| f.key != key))
                on_clear=move |()| filters.set(Vec::new())
            >
                <SearchInput
                    value=query
                    label="Buscar personas"
                    placeholder="Buscar por nombre o puesto"
                    debounce_ms=300
                    on_search=move |text: String| echo.set(format!("Búsqueda: «{text}»"))
                    id="demo-buscar"
                    class="w-full sm:max-w-xs"
                />
            </FilterBar>
            <div class=ROW>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    on:click=move |_| filters.set(default_filters())
                >
                    "Restablecer filtros"
                </Button>
            </div>
            <Echo message=echo/>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Empty states and skeletons
// ---------------------------------------------------------------------------

#[component]
fn EmptySection() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    view! {
        <Section anchor=VACIOS intro="EmptyState con y sin acción; Skeleton de lista, tabla y tarjeta.">
            <div class="grid gap-4 md:grid-cols-2">
                <EmptyState
                    icon=IconName::Users
                    title="Todavía no hay personas"
                    description="Cuando sumes a tu equipo, lo vas a ver acá."
                    action_label="Agregar persona"
                    action_icon=IconName::UserPlus
                    on_action=move |()| echo.set("Acción del estado vacío".to_owned())
                />
                <EmptyState
                    icon=IconName::Search
                    title="Sin resultados"
                    description="Probá con otra búsqueda o quitá algún filtro."
                />
            </div>
            <Echo message=echo/>
            <Demo title="Skeleton: lista">
                <Skeleton kind=SkeletonKind::List/>
            </Demo>
            <Demo title="Skeleton: tabla">
                <Skeleton kind=SkeletonKind::Table rows=3 columns=4/>
            </Demo>
            <Demo title="Skeleton: tarjeta">
                <div class="max-w-sm">
                    <Skeleton kind=SkeletonKind::Card label="Cargando la tarjeta…"/>
                </div>
            </Demo>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Stat and hub cards
// ---------------------------------------------------------------------------

#[component]
fn StatsSection() -> impl IntoView {
    view! {
        <Section anchor=INDICADORES intro="StatCard con variación positiva, negativa y neutra; HubCard como acceso.">
            <div class="grid gap-4 md:grid-cols-3">
                <StatCard
                    icon=IconName::Users
                    label="Personas activas"
                    value="128"
                    delta="+4 vs. mes anterior"
                    tone=DeltaTone::Positive
                />
                <StatCard
                    icon=IconName::CalendarDays
                    label="Ausencias hoy"
                    value="6"
                    delta="+2 vs. ayer"
                    tone=DeltaTone::Negative
                    help="Licencias y vacaciones aprobadas."
                />
                <StatCard
                    icon=IconName::Clock
                    label="Fichajes a horario"
                    value="92 %"
                    delta="Sin cambios"
                />
            </div>
            <div class="grid gap-4 md:grid-cols-3">
                <HubCard
                    icon=IconName::CalendarClock
                    title="Tipos de licencia"
                    description="Días, aprobaciones y documentación."
                    href="#indicadores"
                />
                <HubCard
                    icon=IconName::Building
                    title="Áreas y sedes"
                    description="Estructura de la organización."
                    href="#indicadores"
                />
                <HubCard icon=IconName::Shield title="Roles y permisos" href="#indicadores"/>
            </div>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Data table
// ---------------------------------------------------------------------------

/// A demo row.
#[derive(Clone, Debug, PartialEq)]
struct Persona {
    id: &'static str,
    nombre: &'static str,
    email: &'static str,
    puesto: &'static str,
    area: &'static str,
    ingreso: &'static str,
    estado: (StatusTone, &'static str),
}

fn personas() -> Vec<Persona> {
    let persona = |id, nombre, email, puesto, area, ingreso, estado| Persona {
        id,
        nombre,
        email,
        puesto,
        area,
        ingreso,
        estado,
    };
    vec![
        persona(
            "p1",
            "Ana Pérez",
            "ana@empresa.test",
            "Analista de personas",
            "Personas",
            "2021-03-15",
            (StatusTone::Success, "Activa"),
        ),
        persona(
            "p2",
            "Bruno Díaz",
            "bruno@empresa.test",
            "Vendedor",
            "Ventas",
            "2019-08-01",
            (StatusTone::Success, "Activo"),
        ),
        persona(
            "p3",
            "Carla Gómez",
            "carla@empresa.test",
            "Líder de operaciones",
            "Operaciones",
            "2018-02-20",
            (StatusTone::Info, "De licencia"),
        ),
        persona(
            "p4",
            "Diego Ruiz",
            "diego@empresa.test",
            "Desarrollador",
            "Tecnología",
            "2023-11-06",
            (StatusTone::Warning, "En período de prueba"),
        ),
        persona(
            "p5",
            "Elena Torres",
            "elena@empresa.test",
            "Diseñadora",
            "Tecnología",
            "2022-05-09",
            (StatusTone::Neutral, "Inactiva"),
        ),
    ]
}

fn clave(persona: &Persona) -> String {
    persona.id.to_owned()
}

fn columnas() -> Vec<Column<Persona>> {
    vec![
        Column::new("Persona", |p: &Persona| {
            view! { <PersonCell name=p.nombre subtitle=p.email/> }
        })
        .sortable("nombre")
        .sticky()
        .width_rem(16.0),
        Column::new("Puesto", |p: &Persona| p.puesto).sortable("puesto"),
        Column::new("Área", |p: &Persona| p.area),
        Column::new("Ingreso", |p: &Persona| p.ingreso)
            .sortable("ingreso")
            .align(Align::End),
        Column::new("Estado", |p: &Persona| {
            let (tone, label) = p.estado;
            view! { <StatusPill tone=tone>{label}</StatusPill> }
        }),
    ]
}

fn ordenar(mut rows: Vec<Persona>, sort: Option<&SortState>) -> Vec<Persona> {
    if let Some(sort) = sort {
        rows.sort_by(|a, b| {
            let order = match sort.key.as_str() {
                "puesto" => a.puesto.cmp(b.puesto),
                "ingreso" => a.ingreso.cmp(b.ingreso),
                _ => a.nombre.cmp(b.nombre),
            };
            match sort.direction {
                SortDirection::Ascending => order,
                SortDirection::Descending => order.reverse(),
            }
        });
    }
    rows
}

#[component]
fn TableSection() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let sort = RwSignal::new(Some(SortState::ascending("nombre")));
    let rows = Signal::derive(move || sort.with(|sort| ordenar(personas(), sort.as_ref())));
    let selection = Selection::new();
    selection.toggle("p2");
    let mut columns = vec![selection.column(rows, clave, |p: &Persona| p.nombre.to_owned())];
    columns.extend(columnas());
    let actions = RowActions::new(
        |_: &Persona| row_items(),
        move |row: String, action: String| echo.set(format!("Fila {row}: {action}")),
    )
    .label(|p: &Persona| format!("Acciones de {}", p.nombre));
    let main_table = view! {
        <DataTable
            rows=rows
            columns=columns
            row_key=clave
            caption="Personas de ejemplo"
            sort=sort
            on_sort=move |next: SortState| sort.set(Some(next))
            row_actions=actions
            highlighted=selection.highlight()
            id="demo-tabla"
        />
    }
    .into_any();
    let empty_table = view! {
        <DataTable
            rows=Signal::derive(Vec::<Persona>::new)
            columns=columnas()
            row_key=clave
            caption="Tabla vacía"
            id="demo-tabla-vacia"
        />
    }
    .into_any();
    let loading_table = view! {
        <DataTable
            rows=Signal::derive(Vec::<Persona>::new)
            columns=columnas()
            row_key=clave
            caption="Tabla cargando"
            loading=true
            loading_rows=3
            id="demo-tabla-cargando"
        />
    }
    .into_any();
    view! {
        <Section
            anchor=TABLA
            intro="DataTable con orden, primera columna fija, acciones por fila y selección múltiple con barra de acciones masivas; vacía y cargando."
        >
            <BulkActionBar selection=selection>
                <Button
                    size=ButtonSize::Sm
                    variant=ButtonVariant::Outline
                    icon=IconName::Download
                    on:click=move |_| echo.set(format!("Exportar: {}", selection.keys().join(", ")))
                >
                    "Exportar"
                </Button>
            </BulkActionBar>
            {main_table}
            <Echo message=echo/>
            <Demo title="Sin filas">{empty_table}</Demo>
            <Demo title="Cargando">{loading_table}</Demo>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// List footers
// ---------------------------------------------------------------------------

#[component]
fn FooterSection() -> impl IntoView {
    let page = RwSignal::new(2usize);
    let per_page = RwSignal::new(10usize);
    let shown = RwSignal::new(20usize);
    let total = 45usize;
    view! {
        <Section anchor=PIE intro="Pagination con filas por página y LoadMoreFooter, con filas restantes y al final.">
            <Demo title="Pagination">
                <Pagination page=page per_page=per_page total=128usize id="demo-paginacion"/>
            </Demo>
            <Demo title="LoadMoreFooter">
                <LoadMoreFooter
                    shown=shown
                    total=total
                    on_load_more=move |()| shown.update(|n| *n = (*n + 10).min(total))
                    top_id=PIE.0
                />
            </Demo>
            <Demo title="LoadMoreFooter al final">
                <LoadMoreFooter shown=total total=total on_load_more=|()| {} top_id=PIE.0/>
            </Demo>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Drawer
// ---------------------------------------------------------------------------

fn tipos_de_ausencia() -> Vec<SelectOption> {
    vec![
        SelectOption::new("vacaciones", "Vacaciones"),
        SelectOption::new("estudio", "Día de estudio"),
        SelectOption::new("tramite", "Trámite personal"),
    ]
}

#[component]
fn DrawerDemo() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let open = RwSignal::new(false);
    let tipo = RwSignal::new(String::new());
    let desde = RwSignal::new(String::new());
    let comentario = RwSignal::new(String::new());
    let valid = Signal::derive(move || !tipo.get().is_empty());
    view! {
        <Section
            anchor=DRAWER
            intro="Drawer con secciones; «Enviar solicitud» se habilita recién al elegir el tipo."
        >
            <div class=ROW>
                <Button icon=IconName::CalendarDays on:click=move |_| open.set(true)>
                    "Abrir drawer de ejemplo"
                </Button>
            </div>
            <Echo message=echo/>
            <Drawer
                open=open
                on_close=move |()| open.set(false)
                title="Nueva solicitud de ausencia"
                on_submit=move |()| {
                    echo.set(format!("Solicitud enviada (ejemplo): {}", tipo.get_untracked()));
                    open.set(false);
                    tipo.set(String::new());
                }
                id="demo-drawer"
            >
                <DrawerSection
                    title="¿Qué tipo de ausencia?"
                    help="Elegí una opción para habilitar el envío."
                    id="demo-drawer-tipo"
                >
                    <SelectField
                        label="Tipo"
                        value=tipo
                        options=tipos_de_ausencia()
                        placeholder="Seleccioná…"
                        required=true
                        id="demo-drawer-tipo-campo"
                    />
                </DrawerSection>
                <DrawerSection title="¿Desde cuándo?" id="demo-drawer-desde">
                    <DateField label="Fecha de inicio" value=desde optional=true id="demo-drawer-desde-campo"/>
                </DrawerSection>
                <DrawerSection title="Comentario" id="demo-drawer-comentario">
                    <TextAreaField
                        label="Comentario"
                        value=comentario
                        max_length=200
                        optional=true
                        id="demo-drawer-comentario-campo"
                    />
                </DrawerSection>
                <DrawerFooter slot>
                    <DrawerSubmit valid=valid>"Enviar solicitud"</DrawerSubmit>
                </DrawerFooter>
            </Drawer>
        </Section>
    }
}

// ---------------------------------------------------------------------------
// Stepper and full-screen form
// ---------------------------------------------------------------------------

const OPENER_ID: &str = "demo-pantalla-abrir";

fn pasos() -> Vec<String> {
    ["Datos básicos", "Puesto", "Revisión"]
        .map(str::to_owned)
        .to_vec()
}

#[component]
fn FullScreenDemo() -> impl IntoView {
    let echo = RwSignal::new(String::new());
    let open = RwSignal::new(false);
    let paso = RwSignal::new(0usize);
    let nombre = RwSignal::new(String::new());
    let area = RwSignal::new(String::new());
    let valid = Signal::derive(move || match paso.get() {
        0 => !nombre.get().trim().is_empty(),
        1 => !area.get().is_empty(),
        _ => true,
    });
    keep_page_inert_while(open);
    let close = move || open.set(false);
    let body = move || {
        match paso.get() {
        0 => view! {
            <TextField label="Nombre y apellido" value=nombre required=true id="demo-pantalla-nombre"/>
        }
        .into_any(),
        1 => view! {
            <SelectField
                label="Área"
                value=area
                options=areas()
                placeholder="Seleccioná…"
                required=true
                id="demo-pantalla-area"
            />
        }
        .into_any(),
        _ => view! {
            <p class="text-sm text-ink">
                {move || format!("Vas a crear a {} en el área {}.", nombre.get(), area.get())}
            </p>
        }
        .into_any(),
    }
    };
    view! {
        <Section
            anchor=PANTALLA
            intro="Stepper suelto y FullScreenForm: «Continuar» se habilita con el paso completo. Mientras está abierta, el resto de la página queda inerte."
        >
            <Demo title="Stepper">
                <Stepper steps=pasos() current=1usize label="Progreso del alta de ejemplo"/>
            </Demo>
            <div class=ROW>
                <Button
                    icon=IconName::UserPlus
                    attr:id=OPENER_ID
                    on:click=move |_| {
                        paso.set(0);
                        open.set(true);
                    }
                >
                    "Abrir pantalla completa"
                </Button>
            </div>
            <Echo message=echo/>
            {move || {
                open.get()
                    .then(|| {
                        view! {
                            <Portal>
                                <FullScreenForm
                                    title="Alta de persona (ejemplo)"
                                    steps=pasos()
                                    current=paso
                                    valid=valid
                                    on_cancel=move |()| close()
                                    on_finish=move |()| {
                                        echo.set(format!("Persona creada (ejemplo): {}", nombre.get_untracked()));
                                        close();
                                    }
                                    finish_label="Crear persona"
                                    id="demo-pantalla"
                                >
                                    {body}
                                </FullScreenForm>
                            </Portal>
                        }
                    })
            }}
        </Section>
    }
}

/// [`FullScreenForm`] does not trap the focus nor make the page behind it
/// inert (see its docs). Here it is rendered in a portal on `<body>`, and
/// while it is open the app's `<main>` (shell included) is `inert`; the
/// focus moves to its first field and, on close, back to the opener.
/// Effects only run in the browser.
fn keep_page_inert_while(open: RwSignal<bool>) {
    let inert = Arc::new(AtomicBool::new(false));
    Effect::new({
        let inert = Arc::clone(&inert);
        move |was_open: Option<bool>| {
            let is_open = open.get();
            if is_open != was_open.unwrap_or(false) {
                set_main_inert(is_open);
                inert.store(is_open, Ordering::Relaxed);
                if is_open {
                    request_animation_frame(|| {
                        focus_first("[data-full-screen-body] input, [data-full-screen-body] select")
                    });
                } else {
                    focus_first(&format!("#{OPENER_ID}"));
                }
            }
            is_open
        }
    });
    // Unmounted while open (navigation): release the page.
    on_cleanup(move || {
        if inert.swap(false, Ordering::Relaxed) {
            set_main_inert(false);
        }
    });
}

fn set_main_inert(on: bool) {
    let Ok(Some(main)) = document().query_selector("main") else {
        return;
    };
    let _ = if on {
        main.set_attribute("inert", "")
    } else {
        main.remove_attribute("inert")
    };
}

fn focus_first(selector: &str) {
    if let Some(element) = document()
        .query_selector(selector)
        .ok()
        .flatten()
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = element.focus();
    }
}

// ---------------------------------------------------------------------------
// Calendar
// ---------------------------------------------------------------------------

/// The demo's "today" (fixed, so server and browser render the same grid).
fn demo_today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 2).expect("valid demo date")
}

fn calendar_people() -> Vec<CalendarPerson> {
    vec![
        CalendarPerson::new("ana", "Ana Pérez").with_subtitle("Personas"),
        CalendarPerson::new("bruno", "Bruno Díaz").with_subtitle("Ventas"),
        CalendarPerson::new("carla", "Carla Gómez").with_subtitle("Operaciones"),
        CalendarPerson::new("diego", "Diego Ruiz").with_subtitle("Tecnología"),
    ]
}

fn calendar_cell(person: &CalendarPerson, day: NaiveDate) -> Option<CalendarCell> {
    let weekday = day.weekday();
    if matches!(weekday, Weekday::Sat | Weekday::Sun) {
        return Some(CalendarCell::new(StatusTone::Neutral, "Descanso"));
    }
    match (person.key.as_str(), weekday) {
        ("ana", Weekday::Mon | Weekday::Tue) => {
            Some(CalendarCell::new(StatusTone::Info, "Vacaciones"))
        }
        ("bruno", Weekday::Wed) => Some(CalendarCell::new(StatusTone::Warning, "Licencia")),
        ("carla", _) => Some(CalendarCell::new(StatusTone::Success, "09:00 - 18:00")),
        ("diego", Weekday::Fri) => Some(CalendarCell::new(StatusTone::Done, "Trabajo remoto")),
        _ => None,
    }
}

#[component]
fn CalendarSection() -> impl IntoView {
    let today = demo_today();
    let anchor = RwSignal::new(today);
    view! {
        <Section anchor=CALENDARIO intro="CalendarGrid persona × día con una semana de ejemplo, hoy marcado y leyenda.">
            <CalendarGrid
                people=calendar_people()
                anchor=anchor
                today=today
                cell=calendar_cell
                legend=vec![
                    LegendItem::new(StatusTone::Info, "Vacaciones"),
                    LegendItem::new(StatusTone::Warning, "Licencia"),
                    LegendItem::new(StatusTone::Success, "Turno"),
                    LegendItem::new(StatusTone::Done, "Trabajo remoto"),
                    LegendItem::new(StatusTone::Neutral, "Descanso"),
                ]
                caption="Ausencias y turnos de la semana"
                id="demo-calendario"
            />
        </Section>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ComponentsAccess;
    use crate::auth::ssr::hash_password;
    use crate::auth::Login;
    use crate::router::build_router;
    use crate::tenant::DEMO_ORG_ID;
    use crate::ui::IconName;
    use axum::body::{to_bytes, Body};
    use axum::http::{
        header::{ACCEPT, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE},
        Request, StatusCode,
    };
    use leptos::prelude::*;
    use leptos::server_fn::ServerFn;
    use tower::ServiceExt;

    const PASSWORD: &str = "test-pass-123";
    const PAGE: &str = "/panel/componentes";
    /// The admin-only page this one must behave like for non-admins.
    const LEGAJOS: &str = "/panel/colaboradores";
    const DENIED: &str = "No tenés permisos para esta acción.";

    /// One section per component family: (anchor, heading).
    const SECTIONS: [(&str, &str); 16] = [
        ("tokens", "Tokens de diseño"),
        ("iconos", "Íconos"),
        ("botones", "Botones"),
        ("menus", "Menús"),
        ("tarjetas", "Tarjetas, estados y chips"),
        ("avatares", "Avatares"),
        ("formularios", "Controles de formulario"),
        ("encabezado", "Encabezado y pestañas"),
        ("busqueda", "Búsqueda y filtros"),
        ("vacios", "Estados vacíos y de carga"),
        ("indicadores", "Indicadores y accesos"),
        ("tabla", "Tabla de datos"),
        ("pie-de-listado", "Pie de listado"),
        ("drawer", "Drawer"),
        ("pantalla-completa", "Pantalla completa con pasos"),
        ("calendario", "Calendario"),
    ];

    fn router(pool: sqlx::PgPool) -> axum::Router {
        build_router(pool, get_configuration(None).unwrap().leptos_options)
    }

    async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str) {
        let hash = hash_password(PASSWORD).expect("hashing the test password");
        sqlx::query(
            "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, $2, $3, $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .bind(&hash)
        .bind(role)
        .execute(pool)
        .await
        .expect("seeding the test user");
    }

    async fn body_text(response: axum::http::Response<Body>) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    /// POSTs a form-encoded body to a server-function endpoint.
    async fn form_post(
        app: axum::Router,
        path: &str,
        body: String,
        session: Option<&str>,
    ) -> axum::http::Response<Body> {
        let mut builder = Request::builder()
            .method("POST")
            .uri(path)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(session) = session {
            builder = builder.header(COOKIE, format!("nexo_session={session}"));
        }
        app.oneshot(builder.body(Body::from(body)).unwrap())
            .await
            .unwrap()
    }

    /// Signs `email` in through the login server fn; returns the token.
    async fn login(app: axum::Router, email: &str) -> String {
        let body = format!("email={}&password={PASSWORD}", email.replace('@', "%40"));
        let response = form_post(app, Login::PATH, body, None).await;
        assert_eq!(response.status(), StatusCode::OK, "login for {email}");
        let cookie = response
            .headers()
            .get(SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .expect("login sets the session cookie");
        cookie
            .strip_prefix("nexo_session=")
            .and_then(|value| value.split(';').next())
            .expect("session cookie value")
            .to_string()
    }

    /// GETs a page like a browser; returns status, `Location` and body.
    async fn page_get(
        app: axum::Router,
        path: &str,
        session: Option<&str>,
    ) -> (StatusCode, Option<String>, String) {
        let mut builder = Request::builder()
            .method("GET")
            .uri(path)
            .header(ACCEPT, "text/html");
        if let Some(session) = session {
            builder = builder.header(COOKIE, format!("nexo_session={session}"));
        }
        let response = app
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(LOCATION)
            .map(|value| value.to_str().unwrap().to_string());
        (status, location, body_text(response).await)
    }

    /// The element (`<p …>…</p>`) that carries the denied message.
    fn denied_notice(body: &str) -> Option<&str> {
        let at = body.find(DENIED)?;
        let start = body[..at].rfind("<p")?;
        let end = at + body[at..].find("</p>")? + "</p>".len();
        Some(&body[start..end])
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn admin_sees_every_component_family(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = router(pool);
        let admin = login(app.clone(), "admin@nexo.test").await;

        let (status, location, body) = page_get(app, PAGE, Some(&admin)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(location, None);
        assert!(body.contains(">Componentes</h1>"), "page title");
        assert!(denied_notice(&body).is_none(), "an admin is not denied");
        for (anchor, heading) in SECTIONS {
            assert!(
                body.contains(&format!(r#"<section id="{anchor}""#)),
                "section #{anchor}"
            );
            assert!(
                body.contains(&format!(">{heading}</h2>")),
                "heading {heading}"
            );
            assert!(
                body.contains(&format!(r##"href="#{anchor}""##)),
                "index link to #{anchor}"
            );
        }
        for &icon in IconName::ALL {
            assert!(
                body.contains(&format!(r#"data-icon="{}""#, icon.slug())),
                "icon {}",
                icon.slug()
            );
            assert!(body.contains(&format!(">{}<", icon.slug())), "slug label");
        }
        // Live components with their main states.
        for marker in [
            r#"role="switch""#,
            r#"aria-invalid="true""#,
            "(opcional)",
            r#"aria-pressed="true""#,
            r#"aria-haspopup="menu""#,
            "aria-sort=",
            r#"aria-busy="true""#,
            r#"aria-current="step""#,
            r#"aria-current="date""#,
            r#"role="tablist""#,
            "rounded-card",
            "shadow-overlay",
            "bg-brand-600",
            "bg-success-subtle",
        ] {
            assert!(body.contains(marker), "marker {marker}");
        }
        // Reached by URL only: the page is not in the navigation.
        assert!(!body.contains(r#"href="/panel/componentes""#), "not in nav");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn non_admins_are_denied_like_the_legajos_page(pool: sqlx::PgPool) {
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        seed_user(&pool, "lider@nexo.test", "leader").await;
        let app = router(pool);

        for email in ["colabora@nexo.test", "lider@nexo.test"] {
            let session = login(app.clone(), email).await;
            let (legajos_status, legajos_location, legajos_body) =
                page_get(app.clone(), LEGAJOS, Some(&session)).await;
            let legajos_notice =
                denied_notice(&legajos_body).expect("Legajos denies non-admins with a notice");

            let (status, location, body) = page_get(app.clone(), PAGE, Some(&session)).await;
            assert_eq!(status, legajos_status, "{email}: same status as Legajos");
            assert_eq!(location, legajos_location, "{email}: same redirect");
            assert_eq!(
                denied_notice(&body),
                Some(legajos_notice),
                "{email}: same denied notice as Legajos"
            );
            assert!(!body.contains(">Componentes</h1>"), "{email}: no page");
            for (anchor, _) in SECTIONS {
                assert!(
                    !body.contains(&format!(r#"<section id="{anchor}""#)),
                    "{email}: no section #{anchor}"
                );
            }

            // Server-side: the gate itself refuses the role.
            let response = form_post(
                app.clone(),
                ComponentsAccess::PATH,
                String::new(),
                Some(&session),
            )
            .await;
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            let text = body_text(response).await;
            assert!(text.contains(DENIED), "{email}: role guard, got {text}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn anonymous_goes_to_sign_in(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = router(pool);

        let (status, location, body) = page_get(app.clone(), PAGE, None).await;
        assert_eq!(status, StatusCode::FOUND);
        assert_eq!(location.as_deref(), Some("/acceso"));
        assert!(!body.contains(">Componentes</h1>"));

        let response = form_post(app.clone(), ComponentsAccess::PATH, String::new(), None).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let text = body_text(response).await;
        assert!(text.contains("Necesitás iniciar sesión."), "got {text}");

        // The admin passes the same gate.
        let admin = login(app.clone(), "admin@nexo.test").await;
        let response = form_post(app, ComponentsAccess::PATH, String::new(), Some(&admin)).await;
        assert_eq!(response.status(), StatusCode::OK);
    }
}

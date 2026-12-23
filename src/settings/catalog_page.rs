//! The Áreas, Puestos and Sedes tabs of `/admin/ajustes` (S5 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T5; the sedes, S3 of
//! `odd/tasks/segmentacion.md`, T2, like the puestos), after
//! `design/usuarios-roles-ajustes/06-areas-y-puestos.html` and built with
//! [`crate::ui`]: a card per list with "Nueva área", "Nuevo puesto" or
//! "Nueva sede", the search, how many there are and how many people have none, the table
//! (name and description, people, a menu per row) or the empty state;
//! the delete dialogs (refused while something uses the entry, or asked
//! first); and the full-screen form to create or edit one.
//!
//! The URL holds what is on screen: `?tab=areas`, `?tab=puestos`,
//! `?tab=sedes`, and the open form, `&area=nueva`, `&area=<id>`,
//! `&puesto=nuevo`, `&puesto=<id>`, `&sede=nueva` or `&sede=<id>`
//! ([`form_in`]), so a reload, Back and Forward and a shared
//! link show the same. The list panel owns what a refetch must not rebuild
//! (the search, the dialog, its answer and the messages); the table is
//! rebuilt from each answer and writes nothing when it mounts.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use leptos_router::params::ParamsMap;
use uuid::Uuid;

use super::catalog::{
    check, delete_catalog_entry, in_use_text, list_catalog, normalize, people, save_catalog_entry,
    Catalog, Entry, EntryInput, Kind, MAX_DESCRIPTION_CHARS, MAX_NAME_CHARS,
};
use super::PAGE_HREF;
use crate::attendance::clock::refusal_text;
use crate::employees::users::UsersQuery;
use crate::ui::{
    keep_shell_inert, Button, ButtonType, ButtonVariant, Column, DataTable, Dialog, DialogFooter,
    EmptyState, Icon, IconButton, IconName, MenuItem, RowActions, SearchInput, Skeleton,
    SkeletonKind, TableEmpty, TextAreaField, TextField, ToastRegion, Toasts,
};

/// The note of the Puestos tab: where the list came from.
pub const POSITIONS_NOTE: &str = "Armamos esta lista con los puestos que ya estaban escritos en \
    los legajos. Desde ahora, en el alta y en el perfil se elige un puesto de acá.";
/// The note of the Sedes tab: where the list came from (a new user is
/// created without a sede).
pub const LOCATIONS_NOTE: &str = "Armamos esta lista con las sedes que ya estaban escritas en \
    los legajos. Desde ahora, en el perfil se elige una sede de acá.";

/// The form an URL opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// "Nueva área", "Nuevo puesto", "Nueva sede".
    New,
    /// The one with this id.
    Edit(Uuid),
    /// A value that is neither (the form says it does not exist).
    Unknown,
}

/// The form of `query` on the tab `tab`, if one is open there.
pub fn form_in(query: &ParamsMap, tab: &str) -> Option<(Kind, Target)> {
    let kind = Kind::ALL.into_iter().find(|kind| kind.tab() == tab)?;
    let value = query.get_str(kind.form_key())?.trim();
    let target = if value == kind.new_value() {
        Target::New
    } else {
        Uuid::parse_str(value).map_or(Target::Unknown, Target::Edit)
    };
    Some((kind, target))
}

/// The list `kind`.
pub fn list_href(kind: Kind) -> String {
    format!("{PAGE_HREF}?tab={}", kind.tab())
}

/// The form of a new one (`None`) or of `id`.
pub fn form_href(kind: Kind, id: Option<Uuid>) -> String {
    let value = id.map_or_else(|| kind.new_value().to_owned(), |id| id.to_string());
    format!("{}&{}={value}", list_href(kind), kind.form_key())
}

/// The users list of the people in `entry`.
fn people_href(kind: Kind, entry: &Entry) -> String {
    let query = match kind {
        Kind::Area => UsersQuery {
            areas: vec![entry.id.to_string()],
            ..UsersQuery::default()
        },
        Kind::Position => UsersQuery {
            positions: vec![entry.name.clone()],
            ..UsersQuery::default()
        },
        Kind::Location => UsersQuery {
            locations: vec![entry.name.clone()],
            ..UsersQuery::default()
        },
    };
    query.href()
}

/// The words of each list.
#[derive(Clone, Copy)]
struct Words {
    title: &'static str,
    create: &'static str,
    first: &'static str,
    one: &'static str,
    many: &'static str,
    without: &'static str,
    search: &'static str,
    empty: &'static str,
    empty_help: &'static str,
    edit: &'static str,
    remove: &'static str,
    new_title: &'static str,
    edit_title: &'static str,
    name_label: &'static str,
    submit_new: &'static str,
    not_found: &'static str,
}

const fn words(kind: Kind) -> Words {
    match kind {
        Kind::Area => Words {
            title: "Áreas",
            create: "Nueva área",
            first: "Crear área",
            one: "área",
            many: "áreas",
            without: "sin área",
            search: "Buscar área",
            empty: "Todavía no hay áreas",
            empty_help: "Las áreas agrupan a las personas para los filtros de Usuarios, los \
                         reportes y las reglas de aprobación.",
            edit: "Editar área",
            remove: "Eliminar área",
            new_title: "Nueva área",
            edit_title: "Editar área",
            name_label: "Nombre del área",
            submit_new: "Crear área",
            not_found: "No encontramos esa área: puede que la hayan eliminado.",
        },
        Kind::Position => Words {
            title: "Puestos",
            create: "Nuevo puesto",
            first: "Crear puesto",
            one: "puesto",
            many: "puestos",
            without: "sin puesto",
            search: "Buscar puesto",
            empty: "Todavía no hay puestos",
            empty_help: "Cada persona tiene un puesto de esta lista en su legajo, y con él se \
                         filtra en Usuarios.",
            edit: "Editar puesto",
            remove: "Eliminar puesto",
            new_title: "Nuevo puesto",
            edit_title: "Editar puesto",
            name_label: "Nombre del puesto",
            submit_new: "Crear puesto",
            not_found: "No encontramos ese puesto: puede que lo hayan eliminado.",
        },
        Kind::Location => Words {
            title: "Sedes",
            create: "Nueva sede",
            first: "Crear sede",
            one: "sede",
            many: "sedes",
            without: "sin sede",
            search: "Buscar sede",
            empty: "Todavía no hay sedes",
            empty_help: "Cada persona tiene una sede de esta lista en su legajo, y con ella se \
                         filtra en Usuarios.",
            edit: "Editar sede",
            remove: "Eliminar sede",
            new_title: "Nueva sede",
            edit_title: "Editar sede",
            name_label: "Nombre de la sede",
            submit_new: "Crear sede",
            not_found: "No encontramos esa sede: puede que la hayan eliminado.",
        },
    }
}

/// "5 áreas · 2 personas sin área".
pub fn summary(kind: Kind, catalog: &Catalog) -> (usize, String) {
    let words = words(kind);
    let count = catalog.entries.len();
    let noun = if count == 1 { words.one } else { words.many };
    (
        count,
        format!(" {noun} · {} {}", people(catalog.without), words.without),
    )
}

/// The title and the body of the delete dialog of `entry`: why it cannot
/// go (and `true`), or what deleting it does.
pub fn delete_text(kind: Kind, entry: &Entry) -> (String, String, bool) {
    match in_use_text(kind, entry) {
        Some(why) => (format!("No podés eliminar {}", entry.name), why, true),
        None => match kind {
            Kind::Area => (
                format!("¿Eliminar el área {}?", entry.name),
                "No tiene personas asignadas. Se borra de la lista y no se puede deshacer."
                    .to_owned(),
                false,
            ),
            Kind::Position => (
                format!("¿Eliminar el puesto {}?", entry.name),
                "Nadie tiene este puesto. Se borra de la lista y no se puede deshacer.".to_owned(),
                false,
            ),
            Kind::Location => (
                format!("¿Eliminar la sede {}?", entry.name),
                "No tiene personas asignadas. Se borra de la lista y no se puede deshacer."
                    .to_owned(),
                false,
            ),
        },
    }
}

/// What the list remembers while it is on screen, above the table a
/// refetch rebuilds.
#[derive(Clone, Copy)]
pub struct ListUi {
    pub kind: Kind,
    /// As typed: the rows whose name holds it, ignoring case.
    pub search: RwSignal<String>,
    /// The entry whose delete dialog is open.
    pub asking: RwSignal<Option<Entry>>,
    pub busy: RwSignal<bool>,
    /// Why the last delete did not go through.
    pub failed: RwSignal<Option<String>>,
    /// Bumped after a delete: the list is read again.
    pub refresh: RwSignal<u64>,
    pub toasts: Toasts,
}

impl ListUi {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            search: RwSignal::new(String::new()),
            asking: RwSignal::new(None),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            refresh: RwSignal::new(0),
            toasts: Toasts::new(),
        }
    }

    /// Opens the delete dialog of `entry`.
    pub fn ask(self, entry: Entry) {
        self.failed.set(None);
        self.asking.set(Some(entry));
    }

    fn close(self) {
        if !self.busy.get_untracked() {
            self.asking.set(None);
        }
    }

    /// Deletes the entry of the open dialog; on success the list is read
    /// again and a message says so.
    fn delete(self) {
        let Some(entry) = self.asking.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.failed.set(None);
        let kind = self.kind;
        leptos::task::spawn_local(async move {
            let result = delete_catalog_entry(kind, entry.id).await;
            // The tab may be gone when the answer arrives.
            if self.busy.try_set(false).is_some() {
                return;
            }
            match result {
                Ok(()) => {
                    self.asking.set(None);
                    self.refresh.update(|n| *n += 1);
                    let noun = match kind {
                        Kind::Area => "el área",
                        Kind::Position => "el puesto",
                        Kind::Location => "la sede",
                    };
                    self.toasts
                        .push(format!("Eliminaste {noun} {}.", entry.name), None);
                }
                Err(err) => self.failed.set(Some(refusal_text(&err))),
            }
        });
    }
}

/// One tab: the card of the list, its delete dialog and its messages.
#[component]
pub fn CatalogPanel(kind: Kind) -> impl IntoView {
    let ui = ListUi::new(kind);
    let data = Resource::new(move || ui.refresh.get(), move |_| list_catalog(kind));
    let words = words(kind);
    let title_id = format!("ajustes-{}-titulo", kind.tab());
    let note = match kind {
        Kind::Area => None,
        Kind::Position => Some(POSITIONS_NOTE),
        Kind::Location => Some(LOCATIONS_NOTE),
    };
    let note = note.map(|note| {
        view! {
            <p data-ajustes=format!("nota-{}", kind.tab()) class="flex items-start gap-2 rounded-control bg-info-subtle px-4 py-3 text-sm text-info-fg">
                <Icon name=IconName::Info size=16 class="mt-0.5 shrink-0"/>
                <span>{note}</span>
            </p>
        }
    });
    view! {
        <section
            id="ajustes-panel"
            role="tabpanel"
            aria-labelledby=format!("tab-tab-{}", kind.tab())
            data-ajustes=kind.tab()
            class="flex flex-col gap-4 rounded-card border border-line bg-surface p-6 shadow-card"
        >
            <div class="flex items-center justify-between gap-4">
                <h2 id=title_id class="text-2xl font-bold text-ink">{words.title}</h2>
                <Button icon=IconName::CirclePlus href=form_href(kind, None)>
                    {words.create}
                </Button>
            </div>
            {note}
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=4 columns=2/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(catalog) => view! { <CatalogList catalog ui/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        </section>
        <DeleteDialog ui/>
        <ToastRegion toasts=ui.toasts/>
    }
}

/// The search, the count and the table of one answer, or the empty state.
#[component]
pub fn CatalogList(catalog: Catalog, ui: ListUi) -> AnyView {
    let kind = ui.kind;
    let words = words(kind);
    if catalog.entries.is_empty() {
        return view! {
            <EmptyState
                icon=match kind {
                    Kind::Area => IconName::Building,
                    Kind::Position => IconName::Briefcase,
                    Kind::Location => IconName::MapPin,
                }
                title=words.empty
                description=words.empty_help
                action_label=words.first
                action_href=form_href(kind, None)
            />
        }
        .into_any();
    }
    let (count, rest) = summary(kind, &catalog);
    let all = StoredValue::new(catalog.entries);
    let rows = Signal::derive(move || {
        let needle = ui.search.with(|text| normalize(text).to_lowercase());
        all.with_value(|entries| {
            entries
                .iter()
                .filter(|entry| needle.is_empty() || entry.name.to_lowercase().contains(&needle))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let navigate = use_navigate();
    let on_select = move |key: String, action: String| {
        let Ok(id) = Uuid::parse_str(&key) else {
            return;
        };
        match action.as_str() {
            "editar" => navigate(&form_href(kind, Some(id)), Default::default()),
            "eliminar" => {
                if let Some(entry) =
                    all.with_value(|entries| entries.iter().find(|entry| entry.id == id).cloned())
                {
                    ui.ask(entry);
                }
            }
            _ => {}
        }
    };
    let actions = RowActions::new(move |_: &Entry| entry_actions(kind), on_select).label(
        move |entry: &Entry| {
            let noun = match kind {
                Kind::Area => "del área",
                Kind::Position => "del puesto",
                Kind::Location => "de la sede",
            };
            format!("Acciones {noun} {}", entry.name)
        },
    );
    let columns = vec![
        Column::new("Nombre", |entry: &Entry| {
            view! {
                <span class="flex flex-col">
                    <b class="font-semibold text-ink">{entry.name.clone()}</b>
                    {entry.description.clone().map(|text| view! {
                        <small class="text-sm text-ink-muted">{text}</small>
                    })}
                </span>
            }
        }),
        Column::new("Personas", move |entry: &Entry| {
            if entry.people == 0 {
                view! { <span class="tabular-nums text-ink-muted">"0"</span> }.into_any()
            } else {
                view! {
                    <a
                        href=people_href(kind, entry)
                        aria-label=format!("Ver las personas de {}", entry.name)
                        class="font-semibold tabular-nums text-brand-700 underline underline-offset-2"
                    >
                        {entry.people}
                    </a>
                }
                .into_any()
            }
        })
        .width_rem(9.0),
    ];
    let empty = move || {
        let text = ui.search.get_untracked();
        view! {
            <EmptyState
                icon=IconName::Search
                title=format!("No hay {} que coincidan con «{}»", words.many, text.trim())
                description="Revisá cómo está escrito o borrá la búsqueda."
            />
        }
    };
    view! {
        <SearchInput value=ui.search label=words.search placeholder=words.search/>
        <p data-ajustes="resumen" class="text-sm text-ink-muted">
            <b class="font-semibold tabular-nums text-ink">{count}</b>
            {rest}
        </p>
        <DataTable
            rows=rows
            columns=columns
            row_key=|entry: &Entry| entry.id.to_string()
            caption=words.title
            row_actions=actions
            id=format!("ajustes-{}-tabla", kind.tab())
        >
            <TableEmpty slot>{empty()}</TableEmpty>
        </DataTable>
    }
    .into_any()
}

/// The menu of a row: edit it, delete it.
pub fn entry_actions(kind: Kind) -> Vec<MenuItem> {
    let words = words(kind);
    vec![
        MenuItem::new("editar", words.edit).with_icon(IconName::SquarePen),
        MenuItem::new("eliminar", words.remove)
            .with_icon(IconName::Trash)
            .danger(),
    ]
}

/// "No podés eliminar …" with what uses it, or "¿Eliminar …?" asked first.
#[component]
pub fn DeleteDialog(ui: ListUi) -> impl IntoView {
    let kind = ui.kind;
    let text = Memo::new(move |_| {
        ui.asking
            .with(|entry| entry.as_ref().map(|entry| delete_text(kind, entry)))
    });
    let title = Signal::derive(move || {
        text.with(|text| text.as_ref().map(|t| t.0.clone()).unwrap_or_default())
    });
    let in_use = move || text.with(|text| text.as_ref().is_some_and(|t| t.2));
    let busy = Signal::derive(move || ui.busy.get());
    let body = move || {
        view! {
            <p>{move || text.with(|text| text.as_ref().map(|t| t.1.clone()))}</p>
            {move || ui.failed.get().map(|message| view! {
                <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p>
            })}
        }
    };
    let answers = move || {
        let entry = ui.asking.get()?;
        Some(if in_use() {
            let link = (entry.people > 0).then(|| {
                view! {
                    <Button variant=ButtonVariant::Text href=people_href(kind, &entry)>
                        {format!("Ver {}", people_label(entry.people))}
                    </Button>
                }
            });
            view! {
                {link}
                <Button attr:data-autofocus="" on:click=move |_| ui.close()>"Entendido"</Button>
            }
            .into_any()
        } else {
            view! {
                <Button
                    variant=ButtonVariant::Text
                    disabled=busy
                    attr:data-autofocus=""
                    on:click=move |_| ui.close()
                >
                    "Cancelar"
                </Button>
                <Button
                    variant=ButtonVariant::Danger
                    icon=IconName::Trash
                    disabled=busy
                    on:click=move |_| ui.delete()
                >
                    {words(kind).remove}
                </Button>
            }
            .into_any()
        })
    };
    view! {
        <Dialog
            open=Signal::derive(move || ui.asking.with(Option::is_some))
            on_close=move |()| ui.close()
            title=title
            id=format!("ajustes-{}-eliminar", kind.tab())
        >
            {body}
            <DialogFooter slot>{answers}</DialogFooter>
        </Dialog>
    }
}

/// "la persona" or "las N personas".
fn people_label(count: u64) -> String {
    if count == 1 {
        "a la persona".to_owned()
    } else {
        format!("las {count} personas")
    }
}

// ---------------------------------------------------------------------------
// The full-screen form
// ---------------------------------------------------------------------------

/// The page of the full-screen form, over the shell: the close link, the
/// title (the page's only `<h1>`) and the form, once the entry it edits
/// arrived.
#[component]
pub fn CatalogForm(kind: Kind, target: Target) -> impl IntoView {
    keep_shell_inert();
    let words = words(kind);
    let title = match target {
        Target::New => words.new_title,
        Target::Edit(_) | Target::Unknown => words.edit_title,
    };
    let not_found = move || {
        view! {
            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                {words.not_found}
            </p>
        }
        .into_any()
    };
    let body = match target {
        Target::New => view! { <EntryForm kind entry=None draft=Draft::new(None)/> }.into_any(),
        Target::Unknown => not_found(),
        Target::Edit(id) => {
            let data = Resource::new(|| (), move |_| list_catalog(kind));
            view! {
                <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="h-80"/> }>
                    {move || Suspend::new(async move {
                        match data.await {
                            Ok(catalog) => {
                                match catalog.entries.into_iter().find(|entry| entry.id == id) {
                                    Some(entry) => {
                                        let draft = Draft::new(Some(&entry));
                                        view! { <EntryForm kind entry=Some(entry) draft/> }.into_any()
                                    }
                                    None => not_found(),
                                }
                            }
                            Err(err) => view! {
                                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                    {refusal_text(&err)}
                                </p>
                            }
                            .into_any(),
                        }
                    })}
                </Transition>
            }
            .into_any()
        }
    };
    view! {
        <section
            data-ajustes="ficha"
            aria-labelledby="ajustes-ficha-titulo"
            class="fixed inset-0 z-50 overflow-y-auto bg-canvas"
        >
            <header class="sticky top-0 z-10 flex items-center gap-3 border-b border-line bg-surface px-6 py-4">
                <IconButton
                    icon=IconName::X
                    label="Cerrar sin guardar"
                    variant=ButtonVariant::Text
                    href=list_href(kind)
                />
                <h1 id="ajustes-ficha-titulo" class="text-xl font-semibold text-ink">{title}</h1>
            </header>
            <div class="mx-auto w-full max-w-3xl px-6 py-8">{body}</div>
        </section>
    }
}

/// The draft of the form and what its last save answered.
#[derive(Clone, Copy)]
pub struct Draft {
    pub name: RwSignal<String>,
    pub description: RwSignal<String>,
    pub busy: RwSignal<bool>,
    /// Why the last save did not go through (not a taken name).
    pub failed: RwSignal<Option<String>>,
    /// A taken name, as it was sent (normalized, lower case), with its
    /// refusal: shown under the name while it is the one typed.
    pub taken: RwSignal<Option<(String, String)>>,
}

impl Draft {
    /// A draft of `entry` as stored, or a blank one.
    pub fn new(entry: Option<&Entry>) -> Self {
        Self {
            name: RwSignal::new(entry.map(|e| e.name.clone()).unwrap_or_default()),
            description: RwSignal::new(
                entry
                    .and_then(|e| e.description.clone())
                    .unwrap_or_default(),
            ),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            taken: RwSignal::new(None),
        }
    }

    fn input(self) -> EntryInput {
        EntryInput {
            name: self.name.get(),
            description: self.description.get(),
        }
    }

    /// The save of `sent` (a name) was refused with `message`: a taken
    /// name goes under the field, anything else above the answers.
    pub fn refused(self, kind: Kind, sent: &str, message: String) {
        if message.starts_with(kind.taken_prefix()) {
            self.taken
                .set(Some((normalize(sent).to_lowercase(), message)));
        } else {
            self.failed.set(Some(message));
        }
    }

    /// The refusal of the name typed, if it is the one found taken.
    fn name_error(self) -> Option<String> {
        let typed = self.name.with(|name| normalize(name).to_lowercase());
        self.taken.with(|taken| {
            taken
                .as_ref()
                .filter(|(said, _)| *said == typed)
                .map(|(_, message)| message.clone())
        })
    }
}

/// "Detalles": the name and the description, and the save.
#[component]
pub fn EntryForm(kind: Kind, entry: Option<Entry>, draft: Draft) -> impl IntoView {
    let words = words(kind);
    let id = entry.as_ref().map(|entry| entry.id);
    let held = entry.as_ref().map_or(0, |entry| entry.people);
    let Draft {
        name,
        description,
        busy,
        failed,
        ..
    } = draft;
    let name_error = Signal::derive(move || draft.name_error());
    // Usable with a name and a description that pass, not the one found
    // taken, and no save on its way.
    let blocked = Signal::derive(move || {
        check(kind, &draft.input()).is_err() || name_error.with(Option::is_some) || busy.get()
    });
    let navigate = use_navigate();
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if blocked.get_untracked() {
            return;
        }
        let sent = untrack(|| draft.input());
        busy.set(true);
        failed.set(None);
        let navigate = navigate.clone();
        leptos::task::spawn_local(async move {
            let name = sent.name.clone();
            let result = save_catalog_entry(kind, id, sent).await;
            // The form may be gone when the answer arrives.
            if busy.try_set(false).is_some() {
                return;
            }
            match result {
                Ok(_) => navigate(&list_href(kind), Default::default()),
                Err(err) => draft.refused(kind, &name, refusal_text(&err)),
            }
        });
    };
    let note = (id.is_some() && held > 0).then(|| {
        let who = match (kind, held) {
            (Kind::Area, 1) => "1 persona está en esta área.".to_owned(),
            (Kind::Area, n) => format!("{n} personas están en esta área."),
            (Kind::Position, 1) => "1 persona tiene este puesto.".to_owned(),
            (Kind::Position, n) => format!("{n} personas tienen este puesto."),
            (Kind::Location, 1) => "1 persona está en esta sede.".to_owned(),
            (Kind::Location, n) => format!("{n} personas están en esta sede."),
        };
        view! {
            <p data-ajustes="aviso-renombre" class="flex items-start gap-2 rounded-control bg-surface-muted px-4 py-3 text-sm text-ink-muted">
                <Icon name=IconName::Users size=16 class="mt-0.5 shrink-0"/>
                <span>
                    {format!(
                        "{who} Si le cambiás el nombre, lo ven con el nombre nuevo en su perfil y en \
                         los filtros."
                    )}
                </span>
            </p>
        }
    });
    let failure = move || {
        failed.get().map(|message| {
            view! {
                <p role="alert" class="flex items-center gap-2 text-sm font-medium text-danger-fg">
                    <Icon name=IconName::CircleAlert size=16 class="shrink-0"/>
                    {message}
                </p>
            }
        })
    };
    let field_id = format!("ajustes-{}-nombre", kind.form_key());
    let description_id = format!("ajustes-{}-descripcion", kind.form_key());
    view! {
        <form
            data-ajustes="detalles"
            aria-labelledby="ajustes-detalles"
            class="flex flex-col gap-5 rounded-card border border-line bg-surface p-6 shadow-card"
            on:submit=on_submit
        >
            <h2 id="ajustes-detalles" class="border-b border-line pb-4 text-2xl font-bold text-ink">
                "Detalles"
            </h2>
            <TextField
                label=words.name_label
                value=name
                id=field_id
                required=true
                max_length=MAX_NAME_CHARS
                with_counter=true
                autocomplete="off"
                error=name_error
            />
            <TextAreaField
                label="Descripción"
                value=description
                id=description_id
                optional=true
                max_length=MAX_DESCRIPTION_CHARS
                rows=3
            />
            {note}
            {failure}
            <div class="flex justify-end gap-3">
                <Button variant=ButtonVariant::Text href=list_href(kind)>"Cancelar"</Button>
                <Button kind=ButtonType::Submit disabled=blocked>
                    {move || match (busy.get(), id) {
                        (true, _) => "Guardando…",
                        (false, None) => words.submit_new,
                        (false, Some(_)) => "Guardar cambios",
                    }}
                </Button>
            </div>
        </form>
    }
}

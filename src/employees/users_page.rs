//! The list of `/admin/usuarios` (S1 and S2 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T2 and T3), after
//! `design/usuarios-roles-ajustes/01-usuarios-lista.html` and built with
//! [`crate::ui`]: "Filtrar por" Estado, Área, Puesto and Sede, the CSV of the
//! padrón with those filters, the search, the total, the table (name and
//! email, creation and hire dates, the state with its date and the help
//! that explains the three, a menu per row) and "Cargar más".
//!
//! Everything comes from [`super::users`]; the URL holds the search and the
//! filters, so a reload, Back and Forward or a shared link show the same
//! list. The page owns what a refetch must not rebuild (the search input,
//! the open popup, the rows "Cargar más" appended, the confirmation and
//! the messages); the table is rebuilt from each answer and writes nothing
//! when it mounts. "Cargar más" asks for the rows after the last one shown
//! ([`super::users::UsersCursor`]), and the download of a list over
//! [`super::users::MAX_CSV_ROWS`] people says to narrow it instead.
//!
//! The row menu offers "Ver perfil" (the profile, [`super::profile_page`]),
//! an access link where
//! the server issues one ([`row_actions`]: "Restablecer contraseña" or
//! "Copiar enlace de nuevo", T10b, [`super::access_page`]), and
//! "Desactivar usuario" or "Reactivar usuario", which ask first and go
//! through the existing server functions with their own rules.

use chrono::NaiveDate;
use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;
use uuid::Uuid;

use super::access_page::{invitation_text, row_dialog, AccessUi};
use super::profile_page::{profile_href, Section};
use super::users::{
    filename, list_users, user_filters, FilterOptions, UserRow, UserState, UsersInput, UsersPage,
    UsersQuery, CSV_TOO_MANY, MAX_CSV_ROWS, PAGE_HREF,
};
use super::{deactivate_employee, future_leave_to_cancel, reactivate_employee};
use crate::attendance::clock::refusal_text;
use crate::leaves::offboarding::{confirmation_text, FutureLeave};
use crate::permissions::{held, Permission};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Column, DataTable, EmptyState, Icon, IconButton, IconName,
    LoadMoreFooter, MenuItem, PersonCell, RowActions, SearchInput, Skeleton, SkeletonKind,
    SortState, StatusPill, TableEmpty, ToastRegion, Toasts,
};

/// Which floating part of the list is open (one at a time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    States,
    Areas,
    Positions,
    Locations,
    /// The help of the Estado column.
    Help,
}

/// A row action waiting for its confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pending {
    Deactivate { id: Uuid, name: String },
    Reactivate { id: Uuid, name: String },
}

/// What the list remembers while it is on screen, above the table a
/// refetch rebuilds.
#[derive(Clone, Copy)]
pub struct Ui {
    /// What the server is asked for (from the URL).
    pub input: Memo<UsersInput>,
    pub popup: RwSignal<Option<Popup>>,
    /// The search as it is typed (the URL follows it).
    pub search: RwSignal<String>,
    /// The rows "Cargar más" appended after the first page.
    pub more: RwSignal<Vec<UserRow>>,
    pub loading_more: RwSignal<bool>,
    pub more_failed: RwSignal<Option<String>>,
    /// Bumped after a deactivation, a reactivation or an invitation: the
    /// list is read again.
    pub refresh: RwSignal<u64>,
    pub pending: RwSignal<Option<Pending>>,
    /// The deactivation's count of leave, with the legajo it is about.
    pub leave: RwSignal<Option<(Uuid, Result<FutureLeave, String>)>>,
    pub busy: RwSignal<bool>,
    pub failed: RwSignal<Option<String>>,
    pub confirm_box: NodeRef<html::Div>,
    /// The dialogs of the access links (the page's; an invitation reads
    /// the list again through its `refresh`, which is this one's).
    pub access: AccessUi,
    pub toasts: Toasts,
}

impl Ui {
    pub fn new(input: Memo<UsersInput>, search: String, access: AccessUi) -> Self {
        Self {
            input,
            popup: RwSignal::new(None),
            search: RwSignal::new(search),
            more: RwSignal::new(Vec::new()),
            loading_more: RwSignal::new(false),
            more_failed: RwSignal::new(None),
            refresh: access.refresh,
            pending: RwSignal::new(None),
            leave: RwSignal::new(None),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            confirm_box: NodeRef::new(),
            access,
            toasts: Toasts::new(),
        }
    }

    fn close(self) {
        self.popup.set(None);
    }

    /// Opens the confirmation of `pending` (and, for a deactivation, asks
    /// how much leave it cancels).
    fn ask(self, pending: Pending) {
        self.failed.set(None);
        self.leave.set(None);
        if let Pending::Deactivate { id, .. } = &pending {
            let id = *id;
            leptos::task::spawn_local(async move {
                let answer = future_leave_to_cancel(id.to_string())
                    .await
                    .map_err(|err| refusal_text(&err));
                // The confirmation may be closed, or about another person.
                let still = self.pending.try_with_untracked(|pending| {
                    matches!(pending, Some(Pending::Deactivate { id: open, .. }) if *open == id)
                });
                if still == Some(true) {
                    self.leave.try_set(Some((id, answer)));
                }
            });
        }
        self.pending.set(Some(pending));
        let target = self.confirm_box;
        request_animation_frame(move || {
            if let Some(element) = target.get_untracked() {
                let _ = element.focus();
            }
        });
    }
}

/// The text the search input must take from the URL's `wanted` search,
/// [`crate::control_horario::page::search_to_restore`]: never an equal
/// write, which would wake the rows of a table being replaced.
fn follow_search(url: Memo<UsersQuery>, search: RwSignal<String>) {
    let wanted = move || url.with(|query| query.search.clone());
    let restore = move |wanted: String| {
        if let Some(text) = search.with_untracked(|current| {
            crate::control_horario::page::search_to_restore(current, &wanted)
        }) {
            search.set(text);
        }
    };
    let url_search = Memo::new(move |_| wanted());
    Effect::new(move |_| restore(url_search.get()));
    // Back and Forward restore it even when the URL did not change (text
    // typed before the debounce is in no history entry).
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::popstate, move |_| {
            restore(untrack(wanted));
        });
        on_cleanup(move || listener.remove());
    });
}

/// Navigates to `query` without scrolling.
fn go(navigate: &impl Fn(&str, NavigateOptions), query: &UsersQuery, replace: bool) {
    navigate(
        &query.href(),
        NavigateOptions {
            scroll: false,
            replace,
            ..Default::default()
        },
    );
}

/// The list: toolbar, search, confirmation, table and footer.
#[component]
pub fn UsersDirectory(
    /// The page's dialogs of the access links.
    access: AccessUi,
) -> AnyView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(UsersQuery::from_params));
    let input = Memo::new(move |_| url.with(UsersQuery::input));
    let ui = Ui::new(input, url.with_untracked(|url| url.search.clone()), access);
    follow_search(url, ui.search);
    // Another query or a refresh starts again from the first page.
    Effect::new(move |_| {
        input.track();
        ui.refresh.track();
        if ui.more.with_untracked(|more| !more.is_empty()) {
            ui.more.set(Vec::new());
        }
        if ui.more_failed.with_untracked(Option::is_some) {
            ui.more_failed.set(None);
        }
    });
    let data = Resource::new(
        move || (input.get(), ui.refresh.get()),
        |(input, _)| list_users(input, None),
    );
    // The options of Área, Puesto and Sede: asked from the browser once the page
    // is up (never on the server), read only when a filter opens.
    let options = LocalResource::new(user_filters);
    let options = Signal::derive(move || options.get().and_then(Result::ok));
    let on_download = Callback::new(move |()| {
        let (message, goes) = match data.get_untracked() {
            Some(Ok(page)) if page.total > MAX_CSV_ROWS as u64 => (CSV_TOO_MANY.to_owned(), false),
            Some(Ok(page)) => (download_message(&page), true),
            _ => ("Descargando el CSV de usuarios.".to_owned(), true),
        };
        ui.toasts.push(message, None);
        goes
    });
    let navigate = use_navigate();
    let on_search = Callback::new(move |text: String| {
        // Typed over or restored by Back/Forward: this write is stale.
        if ui.search.with_untracked(|current| *current != text) {
            return;
        }
        let query = UsersQuery {
            search: text,
            ..url.get_untracked()
        };
        go(&navigate, &query, true);
    });
    view! {
        <section
            aria-label="Listado de usuarios"
            data-usuarios="listado"
            class="rounded-card border border-line bg-surface p-5 shadow-card"
        >
            <Toolbar url ui options on_download/>
            <SearchInput
                value=ui.search
                label="Buscar por nombre o email"
                placeholder="Buscar por nombre o email…"
                on_search
                debounce_ms=300
            />
            <Confirmation ui/>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=5 columns=5 class="mt-5"/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(page) => view! { <Listing page url ui/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="mt-5 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        </section>
        <ToastRegion toasts=ui.toasts/>
    }
    .into_any()
}

/// What the download says: the file and how many rows it carries.
pub fn download_message(page: &UsersPage) -> String {
    let noun = if page.total == 1 {
        "usuario"
    } else {
        "usuarios"
    };
    format!(
        "Descargando {} con {} {noun} del listado.",
        filename(page.today),
        page.total
    )
}

/// "Cantidad total: N usuarios".
fn total_noun(total: u64) -> &'static str {
    if total == 1 {
        "usuario"
    } else {
        "usuarios"
    }
}

// ---------------------------------------------------------------------------
// Toolbar
// ---------------------------------------------------------------------------

/// "Filtrar por:" Estado, Área, Puesto, Sede and the CSV.
#[component]
pub fn Toolbar(
    url: Memo<UsersQuery>,
    ui: Ui,
    /// The options of Área, Puesto and Sede (`None` while they load).
    options: Signal<Option<FilterOptions>>,
    /// Called when the CSV link is pressed: `false` keeps the browser from
    /// following it (the list is over the CSV's cap).
    on_download: Callback<(), bool>,
) -> AnyView {
    let states = Signal::derive(|| {
        Some(
            UserState::ALL
                .iter()
                .map(|state| Choice {
                    value: state.slug().to_owned(),
                    label: state.label().to_owned(),
                    count: None,
                })
                .collect::<Vec<_>>(),
        )
    });
    let facets = move |pick: fn(&FilterOptions) -> &Vec<super::users::Facet>| {
        Signal::derive(move || {
            options.with(|options| {
                options.as_ref().map(|options| {
                    pick(options)
                        .iter()
                        .map(|facet| Choice {
                            value: facet.value.clone(),
                            label: facet.label.clone(),
                            count: Some(facet.count),
                        })
                        .collect::<Vec<_>>()
                })
            })
        })
    };
    view! {
        <div role="group" aria-label="Filtros" class="relative mb-4 flex flex-wrap items-center gap-3">
            <span class="text-sm font-medium text-ink-muted">"Filtrar por:"</span>
            <span class="flex-1"></span>
            <FilterMenu
                popup=Popup::States
                title="Estado"
                id="usuarios-estado"
                options=states
                chosen=Signal::derive(move || url.with(|url| url.states.iter().map(|s| s.slug().to_owned()).collect()))
                apply=Callback::new(move |values: Vec<String>| UsersQuery {
                    states: values.iter().filter_map(|value| UserState::parse(value)).collect(),
                    ..url.get_untracked()
                })
                ui
            />
            <FilterMenu
                popup=Popup::Areas
                title="Área"
                id="usuarios-area"
                options=facets(|options| &options.areas)
                chosen=Signal::derive(move || url.with(|url| url.areas.clone()))
                apply=Callback::new(move |values: Vec<String>| UsersQuery {
                    areas: values,
                    ..url.get_untracked()
                })
                find="Buscar área"
                ui
            />
            <FilterMenu
                popup=Popup::Positions
                title="Puesto"
                id="usuarios-puesto"
                options=facets(|options| &options.positions)
                chosen=Signal::derive(move || url.with(|url| url.positions.clone()))
                apply=Callback::new(move |values: Vec<String>| UsersQuery {
                    positions: values,
                    ..url.get_untracked()
                })
                find="Buscar puesto"
                at_end=true
                ui
            />
            <FilterMenu
                popup=Popup::Locations
                title="Sede"
                id="usuarios-sede"
                options=facets(|options| &options.locations)
                chosen=Signal::derive(move || url.with(|url| url.locations.clone()))
                apply=Callback::new(move |values: Vec<String>| UsersQuery {
                    locations: values,
                    ..url.get_untracked()
                })
                find="Buscar sede"
                at_end=true
                ui
            />
            {move || {
                let href = url.get().export_href();
                view! {
                    <IconButton
                        icon=IconName::Download
                        label="Descargar CSV con los filtros aplicados"
                        variant=ButtonVariant::Primary
                        href=href
                        attr:download=""
                        attr:data-usuarios="descargar"
                        on:click=move |ev: leptos::ev::MouseEvent| {
                            if !on_download.run(()) {
                                ev.prevent_default();
                            }
                        }
                    />
                }
            }}
        </div>
    }
    .into_any()
}

/// One option of a filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    /// How many legajos have it (Área, Puesto and Sede).
    pub count: Option<u64>,
}

/// A filter button and its list of checkboxes with "Limpiar" and
/// "Aplicar": what is chosen reaches the URL with "Aplicar".
#[component]
fn FilterMenu(
    popup: Popup,
    title: &'static str,
    id: &'static str,
    options: Signal<Option<Vec<Choice>>>,
    /// The values the URL has on.
    chosen: Signal<Vec<String>>,
    /// The query with these values on.
    apply: Callback<Vec<String>, UsersQuery>,
    /// The label of the search inside the list (none when absent).
    #[prop(optional)]
    find: Option<&'static str>,
    /// Its list ends where the button ends ([`Floating`]).
    #[prop(optional)]
    at_end: bool,
    ui: Ui,
) -> AnyView {
    let picked = RwSignal::new(chosen.get_untracked());
    let typed = RwSignal::new(String::new());
    let open = Signal::derive(move || ui.popup.get() == Some(popup));
    let navigate = use_navigate();
    let send = move |values: Vec<String>| {
        ui.close();
        go(&navigate, &apply.run(values), false);
    };
    let label = format!("Filtrar por {}", title.to_lowercase());
    let badge = move || {
        let on = chosen.with(Vec::len);
        (on > 0).then(|| {
            view! {
                <span class="inline-flex min-w-5 justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold tabular-nums text-on-brand">
                    {on}
                    <span class="sr-only">{if on == 1 { " elegido" } else { " elegidos" }}</span>
                </span>
            }
        })
    };
    let list = move || {
        let needle = typed.with(|text| text.trim().to_lowercase());
        match options.get() {
            None => view! { <p class="px-4 py-3 text-sm text-ink-muted">"Cargando…"</p> }.into_any(),
            Some(choices) if choices.is_empty() => {
                view! { <p class="px-4 py-3 text-sm text-ink-muted">"No hay opciones para elegir."</p> }.into_any()
            }
            Some(choices) => choices
                .into_iter()
                .filter(|choice| needle.is_empty() || choice.label.to_lowercase().contains(&needle))
                .enumerate()
                .map(|(at, choice)| {
                    let input_id = format!("{id}-{at}");
                    let label_for = input_id.clone();
                    let value = choice.value.clone();
                    let checked = {
                        let value = value.clone();
                        move || picked.with(|picked| picked.contains(&value))
                    };
                    view! {
                        <label
                            for=label_for
                            class="flex min-h-10 cursor-pointer items-center gap-2.5 rounded-control px-2 py-2 text-base text-ink hover:bg-surface-muted"
                        >
                            <input
                                type="checkbox"
                                id=input_id
                                class="size-4.5 shrink-0 accent-brand-600"
                                prop:checked=checked
                                on:change=move |ev| {
                                    let on = event_target_checked(&ev);
                                    let value = value.clone();
                                    picked.update(|picked| {
                                        picked.retain(|seen| *seen != value);
                                        if on {
                                            picked.push(value);
                                        }
                                    });
                                }
                            />
                            <span class="min-w-0 flex-1">{choice.label}</span>
                            {choice.count.map(|count| view! {
                                <small class="text-sm tabular-nums text-ink-muted">{count}</small>
                            })}
                        </label>
                    }
                })
                .collect_view()
                .into_any(),
        }
    };
    view! {
        <div class="inline-flex lg:relative">
            <Button
                variant=ButtonVariant::Outline
                attr:id=format!("{id}-boton")
                attr:data-usuarios=id
                attr:aria-haspopup="dialog"
                attr:aria-expanded=move || if open.get() { "true" } else { "false" }
                on:click=move |_| {
                    if open.get_untracked() {
                        ui.close();
                    } else {
                        picked.set(chosen.get_untracked());
                        typed.set(String::new());
                        ui.popup.set(Some(popup));
                    }
                }
            >
                {title}
                {badge}
                <Icon name=IconName::ChevronDown size=16/>
            </Button>
            <Floating open ui at_end label=label.clone()>
                {find.map(|find| view! {
                    <div class="px-3 pt-3 pb-1">
                        <SearchInput value=typed label=find placeholder=find/>
                    </div>
                })}
                <fieldset class="flex max-h-72 flex-col gap-0.5 overflow-y-auto p-2">
                    <legend class="sr-only">{title}</legend>
                    {list}
                </fieldset>
                <div class="flex gap-3 border-t border-line p-3">
                    <Button
                        variant=ButtonVariant::Text
                        class="flex-1"
                        on:click={
                            let send = send.clone();
                            move |_| send(Vec::new())
                        }
                    >
                        "Limpiar"
                    </Button>
                    <Button
                        class="flex-1"
                        on:click={
                            let send = send.clone();
                            move |_| send(picked.get_untracked())
                        }
                    >
                        "Aplicar"
                    </Button>
                </div>
            </Floating>
        </div>
    }
    .into_any()
}

/// A floating panel: a press outside or Escape closes it. From `lg` it is
/// under its trigger, starting where it starts or, `at_end`, ending where it
/// ends (the last filters are too near the edge of the screen). Below, the
/// filters may wrap to any place of the row, so it is under the toolbar, at
/// its right edge and never wider than it.
#[component]
fn Floating(
    open: Signal<bool>,
    ui: Ui,
    at_end: bool,
    label: String,
    children: ChildrenFn,
) -> impl IntoView {
    let from_lg = if at_end {
        "lg:w-76"
    } else {
        "lg:right-auto lg:left-0 lg:w-76"
    };
    let class = format!(
        "absolute top-full right-0 z-40 mt-2 w-full max-w-76 rounded-control border \
         border-line bg-surface shadow-overlay {from_lg}"
    );
    move || {
        open.get().then(|| {
            view! {
                <div class="fixed inset-0 z-30" aria-hidden="true" on:click=move |_| ui.close()></div>
                <div
                    role="dialog"
                    aria-label=label.clone()
                    class=class.clone()
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ui.close();
                        }
                    }
                >
                    {children()}
                </div>
            }
        })
    }
}

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

const DATE_FORMAT: &str = "%d/%m/%Y";

fn date(day: NaiveDate) -> String {
    day.format(DATE_FORMAT).to_string()
}

/// The keys of a row's menu ([`row_actions`]), which the profile's
/// "Acciones sobre el usuario" shares ([`super::profile_page`]): "Ver
/// perfil", "Restablecer contraseña", "Copiar enlace de nuevo", "Desactivar
/// usuario", "Reactivar usuario".
pub const ROW_PROFILE: &str = "perfil";
pub const ROW_RESET: &str = "restablecer";
pub const ROW_LINK: &str = "enlace";
pub const ROW_DEACTIVATE: &str = "desactivar";
pub const ROW_REACTIVATE: &str = "reactivar";

/// The menu of a row: the profile, an access link where the server would
/// issue one for whoever holds `usuarios.editar` (`editor`), and the change
/// of state it allows. Someone who signed in gets "Restablecer
/// contraseña" (a legajo without an account has nothing to reset); someone
/// who never did, "Copiar enlace de nuevo" with where their invitation
/// stands (03 `#sin-ingresar`); a deactivated person, no link.
pub fn row_actions(row: &UserRow, editor: bool) -> Vec<MenuItem> {
    let link = match row.state {
        _ if !editor => None,
        UserState::Active if row.has_account => {
            Some(MenuItem::new(ROW_RESET, "Restablecer contraseña").with_icon(IconName::Key))
        }
        UserState::NotSignedIn if row.has_account => {
            let item = MenuItem::new(ROW_LINK, "Copiar enlace de nuevo").with_icon(IconName::Link);
            Some(match invitation_text(row.invitation) {
                Some(text) => item.with_detail(format!("{text}.")),
                None => item,
            })
        }
        UserState::Active | UserState::NotSignedIn | UserState::Inactive => None,
    };
    let change = match row.state {
        UserState::Inactive => {
            MenuItem::new(ROW_REACTIVATE, "Reactivar usuario").with_icon(IconName::RotateCcw)
        }
        UserState::Active | UserState::NotSignedIn => {
            MenuItem::new(ROW_DEACTIVATE, "Desactivar usuario")
                .with_icon(IconName::X)
                .danger()
        }
    };
    let mut items = vec![MenuItem::new(ROW_PROFILE, "Ver perfil").with_icon(IconName::User)];
    items.extend(link);
    items.push(change);
    items
}

/// The header of the Estado column with its help.
#[component]
fn StateHeader(ui: Ui) -> AnyView {
    let open = Signal::derive(move || ui.popup.get() == Some(Popup::Help));
    view! {
        <div class="relative inline-flex items-center gap-1.5">
            "Estado"
            <button
                type="button"
                id="usuarios-estado-ayuda"
                aria-label="Qué significa cada estado"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-describedby=move || open.get().then_some("usuarios-estado-tip")
                class="inline-flex size-7 items-center justify-center rounded-pill text-ink-muted transition-colors hover:bg-line hover:text-ink focus-visible:outline-2 focus-visible:outline-brand-600"
                on:click=move |_| {
                    if open.get_untracked() {
                        ui.close();
                    } else {
                        ui.popup.set(Some(Popup::Help));
                    }
                }
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    if ev.key() == "Escape" && open.get_untracked() {
                        ev.prevent_default();
                        ui.close();
                    }
                }
                on:blur=move |_| {
                    if open.get_untracked() {
                        ui.close();
                    }
                }
            >
                <Icon name=IconName::CircleHelp size=18/>
            </button>
            {move || open.get().then(|| view! {
                <div
                    role="tooltip"
                    id="usuarios-estado-tip"
                    class="absolute top-full left-0 z-40 mt-2 w-80 rounded-control bg-ink px-4 py-3 text-left text-sm font-normal whitespace-normal text-surface shadow-overlay"
                >
                    <ul class="flex flex-col gap-1.5">
                        <li><b class="font-semibold">"Activo:"</b>" ya entró a Nexo, o su legajo no tiene cuenta para entrar."</li>
                        <li><b class="font-semibold">"Sin ingresar:"</b>" tiene una cuenta creada, pero todavía no entró nunca."</li>
                        <li><b class="font-semibold">"Desactivado:"</b>" no puede entrar; sus datos y su historial se conservan."</li>
                        <li>"La fecha es la del último cambio de estado."</li>
                    </ul>
                </div>
            })}
        </div>
    }
    .into_any()
}

/// The columns of the table, in the artboard's order.
fn columns(ui: Ui) -> Vec<Column<UserRow>> {
    vec![
        Column::new("Nombre", |row: &UserRow| {
            view! { <PersonCell name=row.full_name() subtitle=row.email.clone()/> }
        }),
        Column::new("Fecha de creación", |row: &UserRow| {
            view! { <span class="tabular-nums">{date(row.created_on)}</span> }
        })
        .sortable("creacion")
        .header_view(|| {
            view! {
                // `relative` keeps its hidden text inside the table's scroll.
                <span class="relative inline-flex items-center gap-1.5 text-ink">
                    "Fecha de creación"
                    <Icon name=IconName::ChevronDown size=14 class="shrink-0"/>
                    <span class="sr-only">", de la más nueva a la más vieja"</span>
                </span>
            }
        })
        .width_rem(11.5),
        Column::new("Fecha de ingreso", |row: &UserRow| {
            view! { <span class="tabular-nums">{date(row.hire_date)}</span> }
        })
        .width_rem(11.5),
        Column::new("Estado", |row: &UserRow| {
            let state = row.state;
            view! {
                <span class="flex flex-col items-start gap-1">
                    <StatusPill tone=state.tone()>{state.label()}</StatusPill>
                    // `relative`, as in the header of "Fecha de creación".
                    <small class="relative text-sm tabular-nums text-ink-muted">
                        <span class="sr-only">"desde el "</span>
                        {date(row.state_since)}
                    </small>
                </span>
            }
        })
        .header_view(move || view! { <StateHeader ui/> })
        .width_rem(11.0),
    ]
}

/// The total, the table and its footer for one answer of the server.
#[component]
pub fn Listing(page: UsersPage, url: Memo<UsersQuery>, ui: Ui) -> AnyView {
    let UsersPage { rows, total, .. } = page;
    let first = StoredValue::new(rows);
    let rows = Signal::derive(move || {
        let mut rows = first.get_value();
        ui.more.with(|more| rows.extend(more.iter().cloned()));
        rows
    });
    let shown = Signal::derive(move || rows.with(Vec::len));
    let query = use_query_map();
    let navigate = use_navigate();
    let on_select = move |key: String, action: String| {
        let Ok(id) = Uuid::parse_str(&key) else {
            return;
        };
        let Some(row) = rows.with_untracked(|rows| rows.iter().find(|row| row.id == id).cloned())
        else {
            return;
        };
        let name = row.full_name();
        match action.as_str() {
            ROW_PROFILE => navigate(
                &profile_href(&query.get_untracked(), id, Section::General, None),
                Default::default(),
            ),
            ROW_DEACTIVATE => ui.ask(Pending::Deactivate { id, name }),
            ROW_REACTIVATE => ui.ask(Pending::Reactivate { id, name }),
            other => {
                if let Some(dialog) = row_dialog(other, &row) {
                    ui.access.dialog.set(Some(dialog));
                }
            }
        }
    };
    // What the shell brought: the menus offer the links only to who may
    // issue them.
    let editor = held().has(Permission::UsersEdit);
    let actions = RowActions::new(move |row: &UserRow| row_actions(row, editor), on_select)
        .label(|row: &UserRow| format!("Acciones de {}", row.full_name()));
    let on_more = Callback::new(move |()| {
        if let Some(last) = rows.with_untracked(|rows| rows.last().map(UserRow::cursor)) {
            load_more(ui, last);
        }
    });
    let empty = move || empty_state(&url.get_untracked());
    view! {
        <p aria-live="polite" class="mt-5 mb-3 text-base text-ink" data-usuarios="total">
            "Cantidad total: "
            <b class="font-semibold tabular-nums">{total}</b>
            {format!(" {}", total_noun(total))}
        </p>
        <DataTable
            rows=rows
            columns=columns(ui)
            row_key=|row: &UserRow| row.id.to_string()
            caption="Usuarios"
            sort=Signal::derive(|| Some(SortState::descending("creacion")))
            row_actions=actions
            id="usuarios-tabla"
        >
            <TableEmpty slot>{empty()}</TableEmpty>
        </DataTable>
        {move || ui.loading_more.get().then(|| view! {
            <Skeleton kind=SkeletonKind::List rows=3 label="Cargando más usuarios…" class="mt-2"/>
        })}
        {move || ui.more_failed.get().map(|message| view! {
            <p role="alert" class="mt-3 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">{message}</p>
        })}
        {(total > 0).then(|| view! {
            <LoadMoreFooter
                shown=shown
                total=Signal::stored(total as usize)
                on_load_more=on_more
                loading=ui.loading_more
                end_message="No hay más usuarios"
            />
        })}
    }
    .into_any()
}

/// The empty table: nothing matches the search or the filters, or the
/// company has nobody yet.
fn empty_state(query: &UsersQuery) -> AnyView {
    if !query.narrowed() {
        return view! {
            <EmptyState
                icon=IconName::Users
                title="Todavía no hay usuarios"
                description="Sumá a la primera persona con Nuevo usuario."
            />
        }
        .into_any();
    }
    let search = query.search.trim();
    let title = if search.is_empty() {
        "No hay usuarios que coincidan con los filtros".to_owned()
    } else {
        format!("No hay usuarios que coincidan con «{search}»")
    };
    view! {
        <EmptyState
            icon=IconName::Search
            title=title
            description="Revisá cómo está escrito el nombre o el email, o sacá algún filtro para buscar en toda la organización."
            action_label="Limpiar búsqueda y filtros"
            action_href=PAGE_HREF
        />
    }
    .into_any()
}

/// Asks the server for the rows right after `last` (the last one shown) and
/// appends them, unless the query or a refresh changed meanwhile.
fn load_more(ui: Ui, last: super::users::UsersCursor) {
    if ui.loading_more.get_untracked() {
        return;
    }
    let input = ui.input.get_untracked();
    let refresh = ui.refresh.get_untracked();
    ui.loading_more.set(true);
    ui.more_failed.set(None);
    leptos::task::spawn_local(async move {
        let answer = list_users(input.clone(), Some(last)).await;
        let current = ui.input.try_with_untracked(|now| *now == input) == Some(true)
            && ui.refresh.try_get_untracked() == Some(refresh);
        if current {
            match answer {
                Ok(page) => {
                    ui.more.try_update(|more| {
                        for row in page.rows {
                            // Two answers for the same last row: never twice.
                            if !more.iter().any(|seen| seen.id == row.id) {
                                more.push(row);
                            }
                        }
                    });
                }
                Err(err) => {
                    ui.more_failed.try_set(Some(refusal_text(&err)));
                }
            }
        }
        ui.loading_more.try_set(false);
    });
}

// ---------------------------------------------------------------------------
// The confirmation of a row action
// ---------------------------------------------------------------------------

/// "¿Desactivar a …?" or "¿Reactivar a …?": what changes, "Volver" and the
/// action, through the existing server functions.
#[component]
pub fn Confirmation(ui: Ui) -> impl IntoView {
    move || {
        let pending = ui.pending.get()?;
        let (id, name, deactivating) = match &pending {
            Pending::Deactivate { id, name } => (*id, name.clone(), true),
            Pending::Reactivate { id, name } => (*id, name.clone(), false),
        };
        let title = if deactivating {
            format!("¿Desactivar a {name}?")
        } else {
            format!("¿Reactivar a {name}?")
        };
        let detail = move || {
            if !deactivating {
                return "Vuelve a poder ingresar a Nexo. Las solicitudes de licencia que se \
                        cancelaron al desactivarlo no se restauran."
                    .to_owned();
            }
            ui.leave.with(|leave| match leave {
                Some((about, Ok(future))) if *about == id => format!(
                    "Deja de poder ingresar a Nexo y se cierran sus sesiones. {}",
                    confirmation_text(future)
                ),
                Some((about, Err(reason))) if *about == id => reason.clone(),
                _ => "Revisando sus solicitudes de licencia…".to_owned(),
            })
        };
        let blocked = Signal::derive(move || {
            ui.busy.get()
                || (deactivating
                    && !ui
                        .leave
                        .with(|leave| matches!(leave, Some((about, Ok(_))) if *about == id)))
        });
        let act = {
            let name = name.clone();
            move |_| confirm(ui, id, name.clone(), deactivating)
        };
        Some(view! {
            <div
                node_ref=ui.confirm_box
                tabindex="-1"
                role="alertdialog"
                aria-labelledby="usuarios-confirmar-titulo"
                aria-describedby="usuarios-confirmar-detalle"
                data-usuarios=if deactivating { "confirmar-baja" } else { "confirmar-alta" }
                class="mt-4 flex flex-col gap-3 rounded-card border border-line bg-surface p-4 shadow-card focus-visible:outline-2 focus-visible:outline-brand-600"
            >
                <div>
                    <p id="usuarios-confirmar-titulo" class="text-base font-semibold text-ink">{title}</p>
                    <p id="usuarios-confirmar-detalle" class="text-sm text-ink-muted">{detail}</p>
                </div>
                {move || ui.failed.get().map(|message| view! {
                    <p role="alert" class="text-sm text-danger-fg">{message}</p>
                })}
                <div class="flex flex-wrap justify-end gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        disabled=Signal::derive(move || ui.busy.get())
                        on:click=move |_| ui.pending.set(None)
                    >
                        "Volver"
                    </Button>
                    <Button
                        variant=if deactivating { ButtonVariant::Danger } else { ButtonVariant::Primary }
                        size=ButtonSize::Sm
                        disabled=blocked
                        on:click=act
                    >
                        {if deactivating { "Sí, desactivar" } else { "Sí, reactivar" }}
                    </Button>
                </div>
            </div>
        })
    }
}

/// Runs the confirmed action; on success the list is read again and a
/// message says what happened.
fn confirm(ui: Ui, id: Uuid, name: String, deactivating: bool) {
    if ui.busy.get_untracked() {
        return;
    }
    ui.busy.set(true);
    ui.failed.set(None);
    leptos::task::spawn_local(async move {
        let outcome = if deactivating {
            deactivate_employee(id.to_string()).await.map(|cancelled| {
                let help = match cancelled {
                    0 => None,
                    1 => Some("Se canceló 1 solicitud de licencia futura.".to_owned()),
                    n => Some(format!(
                        "Se cancelaron {n} solicitudes de licencia futuras."
                    )),
                };
                (format!("Desactivaste a {name}."), help)
            })
        } else {
            reactivate_employee(id.to_string())
                .await
                .map(|()| (format!("Reactivaste a {name}."), None))
        };
        // The list may be gone by now (the legajo form opened).
        if ui.busy.try_get_untracked().is_none() {
            return;
        }
        match outcome {
            Ok((title, help)) => {
                ui.pending.set(None);
                ui.refresh.update(|n| *n += 1);
                ui.toasts.push(title, help);
            }
            Err(err) => ui.failed.set(Some(refusal_text(&err))),
        }
        ui.busy.set(false);
    });
}

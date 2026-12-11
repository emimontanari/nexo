//! The "Repositorio de turnos" of the admin console (`/admin/turnos`, S10
//! and S14 of `odd/tasks/asistencia.md`): two tabs, "Turnos individuales"
//! and "Plantillas de turnos". The first one lists "Turnos creados" with a
//! search by name and "Crear turno": one row per shift with its colour as
//! the outline, its name, its time ranges, its scheduled hours and a menu
//! to edit or remove it. Create and edit live in [`super::editor`].
//!
//! Removing asks first, inside the page. A shift no assignment uses is
//! deleted; one that is in use is archived instead (no longer offered, kept
//! for the assignments that point at it), and an archived one can be
//! reactivated. The templates tab arrives with T4b: until then it says so
//! and offers nothing.

use leptos::prelude::*;
use uuid::Uuid;

use super::editor::{EditorState, ShiftEditor};
use super::server::{admin_shift_templates, delete_shift_template, restore_shift_template};
use super::types::{color_of, ShiftTemplate};
use crate::ui::{
    use_active_tab, Button, ButtonSize, ButtonVariant, EmptyState, IconButton, IconName, KebabMenu,
    MenuItem, SearchInput, Skeleton, SkeletonKind, StatusPill, StatusTone, Tab, Tabs,
};

/// Title of the page.
const TITLE: &str = "Repositorio de turnos";
/// Query parameter of the active tab.
const TAB_PARAM: &str = "tab";
/// Id of the tab panel.
const PANEL_ID: &str = "repositorio-panel";
/// The shifts tab.
const SHIFTS_TAB: &str = "turnos";
/// The templates tab (T4b).
const TEMPLATES_TAB: &str = "plantillas";
/// Where the back arrow goes: the week of shifts.
const BACK_HREF: &str = "/panel/turnos";

fn tabs() -> Vec<Tab> {
    vec![
        Tab::new(SHIFTS_TAB, "Turnos individuales"),
        Tab::new(TEMPLATES_TAB, "Plantillas de turnos"),
    ]
}

/// What the confirmation is about to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Remove,
    Restore,
}

/// The page's shared state.
#[derive(Clone, Copy)]
pub struct CatalogState {
    /// Bumped after every change: the list re-fetches.
    pub refresh: RwSignal<i64>,
    /// The text of the search by name.
    pub query: RwSignal<String>,
    /// The shift whose removal is being confirmed.
    pub confirm_remove: RwSignal<Option<Uuid>>,
    /// A removal or restore is on its way.
    pub busy: RwSignal<bool>,
    /// The error of the last action.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every action: only the latest one's error shows.
    pub generation: RwSignal<u64>,
    pub editor: EditorState,
}

impl CatalogState {
    pub fn new() -> Self {
        Self {
            refresh: RwSignal::new(0),
            query: RwSignal::new(String::new()),
            confirm_remove: RwSignal::new(None),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            editor: EditorState::new(),
        }
    }

    /// Runs the removal (or the restore) of `id` on the server; success
    /// re-fetches the list and closes the confirmation, a failure shows
    /// above the list unless a newer action replaced it.
    fn act(self, id: Uuid, act: Act) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let id = id.to_string();
            let result = match act {
                Act::Remove => delete_shift_template(id).await.map(|_| ()),
                Act::Restore => restore_shift_template(id).await,
            };
            // The page may be gone by now (another page was opened).
            self.busy.try_set(false);
            match result {
                Ok(()) => {
                    self.confirm_remove.try_set(None);
                    self.refresh.try_update(|n| *n += 1);
                }
                Err(err) => {
                    if self.generation.try_get_untracked() == Some(generation) {
                        self.notice.try_set(Some(super::types::error_text(&err)));
                    }
                }
            }
        });
    }
}

impl Default for CatalogState {
    fn default() -> Self {
        Self::new()
    }
}

/// The page (`/admin/turnos`); the console's gate already let only admins
/// in, and every server fn checks again.
#[component]
pub fn ShiftTemplatesAdminPage() -> impl IntoView {
    let active = use_active_tab(TAB_PARAM, &tabs());
    view! {
        <div data-turnos="page" class="mx-auto max-w-4xl pb-6">
            <div class="mb-6 flex items-center gap-3">
                <IconButton
                    icon=IconName::ArrowLeft
                    label="Volver a Turnos"
                    variant=ButtonVariant::Text
                    href=BACK_HREF
                />
                <h1 class="text-2xl font-bold text-ink">{TITLE}</h1>
            </div>
            <Tabs tabs=tabs() label=TITLE param=TAB_PARAM panel_id=PANEL_ID/>
            <section
                id=PANEL_ID
                role="tabpanel"
                aria-labelledby=move || format!("{TAB_PARAM}-tab-{}", active.get())
            >
                {move || match active.get().as_str() {
                    TEMPLATES_TAB => view! { <TemplatesPanel/> }.into_any(),
                    _ => view! { <ShiftsPanel/> }.into_any(),
                }}
            </section>
        </div>
    }
}

/// "Plantillas de turnos": not built yet (T4b), and it says so.
#[component]
fn TemplatesPanel() -> impl IntoView {
    view! {
        <EmptyState
            icon=IconName::CalendarDays
            title="Las plantillas de turnos todavía no están disponibles"
            description="Pronto vas a poder armar ciclos de días con turnos y descansos para \
                         asignarlos de una vez."
            class="mt-6"
        />
    }
}

/// "Turnos individuales": the search, "Crear turno", the list and the panel.
#[component]
fn ShiftsPanel() -> impl IntoView {
    let state = CatalogState::new();
    let templates = Resource::new(move || state.refresh.get(), |_| admin_shift_templates());
    view! {
        <h2 class="mt-7 mb-4 text-2xl font-bold text-ink">"Turnos creados"</h2>
        <div class="flex gap-2">
            <SearchInput
                value=state.query
                label="Buscar turnos por nombre"
                placeholder="Buscar por nombre"
                class="flex-1"
            />
            <Button
                icon=IconName::Plus
                attr:aria-haspopup="dialog"
                on:click=move |_| state.editor.open_new()
            >
                "Crear turno"
            </Button>
        </div>
        <div aria-live="polite">
            {move || state.notice.get().map(|text| view! {
                <p role="alert" class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {text}
                </p>
            })}
        </div>
        <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::List rows=4 class="mt-4"/> }>
            {move || Suspend::new(async move {
                match templates.await {
                    Ok(templates) => view! { <ShiftList templates state/> }.into_any(),
                    Err(err) => view! {
                        <p role="alert" class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                            {super::types::error_text(&err)}
                        </p>
                    }
                    .into_any(),
                }
            })}
        </Transition>
        <ShiftEditor state=state.editor refresh=state.refresh/>
    }
}

/// The menu of a shift: "Editar turno" (unless it is not
/// [`editable`](ShiftTemplate::editable)) and "Eliminar turno", or
/// "Reactivar turno" for an archived one.
pub(super) fn menu_items(template: &ShiftTemplate) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if template.editable() {
        items.push(MenuItem::new("editar", "Editar turno").with_icon(IconName::Pencil));
    }
    if template.archived {
        items.push(MenuItem::new("reactivar", "Reactivar turno").with_icon(IconName::RotateCcw));
    } else {
        items.push(
            MenuItem::new("eliminar", "Eliminar turno")
                .with_icon(IconName::Trash)
                .danger(),
        );
    }
    items
}

/// What choosing the menu item `key` on `template` does.
pub(super) fn on_menu(state: CatalogState, template: &ShiftTemplate, key: &str) {
    match key {
        "editar" if template.editable() => state.editor.open_edit(template.clone()),
        "eliminar" if !template.archived => {
            state.notice.set(None);
            state.confirm_remove.set(Some(template.id));
        }
        "reactivar" if template.archived => state.act(template.id, Act::Restore),
        _ => {}
    }
}

/// Whether `template` matches the search `query` (its name, ignoring case
/// and the spaces around the query).
pub(super) fn matches(template: &ShiftTemplate, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || template.name.to_lowercase().contains(&query)
}

/// The list of shifts, filtered by the search, with the removal
/// confirmation under it.
#[component]
pub(super) fn ShiftList(templates: Vec<ShiftTemplate>, state: CatalogState) -> impl IntoView {
    let empty = templates.is_empty();
    let all = templates.clone();
    let rows = move || {
        let shown: Vec<ShiftTemplate> = state
            .query
            .with(|query| all.iter().filter(|t| matches(t, query)).cloned().collect());
        if empty {
            return view! {
                <EmptyState
                    icon=IconName::CalendarClock
                    title="Todavía no hay turnos"
                    description="Creá el primero con “Crear turno” para poder asignarlo al equipo."
                    class="mt-4 rounded-card border border-line bg-surface"
                />
            }
            .into_any();
        }
        if shown.is_empty() {
            let query = state.query.get_untracked();
            return view! {
                <p class="mt-4 rounded-card border border-line bg-surface p-6 text-center text-sm text-ink-muted">
                    {format!("Ningún turno se llama como «{}».", query.trim())}
                </p>
            }
            .into_any();
        }
        view! {
            <ul
                data-turnos="lista"
                aria-label="Turnos creados"
                class="mt-4 flex flex-col gap-4 rounded-card border border-line bg-surface p-4"
            >
                {shown.into_iter().map(|template| view! { <ShiftRow template state/> }).collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        {rows}
        <RemoveConfirmation state templates/>
    }
}

/// One shift: its colour as the outline, name and ranges, scheduled hours
/// and the row menu.
#[component]
fn ShiftRow(template: ShiftTemplate, state: CatalogState) -> impl IntoView {
    let color = color_of(&template.color);
    let items = menu_items(&template);
    let label = format!("Acciones de {}", template.name);
    let on_select = {
        let template = template.clone();
        Callback::new(move |key: String| on_menu(state, &template, &key))
    };
    view! {
        <li
            data-turnos="fila"
            data-color=template.color.clone()
            class=format!(
                "flex min-h-13 items-center gap-4 rounded-control border bg-surface py-1.5 pr-2 pl-3 {}",
                color.border
            )
        >
            <div class="min-w-0 flex-1 text-xs tabular-nums text-ink">
                <p class="flex items-center gap-2 font-semibold">
                    <span class="truncate">{template.name.clone()}</span>
                    {template.archived.then(|| view! {
                        <StatusPill tone=StatusTone::Neutral>"Archivado"</StatusPill>
                    })}
                </p>
                <p data-turnos="horario">{template.ranges.dashed()}</p>
            </div>
            <span data-turnos="programadas" class="shrink-0 text-base tabular-nums text-ink">
                {template.ranges.scheduled()}
            </span>
            <KebabMenu items on_select label size=ButtonSize::Sm/>
        </li>
    }
}

/// The confirmation of a removal: it names the shift and says what will
/// happen (deleted, or archived because some assignment uses it).
#[component]
fn RemoveConfirmation(state: CatalogState, templates: Vec<ShiftTemplate>) -> impl IntoView {
    move || {
        let Some(id) = state.confirm_remove.get() else {
            return ().into_any();
        };
        let Some(template) = templates.iter().find(|template| template.id == id) else {
            return ().into_any();
        };
        let name = template.name.clone();
        let consequence = if template.in_use {
            "Tiene asignaciones, así que se archiva: deja de ofrecerse y las que ya tiene se \
             siguen viendo en la semana."
        } else {
            "Se borra del repositorio. No tiene asignaciones."
        };
        let busy = Signal::derive(move || state.busy.get());
        view! {
            <div
                data-turnos="confirmar-eliminar"
                role="alertdialog"
                aria-labelledby="turnos-eliminar-titulo"
                aria-describedby="turnos-eliminar-detalle"
                class="mt-4 flex flex-col gap-3 rounded-card border border-line bg-surface p-4 shadow-card"
            >
                <div>
                    <p id="turnos-eliminar-titulo" class="text-sm font-semibold text-ink">
                        {format!("¿Eliminar el turno «{name}»?")}
                    </p>
                    <p id="turnos-eliminar-detalle" class="text-sm text-ink-muted">{consequence}</p>
                </div>
                <div class="flex flex-wrap justify-end gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.confirm_remove.set(None)
                    >
                        "Volver"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.act(id, Act::Remove)
                    >
                        "Sí, eliminar"
                    </Button>
                </div>
            </div>
        }
        .into_any()
    }
}

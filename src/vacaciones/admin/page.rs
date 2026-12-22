//! "Vacaciones y permisos" in the console (`/admin/vacaciones`): three
//! tabs, with the active one in the URL (`?tab=politicas`). "Tipos de licencia"
//! (S1, S3 of `odd/tasks/tipos-licencia.md`): title, subtitle, "Nuevo
//! tipo" and the grid of type cards (four per row on desktop) with their
//! menus; archive and reactivate act from the menu, delete asks first,
//! inside the card. "Políticas" (`odd/tasks/politicas-empresa.md`):
//! [`super::policies::PoliciesPanel`]. "Planillas" (S9 of
//! `odd/tasks/vacaciones-cierre.md`): [`super::sheets::SheetsPanel`].

use leptos::prelude::*;
use uuid::Uuid;

use super::editor::{EditorState, LeaveTypeEditor};
use super::server::{
    admin_leave_types, archive_leave_type, delete_leave_type, move_leave_type,
    set_leave_type_visible, unarchive_leave_type,
};
use crate::ui::{use_active_tab, Button, IconName, Skeleton, SkeletonKind, Tab, Tabs};

pub(crate) use super::grid::{card_controls, group_ends, no_effect_note, no_effect_pill};
pub use super::grid::{menu_items, on_menu, TypeGrid};

/// Id of the tab panel.
const PANEL_ID: &str = "licencias-panel";
/// Query parameter of the active tab.
const TAB_PARAM: &str = "tab";
/// Key of the "Políticas" tab.
pub const POLICIES_TAB: &str = "politicas";
/// Key of the "Planillas" tab (S9 of `odd/tasks/vacaciones-cierre.md`).
pub const SHEETS_TAB: &str = "planillas";
/// Id of the section title.
pub(super) const TITLE_ID: &str = "licencias-title";
/// Accessible name of the page and its tab list.
const SECTION: &str = "Vacaciones y permisos";

fn tabs() -> Vec<Tab> {
    vec![
        Tab::new("tipos", "Tipos de licencia"),
        Tab::new(POLICIES_TAB, "Políticas"),
        Tab::new(SHEETS_TAB, "Planillas"),
    ]
}

/// What can be done to a type from its card. Only [`CatalogAction::Delete`]
/// destroys anything, and no menu key maps to it: it comes from the "Sí,
/// eliminar" button of the in-card confirmation alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogAction {
    /// Opens the editor on the type.
    Edit,
    Archive,
    Unarchive,
    /// Shows the in-card delete confirmation.
    AskDelete,
    /// The confirmed delete.
    Delete,
    /// Shows the type to people, or hides it (S5 of
    /// `odd/tasks/licencias-referencia.md`): the card's switch.
    Show,
    Hide,
    /// One place up or down in the order: the card's arrows.
    MoveUp,
    MoveDown,
}

impl CatalogAction {
    /// The id of the card control that runs a S5 action, so the focus
    /// returns to it once the grid is drawn again.
    pub fn control_id(self, id: Uuid) -> Option<String> {
        let what = match self {
            CatalogAction::Show | CatalogAction::Hide => "visible",
            CatalogAction::MoveUp => "subir",
            CatalogAction::MoveDown => "bajar",
            _ => return None,
        };
        Some(format!("licencia-{id}-{what}"))
    }
}

/// The page's shared state.
#[derive(Clone, Copy)]
pub struct CatalogState {
    /// Bumped after every change: the grid re-fetches.
    pub refresh: RwSignal<i64>,
    /// The type whose deletion is being confirmed.
    pub confirm_delete: RwSignal<Option<Uuid>>,
    /// An archive, reactivate or delete is on its way.
    pub busy: RwSignal<bool>,
    /// The error of the last menu action.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every menu action: only the latest one's error shows.
    pub generation: RwSignal<u64>,
    /// The card control to focus once the grid is drawn again (S5).
    pub focus: RwSignal<Option<String>>,
    pub editor: EditorState,
}

impl CatalogState {
    pub fn new() -> Self {
        Self {
            refresh: RwSignal::new(0),
            confirm_delete: RwSignal::new(None),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            focus: RwSignal::new(None),
            editor: EditorState::new(),
        }
    }

    /// Runs `action` on the server for `id` (archive, reactivate, the
    /// confirmed delete, show, hide, move); success re-fetches the grid, a
    /// failure shows above it unless a newer action replaced it. A show,
    /// hide or move always re-fetches (the switch shows what was saved)
    /// and gives the focus back to its control. The other actions stay on
    /// the page and do nothing here.
    pub(crate) fn act(self, action: CatalogAction, id: Uuid) {
        let server = match action {
            CatalogAction::Edit | CatalogAction::AskDelete => return,
            other => other,
        };
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let control = server.control_id(id);
            let id = id.to_string();
            let result = match server {
                CatalogAction::Archive => archive_leave_type(id).await,
                CatalogAction::Unarchive => unarchive_leave_type(id).await,
                CatalogAction::Delete => delete_leave_type(id).await,
                CatalogAction::Show => set_leave_type_visible(id, true).await,
                CatalogAction::Hide => set_leave_type_visible(id, false).await,
                CatalogAction::MoveUp => move_leave_type(id, true).await,
                CatalogAction::MoveDown => move_leave_type(id, false).await,
                CatalogAction::Edit | CatalogAction::AskDelete => Ok(()),
            };
            // The tab may be gone by now (another tab was chosen): every
            // write below is a `try_` one.
            self.busy.try_set(false);
            if control.is_some() {
                self.focus.try_set(control);
                if result.is_err() {
                    self.refresh.try_update(|n| *n += 1);
                }
            }
            if result.is_ok() {
                self.confirm_delete.try_set(None);
                self.refresh.try_update(|n| *n += 1);
            }
            if let Err(err) = result {
                if self.generation.try_get_untracked() == Some(generation) {
                    self.notice
                        .try_set(Some(super::super::request::error_text(&err)));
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

/// The page (`/admin/vacaciones`); the console's gate already let only
/// admins in, and every server fn checks again.
#[component]
pub fn LeaveTypesAdminPage() -> impl IntoView {
    let active = use_active_tab(TAB_PARAM, &tabs());
    view! {
        <div data-licencias="page" class="mx-auto max-w-6xl pb-6">
            <h1 class="sr-only">{SECTION}</h1>
            <Tabs tabs=tabs() label=SECTION param=TAB_PARAM panel_id=PANEL_ID/>
            <section
                id=PANEL_ID
                role="tabpanel"
                aria-labelledby=move || format!("{TAB_PARAM}-tab-{}", active.get())
            >
                {move || match active.get().as_str() {
                    POLICIES_TAB => view! { <super::policies::PoliciesPanel/> }.into_any(),
                    SHEETS_TAB => view! { <super::sheets::SheetsPanel/> }.into_any(),
                    _ => view! { <TypesPanel/> }.into_any(),
                }}
            </section>
        </div>
    }
}

/// "Tipos de licencia": the grid and its editor drawer.
#[component]
fn TypesPanel() -> impl IntoView {
    let state = CatalogState::new();
    let types = Resource::new(move || state.refresh.get(), |_| admin_leave_types());
    view! {
        <div class="mt-6 flex flex-wrap items-start justify-between gap-4">
            <div class="min-w-0">
                <h2 id=TITLE_ID class="text-2xl font-semibold text-ink">"Tipos de licencia"</h2>
                <p class="mt-1 text-ink-muted">
                    "Definí qué puede pedir tu equipo, en qué orden lo ve y si cada tipo descuenta \
                     del saldo anual o tiene su propio tope."
                </p>
            </div>
            <Button
                icon=IconName::Plus
                attr:aria-haspopup="dialog"
                on:click=move |_| state.editor.open_new()
            >
                "Nuevo tipo"
            </Button>
        </div>
        <div aria-live="polite">
            {move || state.notice.get().map(|text| view! {
                <p role="alert" class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {text}
                </p>
            })}
        </div>
        <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="mt-6"/> }>
            {move || Suspend::new(async move {
                match types.await {
                    Ok(types) => view! { <TypeGrid types state/> }.into_any(),
                    Err(err) => view! {
                        <p role="alert" class="mt-6 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                            {super::super::request::error_text(&err)}
                        </p>
                    }
                    .into_any(),
                }
            })}
        </Transition>
        <LeaveTypeEditor state=state.editor refresh=state.refresh/>
    }
}

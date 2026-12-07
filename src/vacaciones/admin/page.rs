//! "Vacaciones y permisos" → "Tipos de licencia" (`/admin/vacaciones`,
//! S1, S3): title, subtitle, "Nuevo tipo" and the grid of type cards (four
//! per row on desktop) with their menus. Archive and reactivate act from
//! the menu; delete asks first, inside the card. The single tab is the
//! section's only one today: no tab without a page behind it.

use leptos::prelude::*;
use uuid::Uuid;

use super::editor::{EditorState, LeaveTypeEditor};
use super::server::{
    admin_leave_types, archive_leave_type, delete_leave_type, unarchive_leave_type,
};
use crate::ui::{Button, IconName, Skeleton, SkeletonKind, Tab, Tabs};

pub use super::grid::{menu_items, on_menu, TypeGrid};

/// Id of the tab panel.
const PANEL_ID: &str = "licencias-panel";
/// Id of the section title.
pub(super) const TITLE_ID: &str = "licencias-title";
/// Accessible name of the page and its tab list.
const SECTION: &str = "Vacaciones y permisos";

fn tabs() -> Vec<Tab> {
    vec![Tab::new("tipos", "Tipos de licencia")]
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
            editor: EditorState::new(),
        }
    }

    /// Runs `action` on the server for `id` (archive, reactivate or the
    /// confirmed delete); success re-fetches the grid, a failure shows
    /// above it unless a newer action replaced it. The other actions stay
    /// on the page and do nothing here.
    pub(super) fn act(self, action: CatalogAction, id: Uuid) {
        let server = match action {
            CatalogAction::Archive | CatalogAction::Unarchive | CatalogAction::Delete => action,
            CatalogAction::Edit | CatalogAction::AskDelete => return,
        };
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let id = id.to_string();
            let result = match server {
                CatalogAction::Archive => archive_leave_type(id).await,
                CatalogAction::Unarchive => unarchive_leave_type(id).await,
                CatalogAction::Delete => delete_leave_type(id).await,
                CatalogAction::Edit | CatalogAction::AskDelete => Ok(()),
            };
            self.busy.set(false);
            if result.is_ok() {
                self.confirm_delete.set(None);
                self.refresh.update(|n| *n += 1);
            }
            if let Err(err) = result {
                if self.generation.get_untracked() == generation {
                    self.notice
                        .set(Some(super::super::request::error_text(&err)));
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
    let state = CatalogState::new();
    let types = Resource::new(move || state.refresh.get(), |_| admin_leave_types());
    view! {
        <div data-licencias="page" class="mx-auto max-w-6xl pb-6">
            <h1 class="sr-only">{SECTION}</h1>
            <Tabs tabs=tabs() label=SECTION panel_id=PANEL_ID/>
            <section id=PANEL_ID role="tabpanel" aria-labelledby="tab-tab-tipos">
                <div class="mt-6 flex flex-wrap items-start justify-between gap-4">
                    <div class="min-w-0">
                        <h2 id=TITLE_ID class="text-2xl font-semibold text-ink">"Tipos de licencia"</h2>
                        <p class="mt-1 text-ink-muted">
                            "Definí qué puede pedir tu equipo y si cada tipo descuenta del saldo anual."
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
            </section>
            <LeaveTypeEditor state=state.editor refresh=state.refresh/>
        </div>
    }
}

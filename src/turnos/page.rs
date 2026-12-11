//! "Turnos" in the admin console (`/admin/turnos`, S10 of
//! `odd/tasks/asistencia.md`, issue #65): the catalog of shift templates
//! with its colour, hours, duration and how many assignments use it this
//! week. Create and edit live in [`super::editor`]; archiving asks first,
//! inside the page, and never deletes: the assignments that already point
//! at the template keep it.
//!
//! The week roster of the collaborator app (`/panel/turnos`) keeps reading
//! the same table and is untouched by this page.

use leptos::prelude::*;
use uuid::Uuid;

use super::editor::{EditorState, ShiftEditor};
use super::server::{admin_shift_templates, archive_shift_template, restore_shift_template};
use super::types::{assignments_label, color_of, ShiftTemplate};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Column, DataTable, EmptyState, IconName, MenuItem,
    PageActions, PageHeader, RowActions, Skeleton, SkeletonKind, StatusPill, StatusTone,
    TableEmpty,
};

/// Accessible name of the page and of its table.
const SECTION: &str = "Turnos";

/// The page's shared state.
#[derive(Clone, Copy)]
pub struct CatalogState {
    /// Bumped after every change: the table re-fetches.
    pub refresh: RwSignal<i64>,
    /// The template whose archiving is being confirmed.
    pub confirm_archive: RwSignal<Option<Uuid>>,
    /// An archive or restore is on its way.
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
            confirm_archive: RwSignal::new(None),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            editor: EditorState::new(),
        }
    }

    /// Runs `archive` (or its restore) on the server for `id`; success
    /// re-fetches the table and closes the confirmation, a failure shows
    /// above it unless a newer action replaced it.
    fn act(self, id: Uuid, archive: bool) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let id = id.to_string();
            let result = if archive {
                archive_shift_template(id).await
            } else {
                restore_shift_template(id).await
            };
            // The page may be gone by now (another page was opened).
            self.busy.try_set(false);
            if result.is_ok() {
                self.confirm_archive.try_set(None);
                self.refresh.try_update(|n| *n += 1);
            }
            if let Err(err) = result {
                if self.generation.try_get_untracked() == Some(generation) {
                    self.notice.try_set(Some(super::types::error_text(&err)));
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
    let state = CatalogState::new();
    let templates = Resource::new(move || state.refresh.get(), |_| admin_shift_templates());
    view! {
        <div data-turnos="page" class="mx-auto max-w-6xl pb-6">
            <PageHeader
                title=SECTION
                subtitle="Las plantillas de turno de tu organización: nombre, color y horario. \
                          Las asignaciones de la semana las sigue viendo todo el equipo."
            >
                <PageActions slot>
                    <Button
                        icon=IconName::Plus
                        attr:aria-haspopup="dialog"
                        on:click=move |_| state.editor.open_new()
                    >
                        "Nuevo turno"
                    </Button>
                </PageActions>
            </PageHeader>
            <div aria-live="polite">
                {move || state.notice.get().map(|text| view! {
                    <p role="alert" class="mb-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                        {text}
                    </p>
                })}
            </div>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table columns=5 rows=4/> }>
                {move || Suspend::new(async move {
                    match templates.await {
                        Ok(templates) => view! { <ShiftTable templates state/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {super::types::error_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
            <ShiftEditor state=state.editor refresh=state.refresh/>
        </div>
    }
}

/// The menu keys and labels of a row, and whether each one archives.
const MENU: [(&str, &str, bool); 3] = [
    ("editar", "Editar", false),
    ("archivar", "Archivar", true),
    ("reactivar", "Reactivar", false),
];

/// The menu of a template: "Editar" (unless it is not
/// [`editable`](ShiftTemplate::editable)) and either "Archivar" or
/// "Reactivar". There is no delete: an archived template stays for the
/// assignments that already use it.
pub(super) fn menu_items(template: &ShiftTemplate) -> Vec<MenuItem> {
    let key = if template.archived {
        "reactivar"
    } else {
        "archivar"
    };
    MENU.iter()
        .filter(|(menu_key, ..)| match *menu_key {
            "editar" => template.editable(),
            menu_key => menu_key == key,
        })
        .map(|(menu_key, label, _)| MenuItem::new(*menu_key, *label))
        .collect()
}

/// What choosing the menu item `key` on `template` does.
pub(super) fn on_menu(state: CatalogState, template: &ShiftTemplate, key: &str) {
    match key {
        "editar" if template.editable() => state.editor.open_edit(template.clone()),
        "archivar" if !template.archived => {
            state.notice.set(None);
            state.confirm_archive.set(Some(template.id));
        }
        "reactivar" if template.archived => state.act(template.id, false),
        _ => {}
    }
}

/// The catalog table: a colour swatch and name, the hours (with "+1 día"
/// for a night shift), the duration, the week's usage and the row menu.
#[component]
pub(super) fn ShiftTable(templates: Vec<ShiftTemplate>, state: CatalogState) -> impl IntoView {
    let by_id = templates.clone();
    let rows = Signal::derive(move || templates.clone());
    let actions = {
        let by_id = by_id.clone();
        RowActions::new(menu_items, move |row: String, action: String| {
            let Ok(id) = Uuid::parse_str(&row) else {
                return;
            };
            let Some(template) = by_id.iter().find(|template| template.id == id) else {
                return;
            };
            on_menu(state, template, &action);
        })
        .label(move |template: &ShiftTemplate| format!("Acciones de {}", template.name))
    };
    view! {
        <DataTable
            rows=rows
            columns=columns()
            row_key=|template: &ShiftTemplate| template.id.to_string()
            caption=SECTION
            id="turnos-catalogo"
            row_actions=actions
            class="mt-2 shadow-card"
        >
            <TableEmpty slot>
                <EmptyState
                    icon=IconName::CalendarClock
                    title="Todavía no hay turnos"
                    description="Creá el primero con “Nuevo turno” para poder asignarlo al equipo."
                />
            </TableEmpty>
        </DataTable>
        <ArchiveConfirmation state templates=by_id/>
    }
}

/// The confirmation of archiving: it names the template and explains that
/// its assignments stay readable.
#[component]
fn ArchiveConfirmation(state: CatalogState, templates: Vec<ShiftTemplate>) -> impl IntoView {
    move || {
        let Some(id) = state.confirm_archive.get() else {
            return ().into_any();
        };
        let Some(template) = templates.iter().find(|template| template.id == id) else {
            return ().into_any();
        };
        let name = template.name.clone();
        let busy = Signal::derive(move || state.busy.get());
        view! {
            <div
                data-turnos="confirmar-archivar"
                role="alertdialog"
                aria-labelledby="turnos-archivar-titulo"
                class="mt-4 flex flex-col gap-3 rounded-card border border-line bg-surface p-4 shadow-card"
            >
                <div>
                    <p id="turnos-archivar-titulo" class="text-sm font-semibold text-ink">
                        {format!("¿Archivar el turno «{name}»?")}
                    </p>
                    <p class="text-sm text-ink-muted">
                        "Deja de ofrecerse para nuevas asignaciones. Las que ya tiene se siguen viendo en la semana."
                    </p>
                </div>
                <div class="flex flex-wrap justify-end gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.confirm_archive.set(None)
                    >
                        "Volver"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.act(id, true)
                    >
                        "Sí, archivar"
                    </Button>
                </div>
            </div>
        }
        .into_any()
    }
}

/// The columns of the catalog table.
fn columns() -> Vec<Column<ShiftTemplate>> {
    vec![
        Column::new("Turno", |template: &ShiftTemplate| {
            let color = color_of(&template.color);
            let swatch = color.swatch;
            view! {
                <div class="flex items-center gap-2">
                    <span
                        aria-hidden="true"
                        data-turnos="muestra"
                        data-color=template.color.clone()
                        class=format!("inline-block size-3 shrink-0 rounded-pill {swatch}")
                    ></span>
                    <span class="font-medium text-ink">{template.name.clone()}</span>
                    {template.archived.then(|| view! {
                        <StatusPill tone=StatusTone::Neutral>"Archivado"</StatusPill>
                    })}
                </div>
            }
        }),
        Column::new("Horario", |template: &ShiftTemplate| {
            let range = template.range();
            view! {
                <span class="whitespace-nowrap tabular-nums">{range}</span>
                {template.overnight().then(|| view! {
                    <span
                        data-turnos="dia-siguiente"
                        class="ml-2 inline-flex items-center rounded-pill bg-info-subtle px-2 py-0.5 text-xs font-medium text-info-fg"
                    >
                        "+1 día"
                    </span>
                })}
            }
        }),
        Column::new("Duración", |template: &ShiftTemplate| {
            view! { <span class="whitespace-nowrap tabular-nums">{template.duration()}</span> }
        }),
        Column::new("Esta semana", |template: &ShiftTemplate| {
            view! {
                <span class="whitespace-nowrap text-sm text-ink-muted">
                    {assignments_label(template.assignments)}
                </span>
            }
        }),
    ]
}

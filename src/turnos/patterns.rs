//! "Plantillas de turnos" of the admin console (`/admin/turnos`, S13 and S14
//! of `odd/tasks/asistencia.md`, T4b): the second tab of the "Repositorio de
//! turnos" (artboard `09-repositorio-plantillas.html`). It lists the patterns
//! of the company with a search by name and "Crear plantilla": one row per
//! pattern with its name, its total hours, its description and its days
//! ("7 (5 turnos, 2 descansos)"), and a menu to edit or remove it.
//!
//! The editor is its own view of the same tab ([`super::pattern_editor`]),
//! reached through the query parameter the artboard uses as a link:
//! `?tab=plantillas` lists, `?tab=plantillas&plantilla=nueva` opens an empty
//! pattern and `…&plantilla=<id>` opens that one. Links keep it working
//! without JavaScript and reload-safe.
//!
//! Removing asks first, inside the page, and says what will happen: a
//! pattern nobody has assigned is deleted with its days, and one somebody
//! has assigned is archived instead, like a shift in use (no longer
//! offered, kept for the schedules that have it).

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;
use uuid::Uuid;

use super::pattern_editor::PatternEditor;
use super::server::{
    admin_shift_patterns, admin_shift_templates, delete_shift_pattern, restore_shift_pattern,
};
use super::types::{error_text, ShiftPattern, ShiftTemplate, PATTERN_NOT_FOUND};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Column, DataTable, EmptyState, IconName, MenuItem,
    RowActions, SearchInput, Skeleton, SkeletonKind, StatusPill, StatusTone,
};

/// Query parameter that opens one pattern ([`NEW_PATTERN`] or its id).
pub const PATTERN_PARAM: &str = "plantilla";
/// Value of [`PATTERN_PARAM`] that opens an empty editor.
pub const NEW_PATTERN: &str = "nueva";
/// The list of this tab.
pub const PANEL_HREF: &str = "/admin/turnos?tab=plantillas";
/// The empty editor ("Crear plantilla").
pub const NEW_HREF: &str = "/admin/turnos?tab=plantillas&plantilla=nueva";

/// The tab's shared state.
#[derive(Clone, Copy)]
pub struct PatternsState {
    /// Bumped after every change: the list re-fetches.
    pub refresh: RwSignal<i64>,
    /// The text of the search by name.
    pub query: RwSignal<String>,
    /// The pattern whose removal is being confirmed.
    pub confirm_remove: RwSignal<Option<Uuid>>,
    /// A removal or restore is on its way.
    pub busy: RwSignal<bool>,
    /// The error of the last action.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every action: only the latest one's error shows.
    pub generation: RwSignal<u64>,
}

impl PatternsState {
    pub fn new() -> Self {
        Self {
            refresh: RwSignal::new(0),
            query: RwSignal::new(String::new()),
            confirm_remove: RwSignal::new(None),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
        }
    }

    /// Runs `action` on the server for pattern `id`; success re-fetches the
    /// list, a failure shows above it unless a newer action replaced it.
    fn act(self, id: Uuid, action: PatternAction) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let id = id.to_string();
            let result = match action {
                PatternAction::Remove => delete_shift_pattern(id).await.map(|_| ()),
                PatternAction::Restore => restore_shift_pattern(id).await,
                // Editing never reaches the server from here.
                PatternAction::Edit => Ok(()),
            };
            self.busy.try_set(false);
            match result {
                Ok(()) => {
                    self.confirm_remove.try_set(None);
                    self.refresh.try_update(|n| *n += 1);
                }
                Err(err) => {
                    if self.generation.try_get_untracked() == Some(generation) {
                        self.notice.try_set(Some(error_text(&err)));
                    }
                }
            }
        });
    }
}

impl Default for PatternsState {
    fn default() -> Self {
        Self::new()
    }
}

/// What the row menu asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternAction {
    /// Open the editor on the pattern.
    Edit,
    /// Ask first, then delete it.
    Remove,
    /// Offer an archived pattern again.
    Restore,
}

/// The tab: the list, or the editor the query parameter names.
#[component]
pub(super) fn PatternsPanel() -> impl IntoView {
    let request = use_query_map();
    let requested =
        Memo::new(move |_| request.with(|query| query.get_str(PATTERN_PARAM).map(str::to_owned)));
    let state = PatternsState::new();
    let data = Resource::new(
        move || state.refresh.get(),
        |_| async move {
            let patterns = admin_shift_patterns().await?;
            let shifts = admin_shift_templates().await?;
            Ok::<_, ServerFnError>((patterns, shifts))
        },
    );
    view! {
        <Transition fallback=move || view! { <Skeleton kind=SkeletonKind::List rows=3 class="mt-4"/> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok((patterns, shifts)) => view! {
                        <PatternsBody requested patterns shifts state/>
                    }
                    .into_any(),
                    Err(err) => view! {
                        <p
                            role="alert"
                            class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg"
                        >
                            {error_text(&err)}
                        </p>
                    }
                    .into_any(),
                }
            })}
        </Transition>
    }
}

/// The list or the editor of one pattern, once both are loaded.
#[component]
fn PatternsBody(
    requested: Memo<Option<String>>,
    patterns: Vec<ShiftPattern>,
    shifts: Vec<ShiftTemplate>,
    state: PatternsState,
) -> impl IntoView {
    // The editor saves and the list comes back: the move of the browser is
    // the page's, so the editor itself needs no router.
    let navigate = use_navigate();
    let on_saved = Callback::new(move |()| {
        navigate(
            PANEL_HREF,
            NavigateOptions {
                scroll: false,
                ..Default::default()
            },
        );
    });
    view! {
        {move || match requested.get() {
            None => view! { <PatternList patterns=patterns.clone() state/> }.into_any(),
            Some(key) if key == NEW_PATTERN => view! {
                <PatternEditor
                    pattern=None
                    shifts=shifts.clone()
                    refresh=state.refresh
                    on_saved
                />
            }
            .into_any(),
            Some(key) => match patterns.iter().find(|p| p.id.to_string() == key).cloned() {
                Some(pattern) => view! {
                    <PatternEditor
                        pattern=Some(pattern)
                        shifts=shifts.clone()
                        refresh=state.refresh
                        on_saved
                    />
                }
                .into_any(),
                None => view! {
                    <p
                        data-turnos="plantilla-inexistente"
                        role="alert"
                        class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg"
                    >
                        {PATTERN_NOT_FOUND}
                    </p>
                }
                .into_any(),
            },
        }}
    }
}

/// Whether `pattern` matches the search `query` (its name, ignoring case and
/// the spaces around the query).
pub(super) fn matches(pattern: &ShiftPattern, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || pattern.name.to_lowercase().contains(&query)
}

/// The menu of a pattern: "Editar plantilla" and "Eliminar plantilla", or
/// "Reactivar plantilla" for an archived one.
pub(super) fn menu_items(pattern: &ShiftPattern) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::new("editar", "Editar plantilla").with_icon(IconName::Pencil)];
    if pattern.archived {
        items
            .push(MenuItem::new("reactivar", "Reactivar plantilla").with_icon(IconName::RotateCcw));
    } else {
        items.push(
            MenuItem::new("eliminar", "Eliminar plantilla")
                .with_icon(IconName::Trash)
                .danger(),
        );
    }
    items
}

/// What the menu item `key` of `pattern` does; an unknown key, or one the
/// pattern does not offer, does nothing.
pub(super) fn action_for(pattern: &ShiftPattern, key: &str) -> Option<PatternAction> {
    match key {
        "editar" => Some(PatternAction::Edit),
        "eliminar" if !pattern.archived => Some(PatternAction::Remove),
        "reactivar" if pattern.archived => Some(PatternAction::Restore),
        _ => None,
    }
}

/// Where the editor of `pattern` lives.
pub(super) fn editor_href(pattern: &ShiftPattern) -> String {
    format!("{PANEL_HREF}&{PATTERN_PARAM}={}", pattern.id)
}

/// What choosing the menu item `key` of `pattern` does: the editor to open,
/// or `None` when the action stays in the page. Like the shift repository
/// ([`super::page::on_menu`]), removing only asks first: the confirmation
/// under the list is the one that deletes.
pub(super) fn on_menu(state: PatternsState, pattern: &ShiftPattern, key: &str) -> Option<String> {
    match action_for(pattern, key) {
        Some(PatternAction::Edit) => Some(editor_href(pattern)),
        Some(PatternAction::Remove) => {
            state.notice.set(None);
            state.confirm_remove.set(Some(pattern.id));
            None
        }
        Some(PatternAction::Restore) => {
            state.act(pattern.id, PatternAction::Restore);
            None
        }
        None => None,
    }
}

/// The three columns of the table: the name with its total hours, the
/// description and the days of the cycle.
fn columns() -> Vec<Column<ShiftPattern>> {
    vec![
        Column::new("Nombre", |pattern: &ShiftPattern| {
            view! {
                <span class="block font-semibold text-ink">{pattern.name.clone()}</span>
                {pattern.archived.then(|| view! {
                    <StatusPill tone=StatusTone::Neutral>"Archivada"</StatusPill>
                })}
                <span class="block text-xs text-ink-muted">{pattern.totals().total_hours()}</span>
            }
        })
        .width_rem(17.5),
        Column::new("Descripción", |pattern: &ShiftPattern| {
            view! {
                <span
                    class="block truncate text-sm text-ink-muted"
                    title=pattern.description.clone()
                >
                    {pattern.description.clone()}
                </span>
            }
        }),
        Column::new("Días", |pattern: &ShiftPattern| {
            view! {
                <span class="whitespace-nowrap tabular-nums">{pattern.totals().days()}</span>
            }
        })
        .width_rem(13.0),
    ]
}

/// The list of patterns: the heading, the search, "Crear plantilla", the
/// table and the removal confirmation.
#[component]
fn PatternList(patterns: Vec<ShiftPattern>, state: PatternsState) -> impl IntoView {
    let listed = patterns.clone();
    let rows = Signal::derive(move || {
        state.query.with(|query| {
            listed
                .iter()
                .filter(|p| matches(p, query))
                .cloned()
                .collect()
        })
    });
    let empty = patterns.is_empty();
    // Opening the editor is a move of the browser: the row menu sets the
    // destination and this effect follows it (the row menu itself cannot
    // navigate, it only reports the chosen key).
    let navigate = use_navigate();
    let destination = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if let Some(href) = destination.get() {
            navigate(
                &href,
                NavigateOptions {
                    scroll: false,
                    ..Default::default()
                },
            );
        }
    });
    let on_select = {
        let patterns = patterns.clone();
        move |row: String, key: String| {
            let Ok(id) = Uuid::parse_str(&row) else {
                return;
            };
            let Some(pattern) = patterns.iter().find(|pattern| pattern.id == id) else {
                return;
            };
            if let Some(href) = on_menu(state, pattern, &key) {
                destination.set(Some(href));
            }
        }
    };
    let actions = RowActions::new(menu_items, move |row: String, key: String| {
        on_select(row, key)
    })
    .label(|pattern: &ShiftPattern| format!("Acciones de {}", pattern.name));
    view! {
        <div data-turnos="plantillas">
            <h2 class="mt-7 mb-4 text-xl font-bold text-ink">"Tus plantillas"</h2>
            <div class="flex gap-2">
                <SearchInput
                    value=state.query
                    label="Buscar plantillas por nombre"
                    placeholder="Buscar por nombre"
                    class="flex-1"
                />
                <Button icon=IconName::Plus href=NEW_HREF>"Crear plantilla"</Button>
            </div>
            <div aria-live="polite">
                {move || state.notice.get().map(|text| view! {
                    <p
                        role="alert"
                        class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg"
                    >
                        {text}
                    </p>
                })}
            </div>
            {move || {
                if empty {
                    return view! {
                        <EmptyState
                            icon=IconName::CalendarClock
                            title="Todavía no hay plantillas"
                            description="Creá la primera con “Crear plantilla” para armar un ciclo \
                                         de días con turnos y descansos."
                            class="mt-4 rounded-card border border-line bg-surface"
                        />
                    }
                    .into_any();
                }
                if rows.with(Vec::is_empty) {
                    let query = state.query.get_untracked();
                    return view! {
                        <p class="mt-4 rounded-card border border-line bg-surface p-6 text-center text-sm text-ink-muted">
                            {format!("Ninguna plantilla se llama como «{}».", query.trim())}
                        </p>
                    }
                    .into_any();
                }
                let actions = actions.clone();
                view! {
                    <DataTable
                        rows=rows
                        columns=columns()
                        row_key=|pattern: &ShiftPattern| pattern.id.to_string()
                        caption="Plantillas de turnos"
                        id="turnos-plantillas"
                        row_actions=actions
                        class="mt-4"
                    />
                }
                .into_any()
            }}
            <RemoveConfirmation state patterns/>
        </div>
    }
}

/// The confirmation of a removal: it names the pattern and says what will
/// happen (it goes away with its days, or it is archived because somebody
/// has it assigned).
#[component]
pub(super) fn RemoveConfirmation(
    state: PatternsState,
    patterns: Vec<ShiftPattern>,
) -> impl IntoView {
    move || {
        let Some(id) = state.confirm_remove.get() else {
            return ().into_any();
        };
        let Some(pattern) = patterns.iter().find(|pattern| pattern.id == id) else {
            return ().into_any();
        };
        let name = pattern.name.clone();
        let consequence = if pattern.in_use {
            "Tiene asignaciones, así que se archiva: deja de ofrecerse y quienes la tienen \
             asignada la siguen teniendo en su planificación."
        } else {
            "Se borra del repositorio con todos sus días."
        };
        let busy = Signal::derive(move || state.busy.get());
        view! {
            <div
                data-turnos="confirmar-eliminar"
                role="alertdialog"
                aria-labelledby="plantilla-eliminar-titulo"
                aria-describedby="plantilla-eliminar-detalle"
                class="mt-4 flex flex-col gap-3 rounded-card border border-line bg-surface p-4 shadow-card"
            >
                <div>
                    <p id="plantilla-eliminar-titulo" class="text-sm font-semibold text-ink">
                        {format!("¿Eliminar la plantilla «{name}»?")}
                    </p>
                    <p id="plantilla-eliminar-detalle" class="text-sm text-ink-muted">
                        {consequence}
                    </p>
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
                        on:click=move |_| state.act(id, PatternAction::Remove)
                    >
                        "Sí, eliminar"
                    </Button>
                </div>
            </div>
        }
        .into_any()
    }
}

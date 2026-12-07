//! "Solicitudes de tu equipo": the team's requests in a [`DataTable`]
//! with search, status filter, sort by status or date, multi-select with
//! bulk Aprobar / Rechazar, a per-row menu ("Ver detalle", plus Aprobar /
//! Rechazar where the viewer may decide), the "Detalle de la solicitud"
//! drawer (S8), the CSV of the rows on screen and the "N de M" footer.
//!
//! Decisions, single or bulk, go through [`BulkDecideLeaves`]: the server
//! applies the rules of one decision to every row and the outcome line
//! reports each kind of result.
//!
//! Only rows the viewer can decide (`can_decide`) are selectable and ever
//! sent; a selection that outlives a re-fetch is pruned to them. The
//! viewer's own pending request offers "Cancelar solicitud" in its menu,
//! which opens the drawer's confirmation.

use std::collections::BTreeSet;

use leptos::prelude::*;

use super::detail_view::{DetailState, RequestDetailDrawer, VIEW};
use super::format::{days, short_date};
use super::period::DateRange;
use super::request::error_text;
use super::requests::CANCEL;
use super::team::{
    visible, BulkDecideLeaves, BulkOutcome, RequestQuery, TeamRequest, SORT_REQUESTED, SORT_STATUS,
};
use crate::ui::{
    BulkActionBar, Button, ButtonSize, ButtonVariant, Column, DataTable, EmptyState, IconName,
    LoadMoreFooter, MenuItem, PersonCell, RowActions, SearchInput, SelectField, SelectOption,
    Selection, SortDirection, SortState, StatusPill, StatusTone, TableEmpty,
};

/// Id of the list card ("Volver arriba" target).
pub(super) const LIST_ID: &str = "gestion-lista";

/// Table state that outlives a re-fetch (decisions bump `refresh`).
#[derive(Clone, Copy)]
pub(super) struct ListState {
    pub search: RwSignal<String>,
    pub status: RwSignal<String>,
    pub sort: RwSignal<Option<SortState>>,
    pub selection: Selection,
    /// The last decision's (or export's) outcome line.
    pub outcome: RwSignal<Option<OutcomeLine>>,
}

impl ListState {
    pub fn new() -> Self {
        Self {
            search: RwSignal::new(String::new()),
            status: RwSignal::new(String::new()),
            sort: RwSignal::new(Some(SortState::ascending(SORT_STATUS))),
            selection: Selection::new(),
            outcome: RwSignal::new(None),
        }
    }

    /// A new search or filter: forget the selection (a bulk action never
    /// touches rows that are no longer on screen) and the last outcome.
    pub fn query_changed(self) {
        self.selection.clear();
        self.outcome.set(None);
    }

    /// What the table shows (the CSV exports the same).
    pub fn query(self) -> RequestQuery {
        let sort = self.sort.get();
        RequestQuery {
            search: self.search.get(),
            status: self.status.get(),
            sort: sort.as_ref().map(|s| s.key.clone()).unwrap_or_default(),
            descending: sort.is_some_and(|s| s.direction == SortDirection::Descending),
        }
    }
}

/// Reason of a disabled row checkbox.
pub(super) const NOT_DECIDABLE: &str = "No se puede decidir esta solicitud";

/// How the outcome line reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    /// Everything sent was applied (neutral).
    Done,
    /// Some applied, some not (warning).
    Partial,
    /// Nothing applied, or the call failed (danger, an alert).
    Failed,
}

/// The line under the toolbar after a decision or an export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OutcomeLine {
    pub tone: Tone,
    pub text: String,
}

impl OutcomeLine {
    pub fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            tone,
            text: text.into(),
        }
    }
}

/// The line of a decision's answer: the summary when all or some rows
/// were applied; "No se pudo aprobar ninguna solicitud: <motivos>" when
/// none was.
pub(super) fn outcome_line(outcome: &BulkOutcome) -> OutcomeLine {
    let failed = outcome
        .rows
        .iter()
        .filter(|row| row.error.is_some())
        .count();
    if failed == 0 {
        return OutcomeLine::new(Tone::Done, outcome.summary());
    }
    if failed < outcome.rows.len() {
        return OutcomeLine::new(Tone::Partial, outcome.summary());
    }
    let mut reasons: Vec<&str> = Vec::new();
    for error in outcome.rows.iter().filter_map(|row| row.error.as_deref()) {
        if !reasons.contains(&error) {
            reasons.push(error);
        }
    }
    let verb = if outcome.approve {
        "aprobar"
    } else {
        "rechazar"
    };
    OutcomeLine::new(
        Tone::Failed,
        format!(
            "No se pudo {verb} ninguna solicitud: {}",
            reasons.join(" · ")
        ),
    )
}

/// Ids of the rows the viewer can decide now.
pub(super) fn decidable_ids(rows: &[TeamRequest]) -> BTreeSet<String> {
    rows.iter()
        .filter(|row| row.can_decide)
        .map(|row| row.request.id.to_string())
        .collect()
}

/// `ids` without the ones the viewer cannot decide.
pub(super) fn sendable(ids: Vec<String>, decidable: &BTreeSet<String>) -> Vec<String> {
    ids.into_iter()
        .filter(|id| decidable.contains(id))
        .collect()
}

/// Applies a decision's answer: the outcome line, and on an answer the
/// `sent` ids leave the selection (the rest stays). A failed call (e.g.
/// over the maximum) keeps the selection.
pub(super) fn settle(state: ListState, sent: &[String], done: Result<BulkOutcome, ServerFnError>) {
    match done {
        Ok(outcome) => {
            state.outcome.set(Some(outcome_line(&outcome)));
            state
                .selection
                .retain(|key| !sent.iter().any(|id| id == key));
        }
        Err(err) => state
            .outcome
            .set(Some(OutcomeLine::new(Tone::Failed, error_text(&err)))),
    }
}

/// What a row menu item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAction {
    View,
    Cancel,
    /// Approve (`true`) or reject.
    Decide(bool),
}

/// The action of the row menu item `key` (an unknown key only opens the
/// detail, never decides).
pub(super) fn row_action(key: &str) -> RowAction {
    match key {
        CANCEL => RowAction::Cancel,
        "aprobar" => RowAction::Decide(true),
        "rechazar" => RowAction::Decide(false),
        _ => RowAction::View,
    }
}

/// "1 solicitud seleccionada", "N solicitudes seleccionadas".
pub(super) fn selected_requests(count: usize) -> String {
    if count == 1 {
        "1 solicitud seleccionada".to_owned()
    } else {
        format!("{count} solicitudes seleccionadas")
    }
}

pub(super) fn status_pill(status: &str) -> (StatusTone, &'static str) {
    match status {
        "approved" => (StatusTone::Success, "Aprobada"),
        "rejected" => (StatusTone::Danger, "Rechazada"),
        "cancelled" => (StatusTone::Neutral, "Cancelada"),
        _ => (StatusTone::Warning, "Pendiente"),
    }
}

fn columns() -> Vec<Column<TeamRequest>> {
    vec![
        Column::new("Nombre", |r: &TeamRequest| {
            view! { <PersonCell name=r.request.requester_name.clone() subtitle=person_line(r)/> }
        }),
        Column::new("Tipo de licencia", |r: &TeamRequest| {
            let reason = r.request.reason.clone().filter(|text| !text.trim().is_empty());
            view! {
                <span class="block">{r.request.leave_type_name.clone()}</span>
                {reason.map(|text| view! {
                    <span class="block max-w-80 truncate text-sm text-ink-muted">{text}</span>
                })}
            }
        }),
        Column::new("Estado", |r: &TeamRequest| {
            let (tone, label) = status_pill(&r.request.status);
            view! { <StatusPill tone>{label}</StatusPill> }
        })
        .sortable(SORT_STATUS),
        Column::new("Solicitada el", |r: &TeamRequest| {
            view! {
                <span class="whitespace-nowrap tabular-nums">{short_date(r.request.requested_on)}</span>
            }
        })
        .sortable(SORT_REQUESTED),
        Column::new("Fechas", |r: &TeamRequest| {
            view! { <DateRange start=r.request.start_date end=r.request.end_date/> }
        }),
        Column::new("Duración", |r: &TeamRequest| {
            view! { <span class="whitespace-nowrap tabular-nums">{days(r.request.days)}</span> }
        }),
    ]
}

/// The row menu of a team request: the detail always, the decisions
/// only while the viewer may take them (pending, not their own), and
/// the cancel of the viewer's own pending request.
pub(super) fn row_items(r: &TeamRequest) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::new(VIEW, "Ver detalle").with_icon(IconName::Eye)];
    if r.can_cancel {
        items.push(
            MenuItem::new(CANCEL, "Cancelar solicitud")
                .with_icon(IconName::X)
                .danger(),
        );
    }
    if r.can_decide {
        items.push(MenuItem::new("aprobar", "Aprobar").with_icon(IconName::Check));
        items.push(
            MenuItem::new("rechazar", "Rechazar")
                .with_icon(IconName::X)
                .danger(),
        );
    }
    items
}

/// The grey line under a requester's name: "correo · área".
fn person_line(r: &TeamRequest) -> String {
    [r.email.trim(), r.area.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn status_options() -> Vec<SelectOption> {
    vec![
        SelectOption::new("", "Todos los estados"),
        SelectOption::new("pending", "Pendientes"),
        SelectOption::new("approved", "Aprobadas"),
        SelectOption::new("rejected", "Rechazadas"),
        SelectOption::new("cancelled", "Canceladas"),
    ]
}

/// The list card: toolbar, bulk bar, outcome line, table and footer.
#[component]
pub(super) fn TeamRequestsList(
    rows: Vec<TeamRequest>,
    state: ListState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let selection = state.selection;
    // These rows replace the previous ones (first load or re-fetch): what
    // is no longer decidable leaves the selection.
    let decidable = StoredValue::new(decidable_ids(&rows));
    decidable.with_value(|ids| selection.retain(|key| ids.contains(key)));
    let all = StoredValue::new(rows);
    let shown = Signal::derive(move || {
        let query = state.query();
        all.with_value(|rows| visible(rows, &query))
    });
    let count = Signal::derive(move || shown.with(Vec::len));
    let decide = ServerAction::<BulkDecideLeaves>::new();
    let result = decide.value();
    let busy = decide.pending();
    // The ids of the decision in flight.
    let sent = StoredValue::new(Vec::<String>::new());

    // A new search or filter forgets the selection and the last outcome.
    Effect::new(move |seen: Option<()>| {
        state.search.track();
        state.status.track();
        if seen.is_some() {
            state.query_changed();
        }
    });

    // A finished decision: report it, unselect what was sent, re-fetch.
    Effect::new(move |_| {
        if let Some(done) = result.get() {
            result.set(None);
            sent.with_value(|ids| settle(state, ids, done));
            refresh.set(refresh.get_untracked() + 1);
        }
    });
    let send = move |ids: Vec<String>, approve: bool| {
        let ids = decidable.with_value(|decidable| sendable(ids, decidable));
        if ids.is_empty() || busy.get_untracked() {
            return;
        }
        sent.set_value(ids.clone());
        decide.dispatch(BulkDecideLeaves {
            ids,
            approve: approve.to_string(),
        });
    };

    let detail = DetailState::new();
    let key = |r: &TeamRequest| r.request.id.to_string();
    let mut table_columns = vec![selection.column_when(
        shown,
        key,
        |r: &TeamRequest| format!("la solicitud de {}", r.request.requester_name),
        |r: &TeamRequest| r.can_decide,
        NOT_DECIDABLE,
    )];
    table_columns.extend(columns());
    let actions = RowActions::new(
        row_items,
        move |row: String, action: String| match row_action(&action) {
            RowAction::View => detail.open(row),
            RowAction::Cancel => detail.open_cancelling(row),
            RowAction::Decide(approve) => send(vec![row], approve),
        },
    )
    .label(|r: &TeamRequest| format!("Acciones de la solicitud de {}", r.request.requester_name));

    // All applied: neutral; some: warning (both in the polite region);
    // none: danger, as an alert of its own.
    let line = move |failed: bool| {
        state
            .outcome
            .get()
            .filter(|line| (line.tone == Tone::Failed) == failed)
            .map(|line| {
                let (tone, class) = match line.tone {
                    Tone::Done => ("ok", "bg-surface-muted text-ink"),
                    Tone::Partial => ("parcial", "bg-warning-subtle text-warning-fg"),
                    Tone::Failed => ("error", "bg-danger-subtle text-danger-fg"),
                };
                view! {
                    <p
                        data-gestion="resultado"
                        data-tono=tone
                        role=failed.then_some("alert")
                        class=format!("mx-3 mb-3 rounded-control px-3 py-2 text-sm {class}")
                    >
                        {line.text}
                    </p>
                }
            })
    };

    view! {
        <div id=LIST_ID data-gestion="lista" class="mt-6 rounded-card border border-line bg-surface shadow-card">
            <div class="flex flex-wrap items-center gap-2 p-3">
                <SearchInput
                    value=state.search
                    label="Buscar por nombre o correo"
                    placeholder="Buscar por nombre o correo"
                    id="gestion-buscar"
                    class="min-w-52 flex-1"
                />
                <div class="w-52">
                    <SelectField
                        label="Estado"
                        hide_label=true
                        value=state.status
                        options=status_options()
                        id="gestion-estado"
                    />
                </div>
                <super::export::DownloadCsv state/>
            </div>
            <div class="px-3 empty:hidden">
                <BulkActionBar selection=selection count_text=Callback::new(selected_requests)>
                    <Button
                        size=ButtonSize::Sm
                        icon=IconName::Check
                        disabled=busy
                        on:click=move |_| send(selection.keys(), true)
                    >
                        "Aprobar"
                    </Button>
                    <Button
                        size=ButtonSize::Sm
                        variant=ButtonVariant::Outline
                        icon=IconName::X
                        disabled=busy
                        on:click=move |_| send(selection.keys(), false)
                    >
                        "Rechazar"
                    </Button>
                </BulkActionBar>
            </div>
            <div role="status" aria-live="polite" class="mt-3 empty:hidden">{move || line(false)}</div>
            <div class="mt-3 empty:hidden">{move || line(true)}</div>
            <DataTable
                rows=shown
                columns=table_columns
                row_key=key
                caption="Solicitudes de tu equipo, pendientes primero"
                id="gestion-solicitudes"
                sort=state.sort
                on_sort=move |next: SortState| state.sort.set(Some(next))
                row_actions=actions
                highlighted=selection.highlight()
                class="rounded-none border-x-0 border-b-0"
            >
                <TableEmpty slot>
                    <EmptyState
                        icon=IconName::CalendarDays
                        title="No hay solicitudes para mostrar"
                        description="Cuando tu equipo pida licencias, o cambies la búsqueda o el filtro, las vas a ver acá."
                    />
                </TableEmpty>
            </DataTable>
        </div>
        <LoadMoreFooter shown=count total=count on_load_more=|()| {} top_id=LIST_ID/>
        <RequestDetailDrawer state=detail refresh/>
    }
}

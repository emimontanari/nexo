//! "Solicitudes de tu equipo": the team's requests in a [`DataTable`]
//! with search, status filter, sort by status or date, multi-select with
//! bulk Aprobar / Rechazar, a per-row menu ("Ver detalle", plus Aprobar /
//! Rechazar where the viewer may decide), the "Detalle de la solicitud"
//! drawer (S8), the CSV of the rows on screen and the "N de M" footer.
//!
//! Decisions, single or bulk, go through [`BulkDecideLeaves`]: the server
//! applies the rules of one decision to every row and the outcome line
//! reports each kind of result. Rejecting asks for the reason first (S4 of
//! `odd/tasks/vacaciones-cierre.md`): the bulk bar's "Rechazar" opens an
//! inline form under it (one reason for every selected request), the row
//! menu's opens the drawer on its form. An approved request the viewer may
//! annul (S5) offers "Anular" in its menu, which opens the drawer's form.
//!
//! Only rows the viewer can decide (`can_decide`) are selectable and ever
//! sent; a selection that outlives a re-fetch is pruned to them. The
//! viewer's own pending request offers "Cancelar solicitud" in its menu,
//! which opens the drawer's confirmation.

use std::collections::BTreeSet;

use leptos::prelude::*;

use super::detail_view::{DetailState, VIEW};
use super::exception_view::exception_badge;
use super::format::{duration, short_date};
use super::period::DateRange;
use super::reason_form::{bulk_question, ReasonForm, BULK_REJECT};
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

/// Table state that outlives a re-fetch (decisions bump `refresh`): it is
/// created by the page, above the Suspense that rebuilds the list, so the
/// list, the drawer and their async answers never touch state of a list
/// instance that a refresh disposed.
#[derive(Clone, Copy)]
pub(super) struct ListState {
    pub search: RwSignal<String>,
    pub status: RwSignal<String>,
    pub sort: RwSignal<Option<SortState>>,
    /// Selected keys. Keys of rows that are no longer decidable (or not
    /// on screen) may stay in it: nothing writes it while the list is
    /// built; [`effective_selection`] is what counts.
    pub selection: Selection,
    /// The last decision's (or export's) outcome line.
    pub outcome: RwSignal<Option<OutcomeLine>>,
    /// `(search, status)` the outcome line was given for ([`Self::report`]).
    pub outcome_for: StoredValue<(String, String)>,
    /// The "Detalle de la solicitud" drawer (rendered by the page).
    pub detail: DetailState,
    /// The bulk bar asks for the rejection's reason (S4 of
    /// `odd/tasks/vacaciones-cierre.md`).
    pub rejecting: RwSignal<bool>,
    /// The reason typed for a bulk rejection.
    pub rejection: RwSignal<String>,
}

impl ListState {
    pub fn new() -> Self {
        Self {
            search: RwSignal::new(String::new()),
            status: RwSignal::new(String::new()),
            sort: RwSignal::new(Some(SortState::ascending(SORT_STATUS))),
            selection: Selection::new(),
            outcome: RwSignal::new(None),
            outcome_for: StoredValue::new((String::new(), String::new())),
            detail: DetailState::new(),
            rejecting: RwSignal::new(false),
            rejection: RwSignal::new(String::new()),
        }
    }

    /// Shows `line` for the search and filter on screen now.
    /// An answer that lands after the page was left finds it disposed and
    /// is dropped.
    pub fn report(self, line: OutcomeLine) {
        let query = (
            self.search.try_get_untracked(),
            self.status.try_get_untracked(),
        );
        let (Some(search), Some(status)) = query else {
            return;
        };
        self.outcome_for.set_value((search, status));
        self.outcome.set(Some(line));
    }

    /// The outcome line, only while the search and filter are the ones it
    /// was given for (tracked).
    pub fn shown_outcome(self) -> Option<OutcomeLine> {
        let query = (self.search.get(), self.status.get());
        let current = self.outcome_for.with_value(|given| *given == query);
        self.outcome.get().filter(|_| current)
    }

    /// A new search or filter: forget the selection (a bulk action never
    /// touches rows that are no longer on screen) and the last outcome.
    pub fn query_changed(self) {
        self.selection.clear();
        self.outcome.set(None);
        self.rejecting.set(false);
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
/// Id of the one hidden node holding [`NOT_DECIDABLE`].
pub(super) const REASON_ID: &str = "gestion-motivo-no-decidible";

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

/// The selected ids that count: rows on screen (`shown`) the viewer can
/// decide, in table order. Bar count, highlight and bulk sends use it.
pub(super) fn effective_selection(keys: &BTreeSet<String>, shown: &[TeamRequest]) -> Vec<String> {
    shown
        .iter()
        .filter(|row| row.can_decide)
        .map(|row| row.request.id.to_string())
        .filter(|id| keys.contains(id))
        .collect()
}

/// `ids` without the ones the viewer cannot decide.
pub(super) fn sendable(ids: Vec<String>, decidable: &BTreeSet<String>) -> Vec<String> {
    ids.into_iter()
        .filter(|id| decidable.contains(id))
        .collect()
}

/// Applies a decision's answer: the outcome line, and on an answer the
/// `sent` ids leave the selection (the rest stays) and the bulk reason
/// form closes empty. A failed call (e.g. over the maximum, or a refused
/// reason) keeps the selection and the form.
pub(super) fn settle(state: ListState, sent: &[String], done: Result<BulkOutcome, ServerFnError>) {
    match done {
        Ok(outcome) => {
            state.rejecting.set(false);
            state.rejection.set(String::new());
            state.report(outcome_line(&outcome));
            state
                .selection
                .retain(|key| !sent.iter().any(|id| id == key));
        }
        Err(err) => state.report(OutcomeLine::new(Tone::Failed, error_text(&err))),
    }
}

/// What a row menu item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAction {
    View,
    Cancel,
    /// Approve (`true`); a rejection asks for its reason ([`Self::Reject`]).
    Decide(bool),
    /// Open the drawer asking for the rejection's reason (S4).
    Reject,
    /// Open the drawer asking for the annulment's reason (S5).
    Annul,
}

/// Key of "Anular" in the row menu.
pub(super) const ANNUL: &str = "anular";

/// The action of the row menu item `key` (an unknown key only opens the
/// detail, never decides).
pub(super) fn row_action(key: &str) -> RowAction {
    match key {
        CANCEL => RowAction::Cancel,
        "aprobar" => RowAction::Decide(true),
        "rechazar" => RowAction::Reject,
        ANNUL => RowAction::Annul,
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
        "annulled" => (StatusTone::Neutral, "Anulada"),
        _ => (StatusTone::Warning, "Pendiente"),
    }
}

fn columns() -> Vec<Column<TeamRequest>> {
    vec![
        Column::new("Nombre", |r: &TeamRequest| {
            // S6 of `vacaciones-cierre`: the person's legajo is inactive.
            let inactive = r.inactive.then(|| {
                view! {
                    <span data-gestion="inactivo" class="shrink-0">
                        <StatusPill tone=StatusTone::Neutral>"Inactivo"</StatusPill>
                    </span>
                }
            });
            view! {
                <div class="flex min-w-0 items-center gap-2">
                    <PersonCell name=r.request.requester_name.clone() subtitle=person_line(r)/>
                    {inactive}
                </div>
            }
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
            // S9 of `politicas-empresa`: loaded as RR.HH.'s exception.
            let badge = r.exception.is_some().then(exception_badge);
            view! { <StatusPill tone>{label}</StatusPill> {badge} }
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
            let text = duration(
                &r.request.leave_type_unit,
                r.request.days,
                r.request.hours,
            );
            view! { <span class="whitespace-nowrap tabular-nums">{text}</span> }
        }),
    ]
}

/// The row menu of a team request: the detail always, the decisions
/// only while the viewer may take them (pending, not their own), the
/// cancel of the viewer's own pending request and the annulment of an
/// approved one the viewer may annul (S5 of `vacaciones-cierre`).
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
    if r.can_annul {
        items.push(
            MenuItem::new(ANNUL, "Anular")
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
        SelectOption::new("annulled", "Anuladas"),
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
    // The CSV is `vacaciones.exportar_equipo`'s.
    let exports = crate::permissions::held().has(crate::permissions::Permission::LeaveTeamExport);
    // Nothing below writes a signal while the list is built: a refresh
    // rebuilds it inside a Suspense, and a write here would re-run effects
    // of the previous, already disposed, list. Stale selected keys are
    // filtered by `chosen` instead.
    let decidable = StoredValue::new(decidable_ids(&rows));
    let all = StoredValue::new(rows);
    let shown = Signal::derive(move || {
        let query = state.query();
        all.with_value(|rows| visible(rows, &query))
    });
    let count = Signal::derive(move || shown.with(Vec::len));
    let chosen = Signal::derive(move || {
        let keys: BTreeSet<String> = selection.keys().into_iter().collect();
        shown.with(|rows| effective_selection(&keys, rows))
    });
    let chosen_count = Signal::derive(move || chosen.with(Vec::len));
    let decide = ServerAction::<BulkDecideLeaves>::new();
    let result = decide.value();
    let busy = decide.pending();
    // The ids of the decision in flight.
    let sent = StoredValue::new(Vec::<String>::new());

    // A finished decision: report it and unselect what was sent (both on
    // page-owned state), then re-fetch. `refresh` is strictly last: it is
    // what later disposes this list.
    Effect::new(move |_| {
        if let Some(done) = result.get() {
            result.set(None);
            sent.with_value(|ids| settle(state, ids, done));
            refresh.set(refresh.get_untracked() + 1);
        }
    });
    // `reason`: a rejection's (S4 of `vacaciones-cierre`), asked first.
    let send = move |ids: Vec<String>, approve: bool, reason: Option<String>| {
        let ids = decidable.with_value(|decidable| sendable(ids, decidable));
        if ids.is_empty() || busy.get_untracked() {
            return;
        }
        sent.set_value(ids.clone());
        decide.dispatch(BulkDecideLeaves {
            ids,
            approve: approve.to_string(),
            reason,
        });
    };
    let bulk_reject = move || {
        (state.rejecting.get() && chosen_count.get() > 0).then(|| {
            let back = Callback::new(move |()| state.rejecting.set(false));
            let confirm =
                Callback::new(move |reason| send(chosen.get_untracked(), false, Some(reason)));
            let title = Signal::derive(move || bulk_question(chosen_count.get()));
            view! {
                <div data-gestion="rechazar" class="mt-3">
                    <ReasonForm
                        copy=BULK_REJECT
                        value=state.rejection
                        busy=busy.into()
                        on_confirm=confirm
                        on_back=back
                        title
                    />
                </div>
            }
        })
    };

    let detail = state.detail;
    let key = |r: &TeamRequest| r.request.id.to_string();
    let mut table_columns = vec![selection.column_when(
        shown,
        key,
        |r: &TeamRequest| format!("la solicitud de {}", r.request.requester_name),
        |r: &TeamRequest| r.can_decide,
        NOT_DECIDABLE,
        REASON_ID,
    )];
    let highlight = Callback::new(move |key: String| {
        decidable.with_value(|ids| ids.contains(&key)) && selection.is_selected(&key)
    });
    table_columns.extend(columns());
    let actions = RowActions::new(
        row_items,
        move |row: String, action: String| match row_action(&action) {
            RowAction::View => detail.open(row),
            RowAction::Cancel => detail.open_cancelling(row),
            RowAction::Decide(approve) => send(vec![row], approve, None),
            RowAction::Reject => detail.open_rejecting(row),
            RowAction::Annul => detail.open_annulling(row),
        },
    )
    .label(|r: &TeamRequest| format!("Acciones de la solicitud de {}", r.request.requester_name));

    // All applied: neutral; some: warning (both in the polite region);
    // none: danger, as an alert of its own.
    let line = move |failed: bool| {
        state
            .shown_outcome()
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
                {exports.then(|| view! { <super::export::DownloadCsv state/> })}
            </div>
            <div class="px-3 empty:hidden">
                <BulkActionBar
                    selection=selection
                    count=chosen_count
                    count_text=Callback::new(selected_requests)
                >
                    <Button
                        size=ButtonSize::Sm
                        icon=IconName::Check
                        disabled=busy
                        on:click=move |_| send(chosen.get_untracked(), true, None)
                    >
                        "Aprobar"
                    </Button>
                    <Button
                        size=ButtonSize::Sm
                        variant=ButtonVariant::Outline
                        icon=IconName::X
                        disabled=busy
                        on:click=move |_| state.rejecting.set(true)
                    >
                        "Rechazar"
                    </Button>
                </BulkActionBar>
                {bulk_reject}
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
                highlighted=highlight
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
    }
}

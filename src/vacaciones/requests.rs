//! "Mis solicitudes": the signed-in employee's requests in a full-width
//! [`DataTable`] (64 px rows), newest first; "Solicitada el" flips the
//! order. An empty state stands in the table when there are none. Each
//! row's menu opens its "Detalle de la solicitud" ([`RequestDetailDrawer`],
//! S8): the person's own view, without approval actions. A pending request
//! also offers "Cancelar solicitud" (S1 of `vacaciones-cancelar.md`),
//! which opens the same drawer asking to confirm the cancellation.

use leptos::prelude::*;

use super::detail_view::{DetailState, RequestDetailDrawer, VIEW};
use super::format::{duration, short_date};
use super::period::DateRange;
use crate::leaves::LeaveRequestView;
use crate::ui::{
    Column, DataTable, EmptyState, IconName, MenuItem, RowActions, SortDirection, SortState,
    StatusPill, StatusTone, TableEmpty,
};

/// Sort key of "Solicitada el".
const REQUESTED: &str = "solicitada";
/// Key of "Cancelar solicitud" in the row menus.
pub(super) const CANCEL: &str = "cancelar";

/// The row menu of the person's own request: the detail always, the
/// cancellation while it is still pending (the server checks again).
pub(super) fn row_items(r: &LeaveRequestView) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::new(VIEW, "Ver detalle").with_icon(IconName::Eye)];
    if r.status == "pending" {
        items.push(
            MenuItem::new(CANCEL, "Cancelar solicitud")
                .with_icon(IconName::X)
                .danger(),
        );
    }
    items
}

/// Pill of a request status.
pub(super) fn status(status: &str) -> (StatusTone, &'static str) {
    match status {
        "approved" => (StatusTone::Success, "Aprobada"),
        "rejected" => (StatusTone::Danger, "Rechazada"),
        "cancelled" => (StatusTone::Neutral, "Cancelada"),
        "annulled" => (StatusTone::Neutral, "Anulada"),
        _ => (StatusTone::Warning, "Pendiente"),
    }
}

fn columns() -> Vec<Column<LeaveRequestView>> {
    vec![
        Column::new("Tipo de licencia", |r: &LeaveRequestView| {
            let reason = r.reason.clone().filter(|text| !text.trim().is_empty());
            view! {
                <span class="block">{r.leave_type_name.clone()}</span>
                {reason.map(|text| view! {
                    <span class="block max-w-80 truncate text-sm text-ink-muted">{text}</span>
                })}
            }
        }),
        Column::new("Estado", |r: &LeaveRequestView| {
            let (tone, label) = status(&r.status);
            // S4 of `vacaciones-cierre`: why it was rejected.
            let reason = r.rejection_reason.clone().map(|text| {
                let full = text.clone();
                view! {
                    <span
                        data-vacaciones="motivo-rechazo"
                        class="mt-1 block max-w-60 truncate text-sm text-ink-muted"
                        title=full
                    >
                        {text}
                    </span>
                }
            });
            view! { <StatusPill tone>{label}</StatusPill> {reason} }
        }),
        Column::new("Solicitada el", |r: &LeaveRequestView| {
            view! { <span class="whitespace-nowrap tabular-nums">{short_date(r.requested_on)}</span> }
        })
        .sortable(REQUESTED),
        Column::new("Fechas", |r: &LeaveRequestView| {
            view! { <DateRange start=r.start_date end=r.end_date/> }
        }),
        Column::new("Duración", |r: &LeaveRequestView| {
            let text = duration(&r.leave_type_unit, r.days, r.hours);
            view! { <span class="whitespace-nowrap tabular-nums">{text}</span> }
        }),
    ]
}

/// The table of the employee's requests (server order: newest first);
/// `refresh` re-fetches the list after a cancellation.
#[component]
pub(super) fn MyRequestsTable(
    requests: Vec<LeaveRequestView>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let sort = RwSignal::new(Some(SortState::descending(REQUESTED)));
    let requests = StoredValue::new(requests);
    let rows = Signal::derive(move || {
        let mut rows = requests.get_value();
        let oldest_first = sort.with(|sort| {
            sort.as_ref()
                .is_some_and(|sort| sort.direction == SortDirection::Ascending)
        });
        if oldest_first {
            rows.reverse();
        }
        rows
    });
    let detail = DetailState::new();
    let actions = RowActions::new(row_items, move |row: String, action: String| {
        if action == CANCEL {
            detail.open_cancelling(row);
        } else if action == VIEW {
            detail.open(row);
        }
    })
    .label(|_: &LeaveRequestView| "Acciones de la solicitud".to_owned());
    view! {
        <div data-vacaciones="tabla">
            <DataTable
                rows=rows
                columns=columns()
                row_key=|r: &LeaveRequestView| r.id.to_string()
                caption="Mis solicitudes"
                id="vacaciones-solicitudes"
                sort=sort
                on_sort=move |next: SortState| sort.set(Some(next))
                row_actions=actions
                class="mt-4 shadow-card"
            >
                <TableEmpty slot>
                    <EmptyState
                        icon=IconName::CalendarDays
                        title="Todavía no pediste licencias"
                        description="Cuando pidas vacaciones o permisos, los vas a ver acá con su estado."
                    />
                </TableEmpty>
            </DataTable>
            <RequestDetailDrawer state=detail refresh/>
        </div>
    }
}

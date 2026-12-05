//! "Mis solicitudes": the signed-in employee's requests in a full-width
//! [`DataTable`] (64 px rows), newest first; "Solicitada el" flips the
//! order. An empty state stands in the table when there are none.

use leptos::prelude::*;

use super::format::{date_range, days, short_date};
use crate::leaves::LeaveRequestView;
use crate::ui::{
    Column, DataTable, EmptyState, IconName, SortDirection, SortState, StatusPill, StatusTone,
    TableEmpty,
};

/// Sort key of "Solicitada el".
const REQUESTED: &str = "solicitada";

/// Pill of a request status.
fn status(status: &str) -> (StatusTone, &'static str) {
    match status {
        "approved" => (StatusTone::Success, "Aprobada"),
        "rejected" => (StatusTone::Danger, "Rechazada"),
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
            view! { <StatusPill tone>{label}</StatusPill> }
        }),
        Column::new("Solicitada el", |r: &LeaveRequestView| {
            view! { <span class="whitespace-nowrap tabular-nums">{short_date(r.requested_on)}</span> }
        })
        .sortable(REQUESTED),
        Column::new("Fechas", |r: &LeaveRequestView| {
            view! {
                <span class="whitespace-nowrap tabular-nums">
                    {date_range(r.start_date, r.end_date)}
                </span>
            }
        }),
        Column::new("Duración", |r: &LeaveRequestView| {
            view! { <span class="whitespace-nowrap tabular-nums">{days(r.days)}</span> }
        }),
    ]
}

/// The table of the employee's requests (server order: newest first).
#[component]
pub(super) fn MyRequestsTable(requests: Vec<LeaveRequestView>) -> impl IntoView {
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
        </div>
    }
}

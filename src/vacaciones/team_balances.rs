//! "Saldos de tu equipo": one row per person and leave type of the
//! tenant, with the days used, available (capped types, with the part
//! carried from the previous period below; uncapped ones say "Sin tope")
//! and pending, for one vacation period. The numbers are those of "Mis
//! saldos" ([`super::data::ssr::balances`]); no new rules.

use leptos::prelude::*;

use super::data::LeaveBalance;
use super::format::{carried_line, days, period_line, short_date};
use super::team::{MemberBalances, TeamBalances};
use crate::ui::{Column, DataTable, EmptyState, IconName, PersonCell, TableEmpty};

/// One row: a person and one of their balances.
#[derive(Clone)]
struct Row {
    member: MemberBalances,
    balance: LeaveBalance,
}

fn columns() -> Vec<Column<Row>> {
    vec![
        Column::new("Nombre", |r: &Row| {
            view! { <PersonCell name=r.member.name.clone() subtitle=r.member.area.clone()/> }
        }),
        Column::new("Tipo de licencia", |r: &Row| r.balance.name.clone()),
        Column::new("Utilizado", |r: &Row| {
            view! { <span class="whitespace-nowrap tabular-nums">{days(r.balance.used_days)}</span> }
        }),
        Column::new("Disponible", |r: &Row| match r.balance.remaining_days {
            Some(available) => {
                let (carried, older) = (r.balance.carried_left_days, r.balance.carried_older);
                let carried = (carried > 0).then(|| {
                    view! {
                        <span class="block text-xs text-ink-muted">
                            {carried_line(carried, older)}
                        </span>
                    }
                });
                view! {
                    <span class="whitespace-nowrap tabular-nums">{days(available)}</span>
                    {carried}
                }
                .into_any()
            }
            None => view! { <span class="text-ink-muted">"Sin tope"</span> }.into_any(),
        }),
        Column::new("Pendiente", |r: &Row| {
            view! {
                <span class="whitespace-nowrap tabular-nums">{days(r.balance.pending_days)}</span>
            }
        }),
    ]
}

/// The table of every balance of the team.
#[component]
pub(super) fn TeamBalancesTable(team: TeamBalances) -> impl IntoView {
    let rows: Vec<Row> = team
        .members
        .into_iter()
        .flat_map(|member| {
            member.balances.clone().into_iter().map(move |balance| Row {
                member: member.clone(),
                balance,
            })
        })
        .collect();
    let caption = format!(
        "Saldos del período {} (hasta el {}) de tu equipo por persona y tipo de licencia",
        team.period,
        short_date(team.period_end)
    );
    let period = period_line(team.period, team.period_end);
    view! {
        <div data-gestion="saldos">
            <p data-gestion="periodo" class="mt-2 text-sm text-ink-muted">{period}</p>
            <DataTable
                rows=rows
                columns=columns()
                row_key=|r: &Row| format!("{}-{}", r.member.id, r.balance.code)
                caption=caption
                id="gestion-saldos"
                class="mt-4 shadow-card"
            >
                <TableEmpty slot>
                    <EmptyState
                        icon=IconName::Users
                        title="Todavía no tenés personas a cargo"
                        description="Cuando alguien te tenga como líder, vas a ver sus saldos acá."
                    />
                </TableEmpty>
            </DataTable>
        </div>
    }
}

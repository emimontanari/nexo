//! "Gestión" (`/panel/aprobaciones`): the leader's and admin's view,
//! laid out after `design/vacaciones-humand/03-gestion-lider.html` with
//! the kit of [`crate::ui`].
//!
//! - Tabs (40 px, the tab in the URL): Solicitudes (with the count of
//!   requests the viewer can decide), Saldos and Calendario.
//! - Solicitudes: [`super::team_requests`]; Saldos: [`super::team_balances`];
//!   Calendario: the team's absences calendar with every leave type
//!   ([`super::calendar::AbsencesCalendar`], artboard 04, #46).
//! - "Solicitar por alguien" (both lists): the request drawer with a
//!   "¿Para quién es la solicitud?" block ([`super::request`]).
//!
//! Each part follows the permission behind it, as the shell brought it
//! (T9 of `odd/tasks/usuarios-roles-ajustes.md`): Solicitudes for who sees
//! the team (`vacaciones.ver_equipo`) or decides (`vacaciones.decidir`,
//! also a named approver: S19), Saldos and Calendario for who sees the
//! team, "Solicitar por alguien" for `vacaciones.solicitar_por_otro`; the
//! server functions refuse the rest with their own error. Every Suspense
//! awaits Resources, so the server streams their data (L17 of
//! `odd/tasks/ui-foundation.md`).

use leptos::prelude::*;

use super::calendar::{AbsencesCalendar, Scope};
use super::data::MyBalances;
use super::detail_view::RequestDetailDrawer;
use super::page::load_error;
use super::request::RequestDrawer;
use super::team::{team_leave_balances, team_leave_requests, TeamBalances, TeamRequest};
use super::team_balances::TeamBalancesTable;
use super::team_requests::{ListState, TeamRequestsList};
use crate::ui::{use_active_tab, Button, IconName, Skeleton, SkeletonKind, Tab, Tabs};

/// Query parameter of the active tab.
const TAB_PARAM: &str = "tab";
/// Id of the tab panel.
const PANEL_ID: &str = "gestion-panel";
const SALDOS: &str = "saldos";
const CALENDARIO: &str = "calendario";
/// Accessible name of the page and its tab list.
const TITLE: &str = "Gestión de vacaciones y permisos";

/// What the viewer holds here, as their shell brought it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Offered {
    /// `vacaciones.ver_equipo`: the team's lists.
    pub team: bool,
    /// The requests: the team's, or the ones the viewer decides.
    pub requests: bool,
    /// `vacaciones.solicitar_por_otro`.
    pub on_behalf: bool,
}

impl Offered {
    pub(super) fn of(held: &crate::permissions::Held) -> Self {
        use crate::permissions::Permission as P;
        let team = held.has(P::LeaveTeam);
        Offered {
            team,
            requests: team || held.has(P::LeaveDecide),
            on_behalf: held.has(P::LeaveOnBehalf),
        }
    }
}

/// The tabs `offered` opens.
pub(super) fn tabs(pending: Option<u32>, offered: Offered) -> Vec<Tab> {
    let mut requests = Tab::new("solicitudes", "Solicitudes");
    requests.count = pending.filter(|count| *count > 0);
    let mut tabs = Vec::new();
    if offered.requests {
        tabs.push(requests);
    }
    if offered.team {
        tabs.push(Tab::new(SALDOS, "Saldos"));
        tabs.push(Tab::new(CALENDARIO, "Calendario"));
    }
    tabs
}

/// "Gestión de vacaciones y permisos" (`/panel/aprobaciones`).
#[component]
pub fn AprobacionesPage() -> impl IntoView {
    let offered = Offered::of(&crate::permissions::held());
    // Bumped by every decision and request: both lists re-fetch. Each is
    // read only by who holds it (the resources exist either way).
    let refresh = RwSignal::new(0i64);
    let requests = Resource::new(
        move || refresh.get(),
        move |_| async move {
            if offered.requests {
                team_leave_requests().await
            } else {
                Ok(Vec::new())
            }
        },
    );
    let team = Resource::new(
        move || refresh.get(),
        move |_| async move {
            if offered.team {
                team_leave_balances().await
            } else {
                Err(ServerFnError::new(crate::permissions::roles::DENIED))
            }
        },
    );
    // Owned here, above the Suspense that rebuilds the list on every
    // refresh: the selection, the outcome line and the detail drawer.
    let state = ListState::new();
    // "Solicitar por alguien": its estimate in another period and its área
    // quota (S6 of `odd/tasks/politicas-empresa.md`), likewise.
    provide_context(super::period_estimate::PeriodBalances::new());
    provide_context(super::quota::QuotaChecks::new());
    // A new search or filter forgets the selection and the last outcome.
    // The effect lives with the page, not with a list instance, so a
    // rebuild never loses it.
    Effect::new(move |seen: Option<()>| {
        state.search.track();
        state.status.track();
        if seen.is_some() {
            state.query_changed();
        }
    });
    let active = use_active_tab(TAB_PARAM, &tabs(None, offered));
    let tab_list = move |pending: Option<u32>| {
        view! { <Tabs tabs=tabs(pending, offered) label=TITLE param=TAB_PARAM panel_id=PANEL_ID/> }
    };
    view! {
        <div data-gestion="page" class="pb-6">
            <h1 class="sr-only">{TITLE}</h1>
            {(!offered.requests).then(|| view! {
                <p role="alert" class="mt-6 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {crate::permissions::roles::DENIED}
                </p>
            })}
            <Transition fallback=move || tab_list(None)>
                {move || Suspend::new(async move {
                    // What the viewer can decide now (never their own).
                    let pending = requests.await.ok().map(|rows| {
                        rows.iter().filter(|r| r.can_decide).count() as u32
                    });
                    tab_list(pending)
                })}
            </Transition>
            <div
                id=PANEL_ID
                role="tabpanel"
                aria-labelledby=move || format!("{TAB_PARAM}-tab-{}", active.get())
            >
                {move || match active.get().as_str() {
                    SALDOS => view! { <BalancesTab team refresh/> }.into_any(),
                    CALENDARIO => view! { <CalendarTab team refresh detail=state.detail/> }.into_any(),
                    _ if offered.requests => view! { <RequestsTab requests team state refresh/> }.into_any(),
                    _ => ().into_any(),
                }}
            </div>
            <RequestDetailDrawer state=state.detail refresh/>
        </div>
    }
}

/// Title, grey line and (when the team loaded) "Solicitar por alguien"
/// of a list.
#[component]
fn ListHeader(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    team: Option<TeamBalances>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    // "Solicitar por alguien" is `vacaciones.solicitar_por_otro`'s.
    let on_behalf = Offered::of(&crate::permissions::held()).on_behalf;
    view! {
        <div class="mt-6 flex flex-wrap items-start justify-between gap-4">
            <div>
                <h2 id=id class="text-2xl font-semibold text-ink">{title}</h2>
                <p class="text-ink-muted">{subtitle}</p>
            </div>
            {team.filter(|_| on_behalf).map(|team| view! { <OnBehalf team refresh/> })}
        </div>
    }
}

/// "Solicitar por alguien" and its drawer, limited to the people the
/// viewer manages.
#[component]
fn OnBehalf(team: TeamBalances, refresh: RwSignal<i64>) -> impl IntoView {
    let open = RwSignal::new(false);
    let data = MyBalances {
        period: team.period,
        period_end: team.period_end,
        period_start: None,
        projected: None,
        balances: Vec::new(),
        warning_rules: team.warning_rules.clone(),
        approver: None,
        hours_bank: None,
    };
    view! {
        <Button
            icon=IconName::UserPlus
            attr:data-gestion="por-alguien"
            attr:aria-haspopup="dialog"
            attr:aria-expanded=move || if open.get() { "true" } else { "false" }
            on:click=move |_| open.set(true)
        >
            "Solicitar por alguien"
        </Button>
        <RequestDrawer open data refresh team/>
    }
}

/// One Transition per tab (header and list share it): the server streams
/// both resources with the HTML.
#[component]
fn RequestsTab(
    requests: Resource<Result<Vec<TeamRequest>, ServerFnError>>,
    team: Resource<Result<TeamBalances, ServerFnError>>,
    state: ListState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let header = move |team: Option<TeamBalances>| {
        view! {
            <ListHeader
                id="gestion-sol-title"
                title="Solicitudes de tu equipo"
                subtitle="Aprobá, rechazá o descargá las licencias que pidió tu equipo."
                team
                refresh
            />
        }
    };
    view! {
        <section aria-labelledby="gestion-sol-title">
            <Transition fallback=move || view! {
                {header(None)}
                <Skeleton kind=SkeletonKind::Table class="mt-6"/>
            }>
                {move || Suspend::new(async move {
                    let team = team.await.ok();
                    let list = match requests.await {
                        Ok(rows) => view! { <TeamRequestsList rows state refresh/> }.into_any(),
                        Err(err) => load_error(err).into_any(),
                    };
                    view! { {header(team)} {list} }
                })}
            </Transition>
        </section>
    }
}

/// Calendario: header with "Solicitar por alguien" and the team's
/// calendar; a request made here re-fetches the month, and a bar opens
/// its request in the page's detail drawer.
#[component]
fn CalendarTab(
    team: Resource<Result<TeamBalances, ServerFnError>>,
    refresh: RwSignal<i64>,
    detail: super::detail_view::DetailState,
) -> impl IntoView {
    let header = move |team: Option<TeamBalances>| {
        view! {
            <ListHeader
                id="gestion-cal-title"
                title="Calendario de ausencias"
                subtitle="Quién falta cada día y por qué. Revisalo antes de aprobar para no dejar un área sin cobertura."
                team
                refresh
            />
        }
    };
    view! {
        <section data-gestion="calendario" aria-labelledby="gestion-cal-title">
            <Transition fallback=move || header(None)>
                {move || Suspend::new(async move { header(team.await.ok()) })}
            </Transition>
            <AbsencesCalendar scope=Scope::Team refresh detail/>
        </section>
    }
}

#[component]
fn BalancesTab(
    team: Resource<Result<TeamBalances, ServerFnError>>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let header = move |team: Option<TeamBalances>| {
        view! {
            <ListHeader
                id="gestion-sal-title"
                title="Saldos de tu equipo"
                subtitle="Días usados, disponibles y pendientes de cada persona."
                team
                refresh
            />
        }
    };
    view! {
        <section aria-labelledby="gestion-sal-title">
            <Transition fallback=move || view! {
                {header(None)}
                <Skeleton kind=SkeletonKind::Table class="mt-6"/>
            }>
                {move || Suspend::new(async move {
                    match team.await {
                        Ok(team) => view! {
                            {header(Some(team.clone()))}
                            <TeamBalancesTable team/>
                        }
                        .into_any(),
                        Err(err) => view! { {header(None)} {load_error(err)} }.into_any(),
                    }
                })}
            </Transition>
        </section>
    }
}

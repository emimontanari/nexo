//! The page: a visually hidden title, the Solicitudes / Calendario tabs
//! (40 px, the tab in the URL) and the panel of the active tab.
//!
//! Every Suspense awaits Resources (never a server fn directly): the
//! server streams their values with the HTML so the client hydrates the
//! same content (L17 of `odd/tasks/ui-foundation.md`).

use leptos::prelude::*;

use super::balances::{BalancesSection, BalancesTitle, TITLE_ID};
use super::data::my_leave_balances;
use super::request::error_text;
use super::requests::MyRequestsTable;
use crate::auth::Role;
use crate::leaves::my_leave_requests;
use crate::muro::muro_viewer;
use crate::ui::{use_active_tab, EmptyState, IconName, Skeleton, SkeletonKind, Tab, Tabs};

/// Query parameter of the active tab.
const TAB_PARAM: &str = "tab";
/// Id of the tab panel.
const PANEL_ID: &str = "vacaciones-panel";
/// Key of the Calendario tab.
const CALENDAR: &str = "calendario";

fn tabs() -> Vec<Tab> {
    vec![
        Tab::new("solicitudes", "Solicitudes"),
        Tab::new(CALENDAR, "Calendario"),
    ]
}

/// "Mis vacaciones" (`/panel/vacaciones`).
#[component]
pub fn VacacionesPage() -> impl IntoView {
    let active = use_active_tab(TAB_PARAM, &tabs());
    view! {
        <div data-vacaciones="page" class="pb-6">
            <h1 class="sr-only">"Vacaciones y permisos"</h1>
            <Tabs tabs=tabs() label="Vacaciones y permisos" param=TAB_PARAM panel_id=PANEL_ID/>
            <div
                id=PANEL_ID
                role="tabpanel"
                aria-labelledby=move || format!("{TAB_PARAM}-tab-{}", active.get())
            >
                {move || {
                    if active.get() == CALENDAR {
                        view! { <CalendarPanel/> }.into_any()
                    } else {
                        view! { <RequestsPanel/> }.into_any()
                    }
                }}
            </div>
        </div>
    }
}

/// Solicitudes: "Mis saldos" and "Mis solicitudes". A sent request bumps
/// `refresh`, and both re-fetch.
#[component]
fn RequestsPanel() -> impl IntoView {
    let refresh = RwSignal::new(0i64);
    let balances = Resource::new(move || refresh.get(), |_| my_leave_balances());
    let requests = Resource::new(move || refresh.get(), |_| my_leave_requests());
    view! {
        <section aria-labelledby=TITLE_ID>
            <Transition fallback=|| view! {
                <BalancesTitle/>
                <Skeleton kind=SkeletonKind::Card class="mt-6"/>
            }>
                {move || Suspend::new(async move {
                    match balances.await {
                        Ok(data) => view! { <BalancesSection data refresh/> }.into_any(),
                        Err(err) => view! { <BalancesTitle/> {load_error(err)} }.into_any(),
                    }
                })}
            </Transition>
        </section>
        <section aria-labelledby="vac-mis-title">
            <div class="mt-7 flex min-h-8 items-center">
                <h2 id="vac-mis-title" class="text-2xl font-semibold text-ink">"Mis solicitudes"</h2>
            </div>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table class="mt-4"/> }>
                {move || Suspend::new(async move {
                    match requests.await {
                        Ok(requests) => view! { <MyRequestsTable requests/> }.into_any(),
                        Err(err) => load_error(err).into_any(),
                    }
                })}
            </Transition>
        </section>
    }
}

/// Calendario: the calendar is not built yet (#46). Leaders and admins
/// get a link to the Calendario tab of Aprobaciones (the team month
/// view), the only absence view there is; collaborators have no link
/// (Aprobaciones is not theirs).
#[component]
fn CalendarPanel() -> impl IntoView {
    let viewer = Resource::new(|| (), |_| muro_viewer());
    view! {
        <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="mt-6"/> }>
            {move || Suspend::new(async move {
                let approver = viewer
                    .await
                    .is_ok_and(|viewer| matches!(viewer.role, Role::Admin | Role::Leader));
                view! { <CalendarSoon approver/> }
            })}
        </Suspense>
    }
}

#[component]
fn CalendarSoon(approver: bool) -> impl IntoView {
    let state = if approver {
        view! {
            <EmptyState
                icon=IconName::CalendarDays
                title="El calendario llega pronto"
                description="Mientras tanto, las ausencias aprobadas de tu equipo están en Aprobaciones."
                action_label="Ver ausencias del equipo"
                action_href="/panel/aprobaciones?tab=calendario"
            />
        }
        .into_any()
    } else {
        view! {
            <EmptyState
                icon=IconName::CalendarDays
                title="El calendario llega pronto"
                description="Mientras tanto, seguí tus pedidos en la pestaña Solicitudes."
            />
        }
        .into_any()
    };
    view! {
        <div
            data-vacaciones="calendario"
            class="mt-6 rounded-card border border-line bg-surface shadow-card"
        >
            {state}
        </div>
    }
}

/// A load failure inside a section.
pub(super) fn load_error(err: ServerFnError) -> impl IntoView {
    view! {
        <p role="alert" class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
            {error_text(&err)}
        </p>
    }
}

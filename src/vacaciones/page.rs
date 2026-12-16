//! The page: a visually hidden title, the Solicitudes / Calendario tabs
//! (40 px, the tab in the URL) and the panel of the active tab.
//!
//! Every Suspense awaits Resources (never a server fn directly): the
//! server streams their values with the HTML so the client hydrates the
//! same content (L17 of `odd/tasks/ui-foundation.md`).

use leptos::prelude::*;

use super::admin::editor::LeaveTypeEditor;
use super::admin::page::CatalogState;
use super::balances::{BalancesSection, BalancesTitle, TITLE_ID};
use super::calendar::{AbsencesCalendar, Scope};
use super::data::my_leave_balances;
use super::detail_view::{DetailState, RequestDetailDrawer};
use super::request::error_text;
use super::requests::MyRequestsTable;
use super::types_panel::TypesDrawer;
use crate::leaves::my_leave_requests;
use crate::permissions::{Held, Permission};
use crate::ui::{use_active_tab, Skeleton, SkeletonKind, Tab, Tabs};

/// Query parameter of the active tab.
const TAB_PARAM: &str = "tab";
/// Id of the tab panel.
const PANEL_ID: &str = "vacaciones-panel";
/// Key of the Calendario tab.
const CALENDAR: &str = "calendario";

/// The tabs `held` offers: Solicitudes with `vacaciones.solicitar`,
/// Calendario with `vacaciones.ver_area`.
fn tabs(held: &Held) -> Vec<Tab> {
    let mut tabs = Vec::new();
    if held.has(Permission::LeaveRequestOwn) {
        tabs.push(Tab::new("solicitudes", "Solicitudes"));
    }
    if held.has(Permission::LeaveArea) {
        tabs.push(Tab::new(CALENDAR, "Calendario"));
    }
    tabs
}

/// "Mis vacaciones" (`/panel/vacaciones`): the tabs the user holds (what
/// the shell brought); without either, the refusal every guard gives.
#[component]
pub fn VacacionesPage() -> impl IntoView {
    let offered = tabs(&crate::permissions::held());
    // Hooks are established before any conditional render: the denial is a
    // branch of the view, never an early return.
    let active = use_active_tab(TAB_PARAM, &offered);
    let denied = offered.is_empty();
    view! {
        <div data-vacaciones="page" class="pb-6">
            <h1 class="sr-only">"Vacaciones y permisos"</h1>
            {if denied {
                load_error(ServerFnError::new(crate::permissions::roles::DENIED)).into_any()
            } else {
                view! {
                    <Tabs tabs=offered label="Vacaciones y permisos" param=TAB_PARAM panel_id=PANEL_ID/>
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
                }
                .into_any()
            }}
        </div>
    }
    .into_any()
}

/// Solicitudes: "Mis saldos" and "Mis solicitudes". A sent request bumps
/// `refresh`, and both re-fetch; so does a change of the types made from
/// "Ver más" (S8 of `odd/tasks/licencias-referencia.md`), whose panel and
/// type editor live here, above the Suspense that redraws the cards.
#[component]
fn RequestsPanel() -> impl IntoView {
    let refresh = RwSignal::new(0i64);
    // The open balance card's side panel (S7 of
    // `odd/tasks/licencias-referencia.md`), kept above the Suspense too.
    let panel = RwSignal::new(None::<String>);
    // "Ver más": the "Tipos de solicitudes" panel, and the catalog state
    // of its admin section (its `refresh` is the page's).
    let types_open = RwSignal::new(false);
    let catalog = CatalogState {
        refresh,
        ..CatalogState::new()
    };
    // The drawer's estimate in another period, kept above the Suspense
    // that rebuilds the drawer on every refresh.
    provide_context(super::period_estimate::PeriodBalances::new());
    // The área quota (S6 of `odd/tasks/politicas-empresa.md`), likewise.
    provide_context(super::quota::QuotaChecks::new());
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
                        Ok(data) => view! { <BalancesSection data refresh panel types_open/> }.into_any(),
                        Err(err) => view! { <BalancesTitle/> {load_error(err)} }.into_any(),
                    }
                })}
            </Transition>
            <TypesDrawer open=types_open balances panel state=catalog/>
            <LeaveTypeEditor state=catalog.editor refresh/>
        </section>
        <section aria-labelledby="vac-mis-title">
            <div class="mt-7 flex min-h-8 items-center">
                <h2 id="vac-mis-title" class="text-2xl font-semibold text-ink">"Mis solicitudes"</h2>
            </div>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table class="mt-4"/> }>
                {move || Suspend::new(async move {
                    match requests.await {
                        Ok(requests) => view! { <MyRequestsTable requests refresh/> }.into_any(),
                        Err(err) => load_error(err).into_any(),
                    }
                })}
            </Transition>
        </section>
    }
}

/// Calendario: the absences calendar of the viewer's área
/// ([`AbsencesCalendar`]): requested and approved days of everyone in it;
/// the server only sends the types the viewer may see (S6, S7). A bar the
/// viewer may open opens its "Detalle de la solicitud"; cancelling there
/// re-fetches the month.
#[component]
fn CalendarPanel() -> impl IntoView {
    let refresh = RwSignal::new(0i64);
    let detail = DetailState::new();
    view! {
        <section data-vacaciones="calendario" aria-labelledby="vac-cal-title">
            <div class="mt-6">
                <h2 id="vac-cal-title" class="text-2xl font-semibold text-ink">
                    "Calendario de tu área"
                </h2>
                <p class="text-ink-muted">"Consultá las ausencias de tu área y planificá tus días."</p>
            </div>
            <AbsencesCalendar scope=Scope::Area refresh detail/>
            <RequestDetailDrawer state=detail refresh/>
        </section>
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

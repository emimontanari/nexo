use crate::attendance::AsistenciaPage;
use crate::auth::access::{InvitationPage, ResetPage};
use crate::auth::{LoginPage, WithAuth};
use crate::comms::{MuroPage, NoticiasPage, ScheduledPage};
use crate::control_horario::{ApprovalsPage, ControlHorarioPage, ReportesPage, TimesheetPage};
use crate::culture::{CanjesPage, CelebracionesPage, ReconocimientosPage};
use crate::employees::{LegajosPage, MiLegajoPage};
use crate::landing::LandingPage;
use crate::layout::{AdminShell, PanelShell};
use crate::leaves::{AprobacionesPage, VacacionesPage};
use crate::orgchart::OrgChartPage;
use crate::people::{PersonProfilePage, PersonasPage};
use crate::permissions::RolesPage;
use crate::segments::page::SegmentationPage;
use crate::settings::SettingsPage;
use crate::shell::{admin_session, AdminAccess, AdminDenied, AdminHomePage, ADMIN_USERS_ROUTE};
use crate::showcase::ComponentsPage;
use crate::turnos::{ShiftTemplatesAdminPage, TurnosPage};
use crate::vacaciones::admin::LeaveTypesAdminPage;
use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::{
    components::{Outlet, ParentRoute, Redirect, Route, Router, Routes},
    ParamSegment, StaticSegment,
};

pub fn shell(options: LeptosOptions) -> impl IntoView {
    #[cfg(feature = "ssr")]
    crate::security_headers::protect_page();

    view! {
        <!DOCTYPE html>
        <html lang="es">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone() />
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    // Provides context that manages stylesheets, titles, meta tags, etc.
    provide_meta_context();

    view! {
        // Injects the stylesheet into the document <head>;
        // cargo-leptos hot-reloads it thanks to id="leptos".
        <Stylesheet id="leptos" href="/pkg/nexo.css"/>
        <Title text="Nexo — Plataforma de RR.HH."/>
        <Router>
            <main>
                <Routes fallback=|| "Página no encontrada.".into_view()>
                    <Route path=StaticSegment("") view=LandingPage/>
                    <Route path=StaticSegment("acceso") view=LoginPage/>
                    // Public: choosing a password through an access link
                    // (T10a of `odd/tasks/usuarios-roles-ajustes.md`).
                    <Route
                        path=(StaticSegment("invitacion"), ParamSegment("token"))
                        view=InvitationPage
                    />
                    <Route
                        path=(StaticSegment("restablecer"), ParamSegment("token"))
                        view=ResetPage
                    />
                    // Authenticated area: one parent route renders the guard and
                    // the persistent shell; each page is a child in its <Outlet/>,
                    // so navigating between pages does not re-render the shell.
                    <ParentRoute path=StaticSegment("panel") view=PanelLayout>
                        // The panel home is the Muro (S3): rendered in place, no redirect.
                        <Route path=StaticSegment("") view=MuroPage/>
                        <Route path=StaticSegment("legajo") view=MiLegajoPage/>
                        <Route path=StaticSegment("asistencia") view=AsistenciaPage/>
                        <Route path=StaticSegment("turnos") view=TurnosPage/>
                        <Route path=StaticSegment("control-horario") view=ControlHorarioPage/>
                        <Route
                            path=(StaticSegment("control-horario"), StaticSegment("hoja"))
                            view=TimesheetPage
                        />
                        <Route
                            path=(StaticSegment("control-horario"), StaticSegment("aprobaciones"))
                            view=ApprovalsPage
                        />
                        <Route
                            path=(StaticSegment("control-horario"), StaticSegment("reportes"))
                            view=ReportesPage
                        />
                        <Route path=StaticSegment("organigrama") view=OrgChartPage/>
                        <Route path=StaticSegment("personas") view=PersonasPage/>
                        <Route
                            path=(StaticSegment("personas"), ParamSegment("id"))
                            view=PersonProfilePage
                        />
                        <Route path=StaticSegment("vacaciones") view=VacacionesPage/>
                        <Route path=StaticSegment("aprobaciones") view=AprobacionesPage/>
                        <Route path=StaticSegment("muro") view=MuroPage/>
                        <Route path=(StaticSegment("muro"), StaticSegment("programadas")) view=ScheduledPage/>
                        <Route path=StaticSegment("noticias") view=NoticiasPage/>
                        <Route path=StaticSegment("reconocimientos") view=ReconocimientosPage/>
                        <Route path=StaticSegment("canjes") view=CanjesPage/>
                        <Route path=StaticSegment("celebraciones") view=CelebracionesPage/>
                        // Internal component catalog (F0-18): admin only, by URL.
                        <Route path=StaticSegment("componentes") view=ComponentsPage/>
                    </ParentRoute>
                    // Where Legajos lived before the admin console (F0-24):
                    // admins are sent to /admin/usuarios, everyone else gets
                    // what they got before (sign-in, or the denied notice).
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("colaboradores"))
                        view=LegacyLegajos
                    />
                    // Admin console (F0-24): admins only, decided on the
                    // server; its own persistent shell around the pages.
                    <ParentRoute path=StaticSegment("admin") view=AdminLayout>
                        <Route path=StaticSegment("") view=AdminHomePage/>
                        <Route path=StaticSegment("usuarios") view=LegajosPage/>
                        <Route path=StaticSegment("roles") view=RolesPage/>
                        <Route path=StaticSegment("segmentacion") view=SegmentationPage/>
                        <Route path=StaticSegment("vacaciones") view=LeaveTypesAdminPage/>
                        <Route path=StaticSegment("turnos") view=ShiftTemplatesAdminPage/>
                        <Route path=StaticSegment("ajustes") view=SettingsPage/>
                    </ParentRoute>
                </Routes>
            </main>
        </Router>
    }
}

/// Parent of every `/panel` page: resolves the session (signed out →
/// `/acceso`, also server-side) and renders the persistent panel shell
/// once, with the matched child page in its outlet.
#[component]
fn PanelLayout() -> impl IntoView {
    view! {
        <WithAuth>
            <PageOutlet/>
        </WithAuth>
    }
}

/// The matched page inside a shell, built once. The shells wait for the
/// session in an `Await`, which walks its content before rendering it: when
/// the session is already resolved by then, a plain `Outlet` builds the page
/// in that walk, drops it and builds it again, so its data is read and sent
/// twice. `Unsuspend` keeps the walk out of the page.
#[component]
pub(crate) fn PageOutlet() -> impl IntoView {
    let outlet = view! { <Outlet/> };
    Unsuspend::new(move || outlet)
}

/// Parent of every `/admin` page. The server-side gate ([`admin_session`],
/// which brings the organization's brand too) decides: signed out →
/// `/acceso` (also server-side, like `/panel`); a leader or employee → the denied notice in
/// the collaborator shell, without the admin chrome and without rendering
/// the page; an admin → the persistent admin shell with the matched child
/// page in its outlet.
#[component]
fn AdminLayout() -> impl IntoView {
    view! {
        <Await future=admin_session() blocking=true let:session>
            {match session.clone() {
                Ok((AdminAccess::Admin(user), brand, held)) => view! {
                    <AdminShell user brand held>
                        <PageOutlet/>
                    </AdminShell>
                }
                .into_any(),
                Ok((AdminAccess::Denied { user, notice }, brand, held)) => view! {
                    <PanelShell user brand held>
                        <AdminDenied notice/>
                    </PanelShell>
                }
                .into_any(),
                _ => view! { <Redirect path="/acceso"/> }.into_any(),
            }}
        </Await>
    }
}

/// `/panel/colaboradores`, the URL of Legajos before it moved to the admin
/// console: an admin is redirected (302 on the server) to
/// [`ADMIN_USERS_ROUTE`]; a leader or employee gets the admin pages' denied
/// notice in the collaborator shell, as before; signed out → `/acceso`.
#[component]
fn LegacyLegajos() -> impl IntoView {
    view! {
        <Await future=admin_session() blocking=true let:session>
            {match session.clone() {
                Ok((AdminAccess::Admin(_), ..)) => view! { <Redirect path=ADMIN_USERS_ROUTE/> }.into_any(),
                Ok((AdminAccess::Denied { user, notice }, brand, held)) => view! {
                    <PanelShell user brand held>
                        <AdminDenied notice/>
                    </PanelShell>
                }
                .into_any(),
                _ => view! { <Redirect path="/acceso"/> }.into_any(),
            }}
        </Await>
    }
}

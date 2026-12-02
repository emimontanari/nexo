use crate::attendance::{AsistenciaPage, TurnosPage};
use crate::auth::{LoginPage, WithAuth};
use crate::comms::{MuroPage, NoticiasPage};
use crate::culture::{CanjesPage, CelebracionesPage, ReconocimientosPage};
use crate::employees::{LegajosPage, MiLegajoPage};
use crate::landing::LandingPage;
use crate::leaves::{AprobacionesPage, VacacionesPage};
use crate::orgchart::OrgChartPage;
use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::{
    components::{Route, Router, Routes},
    StaticSegment,
};

pub fn shell(options: LeptosOptions) -> impl IntoView {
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
                    <Route path=StaticSegment("panel") view=PanelPage/>
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("colaboradores"))
                        view=LegajosPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("legajo"))
                        view=MiLegajoPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("asistencia"))
                        view=AsistenciaPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("turnos"))
                        view=TurnosPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("organigrama"))
                        view=OrgChartPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("vacaciones"))
                        view=VacacionesPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("aprobaciones"))
                        view=AprobacionesPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("muro"))
                        view=MuroPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("noticias"))
                        view=NoticiasPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("reconocimientos"))
                        view=ReconocimientosPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("canjes"))
                        view=CanjesPage
                    />
                    <Route
                        path=(StaticSegment("panel"), StaticSegment("celebraciones"))
                        view=CelebracionesPage
                    />
                </Routes>
            </main>
        </Router>
    }
}

/// Authenticated dashboard (module shortcuts grow per task).
#[component]
fn PanelPage() -> impl IntoView {
    view! {
        <WithAuth>
            <div class="max-w-5xl mx-auto">
                <h1 class="text-2xl font-bold">"Escritorio"</h1>
                <p class="mt-2 text-slate-600">
                    "Bienvenido a Nexo. Los módulos del núcleo llegan en las próximas unidades de trabajo."
                </p>
            </div>
        </WithAuth>
    }
}

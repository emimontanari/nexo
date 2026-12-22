//! What the "Aprobaciones" tab (`06-aprobaciones.html`) and the person's
//! requests on the Reloj page render (S7 and S15 of
//! `odd/tasks/asistencia.md`, T7): the tab's list for a fixed list, each
//! state of the URL, the open row and the decision panel; and through HTTP,
//! what each profile is sent on both pages.

use chrono::NaiveDateTime;
use leptos::prelude::*;
use leptos_router::components::Router;
use leptos_router::hooks::use_query_map;
use leptos_router::location::RequestUrl;
use uuid::Uuid;

use super::approvals::{ApprovalQuery, ApprovalUi, ApprovalsBoard, DecisionPanel, APPROVALS_HREF};
use super::correction_tests::{add, people, request, signed};
use super::corrections::ChangeAction;
use super::requests::{ssr, ApprovalList, Decision, RequestLine, RequestStatus, RequestedChange};
use super::tests::{app, instant, leader_without, login, page, user, D, NEXT};
use super::DENIED;
use crate::attendance::marks::MarkKind;
use crate::auth::Role;
use crate::test_support::{links, sidebar};

fn at(day: &str, time: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M").unwrap()
}

/// A request of `name` about 9/12, asked on 10/12 at 08:00.
fn line(id: u128, name: &str, status: RequestStatus) -> RequestLine {
    let decided = status != RequestStatus::Pending;
    RequestLine {
        id: Uuid::from_u128(id),
        employee: Uuid::from_u128(id + 100),
        name: name.into(),
        date: at("2026-12-09", "00:00").date(),
        reason: "Olvidé marcar la salida".into(),
        status,
        asked_at: at("2026-12-10", "08:00"),
        changes: vec![
            RequestedChange {
                action: ChangeAction::Retime,
                kind: MarkKind::In,
                before: Some(at("2026-12-09", "09:10")),
                after: Some(at("2026-12-09", "09:00")),
                punch_voided: id == 2,
            },
            RequestedChange {
                action: ChangeAction::Add,
                kind: MarkKind::Out,
                before: None,
                after: Some(at("2026-12-09", "17:00")),
                punch_voided: false,
            },
        ],
        decided_by: decided.then(|| "Lidia Prueba".to_owned()),
        decided_at: decided.then(|| at("2026-12-10", "12:00")),
        note: (status == RequestStatus::Rejected).then(|| "No coincide".to_owned()),
    }
}

fn list() -> ApprovalList {
    ApprovalList {
        pending: vec![
            line(1, "Ana Prueba", RequestStatus::Pending),
            line(2, "Beto Prueba", RequestStatus::Pending),
        ],
        processed: vec![
            line(3, "Caro Prueba", RequestStatus::Approved),
            line(4, "Dani Prueba", RequestStatus::Rejected),
        ],
    }
}

#[component]
fn Harness(
    list: ApprovalList,
    expanded: Vec<Uuid>,
    deciding: Option<(RequestLine, bool)>,
) -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(ApprovalQuery::from_params));
    let ui = ApprovalUi::new(url.with_untracked(|url| url.search.clone()));
    ui.expanded.set(expanded);
    if let Some((line, approve)) = deciding {
        ui.open(line, approve);
    }
    view! {
        <ApprovalsBoard list url ui/>
        <DecisionPanel ui/>
    }
}

fn render(
    list: ApprovalList,
    path: &str,
    expanded: Vec<Uuid>,
    deciding: Option<(RequestLine, bool)>,
) -> String {
    let path = path.to_owned();
    Owner::new().with(move || {
        provide_context(RequestUrl::new(&path));
        // RR.HH.'s screens: every permission, as the shell brings it.
        provide_context(crate::permissions::Held::of(
            crate::permissions::Permission::all(),
        ));
        view! {
            <Router>
                <Harness list expanded deciding/>
            </Router>
        }
        .to_html()
    })
}

/// Asserts that `texts` appear in `html` in this order.
fn in_order(html: &str, texts: &[&str]) {
    let mut at = 0;
    for text in texts {
        let found = html[at..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
        at += found + text.len();
    }
}

#[test]
fn the_pending_requests_read_as_the_artboard() {
    let html = render(list(), APPROVALS_HREF, Vec::new(), None);
    in_order(
        &html,
        &[
            r#"href="/panel/control-horario""#,
            ">Colaboradores<",
            r#"href="/panel/control-horario/aprobaciones""#,
            r#"aria-current="page""#,
            "Aprobaciones",
            ">2<",
            ", 2 pendientes",
            r#"placeholder="Buscar solicitud""#,
            r#"aria-label="Estado de las solicitudes""#,
            r#"aria-current="true""#,
            "Pendientes",
            r#"href="/panel/control-horario/aprobaciones?estado=procesadas""#,
            "Procesadas",
            ">Solicitante<",
            ">Tipo de solicitud<",
            ">Día de solicitud<",
            ">Acciones<",
            "Ana Prueba",
            "Corrección de marcaje",
            "09/12/2026",
            ">Rechazar<",
            ">Aprobar<",
            r#"aria-label="Ver la solicitud de Ana Prueba""#,
            "Beto Prueba",
        ],
    );
    // Closed rows, no panel, nothing processed; the page's only <h1> is
    // outside the board.
    for absent in [
        r#"data-control="solicitud-detalle""#,
        r#"role="dialog""#,
        "Caro Prueba",
        "<h1",
        "<aside",
        "<main",
        // No dead control of the artboard: no selection, filter, sort or
        // report, and no type that does not exist.
        r#"type="checkbox""#,
        "Filtrar",
        "Generar reportes",
        "Horas extra",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn an_open_request_shows_its_changes_from_and_to_and_its_reason() {
    let html = render(list(), APPROVALS_HREF, vec![Uuid::from_u128(2)], None);
    let detail = &html[html.find(r#"data-control="solicitud-detalle""#).unwrap()..];
    in_order(
        detail,
        &[
            "Cambiar la hora de la entrada: 09:10 → 09:00",
            // The punch was voided since: approving will be refused.
            ">Ya anulado<",
            "Agregar la salida de las 17:00",
            "Motivo: Olvidé marcar la salida",
            "Pedida el 10/12/2026 a las 08:00",
        ],
    );
    assert_eq!(
        html.matches(r#"data-control="solicitud-detalle""#).count(),
        1
    );
    assert!(html.contains(r#"aria-expanded="true""#), "{html}");
}

#[test]
fn the_processed_requests_show_who_decided_when_and_the_state() {
    let html = render(
        list(),
        "/panel/control-horario/aprobaciones?estado=procesadas",
        vec![Uuid::from_u128(4)],
        None,
    );
    in_order(
        &html,
        &[
            "Pendientes",
            r#"aria-current="true""#,
            "Procesadas",
            ">Solicitante<",
            ">Resolución<",
            ">Estado<",
            "Caro Prueba",
            "Lidia Prueba",
            "10/12/2026 a las 12:00",
            ">Aprobada<",
            "Dani Prueba",
            ">Rechazada<",
            "Rechazada por Lidia Prueba el 10/12/2026 a las 12:00",
            "Nota: No coincide",
        ],
    );
    for absent in ["Ana Prueba", ">Aprobar<", ">Rechazar<"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_search_of_the_url_narrows_the_list_and_says_when_nothing_matches() {
    let html = render(
        list(),
        "/panel/control-horario/aprobaciones?buscar=BETO",
        Vec::new(),
        None,
    );
    assert!(
        html.contains("Beto Prueba") && !html.contains("Ana Prueba"),
        "{html}"
    );
    let html = render(
        list(),
        "/panel/control-horario/aprobaciones?buscar=zoe",
        Vec::new(),
        None,
    );
    assert!(html.contains("Ninguna solicitud de «zoe»."), "{html}");
    let empty = ApprovalList {
        pending: Vec::new(),
        processed: Vec::new(),
    };
    let html = render(empty.clone(), APPROVALS_HREF, Vec::new(), None);
    assert!(html.contains("No hay solicitudes pendientes."), "{html}");
    assert!(
        !html.contains("pendientes</span>"),
        "no count at zero: {html}"
    );
    let html = render(
        empty,
        "/panel/control-horario/aprobaciones?estado=procesadas",
        Vec::new(),
        None,
    );
    assert!(
        html.contains("Todavía no hay solicitudes procesadas."),
        "{html}"
    );
}

#[test]
fn the_decision_panel_shows_the_request_and_asks_a_reason_to_reject() {
    let ana = line(1, "Ana Prueba", RequestStatus::Pending);
    let html = render(
        list(),
        APPROVALS_HREF,
        Vec::new(),
        Some((ana.clone(), true)),
    );
    let panel = &html[html.find(r#"role="dialog""#).expect("the panel")..];
    in_order(
        panel,
        &[
            "Aprobar la solicitud",
            "Ana Prueba",
            "Corrección de marcaje",
            "miércoles 9 de diciembre de 2026",
            "Cambiar la hora de la entrada: 09:10 → 09:00",
            "Motivo: Olvidé marcar la salida",
            "Nota (opcional)",
            ">Cancelar<",
            ">Aprobar<",
        ],
    );
    assert_eq!(
        panel.matches("(opcional)").count(),
        1,
        "the optional marker appears once: {panel}"
    );
    assert!(!panel.contains("(opcional)(opcional)"), "{panel}");
    assert!(panel.contains("Nota (opcional)"), "{panel}");
    let html = render(list(), APPROVALS_HREF, Vec::new(), Some((ana, false)));
    let panel = &html[html.find(r#"role="dialog""#).expect("the panel")..];
    in_order(
        panel,
        &["Rechazar la solicitud", "Motivo del rechazo", ">Cancelar<"],
    );
    // Without a reason, "Rechazar" is not usable.
    let reject = &panel[..panel.rfind(">Rechazar<").unwrap()];
    let button = &reject[reject.rfind("<button").unwrap()..];
    assert!(button.contains("disabled"), "{button}");
}

// ---------------------------------------------------------------------------
// Through HTTP
// ---------------------------------------------------------------------------

/// Ana's request (Lidia's report) and Dani's (Otto's), asked on [`NEXT`]
/// about [`D`]; the ids.
async fn two_requests(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    let c = people(pool).await;
    user(pool, "dani@control.test", Role::Employee, Some(c.dani)).await;
    let now = instant(pool, NEXT, "08:00").await;
    let mut ids = Vec::new();
    for (email, whose) in [("ana@control.test", c.ana), ("dani@control.test", c.dani)] {
        let who = signed(pool, email).await;
        let input = request(
            whose,
            D,
            &format!("Olvidé marcar ({email})"),
            vec![add(MarkKind::In, "09:00"), add(MarkKind::Out, "17:00")],
        );
        ids.push(ssr::ask_at(pool, &who, &input, now).await.unwrap());
    }
    (ids[0], ids[1])
}

#[sqlx::test(migrations = "./migrations")]
async fn the_approvals_page_shows_each_profile_its_requests(pool: sqlx::PgPool) {
    two_requests(&pool).await;
    let app = app(pool.clone());

    let admin = login(&app, "admin@control.test").await;
    let body = page(&app, APPROVALS_HREF, &admin).await;
    assert!(body.contains(">Control horario</h1>"), "{body}");
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    let list = &body[body
        .find(r#"data-control="solicitudes""#)
        .expect("the list")..];
    for text in ["Ana Prueba", "Dani Prueba", ", 2 pendientes"] {
        assert!(list.contains(text), "{text}: {list}");
    }

    let leader = login(&app, "lidia@control.test").await;
    let body = page(&app, APPROVALS_HREF, &leader).await;
    let list = &body[body
        .find(r#"data-control="solicitudes""#)
        .expect("the list")..];
    assert!(
        list.contains("Ana Prueba") && list.contains(", 1 pendiente"),
        "{list}"
    );
    assert!(
        !body.contains("Dani Prueba") && !body.contains("dani@"),
        "{body}"
    );
    // The Colaboradores tab says how many wait for the leader.
    let body = page(&app, "/panel/control-horario", &leader).await;
    let tabs = &body[body.find("Secciones de control horario").expect("the tabs")..];
    assert!(
        tabs.contains(r#"href="/panel/control-horario/aprobaciones""#),
        "{tabs}"
    );
    assert!(tabs.contains(", 1 pendiente"), "{tabs}");

    let collaborator = login(&app, "ana@control.test").await;
    let body = page(&app, APPROVALS_HREF, &collaborator).await;
    assert!(body.contains(DENIED), "{body}");
    for absent in [
        r#"data-control="solicitudes""#,
        "Secciones de control horario",
        "Dani Prueba",
    ] {
        assert!(!body.contains(absent), "{absent}: {body}");
    }
}

/// A leader who decides the corrections but does not see the team's table
/// (`control_horario.ver_equipo` revoked for Líder): the navigation entry
/// takes them to the "Aprobaciones" tab, which lists their requests with
/// no "Colaboradores" tab and no refusal.
#[sqlx::test(migrations = "./migrations")]
async fn a_leader_who_only_decides_lands_on_the_approvals(pool: sqlx::PgPool) {
    two_requests(&pool).await;
    leader_without(&pool, &[crate::permissions::Permission::TimeControlTeam]).await;
    let app = app(pool.clone());
    let leader = login(&app, "lidia@control.test").await;

    let body = page(&app, APPROVALS_HREF, &leader).await;
    let entries = links(sidebar(&body));
    assert!(
        entries.contains(&(APPROVALS_HREF.to_owned(), true)),
        "the entry, current: {entries:?}"
    );
    assert!(
        !entries
            .iter()
            .any(|(href, _)| href == "/panel/control-horario"),
        "{entries:?}"
    );
    assert!(!body.contains(DENIED), "{body}");
    let list = &body[body
        .find(r#"data-control="solicitudes""#)
        .expect("the list")..];
    assert!(
        list.contains("Ana Prueba") && list.contains(", 1 pendiente"),
        "{list}"
    );
    let tabs = &body[body.find("Secciones de control horario").expect("the tabs")..];
    let tabs = &tabs[..tabs.find("</nav>").expect("the end of the tabs")];
    assert!(!tabs.contains("Colaboradores"), "{tabs}");
    assert!(tabs.contains("Aprobaciones"), "{tabs}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_reloj_page_shows_the_persons_own_requests_and_the_decision(pool: sqlx::PgPool) {
    let (ana_request, _) = two_requests(&pool).await;
    let app = app(pool.clone());
    let ana = login(&app, "ana@control.test").await;
    let body = page(&app, "/panel/asistencia", &ana).await;
    let section = &body[body
        .find(r#"data-control="mis-solicitudes""#)
        .expect("the section")..];
    in_order(
        section,
        &[
            ">Solicitudes de corrección<",
            ">Pedir corrección<",
            "miércoles 9 de diciembre de 2026",
            ">Pendiente<",
            "Agregar la entrada de las 09:00",
            "Motivo: Olvidé marcar (ana@control.test)",
            ">Cancelar solicitud<",
        ],
    );
    assert!(!body.contains("dani@control.test"), "only her own: {body}");
    let own = &section[..section.find("</section>").unwrap()];
    assert!(!own.contains("<h1"), "the page keeps its own title: {own}");

    // Rejected by her leader: the state and the note.
    let lidia = signed(&pool, "lidia@control.test").await;
    let decision = Decision {
        request: ana_request.to_string(),
        approve: false,
        note: "No coincide con el turno".into(),
    };
    ssr::decide_at(
        &pool,
        &lidia,
        &decision,
        instant(&pool, NEXT, "12:00").await,
    )
    .await
    .unwrap();
    let body = page(&app, "/panel/asistencia", &ana).await;
    let section = &body[body
        .find(r#"data-control="mis-solicitudes""#)
        .expect("the section")..];
    in_order(
        section,
        &[
            ">Rechazada<",
            "Rechazada por Lidia Prueba el 10/12/2026 a las 12:00",
            "Nota: No coincide con el turno",
        ],
    );
    assert!(!section.contains("Cancelar solicitud"), "{section}");

    // RR.HH. without a legajo has nothing to ask about.
    let admin = login(&app, "admin@control.test").await;
    let body = page(&app, "/panel/asistencia", &admin).await;
    let section = &body[body
        .find(r#"data-control="mis-solicitudes""#)
        .expect("the section")..];
    assert!(
        section.contains("Tu usuario no tiene un legajo asociado."),
        "{section}"
    );
    assert!(!section.contains("Pedir corrección"), "{section}");
}

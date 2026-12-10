//! "Detalle de la solicitud" tests (S8): who may open a request's detail
//! and what each viewer receives, the single decision, the row menus and
//! the drawer.

use super::absences::OverlapSummary;
use super::detail::{ssr, LeaveRequestDetail, RequestDetail, Requester, HR, NOT_FOUND};
use super::detail_view::{
    single, single_error, DetailState, RequestDetailDrawer, DETAIL_DRAWER_ID, VIEW,
};
use super::gestion_tests::{auth, org_b_request, pending, status_of, team};
use super::request::error_text;
use super::team::BulkDecideLeaves;
use super::tests::{
    app, day, form_body, insert_request, login, pday, post, region, type_id, PASSWORD,
};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, nesting_violations, open_tags};
use axum::http::StatusCode;
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

/// "Saldo disponible" of an approver's detail.
fn remaining(detail: &RequestDetail) -> Option<i64> {
    detail
        .balance
        .as_ref()
        .map(|balance| balance.remaining_days)
}

fn outcome(result: Result<RequestDetail, ServerFnError>) -> Result<RequestDetail, String> {
    result.map_err(|err| error_text(&err))
}

async fn detail_as(pool: &sqlx::PgPool, email: &str, id: &str) -> Result<RequestDetail, String> {
    let user = auth(pool, email).await;
    outcome(ssr::detail(pool, &user, id).await)
}

/// Rita's pending vacation (2 to 4 March, with a comment) after 2
/// approved days in the same vacation period: 12 of her 14 left.
async fn rita_request(pool: &sqlx::PgPool, rita: Uuid) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        rita,
        vacation,
        (pday(1, 5), pday(1, 6)),
        "approved",
        None,
    )
    .await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        rita,
        vacation,
        (pday(3, 2), pday(3, 4)),
        "pending",
        Some("Viaje familiar"),
    )
    .await
}

/// A user of the demo organization without a legajo.
async fn user_without_legajo(pool: &sqlx::PgPool, email: &str, role: Role) -> Uuid {
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .fetch_one(pool)
    .await
    .unwrap()
}

// ---------------------------------------------------------------------------
// Authorization and payload
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn detail_opens_for_the_person_their_leader_and_admins(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = rita_request(&pool, t.rita).await.to_string();

    // The person: no approver-only data, nothing to decide.
    let own = detail_as(&pool, "rita@nexo.test", &id).await.unwrap();
    assert_eq!(own.id.to_string(), id);
    assert_eq!(own.leave_type_name, "Vacaciones");
    assert_eq!(own.status, "pending");
    assert_eq!((own.start_date, own.end_date), (pday(3, 2), pday(3, 4)));
    assert_eq!(own.days, 3);
    assert_eq!(own.reason.as_deref(), Some("Viaje familiar"));
    assert_eq!(own.responder, "Lidia Prueba", "pending: their leader");
    assert_eq!(own.requester, None);
    assert_eq!(own.balance, None);
    assert!(!own.can_decide && !own.as_admin);

    // Their leader: who asked, the balance left, may decide.
    let rita = Requester {
        id: t.rita,
        name: "Rita Prueba".into(),
        area: "Analista".into(),
    };
    let leader = detail_as(&pool, "lidia@nexo.test", &id).await.unwrap();
    assert_eq!(leader.requester.as_ref(), Some(&rita));
    assert_eq!(remaining(&leader), Some(12));
    assert_eq!(leader.responder, "Lidia Prueba");
    assert!(leader.can_decide && !leader.as_admin);

    // An admin who does not lead her: same data, decides as admin.
    let admin = detail_as(&pool, "admin@nexo.test", &id).await.unwrap();
    assert_eq!(admin.requester.as_ref(), Some(&rita));
    assert_eq!(remaining(&admin), Some(12));
    assert!(admin.can_decide && admin.as_admin);

    // An admin who leads the person is not "as admin" (Ada leads Lidia).
    // Since S8 of `odd/tasks/vacaciones-cierre.md` "Responsable de
    // respuesta" names the effective approver, and a manager who is an
    // admin approves as one: that is Recursos Humanos, as the notices and
    // `decide` already treated it.
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let lidia = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.lidia,
        vacation,
        (day(4, 1), day(4, 1)),
        "pending",
        None,
    )
    .await;
    let led = detail_as(&pool, "admin@nexo.test", &lidia.to_string())
        .await
        .unwrap();
    assert!(led.can_decide && !led.as_admin);
    assert_eq!(led.responder, HR);

    // An admin's own request: the person's view.
    let mine = pending(&pool, t.admin, (5, 5)).await;
    let mine = detail_as(&pool, "admin@nexo.test", &mine.to_string())
        .await
        .unwrap();
    assert_eq!(mine.requester, None);
    assert_eq!(mine.balance, None);
    assert!(!mine.can_decide && !mine.as_admin);
}

#[sqlx::test(migrations = "./migrations")]
async fn anyone_else_gets_the_same_not_found(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = rita_request(&pool, t.rita).await.to_string();
    let (_, foreign) = org_b_request(&pool).await;
    let _ = (t.raul, t.otto, t.olga);

    // A colleague of the same team, another leader, another employee.
    for email in ["raul@nexo.test", "otto@nexo.test", "olga@nexo.test"] {
        assert_eq!(
            detail_as(&pool, email, &id).await,
            Err(NOT_FOUND.to_owned()),
            "{email}"
        );
    }
    // Another tenant's request, an unknown and a malformed id.
    for raw in [
        foreign.to_string(),
        Uuid::new_v4().to_string(),
        "nope".into(),
    ] {
        assert_eq!(
            detail_as(&pool, "admin@nexo.test", &raw).await,
            Err(NOT_FOUND.to_owned()),
            "{raw}"
        );
    }
    // An admin of another tenant.
    let (tenant_b, _) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT tenant_id, id FROM employees WHERE email = 'bruno@orgb.test'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let outsider = AuthUser {
        id: Uuid::new_v4(),
        tenant_id: tenant_b,
        email: "admin@orgb.test".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    };
    assert_eq!(
        outcome(ssr::detail(&pool, &outsider, &id).await),
        Err(NOT_FOUND.to_owned())
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn endpoint_keeps_approver_fields_out_of_the_persons_payload(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = rita_request(&pool, t.rita).await.to_string();
    let app = app(pool.clone());
    let body = form_body(&[("id", &id)]);

    let rita = login(&app, "rita@nexo.test").await;
    let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &body, Some(&rita)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""requester":null"#), "{text}");
    assert!(text.contains(r#""balance":null"#), "{text}");
    assert!(!text.contains("Analista"), "{text}");
    let own: RequestDetail = leptos::serde_json::from_str(&text).unwrap();
    assert!(!own.can_decide);

    let lidia = login(&app, "lidia@nexo.test").await;
    let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &body, Some(&lidia)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""remaining_days":12"#), "{text}");
    assert!(text.contains("Analista"), "{text}");

    // A colleague: the generic error, nothing of the request.
    let raul = login(&app, "raul@nexo.test").await;
    let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &body, Some(&raul)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(NOT_FOUND), "{text}");
    assert!(
        !text.contains("Viaje familiar") && !text.contains("Rita"),
        "{text}"
    );

    // Signed out: no detail either.
    let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &body, None).await;
    assert_ne!(status, StatusCode::OK, "{text}");
    assert!(!text.contains("Viaje familiar"), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn responder_is_the_decider_else_the_leader_else_hr(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = rita_request(&pool, t.rita).await;

    // Decided by an admin with a legajo: that person, not her leader.
    let admin = auth(&pool, "admin@nexo.test").await;
    crate::leaves::ssr::decide(&pool, &admin, id, true)
        .await
        .unwrap();
    let decided = detail_as(&pool, "lidia@nexo.test", &id.to_string())
        .await
        .unwrap();
    assert_eq!(decided.status, "approved");
    assert_eq!(decided.responder, "Ada Prueba");
    assert!(!decided.can_decide, "already decided");
    assert_eq!(remaining(&decided), Some(9), "now deducted");

    // Decided by an admin account without a legajo: Recursos Humanos.
    let hr_user = user_without_legajo(&pool, "rrhh@nexo.test", Role::Admin).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let rejected = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (day(6, 1), day(6, 1)),
        "rejected",
        None,
    )
    .await;
    sqlx::query("UPDATE leave_requests SET approver_id = $2, decided_at = now() WHERE id = $1")
        .bind(rejected)
        .bind(hr_user)
        .execute(&pool)
        .await
        .unwrap();
    let rejected = detail_as(&pool, "rita@nexo.test", &rejected.to_string())
        .await
        .unwrap();
    assert_eq!(rejected.responder, HR);

    // Nobody leads Otto: Recursos Humanos.
    let otto = pending(&pool, t.otto, (7, 7)).await;
    let otto = detail_as(&pool, "otto@nexo.test", &otto.to_string())
        .await
        .unwrap();
    assert_eq!(otto.responder, HR);

    // An uncapped type has no balance to show, even to the leader.
    let sick = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let sick = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        sick,
        (day(8, 3), day(8, 4)),
        "pending",
        None,
    )
    .await;
    let sick = detail_as(&pool, "lidia@nexo.test", &sick.to_string())
        .await
        .unwrap();
    assert_eq!(sick.balance, None);
    assert!(sick.requester.is_some() && sick.can_decide);
}

#[sqlx::test(migrations = "./migrations")]
async fn single_decision_goes_through_the_bulk_endpoint_with_one_id(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = rita_request(&pool, t.rita).await;
    let raw = id.to_string();

    let approve = single(&raw, true);
    assert_eq!(approve.ids, vec![raw.clone()]);
    assert_eq!(approve.approve, "true");
    assert_eq!(single(&raw, false).approve, "false");

    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    let send = |decision: BulkDecideLeaves| {
        form_body(&[("ids[0]", &decision.ids[0]), ("approve", &decision.approve)])
    };
    let (status, _, text) = post(
        &app,
        BulkDecideLeaves::PATH,
        &send(single(&raw, true)),
        Some(&lidia),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let done: super::team::BulkOutcome = leptos::serde_json::from_str(&text).unwrap();
    assert_eq!(single_error(&done), None);
    assert_eq!(status_of(&pool, id).await, "approved");

    // Again: the decision's own error, shown in the drawer.
    let (_, _, text) = post(
        &app,
        BulkDecideLeaves::PATH,
        &send(single(&raw, false)),
        Some(&lidia),
    )
    .await;
    let again: super::team::BulkOutcome = leptos::serde_json::from_str(&text).unwrap();
    assert_eq!(
        single_error(&again).as_deref(),
        Some("La solicitud ya fue resuelta.")
    );
    assert_eq!(status_of(&pool, id).await, "approved");
}

// ---------------------------------------------------------------------------
// Row menus and dates of the tables
// ---------------------------------------------------------------------------

fn keys(items: &[crate::ui::MenuItem]) -> Vec<(&str, &str)> {
    items
        .iter()
        .map(|item| (item.key.as_str(), item.label.as_str()))
        .collect()
}

#[test]
fn row_menus_offer_the_detail_and_decisions_only_when_pending() {
    // The person's own row: the detail; a pending one also offers its
    // cancellation (see `cancel_tests`).
    let own = super::gestion_tests::row("Rita Ríos", "approved", false);
    assert_eq!(
        keys(&super::requests::row_items(&own.request)),
        [(VIEW, "Ver detalle")]
    );

    let mut row = super::gestion_tests::row("Rita Ríos", "pending", true);
    assert_eq!(
        keys(&super::team_requests::row_items(&row)),
        [
            (VIEW, "Ver detalle"),
            ("aprobar", "Aprobar"),
            ("rechazar", "Rechazar")
        ]
    );
    for status in ["approved", "rejected"] {
        row.request.status = status.into();
        row.can_decide = false;
        assert_eq!(
            keys(&super::team_requests::row_items(&row)),
            [(VIEW, "Ver detalle")],
            "{status}"
        );
    }
    // The viewer's own pending request: only the detail.
    row.request.status = "pending".into();
    assert_eq!(
        keys(&super::team_requests::row_items(&row)),
        [(VIEW, "Ver detalle")]
    );
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[test]
fn table_dates_join_start_and_end_with_an_arrow() {
    use super::period::DateRange;

    let html = Owner::new().with(|| {
        view! { <DateRange start=date(2027, 3, 1) end=date(2027, 3, 9)/> }
            .into_view()
            .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let start = html.find(">1 mar 2027<").expect(&html);
    let arrow = html.find(r#"data-icon="arrow-right""#).expect(&html);
    let end = html.find(">9 mar 2027<").expect(&html);
    assert!(start < arrow && arrow < end, "{html}");
    assert!(
        html.contains(r#"<span class="sr-only"> al </span>"#),
        "{html}"
    );

    let html = Owner::new().with(|| {
        view! { <DateRange start=date(2027, 3, 1) end=date(2027, 3, 1)/> }
            .into_view()
            .to_html()
    });
    assert!(html.contains(">1 mar 2027<"), "{html}");
    assert!(!html.contains("arrow-right"), "{html}");
}

// ---------------------------------------------------------------------------
// The drawer
// ---------------------------------------------------------------------------

/// Rita's request from 1 to 9 March 2027, as the approver (`approver`) or
/// Rita herself sees it.
pub(super) fn sample(approver: bool) -> RequestDetail {
    RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        id: Uuid::new_v4(),
        leave_type_name: "Vacaciones".into(),
        status: "pending".into(),
        start_date: date(2027, 3, 1),
        end_date: date(2027, 3, 9),
        days: 9,
        requested_on: date(2027, 2, 3),
        reason: Some("Viaje familiar".into()),
        responder: "Lidia Prueba".into(),
        responder_until: None,
        requester: approver.then(|| Requester {
            id: Uuid::new_v4(),
            name: "Rita Prueba".into(),
            area: "Operaciones".into(),
        }),
        balance: approver.then(|| crate::leaves::LeaveSummary {
            period: 2026,
            period_end: date(2027, 9, 30),
            base_days: 10,
            carried_days: 4,
            total_days: 14,
            used_days: 1,
            pending_days: 3,
            remaining_days: 13,
            carried_left_days: 3,
            carried_older: false,
        }),
        can_decide: approver,
        as_admin: false,
        can_cancel: !approver,
        warnings: Vec::new(),
        cancellation: None,
        exception: None,
        loaded_by: None,
        resolution: Default::default(),
    }
}

/// The open drawer with `loaded` (and the área overlaps, if any).
pub(super) fn drawer(
    loaded: Result<RequestDetail, String>,
    overlap: Option<OverlapSummary>,
) -> String {
    Owner::new().with(move || {
        let state = DetailState::new();
        let id = loaded
            .as_ref()
            .map(|detail| detail.id.to_string())
            .unwrap_or_default();
        state.selected.set(Some(id));
        state.loaded.set(Some(loaded));
        state.overlap.set(overlap);
        let refresh = RwSignal::new(0);
        view! { <RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    })
}

/// The `data-detalle` cards, in order.
pub(super) fn cards(html: &str) -> Vec<&str> {
    open_tags(html, "data-detalle=")
        .iter()
        .map(|tag| attr(tag, "data-detalle").unwrap())
        .collect()
}

#[test]
fn approver_sees_every_card_in_order_and_decides_from_the_footer() {
    let detail = sample(true);
    let person = detail.requester.as_ref().unwrap().id.to_string();
    let overlap = OverlapSummary {
        start: detail.start_date,
        end: detail.end_date,
        person,
        names: vec!["Raúl Prueba".into()],
        approved: 1,
        pending: 0,
    };
    let html = drawer(Ok(detail), Some(overlap));

    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let dialog = open_tags(&html, r#"role="dialog""#)[0];
    assert_eq!(attr(dialog, "id"), Some(DETAIL_DRAWER_ID));
    assert!(html.contains(">Detalle de la solicitud</h2>"), "{html}");
    assert_eq!(
        cards(&html),
        [
            "solicitado-por",
            "tipo",
            "estado",
            "responsable",
            "solicitada",
            "tiempo",
            "saldo",
            "periodo",
            "comentario"
        ]
    );
    for (card, label, value) in [
        ("solicitado-por", "Solicitado por", ">Rita Prueba</p>"),
        ("tipo", "Tipo de licencia", ">Vacaciones<"),
        ("estado", "Estado", ">Pendiente</span>"),
        (
            "responsable",
            "Responsable de respuesta",
            ">Lidia Prueba</p>",
        ),
        ("solicitada", "Solicitada el", ">03/02/2027<"),
        ("tiempo", "Tiempo solicitado", ">9 días<"),
        ("saldo", "Saldo disponible", ">13 días<"),
        ("periodo", "Período de la solicitud", ">mar 27<"),
        ("comentario", "Comentario", ">Viaje familiar<"),
    ] {
        let block = region(&html, &format!(r#"data-detalle="{card}""#));
        assert!(has_class(
            open_tags(block, "data-detalle")[0],
            "bg-surface-muted"
        ));
        assert!(has_class(
            open_tags(block, "data-detalle")[0],
            "rounded-card"
        ));
        assert!(
            block.contains(&format!(">{label}</dt>")),
            "{label}: {block}"
        );
        assert!(block.contains(value), "{value}: {block}");
    }
    // The balance's period and the part carried over (S1, S3 of
    // `odd/tasks/vacaciones-periodo-lct.md`): 13 left of 10 + 4, 3 carried.
    let saldo = region(&html, r#"data-detalle="saldo""#);
    assert!(saldo.contains(">3 del período anterior</span>"), "{saldo}");
    assert!(
        saldo.contains("Período 2026 · hasta el 30 sep 2027"),
        "{saldo}"
    );
    let who = region(&html, r#"data-detalle="solicitado-por""#);
    assert!(
        who.contains(">Operaciones</p>") && who.contains(">RP<"),
        "{who}"
    );
    let state = region(&html, r#"data-detalle="estado""#);
    assert_eq!(
        attr(open_tags(state, "data-status")[0], "data-status"),
        Some("warning")
    );

    // Two tiles joined by an arrow.
    let period = region(&html, r#"data-detalle="periodo""#);
    let tiles = open_tags(period, "<time");
    assert_eq!(tiles.len(), 2, "{period}");
    assert_eq!(attr(tiles[0], "datetime"), Some("2027-03-01"));
    assert_eq!(attr(tiles[1], "datetime"), Some("2027-03-09"));
    let first = period.find(">1</span>").expect(period);
    let arrow = period.find(r#"data-icon="arrow-right""#).expect(period);
    let last = period.find(">9</span>").expect(period);
    assert!(first < arrow && arrow < last, "{period}");

    // Footer: the área notice above Rechazar and Aprobar.
    let footer = region(&html, "<footer");
    let notice = footer
        .find("1 persona de su área ya pidió días entre el 1/3 y el 9/3 (1 aprobada): Raúl Prueba.")
        .expect(footer);
    let reject = footer.find("Rechazar</button>").expect(footer);
    let approve = footer.find("Aprobar</button>").expect(footer);
    assert!(notice < reject && reject < approve, "{footer}");
    assert!(!footer.contains("como administración"), "her leader");
    let buttons = open_tags(footer, "<button");
    assert_eq!(buttons.len(), 2, "{footer}");
    assert!(buttons.iter().all(|b| has_class(b, "w-full")), "{footer}");
    assert!(
        has_class(buttons[0], "border-brand-600") && has_class(buttons[0], "bg-surface"),
        "secondary: {}",
        buttons[0]
    );
    assert!(
        has_class(buttons[1], "bg-brand-600"),
        "primary: {}",
        buttons[1]
    );
}

#[test]
fn admin_who_does_not_lead_the_person_is_told_so() {
    let mut detail = sample(true);
    detail.as_admin = true;
    let html = drawer(Ok(detail), None);
    let footer = region(&html, "<footer");
    let callout = region(footer, r#"data-callout="administracion""#);
    assert!(has_class(
        open_tags(callout, "data-callout")[0],
        "bg-info-subtle"
    ));
    assert!(callout.contains(">Estás resolviendo esta solicitud como administración.</p>"));
    assert!(callout.contains(
        ">Tu decisión resuelve la solicitud aunque no seas quien lidera a esta persona.</p>"
    ));
    assert!(
        footer.find("como administración").unwrap() < footer.find("Rechazar</button>").unwrap()
    );
}

#[test]
fn own_detail_has_no_approver_cards_nor_actions() {
    let mut detail = sample(false);
    detail.end_date = detail.start_date;
    detail.days = 1;
    detail.reason = None;
    let html = drawer(Ok(detail), None);

    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert_eq!(
        cards(&html),
        [
            "tipo",
            "estado",
            "responsable",
            "solicitada",
            "tiempo",
            "periodo"
        ]
    );
    assert!(html.contains(">1 día<"), "{html}");
    let period = region(&html, r#"data-detalle="periodo""#);
    assert_eq!(open_tags(period, "<time").len(), 1, "single day: {period}");
    assert!(!period.contains("arrow-right"), "{period}");
    assert!(
        !html.contains("Aprobar") && !html.contains("Rechazar"),
        "{html}"
    );
    assert!(!html.contains("Solicitado por") && !html.contains("Saldo disponible"));
}

#[test]
fn decided_requests_and_errors_show_no_actions() {
    let mut detail = sample(true);
    detail.status = "approved".into();
    detail.can_decide = false;
    let html = drawer(Ok(detail), None);
    assert!(html.contains(">Aprobada</span>"), "{html}");
    assert!(!html.contains("Aprobar</button>") && !html.contains("Rechazar</button>"));
    assert_eq!(cards(&html).len(), 9);

    let html = drawer(Err(NOT_FOUND.to_owned()), None);
    let alert = region(&html, r#"role="alert""#);
    assert!(alert.contains(NOT_FOUND), "{alert}");
    assert!(cards(&html).is_empty());
    assert!(!html.contains("Aprobar</button>"));
}

// ---------------------------------------------------------------------------
// Answers of a request that is no longer on screen
// ---------------------------------------------------------------------------

#[test]
fn stale_answers_of_a_previous_request_are_not_stored() {
    use super::detail_view::accept;

    let detail = sample(true);
    let id = detail.id.to_string();
    let stale = if id == "a" { "b" } else { "a" };

    // The user already selected another request: neither an error…
    assert_eq!(
        accept(stale, Some(&id), Err(ServerFnError::new(NOT_FOUND))),
        None,
        "an error of a previous request must not show as the current one's"
    );
    // …nor a detail of it is stored.
    assert_eq!(accept(stale, Some(&id), Ok(detail.clone())), None);
    // Nobody has a request open: nothing is stored either.
    assert_eq!(accept(&id, None, Err(ServerFnError::new(NOT_FOUND))), None);
    assert_eq!(
        accept(&id, Some(&id), Err(ServerFnError::new(NOT_FOUND))),
        Some(Err(NOT_FOUND.to_owned()))
    );
    assert_eq!(accept(&id, Some(&id), Ok(detail.clone())), Some(Ok(detail)));
}

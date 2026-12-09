//! S8 of `odd/tasks/vacaciones-cierre.md`: who decides a request when
//! RR.HH. configures an approver for a person or for an área. The matrix is
//! driven through the public surface (the decide endpoint, the Gestión list
//! and the detail) with real sessions, and the rules are written straight
//! into `leave_approver_rules`: the admin card that writes them has its own
//! tests (`admin::policies::approver_store_tests`).

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::{auth, team, Team};
use super::notice_tests::{send, taken, who};
use super::team::TeamLeaveRequests;
use super::tests::{app, insert_request, login, pday, post, type_id};
use crate::auth::Role;
use crate::leaves::{DecideLeave, LeaveRequestView, MyLeaveRequests};
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";
const OWN: &str = "No podés resolver tu propia solicitud.";

/// The team of `gestion_tests` plus `pedro`, a Leader who leads nobody (the
/// approver a rule names), and an área with two of the reports in it.
pub(super) struct Fixture {
    pub team: Team,
    pub pedro: Uuid,
    pub area: Uuid,
}

pub(super) async fn fixture(pool: &sqlx::PgPool) -> Fixture {
    let team = team(pool).await;
    let pedro =
        super::tests::user_with_legajo(pool, "pedro@nexo.test", "Pedro", Role::Leader).await;
    let area = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Operaciones') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    for employee in [team.rita, team.raul] {
        set_area(pool, employee, Some(area)).await;
    }
    Fixture { team, pedro, area }
}

pub(super) async fn set_area(pool: &sqlx::PgPool, employee: Uuid, area: Option<Uuid>) {
    sqlx::query("UPDATE employees SET department_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(area)
        .execute(pool)
        .await
        .unwrap();
}

/// The account of a legajo.
pub(super) async fn account(pool: &sqlx::PgPool, employee: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE employee_id = $1 AND tenant_id = $2")
        .bind(employee)
        .bind(DEMO_ORG_ID)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A rule for `employee` (a person's) or for `area`.
pub(super) async fn rule_for_person(pool: &sqlx::PgPool, employee: Uuid, approver: Uuid) {
    sqlx::query(
        "INSERT INTO leave_approver_rules (tenant_id, scope, employee_id, approver_user_id) \
         VALUES ($1, 'employee', $2, $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee)
    .bind(account(pool, approver).await)
    .execute(pool)
    .await
    .unwrap();
}

pub(super) async fn rule_for_area(pool: &sqlx::PgPool, area: Uuid, approver: Uuid) {
    sqlx::query(
        "INSERT INTO leave_approver_rules (tenant_id, scope, department_id, approver_user_id) \
         VALUES ($1, 'department', $2, $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(area)
    .bind(account(pool, approver).await)
    .execute(pool)
    .await
    .unwrap();
}

/// A pending vacation of `employee` in the period in force.
pub(super) async fn pending(pool: &sqlx::PgPool, employee: Uuid, (from, to): (u32, u32)) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        employee,
        vacation,
        (pday(3, from), pday(3, to)),
        "pending",
        None,
    )
    .await
}

/// Decides `id` over HTTP; the status and the answer.
async fn decide(
    app: &axum::Router,
    session: &str,
    id: Uuid,
    approve: bool,
) -> (StatusCode, String) {
    let pairs = [
        ("id", id.to_string()),
        ("approve", approve.to_string()),
        ("reason", "No corresponde".to_owned()),
    ];
    send(app, DecideLeave::PATH, &pairs, session).await
}

/// The Gestión list of `session`.
async fn listed(app: &axum::Router, session: &str) -> Vec<super::team::TeamRequest> {
    let (status, _, text) = post(app, TeamLeaveRequests::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    leptos::serde_json::from_str(&text).unwrap()
}

/// The row of `id` in `session`'s list.
async fn row(app: &axum::Router, session: &str, id: Uuid) -> Option<super::team::TeamRequest> {
    listed(app, session)
        .await
        .into_iter()
        .find(|row| row.request.id == id)
}

/// The own requests of `session`.
async fn own(app: &axum::Router, session: &str) -> Vec<LeaveRequestView> {
    let (status, _, text) = post(app, MyLeaveRequests::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    leptos::serde_json::from_str(&text).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn without_a_rule_the_direct_manager_decides(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;

    assert!(row(&app, &lidia, id).await.unwrap().can_decide);
    assert!(row(&app, &otto, id).await.is_none(), "not Otto's team");
    let (status, text) = decide(&app, &lidia, id, true).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_persons_rule_replaces_the_manager(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let pedro = login(&app, "pedro@nexo.test").await;

    // The manager still sees the request (they lead her) but no longer
    // decides it; the configured approver sees and decides it.
    let manager_row = row(&app, &lidia, id).await.unwrap();
    assert!(!manager_row.can_decide, "the rule replaced the manager");
    let (status, text) = decide(&app, &lidia, id, true).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");

    let approver_row = row(&app, &pedro, id).await.expect("it is his to decide");
    assert!(approver_row.can_decide);
    let (status, text) = decide(&app, &pedro, id, true).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_area_rule_decides_for_everyone_in_the_area(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_area(&pool, t.area, t.pedro).await;
    let rita = pending(&pool, t.team.rita, (2, 3)).await;
    let raul = pending(&pool, t.team.raul, (5, 6)).await;
    // Someone outside the área keeps their manager.
    let olga = pending(&pool, t.team.olga, (8, 9)).await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;
    let pedro = login(&app, "pedro@nexo.test").await;

    for id in [rita, raul] {
        assert!(!row(&app, &lidia, id).await.unwrap().can_decide, "{id}");
        assert!(row(&app, &pedro, id).await.unwrap().can_decide, "{id}");
    }
    assert!(row(&app, &otto, olga).await.unwrap().can_decide);
    let (status, text) = decide(&app, &pedro, raul, true).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, text) = decide(&app, &lidia, rita, true).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_persons_rule_beats_the_areas_and_the_manager(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_area(&pool, t.area, t.pedro).await;
    rule_for_person(&pool, t.team.rita, t.team.otto).await;
    let rita = pending(&pool, t.team.rita, (2, 3)).await;
    let raul = pending(&pool, t.team.raul, (5, 6)).await;
    let pedro = login(&app, "pedro@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;

    assert!(row(&app, &otto, rita).await.unwrap().can_decide, "hers");
    assert!(
        row(&app, &pedro, rita).await.is_none(),
        "the área's approver does not even see hers"
    );
    assert!(
        row(&app, &pedro, raul).await.unwrap().can_decide,
        "his área"
    );
    assert!(!row(&app, &lidia, raul).await.unwrap().can_decide, "área");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_target_follows_the_person_to_their_new_area(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_area(&pool, t.area, t.pedro).await;
    let other = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    rule_for_area(&pool, other, t.team.otto).await;
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let pedro = login(&app, "pedro@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;

    assert!(row(&app, &pedro, id).await.unwrap().can_decide);
    set_area(&pool, t.team.rita, Some(other)).await;
    assert!(
        row(&app, &pedro, id).await.is_none(),
        "she left his área: he no longer sees it"
    );
    assert!(
        row(&app, &otto, id).await.unwrap().can_decide,
        "she arrived"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_rule_naming_the_requester_falls_through_to_the_next_step(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    // Lidia leads Rita and has her own pending request: a rule names her as
    // her own approver, which cannot work.
    rule_for_person(&pool, t.team.lidia, t.team.lidia).await;
    let id = pending(&pool, t.team.lidia, (2, 3)).await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let admin = login(&app, "admin@nexo.test").await;

    let (status, text) = decide(&app, &lidia, id, true).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(OWN), "{text}");
    // Nobody is left in that step, so the next one answers: the admins
    // (her manager is one of them, and approves as one).
    assert!(row(&app, &admin, id).await.unwrap().can_decide);
    assert_eq!(
        super::detail::ssr::detail(
            &pool,
            &auth(&pool, "lidia@nexo.test").await,
            &id.to_string()
        )
        .await
        .unwrap()
        .responder,
        "Recursos Humanos",
        "the admins, not herself"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_decides_anything_even_with_a_rule(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let admin = login(&app, "admin@nexo.test").await;

    assert!(row(&app, &admin, id).await.unwrap().can_decide);
    let (status, text) = decide(&app, &admin, id, true).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_who_asked_cannot_decide_it_but_another_admin_can(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    // A second admin of the company, and the requester's own rule pointing
    // at themselves (the single-admin case S8 talks about).
    super::tests::user_with_legajo(&pool, "rrhh@nexo.test", "Rita", Role::Admin).await;
    let id = pending(&pool, t.team.admin, (2, 3)).await;
    let admin = login(&app, "admin@nexo.test").await;
    let other = login(&app, "rrhh@nexo.test").await;

    let (status, text) = decide(&app, &admin, id, true).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(OWN), "{text}");
    assert!(row(&app, &other, id).await.unwrap().can_decide);
    let (status, text) = decide(&app, &other, id, true).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_inactive_approver_is_ignored_and_the_manager_answers(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.pedro)
        .execute(&pool)
        .await
        .unwrap();
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let lidia = login(&app, "lidia@nexo.test").await;

    assert!(row(&app, &lidia, id).await.unwrap().can_decide);
    let (status, text) = decide(&app, &lidia, id, true).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_notices_go_to_the_configured_approver(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    let rita = login(&app, "rita@nexo.test").await;
    let pairs = vec![
        ("input[leave_type_code]", "vacaciones".to_owned()),
        ("input[start_date]", pday(3, 2).to_string()),
        ("input[end_date]", pday(3, 3).to_string()),
    ];
    let (status, text) = send(&app, crate::leaves::CreateLeaveRequest::PATH, &pairs, &rita).await;
    assert_eq!(status, StatusCode::OK, "{text}");

    assert_eq!(
        who(&taken(&pool).await),
        [("pedro@nexo.test", "Rita Prueba pidió vacaciones")],
        "the approver, and nobody else"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_person_and_their_leader_see_who_decides(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    let rita = login(&app, "rita@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    // The drawer of "Mis vacaciones" says it before sending.
    let (status, _, text) = post(&app, super::data::MyLeaveBalances::PATH, "", Some(&rita)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let data: super::data::MyBalances = leptos::serde_json::from_str(&text).unwrap();
    assert_eq!(data.approver.as_deref(), Some("Pedro Prueba"), "{text}");

    // The detail of a pending request names the same person, to both.
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    for session in [&rita, &lidia] {
        let (status, _, text) = post(
            &app,
            super::detail::LeaveRequestDetail::PATH,
            &super::tests::form_body(&[("id", &id.to_string())]),
            Some(session),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let detail: super::detail::RequestDetail = leptos::serde_json::from_str(&text).unwrap();
        assert_eq!(detail.responder, "Pedro Prueba");
        assert_eq!(detail.responder_until, None);
    }
    // Her own list carries no approver data.
    assert_eq!(own(&app, &rita).await.len(), 1);
}

//! RR.HH.'s exception (S9 of `odd/tasks/politicas-empresa.md`) through the
//! real endpoints: only an admin requesting for someone else may load a
//! request that a blocking rule or blocked date refuses, with a reason;
//! the request keeps who, when and why, and still needs its approval and
//! the balance. Everyone else is refused exactly as before.

use axum::http::StatusCode;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::detail::LeaveRequestDetail;
use super::team::{CreateLeaveRequestFor, TeamLeaveRequests, TeamRequestsCsv};
use super::tests::{app, form_body, login, org_b, post, user_with_legajo};
use crate::auth::Role;
use crate::leaves::warnings::LeaveWarning;
use crate::leaves::{CreateLeaveRequest, DecideLeave};
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";
const NO_REASON: &str = "Escribí el motivo de la excepción.";
const TOO_LONG: &str = "El motivo de la excepción puede tener hasta 300 caracteres.";

/// The demo company's people: the admin's user and legajo, Lidia (leader
/// of Rita) and Rita.
pub(super) struct People {
    pub admin_user: Uuid,
    pub admin: Uuid,
    pub rita: Uuid,
}

pub(super) async fn people(pool: &sqlx::PgPool) -> People {
    let admin = user_with_legajo(pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let lidia = user_with_legajo(pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    let rita = user_with_legajo(pool, "rita@nexo.test", "Rita", Role::Employee).await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(lidia)
        .bind(rita)
        .execute(pool)
        .await
        .unwrap();
    let admin_user = sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@nexo.test'")
        .fetch_one(pool)
        .await
        .unwrap();
    People {
        admin_user,
        admin,
        rita,
    }
}

/// The demo company's "empezar un lunes" rule at "impide pedir".
pub(super) async fn monday_blocks(pool: &sqlx::PgPool) {
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level) VALUES ($1, 'block') \
         ON CONFLICT (tenant_id) DO UPDATE SET monday_level = 'block'",
    )
    .bind(DEMO_ORG_ID)
    .execute(pool)
    .await
    .unwrap();
}

/// Blocked dates "Cierre" at "impide pedir" from `start` to `end`.
async fn closing(pool: &sqlx::PgPool, start: NaiveDate, end: NaiveDate) {
    sqlx::query(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, 'Cierre', $2, $3, 'block')",
    )
    .bind(DEMO_ORG_ID)
    .bind(start)
    .bind(end)
    .execute(pool)
    .await
    .unwrap();
}

/// The first Tuesday at least 40 days from today (no notice warning).
pub(super) fn tuesday() -> NaiveDate {
    let mut day = crate::leaves::clock_tests::demo_today() + Days::new(40);
    while day.weekday() != Weekday::Tue {
        day = day.succ_opt().unwrap();
    }
    day
}

/// The body of "Solicitar por alguien" for `employee`, a week of
/// vacations from `start`, with `reason` as the exception's reason.
pub(super) fn behalf(employee: Uuid, start: NaiveDate, reason: Option<&str>) -> String {
    let (employee, from, to) = (
        employee.to_string(),
        start.to_string(),
        (start + Days::new(6)).to_string(),
    );
    let mut pairs = vec![
        ("employee_id", employee.as_str()),
        ("input[leave_type_code]", "vacaciones"),
        ("input[start_date]", from.as_str()),
        ("input[end_date]", to.as_str()),
    ];
    if let Some(reason) = reason {
        pairs.push(("exception_reason", reason));
    }
    form_body(&pairs)
}

/// `(employee, reason, by, at is set)` of every request of every tenant.
type Trail = (Uuid, Option<String>, Option<Uuid>, bool);

async fn trails(pool: &sqlx::PgPool) -> Vec<Trail> {
    sqlx::query_as(
        "SELECT employee_id, exception_reason, exception_by, exception_at IS NOT NULL \
         FROM leave_requests ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

fn not_monday() -> String {
    format!("No se puede pedir: {}", LeaveWarning::NotMonday.text())
}

/// Posts and asserts a refusal with `expected`, writing nothing.
async fn refused(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    (path, body): (&str, &str),
    session: &str,
    expected: &str,
) {
    let before = trails(pool).await;
    let (status, _, text) = post(app, path, body, Some(session)).await;
    assert_eq!(status, crate::refusals::status_of(expected), "{text}");
    assert!(text.contains(expected), "expected {expected:?}: {text}");
    assert_eq!(trails(pool).await, before, "nothing written");
}

/// Posts and returns the created request's id.
async fn created(app: &axum::Router, body: &str, session: &str) -> Uuid {
    let (status, _, text) = post(app, CreateLeaveRequestFor::PATH, body, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    leptos::serde_json::from_str(&text).unwrap()
}

async fn trail_of(pool: &sqlx::PgPool, id: Uuid) -> (Option<String>, Option<Uuid>, bool, String) {
    sqlx::query_as(
        "SELECT exception_reason, exception_by, \
                COALESCE(exception_at BETWEEN now() - interval '1 minute' AND now(), false), \
                status \
         FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_loads_a_blocked_request_for_someone_else_with_a_reason(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let tue = tuesday();

    // Without a reason: refused as before, naming the rule.
    let body = behalf(p.rita, tue, None);
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(&pool, &app, call, &admin, &not_monday()).await;
    // An empty reason is no reason at all.
    let body = behalf(p.rita, tue, Some(""));
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(&pool, &app, call, &admin, &not_monday()).await;

    // With one: created, pending, with who, when and the trimmed reason.
    let id = created(
        &app,
        &behalf(p.rita, tue, Some("  Viaje acordado con la gerencia.  ")),
        &admin,
    )
    .await;
    assert_eq!(
        trail_of(&pool, id).await,
        (
            Some("Viaje acordado con la gerencia.".to_owned()),
            Some(p.admin_user),
            true,
            "pending".to_owned()
        )
    );

    // Nothing blocks (a Monday start, two weeks later: the week above is
    // taken, S1 of `vacaciones-cierre`): a reason sent changes nothing.
    let monday = tue + Days::new(13);
    let id = created(&app, &behalf(p.rita, monday, Some("Por las dudas")), &admin).await;
    assert_eq!(
        trail_of(&pool, id).await,
        (None, None, false, "pending".to_owned())
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_blank_or_too_long_reason_is_refused(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let tue = tuesday();
    for (reason, expected) in [
        ("   ".to_owned(), NO_REASON),
        ("\n\t".to_owned(), NO_REASON),
        ("x".repeat(301), TOO_LONG),
        (format!("  {}  ", "ñ".repeat(301)), TOO_LONG),
    ] {
        let body = behalf(p.rita, tue, Some(&reason));
        let call = (CreateLeaveRequestFor::PATH, body.as_str());
        refused(&pool, &app, call, &admin, expected).await;
    }
    // 300 characters (trimmed) is the most.
    let reason = format!(" {} ", "ñ".repeat(300));
    let id = created(&app, &behalf(p.rita, tue, Some(&reason)), &admin).await;
    assert_eq!(trail_of(&pool, id).await.0, Some("ñ".repeat(300)));
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_else_can_load_an_exception(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let app = app(pool.clone());
    let (admin, leader, rita) = (
        login(&app, "admin@nexo.test").await,
        login(&app, "lider@nexo.test").await,
        login(&app, "rita@nexo.test").await,
    );
    let tue = tuesday();
    let reason = Some("Lo autorizo yo");

    // The leader, for their own report: refused by the rule; the reason
    // is ignored, not mentioned.
    let body = behalf(p.rita, tue, reason);
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(&pool, &app, call, &leader, &not_monday()).await;
    let (_, _, text) = post(&app, CreateLeaveRequestFor::PATH, &body, Some(&leader)).await;
    assert!(!text.contains("excepción"), "{text}");

    // The collaborator: their own request takes no reason (it is ignored)
    // and "por alguien" is not theirs.
    let own = format!("{}&exception_reason=Lo+autorizo+yo", own_body(tue));
    refused(
        &pool,
        &app,
        (CreateLeaveRequest::PATH, own.as_str()),
        &rita,
        &not_monday(),
    )
    .await;
    refused(&pool, &app, call, &rita, DENIED).await;

    // The admin on their own legajo, through "por alguien": refused.
    let body = behalf(p.admin, tue, reason);
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(&pool, &app, call, &admin, &not_monday()).await;
    // And through their own request.
    refused(
        &pool,
        &app,
        (CreateLeaveRequest::PATH, own.as_str()),
        &admin,
        &not_monday(),
    )
    .await;
}

fn own_body(start: NaiveDate) -> String {
    form_body(&[
        ("input[leave_type_code]", "vacaciones"),
        ("input[start_date]", &start.to_string()),
        ("input[end_date]", &(start + Days::new(6)).to_string()),
    ])
}

#[sqlx::test(migrations = "./migrations")]
async fn blocked_dates_and_rules_both_yield_to_the_exception(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let tue = tuesday();
    let monday = tue - Days::new(1);
    closing(&pool, tue, tue + Days::new(2)).await;
    let closed = LeaveWarning::BlockedDates {
        name: "Cierre".into(),
        start: tue,
        end: tue + Days::new(2),
        blocks: true,
    }
    .text();

    // Only the blocked dates (a Monday start).
    let body = behalf(p.rita, monday, None);
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(&pool, &app, call, &admin, &closed).await;
    let id = created(&app, &behalf(p.rita, monday, Some("Cierre")), &admin).await;
    assert_eq!(trail_of(&pool, id).await.1, Some(p.admin_user));

    // Both at once, the week after (the first one takes these days, S1 of
    // `vacaciones-cierre`): one refusal naming both, one exception for both.
    monday_blocks(&pool).await;
    let next = tue + Days::new(7);
    closing(&pool, next, next + Days::new(2)).await;
    let closed = LeaveWarning::BlockedDates {
        name: "Cierre".into(),
        start: next,
        end: next + Days::new(2),
        blocks: true,
    }
    .text();
    let body = behalf(p.rita, next, None);
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(
        &pool,
        &app,
        call,
        &admin,
        &format!("{} {closed}", not_monday()),
    )
    .await;
    let id = created(&app, &behalf(p.rita, next, Some("Ambas")), &admin).await;
    assert_eq!(trail_of(&pool, id).await.0.as_deref(), Some("Ambas"));
}

#[sqlx::test(migrations = "./migrations")]
async fn another_tenant_is_never_touched(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let (tenant_b, vacation_b, _) = org_b(&pool).await;
    let bruno: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'B', 'bruno@b.test', 'Analista', '2015-01-05') RETURNING id",
    )
    .bind(tenant_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    let tue = tuesday();
    super::tests::insert_request(
        &pool,
        tenant_b,
        bruno,
        vacation_b,
        (tue, tue),
        "pending",
        None,
    )
    .await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;

    let body = behalf(bruno, tue, Some("Otra empresa"));
    let call = (CreateLeaveRequestFor::PATH, body.as_str());
    refused(&pool, &app, call, &admin, DENIED).await;
    let before = trails(&pool).await;
    created(&app, &behalf(p.rita, tue, Some("Propia")), &admin).await;
    let after = trails(&pool).await;
    assert_eq!(after.len(), before.len() + 1);
    let bruno_rows: Vec<&Trail> = after.iter().filter(|t| t.0 == bruno).collect();
    assert_eq!(bruno_rows, vec![&(bruno, None, None, false)]);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_exception_still_needs_its_approval_and_the_balance(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let app = app(pool.clone());
    let (admin, leader) = (
        login(&app, "admin@nexo.test").await,
        login(&app, "lider@nexo.test").await,
    );
    let tue = tuesday();
    // Longer than Rita's balance: created (pending), never approved.
    let long = form_body(&[
        ("employee_id", &p.rita.to_string()),
        ("input[leave_type_code]", "vacaciones"),
        ("input[start_date]", &tue.to_string()),
        ("input[end_date]", &(tue + Days::new(59)).to_string()),
        ("exception_reason", "Largo"),
    ]);
    let id = created(&app, &long, &admin).await;
    assert_eq!(trail_of(&pool, id).await.3, "pending");
    let decide = |id: Uuid| form_body(&[("id", &id.to_string()), ("approve", "true")]);
    let (status, _, text) = post(&app, DecideLeave::PATH, &decide(id), Some(&leader)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains("Saldo insuficiente"), "{text}");
    assert_eq!(trail_of(&pool, id).await.3, "pending");

    // Within the balance: the leader approves it like any other, and the
    // approver still sees the broken rule. (After the long one, still
    // pending: never a shared day, S1 of `vacaciones-cierre`.)
    let after = tue + Days::new(63);
    let id = created(&app, &behalf(p.rita, after, Some("Corto")), &admin).await;
    let detail = form_body(&[("id", &id.to_string())]);
    let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &detail, Some(&leader)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let shown: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
    assert!(text.contains("NotMonday"), "{text}");
    assert_eq!(shown["exception"]["reason"], "Corto", "{text}");
    let (status, _, text) = post(&app, DecideLeave::PATH, &decide(id), Some(&leader)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(trail_of(&pool, id).await.3, "approved");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_detail_list_and_csv_show_the_exception(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let app = app(pool.clone());
    let sessions = [
        login(&app, "admin@nexo.test").await,
        login(&app, "lider@nexo.test").await,
        login(&app, "rita@nexo.test").await,
    ];
    let tue = tuesday();
    let id = created(
        &app,
        &behalf(p.rita, tue, Some("Viaje, \"acordado\"")),
        &sessions[0],
    )
    .await;
    // A Monday two weeks later: never a day shared with the first one.
    let plain = created(
        &app,
        &behalf(p.rita, tue + Days::new(13), None),
        &sessions[0],
    )
    .await;
    // The day it was loaded: the stored instant in the company's zone,
    // through the same function the server uses.
    let at: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT exception_at FROM leave_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let today = crate::leaves::clock::today_at(&pool, DEMO_ORG_ID, at)
        .await
        .unwrap();

    // The detail, for the admin, the leader and the person.
    for session in &sessions {
        let body = form_body(&[("id", &id.to_string())]);
        let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &body, Some(session)).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let shown: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        assert_eq!(shown["exception"]["by"], "Ada Prueba", "{text}");
        assert_eq!(shown["exception"]["on"], today.to_string(), "{text}");
        assert_eq!(shown["exception"]["reason"], "Viaje, \"acordado\"");
        let body = form_body(&[("id", &plain.to_string())]);
        let (_, _, text) = post(&app, LeaveRequestDetail::PATH, &body, Some(session)).await;
        let shown: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        assert!(shown["exception"].is_null(), "{text}");
    }

    // The Gestión list (admin and leader) carries the reason.
    for session in &sessions[..2] {
        let (status, _, text) = post(&app, TeamLeaveRequests::PATH, "", Some(session)).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let rows: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        let of = |want: Uuid| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|row| row["request"]["id"] == want.to_string())
                .unwrap()["exception"]
                .clone()
        };
        assert_eq!(of(id), "Viaje, \"acordado\"", "{text}");
        assert!(of(plain).is_null(), "{text}");
    }

    // The CSV: a column "Excepción" (before "Motivo del rechazo", S4 of
    // `vacaciones-cierre`).
    let query = form_body(&[
        ("query[search]", ""),
        ("query[status]", ""),
        ("query[sort]", "solicitada"),
        ("query[descending]", "false"),
    ]);
    let (status, _, body) = post(&app, TeamRequestsCsv::PATH, &query, Some(&sessions[0])).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text: String = leptos::serde_json::from_str(&body).unwrap();
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert!(
        lines[0].ends_with(
            ",Duración,Comentario,Excepción,Motivo del rechazo,Anulada por,Anulada el,\
             Motivo de la anulación"
        ),
        "{text}"
    );
    assert_eq!(lines.len(), 3, "{text}");
    let marked = lines
        .iter()
        .filter(|line| line.ends_with(",7 días,,\"Sí: Viaje, \"\"acordado\"\"\",,,,"));
    assert_eq!(marked.count(), 1, "{text}");
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.ends_with(",7 días,,No,,,,"))
            .count(),
        1,
        "{text}"
    );
}

/// The card and the list key on the same thing (a reason stored): an
/// author the company cannot name (an account without a legajo, or a
/// user that is not the company's) shows as "Recursos Humanos", as the
/// cancellation trail does.
#[sqlx::test(migrations = "./migrations")]
async fn an_author_the_company_cannot_name_shows_as_hr(pool: sqlx::PgPool) {
    let p = people(&pool).await;
    monday_blocks(&pool).await;
    let (tenant_b, ..) = org_b(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let id = created(&app, &behalf(p.rita, tuesday(), Some("Viaje")), &admin).await;
    let no_legajo: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'rrhh@nexo.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let foreign: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'boss@b.test', 'x', 'admin') RETURNING id",
    )
    .bind(tenant_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    for author in [no_legajo, foreign] {
        sqlx::query("UPDATE leave_requests SET exception_by = $2 WHERE id = $1")
            .bind(id)
            .bind(author)
            .execute(&pool)
            .await
            .unwrap();
        let body = form_body(&[("id", &id.to_string())]);
        let (status, _, text) = post(&app, LeaveRequestDetail::PATH, &body, Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let shown: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        assert_eq!(shown["exception"]["by"], super::detail::HR, "{text}");
        assert_eq!(shown["exception"]["reason"], "Viaje", "{text}");
    }
}

/// With no author at all the card still shows, by "Recursos Humanos".
#[sqlx::test(migrations = "./migrations")]
async fn the_exception_card_without_an_author_is_by_hr(pool: sqlx::PgPool) {
    let day = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    let shown = super::exception::ssr::load(&pool, DEMO_ORG_ID, None, day, "Viaje".into())
        .await
        .unwrap();
    assert_eq!(
        shown,
        super::exception::Exception {
            by: super::detail::HR.to_owned(),
            on: day,
            reason: "Viaje".to_owned(),
        }
    );
}

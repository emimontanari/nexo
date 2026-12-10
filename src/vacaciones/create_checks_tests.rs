//! S2 of `odd/tasks/vacaciones-cierre.md`: what the server checks when a
//! request is created, at each boundary. Every refusal stores nothing.

use chrono::{DateTime, Days, NaiveDate, Utc};
use leptos::prelude::ServerFnError;

use super::gestion_tests::{auth, team};
use super::team::ssr as team_ssr;
use crate::leaves::ssr::{self as leaves, Author};
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;

const PAST: &str = "No podés pedir fechas que ya pasaron.";
const TOO_LONG: &str = "Una solicitud puede durar hasta 365 días.";
const COMMENT: &str = "El comentario puede tener hasta 250 caracteres.";
const OWN_INACTIVE: &str = "Tu legajo está inactivo.";
const THEIR_INACTIVE: &str = "Esa persona tiene el legajo inactivo.";

fn today() -> NaiveDate {
    crate::leaves::clock_tests::demo_today()
}

fn input(
    code: &str,
    start: NaiveDate,
    end: NaiveDate,
    reason: Option<String>,
) -> LeaveRequestInput {
    LeaveRequestInput {
        hours: None,
        leave_type_code: code.into(),
        start_date: start.to_string(),
        end_date: end.to_string(),
        reason,
    }
}

fn outcome<T>(result: Result<T, ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

async fn count(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn set_status(pool: &sqlx::PgPool, employee: uuid::Uuid, status: &str) {
    sqlx::query("UPDATE employees SET status = $2 WHERE id = $1")
        .bind(employee)
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_comment_has_up_to_250_characters(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let day = today() + Days::new(20);
    let long = input("enfermedad", day, day, Some("ñ".repeat(251)));
    let own = leaves::create(&pool, DEMO_ORG_ID, t.rita, &long).await;
    assert_eq!(outcome(own), COMMENT);
    let behalf = team_ssr::create_for(&pool, &lidia, &t.rita.to_string(), &long).await;
    assert_eq!(outcome(behalf), COMMENT);
    assert_eq!(count(&pool).await, 0);

    // 250 fit (spaces around do not count).
    let fits = input(
        "enfermedad",
        day,
        day,
        Some(format!("  {}  ", "ñ".repeat(250))),
    );
    let own = leaves::create(&pool, DEMO_ORG_ID, t.rita, &fits).await;
    assert_eq!(outcome(own), "ok");
}

/// An instant whose day in Buenos Aires (UTC-3) is the day before its UTC
/// day: 02:30Z.
fn early_utc(day: NaiveDate) -> DateTime<Utc> {
    format!("{day}T02:30:00Z").parse().unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_start_cannot_be_before_today_in_the_company_zone(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    // Pinned: on `utc_day` at 02:30Z it is still the day before in the
    // company's zone.
    let utc_day = today() + Days::new(30);
    let local_today = utc_day - Days::new(1);
    let at = early_utc(utc_day);
    let own = Author::Own { user: None };
    let create = |person, start: NaiveDate| {
        let pool = pool.clone();
        async move {
            let input = input("enfermedad", start, start, None);
            outcome(leaves::create_at(&pool, DEMO_ORG_ID, person, &input, own, None, at).await)
        }
    };
    assert_eq!(
        create(t.rita, local_today - Days::new(1)).await,
        PAST,
        "yesterday"
    );
    assert_eq!(count(&pool).await, 0);
    assert_eq!(create(t.rita, local_today).await, "ok", "today");
    // In UTC that same instant is already `utc_day`: its day before is past.
    sqlx::query("UPDATE organizations SET time_zone = 'UTC' WHERE id = $1")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(create(t.raul, local_today).await, PAST, "UTC company");
    assert_eq!(create(t.raul, utc_day).await, "ok");
    assert_eq!(count(&pool).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_on_behalf_of_someone_else_loads_past_dates(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let past = input(
        "enfermedad",
        today() - Days::new(10),
        today() - Days::new(8),
        None,
    );
    let own = leaves::create(&pool, DEMO_ORG_ID, t.rita, &past).await;
    assert_eq!(outcome(own), PAST, "own");
    let leader = team_ssr::create_for(&pool, &lidia, &t.rita.to_string(), &past).await;
    assert_eq!(outcome(leader), PAST, "leader on behalf");
    // The admin on their own legajo asks for themselves.
    let self_load = team_ssr::create_for(&pool, &admin, &t.admin.to_string(), &past).await;
    assert_eq!(outcome(self_load), PAST, "admin for themselves");
    assert_eq!(count(&pool).await, 0);
    // A historical load by RR.HH.
    let loaded = team_ssr::create_for(&pool, &admin, &t.rita.to_string(), &past).await;
    assert_eq!(outcome(loaded), "ok", "admin on behalf");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_inactive_legajo_cannot_ask_nor_be_asked_for(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let day = today() + Days::new(20);
    let one = input("enfermedad", day, day, None);
    // A pending request of Raúl, before Lidia leaves.
    let raul = leaves::create(&pool, DEMO_ORG_ID, t.raul, &one)
        .await
        .unwrap();
    set_status(&pool, t.rita, "inactive").await;

    let own = leaves::create(&pool, DEMO_ORG_ID, t.rita, &one).await;
    assert_eq!(outcome(own), OWN_INACTIVE);
    for user in [&lidia, &admin] {
        let behalf = team_ssr::create_for(&pool, user, &t.rita.to_string(), &one).await;
        assert_eq!(outcome(behalf), THEIR_INACTIVE, "{:?}", user.role);
    }

    // An inactive leader's account acts on nothing of the module.
    set_status(&pool, t.lidia, "inactive").await;
    let behalf = team_ssr::create_for(&pool, &lidia, &t.raul.to_string(), &one).await;
    assert_eq!(outcome(behalf), OWN_INACTIVE, "loading for a report");
    let decided = leaves::decide(&pool, &lidia, raul, true).await;
    assert_eq!(outcome(decided), OWN_INACTIVE, "deciding");
    // Nor can an inactive person cancel what they asked for.
    set_status(&pool, t.raul, "inactive").await;
    let raul_user = auth(&pool, "raul@nexo.test").await;
    let cancelled = leaves::cancel(&pool, &raul_user, &raul.to_string()).await;
    assert_eq!(outcome(cancelled), OWN_INACTIVE, "cancelling");
    let status: String = sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(raul)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");
    assert_eq!(count(&pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_lasts_up_to_365_days(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let start = today() + Days::new(1);
    let longest = input("enfermedad", start, start + Days::new(364), None);
    let over = input("enfermedad", start, start + Days::new(365), None);
    let own = leaves::create(&pool, DEMO_ORG_ID, t.rita, &over).await;
    assert_eq!(outcome(own), TOO_LONG, "366 days");
    let behalf = team_ssr::create_for(&pool, &lidia, &t.raul.to_string(), &over).await;
    assert_eq!(outcome(behalf), TOO_LONG, "366 days on behalf");
    assert_eq!(count(&pool).await, 0);
    let own = leaves::create(&pool, DEMO_ORG_ID, t.rita, &longest).await;
    assert_eq!(outcome(own), "ok", "365 days");
}

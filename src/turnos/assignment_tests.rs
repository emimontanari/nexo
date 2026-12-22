//! The schedule of a person, on the database and through the real server-fn
//! endpoints (S9, S11, S13 and S14 of `odd/tasks/asistencia.md`, T5a): the
//! precedence of a manual entry over a pattern, the repetition stored as a
//! rule and expanded across a month boundary, the company holiday rule, the
//! drafts that only reach the person when they are published, the two
//! conflicts the product defined, the admin guard and the tenant scope.
//!
//! The pure arithmetic (a week is Monday to Sunday, a month is its first and
//! last day, how a cycle walks) is tested in [`super::schedule`]; these tests
//! prove it is what the database stores and what each reader sees.
//!
//! No test depends on the date of the machine: the ranges come from fixed
//! dates of 2026 and the company clock is used wherever "today" is meant.

use axum::body::{to_bytes, Body};
use axum::http::{
    header::{CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::assignment::ssr::{self, View};
use super::schedule::{
    Conflict, DayClearInput, DaySchedule, PatternAssignmentDetails, PatternAssignmentInput,
    RestDayInput, ScheduleRange, ShiftEntryDetails, ShiftEntryInput, Source, DATE_INVALID,
    EMPLOYEES_REQUIRED, EMPLOYEE_NOT_FOUND, ENTRY_NOT_FOUND, FREQUENCY_INVALID, SHIFT_REQUIRED,
    UNTIL_BEFORE_START,
};
use super::server::ssr as catalog;
use super::types::{PatternDayInput, PatternInput, RangeInput};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

const PASSWORD: &str = "turnos-pass-123";
const DENIED: &str = "No tenés permisos para esta acción.";

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

/// A legajo of the demo organization; returns its id.
async fn employee(pool: &sqlx::PgPool, email: &str, first: &str, manager: Option<Uuid>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
                                manager_id) \
         VALUES ($1, $2, 'Prueba', $3, 'Analista', '2024-03-01', $4) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first)
    .bind(email)
    .bind(manager)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A user of the demo organization with a legajo; returns the legajo.
async fn user_with_legajo(pool: &sqlx::PgPool, email: &str, first: &str, role: Role) -> Uuid {
    let employee_id = employee(pool, email, first, None).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .bind(employee_id)
    .execute(pool)
    .await
    .unwrap();
    employee_id
}

/// The caller as the server fns see them.
fn as_user(role: Role, employee_id: Uuid) -> AuthUser {
    AuthUser {
        id: Uuid::new_v4(),
        tenant_id: DEMO_ORG_ID,
        email: "quien@nexo.test".into(),
        role,
        employee_id: Some(employee_id),
        employee_full_name: Some("Quien Prueba".into()),
    }
}

/// Another organization, so the tenant scope can be proven.
async fn other_org(pool: &sqlx::PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Turnos B', 'turnos-b') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The id of the seeded template `name`.
async fn shift_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM shifts WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A shift for one person on one date, from the repository.
fn shift_entry(employee_id: Uuid, shift: Uuid, day: &str) -> ShiftEntryInput {
    ShiftEntryInput {
        employee_ids: vec![employee_id.to_string()],
        details: ShiftEntryDetails {
            date: day.into(),
            shift_id: shift.to_string(),
            new_shift: None,
            frequency: String::new(),
            until: String::new(),
            include_holidays: false,
        },
    }
}

/// A rest day for one person on one date.
fn rest_entry(employee_id: Uuid, day: &str) -> RestDayInput {
    RestDayInput {
        employee_ids: vec![employee_id.to_string()],
        date: day.into(),
        frequency: String::new(),
        until: String::new(),
    }
}

/// A pattern assignment for one person.
fn pattern_entry(employee_id: Uuid, pattern: Uuid, day: &str) -> PatternAssignmentInput {
    PatternAssignmentInput {
        employee_ids: vec![employee_id.to_string()],
        details: PatternAssignmentDetails {
            pattern_id: pattern.to_string(),
            start_date: day.into(),
            repeat: true,
            until: String::new(),
            include_holidays: false,
        },
    }
}

/// A three-day pattern (worked, rest, worked) named `name`.
async fn pattern(pool: &sqlx::PgPool, name: &str) -> Uuid {
    let manana = shift_id(pool, "Mañana").await;
    catalog::create_pattern(
        pool,
        DEMO_ORG_ID,
        &PatternInput {
            name: name.into(),
            description: String::new(),
            days: vec![
                PatternDayInput::of(manana),
                PatternDayInput::rest(),
                PatternDayInput::of(manana),
            ],
        },
    )
    .await
    .unwrap()
}

/// The day of `employee_id` in the admin's view of the week of `day`.
async fn admin_cell(pool: &sqlx::PgPool, employee_id: Uuid, day: &str) -> DaySchedule {
    let day = date(day);
    let range = ssr::range_for(pool, DEMO_ORG_ID, View::Admin, day, day)
        .await
        .unwrap();
    range.day(employee_id, day).cloned().unwrap()
}

/// The week of `day` as `view` sees it.
async fn week_of(
    pool: &sqlx::PgPool,
    view: View,
    day: &str,
) -> (NaiveDate, NaiveDate, ScheduleRange) {
    let day = date(day);
    let range = ssr::range_for(pool, DEMO_ORG_ID, view, day, day)
        .await
        .unwrap();
    (range.start, range.end, range)
}

/// Every stored row of the schedule, so a refused write can be proven to
/// leave nothing behind.
async fn snapshot(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT * FROM ( \
           SELECT concat_ws('|', 'entry', tenant_id, id, employee_id, start_date, kind, \
                            shift_id, frequency, until_date, include_holidays, \
                            published_at IS NULL) AS line FROM shift_entry_rules \
           UNION ALL \
           SELECT concat_ws('|', 'assignment', tenant_id, id, employee_id, pattern_id, start_date, \
                            repeat_cycle, until_date, include_holidays, published_at IS NULL) \
           FROM shift_pattern_assignments \
         ) rows ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The stored rows of the two schedule tables.
async fn stored(pool: &sqlx::PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM shift_entry_rules), \
                (SELECT COUNT(*) FROM shift_pattern_assignments)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The outcome as the page would show it: `ok` or the error's message.
fn said<T>(result: Result<T, ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::types::error_text(&err),
    }
}

// ---------------------------------------------------------------------------
// HTTP helpers (the guard is only reachable through an endpoint)
// ---------------------------------------------------------------------------

fn app(pool: sqlx::PgPool) -> axum::Router {
    crate::router::build_router(pool, get_configuration(None).unwrap().leptos_options)
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            let encode = |text: &str| -> String {
                text.bytes()
                    .map(|b| match b {
                        b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                            char::from(b).to_string()
                        }
                        b' ' => "+".to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect()
            };
            format!("{}={}", encode(key), encode(value))
        })
        .collect::<Vec<_>>()
        .join("&")
}

async fn text(response: axum::http::Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn post(
    app: &axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, Option<String>, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let session_cookie = response
        .headers()
        .get(SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_string());
    (status, session_cookie, text(response).await)
}

async fn login(app: &axum::Router, email: &str) -> String {
    let body = form_body(&[("email", email), ("password", PASSWORD)]);
    let (status, cookie, body) = post(app, crate::auth::Login::PATH, &body, None).await;
    assert_eq!(status, StatusCode::OK, "login for {email}: {body}");
    cookie
        .expect("login sets the session cookie")
        .strip_prefix("nexo_session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no session cookie: {body}"))
        .to_string()
}

/// The fields of a rest day, as the panel's server-fn call sends them.
fn rest_fields(input: &RestDayInput) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (index, id) in input.employee_ids.iter().enumerate() {
        pairs.push((format!("input[employee_ids][{index}]"), id.clone()));
    }
    pairs.push(("input[date]".into(), input.date.clone()));
    pairs.push(("input[frequency]".into(), input.frequency.clone()));
    pairs.push(("input[until]".into(), input.until.clone()));
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    form_body(&borrowed)
}

// ---------------------------------------------------------------------------
// S13: the precedence of one day
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_manual_entry_wins_over_the_assigned_pattern_and_an_empty_one_takes_it_back(
    pool: sqlx::PgPool,
) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let tarde = shift_id(&pool, "Tarde").await;
    let pattern_id = pattern(&pool, "Atención · Rotativa").await;

    // The cycle starts on the 28th: 28 worked, 29 rest, 30 worked.
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, pattern_id, "2026-12-28"),
    )
    .await
    .unwrap();
    let cell = admin_cell(&pool, ana, "2026-12-28").await;
    assert_eq!(cell.source, Source::Pattern);
    assert_eq!(cell.shifts.len(), 1);
    assert_eq!(cell.shifts[0].name, "Mañana");
    assert_eq!(cell.minutes(), 480);
    let rest = admin_cell(&pool, ana, "2026-12-29").await;
    assert_eq!(rest.source, Source::Pattern);
    assert!(rest.rest);

    // A shift of that date wins over the pattern's shift…
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, tarde, "2026-12-28"),
    )
    .await
    .unwrap();
    let cell = admin_cell(&pool, ana, "2026-12-28").await;
    assert_eq!(cell.source, Source::Manual);
    assert_eq!(cell.shifts[0].name, "Tarde");
    // …and a rest day wins over it too.
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(ana, "2026-12-30"),
    )
    .await
    .unwrap();
    let cell = admin_cell(&pool, ana, "2026-12-30").await;
    assert_eq!(cell.source, Source::Manual);
    assert!(cell.rest);
    assert!(cell.shifts.is_empty());

    // An explicitly empty entry takes the day back: nothing is scheduled.
    ssr::clear_day(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &DayClearInput {
            employee_ids: vec![ana.to_string()],
            date: "2027-01-01".into(),
        },
    )
    .await
    .unwrap();
    // 2027-01-01 is cycle day 5 (repeated): worked by the pattern…
    let cell = admin_cell(&pool, ana, "2027-01-01").await;
    assert_eq!(cell.source, Source::Manual);
    assert!(cell.is_empty());

    // The rows stay rules: one per entry, never one per day.
    assert_eq!(stored(&pool).await, (3, 1));
}

/// Marks `day` as explicitly empty for one person.
async fn clear(pool: &sqlx::PgPool, employee_id: Uuid, day: &str) {
    let input = DayClearInput {
        employee_ids: vec![employee_id.to_string()],
        date: day.into(),
    };
    ssr::clear_day(pool, DEMO_ORG_ID, View::Admin, &input)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_latest_manual_decision_of_a_date_wins_over_an_earlier_one(pool: sqlx::PgPool) {
    let admin = as_user(Role::Admin, Uuid::new_v4());
    let manana = shift_id(&pool, "Mañana").await;
    let tarde = shift_id(&pool, "Tarde").await;
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let beto = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let caro = employee(&pool, "caro@nexo.test", "Caro", None).await;
    let dani = employee(&pool, "dani@nexo.test", "Dani", None).await;
    let week = |day: &'static str| {
        let (pool, admin) = (pool.clone(), admin.clone());
        async move {
            ssr::week(&pool, admin.tenant_id, View::Admin, Some(date(day)))
                .await
                .unwrap()
        }
    };

    // Ana: a rest over a one-off shift, and an empty day over another one.
    for day in ["2026-12-09", "2026-12-10"] {
        ssr::assign_shift(
            &pool,
            DEMO_ORG_ID,
            View::Admin,
            &shift_entry(ana, manana, day),
        )
        .await
        .unwrap();
    }
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(ana, "2026-12-09"),
    )
    .await
    .unwrap();
    clear(&pool, ana, "2026-12-10").await;

    // Beto: a weekly shift from Wednesday 9, with a rest on Wednesday 16.
    let mut weekly = shift_entry(beto, manana, "2026-12-09");
    weekly.details.frequency = "weekly".into();
    ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &weekly)
        .await
        .unwrap();
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(beto, "2026-12-16"),
    )
    .await
    .unwrap();

    // Caro: legacy rows of the old grid, taken back by a rest and an empty.
    for day in ["2026-12-09", "2026-12-10"] {
        sqlx::query(
            "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(caro)
        .bind(date(day))
        .bind(manana)
        .execute(&pool)
        .await
        .unwrap();
    }
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(caro, "2026-12-09"),
    )
    .await
    .unwrap();
    clear(&pool, caro, "2026-12-10").await;

    // Dani: a rest first, then a shift over it.
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(dani, "2026-12-11"),
    )
    .await
    .unwrap();
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(dani, tarde, "2026-12-11"),
    )
    .await
    .unwrap();

    let range = week("2026-12-09").await;
    for person in [ana, caro] {
        let rest = range.day(person, date("2026-12-09")).unwrap();
        assert!(rest.rest && rest.shifts.is_empty(), "{rest:?}");
        let cleared = range.day(person, date("2026-12-10")).unwrap();
        assert_eq!(cleared.source, Source::Manual);
        assert!(cleared.is_empty(), "{cleared:?}");
        assert_eq!(range.minutes_of(person), 0);
    }
    let shift = range.day(dani, date("2026-12-11")).unwrap();
    assert!(!shift.rest);
    assert_eq!(shift.shifts.len(), 1);
    assert_eq!(shift.shifts[0].name, "Tarde");
    assert_eq!(range.minutes_of(dani), 480);

    // The rest takes back only its own Wednesday of the weekly shift.
    assert_eq!(range.minutes_of(beto), 480);
    let range = week("2026-12-16").await;
    assert!(range.day(beto, date("2026-12-16")).unwrap().rest);
    assert_eq!(range.minutes_of(beto), 0);
    assert_eq!(week("2026-12-23").await.minutes_of(beto), 480);

    // The person's own day says the same once published.
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    let day = |person, text| ssr::day_of(&pool, DEMO_ORG_ID, person, date(text));
    assert!(day(ana, "2026-12-09").await.unwrap().rest);
    assert_eq!(day(caro, "2026-12-10").await.unwrap().minutes(), 0);
    assert_eq!(day(dani, "2026-12-11").await.unwrap().minutes(), 480);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pattern_without_repetition_assigns_only_its_first_cycle(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let pattern_id = pattern(&pool, "Primera semana").await;
    let mut input = pattern_entry(ana, pattern_id, "2026-12-28");
    input.details.repeat = false;
    ssr::assign_pattern(&pool, DEMO_ORG_ID, View::Admin, &input)
        .await
        .unwrap();

    for (day, worked) in [
        ("2026-12-28", true),
        ("2026-12-29", false),
        ("2026-12-30", true),
        ("2026-12-31", false),
        ("2027-01-02", false),
    ] {
        let cell = admin_cell(&pool, ana, day).await;
        assert_eq!(!cell.shifts.is_empty(), worked, "{day}: {cell:?}");
    }
}

// ---------------------------------------------------------------------------
// S13: repetition as a rule
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_weekly_repetition_is_one_rule_that_crosses_the_month_boundary(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let mut input = shift_entry(ana, manana, "2026-01-26");
    input.details.frequency = "weekly".into();
    input.details.until = "2026-02-09".into();
    assert_eq!(
        ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &input)
            .await
            .unwrap(),
        1
    );

    // One row, with its repetition and its end.
    let (frequency, until): (String, Option<NaiveDate>) =
        sqlx::query_as("SELECT frequency, until_date FROM shift_entry_rules WHERE tenant_id = $1")
            .bind(DEMO_ORG_ID)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(frequency, "weekly");
    assert_eq!(until, Some(date("2026-02-09")));

    for (day, worked) in [
        ("2026-01-25", false),
        ("2026-01-26", true),
        ("2026-01-27", false),
        ("2026-02-02", true),
        ("2026-02-09", true),
        ("2026-02-10", false),
    ] {
        let cell = admin_cell(&pool, ana, day).await;
        assert_eq!(!cell.shifts.is_empty(), worked, "{day}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_night_shift_repeats_across_the_month_boundary_with_every_range(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let mut input = ShiftEntryInput {
        employee_ids: vec![ana.to_string()],
        details: ShiftEntryDetails {
            date: "2026-12-30".into(),
            shift_id: String::new(),
            new_shift: Some(super::types::ShiftInput {
                name: "Noche larga".into(),
                color: "neutral".into(),
                ranges: vec![
                    RangeInput::new("22:00", "02:00"),
                    RangeInput::new("03:00", "06:00"),
                ],
                description: String::new(),
            }),
            frequency: "daily".into(),
            until: "2027-01-02".into(),
            include_holidays: true,
        },
    };
    assert_eq!(
        ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &input)
            .await
            .unwrap(),
        1
    );
    // The shift armed from scratch joins the repository, as the reference.
    assert!(catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .iter()
        .any(|template| template.name == "Noche larga"));

    // The day of the turn of the month carries both ranges and 7 hours.
    let cell = admin_cell(&pool, ana, "2027-01-01").await;
    assert_eq!(cell.shifts.len(), 1);
    assert_eq!(cell.shifts[0].ranges.0.len(), 2);
    assert_eq!(
        cell.shifts[0].ranges.label(),
        "22:00 a 02:00 y 03:00 a 06:00"
    );
    assert_eq!(cell.minutes(), 7 * 60);
    // And the repetition ends where it says.
    assert!(admin_cell(&pool, ana, "2027-01-03").await.shifts.is_empty());

    // Arming a shift with a name already taken is refused, and nothing new
    // is written.
    input.details.date = "2027-02-02".into();
    input.details.frequency = String::new();
    input.details.until = String::new();
    input.details.new_shift.as_mut().unwrap().name = "Mañana".into();
    let before = snapshot(&pool).await;
    assert_eq!(
        said(ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &input).await),
        super::types::NAME_TAKEN
    );
    assert_eq!(snapshot(&pool).await, before);
}

// ---------------------------------------------------------------------------
// S13: company holidays
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_holiday_only_skips_the_occurrence_when_holidays_are_not_included(pool: sqlx::PgPool) {
    // 2026-12-25 (Navidad) is a company holiday of the demo organization.
    let holiday: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM company_holidays WHERE tenant_id = $1 AND day = '2026-12-25'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(holiday, 1);

    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let mut input = shift_entry(ana, manana, "2026-12-24");
    input.details.frequency = "daily".into();
    input.details.until = "2026-12-26".into();
    input.details.include_holidays = false;
    ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &input)
        .await
        .unwrap();

    let skipped = admin_cell(&pool, ana, "2026-12-25").await;
    assert!(skipped.shifts.is_empty(), "the holiday skips the entry");
    assert_eq!(skipped.holiday.as_deref(), Some("Navidad"));
    assert_eq!(
        skipped.source,
        Source::None,
        "a skipped occurrence does not exist"
    );
    assert!(!admin_cell(&pool, ana, "2026-12-24").await.shifts.is_empty());
    assert!(!admin_cell(&pool, ana, "2026-12-26").await.shifts.is_empty());

    // With the flag on, the same day is worked.
    let beto = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let mut included = shift_entry(beto, manana, "2026-12-25");
    included.details.include_holidays = true;
    ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &included)
        .await
        .unwrap();
    assert_eq!(admin_cell(&pool, beto, "2026-12-25").await.shifts.len(), 1);

    // A pattern that does not include holidays skips them too.
    let caro = employee(&pool, "caro@nexo.test", "Caro", None).await;
    let pattern_id = pattern(&pool, "Fin de año").await;
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(caro, pattern_id, "2026-12-25"),
    )
    .await
    .unwrap();
    assert!(admin_cell(&pool, caro, "2026-12-25")
        .await
        .shifts
        .is_empty());
}

// ---------------------------------------------------------------------------
// S11: drafts and publishing
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_draft_reaches_the_admin_counter_but_not_the_person_until_published(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(ana, "2026-12-10"),
    )
    .await
    .unwrap();

    // RR.HH. sees both changes, as drafts, and counts them.
    let (_, _, range) = week_of(&pool, View::Admin, "2026-12-09").await;
    assert_eq!(range.drafts, 2, "the two pending changes are counted");
    let cell = range.day(ana, date("2026-12-09")).unwrap();
    assert!(cell.draft);
    assert_eq!(cell.shifts.len(), 1);

    // The person sees nothing of them, and is not told how many there are.
    let (_, _, own) = week_of(&pool, View::Person(ana), "2026-12-09").await;
    assert_eq!(own.drafts, 0);
    assert!(own.day(ana, date("2026-12-09")).unwrap().is_empty());
    let rest_day = week_of(&pool, View::Person(ana), "2026-12-10").await.2;
    assert!(rest_day.day(ana, date("2026-12-10")).unwrap().is_empty());

    // Publishing flips the whole batch at once.
    assert_eq!(
        ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap(),
        2
    );
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);
    let (_, _, own) = week_of(&pool, View::Person(ana), "2026-12-09").await;
    let published = own.day(ana, date("2026-12-09")).unwrap();
    assert!(!published.draft);
    assert_eq!(published.shifts[0].name, "Mañana");
    let rest_day = week_of(&pool, View::Person(ana), "2026-12-10").await.2;
    assert!(rest_day.day(ana, date("2026-12-10")).unwrap().rest);

    // Publishing again has nothing left to do.
    assert_eq!(
        ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap(),
        0
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn editing_a_published_entry_is_a_draft(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let tarde = shift_id(&pool, "Tarde").await;
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    assert_eq!(
        week_of(&pool, View::Person(ana), "2026-12-09")
            .await
            .2
            .day(ana, date("2026-12-09"))
            .unwrap()
            .shifts[0]
            .name,
        "Mañana"
    );

    let id: Uuid = sqlx::query_scalar("SELECT id FROM shift_entry_rules WHERE tenant_id = $1")
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
    let details = ShiftEntryDetails {
        date: "2026-12-09".into(),
        shift_id: tarde.to_string(),
        new_shift: None,
        frequency: String::new(),
        until: String::new(),
        include_holidays: true,
    };
    ssr::update_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &id.to_string(), &details)
        .await
        .unwrap();

    // A draft: the admin sees the new shift, the person keeps the
    // published one until the change is published.
    let admin = admin_cell(&pool, ana, "2026-12-09").await;
    assert!(admin.draft);
    assert_eq!(admin.shifts[0].name, "Tarde");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
    let own = week_of(&pool, View::Person(ana), "2026-12-09").await.2;
    assert_eq!(
        own.day(ana, date("2026-12-09")).unwrap().shifts[0].name,
        "Mañana"
    );

    // An entry that does not exist is refused with its own message.
    assert_eq!(
        said(
            ssr::update_shift_entry(
                &pool,
                DEMO_ORG_ID,
                View::Admin,
                &Uuid::new_v4().to_string(),
                &details
            )
            .await
        ),
        ENTRY_NOT_FOUND
    );
    assert_eq!(
        said(
            ssr::update_shift_entry(&pool, DEMO_ORG_ID, View::Admin, "no-es-un-id", &details).await
        ),
        ENTRY_NOT_FOUND
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pattern_assignment_is_a_draft_too_and_so_is_its_edit(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let pattern_id = pattern(&pool, "Reparto").await;
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, pattern_id, "2026-12-28"),
    )
    .await
    .unwrap();
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
    assert!(week_of(&pool, View::Person(ana), "2026-12-28")
        .await
        .2
        .day(ana, date("2026-12-28"))
        .unwrap()
        .is_empty());

    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    assert_eq!(
        week_of(&pool, View::Person(ana), "2026-12-28")
            .await
            .2
            .day(ana, date("2026-12-28"))
            .unwrap()
            .shifts
            .len(),
        1
    );

    let id: Uuid =
        sqlx::query_scalar("SELECT id FROM shift_pattern_assignments WHERE tenant_id = $1")
            .bind(DEMO_ORG_ID)
            .fetch_one(&pool)
            .await
            .unwrap();
    let details = PatternAssignmentDetails {
        pattern_id: pattern_id.to_string(),
        start_date: "2026-12-28".into(),
        repeat: true,
        until: "2027-01-31".into(),
        include_holidays: true,
    };
    ssr::update_pattern_assignment(&pool, DEMO_ORG_ID, View::Admin, &id.to_string(), &details)
        .await
        .unwrap();
    // The edit is a draft that replaces the published row, which stays.
    let (until, published): (Option<NaiveDate>, bool) = sqlx::query_as(
        "SELECT until_date, published_at IS NOT NULL FROM shift_pattern_assignments \
         WHERE replaces_id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(until, Some(date("2027-01-31")));
    assert!(!published, "the edit is a draft");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
    let (until, published): (Option<NaiveDate>, bool) = sqlx::query_as(
        "SELECT until_date, published_at IS NOT NULL FROM shift_pattern_assignments \
         WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (until, published),
        (None, true),
        "the published one is kept"
    );
}

// ---------------------------------------------------------------------------
// Conflicts: the two rules the product defined (L15)
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn overlapping_shifts_and_an_approved_leave_are_the_conflicts(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let beto = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let tarde = shift_id(&pool, "Tarde").await;
    let noche = shift_id(&pool, "Noche").await;

    // Ana gets two shifts that overlap (09:00-17:00 and 14:00-22:00).
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, tarde, "2026-12-09"),
    )
    .await
    .unwrap();
    // Beto gets a night shift, which does not overlap a morning one.
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(beto, noche, "2026-12-09"),
    )
    .await
    .unwrap();

    let day = date("2026-12-09");
    let range = ssr::range_for(&pool, DEMO_ORG_ID, View::Admin, day, day)
        .await
        .unwrap();
    assert_eq!(range.conflicts, 1, "one cell in conflict");
    let cell = range.day(ana, day).unwrap();
    assert_eq!(cell.shifts.len(), 2);
    assert_eq!(cell.conflicts, vec![Conflict::Overlap]);
    assert!(range.day(beto, day).unwrap().conflicts.is_empty());

    // An approved leave on a day with a shift conflicts; a rest day does not.
    let leave_type: Uuid = sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date, \
                                    status) \
         VALUES ($1, $2, $3, '2026-12-09', '2026-12-10', 'approved')",
    )
    .bind(DEMO_ORG_ID)
    .bind(beto)
    .bind(leave_type)
    .execute(&pool)
    .await
    .unwrap();
    let range = ssr::range_for(&pool, DEMO_ORG_ID, View::Admin, day, day)
        .await
        .unwrap();
    assert_eq!(
        range.day(beto, day).unwrap().conflicts,
        vec![Conflict::ApprovedLeave]
    );
    assert_eq!(range.conflicts, 2);

    // A pending or rejected leave is not a conflict.
    sqlx::query("UPDATE leave_requests SET status = 'pending' WHERE employee_id = $1")
        .bind(beto)
        .execute(&pool)
        .await
        .unwrap();
    let range = ssr::range_for(&pool, DEMO_ORG_ID, View::Admin, day, day)
        .await
        .unwrap();
    assert!(range.day(beto, day).unwrap().conflicts.is_empty());
}

// ---------------------------------------------------------------------------
// Refusals: the exact message and nothing written
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_assignment_leaves_every_row_as_it_was(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let before = snapshot(&pool).await;

    let cases: Vec<(String, String)> = vec![
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &shift_entry(ana, manana, "09/12/2026"),
                )
                .await,
            ),
            DATE_INVALID.to_owned(),
        ),
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &ShiftEntryInput {
                        employee_ids: Vec::new(),
                        details: shift_entry(ana, manana, "2026-12-09").details,
                    },
                )
                .await,
            ),
            EMPLOYEES_REQUIRED.to_owned(),
        ),
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &ShiftEntryInput {
                        employee_ids: vec![Uuid::new_v4().to_string()],
                        details: shift_entry(ana, manana, "2026-12-09").details,
                    },
                )
                .await,
            ),
            EMPLOYEE_NOT_FOUND.to_owned(),
        ),
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &ShiftEntryInput {
                        employee_ids: vec![ana.to_string()],
                        details: ShiftEntryDetails {
                            date: "2026-12-09".into(),
                            shift_id: String::new(),
                            new_shift: None,
                            frequency: String::new(),
                            until: String::new(),
                            include_holidays: false,
                        },
                    },
                )
                .await,
            ),
            SHIFT_REQUIRED.to_owned(),
        ),
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &shift_entry(ana, Uuid::new_v4(), "2026-12-09"),
                )
                .await,
            ),
            super::types::NOT_FOUND.to_owned(),
        ),
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &ShiftEntryInput {
                        employee_ids: vec![ana.to_string()],
                        details: ShiftEntryDetails {
                            frequency: "monthly".into(),
                            ..shift_entry(ana, manana, "2026-12-09").details
                        },
                    },
                )
                .await,
            ),
            FREQUENCY_INVALID.to_owned(),
        ),
        (
            said(
                ssr::assign_shift(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &ShiftEntryInput {
                        employee_ids: vec![ana.to_string()],
                        details: ShiftEntryDetails {
                            frequency: "daily".into(),
                            until: "2026-12-08".into(),
                            ..shift_entry(ana, manana, "2026-12-09").details
                        },
                    },
                )
                .await,
            ),
            UNTIL_BEFORE_START.to_owned(),
        ),
        (
            said(
                ssr::assign_pattern(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &PatternAssignmentInput {
                        employee_ids: vec![ana.to_string()],
                        details: PatternAssignmentDetails {
                            pattern_id: String::new(),
                            start_date: "2026-12-09".into(),
                            repeat: true,
                            until: String::new(),
                            include_holidays: false,
                        },
                    },
                )
                .await,
            ),
            super::schedule::PATTERN_REQUIRED.to_owned(),
        ),
        (
            said(
                ssr::assign_pattern(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &pattern_entry(ana, Uuid::new_v4(), "2026-12-09"),
                )
                .await,
            ),
            super::types::PATTERN_NOT_FOUND.to_owned(),
        ),
        (
            said(
                ssr::assign_pattern(
                    &pool,
                    DEMO_ORG_ID,
                    View::Admin,
                    &pattern_entry(ana, pattern(&pool, "Otra").await, "09/12/2026"),
                )
                .await,
            ),
            DATE_INVALID.to_owned(),
        ),
    ];
    for (said, expected) in cases {
        assert_eq!(said, expected);
        assert_eq!(snapshot(&pool).await, before, "a refusal writes nothing");
    }
}

// ---------------------------------------------------------------------------
// Authority: RR.HH. writes, a leader writes their team (S15)
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_and_the_leader_of_the_person_assign_and_everyone_else_is_refused(pool: sqlx::PgPool) {
    let manager = employee(&pool, "jefe@nexo.test", "Diego", None).await;
    let report = employee(&pool, "ana@nexo.test", "Ana", Some(manager)).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    for (email, role, legajo) in [
        ("jefe@nexo.test", Role::Leader, manager),
        ("ana@nexo.test", Role::Employee, report),
    ] {
        sqlx::query(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(legajo)
        .execute(&pool)
        .await
        .unwrap();
    }
    let rrhh = user_with_legajo(&pool, "rrhh@nexo.test", "Clara", Role::Admin).await;

    let manana = shift_id(&pool, "Mañana").await;
    let input = rest_entry(report, "2026-12-09");
    let body = rest_fields(&input);
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;
    let (status, _, said) = post(
        &app,
        super::assignment::AssignRestDay::PATH,
        &body,
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert_eq!(stored(&pool).await.0, 1);

    // The leader of the person assigns them a draft (S15)…
    let leader_session = login(&app, "jefe@nexo.test").await;
    let body = rest_fields(&rest_entry(report, "2026-12-10"));
    let (status, _, said) = post(
        &app,
        super::assignment::AssignRestDay::PATH,
        &body,
        Some(&leader_session),
    )
    .await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"));
    assert_eq!(stored(&pool).await, (2, 0));

    // …but nobody else: not themselves, not somebody who is not their
    // report; and a collaborator nobody at all.
    for (email, person) in [
        ("jefe@nexo.test", manager),
        ("jefe@nexo.test", rrhh),
        ("ana@nexo.test", report),
    ] {
        let session = login(&app, email).await;
        let body = rest_fields(&rest_entry(person, "2026-12-11"));
        let (status, _, said) = post(
            &app,
            super::assignment::AssignRestDay::PATH,
            &body,
            Some(&session),
        )
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(said.contains(DENIED), "{email}: {said}");
        let body = form_body(&[
            ("input[employee_ids][0]", &person.to_string()),
            ("input[details][date]", "2026-12-11"),
            ("input[details][shift_id]", &manana.to_string()),
            ("input[details][frequency]", ""),
            ("input[details][until]", ""),
        ]);
        let (_, _, said) = post(
            &app,
            super::assignment::AssignShiftEntries::PATH,
            &body,
            Some(&session),
        )
        .await;
        assert!(said.contains(DENIED), "{email}: {said}");
    }
    assert_eq!(stored(&pool).await, (2, 0), "only the two drafts exist");

    // A leader reads their own team, drafts included, and their own
    // published row (S17), nobody else.
    let leader = as_user(Role::Leader, manager);
    let range = ssr::range(&pool, &leader, date("2026-12-09"), date("2026-12-09"))
        .await
        .unwrap();
    let mut people: Vec<Uuid> = range.people.iter().map(|person| person.id).collect();
    people.sort();
    let mut expected = vec![report, manager];
    expected.sort();
    assert_eq!(people, expected);
    assert_eq!(range.own, Some(manager));
    assert_eq!(range.drafts, 2, "a leader sees the drafts of their team");
    assert_eq!(
        range.day(report, date("2026-12-09")).unwrap().shifts.len(),
        0
    );
    assert!(range.day(report, date("2026-12-09")).unwrap().rest);
    // The admin sees everyone of the company.
    let admin_user = as_user(Role::Admin, Uuid::new_v4());
    let range = ssr::range(&pool, &admin_user, date("2026-12-09"), date("2026-12-09"))
        .await
        .unwrap();
    assert_eq!(range.people.len(), 3);
}

// ---------------------------------------------------------------------------
// Tenants
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn another_company_rows_are_never_read_nor_written(pool: sqlx::PgPool) {
    let other = other_org(&pool).await;
    let foreign_employee: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ajena', 'Persona', 'ajena@turnos-b.test', 'Analista', '2024-03-01') \
         RETURNING id",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    let foreign_shift: Uuid = sqlx::query_scalar(
        "INSERT INTO shifts (tenant_id, name, start_time, end_time) \
         VALUES ($1, 'Mañana', '08:00', '12:00') RETURNING id",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let before = snapshot(&pool).await;

    // Another company's legajo and shift fail exactly like unknown ones.
    assert_eq!(
        said(
            ssr::assign_shift(
                &pool,
                DEMO_ORG_ID,
                View::Admin,
                &shift_entry(foreign_employee, manana, "2026-12-09")
            )
            .await
        ),
        EMPLOYEE_NOT_FOUND
    );
    assert_eq!(
        said(
            ssr::assign_shift(
                &pool,
                DEMO_ORG_ID,
                View::Admin,
                &shift_entry(ana, foreign_shift, "2026-12-09")
            )
            .await
        ),
        super::types::NOT_FOUND
    );
    assert_eq!(
        said(
            ssr::assign_pattern(
                &pool,
                DEMO_ORG_ID,
                View::Admin,
                &pattern_entry(ana, Uuid::new_v4(), "2026-12-09")
            )
            .await
        ),
        super::types::PATTERN_NOT_FOUND
    );
    assert_eq!(snapshot(&pool).await, before, "nothing was written");

    // A company's schedule is its own: the foreign legajo is not in the
    // admin's week, and the drafts of one company are not the other's.
    ssr::assign_shift(
        &pool,
        other,
        View::Admin,
        &shift_entry(foreign_employee, foreign_shift, "2026-12-09"),
    )
    .await
    .unwrap();
    let range = ssr::range_for(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        date("2026-12-09"),
        date("2026-12-09"),
    )
    .await
    .unwrap();
    assert_eq!(range.people.len(), 1);
    assert_eq!(range.drafts, 0);
    assert!(range.day(foreign_employee, date("2026-12-09")).is_none());
    // Publishing one company leaves the other pending.
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    assert_eq!(ssr::draft_count(&pool, other, None).await.unwrap(), 1);
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);
}

// ---------------------------------------------------------------------------
// The ranges of the grid
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_week_runs_monday_to_sunday_and_the_month_covers_its_days(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();

    // 2026-12-09 is a Wednesday: the week is the 7th to the 13th.
    let range = ssr::week(&pool, DEMO_ORG_ID, View::Admin, Some(date("2026-12-09")))
        .await
        .unwrap();
    assert_eq!(range.start, date("2026-12-07"));
    assert_eq!(range.end, date("2026-12-13"));
    assert_eq!(range.days.len(), 7);
    assert_eq!(range.minutes_of(ana), 8 * 60);

    let range = ssr::month(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        Some(super::schedule::parse_month("2026-12").unwrap()),
    )
    .await
    .unwrap();
    assert_eq!(range.start, date("2026-12-01"));
    assert_eq!(range.end, date("2026-12-31"));
    assert_eq!(range.days.len(), 31);
    assert_eq!(range.day(ana, date("2026-12-09")).unwrap().shifts.len(), 1);

    // No date means the company's own week and month, never the server's.
    let today = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let range = ssr::week(&pool, DEMO_ORG_ID, View::Admin, None)
        .await
        .unwrap();
    assert_eq!((range.start, range.end), super::schedule::week_of(today));
    let range = ssr::month(&pool, DEMO_ORG_ID, View::Admin, None)
        .await
        .unwrap();
    assert_eq!(
        (range.start, range.end),
        super::schedule::month_bounds(today.year(), today.month()).unwrap()
    );
}

// ---------------------------------------------------------------------------
// The old roster and the Reloj read the same schedule
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_old_roster_and_the_clock_show_the_resolved_schedule(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let manana = shift_id(&pool, "Mañana").await;
    let pattern_id = pattern(&pool, "Reparto").await;
    // A fixed working day (a Wednesday, no company holiday): the pattern
    // skips holidays, so the company's own today could land on one.
    let today_text = "2026-12-09";
    let today = date(today_text);
    let holidays = crate::leaves::holidays::ssr::between(
        &mut pool.acquire().await.unwrap(),
        DEMO_ORG_ID,
        today,
        today,
    )
    .await
    .unwrap();
    assert!(holidays.is_empty(), "{today} must not be a holiday");
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, pattern_id, today_text),
    )
    .await
    .unwrap();

    // A draft reaches neither the week of the grid nor the clock of the
    // person.
    let user = as_user(Role::Employee, ana);
    let (start, end) = super::schedule::week_of(today);
    let range = ssr::range(&pool, &user, start, end).await.unwrap();
    assert!(
        range.day(ana, today).unwrap().shifts.is_empty(),
        "a draft does not reach the person"
    );
    let line = crate::attendance::clock::ssr::shift_of(&pool, DEMO_ORG_ID, ana, today)
        .await
        .unwrap();
    assert!(line.is_none());

    // Published, both show it with every range of the shift.
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    let range = ssr::range(&pool, &user, start, end).await.unwrap();
    assert_eq!((range.start, range.end), (start, end));
    // The pattern repeats every three days: the week shows the days it
    // fills, starting with today.
    let own = range.day(ana, today).unwrap();
    assert_eq!(own.shifts.len(), 1, "{own:?}");
    assert_eq!(own.employee_id, ana);
    assert_eq!(own.shifts[0].id, manana);
    assert_eq!(own.shifts[0].ranges.label(), "09:00 a 17:00");
    let line = crate::attendance::clock::ssr::shift_of(&pool, DEMO_ORG_ID, ana, today)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.text(), "Mañana · 09:00 a 17:00");

    // A manual entry of the date wins there too: the same one place.
    let tarde = shift_id(&pool, "Tarde").await;
    let mut input = shift_entry(ana, tarde, today_text);
    input.details.include_holidays = true;
    ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &input)
        .await
        .unwrap();
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    let line = crate::attendance::clock::ssr::shift_of(&pool, DEMO_ORG_ID, ana, today)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.text(), "Tarde · 14:00 a 22:00");

    // The legacy rows of the old grid (`shift_assignments`) keep resolving
    // as published manual entries, so nothing written before is lost.
    sqlx::query(
        "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .bind(today)
    .bind(manana)
    .execute(&pool)
    .await
    .unwrap();
    let range = ssr::range_for(&pool, DEMO_ORG_ID, View::Admin, today, today)
        .await
        .unwrap();
    let cell = range.day(ana, today).unwrap();
    assert_eq!(cell.shifts.len(), 2, "the legacy row is a manual entry too");
    assert_eq!(cell.conflicts, vec![Conflict::Overlap]);
}

// ---------------------------------------------------------------------------
// Review findings of the schedule model (R1-001, R3-002 to R3-005)
// ---------------------------------------------------------------------------

/// The shift of `employee_id`'s published day, as the person reads it.
async fn own_day(pool: &sqlx::PgPool, employee_id: Uuid, day: &str) -> DaySchedule {
    let (_, _, range) = week_of(pool, View::Person(employee_id), day).await;
    let cell = range.day(employee_id, date(day)).cloned().unwrap();
    // The line under the Reloj reads the same day.
    let line = ssr::day_of(pool, DEMO_ORG_ID, employee_id, date(day))
        .await
        .unwrap();
    assert_eq!(line.shifts, cell.shifts, "the clock and the week agree");
    cell
}

/// The names of the shifts of a day, in order.
fn names(day: &DaySchedule) -> Vec<String> {
    day.shifts.iter().map(|shift| shift.name.clone()).collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_leader_counts_only_the_drafts_of_their_own_team(pool: sqlx::PgPool) {
    let manager = employee(&pool, "jefe@nexo.test", "Diego", None).await;
    let report = employee(&pool, "ana@nexo.test", "Ana", Some(manager)).await;
    let outsider = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(report, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(outsider, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::assign_rest(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &rest_entry(outsider, "2026-12-10"),
    )
    .await
    .unwrap();

    let (_, _, team) = week_of(&pool, View::Team(manager), "2026-12-09").await;
    assert_eq!(team.drafts, 1, "only the change of their own report");
    let (_, _, company) = week_of(&pool, View::Admin, "2026-12-09").await;
    assert_eq!(company.drafts, 3, "RR.HH. counts the whole company");
    let (_, _, own) = week_of(&pool, View::Person(report), "2026-12-09").await;
    assert_eq!(own.drafts, 0, "the person is never told");
}

#[sqlx::test(migrations = "./migrations")]
async fn assigning_the_same_thing_twice_stores_it_once(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let pattern_id = pattern(&pool, "Doble envío").await;
    let mut weekly = shift_entry(ana, manana, "2026-12-09");
    weekly.details.frequency = "weekly".into();

    // A double submit (or a retry after a timeout that did commit) writes
    // the rule once and reports nothing new the second time.
    assert_eq!(
        ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &weekly)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &weekly)
            .await
            .unwrap(),
        0
    );
    let rest = rest_entry(ana, "2026-12-10");
    assert_eq!(
        ssr::assign_rest(&pool, DEMO_ORG_ID, View::Admin, &rest)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ssr::assign_rest(&pool, DEMO_ORG_ID, View::Admin, &rest)
            .await
            .unwrap(),
        0
    );
    let empty = DayClearInput {
        employee_ids: vec![ana.to_string()],
        date: "2026-12-11".into(),
    };
    assert_eq!(
        ssr::clear_day(&pool, DEMO_ORG_ID, View::Admin, &empty)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ssr::clear_day(&pool, DEMO_ORG_ID, View::Admin, &empty)
            .await
            .unwrap(),
        0
    );
    let cycle = pattern_entry(ana, pattern_id, "2026-12-28");
    assert_eq!(
        ssr::assign_pattern(&pool, DEMO_ORG_ID, View::Admin, &cycle)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ssr::assign_pattern(&pool, DEMO_ORG_ID, View::Admin, &cycle)
            .await
            .unwrap(),
        0
    );
    // The same person twice in one request is one row too.
    let mut twice = shift_entry(ana, manana, "2026-12-14");
    twice.employee_ids = vec![ana.to_string(), ana.to_string()];
    assert_eq!(
        ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &twice)
            .await
            .unwrap(),
        1
    );
    assert_eq!(stored(&pool).await, (4, 1));
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 5);

    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert_eq!(names(&cell), ["Mañana"]);
    assert_eq!(cell.minutes(), 480);
    assert!(cell.conflicts.is_empty(), "{cell:?}");

    // Once published, the same assignment is still not a second rule.
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    assert_eq!(
        ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &weekly)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        ssr::assign_pattern(&pool, DEMO_ORG_ID, View::Admin, &cycle)
            .await
            .unwrap(),
        0
    );
    assert_eq!(stored(&pool).await, (4, 1));
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_same_shift_twice_on_a_day_is_one_shift(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let beto = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    // Ana: the legacy row of the old grid and a new entry for that shift.
    sqlx::query(
        "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
         VALUES ($1, $2, '2026-12-09', $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .bind(manana)
    .execute(&pool)
    .await
    .unwrap();
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    // Beto: two patterns that both put that shift on the same day.
    for name in ["Primera", "Segunda"] {
        let id = pattern(&pool, name).await;
        ssr::assign_pattern(
            &pool,
            DEMO_ORG_ID,
            View::Admin,
            &pattern_entry(beto, id, "2026-12-09"),
        )
        .await
        .unwrap();
    }
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();

    for person in [ana, beto] {
        for cell in [
            admin_cell(&pool, person, "2026-12-09").await,
            own_day(&pool, person, "2026-12-09").await,
        ] {
            assert_eq!(names(&cell), ["Mañana"], "{cell:?}");
            assert_eq!(cell.minutes(), 480);
            assert!(cell.conflicts.is_empty(), "not an overlap: {cell:?}");
        }
    }
    let (_, _, range) = week_of(&pool, View::Admin, "2026-12-09").await;
    assert_eq!(range.conflicts, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_archived_shift_or_pattern_is_not_assigned(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let pattern_id = pattern(&pool, "Vieja").await;
    catalog::set_archived(&pool, DEMO_ORG_ID, &manana.to_string(), true)
        .await
        .unwrap();
    catalog::set_pattern_archived(&pool, DEMO_ORG_ID, &pattern_id.to_string(), true)
        .await
        .unwrap();
    let before = snapshot(&pool).await;

    assert_eq!(
        said(
            ssr::assign_shift(
                &pool,
                DEMO_ORG_ID,
                View::Admin,
                &shift_entry(ana, manana, "2026-12-09")
            )
            .await
        ),
        super::schedule::SHIFT_ARCHIVED
    );
    assert_eq!(
        said(
            ssr::assign_pattern(
                &pool,
                DEMO_ORG_ID,
                View::Admin,
                &pattern_entry(ana, pattern_id, "2026-12-09")
            )
            .await
        ),
        super::schedule::PATTERN_ARCHIVED
    );
    assert_eq!(snapshot(&pool).await, before, "a refusal writes nothing");
    assert!(admin_cell(&pool, ana, "2026-12-09").await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn an_edit_keeps_the_published_version_visible_until_it_is_published(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let tarde = shift_id(&pool, "Tarde").await;
    let pattern_id = pattern(&pool, "Reparto").await;
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, pattern_id, "2026-12-28"),
    )
    .await
    .unwrap();
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();

    let entry: Uuid = sqlx::query_scalar("SELECT id FROM shift_entry_rules WHERE tenant_id = $1")
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
    let assignment: Uuid =
        sqlx::query_scalar("SELECT id FROM shift_pattern_assignments WHERE tenant_id = $1")
            .bind(DEMO_ORG_ID)
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut details = shift_entry(ana, tarde, "2026-12-09").details;
    details.include_holidays = true;
    ssr::update_shift_entry(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &entry.to_string(),
        &details,
    )
    .await
    .unwrap();
    // The assignment now starts a day later: the 28th is no longer covered.
    let moved = PatternAssignmentDetails {
        pattern_id: pattern_id.to_string(),
        start_date: "2026-12-29".into(),
        repeat: true,
        until: String::new(),
        include_holidays: false,
    };
    ssr::update_pattern_assignment(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &assignment.to_string(),
        &moved,
    )
    .await
    .unwrap();

    // RR.HH. sees the edits, as drafts…
    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert_eq!(names(&cell), ["Tarde"]);
    assert!(cell.draft);
    let cell = admin_cell(&pool, ana, "2026-12-28").await;
    assert!(cell.is_empty(), "{cell:?}");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 2);
    // …and the person keeps what was published, never an empty day.
    let own = own_day(&pool, ana, "2026-12-09").await;
    assert_eq!(names(&own), ["Mañana"]);
    assert!(!own.draft);
    assert_eq!(names(&own_day(&pool, ana, "2026-12-28").await), ["Mañana"]);

    // Publishing swaps them: the edit replaces the published version.
    assert_eq!(
        ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap(),
        2
    );
    assert_eq!(names(&own_day(&pool, ana, "2026-12-09").await), ["Tarde"]);
    assert!(own_day(&pool, ana, "2026-12-28").await.is_empty());
    assert_eq!(names(&own_day(&pool, ana, "2026-12-29").await), ["Mañana"]);
    assert_eq!(stored(&pool).await, (1, 1), "the old versions are gone");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);
}

/// R3-004, documented as it is today (a product decision is pending): the
/// cycle of a pattern and the hours of a shift are read live, so editing
/// them in the repository changes what a person with a PUBLISHED
/// assignment sees, without any draft or publication.
#[sqlx::test(migrations = "./migrations")]
async fn today_a_repository_edit_reaches_the_person_without_publishing(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let tarde = shift_id(&pool, "Tarde").await;
    let pattern_id = pattern(&pool, "En vivo").await;
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, pattern_id, "2026-12-28"),
    )
    .await
    .unwrap();
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    let own = own_day(&pool, ana, "2026-12-28").await;
    assert_eq!(names(&own), ["Mañana"]);
    assert_eq!(own.shifts[0].ranges.label(), "09:00 a 17:00");

    // The pattern's first day changes in its editor: the person sees it now.
    catalog::update_pattern(
        &pool,
        DEMO_ORG_ID,
        &pattern_id.to_string(),
        &PatternInput {
            name: "En vivo".into(),
            description: String::new(),
            days: vec![
                PatternDayInput::of(tarde),
                PatternDayInput::rest(),
                PatternDayInput::of(manana),
            ],
        },
    )
    .await
    .unwrap();
    let own = own_day(&pool, ana, "2026-12-28").await;
    assert_eq!(names(&own), ["Tarde"]);
    assert!(!own.draft);
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);

    // The shift's hours change in the repository: the person sees them now.
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &tarde.to_string(),
        &super::types::ShiftInput {
            name: "Tarde".into(),
            color: "warning".into(),
            ranges: vec![RangeInput::new("15:00", "23:00")],
            description: String::new(),
        },
    )
    .await
    .unwrap();
    let own = own_day(&pool, ana, "2026-12-28").await;
    assert_eq!(own.shifts[0].ranges.label(), "15:00 a 23:00");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);
}

/// The id of `employee_id`'s only stored entry.
async fn entry_of(pool: &sqlx::PgPool, employee_id: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM shift_entry_rules WHERE employee_id = $1")
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn every_day_names_the_rules_behind_it(pool: sqlx::PgPool) {
    use super::schedule::{EntryKind, Frequency, RuleOrigin};
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let beto = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let pattern_id = pattern(&pool, "Rotativa").await;
    let mut weekly = shift_entry(ana, manana, "2026-12-09");
    weekly.details.frequency = "weekly".into();
    ssr::assign_shift(&pool, DEMO_ORG_ID, View::Admin, &weekly)
        .await
        .unwrap();
    let entry = entry_of(&pool, ana).await;
    let mut cycle = pattern_entry(ana, pattern_id, "2026-12-14");
    cycle.details.until = "2027-01-31".into();
    cycle.details.include_holidays = true;
    ssr::assign_pattern(&pool, DEMO_ORG_ID, View::Admin, &cycle)
        .await
        .unwrap();
    let assignment: Uuid = sqlx::query_scalar("SELECT id FROM shift_pattern_assignments")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
         VALUES ($1, $2, '2026-12-09', $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(beto)
    .bind(manana)
    .execute(&pool)
    .await
    .unwrap();

    // A manual entry: its row, its kind and repetition, and that it is a
    // draft.
    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert_eq!(cell.rules.len(), 1);
    let rule = &cell.rules[0];
    assert_eq!(
        rule.origin,
        RuleOrigin::Entry {
            id: entry,
            kind: EntryKind::Shift,
            frequency: Frequency::Weekly,
        }
    );
    assert_eq!(rule.id(), Some(entry));
    assert_eq!((rule.start, rule.until), (date("2026-12-09"), None));
    assert!(!rule.include_holidays);
    assert!(rule.draft);
    assert_eq!(rule.shift.as_ref().unwrap().name, "Mañana");
    assert!(cell.removed.is_empty());

    // A pattern day: which pattern, its repetition and holidays, and the
    // day of the cycle (the 15th is day 2, a rest; the 17th starts again).
    let cell = admin_cell(&pool, ana, "2026-12-15").await;
    assert!(cell.rest);
    let expected = |day: usize| RuleOrigin::Pattern {
        id: assignment,
        pattern_id,
        name: "Rotativa".into(),
        repeat: true,
        day,
        length: 3,
    };
    assert_eq!(cell.rules.len(), 1);
    assert_eq!(cell.rules[0].origin, expected(2));
    assert_eq!(cell.rules[0].until, Some(date("2027-01-31")));
    assert!(cell.rules[0].include_holidays);
    assert!(cell.rules[0].draft);
    assert!(cell.rules[0].shift.is_none(), "a rest day has no shift");
    let cell = admin_cell(&pool, ana, "2026-12-17").await;
    assert_eq!(cell.rules[0].origin, expected(1));
    assert_eq!(cell.rules[0].shift.as_ref().unwrap().name, "Mañana");
    // The weekly entry wins its own Wednesday over the pattern.
    let cell = admin_cell(&pool, ana, "2026-12-16").await;
    assert_eq!(cell.rules[0].id(), Some(entry));

    // A legacy row of the old grid has no row to act on, and is published.
    let cell = admin_cell(&pool, beto, "2026-12-09").await;
    assert_eq!(cell.rules[0].origin, RuleOrigin::Legacy);
    assert_eq!(cell.rules[0].id(), None);
    assert!(!cell.rules[0].draft);

    // Published, the person's own day names the same rule.
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    let own = own_day(&pool, ana, "2026-12-09").await;
    assert_eq!(own.rules[0].id(), Some(entry));
    assert!(!own.rules[0].draft);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_change_is_published_discarded_or_deleted_one_at_a_time(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    let beto = employee(&pool, "beto@nexo.test", "Beto", None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let tarde = shift_id(&pool, "Tarde").await;
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(beto, manana, "2026-12-09"),
    )
    .await
    .unwrap();
    let (ana_entry, beto_entry) = (entry_of(&pool, ana).await, entry_of(&pool, beto).await);

    // "Publicar turno": only that change goes out, and a retry is a no-op.
    assert_eq!(
        ssr::publish_change(&pool, DEMO_ORG_ID, View::Admin, &ana_entry.to_string())
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ssr::publish_change(&pool, DEMO_ORG_ID, View::Admin, &ana_entry.to_string())
            .await
            .unwrap(),
        0
    );
    assert_eq!(names(&own_day(&pool, ana, "2026-12-09").await), ["Mañana"]);
    assert!(own_day(&pool, beto, "2026-12-09").await.is_empty());
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);

    // Discarding a new rule makes it disappear.
    assert_eq!(
        ssr::discard_change(&pool, DEMO_ORG_ID, View::Admin, &beto_entry.to_string())
            .await
            .unwrap(),
        1
    );
    assert!(admin_cell(&pool, beto, "2026-12-09").await.is_empty());
    assert_eq!(stored(&pool).await, (1, 0));
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);

    // Discarding an edit falls back to the published version.
    let mut details = shift_entry(ana, tarde, "2026-12-09").details;
    details.include_holidays = true;
    ssr::update_shift_entry(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &ana_entry.to_string(),
        &details,
    )
    .await
    .unwrap();
    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert_eq!(names(&cell), ["Tarde"]);
    let draft = cell.rules[0].id().unwrap();
    assert_ne!(draft, ana_entry, "the edit is its own draft");
    assert_eq!(
        ssr::discard_change(&pool, DEMO_ORG_ID, View::Admin, &draft.to_string())
            .await
            .unwrap(),
        1
    );
    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert_eq!(names(&cell), ["Mañana"]);
    assert!(!cell.draft);
    assert_eq!(cell.rules[0].id(), Some(ana_entry));
    assert_eq!(names(&own_day(&pool, ana, "2026-12-09").await), ["Mañana"]);
    assert_eq!(stored(&pool).await, (1, 0));

    // Deleting a published entry is a draft: the person keeps it.
    ssr::delete_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &ana_entry.to_string())
        .await
        .unwrap();
    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert!(cell.is_empty() && cell.rules.is_empty(), "{cell:?}");
    assert!(cell.draft);
    assert_eq!(cell.removed.len(), 1);
    assert_eq!(cell.removed[0].shift.as_ref().unwrap().name, "Mañana");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
    assert_eq!(names(&own_day(&pool, ana, "2026-12-09").await), ["Mañana"]);
    // Deleting it again changes nothing.
    ssr::delete_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &ana_entry.to_string())
        .await
        .unwrap();
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
    // Discarding the deletion brings it back for RR.HH.
    let removal = admin_cell(&pool, ana, "2026-12-09").await.removed[0]
        .id()
        .unwrap();
    assert_eq!(
        ssr::discard_change(&pool, DEMO_ORG_ID, View::Admin, &removal.to_string())
            .await
            .unwrap(),
        1
    );
    let cell = admin_cell(&pool, ana, "2026-12-09").await;
    assert_eq!(names(&cell), ["Mañana"]);
    assert!(cell.removed.is_empty() && !cell.draft);
    // Deleted again and published (that one change): gone for everybody.
    ssr::delete_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &ana_entry.to_string())
        .await
        .unwrap();
    let removal = admin_cell(&pool, ana, "2026-12-09").await.removed[0]
        .id()
        .unwrap();
    assert_eq!(
        ssr::publish_change(&pool, DEMO_ORG_ID, View::Admin, &removal.to_string())
            .await
            .unwrap(),
        1
    );
    assert!(own_day(&pool, ana, "2026-12-09").await.is_empty());
    assert!(admin_cell(&pool, ana, "2026-12-09")
        .await
        .removed
        .is_empty());
    assert_eq!(stored(&pool).await, (0, 0));

    // A rule never published simply goes away when deleted.
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(beto, tarde, "2026-12-10"),
    )
    .await
    .unwrap();
    let fresh = entry_of(&pool, beto).await;
    ssr::delete_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &fresh.to_string())
        .await
        .unwrap();
    assert_eq!(stored(&pool).await, (0, 0));
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 0);

    // Deleting the pending edit of a published entry deletes the entry.
    ssr::assign_shift(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &shift_entry(ana, manana, "2026-12-11"),
    )
    .await
    .unwrap();
    ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap();
    let published = entry_of(&pool, ana).await;
    details.date = "2026-12-11".into();
    ssr::update_shift_entry(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &published.to_string(),
        &details,
    )
    .await
    .unwrap();
    let draft = admin_cell(&pool, ana, "2026-12-11").await.rules[0]
        .id()
        .unwrap();
    ssr::delete_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &draft.to_string())
        .await
        .unwrap();
    let cell = admin_cell(&pool, ana, "2026-12-11").await;
    assert!(cell.is_empty());
    assert_eq!(cell.removed[0].shift.as_ref().unwrap().name, "Mañana");
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
    assert_eq!(names(&own_day(&pool, ana, "2026-12-11").await), ["Mañana"]);
    assert_eq!(
        ssr::publish(&pool, DEMO_ORG_ID, View::Admin).await.unwrap(),
        1
    );
    assert!(own_day(&pool, ana, "2026-12-11").await.is_empty());
    assert_eq!(stored(&pool).await, (0, 0));

    // A pattern assignment is published and discarded the same way.
    let pattern_id = pattern(&pool, "Una vez").await;
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, pattern_id, "2026-12-28"),
    )
    .await
    .unwrap();
    let assignment = admin_cell(&pool, ana, "2026-12-28").await.rules[0]
        .id()
        .unwrap();
    assert_eq!(
        ssr::discard_change(&pool, DEMO_ORG_ID, View::Admin, &assignment.to_string())
            .await
            .unwrap(),
        1
    );
    assert!(admin_cell(&pool, ana, "2026-12-28").await.is_empty());
    assert_eq!(stored(&pool).await, (0, 0));

    // Unknown ids are refused with one message and change nothing.
    let before = snapshot(&pool).await;
    for raw in [Uuid::new_v4().to_string(), "no-es-un-id".to_string()] {
        assert_eq!(
            said(ssr::delete_shift_entry(&pool, DEMO_ORG_ID, View::Admin, &raw).await),
            ENTRY_NOT_FOUND
        );
        assert_eq!(
            said(ssr::publish_change(&pool, DEMO_ORG_ID, View::Admin, &raw).await),
            ENTRY_NOT_FOUND
        );
        assert_eq!(
            said(ssr::discard_change(&pool, DEMO_ORG_ID, View::Admin, &raw).await),
            ENTRY_NOT_FOUND
        );
    }
    assert_eq!(snapshot(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_deletes_publishes_or_discards_one_change(pool: sqlx::PgPool) {
    use super::assignment::{DeleteShiftEntry, DiscardScheduleChange, PublishScheduleChange};
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "rrhh@nexo.test", "Clara", Role::Admin).await;
    let manana = shift_id(&pool, "Mañana").await;
    for day in ["2026-12-09", "2026-12-10"] {
        ssr::assign_shift(
            &pool,
            DEMO_ORG_ID,
            View::Admin,
            &shift_entry(ana, manana, day),
        )
        .await
        .unwrap();
    }
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM shift_entry_rules ORDER BY start_date")
        .fetch_all(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());

    let employee = login(&app, "ana@nexo.test").await;
    let before = snapshot(&pool).await;
    for path in [
        DeleteShiftEntry::PATH,
        PublishScheduleChange::PATH,
        DiscardScheduleChange::PATH,
    ] {
        let body = form_body(&[("id", &ids[0].to_string())]);
        let (status, _, said) = post(&app, path, &body, Some(&employee)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        assert!(said.contains(DENIED), "{path}: {said}");
    }
    assert_eq!(snapshot(&pool).await, before, "a refusal writes nothing");
    assert!(own_day(&pool, ana, "2026-12-09").await.is_empty());

    let admin = login(&app, "rrhh@nexo.test").await;
    let body = form_body(&[("id", &ids[0].to_string())]);
    let (status, _, said) = post(&app, PublishScheduleChange::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"));
    assert_eq!(names(&own_day(&pool, ana, "2026-12-09").await), ["Mañana"]);
    let body = form_body(&[("id", &ids[1].to_string())]);
    let (status, _, said) = post(&app, DiscardScheduleChange::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"));
    let body = form_body(&[("id", &ids[0].to_string())]);
    let (status, _, said) = post(&app, DeleteShiftEntry::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert_eq!(names(&own_day(&pool, ana, "2026-12-09").await), ["Mañana"]);
    assert_eq!(ssr::draft_count(&pool, DEMO_ORG_ID, None).await.unwrap(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn removing_an_assigned_pattern_says_it_was_archived(pool: sqlx::PgPool) {
    use super::server::DeleteShiftPattern;
    let ana = employee(&pool, "ana@nexo.test", "Ana", None).await;
    user_with_legajo(&pool, "rrhh@nexo.test", "Clara", Role::Admin).await;
    let assigned = pattern(&pool, "Asignada").await;
    let unused = pattern(&pool, "Libre").await;
    ssr::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &pattern_entry(ana, assigned, "2026-12-28"),
    )
    .await
    .unwrap();
    let listed = |name: &'static str| {
        let pool = pool.clone();
        async move {
            catalog::list_patterns(&pool, DEMO_ORG_ID)
                .await
                .unwrap()
                .into_iter()
                .find(|pattern| pattern.name == name)
        }
    };
    assert!(listed("Asignada").await.unwrap().in_use);
    assert!(!listed("Libre").await.unwrap().in_use);

    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;
    let body = form_body(&[("id", &assigned.to_string())]);
    let (status, _, said) = post(&app, DeleteShiftPattern::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "\"Archived\""));
    let kept = listed("Asignada").await.unwrap();
    assert!(kept.archived && kept.in_use);
    assert_eq!(
        names(&admin_cell(&pool, ana, "2026-12-28").await),
        ["Mañana"]
    );
    let body = form_body(&[("id", &unused.to_string())]);
    let (status, _, said) = post(&app, DeleteShiftPattern::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "\"Deleted\""));
    assert!(listed("Libre").await.is_none());
}

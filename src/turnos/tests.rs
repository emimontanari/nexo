//! Rules of the "Repositorio de turnos" (S10 and S14 of
//! `odd/tasks/asistencia.md`), on the database and through the real
//! server-fn endpoints: what a shift stores (colour, one or more ranges,
//! description), the case-insensitive name, the night range, the refused
//! equal and overlapping ranges, removing (deleted or archived) and
//! restoring, the admin guard, the tenant scope, and the readers that show a
//! shift's hours (`/panel/turnos`, the Reloj, the assign list).
//!
//! No test depends on the machine's date, time of day or year: the days
//! used come from the company's clock and every expected text is fixed.

use axum::body::{to_bytes, Body};
use axum::http::{
    header::{ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use chrono::{Datelike, Days, NaiveDate, NaiveTime};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::server::ssr as catalog;
use super::server::{
    AdminShiftTemplates, CreateShiftTemplate, DeleteShiftTemplate, RestoreShiftTemplate,
    UpdateShiftTemplate,
};
use super::types::*;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;

const PASSWORD: &str = "turnos-pass-123";
const DENIED: &str = "No tenés permisos para esta acción.";

// ---------------------------------------------------------------------------
// Seeding
// ---------------------------------------------------------------------------

/// A legajo of the demo organization; returns its id.
async fn employee(pool: &sqlx::PgPool, email: &str, first: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, $2, 'Prueba', $3, 'Analista', '2024-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first)
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A user of the demo organization with a legajo; returns the legajo.
async fn user_with_legajo(pool: &sqlx::PgPool, email: &str, first: &str, role: Role) -> Uuid {
    let employee_id = employee(pool, email, first).await;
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

/// Another organization, so a name free there proves the scope.
async fn other_org(pool: &sqlx::PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Turnos B', 'turnos-b') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The day it is in the company's zone (never the machine's).
async fn company_today(pool: &sqlx::PgPool) -> NaiveDate {
    crate::leaves::clock::today(pool, DEMO_ORG_ID)
        .await
        .unwrap()
}

/// The Monday of `date`'s week.
fn monday_of(date: NaiveDate) -> NaiveDate {
    date.checked_sub_days(Days::new(date.weekday().num_days_from_monday() as u64))
        .unwrap()
}

fn time(text: &str) -> NaiveTime {
    NaiveTime::parse_from_str(text, "%H:%M").unwrap()
}

/// A shift with one range and no description.
fn input(name: &str, color: &str, start: &str, end: &str) -> ShiftInput {
    split(name, color, &[(start, end)])
}

/// A shift with these ranges, in order, and no description.
fn split(name: &str, color: &str, ranges: &[(&str, &str)]) -> ShiftInput {
    ShiftInput {
        name: name.into(),
        color: color.into(),
        ranges: ranges
            .iter()
            .map(|(start, end)| RangeInput::new(*start, *end))
            .collect(),
        description: String::new(),
    }
}

/// `input` with a description.
fn described(mut input: ShiftInput, description: &str) -> ShiftInput {
    input.description = description.into();
    input
}

fn range(start: &str, end: &str) -> ShiftRange {
    ShiftRange {
        start: time(start),
        end: time(end),
    }
}

/// The outcome as the page would show it: `ok` or the error's message.
fn said<T>(result: Result<T, ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => error_text(&err),
    }
}

/// The id of the seeded template `name`.
async fn template_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM shifts WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Every stored column of every shift and of every extra range, in a
/// stable order: a write that a refusal must not leave behind changes it.
async fn snapshot(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT * FROM ( \
           SELECT concat_ws('|', 'shift', tenant_id, id, name, color, start_time, end_time, \
                            description, archived_at IS NOT NULL) AS line FROM shifts \
           UNION ALL \
           SELECT concat_ws('|', 'range', tenant_id, shift_id, position, start_time, end_time) \
           FROM shift_ranges \
         ) rows ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The extra ranges stored for `id` (position, start, end, tenant).
async fn extra_ranges(pool: &sqlx::PgPool, id: Uuid) -> Vec<(i32, NaiveTime, NaiveTime, Uuid)> {
    sqlx::query_as(
        "SELECT position, start_time, end_time, tenant_id FROM shift_ranges \
         WHERE shift_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The listed template named `name`.
async fn listed(pool: &sqlx::PgPool, name: &str) -> ShiftTemplate {
    catalog::list(pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .find(|template| template.name == name)
        .unwrap_or_else(|| panic!("{name} is not listed"))
}

// ---------------------------------------------------------------------------
// HTTP helpers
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

async fn page(app: &axum::Router, path: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(ACCEPT, "text/html")
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    (status, text(response).await)
}

/// The form fields of `input`, as the browser's server-fn call sends them
/// (`input[ranges][0][start]`, …), with `prefix` fields first.
fn input_fields(prefix: &[(&str, &str)], input: &ShiftInput) -> String {
    let mut pairs: Vec<(String, String)> = prefix
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    pairs.push(("input[name]".into(), input.name.clone()));
    pairs.push(("input[color]".into(), input.color.clone()));
    for (index, range) in input.ranges.iter().enumerate() {
        pairs.push((
            format!("input[ranges][{index}][start]"),
            range.start.clone(),
        ));
        pairs.push((format!("input[ranges][{index}][end]"), range.end.clone()));
    }
    pairs.push(("input[description]".into(), input.description.clone()));
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    form_body(&borrowed)
}

fn create_body(name: &str, color: &str, start: &str, end: &str) -> String {
    input_fields(&[], &input(name, color, start, end))
}

// ---------------------------------------------------------------------------
// S10/S14: what a shift stores
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn create_stores_the_colour_and_the_hours(pool: sqlx::PgPool) {
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("  Guardia tarde ", "neutral", "08:15", "16:45"),
    )
    .await
    .unwrap();
    let row: (String, String, NaiveTime, NaiveTime, String, Uuid) = sqlx::query_as(
        "SELECT name, color, start_time, end_time, description, tenant_id FROM shifts \
         WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "Guardia tarde".to_owned(),
            "neutral".to_owned(),
            time("08:15"),
            time("16:45"),
            String::new(),
            DEMO_ORG_ID
        )
    );
    assert!(extra_ranges(&pool, id).await.is_empty(), "one range only");

    let template = listed(&pool, "Guardia tarde").await;
    assert_eq!(template.color, "neutral");
    assert_eq!(template.ranges, ShiftRanges(vec![range("08:15", "16:45")]));
    assert_eq!(template.ranges.dashed(), "08:15 - 16:45");
    assert_eq!(template.ranges.scheduled(), "08h 30m programadas");
    assert_eq!(template.description, "");
    assert!(!template.archived);
    assert!(!template.in_use);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_split_shift_is_stored_and_listed_with_both_ranges_and_its_total(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;

    // Through the endpoint, as the panel sends it.
    let partido = described(
        split(
            "Partido",
            "success",
            &[("09:00", "13:00"), ("14:00", "18:00")],
        ),
        "  Cubre la caja al mediodía ",
    );
    let body = input_fields(&[], &partido);
    let (status, _, text) = post(&app, CreateShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let id = Uuid::parse_str(text.trim_matches('"')).unwrap();

    // The first range is the row's own; the second one is an extra range
    // of the same company.
    let row: (NaiveTime, NaiveTime, String) =
        sqlx::query_as("SELECT start_time, end_time, description FROM shifts WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        row,
        (
            time("09:00"),
            time("13:00"),
            "Cubre la caja al mediodía".to_owned()
        )
    );
    assert_eq!(
        extra_ranges(&pool, id).await,
        [(2, time("14:00"), time("18:00"), DEMO_ORG_ID)]
    );

    // Listed (also over HTTP) with both ranges, the description and the
    // sum of the ranges.
    let (status, _, text) = post(&app, AdminShiftTemplates::PATH, "", Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("Cubre la caja al mediodía"), "{text}");
    assert!(
        text.contains("14:00:00") && text.contains("18:00:00"),
        "{text}"
    );
    let template = listed(&pool, "Partido").await;
    assert_eq!(
        template.ranges,
        ShiftRanges(vec![range("09:00", "13:00"), range("14:00", "18:00")])
    );
    assert_eq!(template.ranges.scheduled(), "08h 00m programadas");
    assert_eq!(template.ranges.dashed(), "09:00 - 13:00 · 14:00 - 18:00");
    assert_eq!(template.description, "Cubre la caja al mediodía");
    assert_eq!(template.color, "success");

    // Editing it to three ranges (the last one overnight) replaces them…
    let three = split(
        "Partido",
        "success",
        &[("06:00", "08:00"), ("12:00", "14:00"), ("22:00", "01:00")],
    );
    let body = input_fields(&[("id", &id.to_string())], &three);
    let (status, _, text) = post(&app, UpdateShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        extra_ranges(&pool, id).await,
        [
            (2, time("12:00"), time("14:00"), DEMO_ORG_ID),
            (3, time("22:00"), time("01:00"), DEMO_ORG_ID)
        ]
    );
    let template = listed(&pool, "Partido").await;
    assert_eq!(template.ranges.scheduled(), "07h 00m programadas");
    assert_eq!(template.description, "", "the description was cleared");

    // …and back to one leaves no extra range behind.
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &id.to_string(),
        &input("Partido", "success", "10:00", "18:00"),
    )
    .await
    .unwrap();
    assert!(extra_ranges(&pool, id).await.is_empty());
    assert_eq!(
        listed(&pool, "Partido").await.ranges,
        ShiftRanges(vec![range("10:00", "18:00")])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn duplicate_names_are_refused_ignoring_case_and_tenant(pool: sqlx::PgPool) {
    let before = snapshot(&pool).await;
    // "Mañana" is seeded by migration 0006.
    for name in ["  mañana ", "MAÑANA", "Mañana"] {
        assert_eq!(
            said(
                catalog::create(
                    &pool,
                    DEMO_ORG_ID,
                    &input(name, "success", "08:00", "16:00")
                )
                .await
            ),
            NAME_TAKEN,
            "{name}"
        );
    }
    assert_eq!(snapshot(&pool).await, before, "refusals write nothing");

    // Renaming another shift to a taken name is refused too; keeping its
    // own name (in another case) is not a clash.
    let tarde = template_id(&pool, "Tarde").await.to_string();
    assert_eq!(
        said(
            catalog::update(
                &pool,
                DEMO_ORG_ID,
                &tarde,
                &input(" MAÑANA ", "brand", "14:00", "22:00")
            )
            .await
        ),
        NAME_TAKEN
    );
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &tarde,
        &input("TARDE", "warning", "14:00", "22:00"),
    )
    .await
    .unwrap();
    assert_eq!(listed(&pool, "TARDE").await.color, "warning");

    // The same name is free in another company, and its list stays its own.
    let other = other_org(&pool).await;
    catalog::create(&pool, other, &input("Mañana", "brand", "09:00", "17:00"))
        .await
        .unwrap();
    let names: Vec<String> = catalog::list(&pool, other)
        .await
        .unwrap()
        .into_iter()
        .map(|template| template.name)
        .collect();
    assert_eq!(names, ["Mañana"]);
    assert_eq!(
        catalog::list(&pool, DEMO_ORG_ID)
            .await
            .unwrap()
            .iter()
            .filter(|template| template.name == "Mañana")
            .count(),
        1,
        "the demo catalog keeps only its own"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_equal_range_is_refused_in_any_range_and_a_night_shift_round_trips(pool: sqlx::PgPool) {
    let before = snapshot(&pool).await;
    for bad in [
        input("Refuerzo", "brand", "10:00", "10:00"),
        split(
            "Refuerzo",
            "brand",
            &[("10:00", "10:00"), ("14:00", "18:00")],
        ),
        split(
            "Refuerzo",
            "brand",
            &[("09:00", "13:00"), ("14:00", "14:00")],
        ),
    ] {
        assert_eq!(
            said(catalog::create(&pool, DEMO_ORG_ID, &bad).await),
            SAME_START_END,
            "{bad:?}"
        );
    }
    assert_eq!(snapshot(&pool).await, before, "the refusals write nothing");

    // 22:00–06:00 ends the next day: valid, 8 hours.
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("Nocturno", "done", "22:00", "06:00"),
    )
    .await
    .unwrap();
    let template = listed(&pool, "Nocturno").await;
    assert_eq!(template.ranges, ShiftRanges(vec![range("22:00", "06:00")]));
    assert_eq!(template.ranges.dashed(), "22:00 - 06:00");
    assert_eq!(template.ranges.scheduled(), "08h 00m programadas");
    assert_eq!(template.color, "done");

    // Editing it to another overnight range keeps its total.
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &id.to_string(),
        &input("Nocturno", "done", "23:00", "07:00"),
    )
    .await
    .unwrap();
    let template = listed(&pool, "Nocturno").await;
    assert_eq!(template.ranges, ShiftRanges(vec![range("23:00", "07:00")]));
    assert_eq!(template.ranges.scheduled(), "08h 00m programadas");

    // Editing it with an equal range, first or second, is refused and
    // changes nothing.
    let before = snapshot(&pool).await;
    for bad in [
        input("Nocturno", "done", "07:00", "07:00"),
        split(
            "Nocturno",
            "done",
            &[("23:00", "03:00"), ("05:00", "05:00")],
        ),
    ] {
        assert_eq!(
            said(catalog::update(&pool, DEMO_ORG_ID, &id.to_string(), &bad).await),
            SAME_START_END,
            "{bad:?}"
        );
    }
    assert_eq!(snapshot(&pool).await, before, "the refusals write nothing");
}

#[sqlx::test(migrations = "./migrations")]
async fn overlapping_ranges_are_refused_and_nothing_is_written(pool: sqlx::PgPool) {
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &split(
            "Cortado",
            "brand",
            &[("08:00", "12:00"), ("13:00", "17:00")],
        ),
    )
    .await
    .unwrap();
    let before = snapshot(&pool).await;
    let overlapping: [&[(&str, &str)]; 4] = [
        &[("09:00", "13:00"), ("12:00", "15:00")],
        &[("09:00", "17:00"), ("10:00", "11:00")],
        &[("22:00", "06:00"), ("05:00", "07:00")],
        &[("08:00", "10:00"), ("14:00", "16:00"), ("09:30", "11:00")],
    ];
    for ranges in overlapping {
        assert_eq!(
            said(catalog::create(&pool, DEMO_ORG_ID, &split("Nuevo", "brand", ranges)).await),
            RANGES_OVERLAP,
            "create {ranges:?}"
        );
        assert_eq!(
            said(
                catalog::update(
                    &pool,
                    DEMO_ORG_ID,
                    &id.to_string(),
                    &split("Cortado", "brand", ranges)
                )
                .await
            ),
            RANGES_OVERLAP,
            "update {ranges:?}"
        );
    }
    assert_eq!(snapshot(&pool).await, before, "the refusals write nothing");

    // Through the endpoint too, with the same text.
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;
    let body = input_fields(
        &[],
        &split("Nuevo", "brand", &[("09:00", "13:00"), ("12:00", "15:00")]),
    );
    let (status, _, text) = post(&app, CreateShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(RANGES_OVERLAP), "{text}");
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");

    // Ranges that only touch do not overlap.
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &id.to_string(),
        &split(
            "Cortado",
            "brand",
            &[("08:00", "12:00"), ("12:00", "16:00")],
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        listed(&pool, "Cortado").await.ranges.scheduled(),
        "08h 00m programadas"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_description_over_250_characters_is_refused(pool: sqlx::PgPool) {
    let full = "ñ".repeat(250);
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &described(input("Largo", "brand", "09:00", "17:00"), &full),
    )
    .await
    .unwrap();
    assert_eq!(listed(&pool, "Largo").await.description, full);

    let before = snapshot(&pool).await;
    let too_long = format!("{full}a");
    assert_eq!(
        said(
            catalog::create(
                &pool,
                DEMO_ORG_ID,
                &described(input("Otro", "brand", "09:00", "17:00"), &too_long)
            )
            .await
        ),
        DESCRIPTION_TOO_LONG
    );
    assert_eq!(
        said(
            catalog::update(
                &pool,
                DEMO_ORG_ID,
                &id.to_string(),
                &described(input("Largo", "brand", "09:00", "17:00"), &too_long)
            )
            .await
        ),
        DESCRIPTION_TOO_LONG
    );
    assert_eq!(snapshot(&pool).await, before, "the refusals write nothing");
}

// ---------------------------------------------------------------------------
// Removing and restoring
// ---------------------------------------------------------------------------

/// Assigns `shift` to `employee_id` every day of the company's week plus
/// the Sunday before and the Monday after (nine days). The company is in
/// Buenos Aires (UTC-3) and every zone is within 17 hours of it, so the
/// roster's own "today" is at most a day away from the company's: its week
/// always holds some of these days.
async fn assign_around_this_week(pool: &sqlx::PgPool, employee_id: Uuid, shift: Uuid) {
    assert_eq!(
        crate::leaves::clock::time_zone(pool, DEMO_ORG_ID)
            .await
            .unwrap(),
        crate::leaves::clock::DEFAULT_TIME_ZONE
    );
    let monday = monday_of(company_today(pool).await);
    for offset in 0..9 {
        let day = monday
            .checked_sub_days(Days::new(1))
            .and_then(|sunday| sunday.checked_add_days(Days::new(offset)))
            .unwrap();
        sqlx::query(
            "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(employee_id)
        .bind(day)
        .bind(shift)
        .execute(pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn removing_deletes_an_unused_shift_and_archives_one_in_use(pool: sqlx::PgPool) {
    let employee_id = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let shift = template_id(&pool, "Mañana").await;
    assign_around_this_week(&pool, employee_id, shift).await;
    assert!(listed(&pool, "Mañana").await.in_use);

    // In use: archived, not deleted, and its assignments stay.
    assert_eq!(
        catalog::remove(&pool, DEMO_ORG_ID, &shift.to_string())
            .await
            .unwrap(),
        Removal::Archived
    );
    let template = listed(&pool, "Mañana").await;
    assert!(template.archived, "archived, not deleted");
    assert!(template.in_use);
    let assignments: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM shift_assignments WHERE tenant_id = $1 AND shift_id = $2",
    )
    .bind(DEMO_ORG_ID)
    .bind(shift)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(assignments, 9, "no assignment was removed");

    // The existing week roster keeps showing it, exactly as before.
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;
    let (status, body) = page(&app, "/panel/turnos", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(">Turnos</h1>"), "the roster page: {body}");
    assert!(body.contains("Rita"), "the person: {body}");
    assert!(body.contains("Mañana"), "the archived shift: {body}");
    assert!(body.contains("09:00 a 17:00"), "its hours: {body}");

    // Unused: deleted, with its extra ranges.
    let unused = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &split("Suelto", "brand", &[("08:00", "12:00"), ("13:00", "17:00")]),
    )
    .await
    .unwrap();
    assert!(!listed(&pool, "Suelto").await.in_use);
    assert_eq!(
        catalog::remove(&pool, DEMO_ORG_ID, &unused.to_string())
            .await
            .unwrap(),
        Removal::Deleted
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shifts WHERE id = $1")
        .bind(unused)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0, "deleted");
    assert!(
        extra_ranges(&pool, unused).await.is_empty(),
        "its ranges too"
    );
    assert!(catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .iter()
        .all(|template| template.id != unused));
}

#[sqlx::test(migrations = "./migrations")]
async fn restoring_brings_it_back_and_checks_the_name(pool: sqlx::PgPool) {
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("Tarde extra", "warning", "14:00", "22:00"),
    )
    .await
    .unwrap();
    catalog::set_archived(&pool, DEMO_ORG_ID, &id.to_string(), true)
        .await
        .unwrap();
    assert!(listed(&pool, "Tarde extra").await.archived);

    // An archived name is free: the catalog may hold it again.
    let twin = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("tarde extra", "neutral", "15:00", "23:00"),
    )
    .await
    .unwrap();
    assert!(!listed(&pool, "tarde extra").await.archived);

    // Restoring the old one would duplicate an active name: refused.
    let before = snapshot(&pool).await;
    assert_eq!(
        said(catalog::set_archived(&pool, DEMO_ORG_ID, &id.to_string(), false).await),
        NAME_TAKEN
    );
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");
    assert!(listed(&pool, "Tarde extra").await.archived);

    // Once the new one is renamed, the restore works.
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &twin.to_string(),
        &input("Tarde corta", "neutral", "15:00", "23:00"),
    )
    .await
    .unwrap();
    catalog::set_archived(&pool, DEMO_ORG_ID, &id.to_string(), false)
        .await
        .unwrap();
    let restored = listed(&pool, "Tarde extra").await;
    assert!(!restored.archived);
    assert!(!restored.in_use);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_archived_name_is_free_in_the_very_same_case(pool: sqlx::PgPool) {
    let seeded = template_id(&pool, "Mañana").await;
    catalog::set_archived(&pool, DEMO_ORG_ID, &seeded.to_string(), true)
        .await
        .unwrap();
    // Archiving twice is harmless.
    catalog::set_archived(&pool, DEMO_ORG_ID, &seeded.to_string(), true)
        .await
        .unwrap();
    let fresh = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("Mañana", "success", "07:00", "15:00"),
    )
    .await
    .unwrap();
    let both: Vec<(Uuid, bool)> = catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .filter(|template| template.name == "Mañana")
        .map(|template| (template.id, template.archived))
        .collect();
    assert_eq!(both, [(fresh, false), (seeded, true)], "active first");
}

// ---------------------------------------------------------------------------
// Endpoints, validation, scope and the admin guard
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_creates_a_night_shift_through_the_endpoint(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;
    let body = create_body("Guardia noche", "danger", "22:00", "06:00");
    let (status, _, text) = post(&app, CreateShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let template = listed(&pool, "Guardia noche").await;
    assert_eq!(text.trim_matches('"'), template.id.to_string());
    assert_eq!(template.color, "danger");
    assert_eq!(template.ranges, ShiftRanges(vec![range("22:00", "06:00")]));

    // An equal range is refused through the endpoint with the field's text.
    let before = snapshot(&pool).await;
    let body = create_body("Refuerzo", "brand", "10:00", "10:00");
    let (status, _, text) = post(&app, CreateShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(SAME_START_END), "{text}");
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");

    // Removing it through the endpoint deletes it (nothing uses it).
    let body = form_body(&[("id", &template.id.to_string())]);
    let (status, _, text) = post(&app, DeleteShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(text.trim_matches('"'), "Deleted");
    assert!(catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .iter()
        .all(|listed| listed.id != template.id));
}

#[sqlx::test(migrations = "./migrations")]
async fn create_and_update_validate_and_stay_in_the_tenant(pool: sqlx::PgPool) {
    let before = snapshot(&pool).await;
    let sixty_one = "a".repeat(61);
    for (bad, expected) in [
        (input("", "brand", "09:00", "17:00"), NAME_REQUIRED),
        (input("   ", "brand", "09:00", "17:00"), NAME_REQUIRED),
        (input(&sixty_one, "brand", "09:00", "17:00"), NAME_TOO_LONG),
        (input("Mudanza", "#ff0000", "09:00", "17:00"), COLOR_INVALID),
        (input("Mudanza", "blue", "09:00", "17:00"), COLOR_INVALID),
        (input("Mudanza", "brand", "25:00", "17:00"), TIME_INVALID),
        (input("Mudanza", "brand", "09:00", ""), TIME_INVALID),
        (split("Mudanza", "brand", &[]), RANGES_REQUIRED),
    ] {
        assert_eq!(
            said(catalog::create(&pool, DEMO_ORG_ID, &bad).await),
            expected,
            "{bad:?}"
        );
    }
    assert_eq!(snapshot(&pool).await, before, "refusals write nothing");

    // Unknown, malformed and other-tenant ids all read as not found.
    let other = other_org(&pool).await;
    let other_shift = catalog::create(
        &pool,
        other,
        &split("Mañana", "brand", &[("09:00", "12:00"), ("13:00", "17:00")]),
    )
    .await
    .unwrap();
    let before = snapshot(&pool).await;
    for raw in [
        "".to_owned(),
        "no-es-un-id".to_owned(),
        Uuid::new_v4().to_string(),
        other_shift.to_string(),
    ] {
        assert_eq!(
            said(
                catalog::update(
                    &pool,
                    DEMO_ORG_ID,
                    &raw,
                    &input("Otra", "brand", "09:00", "17:00")
                )
                .await
            ),
            NOT_FOUND,
            "update {raw}"
        );
        assert_eq!(
            said(catalog::remove(&pool, DEMO_ORG_ID, &raw).await),
            NOT_FOUND,
            "remove {raw}"
        );
        assert_eq!(
            said(catalog::set_archived(&pool, DEMO_ORG_ID, &raw, false).await),
            NOT_FOUND,
            "restore {raw}"
        );
    }
    assert_eq!(
        snapshot(&pool).await,
        before,
        "the other company's untouched"
    );

    // Each company lists only its own shifts and ranges.
    let other_list = catalog::list(&pool, other).await.unwrap();
    assert_eq!(other_list.len(), 1);
    assert_eq!(
        other_list[0].ranges,
        ShiftRanges(vec![range("09:00", "12:00"), range("13:00", "17:00")])
    );
    assert!(catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .iter()
        .all(|template| template.id != other_shift && template.ranges.0.len() == 1));

    // A range can only belong to a shift of its own company.
    let crossed = sqlx::query(
        "INSERT INTO shift_ranges (tenant_id, shift_id, position, start_time, end_time) \
         VALUES ($1, $2, 3, '18:00', '19:00')",
    )
    .bind(DEMO_ORG_ID)
    .bind(other_shift)
    .execute(&pool)
    .await;
    assert!(crossed.is_err(), "the composite key refuses it");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_non_admin_is_refused_and_nothing_is_written(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "jefe@nexo.test", "Jefa", Role::Leader).await;
    user_with_legajo(&pool, "cola@nexo.test", "Cola", Role::Employee).await;
    let app = app(pool.clone());
    let before = snapshot(&pool).await;
    let shift_id = template_id(&pool, "Mañana").await.to_string();
    let bodies = [
        (
            CreateShiftTemplate::PATH,
            input_fields(
                &[],
                &split("Nuevo", "brand", &[("09:00", "12:00"), ("13:00", "17:00")]),
            ),
        ),
        (AdminShiftTemplates::PATH, String::new()),
        (
            UpdateShiftTemplate::PATH,
            input_fields(
                &[("id", &shift_id)],
                &described(input("Cambiado", "danger", "09:00", "17:00"), "Otra"),
            ),
        ),
        (DeleteShiftTemplate::PATH, form_body(&[("id", &shift_id)])),
        (RestoreShiftTemplate::PATH, form_body(&[("id", &shift_id)])),
    ];

    for email in ["jefe@nexo.test", "cola@nexo.test"] {
        let session = login(&app, email).await;
        for (path, body) in &bodies {
            let (status, _, text) = post(&app, path, body, Some(&session)).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email} {path}");
            assert!(text.contains(DENIED), "{email} {path}: {text}");
        }
        assert_eq!(snapshot(&pool).await, before, "{email}: nothing written");

        // The console page itself denies the role, as every admin page does.
        let (status, body) = page(&app, "/admin/turnos", &session).await;
        assert_eq!(status, StatusCode::OK, "{email}");
        assert!(body.contains(DENIED), "{email}: {body}");
        assert!(!body.contains(r#"data-turnos="page""#), "{email}: no page");
    }
}

// ---------------------------------------------------------------------------
// Readers of a shift's hours
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_roster_the_clock_and_the_assign_list_show_every_range(pool: sqlx::PgPool) {
    let rita = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let partido = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &split(
            "Partido",
            "success",
            &[("09:00", "13:00"), ("14:00", "18:00")],
        ),
    )
    .await
    .unwrap();
    assign_around_this_week(&pool, rita, partido).await;

    // The week roster of `/panel/turnos`.
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;
    let (status, body) = page(&app, "/panel/turnos", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Partido"), "the shift in the roster: {body}");
    assert!(
        body.contains("09:00 a 13:00 y 14:00 a 18:00"),
        "both ranges in the roster: {body}"
    );

    // The line under the Reloj's counter (today in the company's zone).
    let clock = crate::attendance::clock::ssr::today_clock(&pool, DEMO_ORG_ID, rita)
        .await
        .unwrap();
    assert_eq!(
        clock.shift.map(|line| line.text()),
        Some("Partido · 09:00 a 13:00 y 14:00 a 18:00".to_owned())
    );

    // The catalog the assign form reads.
    let templates = crate::attendance::ssr::list_templates(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let offered = templates
        .iter()
        .find(|template| template.id == partido)
        .unwrap();
    assert_eq!(
        offered.ranges,
        ShiftRanges(vec![range("09:00", "13:00"), range("14:00", "18:00")])
    );
    // A one-range shift still reads as before.
    let manana = templates
        .iter()
        .find(|template| template.name == "Mañana")
        .unwrap();
    assert_eq!(manana.ranges.label(), "09:00 a 17:00");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_repository_page_lists_the_shifts_and_its_two_tabs(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    catalog::create(
        &pool,
        DEMO_ORG_ID,
        &split(
            "Partido",
            "success",
            &[("09:00", "13:00"), ("14:00", "18:00")],
        ),
    )
    .await
    .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;

    let (status, body) = page(&app, "/admin/turnos", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let main = crate::test_support::element(&body, "main");
    assert!(main.contains(">Repositorio de turnos</h1>"), "{main}");
    assert!(
        main.contains(r#"href="/panel/turnos""#),
        "the back arrow: {main}"
    );
    assert!(main.contains(">Turnos individuales"), "{main}");
    assert!(main.contains(">Plantillas de turnos"), "{main}");
    assert!(main.contains(">Turnos creados</h2>"), "{main}");
    assert!(
        main.contains(r#"placeholder="Buscar por nombre""#),
        "{main}"
    );
    assert!(main.contains("Crear turno"), "{main}");
    // The list streams in after the shell (the page's resource).
    assert!(body.contains(">Partido</span>"), "{body}");
    assert!(body.contains("09:00 - 13:00 · 14:00 - 18:00"), "{body}");
    assert!(body.contains("08h 00m programadas"), "{body}");
    assert!(
        body.contains(r#"aria-label="Acciones de Partido""#),
        "{body}"
    );
    let own = &main[main.find(r#"data-turnos="page""#).unwrap()..];
    assert!(!own.contains("<main"), "no second main in the page");
    assert!(!own.contains("<aside"), "no aside in the page");

    // The templates tab says it is not there yet and offers nothing.
    let (status, body) = page(&app, "/admin/turnos?tab=plantillas", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let main = crate::test_support::element(&body, "main");
    assert!(
        main.contains("Las plantillas de turnos todavía no están disponibles"),
        "{main}"
    );
    assert!(!main.contains("Turnos creados"), "{main}");
    assert!(!main.contains("Crear turno"), "{main}");
}

// ---------------------------------------------------------------------------
// Pieces rendered on their own
// ---------------------------------------------------------------------------

fn template(name: &str, color: &str, ranges: &[(&str, &str)], archived: bool) -> ShiftTemplate {
    ShiftTemplate {
        id: Uuid::new_v4(),
        name: name.into(),
        color: color.into(),
        description: String::new(),
        ranges: ShiftRanges(
            ranges
                .iter()
                .map(|(start, end)| range(start, end))
                .collect(),
        ),
        archived,
        in_use: false,
    }
}

fn render_list(templates: Vec<ShiftTemplate>, query: &str) -> String {
    Owner::new().with(|| {
        let state = super::page::CatalogState::new();
        state.query.set(query.into());
        view! { <super::page::ShiftList templates state/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_list_shows_colour_name_ranges_and_scheduled_hours() {
    let html = render_list(
        vec![
            template("Mañana", "brand", &[("09:00", "17:00")], false),
            template("Noche", "done", &[("22:00", "06:00")], false),
            template(
                "Partido",
                "success",
                &[("09:00", "13:00"), ("14:00", "18:30")],
                false,
            ),
            template("Viejo", "warning", &[("14:00", "22:00")], true),
        ],
        "",
    );
    let rows = crate::test_support::open_tags(&html, "data-turnos=\"fila\"");
    let colors: Vec<Option<&str>> = rows
        .iter()
        .map(|tag| crate::test_support::attr(tag, "data-color"))
        .collect();
    assert_eq!(
        colors,
        [
            Some("brand"),
            Some("done"),
            Some("success"),
            Some("warning")
        ]
    );
    assert!(
        crate::test_support::has_class(rows[1], "border-done"),
        "{html}"
    );
    assert!(
        crate::test_support::has_class(rows[2], "border-success"),
        "{html}"
    );
    assert!(html.contains(">Mañana</span>"), "{html}");
    assert!(html.contains("09:00 - 17:00"), "{html}");
    assert!(html.contains("22:00 - 06:00"), "{html}");
    assert!(html.contains("09:00 - 13:00 · 14:00 - 18:30"), "{html}");
    assert_eq!(html.matches("08h 00m programadas").count(), 3, "{html}");
    assert!(html.contains("08h 30m programadas"), "{html}");
    assert!(html.contains(">Archivado</span>"), "{html}");
    assert!(
        html.contains(r#"aria-label="Acciones de Partido""#),
        "{html}"
    );
}

#[test]
fn the_search_keeps_the_rows_whose_name_matches() {
    let list = || {
        vec![
            template("Mañana", "brand", &[("09:00", "17:00")], false),
            template("Noche", "done", &[("22:00", "06:00")], false),
        ]
    };
    let html = render_list(list(), "  NOCH ");
    assert!(html.contains(">Noche</span>"), "{html}");
    assert!(!html.contains(">Mañana</span>"), "{html}");

    let html = render_list(list(), "zzz");
    assert!(html.contains("Ningún turno se llama como «zzz»."), "{html}");
    assert!(!html.contains("data-turnos=\"fila\""), "{html}");

    let html = render_list(Vec::new(), "");
    assert!(html.contains("Todavía no hay turnos"), "{html}");
}

/// The keys of the row menu of `template`.
fn menu_keys(template: &ShiftTemplate) -> Vec<String> {
    super::page::menu_items(template)
        .into_iter()
        .map(|entry| entry.key)
        .collect()
}

#[test]
fn the_row_menu_edits_removes_or_reactivates() {
    // The rest-day marker seeded by migration 0006 (00:00–00:00) cannot be
    // saved as it is, so its menu only removes or reactivates it.
    let rest = template("Descanso", "brand", &[("00:00", "00:00")], false);
    assert_eq!(menu_keys(&rest), ["eliminar"]);
    assert_eq!(
        menu_keys(&template("Descanso", "brand", &[("00:00", "00:00")], true)),
        ["reactivar"]
    );
    let night = template("Noche", "done", &[("22:00", "06:00")], false);
    assert_eq!(menu_keys(&night), ["editar", "eliminar"]);
    assert_eq!(
        menu_keys(&template("Viejo", "done", &[("09:00", "17:00")], true)),
        ["editar", "reactivar"]
    );
    let labels: Vec<String> = super::page::menu_items(&night)
        .into_iter()
        .map(|entry| entry.label)
        .collect();
    assert_eq!(labels, ["Editar turno", "Eliminar turno"]);

    Owner::new().with(|| {
        let state = super::page::CatalogState::new();
        // "editar" on the legacy row does not open the panel.
        super::page::on_menu(state, &rest, "editar");
        assert!(!state.editor.open.get_untracked());
        // "eliminar" asks first.
        super::page::on_menu(state, &night, "eliminar");
        assert_eq!(state.confirm_remove.get_untracked(), Some(night.id));
        // "editar" opens the panel on its values.
        super::page::on_menu(state, &night, "editar");
        assert!(state.editor.open.get_untracked());
        assert_eq!(state.editor.name.get_untracked(), "Noche");
    });
}

#[test]
fn the_removal_confirmation_says_what_will_happen() {
    let confirm = |in_use: bool| -> String {
        Owner::new().with(|| {
            let mut shift = template("Noche", "done", &[("22:00", "06:00")], false);
            shift.in_use = in_use;
            let state = super::page::CatalogState::new();
            state.confirm_remove.set(Some(shift.id));
            view! { <super::page::ShiftList templates=vec![shift] state/> }
                .into_view()
                .to_html()
        })
    };
    let unused = confirm(false);
    assert!(unused.contains("¿Eliminar el turno «Noche»?"), "{unused}");
    assert!(unused.contains("Se borra del repositorio."), "{unused}");
    let used = confirm(true);
    assert!(
        used.contains("Tiene asignaciones, así que se archiva"),
        "{used}"
    );
}

fn render_editor(setup: impl FnOnce(super::editor::EditorState)) -> String {
    Owner::new().with(|| {
        let state = super::editor::EditorState::new();
        setup(state);
        let refresh = RwSignal::new(0);
        view! { <super::editor::ShiftEditor state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_panel_offers_the_six_colours_ranges_and_a_description() {
    let html = render_editor(|state| state.open_new());
    assert!(html.contains(">Crear turno</h2>"), "{html}");
    assert!(html.contains("Nombre del turno"), "{html}");
    assert!(
        html.contains(r#"placeholder="Ej.: Turno mañana""#),
        "{html}"
    );
    for label in ["Azul", "Verde", "Ámbar", "Rojo", "Gris", "Turquesa"] {
        assert!(
            html.contains(&format!(">{label}</option>")),
            "{label}: {html}"
        );
    }
    let dot = crate::test_support::open_tags(&html, "data-turnos=\"muestra\"");
    assert_eq!(dot.len(), 1, "{html}");
    assert_eq!(
        crate::test_support::attr(dot[0], "data-color"),
        Some("brand")
    );
    assert!(html.contains(">Horario</h3>"), "{html}");
    assert_eq!(
        html.matches(r#"type="time""#).count(),
        2,
        "one range: {html}"
    );
    assert!(html.contains("Hora de entrada"), "{html}");
    assert!(html.contains("Hora de salida"), "{html}");
    assert!(
        html.contains(r#"aria-label="Agregar otro rango horario""#),
        "{html}"
    );
    assert!(
        !html.contains("Quitar este horario"),
        "the only range stays: {html}"
    );
    assert!(html.contains("Descripción"), "{html}");
    assert!(html.contains(">0/250</p>"), "{html}");
    assert!(html.contains("Descartar turno"), "{html}");
    assert!(html.contains("Crear turno</button>"), "{html}");
}

#[test]
fn the_panel_adds_ranges_and_refuses_equal_or_overlapping_ones() {
    let html = render_editor(|state| {
        state.open_new();
        state.name.set("Nocturno".into());
        let first = state.ranges.get_untracked()[0];
        first.start.set("10:00".into());
        first.end.set("10:00".into());
    });
    assert!(html.contains(SAME_START_END), "{html}");

    let html = render_editor(|state| {
        state.open_new();
        state.add_range();
        let ranges = state.ranges.get_untracked();
        assert_eq!(ranges.len(), 2);
        ranges[0].start.set("09:00".into());
        ranges[0].end.set("13:00".into());
        ranges[1].start.set("12:00".into());
        ranges[1].end.set("15:00".into());
    });
    assert_eq!(
        html.matches(r#"type="time""#).count(),
        4,
        "two ranges: {html}"
    );
    assert_eq!(
        html.matches(r#"aria-label="Quitar este horario""#).count(),
        2,
        "{html}"
    );
    assert!(html.contains(RANGES_OVERLAP), "{html}");

    // Editing a split shift opens with both of its ranges; removing one
    // keeps the other, and the last one always stays.
    Owner::new().with(|| {
        let state = super::editor::EditorState::new();
        let mut partido = template(
            "Partido",
            "success",
            &[("09:00", "13:00"), ("14:00", "18:00")],
            false,
        );
        partido.description = "Caja".into();
        state.open_edit(partido);
        let ranges = state.ranges.get_untracked();
        let typed: Vec<(String, String)> = ranges
            .iter()
            .map(|draft| (draft.start.get_untracked(), draft.end.get_untracked()))
            .collect();
        assert_eq!(
            typed,
            [
                ("09:00".to_owned(), "13:00".to_owned()),
                ("14:00".to_owned(), "18:00".to_owned())
            ]
        );
        assert_eq!(state.description.get_untracked(), "Caja");
        assert_eq!(state.color.get_untracked(), "success");
        state.remove_range(ranges[0].key);
        state.remove_range(ranges[1].key);
        let left: Vec<String> = state
            .ranges
            .get_untracked()
            .iter()
            .map(|draft| draft.start.get_untracked())
            .collect();
        assert_eq!(left, ["14:00"]);
    });
}

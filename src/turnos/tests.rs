//! Rules of the "Repositorio de turnos" (S10 and S14 of
//! `odd/tasks/asistencia.md`), on the database and through the real
//! server-fn endpoints: what a shift stores (colour, one or more ranges,
//! description), the case-insensitive name, the night range, the refused
//! equal and overlapping ranges, removing (deleted or archived) and
//! restoring, the admin guard, the tenant scope, and the readers that show a
//! shift's hours (`/panel/turnos`, the Reloj, the assign list).
//!
//! The "Plantillas de turnos" of T4b (S13 and S14) have their own section at
//! the end: a pattern's ordered days of shifts and rest days, its hours, the
//! name only active patterns hold, the day-count cap, the days it may not
//! point at (another company's shift), its editor and its list.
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
    AdminShiftPatterns, AdminShiftTemplates, CreateShiftPattern, CreateShiftTemplate,
    DeleteShiftPattern, DeleteShiftTemplate, RestoreShiftPattern, RestoreShiftTemplate,
    UpdateShiftPattern, UpdateShiftTemplate,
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

/// Makes `leader` the direct leader of `report`: what makes them Líder (an
/// active direct report, T9 of `odd/tasks/usuarios-roles-ajustes.md`).
async fn leads(pool: &sqlx::PgPool, leader: Uuid, report: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(leader)
        .bind(report)
        .execute(pool)
        .await
        .unwrap();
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
    // A JSON body (the pattern endpoints') starts with `{`; a form body
    // never does (it would be `%7B`).
    let content_type = if body.starts_with('{') {
        "application/json"
    } else {
        "application/x-www-form-urlencoded"
    };
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, content_type);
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

    // The week of shifts keeps showing it (the grid of T5a writes the
    // range with a dash, as its artboard does).
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;
    let (status, body) = page(&app, "/panel/turnos", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains(">Turnos laborales</h1>"),
        "the week page: {body}"
    );
    assert!(body.contains("Rita"), "the person: {body}");
    assert!(body.contains("Mañana"), "the archived shift: {body}");
    assert!(body.contains("09:00 - 17:00"), "its hours: {body}");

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
async fn a_non_admin_writes_nothing_and_only_a_leader_reads_the_list(pool: sqlx::PgPool) {
    let jefa = user_with_legajo(&pool, "jefe@nexo.test", "Jefa", Role::Leader).await;
    let cola = user_with_legajo(&pool, "cola@nexo.test", "Cola", Role::Employee).await;
    // A leader is whoever has an active direct report.
    leads(&pool, jefa, cola).await;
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
            // A leader reads the list to assign its shifts to their team
            // (S15); every write stays RR.HH.'s.
            if email == "jefe@nexo.test" && *path == AdminShiftTemplates::PATH {
                assert_eq!(status, StatusCode::OK, "{email} {path}: {text}");
                assert!(text.contains("Mañana"), "{email} {path}: {text}");
                continue;
            }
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

    // The week of shifts of `/panel/turnos` (dashed ranges, as the grid's
    // artboard writes them).
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;
    let (status, body) = page(&app, "/panel/turnos", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Partido"), "the shift in the roster: {body}");
    assert!(
        body.contains("09:00 - 13:00 · 14:00 - 18:00"),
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

    // The catalog the assign panel reads.
    let templates = crate::turnos::server::ssr::list(&pool, DEMO_ORG_ID)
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

    // The templates tab (T4b) is the other list of the repository and
    // offers its own controls, not the shifts'.
    let (status, body) = page(&app, "/admin/turnos?tab=plantillas", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Tus plantillas"), "{body}");
    assert!(body.contains("Crear plantilla"), "{body}");
    assert!(!body.contains("Turnos creados"), "{body}");
    assert!(!body.contains("Crear turno</button>"), "{body}");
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

/// The pattern editor as the page renders it (no router: the page passes
/// what to do after a save).
fn render_pattern_editor(pattern: Option<ShiftPattern>) -> String {
    Owner::new().with(|| {
        view! {
            <super::pattern_editor::PatternEditor
                pattern
                shifts=Vec::new()
                refresh=RwSignal::new(0)
            />
        }
        .into_view()
        .to_html()
    })
}

#[test]
fn the_editors_warn_that_an_assigned_item_changes_at_once() {
    // The shift editor: an assigned shift is edited for everybody.
    let html = render_editor(|state| {
        let mut assigned = template("Mañana", "brand", &[("09:00", "17:00")], false);
        assigned.in_use = true;
        state.open_edit(assigned);
    });
    assert!(html.contains(super::editor::IN_USE_SHIFT), "{html}");
    assert!(html.contains(r#"data-turnos="en-uso""#), "{html}");
    let html = render_editor(|state| {
        state.open_edit(template("Mañana", "brand", &[("09:00", "17:00")], false));
    });
    assert!(!html.contains(super::editor::IN_USE_SHIFT), "{html}");

    // The pattern editor: an assigned pattern is edited for everybody.
    let mut assigned = stored_pattern(
        "Rotativa",
        false,
        vec![worked_day("Mañana", "brand", &[("09:00", "17:00")])],
    );
    assigned.in_use = true;
    let html = render_pattern_editor(Some(assigned));
    assert!(html.contains(super::editor::IN_USE_PATTERN), "{html}");
    assert!(html.contains(r#"data-turnos="en-uso""#), "{html}");
    let html = render_pattern_editor(Some(stored_pattern(
        "Rotativa",
        false,
        vec![PatternDay::rest()],
    )));
    assert!(!html.contains(super::editor::IN_USE_PATTERN), "{html}");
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

// ---------------------------------------------------------------------------
// Shift patterns ("Plantillas de turnos", S13 and S14)
// ---------------------------------------------------------------------------

/// A pattern with these days, in order; `None` is a rest day.
fn pattern(name: &str, days: &[Option<Uuid>]) -> PatternInput {
    PatternInput {
        name: name.into(),
        description: String::new(),
        days: days
            .iter()
            .map(|day| match day {
                Some(id) => PatternDayInput::of(*id),
                None => PatternDayInput::rest(),
            })
            .collect(),
    }
}

/// `input` with a description.
fn described_pattern(mut input: PatternInput, description: &str) -> PatternInput {
    input.description = description.into();
    input
}

/// The days stored for pattern `id`: position, shift (none is a rest day)
/// and tenant.
async fn stored_days(pool: &sqlx::PgPool, id: Uuid) -> Vec<(i32, Option<Uuid>, Uuid)> {
    sqlx::query_as(
        "SELECT position, shift_id, tenant_id FROM shift_pattern_days \
         WHERE pattern_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every stored column of every pattern and of every day, in a stable
/// order: a write that a refusal must not leave behind changes it.
async fn pattern_snapshot(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT * FROM ( \
           SELECT concat_ws('|', 'pattern', tenant_id, id, name, description, \
                            archived_at IS NOT NULL) AS line FROM shift_patterns \
           UNION ALL \
           SELECT concat_ws('|', 'day', tenant_id, pattern_id, position, shift_id) \
           FROM shift_pattern_days \
         ) rows ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The listed pattern named `name`.
async fn listed_pattern(pool: &sqlx::PgPool, name: &str) -> ShiftPattern {
    catalog::list_patterns(pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .find(|pattern| pattern.name == name)
        .unwrap_or_else(|| panic!("{name} is not listed"))
}

/// The id of the stored pattern `name`.
async fn pattern_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM shift_patterns WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The body the editor's browser sends to the create endpoint (`id`
/// `None`) or to the update one: the server fn's own arguments through the
/// client's own encoder, so a rest day travels exactly as it does from the
/// page. A hand-written form body here once sent a rest day as an empty
/// field, which the page's URL encoding never did: it dropped the rest days
/// and the tests could not see it.
fn pattern_json(id: Option<&str>, input: &PatternInput) -> String {
    use leptos::server_fn::codec::JsonEncoding;
    use leptos::server_fn::Encodes;

    let input = input.clone();
    let bytes = match id {
        Some(id) => JsonEncoding::encode(&UpdateShiftPattern {
            id: id.to_owned(),
            input,
        }),
        None => JsonEncoding::encode(&CreateShiftPattern { input }),
    }
    .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pattern_stores_its_ordered_days_and_adds_up_their_hours(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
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
    let id = catalog::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &described_pattern(
            pattern(
                "  Lunes a viernes ",
                &[Some(manana), Some(manana), Some(partido), None, None],
            ),
            "  Equipo de depósito ",
        ),
    )
    .await
    .unwrap();

    let row: (String, String, Uuid) =
        sqlx::query_as("SELECT name, description, tenant_id FROM shift_patterns WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        row,
        (
            "Lunes a viernes".to_owned(),
            "Equipo de depósito".to_owned(),
            DEMO_ORG_ID
        )
    );
    assert_eq!(
        stored_days(&pool, id).await,
        [
            (1, Some(manana), DEMO_ORG_ID),
            (2, Some(manana), DEMO_ORG_ID),
            (3, Some(partido), DEMO_ORG_ID),
            (4, None, DEMO_ORG_ID),
            (5, None, DEMO_ORG_ID),
        ],
        "the days keep their order and rest days are blank"
    );

    // The list reads them back with the hours of each shift (its ranges)
    // and the totals of the cycle.
    let listed = listed_pattern(&pool, "Lunes a viernes").await;
    assert_eq!(listed.id, id);
    assert_eq!(listed.description, "Equipo de depósito");
    assert_eq!(listed.days.len(), 5);
    let third = listed.days[2].shift.as_ref().unwrap();
    assert_eq!(third.name, "Partido");
    assert_eq!(third.color, "success");
    assert_eq!(third.ranges.dashed(), "09:00 - 13:00 · 14:00 - 18:00");
    assert!(listed.days[3].is_rest());
    assert!(listed.days[4].is_rest());
    let totals = listed.totals();
    assert_eq!(totals.minutes, 3 * 8 * 60);
    assert_eq!(totals.shifts, 3);
    assert_eq!(totals.rest_days, 2);
    assert_eq!(totals.total_hours(), "24h totales");
    assert_eq!(totals.days(), "5 (3 turnos, 2 descansos)");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_duplicate_pattern_name_is_refused_and_an_archived_one_frees_it(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let days = [Some(manana), None];
    catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Lunes a viernes", &days))
        .await
        .unwrap();
    let before = pattern_snapshot(&pool).await;
    for name in ["  lunes A VIERNES ", "LUNES A VIERNES", "Lunes a viernes"] {
        assert_eq!(
            said(catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern(name, &days)).await),
            PATTERN_NAME_TAKEN,
            "{name}"
        );
    }
    assert_eq!(
        pattern_snapshot(&pool).await,
        before,
        "the refusals write nothing"
    );

    // Renaming another pattern to a taken name is refused too; keeping its
    // own name (in another case) is not a clash.
    let segunda = catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Rotativa", &days))
        .await
        .unwrap();
    let before = pattern_snapshot(&pool).await;
    assert_eq!(
        said(
            catalog::update_pattern(
                &pool,
                DEMO_ORG_ID,
                &segunda.to_string(),
                &pattern(" LUNES A VIERNES ", &days)
            )
            .await
        ),
        PATTERN_NAME_TAKEN
    );
    assert_eq!(pattern_snapshot(&pool).await, before, "nothing written");
    catalog::update_pattern(
        &pool,
        DEMO_ORG_ID,
        &segunda.to_string(),
        &pattern("ROTATIVA", &days),
    )
    .await
    .unwrap();

    // An archived pattern holds no name: the catalog may hold it again, and
    // the same name in another company is free all along.
    let archived = pattern_id(&pool, "Lunes a viernes").await;
    catalog::set_pattern_archived(&pool, DEMO_ORG_ID, &archived.to_string(), true)
        .await
        .unwrap();
    let fresh = catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("lunes a viernes", &days))
        .await
        .unwrap();
    assert_ne!(fresh, archived);
    let both: Vec<(Uuid, bool)> = catalog::list_patterns(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .filter(|pattern| pattern.name.eq_ignore_ascii_case("lunes a viernes"))
        .map(|pattern| (pattern.id, pattern.archived))
        .collect();
    assert_eq!(both, [(fresh, false), (archived, true)], "active first");

    // Restoring the old one would duplicate an active name: refused, and
    // nothing is written.
    let before = pattern_snapshot(&pool).await;
    assert_eq!(
        said(catalog::set_pattern_archived(&pool, DEMO_ORG_ID, &archived.to_string(), false).await),
        PATTERN_NAME_TAKEN
    );
    assert_eq!(pattern_snapshot(&pool).await, before, "nothing written");

    let other = other_org(&pool).await;
    let other_shift = catalog::create(&pool, other, &input("Mañana", "brand", "09:00", "17:00"))
        .await
        .unwrap();
    catalog::create_pattern(
        &pool,
        other,
        &pattern("Lunes a viernes", &[Some(other_shift), None]),
    )
    .await
    .unwrap();
    assert_eq!(
        catalog::list_patterns(&pool, other).await.unwrap().len(),
        1,
        "each company lists only its own"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pattern_needs_days_and_at_most_a_month_of_them(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let before = pattern_snapshot(&pool).await;
    assert_eq!(
        said(catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Vacía", &[])).await),
        PATTERN_DAYS_REQUIRED
    );
    let month = vec![Some(manana); PATTERN_DAYS_MAX];
    let longer = vec![None; PATTERN_DAYS_MAX + 1];
    assert_eq!(
        said(catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Larga", &longer)).await),
        PATTERN_DAYS_TOO_MANY
    );
    assert_eq!(
        pattern_snapshot(&pool).await,
        before,
        "the refusals write nothing"
    );

    // A month is allowed, and so is a cycle of one single rest day.
    let id = catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Un mes", &month))
        .await
        .unwrap();
    assert_eq!(stored_days(&pool, id).await.len(), PATTERN_DAYS_MAX);
    let one = catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Un día", &[None]))
        .await
        .unwrap();
    let listed = catalog::list_patterns(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .find(|pattern| pattern.id == one)
        .unwrap();
    assert_eq!(listed.totals().days(), "1 (0 turnos, 1 descanso)");
    assert_eq!(listed.totals().total_hours(), "0h totales");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pattern_only_points_at_shifts_of_its_own_company(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let other = other_org(&pool).await;
    let other_shift = catalog::create(&pool, other, &input("Mañana", "brand", "09:00", "17:00"))
        .await
        .unwrap();
    let before = pattern_snapshot(&pool).await;
    for day in [Some(other_shift), Some(Uuid::new_v4()), Some(Uuid::nil())] {
        assert_eq!(
            said(
                catalog::create_pattern(
                    &pool,
                    DEMO_ORG_ID,
                    &pattern("Ajena", &[Some(manana), day])
                )
                .await
            ),
            PATTERN_SHIFT_NOT_FOUND,
            "{day:?}"
        );
    }
    assert_eq!(
        pattern_snapshot(&pool).await,
        before,
        "the refusals write nothing"
    );

    // The composite key refuses the crossed day even without the server.
    let own = catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("Propia", &[Some(manana)]))
        .await
        .unwrap();
    let crossed = sqlx::query(
        "INSERT INTO shift_pattern_days (tenant_id, pattern_id, position, shift_id) \
         VALUES ($1, $2, 2, $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(own)
    .bind(other_shift)
    .execute(&pool)
    .await;
    assert!(crossed.is_err(), "the composite key refuses it");

    // A shift that was archived after a pattern used it stays valid, so an
    // old pattern can still be saved.
    catalog::set_archived(&pool, DEMO_ORG_ID, &manana.to_string(), true)
        .await
        .unwrap();
    catalog::update_pattern(
        &pool,
        DEMO_ORG_ID,
        &own.to_string(),
        &pattern("Propia", &[Some(manana), None]),
    )
    .await
    .unwrap();
    assert_eq!(
        stored_days(&pool, own).await,
        [(1, Some(manana), DEMO_ORG_ID), (2, None, DEMO_ORG_ID)]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pattern_description_over_250_characters_is_refused(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let full = "ñ".repeat(250);
    let id = catalog::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &described_pattern(pattern("Larga", &[Some(manana)]), &full),
    )
    .await
    .unwrap();
    assert_eq!(listed_pattern(&pool, "Larga").await.description, full);

    let before = pattern_snapshot(&pool).await;
    let too_long = format!("{full}a");
    assert_eq!(
        said(
            catalog::create_pattern(
                &pool,
                DEMO_ORG_ID,
                &described_pattern(pattern("Otra", &[None]), &too_long)
            )
            .await
        ),
        DESCRIPTION_TOO_LONG
    );
    assert_eq!(
        said(
            catalog::update_pattern(
                &pool,
                DEMO_ORG_ID,
                &id.to_string(),
                &described_pattern(pattern("Larga", &[None]), &too_long)
            )
            .await
        ),
        DESCRIPTION_TOO_LONG
    );
    assert_eq!(
        pattern_snapshot(&pool).await,
        before,
        "the refusals write nothing"
    );

    // The name rule is the pattern's own, with its own text.
    assert_eq!(
        said(catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern("   ", &[None])).await),
        PATTERN_NAME_REQUIRED
    );
    let sixty_one = "a".repeat(61);
    assert_eq!(
        said(catalog::create_pattern(&pool, DEMO_ORG_ID, &pattern(&sixty_one, &[None])).await),
        PATTERN_NAME_TOO_LONG
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn editing_a_pattern_replaces_its_name_description_and_days(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let tarde = template_id(&pool, "Tarde").await;
    let id = catalog::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &described_pattern(
            pattern("Rotativa", &[Some(manana), None, Some(manana)]),
            "Una semana de cada turno",
        ),
    )
    .await
    .unwrap();

    catalog::update_pattern(
        &pool,
        DEMO_ORG_ID,
        &id.to_string(),
        &pattern("Rotativa", &[Some(tarde), None]),
    )
    .await
    .unwrap();
    assert_eq!(
        stored_days(&pool, id).await,
        [(1, Some(tarde), DEMO_ORG_ID), (2, None, DEMO_ORG_ID)],
        "the old days are gone"
    );
    let listed = listed_pattern(&pool, "Rotativa").await;
    assert_eq!(listed.description, "", "the description was cleared");
    assert_eq!(listed.totals().days(), "2 (1 turno, 1 descanso)");
    assert_eq!(
        listed.days[0].shift.as_ref().unwrap().ranges.dashed(),
        "14:00 - 22:00"
    );

    // Unknown, malformed and other-tenant ids all read as not found and
    // write nothing.
    let other = other_org(&pool).await;
    let foreign = catalog::create_pattern(&pool, other, &pattern("Ajena", &[None]))
        .await
        .unwrap();
    let before = pattern_snapshot(&pool).await;
    for raw in [
        "".to_owned(),
        "no-es-un-id".to_owned(),
        Uuid::new_v4().to_string(),
        foreign.to_string(),
    ] {
        assert_eq!(
            said(
                catalog::update_pattern(&pool, DEMO_ORG_ID, &raw, &pattern("Propia", &[None]))
                    .await
            ),
            PATTERN_NOT_FOUND,
            "update {raw}"
        );
        assert_eq!(
            said(catalog::remove_pattern(&pool, DEMO_ORG_ID, &raw).await),
            PATTERN_NOT_FOUND,
            "remove {raw}"
        );
        assert_eq!(
            said(catalog::set_pattern_archived(&pool, DEMO_ORG_ID, &raw, true).await),
            PATTERN_NOT_FOUND,
            "archive {raw}"
        );
    }
    assert_eq!(
        pattern_snapshot(&pool).await,
        before,
        "the other company's untouched"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn removing_a_pattern_deletes_it_with_its_days(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let id = catalog::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &pattern("Para borrar", &[Some(manana), None, None]),
    )
    .await
    .unwrap();
    assert_eq!(stored_days(&pool, id).await.len(), 3);
    catalog::remove_pattern(&pool, DEMO_ORG_ID, &id.to_string())
        .await
        .unwrap();
    let patterns: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shift_patterns WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(patterns, 0, "deleted");
    assert!(stored_days(&pool, id).await.is_empty(), "its days too");
    assert!(catalog::list_patterns(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .iter()
        .all(|pattern| pattern.id != id));

    // A day of it never kept the shift from being deleted: the shift is
    // free once no pattern uses it.
    assert_eq!(
        catalog::remove(&pool, DEMO_ORG_ID, &manana.to_string())
            .await
            .unwrap(),
        Removal::Deleted
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_shift_a_pattern_uses_is_archived_instead_of_deleted(pool: sqlx::PgPool) {
    let manana = template_id(&pool, "Mañana").await;
    let id = catalog::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &pattern("Lunes a viernes", &[Some(manana), None]),
    )
    .await
    .unwrap();
    assert!(listed(&pool, "Mañana").await.in_use, "a pattern uses it");
    assert_eq!(
        catalog::remove(&pool, DEMO_ORG_ID, &manana.to_string())
            .await
            .unwrap(),
        Removal::Archived
    );
    let listed_shift = listed(&pool, "Mañana").await;
    assert!(listed_shift.archived);
    assert!(listed_shift.in_use);
    let listed_pattern = listed_pattern(&pool, "Lunes a viernes").await;
    assert_eq!(listed_pattern.id, id);
    assert_eq!(
        listed_pattern.days[0].shift.as_ref().unwrap().name,
        "Mañana",
        "the pattern keeps its day"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_creates_a_pattern_through_the_endpoint(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let manana = template_id(&pool, "Mañana").await;
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;

    let body = pattern_json(
        None,
        &described_pattern(pattern("Lunes a viernes", &[Some(manana), None]), "Oficina"),
    );
    let (status, _, text) = post(&app, CreateShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let id = Uuid::parse_str(text.trim_matches('"')).unwrap();
    assert_eq!(
        stored_days(&pool, id).await,
        [(1, Some(manana), DEMO_ORG_ID), (2, None, DEMO_ORG_ID)]
    );

    // The list the tab reads.
    let (status, _, text) = post(&app, AdminShiftPatterns::PATH, "", Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("Lunes a viernes"), "{text}");
    assert!(text.contains("Oficina"), "{text}");

    // An empty pattern is refused through the endpoint with its own text.
    let before = pattern_snapshot(&pool).await;
    let body = pattern_json(None, &pattern("Vacía", &[]));
    let (status, _, text) = post(&app, CreateShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(PATTERN_DAYS_REQUIRED), "{text}");
    assert_eq!(
        pattern_snapshot(&pool).await,
        before,
        "the refusal writes nothing"
    );

    // Editing and restoring go through their endpoints too.
    let body = pattern_json(
        Some(&id.to_string()),
        &pattern("Lunes a jueves", &[Some(manana)]),
    );
    let (status, _, text) = post(&app, UpdateShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        stored_days(&pool, id).await,
        [(1, Some(manana), DEMO_ORG_ID)]
    );
    let body = form_body(&[("id", &id.to_string())]);
    let (status, _, text) = post(&app, DeleteShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(stored_days(&pool, id).await.is_empty());
    let (status, _, text) = post(
        &app,
        RestoreShiftPattern::PATH,
        &form_body(&[("id", &id.to_string())]),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(PATTERN_NOT_FOUND), "{text}");
}

/// An unexpected database failure is logged on the server and the user
/// reads a sentence, never the database's text (a constraint added only in
/// this test's database makes the insert fail).
#[sqlx::test(migrations = "./migrations")]
async fn a_database_failure_reaches_the_user_as_a_sentence(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let manana = template_id(&pool, "Mañana").await;
    sqlx::query("ALTER TABLE shift_patterns ADD CONSTRAINT probe_refuses CHECK (name <> 'Rota')")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;
    let before = pattern_snapshot(&pool).await;

    let body = pattern_json(None, &pattern("Rota", &[Some(manana)]));
    let (status, _, text) = post(&app, CreateShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(
        text.contains(crate::leaves::failures::UNEXPECTED_FAILURE),
        "{text}"
    );
    assert!(!text.contains("error returned from database"), "{text}");
    assert!(!text.contains("probe_refuses"), "{text}");
    assert_eq!(pattern_snapshot(&pool).await, before, "nothing written");

    // A refusal of the module still reads as it is.
    let body = pattern_json(None, &pattern("Vacía", &[]));
    let (status, _, text) = post(&app, CreateShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(PATTERN_DAYS_REQUIRED), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_non_admin_is_refused_every_pattern_write_and_only_a_leader_reads_them(
    pool: sqlx::PgPool,
) {
    let jefa = user_with_legajo(&pool, "jefe@nexo.test", "Jefa", Role::Leader).await;
    let cola = user_with_legajo(&pool, "cola@nexo.test", "Cola", Role::Employee).await;
    // A leader is whoever has an active direct report.
    leads(&pool, jefa, cola).await;
    let manana = template_id(&pool, "Mañana").await;
    let id = catalog::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &pattern("Lunes a viernes", &[Some(manana)]),
    )
    .await
    .unwrap()
    .to_string();
    let app = app(pool.clone());
    let bodies = [
        (
            CreateShiftPattern::PATH,
            pattern_json(None, &pattern("Nueva", &[None])),
        ),
        (AdminShiftPatterns::PATH, String::new()),
        (
            UpdateShiftPattern::PATH,
            pattern_json(Some(&id), &pattern("Cambiada", &[None])),
        ),
        (DeleteShiftPattern::PATH, form_body(&[("id", &id)])),
        (RestoreShiftPattern::PATH, form_body(&[("id", &id)])),
    ];
    let before = pattern_snapshot(&pool).await;
    for email in ["jefe@nexo.test", "cola@nexo.test"] {
        let session = login(&app, email).await;
        for (path, body) in &bodies {
            let (status, _, text) = post(&app, path, body, Some(&session)).await;
            // A leader reads the list to assign its patterns to their team
            // (S15); every write stays RR.HH.'s.
            if email == "jefe@nexo.test" && *path == AdminShiftPatterns::PATH {
                assert_eq!(status, StatusCode::OK, "{email} {path}: {text}");
                assert!(text.contains("Lunes a viernes"), "{email} {path}: {text}");
                continue;
            }
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email} {path}");
            assert!(text.contains(DENIED), "{email} {path}: {text}");
        }
        assert_eq!(
            pattern_snapshot(&pool).await,
            before,
            "{email}: nothing written"
        );

        let (status, body) = page(&app, "/admin/turnos?tab=plantillas", &session).await;
        assert_eq!(status, StatusCode::OK, "{email}");
        assert!(body.contains(DENIED), "{email}: {body}");
        assert!(!body.contains("Tus plantillas"), "{email}: no page");
    }
}

// ---------------------------------------------------------------------------
// The "Plantillas de turnos" tab and its editor, over HTTP
// ---------------------------------------------------------------------------

/// The seven days of a working week: five days of `shift` and two rest days.
async fn weekday_pattern(
    pool: &sqlx::PgPool,
    name: &str,
    shift: Uuid,
) -> Result<Uuid, ServerFnError> {
    catalog::create_pattern(
        pool,
        DEMO_ORG_ID,
        &described_pattern(
            pattern(
                name,
                &[
                    Some(shift),
                    Some(shift),
                    Some(shift),
                    Some(shift),
                    Some(shift),
                    None,
                    None,
                ],
            ),
            "Oficina de 9 a 17",
        ),
    )
    .await
}

#[sqlx::test(migrations = "./migrations")]
async fn the_templates_tab_lists_the_patterns_with_their_hours_and_days(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let manana = template_id(&pool, "Mañana").await;
    weekday_pattern(&pool, "Lunes a viernes", manana)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;

    let (status, body) = page(&app, "/admin/turnos?tab=plantillas", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // The tab streams in after the shell (its resource).
    assert!(body.contains("Tus plantillas"), "{body}");
    assert!(
        body.contains(r#"placeholder="Buscar por nombre""#),
        "{body}"
    );
    assert!(body.contains("Crear plantilla"), "{body}");
    assert!(body.contains("plantilla=nueva"), "the create link: {body}");
    for header in ["Nombre", "Descripción", "Días"] {
        assert!(
            body.contains(&format!(">{header}</th>")),
            "the column {header}: {body}"
        );
    }
    // The row streams in with the page's resource.
    assert!(body.contains("Lunes a viernes"), "{body}");
    assert!(body.contains("40h totales"), "{body}");
    assert!(body.contains("7 (5 turnos, 2 descansos)"), "{body}");
    assert!(body.contains("Oficina de 9 a 17"), "{body}");
    assert!(
        body.contains(r#"aria-label="Acciones de Lunes a viernes""#),
        "{body}"
    );
    let own = &body[body.find(r#"data-turnos="page""#).unwrap()..];
    assert!(!own.contains("<main"), "no second main in the page");
    assert!(!own.contains("<aside"), "no aside in the page");

    // An empty repository says so.
    sqlx::query("DELETE FROM shift_patterns WHERE tenant_id = $1")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = page(&app, "/admin/turnos?tab=plantillas", &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Todavía no hay plantillas"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_editor_opens_new_or_on_a_pattern_and_saves_it(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let manana = template_id(&pool, "Mañana").await;
    let id = weekday_pattern(&pool, "Lunes a viernes", manana)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;

    // A new pattern: the empty editor with its counters and summary.
    let (status, body) = page(
        &app,
        "/admin/turnos?tab=plantillas&plantilla=nueva",
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Nueva plantilla de turnos"), "{body}");
    assert!(body.contains("Volver a Plantillas de turnos"), "{body}");
    assert!(body.contains("Nombre de la plantilla"), "{body}");
    assert!(body.contains(">0/60<"), "the name counter: {body}");
    assert!(body.contains(">0/250<"), "the description counter: {body}");
    assert!(body.contains("Días de la plantilla"), "{body}");
    assert!(body.contains("Agregar turno"), "{body}");
    assert!(body.contains("Agregar día de descanso"), "{body}");
    assert!(body.contains("Resumen"), "{body}");
    assert!(body.contains("Duración del ciclo"), "{body}");
    assert!(body.contains("Horas de trabajo"), "{body}");
    assert!(body.contains("Guardar plantilla"), "{body}");
    let own = &body[body.find(r#"data-turnos="page""#).unwrap()..];
    assert!(!own.contains("<aside"), "no aside in the editor");

    // An existing one opens on its values, numbered.
    let (status, body) = page(
        &app,
        &format!("/admin/turnos?tab=plantillas&plantilla={id}"),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Editar plantilla de turnos"), "{body}");
    assert!(body.contains("value=\"Lunes a viernes\""), "{body}");
    assert!(body.contains(">15/60<"), "the name counter: {body}");
    assert_eq!(body.matches("Día de descanso").count(), 2, "{body}");
    assert!(body.contains("40h"), "the summary hours: {body}");
    assert!(
        !body.contains("40h totales"),
        "the editor is not the list: {body}"
    );

    // An unknown id says it does not exist.
    let (status, body) = page(
        &app,
        &format!("/admin/turnos?tab=plantillas&plantilla={}", Uuid::new_v4()),
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains(PATTERN_NOT_FOUND), "{body}");

    // Saving is the endpoint the editor calls; the stored days are ordered.
    let body = pattern_json(
        None,
        &pattern("Sólo lunes", &[Some(manana), None, Some(manana)]),
    );
    let (status, _, text) = post(&app, CreateShiftPattern::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let saved = Uuid::parse_str(text.trim_matches('"')).unwrap();
    assert_eq!(
        stored_days(&pool, saved).await,
        [
            (1, Some(manana), DEMO_ORG_ID),
            (2, None, DEMO_ORG_ID),
            (3, Some(manana), DEMO_ORG_ID)
        ]
    );
}

// ---------------------------------------------------------------------------
// Pieces of the "Plantillas de turnos" tab
// ---------------------------------------------------------------------------

fn worked_day(name: &str, color: &str, ranges: &[(&str, &str)]) -> PatternDay {
    PatternDay::worked(PatternShift {
        id: Uuid::new_v4(),
        name: name.into(),
        color: color.into(),
        ranges: ShiftRanges(
            ranges
                .iter()
                .map(|(start, end)| range(start, end))
                .collect(),
        ),
        description: String::new(),
    })
}

fn stored_pattern(name: &str, archived: bool, days: Vec<PatternDay>) -> ShiftPattern {
    ShiftPattern {
        id: Uuid::new_v4(),
        name: name.into(),
        description: String::new(),
        archived,
        in_use: false,
        days,
    }
}

#[test]
fn the_pattern_menu_edits_and_removes_or_reactivates() {
    let active = stored_pattern("Lunes a viernes", false, Vec::new());
    let keys = |pattern: &ShiftPattern| -> Vec<String> {
        super::patterns::menu_items(pattern)
            .into_iter()
            .map(|item| item.key)
            .collect()
    };
    assert_eq!(keys(&active), ["editar", "eliminar"]);
    let labels: Vec<String> = super::patterns::menu_items(&active)
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert_eq!(labels, ["Editar plantilla", "Eliminar plantilla"]);
    assert_eq!(
        super::patterns::action_for(&active, "editar"),
        Some(super::patterns::PatternAction::Edit)
    );
    assert_eq!(
        super::patterns::action_for(&active, "eliminar"),
        Some(super::patterns::PatternAction::Remove)
    );
    assert_eq!(super::patterns::action_for(&active, "reactivar"), None);
    assert_eq!(
        super::patterns::editor_href(&active),
        format!("/admin/turnos?tab=plantillas&plantilla={}", active.id)
    );

    let archived = stored_pattern("Vieja", true, Vec::new());
    assert_eq!(keys(&archived), ["editar", "reactivar"]);
    assert_eq!(
        super::patterns::action_for(&archived, "reactivar"),
        Some(super::patterns::PatternAction::Restore)
    );
    assert_eq!(super::patterns::action_for(&archived, "eliminar"), None);
    assert_eq!(super::patterns::action_for(&active, "otra"), None);
}

/// A pattern somebody has assigned is archived, not deleted, and the
/// confirmation says so before anything is sent.
#[test]
fn the_pattern_confirmation_says_an_assigned_pattern_is_archived() {
    Owner::new().with(|| {
        let mut pattern = stored_pattern("Lunes a viernes", false, Vec::new());
        pattern.in_use = true;
        let state = super::patterns::PatternsState::new();
        state.confirm_remove.set(Some(pattern.id));
        let html = view! { <super::patterns::RemoveConfirmation state patterns=vec![pattern]/> }
            .into_view()
            .to_html();
        assert!(
            html.contains(
                "Tiene asignaciones, así que se archiva: deja de ofrecerse y quienes la tienen \
                 asignada la siguen teniendo en su planificación."
            ),
            "{html}"
        );
        assert!(!html.contains("Se borra del repositorio"), "{html}");
        assert!(!state.busy.get_untracked(), "nothing was sent");
    });
}

/// "Eliminar plantilla" asks first, like the shift repository: the row menu
/// only opens the confirmation and the dialog's "Sí, eliminar" is what
/// deletes (nothing is on its way while the dialog is open).
#[test]
fn the_pattern_row_menu_asks_before_removing() {
    Owner::new().with(|| {
        let pattern = stored_pattern("Lunes a viernes", false, Vec::new());
        let state = super::patterns::PatternsState::new();

        // Editing still opens the editor straight away.
        assert_eq!(
            super::patterns::on_menu(state, &pattern, "editar"),
            Some(super::patterns::editor_href(&pattern))
        );
        // Removing only asks: the request waits for the confirmation.
        assert_eq!(super::patterns::on_menu(state, &pattern, "eliminar"), None);
        assert_eq!(state.confirm_remove.get_untracked(), Some(pattern.id));
        assert!(
            !state.busy.get_untracked(),
            "the menu must not send the removal"
        );
        assert_eq!(super::patterns::on_menu(state, &pattern, "otra"), None);

        // The confirmation names the pattern and offers the confirm.
        let html =
            view! { <super::patterns::RemoveConfirmation state patterns=vec![pattern.clone()]/> }
                .into_view()
                .to_html();
        assert!(
            html.contains(r#"data-turnos="confirmar-eliminar"#),
            "{html}"
        );
        assert!(
            html.contains("¿Eliminar la plantilla «Lunes a viernes»?"),
            "{html}"
        );
        assert!(
            html.contains("Se borra del repositorio con todos sus días."),
            "{html}"
        );
        assert!(html.contains("Sí, eliminar"), "{html}");
        assert!(html.contains("Volver"), "{html}");

        // "Volver" closes it and still nothing was sent.
        state.confirm_remove.set(None);
        let html = view! { <super::patterns::RemoveConfirmation state patterns=vec![pattern]/> }
            .into_view()
            .to_html();
        assert!(!html.contains("confirmar-eliminar"), "{html}");
        assert!(
            !state.busy.get_untracked(),
            "backing out sends nothing either"
        );
    });
}

#[test]
fn the_pattern_search_matches_the_name_ignoring_case() {
    let pattern = stored_pattern("Lunes a viernes", false, Vec::new());
    assert!(super::patterns::matches(&pattern, "  VIERNES "));
    assert!(super::patterns::matches(&pattern, ""));
    assert!(super::patterns::matches(&pattern, "   "));
    assert!(!super::patterns::matches(&pattern, "rotativa"));
}

#[test]
fn the_editor_adds_moves_and_removes_days_and_sums_the_cycle() {
    Owner::new().with(|| {
        let state = super::pattern_editor::PatternEditorState::new(None);
        // An empty pattern: the name is the first thing missing, then a day.
        assert_eq!(state.problem(), Some(PATTERN_NAME_REQUIRED));
        state.name.set("Lunes a viernes".into());
        assert_eq!(state.problem(), Some(PATTERN_DAYS_REQUIRED));

        state.add_rest_day();
        state.add_shift(template("Mañana", "brand", &[("09:00", "17:00")], false));
        state.add_shift(template(
            "Partido",
            "success",
            &[("09:00", "13:00"), ("14:00", "18:00")],
            false,
        ));
        assert_eq!(state.problem(), None);
        let days = state.days.get_untracked();
        assert_eq!(days.len(), 3);
        assert!(days[0].shift.is_none(), "the rest day stays first");
        assert_eq!(days[1].shift.as_ref().unwrap().name, "Mañana");
        assert_eq!(days[2].shift.as_ref().unwrap().name, "Partido");

        let totals = state.totals();
        assert_eq!(totals.cycle(), 3);
        assert_eq!(totals.shifts, 2);
        assert_eq!(totals.rest_days, 1);
        assert_eq!(totals.minutes, 16 * 60);
        assert_eq!(totals.total_hours(), "16h totales");

        // Moving the last one up and back, and removing the rest day.
        let partido = days[2].key;
        state.move_day(partido, -1);
        let names: Vec<String> = state
            .days
            .get_untracked()
            .iter()
            .map(|day| {
                day.shift
                    .as_ref()
                    .map_or("descanso".to_owned(), |s| s.name.clone())
            })
            .collect();
        assert_eq!(names, ["descanso", "Partido", "Mañana"]);
        state.move_day(partido, 1);
        state.move_day(partido, 1);
        let names: Vec<String> = state
            .days
            .get_untracked()
            .iter()
            .map(|day| {
                day.shift
                    .as_ref()
                    .map_or("descanso".to_owned(), |s| s.name.clone())
            })
            .collect();
        assert_eq!(names, ["descanso", "Mañana", "Partido"], "the end stays");
        state.remove_day(days[0].key);
        assert_eq!(state.days.get_untracked().len(), 2);
        assert_eq!(state.totals().rest_days, 0);

        // The days as typed, in order.
        let inputs = state.day_inputs();
        assert_eq!(inputs.len(), 2);
        assert_eq!(
            inputs[0].shift_id.as_deref(),
            Some(days[1].shift.as_ref().unwrap().id.to_string().as_str())
        );
        assert!(inputs[1].shift_id.is_some());
    });
}

#[test]
fn the_editor_opens_on_the_values_of_the_pattern() {
    Owner::new().with(|| {
        let pattern = stored_pattern(
            "Rotativa",
            false,
            vec![
                worked_day("Mañana", "brand", &[("09:00", "17:00")]),
                PatternDay::rest(),
            ],
        );
        let state = super::pattern_editor::PatternEditorState::new(Some(&pattern));
        assert_eq!(state.name.get_untracked(), "Rotativa");
        let days = state.days.get_untracked();
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].shift.as_ref().unwrap().name, "Mañana");
        assert!(days[1].shift.is_none());
        assert_eq!(state.totals().total_hours(), "8h totales");
    });
}

/// Each day's arrows are off only where the day cannot move: the first one
/// cannot go up and the last one cannot go down (they were the other way
/// round, so no day could be reordered). The editor's title is not a
/// second `<h1>`: the page's is "Repositorio de turnos".
#[test]
fn the_day_arrows_are_off_only_at_the_ends_and_the_title_is_no_h1() {
    let html = render_pattern_editor(Some(stored_pattern(
        "Rotativa",
        false,
        vec![
            worked_day("Mañana", "brand", &[("09:00", "17:00")]),
            PatternDay::rest(),
            worked_day("Noche", "done", &[("22:00", "06:00")]),
        ],
    )));
    let disabled = |label: &str| -> bool {
        let marker = format!(r#"aria-label="{label}""#);
        let tags = crate::test_support::open_tags(&html, &marker);
        assert_eq!(tags.len(), 1, "{label}: {html}");
        tags[0]
            .split(|c: char| c.is_whitespace() || c == '>')
            .any(|token| token == "disabled" || token == r#"disabled="""#)
    };
    for (label, off) in [
        ("Mover el día 1 arriba", true),
        ("Mover el día 1 abajo", false),
        ("Mover el día 2 arriba", false),
        ("Mover el día 2 abajo", false),
        ("Mover el día 3 arriba", false),
        ("Mover el día 3 abajo", true),
        ("Quitar el día 1", false),
        ("Quitar el día 3", false),
    ] {
        assert_eq!(disabled(label), off, "{label}");
    }

    assert!(!html.contains("<h1"), "{html}");
    assert!(html.contains(">Editar plantilla de turnos</h2>"), "{html}");
    let new = render_pattern_editor(None);
    assert!(!new.contains("<h1"), "{new}");
    assert!(new.contains(">Nueva plantilla de turnos</h2>"), "{new}");
}

#[test]
fn the_picker_offers_only_the_active_shifts() {
    Owner::new().with(|| {
        let state = super::pattern_editor::PatternEditorState::new(None);
        state.picker_open.set(true);
        let shifts = vec![
            template("Mañana", "brand", &[("09:00", "17:00")], false),
            template("Noche", "done", &[("22:00", "06:00")], false),
            template("Vieja", "warning", &[("14:00", "22:00")], true),
        ];
        let html = view! { <super::pattern_editor::ShiftPicker state shifts/> }
            .into_view()
            .to_html();
        assert!(html.contains("Agregar turno</h2>"), "{html}");
        assert_eq!(
            crate::test_support::open_tags(&html, r#"data-turnos="turno-disponible""#).len(),
            2,
            "{html}"
        );
        assert!(html.contains("09:00 - 17:00"), "{html}");
        assert!(html.contains(">8h<"), "the hours of the shift: {html}");
        assert!(
            !html.contains("Vieja"),
            "an archived shift is no option: {html}"
        );
        assert!(
            html.contains(r#"href="/admin/turnos?tab=turnos""#),
            "{html}"
        );
    });
}

#[sqlx::test(migrations = "./migrations")]
async fn pattern_writes_on_another_tenants_pattern_are_refused_over_http(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let manana = template_id(&pool, "Mañana").await;
    let other = other_org(&pool).await;
    let foreign = catalog::create_pattern(&pool, other, &pattern("Ajena", &[None]))
        .await
        .unwrap()
        .to_string();
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;
    let before = pattern_snapshot(&pool).await;
    for (path, body) in [
        (
            UpdateShiftPattern::PATH,
            pattern_json(Some(&foreign), &pattern("Propia", &[Some(manana)])),
        ),
        (DeleteShiftPattern::PATH, form_body(&[("id", &foreign)])),
        (RestoreShiftPattern::PATH, form_body(&[("id", &foreign)])),
    ] {
        let (status, _, text) = post(&app, path, &body, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {text}");
        assert!(text.contains(PATTERN_NOT_FOUND), "{path}: {text}");
    }
    assert_eq!(pattern_snapshot(&pool).await, before, "nothing written");
}

/// The picker of pattern days offers the shifts a user may really add as a
/// shift day, so the seeded rest-day marker (00:00–00:00, never editable
/// since T4a) is not one of them: a day that pointed at it would be a 0h
/// "turno", which is a rest day.
#[test]
fn the_pattern_picker_skips_the_legacy_rest_marker() {
    Owner::new().with(|| {
        let state = super::pattern_editor::PatternEditorState::new(None);
        state.picker_open.set(true);
        let shifts = vec![
            template("Mañana", "brand", &[("09:00", "17:00")], false),
            template("Descanso", "neutral", &[("00:00", "00:00")], false),
        ];
        let html = view! { <super::pattern_editor::ShiftPicker state shifts/> }
            .into_view()
            .to_html();
        assert!(
            !html.contains("00:00 - 00:00"),
            "the legacy rest marker is no option: {html}"
        );
    });
}

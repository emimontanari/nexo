//! Rules of the shift-template catalog (S10 of `odd/tasks/asistencia.md`,
//! issue #65), on the database and through the real server-fn endpoints:
//! what a template stores, the case-insensitive name, the night shift and
//! the refused equal range, archiving and restoring, the admin guard, and
//! the unchanged `/panel/turnos` roster.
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
    AdminShiftTemplates, ArchiveShiftTemplate, CreateShiftTemplate, RestoreShiftTemplate,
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

fn input(name: &str, color: &str, start: &str, end: &str) -> ShiftInput {
    ShiftInput {
        name: name.into(),
        color: color.into(),
        start_time: start.into(),
        end_time: end.into(),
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

/// Every stored column of every template, in a stable order: a write that
/// a refusal must not leave behind changes it.
async fn snapshot(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', tenant_id, id, name, color, start_time, end_time, \
                          archived_at IS NOT NULL) \
         FROM shifts ORDER BY tenant_id, start_time, name, id",
    )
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

fn create_body(name: &str, color: &str, start: &str, end: &str) -> String {
    form_body(&[
        ("input[name]", name),
        ("input[color]", color),
        ("input[start_time]", start),
        ("input[end_time]", end),
    ])
}

// ---------------------------------------------------------------------------
// S10: the catalog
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
    let row: (String, String, NaiveTime, NaiveTime, Uuid) = sqlx::query_as(
        "SELECT name, color, start_time, end_time, tenant_id FROM shifts WHERE id = $1",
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
            DEMO_ORG_ID
        )
    );

    let template = listed(&pool, "Guardia tarde").await;
    assert_eq!(template.color, "neutral");
    assert_eq!(template.range(), "08:15 a 16:45");
    assert_eq!(template.duration(), "8 h 30 min");
    assert!(!template.archived);
    assert!(!template.overnight());
    assert_eq!(template.assignments, 0);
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

    // Renaming another template to a taken name is refused too; keeping
    // its own name (in another case) is not a clash.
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
async fn an_equal_range_is_refused_and_a_night_shift_round_trips(pool: sqlx::PgPool) {
    let before = snapshot(&pool).await;
    assert_eq!(
        said(
            catalog::create(
                &pool,
                DEMO_ORG_ID,
                &input("Refuerzo", "brand", "10:00", "10:00")
            )
            .await
        ),
        SAME_START_END
    );
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");

    // 22:00–06:00 ends the next day: valid, 8 hours, marked as such.
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("Nocturno", "done", "22:00", "06:00"),
    )
    .await
    .unwrap();
    let template = listed(&pool, "Nocturno").await;
    assert!(template.overnight());
    assert_eq!(template.range(), "22:00 a 06:00");
    assert_eq!(template.duration(), "8 h");
    assert_eq!(template.color, "done");

    // Editing it to another overnight range keeps its duration.
    catalog::update(
        &pool,
        DEMO_ORG_ID,
        &id.to_string(),
        &input("Nocturno", "done", "23:00", "07:00"),
    )
    .await
    .unwrap();
    let template = listed(&pool, "Nocturno").await;
    assert_eq!(template.range(), "23:00 a 07:00");
    assert_eq!(template.duration(), "8 h");
    assert!(template.overnight());

    // Editing it to an equal range is refused and changes nothing.
    let before = snapshot(&pool).await;
    assert_eq!(
        said(
            catalog::update(
                &pool,
                DEMO_ORG_ID,
                &id.to_string(),
                &input("Nocturno", "done", "07:00", "07:00")
            )
            .await
        ),
        SAME_START_END
    );
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");
}

#[sqlx::test(migrations = "./migrations")]
async fn archiving_hides_it_from_the_catalog_and_keeps_the_roster(pool: sqlx::PgPool) {
    let employee_id = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let shift = template_id(&pool, "Mañana").await;
    // Rita works it every day of the company's week, plus the Sunday
    // before and the Monday after, which that week must not count. The
    // company is in Buenos Aires (UTC-3) and every zone is within 17 hours
    // of it, so the roster's own "today" is at most a day away from the
    // company's: its week always holds some of these days.
    assert_eq!(
        crate::leaves::clock::time_zone(&pool, DEMO_ORG_ID)
            .await
            .unwrap(),
        crate::leaves::clock::DEFAULT_TIME_ZONE
    );
    let monday = monday_of(company_today(&pool).await);
    let days: Vec<NaiveDate> = (0..9)
        .map(|offset| {
            monday
                .checked_sub_days(Days::new(1))
                .and_then(|sunday| sunday.checked_add_days(Days::new(offset)))
                .unwrap()
        })
        .collect();
    for day in days {
        sqlx::query(
            "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(employee_id)
        .bind(day)
        .bind(shift)
        .execute(&pool)
        .await
        .unwrap();
    }
    // The company's week counts its seven days and nothing around them.
    let template = listed(&pool, "Mañana").await;
    assert!(!template.archived);
    assert_eq!(template.assignments, 7);

    catalog::set_archived(&pool, DEMO_ORG_ID, &shift.to_string(), true)
        .await
        .unwrap();
    let template = listed(&pool, "Mañana").await;
    assert!(template.archived, "archived, not deleted");
    assert_eq!(template.assignments, 7, "its assignments keep counting");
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
    assert!(
        body.contains("09:00") && body.contains("17:00"),
        "its hours: {body}"
    );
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
    assert_eq!(restored.assignments, 0);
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
    assert!(template.overnight());

    // An equal range is refused through the endpoint with the field's text.
    let before = snapshot(&pool).await;
    let body = create_body("Refuerzo", "brand", "10:00", "10:00");
    let (status, _, text) = post(&app, CreateShiftTemplate::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(SAME_START_END), "{text}");
    assert_eq!(snapshot(&pool).await, before, "the refusal writes nothing");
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
    let other_shift = catalog::create(&pool, other, &input("Mañana", "brand", "09:00", "17:00"))
        .await
        .unwrap();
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
            said(catalog::set_archived(&pool, DEMO_ORG_ID, &raw, true).await),
            NOT_FOUND,
            "archive {raw}"
        );
    }
    let other_row: (String, bool) = sqlx::query_as(
        "SELECT name, archived_at IS NOT NULL FROM shifts WHERE id = $1 AND tenant_id = $2",
    )
    .bind(other_shift)
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(other_row, ("Mañana".to_owned(), false), "untouched");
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
            create_body("Nuevo", "brand", "09:00", "17:00"),
        ),
        (AdminShiftTemplates::PATH, String::new()),
        (
            UpdateShiftTemplate::PATH,
            form_body(&[
                ("id", &shift_id),
                ("input[name]", "Cambiado"),
                ("input[color]", "danger"),
                ("input[start_time]", "09:00"),
                ("input[end_time]", "17:00"),
            ]),
        ),
        (ArchiveShiftTemplate::PATH, form_body(&[("id", &shift_id)])),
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
// Pieces rendered on their own
// ---------------------------------------------------------------------------

fn template(name: &str, color: &str, start: &str, end: &str, archived: bool) -> ShiftTemplate {
    ShiftTemplate {
        id: Uuid::new_v4(),
        name: name.into(),
        color: color.into(),
        start_time: time(start),
        end_time: time(end),
        archived,
        assignments: 3,
    }
}

#[test]
fn the_catalog_table_shows_colour_hours_duration_and_usage() {
    let html = Owner::new().with(|| {
        let state = super::page::CatalogState::new();
        view! {
            <super::page::ShiftTable
                templates=vec![
                    template("Mañana", "brand", "09:00", "17:00", false),
                    template("Noche", "done", "22:00", "06:00", false),
                    template("Viejo", "warning", "14:00", "22:00", true),
                ]
                state
            />
        }
        .into_view()
        .to_html()
    });
    let rows = crate::test_support::open_tags(&html, "data-turnos=\"muestra\"");
    let colors: Vec<Option<&str>> = rows
        .iter()
        .map(|tag| crate::test_support::attr(tag, "data-color"))
        .collect();
    assert!(colors.contains(&Some("brand")), "{html}");
    assert!(colors.contains(&Some("done")), "{html}");
    assert!(html.contains(">Mañana</span>"), "{html}");
    assert!(html.contains("09:00 a 17:00"), "{html}");
    assert!(html.contains(">8 h</span>"), "{html}");
    assert!(html.contains("22:00 a 06:00"), "{html}");
    assert!(html.contains("+1 día"), "{html}");
    assert!(html.contains("3 asignaciones esta semana"), "{html}");
    assert!(html.contains(">Archivado</span>"), "{html}");
    assert!(
        html.contains(r#"aria-label="Acciones de Mañana""#),
        "{html}"
    );
}

#[test]
fn a_legacy_equal_range_row_is_not_offered_for_editing() {
    // The rest-day marker seeded by migration 0006 (00:00–00:00) cannot be
    // saved as it is, so its menu only archives or restores it.
    let keys = |template: &ShiftTemplate| -> Vec<String> {
        super::page::menu_items(template)
            .into_iter()
            .map(|item| item.key)
            .collect()
    };
    let rest = template("Descanso", "brand", "00:00", "00:00", false);
    assert_eq!(keys(&rest), ["archivar"]);
    assert_eq!(
        keys(&template("Descanso", "brand", "00:00", "00:00", true)),
        ["reactivar"]
    );
    // Every other template, a night shift too, keeps "Editar".
    assert_eq!(
        keys(&template("Noche", "done", "22:00", "06:00", false)),
        ["editar", "archivar"]
    );

    // Choosing "editar" on it anyway does not open the drawer.
    Owner::new().with(|| {
        let state = super::page::CatalogState::new();
        super::page::on_menu(state, &rest, "editar");
        assert!(!state.editor.open.get_untracked());
        let night = template("Noche", "done", "22:00", "06:00", false);
        super::page::on_menu(state, &night, "editar");
        assert!(state.editor.open.get_untracked());
    });
}

#[test]
fn the_editor_offers_the_six_colours_and_refuses_an_equal_range() {
    let html = Owner::new().with(|| {
        let state = super::editor::EditorState::new();
        state.open_new();
        state.name.set("Nocturno".into());
        state.start.set("10:00".into());
        state.end.set("10:00".into());
        let refresh = RwSignal::new(0);
        view! { <super::editor::ShiftEditor state refresh/> }
            .into_view()
            .to_html()
    });
    let swatches = crate::test_support::open_tags(&html, "data-turnos=\"muestra\"");
    assert_eq!(swatches.len(), 6, "{html}");
    let tokens: Vec<Option<&str>> = swatches
        .iter()
        .map(|tag| crate::test_support::attr(tag, "data-color"))
        .collect();
    assert_eq!(
        tokens,
        [
            Some("brand"),
            Some("success"),
            Some("warning"),
            Some("danger"),
            Some("neutral"),
            Some("done")
        ]
    );
    assert!(html.contains(SAME_START_END), "{html}");
    assert!(html.contains(r#"type="time""#), "{html}");
}

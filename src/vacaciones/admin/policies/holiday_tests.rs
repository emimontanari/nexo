//! "Feriados" (S8 of `odd/tasks/politicas-empresa.md`) through the real
//! router: its server fns are admin only and tenant-scoped (signed out,
//! leader, collaborator and another company's admin change nothing), the
//! values are checked, one holiday per day, only real changes reach the
//! history, and "Cargar los nacionales que falten" adds only the missing
//! days, once.

use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::super::super::tests::{app, form_body, login, org_b, page, post, user_with_legajo};
use super::holiday_types::{
    day_outside, day_outside_window, no_catalog, HolidayInput, HOLIDAY_DAY_REQUIRED,
    HOLIDAY_DAY_TAKEN, HOLIDAY_NAME_REQUIRED, HOLIDAY_NAME_TOO_LONG, HOLIDAY_UNKNOWN,
};
use super::server::{AdminLeavePolicy, DeleteHoliday, LoadNationalHolidays, SaveHoliday};
use super::types::{field_label, value_label, OPTION_INVALID};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{nesting_violations, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

/// Everything these fns may write for `tenant`: holidays and the log.
async fn rows(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'h', id, day, name, kind) FROM company_holidays \
           WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'c', field, old_value, new_value) \
           FROM leave_policy_changes WHERE tenant_id = $1 \
         ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(field, old, new)` of `tenant`'s log, oldest first: by `seq` (the
/// insertion order), never `changed_at`, which can tie or step back.
async fn log(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "SELECT field, old_value, new_value FROM leave_policy_changes WHERE tenant_id = $1 \
         ORDER BY seq",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn triple(field: &str, old: &str, new: &str) -> (String, String, String) {
    (field.to_owned(), old.to_owned(), new.to_owned())
}

/// `(day, name, kind)` of `tenant`'s holidays of `year`.
async fn holidays(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    year: i32,
) -> Vec<(NaiveDate, String, String)> {
    sqlx::query_as(
        "SELECT day, name, kind FROM company_holidays \
         WHERE tenant_id = $1 AND extract(year FROM day) = $2 ORDER BY day",
    )
    .bind(tenant)
    .bind(year)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn holiday_id(pool: &sqlx::PgPool, tenant: Uuid, day: &str) -> String {
    let id: Uuid = sqlx::query_scalar(
        "SELECT id FROM company_holidays WHERE tenant_id = $1 AND day = $2::date",
    )
    .bind(tenant)
    .bind(day)
    .fetch_one(pool)
    .await
    .unwrap();
    id.to_string()
}

fn body(id: &str, year: i32, day: &str, name: &str, kind: &str) -> String {
    form_body(&[
        ("input[id]", id),
        ("input[year]", &year.to_string()),
        ("input[day]", day),
        ("input[name]", name),
        ("input[kind]", kind),
    ])
}

/// The year in force in the demo company (the test clock), so the edits
/// stay inside the years the card shows in any year (S10 of
/// `odd/tasks/vacaciones-cierre.md`), and one of its days ("05-25").
fn this_year() -> i32 {
    crate::leaves::clock_tests::demo_today().year()
}

fn on(month_day: &str) -> String {
    format!("{}-{month_day}", this_year())
}

/// The demo company's holiday on `day`, added when the catalog the
/// migration loaded has none that day (any year but 2026 and 2027).
async fn ensure(pool: &sqlx::PgPool, day: &str, name: &str) {
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) \
         VALUES ($1, $2::date, $3, 'holiday') ON CONFLICT (tenant_id, day) DO NOTHING",
    )
    .bind(DEMO_ORG_ID)
    .bind(day)
    .bind(name)
    .execute(pool)
    .await
    .unwrap();
}

fn year_body(year: i32) -> String {
    form_body(&[("year", &year.to_string())])
}

/// An admin of another company (no legajo); returns the company.
async fn other_admin(pool: &sqlx::PgPool) -> Uuid {
    let (tenant, ..) = org_b(pool).await;
    let hash = crate::auth::ssr::hash_password(super::super::super::tests::PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'admin@b.test', $2, 'admin')",
    )
    .bind(tenant)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    tenant
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_of_the_company_changes_its_holidays(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let year = crate::leaves::clock_tests::demo_today().year();
    let own = format!("{year}-03-03");
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) \
         VALUES ($1, $2::date, 'Aniversario', 'holiday') ON CONFLICT DO NOTHING",
    )
    .bind(DEMO_ORG_ID)
    .bind(&own)
    .execute(&pool)
    .await
    .unwrap();
    let mine = holiday_id(&pool, DEMO_ORG_ID, &own).await;
    let other = other_admin(&pool).await;
    sqlx::query("DELETE FROM company_holidays WHERE tenant_id = $1 AND day = '2026-05-25'")
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let before = rows(&pool, DEMO_ORG_ID).await;
    let other_before = rows(&pool, other).await;
    let calls = [
        (
            SaveHoliday::PATH,
            body("", year, &format!("{year}-03-04"), "Propio de B", "holiday"),
        ),
        (
            SaveHoliday::PATH,
            body(&mine, year, &own, "Otro nombre", "holiday"),
        ),
        (DeleteHoliday::PATH, form_body(&[("id", &mine)])),
        (LoadNationalHolidays::PATH, year_body(2026)),
    ];
    let leader = login(&app, "lider@nexo.test").await;
    let employee = login(&app, "colab@nexo.test").await;
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(employee.as_str()), DENIED),
    ] {
        for (path, body) in &calls {
            let (status, _, text) = post(&app, path, body, session).await;
            assert_eq!(
                status,
                crate::refusals::status_of(expected),
                "{path}: {text}"
            );
            assert!(text.contains(expected), "{path} as {session:?}: {text}");
        }
    }
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before, "nothing written");
    assert_eq!(rows(&pool, other).await, other_before, "nor in the other");
    // Another company's admin: this one's ids are unknown to them; what
    // they add or load lands in their own company.
    let foreign = login(&app, "admin@b.test").await;
    for ((path, body), expected) in calls
        .iter()
        .zip(["", HOLIDAY_UNKNOWN, HOLIDAY_UNKNOWN, "1"])
    {
        let (status, _, text) = post(&app, path, body, Some(&foreign)).await;
        if expected.is_empty() || expected == "1" {
            assert_eq!(status, StatusCode::OK, "{path}: {text}");
            if !expected.is_empty() {
                assert_eq!(text, expected, "{path}");
            }
        } else {
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {text}");
            assert!(text.contains(expected), "{path}: {text}");
        }
    }
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before, "nothing written");
    assert_eq!(log(&pool, other).await.len(), 2, "their add and their load");
    let (_, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&foreign)).await;
    assert!(!text.contains("Aniversario"), "{text}");
    assert!(text.contains("Propio de B"), "{text}");
    let admin = {
        user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
        login(&app, "admin@nexo.test").await
    };
    let (_, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert!(
        text.contains("Aniversario") && !text.contains("Propio de B"),
        "{text}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn holidays_are_checked_and_one_per_day(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let y = this_year();
    ensure(&pool, &on("05-25"), "Día de la Revolución de Mayo").await;
    ensure(&pool, &on("12-25"), "Navidad").await;
    let mayo = holiday_id(&pool, DEMO_ORG_ID, &on("05-25")).await;
    let before = rows(&pool, DEMO_ORG_ID).await;
    let long = "x".repeat(81);
    let outside = day_outside(y);
    let next_year = format!("{}-01-05", y + 1);
    for (body, expected) in [
        (
            body("", y, &on("05-04"), "  ", "holiday"),
            HOLIDAY_NAME_REQUIRED,
        ),
        (
            body("", y, &on("05-04"), &long, "holiday"),
            HOLIDAY_NAME_TOO_LONG,
        ),
        (body("", y, "", "Día", "holiday"), HOLIDAY_DAY_REQUIRED),
        (
            body("", y, &on("02-30"), "Día", "holiday"),
            HOLIDAY_DAY_REQUIRED,
        ),
        (body("", y, &next_year, "Día", "holiday"), outside.as_str()),
        (body("", y, &on("05-04"), "Día", "fiesta"), OPTION_INVALID),
        (
            body("", y, &on("05-25"), "Otro", "holiday"),
            HOLIDAY_DAY_TAKEN,
        ),
        (
            body(&mayo, y, &on("12-25"), "Mayo", "holiday"),
            HOLIDAY_DAY_TAKEN,
        ),
        (
            body(
                &Uuid::new_v4().to_string(),
                y,
                &on("05-04"),
                "Día",
                "holiday",
            ),
            HOLIDAY_UNKNOWN,
        ),
        (
            body("zzz", y, &on("05-04"), "Día", "holiday"),
            HOLIDAY_UNKNOWN,
        ),
    ] {
        let (status, _, text) = post(&app, SaveHoliday::PATH, &body, Some(&admin)).await;
        assert_eq!(
            status,
            crate::refusals::status_of(expected),
            "{expected}: {text}"
        );
        assert!(text.contains(expected), "{expected}: {text}");
    }
    assert_eq!(day_outside(2026), "Elegí una fecha de 2026.");
    assert_eq!(HOLIDAY_DAY_TAKEN, "Ya hay un feriado cargado ese día.");
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before, "nothing written");
}

#[sqlx::test(migrations = "./migrations")]
async fn only_real_changes_reach_the_history(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let y = this_year();
    // 1/5 and 25/5 of the year in force (the catalog's in 2026 and 2027).
    ensure(&pool, &on("05-01"), "Día del Trabajo").await;
    ensure(&pool, &on("05-25"), "Día de la Revolución de Mayo").await;
    let save = |body: String| {
        let (app, admin) = (app.clone(), admin.clone());
        async move {
            let (status, _, text) = post(&app, SaveHoliday::PATH, &body, Some(&admin)).await;
            assert_eq!(status, StatusCode::OK, "{text}");
        }
    };
    save(body("", y, &on("05-04"), " Día de la empresa ", "holiday")).await;
    let first = triple(
        &format!("holiday:{y}-05-04"),
        "",
        "Día de la empresa (Feriado)",
    );
    assert_eq!(log(&pool, DEMO_ORG_ID).await, std::slice::from_ref(&first));
    let id = holiday_id(&pool, DEMO_ORG_ID, &on("05-04")).await;
    // The same values again: nothing.
    save(body(&id, y, &on("05-04"), "Día de la empresa", "holiday")).await;
    assert_eq!(log(&pool, DEMO_ORG_ID).await.len(), 1);
    // Renamed: one row on its day.
    save(body(&id, y, &on("05-04"), "Aniversario", "non_working")).await;
    let renamed = triple(
        &format!("holiday:{y}-05-04"),
        "Día de la empresa (Feriado)",
        "Aniversario (Día no laborable)",
    );
    // Moved: it leaves one day and arrives on the other.
    save(body(&id, y, &on("05-05"), "Aniversario", "non_working")).await;
    let left = triple(
        &format!("holiday:{y}-05-04"),
        "Aniversario (Día no laborable)",
        "",
    );
    let arrived = triple(
        &format!("holiday:{y}-05-05"),
        "",
        "Aniversario (Día no laborable)",
    );
    assert_eq!(
        holidays(&pool, DEMO_ORG_ID, y)
            .await
            .iter()
            .filter(|h| h.0.month() == 5)
            .count(),
        3,
        "1/5, 5/5 and 25/5"
    );
    let (status, _, text) = post(
        &app,
        DeleteHoliday::PATH,
        &form_body(&[("id", &id)]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let deleted = triple(
        &format!("holiday:{y}-05-05"),
        "Aniversario (Día no laborable)",
        "",
    );
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        [first, renamed, left, arrived, deleted]
    );
    let (_, _, text) = post(
        &app,
        DeleteHoliday::PATH,
        &form_body(&[("id", &id)]),
        Some(&admin),
    )
    .await;
    assert!(text.contains(HOLIDAY_UNKNOWN), "{text}");
    assert_eq!(field_label("holiday:2026-05-25", None), "Feriado 25/5/2026");
    assert_eq!(value_label("holiday:2026-05-25", ""), "—");
    assert_eq!(
        value_label(
            "holiday:2026-05-25",
            "Día de la Revolución de Mayo (Feriado)"
        ),
        "Día de la Revolución de Mayo (Feriado)"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn loading_the_nationals_adds_only_the_missing_days_once(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let (other, ..) = org_b(&pool).await;
    sqlx::raw_sql(
        "DELETE FROM company_holidays WHERE day IN ('2026-05-25', '2026-12-25'); \
         UPDATE company_holidays SET name = 'Independencia' WHERE day = '2026-07-09';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let other_before = rows(&pool, other).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let load = |year: i32| {
        let (app, admin) = (app.clone(), admin.clone());
        async move {
            post(
                &app,
                LoadNationalHolidays::PATH,
                &year_body(year),
                Some(&admin),
            )
            .await
        }
    };
    let (status, _, text) = load(2026).await;
    assert_eq!((status, text.as_str()), (StatusCode::OK, "2"));
    let y2026 = holidays(&pool, DEMO_ORG_ID, 2026).await;
    assert_eq!(y2026.len(), 19);
    assert!(
        y2026.iter().any(|h| h.1 == "Independencia"),
        "kept as edited"
    );
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        [
            triple(
                "holiday:2026-05-25",
                "",
                "Día de la Revolución de Mayo (Feriado)"
            ),
            triple("holiday:2026-12-25", "", "Navidad (Feriado)"),
        ]
    );
    // Again: nothing to add, nothing logged.
    let before = rows(&pool, DEMO_ORG_ID).await;
    let (status, _, text) = load(2026).await;
    assert_eq!((status, text.as_str()), (StatusCode::OK, "0"));
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before);
    // A year without a list.
    let (status, _, text) = load(2028).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(text.contains(&no_catalog(2028)), "{text}");
    assert_eq!(
        no_catalog(2028),
        "Todavía no hay lista nacional para 2028: cargalos a mano."
    );
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before);
    // 2027 emptied by hand: all 17 back.
    sqlx::query("DELETE FROM company_holidays WHERE tenant_id = $1 AND day >= '2027-01-01'")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let (_, _, text) = load(2027).await;
    assert_eq!(text, "17");
    assert_eq!(holidays(&pool, DEMO_ORG_ID, 2027).await.len(), 17);
    assert_eq!(rows(&pool, other).await, other_before, "tenants isolated");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_tab_shows_the_holidays_card_to_admins(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let year = crate::leaves::clock_tests::demo_today().year();
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) \
         VALUES ($1, make_date($2, 3, 3), 'Aniversario', 'holiday')",
    )
    .bind(DEMO_ORG_ID)
    .bind(year)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, body) = page(&app, "/admin/vacaciones?tab=politicas", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert_eq!(
        open_tags(&body, r#"data-politicas="feriados-card""#).len(),
        1
    );
    assert!(
        body.contains(&format!(r#"data-feriado="{year}-03-03""#)),
        "{body}"
    );
    assert!(body.contains(">Aniversario</td>"));
    assert!(!body.contains("window.confirm"));
}

/// A holiday is only saved on a day the card can show (the year in force
/// in the company's zone, the one before and the next): an edit that
/// moves it further is refused, so it never leaves the list unreachable.
#[sqlx::test(migrations = "./migrations")]
async fn a_holiday_stays_in_the_years_the_card_shows(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    // The year the server reads, from the same zone function.
    let year = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .year();
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) \
         VALUES ($1, make_date($2, 1, 15), 'Aniversario', 'holiday')",
    )
    .bind(DEMO_ORG_ID)
    .bind(year)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let id = holiday_id(&pool, DEMO_ORG_ID, &format!("{year}-01-15")).await;
    let window = day_outside_window(year);
    assert_eq!(
        window,
        format!("Elegí una fecha entre {} y {}.", year - 1, year + 1)
    );
    assert!(HolidayInput::is_day_error(&window));

    let before = rows(&pool, DEMO_ORG_ID).await;
    for (id, year_on_screen, day) in [
        // An edit moved two years ahead or back, or far away.
        (id.as_str(), year, format!("{}-01-15", year + 2)),
        (id.as_str(), year, format!("{}-12-30", year - 2)),
        (id.as_str(), year, "1999-01-15".to_owned()),
        // A new one on a year the card does not offer.
        ("", year + 2, format!("{}-01-16", year + 2)),
    ] {
        let call = body(id, year_on_screen, &day, "Aniversario", "holiday");
        let (status, _, text) = post(&app, SaveHoliday::PATH, &call, Some(&admin)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{day}: {text}");
        assert!(text.contains(&window), "{day}: {text}");
    }
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before, "nothing written");

    // The year before and the next are on the card: moving there is fine.
    for day in [format!("{}-01-14", year + 1), format!("{}-01-14", year - 1)] {
        let call = body(&id, year, &day, "Aniversario", "holiday");
        let (status, _, text) = post(&app, SaveHoliday::PATH, &call, Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{day}: {text}");
        let moved = holiday_id(&pool, DEMO_ORG_ID, &day).await;
        assert_eq!(moved, id);
    }
}

/// Two changes of the same field written at the same instant (two fast
/// transactions can share `changed_at`'s microsecond) keep the order they
/// were written in: `changed_at` alone does not decide it.
#[sqlx::test(migrations = "./migrations")]
async fn the_history_keeps_the_insertion_order_of_a_tied_instant(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let field = format!("holiday:{}-05-04", this_year());
    // The same field and the same instant, in this order.
    for (old, new) in [("", "Primero"), ("Primero", "Segundo")] {
        sqlx::query(
            "INSERT INTO leave_policy_changes \
                 (tenant_id, changed_at, field, old_value, new_value) \
             VALUES ($1, '2026-12-08 12:00:00+00', $2, $3, $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(&field)
        .bind(old)
        .bind(new)
        .execute(&pool)
        .await
        .unwrap();
    }

    let (status, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let shown: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
    let history: Vec<(String, String)> = shown["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["old_value"].as_str().unwrap().to_owned(),
                c["new_value"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        history,
        [
            ("Primero".to_owned(), "Segundo".to_owned()),
            (String::new(), "Primero".to_owned()),
        ],
        "newest insert first, {text}"
    );
}

/// `(field, new, seq)` of the demo log as the history reads it: newest
/// recorded first (`seq`).
async fn shown_log(pool: &sqlx::PgPool) -> Vec<(String, String, i64)> {
    sqlx::query_as(
        "SELECT field, new_value, seq FROM leave_policy_changes WHERE tenant_id = $1 \
         ORDER BY seq DESC",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Migration 0021 on a database at 0020 that already has a log: every row
/// is kept with a distinct `seq`, the history shows the old rows in the
/// order it showed them (`changed_at DESC, field`; the later write first
/// within one instant and field), and a change written after it sorts
/// after all of them.
#[sqlx::test(migrations = false)]
async fn the_history_tiebreaker_reaches_an_existing_log(pool: sqlx::PgPool) {
    let full = sqlx::migrate!("./migrations");
    let mut upto20 = sqlx::migrate!("./migrations");
    upto20.migrations =
        std::borrow::Cow::Owned(full.iter().filter(|m| m.version <= 20).cloned().collect());
    upto20.run(&pool).await.unwrap();
    // In write order: three fields at one instant (not in field order),
    // one field twice at a later instant, one earlier row.
    let seed = [
        ("2026-01-01 10:00:00+00", "b", "B"),
        ("2026-01-01 10:00:00+00", "a", "A"),
        ("2026-01-01 10:00:00+00", "c", "C"),
        ("2026-02-01 10:00:00+00", "x", "Primero"),
        ("2026-02-01 10:00:00+00", "x", "Segundo"),
        ("2025-12-01 10:00:00+00", "z", "Z"),
    ];
    for (at, field, new) in seed {
        sqlx::query(
            "INSERT INTO leave_policy_changes \
                 (tenant_id, changed_at, field, old_value, new_value) \
             VALUES ($1, $2::timestamptz, $3, '', $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(at)
        .bind(field)
        .bind(new)
        .execute(&pool)
        .await
        .unwrap();
    }
    let before: Vec<(String, String)> = sqlx::query_as(
        "SELECT field, new_value FROM leave_policy_changes WHERE tenant_id = $1 \
         ORDER BY changed_at DESC, field",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();

    full.run(&pool).await.unwrap();
    let shown = shown_log(&pool).await;
    let order: Vec<(&str, &str)> = shown
        .iter()
        .map(|(f, n, _)| (f.as_str(), n.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            ("x", "Segundo"),
            ("x", "Primero"),
            ("a", "A"),
            ("b", "B"),
            ("c", "C"),
            ("z", "Z"),
        ],
        "{shown:?}"
    );
    // Where the old order decided (no tie of instant and field), it holds.
    let old: Vec<(&str, &str)> = before
        .iter()
        .filter(|(f, _)| f != "x")
        .map(|(f, n)| (f.as_str(), n.as_str()))
        .collect();
    let new: Vec<(&str, &str)> = order.iter().copied().filter(|(f, _)| *f != "x").collect();
    assert_eq!(new, old);
    let mut seqs: Vec<i64> = shown.iter().map(|(_, _, s)| *s).collect();
    seqs.sort_unstable();
    seqs.dedup();
    assert_eq!(seqs, [1, 2, 3, 4, 5, 6], "one seq per row: {shown:?}");

    // A change written after the migration, even stamped at an old instant,
    // shows first: its seq is above every backfilled one.
    sqlx::query(
        "INSERT INTO leave_policy_changes (tenant_id, changed_at, field, old_value, new_value) \
         VALUES ($1, '2026-01-01 10:00:00+00', 'd', '', 'D')",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let shown = shown_log(&pool).await;
    assert_eq!(shown[0].0, "d", "{shown:?}");
    assert_eq!(shown[0].2, 7, "{shown:?}");
    // `seq` is the database's to give, and it is required and unique.
    let column: (String, String, String) = sqlx::query_as(
        "SELECT is_nullable, is_identity, identity_generation \
           FROM information_schema.columns \
          WHERE table_name = 'leave_policy_changes' AND column_name = 'seq'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, ("NO".into(), "YES".into(), "ALWAYS".into()));
}

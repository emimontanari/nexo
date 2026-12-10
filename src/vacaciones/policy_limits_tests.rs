//! Área quota and blocked dates (S6, S7 of `odd/tasks/politicas-empresa.md`)
//! against the database and the real router: blocked dates refuse own and
//! on-behalf requests at "impide pedir" (nothing written), only warn
//! otherwise and show as warnings to the approver; the quota warns in the
//! approver's detail and never stops a request or its approval; the
//! drawer's quota question keeps the overlaps' scope; both calendars mark
//! the blocked days and list them in the legend.

use axum::http::StatusCode;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::quota::AreaQuota;
use super::tests::{
    app, form_body, insert_request, login, page, post, region, type_id, user_with_legajo,
};
use crate::auth::{AuthUser, Role};
use crate::leaves::warnings::LeaveWarning;
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";

/// The first Monday at least 40 days from today in the demo company.
fn monday() -> NaiveDate {
    let mut day = crate::leaves::clock_tests::demo_today() + Days::new(40);
    while day.weekday() != Weekday::Mon {
        day = day.succ_opt().unwrap();
    }
    day
}

fn plus(day: NaiveDate, n: u64) -> NaiveDate {
    day + Days::new(n)
}

fn input(code: &str, start: NaiveDate, end: NaiveDate) -> LeaveRequestInput {
    LeaveRequestInput {
        hours: None,
        leave_type_code: code.into(),
        start_date: start.to_string(),
        end_date: end.to_string(),
        reason: None,
    }
}

async fn auth(pool: &sqlx::PgPool, email: &str) -> AuthUser {
    let (id, tenant_id, role, employee_id): (Uuid, Uuid, String, Option<Uuid>) =
        sqlx::query_as("SELECT id, tenant_id, role, employee_id FROM users WHERE email = $1")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap();
    AuthUser {
        id,
        tenant_id,
        email: email.into(),
        role: [Role::Admin, Role::Leader, Role::Employee]
            .into_iter()
            .find(|r| r.as_str() == role)
            .unwrap(),
        employee_id,
        employee_full_name: None,
    }
}

async fn requests(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

fn said<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

/// Blocks `start`–`end` of the demo company as "Cierre" at `level`.
async fn block(pool: &sqlx::PgPool, start: NaiveDate, end: NaiveDate, level: &str) {
    sqlx::query(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, 'Cierre', $2, $3, $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(start)
    .bind(end)
    .bind(level)
    .execute(pool)
    .await
    .unwrap();
}

fn closure_text(start: NaiveDate, end: NaiveDate) -> String {
    format!(
        "Cae en fechas bloqueadas: Cierre (del {}/{} al {}/{}).",
        start.day(),
        start.month(),
        end.day(),
        end.month()
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn blocked_dates_refuse_own_and_on_behalf_requests_and_write_nothing(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let m = monday();
    // Blocked: the second week (Monday m+7 to Sunday m+13).
    let (from, to) = (plus(m, 7), plus(m, 13));
    block(&pool, from, to, "block").await;
    let refused = format!("No se puede pedir: {}", closure_text(from, to));
    let create = |code: &'static str, start, end| {
        let pool = pool.clone();
        async move {
            crate::leaves::ssr::create(&pool, DEMO_ORG_ID, ana, &input(code, start, end)).await
        }
    };

    let before = requests(&pool).await;
    // Ending on its first day, starting on its last one, around it.
    for (start, end) in [(m, from), (to, plus(to, 7)), (m, plus(m, 20))] {
        assert_eq!(
            said(create("vacaciones", start, end).await),
            refused,
            "{start} – {end}"
        );
    }
    let behalf = crate::vacaciones::team::ssr::create_for(
        &pool,
        &admin,
        &ana.to_string(),
        &input("vacaciones", m, plus(m, 13)),
    )
    .await;
    assert_eq!(said(behalf), refused, "on behalf too");
    assert_eq!(requests(&pool).await, before, "nothing written");

    // The days next to it are free; a type that does not deduct is never
    // refused.
    assert_eq!(said(create("vacaciones", m, plus(m, 6)).await), "ok");
    assert_eq!(said(create("enfermedad", from, to).await), "ok");
    assert_eq!(requests(&pool).await, before + 2);

    // With another blocking rule: one message, the rules first.
    sqlx::query("INSERT INTO leave_request_rules (tenant_id, monday_level) VALUES ($1, 'block')")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let tuesday = plus(from, 1);
    assert_eq!(
        said(create("vacaciones", tuesday, plus(tuesday, 13)).await),
        format!(
            "No se puede pedir: {} {}",
            LeaveWarning::NotMonday.text(),
            closure_text(from, to)
        )
    );
    assert_eq!(requests(&pool).await, before + 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn warn_level_dates_only_warn_and_the_approver_sees_both_levels(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let m = monday();
    let (from, to) = (plus(m, 7), plus(m, 13));
    block(&pool, from, to, "warn").await;
    let id = crate::leaves::ssr::create(
        &pool,
        DEMO_ORG_ID,
        ana,
        &input("vacaciones", m, plus(m, 13)),
    )
    .await
    .expect("a warning never refuses");
    let detail = |id: Uuid| {
        let (pool, admin) = (pool.clone(), admin.clone());
        async move {
            crate::vacaciones::detail::ssr::detail(&pool, &admin, &id.to_string())
                .await
                .unwrap()
                .warnings
        }
    };
    let warned = LeaveWarning::BlockedDates {
        name: "Cierre".into(),
        start: from,
        end: to,
        blocks: false,
    };
    assert!(detail(id).await.contains(&warned));

    // Set to block after it was asked: the approver still sees a warning.
    sqlx::query("UPDATE leave_blocked_dates SET level = 'block'")
        .execute(&pool)
        .await
        .unwrap();
    let shown = detail(id).await;
    assert!(
        shown.contains(&LeaveWarning::BlockedDates {
            name: "Cierre".into(),
            start: from,
            end: to,
            blocks: true,
        }),
        "{shown:?}"
    );
    // A type that does not deduct: no blocked-date warning. (Beto's: Ana's
    // vacation already takes these days, S1 of `vacaciones-cierre`.)
    let beto = user_with_legajo(&pool, "beto@nexo.test", "Beto", Role::Employee).await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let other = insert_request(
        &pool,
        DEMO_ORG_ID,
        beto,
        permiso,
        (from, to),
        "pending",
        None,
    )
    .await;
    assert!(detail(other)
        .await
        .iter()
        .all(|w| !matches!(w, LeaveWarning::BlockedDates { .. })));
}

/// Ops (cap 1) with Ana and Bea; Bea is away (approved) on `day`.
async fn ops(pool: &sqlx::PgPool, day: NaiveDate) -> (Uuid, Uuid, Uuid) {
    let ana = user_with_legajo(pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let bea = user_with_legajo(pool, "bea@nexo.test", "Bea", Role::Employee).await;
    let lidia = user_with_legajo(pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    let ops: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, max_absent) VALUES ($1, 'Ops', 1) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE employees SET department_id = $1 WHERE id = ANY($2)")
        .bind(ops)
        .bind(vec![ana, bea])
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(lidia)
        .bind(ana)
        .execute(pool)
        .await
        .unwrap();
    let permiso = type_id(pool, DEMO_ORG_ID, "enfermedad").await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        bea,
        permiso,
        (day, day),
        "approved",
        None,
    )
    .await;
    (ana, bea, lidia)
}

#[sqlx::test(migrations = "./migrations")]
async fn the_quota_warns_the_approver_and_never_stops_a_request(pool: sqlx::PgPool) {
    let m = monday();
    let (ana, ..) = ops(&pool, plus(m, 2)).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let admin = auth(&pool, "admin@nexo.test").await;
    // Any type: a permiso that does not deduct balance.
    let id =
        crate::leaves::ssr::create(&pool, DEMO_ORG_ID, ana, &input("enfermedad", m, plus(m, 4)))
            .await
            .expect("the quota never refuses");
    let shown = crate::vacaciones::detail::ssr::detail(&pool, &admin, &id.to_string())
        .await
        .unwrap();
    assert_eq!(
        shown.warnings,
        vec![LeaveWarning::AreaQuota {
            area: "Ops".into(),
            absent: 2,
            max: 1,
            day: plus(m, 2),
            more: 0,
        }]
    );
    crate::leaves::ssr::decide(&pool, &admin, id, true)
        .await
        .expect("approved anyway");
    // Decided: no warnings any more.
    let shown = crate::vacaciones::detail::ssr::detail(&pool, &admin, &id.to_string())
        .await
        .unwrap();
    assert_eq!(shown.warnings, Vec::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_drawer_quota_keeps_the_overlaps_scope(pool: sqlx::PgPool) {
    let m = monday();
    let (ana, bea, _) = ops(&pool, m).await;
    let app = app(pool.clone());
    let body = |person: &str| {
        form_body(&[
            ("start", &m.to_string()),
            ("end", &plus(m, 1).to_string()),
            ("employee_id", person),
        ])
    };
    let (status, _, text) = post(&app, AreaQuota::PATH, &body(""), None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");

    let own = login(&app, "ana@nexo.test").await;
    let (status, _, text) = post(&app, AreaQuota::PATH, &body(""), Some(&own)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""absent":2"#), "{text}");
    assert!(text.contains(r#""area":"Ops""#), "{text}");
    assert!(!text.contains("Bea"), "never who is away: {text}");
    // Someone else's: only for who manages them.
    let (_, _, text) = post(&app, AreaQuota::PATH, &body(&bea.to_string()), Some(&own)).await;
    assert!(text.contains(DENIED), "{text}");
    let leader = login(&app, "lidia@nexo.test").await;
    let (status, _, text) = post(
        &app,
        AreaQuota::PATH,
        &body(&ana.to_string()),
        Some(&leader),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""absent":2"#), "{text}");
    let (_, _, text) = post(
        &app,
        AreaQuota::PATH,
        &body(&bea.to_string()),
        Some(&leader),
    )
    .await;
    assert!(text.contains(DENIED), "not Lidia's report: {text}");
    // Bea's own question: the same day counts her once.
    let bea_session = login(&app, "bea@nexo.test").await;
    let (_, _, text) = post(&app, AreaQuota::PATH, &body(""), Some(&bea_session)).await;
    assert!(text.contains(r#""warning":null"#), "{text}");
}

/// The header cell of `day` in a calendar page.
fn header(body: &str, day: NaiveDate) -> &str {
    open_tags(body, &format!(r#"data-day="{day}""#))[0]
}

#[sqlx::test(migrations = "./migrations")]
async fn both_calendars_mark_the_blocked_days_and_list_them(pool: sqlx::PgPool) {
    let today = crate::leaves::clock_tests::demo_today();
    let this = |n: u32| today.with_day(n).unwrap();
    user_with_legajo(&pool, "pablo@nexo.test", "Pablo", Role::Employee).await;
    let rita = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let lidia = user_with_legajo(&pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(lidia)
        .bind(rita)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let pages = [
        ("pablo@nexo.test", "/panel/vacaciones?tab=calendario"),
        ("lidia@nexo.test", "/panel/aprobaciones?tab=calendario"),
    ];
    for (email, path) in pages {
        let session = login(&app, email).await;
        let (_, body) = page(&app, path, &session).await;
        assert!(header(&body, this(10)).contains("data-day"), "{path}");
        assert!(attr(header(&body, this(10)), "data-marked").is_none());
        assert!(!body.contains("Fechas bloqueadas"), "{path}: none yet");
    }

    block(&pool, this(10), this(12), "block").await;
    let label = format!("Cierre (del 10/{m} al 12/{m})", m = today.month());
    for (email, path) in pages {
        let session = login(&app, email).await;
        let (status, body) = page(&app, path, &session).await;
        assert_eq!(status, StatusCode::OK);
        for n in [10, 11, 12] {
            let cell = header(&body, this(n));
            assert_eq!(attr(cell, "data-marked"), Some(""), "{path} day {n}");
            assert_eq!(attr(cell, "title"), Some(label.as_str()), "{path}");
        }
        for n in [9, 13] {
            assert!(attr(header(&body, this(n)), "data-marked").is_none(), "{n}");
        }
        // Read aloud with the day and its level; named in its columns
        // (S6 of `odd/tasks/licencias-referencia.md`).
        assert!(
            body.contains(&format!(", Fecha bloqueada: {label}, impide pedir</span>")),
            "{path}"
        );
        assert!(body.contains("Cierre</span>"), "{path}: in its columns");
        let legend = region(&body, r#"data-calendario="leyenda""#);
        assert!(legend.contains("Fecha bloqueada</li>"), "{legend}");
    }
}

//! Request rules at "impide pedir" (S3 of `odd/tasks/politicas-empresa.md`)
//! against the database: the server refuses the request, own and on
//! behalf, naming every blocking rule, and writes nothing; types that do
//! not deduct are never refused; the approver still sees the warning.

use chrono::{Datelike, Days, NaiveDate, Weekday};
use uuid::Uuid;

use super::super::super::tests::{insert_request, type_id, user_with_legajo};
use crate::auth::{AuthUser, Role};
use crate::leaves::rules::{RequestRules, RuleLevel};
use crate::leaves::warnings::LeaveWarning;
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;

/// Stores `rules` as `tenant`'s request rules.
pub(super) async fn set_rules(pool: &sqlx::PgPool, tenant: Uuid, rules: RequestRules) {
    use crate::leaves::rules::Choice;
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level, min_stretch_level, \
             min_stretch_days, window_level, window_from_month, window_from_day, \
             window_to_month, window_to_day, notice_level, notice_days) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         ON CONFLICT (tenant_id) DO UPDATE SET monday_level = $2, min_stretch_level = $3, \
             min_stretch_days = $4, window_level = $5, window_from_month = $6, \
             window_from_day = $7, window_to_month = $8, window_to_day = $9, \
             notice_level = $10, notice_days = $11",
    )
    .bind(tenant)
    .bind(rules.monday.code())
    .bind(rules.min_stretch.code())
    .bind(rules.min_stretch_days as i32)
    .bind(rules.window.code())
    .bind(rules.window_from.month as i32)
    .bind(rules.window_from.day as i32)
    .bind(rules.window_to.month as i32)
    .bind(rules.window_to.day as i32)
    .bind(rules.notice.code())
    .bind(rules.notice_days as i32)
    .execute(pool)
    .await
    .unwrap();
}

/// The signed-in user behind `email`.
pub(super) async fn auth(pool: &sqlx::PgPool, email: &str) -> AuthUser {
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

/// The first Tuesday at least 40 days from today in the demo company.
fn tuesday() -> NaiveDate {
    let mut day = crate::leaves::clock_tests::demo_today() + Days::new(40);
    while day.weekday() != Weekday::Tue {
        day = day.succ_opt().unwrap();
    }
    day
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

async fn requests(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

fn said<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::super::super::request::error_text(&err),
    }
}

fn not_monday() -> String {
    format!("No se puede pedir: {}", LeaveWarning::NotMonday.text())
}

#[sqlx::test(migrations = "./migrations")]
async fn a_blocking_rule_refuses_an_own_request_and_writes_nothing(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let (tue, week) = (tuesday(), tuesday() + Days::new(6));
    let create = |code: &'static str, start, end| {
        let pool = pool.clone();
        async move {
            crate::leaves::ssr::create(&pool, DEMO_ORG_ID, ana, &input(code, start, end)).await
        }
    };
    // Every rule warns by default: a Tuesday start goes through.
    assert_eq!(said(create("vacaciones", tue, week).await), "ok");

    set_rules(
        &pool,
        DEMO_ORG_ID,
        RequestRules {
            monday: RuleLevel::Block,
            ..RequestRules::default()
        },
    )
    .await;
    let before = requests(&pool).await;
    assert_eq!(said(create("vacaciones", tue, week).await), not_monday());
    assert_eq!(requests(&pool).await, before, "nothing written");
    // A type that does not deduct is never refused (two weeks later: the
    // first request already takes this Tuesday, S1 of `vacaciones-cierre`).
    let later = tue + Days::new(14);
    assert_eq!(said(create("enfermedad", later, later).await), "ok");
    // A Monday start: the other rules only warn.
    let monday = tue - Days::new(1);
    assert_eq!(said(create("vacaciones", monday, monday).await), "ok");

    // Every rule blocking: one message with every broken rule, in order.
    set_rules(
        &pool,
        DEMO_ORG_ID,
        RequestRules {
            monday: RuleLevel::Block,
            min_stretch: RuleLevel::Block,
            notice: RuleLevel::Block,
            notice_days: 365,
            ..RequestRules::default()
        },
    )
    .await;
    let before = requests(&pool).await;
    let refused = said(create("vacaciones", tue, tue + Days::new(1)).await);
    let notice = (tue - crate::leaves::clock_tests::demo_today()).num_days();
    assert!(
        refused.starts_with(&format!(
            "{} Es un tramo de 2 días. Los tramos de menos de 7 días necesitan acuerdo. \
             Se pide con {notice} días de anticipación (lo habitual son 365).",
            not_monday()
        )),
        "{refused}"
    );
    assert_eq!(requests(&pool).await, before);

    // Off: never refused, never warned (three weeks later, on free days).
    set_rules(
        &pool,
        DEMO_ORG_ID,
        RequestRules {
            monday: RuleLevel::Off,
            ..RequestRules::default()
        },
    )
    .await;
    let (later, end) = (tue + Days::new(21), week + Days::new(21));
    assert_eq!(said(create("vacaciones", later, end).await), "ok");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_blocking_rule_refuses_a_request_on_behalf_too(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let admin = auth(&pool, "admin@nexo.test").await;
    set_rules(
        &pool,
        DEMO_ORG_ID,
        RequestRules {
            monday: RuleLevel::Block,
            ..RequestRules::default()
        },
    )
    .await;
    let before = requests(&pool).await;
    let (tue, week) = (tuesday(), tuesday() + Days::new(6));
    let behalf = crate::vacaciones::team::ssr::create_for(
        &pool,
        &admin,
        &ana.to_string(),
        &input("vacaciones", tue, week),
    )
    .await;
    assert_eq!(said(behalf), not_monday());
    assert_eq!(requests(&pool).await, before, "nothing written");
    let monday = tue - Days::new(1);
    let behalf = crate::vacaciones::team::ssr::create_for(
        &pool,
        &admin,
        &ana.to_string(),
        &input("vacaciones", monday, monday + Days::new(6)),
    )
    .await;
    assert_eq!(said(behalf), "ok");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_approver_still_sees_a_blocking_rule_as_a_warning(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let admin = auth(&pool, "admin@nexo.test").await;
    // Asked before the rule blocked.
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let (tue, week) = (tuesday(), tuesday() + Days::new(6));
    let id = insert_request(
        &pool,
        DEMO_ORG_ID,
        ana,
        vacation,
        (tue, week),
        "pending",
        None,
    )
    .await;
    set_rules(
        &pool,
        DEMO_ORG_ID,
        RequestRules {
            monday: RuleLevel::Block,
            ..RequestRules::default()
        },
    )
    .await;
    let shown = crate::vacaciones::detail::ssr::detail(&pool, &admin, &id.to_string())
        .await
        .unwrap();
    assert!(
        shown.warnings.contains(&LeaveWarning::NotMonday),
        "{:?}",
        shown.warnings
    );
    // Turned off: the approver no longer sees it.
    set_rules(
        &pool,
        DEMO_ORG_ID,
        RequestRules {
            monday: RuleLevel::Off,
            ..RequestRules::default()
        },
    )
    .await;
    let shown = crate::vacaciones::detail::ssr::detail(&pool, &admin, &id.to_string())
        .await
        .unwrap();
    assert!(!shown.warnings.contains(&LeaveWarning::NotMonday));
}

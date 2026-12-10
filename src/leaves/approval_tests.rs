//! Approvals against the balance of the request's vacation period (S1,
//! S3 of `odd/tasks/vacaciones-periodo-lct.md`) under each carry-over
//! rule, with explicit dates only.

use uuid::Uuid;

use super::balance_tests::{
    admin_in, date, joined, numbers, org_with, person, person_in, request, request_in, status,
    summary, NO_BALANCE,
};
use super::policy::CarryOver;
use super::ssr;
use crate::auth::AuthUser;
use crate::tenant::DEMO_ORG_ID;

/// Approves `id` as `approver`: `"ok"` or the error text.
async fn approve(pool: &sqlx::PgPool, approver: &AuthUser, id: Uuid) -> String {
    match ssr::decide(pool, approver, id, true).await {
        Ok(()) => "ok".into(),
        Err(err) => err.to_string(),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn approvals_fit_the_period_available_days_under_each_rule(pool: sqlx::PgPool) {
    // Hired Mar 3 2025: 14 days in 2025 (8 taken, 6 left) and in 2026,
    // where 14 are already taken. Then 4 days in January and 2 in
    // February (both 2026).
    let refused = leptos::prelude::ServerFnError::new(NO_BALANCE).to_string();
    let (ok, no) = ("ok", refused.as_str());
    for (slug, rule, expected) in [
        ("todo", CarryOver::All, [ok, ok]),
        ("tercio", CarryOver::Third, [ok, no]),
        ("nada", CarryOver::None, [no, no]),
    ] {
        let tenant = org_with(&pool, slug, rule).await;
        let approver = admin_in(&pool, tenant).await;
        let email = format!("ana-{slug}@nexo.dev");
        let ana = person_in(&pool, tenant, &email, date(2025, 3, 3)).await;
        let taken = |dates| request_in(&pool, tenant, ana, dates, "approved");
        taken((date(2025, 11, 3), date(2025, 11, 10))).await;
        taken((date(2026, 11, 2), date(2026, 11, 15))).await;
        let pending = |dates| request_in(&pool, tenant, ana, dates, "pending");
        let january = pending((date(2027, 1, 4), date(2027, 1, 7))).await;
        let february = pending((date(2027, 2, 1), date(2027, 2, 2))).await;

        let mut outcomes = Vec::new();
        for id in [january, february] {
            let answer = approve(&pool, &approver, id).await;
            // A refused approval leaves the request pending.
            let expected_status = if answer == ok { "approved" } else { "pending" };
            assert_eq!(status(&pool, id).await, expected_status, "{slug}: {answer}");
            outcomes.push(answer);
        }
        assert_eq!(outcomes, expected, "{slug}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_carry_over_is_spent_before_the_next_period_starts(pool: sqlx::PgPool) {
    let approver = admin_in(&pool, DEMO_ORG_ID).await;
    joined(&pool, DEMO_ORG_ID, date(2020, 1, 2)).await;
    // 14 + 6 carried = 20 in 2026, 14 already taken.
    let ana = person(&pool, "ana@nexo.dev", date(2025, 3, 3)).await;
    request(
        &pool,
        ana,
        (date(2025, 11, 3), date(2025, 11, 10)),
        "approved",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2026, 11, 2), date(2026, 11, 15)),
        "approved",
    )
    .await;
    let six = request(&pool, ana, (date(2027, 1, 4), date(2027, 1, 9)), "pending").await;
    assert_eq!(approve(&pool, &approver, six).await, "ok");
    // One more day of 2026 does not fit and stays pending.
    let one = request(&pool, ana, (date(2027, 2, 1), date(2027, 2, 1)), "pending").await;
    let refused = approve(&pool, &approver, one).await;
    assert!(refused.contains(NO_BALANCE), "{refused}");
    assert_eq!(status(&pool, one).await, "pending");
    assert_eq!(
        numbers(&summary(&pool, ana, 2026).await),
        (14, 6, 20, 20, 1, 0)
    );
    // October 2027 is the next period: it has its own 14 days.
    let october = request(
        &pool,
        ana,
        (date(2027, 10, 4), date(2027, 10, 4)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, october).await, "ok");
}

/// The refusal of an approval that leaves `period` short of the days it
/// already has approved.
fn leaves_short(period: i32) -> String {
    let text = super::no_balance_later(period);
    assert_eq!(
        text,
        format!(
            "Saldo insuficiente: aprobar esta solicitud deja sin días al período {period}, \
             que ya tiene vacaciones aprobadas."
        )
    );
    leptos::prelude::ServerFnError::new(text).to_string()
}

/// Hired Mar 3 2025 in a company in Nexo since 2020: 14 days in 2025
/// (unused, carried), 2026 has 28 and 2027 has 14 + what 2026 leaves.
async fn hired_2025(pool: &sqlx::PgPool) -> (AuthUser, Uuid) {
    let approver = admin_in(pool, DEMO_ORG_ID).await;
    joined(pool, DEMO_ORG_ID, date(2020, 1, 2)).await;
    (
        approver,
        person(pool, "ana@nexo.dev", date(2025, 3, 3)).await,
    )
}

/// 30 days from Oct 4 2027 (period 2027) with `status`.
async fn october_2027(pool: &sqlx::PgPool, ana: Uuid, status: &str) -> Uuid {
    request(pool, ana, (date(2027, 10, 4), date(2027, 11, 2)), status).await
}

#[sqlx::test(migrations = "./migrations")]
async fn an_approval_never_leaves_a_later_period_overdrawn(pool: sqlx::PgPool) {
    let (approver, ana) = hired_2025(&pool).await;
    // 2027 has 30 approved of 14 + 28 carried.
    october_2027(&pool, ana, "approved").await;
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (14, 28, 42, 30, 0, 12)
    );

    // 14 days of 2026 fit 2026, but would leave 2027 with 28 for 30.
    let fourteen = request(
        &pool,
        ana,
        (date(2026, 11, 2), date(2026, 11, 15)),
        "pending",
    )
    .await;
    assert_eq!(
        approve(&pool, &approver, fourteen).await,
        leaves_short(2027)
    );
    assert_eq!(status(&pool, fourteen).await, "pending", "nothing written");
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (14, 28, 42, 30, 0, 12)
    );

    // 12 days still leave 2027 its 30: accepted. They follow the 14 still
    // pending, as two pending requests never share a day.
    let twelve = request(
        &pool,
        ana,
        (date(2026, 11, 16), date(2026, 11, 27)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, twelve).await, "ok");
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (14, 16, 30, 30, 0, 0)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pending_later_request_does_not_block(pool: sqlx::PgPool) {
    let (approver, ana) = hired_2025(&pool).await;
    october_2027(&pool, ana, "pending").await;
    let fourteen = request(
        &pool,
        ana,
        (date(2026, 11, 2), date(2026, 11, 15)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, fourteen).await, "ok");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_later_period_check_holds_under_third_too(pool: sqlx::PgPool) {
    // Third: 2027 gets at most a third of 2026's 14 (4) if 2026 left them.
    let tenant = org_with(&pool, "tercio", CarryOver::Third).await;
    let approver = admin_in(&pool, tenant).await;
    let ana = person_in(&pool, tenant, "ana@nexo.dev", date(2025, 3, 3)).await;
    request_in(
        &pool,
        tenant,
        ana,
        (date(2027, 10, 4), date(2027, 10, 21)),
        "approved",
    )
    .await;
    // 2027: 14 + 4 = 18 for 18 approved. 11 days of 2026 leave it 3.
    let eleven = request_in(
        &pool,
        tenant,
        ana,
        (date(2026, 11, 2), date(2026, 11, 12)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, eleven).await, leaves_short(2027));
    // After the 11 still pending: never a shared day.
    let ten = request_in(
        &pool,
        tenant,
        ana,
        (date(2026, 11, 13), date(2026, 11, 22)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, ten).await, "ok");
}

#[sqlx::test(migrations = "./migrations")]
async fn concurrent_approvals_in_two_periods_cannot_both_overdraw(pool: sqlx::PgPool) {
    let (approver, ana) = hired_2025(&pool).await;
    let leader_emp = person(&pool, "lider@nexo.dev", date(2015, 1, 5)).await;
    let other_admin =
        super::balance_tests::user_in(&pool, DEMO_ORG_ID, leader_emp, "lider-u@nexo.dev".into())
            .await;
    // Each fits on its own; together 2027 would have 28 for 30.
    let fourteen = request(
        &pool,
        ana,
        (date(2026, 11, 2), date(2026, 11, 15)),
        "pending",
    )
    .await;
    let october = october_2027(&pool, ana, "pending").await;
    let (a, b) = super::tests::race_behind_row_locks(
        &pool,
        "leave_requests",
        &[fourteen, october],
        approve(&pool, &approver, fourteen),
        approve(&pool, &other_admin, october),
    )
    .await;
    let landed = [&a, &b].iter().filter(|o| o.as_str() == "ok").count();
    assert_eq!(landed, 1, "{a} / {b}");
    let refused = if a == "ok" { &b } else { &a };
    assert!(refused.contains("Saldo insuficiente"), "{refused}");
    let p2027 = summary(&pool, ana, 2027).await;
    assert!(p2027.used_days <= p2027.total_days, "{p2027:?}");
}

/// RR.HH. sets `employee`'s days of `period` by hand.
async fn set_days_in(pool: &sqlx::PgPool, tenant: Uuid, employee: Uuid, period: i32, days: i32) {
    sqlx::query(
        "INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(tenant)
    .bind(employee)
    .bind(period)
    .bind(days)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn a_later_period_already_overdrawn_does_not_block_what_leaves_it_alone(pool: sqlx::PgPool) {
    // Nothing carries over: approving in 2026 never changes 2027.
    let tenant = org_with(&pool, "nada", CarryOver::None).await;
    let approver = admin_in(&pool, tenant).await;
    let ana = person_in(&pool, tenant, "ana@nexo.dev", date(2025, 3, 3)).await;
    request_in(
        &pool,
        tenant,
        ana,
        (date(2027, 10, 4), date(2027, 10, 17)),
        "approved",
    )
    .await;
    // RR.HH. lowered 2027 to 10 afterwards: overdrawn by 4.
    set_days_in(&pool, tenant, ana, 2027, 10).await;
    let p2027 =
        |pool| async move { numbers(&super::ssr::summary(pool, tenant, ana, 2027).await.unwrap()) };
    assert_eq!(p2027(&pool).await, (10, 0, 10, 14, 0, -4));

    let five = request_in(
        &pool,
        tenant,
        ana,
        (date(2026, 11, 2), date(2026, 11, 6)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, five).await, "ok");
    assert_eq!(status(&pool, five).await, "approved");
    assert_eq!(p2027(&pool).await, (10, 0, 10, 14, 0, -4), "still by 4");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_approval_that_deepens_an_overdrawn_later_period_is_refused(pool: sqlx::PgPool) {
    let (approver, ana) = hired_2025(&pool).await;
    // 2027: no days of its own, 28 carried from 2026, 30 approved.
    set_days_in(&pool, DEMO_ORG_ID, ana, 2027, 0).await;
    october_2027(&pool, ana, "approved").await;
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (0, 28, 28, 30, 0, -2)
    );
    // One day of 2026 fits 2026 but leaves 2027 short by 3.
    let one = request(
        &pool,
        ana,
        (date(2026, 11, 2), date(2026, 11, 2)),
        "pending",
    )
    .await;
    assert_eq!(approve(&pool, &approver, one).await, leaves_short(2027));
    assert_eq!(status(&pool, one).await, "pending", "nothing written");
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (0, 28, 28, 30, 0, -2)
    );
}

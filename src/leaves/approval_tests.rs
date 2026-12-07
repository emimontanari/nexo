//! Approvals against the balance of the request's vacation period (S1,
//! S3 of `odd/tasks/vacaciones-periodo-lct.md`) under each carry-over
//! rule, with explicit dates only.

use uuid::Uuid;

use super::balance_tests::{
    admin_in, date, numbers, org_with, person, person_in, request, request_in, status, summary,
    NO_BALANCE,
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

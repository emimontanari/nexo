//! The stored policy (S1–S3 of `odd/tasks/politicas-empresa.md`): no rows
//! read as the law, rows are read per tenant, and the balances of the
//! database follow the rule of each period.

use super::balance::period_summary;
use super::balance_tests::{date, joined, org_with, person_in, request_in};
use super::policy::{BalanceChange, BalanceRules, CarryOver, FirstYear, LeavePolicy, MonthDay};
use super::policy_store::{policy_for, request_rules, set_balance_rules, stored_window};
use super::rules::{RequestRules, RuleLevel};
use crate::tenant::DEMO_ORG_ID;

#[sqlx::test(migrations = "./migrations")]
async fn without_rows_a_company_gets_the_law(pool: sqlx::PgPool) {
    let mut conn = pool.acquire().await.unwrap();
    let policy = policy_for(&mut conn, DEMO_ORG_ID).await.unwrap();
    assert_eq!(policy, LeavePolicy::default());
    assert_eq!(
        request_rules(&mut conn, DEMO_ORG_ID).await.unwrap(),
        RequestRules::default()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn each_company_reads_its_own_rows(pool: sqlx::PgPool) {
    let other = org_with(&pool, "otra", CarryOver::All).await;
    let third = BalanceRules {
        carry_over: CarryOver::Third,
        first_year: FirstYear::Proportional,
    };
    let none_full = BalanceRules {
        carry_over: CarryOver::None,
        first_year: FirstYear::Full,
    };
    set_balance_rules(&pool, DEMO_ORG_ID, 2030, none_full).await;
    set_balance_rules(&pool, DEMO_ORG_ID, 2027, third).await;
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level, min_stretch_days, \
             window_level, window_from_month, window_from_day, window_to_month, window_to_day, \
             notice_level, notice_days) \
         VALUES ($1, 'block', 10, 'off', 12, 1, 2, 29, 'warn', 0)",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();

    let mut conn = pool.acquire().await.unwrap();
    let policy = policy_for(&mut conn, DEMO_ORG_ID).await.unwrap();
    assert_eq!(
        policy.changes,
        vec![
            BalanceChange {
                from_period: 2027,
                rules: third
            },
            BalanceChange {
                from_period: 2030,
                rules: none_full
            },
        ]
    );
    let rules = request_rules(&mut conn, DEMO_ORG_ID).await.unwrap();
    assert_eq!(
        rules,
        RequestRules {
            monday: RuleLevel::Block,
            min_stretch: RuleLevel::Warn,
            min_stretch_days: 10,
            window: RuleLevel::Off,
            window_from: MonthDay { month: 12, day: 1 },
            window_to: MonthDay { month: 2, day: 29 },
            notice: RuleLevel::Warn,
            notice_days: 0,
        }
    );
    assert_eq!(policy.advice, rules.advice());
    // The other company still reads the law's (its org_with row is the
    // law's own rule).
    let theirs = policy_for(&mut conn, other).await.unwrap();
    assert_eq!(
        theirs.rules_for(2031),
        LeavePolicy::default().rules_for(2031)
    );
    assert_eq!(
        request_rules(&mut conn, other).await.unwrap(),
        RequestRules::default()
    );
}

#[test]
fn a_stored_window_with_a_day_no_year_has_is_refused() {
    let day = |month, day| MonthDay { month, day };
    assert_eq!(
        stored_window((12, 1), (2, 29)),
        Some((day(12, 1), day(2, 29)))
    );
    assert_eq!(
        stored_window((10, 1), (4, 30)),
        Some((day(10, 1), day(4, 30)))
    );
    for (from, to) in [
        ((2, 31), (4, 30)),
        ((10, 1), (2, 30)),
        ((10, 1), (4, 31)),
        ((13, 1), (4, 30)),
        ((10, 0), (4, 30)),
        ((-10, 1), (4, 30)),
        ((10, 1), (4, -30)),
    ] {
        assert_eq!(stored_window(from, to), None, "{from:?} {to:?}");
    }
}

/// A pair the CHECKs of 0016 refuse, forced in with them dropped: the
/// reader keeps the company's levels and numbers and falls back to the
/// law's window instead of failing (it runs on every deducting request).
#[sqlx::test(migrations = "./migrations")]
async fn an_impossible_stored_window_reads_as_the_law(pool: sqlx::PgPool) {
    sqlx::raw_sql(
        "ALTER TABLE leave_request_rules \
             DROP CONSTRAINT leave_request_rules_window_from_exists, \
             DROP CONSTRAINT leave_request_rules_window_to_exists",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, window_level, window_from_month, \
             window_from_day, window_to_month, window_to_day, notice_level, notice_days) \
         VALUES ($1, 'block', 2, 31, 4, 30, 'off', 12)",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let law = RequestRules::default();
    let rules = request_rules(&mut conn, DEMO_ORG_ID).await.unwrap();
    assert_eq!(
        rules,
        RequestRules {
            window: RuleLevel::Block,
            notice: RuleLevel::Off,
            notice_days: 12,
            ..law
        }
    );
    assert_eq!(
        policy_for(&mut conn, DEMO_ORG_ID).await.unwrap().advice,
        rules.advice()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn stored_balances_follow_the_rule_of_each_period(pool: sqlx::PgPool) {
    let tenant = org_with(&pool, "versionada", CarryOver::All).await;
    joined(&pool, tenant, date(2024, 10, 1)).await;
    let ana = person_in(&pool, tenant, "ana@versionada.dev", date(2023, 3, 1)).await;
    request_in(
        &pool,
        tenant,
        ana,
        (date(2024, 11, 4), date(2024, 11, 7)),
        "approved",
    )
    .await;
    let carried = |period: i32| {
        let pool = pool.clone();
        async move {
            let mut conn = pool.acquire().await.unwrap();
            let s = period_summary(&mut conn, tenant, ana, period)
                .await
                .unwrap();
            (s.base_days, s.carried_days, s.total_days)
        }
    };
    assert_eq!(carried(2025).await, (14, 10, 24));
    assert_eq!(carried(2026).await, (14, 24, 38));
    let third = BalanceRules {
        carry_over: CarryOver::Third,
        first_year: FirstYear::Proportional,
    };
    set_balance_rules(&pool, tenant, 2026, third).await;
    assert_eq!(carried(2025).await, (14, 10, 24), "2025 untouched");
    assert_eq!(carried(2026).await, (14, 4, 18), "2026 carries a third");
}

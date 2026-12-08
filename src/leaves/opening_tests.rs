//! The opening balance of a person (S7 of
//! `odd/tasks/vacaciones-periodo-lct.md`): the days RR.HH. loads as
//! pending from before the company used Nexo enter as carry-over into the
//! person's first period that counts, and the S3 rule goes on from there.

use chrono::NaiveDate;

use super::balance_tests::{admin_in, date, joined, numbers, org_with, person_in, request_in};
use super::carry::PersonFacts;
use super::policy::{CarryOver, LeavePolicy};
use super::ssr;

/// Hired Mar 1 2019 (21 days a period from 2025 on) in a company that
/// joined Nexo on Nov 10 2025 (its first period, P = 2025), with
/// `opening` days loaded and `taken` approved days in P.
fn hired_2019(opening: i64, taken: i64) -> PersonFacts {
    PersonFacts {
        hire_date: Some(date(2019, 3, 1)),
        company_since: Some(date(2025, 11, 10)),
        opening_days: opening,
        approved: [(2025, taken)].into_iter().collect(),
        ..PersonFacts::default()
    }
}

fn rule(carry_over: CarryOver) -> LeavePolicy {
    LeavePolicy {
        carry_over,
        ..LeavePolicy::default()
    }
}

/// `(base, carried, total, remaining, carried left, older)` of `period`.
fn of(policy: &LeavePolicy, facts: &PersonFacts, period: i32) -> (i64, i64, i64, i64, i64, bool) {
    let s = policy.summary(period, facts);
    (
        s.base_days,
        s.carried_days,
        s.total_days,
        s.remaining_days,
        s.carried_left_days,
        s.carried_older,
    )
}

#[test]
fn the_opening_balance_is_carried_into_the_first_period() {
    let policy = LeavePolicy::default();
    // P: 21 + 8 = 29, the 8 shown as "de períodos anteriores".
    assert_eq!(
        of(&policy, &hired_2019(8, 0), 2025),
        (21, 8, 29, 29, 8, true)
    );
    // Taking 5 in P spends the opening days first: 3 + 21 pass to P+1,
    // still partly from before P.
    assert_eq!(
        of(&policy, &hired_2019(8, 5), 2025),
        (21, 8, 29, 24, 3, true)
    );
    assert_eq!(
        of(&policy, &hired_2019(8, 5), 2026),
        (21, 24, 45, 45, 24, true)
    );
    // Before the first period that counts, it is not there.
    assert_eq!(of(&policy, &hired_2019(8, 0), 2024).1, 0);
}

#[test]
fn without_an_opening_balance_nothing_changes() {
    let policy = LeavePolicy::default();
    assert_eq!(
        of(&policy, &hired_2019(0, 0), 2025),
        (21, 0, 21, 21, 0, false)
    );
    assert_eq!(
        of(&policy, &hired_2019(0, 5), 2026),
        (21, 16, 37, 37, 16, false)
    );
}

#[test]
fn under_third_and_none_it_counts_in_the_first_period_only() {
    for carry in [CarryOver::Third, CarryOver::None] {
        let policy = rule(carry);
        assert_eq!(
            of(&policy, &hired_2019(8, 0), 2025),
            (21, 8, 29, 29, 8, true),
            "{carry:?}"
        );
    }
    // P+1: the rule's own carry from P, the opening days never chained.
    let third = rule(CarryOver::Third);
    assert_eq!(of(&third, &hired_2019(8, 5), 2026).1, 7);
    let none = rule(CarryOver::None);
    assert_eq!(of(&none, &hired_2019(8, 5), 2026).1, 0);
    // Hired after the company joined: the hire's period is the first.
    let late = PersonFacts {
        hire_date: Some(date(2026, 3, 2)),
        ..hired_2019(4, 0)
    };
    assert_eq!(of(&third, &late, 2025).1, 4);
    assert_eq!(of(&none, &late, 2026).1, 0);
}

/// Loads `days` as `employee`'s opening balance.
async fn set_opening(pool: &sqlx::PgPool, employee: uuid::Uuid, days: i32) {
    sqlx::query("UPDATE employees SET opening_leave_days = $2 WHERE id = $1")
        .bind(employee)
        .bind(days)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_stored_opening_balance_enters_the_balance_and_approvals(pool: sqlx::PgPool) {
    // The carry into P+1 after taking 26 in P: All 3 (29 - 26); Third
    // min(21 / 3, 21 - 26) = 0; None 0.
    for (slug, carry, next) in [
        ("todo", CarryOver::All, 3),
        ("tercio", CarryOver::Third, 0),
        ("nada", CarryOver::None, 0),
    ] {
        let tenant = org_with(&pool, slug, carry).await;
        joined(&pool, tenant, date(2025, 11, 10)).await;
        let email = format!("ana-{slug}@nexo.dev");
        let ana = person_in(&pool, tenant, &email, date(2019, 3, 1)).await;
        let balance = |period| ssr::summary(&pool, tenant, ana, period);
        assert_eq!(numbers(&balance(2025).await.unwrap()).1, 0, "{slug}");
        set_opening(&pool, ana, 8).await;
        let p = balance(2025).await.unwrap();
        assert_eq!(
            (numbers(&p), p.carried_older),
            ((21, 8, 29, 0, 0, 29), true),
            "{slug}"
        );
        // An approval may use the opening days: 26 of the 29.
        let admin = admin_in(&pool, tenant).await;
        let long = (date(2025, 11, 3), date(2025, 11, 28));
        let id = request_in(&pool, tenant, ana, long, "pending").await;
        ssr::decide(&pool, &admin, id, true).await.unwrap();
        assert_eq!(balance(2026).await.unwrap().carried_days, next, "{slug}");
        // Over the 29: refused, the request stays pending.
        let more = (date(2025, 12, 1), date(2025, 12, 4));
        let id = request_in(&pool, tenant, ana, more, "pending").await;
        assert!(
            ssr::decide(&pool, &admin, id, true).await.is_err(),
            "{slug}"
        );
    }
}

#[test]
fn the_sample_dates_are_in_the_periods_they_claim() {
    let policy = LeavePolicy::default();
    assert_eq!(policy.period_of(date(2025, 11, 10)), 2025);
    assert_eq!(policy.period_of(date(2025, 12, 4)), 2025);
    assert_eq!(
        policy.period_of(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap()),
        2025
    );
}

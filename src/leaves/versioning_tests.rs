//! The balance rules a company chose, versioned by period (S2 of
//! `odd/tasks/politicas-empresa.md`), with explicit dates: a change rules
//! from its period on and never reaches back; the first-year rule gives
//! the proportional days or the scale's.

use chrono::NaiveDate;

use super::carry::PersonFacts;
use super::policy::{BalanceChange, BalanceRules, CarryOver, FirstYear, LeavePolicy};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn rules(carry_over: CarryOver, first_year: FirstYear) -> BalanceRules {
    BalanceRules {
        carry_over,
        first_year,
    }
}

/// The law's policy plus `changes`.
fn with(changes: &[(i32, CarryOver, FirstYear)]) -> LeavePolicy {
    LeavePolicy {
        changes: changes
            .iter()
            .map(|&(from_period, carry, first)| BalanceChange {
                from_period,
                rules: rules(carry, first),
            })
            .collect(),
        ..LeavePolicy::default()
    }
}

/// Hired Mar 1 2023 (14 days a period until 2027), counting from period
/// 2024 (the company's first in Nexo); 4 days taken in 2024, none in 2025.
fn person() -> PersonFacts {
    PersonFacts {
        hire_date: Some(date(2023, 3, 1)),
        company_since: Some(date(2024, 10, 1)),
        approved: [(2024, 4)].into_iter().collect(),
        ..PersonFacts::default()
    }
}

/// `(base, carried, total)` of `period`.
fn balance(policy: &LeavePolicy, period: i32) -> (i64, i64, i64) {
    let s = policy.summary(period, &person());
    (s.base_days, s.carried_days, s.total_days)
}

#[test]
fn without_changes_every_period_follows_the_law() {
    let law = LeavePolicy::default();
    for period in [1990, 2026, 2100] {
        assert_eq!(
            law.rules_for(period),
            rules(CarryOver::All, FirstYear::Proportional)
        );
    }
    assert!(law.ever_carries_all());
}

#[test]
fn the_last_change_from_a_period_or_earlier_rules_it() {
    let policy = with(&[
        (2027, CarryOver::Third, FirstYear::Proportional),
        (2029, CarryOver::None, FirstYear::Full),
    ]);
    let all = rules(CarryOver::All, FirstYear::Proportional);
    assert_eq!(policy.rules_for(2026), all);
    assert_eq!(policy.rules_for(2027).carry_over, CarryOver::Third);
    assert_eq!(policy.rules_for(2028).carry_over, CarryOver::Third);
    assert_eq!(
        policy.rules_for(2029),
        rules(CarryOver::None, FirstYear::Full)
    );
    assert_eq!(policy.rules_for(2040).first_year, FirstYear::Full);
}

#[test]
fn a_new_carry_rule_leaves_the_periods_before_it_untouched() {
    // The law: 2025 carries the 10 left of 2024; 2026 those 10 and 2025's 14.
    let law = LeavePolicy::default();
    assert_eq!(balance(&law, 2025), (14, 10, 24));
    assert_eq!(balance(&law, 2026), (14, 24, 38));
    // A third from 2026: 2025 as before; 2026 gets min(14 / 3, 14) = 4.
    let third = with(&[(2026, CarryOver::Third, FirstYear::Proportional)]);
    assert_eq!(balance(&third, 2025), (14, 10, 24));
    assert_eq!(balance(&third, 2026), (14, 4, 18));
    // Nothing from 2026.
    let none = with(&[(2026, CarryOver::None, FirstYear::Proportional)]);
    assert_eq!(balance(&none, 2025), (14, 10, 24));
    assert_eq!(balance(&none, 2026), (14, 0, 14));
    // From 2027: 2026 still as the law says.
    let later = with(&[(2027, CarryOver::None, FirstYear::Proportional)]);
    assert_eq!(balance(&later, 2026), (14, 24, 38));
    assert_eq!(balance(&later, 2027), (14, 0, 14));
}

#[test]
fn going_back_to_every_day_does_not_revive_days_already_lost() {
    // A third until 2025 (4 of 2024's 14 pass), every day from 2026: the
    // 4 and 2025's 14, not the 10 the third dropped.
    let policy = LeavePolicy {
        carry_over: CarryOver::Third,
        ..with(&[(2026, CarryOver::All, FirstYear::Proportional)])
    };
    assert_eq!(balance(&policy, 2025), (14, 4, 18));
    assert_eq!(balance(&policy, 2026), (14, 18, 32));
    assert!(policy.ever_carries_all());
    let never = LeavePolicy {
        carry_over: CarryOver::Third,
        ..with(&[(2026, CarryOver::None, FirstYear::Full)])
    };
    assert!(!never.ever_carries_all());
}

#[test]
fn the_full_first_year_gives_the_scale_to_someone_hired_mid_year() {
    let law = LeavePolicy::default();
    let full = LeavePolicy {
        first_year: FirstYear::Full,
        ..LeavePolicy::default()
    };
    // Sep 1 2026: 88 weekdays, 4 proportional days; the scale's 14.
    assert_eq!(law.base_days(date(2026, 9, 1), 2026), 4);
    assert_eq!(full.base_days(date(2026, 9, 1), 2026), 14);
    // Dec 28: 0 proportional days; the scale's 14.
    assert_eq!(law.base_days(date(2026, 12, 28), 2026), 0);
    assert_eq!(full.base_days(date(2026, 12, 28), 2026), 14);
    // More than half the year worked: the scale either way.
    assert_eq!(full.base_days(date(2026, 7, 1), 2026), 14);
    // Hired after Dec 31 of P: nothing for P under both.
    assert_eq!(full.base_days(date(2027, 1, 1), 2026), 0);
    assert_eq!(full.base_days(date(2027, 1, 4), 2027), 14);
}

#[test]
fn the_first_year_rule_of_each_period_is_its_own() {
    // Full from 2027: someone hired in Sep 2026 keeps 4 for 2026; someone
    // hired in Sep 2027 gets the scale's 14 for 2027.
    let policy = with(&[(2027, CarryOver::All, FirstYear::Full)]);
    assert_eq!(policy.base_days(date(2026, 9, 1), 2026), 4);
    assert_eq!(policy.base_days(date(2027, 9, 1), 2027), 14);
    assert_eq!(policy.base_days(date(2027, 9, 1), 2026), 0);
}

//! The pure rules of [`super::policy`] with explicit dates (S1–S4 of
//! `odd/tasks/vacaciones-periodo-lct.md`).

use chrono::NaiveDate;

use super::policy::{weekdays, CarryOver, LeavePolicy, MonthDay, SeniorityStep};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn law() -> LeavePolicy {
    super::policy::policy_for(crate::tenant::DEMO_ORG_ID)
}

#[test]
fn the_default_policy_holds_the_values_of_the_law() {
    let policy = law();
    assert_eq!(policy, LeavePolicy::default());
    assert_eq!(policy.period_start, MonthDay { month: 10, day: 1 });
    let scale: Vec<(Option<u32>, i64)> = policy
        .seniority_scale
        .iter()
        .map(|SeniorityStep { max_years, days }| (*max_years, *days))
        .collect();
    assert_eq!(
        scale,
        [(Some(5), 14), (Some(10), 21), (Some(20), 28), (None, 35)]
    );
    assert_eq!(policy.proportional_below, (1, 2));
    assert_eq!(policy.weekdays_per_day, 20);
    // The company's choice: every unused day carries over (S3).
    assert_eq!(policy.carry_over, CarryOver::All);
    let advice = policy.advice;
    assert!(advice.start_on_monday);
    assert_eq!(advice.min_stretch_days, Some(7));
    assert_eq!(
        advice.window,
        Some((
            MonthDay { month: 10, day: 1 },
            MonthDay { month: 4, day: 30 }
        ))
    );
    assert_eq!(advice.notice_days, Some(30));
}

#[test]
fn a_date_belongs_to_the_period_that_started_on_the_last_october_first() {
    let policy = law();
    assert_eq!(policy.period_of(date(2026, 9, 30)), 2025);
    assert_eq!(policy.period_of(date(2026, 10, 1)), 2026);
    assert_eq!(policy.period_of(date(2026, 12, 31)), 2026);
    assert_eq!(policy.period_of(date(2027, 1, 1)), 2026);
    // A December–January request and a February one: their start decides.
    assert_eq!(policy.period_of(date(2026, 12, 28)), 2026);
    assert_eq!(policy.period_of(date(2027, 2, 10)), 2026);
    assert_eq!(
        policy.period_bounds(2026),
        (date(2026, 10, 1), date(2027, 9, 30))
    );
    assert_eq!(policy.current_period(date(2026, 12, 7)), 2026);
    assert_eq!(policy.current_period(date(2026, 3, 15)), 2025);
}

#[test]
fn the_period_follows_the_policy_not_a_literal() {
    let policy = LeavePolicy {
        period_start: MonthDay { month: 1, day: 1 },
        ..LeavePolicy::default()
    };
    assert_eq!(policy.period_of(date(2026, 1, 1)), 2026);
    assert_eq!(policy.period_of(date(2026, 12, 31)), 2026);
    assert_eq!(
        policy.period_bounds(2026),
        (date(2026, 1, 1), date(2026, 12, 31))
    );
}

#[test]
fn a_tier_is_exceeded_only_after_its_exact_anniversary_at_december_31() {
    // LCT art. 150: 14 days while seniority "no exceda de cinco años", and
    // so on; exactly N years at Dec 31 of P does not exceed N.
    let policy = law();
    let base = |hire| policy.base_days(hire, 2026);
    assert_eq!(base(date(2021, 12, 31)), 14, "exactly 5 years");
    assert_eq!(base(date(2021, 12, 30)), 21, "5 years and 1 day");
    assert_eq!(base(date(2021, 1, 1)), 21);
    assert_eq!(base(date(2016, 12, 31)), 21, "exactly 10 years");
    assert_eq!(base(date(2016, 12, 30)), 28, "10 years and 1 day");
    assert_eq!(base(date(2006, 12, 31)), 28, "exactly 20 years");
    assert_eq!(base(date(2006, 12, 30)), 35, "20 years and 1 day");
    assert_eq!(base(date(1990, 3, 1)), 35);
    // Hired the year before: the first row.
    assert_eq!(base(date(2025, 12, 31)), 14);
    assert_eq!(base(date(2022, 1, 1)), 14);
    // Hired on Feb 29: the anniversary falls on Feb 28, without panicking.
    let leap = date(2020, 2, 29);
    assert_eq!(policy.base_days(leap, 2024), 14);
    assert_eq!(policy.base_days(leap, 2025), 21);
    assert_eq!(policy.base_days(leap, 2030), 28);
    // Feb 29 2000 + 20 years is Feb 29 2020: exceeded by Dec 31 2020.
    assert_eq!(policy.base_days(date(2000, 2, 29), 2019), 28);
    assert_eq!(policy.base_days(date(2000, 2, 29), 2020), 35);
}

#[test]
fn hired_during_the_year_with_less_than_half_its_weekdays_gets_one_day_per_twenty() {
    let policy = law();
    let base = |hire| policy.base_days(hire, 2026);
    // 2026 has 261 weekdays: half is 130.5.
    assert_eq!(weekdays(date(2026, 1, 1), date(2026, 12, 31)), 261);
    // Jul 1: 132 weekdays worked, at least half: the scale.
    assert_eq!(weekdays(date(2026, 7, 1), date(2026, 12, 31)), 132);
    assert_eq!(base(date(2026, 7, 1)), 14);
    // Jul 2: 131, still half; Jul 3: 130, under half: 130 / 20 = 6.
    assert_eq!(base(date(2026, 7, 2)), 14);
    assert_eq!(base(date(2026, 7, 3)), 6);
    // Sep 1: 88 weekdays, 4 days; Dec 1: 23 weekdays, 1 day.
    assert_eq!(base(date(2026, 9, 1)), 4);
    assert_eq!(weekdays(date(2026, 12, 1), date(2026, 12, 31)), 23);
    assert_eq!(base(date(2026, 12, 1)), 1);
    // Dec 28: 4 weekdays, 0 days.
    assert_eq!(base(date(2026, 12, 28)), 0);
    // Hired after Dec 31 of P: nothing for P.
    assert_eq!(base(date(2027, 1, 2)), 0);
    assert_eq!(base(date(2027, 1, 1)), 0);
}

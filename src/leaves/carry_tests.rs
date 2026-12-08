//! The carry-over rules of the policy (S3 of
//! `odd/tasks/vacaciones-periodo-lct.md`) with explicit dates: every unused
//! day (the default), the statutory third, or nothing.

use chrono::NaiveDate;

use super::carry::PersonFacts;
use super::policy::{CarryOver, CarryOverStart, LeavePolicy};
use super::LeaveSummary;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn rule(carry_over: CarryOver) -> LeavePolicy {
    LeavePolicy {
        carry_over,
        ..LeavePolicy::default()
    }
}

/// Someone hired on `hire` with approved days and RR.HH.'s rows by period.
fn facts(hire: NaiveDate, approved: &[(i32, i64)], overrides: &[(i32, i64)]) -> PersonFacts {
    PersonFacts {
        hire_date: Some(hire),
        company_since: None,
        opening_days: 0,
        overrides: overrides.iter().copied().collect(),
        approved: approved.iter().copied().collect(),
        pending: [(2026, 1)].into_iter().collect(),
    }
}

/// `(base, carried, available, remaining, carried left, older)` of 2026.
fn p2026(policy: &LeavePolicy, facts: &PersonFacts) -> (i64, i64, i64, i64, i64, bool) {
    let s: LeaveSummary = policy.summary(2026, facts);
    (
        s.base_days,
        s.carried_days,
        s.total_days,
        s.remaining_days,
        s.carried_left_days,
        s.carried_older,
    )
}

/// Hired Mar 3 2025: 14 days in 2025 (8 taken) and 14 in 2026.
fn six_unused() -> PersonFacts {
    facts(date(2025, 3, 3), &[(2025, 8)], &[])
}

#[test]
fn every_unused_day_carries_over_by_default() {
    // The user's example: 14 + the 6 left of 2025 = 20, "6 del período
    // anterior".
    let policy = LeavePolicy::default();
    assert_eq!(policy.carry_over, CarryOver::All);
    let summary = policy.summary(2026, &six_unused());
    assert_eq!(
        summary,
        LeaveSummary {
            period: 2026,
            period_end: date(2027, 9, 30),
            base_days: 14,
            carried_days: 6,
            total_days: 20,
            used_days: 0,
            pending_days: 1,
            remaining_days: 20,
            carried_left_days: 6,
            carried_older: false,
        }
    );
    // Days taken in 2026 come out of the carried ones first.
    let mut taken = six_unused();
    taken.approved.insert(2026, 4);
    assert_eq!(p2026(&policy, &taken), (14, 6, 20, 16, 2, false));
    taken.approved.insert(2026, 9);
    assert_eq!(p2026(&policy, &taken), (14, 6, 20, 11, 0, false));
}

#[test]
fn unused_days_accumulate_over_several_periods() {
    let policy = rule(CarryOver::All);
    // Hired Mar 1 2023: 14 days a period. 2023: 10 taken, 4 pass.
    // 2024: 12 taken (the 4 first), 6 pass. 2025: none taken, 6 + 14 pass.
    let three = facts(date(2023, 3, 1), &[(2023, 10), (2024, 12)], &[]);
    assert_eq!(p2026(&policy, &three), (14, 20, 34, 34, 20, true));
    // Taking 6 in 2026 uses up the oldest ones (2024's): the 14 left are
    // all of the previous period.
    let mut taken = three.clone();
    taken.approved.insert(2026, 6);
    assert_eq!(p2026(&policy, &taken), (14, 20, 34, 28, 14, false));
    // The walk starts at the hire date: days before it do not count.
    let mut before = three;
    before.approved.insert(2021, 40);
    before.overrides.insert(2021, 99);
    assert_eq!(p2026(&policy, &before), (14, 20, 34, 34, 20, true));
}

#[test]
fn nothing_carries_when_everything_was_taken() {
    let policy = rule(CarryOver::All);
    let spent = facts(date(2024, 3, 1), &[(2024, 14), (2025, 14)], &[]);
    assert_eq!(p2026(&policy, &spent), (14, 0, 14, 14, 0, false));
    // More taken than available never carries a debt.
    let over = facts(date(2024, 3, 1), &[(2024, 14), (2025, 16)], &[]);
    assert_eq!(p2026(&policy, &over), (14, 0, 14, 14, 0, false));
    // No legajo: nothing to carry, nothing to take.
    let none = policy.summary(2026, &PersonFacts::default());
    assert_eq!((none.total_days, none.carried_days), (0, 0));
}

#[test]
fn an_override_replaces_only_its_period_base() {
    let policy = rule(CarryOver::All);
    // 2023 all taken; RR.HH. gave 30 for 2024 (10 taken): 20 pass, plus
    // 2025's unused 14.
    let middle = facts(date(2023, 3, 1), &[(2023, 14), (2024, 10)], &[(2024, 30)]);
    assert_eq!(p2026(&policy, &middle), (14, 34, 48, 48, 34, true));
    // A row for 2026 replaces its base; the carry-over is added on top.
    let mut own = middle;
    own.overrides.insert(2026, 5);
    assert_eq!(p2026(&policy, &own), (5, 34, 39, 39, 34, true));
}

#[test]
fn the_third_rule_caps_and_never_chains() {
    let policy = rule(CarryOver::Third);
    // 6 left of 14, capped at 4.
    assert_eq!(p2026(&policy, &six_unused()), (14, 4, 18, 18, 4, false));
    // Less left than the cap.
    let two = facts(date(2025, 3, 3), &[(2025, 12)], &[]);
    assert_eq!(p2026(&policy, &two), (14, 2, 16, 16, 2, false));
    // Only 2025 counts, whatever 2023 and 2024 left.
    let three = facts(date(2023, 3, 1), &[(2023, 10), (2024, 12)], &[]);
    assert_eq!(p2026(&policy, &three), (14, 4, 18, 18, 4, false));
    // Nothing left, or no days at all in 2025.
    let spent = facts(date(2024, 3, 1), &[(2025, 14)], &[]);
    assert_eq!(p2026(&policy, &spent).1, 0);
    let new = facts(date(2026, 3, 2), &[], &[]);
    assert_eq!(p2026(&policy, &new), (14, 0, 14, 14, 0, false));
    // The cap reads 2025's override: 9 / 3.
    let manual = facts(date(2024, 3, 1), &[(2025, 1)], &[(2025, 9)]);
    assert_eq!(p2026(&policy, &manual).1, 3);
}

#[test]
fn with_no_carry_over_each_period_stands_alone() {
    let policy = rule(CarryOver::None);
    assert_eq!(p2026(&policy, &six_unused()), (14, 0, 14, 14, 0, false));
    let three = facts(date(2023, 3, 1), &[(2023, 10), (2024, 12)], &[]);
    assert_eq!(p2026(&policy, &three), (14, 0, 14, 14, 0, false));
}

#[test]
fn requests_count_in_the_period_of_their_start() {
    let policy = LeavePolicy::default();
    let mut facts = PersonFacts::default();
    policy.count_request(&mut facts, date(2026, 12, 28), 7, "approved");
    policy.count_request(&mut facts, date(2027, 2, 10), 3, "approved");
    policy.count_request(&mut facts, date(2026, 9, 30), 2, "pending");
    policy.count_request(&mut facts, date(2026, 10, 1), 1, "pending");
    policy.count_request(&mut facts, date(2026, 10, 5), 5, "rejected");
    policy.count_request(&mut facts, date(2026, 10, 6), 5, "cancelled");
    assert_eq!(facts.approved, [(2026, 10)].into_iter().collect());
    assert_eq!(facts.pending, [(2025, 2), (2026, 1)].into_iter().collect());
}

/// The same facts in a company that joined Nexo on `day`.
fn since(mut facts: PersonFacts, day: NaiveDate) -> PersonFacts {
    facts.company_since = Some(day);
    facts
}

#[test]
fn carry_over_counts_from_the_company_first_period_in_nexo() {
    let policy = LeavePolicy::default();
    assert_eq!(policy.carry_over_from, CarryOverStart::CompanyStart);
    // Hired Mar 1 2019 (21 days a period), the company in Nexo since
    // Nov 15 2026: nothing of 2019–2025 is known, so nothing carries.
    let veteran = since(
        facts(date(2019, 3, 1), &[(2026, 5)], &[]),
        date(2026, 11, 15),
    );
    assert_eq!(p2026(&policy, &veteran), (21, 0, 21, 16, 0, false));
    // The next period accumulates as usual: 21 - 5 = 16.
    let next = policy.summary(2027, &veteran);
    assert_eq!(
        (next.base_days, next.carried_days, next.total_days),
        (21, 16, 37)
    );
    // Hired after the company joined: from the hire's period.
    let joined = since(
        facts(date(2023, 3, 1), &[(2023, 10), (2024, 12)], &[]),
        date(2020, 1, 10),
    );
    assert_eq!(p2026(&policy, &joined), (14, 20, 34, 34, 20, true));
    // An opening balance: RR.HH.'s row for the first period (Jan 10 2026
    // is in 2025), unused, passes on.
    let opening = since(
        facts(date(2019, 3, 1), &[], &[(2025, 30)]),
        date(2026, 1, 10),
    );
    assert_eq!(p2026(&policy, &opening), (21, 30, 51, 51, 30, false));
    // A start period the company chose.
    let chosen = LeavePolicy {
        carry_over_from: CarryOverStart::Period(2025),
        ..LeavePolicy::default()
    };
    let veteran = since(facts(date(2019, 3, 1), &[], &[]), date(2026, 11, 15));
    assert_eq!(p2026(&chosen, &veteran), (21, 21, 42, 42, 21, false));
}

#[test]
fn nothing_carries_into_the_carry_over_start_under_third_either() {
    let third = rule(CarryOver::Third);
    // The company joined Nexo during 2026: what 2025 left is not known.
    let late = since(six_unused(), date(2026, 11, 15));
    assert_eq!(p2026(&third, &late), (14, 0, 14, 14, 0, false));
    assert_eq!(
        p2026(&rule(CarryOver::None), &late),
        (14, 0, 14, 14, 0, false)
    );
    // Hired in 2017 (21 days), the company since 2026: nothing invented
    // from 2025, as with every unused day.
    let veteran = since(facts(date(2017, 3, 1), &[], &[]), date(2026, 10, 2));
    assert_eq!(p2026(&third, &veteran), (21, 0, 21, 21, 0, false));
    assert_eq!(p2026(&LeavePolicy::default(), &veteran).1, 0);
    // The next period gets its third as usual: 21 / 3.
    assert_eq!(third.summary(2027, &veteran).carried_days, 7);
    // A start period the company chose, later than the hire's.
    let chosen = LeavePolicy {
        carry_over_from: CarryOverStart::Period(2026),
        ..third
    };
    assert_eq!(p2026(&chosen, &six_unused()).1, 0);
    let earlier = LeavePolicy {
        carry_over_from: CarryOverStart::Period(2025),
        ..rule(CarryOver::Third)
    };
    assert_eq!(p2026(&earlier, &six_unused()).1, 4);
}

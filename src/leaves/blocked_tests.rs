//! Blocked dates (S7 of `odd/tasks/politicas-empresa.md`) as pure rules:
//! the overlap at both ends, warn against block, types that do not deduct,
//! the text and the refusal message joined with another blocking rule.

use chrono::NaiveDate;

use super::blocked::{blocked_warnings, BlockedRange};
use super::policy::LeavePolicy;
use super::rules::{RequestRules, RuleLevel};
use super::warnings::{blocked_message, blocking, request_warnings, LeaveWarning, WarningRules};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// "Cierre" from Dec 20 2027 to Jan 5 2028.
fn closure(blocks: bool) -> BlockedRange {
    BlockedRange {
        name: "Cierre".into(),
        start: date(2027, 12, 20),
        end: date(2028, 1, 5),
        blocks,
    }
}

fn hit(blocks: bool) -> LeaveWarning {
    LeaveWarning::BlockedDates {
        name: "Cierre".into(),
        start: date(2027, 12, 20),
        end: date(2028, 1, 5),
        blocks,
    }
}

#[test]
fn a_request_touching_the_first_or_last_day_overlaps_and_adjacent_days_do_not() {
    let ranges = [closure(false)];
    let found = |start, end| blocked_warnings(&ranges, start, end, true);
    // Ends the day before / starts the day after: outside.
    assert_eq!(found(date(2027, 12, 10), date(2027, 12, 19)), Vec::new());
    assert_eq!(found(date(2028, 1, 6), date(2028, 1, 20)), Vec::new());
    // Touching the first day, the last day, inside, around.
    for (start, end) in [
        (date(2027, 12, 10), date(2027, 12, 20)),
        (date(2028, 1, 5), date(2028, 1, 20)),
        (date(2027, 12, 24), date(2027, 12, 24)),
        (date(2027, 12, 1), date(2028, 2, 1)),
    ] {
        assert_eq!(found(start, end), vec![hit(false)], "{start} – {end}");
    }
}

#[test]
fn only_types_that_deduct_balance_are_affected() {
    let ranges = [closure(true)];
    let (start, end) = (date(2027, 12, 22), date(2027, 12, 23));
    assert_eq!(
        blocked_warnings(&ranges, start, end, false),
        Vec::new(),
        "a type that does not deduct"
    );
    assert_eq!(blocked_warnings(&ranges, start, end, true), vec![hit(true)]);
}

#[test]
fn warn_only_warns_and_block_refuses_with_its_text() {
    let advice = LeavePolicy::default().advice;
    let (start, end) = (date(2027, 12, 27), date(2028, 1, 9));
    let asked = date(2027, 10, 1);
    // A Monday stretch of two weeks in the window asked early: only the
    // blocked dates speak.
    let warned = request_warnings(&advice, &[closure(false)], start, end, asked, true);
    assert_eq!(warned, vec![hit(false)]);
    assert_eq!(blocking(&advice, &warned), Vec::new(), "warn never blocks");
    assert_eq!(
        hit(false).text(),
        "Cae en fechas bloqueadas: Cierre (del 20/12 al 5/1)."
    );
    let blocked = request_warnings(&advice, &[closure(true)], start, end, asked, true);
    assert_eq!(blocking(&advice, &blocked), vec![hit(true)]);
    assert_eq!(
        blocked_message(&blocking(&advice, &blocked)).as_deref(),
        Some("No se puede pedir: Cae en fechas bloqueadas: Cierre (del 20/12 al 5/1).")
    );
}

#[test]
fn a_blocked_range_joins_the_other_blocking_rules_in_one_message() {
    let advice = RequestRules {
        monday: RuleLevel::Block,
        ..RequestRules::default()
    }
    .advice();
    // A Tuesday start.
    let (start, end) = (date(2027, 12, 28), date(2028, 1, 10));
    let found = request_warnings(
        &advice,
        &[closure(true)],
        start,
        end,
        date(2027, 10, 1),
        true,
    );
    assert_eq!(
        blocked_message(&blocking(&advice, &found)).as_deref(),
        Some(
            "No se puede pedir: No empieza un lunes. La ley pide que las vacaciones empiecen \
             un lunes o el día hábil siguiente. Cae en fechas bloqueadas: Cierre (del 20/12 \
             al 5/1)."
        )
    );
}

#[test]
fn several_ranges_warn_each_by_start() {
    let later = BlockedRange {
        name: "Inventario".into(),
        start: date(2028, 1, 8),
        end: date(2028, 1, 8),
        blocks: false,
    };
    let found = blocked_warnings(
        &[later.clone(), closure(false)],
        date(2028, 1, 1),
        date(2028, 1, 31),
        true,
    );
    assert_eq!(
        found,
        vec![
            hit(false),
            LeaveWarning::BlockedDates {
                name: "Inventario".into(),
                start: later.start,
                end: later.end,
                blocks: false,
            }
        ]
    );
}

#[test]
fn the_drawer_rules_carry_the_blocked_dates() {
    let rules = WarningRules {
        advice: LeavePolicy::default().advice,
        today: date(2027, 10, 1),
        blocked: vec![closure(true)],
    };
    assert_eq!(
        rules.blocking_for_dates("2027-12-27", "2028-01-09", true),
        vec![hit(true)]
    );
    assert_eq!(
        rules.blocking_for_dates("2027-12-27", "2028-01-09", false),
        Vec::new()
    );
    // The Monday after the range: nothing.
    assert_eq!(
        rules.for_dates("2028-01-10", "2028-01-23", true),
        Vec::new()
    );
}

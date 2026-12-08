//! The request warnings (S5 of `odd/tasks/vacaciones-periodo-lct.md`),
//! each rule at its boundary, with explicit dates only.

use chrono::NaiveDate;

use super::policy::{LeavePolicy, MonthDay, RequestAdvice};
use super::warnings::{leave_warnings, LeaveWarning, WarningRules};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn law() -> RequestAdvice {
    LeavePolicy::default().advice
}

/// The warnings of a vacation from `start` to `end` asked for on
/// `asked`, under the law's thresholds.
fn warnings(start: NaiveDate, end: NaiveDate, asked: NaiveDate) -> Vec<LeaveWarning> {
    leave_warnings(&law(), start, end, asked, true)
}

/// Asked long enough before.
fn early(start: NaiveDate) -> NaiveDate {
    start - chrono::Duration::days(60)
}

/// Monday Nov 2 2026 to Sunday Nov 15: nothing to say.
fn fine() -> (NaiveDate, NaiveDate) {
    (date(2026, 11, 2), date(2026, 11, 15))
}

fn window() -> (MonthDay, MonthDay) {
    (
        MonthDay { month: 10, day: 1 },
        MonthDay { month: 4, day: 30 },
    )
}

#[test]
fn a_monday_start_of_two_weeks_in_the_window_asked_early_has_none() {
    let (start, end) = fine();
    assert_eq!(warnings(start, end, early(start)), Vec::new());
}

#[test]
fn a_start_other_than_monday_warns() {
    let (monday, tuesday) = (date(2026, 11, 2), date(2026, 11, 3));
    let end = date(2026, 11, 16);
    assert_eq!(warnings(monday, end, early(monday)), Vec::new());
    assert_eq!(
        warnings(tuesday, end, early(tuesday)),
        vec![LeaveWarning::NotMonday]
    );
    // Sunday too: no holiday data, so no "next working day" either.
    let sunday = date(2026, 11, 1);
    assert_eq!(
        warnings(sunday, end, early(sunday)),
        vec![LeaveWarning::NotMonday]
    );
    assert_eq!(
        LeaveWarning::NotMonday.text(),
        "No empieza un lunes. La ley pide que las vacaciones empiecen un lunes o el día hábil \
         siguiente."
    );
}

#[test]
fn a_stretch_shorter_than_seven_days_warns() {
    let start = date(2026, 11, 2);
    assert_eq!(
        warnings(start, date(2026, 11, 8), early(start)),
        Vec::new(),
        "7 days"
    );
    let six = LeaveWarning::ShortStretch { days: 6, min: 7 };
    assert_eq!(
        warnings(start, date(2026, 11, 7), early(start)),
        vec![six.clone()]
    );
    assert_eq!(
        six.text(),
        "Es un tramo de 6 días. Los tramos de menos de 7 días necesitan acuerdo."
    );
    let one = LeaveWarning::ShortStretch { days: 1, min: 7 };
    assert_eq!(warnings(start, start, early(start)), vec![one.clone()]);
    assert_eq!(
        one.text(),
        "Es un tramo de 1 día. Los tramos de menos de 7 días necesitan acuerdo."
    );
}

#[test]
fn any_day_outside_october_to_april_warns() {
    let outside = LeaveWarning::OutsideWindow {
        from: window().0,
        to: window().1,
    };
    assert_eq!(
        outside.text(),
        "Cae fuera del período habitual de vacaciones (1 de octubre al 30 de abril)."
    );
    // Ending on Apr 30 / starting on Oct 1 (a Thursday) is inside.
    let monday = date(2027, 4, 19);
    assert_eq!(
        warnings(monday, date(2027, 4, 30), early(monday)),
        Vec::new()
    );
    assert_eq!(
        warnings(monday, date(2027, 5, 1), early(monday)),
        vec![outside.clone()]
    );
    let (sep_28, oct_1) = (date(2026, 9, 28), date(2026, 10, 1));
    assert_eq!(
        warnings(sep_28, date(2026, 10, 11), early(sep_28)),
        vec![outside.clone()],
        "Sep 28 – Oct 11"
    );
    assert_eq!(
        warnings(oct_1, date(2026, 10, 14), early(oct_1)),
        vec![LeaveWarning::NotMonday],
        "Oct 1 – 14"
    );
    // Apr 28 – May 3: only its last days fall outside; still one warning.
    let apr_28 = date(2027, 4, 28);
    assert_eq!(
        warnings(apr_28, date(2027, 5, 3), early(apr_28)),
        vec![
            LeaveWarning::NotMonday,
            LeaveWarning::ShortStretch { days: 6, min: 7 },
            outside.clone(),
        ]
    );
    // December to January wraps the year, inside.
    let dec_28 = date(2026, 12, 28);
    assert_eq!(
        warnings(dec_28, date(2027, 1, 10), early(dec_28)),
        Vec::new()
    );
}

#[test]
fn less_than_thirty_days_of_notice_warns() {
    let (start, end) = fine();
    let asked = |days: i64| start - chrono::Duration::days(days);
    assert_eq!(warnings(start, end, asked(30)), Vec::new());
    let short = LeaveWarning::ShortNotice {
        days: 29,
        usual: 30,
    };
    assert_eq!(warnings(start, end, asked(29)), vec![short.clone()]);
    assert_eq!(
        short.text(),
        "Se pide con 29 días de anticipación (lo habitual son 30)."
    );
    assert_eq!(
        LeaveWarning::ShortNotice { days: 1, usual: 30 }.text(),
        "Se pide con 1 día de anticipación (lo habitual son 30)."
    );
    // Asked after it started: no notice at all.
    assert_eq!(
        warnings(start, end, asked(-3)),
        vec![LeaveWarning::ShortNotice { days: 0, usual: 30 }]
    );
}

#[test]
fn every_rule_at_once_comes_in_a_stable_order() {
    // Tuesday May 4 2027, 3 days, asked the day before.
    let start = date(2027, 5, 4);
    assert_eq!(
        warnings(start, date(2027, 5, 6), date(2027, 5, 3)),
        vec![
            LeaveWarning::NotMonday,
            LeaveWarning::ShortStretch { days: 3, min: 7 },
            LeaveWarning::OutsideWindow {
                from: window().0,
                to: window().1,
            },
            LeaveWarning::ShortNotice { days: 1, usual: 30 },
        ]
    );
}

#[test]
fn types_that_do_not_deduct_never_warn() {
    let start = date(2027, 5, 4);
    assert_eq!(
        leave_warnings(&law(), start, date(2027, 5, 6), date(2027, 5, 3), false),
        Vec::new()
    );
}

#[test]
fn the_policy_turns_each_rule_off_or_changes_its_numbers() {
    let start = date(2027, 5, 4);
    let (end, asked) = (date(2027, 5, 6), date(2027, 5, 3));
    let off = RequestAdvice {
        start_on_monday: false,
        min_stretch_days: None,
        window: None,
        notice_days: None,
        blocking: Default::default(),
    };
    assert_eq!(leave_warnings(&off, start, end, asked, true), Vec::new());

    // Other numbers: 3-day stretches, a May–August window, 1 day notice.
    let summer = (
        MonthDay { month: 5, day: 1 },
        MonthDay { month: 8, day: 31 },
    );
    let other = RequestAdvice {
        start_on_monday: false,
        min_stretch_days: Some(3),
        window: Some(summer),
        notice_days: Some(1),
        blocking: Default::default(),
    };
    assert_eq!(leave_warnings(&other, start, end, asked, true), Vec::new());
    let other = RequestAdvice {
        min_stretch_days: Some(4),
        notice_days: Some(2),
        ..other
    };
    let found = leave_warnings(&other, start, end, asked, true);
    assert_eq!(
        found,
        vec![
            LeaveWarning::ShortStretch { days: 3, min: 4 },
            LeaveWarning::ShortNotice { days: 1, usual: 2 },
        ]
    );
    assert_eq!(
        found.iter().map(LeaveWarning::text).collect::<Vec<_>>(),
        [
            "Es un tramo de 3 días. Los tramos de menos de 4 días necesitan acuerdo.",
            "Se pide con 1 día de anticipación (lo habitual son 2).",
        ]
    );
    let outside = LeaveWarning::OutsideWindow {
        from: summer.0,
        to: summer.1,
    };
    assert_eq!(
        leave_warnings(
            &other,
            date(2027, 9, 6),
            date(2027, 9, 12),
            early(start),
            true
        ),
        vec![outside.clone()]
    );
    assert_eq!(
        outside.text(),
        "Cae fuera del período habitual de vacaciones (1 de mayo al 31 de agosto)."
    );
}

#[test]
fn the_drawer_rules_read_its_iso_dates() {
    let rules = WarningRules {
        advice: law(),
        today: date(2027, 5, 3),
        blocked: Vec::new(),
    };
    assert_eq!(rules.for_dates("2027-05-04", "2027-05-06", true).len(), 4);
    assert_eq!(
        rules.for_dates("2027-05-04", "2027-05-06", false),
        Vec::new()
    );
    assert_eq!(rules.for_dates("", "2027-05-06", true), Vec::new());
    assert_eq!(
        rules.for_dates("2027-05-06", "2027-05-04", true),
        Vec::new()
    );
}

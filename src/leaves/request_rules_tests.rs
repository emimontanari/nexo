//! The request rules with three levels (S3 of
//! `odd/tasks/politicas-empresa.md`), pure: "no aplica" says nothing,
//! "avisa" warns, "impide pedir" warns and refuses with every broken
//! rule's text.

use chrono::NaiveDate;

use super::policy::LeavePolicy;
use super::rules::{RequestRules, RuleLevel};
use super::warnings::{blocked_message, blocking, leave_warnings, LeaveWarning, WarningRules};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// A Tuesday-to-Thursday in May, asked the day before: it breaks all four
/// rules of the law.
fn breaks_all(rules: &RequestRules) -> (Vec<LeaveWarning>, Vec<LeaveWarning>) {
    let advice = rules.advice();
    let found = leave_warnings(
        &advice,
        date(2027, 5, 4),
        date(2027, 5, 6),
        date(2027, 5, 3),
        true,
    );
    let blocked = blocking(&advice, &found);
    (found, blocked)
}

fn all_at(level: RuleLevel) -> RequestRules {
    RequestRules {
        monday: level,
        min_stretch: level,
        window: level,
        notice: level,
        ..RequestRules::default()
    }
}

const NOT_MONDAY: &str =
    "No empieza un lunes. La ley pide que las vacaciones empiecen un lunes o el día hábil siguiente.";

#[test]
fn by_default_every_rule_warns_with_the_law_numbers() {
    let rules = RequestRules::default();
    assert_eq!(all_at(RuleLevel::Warn), rules);
    assert_eq!(rules.advice(), LeavePolicy::default().advice);
    let (found, blocked) = breaks_all(&rules);
    assert_eq!(found.len(), 4, "{found:?}");
    assert_eq!(blocked, Vec::new());
    assert_eq!(blocked_message(&blocked), None);
}

#[test]
fn an_off_rule_says_nothing() {
    let (found, blocked) = breaks_all(&all_at(RuleLevel::Off));
    assert_eq!(found, Vec::new());
    assert_eq!(blocked, Vec::new());
    // One rule off, the others warn.
    let (found, _) = breaks_all(&RequestRules {
        notice: RuleLevel::Off,
        ..RequestRules::default()
    });
    assert_eq!(found.len(), 3);
    assert!(!found
        .iter()
        .any(|w| matches!(w, LeaveWarning::ShortNotice { .. })));
}

#[test]
fn each_rule_can_block_on_its_own() {
    let cases: [(RequestRules, LeaveWarning); 4] = [
        (
            RequestRules {
                monday: RuleLevel::Block,
                ..RequestRules::default()
            },
            LeaveWarning::NotMonday,
        ),
        (
            RequestRules {
                min_stretch: RuleLevel::Block,
                ..RequestRules::default()
            },
            LeaveWarning::ShortStretch { days: 3, min: 7 },
        ),
        (
            RequestRules {
                window: RuleLevel::Block,
                ..RequestRules::default()
            },
            LeaveWarning::OutsideWindow {
                from: RequestRules::default().window_from,
                to: RequestRules::default().window_to,
            },
        ),
        (
            RequestRules {
                notice: RuleLevel::Block,
                ..RequestRules::default()
            },
            LeaveWarning::ShortNotice { days: 1, usual: 30 },
        ),
    ];
    for (rules, expected) in cases {
        let (found, blocked) = breaks_all(&rules);
        assert_eq!(found.len(), 4, "a blocking rule still warns: {found:?}");
        assert_eq!(blocked, vec![expected.clone()]);
        assert_eq!(
            blocked_message(&blocked),
            Some(format!("No se puede pedir: {}", expected.text()))
        );
    }
}

#[test]
fn the_refusal_names_every_blocking_rule_in_order() {
    let (_, blocked) = breaks_all(&RequestRules {
        monday: RuleLevel::Block,
        window: RuleLevel::Off,
        notice: RuleLevel::Block,
        notice_days: 5,
        ..RequestRules::default()
    });
    assert_eq!(
        blocked_message(&blocked).unwrap(),
        format!(
            "No se puede pedir: {NOT_MONDAY} Se pide con 1 día de anticipación (lo habitual son 5)."
        )
    );
    let (found, blocked) = breaks_all(&all_at(RuleLevel::Block));
    assert_eq!(blocked, found);
}

#[test]
fn types_that_do_not_deduct_are_never_warned_nor_blocked() {
    let rules = WarningRules {
        advice: all_at(RuleLevel::Block).advice(),
        today: date(2027, 5, 3),
        blocked: Vec::new(),
    };
    assert_eq!(
        rules.blocking_for_dates("2027-05-04", "2027-05-06", false),
        Vec::new()
    );
    assert_eq!(
        rules
            .blocking_for_dates("2027-05-04", "2027-05-06", true)
            .len(),
        4
    );
    // A Monday stretch of 7 days in October asked long before: nothing.
    assert_eq!(
        WarningRules {
            today: date(2027, 1, 4),
            blocked: Vec::new(),
            ..rules
        }
        .blocking_for_dates("2027-10-04", "2027-10-10", true),
        Vec::new()
    );
}

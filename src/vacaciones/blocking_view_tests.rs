//! The request drawer with rules at "impide pedir" (S3 of
//! `odd/tasks/politicas-empresa.md`): the broken blocking rules show as an
//! error callout and the submit is disabled (the server has the last
//! word); the rules that only warn keep their warning callout.

use chrono::NaiveDate;
use leptos::prelude::*;
use uuid::Uuid;

use super::data::{LeaveBalance, MyBalances};
use super::request::{RequestDrawer, RequestForm};
use super::team::{MemberBalances, TeamBalances};
use crate::leaves::rules::{RequestRules, RuleLevel};
use crate::leaves::warnings::{LeaveWarning, WarningRules};
use crate::test_support::{attr, nesting_violations, open_tags};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn balance(code: &str, deducts: bool) -> LeaveBalance {
    LeaveBalance {
        unit: "days".to_owned(),
        used_minutes: 0,
        pending_minutes: 0,
        bank_minutes: None,
        cap: None,
        cap_blocks: false,
        policy_description: None,
        code: code.into(),
        name: code.into(),
        icon: "tree-palm".into(),
        archived: false,
        deducts_balance: deducts,
        base_days: 14,
        carried_days: 0,
        total_days: 14,
        remaining_days: deducts.then_some(14),
        carried_left_days: 0,
        carried_older: false,
        used_days: 0,
        pending_days: 0,
    }
}

/// The drawer (own, or on behalf of its only member) under `rules`, asked
/// on Monday May 3 2027, with `values` as type, start and end.
fn drawer(rules: RequestRules, behalf: bool, values: [&'static str; 3]) -> String {
    Owner::new().with(move || {
        let warning_rules = WarningRules {
            advice: rules.advice(),
            today: date(2027, 5, 3),
            blocked: Vec::new(),
        };
        let balances = vec![balance("vacaciones", true), balance("enfermedad", false)];
        let form = RequestForm::new();
        for (field, value) in [form.leave_type, form.start, form.end]
            .into_iter()
            .zip(values)
        {
            field.set(value.to_owned());
        }
        let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
        let data = |balances| MyBalances {
            hours_bank: None,
            period: 2026,
            period_end: date(2027, 9, 30),
            period_start: None,
            projected: None,
            balances,
            warning_rules: warning_rules.clone(),
            approver: None,
        };
        if behalf {
            let member = MemberBalances {
                id: Uuid::new_v4(),
                name: "Rita Ríos".into(),
                email: "rita@nexo.test".into(),
                area: "Ventas".into(),
                balances,
            };
            form.person.set(member.id.to_string());
            let team = TeamBalances {
                period: 2026,
                period_end: date(2027, 9, 30),
                members: vec![member],
                warning_rules: warning_rules.clone(),
                viewer_is_admin: false,
                viewer_legajo: None,
            };
            let data = data(Vec::new());
            view! { <RequestDrawer open data refresh form team/> }
                .into_view()
                .to_html()
        } else {
            let data = data(balances);
            view! { <RequestDrawer open data refresh form/> }
                .into_view()
                .to_html()
        }
    })
}

fn monday_blocks() -> RequestRules {
    RequestRules {
        monday: RuleLevel::Block,
        ..RequestRules::default()
    }
}

fn submit_disabled(html: &str) -> bool {
    open_tags(html, r#"type="submit""#)[0].contains(" disabled")
}

#[test]
fn a_broken_blocking_rule_shows_an_error_and_disables_the_submit() {
    for behalf in [false, true] {
        // Tuesday to Thursday: breaks every rule; only Monday blocks.
        let html = drawer(
            monday_blocks(),
            behalf,
            ["vacaciones", "2027-05-04", "2027-05-06"],
        );
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        let blocked = open_tags(&html, r#"data-callout="bloqueos""#);
        assert_eq!(blocked.len(), 1, "{behalf}: {html}");
        assert_eq!(attr(blocked[0], "data-tone"), Some("danger"));
        assert_eq!(attr(blocked[0], "role"), Some("alert"));
        assert!(html.contains("No se puede pedir:"), "{html}");
        assert!(html.contains(&LeaveWarning::NotMonday.text()), "{html}");
        // The other three still warn, below it; Monday is not repeated.
        let warned = open_tags(&html, r#"data-callout="avisos""#);
        assert_eq!(warned.len(), 1);
        assert_eq!(html.matches(&LeaveWarning::NotMonday.text()).count(), 1);
        assert!(submit_disabled(&html), "{behalf}");
        let order = [
            html.find(r#"data-callout="bloqueos""#).unwrap(),
            html.find(r#"data-callout="avisos""#).unwrap(),
            html.find(r#"type="submit""#).unwrap(),
        ];
        assert!(order.is_sorted(), "{behalf}");

        // A Monday start: nothing blocks.
        let html = drawer(
            monday_blocks(),
            behalf,
            ["vacaciones", "2027-05-03", "2027-05-09"],
        );
        assert!(open_tags(&html, r#"data-callout="bloqueos""#).is_empty());
        assert!(!submit_disabled(&html), "{behalf}");
    }
}

#[test]
fn warning_rules_and_other_types_never_disable_the_submit() {
    for behalf in [false, true] {
        let html = drawer(
            RequestRules::default(),
            behalf,
            ["vacaciones", "2027-05-04", "2027-05-06"],
        );
        assert!(open_tags(&html, r#"data-callout="bloqueos""#).is_empty());
        assert!(!submit_disabled(&html));
        let all_block = RequestRules {
            monday: RuleLevel::Block,
            min_stretch: RuleLevel::Block,
            window: RuleLevel::Block,
            notice: RuleLevel::Block,
            ..RequestRules::default()
        };
        let html = drawer(
            all_block,
            behalf,
            ["enfermedad", "2027-05-04", "2027-05-06"],
        );
        assert!(open_tags(&html, r#"data-callout="bloqueos""#).is_empty());
        assert!(open_tags(&html, r#"data-callout="avisos""#).is_empty());
        assert!(!submit_disabled(&html));
        // Every rule blocking: one error callout and no warning one.
        let html = drawer(
            all_block,
            behalf,
            ["vacaciones", "2027-05-04", "2027-05-06"],
        );
        assert_eq!(open_tags(&html, r#"data-callout="bloqueos""#).len(), 1);
        assert!(open_tags(&html, r#"data-callout="avisos""#).is_empty());
        assert!(submit_disabled(&html));
    }
}

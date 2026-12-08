//! The request drawer with the área quota and blocked dates (S6, S7 of
//! `odd/tasks/politicas-empresa.md`): the quota answer of the dates on
//! screen joins the warnings callout (own and on behalf) and never
//! disables the submit; blocked dates at "impide pedir" show in the error
//! callout and disable it, at "avisa" in the warnings callout; a type
//! that does not deduct is not affected by them.

use chrono::NaiveDate;
use leptos::prelude::*;
use uuid::Uuid;

use super::data::{LeaveBalance, MyBalances};
use super::quota::QuotaChecks;
use super::request::{RequestDrawer, RequestForm};
use super::team::{MemberBalances, TeamBalances};
use crate::leaves::blocked::BlockedRange;
use crate::leaves::policy::LeavePolicy;
use crate::leaves::warnings::{LeaveWarning, WarningRules};
use crate::test_support::open_tags;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn balance(code: &str, deducts: bool) -> LeaveBalance {
    LeaveBalance {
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

/// Monday Nov 8 2027 to Sunday Nov 21: nothing else to say (asked on
/// Oct 1, in the window, two weeks).
const START: &str = "2027-11-08";
const END: &str = "2027-11-21";

fn quota() -> LeaveWarning {
    LeaveWarning::AreaQuota {
        area: "Ventas".into(),
        absent: 3,
        max: 2,
        day: date(2027, 11, 10),
        more: 2,
    }
}

/// The drawer (own, or on behalf of its only member) with `code` from
/// [`START`] to [`END`], the company's `blocked` dates and, when given,
/// the quota answer for those dates.
fn drawer(
    code: &'static str,
    blocked: Vec<BlockedRange>,
    answer: Option<LeaveWarning>,
    behalf: bool,
) -> String {
    Owner::new().with(move || {
        let warning_rules = WarningRules {
            advice: LeavePolicy::default().advice,
            today: date(2027, 10, 1),
            blocked,
        };
        let balances = vec![balance("vacaciones", true), balance("enfermedad", false)];
        let form = RequestForm::new();
        for (field, value) in [form.leave_type, form.start, form.end]
            .into_iter()
            .zip([code, START, END])
        {
            field.set(value.to_owned());
        }
        let member = Uuid::new_v4();
        let person = if behalf {
            member.to_string()
        } else {
            String::new()
        };
        form.person.set(person.clone());
        let checks = QuotaChecks::new();
        checks.preset((person, START.into(), END.into()), answer);
        provide_context(checks);
        let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
        let data = |balances| MyBalances {
            period: 2027,
            period_end: date(2028, 9, 30),
            balances,
            warning_rules: warning_rules.clone(),
        };
        if behalf {
            let team = TeamBalances {
                period: 2027,
                period_end: date(2028, 9, 30),
                members: vec![MemberBalances {
                    id: member,
                    name: "Rita Ríos".into(),
                    email: "rita@nexo.test".into(),
                    area: "Ventas".into(),
                    balances,
                }],
                warning_rules: warning_rules.clone(),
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

fn submit_disabled(html: &str) -> bool {
    open_tags(html, r#"type="submit""#)[0].contains(" disabled")
}

fn callout<'a>(html: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!(r#"data-callout="{name}""#);
    let at = html.find(&marker)?;
    let end = html[at..].find("</div>").map_or(html.len(), |e| at + e);
    Some(&html[at..end])
}

fn closure(blocks: bool) -> BlockedRange {
    BlockedRange {
        name: "Cierre".into(),
        start: date(2027, 11, 21),
        end: date(2027, 11, 30),
        blocks,
    }
}

const CLOSURE: &str = "Cae en fechas bloqueadas: Cierre (del 21/11 al 30/11).";
const QUOTA: &str =
    "El área Ventas tendría 3 personas ausentes el 10/11 (y 2 días más); el máximo es 2.";

#[test]
fn the_quota_answer_joins_the_warnings_and_never_blocks() {
    for behalf in [false, true] {
        let html = drawer("vacaciones", Vec::new(), Some(quota()), behalf);
        let warned = callout(&html, "avisos").expect("warnings callout");
        assert!(warned.contains(QUOTA), "{warned}");
        assert!(callout(&html, "bloqueos").is_none());
        assert!(!submit_disabled(&html), "behalf {behalf}");
    }
    // Any type: a type that does not deduct still gets it.
    let html = drawer("enfermedad", Vec::new(), Some(quota()), false);
    assert!(callout(&html, "avisos").expect("callout").contains(QUOTA));
    // Without a quota answer: no callout at all.
    let html = drawer("vacaciones", Vec::new(), None, false);
    assert!(callout(&html, "avisos").is_none(), "{html}");
}

#[test]
fn an_answer_about_other_dates_is_stale() {
    let key = |end: &str| (String::new(), START.to_owned(), end.to_owned());
    Owner::new().with(|| {
        let checks = QuotaChecks::new();
        checks.preset(key("2027-11-30"), Some(quota()));
        assert_eq!(checks.for_key(&key(END)), None, "other dates");
        // A late answer about dates asked before the last ones is dropped.
        checks.preset(key(END), None);
        checks.answered(key("2027-11-30"), Some(quota()));
        assert_eq!(checks.for_key(&key("2027-11-30")), None);
        assert_eq!(checks.for_key(&key(END)), None);
    });
}

#[test]
fn blocked_dates_at_block_disable_the_submit_and_at_warn_only_warn() {
    for behalf in [false, true] {
        let html = drawer("vacaciones", vec![closure(true)], None, behalf);
        let error = callout(&html, "bloqueos").expect("error callout");
        assert!(error.contains(CLOSURE), "{error}");
        assert!(submit_disabled(&html), "behalf {behalf}");
    }
    let html = drawer("vacaciones", vec![closure(false)], None, false);
    assert!(callout(&html, "bloqueos").is_none());
    assert!(callout(&html, "avisos").expect("warning").contains(CLOSURE));
    assert!(!submit_disabled(&html));
    // A type that does not deduct balance: nothing.
    let html = drawer("enfermedad", vec![closure(true)], None, false);
    assert!(!html.contains(CLOSURE));
    assert!(!submit_disabled(&html));
    // Starting the day after the range: nothing.
    let html = drawer(
        "vacaciones",
        vec![BlockedRange {
            start: date(2027, 11, 1),
            end: date(2027, 11, 7),
            ..closure(true)
        }],
        None,
        false,
    );
    assert!(!html.contains("Cae en fechas bloqueadas"), "{html}");
    assert!(!submit_disabled(&html));
}

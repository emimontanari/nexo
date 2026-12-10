//! The period balance as people read it (S1 and S3 of
//! `odd/tasks/vacaciones-periodo-lct.md`): the "Mis saldos" card, the
//! drawer texts and "Gestión → Saldos".

use chrono::NaiveDate;
use leptos::prelude::*;

use super::balances::BalanceCard;
use super::data::LeaveBalance;
use super::format::{carried_line, period_line, rules, type_help, type_option};
use super::team::{MemberBalances, TeamBalances};
use super::team_balances::TeamBalancesTable;
use crate::test_support::{nesting_violations, open_tags};

fn end() -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 9, 30).unwrap()
}

/// Vacaciones with `base + carried` days, 3 used and 1 pending, and
/// `remaining` left (the carry-over spent first).
fn vacation(base: i64, carried: i64, remaining: i64) -> LeaveBalance {
    let carried_left = (remaining - base).clamp(0, carried);
    LeaveBalance {
        unit: "days".to_owned(),
        used_minutes: 0,
        pending_minutes: 0,
        bank_minutes: None,
        cap: None,
        cap_blocks: false,
        policy_description: None,
        code: "vacaciones".into(),
        name: "Vacaciones".into(),
        icon: "tree-palm".into(),
        archived: false,
        deducts_balance: true,
        base_days: base,
        carried_days: carried,
        total_days: base + carried,
        remaining_days: Some(remaining),
        carried_left_days: carried_left,
        carried_older: false,
        used_days: 3,
        pending_days: 1,
    }
}

fn card(balance: LeaveBalance) -> String {
    Owner::new().with(move || {
        let panel = RwSignal::new(None::<String>);
        view! { <ul><BalanceCard balance period=2026 period_end=end() bank=None panel/></ul> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_card_shows_what_is_left_with_the_carry_over_and_the_period() {
    // The user's example: 14 + 6 unused, nothing taken: "20 días", and
    // below "6 del período anterior".
    let mut fresh = vacation(14, 6, 20);
    fresh.used_days = 0;
    let html = card(fresh);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let number = html.find(">20</b>").expect("remaining days");
    assert!(html.contains(">días</span>"), "{html}");
    let carried = html
        .find(">6 del período anterior</p>")
        .expect("carry line");
    let caption = html.find(">Disponible</p>").expect("caption");
    let period = html
        .find(">Período 2026 · hasta el 30 sep 2027</p>")
        .expect("period line");
    assert!(
        number < carried && carried < caption && caption < period,
        "{html}"
    );
    let line = open_tags(&html, r#"data-saldo="arrastre""#);
    assert_eq!(line.len(), 1, "{html}");
    assert!(line[0].contains("text-ink-muted") && line[0].contains("text-xs"));

    // Days carried from more than one earlier period.
    let mut older = vacation(14, 30, 40);
    older.carried_older = true;
    let html = card(older);
    assert!(html.contains(">26 de períodos anteriores</p>"), "{html}");
}

#[test]
fn no_carry_line_without_days_left_from_the_previous_period() {
    for balance in [vacation(14, 4, 12), vacation(14, 0, 14)] {
        let html = card(balance);
        assert!(!html.contains("del período anterior"), "{html}");
        assert!(html.contains(">Período 2026 · hasta el 30 sep 2027</p>"));
    }
}

#[test]
fn uncapped_cards_show_the_days_used_in_the_period() {
    let mut sick = vacation(14, 4, 15);
    sick.deducts_balance = false;
    sick.remaining_days = None;
    let html = card(sick);
    assert!(html.contains(">3</b>"), "{html}");
    assert!(html.contains(">Utilizado en el período</p>"), "{html}");
    assert!(!html.contains("del período anterior"), "{html}");
    assert!(html.contains(">Período 2026 · hasta el 30 sep 2027</p>"));
}

#[test]
fn drawer_texts_name_the_period_and_the_carry_over() {
    assert_eq!(
        period_line(2026, end()),
        "Período 2026 · hasta el 30 sep 2027"
    );
    assert_eq!(carried_line(1, false), "1 del período anterior");
    assert_eq!(carried_line(6, false), "6 del período anterior");
    assert_eq!(carried_line(6, true), "6 de períodos anteriores");
    assert_eq!(
        rules(&vacation(14, 6, 17), 2026),
        "Descuenta de tu saldo del período 2026: 14 días más 6 que no usaste antes. \
         Usaste 3 días y tenés 1 día en trámite."
    );
    assert_eq!(
        rules(&vacation(15, 0, 12), 2026),
        "Descuenta de tu saldo del período 2026: 15 días. Usaste 3 días y tenés 1 día \
         en trámite."
    );
    assert_eq!(
        type_help(Some(&vacation(14, 4, 15)), 2026),
        "Se descuentan días corridos de tu saldo del período 2026."
    );
    assert_eq!(
        type_option(&vacation(14, 6, 17)),
        "Vacaciones · 17 días disponibles"
    );
}

#[test]
fn team_balances_show_the_same_breakdown() {
    let team = TeamBalances {
        period: 2026,
        period_end: end(),
        members: vec![MemberBalances {
            id: uuid::Uuid::new_v4(),
            name: "Rita Ríos".into(),
            email: "rita@nexo.test".into(),
            area: "Ventas".into(),
            balances: vec![vacation(14, 6, 17)],
        }],
        warning_rules: crate::leaves::warnings::WarningRules {
            advice: crate::leaves::policy::LeavePolicy::default().advice,
            today: chrono::NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            blocked: Vec::new(),
        },
        viewer_is_admin: false,
        viewer_legajo: None,
    };
    let html = Owner::new().with(move || view! { <TeamBalancesTable team/> }.into_view().to_html());
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(html.contains(">17 días</span>"), "{html}");
    assert!(html.contains("3 del período anterior</span>"), "{html}");
    assert!(
        html.contains("Saldos del período 2026 (hasta el 30 sep 2027) de tu equipo"),
        "{html}"
    );
    assert!(
        html.contains(">Período 2026 · hasta el 30 sep 2027</p>"),
        "{html}"
    );
}

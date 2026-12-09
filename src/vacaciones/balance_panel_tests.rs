//! The side panel of a balance card (S7 of
//! `odd/tasks/licencias-referencia.md`), rendered on the server: every
//! card is a button; the panel's "Detalle del saldo" by kind of type (with
//! a balance, without one, in hours), "Ver conformación del saldo" with
//! its tabs only when the projection exists, "Descripción de la política"
//! only with a text, and "Solicitar" always.

use chrono::NaiveDate;
use leptos::prelude::*;

use super::balance_panel::{BalancePanel, BalancePanels, PanelView};
use super::balances::BalanceCard;
use super::data::{LeaveBalance, MyBalances};
use crate::leaves::hours::{HoursBank, HoursMovement};
use crate::leaves::LeaveSummary;
use crate::test_support::{attr, nesting_violations, open_tags};

pub(super) fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// A day type: `remaining` days left when it deducts, 3 used, 1 pending.
pub(super) fn day_type(
    code: &str,
    name: &str,
    remaining: Option<i64>,
    text: Option<&str>,
) -> LeaveBalance {
    LeaveBalance {
        code: code.into(),
        name: name.into(),
        icon: "tree-palm".into(),
        archived: false,
        deducts_balance: remaining.is_some(),
        unit: "days".into(),
        used_minutes: 0,
        pending_minutes: 0,
        bank_minutes: None,
        cap: None,
        cap_blocks: false,
        base_days: 14,
        carried_days: 6,
        total_days: 20,
        remaining_days: remaining,
        carried_left_days: 0,
        carried_older: false,
        used_days: 3,
        pending_days: 1,
        policy_description: text.map(str::to_owned),
    }
}

/// The hours bank with 6 h left and 2 h used in the period.
fn bank_type() -> LeaveBalance {
    LeaveBalance {
        unit: "hours".into(),
        used_minutes: 120,
        bank_minutes: Some(360),
        cap: None,
        cap_blocks: false,
        icon: "clock".into(),
        ..day_type("bolsa_horas", "Bolsa de horas", None, Some("Horas extra."))
    }
}

fn bank() -> HoursBank {
    HoursBank {
        balance_minutes: 360,
        movements: vec![HoursMovement {
            on: date(2026, 11, 3),
            minutes: 480,
            reason: "Cierre de mes".into(),
        }],
    }
}

/// Period 2027 as the engine projects it: 14 new days, 11 carried.
pub(super) fn projected() -> LeaveSummary {
    LeaveSummary {
        period: 2027,
        period_end: date(2028, 9, 30),
        base_days: 14,
        carried_days: 11,
        total_days: 25,
        used_days: 2,
        pending_days: 0,
        remaining_days: 23,
        carried_left_days: 9,
        carried_older: false,
    }
}

/// The panel of `balance`, open on `initial`.
pub(super) fn panel(
    balance: LeaveBalance,
    projected: Option<LeaveSummary>,
    bank: Option<HoursBank>,
    initial: PanelView,
) -> String {
    Owner::new().with(move || {
        let open = RwSignal::new(Some(balance.code.clone()));
        let request = Callback::new(|_: String| {});
        view! {
            <BalancePanel
                balance
                period_start=Some(date(2026, 10, 1))
                period_end=date(2027, 9, 30)
                projected
                bank
                panel=open
                on_request=Some(request)
                initial
            />
        }
        .into_view()
        .to_html()
    })
}

/// The `<dd>` after the `<dt>` named `term`.
pub(super) fn field<'a>(html: &'a str, term: &str) -> Option<&'a str> {
    let at = html.find(&format!(">{term}</dt>"))?;
    let rest = &html[at..];
    let start = rest.find("<dd")?;
    let open = rest[start..].find('>')? + start + 1;
    let end = rest[open..].find("</dd>")? + open;
    Some(&rest[open..end])
}

/// The buttons whose content contains `text`.
fn button_named<'a>(html: &'a str, text: &str) -> Vec<&'a str> {
    open_tags(html, "<button")
        .into_iter()
        .filter(|tag| {
            let at = tag.as_ptr() as usize - html.as_ptr() as usize + tag.len();
            html[at..].split("</button>").next().unwrap().contains(text)
        })
        .collect()
}

#[test]
fn every_card_is_a_button_that_opens_its_panel() {
    let html = Owner::new().with(|| {
        let open = RwSignal::new(None::<String>);
        let balance = day_type("vacaciones", "Vacaciones", Some(9), None);
        view! { <ul><BalanceCard balance period=2026 period_end=date(2027, 9, 30) bank=None panel=open/></ul> }
            .into_view()
            .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let opener = open_tags(&html, r#"data-saldo="abrir""#);
    assert_eq!(opener.len(), 1, "{html}");
    assert!(opener[0].starts_with("<button"), "{}", opener[0]);
    assert_eq!(attr(opener[0], "type"), Some("button"));
    assert_eq!(attr(opener[0], "aria-haspopup"), Some("dialog"));
    assert_eq!(attr(opener[0], "aria-expanded"), Some("false"));
    assert_eq!(
        attr(opener[0], "aria-label"),
        Some("Ver detalle de Vacaciones")
    );
    // The card keeps its name, number and info button.
    assert!(html.contains(">Vacaciones</h3>"), "{html}");
    assert!(html.contains(">9</b>"), "{html}");
    assert_eq!(
        open_tags(&html, r#"aria-label="Reglas de Vacaciones""#).len(),
        1
    );
}

#[test]
fn a_type_with_balance_shows_used_available_and_its_actions() {
    let text = "Catorce días.";
    let html = panel(
        day_type("vacaciones", "Vacaciones", Some(9), Some(text)),
        Some(projected()),
        None,
        PanelView::Detail,
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert_eq!(open_tags(&html, r#"role="dialog""#).len(), 1, "{html}");
    assert!(html.contains(">Vacaciones</h2>"), "{html}");
    assert!(html.contains(">Detalle del saldo</h3>"), "{html}");
    assert_eq!(field(&html, "Tipo de solicitud"), Some("Vacaciones"));
    assert_eq!(field(&html, "Ciclo actual"), Some("1/10/2026 – 30/9/2027"));
    assert_eq!(field(&html, "Tiempo utilizado"), Some("3 días"));
    assert_eq!(field(&html, "Tiempo disponible"), Some("9 días"));
    assert_eq!(button_named(&html, "Ver conformación del saldo").len(), 1);
    assert_eq!(button_named(&html, "Solicitar").len(), 1);
    assert_eq!(button_named(&html, "Descripción de la política").len(), 1);
    assert!(!html.contains(text), "the text waits for its view");
}

#[test]
fn a_type_without_balance_shows_only_what_was_used() {
    let html = panel(
        day_type("enfermedad", "Licencia por Enfermedad", None, None),
        Some(projected()),
        None,
        PanelView::Detail,
    );
    assert_eq!(field(&html, "Tiempo utilizado"), Some("3 días"));
    assert_eq!(field(&html, "Tiempo disponible"), None, "{html}");
    assert_eq!(field(&html, "Ciclo actual"), Some("1/10/2026 – 30/9/2027"));
    assert_eq!(button_named(&html, "Ver conformación del saldo").len(), 1);
    assert_eq!(button_named(&html, "Solicitar").len(), 1);
    assert!(
        button_named(&html, "Descripción de la política").is_empty(),
        "{html}"
    );
    // A blank text is no text.
    let html = panel(
        day_type("enfermedad", "Licencia por Enfermedad", None, Some("  ")),
        None,
        None,
        PanelView::Detail,
    );
    assert!(
        button_named(&html, "Descripción de la política").is_empty(),
        "{html}"
    );
}

#[test]
fn the_hours_bank_shows_hours_and_its_movements_instead_of_the_composition() {
    let html = panel(bank_type(), None, Some(bank()), PanelView::Detail);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert_eq!(field(&html, "Tiempo utilizado"), Some("2 h"));
    assert_eq!(field(&html, "Tiempo disponible"), Some("6 h"));
    assert!(button_named(&html, "Ver conformación del saldo").is_empty());
    assert!(html.contains("Últimos movimientos"), "{html}");
    assert!(
        html.contains("Cierre de mes") && html.contains("8 h"),
        "{html}"
    );
    assert_eq!(button_named(&html, "Solicitar").len(), 1);
    assert_eq!(button_named(&html, "Descripción de la política").len(), 1);
}

#[test]
fn the_composition_of_a_balance_has_the_current_and_projected_cycles() {
    let html = panel(
        day_type("vacaciones", "Vacaciones", Some(9), None),
        Some(projected()),
        None,
        PanelView::Composition,
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert_eq!(button_named(&html, "Volver").len(), 1, "{html}");
    let tabs = open_tags(&html, r#"role="tab""#);
    assert_eq!(tabs.len(), 2, "{html}");
    assert_eq!(attr(tabs[0], "aria-selected"), Some("true"));
    assert!(html.contains(">Saldo actual</button>") && html.contains(">Saldo proyectado</button>"));
    // Current: 14 + 6, 11 consumed (the shared balance), 9 left.
    assert_eq!(field(&html, "Ciclo"), Some("1/10/2026 – 30/9/2027"));
    assert!(html.contains(">Activo</span>"), "{html}");
    assert_eq!(field(&html, "Saldo inicial"), Some("14 días"));
    assert_eq!(field(&html, "Días de ciclos anteriores"), Some("6 días"));
    assert_eq!(field(&html, "En solicitudes pendientes"), Some("1 día"));
    assert_eq!(field(&html, "Saldo final"), Some("9 días"));
    assert!(html.contains("Consumidos: 11 de 20 días"), "{html}");
    // Projected: the next cycle with what the engine computed.
    assert_eq!(field(&html, "Próximo ciclo"), Some("1/10/2027 – 30/9/2028"));
    assert_eq!(field(&html, "Disponible proyectado"), Some("23 días"));
    assert_eq!(field(&html, "Acreditación"), Some("14 días"));
    assert_eq!(field(&html, "Remanente esperado"), Some("11 días"));
    assert_eq!(field(&html, "Tiempo solicitado"), Some("2 días"));
    let panels = open_tags(&html, r#"role="tabpanel""#);
    assert_eq!(panels.len(), 2);
    assert!(panels[1].contains("hidden"), "{}", panels[1]);
    assert_eq!(button_named(&html, "Solicitar").len(), 1);
}

#[test]
fn no_projection_means_no_projected_tab() {
    for (balance, projected) in [
        (day_type("vacaciones", "Vacaciones", Some(9), None), None),
        (
            day_type("enfermedad", "Licencia por Enfermedad", None, None),
            Some(projected()),
        ),
    ] {
        let html = panel(balance, projected, None, PanelView::Composition);
        assert!(open_tags(&html, r#"role="tab""#).is_empty(), "{html}");
        assert!(!html.contains("Saldo proyectado"), "{html}");
        assert_eq!(field(&html, "Ciclo"), Some("1/10/2026 – 30/9/2027"));
    }
    let html = panel(
        day_type("enfermedad", "Licencia por Enfermedad", None, None),
        None,
        None,
        PanelView::Composition,
    );
    assert!(html.contains("Consumidos: 3 días"), "{html}");
    assert!(!html.contains("Saldo final"), "{html}");
}

#[test]
fn the_policy_view_shows_the_text_escaped_with_its_line_breaks() {
    let text = "Dos días.\n<b>Ley</b> art. 158.";
    let html = panel(
        day_type("paternidad", "Licencia por Paternidad", None, Some(text)),
        None,
        None,
        PanelView::Policy,
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert_eq!(button_named(&html, "Volver").len(), 1, "{html}");
    assert!(html.contains(">Descripción de la política</h3>"), "{html}");
    let body = open_tags(&html, r#"data-panel="politica""#);
    assert_eq!(body.len(), 1, "{html}");
    assert!(body[0].contains("whitespace-pre-line"), "{}", body[0]);
    assert!(
        html.contains("Dos días.\n&lt;b&gt;Ley&lt;/b&gt; art. 158."),
        "{html}"
    );
    assert!(button_named(&html, "Descripción de la política").is_empty());
    assert_eq!(button_named(&html, "Solicitar").len(), 1);
}

#[test]
fn only_the_panel_the_page_chose_is_open() {
    let html = Owner::new().with(|| {
        let data = MyBalances {
            period: 2026,
            period_end: date(2027, 9, 30),
            period_start: Some(date(2026, 10, 1)),
            projected: Some(projected()),
            balances: vec![
                day_type("vacaciones", "Vacaciones", Some(9), Some("Texto.")),
                LeaveBalance {
                    archived: true,
                    ..day_type("enfermedad", "Licencia por Enfermedad", None, None)
                },
            ],
            warning_rules: crate::leaves::warnings::WarningRules {
                advice: crate::leaves::policy::LeavePolicy::default().advice,
                today: date(2026, 10, 1),
                blocked: Vec::new(),
            },
            approver: None,
            hours_bank: None,
        };
        let panel = RwSignal::new(Some("enfermedad".to_owned()));
        let request = Some(Callback::new(|_: String| {}));
        view! { <BalancePanels data panel request/> }
            .into_view()
            .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let dialogs = open_tags(&html, r#"role="dialog""#);
    assert_eq!(dialogs.len(), 1, "only the chosen panel: {html}");
    assert_eq!(attr(dialogs[0], "id"), Some("saldo-panel-enfermedad"));
    assert!(html.contains(">Licencia por Enfermedad</h2>"), "{html}");
    // An archived type cannot be requested: "Solicitar" is there, disabled.
    let request = button_named(&html, "Solicitar");
    assert_eq!(request.len(), 1, "{html}");
    assert!(request[0].contains("disabled"), "{}", request[0]);
}

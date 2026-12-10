//! What a capped type shows (S4 of `odd/tasks/licencias-referencia.md`):
//! its card, its side panel ("Tiempo disponible" and "Consumidos: N de M"
//! from the cap, never from the vacation balance) and its line in the
//! request drawer.

use leptos::prelude::*;

use super::balance_panel::PanelView;
use super::balance_panel_tests::{date, day_type, field, panel, projected};
use super::balances::BalanceCard;
use super::data::LeaveBalance;
use super::format::{request_summary, rules, type_help, type_option};

/// Días de estudio: 9 per cycle, 2 approved, 3 pending, 4 left. The
/// vacation numbers (14 + 6) travel too and must not show.
fn study() -> LeaveBalance {
    LeaveBalance {
        cap: Some(9),
        cap_blocks: true,
        used_days: 2,
        pending_days: 3,
        remaining_days: Some(4),
        deducts_balance: false,
        ..day_type("estudio", "Días de estudio", None, None)
    }
}

/// Trámites: 8 h per cycle, 2 h approved, 1 h pending.
fn errands() -> LeaveBalance {
    LeaveBalance {
        unit: "hours".into(),
        cap: Some(8),
        used_minutes: 120,
        pending_minutes: 60,
        ..day_type("tramites", "Trámites", None, None)
    }
}

fn card(balance: LeaveBalance) -> String {
    Owner::new().with(move || {
        let open = RwSignal::new(None::<String>);
        view! { <ul><BalanceCard balance period=2026 period_end=date(2027, 9, 30) bank=None panel=open/></ul> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_panel_of_a_capped_type_counts_its_own_cap() {
    let html = panel(study(), Some(projected()), None, PanelView::Detail);
    assert_eq!(field(&html, "Tiempo utilizado"), Some("2 días"));
    assert_eq!(field(&html, "Tiempo disponible"), Some("4 días"));

    let html = panel(study(), Some(projected()), None, PanelView::Composition);
    assert!(html.contains("Consumidos: 2 de 9 días"), "{html}");
    assert_eq!(field(&html, "Tope del ciclo"), Some("9 días"));
    assert_eq!(field(&html, "En solicitudes pendientes"), Some("3 días"));
    assert_eq!(field(&html, "Saldo final"), Some("4 días"));
    for vacation in [
        "Saldo inicial",
        "Días de ciclos anteriores",
        "Saldo proyectado",
    ] {
        assert!(!html.contains(vacation), "{vacation}: {html}");
    }
}

#[test]
fn a_capped_hours_type_shows_the_hours_left() {
    let html = panel(errands(), None, None, PanelView::Detail);
    assert_eq!(field(&html, "Tiempo utilizado"), Some("2 h"));
    assert_eq!(field(&html, "Tiempo disponible"), Some("5 h"));
    let html = panel(errands(), None, None, PanelView::Composition);
    assert!(html.contains("Consumidos: 2 h de 8 h"), "{html}");

    let html = card(errands());
    assert!(html.contains(">5 h</b>"), "{html}");
    assert!(html.contains(">Disponible</p>"), "{html}");
    assert_eq!(type_option(&errands()), "Trámites · 5 h disponibles");
}

#[test]
fn the_card_and_the_drawer_speak_of_the_cap() {
    let html = card(study());
    assert!(html.contains(">4</b>"), "{html}");
    assert!(html.contains(">Disponible</p>"), "{html}");
    assert_eq!(
        rules(&study(), 2026),
        "Tope de 9 días por ciclo. En el período 2026 usaste 2 días y tenés 3 días en trámite."
    );
    assert_eq!(
        type_option(&study()),
        "Días de estudio · 4 días disponibles"
    );
    assert_eq!(
        type_help(Some(&study()), 2026),
        "No descuenta de tu saldo anual: tiene su propio tope de 9 días por ciclo."
    );

    let within = request_summary(Some(&study()), "2026-12-01", "2026-12-03").unwrap();
    assert!(!within.over);
    assert!(
        within.detail.starts_with("El saldo restante será de 1 día"),
        "{}",
        within.detail
    );
    let over = request_summary(Some(&study()), "2026-12-01", "2026-12-05").unwrap();
    assert!(over.over);
    assert!(
        over.detail
            .starts_with("Supera el tope de Días de estudio: te quedan 4 días"),
        "{}",
        over.detail
    );
}

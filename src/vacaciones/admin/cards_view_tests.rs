//! The admin controls of S4 and S5 of `odd/tasks/licencias-referencia.md`,
//! rendered on the server: each type card has a real "Activa" switch and
//! move up / move down buttons (disabled at the ends of its group), a
//! turned-off type is marked "Desactivada" (S8), and the editor has the cap's level and
//! amount (not for Vacaciones nor the hours bank).

use leptos::prelude::*;
use uuid::Uuid;

use super::super::tests::has_flag;
use super::editor::{EditorState, LeaveTypeEditor};
use super::page::{CatalogState, TypeGrid};
use super::types::AdminLeaveType;
use crate::test_support::{attr, nesting_violations, open_tags};

fn kind(code: &str, name: &str, visible: bool, archived: bool) -> AdminLeaveType {
    AdminLeaveType {
        id: Uuid::new_v4(),
        name: name.into(),
        icon: "calendar-days".into(),
        unit: "days".into(),
        deducts_balance: false,
        archived,
        requests: 0,
        approved_requests: 0,
        policy_description: None,
        code: code.into(),
        visible,
        cap_level: "off".into(),
        cap_amount: None,
        no_effect: false,
    }
}

fn grid(types: Vec<AdminLeaveType>) -> String {
    Owner::new().with(move || {
        let state = CatalogState::new();
        view! { <TypeGrid types state/> }.into_view().to_html()
    })
}

/// The `<button>` tag of the card `name` whose aria-label is `label`.
fn control<'a>(html: &'a str, label: &str) -> &'a str {
    open_tags(html, "<button")
        .into_iter()
        .find(|tag| attr(tag, "aria-label") == Some(label))
        .unwrap_or_else(|| panic!("{label}: {html}"))
}

#[test]
fn every_card_has_a_switch_and_its_move_buttons() {
    let html = grid(vec![
        kind("estudio", "Días de estudio", true, false),
        kind("maternidad", "Licencia por maternidad", false, false),
        kind("vacaciones", "Vacaciones", true, false),
        kind("permiso", "Permiso especial", true, true),
    ]);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());

    let switches = open_tags(&html, r#"role="switch""#);
    assert_eq!(switches.len(), 4, "{html}");
    let shown = control(&html, "Días de estudio activa");
    assert_eq!(attr(shown, "aria-checked"), Some("true"), "{shown}");
    let hidden = control(&html, "Licencia por maternidad activa");
    assert_eq!(attr(hidden, "aria-checked"), Some("false"), "{hidden}");

    // "Desactivada" only on the one turned off; "Archivado" stays its own
    // mark.
    assert_eq!(html.matches(">Desactivada<").count(), 1, "{html}");
    assert_eq!(html.matches(">Archivado<").count(), 1, "{html}");

    // Moving: the first active cannot go up, the last active cannot go
    // down, and the only archived one moves nowhere.
    let disabled = |label: &str| has_flag(control(&html, label), "disabled");
    assert!(disabled("Subir Días de estudio"));
    assert!(!disabled("Bajar Días de estudio"));
    assert!(!disabled("Subir Licencia por maternidad"));
    assert!(!disabled("Bajar Licencia por maternidad"));
    assert!(!disabled("Subir Vacaciones"));
    assert!(disabled("Bajar Vacaciones"));
    assert!(disabled("Subir Permiso especial") && disabled("Bajar Permiso especial"));
    for tag in open_tags(&html, r#"data-licencias="mover""#) {
        assert_eq!(attr(tag, "type"), Some("button"), "{tag}");
    }
}

fn editor(kind: AdminLeaveType) -> String {
    Owner::new().with(move || {
        let state = EditorState::new();
        state.open_edit(kind);
        let refresh = RwSignal::new(0);
        view! { <LeaveTypeEditor state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_editor_sets_the_cap_but_not_for_vacations_or_the_bank() {
    let mut study = kind("estudio", "Días de estudio", true, false);
    study.cap_level = "block".into();
    study.cap_amount = Some(9);
    let html = editor(study);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let level = open_tags(&html, r#"id="licencia-tope""#);
    assert_eq!(level.len(), 1, "{html}");
    for label in ["No aplica", "Avisa", "Impide pedir"] {
        assert!(
            html.contains(&format!(">{label}</option>")),
            "{label}: {html}"
        );
    }
    let amount = open_tags(&html, r#"id="licencia-tope-cantidad""#);
    assert_eq!(amount.len(), 1, "{html}");
    assert_eq!(attr(amount[0], "value"), Some("9"), "{}", amount[0]);
    // Capped: the balance switch is off and cannot be turned on.
    let deducts = open_tags(&html, r#"id="licencia-descuenta""#)[0];
    assert!(has_flag(deducts, "disabled"), "{deducts}");
    assert_eq!(attr(deducts, "aria-checked"), Some("false"));

    // Uncapped: no amount field, the switch works.
    let html = editor(kind("enfermedad", "Licencia por Enfermedad", true, false));
    assert!(open_tags(&html, r#"id="licencia-tope-cantidad""#).is_empty());
    assert!(!has_flag(
        open_tags(&html, r#"id="licencia-descuenta""#)[0],
        "disabled"
    ));

    for (code, name) in [
        ("vacaciones", "Vacaciones"),
        ("bolsa_horas", "Bolsa de horas"),
    ] {
        let html = editor(kind(code, name, true, false));
        assert!(
            open_tags(&html, r#"id="licencia-tope""#).is_empty(),
            "{code}"
        );
    }
}

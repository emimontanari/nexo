//! The admin page's pieces rendered on their own: the card grid and its
//! menus (S1, S3), the empty state, the editor drawer with its icon
//! picker and the S5 warning (S2, S5), and the inline delete
//! confirmation.

use leptos::prelude::*;
use uuid::Uuid;

use super::editor::{EditorState, LeaveTypeEditor};
use super::icons::LEAVE_ICONS;
use super::page::{menu_items, CatalogState, TypeGrid};
use super::types::{balance_warning, AdminLeaveType};
use crate::test_support::{attr, has_class, nesting_violations, open_tags};

fn kind(name: &str, icon: &str, deducts: bool, archived: bool, requests: i64) -> AdminLeaveType {
    AdminLeaveType {
        unit: String::new(),
        id: Uuid::new_v4(),
        name: name.into(),
        icon: icon.into(),
        deducts_balance: deducts,
        archived,
        requests,
        approved_requests: requests / 2,
        policy_description: None,
        code: String::new(),
        visible: true,
        cap_level: "off".into(),
        cap_amount: None,
        no_effect: false,
    }
}

fn grid(types: Vec<AdminLeaveType>, pending_delete: Option<usize>) -> String {
    Owner::new().with(move || {
        let state = CatalogState::new();
        if let Some(at) = pending_delete {
            state.confirm_delete.set(Some(types[at].id));
        }
        view! { <TypeGrid types state/> }.into_view().to_html()
    })
}

/// The open editor: new (`None`) or editing `editing`, with the balance
/// rule set to `deducts`.
fn editor(editing: Option<AdminLeaveType>, name: &str, deducts: bool) -> String {
    let name = name.to_owned();
    Owner::new().with(move || {
        let state = EditorState::new();
        match editing {
            Some(kind) => state.open_edit(kind),
            None => state.open_new(),
        }
        state.name.set(name);
        state.deducts.set(deducts);
        let refresh = RwSignal::new(0);
        view! { <LeaveTypeEditor state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn cards_show_icon_name_rule_usage_and_archived_state() {
    let html = grid(
        vec![
            kind("Vacaciones", "tree-palm", true, false, 12),
            kind("Mudanza", "house", false, false, 1),
            kind("Enfermedad", "stethoscope", false, true, 0),
        ],
        None,
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let list = open_tags(&html, r#"data-licencias="grilla""#)[0];
    for class in ["grid", "sm:grid-cols-2", "lg:grid-cols-4"] {
        assert!(has_class(list, class), "{class}: {list}");
    }
    let cards = open_tags(&html, "data-leave-type=");
    assert_eq!(cards.len(), 3);
    let card = |name: &str| {
        let start = html.find(&format!(r#"data-leave-type="{name}""#)).unwrap();
        let end = html[start..].find("</li>").unwrap() + start;
        &html[start..end]
    };
    let vacation = card("Vacaciones");
    assert!(vacation.contains(r#"data-icon="tree-palm""#), "{vacation}");
    assert!(vacation.contains(">Vacaciones</h3>"), "{vacation}");
    assert!(vacation.contains(">Descuenta saldo</p>"), "{vacation}");
    assert!(vacation.contains(">12 solicitudes</p>"), "{vacation}");
    assert!(
        vacation.contains(r#"aria-label="Acciones de Vacaciones""#),
        "{vacation}"
    );
    assert!(!vacation.contains("Archivado"), "{vacation}");
    let moving = card("Mudanza");
    assert!(moving.contains(">No descuenta saldo</p>"), "{moving}");
    assert!(moving.contains(">1 solicitud</p>"), "{moving}");

    let illness = card("Enfermedad");
    assert!(illness.contains(">Archivado</span>"), "{illness}");
    assert!(illness.contains(r#"data-icon="stethoscope""#), "{illness}");
    for (tag, archived) in cards.iter().zip([false, false, true]) {
        assert_eq!(has_class(tag, "opacity-70"), archived, "dimmed: {tag}");
        assert_eq!(
            attr(tag, "data-archived"),
            Some(if archived { "true" } else { "false" })
        );
    }
}

#[test]
fn cards_of_capped_types_say_their_cap() {
    let capped = |name: &str, unit: &str, deducts: bool, level: &str, amount: i64| {
        let mut kind = kind(name, "house", deducts, false, 0);
        kind.unit = unit.into();
        kind.cap_level = level.into();
        kind.cap_amount = Some(amount);
        kind
    };
    let html = grid(
        vec![
            capped("Estudio", "days", false, "warn", 1),
            capped("Examen", "days", false, "block", 9),
            capped("Horas", "hours", false, "warn", 8),
            capped("Cumple", "days", true, "warn", 1),
            capped("Apagado", "days", false, "off", 3),
        ],
        None,
    );
    let card = |name: &str| {
        let start = html.find(&format!(r#"data-leave-type="{name}""#)).unwrap();
        let end = html[start..].find("</li>").unwrap() + start;
        html[start..end].to_owned()
    };
    for (name, rule) in [
        ("Estudio", "Tope propio: 1 día por ciclo"),
        ("Examen", "Tope propio: 9 días por ciclo"),
        ("Horas", "Tope propio: 8 h por ciclo"),
        ("Cumple", "Descuenta saldo · Tope propio: 1 día por ciclo"),
        ("Apagado", "No descuenta saldo"),
    ] {
        let card = card(name);
        assert!(card.contains(&format!(">{rule}</p>")), "{name}: {card}");
    }
    assert!(!card("Estudio").contains("No descuenta saldo"));
}

#[test]
fn menus_follow_the_state_of_each_type() {
    let keys = |kind: &AdminLeaveType, last: bool| -> Vec<(String, String, bool, bool)> {
        menu_items(kind, last)
            .into_iter()
            .map(|item| (item.key, item.label, item.danger, item.disabled))
            .collect()
    };
    let item = |key: &str, label: &str, danger: bool, disabled: bool| {
        (key.to_string(), label.to_string(), danger, disabled)
    };
    let edit = item("editar", "Editar", false, false);
    // Used: archive, never delete.
    assert_eq!(
        keys(&kind("Vacaciones", "tree-palm", true, false, 4), false),
        [edit.clone(), item("archivar", "Archivar", false, false)]
    );
    // Unused: archive or delete.
    assert_eq!(
        keys(&kind("Mudanza", "house", false, false, 0), false),
        [
            edit.clone(),
            item("archivar", "Archivar", false, false),
            item("eliminar", "Eliminar", true, false),
        ]
    );
    // Archived: reactivate (and delete when unused).
    assert_eq!(
        keys(&kind("Viejo", "clock", false, true, 0), false),
        [
            edit.clone(),
            item("reactivar", "Reactivar", false, false),
            item("eliminar", "Eliminar", true, false),
        ]
    );
    assert_eq!(
        keys(&kind("Viejo", "clock", false, true, 2), true),
        [edit.clone(), item("reactivar", "Reactivar", false, false)]
    );
    // The last active type cannot be archived or deleted.
    assert_eq!(
        keys(&kind("Único", "house", false, false, 0), true),
        [
            edit,
            item("archivar", "Archivar", false, true),
            item("eliminar", "Eliminar", true, true),
        ]
    );
}

#[test]
fn no_types_shows_the_empty_state() {
    let html = grid(Vec::new(), None);
    assert!(!html.contains(r#"data-licencias="grilla""#), "{html}");
    assert!(html.contains("Todavía no hay tipos de licencia"), "{html}");
}

#[test]
fn delete_asks_for_confirmation_inside_the_card() {
    let html = grid(
        vec![
            kind("Vacaciones", "tree-palm", true, false, 3),
            kind("Mudanza", "house", false, false, 0),
        ],
        Some(1),
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let confirm = open_tags(&html, r#"data-licencias="confirmar-eliminar""#);
    assert_eq!(confirm.len(), 1, "{html}");
    let at = html.find(confirm[0]).unwrap();
    assert!(
        html[..at].contains(r#"data-leave-type="Mudanza""#),
        "inside its card"
    );
    let rest = &html[at..];
    assert!(rest.contains("¿Eliminar este tipo de licencia?"), "{rest}");
    assert!(rest.contains("Volver"), "{rest}");
    assert!(rest.contains("Sí, eliminar"), "{rest}");
}

#[test]
fn the_new_type_drawer_has_name_icon_picker_and_balance_switch() {
    let html = editor(None, "", false);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(html.contains(">Nuevo tipo de licencia</h2>"), "{html}");
    let name = open_tags(&html, r#"id="licencia-nombre""#)[0];
    assert_eq!(attr(name, "maxlength"), Some("60"), "{name}");
    assert!(name.contains("required"), "{name}");

    let group = open_tags(&html, r#"data-licencias="iconos""#)[0];
    assert!(group.starts_with("<fieldset"), "{group}");
    assert!(html.contains(">Ícono</legend>"), "{html}");
    let radios = open_tags(&html, r#"name="licencia-icono""#);
    assert_eq!(radios.len(), LEAVE_ICONS.len());
    for (radio, (slug, _, label)) in radios.iter().zip(LEAVE_ICONS) {
        assert_eq!(attr(radio, "type"), Some("radio"), "{radio}");
        assert_eq!(attr(radio, "value"), Some(*slug), "{radio}");
        assert!(html.contains(&format!(">{label}</span>")), "{label}");
    }
    let checked: Vec<_> = radios.iter().filter(|r| r.contains(" checked")).collect();
    assert_eq!(checked.len(), 1, "{checked:?}");
    assert_eq!(attr(checked[0], "value"), Some("calendar-days"));

    let switch = open_tags(&html, r#"role="switch""#)[0];
    assert_eq!(attr(switch, "aria-checked"), Some("false"));
    assert!(
        html.contains(">Descuenta del saldo anual</label>"),
        "{html}"
    );
    assert!(
        html.contains("Los días aprobados de este tipo se restan del saldo anual de la persona."),
        "{html}"
    );
    assert!(!html.contains(r#"data-licencias="aviso-saldo""#), "{html}");
    let submit = open_tags(&html, r#"type="submit""#)[0];
    assert!(
        submit.contains(" disabled"),
        "an empty name cannot be saved: {submit}"
    );
}

#[test]
fn changing_the_rule_of_a_type_with_approved_requests_warns_first() {
    let mut used = kind("Permiso especial", "briefcase", false, false, 6);
    used.approved_requests = 3;
    let html = editor(Some(used.clone()), "Permiso especial", true);
    assert!(html.contains(">Editar tipo de licencia</h2>"), "{html}");
    let checked = open_tags(&html, r#"value="briefcase""#)[0];
    assert!(checked.contains(" checked"), "{checked}");
    let warning = open_tags(&html, r#"data-licencias="aviso-saldo""#);
    assert_eq!(warning.len(), 1, "{html}");
    assert!(html.contains(&balance_warning(3)), "{html}");
    let submit = open_tags(&html, r#"type="submit""#)[0];
    assert!(!submit.contains(" disabled"), "{submit}");

    // Same rule, or no approved requests: no warning.
    let html = editor(Some(used.clone()), "Permiso especial", false);
    assert!(!html.contains(r#"data-licencias="aviso-saldo""#), "{html}");
    used.approved_requests = 0;
    let html = editor(Some(used), "Permiso especial", true);
    assert!(!html.contains(r#"data-licencias="aviso-saldo""#), "{html}");
}

#[test]
fn the_hours_bank_card_says_it_has_no_effect_while_the_bank_is_off() {
    let bank = |no_effect: bool| {
        let mut bank = kind("Bolsa de horas", "clock", false, false, 0);
        bank.code = crate::leaves::hours::BANK_CODE.into();
        bank.unit = "hours".into();
        bank.no_effect = no_effect;
        bank
    };
    let html = grid(
        vec![kind("Vacaciones", "tree-palm", true, false, 0), bank(true)],
        None,
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let card = |html: &str, name: &str| {
        let start = html.find(&format!(r#"data-leave-type="{name}""#)).unwrap();
        let end = html[start..].find("</li>").unwrap() + start;
        html[start..end].to_owned()
    };
    let off = card(&html, "Bolsa de horas");
    assert!(off.contains(">Sin efecto<"), "{off}");
    let note = super::super::tests::region(&off, r#"data-tipos="bolsa-apagada""#);
    let text: String = note
        .split('<')
        .filter_map(|part| part.split_once('>').map(|(_, text)| text))
        .collect();
    assert_eq!(
        text, "La bolsa de horas está apagada en Políticas",
        "{note}"
    );
    let links = open_tags(note, "<a");
    assert_eq!(links.len(), 1, "{note}");
    assert_eq!(
        attr(links[0], "href"),
        Some("/admin/vacaciones?tab=politicas")
    );
    // Its switch still says what RR.HH. chose, and works.
    let switch = open_tags(&off, r#"role="switch""#);
    assert_eq!(attr(switch[0], "aria-checked"), Some("true"));
    let vacation = card(&html, "Vacaciones");
    assert!(!vacation.contains("Sin efecto"), "{vacation}");
    assert!(!vacation.contains("bolsa-apagada"), "{vacation}");

    // With the bank on it reads as any other type.
    let on = grid(vec![bank(false)], None);
    assert!(!on.contains("Sin efecto"), "{on}");
    assert!(!on.contains("tab=politicas"), "{on}");
}

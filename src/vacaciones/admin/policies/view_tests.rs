//! The "Políticas" cards rendered on their own (S1–S5): the four
//! sections with their help, what rules today and the pending change, the
//! level selects and numbers of each request rule, the zone list and the
//! history rows.

use leptos::prelude::*;

use super::page::{PolicySections, PolicyState};
use super::types::{
    BalanceValues, ChangeEntry, PolicyPage, MIN_STRETCH_HELP, MIN_STRETCH_INVALID, NOTICE_HELP,
    NOTICE_INVALID,
};
use crate::leaves::hours::CompanyHoursMovement;
use crate::leaves::rules::{RequestRules, MIN_STRETCH_MAX, NOTICE_MAX};
use crate::test_support::{attr, nesting_violations, open_tags};
use crate::vacaciones::admin::policies::approvers::TargetOption;

fn values(carry: &str, first: &str) -> BalanceValues {
    BalanceValues {
        carry_over: carry.into(),
        first_year: first.into(),
    }
}

fn page(pending: Option<BalanceValues>, history: Vec<ChangeEntry>) -> PolicyPage {
    PolicyPage {
        hours_bank: false,
        hours_movements: Vec::new(),
        current_period: 2026,
        balance_now: values("all", "proportional"),
        carry_over_since: None,
        first_year_since: None,
        pending,
        rules: RequestRules::default().into(),
        time_zone: "America/Argentina/Buenos_Aires".into(),
        zones: vec![
            "America/Argentina/Buenos_Aires".into(),
            "America/Bogota".into(),
            "Europe/Madrid".into(),
        ],
        history,
        quotas: Vec::new(),
        blocked: Vec::new(),
        holidays: Default::default(),
        approver_rules: Vec::new(),
        substitutes: Vec::new(),
        people: Vec::new(),
        areas: Vec::new(),
        approvers: Vec::new(),
    }
}

#[test]
fn the_hours_bank_card_has_its_switch_form_and_movements() {
    let mut page = page(None, Vec::new());
    page.hours_bank = true;
    page.people = vec![TargetOption {
        id: uuid::Uuid::new_v4(),
        name: "Ana Prueba".into(),
    }];
    page.hours_movements = vec![CompanyHoursMovement {
        on: chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        person: "Ana Prueba".into(),
        minutes: 90,
        reason: "Horas extra".into(),
    }];
    let html = render(page);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let card = section(&html, r#"data-politicas="bolsa-horas""#);
    assert!(card.contains(">Bolsa de horas</h3>"), "{card}");
    let switch = open_tags(card, r#"role="switch""#)[0];
    assert_eq!(attr(switch, "aria-checked"), Some("true"), "{switch}");
    assert!(switch.contains("politicas-bolsa-horas-switch"), "{switch}");
    assert!(card.contains(r#"id="politicas-horas-persona""#), "{card}");
    assert!(card.contains(r#"id="politicas-horas-cantidad""#), "{card}");
    assert!(card.contains(r#"id="politicas-horas-motivo""#), "{card}");
    assert!(card.contains("Ana Prueba"), "{card}");
    assert!(card.contains("1,5 h"), "{card}");
    assert!(card.contains("Horas extra"), "{card}");
}

fn render(page: PolicyPage) -> String {
    Owner::new().with(move || {
        let state = PolicyState::new();
        view! { <PolicySections page state/> }.into_view().to_html()
    })
}

/// The element of the first tag with `marker`, up to its `</section>`.
fn section<'a>(html: &'a str, marker: &str) -> &'a str {
    let start = html
        .find(marker)
        .unwrap_or_else(|| panic!("{marker}: {html}"));
    let end = html[start..].find("</section>").unwrap() + start;
    &html[start..end]
}

/// The text of every `<p>` with `marker` inside `html`; each must be a
/// single sentence (one text node, no child element), so a screen reader
/// reads it at once.
fn lines(html: &str, marker: &str) -> Vec<String> {
    html.match_indices(marker)
        .map(|(at, _)| {
            let open = at + html[at..].find('>').unwrap() + 1;
            let text = &html[open..open + html[open..].find("</p>").unwrap()];
            assert!(!text.contains('<'), "{marker} is not one sentence: {text}");
            text.to_owned()
        })
        .collect()
}

/// The block of one balance rule (`arrastre`, `primer-anio`).
fn rule_block<'a>(balance: &'a str, key: &str) -> &'a str {
    let marker = format!(r#"data-saldo="{key}""#);
    let start = balance
        .find(&marker)
        .unwrap_or_else(|| panic!("{key}: {balance}"));
    let end = balance[start..].find("</select>").unwrap() + start;
    &balance[start..end]
}

#[test]
fn the_four_sections_with_their_help() {
    let html = render(page(None, Vec::new()));
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    for (marker, title) in [
        (r#"data-politicas="saldo""#, ">Saldo</h3>"),
        (r#"data-politicas="reglas""#, ">Reglas al pedir</h3>"),
        (r#"data-politicas="zona""#, ">Zona horaria</h3>"),
        (
            r#"data-politicas="historial-cambios""#,
            ">Historial de cambios</h3>",
        ),
    ] {
        assert!(section(&html, marker).contains(title), "{title}");
    }
    let balance = section(&html, r#"data-politicas="saldo""#);
    assert!(
        balance.contains("rige desde el próximo período (2027)"),
        "{balance}"
    );
    // Without stored rows, both values are the law's.
    assert_eq!(
        lines(balance, r#"data-politicas="rige""#),
        [
            "Hoy rige: Todos los días sin usar (valor de la ley).",
            "Hoy rige: Proporcional, como dice la ley (valor de la ley).",
        ]
    );
    assert!(
        !balance.contains(r#"data-politicas="pendiente""#),
        "{balance}"
    );
    assert!(
        !balance.contains("Cancelar el cambio pendiente"),
        "{balance}"
    );
    assert!(
        balance.contains(">Arrastre desde el período 2027"),
        "{balance}"
    );
    // Nothing changed yet: one save per section, disabled until a change
    // (the zone has none: it is changed in Ajustes).
    let saves: Vec<_> = open_tags(&html, r#"type="submit""#);
    assert_eq!(saves.len(), 3, "the hours card's extra-hours form too");
    // The two section saves start disabled; the hours card's extra-hours
    // form has its own submit, enabled until it is sent.
    assert_eq!(
        saves.iter().filter(|tag| tag.contains(" disabled")).count(),
        2,
        "{saves:?}"
    );
    assert_eq!(
        saves
            .iter()
            .filter(|tag| !tag.contains(" disabled"))
            .count(),
        1,
        "{saves:?}"
    );
    assert_eq!(html.matches(">Guardar cambios").count(), 2);
    assert!(html.contains("Todavía no hay cambios"), "{html}");
}

#[test]
fn a_pending_change_says_from_which_period_it_rules() {
    let html = render(page(Some(values("third", "proportional")), Vec::new()));
    let balance = section(&html, r#"data-politicas="saldo""#);
    // Only the carry-over changes: one pending line, in its block, with
    // its value; the first year shows none.
    assert_eq!(
        lines(
            rule_block(balance, "arrastre"),
            r#"data-politicas="pendiente""#
        ),
        ["Desde el período 2027: Hasta un tercio de los días del período anterior."]
    );
    assert_eq!(
        lines(
            rule_block(balance, "primer-anio"),
            r#"data-politicas="pendiente""#
        ),
        Vec::<String>::new()
    );
    assert_eq!(lines(balance, r#"data-politicas="pendiente""#).len(), 1);
    assert!(
        balance.contains("Cancelar el cambio pendiente"),
        "{balance}"
    );
    // The select starts at the pending value.
    let third = open_tags(balance, r#"value="third""#)[0];
    assert!(third.contains(" selected"), "{third}");
}

#[test]
fn a_pending_first_year_change_shows_only_its_own_line() {
    let html = render(page(Some(values("all", "full")), Vec::new()));
    let balance = section(&html, r#"data-politicas="saldo""#);
    assert_eq!(
        lines(
            rule_block(balance, "primer-anio"),
            r#"data-politicas="pendiente""#
        ),
        ["Desde el período 2027: Todos los días desde el ingreso."]
    );
    assert_eq!(
        lines(
            rule_block(balance, "arrastre"),
            r#"data-politicas="pendiente""#
        ),
        Vec::<String>::new()
    );
    assert!(
        balance.contains("Cancelar el cambio pendiente"),
        "{balance}"
    );
}

#[test]
fn a_stored_value_says_since_which_period_it_rules() {
    let mut stored = page(None, Vec::new());
    stored.balance_now = values("third", "proportional");
    stored.carry_over_since = Some(2025);
    let html = render(stored);
    let balance = section(&html, r#"data-politicas="saldo""#);
    assert_eq!(
        lines(rule_block(balance, "arrastre"), r#"data-politicas="rige""#),
        ["Hoy rige: Hasta un tercio de los días del período anterior (desde el período 2025)."]
    );
    assert_eq!(
        lines(
            rule_block(balance, "primer-anio"),
            r#"data-politicas="rige""#
        ),
        ["Hoy rige: Proporcional, como dice la ley (valor de la ley)."]
    );
}

#[test]
fn the_monday_help_says_what_the_check_does() {
    let html = render(page(None, Vec::new()));
    let rules = section(&html, r#"data-politicas="reglas""#);
    let start = rules.find(r#"data-regla="lunes""#).unwrap();
    let monday = &rules[start..start + rules[start..].find("</fieldset>").unwrap()];
    assert!(
        monday.contains(
            "Las vacaciones empiezan un lunes: si el primer día pedido es otro día de la \
             semana, se aplica la regla, aunque ese lunes sea feriado."
        ),
        "{monday}"
    );
    assert!(!monday.contains("hábil"), "{monday}");
}

#[test]
fn the_bounds_texts_follow_the_limits() {
    assert_eq!(
        MIN_STRETCH_INVALID,
        format!("El tramo mínimo tiene que ser un número de 1 a {MIN_STRETCH_MAX} días.")
    );
    assert_eq!(
        NOTICE_INVALID,
        format!("La anticipación tiene que ser un número de 0 a {NOTICE_MAX} días.")
    );
    assert_eq!(MIN_STRETCH_HELP, format!("De 1 a {MIN_STRETCH_MAX}."));
    assert_eq!(NOTICE_HELP, format!("De 0 a {NOTICE_MAX}."));
    let html = render(page(None, Vec::new()));
    let rules = section(&html, r#"data-politicas="reglas""#);
    for help in [MIN_STRETCH_HELP, NOTICE_HELP] {
        assert!(rules.contains(&format!(">{help}</")), "{help}: {rules}");
    }
}

#[test]
fn each_request_rule_has_a_level_select_and_its_numbers() {
    let html = render(page(None, Vec::new()));
    let rules = section(&html, r#"data-politicas="reglas""#);
    for key in ["lunes", "tramo", "ventana", "anticipacion"] {
        let id = format!(r#"id="politicas-{key}-nivel""#);
        let select = open_tags(rules, &id);
        assert_eq!(select.len(), 1, "{key}");
        let start = rules.find(&id).unwrap();
        let options = &rules[start..start + rules[start..].find("</select>").unwrap()];
        for (value, label) in [
            ("off", "No aplica"),
            ("warn", "Avisa"),
            ("block", "Impide pedir"),
        ] {
            assert!(
                options.contains(&format!(r#"value="{value}""#)),
                "{key}: {options}"
            );
            assert!(
                options.contains(&format!(">{label}</option>")),
                "{key}: {options}"
            );
        }
        let warn = open_tags(options, r#"value="warn""#)[0];
        assert!(warn.contains(" selected"), "default warns: {warn}");
    }
    let number = |id: &str| open_tags(rules, &format!(r#"id="{id}""#))[0];
    assert_eq!(attr(number("politicas-tramo-dias"), "value"), Some("7"));
    assert_eq!(attr(number("politicas-tramo-dias"), "type"), Some("number"));
    assert_eq!(
        attr(number("politicas-anticipacion-dias"), "value"),
        Some("30")
    );
    // The window as two day + month pairs: 1 de octubre – 30 de abril.
    assert_eq!(
        attr(number("politicas-ventana-desde-dia"), "value"),
        Some("1")
    );
    assert_eq!(
        attr(number("politicas-ventana-hasta-dia"), "value"),
        Some("30")
    );
    for (side, month) in [("desde", "10"), ("hasta", "4")] {
        let id = format!(r#"id="politicas-ventana-{side}-mes""#);
        let start = rules.find(&id).unwrap();
        let options = &rules[start..start + rules[start..].find("</select>").unwrap()];
        assert_eq!(options.matches("<option").count(), 12, "{options}");
        let chosen = open_tags(options, &format!(r#"value="{month}""#))[0];
        assert!(chosen.contains(" selected"), "{side}: {chosen}");
    }
}

#[test]
fn the_zone_is_changed_in_ajustes_and_only_shown_here() {
    let html = render(page(None, Vec::new()));
    let zone = section(&html, r#"data-politicas="zona""#);
    // No form any more: the zone also rules attendance and shifts, so it
    // is changed in one place, the organization's settings.
    for control in ["<select", "<form", "<button", "Guardar cambios"] {
        assert!(!zone.contains(control), "{control}: {zone}");
    }
    assert!(zone.contains(">Zona horaria</h3>"), "{zone}");
    assert!(
        zone.contains(">America/Argentina/Buenos Aires</b>"),
        "the company's zone: {zone}"
    );
    let links = open_tags(zone, "<a ");
    assert_eq!(links.len(), 1, "{zone}");
    assert_eq!(attr(links[0], "href"), Some("/admin/ajustes"));
    assert!(zone.contains("Cambiar en Ajustes"), "{zone}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn the_history_lists_who_when_what_and_before_after() {
    let entry = |field: &str, from_period, old: &str, new: &str| ChangeEntry {
        who: "Ada Prueba".into(),
        when: "08/12/2026 14:05".into(),
        field: field.into(),
        from_period,
        old_value: old.into(),
        new_value: new.into(),
    };
    let html = render(page(
        None,
        vec![
            entry("notice", None, "warn", "block"),
            entry("window_from", None, "10-01", "11-15"),
            entry("min_stretch_days", None, "7", "1"),
            entry("carry_over", Some(2027), "all", "third"),
            entry(
                "time_zone",
                None,
                "America/Argentina/Buenos_Aires",
                "Europe/Madrid",
            ),
        ],
    ));
    let history = section(&html, r#"data-politicas="historial-cambios""#);
    let rows = open_tags(history, "data-cambio=");
    assert_eq!(rows.len(), 5, "{history}");
    for expected in [
        ">Ada Prueba</td>",
        ">08/12/2026 14:05</td>",
        ">Anticipación mínima</td>",
        ">Avisa → Impide pedir</td>",
        ">Ventana habitual (desde)</td>",
        ">1 de octubre → 15 de noviembre</td>",
        ">7 días → 1 día</td>",
        ">Arrastre de días (desde el período 2027)</td>",
        ">Todos los días sin usar → Hasta un tercio de los días del período anterior</td>",
        ">Zona horaria</td>",
        ">America/Argentina/Buenos_Aires → Europe/Madrid</td>",
    ] {
        assert!(history.contains(expected), "{expected}: {history}");
    }
    assert!(!history.contains("Todavía no hay cambios"));
}

#[test]
fn the_history_names_the_sheets_and_a_dash_for_no_previous_value() {
    let entry = |field: &str, new: &str| ChangeEntry {
        who: "Ada Prueba".into(),
        when: "08/12/2026 14:05".into(),
        field: field.into(),
        from_period: None,
        old_value: String::new(),
        new_value: new.into(),
    };
    let html = render(page(
        None,
        vec![
            entry("sheet_balances", "2 filas"),
            entry("sheet_absences", "1 fila"),
        ],
    ));
    let history = section(&html, r#"data-politicas="historial-cambios""#);
    assert_eq!(open_tags(history, "data-cambio=").len(), 2, "{history}");
    for expected in [
        r#"data-cambio="sheet_balances""#,
        ">Planilla de saldos iniciales</td>",
        ">— → 2 filas</td>",
        r#"data-cambio="sheet_absences""#,
        ">Planilla de vacaciones ya otorgadas</td>",
        ">— → 1 fila</td>",
    ] {
        assert!(history.contains(expected), "{expected}: {history}");
    }
}

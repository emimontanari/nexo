//! The "Políticas" cards rendered on their own (S1–S5): the four
//! sections with their help, what rules today and the pending change, the
//! level selects and numbers of each request rule, the zone list and the
//! history rows.

use leptos::prelude::*;

use super::page::{PolicySections, PolicyState};
use super::types::{BalanceValues, ChangeEntry, PolicyPage, SAVED};
use crate::leaves::rules::RequestRules;
use crate::test_support::{attr, nesting_violations, open_tags};

fn values(carry: &str, first: &str) -> BalanceValues {
    BalanceValues {
        carry_over: carry.into(),
        first_year: first.into(),
    }
}

fn page(pending: Option<BalanceValues>, history: Vec<ChangeEntry>) -> PolicyPage {
    PolicyPage {
        current_period: 2026,
        balance_now: values("all", "proportional"),
        pending,
        rules: RequestRules::default().into(),
        time_zone: "America/Argentina/Buenos_Aires".into(),
        zones: vec![
            "America/Argentina/Buenos_Aires".into(),
            "America/Bogota".into(),
            "Europe/Madrid".into(),
        ],
        history,
    }
}

fn render(page: PolicyPage, saved: bool) -> String {
    Owner::new().with(move || {
        let state = PolicyState::new();
        state.zone.saved.set(saved);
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

#[test]
fn the_four_sections_with_their_help() {
    let html = render(page(None, Vec::new()), false);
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
    assert_eq!(balance.matches(r#"data-politicas="rige""#).count(), 2);
    assert!(balance.contains("Todos los días sin usar."), "{balance}");
    assert!(
        balance.contains("Proporcional, como dice la ley."),
        "{balance}"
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
    // Nothing changed yet: one save per section, disabled until a change.
    let saves: Vec<_> = open_tags(&html, r#"type="submit""#);
    assert_eq!(saves.len(), 3);
    assert!(
        saves.iter().all(|tag| tag.contains(" disabled")),
        "{saves:?}"
    );
    assert_eq!(html.matches(">Guardar cambios").count(), 3);
    assert!(html.contains("Todavía no hay cambios"), "{html}");
}

#[test]
fn a_pending_change_says_from_which_period_it_rules() {
    let html = render(
        page(Some(values("third", "proportional")), Vec::new()),
        false,
    );
    let balance = section(&html, r#"data-politicas="saldo""#);
    let pending = open_tags(balance, r#"data-politicas="pendiente""#);
    assert_eq!(pending.len(), 1, "only the carry-over changes: {balance}");
    assert!(
        balance.contains(
            "Desde el período 2027: </span>Hasta un tercio de los días del período anterior."
        ),
        "{balance}"
    );
    assert!(
        balance.contains("Cancelar el cambio pendiente"),
        "{balance}"
    );
    // The select starts at the pending value.
    let third = open_tags(balance, r#"value="third""#)[0];
    assert!(third.contains(" selected"), "{third}");
}

#[test]
fn each_request_rule_has_a_level_select_and_its_numbers() {
    let html = render(page(None, Vec::new()), false);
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
fn the_zone_list_starts_with_the_company_zone_and_saves_in_place() {
    let html = render(page(None, Vec::new()), true);
    let zone = section(&html, r#"data-politicas="zona""#);
    let options = open_tags(zone, "<option");
    assert_eq!(options.len(), 3);
    assert_eq!(
        attr(options[0], "value"),
        Some("America/Argentina/Buenos_Aires")
    );
    assert!(options[0].contains(" selected"));
    assert!(
        zone.contains(">America/Argentina/Buenos Aires</option>"),
        "{zone}"
    );
    let saved = open_tags(zone, r#"data-politicas="guardado""#);
    assert_eq!(saved.len(), 1, "{zone}");
    assert!(zone.contains(SAVED));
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
    let html = render(
        page(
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
        ),
        false,
    );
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

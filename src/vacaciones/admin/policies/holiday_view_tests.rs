//! The "Feriados" card (S8 of `odd/tasks/politicas-empresa.md`) as the
//! server renders it: the year selector (the one before, the one in force
//! by default, the next), the year's holidays by date, the 2027 note, the
//! load button (disabled, with the reason, for a year without a national
//! list) and the answer of the last load.

use chrono::NaiveDate;
use leptos::prelude::*;
use uuid::Uuid;

use super::holiday_types::{list_day, loaded_text, HolidayRow, HolidayYears};
use super::page::{PolicySections, PolicyState};
use super::types::{BalanceValues, PolicyPage};
use crate::leaves::holidays::NOTE_2027;
use crate::test_support::{attr, nesting_violations, open_tags};

fn row(y: i32, m: u32, d: u32, name: &str, kind: &str) -> HolidayRow {
    HolidayRow {
        id: Uuid::new_v4(),
        day: NaiveDate::from_ymd_opt(y, m, d).unwrap(),
        name: name.into(),
        kind: kind.into(),
    }
}

/// The panel with 2026 in force, showing the year at `offset`; `loaded`:
/// the answer of a load that just went through.
fn render(offset: &str, loaded: Option<String>) -> String {
    let offset = offset.to_owned();
    Owner::new().with(move || {
        let page = PolicyPage {
            hours_bank: false,
            hours_movements: Vec::new(),
            current_period: 2026,
            balance_now: BalanceValues {
                carry_over: "all".into(),
                first_year: "proportional".into(),
            },
            carry_over_since: None,
            first_year_since: None,
            pending: None,
            rules: crate::leaves::rules::RequestRules::default().into(),
            time_zone: "America/Argentina/Buenos_Aires".into(),
            zones: vec!["America/Argentina/Buenos_Aires".into()],
            history: Vec::new(),
            quotas: Vec::new(),
            blocked: Vec::new(),
            approver_rules: Vec::new(),
            substitutes: Vec::new(),
            people: Vec::new(),
            areas: Vec::new(),
            approvers: Vec::new(),
            holidays: HolidayYears {
                current_year: 2026,
                rows: vec![
                    row(2026, 5, 25, "Día de la Revolución de Mayo", "holiday"),
                    row(2026, 12, 7, "Puente turístico", "non_working"),
                    row(2027, 1, 1, "Año Nuevo", "holiday"),
                ],
            },
        };
        let state = PolicyState::new();
        state.holiday_year.set(offset);
        if loaded.is_some() {
            state.holidays.saved.set(true);
            state.holidays_loaded.set(loaded);
        }
        view! { <PolicySections page state/> }.into_view().to_html()
    })
}

fn card(html: &str) -> &str {
    let at = html
        .find(r#"data-politicas="feriados-card""#)
        .expect("the card");
    let end = html[at..].find("</section>").unwrap() + at;
    &html[at..end]
}

#[test]
fn the_card_lists_the_year_in_force_by_default() {
    let html = render("0", None);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let card = card(&html);
    assert!(card.contains(">Feriados</h3>"), "{card}");
    let select = open_tags(card, r#"id="politicas-feriados-anio""#);
    assert_eq!(select.len(), 1);
    for (value, year) in [("-1", "2025"), ("0", "2026"), ("1", "2027")] {
        let option = open_tags(card, &format!(r#"value="{value}""#));
        assert_eq!(option.len(), 1, "{value}");
        assert!(card.contains(&format!(">{year}</option>")), "{year}");
    }
    assert!(
        open_tags(card, r#"value="0""#)[0].contains(" selected"),
        "{card}"
    );
    assert!(!open_tags(card, r#"value="1""#)[0].contains(" selected"));
    assert_eq!(
        list_day(NaiveDate::from_ymd_opt(2026, 5, 25).unwrap()),
        "lun 25 may"
    );
    let days: Vec<_> = open_tags(card, "data-feriado=")
        .into_iter()
        .map(|tag| attr(tag, "data-feriado").unwrap())
        .collect();
    assert_eq!(days, ["2026-05-25", "2026-12-07"], "only 2026, by date");
    for text in [
        ">lun 25 may</td>",
        ">Día de la Revolución de Mayo</td>",
        ">Feriado</td>",
        ">lun 7 dic</td>",
        ">Día no laborable</td>",
    ] {
        assert!(card.contains(text), "{text}: {card}");
    }
    assert!(card.contains(r#"aria-label="Eliminar Puente turístico""#));
    assert!(!card.contains("Año Nuevo"), "2027 is not on screen");
    assert!(!card.contains(NOTE_2027), "no note for 2026");
    let load = open_tags(card, "aria-describedby=");
    assert!(load
        .iter()
        .all(|t| !t.contains("politicas-feriados-sin-lista")));
    assert!(
        card.contains(">Cargar los nacionales que falten<"),
        "{card}"
    );
    assert!(card.contains(">Agregar feriado<"));
    assert!(!html.contains("window.confirm"));
}

#[test]
fn the_next_year_shows_its_note_and_a_year_without_list_says_why() {
    let card_2027 = render("1", None);
    let card_2027 = card(&card_2027);
    assert!(card_2027.contains(NOTE_2027), "{card_2027}");
    assert!(card_2027.contains(r#"data-feriado="2027-01-01""#));
    assert!(!card_2027.contains("Revolución de Mayo"));

    let html = render("-1", None);
    let card = card(&html);
    assert!(
        card.contains(">No hay feriados cargados para 2025.</p>"),
        "{card}"
    );
    assert!(
        card.contains(">Todavía no hay lista nacional para 2025: cargalos a mano.</p>"),
        "{card}"
    );
    let button = open_tags(card, r#"aria-describedby="politicas-feriados-sin-lista""#);
    assert_eq!(button.len(), 1, "{card}");
    assert!(button[0].contains(" disabled"), "{}", button[0]);
    assert!(!card.contains(NOTE_2027));
}

#[test]
fn a_load_says_how_many_it_added() {
    let text = loaded_text(2026, 2);
    assert_eq!(text, "Cargamos 2 feriados nacionales que faltaban.");
    assert_eq!(
        loaded_text(2026, 1),
        "Cargamos 1 feriado nacional que faltaba."
    );
    assert_eq!(
        loaded_text(2026, 0),
        "Ya estaban todos los feriados nacionales de 2026."
    );
    let html = render("0", Some(text.clone()));
    let card = card(&html);
    assert!(card.contains(&format!(">{text}</p>")), "{card}");
    assert!(!card.contains("Listo, guardamos los cambios."));
}

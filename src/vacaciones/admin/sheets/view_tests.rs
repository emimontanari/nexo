//! A sheet's card rendered on its own: the template link, the file
//! picker, the preview with its errors and warnings, and the confirm,
//! disabled whenever nothing would be written.

use leptos::prelude::*;

use super::super::super::tests::has_flag;
use super::imports::ImportsList;
use super::panel::SheetCard;
use super::state::SheetState;
use super::types::{ImportedRow, SheetImport, SheetKind, SheetReport, SheetRow, NOTHING_VALID};
use crate::test_support::{attr, nesting_violations, open_tags};

fn row(line: usize, error: Option<&str>, warning: Option<&str>) -> SheetRow {
    SheetRow {
        line,
        email: format!("p{line}@nexo.test"),
        detail: format!("detalle {line}"),
        error: error.map(String::from),
        warning: warning.map(String::from),
    }
}

fn report(rows: Vec<SheetRow>) -> SheetReport {
    let invalid = rows.iter().filter(|r| r.error.is_some()).count();
    SheetReport {
        valid: rows.len() - invalid,
        invalid,
        warnings: rows.iter().filter(|r| r.warning.is_some()).count(),
        rows,
        imported: None,
        notice: None,
    }
}

/// The card of the absences sheet with a file, `report` and the choice.
fn card(report: Option<SheetReport>, file: bool, valid_only: bool) -> String {
    Owner::new().with(move || {
        let state = SheetState::new();
        state.report.set(report);
        state.valid_only.set(valid_only);
        if file {
            state.file.set(Some(("a.csv".into(), "x".into())));
        }
        view! { <SheetCard kind=SheetKind::Absences state/> }
            .into_view()
            .to_html()
    })
}

fn confirm_disabled(html: &str) -> bool {
    let button = open_tags(html, "data-planilla-confirmar")[0];
    has_flag(button, "disabled")
}

#[test]
fn the_panel_offers_both_templates_with_a_bom_and_a_file_picker() {
    // The cards on their own: the panel's "Últimas importaciones" fetches
    // from the server (its rendering is in `http_tests`).
    let html = Owner::new().with(|| {
        view! {
            <SheetCard kind=SheetKind::Balances/>
            <SheetCard kind=SheetKind::Absences/>
        }
        .into_view()
        .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    for (key, file, header) in [
        ("saldos", "planilla-saldos-iniciales.csv", "email%3Bdias"),
        (
            "ausencias",
            "planilla-vacaciones-otorgadas.csv",
            "email%3Btipo%3Bdesde%3Bhasta%3Bhoras%3Bcomentario",
        ),
    ] {
        let link = open_tags(&html, &format!(r#"data-planilla-plantilla="{key}""#))[0];
        let href = attr(link, "href").unwrap();
        assert_eq!(
            href,
            format!("data:text/csv;charset=utf-8,%EF%BB%BF{header}%0D%0A")
        );
        assert_eq!(attr(link, "download"), Some(file));
        let input = open_tags(&html, &format!(r#"id="planilla-{key}-archivo""#))[0];
        assert_eq!(attr(input, "type"), Some("file"));
        assert_eq!(attr(input, "accept"), Some(".csv,text/csv"));
        assert!(html.contains(&format!(r#"for="planilla-{key}-archivo""#)));
    }
    assert!(html.contains(">Saldos iniciales</h3>"));
    assert!(html.contains(">Vacaciones ya otorgadas</h3>"));
    assert!(
        open_tags(&html, "data-planilla-vista").is_empty(),
        "no preview yet"
    );
}

#[test]
fn the_preview_lists_every_row_and_needs_the_choice_to_skip_errors() {
    let rows = vec![
        row(2, None, None),
        row(3, Some("No hay nadie con ese correo en tu empresa."), None),
        row(
            4,
            None,
            Some("Con esta planilla, el saldo del período 2030 queda en -3 días."),
        ),
    ];
    let html = card(Some(report(rows.clone())), true, false);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(
        html.contains("2 válidas · 1 con error · 1 con aviso"),
        "{html}"
    );
    assert_eq!(open_tags(&html, "data-fila=").len(), 3);
    let wrong = open_tags(&html, "data-fila-error");
    assert_eq!(wrong.len(), 1);
    assert_eq!(attr(wrong[0], "data-fila"), Some("3"));
    assert!(html.contains("Error: No hay nadie con ese correo en tu empresa."));
    assert!(
        html.contains("Atención: Con esta planilla, el saldo del período 2030 queda en -3 días.")
    );
    assert!(html.contains(">detalle 2<"));
    assert!(html.contains("Importar las filas válidas e ignorar las que tienen error"));
    assert!(confirm_disabled(&html), "errors and no choice");
    assert!(html.contains("Corregí las filas con error"));

    let html = card(Some(report(rows)), true, true);
    assert!(!confirm_disabled(&html), "skipping the wrong rows");
}

#[test]
fn the_confirm_is_disabled_when_nothing_would_be_written() {
    let none_valid = report(vec![row(2, Some("Falta el correo."), None)]);
    let html = card(Some(none_valid), true, true);
    assert!(confirm_disabled(&html));
    assert!(html.contains(NOTHING_VALID));
    assert!(
        !html.contains("Importar las filas válidas"),
        "nothing to choose"
    );

    let all_valid = report(vec![row(2, None, None)]);
    assert!(!confirm_disabled(&card(
        Some(all_valid.clone()),
        true,
        false
    )));
    // Once imported the file is forgotten: it cannot go twice.
    let imported = SheetReport {
        imported: Some(1),
        ..all_valid
    };
    assert!(confirm_disabled(&card(Some(imported), false, false)));
}

#[test]
fn while_a_confirm_runs_the_picker_the_choice_and_the_confirm_are_disabled() {
    let render = |confirming: bool| {
        Owner::new().with(move || {
            let state = SheetState::new();
            state.report.set(Some(report(vec![
                row(2, None, None),
                row(3, Some("Falta el correo."), None),
            ])));
            state.valid_only.set(true);
            state.file.set(Some(("a.csv".into(), "x".into())));
            state.busy.set(confirming);
            state.confirming.set(confirming);
            view! { <SheetCard kind=SheetKind::Absences state/> }
                .into_view()
                .to_html()
        })
    };
    let html = render(true);
    let picker = open_tags(&html, r#"id="planilla-ausencias-archivo""#)[0];
    let choice = open_tags(&html, r#"id="planilla-ausencias-solo-validas""#)[0];
    assert!(has_flag(picker, "disabled"), "{picker}");
    assert!(has_flag(choice, "disabled"), "{choice}");
    assert!(confirm_disabled(&html));

    let html = render(false);
    let picker = open_tags(&html, r#"id="planilla-ausencias-archivo""#)[0];
    let choice = open_tags(&html, r#"id="planilla-ausencias-solo-validas""#)[0];
    assert!(!has_flag(picker, "disabled"), "{picker}");
    assert!(!has_flag(choice, "disabled"), "{choice}");
    assert!(!confirm_disabled(&html));
}

#[test]
fn a_confirm_answer_is_always_shown_and_a_stale_preview_is_dropped() {
    Owner::new().with(|| {
        let imported = |n: usize| SheetReport {
            imported: Some(n),
            ..report(vec![row(2, None, None)])
        };
        // The answer of the file being confirmed.
        let state = SheetState::new();
        let generation = state.restart();
        state.file.set(Some(("a.csv".into(), "x".into())));
        state.confirming.set(true);
        assert!(state.confirmed(generation, Ok(imported(1))));
        assert_eq!(
            state.done.get_untracked().as_deref(),
            Some("Listo: se importaron 1 fila.")
        );
        assert!(!state.confirming.get_untracked());
        assert!(state.file.get_untracked().is_none(), "it cannot go twice");
        assert_eq!(state.report.get_untracked(), Some(imported(1)));

        // State changed meanwhile: the answer is still shown.
        let state = SheetState::new();
        let old = state.restart();
        state.confirming.set(true);
        let new = state.restart();
        assert!(state.confirmed(old, Ok(imported(2))));
        assert_eq!(
            state.done.get_untracked().as_deref(),
            Some("Listo: se importaron 2 filas.")
        );
        assert_eq!(
            state.report.get_untracked(),
            None,
            "the newer file keeps its own"
        );
        assert!(!state.confirmed(old, Err(ServerFnError::new("No se pudo importar."))));
        assert_eq!(
            state.error.get_untracked().as_deref(),
            Some("No se pudo importar.")
        );
        // A preview answer of an older file is dropped.
        state.loaded(
            SheetKind::Balances,
            old,
            Ok(Some(("b.csv".into(), "y".into()))),
        );
        assert!(state.file.get_untracked().is_none());
        assert_ne!(old, new);
    });
}

#[test]
fn the_latest_imports_open_their_rows_in_a_details_control() {
    let entry = |kind, count| SheetImport {
        when: "08/12/2026 14:05".into(),
        who: "Ada Prueba".into(),
        kind,
        count,
        rows: vec![ImportedRow {
            line: 2,
            person: "Ana Prueba".into(),
            change: "Saldo inicial: 0 → 8 días".into(),
        }],
    };
    let imports = vec![entry(SheetKind::Balances, 1), entry(SheetKind::Absences, 3)];
    let html = Owner::new().with(|| view! { <ImportsList imports/> }.into_view().to_html());
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(html.contains(">Últimas importaciones</h3>"), "{html}");
    let details = open_tags(&html, "data-importacion=");
    assert_eq!(details.len(), 2, "{html}");
    assert!(details[0].starts_with("<details"), "{}", details[0]);
    assert!(html.contains("08/12/2026 14:05 · Ada Prueba · Saldos iniciales · 1 fila</summary>"));
    assert!(html.contains("· Vacaciones ya otorgadas · 3 filas</summary>"));
    assert!(html.contains(">Ana Prueba</td>"));
    assert!(html.contains(">Saldo inicial: 0 → 8 días</td>"));

    let html = Owner::new().with(|| {
        view! { <ImportsList imports=Vec::new()/> }
            .into_view()
            .to_html()
    });
    assert!(html.contains("Todavía no hay importaciones."), "{html}");
    assert!(open_tags(&html, "data-importacion=").is_empty());
}

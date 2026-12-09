//! The "Aprobadores" card rendered on its own (S8 of
//! `odd/tasks/vacaciones-cierre.md`): its two tables, its two forms with
//! live selects, the state of each substitution and the delete
//! confirmation inside its own row.

use leptos::prelude::*;
use uuid::Uuid;

use super::approver_card::{ApproverCard, Form};
use super::approvers::{
    full_day, ApproverOption, ApproverRuleRow, SubstituteRow, TargetOption, ENDED, PERSON,
    STANDING, UPCOMING,
};
use super::page::SectionState;
use crate::test_support::{nesting_violations, open_tags};

fn rule(scope: &str, target: &str, approver: &str) -> ApproverRuleRow {
    ApproverRuleRow {
        id: Uuid::new_v4(),
        scope: scope.into(),
        target: target.into(),
        approver: approver.into(),
    }
}

fn substitution(approver: &str, substitute: &str, state: &str) -> SubstituteRow {
    const DAY: &str = "2027-03-01";
    let day = DAY.parse().unwrap();
    SubstituteRow {
        id: Uuid::new_v4(),
        approver: approver.into(),
        substitute: substitute.into(),
        from: day,
        to: day,
        state: state.into(),
    }
}

fn target(id: &str, name: &str) -> TargetOption {
    TargetOption {
        id: Uuid::new_v4(),
        name: format!("{name}{id}"),
    }
}

fn approver(name: &str) -> ApproverOption {
    ApproverOption {
        id: Uuid::new_v4(),
        name: name.into(),
    }
}

/// The card with `rules` and `substitutes`; `prepare` fills its fields
/// inside the owner that creates them.
fn render(
    rules: Vec<ApproverRuleRow>,
    substitutes: Vec<SubstituteRow>,
    people: Vec<TargetOption>,
    areas: Vec<TargetOption>,
    approvers: Vec<ApproverOption>,
    prepare: impl FnOnce(Form) + 'static,
) -> String {
    Owner::new().with(move || {
        let form = Form::new();
        prepare(form);
        let state = SectionState::new();
        let refresh = RwSignal::new(0);
        view! {
            <ApproverCard
                rules
                substitutes
                people
                areas
                approvers
                state
                refresh
                form
            />
        }
        .into_view()
        .to_html()
    })
}

fn untouched(_: Form) {}

fn full() -> (Vec<TargetOption>, Vec<TargetOption>, Vec<ApproverOption>) {
    (
        vec![target("a", "Rita Prueba")],
        vec![target("b", "Operaciones")],
        vec![approver("Lidia Prueba"), approver("Otto Prueba")],
    )
}

#[test]
fn the_card_lists_the_rules_with_scope_target_and_approver() {
    let (people, areas, approvers) = full();
    let html = render(
        vec![
            rule(PERSON, "Rita Prueba", "Lidia Prueba"),
            rule(super::approvers::AREA, "Operaciones", "Otto Prueba"),
        ],
        vec![substitution("Lidia Prueba", "Otto Prueba", STANDING)],
        people,
        areas,
        approvers,
        untouched,
    );

    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(html.contains(r#"id="politicas-aprobadores""#), "{html}");
    assert!(html.contains(">Aprobadores</h3>"), "{html}");
    for heading in ["Alcance", "A quién", "Quién aprueba"] {
        assert!(html.contains(&format!(">{heading}</th>")), "{heading}");
    }
    assert!(html.contains(">Persona</td>"), "{html}");
    assert!(html.contains(">Área</td>"), "{html}");
    assert!(html.contains(">Rita Prueba</td>"), "{html}");
    assert!(html.contains(">Lidia Prueba</td>"), "{html}");
    // Each row offers its own delete, named for screen readers.
    let buttons = open_tags(&html, r#"aria-label="Quitar el aprobador de Rita Prueba""#);
    assert_eq!(buttons.len(), 1, "{html}");
    let at = html.find(buttons[0]).unwrap();
    assert!(html[at..].contains("Eliminar"), "{html}");
}

#[test]
fn no_rule_says_who_decides_by_default() {
    let (people, areas, approvers) = full();
    let html = render(Vec::new(), Vec::new(), people, areas, approvers, untouched);

    assert!(
        html.contains("Todavía no fijaste ningún aprobador"),
        "{html}"
    );
    assert!(html.contains("No hay sustituciones."), "{html}");
    assert!(html.contains("Fijar aprobador</button>"), "{html}");
    assert!(html.contains("Designar sustituto</button>"), "{html}");
}

#[test]
fn the_forms_offer_the_people_the_areas_and_the_approvers() {
    let (people, areas, approvers) = full();
    let html = render(Vec::new(), Vec::new(), people, areas, approvers, untouched);

    assert!(
        !open_tags(&html, r#"id="politicas-aprobador-alcance""#).is_empty(),
        "{html}"
    );
    assert!(html.contains(">Una persona</option>"), "{html}");
    assert!(html.contains(">Un área</option>"), "{html}");
    // The person's rule form offers people; the área's, áreas.
    let targets = open_tags(&html, r#"id="politicas-aprobador-objetivo""#)[0];
    assert!(targets.contains(r#"required"#), "{targets}");
    assert!(html.contains(">Rita Pruebaa</option>"), "{html}");
    assert!(!html.contains(">Operacionesb</option>"), "{html}");
    let who = open_tags(&html, r#"id="politicas-aprobador-quien""#)[0];
    assert!(who.contains(r#"required"#), "{who}");
    assert!(html.contains(">Lidia Prueba</option>"), "{html}");
    // The substitution's form: who, for whom, and the two days.
    for id in [
        "politicas-sustitucion-quien",
        "politicas-sustitucion-por",
        "politicas-sustitucion-desde",
        "politicas-sustitucion-hasta",
    ] {
        assert!(
            !open_tags(&html, &format!(r#"id="{id}""#)).is_empty(),
            "{id}: {html}"
        );
    }
    assert!(html.contains(">Otto Prueba</option>"), "{html}");
}

#[test]
fn the_areas_replace_the_people_when_the_scope_changes() {
    let (people, areas, approvers) = full();
    let html = render(Vec::new(), Vec::new(), people, areas, approvers, |form| {
        form.scope.set(super::approvers::AREA.to_owned())
    });

    assert!(html.contains(">Operacionesb</option>"), "{html}");
    assert!(!html.contains(">Rita Pruebaa</option>"), "{html}");
}

#[test]
fn a_substitution_says_who_covers_whom_until_when_and_its_state() {
    let (people, areas, approvers) = full();
    let html = render(
        Vec::new(),
        vec![
            substitution("Lidia Prueba", "Otto Prueba", STANDING),
            substitution("Lidia Prueba", "Ada Prueba", ENDED),
            substitution("Lidia Prueba", "Rita Prueba", UPCOMING),
        ],
        people,
        areas,
        approvers,
        untouched,
    );

    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    for heading in ["Quién", "Por quién", "Desde – hasta", "Estado"] {
        assert!(html.contains(&format!(">{heading}</th>")), "{heading}");
    }
    for state in ["Vigente", "Vencida", "Programada"] {
        assert!(html.contains(&format!(">{state}</td>")), "{state}");
    }
    let day: chrono::NaiveDate = "2027-03-01".parse().unwrap();
    assert_eq!(full_day(day), "1/3/2027");
    assert!(
        html.contains(&format!(">{} – {}</td>", full_day(day), full_day(day))),
        "{html}"
    );
    let buttons = open_tags(
        &html,
        r#"aria-label="Eliminar la sustitución de Lidia Prueba""#,
    );
    assert_eq!(buttons.len(), 3, "{html}");
}

#[test]
fn deleting_asks_inside_the_rows_own_confirmation() {
    let (people, areas, approvers) = full();
    let rules = vec![
        rule(PERSON, "Rita Prueba", "Lidia Prueba"),
        rule(super::approvers::AREA, "Operaciones", "Otto Prueba"),
    ];
    let substitutes = vec![
        substitution("Lidia Prueba", "Otto Prueba", STANDING),
        substitution("Otto Prueba", "Ada Prueba", STANDING),
    ];
    let (confirm_rule, confirm_substitute) = (rules[1].id, substitutes[1].id);
    let html = render(rules, substitutes, people, areas, approvers, move |form| {
        form.confirm_rule.set(Some(confirm_rule));
        form.confirm_substitute.set(Some(confirm_substitute));
    });

    let confirm = open_tags(&html, r#"data-aprobadores="confirmar-eliminar""#);
    assert_eq!(confirm.len(), 1, "{html}");
    let at = html.find(confirm[0]).unwrap();
    let marker = format!(r#"data-aprobador="{confirm_rule}""#);
    assert!(html[..at].contains(&marker), "inside its own row");
    let rest = &html[at..];
    assert!(
        rest.contains("¿Quitar el aprobador de Operaciones?"),
        "{rest}"
    );
    assert!(rest.contains("Sí, quitar"), "{rest}");

    let confirm = open_tags(&html, r#"data-aprobadores="confirmar-sustitucion""#);
    assert_eq!(confirm.len(), 1, "{html}");
    let at = html.find(confirm[0]).unwrap();
    let marker = format!(r#"data-sustitucion="{confirm_substitute}""#);
    assert!(html[..at].contains(&marker), "inside its own row");
    assert!(
        html[at..].contains("¿Eliminar la sustitución de Otto Prueba?"),
        "{html}"
    );
    assert!(html[at..].contains("Sí, eliminar"), "{html}");
}

#[test]
fn a_company_without_a_leader_or_an_admin_gets_no_form() {
    let (people, areas, _) = full();
    let html = render(Vec::new(), Vec::new(), people, areas, Vec::new(), untouched);

    assert!(
        html.contains("Tu empresa necesita un líder o una cuenta de administración activa"),
        "{html}"
    );
    assert!(!html.contains("Fijar aprobador</button>"), "{html}");
    assert!(!html.contains("Designar sustituto</button>"), "{html}");
}

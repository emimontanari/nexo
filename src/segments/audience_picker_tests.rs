//! What the audience selector renders on the server for each state of
//! `design/segmentacion/03-selector-de-audiencia.html`, with fixed data,
//! and its pure rules (the selection, the reach and its late answers). The
//! pages it is in are proven through HTTP in `crate::muro::tests` and
//! `crate::router` (`audience_http`).

use uuid::Uuid;

use super::audience::*;
use super::audience_picker::*;
use super::*;
use crate::permissions::{Held, Permission};
use crate::test_support::{attr, nesting_violations, open_tags};

fn value(axis: AxisKey, n: u128, name: &str) -> NamedValue {
    NamedValue {
        key: ValueKey {
            axis,
            id: Uuid::from_u128(n),
        },
        name: name.into(),
    }
}

const PROYECTO: AxisKey = AxisKey::Custom(Uuid::from_u128(0x90));

fn axes() -> Vec<AudienceAxis> {
    vec![
        AudienceAxis {
            key: AxisKey::Area,
            name: "Área".into(),
            values: vec![
                value(AxisKey::Area, 1, "Administración"),
                value(AxisKey::Area, 2, "Depósito"),
                value(AxisKey::Area, 3, "Reparto"),
            ],
        },
        AudienceAxis {
            key: PROYECTO,
            name: "Proyecto".into(),
            values: vec![value(PROYECTO, 0x11, "Rosario")],
        },
    ]
}

fn deposito() -> ValueKey {
    axes()[0].values[1].key
}

fn reparto() -> ValueKey {
    axes()[0].values[2].key
}

fn rosario() -> ValueKey {
    axes()[1].values[0].key
}

/// Whoever reads the people an audience reaches, and whoever does not.
fn rrhh() -> Held {
    Held::of(Permission::all())
}

fn colleague() -> Held {
    Held::of([Permission::WallPost])
}

fn render<V: IntoView + 'static>(
    held: Held,
    view: impl FnOnce() -> V + Send + Sync + 'static,
) -> String {
    let html = Owner::new().with(move || {
        provide_context(held);
        view().to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new(), "{html}");
    html
}

/// The selector of the news editor, after `setup`.
fn picker(held: Held, setup: impl FnOnce(Picker) + Send + Sync + 'static) -> String {
    render(held, move || {
        let picker = Picker::new(Ok(54));
        setup(picker);
        view! {
            <AudiencePicker
                picker
                axes=axes()
                what="la noticia"
                id="prueba"
                asked=RwSignal::new(None)
            />
        }
    })
}

/// `picker` with `values` chosen, whose reach is `reach`.
fn choose(picker: Picker, values: &[ValueKey], reach: Option<Result<u64, String>>) {
    picker.segment(true, Some(AxisKey::Area));
    for value in values {
        picker.toggle(*value, true);
    }
    if let Some(reach) = reach {
        let current = picker.audience();
        let asked = current.clone().expect("a selection");
        picker
            .reach
            .update(|state| state.answered(current.as_ref(), asked, reach));
    }
}

/// Asserts that `texts` appear in `html` in this order.
fn in_order(html: &str, texts: &[&str]) {
    let mut at = 0;
    for text in texts {
        let found = html[at..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
        at += found + text.len();
    }
}

fn checked(html: &str, value: ValueKey) -> bool {
    let tag = open_tags(html, &format!(r#"value="{}""#, value.slug()));
    assert_eq!(tag.len(), 1, "{html}");
    tag[0].contains(" checked")
}

#[test]
fn the_whole_company_is_where_it_starts() {
    let html = picker(rrhh(), |_| {});
    in_order(
        &html,
        &[
            r#"role="radiogroup""#,
            "Toda la empresa",
            "Segmentar",
            "Alcance: 54 personas",
        ],
    );
    let radios = open_tags(&html, r#"type="radio""#);
    assert_eq!(radios.len(), 2, "{html}");
    assert!(radios[0].contains(" checked"), "{html}");
    assert!(!radios[1].contains(" checked"), "{html}");
    // Nothing to choose, nothing wrong.
    for absent in ["checkbox", "aria-expanded", r#"role="alert""#] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    // The people behind the number are RR.HH.'s.
    let pill = open_tags(&html, r#"id="prueba-alcance""#)[0];
    assert!(pill.starts_with("<button"), "{pill}");
    assert_eq!(attr(pill, "type"), Some("button"));
    assert_eq!(
        attr(pill, "aria-label"),
        Some("Alcance: 54 personas. Ver quiénes")
    );
    let html = picker(colleague(), |_| {});
    let pill = open_tags(&html, r#"id="prueba-alcance""#)[0];
    assert!(!pill.starts_with("<button"), "{pill}");
    assert!(html.contains("Alcance: 54 personas"), "{html}");
    assert!(!html.contains("Ver quiénes"), "{html}");
}

#[test]
fn segmenting_with_nothing_chosen_says_what_is_missing() {
    let html = picker(rrhh(), |picker| {
        picker.segment(true, Some(AxisKey::Area));
        assert_eq!(picker.audience(), None);
        assert!(!picker.ready());
        assert_eq!(picker.shown(), Shown::Nothing);
    });
    in_order(
        &html,
        &[
            "Alcance: 0 personas",
            r#"role="alert""#,
            "Elegí al menos un valor para saber a quién le llega la noticia.",
            "Le llega a quien tenga alguno de los valores marcados en cada segmentación.",
            "Área",
            "(0/3)",
            "0 de 3 elegidos",
            "Administración",
            "Depósito",
            "Reparto",
            "Proyecto",
            "(0/1)",
        ],
    );
    // The first axis is open; the others wait.
    let headers = open_tags(&html, "aria-expanded");
    assert_eq!(headers.len(), 2, "{html}");
    assert_eq!(attr(headers[0], "aria-expanded"), Some("true"));
    assert_eq!(attr(headers[1], "aria-expanded"), Some("false"));
    for header in headers {
        let list = attr(header, "aria-controls").unwrap();
        let list = open_tags(&html, &format!(r#"id="{list}""#))[0];
        let open = attr(header, "aria-expanded") == Some("true");
        assert_eq!(!list.contains(" hidden"), open, "{list}");
    }
    let pill = open_tags(&html, r#"id="prueba-alcance""#)[0];
    assert!(pill.contains(" disabled"), "nobody to see: {pill}");
}

#[test]
fn a_selection_shows_what_is_chosen_and_whom_it_reaches() {
    let html = picker(rrhh(), |picker| {
        choose(picker, &[deposito(), reparto(), rosario()], Some(Ok(5)));
        assert!(picker.ready());
        assert_eq!(picker.shown(), Shown::Count(5));
    });
    in_order(
        &html,
        &["Alcance: 5 personas", "Área", "(2/3)", "Proyecto", "(1/1)"],
    );
    assert!(checked(&html, deposito()) && checked(&html, reparto()));
    assert!(checked(&html, rosario()));
    assert!(!checked(&html, axes()[0].values[0].key));
    assert!(!html.contains(r#"role="alert""#), "{html}");
    // One person, in the singular.
    let html = picker(rrhh(), |picker| {
        choose(picker, &[deposito()], Some(Ok(1)));
    });
    assert!(html.contains("Alcance: 1 persona<"), "{html}");
    // On its way: no number of another selection.
    let html = picker(rrhh(), |picker| {
        choose(picker, &[deposito()], None);
        assert_eq!(picker.shown(), Shown::Loading);
        assert!(!picker.ready());
    });
    assert!(html.contains("Alcance: …"), "{html}");
    assert!(!html.contains("54"), "{html}");
}

#[test]
fn a_selection_nobody_meets_or_that_fails_says_so() {
    let html = picker(rrhh(), |picker| {
        choose(picker, &[deposito(), rosario()], Some(Ok(0)));
        assert!(!picker.ready());
    });
    in_order(
        &html,
        &[
            "Alcance: 0 personas",
            r#"role="alert""#,
            "Nadie cumple con todo lo que elegiste.",
            "Sacá un valor de alguna segmentación para que la noticia le llegue a alguien.",
        ],
    );
    let html = picker(rrhh(), |picker| {
        choose(picker, &[deposito()], Some(Err(ARCHIVED_CHOSEN.to_owned())));
        assert!(!picker.ready());
    });
    in_order(
        &html,
        &[
            "Alcance no disponible",
            r#"role="alert""#,
            ARCHIVED_CHOSEN,
            "Reintentar",
        ],
    );
}

#[test]
fn the_dialog_of_the_wall_takes_a_selection_or_leaves_it() {
    let dialog = |held: Held, setup: fn(Picker)| {
        render(held, move || {
            let saved = Picker::new(Ok(54));
            let draft = Picker::new(Ok(54));
            setup(draft);
            view! {
                <AudienceDialog
                    saved
                    draft
                    open=RwSignal::new(true)
                    axes=axes()
                    asked=RwSignal::new(None)
                />
            }
        })
    };
    let html = dialog(colleague(), |_| {});
    let modal = open_tags(&html, r#"aria-modal="true""#);
    assert_eq!(modal.len(), 1, "{html}");
    assert_eq!(attr(modal[0], "role"), Some("dialog"));
    in_order(
        &html,
        &[
            ">¿A quién le llega?</h2>",
            r#"aria-label="Cerrar sin cambiar la audiencia""#,
            "Toda la empresa",
            "Alcance: 54 personas",
            ">Cancelar<",
            "Usar esta audiencia",
        ],
    );
    let apply = |html: &str| {
        let at = html.find("Usar esta audiencia").unwrap();
        let tag = &html[html[..at].rfind("<button").unwrap()..at];
        !tag.contains(" disabled")
    };
    assert!(apply(&html), "{html}");
    let html = dialog(colleague(), |draft| draft.segment(true, None));
    assert!(html.contains("a quién le llega la publicación."), "{html}");
    assert!(!apply(&html), "{html}");
    let html = dialog(colleague(), |draft| {
        choose(draft, &[deposito()], Some(Ok(0)));
    });
    assert!(!apply(&html), "{html}");
    let html = dialog(colleague(), |draft| {
        choose(draft, &[deposito()], Some(Ok(3)));
    });
    assert!(apply(&html), "{html}");
    // Closed, nothing.
    let html = render(colleague(), || {
        view! {
            <AudienceDialog
                saved=Picker::new(Ok(54))
                draft=Picker::new(Ok(54))
                open=RwSignal::new(false)
                axes=axes()
                asked=RwSignal::new(None)
            />
            <ReachedDialog asked=RwSignal::new(None) axes=axes()/>
        }
    });
    assert!(!html.contains("aria-modal"), "{html}");
}

#[test]
fn a_selection_is_copied_sent_and_reset() {
    Owner::new().with(|| {
        let (saved, draft) = (Picker::new(Ok(54)), Picker::new(Ok(54)));
        assert_eq!(saved.audience(), Some(Audience::Everyone));
        assert_eq!(saved.field(), Audience::Everyone.to_field());
        choose(draft, &[reparto(), deposito()], Some(Ok(32)));
        let chosen = Audience::of(vec![deposito(), reparto()]);
        assert_eq!(draft.audience(), Some(chosen.clone()));
        // The dialog does not touch the one in use until it is applied.
        assert_eq!(saved.audience(), Some(Audience::Everyone));
        saved.copy_from(draft);
        assert_eq!(saved.audience(), Some(chosen.clone()));
        assert_eq!(saved.shown(), Shown::Count(32));
        assert_eq!(saved.field(), chosen.to_field());
        // Opened again, the axes with something chosen are open.
        assert_eq!(saved.open.get_untracked(), [AxisKey::Area]);
        // Taken off, chosen twice.
        draft.toggle(deposito(), false);
        draft.toggle(reparto(), true);
        assert_eq!(draft.audience(), Some(Audience::of(vec![reparto()])));
        assert_eq!(draft.shown(), Shown::Loading, "its reach is not known");
        // With nothing chosen, what is sent is refused, never everybody.
        draft.toggle(reparto(), false);
        assert_eq!(draft.audience(), None);
        assert_eq!(draft.field(), Audience::Segments(Vec::new()).to_field());
        // Back to the whole company, what was chosen is kept for later.
        saved.segment(false, None);
        assert_eq!(saved.audience(), Some(Audience::Everyone));
        saved.segment(true, None);
        assert_eq!(saved.audience(), Some(chosen));
        saved.reset();
        assert_eq!(saved.audience(), Some(Audience::Everyone));
        assert_eq!(saved.chosen.get_untracked(), Vec::<ValueKey>::new());
    });
}

/// The reach answers late: only the one of what is chosen now counts.
#[test]
fn a_late_answer_for_an_older_selection_changes_nothing() {
    let everyone = Audience::Everyone;
    let one = Audience::of(vec![deposito()]);
    let two = Audience::of(vec![deposito(), reparto()]);
    let mut reach = Reach::known(everyone.clone(), Ok(54));
    assert_eq!(reach.shown(Some(&everyone)), Shown::Count(54));
    assert_eq!(reach.shown(None), Shown::Nothing);
    // One value asked, and then another one.
    assert_eq!(reach.shown(Some(&one)), Shown::Loading);
    assert_eq!(reach.shown(Some(&two)), Shown::Loading);
    // The older answer arrives, last or first: it is not of what is chosen.
    reach.answered(Some(&two), one.clone(), Ok(19));
    assert_eq!(reach.shown(Some(&two)), Shown::Loading);
    reach.answered(Some(&two), two.clone(), Ok(34));
    assert_eq!(reach.shown(Some(&two)), Shown::Count(34));
    reach.answered(Some(&two), one.clone(), Ok(19));
    assert_eq!(reach.shown(Some(&two)), Shown::Count(34));
    // Nor one that arrives with nothing chosen.
    reach.answered(None, one.clone(), Ok(19));
    assert_eq!(reach.shown(Some(&one)), Shown::Loading);
    // A failure is of its selection too, until it is asked again.
    reach.answered(Some(&one), one.clone(), Err("Sin red.".into()));
    assert_eq!(reach.shown(Some(&one)), Shown::Failed("Sin red.".into()));
    assert_eq!(reach.shown(Some(&two)), Shown::Loading);
    reach.answered(Some(&one), one.clone(), Ok(19));
    assert_eq!(reach.shown(Some(&one)), Shown::Count(19));
}

#[test]
fn the_summary_and_the_initials() {
    let axes = axes();
    assert_eq!(summary(Some(&Audience::Everyone), &axes), "Toda la empresa");
    assert_eq!(
        summary(
            Some(&Audience::of(vec![rosario(), reparto(), deposito()])),
            &axes
        ),
        "Área: Depósito o Reparto · Proyecto: Rosario"
    );
    assert_eq!(summary(None, &axes), "Sin elegir");
    for (name, letter) in [
        ("Ágata", "A"),
        ("agustín", "A"),
        ("Ñandú", "Ñ"),
        ("Óscar", "O"),
        ("9 de julio", "#"),
        ("", "#"),
    ] {
        assert_eq!(initial(name), letter, "{name}");
    }
}

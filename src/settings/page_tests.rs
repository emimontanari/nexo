//! What the form of `/admin/ajustes` renders on the server for each state
//! of `design/usuarios-roles-ajustes/05-ajustes-generales.html`:
//! `#general`, `#cambios`, `#personalizado`, `#error` and `#guardado`,
//! plus the field errors and "Descartar". The data comes in fixed; the
//! server functions are proven in `super::tests` and the whole page,
//! through HTTP, in `crate::router` (`settings_http`).

use leptos::prelude::*;

use super::brand::{brand_style, DEFAULT_BRAND};
use super::page::{Form, SettingsForm, NO_CHANGES, SAVED, SAVED_COLOR, UNSAVED};
use super::{OrgSettings, ShellBrand, EMAIL_REQUIRED, NAME_REQUIRED, SAVE_FAILED};
use crate::test_support::{attr, has_class, nesting_violations, open_tags};

fn stored() -> OrgSettings {
    OrgSettings {
        name: "Nexo Demo".into(),
        support_email: "rrhh@nexo.dev".into(),
        locale: "es-AR".into(),
        time_zone: "America/Argentina/Buenos_Aires".into(),
        brand_color: None,
    }
}

fn zones() -> Vec<String> {
    [
        "America/Argentina/Buenos_Aires",
        "America/Montevideo",
        "America/Santiago",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The form after `setup`, rendered on the server.
fn render(saved: OrgSettings, setup: impl FnOnce(Form)) -> String {
    Owner::new().with(move || {
        let form = Form::new(saved, None);
        setup(form);
        view! { <SettingsForm form zones=zones()/> }.to_html()
    })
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

/// The save bar.
fn bar(html: &str) -> &str {
    let start = html.find(r#"data-ajustes="barra""#).expect("the save bar");
    &html[html[..start].rfind("<div").unwrap()..]
}

/// The open tag of the submit button.
fn save_button(html: &str) -> &str {
    let tags = open_tags(bar(html), r#"type="submit""#);
    assert_eq!(tags.len(), 1, "{html}");
    tags[0]
}

/// The open tag of the radio `key`.
fn radio<'a>(html: &'a str, key: &str) -> &'a str {
    let tags = open_tags(html, &format!(r#"value="{key}""#));
    let radios: Vec<&str> = tags
        .into_iter()
        .filter(|tag| tag.contains(r#"type="radio""#))
        .collect();
    assert_eq!(radios.len(), 1, "{key}: {html}");
    radios[0]
}

fn checked(tag: &str) -> bool {
    tag.contains(" checked")
}

#[test]
fn general_reads_as_the_artboard() {
    let html = render(stored(), |_| {});
    in_order(
        &html,
        &[
            ">Información general</h2>",
            "Nombre de la organización",
            "Email de soporte para las personas",
            ">Configuración predeterminada</h2>",
            "Las personas de la organización usan esta configuración.",
            "Idioma",
            "Zona horaria",
            ">Apariencia</h2>",
            "Color de la organización",
            "Restablecer",
            ">Azul<",
            ">Celeste<",
            ">Turquesa<",
            ">Verde<",
            ">Ámbar<",
            ">Pizarra<",
            ">Personalizado<",
            "Vista previa",
            NO_CHANGES,
            "Guardar cambios",
        ],
    );
    // The stored values, both required fields marked.
    let name = open_tags(&html, r#"id="ajustes-nombre""#)[0];
    assert_eq!(attr(name, "value"), Some("Nexo Demo"));
    assert_eq!(attr(name, "maxlength"), Some("80"));
    assert!(name.contains(" required"), "{name}");
    let email = open_tags(&html, r#"id="ajustes-email""#)[0];
    assert_eq!(attr(email, "type"), Some("email"));
    assert_eq!(attr(email, "value"), Some("rrhh@nexo.dev"));
    // The language is shown, not chosen.
    let language = open_tags(&html, r#"id="ajustes-idioma""#)[0];
    assert!(language.contains(" disabled"), "{language}");
    assert!(html.contains(">Español (Argentina)</option>"), "{html}");
    // The zones of the list, the stored one selected.
    let zone = &html[html.find(r#"id="ajustes-zona""#).unwrap()..];
    let zone = &zone[..zone.find("</select>").unwrap()];
    assert_eq!(open_tags(zone, "<option").len(), 3, "{zone}");
    let selected = open_tags(zone, " selected");
    assert_eq!(selected.len(), 1, "{zone}");
    assert_eq!(
        attr(selected[0], "value"),
        Some("America/Argentina/Buenos_Aires")
    );
    assert!(zone.contains(">America/Argentina/Buenos Aires</option>"));
    // Azul chosen, no code to type, Restablecer unusable.
    assert!(checked(radio(&html, "azul")), "{html}");
    assert!(!checked(radio(&html, "personalizado")));
    assert!(!html.contains(r#"id="ajustes-color""#), "{html}");
    let reset = open_tags(&html, "<button")
        .into_iter()
        .find(|tag| !tag.contains(r#"type="submit""#))
        .expect("Restablecer");
    assert!(reset.contains(" disabled"), "{reset}");
    // The preview: the default tokens, with the name.
    let preview = open_tags(&html, r#"data-ajustes="vista-previa""#)[0];
    assert_eq!(attr(preview, "style"), None, "{preview}");
    assert!(html.contains(r#"<span data-ajustes="color-elegido">Azul</span>"#));
    assert!(html.contains(">Nexo Demo</span>"), "{html}");
    // The bar: nothing to save, no "Descartar".
    let bar = bar(&html);
    assert!(bar.contains(NO_CHANGES), "{bar}");
    assert!(!bar.contains("Descartar"), "{bar}");
    assert!(save_button(&html).contains(" disabled"));
    assert!(has_class(
        open_tags(bar, r#"data-ajustes="barra""#)[0],
        "sticky"
    ));
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn cambios_offers_to_save_and_previews_the_colour() {
    let html = render(stored(), |form| form.color.set("#007A55".into()));
    assert!(checked(radio(&html, "verde")), "{html}");
    assert!(!checked(radio(&html, "azul")));
    let preview = open_tags(&html, r#"data-ajustes="vista-previa""#)[0];
    // Leptos closes the attribute with a `;`.
    assert_eq!(
        attr(preview, "style").map(str::to_owned),
        brand_style(Some("#007A55")).map(|style| format!("{style};")),
        "{preview}"
    );
    assert!(html.contains(r#"<span data-ajustes="color-elegido">Verde</span>"#));
    let bar = bar(&html);
    let status = open_tags(bar, r#"role="status""#);
    assert_eq!(status.len(), 1, "{bar}");
    assert!(bar.contains(UNSAVED), "{bar}");
    assert!(bar.contains("Descartar"), "{bar}");
    assert!(!save_button(&html).contains(" disabled"), "{bar}");
    // Restablecer goes back to the default.
    let reset = open_tags(&html, "<button")
        .into_iter()
        .find(|tag| !tag.contains(r#"type="submit""#))
        .expect("Restablecer");
    assert!(!reset.contains(" disabled"), "{reset}");
}

#[test]
fn personalizado_refuses_a_colour_without_contrast() {
    let html = render(stored(), |form| {
        form.custom.set(true);
        form.color.set("#F5B700".into());
    });
    assert!(checked(radio(&html, "personalizado")), "{html}");
    let field = open_tags(&html, r#"id="ajustes-color""#)[0];
    assert_eq!(attr(field, "value"), Some("#F5B700"));
    assert_eq!(attr(field, "maxlength"), Some("7"));
    assert_eq!(attr(field, "aria-invalid"), Some("true"));
    assert!(
        html.contains(
            "Con este color, el texto blanco de los botones no se lee (contraste 1,8:1; \
             hace falta 4,5:1). Elegí un tono más oscuro."
        ),
        "{html}"
    );
    // The sample and the preview show the typed colour; the bar has
    // changes that cannot be saved.
    assert!(
        html.contains(r#"style="background-color:#F5B700;""#),
        "{html}"
    );
    assert!(html.contains(r#"<span data-ajustes="color-elegido">#F5B700</span>"#));
    assert!(bar(&html).contains(UNSAVED));
    assert!(save_button(&html).contains(" disabled"));
}

#[test]
fn a_custom_colour_that_passes_can_be_saved() {
    let html = render(stored(), |form| {
        form.custom.set(true);
        form.color.set("#0f766e".into());
    });
    let field = open_tags(&html, r#"id="ajustes-color""#)[0];
    assert_eq!(attr(field, "aria-invalid"), None, "{field}");
    assert!(html.contains(r#"<span data-ajustes="color-elegido">#0F766E</span>"#));
    assert!(!save_button(&html).contains(" disabled"));
}

#[test]
fn error_keeps_the_changes_and_says_why() {
    let html = render(stored(), |form| {
        form.color.set("#007A55".into());
        form.failed.set(Some(SAVE_FAILED.into()));
    });
    let bar = bar(&html);
    let alert = open_tags(bar, r#"role="alert""#);
    assert_eq!(alert.len(), 1, "{bar}");
    assert!(bar.contains(SAVE_FAILED), "{bar}");
    assert!(!bar.contains(UNSAVED), "{bar}");
    assert!(bar.contains("Descartar"), "{bar}");
    assert!(!save_button(&html).contains(" disabled"));
    assert!(checked(radio(&html, "verde")));
}

#[test]
fn guardado_says_so_and_the_shell_follows() {
    let html = Owner::new().with(|| {
        let shell = ShellBrand::provide(super::OrgBrand {
            name: "Nexo Demo".into(),
            brand_color: None,
        });
        let form = Form::new(stored(), Some(shell));
        form.color.set("#007A55".into());
        form.stored(OrgSettings {
            name: "Cooperativa Andina".into(),
            brand_color: Some("#007A55".into()),
            ..stored()
        });
        assert_eq!(shell.name().get_untracked(), "Cooperativa Andina");
        assert_eq!(shell.style(), brand_style(Some("#007A55")));
        assert!(!form.dirty());
        view! { <SettingsForm form zones=zones()/> }.to_html()
    });
    assert!(html.contains(SAVED), "{html}");
    assert!(html.contains(SAVED_COLOR), "{html}");
    let bar = bar(&html);
    assert!(bar.contains(NO_CHANGES), "{bar}");
    assert!(!bar.contains("Descartar"), "{bar}");
    assert!(save_button(&html).contains(" disabled"));
    assert!(checked(radio(&html, "verde")));
}

#[test]
fn a_save_without_a_new_colour_says_only_saved() {
    let html = Owner::new().with(|| {
        let form = Form::new(stored(), None);
        form.name.set("Otra".into());
        form.stored(OrgSettings {
            name: "Otra".into(),
            ..stored()
        });
        view! { <SettingsForm form zones=zones()/> }.to_html()
    });
    assert!(html.contains(SAVED), "{html}");
    assert!(!html.contains(SAVED_COLOR), "{html}");
}

#[test]
fn the_fields_say_what_is_missing_once_changed() {
    let html = render(stored(), |form| {
        form.name.set("  ".into());
        form.email.set(String::new());
    });
    assert!(html.contains(NAME_REQUIRED), "{html}");
    assert!(html.contains(EMAIL_REQUIRED), "{html}");
    for id in ["ajustes-nombre", "ajustes-email"] {
        let tag = open_tags(&html, &format!(r#"id="{id}""#))[0];
        assert_eq!(attr(tag, "aria-invalid"), Some("true"), "{tag}");
    }
    assert!(save_button(&html).contains(" disabled"));

    // A company that never saved its e-mail opens without errors; once
    // something changes, the e-mail is asked for and nothing can be saved
    // without it.
    let never_saved = OrgSettings {
        support_email: String::new(),
        ..stored()
    };
    let html = render(never_saved.clone(), |_| {});
    assert!(!html.contains(EMAIL_REQUIRED), "{html}");
    let html = render(never_saved, |form| form.name.set("Nexo".into()));
    assert!(html.contains(EMAIL_REQUIRED), "{html}");
    assert!(bar(&html).contains(UNSAVED));
    assert!(save_button(&html).contains(" disabled"));
}

#[test]
fn the_draft_follows_the_rules_and_discard_restores_it() {
    Owner::new().with(|| {
        let form = Form::new(stored(), None);
        assert!(!form.dirty());
        assert!(form.valid());
        // Blanks around the name are no change.
        form.name.set(" Nexo Demo ".into());
        assert!(!form.dirty());
        form.zone.set("America/Santiago".into());
        assert!(form.dirty());
        form.custom.set(true);
        form.color.set("#zzz".into());
        assert!(!form.valid());
        form.failed.set(Some(SAVE_FAILED.into()));
        form.discard();
        assert!(!form.dirty());
        assert!(form.valid());
        assert_eq!(form.failed.get_untracked(), None);
        assert_eq!(form.color.get_untracked(), DEFAULT_BRAND);
        assert!(!form.custom.get_untracked());
        assert_eq!(form.zone.get_untracked(), "America/Argentina/Buenos_Aires");

        // A stored colour outside the list opens as a custom one.
        let form = Form::new(
            OrgSettings {
                brand_color: Some("#0F766E".into()),
                ..stored()
            },
            None,
        );
        assert!(form.custom.get_untracked());
        assert_eq!(form.color.get_untracked(), "#0F766E");
        assert!(!form.dirty());
    });
}

/// The name of every `pub const …: &str` of `src/settings.rs`.
fn declared_messages() -> Vec<String> {
    include_str!("../settings.rs")
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("pub const "))
        .filter_map(|rest| rest.split_once(": &str").map(|(name, _)| name.to_owned()))
        .collect()
}

#[test]
fn every_refusal_of_the_form_is_shown_as_the_server_words_it() {
    use super::{
        low_contrast, COLOR_INVALID, DENIED, EMAIL_INVALID, EMAIL_TOO_LONG, LOCALE, LOCALE_LABEL,
        NAME_TOO_LONG, PAGE_HREF, ZONE_INVALID,
    };
    // Every message of the module, by name: a refusal the form shows as it
    // is, or something that is not one. A new one fails here until it is
    // listed (and, if it is a refusal, `is_rule` maps it).
    let refusals: Vec<(&str, String)> = vec![
        ("DENIED", DENIED.into()),
        ("NAME_REQUIRED", NAME_REQUIRED.into()),
        ("NAME_TOO_LONG", NAME_TOO_LONG.into()),
        ("EMAIL_REQUIRED", EMAIL_REQUIRED.into()),
        ("EMAIL_TOO_LONG", EMAIL_TOO_LONG.into()),
        ("EMAIL_INVALID", EMAIL_INVALID.into()),
        ("COLOR_INVALID", COLOR_INVALID.into()),
        ("LOW_CONTRAST_PREFIX", low_contrast(1.8)),
    ];
    let others = [
        ("PAGE_HREF", PAGE_HREF),
        ("LOCALE", LOCALE),
        ("LOCALE_LABEL", LOCALE_LABEL),
        ("SAVE_FAILED", SAVE_FAILED),
    ];
    let mut listed: Vec<String> = refusals
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .chain(others.iter().map(|(name, _)| (*name).to_owned()))
        .collect();
    listed.sort();
    let mut declared = declared_messages();
    declared.sort();
    assert_eq!(declared, listed);

    // The zone's refusal comes from its write path (the vacation
    // policies'): shown as it is too.
    let shown = |message: &str| {
        Owner::new().with(|| {
            let form = Form::new(stored(), None);
            form.refused(&ServerFnError::new(message));
            form.failed.get_untracked()
        })
    };
    for message in refusals
        .iter()
        .map(|(_, message)| message.as_str())
        .chain([ZONE_INVALID])
    {
        assert_eq!(shown(message).as_deref(), Some(message));
    }
    // Anything else (a connection or a database failure) is the design's
    // message, never its text.
    for failure in [
        crate::leaves::failures::UNEXPECTED_FAILURE,
        "error returned from database: x",
    ] {
        assert_eq!(shown(failure).as_deref(), Some(SAVE_FAILED), "{failure}");
    }
}

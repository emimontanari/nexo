//! What the create-user wizard renders on the server for each state of
//! `design/usuarios-roles-ajustes/02-crear-usuario.html` (`#paso-1`,
//! `#paso-1-listo`, `#paso-1-error`, `#paso-2`, `#paso-3`, `#revision`,
//! `#salir`), and its pure rules. The data comes in fixed; the server
//! function and the page are proven through HTTP in `crate::router`
//! (`new_user_http`).

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos_router::params::ParamsMap;

use super::access_page::new_user_items;
use super::access_page::AccessUi;
use super::new_user::{already_registered, NewUser};
use super::new_user_page::{
    leave_text, list_href, profile_status, refusal_place, wizard_href, CreateFlow, CreateOutcome,
    Draft, GeneralStep, Manager, RequiredStep, ReviewStep, WizardField, WizardFooter, WizardStep,
    WorkOptions, WorkStep,
};
use super::users::params;
use super::{
    AREA_NOT_CHOSEN, BIRTH_DATE_INVALID, DUPLICATE_EMAIL, EMAIL_INVALID, HIRE_DATE_INVALID,
    MANAGER_NOT_CHOSEN, NAMES_REQUIRED,
};
use crate::auth::access::{min_password_help, TOO_SHORT};
use crate::settings::catalog::POSITION_NOT_CHOSEN;
use crate::test_support::{attr, nesting_violations, open_tags};
use crate::ui::SelectOption;
use uuid::Uuid;

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn render<V: IntoView + 'static>(view: impl FnOnce() -> V + 'static) -> String {
    Owner::new().with(move || view().into_view().to_html())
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

const TODAY: &str = "2026-12-14";

fn options() -> WorkOptions {
    WorkOptions {
        positions: vec![
            SelectOption::new("p1", "Analista de RR.HH."),
            SelectOption::new("p2", "Representante de atención"),
        ],
        areas: vec![
            SelectOption::new("a1", "Atención"),
            SelectOption::new("a2", "Depósito"),
        ],
        managers: vec![Manager {
            id: "m1".into(),
            name: "Diego Fuentes".into(),
            first_name: "Diego".into(),
        }],
    }
}

/// Rocío Medina's data, as artboard 02 fills it.
fn filled(draft: Draft) {
    draft.first.set("Rocío".into());
    draft.last.set("Medina".into());
    draft.email.set("rocio.medina@nexo.dev".into());
    draft.password.set("Brisa-Lunes-42".into());
}

#[test]
fn the_steps_live_in_the_url_and_nothing_else_does() {
    assert_eq!(
        WizardStep::ALL.map(WizardStep::title),
        [
            "Información obligatoria",
            "Información general",
            "Trabajo",
            "Revisión"
        ]
    );
    assert_eq!(
        WizardStep::ALL.map(WizardStep::slug),
        ["obligatoria", "general", "trabajo", "revision"]
    );
    for step in WizardStep::ALL {
        assert_eq!(WizardStep::from_slug(Some(step.slug())), step);
    }
    assert_eq!(WizardStep::from_slug(None), WizardStep::Required);
    assert_eq!(WizardStep::from_slug(Some("otra")), WizardStep::Required);
    // The list's filters stay; the wizard adds only its own two keys.
    let url: ParamsMap = params("estado=sin-ingresar&alta=usuario&paso=general");
    assert_eq!(list_href(&url), "/admin/usuarios?estado=sin-ingresar");
    assert_eq!(
        wizard_href(&url, WizardStep::Work),
        "/admin/usuarios?estado=sin-ingresar&alta=usuario&paso=trabajo"
    );
    let url: ParamsMap = params("");
    assert_eq!(
        wizard_href(&url, WizardStep::Required),
        "/admin/usuarios?alta=usuario&paso=obligatoria"
    );
    assert_eq!(list_href(&url), "/admin/usuarios");
}

#[test]
fn the_crear_usuario_entry_now_says_what_it_does() {
    let crear = new_user_items().into_iter().next().unwrap();
    assert_eq!(
        (
            crear.key.as_str(),
            crear.label.as_str(),
            crear.detail.as_deref()
        ),
        (
            "crear",
            "Crear usuario",
            Some("Cargás sus datos y le elegís una contraseña.")
        )
    );
}

#[test]
fn step_one_asks_for_the_required_data_and_the_password() {
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        view! { <RequiredStep draft error=Signal::stored(None)/> }
    });
    in_order(
        &html,
        &[
            ">Completá la información obligatoria para continuar</h2>",
            ">Datos del usuario</h3>",
            ">Nombre",
            r#"placeholder="Escribí el nombre""#,
            ">Apellido",
            r#"placeholder="Escribí el apellido""#,
            ">Email",
            r#"placeholder="nombre@empresa.com""#,
            "Es su usuario para ingresar a Nexo.",
            ">Contraseña",
            r#"placeholder="Escribí una contraseña""#,
            r#"aria-label="Mostrar la contraseña""#,
            "Al menos 8 caracteres. Nexo no la envía por correo: compartila vos por un canal privado.",
            "Copiar para compartir",
        ],
    );
    assert_eq!(open_tags(&html, " required").len(), 4, "{html}");
    let password = open_tags(&html, r#"placeholder="Escribí una contraseña""#)[0];
    assert_eq!(attr(password, "type"), Some("password"));
    let copy = open_tags(&html, "Copiar para compartir");
    assert!(copy.is_empty(), "the text is the button's content");
    let button = html[..html.find("Copiar para compartir").unwrap()]
        .rfind("<button")
        .unwrap();
    assert!(
        html[button..]
            .split('>')
            .next()
            .unwrap()
            .contains("disabled"),
        "nothing to copy yet: {html}"
    );
    assert!(!html.contains("Copiada"), "{html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn step_one_says_who_has_the_email_and_that_the_password_was_copied() {
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        filled(draft);
        draft.email.set("kevin.mora@nexo.dev".into());
        draft.shown.set(true);
        draft.copied.set(Some((true, "Brisa-Lunes-42".into())));
        let message = already_registered("Kevin Mora");
        view! {
            <RequiredStep draft error=Signal::stored(Some((WizardField::Email, message)))/>
        }
    });
    in_order(
        &html,
        &[
            r#"value="kevin.mora@nexo.dev""#,
            "Ya hay un usuario con este email: Kevin Mora.",
            r#"aria-label="Ocultar la contraseña""#,
            "Copiada",
        ],
    );
    assert!(!html.contains("Es su usuario para ingresar"), "{html}");
    let email = open_tags(&html, r#"type="email""#)[0];
    assert_eq!(attr(email, "aria-invalid"), Some("true"));
    let password = open_tags(&html, r#"value="Brisa-Lunes-42""#)[0];
    assert_eq!(attr(password, "type"), Some("text"), "shown");
    assert_eq!(open_tags(&html, r#"role="status""#).len(), 1, "{html}");
    // Copied a password that changed since: no longer "Copiada".
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        filled(draft);
        draft.copied.set(Some((true, "otra-clave-1".into())));
        view! { <RequiredStep draft error=Signal::stored(None)/> }
    });
    assert!(!html.contains("Copiada"), "{html}");
}

#[test]
fn step_two_has_the_dates_and_the_phone() {
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        view! { <GeneralStep draft error=Signal::stored(None)/> }
    });
    in_order(
        &html,
        &[
            ">Información general</h2>",
            ">Información general</h3>",
            ">Datos personales</h4>",
            ">Fecha de nacimiento",
            "Se usa para el saludo de cumpleaños en Celebraciones.",
            ">Fecha de ingreso",
            r#"value="2026-12-14""#,
            "Si no la cambiás, queda la fecha de hoy.",
            ">Contacto</h4>",
            ">Celular",
            r#"placeholder="+54 9 11 1234-5678""#,
        ],
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn step_three_offers_the_company_s_positions_areas_and_people() {
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        view! { <WorkStep draft options=options() error=Signal::stored(None)/> }
    });
    in_order(
        &html,
        &[
            ">Trabajo</h2>",
            ">Puesto y equipo</h3>",
            ">Puesto",
            "Elegí un puesto",
            "Analista de RR.HH.",
            "Representante de atención",
            "Los puestos se cargan en Ajustes › Puestos.",
            ">Área",
            "Elegí un área",
            "Atención",
            "Depósito",
            ">Jefe directo",
            "Elegí una persona",
            "Diego Fuentes",
        ],
    );
    assert!(!html.contains("queda con el rol Líder"), "{html}");
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        draft.manager.set("m1".into());
        view! { <WorkStep draft options=options() error=Signal::stored(None)/> }
    });
    assert!(
        html.contains("Con esto pasa a ser parte de su equipo y Diego queda con el rol Líder."),
        "{html}"
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn the_review_shows_everything_but_the_password() {
    let html = render(|| {
        let draft = Draft::new(day(TODAY));
        filled(draft);
        draft.phone.set("+54 9 11 5832-4410".into());
        draft.position.set("p2".into());
        draft.area.set("a1".into());
        draft.manager.set("m1".into());
        view! { <ReviewStep draft options=options() on_edit=Callback::new(|_| ())/> }
    });
    in_order(
        &html,
        &[
            ">Revisión</h2>",
            "Revisá los datos antes de crear el usuario. Podés corregir cualquier sección.",
            "Estado del perfil",
            r#"aria-valuenow="90""#,
            "90 %",
            "Falta la fecha de nacimiento. Podés completarla después desde su perfil.",
            "Información obligatoria",
            "Rocío",
            "Medina",
            "rocio.medina@nexo.dev",
            r#"aria-label="Contraseña cargada, oculta""#,
            "••••••••••••",
            "Editar datos",
            "Información general",
            "Sin cargar",
            "14/12/2026",
            "+54 9 11 5832-4410",
            "Editar datos",
            "Trabajo",
        ],
    );
    assert!(
        !html.contains("Brisa-Lunes-42"),
        "never the password: {html}"
    );
    // "Trabajo" starts folded, as in the artboard.
    let toggles = open_tags(&html, "aria-expanded");
    assert_eq!(
        toggles
            .iter()
            .map(|tag| attr(tag, "aria-expanded").unwrap())
            .collect::<Vec<_>>(),
        ["true", "true", "false"],
        "{html}"
    );
    assert!(
        !html.contains("Representante de atención"),
        "folded: {html}"
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn the_profile_status_counts_what_is_filled() {
    let mut user = NewUser {
        first_name: "Rocío".into(),
        last_name: "Medina".into(),
        email: "rocio@nexo.dev".into(),
        password: "Brisa-Lunes-42".into(),
        hire_date: TODAY.into(),
        ..NewUser::default()
    };
    assert_eq!(
        profile_status(&user),
        (
            50,
            "Faltan la fecha de nacimiento, el celular, el puesto, el área y el jefe directo. \
             Podés completarlos después desde su perfil."
                .to_owned()
        )
    );
    user.phone = "+54 9 11 5832-4410".into();
    user.position_id = "p1".into();
    user.department_id = "a1".into();
    user.manager_id = "m1".into();
    assert_eq!(
        profile_status(&user),
        (
            90,
            "Falta la fecha de nacimiento. Podés completarla después desde su perfil.".to_owned()
        )
    );
    user.birth_date = "1990-05-02".into();
    user.phone.clear();
    assert_eq!(
        profile_status(&user),
        (
            90,
            "Falta el celular. Podés completarlo después desde su perfil.".to_owned()
        )
    );
    user.phone = "1".into();
    assert_eq!(
        profile_status(&user),
        (100, "El perfil está completo.".to_owned())
    );
}

#[test]
fn each_refusal_goes_to_its_step_and_field() {
    for (text, place) in [
        (
            NAMES_REQUIRED.to_owned(),
            (WizardStep::Required, WizardField::General),
        ),
        (
            EMAIL_INVALID.to_owned(),
            (WizardStep::Required, WizardField::Email),
        ),
        (
            DUPLICATE_EMAIL.to_owned(),
            (WizardStep::Required, WizardField::Email),
        ),
        (
            already_registered("Kevin Mora"),
            (WizardStep::Required, WizardField::Email),
        ),
        (
            TOO_SHORT.to_owned(),
            (WizardStep::Required, WizardField::Password),
        ),
        (
            BIRTH_DATE_INVALID.to_owned(),
            (WizardStep::General, WizardField::Birth),
        ),
        (
            HIRE_DATE_INVALID.to_owned(),
            (WizardStep::General, WizardField::Hire),
        ),
        (
            POSITION_NOT_CHOSEN.to_owned(),
            (WizardStep::Work, WizardField::Position),
        ),
        (
            AREA_NOT_CHOSEN.to_owned(),
            (WizardStep::Work, WizardField::Area),
        ),
        (
            MANAGER_NOT_CHOSEN.to_owned(),
            (WizardStep::Work, WizardField::Manager),
        ),
    ] {
        assert_eq!(refusal_place(&text), Some(place), "{text}");
    }
    assert_eq!(refusal_place("No tenés permisos para esta acción."), None);
    assert_eq!(
        refusal_place("Revisá el email."),
        None,
        "only the known ones"
    );
}

#[test]
fn the_footer_moves_through_the_steps_and_creates_from_the_first() {
    let footer = |step: WizardStep, ready: bool| {
        render(move || {
            view! {
                <WizardFooter
                    step=Signal::stored(step)
                    ready=Signal::stored(ready)
                    busy=Signal::stored(false)
                    on_cancel=Callback::new(|()| ())
                    on_back=Callback::new(|()| ())
                    on_next=Callback::new(|()| ())
                    on_create=Callback::new(|()| ())
                />
            }
        })
    };
    let button = |html: &str, text: &str| -> Option<String> {
        let at = html
            .find(&format!(">{text}</button>"))
            .or_else(|| html.find(text))?;
        let start = html[..at].rfind("<button")?;
        Some(html[start..].split('>').next().unwrap().to_owned())
    };
    // #paso-1: nothing yet.
    let html = footer(WizardStep::Required, false);
    in_order(
        &html,
        &[
            "Cancelar",
            "Completá los campos con * para seguir.",
            "Crear usuario",
            "Continuar",
        ],
    );
    assert!(!html.contains("Atrás"), "{html}");
    assert!(button(&html, "Crear usuario").unwrap().contains("disabled"));
    assert!(button(&html, "Continuar").unwrap().contains("disabled"));
    // #paso-1-listo: "Crear usuario" from the first step.
    let html = footer(WizardStep::Required, true);
    assert!(!html.contains("Completá los campos"), "{html}");
    assert!(!button(&html, "Crear usuario").unwrap().contains("disabled"));
    assert!(!button(&html, "Continuar").unwrap().contains("disabled"));
    // #paso-2: back too.
    let html = footer(WizardStep::General, true);
    in_order(&html, &["Cancelar", "Atrás", "Crear usuario", "Continuar"]);
    // #revision: no "Continuar".
    let html = footer(WizardStep::Review, true);
    in_order(&html, &["Atrás", "Crear usuario"]);
    assert!(!html.contains("Continuar"), "{html}");
}

#[test]
fn leaving_says_whose_data_is_lost() {
    assert_eq!(
        leave_text("Rocío", "Medina"),
        "Se pierden los datos que cargaste de Rocío Medina. El usuario no se crea."
    );
    assert_eq!(
        leave_text(" ", ""),
        "Se pierden los datos que cargaste. El usuario no se crea."
    );
    Owner::new().with(|| {
        let draft = Draft::new(day(TODAY));
        assert!(!draft.dirty(), "nothing typed");
        assert!(!draft.required_ok());
        draft.phone.set("1".into());
        assert!(draft.dirty());
        filled(draft);
        assert!(draft.required_ok());
        draft.first.set("  ".into());
        assert!(!draft.required_ok(), "blank is missing");
        let user = draft.user();
        assert_eq!(user.hire_date, TODAY, "today unless changed");
    });
}

#[test]
fn creating_asks_once_and_lands_each_answer() {
    Owner::new().with(|| {
        let access = AccessUi::new();
        let flow = CreateFlow::new();
        let draft = Draft::new(day(TODAY));
        assert_eq!(flow.begin(draft), None, "incomplete");
        filled(draft);
        let user = flow.begin(draft).expect("ready");
        assert_eq!(user.email, "rocio.medina@nexo.dev");
        assert!(flow.busy.get_untracked());
        assert_eq!(flow.begin(draft), None, "one at a time");
        // A refusal of the password: back to the first step, under it.
        assert_eq!(
            flow.answered(access, Err(ServerFnError::new(TOO_SHORT))),
            CreateOutcome::GoTo(WizardStep::Required)
        );
        assert_eq!(
            flow.refusal.get_untracked(),
            Some((WizardField::Password, TOO_SHORT.to_owned()))
        );
        assert!(!flow.busy.get_untracked());
        assert_eq!(access.refresh.get_untracked(), 0);
        // Any other: above the step on screen.
        flow.begin(draft).unwrap();
        assert_eq!(flow.refusal.get_untracked(), None, "a new try clears it");
        let denied = "No tenés permisos para esta acción.";
        assert_eq!(
            flow.answered(access, Err(ServerFnError::new(denied))),
            CreateOutcome::Stay
        );
        assert_eq!(
            flow.refusal.get_untracked(),
            Some((WizardField::General, denied.to_owned()))
        );
        // Created: the list is read again and the wizard closes.
        flow.begin(draft).unwrap();
        assert_eq!(flow.answered(access, Ok(Uuid::nil())), CreateOutcome::Close);
        assert_eq!(access.refresh.get_untracked(), 1);
        assert!(!flow.busy.get_untracked());
        assert_eq!(flow.refusal.get_untracked(), None);
    });
}

#[test]
fn the_review_follows_what_is_typed() {
    Owner::new().with(|| {
        let draft = Draft::new(day(TODAY));
        filled(draft);
        let status = Memo::new(move |_| profile_status(&draft.user_tracked()).0);
        assert_eq!(status.get(), 50);
        draft.phone.set("1".into());
        assert_eq!(status.get(), 60);
        draft.password.set(String::new());
        assert_eq!(status.get(), 50);
    });
    assert_eq!(min_password_help(), "Al menos 8 caracteres.");
}

//! What RR.HH.'s side of the access links renders on the server for each
//! admin state of `design/usuarios-roles-ajustes/03-invitar-y-acceso.html`
//! (`#invitar`, `#invitar-error`, `#enlace`, `#copiado`, `#recordar`,
//! `#restablecer`) and the "Nuevo usuario" menu of
//! `01-usuarios-lista.html`. The data comes in fixed; the server functions
//! are proven through HTTP in `crate::router` (`access_http`).

use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use uuid::Uuid;

use super::access_page::{
    expiry_text, invitation_text, link_url, new_user_items, remind_intro, AccessDialog,
    AccessDialogs, AccessUi, InvitationReady, InviteForm, NewUserActions, RemindRow, ResetOutcome,
    RowCopy,
};
use super::users::{Invitation, UserRow, UserState};
use crate::auth::access::LinkPurpose;
use crate::permissions::{Held, Permission};
use crate::test_support::{attr, nesting_violations, open_tags};

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn local(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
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

fn pending(first: &str, invitation: Option<Invitation>) -> UserRow {
    UserRow {
        id: Uuid::from_u128(7),
        created_at: chrono::DateTime::parse_from_rfc3339("2026-12-12T15:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc),
        first_name: first.into(),
        last_name: "Quiroga".into(),
        email: "martina.quiroga@nexo.test".into(),
        area: None,
        position: String::new(),
        hire_date: day("2026-12-15"),
        created_on: day("2026-12-12"),
        state: UserState::NotSignedIn,
        state_since: day("2026-12-12"),
        has_account: true,
        invitation,
    }
}

#[test]
fn the_new_user_menu_creates_invites_and_reminds() {
    let items: Vec<_> = new_user_items()
        .into_iter()
        .map(|item| (item.key, item.label, item.detail, item.icon))
        .collect();
    assert_eq!(
        items,
        vec![
            // Until T10c, "Crear usuario" opens the legajo form (L41).
            (
                "crear".to_owned(),
                "Crear usuario".to_owned(),
                None,
                Some(crate::ui::IconName::UserPlus)
            ),
            (
                "invitar".to_owned(),
                "Invitar usuario".to_owned(),
                Some("Generás un enlace para que elija su contraseña.".to_owned()),
                Some(crate::ui::IconName::Link)
            ),
            (
                "recordar".to_owned(),
                "Recordar ingreso".to_owned(),
                Some("Volvés a copiar el enlace de quienes no ingresaron.".to_owned()),
                Some(crate::ui::IconName::RotateCcw)
            ),
        ]
    );
}

#[test]
fn only_who_may_edit_users_gets_the_new_user_menu() {
    let menu = |held: Held| {
        render(move || {
            provide_context(held);
            view! { <NewUserActions access=AccessUi::new() creating=RwSignal::new(false)/> }
        })
    };
    let html = menu(Held::of([Permission::UsersEdit]));
    let trigger = open_tags(&html, r#"aria-haspopup="menu""#);
    assert_eq!(trigger.len(), 1, "{html}");
    assert_eq!(attr(trigger[0], "aria-expanded"), Some("false"));
    assert!(
        attr(trigger[0], "class").unwrap().contains("bg-brand-600"),
        "{html}"
    );
    in_order(
        &html,
        &[
            r#"data-icon="user-plus""#,
            "Nuevo usuario",
            r#"data-icon="chevron-down""#,
        ],
    );
    assert!(!html.contains("Invitar usuario"), "closed: {html}");
    let html = menu(Held::of([Permission::UsersView]));
    assert!(!html.contains("Nuevo usuario"), "{html}");
}

#[test]
fn the_texts_of_a_link_and_of_an_invitation() {
    assert_eq!(
        expiry_text(local("2026-12-21 18:40"), LinkPurpose::Invitation),
        "Vence el 21/12/2026 a las 18:40 (en 7 días)."
    );
    assert_eq!(
        expiry_text(local("2026-12-15 09:05"), LinkPurpose::Reset),
        "Vence el 15/12/2026 a las 09:05 (en 24 horas)."
    );
    let live = Invitation {
        expires_on: day("2026-12-19"),
        expired: false,
    };
    let gone = Invitation {
        expires_on: day("2026-12-10"),
        expired: true,
    };
    assert_eq!(
        invitation_text(Some(live)).as_deref(),
        Some("Su invitación vence el 19/12/2026")
    );
    assert_eq!(
        invitation_text(Some(gone)).as_deref(),
        Some("Su invitación venció el 10/12/2026")
    );
    assert_eq!(invitation_text(None), None);
    assert_eq!(
        link_url("https://app.nexo.test", "/invitacion/abc"),
        "https://app.nexo.test/invitacion/abc"
    );
    assert_eq!(
        remind_intro(3),
        "Estas 3 personas todavía no entraron a Nexo. Copiá un enlace nuevo y mandáselo: \
         cada vez que copiás uno, el anterior deja de funcionar. Vence a los 7 días."
    );
    assert_eq!(
        remind_intro(1),
        "Esta persona todavía no entró a Nexo. Copiá un enlace nuevo y mandáselo: \
         cada vez que copiás uno, el anterior deja de funcionar. Vence a los 7 días."
    );
    assert_eq!(
        remind_intro(0),
        "Todas las personas con usuario ya entraron a Nexo."
    );
}

#[test]
fn the_invite_form_reads_as_the_artboard() {
    let html = render(|| {
        view! {
            <InviteForm
                first=RwSignal::new(String::new())
                last=RwSignal::new(String::new())
                email=RwSignal::new(String::new())
                error=Signal::stored(None)
                email_error=Signal::stored(None)
            />
        }
    });
    in_order(
        &html,
        &[
            "Generamos un enlace para que la persona elija su contraseña y entre a Nexo. \
             Nexo no manda correos: el enlace lo compartís vos.",
            ">Nombre",
            ">Apellido",
            ">Email",
            r#"placeholder="nombre@empresa.com""#,
            "Va a ser su usuario para ingresar.",
        ],
    );
    assert_eq!(open_tags(&html, "required").len(), 3, "{html}");
    assert!(open_tags(&html, r#"type="email""#).len() == 1, "{html}");
    assert!(!html.contains("aria-invalid"), "{html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn an_email_already_used_in_the_company_says_who_has_it() {
    let message =
        "Kevin Mora ya tiene un usuario con este email. Si no puede entrar, restablecé su contraseña desde su perfil.";
    let html = render(move || {
        view! {
            <InviteForm
                first=RwSignal::new("Kevin".to_owned())
                last=RwSignal::new("Mora".to_owned())
                email=RwSignal::new("kevin.mora@nexo.dev".to_owned())
                error=Signal::stored(None)
                email_error=Signal::stored(Some(message.to_owned()))
            />
        }
    });
    assert!(html.contains(message), "{html}");
    let email = open_tags(&html, r#"type="email""#)[0];
    assert_eq!(attr(email, "aria-invalid"), Some("true"), "{html}");
    assert!(
        !html.contains("Va a ser su usuario"),
        "the error replaces the help: {html}"
    );
}

#[test]
fn the_link_is_ready_to_copy_with_its_expiry() {
    let html = render(|| {
        view! {
            <InvitationReady
                name="Martina Quiroga".to_owned()
                first_name="Martina".to_owned()
                url="https://app.nexo.test/invitacion/k7Qm".to_owned()
                expires_local=local("2026-12-21 18:40")
            />
        }
    });
    in_order(
        &html,
        &[
            "Listo: Martina Quiroga quedó invitada",
            "Aparece en Usuarios como «Sin ingresar» hasta que elija su contraseña.",
            "Enlace de invitación",
            r#"value="https://app.nexo.test/invitacion/k7Qm""#,
            "Copiar enlace",
            "Vence el 21/12/2026 a las 18:40 (en 7 días).",
            "Mandáselo por el canal que uses con Martina. Quien tenga el enlace puede elegir \
             la contraseña de esta cuenta: no lo compartas en grupos.",
        ],
    );
    let field = open_tags(&html, r#"value="https://app.nexo.test/invitacion/k7Qm""#)[0];
    assert!(field.contains("readonly"), "{field}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn a_reset_link_while_it_comes_when_it_came_and_when_it_was_refused() {
    let outcome = |value: Option<Result<(String, NaiveDateTime), String>>| {
        render(move || {
            view! { <ResetOutcome first_name="Iván".to_owned() outcome=Signal::stored(value)/> }
        })
    };
    let html = outcome(None);
    assert!(html.contains("Generando el enlace…"), "{html}");
    let html = outcome(Some(Ok((
        "https://app.nexo.test/restablecer/Zp4w".to_owned(),
        local("2026-12-15 18:40"),
    ))));
    in_order(
        &html,
        &[
            "Con este enlace Iván elige una contraseña nueva. Hasta que lo use, sigue entrando con la actual.",
            "Enlace para restablecer",
            r#"value="https://app.nexo.test/restablecer/Zp4w""#,
            "Copiar enlace",
            "Vence el 15/12/2026 a las 18:40 (en 24 horas).",
            "Nexo no manda correos: compartí el enlace solo con Iván, por un canal privado.",
        ],
    );
    let html = outcome(Some(Err(
        "La persona está desactivada: reactivala antes de darle acceso.".to_owned(),
    )));
    assert!(
        html.contains("La persona está desactivada: reactivala antes de darle acceso."),
        "{html}"
    );
    assert!(!html.contains("Enlace para restablecer"), "{html}");
}

#[test]
fn each_reminder_row_says_where_its_invitation_stands() {
    let row = |invitation, copy| {
        render(move || {
            view! { <RemindRow row=pending("Martina", invitation) copy/> }
        })
    };
    let live = Some(Invitation {
        expires_on: day("2026-12-19"),
        expired: false,
    });
    let html = row(live, RowCopy::Idle);
    in_order(
        &html,
        &[
            "Martina Quiroga",
            "Su invitación vence el 19/12/2026",
            "Copiar enlace nuevo",
        ],
    );
    // #recordar, Valentina Paz: copied, with the new expiry.
    let html = row(
        live,
        RowCopy::Copied {
            expires_on: day("2026-12-21"),
        },
    );
    in_order(
        &html,
        &["Enlace nuevo copiado. Vence el 21/12/2026.", "Copiado"],
    );
    assert_eq!(open_tags(&html, r#"role="status""#).len(), 1, "{html}");
    // Without the clipboard: the link stays to select it.
    let html = row(
        live,
        RowCopy::Manual {
            url: "https://app.nexo.test/invitacion/b2".to_owned(),
            expires_on: day("2026-12-21"),
        },
    );
    let field = open_tags(&html, r#"value="https://app.nexo.test/invitacion/b2""#);
    assert_eq!(field.len(), 1, "{html}");
    assert!(field[0].contains("readonly"), "{html}");
    assert!(html.contains("Vence el 21/12/2026."), "{html}");
    let html = row(live, RowCopy::Failed("El legajo no existe.".to_owned()));
    assert!(html.contains("El legajo no existe."), "{html}");
}

#[test]
fn the_dialogs_open_from_their_state_as_dialogs() {
    let open = |dialog: AccessDialog| {
        render(move || {
            let access = AccessUi::new();
            access.dialog.set(Some(dialog));
            view! { <AccessDialogs access/> }
        })
    };
    let html = open(AccessDialog::Invite);
    let dialog = open_tags(&html, r#"aria-modal="true""#);
    assert_eq!(dialog.len(), 1, "{html}");
    assert_eq!(attr(dialog[0], "role"), Some("dialog"));
    in_order(
        &html,
        &[">Invitar usuario</h2>", "Cancelar", "Generar enlace"],
    );
    // The reminder of one person (her row's "Copiar enlace de nuevo").
    let html = open(AccessDialog::Remind(Some(pending(
        "Martina",
        Some(Invitation {
            expires_on: day("2026-12-10"),
            expired: true,
        }),
    ))));
    in_order(
        &html,
        &[
            ">Recordar ingreso</h2>",
            "Esta persona todavía no entró a Nexo.",
            "Martina Quiroga",
            "Su invitación venció el 10/12/2026",
            "Copiar enlace nuevo",
            "Listo",
        ],
    );
    // A reset, while its link comes.
    let html = open(AccessDialog::Reset {
        id: Uuid::from_u128(9),
        name: "Iván Luna".to_owned(),
        first_name: "Iván".to_owned(),
    });
    in_order(
        &html,
        &[
            ">Restablecer la contraseña de Iván Luna</h2>",
            "Generando el enlace…",
            "Listo",
        ],
    );
    // Closed: nothing.
    let html = render(|| view! { <AccessDialogs access=AccessUi::new()/> });
    assert!(!html.contains("aria-modal"), "{html}");
}

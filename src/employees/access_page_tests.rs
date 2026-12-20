//! What RR.HH.'s side of the access links renders on the server for each
//! admin state of `design/usuarios-roles-ajustes/03-invitar-y-acceso.html`
//! (`#invitar`, `#invitar-error`, `#enlace`, `#copiado`, `#recordar`,
//! `#restablecer`) and the "Nuevo usuario" menu of
//! `01-usuarios-lista.html`. The data comes in fixed; the server functions
//! are proven through HTTP in `crate::router` (`access_http`).

use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use uuid::Uuid;

use super::access::already_has_user;
use super::access_page::{
    expiry_text, invitation_text, invite_refusal_field, link_url, new_user_items, remind_intro,
    renewed, row_dialog, AccessDialog, AccessDialogs, AccessUi, InvitationReady, InviteField,
    InviteForm, InviteState, InviteStep, NewUserActions, RemindList, RemindRow, RemindState,
    ResetOutcome, RowCopy,
};
use super::users::{Invitation, UserRow, UserState, UsersPage};
use super::{DUPLICATE_EMAIL, EMAIL_INVALID, NAMES_REQUIRED};
use crate::auth::access::IssuedLink;
use crate::auth::access::LinkPurpose;
use crate::permissions::{Held, Permission};
use crate::test_support::{attr, nesting_violations, open_tags};
use leptos_router::components::Router;
use leptos_router::location::RequestUrl;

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
            // T10c: the create-user wizard.
            (
                "crear".to_owned(),
                "Crear usuario".to_owned(),
                Some("Cargás sus datos y le elegís una contraseña.".to_owned()),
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
            provide_context(RequestUrl::new("/admin/usuarios"));
            view! {
                <Router>
                    <NewUserActions access=AccessUi::new()/>
                </Router>
            }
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
    assert!(!html.contains("<input"), "{html}");
    // The new link arrives: shown with its own copy button, so the click
    // that copies is a gesture of its own (Safari).
    let ready = |copied| RowCopy::Ready {
        url: "https://app.nexo.test/invitacion/b2".to_owned(),
        expires_on: day("2026-12-21"),
        copied,
    };
    let html = row(live, ready(false));
    in_order(
        &html,
        &[
            "Enlace nuevo listo. Vence el 21/12/2026.",
            r#"value="https://app.nexo.test/invitacion/b2""#,
            "Copiar enlace</button>",
        ],
    );
    let field = open_tags(&html, r#"value="https://app.nexo.test/invitacion/b2""#);
    assert!(field[0].contains("readonly"), "{html}");
    // Its live region is already there: copying changes what it says.
    assert_eq!(open_tags(&html, r#"role="status""#).len(), 1, "{html}");
    assert!(
        !html.contains("Copiar enlace nuevo"),
        "no second link: {html}"
    );
    // #recordar, Valentina Paz: copied, with the new expiry.
    let html = row(live, ready(true));
    in_order(
        &html,
        &[
            "Enlace nuevo copiado. Vence el 21/12/2026.",
            "Copiado</button>",
        ],
    );
    assert_eq!(open_tags(&html, r#"role="status""#).len(), 1, "{html}");
    let html = row(live, RowCopy::Failed("El legajo no existe.".to_owned()));
    in_order(&html, &["El legajo no existe.", "Copiar enlace nuevo"]);
}

#[test]
fn a_renewal_shows_the_link_and_reads_the_list_again() {
    Owner::new().with(|| {
        let access = AccessUi::new();
        let state = RwSignal::new(RowCopy::Busy);
        renewed(state, Some(access), Ok(issued("/invitacion/b2")));
        assert_eq!(access.refresh.get_untracked(), 1);
        assert_eq!(
            state.get_untracked(),
            RowCopy::Ready {
                url: "/invitacion/b2".to_owned(),
                expires_on: day("2026-12-21"),
                copied: false,
            }
        );
        renewed(
            state,
            Some(access),
            Err(ServerFnError::new("El legajo no existe.")),
        );
        assert_eq!(
            access.refresh.get_untracked(),
            1,
            "a refusal changes nothing"
        );
        assert_eq!(
            state.get_untracked(),
            RowCopy::Failed("El legajo no existe.".to_owned())
        );
    });
}

/// A link as the server issues it.
fn issued(path: &str) -> IssuedLink {
    IssuedLink {
        employee_id: Uuid::from_u128(7),
        path: path.to_owned(),
        expires_at: chrono::DateTime::parse_from_rfc3339("2026-12-21T21:40:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc),
        expires_local: local("2026-12-21 18:40"),
    }
}

#[test]
fn an_invitation_answer_lands_where_it_belongs() {
    Owner::new().with(|| {
        let access = AccessUi::new();
        let form = InviteState::new();
        form.first.set(" Martina ".to_owned());
        form.last.set("Quiroga".to_owned());
        let step = RwSignal::new(InviteStep::Busy);
        // The e-mail of someone of the company: under the e-mail, the list
        // as it was.
        form.answered(
            access,
            step,
            Err(ServerFnError::new(already_has_user("Kevin Mora"))),
        );
        assert_eq!(access.refresh.get_untracked(), 0);
        assert_eq!(step.get_untracked(), InviteStep::Form);
        assert_eq!(
            form.email_error.get_untracked(),
            Some(already_has_user("Kevin Mora"))
        );
        assert_eq!(form.error.get_untracked(), None);
        form.answered(access, step, Err(ServerFnError::new(NAMES_REQUIRED)));
        assert_eq!(form.error.get_untracked().as_deref(), Some(NAMES_REQUIRED));
        // Invited: the link is ready and the list is read again.
        form.answered(access, step, Ok(issued("/invitacion/k7")));
        assert_eq!(access.refresh.get_untracked(), 1);
        assert_eq!(step.get_untracked(), InviteStep::Done);
        let ready = form.ready.get_untracked().unwrap();
        assert_eq!(
            (
                ready.name.as_str(),
                ready.first_name.as_str(),
                ready.url.as_str()
            ),
            ("Martina Quiroga", "Martina", "/invitacion/k7")
        );
    });
}

#[test]
fn only_the_known_email_refusals_go_under_the_email() {
    for text in [
        EMAIL_INVALID.to_owned(),
        DUPLICATE_EMAIL.to_owned(),
        already_has_user("Kevin Mora"),
    ] {
        assert_eq!(invite_refusal_field(&text), InviteField::Email, "{text}");
    }
    for text in [
        NAMES_REQUIRED,
        "No tenés permisos para esta acción.",
        // Mentioning an e-mail does not make it one of them.
        "Revisá el email y probá de nuevo.",
    ] {
        assert_eq!(invite_refusal_field(text), InviteField::General, "{text}");
    }
}

#[test]
fn each_row_menu_entry_opens_its_dialog_with_that_row() {
    let row = pending("Martina", None);
    assert_eq!(
        row_dialog("restablecer", &row),
        Some(AccessDialog::Reset {
            id: row.id,
            name: "Martina Quiroga".to_owned(),
            first_name: "Martina".to_owned(),
        })
    );
    assert_eq!(
        row_dialog("enlace", &row),
        Some(AccessDialog::Remind(Some(row.clone())))
    );
    for other in ["perfil", "desactivar", "reactivar", "otra"] {
        assert_eq!(row_dialog(other, &row), None, "{other}");
    }
}

/// A page of the reminder: `rows` of `total`.
fn reminder_page(rows: Vec<UserRow>, total: u64) -> UsersPage {
    UsersPage {
        rows,
        total,
        today: day("2026-12-14"),
    }
}

fn numbered(n: u128, first: &str) -> UserRow {
    UserRow {
        id: Uuid::from_u128(n),
        ..pending(first, None)
    }
}

#[test]
fn a_failed_page_keeps_the_rows_shown_and_offers_to_try_it_again() {
    let html = render(|| {
        let state = RemindState::new(None);
        state.loaded(reminder_page(
            vec![numbered(1, "Ana"), numbered(2, "Bea")],
            3,
        ));
        let after = state
            .rows
            .with_untracked(|rows| rows.last().map(UserRow::cursor));
        state.refused(after, "No pudimos completar la acción.".to_owned());
        view! { <RemindList state access=AccessUi::new() on_fetch=Callback::new(|_| ())/> }
    });
    in_order(
        &html,
        &[
            "Estas 3 personas todavía no entraron a Nexo.",
            "Ana Quiroga",
            "Bea Quiroga",
            "No pudimos completar la acción.",
            "Reintentar",
        ],
    );
    assert!(!html.contains("Cargar más"), "{html}");
    // A later page with another count joins the rows already there.
    let html = render(|| {
        let state = RemindState::new(None);
        state.loaded(reminder_page(
            vec![numbered(1, "Ana"), numbered(2, "Bea")],
            3,
        ));
        state.refused(None, "x".to_owned());
        state.loaded(reminder_page(vec![numbered(3, "Cata")], 4));
        view! { <RemindList state access=AccessUi::new() on_fetch=Callback::new(|_| ())/> }
    });
    in_order(
        &html,
        &[
            "Estas 4 personas",
            "Ana Quiroga",
            "Bea Quiroga",
            "Cata Quiroga",
            "Cargar más",
        ],
    );
    assert!(!html.contains("Reintentar"), "{html}");
    // The first page failed: nothing to keep, the error and its retry.
    let html = render(|| {
        let state = RemindState::new(None);
        state.refused(None, "No pudimos completar la acción.".to_owned());
        view! { <RemindList state access=AccessUi::new() on_fetch=Callback::new(|_| ())/> }
    });
    in_order(&html, &["No pudimos completar la acción.", "Reintentar"]);
    assert!(!html.contains("todavía no"), "{html}");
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

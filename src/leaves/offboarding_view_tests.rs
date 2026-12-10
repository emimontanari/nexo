//! The confirmation of a deactivation in the legajo form (S6 of
//! `odd/tasks/vacaciones-periodo-lct.md`): nothing deactivates without it,
//! and it says how much future leave goes away.

use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::offboarding::{confirmation_text, FutureLeave};
use super::offboarding_view::{DeactivateLegajo, DeactivateState};
use crate::employees::DeactivateEmployee;
use crate::test_support::{attr, nesting_violations, open_tags};

/// The block of legajo `id`, with the confirmation open (`confirm`) and
/// `answer` as the count the server gave.
fn render(id: Uuid, confirm: bool, answer: Option<(Uuid, Result<FutureLeave, String>)>) -> String {
    Owner::new().with(move || {
        let state = DeactivateState::new();
        state.confirm.set(confirm);
        state.answer.set(answer);
        let action = ServerAction::<DeactivateEmployee>::new();
        view! { <DeactivateLegajo id action state/> }
            .into_view()
            .to_html()
    })
}

/// The forms that post to the deactivation.
fn deactivating_forms(html: &str) -> usize {
    open_tags(html, "<form")
        .iter()
        .filter(|tag| attr(tag, "action") == Some(DeactivateEmployee::PATH))
        .count()
}

/// The opening tag of the button labelled `label`.
fn button<'a>(html: &'a str, label: &str) -> &'a str {
    let end = html
        .find(&format!(">{label}</button>"))
        .unwrap_or_else(|| panic!("{label}: {html}"));
    let start = html[..end].rfind("<button").unwrap();
    &html[start..=end]
}

/// Whether the opening tag `tag` carries the `disabled` attribute (not a
/// `disabled:` class).
fn disabled(tag: &str) -> bool {
    tag.contains(r#" disabled="""#) || tag.contains(" disabled>") || tag.contains(" disabled ")
}

fn leave(approved: i64, pending: i64) -> FutureLeave {
    FutureLeave { pending, approved }
}

#[test]
fn deactivating_takes_a_confirmation_first() {
    let id = Uuid::new_v4();
    let html = render(id, false, None);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    // Only a button that asks: nothing posts to the deactivation.
    let ask = button(&html, "Desactivar legajo");
    assert_eq!(attr(ask, "type"), Some("button"), "{ask}");
    assert_eq!(deactivating_forms(&html), 0, "{html}");
    assert!(!html.contains("Sí, desactivar"), "{html}");
    assert!(!html.contains("¿Desactivar este legajo?"), "{html}");
}

#[test]
fn the_confirmation_waits_for_the_count() {
    let id = Uuid::new_v4();
    // Loading, or an answer about another legajo: not yet.
    for answer in [None, Some((Uuid::new_v4(), Ok(leave(1, 0))))] {
        let html = render(id, true, answer);
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert!(html.contains(">¿Desactivar este legajo?</p>"), "{html}");
        assert!(!html.contains("Se va a cancelar"), "{html}");
        let confirm = button(&html, "Sí, desactivar");
        assert_eq!(attr(confirm, "type"), Some("submit"));
        assert!(disabled(confirm), "{confirm}");
        assert!(!disabled(button(&html, "Volver")));
        assert!(!html.contains(">Desactivar legajo</button>"), "{html}");
    }
    // A failed count: its message, and still no way to confirm.
    let html = render(id, true, Some((id, Err("No tenés permisos.".into()))));
    assert!(html.contains(">No tenés permisos.</p>"), "{html}");
    assert!(disabled(button(&html, "Sí, desactivar")));
}

#[test]
fn the_confirmation_says_how_much_leave_is_cancelled() {
    let id = Uuid::new_v4();
    let undo = "y sus fechas quedan libres. Podés reactivar el legajo después, pero estas \
                solicitudes no se restauran.";
    for (future, text) in [
        (leave(0, 0), "No tiene solicitudes de licencia futuras.".to_owned()),
        (
            leave(1, 0),
            format!("Se va a cancelar 1 solicitud de licencia futura (1 aprobada, 0 pendientes) {undo}"),
        ),
        (
            leave(0, 1),
            format!("Se va a cancelar 1 solicitud de licencia futura (0 aprobadas, 1 pendiente) {undo}"),
        ),
        (
            leave(2, 1),
            format!("Se van a cancelar 3 solicitudes de licencia futuras (2 aprobadas, 1 pendiente) {undo}"),
        ),
        (
            leave(1, 4),
            format!("Se van a cancelar 5 solicitudes de licencia futuras (1 aprobada, 4 pendientes) {undo}"),
        ),
    ] {
        assert_eq!(confirmation_text(&future), text);
        let html = render(id, true, Some((id, Ok(future))));
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert!(html.contains(&format!(">{text}</p>")), "{text}: {html}");
        // Now it can be confirmed, through the deactivation's own form.
        let confirm = button(&html, "Sí, desactivar");
        assert!(!disabled(confirm), "{confirm}");
        assert_eq!(deactivating_forms(&html), 1, "{html}");
        let hidden = open_tags(&html, r#"name="id""#)[0];
        assert_eq!(attr(hidden, "value"), Some(id.to_string().as_str()));
    }
}

#[test]
fn a_refused_deactivation_says_why_and_cannot_be_confirmed() {
    let id = Uuid::new_v4();
    for reason in [
        "No podés desactivar tu propio legajo. Pedile a otra persona de Recursos Humanos que lo haga.",
        "No se puede desactivar: es la única cuenta de administración activa de la empresa.",
    ] {
        let html = render(id, true, Some((id, Err(reason.into()))));
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert!(html.contains(&format!(">{reason}</p>")), "{html}");
        assert!(!html.contains("Se va a cancelar"), "{html}");
        assert!(disabled(button(&html, "Sí, desactivar")), "{html}");
        assert!(!disabled(button(&html, "Volver")));
    }
}

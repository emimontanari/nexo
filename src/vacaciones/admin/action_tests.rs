//! The page's actions: menu keys map to actions in one place and an
//! unknown key does nothing (never a delete); a failed save sends the
//! focus to the field the error is about.

use leptos::prelude::*;
use uuid::Uuid;

use super::editor::{EditorState, LeaveTypeEditor};
use super::errors::error_focus;
use super::page::{menu_items, on_menu, CatalogAction, CatalogState};
use super::types::{
    AdminLeaveType, ICON_INVALID, LAST_ACTIVE, NAME_REQUIRED, NAME_TAKEN, NAME_TOO_LONG, NOT_FOUND,
};
use crate::test_support::open_tags;

fn kind(name: &str, icon: &str, deducts: bool, archived: bool, requests: i64) -> AdminLeaveType {
    AdminLeaveType {
        unit: String::new(),
        id: Uuid::new_v4(),
        name: name.into(),
        icon: icon.into(),
        deducts_balance: deducts,
        archived,
        requests,
        approved_requests: requests / 2,
        policy_description: None,
        code: String::new(),
        visible: true,
        cap_level: "off".into(),
        cap_amount: None,
        no_effect: false,
    }
}

/// The open editor for a new type, with `name` typed.
fn editor(name: &str) -> String {
    let name = name.to_owned();
    Owner::new().with(move || {
        let state = EditorState::new();
        state.open_new();
        state.name.set(name);
        let refresh = RwSignal::new(0);
        view! { <LeaveTypeEditor state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn menu_keys_map_to_actions_and_an_unknown_key_never_deletes() {
    // Every key a menu can send maps to an action, and none to the delete.
    for archived in [false, true] {
        for requests in [0, 3] {
            for last in [false, true] {
                let kind = kind("Mudanza", "house", false, archived, requests);
                for item in menu_items(&kind, last) {
                    let action = CatalogAction::from_key(&item.key);
                    assert!(action.is_some(), "{}", item.key);
                    assert_ne!(action, Some(CatalogAction::Delete), "{}", item.key);
                }
            }
        }
    }
    assert_eq!(
        CatalogAction::from_key("eliminar"),
        Some(CatalogAction::AskDelete)
    );
    for key in [
        "",
        "borrar",
        "delete",
        "Eliminar",
        "eliminar ",
        "confirmar",
        "sí",
    ] {
        assert_eq!(CatalogAction::from_key(key), None, "{key:?}");
    }

    // Chosen on a card: an unknown key changes nothing and sends nothing;
    // "Eliminar" only asks for confirmation; "Editar" opens the editor.
    Owner::new().with(|| {
        let state = CatalogState::new();
        let unused = kind("Mudanza", "house", false, false, 0);
        for key in ["", "borrar", "delete", "Eliminar"] {
            on_menu(state, &unused, key);
            assert_eq!(state.confirm_delete.get_untracked(), None, "{key:?}");
            assert!(!state.busy.get_untracked(), "{key:?}: nothing sent");
            assert_eq!(state.generation.get_untracked(), 0, "{key:?}");
            assert!(!state.editor.open.get_untracked(), "{key:?}");
        }
        on_menu(state, &unused, "eliminar");
        assert_eq!(state.confirm_delete.get_untracked(), Some(unused.id));
        assert!(!state.busy.get_untracked(), "asking deletes nothing");
        on_menu(state, &unused, "editar");
        assert!(state.editor.open.get_untracked());
        assert_eq!(state.editor.name.get_untracked(), "Mudanza");
    });
}

#[test]
fn a_failed_save_sends_the_focus_to_the_field_in_error() {
    let html = editor("Vacaciones");
    // Each target exists in the open drawer and is focusable.
    for (message, target) in [
        (NAME_TAKEN, "#licencia-nombre"),
        (NAME_REQUIRED, "#licencia-nombre"),
        (NAME_TOO_LONG, "#licencia-nombre"),
        (ICON_INVALID, r#"input[name="licencia-icono"]:checked"#),
        (NOT_FOUND, r#"#licencia-editor button[type="submit"]"#),
        (LAST_ACTIVE, r#"#licencia-editor button[type="submit"]"#),
    ] {
        assert_eq!(error_focus(message), target, "{message}");
    }
    assert_eq!(open_tags(&html, r#"id="licencia-nombre""#).len(), 1);
    assert_eq!(open_tags(&html, r#"id="licencia-editor""#).len(), 1);
    let submit = open_tags(&html, r#"type="submit""#);
    assert_eq!(submit.len(), 1);
    assert!(submit[0].starts_with("<button"), "{submit:?}");
}

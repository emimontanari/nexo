//! The policy description of a leave type in the admin catalog (S7 of
//! `odd/tasks/licencias-referencia.md`): optional, up to 1000 characters,
//! blank stored as NULL, admin only and scoped to the caller's company,
//! edited from the type's drawer.

use axum::http::StatusCode;
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::super::tests::{app, form_body, login, org_b, post, type_id, user_with_legajo};
use super::db_tests::{catalog_rows, input, said};
use super::editor::{EditorState, LeaveTypeEditor};
use super::server::ssr as catalog;
use super::server::UpdateLeaveType;
use super::types::{AdminLeaveType, DESCRIPTION_TOO_LONG, NOT_FOUND};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

/// The stored description of type `id`.
async fn stored(pool: &sqlx::PgPool, id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT policy_description FROM leave_types WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_description_is_saved_trimmed_blanked_to_null_and_capped(pool: sqlx::PgPool) {
    let mut with_text = input("Mudanza", "house", false);
    with_text.policy_description = "  Dos días por mudanza.\nCon aviso previo.  ".into();
    let id = catalog::create(&pool, DEMO_ORG_ID, &with_text)
        .await
        .unwrap();
    let text = Some("Dos días por mudanza.\nCon aviso previo.".to_owned());
    assert_eq!(stored(&pool, id).await, text);
    let listed = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    let listed = listed.iter().find(|kind| kind.id == id).unwrap();
    assert_eq!(listed.policy_description, text);

    // Over 1000 characters is refused and nothing changes; 1000 fit.
    let before = catalog_rows(&pool).await;
    let mut long = input("Mudanza", "house", false);
    long.policy_description = format!("{}a", "á".repeat(1000));
    let refused = catalog::update(&pool, DEMO_ORG_ID, &id.to_string(), &long).await;
    assert_eq!(said(refused), DESCRIPTION_TOO_LONG);
    assert_eq!(stored(&pool, id).await, text);
    assert_eq!(catalog_rows(&pool).await, before);
    long.policy_description = "á".repeat(1000);
    catalog::update(&pool, DEMO_ORG_ID, &id.to_string(), &long)
        .await
        .unwrap();
    assert_eq!(stored(&pool, id).await, Some("á".repeat(1000)));

    // Blank is NULL.
    let mut blank = input("Mudanza", "house", false);
    blank.policy_description = " \n\t ".into();
    catalog::update(&pool, DEMO_ORG_ID, &id.to_string(), &blank)
        .await
        .unwrap();
    assert_eq!(stored(&pool, id).await, None);

    // Another company cannot touch it.
    let (other, ..) = org_b(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let seeded = stored(&pool, vacation).await;
    assert!(seeded.is_some());
    let mut theirs = input("Vacaciones", "tree-palm", true);
    theirs.policy_description = "Texto B".into();
    let refused = catalog::update(&pool, other, &vacation.to_string(), &theirs).await;
    assert_eq!(said(refused), NOT_FOUND);
    assert_eq!(stored(&pool, vacation).await, seeded);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_saves_a_description(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    let app = app(pool.clone());
    // `permiso` has no seeded text (the test catalog is the legacy one).
    let id = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    let id_text = id.to_string();
    let body = form_body(&[
        ("id", id_text.as_str()),
        ("input[name]", "Permiso especial"),
        ("input[icon]", "briefcase"),
        ("input[unit]", "days"),
        ("input[deducts_balance]", "false"),
        ("input[policy_description]", "Hasta 10 días por año."),
    ]);
    let leader = login(&app, "lider@nexo.test").await;
    let (status, _, text) = post(&app, UpdateLeaveType::PATH, &body, Some(&leader)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        text.contains("No tenés permisos para esta acción."),
        "{text}"
    );
    assert_eq!(stored(&pool, id).await, None);

    let admin = login(&app, "admin@nexo.test").await;
    let (status, _, text) = post(&app, UpdateLeaveType::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        stored(&pool, id).await,
        Some("Hasta 10 días por año.".to_owned())
    );
}

fn editing(description: Option<&str>) -> AdminLeaveType {
    AdminLeaveType {
        id: Uuid::new_v4(),
        name: "Licencia por Paternidad".into(),
        icon: "baby".into(),
        unit: "days".into(),
        deducts_balance: false,
        archived: false,
        requests: 0,
        approved_requests: 0,
        policy_description: description.map(str::to_owned),
        code: String::new(),
        visible: true,
        cap_level: "off".into(),
        cap_amount: None,
        no_effect: false,
    }
}

/// The open editor on `kind`, with the description then set to `typed`.
fn editor(kind: AdminLeaveType, typed: Option<String>) -> String {
    Owner::new().with(move || {
        let state = EditorState::new();
        state.open_edit(kind);
        if let Some(typed) = typed {
            state.description.set(typed);
        }
        let refresh = RwSignal::new(0);
        view! { <LeaveTypeEditor state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_editor_has_an_optional_description_with_its_counter() {
    let html = editor(editing(Some("Dos días corridos.")), None);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(html.contains("Descripción de la política"), "{html}");
    let area = open_tags(&html, r#"id="licencia-descripcion""#);
    assert_eq!(area.len(), 1, "{html}");
    assert!(area[0].starts_with("<textarea"), "{}", area[0]);
    assert_eq!(attr(area[0], "maxlength"), Some("1000"));
    assert!(html.contains("Dos días corridos.</textarea>"), "{html}");
    assert!(html.contains(">18/1000</p>"), "{html}");
    assert!(!html.contains(DESCRIPTION_TOO_LONG), "{html}");

    // Over the limit: the inline error, and the save is disabled.
    let html = editor(editing(None), Some("a".repeat(1001)));
    assert!(html.contains(DESCRIPTION_TOO_LONG), "{html}");
    let submit = open_tags(&html, r#"type="submit""#);
    assert!(submit[0].contains("disabled"), "{}", submit[0]);
}

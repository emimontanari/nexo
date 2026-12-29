//! The leave-type admin through the real router: every server fn is admin
//! only (signed out, leader and collaborator are refused and nothing is
//! written), the console page `/admin/vacaciones` is served to admins
//! only, and "Mis vacaciones" draws each type's icon (S4).

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;

use super::super::tests::{app, form_body, login, page, post, region, type_id, user_with_legajo};
use super::db_tests::catalog_rows;
use super::server::{
    AdminLeaveTypes, ArchiveLeaveType, CreateLeaveType, DeleteLeaveType, UnarchiveLeaveType,
    UpdateLeaveType,
};
use super::types::NAME_TAKEN;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

/// One call to every catalog endpoint, with a well-formed body.
fn every_call(id: &str) -> Vec<(&'static str, String)> {
    let fields = |prefix: &str| {
        vec![
            (format!("{prefix}[name]"), "Mudanza".to_string()),
            (format!("{prefix}[icon]"), "house".to_string()),
            (format!("{prefix}[deducts_balance]"), "true".to_string()),
        ]
    };
    let encode = |pairs: Vec<(String, String)>| {
        let refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        form_body(&refs)
    };
    let mut update = vec![("id".to_string(), id.to_string())];
    update.extend(fields("input"));
    vec![
        (AdminLeaveTypes::PATH, String::new()),
        (CreateLeaveType::PATH, encode(fields("input"))),
        (UpdateLeaveType::PATH, encode(update)),
        (ArchiveLeaveType::PATH, form_body(&[("id", id)])),
        (UnarchiveLeaveType::PATH, form_body(&[("id", id)])),
        (DeleteLeaveType::PATH, form_body(&[("id", id)])),
    ]
}

#[sqlx::test(migrations = "./migrations")]
async fn every_catalog_server_fn_refuses_non_admins(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let id = type_id(&pool, DEMO_ORG_ID, "permiso").await.to_string();
    let before = catalog_rows(&pool).await;

    let leader = login(&app, "lider@nexo.test").await;
    let employee = login(&app, "colab@nexo.test").await;
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(employee.as_str()), DENIED),
    ] {
        for (path, body) in every_call(&id) {
            let (status, _, text) = post(&app, path, &body, session).await;
            assert_eq!(
                status,
                crate::refusals::status_of(expected),
                "{path}: {text}"
            );
            assert!(text.contains(expected), "{path} as {session:?}: {text}");
            assert!(
                !text.contains("Permiso especial"),
                "{path}: leaks the catalog"
            );
        }
    }
    assert_eq!(catalog_rows(&pool).await, before, "nothing written");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_manages_the_catalog_through_the_endpoints(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;

    let body = form_body(&[
        ("input[name]", "Mudanza"),
        ("input[icon]", "house"),
        ("input[deducts_balance]", "true"),
    ]);
    let (status, _, text) = post(&app, CreateLeaveType::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, _, text) = post(&app, CreateLeaveType::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(text.contains(NAME_TAKEN), "{text}");

    let (status, _, text) = post(&app, AdminLeaveTypes::PATH, "", Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    for expected in [
        r#""name":"Mudanza""#,
        r#""icon":"house""#,
        r#""deducts_balance":true"#,
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let (code, deducts): (String, bool) = sqlx::query_as(
        "SELECT code, deducts_balance FROM leave_types WHERE tenant_id = $1 AND name = 'Mudanza'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((code.as_str(), deducts), ("mudanza", true));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_console_page_lists_the_types_for_admins_only(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());

    let admin = login(&app, "admin@nexo.test").await;
    let (status, body) = page(&app, "/admin/vacaciones", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(r#"data-shell="admin""#), "admin shell");
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert_eq!(
        body.matches("<main").count(),
        2,
        "the app's and the shell's"
    );
    assert_eq!(body.matches("<aside").count(), 1, "only the sidebar");
    let grid = region(&body, r#"data-licencias="grilla""#);
    let cards = open_tags(grid, "data-leave-type=");
    assert_eq!(cards.len(), 3, "{grid}");
    for (name, icon) in [
        ("Vacaciones", "tree-palm"),
        ("Permiso especial", "briefcase"),
        ("Enfermedad", "stethoscope"),
    ] {
        let card = region(grid, &format!(r#"data-leave-type="{name}""#));
        assert!(card.contains(&format!(r#"data-icon="{icon}""#)), "{card}");
    }
    assert!(body.contains(">Tipos de licencia</h2>"), "section title");
    assert!(body.contains("Nuevo tipo"), "primary action");
    // The console nav marks the section as current.
    let current = open_tags(&body, r#"aria-current="page""#);
    assert!(
        current
            .iter()
            .any(|tag| attr(tag, "href") == Some("/admin/vacaciones")),
        "{current:?}"
    );

    for email in ["lider@nexo.test", "colab@nexo.test"] {
        let session = login(&app, email).await;
        let (status, body) = page(&app, "/admin/vacaciones", &session).await;
        assert_eq!(status, StatusCode::OK, "{email}");
        assert!(body.contains(DENIED), "{email}: denied notice");
        assert!(!body.contains(r#"data-licencias="grilla""#), "{email}");
        assert!(!body.contains(r#"data-shell="admin""#), "{email}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn balance_cards_in_mis_vacaciones_draw_the_type_icon(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    sqlx::query("UPDATE leave_types SET icon = 'baby' WHERE tenant_id = $1 AND code = 'permiso'")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "colab@nexo.test").await;
    let (status, body) = page(&app, "/panel/vacaciones", &session).await;
    assert_eq!(status, StatusCode::OK);
    let track = region(&body, r#"data-vacaciones="saldos""#);
    for (code, icon) in [
        ("vacaciones", "tree-palm"),
        ("permiso", "baby"),
        ("enfermedad", "stethoscope"),
    ] {
        let card = region(track, &format!(r#"data-balance="{code}""#));
        assert!(
            card.contains(&format!(r#"data-icon="{icon}""#)),
            "{code}: {card}"
        );
        assert!(
            !card.contains(r#"data-icon="calendar-days""#),
            "{code}: {card}"
        );
    }
}

//! The "Planillas" tab and its server fns through the real router: admins
//! only, the tab is deep-linkable, and a file of up to 1 MB reaches the
//! server's own limit (sent as JSON), which answers with its message.

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use leptos::server_fn::ServerFn;
use tower::ServiceExt;

use super::super::super::tests::{app, login, page, text, user_with_legajo};
use super::server::{ImportSheet, PreviewSheet};
use super::types::{FILE_TOO_BIG, MAX_BYTES};
use crate::auth::Role;
use crate::test_support::{attr, nesting_violations, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

async fn post_json(
    app: &axum::Router,
    path: &str,
    body: &leptos::serde_json::Value,
    session: Option<&str>,
) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(session) = session {
        builder = builder.header(header::COOKIE, format!("nexo_session={session}"));
    }
    let request = builder.body(Body::from(body.to_string())).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    (response.status(), text(response).await)
}

async fn opening(pool: &sqlx::PgPool) -> i32 {
    sqlx::query_scalar("SELECT opening_leave_days FROM employees WHERE email = 'ana@nexo.test'")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn only_admins_preview_and_import_and_the_confirm_writes(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    let app = app(pool.clone());
    let content = "email;dias\nana@nexo.test;8\n";
    let preview = leptos::serde_json::json!({"kind": "Balances", "content": content});
    let import =
        leptos::serde_json::json!({"kind": "Balances", "content": content, "valid_only": false});
    let leader = login(&app, "lider@nexo.test").await;
    let employee = login(&app, "ana@nexo.test").await;
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(employee.as_str()), DENIED),
    ] {
        for (path, body) in [(PreviewSheet::PATH, &preview), (ImportSheet::PATH, &import)] {
            let (status, text) = post_json(&app, path, body, session).await;
            assert_eq!(
                status,
                crate::refusals::status_of(expected),
                "{path}: {text}"
            );
            assert!(text.contains(expected), "{path} as {session:?}: {text}");
        }
    }
    assert_eq!(opening(&pool).await, 0);

    let admin = login(&app, "admin@nexo.test").await;
    let (status, text) = post_json(&app, PreviewSheet::PATH, &preview, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""valid":1"#), "{text}");
    assert_eq!(opening(&pool).await, 0, "the preview writes nothing");
    let (status, text) = post_json(&app, ImportSheet::PATH, &import, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""imported":1"#), "{text}");
    assert_eq!(opening(&pool).await, 8);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_file_up_to_one_megabyte_reaches_the_check(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    // 2000 rows padded with spaces (trimmed away) up to exactly 1 MB.
    let mut content = String::from("email;dias\n");
    for i in 0..2000 {
        content.push_str(&format!("nadie{i:04}@nexo.test;1{}\n", " ".repeat(490)));
    }
    let pad = MAX_BYTES - content.len();
    content.push_str(&" ".repeat(pad));
    assert_eq!(content.len(), MAX_BYTES);
    let body = leptos::serde_json::json!({"kind": "Balances", "content": content});
    let (status, text) = post_json(&app, PreviewSheet::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{}", &text[..text.len().min(300)]);
    assert!(text.contains(r#""invalid":2000"#));

    content.push(' ');
    let body = leptos::serde_json::json!({"kind": "Balances", "content": content});
    let (status, text) = post_json(&app, PreviewSheet::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(text.contains(FILE_TOO_BIG), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_sheets_tab_is_deep_linkable_for_admins_only(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, body) = page(&app, "/admin/vacaciones?tab=planillas", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let tabs = open_tags(&body, r#"role="tab""#);
    assert_eq!(tabs.len(), 3, "{tabs:?}");
    assert_eq!(
        attr(tabs[2], "href"),
        Some("/admin/vacaciones?tab=planillas")
    );
    assert_eq!(attr(tabs[2], "aria-selected"), Some("true"));
    for key in ["saldos", "ausencias"] {
        assert_eq!(
            open_tags(&body, &format!(r#"data-planilla="{key}""#)).len(),
            1
        );
        assert_eq!(
            open_tags(&body, &format!(r#"data-planilla-plantilla="{key}""#)).len(),
            1
        );
    }
    assert!(
        !body.contains(r#"data-licencias="grilla""#),
        "not the types tab"
    );

    let collaborator = login(&app, "colab@nexo.test").await;
    let (status, body) = page(&app, "/admin/vacaciones?tab=planillas", &collaborator).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "denied notice");
    assert!(!body.contains(r#"data-planilla="saldos""#));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_tab_lists_the_latest_imports_of_the_company(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/admin/vacaciones?tab=planillas", &admin).await;
    assert!(body.contains(">Últimas importaciones</h3>"), "{body}");
    assert!(body.contains("Todavía no hay importaciones."));

    let import = leptos::serde_json::json!({
        "kind": "Balances", "content": "email;dias\nana@nexo.test;8\n", "valid_only": false
    });
    let (status, text) = post_json(&app, ImportSheet::PATH, &import, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, body) = page(&app, "/admin/vacaciones?tab=planillas", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert_eq!(open_tags(&body, "data-importacion=").len(), 1, "{body}");
    assert!(body.contains("· Ada Prueba · Saldos iniciales · 1 fila</summary>"));
    assert!(body.contains(">Saldo inicial: 0 → 8 días</td>"));
}

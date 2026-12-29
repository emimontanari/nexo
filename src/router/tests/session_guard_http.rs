//! The session check in front of `/panel` and `/admin` (T2 of
//! `odd/tasks/piloto.md`): it answers before the page starts rendering, so
//! a signed-out request is always a redirect, and it costs a page nothing
//! (its lookup is the one the page uses).

use super::*;
use crate::health::HEALTH_PATH;
use axum::http::header::ACCEPT;

/// Pages of both trees. An unknown URL of either stays a 404, signed in or
/// not (`panel_urls_keep_their_auth_guard_and_role_navigation`).
const GUARDED: [&str; 7] = [
    "/panel",
    "/panel/vacaciones",
    "/panel/muro?pagina=2",
    "/panel/colaboradores",
    "/panel/personas/desconocida",
    "/admin",
    "/admin/usuarios",
];

/// GETs `path` and says its status and `Location`, without reading the
/// body: what a browser decides on.
async fn head_of(
    app: &axum::Router,
    path: &str,
    accept: Option<&str>,
    session: Option<&str>,
) -> (StatusCode, Option<String>) {
    let mut request = Request::builder().uri(path);
    if let Some(accept) = accept {
        request = request.header(ACCEPT, accept);
    }
    if let Some(session) = session {
        request = request.header(COOKIE, format!("nexo_session={session}"));
    }
    let request = request.body(Body::empty()).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let location = response
        .headers()
        .get(LOCATION)
        .map(|value| value.to_str().unwrap().to_string());
    (response.status(), location)
}

/// Every guarded URL answers 302 to `/acceso`, whatever it accepts.
async fn assert_always_redirected(app: &axum::Router, session: Option<&str>, who: &str) {
    for round in 0..25 {
        for path in GUARDED {
            for accept in [Some("text/html"), Some("*/*"), None] {
                assert_eq!(
                    head_of(app, path, accept, session).await,
                    (StatusCode::FOUND, Some("/acceso".to_string())),
                    "{who}: {path} accepting {accept:?}, round {round}"
                );
            }
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn signed_out_pages_always_redirect_to_the_sign_in(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let expired = login(app.clone(), "admin@nexo.test").await;
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();

    assert_always_redirected(&app, None, "no cookie").await;
    assert_always_redirected(&app, Some("desconocida"), "unknown session").await;
    assert_always_redirected(&app, Some(&expired), "expired session").await;
}

/// A page's URL with a slash at the end is that page: whoever asks and
/// whatever they accept, they are sent to it, and it decides the rest.
#[sqlx::test(migrations = "./migrations")]
async fn a_trailing_slash_leads_to_the_page(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), admin).await;
    for (path, page) in [
        ("/panel/", "/panel"),
        ("/admin/", "/admin"),
        ("/panel/muro/", "/panel/muro"),
        (
            "/panel/muro/?pagina=2&q=%C3%B1",
            "/panel/muro?pagina=2&q=%C3%B1",
        ),
        ("/panel/muro/?", "/panel/muro?"),
        ("/admin/usuarios/", "/admin/usuarios"),
        ("/panel/personas/alguien/", "/panel/personas/alguien"),
        ("/acceso/", "/acceso"),
        ("/invitacion/abc/", "/invitacion/abc"),
        ("/restablecer/abc/", "/restablecer/abc"),
    ] {
        for session in [None, Some(admin.as_str()), Some("desconocida")] {
            for accept in [Some("text/html"), Some("*/*"), None] {
                assert_eq!(
                    head_of(&app, path, accept, session).await,
                    (StatusCode::FOUND, Some(page.to_string())),
                    "{path} accepting {accept:?}, session {session:?}"
                );
            }
        }
    }
    // Where it leads, the page's own rules.
    let html = Some("text/html");
    assert_eq!(
        head_of(&app, "/admin/usuarios", html, Some(&admin)).await,
        (StatusCode::OK, None)
    );
}

/// Only a page's URL, with one slash: never the root, a server function, a
/// file nor another site.
#[sqlx::test(migrations = "./migrations")]
async fn a_trailing_slash_anywhere_else_leads_nowhere(pool: sqlx::PgPool) {
    let app = test_router(pool);
    let api = format!("{}/", CurrentUser::PATH);
    for path in [
        "//",
        "/panel//",
        "//panel/",
        "//example.com/",
        "//example.com/panel/",
        "/%2Fexample.com/",
        "/pkg/",
        "/pkg/nexo.css/",
        "/api/",
        "/no-existe/",
        "/panel/no-existe/",
        "/admin/usuarios.csv/",
        api.as_str(),
    ] {
        for accept in [Some("text/html"), Some("*/*")] {
            let (status, location) = head_of(&app, path, accept, None).await;
            assert_eq!((status, location), (StatusCode::NOT_FOUND, None), "{path}");
        }
    }
    assert_eq!(
        head_of(&app, "/", Some("text/html"), None).await,
        (StatusCode::OK, None)
    );
}

/// A lookup that fails says nothing about the session: it must not read as
/// an ordinary sign-out.
#[sqlx::test(migrations = "./migrations")]
async fn a_failed_session_lookup_is_an_outage_not_a_sign_out(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "admin@nexo.test").await;
    pool.close().await;

    for path in GUARDED {
        let (status, location, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(
            (status, location),
            (StatusCode::SERVICE_UNAVAILABLE, None),
            "{path}: {body}"
        );
        let text = "No pudimos atender el pedido. Probá de nuevo en un momento.";
        assert!(body.contains(text), "{path}: {body}");
        // Without a cookie there is nothing to look up.
        assert_eq!(
            head_of(&app, path, Some("text/html"), None).await,
            (StatusCode::FOUND, Some("/acceso".to_string())),
            "{path}"
        );
    }
}

/// How many times the session of the only cookie was looked up since the
/// last call.
async fn lookups(pool: &sqlx::PgPool) -> i64 {
    let count = sqlx::query_scalar(
        "SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM session_lookups",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("ALTER SEQUENCE session_lookups RESTART")
        .execute(pool)
        .await
        .unwrap();
    count
}

#[sqlx::test(migrations = "./migrations")]
async fn a_signed_in_page_is_unchanged_and_looks_its_session_up_once(pool: sqlx::PgPool) {
    let [admin, _, employee] = seed_roles(&pool).await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), admin).await;
    let employee = login(app.clone(), employee).await;
    // `sessions` becomes a view that counts each session it finds.
    for statement in [
        "ALTER TABLE sessions RENAME TO stored_sessions",
        "CREATE SEQUENCE session_lookups",
        "CREATE FUNCTION found(bytea) RETURNS boolean LANGUAGE sql VOLATILE \
         COST 1000000 AS $$ SELECT nextval('session_lookups') > 0 $$",
        "CREATE VIEW sessions AS SELECT * FROM stored_sessions WHERE found(token_hash)",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }

    // Who may see each page, and what they get, is what the page decides:
    // a person without the console gets its notice, not a redirect.
    for (path, session, marker) in [
        ("/panel", &admin, SHELL_MARKER),
        ("/panel/vacaciones", &employee, SHELL_MARKER),
        ("/admin", &admin, ADMIN_SHELL_MARKER),
        ("/admin/usuarios", &employee, DENIED),
    ] {
        let (status, location, body) = page_get(app.clone(), path, Some(session)).await;
        assert_eq!((status, location), (StatusCode::OK, None), "{path}");
        assert!(body.contains(marker), "{path}: {body}");
        assert_eq!(lookups(&pool).await, 1, "{path}");
    }
    // A server function still looks its own session up.
    let response = form_post(app, CurrentUser::PATH, "", Some(&employee)).await;
    assert!(body_text(response).await.contains("colabora@nexo.test"));
    assert_eq!(lookups(&pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn public_urls_and_server_functions_need_no_session(pool: sqlx::PgPool) {
    let app = test_router(pool);
    for path in [
        "/",
        "/acceso",
        "/invitacion/desconocida",
        "/restablecer/desconocida",
        HEALTH_PATH,
    ] {
        assert_eq!(
            head_of(&app, path, Some("text/html"), None).await,
            (StatusCode::OK, None),
            "{path}"
        );
    }
    // Only the trees: a name that merely starts like one is another URL.
    for path in ["/paneles", "/administracion"] {
        assert_eq!(
            head_of(&app, path, Some("text/html"), None).await,
            (StatusCode::NOT_FOUND, None),
            "{path}"
        );
    }
    let response = form_post(app, CurrentUser::PATH, "", None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "null");
}

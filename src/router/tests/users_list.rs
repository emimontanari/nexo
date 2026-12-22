//! The user list of the admin console through HTTP (S1 and S2 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T2 and T3): the first sign-in
//! that ends "Sin ingresar", the list's server function and the CSV route,
//! each with its guard, per role and per company. The rules themselves are
//! proven on the database in `crate::employees::users_tests`.

use super::*;
use crate::employees::users::{ListUsers, EXPORT_PATH};
use crate::employees::users_tests::{account, at, named, NOW};

/// When the account `email` first signed in.
async fn first_sign_in(pool: &sqlx::PgPool, email: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    sqlx::query_scalar("SELECT first_sign_in_at FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_first_successful_sign_in_is_recorded_once(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "nueva@nexo.test", "employee").await;
    let baja = seed_linked_user(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee").await;
    set_legajo_status(&pool, baja, "inactive").await;
    let app = test_router(pool.clone());
    assert_eq!(first_sign_in(&pool, "nueva@nexo.test").await, None);

    // A wrong password, or a deactivated account, signs nobody in.
    let response = login_attempt(app.clone(), "nueva@nexo.test", "otra-clave").await;
    assert_login_rejected(response, INVALID_CREDENTIALS).await;
    assert_eq!(first_sign_in(&pool, "nueva@nexo.test").await, None);
    let response = login_attempt(app.clone(), "baja@nexo.test", PASSWORD).await;
    assert_login_rejected(response, ACCOUNT_DEACTIVATED).await;
    assert_eq!(first_sign_in(&pool, "baja@nexo.test").await, None);

    // The first session dates it; the next ones keep that date.
    login(app.clone(), "nueva@nexo.test").await;
    let first = first_sign_in(&pool, "nueva@nexo.test")
        .await
        .expect("the first sign-in is recorded");
    let opened: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
        "SELECT min(s.created_at) FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE u.email = 'nueva@nexo.test'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(first, opened, "the same instant as its session");
    login(app.clone(), "nueva@nexo.test").await;
    assert_eq!(first_sign_in(&pool, "nueva@nexo.test").await, Some(first));
    assert_eq!(sessions_of(&pool, "nueva@nexo.test").await, 2);
}

/// POSTs the list's server function as the page does (JSON).
async fn list(app: axum::Router, body: &str, session: Option<&str>) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(ListUsers::PATH)
        .header(CONTENT_TYPE, "application/json");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .oneshot(builder.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

const ALL: &str = r#"{"filter":{"search":"","states":[],"areas":[],"positions":[]},"after":null}"#;

#[sqlx::test(migrations = "./migrations")]
async fn the_list_answers_rrhh_of_its_company_only(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    named(&pool, DEMO_ORG_ID, "Alba", "2026-12-12T15:00:00Z").await;
    named(&pool, other, "Zoe", "2026-12-13T15:00:00Z").await;
    let app = test_router(pool.clone());

    let (status, text) = list(app.clone(), ALL, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        let (status, text) = list(app.clone(), ALL, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
        assert!(!text.contains("Alba"), "{email}: {text}");
    }

    let session = login(app.clone(), admin).await;
    let (status, text) = list(app.clone(), ALL, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""first_name":"Alba""#), "{text}");
    assert!(text.contains(r#""total":1"#), "{text}");
    assert!(!text.contains("Zoe"), "{text}");
    let session = login(app.clone(), "admin@otra.test").await;
    let (_, text) = list(app.clone(), ALL, Some(&session)).await;
    assert!(text.contains(r#""first_name":"Zoe""#), "{text}");
    assert!(!text.contains("Alba"), "{text}");

    // The bounds answer in Spanish through the boundary too.
    let long = format!(
        r#"{{"filter":{{"search":"{}","states":[],"areas":[],"positions":[]}},"after":null}}"#,
        "a".repeat(101)
    );
    let session = login(app.clone(), admin).await;
    let (status, text) = list(app.clone(), &long, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        text.contains(crate::employees::users::SEARCH_TOO_LONG),
        "{text}"
    );
}

/// GETs the CSV route with an optional session at the test instant.
async fn csv_get(
    app: axum::Router,
    path: &str,
    session: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder()
        .method("GET")
        .uri(path)
        .header("x-test-now", at(NOW).to_rfc3339());
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    (status, headers, body_text(response).await)
}

#[sqlx::test(migrations = "./migrations")]
async fn the_csv_route_has_the_lists_guard_and_filters(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let alba = named(&pool, DEMO_ORG_ID, "Alba", "2026-12-12T15:00:00Z").await;
    account(&pool, DEMO_ORG_ID, "alba.cuenta@usuarios.test", alba, None).await;
    named(&pool, DEMO_ORG_ID, "Bruno", "2026-12-10T15:00:00Z").await;
    let app = test_router(pool.clone());

    let (status, _, text) = csv_get(app.clone(), EXPORT_PATH, None).await;
    assert_eq!(
        (status, text.as_str()),
        (StatusCode::UNAUTHORIZED, "Necesitás iniciar sesión.")
    );
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        let (status, _, text) = csv_get(app.clone(), EXPORT_PATH, Some(&session)).await;
        assert_eq!(
            (status, text.as_str()),
            (StatusCode::FORBIDDEN, DENIED),
            "{email}"
        );
    }

    let session = login(app.clone(), admin).await;
    let (status, headers, text) = csv_get(app.clone(), EXPORT_PATH, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(headers[CONTENT_TYPE], "text/csv; charset=utf-8");
    assert_eq!(
        headers[axum::http::header::CONTENT_DISPOSITION],
        "attachment; filename=\"usuarios-2026-12-14.csv\""
    );
    assert_eq!(headers[axum::http::header::CACHE_CONTROL], "no-store");
    let header = "\u{FEFF}Nombre,Apellido,Email,Área,Puesto,Fecha de ingreso,Fecha de creación,\
                  Estado,Fecha del estado\r\n";
    let alba_line = "Alba,Prueba,alba@usuarios.test,,Analista,01/03/2024,12/12/2026,\
                     Sin ingresar,12/12/2026\r\n";
    let bruno_line =
        "Bruno,Prueba,bruno@usuarios.test,,Analista,01/03/2024,10/12/2026,Activo,10/12/2026\r\n";
    assert_eq!(text, format!("{header}{alba_line}{bruno_line}"));

    // The URL of the list, repeated keys and all, narrows the file.
    let narrowed = format!("{EXPORT_PATH}?estado=sin-ingresar&estado=desactivado&buscar=alba");
    let (_, _, text) = csv_get(app.clone(), &narrowed, Some(&session)).await;
    assert_eq!(text, format!("{header}{alba_line}"));
    let (_, _, text) = csv_get(
        app.clone(),
        &format!("{EXPORT_PATH}?buscar=br%C3%BAno+zzz"),
        Some(&session),
    )
    .await;
    assert_eq!(text, header);

    // Over a bound: refused, in Spanish.
    let long = format!("{EXPORT_PATH}?buscar={}", "a".repeat(101));
    let (status, _, text) = csv_get(app.clone(), &long, Some(&session)).await;
    assert_eq!(
        (status, text.as_str()),
        (
            StatusCode::BAD_REQUEST,
            crate::employees::users::SEARCH_TOO_LONG
        )
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_csv_refuses_what_its_url_cannot_mean(pool: sqlx::PgPool) {
    use crate::employees::users::{UNKNOWN_AREA, UNKNOWN_STATE};
    let [admin, ..] = seed_roles(&pool).await;
    named(&pool, DEMO_ORG_ID, "Alba", "2026-12-12T15:00:00Z").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;

    // Dropping them would export more than was asked: refused like the
    // list's server function refuses them, with its messages.
    for (query, message) in [
        ("estado=borrado", UNKNOWN_STATE),
        ("estado=activo&estado=borrado", UNKNOWN_STATE),
        ("area=no-es-un-id", UNKNOWN_AREA),
        ("estado=activo&area=sin-area&area=123", UNKNOWN_AREA),
    ] {
        let (status, headers, text) = csv_get(
            app.clone(),
            &format!("{EXPORT_PATH}?{query}"),
            Some(&session),
        )
        .await;
        assert_eq!(
            (status, text.as_str()),
            (StatusCode::BAD_REQUEST, message),
            "{query}"
        );
        assert!(!headers.contains_key(axum::http::header::CONTENT_DISPOSITION));
    }
    // What the URL can mean still narrows the file.
    let (status, _, text) = csv_get(
        app.clone(),
        &format!("{EXPORT_PATH}?estado=activo&area=sin-area"),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("Alba,Prueba"), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_renders_the_list_of_its_url(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    let alba = named(&pool, DEMO_ORG_ID, "Alba", "2026-12-12T15:00:00Z").await;
    account(&pool, DEMO_ORG_ID, "alba.cuenta@usuarios.test", alba, None).await;
    named(&pool, DEMO_ORG_ID, "Bruno", "2026-12-10T15:00:00Z").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;

    let (status, _, body) = page_get(app.clone(), "/admin/usuarios", Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert_eq!(
        body.matches("<aside").count(),
        1,
        "only the shell's sidebar"
    );
    let main = &body[body.find("<main class=\"flex-1").expect("shell main")..];
    let order = [
        ">Usuarios</h1>",
        "Mirá a todas las personas de la organización, sumá nuevas y cambiá su estado.",
        ">Nuevo usuario<",
        ">Filtrar por:<",
        r#"aria-label="Buscar por nombre o email""#,
        "Cantidad total: ",
        ">Alba Prueba<",
        ">Sin ingresar<",
        ">Bruno Prueba<",
        ">Activo<",
        ">2 de 2<",
    ];
    let mut at = 0;
    for text in order {
        let found = main[at..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} after {at}"));
        at += found + text.len();
    }
    // Nothing of a later unit: no invitation, no reminder, no password reset.
    for later in [
        "Invitar usuario",
        "Recordar ingreso",
        "Restablecer contraseña",
    ] {
        assert!(!main.contains(later), "{later}");
    }

    // The URL's search and filters come back on the server render.
    let (_, _, body) = page_get(
        app.clone(),
        "/admin/usuarios?estado=activo&buscar=bru",
        Some(&session),
    )
    .await;
    let search = open_tags(&body, r#"aria-label="Buscar por nombre o email""#)[0];
    assert_eq!(attr(search, "value"), Some("bru"));
    assert!(body.contains(">Bruno Prueba<"));
    assert!(!body.contains(">Alba Prueba<"));
    let download = open_tags(&body, r#"data-usuarios="descargar""#)[0];
    assert_eq!(
        attr(download, "href"),
        Some("/admin/usuarios.csv?estado=activo&amp;buscar=bru")
    );
}

//! The general settings of the admin console through HTTP (S4, S6 and S11
//! of `odd/tasks/usuarios-roles-ajustes.md`, T4 and T6): the page and its
//! server functions per role and per company, and the brand (colour and
//! name) in both shells. The rules themselves are proven on the database
//! in `crate::settings::tests`.

use super::*;
use crate::settings::{LoadSettings, SaveSettings, EMAIL_INVALID, PAGE_HREF};

/// What the shells' root carries for a company with the colour #0F766E.
const TEAL_STYLE: &str = "--color-brand-50:";

/// POSTs a settings server function as the page does (JSON).
async fn call(
    app: axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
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

/// The stored settings of `tenant`: name, e-mail, zone and colour.
async fn stored(
    pool: &sqlx::PgPool,
    tenant: Uuid,
) -> (String, Option<String>, String, Option<String>) {
    sqlx::query_as(
        "SELECT name, support_email, time_zone, brand_color FROM organizations WHERE id = $1",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A save of the whole form as JSON (the values carry nothing to escape).
fn save_body(name: &str, email: &str, zone: &str, color: Option<&str>) -> String {
    let color = color.map_or("null".to_owned(), |color| format!(r#""{color}""#));
    format!(
        r#"{{"input":{{"name":"{name}","support_email":"{email}","time_zone":"{zone}","brand_color":{color}}}}}"#
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn the_settings_page_is_for_rrhh_only(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let app = test_router(pool.clone());

    let (status, location, _) = page_get(app.clone(), PAGE_HREF, None).await;
    assert_eq!(
        (status, location.as_deref()),
        (StatusCode::FOUND, Some("/acceso"))
    );
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        let (status, _, body) = page_get(app.clone(), PAGE_HREF, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{email}");
        assert!(denied_notice(&body).is_some(), "{email}: {body}");
        assert!(!body.contains(ADMIN_SHELL_MARKER), "{email}");
        assert!(!body.contains("Información general"), "{email}");
    }

    let session = login(app.clone(), admin).await;
    let (status, _, body) = page_get(app.clone(), PAGE_HREF, Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.matches(ADMIN_SHELL_MARKER).count(), 1);
    assert!(denied_notice(&body).is_none(), "{body}");
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert!(body.contains(">Ajustes</h1>"), "{body}");
    for text in [
        ">Información general</h2>",
        ">Configuración predeterminada</h2>",
        ">Apariencia</h2>",
        "Español (Argentina)",
        "No hay cambios sin guardar.",
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    // The entry of the sidebar is the current one.
    let aside = sidebar(&body);
    let current = open_tags(aside, r#"aria-current="page""#);
    assert_eq!(current.len(), 1, "{aside}");
    assert_eq!(attr(current[0], "href"), Some(PAGE_HREF));
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_settings_functions_answer_rrhh_of_its_company_only(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let demo_before = stored(&pool, DEMO_ORG_ID).await;
    let other_before = stored(&pool, other).await;
    let save = save_body(
        "Cambiada",
        "rrhh@cambiada.test",
        "America/Santiago",
        Some("#0F766E"),
    );

    // Signed out, a leader and an employee: refused, nothing read or written.
    let (status, text) = call(app.clone(), LoadSettings::PATH, "{}", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");
    let (status, _) = call(app.clone(), SaveSettings::PATH, &save, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        let (status, text) = call(app.clone(), LoadSettings::PATH, "{}", Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
        assert!(!text.contains("Nexo Demo"), "{email}: {text}");
        let (status, text) = call(app.clone(), SaveSettings::PATH, &save, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
    }
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, demo_before);

    // RR.HH. reads its own company, never another one.
    let session = login(app.clone(), admin).await;
    let (status, text) = call(app.clone(), LoadSettings::PATH, "{}", Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""name":"Nexo Demo""#), "{text}");
    assert!(
        text.contains(r#""time_zone":"America/Argentina/Buenos_Aires""#),
        "{text}"
    );
    let other_session = login(app.clone(), "admin@otra.test").await;
    let (_, text) = call(app.clone(), LoadSettings::PATH, "{}", Some(&other_session)).await;
    assert!(text.contains(r#""name":"otra""#), "{text}");
    assert!(!text.contains("Nexo Demo"), "{text}");

    // A refusal answers in Spanish through the boundary and writes nothing.
    let bad = save_body("Cambiada", "no-es-un-email", "America/Santiago", None);
    let (status, text) = call(app.clone(), SaveSettings::PATH, &bad, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(EMAIL_INVALID), "{text}");
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, demo_before);

    // A save writes the caller's company only.
    let (status, text) = call(app.clone(), SaveSettings::PATH, &save, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r##""brand_color":"#0F766E""##), "{text}");
    assert_eq!(
        stored(&pool, DEMO_ORG_ID).await,
        (
            "Cambiada".to_owned(),
            Some("rrhh@cambiada.test".to_owned()),
            "America/Santiago".to_owned(),
            Some("#0F766E".to_owned())
        )
    );
    assert_eq!(stored(&pool, other).await, other_before);
}

/// The open tag of the shell root `marker` in `body`.
fn shell_root<'a>(body: &'a str, marker: &str) -> &'a str {
    let roots = open_tags(body, marker);
    assert_eq!(roots.len(), 1, "{body}");
    roots[0]
}

#[sqlx::test(migrations = "./migrations")]
async fn without_a_colour_both_shells_render_as_before(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "admin@nexo.test").await;

    for (path, marker) in [
        ("/panel", SHELL_MARKER),
        ("/admin", ADMIN_SHELL_MARKER),
        (PAGE_HREF, ADMIN_SHELL_MARKER),
    ] {
        let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        // The root exactly as it was before the brand colour existed: no
        // `style` at all, so every token is the default one.
        assert_eq!(
            shell_root(&body, marker),
            format!(r#"<div {marker} class="min-h-screen bg-canvas text-ink">"#),
            "{path}"
        );
        assert!(!body.contains("--color-brand-600:"), "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_colour_reaches_both_shells_of_its_company_only(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    seed_user(&pool, "colabora@nexo.test", "employee").await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    sqlx::query("UPDATE organizations SET brand_color = '#0F766E' WHERE id = $1")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let app = test_router(pool.clone());
    // Leptos closes the attribute with a `;`.
    let expected = format!(
        "{};",
        crate::settings::brand::brand_style(Some("#0F766E")).unwrap()
    );

    for (email, path, marker) in [
        ("admin@nexo.test", "/panel", SHELL_MARKER),
        ("admin@nexo.test", "/admin", ADMIN_SHELL_MARKER),
        ("admin@nexo.test", PAGE_HREF, ADMIN_SHELL_MARKER),
        ("colabora@nexo.test", "/panel/vacaciones", SHELL_MARKER),
    ] {
        let session = login(app.clone(), email).await;
        let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{email} {path}");
        let root = shell_root(&body, marker);
        assert_eq!(
            attr(root, "style"),
            Some(expected.as_str()),
            "{email} {path}"
        );
        assert!(root.contains(TEAL_STYLE), "{root}");
    }

    // Another company keeps the default tokens.
    let session = login(app.clone(), "admin@otra.test").await;
    for (path, marker) in [("/panel", SHELL_MARKER), ("/admin", ADMIN_SHELL_MARKER)] {
        let (_, _, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(attr(shell_root(&body, marker), "style"), None, "{path}");
        assert!(!body.contains("--color-brand-600:"), "{path}");
    }

    // The sign-in page is global: always the default.
    let (_, _, body) = page_get(app.clone(), "/acceso", None).await;
    assert!(!body.contains("--color-brand"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_top_bars_show_the_saved_name(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "admin@nexo.test").await;
    let save = save_body(
        "Cooperativa Andina",
        "rrhh@andina.test",
        "America/Argentina/Buenos_Aires",
        None,
    );
    let (status, text) = call(app.clone(), SaveSettings::PATH, &save, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");

    for path in ["/panel", "/admin"] {
        let (_, _, body) = page_get(app.clone(), path, Some(&session)).await;
        let bar = top_bar(&body);
        let brand = open_tags(bar, "data-org-name");
        assert_eq!(brand.len(), 1, "{path}: {bar}");
        assert_eq!(
            attr(brand[0], "aria-label"),
            Some("Cooperativa Andina, ir al inicio"),
            "{path}"
        );
        let brand_html = element(bar, "a");
        assert!(brand_html.contains(">C</span>"), "{path}: {brand_html}");
        assert!(
            brand_html.contains(">Cooperativa Andina</span>"),
            "{path}: {brand_html}"
        );
    }
    // Another company shows its own name.
    let session = login(app.clone(), "admin@otra.test").await;
    let (_, _, body) = page_get(app.clone(), "/panel", Some(&session)).await;
    let bar = top_bar(&body);
    assert!(element(bar, "a").contains(">otra</span>"), "{bar}");
    assert!(!body.contains("Cooperativa Andina"), "{body}");
}

/// The app's own `<main>` of `body` up to the first `</main>`: with the
/// shell rendered in place it holds the shell root and the page's
/// `<main>`; a shell streamed later (out of order) leaves it empty.
fn in_place(body: &str) -> &str {
    element(body, "main")
}

#[sqlx::test(migrations = "./migrations")]
async fn both_shells_and_their_pages_render_in_place(pool: sqlx::PgPool) {
    let [admin, leader, _] = seed_roles(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;

    // The tabs of the settings and their full-screen form (T5) are states
    // of the same page, in its URL: each renders in place too.
    let settings_states = [
        "/admin/ajustes?tab=areas",
        "/admin/ajustes?tab=puestos",
        "/admin/ajustes?tab=areas&area=nueva",
        "/admin/ajustes?tab=puestos&puesto=nuevo",
        // The roles screen's drawer, editor and picker (T8).
        "/admin/roles?ver=lider&tab=asignacion",
        "/admin/roles?ver=administrador&tab=permisos",
        "/admin/roles?editar=lider&tab=info",
        "/admin/roles?editar=administrador&tab=asignacion",
        "/admin/roles?editar=lider&tab=permisos",
        "/admin/roles?editar=lider&tab=permisos&elegir=turnos",
        "/admin/roles?editar=colaborador&tab=permisos",
        // The people of a value of the segmentation (T4 of
        // `odd/tasks/segmentacion.md`): of the system, and a value that is
        // not there, listed and with somebody to add. The states with data
        // are in `segmentation_page_http`.
        "/admin/segmentacion?ver=area.00000000-0000-0000-0000-000000000001",
        "/admin/segmentacion?ver=00000000-0000-0000-0000-000000000001.00000000-0000-0000-0000-000000000002",
        "/admin/segmentacion?ver=00000000-0000-0000-0000-000000000001.00000000-0000-0000-0000-000000000002&agregar=si",
    ];
    let pages = PANEL_URLS
        .iter()
        .map(|path| (*path, SHELL_MARKER))
        .chain(ADMIN_URLS.iter().map(|path| (*path, ADMIN_SHELL_MARKER)))
        .chain(settings_states.map(|path| (path, ADMIN_SHELL_MARKER)));
    for (path, marker) in pages {
        let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        let main = in_place(&body);
        assert!(main.contains(marker), "{path}: {main}");
        assert!(main.contains(">Salir<"), "{path}: {main}");
        assert!(main.contains(r#"<main class="flex-1"#), "{path}: {main}");
    }

    // The shift repository: its header in place, the list in the page.
    let (_, _, body) = page_get(app.clone(), "/admin/turnos", Some(&session)).await;
    assert!(
        in_place(&body).contains(">Repositorio de turnos</h1>"),
        "{body}"
    );
    assert!(body.contains(">Mañana</span>"), "{body}");

    // A leader on the console: the denied notice in the panel shell.
    let session = login(app.clone(), leader).await;
    for path in ["/admin/turnos", "/panel/colaboradores"] {
        let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        let main = in_place(&body);
        assert!(main.contains(SHELL_MARKER), "{path}: {main}");
        assert!(main.contains(DENIED), "{path}: {main}");
    }
}

//! Áreas and Puestos of the admin console through HTTP (S5 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T5): the tabs of `/admin/ajustes`
//! in the URL and the full-screen form, the server functions per role and
//! per company, and the position the legajo form chooses. The rules
//! themselves are proven on the database in `crate::settings::catalog_tests`.

use super::*;
use crate::employees::POSITION_FIELD;
use crate::settings::catalog::{
    DeleteCatalogEntry, ListCatalog, SaveCatalogEntry, AREA_NOT_FOUND, POSITION_NOT_CHOSEN,
};
use crate::settings::PAGE_HREF;

/// POSTs a catalogue server function as the page does (JSON).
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

/// Inserts área `name` of `tenant` and returns its id.
async fn area(pool: &sqlx::PgPool, tenant: Uuid, name: &str, description: Option<&str>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, description) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .bind(description)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Inserts position `name` of `tenant` and returns its id.
async fn position(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO positions (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A legajo of `tenant` in `area` with `position`.
async fn person(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    area: Option<Uuid>,
    position: Option<Uuid>,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, position_id, \
             department_id, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', $2, \
                 COALESCE((SELECT name FROM positions WHERE id = $3), ''), $3, $4, '2024-03-01') \
         RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(position)
    .bind(area)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Both lists of `tenant`, and the position of its legajos.
async fn stored(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'area', id, name, description) FROM departments \
         WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'puesto', id, name) FROM positions WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'legajo', id, position_id, position) FROM employees \
         WHERE tenant_id = $1 ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn each_tab_is_in_the_url_and_only_for_rrhh(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let deposito = area(&pool, DEMO_ORG_ID, "Depósito", Some("Recepción y guarda.")).await;
    area(&pool, DEMO_ORG_ID, "Calidad", None).await;
    let cajero = position(&pool, DEMO_ORG_ID, "Cajero").await;
    person(
        &pool,
        DEMO_ORG_ID,
        "ana@nexo.test",
        Some(deposito),
        Some(cajero),
    )
    .await;
    person(&pool, DEMO_ORG_ID, "bruno@nexo.test", None, None).await;
    let other = seed_org(&pool, "otra").await;
    area(&pool, other, "Ajena", None).await;
    let app = test_router(pool.clone());

    // Not RR.HH.: the denied notice, no list.
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        let (status, _, body) = page_get(
            app.clone(),
            &format!("{PAGE_HREF}?tab=areas"),
            Some(&session),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(DENIED), "{email}");
        assert!(!body.contains("Depósito"), "{email}");
    }

    let session = login(app.clone(), admin).await;
    let tab = |body: &str, key: &str| {
        let tabs = open_tags(body, r#"role="tab""#);
        assert_eq!(tabs.len(), 4, "{body}");
        let found: Vec<&str> = tabs
            .into_iter()
            .filter(|tag| attr(tag, "id") == Some(&format!("tab-tab-{key}")))
            .collect();
        assert_eq!(found.len(), 1, "{key}");
        attr(found[0], "aria-selected").map(str::to_owned)
    };
    // Áreas: its tab selected, the list with its people, nothing else.
    let (status, _, body) = page_get(
        app.clone(),
        &format!("{PAGE_HREF}?tab=areas"),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert!(body.contains(">Ajustes</h1>"), "{body}");
    assert_eq!(tab(&body, "areas").as_deref(), Some("true"));
    assert_eq!(tab(&body, "general").as_deref(), Some("false"));
    let tabs = open_tags(&body, r#"role="tab""#);
    let hrefs: Vec<&str> = tabs.iter().filter_map(|tag| attr(tag, "href")).collect();
    assert_eq!(
        hrefs,
        [
            "/admin/ajustes?tab=general",
            "/admin/ajustes?tab=areas",
            "/admin/ajustes?tab=puestos",
            "/admin/ajustes?tab=sedes"
        ]
    );
    for text in [
        ">Áreas</h2>",
        ">Nueva área<",
        ">Depósito</b>",
        ">Recepción y guarda.</small>",
        ">Calidad</b>",
        " áreas · 1 persona sin área",
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    assert!(!body.contains("Ajena"), "another company's área");
    assert!(!body.contains("Información general"), "not the General tab");
    assert_eq!(body.matches("<aside").count(), 1, "only the sidebar");
    assert_eq!(nesting_violations(&body), Vec::<String>::new());

    // Puestos: the note and its list.
    let (_, _, body) = page_get(
        app.clone(),
        &format!("{PAGE_HREF}?tab=puestos"),
        Some(&session),
    )
    .await;
    assert_eq!(tab(&body, "puestos").as_deref(), Some("true"));
    for text in [
        ">Puestos</h2>",
        ">Nuevo puesto<",
        crate::settings::catalog_page::POSITIONS_NOTE,
        ">Cajero</b>",
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    // General stays the default, as it was.
    let (_, _, body) = page_get(app.clone(), PAGE_HREF, Some(&session)).await;
    assert_eq!(tab(&body, "general").as_deref(), Some("true"));
    assert!(body.contains(">Información general</h2>"), "{body}");
    assert!(!body.contains(">Nueva área<"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_full_screen_form_is_in_the_url_too(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    let deposito = area(&pool, DEMO_ORG_ID, "Depósito", Some("Recepción y guarda.")).await;
    person(&pool, DEMO_ORG_ID, "ana@nexo.test", Some(deposito), None).await;
    let other = seed_org(&pool, "otra").await;
    let theirs = area(&pool, other, "Ajena", None).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;

    // A new área: the form is the page's title, the tabs are gone.
    let (status, _, body) = page_get(
        app.clone(),
        &format!("{PAGE_HREF}?tab=areas&area=nueva"),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert!(body.contains(">Nueva área</h1>"), "{body}");
    assert!(!body.contains(">Ajustes</h1>"), "{body}");
    assert!(!body.contains(r#"role="tab""#), "{body}");
    assert!(body.contains(">Nombre del área"), "{body}");
    assert!(body.contains(">Crear área<"), "{body}");
    let close = open_tags(&body, r#"aria-label="Cerrar sin guardar""#);
    assert_eq!(attr(close[0], "href"), Some("/admin/ajustes?tab=areas"));
    assert_eq!(nesting_violations(&body), Vec::<String>::new());

    // Editing one: its values and who is in it.
    let (_, _, body) = page_get(
        app.clone(),
        &format!("{PAGE_HREF}?tab=areas&area={deposito}"),
        Some(&session),
    )
    .await;
    assert!(body.contains(">Editar área</h1>"), "{body}");
    let name = open_tags(&body, r#"id="ajustes-area-nombre""#)[0];
    assert_eq!(attr(name, "value"), Some("Depósito"));
    assert!(body.contains(">Recepción y guarda.</textarea>"), "{body}");
    assert!(body.contains("1 persona está en esta área."), "{body}");
    assert!(body.contains(">Guardar cambios<"), "{body}");

    // Another company's área, or a value that is none: not found.
    for value in [theirs.to_string(), "cualquiera".to_owned()] {
        let (_, _, body) = page_get(
            app.clone(),
            &format!("{PAGE_HREF}?tab=areas&area={value}"),
            Some(&session),
        )
        .await;
        assert!(
            body.contains("No encontramos esa área: puede que la hayan eliminado."),
            "{value}: {body}"
        );
        assert!(!body.contains("Ajena"), "{body}");
        assert!(!body.contains(r#"id="ajustes-area-nombre""#), "{body}");
    }
    // The form key of the other tab opens nothing here.
    let (_, _, body) = page_get(
        app.clone(),
        &format!("{PAGE_HREF}?tab=general&area=nueva"),
        Some(&session),
    )
    .await;
    assert!(body.contains(">Ajustes</h1>"), "{body}");
    assert!(!body.contains(">Nueva área</h1>"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_functions_answer_rrhh_of_its_company_only(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let deposito = area(&pool, DEMO_ORG_ID, "Depósito", None).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let demo_before = stored(&pool, DEMO_ORG_ID).await;
    let list = r#"{"kind":"Area"}"#;
    let create = r#"{"kind":"Position","id":null,"input":{"name":"Cajero","description":""}}"#;
    let delete = format!(r#"{{"kind":"Area","id":"{deposito}"}}"#);

    // Signed out, a leader and an employee: refused, nothing read or written.
    let (status, text) = call(app.clone(), ListCatalog::PATH, list, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        for (path, body) in [
            (ListCatalog::PATH, list),
            (SaveCatalogEntry::PATH, create),
            (DeleteCatalogEntry::PATH, delete.as_str()),
        ] {
            let (status, text) = call(app.clone(), path, body, Some(&session)).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email} {path}");
            assert!(text.contains(DENIED), "{email} {path}: {text}");
            assert!(!text.contains("Depósito"), "{text}");
        }
    }
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, demo_before);

    // Another company's RR.HH.: its own lists only, and the área of this
    // one is refused like one that does not exist.
    let other_session = login(app.clone(), "admin@otra.test").await;
    let (status, text) = call(app.clone(), ListCatalog::PATH, list, Some(&other_session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains("Depósito"), "{text}");
    let (_, text) = call(
        app.clone(),
        DeleteCatalogEntry::PATH,
        &delete,
        Some(&other_session),
    )
    .await;
    assert!(text.contains(AREA_NOT_FOUND), "{text}");
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, demo_before);

    // RR.HH.: reads, creates, refuses a taken name in Spanish, deletes.
    let session = login(app.clone(), admin).await;
    let (status, text) = call(app.clone(), ListCatalog::PATH, list, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""name":"Depósito""#), "{text}");
    let (status, text) = call(app.clone(), SaveCatalogEntry::PATH, create, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""name":"Cajero""#), "{text}");
    let again = r#"{"kind":"Position","id":null,"input":{"name":" CAJERO ","description":""}}"#;
    let before = stored(&pool, DEMO_ORG_ID).await;
    let (status, text) = call(app.clone(), SaveCatalogEntry::PATH, again, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        text.contains("Ya existe un puesto llamado «Cajero»."),
        "{text}"
    );
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, before);
    let (status, text) = call(
        app.clone(),
        DeleteCatalogEntry::PATH,
        &delete,
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!stored(&pool, DEMO_ORG_ID)
        .await
        .iter()
        .any(|row| row.contains("Depósito")));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_legajo_form_chooses_a_position_of_its_company(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    let cajero = position(&pool, DEMO_ORG_ID, "Cajero").await;
    let other = seed_org(&pool, "otra").await;
    let ajeno = position(&pool, other, "Ajeno").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;
    // What the legajo form posts: the position chosen in its select.
    let body = |email: &str, chosen: &str| {
        form_body(&[
            ("id", ""),
            ("input[first_name]", "Rita"),
            ("input[last_name]", "Prueba"),
            ("input[email]", email),
            ("input[department_id]", ""),
            ("input[manager_id]", ""),
            ("input[location]", ""),
            ("input[phone]", ""),
            ("input[hire_date]", "2025-01-01"),
            ("opening_leave_days", "0"),
            (POSITION_FIELD, chosen),
        ])
    };
    let save = |body: String| {
        let app = app.clone();
        let session = session.clone();
        async move {
            let response = form_post(app, SaveEmployee::PATH, &body, Some(&session)).await;
            let status = response.status();
            (status, body_text(response).await)
        }
    };
    let (status, text) = save(body("rita@nexo.test", &cajero.to_string())).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let stored_position: (Option<Uuid>, String) = sqlx::query_as(
        "SELECT position_id, position FROM employees WHERE email = 'rita@nexo.test'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored_position, (Some(cajero), "Cajero".to_owned()));

    // Another company's position: refused, nothing written.
    let before = stored(&pool, DEMO_ORG_ID).await;
    let (status, text) = save(body("sara@nexo.test", &ajeno.to_string())).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(POSITION_NOT_CHOSEN), "{text}");
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, before);

    // None chosen: no position.
    let (status, text) = save(body("tomas@nexo.test", "")).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let none: (Option<Uuid>, String) = sqlx::query_as(
        "SELECT position_id, position FROM employees WHERE email = 'tomas@nexo.test'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(none, (None, String::new()));
}

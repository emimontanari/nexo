//! Sedes of the admin console through HTTP (S3 of
//! `odd/tasks/segmentacion.md`, T2): the tab of `/admin/ajustes`, its
//! full-screen form, the server functions per role and per company, the
//! sede the legajo form chooses, and the people of a sede in the users list
//! and its CSV.

use super::*;
use crate::employees::users::{ListUsers, EXPORT_PATH};
use crate::settings::catalog::{DeleteCatalogEntry, ListCatalog, SaveCatalogEntry};
use crate::settings::PAGE_HREF;

/// POSTs a server function as the page does (JSON).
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

/// The id in the answer of a save (`{"id":"…",…}`).
fn id_in(answer: &str) -> String {
    let start = answer.find(r#""id":""#).expect("an id") + 6;
    answer[start..start + 36].to_owned()
}

/// Everything stored of the sedes of `tenant` and of its legajos.
async fn stored(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT to_jsonb(l)::text FROM locations l WHERE tenant_id = $1 \
         UNION ALL SELECT to_jsonb(e)::text FROM employees e WHERE tenant_id = $1 ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// What the legajo form posts for `email`, with sede `chosen`.
fn legajo_body(email: &str, chosen: &str) -> String {
    form_body(&[
        ("id", ""),
        ("input[first_name]", "Rita"),
        ("input[last_name]", "Prueba"),
        ("input[email]", email),
        ("input[department_id]", ""),
        ("input[manager_id]", ""),
        ("input[phone]", ""),
        ("input[hire_date]", "2025-01-01"),
        ("opening_leave_days", "0"),
        ("position_id", ""),
        ("location_id", chosen),
    ])
}

/// The sede legajo `email` stores: its id and its text.
async fn sede_of(pool: &sqlx::PgPool, email: &str) -> (Option<String>, Option<String>) {
    sqlx::query_as("SELECT location_id::text, location FROM employees WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

const LIST: &str = r#"{"kind":"Location"}"#;

fn save_body(id: Option<&str>, name: &str) -> String {
    let id = id.map_or_else(|| "null".to_owned(), |id| format!(r#""{id}""#));
    format!(
        r#"{{"kind":"Location","id":{id},"input":{{"name":"{name}","description":"Av. Pellegrini 1200"}}}}"#
    )
}

fn delete_body(id: &str) -> String {
    format!(r#"{{"kind":"Location","id":"{id}"}}"#)
}

#[sqlx::test(migrations = "./migrations")]
async fn sedes_are_managed_by_rrhh_of_its_company_only(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;

    // Created, normalized.
    let (status, text) = call(
        app.clone(),
        SaveCatalogEntry::PATH,
        &save_body(None, "  Sucursal   Rosario "),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(r#""name":"Sucursal Rosario""#), "{text}");
    let rosario = id_in(&text);

    // Signed out, a leader and an employee: refused, nothing read or written.
    let before = stored(&pool, DEMO_ORG_ID).await;
    let (_, text) = call(app.clone(), ListCatalog::PATH, LIST, None).await;
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        for (path, body) in [
            (ListCatalog::PATH, LIST.to_owned()),
            (SaveCatalogEntry::PATH, save_body(None, "Otra más")),
            (SaveCatalogEntry::PATH, save_body(Some(&rosario), "X")),
            (DeleteCatalogEntry::PATH, delete_body(&rosario)),
        ] {
            let (status, text) = call(app.clone(), path, &body, Some(&session)).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email} {path}");
            assert!(text.contains(DENIED), "{email} {path}: {text}");
            assert!(!text.contains("Rosario"), "{text}");
        }
    }
    // Another company's RR.HH.: does not see it, and it does not exist.
    let theirs = login(app.clone(), "admin@otra.test").await;
    let (status, text) = call(app.clone(), ListCatalog::PATH, LIST, Some(&theirs)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains("Rosario"), "{text}");
    for (path, body) in [
        (SaveCatalogEntry::PATH, save_body(Some(&rosario), "X")),
        (DeleteCatalogEntry::PATH, delete_body(&rosario)),
    ] {
        let (status, text) = call(app.clone(), path, &body, Some(&theirs)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(text.contains("La sede no existe."), "{text}");
    }
    // Refused in Spanish: a taken name in any case, a blank one, a long one.
    for (name, refusal) in [
        (
            " SUCURSAL  rosario ".to_owned(),
            "Ya existe una sede llamada «Sucursal Rosario».",
        ),
        ("  ".to_owned(), "Escribí el nombre de la sede."),
        ("x".repeat(61), "El nombre puede tener hasta 60 caracteres."),
    ] {
        let (status, text) = call(
            app.clone(),
            SaveCatalogEntry::PATH,
            &save_body(None, &name),
            Some(&session),
        )
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{name}");
        assert!(text.contains(refusal), "{name}: {text}");
    }
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, before);
    // The same name in the other company is its own.
    let (status, text) = call(
        app.clone(),
        SaveCatalogEntry::PATH,
        &save_body(None, "Sucursal Rosario"),
        Some(&theirs),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_legajo_chooses_a_sede_of_its_company(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;
    let theirs = login(app.clone(), "admin@otra.test").await;
    let create = |name: &'static str, session: String| {
        let app = app.clone();
        async move {
            let (status, text) = call(
                app,
                SaveCatalogEntry::PATH,
                &save_body(None, name),
                Some(&session),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{text}");
            id_in(&text)
        }
    };
    let rosario = create("Rosario", session.clone()).await;
    let ajena = create("Ajena", theirs).await;
    let save = |email: &'static str, chosen: String| {
        let (app, session) = (app.clone(), session.clone());
        async move {
            let body = legajo_body(email, &chosen);
            let response = form_post(app, SaveEmployee::PATH, &body, Some(&session)).await;
            let status = response.status();
            (status, body_text(response).await)
        }
    };
    let (status, text) = save("rita@nexo.test", rosario.clone()).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        sede_of(&pool, "rita@nexo.test").await,
        (Some(rosario.clone()), Some("Rosario".to_owned()))
    );
    // Another company's, unknown, or not an id: refused, nothing written.
    let before = stored(&pool, DEMO_ORG_ID).await;
    for bad in [
        ajena,
        "00000000-0000-0000-0000-000000000001".to_owned(),
        "Rosario".to_owned(),
    ] {
        let (status, text) = save("sara@nexo.test", bad.clone()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{bad}");
        assert!(
            text.contains("La sede seleccionada no existe."),
            "{bad}: {text}"
        );
        assert_eq!(stored(&pool, DEMO_ORG_ID).await, before, "{bad}");
    }
    // None chosen: no sede.
    let (status, text) = save("tomas@nexo.test", String::new()).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(sede_of(&pool, "tomas@nexo.test").await, (None, None));

    // Renamed: everybody with it shows the new name.
    let (status, text) = call(
        app.clone(),
        SaveCatalogEntry::PATH,
        &save_body(Some(&rosario), "Sucursal Rosario"),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        sede_of(&pool, "rita@nexo.test").await,
        (Some(rosario.clone()), Some("Sucursal Rosario".to_owned()))
    );
    assert_eq!(sede_of(&pool, "tomas@nexo.test").await, (None, None));

    // In use: not deleted, and nothing written.
    let before = stored(&pool, DEMO_ORG_ID).await;
    let (status, text) = call(
        app.clone(),
        DeleteCatalogEntry::PATH,
        &delete_body(&rosario),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        text.contains(
            "Tiene 1 persona asignada. Pasala a otra sede desde su perfil y volvé a intentarlo."
        ),
        "{text}"
    );
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, before);

    // Its people: the users list and the CSV filtered by the sede.
    let filter = r#"{"filter":{"search":"","states":[],"areas":[],"positions":[],"locations":["Sucursal Rosario"]},"after":null}"#;
    let (status, text) = call(app.clone(), ListUsers::PATH, filter, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("rita@nexo.test"), "{text}");
    assert!(!text.contains("tomas@nexo.test"), "{text}");
    let (status, _, csv) = page_get(
        app.clone(),
        &format!("{EXPORT_PATH}?sede=Sucursal%20Rosario"),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{csv}");
    assert!(csv.contains("rita@nexo.test"), "{csv}");
    assert!(!csv.contains("tomas@nexo.test"), "{csv}");

    // Once nobody has it, it goes.
    sqlx::query("UPDATE employees SET location_id = NULL, location = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let (status, text) = call(
        app.clone(),
        DeleteCatalogEntry::PATH,
        &delete_body(&rosario),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM locations WHERE tenant_id = $1")
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_sedes_tab_and_its_form_are_in_the_url(pool: sqlx::PgPool) {
    let [admin, _, employee] = seed_roles(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;
    // Empty: the invitation to create the first one.
    let tab = format!("{PAGE_HREF}?tab=sedes");
    let (status, _, body) = page_get(app.clone(), &tab, Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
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
    assert_eq!(attr(tabs[3], "aria-selected"), Some("true"));
    for text in [">Sedes</h2>", ">Nueva sede<", "Todavía no hay sedes"] {
        assert!(body.contains(text), "{text}: {body}");
    }
    assert_eq!(nesting_violations(&body), Vec::<String>::new());

    let sede = |tenant: Uuid, name: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO locations (tenant_id, name) VALUES ($1, $2) RETURNING id",
            )
            .bind(tenant)
            .bind(name)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let rosario = sede(DEMO_ORG_ID, "Rosario").await;
    let other = seed_org(&pool, "otra").await;
    let theirs = sede(other, "Ajena").await;
    let (_, _, body) = page_get(app.clone(), &tab, Some(&session)).await;
    for text in [
        ">Rosario</b>",
        " sede · ",
        "Armamos esta lista con las sedes que ya estaban escritas en los legajos.",
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    assert!(!body.contains("Ajena"), "{body}");

    // The form: a new one, one of the company, and any other value.
    let (_, _, body) = page_get(app.clone(), &format!("{tab}&sede=nueva"), Some(&session)).await;
    for text in [">Nueva sede</h1>", ">Nombre de la sede", ">Crear sede<"] {
        assert!(body.contains(text), "{text}: {body}");
    }
    let (_, _, body) = page_get(
        app.clone(),
        &format!("{tab}&sede={rosario}"),
        Some(&session),
    )
    .await;
    assert!(body.contains(">Editar sede</h1>"), "{body}");
    let name = open_tags(&body, r#"id="ajustes-sede-nombre""#)[0];
    assert_eq!(attr(name, "value"), Some("Rosario"));
    let (_, _, body) = page_get(app.clone(), &format!("{tab}&sede={theirs}"), Some(&session)).await;
    assert!(
        body.contains("No encontramos esa sede: puede que la hayan eliminado."),
        "{body}"
    );
    assert!(!body.contains("Ajena"), "{body}");

    // Not RR.HH.: the denied notice, no list.
    let session = login(app.clone(), employee).await;
    let (_, _, body) = page_get(app.clone(), &tab, Some(&session)).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("Rosario"), "{body}");
}

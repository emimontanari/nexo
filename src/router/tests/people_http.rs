//! The directory of people through HTTP (T2 of `odd/tasks/personas.md`;
//! S1, S5 and S6): its server function per caller and per company, its
//! serialized answer, and every state of `/panel/personas` the server
//! renders, with the tabs it shares with the organigrama. The rules
//! themselves are proven on the database in `crate::people::tests`.

use super::*;
use crate::people::tests::person;
use crate::people::{ListPeople, PAGE_SIZE, UNKNOWN_SORT};
use crate::permissions::roles::DENIED;

/// POSTs the directory's server function as the page does (JSON).
async fn list(app: axum::Router, body: &str, session: Option<&str>) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(ListPeople::PATH)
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

const ALL: &str = r#"{"filter":{"search":"","sort_slug":"nombre"},"after":null}"#;

/// GETs a page as a browser at a pinned instant (`x-test-now`): the org
/// chart's seniority chips come from the company's day (L21).
async fn page_pinned(app: axum::Router, path: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(axum::http::header::ACCEPT, "text/html")
        .header("x-test-now", "2026-12-22T15:00:00Z")
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

/// Links the account `email` to legajo `legajo`.
async fn link(pool: &sqlx::PgPool, email: &str, legajo: Uuid) {
    sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
        .bind(legajo)
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
}

/// Takes the directory from Colaborador in the demo company.
async fn revoke(pool: &sqlx::PgPool) {
    sqlx::query(
        "DELETE FROM role_permissions \
         WHERE tenant_id = $1 AND role = 'collaborator' AND permission = 'usuarios.ver_directorio'",
    )
    .bind(DEMO_ORG_ID)
    .execute(pool)
    .await
    .unwrap();
}

/// A collaborator with a legajo, a leader (with that collaborator as
/// report), an admin and an account without a legajo, of the demo
/// company; returns the collaborator's legajo.
async fn seed_people(pool: &sqlx::PgPool) -> Uuid {
    for (email, role) in [
        ("admin@nexo.test", "admin"),
        ("lider@nexo.test", "employee"),
        ("colabora@nexo.test", "employee"),
        ("sin-legajo@nexo.test", "employee"),
    ] {
        seed_user(pool, email, role).await;
    }
    let boss = person(
        pool,
        DEMO_ORG_ID,
        "Lía",
        "Jefa",
        "lider@nexo.test",
        "2016-09-12",
    )
    .await;
    let colab = person(
        pool,
        DEMO_ORG_ID,
        "Camila",
        "González",
        "colabora@nexo.test",
        "2023-05-17",
    )
    .await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(boss)
        .bind(colab)
        .execute(pool)
        .await
        .unwrap();
    link(pool, "lider@nexo.test", boss).await;
    link(pool, "colabora@nexo.test", colab).await;
    colab
}

#[sqlx::test(migrations = "./migrations")]
async fn the_directory_answers_its_company_with_the_public_data_only(pool: sqlx::PgPool) {
    seed_people(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    let app = test_router(pool.clone());

    let (status, text) = list(app.clone(), ALL, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");

    for email in [
        "admin@nexo.test",
        "lider@nexo.test",
        "colabora@nexo.test",
        "sin-legajo@nexo.test",
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = list(app.clone(), ALL, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{email}: {text}");
        assert!(text.contains(r#""first_name":"Camila""#), "{email}: {text}");
        assert!(text.contains(r#""total":2"#), "{email}: {text}");
        assert!(!text.contains("Zoe"), "{email}: {text}");
        // The serialized answer: the projection of S6 and nothing else.
        let answer: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        let mut keys: Vec<String> = answer["rows"][0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "area",
                "email",
                "first_name",
                "hire_date",
                "id",
                "last_name",
                "position"
            ],
            "{email}"
        );
        for absent in [
            "5555",
            "1990",
            "Sede Centro",
            "status",
            "phone",
            "birth",
            "password",
            "role",
        ] {
            assert!(!text.contains(absent), "{email} {absent}: {text}");
        }
    }
    let session = login(app.clone(), "admin@otra.test").await;
    let (_, text) = list(app.clone(), ALL, Some(&session)).await;
    assert!(text.contains(r#""first_name":"Zoe""#), "{text}");
    assert!(!text.contains("Camila"), "{text}");

    // An unknown sort is refused through the boundary too.
    let session = login(app.clone(), "colabora@nexo.test").await;
    let body = r#"{"filter":{"search":"","sort_slug":"apellido"},"after":null}"#;
    let (status, text) = list(app.clone(), body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(UNKNOWN_SORT), "{text}");

    // Without the permission: the refusal of every guard, nothing listed;
    // Administrador keeps it.
    revoke(&pool).await;
    for email in [
        "lider@nexo.test",
        "colabora@nexo.test",
        "sin-legajo@nexo.test",
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = list(app.clone(), ALL, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
        assert!(!text.contains("Camila"), "{email}: {text}");
    }
    let session = login(app.clone(), "admin@nexo.test").await;
    let (status, _) = list(app.clone(), ALL, Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
}

/// The rows of a rendered directory, in order (`data-person`).
fn rows(body: &str) -> Vec<&str> {
    open_tags(body, "data-person=")
        .into_iter()
        .filter_map(|tag| attr(tag, "data-person"))
        .collect()
}

/// The tab strip of Personas (`<nav aria-label="Vistas de Personas">`).
fn tabs(body: &str) -> Option<&str> {
    let start = body.find(r#"aria-label="Vistas de Personas""#)?;
    let end = start + body[start..].find("</nav>")?;
    Some(&body[start..end])
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_renders_every_state_the_server_knows(pool: sqlx::PgPool) {
    let colab = seed_people(&pool).await;
    // Eleven people: one page of ten and "Cargar más".
    for n in 0..9 {
        person(
            &pool,
            DEMO_ORG_ID,
            "Persona",
            &format!("N{n}"),
            &format!("p{n}@nexo.test"),
            "2020-03-01",
        )
        .await;
    }
    let app = test_router(pool.clone());
    let session = login(app.clone(), "colabora@nexo.test").await;

    // Base: the tabs, the search, the count, ten rows and "Cargar más".
    let (status, _, body) = page_get(app.clone(), "/panel/personas", Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<h1"), "{body}");
    let strip = tabs(&body).expect("the tabs");
    assert_eq!(
        links(strip),
        [
            ("/panel/personas".to_owned(), true),
            ("/panel/organigrama".to_owned(), false)
        ]
    );
    assert!(body.contains(">Búsqueda</label>"), "{body}");
    assert!(
        body.contains(r#"placeholder="Buscar por nombre o email de la persona""#),
        "{body}"
    );
    assert!(body.contains(">Ordenar por</label>"), "{body}");
    assert!(body.contains("Nombre (A a Z)"), "{body}");
    assert!(body.contains(">11</b> personas encontradas</p>"), "{body}");
    assert_eq!(rows(&body).len(), 10, "{body}");
    assert!(body.contains("Cargar más"), "{body}");
    assert!(body.contains("10 de 11"), "{body}");
    let th = open_tags(&body, "aria-sort=");
    assert_eq!(th.len(), 1, "{body}");
    assert_eq!(attr(th[0], "aria-sort"), Some("ascending"));
    assert!(
        body.contains(r#"aria-label="Copiar el email de Camila González""#),
        "{body}"
    );
    assert!(body.contains("colabora@nexo.test"), "{body}");
    let chart = format!(r#"href="/panel/organigrama?persona={colab}""#);
    assert!(body.contains(&chart), "{body}");
    assert!(
        body.contains(r#"aria-label="Ver a Camila González en el organigrama""#),
        "{body}"
    );
    // The name leads to the public profile (T3).
    assert!(
        body.contains(&format!(r#"href="/panel/personas/{colab}""#)),
        "{body}"
    );
    // One link per row shown: the first page of the eleven people seeded.
    const { assert!(11 > PAGE_SIZE, "the seed fills more than a page") };
    assert_eq!(
        body.matches(r#"href="/panel/personas/"#).count(),
        PAGE_SIZE as usize,
        "{body}"
    );
    assert!(body.contains("Ingresó el 17/05/2023"), "{body}");
    assert!(body.contains(">17/05/2023</td>"), "{body}");
    // The navigation: Directorio is the current entry.
    assert!(links(sidebar(&body)).contains(&("/panel/personas".to_owned(), true)));

    // A search: the count says it and the match is marked.
    let (_, _, body) = page_get(app.clone(), "/panel/personas?q=gonz", Some(&session)).await;
    assert!(
        body.contains(">1</b> persona encontrada para «gonz»</p>"),
        "{body}"
    );
    assert_eq!(rows(&body), [colab.to_string()]);
    assert!(body.contains(">Gonz</mark>"), "{body}");
    assert!(body.contains("1 de 1"), "{body}");
    assert!(body.contains("Llegaste al final de la lista."), "{body}");
    assert!(!body.contains("Cargar más"), "{body}");
    assert!(
        body.contains(r#"value="gonz""#),
        "the search keeps its text: {body}"
    );

    // Nobody matches.
    let (_, _, body) = page_get(app.clone(), "/panel/personas?q=rodrigues", Some(&session)).await;
    assert!(
        body.contains(">0</b> personas encontradas para «rodrigues»</p>"),
        "{body}"
    );
    assert!(
        body.contains("No encontramos personas para «rodrigues»"),
        "{body}"
    );
    assert!(
        body.contains("Revisá cómo está escrito o probá con una parte del nombre o del email."),
        "{body}"
    );
    assert!(body.contains(r#"href="/panel/personas""#), "{body}");
    assert!(body.contains("Limpiar búsqueda"), "{body}");
    assert!(rows(&body).is_empty(), "{body}");

    // By hire date, both ways.
    let (_, _, body) = page_get(app.clone(), "/panel/personas?orden=ingreso", Some(&session)).await;
    assert!(
        body.contains("personas encontradas · ordenadas por fecha de ingreso, de la más antigua a la más nueva</p>"),
        "{body}"
    );
    let th = open_tags(&body, "aria-sort=");
    assert_eq!(th.len(), 1, "{body}");
    assert_eq!(attr(th[0], "aria-sort"), Some("ascending"));
    let lider: Uuid =
        sqlx::query_scalar("SELECT id FROM employees WHERE email = 'lider@nexo.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows(&body)[0], lider.to_string(), "the oldest first");
    let (_, _, body) = page_get(
        app.clone(),
        "/panel/personas?orden=ingreso-desc",
        Some(&session),
    )
    .await;
    assert!(
        body.contains("de la más nueva a la más antigua</p>"),
        "{body}"
    );
    let th = open_tags(&body, "aria-sort=");
    assert_eq!(attr(th[0], "aria-sort"), Some("descending"));
    assert_eq!(rows(&body)[0], colab.to_string(), "the newest first");

    // A sort the server does not know: its refusal, never the default.
    let (status, _, body) = page_get(
        app.clone(),
        "/panel/personas?orden=apellido",
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(UNKNOWN_SORT), "{body}");
    assert!(rows(&body).is_empty(), "{body}");

    // An account without a legajo reads it too (S18).
    let session = login(app.clone(), "sin-legajo@nexo.test").await;
    let (_, _, body) = page_get(app.clone(), "/panel/personas", Some(&session)).await;
    assert_eq!(rows(&body).len(), 10, "{body}");

    // Without the permission: the refusal, no tabs nor search, and the
    // entry leaves the navigation.
    revoke(&pool).await;
    let session = login(app.clone(), "colabora@nexo.test").await;
    let (status, _, body) = page_get(app.clone(), "/panel/personas", Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "{body}");
    assert!(tabs(&body).is_none(), "{body}");
    assert!(!body.contains(">Búsqueda</label>"), "{body}");
    assert!(rows(&body).is_empty(), "{body}");
    assert!(
        !sidebar(&body).contains(r#"href="/panel/personas""#),
        "{body}"
    );
    // The organigrama keeps its own tab only.
    let (_, _, body) = page_get(app.clone(), "/panel/organigrama", Some(&session)).await;
    assert_eq!(
        links(tabs(&body).expect("the tabs")),
        [("/panel/organigrama".to_owned(), true)]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_org_chart_shares_the_tabs_and_ignores_the_persona_parameter(pool: sqlx::PgPool) {
    let colab = seed_people(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "colabora@nexo.test").await;
    let (status, plain) = page_pinned(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        links(tabs(&plain).expect("the tabs")),
        [
            ("/panel/personas".to_owned(), false),
            ("/panel/organigrama".to_owned(), true)
        ]
    );
    // The page is a tab of Personas (T4, artboard 03).
    assert!(plain.contains(">Personas</h1>"), "{plain}");
    // `?persona=` (the directory's link, honoured in T5) changes nothing
    // today, whatever it carries.
    for query in [
        format!("?persona={colab}"),
        "?persona=no-es-un-id".to_owned(),
    ] {
        let (status, body) =
            page_pinned(app.clone(), &format!("/panel/organigrama{query}"), &session).await;
        assert_eq!(status, StatusCode::OK, "{query}");
        let main = |html: &str| element(html, "main").len();
        assert_eq!(main(&body), main(&plain), "{query}");
        assert_eq!(tabs(&body), tabs(&plain), "{query}");
    }
}

/// Defect F of the first browser check (L15): a copy is announced by a
/// status region that is always on the page (like `CopyField`), whose text
/// changes; on arrival it says nothing.
#[sqlx::test(migrations = "./migrations")]
async fn the_directory_has_a_status_region_for_the_copy(pool: sqlx::PgPool) {
    seed_people(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "colabora@nexo.test").await;
    let (status, _, body) = page_get(app.clone(), "/panel/personas", Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    let region = open_tags(&body, r#"data-personas="copiado""#);
    assert_eq!(region.len(), 1, "{body}");
    assert_eq!(attr(region[0], "role"), Some("status"));
    let start = body.find(r#"data-personas="copiado""#).unwrap();
    let end = start + body[start..].find("</p>").unwrap();
    assert!(!body[start..end].contains("Copiaste"), "silent on arrival");
}

/// Defect 6 of L16: on a narrow screen the "Ordenar por" select shrinks
/// with the row instead of widening the page.
#[sqlx::test(migrations = "./migrations")]
async fn the_sort_select_never_widens_the_page(pool: sqlx::PgPool) {
    seed_people(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "colabora@nexo.test").await;
    let (_, _, body) = page_get(app.clone(), "/panel/personas", Some(&session)).await;
    let select = open_tags(&body, r#"id="personas-orden""#);
    assert_eq!(select.len(), 1, "{body}");
    for class in ["min-w-0", "flex-1"] {
        assert!(has_class(select[0], class), "{class}: {}", select[0]);
    }
}

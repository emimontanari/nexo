//! The public profile through HTTP (T3 of `odd/tasks/personas.md`; S2, S6
//! and S11): its server function per caller (the serialized projection,
//! the same answer for whoever one may not see) and every state of
//! `/panel/personas/<id>` the server renders. The rules themselves are
//! proven on the database in `crate::people::profile_tests`.

use super::*;
use crate::people::profile::PersonProfile;
use crate::people::tests::person;
use crate::permissions::roles::DENIED;
use crate::shell::nav::OWN_LEGAJO_ROUTE;

/// 22/12/2026 at noon in Buenos Aires.
const NOW: &str = "2026-12-22T15:00:00Z";

/// POSTs the profile's server function as the page does.
async fn profile(app: axum::Router, id: &str, session: Option<&str>) -> (StatusCode, String) {
    let body = form_body(&[("id", id)]);
    let mut request = form_request(PersonProfile::PATH, &body, session);
    request
        .headers_mut()
        .insert("x-test-now", NOW.parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

/// GETs a page as a browser at [`NOW`].
async fn page_at(app: axum::Router, path: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(axum::http::header::ACCEPT, "text/html")
        .header("x-test-now", NOW)
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

async fn run(pool: &sqlx::PgPool, statement: &str, id: Uuid) {
    sqlx::query(statement).bind(id).execute(pool).await.unwrap();
}

/// Linked accounts of the demo company: Lucas (leader), Camila (his
/// report, Diseñadora UX of Tecnología), Ramiro (no position, área,
/// manager, birthday nor sede), an admin and an account without a legajo.
/// Returns (camila, lucas, ramiro).
async fn seed(pool: &sqlx::PgPool) -> (Uuid, Uuid, Uuid) {
    for (email, role) in [
        ("admin@nexo.test", "admin"),
        ("lucas@nexo.test", "employee"),
        ("camila@nexo.test", "employee"),
        ("sin-legajo@nexo.test", "employee"),
    ] {
        seed_user(pool, email, role).await;
    }
    let lucas = person(
        pool,
        DEMO_ORG_ID,
        "Lucas",
        "Ferreyra",
        "lucas@nexo.test",
        "2018-10-15",
    )
    .await;
    let camila = person(
        pool,
        DEMO_ORG_ID,
        "Camila",
        "González",
        "camila@nexo.test",
        "2023-05-17",
    )
    .await;
    let ramiro = person(
        pool,
        DEMO_ORG_ID,
        "Ramiro",
        "Ledesma",
        "ramiro@nexo.test",
        "2026-12-09",
    )
    .await;
    let tech: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Tecnología') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE employees SET manager_id = $1, department_id = $2, position = 'Diseñadora UX', \
         location = 'Oficina Palermo, Buenos Aires' WHERE id = $3",
    )
    .bind(lucas)
    .bind(tech)
    .bind(camila)
    .execute(pool)
    .await
    .unwrap();
    run(
        pool,
        "UPDATE employees SET position = '', birth_date = NULL, location = NULL WHERE id = $1",
        ramiro,
    )
    .await;
    for (email, legajo) in [("lucas@nexo.test", lucas), ("camila@nexo.test", camila)] {
        sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
            .bind(legajo)
            .bind(email)
            .execute(pool)
            .await
            .unwrap();
    }
    (camila, lucas, ramiro)
}

async fn revoke(pool: &sqlx::PgPool, permission: &str) {
    sqlx::query(
        "DELETE FROM role_permissions \
         WHERE tenant_id = $1 AND role = 'collaborator' AND permission = $2",
    )
    .bind(DEMO_ORG_ID)
    .bind(permission)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_server_function_answers_the_projection_and_hides_alike(pool: sqlx::PgPool) {
    let (camila, lucas, _) = seed(&pool).await;
    let other = seed_org(&pool, "otra").await;
    let foreign = person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    let gone = person(
        &pool,
        DEMO_ORG_ID,
        "Inactiva",
        "Prueba",
        "inactiva@nexo.test",
        "2019-01-02",
    )
    .await;
    run(
        &pool,
        "UPDATE employees SET status = 'inactive' WHERE id = $1",
        gone,
    )
    .await;
    let app = test_router(pool.clone());

    let (status, text) = profile(app.clone(), &camila.to_string(), None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");

    for email in [
        "admin@nexo.test",
        "lucas@nexo.test",
        "camila@nexo.test",
        "sin-legajo@nexo.test",
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = profile(app.clone(), &camila.to_string(), Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{email}: {text}");
        let answer: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        let mut keys: Vec<String> = answer.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "area",
                "birthday",
                "email",
                "first_name",
                "hire_date",
                "id",
                "last_name",
                "manager",
                "own",
                "position",
                "seniority",
                "site"
            ],
            "{email}"
        );
        assert_eq!(
            answer["birthday"],
            leptos::serde_json::json!({"day": 14, "month": 7})
        );
        assert_eq!(answer["manager"]["id"], lucas.to_string(), "{email}");
        assert_eq!(answer["seniority"], "3 años en la organización");
        assert_eq!(answer["own"], email == "camila@nexo.test", "{email}");
        for absent in ["1990", "5555", "phone", "status", "role", "password"] {
            assert!(!text.contains(absent), "{email} {absent}: {text}");
        }
        // Whoever one may not see: the same status and the same body.
        let mut answers = Vec::new();
        for id in [
            Uuid::new_v4().to_string(),
            "no-es-un-id".to_owned(),
            foreign.to_string(),
            gone.to_string(),
        ] {
            answers.push(profile(app.clone(), &id, Some(&session)).await);
        }
        assert_eq!(answers[0], (StatusCode::OK, "null".to_owned()), "{email}");
        assert!(
            answers.iter().all(|answer| *answer == answers[0]),
            "{email}: {answers:?}"
        );
    }

    revoke(&pool, "usuarios.ver_directorio").await;
    for email in [
        "lucas@nexo.test",
        "camila@nexo.test",
        "sin-legajo@nexo.test",
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = profile(app.clone(), &lucas.to_string(), Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
        assert!(!text.contains("Lucas"), "{email}: {text}");
    }
    let session = login(app.clone(), "admin@nexo.test").await;
    let (status, _) = profile(app.clone(), &lucas.to_string(), Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
}

/// The page's own content (after the shell): `data-personas="perfil"`.
fn page_body(body: &str) -> &str {
    let start = body.find(r#"data-personas="perfil""#).expect("the page");
    &body[start..]
}

/// The not-found section of a rendered profile, if any.
fn not_found(body: &str) -> Option<&str> {
    let start = body.find(r#"data-perfil="no-encontrado""#)?;
    let end = start + body[start..].find("</section>")?;
    Some(&body[start..end])
}

/// The `href` of the first link of `html` whose text ends with `text`.
fn anchor_href<'a>(html: &'a str, text: &str) -> Option<&'a str> {
    let close = html.find(&format!(">{text}</a>"))?;
    let open = html[..close].rfind("<a ")?;
    attr(&html[open..=close], "href")
}

/// The header's action links of a rendered profile.
fn actions(body: &str) -> Vec<(String, bool)> {
    let start = body.find(r#"data-perfil="acciones""#).expect("the actions");
    let end = start + body[start..].find("</div>").unwrap();
    links(&body[start..end])
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_renders_every_state_the_server_knows(pool: sqlx::PgPool) {
    let (camila, lucas, ramiro) = seed(&pool).await;
    let leap = person(
        &pool,
        DEMO_ORG_ID,
        "Bisiesta",
        "Prueba",
        "bisiesta@nexo.test",
        "2020-01-02",
    )
    .await;
    run(
        &pool,
        "UPDATE employees SET birth_date = '1992-02-29' WHERE id = $1",
        leap,
    )
    .await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "lucas@nexo.test").await;

    // A colleague.
    let (status, body) = page_at(app.clone(), &format!("/panel/personas/{camila}"), &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(">Camila González</h1>"), "{body}");
    assert!(body.contains("Diseñadora UX · Tecnología"), "{body}");
    assert!(body.contains("3 años en la organización"), "{body}");
    assert!(body.contains("Cumple el 14 de julio"), "{body}");
    assert!(!body.contains("1990"), "{body}");
    assert_eq!(
        actions(&body),
        [
            (format!("/panel/organigrama?persona={camila}"), false),
            ("mailto:camila@nexo.test".to_owned(), false),
        ]
    );
    assert!(
        body.contains(r#"aria-label="Ver a Camila en el organigrama""#),
        "{body}"
    );
    assert!(
        body.contains(r#"aria-label="Escribirle un email a Camila""#),
        "{body}"
    );
    assert!(
        body.contains(">Trabajo</h2>") && body.contains(">Datos</h2>"),
        "{body}"
    );
    assert!(
        body.contains(&format!(r#"href="/panel/personas/{lucas}""#)),
        "{body}"
    );
    assert!(body.contains(">Lucas Ferreyra</a>"), "{body}");
    assert!(body.contains("Oficina Palermo, Buenos Aires"), "{body}");
    assert!(body.contains(r#"href="mailto:camila@nexo.test""#), "{body}");
    assert!(body.contains("17/05/2023"), "{body}");
    assert!(body.contains(">14 de julio</dd>"), "{body}");
    assert_eq!(
        anchor_href(page_body(&body), "Directorio"),
        Some("/panel/personas"),
        "the way back: {body}"
    );
    assert!(!body.contains("Así te ven tus compañeros"), "{body}");
    // The directory stays the current entry of the navigation.
    assert!(links(sidebar(&body)).contains(&("/panel/personas".to_owned(), true)));

    // Missing data.
    let (_, body) = page_at(app.clone(), &format!("/panel/personas/{ramiro}"), &session).await;
    assert!(body.contains(">Ramiro Ledesma</h1>"), "{body}");
    assert!(body.contains("Sin puesto"), "{body}");
    assert!(body.contains("Sin área"), "{body}");
    assert!(body.contains("Sin jefe directo"), "{body}");
    assert!(
        body.contains("Menos de un año en la organización"),
        "{body}"
    );
    assert!(!body.contains("Cumple el"), "{body}");
    assert_eq!(
        body.matches("Sin cargar").count(),
        2,
        "sede and birthday: {body}"
    );

    // 29 February.
    let (_, body) = page_at(app.clone(), &format!("/panel/personas/{leap}"), &session).await;
    assert!(body.contains("Cumple el 29 de febrero"), "{body}");

    // One's own: the notice and "Ver mi legajo", no e-mail to oneself.
    let own = login(app.clone(), "camila@nexo.test").await;
    let (_, body) = page_at(app.clone(), &format!("/panel/personas/{camila}"), &own).await;
    assert!(
        body.contains("Así te ven tus compañeros. Si algún dato no es correcto, pedile a RR.HH. que lo actualice desde tu legajo."),
        "{body}"
    );
    assert_eq!(
        actions(&body),
        [
            ("/panel/legajo".to_owned(), false),
            (format!("/panel/organigrama?persona={camila}"), false),
        ]
    );
    assert!(
        body.contains(r#"aria-label="Verme en el organigrama""#),
        "{body}"
    );
    assert!(!body.contains("<input"), "nothing to edit: {body}");
    // "Ver mi legajo" leads to the page of one's legajo.
    let target = anchor_href(page_body(&body), "Ver mi legajo").expect("the link");
    assert_eq!(target, OWN_LEGAJO_ROUTE);
    let (status, legajo) = page_at(app.clone(), target, &own).await;
    assert_eq!(status, StatusCode::OK);
    assert!(legajo.contains(">Mi legajo</h1>"), "{legajo}");
    assert!(
        legajo.contains("camila@nexo.test"),
        "her own legajo: {legajo}"
    );

    // Nobody to show: the same page for every case.
    let other = seed_org(&pool, "otra").await;
    let foreign = person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    let mut pages = Vec::new();
    for id in [
        Uuid::new_v4().to_string(),
        "no-es-un-id".to_owned(),
        foreign.to_string(),
    ] {
        let (status, body) = page_at(app.clone(), &format!("/panel/personas/{id}"), &session).await;
        assert_eq!(status, StatusCode::OK, "{id}");
        let section = not_found(&body).expect("the not-found section");
        assert!(
            section.contains(">No encontramos a esta persona</h1>"),
            "{body}"
        );
        assert!(!body.contains("Zoe"), "{body}");
        pages.push(anchor_href(section, "Ir al directorio").map(str::to_owned));
    }
    assert!(
        pages
            .iter()
            .all(|href| href.as_deref() == Some("/panel/personas")),
        "{pages:?}"
    );

    // Without the organigrama: no button to it.
    revoke(&pool, "organigrama.ver").await;
    let session = login(app.clone(), "lucas@nexo.test").await;
    let (_, body) = page_at(app.clone(), &format!("/panel/personas/{camila}"), &session).await;
    assert_eq!(
        actions(&body),
        [("mailto:camila@nexo.test".to_owned(), false)]
    );

    // Without the directory: the refusal, nothing of her.
    revoke(&pool, "usuarios.ver_directorio").await;
    let session = login(app.clone(), "lucas@nexo.test").await;
    let (status, body) = page_at(app.clone(), &format!("/panel/personas/{camila}"), &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("Camila"), "{body}");
}

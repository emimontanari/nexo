//! What a screen says of a refusal: its sentence, without the framework's
//! text around it ([`crate::attendance::clock::refusal_text`]).

use super::permissions_http::save_collaborator;
use super::*;
use crate::auth::ssr::INVALID_CREDENTIALS;
use crate::comms::CreatePost;
use crate::culture::{CreateRecognition, DecideRedemption, RequestRedemption};
use crate::permissions::roles::DENIED;
use crate::permissions::{Permission, SystemRole};
use axum::http::header::ACCEPT;

/// Whether `page` says `message` in an element of its own, and nothing of
/// the framework's.
fn says_only(page: &str, message: &str) -> bool {
    page.contains(&format!(">{message}</")) && !page.contains("error running")
}

/// `form` posted to `action` from `page` without JavaScript: the page it
/// comes back to.
async fn comes_back(
    app: &axum::Router,
    page: &str,
    (action, form): (&str, &[(&str, &str)]),
    session: Option<&str>,
) -> String {
    let mut request = form_request(action, &form_body(form), session);
    let headers = request.headers_mut();
    headers.insert(ACCEPT, "text/html,*/*;q=0.8".parse().unwrap());
    headers.insert(
        "referer",
        format!("http://nexo.test{page}").parse().unwrap(),
    );
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FOUND, "{action}");
    let to = response.headers()[LOCATION].to_str().unwrap();
    let to = to.strip_prefix("http://nexo.test").unwrap_or(to);
    assert!(to.starts_with(&format!("{page}?")), "{action}: {to}");
    let (status, _, body) = page_get(app.clone(), to, session).await;
    assert_eq!(status, StatusCode::OK, "{to}");
    body
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_page_says_only_why(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let revoked = [
        Permission::RecognitionsView,
        Permission::Redeem,
        Permission::Celebrations,
    ];
    let rest: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Collaborator) && !revoked.contains(p))
        .collect();
    save_collaborator(app.clone(), &admin, &rest).await;
    let mut wrong = Vec::new();
    for path in [
        "/panel/reconocimientos",
        "/panel/canjes",
        "/panel/celebraciones",
    ] {
        let (status, _, page) = page_get(app.clone(), path, Some(&ana)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        if !says_only(&page, DENIED) {
            wrong.push(path);
        }
    }
    assert_eq!(wrong, [""; 0]);

    // No role loses «Mi legajo»: only a failure to read it shows there.
    let broken = "ALTER TABLE employees RENAME COLUMN phone TO telefono";
    sqlx::query(broken).execute(&pool).await.unwrap();
    let (_, _, page) = page_get(app, "/panel/legajo", Some(&ana)).await;
    let said = open_tags(&page, "bg-red-50");
    assert_eq!(said.len(), 1, "{page}");
    assert!(!page.contains("error running"), "{page}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_form_says_only_why(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    // A redemption to decide, and somebody to greet whatever the day is.
    let sql = "INSERT INTO redemptions (tenant_id, employee_id, points, description) \
               VALUES ($1, $2, 10, 'Entradas')";
    let query = sqlx::query(sql).bind(DEMO_ORG_ID).bind(ana);
    query.execute(&pool).await.unwrap();
    let sql = "UPDATE employees SET birth_date = current_date + 5 - interval '30 years'";
    sqlx::query(sql).execute(&pool).await.unwrap();
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let session = Some(admin.as_str());
    let id = Uuid::nil().to_string();

    let credentials = [("email", "ana@nexo.test"), ("password", "incorrecta")];
    let recognition = [
        ("to_employee_id", id.as_str()),
        ("value_id", &id),
        ("message", " "),
        ("points", "10"),
    ];
    let redemption = [("points", "0"), ("description", "Entradas")];
    let decision = [("id", id.as_str()), ("approve", "true")];
    let greeting = [("kind", "post"), ("body", " ")];
    let mut wrong = Vec::new();
    for (page, action, form, session, message) in [
        (
            "/acceso",
            Login::PATH,
            &credentials[..],
            None,
            INVALID_CREDENTIALS,
        ),
        (
            "/panel/reconocimientos",
            CreateRecognition::PATH,
            &recognition,
            session,
            "El mensaje no puede estar vacío.",
        ),
        (
            "/panel/canjes",
            RequestRedemption::PATH,
            &redemption,
            session,
            "Los puntos a canjear deben ser mayores a cero.",
        ),
        (
            "/panel/canjes",
            DecideRedemption::PATH,
            &decision,
            session,
            "La solicitud de canje no existe.",
        ),
        (
            "/panel/celebraciones",
            CreatePost::PATH,
            &greeting,
            session,
            "La publicación no puede estar vacía.",
        ),
    ] {
        let body = comes_back(&app, page, (action, form), session).await;
        if !says_only(&body, message) {
            wrong.push(message);
        }
    }
    assert_eq!(wrong, [""; 0]);
}

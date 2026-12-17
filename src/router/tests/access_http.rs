//! Access links through HTTP (S3 and S10 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10a; the defaults of L8): RR.HH.
//! invites a person, renews an invitation and issues a password-reset
//! link; the person chooses a password on the public page. Every instant is
//! fixed with the test-only `x-test-now` header: the 7-day and 24-hour
//! edges are exact, never slept through.

use super::*;
use crate::auth::access::{ChoosePassword, IssuedLink, EXPIRED, MISMATCH, TOO_SHORT};
use crate::employees::access::{InviteUser, RenewInvitation, ResetPasswordLink};
use crate::employees::users::ListUsers;
use crate::employees::users_tests::{at, NOW};
use chrono::{DateTime, Duration as Span, Utc};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGN_IN: &str = "Necesitás iniciar sesión.";
const DUPLICATE_EMAIL: &str = "Ya existe un legajo con ese email.";
const NOT_FOUND: &str = "El legajo no existe.";
const NO_ACCOUNT: &str = "Esta persona no tiene un usuario para ingresar.";
const ALREADY_IN: &str =
    "Esta persona ya ingresó a Nexo. Si no puede entrar, restablecé su contraseña.";
const DEACTIVATED: &str = "La persona está desactivada: reactivala antes de darle acceso.";

/// The error card of the public page, for every link that does not work.
const EXPIRED_TITLE: &str = "Este enlace venció";

/// POSTs a server function as a form, at instant `now`, with an optional
/// session; returns the status, the `Set-Cookie` and `Location` headers and
/// the body.
async fn call(
    app: axum::Router,
    path: &str,
    pairs: &[(&str, &str)],
    session: Option<&str>,
    now: DateTime<Utc>,
) -> (StatusCode, Option<String>, Option<String>, String) {
    let mut request = form_request(path, &form_body(pairs), session);
    request.headers_mut().insert(
        "x-test-now",
        axum::http::HeaderValue::from_str(&now.to_rfc3339()).unwrap(),
    );
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let cookie = set_cookie(&response);
    let location = response
        .headers()
        .get(LOCATION)
        .map(|value| value.to_str().unwrap().to_owned());
    (status, cookie, location, body_text(response).await)
}

/// GETs a public page at instant `now`.
async fn page_at(app: axum::Router, path: &str, now: DateTime<Utc>) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(axum::http::header::ACCEPT, "text/html")
        .header("x-test-now", now.to_rfc3339())
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

/// The issued link of a successful answer.
fn issued(status: StatusCode, body: &str) -> IssuedLink {
    assert_eq!(status, StatusCode::OK, "{body}");
    leptos::serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

/// Asserts a refusal carrying exactly `message`.
fn refused(status: StatusCode, body: &str, message: &str) {
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(body.contains(message), "expected {message:?}, got: {body}");
}

/// The token of a link path, after checking its shape.
fn token_of(link: &IssuedLink, prefix: &str) -> String {
    let token = link
        .path
        .strip_prefix(prefix)
        .unwrap_or_else(|| panic!("{} does not start with {prefix}", link.path));
    assert_eq!(token.len(), 64, "256 random bits, hex");
    assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    token.to_owned()
}

/// Everything that a refused write must leave as it was.
async fn snapshot(pool: &sqlx::PgPool) -> (i64, i64, i64, i64, Option<String>) {
    sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM employees), (SELECT COUNT(*) FROM users), \
                (SELECT COUNT(*) FROM access_links), (SELECT COUNT(*) FROM sessions), \
                (SELECT md5(string_agg(to_jsonb(l)::text, ',' ORDER BY l.user_id, l.purpose)) \
                 FROM access_links l)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The stored password hash of `email`.
async fn password_hash(pool: &sqlx::PgPool, email: &str) -> String {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Signs `email` in with `password`; returns whether it worked.
async fn signs_in(app: axum::Router, email: &str, password: &str) -> bool {
    login_attempt(app, email, password).await.status() == StatusCode::OK
}

/// An admin without legajo, a real leader (legajo with an active direct
/// report) and a collaborator (legajo); returns their sessions and the
/// legajo of the leader's report.
async fn people(pool: &sqlx::PgPool, app: axum::Router) -> (String, String, String, Uuid) {
    seed_user(pool, "admin@nexo.test", "admin").await;
    let leader = seed_linked_user(pool, DEMO_ORG_ID, "lider@nexo.test", "employee").await;
    let report = seed_linked_user(pool, DEMO_ORG_ID, "reporte@nexo.test", "employee").await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(leader)
        .bind(report)
        .execute(pool)
        .await
        .unwrap();
    seed_linked_user(pool, DEMO_ORG_ID, "colabora@nexo.test", "employee").await;
    (
        login(app.clone(), "admin@nexo.test").await,
        login(app.clone(), "lider@nexo.test").await,
        login(app, "colabora@nexo.test").await,
        report,
    )
}

/// Invites Ana Ruiz as the admin at `now`.
async fn invite_ana(app: axum::Router, admin: &str, now: DateTime<Utc>) -> IssuedLink {
    let (status, _, _, body) = call(
        app,
        InviteUser::PATH,
        &[
            ("first_name", " Ana "),
            ("last_name", "Ruiz"),
            ("email", "  Ana.Ruiz@Nexo.TEST "),
        ],
        Some(admin),
        now,
    )
    .await;
    issued(status, &body)
}

/// Chooses `password` (confirmed with `confirmation`) through a link.
async fn choose(
    app: axum::Router,
    purpose: &str,
    token: &str,
    password: &str,
    confirmation: &str,
    now: DateTime<Utc>,
) -> (StatusCode, Option<String>, Option<String>, String) {
    call(
        app,
        ChoosePassword::PATH,
        &[
            ("purpose", purpose),
            ("token", token),
            ("password", password),
            ("confirmation", confirmation),
        ],
        None,
        now,
    )
    .await
}

/// The `<section>` of the public page's error card.
fn expired_card(body: &str) -> &str {
    let at = body
        .find(EXPIRED_TITLE)
        .unwrap_or_else(|| panic!("no error card: {body}"));
    let start = body[..at].rfind("<section").unwrap();
    let end = at + body[at..].find("</section>").unwrap() + "</section>".len();
    &body[start..end]
}

#[sqlx::test(migrations = "./migrations")]
async fn inviting_creates_a_person_sin_ingresar_with_a_7_day_link(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let now = at(NOW);

    let link = invite_ana(app.clone(), &admin, now).await;
    let token = token_of(&link, "/invitacion/");
    assert_eq!(link.expires_at, now + Span::days(7));
    assert_eq!(
        link.expires_local.format("%d/%m/%Y %H:%M").to_string(),
        "21/12/2026 12:00",
        "in the company's zone"
    );

    // A legajo hired today (the company's day) and an account that never
    // signed in, linked to it, with the normalized e-mail.
    let (employee, first, last, email, hire, status): (
        Uuid,
        String,
        String,
        String,
        String,
        String,
    ) = sqlx::query_as(
        "SELECT id, first_name, last_name, email, hire_date::text, status FROM employees \
             WHERE email = 'ana.ruiz@nexo.test'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(employee, link.employee_id);
    assert_eq!(
        (
            first.as_str(),
            last.as_str(),
            email.as_str(),
            hire.as_str(),
            status.as_str()
        ),
        ("Ana", "Ruiz", "ana.ruiz@nexo.test", "2026-12-14", "active")
    );
    let (role, linked, signed): (String, Option<Uuid>, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT role, employee_id, first_sign_in_at FROM users WHERE email = 'ana.ruiz@nexo.test'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (role.as_str(), linked, signed),
        ("employee", Some(employee), None)
    );
    // Nobody can sign in with the password the account was created with.
    assert!(!signs_in(app.clone(), "ana.ruiz@nexo.test", "").await);

    // Only the token's SHA-256 is stored, never the token.
    let (purpose, hash, expires, row): (String, Vec<u8>, DateTime<Utc>, String) = sqlx::query_as(
        "SELECT purpose, token_hash, expires_at, to_jsonb(l)::text FROM access_links l",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(purpose, "invitation");
    assert_eq!(hash, Sha256::digest(token.as_bytes()).to_vec());
    assert_eq!(expires, now + Span::days(7));
    assert!(!row.contains(&token), "{row}");

    // The list shows the person "Sin ingresar".
    let list = r#"{"filter":{"search":"ana","states":[],"areas":[],"positions":[]},"after":null}"#;
    let request = Request::builder()
        .method("POST")
        .uri(ListUsers::PATH)
        .header(CONTENT_TYPE, "application/json")
        .header(COOKIE, format!("nexo_session={admin}"))
        .body(Body::from(list))
        .unwrap();
    let body = body_text(app.oneshot(request).await.unwrap()).await;
    assert!(body.contains(r#""state":"NotSignedIn""#), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn only_rrhh_issues_links_and_a_refusal_writes_nothing(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, leader, collaborator, report) = people(&pool, app.clone()).await;
    let now = at(NOW);
    let report = report.to_string();
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "sola@otra.test", "admin").await;
    let before = snapshot(&pool).await;

    // Neither a leader over their report nor a collaborator; signed out
    // neither.
    let invite = [
        ("first_name", "Eva"),
        ("last_name", "Paz"),
        ("email", "eva@nexo.test"),
    ];
    for (session, message) in [
        (Some(leader.as_str()), DENIED),
        (Some(collaborator.as_str()), DENIED),
        (None, SIGN_IN),
    ] {
        let (status, _, _, body) = call(app.clone(), InviteUser::PATH, &invite, session, now).await;
        refused(status, &body, message);
        for path in [RenewInvitation::PATH, ResetPasswordLink::PATH] {
            let (status, _, _, body) =
                call(app.clone(), path, &[("id", &report)], session, now).await;
            refused(status, &body, message);
        }
    }
    assert_eq!(snapshot(&pool).await, before);

    // The legajo's own rules, as the legajo form applies them.
    for (pairs, message) in [
        (
            [
                ("first_name", " "),
                ("last_name", "Paz"),
                ("email", "eva@nexo.test"),
            ],
            "Nombre y apellido son obligatorios.",
        ),
        (
            [
                ("first_name", "Eva"),
                ("last_name", "Paz"),
                ("email", "eva"),
            ],
            "El email no parece válido.",
        ),
        (
            [
                ("first_name", "Eva"),
                ("last_name", "Paz"),
                ("email", "Reporte@nexo.test"),
            ],
            DUPLICATE_EMAIL,
        ),
        // An account of another company: the same words, nothing about it.
        (
            [
                ("first_name", "Eva"),
                ("last_name", "Paz"),
                ("email", "sola@otra.test"),
            ],
            DUPLICATE_EMAIL,
        ),
    ] {
        let (status, _, _, body) =
            call(app.clone(), InviteUser::PATH, &pairs, Some(&admin), now).await;
        refused(status, &body, message);
        assert!(!body.contains("otra"), "{body}");
    }
    assert_eq!(snapshot(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn renewing_an_invitation_replaces_the_previous_link(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let now = at(NOW);
    let first = invite_ana(app.clone(), &admin, now).await;
    let first_token = token_of(&first, "/invitacion/");
    let id = first.employee_id.to_string();

    let later = now + Span::days(3);
    let (status, _, _, body) = call(
        app.clone(),
        RenewInvitation::PATH,
        &[("id", &id)],
        Some(&admin),
        later,
    )
    .await;
    let second = issued(status, &body);
    let second_token = token_of(&second, "/invitacion/");
    assert_ne!(first_token, second_token);
    assert_eq!(second.employee_id, first.employee_id);
    assert_eq!(second.expires_at, later + Span::days(7));

    // The replaced link shows the error card; the new one, the form.
    let (_, body) = page_at(app.clone(), &first.path, later).await;
    expired_card(&body);
    let (status, body) = page_at(app.clone(), &second.path, later).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Hola, Ana"), "{body}");
    let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM access_links")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 1, "one live link per person and purpose");
    let (status, _, _, body) = choose(
        app.clone(),
        "invitation",
        &first_token,
        "nubes-de-marzo",
        "nubes-de-marzo",
        later,
    )
    .await;
    refused(status, &body, EXPIRED);

    // Refusals: someone who already signed in, a legajo without an
    // account, another company's legajo, an unknown id.
    let signed = seed_linked_user(&pool, DEMO_ORG_ID, "ya@nexo.test", "employee").await;
    login(app.clone(), "ya@nexo.test").await;
    let without = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Sin', 'Cuenta', 'sin@nexo.test', '', '2026-01-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let other = seed_org(&pool, "otra").await;
    let foreign = seed_linked_user(&pool, other, "ajena@otra.test", "employee").await;
    let before = snapshot(&pool).await;
    for (id, message) in [
        (signed, ALREADY_IN),
        (without, NO_ACCOUNT),
        (foreign, NOT_FOUND),
        (Uuid::new_v4(), NOT_FOUND),
    ] {
        let (status, _, _, body) = call(
            app.clone(),
            RenewInvitation::PATH,
            &[("id", &id.to_string())],
            Some(&admin),
            later,
        )
        .await;
        refused(status, &body, message);
    }
    for (id, message) in [(without, NO_ACCOUNT), (foreign, NOT_FOUND)] {
        let (status, _, _, body) = call(
            app.clone(),
            ResetPasswordLink::PATH,
            &[("id", &id.to_string())],
            Some(&admin),
            later,
        )
        .await;
        refused(status, &body, message);
    }
    assert_eq!(snapshot(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_invitation_page_works_for_7_days_and_never_tells_why_not(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    sqlx::query("UPDATE organizations SET name = 'Nexo Demo' WHERE id = $1")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let now = at(NOW);
    let link = invite_ana(app.clone(), &admin, now).await;

    // One second before 7 days: the form, as the artboard writes it.
    let edge = now + Span::days(7);
    let (status, body) = page_at(app.clone(), &link.path, edge - Span::seconds(1)).await;
    assert_eq!(status, StatusCode::OK);
    for text in [
        "Nexo Demo",
        "Hola, Ana",
        "Elegí una contraseña para entrar a Nexo Demo.",
        "Tu email",
        r#"value="ana.ruiz@nexo.test""#,
        "Es tu usuario para ingresar.",
        "Contraseña nueva",
        r#"aria-label="Mostrar la contraseña""#,
        "Al menos 8 caracteres.",
        "Repetí la contraseña",
        "Guardar contraseña e ingresar",
        "Este enlace vence el 21/12/2026.",
        "Nexo · Plataforma de recursos humanos",
    ] {
        assert!(body.contains(text), "missing {text:?}: {body}");
    }
    assert!(!body.contains(EXPIRED_TITLE));
    // Rendered in place (L13), as HTML the browser keeps.
    assert!(element(&body, "main").contains("Guardar contraseña e ingresar"));
    assert_eq!(nesting_violations(&body), Vec::<String>::new());

    // At 7 days: the error card, which names neither the person nor the
    // company.
    let (status, body) = page_at(app.clone(), &link.path, edge).await;
    assert_eq!(status, StatusCode::OK);
    let card = expired_card(&body).to_owned();
    for text in [
        "Los enlaces para elegir la contraseña duran 7 días.",
        "Pedile uno nuevo a quien administra Nexo en tu organización.",
        "Ya tengo contraseña: iniciar sesión",
        r#"href="/acceso""#,
    ] {
        assert!(card.contains(text), "missing {text:?}: {card}");
    }
    for leak in ["ana.ruiz", "Ana", "Nexo Demo"] {
        assert!(!body.contains(leak), "{leak} leaked: {body}");
    }
    assert!(element(&body, "main").contains(EXPIRED_TITLE));
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    // An unknown token, a used one and a replaced one: the same card.
    let (_, unknown) = page_at(
        app.clone(),
        &format!("/invitacion/{}", "ab".repeat(32)),
        now,
    )
    .await;
    assert_eq!(expired_card(&unknown), card);
    let (_, garbage) = page_at(app.clone(), "/invitacion/x", now).await;
    assert_eq!(expired_card(&garbage), card);
    let token = token_of(&link, "/invitacion/");
    let (status, ..) = choose(
        app.clone(),
        "invitation",
        &token,
        "nubes-de-marzo",
        "nubes-de-marzo",
        now,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, used) = page_at(app.clone(), &link.path, now).await;
    assert_eq!(expired_card(&used), card);
    // The same token under the other purpose is no link either.
    let (_, other) = page_at(app.clone(), &format!("/restablecer/{token}"), now).await;
    assert!(expired_card(&other).contains("duran 24 horas"));
}

#[sqlx::test(migrations = "./migrations")]
async fn choosing_a_password_signs_in_once(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let now = at(NOW);
    let link = invite_ana(app.clone(), &admin, now).await;
    let token = token_of(&link, "/invitacion/");
    let at_use = now + Span::days(7) - Span::seconds(1);
    let hash = password_hash(&pool, "ana.ruiz@nexo.test").await;
    let before = snapshot(&pool).await;

    // 7 characters; 8 with a different confirmation: refused, nothing
    // changes.
    for (password, confirmation, message) in [
        ("1234567", "1234567", TOO_SHORT),
        ("ñandú-7", "ñandú-7", TOO_SHORT),
        ("nubes-de-marzo", "nubes-de-mazo", MISMATCH),
    ] {
        let (status, cookie, _, body) = choose(
            app.clone(),
            "invitation",
            &token,
            password,
            confirmation,
            at_use,
        )
        .await;
        refused(status, &body, message);
        assert_eq!(cookie, None);
    }
    assert_eq!(snapshot(&pool).await, before);
    assert_eq!(password_hash(&pool, "ana.ruiz@nexo.test").await, hash);

    // At the edge of 7 days the link no longer works.
    let (status, cookie, _, body) = choose(
        app.clone(),
        "invitation",
        &token,
        "12345678",
        "12345678",
        now + Span::days(7),
    )
    .await;
    refused(status, &body, EXPIRED);
    assert_eq!(cookie, None);
    assert_eq!(snapshot(&pool).await, before);

    // Exactly 8 characters, confirmed: the password is set, the person is
    // signed in and sent to the panel, the link is gone.
    let (status, cookie, location, body) = choose(
        app.clone(),
        "invitation",
        &token,
        "12345678",
        "12345678",
        at_use,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(location.as_deref(), Some("/panel"));
    let cookie = cookie.expect("a session cookie");
    let session = cookie
        .strip_prefix("nexo_session=")
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let (status, _, body) = page_get(app.clone(), "/panel", Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Ana Ruiz"), "{body}");
    assert_eq!(sessions_of(&pool, "ana.ruiz@nexo.test").await, 1);
    let signed: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT first_sign_in_at FROM users WHERE email = 'ana.ruiz@nexo.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(signed.is_some(), "no longer Sin ingresar");
    let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM access_links")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 0);
    assert!(signs_in(app.clone(), "ana.ruiz@nexo.test", "12345678").await);

    // Used once: never again.
    let after = snapshot(&pool).await;
    let (status, cookie, _, body) = choose(
        app.clone(),
        "invitation",
        &token,
        "otra-clave-1",
        "otra-clave-1",
        at_use,
    )
    .await;
    refused(status, &body, EXPIRED);
    assert_eq!(cookie, None);
    assert_eq!(snapshot(&pool).await, after);
    // A renewal is refused now that she signed in.
    let (status, _, _, body) = call(
        app.clone(),
        RenewInvitation::PATH,
        &[("id", &link.employee_id.to_string())],
        Some(&admin),
        at_use,
    )
    .await;
    refused(status, &body, ALREADY_IN);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_reset_link_lasts_24_hours_and_ends_the_other_sessions(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let luna = seed_linked_user(&pool, DEMO_ORG_ID, "luna@nexo.test", "admin").await;
    let open = login(app.clone(), "luna@nexo.test").await;
    let now = at(NOW);
    let id = luna.to_string();

    let (status, _, _, body) = call(
        app.clone(),
        ResetPasswordLink::PATH,
        &[("id", &id)],
        Some(&admin),
        now,
    )
    .await;
    let first = issued(status, &body);
    let first_token = token_of(&first, "/restablecer/");
    assert_eq!(first.expires_at, now + Span::hours(24));
    // Until it is used, the current password still works.
    assert!(signs_in(app.clone(), "luna@nexo.test", PASSWORD).await);
    assert_eq!(sessions_of(&pool, "luna@nexo.test").await, 2);

    // 24 hours: the edge.
    let (_, body) = page_at(
        app.clone(),
        &first.path,
        now + Span::hours(24) - Span::seconds(1),
    )
    .await;
    assert!(body.contains("Hola, Test"), "{body}");
    let (_, body) = page_at(app.clone(), &first.path, now + Span::hours(24)).await;
    assert!(expired_card(&body).contains("duran 24 horas"), "{body}");
    let (status, _, _, body) = choose(
        app.clone(),
        "reset",
        &first_token,
        "luna-nueva-1",
        "luna-nueva-1",
        now + Span::hours(24),
    )
    .await;
    refused(status, &body, EXPIRED);

    // A new reset link replaces it; an invitation of the same account is
    // another purpose and stays until the reset is used.
    let later = now + Span::hours(30);
    let (status, _, _, body) = call(
        app.clone(),
        ResetPasswordLink::PATH,
        &[("id", &id)],
        Some(&admin),
        later,
    )
    .await;
    let second = issued(status, &body);
    let second_token = token_of(&second, "/restablecer/");
    let (_, body) = page_at(app.clone(), &first.path, later).await;
    expired_card(&body);
    let invitation = sqlx::query(
        "INSERT INTO access_links (user_id, purpose, tenant_id, token_hash, expires_at) \
         SELECT id, 'invitation', tenant_id, $1, $2 FROM users WHERE email = 'luna@nexo.test'",
    )
    .bind(Sha256::digest(b"invitacion-pendiente").to_vec())
    .bind(later + Span::days(7))
    .execute(&pool)
    .await;
    invitation.unwrap();

    // Used: the new password works, the old one does not, every other
    // session ended, every other link of the account is gone, and her
    // Administrador role is untouched.
    let (status, cookie, location, body) = choose(
        app.clone(),
        "reset",
        &second_token,
        "luna-nueva-1",
        "luna-nueva-1",
        later + Span::hours(1),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(location.as_deref(), Some("/panel"));
    assert!(cookie.is_some());
    assert_eq!(
        sessions_of(&pool, "luna@nexo.test").await,
        1,
        "only the new one"
    );
    assert_signed_out(app.clone(), &open, "luna's old session").await;
    let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM access_links")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 0);
    assert!(!signs_in(app.clone(), "luna@nexo.test", PASSWORD).await);
    assert!(signs_in(app.clone(), "luna@nexo.test", "luna-nueva-1").await);
    let role: String = sqlx::query_scalar("SELECT role FROM users WHERE email = 'luna@nexo.test'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(role, "admin");
}

#[sqlx::test(migrations = "./migrations")]
async fn deactivated_people_get_no_links_and_theirs_stop_working(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let now = at(NOW);
    let link = invite_ana(app.clone(), &admin, now).await;
    let token = token_of(&link, "/invitacion/");
    let id = link.employee_id.to_string();

    let response = form_post(
        app.clone(),
        DeactivateEmployee::PATH,
        &form_body(&[("id", &id)]),
        Some(&admin),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let (_, body) = page_at(app.clone(), &link.path, now).await;
    expired_card(&body);
    let before = snapshot(&pool).await;
    let (status, cookie, _, body) = choose(
        app.clone(),
        "invitation",
        &token,
        "12345678",
        "12345678",
        now,
    )
    .await;
    refused(status, &body, EXPIRED);
    assert_eq!(cookie, None);
    for path in [RenewInvitation::PATH, ResetPasswordLink::PATH] {
        let (status, _, _, body) = call(app.clone(), path, &[("id", &id)], Some(&admin), now).await;
        refused(status, &body, DEACTIVATED);
    }
    assert_eq!(snapshot(&pool).await, before);

    // Reactivated, the old link does not come back.
    let response = form_post(
        app.clone(),
        ReactivateEmployee::PATH,
        &form_body(&[("id", &id)]),
        Some(&admin),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let (_, body) = page_at(app.clone(), &link.path, now).await;
    expired_card(&body);
}

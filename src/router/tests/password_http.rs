//! Changing one's own password in «Mi legajo» (T9 of
//! `odd/tasks/piloto.md`, [`crate::auth::password`]) through the router.

use super::access_http::{hold_lock, lock_waiters, signs_in};
use super::*;
use crate::auth::access::{MISMATCH, TOO_SHORT};
use crate::auth::password::{ChangePassword, CHANGED, SAME, WRONG_CURRENT};
use axum::http::header::ACCEPT;

const ANA: &str = "ana@nexo.test";
const NEW: &str = "nubes-de-marzo";
const PAGE: &str = "/panel/legajo";

/// The form with these three passwords.
fn form(current: &str, password: &str, confirmation: &str) -> String {
    form_body(&[
        ("current", current),
        ("password", password),
        ("confirmation", confirmation),
    ])
}

/// Posts the form as the client does; the status and the body.
async fn change(
    app: &axum::Router,
    session: Option<&str>,
    (current, password, confirmation): (&str, &str, &str),
) -> (StatusCode, String) {
    let body = form(current, password, confirmation);
    let response = form_post(app.clone(), ChangePassword::PATH, &body, session).await;
    let status = response.status();
    assert_eq!(set_cookie(&response), None, "the session is the same one");
    assert_eq!(response.headers().get(LOCATION), None);
    (status, body_text(response).await)
}

/// Every account, session and access link, to tell that nothing changed.
async fn stored(pool: &sqlx::PgPool) -> Vec<Option<String>> {
    let mut rows = Vec::new();
    for table in ["users", "sessions", "access_links"] {
        let query = format!(
            "SELECT string_agg(to_jsonb(t)::text, ',' ORDER BY to_jsonb(t)::text) FROM {table} t"
        );
        rows.push(sqlx::query_scalar(&query).fetch_one(pool).await.unwrap());
    }
    rows
}

/// The e-mail of who is signed in with `session`, if anybody.
async fn who(app: &axum::Router, session: &str) -> Option<String> {
    let response = form_post(app.clone(), CurrentUser::PATH, "", Some(session)).await;
    let user: Option<crate::auth::AuthUser> =
        leptos::serde_json::from_str(&body_text(response).await).unwrap();
    user.map(|user| user.email)
}

#[sqlx::test(migrations = "./migrations")]
async fn changing_it_closes_the_persons_other_sessions_only(pool: sqlx::PgPool) {
    let org_b = seed_org(&pool, "empresa-b").await;
    seed_linked_user(&pool, DEMO_ORG_ID, ANA, "employee").await;
    seed_user(&pool, "beto@nexo.test", "admin").await;
    seed_user_in(&pool, org_b, "eva@empresa-b.test", "admin").await;
    let app = test_router(pool.clone());
    let this = login(app.clone(), ANA).await;
    let phone = login(app.clone(), ANA).await;
    let beto = login(app.clone(), "beto@nexo.test").await;
    let eva = login(app.clone(), "eva@empresa-b.test").await;
    let others = "SELECT string_agg(password_hash, ',' ORDER BY email) FROM users \
                  WHERE email <> 'ana@nexo.test'";
    let before: String = sqlx::query_scalar(others).fetch_one(&pool).await.unwrap();

    let (status, body) = change(&app, Some(&this), (PASSWORD, NEW, NEW)).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    assert_eq!(who(&app, &this).await.as_deref(), Some(ANA));
    assert_signed_out(app.clone(), &phone, "her phone").await;
    assert_eq!(who(&app, &beto).await.as_deref(), Some("beto@nexo.test"));
    assert_eq!(who(&app, &eva).await.as_deref(), Some("eva@empresa-b.test"));
    let after: String = sqlx::query_scalar(others).fetch_one(&pool).await.unwrap();
    assert_eq!(after, before);
    assert!(!signs_in(app.clone(), ANA, PASSWORD).await);
    assert!(signs_in(app, ANA, NEW).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refusal_changes_nothing(pool: sqlx::PgPool) {
    seed_user(&pool, ANA, "employee").await;
    seed_user(&pool, "beto@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), ANA).await;
    login(app.clone(), ANA).await;
    let sql = "UPDATE users SET password_hash = $1 WHERE email = 'beto@nexo.test'";
    let hash = hash_password("clave-de-beto").unwrap();
    sqlx::query(sql).bind(hash).execute(&pool).await.unwrap();
    let before = stored(&pool).await;
    let signed_out = "Necesitás iniciar sesión.";
    let session = Some(ana.as_str());
    for (session, typed, message) in [
        (session, ("otra-clave", NEW, NEW), WRONG_CURRENT),
        (session, ("", NEW, NEW), WRONG_CURRENT),
        (session, ("clave-de-beto", NEW, NEW), WRONG_CURRENT),
        (session, (PASSWORD, "1234567", "1234567"), TOO_SHORT),
        (session, (PASSWORD, "", ""), TOO_SHORT),
        (session, (PASSWORD, NEW, "nubes-de-mazo"), MISMATCH),
        (session, (PASSWORD, PASSWORD, PASSWORD), SAME),
        (None, (PASSWORD, NEW, NEW), signed_out),
        (Some("desconocida"), (PASSWORD, NEW, NEW), signed_out),
    ] {
        let (status, body) = change(&app, session, typed).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{typed:?}");
        assert_eq!(body, format!("ServerError|{message}"), "{typed:?}");
        assert_eq!(stored(&pool).await, before, "{typed:?}");
    }
}

/// An open session is no way to guess the password past the login's
/// limits: a wrong one is a failed login of the account and the address.
#[sqlx::test(migrations = "./migrations")]
async fn a_wrong_current_password_is_a_failed_login(pool: sqlx::PgPool) {
    seed_user(&pool, ANA, "employee").await;
    let limiter = fast_backoff_limiter();
    let app = test_router_with(pool.clone(), limiter.clone());
    let ana = login(app.clone(), ANA).await;
    let peer: SocketAddr = "203.0.113.7:50000".parse().unwrap();
    let post = |current: &'static str| {
        let mut request = form_request(ChangePassword::PATH, &form(current, NEW, NEW), Some(&ana));
        request.extensions_mut().insert(ConnectInfo(peer));
        let app = app.clone();
        async move {
            let response = app.oneshot(request).await.unwrap();
            (response.status(), body_text(response).await)
        }
    };
    for i in 1..crate::auth::ssr::MAX_FAILED_LOGINS_PER_IP {
        let email = format!("nadie{i}@nexo.test");
        limiter.try_acquire(&email, Some(peer.ip())).unwrap();
    }
    let before = stored(&pool).await;
    let tracked = limiter.tracked_keys();
    let (status, body) = post("otra-clave").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(body.contains(WRONG_CURRENT), "{body}");
    assert_eq!(limiter.tracked_keys(), tracked + 1, "her e-mail");

    // The address is over its limit: not even the right one is checked.
    let (status, body) = post(PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(body.contains(TOO_MANY_ATTEMPTS), "{body}");
    assert_eq!(stored(&pool).await, before);
    let response = login_from(app.clone(), peer, ANA, PASSWORD, None).await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
}

/// A reset (or a deactivation) that ends the session while the change is on
/// its way wins: the change writes nothing.
#[sqlx::test(migrations = "./migrations")]
async fn a_session_that_ended_meanwhile_changes_nothing(pool: sqlx::PgPool) {
    seed_user(&pool, ANA, "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), ANA).await;
    let mut held = hold_lock(&pool).await;
    let changing = {
        let (app, ana) = (app.clone(), ana.clone());
        tokio::spawn(async move { change(&app, Some(&ana), (PASSWORD, NEW, NEW)).await })
    };
    assert!(lock_waiters(&pool, 1).await, "it takes the company's lock");
    let ended = sqlx::query("DELETE FROM sessions")
        .execute(&mut *held)
        .await;
    assert_eq!(ended.unwrap().rows_affected(), 1);
    held.commit().await.unwrap();
    let (status, body) = changing.await.unwrap();
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(body.contains("Necesitás iniciar sesión."), "{body}");
    assert!(signs_in(app, ANA, PASSWORD).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_javascript_the_page_says_how_it_went(pool: sqlx::PgPool) {
    // Nobody needs a legajo to have a password.
    seed_user(&pool, ANA, "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), ANA).await;
    let (status, _, page) = page_get(app.clone(), PAGE, Some(&ana)).await;
    assert_eq!(status, StatusCode::OK);
    for name in ["current", "password", "confirmation"] {
        let field = open_tags(&page, &format!(r#"name="{name}""#));
        assert_eq!(field.len(), 1, "{name}: {page}");
        assert_eq!(attr(field[0], "type"), Some("password"), "{name}");
    }
    let action = open_tags(&page, &format!(r#"action="{}""#, ChangePassword::PATH));
    assert_eq!(attr(action[0], "method"), Some("post"), "{action:?}");
    assert!(!page.contains(CHANGED), "{page}");
    assert_eq!(nesting_violations(&page), Vec::<String>::new());

    // Refused twice in a row, then changed: the page reads the last answer.
    let mut from = PAGE.to_owned();
    for (current, password, confirmation, message) in [
        ("otra-clave", NEW, NEW, WRONG_CURRENT),
        (PASSWORD, NEW, "nubes-de-mazo", MISMATCH),
        (PASSWORD, NEW, NEW, CHANGED),
        (NEW, NEW, NEW, SAME),
    ] {
        let form = form(current, password, confirmation);
        let mut request = form_request(ChangePassword::PATH, &form, Some(&ana));
        let headers = request.headers_mut();
        headers.insert(ACCEPT, "text/html,*/*;q=0.8".parse().unwrap());
        headers.insert(
            "referer",
            format!("http://nexo.test{from}").parse().unwrap(),
        );
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FOUND, "{message}");
        from = response.headers()[LOCATION].to_str().unwrap().to_owned();
        assert!(from.starts_with(&format!("{PAGE}?")), "{from}");
        assert!(!from.contains(PASSWORD) && !from.contains(NEW), "{from}");
        let (_, _, page) = page_get(app.clone(), &from, Some(&ana)).await;
        for other in [WRONG_CURRENT, MISMATCH, CHANGED, SAME] {
            let shown = page.contains(&format!("{other}</p>"));
            assert_eq!(shown, other == message, "{other} after {message}: {page}");
        }
    }
    assert!(signs_in(app, ANA, NEW).await);
}

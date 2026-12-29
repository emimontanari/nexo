//! Changing one's own password in «Mi legajo» (T9 of
//! `odd/tasks/piloto.md`, [`crate::auth::password`]) through the router.

use super::access_http::{hold_lock, lock_waiters, signs_in};
use super::*;
use crate::auth::access::ssr::issue;
use crate::auth::access::{ChoosePassword, LinkPurpose, EXPIRED, MISMATCH, TOO_SHORT};
use crate::auth::password::{ChangePassword, PasswordForm, CHANGED, SAME, WRONG_CURRENT};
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

/// A person with the account `email` and a reset link just issued for it;
/// the link's path.
async fn reset_link(pool: &sqlx::PgPool, email: &str) -> String {
    let legajo = seed_linked_user(pool, DEMO_ORG_ID, email, "employee").await;
    let user = sqlx::query_scalar("SELECT id FROM users WHERE employee_id = $1");
    let user: Uuid = user.bind(legajo).fetch_one(pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let (purpose, now) = (LinkPurpose::Reset, chrono::Utc::now());
    let link = issue(&mut conn, DEMO_ORG_ID, user, legajo, purpose, now).await;
    link.unwrap().path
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

/// Whoever holds a reset link issued before the change could otherwise set
/// another password.
#[sqlx::test(migrations = "./migrations")]
async fn changing_it_cancels_the_persons_pending_links_only(pool: sqlx::PgPool) {
    let anas = reset_link(&pool, ANA).await;
    let betos = reset_link(&pool, "beto@nexo.test").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), ANA).await;
    let works = |link: String| {
        let app = app.clone();
        async move {
            let (_, _, page) = page_get(app, &link, None).await;
            let works = page.contains("Hola, Test");
            assert_eq!(page.contains("Este enlace venció"), !works, "{page}");
            works
        }
    };
    // Refused, it cancels nothing.
    let (_, body) = change(&app, Some(&ana), ("otra-clave", NEW, NEW)).await;
    assert!(body.contains(WRONG_CURRENT), "{body}");
    assert!(works(anas.clone()).await);

    let (status, body) = change(&app, Some(&ana), (PASSWORD, NEW, NEW)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!works(anas.clone()).await, "her link");
    assert!(works(betos).await, "his link");
    let before = stored(&pool).await;
    let form = form_body(&[
        ("purpose", "reset"),
        ("token", anas.strip_prefix("/restablecer/").unwrap()),
        ("password", "clave-de-otro"),
        ("confirmation", "clave-de-otro"),
    ]);
    let response = form_post(app.clone(), ChoosePassword::PATH, &form, None).await;
    assert_eq!(set_cookie(&response), None);
    assert!(body_text(response).await.contains(EXPIRED));
    assert_eq!(stored(&pool).await, before);
    assert!(signs_in(app, ANA, NEW).await);
}

/// Two changes sent at once from one session, both with the password that
/// was current: the first one wins. The same change twice (a double click)
/// is one change; another one is refused, writing nothing.
#[sqlx::test(migrations = "./migrations")]
async fn of_two_changes_at_once_the_first_one_wins(pool: sqlx::PgPool) {
    seed_user(&pool, ANA, "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), ANA).await;
    let other = "otra-clave-nueva";
    for (current, first, second, refused) in
        [(PASSWORD, NEW, NEW, false), (NEW, PASSWORD, other, true)]
    {
        let held = hold_lock(&pool).await;
        let mut sent = Vec::new();
        // The lock is granted in the order it was asked for.
        for (waiting, new) in [(1, first), (2, second)] {
            let (app, ana) = (app.clone(), ana.clone());
            sent.push(tokio::spawn(async move {
                change(&app, Some(&ana), (current, new, new)).await
            }));
            assert!(lock_waiters(&pool, waiting).await, "{waiting}: {new}");
        }
        held.commit().await.unwrap();
        let second_answer = sent.pop().unwrap().await.unwrap();
        let (status, body) = sent.pop().unwrap().await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, body) = second_answer;
        assert_eq!(status != StatusCode::OK, refused, "{body}");
        assert_eq!(body.contains(WRONG_CURRENT), refused, "{body}");
        assert!(signs_in(app.clone(), ANA, first).await, "{first}");
        assert!(!signs_in(app.clone(), ANA, current).await, "{current}");
    }
    assert!(!signs_in(app, ANA, other).await);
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
    let notes = |page: &str| {
        [WRONG_CURRENT, MISMATCH, CHANGED, SAME].map(|note| page.contains(&format!("{note}</p>")))
    };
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
        assert!(!from.contains(PASSWORD) && !from.contains(NEW), "{from}");
        let marker = set_cookie(&response);
        let expected = [WRONG_CURRENT, MISMATCH, CHANGED, SAME].map(|note| note == message);
        if message != CHANGED {
            assert_eq!(marker, None, "{message}");
            assert!(from.starts_with(&format!("{PAGE}?")), "{from}");
            let (_, _, page) = page_get(app.clone(), &from, Some(&ana)).await;
            assert_eq!(notes(&page), expected, "{message}: {page}");
            continue;
        }
        // The change leaves a marker, not something a link could carry; the
        // page that says so takes it away.
        assert_eq!(from, PAGE);
        let marker = marker.unwrap();
        for part in [
            "HttpOnly",
            "SameSite=Lax",
            "Path=/panel/legajo",
            "Max-Age=60",
        ] {
            assert!(marker.contains(part), "{part}: {marker}");
        }
        let pair = marker.split(';').next().unwrap();
        let request = Request::builder()
            .uri(PAGE)
            .header(ACCEPT, "text/html")
            .header(COOKIE, format!("nexo_session={ana}; {pair}"));
        let request = request.body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let cleared = set_cookie(&response).unwrap();
        let name = pair.split('=').next().unwrap();
        assert!(cleared.starts_with(&format!("{name}=;")), "{cleared}");
        for part in ["Path=/panel/legajo", "Max-Age=0"] {
            assert!(cleared.contains(part), "{part}: {cleared}");
        }
        assert_eq!(notes(&body_text(response).await), expected);
        for page in [PAGE, "/panel/legajo?contrasena=cambiada"] {
            let (_, _, page) = page_get(app.clone(), page, Some(&ana)).await;
            assert_eq!(notes(&page), [false; 4], "{page}");
        }
    }
    assert!(signs_in(app, ANA, NEW).await);
}

/// While a change is on its way the form cannot be sent again.
#[sqlx::test(migrations = "./migrations")]
async fn the_button_waits_for_the_answer(pool: sqlx::PgPool) {
    // It starts the executor the action runs on.
    let _app = test_router(pool);
    Owner::new().with(|| {
        let action = ServerAction::<ChangePassword>::new();
        let waits = || {
            let html = view! { <PasswordForm action/> }.to_html();
            let buttons = open_tags(&html, r#"type="submit""#);
            assert_eq!(buttons.len(), 1, "{html}");
            buttons[0].contains(" disabled")
        };
        assert!(!waits(), "nothing sent");
        action.dispatch(ChangePassword {
            current: PASSWORD.to_owned(),
            password: NEW.to_owned(),
            confirmation: NEW.to_owned(),
        });
        assert!(waits(), "on its way");
    });
}

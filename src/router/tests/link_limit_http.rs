//! The budget of the access links per address (T9 of `odd/tasks/piloto.md`,
//! [`crate::auth::access::ssr::limit_links`]) through the router. The
//! budget is spent on the limiter the router shares, so no test makes
//! hundreds of requests; its clock is pinned in the last one.

use super::*;
use crate::auth::access::{AccessLink, ChoosePassword, LinkPurpose};
use crate::auth::ssr::{LOGIN_WINDOW, MAX_LINK_REQUESTS_PER_IP};
use axum::http::HeaderMap;

const PEER: &str = "203.0.113.7";

/// A live invitation for Ana Ruiz, who has never signed in; its token.
async fn invitation(pool: &sqlx::PgPool) -> String {
    let ana = seed_linked_user(pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let user: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE employee_id = $1")
        .bind(ana)
        .fetch_one(pool)
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let link = crate::auth::access::ssr::issue(
        &mut conn,
        DEMO_ORG_ID,
        user,
        ana,
        LinkPurpose::Invitation,
        chrono::Utc::now(),
    )
    .await
    .unwrap();
    link.path.strip_prefix("/invitacion/").unwrap().to_owned()
}

/// Sends a request from `peer`: a form to `path`, or its page without one.
async fn send(
    app: &axum::Router,
    path: &str,
    form: Option<&str>,
    peer: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, String) {
    let mut request = form_request(path, form.unwrap_or_default(), None);
    if form.is_none() {
        *request.method_mut() = axum::http::Method::GET;
    }
    for (name, value) in headers {
        let name: axum::http::HeaderName = name.parse().unwrap();
        request.headers_mut().insert(name, value.parse().unwrap());
    }
    let peer: SocketAddr = format!("{peer}:50000").parse().unwrap();
    request.extensions_mut().insert(ConnectInfo(peer));
    let response = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    (status, headers, body_text(response).await)
}

/// Spends what `ip` has left but `left` requests.
fn spend(limiter: &LoginRateLimiter, ip: &str, left: usize) {
    for _ in left..MAX_LINK_REQUESTS_PER_IP {
        let spent = limiter.charge_link_at(ip.parse().unwrap(), Instant::now());
        assert_eq!(spent, Ok(()));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn over_the_budget_a_link_says_nothing_and_stays_alive(pool: sqlx::PgPool) {
    let limiter = fast_backoff_limiter();
    let app = test_router_with(pool.clone(), limiter.clone());
    let token = invitation(&pool).await;
    let page = format!("/invitacion/{token}");
    let choice = form_body(&[
        ("purpose", "invitation"),
        ("token", &token),
        ("password", "nubes-de-marzo"),
        ("confirmation", "nubes-de-marzo"),
    ]);
    let lookup = form_body(&[("purpose", "invitation"), ("token", &token)]);
    let html = [("accept", "text/html")];

    // The last request of the budget is answered as always.
    spend(&limiter, PEER, 1);
    let (status, _, body) = send(&app, &page, None, PEER, &html).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Hola, Test"), "{body}");

    // From then on, the same refusal for a live link and an unknown one,
    // in the page and in what it posts.
    let unknown = "ab".repeat(32);
    let dead = ["/invitacion/", "/restablecer/"].map(|prefix| format!("{prefix}{unknown}"));
    let mut pages = Vec::new();
    for (path, form) in [
        (page.as_str(), None),
        (&dead[0], None),
        (&dead[1], None),
        (ChoosePassword::PATH, Some(choice.as_str())),
    ] {
        let (status, headers, body) = send(&app, path, form, PEER, &html).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{path}: {body}");
        let wait: u64 = headers["retry-after"].to_str().unwrap().parse().unwrap();
        assert!((1..=LOGIN_WINDOW.as_secs()).contains(&wait), "{wait}");
        assert_eq!(headers["cache-control"], "no-store");
        assert_eq!(headers["referrer-policy"], "no-referrer");
        assert_eq!(headers.get(SET_COOKIE), None);
        assert!(
            body.contains(&format!("<p>{TOO_MANY_ATTEMPTS}</p>")),
            "{body}"
        );
        pages.push(body);
    }
    assert!(pages.iter().all(|page| *page == pages[0]), "{pages:?}");
    // The client's own calls read it as any other refusal.
    for (path, form) in [(ChoosePassword::PATH, &choice), (AccessLink::PATH, &lookup)] {
        let (status, _, body) = send(&app, path, Some(form), PEER, &[]).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{path}");
        assert_eq!(body, format!("ServerError|{TOO_MANY_ATTEMPTS}"), "{path}");
    }

    // Nothing was used: from another address the link still works.
    assert_eq!(session_count(&pool).await, 0);
    let other = "198.51.100.9";
    let (status, _, body) = send(&app, ChoosePassword::PATH, Some(&choice), other, &[]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(session_count(&pool).await, 1);
    // And the rest of the site from this one: signing in is counted apart.
    let (status, ..) = send(&app, "/acceso", None, PEER, &html).await;
    assert_eq!(status, StatusCode::OK);
    let peer = format!("{PEER}:50000").parse().unwrap();
    let response = login_from(app, peer, "ana@nexo.test", "nubes-de-marzo", None).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn behind_a_trusted_proxy_each_client_has_its_budget(pool: sqlx::PgPool) {
    let limiter = fast_backoff_limiter();
    let options = get_configuration(None).unwrap().leptos_options;
    let http = HttpSettings {
        trusted_proxies: TrustedProxies::parse("10.0.0.0/8").unwrap(),
        ..HttpSettings::default()
    };
    let app = build_router_with(pool, options, limiter.clone(), http);
    spend(&limiter, PEER, 0);
    let spoofed = format!("198.51.100.9, {PEER}");
    for (peer, forwarded, status) in [
        ("10.0.0.1", spoofed.as_str(), StatusCode::TOO_MANY_REQUESTS),
        ("10.0.0.1", "198.51.100.9", StatusCode::OK),
        (PEER, "198.51.100.9", StatusCode::TOO_MANY_REQUESTS),
        ("198.51.100.9", PEER, StatusCode::OK),
    ] {
        let headers = [("accept", "text/html"), ("x-forwarded-for", forwarded)];
        let (got, ..) = send(&app, "/invitacion/desconocida", None, peer, &headers).await;
        assert_eq!(got, status, "{peer} for {forwarded}");
    }
}

#[test]
fn the_budget_comes_back_as_the_window_moves() {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    let limiter = LoginRateLimiter::default()
        .with_refusal_log(move |line| sink.lock().unwrap().push(line.to_owned()));
    let start = Instant::now();
    let second = Duration::from_secs(1);
    let ip: IpAddr = PEER.parse().unwrap();
    let mapped: IpAddr = format!("::ffff:{PEER}").parse().unwrap();
    let last = MAX_LINK_REQUESTS_PER_IP as u32 - 1;
    for i in 0..=last {
        assert_eq!(limiter.charge_link_at(ip, start + second * i), Ok(()));
    }
    // Spent until its first request leaves the window; a refusal costs
    // nothing. The same address in IPv6 is the same peer.
    let now = start + second * last;
    for ip in [ip, mapped, ip] {
        let wait = LOGIN_WINDOW - second * last;
        assert_eq!(limiter.charge_link_at(ip, now), Err(wait));
    }
    assert_eq!(
        limiter.charge_link_at("203.0.113.8".parse().unwrap(), now),
        Ok(())
    );
    let free = start + LOGIN_WINDOW;
    assert_eq!(limiter.charge_link_at(ip, free - second), Err(second));
    assert_eq!(limiter.charge_link_at(ip, free), Ok(()));
    assert_eq!(limiter.charge_link_at(ip, free), Err(second));
    // Its logins are another budget.
    assert!(limiter.try_acquire_at("a@x.test", Some(ip), free).is_some());
    // Logged like every 429, once a minute per peer.
    let line = "access link refused with HTTP 429: per-IP limit: 203.0.113.7/32 has 300 \
                requests in the window";
    assert_eq!(lines.lock().unwrap()[0], line);
    assert_eq!(lines.lock().unwrap().len(), 2);
}

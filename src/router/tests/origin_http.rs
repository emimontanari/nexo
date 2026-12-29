//! The origin check of every request that may change something (T9 of
//! `odd/tasks/piloto.md`, [`crate::origin`]), through the router.

use super::*;
use crate::origin::REFUSED;
use axum::http::header::{ACCEPT, HOST, ORIGIN};

const SITE: &str = "nexo.acme.test";

/// POSTs `body` to `path` with `headers`, from `peer` when there is one;
/// returns the status and the body.
async fn post(
    app: &axum::Router,
    (path, body, session): (&str, &str, Option<&str>),
    headers: &[(&str, &str)],
    peer: Option<&str>,
) -> (StatusCode, String) {
    let mut request = form_request(path, body, session);
    for (name, value) in headers {
        let name: axum::http::HeaderName = name.parse().unwrap();
        request.headers_mut().insert(name, value.parse().unwrap());
    }
    if let Some(peer) = peer {
        let peer: SocketAddr = format!("{peer}:50000").parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
    }
    let response = app.clone().oneshot(request).await.unwrap();
    (response.status(), body_text(response).await)
}

/// Whether the login form posted with `headers` from `peer` signs in; when
/// it does not, it is the check that refused it, before anything ran.
async fn logs_in(
    app: &axum::Router,
    pool: &sqlx::PgPool,
    headers: &[(&str, &str)],
    peer: Option<&str>,
) -> bool {
    let form = form_body(&[("email", "ana@nexo.test"), ("password", PASSWORD)]);
    let before = session_count(pool).await;
    let (status, body) = post(app, (Login::PATH, &form, None), headers, peer).await;
    let after = session_count(pool).await;
    if status == StatusCode::OK {
        assert_eq!(after, before + 1, "{headers:?}");
        return true;
    }
    assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}: {body}");
    assert!(body.contains(REFUSED), "{headers:?}: {body}");
    assert_eq!(after, before, "{headers:?}");
    false
}

#[sqlx::test(migrations = "./migrations")]
async fn the_origin_must_be_the_site_the_request_came_to(pool: sqlx::PgPool) {
    seed_user(&pool, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let dev = "127.0.0.1:3050";
    for (host, origin, passes) in [
        (dev, "http://127.0.0.1:3050", true),
        ("localhost:3050", "http://localhost:3050", true),
        // The default port is not written; the name has no case.
        ("nexo.acme.test:80", "http://nexo.acme.test", true),
        ("Nexo.Acme.Test", "http://nexo.acme.test", true),
        // Another host, port or scheme, and what is no origin.
        (dev, "http://evil.test", false),
        (dev, "http://localhost:3050", false),
        (dev, "http://127.0.0.1:3001", false),
        (dev, "http://127.0.0.1", false),
        (dev, "https://127.0.0.1:3050", false),
        (SITE, "http://nexo.acme.test.evil.test", false),
        (SITE, "http://otra.acme.test", false),
        (SITE, "http://nexo.acme.test@evil.test", false),
        (SITE, "nexo.acme.test", false),
        (SITE, "", false),
    ] {
        let headers = [("host", host), ("origin", origin)];
        assert_eq!(
            logs_in(&app, &pool, &headers, None).await,
            passes,
            "{host} from {origin:?}"
        );
    }
    // Without a host there is nothing to be the same as.
    let headers = [("origin", "http://nexo.acme.test")];
    assert!(!logs_in(&app, &pool, &headers, None).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_an_origin_the_browser_says_where_it_came_from(pool: sqlx::PgPool) {
    seed_user(&pool, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    // Neither header: no browser, or an old one.
    assert!(logs_in(&app, &pool, &[("host", SITE)], None).await);
    for (site, passes) in [
        ("same-origin", true),
        ("none", true),
        ("same-site", false),
        ("cross-site", false),
        ("otra-cosa", false),
    ] {
        // A form of a `no-referrer` page (the access links) sends `null`.
        for origin in [None, Some(("origin", "null"))] {
            let headers: Vec<_> = [("host", SITE), ("sec-fetch-site", site)]
                .into_iter()
                .chain(origin)
                .collect();
            let passed = logs_in(&app, &pool, &headers, None).await;
            assert_eq!(passed, passes, "{headers:?}");
        }
    }
    // `null` alone is what a page that hides itself sends.
    let headers = [("host", SITE), ("origin", "null")];
    assert!(!logs_in(&app, &pool, &headers, None).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn behind_a_proxy_the_site_is_the_one_it_serves(pool: sqlx::PgPool) {
    seed_user(&pool, "ana@nexo.test", "employee").await;
    let https = ("origin", "https://nexo.acme.test");
    let http = ("origin", "http://nexo.acme.test");
    let (site, inner) = (("host", SITE), ("host", "nexo:8080"));
    let proto = ("x-forwarded-proto", "https");
    let forwarded = ("x-forwarded-host", SITE);
    let settings = |public_url: Option<&str>, cookie_secure| HttpSettings {
        cookie_secure,
        trusted_proxies: TrustedProxies::parse("10.0.0.0/8").unwrap(),
        public_url: public_url.map(str::to_owned),
    };
    let (proxy, other) = (Some("10.0.0.1"), Some("203.0.113.7"));

    // What a trusted proxy says of the request, whether it keeps the host
    // or sends it apart; of several proxies, the first one.
    let app = test_router_with_settings(pool.clone(), settings(None, false));
    let chain = ("x-forwarded-proto", "https, http");
    for (headers, peer, passes) in [
        (vec![site, proto, https], proxy, true),
        (vec![inner, proto, forwarded, https], proxy, true),
        (vec![inner, chain, forwarded, https], proxy, true),
        (vec![site, proto, http], proxy, false),
        (vec![inner, proto, https], proxy, false),
        (
            vec![site, proto, ("origin", "https://evil.test")],
            proxy,
            false,
        ),
        // Anybody else's word is ignored.
        (vec![site, proto, https], other, false),
        (vec![inner, forwarded, http], other, false),
        (vec![site, proto, https], None, false),
        (vec![site, proto, http], other, true),
    ] {
        let passed = logs_in(&app, &pool, &headers, peer).await;
        assert_eq!(passed, passes, "{headers:?} from {peer:?}");
    }

    // A proxy nobody declared: a site with `Secure` cookies is on HTTPS.
    let app = test_router_with_settings(pool.clone(), settings(None, true));
    assert!(logs_in(&app, &pool, &[site, https], other).await);
    assert!(!logs_in(&app, &pool, &[site, http], other).await);

    // The configured address decides, whatever the request says.
    let address = Some("https://Nexo.acme.test:443");
    let app = test_router_with_settings(pool.clone(), settings(address, false));
    assert!(logs_in(&app, &pool, &[inner, https], other).await);
    assert!(logs_in(&app, &pool, &[inner, https], proxy).await);
    let own = [inner, ("origin", "http://nexo:8080")];
    assert!(!logs_in(&app, &pool, &own, other).await);
}

/// A proxy that rewrites the host, or a wrong `NEXO_PUBLIC_URL`, keeps
/// everybody out: the log says what came and what was expected, once per
/// window, and nothing else of the request.
#[sqlx::test(migrations = "./migrations")]
async fn a_refusal_is_logged_once_per_window(pool: sqlx::PgPool) {
    let https = ("origin", "https://nexo.acme.test");
    let long = format!("https://{}.test", "a".repeat(5_000));
    let refused = "request refused with HTTP 403: ";
    let inner = r#"this site is "http://nexo:8080""#;
    let check = "(check NEXO_PUBLIC_URL and NEXO_TRUSTED_PROXIES)";
    for (headers, public_url, line) in [
        (
            vec![("host", "nexo:8080"), https],
            None,
            format!(r#"{refused}Origin "https://nexo.acme.test", {inner} {check}"#),
        ),
        (
            vec![("host", "nexo:8080"), https],
            Some("https://otra.acme.test"),
            format!(
                "{refused}Origin \"https://nexo.acme.test\", \
                 this site is \"https://otra.acme.test:443\" {check}"
            ),
        ),
        (
            vec![("host", "nexo:8080"), ("sec-fetch-site", "cross-site")],
            None,
            format!(r#"{refused}Sec-Fetch-Site "cross-site", {inner} {check}"#),
        ),
        (
            vec![("origin", "null")],
            None,
            format!(r#"{refused}Origin "null", this site is unknown {check}"#),
        ),
        (
            vec![("host", "nexo:8080"), ("origin", long.as_str())],
            None,
            format!(r#"{refused}Origin "{}", {inner} {check}"#, &long[..200]),
        ),
    ] {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        let limiter = LoginRateLimiter::default()
            .with_refusal_log(move |line| sink.lock().unwrap().push(line.to_owned()));
        let http = HttpSettings {
            public_url: public_url.map(str::to_owned),
            ..HttpSettings::default()
        };
        let options = get_configuration(None).unwrap().leptos_options;
        let app = build_router_with(pool.clone(), options, limiter, http);
        for _ in 0..3 {
            let sent = (Login::PATH, "password=secreta", Some("una-sesion"));
            let (status, _) = post(&app, sent, &headers, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}");
        }
        assert_eq!(*lines.lock().unwrap(), [line]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn another_site_changes_nothing_and_reads_as_before(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let evil = [("host", SITE), ("origin", "https://evil.test")];
    let own = [("host", SITE), ("origin", "http://nexo.acme.test")];

    // The session is good, the request is not: the client's own calls read
    // the refusal as any other.
    let form = save_employee_body("", "eva@acme.test", "Cargo");
    let save = (SaveEmployee::PATH, form.as_str(), Some(admin.as_str()));
    let people = "SELECT COUNT(*) FROM employees";
    let refused = post(&app, save, &evil, None).await;
    let body = format!("ServerError|{REFUSED}");
    assert_eq!(refused, (StatusCode::FORBIDDEN, body));
    let count: i64 = sqlx::query_scalar(people).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 0);
    let (status, body) = post(&app, save, &own, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let count: i64 = sqlx::query_scalar(people).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);

    // Every method that may change something, on every route; the others
    // answer what they answered.
    for path in [Logout::PATH, "/panel", "/healthz", "/no-existe"] {
        for method in ["POST", "PUT", "PATCH", "DELETE", "GET", "HEAD"] {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header(HOST, SITE)
                .header(ORIGIN, "https://evil.test")
                .header(ACCEPT, "text/html")
                .header(COOKIE, format!("nexo_session={admin}"));
            let request = request.body(Body::empty()).unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            let refused = response.status() == StatusCode::FORBIDDEN;
            assert_eq!(
                refused,
                !["GET", "HEAD"].contains(&method),
                "{method} {path}"
            );
            if refused {
                // A browser gets a page, with the headers of every answer.
                assert_eq!(response.headers()["x-frame-options"], "DENY");
                let page = body_text(response).await;
                assert!(page.contains(&format!("<p>{REFUSED}</p>")), "{page}");
                assert!(page.contains(r#"lang="es""#), "{page}");
            }
        }
    }
    assert_eq!(session_count(&pool).await, 1, "nobody was signed out");
}

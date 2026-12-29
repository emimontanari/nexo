//! The security headers of every response (T2 of `odd/tasks/piloto.md`):
//! pages, server functions, static files and the health endpoint, over
//! HTTPS (production) and plain HTTP (dev).

use super::*;
use crate::config::Config;
use crate::health::HEALTH_PATH;
use axum::http::HeaderMap;

/// The router of a server configured with `vars`, serving `public/`.
fn app_with(pool: sqlx::PgPool, vars: &[(&str, &str)]) -> axum::Router {
    let config = Config::from_lookup(|name| {
        let var = vars.iter().find(|(key, _)| *key == name);
        var.map(|(_, value)| value.to_string())
    })
    .unwrap();
    let mut options = get_configuration(None).unwrap().leptos_options;
    options.site_root = "public".into();
    build_router_with(pool, options, LoginRateLimiter::default(), config.http)
}

const PROD: [(&str, &str); 2] = [
    ("NEXO_ENV", "prod"),
    ("DATABASE_URL", "postgres://nexo@db/nexo"),
];

/// GETs `path` as a browser; the status, the headers and the body.
async fn get(
    app: &axum::Router,
    path: &str,
    session: Option<&str>,
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .uri(path)
        .header(axum::http::header::ACCEPT, "text/html");
    if let Some(session) = session {
        request = request.header(COOKIE, format!("nexo_session={session}"));
    }
    let request = request.body(Body::empty()).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap();
    let body = String::from_utf8_lossy(&bytes).into_owned();
    (parts.status, parts.headers, body)
}

/// The only value of the header `name`; none when it is absent.
fn only<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let values: Vec<_> = headers.get_all(name).iter().collect();
    assert!(values.len() <= 1, "{name} is repeated: {values:?}");
    values.first().map(|value| value.to_str().unwrap())
}

const PERMISSIONS: &str = "accelerometer=(), camera=(), clipboard-read=(), display-capture=(), \
     geolocation=(), gyroscope=(), magnetometer=(), microphone=(), midi=(), payment=(), usb=()";

/// The policy of a response, with the `script-src` sources it adds.
fn policy(nonce: &str) -> String {
    format!(
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'{nonce}; style-src 'self'; \
         style-src-attr 'unsafe-inline'; object-src 'none'; base-uri 'self'; \
         form-action 'self'; frame-ancestors 'none'"
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn every_response_carries_the_security_headers(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let dev = app_with(pool.clone(), &[]);
    let prod = app_with(pool.clone(), &PROD);
    let session = login(dev.clone(), "admin@nexo.test").await;

    for (app, hsts) in [(&dev, None), (&prod, Some("max-age=31536000"))] {
        let mut answers = Vec::new();
        for (path, session, status) in [
            ("/acceso", None, StatusCode::OK),
            ("/panel", Some(session.as_str()), StatusCode::OK),
            ("/panel", None, StatusCode::FOUND),
            ("/no-existe", None, StatusCode::NOT_FOUND),
            ("/favicon.ico", None, StatusCode::OK),
            (HEALTH_PATH, None, StatusCode::OK),
            (
                crate::employees::users::EXPORT_PATH,
                None,
                StatusCode::UNAUTHORIZED,
            ),
        ] {
            let (got, headers, _) = get(app, path, session).await;
            assert_eq!(got, status, "{path}");
            answers.push((path, headers));
        }
        let response = form_post(app.clone(), CurrentUser::PATH, "", None).await;
        assert_eq!(response.status(), StatusCode::OK);
        answers.push((CurrentUser::PATH, response.headers().clone()));
        // A refusal, too.
        let response = form_post(app.clone(), Login::PATH, "email=&password=", None).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        answers.push((Login::PATH, response.headers().clone()));

        for (path, headers) in answers {
            for (name, value) in [
                ("strict-transport-security", hsts),
                ("x-content-type-options", Some("nosniff")),
                ("x-frame-options", Some("DENY")),
                ("referrer-policy", Some("strict-origin-when-cross-origin")),
                ("permissions-policy", Some(PERMISSIONS)),
            ] {
                assert_eq!(only(&headers, name), value, "{path}: {name}");
            }
            let csp = only(&headers, "content-security-policy").expect(path);
            assert!(csp.contains("frame-ancestors 'none'"), "{path}: {csp}");
        }
    }
}

/// The access pages' own policy is stricter: it stays, alone.
#[sqlx::test(migrations = "./migrations")]
async fn a_header_the_page_sets_is_kept(pool: sqlx::PgPool) {
    let app = app_with(pool, &PROD);
    for path in ["/invitacion/desconocida", "/restablecer/desconocida"] {
        let (status, headers, _) = get(&app, path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(only(&headers, "referrer-policy"), Some("no-referrer"));
        assert_eq!(only(&headers, "cache-control"), Some("no-store"));
        assert_eq!(only(&headers, "x-frame-options"), Some("DENY"));
    }
}

/// The inline event handlers (`on…=`) written in `html`, which the policy
/// would block.
fn inline_handlers(html: &str) -> Vec<&str> {
    html.match_indices(" on")
        .filter_map(|(at, _)| {
            let rest = &html[at + 1..];
            let end = rest.find(|c: char| !c.is_ascii_alphabetic())?;
            rest[end..].starts_with('=').then(|| &rest[..end])
        })
        .collect()
}

#[test]
fn inline_handlers_are_found() {
    let html = r#"<p>on time</p><a href="/" onclick="x()" class="on">a</a>"#;
    assert_eq!(inline_handlers(html), ["onclick"]);
}

/// The inline scripts of a page (the hydration ones and those that stream
/// its data) run by the nonce of its own response, and nothing else in it
/// needs more than the policy gives.
#[sqlx::test(migrations = "./migrations")]
async fn a_page_runs_only_the_scripts_with_its_nonce(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = app_with(pool, &PROD);
    let session = login(app.clone(), "admin@nexo.test").await;
    let mut nonces = std::collections::HashSet::new();
    let pages = ["/", "/acceso", "/no-existe"].into_iter();
    for path in pages.chain(every_shell_page()) {
        let (_, headers, html) = get(&app, path, Some(&session)).await;
        let scripts: Vec<&str> = html
            .match_indices("<script")
            .map(|(at, _)| &html[at..=at + html[at..].find('>').unwrap()])
            .collect();
        assert!(!scripts.is_empty(), "{path}: {html}");
        let nonce = attr(scripts[0], "nonce").expect(path);
        assert!(nonce.len() >= 22, "{path}: 128 bits: {nonce}");
        for script in &scripts {
            assert_eq!(attr(script, "nonce"), Some(nonce), "{path}: {script}");
        }
        assert_eq!(
            only(&headers, "content-security-policy"),
            Some(policy(&format!(" 'nonce-{nonce}'")).as_str()),
            "{path}"
        );
        assert!(!html.contains("<style"), "{path}: an inline stylesheet");
        assert_eq!(inline_handlers(&html), [""; 0], "{path}");
        assert!(nonces.insert(nonce.to_string()), "{path}: a reused nonce");
    }

    // What is not a page has no inline script to allow.
    let (_, headers, _) = get(&app, "/favicon.ico", None).await;
    let csp = only(&headers, "content-security-policy");
    assert_eq!(csp, Some(policy("").as_str()));
}

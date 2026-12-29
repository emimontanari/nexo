//! Axum router assembly, shared by `main` and the HTTP-boundary tests.
//!
//! The router construction lives here (not inline in `main`) so the
//! integration tests below can drive the real server-function boundary —
//! Axum routing, form decoding, session cookies and role guards — with
//! `tower::ServiceExt::oneshot`, without spawning the server.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::http::{header::LOCATION, StatusCode, Uri};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::IntoResponse;
use leptos::prelude::*;
use leptos_axum::{generate_route_list, LeptosRoutes};

use crate::app::{shell, App};
use crate::auth::access::ssr::limit_links;
use crate::auth::ssr::{prepare_dummy_password_hash, require_page_session, LoginRateLimiter};
use crate::config::HttpSettings;
use crate::health::{healthz, HEALTH_PATH};
use crate::origin::require_same_origin;
use crate::{refusals, security_headers};

/// Builds the application router with the default (`dev`) HTTP settings:
/// see [`build_router_with`].
pub fn build_router(pool: sqlx::PgPool, leptos_options: LeptosOptions) -> axum::Router {
    // One login rate limiter per router (i.e. per process in production).
    build_router_with_limiter(pool, leptos_options, LoginRateLimiter::default())
}

/// `build_router` with an explicit login rate limiter (tests use one with a
/// fast backoff, and keep a clone to inspect it).
pub fn build_router_with_limiter(
    pool: sqlx::PgPool,
    leptos_options: LeptosOptions,
    login_limiter: LoginRateLimiter,
) -> axum::Router {
    build_router_with(pool, leptos_options, login_limiter, HttpSettings::default())
}

/// Builds the application router: the health endpoint (`GET /healthz`, see
/// [`crate::health`]: outside the Leptos routes, so no session or rate
/// limit), the Leptos routes and server-function endpoints (each request
/// providing the shared `PgPool`, the login rate limiter and the HTTP
/// settings — `Secure` cookie, trusted proxies — in context), plus the
/// static-file fallback. The `/panel` and `/admin` pages need a session
/// before they render ([`require_page_session`]), the access links have a
/// budget per address ([`limit_links`]), what a server function refuses
/// answers 4xx ([`refusals`]), a page's URL with a slash
/// at the end leads to it ([`without_slash`]), nothing is changed from
/// another site ([`require_same_origin`]), and every response carries the
/// security headers ([`security_headers`]). Serve it with
/// `into_make_service_with_connect_info::<SocketAddr>()` so the limiter sees
/// the peer IP.
pub fn build_router_with(
    pool: sqlx::PgPool,
    leptos_options: LeptosOptions,
    login_limiter: LoginRateLimiter,
    http: HttpSettings,
) -> axum::Router {
    // Pay for the login timing equalizer up front, not on the first login.
    prepare_dummy_password_hash();
    let routes = route_list();
    let slashed = slashed_paths(&routes);
    let headers: Arc<[_]> = security_headers::headers(http.cookie_secure).into();
    let origin_log = Arc::new(login_limiter.origin_log());
    let same_origin = from_fn_with_state((http.clone(), origin_log), require_same_origin);
    let links = (login_limiter.clone(), http.trusted_proxies.clone());

    let health_pool = pool.clone();
    let export_pool = pool.clone();
    let export = move |headers: axum::http::HeaderMap,
                       jar: axum_extra::extract::CookieJar,
                       axum::extract::RawQuery(query): axum::extract::RawQuery| {
        let pool = export_pool.clone();
        async move { crate::control_horario::export::ssr::download(pool, headers, jar, query).await }
    };
    let users_pool = pool.clone();
    let users_export =
        move |headers: axum::http::HeaderMap,
              jar: axum_extra::extract::CookieJar,
              axum::extract::RawQuery(query): axum::extract::RawQuery| {
            let pool = users_pool.clone();
            async move { crate::employees::users::ssr::download(pool, headers, jar, query).await }
        };
    let pages = axum::Router::new()
        .leptos_routes_with_context(
            &leptos_options,
            routes,
            {
                let pool = pool.clone();
                move || {
                    provide_context::<sqlx::PgPool>(pool.clone());
                    provide_context(login_limiter.clone());
                    provide_context(http.clone());
                }
            },
            {
                let leptos_options = leptos_options.clone();
                move || shell(leptos_options.clone())
            },
        )
        // Only around the routes above. An unknown URL of either tree stays
        // a 404, and the downloads below, which are in them, check the
        // session themselves and answer a signed-out request 401.
        .route_layer(from_fn_with_state(pool, require_page_session))
        .route_layer(from_fn_with_state(links, limit_links))
        .route_layer(from_fn(refusals::answer));
    slashed
        .iter()
        .fold(pages, |pages, path| {
            pages.route(path, axum::routing::get(without_slash))
        })
        .fallback(leptos_axum::file_and_error_handler(shell))
        .route(
            HEALTH_PATH,
            axum::routing::get(move || healthz(health_pool.clone())),
        )
        .route(
            crate::control_horario::export::EXPORT_PATH,
            axum::routing::get(export),
        )
        .route(
            crate::employees::users::EXPORT_PATH,
            axum::routing::get(users_export),
        )
        .layer(same_origin)
        .layer(from_fn_with_state(headers, security_headers::set_headers))
        .with_state(leptos_options)
}

/// The URL of each page of `routes` with a slash at the end (the root has
/// no other). They are routes of their own, so nothing that is not a page (a
/// server function, a file, an unknown URL) is ever redirected.
fn slashed_paths(routes: &[leptos_axum::AxumRouteListing]) -> BTreeSet<String> {
    routes
        .iter()
        .map(|route| route.path())
        .filter(|path| !path.ends_with('/'))
        .map(|path| format!("{path}/"))
        .collect()
}

/// Sends the URL of a page with a slash at the end to the page: the same
/// path without it, and the same query. A page's path starts with its own
/// name, so the answer never leads to another site.
async fn without_slash(uri: Uri) -> impl IntoResponse {
    let path = uri.path();
    let mut page = path.strip_suffix('/').unwrap_or(path).to_owned();
    if let Some(query) = uri.query() {
        page.push('?');
        page.push_str(query);
    }
    (StatusCode::FOUND, [(LOCATION, page)])
}

/// The list of routes of the Leptos [`App`], generated once per process.
///
/// Leptos generates it by rendering the app with resource loading
/// suppressed through a process-wide flag: a page rendered on another
/// thread while that flag is up gets resources that never load, so its
/// blocking session guard never resolves and the request hangs. The list
/// only depends on `App`, so it is generated by the first router built in
/// the process — before any router can render a page — and reused by every
/// later one (production builds a single router; the tests build many,
/// concurrently with other tests' page renders).
fn route_list() -> Vec<leptos_axum::AxumRouteListing> {
    static ROUTES: std::sync::OnceLock<Vec<leptos_axum::AxumRouteListing>> =
        std::sync::OnceLock::new();
    ROUTES.get_or_init(|| generate_route_list(App)).clone()
}

// ---------------------------------------------------------------------------
// Tests: the role guards and the employee write contract, executed through
// the real server-function boundary (Axum router + form encoding).
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    // The verifier probes of T6 (S11 of `odd/tasks/vacaciones-cierre.md`):
    // they use this module's helpers, so they live beside it.
    mod t6_common;
    mod t6_only;
    // The user list of the admin console (T2 and T3 of
    // `odd/tasks/usuarios-roles-ajustes.md`) through HTTP.
    mod users_list;
    // The general settings and the brand in both shells (T4 and T6 of
    // `odd/tasks/usuarios-roles-ajustes.md`) through HTTP.
    mod settings_http;
    // Áreas and Puestos of the settings (T5 of
    // `odd/tasks/usuarios-roles-ajustes.md`) through HTTP.
    mod catalog_http;
    // Sedes of the settings and of the legajos (T2 of
    // `odd/tasks/segmentacion.md`) through HTTP.
    mod locations_http;
    // The segmentation (T3 of `odd/tasks/segmentacion.md`) through HTTP.
    mod segments_http;
    // Its page and the people of a value (T4), every state of the URL.
    mod segmentation_page_http;
    // Audiences by segment in the Muro and Noticias (T5).
    mod audience_http;
    // Deleting a publication from its card (T2 of
    // `odd/tasks/muro-interaccion.md`).
    mod wall_delete_http;
    // Editing a publication in its card (T3 of the same).
    mod wall_edit_http;
    // Editing and deleting a comment (T4 of the same).
    mod wall_comment_http;
    // Pinning and unpinning a publication (T5 of the same).
    mod wall_pin_http;
    // The feed in pages (T6 of the same).
    mod wall_feed_http;
    // The six reactions (T7 of the same).
    mod wall_reaction_http;
    // The replies to the comments (T8 of the same).
    mod wall_reply_http;
    // Who viewed a publication (T9 of the same).
    mod wall_view_http;
    // Polls: publishing one and voting (T10 of the same).
    mod wall_poll_http;
    // Scheduling a publication and «Programadas» (T12 of the same).
    mod wall_schedule_http;
    // The roles screen (T8 of `odd/tasks/usuarios-roles-ajustes.md`)
    // through HTTP.
    mod roles_http;
    // A revoked permission leaves the collaborator's screens (T9 of
    // `odd/tasks/usuarios-roles-ajustes.md`) through HTTP.
    mod permissions_http;
    // A revoked Líder permission leaves the leader's screens (T9, second
    // part) through HTTP.
    mod leader_http;
    // Access links: invitation, reset and the public page (T10a of
    // `odd/tasks/usuarios-roles-ajustes.md`) through HTTP.
    mod access_http;
    // The create-user wizard (T10c of `odd/tasks/usuarios-roles-ajustes.md`)
    // through HTTP.
    mod new_user_http;
    // The user profile (T10d of `odd/tasks/usuarios-roles-ajustes.md`)
    // through HTTP.
    mod profile_http;
    // The directory of people (T2 of `odd/tasks/personas.md`) through
    // HTTP.
    mod people_http;
    // The public profile of a person (T3 of `odd/tasks/personas.md`)
    // through HTTP.
    mod public_profile_http;
    // The organigrama on its canvas (T4 of `odd/tasks/personas.md`)
    // through HTTP.
    mod orgchart_http;
    // The security headers of every response (T2 of
    // `odd/tasks/piloto.md`).
    mod security_headers_http;
    // The session check in front of `/panel` and `/admin` (T2 of the same).
    mod session_guard_http;
    // `nexo setup`, up to the sign-in with its link (T3 of the same).
    mod setup_http;
    // The origin check of what may change something (T9 of the same).
    mod origin_http;
    // The budget of the access links per address (T9 of the same).
    mod link_limit_http;
    // Changing one's own password (T9 of the same).
    mod password_http;
    // How the screens word a refusal (T9 of the same).
    mod refusals_http;
    // The HTTP status of a refusal (T10 of the same).
    mod refusal_status_http;

    use super::{build_router, build_router_with, build_router_with_limiter};
    use crate::auth::ssr::{hash_password, LoginRateLimiter, MAX_LOGIN_EMAIL_LEN};
    use crate::auth::{CurrentUser, Login, Logout};
    use crate::config::{HttpSettings, TrustedProxies};
    use crate::culture::PendingRedemptions;
    use crate::employees::{
        DeactivateEmployee, FutureLeaveToCancel, ReactivateEmployee, SaveEmployee,
    };
    use crate::shell::CheckAdminAccess;
    use crate::tenant::DEMO_ORG_ID;
    use crate::test_support::{
        attr, element, has_class, links, nesting_violations, open_tags, sidebar, top_bar,
    };
    use axum::body::{to_bytes, Body};
    use axum::extract::ConnectInfo;
    use axum::http::{
        header::{CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE},
        Request, StatusCode,
    };
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use leptos::server_fn::ServerFn;
    use sha2::{Digest, Sha256};
    use std::net::{IpAddr, SocketAddr};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tower::ServiceExt;
    use uuid::Uuid;

    /// Password shared by every seeded test user.
    const PASSWORD: &str = "test-pass-123";

    /// Percent-encodes a form value the way a browser submits it (and the way
    /// serde_qs re-serializes on the client): alphanumerics plus `*-._` stay,
    /// space becomes `+`, everything else becomes `%XX`.
    fn urlencode(value: &str) -> String {
        value
            .bytes()
            .map(|b| match b {
                b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                    char::from(b).to_string()
                }
                b' ' => "+".to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    }

    /// Builds an `application/x-www-form-urlencoded` body from ordered pairs.
    fn form_body(pairs: &[(&str, &str)]) -> String {
        pairs
            .iter()
            .map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    /// The router under test, built exactly like `main` builds it.
    fn test_router(pool: sqlx::PgPool) -> axum::Router {
        build_router(pool, get_configuration(None).unwrap().leptos_options)
    }

    /// The router under test with an explicit login rate limiter.
    fn test_router_with(pool: sqlx::PgPool, limiter: LoginRateLimiter) -> axum::Router {
        build_router_with_limiter(
            pool,
            get_configuration(None).unwrap().leptos_options,
            limiter,
        )
    }

    /// The router under test with explicit HTTP settings.
    fn test_router_with_settings(pool: sqlx::PgPool, http: HttpSettings) -> axum::Router {
        build_router_with(
            pool,
            get_configuration(None).unwrap().leptos_options,
            LoginRateLimiter::default(),
            http,
        )
    }

    /// The production limiter shape with a test-sized backoff: 5 free
    /// failures per email, then 50 ms doubling up to 200 ms.
    fn fast_backoff_limiter() -> LoginRateLimiter {
        LoginRateLimiter::with_backoff(5, Duration::from_millis(50), Duration::from_millis(200))
    }

    /// POSTs a form-encoded body to a server-function endpoint, optionally
    /// authenticating with a session cookie.
    ///
    /// Endpoints are addressed by each server fn's `PATH` const — the exact
    /// string the router registered. `disable-server-fn-hash` only applies to
    /// cargo-leptos builds (which set `DISABLE_SERVER_FN_HASH` at compile
    /// time), so a plain `cargo test` build registers hash-suffixed paths;
    /// `PATH` matches whichever build is running.
    ///
    /// No `Accept` header is sent on purpose: with `Accept: text/html` the
    /// form-redirects machinery masks every server-fn answer with a 302, and
    /// the raw responses (status, body, `Set-Cookie`) are what these tests pin.
    async fn form_post(
        app: axum::Router,
        path: &str,
        body: &str,
        session: Option<&str>,
    ) -> axum::http::Response<Body> {
        app.oneshot(form_request(path, body, session))
            .await
            .unwrap()
    }

    /// The request `form_post` sends, for tests that also need to set the
    /// peer address (`ConnectInfo`) or extra headers.
    fn form_request(path: &str, body: &str, session: Option<&str>) -> Request<Body> {
        let mut builder = Request::builder()
            .method("POST")
            .uri(path)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(session) = session {
            builder = builder.header(COOKIE, format!("nexo_session={session}"));
        }
        builder.body(Body::from(body.to_string())).unwrap()
    }

    /// POSTs a login form as if it came from the TCP peer `peer` (what
    /// `into_make_service_with_connect_info` provides in production), with
    /// an optional (untrusted) `X-Forwarded-For` header.
    async fn login_from(
        app: axum::Router,
        peer: SocketAddr,
        email: &str,
        password: &str,
        forwarded_for: Option<&str>,
    ) -> axum::http::Response<Body> {
        let body = form_body(&[("email", email), ("password", password)]);
        let mut request = form_request(Login::PATH, &body, None);
        request.extensions_mut().insert(ConnectInfo(peer));
        if let Some(forwarded_for) = forwarded_for {
            request.headers_mut().insert(
                "x-forwarded-for",
                axum::http::HeaderValue::from_str(forwarded_for).unwrap(),
            );
        }
        app.oneshot(request).await.unwrap()
    }

    /// POSTs a login form without a peer address (plain `oneshot`).
    async fn login_attempt(
        app: axum::Router,
        email: &str,
        password: &str,
    ) -> axum::http::Response<Body> {
        let body = form_body(&[("email", email), ("password", password)]);
        form_post(app, Login::PATH, &body, None).await
    }

    /// Rows currently in the sessions table.
    async fn session_count(pool: &sqlx::PgPool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// The raw `Set-Cookie` header of a response, if any.
    fn set_cookie(response: &axum::http::Response<Body>) -> Option<String> {
        response
            .headers()
            .get(SET_COOKIE)
            .map(|value| value.to_str().unwrap().to_string())
    }

    /// Asserts a rejected login: the HTTP status of `message`, carrying
    /// exactly it, no cookie, and returns the body.
    async fn assert_login_rejected(response: axum::http::Response<Body>, message: &str) -> String {
        assert_login_rejected_with(response, crate::refusals::status_of(message), message).await
    }

    /// Asserts a rejected login with HTTP `status` carrying exactly
    /// `message`, no cookie, and returns the body.
    async fn assert_login_rejected_with(
        response: axum::http::Response<Body>,
        status: StatusCode,
        message: &str,
    ) -> String {
        assert_eq!(response.status(), status);
        assert_eq!(
            set_cookie(&response),
            None,
            "a rejected login sets no cookie"
        );
        assert_eq!(response.headers().get(LOCATION), None, "no redirect");
        let text = body_text(response).await;
        assert!(text.contains(message), "expected {message:?}, got: {text}");
        text
    }

    const INVALID_CREDENTIALS: &str = "Credenciales inválidas.";
    const TOO_MANY_ATTEMPTS: &str = "Demasiados intentos. Probá de nuevo en unos minutos.";

    /// Reads a whole response body as UTF-8 text.
    async fn body_text(response: axum::http::Response<Body>) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    /// Signs `email` in through the real login server-fn boundary and returns
    /// the session token carried by the `Set-Cookie` header.
    async fn login(app: axum::Router, email: &str) -> String {
        let body = form_body(&[("email", email), ("password", PASSWORD)]);
        let response = form_post(app, Login::PATH, &body, None).await;

        assert_eq!(
            response.status(),
            StatusCode::OK,
            "login for {email} must succeed"
        );
        assert_eq!(
            response.headers().get(LOCATION),
            Some(&axum::http::HeaderValue::from_static("/panel")),
            "a successful login must carry Location: /panel"
        );

        let cookie = response
            .headers()
            .get(SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_else(|| panic!("login for {email} must set the session cookie"));
        let value = cookie
            .strip_prefix("nexo_session=")
            .unwrap_or_else(|| panic!("unexpected Set-Cookie value: {cookie}"));
        value.split(';').next().unwrap_or_default().to_string()
    }

    /// Inserts a demo-organization user with the shared test password
    /// straight into the DB.
    async fn seed_user(pool: &sqlx::PgPool, email: &str, role: &str) {
        seed_user_in(pool, DEMO_ORG_ID, email, role).await;
    }

    /// Inserts an organization (tenant) and returns its id.
    async fn seed_org(pool: &sqlx::PgPool, slug: &str) -> Uuid {
        let (id,): (Uuid,) =
            sqlx::query_as("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
                .bind(slug)
                .fetch_one(pool)
                .await
                .expect("seeding the test organization");
        id
    }

    /// Inserts a user of organization `tenant_id` with the shared password.
    async fn seed_user_in(pool: &sqlx::PgPool, tenant_id: Uuid, email: &str, role: &str) {
        let hash = hash_password(PASSWORD).expect("hashing the test password");
        sqlx::query(
            "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, $2, $3, $4)",
        )
        .bind(tenant_id)
        .bind(email)
        .bind(&hash)
        .bind(role)
        .execute(pool)
        .await
        .expect("seeding the tenant user");
    }

    /// The full field set the UI's `ActionForm` posts for an employee.
    fn save_employee_body(id: &str, email: &str, position: &str) -> String {
        form_body(&[
            ("id", id),
            ("input[first_name]", "Test"),
            ("input[last_name]", "Prueba"),
            ("input[email]", email),
            ("input[position]", position),
            ("input[department_id]", ""),
            ("input[manager_id]", ""),
            ("input[location]", ""),
            ("input[phone]", ""),
            ("input[hire_date]", "2025-01-01"),
        ])
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn save_employee_rejects_anonymous_and_non_admin_writers(pool: sqlx::PgPool) {
        seed_user(&pool, "empleado@nexo.test", "employee").await;
        let app = test_router(pool.clone());

        // Anonymous: `require_user` rejects before any write is attempted.
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "test@nexo.dev", "Cargo"),
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let text = body_text(response).await;
        assert!(
            text.contains("Necesitás iniciar sesión."),
            "an anonymous write must hit the session guard, got: {text}"
        );

        // Signed in as an employee: the permission guard
        // (`usuarios.editar`, Administrador's alone) rejects it.
        let employee_session = login(app.clone(), "empleado@nexo.test").await;
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "test@nexo.dev", "Cargo"),
            Some(&employee_session),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let text = body_text(response).await;
        assert!(
            text.contains("No tenés permisos para esta acción."),
            "a non-admin write must hit the role guard, got: {text}"
        );

        // Both rejections must leave the table untouched.
        let employees: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(employees, 0, "rejected writes must not create rows");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn save_employee_creates_the_row_for_an_admin(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let admin_session = login(app.clone(), "admin@nexo.test").await;

        // Mixed case + surrounding spaces: the server must normalize it.
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "  Test@Nexo.DEV  ", "Cargo"),
            Some(&admin_session),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "an admin write must succeed"
        );
        let text = body_text(response).await;

        // (id, first_name, last_name, email, position, hire_date, status)
        let row: (Uuid, String, String, String, String, NaiveDate, String) = sqlx::query_as(
            "SELECT id, first_name, last_name, email, position, hire_date, status \
             FROM employees WHERE email = $1",
        )
        .bind("test@nexo.dev")
        .fetch_one(&pool)
        .await
        .expect("the created employee must exist");
        let (id, first_name, last_name, email, position, hire_date, status) = row;
        assert_eq!(first_name, "Test");
        assert_eq!(last_name, "Prueba");
        assert_eq!(
            email, "test@nexo.dev",
            "the email must be stored normalized"
        );
        assert_eq!(position, "Cargo");
        assert_eq!(
            hire_date,
            NaiveDate::parse_from_str("2025-01-01", "%Y-%m-%d").unwrap()
        );
        assert_eq!(status, "active", "new employees start active");

        // The success body is the JSON-encoded new id.
        assert_eq!(text.trim_matches('"'), id.to_string());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn session_user_carries_the_tenant_of_their_organization(pool: sqlx::PgPool) {
        let org_a = seed_org(&pool, "empresa-a").await;
        let org_b = seed_org(&pool, "empresa-b").await;
        seed_user_in(&pool, org_a, "admin@empresa-a.test", "admin").await;
        seed_user_in(&pool, org_b, "colabora@empresa-b.test", "employee").await;
        let app = test_router(pool.clone());

        // Each login resolves, through the session cookie, to the user's own
        // organization.
        for (email, tenant) in [
            ("admin@empresa-a.test", org_a),
            ("colabora@empresa-b.test", org_b),
        ] {
            let session = login(app.clone(), email).await;
            let response = form_post(app.clone(), CurrentUser::PATH, "", Some(&session)).await;
            assert_eq!(
                response.status(),
                StatusCode::OK,
                "current_user for {email}"
            );
            let text = body_text(response).await;
            assert!(
                text.contains(&format!("\"email\":\"{email}\"")),
                "the session must resolve {email}, got: {text}"
            );
            assert!(
                text.contains(&format!("\"tenant_id\":\"{tenant}\"")),
                "{email} must carry tenant_id {tenant}, got: {text}"
            );
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn save_employee_stores_the_admins_tenant(pool: sqlx::PgPool) {
        let org_b = seed_org(&pool, "empresa-b").await;
        seed_user_in(&pool, org_b, "admin@empresa-b.test", "admin").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "admin@empresa-b.test").await;

        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "nuevo@empresa-b.test", "Cargo"),
            Some(&session),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "an admin write must succeed"
        );

        let tenant: Uuid = sqlx::query_scalar("SELECT tenant_id FROM employees WHERE email = $1")
            .bind("nuevo@empresa-b.test")
            .fetch_one(&pool)
            .await
            .expect("the created employee must exist");
        assert_eq!(tenant, org_b, "the employee belongs to the admin's tenant");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn admin_updates_and_deactivates_an_employee(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let admin_session = login(app.clone(), "admin@nexo.test").await;

        // Create through the same boundary.
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "test@nexo.dev", "Cargo"),
            Some(&admin_session),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "creating must succeed");
        let (id,): (Uuid,) = sqlx::query_as("SELECT id FROM employees WHERE email = $1")
            .bind("test@nexo.dev")
            .fetch_one(&pool)
            .await
            .unwrap();
        let id_str = id.to_string();

        // Edit: same id, changed position.
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body(&id_str, "test@nexo.dev", "Cargo Senior"),
            Some(&admin_session),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "updating must succeed");
        let (position,): (String,) = sqlx::query_as("SELECT position FROM employees WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(position, "Cargo Senior", "the edit must persist");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1, "an update must not duplicate the row");

        // Deactivate: a soft status change, never a physical delete.
        let response = form_post(
            app.clone(),
            DeactivateEmployee::PATH,
            &form_body(&[("id", id_str.as_str())]),
            Some(&admin_session),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "deactivating must succeed"
        );
        let (status,): (String,) = sqlx::query_as("SELECT status FROM employees WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "inactive");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn login_logout_flow_with_cookies(pool: sqlx::PgPool) {
        seed_user(&pool, "flujo@nexo.test", "employee").await;
        let app = test_router(pool.clone());

        // Login: 200 + Location /panel + an httpOnly 7-day session cookie.
        let response = login_attempt(app.clone(), "flujo@nexo.test", PASSWORD).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(LOCATION).unwrap(),
            "/panel",
            "a successful login redirects to the panel"
        );
        let cookie = set_cookie(&response).expect("login must set the session cookie");
        let token = cookie
            .strip_prefix("nexo_session=")
            .and_then(|rest| rest.split(';').next())
            .unwrap()
            .to_string();
        assert!(!token.is_empty(), "the cookie carries the token: {cookie}");
        for attribute in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=604800"] {
            assert!(
                cookie.contains(attribute),
                "{attribute} missing in {cookie}"
            );
        }
        assert_eq!(session_count(&pool).await, 1, "login opens one session");

        // Authenticated request with the cookie.
        let response = form_post(app.clone(), CurrentUser::PATH, "", Some(&token)).await;
        assert_eq!(response.status(), StatusCode::OK);
        let text = body_text(response).await;
        assert!(
            text.contains("\"email\":\"flujo@nexo.test\""),
            "the cookie must authenticate, got: {text}"
        );

        // Logout: 200 + Location /acceso + the cookie expired.
        let response = form_post(app.clone(), Logout::PATH, "", Some(&token)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get(LOCATION).unwrap(), "/acceso");
        let cleared = set_cookie(&response).expect("logout must clear the cookie");
        assert!(
            cleared.starts_with("nexo_session=;") && cleared.contains("Max-Age=0"),
            "logout must expire the cookie, got: {cleared}"
        );
        assert_eq!(session_count(&pool).await, 0, "logout deletes the session");

        // The old token no longer authenticates.
        let response = form_post(app.clone(), CurrentUser::PATH, "", Some(&token)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "null", "signed out after logout");
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "x@nexo.test", "Cargo"),
            Some(&token),
        )
        .await;
        let text = body_text(response).await;
        assert!(
            text.contains("Necesitás iniciar sesión."),
            "a guarded call with the old token must be rejected, got: {text}"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn sessions_store_only_the_token_hash(pool: sqlx::PgPool) {
        seed_user(&pool, "hash@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let token = login(app.clone(), "hash@nexo.test").await;

        // No column of any session row contains the plaintext token.
        let rows: Vec<String> = sqlx::query_scalar("SELECT row_to_json(s)::text FROM sessions s")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(
            !rows[0].contains(&token),
            "the plaintext token must not be stored: {}",
            rows[0]
        );

        // What is stored is the SHA-256 of the cookie value.
        let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored, Sha256::digest(token.as_bytes()).to_vec());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn unknown_email_and_wrong_password_fail_identically(pool: sqlx::PgPool) {
        seed_user(&pool, "existe@nexo.test", "employee").await;
        let app = test_router(pool.clone());

        let response = login_attempt(app.clone(), "noexiste@nexo.test", PASSWORD).await;
        let unknown = assert_login_rejected(response, INVALID_CREDENTIALS).await;
        let response = login_attempt(app.clone(), "existe@nexo.test", "incorrecta").await;
        let wrong = assert_login_rejected(response, INVALID_CREDENTIALS).await;

        assert_eq!(unknown, wrong, "both failures must be indistinguishable");
        assert_eq!(session_count(&pool).await, 0, "no session is opened");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn login_backoff_per_email_never_refuses_the_right_password(pool: sqlx::PgPool) {
        seed_user(&pool, "victima@nexo.test", "employee").await;
        seed_user(&pool, "otra@nexo.test", "employee").await;
        let app = test_router_with(pool.clone(), fast_backoff_limiter());

        // 8 failures (any casing/spacing of the email share one key): never
        // refused; past the 5 free ones each attempt waits longer.
        let expected = [0, 0, 0, 0, 0, 50, 100, 200].map(Duration::from_millis);
        let emails = [
            "victima@nexo.test",
            " VICTIMA@nexo.test ",
            "Victima@Nexo.Test",
        ];
        for (email, delay) in emails.iter().cycle().zip(expected) {
            let started = Instant::now();
            let response = login_attempt(app.clone(), email, "incorrecta").await;
            assert_login_rejected(response, INVALID_CREDENTIALS).await;
            assert!(started.elapsed() >= delay, "expected a delay of {delay:?}");
        }

        // The right password still signs in, after the capped delay.
        let started = Instant::now();
        login(app.clone(), "victima@nexo.test").await;
        assert!(started.elapsed() >= Duration::from_millis(200));
        assert_eq!(session_count(&pool).await, 1);

        // The success does not wipe the failures: the next wrong attempt is
        // still delayed by the cap (no fresh budget for an attacker).
        let started = Instant::now();
        let response = login_attempt(app.clone(), "victima@nexo.test", "incorrecta").await;
        assert_login_rejected(response, INVALID_CREDENTIALS).await;
        assert!(started.elapsed() >= Duration::from_millis(200));

        // Another email is not affected.
        login(app.clone(), "otra@nexo.test").await;
        assert_eq!(session_count(&pool).await, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn login_delay_does_not_block_other_requests(pool: sqlx::PgPool) {
        seed_user(&pool, "lenta@nexo.test", "employee").await;
        // Every attempt waits 500 ms (no free failures).
        let limiter = LoginRateLimiter::with_backoff(
            0,
            Duration::from_millis(500),
            Duration::from_millis(500),
        );
        let app = test_router_with(pool.clone(), limiter);

        let started = Instant::now();
        let delayed = async {
            let response = login_attempt(app.clone(), "lenta@nexo.test", PASSWORD).await;
            (response, started.elapsed())
        };
        let other = async {
            let response = form_post(app.clone(), CurrentUser::PATH, "", None).await;
            (response, started.elapsed())
        };
        let ((delayed, delayed_at), (other, other_at)) = tokio::join!(delayed, other);

        assert_eq!(
            delayed.status(),
            StatusCode::OK,
            "the delayed login succeeds"
        );
        assert!(set_cookie(&delayed).is_some());
        assert!(delayed_at >= Duration::from_millis(500), "{delayed_at:?}");
        assert_eq!(other.status(), StatusCode::OK);
        assert!(
            other_at < Duration::from_millis(250),
            "a concurrent request waited {other_at:?} behind the login delay"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn purge_failure_does_not_fail_login(pool: sqlx::PgPool) {
        seed_user(&pool, "purga@nexo.test", "employee").await;
        // Any DELETE on sessions (the purge) now fails.
        sqlx::query(
            "CREATE FUNCTION fail_session_delete() RETURNS trigger LANGUAGE plpgsql AS \
             $$ BEGIN RAISE EXCEPTION 'purge unavailable'; END $$",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "CREATE TRIGGER fail_session_delete BEFORE DELETE ON sessions \
             FOR EACH STATEMENT EXECUTE FUNCTION fail_session_delete()",
        )
        .execute(&pool)
        .await
        .unwrap();
        let app = test_router(pool.clone());

        let token = login(app.clone(), "purga@nexo.test").await;
        assert_eq!(session_count(&pool).await, 1);
        let response = form_post(app.clone(), CurrentUser::PATH, "", Some(&token)).await;
        let text = body_text(response).await;
        assert!(
            text.contains("\"email\":\"purga@nexo.test\""),
            "the new session must work, got: {text}"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn overlong_email_is_rejected_generically(pool: sqlx::PgPool) {
        let domain = "@nexo.test";
        let at_limit = format!("{}{domain}", "a".repeat(MAX_LOGIN_EMAIL_LEN - domain.len()));
        let overlong = format!("b{at_limit}");
        assert_eq!(at_limit.len(), MAX_LOGIN_EMAIL_LEN);
        let limiter = LoginRateLimiter::default();
        let app = test_router_with(pool.clone(), limiter.clone());

        // Over the limit: the generic error, without touching the limiter.
        let response = login_attempt(app.clone(), &overlong, PASSWORD).await;
        let rejected = assert_login_rejected(response, INVALID_CREDENTIALS).await;
        assert_eq!(limiter.tracked_keys(), 0, "overlong emails are not tracked");
        assert_eq!(session_count(&pool).await, 0);

        // At the limit: an ordinary (tracked) failed login, same body.
        let response = login_attempt(app.clone(), &at_limit, PASSWORD).await;
        let ordinary = assert_login_rejected(response, INVALID_CREDENTIALS).await;
        assert_eq!(limiter.tracked_keys(), 1);
        assert_eq!(
            rejected, ordinary,
            "indistinguishable from a wrong password"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn login_rate_limit_per_peer_ip(pool: sqlx::PgPool) {
        seed_user(&pool, "valida@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let attacker: SocketAddr = "203.0.113.7:50000".parse().unwrap();
        let other: SocketAddr = "198.51.100.9:50001".parse().unwrap();

        // 20 failures from one peer, each on a different email (no email key
        // reaches its own limit).
        for i in 0..20 {
            let response = login_from(
                app.clone(),
                attacker,
                &format!("nadie{i}@nexo.test"),
                "incorrecta",
                None,
            )
            .await;
            assert_login_rejected(response, INVALID_CREDENTIALS).await;
        }

        // The peer is now limited, and X-Forwarded-For does not lift it.
        let response = login_from(
            app.clone(),
            attacker,
            "valida@nexo.test",
            PASSWORD,
            Some("198.51.100.9"),
        )
        .await;
        assert_login_rejected_with(response, StatusCode::TOO_MANY_REQUESTS, TOO_MANY_ATTEMPTS)
            .await;
        assert_eq!(session_count(&pool).await, 0, "the limit opens no session");

        // The same account from another peer signs in normally.
        let response = login_from(app.clone(), other, "valida@nexo.test", PASSWORD, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            set_cookie(&response).is_some(),
            "the other peer gets a session"
        );
        assert_eq!(session_count(&pool).await, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn session_cookie_is_secure_only_when_configured(pool: sqlx::PgPool) {
        seed_user(&pool, "segura@nexo.test", "employee").await;
        for secure in [false, true] {
            let app = test_router_with_settings(
                pool.clone(),
                HttpSettings {
                    cookie_secure: secure,
                    ..HttpSettings::default()
                },
            );
            let response = login_attempt(app.clone(), "segura@nexo.test", PASSWORD).await;
            assert_eq!(response.status(), StatusCode::OK);
            let cookie = set_cookie(&response).expect("login sets the cookie");
            let token = cookie
                .strip_prefix("nexo_session=")
                .and_then(|rest| rest.split(';').next())
                .unwrap()
                .to_string();

            let response = form_post(app.clone(), Logout::PATH, "", Some(&token)).await;
            assert_eq!(response.status(), StatusCode::OK);
            let cleared = set_cookie(&response).expect("logout clears the cookie");
            assert!(cleared.starts_with("nexo_session=;"), "{cleared}");
            assert!(cleared.contains("Max-Age=0"), "{cleared}");

            // Login and logout cookies carry the same attributes.
            for header in [&cookie, &cleared] {
                let attributes: Vec<&str> = header.split(';').map(str::trim).skip(1).collect();
                for attribute in ["HttpOnly", "SameSite=Lax", "Path=/"] {
                    assert!(attributes.contains(&attribute), "{attribute}: {header}");
                }
                assert_eq!(
                    attributes.contains(&"Secure"),
                    secure,
                    "Secure must be {secure}: {header}"
                );
            }
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn trusted_proxy_forwarded_for_keys_the_login_limit(pool: sqlx::PgPool) {
        seed_user(&pool, "valida@nexo.test", "employee").await;
        let app = test_router_with_settings(
            pool.clone(),
            HttpSettings {
                trusted_proxies: TrustedProxies::parse("10.0.0.0/8").unwrap(),
                ..HttpSettings::default()
            },
        );
        let proxy: SocketAddr = "10.0.0.1:443".parse().unwrap();

        // 20 failures from the client 203.0.113.7 behind the proxy, each with
        // a different spoofed left-most entry.
        for i in 0..20 {
            let response = login_from(
                app.clone(),
                proxy,
                &format!("nadie{i}@nexo.test"),
                "incorrecta",
                Some(&format!("198.51.100.{i}, 203.0.113.7")),
            )
            .await;
            assert_login_rejected(response, INVALID_CREDENTIALS).await;
        }

        // That client is limited, whatever it puts on the left.
        let response = login_from(
            app.clone(),
            proxy,
            "valida@nexo.test",
            PASSWORD,
            Some("198.51.100.200, 203.0.113.7"),
        )
        .await;
        assert_login_rejected_with(response, StatusCode::TOO_MANY_REQUESTS, TOO_MANY_ATTEMPTS)
            .await;

        // Another client behind the same proxy is not (even when it spoofs
        // the limited address on the left).
        let response = login_from(
            app.clone(),
            proxy,
            "valida@nexo.test",
            PASSWORD,
            Some("203.0.113.7, 198.51.100.9"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(set_cookie(&response).is_some());

        // An untrusted peer's X-Forwarded-For is still ignored: the limited
        // client connecting directly cannot claim another address.
        let limited: SocketAddr = "203.0.113.7:50000".parse().unwrap();
        let response = login_from(
            app.clone(),
            limited,
            "valida@nexo.test",
            PASSWORD,
            Some("198.51.100.10"),
        )
        .await;
        assert_login_rejected_with(response, StatusCode::TOO_MANY_REQUESTS, TOO_MANY_ATTEMPTS)
            .await;
        assert_eq!(session_count(&pool).await, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn login_without_a_free_verification_slot_answers_429(pool: sqlx::PgPool) {
        seed_user(&pool, "ocupada@nexo.test", "employee").await;
        let limiter =
            LoginRateLimiter::default().with_verification_slots(1, Duration::from_millis(100));
        let app = test_router_with(pool.clone(), limiter.clone());
        let peer: SocketAddr = "203.0.113.20:50000".parse().unwrap();

        // Every verification slot is busy for longer than the wait.
        let held = limiter.verification_slot().await.expect("the only slot");
        let started = Instant::now();
        let response = login_from(app.clone(), peer, "ocupada@nexo.test", PASSWORD, None).await;
        assert_login_rejected_with(response, StatusCode::TOO_MANY_REQUESTS, TOO_MANY_ATTEMPTS)
            .await;
        assert!(started.elapsed() >= Duration::from_millis(100));
        assert_eq!(session_count(&pool).await, 0, "no session row");
        assert_eq!(
            limiter.tracked_keys(),
            0,
            "the attempt is given back: no failure counted for the email or the IP"
        );

        // Once a slot frees up, the same login succeeds.
        drop(held);
        let response = login_from(app.clone(), peer, "ocupada@nexo.test", PASSWORD, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(set_cookie(&response).is_some());
        assert_eq!(session_count(&pool).await, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_429_cause_is_logged_without_the_email(pool: sqlx::PgPool) {
        let email = "secret-user@nexo.test";
        seed_user(&pool, email, "employee").await;
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = lines.clone();
        let limiter = LoginRateLimiter::default()
            .with_verification_slots(1, Duration::from_millis(50))
            .with_refusal_log(move |line| sink.lock().unwrap().push(line.to_owned()));
        let app = test_router_with(pool.clone(), limiter.clone());
        let now = Instant::now();
        let refused = |response: axum::http::Response<Body>| async move {
            assert_login_rejected_with(response, StatusCode::TOO_MANY_REQUESTS, TOO_MANY_ATTEMPTS)
                .await;
        };

        // Per-IP limit: the peer's 20 attempts are spent; two more logins
        // are refused, and the identical second refusal is throttled.
        let attacker: SocketAddr = "203.0.113.7:50000".parse().unwrap();
        for _ in 0..20 {
            limiter
                .acquire_at("x@x.test", Some(attacker.ip()), now)
                .unwrap();
        }
        for _ in 0..2 {
            refused(login_from(app.clone(), attacker, email, PASSWORD, None).await).await;
        }
        // Verification slot timeout.
        let held = limiter.verification_slot().await.expect("the only slot");
        let peer: SocketAddr = "198.51.100.4:50000".parse().unwrap();
        refused(login_from(app.clone(), peer, email, PASSWORD, None).await).await;
        drop(held);
        // Pool full: live host buckets and aggregates everywhere.
        for i in 0..10_000u32 {
            let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
            let _ = limiter.acquire_at("fill@x.test", Some(ip), now);
        }
        for i in 0..1_000u32 {
            let ip = IpAddr::from([100, 64 + (i >> 8) as u8, i as u8, 1]);
            let _ = limiter.acquire_at("fill@x.test", Some(ip), now);
        }
        let newcomer: SocketAddr = "192.0.2.99:50000".parse().unwrap();
        refused(login_from(app.clone(), newcomer, email, PASSWORD, None).await).await;

        let prefix = "login refused with HTTP 429: ";
        assert_eq!(
            *lines.lock().unwrap(),
            [
                format!("{prefix}per-IP limit: 203.0.113.7/32 has 20 attempts in the window"),
                format!("{prefix}verification slot timeout: no slot freed up in time"),
                format!(
                    "{prefix}IP pool full: every bucket is live, 192.0.2.0/24 cannot be tracked"
                ),
            ]
        );
        assert_eq!(session_count(&pool).await, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_empty_role_list_admits_only_admins(pool: sqlx::PgPool) {
        // `pending_redemptions` guards with `reconocimientos.decidir_canjes`,
        // Administrador's alone.
        for (email, role) in [
            ("colabora@nexo.test", "employee"),
            ("lider@nexo.test", "leader"),
            ("admin@nexo.test", "admin"),
        ] {
            seed_user(&pool, email, role).await;
        }
        let app = test_router(pool.clone());
        for (email, allowed) in [
            ("colabora@nexo.test", false),
            ("lider@nexo.test", false),
            ("admin@nexo.test", true),
        ] {
            let session = login(app.clone(), email).await;
            let response =
                form_post(app.clone(), PendingRedemptions::PATH, "", Some(&session)).await;
            let status = response.status();
            let text = body_text(response).await;
            if allowed {
                assert_eq!((status, text.as_str()), (StatusCode::OK, "[]"), "{email}");
            } else {
                assert_eq!(status, StatusCode::FORBIDDEN, "{email}");
                assert!(
                    text.contains("No tenés permisos para esta acción."),
                    "{text}"
                );
            }
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn employee_writes_on_unknown_or_foreign_ids_are_rejected(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let org_b = seed_org(&pool, "empresa-b").await;
        let (foreign,): (Uuid,) = sqlx::query_as(
            "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, 'Bruno', 'Bravo', 'bruno@empresa-b.test', 'Ventas', '2023-01-02') \
             RETURNING id",
        )
        .bind(org_b)
        .fetch_one(&pool)
        .await
        .unwrap();
        let snapshot = || async {
            sqlx::query_scalar::<_, String>(
                "SELECT json_agg(e ORDER BY e.id)::text FROM employees e",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let before = snapshot().await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "admin@nexo.test").await;

        for id in [foreign, Uuid::new_v4()].map(|id| id.to_string()) {
            let save = save_employee_body(&id, "nuevo@nexo.test", "Cargo");
            let deactivate = form_body(&[("id", id.as_str())]);
            for (path, body) in [
                (SaveEmployee::PATH, save),
                (DeactivateEmployee::PATH, deactivate),
            ] {
                let response = form_post(app.clone(), path, &body, Some(&session)).await;
                assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
                let text = body_text(response).await;
                assert!(text.contains("El legajo no existe."), "{path}: {text}");
            }
        }
        assert_eq!(snapshot().await, before, "no row written");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn login_purges_expired_sessions(pool: sqlx::PgPool) {
        seed_user(&pool, "vieja@nexo.test", "employee").await;
        seed_user(&pool, "vigente@nexo.test", "employee").await;
        seed_user(&pool, "nueva@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let old = login(app.clone(), "vieja@nexo.test").await;
        let live = login(app.clone(), "vigente@nexo.test").await;
        sqlx::query(
            "UPDATE sessions SET expires_at = now() - interval '1 minute' \
             WHERE user_id = (SELECT id FROM users WHERE email = 'vieja@nexo.test')",
        )
        .execute(&pool)
        .await
        .unwrap();

        let new = login(app.clone(), "nueva@nexo.test").await;

        let mut emails: Vec<String> =
            sqlx::query_scalar("SELECT u.email FROM sessions s JOIN users u ON u.id = s.user_id")
                .fetch_all(&pool)
                .await
                .unwrap();
        emails.sort();
        assert_eq!(
            emails,
            ["nueva@nexo.test", "vigente@nexo.test"],
            "creating a session purges the expired one and keeps the live ones"
        );
        for (token, signed_in) in [(old, false), (live, true), (new, true)] {
            let response = form_post(app.clone(), CurrentUser::PATH, "", Some(&token)).await;
            let text = body_text(response).await;
            assert_eq!(text != "null", signed_in, "unexpected current_user: {text}");
        }
    }

    /// Every `/panel` URL the app serves (the parent route's index plus
    /// each child page). `/panel/colaboradores` is not here since Legajos
    /// moved to the admin console (F0-24): see
    /// `legacy_legajos_url_sends_admins_to_the_console`.
    const PANEL_URLS: [&str; 15] = [
        "/panel",
        "/panel/legajo",
        "/panel/asistencia",
        "/panel/turnos",
        "/panel/control-horario",
        "/panel/control-horario/reportes",
        "/panel/organigrama",
        "/panel/personas",
        "/panel/vacaciones",
        "/panel/aprobaciones",
        "/panel/muro",
        "/panel/noticias",
        "/panel/reconocimientos",
        "/panel/canjes",
        "/panel/celebraciones",
    ];

    /// Stable marker on the root element of the panel shell.
    const SHELL_MARKER: &str = r#"data-shell="panel""#;

    /// GETs a page the way a browser does, optionally with a session cookie;
    /// returns the status, the `Location` header and the body.
    async fn page_get(
        app: axum::Router,
        path: &str,
        session: Option<&str>,
    ) -> (StatusCode, Option<String>, String) {
        let mut builder = Request::builder()
            .method("GET")
            .uri(path)
            .header(axum::http::header::ACCEPT, "text/html");
        if let Some(session) = session {
            builder = builder.header(COOKIE, format!("nexo_session={session}"));
        }
        let response = app
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(LOCATION)
            .map(|value| value.to_str().unwrap().to_string());
        (status, location, body_text(response).await)
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn panel_urls_keep_their_auth_guard_and_role_navigation(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let admin = login(app.clone(), "admin@nexo.test").await;
        let employee = login(app.clone(), "colabora@nexo.test").await;
        // Admin-only control of the collaborator shell: since F0-24 it is
        // the switcher to the admin console (Legajos left the panel nav).
        let admin_only_link = r#"href="/admin""#;

        for path in PANEL_URLS {
            // Anonymous: redirected to the sign-in page, no shell rendered.
            let (status, location, body) = page_get(app.clone(), path, None).await;
            assert_eq!(status, StatusCode::FOUND, "{path} anonymous");
            assert_eq!(location.as_deref(), Some("/acceso"), "{path} anonymous");
            assert!(!body.contains(">Salir<"), "{path}: no shell for anonymous");

            // Signed in: the page renders, and the nav follows the role.
            for (who, session, sees_admin_link) in
                [("admin", &admin, true), ("employee", &employee, false)]
            {
                let (status, location, body) = page_get(app.clone(), path, Some(session)).await;
                assert_eq!(status, StatusCode::OK, "{path} as {who}");
                assert_eq!(location, None, "{path} as {who}");
                assert!(body.contains(">Salir<"), "{path} as {who}: shell rendered");
                assert_eq!(
                    body.contains(admin_only_link),
                    sees_admin_link,
                    "{path} as {who}: admin-only nav entry"
                );
            }
        }

        // An unknown /panel URL is still a 404, signed in or not.
        for session in [None, Some(admin.as_str())] {
            let (status, location, _) = page_get(app.clone(), "/panel/no-existe", session).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "session: {session:?}");
            assert_eq!(location, None);
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn panel_children_render_the_shell_exactly_once(pool: sqlx::PgPool) {
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "colabora@nexo.test").await;

        for (path, heading) in [("/panel", ">Muro</h1>"), ("/panel/muro", ">Muro</h1>")] {
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(body.matches(SHELL_MARKER).count(), 1, "{path}: one shell");
            assert_eq!(body.matches("<aside").count(), 1, "{path}: one sidebar");
            assert_eq!(body.matches(">Salir<").count(), 1, "{path}: one top bar");
            assert!(body.contains(heading), "{path}: the child page is rendered");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn mobile_navigation_opens_the_sidebar_in_a_drawer(pool: sqlx::PgPool) {
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "colabora@nexo.test").await;

        for path in ["/panel", "/panel/noticias"] {
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");

            // The hamburger of the top bar opens the navigation drawer
            // (the other dialog trigger is the bell of the notifications).
            let triggers: Vec<&str> = open_tags(&body, r#"aria-haspopup="dialog""#)
                .into_iter()
                .filter(|tag| !tag.contains(r#"data-notifications="bell""#))
                .collect();
            assert_eq!(triggers.len(), 1, "{path}: one drawer trigger");
            let trigger = triggers[0];
            assert!(trigger.starts_with("<button"), "{trigger}");
            assert_eq!(attr(trigger, "aria-label"), Some("Menú"), "{trigger}");
            assert_eq!(attr(trigger, "aria-expanded"), Some("false"), "{trigger}");
            assert!(top_bar(&body).contains(trigger), "{path}: in the top bar");
            // Closed, the drawer renders nothing: one sidebar, one nav.
            assert!(!body.contains(r#"role="dialog""#), "{path}: drawer closed");
            assert_eq!(body.matches("<aside").count(), 1, "{path}");
            assert_eq!(
                body.matches(r#"<nav aria-label="Navegación principal""#)
                    .count(),
                1,
                "{path}: one navigation landmark"
            );

            // The horizontal scroller is gone; the sidebar is desktop-only.
            let header = top_bar(&body);
            assert!(!header.contains("<nav"), "{path}: no nav in the top bar");
            assert!(!header.contains("overflow-x-auto"), "{path}: no scroller");
            let aside = open_tags(&body, "<aside")[0];
            assert!(
                attr(aside, "class")
                    .unwrap()
                    .split_whitespace()
                    .any(|class| class == "lg:flex"),
                "{aside}"
            );
        }
    }

    /// Sidebar destinations per role before F0-20, captured from the flat
    /// `nav_items` list it replaced. The old "Escritorio" entry (`/panel`)
    /// is left out: the panel home is now the Muro (S3), which keeps its
    /// own entry.
    const EMPLOYEE_NAV: [&str; 11] = [
        "/panel/legajo",
        "/panel/asistencia",
        "/panel/turnos",
        "/panel/vacaciones",
        "/panel/organigrama",
        "/panel/personas",
        "/panel/muro",
        "/panel/noticias",
        "/panel/reconocimientos",
        "/panel/canjes",
        "/panel/celebraciones",
    ];

    #[sqlx::test(migrations = "./migrations")]
    async fn sidebar_keeps_the_navigation_of_each_role(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        seed_user(&pool, "lider@nexo.test", "leader").await;
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        seed_user(&pool, "con-legajo@nexo.test", "employee").await;
        let legajo: Uuid = sqlx::query_scalar(
            "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, 'Ana', 'Prueba', 'con-legajo@nexo.test', 'Analista', '2024-03-01') \
             RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE users SET employee_id = $1 WHERE email = 'con-legajo@nexo.test'")
            .bind(legajo)
            .execute(&pool)
            .await
            .unwrap();
        let app = test_router(pool.clone());
        // What an account without a legajo keeps (S18 of
        // `odd/tasks/usuarios-roles-ajustes.md`): the general reads and the
        // page of its legajo, which says there is none.
        const GENERAL: [&str; 7] = [
            "/panel/legajo",
            "/panel/organigrama",
            "/panel/personas",
            "/panel/muro",
            "/panel/noticias",
            "/panel/reconocimientos",
            "/panel/celebraciones",
        ];

        for (email, base, extra) in [
            // Legajos (`/panel/colaboradores`) moved to the admin console
            // (F0-24): admins reach it through the shell switcher. Control
            // horario (T6 of `odd/tasks/asistencia.md`) is RR.HH.'s and the
            // leaders'.
            (
                "admin@nexo.test",
                &EMPLOYEE_NAV[..],
                &["/panel/aprobaciones", "/panel/control-horario"][..],
            ),
            // A stored leader without a legajo: the general reads only.
            // Without a legajo nobody reports to them, so they are no Líder
            // ((a) of `crate::permissions`, T9): Turnos, Control horario and
            // Aprobaciones left with their modules.
            ("lider@nexo.test", &GENERAL[..], &[][..]),
            ("colabora@nexo.test", &GENERAL[..], &[][..]),
            ("con-legajo@nexo.test", &EMPLOYEE_NAV[..], &[][..]),
        ] {
            let session = login(app.clone(), email).await;
            let mut expected: Vec<&str> = base.iter().chain(extra).copied().collect();
            expected.sort_unstable();

            for path in ["/panel/legajo", "/panel/noticias"] {
                let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
                assert_eq!(status, StatusCode::OK, "{path} as {email}");
                let mut hrefs: Vec<String> = links(sidebar(&body))
                    .into_iter()
                    .map(|(href, _)| href)
                    .filter(|href| href != "/panel")
                    .collect();
                hrefs.sort_unstable();
                assert_eq!(hrefs, expected, "{path} as {email}: sidebar entries");
            }
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn sidebar_marks_the_current_page(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "admin@nexo.test").await;

        for (path, active) in [
            ("/panel", "/panel/muro"),
            ("/panel/muro", "/panel/muro"),
            ("/panel/muro/programadas", "/panel/muro"),
            ("/panel/noticias", "/panel/noticias"),
            ("/panel/vacaciones", "/panel/vacaciones"),
            ("/panel/aprobaciones", "/panel/aprobaciones"),
            ("/panel/legajo", "/panel/legajo"),
        ] {
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            let aside = sidebar(&body);
            assert!(
                aside.contains(r#"<nav aria-label="Navegación principal""#),
                "{path}: labelled nav landmark in {aside}"
            );
            assert!(aside.contains("w-sidebar"), "{path}: 280 px token");
            assert!(aside.contains("bg-sidebar-collab"), "{path}: light surface");

            let links = links(aside);
            let current: Vec<&str> = links
                .iter()
                .filter(|(_, current)| *current)
                .map(|(href, _)| href.as_str())
                .collect();
            assert_eq!(current, [active], "{path}: exactly one current entry");
            for entry in aside.split("<a ").skip(1) {
                let entry = &entry[..entry.find("</a>").expect("the entry closes")];
                assert_eq!(
                    entry.matches("data-icon=").count(),
                    1,
                    "{path}: one icon per entry: {entry}"
                );
            }
            assert_eq!(
                aside.matches("bg-sidebar-collab-active").count(),
                1,
                "{path}: only the current entry wears the pill"
            );
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn sidebar_groups_collapse_and_the_rail_toggle_render_with_aria(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "admin@nexo.test").await;

        let (status, _, body) = page_get(app.clone(), "/panel/noticias", Some(&session)).await;
        assert_eq!(status, StatusCode::OK);
        let aside = sidebar(&body);

        // The server always renders the expanded sidebar (no stored
        // preference is known there): every group open, full width.
        let root = open_tags(aside, "<aside")[0];
        assert_eq!(attr(root, "id"), Some("menu-lateral"), "{root}");
        assert!(
            attr(root, "class")
                .unwrap()
                .split_whitespace()
                .any(|class| class == "w-sidebar"),
            "{root}"
        );
        // Every group the collaborator navigation uses (the admin-only
        // ones never render here).
        let groups = crate::shell::NavGroup::ALL.into_iter().filter(|group| {
            crate::shell::COLLAB_NAV
                .iter()
                .any(|item| item.group == *group)
        });
        for group in groups {
            let header_id = format!("nav-grupo-{}", group.slug());
            let list_id = format!("{header_id}-lista");
            let headers = open_tags(aside, &format!(r#"id="{header_id}""#));
            assert_eq!(headers.len(), 1, "{header_id}: {aside}");
            let header = headers[0];
            assert!(header.starts_with(r#"<button type="button""#), "{header}");
            assert_eq!(attr(header, "aria-expanded"), Some("true"), "{header}");
            assert_eq!(attr(header, "aria-controls"), Some(list_id.as_str()));
            let after = &aside[aside.find(header).unwrap()..];
            let label_at = after.find(group.label()).expect("group label");
            let chevron_at = after
                .find(r#"data-icon="chevron-down""#)
                .expect("group chevron");
            assert!(label_at < chevron_at, "{header_id}: label, then chevron");
            assert!(
                chevron_at < after.find("</button>").unwrap(),
                "{header_id}: the chevron is inside the toggle"
            );
            let lists = open_tags(aside, &format!(r#"id="{list_id}""#));
            assert_eq!(lists.len(), 1, "{list_id}: {aside}");
            assert!(lists[0].starts_with("<ul"), "{}", lists[0]);
            assert_eq!(attr(lists[0], "aria-labelledby"), Some(header_id.as_str()));
            assert!(
                !lists[0].contains(" hidden"),
                "{list_id} open: {}",
                lists[0]
            );
        }

        // The hamburger of the top bar toggles the rail; it controls the
        // sidebar and reports it expanded.
        let toggles = open_tags(&body, r#"aria-controls="menu-lateral""#);
        assert_eq!(toggles.len(), 1, "one rail toggle");
        let toggle = toggles[0];
        assert!(toggle.starts_with(r#"<button type="button""#), "{toggle}");
        assert_eq!(attr(toggle, "aria-label"), Some("Menú lateral"), "{toggle}");
        assert_eq!(attr(toggle, "aria-expanded"), Some("true"), "{toggle}");
        let after = &body[body.find(toggle).unwrap()..];
        assert!(
            after.find(r#"data-icon="menu""#).unwrap() < after.find("</button>").unwrap(),
            "hamburger icon"
        );
        assert!(
            top_bar(&body).contains(toggle),
            "the toggle is in the top bar"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn muro_is_the_panel_home(pool: sqlx::PgPool) {
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "colabora@nexo.test").await;

        let (status, location, body) = page_get(app.clone(), "/panel", Some(&session)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(location, None, "the home renders in place, no extra hop");
        assert!(body.contains(">Muro</h1>"), "the Muro is the home");
        assert!(!body.contains("Escritorio"), "the placeholder desk is gone");
        let first = links(sidebar(&body))
            .into_iter()
            .next()
            .map(|(href, _)| href);
        assert_eq!(
            first.as_deref(),
            Some("/panel/muro"),
            "Muro is the first entry"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn top_bar_shows_the_organization_and_the_avatar_menu(pool: sqlx::PgPool) {
        seed_user(&pool, "colabora@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "colabora@nexo.test").await;

        let (status, _, body) = page_get(app.clone(), "/panel/noticias", Some(&session)).await;
        assert_eq!(status, StatusCode::OK);
        let header = top_bar(&body);
        let root = open_tags(header, "<header")[0];
        assert!(
            attr(root, "class")
                .unwrap()
                .split_whitespace()
                .any(|class| class == "h-topbar"),
            "72 px top bar: {root}"
        );
        // The top bar spans the whole shell: it comes before the sidebar,
        // which sits below it with no logo block of its own (muro-humand
        // S3; before, a 72 px logo block lined up with the top bar).
        let aside = sidebar(&body);
        assert!(
            body.find("<header").unwrap() < body.find("<aside").unwrap(),
            "top bar above the sidebar"
        );
        assert!(!aside.contains("h-topbar"), "no logo block: {aside}");
        assert!(has_class(open_tags(aside, "<aside")[0], "lg:top-topbar"));

        // Organization on the left: its saved name (S4 of
        // `usuarios-roles-ajustes`; the demo company's).
        let org = open_tags(header, "data-org-name");
        assert_eq!(org.len(), 1, "{header}");
        assert!(header.contains(">Nexo Demo</span>"), "{header}");
        let org_at = header.find(org[0]).unwrap();

        // No help button until help has a target (L13 advisory): removed,
        // not disabled.
        assert!(
            open_tags(header, r#"aria-label="Ayuda""#).is_empty(),
            "{header}"
        );
        assert!(!header.contains(r#"data-icon="circle-question-mark""#));

        // Avatar menu: a native disclosure (`<details>`), closed in the
        // server HTML, whose summary carries the user's initials.
        let menus = open_tags(header, "<details");
        assert_eq!(menus.len(), 1, "{header}");
        assert_eq!(attr(menus[0], "open"), None, "closed: {}", menus[0]);
        assert!(!menus[0].contains(" open"), "closed: {}", menus[0]);
        let triggers = open_tags(header, "<summary");
        assert_eq!(triggers.len(), 1, "{header}");
        let trigger = triggers[0];
        assert_eq!(attr(trigger, "id"), Some("menu-usuario-trigger"));
        assert_eq!(attr(trigger, "aria-controls"), Some("menu-usuario"));
        assert_eq!(
            attr(trigger, "aria-label"),
            Some("Menú de colabora@nexo.test"),
            "{trigger}"
        );
        assert_eq!(
            body.matches(r#"id="menu-usuario-trigger""#).count(),
            1,
            "one trigger id"
        );
        let trigger_at = header.find(trigger).unwrap();
        assert!(org_at < trigger_at, "organization left, avatar right");
        let panels = open_tags(header, r#"id="menu-usuario""#);
        assert_eq!(panels.len(), 1, "{header}");
        assert_eq!(attr(panels[0], "aria-labelledby"), attr(trigger, "id"));
        assert!(
            !panels[0].contains(" hidden"),
            "the disclosure hides it, not an attribute: {}",
            panels[0]
        );

        // Its items, in tab order: "Mi perfil", then "Salir" (the logout
        // form).
        let menu = element(header, "details");
        assert!(!menu.contains(r#"tabindex="-1""#), "{menu}");
        let profile = open_tags(menu, r#"href="/panel/legajo""#);
        assert_eq!(profile.len(), 1, "{menu}");
        assert!(profile[0].starts_with("<a "), "{}", profile[0]);
        let profile_at = header.find(">Mi perfil<").expect("Mi perfil");
        let logout_at = header.find(">Salir<").expect("Salir");
        assert!(trigger_at < profile_at && profile_at < logout_at);
        assert_eq!(body.matches(">Salir<").count(), 1, "one logout control");
        let form = open_tags(header, "<form");
        assert_eq!(form.len(), 1, "{header}");
        let action = attr(form[0], "action").expect("the form posts somewhere");
        assert_eq!(action, Logout::PATH, "{}", form[0]);
        assert_eq!(attr(form[0], "method"), Some("post"), "{}", form[0]);

        // Submitting that form still signs the user out.
        let response = form_post(app.clone(), action, "", Some(&session)).await;
        assert_eq!(response.headers().get(LOCATION).unwrap(), "/acceso");
        assert_eq!(session_count(&pool).await, 0, "logout deletes the session");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn top_bar_spans_the_shell_with_the_brand_and_working_actions(pool: sqlx::PgPool) {
        let [admin, leader, employee] = seed_roles(&pool).await;
        let app = test_router(pool.clone());

        for (email, path, home, shows_jornada, shows_invite) in [
            (admin, "/panel/noticias", "/panel", true, true),
            // Without a legajo there is nothing to punch for: only who holds
            // `reloj.fichar` (an admin holds every permission) gets the
            // link (S18 of `odd/tasks/usuarios-roles-ajustes.md`).
            (leader, "/panel/noticias", "/panel", false, false),
            (employee, "/panel/noticias", "/panel", false, false),
            (admin, "/admin", "/admin", false, true),
            (admin, "/admin/usuarios", "/admin", false, true),
            (admin, "/admin/vacaciones", "/admin", false, true),
        ] {
            let session = login(app.clone(), email).await;
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{path} as {email}");
            let bar = top_bar(&body);

            // Full width: the header is a direct child of the shell root,
            // before the row that holds the sidebar and the content.
            let header_at = body.find("<header").unwrap();
            assert!(header_at < body.find("<aside").unwrap(), "{path}");
            let content_at = body.find(r#"<main class="flex-1"#).expect("shell main");
            assert!(header_at < content_at, "{path}");
            let root = open_tags(bar, "<header")[0];
            for class in ["h-topbar", "border-b", "border-line", "sticky", "top-0"] {
                assert!(has_class(root, class), "{path}: {class} in {root}");
            }

            // Brand: the "N" mark and the organization name, a link home.
            let brand = open_tags(bar, "data-org-name");
            assert_eq!(brand.len(), 1, "{path}: {bar}");
            assert!(brand[0].starts_with("<a "), "{}", brand[0]);
            assert_eq!(attr(brand[0], "href"), Some(home), "{path}");
            let brand_html = element(bar, "a");
            assert!(brand_html.contains(">N</span>"), "{path}: {brand_html}");
            assert!(
                brand_html.contains(">Nexo Demo</span>"),
                "{path}: {brand_html}"
            );

            // Only working controls (S5): no search or help. The bell
            // (S7 of `vacaciones-cierre`) is there for every role, between
            // the actions and the avatar menu.
            let bell = open_tags(bar, r#"data-notifications="bell""#);
            assert_eq!(bell.len(), 1, "{path} as {email}: the bell");
            assert!(bell[0].starts_with("<button"), "{}", bell[0]);
            assert!(
                bar.find(bell[0]).unwrap() < bar.find("<details").unwrap(),
                "{path}: the bell before the avatar menu"
            );
            for absent in [
                r#"role="search""#,
                r#"type="search""#,
                r#"data-icon="search""#,
                r#"data-icon="circle-question-mark""#,
                "Notificaciones",
                "Ayuda",
                "Buscar",
            ] {
                assert!(!bar.contains(absent), "{path} as {email}: {absent}");
            }

            // "Iniciar jornada" is a link to the attendance page.
            let jornada = open_tags(bar, r#"href="/panel/asistencia""#);
            assert_eq!(
                jornada.len(),
                usize::from(shows_jornada),
                "{path} as {email}"
            );
            assert_eq!(bar.contains(">Iniciar jornada<"), shows_jornada, "{path}");
            // "Invitar personas" (admins only) opens Usuarios.
            let invite = open_tags(bar, r#"href="/admin/usuarios""#);
            assert_eq!(invite.len(), usize::from(shows_invite), "{path} as {email}");
            assert_eq!(bar.contains(">Invitar personas<"), shows_invite, "{path}");

            // Brand left, actions, then the avatar menu on the right.
            let brand_at = bar.find(brand[0]).unwrap();
            let avatar_at = bar.find("<details").unwrap();
            for action in jornada.iter().chain(&invite) {
                assert!(action.starts_with("<a "), "{action}");
                assert!(has_class(action, "border-brand-600"), "outline: {action}");
                let at = bar.find(action).unwrap();
                assert!(brand_at < at && at < avatar_at, "{path}: {action}");
            }
        }
    }

    // -----------------------------------------------------------------------
    // Admin console (F0-24)
    // -----------------------------------------------------------------------

    /// Marker on the root element of the admin console shell.
    const ADMIN_SHELL_MARKER: &str = r#"data-shell="admin""#;
    /// Notice every admin-only page shows to a leader or an employee.
    const DENIED: &str = "No tenés permisos para esta acción.";
    /// Every `/admin` URL the console serves.
    const ADMIN_URLS: [&str; 7] = [
        "/admin",
        "/admin/usuarios",
        "/admin/roles",
        "/admin/segmentacion",
        "/admin/vacaciones",
        "/admin/turnos",
        "/admin/ajustes",
    ];

    /// The element (`<p …>…</p>`) that carries the denied notice.
    fn denied_notice(body: &str) -> Option<&str> {
        let at = body.find(DENIED)?;
        let start = body[..at].rfind("<p")?;
        let end = at + body[at..].find("</p>")? + "</p>".len();
        Some(&body[start..end])
    }

    /// Seeds one user per role; returns their emails (admin, leader,
    /// employee).
    async fn seed_roles(pool: &sqlx::PgPool) -> [&'static str; 3] {
        let users = ["admin@nexo.test", "lider@nexo.test", "colabora@nexo.test"];
        for (email, role) in users.iter().zip(["admin", "leader", "employee"]) {
            seed_user(pool, email, role).await;
        }
        users
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn admin_console_renders_its_own_shell_for_admins(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let admin = login(app.clone(), "admin@nexo.test").await;

        for path in ADMIN_URLS {
            let (status, location, body) = page_get(app.clone(), path, Some(&admin)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(location, None, "{path}");
            assert_eq!(body.matches(ADMIN_SHELL_MARKER).count(), 1, "{path}");
            assert!(!body.contains(r#"data-shell="panel""#), "{path}: one shell");
            assert!(denied_notice(&body).is_none(), "{path}: not denied");

            // Dark grouped sidebar driven by the admin navigation.
            assert_eq!(body.matches("<aside").count(), 1, "{path}");
            let aside = sidebar(&body);
            let root = open_tags(aside, "<aside")[0];
            assert!(has_class(root, "bg-sidebar-admin"), "{path}: {root}");
            assert!(!aside.contains("bg-sidebar-collab"), "{path}: {aside}");
            assert!(has_class(root, "w-sidebar"), "{path}: {root}");
            let hrefs: Vec<String> = links(aside).into_iter().map(|(href, _)| href).collect();
            assert_eq!(
                hrefs,
                [
                    "/admin/usuarios",
                    "/admin/roles",
                    "/admin/segmentacion",
                    "/admin/vacaciones",
                    "/admin/turnos",
                    "/admin/ajustes"
                ],
                "{path}: admin entries"
            );
            for (group, label) in [
                ("personas", "Usuarios"),
                ("personas", "Roles y permisos"),
                ("personas", "Segmentación"),
                ("tiempo", "Vacaciones y permisos"),
                ("tiempo", "Turnos"),
                ("organizacion", "Ajustes"),
            ] {
                let header = open_tags(aside, &format!(r#"id="nav-grupo-{group}""#));
                assert_eq!(header.len(), 1, "{path}: grouped under {group}");
                assert_eq!(attr(header[0], "aria-expanded"), Some("true"));
                assert!(
                    aside.contains(&format!(">{label}</span>")),
                    "{path}: {aside}"
                );
            }

            // Top bar: organization + "Admin" badge, one logout control.
            let bar = top_bar(&body);
            let badges = open_tags(bar, "data-admin-badge");
            assert_eq!(badges.len(), 1, "{path}: {bar}");
            let org_at = bar.find(open_tags(bar, "data-org-name")[0]).unwrap();
            let badge_at = bar.find(badges[0]).unwrap();
            assert!(org_at < badge_at, "{path}: badge next to the org name");
            assert!(bar[badge_at..].contains(">Admin</span>"), "{path}: {bar}");
            assert_eq!(body.matches(">Salir<").count(), 1, "{path}");
        }

        // Usuarios is the user list; the index links to every section.
        let (_, _, body) = page_get(app.clone(), "/admin/usuarios", Some(&admin)).await;
        assert!(body.contains(">Usuarios</h1>"), "the user list");
        let current: Vec<String> = links(sidebar(&body))
            .into_iter()
            .filter(|(_, current)| *current)
            .map(|(href, _)| href)
            .collect();
        assert_eq!(current, ["/admin/usuarios"], "current entry");
        // One pill (idle entries only carry the `hover:` variant).
        let pills = open_tags(sidebar(&body), "<a ")
            .into_iter()
            .filter(|tag| has_class(tag, "bg-sidebar-admin-active"))
            .count();
        assert_eq!(pills, 1);

        let (_, _, body) = page_get(app.clone(), "/admin", Some(&admin)).await;
        assert!(
            body.contains(">Consola de administración</h1>"),
            "landing title"
        );
        assert!(
            links(sidebar(&body)).iter().all(|(_, current)| !current),
            "no entry is current on the landing"
        );
        let main = &body[body.find("<main class=\"flex-1").expect("shell main")..];
        let hub: Vec<&str> = open_tags(main, "<a ")
            .into_iter()
            .filter(|tag| has_class(tag, "rounded-card"))
            .collect();
        assert_eq!(hub.len(), 6, "one hub card per admin section");
        assert_eq!(attr(hub[0], "href"), Some("/admin/usuarios"));
        assert_eq!(attr(hub[1], "href"), Some("/admin/roles"));
        assert_eq!(attr(hub[2], "href"), Some("/admin/segmentacion"));
        assert_eq!(attr(hub[3], "href"), Some("/admin/vacaciones"));
        assert_eq!(attr(hub[4], "href"), Some("/admin/turnos"));
        assert_eq!(attr(hub[5], "href"), Some("/admin/ajustes"));
        assert!(main.contains(">Usuarios</span>"), "hub card title");
        assert!(
            main.contains(">Vacaciones y permisos</span>"),
            "hub card title"
        );
        assert!(main.contains(">Turnos</span>"), "hub card title");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn admin_console_denies_other_roles_and_signs_in_anonymous(pool: sqlx::PgPool) {
        let [_, leader, employee] = seed_roles(&pool).await;
        let app = test_router(pool.clone());

        for path in ADMIN_URLS {
            let (status, location, body) = page_get(app.clone(), path, None).await;
            assert_eq!(status, StatusCode::FOUND, "{path} anonymous");
            assert_eq!(location.as_deref(), Some("/acceso"), "{path} anonymous");
            assert!(!body.contains(ADMIN_SHELL_MARKER), "{path} anonymous");
            assert!(!body.contains(">Salir<"), "{path}: no shell for anonymous");
        }

        for email in [leader, employee] {
            let session = login(app.clone(), email).await;
            // The notice an admin-only page (Legajos) already shows them.
            let (_, _, legajos) =
                page_get(app.clone(), "/panel/colaboradores", Some(&session)).await;
            let legajos_notice = denied_notice(&legajos).expect("Legajos denies them");
            // The sentence alone, without the name of the error around it.
            assert!(
                legajos_notice.ends_with(&format!(">{DENIED}</p>")),
                "{legajos_notice}"
            );

            for path in ADMIN_URLS {
                let (status, location, body) = page_get(app.clone(), path, Some(&session)).await;
                assert_eq!(status, StatusCode::OK, "{path} as {email}");
                assert_eq!(location, None, "{path} as {email}");
                assert_eq!(
                    denied_notice(&body),
                    Some(legajos_notice),
                    "{path} as {email}: same notice as Legajos"
                );
                // No admin chrome: the collaborator shell around the notice.
                assert!(!body.contains(ADMIN_SHELL_MARKER), "{path} as {email}");
                assert!(!body.contains("bg-sidebar-admin"), "{path} as {email}");
                assert!(!body.contains("data-admin-badge"), "{path} as {email}");
                assert!(!body.contains(">Legajos</h1>"), "{path} as {email}");
                assert!(
                    !body.contains(">Consola de administración</h1>"),
                    "{path} as {email}"
                );
                assert!(!body.contains(r#"href="/admin"#), "{path} as {email}");
                assert_eq!(body.matches(SHELL_MARKER).count(), 1, "{path} as {email}");
                assert_eq!(body.matches(">Salir<").count(), 1, "{path} as {email}");
            }
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn admin_access_is_decided_on_the_server(pool: sqlx::PgPool) {
        let [admin, leader, employee] = seed_roles(&pool).await;
        let app = test_router(pool.clone());

        let response = form_post(app.clone(), CheckAdminAccess::PATH, "", None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, r#""SignedOut""#);
        for (email, verdict) in [
            (admin, r#"{"Admin":"#),
            (leader, r#"{"Denied":"#),
            (employee, r#"{"Denied":"#),
        ] {
            let session = login(app.clone(), email).await;
            let response = form_post(app.clone(), CheckAdminAccess::PATH, "", Some(&session)).await;
            assert_eq!(response.status(), StatusCode::OK, "{email}");
            let text = body_text(response).await;
            assert!(text.starts_with(verdict), "{email}: {text}");
            assert!(text.contains(email), "{email}: {text}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn legacy_legajos_url_sends_admins_to_the_console(pool: sqlx::PgPool) {
        let [admin, leader, employee] = seed_roles(&pool).await;
        let app = test_router(pool.clone());
        let legacy = "/panel/colaboradores";

        // Anonymous: the panel guard, as before.
        let (status, location, body) = page_get(app.clone(), legacy, None).await;
        assert_eq!(status, StatusCode::FOUND);
        assert_eq!(location.as_deref(), Some("/acceso"));
        assert!(!body.contains(">Salir<"));

        // Admin: old links and bookmarks land on the console.
        let session = login(app.clone(), admin).await;
        let (status, location, body) = page_get(app.clone(), legacy, Some(&session)).await;
        assert_eq!(status, StatusCode::FOUND, "{body}");
        assert_eq!(location.as_deref(), Some("/admin/usuarios"));

        // Leader and employee: denied in the panel, as before.
        for email in [leader, employee] {
            let session = login(app.clone(), email).await;
            let (status, location, body) = page_get(app.clone(), legacy, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{email}");
            assert_eq!(location, None, "{email}");
            assert!(denied_notice(&body).is_some(), "{email}: denied");
            assert_eq!(body.matches(SHELL_MARKER).count(), 1, "{email}");
            assert!(!body.contains(ADMIN_SHELL_MARKER), "{email}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn shell_switcher_is_shown_to_admins_only(pool: sqlx::PgPool) {
        let [admin, leader, employee] = seed_roles(&pool).await;
        let app = test_router(pool.clone());

        let session = login(app.clone(), admin).await;
        for (path, target, label) in [
            ("/panel/noticias", "/admin", ">Consola admin<"),
            ("/admin", "/panel", ">Ir a la app<"),
            ("/admin/usuarios", "/panel", ">Ir a la app<"),
        ] {
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            let bar = top_bar(&body);
            let switches = open_tags(bar, "data-shell-switch");
            assert_eq!(switches.len(), 1, "{path}: {bar}");
            assert!(switches[0].starts_with("<a "), "{}", switches[0]);
            assert_eq!(attr(switches[0], "href"), Some(target), "{path}");
            let at = bar.find(switches[0]).unwrap();
            assert!(bar[at..].contains(label), "{path}: {label}");
            assert_eq!(body.matches("data-shell-switch").count(), 1, "{path}");
        }

        for email in [leader, employee] {
            let session = login(app.clone(), email).await;
            let (status, _, body) = page_get(app.clone(), "/panel/noticias", Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{email}");
            assert!(!body.contains("data-shell-switch"), "{email}");
            assert!(!body.contains(r#"href="/admin"#), "{email}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn logout_works_without_hydration_in_both_shells(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());

        for path in ["/panel/noticias", "/admin", "/admin/usuarios"] {
            let session = login(app.clone(), "admin@nexo.test").await;
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");

            // The form is plain server HTML inside the native disclosure:
            // opening it and submitting it needs no script.
            let menu = element(top_bar(&body), "details");
            assert!(menu.contains("<summary"), "{path}: {menu}");
            assert!(!menu.contains(" hidden"), "{path}: {menu}");
            let form = element(menu, "form");
            let form_tag = open_tags(form, "<form")[0];
            assert_eq!(attr(form_tag, "action"), Some(Logout::PATH), "{path}");
            assert_eq!(attr(form_tag, "method"), Some("post"), "{path}");
            let submit = open_tags(form, "<button")[0];
            assert_eq!(attr(submit, "type"), Some("submit"), "{path}");
            assert!(!submit.contains("disabled"), "{path}: {submit}");
            assert!(form.contains(">Salir<"), "{path}: {form}");

            // Submitted the way a browser without JS does.
            let mut request = form_request(Logout::PATH, "", Some(&session));
            request.headers_mut().insert(
                axum::http::header::ACCEPT,
                axum::http::HeaderValue::from_static("text/html,application/xhtml+xml"),
            );
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::FOUND, "{path}");
            assert_eq!(
                response.headers().get(LOCATION).unwrap(),
                "/acceso",
                "{path}"
            );
            assert_eq!(session_count(&pool).await, 0, "{path}: session deleted");
        }
    }

    // -----------------------------------------------------------------------
    // Full page loads on the production runtime
    // -----------------------------------------------------------------------

    /// Pages whose full load renders a shell (and so the mobile-nav drawer).
    const STREAMED_PAGES: [&str; 9] = [
        "/panel",
        "/panel/noticias",
        "/panel/vacaciones",
        "/panel/muro",
        "/panel/muro/programadas",
        "/panel/componentes",
        "/admin",
        "/admin/usuarios",
        "/admin/segmentacion",
    ];

    /// Decodes a raw HTTP/1.1 response read until the server closed the
    /// connection: `(status line, body)`, or why it is incomplete (a
    /// chunked body without its terminating zero-size chunk is truncated).
    fn decode_http(raw: &[u8]) -> Result<(String, String), String> {
        let text = String::from_utf8_lossy(raw);
        let (head, mut rest) = text
            .split_once("\r\n\r\n")
            .ok_or_else(|| format!("no header end in {} bytes", raw.len()))?;
        let status = head.lines().next().unwrap_or_default().to_string();
        if !head
            .to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
        {
            return Ok((status, rest.to_string()));
        }
        let mut body = String::new();
        loop {
            let (size, after) = rest
                .split_once("\r\n")
                .ok_or_else(|| format!("{status}: truncated before a chunk size"))?;
            let size = usize::from_str_radix(size.trim(), 16)
                .map_err(|_| format!("{status}: bad chunk size {size:?}"))?;
            if size == 0 {
                return Ok((status, body));
            }
            if after.len() < size + 2 {
                return Err(format!("{status}: truncated inside a chunk"));
            }
            body.push_str(&after[..size]);
            rest = &after[size + 2..];
        }
    }

    /// GETs `path` over a real TCP connection, the way a browser reloads a
    /// page, and returns the whole raw response.
    async fn tcp_get(addr: SocketAddr, path: &str, session: &str) -> Result<Vec<u8>, String> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr)
            .await
            .map_err(|e| e.to_string())?;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: text/html\r\n\
             Cookie: nexo_session={session}\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        tokio::time::timeout(Duration::from_secs(60), stream.read_to_end(&mut raw))
            .await
            .map_err(|_| "timed out".to_string())?
            .map_err(|e| format!("read failed after {} bytes: {e}", raw.len()))?;
        Ok(raw)
    }

    /// Runs one stage of a test's scaffolding under its own deadline,
    /// recording it in `current` first: a stall fails naming the stage
    /// instead of hanging the suite.
    async fn stage<T>(
        current: &Mutex<&'static str>,
        name: &'static str,
        deadline: Duration,
        work: impl std::future::Future<Output = T>,
    ) -> Result<T, String> {
        *current.lock().unwrap() = name;
        tokio::time::timeout(deadline, work)
            .await
            .map_err(|_| format!("{name} did not finish within {deadline:?}"))
    }

    /// Production serves on tokio's multi-thread runtime, where a streamed
    /// response can finish on another worker than the one that rendered it.
    /// A browser-only value allocated during the server render (a
    /// `SendWrapper`, e.g. `StoredValue::new_local`) then panics when its
    /// owner is cleaned up there, and the browser gets a truncated page.
    /// Every concurrent full load must come back complete: status 200, the
    /// chunked body closed by its zero-size chunk, and the document closed
    /// (`</html>`; the streamed resource scripts may follow it).
    #[sqlx::test(migrations = "./migrations")]
    async fn full_page_loads_complete_on_the_multi_thread_runtime(
        pool_options: sqlx::postgres::PgPoolOptions,
        connect_options: sqlx::postgres::PgConnectOptions,
    ) {
        const ROUNDS: usize = 10;
        // Every stage has its own deadline, all of them together well under
        // the outer one, so a stall fails naming its stage (CI once hung
        // here for 6 hours without a trace).
        const SETUP: Duration = Duration::from_secs(30);
        const REQUESTS: Duration = Duration::from_secs(90);
        const SHUTDOWN: Duration = Duration::from_secs(10);
        const OVERALL: Duration = Duration::from_secs(240);
        let current = Arc::new(Mutex::new("runtime build"));
        let (report, outcome) = std::sync::mpsc::channel();
        std::thread::spawn({
            let current = Arc::clone(&current);
            move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(4)
                    .enable_all()
                    .build()
                    .unwrap();
                let result = runtime.block_on(async {
                    let current = &*current;
                    let pool = stage(
                        current,
                        "pool connect",
                        SETUP,
                        pool_options.connect_with(connect_options),
                    )
                    .await?
                    .unwrap();
                    stage(
                        current,
                        "seed",
                        SETUP,
                        seed_user(&pool, "admin@nexo.test", "admin"),
                    )
                    .await?;
                    let app = test_router(pool);
                    let session = stage(
                        current,
                        "login",
                        SETUP,
                        login(app.clone(), "admin@nexo.test"),
                    )
                    .await?;
                    let listener = stage(
                        current,
                        "bind",
                        SETUP,
                        tokio::net::TcpListener::bind("127.0.0.1:0"),
                    )
                    .await?
                    .unwrap();
                    let addr = listener.local_addr().unwrap();
                    tokio::spawn(async move {
                        axum::serve(
                            listener,
                            app.into_make_service_with_connect_info::<SocketAddr>(),
                        )
                        .await
                        .unwrap();
                    });

                    let mut requests: Vec<_> = (0..ROUNDS)
                        .flat_map(|_| STREAMED_PAGES)
                        .map(|path| {
                            let session = session.clone();
                            let request = tokio::spawn(async move {
                                let outcome = tcp_get(addr, path, &session)
                                    .await
                                    .and_then(|raw| decode_http(&raw))
                                    .and_then(|(status, body)| {
                                        if !status.starts_with("HTTP/1.1 200") {
                                            Err(status)
                                        } else if !body.contains("</html>") {
                                            Err(format!(
                                                "body of {} bytes without </html>",
                                                body.len()
                                            ))
                                        } else {
                                            Ok(())
                                        }
                                    });
                                outcome.err().map(|why| format!("{path}: {why}"))
                            });
                            (path, request)
                        })
                        .collect();
                    let joined = stage(current, "join of the request tasks", REQUESTS, async {
                        let mut failures = Vec::new();
                        for (_, request) in &mut requests {
                            failures.extend(request.await.unwrap());
                        }
                        failures
                    })
                    .await;
                    joined.map_err(|stall| {
                        let pending: Vec<_> = requests
                            .iter()
                            .filter(|(_, request)| !request.is_finished())
                            .map(|(path, _)| *path)
                            .collect();
                        for (_, request) in &requests {
                            request.abort();
                        }
                        format!("{stall}; {} still pending: {pending:?}", pending.len())
                    })
                });
                // A worker stuck in synchronous code must not block the
                // drop of the runtime.
                *current.lock().unwrap() = "runtime shutdown";
                let started = Instant::now();
                runtime.shutdown_timeout(SHUTDOWN);
                let result = if started.elapsed() < SHUTDOWN {
                    result
                } else {
                    let stuck =
                        format!("runtime shutdown: a worker was still busy after {SHUTDOWN:?}");
                    Err(match result {
                        Err(stall) => format!("{stall}; then {stuck}"),
                        Ok(_) => stuck,
                    })
                };
                // The receiver is gone only if the outer deadline expired.
                let _ = report.send(result);
            }
        });
        let failures = match outcome.recv_timeout(OVERALL) {
            Ok(result) => result.unwrap_or_else(|stall| panic!("stalled: {stall}")),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!(
                "the multi-thread runtime thread did not report within {OVERALL:?}; \
                 last stage: {}",
                current.lock().unwrap()
            ),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => panic!(
                "the multi-thread runtime thread panicked during: {}",
                current.lock().unwrap()
            ),
        };

        assert!(
            failures.is_empty(),
            "{} of {} full page loads failed: {failures:#?}",
            failures.len(),
            ROUNDS * STREAMED_PAGES.len()
        );
    }

    /// Building a router must not stall page renders already being served by
    /// another router in the same process. Leptos generates the route list
    /// by rendering the app with resource loading suppressed through a
    /// process-wide flag; a page rendered while that flag is up gets
    /// resources that never load, so its blocking session guard never
    /// resolves and the request hangs (the suite hung on page-render tests
    /// whenever one test built its router while another rendered a page).
    /// Here routers are built in a tight loop on another thread while pages
    /// render: every render must still finish.
    #[sqlx::test(migrations = "./migrations")]
    async fn page_renders_complete_while_other_routers_are_built(pool: sqlx::PgPool) {
        use std::sync::atomic::{AtomicBool, Ordering};
        const ROUNDS: usize = 3;

        seed_user(&pool, "admin@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let session = login(app.clone(), "admin@nexo.test").await;

        let building = Arc::new(AtomicBool::new(true));
        let builder = {
            let building = Arc::clone(&building);
            let pool = pool.clone();
            std::thread::spawn(move || {
                let mut built = 0_usize;
                while building.load(Ordering::Relaxed) {
                    drop(test_router(pool.clone()));
                    built += 1;
                }
                built
            })
        };

        // Failures are collected (not asserted in the loop) so the builder
        // thread is always stopped.
        let mut failures = Vec::new();
        for path in (0..ROUNDS).flat_map(|_| PANEL_URLS) {
            let render = page_get(app.clone(), path, Some(&session));
            match tokio::time::timeout(Duration::from_secs(10), render).await {
                Ok((StatusCode::OK, _, body)) if body.contains(">Salir<") => {}
                Ok((status, _, _)) => failures.push(format!("{path}: {status} without the shell")),
                Err(_) => failures.push(format!("{path}: never finished")),
            }
        }
        building.store(false, Ordering::Relaxed);
        let built = builder.join().expect("the router-building thread");

        assert!(built > 0, "no router was built during the renders");
        assert_eq!(
            failures,
            Vec::<String>::new(),
            "page renders while {built} routers were built"
        );
    }

    // -----------------------------------------------------------------------
    // Hydration: what the browser builds from the server HTML must be what
    // the client expects.
    // -----------------------------------------------------------------------

    /// Every page of both shells an admin can open.
    fn every_shell_page() -> impl Iterator<Item = &'static str> {
        PANEL_URLS
            .into_iter()
            .chain(["/panel/componentes"])
            .chain(ADMIN_URLS)
    }

    /// ASCII markers seeded by [`seed_page_data`], one per data source.
    const POST_MARKER: &str = "muro-hidratacion";
    const NEWS_MARKER: &str = "noticia-hidratacion";
    const LEAVE_MARKER: &str = "vacaciones-hidratacion";
    const POSITION_MARKER: &str = "puesto-hidratacion";

    /// Signs in an admin with a legajo and gives every list page something
    /// to render (a wall post, a news item, a pending leave request, the
    /// legajo itself); returns the admin session.
    async fn seed_page_data(pool: &sqlx::PgPool, app: axum::Router) -> String {
        seed_user(pool, "admin@nexo.test", "admin").await;
        let admin = login(app.clone(), "admin@nexo.test").await;
        let legajo = save_employee_body("", "admin@nexo.test", POSITION_MARKER);
        let writes = [
            (SaveEmployee::PATH, legajo),
            (
                crate::comms::CreatePost::PATH,
                form_body(&[("kind", "post"), ("body", POST_MARKER)]),
            ),
            (
                crate::comms::CreatePost::PATH,
                form_body(&[("kind", "news"), ("title", NEWS_MARKER), ("body", "Cuerpo")]),
            ),
            (
                crate::leaves::CreateLeaveRequest::PATH,
                form_body(&[
                    ("input[leave_type_code]", "enfermedad"),
                    ("input[start_date]", "2030-03-04"),
                    ("input[end_date]", "2030-03-05"),
                    ("input[reason]", LEAVE_MARKER),
                ]),
            ),
        ];
        for (index, (path, body)) in writes.into_iter().enumerate() {
            let response = form_post(app.clone(), path, &body, Some(&admin)).await;
            let status = response.status();
            assert_eq!(
                status,
                StatusCode::OK,
                "{path}: {}",
                body_text(response).await
            );
            if index == 0 {
                // Posts and leave requests need the legajo linked.
                sqlx::query(
                    "UPDATE users SET employee_id = \
                     (SELECT id FROM employees WHERE email = 'admin@nexo.test')",
                )
                .execute(pool)
                .await
                .expect("linking the admin to the legajo");
            }
        }
        admin
    }

    /// JSON payloads the server streamed for the client's resources
    /// (`__RESOLVED_RESOURCES[n] = "…";`), still string-escaped.
    fn resolved_resources(body: &str) -> Vec<&str> {
        body.split("__RESOLVED_RESOURCES[")
            .skip(1)
            .filter_map(|rest| rest.split_once("] = \""))
            .map(|(_, value)| {
                let end = ["\";__", "\";</script>"]
                    .iter()
                    .filter_map(|close| value.find(close))
                    .min()
                    .unwrap_or(value.len());
                &value[..end]
            })
            .collect()
    }

    /// Suspense boundaries of the page (Leptos' `<!--s-…-o-->` markers).
    fn suspense_boundaries(body: &str) -> usize {
        body.split("<!--s-")
            .skip(1)
            .filter(|rest| {
                rest.split("-->")
                    .next()
                    .is_some_and(|marker| marker.ends_with("-o"))
            })
            .count()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn shell_pages_render_html_the_browser_keeps(pool: sqlx::PgPool) {
        let app = test_router(pool.clone());
        let admin = seed_page_data(&pool, app.clone()).await;

        for path in every_shell_page() {
            let (status, _, body) = page_get(app.clone(), path, Some(&admin)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(
                nesting_violations(&body),
                Vec::<String>::new(),
                "{path}: the browser would rewrite this markup"
            );
        }
    }

    /// The client hydrates a Suspense with the data the server streamed for
    /// its resources. Data fetched any other way (a server function awaited
    /// straight inside `Suspend`) is not in the page: the client starts the
    /// request again, hydrates the boundary as still pending (an empty
    /// marker) and finds the server-rendered content instead, which panics
    /// ("tachys hydration.rs:195 unreachable").
    #[sqlx::test(migrations = "./migrations")]
    async fn suspense_pages_stream_their_data_for_hydration(pool: sqlx::PgPool) {
        let app = test_router(pool.clone());
        let admin = seed_page_data(&pool, app.clone()).await;

        let mut failures = Vec::new();
        for path in every_shell_page() {
            let (status, _, body) = page_get(app.clone(), path, Some(&admin)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            // One resource is the shell's session guard; every boundary
            // needs at least one more.
            let boundaries = suspense_boundaries(&body);
            let resources = resolved_resources(&body).len();
            if resources <= boundaries {
                failures.push(format!(
                    "{path}: {boundaries} Suspense boundaries, {resources} resources \
                     (including the session guard's)"
                ));
            }
        }

        // (page, what it renders, how its resource streams it). The user
        // list shows no puesto: it renders the legajo's hire date, which
        // streams as the date itself.
        for (path, marker, streamed) in [
            ("/panel", POST_MARKER, POST_MARKER),
            ("/panel/muro", POST_MARKER, POST_MARKER),
            ("/panel/noticias", NEWS_MARKER, NEWS_MARKER),
            ("/panel/vacaciones", LEAVE_MARKER, LEAVE_MARKER),
            ("/panel/aprobaciones", LEAVE_MARKER, LEAVE_MARKER),
            ("/admin/usuarios", "01/01/2025", "2025-01-01"),
        ] {
            let (_, _, body) = page_get(app.clone(), path, Some(&admin)).await;
            assert!(
                body.contains(&format!(">{marker}<")),
                "{path}: renders {marker}"
            );
            if !resolved_resources(&body)
                .iter()
                .any(|data| data.contains(streamed))
            {
                failures.push(format!("{path}: {marker} rendered but not streamed"));
            }
        }
        assert_eq!(
            failures,
            Vec::<String>::new(),
            "data the client cannot hydrate"
        );
    }

    // --- S11: no access with an inactive legajo ---------------------------

    const ACCOUNT_DEACTIVATED: &str = "Tu cuenta está desactivada. Hablá con Recursos Humanos.";

    /// Inserts a legajo of `tenant_id` and a user linked to it (shared test
    /// password); returns the legajo id.
    async fn seed_linked_user(
        pool: &sqlx::PgPool,
        tenant_id: Uuid,
        email: &str,
        role: &str,
    ) -> Uuid {
        let (employee_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO employees \
                 (tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, 'Test', 'Prueba', $2, 'Cargo', '2024-01-02') RETURNING id",
        )
        .bind(tenant_id)
        .bind(email)
        .fetch_one(pool)
        .await
        .expect("seeding the legajo");
        seed_user_in(pool, tenant_id, email, role).await;
        sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
            .bind(employee_id)
            .bind(email)
            .execute(pool)
            .await
            .expect("linking the legajo");
        employee_id
    }

    /// Sets a legajo's status straight in the DB (no session side effects).
    async fn set_legajo_status(pool: &sqlx::PgPool, employee_id: Uuid, status: &str) {
        sqlx::query("UPDATE employees SET status = $1 WHERE id = $2")
            .bind(status)
            .bind(employee_id)
            .execute(pool)
            .await
            .unwrap();
    }

    /// Session rows of the account `email`.
    async fn sessions_of(pool: &sqlx::PgPool, email: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.email = $1",
        )
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_inactive_legajo_cannot_sign_in_and_never_leaks_it(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        seed_linked_user(&pool, DEMO_ORG_ID, "activa@nexo.test", "employee").await;
        let baja = seed_linked_user(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee").await;
        set_legajo_status(&pool, baja, "inactive").await;
        let app = test_router(pool.clone());

        // Right password: no session, the deactivated message.
        let response = login_attempt(app.clone(), "baja@nexo.test", PASSWORD).await;
        let body = assert_login_rejected(response, ACCOUNT_DEACTIVATED).await;
        assert!(!body.contains(INVALID_CREDENTIALS), "{body}");
        assert_eq!(session_count(&pool).await, 0, "no session is opened");

        // Wrong password: exactly an ordinary wrong password (status and
        // body), which is exactly an unknown email.
        let response = login_attempt(app.clone(), "baja@nexo.test", "incorrecta").await;
        let (status, inactive_wrong) = (response.status(), body_text(response).await);
        let response = login_attempt(app.clone(), "activa@nexo.test", "incorrecta").await;
        assert_eq!(response.status(), status, "same status");
        let active_wrong = assert_login_rejected(response, INVALID_CREDENTIALS).await;
        let response = login_attempt(app.clone(), "nadie@nexo.test", "incorrecta").await;
        let unknown = assert_login_rejected(response, INVALID_CREDENTIALS).await;
        assert_eq!(
            inactive_wrong, active_wrong,
            "same body as any wrong password"
        );
        assert_eq!(inactive_wrong, unknown, "same body as an unknown email");
        assert_eq!(session_count(&pool).await, 0);

        // No legajo (an HR admin) and an active legajo sign in as before.
        login(app.clone(), "admin@nexo.test").await;
        login(app.clone(), "activa@nexo.test").await;
        assert_eq!(sessions_of(&pool, "baja@nexo.test").await, 0);

        // Reactivating the legajo gives the access back (a fresh login).
        set_legajo_status(&pool, baja, "active").await;
        let token = login(app.clone(), "baja@nexo.test").await;
        let response = form_post(app.clone(), CurrentUser::PATH, "", Some(&token)).await;
        let text = body_text(response).await;
        assert!(text.contains("\"email\":\"baja@nexo.test\""), "{text}");
    }

    /// A session of `email` behaves as signed out: a page redirects to the
    /// sign-in page, `current_user` is `null`, a guarded call asks to sign in.
    async fn assert_signed_out(app: axum::Router, token: &str, who: &str) {
        let (status, location, body) = page_get(app.clone(), "/panel", Some(token)).await;
        assert_eq!(status, StatusCode::FOUND, "{who}: page");
        assert_eq!(location.as_deref(), Some("/acceso"), "{who}: page");
        assert!(!body.contains(">Salir<"), "{who}: no shell");
        let response = form_post(app.clone(), CurrentUser::PATH, "", Some(token)).await;
        assert_eq!(body_text(response).await, "null", "{who}: current_user");
        let response = form_post(
            app,
            SaveEmployee::PATH,
            &save_employee_body("", "x@nexo.test", "Cargo"),
            Some(token),
        )
        .await;
        let text = body_text(response).await;
        assert!(text.contains("Necesitás iniciar sesión."), "{who}: {text}");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deactivating_a_legajo_ends_its_open_sessions(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        let colabora = seed_linked_user(&pool, DEMO_ORG_ID, "colabora@nexo.test", "employee").await;
        let org_b = seed_org(&pool, "empresa-b").await;
        seed_linked_user(&pool, org_b, "colabora@empresa-b.test", "employee").await;
        let app = test_router(pool.clone());
        let admin = login(app.clone(), "admin@nexo.test").await;
        let first = login(app.clone(), "colabora@nexo.test").await;
        let second = login(app.clone(), "colabora@nexo.test").await;
        let other = login(app.clone(), "colabora@empresa-b.test").await;
        let (status, _, _) = page_get(app.clone(), "/panel", Some(&first)).await;
        assert_eq!(status, StatusCode::OK, "valid while active");

        let response = form_post(
            app.clone(),
            DeactivateEmployee::PATH,
            &form_body(&[("id", colabora.to_string().as_str())]),
            Some(&admin),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "deactivating succeeds");

        // The deactivation deleted exactly that account's sessions.
        assert_eq!(sessions_of(&pool, "colabora@nexo.test").await, 0);
        assert_eq!(sessions_of(&pool, "admin@nexo.test").await, 1);
        assert_eq!(sessions_of(&pool, "colabora@empresa-b.test").await, 1);
        for token in [&first, &second] {
            assert_signed_out(app.clone(), token, "colabora").await;
        }
        // The admin (no legajo) and the other tenant keep working.
        for (token, email) in [
            (&admin, "admin@nexo.test"),
            (&other, "colabora@empresa-b.test"),
        ] {
            let (status, _, _) = page_get(app.clone(), "/panel", Some(token)).await;
            assert_eq!(status, StatusCode::OK, "{email}");
            let response = form_post(app.clone(), CurrentUser::PATH, "", Some(token)).await;
            let text = body_text(response).await;
            assert!(text.contains(&format!("\"email\":\"{email}\"")), "{text}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_session_whose_legajo_is_inactive_is_signed_out(pool: sqlx::PgPool) {
        // Status changed outside the deactivation (rows not deleted): the
        // session lookup itself refuses the inactive legajo.
        let legajo = seed_linked_user(&pool, DEMO_ORG_ID, "colabora@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        let token = login(app.clone(), "colabora@nexo.test").await;
        set_legajo_status(&pool, legajo, "inactive").await;
        assert_eq!(sessions_of(&pool, "colabora@nexo.test").await, 1);
        assert_signed_out(app.clone(), &token, "inactive").await;

        // Reactivated: a fresh login works (the old session too, since its
        // row was never deleted).
        set_legajo_status(&pool, legajo, "active").await;
        let fresh = login(app.clone(), "colabora@nexo.test").await;
        let (status, _, _) = page_get(app.clone(), "/panel", Some(&fresh)).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_deactivated_sign_in_counts_as_a_failed_attempt(pool: sqlx::PgPool) {
        let baja = seed_linked_user(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee").await;
        set_legajo_status(&pool, baja, "inactive").await;
        seed_user(&pool, "activa@nexo.test", "employee").await;
        let app = test_router_with(pool.clone(), fast_backoff_limiter());

        // An active account's right password refunds its attempt: never
        // delayed. A deactivated account's right password is not refunded:
        // past the 5 free attempts the next one waits.
        for _ in 0..6 {
            login(app.clone(), "activa@nexo.test").await;
        }
        for _ in 0..5 {
            let response = login_attempt(app.clone(), "baja@nexo.test", PASSWORD).await;
            assert_login_rejected(response, ACCOUNT_DEACTIVATED).await;
        }
        let started = Instant::now();
        let response = login_attempt(app.clone(), "baja@nexo.test", PASSWORD).await;
        assert_login_rejected(response, ACCOUNT_DEACTIVATED).await;
        assert!(started.elapsed() >= Duration::from_millis(50));
        assert_eq!(sessions_of(&pool, "baja@nexo.test").await, 0);
    }

    // --- R1-001: nobody locks the company out of administration ----------

    const OWN_LEGAJO: &str =
        "No podés desactivar tu propio legajo. Pedile a otra persona de Recursos Humanos que lo haga.";
    const LAST_ADMIN: &str =
        "No se puede desactivar: es la única cuenta de administración activa de la empresa.";

    /// Posts `endpoint` (deactivation or its confirmation count) for legajo
    /// `id` as `token`: the status and the body.
    async fn about_legajo(
        app: axum::Router,
        endpoint: &str,
        id: Uuid,
        token: &str,
    ) -> (StatusCode, String) {
        let body = form_body(&[("id", id.to_string().as_str())]);
        let response = form_post(app, endpoint, &body, Some(token)).await;
        (response.status(), body_text(response).await)
    }

    async fn legajo_status(pool: &sqlx::PgPool, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM employees WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// Asserts both the confirmation count and the deactivation of `id` as
    /// `token` are refused with `reason`.
    async fn assert_refused(app: axum::Router, id: Uuid, token: &str, reason: &str) {
        for endpoint in [FutureLeaveToCancel::PATH, DeactivateEmployee::PATH] {
            let (status, text) = about_legajo(app.clone(), endpoint, id, token).await;
            assert_eq!(
                status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{endpoint}: {text}"
            );
            assert!(text.contains(reason), "{endpoint}: {text}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_admin_cannot_deactivate_their_own_legajo(pool: sqlx::PgPool) {
        let own = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
        // Another admin able to sign in: only the own-legajo rule applies.
        seed_user(&pool, "rrhh@nexo.test", "admin").await;
        // A leave request that has not started (relative to the date, never
        // to the year or the time of day).
        let leave: Uuid = sqlx::query_scalar(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             SELECT $1, $2, id, CURRENT_DATE + 60, CURRENT_DATE + 62, 'approved' \
             FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones' RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(own)
        .fetch_one(&pool)
        .await
        .unwrap();
        let app = test_router(pool.clone());
        let token = login(app.clone(), "admin@nexo.test").await;
        let leave_row = |pool: sqlx::PgPool| async move {
            sqlx::query_scalar::<_, String>(
                "SELECT row_to_json(lr)::text FROM leave_requests lr WHERE id = $1",
            )
            .bind(leave)
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let before = leave_row(pool.clone()).await;

        assert_refused(app.clone(), own, &token, OWN_LEGAJO).await;

        // Nothing written: still active, the leave and the session intact.
        assert_eq!(legajo_status(&pool, own).await, "active");
        assert_eq!(leave_row(pool.clone()).await, before);
        assert_eq!(sessions_of(&pool, "admin@nexo.test").await, 1);
        let (status, _, _) = page_get(app.clone(), "/panel", Some(&token)).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_last_admin_able_to_sign_in_cannot_be_deactivated(pool: sqlx::PgPool) {
        let a = seed_linked_user(&pool, DEMO_ORG_ID, "a@nexo.test", "admin").await;
        let b = seed_linked_user(&pool, DEMO_ORG_ID, "b@nexo.test", "admin").await;
        // Another company's admin (no legajo) never counts for this one.
        let org_b = seed_org(&pool, "empresa-b").await;
        seed_user_in(&pool, org_b, "admin@empresa-b.test", "admin").await;
        let app = test_router(pool.clone());
        let token_a = login(app.clone(), "a@nexo.test").await;

        // A deactivates B: allowed, B's legajo inactive.
        let (status, text) =
            about_legajo(app.clone(), FutureLeaveToCancel::PATH, b, &token_a).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let (status, text) = about_legajo(app.clone(), DeactivateEmployee::PATH, b, &token_a).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(legajo_status(&pool, b).await, "inactive");

        // Now A is the only admin able to sign in: A cannot deactivate A.
        assert_refused(app.clone(), a, &token_a, OWN_LEGAJO).await;
        assert_eq!(legajo_status(&pool, a).await, "active");
        assert_eq!(sessions_of(&pool, "a@nexo.test").await, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_admin_without_legajo_counts_as_able_to_sign_in(pool: sqlx::PgPool) {
        let a = seed_linked_user(&pool, DEMO_ORG_ID, "a@nexo.test", "admin").await;
        seed_user(&pool, "rrhh@nexo.test", "admin").await;
        let app = test_router(pool.clone());
        let token_a = login(app.clone(), "a@nexo.test").await;
        let token = login(app.clone(), "rrhh@nexo.test").await;

        // The last admin with a legajo, deactivated by the one without.
        let (status, text) = about_legajo(app.clone(), DeactivateEmployee::PATH, a, &token).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(legajo_status(&pool, a).await, "inactive");
        assert_eq!(sessions_of(&pool, "a@nexo.test").await, 0);
        assert_signed_out(app.clone(), &token_a, "a").await;
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn two_admins_deactivating_each_other_leave_one_admin(pool: sqlx::PgPool) {
        // Several rounds, one company each, to give the race a chance.
        for round in 0..6 {
            let org = seed_org(&pool, &format!("ronda-{round}")).await;
            let a_email = format!("a{round}@nexo.test");
            let b_email = format!("b{round}@nexo.test");
            let a = seed_linked_user(&pool, org, &a_email, "admin").await;
            let b = seed_linked_user(&pool, org, &b_email, "admin").await;
            let app = test_router(pool.clone());
            let token_a = login(app.clone(), &a_email).await;
            let token_b = login(app.clone(), &b_email).await;

            let (first, second) = tokio::join!(
                about_legajo(app.clone(), DeactivateEmployee::PATH, b, &token_a),
                about_legajo(app.clone(), DeactivateEmployee::PATH, a, &token_b),
            );
            let succeeded = [&first, &second]
                .iter()
                .filter(|(status, _)| *status == StatusCode::OK)
                .count();
            assert_eq!(succeeded, 1, "round {round}: {first:?} {second:?}");
            // The other one was refused, or found its own session gone.
            let (_, refused) = [&first, &second]
                .into_iter()
                .find(|(status, _)| *status != StatusCode::OK)
                .unwrap();
            assert!(
                refused.contains(LAST_ADMIN) || refused.contains("Necesitás iniciar sesión."),
                "round {round}: {refused}"
            );
            let active = [legajo_status(&pool, a).await, legajo_status(&pool, b).await]
                .iter()
                .filter(|status| *status == "active")
                .count();
            assert_eq!(active, 1, "round {round}: one admin remains");
        }
    }
    // --- S11: a deactivated legajo can be reactivated ----------------------

    /// S11: reactivating a legajo gives the person their access back; the
    /// sessions and the leave the deactivation took stay as they were.
    #[sqlx::test(migrations = "./migrations")]
    async fn a_reactivated_legajo_signs_in_again_and_restores_nothing(pool: sqlx::PgPool) {
        seed_user(&pool, "admin@nexo.test", "admin").await;
        seed_linked_user(&pool, DEMO_ORG_ID, "bruno@nexo.test", "employee").await;
        let rita = seed_linked_user(&pool, DEMO_ORG_ID, "rita@nexo.test", "employee").await;
        let org_b = seed_org(&pool, "empresa-b").await;
        seed_user_in(&pool, org_b, "admin@empresa-b.test", "admin").await;
        // A leave request that has not started: the deactivation cancels it.
        let leave: Uuid = sqlx::query_scalar(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             SELECT $1, $2, id, CURRENT_DATE + 60, CURRENT_DATE + 62, 'approved' \
             FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones' RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(rita)
        .fetch_one(&pool)
        .await
        .unwrap();
        let app = test_router(pool.clone());
        let admin = login(app.clone(), "admin@nexo.test").await;
        let rita_session = login(app.clone(), "rita@nexo.test").await;

        // Deactivated: her open session stops working at once.
        let (status, text) =
            about_legajo(app.clone(), DeactivateEmployee::PATH, rita, &admin).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(legajo_status(&pool, rita).await, "inactive");
        assert_signed_out(app.clone(), &rita_session, "rita").await;

        // The admin reactivates her: she signs in again, and the cookie she
        // had before the deactivation stays dead.
        let (status, text) =
            about_legajo(app.clone(), ReactivateEmployee::PATH, rita, &admin).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(legajo_status(&pool, rita).await, "active");
        let fresh = login(app.clone(), "rita@nexo.test").await;
        let (status, _, _) = page_get(app.clone(), "/panel", Some(&fresh)).await;
        assert_eq!(status, StatusCode::OK, "rita signs in again");
        assert_signed_out(app.clone(), &rita_session, "rita's old cookie").await;
        // Nothing the deactivation removed comes back.
        let leave_status: String =
            sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
                .bind(leave)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(leave_status, "cancelled");

        // Only an admin of the company reactivates: an employee and another
        // company's admin are refused, and nothing changes.
        let (status, text) =
            about_legajo(app.clone(), DeactivateEmployee::PATH, rita, &admin).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let bruno = login(app.clone(), "bruno@nexo.test").await;
        let (status, text) =
            about_legajo(app.clone(), ReactivateEmployee::PATH, rita, &bruno).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{text}");
        assert!(
            text.contains("No tenés permisos para esta acción."),
            "{text}"
        );
        assert_eq!(legajo_status(&pool, rita).await, "inactive");
        let foreign = login(app.clone(), "admin@empresa-b.test").await;
        let (status, text) =
            about_legajo(app.clone(), ReactivateEmployee::PATH, rita, &foreign).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{text}");
        let (_, missing) = about_legajo(
            app.clone(),
            ReactivateEmployee::PATH,
            Uuid::new_v4(),
            &admin,
        )
        .await;
        assert_eq!(text, missing, "another company's id is an unknown one");
        assert_eq!(legajo_status(&pool, rita).await, "inactive");

        // The admin of the company still can.
        let (status, text) =
            about_legajo(app.clone(), ReactivateEmployee::PATH, rita, &admin).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(legajo_status(&pool, rita).await, "active");
    }
}

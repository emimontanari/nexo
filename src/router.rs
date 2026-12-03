//! Axum router assembly, shared by `main` and the HTTP-boundary tests.
//!
//! The router construction lives here (not inline in `main`) so the
//! integration tests below can drive the real server-function boundary —
//! Axum routing, form decoding, session cookies and role guards — with
//! `tower::ServiceExt::oneshot`, without spawning the server.

use leptos::prelude::*;
use leptos_axum::{generate_route_list, LeptosRoutes};

use crate::app::{shell, App};

/// Builds the application router: the Leptos routes and server-function
/// endpoints (each request providing the shared `PgPool` in context), plus
/// the static-file fallback.
pub fn build_router(pool: sqlx::PgPool, leptos_options: LeptosOptions) -> axum::Router {
    // Generate the list of routes in the Leptos App.
    let routes = generate_route_list(App);

    axum::Router::new()
        .leptos_routes_with_context(
            &leptos_options,
            routes,
            {
                let pool = pool.clone();
                move || provide_context::<sqlx::PgPool>(pool.clone())
            },
            {
                let leptos_options = leptos_options.clone();
                move || shell(leptos_options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler(shell))
        .with_state(leptos_options)
}

// ---------------------------------------------------------------------------
// Tests: the role guards and the employee write contract, executed through
// the real server-function boundary (Axum router + form encoding).
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::build_router;
    use crate::auth::ssr::hash_password;
    use crate::auth::{CurrentUser, Login};
    use crate::employees::{DeactivateEmployee, SaveEmployee};
    use crate::tenant::DEMO_ORG_ID;
    use axum::body::{to_bytes, Body};
    use axum::http::{
        header::{CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE},
        Request, StatusCode,
    };
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use leptos::server_fn::ServerFn;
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
        let mut builder = Request::builder()
            .method("POST")
            .uri(path)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(session) = session {
            builder = builder.header(COOKIE, format!("nexo_session={session}"));
        }
        let request = builder.body(Body::from(body.to_string())).unwrap();
        app.oneshot(request).await.unwrap()
    }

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
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let text = body_text(response).await;
        assert!(
            text.contains("Necesitás iniciar sesión."),
            "an anonymous write must hit the session guard, got: {text}"
        );

        // Signed in as an employee: `require_any_role(&[Admin])` rejects it.
        let employee_session = login(app.clone(), "empleado@nexo.test").await;
        let response = form_post(
            app.clone(),
            SaveEmployee::PATH,
            &save_employee_body("", "test@nexo.dev", "Cargo"),
            Some(&employee_session),
        )
        .await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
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
}

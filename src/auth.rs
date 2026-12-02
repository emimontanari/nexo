//! Authentication: roles, PostgreSQL-backed sessions, login/logout server
//! functions, the sign-in page and the auth guard wrapper.
//!
//! Sessions are opaque UUID tokens stored in the `sessions` table and sent
//! to the browser as an httpOnly `nexo_session` cookie.

use crate::layout::PanelShell;
use leptos::prelude::*;
use leptos_router::components::Redirect;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Role of a platform user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// HR administration: manages employees, accounts, shifts, approves anything.
    Admin,
    /// Team leader: approves their reports' requests, assigns shifts.
    Leader,
    /// Regular collaborator: sees their own records, requests leave, clocks in.
    Employee,
}

impl Role {
    /// Machine-readable value stored in the `users.role` column.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Leader => "leader",
            Role::Employee => "employee",
        }
    }

    /// Human-readable label shown in the UI.
    pub fn label(self) -> &'static str {
        match self {
            Role::Admin => "Admin RR.HH.",
            Role::Leader => "Líder",
            Role::Employee => "Colaborador",
        }
    }
}

/// The authenticated user, safe to send to the client.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuthUser {
    pub id: Uuid,
    /// The user's organization: the tenant every read and write of the
    /// request is scoped to (a user belongs to exactly one organization).
    pub tenant_id: Uuid,
    pub email: String,
    pub role: Role,
    pub employee_id: Option<Uuid>,
    pub employee_full_name: Option<String>,
}

/// Resolves the current user from the session cookie, or `None` if signed out.
#[server]
pub async fn current_user() -> Result<Option<AuthUser>, ServerFnError> {
    use crate::auth::ssr::current_user_from_session;
    current_user_from_session().await
}

/// Signs a user in with corporate email + password.
#[server]
pub async fn login(email: String, password: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::create_session;

    let email = email.trim().to_lowercase();
    if email.is_empty() || password.is_empty() {
        return Err(ServerFnError::new("Ingresá tu email y contraseña."));
    }
    create_session(&email, &password).await?;
    leptos_axum::redirect("/panel");
    Ok(())
}

/// Signs the current user out and deletes the session row.
#[server]
pub async fn logout() -> Result<(), ServerFnError> {
    use crate::auth::ssr::destroy_session;
    destroy_session().await?;
    leptos_axum::redirect("/acceso");
    Ok(())
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{AuthUser, Role};
    use argon2::{
        password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
        Argon2,
    };
    use axum::http::{header::SET_COOKIE, HeaderValue};
    use axum_extra::extract::cookie::{Cookie, SameSite};
    use axum_extra::extract::CookieJar;
    use leptos::prelude::*;
    use leptos_axum::{extract, ResponseOptions};
    use sqlx::PgPool;
    use time::Duration;
    use uuid::Uuid;

    pub const SESSION_COOKIE: &str = "nexo_session";
    /// Session lifetime: 7 days, in seconds.
    pub const SESSION_TTL_SECONDS: i64 = 7 * 24 * 60 * 60;

    /// Fetches the shared PgPool from the per-request Leptos context.
    pub async fn pool() -> Result<PgPool, ServerFnError> {
        use_context::<PgPool>().ok_or_else(|| ServerFnError::new("internal: no PgPool in context"))
    }

    /// Requires any authenticated user.
    pub async fn require_user() -> Result<AuthUser, ServerFnError> {
        current_user_from_session()
            .await?
            .ok_or_else(|| ServerFnError::new("Necesitás iniciar sesión."))
    }

    /// Requires one of the given roles; admins always pass.
    pub async fn require_any_role(roles: &[Role]) -> Result<AuthUser, ServerFnError> {
        let user = require_user().await?;
        if user.role == Role::Admin || roles.contains(&user.role) {
            Ok(user)
        } else {
            Err(ServerFnError::new("No tenés permisos para esta acción."))
        }
    }

    /// Reads the session token from the request cookies, if any.
    async fn session_token() -> Result<Option<String>, ServerFnError> {
        let jar: CookieJar = extract().await?;
        Ok(jar.get(SESSION_COOKIE).map(|c| c.value().to_string()))
    }

    /// Hashes a password with Argon2 (used by the seed and account creation).
    pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
        let salt = SaltString::generate(&mut argon2::password_hash::rand_core::OsRng);
        Ok(Argon2::default()
            .hash_password(password.as_bytes(), &salt)?
            .to_string())
    }

    /// Sets (or expires, with `max_age_seconds = 0`) the session cookie
    /// on the current server-function response.
    fn set_cookie_header(token: &str, max_age_seconds: i64) {
        let Some(options) = use_context::<ResponseOptions>() else {
            return;
        };
        let cookie = Cookie::build((SESSION_COOKIE.to_string(), token.to_string()))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .max_age(Duration::seconds(max_age_seconds))
            .build();
        if let Ok(value) = HeaderValue::from_str(&cookie.to_string()) {
            options.insert_header(SET_COOKIE, value);
        }
    }

    /// Verifies credentials; `None` means the email/password pair is invalid.
    /// The error is uniform so login never reveals whether an email exists.
    pub async fn verify_credentials(
        pool: &PgPool,
        email: &str,
        password: &str,
    ) -> Result<Option<Uuid>, ServerFnError> {
        let row = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, password_hash FROM users WHERE email = $1",
        )
        .bind(email)
        .fetch_optional(pool)
        .await?;

        let Some((user_id, password_hash)) = row else {
            return Ok(None);
        };
        let Ok(parsed_hash) = PasswordHash::new(&password_hash) else {
            return Ok(None);
        };
        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_err()
        {
            return Ok(None);
        }
        Ok(Some(user_id))
    }

    /// Inserts a session row with the standard 7-day expiry.
    pub async fn create_session_row(
        pool: &PgPool,
        user_id: Uuid,
        token: &str,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "INSERT INTO sessions (token, user_id, expires_at) \
             VALUES ($1, $2, now() + interval '7 days')",
        )
        .bind(token)
        .bind(user_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Resolves the user behind a session token, or `None` when the token is
    /// unknown or expired (expired sessions behave exactly like signed out).
    pub async fn session_user_by_token(
        pool: &PgPool,
        token: &str,
    ) -> Result<Option<AuthUser>, ServerFnError> {
        let row = sqlx::query_as::<_, (Uuid, Uuid, String, String, Option<Uuid>)>(
            "SELECT u.id, u.tenant_id, u.email, u.role, u.employee_id \
             FROM sessions s \
             JOIN users u ON u.id = s.user_id \
             WHERE s.token = $1 AND s.expires_at > now()",
        )
        .bind(token)
        .fetch_optional(pool)
        .await?;

        let Some((id, tenant_id, email, role_str, employee_id)) = row else {
            return Ok(None);
        };
        let Some(role) = Role::from_db(&role_str) else {
            return Ok(None);
        };

        let employee_full_name = match employee_id {
            Some(employee_id) => sqlx::query_as::<_, (String, String)>(
                "SELECT first_name, last_name FROM employees WHERE id = $1",
            )
            .bind(employee_id)
            .fetch_optional(pool)
            .await?
            .map(|(first, last)| format!("{first} {last}")),
            None => None,
        };

        Ok(Some(AuthUser {
            id,
            tenant_id,
            email,
            role,
            employee_id,
            employee_full_name,
        }))
    }

    /// Deletes the session row for a token (logout).
    pub async fn delete_session_row(pool: &PgPool, token: &str) -> Result<(), ServerFnError> {
        sqlx::query("DELETE FROM sessions WHERE token = $1")
            .bind(token)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Verifies credentials and opens a new session.
    pub async fn create_session(email: &str, password: &str) -> Result<(), ServerFnError> {
        let pool = pool().await?;
        let Some(user_id) = verify_credentials(&pool, email, password).await? else {
            return Err(ServerFnError::new("Credenciales inválidas."));
        };
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await?;
        set_cookie_header(&token, SESSION_TTL_SECONDS);
        Ok(())
    }

    /// Resolves the user behind the current session cookie, if valid.
    pub async fn current_user_from_session() -> Result<Option<AuthUser>, ServerFnError> {
        let pool = pool().await?;
        let Some(token) = session_token().await? else {
            return Ok(None);
        };
        session_user_by_token(&pool, &token).await
    }

    /// Deletes the session row and expires the cookie.
    pub async fn destroy_session() -> Result<(), ServerFnError> {
        let pool = pool().await?;
        if let Some(token) = session_token().await? {
            delete_session_row(&pool, &token).await?;
        }
        set_cookie_header("", 0);
        Ok(())
    }

    impl Role {
        /// Parses the value stored in the `users.role` column.
        pub fn from_db(s: &str) -> Option<Role> {
            match s {
                "admin" => Some(Role::Admin),
                "leader" => Some(Role::Leader),
                "employee" => Some(Role::Employee),
                _ => None,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

/// Wraps protected panel pages: resolves the session, redirects to `/acceso`
/// when signed out, and renders the panel shell otherwise.
#[component]
pub fn WithAuth(children: ChildrenFn) -> impl IntoView {
    view! {
        <Await future=current_user() blocking=true let:session>
            {match session.clone() {
                Ok(Some(user)) => view! {
                    <PanelShell user>{children()}</PanelShell>
                }
                .into_any(),
                _ => view! { <Redirect path="/acceso"/> }.into_any(),
            }}
        </Await>
    }
}

/// Sign-in page.
#[component]
pub fn LoginPage() -> impl IntoView {
    let action = ServerAction::<Login>::new();
    let value = action.value();

    view! {
        <section class="min-h-screen bg-gradient-to-b from-slate-900 to-blue-900 flex items-center justify-center px-4 py-10">
            <div class="w-full max-w-md">
                <div class="text-center mb-8">
                    <h1 class="text-3xl font-bold text-white">"Nexo"</h1>
                    <p class="mt-2 text-blue-100">"Plataforma de recursos humanos"</p>
                </div>
                <div class="bg-white rounded-2xl shadow-xl p-6">
                    <ActionForm action=action>
                        <div class="space-y-4">
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">
                                    "Email corporativo"
                                </span>
                                <input
                                    name="email"
                                    type="email"
                                    required=true
                                    autocomplete="email"
                                    class="w-full rounded-lg border border-slate-300 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-blue-500"
                                />
                            </label>
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">
                                    "Contraseña"
                                </span>
                                <input
                                    name="password"
                                    type="password"
                                    required=true
                                    autocomplete="current-password"
                                    class="w-full rounded-lg border border-slate-300 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-blue-500"
                                />
                            </label>
                            <button
                                type="submit"
                                class="w-full rounded-lg bg-blue-600 hover:bg-blue-700 text-white font-semibold py-2 px-4 transition-colors"
                            >
                                "Iniciar sesión"
                            </button>
                            {move || match value.get() {
                                Some(Err(ref e)) => view! {
                                    <p class="rounded-lg bg-red-50 text-red-700 px-3 py-2 text-sm">
                                        {e.to_string()}
                                    </p>
                                }
                                .into_any(),
                                _ => ().into_any(),
                            }}
                        </div>
                    </ActionForm>
                </div>
            </div>
        </section>
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ssr::{
        create_session_row, delete_session_row, hash_password, session_user_by_token,
        verify_credentials,
    };
    use super::Role;
    use crate::tenant::DEMO_ORG_ID;
    use argon2::PasswordVerifier;
    use uuid::Uuid;

    async fn seed_user(pool: &sqlx::PgPool) -> Uuid {
        let hash = hash_password("secreta-123").unwrap();
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role) \
             VALUES ($1, $2, $3, 'admin') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind("test@nexo.dev")
        .bind(&hash)
        .fetch_one(pool)
        .await
        .unwrap();
        id
    }

    #[test]
    fn hash_password_roundtrip() {
        let hash = hash_password("secreta-123").unwrap();
        let parsed = argon2::password_hash::PasswordHash::new(&hash).unwrap();
        assert!(argon2::Argon2::default()
            .verify_password(b"secreta-123", &parsed)
            .is_ok());
        assert!(argon2::Argon2::default()
            .verify_password(b"otra-cosa", &parsed)
            .is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn valid_session_resolves_user(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await.unwrap();

        let user = session_user_by_token(&pool, &token)
            .await
            .unwrap()
            .expect("a valid session must resolve its user");
        assert_eq!(user.id, user_id);
        assert_eq!(user.tenant_id, DEMO_ORG_ID);
        assert_eq!(user.email, "test@nexo.dev");
        assert_eq!(user.role, Role::Admin);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn expired_session_behaves_as_signed_out(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;
        let token = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO sessions (token, user_id, expires_at) \
             VALUES ($1, $2, now() - interval '1 minute')",
        )
        .bind(&token)
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

        let user = session_user_by_token(&pool, &token).await.unwrap();
        assert!(user.is_none(), "expired tokens must resolve to None");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deleting_session_logs_out(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await.unwrap();
        delete_session_row(&pool, &token).await.unwrap();

        let user = session_user_by_token(&pool, &token).await.unwrap();
        assert!(user.is_none(), "a deleted session must not resolve");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn wrong_or_unknown_credentials_are_rejected(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;

        // Unknown email, right password: invalid.
        let got = verify_credentials(&pool, "nadie@nexo.dev", "secreta-123")
            .await
            .unwrap();
        assert!(got.is_none());

        // Known email, wrong password: invalid.
        let got = verify_credentials(&pool, "test@nexo.dev", "incorrecta")
            .await
            .unwrap();
        assert!(got.is_none());

        // Known email, right password: the user id.
        let got = verify_credentials(&pool, "test@nexo.dev", "secreta-123")
            .await
            .unwrap();
        assert_eq!(got, Some(user_id));
    }
}

//! Authentication: roles, PostgreSQL-backed sessions, login/logout server
//! functions, the sign-in page and the auth guard wrapper.
//!
//! Sessions are opaque random (UUID v4) tokens sent to the browser as an
//! httpOnly `nexo_session` cookie; the `sessions` table stores only their
//! SHA-256 (`token_hash`), so a database leak does not leak live sessions.
//! Login runs an equal-cost Argon2 verification whether or not the email
//! exists, and is rate-limited per email and per peer IP
//! (`ssr::LoginRateLimiter`).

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
    use sha2::{Digest, Sha256};
    use sqlx::PgPool;
    use std::collections::{HashMap, VecDeque};
    use std::net::{IpAddr, SocketAddr};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Instant;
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

    /// Error shown when credentials are wrong or the email does not exist.
    pub const INVALID_CREDENTIALS: &str = "Credenciales inválidas.";
    /// Error shown when a login attempt is refused by the rate limiter.
    pub const TOO_MANY_ATTEMPTS: &str = "Demasiados intentos. Probá de nuevo en unos minutos.";

    /// Sliding window of the login rate limiter: 15 minutes.
    pub const LOGIN_WINDOW: std::time::Duration = std::time::Duration::from_secs(15 * 60);
    /// Failed logins allowed per (normalized) email within `LOGIN_WINDOW`.
    /// Slows down guessing one account's password.
    pub const MAX_FAILED_LOGINS_PER_EMAIL: usize = 5;
    /// Failed logins allowed per peer IP within `LOGIN_WINDOW` (IPv6 peers
    /// are grouped by their /64). Slows down spraying many accounts from one
    /// host while leaving room for an office behind one NAT address.
    pub const MAX_FAILED_LOGINS_PER_IP: usize = 20;
    /// Above this many tracked keys, keys with no attempt inside the window
    /// are dropped, so the limiter's memory stays bounded by recent activity.
    const MAX_TRACKED_KEYS: usize = 10_000;

    #[derive(Clone, Debug, PartialEq, Eq, Hash)]
    enum LimitKey {
        Email(String),
        Ip(IpAddr),
    }

    /// In-process login rate limiter (one per router; see `build_router`).
    ///
    /// Each attempt reserves a slot under its email key and, when the peer
    /// address is known, its IP key; an attempt is refused — before any
    /// credential check — once either key holds its maximum of attempts in
    /// the last `LOGIN_WINDOW`. A successful login gives its slots back
    /// (clears the email key, returns the IP slot), so only failures count
    /// and a success is never blocked by keys other than its own email/IP.
    /// The peer IP comes from the TCP connection, never from
    /// `X-Forwarded-For` (a trusted-proxy setting belongs to deploy config).
    #[derive(Clone, Default)]
    pub struct LoginRateLimiter {
        attempts: Arc<Mutex<HashMap<LimitKey, VecDeque<Instant>>>>,
    }

    impl LoginRateLimiter {
        /// Reserves an attempt for `email` (already normalized) from `ip`;
        /// `false` means the attempt must be refused.
        pub fn try_acquire(&self, email: &str, ip: Option<IpAddr>) -> bool {
            self.try_acquire_at(email, ip, Instant::now())
        }

        /// `try_acquire` at an explicit instant (lets tests move the clock).
        pub(crate) fn try_acquire_at(&self, email: &str, ip: Option<IpAddr>, now: Instant) -> bool {
            let mut attempts = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
            if attempts.len() > MAX_TRACKED_KEYS {
                attempts.retain(|_, queue| {
                    queue
                        .back()
                        .is_some_and(|last| now.duration_since(*last) < LOGIN_WINDOW)
                });
            }
            let mut keys = vec![(
                LimitKey::Email(email.to_string()),
                MAX_FAILED_LOGINS_PER_EMAIL,
            )];
            if let Some(ip) = ip {
                keys.push((LimitKey::Ip(ip_bucket(ip)), MAX_FAILED_LOGINS_PER_IP));
            }
            let limited = keys.iter().any(|(key, max)| {
                attempts.get_mut(key).is_some_and(|queue| {
                    while queue
                        .front()
                        .is_some_and(|first| now.duration_since(*first) >= LOGIN_WINDOW)
                    {
                        queue.pop_front();
                    }
                    queue.len() >= *max
                })
            });
            if limited {
                return false;
            }
            for (key, _) in keys {
                attempts.entry(key).or_default().push_back(now);
            }
            true
        }

        /// Gives back the slots of a successful login.
        pub fn record_success(&self, email: &str, ip: Option<IpAddr>) {
            let mut attempts = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
            attempts.remove(&LimitKey::Email(email.to_string()));
            if let Some(ip) = ip {
                let key = LimitKey::Ip(ip_bucket(ip));
                if let Some(queue) = attempts.get_mut(&key) {
                    queue.pop_back();
                    if queue.is_empty() {
                        attempts.remove(&key);
                    }
                }
            }
        }
    }

    /// The limiter key of a peer address: IPv4 (and IPv4-mapped IPv6) as is,
    /// other IPv6 addresses by their /64 (one host usually owns a whole /64).
    fn ip_bucket(ip: IpAddr) -> IpAddr {
        match ip.to_canonical() {
            IpAddr::V6(v6) => {
                let mut segments = v6.segments();
                segments[4..].fill(0);
                IpAddr::V6(segments.into())
            }
            v4 => v4,
        }
    }

    /// The TCP peer's IP, when the server provides `ConnectInfo` (it does in
    /// `main`; in-process tests without it fall back to email-only limiting).
    async fn peer_ip() -> Option<IpAddr> {
        extract::<axum::extract::ConnectInfo<SocketAddr>>()
            .await
            .ok()
            .map(|axum::extract::ConnectInfo(addr)| addr.ip())
    }

    /// SHA-256 of a session token: the only form a token is stored in.
    /// Tokens are random UUIDs (122 random bits), so a fast hash suffices.
    pub fn hash_token(token: &str) -> Vec<u8> {
        Sha256::digest(token.as_bytes()).to_vec()
    }

    /// Argon2 hash (default cost, like every stored hash) of a throwaway
    /// password, verified against when the email is unknown so that a
    /// failed login costs the same whether or not the account exists.
    fn dummy_password_hash() -> &'static str {
        static DUMMY: OnceLock<String> = OnceLock::new();
        DUMMY.get_or_init(|| {
            hash_password("nexo-timing-equalizer").expect("hashing the dummy password")
        })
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

        // Unknown email (or an unparsable stored hash): verify against the
        // dummy hash anyway, so the response time does not reveal it.
        let stored = row.as_ref().and_then(|(user_id, password_hash)| {
            PasswordHash::new(password_hash)
                .ok()
                .map(|hash| (*user_id, hash))
        });
        let (user_id, hash) = match stored {
            Some((user_id, hash)) => (Some(user_id), hash),
            None => (
                None,
                PasswordHash::new(dummy_password_hash())
                    .map_err(|e| ServerFnError::new(format!("internal: dummy hash: {e}")))?,
            ),
        };
        let verified = Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok();
        Ok(user_id.filter(|_| verified))
    }

    /// Inserts a session row (storing only the token's hash) with the
    /// standard 7-day expiry.
    pub async fn create_session_row(
        pool: &PgPool,
        user_id: Uuid,
        token: &str,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, expires_at) \
             VALUES ($1, $2, now() + interval '7 days')",
        )
        .bind(hash_token(token))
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
             WHERE s.token_hash = $1 AND s.expires_at > now()",
        )
        .bind(hash_token(token))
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
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(hash_token(token))
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Deletes every expired session row; returns how many were removed.
    /// Called when a session is created and at startup.
    pub async fn purge_expired_sessions(pool: &PgPool) -> Result<u64, ServerFnError> {
        let result = sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
            .execute(pool)
            .await?;
        Ok(result.rows_affected())
    }

    /// Verifies credentials (unless the rate limiter refuses the attempt)
    /// and opens a new session. `email` must already be normalized.
    pub async fn create_session(email: &str, password: &str) -> Result<(), ServerFnError> {
        let pool = pool().await?;
        let limiter = use_context::<LoginRateLimiter>()
            .ok_or_else(|| ServerFnError::new("internal: no LoginRateLimiter in context"))?;
        let ip = peer_ip().await;
        if !limiter.try_acquire(email, ip) {
            return Err(ServerFnError::new(TOO_MANY_ATTEMPTS));
        }
        let Some(user_id) = verify_credentials(&pool, email, password).await? else {
            return Err(ServerFnError::new(INVALID_CREDENTIALS));
        };
        limiter.record_success(email, ip);
        let token = Uuid::new_v4().to_string();
        purge_expired_sessions(&pool).await?;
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
        create_session_row, delete_session_row, hash_password, purge_expired_sessions,
        session_user_by_token, verify_credentials, LoginRateLimiter, LOGIN_WINDOW,
        MAX_FAILED_LOGINS_PER_EMAIL, MAX_FAILED_LOGINS_PER_IP,
    };
    use super::Role;
    use crate::tenant::DEMO_ORG_ID;
    use argon2::PasswordVerifier;
    use std::net::IpAddr;
    use std::time::{Duration, Instant};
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

    #[test]
    fn login_limiter_window_and_ip_grouping() {
        let limiter = LoginRateLimiter::default();
        let start = Instant::now();

        // Per email: the 6th attempt inside the window is refused; once the
        // oldest attempt leaves the window, one more is allowed.
        for i in 0..MAX_FAILED_LOGINS_PER_EMAIL {
            let at = start + Duration::from_secs(i as u64);
            assert!(limiter.try_acquire_at("a@nexo.dev", None, at));
        }
        assert!(!limiter.try_acquire_at("a@nexo.dev", None, start + Duration::from_secs(60)));
        assert!(
            limiter.try_acquire_at("b@nexo.dev", None, start),
            "other emails unaffected"
        );
        assert!(limiter.try_acquire_at("a@nexo.dev", None, start + LOGIN_WINDOW));
        assert!(!limiter.try_acquire_at("a@nexo.dev", None, start + LOGIN_WINDOW));

        // Per IP: IPv6 peers of one /64 share a budget; another /64 does not.
        let same_64: Vec<IpAddr> = (0..MAX_FAILED_LOGINS_PER_IP)
            .map(|i| format!("2001:db8:1:2::{:x}", i + 1).parse().unwrap())
            .collect();
        for (i, ip) in same_64.iter().enumerate() {
            assert!(limiter.try_acquire_at(&format!("u{i}@nexo.dev"), Some(*ip), start));
        }
        let neighbour: IpAddr = "2001:db8:1:2:ffff::1".parse().unwrap();
        let elsewhere: IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert!(!limiter.try_acquire_at("z@nexo.dev", Some(neighbour), start));
        assert!(limiter.try_acquire_at("z@nexo.dev", Some(elsewhere), start));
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
        create_session_row(&pool, user_id, &token).await.unwrap();
        sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 minute'")
            .execute(&pool)
            .await
            .unwrap();

        let user = session_user_by_token(&pool, &token).await.unwrap();
        assert!(user.is_none(), "expired tokens must resolve to None");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn purge_removes_only_expired_sessions(pool: sqlx::PgPool) {
        let expired_user = seed_user(&pool).await;
        let hash = hash_password("secreta-123").unwrap();
        let (live_user,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role) \
             VALUES ($1, 'vigente@nexo.dev', $2, 'employee') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(&hash)
        .fetch_one(&pool)
        .await
        .unwrap();
        let expired_token = Uuid::new_v4().to_string();
        let live_token = Uuid::new_v4().to_string();
        create_session_row(&pool, expired_user, &expired_token)
            .await
            .unwrap();
        create_session_row(&pool, live_user, &live_token)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE sessions SET expires_at = now() - interval '1 minute' WHERE user_id = $1",
        )
        .bind(expired_user)
        .execute(&pool)
        .await
        .unwrap();

        let purged = purge_expired_sessions(&pool).await.unwrap();
        assert_eq!(purged, 1, "exactly the expired session is purged");

        let rows: Vec<(Uuid,)> = sqlx::query_as("SELECT user_id FROM sessions")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(rows, vec![(live_user,)], "only the live session remains");
        let user = session_user_by_token(&pool, &live_token).await.unwrap();
        assert_eq!(
            user.map(|u| u.id),
            Some(live_user),
            "the live session still works"
        );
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

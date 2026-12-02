//! Authentication: roles, PostgreSQL-backed sessions, login/logout server
//! functions, the sign-in page and the auth guard wrapper.
//!
//! Sessions are opaque random (UUID v4) tokens sent to the browser as an
//! httpOnly `nexo_session` cookie; the `sessions` table stores only their
//! SHA-256 (`token_hash`), so a database leak does not leak live sessions.
//! Login runs an equal-cost Argon2 verification (off the async runtime)
//! whether or not the email exists; it is slowed down per email with a
//! progressive, capped delay and hard-limited only per peer IP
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
    use axum::http::{header::SET_COOKIE, HeaderValue, StatusCode};
    use axum_extra::extract::cookie::{Cookie, SameSite};
    use axum_extra::extract::CookieJar;
    use leptos::prelude::*;
    use leptos_axum::{extract, ResponseOptions};
    use sha2::{Digest, Sha256};
    use sqlx::PgPool;
    use std::collections::{BTreeMap, HashMap, VecDeque};
    use std::hash::Hash;
    use std::net::{IpAddr, SocketAddr};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
    use std::time::{Duration, Instant};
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
    /// Error shown (with HTTP 429) when a login attempt is refused because
    /// the peer IP is over its limit.
    pub const TOO_MANY_ATTEMPTS: &str = "Demasiados intentos. Probá de nuevo en unos minutos.";

    /// Sliding window of the login rate limiter: 15 minutes.
    pub const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
    /// Failed logins per (normalized) email within `LOGIN_WINDOW` that cost
    /// no delay: room for a user's own typos.
    pub const FREE_FAILED_LOGINS_PER_EMAIL: usize = 5;
    /// Delay of the first attempt past the free failures of an email; it
    /// doubles with each further failure inside the window...
    pub const LOGIN_BACKOFF_BASE: Duration = Duration::from_millis(250);
    /// ...up to this cap. An email is never refused: its attempts wait
    /// 0.25 s, 0.5 s, 1 s, 2 s, 4 s and then 5 s each, which slows down
    /// guessing its password without locking its owner out.
    pub const LOGIN_BACKOFF_MAX: Duration = Duration::from_secs(5);
    /// Failed logins allowed per peer IP within `LOGIN_WINDOW` (IPv6 peers
    /// are grouped by their /64): the limiter's only hard limit. Slows down
    /// spraying many accounts from one host while leaving room for an office
    /// behind one NAT address.
    pub const MAX_FAILED_LOGINS_PER_IP: usize = 20;
    /// Longest email (bytes; the RFC 5321 path limit) a login accepts.
    /// Longer ones get the generic invalid-credentials error before they
    /// reach the limiter, which bounds the size of its keys.
    pub const MAX_LOGIN_EMAIL_LEN: usize = 254;
    /// Hard cap on the keys the limiter tracks, split evenly between emails
    /// and IPs (separate pools, so a flood of emails cannot evict an IP's
    /// key). At the cap, the pool's least recently used key is evicted.
    pub const MAX_TRACKED_KEYS: usize = 20_000;
    /// Attempts remembered per email. The backoff reaches its cap well
    /// before this many failures, so older ones can be forgotten.
    const MAX_ATTEMPTS_PER_EMAIL: usize = 32;

    /// A reserved login attempt: how long it must wait before the
    /// credential check, and the instant it was reserved at (so a success
    /// can give back exactly this attempt).
    #[derive(Clone, Debug)]
    pub struct LoginPermit {
        delay: Duration,
        at: Instant,
    }

    impl LoginPermit {
        /// The progressive per-email delay to await before verifying.
        pub fn delay(&self) -> Duration {
            self.delay
        }
    }

    /// Per-email backoff: free failures, then `base` doubling up to `max`.
    #[derive(Clone, Copy, Debug)]
    struct Backoff {
        free_failures: usize,
        base: Duration,
        max: Duration,
    }

    impl Backoff {
        /// The delay of an attempt made after `failures` failures.
        fn delay(&self, failures: usize) -> Duration {
            let Some(extra) = failures.checked_sub(self.free_failures) else {
                return Duration::ZERO;
            };
            let doublings = u32::try_from(extra).unwrap_or(u32::MAX).min(20);
            self.base.saturating_mul(1 << doublings).min(self.max)
        }
    }

    /// Recent attempts per key with a strict key cap. Keys are also indexed
    /// by their last use, so expired and over-cap keys are dropped from the
    /// oldest end without scanning the whole map.
    struct Tracker<K> {
        cap: usize,
        max_attempts: usize,
        entries: HashMap<K, Tracked>,
        by_use: BTreeMap<u64, K>,
        next_use: u64,
    }

    struct Tracked {
        attempts: VecDeque<Instant>,
        last_use: u64,
    }

    impl<K: Clone + Eq + Hash> Tracker<K> {
        fn new(cap: usize, max_attempts: usize) -> Self {
            Self {
                cap,
                max_attempts,
                entries: HashMap::new(),
                by_use: BTreeMap::new(),
                next_use: 0,
            }
        }

        fn len(&self) -> usize {
            self.entries.len()
        }

        /// Drops, least recently used first, the keys whose newest attempt
        /// left the window; stops at the first live key (all later-used
        /// keys are newer), so each call does amortized O(1) work.
        fn expire(&mut self, now: Instant) {
            while let Some(oldest) = self.by_use.first_entry() {
                let live = self
                    .entries
                    .get(oldest.get())
                    .and_then(|tracked| tracked.attempts.back())
                    .is_some_and(|last| now.saturating_duration_since(*last) < LOGIN_WINDOW);
                if live {
                    break;
                }
                let key = oldest.remove();
                self.entries.remove(&key);
            }
        }

        /// The attempts of `key` inside the window.
        fn count(&mut self, key: &K, now: Instant) -> usize {
            let Some(tracked) = self.entries.get_mut(key) else {
                return 0;
            };
            while tracked
                .attempts
                .front()
                .is_some_and(|first| now.saturating_duration_since(*first) >= LOGIN_WINDOW)
            {
                tracked.attempts.pop_front();
            }
            tracked.attempts.len()
        }

        /// Records an attempt of `key` at `now`, marks the key as the most
        /// recently used, and evicts the least recently used over the cap.
        fn record(&mut self, key: K, now: Instant) {
            let use_id = self.next_use;
            self.next_use += 1;
            match self.entries.get_mut(&key) {
                Some(tracked) => {
                    self.by_use.remove(&tracked.last_use);
                    tracked.last_use = use_id;
                    if tracked.attempts.len() >= self.max_attempts {
                        tracked.attempts.pop_front();
                    }
                    tracked.attempts.push_back(now);
                }
                None => {
                    let tracked = Tracked {
                        attempts: VecDeque::from([now]),
                        last_use: use_id,
                    };
                    self.entries.insert(key.clone(), tracked);
                }
            }
            self.by_use.insert(use_id, key);
            while self.entries.len() > self.cap {
                let Some((_, oldest)) = self.by_use.pop_first() else {
                    break;
                };
                self.entries.remove(&oldest);
            }
        }

        /// Gives back the attempt of `key` recorded at `at`.
        fn refund(&mut self, key: &K, at: Instant) {
            let Some(tracked) = self.entries.get_mut(key) else {
                return;
            };
            if let Some(index) = tracked.attempts.iter().rposition(|t| *t == at) {
                tracked.attempts.remove(index);
            }
            if tracked.attempts.is_empty() {
                let last_use = tracked.last_use;
                self.entries.remove(key);
                self.by_use.remove(&last_use);
            }
        }
    }

    struct LimiterState {
        emails: Tracker<String>,
        ips: Tracker<IpAddr>,
    }

    /// In-process login rate limiter (one per router; see `build_router`).
    ///
    /// Every attempt is recorded under its email key and, when the peer
    /// address is known, its IP key. Per IP there is a hard limit: once the
    /// IP holds `MAX_FAILED_LOGINS_PER_IP` attempts in the last
    /// `LOGIN_WINDOW`, further attempts are refused before any credential
    /// check. Per email there is no refusal, only a progressive delay (see
    /// `LOGIN_BACKOFF_BASE`): someone hammering an account slows it down but
    /// can never lock its owner out.
    ///
    /// A successful login gives back only its own attempt (email and IP
    /// slot); the other failures in the window keep counting, so a success —
    /// the owner's or an attacker's own — never hands out a fresh budget.
    /// The lock is held only to update counters; the delay is awaited by the
    /// caller after releasing it. The peer IP comes from the TCP connection,
    /// never from `X-Forwarded-For` (a trusted-proxy setting belongs to
    /// deploy config).
    #[derive(Clone)]
    pub struct LoginRateLimiter {
        state: Arc<Mutex<LimiterState>>,
        backoff: Backoff,
    }

    impl Default for LoginRateLimiter {
        /// The production limiter (see the constants above).
        fn default() -> Self {
            Self::with_backoff(
                FREE_FAILED_LOGINS_PER_EMAIL,
                LOGIN_BACKOFF_BASE,
                LOGIN_BACKOFF_MAX,
            )
        }
    }

    impl LoginRateLimiter {
        /// A limiter with a custom per-email backoff (`free_failures`
        /// undelayed, then `base` doubling up to `max`); the IP limit, window
        /// and caps are the production ones. Tests use it to keep the real
        /// sleeps short.
        pub fn with_backoff(free_failures: usize, base: Duration, max: Duration) -> Self {
            let pool_cap = MAX_TRACKED_KEYS / 2;
            Self {
                state: Arc::new(Mutex::new(LimiterState {
                    emails: Tracker::new(pool_cap, MAX_ATTEMPTS_PER_EMAIL),
                    ips: Tracker::new(pool_cap, MAX_FAILED_LOGINS_PER_IP),
                })),
                backoff: Backoff {
                    free_failures,
                    base,
                    max,
                },
            }
        }

        /// Keys currently tracked (emails + IPs); never above
        /// `MAX_TRACKED_KEYS`.
        pub fn tracked_keys(&self) -> usize {
            let state = self.lock();
            state.emails.len() + state.ips.len()
        }

        /// A poisoned lock only means another thread panicked mid-update;
        /// the counters are still usable, so keep limiting with them.
        fn lock(&self) -> MutexGuard<'_, LimiterState> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// Reserves an attempt for `email` (already normalized) from `ip`;
        /// `None` means the peer IP is over its limit and the attempt must
        /// be refused.
        pub fn try_acquire(&self, email: &str, ip: Option<IpAddr>) -> Option<LoginPermit> {
            self.try_acquire_at(email, ip, Instant::now())
        }

        /// `try_acquire` at an explicit instant (lets tests move the clock).
        pub fn try_acquire_at(
            &self,
            email: &str,
            ip: Option<IpAddr>,
            now: Instant,
        ) -> Option<LoginPermit> {
            let mut state = self.lock();
            state.emails.expire(now);
            state.ips.expire(now);
            if let Some(ip) = ip.map(ip_bucket) {
                if state.ips.count(&ip, now) >= MAX_FAILED_LOGINS_PER_IP {
                    return None;
                }
                state.ips.record(ip, now);
            }
            let email = email.to_owned();
            let failures = state.emails.count(&email, now);
            state.emails.record(email, now);
            Some(LoginPermit {
                delay: self.backoff.delay(failures),
                at: now,
            })
        }

        /// Gives back the attempt of a successful login (its email and IP
        /// slot), and nothing else.
        pub fn record_success(&self, email: &str, ip: Option<IpAddr>, permit: &LoginPermit) {
            let mut state = self.lock();
            state.emails.refund(&email.to_owned(), permit.at);
            if let Some(ip) = ip {
                state.ips.refund(&ip_bucket(ip), permit.at);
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

    /// Builds the dummy hash now (it costs one Argon2 hash), so the first
    /// login with an unknown email does not pay for it. Called when the
    /// router is built.
    pub fn prepare_dummy_password_hash() {
        dummy_password_hash();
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
            .max_age(time::Duration::seconds(max_age_seconds))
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

        // Argon2 is CPU-bound (hundreds of ms): run it on the blocking pool
        // so it never stalls an async worker thread.
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || verify_password_or_dummy(row, &password))
            .await
            .map_err(|e| ServerFnError::new(format!("internal: password check: {e}")))?
    }

    /// The blocking half of `verify_credentials`: checks `password` against
    /// the stored hash, or against the dummy hash when there is none.
    fn verify_password_or_dummy(
        row: Option<(Uuid, String)>,
        password: &str,
    ) -> Result<Option<Uuid>, ServerFnError> {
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
    /// Called at startup and, best-effort, when a session is created.
    pub async fn purge_expired_sessions(pool: &PgPool) -> Result<u64, ServerFnError> {
        let result = sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
            .execute(pool)
            .await?;
        Ok(result.rows_affected())
    }

    /// Verifies credentials and opens a new session. `email` must already be
    /// normalized. An overlong email gets the generic error; a peer IP over
    /// its limit gets HTTP 429; otherwise the attempt first waits out its
    /// per-email delay (if any) and is then verified.
    pub async fn create_session(email: &str, password: &str) -> Result<(), ServerFnError> {
        // No real account has such an email; rejecting it before the limiter
        // keeps the limiter's keys bounded.
        if email.len() > MAX_LOGIN_EMAIL_LEN {
            return Err(ServerFnError::new(INVALID_CREDENTIALS));
        }
        let pool = pool().await?;
        let limiter = use_context::<LoginRateLimiter>()
            .ok_or_else(|| ServerFnError::new("internal: no LoginRateLimiter in context"))?;
        let ip = peer_ip().await;
        let Some(permit) = limiter.try_acquire(email, ip) else {
            if let Some(options) = use_context::<ResponseOptions>() {
                options.set_status(StatusCode::TOO_MANY_REQUESTS);
            }
            return Err(ServerFnError::new(TOO_MANY_ATTEMPTS));
        };
        // The limiter lock is already released: the delay runs on the tokio
        // timer and never blocks a worker thread or other logins.
        if !permit.delay().is_zero() {
            tokio::time::sleep(permit.delay()).await;
        }
        let Some(user_id) = verify_credentials(&pool, email, password).await? else {
            return Err(ServerFnError::new(INVALID_CREDENTIALS));
        };
        limiter.record_success(email, ip, &permit);
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await?;
        // Housekeeping only: a failed purge must not fail a verified login.
        if let Err(e) = purge_expired_sessions(&pool).await {
            leptos::logging::error!("purging expired sessions failed: {e}");
        }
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

    /// Tests that need the limiter's lock or the private dummy hash.
    #[cfg(test)]
    mod internal_tests {
        use super::*;

        #[test]
        fn poisoned_lock_keeps_limiting() {
            let limiter = LoginRateLimiter::default();
            let ip: IpAddr = "192.0.2.77".parse().unwrap();
            for i in 0..MAX_FAILED_LOGINS_PER_IP {
                assert!(limiter
                    .try_acquire(&format!("v{i}@x.test"), Some(ip))
                    .is_some());
            }
            let poisoner = limiter.clone();
            let _ = std::thread::spawn(move || {
                let _guard = poisoner.state.lock().unwrap();
                panic!("poison the limiter lock");
            })
            .join();
            assert!(limiter.state.is_poisoned());
            assert!(
                limiter.try_acquire("w@x.test", Some(ip)).is_none(),
                "still limited after poison"
            );
            let other: IpAddr = "192.0.2.78".parse().unwrap();
            let permit = limiter.try_acquire("w@x.test", Some(other));
            assert!(permit.is_some(), "other keys work after poison");
            limiter.record_success("w@x.test", Some(other), &permit.unwrap());
        }

        #[test]
        fn dummy_hash_has_the_same_parameters_as_real_hashes() {
            let real = hash_password("x").unwrap();
            let real = PasswordHash::new(&real).unwrap();
            let dummy = PasswordHash::new(dummy_password_hash()).unwrap();
            assert_eq!(real.algorithm, dummy.algorithm);
            assert_eq!(real.version, dummy.version);
            assert_eq!(real.params, dummy.params);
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
        session_user_by_token, verify_credentials, LoginRateLimiter, FREE_FAILED_LOGINS_PER_EMAIL,
        LOGIN_BACKOFF_BASE, LOGIN_BACKOFF_MAX, LOGIN_WINDOW, MAX_FAILED_LOGINS_PER_IP,
        MAX_TRACKED_KEYS,
    };
    use super::Role;
    use crate::tenant::DEMO_ORG_ID;
    use argon2::PasswordVerifier;
    use std::net::IpAddr;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use uuid::Uuid;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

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
    fn email_backoff_grows_and_is_capped_without_refusing() {
        // The documented production values.
        assert_eq!(FREE_FAILED_LOGINS_PER_EMAIL, 5);
        assert_eq!(LOGIN_BACKOFF_BASE, ms(250));
        assert_eq!(LOGIN_BACKOFF_MAX, ms(5_000));

        let limiter = LoginRateLimiter::default();
        let start = Instant::now();
        let delays: Vec<Duration> = (0..12)
            .map(|_| {
                limiter
                    .try_acquire_at("a@nexo.dev", None, start)
                    .expect("an email alone is never refused")
                    .delay()
            })
            .collect();
        let expected: Vec<Duration> = [0, 0, 0, 0, 0, 250, 500, 1_000, 2_000, 4_000, 5_000, 5_000]
            .into_iter()
            .map(ms)
            .collect();
        assert_eq!(delays, expected, "5 free failures, then doubling, capped");

        // Hundreds more failures: still never refused, still capped.
        for _ in 0..500 {
            let permit = limiter.try_acquire_at("a@nexo.dev", None, start);
            assert_eq!(permit.map(|p| p.delay()), Some(LOGIN_BACKOFF_MAX));
        }

        // Other emails are not delayed by it.
        let other = limiter.try_acquire_at("b@nexo.dev", None, start).unwrap();
        assert_eq!(other.delay(), Duration::ZERO);

        // Once the failures leave the sliding window, the delay is gone.
        let later = limiter
            .try_acquire_at("a@nexo.dev", None, start + LOGIN_WINDOW)
            .unwrap();
        assert_eq!(later.delay(), Duration::ZERO);
    }

    #[test]
    fn success_refunds_only_its_own_attempt() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let ip: IpAddr = "192.0.2.10".parse().unwrap();

        // 7 failures (e.g. an attacker's), then the user's right password.
        for _ in 0..7 {
            limiter.try_acquire_at("v@nexo.dev", Some(ip), now).unwrap();
        }
        let ok = limiter.try_acquire_at("v@nexo.dev", Some(ip), now).unwrap();
        assert_eq!(ok.delay(), ms(1_000), "7 failures: 250 ms << 2");
        limiter.record_success("v@nexo.dev", Some(ip), &ok);

        // The success gives back only its own slot: the 7 failures still
        // count, so the next attempt is just as delayed (no fresh budget).
        let next = limiter.try_acquire_at("v@nexo.dev", Some(ip), now).unwrap();
        assert_eq!(next.delay(), ms(1_000));

        // Per IP: 8 slots used (7 + `next`); exactly 12 more, then refused.
        for i in 0..12 {
            let email = format!("x{i}@nexo.dev");
            assert!(limiter.try_acquire_at(&email, Some(ip), now).is_some());
        }
        assert!(limiter
            .try_acquire_at("y@nexo.dev", Some(ip), now)
            .is_none());
    }

    #[test]
    fn ip_limit_window_and_grouping() {
        let limiter = LoginRateLimiter::default();
        let start = Instant::now();

        // Per IP: the 21st attempt inside the window is refused; once the
        // oldest attempt leaves the window, one more is allowed.
        let v4: IpAddr = "192.0.2.5".parse().unwrap();
        for i in 0..MAX_FAILED_LOGINS_PER_IP {
            let at = start + Duration::from_secs(i as u64);
            assert!(limiter
                .try_acquire_at(&format!("a{i}@nexo.dev"), Some(v4), at)
                .is_some());
        }
        let at = start + Duration::from_secs(60);
        assert!(limiter.try_acquire_at("b@nexo.dev", Some(v4), at).is_none());
        // IPv4-mapped IPv6 shares the IPv4 bucket.
        let mapped: IpAddr = "::ffff:192.0.2.5".parse().unwrap();
        assert!(limiter
            .try_acquire_at("b@nexo.dev", Some(mapped), at)
            .is_none());
        assert!(limiter
            .try_acquire_at("b@nexo.dev", Some(v4), start + LOGIN_WINDOW)
            .is_some());
        assert!(limiter
            .try_acquire_at("c@nexo.dev", Some(v4), start + LOGIN_WINDOW)
            .is_none());

        // IPv6 peers of one /64 share a budget; another /64 does not.
        let same_64: Vec<IpAddr> = (0..MAX_FAILED_LOGINS_PER_IP)
            .map(|i| format!("2001:db8:1:2::{:x}", i + 1).parse().unwrap())
            .collect();
        for (i, ip) in same_64.iter().enumerate() {
            assert!(limiter
                .try_acquire_at(&format!("u{i}@nexo.dev"), Some(*ip), start)
                .is_some());
        }
        let neighbour: IpAddr = "2001:db8:1:2:ffff::1".parse().unwrap();
        let elsewhere: IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert!(limiter
            .try_acquire_at("z@nexo.dev", Some(neighbour), start)
            .is_none());
        assert!(limiter
            .try_acquire_at("z@nexo.dev", Some(elsewhere), start)
            .is_some());
    }

    #[test]
    fn concurrent_attempts_are_counted_exactly() {
        // 64 threads on one email: all proceed, exactly the free ones undelayed.
        let limiter = LoginRateLimiter::default();
        let undelayed = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..64)
            .map(|_| {
                let limiter = limiter.clone();
                let undelayed = undelayed.clone();
                std::thread::spawn(move || {
                    let permit = limiter
                        .try_acquire("v@nexo.dev", None)
                        .expect("an email alone is never refused");
                    if permit.delay().is_zero() {
                        undelayed.fetch_add(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(
            undelayed.load(Ordering::SeqCst),
            FREE_FAILED_LOGINS_PER_EMAIL
        );

        // 64 threads, distinct emails, one IP: exactly the IP budget passes.
        let limiter = LoginRateLimiter::default();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        let granted = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..64)
            .map(|i| {
                let limiter = limiter.clone();
                let granted = granted.clone();
                std::thread::spawn(move || {
                    if limiter
                        .try_acquire(&format!("u{i}@nexo.dev"), Some(ip))
                        .is_some()
                    {
                        granted.fetch_add(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(granted.load(Ordering::SeqCst), MAX_FAILED_LOGINS_PER_IP);
    }

    #[test]
    fn tracked_keys_stay_capped_under_a_flood() {
        let now = Instant::now();

        // Distinct emails from distinct IPs, all inside the window.
        let limiter = LoginRateLimiter::default();
        for i in 0..(MAX_TRACKED_KEYS as u32 + 2_000) {
            let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
            assert!(limiter
                .try_acquire_at(&format!("{i}@x.test"), Some(ip), now)
                .is_some());
            assert!(
                limiter.tracked_keys() <= MAX_TRACKED_KEYS,
                "{} keys after {} attempts",
                limiter.tracked_keys(),
                i + 1
            );
        }
        // Keys expire with the window.
        limiter.try_acquire_at("late@x.test", None, now + LOGIN_WINDOW);
        assert_eq!(limiter.tracked_keys(), 1);

        // A flood of emails cannot evict an exhausted IP's key.
        let limiter = LoginRateLimiter::default();
        let attacker: IpAddr = "203.0.113.50".parse().unwrap();
        for i in 0..MAX_FAILED_LOGINS_PER_IP {
            limiter
                .try_acquire_at(&format!("p{i}@x.test"), Some(attacker), now)
                .unwrap();
        }
        for i in 0..(MAX_TRACKED_KEYS + 2_000) {
            limiter.try_acquire_at(&format!("{i}@x.test"), None, now);
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        assert!(limiter
            .try_acquire_at("q@x.test", Some(attacker), now)
            .is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn argon2_runs_off_the_async_runtime(pool: sqlx::PgPool) {
        seed_user(&pool).await;
        // Known email (real hash) and unknown email (dummy hash).
        for email in ["test@nexo.dev", "nadie@nexo.dev"] {
            let done = AtomicBool::new(false);
            let mut max_gap = Duration::ZERO;
            let start = Instant::now();
            let verify = async {
                let got = verify_credentials(&pool, email, "incorrecta").await;
                done.store(true, Ordering::SeqCst);
                got
            };
            // A task polled alongside: it stalls only if the runtime blocks.
            let ticker = async {
                let mut last = Instant::now();
                while !done.load(Ordering::SeqCst) {
                    tokio::task::yield_now().await;
                    let tick = Instant::now();
                    max_gap = max_gap.max(tick - last);
                    last = tick;
                }
            };
            let (got, ()) = tokio::join!(verify, ticker);
            let total = start.elapsed();
            assert_eq!(got.unwrap(), None);
            assert!(
                max_gap < total / 2,
                "{email}: the runtime stalled {max_gap:?} of {total:?}"
            );
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn stored_hash_is_not_a_session_token(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await.unwrap();
        let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        let hex: String = stored.iter().map(|b| format!("{b:02x}")).collect();
        assert!(session_user_by_token(&pool, &hex).await.unwrap().is_none());
        let upper = token.to_uppercase();
        assert!(session_user_by_token(&pool, &upper)
            .await
            .unwrap()
            .is_none());
        assert!(session_user_by_token(&pool, &token)
            .await
            .unwrap()
            .is_some());

        // Purge boundary: a session expiring in a second is kept.
        sqlx::query("UPDATE sessions SET expires_at = now() + interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(purge_expired_sessions(&pool).await.unwrap(), 0);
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

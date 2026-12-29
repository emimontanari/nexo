//! Authentication: roles, PostgreSQL-backed sessions, login/logout server
//! functions, the sign-in page and the auth guard wrapper.
//!
//! Sessions are opaque random (UUID v4) tokens sent to the browser as an
//! httpOnly `nexo_session` cookie; the `sessions` table stores only their
//! SHA-256 (`token_hash`), so a database leak does not leak live sessions.
//! Login runs an equal-cost Argon2 verification (off the async runtime, at
//! most a few at once) whether or not the email exists; it is slowed down
//! per email with a progressive, capped delay and hard-limited only per peer
//! IP (`ssr::LoginRateLimiter`, which also holds the budget of the access
//! links). Every HTTP 429 is logged with its cause, throttled to one line
//! per cause and IP bucket and interval.
//!
//! An account whose own legajo is inactive has no access: after the
//! password is verified login refuses it (and keeps the attempt charged),
//! and its open sessions resolve to signed out (deactivating also deletes
//! them). An account without a legajo is unaffected.

use crate::attendance::clock::refusal_text;
use crate::layout::PanelShell;
use crate::shell::panel_session;
use leptos::prelude::*;
use leptos_router::components::Redirect;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod access;
pub mod password;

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
    use crate::config::{HttpSettings, TrustedProxies};
    use argon2::{
        password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
        Argon2,
    };
    use axum::extract::{ConnectInfo, Request, State};
    use axum::http::{
        header::{ACCEPT, CONTENT_TYPE, LOCATION, SET_COOKIE},
        request::Parts,
        Extensions, HeaderMap, HeaderValue, StatusCode,
    };
    use axum::middleware::Next;
    use axum::response::{Html, IntoResponse, Response};
    use axum_extra::extract::cookie::{Cookie, SameSite};
    use axum_extra::extract::CookieJar;
    use leptos::prelude::*;
    use leptos::server_fn::error::FromServerFnError;
    use leptos_axum::{extract, ResponseOptions};
    use sha2::{Digest, Sha256};
    use sqlx::PgPool;
    use std::collections::{BTreeMap, HashMap, VecDeque};
    use std::hash::Hash;
    use std::net::{IpAddr, SocketAddr};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
    use std::time::{Duration, Instant};
    use tokio::sync::{OwnedSemaphorePermit, Semaphore};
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
            .ok_or_else(|| ServerFnError::new(SIGNED_OUT))
    }

    /// The refusal of whoever is not signed in.
    pub const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

    /// Error shown when credentials are wrong or the email does not exist.
    pub const INVALID_CREDENTIALS: &str = "Credenciales inválidas.";
    /// Error shown, only to whoever gave the right password, when the
    /// account's legajo is inactive (S11): no session is opened.
    pub const ACCOUNT_DEACTIVATED: &str = "Tu cuenta está desactivada. Hablá con Recursos Humanos.";
    /// Error shown (with HTTP 429) when a login attempt is refused because
    /// the peer IP (or its aggregate) is over its limit, the limiter cannot
    /// track a new IP even in an aggregate, or no password-verification slot
    /// frees up in time. The server logs which one (see `LoginRefusal`).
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
    /// Failed logins allowed per IP bucket within `LOGIN_WINDOW` (see
    /// `IpBucket`: an IPv4 address or IPv6 /64, or, when the host pool is
    /// full, an IPv4 /24 or IPv6 /48 aggregate): the limiter's only hard
    /// limit. Slows down spraying many accounts from one host while leaving
    /// room for an office behind one NAT address.
    pub const MAX_FAILED_LOGINS_PER_IP: usize = 20;
    /// Requests to the access links ([`super::access`]: their pages and what
    /// those pages post) allowed per IP bucket within `LOGIN_WINDOW`, apart
    /// from its logins. A token has 256 random bits, so this is not what
    /// keeps it from being guessed: it bounds the work one address can ask
    /// for. Choosing a password takes two requests, so a whole company of
    /// 100 people can do it at once behind one office address, with room
    /// for mistakes.
    pub const MAX_LINK_REQUESTS_PER_IP: usize = 300;
    /// Longest email (bytes; the RFC 5321 path limit) a login accepts.
    /// Longer ones get the generic invalid-credentials error before they
    /// reach the limiter, which bounds the size of its keys.
    pub const MAX_LOGIN_EMAIL_LEN: usize = 254;
    /// Hard cap on the keys the limiter tracks, split evenly between emails
    /// and IPs (separate pools, so a flood of emails cannot evict an IP's
    /// key); the IP half is split again into host buckets and
    /// `MAX_TRACKED_IP_AGGREGATES` aggregates. At the cap a pool evicts only
    /// cold keys (least recently used first): an email with fewer than its
    /// free failures in the window (at exactly that many its next attempt is
    /// already delayed), an IP bucket with no attempt and no success in it. Live keys are never evicted, so a flood cannot reset a backoff
    /// or reopen an exhausted IP. When a pool holds only live keys, a new
    /// email is not tracked but waits the maximum delay (it is never
    /// refused); a new IP is counted in its aggregate (IPv4 /24, IPv6 /48),
    /// and is refused with HTTP 429 only when that aggregate is over its
    /// limit or cannot be tracked either.
    pub const MAX_TRACKED_KEYS: usize = 20_000;
    /// Aggregate buckets (IPv4 /24, IPv6 /48) the IP pool reserves for peers
    /// that arrive while its host buckets are all live. Each aggregate has
    /// the per-IP limit, so one /48 that fills the host pool cannot shut out
    /// peers of other networks, and gets at most `MAX_FAILED_LOGINS_PER_IP`
    /// more attempts itself.
    pub const MAX_TRACKED_IP_AGGREGATES: usize = 1_000;
    /// Attempts remembered per email. The backoff reaches its cap well
    /// before this many failures, so older ones can be forgotten.
    const MAX_ATTEMPTS_PER_EMAIL: usize = 32;
    /// Fewest password verifications that may run at once...
    pub const MIN_VERIFICATION_SLOTS: usize = 2;
    /// ...and the most: each Argon2 verification takes ~19 MiB and hundreds
    /// of milliseconds of CPU, so a burst of logins must queue instead of
    /// spawning hundreds of them on the blocking pool.
    pub const MAX_VERIFICATION_SLOTS: usize = 16;
    /// Longest a login waits for a verification slot (after its backoff
    /// delay). Past it the attempt is given back and answered with HTTP 429.
    pub const VERIFICATION_WAIT: Duration = Duration::from_secs(10);
    /// The HTTP 429 log writes at most one line per refusal cause and IP
    /// bucket in this interval; that line reports how many identical
    /// refusals it stands for, so an attacker cannot flood the log.
    pub const REFUSAL_LOG_INTERVAL: Duration = Duration::from_secs(60);
    /// Refusal causes (with their bucket) the 429 log throttles at once.
    /// Past it, refusals of new buckets are only counted, and the count is
    /// reported with the next line written.
    pub const MAX_REFUSAL_LOG_KEYS: usize = 1_024;

    /// Password verifications allowed at once in production: twice the
    /// available CPU parallelism, within `MIN_VERIFICATION_SLOTS..=
    /// MAX_VERIFICATION_SLOTS`.
    pub fn default_verification_slots() -> usize {
        std::thread::available_parallelism()
            .map_or(MIN_VERIFICATION_SLOTS, |n| n.get().saturating_mul(2))
            .clamp(MIN_VERIFICATION_SLOTS, MAX_VERIFICATION_SLOTS)
    }

    /// A reserved login attempt: how long it must wait before the
    /// credential check, and the instant it was reserved at (so a success
    /// can give back exactly this attempt). Not `Clone`: giving it back
    /// consumes it, so an attempt is given back at most once.
    #[derive(Debug)]
    pub struct LoginPermit {
        delay: Duration,
        at: Instant,
        ip: Option<IpBucket>,
    }

    impl LoginPermit {
        /// The progressive per-email delay to await before verifying.
        pub fn delay(&self) -> Duration {
            self.delay
        }

        /// The IP bucket this attempt was counted in (`None` without a
        /// known peer address).
        pub fn charged_bucket(&self) -> Option<IpBucket> {
            self.ip
        }
    }

    /// A rate-limited group of peer addresses; displayed as a CIDR prefix.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum IpBucket {
        /// One host: an IPv4 (or IPv4-mapped) address, or an IPv6 /64 (one
        /// host usually owns a whole /64).
        Host(IpAddr),
        /// An overflow aggregate, used only for peers that arrive while the
        /// host buckets are all live: an IPv4 /24 or an IPv6 /48.
        Aggregate(IpAddr),
    }

    impl std::fmt::Display for IpBucket {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let (network, prefix) = match *self {
                IpBucket::Host(ip @ IpAddr::V4(_)) => (ip, 32),
                IpBucket::Host(ip @ IpAddr::V6(_)) => (ip, 64),
                IpBucket::Aggregate(ip @ IpAddr::V4(_)) => (ip, 24),
                IpBucket::Aggregate(ip @ IpAddr::V6(_)) => (ip, 48),
            };
            write!(f, "{network}/{prefix}")
        }
    }

    /// Why a login attempt (or, for the last two, a request to an access
    /// link) was refused with HTTP 429. Its `Display` is the logged cause: it
    /// names the IP bucket, never the email, the password or the link.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum LoginRefusal {
        /// The bucket already holds `MAX_FAILED_LOGINS_PER_IP` attempts in
        /// the window.
        IpLimit(IpBucket),
        /// The host buckets and the aggregates are all live, so the peer's
        /// aggregate cannot be tracked.
        PoolFull(IpBucket),
        /// No password-verification slot freed up within the wait.
        VerificationTimeout,
        /// The bucket already holds `MAX_LINK_REQUESTS_PER_IP` requests to
        /// the access links in the window.
        LinkLimit(IpBucket),
        /// `PoolFull`, for the access links' own buckets.
        LinkPoolFull(IpBucket),
    }

    impl std::fmt::Display for LoginRefusal {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                LoginRefusal::IpLimit(bucket) => write!(
                    f,
                    "per-IP limit: {bucket} has {MAX_FAILED_LOGINS_PER_IP} attempts in the window"
                ),
                LoginRefusal::LinkLimit(bucket) => write!(
                    f,
                    "per-IP limit: {bucket} has {MAX_LINK_REQUESTS_PER_IP} requests in the window"
                ),
                LoginRefusal::PoolFull(bucket) | LoginRefusal::LinkPoolFull(bucket) => write!(
                    f,
                    "IP pool full: every bucket is live, {bucket} cannot be tracked"
                ),
                LoginRefusal::VerificationTimeout => {
                    write!(f, "verification slot timeout: no slot freed up in time")
                }
            }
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

    /// Where a tracked key sits in its tracker's eviction indexes.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Heat {
        /// At most `cold_threshold` attempts in the window: evictable;
        /// indexed by last use.
        Cold(u64),
        /// More than `cold_threshold` attempts in the window: never evicted;
        /// indexed by the instant it turns cold (then by last use).
        Hot(Instant, u64),
    }

    /// The heat of a key with `attempts` (oldest first) and last `success`,
    /// last used at `last_use`: hot until its (`cold_threshold` + 1)-th
    /// newest attempt and its success leave the window. A `Hot` instant
    /// already past is moved to the cold index by `Tracker::settle`.
    fn heat_of(
        cold_threshold: usize,
        attempts: &VecDeque<Instant>,
        success: Option<Instant>,
        last_use: u64,
    ) -> Heat {
        let pivot = attempts
            .len()
            .checked_sub(cold_threshold + 1)
            .and_then(|index| attempts.get(index))
            .map(|at| *at + LOGIN_WINDOW);
        match pivot.max(success.map(|at| at + LOGIN_WINDOW)) {
            Some(until) => Heat::Hot(until, last_use),
            None => Heat::Cold(last_use),
        }
    }

    /// Recent attempts per key with a strict key cap. Keys are indexed by
    /// heat: cold keys by last use (expiry and eviction pop the oldest end),
    /// hot keys by the instant they turn cold (`settle` pops the earliest),
    /// so no operation scans the whole map.
    struct Tracker<K> {
        cap: usize,
        max_attempts: usize,
        cold_threshold: usize,
        entries: HashMap<K, Tracked>,
        cold: BTreeMap<u64, K>,
        hot: BTreeMap<(Instant, u64), K>,
        next_use: u64,
    }

    struct Tracked {
        attempts: VecDeque<Instant>,
        /// The latest successful login (only marked on IP buckets).
        success: Option<Instant>,
        last_use: u64,
        heat: Heat,
    }

    impl Tracked {
        /// The newest attempt or success.
        fn last_activity(&self) -> Option<Instant> {
            self.attempts.back().copied().max(self.success)
        }
    }

    impl<K: Clone + Eq + Hash> Tracker<K> {
        /// A tracker of at most `cap` keys and `max_attempts` attempts per
        /// key, where a key with more than `cold_threshold` attempts in the
        /// window is live and never evicted.
        fn new(cap: usize, max_attempts: usize, cold_threshold: usize) -> Self {
            Self {
                cap,
                max_attempts,
                cold_threshold,
                entries: HashMap::new(),
                cold: BTreeMap::new(),
                hot: BTreeMap::new(),
                next_use: 0,
            }
        }

        fn len(&self) -> usize {
            self.entries.len()
        }

        fn contains(&self, key: &K) -> bool {
            self.entries.contains_key(key)
        }

        /// Moves the keys whose hot period ended by `now` to the cold index.
        fn settle(&mut self, now: Instant) {
            while let Some(earliest) = self.hot.first_entry() {
                if earliest.key().0 > now {
                    break;
                }
                let key = earliest.remove();
                if let Some(tracked) = self.entries.get_mut(&key) {
                    tracked.heat = Heat::Cold(tracked.last_use);
                    self.cold.insert(tracked.last_use, key);
                }
            }
        }

        /// Settles the hot keys, then drops, least recently used first, the
        /// cold keys whose newest attempt (or success) left the window; stops
        /// at the first live one, so each call does amortized O(1) work.
        fn expire(&mut self, now: Instant) {
            self.settle(now);
            while let Some(oldest) = self.cold.first_entry() {
                let live = self
                    .entries
                    .get(oldest.get())
                    .and_then(Tracked::last_activity)
                    .is_some_and(|last| now.saturating_duration_since(last) < LOGIN_WINDOW);
                if live {
                    break;
                }
                let key = oldest.remove();
                self.entries.remove(&key);
            }
        }

        /// Recomputes the heat of `key` after its attempts or last use
        /// changed, and moves it to the matching index.
        fn reindex(&mut self, key: &K) {
            let Some(tracked) = self.entries.get_mut(key) else {
                return;
            };
            let heat = heat_of(
                self.cold_threshold,
                &tracked.attempts,
                tracked.success,
                tracked.last_use,
            );
            let old = std::mem::replace(&mut tracked.heat, heat);
            if old == heat {
                return;
            }
            match old {
                Heat::Cold(use_id) => {
                    self.cold.remove(&use_id);
                }
                Heat::Hot(until, use_id) => {
                    self.hot.remove(&(until, use_id));
                }
            }
            match heat {
                Heat::Cold(use_id) => {
                    self.cold.insert(use_id, key.clone());
                }
                Heat::Hot(until, use_id) => {
                    self.hot.insert((until, use_id), key.clone());
                }
            }
        }

        /// Removes `key` and its index entry.
        fn remove(&mut self, key: &K) {
            let Some(tracked) = self.entries.remove(key) else {
                return;
            };
            match tracked.heat {
                Heat::Cold(use_id) => {
                    self.cold.remove(&use_id);
                }
                Heat::Hot(until, use_id) => {
                    self.hot.remove(&(until, use_id));
                }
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

        /// When the oldest attempt of `key` leaves the window; `None` when
        /// it has none.
        fn room_at(&self, key: &K) -> Option<Instant> {
            let oldest = self.entries.get(key)?.attempts.front()?;
            Some(*oldest + LOGIN_WINDOW)
        }

        /// Records an attempt of `key` at `now` and marks the key as the
        /// most recently used. A new key at the cap first evicts the least
        /// recently used cold key; when every key is live, nothing is
        /// recorded and `false` is returned.
        fn record(&mut self, key: K, now: Instant) -> bool {
            let use_id = self.next_use;
            self.next_use += 1;
            if let Some(tracked) = self.entries.get_mut(&key) {
                tracked.last_use = use_id;
                if tracked.attempts.len() >= self.max_attempts {
                    tracked.attempts.pop_front();
                }
                tracked.attempts.push_back(now);
                self.reindex(&key);
                return true;
            }
            if self.entries.len() >= self.cap {
                self.expire(now);
            }
            while self.entries.len() >= self.cap {
                let Some((_, coldest)) = self.cold.pop_first() else {
                    return false;
                };
                self.entries.remove(&coldest);
            }
            let attempts = VecDeque::from([now]);
            let heat = heat_of(self.cold_threshold, &attempts, None, use_id);
            match heat {
                Heat::Cold(use_id) => {
                    self.cold.insert(use_id, key.clone());
                }
                Heat::Hot(until, use_id) => {
                    self.hot.insert((until, use_id), key.clone());
                }
            }
            let tracked = Tracked {
                attempts,
                success: None,
                last_use: use_id,
                heat,
            };
            self.entries.insert(key, tracked);
            true
        }

        /// Gives back the attempt of `key` recorded at `at`.
        fn refund(&mut self, key: &K, at: Instant) {
            let Some(tracked) = self.entries.get_mut(key) else {
                return;
            };
            if let Some(index) = tracked.attempts.iter().rposition(|t| *t == at) {
                tracked.attempts.remove(index);
            }
            if tracked.attempts.is_empty() && tracked.success.is_none() {
                self.remove(key);
            } else {
                self.reindex(key);
            }
        }

        /// Remembers a successful login of `key` at `at`: the key stays
        /// tracked (hot, so never evicted) until `at` leaves the window. Its
        /// attempts are untouched, so its failures keep counting.
        fn mark_success(&mut self, key: &K, at: Instant) {
            let Some(tracked) = self.entries.get_mut(key) else {
                return;
            };
            tracked.success = tracked.success.max(Some(at));
            self.reindex(key);
        }
    }

    /// Live/peak counters of running password verifications.
    #[derive(Default)]
    struct VerificationStats {
        running: AtomicUsize,
        peak: AtomicUsize,
    }

    /// The router-wide bound on concurrent password verifications.
    #[derive(Clone)]
    struct VerificationGate {
        slots: Arc<Semaphore>,
        size: usize,
        wait: Duration,
        stats: Arc<VerificationStats>,
    }

    impl VerificationGate {
        fn new(size: usize, wait: Duration) -> Self {
            let size = size.max(1);
            Self {
                slots: Arc::new(Semaphore::new(size)),
                size,
                wait,
                stats: Arc::default(),
            }
        }
    }

    /// A reserved password-verification slot (see
    /// `LoginRateLimiter::verification_slot`). It is moved into the blocking
    /// task that runs Argon2, so the slot stays taken until the hash is done
    /// even if the request is dropped meanwhile.
    pub struct VerificationSlot {
        permit: OwnedSemaphorePermit,
        stats: Arc<VerificationStats>,
    }

    impl VerificationSlot {
        /// Marks the verification as running until the returned guard drops.
        fn run(self) -> RunningVerification {
            let running = self.stats.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.stats.peak.fetch_max(running, Ordering::SeqCst);
            RunningVerification {
                stats: self.stats,
                _permit: self.permit,
            }
        }
    }

    /// A running verification; dropping it frees its slot.
    struct RunningVerification {
        stats: Arc<VerificationStats>,
        _permit: OwnedSemaphorePermit,
    }

    impl Drop for RunningVerification {
        fn drop(&mut self) {
            // Runs before the permit (a field) is released.
            self.stats.running.fetch_sub(1, Ordering::SeqCst);
        }
    }

    struct LimiterState {
        emails: Tracker<String>,
        /// Login attempts per peer.
        ips: IpBuckets,
        /// Requests to the access links per peer.
        links: IpBuckets,
    }

    /// Why [`IpBuckets::charge`] counted nothing.
    enum NoRoom {
        /// The bucket holds its limit of attempts.
        Limit(IpBucket),
        /// The bucket is new and every tracked one is live.
        PoolFull(IpBucket),
    }

    /// The attempts of each peer address against one budget.
    struct IpBuckets {
        /// Attempts a bucket admits in the window.
        limit: usize,
        /// Host buckets (`IpBucket::Host`), keyed by `ip_bucket`.
        hosts: Tracker<IpAddr>,
        /// Overflow buckets (`IpBucket::Aggregate`), keyed by `ip_aggregate`.
        aggregates: Tracker<IpAddr>,
    }

    impl IpBuckets {
        fn new(limit: usize) -> Self {
            let host_cap = MAX_TRACKED_KEYS / 2 - MAX_TRACKED_IP_AGGREGATES;
            Self {
                limit,
                hosts: Tracker::new(host_cap, limit, 0),
                aggregates: Tracker::new(MAX_TRACKED_IP_AGGREGATES, limit, 0),
            }
        }

        fn len(&self) -> usize {
            self.hosts.len() + self.aggregates.len()
        }

        fn expire(&mut self, now: Instant) {
            self.hosts.expire(now);
            self.aggregates.expire(now);
        }

        /// Counts an attempt from `ip` in its bucket. A tracked host bucket
        /// is used while under its limit. A new host is refused if its
        /// aggregate is already over the limit (so an exhausted aggregate
        /// stays refused even after host buckets free up); otherwise it gets
        /// a host bucket, or, when the host buckets are all live, is counted
        /// in its aggregate. Only when that aggregate cannot be tracked
        /// either is the pool full.
        fn charge(&mut self, ip: IpAddr, now: Instant) -> Result<IpBucket, NoRoom> {
            let host = ip_bucket(ip);
            if self.hosts.contains(&host) {
                if self.hosts.count(&host, now) >= self.limit {
                    return Err(NoRoom::Limit(IpBucket::Host(host)));
                }
                // A tracked key is always recorded.
                self.hosts.record(host, now);
                return Ok(IpBucket::Host(host));
            }
            let aggregate = ip_aggregate(ip);
            if self.aggregates.count(&aggregate, now) >= self.limit {
                return Err(NoRoom::Limit(IpBucket::Aggregate(aggregate)));
            }
            if self.hosts.record(host, now) {
                return Ok(IpBucket::Host(host));
            }
            if self.aggregates.record(aggregate, now) {
                return Ok(IpBucket::Aggregate(aggregate));
            }
            Err(NoRoom::PoolFull(IpBucket::Aggregate(aggregate)))
        }

        /// The tracker of `bucket` and its key.
        fn tracker(&mut self, bucket: IpBucket) -> (&mut Tracker<IpAddr>, IpAddr) {
            match bucket {
                IpBucket::Host(key) => (&mut self.hosts, key),
                IpBucket::Aggregate(key) => (&mut self.aggregates, key),
            }
        }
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
    /// the owner's or an attacker's own — never hands out a fresh budget. It
    /// does keep its IP bucket tracked for the window (success allowance), so
    /// that peer is still admitted while the IP pool is full of live keys.
    /// The lock is held only to update counters; the delay is awaited by the
    /// caller after releasing it. The peer IP comes from the TCP connection;
    /// `X-Forwarded-For` is consulted only when that peer is a configured
    /// trusted proxy (`NEXO_TRUSTED_PROXIES`, see `client_ip`). Memory is
    /// bounded by `MAX_TRACKED_KEYS`, whose
    /// eviction never drops a live key.
    ///
    /// The requests to the access links have their own budget per IP, with
    /// the same window and buckets, in a pool of their own of the same size
    /// (`charge_link_at`).
    ///
    /// The limiter also owns the verification slots: after its delay, an
    /// attempt waits (up to `VERIFICATION_WAIT`) for one of a few slots
    /// before the account lookup and the Argon2 check, real or dummy alike.
    #[derive(Clone)]
    pub struct LoginRateLimiter {
        state: Arc<Mutex<LimiterState>>,
        backoff: Backoff,
        verifications: VerificationGate,
        refusals: Arc<RefusalLog<LoginRefusal>>,
    }

    /// Where the lines of the refusals go: `leptos::logging::warn!` in
    /// production; tests inject a collector.
    pub type RefusalSink = Arc<dyn Fn(&str) + Send + Sync>;

    /// A throttled log of refusals, by cause: those answered with HTTP 429,
    /// and those of the origin check, which are all one cause (see
    /// `REFUSAL_LOG_INTERVAL`).
    pub struct RefusalLog<K> {
        sink: RefusalSink,
        state: Mutex<RefusalLogState<K>>,
    }

    struct RefusalLogState<K> {
        /// Per refusal (cause and bucket): when its last line was written
        /// and how many identical refusals were suppressed since.
        keys: HashMap<K, (Instant, u64)>,
        /// Refusals not logged because `keys` was full of recent keys;
        /// reported with the next line written.
        untracked: u64,
    }

    impl<K: Eq + Hash> RefusalLog<K> {
        fn new(sink: RefusalSink) -> Self {
            Self {
                sink,
                state: Mutex::new(RefusalLogState {
                    keys: HashMap::new(),
                    untracked: 0,
                }),
            }
        }

        /// Counts a refusal at `now` and writes its `line` unless one for
        /// the same cause and bucket was written within the interval. At the key
        /// cap, keys older than the interval are dropped (their suppressed
        /// count moves to `untracked`); if none is, the refusal is only
        /// counted. The sink runs outside the lock.
        pub fn note(&self, cause: K, now: Instant, line: impl FnOnce() -> String) {
            let recent = |at: Instant| now.saturating_duration_since(at) < REFUSAL_LOG_INTERVAL;
            let line = {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                let state = &mut *state;
                if state.keys.len() >= MAX_REFUSAL_LOG_KEYS && !state.keys.contains_key(&cause) {
                    let mut dropped = 0;
                    state.keys.retain(|_, (at, suppressed)| {
                        let keep = recent(*at);
                        if !keep {
                            dropped += *suppressed;
                        }
                        keep
                    });
                    state.untracked += dropped;
                }
                let room = state.keys.len() < MAX_REFUSAL_LOG_KEYS;
                let suppressed = match state.keys.get_mut(&cause) {
                    Some((at, suppressed)) if recent(*at) => {
                        *suppressed += 1;
                        None
                    }
                    Some(entry) => Some(std::mem::replace(entry, (now, 0)).1),
                    None if room => {
                        state.keys.insert(cause, (now, 0));
                        Some(0)
                    }
                    None => {
                        state.untracked += 1;
                        None
                    }
                };
                suppressed.map(|suppressed| {
                    let mut line = line();
                    if suppressed > 0 {
                        line += &format!(" ({suppressed} more since the last line)");
                    }
                    let untracked = std::mem::take(&mut state.untracked);
                    if untracked > 0 {
                        line += &format!(" ({untracked} refusals of untracked buckets not logged)");
                    }
                    line
                })
            };
            if let Some(line) = line {
                (self.sink)(&line);
            }
        }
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
        /// undelayed, then `base` doubling up to `max`); the IP limit, window,
        /// caps and verification slots are the production ones. Tests use it
        /// to keep the real sleeps short.
        pub fn with_backoff(free_failures: usize, base: Duration, max: Duration) -> Self {
            Self {
                state: Arc::new(Mutex::new(LimiterState {
                    // An email with exactly its free failures already has
                    // an armed backoff (its next attempt waits), so it must
                    // be live: cold means fewer than the free failures.
                    emails: Tracker::new(
                        MAX_TRACKED_KEYS / 2,
                        MAX_ATTEMPTS_PER_EMAIL,
                        free_failures.saturating_sub(1),
                    ),
                    ips: IpBuckets::new(MAX_FAILED_LOGINS_PER_IP),
                    links: IpBuckets::new(MAX_LINK_REQUESTS_PER_IP),
                })),
                backoff: Backoff {
                    free_failures,
                    base,
                    max,
                },
                verifications: VerificationGate::new(
                    default_verification_slots(),
                    VERIFICATION_WAIT,
                ),
                refusals: Arc::new(RefusalLog::new(Arc::new(|line: &str| {
                    leptos::logging::warn!("{line}")
                }))),
            }
        }

        /// This limiter writing its HTTP 429 log lines (and those of its
        /// `origin_log`) to `sink` instead of the server log. Call it before
        /// cloning the limiter: clones share their log. Tests use it to
        /// observe the lines.
        pub fn with_refusal_log(mut self, sink: impl Fn(&str) + Send + Sync + 'static) -> Self {
            self.refusals = Arc::new(RefusalLog::new(Arc::new(sink)));
            self
        }

        /// A log for the refusals of the origin check ([`crate::origin`]),
        /// which writes where this limiter does.
        pub fn origin_log(&self) -> RefusalLog<()> {
            RefusalLog::new(self.refusals.sink.clone())
        }

        /// Logs a refusal answered with HTTP 429 (see `REFUSAL_LOG_INTERVAL`).
        pub fn log_refusal(&self, cause: LoginRefusal) {
            self.log_refusal_at(cause, Instant::now());
        }

        /// `log_refusal` at an explicit instant (lets tests move the clock).
        pub fn log_refusal_at(&self, cause: LoginRefusal, now: Instant) {
            let what = match cause {
                LoginRefusal::LinkLimit(_) | LoginRefusal::LinkPoolFull(_) => "access link",
                _ => "login",
            };
            let line = || format!("{what} refused with HTTP 429: {cause}");
            self.refusals.note(cause, now, line);
        }

        /// This limiter with `slots` verification slots (at least one) and a
        /// `wait` for a free slot. Call it before cloning the limiter: clones
        /// share their slots. Tests use it to keep the queues short.
        pub fn with_verification_slots(mut self, slots: usize, wait: Duration) -> Self {
            self.verifications = VerificationGate::new(slots, wait);
            self
        }

        /// How many password verifications may run at once.
        pub fn verification_slots(&self) -> usize {
            self.verifications.size
        }

        /// The most password verifications seen running at once (a
        /// diagnostic; never above `verification_slots`).
        pub fn peak_verifications(&self) -> usize {
            self.verifications.stats.peak.load(Ordering::SeqCst)
        }

        /// Waits up to the configured wait for a verification slot; `None`
        /// means none freed up and the attempt must be refused (HTTP 429).
        pub async fn verification_slot(&self) -> Option<VerificationSlot> {
            let gate = &self.verifications;
            let acquire = gate.slots.clone().acquire_owned();
            let permit = tokio::time::timeout(gate.wait, acquire).await.ok()?.ok()?;
            Some(VerificationSlot {
                permit,
                stats: gate.stats.clone(),
            })
        }

        /// Keys currently tracked (emails + IP buckets + IP aggregates);
        /// never above `MAX_TRACKED_KEYS`.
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
        /// the error is why the attempt must be refused with HTTP 429: its IP
        /// bucket is over the limit, or no bucket can track it (see
        /// `MAX_TRACKED_KEYS`). An email the full email pool cannot track
        /// gets the maximum delay instead.
        pub fn acquire(
            &self,
            email: &str,
            ip: Option<IpAddr>,
        ) -> Result<LoginPermit, LoginRefusal> {
            self.acquire_at(email, ip, Instant::now())
        }

        /// `acquire` at an explicit instant (lets tests move the clock).
        pub fn acquire_at(
            &self,
            email: &str,
            ip: Option<IpAddr>,
            now: Instant,
        ) -> Result<LoginPermit, LoginRefusal> {
            let mut state = self.lock();
            state.emails.expire(now);
            state.ips.expire(now);
            let charged = ip.map(|ip| state.ips.charge(ip, now)).transpose();
            let ip = charged.map_err(|no_room| match no_room {
                NoRoom::Limit(bucket) => LoginRefusal::IpLimit(bucket),
                NoRoom::PoolFull(bucket) => LoginRefusal::PoolFull(bucket),
            })?;
            let email = email.to_owned();
            let failures = state.emails.count(&email, now);
            let delay = if state.emails.record(email, now) {
                self.backoff.delay(failures)
            } else {
                self.backoff.max
            };
            Ok(LoginPermit { delay, at: now, ip })
        }

        /// `acquire`, without the refusal cause.
        pub fn try_acquire(&self, email: &str, ip: Option<IpAddr>) -> Option<LoginPermit> {
            self.acquire(email, ip).ok()
        }

        /// `acquire_at`, without the refusal cause.
        pub fn try_acquire_at(
            &self,
            email: &str,
            ip: Option<IpAddr>,
            now: Instant,
        ) -> Option<LoginPermit> {
            self.acquire_at(email, ip, now).ok()
        }

        /// Gives back the attempt of a successful login (its email and IP
        /// slot), and nothing else, and keeps the IP bucket it was counted in
        /// tracked until the permit's instant leaves the window.
        pub fn record_success(&self, email: &str, permit: LoginPermit) {
            let mut state = self.lock();
            if let Some(bucket) = permit.ip {
                let (tracker, key) = state.ips.tracker(bucket);
                tracker.mark_success(&key, permit.at);
            }
            Self::refund(&mut state, email, permit);
        }

        /// Gives back an attempt that was never checked (no verification
        /// slot freed up), so it counts as no failure.
        pub fn give_back(&self, email: &str, permit: LoginPermit) {
            Self::refund(&mut self.lock(), email, permit);
        }

        fn refund(state: &mut LimiterState, email: &str, permit: LoginPermit) {
            state.emails.refund(&email.to_owned(), permit.at);
            if let Some(bucket) = permit.ip {
                let (tracker, key) = state.ips.tracker(bucket);
                tracker.refund(&key, permit.at);
            }
        }

        /// Counts a request from `ip` to the access links ([`super::access`])
        /// against their own budget, `MAX_LINK_REQUESTS_PER_IP`; the error is
        /// how long until there is room for one more. Nothing gives a request
        /// back, and the logins of `ip` are counted apart.
        pub fn charge_link_at(&self, ip: IpAddr, now: Instant) -> Result<(), Duration> {
            let mut state = self.lock();
            state.links.expire(now);
            let (cause, bucket) = match state.links.charge(ip, now) {
                Ok(_) => return Ok(()),
                Err(NoRoom::Limit(bucket)) => (LoginRefusal::LinkLimit(bucket), bucket),
                Err(NoRoom::PoolFull(bucket)) => (LoginRefusal::LinkPoolFull(bucket), bucket),
            };
            let (tracker, key) = state.links.tracker(bucket);
            let wait = tracker
                .room_at(&key)
                .map_or(LOGIN_WINDOW, |at| at.saturating_duration_since(now));
            drop(state);
            self.log_refusal_at(cause, now);
            Err(wait)
        }
    }

    /// The host bucket of a peer address: IPv4 (and IPv4-mapped IPv6) as is,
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

    /// The aggregate bucket of a peer address: its IPv4 /24 (a typical
    /// customer or office allocation; a /16 would lump whole ISPs together)
    /// or its IPv6 /48 (a typical site allocation).
    fn ip_aggregate(ip: IpAddr) -> IpAddr {
        match ip.to_canonical() {
            IpAddr::V6(v6) => {
                let mut segments = v6.segments();
                segments[3..].fill(0);
                IpAddr::V6(segments.into())
            }
            IpAddr::V4(v4) => {
                let mut octets = v4.octets();
                octets[3] = 0;
                IpAddr::V4(octets.into())
            }
        }
    }

    /// The request's HTTP settings (`dev` defaults when none are provided).
    fn http_settings() -> HttpSettings {
        use_context::<HttpSettings>().unwrap_or_default()
    }

    /// The client IP the login limiter keys on: the TCP peer's, when the
    /// server provides `ConnectInfo` (it does in `main`; in-process tests
    /// without it fall back to email-only limiting). Only when the peer is a
    /// trusted proxy (`NEXO_TRUSTED_PROXIES`) is `X-Forwarded-For` consulted,
    /// through `TrustedProxies::client_ip`; otherwise it is ignored.
    fn client_ip() -> Option<IpAddr> {
        let parts = use_context::<Parts>()?;
        client_ip_of(
            &parts.headers,
            &parts.extensions,
            &http_settings().trusted_proxies,
        )
    }

    /// [`client_ip`] of the request with `headers` and `extensions`.
    pub(in crate::auth) fn client_ip_of(
        headers: &HeaderMap,
        extensions: &Extensions,
        proxies: &TrustedProxies,
    ) -> Option<IpAddr> {
        let peer = extensions.get::<ConnectInfo<SocketAddr>>()?.0.ip();
        // Non-UTF-8 bytes become U+FFFD: such an entry is malformed and
        // stops the walk instead of being skipped.
        let values: Vec<String> = headers
            .get_all("x-forwarded-for")
            .iter()
            .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
            .collect();
        Some(proxies.client_ip(peer, values.iter().map(String::as_str)))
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
    pub(in crate::auth) async fn session_token() -> Result<Option<String>, ServerFnError> {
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
    /// on the current server-function response. Both carry the same
    /// attributes, `Secure` included when configured (`NEXO_COOKIE_SECURE`).
    pub(in crate::auth) fn set_cookie_header(token: &str, max_age_seconds: i64) {
        set_cookie(SESSION_COOKIE, token, "/", max_age_seconds);
    }

    /// Sets (or expires, with `max_age_seconds = 0`) the cookie `name` of
    /// `path` on the response being built, with the attributes of every
    /// cookie of Nexo. It is the only one that response sets.
    pub(in crate::auth) fn set_cookie(name: &str, value: &str, path: &str, max_age_seconds: i64) {
        let Some(options) = use_context::<ResponseOptions>() else {
            return;
        };
        let cookie = Cookie::build((name.to_string(), value.to_string()))
            .path(path.to_string())
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(http_settings().cookie_secure)
            .max_age(time::Duration::seconds(max_age_seconds))
            .build();
        if let Ok(value) = HeaderValue::from_str(&cookie.to_string()) {
            options.insert_header(SET_COOKIE, value);
        }
    }

    /// Verifies credentials inside a verification `slot` (held until the
    /// Argon2 check ends); `None` means the email/password pair is invalid.
    /// The error is uniform so login never reveals whether an email exists.
    pub async fn verify_credentials(
        pool: &PgPool,
        email: &str,
        password: &str,
        slot: VerificationSlot,
    ) -> Result<Option<Uuid>, ServerFnError> {
        let row = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, password_hash FROM users WHERE email = $1",
        )
        .bind(email)
        .fetch_optional(pool)
        .await?;

        // Argon2 is CPU-bound (hundreds of ms): run it on the blocking pool
        // so it never stalls an async worker thread. The slot moves along,
        // so it stays taken until the hash is done.
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || {
            let _running = slot.run();
            verify_password_or_dummy(row, &password)
        })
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
    /// standard 7-day expiry. Only a successful sign-in opens one, so the
    /// same statement records the account's first sign-in, once (S1 of
    /// `odd/tasks/usuarios-roles-ajustes.md`: it ends "Sin ingresar").
    /// Recording it also deletes the account's pending invitation link: an
    /// invitation is only for an account that never signed in
    /// ([`super::access`]). Runs on a pool or inside a transaction (a
    /// password chosen through an access link signs in with it).
    pub async fn create_session_row<'e>(
        executor: impl sqlx::PgExecutor<'e>,
        user_id: Uuid,
        token: &str,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "WITH first_sign_in AS ( \
                 UPDATE users SET first_sign_in_at = now() \
                 WHERE id = $2 AND first_sign_in_at IS NULL RETURNING id), \
             invitation AS ( \
                 DELETE FROM access_links \
                 WHERE user_id IN (SELECT id FROM first_sign_in) \
                   AND purpose = 'invitation') \
             INSERT INTO sessions (token_hash, user_id, expires_at) \
             VALUES ($1, $2, now() + interval '7 days')",
        )
        .bind(hash_token(token))
        .bind(user_id)
        .execute(executor)
        .await?;
        Ok(())
    }

    /// Whether an account may sign in, given `e`, its own legajo joined
    /// only within the account's tenant (`LEFT JOIN employees e ON e.id =
    /// u.employee_id AND e.tenant_id = u.tenant_id`): no legajo, or one that
    /// is not inactive (S11). The session lookup and the guard that keeps a
    /// company with an admin who can sign in share it.
    pub const LEGAJO_ALLOWS_SIGN_IN: &str = "e.status IS DISTINCT FROM 'inactive'";

    /// Resolves the user behind a session token, or `None` when the token is
    /// unknown or expired, or the user's legajo is inactive (S11 of
    /// `odd/tasks/vacaciones-cierre.md`): all of them behave exactly like
    /// signed out. Every guard goes through here, in one query.
    pub async fn session_user_by_token(
        pool: &PgPool,
        token: &str,
    ) -> Result<Option<AuthUser>, ServerFnError> {
        type Row = (
            Uuid,
            Uuid,
            String,
            String,
            Option<Uuid>,
            Option<String>,
            Option<String>,
        );
        // Only the user's own tenant's legajo: a link to another tenant's
        // employee (no composite FK prevents one) resolves to no employee
        // at all, neither id nor name nor status.
        let row = sqlx::query_as::<_, Row>(&format!(
            "SELECT u.id, u.tenant_id, u.email, u.role, e.id, e.first_name, e.last_name \
             FROM sessions s \
             JOIN users u ON u.id = s.user_id \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE s.token_hash = $1 AND s.expires_at > now() \
               AND {LEGAJO_ALLOWS_SIGN_IN}"
        ))
        .bind(hash_token(token))
        .fetch_optional(pool)
        .await?;

        let Some((id, tenant_id, email, role_str, employee_id, first, last)) = row else {
            return Ok(None);
        };
        let Some(role) = Role::from_db(&role_str) else {
            return Ok(None);
        };
        let employee_full_name = first
            .zip(last)
            .map(|(first, last)| format!("{first} {last}"));

        Ok(Some(AuthUser {
            id,
            tenant_id,
            email,
            role,
            employee_id,
            employee_full_name,
        }))
    }

    /// Whether `user_id`'s own legajo is inactive. An account without a
    /// legajo (or linked to another tenant's) is never inactive.
    pub async fn legajo_is_inactive(pool: &PgPool, user_id: Uuid) -> Result<bool, ServerFnError> {
        let inactive: Option<bool> = sqlx::query_scalar(
            "SELECT e.status = 'inactive' FROM users u \
             JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.id = $1",
        )
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        Ok(inactive == Some(true))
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

    /// The HTTP 429 answer of a refused login attempt; logs its cause (the IP
    /// bucket at most, never the email or password) through the limiter.
    fn too_many_attempts(limiter: &LoginRateLimiter, cause: LoginRefusal) -> ServerFnError {
        limiter.log_refusal(cause);
        if let Some(options) = use_context::<ResponseOptions>() {
            options.set_status(StatusCode::TOO_MANY_REQUESTS);
        }
        ServerFnError::new(TOO_MANY_ATTEMPTS)
    }

    /// The request's login rate limiter.
    pub(in crate::auth) fn login_limiter() -> Result<LoginRateLimiter, ServerFnError> {
        use_context::<LoginRateLimiter>()
            .ok_or_else(|| ServerFnError::new("internal: no LoginRateLimiter in context"))
    }

    /// Checks `password` as a login attempt of the account `email` (already
    /// normalized): the account and its attempt, for the caller to give back
    /// ([`LoginRateLimiter::record_success`]), or `None`, the attempt
    /// staying charged, when they do not match. A peer IP over its limit
    /// gets HTTP 429; otherwise the attempt first waits out its per-email
    /// delay (if any), then for a verification slot (HTTP 429 and the
    /// attempt given back if none frees up in time), and is verified.
    pub(in crate::auth) async fn attempt(
        pool: &PgPool,
        limiter: &LoginRateLimiter,
        email: &str,
        password: &str,
    ) -> Result<Option<(Uuid, LoginPermit)>, ServerFnError> {
        // No real account has such an email; rejecting it before the limiter
        // keeps the limiter's keys bounded.
        if email.len() > MAX_LOGIN_EMAIL_LEN {
            return Ok(None);
        }
        let permit = limiter
            .acquire(email, client_ip())
            .map_err(|cause| too_many_attempts(limiter, cause))?;
        // The limiter lock is already released: the delay runs on the tokio
        // timer and never blocks a worker thread or other logins.
        if !permit.delay().is_zero() {
            tokio::time::sleep(permit.delay()).await;
        }
        // Same path for known and unknown emails: the slot is taken before
        // the account lookup.
        let Some(slot) = limiter.verification_slot().await else {
            limiter.give_back(email, permit);
            return Err(too_many_attempts(
                limiter,
                LoginRefusal::VerificationTimeout,
            ));
        };
        let user = verify_credentials(pool, email, password, slot).await?;
        Ok(user.map(|user| (user, permit)))
    }

    /// Verifies credentials ([`attempt`]) and opens a new session. `email`
    /// must already be normalized; an overlong one gets the generic error.
    pub async fn create_session(email: &str, password: &str) -> Result<(), ServerFnError> {
        let pool = pool().await?;
        let limiter = login_limiter()?;
        let Some((user_id, permit)) = attempt(&pool, &limiter, email, password).await? else {
            return Err(ServerFnError::new(INVALID_CREDENTIALS));
        };
        // Only now, with the password verified: whoever does not know it
        // gets the generic error above, same query and same Argon2 cost,
        // so the legajo status never leaks. A deactivated account opens no
        // session and keeps the attempt charged (no refund, no success
        // mark): it counts as a failed login for the email and the IP.
        if legajo_is_inactive(&pool, user_id).await? {
            return Err(ServerFnError::new(ACCOUNT_DEACTIVATED));
        }
        limiter.record_success(email, permit);
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await?;
        // Housekeeping only: a failed purge must not fail a verified login.
        if let Err(e) = purge_expired_sessions(&pool).await {
            leptos::logging::error!("purging expired sessions failed: {e}");
        }
        set_cookie_header(&token, SESSION_TTL_SECONDS);
        Ok(())
    }

    /// Who [`require_page_session`] found signed in, in the extensions of
    /// the page's request.
    #[derive(Clone)]
    struct PageUser(AuthUser);

    /// What a page answers while its session cannot be looked up.
    const UNAVAILABLE: &str = "No pudimos atender el pedido. Probá de nuevo en un momento.";

    /// The page that says only `text` (one of the server's own sentences:
    /// it is not escaped), for a request answered before any page renders.
    fn notice_page(text: &str) -> Html<String> {
        Html(format!(
            "<!DOCTYPE html><html lang=\"es\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <title>Nexo</title></head><body><p>{text}</p></body></html>"
        ))
    }

    /// Whether a browser asks for a page or posts a form itself: the
    /// client's own calls accept no HTML.
    pub(crate) fn accepts_html(headers: &HeaderMap) -> bool {
        headers
            .get(ACCEPT)
            .and_then(|accept| accept.to_str().ok())
            .is_some_and(|accept| accept.contains("text/html"))
    }

    /// A middleware's refusal of the request with `headers`: `text` in a
    /// page, or as a server function answers it to the client's own calls,
    /// which show it like any other refusal.
    pub(crate) fn refusal(headers: &HeaderMap, status: StatusCode, text: &str) -> Response {
        if accepts_html(headers) {
            return (status, notice_page(text)).into_response();
        }
        let plain = [(CONTENT_TYPE, "text/plain; charset=utf-8")];
        let error: ServerFnError = ServerFnError::new(text);
        (status, plain, error.ser()).into_response()
    }

    /// Whether `path` is in a tree only signed-in people open.
    fn needs_session(path: &str) -> bool {
        ["/panel", "/admin"].iter().any(|tree| {
            path.strip_prefix(tree)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }

    /// Middleware of the pages: a request for one of `/panel` or `/admin`
    /// without a live session is answered 302 to `/acceso` before anything
    /// renders. The guards inside the pages (`WithAuth`, the console's gate)
    /// redirect while rendering, when the response may have started; they
    /// stay as the second line, and still decide who sees what.
    ///
    /// A failed lookup (the database is down, the pool timed out) says
    /// nothing about the session: it is logged and answered 503, so an
    /// outage never reads as everybody signing out.
    ///
    /// It adds no query: the page's own server functions read the user found
    /// here ([`current_user_from_session`]) instead of looking it up again.
    pub async fn require_page_session(
        State(pool): State<PgPool>,
        jar: CookieJar,
        mut request: Request,
        next: Next,
    ) -> Response {
        if !needs_session(request.uri().path()) {
            return next.run(request).await;
        }
        let user = match jar.get(SESSION_COOKIE) {
            Some(cookie) => session_user_by_token(&pool, cookie.value()).await,
            None => Ok(None),
        };
        let user = match user {
            Ok(Some(user)) => user,
            Ok(None) => return (StatusCode::FOUND, [(LOCATION, "/acceso")]).into_response(),
            Err(e) => {
                leptos::logging::error!("looking up the session of a page failed: {e}");
                return (StatusCode::SERVICE_UNAVAILABLE, notice_page(UNAVAILABLE)).into_response();
            }
        };
        request.extensions_mut().insert(PageUser(user));
        next.run(request).await
    }

    /// Resolves the user behind the current session cookie, if valid. Inside
    /// a page it is the one [`require_page_session`] already found.
    pub async fn current_user_from_session() -> Result<Option<AuthUser>, ServerFnError> {
        let page_user =
            use_context::<Parts>().and_then(|parts| parts.extensions.get::<PageUser>().cloned());
        if let Some(PageUser(user)) = page_user {
            return Ok(Some(user));
        }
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
            limiter.record_success("w@x.test", permit.unwrap());
        }

        /// Asserts the tracker's indexes match its entries and its caps hold.
        fn assert_consistent<K: Clone + Eq + Hash + std::fmt::Debug>(tracker: &Tracker<K>) {
            assert_eq!(
                tracker.entries.len(),
                tracker.cold.len() + tracker.hot.len(),
                "index desync"
            );
            for (use_id, key) in &tracker.cold {
                let heat = tracker.entries.get(key).map(|tracked| tracked.heat);
                assert_eq!(heat, Some(Heat::Cold(*use_id)), "{key:?}");
            }
            for ((until, use_id), key) in &tracker.hot {
                let heat = tracker.entries.get(key).map(|tracked| tracked.heat);
                assert_eq!(heat, Some(Heat::Hot(*until, *use_id)), "{key:?}");
            }
            for tracked in tracker.entries.values() {
                let use_id = match tracked.heat {
                    Heat::Cold(use_id) | Heat::Hot(_, use_id) => use_id,
                };
                assert_eq!(use_id, tracked.last_use);
                assert!(tracked.attempts.len() <= tracker.max_attempts);
            }
            assert!(tracker.len() <= tracker.cap);
        }

        /// A tiny deterministic PRNG (no `rand` dependency in tests).
        struct Lcg(u64);

        impl Lcg {
            fn next(&mut self) -> u64 {
                self.0 = self
                    .0
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                self.0 >> 33
            }
        }

        #[test]
        fn tracker_indexes_stay_consistent_under_random_operations() {
            let base = Instant::now();
            for seed in 1..40u64 {
                let mut rng = Lcg(seed);
                let mut tracker: Tracker<u32> = Tracker::new(8, 4, 1);
                let mut recorded: Vec<(u32, Instant)> = Vec::new();
                let mut secs = 0u64;
                for _ in 0..20_000 {
                    let now = base + Duration::from_secs(secs);
                    match rng.next() % 6 {
                        0 | 1 => {
                            let key = (rng.next() % 20) as u32;
                            if tracker.record(key, now) {
                                recorded.push((key, now));
                            }
                        }
                        2 if !recorded.is_empty() => {
                            let index = (rng.next() as usize) % recorded.len();
                            let (key, at) = recorded.swap_remove(index);
                            tracker.refund(&key, at);
                        }
                        3 => tracker.expire(now),
                        4 => {
                            let key = (rng.next() % 20) as u32;
                            tracker.mark_success(&key, now);
                        }
                        _ => {
                            let key = (rng.next() % 20) as u32;
                            tracker.count(&key, now);
                        }
                    }
                    assert_consistent(&tracker);
                    secs += rng.next() % 120;
                }
            }
        }

        #[test]
        fn tracker_never_drops_a_live_key() {
            // Random operations; a live key (more than `cold_threshold`
            // attempts, or a success, in the window) must survive each one
            // except its own refund, and `record` may refuse only when every
            // tracked key is live.
            let base = Instant::now();
            for seed in 1..60u64 {
                let mut rng = Lcg(seed);
                let threshold = (seed % 3) as usize;
                let mut tracker: Tracker<u32> = Tracker::new(6, 8, threshold);
                let mut recorded: Vec<(u32, Instant)> = Vec::new();
                let mut secs = 0u64;
                for step in 0..20_000 {
                    let now = base + Duration::from_secs(secs);
                    let in_window =
                        |at: &Instant| now.saturating_duration_since(*at) < LOGIN_WINDOW;
                    let live: Vec<u32> = tracker
                        .entries
                        .iter()
                        .filter(|(_, t)| {
                            t.attempts.iter().filter(|at| in_window(at)).count() > threshold
                                || t.success.is_some_and(|at| in_window(&at))
                        })
                        .map(|(key, _)| *key)
                        .collect();
                    let mut refunded = None;
                    match rng.next() % 6 {
                        0 | 1 => {
                            let key = (rng.next() % 16) as u32;
                            if tracker.record(key, now) {
                                recorded.push((key, now));
                            } else {
                                let context = format!("seed {seed} step {step}");
                                assert_eq!(live.len(), tracker.len(), "{context}: refused");
                            }
                        }
                        2 if !recorded.is_empty() => {
                            let index = (rng.next() as usize) % recorded.len();
                            let (key, at) = recorded.swap_remove(index);
                            tracker.refund(&key, at);
                            refunded = Some(key);
                        }
                        3 => tracker.expire(now),
                        4 => tracker.mark_success(&((rng.next() % 16) as u32), now),
                        _ => {
                            tracker.count(&((rng.next() % 16) as u32), now);
                        }
                    }
                    for key in live.into_iter().filter(|key| Some(*key) != refunded) {
                        assert!(tracker.contains(&key), "seed {seed} step {step}: {key}");
                    }
                    assert_consistent(&tracker);
                    secs += rng.next() % 90;
                }
            }
        }

        #[test]
        fn concurrent_aggregate_admits_exactly_its_limit_even_after_poison() {
            let limiter = LoginRateLimiter::default();
            let now = Instant::now();
            for i in 0..(MAX_TRACKED_KEYS / 2 - MAX_TRACKED_IP_AGGREGATES) as u32 {
                let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
                limiter.try_acquire_at("f@x.test", Some(ip), now).unwrap();
            }
            let v6 = |net: u16, subnet: u16| {
                IpAddr::V6(std::net::Ipv6Addr::new(
                    0x2001, 0xdb8, net, subnet, 0, 0, 0, 1,
                ))
            };
            // 64 new /64s of one /48 at once, with the host pool full.
            let granted = Arc::new(AtomicUsize::new(0));
            let handles: Vec<_> = (0..64u16)
                .map(|subnet| {
                    let limiter = limiter.clone();
                    let granted = granted.clone();
                    std::thread::spawn(move || {
                        let email = format!("u{subnet}@x.test");
                        if limiter
                            .try_acquire(&email, Some(v6(0x55, subnet)))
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
            let poisoner = limiter.clone();
            let _ = std::thread::spawn(move || {
                let _guard = poisoner.state.lock().unwrap();
                panic!("poison the limiter lock");
            })
            .join();
            assert!(limiter.state.is_poisoned());
            let refusal = limiter.acquire("z@x.test", Some(v6(0x55, 500)));
            assert!(matches!(
                refusal,
                Err(LoginRefusal::IpLimit(IpBucket::Aggregate(_)))
            ));
            assert!(limiter.acquire("z@x.test", Some(v6(0x56, 1))).is_ok());
        }

        #[test]
        fn concurrent_mixed_operations_at_the_cap_keep_indexes_consistent() {
            let limiter = LoginRateLimiter::default();
            let handles: Vec<_> = (0..16u64)
                .map(|thread| {
                    let limiter = limiter.clone();
                    std::thread::spawn(move || {
                        let mut rng = Lcg(thread + 7);
                        for _ in 0..4_000 {
                            let email = format!("{}@x.test", rng.next() % 15_000);
                            let n = rng.next() as u32 % 14_000;
                            let ip = IpAddr::from([10, (n >> 16) as u8, (n >> 8) as u8, n as u8]);
                            if let Some(permit) = limiter.try_acquire(&email, Some(ip)) {
                                if rng.next().is_multiple_of(3) {
                                    limiter.record_success(&email, permit);
                                }
                            }
                        }
                    })
                })
                .collect();
            for handle in handles {
                handle.join().unwrap();
            }
            let state = limiter.lock();
            assert_consistent(&state.emails);
            assert_consistent(&state.ips.hosts);
            assert_consistent(&state.ips.aggregates);
            assert!(state.emails.len() <= MAX_TRACKED_KEYS / 2);
            assert!(state.ips.len() <= MAX_TRACKED_KEYS / 2);
        }

        #[test]
        fn a_success_refunds_one_attempt_even_with_equal_instants() {
            // All 20 attempts share one instant; the success (which consumes
            // its permit, so it cannot be refunded twice) gives back one.
            let limiter = LoginRateLimiter::default();
            let now = Instant::now();
            let ip: IpAddr = "192.0.2.200".parse().unwrap();
            for _ in 0..19 {
                limiter.try_acquire_at("v@x.test", Some(ip), now).unwrap();
            }
            let ok = limiter.try_acquire_at("v@x.test", Some(ip), now).unwrap();
            limiter.record_success("v@x.test", ok);
            // 19 attempts still count per IP: exactly one more is allowed.
            assert!(limiter.try_acquire_at("w@x.test", Some(ip), now).is_some());
            assert!(limiter.try_acquire_at("w@x.test", Some(ip), now).is_none());
            let state = limiter.lock();
            assert_consistent(&state.emails);
            assert_consistent(&state.ips.hosts);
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

/// Wraps protected panel pages: resolves the session (with the brand of its
/// organization, in the same call: [`panel_session`]), redirects to
/// `/acceso` when signed out, and renders the panel shell otherwise.
#[component]
pub fn WithAuth(children: ChildrenFn) -> impl IntoView {
    view! {
        <Await future=panel_session() blocking=true let:session>
            {match session.clone() {
                Ok(Some((user, brand, held))) => view! {
                    <PanelShell user brand held>{children()}</PanelShell>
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
                                        {refusal_text(e)}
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
        create_session_row, default_verification_slots, delete_session_row, hash_password,
        legajo_is_inactive, purge_expired_sessions, session_user_by_token, verify_credentials,
        IpBucket, LoginRateLimiter, LoginRefusal, FREE_FAILED_LOGINS_PER_EMAIL, LOGIN_BACKOFF_BASE,
        LOGIN_BACKOFF_MAX, LOGIN_WINDOW, MAX_FAILED_LOGINS_PER_IP, MAX_REFUSAL_LOG_KEYS,
        MAX_TRACKED_IP_AGGREGATES, MAX_TRACKED_KEYS, MAX_VERIFICATION_SLOTS,
        MIN_VERIFICATION_SLOTS, REFUSAL_LOG_INTERVAL, VERIFICATION_WAIT,
    };
    use super::Role;
    use crate::tenant::DEMO_ORG_ID;
    use argon2::PasswordVerifier;
    use std::collections::HashMap;
    use std::net::{IpAddr, Ipv6Addr};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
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

    /// `verify_credentials` inside a slot of a fresh production limiter.
    async fn verify(
        pool: &sqlx::PgPool,
        email: &str,
        password: &str,
    ) -> Result<Option<Uuid>, leptos::prelude::ServerFnError> {
        let slot = LoginRateLimiter::default()
            .verification_slot()
            .await
            .expect("a free slot");
        verify_credentials(pool, email, password, slot).await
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
        limiter.record_success("v@nexo.dev", ok);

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

        // Distinct emails from distinct IPs, all inside the window: once the
        // host buckets are all live, new IPs are counted in their /24, which
        // admits the per-IP limit and refuses the rest.
        let limiter = LoginRateLimiter::default();
        let host_cap = (MAX_TRACKED_KEYS / 2 - MAX_TRACKED_IP_AGGREGATES) as u32;
        let mut per_aggregate: HashMap<u32, usize> = HashMap::new();
        for i in 0..(MAX_TRACKED_KEYS as u32 + 2_000) {
            let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
            let permit = limiter.try_acquire_at(&format!("{i}@x.test"), Some(ip), now);
            let expected = i < host_cap || {
                let counted = per_aggregate.entry(i >> 8).or_default();
                *counted += 1;
                *counted <= MAX_FAILED_LOGINS_PER_IP
            };
            assert_eq!(permit.is_some(), expected, "attempt {i}");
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

    #[test]
    fn email_flood_does_not_reset_a_targets_backoff() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        for _ in 0..12 {
            limiter.try_acquire_at("target@x.test", None, now).unwrap();
        }
        let before = limiter.try_acquire_at("target@x.test", None, now);
        assert_eq!(before.map(|p| p.delay()), Some(LOGIN_BACKOFF_MAX));

        // A pool's worth of junk emails (one failure each, so cold keys).
        for i in 0..(MAX_TRACKED_KEYS / 2) {
            let junk = limiter.try_acquire_at(&format!("junk{i}@x.test"), None, now);
            assert!(junk.is_some(), "an email is never refused");
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS / 2);
        }

        let after = limiter.try_acquire_at("target@x.test", None, now);
        assert_eq!(
            after.map(|p| p.delay()),
            Some(LOGIN_BACKOFF_MAX),
            "the flood evicted the target's live key"
        );
    }

    #[test]
    fn email_flood_does_not_reset_a_key_at_the_free_boundary() {
        // An email with exactly its free failures has an armed backoff (its
        // next attempt waits), and so does the first key past them: a pool's
        // worth of junk emails must evict neither.
        let now = Instant::now();
        for (failures, next_delay) in [
            (FREE_FAILED_LOGINS_PER_EMAIL, LOGIN_BACKOFF_BASE),
            (FREE_FAILED_LOGINS_PER_EMAIL + 1, LOGIN_BACKOFF_BASE * 2),
        ] {
            let limiter = LoginRateLimiter::default();
            for _ in 0..failures {
                limiter.try_acquire_at("t@x.test", None, now).unwrap();
            }
            for i in 0..MAX_TRACKED_KEYS / 2 {
                let junk = limiter.try_acquire_at(&format!("j{i}@x.test"), None, now);
                assert!(junk.is_some(), "an email is never refused");
            }
            let next = limiter.try_acquire_at("t@x.test", None, now).unwrap();
            assert_eq!(next.delay(), next_delay, "after {failures} failures");
        }
    }

    #[test]
    fn ip_flood_does_not_reopen_an_exhausted_ip() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let exhausted: IpAddr = "2001:db8:ffff:1::1".parse().unwrap();
        for i in 0..MAX_FAILED_LOGINS_PER_IP {
            limiter
                .try_acquire_at(&format!("a{i}@x.test"), Some(exhausted), now)
                .unwrap();
        }
        assert!(limiter
            .try_acquire_at("a@x.test", Some(exhausted), now)
            .is_none());

        // A pool's worth of other /64 buckets, one attempt each.
        for i in 0..(MAX_TRACKED_KEYS / 2) as u32 {
            let ip = IpAddr::V6(std::net::Ipv6Addr::new(
                0x2001,
                0xdb8,
                (i >> 16) as u16,
                i as u16,
                0,
                0,
                0,
                1,
            ));
            limiter.try_acquire_at("s@x.test", Some(ip), now);
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }

        assert!(
            limiter
                .try_acquire_at("a@x.test", Some(exhausted), now)
                .is_none(),
            "the flood evicted the exhausted IP's key"
        );
    }

    #[test]
    fn full_email_pool_delays_new_emails_at_the_cap_without_refusing() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        // Fill the email pool with live keys: each one past its free failures.
        for i in 0..(MAX_TRACKED_KEYS / 2) {
            let email = format!("live{i}@x.test");
            for _ in 0..=FREE_FAILED_LOGINS_PER_EMAIL {
                limiter.try_acquire_at(&email, None, now).unwrap();
            }
        }
        assert_eq!(limiter.tracked_keys(), MAX_TRACKED_KEYS / 2);

        // A new email is never refused, but waits the maximum delay (it
        // cannot be tracked, so it cannot earn free attempts either).
        for _ in 0..3 {
            let permit = limiter.try_acquire_at("new@x.test", None, now);
            assert_eq!(permit.map(|p| p.delay()), Some(LOGIN_BACKOFF_MAX));
        }
        assert_eq!(limiter.tracked_keys(), MAX_TRACKED_KEYS / 2);
        // The live keys keep their own backoff.
        let live = limiter.try_acquire_at("live0@x.test", None, now).unwrap();
        assert_eq!(live.delay(), LOGIN_BACKOFF_BASE * 2);

        // Once the window passes, the pool frees up again.
        let later = limiter
            .try_acquire_at("new@x.test", None, now + LOGIN_WINDOW)
            .unwrap();
        assert_eq!(later.delay(), Duration::ZERO);
    }

    /// `2001:db8:<net>:<subnet>::1`: `net` picks the /48, `subnet` the /64.
    fn v6(net: u16, subnet: u16) -> IpAddr {
        IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, net, subnet, 0, 0, 0, 1))
    }

    #[test]
    fn full_ip_pool_aggregates_new_ipv4_peers_by_24() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let try_ip = |ip: IpAddr, at: Instant| limiter.try_acquire_at("n@x.test", Some(ip), at);
        let ip = |i: u32| IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
        // Every tracked IP holds a failure inside the window: all live.
        for i in 0..(MAX_TRACKED_KEYS / 2) as u32 {
            limiter.try_acquire_at(&format!("{i}@x.test"), Some(ip(i)), now);
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        // A new IPv4 peer is admitted, counted with its /24 neighbours in
        // one aggregate that has the per-IP limit.
        for host in 1..=MAX_FAILED_LOGINS_PER_IP as u8 {
            let peer = IpAddr::from([198, 51, 100, host]);
            assert!(try_ip(peer, now).is_some(), "new peer {peer}");
        }
        assert!(try_ip(IpAddr::from([198, 51, 100, 200]), now).is_none());
        // Tracked IPs under their limit keep working.
        assert!(try_ip(ip(0), now).is_some());
        // A 429 for a full pool remains only when no aggregate can be
        // tracked: a pool's worth of /24s, one attempt each.
        for i in 0..(MAX_TRACKED_KEYS / 2) as u32 {
            try_ip(IpAddr::from([100, 64 + (i >> 8) as u8, i as u8, 1]), now);
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        let new_ip = IpAddr::from([203, 0, 113, 1]);
        assert!(
            try_ip(new_ip, now).is_none(),
            "no aggregate can be tracked: refused"
        );
        // Once the window passes, new buckets are admitted again.
        assert!(try_ip(new_ip, now + LOGIN_WINDOW).is_some());
    }

    #[test]
    fn full_ip_pool_aggregates_new_ipv6_peers_by_48() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let try_ip = |ip: IpAddr| limiter.try_acquire_at("s@x.test", Some(ip), now);
        // One attacker /48 fills the IP pool with live /64 buckets (and
        // spends its own overflow aggregate).
        for subnet in 0..(MAX_TRACKED_KEYS / 2) as u16 {
            try_ip(v6(0xa, subnet));
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        assert!(try_ip(v6(0xa, 0xffff)).is_none(), "its /48 is spent");
        // A legit new /64 in another /48 is still admitted...
        assert!(try_ip(v6(0xb, 1)).is_some(), "legit /64 refused");
        // ...sharing one aggregate budget with the rest of its /48.
        for subnet in 2..=MAX_FAILED_LOGINS_PER_IP as u16 {
            assert!(try_ip(v6(0xb, subnet)).is_some(), "/64 {subnet}");
        }
        assert!(try_ip(v6(0xb, 0x100)).is_none());
        // A tracked /64 keeps its own budget.
        assert!(try_ip(v6(0xa, 0)).is_some());
        assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
    }

    #[test]
    fn an_exhausted_aggregate_stays_refused() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let later = now + Duration::from_secs(60);
        let try_ip = |ip: IpAddr, at: Instant| limiter.try_acquire_at("a@x.test", Some(ip), at);
        // Live IPv4 hosts fill the IP pool.
        for i in 0..(MAX_TRACKED_KEYS / 2) as u32 {
            let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
            try_ip(ip, now);
        }
        // A minute later, an attacker /48 spends its aggregate.
        for subnet in 0..MAX_FAILED_LOGINS_PER_IP as u16 {
            assert!(try_ip(v6(0xc, subnet), later).is_some(), "/64 {subnet}");
        }
        assert!(try_ip(v6(0xc, 0x100), later).is_none());
        // A flood of other /48s (one attempt each) cannot evict it.
        for net in 0..(MAX_TRACKED_KEYS / 2) as u16 {
            try_ip(v6(0x2000 + net, 1), later);
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        assert!(try_ip(v6(0xc, 0x101), later).is_none());
        // Once the hosts leave the window the host pool has room again, but
        // the spent /48 keeps refusing new /64s until its own window ends.
        assert!(try_ip(v6(0xc, 0x102), now + LOGIN_WINDOW).is_none());
        assert!(try_ip(v6(0xc, 0x103), later + LOGIN_WINDOW).is_some());
    }

    #[test]
    fn an_ip_with_a_recent_success_is_admitted_when_the_pool_is_full() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let try_ip = |ip: IpAddr| limiter.try_acquire_at("u@x.test", Some(ip), now);
        // X signs in at its first attempt, before the pool fills.
        let x = v6(0xd, 1);
        let ok = try_ip(x).unwrap();
        limiter.record_success("u@x.test", ok);
        // Y fails 19 times, then signs in.
        let y = v6(0xd, 2);
        for _ in 0..MAX_FAILED_LOGINS_PER_IP - 1 {
            try_ip(y).unwrap();
        }
        let ok = try_ip(y).unwrap();
        limiter.record_success("u@x.test", ok);
        // The rest of their /48 fills the pool and spends its aggregate.
        for subnet in 3..(MAX_TRACKED_KEYS / 2 + 3) as u16 {
            try_ip(v6(0xd, subnet));
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        assert!(try_ip(v6(0xd, 0xffff)).is_none(), "their /48 is spent");
        // X is still admitted: its success keeps its bucket tracked.
        assert!(try_ip(x).is_some(), "a recent success was refused");
        // So is Y, but with no fresh budget: its 19 failures still count.
        assert!(try_ip(y).is_some());
        assert!(try_ip(y).is_none());
    }

    #[test]
    fn an_aggregate_with_a_recent_success_stays_tracked_when_full() {
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let try_ip = |ip: IpAddr| limiter.try_acquire_at("u@x.test", Some(ip), now);
        for i in 0..(MAX_TRACKED_KEYS / 2) as u32 {
            try_ip(IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]));
        }
        // Z arrives with the host pool full (counted in its /48) and signs in.
        let z = v6(0xe, 1);
        let ok = try_ip(z).expect("a new /48 is aggregated");
        limiter.record_success("u@x.test", ok);
        // A flood of other /48s fills the aggregates too.
        for net in 0..(MAX_TRACKED_KEYS / 2) as u16 {
            try_ip(v6(0x2000 + net, 1));
            assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
        }
        assert!(try_ip(v6(0x1, 1)).is_none(), "no aggregate can be tracked");
        // Z's aggregate kept its success, so Z is still admitted.
        assert!(try_ip(z).is_some(), "a recent success was refused");
    }

    #[test]
    fn aggregate_success_and_full_pool_refusals() {
        let now = Instant::now();
        let fill_hosts = |limiter: &LoginRateLimiter| {
            for i in 0..(MAX_TRACKED_KEYS / 2 - MAX_TRACKED_IP_AGGREGATES) as u32 {
                let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
                limiter.try_acquire_at("f@x.test", Some(ip), now).unwrap();
            }
        };
        let limiter = LoginRateLimiter::default();
        fill_hosts(&limiter);
        let acquire = |ip: IpAddr| limiter.acquire_at("a@x.test", Some(ip), now);
        // An aggregate with 19 failures and then a success: the success
        // gives back only its own attempt, so exactly one more is admitted.
        for subnet in 0..19u16 {
            acquire(v6(0x42, subnet)).unwrap();
        }
        let ok = acquire(v6(0x42, 19)).unwrap();
        let net48 = "2001:db8:42::".parse().unwrap();
        assert_eq!(ok.charged_bucket(), Some(IpBucket::Aggregate(net48)));
        limiter.record_success("a@x.test", ok);
        assert!(acquire(v6(0x42, 20)).is_ok());
        let refusal = acquire(v6(0x42, 21)).unwrap_err();
        assert_eq!(refusal, LoginRefusal::IpLimit(IpBucket::Aggregate(net48)));

        // With every aggregate live, a peer of a tracked aggregate is still
        // admitted; only peers of untracked aggregates get `PoolFull`.
        acquire(v6(0x43, 1)).unwrap();
        for net in 0..MAX_TRACKED_IP_AGGREGATES as u16 {
            let _ = acquire(v6(0x3000 + net, 1));
        }
        assert!(acquire(v6(0x43, 2)).is_ok(), "tracked aggregate refused");
        for ip in [v6(0x9999, 2), IpAddr::from([8, 8, 8, 8])] {
            let refusal = acquire(ip).unwrap_err();
            assert!(matches!(refusal, LoginRefusal::PoolFull(_)), "{refusal}");
        }

        // A host that signed in and then spent its limit stays refused.
        let fresh = LoginRateLimiter::default();
        let host = IpAddr::from([192, 0, 2, 1]);
        let ok = fresh.acquire_at("o@x.test", Some(host), now).unwrap();
        fresh.record_success("o@x.test", ok);
        for _ in 0..MAX_FAILED_LOGINS_PER_IP {
            fresh.acquire_at("o@x.test", Some(host), now).unwrap();
        }
        assert!(fresh.acquire_at("o@x.test", Some(host), now).is_err());

        // With the hosts full, a new IPv4 /24 gets exactly the per-IP limit
        // and the next /24 its own.
        let fresh = LoginRateLimiter::default();
        fill_hosts(&fresh);
        for d in 0..=MAX_FAILED_LOGINS_PER_IP as u8 {
            let got = fresh.acquire_at("x@x.test", Some(IpAddr::from([198, 18, 0, d])), now);
            assert_eq!(got.is_ok(), usize::from(d) < MAX_FAILED_LOGINS_PER_IP);
        }
        let next_24 = IpAddr::from([198, 18, 1, 1]);
        assert!(fresh.acquire_at("x@x.test", Some(next_24), now).is_ok());
    }

    /// A limiter whose HTTP 429 log lines land in the returned vector.
    fn collecting_limiter() -> (LoginRateLimiter, Arc<Mutex<Vec<String>>>) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        let limiter = LoginRateLimiter::default()
            .with_refusal_log(move |line| sink.lock().unwrap().push(line.to_owned()));
        (limiter, lines)
    }

    #[test]
    fn refusal_log_is_throttled_per_cause_and_bucket() {
        let (limiter, lines) = collecting_limiter();
        let now = Instant::now();
        let host = LoginRefusal::IpLimit(IpBucket::Host(IpAddr::from([192, 0, 2, 9])));
        let other = LoginRefusal::IpLimit(IpBucket::Host(IpAddr::from([192, 0, 2, 10])));
        // A flood of identical refusals writes one line per interval...
        for _ in 0..50 {
            limiter.log_refusal_at(host, now);
        }
        // ...while another bucket and another cause get their own line.
        limiter.log_refusal_at(other, now);
        limiter.log_refusal_at(LoginRefusal::VerificationTimeout, now);
        limiter.log_refusal_at(host, now + REFUSAL_LOG_INTERVAL - ms(1));
        // The next line reports how many it stands for.
        limiter.log_refusal_at(host, now + REFUSAL_LOG_INTERVAL);
        limiter.log_refusal_at(host, now + REFUSAL_LOG_INTERVAL * 2);
        let limit = "login refused with HTTP 429: per-IP limit: 192.0.2";
        assert_eq!(
            *lines.lock().unwrap(),
            [
                format!("{limit}.9/32 has 20 attempts in the window"),
                format!("{limit}.10/32 has 20 attempts in the window"),
                "login refused with HTTP 429: verification slot timeout: no slot freed up in time"
                    .to_string(),
                format!("{limit}.9/32 has 20 attempts in the window (50 more since the last line)"),
                format!("{limit}.9/32 has 20 attempts in the window"),
            ]
        );

        // Its memory is bounded: past the cap, new buckets are only counted,
        // and the count rides along with the next line.
        let (limiter, lines) = collecting_limiter();
        let bucket = |i: u32| {
            let ip = IpAddr::from([10, (i >> 16) as u8, (i >> 8) as u8, i as u8]);
            LoginRefusal::IpLimit(IpBucket::Host(ip))
        };
        for i in 0..=MAX_REFUSAL_LOG_KEYS as u32 {
            limiter.log_refusal_at(bucket(i), now);
        }
        assert_eq!(lines.lock().unwrap().len(), MAX_REFUSAL_LOG_KEYS);
        limiter.log_refusal_at(
            LoginRefusal::VerificationTimeout,
            now + REFUSAL_LOG_INTERVAL,
        );
        assert_eq!(
            lines.lock().unwrap().last().unwrap(),
            "login refused with HTTP 429: verification slot timeout: no slot freed up in time \
             (1 refusals of untracked buckets not logged)"
        );
    }

    #[test]
    fn every_refusal_names_its_cause_without_the_email() {
        assert_eq!(MAX_TRACKED_IP_AGGREGATES, 1_000);
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let email = "secreto@x.test";
        let acquire = |ip: IpAddr| limiter.acquire_at(email, Some(ip), now);
        let v4 = |a: u8, b: u8, c: u8, d: u8| IpAddr::from([a, b, c, d]);

        // Per-IP limit of a host bucket (IPv4 /32; IPv6 /64).
        let host = v4(192, 0, 2, 9);
        for _ in 0..MAX_FAILED_LOGINS_PER_IP {
            let permit = acquire(host).unwrap();
            assert_eq!(permit.charged_bucket(), Some(IpBucket::Host(host)));
        }
        let refusal = acquire(host).unwrap_err();
        assert_eq!(refusal, LoginRefusal::IpLimit(IpBucket::Host(host)));
        assert_eq!(
            refusal.to_string(),
            "per-IP limit: 192.0.2.9/32 has 20 attempts in the window"
        );
        let net64 = "2001:db8:1:2::".parse().unwrap();
        assert_eq!(
            acquire(v6(1, 2)).unwrap().charged_bucket(),
            Some(IpBucket::Host(net64))
        );
        assert_eq!(IpBucket::Host(net64).to_string(), "2001:db8:1:2::/64");

        // Fill the host buckets, then the aggregates.
        for i in 0..(MAX_TRACKED_KEYS / 2) as u32 {
            let _ = acquire(v4(10, (i >> 16) as u8, (i >> 8) as u8, i as u8));
        }
        // Per-IP limit of an IPv6 /48 aggregate.
        let net48 = "2001:db8:a::".parse().unwrap();
        for subnet in 0..MAX_FAILED_LOGINS_PER_IP as u16 {
            let permit = acquire(v6(0xa, subnet)).unwrap();
            assert_eq!(permit.charged_bucket(), Some(IpBucket::Aggregate(net48)));
        }
        let refusal = acquire(v6(0xa, 0x100)).unwrap_err();
        assert_eq!(refusal, LoginRefusal::IpLimit(IpBucket::Aggregate(net48)));
        assert_eq!(
            refusal.to_string(),
            "per-IP limit: 2001:db8:a::/48 has 20 attempts in the window"
        );
        // Pool full: no aggregate can be tracked.
        for i in 0..MAX_TRACKED_IP_AGGREGATES as u32 {
            let _ = acquire(v4(100, 64 + (i >> 8) as u8, i as u8, 1));
        }
        let refusal = acquire(v4(203, 0, 113, 7)).unwrap_err();
        let net24 = v4(203, 0, 113, 0);
        assert_eq!(refusal, LoginRefusal::PoolFull(IpBucket::Aggregate(net24)));
        assert_eq!(
            refusal.to_string(),
            "IP pool full: every bucket is live, 203.0.113.0/24 cannot be tracked"
        );
        assert_eq!(
            LoginRefusal::VerificationTimeout.to_string(),
            "verification slot timeout: no slot freed up in time"
        );
        assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
    }

    #[test]
    fn backoff_is_latency_not_throughput() {
        // Documents the residual accepted in L22/L26: the per-email backoff
        // delays each attempt but does not cap parallel attempts; only the
        // per-IP limit does. 200 attempts on one email from 10 IPs all pass.
        let limiter = LoginRateLimiter::default();
        let now = Instant::now();
        let granted = (0..200u8)
            .filter(|i| {
                let ip = IpAddr::from([192, 0, 2, i / 20]);
                limiter.try_acquire_at("t@x.test", Some(ip), now).is_some()
            })
            .count();
        assert_eq!(granted, 200);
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
                let got = verify(&pool, email, "incorrecta").await;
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
    async fn session_name_comes_only_from_the_users_own_tenant(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await.unwrap();
        let (org_b,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        // A link to another tenant's employee (only possible via direct SQL:
        // no composite FK) resolves to no employee at all (neither id nor
        // name); the own tenant's resolves to both.
        for (tenant, first_name, expected) in [
            (DEMO_ORG_ID, "Ana", Some("Ana Bravo")),
            (org_b, "Bruno", None),
        ] {
            let (employee_id,): (Uuid,) = sqlx::query_as(
                "INSERT INTO employees \
                     (tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ($1, $2, 'Bravo', $2 || '@x.test', 'Vendedor', '2023-01-02') \
                 RETURNING id",
            )
            .bind(tenant)
            .bind(first_name)
            .fetch_one(&pool)
            .await
            .unwrap();
            sqlx::query("UPDATE users SET employee_id = $1 WHERE id = $2")
                .bind(employee_id)
                .bind(user_id)
                .execute(&pool)
                .await
                .unwrap();
            let user = session_user_by_token(&pool, &token)
                .await
                .unwrap()
                .expect("the session still resolves");
            assert_eq!(user.tenant_id, DEMO_ORG_ID);
            assert_eq!(user.employee_full_name.as_deref(), expected, "{first_name}");
            assert_eq!(
                user.employee_id,
                expected.map(|_| employee_id),
                "{first_name}: a foreign employee id must not reach AuthUser"
            );
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_an_inactive_own_legajo_signs_the_session_out(pool: sqlx::PgPool) {
        let user_id = seed_user(&pool).await;
        let token = Uuid::new_v4().to_string();
        create_session_row(&pool, user_id, &token).await.unwrap();
        let (org_b,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        // (legajo tenant, status, session resolves, legajo_is_inactive)
        for (tenant, status, resolves, inactive) in [
            (DEMO_ORG_ID, "active", true, false),
            (DEMO_ORG_ID, "inactive", false, true),
            // Another tenant's legajo is no legajo at all: unaffected.
            (org_b, "inactive", true, false),
        ] {
            let (employee_id,): (Uuid,) = sqlx::query_as(
                "INSERT INTO employees \
                     (tenant_id, first_name, last_name, email, position, hire_date, status) \
                 VALUES ($1, 'Ana', 'Bravo', gen_random_uuid() || '@x.test', 'Vendedor', \
                         '2023-01-02', $2) \
                 RETURNING id",
            )
            .bind(tenant)
            .bind(status)
            .fetch_one(&pool)
            .await
            .unwrap();
            sqlx::query("UPDATE users SET employee_id = $1 WHERE id = $2")
                .bind(employee_id)
                .bind(user_id)
                .execute(&pool)
                .await
                .unwrap();
            let user = session_user_by_token(&pool, &token).await.unwrap();
            assert_eq!(user.is_some(), resolves, "{tenant} {status}");
            assert_eq!(
                legajo_is_inactive(&pool, user_id).await.unwrap(),
                inactive,
                "{tenant} {status}"
            );
        }
        // No legajo: unaffected.
        sqlx::query("UPDATE users SET employee_id = NULL WHERE id = $1")
            .bind(user_id)
            .execute(&pool)
            .await
            .unwrap();
        assert!(session_user_by_token(&pool, &token)
            .await
            .unwrap()
            .is_some());
        assert!(!legajo_is_inactive(&pool, user_id).await.unwrap());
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
        let got = verify(&pool, "nadie@nexo.dev", "secreta-123")
            .await
            .unwrap();
        assert!(got.is_none());

        // Known email, wrong password: invalid.
        let got = verify(&pool, "test@nexo.dev", "incorrecta").await.unwrap();
        assert!(got.is_none());

        // Known email, right password: the user id.
        let got = verify(&pool, "test@nexo.dev", "secreta-123").await.unwrap();
        assert_eq!(got, Some(user_id));
    }

    #[test]
    fn verification_slots_are_bounded() {
        assert_eq!((MIN_VERIFICATION_SLOTS, MAX_VERIFICATION_SLOTS), (2, 16));
        assert_eq!(VERIFICATION_WAIT, Duration::from_secs(10));
        let slots = default_verification_slots();
        assert!((MIN_VERIFICATION_SLOTS..=MAX_VERIFICATION_SLOTS).contains(&slots));
        assert_eq!(LoginRateLimiter::default().verification_slots(), slots);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn concurrent_verifications_never_exceed_the_slots(pool: sqlx::PgPool) {
        seed_user(&pool).await;
        let limiter =
            LoginRateLimiter::default().with_verification_slots(2, Duration::from_secs(60));
        // A burst of 8 checks, real and dummy hashes alike, on 2 slots.
        let checks: Vec<_> = (0..8)
            .map(|i| {
                let pool = pool.clone();
                let limiter = limiter.clone();
                tokio::spawn(async move {
                    let slot = limiter.verification_slot().await.expect("a slot in time");
                    let email = if i % 2 == 0 {
                        "test@nexo.dev"
                    } else {
                        "nadie@nexo.dev"
                    };
                    verify_credentials(&pool, email, "incorrecta", slot).await
                })
            })
            .collect();
        for check in checks {
            assert_eq!(check.await.unwrap().unwrap(), None);
        }
        assert_eq!(
            limiter.peak_verifications(),
            2,
            "peak in-flight verifications must equal the slot count"
        );
    }

    #[tokio::test]
    async fn a_slot_wait_times_out_and_frees_with_its_holder() {
        let limiter = LoginRateLimiter::default().with_verification_slots(1, ms(50));
        let held = limiter.verification_slot().await.expect("the only slot");
        let started = Instant::now();
        assert!(
            limiter.verification_slot().await.is_none(),
            "no slot in time"
        );
        assert!(started.elapsed() >= ms(50));
        drop(held);
        assert!(limiter.verification_slot().await.is_some());
    }
}

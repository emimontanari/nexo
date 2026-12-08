//! The company's clock (S1–S2 of `odd/tasks/zona-horaria-empresa.md`):
//! its time zone and the day it is there. Every server-side "today" of the
//! leave module comes from here, and every date shown from a stored
//! instant is converted with [`time_zone`]; the pure rules take the date as
//! a parameter and the browser uses the one the server sends.
//!
//! The conversion runs in Postgres (`AT TIME ZONE`), so no zone database is
//! bundled. The stored name is checked against `pg_timezone_names` on read
//! (a CHECK could not, see migration 0015): an unknown one falls back to
//! [`DEFAULT_TIME_ZONE`] with a warning, so a bad value never breaks a page.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// The zone of every company until it chooses another one.
pub const DEFAULT_TIME_ZONE: &str = "America/Argentina/Buenos_Aires";

/// How long a name Postgres did not know is remembered as unknown: within
/// it reads fall back without checking again, after it the name is
/// checked anew (so a zone Postgres learns later is picked up without a
/// restart).
pub(crate) const UNKNOWN_ZONE_TTL: Duration = Duration::from_secs(60);

/// The outcome of checking a stored zone name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// Postgres knows it.
    Known,
    /// Postgres was just asked and does not know it: warn.
    Unknown,
    /// Found unknown less than [`UNKNOWN_ZONE_TTL`] ago: not asked again,
    /// already warned about.
    StillUnknown,
}

/// Zone names already checked against `pg_timezone_names`: reading that
/// view scans the zone files (tens of ms). A known name is kept for the
/// life of the process; an unknown one for [`UNKNOWN_ZONE_TTL`] from the
/// check that found it.
#[derive(Default)]
pub(crate) struct ZoneCache {
    known: HashSet<String>,
    unknown: HashMap<String, Instant>,
}

fn zone_cache() -> &'static Mutex<ZoneCache> {
    static CACHE: OnceLock<Mutex<ZoneCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ZoneCache::default()))
}

/// A poisoned lock still holds a usable cache: a panic elsewhere must not
/// break every page.
fn lock(cache: &Mutex<ZoneCache>) -> MutexGuard<'_, ZoneCache> {
    cache.lock().unwrap_or_else(|err| err.into_inner())
}

/// Whether `zone` is known at instant `now`, answered from `cache` when it
/// can and otherwise by running `check` (the `pg_timezone_names` query),
/// whose answer is recorded. The lock is never held across `check`.
pub(crate) async fn lookup_at<F, Fut>(
    cache: &Mutex<ZoneCache>,
    zone: &str,
    now: Instant,
    check: F,
) -> Result<Lookup, ServerFnError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<bool, ServerFnError>>,
{
    let fresh = |since: &Instant| now.saturating_duration_since(*since) < UNKNOWN_ZONE_TTL;
    {
        let cache = lock(cache);
        if cache.known.contains(zone) {
            return Ok(Lookup::Known);
        }
        if cache.unknown.get(zone).is_some_and(fresh) {
            return Ok(Lookup::StillUnknown);
        }
    }
    let known = check().await?;
    let mut cache = lock(cache);
    // Expired entries go, so names fixed long ago are not kept forever.
    cache.unknown.retain(|_, since| fresh(since));
    if known {
        cache.unknown.remove(zone);
        cache.known.insert(zone.to_owned());
        Ok(Lookup::Known)
    } else {
        cache.unknown.insert(zone.to_owned(), now);
        Ok(Lookup::Unknown)
    }
}

/// [`lookup_at`] on the process cache, now, asking Postgres whether it
/// knows `zone` as a zone name (not an abbreviation or a POSIX offset,
/// which `AT TIME ZONE` would also take).
async fn lookup(conn: &mut PgConnection, zone: &str) -> Result<Lookup, ServerFnError> {
    lookup_at(zone_cache(), zone, Instant::now(), || async move {
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1)")
                .bind(zone)
                .fetch_one(conn)
                .await?;
        Ok(known)
    })
    .await
}

/// The IANA zone of `tenant_id` (`organizations.time_zone`): the single
/// place that reads it. A name Postgres does not know, or an unknown
/// tenant, gets [`DEFAULT_TIME_ZONE`] and a logged warning (for an unknown
/// name, once per [`UNKNOWN_ZONE_TTL`]).
pub async fn time_zone_in(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<String, ServerFnError> {
    let stored: Option<String> =
        sqlx::query_scalar("SELECT time_zone FROM organizations WHERE id = $1")
            .bind(tenant_id)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(zone) = stored.as_deref() {
        match lookup(conn, zone).await? {
            Lookup::Known => return Ok(zone.to_owned()),
            Lookup::StillUnknown => return Ok(DEFAULT_TIME_ZONE.to_owned()),
            Lookup::Unknown => {}
        }
    }
    leptos::logging::warn!(
        "organization {tenant_id}: unknown time zone {stored:?}, using {DEFAULT_TIME_ZONE}"
    );
    Ok(DEFAULT_TIME_ZONE.to_owned())
}

/// [`time_zone_in`] on a connection of `pool`.
pub async fn time_zone(pool: &PgPool, tenant_id: Uuid) -> Result<String, ServerFnError> {
    time_zone_in(&mut *pool.acquire().await?, tenant_id).await
}

/// The day it is at instant `at` in `tenant_id`'s zone.
pub async fn today_at_in(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    at: DateTime<Utc>,
) -> Result<NaiveDate, ServerFnError> {
    let zone = time_zone_in(&mut *conn, tenant_id).await?;
    let day = sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)::date")
        .bind(at)
        .bind(&zone)
        .fetch_one(&mut *conn)
        .await?;
    Ok(day)
}

/// [`today_at_in`] on a connection of `pool`.
pub async fn today_at(
    pool: &PgPool,
    tenant_id: Uuid,
    at: DateTime<Utc>,
) -> Result<NaiveDate, ServerFnError> {
    today_at_in(&mut *pool.acquire().await?, tenant_id, at).await
}

/// The day it is now in `tenant_id`'s zone (the server's instant).
pub async fn today_in(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<NaiveDate, ServerFnError> {
    today_at_in(conn, tenant_id, Utc::now()).await
}

/// [`today_in`] on a connection of `pool`.
pub async fn today(pool: &PgPool, tenant_id: Uuid) -> Result<NaiveDate, ServerFnError> {
    today_at(pool, tenant_id, Utc::now()).await
}

/// The vacation period in force at instant `at` for `tenant_id`: the one
/// of its day in the company's zone.
pub async fn current_period_at(
    pool: &PgPool,
    tenant_id: Uuid,
    at: DateTime<Utc>,
) -> Result<i32, ServerFnError> {
    let today = today_at(pool, tenant_id, at).await?;
    // Periods start on the law's day for every company: only the carry-over
    // and first-year rules are the company's (`politicas-empresa` S2).
    Ok(super::policy::LeavePolicy::default().current_period(today))
}

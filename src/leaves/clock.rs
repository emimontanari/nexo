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

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// The zone of every company until it chooses another one.
pub const DEFAULT_TIME_ZONE: &str = "America/Argentina/Buenos_Aires";

/// Zone names already found in `pg_timezone_names`: reading that view
/// scans the zone files (tens of ms), so each name is checked once per
/// process. Unknown names are not kept: they are checked (and warned
/// about) on every read until fixed.
fn known_zones() -> &'static Mutex<HashSet<String>> {
    static KNOWN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    KNOWN.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Whether Postgres knows `zone` as a zone name (not an abbreviation or a
/// POSIX offset, which `AT TIME ZONE` would also take).
async fn is_known(conn: &mut PgConnection, zone: &str) -> Result<bool, ServerFnError> {
    let cached = known_zones()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .contains(zone);
    if cached {
        return Ok(true);
    }
    let known: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1)")
            .bind(zone)
            .fetch_one(conn)
            .await?;
    if known {
        known_zones()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(zone.to_owned());
    }
    Ok(known)
}

/// The IANA zone of `tenant_id` (`organizations.time_zone`): the single
/// place that reads it. A name Postgres does not know, or an unknown
/// tenant, gets [`DEFAULT_TIME_ZONE`] and a logged warning.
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
        if is_known(conn, zone).await? {
            return Ok(zone.to_owned());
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
    Ok(super::policy::policy_for(tenant_id).current_period(today))
}

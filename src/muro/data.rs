//! Muro data that no other module serves: who is looking (name, role and
//! the database's today, for the celebration tabs). Read-only.

use crate::auth::Role;
use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The signed-in viewer as the Muro shows them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewer {
    /// The legajo's full name (the account email without a legajo).
    pub name: String,
    /// Decides the quick-access tiles.
    pub role: Role,
    /// Today as "DD/MM", the celebrations' date format (from the database
    /// clock: the wasm build has none).
    pub today_label: String,
    /// The clock of the company, for the closing date of a poll.
    pub clock: CompanyClock,
    /// What time it is on it, for the date a post is scheduled for.
    pub now: NaiveDateTime,
}

/// The day it is in the company and what its zone is called.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyClock {
    pub today: NaiveDate,
    /// "Hora de Buenos Aires (GMT-3)".
    pub zone: String,
}

/// "Hora de Buenos Aires (GMT-3)", of the zone `name`, `minutes` ahead of
/// GMT.
#[cfg(feature = "ssr")]
fn zone_label(name: &str, minutes: i32) -> String {
    let city = name.rsplit('/').next().unwrap_or(name).replace('_', " ");
    let sign = if minutes < 0 { '-' } else { '+' };
    let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
    let offset = match (hours, rest) {
        (0, 0) => String::new(),
        (hours, 0) => format!("{sign}{hours}"),
        (hours, rest) => format!("{sign}{hours}:{rest:02}"),
    };
    format!("Hora de {city} (GMT{offset})")
}

/// The clock of a company of the zone `zone` at the instant `at`.
#[cfg(feature = "ssr")]
pub(crate) async fn company_clock(
    conn: &mut sqlx::PgConnection,
    zone: &str,
    at: chrono::DateTime<chrono::Utc>,
) -> Result<CompanyClock, ServerFnError> {
    let (today, minutes): (NaiveDate, i32) = sqlx::query_as(
        "SELECT ($1::timestamptz AT TIME ZONE $2)::date, \
                (extract(epoch FROM ($1::timestamptz AT TIME ZONE $2) \
                                  - ($1::timestamptz AT TIME ZONE 'UTC')) / 60)::int",
    )
    .bind(at)
    .bind(zone)
    .fetch_one(conn)
    .await?;
    Ok(CompanyClock {
        today,
        zone: zone_label(zone, minutes),
    })
}

/// What time it is in the zone `zone` at the instant `at`.
#[cfg(feature = "ssr")]
pub(crate) async fn company_time(
    conn: &mut sqlx::PgConnection,
    zone: &str,
    at: chrono::DateTime<chrono::Utc>,
) -> Result<NaiveDateTime, ServerFnError> {
    let there = sqlx::query_scalar("SELECT $1::timestamptz AT TIME ZONE $2")
        .bind(at)
        .bind(zone)
        .fetch_one(conn)
        .await?;
    Ok(there)
}

/// The viewer of the Muro: name, role, today's date label and the clock of
/// the company.
#[server]
pub async fn muro_viewer() -> Result<Viewer, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let today = crate::attendance::ssr::db_today(&pool).await?;
    let zone = crate::leaves::clock::time_zone(&pool, user.tenant_id).await?;
    let now = request_instant().await;
    let mut conn = pool.acquire().await?;
    let clock = company_clock(&mut conn, &zone, now).await?;
    let now = company_time(&mut conn, &zone, now).await?;
    drop(conn);
    Ok(Viewer {
        now,
        name: user
            .employee_full_name
            .clone()
            .unwrap_or_else(|| user.email.clone()),
        role: user.role,
        today_label: today.format("%d/%m").to_string(),
        clock,
    })
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::zone_label;

    #[test]
    fn a_zone_is_called_by_its_city() {
        for (name, minutes, said) in [
            (
                "America/Argentina/Buenos_Aires",
                -180,
                "Hora de Buenos Aires (GMT-3)",
            ),
            ("Asia/Kolkata", 330, "Hora de Kolkata (GMT+5:30)"),
            ("America/St_Johns", -210, "Hora de St Johns (GMT-3:30)"),
            ("UTC", 0, "Hora de UTC (GMT)"),
        ] {
            assert_eq!(zone_label(name, minutes), said);
        }
    }
}

//! What the "Políticas" tab shows, read from the database (server only):
//! the balance rules of the period in force and of the next one, the
//! request rules, the zone with the ones the company can choose, and the
//! latest changes. Every query is scoped to the caller's tenant.

use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::types::{BalanceValues, ChangeEntry, PolicyPage, HISTORY_MAX};
use crate::leaves::policy::{BalanceChange, BalanceRules, LeavePolicy};
use crate::leaves::policy_store::{balance_changes, request_rules};
use crate::leaves::rules::Choice;

/// The zones a company can choose: Postgres' names under a world region
/// (no abbreviations, offsets, `Etc/` or `posix/` copies).
pub const ZONE_PATTERN: &str =
    "^(Africa|America|Antarctica|Arctic|Asia|Atlantic|Australia|Europe|Indian|Pacific)/";

/// The codes of `rules`.
pub fn values(rules: BalanceRules) -> BalanceValues {
    BalanceValues {
        carry_over: rules.carry_over.code().into(),
        first_year: rules.first_year.code().into(),
    }
}

/// The period in force in `tenant_id`'s zone and its policy with the
/// company's balance changes.
pub async fn balance_policy(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<(i32, LeavePolicy), ServerFnError> {
    let today = crate::leaves::clock::today_in(&mut *conn, tenant_id).await?;
    let policy = LeavePolicy {
        changes: balance_changes(conn, tenant_id).await?,
        ..LeavePolicy::default()
    };
    Ok((policy.current_period(today), policy))
}

/// The period since which the value `pick` reads rules in `period`: the
/// oldest change of the unbroken run of `changes` (oldest first) that
/// keeps it up to the one in force; `None` when no change applies yet
/// (the law's value).
pub fn in_force_since<T: PartialEq>(
    changes: &[BalanceChange],
    period: i32,
    pick: impl Fn(&BalanceRules) -> T,
) -> Option<i32> {
    let in_force = changes.iter().rposition(|c| c.from_period <= period)?;
    let value = pick(&changes[in_force].rules);
    let first = changes[..in_force]
        .iter()
        .rposition(|c| pick(&c.rules) != value)
        .map_or(0, |other| other + 1);
    Some(changes[first].from_period)
}

/// Whether Postgres knows `zone` as a zone a company can choose.
pub async fn zone_allowed(conn: &mut PgConnection, zone: &str) -> Result<bool, ServerFnError> {
    let known = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1 AND name ~ $2)",
    )
    .bind(zone)
    .bind(ZONE_PATTERN)
    .fetch_one(conn)
    .await?;
    Ok(known)
}

/// The latest changes of `tenant_id`, newest first, with who made them
/// (their name, else their e-mail) and when, in `zone`. "Newest" is the
/// order they were recorded in (`seq`), not `changed_at`: the clock can
/// step back between two writes and stamp the later one earlier.
async fn history(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    zone: &str,
) -> Result<Vec<ChangeEntry>, ServerFnError> {
    type Row = (String, String, String, Option<i32>, String, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT COALESCE(e.first_name || ' ' || e.last_name, u.email, 'Un usuario eliminado'), \
                to_char(c.changed_at AT TIME ZONE $2, 'DD/MM/YYYY HH24:MI'), \
                c.field, c.effective_from_period, c.old_value, c.new_value \
         FROM leave_policy_changes c \
         LEFT JOIN users u ON u.id = c.changed_by AND u.tenant_id = c.tenant_id \
         LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = c.tenant_id \
         WHERE c.tenant_id = $1 \
         ORDER BY c.seq DESC \
         LIMIT $3",
    )
    .bind(tenant_id)
    .bind(zone)
    .bind(HISTORY_MAX)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(who, when, field, from_period, old_value, new_value)| ChangeEntry {
                who,
                when,
                field,
                from_period,
                old_value,
                new_value,
            },
        )
        .collect())
}

/// Everything the tab shows for `tenant_id`.
pub async fn load(pool: &PgPool, tenant_id: Uuid) -> Result<PolicyPage, ServerFnError> {
    let mut conn = pool.acquire().await?;
    let (current_period, policy) = balance_policy(&mut conn, tenant_id).await?;
    let (now, next) = (
        policy.rules_for(current_period),
        policy.rules_for(current_period + 1),
    );
    let time_zone = crate::leaves::clock::time_zone_in(&mut conn, tenant_id).await?;
    let hours_bank = crate::leaves::hours::ssr::enabled(&mut conn, tenant_id).await?;
    let hours_movements =
        crate::leaves::hours::ssr::company_movements(&mut conn, tenant_id, &time_zone).await?;
    let mut zones: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT name FROM pg_timezone_names WHERE name ~ $1 ORDER BY name",
    )
    .bind(ZONE_PATTERN)
    .fetch_all(&mut *conn)
    .await?;
    zones.retain(|zone| *zone != time_zone);
    zones.insert(0, time_zone.clone());
    Ok(PolicyPage {
        current_period,
        balance_now: values(now),
        carry_over_since: in_force_since(&policy.changes, current_period, |r| r.carry_over),
        first_year_since: in_force_since(&policy.changes, current_period, |r| r.first_year),
        pending: (next != now).then(|| values(next)),
        rules: request_rules(&mut conn, tenant_id).await?.into(),
        history: history(&mut conn, tenant_id, &time_zone).await?,
        quotas: super::limits_db::quotas(&mut conn, tenant_id).await?,
        blocked: super::limits_db::blocked(&mut conn, tenant_id).await?,
        holidays: super::holiday_db::years(&mut conn, tenant_id).await?,
        approver_rules: super::approver_db::rules(&mut conn, tenant_id).await?,
        substitutes: super::approver_db::substitutes(&mut conn, tenant_id).await?,
        people: super::approver_db::people(&mut conn, tenant_id).await?,
        areas: super::approver_db::areas(&mut conn, tenant_id).await?,
        approvers: super::approver_db::approvers(&mut conn, tenant_id).await?,
        hours_bank,
        hours_movements,
        time_zone,
        zones,
    })
}

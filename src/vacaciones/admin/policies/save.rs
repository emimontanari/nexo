//! The writes of the "Políticas" tab (server only), one per section. Each
//! runs in a transaction holding the tenant's policy lock
//! ([`crate::leaves::policy_store::lock_policy`]), checks every value
//! first and appends a change-log row for each value that actually
//! changed, in the same transaction: a save that changes nothing writes
//! nothing.

use leptos::prelude::*;
use sqlx::PgConnection;
use uuid::Uuid;

use super::db::{balance_policy, zone_allowed};
use super::types::{month_day_code, RequestRulesInput, OPTION_INVALID, ZONE_INVALID};
use crate::auth::AuthUser;
use crate::leaves::policy::{BalanceRules, CarryOver, FirstYear};
use crate::leaves::policy_store::{lock_policy, request_rules};
use crate::leaves::rules::{Choice, RequestRules};

/// One changed value: `(field, period it takes effect in, old, new)`.
type Change = (&'static str, Option<i32>, String, String);

/// Appends `changes` to `user`'s tenant log, made by `user`.
async fn log(
    conn: &mut PgConnection,
    user: &AuthUser,
    changes: &[Change],
) -> Result<(), ServerFnError> {
    for (field, from_period, old, new) in changes {
        log_entry(&mut *conn, user, field, *from_period, old, new).await?;
    }
    Ok(())
}

/// Appends one change of a value in force at once to `user`'s tenant
/// log (the área caps and blocked dates, [`super::limits_db`]).
pub async fn log_one(
    conn: &mut PgConnection,
    user: &AuthUser,
    field: &str,
    old: &str,
    new: &str,
) -> Result<(), ServerFnError> {
    log_entry(conn, user, field, None, old, new).await
}

async fn log_entry(
    conn: &mut PgConnection,
    user: &AuthUser,
    field: &str,
    from_period: Option<i32>,
    old: &str,
    new: &str,
) -> Result<(), ServerFnError> {
    sqlx::query(
        "INSERT INTO leave_policy_changes \
             (tenant_id, changed_by, field, effective_from_period, old_value, new_value) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user.tenant_id)
    .bind(user.id)
    .bind(field)
    .bind(from_period)
    .bind(old)
    .bind(new)
    .execute(conn)
    .await?;
    Ok(())
}

/// `(field, old, new)` when `old` and `new` differ.
fn changed(
    field: &'static str,
    old: String,
    new: String,
) -> Option<(&'static str, String, String)> {
    (old != new).then_some((field, old, new))
}

/// The carry-over and first-year rules from the next period on (S2): a
/// pending change (a row after the period in force) is replaced, and none
/// is kept when the values are those in force.
pub async fn save_balance(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    carry_over: &str,
    first_year: &str,
) -> Result<(), ServerFnError> {
    let wanted = match (
        CarryOver::parse(carry_over.trim()),
        FirstYear::parse(first_year.trim()),
    ) {
        (Some(carry_over), Some(first_year)) => BalanceRules {
            carry_over,
            first_year,
        },
        _ => return Err(ServerFnError::new(OPTION_INVALID)),
    };
    let tenant_id = user.tenant_id;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, tenant_id).await?;
    let (current, policy) = balance_policy(&mut tx, tenant_id).await?;
    let (now, next) = (policy.rules_for(current), policy.rules_for(current + 1));
    if wanted == next {
        return Ok(());
    }
    sqlx::query(
        "DELETE FROM leave_balance_policies WHERE tenant_id = $1 AND effective_from_period > $2",
    )
    .bind(tenant_id)
    .bind(current)
    .execute(&mut *tx)
    .await?;
    if wanted != now {
        sqlx::query(
            "INSERT INTO leave_balance_policies \
                 (tenant_id, effective_from_period, carry_over, first_year) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(tenant_id)
        .bind(current + 1)
        .bind(wanted.carry_over.code())
        .bind(wanted.first_year.code())
        .execute(&mut *tx)
        .await?;
    }
    let changes: Vec<Change> = [
        changed(
            "carry_over",
            next.carry_over.code().into(),
            wanted.carry_over.code().into(),
        ),
        changed(
            "first_year",
            next.first_year.code().into(),
            wanted.first_year.code().into(),
        ),
    ]
    .into_iter()
    .flatten()
    .map(|(field, old, new)| (field, Some(current + 1), old, new))
    .collect();
    log(&mut tx, user, &changes).await?;
    tx.commit().await?;
    Ok(())
}

/// Each stored value of `rules` by its log field.
fn rule_values(rules: &RequestRules) -> [(&'static str, String); 8] {
    [
        ("monday", rules.monday.code().into()),
        ("min_stretch", rules.min_stretch.code().into()),
        ("min_stretch_days", rules.min_stretch_days.to_string()),
        ("window", rules.window.code().into()),
        ("window_from", month_day_code(rules.window_from)),
        ("window_to", month_day_code(rules.window_to)),
        ("notice", rules.notice.code().into()),
        ("notice_days", rules.notice_days.to_string()),
    ]
}

/// The request rules, in force at once (S3).
pub async fn save_rules(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    input: &RequestRulesInput,
) -> Result<(), ServerFnError> {
    let rules = input.parse().map_err(ServerFnError::new)?;
    let tenant_id = user.tenant_id;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, tenant_id).await?;
    let old = request_rules(&mut tx, tenant_id).await?;
    let changes: Vec<Change> = rule_values(&old)
        .into_iter()
        .zip(rule_values(&rules))
        .filter_map(|((field, old), (_, new))| changed(field, old, new))
        .map(|(field, old, new)| (field, None, old, new))
        .collect();
    if changes.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level, min_stretch_level, \
             min_stretch_days, window_level, window_from_month, window_from_day, \
             window_to_month, window_to_day, notice_level, notice_days) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         ON CONFLICT (tenant_id) DO UPDATE SET monday_level = $2, min_stretch_level = $3, \
             min_stretch_days = $4, window_level = $5, window_from_month = $6, \
             window_from_day = $7, window_to_month = $8, window_to_day = $9, \
             notice_level = $10, notice_days = $11",
    )
    .bind(tenant_id)
    .bind(rules.monday.code())
    .bind(rules.min_stretch.code())
    .bind(rules.min_stretch_days as i32)
    .bind(rules.window.code())
    .bind(rules.window_from.month as i32)
    .bind(rules.window_from.day as i32)
    .bind(rules.window_to.month as i32)
    .bind(rules.window_to.day as i32)
    .bind(rules.notice.code())
    .bind(rules.notice_days as i32)
    .execute(&mut *tx)
    .await?;
    log(&mut tx, user, &changes).await?;
    tx.commit().await?;
    Ok(())
}

/// The company's zone, in force at once (S4): a zone Postgres knows,
/// under a world region ([`super::db::ZONE_PATTERN`]).
pub async fn save_zone(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    zone: &str,
) -> Result<(), ServerFnError> {
    let mut tx = pool.begin().await?;
    save_zone_in(&mut tx, user, zone).await?;
    tx.commit().await?;
    Ok(())
}

/// [`save_zone`] inside the caller's transaction (the organization's
/// settings save it with the rest of their form,
/// `crate::settings::ssr::save`): the same check, lock and change log;
/// nothing is final until the caller commits.
pub async fn save_zone_in(
    conn: &mut PgConnection,
    user: &AuthUser,
    zone: &str,
) -> Result<(), ServerFnError> {
    let zone = zone.trim();
    let tenant_id: Uuid = user.tenant_id;
    if zone.is_empty() || !zone_allowed(&mut *conn, zone).await? {
        return Err(ServerFnError::new(ZONE_INVALID));
    }
    lock_policy(&mut *conn, tenant_id).await?;
    let old: String =
        sqlx::query_scalar("SELECT time_zone FROM organizations WHERE id = $1 FOR UPDATE")
            .bind(tenant_id)
            .fetch_one(&mut *conn)
            .await?;
    if old == zone {
        return Ok(());
    }
    sqlx::query("UPDATE organizations SET time_zone = $2 WHERE id = $1")
        .bind(tenant_id)
        .bind(zone)
        .execute(&mut *conn)
        .await?;
    log(
        &mut *conn,
        user,
        &[("time_zone", None, old, zone.to_owned())],
    )
    .await?;
    Ok(())
}

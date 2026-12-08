//! The área caps and blocked dates of the "Políticas" tab (S6, S7 of
//! `odd/tasks/politicas-empresa.md`), server only. Reads and writes are
//! scoped to the caller's tenant; each write checks every value first,
//! runs under the tenant's policy lock and logs each real change in the
//! same transaction, as the other sections do ([`super::save`]).

use std::collections::HashMap;

use chrono::NaiveDate;
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::limits::{
    blocked_text, parse_quota, quota_code, AreaQuotaInput, AreaQuotaRow, BlockedDateInput,
    BlockedDateRow, AREA_REPEATED, AREA_UNKNOWN, BLOCKED_UNKNOWN,
};
use super::save::log_one;
use crate::auth::AuthUser;
use crate::leaves::policy_store::lock_policy;
use crate::leaves::rules::Choice;

/// The log field of a blocked period.
pub const BLOCKED_FIELD: &str = "blocked_date";
/// The prefix of an área cap's log field ("area_quota:Operaciones").
pub const QUOTA_FIELD: &str = "area_quota:";

/// The tenant's áreas with their caps, by name.
pub async fn quotas(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<AreaQuotaRow>, ServerFnError> {
    let rows: Vec<(Uuid, String, Option<i32>)> = sqlx::query_as(
        "SELECT id, name, max_absent FROM departments WHERE tenant_id = $1 ORDER BY name, id",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, max)| AreaQuotaRow { id, name, max })
        .collect())
}

type BlockedRow = (Uuid, String, NaiveDate, NaiveDate, String);

/// The tenant's blocked periods, by start.
pub async fn blocked(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<BlockedDateRow>, ServerFnError> {
    let rows: Vec<BlockedRow> = sqlx::query_as(
        "SELECT id, name, start_date, end_date, level FROM leave_blocked_dates \
         WHERE tenant_id = $1 ORDER BY start_date, end_date, name",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, start, end, level)| BlockedDateRow {
            id,
            name,
            start,
            end,
            level,
        })
        .collect())
}

/// The caps of `input` (S6): every área must be one of the tenant's and
/// appear once (a batch that repeats one is refused whole); only the ones
/// that change are written and logged.
pub async fn save_quotas(
    pool: &PgPool,
    user: &AuthUser,
    input: &[AreaQuotaInput],
) -> Result<(), ServerFnError> {
    let mut wanted: Vec<(Uuid, Option<i32>)> = Vec::with_capacity(input.len());
    for row in input {
        let id = Uuid::parse_str(row.id.trim()).map_err(|_| ServerFnError::new(AREA_UNKNOWN))?;
        let max = parse_quota(&row.max).map_err(ServerFnError::new)?;
        if wanted.iter().any(|(seen, _)| *seen == id) {
            return Err(ServerFnError::new(AREA_REPEATED));
        }
        wanted.push((id, max));
    }
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    let current: HashMap<Uuid, AreaQuotaRow> = quotas(&mut tx, user.tenant_id)
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    if wanted.iter().any(|(id, _)| !current.contains_key(id)) {
        return Err(ServerFnError::new(AREA_UNKNOWN));
    }
    for (id, max) in wanted {
        let old = &current[&id];
        if old.max == max {
            continue;
        }
        sqlx::query("UPDATE departments SET max_absent = $3 WHERE id = $1 AND tenant_id = $2")
            .bind(id)
            .bind(user.tenant_id)
            .bind(max)
            .execute(&mut *tx)
            .await?;
        let field = format!("{QUOTA_FIELD}{}", old.name);
        log_one(
            &mut tx,
            user,
            &field,
            &quota_code(old.max),
            &quota_code(max),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The blocked period `id` of the tenant, locked for the transaction.
async fn locked_row(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: &str,
) -> Result<BlockedRow, ServerFnError> {
    let unknown = || ServerFnError::new(BLOCKED_UNKNOWN);
    let id = Uuid::parse_str(id.trim()).map_err(|_| unknown())?;
    let row: Option<BlockedRow> = sqlx::query_as(
        "SELECT id, name, start_date, end_date, level FROM leave_blocked_dates \
         WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(conn)
    .await?;
    row.ok_or_else(unknown)
}

/// Adds a blocked period (`input.id` empty) or changes one of the
/// tenant's (S7).
pub async fn save_blocked(
    pool: &PgPool,
    user: &AuthUser,
    input: &BlockedDateInput,
) -> Result<(), ServerFnError> {
    let new = input.parse().map_err(ServerFnError::new)?;
    let level = new.level.code();
    let text = blocked_text(&new.name, new.start, new.end, level);
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    let old = if input.id.trim().is_empty() {
        sqlx::query(
            "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(user.tenant_id)
        .bind(&new.name)
        .bind(new.start)
        .bind(new.end)
        .bind(level)
        .execute(&mut *tx)
        .await?;
        String::new()
    } else {
        let (id, name, start, end, old_level) =
            locked_row(&mut tx, user.tenant_id, &input.id).await?;
        let old = blocked_text(&name, start, end, &old_level);
        if old == text {
            return Ok(());
        }
        sqlx::query(
            "UPDATE leave_blocked_dates SET name = $3, start_date = $4, end_date = $5, \
                 level = $6 WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(user.tenant_id)
        .bind(&new.name)
        .bind(new.start)
        .bind(new.end)
        .bind(level)
        .execute(&mut *tx)
        .await?;
        old
    };
    log_one(&mut tx, user, BLOCKED_FIELD, &old, &text).await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes the tenant's blocked period `id` (S7).
pub async fn delete_blocked(pool: &PgPool, user: &AuthUser, id: &str) -> Result<(), ServerFnError> {
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    let (id, name, start, end, level) = locked_row(&mut tx, user.tenant_id, id).await?;
    sqlx::query("DELETE FROM leave_blocked_dates WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(user.tenant_id)
        .execute(&mut *tx)
        .await?;
    let old = blocked_text(&name, start, end, &level);
    log_one(&mut tx, user, BLOCKED_FIELD, &old, "").await?;
    tx.commit().await?;
    Ok(())
}

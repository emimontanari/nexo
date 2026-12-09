//! The database side of the leave-type catalog (server only): every
//! query is scoped to the caller's tenant, and every write runs in a
//! transaction holding the tenant's catalog lock.

use super::icons::is_leave_icon;
use super::types::{
    code_slug, normalize_description, normalize_name, normalize_unit, AdminLeaveType,
    LeaveTypeInput, ICON_INVALID, IN_USE, LAST_ACTIVE, NAME_TAKEN, NOT_FOUND,
};
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

/// One catalog row of the tenant: `(id, archived)`.
type Found = (Uuid, bool);

fn not_found() -> ServerFnError {
    ServerFnError::new(NOT_FOUND)
}

/// The stored values of `input`, or the field's message.
struct Valid {
    name: String,
    icon: String,
    unit: String,
    description: Option<String>,
}

/// The stored name, icon, unit and description of `input`, or the
/// field's message.
fn validate(input: &LeaveTypeInput) -> Result<Valid, ServerFnError> {
    let name = normalize_name(&input.name).map_err(ServerFnError::new)?;
    if !is_leave_icon(&input.icon) {
        return Err(ServerFnError::new(ICON_INVALID));
    }
    let unit = normalize_unit(&input.unit).map_err(ServerFnError::new)?;
    let description =
        normalize_description(&input.policy_description).map_err(ServerFnError::new)?;
    Ok(Valid {
        name,
        icon: input.icon.clone(),
        unit,
        description,
    })
}

/// A unique-name violation (a concurrent writer won) reads like the
/// checked case; anything else is passed on.
fn name_conflict(err: sqlx::Error) -> ServerFnError {
    match &err {
        sqlx::Error::Database(db) if db.is_unique_violation() => ServerFnError::new(NAME_TAKEN),
        _ => err.into(),
    }
}

/// Serializes the catalog writes of one tenant until the transaction
/// ends, so the name, code and "last active type" checks see every
/// write that committed before (transaction-scoped advisory lock, as
/// [`crate::leaves::ssr::lock_balance`] does for balances).
async fn lock_catalog(conn: &mut PgConnection, tenant_id: Uuid) -> Result<(), ServerFnError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("catalog:leave_types:{tenant_id}"))
        .execute(conn)
        .await?;
    Ok(())
}

/// The tenant's type `raw_id`; malformed, unknown and other-tenant ids
/// all get [`NOT_FOUND`].
async fn find(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    raw_id: &str,
) -> Result<Found, ServerFnError> {
    let id = Uuid::parse_str(raw_id.trim()).map_err(|_| not_found())?;
    sqlx::query_as(
        "SELECT id, archived_at IS NOT NULL FROM leave_types \
         WHERE id = $1 AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(not_found)
}

/// Whether another type of the tenant (archived ones too) is called
/// `name`, ignoring case.
async fn name_taken(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    name: &str,
    except: Option<Uuid>,
) -> Result<bool, ServerFnError> {
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM leave_types \
         WHERE tenant_id = $1 AND lower(name) = lower($2) \
           AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(tenant_id)
    .bind(name)
    .bind(except)
    .fetch_one(conn)
    .await?;
    Ok(taken)
}

/// Active types of the tenant.
async fn active_count(conn: &mut PgConnection, tenant_id: Uuid) -> Result<i64, ServerFnError> {
    let count = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_types WHERE tenant_id = $1 AND archived_at IS NULL",
    )
    .bind(tenant_id)
    .fetch_one(conn)
    .await?;
    Ok(count)
}

/// A transaction holding the tenant's catalog lock.
async fn locked(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<Transaction<'static, Postgres>, ServerFnError> {
    let mut tx = pool.begin().await?;
    lock_catalog(&mut tx, tenant_id).await?;
    Ok(tx)
}

/// Every type of the tenant with its request counts: active first, then
/// by name.
pub async fn list(pool: &PgPool, tenant_id: Uuid) -> Result<Vec<AdminLeaveType>, ServerFnError> {
    type Row = (
        Uuid,
        String,
        String,
        String,
        bool,
        bool,
        i64,
        i64,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT lt.id, lt.name, lt.icon, lt.unit, lt.deducts_balance, \
                lt.archived_at IS NOT NULL, \
                COUNT(lr.id), COUNT(lr.id) FILTER (WHERE lr.status = 'approved'), \
                lt.policy_description \
         FROM leave_types lt \
         LEFT JOIN leave_requests lr \
           ON lr.leave_type_id = lt.id AND lr.tenant_id = lt.tenant_id \
         WHERE lt.tenant_id = $1 \
         GROUP BY lt.id \
         ORDER BY lt.archived_at IS NOT NULL, lt.name",
    )
    .bind(tenant_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                name,
                icon,
                unit,
                deducts_balance,
                archived,
                requests,
                approved_requests,
                policy_description,
            )| AdminLeaveType {
                id,
                name,
                icon,
                unit,
                deducts_balance,
                archived,
                requests,
                approved_requests,
                policy_description,
            },
        )
        .collect())
}

/// The first of `slug`, `slug-2`, `slug-3`… no type of the tenant uses
/// as its code (archived ones included).
async fn free_code(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    slug: &str,
) -> Result<String, ServerFnError> {
    let used: Vec<String> = sqlx::query_scalar(
        "SELECT code FROM leave_types WHERE tenant_id = $1 AND left(code, length($2)) = $2",
    )
    .bind(tenant_id)
    .bind(slug)
    .fetch_all(conn)
    .await?;
    let code = std::iter::once(slug.to_owned())
        .chain((2..).map(|n| format!("{slug}-{n}")))
        .find(|candidate| !used.contains(candidate))
        .unwrap_or_else(|| slug.to_owned());
    Ok(code)
}

/// Creates an active type in the tenant; its code comes from the name.
pub async fn create(
    pool: &PgPool,
    tenant_id: Uuid,
    input: &LeaveTypeInput,
) -> Result<Uuid, ServerFnError> {
    let valid = validate(input)?;
    let mut tx = locked(pool, tenant_id).await?;
    if name_taken(&mut tx, tenant_id, &valid.name, None).await? {
        return Err(ServerFnError::new(NAME_TAKEN));
    }
    let code = free_code(&mut tx, tenant_id, &code_slug(&valid.name)).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_types \
             (tenant_id, code, name, icon, unit, deducts_balance, policy_description) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(tenant_id)
    .bind(&code)
    .bind(&valid.name)
    .bind(&valid.icon)
    .bind(&valid.unit)
    .bind(input.deducts_balance)
    .bind(&valid.description)
    .fetch_one(&mut *tx)
    .await
    .map_err(name_conflict)?;
    tx.commit().await?;
    Ok(id)
}

/// Changes the name, icon, unit, balance rule and policy description of
/// the tenant's type `raw_id` (archived or not). The code never changes. A
/// new balance rule applies to every request of the type, approved ones
/// included (S5).
pub async fn update(
    pool: &PgPool,
    tenant_id: Uuid,
    raw_id: &str,
    input: &LeaveTypeInput,
) -> Result<(), ServerFnError> {
    let mut tx = locked(pool, tenant_id).await?;
    let (id, _) = find(&mut tx, tenant_id, raw_id).await?;
    let valid = validate(input)?;
    if name_taken(&mut tx, tenant_id, &valid.name, Some(id)).await? {
        return Err(ServerFnError::new(NAME_TAKEN));
    }
    sqlx::query(
        "UPDATE leave_types SET name = $3, icon = $4, unit = $5, deducts_balance = $6, \
                policy_description = $7 \
         WHERE id = $1 AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&valid.name)
    .bind(&valid.icon)
    .bind(&valid.unit)
    .bind(input.deducts_balance)
    .bind(&valid.description)
    .execute(&mut *tx)
    .await
    .map_err(name_conflict)?;
    tx.commit().await?;
    Ok(())
}

/// Archives (`archived`) or reactivates the tenant's type `raw_id`.
/// Archiving the only active type is refused; repeating either is a
/// no-op.
pub async fn set_archived(
    pool: &PgPool,
    tenant_id: Uuid,
    raw_id: &str,
    archived: bool,
) -> Result<(), ServerFnError> {
    let mut tx = locked(pool, tenant_id).await?;
    let (id, was_archived) = find(&mut tx, tenant_id, raw_id).await?;
    if archived == was_archived {
        return Ok(());
    }
    if archived && active_count(&mut tx, tenant_id).await? <= 1 {
        return Err(ServerFnError::new(LAST_ACTIVE));
    }
    sqlx::query(
        "UPDATE leave_types \
         SET archived_at = CASE WHEN $3 THEN now() ELSE NULL END \
         WHERE id = $1 AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(archived)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes the tenant's type `raw_id` when no request (of any status)
/// uses it and it is not the only active type.
pub async fn delete(pool: &PgPool, tenant_id: Uuid, raw_id: &str) -> Result<(), ServerFnError> {
    let mut tx = locked(pool, tenant_id).await?;
    let (id, archived) = find(&mut tx, tenant_id, raw_id).await?;
    let used: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM leave_requests WHERE leave_type_id = $1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if used {
        return Err(ServerFnError::new(IN_USE));
    }
    if !archived && active_count(&mut tx, tenant_id).await? <= 1 {
        return Err(ServerFnError::new(LAST_ACTIVE));
    }
    // A request created since the check holds the row through its foreign
    // key: the delete then fails and reads like the checked case.
    sqlx::query("DELETE FROM leave_types WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await
        .map_err(|err| match &err {
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => {
                ServerFnError::new(IN_USE)
            }
            _ => err.into(),
        })?;
    tx.commit().await?;
    Ok(())
}

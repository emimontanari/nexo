//! Server fns of the shift-template catalog (S10 of
//! `odd/tasks/asistencia.md`, issue #65): admin only, always inside the
//! caller's organization. An unknown, malformed or other-tenant id gets
//! [`NOT_FOUND`](super::types::NOT_FOUND), and nothing is written.

use leptos::prelude::*;
use uuid::Uuid;

use super::types::ShiftInput;

/// Every template of the organization (archived ones too), with how many
/// assignments use it in the current week.
#[server]
pub async fn admin_shift_templates() -> Result<Vec<super::types::ShiftTemplate>, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::list(&pool, admin.tenant_id).await
    };
    crate::leaves::failures::logged("admin_shift_templates", admin.tenant_id, result.await)
}

/// Creates a shift template.
#[server]
pub async fn create_shift_template(input: ShiftInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::create(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::logged("create_shift_template", admin.tenant_id, result.await)
}

/// Changes the name, colour and hours of a shift template.
#[server]
pub async fn update_shift_template(id: String, input: ShiftInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update(&pool, admin.tenant_id, &id, &input).await
    };
    crate::leaves::failures::logged("update_shift_template", admin.tenant_id, result.await)
}

/// Archives a shift template: no longer offered, kept for the assignments
/// that already use it.
#[server]
pub async fn archive_shift_template(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_archived(&pool, admin.tenant_id, &id, true).await
    };
    crate::leaves::failures::logged("archive_shift_template", admin.tenant_id, result.await)
}

/// Offers an archived shift template again.
#[server]
pub async fn restore_shift_template(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_archived(&pool, admin.tenant_id, &id, false).await
    };
    crate::leaves::failures::logged("restore_shift_template", admin.tenant_id, result.await)
}

/// The database side of these server fns (also used by the tests).
#[cfg(feature = "ssr")]
pub mod ssr {
    use super::super::types::{
        normalize_color, normalize_name, parse_range, ShiftInput, ShiftTemplate, NAME_TAKEN,
        NOT_FOUND,
    };
    use chrono::{Datelike, Days, NaiveDate, NaiveTime};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool, Postgres, Transaction};
    use uuid::Uuid;

    /// The name, colour and hours of `input`, or the field's message.
    pub struct Valid {
        pub name: String,
        pub color: String,
        pub start: NaiveTime,
        pub end: NaiveTime,
    }

    pub fn validate(input: &ShiftInput) -> Result<Valid, ServerFnError> {
        let name = normalize_name(&input.name).map_err(ServerFnError::new)?;
        let color = normalize_color(&input.color).map_err(ServerFnError::new)?;
        let (start, end) =
            parse_range(&input.start_time, &input.end_time).map_err(ServerFnError::new)?;
        Ok(Valid {
            name,
            color,
            start,
            end,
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
    /// ends, so the name check sees every write that committed before.
    async fn lock_catalog(conn: &mut PgConnection, tenant_id: Uuid) -> Result<(), ServerFnError> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("catalog:shifts:{tenant_id}"))
            .execute(conn)
            .await?;
        Ok(())
    }

    async fn locked(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Transaction<'static, Postgres>, ServerFnError> {
        let mut tx = pool.begin().await?;
        lock_catalog(&mut tx, tenant_id).await?;
        Ok(tx)
    }

    fn not_found() -> ServerFnError {
        ServerFnError::new(NOT_FOUND)
    }

    /// The template `raw_id` of the tenant with its name and whether it is
    /// archived; malformed, unknown and other-tenant ids all get
    /// [`NOT_FOUND`].
    async fn find(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        raw_id: &str,
    ) -> Result<(Uuid, String, bool), ServerFnError> {
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| not_found())?;
        sqlx::query_as(
            "SELECT id, name, archived_at IS NOT NULL FROM shifts \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(not_found)
    }

    /// Whether another active template of the tenant is called `name`,
    /// ignoring case.
    async fn name_taken(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, ServerFnError> {
        let taken = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM shifts \
             WHERE tenant_id = $1 AND archived_at IS NULL AND lower(name) = lower($2) \
               AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(tenant_id)
        .bind(name)
        .bind(except)
        .fetch_one(conn)
        .await?;
        Ok(taken)
    }

    /// The Monday of `date`'s week.
    fn monday_of(date: NaiveDate) -> NaiveDate {
        date.checked_sub_days(Days::new(date.weekday().num_days_from_monday() as u64))
            .unwrap_or(date)
    }

    /// Every template of the tenant with its assignments in the current
    /// week (the company's week, in its zone): active first, then archived,
    /// each by start time and name.
    pub async fn list(pool: &PgPool, tenant_id: Uuid) -> Result<Vec<ShiftTemplate>, ServerFnError> {
        let today = crate::leaves::clock::today(pool, tenant_id).await?;
        let first = monday_of(today);
        let last = first.checked_add_days(Days::new(6)).unwrap_or(first);
        let rows = sqlx::query_as::<_, ShiftTemplate>(
            "SELECT s.id, s.name, s.color, s.start_time, s.end_time, \
                    s.archived_at IS NOT NULL AS archived, \
                    (SELECT COUNT(*) FROM shift_assignments sa \
                     WHERE sa.tenant_id = s.tenant_id AND sa.shift_id = s.id \
                       AND sa.date BETWEEN $2 AND $3) AS assignments \
             FROM shifts s WHERE s.tenant_id = $1 \
             ORDER BY s.archived_at IS NOT NULL, s.start_time, lower(s.name)",
        )
        .bind(tenant_id)
        .bind(first)
        .bind(last)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Creates a template; the name must be free among the active ones.
    pub async fn create(
        pool: &PgPool,
        tenant_id: Uuid,
        input: &ShiftInput,
    ) -> Result<Uuid, ServerFnError> {
        let valid = validate(input)?;
        let mut tx = locked(pool, tenant_id).await?;
        if name_taken(&mut tx, tenant_id, &valid.name, None).await? {
            return Err(ServerFnError::new(NAME_TAKEN));
        }
        let id = sqlx::query_scalar(
            "INSERT INTO shifts (tenant_id, name, color, start_time, end_time) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(tenant_id)
        .bind(&valid.name)
        .bind(&valid.color)
        .bind(valid.start)
        .bind(valid.end)
        .fetch_one(&mut *tx)
        .await
        .map_err(name_conflict)?;
        tx.commit().await?;
        Ok(id)
    }

    /// Changes a template; the name must be free among the other active
    /// ones.
    pub async fn update(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        input: &ShiftInput,
    ) -> Result<(), ServerFnError> {
        let valid = validate(input)?;
        let mut tx = locked(pool, tenant_id).await?;
        let (id, _, archived) = find(&mut tx, tenant_id, raw_id).await?;
        // An archived template holds no name, so only an active one checks it.
        if !archived && name_taken(&mut tx, tenant_id, &valid.name, Some(id)).await? {
            return Err(ServerFnError::new(NAME_TAKEN));
        }
        sqlx::query(
            "UPDATE shifts SET name = $3, color = $4, start_time = $5, end_time = $6 \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&valid.name)
        .bind(&valid.color)
        .bind(valid.start)
        .bind(valid.end)
        .execute(&mut *tx)
        .await
        .map_err(name_conflict)?;
        tx.commit().await?;
        Ok(())
    }

    /// Archives a template (no longer offered) or offers it again; a
    /// restore checks the name again, since an archived one freed it.
    pub async fn set_archived(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        archived: bool,
    ) -> Result<(), ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let (id, name, was_archived) = find(&mut tx, tenant_id, raw_id).await?;
        if archived == was_archived {
            return Ok(());
        }
        if !archived && name_taken(&mut tx, tenant_id, &name, Some(id)).await? {
            return Err(ServerFnError::new(NAME_TAKEN));
        }
        sqlx::query(
            "UPDATE shifts \
             SET archived_at = CASE WHEN $3 THEN now() ELSE NULL END \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(archived)
        .execute(&mut *tx)
        .await
        .map_err(name_conflict)?;
        tx.commit().await?;
        Ok(())
    }
}

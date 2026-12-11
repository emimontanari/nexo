//! Server fns of the "Repositorio de turnos" (S10 and S14 of
//! `odd/tasks/asistencia.md`): admin only, always inside the caller's
//! organization. An unknown, malformed or other-tenant id gets
//! [`NOT_FOUND`](super::types::NOT_FOUND), and nothing is written.

use leptos::prelude::*;
use uuid::Uuid;

use super::types::{Removal, ShiftInput};

/// Every shift of the organization (archived ones too) with its ranges,
/// description and whether some assignment uses it.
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

/// Changes the name, colour, ranges and description of a shift.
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

/// Removes a shift from the repository: deleted when no assignment uses
/// it, archived otherwise (no longer offered, kept for those assignments).
#[server]
pub async fn delete_shift_template(id: String) -> Result<Removal, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::remove(&pool, admin.tenant_id, &id).await
    };
    crate::leaves::failures::logged("delete_shift_template", admin.tenant_id, result.await)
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
        normalize_color, normalize_description, normalize_name, parse_ranges, Removal, ShiftInput,
        ShiftRange, ShiftTemplate, NAME_TAKEN, NOT_FOUND,
    };
    use chrono::NaiveTime;
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool, Postgres, Transaction};
    use uuid::Uuid;

    /// Every range of the shift aliased `s`, in order, as one flat `time[]`
    /// column named `ranges` (`[start, end, start, end, …]`): the row's own
    /// range first, then its extra ones by position (migration 0033). Every
    /// reader of a shift's hours selects it and reads it as
    /// [`ShiftRanges`](super::super::types::ShiftRanges).
    pub const RANGES_OF_S: &str = "ARRAY[s.start_time, s.end_time] || ARRAY( \
            SELECT t FROM shift_ranges r \
            CROSS JOIN LATERAL (VALUES (1, r.start_time), (2, r.end_time)) AS v (k, t) \
            WHERE r.tenant_id = s.tenant_id AND r.shift_id = s.id \
            ORDER BY r.position, v.k \
        ) AS ranges";

    /// The name, colour, ranges and description of `input`, or the
    /// field's message.
    pub struct Valid {
        pub name: String,
        pub color: String,
        pub ranges: Vec<ShiftRange>,
        pub description: String,
    }

    pub fn validate(input: &ShiftInput) -> Result<Valid, ServerFnError> {
        let name = normalize_name(&input.name).map_err(ServerFnError::new)?;
        let color = normalize_color(&input.color).map_err(ServerFnError::new)?;
        let ranges = parse_ranges(&input.ranges).map_err(ServerFnError::new)?;
        let description = normalize_description(&input.description).map_err(ServerFnError::new)?;
        Ok(Valid {
            name,
            color,
            ranges,
            description,
        })
    }

    impl Valid {
        /// The first range: the row's own `start_time` / `end_time`.
        fn first(&self) -> ShiftRange {
            self.ranges[0]
        }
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

    /// The shift `raw_id` of the tenant with its name and whether it is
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

    /// Whether another active shift of the tenant is called `name`,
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

    /// Replaces the extra ranges of shift `id` (the second one onwards)
    /// with `extra`, numbered from position 2 in order.
    async fn write_extra_ranges(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Uuid,
        extra: &[ShiftRange],
    ) -> Result<(), ServerFnError> {
        sqlx::query("DELETE FROM shift_ranges WHERE tenant_id = $1 AND shift_id = $2")
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        let starts: Vec<NaiveTime> = extra.iter().map(|range| range.start).collect();
        let ends: Vec<NaiveTime> = extra.iter().map(|range| range.end).collect();
        sqlx::query(
            "INSERT INTO shift_ranges (tenant_id, shift_id, position, start_time, end_time) \
             SELECT $1, $2, r.n + 1, r.start_time, r.end_time \
             FROM UNNEST($3::time[], $4::time[]) WITH ORDINALITY AS r (start_time, end_time, n)",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(starts)
        .bind(ends)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// Every shift of the tenant with its ranges and whether an assignment
    /// uses it: active first, then archived, each by start time and name.
    pub async fn list(pool: &PgPool, tenant_id: Uuid) -> Result<Vec<ShiftTemplate>, ServerFnError> {
        let rows = sqlx::query_as::<_, ShiftTemplate>(&format!(
            "SELECT s.id, s.name, s.color, s.description, {RANGES_OF_S}, \
                    s.archived_at IS NOT NULL AS archived, \
                    EXISTS (SELECT 1 FROM shift_assignments sa \
                            WHERE sa.tenant_id = s.tenant_id AND sa.shift_id = s.id) AS in_use \
             FROM shifts s WHERE s.tenant_id = $1 \
             ORDER BY s.archived_at IS NOT NULL, s.start_time, lower(s.name)"
        ))
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Creates a shift; the name must be free among the active ones.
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
        let first = valid.first();
        let id = sqlx::query_scalar(
            "INSERT INTO shifts (tenant_id, name, color, start_time, end_time, description) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(tenant_id)
        .bind(&valid.name)
        .bind(&valid.color)
        .bind(first.start)
        .bind(first.end)
        .bind(&valid.description)
        .fetch_one(&mut *tx)
        .await
        .map_err(name_conflict)?;
        write_extra_ranges(&mut tx, tenant_id, id, &valid.ranges[1..]).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Changes a shift; the name must be free among the other active ones.
    pub async fn update(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        input: &ShiftInput,
    ) -> Result<(), ServerFnError> {
        let valid = validate(input)?;
        let mut tx = locked(pool, tenant_id).await?;
        let (id, _, archived) = find(&mut tx, tenant_id, raw_id).await?;
        // An archived shift holds no name, so only an active one checks it.
        if !archived && name_taken(&mut tx, tenant_id, &valid.name, Some(id)).await? {
            return Err(ServerFnError::new(NAME_TAKEN));
        }
        let first = valid.first();
        sqlx::query(
            "UPDATE shifts SET name = $3, color = $4, start_time = $5, end_time = $6, \
                               description = $7 \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&valid.name)
        .bind(&valid.color)
        .bind(first.start)
        .bind(first.end)
        .bind(&valid.description)
        .execute(&mut *tx)
        .await
        .map_err(name_conflict)?;
        write_extra_ranges(&mut tx, tenant_id, id, &valid.ranges[1..]).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Removes a shift: deleted (with its ranges) when no assignment uses
    /// it, archived otherwise.
    pub async fn remove(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
    ) -> Result<Removal, ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let (id, _, archived) = find(&mut tx, tenant_id, raw_id).await?;
        // The extra ranges go with the row (ON DELETE CASCADE). Any
        // assignment pointing at the id keeps the row: the foreign key of
        // `shift_assignments` is on the id alone.
        let deleted = sqlx::query(
            "DELETE FROM shifts s WHERE s.id = $1 AND s.tenant_id = $2 \
               AND NOT EXISTS (SELECT 1 FROM shift_assignments sa WHERE sa.shift_id = s.id)",
        )
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if deleted == 0 && !archived {
            sqlx::query("UPDATE shifts SET archived_at = now() WHERE id = $1 AND tenant_id = $2")
                .bind(id)
                .bind(tenant_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(if deleted == 0 {
            Removal::Archived
        } else {
            Removal::Deleted
        })
    }

    /// Archives a shift (no longer offered) or offers it again; a restore
    /// checks the name again, since an archived one freed it.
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

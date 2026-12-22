//! Server fns of the "Repositorio de turnos" (S10 and S14 of
//! `odd/tasks/asistencia.md`): every write is admin only and the two lists
//! are read by leaders too (they assign these shifts and patterns to their
//! team, S15), always inside the caller's organization. An unknown, malformed or other-tenant id gets
//! [`NOT_FOUND`](super::types::NOT_FOUND), and nothing is written.
//!
//! The "Plantillas de turnos" tab has its own five functions further down
//! (S13 and S14): a pattern stores its name, its optional description and
//! its days, every day either one of the company's shifts or a rest day.
//! They share the catalog lock, the composite tenant keys and the range
//! reader of the shifts, so nothing of those rules is written twice.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use uuid::Uuid;

use super::types::{PatternInput, Removal, ShiftInput};

/// Every shift of the organization (archived ones too) with its ranges,
/// description and whether some assignment uses it. RR.HH. and leaders read
/// it (a leader assigns these shifts to their team, S15); only RR.HH.
/// writes it.
#[server]
pub async fn admin_shift_templates() -> Result<Vec<super::types::ShiftTemplate>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::ShiftCatalogView).await?;
    let result = async {
        let pool = pool().await?;
        ssr::list(&pool, user.tenant_id).await
    };
    crate::leaves::failures::masked("admin_shift_templates", user.tenant_id, result.await)
}

/// Creates a shift template.
#[server]
pub async fn create_shift_template(input: ShiftInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::create(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::masked("create_shift_template", admin.tenant_id, result.await)
}

/// Changes the name, colour, ranges and description of a shift.
#[server]
pub async fn update_shift_template(id: String, input: ShiftInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update(&pool, admin.tenant_id, &id, &input).await
    };
    crate::leaves::failures::masked("update_shift_template", admin.tenant_id, result.await)
}

/// Removes a shift from the repository: deleted when no assignment uses
/// it, archived otherwise (no longer offered, kept for those assignments).
#[server]
pub async fn delete_shift_template(id: String) -> Result<Removal, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::remove(&pool, admin.tenant_id, &id).await
    };
    crate::leaves::failures::masked("delete_shift_template", admin.tenant_id, result.await)
}

/// Offers an archived shift template again.
#[server]
pub async fn restore_shift_template(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_archived(&pool, admin.tenant_id, &id, false).await
    };
    crate::leaves::failures::masked("restore_shift_template", admin.tenant_id, result.await)
}

/// Every shift pattern of the organization (archived ones too) with its
/// days, in order. RR.HH. and leaders read it, like the shifts; only RR.HH.
/// writes it.
#[server]
pub async fn admin_shift_patterns() -> Result<Vec<super::types::ShiftPattern>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::ShiftCatalogView).await?;
    let result = async {
        let pool = pool().await?;
        ssr::list_patterns(&pool, user.tenant_id).await
    };
    crate::leaves::failures::masked("admin_shift_patterns", user.tenant_id, result.await)
}

/// Creates a shift pattern. The days travel as JSON: the URL encoding
/// drops a list element whose only field is empty, so every rest day
/// (`shift_id: None`) would vanish on the way and the cycle come out
/// shorter.
#[server(input = Json)]
pub async fn create_shift_pattern(input: PatternInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::create_pattern(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::masked("create_shift_pattern", admin.tenant_id, result.await)
}

/// Changes the name, description and days of a shift pattern (JSON, like
/// [`create_shift_pattern`]).
#[server(input = Json)]
pub async fn update_shift_pattern(id: String, input: PatternInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update_pattern(&pool, admin.tenant_id, &id, &input).await
    };
    crate::leaves::failures::masked("update_shift_pattern", admin.tenant_id, result.await)
}

/// Removes a shift pattern from the repository, with its days; a pattern
/// somebody has assigned is archived instead (kept for that schedule). The
/// result says which of the two happened.
#[server]
pub async fn delete_shift_pattern(id: String) -> Result<Removal, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::remove_pattern(&pool, admin.tenant_id, &id).await
    };
    crate::leaves::failures::masked("delete_shift_pattern", admin.tenant_id, result.await)
}

/// Offers an archived shift pattern again.
#[server]
pub async fn restore_shift_pattern(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::ShiftCatalogEdit).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_pattern_archived(&pool, admin.tenant_id, &id, false).await
    };
    crate::leaves::failures::masked("restore_shift_pattern", admin.tenant_id, result.await)
}

/// The database side of these server fns (also used by the tests).
#[cfg(feature = "ssr")]
pub mod ssr {
    use super::super::types::{
        normalize_color, normalize_description, normalize_name, parse_ranges, validate_pattern,
        PatternDay, PatternInput, PatternShift, Removal, ShiftInput, ShiftPattern, ShiftRange,
        ShiftRanges, ShiftTemplate, NAME_TAKEN, NOT_FOUND, PATTERN_NAME_TAKEN, PATTERN_NOT_FOUND,
        PATTERN_SHIFT_NOT_FOUND,
    };
    use chrono::NaiveTime;
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool, Postgres, Transaction};
    use std::collections::{HashMap, HashSet};
    use uuid::Uuid;

    /// Every range of the shift aliased `s`, in order, as one flat `time[]`
    /// column named `ranges` (`[start, end, start, end, …]`): the row's own
    /// range first, then its extra ones by position (migration 0034). Every
    /// reader of a shift's hours selects it and reads it as
    /// [`ShiftRanges`](super::super::types::ShiftRanges).
    pub const RANGES_OF_S: &str = "ARRAY[s.start_time, s.end_time] || ARRAY( \
            SELECT t FROM shift_ranges r \
            CROSS JOIN LATERAL (VALUES (1, r.start_time), (2, r.end_time)) AS v (k, t) \
            WHERE r.tenant_id = s.tenant_id AND r.shift_id = s.id \
            ORDER BY r.position, v.k \
        ) AS ranges";

    /// [`RANGES_OF_S`] without the name of its column, for a query that
    /// computes the ranges of a day of a pattern and names the column itself.
    pub(crate) fn ranges_expr_of_s() -> &'static str {
        RANGES_OF_S
            .strip_suffix(" AS ranges")
            .expect("RANGES_OF_S keeps the name of its column")
    }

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

    /// Serializes the catalog writes of one tenant until the transaction
    /// ends, so the name check sees every write that committed before. Also
    /// taken by whoever writes a schedule entry: a shift armed from scratch
    /// is a catalog write too (`assignment::ssr`).
    pub(crate) async fn locked(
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
    pub(crate) async fn find(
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

    /// Every shift of the tenant with its ranges and whether an assignment,
    /// a shift pattern or a schedule entry uses it: active first, then
    /// archived, each by start time and name.
    pub async fn list(pool: &PgPool, tenant_id: Uuid) -> Result<Vec<ShiftTemplate>, ServerFnError> {
        let rows = sqlx::query_as::<_, ShiftTemplate>(&format!(
            "SELECT s.id, s.name, s.color, s.description, {RANGES_OF_S}, \
                    s.archived_at IS NOT NULL AS archived, \
                    (EXISTS (SELECT 1 FROM shift_assignments sa \
                             WHERE sa.tenant_id = s.tenant_id AND sa.shift_id = s.id) \
                     OR EXISTS (SELECT 1 FROM shift_pattern_days d \
                                WHERE d.tenant_id = s.tenant_id AND d.shift_id = s.id) \
                     OR EXISTS (SELECT 1 FROM shift_entry_rules r \
                                WHERE r.tenant_id = s.tenant_id AND r.shift_id = s.id)) AS in_use \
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
        let mut tx = locked(pool, tenant_id).await?;
        let id = create_locked(&mut tx, tenant_id, input).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Creates a shift on the caller's transaction, which must already hold
    /// the catalog lock ([`locked`]): the schedule's "armar un turno desde
    /// cero" writes a repository shift and its entry in one transaction.
    pub(crate) async fn create_locked(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        input: &ShiftInput,
    ) -> Result<Uuid, ServerFnError> {
        let valid = validate(input)?;
        if name_taken(conn, tenant_id, &valid.name, None).await? {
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
        .fetch_one(&mut *conn)
        .await
        .map_err(name_conflict)?;
        write_extra_ranges(conn, tenant_id, id, &valid.ranges[1..]).await?;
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
        update_locked(&mut tx, tenant_id, raw_id, &valid).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Changes a shift on the caller's transaction, which must already hold
    /// the catalog lock ([`locked`]): "Editar turno" of the grid writes the
    /// shift and the rule of the day in one transaction.
    pub(crate) async fn update_locked(
        tx: &mut PgConnection,
        tenant_id: Uuid,
        raw_id: &str,
        valid: &Valid,
    ) -> Result<(), ServerFnError> {
        let (id, _, archived) = find(tx, tenant_id, raw_id).await?;
        // An archived shift holds no name, so only an active one checks it.
        if !archived && name_taken(tx, tenant_id, &valid.name, Some(id)).await? {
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
        write_extra_ranges(tx, tenant_id, id, &valid.ranges[1..]).await
    }

    /// Removes a shift: deleted (with its ranges) when no assignment, shift
    /// pattern or schedule entry uses it, archived otherwise.
    pub async fn remove(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
    ) -> Result<Removal, ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let (id, _, archived) = find(&mut tx, tenant_id, raw_id).await?;
        // The extra ranges go with the row (ON DELETE CASCADE). Any
        // assignment, pattern day or schedule entry pointing at the id keeps
        // the row: the foreign keys are on the id alone.
        let deleted = sqlx::query(
            "DELETE FROM shifts s WHERE s.id = $1 AND s.tenant_id = $2 \
               AND NOT EXISTS (SELECT 1 FROM shift_assignments sa WHERE sa.shift_id = s.id) \
               AND NOT EXISTS (SELECT 1 FROM shift_pattern_days d \
                               WHERE d.tenant_id = s.tenant_id AND d.shift_id = s.id) \
               AND NOT EXISTS (SELECT 1 FROM shift_entry_rules r \
                               WHERE r.tenant_id = s.tenant_id AND r.shift_id = s.id)",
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

    // -----------------------------------------------------------------------
    // Shift patterns ("Plantillas de turnos", S13 and S14)
    // -----------------------------------------------------------------------

    /// One stored day, joined with its shift (none for a rest day) and the
    /// ranges of that shift.
    #[derive(sqlx::FromRow)]
    struct DayRow {
        pattern_id: Uuid,
        shift_id: Option<Uuid>,
        shift_name: Option<String>,
        color: Option<String>,
        description: Option<String>,
        #[sqlx(try_from = "Vec<NaiveTime>")]
        ranges: ShiftRanges,
    }

    /// The days of every pattern of the tenant (or only of `ids`, when it is
    /// given), in order. A rest day has no shift: `shift_id` is NULL and it
    /// carries no range. A worked day reads the hours of its shift the one
    /// way every reader does ([`RANGES_OF_S`]).
    fn days_of_patterns() -> String {
        let ranges = ranges_expr_of_s();
        format!(
            "SELECT d.pattern_id, d.shift_id, s.name AS shift_name, s.color, s.description, \
                    CASE WHEN d.shift_id IS NULL THEN ARRAY[]::time[] \
                         ELSE ({ranges}) END AS ranges \
             FROM shift_pattern_days d \
             LEFT JOIN shifts s ON s.tenant_id = d.tenant_id AND s.id = d.shift_id \
             WHERE d.tenant_id = $1 AND ($2::uuid[] IS NULL OR d.pattern_id = ANY($2)) \
             ORDER BY d.pattern_id, d.position"
        )
    }

    /// The day of `row`: its shift, or the rest day.
    fn day_of(row: DayRow) -> PatternDay {
        match (row.shift_id, row.shift_name) {
            (Some(id), Some(name)) => PatternDay::worked(PatternShift {
                id,
                name,
                color: row.color.unwrap_or_default(),
                ranges: row.ranges,
                description: row.description.unwrap_or_default(),
            }),
            _ => PatternDay::rest(),
        }
    }

    /// The days of the patterns `ids` of the tenant (`None` is all of
    /// them), in order and keyed by pattern: the one reader of the days of a
    /// pattern, shared by the repository and the schedule.
    pub(crate) async fn pattern_days(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        ids: Option<&[Uuid]>,
    ) -> Result<HashMap<Uuid, Vec<PatternDay>>, ServerFnError> {
        let stored: Vec<DayRow> = sqlx::query_as(&days_of_patterns())
            .bind(tenant_id)
            .bind(ids)
            .fetch_all(conn)
            .await?;
        let mut days: HashMap<Uuid, Vec<PatternDay>> = HashMap::new();
        for row in stored {
            days.entry(row.pattern_id).or_default().push(day_of(row));
        }
        Ok(days)
    }

    fn pattern_not_found() -> ServerFnError {
        ServerFnError::new(PATTERN_NOT_FOUND)
    }

    fn pattern_name_conflict(err: sqlx::Error) -> ServerFnError {
        match &err {
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                ServerFnError::new(PATTERN_NAME_TAKEN)
            }
            _ => err.into(),
        }
    }

    /// The pattern `raw_id` of the tenant with its name and whether it is
    /// archived; malformed, unknown and other-tenant ids all get
    /// [`PATTERN_NOT_FOUND`].
    pub(crate) async fn find_pattern(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        raw_id: &str,
    ) -> Result<(Uuid, String, bool), ServerFnError> {
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| pattern_not_found())?;
        sqlx::query_as(
            "SELECT id, name, archived_at IS NOT NULL FROM shift_patterns \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(pattern_not_found)
    }

    /// Whether another active pattern of the tenant is called `name`,
    /// ignoring case.
    async fn pattern_name_taken(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, ServerFnError> {
        let taken = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM shift_patterns \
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

    /// Whether some day points at a shift that is not one of the tenant's
    /// (an archived shift it already used is fine).
    async fn shifts_missing(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        days: &[Option<Uuid>],
    ) -> Result<bool, ServerFnError> {
        let wanted: HashSet<Uuid> = days.iter().flatten().copied().collect();
        if wanted.is_empty() {
            return Ok(false);
        }
        let found: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM shifts WHERE tenant_id = $1 AND id = ANY($2)")
                .bind(tenant_id)
                .bind(wanted.into_iter().collect::<Vec<Uuid>>())
                .fetch_one(conn)
                .await?;
        Ok(found as usize != days.iter().flatten().collect::<HashSet<_>>().len())
    }

    /// Replaces the days of pattern `id` with `days`, numbered from 1 in
    /// order; `None` is a rest day.
    async fn write_days(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Uuid,
        days: &[Option<Uuid>],
    ) -> Result<(), ServerFnError> {
        sqlx::query("DELETE FROM shift_pattern_days WHERE tenant_id = $1 AND pattern_id = $2")
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        sqlx::query(
            "INSERT INTO shift_pattern_days (tenant_id, pattern_id, position, shift_id) \
             SELECT $1, $2, d.n, d.shift_id \
             FROM UNNEST($3::uuid[]) WITH ORDINALITY AS d (shift_id, n)",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(days.to_vec())
        .execute(conn)
        .await?;
        Ok(())
    }

    /// Every pattern of the tenant with its days and whether somebody has
    /// it assigned (the same test [`remove_pattern`] deletes by): active
    /// first, then archived, each by name.
    pub async fn list_patterns(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<ShiftPattern>, ServerFnError> {
        let rows: Vec<(Uuid, String, String, bool, bool)> = sqlx::query_as(
            "SELECT p.id, p.name, p.description, p.archived_at IS NOT NULL, \
                    EXISTS (SELECT 1 FROM shift_pattern_assignments a \
                            WHERE a.tenant_id = p.tenant_id AND a.pattern_id = p.id) \
             FROM shift_patterns p WHERE p.tenant_id = $1 \
             ORDER BY p.archived_at IS NOT NULL, lower(p.name)",
        )
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        let mut conn = pool.acquire().await?;
        let mut days = pattern_days(&mut conn, tenant_id, None).await?;
        drop(conn);
        Ok(rows
            .into_iter()
            .map(|(id, name, description, archived, in_use)| ShiftPattern {
                id,
                name,
                description,
                archived,
                in_use,
                days: days.remove(&id).unwrap_or_default(),
            })
            .collect())
    }

    /// Creates a pattern; the name must be free among the active ones and
    /// every day must point at a shift of the company.
    pub async fn create_pattern(
        pool: &PgPool,
        tenant_id: Uuid,
        input: &PatternInput,
    ) -> Result<Uuid, ServerFnError> {
        let valid = validate_pattern(input).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        if pattern_name_taken(&mut tx, tenant_id, &valid.name, None).await? {
            return Err(ServerFnError::new(PATTERN_NAME_TAKEN));
        }
        if shifts_missing(&mut tx, tenant_id, &valid.days).await? {
            return Err(ServerFnError::new(PATTERN_SHIFT_NOT_FOUND));
        }
        let id = sqlx::query_scalar(
            "INSERT INTO shift_patterns (tenant_id, name, description) \
             VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(tenant_id)
        .bind(&valid.name)
        .bind(&valid.description)
        .fetch_one(&mut *tx)
        .await
        .map_err(pattern_name_conflict)?;
        write_days(&mut tx, tenant_id, id, &valid.days).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// Changes a pattern; the name must be free among the other active ones
    /// and every day must point at a shift of the company.
    pub async fn update_pattern(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        input: &PatternInput,
    ) -> Result<(), ServerFnError> {
        let valid = validate_pattern(input).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        let (id, _, archived) = find_pattern(&mut tx, tenant_id, raw_id).await?;
        // An archived pattern holds no name, so only an active one checks it.
        if !archived && pattern_name_taken(&mut tx, tenant_id, &valid.name, Some(id)).await? {
            return Err(ServerFnError::new(PATTERN_NAME_TAKEN));
        }
        if shifts_missing(&mut tx, tenant_id, &valid.days).await? {
            return Err(ServerFnError::new(PATTERN_SHIFT_NOT_FOUND));
        }
        sqlx::query(
            "UPDATE shift_patterns SET name = $3, description = $4 \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&valid.name)
        .bind(&valid.description)
        .execute(&mut *tx)
        .await
        .map_err(pattern_name_conflict)?;
        write_days(&mut tx, tenant_id, id, &valid.days).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Removes a pattern with its days when nobody has it assigned; a
    /// pattern a schedule entry points at is archived instead (the row is
    /// kept, the way a shift in use is), so nobody's schedule disappears.
    pub async fn remove_pattern(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
    ) -> Result<Removal, ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let (id, _, archived) = find_pattern(&mut tx, tenant_id, raw_id).await?;
        // The days go with the row (ON DELETE CASCADE).
        let deleted = sqlx::query(
            "DELETE FROM shift_patterns p WHERE p.id = $1 AND p.tenant_id = $2 \
               AND NOT EXISTS (SELECT 1 FROM shift_pattern_assignments a \
                               WHERE a.tenant_id = p.tenant_id AND a.pattern_id = p.id)",
        )
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if deleted == 0 && !archived {
            sqlx::query(
                "UPDATE shift_patterns SET archived_at = now() WHERE id = $1 AND tenant_id = $2",
            )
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

    /// Archives a pattern (no longer offered, its name free again) or offers
    /// it again; a restore checks the name again, since an archived one
    /// freed it.
    pub async fn set_pattern_archived(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        archived: bool,
    ) -> Result<(), ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let (id, name, was_archived) = find_pattern(&mut tx, tenant_id, raw_id).await?;
        if archived == was_archived {
            return Ok(());
        }
        if !archived && pattern_name_taken(&mut tx, tenant_id, &name, Some(id)).await? {
            return Err(ServerFnError::new(PATTERN_NAME_TAKEN));
        }
        sqlx::query(
            "UPDATE shift_patterns \
             SET archived_at = CASE WHEN $3 THEN now() ELSE NULL END \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(archived)
        .execute(&mut *tx)
        .await
        .map_err(pattern_name_conflict)?;
        tx.commit().await?;
        Ok(())
    }
}

//! The segmentation on the database (see `super`). The functions that
//! manage it check Administrador themselves; [`axes`],
//! [`person_segments`] and [`assign_in`] are for callers that already
//! resolved who asks, always for one company.
//!
//! Locks, always in this order: the company's segmentation (names, order
//! and deletions: [`lock`]), then the rows of its values. An assignment
//! only shares its value's row, so two people are assigned at once, and
//! archiving or deleting a value waits for the assignments in progress.

use leptos::prelude::ServerFnError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::audience::ssr::posts_addressed;
use super::*;
use crate::auth::AuthUser;
use crate::employees::ssr::{employee_in_tenant, EMPLOYEE_NOT_FOUND};
use crate::employees::users::ssr::literal;
use crate::employees::users::{MAX_SEARCH_CHARS, SEARCH_TOO_LONG};
use crate::people::PAGE_SIZE;
use crate::permissions::ssr::{AdminOnly, Grants};
use crate::permissions::{Permission, SystemRole};
use crate::settings::catalog::{normalize, MAX_NAME_CHARS, NAME_TOO_LONG};

/// RR.HH. only.
fn allowed(actor: &AuthUser) -> Result<(), ServerFnError> {
    const { AdminOnly::new(Permission::Segmentation) }.check(actor)
}

/// Where the values of an axis live.
enum Source {
    /// A catalogue of Ajustes: its table and the legajo's column.
    System {
        table: &'static str,
        column: &'static str,
    },
    /// One of the company's own, by its id.
    Custom(Uuid),
}

impl From<AxisKey> for Source {
    fn from(axis: AxisKey) -> Self {
        let (table, column) = match axis {
            AxisKey::Area => ("departments", "department_id"),
            AxisKey::Position => ("positions", "position_id"),
            AxisKey::Location => ("locations", "location_id"),
            AxisKey::Custom(id) => return Source::Custom(id),
        };
        Source::System { table, column }
    }
}

/// The id of one of the company's own axes; an axis of the system is not
/// written here.
fn own(axis: AxisKey) -> Result<Uuid, ServerFnError> {
    match axis {
        AxisKey::Custom(id) => Ok(id),
        _ => Err(ServerFnError::new(SYSTEM_AXIS)),
    }
}

/// `raw` as a name is stored, or its refusal.
fn check_name(raw: &str, required: &'static str) -> Result<String, ServerFnError> {
    let name = normalize(raw);
    if name.is_empty() {
        Err(ServerFnError::new(required))
    } else if name.chars().count() > MAX_NAME_CHARS {
        Err(ServerFnError::new(NAME_TOO_LONG))
    } else {
        Ok(name)
    }
}

// ---------------------------------------------------------------------------
// The read model
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct ValueRow {
    id: Uuid,
    name: String,
    archived: bool,
    total: i64,
    active: i64,
    posts: i64,
}

impl ValueRow {
    fn into_value(self, axis: AxisKey) -> AxisValue {
        AxisValue {
            key: ValueKey { axis, id: self.id },
            name: self.name,
            archived: self.archived,
            people_total: self.total.max(0) as u64,
            people_active: self.active.max(0) as u64,
            posts: self.posts.max(0) as u64,
        }
    }
}

/// The values of `axis` of `tenant_id`, in order, with their people.
async fn values(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    axis: AxisKey,
) -> Result<Vec<AxisValue>, ServerFnError> {
    const COUNTS: &str = "count(e.id) AS total, \
                          count(e.id) FILTER (WHERE e.status = 'active') AS active";
    let rows: Vec<ValueRow> = match Source::from(axis) {
        // The people of an entry are counted as Ajustes does
        // (`crate::settings::catalog`): every legajo that points at it.
        Source::System { table, column } => {
            let posts = posts_addressed("x.tenant_id", &format!("av.{column} = x.id"));
            sqlx::query_as(&format!(
                "SELECT x.id, x.name, false AS archived, {COUNTS}, {posts} AS posts \
                 FROM {table} x \
                 LEFT JOIN employees e ON e.tenant_id = x.tenant_id AND e.{column} = x.id \
                 WHERE x.tenant_id = $1 GROUP BY x.id, x.name ORDER BY x.name, x.id"
            ))
            .bind(tenant_id)
            .fetch_all(conn)
            .await?
        }
        Source::Custom(id) => {
            let posts = posts_addressed("v.tenant_id", "av.value_id = v.id");
            sqlx::query_as(&format!(
                "SELECT v.id, v.name, v.archived_at IS NOT NULL AS archived, {COUNTS}, \
                        {posts} AS posts \
                 FROM segment_values v \
                 LEFT JOIN employee_segments s ON s.tenant_id = v.tenant_id \
                      AND s.axis_id = v.axis_id AND s.value_id = v.id \
                 LEFT JOIN employees e ON e.tenant_id = s.tenant_id AND e.id = s.employee_id \
                 WHERE v.tenant_id = $1 AND v.axis_id = $2 \
                 GROUP BY v.id, v.name, v.archived_at, v.position \
                 ORDER BY v.archived_at IS NOT NULL, v.position"
            ))
            .bind(tenant_id)
            .bind(id)
            .fetch_all(conn)
            .await?
        }
    };
    Ok(rows.into_iter().map(|row| row.into_value(axis)).collect())
}

/// The publications addressed to any value of `axis`, each once.
async fn axis_posts(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    axis: AxisKey,
) -> Result<u64, ServerFnError> {
    let (any, id) = match Source::from(axis) {
        Source::System { column, .. } => (
            format!("av.{column} IS NOT NULL AND $2::uuid IS NULL"),
            None,
        ),
        Source::Custom(id) => ("av.axis_id = $2".to_owned(), Some(id)),
    };
    let posts: i64 = sqlx::query_scalar(&format!("SELECT {}", posts_addressed("$1", &any)))
        .bind(tenant_id)
        .bind(id)
        .fetch_one(conn)
        .await?;
    Ok(posts.max(0) as u64)
}

/// The company's own axes of `tenant_id` (only `id` when given), in order.
async fn own_axes(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<Axis>, ServerFnError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, visibility FROM segment_axes \
         WHERE tenant_id = $1 AND ($2::uuid IS NULL OR id = $2) ORDER BY position",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let mut axes = Vec::with_capacity(rows.len());
    for (id, name, visibility) in rows {
        let key = AxisKey::Custom(id);
        axes.push(Axis {
            key,
            name,
            system: false,
            visibility: stored_visibility(&visibility),
            values: values(&mut *conn, tenant_id, key).await?,
            posts: axis_posts(&mut *conn, tenant_id, key).await?,
        });
    }
    Ok(axes)
}

/// A stored visibility. The table only takes the three slugs; anything else
/// is read as the narrowest, so it never shows more than it should.
fn stored_visibility(slug: &str) -> Visibility {
    Visibility::parse(slug).unwrap_or(Visibility::AdminsOnly)
}

/// Every axis of `tenant_id`: Área, Puesto, Sede, then the company's own in
/// their order. Whoever calls decides which of them its reader may use
/// ([`may_see`]).
pub async fn axes(conn: &mut PgConnection, tenant_id: Uuid) -> Result<Vec<Axis>, ServerFnError> {
    let mut axes = Vec::new();
    for key in AxisKey::SYSTEM {
        axes.push(Axis {
            key,
            name: key.system_name().unwrap_or_default().to_owned(),
            system: true,
            visibility: Visibility::Everyone,
            values: values(&mut *conn, tenant_id, key).await?,
            posts: axis_posts(&mut *conn, tenant_id, key).await?,
        });
    }
    axes.extend(own_axes(conn, tenant_id, None).await?);
    Ok(axes)
}

/// [`axes`] of `actor`'s company, all read at one instant.
pub async fn list(pool: &PgPool, actor: &AuthUser) -> Result<Vec<Axis>, ServerFnError> {
    allowed(actor)?;
    let mut tx = pool.begin().await?;
    snapshot(&mut tx).await?;
    let axes = axes(&mut tx, actor.tenant_id).await?;
    tx.commit().await?;
    Ok(axes)
}

/// Every read of the transaction sees the same instant.
async fn snapshot(conn: &mut PgConnection) -> Result<(), ServerFnError> {
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(conn)
        .await?;
    Ok(())
}

/// Axis `id` of `tenant_id` as it is listed.
async fn read_axis(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<Axis, ServerFnError> {
    own_axes(conn, tenant_id, Some(id))
        .await?
        .pop()
        .ok_or_else(|| ServerFnError::new(AXIS_NOT_FOUND))
}

/// Value `value` of `tenant_id` as it is listed.
async fn read_value(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    value: ValueKey,
) -> Result<AxisValue, ServerFnError> {
    values(conn, tenant_id, value.axis)
        .await?
        .into_iter()
        .find(|found| found.key == value)
        .ok_or_else(|| ServerFnError::new(VALUE_NOT_FOUND))
}

// ---------------------------------------------------------------------------
// Axes
// ---------------------------------------------------------------------------

/// Serializes the names, the order and the deletions of the segmentation
/// of `tenant_id` until the transaction ends.
async fn lock(conn: &mut PgConnection, tenant_id: Uuid) -> Result<(), ServerFnError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("segments:{tenant_id}"))
        .execute(conn)
        .await?;
    Ok(())
}

/// Refuses `name` for an axis of `tenant_id` (other than `id`) when one of
/// the system or of the company has it, ignoring case.
async fn free_axis_name(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Option<Uuid>,
    name: &str,
) -> Result<(), ServerFnError> {
    let lower = name.to_lowercase();
    let system = AxisKey::SYSTEM
        .into_iter()
        .filter_map(AxisKey::system_name)
        .find(|system| system.to_lowercase() == lower);
    if let Some(system) = system {
        return Err(ServerFnError::new(axis_taken(system)));
    }
    let taken: Option<String> = sqlx::query_scalar(
        "SELECT name FROM segment_axes \
         WHERE tenant_id = $1 AND lower(name) = lower($2) AND ($3::uuid IS NULL OR id <> $3)",
    )
    .bind(tenant_id)
    .bind(name)
    .bind(id)
    .fetch_optional(conn)
    .await?;
    match taken {
        Some(existing) => Err(ServerFnError::new(axis_taken(&existing))),
        None => Ok(()),
    }
}

/// Creates an axis of `actor`'s company, after the others.
pub async fn create_axis(
    pool: &PgPool,
    actor: &AuthUser,
    name: &str,
    visibility: Visibility,
) -> Result<Axis, ServerFnError> {
    allowed(actor)?;
    let name = check_name(name, AXIS_NAME_REQUIRED)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock(&mut tx, tenant_id).await?;
    free_axis_name(&mut tx, tenant_id, None, &name).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO segment_axes (tenant_id, name, visibility, position) \
         SELECT $1, $2, $3, COALESCE(MAX(position), 0) + 1 FROM segment_axes WHERE tenant_id = $1 \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(&name)
    .bind(visibility.slug())
    .fetch_one(&mut *tx)
    .await?;
    let axis = read_axis(&mut tx, tenant_id, id).await?;
    tx.commit().await?;
    Ok(axis)
}

/// Renames `axis` and sets who sees its values.
pub async fn update_axis(
    pool: &PgPool,
    actor: &AuthUser,
    axis: AxisKey,
    name: &str,
    visibility: Visibility,
) -> Result<Axis, ServerFnError> {
    allowed(actor)?;
    let id = own(axis)?;
    let name = check_name(name, AXIS_NAME_REQUIRED)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock(&mut tx, tenant_id).await?;
    read_axis(&mut tx, tenant_id, id).await?;
    free_axis_name(&mut tx, tenant_id, Some(id), &name).await?;
    sqlx::query(
        "UPDATE segment_axes SET name = $3, visibility = $4 WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&name)
    .bind(visibility.slug())
    .execute(&mut *tx)
    .await?;
    let axis = read_axis(&mut tx, tenant_id, id).await?;
    tx.commit().await?;
    Ok(axis)
}

/// Deletes `axis` with its values, when none of them is in use
/// ([`value_in_use`]). Its values are locked first, so nobody can receive
/// one meanwhile.
pub async fn delete_axis(
    pool: &PgPool,
    actor: &AuthUser,
    axis: AxisKey,
) -> Result<(), ServerFnError> {
    allowed(actor)?;
    let id = own(axis)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock(&mut tx, tenant_id).await?;
    let axis = read_axis(&mut tx, tenant_id, id).await?;
    // By id, like a publication shares the ones of its audience: the two
    // never wait for each other.
    sqlx::query(
        "SELECT id FROM segment_values WHERE tenant_id = $1 AND axis_id = $2 \
         ORDER BY id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let used = value_in_use(&mut tx, tenant_id, id, None).await?;
    if used.any() {
        return Err(ServerFnError::new(axis_in_use_text(&axis.name, used)));
    }
    for delete in [
        "DELETE FROM segment_values WHERE tenant_id = $1 AND axis_id = $2",
        "DELETE FROM segment_axes WHERE tenant_id = $1 AND id = $2",
    ] {
        sqlx::query(delete)
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

/// What uses value `value` of the company's own axis `axis`, or any of its
/// values (`None`): the people who have it and the publications addressed
/// to it. The one place that knows it.
pub async fn value_in_use(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    axis: Uuid,
    value: Option<Uuid>,
) -> Result<ValueUse, ServerFnError> {
    let posts = posts_addressed(
        "$1",
        "av.axis_id = $2 AND ($3::uuid IS NULL OR av.value_id = $3)",
    );
    let (people, posts): (i64, i64) = sqlx::query_as(&format!(
        "SELECT (SELECT count(*) FROM employee_segments \
                 WHERE tenant_id = $1 AND axis_id = $2 AND ($3::uuid IS NULL OR value_id = $3)), \
                {posts}"
    ))
    .bind(tenant_id)
    .bind(axis)
    .bind(value)
    .fetch_one(conn)
    .await?;
    Ok(ValueUse {
        people: people.max(0) as u64,
        posts: posts.max(0) as u64,
    })
}

/// How a value's row is locked until the transaction ends.
#[derive(Clone, Copy)]
enum RowLock {
    /// To give it to somebody or take it away.
    Share,
    /// To change it or delete it.
    Update,
}

/// Locks `value`, one of the company's own axes of `tenant_id`, and answers
/// its axis' id and whether it is archived.
async fn lock_value(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    value: ValueKey,
    lock: RowLock,
) -> Result<(Uuid, bool), ServerFnError> {
    let axis = own(value.axis)?;
    let lock = match lock {
        RowLock::Share => "FOR SHARE",
        RowLock::Update => "FOR UPDATE",
    };
    let archived: Option<bool> = sqlx::query_scalar(&format!(
        "SELECT archived_at IS NOT NULL FROM segment_values \
         WHERE tenant_id = $1 AND axis_id = $2 AND id = $3 {lock}"
    ))
    .bind(tenant_id)
    .bind(axis)
    .bind(value.id)
    .fetch_optional(conn)
    .await?;
    let archived = archived.ok_or_else(|| ServerFnError::new(VALUE_NOT_FOUND))?;
    Ok((axis, archived))
}

/// Refuses `name` for a value of `axis` (other than `id`) when another one,
/// archived or not, has it, ignoring case.
async fn free_value_name(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    axis: Uuid,
    id: Option<Uuid>,
    name: &str,
) -> Result<(), ServerFnError> {
    let taken: Option<String> = sqlx::query_scalar(
        "SELECT name FROM segment_values \
         WHERE tenant_id = $1 AND axis_id = $2 AND lower(name) = lower($3) \
           AND ($4::uuid IS NULL OR id <> $4)",
    )
    .bind(tenant_id)
    .bind(axis)
    .bind(name)
    .bind(id)
    .fetch_optional(conn)
    .await?;
    match taken {
        Some(existing) => Err(ServerFnError::new(value_taken(&existing))),
        None => Ok(()),
    }
}

/// Adds a value to `axis`, after the others.
pub async fn create_value(
    pool: &PgPool,
    actor: &AuthUser,
    axis: AxisKey,
    name: &str,
) -> Result<AxisValue, ServerFnError> {
    allowed(actor)?;
    let axis_id = own(axis)?;
    let name = check_name(name, VALUE_NAME_REQUIRED)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock(&mut tx, tenant_id).await?;
    read_axis(&mut tx, tenant_id, axis_id).await?;
    free_value_name(&mut tx, tenant_id, axis_id, None, &name).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO segment_values (tenant_id, axis_id, name, position) \
         SELECT $1, $2, $3, COALESCE(MAX(position), 0) + 1 FROM segment_values \
         WHERE tenant_id = $1 AND axis_id = $2 RETURNING id",
    )
    .bind(tenant_id)
    .bind(axis_id)
    .bind(&name)
    .fetch_one(&mut *tx)
    .await?;
    let value = read_value(&mut tx, tenant_id, ValueKey { axis, id }).await?;
    tx.commit().await?;
    Ok(value)
}

/// Renames `value`, archived or not.
pub async fn rename_value(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
    name: &str,
) -> Result<AxisValue, ServerFnError> {
    allowed(actor)?;
    own(value.axis)?;
    let name = check_name(name, VALUE_NAME_REQUIRED)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock(&mut tx, tenant_id).await?;
    let (axis_id, _) = lock_value(&mut tx, tenant_id, value, RowLock::Update).await?;
    free_value_name(&mut tx, tenant_id, axis_id, Some(value.id), &name).await?;
    sqlx::query("UPDATE segment_values SET name = $3 WHERE tenant_id = $1 AND id = $2")
        .bind(tenant_id)
        .bind(value.id)
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    let value = read_value(&mut tx, tenant_id, value).await?;
    tx.commit().await?;
    Ok(value)
}

/// Archives `value` (keeping the date it already had) or offers it again.
pub async fn archive_value(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
    archived: bool,
) -> Result<AxisValue, ServerFnError> {
    allowed(actor)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock_value(&mut tx, tenant_id, value, RowLock::Update).await?;
    sqlx::query(
        "UPDATE segment_values \
         SET archived_at = CASE WHEN $3 THEN COALESCE(archived_at, now()) END \
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(value.id)
    .bind(archived)
    .execute(&mut *tx)
    .await?;
    let value = read_value(&mut tx, tenant_id, value).await?;
    tx.commit().await?;
    Ok(value)
}

/// Deletes `value` when nothing uses it ([`value_in_use`]); otherwise says
/// what does and that it can be archived.
pub async fn delete_value(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
) -> Result<(), ServerFnError> {
    allowed(actor)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    let (axis_id, archived) = lock_value(&mut tx, tenant_id, value, RowLock::Update).await?;
    let used = value_in_use(&mut tx, tenant_id, axis_id, Some(value.id)).await?;
    if used.any() {
        return Err(ServerFnError::new(value_in_use_text(used, archived)));
    }
    sqlx::query("DELETE FROM segment_values WHERE tenant_id = $1 AND id = $2")
        .bind(tenant_id)
        .bind(value.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// People
// ---------------------------------------------------------------------------

/// [`assign_in`] for `actor`, in its own transaction.
pub async fn assign_person(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
    person: Uuid,
    expected: Option<Uuid>,
) -> Result<Assignment, ServerFnError> {
    allowed(actor)?;
    let mut tx = pool.begin().await?;
    let answer = assign_in(&mut tx, actor.tenant_id, value, person, expected).await?;
    tx.commit().await?;
    Ok(answer)
}

/// Gives `person` of `tenant_id` the value, active or not, moving them from
/// `expected` (the value of its axis they were seen with, or none) in the
/// same statement (S4). If they have another by then, nobody is moved and
/// the answer says which: two at once end with the first one's. An archived
/// value receives nobody.
pub async fn assign_in(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    value: ValueKey,
    person: Uuid,
    expected: Option<Uuid>,
) -> Result<Assignment, ServerFnError> {
    let (axis_id, archived) = lock_value(&mut *conn, tenant_id, value, RowLock::Share).await?;
    if !employee_in_tenant(&mut *conn, tenant_id, person).await? {
        return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND));
    }
    if archived {
        return Err(ServerFnError::new(VALUE_ARCHIVED));
    }
    // Each waits for a write of the same person and axis in progress, and
    // then sees what it left.
    let write = match expected {
        None => {
            "INSERT INTO employee_segments (tenant_id, employee_id, axis_id, value_id) \
             SELECT $1, $2, $3, $4 WHERE $5::uuid IS NULL \
             ON CONFLICT (tenant_id, employee_id, axis_id) DO NOTHING"
        }
        Some(_) => {
            "UPDATE employee_segments SET value_id = $4 \
             WHERE tenant_id = $1 AND employee_id = $2 AND axis_id = $3 AND value_id = $5"
        }
    };
    let written = sqlx::query(write)
        .bind(tenant_id)
        .bind(person)
        .bind(axis_id)
        .bind(value.id)
        .bind(expected)
        .execute(&mut *conn)
        .await?;
    if written.rows_affected() > 0 {
        return Ok(Assignment::Done);
    }
    let current: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT v.id, v.name FROM employee_segments s \
         JOIN segment_values v ON v.tenant_id = s.tenant_id AND v.axis_id = s.axis_id \
                              AND v.id = s.value_id \
         WHERE s.tenant_id = $1 AND s.employee_id = $2 AND s.axis_id = $3",
    )
    .bind(tenant_id)
    .bind(person)
    .bind(axis_id)
    .fetch_optional(conn)
    .await?;
    Ok(match current {
        // They already have what was asked for.
        Some((id, _)) if id == value.id => Assignment::Done,
        current => Assignment::Changed {
            current: current.map(|(id, name)| NamedValue {
                key: ValueKey {
                    axis: value.axis,
                    id,
                },
                name,
            }),
        },
    })
}

/// Leaves `person` without `value`; refused when they no longer have it
/// (moved meanwhile), so another value of theirs is never taken.
pub async fn remove_person(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
    person: Uuid,
) -> Result<(), ServerFnError> {
    allowed(actor)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    lock_value(&mut tx, tenant_id, value, RowLock::Share).await?;
    if !employee_in_tenant(&mut tx, tenant_id, person).await? {
        return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND));
    }
    let removed = sqlx::query(
        "DELETE FROM employee_segments WHERE tenant_id = $1 AND employee_id = $2 AND value_id = $3",
    )
    .bind(tenant_id)
    .bind(person)
    .bind(value.id)
    .execute(&mut *tx)
    .await?;
    if removed.rows_affected() == 0 {
        return Err(ServerFnError::new(NOT_HELD));
    }
    tx.commit().await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct HolderRow {
    id: Uuid,
    first_name: String,
    last_name: String,
    email: String,
    active: bool,
}

/// The legajos `e` whose name or e-mail the pattern `$3` finds (all of them
/// when it is NULL), as the directory searches.
const FOUND: &str = "($3::text IS NULL \
    OR (e.first_name || ' ' || e.last_name) ILIKE $3 \
    OR (e.last_name || ' ' || e.first_name) ILIKE $3 \
    OR e.email ILIKE $3)";

/// The `ILIKE` pattern of a search (`None` for a blank one), or its refusal.
fn search_pattern(search: &str) -> Result<Option<String>, ServerFnError> {
    let search = search.trim();
    if search.chars().count() > MAX_SEARCH_CHARS {
        return Err(ServerFnError::new(SEARCH_TOO_LONG));
    }
    Ok((!search.is_empty()).then(|| format!("%{}%", literal(search))))
}

/// One page of the people who have `value`, of any axis, by name (as the
/// directory sorts it) from the first one or right after `after`, every one
/// of them, active or not.
pub async fn value_people(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
    search: &str,
    after: Option<HolderCursor>,
) -> Result<HoldersPage, ServerFnError> {
    allowed(actor)?;
    let pattern = search_pattern(search)?;
    let tenant_id = actor.tenant_id;
    let mut tx = pool.begin().await?;
    snapshot(&mut tx).await?;
    // The value is the company's, and how a legajo `e` has it (`$2`).
    let (exists, has): (bool, String) = match Source::from(value.axis) {
        Source::System { table, column } => (
            sqlx::query_scalar(&format!(
                "SELECT EXISTS (SELECT 1 FROM {table} WHERE tenant_id = $1 AND id = $2)"
            ))
            .bind(tenant_id)
            .bind(value.id)
            .fetch_one(&mut *tx)
            .await?,
            format!("e.{column} = $2"),
        ),
        Source::Custom(axis) => (
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM segment_values \
                 WHERE tenant_id = $1 AND id = $2 AND axis_id = $3)",
            )
            .bind(tenant_id)
            .bind(value.id)
            .bind(axis)
            .fetch_one(&mut *tx)
            .await?,
            "EXISTS (SELECT 1 FROM employee_segments s WHERE s.tenant_id = e.tenant_id \
             AND s.employee_id = e.id AND s.value_id = $2)"
                .to_owned(),
        ),
    };
    if !exists {
        return Err(ServerFnError::new(VALUE_NOT_FOUND));
    }
    let kept = format!(
        "SELECT e.id, e.first_name, e.last_name, e.email, e.status = 'active' AS active \
         FROM employees e \
         WHERE e.tenant_id = $1 AND {has} AND {FOUND}"
    );
    // One row more than a page says whether a next page exists.
    let mut rows = sqlx::query_as::<_, HolderRow>(&format!(
        "{kept} AND ($6::uuid IS NULL \
           OR (e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id) \
            > ($4::text COLLATE \"und-x-icu\", $5::text COLLATE \"und-x-icu\", $6::uuid)) \
         ORDER BY e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id \
         LIMIT $7"
    ))
    .bind(tenant_id)
    .bind(value.id)
    .bind(&pattern)
    .bind(after.as_ref().map(|after| after.first_name.as_str()))
    .bind(after.as_ref().map(|after| after.last_name.as_str()))
    .bind(after.as_ref().map(|after| after.id))
    .bind(PAGE_SIZE + 1)
    .fetch_all(&mut *tx)
    .await?;
    let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM ({kept}) kept"))
        .bind(tenant_id)
        .bind(value.id)
        .bind(&pattern)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    let more = rows.len() > PAGE_SIZE as usize;
    rows.truncate(PAGE_SIZE as usize);
    let next = rows.last().filter(|_| more).map(|last| HolderCursor {
        first_name: last.first_name.clone(),
        last_name: last.last_name.clone(),
        id: last.id,
    });
    Ok(HoldersPage {
        rows: rows
            .into_iter()
            .map(|row| Holder {
                id: row.id,
                first_name: row.first_name,
                last_name: row.last_name,
                email: row.email,
                active: row.active,
            })
            .collect(),
        total: total.max(0) as u64,
        next,
    })
}

// ---------------------------------------------------------------------------
// Who sees
// ---------------------------------------------------------------------------

/// Who a user with `grants` is before legajo `person`; `None` when they may
/// not look at people at all (not Administrador, nor `person`, nor a holder
/// of the directory).
pub fn viewer_of(grants: &Grants, person: Uuid) -> Option<Viewer> {
    if grants.has_role(SystemRole::Admin) {
        Some(Viewer::Admin)
    } else if grants.legajo() == Some(person) {
        Some(Viewer::Oneself)
    } else {
        grants
            .holds(Permission::Directory)
            .then_some(Viewer::Colleague)
    }
}

/// The values of legajo `person` that `actor`, whose grants are `grants`,
/// may see ([`may_see`]), in the axes' order. An axis they may not see, like
/// one the person has no value of, is not in the answer. `None` when the
/// person is nobody to them: another company's, unknown, or deactivated (as
/// in the directory, but for Administrador).
pub async fn person_segments(
    conn: &mut PgConnection,
    actor: &AuthUser,
    grants: &Grants,
    person: Uuid,
) -> Result<Option<Vec<PersonSegment>>, ServerFnError> {
    let Some(viewer) = viewer_of(grants, person) else {
        return Ok(None);
    };
    let tenant_id = actor.tenant_id;
    let active: Option<bool> = sqlx::query_scalar(
        "SELECT status = 'active' FROM employees WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(person)
    .fetch_optional(&mut *conn)
    .await?;
    match active {
        None => return Ok(None),
        Some(false) if viewer == Viewer::Colleague => return Ok(None),
        Some(_) => {}
    }
    let mut segments = values_of(conn, tenant_id, person).await?;
    segments.retain(|segment| may_see(segment.visibility, viewer));
    Ok(Some(segments))
}

/// Every value legajo `person` of `tenant_id` has, in the axes' order,
/// whoever may see them: only for a caller that applies [`may_see`] or
/// answers Administrador.
async fn values_of(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    person: Uuid,
) -> Result<Vec<PersonSegment>, ServerFnError> {
    let mut segments = Vec::new();
    for axis in AxisKey::SYSTEM {
        let Source::System { table, column } = Source::from(axis) else {
            continue;
        };
        let value: Option<(Uuid, String)> = sqlx::query_as(&format!(
            "SELECT x.id, x.name FROM employees e \
             JOIN {table} x ON x.id = e.{column} AND x.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.id = $2"
        ))
        .bind(tenant_id)
        .bind(person)
        .fetch_optional(&mut *conn)
        .await?;
        segments.extend(value.map(|(id, value_name)| PersonSegment {
            axis: axis.system_name().unwrap_or_default().to_owned(),
            visibility: Visibility::Everyone,
            value: ValueKey { axis, id },
            value_name,
            archived: false,
        }));
    }
    let own: Vec<(Uuid, String, String, Uuid, String, bool)> = sqlx::query_as(
        "SELECT a.id, a.name, a.visibility, v.id, v.name, v.archived_at IS NOT NULL \
         FROM employee_segments s \
         JOIN segment_axes a ON a.tenant_id = s.tenant_id AND a.id = s.axis_id \
         JOIN segment_values v ON v.tenant_id = s.tenant_id AND v.id = s.value_id \
         WHERE s.tenant_id = $1 AND s.employee_id = $2 ORDER BY a.position",
    )
    .bind(tenant_id)
    .bind(person)
    .fetch_all(conn)
    .await?;
    segments.extend(own.into_iter().map(
        |(axis_id, axis, visibility, id, value_name, archived)| PersonSegment {
            axis,
            visibility: stored_visibility(&visibility),
            value: ValueKey {
                axis: AxisKey::Custom(axis_id),
                id,
            },
            value_name,
            archived,
        },
    ));
    Ok(segments)
}

// ---------------------------------------------------------------------------
// What the screens ask (T4)
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct CandidateRow {
    id: Uuid,
    first_name: String,
    last_name: String,
    email: String,
    value_id: Option<Uuid>,
    value_name: Option<String>,
}

/// [`super::value_candidates`] for `actor`. An archived value receives
/// nobody (S8), so nobody is found for it.
pub async fn value_candidates(
    pool: &PgPool,
    actor: &AuthUser,
    value: ValueKey,
    search: &str,
) -> Result<Candidates, ServerFnError> {
    allowed(actor)?;
    let axis = own(value.axis)?;
    let pattern = search_pattern(search)?;
    let mut conn = pool.acquire().await?;
    let archived: Option<bool> = sqlx::query_scalar(
        "SELECT archived_at IS NOT NULL FROM segment_values \
         WHERE tenant_id = $1 AND axis_id = $2 AND id = $3",
    )
    .bind(actor.tenant_id)
    .bind(axis)
    .bind(value.id)
    .fetch_optional(&mut *conn)
    .await?;
    match archived {
        None => return Err(ServerFnError::new(VALUE_NOT_FOUND)),
        Some(true) => return Err(ServerFnError::new(VALUE_ARCHIVED)),
        Some(false) => {}
    }
    if pattern.is_none() {
        return Ok(Candidates::default());
    }
    // One row more than those shown says whether there are more.
    let mut rows = sqlx::query_as::<_, CandidateRow>(&format!(
        "SELECT e.id, e.first_name, e.last_name, e.email, v.id AS value_id, v.name AS value_name \
         FROM employees e \
         LEFT JOIN employee_segments s ON s.tenant_id = e.tenant_id AND s.employee_id = e.id \
                                      AND s.axis_id = $2 \
         LEFT JOIN segment_values v ON v.tenant_id = s.tenant_id AND v.axis_id = s.axis_id \
                                   AND v.id = s.value_id \
         WHERE e.tenant_id = $1 AND e.status = 'active' AND {FOUND} \
         ORDER BY e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id \
         LIMIT $4"
    ))
    .bind(actor.tenant_id)
    .bind(axis)
    .bind(&pattern)
    .bind(PAGE_SIZE + 1)
    .fetch_all(&mut *conn)
    .await?;
    let more = rows.len() > PAGE_SIZE as usize;
    rows.truncate(PAGE_SIZE as usize);
    Ok(Candidates {
        rows: rows
            .into_iter()
            .map(|row| Candidate {
                id: row.id,
                first_name: row.first_name,
                last_name: row.last_name,
                email: row.email,
                current: row
                    .value_id
                    .zip(row.value_name)
                    .map(|(id, name)| NamedValue {
                        key: ValueKey {
                            axis: value.axis,
                            id,
                        },
                        name,
                    }),
            })
            .collect(),
        more,
    })
}

/// [`super::person_axes`] for `actor`, all read at one instant.
pub async fn person_axes(
    pool: &PgPool,
    actor: &AuthUser,
    person: Uuid,
) -> Result<Vec<PersonAxis>, ServerFnError> {
    allowed(actor)?;
    let mut tx = pool.begin().await?;
    snapshot(&mut tx).await?;
    if !employee_in_tenant(&mut tx, actor.tenant_id, person).await? {
        return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND));
    }
    let held = values_of(&mut tx, actor.tenant_id, person).await?;
    let axes = axes(&mut tx, actor.tenant_id).await?;
    tx.commit().await?;
    Ok(axes
        .into_iter()
        .map(|axis| {
            let current = held.iter().find(|has| has.value.axis == axis.key);
            PersonAxis {
                key: axis.key,
                name: axis.name,
                visibility: axis.visibility,
                current: current.map(|has| NamedValue {
                    key: has.value,
                    name: has.value_name.clone(),
                }),
                archived: current.is_some_and(|has| has.archived),
                options: axis
                    .values
                    .into_iter()
                    .filter(|value| !axis.system && !value.archived)
                    .map(|value| NamedValue {
                        key: value.key,
                        name: value.name,
                    })
                    .collect(),
            }
        })
        .collect())
}

/// [`super::public_segments`] for `actor`, whose grants are `grants`: what
/// [`person_segments`] lets them see of the company's own axes (Área,
/// Puesto and Sede are in the profile itself). `None` where the profile
/// answers `None`: also a deactivated person, for Administrador too, and a
/// malformed id, which looks up nobody.
pub async fn public_segments(
    pool: &PgPool,
    actor: &AuthUser,
    grants: &Grants,
    id: &str,
) -> Result<Option<Vec<PersonSegment>>, ServerFnError> {
    grants.check(Permission::Directory)?;
    let person = Uuid::parse_str(id.trim()).unwrap_or(Uuid::nil());
    let mut conn = pool.acquire().await?;
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees \
                        WHERE tenant_id = $1 AND id = $2 AND status = 'active')",
    )
    .bind(actor.tenant_id)
    .bind(person)
    .fetch_one(&mut *conn)
    .await?;
    if !active {
        return Ok(None);
    }
    let segments = person_segments(&mut conn, actor, grants, person).await?;
    Ok(segments.map(|mut segments| {
        segments.retain(|segment| matches!(segment.value.axis, AxisKey::Custom(_)));
        segments
    }))
}

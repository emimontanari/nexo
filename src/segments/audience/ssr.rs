//! Audiences on the database (see `super`): the one predicate of who is in
//! one ([`in_audience`]), its number and its people, who may choose what
//! ([`checked`]), and what is stored and shown.
//!
//! Something addressed to an audience is written with [`publish_to`], which
//! shares the rows of its values until the transaction ends: one that is
//! being archived or deleted is waited for and then refused, and one in use
//! by the time it is asked is not deleted
//! (`crate::segments::ssr::value_in_use`, `crate::settings::catalog`).

use std::collections::HashMap;

use leptos::prelude::ServerFnError;
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::*;
use crate::auth::AuthUser;
use crate::permissions::ssr::AdminOnly;
use crate::permissions::Permission;
use crate::segments::{Visibility, VALUE_NOT_FOUND};

/// People per page of [`reached_people`].
const PAGE_SIZE: i64 = 50;

/// Whether `actor` uses and sees every axis (S9, L6): RR.HH.; anybody else
/// only the ones everybody sees.
fn every_axis(actor: &AuthUser) -> bool {
    const { AdminOnly::new(Permission::Segmentation) }.held_by(actor)
}

// ---------------------------------------------------------------------------
// Who is in an audience
// ---------------------------------------------------------------------------

/// The condition that legajo `person` (an alias of `employees`) is in the
/// audience of the values `values` (rows with the columns of
/// `audience_values`): it has some, and none of its axes is left without one
/// the person has. Whether the person is active is the caller's to ask.
pub fn in_audience(person: &str, values: &str) -> String {
    format!(
        "(EXISTS (SELECT 1 FROM {values} av) \
          AND NOT EXISTS ( \
              SELECT 1 FROM {values} av \
              GROUP BY av.department_id IS NULL, av.position_id IS NULL, \
                       av.location_id IS NULL, av.axis_id \
              HAVING NOT COALESCE(bool_or( \
                  av.department_id = {person}.department_id \
                  OR av.position_id = {person}.position_id \
                  OR av.location_id = {person}.location_id \
                  OR EXISTS (SELECT 1 FROM employee_segments es \
                             WHERE es.tenant_id = {person}.tenant_id \
                               AND es.employee_id = {person}.id \
                               AND es.axis_id = av.axis_id AND es.value_id = av.value_id)), \
                  false)))"
    )
}

/// The values of the stored audience `audience` of company `tenant` (two
/// expressions), for [`in_audience`].
pub fn stored(tenant: &str, audience: &str) -> String {
    format!(
        "(SELECT * FROM audience_values stored \
          WHERE stored.tenant_id = {tenant} AND stored.audience_id = {audience})"
    )
}

/// How many publications of company `tenant` (an expression) are addressed
/// to an audience with a value `av` (an alias of `audience_values`) that
/// meets `condition`: each once.
pub fn posts_addressed(tenant: &str, condition: &str) -> String {
    format!(
        "(SELECT count(*) FROM posts ap WHERE ap.tenant_id = {tenant} \
          AND EXISTS (SELECT 1 FROM audience_values av \
                      WHERE av.tenant_id = ap.tenant_id AND av.audience_id = ap.audience_id \
                        AND {condition}))"
    )
}

/// The values of an audience as the columns of `audience_values`, a row
/// each.
#[derive(Default)]
struct Columns {
    departments: Vec<Option<Uuid>>,
    positions: Vec<Option<Uuid>>,
    locations: Vec<Option<Uuid>>,
    axes: Vec<Option<Uuid>>,
    values: Vec<Option<Uuid>>,
}

impl Columns {
    fn of(chosen: &[ValueKey]) -> Self {
        let mut columns = Self::default();
        for ValueKey { axis, id } in chosen {
            let only = |this: AxisKey| (*axis == this).then_some(*id);
            columns.departments.push(only(AxisKey::Area));
            columns.positions.push(only(AxisKey::Position));
            columns.locations.push(only(AxisKey::Location));
            let own = match axis {
                AxisKey::Custom(axis) => Some(*axis),
                _ => None,
            };
            columns.axes.push(own);
            columns.values.push(own.map(|_| *id));
        }
        columns
    }

    /// The ids chosen in one column.
    fn ids(column: &[Option<Uuid>]) -> Vec<Uuid> {
        column.iter().flatten().copied().collect()
    }
}

/// `chosen`: the rows of `$1`…`$5` ([`Columns`]), for [`in_audience`].
const CHOSEN: &str = "WITH chosen AS ( \
    SELECT * FROM unnest($1::uuid[], $2::uuid[], $3::uuid[], $4::uuid[], $5::uuid[]) \
        c (department_id, position_id, location_id, axis_id, value_id)) ";

/// The active people of company `$6` that the audience `chosen` reaches
/// (all of them when `$7`: the whole company).
fn reached() -> String {
    format!(
        "employees e LEFT JOIN departments d \
             ON d.tenant_id = e.tenant_id AND d.id = e.department_id \
         WHERE e.tenant_id = $6 AND e.status = 'active' AND ($7 OR {})",
        in_audience("e", "chosen")
    )
}

/// The values of `audience`, none for the whole company.
fn values_of(audience: &Audience) -> &[ValueKey] {
    match audience {
        Audience::Everyone => &[],
        Audience::Segments(values) => values,
    }
}

/// How many active people of `tenant_id` `audience` reaches.
async fn reach(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    audience: &Audience,
) -> Result<u64, ServerFnError> {
    let columns = Columns::of(values_of(audience));
    let count: i64 = sqlx::query_scalar(&format!("{CHOSEN} SELECT count(*) FROM {}", reached()))
        .bind(&columns.departments)
        .bind(&columns.positions)
        .bind(&columns.locations)
        .bind(&columns.axes)
        .bind(&columns.values)
        .bind(tenant_id)
        .bind(*audience == Audience::Everyone)
        .fetch_one(conn)
        .await?;
    Ok(count.max(0) as u64)
}

/// [`super::audience_reach`] for `actor`.
pub async fn reach_for(
    pool: &PgPool,
    actor: &AuthUser,
    audience: &Audience,
) -> Result<u64, ServerFnError> {
    let mut conn = pool.acquire().await?;
    let audience = checked(&mut conn, actor, audience, false).await?;
    reach(&mut conn, actor.tenant_id, &audience).await
}

#[derive(sqlx::FromRow)]
struct ReachedRow {
    id: Uuid,
    first_name: String,
    last_name: String,
    position: String,
    area: Option<String>,
}

/// [`super::reached_people`] for `actor`: by name, as the directory sorts
/// it, the rows and their total of one instant.
pub async fn reached_people(
    pool: &PgPool,
    actor: &AuthUser,
    audience: &Audience,
    after: Option<HolderCursor>,
) -> Result<ReachedPage, ServerFnError> {
    const { AdminOnly::new(Permission::Segmentation) }.check(actor)?;
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let audience = checked(&mut tx, actor, audience, false).await?;
    let columns = Columns::of(values_of(&audience));
    // One row more than a page says whether a next page exists.
    let mut rows = sqlx::query_as::<_, ReachedRow>(&format!(
        "{CHOSEN} SELECT e.id, e.first_name, e.last_name, e.position, d.name AS area FROM {} \
         AND ($10::uuid IS NULL \
              OR (e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id) \
               > ($8::text COLLATE \"und-x-icu\", $9::text COLLATE \"und-x-icu\", $10::uuid)) \
         ORDER BY e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id \
         LIMIT $11",
        reached()
    ))
    .bind(&columns.departments)
    .bind(&columns.positions)
    .bind(&columns.locations)
    .bind(&columns.axes)
    .bind(&columns.values)
    .bind(actor.tenant_id)
    .bind(audience == Audience::Everyone)
    .bind(after.as_ref().map(|after| after.first_name.as_str()))
    .bind(after.as_ref().map(|after| after.last_name.as_str()))
    .bind(after.as_ref().map(|after| after.id))
    .bind(PAGE_SIZE + 1)
    .fetch_all(&mut *tx)
    .await?;
    let total = reach(&mut tx, actor.tenant_id, &audience).await?;
    tx.commit().await?;
    let more = rows.len() > PAGE_SIZE as usize;
    rows.truncate(PAGE_SIZE as usize);
    let next = rows.last().filter(|_| more).map(|last| HolderCursor {
        first_name: last.first_name.clone(),
        last_name: last.last_name.clone(),
        id: last.id,
    });
    Ok(ReachedPage {
        rows: rows
            .into_iter()
            .map(|row| Reached {
                id: row.id,
                first_name: row.first_name,
                last_name: row.last_name,
                position: row.position,
                area: row.area,
            })
            .collect(),
        total,
        next,
    })
}

// ---------------------------------------------------------------------------
// Who chooses what
// ---------------------------------------------------------------------------

/// [`super::audience_options`] for `actor`: the axes they may use (S9), in
/// the order of `crate::segments`, with the values that are not archived
/// (S8); an axis without any is not offered.
pub async fn options(pool: &PgPool, actor: &AuthUser) -> Result<Vec<AudienceAxis>, ServerFnError> {
    let mut axes = Vec::new();
    for axis in AxisKey::SYSTEM {
        let table = match axis {
            AxisKey::Area => "departments",
            AxisKey::Position => "positions",
            AxisKey::Location => "locations",
            AxisKey::Custom(_) => continue,
        };
        let values: Vec<(Uuid, String)> = sqlx::query_as(&format!(
            "SELECT id, name FROM {table} WHERE tenant_id = $1 ORDER BY name, id"
        ))
        .bind(actor.tenant_id)
        .fetch_all(pool)
        .await?;
        axes.push(AudienceAxis {
            key: axis,
            name: axis.system_name().unwrap_or_default().to_owned(),
            values: values
                .into_iter()
                .map(|(id, name)| NamedValue {
                    key: ValueKey { axis, id },
                    name,
                })
                .collect(),
        });
    }
    let own: Vec<(Uuid, String, Uuid, String)> = sqlx::query_as(
        "SELECT a.id, a.name, v.id, v.name FROM segment_axes a \
         JOIN segment_values v ON v.tenant_id = a.tenant_id AND v.axis_id = a.id \
         WHERE a.tenant_id = $1 AND v.archived_at IS NULL AND ($2 OR a.visibility = $3) \
         ORDER BY a.position, v.position",
    )
    .bind(actor.tenant_id)
    .bind(every_axis(actor))
    .bind(Visibility::Everyone.slug())
    .fetch_all(pool)
    .await?;
    for (axis, axis_name, id, name) in own {
        let axis = AxisKey::Custom(axis);
        if axes.last().is_none_or(|last| last.key != axis) {
            axes.push(AudienceAxis {
                key: axis,
                name: axis_name,
                values: Vec::new(),
            });
        }
        if let Some(last) = axes.last_mut() {
            last.values.push(NamedValue {
                key: ValueKey { axis, id },
                name,
            });
        }
    }
    axes.retain(|axis| !axis.values.is_empty());
    Ok(axes)
}

/// `audience` as it is used from here on, whoever sent it: each value once.
/// Refused when `actor` may not address anything to it: nothing chosen; more
/// than [`MAX_VALUES`]; a value that is not one of its axis in their company, or of an
/// axis they may not use (S9), all alike; or an archived one (S8). With
/// `hold`, the rows of its values stay shared until the transaction ends.
async fn checked(
    conn: &mut PgConnection,
    actor: &AuthUser,
    audience: &Audience,
    hold: bool,
) -> Result<Audience, ServerFnError> {
    let audience = match audience {
        Audience::Everyone => return Ok(Audience::Everyone),
        Audience::Segments(chosen) => Audience::of(chosen.clone()),
    };
    let chosen = values_of(&audience);
    if chosen.is_empty() {
        return Err(ServerFnError::new(NOTHING_CHOSEN));
    }
    if chosen.len() > MAX_VALUES {
        return Err(ServerFnError::new(TOO_MANY_VALUES));
    }
    // By id, the order every writer of several values takes them in.
    let hold = if hold { "FOR SHARE" } else { "" };
    let columns = Columns::of(chosen);
    let mut found: Vec<ValueKey> = Vec::with_capacity(chosen.len());
    for (axis, table, column) in [
        (AxisKey::Area, "departments", &columns.departments),
        (AxisKey::Position, "positions", &columns.positions),
        (AxisKey::Location, "locations", &columns.locations),
    ] {
        let ids = Columns::ids(column);
        if ids.is_empty() {
            continue;
        }
        let rows: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT id FROM {table} WHERE tenant_id = $1 AND id = ANY($2) ORDER BY id {hold}"
        ))
        .bind(actor.tenant_id)
        .bind(ids)
        .fetch_all(&mut *conn)
        .await?;
        found.extend(rows.into_iter().map(|id| ValueKey { axis, id }));
    }
    let mut archived = false;
    let ids = Columns::ids(&columns.values);
    if !ids.is_empty() {
        let hold = if hold.is_empty() {
            ""
        } else {
            "FOR SHARE OF v"
        };
        let rows: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(&format!(
            "SELECT v.axis_id, v.id, v.archived_at IS NOT NULL FROM segment_values v \
             JOIN segment_axes a ON a.tenant_id = v.tenant_id AND a.id = v.axis_id \
             WHERE v.tenant_id = $1 AND v.id = ANY($2) AND ($3 OR a.visibility = $4) \
             ORDER BY v.id {hold}"
        ))
        .bind(actor.tenant_id)
        .bind(ids)
        .bind(every_axis(actor))
        .bind(Visibility::Everyone.slug())
        .fetch_all(conn)
        .await?;
        for (axis, id, gone) in rows {
            archived |= gone;
            found.push(ValueKey {
                axis: AxisKey::Custom(axis),
                id,
            });
        }
    }
    // Every one of them, of the axis it was sent with.
    if chosen.iter().any(|value| !found.contains(value)) {
        return Err(ServerFnError::new(VALUE_NOT_FOUND));
    }
    if archived {
        return Err(ServerFnError::new(ARCHIVED_CHOSEN));
    }
    Ok(audience)
}

/// Stores `audience` for something `actor` publishes, in the caller's
/// transaction, and answers its id (`None`: the whole company). Refused when
/// they may not choose it ([`checked`]) or it reaches nobody; then nothing
/// is written.
pub async fn publish_to(
    conn: &mut PgConnection,
    actor: &AuthUser,
    audience: &Audience,
) -> Result<Option<Uuid>, ServerFnError> {
    let audience = checked(&mut *conn, actor, audience, true).await?;
    let Audience::Segments(chosen) = &audience else {
        return Ok(None);
    };
    let tenant_id = actor.tenant_id;
    if reach(&mut *conn, tenant_id, &audience).await? == 0 {
        return Err(ServerFnError::new(REACHES_NOBODY));
    }
    let id: Uuid = sqlx::query_scalar("INSERT INTO audiences (tenant_id) VALUES ($1) RETURNING id")
        .bind(tenant_id)
        .fetch_one(&mut *conn)
        .await?;
    let columns = Columns::of(chosen);
    sqlx::query(&format!(
        "{CHOSEN} INSERT INTO audience_values \
             (tenant_id, audience_id, department_id, position_id, location_id, axis_id, value_id) \
         SELECT DISTINCT $6::uuid, $7::uuid, department_id, position_id, location_id, axis_id, \
                         value_id FROM chosen"
    ))
    .bind(&columns.departments)
    .bind(&columns.positions)
    .bind(&columns.locations)
    .bind(&columns.axes)
    .bind(&columns.values)
    .bind(tenant_id)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(Some(id))
}

/// Deletes audience `id` of `tenant_id` with its values, in the caller's
/// transaction, once nothing is addressed to it any more: the values only
/// it named are no longer in use.
pub async fn discard(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<(), ServerFnError> {
    for delete in [
        "DELETE FROM audience_values WHERE tenant_id = $1 AND audience_id = $2",
        "DELETE FROM audiences WHERE tenant_id = $1 AND id = $2",
    ] {
        sqlx::query(delete)
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// What it says
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct LabelRow {
    audience_id: Uuid,
    axis: String,
    visibility: Option<String>,
    value: String,
}

/// What each audience of `ids` of `reader`'s company says to them: the
/// values by axis, or only that it is segmented when it uses an axis not
/// everybody sees and the reader is not RR.HH. (L6). One without values is
/// not in the answer.
pub async fn labels(
    db: impl PgExecutor<'_>,
    reader: &AuthUser,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, AudienceLabel>, ServerFnError> {
    let mut labels: HashMap<Uuid, AudienceLabel> = HashMap::new();
    if ids.is_empty() {
        return Ok(labels);
    }
    let [area, position, location] = AxisKey::SYSTEM.map(|axis| axis.system_name());
    let rows: Vec<LabelRow> = sqlx::query_as(
        "SELECT av.audience_id, \
                CASE WHEN d.id IS NOT NULL THEN $3 WHEN p.id IS NOT NULL THEN $4 \
                     WHEN l.id IS NOT NULL THEN $5 ELSE a.name END AS axis, \
                a.visibility, COALESCE(d.name, p.name, l.name, v.name) AS value \
         FROM audience_values av \
         LEFT JOIN departments d ON d.tenant_id = av.tenant_id AND d.id = av.department_id \
         LEFT JOIN positions p ON p.tenant_id = av.tenant_id AND p.id = av.position_id \
         LEFT JOIN locations l ON l.tenant_id = av.tenant_id AND l.id = av.location_id \
         LEFT JOIN segment_axes a ON a.tenant_id = av.tenant_id AND a.id = av.axis_id \
         LEFT JOIN segment_values v ON v.tenant_id = av.tenant_id AND v.axis_id = av.axis_id \
                                   AND v.id = av.value_id \
         WHERE av.tenant_id = $1 AND av.audience_id = ANY($2) \
         ORDER BY av.audience_id, d.id IS NULL, p.id IS NULL, l.id IS NULL, a.position, \
                  v.position, COALESCE(d.name, p.name, l.name)",
    )
    .bind(reader.tenant_id)
    .bind(ids)
    .bind(area)
    .bind(position)
    .bind(location)
    .fetch_all(db)
    .await?;
    let every = every_axis(reader);
    for row in rows {
        // The axes of the system have no visibility: everybody sees them.
        let shown = every
            || row
                .visibility
                .is_none_or(|slug| Visibility::parse(&slug) == Some(Visibility::Everyone));
        let label = labels
            .entry(row.audience_id)
            .or_insert_with(|| AudienceLabel::Segments(Vec::new()));
        if !shown {
            *label = AudienceLabel::Hidden;
            continue;
        }
        // Once hidden, it stays so.
        let AudienceLabel::Segments(lines) = label else {
            continue;
        };
        match lines.last_mut() {
            Some(line) if line.axis == row.axis => line.values.push(row.value),
            _ => lines.push(AudienceLine {
                axis: row.axis,
                values: vec![row.value],
            }),
        }
    }
    Ok(labels)
}

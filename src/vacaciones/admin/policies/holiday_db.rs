//! The holidays of the "Políticas" tab (S8 of
//! `odd/tasks/politicas-empresa.md`), server only. Reads and writes are
//! scoped to the caller's tenant; each write checks every value first,
//! runs under the tenant's policy lock and logs each real change in the
//! same transaction ([`super::save::log_one`]): a holiday's field is its
//! day, so a move leaves one day and arrives on the other.

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::holiday_types::{
    day_outside_window, holiday_field, holiday_text, no_catalog, HolidayInput, HolidayRow,
    HolidayYears, HOLIDAY_DAY_TAKEN, HOLIDAY_UNKNOWN,
};
use super::save::log_one;
use crate::auth::AuthUser;
use crate::leaves::holidays::national;
use crate::leaves::policy_store::lock_policy;

type Row = (Uuid, NaiveDate, String, String);

/// The year in force in `tenant_id`'s zone and the holidays of the year
/// before, that one and the next, by date.
pub async fn years(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<HolidayYears, ServerFnError> {
    let current_year = crate::leaves::clock::today_in(&mut *conn, tenant_id)
        .await?
        .year();
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, day, name, kind FROM company_holidays \
         WHERE tenant_id = $1 AND day BETWEEN make_date($2, 1, 1) AND make_date($3, 12, 31) \
         ORDER BY day",
    )
    .bind(tenant_id)
    .bind(current_year - 1)
    .bind(current_year + 1)
    .fetch_all(conn)
    .await?;
    Ok(HolidayYears {
        current_year,
        rows: rows
            .into_iter()
            .map(|(id, day, name, kind)| HolidayRow {
                id,
                day,
                name,
                kind,
            })
            .collect(),
    })
}

/// Whether the tenant has a holiday on `day` other than `except`.
async fn taken(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    day: NaiveDate,
    except: Option<Uuid>,
) -> Result<bool, ServerFnError> {
    let taken = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM company_holidays \
         WHERE tenant_id = $1 AND day = $2 AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(tenant_id)
    .bind(day)
    .bind(except)
    .fetch_one(conn)
    .await?;
    Ok(taken)
}

/// The holiday `id` of the tenant, locked for the transaction.
async fn locked_row(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: &str,
) -> Result<Row, ServerFnError> {
    let unknown = || ServerFnError::new(HOLIDAY_UNKNOWN);
    let id = Uuid::parse_str(id.trim()).map_err(|_| unknown())?;
    let row: Option<Row> = sqlx::query_as(
        "SELECT id, day, name, kind FROM company_holidays \
         WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(conn)
    .await?;
    row.ok_or_else(unknown)
}

/// Adds a holiday (`input.id` empty) or changes one of the tenant's: one
/// per day, on a year the card shows ([`years`]: the one in force in the
/// company's zone, the one before or the next).
pub async fn save(
    pool: &PgPool,
    user: &AuthUser,
    input: &HolidayInput,
) -> Result<(), ServerFnError> {
    let new = input.parse().map_err(ServerFnError::new)?;
    let kind = new.kind.code();
    let text = holiday_text(&new.name, kind);
    let tenant_id = user.tenant_id;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, tenant_id).await?;
    let existing = if input.id.trim().is_empty() {
        None
    } else {
        Some(locked_row(&mut tx, tenant_id, &input.id).await?)
    };
    // Only on a year the card shows, so the holiday can still be edited
    // or deleted there: a new one is already in the year on screen, an
    // edit could move it anywhere.
    let current_year = crate::leaves::clock::today_in(&mut tx, tenant_id)
        .await?
        .year();
    if (new.day.year() - current_year).abs() > 1 {
        return Err(ServerFnError::new(day_outside_window(current_year)));
    }
    let except = existing.as_ref().map(|row| row.0);
    if taken(&mut tx, tenant_id, new.day, except).await? {
        return Err(ServerFnError::new(HOLIDAY_DAY_TAKEN));
    }
    match existing {
        None => {
            sqlx::query(
                "INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2, $3, $4)",
            )
            .bind(tenant_id)
            .bind(new.day)
            .bind(&new.name)
            .bind(kind)
            .execute(&mut *tx)
            .await?;
            log_one(&mut tx, user, &holiday_field(new.day), "", &text).await?;
        }
        Some((id, day, name, old_kind)) => {
            let old = holiday_text(&name, &old_kind);
            if day == new.day && old == text {
                return Ok(());
            }
            sqlx::query(
                "UPDATE company_holidays SET day = $3, name = $4, kind = $5 \
                 WHERE id = $1 AND tenant_id = $2",
            )
            .bind(id)
            .bind(tenant_id)
            .bind(new.day)
            .bind(&new.name)
            .bind(kind)
            .execute(&mut *tx)
            .await?;
            if day == new.day {
                log_one(&mut tx, user, &holiday_field(day), &old, &text).await?;
            } else {
                log_one(&mut tx, user, &holiday_field(day), &old, "").await?;
                log_one(&mut tx, user, &holiday_field(new.day), "", &text).await?;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Deletes the tenant's holiday `id`.
pub async fn delete(pool: &PgPool, user: &AuthUser, id: &str) -> Result<(), ServerFnError> {
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    let (id, day, name, kind) = locked_row(&mut tx, user.tenant_id, id).await?;
    sqlx::query("DELETE FROM company_holidays WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(user.tenant_id)
        .execute(&mut *tx)
        .await?;
    log_one(
        &mut tx,
        user,
        &holiday_field(day),
        &holiday_text(&name, &kind),
        "",
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Adds the national holidays of `year` on the days the tenant has none
/// (an edited one stays as it is); answers how many it added.
pub async fn load_missing(pool: &PgPool, user: &AuthUser, year: i32) -> Result<u32, ServerFnError> {
    let catalog = national(year).ok_or_else(|| ServerFnError::new(no_catalog(year)))?;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    let mut added = 0;
    for holiday in catalog {
        let kind = holiday.kind.code();
        let inserted = sqlx::query(
            "INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (tenant_id, day) DO NOTHING",
        )
        .bind(user.tenant_id)
        .bind(holiday.day)
        .bind(&holiday.name)
        .bind(kind)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inserted == 1 {
            let text = holiday_text(&holiday.name, kind);
            log_one(&mut tx, user, &holiday_field(holiday.day), "", &text).await?;
            added += 1;
        }
    }
    tx.commit().await?;
    Ok(added)
}

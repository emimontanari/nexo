//! Cultura empresarial: peer recognitions with company values and
//! redeemable points, prize redemption requests approved by admin, and
//! the upcoming birthday/anniversary celebrations with a one-click wall
//! greeting.
//!
//! Every date shown is computed server-side: the wasm build has no
//! reliable clock, so "today" comes from the database and labels ride
//! the views as strings.

use crate::attendance::clock::refusal_text;
use crate::attendance::EmployeeOption;
use crate::permissions::Permission;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A company value from the catalog (seeded by migration 0009).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct CompanyValueView {
    pub id: Uuid,
    pub emoji: String,
    pub name: String,
}

/// One peer recognition as shown in the feed.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct RecognitionView {
    pub id: Uuid,
    pub from_name: String,
    pub to_name: String,
    pub value_emoji: String,
    pub value_name: String,
    pub message: String,
    pub points: i64,
    pub created_label: String,
}

/// One redemption request as shown in lists (own history, admin queue).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct RedemptionView {
    pub id: Uuid,
    pub employee_name: String,
    pub points: i64,
    pub description: String,
    pub status: String,
    pub created_label: String,
    pub decided_label: Option<String>,
}

/// One upcoming celebration within the 30-day window.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CelebrationView {
    pub employee_id: Uuid,
    pub name: String,
    /// "birthday" or "anniversary".
    pub kind: String,
    pub date_label: String,
    /// Completed years, anniversaries only.
    pub years: Option<i64>,
}

/// The signed-in employee's point balance.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct PointsSummary {
    pub earned: i64,
    pub available: i64,
    pub pending_redemptions: i64,
}

/// The company value catalog, for the recognition composer.
#[server]
pub async fn company_values() -> Result<Vec<CompanyValueView>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::RecognitionsView)?;
    let pool = pool().await?;
    db::list_values(&pool, user.tenant_id).await
}

/// The recognition feed: newest first, visible to every authenticated
/// user (a public celebration culture).
#[server]
pub async fn recognitions_feed() -> Result<Vec<RecognitionView>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::RecognitionsView)?;
    let pool = pool().await?;
    db::feed(&pool, user.tenant_id).await
}

/// Active employees other than the caller, for the composer's select.
#[server]
pub async fn recognizable_employees() -> Result<Vec<EmployeeOption>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Recognize)?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    db::recognizable_for(&pool, user.tenant_id, employee_id).await
}

/// Creates a peer recognition and announces it on the community wall.
#[server]
pub async fn create_recognition(
    to_employee_id: String,
    value_id: String,
    message: String,
    points: String,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Recognize)?;
    let pool = pool().await?;
    let Some(to_employee_id) = Uuid::parse_str(to_employee_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let Some(value_id) = Uuid::parse_str(value_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let points: i32 = points
        .trim()
        .parse()
        .map_err(|_| ServerFnError::new("Los puntos deben ser 10, 25 o 50."))?;
    db::recognize(&pool, &user, to_employee_id, value_id, &message, points).await
}

/// The signed-in employee's point balance.
#[server]
pub async fn my_points() -> Result<PointsSummary, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Redeem)?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    db::redemptions_balance(&pool, user.tenant_id, employee_id).await
}

/// Creates a PENDING redemption request for the signed-in employee.
#[server]
pub async fn request_redemption(
    points: String,
    description: String,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Redeem)?;
    let pool = pool().await?;
    let points: i32 = points
        .trim()
        .parse()
        .map_err(|_| ServerFnError::new("Los puntos a canjear deben ser un número entero."))?;
    db::request_redemption_for(&pool, &user, points, &description).await
}

/// The signed-in employee's redemption history, newest first.
#[server]
pub async fn my_redemptions() -> Result<Vec<RedemptionView>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Redeem)?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    db::list_own_redemptions(&pool, user.tenant_id, employee_id).await
}

/// The admin's pending redemption queue. Redemptions are an HR/prize
/// matter: leaders never intervene (unlike leave requests).
#[server]
pub async fn pending_redemptions() -> Result<Vec<RedemptionView>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::RedemptionsDecide).await?;
    let pool = pool().await?;
    db::pending_queue(&pool, user.tenant_id).await
}

/// Approves or rejects a redemption request; admin-only.
#[server]
pub async fn decide_redemption(id: String, approve: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::RedemptionsDecide).await?;
    let pool = pool().await?;
    let Some(id) = Uuid::parse_str(id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let approve = match approve.trim() {
        "true" => true,
        "false" => false,
        _ => return Err(ServerFnError::new("Decisión inválida.")),
    };
    db::decide_redemption_for(&pool, &user, id, approve).await
}

/// Upcoming birthdays and work anniversaries within 30 days.
#[server]
pub async fn upcoming_celebrations() -> Result<Vec<CelebrationView>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::culture::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::Celebrations)?;
    let pool = pool().await?;
    // The database clock is the single source of "today" (the wasm build
    // has none); `upcoming_for` takes it as a parameter so tests stay
    // deterministic.
    let today = crate::attendance::ssr::db_today(&pool).await?;
    db::upcoming_for(&pool, user.tenant_id, today, 30).await
}

// ---------------------------------------------------------------------------
// Shared view helpers (pure string logic; safe on the client too)
// ---------------------------------------------------------------------------

/// Emoji + Spanish description for a celebration kind.
fn celebration_badge(kind: &str, years: Option<i64>) -> (&'static str, String) {
    match kind {
        "anniversary" => (
            "🎉",
            years
                .map(|years| format!("{years} años en Nexo"))
                .unwrap_or_else(|| "aniversario".to_string()),
        ),
        _ => ("🎂", "cumpleaños".to_string()),
    }
}

/// The preloaded wall greeting for one celebration (a normal post by the
/// person greeting, not an automated bot).
fn greeting_body(celebration: &CelebrationView) -> String {
    match celebration.kind.as_str() {
        "anniversary" => format!(
            "🎉 ¡Felicidades por tus {} años en Nexo, {}!",
            celebration.years.unwrap_or_default(),
            celebration.name
        ),
        _ => format!("🎂 ¡Feliz cumpleaños, {}!", celebration.name),
    }
}

/// Spanish label + badge classes for a redemption status.
fn redemption_status_badge(status: &str) -> (&'static str, &'static str) {
    match status {
        "approved" => (
            "Aprobado",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-green-100 text-green-700",
        ),
        "rejected" => (
            "Rechazado",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-red-100 text-red-700",
        ),
        _ => (
            "Pendiente",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-amber-100 text-amber-700",
        ),
    }
}

/// Shared Tailwind class for form fields.
const FIELD_CLASS: &str =
    "w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500";

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        CelebrationView, CompanyValueView, PointsSummary, RecognitionView, RedemptionView,
    };
    use crate::attendance::EmployeeOption;
    use crate::auth::AuthUser;
    use crate::leaves::clock::time_zone;
    use crate::leaves::ssr::lock_balance;
    use crate::permissions::{ssr::AdminOnly, Permission};
    use chrono::{Datelike, Days, NaiveDate};
    use leptos::prelude::*;
    use sqlx::{PgExecutor, PgPool};
    use uuid::Uuid;

    /// The error for a redemption that does not fit the available points.
    const INSUFFICIENT_POINTS: &str = "Puntos insuficientes.";

    /// The shared recognition SELECT: a recognition joined with both
    /// employees and its value, all of the recognition's own tenant.
    /// Timestamps render server-side, in the zone `$1`: the company's.
    const RECOGNITION_SELECT: &str = "\
        SELECT r.id, \
               (f.first_name || ' ' || f.last_name) AS from_name, \
               (t.first_name || ' ' || t.last_name) AS to_name, \
               v.emoji AS value_emoji, v.name AS value_name, \
               r.message, r.points::bigint AS points, \
               to_char(r.created_at AT TIME ZONE $1, 'DD/MM HH24:MI') AS created_label \
        FROM recognitions r \
        JOIN employees f ON f.id = r.from_employee_id AND f.tenant_id = r.tenant_id \
        JOIN employees t ON t.id = r.to_employee_id AND t.tenant_id = r.tenant_id \
        JOIN company_values v ON v.id = r.value_id AND v.tenant_id = r.tenant_id";

    /// The shared redemption SELECT, joined with the requesting employee
    /// of the redemption's own tenant; its dates as those of
    /// [`RECOGNITION_SELECT`].
    const REDEMPTION_SELECT: &str = "\
        SELECT r.id, (e.first_name || ' ' || e.last_name) AS employee_name, \
               r.points::bigint AS points, r.description, r.status, \
               to_char(r.created_at AT TIME ZONE $1, 'DD/MM HH24:MI') AS created_label, \
               to_char(r.decided_at AT TIME ZONE $1, 'DD/MM HH24:MI') AS decided_label \
        FROM redemptions r \
        JOIN employees e ON e.id = r.employee_id AND e.tenant_id = r.tenant_id";

    /// The tenant's company value catalog ordered by name.
    pub async fn list_values(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<CompanyValueView>, ServerFnError> {
        let rows = sqlx::query_as::<_, CompanyValueView>(
            "SELECT id, emoji, name FROM company_values WHERE tenant_id = $1 ORDER BY name",
        )
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The tenant's recognition feed, newest first.
    pub async fn feed(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<RecognitionView>, ServerFnError> {
        let rows = sqlx::query_as::<_, RecognitionView>(&format!(
            "{RECOGNITION_SELECT} WHERE r.tenant_id = $2 ORDER BY r.created_at DESC"
        ))
        .bind(time_zone(pool, tenant_id).await?)
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The tenant's active employees other than the caller, ordered by
    /// name: the peer set anyone may recognize.
    pub async fn recognizable_for(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<EmployeeOption>, ServerFnError> {
        let rows = sqlx::query_as::<_, EmployeeOption>(
            "SELECT e.id, (e.first_name || ' ' || e.last_name) AS name \
             FROM employees e \
             WHERE e.tenant_id = $1 AND e.status = 'active' AND e.id <> $2 \
             ORDER BY e.last_name, e.first_name",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Recognizes a peer under the module rules: the actor needs an
    /// ACTIVE legajo, the target must be a different active employee,
    /// the value must exist, the message non-empty (≤500) and the points
    /// one of 10/25/50. A community wall post announces the recognition;
    /// both are written in one transaction, so neither lands without the
    /// other.
    pub async fn recognize(
        pool: &PgPool,
        actor: &AuthUser,
        to_employee_id: Uuid,
        value_id: Uuid,
        message: &str,
        points: i32,
    ) -> Result<Uuid, ServerFnError> {
        let from_id = active_employee_id(pool, actor).await?;
        // Self-recognition is blocked here and backed by the DB CHECK.
        if to_employee_id == from_id {
            return Err(ServerFnError::new("No podés reconocerte a vos mismo."));
        }
        let message = validated_text(
            message,
            "El mensaje no puede estar vacío.",
            "El mensaje no puede superar 500 caracteres.",
        )?;
        if !matches!(points, 10 | 25 | 50) {
            return Err(ServerFnError::new("Los puntos deben ser 10, 25 o 50."));
        }
        let Some((value_name,)): Option<(String,)> =
            sqlx::query_as("SELECT name FROM company_values WHERE id = $1 AND tenant_id = $2")
                .bind(value_id)
                .bind(actor.tenant_id)
                .fetch_optional(pool)
                .await?
        else {
            return Err(ServerFnError::new("Ese valor no existe."));
        };
        // The target must be another active collaborator of the actor's
        // organization (friendlier than the FK error); another tenant's
        // legajo is reported exactly like a nonexistent one.
        let Some((to_name,)): Option<(String,)> = sqlx::query_as(
            "SELECT first_name || ' ' || last_name FROM employees \
             WHERE id = $1 AND tenant_id = $2 AND status = 'active'",
        )
        .bind(to_employee_id)
        .bind(actor.tenant_id)
        .fetch_optional(pool)
        .await?
        else {
            return Err(ServerFnError::new("Ese legajo no existe o no está activo."));
        };
        let (from_name,): (String,) = sqlx::query_as(
            "SELECT first_name || ' ' || last_name FROM employees \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(from_id)
        .bind(actor.tenant_id)
        .fetch_one(pool)
        .await?;
        let mut tx = pool.begin().await?;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO recognitions \
                 (tenant_id, from_employee_id, to_employee_id, value_id, message, points) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(actor.tenant_id)
        .bind(from_id)
        .bind(to_employee_id)
        .bind(value_id)
        .bind(&message)
        .bind(points)
        .fetch_one(&mut *tx)
        .await?;
        // The recognition is public: announce it on the community wall in
        // the same transaction (same actor, so the same tenant).
        let body = format!("🏆 {from_name} reconoció a {to_name} por {value_name}: {message}");
        crate::comms::ssr::announce_in(&mut tx, actor, &body).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// The employee's point balance: earned (recognitions received),
    /// available (earned minus approved redemptions) and the points
    /// currently locked in pending redemptions. Only rows of `tenant_id`
    /// count, so another tenant's employee has a zero balance.
    pub async fn redemptions_balance<'e>(
        conn: impl PgExecutor<'e>,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<PointsSummary, ServerFnError> {
        let summary = sqlx::query_as::<_, PointsSummary>(
            "SELECT \
                COALESCE((SELECT SUM(points) FROM recognitions \
                          WHERE to_employee_id = $1 AND tenant_id = $2), 0)::bigint AS earned, \
                (COALESCE((SELECT SUM(points) FROM recognitions \
                           WHERE to_employee_id = $1 AND tenant_id = $2), 0) \
                 - COALESCE((SELECT SUM(points) FROM redemptions \
                             WHERE employee_id = $1 AND tenant_id = $2 \
                               AND status = 'approved'), 0))\
                    ::bigint AS available, \
                COALESCE((SELECT SUM(points) FROM redemptions \
                          WHERE employee_id = $1 AND tenant_id = $2 \
                            AND status = 'pending'), 0)\
                    ::bigint AS pending_redemptions",
        )
        .bind(employee_id)
        .bind(tenant_id)
        .fetch_one(conn)
        .await?;
        Ok(summary)
    }

    /// Creates a PENDING redemption request; the points must fit the
    /// available balance or nothing is written. The check and the insert
    /// run under the employee's points lock ([`lock_balance`]).
    pub async fn request_redemption_for(
        pool: &PgPool,
        actor: &AuthUser,
        points: i32,
        description: &str,
    ) -> Result<Uuid, ServerFnError> {
        let employee_id = active_employee_id(pool, actor).await?;
        if points <= 0 {
            return Err(ServerFnError::new(
                "Los puntos a canjear deben ser mayores a cero.",
            ));
        }
        let description = validated_text(
            description,
            "La descripción no puede estar vacía.",
            "La descripción no puede superar 500 caracteres.",
        )?;
        // The request must fit the available balance; on error nothing
        // is written.
        let mut tx = pool.begin().await?;
        lock_balance(&mut tx, "points", actor.tenant_id, employee_id).await?;
        let balance = redemptions_balance(&mut *tx, actor.tenant_id, employee_id).await?;
        if points as i64 > balance.available {
            tx.rollback().await?;
            return Err(ServerFnError::new(INSUFFICIENT_POINTS));
        }
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO redemptions (tenant_id, employee_id, points, description) \
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(actor.tenant_id)
        .bind(employee_id)
        .bind(points)
        .bind(&description)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// The employee's own redemptions of `tenant_id`, newest first.
    pub async fn list_own_redemptions(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<RedemptionView>, ServerFnError> {
        let rows = sqlx::query_as::<_, RedemptionView>(&format!(
            "{REDEMPTION_SELECT} WHERE r.employee_id = $2 AND r.tenant_id = $3 \
             ORDER BY r.created_at DESC"
        ))
        .bind(time_zone(pool, tenant_id).await?)
        .bind(employee_id)
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The tenant's pending redemption queue (admin), newest first.
    pub async fn pending_queue(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<RedemptionView>, ServerFnError> {
        let rows = sqlx::query_as::<_, RedemptionView>(&format!(
            "{REDEMPTION_SELECT} WHERE r.status = 'pending' AND r.tenant_id = $2 \
             ORDER BY r.created_at DESC"
        ))
        .bind(time_zone(pool, tenant_id).await?)
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Decides a pending redemption; admin-only (leaders never
    /// intervene — redemptions are an HR/prize matter). Only a pending
    /// redemption can be decided, once: the write is conditional on it
    /// still being pending, so of two concurrent decisions exactly one
    /// lands and the other gets the "already decided" error. An approval
    /// consumes points: it runs under the employee's points lock
    /// ([`lock_balance`]) and re-checks the available balance after its
    /// write, in the same transaction, so concurrent approvals never drive
    /// it below zero (the redemption stays pending otherwise).
    pub async fn decide_redemption_for(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
        approve: bool,
    ) -> Result<(), ServerFnError> {
        // Redemptions are an HR/prize matter: only admins decide (a
        // leader never intervenes, unlike leave requests).
        const { AdminOnly::new(Permission::RedemptionsDecide) }.check(actor)?;
        // Another tenant's request is reported exactly like a
        // nonexistent one and never touched.
        let Some((status, employee_id)): Option<(String, Uuid)> = sqlx::query_as(
            "SELECT status, employee_id FROM redemptions WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(actor.tenant_id)
        .fetch_optional(pool)
        .await?
        else {
            return Err(ServerFnError::new("La solicitud de canje no existe."));
        };
        const ALREADY_DECIDED: &str = "La solicitud de canje ya fue resuelta.";
        if status != "pending" {
            return Err(ServerFnError::new(ALREADY_DECIDED));
        }
        let mut tx = pool.begin().await?;
        if approve {
            lock_balance(&mut tx, "points", actor.tenant_id, employee_id).await?;
        }
        // Conditional on still pending: a decision that landed since the
        // read above wins, and this one writes nothing.
        let decided = sqlx::query(
            "UPDATE redemptions SET status = $1, decided_at = now() \
             WHERE id = $2 AND tenant_id = $3 AND status = 'pending'",
        )
        .bind(if approve { "approved" } else { "rejected" })
        .bind(id)
        .bind(actor.tenant_id)
        .execute(&mut *tx)
        .await?;
        if decided.rows_affected() == 0 {
            return Err(ServerFnError::new(ALREADY_DECIDED));
        }
        // The approved redemptions (now including this one) must fit the
        // earned points; otherwise roll back and keep it pending.
        if approve {
            let balance = redemptions_balance(&mut *tx, actor.tenant_id, employee_id).await?;
            if balance.available < 0 {
                tx.rollback().await?;
                return Err(ServerFnError::new(INSUFFICIENT_POINTS));
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// The tenant's celebrations within `days` of `today`: birthdays
    /// (birth_date) and work anniversaries (hire_date, completed years),
    /// sorted by date. `today` is a parameter so tests stay
    /// deterministic. The wall greeting only offers these rows, so it
    /// never targets another tenant's people.
    pub async fn upcoming_for(
        pool: &PgPool,
        tenant_id: Uuid,
        today: NaiveDate,
        days: i64,
    ) -> Result<Vec<CelebrationView>, ServerFnError> {
        let rows: Vec<(Uuid, String, Option<NaiveDate>, NaiveDate)> = sqlx::query_as(
            "SELECT id, (first_name || ' ' || last_name), birth_date, hire_date \
             FROM employees WHERE tenant_id = $1 AND status = 'active' \
             ORDER BY last_name, first_name",
        )
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        let until = today
            .checked_add_days(Days::new(days.max(0) as u64))
            .unwrap_or(today);
        let mut celebrations: Vec<(NaiveDate, CelebrationView)> = Vec::new();
        for (employee_id, name, birth_date, hire_date) in rows {
            // Birthday: the next occurrence of the birth (month, day).
            if let Some(birth) = birth_date {
                if let Some(date) = next_occurrence(birth, today) {
                    if date <= until {
                        celebrations.push((
                            date,
                            CelebrationView {
                                employee_id,
                                name: name.clone(),
                                kind: "birthday".to_string(),
                                date_label: date.format("%d/%m").to_string(),
                                years: None,
                            },
                        ));
                    }
                }
            }
            // Anniversary: completed years since hire (the first year
            // already counts).
            let years = (today.year() - hire_date.year()) as i64;
            if years >= 1 {
                if let Some(date) = next_occurrence(hire_date, today) {
                    if date <= until {
                        celebrations.push((
                            date,
                            CelebrationView {
                                employee_id,
                                name,
                                kind: "anniversary".to_string(),
                                date_label: date.format("%d/%m").to_string(),
                                years: Some(years),
                            },
                        ));
                    }
                }
            }
        }
        celebrations.sort_by_key(|(date, _)| *date);
        Ok(celebrations.into_iter().map(|(_, view)| view).collect())
    }

    /// The caller's linked employee id, requiring an ACTIVE legajo
    /// (comms::ssr keeps the same helper privately; reuse would mean
    /// editing that module).
    async fn active_employee_id(pool: &PgPool, user: &AuthUser) -> Result<Uuid, ServerFnError> {
        let Some(employee_id) = user.employee_id else {
            return Err(ServerFnError::new(
                "Tu usuario no tiene un legajo asociado.",
            ));
        };
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM employees WHERE id = $1 AND tenant_id = $2")
                .bind(employee_id)
                .bind(user.tenant_id)
                .fetch_optional(pool)
                .await?;
        match status.as_deref() {
            Some("active") => Ok(employee_id),
            Some(_) => Err(ServerFnError::new("Tu legajo no está activo.")),
            None => Err(ServerFnError::new(
                "Tu usuario no tiene un legajo asociado.",
            )),
        }
    }

    /// The next occurrence of `date`'s (month, day) on or after `today`.
    /// A Feb 29 date celebrates Mar 1 in non-leap years.
    fn next_occurrence(date: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
        let after_today = (today.month(), today.day()) > (date.month(), date.day());
        let year = today.year() + i32::from(after_today);
        NaiveDate::from_ymd_opt(year, date.month(), date.day())
            .or_else(|| NaiveDate::from_ymd_opt(year, 3, 1))
    }

    /// Trims a text field and enforces the module-wide rule: non-empty
    /// and at most 500 characters (the DB CHECK backs both).
    fn validated_text(text: &str, empty: &str, too_long: &str) -> Result<String, ServerFnError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(ServerFnError::new(empty));
        }
        if trimmed.chars().count() > 500 {
            return Err(ServerFnError::new(too_long));
        }
        Ok(trimmed.to_string())
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// Recognitions page for every role: the point balance, the peer
/// composer and the public feed.
#[component]
pub fn ReconocimientosPage() -> impl IntoView {
    // Bumped by the composer: the resource below re-fetches.
    let refresh = RwSignal::new(0i64);
    // Each part for who holds its permission (what the shell brought): the
    // feed `reconocimientos.ver`, the composer `reconocimientos.reconocer`
    // (over the values, a read of the former), the points
    // `reconocimientos.canjear`.
    let held = crate::permissions::held();
    let reads = held.has(Permission::RecognitionsView);
    let recognizes = reads && held.has(Permission::Recognize);
    let redeems = held.has(Permission::Redeem);
    // A resource, not a bare server-fn future: the server streams its value
    // with the HTML, so the client hydrates the same content it received.
    let data = Resource::new(
        move || refresh.get(),
        move |_| async move {
            (
                if redeems {
                    Some(my_points().await)
                } else {
                    None
                },
                if recognizes {
                    Some(company_values().await)
                } else {
                    None
                },
                if recognizes {
                    Some(recognizable_employees().await)
                } else {
                    None
                },
                if reads {
                    Some(recognitions_feed().await)
                } else {
                    None
                },
            )
        },
    );

    view! {
        <div class="max-w-3xl mx-auto">
            <h1 class="text-2xl font-bold">"Reconocimientos"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Reconocé a tus compañeros por los valores de Nexo y sumales puntos canjeables."
            </p>
            <Suspense fallback=move || {
                view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
            }>
                {move || {
                    Suspend::new(async move {
                        let (points, values, people, feed) = data.await;
                        let parts = (|| {
                            if !reads {
                                return Err(ServerFnError::new(crate::permissions::roles::DENIED));
                            }
                            Ok((
                                points.transpose()?,
                                values.transpose()?,
                                people.transpose()?,
                                feed.transpose()?,
                            ))
                        })();
                        match parts {
                            Ok((points, values, people, feed)) => view! {
                                <div class="space-y-6">
                                    {points.map(|points| view! { <PointsCard points/> })}
                                    {values.zip(people).map(|(values, people)| view! {
                                        <RecognitionComposer values people refresh/>
                                    })}
                                    {feed.map(|feed| view! { <RecognitionFeed feed/> })}
                                </div>
                            }
                            .into_any(),
                            Err(err) => view! {
                                <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                    {refusal_text(&err)}
                                </p>
                            }
                            .into_any(),
                        }
                    })
                    .into_any()
                }}
            </Suspense>
        </div>
    }
}

/// Canjes page for every role: the point balance, the request form and
/// the own history; admins additionally decide the pending queue.
#[component]
pub fn CanjesPage() -> impl IntoView {
    // Bumped by the request form and every queue decision.
    let refresh = RwSignal::new(0i64);
    // Streamed with the HTML (see ReconocimientosPage):
    // `(points, history, is_admin, queue)`.
    // The pending queue section exists only for who decides redemptions
    // (`reconocimientos.decidir_canjes`, as the shell brought it).
    // The points, the form and the history for who redeems
    // (`reconocimientos.canjear`).
    let held = crate::permissions::held();
    let decides = held.has(Permission::RedemptionsDecide);
    let redeems = held.has(Permission::Redeem);
    let data = Resource::new(
        move || refresh.get(),
        move |_| async move {
            let (points, history) = if redeems {
                (Some(my_points().await), Some(my_redemptions().await))
            } else {
                (None, None)
            };
            let is_admin = decides;
            let queue = if is_admin {
                pending_redemptions().await.ok().unwrap_or_default()
            } else {
                Vec::new()
            };
            (points, history, is_admin, queue)
        },
    );

    view! {
        <div class="max-w-3xl mx-auto">
            <h1 class="text-2xl font-bold">"Canjes"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Canjeá tus puntos por premios: Recursos Humanos aprueba cada solicitud."
            </p>
            <Suspense fallback=move || {
                view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
            }>
                {move || {
                    Suspend::new(async move {
                        let (points, history, is_admin, queue) = data.await;
                        let parts = (|| {
                            if !(redeems || is_admin) {
                                return Err(ServerFnError::new(crate::permissions::roles::DENIED));
                            }
                            Ok((points.transpose()?, history.transpose()?))
                        })();
                        match parts {
                            Ok((points, history)) => view! {
                                <div class="space-y-6">
                                    {points.map(|points| view! { <PointsCard points/> })}
                                    {if is_admin {
                                        view! { <RedemptionQueue queue refresh/> }.into_any()
                                    } else {
                                        ().into_any()
                                    }}
                                    {redeems.then(|| view! { <RedemptionForm refresh/> })}
                                    {history.map(|history| view! { <MyRedemptions history/> })}
                                </div>
                            }
                            .into_any(),
                            Err(err) => view! {
                                <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                    {refusal_text(&err)}
                                </p>
                            }
                            .into_any(),
                        }
                    })
                    .into_any()
                }}
            </Suspense>
        </div>
    }
}

/// Celebraciones page for every role: the 30-day window grouped by date,
/// each row with its one-click wall greeting.
#[component]
pub fn CelebracionesPage() -> impl IntoView {
    // A resource, not a bare server-fn future: the server streams its value
    // with the HTML, so the client hydrates the same content it received.
    let celebrations = Resource::new(|| (), |_| upcoming_celebrations());

    view! {
        <div class="max-w-2xl mx-auto">
            <h1 class="text-2xl font-bold">"Celebraciones"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Cumpleaños y aniversarios de los próximos 30 días."
            </p>
            <Suspense fallback=move || {
                view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
            }>
                {move || {
                    Suspend::new(async move {
                        match celebrations.await {
                            Ok(celebrations) => {
                                view! { <CelebrationList celebrations/> }.into_any()
                            }
                            Err(err) => view! {
                                <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                    {refusal_text(&err)}
                                </p>
                            }
                            .into_any(),
                        }
                    })
                    .into_any()
                }}
            </Suspense>
        </div>
    }
}

/// The point balance card: Ganados / Disponibles / Pendientes.
#[component]
fn PointsCard(points: PointsSummary) -> impl IntoView {
    let PointsSummary {
        earned,
        available,
        pending_redemptions,
    } = points;
    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <div class="grid grid-cols-3 gap-4 text-center">
                <div>
                    <div class="text-3xl font-bold text-blue-600">{earned}</div>
                    <div class="mt-1 text-sm text-slate-500">"Ganados"</div>
                </div>
                <div>
                    <div class="text-3xl font-semibold text-green-600">{available}</div>
                    <div class="mt-1 text-sm text-slate-500">"Disponibles"</div>
                </div>
                <div>
                    <div class="text-3xl font-semibold text-amber-600">{pending_redemptions}</div>
                    <div class="mt-1 text-sm text-slate-500">"Pendientes"</div>
                </div>
            </div>
            <p class="mt-4 text-xs text-slate-400">
                "Puntos recibidos por reconocimientos; los canjes aprobados descuentan del disponible."
            </p>
        </div>
    }
}

/// The recognition composer: destinatario, valor, mensaje y puntos.
#[component]
fn RecognitionComposer(
    values: Vec<CompanyValueView>,
    people: Vec<EmployeeOption>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let create_action = ServerAction::<CreateRecognition>::new();
    let create_value = create_action.value();

    // On success, bump `refresh` (the parent branch re-fetches) and
    // clear the value so the same result does not re-trigger.
    Effect::new(move |_| {
        if let Some(Ok(_)) = create_value.get() {
            create_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let empty = people.is_empty() || values.is_empty();

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <h2 class="text-lg font-semibold mb-4">"Reconocer a alguien"</h2>
            {if empty {
                view! {
                    <p class="text-sm text-slate-500">
                        "No hay compañeros para reconocer todavía."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ActionForm action=create_action>
                        <div class="space-y-4">
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">
                                    "A quién"
                                </span>
                                <select name="to_employee_id" required=true class=FIELD_CLASS>
                                    {people.iter().map(|person| view! {
                                        <option value=person.id.to_string()>
                                            {person.name.clone()}
                                        </option>
                                    }).collect_view()}
                                </select>
                            </label>
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">
                                    "Valor"
                                </span>
                                <select name="value_id" required=true class=FIELD_CLASS>
                                    {values.iter().map(|value| view! {
                                        <option value=value.id.to_string()>
                                            {format!("{} {}", value.emoji, value.name)}
                                        </option>
                                    }).collect_view()}
                                </select>
                            </label>
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">
                                    "Mensaje"
                                </span>
                                <textarea
                                    name="message"
                                    rows="3"
                                    required=true
                                    class=FIELD_CLASS
                                    placeholder="Contá por qué merece el reconocimiento…"
                                ></textarea>
                            </label>
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">
                                    "Puntos"
                                </span>
                                <select name="points" class=FIELD_CLASS>
                                    <option value="10">"10 puntos"</option>
                                    <option value="25">"25 puntos"</option>
                                    <option value="50">"50 puntos"</option>
                                </select>
                            </label>
                            <div class="flex flex-wrap items-center gap-3">
                                <button
                                    type="submit"
                                    class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                                >
                                    "Reconocer"
                                </button>
                                {move || match create_value.get() {
                                    Some(Err(ref err)) => view! {
                                        <span class="text-sm text-red-600">{refusal_text(err)}</span>
                                    }
                                    .into_any(),
                                    _ => ().into_any(),
                                }}
                            </div>
                        </div>
                    </ActionForm>
                }
                .into_any()
            }}
        </div>
    }
}

/// The public recognition feed: one card per recognition.
#[component]
fn RecognitionFeed(feed: Vec<RecognitionView>) -> impl IntoView {
    let empty = feed.is_empty();
    view! {
        <div class="rounded-xl border border-slate-200 bg-white">
            <div class="px-5 py-4 border-b border-slate-100">
                <h2 class="text-lg font-semibold">"Últimos reconocimientos"</h2>
            </div>
            {if empty {
                view! {
                    <p class="px-5 py-4 text-sm text-slate-500">
                        "Todavía no hay reconocimientos."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="divide-y divide-slate-100">
                        <For each=move || feed.clone() key=|recognition| recognition.id let:recognition>
                            <li class="px-5 py-4">
                                <div class="flex flex-wrap items-center gap-2">
                                    <span class="text-base">"🏆"</span>
                                    <span class="font-medium text-slate-900">
                                        {recognition.from_name.clone()}
                                    </span>
                                    <span class="text-slate-400">"→"</span>
                                    <span class="font-medium text-slate-900">
                                        {recognition.to_name.clone()}
                                    </span>
                                    <span class="rounded-full px-2 py-0.5 text-xs font-medium bg-blue-100 text-blue-700">
                                        {format!("{} {}", recognition.value_emoji, recognition.value_name)}
                                    </span>
                                    <span class="rounded-full px-2 py-0.5 text-xs font-medium bg-amber-100 text-amber-700">
                                        {"+"}{recognition.points}" pts"
                                    </span>
                                    <span class="text-xs text-slate-400">
                                        {recognition.created_label.clone()}
                                    </span>
                                </div>
                                <p class="mt-1 text-sm text-slate-700">
                                    {recognition.message.clone()}
                                </p>
                            </li>
                        </For>
                    </ul>
                }
                .into_any()
            }}
        </div>
    }
}

/// The redemption request form: points plus the prize description.
#[component]
fn RedemptionForm(refresh: RwSignal<i64>) -> impl IntoView {
    let request_action = ServerAction::<RequestRedemption>::new();
    let request_value = request_action.value();

    // Same refresh contract as the recognition composer.
    Effect::new(move |_| {
        if let Some(Ok(_)) = request_value.get() {
            request_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <h2 class="text-lg font-semibold mb-4">"Solicitar canje"</h2>
            <ActionForm action=request_action>
                <div class="space-y-4">
                    <label class="block">
                        <span class="block text-sm font-medium text-slate-700 mb-1">
                            "Puntos a canjear"
                        </span>
                        <input name="points" type="number" min="1" required=true class=FIELD_CLASS/>
                    </label>
                    <label class="block">
                        <span class="block text-sm font-medium text-slate-700 mb-1">
                            "¿Qué premio querés?"
                        </span>
                        <textarea
                            name="description"
                            rows="2"
                            required=true
                            class=FIELD_CLASS
                            placeholder="Por ejemplo: gift card, un día libre…"
                        ></textarea>
                    </label>
                    <div class="flex flex-wrap items-center gap-3">
                        <button
                            type="submit"
                            class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                        >
                            "Solicitar canje"
                        </button>
                        {move || match request_value.get() {
                            Some(Err(ref err)) => view! {
                                <span class="text-sm text-red-600">{refusal_text(err)}</span>
                            }
                            .into_any(),
                            _ => ().into_any(),
                        }}
                    </div>
                </div>
            </ActionForm>
        </div>
    }
}

/// The admin's pending queue: one decision form per row.
#[component]
fn RedemptionQueue(queue: Vec<RedemptionView>, refresh: RwSignal<i64>) -> impl IntoView {
    let empty = queue.is_empty();
    view! {
        <section class="rounded-xl border border-slate-200 bg-white">
            <div class="px-5 py-4 border-b border-slate-100">
                <h2 class="text-lg font-semibold">"Solicitudes pendientes"</h2>
            </div>
            {if empty {
                view! {
                    <p class="px-5 py-4 text-sm text-slate-500">
                        "No hay canjes pendientes."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="divide-y divide-slate-100">
                        <For each=move || queue.clone() key=|redemption| redemption.id let:redemption>
                            <RedemptionDecisionRow redemption refresh/>
                        </For>
                    </ul>
                }
                .into_any()
            }}
        </section>
    }
}

/// One pending redemption with its Aprobar / Rechazar form. The action
/// lives here so each row shows its own decision error.
#[component]
fn RedemptionDecisionRow(redemption: RedemptionView, refresh: RwSignal<i64>) -> impl IntoView {
    let decide_action = ServerAction::<DecideRedemption>::new();
    let decide_value = decide_action.value();

    // A resolved decision bumps `refresh`: the queue and the balance
    // re-fetch, and this row (no longer pending) disappears.
    Effect::new(move |_| {
        if let Some(Ok(_)) = decide_value.get() {
            decide_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    // Each form owns its id string (the view macro moves attribute
    // values into per-branch closures).
    let id = redemption.id.to_string();
    let employee = redemption.employee_name.clone();
    let points = redemption.points;
    let description = redemption.description.clone();

    view! {
        <li class="flex flex-col sm:flex-row sm:items-center gap-3 px-5 py-4">
            <div class="flex-1 min-w-0">
                <div class="font-medium">{employee}</div>
                <div class="text-sm text-slate-500">
                    {points} " pts · " {description}
                </div>
            </div>
            <ActionForm action=decide_action>
                <div class="flex gap-2">
                    <input type="hidden" name="id" value=id/>
                    <button
                        type="submit"
                        name="approve"
                        value="true"
                        class="rounded-lg bg-green-600 hover:bg-green-700 text-white text-sm font-semibold px-3 py-1.5 transition-colors"
                    >
                        "Aprobar"
                    </button>
                    <button
                        type="submit"
                        name="approve"
                        value="false"
                        class="rounded-lg border border-red-300 text-red-600 hover:bg-red-50 text-sm font-semibold px-3 py-1.5 transition-colors"
                    >
                        "Rechazar"
                    </button>
                </div>
            </ActionForm>
            {move || match decide_value.get() {
                Some(Err(ref err)) => view! {
                    <p class="text-sm text-red-600">{refusal_text(err)}</p>
                }
                .into_any(),
                _ => ().into_any(),
            }}
        </li>
    }
}

/// Own redemption history, newest first (server-ordered).
#[component]
fn MyRedemptions(history: Vec<RedemptionView>) -> impl IntoView {
    let empty = history.is_empty();
    view! {
        <div class="rounded-xl border border-slate-200 bg-white">
            <div class="px-5 py-4 border-b border-slate-100">
                <h2 class="text-lg font-semibold">"Mis canjes"</h2>
            </div>
            {if empty {
                view! {
                    <p class="px-5 py-4 text-sm text-slate-500">
                        "Todavía no pediste ningún canje."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="divide-y divide-slate-100">
                        <For each=move || history.clone() key=|redemption| redemption.id let:redemption>
                            {let (label, badge) = redemption_status_badge(&redemption.status);
                             let decided = redemption.decided_label.clone();
                             view! {
                                <li class="px-5 py-4">
                                    <div class="flex flex-wrap items-center gap-2">
                                        <span class="font-medium">
                                            {redemption.description.clone()}
                                        </span>
                                        <span class="rounded-full px-2 py-0.5 text-xs font-medium bg-amber-100 text-amber-700">
                                            {"+"}{redemption.points}" pts"
                                        </span>
                                        <span class=badge>{label}</span>
                                        <span class="text-xs text-slate-400">
                                            {redemption.created_label.clone()}
                                        </span>
                                    </div>
                                    {decided.map(|label| view! {
                                        <div class="mt-1 text-xs text-slate-400">
                                            "Resuelto el " {label}
                                        </div>
                                    })}
                                </li>
                             }}
                        </For>
                    </ul>
                }
                .into_any()
            }}
        </div>
    }
}

/// The 30-day window grouped by day, each row with its greeting.
#[component]
fn CelebrationList(celebrations: Vec<CelebrationView>) -> impl IntoView {
    // The server sorts by date; adjacent rows sharing a label form a day
    // group (labels are unique per day inside the window).
    let mut groups: Vec<(String, Vec<CelebrationView>)> = Vec::new();
    for celebration in celebrations {
        match groups.last_mut() {
            Some((label, rows)) if *label == celebration.date_label => {
                rows.push(celebration);
            }
            _ => groups.push((celebration.date_label.clone(), vec![celebration])),
        }
    }
    let empty = groups.is_empty();

    view! {
        <div class="rounded-xl border border-slate-200 bg-white">
            <div class="px-5 py-4 border-b border-slate-100">
                <h2 class="text-lg font-semibold">"Próximos 30 días"</h2>
            </div>
            {if empty {
                view! {
                    <p class="px-5 py-4 text-sm text-slate-500">
                        "No hay celebraciones en los próximos 30 días."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="divide-y divide-slate-100">
                        <For each=move || groups.clone() key=|(label, _)| label.clone() let:group>
                            {let (label, rows) = group;
                             view! {
                                <li class="px-5 py-4">
                                    <div class="text-sm font-semibold text-slate-500">
                                        {label}
                                    </div>
                                    <ul class="mt-2 space-y-2">
                                        <For
                                            each=move || rows.clone()
                                            key=|celebration| (celebration.employee_id, celebration.kind.clone())
                                            let:celebration
                                        >
                                            <CelebrationRow celebration/>
                                        </For>
                                    </ul>
                                </li>
                             }}
                        </For>
                    </ul>
                }
                .into_any()
            }}
        </div>
    }
}

/// One upcoming celebration with its one-click wall greeting. The form
/// reuses the wall's own post action; each row owns its hidden-input
/// strings (the view macro moves attribute values).
#[component]
fn CelebrationRow(celebration: CelebrationView) -> impl IntoView {
    // The greeting is a wall post (`comunicacion.publicar`).
    let greets = crate::permissions::held().has(Permission::WallPost);
    let (emoji, label) = celebration_badge(&celebration.kind, celebration.years);
    let name = celebration.name.clone();
    let date_label = celebration.date_label.clone();
    let kind_input = "post".to_string();
    let body_input = greeting_body(&celebration);

    let greet_action = ServerAction::<crate::comms::CreatePost>::new();
    let greet_value = greet_action.value();

    view! {
        <li class="flex flex-col sm:flex-row sm:items-center gap-3">
            <div class="flex-1 min-w-0 text-sm text-slate-700">
                <span class="text-base">{emoji}</span> " "
                <span class="font-medium">{name}</span> " — " {label}
                " (" {date_label} ")"
            </div>
            <div class="flex items-center gap-3">
                {greets.then(|| view! {
                <ActionForm action=greet_action>
                    <input type="hidden" name="kind" value=kind_input/>
                    <input type="hidden" name="body" value=body_input/>
                    <button
                        type="submit"
                        class="rounded-lg border border-slate-300 text-slate-600 hover:bg-slate-100 text-sm font-semibold px-3 py-1.5 transition-colors"
                    >
                        "Saludar en el muro"
                    </button>
                </ActionForm>
                })}
                {move || match greet_value.get() {
                    Some(Ok(_)) => view! {
                        <span class="text-sm text-green-600">"✓ Saludo publicado"</span>
                    }
                    .into_any(),
                    Some(Err(ref err)) => view! {
                        <span class="text-sm text-red-600">{refusal_text(err)}</span>
                    }
                    .into_any(),
                    _ => ().into_any(),
                }}
            </div>
        </li>
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ssr;
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr as legajo;
    use crate::employees::EmployeeInput;
    use crate::tenant::DEMO_ORG_ID;
    use chrono::NaiveDate;
    use uuid::Uuid;

    /// A minimal employee form input (mirrors the other modules'
    /// helpers).
    fn employee_input(first: &str, last: &str, email: &str) -> EmployeeInput {
        EmployeeInput {
            first_name: first.into(),
            last_name: last.into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: None,
            manager_id: None,
            location: None,
            phone: None,
            hire_date: "2024-03-01".into(),
            birth_date: None,
        }
    }

    /// Seeds a user linked to `employee_id` and returns the `AuthUser` the
    /// session resolver would produce, without going through HTTP.
    async fn linked_user(
        pool: &sqlx::PgPool,
        email: &str,
        employee_id: Uuid,
        role: Role,
    ) -> AuthUser {
        linked_user_in(pool, DEMO_ORG_ID, email, employee_id, role).await
    }

    /// Like [`linked_user`], in the given tenant.
    async fn linked_user_in(
        pool: &sqlx::PgPool,
        tenant_id: Uuid,
        email: &str,
        employee_id: Uuid,
        role: Role,
    ) -> AuthUser {
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(tenant_id)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            tenant_id,
            email: email.to_string(),
            role,
            employee_id: Some(employee_id),
            employee_full_name: None,
        }
    }

    /// The id of a seeded company value by name (migration 0009).
    async fn value_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
        let (id,): (Uuid,) =
            sqlx::query_as("SELECT id FROM company_values WHERE tenant_id = $1 AND name = $2")
                .bind(DEMO_ORG_ID)
                .bind(name)
                .fetch_one(pool)
                .await
                .unwrap();
        id
    }

    /// A recognition and a redemption are dated in the zone of the company,
    /// which may be another day than in UTC.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_dates_are_those_of_the_company(pool: sqlx::PgPool) {
        let mut people = Vec::new();
        for (name, email) in [("Ana", "ana@nexo.dev"), ("Beto", "beto@nexo.dev")] {
            let input = employee_input(name, "Ríos", email);
            let id = legajo::save(&pool, DEMO_ORG_ID, None, &input).await;
            people.push(id.unwrap());
        }
        sqlx::query(
            "INSERT INTO recognitions (tenant_id, from_employee_id, to_employee_id, value_id, \
                                       message, points, created_at) \
             VALUES ($1, $2, $3, $4, 'Gracias', 10, '2026-03-05T01:30:00Z')",
        )
        .bind(DEMO_ORG_ID)
        .bind(people[0])
        .bind(people[1])
        .bind(value_id(&pool, "Excelencia").await)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO redemptions (tenant_id, employee_id, points, description, status, \
                                      created_at, decided_at) \
             VALUES ($1, $2, 10, 'Decidido', 'rejected', \
                     '2026-03-05T01:30:00Z', '2026-03-05T02:45:00Z'), \
                    ($1, $2, 10, 'Pendiente', 'pending', '2026-03-04T02:45:00Z', NULL)",
        )
        .bind(DEMO_ORG_ID)
        .bind(people[0])
        .execute(&pool)
        .await
        .unwrap();
        for (zone, [made, decided, asked]) in [
            (
                "America/Argentina/Buenos_Aires",
                ["04/03 22:30", "04/03 23:45", "03/03 23:45"],
            ),
            (
                "Europe/Madrid",
                ["05/03 02:30", "05/03 03:45", "04/03 03:45"],
            ),
        ] {
            sqlx::query("UPDATE organizations SET time_zone = $2 WHERE id = $1")
                .bind(DEMO_ORG_ID)
                .bind(zone)
                .execute(&pool)
                .await
                .unwrap();
            let feed = ssr::feed(&pool, DEMO_ORG_ID).await.unwrap();
            assert_eq!(feed.len(), 1, "{zone}");
            assert_eq!(feed[0].created_label, made, "{zone}");
            let own = ssr::list_own_redemptions(&pool, DEMO_ORG_ID, people[0]).await;
            let own: Vec<_> = own
                .unwrap()
                .into_iter()
                .map(|row| (row.created_label, row.decided_label))
                .collect();
            let expected = [
                (made.to_owned(), Some(decided.to_owned())),
                (asked.to_owned(), None),
            ];
            assert_eq!(own, expected, "{zone}");
            let pending = ssr::pending_queue(&pool, DEMO_ORG_ID).await.unwrap();
            assert_eq!(pending.len(), 1, "{zone}");
            assert_eq!(pending[0].created_label, asked, "{zone}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn self_recognition_blocked(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let ana_user = linked_user(&pool, "ana@nexo.dev", ana, Role::Employee).await;
        let value = value_id(&pool, "Excelencia").await;

        // Recognizing yourself is blocked by the module rule…
        let denied = ssr::recognize(&pool, &ana_user, ana, value, "Autofloración", 10).await;
        let message = denied
            .expect_err("self-recognition must be blocked")
            .to_string();
        assert!(
            message.contains("No podés reconocerte"),
            "unexpected error: {message}"
        );

        // …and leaves no row behind.
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recognitions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            count, 0,
            "a rejected self-recognition must not create a row"
        );

        // The DB CHECK backs the rule even for raw writes.
        let raw = sqlx::query(
            "INSERT INTO recognitions \
                 (tenant_id, from_employee_id, to_employee_id, value_id, message, points) \
             VALUES ($1, $2, $2, $3, 'x', 10)",
        )
        .bind(DEMO_ORG_ID)
        .bind(ana)
        .bind(value)
        .execute(&pool)
        .await;
        assert!(
            raw.is_err(),
            "the DB CHECK must back the self-recognition rule"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn recognition_creates_wall_post(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let ana_user = linked_user(&pool, "ana@nexo.dev", ana, Role::Employee).await;
        let beto = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "beto@nexo.dev"),
        )
        .await
        .unwrap();
        let value = value_id(&pool, "Trabajo en equipo").await;

        ssr::recognize(
            &pool,
            &ana_user,
            beto,
            value,
            "Gran trabajo en el deploy",
            25,
        )
        .await
        .unwrap();

        // The feed shows the recognition with all its joins.
        let feed = ssr::feed(&pool, DEMO_ORG_ID).await.unwrap();
        assert_eq!(feed.len(), 1);
        assert_eq!(feed[0].from_name, "Ana Ríos");
        assert_eq!(feed[0].to_name, "Beto Soto");
        assert_eq!(feed[0].value_emoji, "🤝");
        assert_eq!(feed[0].value_name, "Trabajo en equipo");
        assert_eq!(feed[0].message, "Gran trabajo en el deploy");
        assert_eq!(feed[0].points, 25);

        // The wall post announces it with the exact expected body.
        let (kind, body): (String, String) = sqlx::query_as("SELECT kind, body FROM posts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(kind, "post");
        assert_eq!(
            body,
            "🏆 Ana Ríos reconoció a Beto Soto por Trabajo en equipo: Gran trabajo en el deploy"
        );

        // The recognized peer's balance reflects the received points.
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, beto)
            .await
            .unwrap();
        assert_eq!(balance.earned, 25);
        assert_eq!(balance.available, 25);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn redemption_above_balance_rejected_without_row(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let ana_user = linked_user(&pool, "ana@nexo.dev", ana, Role::Employee).await;

        // No recognitions received: nothing is available to redeem.
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, ana)
            .await
            .unwrap();
        assert_eq!(balance.available, 0);

        let denied = ssr::request_redemption_for(&pool, &ana_user, 50, "Gift card").await;
        let message = denied
            .expect_err("a redemption above the balance must be rejected")
            .to_string();
        assert!(
            message.contains("Puntos insuficientes"),
            "unexpected error: {message}"
        );

        // The rejection leaves no row behind.
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM redemptions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0, "a rejected redemption must not create a row");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deciding_redemption_requires_admin(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let ana_user = linked_user(&pool, "ana@nexo.dev", ana, Role::Employee).await;
        let beto = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "beto@nexo.dev"),
        )
        .await
        .unwrap();
        let leader = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "diego@nexo.dev"),
        )
        .await
        .unwrap();
        let leader_user = linked_user(&pool, "diego@nexo.dev", leader, Role::Leader).await;
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev"),
        )
        .await
        .unwrap();
        let admin_user = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;
        let value = value_id(&pool, "Excelencia").await;

        // Ana earned 50 points (a peer recognition).
        sqlx::query(
            "INSERT INTO recognitions \
                 (tenant_id, from_employee_id, to_employee_id, value_id, message, points) \
             VALUES ($1, $2, $3, $4, 'Gran soporte', 50)",
        )
        .bind(DEMO_ORG_ID)
        .bind(beto)
        .bind(ana)
        .bind(value)
        .execute(&pool)
        .await
        .unwrap();

        let id = ssr::request_redemption_for(&pool, &ana_user, 30, "Gift card de café")
            .await
            .unwrap();

        // A leader cannot decide (redemptions are an HR matter)…
        let denied = ssr::decide_redemption_for(&pool, &leader_user, id, true).await;
        let message = denied
            .expect_err("a leader must not decide redemptions")
            .to_string();
        assert!(
            message.contains("No tenés permisos"),
            "unexpected error: {message}"
        );

        // …the row stays pending, and a pending request does not consume
        // the available balance.
        let (status,): (String,) = sqlx::query_as("SELECT status FROM redemptions WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "pending");
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, ana)
            .await
            .unwrap();
        assert_eq!(
            balance.available, 50,
            "a pending redemption must not reduce the available points"
        );

        // The admin approves: status and decided_at land, and the
        // balance follows.
        ssr::decide_redemption_for(&pool, &admin_user, id, true)
            .await
            .unwrap();
        let row: (String, bool) =
            sqlx::query_as("SELECT status, decided_at IS NOT NULL FROM redemptions WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row, ("approved".to_string(), true));
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, ana)
            .await
            .unwrap();
        assert_eq!(balance.earned, 50);
        assert_eq!(balance.available, 20);
        assert_eq!(balance.pending_redemptions, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn upcoming_celebrations_use_the_given_today(pool: sqlx::PgPool) {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();

        // A birthday tomorrow…
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        sqlx::query("UPDATE employees SET birth_date = DATE '1990-12-03' WHERE id = $1")
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();
        // …an anniversary today (exactly one completed year)…
        let diego = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "diego@nexo.dev"),
        )
        .await
        .unwrap();
        sqlx::query("UPDATE employees SET hire_date = DATE '2025-12-02' WHERE id = $1")
            .bind(diego)
            .execute(&pool)
            .await
            .unwrap();
        // …and a birthday 39 days away, outside the window.
        let camila = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Camila", "Ortega", "camila@nexo.dev"),
        )
        .await
        .unwrap();
        sqlx::query("UPDATE employees SET birth_date = DATE '1990-01-10' WHERE id = $1")
            .bind(camila)
            .execute(&pool)
            .await
            .unwrap();

        let celebrations = ssr::upcoming_for(&pool, DEMO_ORG_ID, today, 30)
            .await
            .unwrap();
        assert_eq!(
            celebrations.len(),
            2,
            "only the in-window celebrations appear"
        );

        // Sorted by date: today's anniversary leads, then tomorrow's
        // birthday.
        let anniversary = &celebrations[0];
        assert_eq!(anniversary.name, "Diego Fuentes");
        assert_eq!(anniversary.kind, "anniversary");
        assert_eq!(anniversary.years, Some(1));
        assert_eq!(anniversary.date_label, "02/12");
        let birthday = &celebrations[1];
        assert_eq!(birthday.name, "Ana Ríos");
        assert_eq!(birthday.kind, "birthday");
        assert_eq!(birthday.years, None);
        assert_eq!(birthday.date_label, "03/12");
        assert!(
            !celebrations.iter().any(|c| c.name == "Camila Ortega"),
            "a birthday 39 days away stays outside the 30-day window"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn employee_birth_date_roundtrip(pool: sqlx::PgPool) {
        // The legajo form posts the birth date as an optional string.
        let input = EmployeeInput {
            birth_date: Some("1990-05-20".into()),
            ..employee_input("Ana", "Ríos", "ana@nexo.dev")
        };
        let id = legajo::save(&pool, DEMO_ORG_ID, None, &input)
            .await
            .unwrap();

        let employee = legajo::get_in_tenant(&pool, DEMO_ORG_ID, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            employee.birth_date,
            Some(NaiveDate::from_ymd_opt(1990, 5, 20).unwrap()),
            "save must persist the parsed birth date and get must return it"
        );
    }

    // -----------------------------------------------------------------------
    // Tenant isolation (org A = the demo organization, org B = a second one)
    // -----------------------------------------------------------------------

    /// The day the isolation tests treat as "today" for celebrations.
    fn isolation_today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()
    }

    /// A second tenant. `company_values` is seeded only for the demo
    /// organization, so B gets its own catalog here (one name shared with
    /// A on purpose). Berta (admin) recognizes Bruno for 50 points (which
    /// also posts on B's wall); Bruno has one approved redemption (20) and
    /// one pending (10), a birthday on 03/12 and his first anniversary on
    /// 02/12 — both inside A's 30-day test window.
    struct OrgB {
        tenant_id: Uuid,
        admin_employee_id: Uuid,
        employee_id: Uuid,
        value_ids: Vec<Uuid>,
        pending_redemption: Uuid,
    }

    async fn create_org_b(pool: &sqlx::PgPool) -> OrgB {
        let (tenant_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let mut value_ids = Vec::new();
        for (emoji, name) in [("🏆", "Excelencia"), ("🚀", "Velocidad B")] {
            let (id,): (Uuid,) = sqlx::query_as(
                "INSERT INTO company_values (tenant_id, emoji, name) \
                 VALUES ($1, $2, $3) RETURNING id",
            )
            .bind(tenant_id)
            .bind(emoji)
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap();
            value_ids.push(id);
        }
        let admin_employee_id = legajo::save(
            pool,
            tenant_id,
            None,
            &employee_input("Berta", "Bianchi", "berta@orgb.dev"),
        )
        .await
        .unwrap();
        let admin = linked_user_in(
            pool,
            tenant_id,
            "admin@orgb.dev",
            admin_employee_id,
            Role::Admin,
        )
        .await;
        let bruno_input = EmployeeInput {
            hire_date: "2025-12-02".into(),
            birth_date: Some("1990-12-03".into()),
            ..employee_input("Bruno", "Bravo", "bruno@orgb.dev")
        };
        let employee_id = legajo::save(pool, tenant_id, None, &bruno_input)
            .await
            .unwrap();
        let employee = linked_user_in(
            pool,
            tenant_id,
            "usuario@orgb.dev",
            employee_id,
            Role::Employee,
        )
        .await;
        ssr::recognize(pool, &admin, employee_id, value_ids[0], "Gran cierre B", 50)
            .await
            .unwrap();
        let approved = ssr::request_redemption_for(pool, &employee, 20, "Canje B aprobado")
            .await
            .unwrap();
        ssr::decide_redemption_for(pool, &admin, approved, true)
            .await
            .unwrap();
        let pending_redemption =
            ssr::request_redemption_for(pool, &employee, 10, "Canje B pendiente")
                .await
                .unwrap();
        OrgB {
            tenant_id,
            admin_employee_id,
            employee_id,
            value_ids,
            pending_redemption,
        }
    }

    /// Org A (the demo organization): Ana (birthday 05/12), Beto and the
    /// admin Paula. Ana recognizes Beto for 25 points and Beto has one
    /// pending redemption (10).
    struct OrgA {
        admin: AuthUser,
        ana: AuthUser,
        ana_id: Uuid,
        beto_id: Uuid,
    }

    async fn create_org_a(pool: &sqlx::PgPool) -> OrgA {
        let ana_input = EmployeeInput {
            birth_date: Some("1991-12-05".into()),
            ..employee_input("Ana", "Ríos", "ana@nexo.dev")
        };
        let ana_id = legajo::save(pool, DEMO_ORG_ID, None, &ana_input)
            .await
            .unwrap();
        let ana = linked_user(pool, "ana@nexo.dev", ana_id, Role::Employee).await;
        let beto_id = legajo::save(
            pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "beto@nexo.dev"),
        )
        .await
        .unwrap();
        let beto = linked_user(pool, "beto@nexo.dev", beto_id, Role::Employee).await;
        let admin_legajo = legajo::save(
            pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev"),
        )
        .await
        .unwrap();
        let admin = linked_user(pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;
        let value = value_id(pool, "Excelencia").await;
        ssr::recognize(pool, &ana, beto_id, value, "Gran deploy de A", 25)
            .await
            .unwrap();
        ssr::request_redemption_for(pool, &beto, 10, "Canje A")
            .await
            .unwrap();
        OrgA {
            admin,
            ana,
            ana_id,
            beto_id,
        }
    }

    async fn count(pool: &sqlx::PgPool, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
    }

    /// (earned, available, pending) of a balance.
    fn points(summary: &super::PointsSummary) -> (i64, i64, i64) {
        (
            summary.earned,
            summary.available,
            summary.pending_redemptions,
        )
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn feed_celebrations_and_picker_never_include_another_tenant(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let a = create_org_a(&pool).await;

        // A's recognition feed holds only A's recognition…
        let feed = ssr::feed(&pool, DEMO_ORG_ID).await.unwrap();
        let rows: Vec<(String, String, String)> = feed
            .iter()
            .map(|r| (r.from_name.clone(), r.to_name.clone(), r.message.clone()))
            .collect();
        assert_eq!(
            rows,
            vec![(
                "Ana Ríos".to_string(),
                "Beto Soto".to_string(),
                "Gran deploy de A".to_string()
            )],
            "A's feed must not include B's recognitions"
        );
        // …while B's own feed still shows B's (the data exists).
        let b_feed = ssr::feed(&pool, b.tenant_id).await.unwrap();
        assert_eq!(b_feed.len(), 1);
        assert_eq!(b_feed[0].to_name, "Bruno Bravo");

        // A's celebrations list only A's people: Bruno's birthday and
        // anniversary fall in the same window but belong to B.
        let celebrations = ssr::upcoming_for(&pool, DEMO_ORG_ID, isolation_today(), 30)
            .await
            .unwrap();
        let names: Vec<(Uuid, String, String)> = celebrations
            .iter()
            .map(|c| (c.employee_id, c.name.clone(), c.kind.clone()))
            .collect();
        assert_eq!(
            names,
            vec![(a.ana_id, "Ana Ríos".to_string(), "birthday".to_string())],
            "A's celebrations (and so the wall greetings) must not include B's people"
        );
        let b_celebrations = ssr::upcoming_for(&pool, b.tenant_id, isolation_today(), 30)
            .await
            .unwrap();
        assert_eq!(b_celebrations.len(), 2, "B keeps its own celebrations");
        assert!(b_celebrations
            .iter()
            .all(|c| c.employee_id == b.employee_id));

        // The recipient picker offers only A's peers.
        let picker = ssr::recognizable_for(&pool, DEMO_ORG_ID, a.ana_id)
            .await
            .unwrap();
        let picker: Vec<String> = picker.into_iter().map(|e| e.name).collect();
        assert_eq!(
            picker,
            vec!["Paula Gómez".to_string(), "Beto Soto".to_string()],
            "the recipient picker must not offer B's employees"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn recognizing_another_tenants_employee_is_like_nonexistent(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let a = create_org_a(&pool).await;
        let value = value_id(&pool, "Excelencia").await;
        let recognitions_before = count(&pool, "SELECT COUNT(*) FROM recognitions").await;
        let posts_before = count(&pool, "SELECT COUNT(*) FROM posts").await;

        let missing = ssr::recognize(&pool, &a.ana, Uuid::new_v4(), value, "Hola", 10)
            .await
            .expect_err("a nonexistent recipient must be rejected")
            .to_string();
        let foreign = ssr::recognize(&pool, &a.ana, b.employee_id, value, "Hola", 10)
            .await
            .expect_err("another tenant's recipient must be rejected")
            .to_string();
        assert_eq!(
            foreign, missing,
            "a foreign recipient must look exactly like a nonexistent one"
        );
        assert!(
            foreign.contains("Ese legajo no existe o no está activo."),
            "unexpected error: {foreign}"
        );

        // A value from B's catalog is a nonexistent value (T2a scope).
        let missing_value = ssr::recognize(&pool, &a.ana, a.beto_id, Uuid::new_v4(), "Hola", 10)
            .await
            .expect_err("a nonexistent value must be rejected")
            .to_string();
        let foreign_value = ssr::recognize(&pool, &a.ana, a.beto_id, b.value_ids[1], "Hola", 10)
            .await
            .expect_err("another tenant's value must be rejected")
            .to_string();
        assert_eq!(foreign_value, missing_value);
        assert!(
            foreign_value.contains("Ese valor no existe."),
            "unexpected error: {foreign_value}"
        );

        // Nothing was written: no recognition row, no wall post, and
        // Bruno's balance in B is untouched.
        assert_eq!(
            count(&pool, "SELECT COUNT(*) FROM recognitions").await,
            recognitions_before,
            "a rejected recognition must not create a row"
        );
        assert_eq!(
            count(&pool, "SELECT COUNT(*) FROM posts").await,
            posts_before,
            "a rejected recognition must not post on any wall"
        );
        let bruno = ssr::redemptions_balance(&pool, b.tenant_id, b.employee_id)
            .await
            .unwrap();
        assert_eq!(points(&bruno), (50, 30, 10));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deciding_another_tenants_redemption_is_like_nonexistent(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let a = create_org_a(&pool).await;
        let row_sql = "SELECT status, decided_at IS NULL, points::bigint, description \
                       FROM redemptions WHERE id = $1";
        let before: (String, bool, i64, String) = sqlx::query_as(row_sql)
            .bind(b.pending_redemption)
            .fetch_one(&pool)
            .await
            .unwrap();

        let missing = ssr::decide_redemption_for(&pool, &a.admin, Uuid::new_v4(), true)
            .await
            .expect_err("a nonexistent redemption must be rejected")
            .to_string();
        for approve in [true, false] {
            let foreign =
                ssr::decide_redemption_for(&pool, &a.admin, b.pending_redemption, approve)
                    .await
                    .expect_err("another tenant's redemption must be rejected")
                    .to_string();
            assert_eq!(
                foreign, missing,
                "a foreign redemption must look exactly like a nonexistent one"
            );
        }
        assert!(
            missing.contains("La solicitud de canje no existe."),
            "unexpected error: {missing}"
        );

        // B's row is unchanged: still pending, undecided.
        let after: (String, bool, i64, String) = sqlx::query_as(row_sql)
            .bind(b.pending_redemption)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(after, before);
        assert_eq!(
            after,
            (
                "pending".to_string(),
                true,
                10,
                "Canje B pendiente".to_string()
            )
        );

        // A's admin queue and history lists only hold A's rows.
        let queue: Vec<String> = ssr::pending_queue(&pool, DEMO_ORG_ID)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.description)
            .collect();
        assert_eq!(queue, vec!["Canje A".to_string()]);
        let b_queue = ssr::pending_queue(&pool, b.tenant_id).await.unwrap();
        assert_eq!(b_queue.len(), 1);
        assert_eq!(b_queue[0].id, b.pending_redemption);
        let foreign_history = ssr::list_own_redemptions(&pool, DEMO_ORG_ID, b.employee_id)
            .await
            .unwrap();
        assert!(
            foreign_history.is_empty(),
            "A must not read B's redemption history"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn balance_ignores_another_tenants_recognitions_and_redemptions(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let a = create_org_a(&pool).await;

        // Beto (A): 25 received, 10 pending.
        let beto = ssr::redemptions_balance(&pool, DEMO_ORG_ID, a.beto_id)
            .await
            .unwrap();
        assert_eq!(points(&beto), (25, 25, 10));

        // B's employee has no balance as seen from A…
        let foreign = ssr::redemptions_balance(&pool, DEMO_ORG_ID, b.employee_id)
            .await
            .unwrap();
        assert_eq!(
            points(&foreign),
            (0, 0, 0),
            "A must not read B's point balances"
        );
        // …while B sees its own.
        let bruno = ssr::redemptions_balance(&pool, b.tenant_id, b.employee_id)
            .await
            .unwrap();
        assert_eq!(points(&bruno), (50, 30, 10));

        // Rows tagged with B's tenant that point at A's legajo (the schema
        // has no composite FKs) never count toward A's balance or history.
        sqlx::query(
            "INSERT INTO recognitions \
                 (tenant_id, from_employee_id, to_employee_id, value_id, message, points) \
             VALUES ($1, $2, $3, $4, 'Fila cruzada', 50)",
        )
        .bind(b.tenant_id)
        .bind(b.admin_employee_id)
        .bind(a.beto_id)
        .bind(b.value_ids[0])
        .execute(&pool)
        .await
        .unwrap();
        for status in ["approved", "pending"] {
            sqlx::query(
                "INSERT INTO redemptions (tenant_id, employee_id, points, description, status) \
                 VALUES ($1, $2, 5, 'Canje cruzado', $3)",
            )
            .bind(b.tenant_id)
            .bind(a.beto_id)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
        }
        let beto = ssr::redemptions_balance(&pool, DEMO_ORG_ID, a.beto_id)
            .await
            .unwrap();
        assert_eq!(
            points(&beto),
            (25, 25, 10),
            "B's rows must not change A's balance"
        );
        let history: Vec<String> = ssr::list_own_redemptions(&pool, DEMO_ORG_ID, a.beto_id)
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.description)
            .collect();
        assert_eq!(history, vec!["Canje A".to_string()]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn values_catalog_excludes_another_tenants(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;

        let a_values = ssr::list_values(&pool, DEMO_ORG_ID).await.unwrap();
        let names: Vec<String> = a_values.iter().map(|v| v.name.clone()).collect();
        assert_eq!(
            names,
            vec![
                "Cercanía".to_string(),
                "Excelencia".to_string(),
                "Innovación".to_string(),
                "Trabajo en equipo".to_string(),
            ],
            "A's catalog must hold only A's values"
        );
        assert!(
            a_values.iter().all(|v| !b.value_ids.contains(&v.id)),
            "A's catalog must not include B's rows"
        );

        let b_values = ssr::list_values(&pool, b.tenant_id).await.unwrap();
        let b_ids: Vec<Uuid> = b_values.iter().map(|v| v.id).collect();
        assert_eq!(b_ids, b.value_ids, "B keeps its own catalog");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_redemption_is_resolved_once_even_under_a_race(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let admin = AuthUser {
            id: Uuid::new_v4(),
            tenant_id: DEMO_ORG_ID,
            email: "admin@nexo.dev".into(),
            role: Role::Admin,
            employee_id: None,
            employee_full_name: None,
        };
        let insert = || async {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO redemptions (tenant_id, employee_id, points, description) \
                 VALUES ($1, $2, 10, 'Gift card') RETURNING id",
            )
            .bind(DEMO_ORG_ID)
            .bind(ana)
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let row = |id: Uuid| {
            let pool = &pool;
            async move {
                sqlx::query_scalar::<_, String>(
                    "SELECT row_to_json(r)::text FROM redemptions r WHERE r.id = $1",
                )
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap()
            }
        };
        let err = |result: Result<(), leptos::prelude::ServerFnError>| {
            result.expect_err("must be refused").to_string()
        };

        // Sequential: a second decision is refused, the row untouched.
        let id = insert().await;
        ssr::decide_redemption_for(&pool, &admin, id, false)
            .await
            .unwrap();
        let resolved = row(id).await;
        let again = err(ssr::decide_redemption_for(&pool, &admin, id, true).await);
        assert!(
            again.contains("La solicitud de canje ya fue resuelta."),
            "{again}"
        );
        assert_eq!(row(id).await, resolved);

        // Concurrent: another decision lands between this one's read and
        // its write; this one is refused instead of overwriting it.
        let id = insert().await;
        let decide = ssr::decide_redemption_for(&pool, &admin, id, true);
        let raced = crate::leaves::tests::decide_racing_a_resolution(
            &pool,
            "redemptions",
            id,
            "rejected",
            decide,
        );
        let raced = err(raced.await);
        assert!(
            raced.contains("La solicitud de canje ya fue resuelta."),
            "{raced}"
        );
        let status = count(
            &pool,
            "SELECT COUNT(*) FROM redemptions WHERE status = 'rejected'",
        );
        assert_eq!(status.await, 2, "the racing resolution stands");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn concurrent_approvals_never_exceed_the_available_points(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let ana_user = linked_user(&pool, "ana@nexo.dev", ana, Role::Employee).await;
        let beto = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "beto@nexo.dev"),
        )
        .await
        .unwrap();
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev"),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;
        let value = value_id(&pool, "Excelencia").await;

        // Ana earned 50 points and asks for two 30-point prizes: each fits
        // the available balance (a pending request does not consume it),
        // both together do not.
        sqlx::query(
            "INSERT INTO recognitions \
                 (tenant_id, from_employee_id, to_employee_id, value_id, message, points) \
             VALUES ($1, $2, $3, $4, 'Gran soporte', 50)",
        )
        .bind(DEMO_ORG_ID)
        .bind(beto)
        .bind(ana)
        .bind(value)
        .execute(&pool)
        .await
        .unwrap();
        let first = ssr::request_redemption_for(&pool, &ana_user, 30, "Gift card")
            .await
            .unwrap();
        let second = ssr::request_redemption_for(&pool, &ana_user, 30, "Auriculares")
            .await
            .unwrap();

        // Both are approved at the same time, after reading the balance.
        let (a, b) = crate::leaves::tests::race_behind_row_locks(
            &pool,
            "redemptions",
            &[first, second],
            ssr::decide_redemption_for(&pool, &admin, first, true),
            ssr::decide_redemption_for(&pool, &admin, second, true),
        )
        .await;
        let text = |result: Result<(), leptos::prelude::ServerFnError>| match result {
            Ok(()) => "ok".to_string(),
            Err(e) => e.to_string(),
        };
        let insufficient = text(Err(leptos::prelude::ServerFnError::new(
            "Puntos insuficientes.",
        )));
        let mut outcomes = vec![text(a), text(b)];
        let mut expected = vec!["ok".to_string(), insufficient.clone()];
        outcomes.sort();
        expected.sort();
        assert_eq!(outcomes, expected, "exactly one approval lands");

        // The available points never go below zero; the loser stays
        // pending, and approving it again later is refused the same way.
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, ana)
            .await
            .unwrap();
        assert_eq!(points(&balance), (50, 20, 30));
        let loser: Uuid = sqlx::query_scalar("SELECT id FROM redemptions WHERE status = 'pending'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let again = text(ssr::decide_redemption_for(&pool, &admin, loser, true).await);
        assert_eq!(again, insufficient);
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, ana)
            .await
            .unwrap();
        assert_eq!(points(&balance), (50, 20, 30));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_recognition_is_never_left_without_its_wall_post(pool: sqlx::PgPool) {
        let ana = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "ana@nexo.dev"),
        )
        .await
        .unwrap();
        let ana_user = linked_user(&pool, "ana@nexo.dev", ana, Role::Employee).await;
        let beto = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "beto@nexo.dev"),
        )
        .await
        .unwrap();
        let value = value_id(&pool, "Excelencia").await;
        // The wall post insert fails.
        for sql in [
            "CREATE FUNCTION fail_post_insert() RETURNS trigger LANGUAGE plpgsql AS \
             $$ BEGIN RAISE EXCEPTION 'wall unavailable'; END $$",
            "CREATE TRIGGER fail_post_insert BEFORE INSERT ON posts \
             FOR EACH ROW EXECUTE FUNCTION fail_post_insert()",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }

        let failed = ssr::recognize(&pool, &ana_user, beto, value, "Gracias", 10).await;
        let message = failed.expect_err("the failed post fails it").to_string();
        assert!(message.contains("wall unavailable"), "{message}");
        // Neither half is written: no recognition, no post, no points.
        assert_eq!(count(&pool, "SELECT COUNT(*) FROM recognitions").await, 0);
        assert_eq!(count(&pool, "SELECT COUNT(*) FROM posts").await, 0);
        let balance = ssr::redemptions_balance(&pool, DEMO_ORG_ID, beto)
            .await
            .unwrap();
        assert_eq!(points(&balance), (0, 0, 0));
    }
}

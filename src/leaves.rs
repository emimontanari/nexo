//! Vacaciones y permisos: time-off requests with a vacation balance per
//! vacation period ([`policy`], [`carry`], [`balance`]), an approval
//! workflow with strict permission rules, and the approved
//! absences of a month in the caller's scope ([`team_absences`]). The
//! absences calendar of both Calendario tabs lives in
//! [`crate::vacaciones`].

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[cfg(all(test, feature = "ssr"))]
mod approval_tests;
#[cfg(feature = "ssr")]
pub mod balance;
#[cfg(all(test, feature = "ssr"))]
mod balance_tests;
pub mod blocked;
#[cfg(all(test, feature = "ssr"))]
mod blocked_tests;
pub mod carry;
#[cfg(all(test, feature = "ssr"))]
mod carry_tests;
#[cfg(feature = "ssr")]
pub mod clock;
#[cfg(all(test, feature = "ssr"))]
pub(crate) mod clock_tests;
pub mod exception;
#[cfg(all(test, feature = "ssr"))]
mod exception_tests;
pub mod holidays;
#[cfg(all(test, feature = "ssr"))]
mod holidays_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0014_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0019_tests;
pub mod offboarding;
#[cfg(all(test, feature = "ssr"))]
mod offboarding_tests;
pub mod offboarding_view;
#[cfg(all(test, feature = "ssr"))]
mod offboarding_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod opening_tests;
pub mod policy;
#[cfg(feature = "ssr")]
pub mod policy_store;
#[cfg(all(test, feature = "ssr"))]
mod policy_store_tests;
#[cfg(all(test, feature = "ssr"))]
mod policy_tests;
pub mod quota;
#[cfg(all(test, feature = "ssr"))]
mod quota_tests;
#[cfg(all(test, feature = "ssr"))]
mod request_rules_tests;
pub mod rules;
#[cfg(all(test, feature = "ssr"))]
mod versioning_tests;
pub mod warnings;
#[cfg(all(test, feature = "ssr"))]
mod warnings_tests;

/// A time-off type from the catalog (seeded by migration 0005).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct LeaveType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub deducts_balance: bool,
}

/// A leave request as shown in lists (own history, approval queue, month view).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct LeaveRequestView {
    pub id: Uuid,
    pub leave_type_code: String,
    pub leave_type_name: String,
    pub deducts_balance: bool,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub days: i64,
    pub reason: Option<String>,
    pub status: String,
    /// The day the request was made, in the company's zone.
    pub requested_on: NaiveDate,
    pub requester_id: Uuid,
    pub requester_name: String,
}

/// The refusal of an approval that does not fit the balance of its own
/// vacation period.
pub const NO_BALANCE: &str =
    "Saldo insuficiente: la solicitud supera los días disponibles del período.";

/// The refusal of an approval that fits its own period but would leave
/// `period`, a later one with approved vacations, short of days (S3).
pub fn no_balance_later(period: i32) -> String {
    format!(
        "Saldo insuficiente: aprobar esta solicitud deja sin días al período {period}, \
         que ya tiene vacaciones aprobadas."
    )
}

/// The vacation balance of one employee for one vacation period (S1–S3
/// of `odd/tasks/vacaciones-periodo-lct.md`, rules in [`policy`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveSummary {
    /// The period P: from its start (Oct 1 of P by law) to `period_end`.
    pub period: i32,
    pub period_end: NaiveDate,
    /// Days for P by seniority, the proportional rule or RR.HH.'s row.
    pub base_days: i64,
    /// Unused days of earlier periods added to P, as the policy's
    /// carry-over rule allows ([`policy::CarryOver`]).
    pub carried_days: i64,
    /// `base_days + carried_days`.
    pub total_days: i64,
    /// Approved deducting days charged to P.
    pub used_days: i64,
    /// Pending deducting days charged to P (not subtracted).
    pub pending_days: i64,
    /// `total_days - used_days`.
    pub remaining_days: i64,
    /// The part of `remaining_days` still carried from earlier periods
    /// (carry-over is consumed first, oldest first).
    pub carried_left_days: i64,
    /// Some of `carried_left_days` come from before P-1 ("de períodos
    /// anteriores" rather than "del período anterior").
    pub carried_older: bool,
}

/// Form input for a new request (all strings; validated server-side).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LeaveRequestInput {
    pub leave_type_code: String,
    pub start_date: String,
    pub end_date: String,
    pub reason: Option<String>,
}

/// The time-off type catalog, for the request form's `<select>`.
#[server]
pub async fn leave_types() -> Result<Vec<LeaveType>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    db::list_types(&pool, user.tenant_id).await
}

/// The signed-in employee's balance for the vacation period in force.
#[server]
pub async fn my_leave_summary() -> Result<LeaveSummary, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = db::linked_employee_id(&user)?;
    let period = db::current_period(&pool, user.tenant_id).await?;
    db::summary(&pool, user.tenant_id, employee_id, period).await
}

/// The signed-in employee's own requests, newest first.
#[server]
pub async fn my_leave_requests() -> Result<Vec<LeaveRequestView>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = db::linked_employee_id(&user)?;
    db::list_own(&pool, user.tenant_id, employee_id).await
}

/// Creates a PENDING request for the signed-in employee.
#[server]
pub async fn create_leave_request(input: LeaveRequestInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = db::linked_employee_id(&user)?;
    db::create(&pool, user.tenant_id, employee_id, &input).await
}

/// The pending queue: every pending request for admins, only the caller's
/// reports for leaders. Employees are rejected by the role guard.
#[server]
pub async fn pending_approvals() -> Result<Vec<LeaveRequestView>, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;
    use crate::leaves::ssr as db;

    let user = require_any_role(&[Role::Leader]).await?;
    let pool = pool().await?;
    db::pending_queue(&pool, &user).await
}

/// Approves or rejects a request. Only an admin or the Leader who manages
/// the requester may decide, and never the requester themselves.
#[server]
pub async fn decide_leave(id: String, approve: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;
    use crate::leaves::ssr as db;

    let user = require_any_role(&[Role::Leader]).await?;
    let pool = pool().await?;
    let Some(id) = Uuid::parse_str(id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let approve = match approve.trim() {
        "true" => true,
        "false" => false,
        _ => return Err(ServerFnError::new("Decisión inválida.")),
    };
    db::decide(&pool, &user, id, approve).await
}

/// Cancels the signed-in employee's own pending request. Nobody else may
/// cancel it (neither their leader nor an admin), and only while it is
/// still pending. Unknown and other-tenant ids get the same not-found
/// error as any other request lookup.
#[server]
pub async fn cancel_leave_request(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    db::cancel(&pool, &user, &id).await
}

/// Approved absences overlapping a month ("YYYY-MM"; empty = the current
/// month), plus the selectable month options. The wasm client has no
/// reliable clock, so the server hands the `<select>` its values.
#[server]
pub async fn team_absences(
    month: String,
) -> Result<(Vec<String>, Vec<LeaveRequestView>), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    db::team_absences_for(&pool, &user, &month).await
}

// ---------------------------------------------------------------------------
// Shared view helpers (pure date/format logic; safe on the client too)
// ---------------------------------------------------------------------------

/// The first day of a "YYYY-MM" month string, or `None` when malformed.
#[cfg(feature = "ssr")]
pub(crate) fn month_first_day(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{}-01", value.trim()), "%Y-%m-%d").ok()
}

/// The last day of the month containing `first`.
pub(crate) fn month_last_day(first: NaiveDate) -> Option<NaiveDate> {
    let (year, month) = (first.year(), first.month());
    let next_first = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)?
    };
    next_first.pred_opt()
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::month_first_day;
    use super::month_last_day;
    use super::{LeaveRequestInput, LeaveRequestView, LeaveSummary, LeaveType};
    use crate::auth::{AuthUser, Role};
    use chrono::{Datelike, NaiveDate};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    /// The shared request SELECT: a request joined with its type and requester.
    /// Days are calendar days, both ends inclusive. Type and requester must
    /// share the request's tenant (no composite FK enforces it); callers add
    /// `WHERE lr.tenant_id = $1` and bind the company's zone
    /// ([`super::clock::time_zone`]) as parameter `zone` (e.g. `"$3"`), so
    /// `requested_on` is the day in that zone (S3).
    fn request_select(zone: &str) -> String {
        format!(
            "SELECT lr.id, lt.code AS leave_type_code, lt.name AS leave_type_name, \
                    lt.deducts_balance, lr.start_date, lr.end_date, \
                    (lr.end_date - lr.start_date + 1)::bigint AS days, \
                    lr.reason, lr.status, \
                    (lr.created_at AT TIME ZONE {zone})::date AS requested_on, \
                    e.id AS requester_id, \
                    (e.first_name || ' ' || e.last_name) AS requester_name \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id"
        )
    }

    /// The single error for an unknown request id; another tenant's id gets
    /// exactly this one too.
    const REQUEST_NOT_FOUND: &str = "La solicitud no existe.";

    /// The error for deciding a request that is no longer pending.
    const REQUEST_ALREADY_DECIDED: &str = "La solicitud ya fue resuelta.";

    /// The error for cancelling a request that is not the caller's own or
    /// is no longer pending.
    const CANNOT_CANCEL: &str = "No podés cancelar esta solicitud.";

    /// The single error for a requester without a legajo in the tenant.
    const NO_LINKED_EMPLOYEE: &str = "Tu usuario no tiene un legajo asociado.";

    /// Calendar days between two dates, inclusive of both ends.
    pub fn days_between(start: NaiveDate, end: NaiveDate) -> i64 {
        (end - start).num_days() + 1
    }

    /// The vacation period in force today, in the company's zone, under
    /// `tenant_id`'s policy ([`super::clock::current_period_at`]).
    pub async fn current_period(pool: &PgPool, tenant_id: Uuid) -> Result<i32, ServerFnError> {
        super::clock::current_period_at(pool, tenant_id, chrono::Utc::now()).await
    }

    /// Whether `approver` holds authority over a request of someone whose
    /// manager is `requester_manager` (the request must already be read
    /// within the approver's tenant): an admin, or a Leader linked to a
    /// legajo that is that manager. A user without a legajo never leads
    /// anyone, and an Employee who appears as someone's manager decides
    /// nothing (S1 of `odd/tasks/gestion-aprobaciones-fixes.md`).
    pub fn has_decision_authority(approver: &AuthUser, requester_manager: Option<Uuid>) -> bool {
        match approver.role {
            Role::Admin => true,
            Role::Leader => approver
                .employee_id
                .is_some_and(|me| Some(me) == requester_manager),
            Role::Employee => false,
        }
    }

    /// Whether `approver` may approve or reject the request now: it is
    /// pending, it is not their own and they hold authority over it. The
    /// list and detail payloads use it, so they match [`decide`].
    pub fn can_decide(
        approver: &AuthUser,
        requester_id: Uuid,
        requester_manager: Option<Uuid>,
        status: &str,
    ) -> bool {
        status == "pending"
            && approver.employee_id != Some(requester_id)
            && has_decision_authority(approver, requester_manager)
    }

    /// The employee id linked to `user`; time off requires a legajo.
    pub fn linked_employee_id(user: &AuthUser) -> Result<Uuid, ServerFnError> {
        user.employee_id
            .ok_or_else(|| ServerFnError::new(NO_LINKED_EMPLOYEE))
    }

    /// The tenant's time-off types that can be requested (archived ones
    /// are left out, S3 of `odd/tasks/tipos-licencia.md`), ordered by name.
    pub async fn list_types(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<LeaveType>, ServerFnError> {
        let rows = sqlx::query_as::<_, LeaveType>(
            "SELECT id, code, name, deducts_balance FROM leave_types \
             WHERE tenant_id = $1 AND archived_at IS NULL ORDER BY name",
        )
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Serializes every balance-consuming write of one employee's `ledger`
    /// (e.g. `"leave"`, `"points"`) in `tenant_id` until the caller's
    /// transaction ends: concurrent approvals or requests queue here, so
    /// each one re-reads the balance after the previous one committed.
    /// A transaction-scoped advisory lock, not a row lock on `employees`,
    /// so legajo edits and FK checks of new rows are never blocked.
    pub async fn lock_balance(
        conn: &mut PgConnection,
        ledger: &str,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<(), ServerFnError> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("balance:{ledger}:{tenant_id}:{employee_id}"))
            .execute(conn)
            .await?;
        Ok(())
    }

    /// The employee's balance for vacation period `period`, counting only
    /// the tenant's rows ([`super::balance::period_summary`]).
    pub async fn summary(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        period: i32,
    ) -> Result<LeaveSummary, ServerFnError> {
        let mut conn = pool.acquire().await?;
        super::balance::period_summary(&mut conn, tenant_id, employee_id, period).await
    }

    /// Validates input and inserts a PENDING request into `tenant_id`; the
    /// requester must be an employee of that tenant (another tenant's id gets
    /// the same error as a nonexistent one) and the leave type is looked up
    /// in that tenant's catalog, and must not be archived. A deducting
    /// request that breaks a blocking rule is refused ([`blocked_refusal`]).
    /// Returns its id.
    pub async fn create(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
    ) -> Result<Uuid, ServerFnError> {
        create_with(pool, tenant_id, employee_id, input, None).await
    }

    /// [`create`], with RR.HH.'s exception (S9 of
    /// `odd/tasks/politicas-empresa.md`): with a `grant` (only an admin for
    /// someone else, [`super::exception::grant_for`]), a request that
    /// breaks a blocking rule is created anyway when its reason is valid,
    /// keeping who, when and why (the author must be a user of
    /// `tenant_id`); without one it is refused as always. A request
    /// nothing blocks ignores the grant.
    pub async fn create_with(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
        grant: Option<&super::exception::ExceptionGrant>,
    ) -> Result<Uuid, ServerFnError> {
        if crate::employees::ssr::get_in_tenant(pool, tenant_id, employee_id)
            .await?
            .is_none()
        {
            return Err(ServerFnError::new(NO_LINKED_EMPLOYEE));
        }
        let code = input.leave_type_code.trim();
        if code.is_empty() {
            return Err(ServerFnError::new("Elegí un tipo de permiso."));
        }
        let Some((leave_type_id, archived, deducts)): Option<(Uuid, bool, bool)> = sqlx::query_as(
            "SELECT id, archived_at IS NOT NULL, deducts_balance FROM leave_types \
             WHERE tenant_id = $1 AND code = $2",
        )
        .bind(tenant_id)
        .bind(code)
        .fetch_optional(pool)
        .await?
        else {
            return Err(ServerFnError::new("Ese tipo de permiso no existe."));
        };
        // An archived type is no longer offered: no new requests for it.
        if archived {
            return Err(ServerFnError::new(
                crate::vacaciones::admin::types::ARCHIVED_TYPE,
            ));
        }

        let start = NaiveDate::parse_from_str(input.start_date.trim(), "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de inicio debe ser AAAA-MM-DD."))?;
        let end = NaiveDate::parse_from_str(input.end_date.trim(), "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de fin debe ser AAAA-MM-DD."))?;
        if end < start {
            return Err(ServerFnError::new(
                "La fecha de fin no puede ser anterior a la de inicio.",
            ));
        }
        let refusal = if deducts {
            blocked_refusal(pool, tenant_id, start, end).await?
        } else {
            None
        };
        // S9: what blocks it yields only to a granted, valid reason.
        let exception = match (refusal, grant) {
            (None, _) => None,
            (Some(message), None) => return Err(ServerFnError::new(message)),
            (Some(_), Some(grant)) => Some((
                super::exception::exception_reason(&grant.reason).map_err(ServerFnError::new)?,
                grant.by,
            )),
        };
        let (exception_reason, exception_by) = exception.unzip();
        // The author is always a user of the request's company. The
        // foreign key of migration 0019 only refuses an unknown id, not
        // another company's; the grant carries the caller's own user, so
        // this never fails from a session, but the trail is never written
        // with someone else's.
        if let Some(by) = exception_by {
            let ours: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND tenant_id = $2)",
            )
            .bind(by)
            .bind(tenant_id)
            .fetch_one(pool)
            .await?;
            if !ours {
                return Err(ServerFnError::new(super::exception::EXCEPTION_DENIED));
            }
        }

        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, reason, \
                  exception_reason, exception_by, exception_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, \
                     CASE WHEN $7::text IS NULL THEN NULL ELSE now() END) \
             RETURNING id",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(start)
        .bind(end)
        .bind(normalize_optional(&input.reason))
        .bind(exception_reason)
        .bind(exception_by)
        .fetch_one(pool)
        .await?;
        Ok(id)
    }

    /// The refusal of a request of a deducting type that breaks a rule the
    /// company set to "impide pedir" (S3 of `odd/tasks/politicas-empresa.md`)
    /// or falls on blocked dates at that level (S7),
    /// naming every one ([`super::warnings::blocked_message`]); asked today
    /// in the company's zone, as the approver's detail counts the notice.
    /// `None` when nothing blocks it.
    async fn blocked_refusal(
        pool: &PgPool,
        tenant_id: Uuid,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Option<String>, ServerFnError> {
        let mut conn = pool.acquire().await?;
        let advice = super::policy_store::request_rules(&mut conn, tenant_id)
            .await?
            .advice();
        let today = super::clock::today_in(&mut conn, tenant_id).await?;
        // S7: the blocked dates at "impide pedir" refuse it with the rules.
        let blocked =
            super::blocked::ssr::blocked_ranges(&mut conn, tenant_id, Some(start), Some(end))
                .await?;
        let found = super::warnings::request_warnings(&advice, &blocked, start, end, today, true);
        Ok(super::warnings::blocked_message(
            &super::warnings::blocking(&advice, &found),
        ))
    }

    /// Decides a request under the approval rules: the requester can never
    /// decide their own request (even as admin), and anyone else must hold
    /// [`has_decision_authority`]. Approvals of deducting types also
    /// check the balance of the vacation period of their start date. Only requests of the approver's tenant are
    /// visible: another tenant's id behaves exactly like a nonexistent one.
    /// Only a pending request can be decided, once: the write is conditional
    /// on it still being pending, so of two concurrent decisions exactly one
    /// lands and the other gets the "already decided" error. Approvals that
    /// consume balance are serialized per employee ([`lock_balance`]) and
    /// re-check the balance after their write, in the same transaction, so
    /// concurrent approvals of different requests never exceed it. The status is
    /// checked only after authorization, so a caller without authority gets
    /// the same permission error for a pending and a resolved request.
    pub async fn decide(
        pool: &PgPool,
        approver: &AuthUser,
        id: Uuid,
        approve: bool,
    ) -> Result<(), ServerFnError> {
        let tenant_id = approver.tenant_id;
        type Row = (NaiveDate, NaiveDate, bool, Uuid, Option<Uuid>, String);
        let row: Option<Row> = sqlx::query_as(
            "SELECT lr.start_date, lr.end_date, lt.deducts_balance, \
                    e.id, e.manager_id, lr.status \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             WHERE lr.id = $1 AND lr.tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(pool)
        .await?;
        let Some((start, end, deducts, requester_id, requester_manager, status)) = row else {
            return Err(ServerFnError::new(REQUEST_NOT_FOUND));
        };

        // Self-decisions are blocked before any role check: even an admin
        // cannot resolve their own request.
        if approver.employee_id == Some(requester_id) {
            return Err(ServerFnError::new("No podés resolver tu propia solicitud."));
        }

        // Admins decide anything; otherwise only a Leader who is the
        // requester's manager (another team's leader, an unlinked user and
        // an Employee listed as manager are denied here).
        if !has_decision_authority(approver, requester_manager) {
            return Err(ServerFnError::new("No tenés permisos para esta acción."));
        }

        // Only after authorization: the status of a request is not revealed
        // to a caller who may not decide it.
        if status != "pending" {
            return Err(ServerFnError::new(REQUEST_ALREADY_DECIDED));
        }

        // An approval of a deducting type consumes balance: wait for any
        // other one of the same employee to finish first.
        let consumes = approve && deducts;
        let mut tx = pool.begin().await?;
        if consumes {
            lock_balance(&mut tx, "leave", tenant_id, requester_id).await?;
        }

        // Conditional on still pending: a decision that landed since the
        // read above wins, and this one writes nothing.
        let decided = sqlx::query(
            "UPDATE leave_requests \
             SET status = $1, approver_id = $2, decided_at = now() \
             WHERE id = $3 AND tenant_id = $4 AND status = 'pending'",
        )
        .bind(if approve { "approved" } else { "rejected" })
        .bind(approver.id)
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
        if decided.rows_affected() == 0 {
            return Err(ServerFnError::new(REQUEST_ALREADY_DECIDED));
        }

        // The approved days of the request's period (now including it)
        // must fit its days, carry-over included, and no later period with
        // approved days may end up short, or shorter than it already was,
        // because it carries less now; otherwise the transaction rolls
        // back and the request stays pending.
        if consumes {
            // Periods start on the law's day for every company.
            let period = super::policy::LeavePolicy::default().period_of(start);
            let days = days_between(start, end);
            let short =
                super::balance::overdrawn_period(&mut tx, tenant_id, requester_id, period, days)
                    .await?;
            if let Some(short) = short {
                tx.rollback().await?;
                return Err(ServerFnError::new(if short == period {
                    super::NO_BALANCE.to_owned()
                } else {
                    super::no_balance_later(short)
                }));
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// Cancels request `raw_id` for the person who asked for it, while it is
    /// still pending. Only the requester may cancel: neither their leader
    /// nor an admin can, so a decision and a cancel never compete for an
    /// approval. The status check comes after authorization, and the write
    /// is conditional on the request still being pending, so a decision
    /// that lands first wins and this one writes nothing. No balance lock:
    /// a pending request never consumed balance. The canceller and the
    /// moment are stored in their own columns (`cancelled_by`,
    /// `cancelled_at`, S8 of `odd/tasks/vacaciones-periodo-lct.md`), never
    /// in the approval's.
    pub async fn cancel(pool: &PgPool, user: &AuthUser, raw_id: &str) -> Result<(), ServerFnError> {
        let not_found = || ServerFnError::new(REQUEST_NOT_FOUND);
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| not_found())?;
        // Another tenant's id behaves exactly like a nonexistent one.
        let row: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT lr.employee_id, lr.status FROM leave_requests lr \
             WHERE lr.id = $1 AND lr.tenant_id = $2",
        )
        .bind(id)
        .bind(user.tenant_id)
        .fetch_optional(pool)
        .await?;
        let Some((requester_id, status)) = row else {
            return Err(not_found());
        };

        // Only the person who asked, and only while nothing resolved it.
        if user.employee_id != Some(requester_id) || status != "pending" {
            return Err(ServerFnError::new(CANNOT_CANCEL));
        }

        // Conditional on still pending: a decision that landed since the
        // read above wins, and this one writes nothing.
        let cancelled = sqlx::query(
            "UPDATE leave_requests \
             SET status = 'cancelled', cancelled_by = $1, cancelled_at = now() \
             WHERE id = $2 AND tenant_id = $3 AND employee_id = $4 AND status = 'pending'",
        )
        .bind(user.id)
        .bind(id)
        .bind(user.tenant_id)
        .bind(requester_id)
        .execute(pool)
        .await?;
        if cancelled.rows_affected() == 0 {
            return Err(ServerFnError::new(CANNOT_CANCEL));
        }
        Ok(())
    }

    /// The employee's own requests in the tenant, newest first.
    pub async fn list_own(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        let zone = super::clock::time_zone(pool, tenant_id).await?;
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{} WHERE lr.tenant_id = $1 AND lr.employee_id = $2 \
             ORDER BY lr.created_at DESC",
            request_select("$3")
        ))
        .bind(tenant_id)
        .bind(employee_id)
        .bind(&zone)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The approval queue within the caller's tenant: every pending request
    /// for admins, the caller's reports for anyone else (the server fn
    /// role-guards callers).
    pub async fn pending_queue(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        scoped_requests(pool, user, true).await
    }

    /// Every request (any status) the caller manages, newest first, under
    /// the same scope as [`pending_queue`]: the whole tenant for admins,
    /// the caller's direct reports for anyone else.
    pub async fn team_requests(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        scoped_requests(pool, user, false).await
    }

    async fn scoped_requests(
        pool: &PgPool,
        user: &AuthUser,
        pending_only: bool,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        let status = if pending_only {
            " AND lr.status = 'pending'"
        } else {
            ""
        };
        let zone = super::clock::time_zone(pool, user.tenant_id).await?;
        if user.role == Role::Admin {
            let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
                "{} WHERE lr.tenant_id = $1{status} \
                 ORDER BY lr.created_at DESC",
                request_select("$2")
            ))
            .bind(user.tenant_id)
            .bind(&zone)
            .fetch_all(pool)
            .await?;
            return Ok(rows);
        }
        // Non-admins only see their own reports; unlinked callers see nothing.
        let Some(manager_id) = user.employee_id else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{} WHERE lr.tenant_id = $1{status} AND e.manager_id = $2 \
             ORDER BY lr.created_at DESC",
            request_select("$3")
        ))
        .bind(user.tenant_id)
        .bind(manager_id)
        .bind(&zone)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Approved absences overlapping the shown month, plus the selectable
    /// month options, within the caller's tenant. Scope: admins see everyone,
    /// leaders their reports, employees themselves.
    pub async fn team_absences_for(
        pool: &PgPool,
        user: &AuthUser,
        month: &str,
    ) -> Result<(Vec<String>, Vec<LeaveRequestView>), ServerFnError> {
        // Today in the company's zone (S2).
        let now = super::clock::today(pool, user.tenant_id).await?;
        // The select's options: the current month plus the two before it.
        let months: Vec<String> = (0..3)
            .filter_map(|back| {
                now.checked_sub_months(chrono::Months::new(back))
                    .map(|date| date.format("%Y-%m").to_string())
            })
            .collect();

        // An empty or malformed month falls back to the current month.
        let first = month_first_day(month).unwrap_or(first_day_of_month(now));
        let last = month_last_day(first).unwrap_or(first);

        // Role scope: admins see everyone, leaders their reports, employees
        // themselves. Unlinked non-admins have nothing to show.
        let scope_sql = match user.role {
            Role::Admin => "",
            Role::Leader => " AND e.manager_id = $5",
            Role::Employee => " AND lr.employee_id = $5",
        };
        let sql = format!(
            "{} \
             WHERE lr.tenant_id = $3 AND lr.status = 'approved' \
               AND lr.start_date <= $2 AND lr.end_date >= $1{scope_sql} \
             ORDER BY lr.start_date, e.last_name, e.first_name",
            request_select("$4")
        );
        let zone = super::clock::time_zone(pool, user.tenant_id).await?;
        let mut query = sqlx::query_as::<_, LeaveRequestView>(&sql)
            .bind(first)
            .bind(last)
            .bind(user.tenant_id)
            .bind(zone);
        if user.role != Role::Admin {
            let Some(linked) = user.employee_id else {
                return Ok((months, Vec::new()));
            };
            query = query.bind(linked);
        }
        let rows = query.fetch_all(pool).await?;
        Ok((months, rows))
    }

    /// The first day of `date`'s month.
    fn first_day_of_month(date: NaiveDate) -> NaiveDate {
        NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date)
    }

    /// Trims an optional field; empty strings become `None`.
    fn normalize_optional(value: &Option<String>) -> Option<String> {
        value
            .as_deref()
            .map(str::trim)
            .filter(|trimmed| !trimmed.is_empty())
            .map(str::to_string)
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// "Mis vacaciones" lives in [`crate::vacaciones`]; this path keeps the
/// route of `crate::app` working.
pub use crate::vacaciones::VacacionesPage;

/// "Gestión" (`/panel/aprobaciones`) lives in [`crate::vacaciones`]; this
/// path keeps the route of `crate::app` working.
pub use crate::vacaciones::AprobacionesPage;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
pub(crate) mod tests {
    use super::{ssr, LeaveRequestInput};
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr as legajo;
    use crate::employees::EmployeeInput;
    use crate::tenant::DEMO_ORG_ID;
    use chrono::{Days, NaiveDate};
    use uuid::Uuid;

    /// A minimal employee form input with an optional manager line.
    fn employee_input(
        first: &str,
        last: &str,
        email: &str,
        manager: Option<Uuid>,
    ) -> EmployeeInput {
        EmployeeInput {
            first_name: first.into(),
            last_name: last.into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: None,
            manager_id: manager.map(|id| id.to_string()),
            location: None,
            phone: None,
            // Mar 1 of the current period's year: 14 days in it and nothing
            // earlier to carry, whatever today is.
            hire_date: format!("{}-03-01", period()),
            birth_date: None,
        }
    }

    /// A form input for a leave request between two dates.
    fn leave_input(code: &str, start: NaiveDate, end: NaiveDate) -> LeaveRequestInput {
        LeaveRequestInput {
            leave_type_code: code.into(),
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: end.format("%Y-%m-%d").to_string(),
            reason: Some("Viaje familiar".into()),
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
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            tenant_id: DEMO_ORG_ID,
            email: email.to_string(),
            role,
            employee_id: Some(employee_id),
            employee_full_name: None,
        }
    }

    /// Today in the demo company's zone (S2 of
    /// `odd/tasks/zona-horaria-empresa.md`).
    fn today() -> NaiveDate {
        super::clock_tests::demo_today()
    }

    /// The vacation period in force today, and the one of `date`.
    fn period() -> i32 {
        super::policy::LeavePolicy::default().current_period(today())
    }

    fn period_of(date: NaiveDate) -> i32 {
        super::policy::LeavePolicy::default().period_of(date)
    }

    /// A day of the vacation period in force: October to December of its
    /// year, January to September of the next one.
    fn pday(month: u32, day: u32) -> NaiveDate {
        let year = if month >= 10 { period() } else { period() + 1 };
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn balance_deducts_approved_vacations(pool: sqlx::PgPool) {
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let manager_user = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;

        // A 3-day vacation starting today.
        let start = today();
        let end = start.checked_add_days(Days::new(2)).unwrap();
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            report,
            &leave_input("vacaciones", start, end),
        )
        .await
        .unwrap();

        ssr::decide(&pool, &manager_user, id, true).await.unwrap();

        // 14 days in the first period (S2 of
        // `odd/tasks/vacaciones-periodo-lct.md`): 14 - 3 = 11.
        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, period_of(start))
            .await
            .unwrap();
        assert_eq!(summary.total_days, 14, "entitlement by seniority");
        assert_eq!(summary.used_days, 3);
        assert_eq!(summary.remaining_days, 11);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rejects_invalid_date_range(pool: sqlx::PgPool) {
        let employee = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();

        // The end precedes the start: rejected at create.
        let start = today();
        let end = start.pred_opt().unwrap();
        assert!(ssr::create(
            &pool,
            DEMO_ORG_ID,
            employee,
            &leave_input("vacaciones", start, end)
        )
        .await
        .is_err());

        let requests: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(requests, 0, "a rejected range must not create a row");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn self_approval_blocked(pool: sqlx::PgPool) {
        let requester = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        // The requester holds the admin role: role alone must not unlock
        // deciding one's own request.
        let requester_admin = linked_user(&pool, "ana@nexo.dev", requester, Role::Admin).await;

        let start = today();
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            requester,
            &leave_input("vacaciones", start, start),
        )
        .await
        .unwrap();

        let decision = ssr::decide(&pool, &requester_admin, id, true).await;
        assert!(
            decision.is_err(),
            "even an admin cannot resolve their own request"
        );

        let (status,): (String,) =
            sqlx::query_as("SELECT status FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(status, "pending");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn foreign_leader_denied_but_own_manager_approves(pool: sqlx::PgPool) {
        let own_manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(own_manager)),
        )
        .await
        .unwrap();
        let foreign_manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "soto@nexo.dev", None),
        )
        .await
        .unwrap();

        let own = linked_user(&pool, "fuentes@nexo.dev", own_manager, Role::Leader).await;
        let foreign = linked_user(&pool, "soto@nexo.dev", foreign_manager, Role::Leader).await;

        let start = today();
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            report,
            &leave_input("vacaciones", start, start),
        )
        .await
        .unwrap();

        // A leader outside the requester's reporting line is denied…
        let denied = ssr::decide(&pool, &foreign, id, true).await;
        assert!(denied.is_err(), "a foreign leader must be denied");

        // …and the requester's own manager approves.
        ssr::decide(&pool, &own, id, true).await.unwrap();

        let (status, approver): (String, Option<Uuid>) =
            sqlx::query_as("SELECT status, approver_id FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(status, "approved");
        assert_eq!(approver, Some(own.id));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn insufficient_balance_rejected(pool: sqlx::PgPool) {
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let manager_user = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;

        // 12 vacation days of the period in force already approved, against
        // its 14.
        let (vacation_type,): (Uuid,) = sqlx::query_as(
            "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             VALUES ($1, $2, $3, $4, $5, 'approved')",
        )
        .bind(DEMO_ORG_ID)
        .bind(report)
        .bind(vacation_type)
        .bind(pday(10, 2))
        .bind(pday(10, 13))
        .execute(&pool)
        .await
        .unwrap();

        // Approving 3 more days would exceed the entitlement.
        let start = today();
        let end = start.checked_add_days(Days::new(2)).unwrap();
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            report,
            &leave_input("vacaciones", start, end),
        )
        .await
        .unwrap();

        let decision = ssr::decide(&pool, &manager_user, id, true).await;
        let message = decision
            .expect_err("approving past the entitlement must fail")
            .to_string();
        assert!(
            message.contains("Saldo insuficiente"),
            "unexpected error: {message}"
        );

        // The request stays pending.
        let (status,): (String,) =
            sqlx::query_as("SELECT status FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(status, "pending", "an unaffordable request stays pending");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn non_deducting_types_do_not_consume(pool: sqlx::PgPool) {
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let manager_user = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;

        let start = today();
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            report,
            &leave_input("permiso", start, start),
        )
        .await
        .unwrap();
        ssr::decide(&pool, &manager_user, id, true).await.unwrap();

        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, period_of(start))
            .await
            .unwrap();
        assert_eq!(
            summary.used_days, 0,
            "non-deducting types must not consume balance"
        );
        assert_eq!(summary.remaining_days, summary.total_days);
    }

    // -----------------------------------------------------------------------
    // Tenant isolation (org A = the demo organization, org B = a second one)
    // -----------------------------------------------------------------------

    /// A second tenant with its own leave catalog and one employee. B's
    /// employee may point at an A manager: no composite FK prevents such a
    /// cross-tenant link, so the queries must not rely on it.
    struct OrgB {
        tenant_id: Uuid,
        employee_id: Uuid,
        vacation_type_id: Uuid,
        sabbatical_type_id: Uuid,
    }

    async fn create_org_b(pool: &sqlx::PgPool, manager_id: Option<Uuid>) -> OrgB {
        let (tenant_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        // Migrations seed only the demo org's catalog: B gets its own, with a
        // shared code (`vacaciones`) and one A lacks (`sabatico`).
        let (vacation_type_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
             VALUES ($1, 'vacaciones', 'Vacaciones B', TRUE) RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let (sabbatical_type_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
             VALUES ($1, 'sabatico', 'Sabático B', TRUE) RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let (employee_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, manager_id, hire_date) \
             VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.dev', 'Vendedor', $2, '2023-01-02') \
             RETURNING id",
        )
        .bind(tenant_id)
        .bind(manager_id)
        .fetch_one(pool)
        .await
        .unwrap();
        OrgB {
            tenant_id,
            employee_id,
            vacation_type_id,
            sabbatical_type_id,
        }
    }

    /// Inserts a request row directly (any tenant, any status).
    async fn insert_request(
        pool: &sqlx::PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        leave_type_id: Uuid,
        (start, end): (NaiveDate, NaiveDate),
        status: &str,
    ) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(start)
        .bind(end)
        .bind(status)
        .fetch_one(pool)
        .await
        .unwrap();
        id
    }

    /// The demo org's `vacaciones` type id.
    async fn demo_vacation_type(pool: &sqlx::PgPool) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(pool)
        .await
        .unwrap();
        id
    }

    /// The full stored request row as JSON text, to prove it is unchanged.
    async fn request_snapshot(pool: &sqlx::PgPool, id: Uuid) -> String {
        let (json,): (String,) =
            sqlx::query_as("SELECT row_to_json(lr)::text FROM leave_requests lr WHERE lr.id = $1")
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap();
        json
    }

    async fn request_count(pool: &sqlx::PgPool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// `"ok"` or the error text, so a wrong success fails with a readable diff.
    fn outcome<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
        match result {
            Ok(_) => "ok".into(),
            Err(e) => e.to_string(),
        }
    }

    fn ids(rows: &[super::LeaveRequestView]) -> Vec<Uuid> {
        rows.iter().map(|r| r.id).collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn approver_queue_and_views_never_list_other_tenant_requests(pool: sqlx::PgPool) {
        let admin_emp = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Clara", "Admin", "clara@nexo.dev", None),
        )
        .await
        .unwrap();
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "admin-a@nexo.dev", admin_emp, Role::Admin).await;
        let leader = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;
        let employee = linked_user(&pool, "ana@nexo.dev", report, Role::Employee).await;
        // B's employee is (wrongly) linked to A's leader as manager.
        let b = create_org_b(&pool, Some(manager)).await;

        let day = (today(), today());
        let a_type = demo_vacation_type(&pool).await;
        let a_pending = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "pending").await;
        let a_approved = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "approved").await;
        for status in ["pending", "approved"] {
            // B's own request, and a B row pointing at A's employee.
            insert_request(
                &pool,
                b.tenant_id,
                b.employee_id,
                b.vacation_type_id,
                day,
                status,
            )
            .await;
            insert_request(&pool, b.tenant_id, report, b.vacation_type_id, day, status).await;
        }

        // Approval queue: admin (everything pending) and leader (reports).
        let queue = ssr::pending_queue(&pool, &admin).await.unwrap();
        assert_eq!(ids(&queue), vec![a_pending], "admin queue");
        let queue = ssr::pending_queue(&pool, &leader).await.unwrap();
        assert_eq!(ids(&queue), vec![a_pending], "leader queue");

        // Team month view, for every role scope.
        for user in [&admin, &leader, &employee] {
            let (_, rows) = ssr::team_absences_for(&pool, user, "").await.unwrap();
            assert_eq!(ids(&rows), vec![a_approved], "team view of {:?}", user.role);
        }

        // Own history.
        let mut own = ids(&ssr::list_own(&pool, DEMO_ORG_ID, report).await.unwrap());
        own.sort();
        let mut expected = vec![a_pending, a_approved];
        expected.sort();
        assert_eq!(own, expected, "own history");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deciding_other_tenant_request_behaves_like_nonexistent(pool: sqlx::PgPool) {
        let admin_emp = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Clara", "Admin", "clara@nexo.dev", None),
        )
        .await
        .unwrap();
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "admin-a@nexo.dev", admin_emp, Role::Admin).await;
        let leader = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;
        let b = create_org_b(&pool, Some(manager)).await;
        let b_request = insert_request(
            &pool,
            b.tenant_id,
            b.employee_id,
            b.vacation_type_id,
            (today(), today()),
            "pending",
        )
        .await;
        let before = request_snapshot(&pool, b_request).await;

        for actor in [&admin, &leader] {
            for approve in [true, false] {
                let foreign = outcome(ssr::decide(&pool, actor, b_request, approve).await);
                let missing = outcome(ssr::decide(&pool, actor, Uuid::new_v4(), approve).await);
                assert_eq!(foreign, missing, "{:?} approve={approve}", actor.role);
                assert!(
                    foreign.contains("La solicitud no existe."),
                    "unexpected outcome: {foreign}"
                );
                assert_eq!(request_snapshot(&pool, b_request).await, before);
            }
        }
        assert_eq!(request_count(&pool).await, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_with_other_tenant_type_or_employee_is_rejected(pool: sqlx::PgPool) {
        let a = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let b = create_org_b(&pool, None).await;
        let start = today();

        // B's type code, B's type id as code: same as a nonexistent code.
        let missing = outcome(
            ssr::create(
                &pool,
                DEMO_ORG_ID,
                a,
                &leave_input("inexistente", start, start),
            )
            .await,
        );
        assert!(
            missing.contains("Ese tipo de permiso no existe."),
            "unexpected outcome: {missing}"
        );
        for code in ["sabatico".to_string(), b.sabbatical_type_id.to_string()] {
            let foreign = outcome(
                ssr::create(&pool, DEMO_ORG_ID, a, &leave_input(&code, start, start)).await,
            );
            assert_eq!(foreign, missing, "code {code}");
        }

        // B's employee as requester: same as a nonexistent employee.
        let input = leave_input("vacaciones", start, start);
        let foreign = outcome(ssr::create(&pool, DEMO_ORG_ID, b.employee_id, &input).await);
        let missing = outcome(ssr::create(&pool, DEMO_ORG_ID, Uuid::new_v4(), &input).await);
        assert_eq!(foreign, missing);
        assert!(
            foreign.contains("Tu usuario no tiene un legajo asociado."),
            "unexpected outcome: {foreign}"
        );

        assert_eq!(request_count(&pool).await, 0, "no row inserted");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn balance_ignores_other_tenant_rows(pool: sqlx::PgPool) {
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let manager_user = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;
        let b = create_org_b(&pool, None).await;
        let in_force = period();
        let jan = |d| pday(1, d);

        // B rows pointing at A's employee: an approved and a pending
        // deducting request, and a 5-day entitlement override…
        insert_request(
            &pool,
            b.tenant_id,
            report,
            b.vacation_type_id,
            (jan(2), jan(11)),
            "approved",
        )
        .await;
        insert_request(
            &pool,
            b.tenant_id,
            report,
            b.vacation_type_id,
            (jan(12), jan(13)),
            "pending",
        )
        .await;
        sqlx::query(
            "INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) \
             VALUES ($1, $2, $3, 5)",
        )
        .bind(b.tenant_id)
        .bind(report)
        .bind(in_force)
        .execute(&pool)
        .await
        .unwrap();
        // …and an A row typed with B's deducting catalog entry.
        insert_request(
            &pool,
            DEMO_ORG_ID,
            report,
            b.sabbatical_type_id,
            (jan(20), jan(24)),
            "approved",
        )
        .await;

        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, in_force)
            .await
            .unwrap();
        assert_eq!(
            (
                summary.total_days,
                summary.used_days,
                summary.pending_days,
                summary.remaining_days
            ),
            (14, 0, 0, 14),
            "B's rows must not touch A's balance"
        );

        // The approval balance check uses the same tenant-scoped numbers:
        // 14 days fit A's 14 (B's override of 5 would reject them).
        let start = today();
        let end = start.checked_add_days(Days::new(13)).unwrap();
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            report,
            &leave_input("vacaciones", start, end),
        )
        .await
        .unwrap();
        ssr::decide(&pool, &manager_user, id, true).await.unwrap();
        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, period_of(start))
            .await
            .unwrap();
        assert_eq!((summary.used_days, summary.remaining_days), (14, 0));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn leave_types_list_excludes_other_tenant(pool: sqlx::PgPool) {
        let b = create_org_b(&pool, None).await;

        let types = ssr::list_types(&pool, DEMO_ORG_ID).await.unwrap();
        let mut codes: Vec<&str> = types.iter().map(|t| t.code.as_str()).collect();
        codes.sort();
        assert_eq!(codes, vec!["enfermedad", "permiso", "vacaciones"]);
        assert!(types
            .iter()
            .all(|t| t.id != b.vacation_type_id && t.id != b.sabbatical_type_id));

        // B sees exactly its own catalog.
        let mut b_ids: Vec<Uuid> = ssr::list_types(&pool, b.tenant_id)
            .await
            .unwrap()
            .iter()
            .map(|t| t.id)
            .collect();
        b_ids.sort();
        let mut expected = vec![b.vacation_type_id, b.sabbatical_type_id];
        expected.sort();
        assert_eq!(b_ids, expected);
    }

    /// Makes the check-then-act race of a decision deterministic: another
    /// transaction locks row `id` of `table`; `decide` runs (its read still
    /// sees the row pending, its UPDATE then waits on the lock); once it
    /// waits, the other transaction resolves the row to `status` and
    /// commits. Returns what `decide` returned.
    pub(crate) async fn decide_racing_a_resolution<T>(
        pool: &sqlx::PgPool,
        table: &str,
        id: Uuid,
        status: &str,
        decide: impl std::future::Future<Output = T>,
    ) -> T {
        let mut other = pool.begin().await.unwrap();
        sqlx::query(&format!("SELECT 1 FROM {table} WHERE id = $1 FOR UPDATE"))
            .bind(id)
            .execute(&mut *other)
            .await
            .unwrap();
        let resolve = async move {
            let started = std::time::Instant::now();
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
                     WHERE datname = current_database() AND wait_event_type = 'Lock')",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting {
                    break;
                }
                let waited = started.elapsed();
                assert!(
                    waited.as_secs() < 10,
                    "the decision never reached its write"
                );
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            sqlx::query(&format!(
                "UPDATE {table} SET status = $1, decided_at = now() WHERE id = $2"
            ))
            .bind(status)
            .bind(id)
            .execute(&mut *other)
            .await
            .unwrap();
            other.commit().await.unwrap();
        };
        let (decided, ()) = tokio::join!(decide, resolve);
        decided
    }

    /// Makes two writers race deterministically: another transaction locks
    /// rows `ids` of `table`; both writers run concurrently until two
    /// sessions wait on a lock (each has done its reads and is blocked on a
    /// write, or one waits for the other to finish); then the other
    /// transaction commits without changing anything. Returns both results.
    pub(crate) async fn race_behind_row_locks<A, B>(
        pool: &sqlx::PgPool,
        table: &str,
        ids: &[Uuid],
        first: A,
        second: B,
    ) -> (A::Output, B::Output)
    where
        A: std::future::Future,
        B: std::future::Future,
    {
        let mut other = pool.begin().await.unwrap();
        sqlx::query(&format!(
            "SELECT 1 FROM {table} WHERE id = ANY($1) FOR UPDATE"
        ))
        .bind(ids)
        .execute(&mut *other)
        .await
        .unwrap();
        let release = async move {
            let started = std::time::Instant::now();
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM pg_stat_activity \
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting >= 2 {
                    break;
                }
                assert!(
                    started.elapsed().as_secs() < 10,
                    "the racing writers never both reached a lock"
                );
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            other.commit().await.unwrap();
        };
        let (a, b, ()) = tokio::join!(first, second, release);
        (a, b)
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn concurrent_approvals_never_exceed_the_vacation_balance(pool: sqlx::PgPool) {
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let admin_emp = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Clara", "Admin", "clara@nexo.dev", None),
        )
        .await
        .unwrap();
        let leader = linked_user(&pool, "jefe@nexo.dev", manager, Role::Leader).await;
        let admin = linked_user(&pool, "admin-a@nexo.dev", admin_emp, Role::Admin).await;
        let in_force = period();
        let day = pday;
        let a_type = demo_vacation_type(&pool).await;

        // Two pending 10-day vacations: each fits the period's 14 days on
        // its own, both together do not.
        let january = (day(1, 2), day(1, 11));
        let february = (day(2, 2), day(2, 11));
        let first = insert_request(&pool, DEMO_ORG_ID, report, a_type, january, "pending").await;
        let second = insert_request(&pool, DEMO_ORG_ID, report, a_type, february, "pending").await;

        // Two approvers decide at the same time, both after reading the
        // balance with nothing approved yet.
        let (a, b) = race_behind_row_locks(
            &pool,
            "leave_requests",
            &[first, second],
            ssr::decide(&pool, &leader, first, true),
            ssr::decide(&pool, &admin, second, true),
        )
        .await;
        let mut outcomes = vec![outcome(a), outcome(b)];
        let mut expected = vec![
            "ok".to_string(),
            outcome::<()>(Err(leptos::prelude::ServerFnError::new(super::NO_BALANCE))),
        ];
        outcomes.sort();
        expected.sort();
        assert_eq!(outcomes, expected, "exactly one approval lands");

        // The balance never goes below zero and the loser stays pending.
        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, in_force)
            .await
            .unwrap();
        assert_eq!((summary.used_days, summary.remaining_days), (10, 4));
        let statuses: Vec<String> = sqlx::query_scalar(
            "SELECT status FROM leave_requests WHERE id = ANY($1) ORDER BY status",
        )
        .bind([first, second])
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(statuses, vec!["approved", "pending"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_resolved_request_cannot_be_decided_again(pool: sqlx::PgPool) {
        let admin_emp = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Clara", "Admin", "clara@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "admin-a@nexo.dev", admin_emp, Role::Admin).await;
        let day = (today(), today());
        let a_type = demo_vacation_type(&pool).await;

        // Sequential: once resolved, any further decision is refused and
        // the row keeps its first resolution.
        let id = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "pending").await;
        ssr::decide(&pool, &admin, id, true).await.unwrap();
        let resolved = request_snapshot(&pool, id).await;
        for approve in [true, false] {
            let again = outcome(ssr::decide(&pool, &admin, id, approve).await);
            assert!(again.contains("La solicitud ya fue resuelta."), "{again}");
            assert_eq!(request_snapshot(&pool, id).await, resolved);
        }

        // Concurrent: another decision lands between this one's read and
        // its write; this one is refused instead of overwriting it.
        let id = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "pending").await;
        let decide = ssr::decide(&pool, &admin, id, true);
        let raced = decide_racing_a_resolution(&pool, "leave_requests", id, "rejected", decide);
        let raced = outcome(raced.await);
        assert!(raced.contains("La solicitud ya fue resuelta."), "{raced}");
        let (status, approver): (String, Option<Uuid>) =
            sqlx::query_as("SELECT status, approver_id FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((status.as_str(), approver), ("rejected", None));
        assert_eq!(request_count(&pool).await, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn unauthorized_caller_cannot_tell_pending_from_resolved(pool: sqlx::PgPool) {
        let manager = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Diego", "Fuentes", "fuentes@nexo.dev", None),
        )
        .await
        .unwrap();
        let report = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(manager)),
        )
        .await
        .unwrap();
        let other_leader = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "soto@nexo.dev", None),
        )
        .await
        .unwrap();
        let colleague = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Carla", "Paz", "paz@nexo.dev", None),
        )
        .await
        .unwrap();
        // Same tenant, no authority over the requester: a leader of another
        // team and a plain employee.
        let callers = [
            linked_user(&pool, "soto@nexo.dev", other_leader, Role::Leader).await,
            linked_user(&pool, "paz@nexo.dev", colleague, Role::Employee).await,
        ];
        let day = (today(), today());
        let a_type = demo_vacation_type(&pool).await;
        let pending = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "pending").await;
        let approved = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "approved").await;
        let rejected = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "rejected").await;
        let ids = [pending, approved, rejected];
        let mut before = Vec::new();
        for id in ids {
            before.push(request_snapshot(&pool, id).await);
        }

        // Every request answers with the same permission error, whatever
        // its status, so the status of someone else's request never leaks.
        for caller in &callers {
            for approve in [true, false] {
                for id in ids {
                    let answer = outcome(ssr::decide(&pool, caller, id, approve).await);
                    assert_eq!(answer, outcome::<()>(Err(denied())), "{id}");
                }
            }
        }

        let mut after = Vec::new();
        for id in ids {
            after.push(request_snapshot(&pool, id).await);
        }
        assert_eq!(after, before, "a denied decision must not write");
        assert_eq!(request_count(&pool).await, 3);
    }

    /// A stored user of `tenant_id` with no legajo.
    async fn unlinked(pool: &sqlx::PgPool, tenant_id: Uuid, role: Role) -> AuthUser {
        let email = format!("sin-legajo-{}-{tenant_id}@nexo.dev", role.as_str());
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role) \
             VALUES ($1, $2, 'x', $3) RETURNING id",
        )
        .bind(tenant_id)
        .bind(&email)
        .bind(role.as_str())
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            tenant_id,
            email,
            role,
            employee_id: None,
            employee_full_name: None,
        }
    }

    /// S1 of `odd/tasks/gestion-aprobaciones-fixes.md`: only an admin of
    /// the tenant, or a Leader who is the requester's direct manager,
    /// decides. Every denial leaves the stored row exactly as it was.
    #[sqlx::test(migrations = "./migrations")]
    async fn deciding_needs_an_admin_or_the_leader_who_manages(pool: sqlx::PgPool) {
        let save = |first: &'static str, email: &'static str, manager: Option<Uuid>| {
            let pool = pool.clone();
            async move {
                legajo::save(
                    &pool,
                    DEMO_ORG_ID,
                    None,
                    &employee_input(first, "Prueba", email, manager),
                )
                .await
                .unwrap()
            }
        };
        let orphan = save("Olga", "olga@nexo.dev", None).await;
        let plain_boss = save("Pablo", "pablo@nexo.dev", None).await;
        let led_by_plain = save("Rosa", "rosa@nexo.dev", Some(plain_boss)).await;
        let lead = save("Lucas", "lucas@nexo.dev", None).await;
        let led = save("Rita", "rita@nexo.dev", Some(lead)).await;
        let other_lead = save("Beto", "beto@nexo.dev", None).await;
        let admin_emp = save("Clara", "clara@nexo.dev", None).await;

        let plain_boss_user =
            linked_user(&pool, "pablo-u@nexo.dev", plain_boss, Role::Employee).await;
        let leader = linked_user(&pool, "lucas-u@nexo.dev", lead, Role::Leader).await;
        let other_leader = linked_user(&pool, "beto-u@nexo.dev", other_lead, Role::Leader).await;
        let admin = linked_user(&pool, "clara-u@nexo.dev", admin_emp, Role::Admin).await;
        let b = create_org_b(&pool, None).await;
        let foreign_admin = unlinked(&pool, b.tenant_id, Role::Admin).await;
        let unlinked_leader = unlinked(&pool, DEMO_ORG_ID, Role::Leader).await;
        let unlinked_employee = unlinked(&pool, DEMO_ORG_ID, Role::Employee).await;

        let day = (today(), today());
        let kind = demo_vacation_type(&pool).await;
        let pending =
            |employee: Uuid| insert_request(&pool, DEMO_ORG_ID, employee, kind, day, "pending");
        let orphan_req = pending(orphan).await;
        let plain_req = pending(led_by_plain).await;
        let led_req = pending(led).await;
        let led_req_for_admin = pending(led).await;

        // Denials: (who, request, why).
        let no_permission = outcome::<()>(Err(denied()));
        let not_found = outcome::<()>(Err(leptos::prelude::ServerFnError::new(
            "La solicitud no existe.",
        )));
        let cases = [
            (
                unlinked_leader,
                orphan_req,
                &no_permission,
                "líder sin legajo",
            ),
            (
                unlinked_employee,
                orphan_req,
                &no_permission,
                "colaborador sin legajo",
            ),
            (
                plain_boss_user.clone(),
                plain_req,
                &no_permission,
                "colaborador que es jefe",
            ),
            (
                other_leader.clone(),
                led_req,
                &no_permission,
                "líder de otro equipo",
            ),
            (
                foreign_admin.clone(),
                led_req,
                &not_found,
                "admin de otra empresa",
            ),
        ];
        let mut wrong = Vec::new();
        for (caller, id, expected, label) in &cases {
            for approve in [true, false] {
                let before = request_snapshot(&pool, *id).await;
                let answer = outcome(ssr::decide(&pool, caller, *id, approve).await);
                let after = request_snapshot(&pool, *id).await;
                if &answer != *expected || after != before {
                    wrong.push(format!("{label} approve={approve}: {answer}"));
                }
            }
        }
        assert_eq!(wrong, Vec::<String>::new(), "every denial must hold");

        // The list and detail payloads tell the same: `can_decide` only
        // where the server would accept the decision.
        let offers = |caller: AuthUser, id: Uuid| {
            let pool = pool.clone();
            async move {
                let listed = crate::vacaciones::team::ssr::requests(&pool, &caller)
                    .await
                    .unwrap()
                    .iter()
                    .any(|row| row.request.id == id && row.can_decide);
                let detail =
                    crate::vacaciones::detail::ssr::detail(&pool, &caller, &id.to_string())
                        .await
                        .is_ok_and(|detail| detail.can_decide);
                (listed, detail)
            }
        };
        for (caller, id, _, label) in cases {
            assert_eq!(offers(caller, id).await, (false, false), "{label}");
        }
        assert_eq!(offers(leader.clone(), led_req).await, (true, true));
        assert_eq!(offers(admin.clone(), orphan_req).await, (true, true));

        // The Leader who manages the person, and an admin of the tenant.
        assert_eq!(
            outcome(ssr::decide(&pool, &leader, led_req, true).await),
            "ok"
        );
        assert_eq!(
            outcome(ssr::decide(&pool, &admin, led_req_for_admin, false).await),
            "ok"
        );
        assert_eq!(
            outcome(ssr::decide(&pool, &admin, orphan_req, true).await),
            "ok"
        );
        let status = |id: Uuid| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, String>("SELECT status FROM leave_requests WHERE id = $1")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap()
            }
        };
        assert_eq!(status(led_req).await, "approved");
        assert_eq!(status(led_req_for_admin).await, "rejected");
        assert_eq!(status(orphan_req).await, "approved");
        assert_eq!(status(plain_req).await, "pending");
    }

    /// The permission error `decide` returns to a caller without authority.
    fn denied() -> leptos::prelude::ServerFnError {
        leptos::prelude::ServerFnError::new("No tenés permisos para esta acción.")
    }
}

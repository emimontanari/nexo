//! Vacaciones y permisos: the server side of time-off requests.
//!
//! - Creating one ([`create`]): who loads it, the checks of its type,
//!   dates, comment and length, the blocking rules and no day shared with
//!   another pending or approved request of the person (S1–S3 of
//!   `odd/tasks/vacaciones-cierre.md`).
//! - Deciding and cancelling it ([`ssr::decide`], [`ssr::cancel`]) under
//!   strict permission rules; inactive legajos are out of both. A
//!   rejection carries its reason ([`reasons`], S4 of
//!   `odd/tasks/vacaciones-cierre.md`) and an approved request can be
//!   annulled by whoever may decide it ([`annul`], S5).
//! - Who decides it ([`approver`], S8): the rule for the person, the one
//!   for their área, their leader or the company's admins, with each
//!   approver's substitute while their range lasts. One resolution for
//!   every reader and writer.
//! - The vacation balance per vacation period ([`policy`], [`carry`],
//!   [`balance`]), the company's clock ([`clock`]), rules, blocked dates,
//!   holidays, área quotas and RR.HH.'s exception.
//! - [`failures`]: the server log of unexpected failures of the module.
//!
//! The pages ("Mis vacaciones", "Gestión", the calendars, the detail) and
//! their server fns live in [`crate::vacaciones`]; the own list and the
//! single decision and cancel are the server fns of this file.

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod annul;
#[cfg(all(test, feature = "ssr"))]
mod approval_tests;
pub mod approver;
#[cfg(feature = "ssr")]
pub mod balance;
#[cfg(all(test, feature = "ssr"))]
mod balance_tests;
pub mod blocked;
#[cfg(all(test, feature = "ssr"))]
mod blocked_tests;
pub mod caps;
#[cfg(all(test, feature = "ssr"))]
mod caps_tests;
pub mod carry;
#[cfg(all(test, feature = "ssr"))]
mod carry_tests;
#[cfg(feature = "ssr")]
pub mod clock;
#[cfg(all(test, feature = "ssr"))]
pub(crate) mod clock_tests;
pub mod create;
pub mod exception;
#[cfg(all(test, feature = "ssr"))]
mod exception_tests;
#[cfg(feature = "ssr")]
pub mod failures;
pub mod holidays;
#[cfg(all(test, feature = "ssr"))]
mod holidays_tests;
pub mod hours;
#[cfg(all(test, feature = "ssr"))]
mod hours_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0014_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0019_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0020_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0022_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0025_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0026_tests;
#[cfg(all(test, feature = "ssr"))]
pub(crate) mod migration_0027_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0028_tests;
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
pub mod reasons;
#[cfg(all(test, feature = "ssr"))]
mod request_rules_tests;
pub mod rules;
#[cfg(all(test, feature = "ssr"))]
mod versioning_tests;
pub mod warnings;
#[cfg(all(test, feature = "ssr"))]
mod warnings_tests;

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
    /// `days` or `hours` ([`hours::UNIT_DAYS`], [`hours::UNIT_HOURS`]).
    #[serde(default)]
    pub leave_type_unit: String,
    /// An hours request's total hours; `None` for a day request.
    #[serde(default)]
    pub hours: Option<i32>,
    pub reason: Option<String>,
    pub status: String,
    /// The day the request was made, in the company's zone.
    pub requested_on: NaiveDate,
    pub requester_id: Uuid,
    pub requester_name: String,
    /// Why it was rejected (S4 of `odd/tasks/vacaciones-cierre.md`); `None`
    /// for any other status and for rejections stored before 0022.
    #[serde(default)]
    pub rejection_reason: Option<String>,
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
    /// An hours request's total hours, as typed; `None` for a day type.
    #[serde(default)]
    pub hours: Option<String>,
}

/// The signed-in employee's own requests, newest first.
#[server]
pub async fn my_leave_requests() -> Result<Vec<LeaveRequestView>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::leaves::failures::logged;
    use crate::leaves::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::LeaveRequestOwn)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = db::linked_employee_id(&user)?;
        db::list_own(&pool, user.tenant_id, employee_id).await
    };
    logged("my_leave_requests", user.tenant_id, result.await)
}

/// Creates a PENDING request for the signed-in employee, who is its author
/// (S3 of `odd/tasks/vacaciones-cierre.md`).
#[server]
pub async fn create_leave_request(input: LeaveRequestInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::leaves::failures::logged;
    use crate::leaves::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::LeaveRequestOwn)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = db::linked_employee_id(&user)?;
        let author = db::Author::Own {
            user: Some(user.id),
        };
        db::create_with(&pool, user.tenant_id, employee_id, &input, author, None).await
    };
    logged("create_leave_request", user.tenant_id, result.await)
}

/// Approves or rejects a request. Whoever holds `vacaciones.decidir` (an
/// admin, a leader, a named approver: S19 of
/// `odd/tasks/usuarios-roles-ajustes.md`) decides the requests the
/// approver chain assigns them, and never their own. A rejection needs its
/// `reason` (S4 of `odd/tasks/vacaciones-cierre.md`); an approval takes
/// none (a reason sent with it is ignored).
#[server]
pub async fn decide_leave(
    id: String,
    approve: String,
    reason: Option<String>,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::leaves::failures::logged;
    use crate::leaves::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::LeaveDecide).await?;
    let result = async {
        let pool = pool().await?;
        let Some(id) = Uuid::parse_str(id.trim()).ok() else {
            return Err(ServerFnError::new("Id inválido."));
        };
        let approve = match approve.trim() {
            "true" => true,
            "false" => false,
            _ => return Err(ServerFnError::new("Decisión inválida.")),
        };
        db::decide_with(&pool, &user, id, approve, reason.as_deref()).await
    };
    logged("decide_leave", user.tenant_id, result.await)
}

/// Cancels the signed-in employee's own pending request. Nobody else may
/// cancel it (neither their leader nor an admin), and only while it is
/// still pending. Unknown and other-tenant ids get the same not-found
/// error as any other request lookup.
#[server]
pub async fn cancel_leave_request(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::leaves::failures::logged;
    use crate::leaves::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::LeaveRequestOwn)?;
    let result = async {
        let pool = pool().await?;
        db::cancel(&pool, &user, &id).await
    };
    logged("cancel_leave_request", user.tenant_id, result.await)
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
    use super::{LeaveRequestView, LeaveSummary};
    use crate::auth::AuthUser;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    pub use super::create::ssr::{create, create_at, create_with, ensure_active_user, Author};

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
                    lt.unit AS leave_type_unit, lr.hours, \
                    lr.reason, lr.status, \
                    (lr.created_at AT TIME ZONE {zone})::date AS requested_on, \
                    e.id AS requester_id, \
                    (e.first_name || ' ' || e.last_name) AS requester_name, \
                    lr.rejection_reason \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id"
        )
    }

    /// The single error for an unknown request id; another tenant's id gets
    /// exactly this one too.
    pub(crate) const REQUEST_NOT_FOUND: &str = "La solicitud no existe.";

    /// The error for deciding a request that is no longer pending.
    const REQUEST_ALREADY_DECIDED: &str = "La solicitud ya fue resuelta.";

    /// The error for cancelling a request that is not the caller's own or
    /// is no longer pending.
    const CANNOT_CANCEL: &str = "No podés cancelar esta solicitud.";

    /// The error for deciding a pending request of someone whose legajo is
    /// inactive (S6 of `odd/tasks/vacaciones-cierre.md`).
    pub const INACTIVE_REQUESTER: &str =
        "Esa persona tiene el legajo inactivo: su solicitud ya no se puede resolver.";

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

    /// Whether `approver` may approve or reject the request now: it is
    /// pending, it is not their own, they are one of the request's
    /// [`approver::ssr::Deciders`] (or an admin, whose override stands) and
    /// the person's legajo is still active (S6 of
    /// `odd/tasks/vacaciones-cierre.md`). The list and detail payloads use
    /// it, so they match [`decide`].
    pub fn can_decide(
        approver: &AuthUser,
        requester_id: Uuid,
        deciders: &super::approver::ssr::Deciders,
        requester_active: bool,
        status: &str,
    ) -> bool {
        status == "pending"
            && requester_active
            && super::approver::ssr::decides(approver, requester_id, deciders)
    }

    /// The employee id linked to `user`; time off requires a legajo.
    pub fn linked_employee_id(user: &AuthUser) -> Result<Uuid, ServerFnError> {
        user.employee_id
            .ok_or_else(|| ServerFnError::new(NO_LINKED_EMPLOYEE))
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

    /// Decides a request under the approval rules: the requester can never
    /// decide their own request (even as admin), and anyone else must be one
    /// of its [`approver::ssr::Deciders`] (S8 of
    /// `odd/tasks/vacaciones-cierre.md`; an admin always is). Approvals of
    /// deducting types also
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
    /// Nobody decides with an inactive legajo of their own, nor a pending
    /// request of someone whose legajo is inactive (S2, S6 of
    /// `odd/tasks/vacaciones-cierre.md`). A rejection needs a reason, so
    /// this one (without) only ever approves: see [`decide_with`].
    pub async fn decide(
        pool: &PgPool,
        approver: &AuthUser,
        id: Uuid,
        approve: bool,
    ) -> Result<(), ServerFnError> {
        decide_with(pool, approver, id, approve, None).await
    }

    /// One request as the decision reads it: its dates, its type's rule
    /// and unit, who asked and whether they are still active.
    #[derive(sqlx::FromRow)]
    struct Decidable {
        start_date: NaiveDate,
        end_date: NaiveDate,
        deducts_balance: bool,
        employee_id: Uuid,
        status: String,
        active: bool,
        code: String,
        unit: String,
        hours: Option<i32>,
        leave_type_id: Uuid,
        /// The type has its own cap (S4 of `odd/tasks/licencias-referencia.md`).
        capped: bool,
    }

    /// [`decide`] with the rejection's `reason` (S4 of
    /// `odd/tasks/vacaciones-cierre.md`): rejecting needs one, trimmed and
    /// up to 300 characters ([`super::reasons::rejection_reason`]), stored
    /// in the decision's own UPDATE; approving ignores it. It is checked
    /// after authorization, status and the person's legajo, so it reveals
    /// nothing they would not, and a refused reason writes nothing.
    pub async fn decide_with(
        pool: &PgPool,
        approver: &AuthUser,
        id: Uuid,
        approve: bool,
        reason: Option<&str>,
    ) -> Result<(), ServerFnError> {
        let tenant_id = approver.tenant_id;
        ensure_active_user(&mut *pool.acquire().await?, tenant_id, approver.id).await?;
        let row: Option<Decidable> = sqlx::query_as(
            "SELECT lr.start_date, lr.end_date, lt.deducts_balance, \
                    e.id AS employee_id, lr.status, e.status = 'active' AS active, \
                    lt.code, lt.unit, lr.hours, lt.id AS leave_type_id, \
                    lt.cap_level <> 'off' AS capped \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             WHERE lr.id = $1 AND lr.tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(pool)
        .await?;
        let Some(Decidable {
            start_date: start,
            end_date: end,
            deducts_balance: deducts,
            employee_id: requester_id,
            status,
            active,
            code,
            unit,
            hours,
            leave_type_id,
            capped,
        }) = row
        else {
            return Err(ServerFnError::new(REQUEST_NOT_FOUND));
        };

        // Self-decisions are blocked before any role check: even an admin
        // cannot resolve their own request.
        if approver.employee_id == Some(requester_id) {
            return Err(ServerFnError::new("No podés resolver tu propia solicitud."));
        }

        // S8: the request's deciders, resolved once for every reader (the
        // person's rule, their área's, their manager, the admins). Admins
        // keep deciding anything.
        let deciders = super::approver::ssr::resolve_at(pool, tenant_id, requester_id).await?;
        if !super::approver::ssr::decides(approver, requester_id, &deciders) {
            return Err(ServerFnError::new("No tenés permisos para esta acción."));
        }

        // Only after authorization: the status of a request is not revealed
        // to a caller who may not decide it.
        if status != "pending" {
            return Err(ServerFnError::new(REQUEST_ALREADY_DECIDED));
        }
        if !active {
            return Err(ServerFnError::new(INACTIVE_REQUESTER));
        }
        let rejection = if approve {
            None
        } else {
            Some(super::reasons::rejection_reason(reason).map_err(ServerFnError::new)?)
        };

        // An approval of a deducting type consumes days, and one of the
        // "Bolsa de horas" type consumes the bank: wait for any other one
        // of the same employee on the same ledger to finish first.
        let consumes = approve && deducts;
        let bank_minutes =
            if approve && unit == super::hours::UNIT_HOURS && code == super::hours::BANK_CODE {
                hours.map_or(0, |hours| {
                    super::hours::minutes_from_hours(i64::from(hours))
                })
            } else {
                0
            };
        let consumes_bank = bank_minutes > 0;
        let mut tx = pool.begin().await?;
        if consumes || (approve && capped) {
            lock_balance(&mut tx, "leave", tenant_id, requester_id).await?;
        }
        if consumes_bank {
            lock_balance(&mut tx, "hours", tenant_id, requester_id).await?;
        }

        // Conditional on still pending, and on the person still active: a
        // decision or a deactivation that landed since the read above wins,
        // and this one writes nothing.
        let decided = sqlx::query(
            "UPDATE leave_requests lr \
             SET status = $1, approver_id = $2, decided_at = now(), rejection_reason = $5 \
             WHERE lr.id = $3 AND lr.tenant_id = $4 AND lr.status = 'pending' \
               AND EXISTS (SELECT 1 FROM employees e \
                           WHERE e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
                             AND e.status = 'active')",
        )
        .bind(if approve { "approved" } else { "rejected" })
        .bind(approver.id)
        .bind(id)
        .bind(tenant_id)
        .bind(rejection)
        .execute(&mut *tx)
        .await?;
        if decided.rows_affected() == 0 {
            let still_pending: bool = sqlx::query_scalar(
                "SELECT status = 'pending' FROM leave_requests WHERE id = $1 AND tenant_id = $2",
            )
            .bind(id)
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;
            return Err(ServerFnError::new(if still_pending {
                INACTIVE_REQUESTER
            } else {
                REQUEST_ALREADY_DECIDED
            }));
        }

        // An approved hours request takes its hours from the bank, under
        // the lock above; one the bank cannot pay for rolls back and stays
        // pending.
        if consumes_bank {
            if let Err(err) =
                super::hours::ssr::consume(&mut tx, tenant_id, requester_id, id, bank_minutes).await
            {
                tx.rollback().await?;
                return Err(err);
            }
        }

        // S4 of `licencias-referencia`: the approved requests of the type
        // in the cycle (now including it) must fit its own cap, as it
        // stands now, under the lock above.
        if approve && capped {
            let cap = super::caps::ssr::of_type(&mut tx, tenant_id, leave_type_id).await?;
            if let Some(cap) = cap {
                let amount = if cap.hours {
                    hours.map_or(0, i64::from)
                } else {
                    days_between(start, end)
                };
                let checked = super::caps::ssr::check_approval(
                    &mut tx,
                    tenant_id,
                    requester_id,
                    &cap,
                    start,
                    amount,
                )
                .await;
                if let Err(err) = checked {
                    tx.rollback().await?;
                    return Err(err);
                }
            }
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
        // S7: the person is told, in this transaction (a rollback above
        // leaves nothing).
        crate::vacaciones::notices::ssr::resolved(&mut tx, tenant_id, id, approver.id).await?;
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
    /// in the approval's. A user whose legajo is inactive cancels nothing
    /// (S2 of `odd/tasks/vacaciones-cierre.md`).
    pub async fn cancel(pool: &PgPool, user: &AuthUser, raw_id: &str) -> Result<(), ServerFnError> {
        ensure_active_user(&mut *pool.acquire().await?, user.tenant_id, user.id).await?;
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
        let mut tx = pool.begin().await?;
        let cancelled = sqlx::query(
            "UPDATE leave_requests \
             SET status = 'cancelled', cancelled_by = $1, cancelled_at = now() \
             WHERE id = $2 AND tenant_id = $3 AND employee_id = $4 AND status = 'pending'",
        )
        .bind(user.id)
        .bind(id)
        .bind(user.tenant_id)
        .bind(requester_id)
        .execute(&mut *tx)
        .await?;
        if cancelled.rows_affected() == 0 {
            return Err(ServerFnError::new(CANNOT_CANCEL));
        }
        // S7: whoever decides it is told, in the same transaction.
        crate::vacaciones::notices::ssr::cancelled(&mut tx, user.tenant_id, id, user.id).await?;
        tx.commit().await?;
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

    /// Every request (any status) of the team of `grants`, newest first,
    /// within the caller's tenant: the whole tenant for admins, the
    /// caller's direct reports while they hold `vacaciones.ver_equipo`, and
    /// the requests the approver chain names them for (whoever decides one
    /// has to reach it, S19).
    pub async fn team_requests(
        pool: &PgPool,
        user: &AuthUser,
        grants: &crate::permissions::ssr::Grants,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        use crate::permissions::{ssr::PeopleScope, Permission};

        let zone = super::clock::time_zone(pool, user.tenant_id).await?;
        let team = grants.people(Permission::LeaveTeam);
        if team == PeopleScope::Company {
            let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
                "{} WHERE lr.tenant_id = $1 ORDER BY lr.created_at DESC",
                request_select("$2")
            ))
            .bind(user.tenant_id)
            .bind(&zone)
            .fetch_all(pool)
            .await?;
            return Ok(rows);
        }
        // Non-admins see their own reports and, since S8 of
        // `odd/tasks/vacaciones-cierre.md`, the requests the approver
        // resolution names them for (a person's rule, their área's, a
        // substitute in force): whoever may decide one has to reach it.
        // Unlinked callers with no one to decide see nothing.
        let decided = super::approver::ssr::decided_by(pool, user.tenant_id, user.id).await?;
        let PeopleScope::Team(manager_id) = team else {
            return Ok(sqlx::query_as::<_, LeaveRequestView>(&format!(
                "{} WHERE lr.tenant_id = $1 AND e.id = ANY($2) \
                 ORDER BY lr.created_at DESC",
                request_select("$3")
            ))
            .bind(user.tenant_id)
            .bind(&decided)
            .bind(&zone)
            .fetch_all(pool)
            .await?);
        };
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{} WHERE lr.tenant_id = $1 AND (({}) OR e.id = ANY($4)) \
             ORDER BY lr.created_at DESC",
            request_select("$3"),
            team.condition()
        ))
        .bind(user.tenant_id)
        .bind(manager_id)
        .bind(&zone)
        .bind(&decided)
        .fetch_all(pool)
        .await?;
        Ok(rows)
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
            hours: None,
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
        // its 14: at its start, or after the 3 days asked below when today
        // is too close to it (a person's requests never share a day, S1 of
        // `odd/tasks/vacaciones-cierre.md`).
        let approved = if (today() - pday(10, 1)).num_days() >= 12 {
            (pday(10, 1), pday(10, 12))
        } else {
            (today() + Days::new(3), today() + Days::new(14))
        };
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
        .bind(approved.0)
        .bind(approved.1)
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
            &leave_input("enfermedad", start, start),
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
        // The trigger of migration 0026 seeds B's reference catalog; its
        // `vacaciones` is A's code too, and `sabatico` is one A lacks.
        let (vacation_type_id,): (Uuid,) = sqlx::query_as(
            "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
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

        // A request never shares a day with another pending or approved
        // one of the same person and company (migration 0020).
        let day = (today(), today());
        let next = (today() + Days::new(1), today() + Days::new(1));
        let a_type = demo_vacation_type(&pool).await;
        let a_pending = insert_request(&pool, DEMO_ORG_ID, report, a_type, next, "pending").await;
        let a_approved = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "approved").await;
        for (status, range) in [("pending", next), ("approved", day)] {
            // B's own request, and a B row pointing at A's employee.
            insert_request(
                &pool,
                b.tenant_id,
                b.employee_id,
                b.vacation_type_id,
                range,
                status,
            )
            .await;
            insert_request(
                &pool,
                b.tenant_id,
                report,
                b.vacation_type_id,
                range,
                status,
            )
            .await;
        }

        // Approval queue (the Gestión list's pending rows): admin and
        // leader (reports).
        for user in [&admin, &leader] {
            let grants = crate::permissions::ssr::resolve(&pool, user).await.unwrap();
            let rows = ssr::team_requests(&pool, user, &grants).await.unwrap();
            let queue: Vec<Uuid> = rows
                .iter()
                .filter(|r| r.status == "pending")
                .map(|r| r.id)
                .collect();
            assert_eq!(queue, vec![a_pending], "queue of {:?}", user.role);
        }

        // The absences calendars of this month, for every role scope: the
        // person's approved days are only the tenant's.
        use crate::vacaciones::absences::ssr::{calendar, Scope};
        let scopes = [
            (&admin, Scope::Team),
            (&leader, Scope::Team),
            (&employee, Scope::Area),
        ];
        for (user, scope) in scopes {
            let month = calendar(&pool, user, scope, "", today()).await.unwrap();
            let approved: Vec<(NaiveDate, NaiveDate)> = month
                .people
                .iter()
                .filter(|p| p.id == report)
                .flat_map(|p| p.absences.iter().filter(|a| !a.pending))
                .map(|a| (a.start, a.end))
                .collect();
            assert_eq!(approved, vec![day], "calendar of {:?}", user.role);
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
        // …and an A row typed with B's deducting catalog entry, on days
        // the 14 asked below (from today) never touch: a person's requests
        // never share a day (S1 of `odd/tasks/vacaciones-cierre.md`).
        let foreign_typed = if today() + Days::new(13) < jan(20) || today() > jan(24) {
            (jan(20), jan(24))
        } else {
            (today() + Days::new(20), today() + Days::new(24))
        };
        insert_request(
            &pool,
            DEMO_ORG_ID,
            report,
            b.sabbatical_type_id,
            foreign_typed,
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
        // its write; this one is refused instead of overwriting it. (The
        // next day: the approved one above already takes today.)
        let next = (today() + Days::new(1), today() + Days::new(1));
        let id = insert_request(&pool, DEMO_ORG_ID, report, a_type, next, "pending").await;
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
        // The approved one the next day: never a day shared with the
        // pending one.
        let next = (today() + Days::new(1), today() + Days::new(1));
        let pending = insert_request(&pool, DEMO_ORG_ID, report, a_type, day, "pending").await;
        let approved = insert_request(&pool, DEMO_ORG_ID, report, a_type, next, "approved").await;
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

        // Rita's two requests on two days: never a shared one.
        let day = |n: u64| (today() + Days::new(n), today() + Days::new(n));
        let kind = demo_vacation_type(&pool).await;
        let pending = |employee: Uuid, n: u64| {
            insert_request(&pool, DEMO_ORG_ID, employee, kind, day(n), "pending")
        };
        let orphan_req = pending(orphan, 0).await;
        let plain_req = pending(led_by_plain, 0).await;
        let led_req = pending(led, 0).await;
        let led_req_for_admin = pending(led, 1).await;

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
                // Refused (no team to read, nothing to decide) offers nothing.
                let listed = crate::vacaciones::team::ssr::requests(&pool, &caller)
                    .await
                    .is_ok_and(|rows| {
                        rows.iter()
                            .any(|row| row.request.id == id && row.can_decide)
                    });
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
        // (b) of T9 of `odd/tasks/usuarios-roles-ajustes.md`: a manager
        // stored as a collaborator, with an active report, is Líder and
        // decides that report's request (step 3 of the chain).
        assert_eq!(
            offers(plain_boss_user.clone(), plain_req).await,
            (true, true)
        );
        assert_eq!(
            outcome(ssr::decide(&pool, &plain_boss_user, plain_req, true).await),
            "ok"
        );

        // The Leader who manages the person, and an admin of the tenant.
        assert_eq!(
            outcome(ssr::decide(&pool, &leader, led_req, true).await),
            "ok"
        );
        assert_eq!(
            outcome(
                ssr::decide_with(&pool, &admin, led_req_for_admin, false, Some("Motivo")).await
            ),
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
        assert_eq!(status(plain_req).await, "approved");
    }

    /// The permission error `decide` returns to a caller without authority.
    fn denied() -> leptos::prelude::ServerFnError {
        leptos::prelude::ServerFnError::new("No tenés permisos para esta acción.")
    }
}

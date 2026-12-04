//! Vacaciones y permisos: time-off requests with a yearly vacation balance,
//! an approval workflow with strict permission rules, and a team month view
//! of approved absences.

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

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
    pub requester_id: Uuid,
    pub requester_name: String,
}

/// The vacation balance of one employee for one year.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeaveSummary {
    pub entitlement_days: i64,
    pub used_days: i64,
    pub pending_days: i64,
    pub remaining_days: i64,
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

/// The signed-in employee's balance for the current year.
#[server]
pub async fn my_leave_summary() -> Result<LeaveSummary, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = db::linked_employee_id(&user)?;
    db::summary(&pool, user.tenant_id, employee_id, db::current_year()).await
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

/// Approves or rejects a request. Only an admin or the requester's manager
/// may decide, and never the requester themselves.
#[server]
pub async fn decide_leave(id: String, approve: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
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
fn month_first_day(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{}-01", value.trim()), "%Y-%m-%d").ok()
}

/// The last day of the month containing `first`.
fn month_last_day(first: NaiveDate) -> Option<NaiveDate> {
    let (year, month) = (first.year(), first.month());
    let next_first = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)?
    };
    next_first.pred_opt()
}

/// Groups approved absences per calendar day of the shown month, expanding
/// multi-day requests across every day they cover.
fn group_by_day(
    absences: &[LeaveRequestView],
    first: NaiveDate,
    last: NaiveDate,
) -> Option<Vec<(NaiveDate, Vec<String>)>> {
    let mut grouped: BTreeMap<NaiveDate, Vec<String>> = BTreeMap::new();
    for absence in absences {
        let mut day = absence.start_date.max(first);
        let until = absence.end_date.min(last);
        while day <= until {
            grouped.entry(day).or_default().push(format!(
                "{} — {}",
                absence.requester_name, absence.leave_type_name
            ));
            day = day.checked_add_days(chrono::Days::new(1))?;
        }
    }
    Some(grouped.into_iter().collect())
}

/// Spanish label + badge classes for a request status.
fn status_badge(status: &str) -> (&'static str, &'static str) {
    match status {
        "approved" => (
            "Aprobada",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-green-100 text-green-700",
        ),
        "rejected" => (
            "Rechazada",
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
    use super::month_first_day;
    use super::month_last_day;
    use super::{LeaveRequestInput, LeaveRequestView, LeaveSummary, LeaveType};
    use crate::auth::{AuthUser, Role};
    use chrono::{Datelike, Local, NaiveDate};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgExecutor, PgPool};
    use uuid::Uuid;

    /// The shared request SELECT: a request joined with its type and requester.
    /// Days are calendar days, both ends inclusive. Type and requester must
    /// share the request's tenant (no composite FK enforces it); callers add
    /// `WHERE lr.tenant_id = $1`.
    const REQUEST_SELECT: &str = "\
        SELECT lr.id, lt.code AS leave_type_code, lt.name AS leave_type_name, \
               lt.deducts_balance, lr.start_date, lr.end_date, \
               (lr.end_date - lr.start_date + 1)::bigint AS days, \
               lr.reason, lr.status, e.id AS requester_id, \
               (e.first_name || ' ' || e.last_name) AS requester_name \
        FROM leave_requests lr \
        JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
        JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id";

    /// The single error for an unknown request id; another tenant's id gets
    /// exactly this one too.
    const REQUEST_NOT_FOUND: &str = "La solicitud no existe.";

    /// The error for deciding a request that is no longer pending.
    const REQUEST_ALREADY_DECIDED: &str = "La solicitud ya fue resuelta.";

    /// The single error for a requester without a legajo in the tenant.
    const NO_LINKED_EMPLOYEE: &str = "Tu usuario no tiene un legajo asociado.";

    /// Calendar days between two dates, inclusive of both ends.
    pub fn days_between(start: NaiveDate, end: NaiveDate) -> i64 {
        (end - start).num_days() + 1
    }

    /// The current calendar year (server-side; the wasm build has no clock).
    pub fn current_year() -> i32 {
        Local::now().date_naive().year()
    }

    /// The employee id linked to `user`; time off requires a legajo.
    pub fn linked_employee_id(user: &AuthUser) -> Result<Uuid, ServerFnError> {
        user.employee_id
            .ok_or_else(|| ServerFnError::new(NO_LINKED_EMPLOYEE))
    }

    /// The tenant's time-off type catalog ordered by name.
    pub async fn list_types(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<LeaveType>, ServerFnError> {
        let rows = sqlx::query_as::<_, LeaveType>(
            "SELECT id, code, name, deducts_balance FROM leave_types \
             WHERE tenant_id = $1 ORDER BY name",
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

    /// The year's entitlement: the tenant's override row or the 15-day
    /// default.
    pub async fn entitlement<'e>(
        conn: impl PgExecutor<'e>,
        tenant_id: Uuid,
        employee_id: Uuid,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        let days: i64 = sqlx::query_scalar(
            "SELECT COALESCE(\
                 (SELECT days FROM leave_entitlements \
                  WHERE tenant_id = $1 AND employee_id = $2 AND year = $3), 15)::bigint",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(year)
        .fetch_one(conn)
        .await?;
        Ok(days)
    }

    /// Days of the tenant's requests with `status` whose type (from the same
    /// tenant's catalog) deducts and whose start falls in `year` (shared core
    /// of used/pending).
    async fn deducting_days<'e>(
        conn: impl PgExecutor<'e>,
        tenant_id: Uuid,
        employee_id: Uuid,
        status: &str,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        let days: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(lr.end_date - lr.start_date + 1), 0)::bigint \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             WHERE lr.tenant_id = $1 AND lr.employee_id = $2 AND lr.status = $3 \
               AND lt.deducts_balance \
               AND EXTRACT(YEAR FROM lr.start_date) = $4",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(status)
        .bind(year)
        .fetch_one(conn)
        .await?;
        Ok(days)
    }

    /// Days approved this year (only deducting types count).
    pub async fn used_days<'e>(
        conn: impl PgExecutor<'e>,
        tenant_id: Uuid,
        employee_id: Uuid,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        deducting_days(conn, tenant_id, employee_id, "approved", year).await
    }

    /// Days pending this year (only deducting types count).
    pub async fn pending_days(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        deducting_days(pool, tenant_id, employee_id, "pending", year).await
    }

    /// The employee's balance for one year, counting only the tenant's rows.
    pub async fn summary(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        year: i32,
    ) -> Result<LeaveSummary, ServerFnError> {
        let entitlement_days = entitlement(pool, tenant_id, employee_id, year).await?;
        let used = used_days(pool, tenant_id, employee_id, year).await?;
        let pending = pending_days(pool, tenant_id, employee_id, year).await?;
        Ok(LeaveSummary {
            entitlement_days,
            used_days: used,
            pending_days: pending,
            remaining_days: entitlement_days - used,
        })
    }

    /// Validates input and inserts a PENDING request into `tenant_id`; the
    /// requester must be an employee of that tenant (another tenant's id gets
    /// the same error as a nonexistent one) and the leave type is looked up
    /// in that tenant's catalog. Returns its id.
    pub async fn create(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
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
        let Some((leave_type_id,)): Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM leave_types WHERE tenant_id = $1 AND code = $2")
                .bind(tenant_id)
                .bind(code)
                .fetch_optional(pool)
                .await?
        else {
            return Err(ServerFnError::new("Ese tipo de permiso no existe."));
        };

        let start = NaiveDate::parse_from_str(input.start_date.trim(), "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de inicio debe ser AAAA-MM-DD."))?;
        let end = NaiveDate::parse_from_str(input.end_date.trim(), "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de fin debe ser AAAA-MM-DD."))?;
        if end < start {
            return Err(ServerFnError::new(
                "La fecha de fin no puede ser anterior a la de inicio.",
            ));
        }

        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, reason) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(start)
        .bind(end)
        .bind(normalize_optional(&input.reason))
        .fetch_one(pool)
        .await?;
        Ok(id)
    }

    /// Decides a request under the approval rules: the requester can never
    /// decide their own request (even as admin), and anyone else must be an
    /// admin or the requester's manager. Approvals of deducting types also
    /// check the yearly balance. Only requests of the approver's tenant are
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
        type Row = (NaiveDate, bool, Uuid, Option<Uuid>, String);
        let row: Option<Row> = sqlx::query_as(
            "SELECT lr.start_date, lt.deducts_balance, \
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
        let Some((start, deducts, requester_id, requester_manager, status)) = row else {
            return Err(ServerFnError::new(REQUEST_NOT_FOUND));
        };

        // Self-decisions are blocked before any role check: even an admin
        // cannot resolve their own request.
        if approver.employee_id == Some(requester_id) {
            return Err(ServerFnError::new("No podés resolver tu propia solicitud."));
        }

        // Admins decide anything; everyone else must be the requester's
        // manager (a leader from another team is denied here).
        if approver.role != Role::Admin && approver.employee_id != requester_manager {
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

        // The approved days (now including this request) must fit the
        // year's entitlement; otherwise the transaction rolls back and the
        // request stays pending.
        if consumes {
            let year = start.year();
            let used = used_days(&mut *tx, tenant_id, requester_id, year).await?;
            let entitlement = entitlement(&mut *tx, tenant_id, requester_id, year).await?;
            if used > entitlement {
                tx.rollback().await?;
                return Err(ServerFnError::new(
                    "Saldo insuficiente: la solicitud supera los días disponibles del año.",
                ));
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// The employee's own requests in the tenant, newest first.
    pub async fn list_own(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{REQUEST_SELECT} WHERE lr.tenant_id = $1 AND lr.employee_id = $2 \
             ORDER BY lr.created_at DESC"
        ))
        .bind(tenant_id)
        .bind(employee_id)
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
        if user.role == Role::Admin {
            let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
                "{REQUEST_SELECT} WHERE lr.tenant_id = $1 AND lr.status = 'pending' \
                 ORDER BY lr.created_at DESC"
            ))
            .bind(user.tenant_id)
            .fetch_all(pool)
            .await?;
            return Ok(rows);
        }
        // Non-admins only see their own reports; unlinked callers see nothing.
        let Some(manager_id) = user.employee_id else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{REQUEST_SELECT} WHERE lr.tenant_id = $1 AND lr.status = 'pending' \
               AND e.manager_id = $2 \
             ORDER BY lr.created_at DESC"
        ))
        .bind(user.tenant_id)
        .bind(manager_id)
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
        let now = Local::now().date_naive();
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
            Role::Leader => " AND e.manager_id = $4",
            Role::Employee => " AND lr.employee_id = $4",
        };
        let sql = format!(
            "{REQUEST_SELECT} \
             WHERE lr.tenant_id = $3 AND lr.status = 'approved' \
               AND lr.start_date <= $2 AND lr.end_date >= $1{scope_sql} \
             ORDER BY lr.start_date, e.last_name, e.first_name"
        );
        let mut query = sqlx::query_as::<_, LeaveRequestView>(&sql)
            .bind(first)
            .bind(last)
            .bind(user.tenant_id);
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

/// Time-off page for every role: balance card, request form, own history.
#[component]
pub fn VacacionesPage() -> impl IntoView {
    // Bumped by the form after a successful create: the resource below
    // re-fetches the summary and history, and the form remounts cleared.
    let refresh = RwSignal::new(0i64);
    // A resource, not a bare server-fn future: the server streams its value
    // with the HTML, so the client hydrates the same content it received.
    let data = Resource::new(
        move || refresh.get(),
        |_| async move {
            (
                my_leave_summary().await,
                leave_types().await,
                my_leave_requests().await,
            )
        },
    );

    view! {
        <div class="max-w-3xl mx-auto">
            <h1 class="text-2xl font-bold">"Vacaciones y permisos"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Pedí tiempo libre y seguí tu saldo de días corridos del año."
            </p>
            <Suspense fallback=move || {
                view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
            }>
                {move || {
                    Suspend::new(async move {
                        match data.await {
                            (Ok(summary), Ok(types), Ok(requests)) => view! {
                                <div class="space-y-6">
                                    <SummaryCard summary/>
                                    <CreateRequestForm refresh types/>
                                    <HistoryTable requests/>
                                </div>
                            }
                            .into_any(),
                            (Err(err), _, _) | (_, Err(err), _) | (_, _, Err(err)) => view! {
                                <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                    {err.to_string()}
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

/// Balance card: Disponible / Usados / Pendientes.
#[component]
fn SummaryCard(summary: LeaveSummary) -> impl IntoView {
    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <div class="grid grid-cols-3 gap-4 text-center">
                <div>
                    <div class="text-3xl font-bold text-blue-600">{summary.remaining_days}</div>
                    <div class="mt-1 text-sm text-slate-500">"Disponible"</div>
                </div>
                <div>
                    <div class="text-3xl font-semibold text-slate-700">{summary.used_days}</div>
                    <div class="mt-1 text-sm text-slate-500">"Usados"</div>
                </div>
                <div>
                    <div class="text-3xl font-semibold text-amber-600">{summary.pending_days}</div>
                    <div class="mt-1 text-sm text-slate-500">"Pendientes"</div>
                </div>
            </div>
            <p class="mt-4 text-xs text-slate-400">
                "Saldo del año: " {summary.entitlement_days} " días corridos."
            </p>
        </div>
    }
}

/// The create form; owns its action so a success can refresh the page data.
#[component]
fn CreateRequestForm(refresh: RwSignal<i64>, types: Vec<LeaveType>) -> impl IntoView {
    let create_action = ServerAction::<CreateLeaveRequest>::new();
    let create_value = create_action.value();

    // On success, bump `refresh` (the parent branch re-fetches) and clear
    // the value so the same result does not re-trigger.
    Effect::new(move |_| {
        if let Some(Ok(_)) = create_value.get() {
            create_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <h2 class="text-lg font-semibold mb-4">"Nueva solicitud"</h2>
            <ActionForm action=create_action>
                <div class="space-y-4">
                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                        <label class="block sm:col-span-2">
                            <span class="block text-sm font-medium text-slate-700 mb-1">"Tipo"</span>
                            <select name="input[leave_type_code]" class=FIELD_CLASS>
                                {types.iter().map(|t| view! {
                                    <option value=t.code.clone()>{t.name.clone()}</option>
                                }).collect_view()}
                            </select>
                        </label>
                        <label class="block">
                            <span class="block text-sm font-medium text-slate-700 mb-1">"Desde"</span>
                            <input name="input[start_date]" type="date" required=true class=FIELD_CLASS/>
                        </label>
                        <label class="block">
                            <span class="block text-sm font-medium text-slate-700 mb-1">"Hasta"</span>
                            <input name="input[end_date]" type="date" required=true class=FIELD_CLASS/>
                        </label>
                        <label class="block sm:col-span-2">
                            <span class="block text-sm font-medium text-slate-700 mb-1">"Motivo"</span>
                            <input name="input[reason]" class=FIELD_CLASS placeholder="Opcional"/>
                        </label>
                    </div>
                    <div class="flex flex-wrap items-center gap-3">
                        <button
                            type="submit"
                            class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                        >
                            "Enviar solicitud"
                        </button>
                        {move || match create_value.get() {
                            Some(Err(ref err)) => view! {
                                <span class="text-sm text-red-600">{err.to_string()}</span>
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

/// Own request history, newest first (server-ordered).
#[component]
fn HistoryTable(requests: Vec<LeaveRequestView>) -> impl IntoView {
    let empty = requests.is_empty();
    view! {
        <div class="rounded-xl border border-slate-200 bg-white">
            <div class="px-5 py-4 border-b border-slate-100">
                <h2 class="text-lg font-semibold">"Mi historial"</h2>
            </div>
            {if empty {
                view! {
                    <p class="px-5 py-4 text-sm text-slate-500">
                        "Todavía no pediste tiempo libre."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <div class="overflow-x-auto">
                        <table class="w-full text-sm">
                            <thead class="bg-slate-50 text-left text-slate-500">
                                <tr>
                                    <th class="px-4 py-3 font-medium">"Tipo"</th>
                                    <th class="px-4 py-3 font-medium">"Desde"</th>
                                    <th class="px-4 py-3 font-medium">"Hasta"</th>
                                    <th class="px-4 py-3 font-medium">"Días"</th>
                                    <th class="px-4 py-3 font-medium">"Estado"</th>
                                </tr>
                            </thead>
                            <tbody class="divide-y divide-slate-100">
                                <For each=move || requests.clone() key=|request| request.id let:request>
                                    {let (label, badge) = status_badge(&request.status);
                                    view! {
                                        <tr class="hover:bg-slate-50">
                                            <td class="px-4 py-3">
                                                <div class="font-medium">
                                                    {request.leave_type_name.clone()}
                                                </div>
                                                {request.reason.clone().map(|reason| view! {
                                                    <div class="text-slate-500">{reason}</div>
                                                })}
                                            </td>
                                            <td class="px-4 py-3">
                                                {request.start_date.format("%d/%m/%Y").to_string()}
                                            </td>
                                            <td class="px-4 py-3">
                                                {request.end_date.format("%d/%m/%Y").to_string()}
                                            </td>
                                            <td class="px-4 py-3">{request.days}</td>
                                            <td class="px-4 py-3">
                                                <span class=badge>{label}</span>
                                            </td>
                                        </tr>
                                    }}
                                </For>
                            </tbody>
                        </table>
                    </div>
                }
                .into_any()
            }}
        </div>
    }
}

/// Approval queue + team month view. Intended for admins and leaders;
/// employees reaching the URL see the role guard's error from the queue's
/// server function, while the month list below scopes to their own
/// absences by design.
#[component]
pub fn AprobacionesPage() -> impl IntoView {
    // Bumped by every row's decision: both resources re-fetch.
    let refresh = RwSignal::new(0i64);
    // "" means "the current month" until the server answers with options.
    let month = RwSignal::new(String::new());
    // Resources, not bare server-fn futures: the server streams their
    // values with the HTML, so the client hydrates the same content.
    let queue = Resource::new(move || refresh.get(), |_| pending_approvals());
    // `(requested month, (options, absences))`.
    let absences = Resource::new(
        move || (refresh.get(), month.get()),
        |(_, requested)| async move {
            let result = team_absences(requested.clone()).await;
            (requested, result)
        },
    );

    view! {
        <div class="max-w-4xl mx-auto space-y-8">
            <div>
                <h1 class="text-2xl font-bold">"Aprobaciones"</h1>
                <p class="mt-1 text-sm text-slate-500">
                    "Solicitudes pendientes de tu equipo y ausencias aprobadas del mes."
                </p>
            </div>

            // Pending queue (role-gated: employees get the guard's error).
            <Suspense fallback=move || {
                view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
            }>
                {move || {
                    Suspend::new(async move {
                        match queue.await {
                            Ok(queue) => view! { <ApprovalQueue queue refresh/> }.into_any(),
                            Err(err) => view! {
                                <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                    {err.to_string()}
                                </p>
                            }
                            .into_any(),
                        }
                    })
                    .into_any()
                }}
            </Suspense>

            // Approved absences of the month, grouped by day.
            <Suspense fallback=move || {
                view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
            }>
                {move || {
                    Suspend::new(async move {
                        let (requested, result) = absences.await;
                        match result {
                            Ok((months, absences)) => view! {
                                <TeamMonthView month months absences requested/>
                            }
                            .into_any(),
                            Err(err) => view! {
                                <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                    {err.to_string()}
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

/// The pending queue: one decision form per row.
#[component]
fn ApprovalQueue(queue: Vec<LeaveRequestView>, refresh: RwSignal<i64>) -> impl IntoView {
    let empty = queue.is_empty();
    view! {
        <section>
            <h2 class="text-lg font-semibold mb-3">"Solicitudes pendientes"</h2>
            {if empty {
                view! {
                    <p class="rounded-xl border border-slate-200 bg-white px-5 py-4 text-sm text-slate-500">
                        "No hay solicitudes pendientes."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="space-y-3">
                        <For each=move || queue.clone() key=|request| request.id let:request>
                            <ApprovalRow request refresh/>
                        </For>
                    </ul>
                }
                .into_any()
            }}
        </section>
    }
}

/// One pending request with its Aprobar / Rechazar form. The action lives
/// here so each row shows its own decision error (e.g. saldo insuficiente).
#[component]
fn ApprovalRow(request: LeaveRequestView, refresh: RwSignal<i64>) -> impl IntoView {
    let decide_action = ServerAction::<DecideLeave>::new();
    let decide_value = decide_action.value();

    // A resolved decision bumps `refresh`: the parent branch re-fetches and
    // this row (no longer pending) disappears. Errors keep the row in place.
    Effect::new(move |_| {
        if let Some(Ok(_)) = decide_value.get() {
            decide_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let id = request.id.to_string();
    let requester = request.requester_name.clone();
    let type_name = request.leave_type_name.clone();
    let range = format!(
        "{} al {}",
        request.start_date.format("%d/%m/%Y"),
        request.end_date.format("%d/%m/%Y"),
    );
    let days = request.days;
    let day_word = if days == 1 { "día" } else { "días" };
    let reason = request
        .reason
        .clone()
        .filter(|text| !text.trim().is_empty());

    view! {
        <li class="rounded-xl border border-slate-200 bg-white px-4 py-3">
            <div class="flex flex-col sm:flex-row sm:items-center gap-3">
                <div class="flex-1 min-w-0">
                    <div class="font-medium">{requester}</div>
                    <div class="text-sm text-slate-500">
                        {type_name} " · " {range} " · " {days} " " {day_word}
                    </div>
                    {reason.map(|text| view! {
                        <div class="text-sm text-slate-500 italic">{text}</div>
                    })}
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
            </div>
            {move || match decide_value.get() {
                Some(Err(ref err)) => view! {
                    <p class="mt-2 text-sm text-red-600">{err.to_string()}</p>
                }
                .into_any(),
                _ => ().into_any(),
            }}
        </li>
    }
}

/// The month picker plus the day-grouped absence list.
#[component]
fn TeamMonthView(
    month: RwSignal<String>,
    months: Vec<String>,
    absences: Vec<LeaveRequestView>,
    requested: String,
) -> impl IntoView {
    // The month actually shown: the requested one, or the current month
    // (first option) while the page is still on its initial "" value.
    let shown = if requested.is_empty() {
        months.first().cloned().unwrap_or_default()
    } else {
        requested
    };
    let groups = month_first_day(&shown)
        .and_then(|first| {
            month_last_day(first).and_then(|last| group_by_day(&absences, first, last))
        })
        .unwrap_or_default();
    let empty = groups.is_empty();

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <div class="flex flex-wrap items-center justify-between gap-3 mb-4">
                <h2 class="text-lg font-semibold">"Ausencias del equipo"</h2>
                <select
                    on:change=move |ev| month.set(event_target_value(&ev))
                    class="rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
                >
                    {months.iter().map(|option| view! {
                        <option value=option.clone() selected=*option == shown>
                            {option.clone()}
                        </option>
                    }).collect_view()}
                </select>
            </div>
            {if empty {
                view! {
                    <p class="text-sm text-slate-500">"Sin ausencias aprobadas este mes."</p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="space-y-3">
                        <For each=move || groups.clone() key=|(day, _)| *day let:group>
                            <li>
                                <div class="text-sm font-semibold text-slate-500">
                                    {group.0.format("%d/%m/%Y").to_string()}
                                </div>
                                <ul class="mt-1 space-y-1">
                                    {group.1.iter().map(|who| view! {
                                        <li class="text-sm text-slate-700">{who.clone()}</li>
                                    }).collect_view()}
                                </ul>
                            </li>
                        </For>
                    </ul>
                }
                .into_any()
            }}
        </div>
    }
}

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
    use chrono::Datelike;
    use chrono::{Days, Local, NaiveDate};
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
            hire_date: "2024-03-01".into(),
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

    /// Today's date (the balance math is per current year).
    fn today() -> NaiveDate {
        Local::now().date_naive()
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

        // The spec's exact case: 15 - 3 = 12.
        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, start.year())
            .await
            .unwrap();
        assert_eq!(summary.entitlement_days, 15, "default entitlement");
        assert_eq!(summary.used_days, 3);
        assert_eq!(summary.remaining_days, 12);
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

        // 14 vacation days already approved this year (Jan 2 through Jan 15),
        // against the default entitlement of 15.
        let year = today().year();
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
        .bind(NaiveDate::from_ymd_opt(year, 1, 2).unwrap())
        .bind(NaiveDate::from_ymd_opt(year, 1, 15).unwrap())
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

        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, start.year())
            .await
            .unwrap();
        assert_eq!(
            summary.used_days, 0,
            "non-deducting types must not consume balance"
        );
        assert_eq!(summary.remaining_days, summary.entitlement_days);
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
        let year = today().year();
        let jan = |d| NaiveDate::from_ymd_opt(year, 1, d).unwrap();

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
        .bind(year)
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

        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, year)
            .await
            .unwrap();
        assert_eq!(
            (
                summary.entitlement_days,
                summary.used_days,
                summary.pending_days,
                summary.remaining_days
            ),
            (15, 0, 0, 15),
            "B's rows must not touch A's balance"
        );

        // The approval balance check uses the same tenant-scoped numbers:
        // 14 days fit the default 15 (B's override of 5 would reject them).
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
        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, start.year())
            .await
            .unwrap();
        assert_eq!((summary.used_days, summary.remaining_days), (14, 1));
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
        let year = today().year();
        let day = |month, d| NaiveDate::from_ymd_opt(year, month, d).unwrap();
        let a_type = demo_vacation_type(&pool).await;

        // Two pending 10-day vacations: each fits the default 15 days on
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
            outcome::<()>(Err(leptos::prelude::ServerFnError::new(
                "Saldo insuficiente: la solicitud supera los días disponibles del año.",
            ))),
        ];
        outcomes.sort();
        expected.sort();
        assert_eq!(outcomes, expected, "exactly one approval lands");

        // The balance never goes below zero and the loser stays pending.
        let summary = ssr::summary(&pool, DEMO_ORG_ID, report, year)
            .await
            .unwrap();
        assert_eq!((summary.used_days, summary.remaining_days), (10, 5));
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

    /// The permission error `decide` returns to a caller without authority.
    fn denied() -> leptos::prelude::ServerFnError {
        leptos::prelude::ServerFnError::new("No tenés permisos para esta acción.")
    }
}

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

    require_user().await?;
    let pool = pool().await?;
    db::list_types(&pool).await
}

/// The signed-in employee's balance for the current year.
#[server]
pub async fn my_leave_summary() -> Result<LeaveSummary, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = db::linked_employee_id(&user)?;
    db::summary(&pool, employee_id, db::current_year()).await
}

/// The signed-in employee's own requests, newest first.
#[server]
pub async fn my_leave_requests() -> Result<Vec<LeaveRequestView>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = db::linked_employee_id(&user)?;
    db::list_own(&pool, employee_id).await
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
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The shared request SELECT: a request joined with its type and requester.
    /// Days are calendar days, both ends inclusive.
    const REQUEST_SELECT: &str = "\
        SELECT lr.id, lt.code AS leave_type_code, lt.name AS leave_type_name, \
               lt.deducts_balance, lr.start_date, lr.end_date, \
               (lr.end_date - lr.start_date + 1)::bigint AS days, \
               lr.reason, lr.status, e.id AS requester_id, \
               (e.first_name || ' ' || e.last_name) AS requester_name \
        FROM leave_requests lr \
        JOIN leave_types lt ON lt.id = lr.leave_type_id \
        JOIN employees e ON e.id = lr.employee_id";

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
            .ok_or_else(|| ServerFnError::new("Tu usuario no tiene un legajo asociado."))
    }

    /// The time-off type catalog ordered by name.
    pub async fn list_types(pool: &PgPool) -> Result<Vec<LeaveType>, ServerFnError> {
        let rows = sqlx::query_as::<_, LeaveType>(
            "SELECT id, code, name, deducts_balance FROM leave_types ORDER BY name",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The year's entitlement: the override row or the 15-day default.
    pub async fn entitlement(
        pool: &PgPool,
        employee_id: Uuid,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        let days: i64 = sqlx::query_scalar(
            "SELECT COALESCE(\
                 (SELECT days FROM leave_entitlements \
                  WHERE employee_id = $1 AND year = $2), 15)::bigint",
        )
        .bind(employee_id)
        .bind(year)
        .fetch_one(pool)
        .await?;
        Ok(days)
    }

    /// Days of requests with `status` whose type deducts and whose start
    /// falls in `year` (shared core of used/pending).
    async fn deducting_days(
        pool: &PgPool,
        employee_id: Uuid,
        status: &str,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        let days: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(lr.end_date - lr.start_date + 1), 0)::bigint \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id \
             WHERE lr.employee_id = $1 AND lr.status = $2 \
               AND lt.deducts_balance \
               AND EXTRACT(YEAR FROM lr.start_date) = $3",
        )
        .bind(employee_id)
        .bind(status)
        .bind(year)
        .fetch_one(pool)
        .await?;
        Ok(days)
    }

    /// Days approved this year (only deducting types count).
    pub async fn used_days(
        pool: &PgPool,
        employee_id: Uuid,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        deducting_days(pool, employee_id, "approved", year).await
    }

    /// Days pending this year (only deducting types count).
    pub async fn pending_days(
        pool: &PgPool,
        employee_id: Uuid,
        year: i32,
    ) -> Result<i64, ServerFnError> {
        deducting_days(pool, employee_id, "pending", year).await
    }

    /// The employee's balance for one year.
    pub async fn summary(
        pool: &PgPool,
        employee_id: Uuid,
        year: i32,
    ) -> Result<LeaveSummary, ServerFnError> {
        let entitlement_days = entitlement(pool, employee_id, year).await?;
        let used = used_days(pool, employee_id, year).await?;
        let pending = pending_days(pool, employee_id, year).await?;
        Ok(LeaveSummary {
            entitlement_days,
            used_days: used,
            pending_days: pending,
            remaining_days: entitlement_days - used,
        })
    }

    /// Validates input and inserts a PENDING request into `tenant_id`; the
    /// leave type is looked up in that tenant's catalog. Returns its id.
    pub async fn create(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
    ) -> Result<Uuid, ServerFnError> {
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
    /// check the yearly balance.
    pub async fn decide(
        pool: &PgPool,
        approver: &AuthUser,
        id: Uuid,
        approve: bool,
    ) -> Result<(), ServerFnError> {
        let row: Option<(NaiveDate, NaiveDate, bool, Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT lr.start_date, lr.end_date, lt.deducts_balance, \
                    e.id, e.manager_id \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id \
             JOIN employees e ON e.id = lr.employee_id \
             WHERE lr.id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?;
        let Some((start, end, deducts, requester_id, requester_manager)) = row else {
            return Err(ServerFnError::new("La solicitud no existe."));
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

        // Approving a deducting type must fit the year's remaining balance;
        // the request stays pending otherwise.
        if approve && deducts {
            let year = start.year();
            let used = used_days(pool, requester_id, year).await?;
            let entitlement = entitlement(pool, requester_id, year).await?;
            if used + days_between(start, end) > entitlement {
                return Err(ServerFnError::new(
                    "Saldo insuficiente: la solicitud supera los días disponibles del año.",
                ));
            }
        }

        sqlx::query(
            "UPDATE leave_requests \
             SET status = $1, approver_id = $2, decided_at = now() \
             WHERE id = $3",
        )
        .bind(if approve { "approved" } else { "rejected" })
        .bind(approver.id)
        .bind(id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The employee's own requests, newest first.
    pub async fn list_own(
        pool: &PgPool,
        employee_id: Uuid,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{REQUEST_SELECT} WHERE lr.employee_id = $1 \
             ORDER BY lr.created_at DESC"
        ))
        .bind(employee_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The approval queue: every pending request for admins, the caller's
    /// reports for anyone else (the server fn role-guards callers).
    pub async fn pending_queue(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Vec<LeaveRequestView>, ServerFnError> {
        if user.role == Role::Admin {
            let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
                "{REQUEST_SELECT} WHERE lr.status = 'pending' \
                 ORDER BY lr.created_at DESC"
            ))
            .fetch_all(pool)
            .await?;
            return Ok(rows);
        }
        // Non-admins only see their own reports; unlinked callers see nothing.
        let Some(manager_id) = user.employee_id else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query_as::<_, LeaveRequestView>(&format!(
            "{REQUEST_SELECT} WHERE lr.status = 'pending' AND e.manager_id = $1 \
             ORDER BY lr.created_at DESC"
        ))
        .bind(manager_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Approved absences overlapping the shown month, plus the selectable
    /// month options. Scope: admins see everyone, leaders their reports,
    /// employees themselves.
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
            Role::Leader => " AND e.manager_id = $3",
            Role::Employee => " AND lr.employee_id = $3",
        };
        let sql = format!(
            "{REQUEST_SELECT} \
             WHERE lr.status = 'approved' \
               AND lr.start_date <= $2 AND lr.end_date >= $1{scope_sql} \
             ORDER BY lr.start_date, e.last_name, e.first_name"
        );
        let mut query = sqlx::query_as::<_, LeaveRequestView>(&sql)
            .bind(first)
            .bind(last);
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
    // Bumped by the form after a successful create: the branch below
    // re-fetches the summary and history, and the form remounts cleared.
    let refresh = RwSignal::new(0i64);

    view! {
        <crate::auth::WithAuth>
            <div class="max-w-3xl mx-auto">
                <h1 class="text-2xl font-bold">"Vacaciones y permisos"</h1>
                <p class="mt-1 mb-4 text-sm text-slate-500">
                    "Pedí tiempo libre y seguí tu saldo de días corridos del año."
                </p>
                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let _version = refresh.get();
                        Suspend::new(async move {
                            let summary = my_leave_summary().await;
                            let types = leave_types().await;
                            let requests = my_leave_requests().await;
                            match (summary, types, requests) {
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
        </crate::auth::WithAuth>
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
    // Bumped by every row's decision: both sections re-fetch.
    let refresh = RwSignal::new(0i64);
    // "" means "the current month" until the server answers with options.
    let month = RwSignal::new(String::new());

    view! {
        <crate::auth::WithAuth>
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
                        let _version = refresh.get();
                        Suspend::new(async move {
                            match pending_approvals().await {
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
                        let _version = refresh.get();
                        let requested = month.get();
                        Suspend::new(async move {
                            match team_absences(requested.clone()).await {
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
        </crate::auth::WithAuth>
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
mod tests {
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
        let summary = ssr::summary(&pool, report, start.year()).await.unwrap();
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

        let summary = ssr::summary(&pool, report, start.year()).await.unwrap();
        assert_eq!(
            summary.used_days, 0,
            "non-deducting types must not consume balance"
        );
        assert_eq!(summary.remaining_days, summary.entitlement_days);
    }
}

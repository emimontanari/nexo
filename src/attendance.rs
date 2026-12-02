//! Control de asistencia + turnos: web clock in/out with the day state, the
//! own monthly history (per-employee for admins), and weekly shift
//! assignment from seeded templates.
//!
//! Every "today/month/week" boundary the UI needs is computed server-side
//! from the database clock (`CURRENT_DATE`/`now()`): the wasm build has no
//! reliable clock, so the server hands the views their date values.

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// One clock event as shown in lists (wall-clock time of the server).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct AttendanceEventView {
    pub event_time: NaiveDateTime,
    pub kind: String,
}

/// The employee's clock state for today: the day's events plus whether the
/// day is currently open (the last event of today is an `in`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClockState {
    pub today: NaiveDate,
    pub events: Vec<AttendanceEventView>,
    pub is_in: bool,
}

/// A shift template (seeded by migration 0006).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct ShiftTemplateView {
    pub id: Uuid,
    pub name: String,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
}

/// One employee's assigned shift on one date, as shown in the week view.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct ShiftAssignmentView {
    pub employee_id: Uuid,
    pub employee_name: String,
    pub date: NaiveDate,
    pub shift_id: Uuid,
    pub shift_name: String,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
}

/// An employee option for the assign form's `<select>`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct EmployeeOption {
    pub id: Uuid,
    pub name: String,
}

/// The signed-in employee's clock state of today.
#[server]
pub async fn my_clock_state() -> Result<ClockState, ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    db::current_state(&pool, employee_id).await
}

/// Registers a clock-in for the signed-in employee; rejected when the day
/// is already open (a double `in` never lands).
#[server]
pub async fn clock_in() -> Result<(), ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    db::clock_in_for(&pool, user.tenant_id, employee_id).await
}

/// Registers a clock-out for the signed-in employee; rejected when no open
/// day exists.
#[server]
pub async fn clock_out() -> Result<(), ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    db::clock_out_for(&pool, user.tenant_id, employee_id).await
}

/// The signed-in employee's events of a month ("YYYY-MM"; empty = the
/// current month), plus the selectable month options. The wasm client has
/// no reliable clock, so the server hands the `<select>` its values.
#[server]
pub async fn my_attendance(
    month: String,
) -> Result<(Vec<String>, Vec<AttendanceEventView>), ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
    let months = db::month_options(&pool).await?;
    let (first, last) = db::resolved_month(&pool, &month).await?;
    let events = db::month_events(&pool, employee_id, first, last).await?;
    Ok((months, events))
}

/// One employee's events of a month ("YYYY-MM"; empty = the current
/// month) — admin only.
#[server]
pub async fn employee_attendance(
    employee_id: String,
    month: String,
) -> Result<(Vec<String>, Vec<AttendanceEventView>), ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    let Some(employee_id) = Uuid::parse_str(employee_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let months = db::month_options(&pool).await?;
    let (first, last) = db::resolved_month(&pool, &month).await?;
    let events = db::month_events(&pool, employee_id, first, last).await?;
    Ok((months, events))
}

/// The shift template catalog, for the week legend and the assign form.
#[server]
pub async fn shift_templates() -> Result<Vec<ShiftTemplateView>, ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_user};

    require_user().await?;
    let pool = pool().await?;
    db::list_templates(&pool).await
}

/// Employees the caller may assign shifts to: everyone for admins, the
/// caller's reports for leaders. Employees are rejected by the role guard.
#[server]
pub async fn assignable_employees() -> Result<Vec<EmployeeOption>, ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let pool = pool().await?;
    db::assignable_for(&pool, &user).await
}

/// Assigns a shift template to an employee on a date. Admins assign anyone;
/// leaders only their own reports. Reassigning a day replaces its shift
/// (one shift per employee per day).
#[server]
pub async fn assign_shift(
    employee_id: String,
    date: String,
    shift_id: String,
) -> Result<(), ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let pool = pool().await?;
    let Some(employee_id) = Uuid::parse_str(employee_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let Some(shift_id) = Uuid::parse_str(shift_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let date = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| ServerFnError::new("La fecha debe ser AAAA-MM-DD."))?;
    db::assign(&pool, &user, employee_id, date, shift_id).await
}

/// The week's assignments from a start date (any date normalizes to its
/// Monday; empty = the current week), plus the week's boundary dates.
/// Scope: admins see everyone, leaders their reports, employees themselves.
#[server]
pub async fn team_week(
    start_date: String,
) -> Result<(NaiveDate, NaiveDate, Vec<ShiftAssignmentView>), ServerFnError> {
    use crate::attendance::ssr as db;
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let start = NaiveDate::parse_from_str(start_date.trim(), "%Y-%m-%d").ok();
    db::week_for(&pool, &user, start).await
}

// ---------------------------------------------------------------------------
// Shared view helpers (pure date/format logic; safe on the client too)
// ---------------------------------------------------------------------------

/// Groups clock events per calendar day, oldest day first. The SQL already
/// orders events within a day.
fn group_by_day(events: &[AttendanceEventView]) -> Vec<(NaiveDate, Vec<AttendanceEventView>)> {
    let mut grouped: BTreeMap<NaiveDate, Vec<AttendanceEventView>> = BTreeMap::new();
    for event in events {
        grouped
            .entry(event.event_time.date())
            .or_default()
            .push(event.clone());
    }
    grouped.into_iter().collect()
}

/// Spanish label + badge classes for a clock event kind.
fn kind_badge(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "in" => (
            "Entrada",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-green-100 text-green-700",
        ),
        "out" => (
            "Salida",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-slate-100 text-slate-600",
        ),
        _ => (
            "—",
            "rounded-full px-2 py-0.5 text-xs font-medium bg-slate-100 text-slate-600",
        ),
    }
}

/// Spanish weekday name for a date.
fn weekday_label(date: NaiveDate) -> &'static str {
    use chrono::Weekday;
    match date.weekday() {
        Weekday::Mon => "Lunes",
        Weekday::Tue => "Martes",
        Weekday::Wed => "Miércoles",
        Weekday::Thu => "Jueves",
        Weekday::Fri => "Viernes",
        Weekday::Sat => "Sábado",
        Weekday::Sun => "Domingo",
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
        AttendanceEventView, ClockState, EmployeeOption, ShiftAssignmentView, ShiftTemplateView,
    };
    use crate::auth::{AuthUser, Role};
    use chrono::{Datelike, Days, NaiveDate};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// Today's date straight from the database clock — the single source of
    /// truth for day boundaries (the wasm build has no clock at all).
    pub async fn db_today(pool: &PgPool) -> Result<NaiveDate, ServerFnError> {
        let (today,): (NaiveDate,) = sqlx::query_as("SELECT CURRENT_DATE")
            .fetch_one(pool)
            .await?;
        Ok(today)
    }

    /// The employee's clock state of today: the day's events plus whether
    /// the day is currently open (the last event of today is an `in`).
    pub async fn current_state(
        pool: &PgPool,
        employee_id: Uuid,
    ) -> Result<ClockState, ServerFnError> {
        let today = db_today(pool).await?;
        let events = sqlx::query_as::<_, AttendanceEventView>(
            "SELECT event_time::timestamp AS event_time, kind \
             FROM attendance_events \
             WHERE employee_id = $1 AND event_time::date = CURRENT_DATE \
             ORDER BY event_time",
        )
        .bind(employee_id)
        .fetch_all(pool)
        .await?;
        let is_in = events.last().is_some_and(|event| event.kind == "in");
        Ok(ClockState {
            today,
            events,
            is_in,
        })
    }

    /// Registers a clock-in (in `tenant_id`) with the database clock;
    /// rejected when the day is already open.
    pub async fn clock_in_for(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<(), ServerFnError> {
        let state = current_state(pool, employee_id).await?;
        if state.is_in {
            return Err(ServerFnError::new("Ya fichaste la entrada de hoy."));
        }
        sqlx::query(
            "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
             VALUES ($1, $2, now(), 'in')",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Registers a clock-out (in `tenant_id`) with the database clock;
    /// rejected when the day is not currently open.
    pub async fn clock_out_for(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<(), ServerFnError> {
        let state = current_state(pool, employee_id).await?;
        if !state.is_in {
            return Err(ServerFnError::new("Todavía no fichaste entrada hoy."));
        }
        sqlx::query(
            "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
             VALUES ($1, $2, now(), 'out')",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The selectable month options ("YYYY-MM"): the database clock's
    /// current month plus the two before it.
    pub async fn month_options(pool: &PgPool) -> Result<Vec<String>, ServerFnError> {
        let today = db_today(pool).await?;
        Ok((0..3)
            .filter_map(|back| {
                today
                    .checked_sub_months(chrono::Months::new(back))
                    .map(|date| date.format("%Y-%m").to_string())
            })
            .collect())
    }

    /// The (first, last) days of the requested "YYYY-MM" month; an empty or
    /// malformed month falls back to the database clock's current month.
    pub async fn resolved_month(
        pool: &PgPool,
        requested: &str,
    ) -> Result<(NaiveDate, NaiveDate), ServerFnError> {
        let today = db_today(pool).await?;
        let first = month_first_day(requested).unwrap_or(first_day_of_month(today));
        let last = month_last_day(first).unwrap_or(first);
        Ok((first, last))
    }

    /// One employee's events of a month, oldest first.
    pub async fn month_events(
        pool: &PgPool,
        employee_id: Uuid,
        first: NaiveDate,
        last: NaiveDate,
    ) -> Result<Vec<AttendanceEventView>, ServerFnError> {
        let rows = sqlx::query_as::<_, AttendanceEventView>(
            "SELECT event_time::timestamp AS event_time, kind \
             FROM attendance_events \
             WHERE employee_id = $1 AND event_time::date BETWEEN $2 AND $3 \
             ORDER BY event_time",
        )
        .bind(employee_id)
        .bind(first)
        .bind(last)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// The shift template catalog ordered by start time.
    pub async fn list_templates(pool: &PgPool) -> Result<Vec<ShiftTemplateView>, ServerFnError> {
        let rows = sqlx::query_as::<_, ShiftTemplateView>(
            "SELECT id, name, start_time, end_time FROM shifts \
             ORDER BY start_time, name",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Employees the caller may assign: everyone for admins, the caller's
    /// reports for anyone else (the server fn role-guards callers).
    pub async fn assignable_for(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Vec<EmployeeOption>, ServerFnError> {
        if user.role == Role::Admin {
            let rows = sqlx::query_as::<_, EmployeeOption>(
                "SELECT e.id, (e.first_name || ' ' || e.last_name) AS name \
                 FROM employees e ORDER BY e.last_name, e.first_name",
            )
            .fetch_all(pool)
            .await?;
            return Ok(rows);
        }
        // Non-admins only assign their own reports; unlinked callers see
        // no options.
        let Some(manager_id) = user.employee_id else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query_as::<_, EmployeeOption>(
            "SELECT e.id, (e.first_name || ' ' || e.last_name) AS name \
             FROM employees e WHERE e.manager_id = $1 \
             ORDER BY e.last_name, e.first_name",
        )
        .bind(manager_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Assigns a shift: admins assign anyone, everyone else must be the
    /// target's manager. Reassigning the same day replaces the shift (the
    /// UNIQUE (employee_id, date) constraint enforces one shift per day).
    pub async fn assign(
        pool: &PgPool,
        actor: &AuthUser,
        employee_id: Uuid,
        date: NaiveDate,
        shift_id: Uuid,
    ) -> Result<(), ServerFnError> {
        let row: Option<(Option<Uuid>,)> =
            sqlx::query_as("SELECT manager_id FROM employees WHERE id = $1")
                .bind(employee_id)
                .fetch_optional(pool)
                .await?;
        let Some((manager_id,)) = row else {
            return Err(ServerFnError::new("El legajo no existe."));
        };

        // Admins assign anyone; everyone else must manage the target
        // (a leader from another team is denied here).
        if actor.role != Role::Admin && actor.employee_id != manager_id {
            return Err(ServerFnError::new("No tenés permisos para esta acción."));
        }

        // The shift must exist in the actor's catalog (friendlier than the
        // FK error).
        let shift: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM shifts WHERE id = $1 AND tenant_id = $2")
                .bind(shift_id)
                .bind(actor.tenant_id)
                .fetch_optional(pool)
                .await?;
        if shift.is_none() {
            return Err(ServerFnError::new("Ese turno no existe."));
        }

        sqlx::query(
            "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (employee_id, date) DO UPDATE SET shift_id = EXCLUDED.shift_id",
        )
        .bind(actor.tenant_id)
        .bind(employee_id)
        .bind(date)
        .bind(shift_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The week's assignments from `start` (normalized to its Monday;
    /// `None` = the database clock's current week), plus the week's first
    /// and last day. Scope: admins see everyone, leaders their reports,
    /// employees themselves.
    pub async fn week_for(
        pool: &PgPool,
        user: &AuthUser,
        start: Option<NaiveDate>,
    ) -> Result<(NaiveDate, NaiveDate, Vec<ShiftAssignmentView>), ServerFnError> {
        let today = db_today(pool).await?;
        let first = monday_of(start.unwrap_or(today));
        let last = first.checked_add_days(Days::new(6)).unwrap_or(first);

        // Role scope: admins see everyone, leaders their reports, employees
        // themselves.
        let scope_sql = match user.role {
            Role::Admin => "",
            Role::Leader => " AND e.manager_id = $3",
            Role::Employee => " AND sa.employee_id = $3",
        };
        let sql = format!(
            "SELECT sa.employee_id, \
                    (e.first_name || ' ' || e.last_name) AS employee_name, \
                    sa.date, sa.shift_id, s.name AS shift_name, \
                    s.start_time, s.end_time \
             FROM shift_assignments sa \
             JOIN employees e ON e.id = sa.employee_id \
             JOIN shifts s ON s.id = sa.shift_id \
             WHERE sa.date BETWEEN $1 AND $2{scope_sql} \
             ORDER BY sa.date, e.last_name, e.first_name"
        );
        let mut query = sqlx::query_as::<_, ShiftAssignmentView>(&sql)
            .bind(first)
            .bind(last);
        if user.role != Role::Admin {
            let Some(linked) = user.employee_id else {
                return Ok((first, last, Vec::new()));
            };
            query = query.bind(linked);
        }
        let rows = query.fetch_all(pool).await?;
        Ok((first, last, rows))
    }

    /// The Monday of `date`'s week.
    fn monday_of(date: NaiveDate) -> NaiveDate {
        date.checked_sub_days(Days::new(date.weekday().num_days_from_monday() as u64))
            .unwrap_or(date)
    }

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

    /// The first day of `date`'s month.
    fn first_day_of_month(date: NaiveDate) -> NaiveDate {
        NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date)
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// Attendance page for every role: the day status with the single clock
/// button that applies, and the monthly history (admins may switch the
/// employee).
#[component]
pub fn AsistenciaPage() -> impl IntoView {
    // Bumped by the clock form: both branches below re-fetch.
    let refresh = RwSignal::new(0i64);
    // "" means "the current month" until the server answers with options.
    let month = RwSignal::new(String::new());
    // Admin-only: the employee whose history is shown ("" = own).
    let employee = RwSignal::new(String::new());

    view! {
        <crate::auth::WithAuth>
            <div class="max-w-3xl mx-auto space-y-8">
                <div>
                    <h1 class="text-2xl font-bold">"Asistencia"</h1>
                    <p class="mt-1 text-sm text-slate-500">
                        "Fichá tu entrada y salida del día y revisá el historial del mes."
                    </p>
                </div>

                // Day status + the single clock button that applies.
                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let _version = refresh.get();
                        Suspend::new(async move {
                            match my_clock_state().await {
                                Ok(state) => view! { <ClockCard state refresh/> }.into_any(),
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

                // Monthly history; admins additionally pick an employee.
                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let _version = refresh.get();
                        let month_req = month.get();
                        let employee_req = employee.get();
                        Suspend::new(async move {
                            // The employee picker only exists for admins.
                            let me = crate::auth::current_user().await.ok().flatten();
                            let is_admin =
                                me.is_some_and(|user| user.role == crate::auth::Role::Admin);
                            let options = if is_admin {
                                crate::employees::list_employees().await.ok().unwrap_or_default()
                            } else {
                                Vec::new()
                            };
                            // The admin's selected employee switches the
                            // history to that legajo; everyone sees their own.
                            let history = if is_admin && !employee_req.is_empty() {
                                employee_attendance(employee_req.clone(), month_req.clone()).await
                            } else {
                                my_attendance(month_req.clone()).await
                            };
                            match history {
                                Ok((months, events)) => view! {
                                    <HistoryCard
                                        month
                                        requested=month_req
                                        months
                                        events
                                        employee
                                        options
                                        selected=employee_req
                                    />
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

/// Day status card: "En jornada desde HH:MM" / "Fuera de jornada" with the
/// one clock button that applies (the two server actions are rendered
/// conditionally).
#[component]
fn ClockCard(state: ClockState, refresh: RwSignal<i64>) -> impl IntoView {
    let clock_in_action = ServerAction::<ClockIn>::new();
    let clock_out_action = ServerAction::<ClockOut>::new();
    let in_value = clock_in_action.value();
    let out_value = clock_out_action.value();

    // Either button's success re-fetches the day state: the parent branch
    // flips and this card remounts with the new status and button.
    Effect::new(move |_| {
        if let Some(Ok(_)) = in_value.get() {
            in_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
        if let Some(Ok(_)) = out_value.get() {
            out_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    // "En jornada desde HH:MM": the time of the day's last `in` event.
    let since = state
        .events
        .last()
        .filter(|event| event.kind == "in")
        .map(|event| event.event_time.format("%H:%M").to_string());
    let is_in = state.is_in;

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5 flex flex-col sm:flex-row sm:items-center justify-between gap-4">
            <div class="flex items-center gap-3">
                <span class=if is_in {
                    "h-3 w-3 rounded-full bg-green-500"
                } else {
                    "h-3 w-3 rounded-full bg-slate-300"
                }></span>
                <div>
                    <div class="font-semibold">
                        {if is_in {
                            format!("En jornada desde {}", since.unwrap_or_default())
                        } else {
                            "Fuera de jornada".to_string()
                        }}
                    </div>
                    <div class="text-sm text-slate-500">
                        {state.today.format("%d/%m/%Y").to_string()}
                    </div>
                </div>
            </div>
            <div class="flex flex-wrap items-center gap-3">
                {if is_in {
                    view! {
                        <ActionForm action=clock_out_action>
                            <button
                                type="submit"
                                class="rounded-lg bg-red-600 hover:bg-red-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                            >
                                "Fichar salida"
                            </button>
                        </ActionForm>
                    }
                    .into_any()
                } else {
                    view! {
                        <ActionForm action=clock_in_action>
                            <button
                                type="submit"
                                class="rounded-lg bg-green-600 hover:bg-green-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                            >
                                "Fichar entrada"
                            </button>
                        </ActionForm>
                    }
                    .into_any()
                }}
                {move || match (in_value.get(), out_value.get()) {
                    (Some(Err(ref err)), _) | (_, Some(Err(ref err))) => view! {
                        <span class="text-sm text-red-600">{err.to_string()}</span>
                    }
                    .into_any(),
                    _ => ().into_any(),
                }}
            </div>
        </div>
    }
}

/// The monthly history: month select, admin employee select, and the
/// day-grouped event list.
#[component]
fn HistoryCard(
    month: RwSignal<String>,
    requested: String,
    months: Vec<String>,
    events: Vec<AttendanceEventView>,
    employee: RwSignal<String>,
    options: Vec<crate::employees::Employee>,
    selected: String,
) -> impl IntoView {
    // The month actually shown: the requested one, or the current month
    // (first option) while the page is still on its initial "" value.
    let shown = if requested.is_empty() {
        months.first().cloned().unwrap_or_default()
    } else {
        requested
    };
    let groups = group_by_day(&events);
    let empty = groups.is_empty();
    let has_options = !options.is_empty();

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <div class="flex flex-wrap items-center justify-between gap-3 mb-4">
                <h2 class="text-lg font-semibold">"Historial del mes"</h2>
                <div class="flex flex-wrap gap-2">
                    {if has_options {
                        view! {
                            <select
                                on:change=move |ev| employee.set(event_target_value(&ev))
                                class=FIELD_CLASS
                            >
                                <option value="">"Mi historial"</option>
                                {options.iter().map(|person| view! {
                                    <option
                                        value=person.id.to_string()
                                        selected=person.id.to_string() == selected
                                    >
                                        {format!("{} {}", person.first_name, person.last_name)}
                                    </option>
                                }).collect_view()}
                            </select>
                        }
                        .into_any()
                    } else {
                        ().into_any()
                    }}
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
            </div>
            {if empty {
                view! {
                    <p class="text-sm text-slate-500">"Sin fichajes este mes."</p>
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
                                    {group.1.iter().map(|event| {
                                        let (label, badge) = kind_badge(&event.kind);
                                        view! {
                                            <li class="flex items-center gap-2 text-sm text-slate-700">
                                                <span class=badge>{label}</span>
                                                <span>{event.event_time.format("%H:%M").to_string()}</span>
                                            </li>
                                        }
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

/// Shifts page for every role: the week view of the team's assignments.
/// Admins and leaders additionally get the assign form; employees just
/// read their own week.
#[component]
pub fn TurnosPage() -> impl IntoView {
    // Bumped by the assign form: the week branch below re-fetches.
    let refresh = RwSignal::new(0i64);
    // "" means "the current week" until the server answers with boundaries.
    let week = RwSignal::new(String::new());

    view! {
        <crate::auth::WithAuth>
            <div class="max-w-4xl mx-auto space-y-8">
                <div>
                    <h1 class="text-2xl font-bold">"Turnos"</h1>
                    <p class="mt-1 text-sm text-slate-500">
                        "La semana del equipo: quién cubre cada turno, día por día."
                    </p>
                </div>

                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let _version = refresh.get();
                        let week_req = week.get();
                        Suspend::new(async move {
                            // The assign form exists only for admins/leaders.
                            let me = crate::auth::current_user().await.ok().flatten();
                            let can_assign = me.is_some_and(|user| {
                                user.role == crate::auth::Role::Admin
                                    || user.role == crate::auth::Role::Leader
                            });
                            let (assignable, templates) = if can_assign {
                                let people = assignable_employees().await.ok().unwrap_or_default();
                                let shifts = shift_templates().await.ok().unwrap_or_default();
                                (people, shifts)
                            } else {
                                (Vec::new(), Vec::new())
                            };
                            match team_week(week_req.clone()).await {
                                Ok((start, end, assignments)) => view! {
                                    <div class="space-y-8">
                                        <WeekView week start end assignments/>
                                        {if can_assign {
                                            view! { <AssignForm assignable templates start refresh/> }
                                                .into_any()
                                        } else {
                                            ().into_any()
                                        }}
                                    </div>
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

/// The week's day groups plus the week picker (a date input defaulting to
/// the shown week's Monday; the server normalizes any date to its Monday).
#[component]
fn WeekView(
    week: RwSignal<String>,
    start: NaiveDate,
    end: NaiveDate,
    assignments: Vec<ShiftAssignmentView>,
) -> impl IntoView {
    // The 7 days of the shown week; each day lists its assignments.
    let days: Vec<NaiveDate> = (0..7)
        .filter_map(|offset| start.checked_add_days(chrono::Days::new(offset)))
        .collect();
    let default_value = start.format("%Y-%m-%d").to_string();

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <div class="flex flex-wrap items-center justify-between gap-3 mb-4">
                <h2 class="text-lg font-semibold">
                    "Semana del " {start.format("%d/%m/%Y").to_string()} " al " {end.format("%d/%m/%Y").to_string()}
                </h2>
                <input
                    type="date"
                    value=default_value
                    on:change=move |ev| week.set(event_target_value(&ev))
                    class="rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
                />
            </div>
            <div class="space-y-3">
                <For each=move || days.clone() key=|day| *day let:day>
                    {let day_rows: Vec<ShiftAssignmentView> = assignments
                        .iter()
                        .filter(|assignment| assignment.date == day)
                        .cloned()
                        .collect();
                     view! {
                        <div class="rounded-lg border border-slate-100 bg-slate-50/50 px-4 py-3">
                            <div class="text-sm font-semibold text-slate-500">
                                {weekday_label(day)} " " {day.format("%d/%m/%Y").to_string()}
                            </div>
                            {if day_rows.is_empty() {
                                view! {
                                    <p class="mt-1 text-sm text-slate-400">"Sin asignaciones."</p>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <ul class="mt-1 space-y-1">
                                        {day_rows.iter().map(|assignment| view! {
                                            <li class="text-sm text-slate-700">
                                                <span class="font-medium">{assignment.employee_name.clone()}</span>
                                                " — " {assignment.shift_name.clone()}
                                                " (" {assignment.start_time.format("%H:%M").to_string()}
                                                " a " {assignment.end_time.format("%H:%M").to_string()} ")"
                                            </li>
                                        }).collect_view()}
                                    </ul>
                                }
                                .into_any()
                            }}
                        </div>
                     }}
                </For>
            </div>
        </div>
    }
}

/// The shift assignment form (admins and leaders only). The date defaults
/// to the shown week's Monday.
#[component]
fn AssignForm(
    assignable: Vec<EmployeeOption>,
    templates: Vec<ShiftTemplateView>,
    start: NaiveDate,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let assign_action = ServerAction::<AssignShift>::new();
    let assign_value = assign_action.value();

    // A successful assignment re-fetches the week; the value is cleared so
    // the same result does not re-trigger.
    Effect::new(move |_| {
        if let Some(Ok(_)) = assign_value.get() {
            assign_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let default_date = start.format("%Y-%m-%d").to_string();
    let empty = assignable.is_empty() || templates.is_empty();

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <h2 class="text-lg font-semibold mb-4">"Asignar turno"</h2>
            {if empty {
                view! {
                    <p class="text-sm text-slate-500">
                        "No hay colaboradores o turnos para asignar."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ActionForm action=assign_action>
                        <div class="grid grid-cols-1 sm:grid-cols-3 gap-4 items-end">
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">"Colaborador"</span>
                                <select name="employee_id" class=FIELD_CLASS>
                                    {assignable.iter().map(|person| view! {
                                        <option value=person.id.to_string()>{person.name.clone()}</option>
                                    }).collect_view()}
                                </select>
                            </label>
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">"Fecha"</span>
                                <input name="date" type="date" value=default_date.clone() required=true class=FIELD_CLASS/>
                            </label>
                            <label class="block">
                                <span class="block text-sm font-medium text-slate-700 mb-1">"Turno"</span>
                                <select name="shift_id" class=FIELD_CLASS>
                                    {templates.iter().map(|template| view! {
                                        <option value=template.id.to_string()>{template.name.clone()}</option>
                                    }).collect_view()}
                                </select>
                            </label>
                        </div>
                        <div class="mt-4 flex items-center gap-3">
                            <button
                                type="submit"
                                class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                            >
                                "Asignar"
                            </button>
                            {move || match assign_value.get() {
                                Some(Err(ref err)) => view! {
                                    <span class="text-sm text-red-600">{err.to_string()}</span>
                                }
                                .into_any(),
                                _ => ().into_any(),
                            }}
                        </div>
                    </ActionForm>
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
    use super::ssr;
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr as legajo;
    use crate::employees::EmployeeInput;
    use crate::tenant::DEMO_ORG_ID;
    use chrono::NaiveDate;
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

    /// Inserts a user (optionally linked to an employee) and returns the
    /// `AuthUser` the session resolver would produce, without HTTP.
    async fn seed_user(
        pool: &sqlx::PgPool,
        email: &str,
        role: Role,
        employee_id: Option<Uuid>,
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
            employee_id,
            employee_full_name: None,
        }
    }

    /// The id of a seeded shift template by name (migration 0006).
    async fn shift_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
        let (id,): (Uuid,) =
            sqlx::query_as("SELECT id FROM shifts WHERE tenant_id = $1 AND name = $2")
                .bind(DEMO_ORG_ID)
                .bind(name)
                .fetch_one(pool)
                .await
                .unwrap();
        id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn clock_in_then_out_is_valid(pool: sqlx::PgPool) {
        let employee = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();

        ssr::clock_in_for(&pool, DEMO_ORG_ID, employee)
            .await
            .unwrap();
        ssr::clock_out_for(&pool, DEMO_ORG_ID, employee)
            .await
            .unwrap();

        // Two events, in that order, with the right kinds.
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT kind FROM attendance_events WHERE employee_id = $1 \
             ORDER BY event_time",
        )
        .bind(employee)
        .fetch_all(&pool)
        .await
        .unwrap();
        let kinds: Vec<String> = rows.into_iter().map(|(kind,)| kind).collect();
        assert_eq!(kinds, vec!["in".to_string(), "out".to_string()]);

        // The day state reflects the closed day.
        let state = ssr::current_state(&pool, employee).await.unwrap();
        assert_eq!(state.events.len(), 2);
        assert!(!state.is_in, "after in -> out the day is closed");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn double_clock_in_rejected(pool: sqlx::PgPool) {
        let employee = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();

        ssr::clock_in_for(&pool, DEMO_ORG_ID, employee)
            .await
            .unwrap();

        // A second `in` while the day is open must be rejected…
        let second = ssr::clock_in_for(&pool, DEMO_ORG_ID, employee).await;
        assert!(second.is_err(), "a double clock-in must be rejected");

        // …and leave exactly one event behind.
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM attendance_events WHERE employee_id = $1")
                .bind(employee)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 1, "a rejected clock-in must not create a row");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn clock_out_without_open_day_rejected(pool: sqlx::PgPool) {
        let employee = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();

        // Clocking out with no prior `in` must be rejected…
        let result = ssr::clock_out_for(&pool, DEMO_ORG_ID, employee).await;
        assert!(
            result.is_err(),
            "clocking out without an open day must be rejected"
        );

        // …and leave no event behind.
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM attendance_events WHERE employee_id = $1")
                .bind(employee)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0, "a rejected clock-out must not create a row");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn one_shift_per_employee_per_day(pool: sqlx::PgPool) {
        let employee = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = seed_user(&pool, "paula@nexo.dev", Role::Admin, None).await;
        let date = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let manana = shift_id(&pool, "Mañana").await;
        let tarde = shift_id(&pool, "Tarde").await;

        ssr::assign(&pool, &admin, employee, date, manana)
            .await
            .unwrap();
        ssr::assign(&pool, &admin, employee, date, tarde)
            .await
            .unwrap();

        // Exactly one row, holding the LAST assigned shift.
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT shift_id FROM shift_assignments \
             WHERE employee_id = $1 AND date = $2",
        )
        .bind(employee)
        .bind(date)
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(rows.len(), 1, "reassigning a day must not duplicate rows");
        assert_eq!(
            rows[0].0, tarde,
            "the last assignment replaces the day's shift"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn leader_assigns_only_own_reports(pool: sqlx::PgPool) {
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
        let outsider = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "soto@nexo.dev", None),
        )
        .await
        .unwrap();

        let leader = seed_user(&pool, "diego-lider@nexo.dev", Role::Leader, Some(manager)).await;
        let admin = seed_user(&pool, "paula@nexo.dev", Role::Admin, None).await;

        let date = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let manana = shift_id(&pool, "Mañana").await;

        // A leader assigning outside their reporting line is denied…
        let denied = ssr::assign(&pool, &leader, outsider, date, manana).await;
        let message = denied
            .expect_err("a leader assigning a non-report must be denied")
            .to_string();
        assert!(
            message.contains("No tenés permisos"),
            "unexpected error: {message}"
        );

        // …and the denial leaves no row behind.
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM shift_assignments WHERE employee_id = $1")
                .bind(outsider)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(count, 0, "a denied assignment must not create a row");

        // …but their own report is assignable, and an admin assigns anyone.
        ssr::assign(&pool, &leader, report, date, manana)
            .await
            .unwrap();
        ssr::assign(&pool, &admin, outsider, date, manana)
            .await
            .unwrap();

        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shift_assignments")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(total, 2, "the leader's report and the admin's target");
    }
}

//! Data of the absences calendar (artboard
//! `design/vacaciones-humand/04-calendario.html`, issue #46): who is away
//! each day of a month.
//!
//! Scope and privacy (S6 and S7 of `odd/tasks/vacaciones-humand.md`) are
//! enforced HERE, on the server, before anything is serialized:
//!
//! - [`area_absences`] ("Mis vacaciones" → Calendario): only the people of
//!   the viewer's área (department) in the session's tenant; a viewer
//!   without an área gets only themselves. Other áreas are never sent.
//!   Every absence carries its status (requested or approved) for
//!   everyone in the área; its leave type ([`LeaveKind`]) only when the
//!   viewer may see it: their own, their direct reports' (leaders) and
//!   everyone's for admins.
//! - [`team_absence_calendar`] ("Gestión" → Calendario): the people the
//!   viewer manages (admins: the tenant), all with their type; employees
//!   get the role guard's error.
//!
//! Rejected requests never show; comments and request ids are never sent.
//! [`area_overlaps`] tells the request drawer who of the área already
//! asked for days in a range (names and counts, no types).

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ui::StatusTone;

/// The leave type of an absence, for viewers who may see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveKind {
    /// Catalog code of the leave type.
    pub code: String,
    /// Visible name of the leave type.
    pub name: String,
}

/// One approved or requested (pending) absence, by its real dates (the
/// month view clips them).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Absence {
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Still waiting for a decision ("Solicitada"); otherwise approved.
    pub pending: bool,
    /// `None`: the viewer may not see the type ("Ausente").
    pub kind: Option<LeaveKind>,
}

/// One row of the calendar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsentPerson {
    pub id: Uuid,
    pub name: String,
    /// Department, or position without one.
    pub area: String,
    /// The absences overlapping the month, by start date.
    pub absences: Vec<Absence>,
}

/// A month of the calendar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsenceCalendar {
    /// First day of the month shown.
    pub first: NaiveDate,
    /// The server's date (the browser has no reliable clock).
    pub today: NaiveDate,
    /// The viewer's área in the área scope (`None`: without one, or the
    /// team scope).
    pub area: Option<String>,
    /// Everyone in scope, by last and first name.
    pub people: Vec<AbsentPerson>,
    /// The company's blocked dates touching the month (S7 of
    /// `odd/tasks/politicas-empresa.md`), by start.
    #[serde(default)]
    pub blocked: Vec<crate::leaves::blocked::BlockedRange>,
    /// The company's holidays of the month (S8), by date.
    #[serde(default)]
    pub holidays: Vec<crate::leaves::holidays::Holiday>,
}

/// Who of the área already asked for days in a range (request drawer).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlapSummary {
    /// The range asked about, as the server read it.
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// The person asked about, as sent (empty: the viewer).
    pub person: String,
    /// Everyone else of the área with an overlapping request, by last and
    /// first name.
    pub names: Vec<String>,
    /// Overlapping approved requests.
    pub approved: u32,
    /// Overlapping requested (pending) requests.
    pub pending: u32,
}

/// Last day of the month that starts on `first`.
pub fn month_last(first: NaiveDate) -> NaiveDate {
    crate::leaves::month_last_day(first).unwrap_or(first)
}

/// The days of `absence` inside `[first, last]`, or `None` when it falls
/// outside.
pub fn clip(
    absence: &Absence,
    first: NaiveDate,
    last: NaiveDate,
) -> Option<(NaiveDate, NaiveDate)> {
    let start = absence.start.max(first);
    let end = absence.end.min(last);
    (start <= end).then_some((start, end))
}

/// Color of an absence, by its status for every viewer (S7): requested
/// (pending) in blue, approved in green. The leave type never colors a
/// bar; requested bars are also dashed, so color is not the only cue.
pub const fn status_tone(pending: bool) -> StatusTone {
    if pending {
        StatusTone::Info
    } else {
        StatusTone::Success
    }
}

/// The status of an absence as the calendar and its legend say it.
pub const fn status_label(pending: bool) -> &'static str {
    if pending {
        "Solicitada"
    } else {
        "Aprobada"
    }
}

/// Short code of a leave type for narrow bars and the legend: the
/// initials of a name of several words ("Permiso especial" → "PE"), the
/// first three letters of a single word ("Vacaciones" → "VAC").
pub fn short_code(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| w.chars().count() > 2)
        .collect();
    let code: String = if words.len() > 1 {
        words.iter().filter_map(|w| w.chars().next()).collect()
    } else {
        name.trim().chars().take(3).collect()
    };
    code.to_uppercase()
}

/// The área calendar of `month` ("YYYY-MM"; empty or malformed: the
/// current month): the active people of the viewer's área (without one:
/// only the viewer), each absence with its status and, where the viewer
/// may see it, its type.
#[server]
pub async fn area_absences(month: String) -> Result<AbsenceCalendar, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        // Today in the company's zone (S2 of `odd/tasks/zona-horaria-empresa.md`).
        let today = crate::leaves::clock::today(&pool, user.tenant_id).await?;
        ssr::calendar(&pool, &user, ssr::Scope::Area, &month, today).await
    };
    crate::leaves::failures::logged("area_absences", user.tenant_id, result.await)
}

/// Who of the área of `employee_id` (empty: the viewer; otherwise someone
/// the viewer manages, for "Solicitar por alguien") already has a pending
/// or approved request between `start` and `end` (ISO dates, inclusive).
/// Informational: it never blocks a request.
#[server]
pub async fn area_overlaps(
    start: String,
    end: String,
    employee_id: String,
) -> Result<OverlapSummary, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::overlaps(&pool, &user, &employee_id, &start, &end).await
    };
    crate::leaves::failures::logged("area_overlaps", user.tenant_id, result.await)
}

/// The team calendar of `month`: the people the viewer manages (admins:
/// the tenant), with full detail. Employees get the role guard's error.
#[server]
pub async fn team_absence_calendar(month: String) -> Result<AbsenceCalendar, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let result = async {
        let pool = pool().await?;
        // Today in the company's zone (S2 of `odd/tasks/zona-horaria-empresa.md`).
        let today = crate::leaves::clock::today(&pool, user.tenant_id).await?;
        ssr::calendar(&pool, &user, ssr::Scope::Team, &month, today).await
    };
    crate::leaves::failures::logged("team_absence_calendar", user.tenant_id, result.await)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{month_last, Absence, AbsenceCalendar, AbsentPerson, LeaveKind, OverlapSummary};
    use crate::auth::{AuthUser, Role};
    use chrono::{Datelike, NaiveDate};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// Who the calendar lists.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Scope {
        /// The viewer's área ("Mis vacaciones").
        Area,
        /// The people the viewer manages ("Gestión").
        Team,
    }

    /// `(id, name, área, manager)` of a listed person.
    type Person = (Uuid, String, String, Option<Uuid>);
    /// `(department id, department name)` of an área.
    type Area = (Uuid, String);
    /// `(employee, start, end, status, type code, type name)`.
    type Row = (Uuid, NaiveDate, NaiveDate, String, String, String);

    /// The calendar of `month` for `user` in `scope`.
    pub async fn calendar(
        pool: &PgPool,
        user: &AuthUser,
        scope: Scope,
        month: &str,
        today: NaiveDate,
    ) -> Result<AbsenceCalendar, ServerFnError> {
        let first = crate::leaves::month_first_day(month)
            .unwrap_or_else(|| today.with_day(1).unwrap_or(today));
        let last = month_last(first);
        let area = match (scope, user.employee_id) {
            (Scope::Area, Some(me)) => area_of(pool, user.tenant_id, me).await?,
            _ => None,
        };
        let people = people(pool, user, scope, area.as_ref().map(|a| a.0)).await?;
        let ids: Vec<Uuid> = people.iter().map(|p| p.0).collect();
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT lr.employee_id, lr.start_date, lr.end_date, lr.status, lt.code, lt.name \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             WHERE lr.tenant_id = $1 AND lr.employee_id = ANY($2) \
               AND lr.status IN ('approved', 'pending') \
               AND lr.start_date <= $4 AND lr.end_date >= $3 \
             ORDER BY lr.start_date, lr.end_date",
        )
        .bind(user.tenant_id)
        .bind(&ids)
        .bind(first)
        .bind(last)
        .fetch_all(pool)
        .await?;
        let people = people
            .into_iter()
            .map(|(id, name, area, manager)| {
                let full = sees_detail(user, scope, id, manager);
                let absences = rows
                    .iter()
                    .filter(|row| row.0 == id)
                    .map(|(_, start, end, status, code, type_name)| Absence {
                        start: *start,
                        end: *end,
                        // S7: the status goes to everyone in the área.
                        pending: status == "pending",
                        kind: full.then(|| LeaveKind {
                            code: code.clone(),
                            name: type_name.clone(),
                        }),
                    })
                    .collect();
                AbsentPerson {
                    id,
                    name,
                    area,
                    absences,
                }
            })
            .collect();
        let mut conn = pool.acquire().await?;
        let blocked = crate::leaves::blocked::ssr::blocked_ranges(
            &mut conn,
            user.tenant_id,
            Some(first),
            Some(last),
        )
        .await?;
        let holidays =
            crate::leaves::holidays::ssr::between(&mut conn, user.tenant_id, first, last).await?;
        Ok(AbsenceCalendar {
            first,
            today,
            area: area.map(|a| a.1),
            people,
            blocked,
            holidays,
        })
    }

    /// Who of the área of `person` (empty: `user` themselves; otherwise
    /// someone `user` manages) has a pending or approved request between
    /// `start` and `end`, both inclusive. Without an área (or a legajo)
    /// nobody; the person asked about is never counted.
    pub async fn overlaps(
        pool: &PgPool,
        user: &AuthUser,
        person: &str,
        start: &str,
        end: &str,
    ) -> Result<OverlapSummary, ServerFnError> {
        let target = target(pool, user, person).await?;
        let (from, to) = range(start, end)?;
        let mut summary = OverlapSummary {
            start: from,
            end: to,
            person: person.to_owned(),
            names: Vec::new(),
            approved: 0,
            pending: 0,
        };
        let Some(target) = target else {
            return Ok(summary);
        };
        let Some((area, _)) = area_of(pool, user.tenant_id, target).await? else {
            return Ok(summary);
        };
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, (e.first_name || ' ' || e.last_name), lr.status \
             FROM leave_requests lr \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             WHERE lr.tenant_id = $1 AND e.department_id = $2 AND e.status = 'active' \
               AND e.id <> $3 AND lr.status IN ('approved', 'pending') \
               AND lr.start_date <= $5 AND lr.end_date >= $4 \
             ORDER BY e.last_name, e.first_name, e.id, lr.start_date",
        )
        .bind(user.tenant_id)
        .bind(area)
        .bind(target)
        .bind(from)
        .bind(to)
        .fetch_all(pool)
        .await?;
        let mut last = None;
        for (id, name, status) in rows {
            if status == "pending" {
                summary.pending += 1;
            } else {
                summary.approved += 1;
            }
            // Rows come grouped by person: one name each.
            if last != Some(id) {
                last = Some(id);
                summary.names.push(name);
            }
        }
        Ok(summary)
    }

    /// The legajo a drawer question is about: `user`'s own for an empty
    /// `person` (`None` without one), otherwise someone `user` manages
    /// ([`managed`]). Shared by the overlaps and the área quota (S6 of
    /// `odd/tasks/politicas-empresa.md`).
    pub async fn target(
        pool: &PgPool,
        user: &AuthUser,
        person: &str,
    ) -> Result<Option<Uuid>, ServerFnError> {
        if person.trim().is_empty() {
            Ok(user.employee_id)
        } else {
            Ok(Some(managed(pool, user, person).await?))
        }
    }

    /// The ISO dates `start` and `end`, in order.
    pub fn range(start: &str, end: &str) -> Result<(NaiveDate, NaiveDate), ServerFnError> {
        let parse = |value: &str| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok();
        match (parse(start), parse(end)) {
            (Some(from), Some(to)) if from <= to => Ok((from, to)),
            _ => Err(ServerFnError::new("Elegí fechas válidas.")),
        }
    }

    /// The legajo `person` when `user` manages it (leaders: their reports;
    /// admins: the tenant), the scope of "Solicitar por alguien"
    /// ([`super::super::team::ssr::create_for`]); anyone else, an employee
    /// asking or a malformed id gets the permission error.
    async fn managed(pool: &PgPool, user: &AuthUser, person: &str) -> Result<Uuid, ServerFnError> {
        let denied = || ServerFnError::new("No tenés permisos para esta acción.");
        if !matches!(user.role, Role::Admin | Role::Leader) {
            return Err(denied());
        }
        let id = Uuid::parse_str(person.trim()).map_err(|_| denied())?;
        let people = super::super::team::ssr::managed_people(pool, user).await?;
        people
            .iter()
            .any(|p| p.0 == id)
            .then_some(id)
            .ok_or_else(denied)
    }

    /// The área (department) of the legajo `employee` of `tenant`, if any.
    async fn area_of(
        pool: &PgPool,
        tenant: Uuid,
        employee: Uuid,
    ) -> Result<Option<Area>, ServerFnError> {
        let row = sqlx::query_as::<_, Area>(
            "SELECT d.id, d.name FROM employees e \
             JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.id = $2",
        )
        .bind(tenant)
        .bind(employee)
        .fetch_optional(pool)
        .await?;
        Ok(row)
    }

    /// S6: the leave type of `person`'s absences is for admins, the person
    /// themselves and their manager. The team scope only lists people the
    /// viewer manages.
    fn sees_detail(user: &AuthUser, scope: Scope, person: Uuid, manager: Option<Uuid>) -> bool {
        scope == Scope::Team
            || user.role == Role::Admin
            || user
                .employee_id
                .is_some_and(|me| me == person || Some(me) == manager)
    }

    /// The people `scope` lists for `user`: the active people of `area` in
    /// the tenant, or only `user` without an área (área scope), or those
    /// `user` manages (team, the scope of the rest of Gestión:
    /// [`super::super::team::ssr::managed_people`]).
    async fn people(
        pool: &PgPool,
        user: &AuthUser,
        scope: Scope,
        area: Option<Uuid>,
    ) -> Result<Vec<Person>, ServerFnError> {
        if scope == Scope::Team {
            let managed = super::super::team::ssr::managed_people(pool, user).await?;
            return Ok(managed
                .into_iter()
                .map(|(id, name, _email, area)| (id, name, area, None))
                .collect());
        }
        let Some(me) = user.employee_id else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query_as::<_, Person>(
            "SELECT e.id, (e.first_name || ' ' || e.last_name), \
                    COALESCE(d.name, e.position), e.manager_id \
             FROM employees e \
             LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.status = 'active' \
               AND (e.id = $2 OR ($3::uuid IS NOT NULL AND e.department_id = $3)) \
             ORDER BY e.last_name, e.first_name",
        )
        .bind(user.tenant_id)
        .bind(me)
        .bind(area)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }
}

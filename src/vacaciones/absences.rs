//! Data of the absences calendar (artboard
//! `design/vacaciones-humand/04-calendario.html`, issue #46): who is away
//! each day of a month.
//!
//! Privacy (S6 of `odd/tasks/vacaciones-humand.md`) is enforced HERE, on
//! the server, before anything is serialized: an absence carries its
//! [`AbsenceDetail`] (leave type, approved or "en proceso") only when the
//! viewer may see it: their own absences, their direct reports' (leaders)
//! and everyone's for admins. Anyone else's absence goes out as a bare
//! date range ("Ausente"), approved ones only, with no type, status,
//! comment or request id.
//!
//! Two scopes:
//! - [`company_absences`] ("Mis vacaciones" → Calendario): everyone active
//!   in the session's tenant, under the rule above.
//! - [`team_absence_calendar`] ("Gestión" → Calendario): the people the
//!   viewer manages (admins: the tenant), all with detail; employees get
//!   the role guard's error.

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ui::StatusTone;

/// What the viewer may know about an absence besides its dates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsenceDetail {
    /// Catalog code of the leave type.
    pub code: String,
    /// Visible name of the leave type.
    pub name: String,
    /// Still waiting for a decision ("En proceso").
    pub pending: bool,
}

/// One approved or pending request, by its real dates (the month view
/// clips them).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Absence {
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// `None`: the viewer only learns that the person is away ("Ausente").
    pub detail: Option<AbsenceDetail>,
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
    /// Everyone in scope, by last and first name.
    pub people: Vec<AbsentPerson>,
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

/// Color of a leave type: the seeded types keep a fixed one, any other
/// type of the tenant gets one of the palette from its code. Neutral is
/// reserved for "Ausente".
pub fn type_tone(code: &str) -> StatusTone {
    const PALETTE: [StatusTone; 5] = [
        StatusTone::Done,
        StatusTone::Success,
        StatusTone::Info,
        StatusTone::Warning,
        StatusTone::Danger,
    ];
    match code {
        "vacaciones" => StatusTone::Info,
        "enfermedad" => StatusTone::Danger,
        "permiso" => StatusTone::Warning,
        other => {
            let sum = other
                .bytes()
                .fold(0usize, |acc, b| acc.wrapping_add(b as usize));
            PALETTE[sum % PALETTE.len()]
        }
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

/// The company calendar of `month` ("YYYY-MM"; empty or malformed: the
/// current month): everyone active in the tenant, with detail only where
/// the viewer may see it.
#[server]
pub async fn company_absences(month: String) -> Result<AbsenceCalendar, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let today = chrono::Local::now().date_naive();
    ssr::calendar(&pool, &user, ssr::Scope::Company, &month, today).await
}

/// The team calendar of `month`: the people the viewer manages (admins:
/// the tenant), with full detail. Employees get the role guard's error.
#[server]
pub async fn team_absence_calendar(month: String) -> Result<AbsenceCalendar, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let pool = pool().await?;
    let today = chrono::Local::now().date_naive();
    ssr::calendar(&pool, &user, ssr::Scope::Team, &month, today).await
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{month_last, Absence, AbsenceCalendar, AbsenceDetail, AbsentPerson};
    use crate::auth::{AuthUser, Role};
    use chrono::{Datelike, NaiveDate};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// Who the calendar lists.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Scope {
        /// Everyone active in the tenant ("Mis vacaciones").
        Company,
        /// The people the viewer manages ("Gestión").
        Team,
    }

    /// `(id, name, área, manager)` of a listed person.
    type Person = (Uuid, String, String, Option<Uuid>);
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
        let people = people(pool, user, scope).await?;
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
                    .filter_map(|(_, start, end, status, code, type_name)| {
                        let pending = status == "pending";
                        // Without detail only approved absences go out,
                        // so not even the status is revealed.
                        if !full && pending {
                            return None;
                        }
                        Some(Absence {
                            start: *start,
                            end: *end,
                            detail: full.then(|| AbsenceDetail {
                                code: code.clone(),
                                name: type_name.clone(),
                                pending,
                            }),
                        })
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
        Ok(AbsenceCalendar {
            first,
            today,
            people,
        })
    }

    /// S6: the leave type and status of `person`'s absences are for
    /// admins, the person themselves and their manager. The team scope
    /// only lists people the viewer manages.
    fn sees_detail(user: &AuthUser, scope: Scope, person: Uuid, manager: Option<Uuid>) -> bool {
        scope == Scope::Team
            || user.role == Role::Admin
            || user
                .employee_id
                .is_some_and(|me| me == person || Some(me) == manager)
    }

    /// The people `scope` lists for `user`: the tenant's active employees
    /// (company), or those `user` manages (team, the scope of the rest of
    /// Gestión: [`super::super::team::ssr::managed_people`]).
    async fn people(
        pool: &PgPool,
        user: &AuthUser,
        scope: Scope,
    ) -> Result<Vec<Person>, ServerFnError> {
        if scope == Scope::Team {
            let managed = super::super::team::ssr::managed_people(pool, user).await?;
            return Ok(managed
                .into_iter()
                .map(|(id, name, _email, area)| (id, name, area, None))
                .collect());
        }
        let rows = sqlx::query_as::<_, Person>(
            "SELECT e.id, (e.first_name || ' ' || e.last_name), \
                    COALESCE(d.name, e.position), e.manager_id \
             FROM employees e \
             LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.status = 'active' \
             ORDER BY e.last_name, e.first_name",
        )
        .bind(user.tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }
}

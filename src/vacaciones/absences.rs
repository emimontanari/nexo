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
//!   viewer manages (admins: the tenant, or one área of it they pick),
//!   all with their type; employees get the role guard's error. A leader's
//!   área choice is ignored: they always get the people they lead.
//!
//! Rejected requests never show and comments are never sent. A request's
//! id travels only where the viewer may open its detail
//! ([`super::detail`]): their own, their reports' (leaders) and any
//! (admins). With the área's cap (S6 of `odd/tasks/politicas-empresa.md`)
//! the month carries how many of the listed people are away each day
//! ([`DailyQuota`]); every month carries who of them is away today and
//! this week ([`AwaySummary`]), by the company's clock.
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
    /// The request, only when the viewer may open its detail.
    #[serde(default)]
    pub request: Option<Uuid>,
}

/// An option of the admin's área selector (Gestión).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaChoice {
    /// The department; `None`: the whole company.
    pub id: Option<Uuid>,
    pub name: String,
    /// Its active people.
    pub people: u32,
}

/// The área's cap and how many of the listed people are away (pending or
/// approved) each day of the month, the first day first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyQuota {
    pub max: u32,
    pub daily: Vec<u32>,
}

/// Who of the listed people is away (pending or approved) today and in
/// today's week (Monday to Sunday), by name; whatever month is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwaySummary {
    pub today: Vec<String>,
    pub week: Vec<String>,
}

/// Whose leave types the viewer sees in the calendar (its privacy line).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeVisibility {
    /// Only their own.
    #[default]
    Own,
    /// Their own and their reports'.
    OwnAndReports,
    /// Everyone listed.
    Everyone,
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
    /// The admin's área options in Gestión (the whole company first);
    /// empty for everyone else.
    #[serde(default)]
    pub areas: Vec<AreaChoice>,
    /// The área chosen among [`Self::areas`] (`None`: the whole company).
    #[serde(default)]
    pub area_id: Option<Uuid>,
    /// Only when the list is one área with a cap.
    #[serde(default)]
    pub quota: Option<DailyQuota>,
    #[serde(default)]
    pub away: AwaySummary,
    #[serde(default)]
    pub visibility: TypeVisibility,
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

    // `vacaciones.ver_area`, checked by the calendar with the grants.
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

    // `vacaciones.ver_area` for one's own, `vacaciones.solicitar_por_otro`
    // for someone else: checked by [`ssr::overlaps`] with the grants.
    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::overlaps(&pool, &user, &employee_id, &start, &end).await
    };
    crate::leaves::failures::logged("area_overlaps", user.tenant_id, result.await)
}

/// The team calendar of `month`: the team of the viewer
/// (`vacaciones.ver_equipo`; admins: the tenant, or the department `area`
/// when they pick one; leaders: their reports, whatever `area` says), with
/// full detail. Anyone else gets the permission error.
#[server]
pub async fn team_absence_calendar(
    month: String,
    #[server(default)] area: String,
) -> Result<AbsenceCalendar, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        // Today in the company's zone (S2 of `odd/tasks/zona-horaria-empresa.md`).
        let today = crate::leaves::clock::today(&pool, user.tenant_id).await?;
        ssr::calendar_in(&pool, &user, ssr::Scope::Team, &month, today, &area).await
    };
    crate::leaves::failures::logged("team_absence_calendar", user.tenant_id, result.await)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        month_last, Absence, AbsenceCalendar, AbsentPerson, AreaChoice, AwaySummary, DailyQuota,
        LeaveKind, OverlapSummary, TypeVisibility,
    };
    use crate::auth::AuthUser;
    use crate::permissions::ssr::{resolve, Grants, Target};
    use crate::permissions::Permission;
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
    /// `(department id, department name, cap)` of an área.
    type Area = (Uuid, String, Option<i32>);
    /// `(request, employee, start, end, status, type code, type name)`.
    type Row = (Uuid, Uuid, NaiveDate, NaiveDate, String, String, String);

    /// The calendar of `month` for `user` in `scope`, without an área
    /// choice ([`calendar_in`]).
    pub async fn calendar(
        pool: &PgPool,
        user: &AuthUser,
        scope: Scope,
        month: &str,
        today: NaiveDate,
    ) -> Result<AbsenceCalendar, ServerFnError> {
        calendar_in(pool, user, scope, month, today, "").await
    }

    /// The pending and approved requests of `ids` touching `from`–`to`.
    async fn requests(
        pool: &PgPool,
        tenant: Uuid,
        ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<Row>, ServerFnError> {
        Ok(sqlx::query_as(
            "SELECT lr.id, lr.employee_id, lr.start_date, lr.end_date, lr.status, lt.code, \
                    lt.name \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             WHERE lr.tenant_id = $1 AND lr.employee_id = ANY($2) \
               AND lr.status IN ('approved', 'pending') \
               AND lr.start_date <= $4 AND lr.end_date >= $3 \
             ORDER BY lr.start_date, lr.end_date",
        )
        .bind(tenant)
        .bind(ids)
        .bind(from)
        .bind(to)
        .fetch_all(pool)
        .await?)
    }

    /// `(person, start, end)` of `rows`, the input of the quota count.
    fn spans(rows: &[Row]) -> Vec<(Uuid, NaiveDate, NaiveDate)> {
        rows.iter().map(|row| (row.1, row.2, row.3)).collect()
    }

    /// The names of `people` with a request of `spans` touching
    /// `from`–`to`, in the order of `people`.
    fn away_between(
        people: &[Person],
        spans: &[(Uuid, NaiveDate, NaiveDate)],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Vec<String> {
        people
            .iter()
            .filter(|p| {
                spans
                    .iter()
                    .any(|(who, start, end)| *who == p.0 && *start <= to && *end >= from)
            })
            .map(|p| p.1.clone())
            .collect()
    }

    /// The calendar of `month` for `user` in `scope`: the área's asks
    /// `vacaciones.ver_area` (an account without a legajo sees nobody, as
    /// before), the team's `vacaciones.ver_equipo` (the grants are resolved
    /// here, once). `area` (a department id) only counts for an admin in
    /// the team scope; a malformed or unknown one is refused, and anyone
    /// else's is ignored.
    pub async fn calendar_in(
        pool: &PgPool,
        user: &AuthUser,
        scope: Scope,
        month: &str,
        today: NaiveDate,
        area: &str,
    ) -> Result<AbsenceCalendar, ServerFnError> {
        let grants = resolve(pool, user).await?;
        match scope {
            Scope::Area => grants.check_own(Permission::LeaveArea)?,
            Scope::Team => grants.check(Permission::LeaveTeam)?,
        }
        let first = crate::leaves::month_first_day(month)
            .unwrap_or_else(|| today.with_day(1).unwrap_or(today));
        let last = month_last(first);
        let admin_team = scope == Scope::Team && grants.can(Permission::LeaveTeam, Target::Company);
        let area = match (scope, user.employee_id) {
            (Scope::Area, Some(me)) => area_of(pool, user.tenant_id, me).await?,
            (Scope::Team, _) if admin_team && !area.trim().is_empty() => {
                Some(department(pool, user.tenant_id, area).await?)
            }
            _ => None,
        };
        let people = people(pool, user, &grants, scope, area.as_ref().map(|a| a.0)).await?;
        let ids: Vec<Uuid> = people.iter().map(|p| p.0).collect();
        let rows = requests(pool, user.tenant_id, &ids, first, last).await?;
        // The área's cap counts the listed people (the área itself).
        let quota = area.as_ref().and_then(|a| a.2).map(|max| DailyQuota {
            max: u32::try_from(max).unwrap_or_default(),
            daily: crate::leaves::quota::away_per_day(first, last, &spans(&rows)),
        });
        let monday = today - chrono::Days::new(u64::from(today.weekday().num_days_from_monday()));
        let sunday = monday + chrono::Days::new(6);
        let week = spans(&requests(pool, user.tenant_id, &ids, monday, sunday).await?);
        let away = AwaySummary {
            today: away_between(&people, &week, today, today),
            week: away_between(&people, &week, monday, sunday),
        };
        // As [`sees_detail`] decides: everyone, or one's own plus the
        // listed people one leads.
        let leads = people
            .iter()
            .any(|p| sees_detail(user, &grants, scope, p.0) && user.employee_id != Some(p.0));
        let admin = grants.can(Permission::LeaveTeam, Target::Company);
        let visibility = match scope {
            Scope::Team => TypeVisibility::Everyone,
            _ if admin => TypeVisibility::Everyone,
            _ if leads => TypeVisibility::OwnAndReports,
            _ => TypeVisibility::Own,
        };
        let people = people
            .into_iter()
            .map(|(id, name, area, _manager)| {
                let full = sees_detail(user, &grants, scope, id);
                // Who may open the detail ([`super::super::detail`]): one's
                // own, and the team's (`vacaciones.ver_equipo`).
                let opens = full
                    && (user.employee_id == Some(id)
                        || grants.can(Permission::LeaveTeam, Target::People(&[id])));
                let absences = rows
                    .iter()
                    .filter(|row| row.1 == id)
                    .map(
                        |(request, _, start, end, status, code, type_name)| Absence {
                            start: *start,
                            end: *end,
                            // S7: the status goes to everyone in the área.
                            pending: status == "pending",
                            kind: full.then(|| LeaveKind {
                                code: code.clone(),
                                name: type_name.clone(),
                            }),
                            request: opens.then_some(*request),
                        },
                    )
                    .collect();
                AbsentPerson {
                    id,
                    name,
                    area,
                    absences,
                }
            })
            .collect();
        let areas = if admin_team {
            area_choices(pool, user.tenant_id).await?
        } else {
            Vec::new()
        };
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
            area_id: area.as_ref().filter(|_| admin_team).map(|a| a.0),
            area: area.map(|a| a.1),
            people,
            blocked,
            holidays,
            areas,
            quota,
            away,
            visibility,
        })
    }

    /// The admin's options: the whole company, then every department of
    /// `tenant` by name, each with its active people.
    async fn area_choices(pool: &PgPool, tenant: Uuid) -> Result<Vec<AreaChoice>, ServerFnError> {
        let company: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM employees WHERE tenant_id = $1 AND status = 'active'",
        )
        .bind(tenant)
        .fetch_one(pool)
        .await?;
        let rows: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT d.id, d.name, COUNT(e.id) FILTER (WHERE e.status = 'active') \
             FROM departments d \
             LEFT JOIN employees e ON e.department_id = d.id AND e.tenant_id = d.tenant_id \
             WHERE d.tenant_id = $1 GROUP BY d.id, d.name ORDER BY d.name, d.id",
        )
        .bind(tenant)
        .fetch_all(pool)
        .await?;
        let count = |n: i64| u32::try_from(n).unwrap_or_default();
        let mut choices = vec![AreaChoice {
            id: None,
            name: "Toda la empresa".to_owned(),
            people: count(company),
        }];
        choices.extend(rows.into_iter().map(|(id, name, people)| AreaChoice {
            id: Some(id),
            name,
            people: count(people),
        }));
        Ok(choices)
    }

    /// The department `raw` of `tenant`; a malformed or unknown id (or
    /// another tenant's) gets the same error.
    async fn department(pool: &PgPool, tenant: Uuid, raw: &str) -> Result<Area, ServerFnError> {
        let missing = || ServerFnError::new("No encontramos esa área.");
        let id = Uuid::parse_str(raw.trim()).map_err(|_| missing())?;
        sqlx::query_as::<_, Area>(
            "SELECT id, name, max_absent FROM departments WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(missing)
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
        let grants = resolve(pool, user).await?;
        // One's own (no one named, or one's own id): `vacaciones.ver_area`.
        let own = person.trim().is_empty()
            || Uuid::parse_str(person.trim()).is_ok_and(|id| Some(id) == user.employee_id);
        let target = if own {
            grants.check_own(Permission::LeaveArea)?;
            user.employee_id
        } else {
            target(pool, user, &grants, person).await?
        };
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
        let Some((area, ..)) = area_of(pool, user.tenant_id, target).await? else {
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
    /// `person` (`None` without one), otherwise someone `user` requests for
    /// with `grants` ([`managed`]). Shared by the overlaps and the área
    /// quota (S6 of `odd/tasks/politicas-empresa.md`).
    pub async fn target(
        pool: &PgPool,
        user: &AuthUser,
        grants: &Grants,
        person: &str,
    ) -> Result<Option<Uuid>, ServerFnError> {
        if person.trim().is_empty() {
            Ok(user.employee_id)
        } else {
            Ok(Some(managed(pool, user.tenant_id, grants, person).await?))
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

    /// The legajo `person` when `grants` request on their behalf
    /// (`vacaciones.solicitar_por_otro`: a leader's active reports, the
    /// tenant's active people for an admin), the scope of "Solicitar por
    /// alguien" ([`super::super::team::ssr::create_for`]); anyone else,
    /// someone without the permission or a malformed id gets the permission
    /// error.
    async fn managed(
        pool: &PgPool,
        tenant: Uuid,
        grants: &Grants,
        person: &str,
    ) -> Result<Uuid, ServerFnError> {
        let denied = || ServerFnError::new("No tenés permisos para esta acción.");
        grants.check(Permission::LeaveOnBehalf)?;
        let id = Uuid::parse_str(person.trim()).map_err(|_| denied())?;
        let scope = grants.people(Permission::LeaveOnBehalf);
        let people = super::super::team::ssr::people_in(pool, tenant, scope).await?;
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
            "SELECT d.id, d.name, d.max_absent FROM employees e \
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
    /// themselves and their leader (`vacaciones.ver_equipo` over them). The
    /// team scope only lists the viewer's team.
    fn sees_detail(user: &AuthUser, grants: &Grants, scope: Scope, person: Uuid) -> bool {
        scope == Scope::Team
            || user.employee_id == Some(person)
            || grants.can(Permission::LeaveTeam, Target::People(&[person]))
    }

    /// The people `scope` lists for `user`: the active people of `area` in
    /// the tenant, or only `user` without an área (área scope), or those
    /// `user` reads (team, `vacaciones.ver_equipo`, the scope of the rest of
    /// Gestión: [`super::super::team::ssr::people_in`]), or the active people
    /// of the área an admin picked (team with `area`, checked by the caller).
    async fn people(
        pool: &PgPool,
        user: &AuthUser,
        grants: &Grants,
        scope: Scope,
        area: Option<Uuid>,
    ) -> Result<Vec<Person>, ServerFnError> {
        let me = match (scope, area) {
            (Scope::Team, None) => {
                let team = grants.people(Permission::LeaveTeam);
                let managed =
                    super::super::team::ssr::people_in(pool, user.tenant_id, team).await?;
                return Ok(managed
                    .into_iter()
                    .map(|(id, name, _email, area)| (id, name, area, None))
                    .collect());
            }
            (Scope::Team, Some(_)) => None,
            (Scope::Area, _) if user.employee_id.is_none() => return Ok(Vec::new()),
            (Scope::Area, _) => user.employee_id,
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

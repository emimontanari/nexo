//! Control horario (S5, S6 and S16 of `odd/tasks/asistencia.md`, T6): the
//! team's table at `/panel/control-horario`, laid out after
//! `design/control-horario/01-colaboradores-diario.html`, `02-filtros.html`
//! and `03-semanal.html`.
//!
//! Who sees it: RR.HH. (admin) every legajo of the company and a leader
//! their direct reports, never themselves (the schedule's own team rule,
//! [`crate::turnos::assignment::ssr::people`]); a collaborator has no entry
//! in the navigation and is refused by the page and by its endpoint.
//!
//! A person's day is computed on the server, in ONE place ([`ssr::report_at`]
//! with the rules of [`rules`]), for every period: diario (the company's
//! today by default), semanal, mensual and personalizado (up to
//! [`MAX_CUSTOM_DAYS`] days). Scheduled is the published schedule of the day
//! ([`crate::turnos::assignment::ssr::published`]), worked is the Reloj's
//! own math over the person's marks ([`crate::attendance::marks`]), and the
//! incidents and today's state follow [`rules`]. The whole range of every
//! visible person is read with a fixed number of queries
//! ([`ssr::report_at`] says which), never one per person or per day.
//!
//! The period, the filters and the search live in the URL ([`filters`]), so
//! a reload shows the same table. The collaborator and área filters narrow
//! the reader's scope on the server (they can never widen it); the state,
//! incident and search filters narrow the rows the server sent.
//!
//! Not here yet (T7 and T8, and their controls are not shown until then):
//! the "Aprobaciones" tab, a row's "Editar" and "Ver hoja de marcaje", the
//! download of a report and "Generar reportes".

use chrono::{Datelike, Days, NaiveDate};
use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::attendance::marks::Mark;
use crate::turnos::schedule::SchedulePerson;

pub mod filters;
pub mod page;
pub mod rules;

pub use page::ControlHorarioPage;
pub use rules::{Incident, Presence};

#[cfg(all(test, feature = "ssr"))]
mod page_tests;
#[cfg(all(test, feature = "ssr"))]
mod tests;

/// The refusal of a reader who may not see the time control.
pub const DENIED: &str = "No tenés permisos para esta acción.";
/// A custom range that ends before it starts.
pub const RANGE_BACKWARDS: &str = "La fecha de inicio no puede ser posterior a la de fin.";
/// A custom range longer than [`MAX_CUSTOM_DAYS`].
pub const RANGE_TOO_LONG: &str = "El período personalizado puede tener hasta 31 días.";
/// The longest custom range, in days: the longest month, so any month (or
/// any 30-day stretch of payroll) fits in one range, and what the server
/// computes for a request stays bounded by the monthly view.
pub const MAX_CUSTOM_DAYS: i64 = 31;

/// The span of days the table shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Period {
    #[default]
    Daily,
    Weekly,
    Monthly,
    Custom,
}

impl Period {
    /// Every period, in the selector's order.
    pub const ALL: [Period; 4] = [
        Period::Daily,
        Period::Weekly,
        Period::Monthly,
        Period::Custom,
    ];

    /// Its value in the URL.
    pub const fn slug(self) -> &'static str {
        match self {
            Period::Daily => "diario",
            Period::Weekly => "semanal",
            Period::Monthly => "mensual",
            Period::Custom => "personalizado",
        }
    }

    /// The period of a URL value; anything else is the daily one.
    pub fn parse(raw: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|period| period.slug() == raw.trim())
            .unwrap_or_default()
    }

    /// What the selector says.
    pub const fn label(self) -> &'static str {
        match self {
            Period::Daily => "Diario",
            Period::Weekly => "Semanal",
            Period::Monthly => "Mensual",
            Period::Custom => "Personalizado",
        }
    }
}

/// What the page asks for: the period and the filters the server applies.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ControlInput {
    /// [`Period::slug`]; empty is the daily view.
    #[serde(default)]
    pub period: String,
    /// A day of the period (`AAAA-MM-DD`); empty is the company's today.
    #[serde(default)]
    pub date: String,
    /// First and last day of a custom period (`AAAA-MM-DD`).
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    /// Only these legajos (of the reader's scope).
    #[serde(default)]
    pub people: Vec<String>,
    /// Only people of these áreas (of the reader's scope).
    #[serde(default)]
    pub areas: Vec<String>,
}

/// The period of `input` with its first and last day, "today" being the
/// company's `today`; or the message of what is wrong with it.
pub fn resolve_period(
    input: &ControlInput,
    today: NaiveDate,
) -> Result<(Period, NaiveDate, NaiveDate), &'static str> {
    use crate::turnos::schedule::{month_bounds, parse_date, week_of};
    let period = Period::parse(&input.period);
    let anchor = match input.date.trim() {
        "" => today,
        raw => parse_date(raw)?,
    };
    let (start, end) = match period {
        Period::Daily => (anchor, anchor),
        Period::Weekly => week_of(anchor),
        Period::Monthly => month_bounds(anchor.year(), anchor.month()).unwrap_or((anchor, anchor)),
        Period::Custom => {
            let bound = |raw: &str| match raw.trim() {
                "" => Ok(anchor),
                raw => parse_date(raw),
            };
            let (start, end) = (bound(&input.from)?, bound(&input.to)?);
            if start > end {
                return Err(RANGE_BACKWARDS);
            }
            if (end - start).num_days() + 1 > MAX_CUSTOM_DAYS {
                return Err(RANGE_TOO_LONG);
            }
            (start, end)
        }
    };
    Ok((period, start, end))
}

/// One shift of the scheduled day, as the open row shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledShift {
    pub name: String,
    /// "09:00 a 13:00 y 14:00 a 18:00".
    pub ranges: String,
    pub minutes: i64,
    /// The "Plantilla de turnos" it comes from, when a pattern put it there.
    pub pattern: Option<String>,
}

/// One run of the clock on the day: its marks in order, and whether it is
/// still open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunLine {
    pub marks: Vec<Mark>,
    pub open: bool,
}

/// The day of the daily view: what was scheduled and the punches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayLine {
    pub date: NaiveDate,
    /// The published shifts of the day, in order.
    pub shifts: Vec<ScheduledShift>,
    /// A rest day.
    pub rest: bool,
    /// The company holiday's name, when the day is one.
    pub holiday: Option<String>,
    /// An approved leave covers the day.
    pub leave: bool,
    /// The runs that start on the day, in order.
    pub runs: Vec<RunLine>,
}

/// How many days of the period carry an incident.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentCount {
    pub incident: Incident,
    pub days: u32,
}

/// One person's row: the totals of the period and, in the daily view, the
/// day itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonLine {
    pub person: SchedulePerson,
    pub scheduled_minutes: i64,
    pub worked_minutes: i64,
    /// Every incident of the period with its number of days, in order.
    pub incidents: Vec<IncidentCount>,
    /// Today's state: only in the daily view of the company's today.
    pub state: Option<Presence>,
    /// The day: only in the daily view.
    pub day: Option<DayLine>,
}

impl PersonLine {
    /// Worked minus scheduled, in minutes.
    pub fn difference(&self) -> i64 {
        self.worked_minutes - self.scheduled_minutes
    }

    /// Whether any day of the period carries `incident`.
    pub fn has(&self, incident: Incident) -> bool {
        self.incidents
            .iter()
            .any(|count| count.incident == incident)
    }
}

/// The table of a period for the people the reader may see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlReport {
    pub period: Period,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// The company's today.
    pub today: NaiveDate,
    /// Everybody the reader may see, whatever the filters (what the filter
    /// panel offers).
    pub scope: Vec<SchedulePerson>,
    /// The people the collaborator and área filters keep, in display order.
    pub rows: Vec<PersonLine>,
}

impl ControlReport {
    /// The day before the period, and the one after, by one period.
    pub fn neighbours(&self) -> (NaiveDate, NaiveDate) {
        let length = (self.end - self.start).num_days() + 1;
        let step = |forward: bool| match self.period {
            Period::Monthly => {
                let months = chrono::Months::new(1);
                if forward {
                    self.start.checked_add_months(months)
                } else {
                    self.start.checked_sub_months(months)
                }
            }
            _ => {
                let days = Days::new(length.max(1) as u64);
                if forward {
                    self.start.checked_add_days(days)
                } else {
                    self.start.checked_sub_days(days)
                }
            }
        };
        (
            step(false).unwrap_or(self.start),
            step(true).unwrap_or(self.start),
        )
    }
}

/// The ids of `raw` that are ids, each one once.
pub fn ids_of(raw: &[String]) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = Vec::new();
    for id in raw
        .iter()
        .filter_map(|raw| Uuid::parse_str(raw.trim()).ok())
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

// ---------------------------------------------------------------------------
// The server function
// ---------------------------------------------------------------------------

/// The table of the period `input` asks for, for the people the caller may
/// see (RR.HH. everybody, a leader their direct reports). Refused to a
/// collaborator.
#[server(input = Json)]
pub async fn time_control(input: ControlInput) -> Result<ControlReport, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::report(&pool, &user, &input).await
    };
    crate::leaves::failures::masked("time_control", user.tenant_id, result.await)
}

/// The database side of [`time_control`].
#[cfg(feature = "ssr")]
pub mod ssr {
    use std::collections::{BTreeMap, HashSet};

    use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::rules::{self, Day, Incident};
    use super::{
        ids_of, resolve_period, ControlInput, ControlReport, DayLine, IncidentCount, Period,
        PersonLine, RunLine, ScheduledShift, DENIED,
    };
    use crate::attendance::clock::ssr::{complete_local_runs, local_marks_of};
    use crate::attendance::marks::Mark;
    use crate::auth::{AuthUser, Role};
    use crate::turnos::assignment::ssr::{people, published, View};
    use crate::turnos::schedule::{DaySchedule, RuleOrigin, SchedulePerson};

    /// [`report_at`] now.
    pub async fn report(
        pool: &PgPool,
        user: &AuthUser,
        input: &ControlInput,
    ) -> Result<ControlReport, ServerFnError> {
        report_at(pool, user, input, Utc::now()).await
    }

    /// The table of `input` for `user` as of the instant `now` (a test fixes
    /// it): "today" and the wall clock the rules read are `now` in the
    /// company's zone.
    ///
    /// Queries, whatever the number of people and days: the company's zone
    /// (one, plus one to check the zone's name the first time a process
    /// sees it), the wall clock at `now` (one), the reader's people (one),
    /// the published schedule of the range (manual entries, old roster rows,
    /// pattern assignments, the days of those patterns when there are any,
    /// holidays and approved leaves: five or six) and the marks of the range
    /// (one, plus at most one for still-open runs that reach beyond the
    /// window). When filters leave nobody, only the zone, clock and people
    /// are read.
    pub async fn report_at(
        pool: &PgPool,
        user: &AuthUser,
        input: &ControlInput,
        now: DateTime<Utc>,
    ) -> Result<ControlReport, ServerFnError> {
        let view = match user.role {
            Role::Employee => return Err(ServerFnError::new(DENIED)),
            Role::Admin | Role::Leader => View::of(user),
        };
        let tenant_id = user.tenant_id;
        let zone = crate::leaves::clock::time_zone(pool, tenant_id).await?;
        let local_now: NaiveDateTime =
            sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)::timestamp")
                .bind(now)
                .bind(&zone)
                .fetch_one(pool)
                .await?;
        let today = local_now.date();
        let (period, start, end) = resolve_period(input, today).map_err(ServerFnError::new)?;
        let scope = people(pool, tenant_id, view).await?;
        let (wanted, areas) = (ids_of(&input.people), ids_of(&input.areas));
        let kept: Vec<&SchedulePerson> = scope
            .iter()
            .filter(|person| wanted.is_empty() || wanted.contains(&person.id))
            .filter(|person| {
                areas.is_empty() || person.area_id.is_some_and(|area| areas.contains(&area))
            })
            .collect();
        let ids: Vec<Uuid> = kept.iter().map(|person| person.id).collect();
        let mut rows = Vec::with_capacity(ids.len());
        if !ids.is_empty() {
            let schedule = published(pool, tenant_id, &ids, start, end).await?;
            // The day before brings the runs that began then (a night in
            // course today); the day after, the exits of the last day's
            // night runs.
            let (from, to) = (
                start.pred_opt().unwrap_or(start),
                end.succ_opt().unwrap_or(end),
            );
            let mut conn = pool.acquire().await?;
            let mut marks = local_marks_of(&mut conn, tenant_id, &ids, from, to, &zone).await?;
            if to < today {
                complete_local_runs(&mut conn, tenant_id, &mut marks, to, &zone, now).await?;
            }
            drop(conn);
            let mut days: BTreeMap<Uuid, Vec<&DaySchedule>> = BTreeMap::new();
            for day in &schedule.days {
                days.entry(day.employee_id).or_default().push(day);
            }
            for person in kept {
                rows.push(line(
                    person,
                    days.get(&person.id).map(Vec::as_slice).unwrap_or_default(),
                    marks.get(&person.id).map(Vec::as_slice).unwrap_or_default(),
                    &schedule.leaves,
                    Judging {
                        period,
                        today,
                        now: local_now,
                    },
                ));
            }
        }
        Ok(ControlReport {
            period,
            start,
            end,
            today,
            scope,
            rows,
        })
    }

    /// What every day of a report is judged with.
    #[derive(Clone, Copy)]
    struct Judging {
        period: Period,
        today: NaiveDate,
        now: NaiveDateTime,
    }

    /// One person's row from their published days, their marks (oldest
    /// first) and the approved leaves.
    fn line(
        person: &SchedulePerson,
        days: &[&DaySchedule],
        marks: &[Mark],
        leaves: &HashSet<(Uuid, NaiveDate)>,
        judging: Judging,
    ) -> PersonLine {
        let runs = rules::runs(marks);
        let latest_open = runs.last().is_some_and(|run| rules::is_open(run));
        let mut by_day: BTreeMap<NaiveDate, Vec<&[Mark]>> = BTreeMap::new();
        for run in &runs {
            if let Some(entry) = run.first() {
                by_day.entry(entry.at.date()).or_default().push(run);
            }
        }
        let mut row = PersonLine {
            person: person.clone(),
            scheduled_minutes: 0,
            worked_minutes: 0,
            incidents: Vec::new(),
            state: None,
            day: None,
        };
        let mut counts: BTreeMap<Incident, u32> = BTreeMap::new();
        for schedule in days {
            let day_runs = by_day
                .get(&schedule.date)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let day = Day {
                schedule,
                on_leave: leaves.contains(&(person.id, schedule.date)),
                runs: day_runs,
            };
            let outcome = rules::evaluate(&day, judging.today, judging.now);
            row.scheduled_minutes += outcome.scheduled_minutes;
            row.worked_minutes += outcome.worked_minutes;
            for incident in outcome.incidents {
                *counts.entry(incident).or_default() += 1;
            }
            if judging.period == Period::Daily {
                row.state =
                    (schedule.date == judging.today).then(|| rules::presence(&day, latest_open));
                row.day = Some(day_line(&day));
            }
        }
        row.incidents = counts
            .into_iter()
            .map(|(incident, days)| IncidentCount { incident, days })
            .collect();
        row
    }

    /// The day of the daily view.
    fn day_line(day: &Day<'_>) -> DayLine {
        let schedule = day.schedule;
        let shifts = schedule
            .shifts
            .iter()
            .map(|shift| ScheduledShift {
                name: shift.name.clone(),
                ranges: shift.ranges.label(),
                minutes: shift.minutes(),
                pattern: schedule.rules.iter().find_map(|rule| match &rule.origin {
                    RuleOrigin::Pattern { name, .. }
                        if rule.shift.as_ref().is_some_and(|own| own.id == shift.id) =>
                    {
                        Some(name.clone())
                    }
                    _ => None,
                }),
            })
            .collect();
        DayLine {
            date: schedule.date,
            shifts,
            rest: schedule.rest,
            holiday: schedule.holiday.clone(),
            leave: day.on_leave,
            runs: day
                .runs
                .iter()
                .map(|run| RunLine {
                    marks: run.to_vec(),
                    open: rules::is_open(run),
                })
                .collect(),
        }
    }
}

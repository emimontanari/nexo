//! The URL of `/panel/control-horario` (artboards `01-colaboradores-diario`
//! and `02-filtros`): the period, the filters and the search, so a reload or
//! a shared link shows the same table. Every parameter is present only when
//! it is not the default:
//!
//! - `periodo` (`semanal`, `mensual`, `personalizado`; without it, diario),
//!   `fecha` (a day of the period; without it the company's today, never the
//!   browser's), and `desde` / `hasta` for a custom period;
//! - `estados` and `incidencias` (comma-separated values of
//!   [`Presence::slug`] and [`Incident::slug`]);
//! - `personas` and `areas` (comma-separated ids);
//! - `buscar` (the search by name);
//! - `persona` (the timesheet's person, [`SHEET_HREF`]: the same period and
//!   incidents, for one person).
//!
//! The period and the collaborator and área filters go to the server
//! ([`Query::input`]); the states, the incidents and the search narrow the
//! rows it sent ([`Query::keeps`]). The states only apply to the daily view
//! of today, the one view that has a state.

use chrono::NaiveDate;
use leptos_router::params::ParamsMap;
use uuid::Uuid;

use super::timesheet::SheetInput;
use super::{ControlInput, ControlReport, Incident, Period, PersonLine, Presence, Window};

/// The page.
pub const PAGE_HREF: &str = "/panel/control-horario";
/// The timesheet of one person.
pub const SHEET_HREF: &str = "/panel/control-horario/hoja";
const PERSON: &str = "persona";
const PERIOD: &str = "periodo";
const DATE: &str = "fecha";
const FROM: &str = "desde";
const TO: &str = "hasta";
const STATES: &str = "estados";
const INCIDENTS: &str = "incidencias";
const PEOPLE: &str = "personas";
const AREAS: &str = "areas";
const SEARCH: &str = "buscar";

/// Everything the URL says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub period: Period,
    /// `AAAA-MM-DD`, as it came (the server checks it).
    pub date: String,
    pub from: String,
    pub to: String,
    pub states: Vec<Presence>,
    pub incidents: Vec<Incident>,
    pub people: Vec<Uuid>,
    pub areas: Vec<Uuid>,
    pub search: String,
    /// The timesheet's person: with one, the query is the timesheet's.
    pub person: Option<Uuid>,
}

/// The comma-separated values of `key` that `parse` accepts, each once.
fn list<T: PartialEq>(query: &ParamsMap, key: &str, parse: impl Fn(&str) -> Option<T>) -> Vec<T> {
    let mut values: Vec<T> = Vec::new();
    for value in query
        .get_str(key)
        .unwrap_or_default()
        .split(',')
        .filter_map(&parse)
    {
        if !values.contains(&value) {
            values.push(value);
        }
    }
    values
}

/// `value` for a URL: letters, digits, `-`, `.`, `_`, `~` and `,` as they
/// are, every other byte percent-encoded.
pub(super) fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b',' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

fn joined<T>(values: &[T], text: impl Fn(&T) -> String) -> String {
    values.iter().map(text).collect::<Vec<_>>().join(",")
}

impl Query {
    /// The query of the page's URL.
    pub fn from_params(query: &ParamsMap) -> Self {
        let text = |key: &str| query.get_str(key).unwrap_or_default().trim().to_owned();
        Self {
            period: Period::parse(&text(PERIOD)),
            date: text(DATE),
            from: text(FROM),
            to: text(TO),
            states: list(query, STATES, Presence::parse),
            incidents: list(query, INCIDENTS, Incident::parse),
            people: list(query, PEOPLE, |raw| Uuid::parse_str(raw.trim()).ok()),
            areas: list(query, AREAS, |raw| Uuid::parse_str(raw.trim()).ok()),
            search: query.get_str(SEARCH).unwrap_or_default().to_owned(),
            person: query
                .get_str(PERSON)
                .and_then(|raw| Uuid::parse_str(raw.trim()).ok()),
        }
    }

    /// The parameters of the URL, in a fixed order, the defaults left out.
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(person) = self.person {
            pairs.push((PERSON, person.to_string()));
        }
        if self.period != Period::Daily {
            pairs.push((PERIOD, self.period.slug().to_owned()));
        }
        for (key, value) in [(DATE, &self.date), (FROM, &self.from), (TO, &self.to)] {
            if !value.is_empty() {
                pairs.push((key, value.clone()));
            }
        }
        if !self.states.is_empty() {
            pairs.push((STATES, joined(&self.states, |s| s.slug().to_owned())));
        }
        if !self.incidents.is_empty() {
            pairs.push((INCIDENTS, joined(&self.incidents, |i| i.slug().to_owned())));
        }
        if !self.people.is_empty() {
            pairs.push((PEOPLE, joined(&self.people, Uuid::to_string)));
        }
        if !self.areas.is_empty() {
            pairs.push((AREAS, joined(&self.areas, Uuid::to_string)));
        }
        if !self.search.trim().is_empty() {
            pairs.push((SEARCH, self.search.trim().to_owned()));
        }
        pairs
    }

    /// The page with this query (the timesheet's with a person): ids,
    /// dates and the lists stay readable, only the search is
    /// percent-encoded.
    pub fn href(&self) -> String {
        let page = if self.person.is_some() {
            SHEET_HREF
        } else {
            PAGE_HREF
        };
        let query: Vec<String> = self
            .pairs()
            .into_iter()
            .map(|(key, value)| format!("{key}={}", encoded(&value)))
            .collect();
        if query.is_empty() {
            page.to_owned()
        } else {
            format!("{page}?{}", query.join("&"))
        }
    }

    /// What the server is asked for the timesheet; `None` without a person.
    pub fn sheet_input(&self) -> Option<SheetInput> {
        self.person.map(|person| SheetInput {
            employee: person.to_string(),
            period: self.period.slug().to_owned(),
            date: self.date.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
        })
    }

    /// The timesheet of `person` for the period on screen: the month of the
    /// day for the daily view (the timesheet's own default), the same
    /// period otherwise.
    pub fn sheet_of(person: Uuid, window: &Window) -> Self {
        let query = Self {
            person: Some(person),
            ..Self::default()
        };
        match window.period {
            Period::Daily => query.showing(Period::Monthly, window.start, window.start),
            period => query.showing(period, window.start, window.end),
        }
    }

    /// What the server is asked for.
    pub fn input(&self) -> ControlInput {
        ControlInput {
            period: self.period.slug().to_owned(),
            date: self.date.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            people: self.people.iter().map(Uuid::to_string).collect(),
            areas: self.areas.iter().map(Uuid::to_string).collect(),
        }
    }

    /// The same query showing `period` from `start` to `end`: a custom
    /// period keeps its two days, the others any day of theirs.
    pub fn showing(&self, period: Period, start: NaiveDate, end: NaiveDate) -> Self {
        let day = |date: NaiveDate| date.format("%Y-%m-%d").to_string();
        let (date, from, to) = match period {
            Period::Custom => (String::new(), day(start), day(end)),
            _ => (day(start), String::new(), String::new()),
        };
        Self {
            period,
            date,
            from,
            to,
            ..self.clone()
        }
    }

    /// The query of the period before (`forward` false) or after `report`'s.
    pub fn step(&self, report: &ControlReport, forward: bool) -> Self {
        self.step_in(&report.window(), forward)
    }

    /// The query of the period before (`forward` false) or after `window`.
    pub fn step_in(&self, window: &Window, forward: bool) -> Self {
        let (previous, next) = window.neighbours();
        let start = if forward { next } else { previous };
        let length = (window.end - window.start).num_days();
        let end = start
            .checked_add_days(chrono::Days::new(length.max(0) as u64))
            .unwrap_or(start);
        self.showing(window.period, start, end)
    }

    /// The query of `period`, from `report`'s: the daily view shows today
    /// when the period holds it and its first day otherwise.
    pub fn switched(&self, report: &ControlReport, period: Period) -> Self {
        self.switched_in(&report.window(), period)
    }

    /// [`Query::switched`] from `window`.
    pub fn switched_in(&self, window: &Window, period: Period) -> Self {
        let day = if (window.start..=window.end).contains(&window.today) {
            window.today
        } else {
            window.start
        };
        match period {
            Period::Daily => self.showing(period, day, day),
            Period::Custom => self.showing(period, window.start, window.end),
            _ => self.showing(period, window.start, window.start),
        }
    }

    /// How many groups of "Filtrar por" are on (the badge of the funnel).
    pub fn panel_count(&self) -> usize {
        usize::from(!self.people.is_empty()) + usize::from(!self.areas.is_empty())
    }

    /// Whether `line` stays on screen: every filter that is on must match
    /// (one of the states, one of the incidents, the name holds the search).
    pub fn keeps(&self, line: &PersonLine) -> bool {
        let state = match line.state {
            Some(state) => self.states.is_empty() || self.states.contains(&state),
            None => true,
        };
        let search = self.search.trim().to_lowercase();
        state
            && (self.incidents.is_empty()
                || self.incidents.iter().any(|incident| line.has(*incident)))
            && (search.is_empty() || line.person.name.to_lowercase().contains(&search))
    }
}

// ---------------------------------------------------------------------------
// Text of the table (pure: the server and the browser render the same)
// ---------------------------------------------------------------------------

/// "06h 00m".
pub fn hours(minutes: i64) -> String {
    crate::attendance::format::hm(minutes * 60)
}

/// "+0h 04m", "-6h 00m": worked minus scheduled.
pub fn difference(minutes: i64) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    format!("{sign}{}h {:02}m", minutes / 60, minutes % 60)
}

/// What the date of the period says: "Hoy, 12/12/2026" (or "Ayer", or
/// "Mañana"), "07/12/2026 al 13/12/2026", "Diciembre 2026".
pub fn period_label(report: &ControlReport) -> String {
    window_label(&report.window())
}

/// [`period_label`] of `window`.
pub fn window_label(report: &Window) -> String {
    match report.period {
        Period::Daily => {
            let day = report.start.format("%d/%m/%Y").to_string();
            let offset = (report.start - report.today).num_days();
            match offset {
                0 => format!("Hoy, {day}"),
                -1 => format!("Ayer, {day}"),
                1 => format!("Mañana, {day}"),
                _ => day,
            }
        }
        Period::Monthly => crate::ui::calendar::month_title(report.start),
        Period::Weekly | Period::Custom => {
            crate::turnos::grid::range_label(report.start, report.end)
        }
    }
}

/// The noun of one step of the arrows: "día", "semana", "mes", "período".
pub fn step_noun(period: Period) -> &'static str {
    match period {
        Period::Daily => "día",
        Period::Weekly => "semana",
        Period::Monthly => "mes",
        Period::Custom => "período",
    }
}

/// "08:56 - 15:00", "15:02 - sin salida": every mark of the runs in order,
/// a run still open ending in "sin salida", runs separated by commas.
pub fn punches(day: &super::DayLine) -> String {
    day.runs
        .iter()
        .map(|run| {
            let mut times: Vec<String> = run
                .times
                .iter()
                .map(|at| crate::attendance::format::time(*at))
                .collect();
            if run.open {
                times.push("sin salida".to_owned());
            }
            times.join(" - ")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// "Tardanza" in the daily view; "Tardanza (2 días)" over a longer period.
pub fn incident_text(count: &super::IncidentCount, period: Period) -> String {
    match (period, count.days) {
        (Period::Daily, _) => count.incident.label().to_owned(),
        (_, 1) => format!("{} (1 día)", count.incident.label()),
        (_, days) => format!("{} ({days} días)", count.incident.label()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_horario::{DayLine, IncidentCount, RunLine};
    use crate::turnos::schedule::SchedulePerson;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn report(period: Period, start: &str, end: &str, today: &str) -> ControlReport {
        ControlReport {
            period,
            start: date(start),
            end: date(end),
            today: date(today),
            scope: Vec::new(),
            rows: Vec::new(),
        }
    }

    fn line(name: &str, state: Option<Presence>, incidents: &[Incident]) -> PersonLine {
        PersonLine {
            person: SchedulePerson {
                id: Uuid::new_v4(),
                name: name.into(),
                area_id: None,
                area: None,
            },
            scheduled_minutes: 0,
            worked_minutes: 0,
            incidents: incidents
                .iter()
                .map(|incident| IncidentCount {
                    incident: *incident,
                    days: 1,
                })
                .collect(),
            state,
            day: None,
        }
    }

    #[test]
    fn the_query_goes_to_the_url_and_comes_back_the_same() {
        let query = Query {
            period: Period::Custom,
            date: String::new(),
            from: "2026-12-01".into(),
            to: "2026-12-15".into(),
            states: vec![Presence::Working, Presence::Inactive],
            incidents: vec![Incident::Late, Incident::Overtime],
            people: vec![Uuid::new_v4()],
            areas: vec![Uuid::new_v4(), Uuid::new_v4()],
            search: "ana ríos".into(),
            person: None,
        };
        let href = query.href();
        assert!(
            href.starts_with("/panel/control-horario?periodo=personalizado&desde=2026-12-01"),
            "{href}"
        );
        assert!(href.ends_with("&buscar=ana%20r%C3%ADos"), "{href}");
        let params = ParamsMap::from_iter(
            query
                .pairs()
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        );
        assert_eq!(Query::from_params(&params), query);
        assert_eq!(query.panel_count(), 2);
        // Nothing on is the bare page, and garbage is dropped.
        assert_eq!(Query::default().href(), PAGE_HREF);
        let garbage = ParamsMap::from_iter([
            ("periodo".to_owned(), "anual".to_owned()),
            ("incidencias".to_owned(), "ubicacion,tardanza".to_owned()),
            ("personas".to_owned(), "no-es-un-id".to_owned()),
        ]);
        assert_eq!(
            Query::from_params(&garbage),
            Query {
                incidents: vec![Incident::Late],
                ..Query::default()
            }
        );
    }

    #[test]
    fn the_timesheet_keeps_its_person_and_period_in_the_url() {
        let ana = Uuid::from_u128(1);
        let daily = report(Period::Daily, "2026-12-09", "2026-12-09", "2026-12-10").window();
        let sheet = Query::sheet_of(ana, &daily);
        assert_eq!(
            sheet.href(),
            format!("/panel/control-horario/hoja?persona={ana}&periodo=mensual&fecha=2026-12-09")
        );
        let weekly = report(Period::Weekly, "2026-12-07", "2026-12-13", "2026-12-10").window();
        let sheet = Query {
            incidents: vec![Incident::Late],
            ..Query::sheet_of(ana, &weekly)
        };
        let href = sheet.href();
        assert_eq!(
            href,
            format!(
                "/panel/control-horario/hoja?persona={ana}&periodo=semanal&fecha=2026-12-07\
                 &incidencias=tardanza"
            )
        );
        let params = ParamsMap::from_iter(
            sheet
                .pairs()
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        );
        assert_eq!(Query::from_params(&params), sheet);
        let input = sheet.sheet_input().unwrap();
        assert_eq!(
            (input.employee, input.period.as_str(), input.date.as_str()),
            (ana.to_string(), "semanal", "2026-12-07")
        );
        // The arrows keep the person.
        let next = sheet.step_in(&weekly, true);
        assert_eq!((next.person, next.date.as_str()), (Some(ana), "2026-12-14"));
        assert_eq!(Query::default().sheet_input(), None);
        // A custom period keeps its two days.
        let custom = report(Period::Custom, "2026-12-01", "2026-12-10", "2026-12-10").window();
        let sheet = Query::sheet_of(ana, &custom);
        assert_eq!(
            (sheet.from.as_str(), sheet.to.as_str()),
            ("2026-12-01", "2026-12-10")
        );
    }

    #[test]
    fn the_arrows_move_by_one_period() {
        let base = Query::default();
        let daily = report(Period::Daily, "2026-12-12", "2026-12-12", "2026-12-12");
        assert_eq!(base.step(&daily, false).date, "2026-12-11");
        assert_eq!(base.step(&daily, true).date, "2026-12-13");
        let weekly = report(Period::Weekly, "2026-12-07", "2026-12-13", "2026-12-12");
        assert_eq!(base.step(&weekly, false).date, "2026-11-30");
        assert_eq!(base.step(&weekly, true).date, "2026-12-14");
        let monthly = report(Period::Monthly, "2026-12-01", "2026-12-31", "2026-12-12");
        assert_eq!(base.step(&monthly, false).date, "2026-11-01");
        assert_eq!(base.step(&monthly, true).date, "2027-01-01");
        let custom = report(Period::Custom, "2026-12-01", "2026-12-10", "2026-12-12");
        let next = base.step(&custom, true);
        assert_eq!(
            (next.from.as_str(), next.to.as_str()),
            ("2026-12-11", "2026-12-20")
        );
        let previous = base.step(&custom, false);
        assert_eq!(
            (previous.from.as_str(), previous.to.as_str()),
            ("2026-11-21", "2026-11-30")
        );
        // Switching keeps the place: today when the period holds it.
        let to_daily = base.switched(&weekly, Period::Daily);
        assert_eq!(
            (to_daily.period, to_daily.date.as_str()),
            (Period::Daily, "2026-12-12")
        );
        let to_custom = base.switched(&weekly, Period::Custom);
        assert_eq!(
            (to_custom.from.as_str(), to_custom.to.as_str()),
            ("2026-12-07", "2026-12-13")
        );
    }

    #[test]
    fn the_label_of_the_period() {
        let day = |on: &str| report(Period::Daily, on, on, "2026-12-12");
        assert_eq!(period_label(&day("2026-12-12")), "Hoy, 12/12/2026");
        assert_eq!(period_label(&day("2026-12-11")), "Ayer, 11/12/2026");
        assert_eq!(period_label(&day("2026-12-13")), "Mañana, 13/12/2026");
        assert_eq!(period_label(&day("2026-12-07")), "07/12/2026");
        assert_eq!(
            period_label(&report(
                Period::Weekly,
                "2026-12-07",
                "2026-12-13",
                "2026-12-12"
            )),
            "07/12/2026 al 13/12/2026"
        );
        assert_eq!(
            period_label(&report(
                Period::Monthly,
                "2026-12-01",
                "2026-12-31",
                "2026-12-12"
            )),
            "Diciembre 2026"
        );
    }

    #[test]
    fn hours_differences_and_punches_read_as_the_artboard() {
        assert_eq!(hours(6 * 60), "06h 00m");
        assert_eq!(difference(4), "+0h 04m");
        assert_eq!(difference(-6 * 60), "-6h 00m");
        let at = |time: &str| {
            NaiveDate::from_ymd_opt(2026, 12, 11)
                .unwrap()
                .and_time(chrono::NaiveTime::parse_from_str(time, "%H:%M").unwrap())
        };
        let day = DayLine {
            date: date("2026-12-11"),
            shifts: Vec::new(),
            rest: false,
            holiday: None,
            leave: false,
            runs: vec![
                RunLine {
                    times: vec![at("08:56"), at("12:00")],
                    open: false,
                },
                RunLine {
                    times: vec![at("15:02")],
                    open: true,
                },
            ],
        };
        assert_eq!(punches(&day), "08:56 - 12:00, 15:02 - sin salida");
        let count = IncidentCount {
            incident: Incident::Late,
            days: 2,
        };
        assert_eq!(incident_text(&count, Period::Daily), "Tardanza");
        assert_eq!(incident_text(&count, Period::Weekly), "Tardanza (2 días)");
    }

    #[test]
    fn states_incidents_and_search_must_all_match() {
        let rows = [
            line("Ana Prueba", Some(Presence::Working), &[Incident::Late]),
            line("Beto Prueba", Some(Presence::NotYet), &[Incident::Absent]),
            line("Caro Prueba", None, &[]),
        ];
        let kept = |query: Query| -> Vec<&str> {
            rows.iter()
                .filter(|row| query.keeps(row))
                .map(|row| row.person.name.as_str())
                .collect()
        };
        assert_eq!(kept(Query::default()).len(), 3);
        assert_eq!(
            kept(Query {
                states: vec![Presence::NotYet],
                ..Query::default()
            }),
            ["Beto Prueba", "Caro Prueba"],
            "a row without a state is not filtered by state"
        );
        assert_eq!(
            kept(Query {
                incidents: vec![Incident::Late, Incident::Absent],
                ..Query::default()
            }),
            ["Ana Prueba", "Beto Prueba"]
        );
        assert_eq!(
            kept(Query {
                search: "  BETO ".into(),
                incidents: vec![Incident::Late],
                ..Query::default()
            }),
            Vec::<&str>::new()
        );
    }
}

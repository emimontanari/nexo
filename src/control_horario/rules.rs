//! The rules of one person's day in the time control (S5 and S6 of
//! `odd/tasks/asistencia.md`, T6), pure so the server computes them once
//! and the tests fix the clock: "now" and "today" are always parameters,
//! read in the company's zone by the caller (S12).
//!
//! **Which day a punch belongs to.** The clock's marks form runs: an entry
//! opens a run and its exit closes it, with the pauses inside ([`runs`]). A
//! run belongs to the day its entry falls on, whole: a night shift that
//! starts at 22:00 and ends at 06:00 the next morning is worked on the day
//! it was scheduled, and the two runs of a split shift are both that day's.
//! The time a run adds up to is the Reloj's own math
//! ([`crate::attendance::marks::worked_secs`]: its stretches, pauses
//! excluded, an open run counting up to "now"), never a second copy of it.
//!
//! **What is scheduled.** The published day of the schedule
//! ([`crate::turnos::schedule::DaySchedule`], resolved by
//! [`crate::turnos::assignment::ssr::published`]): its shifts, their ranges
//! and minutes. A day covered by an approved leave schedules nothing (the
//! leave replaces it), and a holiday the assignment does not include is
//! already empty in the schedule.
//!
//! **When the day is over** ([`day_close`]): at the midnight that ends it,
//! or at the end of its last scheduled range when that is later (a night
//! shift's day is over when the shift ends, the next morning).
//!
//! **Incidents** ([`evaluate`]; no tolerance in minutes, L23). A day after
//! "today" carries none. "Expected" means the day has at least one
//! published shift and no approved leave.
//! - *Tardanza*: expected, and the entry of the day's first run is later
//!   than the start of the first scheduled range (an entry at the start
//!   exactly is on time).
//! - *Ausente*: expected, no run starts that day, and "now" is past the
//!   start of the first scheduled range (at the start exactly it is not
//!   yet an absence).
//! - *Día con permiso*: an approved leave covers the day.
//! - *Olvido de marcaje*: the day is over and a run of the day is still
//!   open (an entry without its exit, or a pause never resumed nor
//!   closed). Once the exit is recorded the incident goes away.
//! - *Incumplimiento*: expected, the day is over, the person worked that
//!   day (a day without any run is an absence, not this) and the minutes
//!   worked are fewer than the scheduled ones.
//! - *Tiempo extra diario*: more minutes worked than scheduled (a day with
//!   nothing scheduled counts every worked minute as extra).
//!
//! Minutes are whole minutes of the day's total ([`Outcome`]): 7 h 59 min
//! 59 s worked against 8 h scheduled is one minute short.
//!
//! **State, today only** ([`presence`]):
//! - *Trabajando*: the person's latest run is open now (running or paused),
//!   also when it started the day before (a night shift in course).
//! - *Aún no marcó*: not working, today is expected and no run starts
//!   today yet.
//! - *Inactivo*: everything else: the day's work is done (a run today, now
//!   closed), or today schedules nothing (rest day, holiday, no shift) or
//!   has an approved leave.

use chrono::{Days, NaiveDate, NaiveDateTime, TimeDelta};
use serde::{Deserialize, Serialize};

use crate::attendance::marks::{self, Mark, MarkKind};
use crate::turnos::schedule::DaySchedule;
use crate::ui::StatusTone;

/// An incident of a day, in the order the filter and the pills list them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Incident {
    /// Tardanza.
    Late,
    /// Ausente.
    Absent,
    /// Día con permiso.
    Leave,
    /// Olvido de marcaje.
    Forgotten,
    /// Incumplimiento.
    Shortfall,
    /// Tiempo extra diario.
    Overtime,
}

impl Incident {
    /// Every incident, in display order.
    pub const ALL: [Incident; 6] = [
        Incident::Late,
        Incident::Absent,
        Incident::Leave,
        Incident::Forgotten,
        Incident::Shortfall,
        Incident::Overtime,
    ];

    /// Its value in the URL.
    pub const fn slug(self) -> &'static str {
        match self {
            Incident::Late => "tardanza",
            Incident::Absent => "ausente",
            Incident::Leave => "permiso",
            Incident::Forgotten => "olvido",
            Incident::Shortfall => "incumplimiento",
            Incident::Overtime => "extra",
        }
    }

    /// The incident of a URL value.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|incident| incident.slug() == raw.trim())
    }

    /// What the pill and the filter say.
    pub const fn label(self) -> &'static str {
        match self {
            Incident::Late => "Tardanza",
            Incident::Absent => "Ausente",
            Incident::Leave => "Día con permiso",
            Incident::Forgotten => "Olvido de marcaje",
            Incident::Shortfall => "Incumplimiento",
            Incident::Overtime => "Tiempo extra diario",
        }
    }

    /// The pill's colour.
    pub const fn tone(self) -> StatusTone {
        match self {
            Incident::Late | Incident::Forgotten => StatusTone::Warning,
            Incident::Absent | Incident::Shortfall => StatusTone::Danger,
            Incident::Leave => StatusTone::Neutral,
            Incident::Overtime => StatusTone::Info,
        }
    }

    /// The rule, as "Sobre las incidencias" explains it.
    pub const fn rule(self) -> &'static str {
        match self {
            Incident::Late => "Entró después del inicio del turno programado.",
            Incident::Absent => {
                "Tenía turno, ya pasó la hora de inicio y no registró ninguna entrada."
            }
            Incident::Leave => "Tiene un permiso o licencia aprobado para ese día.",
            Incident::Forgotten => "Terminó el día y quedó una jornada abierta, sin salida.",
            Incident::Shortfall => "Terminado el día, trabajó menos de lo programado.",
            Incident::Overtime => "Trabajó más de lo programado.",
        }
    }
}

/// Where somebody is today.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Presence {
    /// Trabajando.
    Working,
    /// Aún no marcó.
    NotYet,
    /// Inactivo.
    Inactive,
}

impl Presence {
    /// Every state, in display order.
    pub const ALL: [Presence; 3] = [Presence::Working, Presence::NotYet, Presence::Inactive];

    /// Its value in the URL.
    pub const fn slug(self) -> &'static str {
        match self {
            Presence::Working => "trabajando",
            Presence::NotYet => "sin-marcar",
            Presence::Inactive => "inactivo",
        }
    }

    /// The state of a URL value.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|state| state.slug() == raw.trim())
    }

    /// What the filter says.
    pub const fn label(self) -> &'static str {
        match self {
            Presence::Working => "Trabajando",
            Presence::NotYet => "Aún no marcó",
            Presence::Inactive => "Inactivo",
        }
    }
}

/// The runs of the clock in `marks` (oldest first): each one from an entry
/// to its exit, both included, or to the last mark while it is still open.
/// Marks outside a run (an exit, a pause or a regreso before any entry: the
/// tail of a run that began earlier) belong to no run.
pub fn runs(marks: &[Mark]) -> Vec<&[Mark]> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (index, mark) in marks.iter().enumerate() {
        match (start, mark.kind) {
            (None, MarkKind::In) => start = Some(index),
            (Some(first), MarkKind::Out) => {
                runs.push(&marks[first..=index]);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(first) = start {
        runs.push(&marks[first..]);
    }
    runs
}

/// Whether a run is still open: running or paused.
pub fn is_open(run: &[Mark]) -> bool {
    marks::phase(run).is_open()
}

/// The scheduled ranges of a day, as instants of the zone: each one from
/// its start on that date and lasting its minutes (into the next day when
/// it crosses midnight).
fn ranges(day: &DaySchedule) -> impl Iterator<Item = (NaiveDateTime, NaiveDateTime)> + '_ {
    day.shifts.iter().flat_map(move |shift| {
        shift.ranges.0.iter().map(move |range| {
            let start = day.date.and_time(range.start);
            (start, start + TimeDelta::minutes(range.minutes()))
        })
    })
}

/// When the day's first scheduled range starts; `None` without shifts.
pub fn scheduled_start(day: &DaySchedule) -> Option<NaiveDateTime> {
    ranges(day).map(|(start, _)| start).min()
}

/// When the day is over: the midnight that ends it, or the end of its last
/// scheduled range when that comes later.
pub fn day_close(day: &DaySchedule) -> NaiveDateTime {
    let midnight = day
        .date
        .checked_add_days(Days::new(1))
        .unwrap_or(day.date)
        .and_time(chrono::NaiveTime::MIN);
    ranges(day)
        .map(|(_, end)| end)
        .fold(midnight, NaiveDateTime::max)
}

/// Everything one day of one person is judged on.
pub struct Day<'a> {
    /// The published schedule of the day.
    pub schedule: &'a DaySchedule,
    /// Whether an approved leave covers it.
    pub on_leave: bool,
    /// The runs whose entry falls on the day, oldest first.
    pub runs: &'a [&'a [Mark]],
}

impl Day<'_> {
    /// Whether the person is expected to work: a published shift and no
    /// approved leave.
    pub fn expected(&self) -> bool {
        !self.schedule.shifts.is_empty() && !self.on_leave
    }

    /// Minutes scheduled: the shifts' minutes, none under an approved leave.
    pub fn scheduled_minutes(&self) -> i64 {
        if self.on_leave {
            0
        } else {
            self.schedule.minutes()
        }
    }

    /// Whole minutes worked at `now`: the Reloj's total of every run.
    pub fn worked_minutes(&self, now: NaiveDateTime) -> i64 {
        let secs: i64 = self
            .runs
            .iter()
            .map(|run| marks::worked_secs(run, now))
            .sum();
        secs / 60
    }
}

/// What a day adds up to and what is wrong with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub scheduled_minutes: i64,
    pub worked_minutes: i64,
    /// In display order, each one once.
    pub incidents: Vec<Incident>,
}

/// The day judged at `now`, "today" being `today` (both in the company's
/// zone). The rules are the module's.
pub fn evaluate(day: &Day<'_>, today: NaiveDate, now: NaiveDateTime) -> Outcome {
    let scheduled_minutes = day.scheduled_minutes();
    let worked_minutes = day.worked_minutes(now);
    let mut incidents = Vec::new();
    if day.schedule.date <= today {
        let expected = day.expected();
        let start = scheduled_start(day.schedule);
        let over = now >= day_close(day.schedule);
        let entry = day
            .runs
            .first()
            .and_then(|run| run.first())
            .map(|mark| mark.at);
        if expected && entry.zip(start).is_some_and(|(entry, start)| entry > start) {
            incidents.push(Incident::Late);
        }
        if expected && day.runs.is_empty() && start.is_some_and(|start| now > start) {
            incidents.push(Incident::Absent);
        }
        if day.on_leave {
            incidents.push(Incident::Leave);
        }
        if over && day.runs.iter().any(|run| is_open(run)) {
            incidents.push(Incident::Forgotten);
        }
        if expected && over && !day.runs.is_empty() && worked_minutes < scheduled_minutes {
            incidents.push(Incident::Shortfall);
        }
        if worked_minutes > scheduled_minutes {
            incidents.push(Incident::Overtime);
        }
    }
    Outcome {
        scheduled_minutes,
        worked_minutes,
        incidents,
    }
}

/// Today's state of a person: `day` is today, `latest_open` whether the
/// person's latest run (of any day) is open now.
pub fn presence(day: &Day<'_>, latest_open: bool) -> Presence {
    if latest_open {
        Presence::Working
    } else if day.expected() && day.runs.is_empty() {
        Presence::NotYet
    } else {
        Presence::Inactive
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turnos::schedule::ScheduleShift;
    use crate::turnos::types::{ShiftRange, ShiftRanges};
    use chrono::NaiveTime;
    use uuid::Uuid;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    /// `HH:MM` (or `HH:MM:SS`) of `day`.
    fn at(day: &str, time: &str) -> NaiveDateTime {
        let time = if time.len() == 5 {
            format!("{time}:00")
        } else {
            time.to_owned()
        };
        NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M:%S").unwrap()
    }

    fn mark(day: &str, time: &str, kind: MarkKind) -> Mark {
        Mark::new(at(day, time), kind)
    }

    fn time(text: &str) -> NaiveTime {
        NaiveTime::parse_from_str(text, "%H:%M").unwrap()
    }

    /// A day of `on` with one shift of `ranges`.
    fn scheduled(on: &str, ranges: &[(&str, &str)]) -> DaySchedule {
        let mut day = DaySchedule::new(Uuid::nil(), date(on));
        if !ranges.is_empty() {
            day.shifts.push(ScheduleShift {
                id: Uuid::new_v4(),
                name: "Turno".into(),
                color: "brand".into(),
                ranges: ShiftRanges(
                    ranges
                        .iter()
                        .map(|(start, end)| ShiftRange {
                            start: time(start),
                            end: time(end),
                        })
                        .collect(),
                ),
                description: String::new(),
            });
        }
        day
    }

    /// The outcome of `schedule` with `marks` at `now`, today being `today`.
    fn judge(schedule: &DaySchedule, marks: &[Mark], today: &str, now: NaiveDateTime) -> Outcome {
        let runs = runs(marks);
        let day = Day {
            schedule,
            on_leave: false,
            runs: &runs,
        };
        evaluate(&day, date(today), now)
    }

    const D: &str = "2026-12-09";
    const NEXT: &str = "2026-12-10";

    #[test]
    fn runs_go_from_an_entry_to_its_exit_and_skip_a_tail_without_entry() {
        let marks = [
            mark("2026-12-08", "23:00", MarkKind::Out),
            mark(D, "09:00", MarkKind::In),
            mark(D, "12:00", MarkKind::Pause),
            mark(D, "12:30", MarkKind::Resume),
            mark(D, "13:00", MarkKind::Out),
            mark(D, "14:00", MarkKind::In),
        ];
        let found = runs(&marks);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].len(), 4, "entry, pause, regreso and exit");
        assert_eq!(found[1], &marks[5..]);
        assert!(!is_open(found[0]));
        assert!(is_open(found[1]));
    }

    #[test]
    fn a_day_is_over_at_its_midnight_or_when_its_night_shift_ends() {
        assert_eq!(
            day_close(&scheduled(D, &[("09:00", "17:00")])),
            at(NEXT, "00:00")
        );
        assert_eq!(day_close(&scheduled(D, &[])), at(NEXT, "00:00"));
        assert_eq!(
            day_close(&scheduled(D, &[("22:00", "06:00")])),
            at(NEXT, "06:00")
        );
        assert_eq!(
            scheduled_start(&scheduled(D, &[("14:00", "18:00"), ("09:00", "13:00")])),
            Some(at(D, "09:00"))
        );
    }

    #[test]
    fn late_is_an_entry_after_the_start_and_never_at_it() {
        let day = scheduled(D, &[("09:00", "17:00")]);
        let on_time = [
            mark(D, "09:00", MarkKind::In),
            mark(D, "17:00", MarkKind::Out),
        ];
        let late = [
            mark(D, "09:01", MarkKind::In),
            mark(D, "17:00", MarkKind::Out),
        ];
        let now = at(NEXT, "10:00");
        assert!(!judge(&day, &on_time, NEXT, now)
            .incidents
            .contains(&Incident::Late));
        assert!(judge(&day, &late, NEXT, now)
            .incidents
            .contains(&Incident::Late));
        // A second late on the split shift's second range is not one.
        let split = scheduled(D, &[("09:00", "13:00"), ("14:00", "18:00")]);
        let marks = [
            mark(D, "09:00", MarkKind::In),
            mark(D, "13:00", MarkKind::Out),
            mark(D, "14:30", MarkKind::In),
            mark(D, "18:30", MarkKind::Out),
        ];
        assert_eq!(judge(&split, &marks, NEXT, now).incidents, Vec::new());
    }

    #[test]
    fn absent_starts_once_the_start_has_passed_without_any_entry() {
        let day = scheduled(D, &[("09:00", "17:00")]);
        assert_eq!(judge(&day, &[], D, at(D, "09:00")).incidents, Vec::new());
        assert_eq!(
            judge(&day, &[], D, at(D, "09:00:01")).incidents,
            vec![Incident::Absent]
        );
        // Without a shift nobody is absent.
        assert_eq!(
            judge(&scheduled(D, &[]), &[], NEXT, at(NEXT, "10:00")).incidents,
            Vec::new()
        );
    }

    #[test]
    fn a_future_day_carries_no_incident() {
        let day = scheduled(NEXT, &[("09:00", "17:00")]);
        assert_eq!(judge(&day, &[], D, at(D, "23:00")).incidents, Vec::new());
    }

    #[test]
    fn a_leave_is_its_own_incident_and_schedules_nothing() {
        let schedule = scheduled(D, &[("09:00", "17:00")]);
        let day = Day {
            schedule: &schedule,
            on_leave: true,
            runs: &[],
        };
        let outcome = evaluate(&day, date(NEXT), at(NEXT, "10:00"));
        assert_eq!(outcome.incidents, vec![Incident::Leave]);
        assert_eq!(outcome.scheduled_minutes, 0);
        assert!(!day.expected());
    }

    #[test]
    fn forgotten_is_a_run_still_open_once_the_day_is_over() {
        let day = scheduled(D, &[("09:00", "17:00")]);
        let open = [mark(D, "09:00", MarkKind::In)];
        assert!(!judge(&day, &open, D, at(D, "23:59:59"))
            .incidents
            .contains(&Incident::Forgotten));
        assert!(judge(&day, &open, NEXT, at(NEXT, "00:00"))
            .incidents
            .contains(&Incident::Forgotten));
        // A pause never resumed nor closed is open too.
        let paused = [
            mark(D, "09:00", MarkKind::In),
            mark(D, "12:00", MarkKind::Pause),
        ];
        assert!(judge(&day, &paused, NEXT, at(NEXT, "00:00"))
            .incidents
            .contains(&Incident::Forgotten));
        // A night shift's day ends with the shift, the next morning.
        let night = scheduled(D, &[("22:00", "06:00")]);
        let open = [mark(D, "22:00", MarkKind::In)];
        assert!(!judge(&night, &open, NEXT, at(NEXT, "05:59"))
            .incidents
            .contains(&Incident::Forgotten));
        assert!(judge(&night, &open, NEXT, at(NEXT, "06:00"))
            .incidents
            .contains(&Incident::Forgotten));
    }

    #[test]
    fn shortfall_and_overtime_compare_whole_minutes_with_no_tolerance() {
        let day = scheduled(D, &[("09:00", "17:00")]);
        let exit = |time: &str| [mark(D, "09:00", MarkKind::In), mark(D, time, MarkKind::Out)];
        let over = at(NEXT, "00:00");
        let short = judge(&day, &exit("16:59:59"), NEXT, over);
        assert_eq!(short.worked_minutes, 7 * 60 + 59);
        assert_eq!(short.incidents, vec![Incident::Shortfall]);
        // Before the day is over a short day is not yet a shortfall.
        assert_eq!(
            judge(&day, &exit("16:59"), D, at(D, "23:59:59")).incidents,
            Vec::new()
        );
        assert_eq!(
            judge(&day, &exit("17:00"), NEXT, over).incidents,
            Vec::new()
        );
        assert_eq!(
            judge(&day, &exit("17:01"), D, at(D, "17:02")).incidents,
            vec![Incident::Overtime]
        );
        // An absence is not also a shortfall.
        assert_eq!(
            judge(&day, &[], NEXT, over).incidents,
            vec![Incident::Absent]
        );
        // Work on a day without a shift is all extra.
        let rest = scheduled(D, &[]);
        let worked = judge(&rest, &exit("10:00"), NEXT, over);
        assert_eq!(worked.scheduled_minutes, 0);
        assert_eq!(worked.incidents, vec![Incident::Overtime]);
    }

    #[test]
    fn a_night_run_is_worked_on_the_day_it_started() {
        let night = scheduled(D, &[("22:00", "06:00")]);
        let marks = [
            mark(D, "22:00", MarkKind::In),
            mark(NEXT, "06:00", MarkKind::Out),
        ];
        let outcome = judge(&night, &marks, NEXT, at(NEXT, "12:00"));
        assert_eq!(outcome.scheduled_minutes, 8 * 60);
        assert_eq!(outcome.worked_minutes, 8 * 60);
        assert_eq!(outcome.incidents, Vec::new());
    }

    #[test]
    fn the_state_of_today() {
        let day = scheduled(D, &[("09:00", "17:00")]);
        let state = |marks: &[Mark], latest_open: bool, on_leave: bool| {
            let runs = runs(marks);
            presence(
                &Day {
                    schedule: &day,
                    on_leave,
                    runs: &runs,
                },
                latest_open,
            )
        };
        let entry = [mark(D, "09:00", MarkKind::In)];
        let closed = [
            mark(D, "09:00", MarkKind::In),
            mark(D, "13:00", MarkKind::Out),
        ];
        assert_eq!(state(&entry, true, false), Presence::Working);
        assert_eq!(state(&[], false, false), Presence::NotYet);
        assert_eq!(state(&closed, false, false), Presence::Inactive);
        assert_eq!(state(&[], false, true), Presence::Inactive, "on leave");
        // A night run of yesterday still open: working, before any entry today.
        assert_eq!(state(&[], true, false), Presence::Working);
        let rest = scheduled(D, &[]);
        assert_eq!(
            presence(
                &Day {
                    schedule: &rest,
                    on_leave: false,
                    runs: &[],
                },
                false
            ),
            Presence::Inactive
        );
    }

    #[test]
    fn urls_and_labels_round_trip() {
        for incident in Incident::ALL {
            assert_eq!(Incident::parse(incident.slug()), Some(incident));
        }
        for state in Presence::ALL {
            assert_eq!(Presence::parse(state.slug()), Some(state));
        }
        assert_eq!(Incident::parse("ubicacion"), None);
        assert_eq!(
            Incident::ALL.map(Incident::label),
            [
                "Tardanza",
                "Ausente",
                "Día con permiso",
                "Olvido de marcaje",
                "Incumplimiento",
                "Tiempo extra diario"
            ]
        );
        assert_eq!(
            Presence::ALL.map(Presence::label),
            ["Trabajando", "Aún no marcó", "Inactivo"]
        );
    }
}

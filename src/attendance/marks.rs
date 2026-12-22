//! The marks of the clock and the time they add up to (S1–S3 of
//! `odd/tasks/asistencia.md`), pure so the same rules run on the server and
//! in the browser.
//!
//! A shift is a run of marks: [`MarkKind::In`] opens it, [`MarkKind::Out`]
//! closes it, and [`MarkKind::Pause`] / [`MarkKind::Resume`] bracket the
//! pauses inside it. The worked time is every open stretch of that run; a
//! pause is an open stretch that is subtracted from it, and a run that is
//! still open counts up to "now".
//!
//! **Which day a run belongs to** ([`runs_by_day`]): the day of its entry,
//! whole, with every punch and every worked second of it. A night shift
//! from 22:00 to 06:00 is that first day's, and the two runs of a split
//! shift are both their day's (decision of the user, L42). The Reloj and
//! the time control ([`crate::control_horario::rules`]) both read a day
//! through these functions, so their totals and punches are the same.

use std::collections::BTreeMap;

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use crate::ui::IconName;

/// What a mark of the clock is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    /// Entrada: opens the shift.
    In,
    /// Salida: closes it.
    Out,
    /// Pausa: stops counting worked time until the next regreso.
    Pause,
    /// Regreso: resumes counting after a pause.
    Resume,
}

impl MarkKind {
    /// The kind stored under `value`, or `None` for anything else.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "in" => Some(Self::In),
            "out" => Some(Self::Out),
            "pause" => Some(Self::Pause),
            "resume" => Some(Self::Resume),
            _ => None,
        }
    }

    /// The value stored in `attendance_events.kind`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
            Self::Pause => "pause",
            Self::Resume => "resume",
        }
    }

    /// Label shown under the mark's time.
    pub const fn label(self) -> &'static str {
        match self {
            Self::In => "Entrada",
            Self::Out => "Salida",
            Self::Pause => "Pausa",
            Self::Resume => "Regreso",
        }
    }

    /// The icon that draws it.
    pub const fn icon(self) -> IconName {
        match self {
            Self::In => IconName::LogIn,
            Self::Out => IconName::LogOut,
            Self::Pause => IconName::Pause,
            Self::Resume => IconName::Play,
        }
    }

    /// Whether it starts counting worked time.
    pub const fn starts_work(self) -> bool {
        matches!(self, Self::In | Self::Resume)
    }

    /// Whether it stops counting worked time.
    pub const fn ends_work(self) -> bool {
        matches!(self, Self::Out | Self::Pause)
    }
}

/// Where a mark was made. Stored nullable: nothing asks it yet, and a mark
/// without it shows no place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Workplace {
    /// Presencial.
    Office,
    /// Trabajo remoto.
    Remote,
}

impl Workplace {
    /// The place stored under `value`, or `None` for anything else.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "office" => Some(Self::Office),
            "remote" => Some(Self::Remote),
            _ => None,
        }
    }

    /// Label shown next to the mark.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Office => "Presencial",
            Self::Remote => "Trabajo remoto",
        }
    }

    /// The icon that draws it.
    pub const fn icon(self) -> IconName {
        match self {
            Self::Office => IconName::Building,
            Self::Remote => IconName::Laptop,
        }
    }
}

/// One mark of the clock, at the wall-clock time of the company's zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// Wall-clock time in the company's zone: the instant of the mark is
    /// converted once, on the server, so the browser never guesses a zone.
    pub at: NaiveDateTime,
    pub kind: MarkKind,
    /// Nullable place of the mark.
    pub workplace: Option<Workplace>,
}

impl Mark {
    /// The mark at `time` with no place.
    pub fn new(at: NaiveDateTime, kind: MarkKind) -> Self {
        Self {
            at,
            kind,
            workplace: None,
        }
    }
}

/// State of the clock, read from the marks of the shift in course: an
/// empty run is idle, one that ends in an exit is closed (idle too).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockPhase {
    /// No open shift: "Arrancar jornada".
    #[default]
    Idle,
    /// Counting: "Detener" and "Pausar".
    Running,
    /// Paused: "Reanudar".
    Paused,
}

impl ClockPhase {
    /// Whether the shift is open (running or paused).
    pub const fn is_open(self) -> bool {
        matches!(self, Self::Running | Self::Paused)
    }
}

/// The phase the marks of a shift leave it in: the last of them decides.
pub fn phase(marks: &[Mark]) -> ClockPhase {
    match marks.last().map(|mark| mark.kind) {
        Some(MarkKind::In | MarkKind::Resume) => ClockPhase::Running,
        Some(MarkKind::Pause) => ClockPhase::Paused,
        Some(MarkKind::Out) | None => ClockPhase::Idle,
    }
}

/// Seconds the marks add up to at `now`: every stretch between a start and
/// its end, plus the open one up to `now`. Pauses are not counted, so the
/// total already excludes them.
pub fn worked_secs(marks: &[Mark], now: NaiveDateTime) -> i64 {
    spans(marks).iter().map(|span| span.secs(now)).sum()
}

/// A worked stretch: a start mark and its end, still open while it counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: NaiveDateTime,
    pub end: Option<NaiveDateTime>,
}

impl Span {
    /// Seconds of the stretch, an open one up to `now`.
    pub fn secs(&self, now: NaiveDateTime) -> i64 {
        span_secs(self.start, self.end.unwrap_or(now))
    }
}

/// The worked stretches of a run of marks, oldest first; the last one is
/// open while the shift is. The night between two days is one stretch.
pub fn spans(marks: &[Mark]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut open: Option<NaiveDateTime> = None;
    for mark in marks {
        if mark.kind.starts_work() {
            // A start without its end (a duplicated mark) never reopens.
            open = open.or(Some(mark.at));
        } else if let Some(start) = open.take() {
            spans.push(Span {
                start,
                end: Some(mark.at),
            });
        }
    }
    if let Some(start) = open {
        spans.push(Span { start, end: None });
    }
    spans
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
    phase(run).is_open()
}

/// The runs of `marks` by the day they belong to: the day of their entry.
pub fn runs_by_day(marks: &[Mark]) -> BTreeMap<NaiveDate, Vec<&[Mark]>> {
    let mut by_day: BTreeMap<NaiveDate, Vec<&[Mark]>> = BTreeMap::new();
    for run in runs(marks) {
        if let Some(entry) = run.first() {
            by_day.entry(entry.at.date()).or_default().push(run);
        }
    }
    by_day
}

/// Seconds the runs of a day add up to at `now`: each one's
/// [`worked_secs`], whole, wherever its stretches fall.
pub fn runs_worked_secs(runs: &[&[Mark]], now: NaiveDateTime) -> i64 {
    runs.iter().map(|run| worked_secs(run, now)).sum()
}

/// Seconds spent paused at `now`: the closed pauses of the marks plus the
/// one in course, if any.
pub fn paused_secs(marks: &[Mark], now: NaiveDateTime) -> i64 {
    let mut total = 0;
    let mut open: Option<NaiveDateTime> = None;
    for mark in marks {
        match mark.kind {
            MarkKind::Pause => open = open.or(Some(mark.at)),
            MarkKind::Resume | MarkKind::Out => {
                if let Some(start) = open.take() {
                    total += span_secs(start, mark.at);
                }
            }
            MarkKind::In => {}
        }
    }
    if let Some(start) = open {
        total += span_secs(start, now);
    }
    total
}

/// Seconds between two instants, never negative.
fn span_secs(start: NaiveDateTime, end: NaiveDateTime) -> i64 {
    (end - start).num_seconds().max(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// Wall-clock time of a fixed day (the rules do not read any clock).
    fn at(hour: u32, minute: u32, second: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 3, 10)
            .unwrap()
            .and_hms_opt(hour, minute, second)
            .unwrap()
    }

    fn mark(hour: u32, minute: u32, kind: MarkKind) -> Mark {
        Mark::new(at(hour, minute, 0), kind)
    }

    #[test]
    fn kinds_round_trip_through_their_stored_value() {
        for kind in [
            MarkKind::In,
            MarkKind::Out,
            MarkKind::Pause,
            MarkKind::Resume,
        ] {
            assert_eq!(MarkKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(MarkKind::parse("break"), None);
        assert_eq!(MarkKind::parse(""), None);
        assert_eq!(Workplace::parse("office"), Some(Workplace::Office));
        assert_eq!(Workplace::parse("remote"), Some(Workplace::Remote));
        assert_eq!(Workplace::parse("home"), None);
    }

    #[test]
    fn labels_are_the_ones_on_screen() {
        assert_eq!(MarkKind::In.label(), "Entrada");
        assert_eq!(MarkKind::Out.label(), "Salida");
        assert_eq!(MarkKind::Pause.label(), "Pausa");
        assert_eq!(MarkKind::Resume.label(), "Regreso");
        assert_eq!(Workplace::Office.label(), "Presencial");
        assert_eq!(Workplace::Remote.label(), "Trabajo remoto");
    }

    #[test]
    fn phase_follows_the_last_mark() {
        assert_eq!(phase(&[]), ClockPhase::Idle);
        assert_eq!(phase(&[mark(8, 0, MarkKind::In)]), ClockPhase::Running);
        assert_eq!(
            phase(&[mark(8, 0, MarkKind::In), mark(11, 20, MarkKind::Pause)]),
            ClockPhase::Paused
        );
        assert_eq!(
            phase(&[
                mark(8, 0, MarkKind::In),
                mark(11, 20, MarkKind::Pause),
                mark(12, 5, MarkKind::Resume),
            ]),
            ClockPhase::Running
        );
        assert_eq!(
            phase(&[mark(8, 0, MarkKind::In), mark(18, 0, MarkKind::Out)]),
            ClockPhase::Idle
        );
        assert!(ClockPhase::Running.is_open());
        assert!(ClockPhase::Paused.is_open());
        assert!(!ClockPhase::Idle.is_open());
    }

    #[test]
    fn a_closed_shift_adds_up_its_stretches() {
        let marks = [mark(8, 0, MarkKind::In), mark(18, 0, MarkKind::Out)];

        assert_eq!(worked_secs(&marks, at(20, 0, 0)), 10 * 3600);
        assert_eq!(paused_secs(&marks, at(20, 0, 0)), 0);
    }

    #[test]
    fn pauses_are_subtracted_from_the_total() {
        let marks = [
            mark(8, 0, MarkKind::In),
            mark(12, 0, MarkKind::Pause),
            mark(12, 45, MarkKind::Resume),
            mark(18, 0, MarkKind::Out),
        ];

        // 08:00→12:00 and 12:45→18:00, the 45 minutes of pause excluded.
        assert_eq!(worked_secs(&marks, at(20, 0, 0)), 9 * 3600 + 15 * 60);
        assert_eq!(paused_secs(&marks, at(20, 0, 0)), 45 * 60);
    }

    #[test]
    fn an_open_shift_counts_up_to_now() {
        let marks = [mark(8, 0, MarkKind::In)];

        assert_eq!(worked_secs(&marks, at(10, 30, 0)), 2 * 3600 + 30 * 60);
        // A closed shift does not: the clock stopped at the exit.
        let closed = [mark(8, 0, MarkKind::In), mark(9, 0, MarkKind::Out)];
        assert_eq!(worked_secs(&closed, at(10, 30, 0)), 3600);
    }

    #[test]
    fn an_open_pause_is_counted_and_not_worked() {
        let marks = [mark(8, 0, MarkKind::In), mark(11, 20, MarkKind::Pause)];

        assert_eq!(worked_secs(&marks, at(12, 5, 12)), 3 * 3600 + 20 * 60);
        assert_eq!(paused_secs(&marks, at(12, 5, 12)), 45 * 60 + 12);
    }

    #[test]
    fn a_second_start_never_reopens_a_running_stretch() {
        let marks = [
            mark(8, 0, MarkKind::In),
            mark(8, 30, MarkKind::In),
            mark(9, 0, MarkKind::Out),
        ];

        assert_eq!(worked_secs(&marks, at(12, 0, 0)), 3600);
    }

    #[test]
    fn a_run_belongs_whole_to_the_day_of_its_entry() {
        let next = |hour: u32, minute: u32, kind: MarkKind| {
            Mark::new(at(hour, minute, 0) + chrono::TimeDelta::days(1), kind)
        };
        let marks = [
            mark(9, 0, MarkKind::In),
            mark(13, 0, MarkKind::Out),
            mark(14, 0, MarkKind::In),
            mark(18, 0, MarkKind::Out),
            mark(22, 0, MarkKind::In),
            mark(23, 30, MarkKind::Pause),
            next(0, 30, MarkKind::Resume),
            next(6, 0, MarkKind::Out),
        ];
        let by_day = runs_by_day(&marks);
        let day = at(0, 0, 0).date();
        assert_eq!(by_day.keys().copied().collect::<Vec<_>>(), vec![day]);
        let runs = &by_day[&day];
        assert_eq!(runs.len(), 3, "the split shift and the night");
        assert_eq!(runs[2], &marks[4..]);
        // 4 h + 4 h + (1 h 30 m + 5 h 30 m), the hour of pause excluded.
        let later = at(23, 0, 0) + chrono::TimeDelta::days(1);
        assert_eq!(runs_worked_secs(runs, later), 15 * 3600);
    }

    #[test]
    fn a_close_without_its_open_adds_nothing() {
        let marks = [mark(9, 0, MarkKind::Out), mark(10, 0, MarkKind::In)];

        // The orphan exit is ignored; the open entry counts to now.
        assert_eq!(worked_secs(&marks, at(11, 0, 0)), 3600);
    }
}

//! The Reloj: today's clock and the month history (S1–S3 of
//! `odd/tasks/asistencia.md`), with every day boundary in the company's
//! zone (S12).
//!
//! The four actions are one state machine over the person's marks: an
//! entry (`in`) opens a shift, a pause (`pause`) and a regreso (`resume`)
//! bracket the pauses inside it, and an exit (`out`) closes it. One open
//! shift per person is a hard rule: the server takes an advisory lock for
//! the person before reading the open shift, so two simultaneous starts
//! cannot both pass the check, and it refuses with a message that says
//! what is going on.
//!
//! "Today", the day of every mark and the month the history shows come
//! from the company's zone through [`crate::leaves::clock`]: the zone is
//! read once by that module (never a second copy of the lookup) and the
//! instants are converted with `AT TIME ZONE` in the same queries that
//! filter them, so no day boundary is the server's.
//!
//! Every reader here sees only the effective punches: a punch voided by a
//! correction of RR.HH. or the leader (migration 0037,
//! [`crate::control_horario::corrections`]) is never read, and the punch
//! that replaced it is read like any other.
//!
//! The counter every clock on screen ticks from ([`live_secs`]), the four
//! actions with their messages ([`ClockAction`]) and the one revision they
//! share ([`ClockRevision`]) live here too: the Reloj card and the chip of
//! the top bar tick on the same timer, send the same requests and read their
//! data again on the same counter.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Utc};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use super::format;
use super::marks::{self, ClockPhase, Mark};
use crate::turnos::types::ShiftRanges;

/// The shift assigned to a day, for the line under the counter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftLine {
    pub name: String,
    /// Every range of the shift, in order (a split shift has more than one).
    pub ranges: ShiftRanges,
}

impl ShiftLine {
    /// "Mañana · 09:00 a 18:00", or "Partido · 09:00 a 13:00 y 14:00 a
    /// 18:00" for a split shift.
    pub fn text(&self) -> String {
        format!("{} · {}", self.name, self.ranges.label())
    }
}

/// Today's clock: the phase of the single button, the worked and paused
/// time the counter starts from, and the marks the line under it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodayClock {
    /// The day it is in the company's zone.
    pub today: NaiveDate,
    pub phase: ClockPhase,
    /// Worked seconds: the open shift's, whole, or the runs whose entry is
    /// today when none is open.
    pub worked_secs: i64,
    /// Paused seconds of the same run.
    pub paused_secs: i64,
    /// Start of the run the counter counts (wall clock of the zone).
    pub entry: Option<NaiveDateTime>,
    /// The day's last exit, when the clock is stopped.
    pub exit: Option<NaiveDateTime>,
    /// Start of the pause in course, while paused.
    pub paused_since: Option<NaiveDateTime>,
    /// The shift assigned to today, when there is one.
    pub shift: Option<ShiftLine>,
    /// The instant the snapshot was taken: the browser counts from it and
    /// never from its own clock.
    pub server_now: DateTime<Utc>,
}

impl TodayClock {
    /// "Turno Mañana · 09:00 a 18:00 · Entrada 08:03", plus the pause line
    /// while paused: "Pausa desde 11:20 · 00:45:12 acumulado".
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        if let Some(shift) = &self.shift {
            parts.push(shift.text());
        }
        if let Some(entry) = self.entry {
            parts.push(format!("Entrada {}", format::time(entry)));
        }
        if let Some(exit) = self.exit {
            parts.push(format!("Salida {}", format::time(exit)));
        }
        if let Some(from) = self.paused_since {
            parts.push(format!("Pausa desde {}", format::time(from)));
            parts.push(format!("{} acumulado", format::clock(self.paused_secs)));
        }
        parts.join(" · ")
    }
}

/// One day of the month history: its marks and their total.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayRow {
    pub date: NaiveDate,
    pub worked_secs: i64,
    /// The punches of the runs whose entry is this day, oldest first: a
    /// night run's exit of the next morning is listed here.
    pub marks: Vec<Mark>,
    /// Whether the run in course is this day's: the row of its entry shows
    /// "En curso", also when that was yesterday.
    pub in_course: bool,
    /// Name of the company holiday, when the day is one.
    pub holiday: Option<String>,
}

impl DayRow {
    /// Phase of the day's last mark: the row of the run in course shows
    /// "En curso" while it is open.
    pub fn phase(&self) -> ClockPhase {
        match marks::phase(&self.marks) {
            ClockPhase::Idle if self.in_course => ClockPhase::Running,
            phase => phase,
        }
    }

    /// Whether the day is a Saturday or a Sunday.
    pub fn is_weekend(&self) -> bool {
        use chrono::Weekday;
        matches!(self.date.weekday(), Weekday::Sat | Weekday::Sun)
    }

    /// What the row shows as its total: the worked time, "00h 00m" for a
    /// holiday or a weekend without marks, and an em dash for a plain
    /// working day without them.
    pub fn total(&self) -> String {
        if self.worked_secs == 0
            && self.marks.is_empty()
            && self.holiday.is_none()
            && !self.is_weekend()
        {
            "—".to_owned()
        } else {
            format::hm(self.worked_secs)
        }
    }
}

/// One month of the history: a row per day of the month, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonthHistory {
    /// The month shown, "YYYY-MM".
    pub month: String,
    /// "Diciembre 2025".
    pub label: String,
    /// The month before and after, "YYYY-MM", for the stepper.
    pub previous: String,
    pub next: String,
    /// The day it is in the company's zone.
    pub today: NaiveDate,
    pub days: Vec<DayRow>,
}

// ---------------------------------------------------------------------------
// Refusals of the clock
// ---------------------------------------------------------------------------

/// Starting a shift while one is already open.
pub const ALREADY_OPEN: &str = "Ya tenés una jornada en curso.";
/// Stopping with nothing open.
pub const NO_OPEN_SHIFT: &str = "No tenés una jornada abierta.";
/// Pausing a shift that is not running.
pub const NOT_RUNNING: &str = "No podés pausar una jornada que no está en curso.";
/// Resuming a shift that is not paused.
pub const NOT_PAUSED: &str = "No podés reanudar una jornada que no está en pausa.";
/// The legajo is not the caller's company's (or no longer exists).
pub const NO_LEGAJO: &str = "El legajo no existe.";

/// What a refusal says on screen: a server function wraps its message in
/// the `ServerError` variant, which is the text the user must read (the
/// app's convention, as in `vacaciones::request::error_text`).
pub fn refusal_text(err: &ServerFnError) -> String {
    match err {
        ServerFnError::ServerError(message) => message.clone(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// The shared revision of the clocks on screen
// ---------------------------------------------------------------------------

/// The revision both clocks on screen read: the Reloj card of the page and
/// the chip of the top bar key their clock data on it, so a successful action
/// in either place refreshes both. The shell provides one above the bar and
/// the page ([`ShellPrefs`](crate::shell::ShellPrefs) is provided the same
/// way); it is the only counter, and no clock polls on its own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClockRevision {
    revision: RwSignal<i64>,
}

impl ClockRevision {
    /// A revision with no action yet.
    pub(crate) fn new() -> Self {
        Self {
            revision: RwSignal::new(0),
        }
    }

    /// Provides the revision of the shell, above the top bar and the page.
    pub(crate) fn provide() -> Self {
        let revision = Self::new();
        provide_context(revision);
        revision
    }

    /// The revision of the enclosing shell. Outside one every clock still
    /// works, it just refreshes on its own.
    pub(crate) fn get() -> Self {
        use_context().unwrap_or_else(Self::new)
    }

    /// The counter (tracked): part of the data key of every clock on screen.
    pub(crate) fn revision(self) -> i64 {
        self.revision.get()
    }

    /// An action went through: every clock reads the server again. The
    /// caller may already be gone when the answer arrives (a refresh
    /// rebuilds the page), so nothing here assumes it is still mounted.
    pub(crate) fn bump(self) {
        let _ = self.revision.try_update(|count| *count += 1);
    }
}

// ---------------------------------------------------------------------------
// The counter in the browser and the four actions
// ---------------------------------------------------------------------------

/// Seconds a counter shows: the `snapshot_secs` the server sent, plus the
/// time elapsed since the browser received it while `running`.
///
/// One timer for every counter on screen — the Reloj card and the chip of
/// the top bar tick on this and nothing else. The client's clock never sets
/// the value, it only measures a difference from an anchor taken on mount,
/// so a wrong device clock cannot change the total. Effects only run in the
/// browser build, so during the server render (and with the script disabled)
/// the snapshot is exactly what is on screen.
pub(crate) fn live_secs(snapshot_secs: i64, running: bool) -> Signal<i64> {
    let tick = RwSignal::new(0i64);
    if running {
        Effect::new(move |_| {
            let anchor = leptos::web_sys::js_sys::Date::now();
            let Ok(handle) = set_interval_with_handle(
                move || {
                    let elapsed = (leptos::web_sys::js_sys::Date::now() - anchor) / 1000.0;
                    tick.set(elapsed.max(0.0) as i64);
                },
                std::time::Duration::from_secs(1),
            ) else {
                return;
            };
            on_cleanup(move || handle.clear());
        });
    }
    Signal::derive(move || snapshot_secs + tick.get())
}

/// "PT5H12M47S": the machine-readable value of a counter, for the
/// `datetime` of its `<time>`. Never negative.
pub(crate) fn iso_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "PT{}H{}M{}S",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// The four actions the clock offers; which one each phase shows is decided
/// by [`ClockPhase`]. Shared by the Reloj card and by the top bar's chip, so
/// both send the same request and leave the same message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClockAction {
    Start,
    Pause,
    Resume,
    Stop,
}

impl ClockAction {
    /// What the message says once it worked.
    pub(crate) const fn toast(self) -> (&'static str, &'static str) {
        match self {
            Self::Start => ("Arrancaste el reloj", "Tu marcaje se registró."),
            Self::Pause => ("Pausaste el reloj", "La pausa quedó registrada."),
            Self::Resume => ("Reanudaste el reloj", "Tu marcaje se registró."),
            Self::Stop => ("Detuviste el reloj", "El total del día quedó guardado."),
        }
    }

    /// The server function that records it.
    pub(crate) async fn send(self) -> Result<(), ServerFnError> {
        match self {
            Self::Start => start_shift().await,
            Self::Pause => pause_shift().await,
            Self::Resume => resume_shift().await,
            Self::Stop => stop_shift().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos::prelude::Owner;

    #[test]
    fn a_counter_starts_from_the_snapshot_the_server_sent() {
        let shown = 5 * 3600 + 12 * 60 + 47;
        Owner::new().with(|| {
            // Before hydration, and with the script disabled, the counter is
            // the snapshot: the tick only exists in the browser build.
            assert_eq!(live_secs(shown, true).get_untracked(), shown);
            assert_eq!(live_secs(shown, false).get_untracked(), shown);
            assert_eq!(live_secs(0, true).get_untracked(), 0);
        });
    }

    #[test]
    fn a_counter_has_a_machine_readable_value() {
        assert_eq!(iso_duration(5 * 3600 + 12 * 60 + 47), "PT5H12M47S");
        assert_eq!(iso_duration(0), "PT0H0M0S");
        assert_eq!(iso_duration(26 * 3600), "PT26H0M0S");
        // Nothing renders negative time.
        assert_eq!(iso_duration(-5), "PT0H0M0S");
    }

    #[test]
    fn each_action_has_its_message() {
        assert_eq!(
            ClockAction::Start.toast(),
            ("Arrancaste el reloj", "Tu marcaje se registró.")
        );
        assert_eq!(
            ClockAction::Pause.toast(),
            ("Pausaste el reloj", "La pausa quedó registrada.")
        );
        assert_eq!(
            ClockAction::Resume.toast(),
            ("Reanudaste el reloj", "Tu marcaje se registró.")
        );
        assert_eq!(
            ClockAction::Stop.toast(),
            ("Detuviste el reloj", "El total del día quedó guardado.")
        );
    }

    #[test]
    fn an_action_in_the_reloj_page_refreshes_the_chip_of_the_bar() {
        Owner::new().with(|| {
            // The shell provides one revision above the bar and the page.
            ClockRevision::provide();
            // The two clocks on screen read it: the Reloj card and the chip.
            let reloj = ClockRevision::get();
            let chip = ClockRevision::get();
            // The page's data key is the revision; the chip's adds the page
            // on screen, because moving on also re-reads the clock.
            let chip_key = || ("/panel/asistencia".to_owned(), chip.revision());
            assert_eq!(reloj.revision(), 0);
            assert_eq!(chip_key(), ("/panel/asistencia".to_owned(), 0));

            // Starting the day from the Reloj page.
            reloj.bump();
            assert_eq!(reloj.revision(), 1);
            assert_eq!(
                chip_key(),
                ("/panel/asistencia".to_owned(), 1),
                "the chip re-reads the clock"
            );

            // And stopping it from the bar moves the page's key too.
            chip.bump();
            assert_eq!(reloj.revision(), 2);
            assert_eq!(chip_key().1, 2);
        });
    }
}

// ---------------------------------------------------------------------------
// Server functions
// ---------------------------------------------------------------------------

/// Today's clock of the signed-in employee: the phase, the counter the
/// browser ticks from, and the line under it.
#[server]
pub async fn clock_state() -> Result<TodayClock, ServerFnError> {
    use crate::attendance::clock::ssr as db;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Clock)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
        db::today_clock(&pool, user.tenant_id, employee_id).await
    };
    crate::leaves::failures::masked("clock_state", user.tenant_id, result.await)
}

/// Starts the shift: records the entry mark. Refused while a shift is
/// already open.
#[server]
pub async fn start_shift() -> Result<(), ServerFnError> {
    use crate::attendance::clock::ssr::{self as db, Action};
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Clock)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
        db::act(&pool, user.tenant_id, employee_id, Action::Start).await
    };
    crate::leaves::failures::masked("start_shift", user.tenant_id, result.await)
}

/// Pauses the running shift: records the pause mark.
#[server]
pub async fn pause_shift() -> Result<(), ServerFnError> {
    use crate::attendance::clock::ssr::{self as db, Action};
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Clock)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
        db::act(&pool, user.tenant_id, employee_id, Action::Pause).await
    };
    crate::leaves::failures::masked("pause_shift", user.tenant_id, result.await)
}

/// Resumes the paused shift: records the regreso mark.
#[server]
pub async fn resume_shift() -> Result<(), ServerFnError> {
    use crate::attendance::clock::ssr::{self as db, Action};
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Clock)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
        db::act(&pool, user.tenant_id, employee_id, Action::Resume).await
    };
    crate::leaves::failures::masked("resume_shift", user.tenant_id, result.await)
}

/// Stops the shift: records the exit mark. Refused with nothing open.
#[server]
pub async fn stop_shift() -> Result<(), ServerFnError> {
    use crate::attendance::clock::ssr::{self as db, Action};
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::Clock)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
        db::act(&pool, user.tenant_id, employee_id, Action::Stop).await
    };
    crate::leaves::failures::masked("stop_shift", user.tenant_id, result.await)
}

/// The signed-in employee's month history ("YYYY-MM"; empty = the month it
/// is in the company's zone): one row per day, with its marks.
#[server]
pub async fn attendance_month(month: String) -> Result<MonthHistory, ServerFnError> {
    use crate::attendance::clock::ssr as db;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::ClockHistory)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = crate::leaves::ssr::linked_employee_id(&user)?;
        db::history(&pool, user.tenant_id, employee_id, &month).await
    };
    crate::leaves::failures::masked("attendance_month", user.tenant_id, result.await)
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        DayRow, MonthHistory, ShiftLine, TodayClock, ALREADY_OPEN, NOT_PAUSED, NOT_RUNNING,
        NO_LEGAJO, NO_OPEN_SHIFT,
    };
    use chrono::{DateTime, Datelike, Months, NaiveDate, NaiveDateTime, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    use crate::attendance::marks::{self, ClockPhase, Mark, MarkKind, Workplace};
    use crate::leaves::clock as company_clock;

    /// What the four controls of the clock record.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Action {
        Start,
        Pause,
        Resume,
        Stop,
    }

    impl Action {
        /// The mark it writes.
        pub const fn kind(self) -> MarkKind {
            match self {
                Self::Start => MarkKind::In,
                Self::Pause => MarkKind::Pause,
                Self::Resume => MarkKind::Resume,
                Self::Stop => MarkKind::Out,
            }
        }

        /// What it says when the clock is in a phase that refuses it.
        pub const fn refusal(self) -> &'static str {
            match self {
                Self::Start => ALREADY_OPEN,
                Self::Pause => NOT_RUNNING,
                Self::Resume => NOT_PAUSED,
                Self::Stop => NO_OPEN_SHIFT,
            }
        }
    }

    /// The server's instant together with the wall clock of `zone` at it
    /// (one statement, so the two are the same instant).
    pub async fn now_in(
        pool: &PgPool,
        zone: &str,
    ) -> Result<(DateTime<Utc>, NaiveDateTime), ServerFnError> {
        let row = sqlx::query_as("SELECT now(), (now() AT TIME ZONE $1)::timestamp")
            .bind(zone)
            .fetch_one(pool)
            .await?;
        Ok(row)
    }

    /// Seconds of work of the marks at `now`: the open stretch counts up
    /// to it and the pauses are already excluded.
    fn _unused(marks: &[Mark], now: NaiveDateTime) -> i64 {
        marks::worked_secs(marks, now)
    }

    type LocalMark = (Uuid, NaiveDateTime, String, Option<String>);
    type MarksByEmployee = std::collections::HashMap<Uuid, Vec<Mark>>;

    /// The marks of several legajos between two local days of `zone`, by
    /// legajo, oldest first, with their instant converted to the wall clock
    /// of the zone, in one query. Another tenant's rows never count, and an
    /// employee of another tenant yields nothing, exactly like a nonexistent
    /// one. A legajo without marks has no entry.
    pub async fn local_marks_of(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employees: &[Uuid],
        first: NaiveDate,
        last: NaiveDate,
        zone: &str,
    ) -> Result<MarksByEmployee, ServerFnError> {
        let rows = sqlx::query_as(
            "SELECT ae.employee_id, (ae.event_time AT TIME ZONE $4)::timestamp AS at, ae.kind, \
                    ae.workplace \
             FROM attendance_events ae \
             JOIN employees e ON e.id = ae.employee_id AND e.tenant_id = ae.tenant_id \
             WHERE ae.tenant_id = $1 AND ae.employee_id = ANY($2) AND ae.voided_at IS NULL \
               AND ae.event_time >= ($3::date::timestamp AT TIME ZONE $4) \
               AND ae.event_time <  (($5::date + 1)::timestamp AT TIME ZONE $4) \
             ORDER BY ae.event_time",
        )
        .bind(tenant_id)
        .bind(employees)
        .bind(first)
        .bind(zone)
        .bind(last)
        .fetch_all(&mut *conn)
        .await?;
        let mut marks = MarksByEmployee::new();
        append_local_marks(&mut marks, rows);
        Ok(marks)
    }

    /// Append only the tail of each run left open at the range boundary, up
    /// to its first checkout or the report instant, in one scoped query.
    pub(crate) async fn complete_local_runs(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        marks: &mut MarksByEmployee,
        last: NaiveDate,
        zone: &str,
        now: DateTime<Utc>,
    ) -> Result<(), ServerFnError> {
        let employees: Vec<_> = marks
            .iter()
            .filter(|(_, marks)| {
                marks
                    .iter()
                    .rev()
                    .take_while(|mark| mark.kind != MarkKind::Out)
                    .any(|mark| mark.kind == MarkKind::In)
            })
            .map(|(&employee, _)| employee)
            .collect();
        if employees.is_empty() {
            return Ok(());
        }
        let rows = sqlx::query_as(
            "SELECT ae.employee_id, (ae.event_time AT TIME ZONE $4)::timestamp, ae.kind, ae.workplace \
             FROM unnest($2::uuid[]) AS person(id) \
             LEFT JOIN LATERAL ( \
                 SELECT event_time FROM attendance_events \
                 WHERE tenant_id = $1 AND employee_id = person.id AND kind = 'out' \
                   AND voided_at IS NULL \
                   AND event_time >= (($3::date + 1)::timestamp AT TIME ZONE $4) \
                   AND event_time <= $5 \
                 ORDER BY event_time LIMIT 1 \
             ) closed ON true \
             JOIN attendance_events ae ON ae.tenant_id = $1 AND ae.employee_id = person.id \
               AND ae.voided_at IS NULL \
               AND ae.event_time >= (($3::date + 1)::timestamp AT TIME ZONE $4) \
               AND ae.event_time <= COALESCE(closed.event_time, $5) \
             ORDER BY ae.event_time",
        )
        .bind(tenant_id)
        .bind(employees)
        .bind(last)
        .bind(zone)
        .bind(now)
        .fetch_all(conn)
        .await?;
        append_local_marks(marks, rows);
        Ok(())
    }

    /// The marks of every run that starts between `first` and `last` (local
    /// days of `zone`), by legajo, oldest first: what the Reloj and the time
    /// control read a range of days from, before grouping the runs by the
    /// day of their entry ([`marks::runs_by_day`]). The day before comes too,
    /// so a run that began then is never read as a run of the range; the day
    /// after brings the exits of the last day's night runs, and when that day
    /// is over before `today` a run still open is read up to its exit or
    /// `now` ([`complete_local_runs`]).
    pub(crate) async fn run_marks_of(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employees: &[Uuid],
        (first, last): (NaiveDate, NaiveDate),
        today: NaiveDate,
        zone: &str,
        now: DateTime<Utc>,
    ) -> Result<MarksByEmployee, ServerFnError> {
        let (from, to) = (
            first.pred_opt().unwrap_or(first),
            last.succ_opt().unwrap_or(last),
        );
        let mut marks = local_marks_of(conn, tenant_id, employees, from, to, zone).await?;
        if to < today {
            complete_local_runs(conn, tenant_id, &mut marks, to, zone, now).await?;
        }
        Ok(marks)
    }

    fn append_local_marks(marks: &mut MarksByEmployee, rows: Vec<LocalMark>) {
        for (employee_id, at, kind, workplace) in rows {
            if let Some(kind) = MarkKind::parse(&kind) {
                marks.entry(employee_id).or_default().push(Mark {
                    at,
                    kind,
                    workplace: workplace.as_deref().and_then(Workplace::parse),
                });
            }
        }
    }

    /// The marks of the shift in course: everything after the person's
    /// last `out`, converted to the wall clock of `zone`.
    pub async fn open_marks(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        zone: &str,
    ) -> Result<Vec<Mark>, ServerFnError> {
        let rows: Vec<(NaiveDateTime, String, Option<String>)> = sqlx::query_as(
            "SELECT (ae.event_time AT TIME ZONE $3)::timestamp AS at, ae.kind, ae.workplace \
             FROM attendance_events ae \
             JOIN employees e ON e.id = ae.employee_id AND e.tenant_id = ae.tenant_id \
             WHERE ae.tenant_id = $1 AND ae.employee_id = $2 AND ae.voided_at IS NULL \
               AND ae.event_time > COALESCE(( \
                     SELECT max(closed.event_time) FROM attendance_events closed \
                     WHERE closed.tenant_id = $1 AND closed.employee_id = $2 \
                       AND closed.kind = 'out' AND closed.voided_at IS NULL), '-infinity') \
             ORDER BY ae.event_time",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(zone)
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(at, kind, workplace)| {
                Some(Mark {
                    at,
                    kind: MarkKind::parse(&kind)?,
                    workplace: workplace.as_deref().and_then(Workplace::parse),
                })
            })
            .collect())
    }

    /// The shift of `employee_id` on `day`, as the person sees it: the day
    /// of the schedule ([`crate::turnos::schedule`]), which is where the
    /// precedence of a manual entry over a pattern and the holiday rule
    /// live. Only published entries reach the person, so the line never
    /// shows a draft.
    pub async fn shift_of(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        day: NaiveDate,
    ) -> Result<Option<ShiftLine>, ServerFnError> {
        let schedule =
            crate::turnos::assignment::ssr::day_of(pool, tenant_id, employee_id, day).await?;
        Ok(schedule.shifts.first().map(|shift| ShiftLine {
            name: shift.name.clone(),
            ranges: shift.ranges.clone(),
        }))
    }

    /// Today's clock: the phase of the single button, the counter's
    /// starting point and the line under it.
    pub async fn today_clock(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<TodayClock, ServerFnError> {
        let zone = company_clock::time_zone(pool, tenant_id).await?;
        let (server_now, _) = now_in(pool, &zone).await?;
        today_clock_at(pool, tenant_id, employee_id, server_now).await
    }

    /// [`today_clock`] as of the instant `now`: "today" and the wall clock
    /// the counter reads are `now` in the company's zone, so a caller (a
    /// test) can fix it.
    pub async fn today_clock_at(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        server_now: DateTime<Utc>,
    ) -> Result<TodayClock, ServerFnError> {
        let zone = company_clock::time_zone(pool, tenant_id).await?;
        let local_now: NaiveDateTime =
            sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)::timestamp")
                .bind(server_now)
                .bind(&zone)
                .fetch_one(pool)
                .await?;
        let today = company_clock::today_at(pool, tenant_id, server_now).await?;
        let shift = shift_of(pool, tenant_id, employee_id, today).await?;
        let mut conn = pool.acquire().await?;
        let open = open_marks(&mut conn, tenant_id, employee_id, &zone).await?;
        let phase = marks::phase(&open);
        let (worked_secs, paused_secs, entry, exit, paused_since) = if phase.is_open() {
            (
                // The run in course, whole: it counts on the day of its
                // entry, also when that was yesterday (its row agrees).
                marks::worked_secs(&open, local_now),
                marks::paused_secs(&open, local_now),
                open.first().map(|mark| mark.at),
                None,
                open.last()
                    .filter(|mark| mark.kind == MarkKind::Pause)
                    .map(|mark| mark.at),
            )
        } else {
            // Today's runs: the ones whose entry is today, as today's row.
            let mut punches = run_marks_of(
                &mut conn,
                tenant_id,
                &[employee_id],
                (today, today),
                today,
                &zone,
                server_now,
            )
            .await?;
            let punches = punches.remove(&employee_id).unwrap_or_default();
            let by_day = marks::runs_by_day(&punches);
            let runs = by_day.get(&today).map(Vec::as_slice).unwrap_or_default();
            (
                marks::runs_worked_secs(runs, local_now),
                runs.iter()
                    .map(|run| marks::paused_secs(run, local_now))
                    .sum(),
                runs.first().and_then(|run| run.first()).map(|mark| mark.at),
                runs.last()
                    .and_then(|run| run.last())
                    .filter(|mark| mark.kind == MarkKind::Out)
                    .map(|mark| mark.at),
                None,
            )
        };
        drop(conn);
        Ok(TodayClock {
            today,
            phase,
            worked_secs,
            paused_secs,
            entry,
            exit,
            paused_since,
            shift,
            server_now,
        })
    }

    /// Serializes every write of one person's punches until the end of the
    /// transaction of `conn`: the clock's four actions and a correction by
    /// authority ([`crate::control_horario::corrections`]) take it before
    /// reading the punches they check, so none of them can interleave.
    pub(crate) async fn lock_clock(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<(), ServerFnError> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("attendance-clock:{tenant_id}:{employee_id}"))
            .execute(conn)
            .await?;
        Ok(())
    }

    /// Records one of the four actions, refusing what the clock's phase
    /// does not allow. One open shift per person: the advisory lock
    /// serializes every write of this person's clock, so two simultaneous
    /// starts cannot both pass the check.
    ///
    /// Every reader orders a person's punches by their instant, so the
    /// punch is stamped never earlier than one microsecond after the
    /// person's latest one: the server's clock can step back (a VM's is set
    /// to its host's every few seconds) and `now()` is the instant the
    /// transaction began, before it waited for the lock. Under the lock,
    /// the order of the instants is the order the punches were recorded in.
    pub async fn act(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        action: Action,
    ) -> Result<(), ServerFnError> {
        let mut tx = pool.begin().await?;
        lock_clock(&mut tx, tenant_id, employee_id).await?;
        // The person must be the tenant's own: another tenant's legajo
        // behaves exactly like a nonexistent one.
        let known: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM employees WHERE id = $1 AND tenant_id = $2")
                .bind(employee_id)
                .bind(tenant_id)
                .fetch_optional(&mut *tx)
                .await?;
        if known.is_none() {
            return Err(ServerFnError::new(NO_LEGAJO));
        }
        let zone = company_clock::time_zone_in(&mut tx, tenant_id).await?;
        let open = open_marks(&mut tx, tenant_id, employee_id, &zone).await?;
        let phase = marks::phase(&open);
        let allowed = match action {
            Action::Start => !phase.is_open(),
            Action::Pause => phase == ClockPhase::Running,
            Action::Resume => phase == ClockPhase::Paused,
            Action::Stop => phase.is_open(),
        };
        if !allowed {
            return Err(ServerFnError::new(action.refusal()));
        }
        sqlx::query(
            "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
             SELECT $1, $2, GREATEST(now(), max(event_time) + interval '1 microsecond'), $3 \
             FROM attendance_events \
             WHERE tenant_id = $1 AND employee_id = $2 AND voided_at IS NULL",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(action.kind().as_str())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The company holidays of a range: day → name.
    pub async fn holidays(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        first: NaiveDate,
        last: NaiveDate,
    ) -> Result<std::collections::BTreeMap<NaiveDate, String>, ServerFnError> {
        let rows: Vec<(NaiveDate, String)> = sqlx::query_as(
            "SELECT day, name FROM company_holidays \
             WHERE tenant_id = $1 AND day BETWEEN $2 AND $3 \
             ORDER BY day",
        )
        .bind(tenant_id)
        .bind(first)
        .bind(last)
        .fetch_all(&mut *conn)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// The month history: one row per day of the month (newest first), each
    /// with its marks and total. Only the days that already happened are
    /// rows: the month in course ends today, so it runs from today backwards
    /// (a month still to come has no rows), never from its last day. An
    /// empty or malformed month falls back to the quarter's month in force.
    pub async fn history(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        requested: &str,
    ) -> Result<MonthHistory, ServerFnError> {
        let zone = company_clock::time_zone(pool, tenant_id).await?;
        let (server_now, _) = now_in(pool, &zone).await?;
        history_at(pool, tenant_id, employee_id, requested, server_now).await
    }

    /// [`history`] as of the instant `now`: "today", the month in course
    /// and the run still open are read at that instant in the company's
    /// zone, so a caller (a test) can fix it.
    pub async fn history_at(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        requested: &str,
        now: DateTime<Utc>,
    ) -> Result<MonthHistory, ServerFnError> {
        let zone = company_clock::time_zone(pool, tenant_id).await?;
        let local_now: NaiveDateTime =
            sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)::timestamp")
                .bind(now)
                .bind(&zone)
                .fetch_one(pool)
                .await?;
        let today = company_clock::today_at(pool, tenant_id, now).await?;
        let first = month_first_day(requested).unwrap_or_else(|| first_day_of_month(today));
        let last = month_last_day(first).unwrap_or(first);
        // The log is what already happened: the future days of the month are
        // not rows of it (they were, from the 31st backwards).
        let last = last.min(today);
        let mut conn = pool.acquire().await?;
        let (punches, holidays) = if last < first {
            (Vec::new(), std::collections::BTreeMap::new())
        } else {
            let mut punches = run_marks_of(
                &mut conn,
                tenant_id,
                &[employee_id],
                (first, last),
                today,
                &zone,
                now,
            )
            .await?;
            (
                punches.remove(&employee_id).unwrap_or_default(),
                holidays(&mut conn, tenant_id, first, last).await?,
            )
        };
        drop(conn);

        // Each run is its entry day's, whole: its punches and its time, as
        // in the time control.
        let by_day = marks::runs_by_day(&punches);
        let mut days = Vec::new();
        let mut date = first;
        while date <= last {
            let runs = by_day.get(&date).map(Vec::as_slice).unwrap_or_default();
            days.push(DayRow {
                date,
                worked_secs: marks::runs_worked_secs(runs, local_now),
                marks: runs.iter().flat_map(|run| run.iter().cloned()).collect(),
                in_course: runs.iter().any(|run| marks::is_open(run)),
                holiday: holidays.get(&date).cloned(),
            });
            let Some(next) = date.succ_opt() else {
                break;
            };
            date = next;
        }
        days.reverse();
        Ok(MonthHistory {
            month: first.format("%Y-%m").to_string(),
            label: crate::ui::calendar::month_title(first),
            previous: month_key(first.checked_sub_months(Months::new(1)).unwrap_or(first)),
            next: month_key(first.checked_add_months(Months::new(1)).unwrap_or(first)),
            today,
            days,
        })
    }

    /// "2025-12".
    pub fn month_key(day: NaiveDate) -> String {
        day.format("%Y-%m").to_string()
    }

    /// The first day of a "YYYY-MM" month string, or `None` when malformed.
    pub fn month_first_day(value: &str) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(&format!("{}-01", value.trim()), "%Y-%m-%d").ok()
    }

    /// The last day of the month containing `first`.
    pub fn month_last_day(first: NaiveDate) -> Option<NaiveDate> {
        let (year, month) = (first.year(), first.month());
        let next_first = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1)?
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1)?
        };
        next_first.pred_opt()
    }

    /// The first day of `date`'s month.
    pub fn first_day_of_month(date: NaiveDate) -> NaiveDate {
        NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date)
    }
}

//! Tests of the Reloj (S1–S3, S12 of `odd/tasks/asistencia.md`): the four
//! actions, the day total that excludes pauses, the day of a mark in the
//! company's zone, the month history and the tenant scope.
//!
//! Every test works with instants relative to the company's day, with a
//! fixed past month or with a fixed instant passed in as "now"
//! ([`ssr::history_at`]): none depends on the machine's date or year, and
//! the wall clock the rules read is always passed in.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use uuid::Uuid;

use crate::attendance::clock::ssr::Action;
use crate::attendance::clock::{self, ssr, MonthHistory, TodayClock};
use crate::attendance::marks::ClockPhase;
use crate::tenant::DEMO_ORG_ID;

/// The company's zone: the demo organization's (migration 0015).
const ZONE: &str = "America/Argentina/Buenos_Aires";

/// A legajo of the demo organization.
async fn employee(pool: &sqlx::PgPool, email: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Ríos', $2, 'Analista', '2024-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The day it is in the company's zone (never the server's `CURRENT_DATE`).
async fn today(pool: &sqlx::PgPool) -> NaiveDate {
    crate::leaves::clock::today(pool, DEMO_ORG_ID)
        .await
        .unwrap()
}

/// Writes a mark at `time` of `day` in the company's zone, as the server
/// would have recorded it.
async fn mark_at(pool: &sqlx::PgPool, employee: Uuid, day: NaiveDate, time: &str, kind: &str) {
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, (($3::date + $4::time)::timestamp AT TIME ZONE $5), $6)",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee)
    .bind(day)
    .bind(time)
    .bind(ZONE)
    .bind(kind)
    .execute(pool)
    .await
    .unwrap();
}

/// The stored kinds of one legajo, oldest first.
async fn kinds(pool: &sqlx::PgPool, employee: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT kind FROM attendance_events WHERE tenant_id = $1 AND employee_id = $2 \
         ORDER BY event_time",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The clock of a legajo.
async fn clock_of(pool: &sqlx::PgPool, employee: Uuid) -> TodayClock {
    ssr::today_clock(pool, DEMO_ORG_ID, employee).await.unwrap()
}

/// The month of a legajo, fixed so the assertions never depend on the
/// machine's date.
async fn history_of(pool: &sqlx::PgPool, employee: Uuid, month: &str) -> MonthHistory {
    ssr::history(pool, DEMO_ORG_ID, employee, month)
        .await
        .unwrap()
}

/// The outcome of an action, as `"ok"` or its message, so a wrong success
/// fails with a readable diff.
async fn outcome(pool: &sqlx::PgPool, employee: Uuid, action: Action) -> String {
    match ssr::act(pool, DEMO_ORG_ID, employee, action).await {
        Ok(()) => "ok".to_owned(),
        Err(err) => clock::refusal_text(&err),
    }
}

// ---------------------------------------------------------------------------
// S1: the four actions
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn starting_records_the_entry_and_the_clock_runs(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;

    assert_eq!(outcome(&pool, ana, Action::Start).await, "ok");

    // The entry mark, of kind `in`, dated now.
    assert_eq!(kinds(&pool, ana).await, vec!["in".to_string()]);
    let clock = clock_of(&pool, ana).await;
    assert_eq!(clock.phase, ClockPhase::Running);
    assert!(clock.entry.is_some(), "a running clock has an entry time");
    assert!(
        clock.worked_secs.abs() < 60,
        "a shift just started has worked nothing yet: {}",
        clock.worked_secs
    );
    assert_eq!(clock.today, today(&pool).await);
    assert_eq!(clock.paused_since, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn starting_twice_is_refused_and_leaves_one_mark(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Start)
        .await
        .unwrap();

    assert_eq!(
        outcome(&pool, ana, Action::Start).await,
        clock::ALREADY_OPEN,
        "a second start says what is going on"
    );
    assert_eq!(kinds(&pool, ana).await, vec!["in".to_string()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn stopping_without_an_open_shift_is_refused(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;

    assert_eq!(
        outcome(&pool, ana, Action::Stop).await,
        clock::NO_OPEN_SHIFT
    );
    assert!(kinds(&pool, ana).await.is_empty(), "nothing was written");

    // Once the shift is closed, a second stop is refused too.
    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Start)
        .await
        .unwrap();
    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Stop)
        .await
        .unwrap();
    assert_eq!(
        outcome(&pool, ana, Action::Stop).await,
        clock::NO_OPEN_SHIFT
    );
    assert_eq!(
        kinds(&pool, ana).await,
        vec!["in".to_string(), "out".to_string()]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_actions_follow_the_phase_of_the_clock(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;

    // Pausing before starting, and resuming before pausing, are refused.
    assert_eq!(outcome(&pool, ana, Action::Pause).await, clock::NOT_RUNNING);
    assert_eq!(outcome(&pool, ana, Action::Resume).await, clock::NOT_PAUSED);
    assert!(kinds(&pool, ana).await.is_empty());

    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Start)
        .await
        .unwrap();
    assert_eq!(outcome(&pool, ana, Action::Resume).await, clock::NOT_PAUSED);

    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Pause)
        .await
        .unwrap();
    let paused = clock_of(&pool, ana).await;
    assert_eq!(paused.phase, ClockPhase::Paused);
    assert!(paused.paused_since.is_some(), "the pause in course shows");
    assert_eq!(
        outcome(&pool, ana, Action::Pause).await,
        clock::NOT_RUNNING,
        "pausing twice is refused"
    );

    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Resume)
        .await
        .unwrap();
    assert_eq!(clock_of(&pool, ana).await.phase, ClockPhase::Running);

    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Stop)
        .await
        .unwrap();
    let closed = clock_of(&pool, ana).await;
    assert_eq!(closed.phase, ClockPhase::Idle);
    assert_eq!(
        kinds(&pool, ana).await,
        vec![
            "in".to_string(),
            "pause".to_string(),
            "resume".to_string(),
            "out".to_string()
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_punch_is_never_stamped_before_the_persons_latest_one(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    // The server's clock stepped back after the entry was stamped (the clock
    // of a VM is set back to its host's every few seconds): the entry is
    // later than the instant every action that follows reads.
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, now() + interval '1 minute', 'in')",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();

    for action in [Action::Pause, Action::Resume, Action::Stop] {
        assert_eq!(outcome(&pool, ana, action).await, "ok", "{action:?}");
    }

    // The punches read in the order they were recorded, and the run is
    // closed.
    assert_eq!(clock_of(&pool, ana).await.phase, ClockPhase::Idle);
    assert_eq!(
        kinds(&pool, ana).await,
        vec![
            "in".to_string(),
            "pause".to_string(),
            "resume".to_string(),
            "out".to_string()
        ]
    );
    let stamps: Vec<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT event_time FROM attendance_events WHERE tenant_id = $1 AND employee_id = $2 \
         ORDER BY event_time",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        stamps.windows(2).all(|pair| pair[0] < pair[1]),
        "no two punches share an instant: {stamps:?}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pause_is_subtracted_from_the_days_total(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let day = today(&pool).await;
    // 08:00 → 12:00 and 12:45 → 18:00: 45 minutes of pause excluded.
    mark_at(&pool, ana, day, "08:00", "in").await;
    mark_at(&pool, ana, day, "12:00", "pause").await;
    mark_at(&pool, ana, day, "12:45", "resume").await;
    mark_at(&pool, ana, day, "18:00", "out").await;

    let clock = clock_of(&pool, ana).await;
    assert_eq!(clock.phase, ClockPhase::Idle);
    assert_eq!(clock.worked_secs, 9 * 3600 + 15 * 60);
    assert_eq!(clock.paused_secs, 45 * 60);
    assert_eq!(
        clock.entry.map(|at| at.time().to_string()),
        Some("08:00:00".into())
    );
    assert_eq!(
        clock.exit.map(|at| at.time().to_string()),
        Some("18:00:00".into())
    );

    // The same total in the day row of the history.
    let month = clock.today.format("%Y-%m").to_string();
    let history = history_of(&pool, ana, &month).await;
    let row = history
        .days
        .iter()
        .find(|row| row.date == clock.today)
        .expect("today's row");
    assert_eq!(row.worked_secs, 9 * 3600 + 15 * 60);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_open_shift_counts_up_to_now(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, now() - interval '2 hours', 'in')",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();

    let clock = clock_of(&pool, ana).await;
    assert_eq!(clock.phase, ClockPhase::Running);
    assert!(
        clock.worked_secs <= 2 * 3600 + 60,
        "the run counts up to now: {}",
        clock.worked_secs
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_open_pause_is_reported_and_not_worked(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, now() - interval '2 hours', 'in'), \
                ($1, $2, now() - interval '30 minutes', 'pause')",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();

    let clock = clock_of(&pool, ana).await;
    assert_eq!(clock.phase, ClockPhase::Paused);
    // Two hours from the entry, minus the half hour of the pause: the whole
    // run's, also when it began before midnight.
    assert!(
        clock.worked_secs <= 5400 + 60,
        "worked up to now, pause excluded: {}",
        clock.worked_secs
    );
    assert!(
        (1800..=1800 + 60).contains(&clock.paused_secs),
        "paused for half an hour: {}",
        clock.paused_secs
    );
    assert!(clock.paused_since.is_some());
}

// A run belongs, whole, to the day of its entry: the night it crosses and
// its punches stay on that day's row (T7c, the rule of the time control).

/// The instant of `time` of `day` in the company's zone.
async fn instant(pool: &sqlx::PgPool, day: NaiveDate, time: &str) -> DateTime<Utc> {
    sqlx::query_scalar("SELECT ($1::date + $2::time)::timestamp AT TIME ZONE $3")
        .bind(day)
        .bind(time)
        .bind(ZONE)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A fixed day.
fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// The wall-clock time of `time` on `day`.
fn wall(day: NaiveDate, time: &str) -> NaiveDateTime {
    day.and_time(NaiveTime::parse_from_str(time, "%H:%M").unwrap())
}

/// The month of `employee` (`"YYYY-MM"`) as of `now`.
async fn month_at(
    pool: &sqlx::PgPool,
    employee: Uuid,
    month: &str,
    now: DateTime<Utc>,
) -> MonthHistory {
    ssr::history_at(pool, DEMO_ORG_ID, employee, month, now)
        .await
        .unwrap()
}

/// The row of `date` in `history`.
fn row_of(history: &MonthHistory, date: NaiveDate) -> &clock::DayRow {
    history
        .days
        .iter()
        .find(|row| row.date == date)
        .unwrap_or_else(|| panic!("no row for {date}"))
}

/// The wall-clock times of a row's punches, in order.
fn punches(row: &clock::DayRow) -> Vec<NaiveDateTime> {
    row.marks.iter().map(|mark| mark.at).collect()
}

/// Every row's worked time added up.
fn month_total(history: &MonthHistory) -> i64 {
    history.days.iter().map(|row| row.worked_secs).sum()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_shift_that_crosses_midnight_counts_on_its_entry_day(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let entry_day = day(2026, 3, 10);
    let exit_day = entry_day.succ_opt().unwrap();
    mark_at(&pool, ana, entry_day, "23:30", "in").await;
    mark_at(&pool, ana, exit_day, "06:30", "out").await;

    let march = history_of(&pool, ana, "2026-03").await;
    let entry = row_of(&march, entry_day);
    let exit = row_of(&march, exit_day);
    assert_eq!(entry.worked_secs, 7 * 3600, "the whole night");
    assert_eq!(entry.total(), "07h 00m");
    assert_eq!(entry.marks.len(), 2, "the entry day lists the exit too");
    assert_eq!(exit.worked_secs, 0);
    assert_eq!(exit.total(), "—");
    assert!(exit.marks.is_empty());
    assert_eq!(month_total(&march), 7 * 3600);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_night_run_counts_eight_hours_on_its_entry_day_and_none_on_the_next(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let entry_day = day(2026, 3, 10);
    let exit_day = day(2026, 3, 11);
    mark_at(&pool, ana, entry_day, "22:00", "in").await;
    mark_at(&pool, ana, exit_day, "06:00", "out").await;

    // The month reader, the day after.
    let now = instant(&pool, exit_day, "12:00").await;
    let march = month_at(&pool, ana, "2026-03", now).await;
    let entry = row_of(&march, entry_day);
    assert_eq!(entry.worked_secs, 8 * 3600);
    assert_eq!(
        punches(entry),
        vec![wall(entry_day, "22:00"), wall(exit_day, "06:00")]
    );
    assert!(!entry.phase().is_open());
    let exit = row_of(&march, exit_day);
    assert_eq!(exit.worked_secs, 0);
    assert!(exit.marks.is_empty());
    assert!(!exit.phase().is_open());
    assert_eq!(month_total(&march), 8 * 3600);

    // The day reader of the exit day: the run is the day before's.
    let clock = ssr::today_clock_at(&pool, DEMO_ORG_ID, ana, now)
        .await
        .unwrap();
    assert_eq!(clock.today, exit_day);
    assert_eq!(clock.phase, ClockPhase::Idle);
    assert_eq!(clock.worked_secs, 0);
    assert_eq!((clock.entry, clock.exit), (None, None));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_run_that_starts_on_the_last_day_of_a_month_counts_in_that_month(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let last = day(2026, 3, 31);
    let first = day(2026, 4, 1);
    mark_at(&pool, ana, last, "22:00", "in").await;
    mark_at(&pool, ana, first, "06:00", "out").await;
    let now = instant(&pool, day(2026, 4, 18), "12:00").await;

    let march = month_at(&pool, ana, "2026-03", now).await;
    let row = row_of(&march, last);
    assert_eq!(row.worked_secs, 8 * 3600);
    assert_eq!(
        punches(row),
        vec![wall(last, "22:00"), wall(first, "06:00")]
    );
    assert!(!row.phase().is_open(), "closed the next month");
    assert_eq!(month_total(&march), 8 * 3600);

    let april = month_at(&pool, ana, "2026-04", now).await;
    let row = row_of(&april, first);
    assert_eq!(row.worked_secs, 0);
    assert!(row.marks.is_empty(), "the exit is listed in March");
    assert_eq!(month_total(&april), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_night_run_with_a_pause_on_each_side_of_midnight_stays_on_its_entry_day(
    pool: sqlx::PgPool,
) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let entry_day = day(2026, 3, 10);
    let exit_day = day(2026, 3, 11);
    mark_at(&pool, ana, entry_day, "21:00", "in").await;
    mark_at(&pool, ana, entry_day, "23:00", "pause").await;
    mark_at(&pool, ana, entry_day, "23:30", "resume").await;
    mark_at(&pool, ana, exit_day, "01:00", "pause").await;
    mark_at(&pool, ana, exit_day, "01:30", "resume").await;
    mark_at(&pool, ana, exit_day, "05:00", "out").await;
    let now = instant(&pool, exit_day, "12:00").await;

    // 21:00→23:00, 23:30→01:00 and 01:30→05:00: seven hours, both pauses
    // excluded.
    let march = month_at(&pool, ana, "2026-03", now).await;
    let entry = row_of(&march, entry_day);
    assert_eq!(entry.worked_secs, 7 * 3600);
    assert_eq!(entry.marks.len(), 6);
    let exit = row_of(&march, exit_day);
    assert_eq!((exit.worked_secs, exit.marks.len()), (0, 0));
    assert_eq!(month_total(&march), 7 * 3600);

    let clock = ssr::today_clock_at(&pool, DEMO_ORG_ID, ana, now)
        .await
        .unwrap();
    assert_eq!(clock.worked_secs, 0);
    assert_eq!(
        clock.paused_secs, 0,
        "the pause after midnight is the 10th's"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_open_shift_started_yesterday_counts_on_yesterdays_row(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let yesterday = day(2026, 3, 10);
    let today = day(2026, 3, 11);
    mark_at(&pool, ana, yesterday, "22:00", "in").await;
    let now = instant(&pool, today, "03:00").await;

    // The clock still runs, counting the whole run since its entry.
    let clock = ssr::today_clock_at(&pool, DEMO_ORG_ID, ana, now)
        .await
        .unwrap();
    assert_eq!(clock.today, today);
    assert_eq!(clock.phase, ClockPhase::Running);
    assert_eq!(clock.worked_secs, 5 * 3600);
    assert_eq!(clock.entry, Some(wall(yesterday, "22:00")));

    // Yesterday's row holds it, en curso; today's has nothing yet.
    let march = month_at(&pool, ana, "2026-03", now).await;
    let open = row_of(&march, yesterday);
    assert_eq!(open.worked_secs, 5 * 3600);
    assert_eq!(
        open.worked_secs, clock.worked_secs,
        "the card and the row agree"
    );
    assert!(open.in_course && open.phase().is_open());
    assert_eq!(punches(open), vec![wall(yesterday, "22:00")]);
    let current = row_of(&march, today);
    assert_eq!(current.worked_secs, 0);
    assert!(current.marks.is_empty());
    assert!(!current.in_course && !current.phase().is_open());
    assert_eq!(current.total(), "—");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_stop_after_midnight_leaves_the_run_on_its_entry_day(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let yesterday = day(2026, 3, 10);
    let today = day(2026, 3, 11);
    mark_at(&pool, ana, yesterday, "23:30", "in").await;
    mark_at(&pool, ana, today, "06:30", "out").await;
    let now = instant(&pool, today, "07:00").await;

    let clock = ssr::today_clock_at(&pool, DEMO_ORG_ID, ana, now)
        .await
        .unwrap();
    assert_eq!(clock.phase, ClockPhase::Idle);
    assert_eq!(clock.worked_secs, 0, "the night is yesterday's");
    let march = month_at(&pool, ana, "2026-03", now).await;
    assert_eq!(row_of(&march, yesterday).worked_secs, 7 * 3600);
    assert_eq!(row_of(&march, yesterday).total(), "07h 00m");
    assert_eq!(row_of(&march, today).worked_secs, 0);
    assert_eq!(row_of(&march, today).total(), "—");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_split_shift_adds_both_runs_to_the_same_day(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let date = day(2026, 3, 10);
    for (time, kind) in [
        ("09:00", "in"),
        ("13:00", "out"),
        ("14:00", "in"),
        ("18:00", "out"),
    ] {
        mark_at(&pool, ana, date, time, kind).await;
    }
    let now = instant(&pool, date, "20:00").await;

    let march = month_at(&pool, ana, "2026-03", now).await;
    let row = row_of(&march, date);
    assert_eq!(row.worked_secs, 8 * 3600);
    assert_eq!(row.marks.len(), 4);
    let clock = ssr::today_clock_at(&pool, DEMO_ORG_ID, ana, now)
        .await
        .unwrap();
    assert_eq!(clock.phase, ClockPhase::Idle);
    assert_eq!(clock.worked_secs, 8 * 3600);
    assert_eq!(clock.entry, Some(wall(date, "09:00")));
    assert_eq!(clock.exit, Some(wall(date, "18:00")));
}

#[sqlx::test(migrations = "./migrations")]
async fn every_day_of_the_reloj_equals_the_time_controls(pool: sqlx::PgPool) {
    use crate::auth::{AuthUser, Role};
    use crate::control_horario::{ssr as control, ControlInput};

    let ana = employee(&pool, "ana@nexo.dev").await;
    // A night run (9th → 10th), a split shift on the 10th, a night with a
    // pause after midnight (12th → 13th) and a run still open since
    // yesterday (17th, "now" being the 18th at 03:00).
    let marks = [
        (day(2026, 3, 9), "22:00", "in"),
        (day(2026, 3, 10), "06:00", "out"),
        (day(2026, 3, 10), "09:00", "in"),
        (day(2026, 3, 10), "13:00", "out"),
        (day(2026, 3, 10), "14:00", "in"),
        (day(2026, 3, 10), "18:00", "out"),
        (day(2026, 3, 12), "21:00", "in"),
        (day(2026, 3, 13), "01:00", "pause"),
        (day(2026, 3, 13), "01:45", "resume"),
        (day(2026, 3, 13), "05:00", "out"),
        (day(2026, 3, 17), "22:00", "in"),
    ];
    for (date, time, kind) in marks {
        mark_at(&pool, ana, date, time, kind).await;
    }
    let now = instant(&pool, day(2026, 3, 18), "03:00").await;

    let reloj = month_at(&pool, ana, "2026-03", now).await;
    let rrhh = AuthUser {
        id: Uuid::new_v4(),
        tenant_id: DEMO_ORG_ID,
        email: "rrhh@nexo.dev".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    };
    let input = ControlInput {
        period: "mensual".into(),
        date: "2026-03-18".into(),
        people: vec![ana.to_string()],
        ..ControlInput::default()
    };
    let evaluated = control::evaluate_at(
        &pool,
        &rrhh,
        crate::permissions::Permission::TimeControlTeam,
        &input,
        now,
    )
    .await
    .unwrap();
    let control_days = &evaluated.days[&ana];
    assert_eq!(reloj.days.len(), 18);
    for row in &reloj.days {
        let control = control_days
            .iter()
            .find(|total| total.day.date == row.date)
            .unwrap_or_else(|| panic!("no day {} in the time control", row.date));
        assert_eq!(
            row.worked_secs / 60,
            control.worked_minutes,
            "worked minutes of {}",
            row.date
        );
        let times: Vec<NaiveDateTime> = control
            .day
            .runs
            .iter()
            .flat_map(|run| run.times.iter().copied())
            .collect();
        assert_eq!(punches(row), times, "punches of {}", row.date);
        let open = control.day.runs.iter().any(|run| run.open);
        assert_eq!(row.phase().is_open(), open, "open run of {}", row.date);
    }
    // The fixture's days, spelled out.
    assert_eq!(row_of(&reloj, day(2026, 3, 9)).worked_secs, 8 * 3600);
    assert_eq!(row_of(&reloj, day(2026, 3, 10)).worked_secs, 8 * 3600);
    assert_eq!(
        row_of(&reloj, day(2026, 3, 12)).worked_secs,
        7 * 3600 + 15 * 60
    );
    assert_eq!(row_of(&reloj, day(2026, 3, 13)).worked_secs, 0);
    assert_eq!(row_of(&reloj, day(2026, 3, 17)).worked_secs, 5 * 3600);
    assert_eq!(row_of(&reloj, day(2026, 3, 18)).worked_secs, 0);
}

// ---------------------------------------------------------------------------
// S12: the day comes from the company's zone
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_day_of_a_mark_is_the_companys_day(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    // 22:00 in Buenos Aires is already the next day in UTC.
    let day = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    mark_at(&pool, ana, day, "22:00", "in").await;
    mark_at(&pool, ana, day, "23:30", "out").await;

    let history = history_of(&pool, ana, "2026-03").await;
    let row = history
        .days
        .iter()
        .find(|row| row.date == day)
        .expect("the 10th of March");
    assert_eq!(row.marks.len(), 2, "both marks belong to the company day");
    assert_eq!(row.worked_secs, 3600 + 30 * 60);
    let next = history
        .days
        .iter()
        .find(|row| row.date == day.succ_opt().unwrap())
        .expect("the 11th of March");
    assert!(
        next.marks.is_empty(),
        "the UTC day they fall in has no marks"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_month_bounds_come_from_the_request_and_the_company_month(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;

    let january = history_of(&pool, ana, "2026-01").await;
    assert_eq!(january.month, "2026-01");
    assert_eq!(january.label, "Enero 2026");
    assert_eq!(january.previous, "2025-12");
    assert_eq!(january.next, "2026-02");
    assert_eq!(january.days.len(), 31);
    assert_eq!(
        january.days.first().map(|row| row.date),
        NaiveDate::from_ymd_opt(2026, 1, 31)
    );
    assert_eq!(
        january.days.last().map(|row| row.date),
        NaiveDate::from_ymd_opt(2026, 1, 1)
    );

    // An empty or malformed month falls back to the company's own month.
    let current = history_of(&pool, ana, "").await;
    assert_eq!(
        current.month,
        today(&pool).await.format("%Y-%m").to_string()
    );
    let malformed = history_of(&pool, ana, "2026-13").await;
    assert_eq!(malformed.month, current.month);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_month_in_course_lists_its_days_from_today_backwards(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    // "Now" is fixed: 18/03/2026 at noon in the company's zone (15:00 UTC),
    // whatever the machine's date is.
    let now = chrono::DateTime::parse_from_rfc3339("2026-03-18T15:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let today = NaiveDate::from_ymd_opt(2026, 3, 18).unwrap();
    mark_at(
        &pool,
        ana,
        NaiveDate::from_ymd_opt(2026, 3, 2).unwrap(),
        "08:00",
        "in",
    )
    .await;
    mark_at(
        &pool,
        ana,
        NaiveDate::from_ymd_opt(2026, 3, 2).unwrap(),
        "12:00",
        "out",
    )
    .await;

    let history = ssr::history_at(&pool, DEMO_ORG_ID, ana, "", now)
        .await
        .unwrap();
    assert_eq!(history.month, "2026-03");
    assert_eq!(history.today, today);
    // The rows are the days that already happened: today's first, the 1st
    // last, and never one after today (the month used to run from its last
    // day backwards).
    assert_eq!(history.days.first().map(|row| row.date), Some(today));
    assert_eq!(
        history.days.last().map(|row| row.date),
        NaiveDate::from_ymd_opt(2026, 3, 1)
    );
    assert_eq!(history.days.len(), 18);
    assert!(
        history.days.iter().all(|row| row.date <= today),
        "a future day of the month in course is a row: {:?}",
        history.days.iter().map(|row| row.date).collect::<Vec<_>>()
    );
    let second = history.days.iter().find(|row| row.date.day() == 2).unwrap();
    assert_eq!(
        second.worked_secs,
        4 * 3600,
        "the rows still carry their marks"
    );

    // A month still to come has nothing to show: nothing happened there.
    assert_eq!(history.next, "2026-04");
    let ahead = ssr::history_at(&pool, DEMO_ORG_ID, ana, &history.next, now)
        .await
        .unwrap();
    assert_eq!(ahead.month, "2026-04");
    assert!(ahead.days.is_empty(), "a future month has no days");
    // A past month is whole.
    let february = ssr::history_at(&pool, DEMO_ORG_ID, ana, "2026-02", now)
        .await
        .unwrap();
    assert_eq!(february.days.len(), 28);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_history_has_a_row_per_day_with_its_marks(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    mark_at(
        &pool,
        ana,
        NaiveDate::from_ymd_opt(2026, 2, 3).unwrap(),
        "08:00",
        "in",
    )
    .await;
    mark_at(
        &pool,
        ana,
        NaiveDate::from_ymd_opt(2026, 2, 3).unwrap(),
        "17:00",
        "out",
    )
    .await;

    let february = history_of(&pool, ana, "2026-02").await;
    assert_eq!(february.days.len(), 28);
    let worked = february
        .days
        .iter()
        .find(|row| row.date == NaiveDate::from_ymd_opt(2026, 2, 3).unwrap())
        .unwrap();
    assert_eq!(worked.worked_secs, 9 * 3600);
    assert_eq!(worked.marks.len(), 2);
    assert_eq!(worked.marks[0].kind, crate::attendance::marks::MarkKind::In);
    assert_eq!(worked.total(), "09h 00m");
    let empty = february
        .days
        .iter()
        .find(|row| row.date == NaiveDate::from_ymd_opt(2026, 2, 4).unwrap())
        .unwrap();
    assert!(empty.marks.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn weekends_and_holidays_show_zero_hours_and_a_plain_day_shows_nothing(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    // 07/03/2026 is a Saturday, 09/03/2026 a Monday.
    let saturday = NaiveDate::from_ymd_opt(2026, 3, 7).unwrap();
    let monday = NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) \
         VALUES ($1, $2, 'Feriado de prueba', 'holiday')",
    )
    .bind(DEMO_ORG_ID)
    .bind(monday)
    .execute(&pool)
    .await
    .unwrap();

    let march = history_of(&pool, ana, "2026-03").await;
    let weekend = march.days.iter().find(|row| row.date == saturday).unwrap();
    assert!(weekend.marks.is_empty());
    assert_eq!(weekend.total(), "00h 00m");
    let holiday = march.days.iter().find(|row| row.date == monday).unwrap();
    assert_eq!(holiday.holiday.as_deref(), Some("Feriado de prueba"));
    assert_eq!(holiday.total(), "00h 00m");
    // A plain working day without marks shows no total at all.
    let tuesday = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    let plain = march.days.iter().find(|row| row.date == tuesday).unwrap();
    assert_eq!(plain.holiday, None);
    assert_eq!(plain.total(), "—");
}

// ---------------------------------------------------------------------------
// Scope: one's own marks, one tenant, one open shift
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_person_only_sees_and_operates_their_own_marks(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let beto = employee(&pool, "beto@nexo.dev").await;

    ssr::act(&pool, DEMO_ORG_ID, ana, Action::Start)
        .await
        .unwrap();

    let other = clock_of(&pool, beto).await;
    assert_eq!(other.phase, ClockPhase::Idle, "Beto's clock is his own");
    let month = other.today.format("%Y-%m").to_string();
    let other_history = history_of(&pool, beto, &month).await;
    assert!(
        other_history.days.iter().all(|row| row.marks.is_empty()),
        "Ana's marks never show in Beto's history"
    );

    // Beto's start does not touch Ana's shift either.
    ssr::act(&pool, DEMO_ORG_ID, beto, Action::Start)
        .await
        .unwrap();
    assert_eq!(kinds(&pool, ana).await, vec!["in".to_string()]);
    assert_eq!(kinds(&pool, beto).await, vec!["in".to_string()]);
    assert_eq!(clock_of(&pool, ana).await.phase, ClockPhase::Running);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_employee_of_another_tenant_is_refused_like_a_missing_one(pool: sqlx::PgPool) {
    let (other_org,): (Uuid,) = sqlx::query_as(
        "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let foreign: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.dev', 'Vendedor', '2023-01-02') RETURNING id",
    )
    .bind(other_org)
    .fetch_one(&pool)
    .await
    .unwrap();

    for action in [Action::Start, Action::Stop, Action::Pause, Action::Resume] {
        assert_eq!(
            outcome(&pool, foreign, action).await,
            clock::NO_LEGAJO,
            "{action:?}"
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attendance_events")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0, "a refusal never writes");

    // And their marks never reach another company's history.
    let ana = employee(&pool, "ana@nexo.dev").await;
    mark_at(
        &pool,
        ana,
        NaiveDate::from_ymd_opt(2026, 3, 10).unwrap(),
        "08:00",
        "in",
    )
    .await;
    let foreign_history = ssr::history(&pool, other_org, foreign, "2026-03")
        .await
        .unwrap();
    assert!(foreign_history.days.iter().all(|row| row.marks.is_empty()));
}

/// A second company with one legajo of its own.
async fn other_company(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    let (other_org,): (Uuid,) = sqlx::query_as(
        "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let foreign: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.dev', 'Vendedor', '2023-01-02') RETURNING id",
    )
    .bind(other_org)
    .fetch_one(pool)
    .await
    .unwrap();
    (other_org, foreign)
}

/// Writes a mark of `tenant_id` on `employee`, at `time` of `day` in the
/// company's zone or (`day` = `None`) at the database's instant, without
/// asking whose legajo it is: the rows a broken import or another company
/// could leave behind.
async fn raw_mark(
    pool: &sqlx::PgPool,
    tenant_id: Uuid,
    employee: Uuid,
    at: Option<(NaiveDate, &str)>,
    kind: &str,
) {
    match at {
        Some((day, time)) => sqlx::query(
            "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
             VALUES ($1, $2, (($3::date + $4::time)::timestamp AT TIME ZONE $5), $6)",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(day)
        .bind(time)
        .bind(ZONE)
        .bind(kind),
        None => sqlx::query(
            "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
             VALUES ($1, $2, now(), $3)",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(kind),
    }
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn another_companys_marks_never_open_show_or_block_this_companys_clock(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let (other_org, foreign) = other_company(&pool).await;
    let march = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    let now = chrono::DateTime::parse_from_rfc3339("2026-03-18T15:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);

    // The other company's rows on Ana's legajo — an open entry right now
    // and a closed day in March — and its own legajo's open entry…
    raw_mark(&pool, other_org, ana, None, "in").await;
    raw_mark(&pool, other_org, ana, Some((march, "08:00")), "in").await;
    raw_mark(&pool, other_org, ana, Some((march, "17:00")), "out").await;
    raw_mark(&pool, other_org, foreign, None, "in").await;
    // …and a row of this company typed on the other company's legajo.
    raw_mark(&pool, DEMO_ORG_ID, foreign, Some((march, "09:00")), "in").await;

    // They never open Ana's clock…
    let clock = clock_of(&pool, ana).await;
    assert_eq!(
        clock.phase,
        ClockPhase::Idle,
        "another company opened Ana's day"
    );
    assert_eq!(clock.worked_secs, 0);
    // …never show in her month…
    let history = ssr::history_at(&pool, DEMO_ORG_ID, ana, "2026-03", now)
        .await
        .unwrap();
    assert!(
        history
            .days
            .iter()
            .all(|row| row.marks.is_empty() && row.worked_secs == 0),
        "another company's marks reached Ana's history"
    );
    // …the other company's legajo reads like a missing one here…
    let foreign_history = ssr::history_at(&pool, DEMO_ORG_ID, foreign, "2026-03", now)
        .await
        .unwrap();
    assert!(foreign_history.days.iter().all(|row| row.marks.is_empty()));
    let missing = ssr::history_at(&pool, DEMO_ORG_ID, Uuid::new_v4(), "2026-03", now)
        .await
        .unwrap();
    assert!(missing.days.iter().all(|row| row.marks.is_empty()));

    // …and never block her start, which is judged on her own marks only.
    assert_eq!(outcome(&pool, ana, Action::Start).await, "ok");
    assert_eq!(clock_of(&pool, ana).await.phase, ClockPhase::Running);
    assert_eq!(kinds(&pool, ana).await, vec!["in".to_string()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_simultaneous_starts_leave_exactly_one_open_shift(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;

    let (first, second) = tokio::join!(
        ssr::act(&pool, DEMO_ORG_ID, ana, Action::Start),
        ssr::act(&pool, DEMO_ORG_ID, ana, Action::Start),
    );
    let results = [first, second];
    let accepted = results.iter().filter(|result| result.is_ok()).count();
    let refused = results
        .iter()
        .filter(|result| {
            result
                .as_ref()
                .err()
                .is_some_and(|err| clock::refusal_text(err) == clock::ALREADY_OPEN)
        })
        .count();
    assert_eq!(
        (accepted, refused),
        (1, 1),
        "one start wins, the other is refused: {results:?}"
    );
    assert_eq!(kinds(&pool, ana).await, vec!["in".to_string()]);
    assert_eq!(clock_of(&pool, ana).await.phase, ClockPhase::Running);
}

// ---------------------------------------------------------------------------
// S1: the line under the counter
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_line_shows_the_shift_the_entry_and_the_pause(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;
    let (shift,): (Uuid,) =
        sqlx::query_as("SELECT id FROM shifts WHERE tenant_id = $1 AND name = 'Mañana'")
            .bind(DEMO_ORG_ID)
            .fetch_one(&pool)
            .await
            .unwrap();
    let day = today(&pool).await;
    sqlx::query(
        "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .bind(day)
    .bind(shift)
    .execute(&pool)
    .await
    .unwrap();
    mark_at(&pool, ana, day, "08:03", "in").await;

    let running = clock_of(&pool, ana).await;
    assert_eq!(
        running.shift.as_ref().map(|line| line.text()),
        Some("Mañana · 09:00 a 17:00".to_owned())
    );
    assert_eq!(running.line(), "Mañana · 09:00 a 17:00 · Entrada 08:03");

    mark_at(&pool, ana, day, "11:20", "pause").await;
    let paused = clock_of(&pool, ana).await;
    assert_eq!(paused.phase, ClockPhase::Paused);
    assert!(
        paused.line().contains("Pausa desde 11:20"),
        "the pause line: {}",
        paused.line()
    );
    assert!(
        paused.line().ends_with("acumulado"),
        "the accumulated pause: {}",
        paused.line()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_counter_snapshot_is_the_servers_instant(pool: sqlx::PgPool) {
    let ana = employee(&pool, "ana@nexo.dev").await;

    let clock = clock_of(&pool, ana).await;
    let now: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT now()")
        .fetch_one(&pool)
        .await
        .unwrap();
    // The instant the browser counts from is the server's, within a minute.
    assert!(
        (now - clock.server_now).num_seconds().abs() < 60,
        "the snapshot is taken now"
    );
}

// ---------------------------------------------------------------------------
// Failures through the endpoints
// ---------------------------------------------------------------------------

/// What the Reloj's endpoint answers when the database fails: the failure
/// is logged on the server and the person reads a sentence, never the
/// database's text. The constraint is the one an out-of-date database had
/// (migration 0004: only `in` and `out`), so a pause fails exactly as it
/// did on `/panel/asistencia`.
#[sqlx::test(migrations = "./migrations")]
async fn a_database_failure_on_the_clock_reaches_the_person_as_a_sentence(pool: sqlx::PgPool) {
    use axum::body::{to_bytes, Body};
    use axum::http::header::{CONTENT_TYPE, COOKIE, SET_COOKIE};
    use axum::http::{Request, StatusCode};
    use leptos::server_fn::ServerFn;
    use tower::ServiceExt;

    const PASSWORD: &str = "reloj-pass-123";
    let ana = employee(&pool, "ana@nexo.test").await;
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, 'ana@nexo.test', $2, 'employee', $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(crate::auth::ssr::hash_password(PASSWORD).unwrap())
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();
    let app = crate::router::build_router(
        pool.clone(),
        leptos::config::get_configuration(None)
            .unwrap()
            .leptos_options,
    );
    let post = |path: &'static str, body: String, cookie: Option<String>| {
        let app = app.clone();
        async move {
            let mut request = Request::builder()
                .method("POST")
                .uri(path)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
            if let Some(cookie) = cookie {
                request = request.header(COOKIE, cookie);
            }
            let response = app
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let cookie = response
                .headers()
                .get(SET_COOKIE)
                .and_then(|value| value.to_str().unwrap().split(';').next())
                .map(str::to_owned);
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            (status, cookie, String::from_utf8(bytes.to_vec()).unwrap())
        }
    };
    let (status, session, text) = post(
        crate::auth::Login::PATH,
        format!("email=ana%40nexo.test&password={PASSWORD}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let session = session.expect("login sets the session cookie");

    let (status, _, text) = post(
        clock::StartShift::PATH,
        String::new(),
        Some(session.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    sqlx::query(
        "ALTER TABLE attendance_events DROP CONSTRAINT attendance_events_kind_check, \
         ADD CONSTRAINT attendance_events_kind_check CHECK (kind IN ('in', 'out'))",
    )
    .execute(&pool)
    .await
    .unwrap();

    let (status, _, text) = post(
        clock::PauseShift::PATH,
        String::new(),
        Some(session.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(
        text.contains(crate::leaves::failures::UNEXPECTED_FAILURE),
        "{text}"
    );
    assert!(!text.contains("error returned from database"), "{text}");
    assert!(!text.contains("attendance_events_kind_check"), "{text}");
    assert_eq!(
        kinds(&pool, ana).await,
        vec!["in".to_string()],
        "nothing written"
    );

    // A refusal of the Reloj still reads as it is.
    let (status, _, text) = post(clock::StartShift::PATH, String::new(), Some(session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(clock::ALREADY_OPEN), "{text}");
}

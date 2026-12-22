//! The time control on the database and through its endpoint (S5, S6 and
//! S16 of `odd/tasks/asistencia.md`, T6): each incident and each state at
//! its boundaries, night and split shifts on the right day, the published
//! schedule as the only "scheduled", the periods and their cap, and who
//! sees whom.
//!
//! Every rule is read through [`ssr::report_at`], the server function's own
//! body with "now" passed in (as [`crate::attendance::clock::ssr::history_at`]
//! does): the dates are fixed days of December 2026 and no assertion reads
//! the machine's clock.

use axum::body::{to_bytes, Body};
use axum::http::{
    header::{ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::ssr;
use super::{
    ControlInput, ControlReport, Incident, IncidentCount, PersonLine, Presence, DENIED,
    RANGE_BACKWARDS, RANGE_TOO_LONG,
};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;
use crate::turnos::assignment::ssr::{self as schedule, View};
use crate::turnos::schedule::{
    PatternAssignmentDetails, PatternAssignmentInput, ShiftEntryDetails, ShiftEntryInput,
    DATE_INVALID,
};
use crate::turnos::types::{PatternDayInput, PatternInput, RangeInput, ShiftInput};

pub(super) const PASSWORD: &str = "control-pass-123";
/// The demo company's zone (migration 0015).
pub(super) const ZONE: &str = "America/Argentina/Buenos_Aires";
/// A Wednesday.
pub(super) const D: &str = "2026-12-09";
pub(super) const NEXT: &str = "2026-12-10";

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

pub(super) fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

/// A legajo of the demo organization.
pub(super) async fn employee(
    pool: &sqlx::PgPool,
    first: &str,
    manager: Option<Uuid>,
    area: Option<Uuid>,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
                                manager_id, department_id) \
         VALUES ($1, $2, 'Prueba', $3, 'Analista', '2024-03-01', $4, $5) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first)
    .bind(format!("{}@control.test", first.to_lowercase()))
    .bind(manager)
    .bind(area)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A user signing in as `role`, with `legajo`.
pub(super) async fn user(pool: &sqlx::PgPool, email: &str, role: Role, legajo: Option<Uuid>) {
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .bind(legajo)
    .execute(pool)
    .await
    .unwrap();
}

/// An área of the demo organization.
async fn area(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The caller as the server fn sees them.
pub(super) fn as_user(role: Role, employee_id: Option<Uuid>) -> AuthUser {
    AuthUser {
        id: Uuid::new_v4(),
        tenant_id: DEMO_ORG_ID,
        email: "quien@control.test".into(),
        role,
        employee_id,
        employee_full_name: Some("Quien Prueba".into()),
    }
}

pub(super) fn admin() -> AuthUser {
    as_user(Role::Admin, None)
}

/// The id of the seeded shift `name`.
pub(super) async fn shift_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM shifts WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A shift of the repository with `ranges`.
pub(super) async fn new_shift(pool: &sqlx::PgPool, name: &str, ranges: &[(&str, &str)]) -> Uuid {
    crate::turnos::server::ssr::create(
        pool,
        DEMO_ORG_ID,
        &ShiftInput {
            name: name.into(),
            color: String::new(),
            ranges: ranges
                .iter()
                .map(|(start, end)| RangeInput::new(*start, *end))
                .collect(),
            description: String::new(),
        },
    )
    .await
    .unwrap()
}

/// Assigns `shift` to `people` on `day` (a draft until [`publish`]).
pub(super) async fn assign(
    pool: &sqlx::PgPool,
    people: &[Uuid],
    shift: Uuid,
    day: &str,
    holidays: bool,
) {
    schedule::assign_shift(
        pool,
        DEMO_ORG_ID,
        View::Admin,
        &ShiftEntryInput {
            employee_ids: people.iter().map(Uuid::to_string).collect(),
            details: ShiftEntryDetails {
                date: day.into(),
                shift_id: shift.to_string(),
                new_shift: None,
                frequency: String::new(),
                until: String::new(),
                include_holidays: holidays,
            },
        },
    )
    .await
    .unwrap();
}

/// Publishes every pending change of the company.
pub(super) async fn publish(pool: &sqlx::PgPool) {
    schedule::publish(pool, DEMO_ORG_ID, View::Admin)
        .await
        .unwrap();
}

/// A mark at `time` (`HH:MM[:SS]`) of `day` in the company's zone.
pub(super) async fn mark(pool: &sqlx::PgPool, employee: Uuid, day: &str, time: &str, kind: &str) {
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, (($3::date + $4::time)::timestamp AT TIME ZONE $5), $6)",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee)
    .bind(date(day))
    .bind(time)
    .bind(ZONE)
    .bind(kind)
    .execute(pool)
    .await
    .unwrap();
}

/// The instant of `time` of `day` in the company's zone.
pub(super) async fn instant(pool: &sqlx::PgPool, day: &str, time: &str) -> DateTime<Utc> {
    sqlx::query_scalar("SELECT ($1::date + $2::time)::timestamp AT TIME ZONE $3")
        .bind(date(day))
        .bind(time)
        .bind(ZONE)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// An approved leave of `employee` on `day`.
pub(super) async fn approved_leave(pool: &sqlx::PgPool, employee: Uuid, day: &str) {
    let kind: Uuid = sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date, \
                                    status) \
         VALUES ($1, $2, $3, $4, $4, 'approved')",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee)
    .bind(kind)
    .bind(date(day))
    .execute(pool)
    .await
    .unwrap();
}

/// A company holiday on `day`.
pub(super) async fn holiday(pool: &sqlx::PgPool, day: &str, name: &str) {
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2, $3, 'holiday')",
    )
    .bind(DEMO_ORG_ID)
    .bind(date(day))
    .bind(name)
    .execute(pool)
    .await
    .unwrap();
}

/// The daily view of `day`.
pub(super) fn daily(day: &str) -> ControlInput {
    ControlInput {
        date: day.into(),
        ..ControlInput::default()
    }
}

/// The report of `input` for `user` at `time` of `on`.
pub(super) async fn report(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    input: &ControlInput,
    on: &str,
    time: &str,
) -> ControlReport {
    let now = instant(pool, on, time).await;
    ssr::report_at(pool, user, input, now).await.unwrap()
}

/// The row of `employee`.
pub(super) fn row(report: &ControlReport, employee: Uuid) -> &PersonLine {
    report
        .rows
        .iter()
        .find(|line| line.person.id == employee)
        .unwrap_or_else(|| panic!("no row for {employee}: {report:?}"))
}

/// The incidents of `employee`'s row.
pub(super) fn incidents(report: &ControlReport, employee: Uuid) -> Vec<Incident> {
    row(report, employee)
        .incidents
        .iter()
        .map(|count| count.incident)
        .collect()
}

pub(super) fn names(report: &ControlReport) -> Vec<String> {
    report
        .rows
        .iter()
        .map(|line| line.person.name.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// Absence, leave, holiday, drafts, the future and "aún no marcó"
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn absent_once_the_start_passed_and_never_on_leave_draft_or_future(pool: sqlx::PgPool) {
    let ana = employee(&pool, "Ana", None, None).await;
    let flor = employee(&pool, "Flor", None, None).await;
    let hugo = employee(&pool, "Hugo", None, None).await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[ana, flor], manana, D, false).await;
    assign(&pool, &[ana], manana, NEXT, false).await;
    publish(&pool).await;
    approved_leave(&pool, flor, D).await;
    // Hugo's shift is still a draft: nothing is scheduled for him.
    assign(&pool, &[hugo], manana, D, false).await;

    // At the start exactly nobody is absent yet; they have not punched.
    let at_start = report(&pool, &admin(), &daily(D), D, "09:00").await;
    assert_eq!(incidents(&at_start, ana), Vec::new());
    assert_eq!(row(&at_start, ana).state, Some(Presence::NotYet));
    assert_eq!(row(&at_start, ana).scheduled_minutes, 8 * 60);

    // A second later Ana is absent.
    let late = report(&pool, &admin(), &daily(D), D, "09:00:01").await;
    assert_eq!(incidents(&late, ana), vec![Incident::Absent]);
    assert_eq!(row(&late, ana).state, Some(Presence::NotYet));
    assert_eq!(row(&late, ana).difference(), -8 * 60);
    // The leave is its own incident, schedules nothing and waits for nobody.
    assert_eq!(incidents(&late, flor), vec![Incident::Leave]);
    assert_eq!(row(&late, flor).scheduled_minutes, 0);
    assert_eq!(row(&late, flor).state, Some(Presence::Inactive));
    assert!(row(&late, flor).day.as_ref().unwrap().leave);
    // A draft is not scheduled.
    assert_eq!(incidents(&late, hugo), Vec::new());
    assert_eq!(row(&late, hugo).scheduled_minutes, 0);
    assert!(row(&late, hugo).day.as_ref().unwrap().shifts.is_empty());
    assert_eq!(row(&late, hugo).state, Some(Presence::Inactive));

    // Tomorrow is scheduled and still carries nothing, and has no state.
    let tomorrow = report(&pool, &admin(), &daily(NEXT), D, "18:00").await;
    assert_eq!(row(&tomorrow, ana).scheduled_minutes, 8 * 60);
    assert_eq!(incidents(&tomorrow, ana), Vec::new());
    assert_eq!(row(&tomorrow, ana).state, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_holiday_without_its_shift_is_no_absence_and_one_that_keeps_it_is(pool: sqlx::PgPool) {
    let gabi = employee(&pool, "Gabi", None, None).await;
    let lu = employee(&pool, "Lu", None, None).await;
    let manana = shift_id(&pool, "Mañana").await;
    holiday(&pool, D, "Feriado de prueba").await;
    assign(&pool, &[gabi], manana, D, false).await;
    assign(&pool, &[lu], manana, D, true).await;
    publish(&pool).await;

    let over = report(&pool, &admin(), &daily(D), NEXT, "10:00").await;
    let gabi_day = row(&over, gabi).day.clone().unwrap();
    assert_eq!(gabi_day.holiday.as_deref(), Some("Feriado de prueba"));
    assert!(gabi_day.shifts.is_empty());
    assert_eq!(incidents(&over, gabi), Vec::new());
    assert_eq!(row(&over, gabi).scheduled_minutes, 0);
    // "Incluir feriados": the shift stands, and so does the absence.
    assert_eq!(incidents(&over, lu), vec![Incident::Absent]);
}

// ---------------------------------------------------------------------------
// Late, shortfall, overtime, forgotten, working
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn late_shortfall_overtime_and_forgotten_at_their_boundaries(pool: sqlx::PgPool) {
    let beto = employee(&pool, "Beto", None, None).await;
    let caro = employee(&pool, "Caro", None, None).await;
    let dani = employee(&pool, "Dani", None, None).await;
    let eli = employee(&pool, "Eli", None, None).await;
    let fede = employee(&pool, "Fede", None, None).await;
    let gus = employee(&pool, "Gus", None, None).await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[beto, caro, dani, eli, fede, gus], manana, D, false).await;
    publish(&pool).await;
    // On time, to the minute.
    mark(&pool, beto, D, "09:00", "in").await;
    mark(&pool, beto, D, "17:00", "out").await;
    // A minute late, and out a minute later: late, and exactly the hours.
    mark(&pool, caro, D, "09:01", "in").await;
    mark(&pool, caro, D, "17:01", "out").await;
    // A second short of the hours.
    mark(&pool, dani, D, "09:00", "in").await;
    mark(&pool, dani, D, "16:59:59", "out").await;
    // A minute over.
    mark(&pool, eli, D, "09:00", "in").await;
    mark(&pool, eli, D, "17:01", "out").await;
    // In, and never out.
    mark(&pool, fede, D, "09:00", "in").await;
    // In, and paused.
    mark(&pool, gus, D, "09:00", "in").await;
    mark(&pool, gus, D, "12:00", "pause").await;

    let evening = report(&pool, &admin(), &daily(D), D, "17:02").await;
    assert_eq!(incidents(&evening, beto), Vec::new());
    assert_eq!(row(&evening, beto).worked_minutes, 8 * 60);
    assert_eq!(row(&evening, beto).state, Some(Presence::Inactive));
    assert_eq!(incidents(&evening, caro), vec![Incident::Late]);
    // Before the day is over a short day is not a shortfall yet.
    assert_eq!(incidents(&evening, dani), Vec::new());
    assert_eq!(row(&evening, dani).difference(), -1);
    assert_eq!(incidents(&evening, eli), vec![Incident::Overtime]);
    assert_eq!(row(&evening, eli).difference(), 1);
    assert_eq!(row(&evening, fede).state, Some(Presence::Working));
    assert_eq!(row(&evening, gus).state, Some(Presence::Working), "paused");
    let fede_day = row(&evening, fede).day.clone().unwrap();
    assert!(fede_day.runs[0].open);
    assert_eq!(super::filters::punches(&fede_day), "09:00 - sin salida");

    // The last second of the day: still nothing forgotten.
    let midnight_less = report(&pool, &admin(), &daily(D), D, "23:59:59").await;
    assert!(!incidents(&midnight_less, fede).contains(&Incident::Forgotten));
    assert!(!incidents(&midnight_less, dani).contains(&Incident::Shortfall));

    // Once the day is over.
    let over = report(&pool, &admin(), &daily(D), NEXT, "00:00").await;
    assert_eq!(incidents(&over, dani), vec![Incident::Shortfall]);
    assert_eq!(incidents(&over, beto), Vec::new());
    assert!(incidents(&over, fede).contains(&Incident::Forgotten));
    assert!(incidents(&over, gus).contains(&Incident::Forgotten));
    assert_eq!(row(&over, beto).state, None, "no state on a past day");
}

#[sqlx::test(migrations = "./migrations")]
async fn night_and_split_shifts_are_worked_on_their_own_day(pool: sqlx::PgPool) {
    let ivan = employee(&pool, "Ivan", None, None).await;
    let juan = employee(&pool, "Juan", None, None).await;
    let kari = employee(&pool, "Kari", None, None).await;
    let noche = shift_id(&pool, "Noche").await;
    let partido = new_shift(&pool, "Partido", &[("09:00", "13:00"), ("14:00", "18:00")]).await;
    assign(&pool, &[ivan, juan], noche, D, false).await;
    assign(&pool, &[kari], partido, D, false).await;
    publish(&pool).await;
    mark(&pool, ivan, D, "22:00", "in").await;
    mark(&pool, ivan, NEXT, "06:00", "out").await;
    mark(&pool, juan, D, "22:00", "in").await;
    mark(&pool, kari, D, "09:00", "in").await;
    mark(&pool, kari, D, "13:00", "out").await;
    mark(&pool, kari, D, "14:00", "in").await;
    mark(&pool, kari, D, "18:00", "out").await;

    let after = report(&pool, &admin(), &daily(D), NEXT, "12:00").await;
    let night = row(&after, ivan);
    assert_eq!(
        (night.scheduled_minutes, night.worked_minutes),
        (8 * 60, 8 * 60)
    );
    assert_eq!(incidents(&after, ivan), Vec::new());
    assert_eq!(
        super::filters::punches(night.day.as_ref().unwrap()),
        "22:00 - 06:00"
    );
    let split = row(&after, kari);
    assert_eq!(
        (split.scheduled_minutes, split.worked_minutes),
        (8 * 60, 8 * 60)
    );
    assert_eq!(incidents(&after, kari), Vec::new());
    let split_day = split.day.clone().unwrap();
    assert_eq!(
        super::filters::punches(&split_day),
        "09:00 - 13:00, 14:00 - 18:00"
    );
    assert_eq!(split_day.shifts[0].ranges, "09:00 a 13:00 y 14:00 a 18:00");
    // The next morning has nothing of the night.
    let next = report(&pool, &admin(), &daily(NEXT), NEXT, "12:00").await;
    assert_eq!(row(&next, ivan).worked_minutes, 0);
    assert_eq!(incidents(&next, ivan), Vec::new());

    // A night still open: working at 03:00 of the next day, forgotten once
    // the night's day is over at 06:00.
    let at_three = report(&pool, &admin(), &daily(NEXT), NEXT, "03:00").await;
    assert_eq!(row(&at_three, juan).state, Some(Presence::Working));
    let before_end = report(&pool, &admin(), &daily(D), NEXT, "05:59").await;
    assert!(!incidents(&before_end, juan).contains(&Incident::Forgotten));
    let at_end = report(&pool, &admin(), &daily(D), NEXT, "06:00").await;
    assert!(incidents(&at_end, juan).contains(&Incident::Forgotten));
}

#[sqlx::test(migrations = "./migrations")]
async fn friday_run_closed_on_monday_is_complete_in_both_periods(pool: sqlx::PgPool) {
    let (fri, sun, mon) = ("2026-12-11", "2026-12-13", "2026-12-14");
    let team = company(&pool).await;
    for person in [team.ana, team.dani] {
        mark(&pool, person, fri, "09:00", "in").await;
        mark(&pool, person, fri, "17:00", "pause").await;
        mark(&pool, person, mon, "08:00", "resume").await;
        mark(&pool, person, mon, "09:00", "out").await;
    }
    let leader = as_user(Role::Leader, Some(team.lead));
    let range = ControlInput {
        period: super::Period::Custom.slug().into(),
        from: fri.into(),
        to: sun.into(),
        ..ControlInput::default()
    };
    let daily = report(&pool, &leader, &daily(fri), mon, "12:00").await;
    let totals = report(&pool, &leader, &range, mon, "12:00").await;
    for result in [&daily, &totals] {
        assert_eq!(names(result), ["Ana Prueba", "Beto Prueba", "Caro Prueba"]);
        assert_eq!(row(result, team.ana).worked_minutes, 9 * 60);
        assert!(!incidents(result, team.ana).contains(&Incident::Forgotten));
    }
    let day = row(&daily, team.ana).day.as_ref().unwrap();
    assert_eq!(
        super::filters::punches(day),
        "09:00 - 17:00 - 08:00 - 09:00"
    );
    assert!(!day.runs[0].open);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_open_row_names_the_pattern_of_the_shift(pool: sqlx::PgPool) {
    let mora = employee(&pool, "Mora", None, None).await;
    let manana = shift_id(&pool, "Mañana").await;
    let pattern = crate::turnos::server::ssr::create_pattern(
        &pool,
        DEMO_ORG_ID,
        &PatternInput {
            name: "Fija oficina".into(),
            description: String::new(),
            days: vec![PatternDayInput::of(manana), PatternDayInput::rest()],
        },
    )
    .await
    .unwrap();
    schedule::assign_pattern(
        &pool,
        DEMO_ORG_ID,
        View::Admin,
        &PatternAssignmentInput {
            employee_ids: vec![mora.to_string()],
            details: PatternAssignmentDetails {
                pattern_id: pattern.to_string(),
                start_date: D.into(),
                repeat: true,
                until: String::new(),
                include_holidays: false,
            },
        },
    )
    .await
    .unwrap();
    publish(&pool).await;

    let worked = report(&pool, &admin(), &daily(D), D, "08:00").await;
    let shift = &row(&worked, mora).day.as_ref().unwrap().shifts[0];
    assert_eq!(shift.name, "Mañana");
    assert_eq!(shift.pattern.as_deref(), Some("Fija oficina"));
    assert_eq!(
        (shift.minutes, shift.ranges.as_str()),
        (480, "09:00 a 17:00")
    );
    let rest = report(&pool, &admin(), &daily(NEXT), D, "08:00").await;
    assert!(row(&rest, mora).day.as_ref().unwrap().rest);
    assert_eq!(row(&rest, mora).scheduled_minutes, 0);
}

// ---------------------------------------------------------------------------
// Periods
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn longer_periods_add_up_the_days_and_count_each_incident(pool: sqlx::PgPool) {
    let ana = employee(&pool, "Ana", None, None).await;
    let manana = shift_id(&pool, "Mañana").await;
    // Thursday absent, Friday five minutes late (the 7th and the 8th are
    // the demo company's holidays, migration 0018).
    assign(&pool, &[ana], manana, "2026-12-10", false).await;
    assign(&pool, &[ana], manana, "2026-12-11", false).await;
    assign(&pool, &[ana], manana, "2026-12-14", false).await;
    publish(&pool).await;
    mark(&pool, ana, "2026-12-11", "09:05", "in").await;
    mark(&pool, ana, "2026-12-11", "17:00", "out").await;

    let week = ControlInput {
        period: "semanal".into(),
        date: "2026-12-09".into(),
        ..ControlInput::default()
    };
    let weekly = report(&pool, &admin(), &week, "2026-12-14", "08:00").await;
    assert_eq!(
        (weekly.start, weekly.end),
        (date("2026-12-07"), date("2026-12-13"))
    );
    let line = row(&weekly, ana);
    assert_eq!(line.scheduled_minutes, 2 * 480);
    assert_eq!(line.worked_minutes, 475);
    assert_eq!(line.state, None);
    assert_eq!(line.day, None);
    assert_eq!(
        line.incidents,
        vec![
            IncidentCount {
                incident: Incident::Late,
                days: 1
            },
            IncidentCount {
                incident: Incident::Absent,
                days: 1
            },
            IncidentCount {
                incident: Incident::Shortfall,
                days: 1
            },
        ]
    );

    // The month holds the 14th too, which has not started yet.
    let month = ControlInput {
        period: "mensual".into(),
        date: "2026-12-20".into(),
        ..ControlInput::default()
    };
    let monthly = report(&pool, &admin(), &month, "2026-12-14", "08:00").await;
    assert_eq!(
        (monthly.start, monthly.end),
        (date("2026-12-01"), date("2026-12-31"))
    );
    assert_eq!(row(&monthly, ana).scheduled_minutes, 3 * 480);
    assert_eq!(row(&monthly, ana).incidents.len(), 3);

    // Without a date, the period is the company's today.
    let today = report(
        &pool,
        &admin(),
        &ControlInput::default(),
        "2026-12-14",
        "08:00",
    )
    .await;
    assert_eq!(
        (today.start, today.end),
        (date("2026-12-14"), date("2026-12-14"))
    );
    assert_eq!(today.today, date("2026-12-14"));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_custom_period_is_capped_at_31_days(pool: sqlx::PgPool) {
    employee(&pool, "Ana", None, None).await;
    let custom = |from: &str, to: &str| ControlInput {
        period: "personalizado".into(),
        from: from.into(),
        to: to.into(),
        ..ControlInput::default()
    };
    let now = instant(&pool, D, "12:00").await;
    let refusal = |input: ControlInput| {
        let pool = pool.clone();
        async move {
            match ssr::report_at(&pool, &admin(), &input, now).await {
                Ok(report) => format!("ok {} {}", report.start, report.end),
                Err(err) => crate::attendance::clock::refusal_text(&err),
            }
        }
    };
    assert_eq!(
        refusal(custom("2026-12-01", "2026-12-31")).await,
        "ok 2026-12-01 2026-12-31"
    );
    assert_eq!(
        refusal(custom("2026-12-01", "2027-01-01")).await,
        RANGE_TOO_LONG
    );
    assert_eq!(
        refusal(custom("2026-12-10", "2026-12-09")).await,
        RANGE_BACKWARDS
    );
    assert_eq!(
        refusal(custom("2026-12-01", "31/12/2026")).await,
        DATE_INVALID
    );
    assert_eq!(
        refusal(ControlInput {
            date: "mañana".into(),
            ..ControlInput::default()
        })
        .await,
        DATE_INVALID
    );
}

// ---------------------------------------------------------------------------
// Who sees whom
// ---------------------------------------------------------------------------

/// A company with two leaders, their teams, and another company.
pub(super) struct Company {
    pub(super) lead: Uuid,
    pub(super) ana: Uuid,
    pub(super) beto: Uuid,
    pub(super) caro: Uuid,
    pub(super) other_lead: Uuid,
    pub(super) dani: Uuid,
    pub(super) sales: Uuid,
}

pub(super) async fn company(pool: &sqlx::PgPool) -> Company {
    let sales = area(pool, "Ventas").await;
    let stock = area(pool, "Depósito").await;
    let lead = employee(pool, "Lidia", None, None).await;
    let other_lead = employee(pool, "Otto", None, None).await;
    let ana = employee(pool, "Ana", Some(lead), Some(sales)).await;
    let beto = employee(pool, "Beto", Some(lead), Some(stock)).await;
    let caro = employee(pool, "Caro", Some(lead), None).await;
    let dani = employee(pool, "Dani", Some(other_lead), Some(sales)).await;
    user(pool, "admin@control.test", Role::Admin, None).await;
    user(pool, "lidia@control.test", Role::Leader, Some(lead)).await;
    user(pool, "ana@control.test", Role::Employee, Some(ana)).await;
    // Another company, with its own legajo.
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Control B', 'control-b') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
                                manager_id) \
         VALUES ($1, 'Zoe', 'Ajena', 'zoe@otra.test', 'Analista', '2024-03-01', $2)",
    )
    .bind(other)
    .bind(lead)
    .execute(pool)
    .await
    .unwrap();
    Company {
        lead,
        ana,
        beto,
        caro,
        other_lead,
        dani,
        sales,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_sees_the_company_a_leader_only_their_reports_a_collaborator_nothing(
    pool: sqlx::PgPool,
) {
    let c = company(&pool).await;
    let everyone = report(&pool, &admin(), &daily(D), D, "12:00").await;
    assert_eq!(
        names(&everyone),
        [
            "Ana Prueba",
            "Beto Prueba",
            "Caro Prueba",
            "Dani Prueba",
            "Lidia Prueba",
            "Otto Prueba"
        ]
    );

    let leader = as_user(Role::Leader, Some(c.lead));
    let team = report(&pool, &leader, &daily(D), D, "12:00").await;
    assert_eq!(names(&team), ["Ana Prueba", "Beto Prueba", "Caro Prueba"]);
    assert_eq!(team.scope.len(), 3, "the panel offers the team only");

    // The filters narrow the team and never widen it.
    let widen = ControlInput {
        people: vec![
            c.ana.to_string(),
            c.dani.to_string(),
            c.lead.to_string(),
            c.other_lead.to_string(),
        ],
        ..daily(D)
    };
    let narrowed = report(&pool, &leader, &widen, D, "12:00").await;
    assert_eq!(names(&narrowed), ["Ana Prueba"]);
    let by_area = ControlInput {
        areas: vec![c.sales.to_string()],
        ..daily(D)
    };
    let sales = report(&pool, &leader, &by_area, D, "12:00").await;
    assert_eq!(
        names(&sales),
        ["Ana Prueba"],
        "Dani is in Ventas, not in the team"
    );
    let all_sales = report(&pool, &admin(), &by_area, D, "12:00").await;
    assert_eq!(names(&all_sales), ["Ana Prueba", "Dani Prueba"]);
    assert!(
        report(
            &pool,
            &admin(),
            &ControlInput {
                people: vec![c.beto.to_string(), c.caro.to_string()],
                ..daily(D)
            },
            D,
            "12:00"
        )
        .await
        .rows
        .len()
            == 2
    );

    // A stored leader without a legajo has nobody reporting to them, so
    // they are no Líder and are refused ((a) of T9 of
    // `odd/tasks/usuarios-roles-ajustes.md`).
    let now = instant(&pool, D, "12:00").await;
    let nobody = ssr::report_at(&pool, &as_user(Role::Leader, None), &daily(D), now).await;
    assert_eq!(
        nobody
            .map(|_| ())
            .map_err(|err| crate::attendance::clock::refusal_text(&err)),
        Err(DENIED.to_owned())
    );

    // A collaborator is refused.
    let refused =
        ssr::report_at(&pool, &as_user(Role::Employee, Some(c.ana)), &daily(D), now).await;
    assert_eq!(
        refused
            .map(|_| ())
            .map_err(|err| crate::attendance::clock::refusal_text(&err)),
        Err(DENIED.to_owned())
    );
}

// ---------------------------------------------------------------------------
// Through HTTP
// ---------------------------------------------------------------------------

pub(super) fn app(pool: sqlx::PgPool) -> axum::Router {
    crate::router::build_router(pool, get_configuration(None).unwrap().leptos_options)
}

pub(super) async fn text(response: axum::http::Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

pub(super) async fn login(app: &axum::Router, email: &str) -> String {
    let body = format!("email={}&password={PASSWORD}", email.replace('@', "%40"));
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(crate::auth::Login::PATH)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "login for {email}");
    let cookie = response
        .headers()
        .get(SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_string())
        .expect("login sets the session cookie");
    cookie
        .strip_prefix("nexo_session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap()
        .to_string()
}

/// POSTs `input` to the endpoint as the page does (JSON).
async fn call(app: &axum::Router, session: &str, input: &ControlInput) -> (StatusCode, String) {
    let body = leptos::serde_json::json!({ "input": input }).to_string();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(super::TimeControl::PATH)
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("nexo_session={session}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    (response.status(), text(response).await)
}

/// The page at `path` as the browser receives it.
pub(super) async fn page(app: &axum::Router, path: &str, session: &str) -> String {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(path)
                .header(ACCEPT, "text/html")
                .header(COOKIE, format!("nexo_session={session}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    text(response).await
}

/// Saves Líder's default permissions without `gone`, as RR.HH.
/// (`admin@control.test`) does in the roles screen.
pub(super) async fn leader_without(pool: &sqlx::PgPool, gone: &[crate::permissions::Permission]) {
    use crate::permissions::{Permission, SystemRole};

    let admin = super::correction_tests::signed(pool, "admin@control.test").await;
    let keys: Vec<String> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader) && !gone.contains(p))
        .map(|p| p.key().to_owned())
        .collect();
    crate::permissions::roles::ssr::save(pool, &admin, SystemRole::Leader, &keys)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_endpoint_scopes_every_profile_and_refuses_a_collaborator(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let leader = login(&app, "lidia@control.test").await;
    let collaborator = login(&app, "ana@control.test").await;

    let (status, body) = call(&app, &admin, &ControlInput::default()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let everyone: ControlReport = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(everyone.rows.len(), 6);
    assert!(!body.contains("Zoe"), "another company's legajo: {body}");

    let widen = ControlInput {
        people: vec![c.dani.to_string(), c.beto.to_string(), c.lead.to_string()],
        ..ControlInput::default()
    };
    let (status, body) = call(&app, &leader, &widen).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let team: ControlReport = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(names(&team), ["Beto Prueba"]);
    assert!(!body.contains("Dani") && !body.contains("Lidia"), "{body}");

    let (status, body) = call(&app, &collaborator, &ControlInput::default()).await;
    assert_ne!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("Prueba"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_shows_each_profile_its_people_and_refuses_a_collaborator(pool: sqlx::PgPool) {
    company(&pool).await;
    let app = app(pool.clone());
    let path = "/panel/control-horario";

    let admin = login(&app, "admin@control.test").await;
    let body = page(&app, path, &admin).await;
    assert!(body.contains(">Control horario</h1>"), "{body}");
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    for name in ["Ana Prueba", "Dani Prueba", "Lidia Prueba", "Otto Prueba"] {
        assert!(body.contains(name), "{name}: {body}");
    }
    assert!(
        body.contains(r#"href="/panel/control-horario""#),
        "the nav entry"
    );

    let leader = login(&app, "lidia@control.test").await;
    let body = page(&app, path, &leader).await;
    let table = &body[body.find(r#"data-control="tabla""#).expect("the table")..];
    for name in ["Ana Prueba", "Beto Prueba", "Caro Prueba"] {
        assert!(table.contains(name), "{name}: {table}");
    }
    for name in ["Dani Prueba", "Otto Prueba", "Zoe"] {
        assert!(!table.contains(name), "{name}: {table}");
    }

    let collaborator = login(&app, "ana@control.test").await;
    let body = page(&app, path, &collaborator).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains(r#"data-control="tabla""#), "{body}");
    assert!(
        !body.contains(r#"href="/panel/control-horario""#),
        "no nav entry for a collaborator"
    );
}

//! Corrections of punches by authority and the timesheet, on the database
//! and through their endpoints (S7, S15 and S16 of
//! `odd/tasks/asistencia.md`, T7): who corrects whose punches, the request
//! refused whole, every invalid sequence leaving the data as it was, the
//! record of every kind of change, the voided punch out of every count and
//! still listed, the Reloj of the person after a correction, the timesheet
//! equal to the table, and the filter lists of the table capped.
//!
//! Every rule goes through the server functions' own bodies with "now"
//! passed in ([`ssr::correct_at`], [`ssr::editor_at`], [`timesheet_at`],
//! [`super::ssr::report_at`]): the dates are fixed days of December 2026
//! and no assertion reads the machine's clock.

use axum::body::Body;
use axum::http::{
    header::{CONTENT_TYPE, COOKIE},
    Request, StatusCode,
};
use chrono::NaiveDateTime;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::corrections::{
    self, ssr, ChangeAction, CorrectionInput, DayEditor, DayRef, PunchChange, EXIT_BEFORE_ENTRY,
    IN_FUTURE, MAX_CHANGES, NO_CHANGES, OVERLAP, PAUSE_OUTSIDE, PUNCH_REPEATED, PUNCH_UNKNOWN,
    PUNCH_VOIDED, REASON_REQUIRED, REASON_TOO_LONG, SAME_TIME, TIME_INVALID, TOO_MANY_CHANGES,
    TWO_ENTRIES,
};
use super::tests::{
    app, assign, company, date, employee, incidents, instant, login, mark, publish, report, row,
    shift_id, text, Company, D, NEXT, ZONE,
};
use super::timesheet::{ssr::timesheet_at, SheetInput};
use super::{
    ControlInput, Incident, Presence, DENIED, MAX_FILTER_AREAS, MAX_FILTER_PEOPLE, TOO_MANY_AREAS,
    TOO_MANY_PEOPLE,
};
use crate::attendance::marks::MarkKind;
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// The signed-in user `email` as the server functions see them (a real row:
/// the record points at it).
pub(super) async fn signed(pool: &sqlx::PgPool, email: &str) -> AuthUser {
    let (id, tenant_id, role, employee_id): (Uuid, Uuid, String, Option<Uuid>) =
        sqlx::query_as("SELECT id, tenant_id, role, employee_id FROM users WHERE email = $1")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap();
    AuthUser {
        id,
        tenant_id,
        email: email.into(),
        role: Role::from_db(&role).unwrap(),
        employee_id,
        employee_full_name: None,
    }
}

/// The company of [`company`], plus a leader user for Otto (Dani's leader)
/// and an RR.HH. user of the other company.
pub(super) async fn people(pool: &sqlx::PgPool) -> Company {
    let c = company(pool).await;
    super::tests::user(pool, "otto@control.test", Role::Leader, Some(c.other_lead)).await;
    let other: Uuid = sqlx::query_scalar("SELECT id FROM organizations WHERE slug = 'control-b'")
        .fetch_one(pool)
        .await
        .unwrap();
    let hash = crate::auth::ssr::hash_password(super::tests::PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'rrhh@otra.test', $2, 'admin')",
    )
    .bind(other)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    c
}

/// The id of `employee`'s punch of `kind` at `time` of `day`.
pub(super) async fn punch(
    pool: &sqlx::PgPool,
    employee: Uuid,
    day: &str,
    time: &str,
    kind: &str,
) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM attendance_events \
         WHERE employee_id = $1 AND kind = $5 \
           AND event_time = (($2::date + $3::time)::timestamp AT TIME ZONE $4)",
    )
    .bind(employee)
    .bind(date(day))
    .bind(time)
    .bind(ZONE)
    .bind(kind)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Everything a correction could have written: every punch (with its
/// voiding) and every row of the record.
async fn stored(pool: &sqlx::PgPool) -> (Vec<String>, i64) {
    let punches: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws('|', id, employee_id, event_time, kind, voided_at) \
         FROM attendance_events ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let record: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attendance_corrections")
        .fetch_one(pool)
        .await
        .unwrap();
    (punches, record)
}

pub(super) fn add(kind: MarkKind, time: &str) -> PunchChange {
    PunchChange::Add {
        kind,
        time: time.into(),
        next_day: false,
    }
}

pub(super) fn retime(punch: Uuid, time: &str) -> PunchChange {
    PunchChange::Retime {
        punch: punch.to_string(),
        time: time.into(),
        next_day: false,
    }
}

pub(super) fn void(punch: Uuid) -> PunchChange {
    PunchChange::Void {
        punch: punch.to_string(),
    }
}

pub(super) fn request(
    employee: Uuid,
    day: &str,
    reason: &str,
    changes: Vec<PunchChange>,
) -> CorrectionInput {
    CorrectionInput {
        day: DayRef {
            employee: employee.to_string(),
            date: day.into(),
        },
        reason: reason.into(),
        changes,
    }
}

/// What [`ssr::correct_at`] answers at `time` of `on`: `Ok` or the message.
async fn correct(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    input: &CorrectionInput,
    on: &str,
    time: &str,
) -> Result<(), String> {
    let now = instant(pool, on, time).await;
    ssr::correct_at(pool, user, input, now)
        .await
        .map_err(|err| crate::attendance::clock::refusal_text(&err))
}

/// The editor of `employee`'s `day` at `time` of `on`: `Ok` or the message.
async fn editor(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    employee: Uuid,
    day: &str,
    on: &str,
    time: &str,
) -> Result<DayEditor, String> {
    let now = instant(pool, on, time).await;
    let day = DayRef {
        employee: employee.to_string(),
        date: day.into(),
    };
    ssr::editor_at(pool, user, &day, now)
        .await
        .map_err(|err| crate::attendance::clock::refusal_text(&err))
}

/// A row of the record as stored: action, kind, previous and new time,
/// reason, author, when, and whether its punch is voided.
type StoredChange = (
    String,
    String,
    Option<NaiveDateTime>,
    Option<NaiveDateTime>,
    String,
    Uuid,
    NaiveDateTime,
    bool,
);

/// A row of the record as the editor shows it: author, action, kind,
/// before and after.
type ShownChange<'a> = (
    &'a str,
    ChangeAction,
    MarkKind,
    Option<NaiveDateTime>,
    Option<NaiveDateTime>,
);

pub(super) fn at(day: &str, time: &str) -> NaiveDateTime {
    date(day).and_time(chrono::NaiveTime::parse_from_str(time, "%H:%M").unwrap())
}

/// `(kind, "HH:MM", voided)` of the editor's punches, in order.
fn listed(editor: &DayEditor) -> Vec<(MarkKind, String, bool)> {
    editor
        .punches
        .iter()
        .map(|punch| {
            (
                punch.kind,
                punch.at.format("%H:%M").to_string(),
                punch.voided,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Who corrects whose punches
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_corrects_anybody_a_leader_only_their_reports_a_collaborator_nobody(
    pool: sqlx::PgPool,
) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let ana = signed(&pool, "ana@control.test").await;
    let foreign = signed(&pool, "rrhh@otra.test").await;
    let day = |employee: Uuid| {
        request(
            employee,
            D,
            "Olvidó marcar",
            vec![add(MarkKind::In, "09:00"), add(MarkKind::Out, "17:00")],
        )
    };

    // Refused: the leader on themselves and on another team, RR.HH. of
    // another company, and a collaborator on themselves and on anybody.
    let before = stored(&pool).await;
    for (who, whose, case) in [
        (&lidia, c.lead, "a leader on their own punches"),
        (&lidia, c.dani, "a leader on another team"),
        (&lidia, Uuid::new_v4(), "a leader on nobody"),
        (&foreign, c.ana, "RR.HH. of another company"),
        (&ana, c.ana, "a collaborator on their own punches"),
        (&ana, c.beto, "a collaborator on somebody else"),
    ] {
        assert_eq!(
            correct(&pool, who, &day(whose), NEXT, "12:00").await,
            Err(DENIED.to_owned()),
            "{case}"
        );
    }
    assert_eq!(stored(&pool).await, before, "nothing was written");

    // RR.HH. corrects anybody of the company, the leader too; a leader
    // their direct report.
    for (who, whose) in [(&rrhh, c.dani), (&rrhh, c.lead), (&lidia, c.ana)] {
        correct(&pool, who, &day(whose), NEXT, "12:00")
            .await
            .unwrap();
        let now = instant(&pool, NEXT, "12:00").await;
        let line = super::ssr::report_at(&pool, &rrhh, &super::tests::daily(D), now)
            .await
            .unwrap();
        assert_eq!(row(&line, whose).worked_minutes, 8 * 60);
    }
    assert_eq!(stored(&pool).await.1, 6, "one row of the record per change");

    // The editor is read by the same people.
    for (who, whose, allowed) in [
        (&rrhh, c.ana, true),
        (&lidia, c.ana, true),
        (&lidia, c.lead, false),
        (&lidia, c.dani, false),
        (&foreign, c.ana, false),
        (&ana, c.ana, false),
    ] {
        let read = editor(&pool, who, whose, D, NEXT, "12:00").await;
        match allowed {
            true => assert_eq!(read.unwrap().punches.len(), 2),
            false => assert_eq!(read.map(|_| ()), Err(DENIED.to_owned())),
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_that_reaches_beyond_the_scope_or_the_day_is_refused_whole(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let lidia = signed(&pool, "lidia@control.test").await;
    mark(&pool, c.ana, D, "09:00", "in").await;
    mark(&pool, c.ana, D, "13:00", "out").await;
    mark(&pool, c.dani, D, "09:00", "in").await;
    mark(&pool, c.beto, D, "09:00", "in").await;
    mark(&pool, c.ana, NEXT, "09:00", "in").await;
    let dani_in = punch(&pool, c.dani, D, "09:00", "in").await;
    let beto_in = punch(&pool, c.beto, D, "09:00", "in").await;
    let ana_next = punch(&pool, c.ana, NEXT, "09:00", "in").await;
    let before = stored(&pool).await;

    // Ana is the leader's, Dani is not: nothing of it is applied.
    let mixed = request(
        c.ana,
        D,
        "Turno de la tarde",
        vec![add(MarkKind::In, "14:00"), void(dani_in)],
    );
    assert_eq!(
        correct(&pool, &lidia, &mixed, NEXT, "12:00").await,
        Err(DENIED.to_owned())
    );
    // A punch of another person of the team, of another day, or none at
    // all: not this day's.
    for other in [beto_in, ana_next, Uuid::new_v4()] {
        let input = request(
            c.ana,
            D,
            "Turno de la tarde",
            vec![add(MarkKind::In, "14:00"), void(other)],
        );
        assert_eq!(
            correct(&pool, &lidia, &input, NEXT, "12:00").await,
            Err(PUNCH_UNKNOWN.to_owned())
        );
    }
    assert_eq!(stored(&pool).await, before, "nothing was written");
}

// ---------------------------------------------------------------------------
// The shape of a request
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_reason_the_list_and_the_times_are_checked(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    mark(&pool, c.ana, D, "09:00", "in").await;
    let entry = punch(&pool, c.ana, D, "09:00", "in").await;
    let exit = || vec![add(MarkKind::Out, "17:00")];
    let before = stored(&pool).await;
    let long = "a".repeat(corrections::REASON_MAX + 1);
    for (input, message) in [
        (request(c.ana, D, "", exit()), REASON_REQUIRED),
        (request(c.ana, D, "   \n ", exit()), REASON_REQUIRED),
        (request(c.ana, D, &long, exit()), REASON_TOO_LONG),
        (request(c.ana, D, "Motivo", Vec::new()), NO_CHANGES),
        (
            request(
                c.ana,
                D,
                "Motivo",
                vec![add(MarkKind::Out, "17:00"); MAX_CHANGES + 1],
            ),
            TOO_MANY_CHANGES,
        ),
        (
            request(c.ana, D, "Motivo", vec![add(MarkKind::Out, "17")]),
            TIME_INVALID,
        ),
        (
            request(c.ana, D, "Motivo", vec![add(MarkKind::Out, "25:00")]),
            TIME_INVALID,
        ),
        (
            request(
                c.ana,
                D,
                "Motivo",
                vec![void(entry), retime(entry, "09:30")],
            ),
            PUNCH_REPEATED,
        ),
        // The time the punch already has: nothing to change, nothing on
        // the record, also next to a change that would be valid.
        (
            request(c.ana, D, "Motivo", vec![retime(entry, "09:00")]),
            NO_CHANGES,
        ),
        (
            request(
                c.ana,
                D,
                "Motivo",
                vec![add(MarkKind::Out, "17:00"), retime(entry, "09:00")],
            ),
            NO_CHANGES,
        ),
        (
            request(c.ana, "11/12/2026", "Motivo", exit()),
            crate::turnos::schedule::DATE_INVALID,
        ),
    ] {
        assert_eq!(
            correct(&pool, &rrhh, &input, NEXT, "12:00").await,
            Err(message.to_owned()),
            "{input:?}"
        );
    }
    assert_eq!(stored(&pool).await, before, "nothing was written");

    // 250 characters, around spaces: stored trimmed.
    let reason = "b".repeat(corrections::REASON_MAX);
    correct(
        &pool,
        &rrhh,
        &request(c.ana, D, &format!("  {reason}  "), exit()),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    let kept: String = sqlx::query_scalar("SELECT reason FROM attendance_corrections")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, reason);

    // A voided punch is not changed again.
    let added = punch(&pool, c.ana, D, "17:00", "out").await;
    correct(
        &pool,
        &rrhh,
        &request(c.ana, D, "Error", vec![void(added)]),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    let before = stored(&pool).await;
    assert_eq!(
        correct(
            &pool,
            &rrhh,
            &request(c.ana, D, "Otra vez", vec![void(added)]),
            NEXT,
            "12:00"
        )
        .await,
        Err(PUNCH_VOIDED.to_owned())
    );
    assert_eq!(stored(&pool).await, before);
}

// ---------------------------------------------------------------------------
// The resulting day must be a valid run
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn an_invalid_sequence_is_refused_and_changes_nothing(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[c.ana], manana, D, false).await;
    publish(&pool).await;
    // Two runs: 09:00 to 13:00 and 14:00 to 18:00, and last night's run of
    // Beto, which ends this morning.
    mark(&pool, c.ana, D, "09:00", "in").await;
    mark(&pool, c.ana, D, "13:00", "out").await;
    mark(&pool, c.ana, D, "14:00", "in").await;
    mark(&pool, c.ana, D, "18:00", "out").await;
    mark(&pool, c.beto, "2026-12-08", "22:00", "in").await;
    mark(&pool, c.beto, D, "06:00", "out").await;
    let first_in = punch(&pool, c.ana, D, "09:00", "in").await;
    let first_out = punch(&pool, c.ana, D, "13:00", "out").await;
    let second_in = punch(&pool, c.ana, D, "14:00", "in").await;
    let before = stored(&pool).await;
    let day_before = report(&pool, &rrhh, &super::tests::daily(D), NEXT, "12:00").await;

    let tomorrow_out = PunchChange::Add {
        kind: MarkKind::Out,
        time: "13:00".into(),
        next_day: true,
    };
    for (whose, changes, message) in [
        (c.ana, vec![add(MarkKind::In, "10:00")], TWO_ENTRIES),
        (c.ana, vec![void(first_out)], TWO_ENTRIES),
        (c.ana, vec![retime(first_out, "08:00")], EXIT_BEFORE_ENTRY),
        (c.ana, vec![void(first_in)], EXIT_BEFORE_ENTRY),
        (c.ana, vec![add(MarkKind::Pause, "19:00")], PAUSE_OUTSIDE),
        (c.ana, vec![add(MarkKind::Resume, "10:00")], PAUSE_OUTSIDE),
        (
            c.ana,
            vec![add(MarkKind::Pause, "10:00"), add(MarkKind::Pause, "11:00")],
            PAUSE_OUTSIDE,
        ),
        (
            c.ana,
            vec![add(MarkKind::In, "12:00"), add(MarkKind::Out, "15:00")],
            OVERLAP,
        ),
        (c.ana, vec![retime(second_in, "12:30")], OVERLAP),
        (
            c.beto,
            vec![add(MarkKind::In, "05:00"), add(MarkKind::Out, "07:00")],
            OVERLAP,
        ),
        (
            c.ana,
            vec![add(MarkKind::In, "20:00"), tomorrow_out],
            IN_FUTURE,
        ),
        (c.ana, vec![retime(first_in, "13:00")], SAME_TIME),
    ] {
        let input = request(whose, D, "Ajuste", changes);
        assert_eq!(
            correct(&pool, &rrhh, &input, NEXT, "12:00").await,
            Err(message.to_owned()),
            "{input:?}"
        );
        assert_eq!(stored(&pool).await, before, "{input:?} wrote something");
    }
    let day_after = report(&pool, &rrhh, &super::tests::daily(D), NEXT, "12:00").await;
    assert_eq!(day_after, day_before, "the table did not move");

    // The same day, corrected the valid way: an evening run that ends
    // before "now".
    let evening = request(
        c.ana,
        D,
        "Guardia",
        vec![
            add(MarkKind::In, "20:00"),
            PunchChange::Add {
                kind: MarkKind::Out,
                time: "11:00".into(),
                next_day: true,
            },
        ],
    );
    correct(&pool, &rrhh, &evening, NEXT, "12:00")
        .await
        .unwrap();
}

// ---------------------------------------------------------------------------
// The record, and what every reader sees
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn every_change_is_recorded_with_its_previous_and_new_values(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[c.ana], manana, D, false).await;
    publish(&pool).await;
    mark(&pool, c.ana, D, "09:10", "in").await;
    mark(&pool, c.ana, D, "17:00", "out").await;
    sqlx::query("UPDATE attendance_events SET workplace = 'office' WHERE employee_id = $1")
        .bind(c.ana)
        .execute(&pool)
        .await
        .expect_err("a punch is never rewritten, not even its place");
    let late = punch(&pool, c.ana, D, "09:10", "in").await;

    let late_day = report(&pool, &rrhh, &super::tests::daily(D), NEXT, "12:00").await;
    assert_eq!(
        incidents(&late_day, c.ana),
        vec![Incident::Late, Incident::Shortfall]
    );

    // RR.HH. moves the entry; the leader adds a pause and then voids its
    // regreso.
    correct(
        &pool,
        &rrhh,
        &request(
            c.ana,
            D,
            " Llegó a horario, falló el lector ",
            vec![retime(late, "09:00")],
        ),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    correct(
        &pool,
        &lidia,
        &request(
            c.ana,
            D,
            "Almuerzo sin marcar",
            vec![
                add(MarkKind::Pause, "12:00"),
                add(MarkKind::Resume, "12:30"),
            ],
        ),
        NEXT,
        "12:05",
    )
    .await
    .unwrap();
    let resume = punch(&pool, c.ana, D, "12:30", "resume").await;
    correct(
        &pool,
        &lidia,
        &request(c.ana, D, "El regreso no fue a esa hora", vec![void(resume)]),
        NEXT,
        "12:10",
    )
    .await
    .unwrap();

    // The rows of the record: who, when, what from and to, and why.
    let rows: Vec<StoredChange> = sqlx::query_as(
        "SELECT c.action, c.kind, (c.previous_at AT TIME ZONE $1)::timestamp, \
                    (c.new_at AT TIME ZONE $1)::timestamp, c.reason, c.author_id, \
                    (c.created_at AT TIME ZONE $1)::timestamp, \
                    c.punch_id = ANY(SELECT id FROM attendance_events WHERE voided_at IS NOT NULL) \
             FROM attendance_corrections c \
             ORDER BY c.seq",
    )
    .bind(ZONE)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "retime".into(),
                "in".into(),
                Some(at(D, "09:10")),
                Some(at(D, "09:00")),
                "Llegó a horario, falló el lector".into(),
                rrhh.id,
                at(NEXT, "12:00"),
                true,
            ),
            (
                "add".into(),
                "pause".into(),
                None,
                Some(at(D, "12:00")),
                "Almuerzo sin marcar".into(),
                lidia.id,
                at(NEXT, "12:05"),
                false,
            ),
            (
                "add".into(),
                "resume".into(),
                None,
                Some(at(D, "12:30")),
                "Almuerzo sin marcar".into(),
                lidia.id,
                at(NEXT, "12:05"),
                true,
            ),
            (
                "void".into(),
                "resume".into(),
                Some(at(D, "12:30")),
                None,
                "El regreso no fue a esa hora".into(),
                lidia.id,
                at(NEXT, "12:10"),
                true,
            ),
        ]
    );
    // The retimed punch is still stored, voided, and its replacement points
    // back at it from the record.
    let (voided, replacement_at): (bool, NaiveDateTime) = sqlx::query_as(
        "SELECT old.voided_at IS NOT NULL, (new.event_time AT TIME ZONE $2)::timestamp \
         FROM attendance_corrections c \
         JOIN attendance_events old ON old.id = c.punch_id \
         JOIN attendance_events new ON new.id = c.replacement_id \
         WHERE c.action = 'retime' AND old.id = $1",
    )
    .bind(late)
    .bind(ZONE)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((voided, replacement_at), (true, at(D, "09:00")));

    // The editor lists the voided punches as voided, and the record.
    let day = editor(&pool, &rrhh, c.ana, D, NEXT, "13:00").await.unwrap();
    assert_eq!(
        listed(&day),
        vec![
            (MarkKind::In, "09:00".into(), false),
            (MarkKind::In, "09:10".into(), true),
            (MarkKind::Pause, "12:00".into(), false),
            (MarkKind::Resume, "12:30".into(), true),
            (MarkKind::Out, "17:00".into(), false),
        ]
    );
    let record: Vec<ShownChange> = day
        .changes
        .iter()
        .map(|change| {
            (
                change.author.as_str(),
                change.action,
                change.kind,
                change.before,
                change.after,
            )
        })
        .collect();
    assert_eq!(
        record,
        vec![
            (
                "admin@control.test",
                ChangeAction::Retime,
                MarkKind::In,
                Some(at(D, "09:10")),
                Some(at(D, "09:00"))
            ),
            (
                "Lidia Prueba",
                ChangeAction::Add,
                MarkKind::Pause,
                None,
                Some(at(D, "12:00"))
            ),
            (
                "Lidia Prueba",
                ChangeAction::Add,
                MarkKind::Resume,
                None,
                Some(at(D, "12:30"))
            ),
            (
                "Lidia Prueba",
                ChangeAction::Void,
                MarkKind::Resume,
                Some(at(D, "12:30")),
                None
            ),
        ]
    );
    assert_eq!(day.changes[0].when, at(NEXT, "12:00"));
    assert_eq!(day.changes[3].reason, "El regreso no fue a esa hora");

    // The table counts the effective punches: on time now, paused from
    // 12:00 to the exit, so 3 hours worked.
    let fixed = report(&pool, &rrhh, &super::tests::daily(D), NEXT, "13:00").await;
    assert_eq!(row(&fixed, c.ana).worked_minutes, 3 * 60);
    assert_eq!(incidents(&fixed, c.ana), vec![Incident::Shortfall]);
    assert_eq!(
        super::filters::punches(row(&fixed, c.ana).day.as_ref().unwrap()),
        "09:00 - 12:00 - 17:00"
    );
    assert_eq!(day.total.worked_minutes, 3 * 60);
    assert_eq!(day.total.scheduled_minutes, 8 * 60);

    // And so does the person's own Reloj.
    let history = crate::attendance::clock::ssr::history_at(
        &pool,
        DEMO_ORG_ID,
        c.ana,
        "2026-12",
        instant(&pool, NEXT, "13:00").await,
    )
    .await
    .unwrap();
    let reloj = history.days.iter().find(|row| row.date == date(D)).unwrap();
    assert_eq!(
        reloj
            .marks
            .iter()
            .map(|mark| (mark.kind, mark.at))
            .collect::<Vec<_>>(),
        vec![
            (MarkKind::In, at(D, "09:00")),
            (MarkKind::Pause, at(D, "12:00")),
            (MarkKind::Out, at(D, "17:00")),
        ]
    );
    assert_eq!(reloj.worked_secs, 3 * 3600);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_voided_punch_counts_nowhere_and_is_still_listed(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[c.ana], manana, D, false).await;
    publish(&pool).await;
    mark(&pool, c.ana, D, "09:00", "in").await;
    let entry = punch(&pool, c.ana, D, "09:00", "in").await;
    let noon = report(&pool, &lidia, &super::tests::daily(D), D, "12:00").await;
    assert_eq!(row(&noon, c.ana).state, Some(Presence::Working));
    assert_eq!(row(&noon, c.ana).worked_minutes, 3 * 60);

    correct(
        &pool,
        &lidia,
        &request(
            c.ana,
            D,
            "Marcó por error desde otra terminal",
            vec![void(entry)],
        ),
        D,
        "12:00",
    )
    .await
    .unwrap();

    let after = report(&pool, &lidia, &super::tests::daily(D), D, "12:01").await;
    assert_eq!(row(&after, c.ana).state, Some(Presence::NotYet));
    assert_eq!(row(&after, c.ana).worked_minutes, 0);
    assert_eq!(incidents(&after, c.ana), vec![Incident::Absent]);
    assert!(row(&after, c.ana).day.as_ref().unwrap().runs.is_empty());
    let day = editor(&pool, &lidia, c.ana, D, D, "12:01").await.unwrap();
    assert_eq!(listed(&day), vec![(MarkKind::In, "09:00".into(), true)]);
    assert_eq!(day.changes.len(), 1);
    assert_eq!(day.changes[0].action, ChangeAction::Void);
    assert_eq!(day.total.worked_minutes, 0);

    // The person's clock no longer has a run in course.
    let mut conn = pool.acquire().await.unwrap();
    let open = crate::attendance::clock::ssr::open_marks(&mut conn, DEMO_ORG_ID, c.ana, ZONE)
        .await
        .unwrap();
    assert!(open.is_empty(), "{open:?}");
    let history = crate::attendance::clock::ssr::history_at(
        &pool,
        DEMO_ORG_ID,
        c.ana,
        "2026-12",
        instant(&pool, D, "12:01").await,
    )
    .await
    .unwrap();
    let today = history.days.iter().find(|row| row.date == date(D)).unwrap();
    assert!(today.marks.is_empty() && today.worked_secs == 0 && !today.in_course);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_night_exit_is_corrected_on_the_day_its_run_started(pool: sqlx::PgPool) {
    let ivan = employee(&pool, "Ivan", None, None).await;
    super::tests::user(&pool, "rrhh2@control.test", Role::Admin, None).await;
    let rrhh = signed(&pool, "rrhh2@control.test").await;
    let noche = shift_id(&pool, "Noche").await;
    assign(&pool, &[ivan], noche, D, false).await;
    publish(&pool).await;
    mark(&pool, ivan, D, "22:00", "in").await;
    mark(&pool, ivan, NEXT, "06:00", "out").await;
    mark(&pool, ivan, NEXT, "22:00", "in").await;
    let exit = punch(&pool, ivan, NEXT, "06:00", "out").await;

    let night = editor(&pool, &rrhh, ivan, D, NEXT, "23:00").await.unwrap();
    assert_eq!(
        night
            .punches
            .iter()
            .map(|punch| punch.at)
            .collect::<Vec<_>>(),
        vec![at(D, "22:00"), at(NEXT, "06:00")],
        "the run that starts on the day, its exit included"
    );
    let next = editor(&pool, &rrhh, ivan, NEXT, NEXT, "23:00")
        .await
        .unwrap();
    assert_eq!(listed(&next), vec![(MarkKind::In, "22:00".into(), false)]);
    // The exit belongs to the run of the 9th, not to the 10th.
    let input = request(ivan, NEXT, "Salida", vec![void(exit)]);
    assert_eq!(
        correct(&pool, &rrhh, &input, NEXT, "23:00").await,
        Err(PUNCH_UNKNOWN.to_owned())
    );

    let earlier = request(
        ivan,
        D,
        "Se retiró antes",
        vec![PunchChange::Retime {
            punch: exit.to_string(),
            time: "05:30".into(),
            next_day: true,
        }],
    );
    correct(&pool, &rrhh, &earlier, NEXT, "23:00")
        .await
        .unwrap();
    let after = report(&pool, &rrhh, &super::tests::daily(D), NEXT, "23:00").await;
    assert_eq!(row(&after, ivan).worked_minutes, 7 * 60 + 30);
    let night = editor(&pool, &rrhh, ivan, D, NEXT, "23:00").await.unwrap();
    assert_eq!(
        night
            .punches
            .iter()
            .map(|punch| (punch.at, punch.voided))
            .collect::<Vec<_>>(),
        vec![
            (at(D, "22:00"), false),
            (at(NEXT, "05:30"), false),
            (at(NEXT, "06:00"), true),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_punch_is_never_deleted_nor_rewritten_and_the_record_never_changes(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    mark(&pool, c.ana, D, "09:00", "in").await;
    let entry = punch(&pool, c.ana, D, "09:00", "in").await;
    for sql in [
        "DELETE FROM attendance_events WHERE id = $1",
        "UPDATE attendance_events SET event_time = event_time - interval '1 hour' WHERE id = $1",
        "UPDATE attendance_events SET kind = 'out' WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(entry)
            .execute(&pool)
            .await
            .expect_err(sql);
    }
    correct(
        &pool,
        &rrhh,
        &request(c.ana, D, "Error", vec![void(entry)]),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    for sql in [
        "UPDATE attendance_events SET voided_at = now() WHERE id = $1",
        "UPDATE attendance_events SET voided_at = NULL WHERE id = $1",
        "UPDATE attendance_corrections SET reason = 'Otro' WHERE punch_id = $1",
        "DELETE FROM attendance_corrections WHERE punch_id = $1",
    ] {
        sqlx::query(sql)
            .bind(entry)
            .execute(&pool)
            .await
            .expect_err(sql);
    }
    assert_eq!(stored(&pool).await.1, 1);
}

/// The record keeps the order the corrections were recorded in, whatever
/// their instant says. That instant is taken when the request arrives,
/// before it waits for the person's lock, and a clock can step back (the
/// test VM's goes back ~0.2 s about every 10 s): a correction recorded
/// later can carry an earlier instant. Here the second correction is
/// stamped five minutes before the first. Inside one correction, its
/// changes still read in the order of the day, not the order they were
/// listed in.
#[sqlx::test(migrations = "./migrations")]
async fn a_clock_that_steps_back_does_not_reorder_the_record(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    mark(&pool, c.ana, D, "09:00", "in").await;
    mark(&pool, c.ana, D, "17:00", "out").await;
    correct(
        &pool,
        &rrhh,
        &request(
            c.ana,
            D,
            "Almuerzo sin marcar",
            vec![
                add(MarkKind::Resume, "12:30"),
                add(MarkKind::Pause, "12:00"),
            ],
        ),
        NEXT,
        "12:05",
    )
    .await
    .unwrap();
    let resume = punch(&pool, c.ana, D, "12:30", "resume").await;
    correct(
        &pool,
        &lidia,
        &request(c.ana, D, "El regreso no fue a esa hora", vec![void(resume)]),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();

    let day = editor(&pool, &rrhh, c.ana, D, NEXT, "13:00").await.unwrap();
    let record: Vec<(ShownChange, NaiveDateTime)> = day
        .changes
        .iter()
        .map(|change| {
            (
                (
                    change.author.as_str(),
                    change.action,
                    change.kind,
                    change.before,
                    change.after,
                ),
                change.when,
            )
        })
        .collect();
    assert_eq!(
        record,
        vec![
            (
                (
                    "admin@control.test",
                    ChangeAction::Add,
                    MarkKind::Pause,
                    None,
                    Some(at(D, "12:00"))
                ),
                at(NEXT, "12:05")
            ),
            (
                (
                    "admin@control.test",
                    ChangeAction::Add,
                    MarkKind::Resume,
                    None,
                    Some(at(D, "12:30"))
                ),
                at(NEXT, "12:05")
            ),
            (
                (
                    "Lidia Prueba",
                    ChangeAction::Void,
                    MarkKind::Resume,
                    Some(at(D, "12:30")),
                    None
                ),
                at(NEXT, "12:00")
            ),
        ]
    );
}

/// Applies the migrations from `first` to `last` on the database of `pool`.
async fn migrate(pool: &sqlx::PgPool, first: i64, last: i64) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator
        .iter()
        .filter(|m| (first..=last).contains(&m.version))
    {
        sqlx::raw_sql(&migration.sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
}

/// Migration 0043 over a database at 0042 with a record: every existing
/// correction is numbered in the order the record showed it (instant,
/// then the punch's time, then id), a correction written afterwards comes
/// after all of them, and the record still refuses every UPDATE and
/// DELETE (its trigger is back on).
#[sqlx::test(migrations = false)]
async fn migration_0043_numbers_the_existing_record_in_its_shown_order(pool: sqlx::PgPool) {
    migrate(&pool, 1, 42).await;
    let ana: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', 'ana@0043.test', 'Analista', '2024-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let author: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'rrhh@0043.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let punch: Uuid = sqlx::query_scalar(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, '2026-12-09 12:00:00+00', 'pause') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .fetch_one(&pool)
    .await
    .unwrap();
    // Stored in an order unlike the record's: `(id, instant, punch time)`.
    let rows = [
        ("00000000-0000-0000-0000-00000000c005", "10:00", "12:30"),
        ("00000000-0000-0000-0000-00000000c003", "10:00", "12:00"),
        ("00000000-0000-0000-0000-00000000c002", "11:00", "08:00"),
        ("00000000-0000-0000-0000-00000000c001", "11:00", "08:00"),
        ("00000000-0000-0000-0000-00000000c004", "09:00", "18:00"),
    ];
    for (id, created, new) in rows {
        sqlx::query(
            "INSERT INTO attendance_corrections (id, tenant_id, employee_id, day, action, kind, \
                 punch_id, new_at, reason, author_id, created_at) \
             VALUES ($1::uuid, $2, $3, '2026-12-09', 'add', 'pause', $4, \
                     ('2026-12-09 ' || $5)::timestamptz, 'Motivo', $6, \
                     ('2026-12-10 ' || $7)::timestamptz)",
        )
        .bind(id)
        .bind(DEMO_ORG_ID)
        .bind(ana)
        .bind(punch)
        .bind(new)
        .bind(author)
        .bind(created)
        .execute(&pool)
        .await
        .unwrap();
    }

    migrate(&pool, 43, 43).await;
    let numbered: Vec<(String, i64)> =
        sqlx::query_as("SELECT right(id::text, 4), seq FROM attendance_corrections ORDER BY seq")
            .fetch_all(&pool)
            .await
            .unwrap();
    let numbered: Vec<(&str, i64)> = numbered.iter().map(|(id, n)| (id.as_str(), *n)).collect();
    assert_eq!(
        numbered,
        [
            ("c004", 1),
            ("c003", 2),
            ("c005", 3),
            ("c001", 4),
            ("c002", 5)
        ]
    );

    // A correction written now, at an old instant, comes after them all.
    let next: i64 = sqlx::query_scalar(
        "INSERT INTO attendance_corrections (tenant_id, employee_id, day, action, kind, \
             punch_id, new_at, reason, author_id, created_at) \
         VALUES ($1, $2, '2026-12-09', 'add', 'pause', $3, '2026-12-09 13:00+00', 'Motivo', \
                 $4, '2026-01-01 00:00+00') RETURNING seq",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .bind(punch)
    .bind(author)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(next, 6);
    // `seq` is the database's to give, required and unique.
    let column: (String, String, String) = sqlx::query_as(
        "SELECT is_nullable, is_identity, identity_generation \
         FROM information_schema.columns \
         WHERE table_name = 'attendance_corrections' AND column_name = 'seq'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, ("NO".into(), "YES".into(), "ALWAYS".into()));
    let unique: bool = sqlx::query_scalar(
        "SELECT indisunique FROM pg_index WHERE indexrelid = 'attendance_corrections_seq'::regclass",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(unique);

    // The record is still never changed nor deleted, not even its `seq`.
    let enabled: String = sqlx::query_scalar(
        "SELECT tgenabled::text FROM pg_trigger WHERE tgname = 'attendance_corrections_immutable'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(enabled, "O", "the trigger fires again");
    for sql in [
        "UPDATE attendance_corrections SET reason = 'Otro'",
        "UPDATE attendance_corrections SET created_at = created_at",
        "UPDATE attendance_corrections SET seq = DEFAULT",
        "DELETE FROM attendance_corrections",
    ] {
        let err = sqlx::query(sql).execute(&pool).await.expect_err(sql);
        assert!(
            err.to_string()
                .contains("attendance corrections are never changed nor deleted"),
            "{sql}: {err}"
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM attendance_corrections")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 6);
}

/// How many backends of this test's database are waiting on a lock.
async fn waiting(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_stat_activity \
         WHERE datname = current_database() AND wait_event_type = 'Lock'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Waits until `count` backends of this test's database wait on a lock
/// (fails after 10 s).
pub(super) async fn until_waiting(pool: &sqlx::PgPool, count: i64) {
    for _ in 0..500 {
        if waiting(pool).await >= count {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("nobody waited on the lock");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_clock_action_and_a_correction_never_interleave(pool: sqlx::PgPool) {
    use crate::attendance::clock::ssr::{act, lock_clock, Action};
    use crate::attendance::clock::ALREADY_OPEN;

    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;

    // A correction arriving while the clock of the person is held waits
    // for it, and then checks the day with what the clock wrote: an entry
    // that leaves its own entry without an exit.
    let mut clock = pool.begin().await.unwrap();
    lock_clock(&mut clock, DEMO_ORG_ID, c.ana).await.unwrap();
    let correction = {
        let (pool, rrhh) = (pool.clone(), rrhh.clone());
        let input = request(
            c.ana,
            D,
            "Olvidó marcar",
            vec![add(MarkKind::In, "09:00"), add(MarkKind::Out, "17:00")],
        );
        tokio::spawn(async move { correct(&pool, &rrhh, &input, NEXT, "12:00").await })
    };
    until_waiting(&pool, 1).await;
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, (($3::date + '10:00'::time)::timestamp AT TIME ZONE $4), 'in')",
    )
    .bind(DEMO_ORG_ID)
    .bind(c.ana)
    .bind(super::tests::date(D))
    .bind(ZONE)
    .execute(&mut *clock)
    .await
    .unwrap();
    clock.commit().await.unwrap();
    assert_eq!(correction.await.unwrap(), Err(TWO_ENTRIES.to_owned()));
    assert_eq!(
        stored(&pool).await.1,
        0,
        "nothing of the correction was written"
    );

    // A clock action arriving while a correction holds the person's clock
    // waits for it, and then reads the entry the correction left open.
    let mut correcting = pool.begin().await.unwrap();
    lock_clock(&mut correcting, DEMO_ORG_ID, c.beto)
        .await
        .unwrap();
    let start = {
        let pool = pool.clone();
        tokio::spawn(async move { act(&pool, DEMO_ORG_ID, c.beto, Action::Start).await })
    };
    until_waiting(&pool, 1).await;
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind) \
         VALUES ($1, $2, now() - interval '1 hour', 'in')",
    )
    .bind(DEMO_ORG_ID)
    .bind(c.beto)
    .execute(&mut *correcting)
    .await
    .unwrap();
    correcting.commit().await.unwrap();
    let started = start.await.unwrap();
    assert_eq!(
        started.map_err(|err| crate::attendance::clock::refusal_text(&err)),
        Err(ALREADY_OPEN.to_owned())
    );
    let beto_punches: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM attendance_events WHERE employee_id = $1")
            .bind(c.beto)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(beto_punches, 1, "one open run, not two");
}

// ---------------------------------------------------------------------------
// Through HTTP
// ---------------------------------------------------------------------------

pub(super) async fn post<T: serde::Serialize>(
    app: &axum::Router,
    path: &str,
    session: &str,
    key: &str,
    value: &T,
) -> (StatusCode, String) {
    let mut body = leptos::serde_json::Map::new();
    body.insert(key.into(), leptos::serde_json::to_value(value).unwrap());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(path)
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("nexo_session={session}"))
                .body(Body::from(
                    leptos::serde_json::Value::Object(body).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    (response.status(), text(response).await)
}

#[sqlx::test(migrations = "./migrations")]
async fn the_endpoints_correct_read_and_refuse_through_http(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let app = app(pool.clone());
    let leader = login(&app, "lidia@control.test").await;
    let collaborator = login(&app, "ana@control.test").await;
    // A fixed day long past: the endpoint reads the real "now", and the
    // request must not be in its future.
    let yesterday = "2025-06-10".to_owned();
    let input = request(
        c.ana,
        &yesterday,
        "Olvidó marcar",
        vec![add(MarkKind::In, "09:00"), add(MarkKind::Out, "17:00")],
    );

    let (status, body) = post(
        &app,
        corrections::CorrectDay::PATH,
        &collaborator,
        "input",
        &input,
    )
    .await;
    assert_ne!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "{body}");
    assert_eq!(stored(&pool).await.1, 0);

    let (status, body) = post(
        &app,
        corrections::CorrectDay::PATH,
        &leader,
        "input",
        &input,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(stored(&pool).await.1, 2);

    let (status, body) = post(&app, corrections::OpenDay::PATH, &leader, "day", &input.day).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let day: DayEditor = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(day.punches.len(), 2);
    assert_eq!(day.changes.len(), 2);
    assert_eq!(day.changes[0].author, "Lidia Prueba");

    let (status, body) = post(
        &app,
        corrections::OpenDay::PATH,
        &collaborator,
        "day",
        &input.day,
    )
    .await;
    assert_ne!(status, StatusCode::OK);
    assert!(body.contains(DENIED) && !body.contains("Olvidó"), "{body}");
}

// ---------------------------------------------------------------------------
// The timesheet
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_timesheet_is_the_time_control_of_one_person(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let ana = signed(&pool, "ana@control.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    let (mon, tue, wed, thu, fri) = (
        "2026-12-14",
        "2026-12-15",
        "2026-12-16",
        "2026-12-17",
        "2026-12-18",
    );
    for day in [mon, tue, wed, thu] {
        assign(&pool, &[c.ana], manana, day, false).await;
    }
    publish(&pool).await;
    mark(&pool, c.ana, mon, "09:00", "in").await;
    mark(&pool, c.ana, mon, "17:00", "out").await;
    mark(&pool, c.ana, tue, "09:20", "in").await;
    mark(&pool, c.ana, tue, "16:00", "out").await;
    mark(&pool, c.ana, thu, "09:00", "in").await;
    mark(&pool, c.ana, thu, "12:00", "out").await;
    mark(&pool, c.ana, fri, "10:00", "in").await;
    mark(&pool, c.ana, fri, "12:00", "out").await;
    let week = SheetInput {
        employee: c.ana.to_string(),
        period: "semanal".into(),
        date: wed.into(),
        ..SheetInput::default()
    };
    let now = instant(&pool, fri, "15:00").await;
    let sheet = timesheet_at(&pool, &lidia, &week, now).await.unwrap();
    let table = super::ssr::report_at(
        &pool,
        &lidia,
        &ControlInput {
            period: "semanal".into(),
            date: wed.into(),
            ..ControlInput::default()
        },
        now,
    )
    .await
    .unwrap();
    let line = row(&table, c.ana);
    assert_eq!(
        (sheet.window.start, sheet.window.end, sheet.window.today),
        (date(mon), date("2026-12-20"), date(fri))
    );
    assert_eq!(
        (sheet.scheduled_minutes, sheet.worked_minutes),
        (line.scheduled_minutes, line.worked_minutes)
    );
    assert_eq!(sheet.person.name, "Ana Prueba");
    assert_eq!(sheet.email, "ana@control.test");
    // A day per row, newest first, each one what the daily table says.
    assert_eq!(sheet.days.len(), 7);
    assert_eq!(sheet.days[0].day.date, date("2026-12-20"));
    for day in &sheet.days {
        let daily = super::ssr::report_at(
            &pool,
            &lidia,
            &super::tests::daily(&day.day.date.to_string()),
            now,
        )
        .await
        .unwrap();
        let same = row(&daily, c.ana);
        assert_eq!(
            (
                day.scheduled_minutes,
                day.worked_minutes,
                day.incidents.clone()
            ),
            (
                same.scheduled_minutes,
                same.worked_minutes,
                same.incidents.iter().map(|count| count.incident).collect()
            ),
            "{}",
            day.day.date
        );
        assert_eq!(Some(&day.day), same.day.as_ref(), "{}", day.day.date);
    }
    assert_eq!(
        sheet.day(date(tue)).unwrap().incidents,
        vec![Incident::Late, Incident::Shortfall]
    );
    assert_eq!(
        sheet.day(date(wed)).unwrap().incidents,
        vec![Incident::Absent]
    );
    assert_eq!(
        sheet.day(date(thu)).unwrap().incidents,
        vec![Incident::Shortfall]
    );
    assert_eq!(
        sheet.day(date(fri)).unwrap().incidents,
        vec![Incident::Overtime]
    );

    // Who reads it: who sees the person in the table.
    assert!(timesheet_at(&pool, &rrhh, &week, now).await.is_ok());
    for (who, whose) in [
        (&lidia, c.dani),
        (&lidia, c.lead),
        (&ana, c.ana),
        (&rrhh, Uuid::new_v4()),
    ] {
        let input = SheetInput {
            employee: whose.to_string(),
            ..week.clone()
        };
        assert_eq!(
            timesheet_at(&pool, who, &input, now)
                .await
                .map(|_| ())
                .map_err(|err| crate::attendance::clock::refusal_text(&err)),
            Err(DENIED.to_owned())
        );
    }
}

// ---------------------------------------------------------------------------
// The filter lists of the table
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_filter_lists_are_capped_and_repeated_ids_count_once(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let now = instant(&pool, D, "12:00").await;
    let answer = |people: Vec<String>, areas: Vec<String>| {
        let pool = pool.clone();
        let rrhh = rrhh.clone();
        async move {
            let input = ControlInput {
                people,
                areas,
                ..super::tests::daily(D)
            };
            super::ssr::report_at(&pool, &rrhh, &input, now)
                .await
                .map(|report| super::tests::names(&report))
                .map_err(|err| crate::attendance::clock::refusal_text(&err))
        }
    };
    let ana = c.ana.to_string();
    let sales = c.sales.to_string();
    assert_eq!(
        answer(vec![ana.clone(); MAX_FILTER_PEOPLE], Vec::new()).await,
        Ok(vec!["Ana Prueba".to_owned()])
    );
    assert_eq!(
        answer(vec![ana.clone(); MAX_FILTER_PEOPLE + 1], Vec::new()).await,
        Err(TOO_MANY_PEOPLE.to_owned())
    );
    assert_eq!(
        answer(Vec::new(), vec![sales.clone(); MAX_FILTER_AREAS]).await,
        Ok(vec!["Ana Prueba".to_owned(), "Dani Prueba".to_owned()])
    );
    assert_eq!(
        answer(Vec::new(), vec![sales; MAX_FILTER_AREAS + 1]).await,
        Err(TOO_MANY_AREAS.to_owned())
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_table_sends_the_punch_times_and_not_their_place(pool: sqlx::PgPool) {
    let c = people(&pool).await;
    sqlx::query(
        "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind, workplace) \
         VALUES ($1, $2, (($3::date + '09:00'::time)::timestamp AT TIME ZONE $4), 'in', 'remote')",
    )
    .bind(DEMO_ORG_ID)
    .bind(c.ana)
    .bind(date(D))
    .bind(ZONE)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let leader = login(&app, "lidia@control.test").await;
    let (status, body) = post(
        &app,
        super::TimeControl::PATH,
        &leader,
        "input",
        &super::tests::daily(D),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("09:00:00"), "{body}");
    assert!(
        !body.contains("workplace") && !body.contains("remote"),
        "{body}"
    );
}

//! Corrections asked by the person and their approval, on the database and
//! through their endpoints (S7 and S15 of `odd/tasks/asistencia.md`, T7):
//! who asks about which day, who decides whose request, each state
//! transition once and every refused one leaving the data as it was, an
//! approval applying exactly the requested changes through the correction
//! path with its record, an approval refused when the day no longer
//! validates, a decision and a cancellation racing on the same request, and
//! the person's Reloj after the approval.
//!
//! Every rule goes through the server functions' own bodies with "now"
//! passed in ([`ssr::ask_at`], [`ssr::decide_at`], [`ssr::cancel_at`],
//! [`ssr::mine_at`]): the dates are fixed days of December 2026 and no
//! assertion reads the machine's clock (the HTTP test asks about the
//! company's yesterday, read from the database).

use axum::body::Body;
use axum::http::{
    header::{CONTENT_TYPE, COOKIE},
    Request, StatusCode,
};
use chrono::{DateTime, NaiveDate, Utc};
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::correction_tests::{
    add, at, people, post, punch, request, retime, signed, until_waiting, void,
};
use super::corrections::{
    self, ChangeAction, CorrectionInput, PunchChange, IN_FUTURE, MAX_CHANGES, NO_CHANGES,
    PUNCH_UNKNOWN, REASON_REQUIRED, TOO_MANY_CHANGES, TWO_ENTRIES,
};
use super::requests::{
    self, ssr, ApprovalList, Decision, OwnRequests, RequestLine, RequestStatus, RequestedChange,
    ALREADY_PENDING, DAY_NOT_YET, DAY_TOO_OLD, NOTE_REQUIRED, NOTE_TOO_LONG, NOT_PENDING,
    NO_LONGER_APPLIES, REQUEST_DAYS_BACK,
};
use super::tests::{app, date, instant, login, mark, text, user, Company, D, NEXT, ZONE};
use super::DENIED;
use crate::attendance::clock::refusal_text;
use crate::attendance::marks::MarkKind;
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

/// The day before [`D`].
const BEFORE: &str = "2026-12-08";
/// The first day of the month of [`D`].
const FIRST: &str = "2026-12-01";
const NO_LEGAJO: &str = "Tu usuario no tiene un legajo asociado.";

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// The company of [`people`], plus a collaborator user for Dani (Otto's
/// report) and an RR.HH. user with Beto's legajo.
async fn company(pool: &sqlx::PgPool) -> Company {
    let c = people(pool).await;
    user(pool, "dani@control.test", Role::Employee, Some(c.dani)).await;
    user(pool, "beto@control.test", Role::Admin, Some(c.beto)).await;
    c
}

/// What [`ssr::ask_at`] answers at `time` of `on`.
async fn ask(
    pool: &sqlx::PgPool,
    who: &AuthUser,
    input: &CorrectionInput,
    on: &str,
    time: &str,
) -> Result<Uuid, String> {
    let now = instant(pool, on, time).await;
    ssr::ask_at(pool, who, input, now)
        .await
        .map_err(|err| refusal_text(&err))
}

/// What [`ssr::decide_at`] answers at `time` of `on`.
async fn decide(
    pool: &sqlx::PgPool,
    who: &AuthUser,
    request: &str,
    approve: bool,
    note: &str,
    on: &str,
    time: &str,
) -> Result<(), String> {
    let now = instant(pool, on, time).await;
    let decision = Decision {
        request: request.into(),
        approve,
        note: note.into(),
    };
    ssr::decide_at(pool, who, &decision, now)
        .await
        .map_err(|err| refusal_text(&err))
}

/// What [`ssr::cancel_at`] answers at `time` of `on`.
async fn cancel(
    pool: &sqlx::PgPool,
    who: &AuthUser,
    request: &str,
    on: &str,
    time: &str,
) -> Result<(), String> {
    let now = instant(pool, on, time).await;
    ssr::cancel_at(pool, who, request, now)
        .await
        .map_err(|err| refusal_text(&err))
}

async fn mine(pool: &sqlx::PgPool, who: &AuthUser, on: &str, time: &str) -> OwnRequests {
    let now = instant(pool, on, time).await;
    ssr::mine_at(pool, who, now).await.unwrap()
}

async fn approvals(pool: &sqlx::PgPool, who: &AuthUser) -> Result<ApprovalList, String> {
    ssr::approvals_at(pool, who)
        .await
        .map_err(|err| refusal_text(&err))
}

/// The names of the people of `lines`, in order.
fn names(lines: &[RequestLine]) -> Vec<&str> {
    lines.iter().map(|line| line.name.as_str()).collect()
}

/// Everything asking, deciding or cancelling could have written: every
/// punch (with its voiding), every row of the record, every request (with
/// its decision) and every change of one.
async fn stored(pool: &sqlx::PgPool) -> [Vec<String>; 4] {
    let mut all = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for (at, sql) in [
        "SELECT concat_ws('|', id, employee_id, event_time, kind, voided_at) \
         FROM attendance_events ORDER BY 1",
        "SELECT concat_ws('|', id, action, punch_id, replacement_id, author_id, request_id, \
                reason, created_at) FROM attendance_corrections ORDER BY 1",
        "SELECT concat_ws('|', id, employee_id, day, reason, requested_by, created_at, status, \
                decided_by, decided_at, decision_note) FROM attendance_requests ORDER BY 1",
        "SELECT concat_ws('|', request_id, position, action, kind, punch_id, new_time, next_day) \
         FROM attendance_request_changes ORDER BY 1",
    ]
    .into_iter()
    .enumerate()
    {
        all[at] = sqlx::query_scalar(sql).fetch_all(pool).await.unwrap();
    }
    all
}

/// The state, decider, decision instant and note of `request`.
async fn decision_of(
    pool: &sqlx::PgPool,
    request: Uuid,
) -> (String, Option<Uuid>, Option<DateTime<Utc>>, Option<String>) {
    sqlx::query_as(
        "SELECT status, decided_by, decided_at, decision_note FROM attendance_requests \
         WHERE id = $1",
    )
    .bind(request)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// `(kind, "HH:MM")` of `employee`'s effective punches on `day`.
async fn effective(pool: &sqlx::PgPool, employee: Uuid, day: &str) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT kind, to_char(event_time AT TIME ZONE $3, 'HH24:MI') FROM attendance_events \
         WHERE employee_id = $1 AND voided_at IS NULL \
           AND (event_time AT TIME ZONE $3)::date = $2 \
         ORDER BY event_time",
    )
    .bind(employee)
    .bind(date(day))
    .bind(ZONE)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn punches(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(kind, time)| ((*kind).to_owned(), (*time).to_owned()))
        .collect()
}

/// An entry and an exit.
fn full_day() -> Vec<PunchChange> {
    vec![add(MarkKind::In, "09:00"), add(MarkKind::Out, "17:00")]
}

// ---------------------------------------------------------------------------
// Asking
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_person_asks_about_their_own_day_and_nobody_elses(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let rrhh = signed(&pool, "admin@control.test").await;
    mark(&pool, c.beto, D, "09:00", "in").await;
    let beto_in = punch(&pool, c.beto, D, "09:00", "in").await;
    let before = stored(&pool).await;

    // About somebody else's day, nobody's, or with somebody else's punch:
    // refused, and nothing is written.
    for (input, refusal) in [
        (request(c.beto, D, "Olvidé marcar", full_day()), DENIED),
        (
            request(Uuid::new_v4(), D, "Olvidé marcar", full_day()),
            DENIED,
        ),
        (
            request(c.ana, D, "Olvidé marcar", vec![void(beto_in)]),
            PUNCH_UNKNOWN,
        ),
    ] {
        assert_eq!(
            ask(&pool, &ana, &input, NEXT, "12:00").await,
            Err(refusal.to_owned())
        );
    }
    // RR.HH. without a legajo has no punches to ask about.
    assert_eq!(
        ask(
            &pool,
            &rrhh,
            &request(c.ana, D, "Olvidé marcar", full_day()),
            NEXT,
            "12:00"
        )
        .await,
        Err(NO_LEGAJO.to_owned())
    );
    assert_eq!(stored(&pool).await, before, "nothing was written");

    // Her own day: a pending request, and no punch nor record yet.
    let id = ask(
        &pool,
        &ana,
        &request(c.ana, D, "  Olvidé marcar  ", full_day()),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    let after = stored(&pool).await;
    assert_eq!(after[0], before[0], "asking writes no punch");
    assert_eq!(after[1], before[1], "asking writes no record");
    assert_eq!((after[2].len(), after[3].len()), (1, 2));
    let (status, decided_by, decided_at, note) = decision_of(&pool, id).await;
    assert_eq!(
        (status.as_str(), decided_by, decided_at, note),
        ("pending", None, None, None)
    );

    // She sees it, with the bounds of her form.
    let own = mine(&pool, &ana, NEXT, "12:00").await;
    assert_eq!(own.today, date(NEXT));
    assert_eq!(
        own.earliest,
        date(NEXT) - chrono::Days::new(REQUEST_DAYS_BACK as u64)
    );
    assert_eq!(own.requests.len(), 1);
    let line = &own.requests[0];
    assert_eq!(
        (
            line.id,
            line.employee,
            line.name.as_str(),
            line.date,
            line.reason.as_str(),
            line.status,
            line.asked_at,
        ),
        (
            id,
            c.ana,
            "Ana Prueba",
            date(D),
            "Olvidé marcar",
            RequestStatus::Pending,
            at(NEXT, "12:00"),
        )
    );
    assert_eq!(
        line.changes,
        [
            RequestedChange {
                action: ChangeAction::Add,
                kind: MarkKind::In,
                before: None,
                after: Some(at(D, "09:00")),
                punch_voided: false,
            },
            RequestedChange {
                action: ChangeAction::Add,
                kind: MarkKind::Out,
                before: None,
                after: Some(at(D, "17:00")),
                punch_voided: false,
            },
        ]
    );
    assert_eq!(
        (&line.decided_by, line.decided_at, &line.note),
        (&None, None, &None)
    );

    // One pending request per day; another day is another request, and a
    // leader asks about their own day like anybody.
    let input = request(c.ana, D, "Otra vez", full_day());
    let before = stored(&pool).await;
    assert_eq!(
        ask(&pool, &ana, &input, NEXT, "12:00").await,
        Err(ALREADY_PENDING.to_owned())
    );
    assert_eq!(stored(&pool).await, before);
    ask(
        &pool,
        &ana,
        &request(c.ana, BEFORE, "Olvidé marcar", full_day()),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    ask(
        &pool,
        &lidia,
        &request(c.lead, D, "Olvidé marcar", full_day()),
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    let own = mine(&pool, &ana, NEXT, "12:00").await;
    assert_eq!(own.requests.len(), 2, "only her own");
    assert!(own.requests.iter().all(|line| line.employee == c.ana));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_day_the_reason_and_the_changes_are_checked_when_asked(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let rrhh = signed(&pool, "admin@control.test").await;
    mark(&pool, c.ana, FIRST, "09:00", "in").await;
    mark(&pool, c.ana, FIRST, "17:00", "out").await;
    mark(&pool, c.ana, BEFORE, "09:10", "in").await;
    mark(&pool, c.ana, BEFORE, "17:00", "out").await;
    let late = punch(&pool, c.ana, BEFORE, "09:10", "in").await;
    // RR.HH. already moved that entry: it is voided.
    corrections::ssr::correct_at(
        &pool,
        &rrhh,
        &request(
            c.ana,
            BEFORE,
            "Llegó a horario",
            vec![retime(late, "09:00")],
        ),
        instant(&pool, NEXT, "08:00").await,
    )
    .await
    .unwrap();
    let today = date(NEXT);
    let day = |offset: i64| (today + chrono::TimeDelta::days(offset)).to_string();
    let before = stored(&pool).await;
    let too_many: Vec<PunchChange> = (0..=MAX_CHANGES)
        .map(|n| add(MarkKind::In, &format!("{:02}:00", n % 24)))
        .collect();
    for (input, refusal) in [
        // Tomorrow, and the day before the earliest one.
        (request(c.ana, &day(1), "Mañana", full_day()), DAY_NOT_YET),
        (
            request(
                c.ana,
                &day(-REQUEST_DAYS_BACK - 1),
                "Hace mucho",
                full_day(),
            ),
            DAY_TOO_OLD,
        ),
        // A punch later than now, today.
        (
            request(
                c.ana,
                NEXT,
                "Salgo temprano",
                vec![add(MarkKind::In, "13:00")],
            ),
            IN_FUTURE,
        ),
        (request(c.ana, D, "   ", full_day()), REASON_REQUIRED),
        (request(c.ana, D, "Nada", Vec::new()), NO_CHANGES),
        (request(c.ana, D, "Muchos", too_many), TOO_MANY_CHANGES),
        // Two entries in a row: the day as the request leaves it is checked
        // like a correction by authority.
        (
            request(
                c.ana,
                FIRST,
                "Otra entrada",
                vec![add(MarkKind::In, "10:00")],
            ),
            TWO_ENTRIES,
        ),
        (
            request(c.ana, BEFORE, "Mi entrada", vec![retime(late, "08:55")]),
            corrections::PUNCH_VOIDED,
        ),
    ] {
        assert_eq!(
            ask(&pool, &ana, &input, NEXT, "12:00").await,
            Err(refusal.to_owned()),
            "{input:?}"
        );
    }
    assert_eq!(stored(&pool).await, before, "nothing was written");

    // The earliest day and today are in reach.
    for (on, changes) in [
        (day(-REQUEST_DAYS_BACK), full_day()),
        (
            NEXT.to_owned(),
            vec![add(MarkKind::In, "08:00"), add(MarkKind::Out, "11:00")],
        ),
    ] {
        ask(
            &pool,
            &ana,
            &request(c.ana, &on, "Olvidé marcar", changes),
            NEXT,
            "12:00",
        )
        .await
        .unwrap();
    }
}

// ---------------------------------------------------------------------------
// Who decides whose request
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_decides_anybody_a_leader_their_reports_nobody_their_own(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let otto = signed(&pool, "otto@control.test").await;
    let ana = signed(&pool, "ana@control.test").await;
    let dani = signed(&pool, "dani@control.test").await;
    let beto = signed(&pool, "beto@control.test").await;
    let foreign = signed(&pool, "rrhh@otra.test").await;
    let mut asked = Vec::new();
    for (who, whose, time) in [
        (&ana, c.ana, "12:00"),
        (&lidia, c.lead, "12:01"),
        (&dani, c.dani, "12:02"),
        (&beto, c.beto, "12:03"),
    ] {
        let input = request(whose, D, "Olvidé marcar", full_day());
        asked.push(ask(&pool, who, &input, NEXT, time).await.unwrap());
    }
    let [ana_req, lidia_req, dani_req, beto_req] = [asked[0], asked[1], asked[2], asked[3]];

    // What each one has to decide: RR.HH. everybody but themselves, a
    // leader their reports, another company nothing, a collaborator no tab.
    let pending = |list: ApprovalList| {
        assert!(list.processed.is_empty());
        list.pending
            .iter()
            .map(|line| line.name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pending(approvals(&pool, &rrhh).await.unwrap()),
        ["Ana Prueba", "Lidia Prueba", "Dani Prueba", "Beto Prueba"]
    );
    assert_eq!(
        pending(approvals(&pool, &beto).await.unwrap()),
        ["Ana Prueba", "Lidia Prueba", "Dani Prueba"]
    );
    // Beto is RR.HH. and Lidia's direct report: his leader decides his
    // request too.
    assert_eq!(
        pending(approvals(&pool, &lidia).await.unwrap()),
        ["Ana Prueba", "Beto Prueba"]
    );
    assert_eq!(
        pending(approvals(&pool, &otto).await.unwrap()),
        ["Dani Prueba"]
    );
    assert!(pending(approvals(&pool, &foreign).await.unwrap()).is_empty());
    assert_eq!(approvals(&pool, &ana).await, Err(DENIED.to_owned()));
    for (who, count) in [
        (&rrhh, 4),
        (&beto, 3),
        (&lidia, 2),
        (&otto, 1),
        (&foreign, 0),
    ] {
        assert_eq!(ssr::pending_count(&pool, who).await.unwrap(), count);
    }
    assert_eq!(
        ssr::pending_count(&pool, &ana)
            .await
            .map_err(|err| refusal_text(&err)),
        Err(DENIED.to_owned())
    );

    // Refused, approving or rejecting, with nothing written: a leader on
    // their own request and on another team's, a collaborator on their own
    // and on anybody's, RR.HH. on their own and RR.HH. of another company.
    let before = stored(&pool).await;
    for (who, request, case) in [
        (&lidia, lidia_req, "a leader on their own request"),
        (&lidia, dani_req, "a leader on another team"),
        (&otto, ana_req, "a leader on another team"),
        (&ana, ana_req, "a collaborator on their own request"),
        (&ana, dani_req, "a collaborator on somebody else's"),
        (&beto, beto_req, "RR.HH. on their own request"),
        (&foreign, ana_req, "RR.HH. of another company"),
    ] {
        for approve in [true, false] {
            assert_eq!(
                decide(
                    &pool,
                    who,
                    &request.to_string(),
                    approve,
                    "Nota",
                    NEXT,
                    "13:00"
                )
                .await,
                Err(DENIED.to_owned()),
                "{case}, approving: {approve}"
            );
        }
    }
    assert_eq!(stored(&pool).await, before, "nothing was written");

    // Allowed: the leader on their report, the other leader on theirs,
    // RR.HH. on a leader and on another RR.HH.
    decide(&pool, &lidia, &ana_req.to_string(), true, "", NEXT, "13:00")
        .await
        .unwrap();
    decide(
        &pool,
        &otto,
        &dani_req.to_string(),
        false,
        "No coincide",
        NEXT,
        "13:00",
    )
    .await
    .unwrap();
    decide(
        &pool,
        &rrhh,
        &lidia_req.to_string(),
        true,
        "Ok",
        NEXT,
        "13:00",
    )
    .await
    .unwrap();
    decide(&pool, &rrhh, &beto_req.to_string(), true, "", NEXT, "13:00")
        .await
        .unwrap();
    for (request, status, decider) in [
        (ana_req, "approved", lidia.id),
        (dani_req, "rejected", otto.id),
        (lidia_req, "approved", rrhh.id),
        (beto_req, "approved", rrhh.id),
    ] {
        let (stored_status, decided_by, _, _) = decision_of(&pool, request).await;
        assert_eq!(
            (stored_status.as_str(), decided_by),
            (status, Some(decider))
        );
    }
    // Processed, newest decision first; nothing pending any more.
    let rrhh_list = approvals(&pool, &rrhh).await.unwrap();
    assert!(rrhh_list.pending.is_empty());
    assert_eq!(rrhh_list.processed.len(), 4);
    let lidia_list = approvals(&pool, &lidia).await.unwrap();
    // Decided at the same instant: the latest asked first.
    assert_eq!(names(&lidia_list.processed), ["Beto Prueba", "Ana Prueba"]);
    assert_eq!(
        lidia_list
            .processed
            .iter()
            .map(|line| line.decided_by.as_deref())
            .collect::<Vec<_>>(),
        [Some("admin@control.test"), Some("Lidia Prueba")]
    );
    assert_eq!(ssr::pending_count(&pool, &rrhh).await.unwrap(), 0);
}

// ---------------------------------------------------------------------------
// What an approval does
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn an_approval_applies_exactly_the_requested_changes_and_records_them(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    mark(&pool, c.ana, D, "09:10", "in").await;
    mark(&pool, c.ana, D, "12:00", "out").await;
    mark(&pool, c.ana, D, "12:05", "in").await;
    mark(&pool, c.ana, D, "18:00", "out").await;
    // Somebody else's day stays as it is.
    mark(&pool, c.beto, D, "09:00", "in").await;
    let late = punch(&pool, c.ana, D, "09:10", "in").await;
    let out = punch(&pool, c.ana, D, "12:00", "out").await;
    let back = punch(&pool, c.ana, D, "12:05", "in").await;
    let reason = "Marqué la pausa como salida";
    let id = ask(
        &pool,
        &ana,
        &request(
            c.ana,
            D,
            reason,
            vec![
                retime(late, "09:00"),
                void(out),
                void(back),
                add(MarkKind::Pause, "13:00"),
                add(MarkKind::Resume, "14:00"),
            ],
        ),
        NEXT,
        "08:00",
    )
    .await
    .unwrap();
    let pending = approvals(&pool, &lidia).await.unwrap().pending;
    assert_eq!(
        pending[0].changes,
        [
            RequestedChange {
                action: ChangeAction::Retime,
                kind: MarkKind::In,
                before: Some(at(D, "09:10")),
                after: Some(at(D, "09:00")),
                punch_voided: false,
            },
            RequestedChange {
                action: ChangeAction::Void,
                kind: MarkKind::Out,
                before: Some(at(D, "12:00")),
                after: None,
                punch_voided: false,
            },
            RequestedChange {
                action: ChangeAction::Void,
                kind: MarkKind::In,
                before: Some(at(D, "12:05")),
                after: None,
                punch_voided: false,
            },
            RequestedChange {
                action: ChangeAction::Add,
                kind: MarkKind::Pause,
                before: None,
                after: Some(at(D, "13:00")),
                punch_voided: false,
            },
            RequestedChange {
                action: ChangeAction::Add,
                kind: MarkKind::Resume,
                before: None,
                after: Some(at(D, "14:00")),
                punch_voided: false,
            },
        ]
    );
    let beto_before = effective(&pool, c.beto, D).await;

    decide(&pool, &lidia, &id.to_string(), true, "  ", NEXT, "12:00")
        .await
        .unwrap();
    let now = instant(&pool, NEXT, "12:00").await;

    // Exactly the requested day.
    assert_eq!(
        effective(&pool, c.ana, D).await,
        punches(&[
            ("in", "09:00"),
            ("pause", "13:00"),
            ("resume", "14:00"),
            ("out", "18:00")
        ])
    );
    assert_eq!(effective(&pool, c.beto, D).await, beto_before);
    // One row of the record per change: by the decider, for this request,
    // with its reason, at the instant of the approval.
    type RecordRow = (String, Uuid, Option<Uuid>, String, DateTime<Utc>);
    let record: Vec<RecordRow> = sqlx::query_as(
        "SELECT action, author_id, request_id, reason, created_at FROM attendance_corrections \
         ORDER BY created_at, COALESCE(new_at, previous_at)",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        record
            .iter()
            .map(|(action, ..)| action.as_str())
            .collect::<Vec<_>>(),
        ["retime", "void", "void", "add", "add"]
    );
    for (_, author, request, stored_reason, created) in &record {
        assert_eq!(
            (*author, *request, stored_reason.as_str(), *created),
            (lidia.id, Some(id), reason, now)
        );
    }
    // The decision, with an empty note stored as none.
    assert_eq!(
        decision_of(&pool, id).await,
        ("approved".to_owned(), Some(lidia.id), Some(now), None)
    );
    let own = mine(&pool, &ana, NEXT, "12:30").await;
    let line = &own.requests[0];
    assert_eq!(
        (
            line.status,
            line.decided_by.as_deref(),
            line.decided_at,
            &line.note
        ),
        (
            RequestStatus::Approved,
            Some("Lidia Prueba"),
            Some(at(NEXT, "12:00")),
            &None
        )
    );
    // The day editor lists the change with the decider as its author.
    let editor = corrections::ssr::editor_at(
        &pool,
        &lidia,
        &corrections::DayRef {
            employee: c.ana.to_string(),
            date: D.into(),
        },
        now,
    )
    .await
    .unwrap();
    assert!(editor
        .changes
        .iter()
        .all(|change| change.author == "Lidia Prueba" && change.reason == reason));

    // Her Reloj shows the corrected day: its punches and its total.
    let history =
        crate::attendance::clock::ssr::history_at(&pool, DEMO_ORG_ID, c.ana, "2026-12", now)
            .await
            .unwrap();
    let day = history.days.iter().find(|day| day.date == date(D)).unwrap();
    assert_eq!(
        day.marks
            .iter()
            .map(|mark| (mark.kind, mark.at.format("%H:%M").to_string()))
            .collect::<Vec<_>>(),
        [
            (MarkKind::In, "09:00".to_owned()),
            (MarkKind::Pause, "13:00".to_owned()),
            (MarkKind::Resume, "14:00".to_owned()),
            (MarkKind::Out, "18:00".to_owned()),
        ]
    );
    assert_eq!(day.worked_secs, 8 * 3600);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_approval_is_refused_when_the_day_no_longer_validates(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let rrhh = signed(&pool, "admin@control.test").await;

    // A full day asked for; meanwhile RR.HH. loaded part of it.
    let added = ask(
        &pool,
        &ana,
        &request(c.ana, D, "Olvidé marcar", full_day()),
        NEXT,
        "08:00",
    )
    .await
    .unwrap();
    corrections::ssr::correct_at(
        &pool,
        &rrhh,
        &request(
            c.ana,
            D,
            "Carga de RR.HH.",
            vec![add(MarkKind::In, "10:00"), add(MarkKind::Out, "12:00")],
        ),
        instant(&pool, NEXT, "09:00").await,
    )
    .await
    .unwrap();
    // An entry to move; meanwhile RR.HH. moved it.
    mark(&pool, c.ana, BEFORE, "09:10", "in").await;
    mark(&pool, c.ana, BEFORE, "17:00", "out").await;
    let late = punch(&pool, c.ana, BEFORE, "09:10", "in").await;
    let moved = ask(
        &pool,
        &ana,
        &request(
            c.ana,
            BEFORE,
            "Llegué a horario",
            vec![retime(late, "09:00")],
        ),
        NEXT,
        "08:00",
    )
    .await
    .unwrap();
    corrections::ssr::correct_at(
        &pool,
        &rrhh,
        &request(c.ana, BEFORE, "Ajuste", vec![retime(late, "09:05")]),
        instant(&pool, NEXT, "09:00").await,
    )
    .await
    .unwrap();

    // The decider sees that the punch changed.
    let list = approvals(&pool, &lidia).await.unwrap();
    let line = list.pending.iter().find(|line| line.id == moved).unwrap();
    assert!(line.changes[0].punch_voided);
    let line = list.pending.iter().find(|line| line.id == added).unwrap();
    assert!(line.changes.iter().all(|change| !change.punch_voided));

    let before = stored(&pool).await;
    for (request, why) in [
        (
            added,
            "la jornada se superpone con otra jornada de la persona.",
        ),
        (moved, "ese marcaje ya está anulado."),
    ] {
        assert_eq!(
            decide(&pool, &lidia, &request.to_string(), true, "", NEXT, "12:00").await,
            Err(format!("{NO_LONGER_APPLIES}: {why}"))
        );
        assert_eq!(decision_of(&pool, request).await.0, "pending");
    }
    assert_eq!(stored(&pool).await, before, "nothing was written");

    // It can still be rejected.
    decide(
        &pool,
        &lidia,
        &moved.to_string(),
        false,
        "RR.HH. ya lo corrigió",
        NEXT,
        "12:00",
    )
    .await
    .unwrap();
    assert_eq!(decision_of(&pool, moved).await.0, "rejected");
}

// ---------------------------------------------------------------------------
// The state of a request
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn each_transition_happens_once_and_a_refused_one_changes_nothing(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let input = |reason: &str| request(c.ana, D, reason, full_day());
    let refused = |result: Result<(), String>, refusal: &str| {
        assert_eq!(result, Err(refusal.to_owned()));
    };

    // Pending → cancelled, by the person who asked and only by them.
    let first = ask(&pool, &ana, &input("Primera"), NEXT, "08:00")
        .await
        .unwrap()
        .to_string();
    let before = stored(&pool).await;
    refused(cancel(&pool, &lidia, &first, NEXT, "09:00").await, DENIED);
    refused(
        decide(&pool, &lidia, &first, false, "  ", NEXT, "09:00").await,
        NOTE_REQUIRED,
    );
    refused(
        decide(
            &pool,
            &lidia,
            &first,
            false,
            &"n".repeat(251),
            NEXT,
            "09:00",
        )
        .await,
        NOTE_TOO_LONG,
    );
    for unknown in [Uuid::new_v4().to_string(), "no-es-un-id".to_owned()] {
        refused(
            decide(&pool, &lidia, &unknown, true, "", NEXT, "09:00").await,
            DENIED,
        );
        refused(cancel(&pool, &ana, &unknown, NEXT, "09:00").await, DENIED);
    }
    assert_eq!(stored(&pool).await, before);
    cancel(&pool, &ana, &first, NEXT, "09:00").await.unwrap();
    let cancelled_at = instant(&pool, NEXT, "09:00").await;
    assert_eq!(
        decision_of(&pool, first.parse().unwrap()).await,
        (
            "cancelled".to_owned(),
            Some(ana.id),
            Some(cancelled_at),
            None
        )
    );
    let before = stored(&pool).await;
    refused(
        cancel(&pool, &ana, &first, NEXT, "10:00").await,
        NOT_PENDING,
    );
    refused(
        decide(&pool, &lidia, &first, true, "", NEXT, "10:00").await,
        NOT_PENDING,
    );
    refused(
        decide(&pool, &lidia, &first, false, "Tarde", NEXT, "10:00").await,
        NOT_PENDING,
    );
    assert_eq!(stored(&pool).await, before);

    // Pending → rejected, with the note.
    let second = ask(&pool, &ana, &input("Segunda"), NEXT, "09:30")
        .await
        .unwrap()
        .to_string();
    decide(
        &pool,
        &lidia,
        &second,
        false,
        "  No coincide  ",
        NEXT,
        "10:00",
    )
    .await
    .unwrap();
    assert_eq!(
        decision_of(&pool, second.parse().unwrap()).await,
        (
            "rejected".to_owned(),
            Some(lidia.id),
            Some(instant(&pool, NEXT, "10:00").await),
            Some("No coincide".to_owned())
        )
    );
    let before = stored(&pool).await;
    refused(
        cancel(&pool, &ana, &second, NEXT, "11:00").await,
        NOT_PENDING,
    );
    refused(
        decide(&pool, &lidia, &second, true, "", NEXT, "11:00").await,
        NOT_PENDING,
    );
    assert_eq!(stored(&pool).await, before);

    // Pending → approved, once.
    let third = ask(&pool, &ana, &input("Tercera"), NEXT, "10:30")
        .await
        .unwrap()
        .to_string();
    decide(&pool, &lidia, &third, true, "Ok", NEXT, "11:00")
        .await
        .unwrap();
    let before = stored(&pool).await;
    assert_eq!(before[1].len(), 2, "one record row per change");
    refused(
        decide(&pool, &lidia, &third, true, "", NEXT, "12:00").await,
        NOT_PENDING,
    );
    refused(
        decide(&pool, &lidia, &third, false, "Mejor no", NEXT, "12:00").await,
        NOT_PENDING,
    );
    refused(
        cancel(&pool, &ana, &third, NEXT, "12:00").await,
        NOT_PENDING,
    );
    assert_eq!(stored(&pool).await, before, "applied once");

    // Her list: each state with the decider's note.
    let own = mine(&pool, &ana, NEXT, "12:00").await;
    let states: Vec<(&str, RequestStatus, Option<&str>, Option<&str>)> = own
        .requests
        .iter()
        .map(|line| {
            (
                line.reason.as_str(),
                line.status,
                line.decided_by.as_deref(),
                line.note.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            (
                "Tercera",
                RequestStatus::Approved,
                Some("Lidia Prueba"),
                Some("Ok")
            ),
            (
                "Segunda",
                RequestStatus::Rejected,
                Some("Lidia Prueba"),
                Some("No coincide")
            ),
            (
                "Primera",
                RequestStatus::Cancelled,
                Some("Ana Prueba"),
                None
            ),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn decisions_and_a_cancellation_waiting_on_one_request_apply_once(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let rrhh = signed(&pool, "admin@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;

    for (day, rival) in [(D, &ana), (BEFORE, &rrhh)] {
        let id = ask(
            &pool,
            &ana,
            &request(c.ana, day, "Olvidé marcar", full_day()),
            NEXT,
            "08:00",
        )
        .await
        .unwrap();
        // The request is held while the approval and its rival (the
        // person's cancellation, or another decider's approval) both arrive.
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM attendance_requests WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(&mut *holder)
            .await
            .unwrap();
        let approve = {
            let (pool, lidia) = (pool.clone(), lidia.clone());
            tokio::spawn(async move {
                let decision = Decision {
                    request: id.to_string(),
                    approve: true,
                    note: String::new(),
                };
                ssr::decide_at(&pool, &lidia, &decision, now)
                    .await
                    .map_err(|err| refusal_text(&err))
            })
        };
        let other = {
            let (pool, rival) = (pool.clone(), rival.clone());
            tokio::spawn(async move {
                let result = if rival.role == Role::Employee {
                    ssr::cancel_at(&pool, &rival, &id.to_string(), now).await
                } else {
                    let decision = Decision {
                        request: id.to_string(),
                        approve: true,
                        note: String::new(),
                    };
                    ssr::decide_at(&pool, &rival, &decision, now).await
                };
                result.map_err(|err| refusal_text(&err))
            })
        };
        until_waiting(&pool, 2).await;
        holder.rollback().await.unwrap();
        let results = [approve.await.unwrap(), other.await.unwrap()];
        assert_eq!(
            results.iter().filter(|result| result.is_ok()).count(),
            1,
            "{results:?}"
        );
        assert!(
            results.contains(&Err(NOT_PENDING.to_owned())),
            "{results:?}"
        );
        let (status, ..) = decision_of(&pool, id).await;
        let applied: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM attendance_corrections WHERE request_id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let expected = if status == "approved" { 2 } else { 0 };
        assert_eq!(applied, expected, "{status}: applied once at most");
        assert_eq!(effective(&pool, c.ana, day).await.len() as i64, expected);
    }
}

// ---------------------------------------------------------------------------
// The history is never rewritten
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_request_is_never_deleted_and_its_decision_is_written_once(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = signed(&pool, "ana@control.test").await;
    let lidia = signed(&pool, "lidia@control.test").await;
    let id = ask(
        &pool,
        &ana,
        &request(c.ana, D, "Olvidé marcar", full_day()),
        NEXT,
        "08:00",
    )
    .await
    .unwrap();
    for sql in [
        "UPDATE attendance_requests SET reason = 'Otra' WHERE id = $1",
        "UPDATE attendance_requests SET day = day - 1 WHERE id = $1",
        "DELETE FROM attendance_requests WHERE id = $1",
        "UPDATE attendance_request_changes SET new_time = '10:00' WHERE request_id = $1",
        "DELETE FROM attendance_request_changes WHERE request_id = $1",
        // A rejection carries its note.
        "UPDATE attendance_requests SET status = 'rejected', decided_by = requested_by, \
             decided_at = now() WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(id)
            .execute(&pool)
            .await
            .expect_err(sql);
    }
    decide(&pool, &lidia, &id.to_string(), false, "No", NEXT, "09:00")
        .await
        .unwrap();
    for sql in [
        "UPDATE attendance_requests SET status = 'pending', decided_by = NULL, \
             decided_at = NULL, decision_note = NULL WHERE id = $1",
        "UPDATE attendance_requests SET decision_note = 'Otra' WHERE id = $1",
        "DELETE FROM attendance_requests WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(id)
            .execute(&pool)
            .await
            .expect_err(sql);
    }
    assert_eq!(decision_of(&pool, id).await.0, "rejected");
}

// ---------------------------------------------------------------------------
// Through HTTP
// ---------------------------------------------------------------------------

/// POSTs a form-encoded `body` (the default encoding of a server function).
async fn post_form(
    app: &axum::Router,
    path: &str,
    session: &str,
    body: &str,
) -> (StatusCode, String) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(path)
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(COOKIE, format!("nexo_session={session}"))
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    (response.status(), text(response).await)
}

#[sqlx::test(migrations = "./migrations")]
async fn the_endpoints_ask_decide_cancel_and_refuse_through_http(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let leader = login(&app, "lidia@control.test").await;
    let collaborator = login(&app, "ana@control.test").await;
    // The endpoints read the real "now": the company's yesterday is always
    // in reach and in the past.
    let yesterday: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date - 1")
        .bind(ZONE)
        .fetch_one(&pool)
        .await
        .unwrap();
    let input = request(c.ana, &yesterday.to_string(), "Olvidé marcar", full_day());

    // The collaborator asks and sees it; the approvals are not theirs.
    let (status, body) = post(
        &app,
        requests::AskCorrection::PATH,
        &collaborator,
        "input",
        &input,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = post_form(&app, requests::MyRequests::PATH, &collaborator, "").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let own: OwnRequests = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(own.requests.len(), 1);
    let id = own.requests[0].id;
    for path in [requests::Approvals::PATH, requests::PendingRequests::PATH] {
        let (status, body) = post_form(&app, path, &collaborator, "").await;
        assert_ne!(status, StatusCode::OK);
        assert!(body.contains(DENIED), "{body}");
    }
    let (status, body) = post(
        &app,
        requests::DecideRequest::PATH,
        &collaborator,
        "decision",
        &Decision {
            request: id.to_string(),
            approve: true,
            note: String::new(),
        },
    )
    .await;
    assert!(status != StatusCode::OK && body.contains(DENIED), "{body}");

    // The leader sees it, counts it and approves it.
    let (status, body) = post_form(&app, requests::PendingRequests::PATH, &leader, "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "1"));
    let (status, body) = post_form(&app, requests::Approvals::PATH, &leader, "").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let list: ApprovalList = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(names(&list.pending), ["Ana Prueba"]);
    let (status, body) = post(
        &app,
        requests::DecideRequest::PATH,
        &leader,
        "decision",
        &Decision {
            request: id.to_string(),
            approve: true,
            note: String::new(),
        },
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        effective(&pool, c.ana, &yesterday.to_string()).await.len(),
        2
    );

    // A cancellation of a decided request is refused with its message.
    let (status, body) = post_form(
        &app,
        requests::CancelRequest::PATH,
        &collaborator,
        &format!("request={id}"),
    )
    .await;
    assert!(
        status != StatusCode::OK && body.contains(NOT_PENDING),
        "{body}"
    );

    // Her day for the form, and a day out of reach.
    let (status, body) = post_form(
        &app,
        requests::MyDay::PATH,
        &collaborator,
        &format!("date={yesterday}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let day: requests::OwnDay = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!((day.employee, day.punches.len()), (c.ana, 2));
    let (status, body) = post_form(
        &app,
        requests::MyDay::PATH,
        &collaborator,
        "date=2000-01-01",
    )
    .await;
    assert!(
        status != StatusCode::OK && body.contains(DAY_TOO_OLD),
        "{body}"
    );
}

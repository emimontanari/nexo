//! Verifier probes for `odd/tasks/vacaciones-cancelar.md` (S1–S5):
//! independent of `cancel_tests.rs`, driving the rules through the public
//! surface — HTTP server-fn endpoints and rendered HTML — plus the stored
//! audit fields the spec itself is about (S5).

use leptos::prelude::*;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

use super::absences::{AbsenceCalendar, AreaAbsences, AreaOverlaps, OverlapSummary};
use super::gestion_tests::{auth, org_b_request, status_of, team};
use super::team::{TeamLeaveRequests, TeamRequestsCsv};
use super::tests::{app, day, form_body, insert_request, login, pday, period, post, type_id};
use crate::leaves::{
    CancelLeaveRequest, DecideLeave, LeaveRequestView, LeaveSummary, MyLeaveRequests,
};
use axum::http::StatusCode;
use leptos::server_fn::ServerFn;

const CANNOT_CANCEL: &str = "No podés cancelar esta solicitud.";
const NOT_FOUND: &str = "La solicitud no existe.";

/// `(status, approver_id, decided_at)` of a request row.
type Audit = (String, Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>);

async fn audit(pool: &sqlx::PgPool, id: Uuid) -> Audit {
    sqlx::query_as("SELECT status, approver_id, decided_at FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn department(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn set_department(pool: &sqlx::PgPool, employee: Uuid, department: Uuid) {
    sqlx::query("UPDATE employees SET department_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(department)
        .execute(pool)
        .await
        .unwrap();
}

/// A pending vacation of `employee` from 2 March, `days` calendar days.
async fn pending_vacation(pool: &sqlx::PgPool, employee: Uuid, days: u32) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    // In the vacation period in force, which "Mis saldos" counts.
    let start = pday(3, 2);
    let end = start + chrono::Duration::days(i64::from(days) - 1);
    insert_request(
        pool,
        DEMO_ORG_ID,
        employee,
        vacation,
        (start, end),
        "pending",
        None,
    )
    .await
}

fn cancel_body(id: &str) -> String {
    form_body(&[("id", id)])
}

async fn cancel_over(app: &axum::Router, session: &str, id: &str) -> (StatusCode, String) {
    let (status, _, text) = post(
        app,
        CancelLeaveRequest::PATH,
        &cancel_body(id),
        Some(session),
    )
    .await;
    (status, text)
}

/// POSTs `pairs` to `path` as a signed-in user and parses the JSON answer.
async fn http_json<T: DeserializeOwned>(
    app: &axum::Router,
    path: &str,
    pairs: &[(&str, &str)],
    session: &str,
) -> T {
    let body = form_body(pairs);
    let (status, _, text) = post(app, path, &body, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}: {text}");
    leptos::serde_json::from_str(&text).unwrap_or_else(|_| panic!("{path}: {text}"))
}

/// The approval queue of `session`: the pending rows of the Gestión list
/// (the removed `pending_approvals` answered the same, S10 of
/// `odd/tasks/vacaciones-cierre.md`).
async fn pending_queue(app: &axum::Router, session: &str) -> Vec<LeaveRequestView> {
    let rows: Vec<super::team::TeamRequest> =
        http_json(app, TeamLeaveRequests::PATH, &[], session).await;
    rows.into_iter()
        .filter(|row| row.request.status == "pending")
        .map(|row| row.request)
        .collect()
}

// ---------------------------------------------------------------------------
// S1/S4: who may cancel, and what a stranger learns
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn http_only_the_owner_cancels_a_pending_request(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 5).await;
    let app = app(pool.clone());
    let untouched = audit(&pool, id).await;
    assert_eq!(untouched.0, "pending");

    // A colleague, her leader, another leader and an admin: denied, and
    // each denial writes nothing.
    for email in [
        "raul@nexo.test",
        "lidia@nexo.test",
        "otto@nexo.test",
        "admin@nexo.test",
    ] {
        let session = login(&app, email).await;
        let (status, text) = cancel_over(&app, &session, &id.to_string()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}: {text}");
        assert!(text.contains(CANNOT_CANCEL), "{email}: {text}");
        assert_eq!(audit(&pool, id).await, untouched, "{email} wrote nothing");
    }

    // Signed out: not authorised.
    let (status, _, text) = post(
        &app,
        CancelLeaveRequest::PATH,
        &cancel_body(&id.to_string()),
        None,
    )
    .await;
    assert_ne!(status, StatusCode::OK, "{text}");
    assert_eq!(audit(&pool, id).await, untouched);

    // The owner cancels.
    let rita = login(&app, "rita@nexo.test").await;
    let (status, text) = cancel_over(&app, &rita, &id.to_string()).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let rita_user = auth(&pool, "rita@nexo.test").await;
    let (after, approver, decided) = audit(&pool, id).await;
    assert_eq!(after, "cancelled");
    // S8 of `odd/tasks/vacaciones-periodo-lct.md`: own columns.
    assert_eq!((approver, decided), (None, None));
    let (by, at): (Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>) =
        sqlx::query_as("SELECT cancelled_by, cancelled_at FROM leave_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(by, Some(rita_user.id), "S5: who cancelled is stored");
    assert!(at.is_some(), "S5: when it was cancelled is stored");

    // Twice: no longer pending, denied like any resolved request.
    let (status, text) = cancel_over(&app, &rita, &id.to_string()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(CANNOT_CANCEL), "{text}");

    // Unknown, malformed and other-tenant ids: one generic not-found
    // message, revealing nothing (the other tenant's row stays pending).
    let unknown = Uuid::new_v4().to_string();
    let (_, other_tenant) = org_b_request(&pool).await;
    for raw in ["no-es-un-uuid", unknown.as_str(), &other_tenant.to_string()] {
        let (status, text) = cancel_over(&app, &rita, raw).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{raw}: {text}");
        assert!(text.contains(NOT_FOUND), "{raw}: {text}");
        assert!(!text.contains(CANNOT_CANCEL), "{raw}: {text}");
    }
    assert_eq!(
        status_of(&pool, other_tenant).await,
        "pending",
        "another tenant's row untouched"
    );
}

// ---------------------------------------------------------------------------
// S4/S5: resolved requests stay resolved; a decision is never overwritten
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn http_resolved_requests_survive_and_never_overwrite_a_cancel(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let app = app(pool.clone());
    let rita = login(&app, "rita@nexo.test").await;

    for status in ["approved", "rejected"] {
        let id = insert_request(
            &pool,
            DEMO_ORG_ID,
            t.rita,
            vacation,
            (day(3, 2), day(3, 4)),
            status,
            None,
        )
        .await;
        let before = audit(&pool, id).await;
        let (code, text) = cancel_over(&app, &rita, &id.to_string()).await;
        assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{status}: {text}");
        assert!(text.contains(CANNOT_CANCEL), "{status}: {text}");
        assert_eq!(audit(&pool, id).await, before, "{status}: nothing written");
    }

    // A decision landing after the cancel never overwrites it either.
    let id = pending_vacation(&pool, t.rita, 3).await;
    let (code, text) = cancel_over(&app, &rita, &id.to_string()).await;
    assert_eq!(code, StatusCode::OK, "{text}");

    let lidia = login(&app, "lidia@nexo.test").await;
    let body = form_body(&[("id", &id.to_string()), ("approve", "true")]);
    let (code, _, text) = post(&app, DecideLeave::PATH, &body, Some(&lidia)).await;
    assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains("La solicitud ya fue resuelta."), "{text}");
    assert_eq!(status_of(&pool, id).await, "cancelled", "the cancel stands");
}

// ---------------------------------------------------------------------------
// S1/S4: the detail payload tells only the owner they can cancel
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_detail_offers_the_cancel_to_its_owner_only(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 3).await;
    let raw = id.to_string();

    let rita = auth(&pool, "rita@nexo.test").await;
    let detail = super::detail::ssr::detail(&pool, &rita, &raw)
        .await
        .unwrap();
    assert_eq!(detail.status, "pending");
    assert!(detail.can_cancel, "the owner may cancel");
    assert!(!detail.can_decide, "never their own approver");

    for email in ["lidia@nexo.test", "admin@nexo.test"] {
        let user = auth(&pool, email).await;
        let detail = super::detail::ssr::detail(&pool, &user, &raw)
            .await
            .unwrap();
        assert!(detail.can_decide, "{email} decides");
        assert!(!detail.can_cancel, "{email} never cancels");
    }

    // A colleague: the generic detail not-found, nothing of the request.
    let raul = auth(&pool, "raul@nexo.test").await;
    let err = super::detail::ssr::detail(&pool, &raul, &raw)
        .await
        .unwrap_err();
    assert_eq!(super::request::error_text(&err), super::detail::NOT_FOUND);

    // Once cancelled: the owner's own detail shows the state and offers
    // nothing any more.
    crate::leaves::ssr::cancel(&pool, &rita, &raw)
        .await
        .unwrap();
    let detail = super::detail::ssr::detail(&pool, &rita, &raw)
        .await
        .unwrap();
    assert_eq!(detail.status, "cancelled");
    assert!(!detail.can_cancel && !detail.can_decide);
}

// ---------------------------------------------------------------------------
// S2: a cancelled request leaves every public count
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn http_a_cancelled_request_leaves_every_public_count(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let ventas = department(&pool, "Ventas").await;
    for employee in [t.rita, t.raul, t.lidia] {
        set_department(&pool, employee, ventas).await;
    }
    let id = pending_vacation(&pool, t.rita, 5).await;
    let other = pending_vacation(&pool, t.raul, 1).await;
    let app = app(pool.clone());
    let raul_session = login(&app, "raul@nexo.test").await;
    let rita_session = login(&app, "rita@nexo.test").await;
    let lidia_session = login(&app, "lidia@nexo.test").await;

    let month = pday(3, 1).format("%Y-%m").to_string();
    let (start, end) = (pday(3, 2).to_string(), pday(3, 6).to_string());

    // Before the cancel: the request is everywhere it used to be.
    let before: AbsenceCalendar = http_json(
        &app,
        AreaAbsences::PATH,
        &[("month", &month)],
        &raul_session,
    )
    .await;
    let rita = before.people.iter().find(|p| p.id == t.rita).unwrap();
    assert_eq!(rita.absences.len(), 1, "her pending days are an absence");

    let overlaps: OverlapSummary = http_json(
        &app,
        AreaOverlaps::PATH,
        &[("start", &start), ("end", &end), ("employee_id", "")],
        &lidia_session,
    )
    .await;
    assert!(overlaps.names.iter().any(|name| name.contains("Rita")));
    assert!(overlaps.pending >= 1);

    let summary: LeaveSummary = super::tests::my_summary(&app, &rita_session).await;
    assert_eq!(summary.pending_days, 5);

    let queue: Vec<LeaveRequestView> = pending_queue(&app, &lidia_session).await;
    assert!(queue.iter().any(|r| r.id == id));

    let mine: Vec<LeaveRequestView> =
        http_json(&app, MyLeaveRequests::PATH, &[], &rita_session).await;
    assert!(mine.iter().any(|r| r.id == id && r.status == "pending"));

    // The owner cancels over HTTP.
    let (status, text) = cancel_over(&app, &rita_session, &id.to_string()).await;
    assert_eq!(status, StatusCode::OK, "{text}");

    // The absence calendar: she has no absence any more; Raúl still does.
    let after: AbsenceCalendar = http_json(
        &app,
        AreaAbsences::PATH,
        &[("month", &month)],
        &raul_session,
    )
    .await;
    let rita = after.people.iter().find(|p| p.id == t.rita).unwrap();
    assert!(
        rita.absences.is_empty(),
        "a cancelled request is no absence"
    );
    let raul = after.people.iter().find(|p| p.id == t.raul).unwrap();
    assert_eq!(raul.absences.len(), 1, "the calendar still works");

    // The área-overlap answer: no Rita, fewer pending.
    let overlaps: OverlapSummary = http_json(
        &app,
        AreaOverlaps::PATH,
        &[("start", &start), ("end", &end), ("employee_id", "")],
        &lidia_session,
    )
    .await;
    assert!(
        !overlaps.names.iter().any(|name| name.contains("Rita")),
        "{:?}",
        overlaps.names
    );

    // "Mis saldos": neither pending nor used; the period is untouched.
    let summary: LeaveSummary = super::tests::my_summary(&app, &rita_session).await;
    assert_eq!(
        (summary.pending_days, summary.used_days),
        (0, 0),
        "a cancelled request consumes nothing"
    );
    assert_eq!(summary.remaining_days, summary.total_days);

    // The approval queue of Gestión keeps only the real pending one.
    let queue: Vec<LeaveRequestView> = pending_queue(&app, &lidia_session).await;
    assert_eq!(
        queue.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![other],
        "the cancelled request left the queue"
    );

    // "Mis vacaciones": the row stays, with its own state.
    let mine: Vec<LeaveRequestView> =
        http_json(&app, MyLeaveRequests::PATH, &[], &rita_session).await;
    let row = mine.iter().find(|r| r.id == id).unwrap();
    assert_eq!(row.status, "cancelled");

    // Gestión's list carries it (so the filter can), with no decision.
    let list: leptos::serde_json::Value =
        http_json(&app, TeamLeaveRequests::PATH, &[], &lidia_session).await;
    let text = list.to_string();
    assert!(text.contains(&id.to_string()), "listed under Todos");
    assert!(text.contains("cancelled"), "{text}");

    // "Saldos" of Gestión counts her pending days as zero again.
    let leader = auth(&pool, "lidia@nexo.test").await;
    let balances = super::team::ssr::team_balances(&pool, &leader, period())
        .await
        .unwrap();
    let rita = balances.members.iter().find(|m| m.id == t.rita).unwrap();
    let vacations = rita
        .balances
        .iter()
        .find(|b| b.code == "vacaciones")
        .unwrap();
    assert_eq!(vacations.pending_days, 0);

    // The CSV: "Canceladas" exports her with that state; "Pendientes"
    // does not; "Todos los estados" still does.
    let ask = |status: &'static str| {
        let app = &app;
        let lidia_session = &lidia_session;
        async move {
            let body = form_body(&[
                ("query[search]", ""),
                ("query[status]", status),
                ("query[sort]", "estado"),
                ("query[descending]", "false"),
            ]);
            let (code, _, text) =
                post(app, TeamRequestsCsv::PATH, &body, Some(lidia_session)).await;
            assert_eq!(code, StatusCode::OK, "{status}: {text}");
            let csv: String = leptos::serde_json::from_str(&text).unwrap();
            csv
        }
    };
    let cancelled_csv = ask("cancelled").await;
    assert!(cancelled_csv.contains(",Cancelada,"), "{cancelled_csv}");
    assert!(cancelled_csv.contains("Rita"), "{cancelled_csv}");
    assert!(!cancelled_csv.contains("Raúl Prueba"), "{cancelled_csv}");
    let pending_csv = ask("pending").await;
    assert!(pending_csv.contains("Raúl Prueba"), "{pending_csv}");
    assert!(!pending_csv.contains("Rita"), "{pending_csv}");
    let all_csv = ask("").await;
    assert!(
        all_csv.contains("Rita") && all_csv.contains(",Cancelada,"),
        "{all_csv}"
    );
}

// ---------------------------------------------------------------------------
// S3: the confirmation copy, and a failed cancel stays on screen
// ---------------------------------------------------------------------------

fn own_pending() -> super::detail::RequestDetail {
    super::detail::RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        id: Uuid::new_v4(),
        leave_type_name: "Vacaciones".into(),
        status: "pending".into(),
        start_date: day(3, 2),
        end_date: day(3, 4),
        days: 3,
        requested_on: day(2, 3),
        reason: None,
        responder: "Lidia Prueba".into(),
        responder_until: None,
        requester: None,
        balance: None,
        can_decide: false,
        can_cancel: true,
        as_admin: false,
        warnings: Vec::new(),
        cancellation: None,
        exception: None,
        loaded_by: None,
        resolution: Default::default(),
    }
}

/// The drawer with `detail` loaded, `confirming` the cancel and an
/// optional error already on screen.
fn drawer_html(
    detail: super::detail::RequestDetail,
    confirming: bool,
    error: Option<String>,
) -> String {
    let id = detail.id.to_string();
    leptos::prelude::Owner::new().with(move || {
        let state = super::detail_view::DetailState::new();
        state.selected.set(Some(id));
        state.loaded.set(Some(Ok(detail)));
        state.confirm.set(confirming);
        if let Some(text) = error {
            state.error.set(Some(text));
        }
        let refresh = RwSignal::new(0);
        leptos::prelude::view! { <super::detail_view::RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    })
}

fn row_view(status: &str) -> LeaveRequestView {
    LeaveRequestView {
        leave_type_unit: "days".to_owned(),
        hours: None,
        id: Uuid::new_v4(),
        leave_type_code: "vacaciones".into(),
        leave_type_name: "Vacaciones".into(),
        deducts_balance: true,
        start_date: day(3, 2),
        end_date: day(3, 4),
        days: 3,
        reason: None,
        status: status.into(),
        requested_on: day(2, 3),
        requester_id: Uuid::new_v4(),
        requester_name: "Rita Prueba".into(),
        rejection_reason: None,
    }
}

#[test]
fn ui_the_confirmation_copy_and_a_failed_cancel_stay_on_screen() {
    // The trigger of the owner's pending request (S1: the panel footer).
    let html = drawer_html(own_pending(), false, None);
    assert!(html.contains(">Cancelar solicitud</button>"), "{html}");
    assert!(!html.contains("¿Cancelar esta solicitud?"), "{html}");

    // The exact confirmation copy (S3).
    let html = drawer_html(own_pending(), true, None);
    for text in [
        "¿Cancelar esta solicitud?",
        "La solicitud va a quedar cancelada y no se puede deshacer.",
        "Sí, cancelar",
        "Volver",
    ] {
        assert!(html.contains(text), "{text} missing: {html}");
    }
    assert!(
        !html.contains("Cancelar solicitud</button>"),
        "the confirmation replaces the trigger: {html}"
    );

    // A failed cancel: the panel stays open with the error inline (S3),
    // both answers still on screen.
    let html = drawer_html(own_pending(), true, Some(CANNOT_CANCEL.into()));
    assert!(html.contains("role=\"alert\""), "{html}");
    assert!(html.contains(CANNOT_CANCEL), "{html}");
    assert!(
        html.contains("Sí, cancelar") && html.contains("Volver"),
        "{html}"
    );

    // A stale answer (the user opened another request) changes nothing in
    // the drawer, but a success still refreshes the list; the answer for
    // the request on screen closes it or keeps the error.
    use super::detail_view::cancel_outcome;
    let stale = cancel_outcome(Some("b"), "a", Err(ServerFnError::new(CANNOT_CANCEL)));
    assert!(!stale.close && stale.error.is_none(), "not this request's");
    let closed = cancel_outcome(None, "a", Ok(()));
    assert!(closed.refresh && !closed.close, "the list still re-fetches");
    let mine = cancel_outcome(Some("a"), "a", Ok(()));
    assert!(mine.refresh && mine.close && mine.error.is_none());

    // The owner's row menu: the cancel only while pending (S1).
    let items = super::requests::row_items(&row_view("pending"));
    let cancel = items.iter().find(|i| i.key == "cancelar").unwrap();
    assert_eq!(cancel.label, "Cancelar solicitud");
    assert!(cancel.danger, "a destructive action");
    for status in ["approved", "rejected", "cancelled"] {
        let items = super::requests::row_items(&row_view(status));
        assert!(
            !items.iter().any(|i| i.key == "cancelar"),
            "{status}: {items:?}"
        );
    }

    // The approver's row menu (Gestión) never offers a cancel, whatever
    // the status (S1/S4).
    for status in ["pending", "approved", "rejected", "cancelled"] {
        let row = super::gestion_tests::row("Rita Ríos", status, true);
        let items = super::team_requests::row_items(&row);
        assert!(
            !items.iter().any(|i| i.key == "cancelar"),
            "{status}: the approver never cancels"
        );
    }

    // Gestión's filter offers "Canceladas" (S2).
    assert!(super::team_requests::status_options()
        .iter()
        .any(|o| o.value == "cancelled" && o.label == "Canceladas"));
}

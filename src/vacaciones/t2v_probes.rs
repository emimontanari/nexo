//! Verifier probes for T2 (S4, S5 of `odd/tasks/vacaciones-cierre.md`),
//! through the HTTP server-fn endpoints with real sessions. Dates are
//! derived from today in the company's zone and from the vacation period
//! in force, never from a fixed year.

use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Days, Duration, NaiveDate, Utc};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::absences::{
    AbsenceCalendar, AreaAbsences, AreaOverlaps, OverlapSummary, TeamAbsenceCalendar,
};
use super::data::{LeaveBalancesInPeriod, MyBalances, MyLeaveBalances};
use super::detail::{LeaveRequestDetail, RequestDetail};
use super::gestion_tests::{auth, team};
use super::quota::{AreaQuota, QuotaAnswer};
use super::team::{
    BulkDecideLeaves, BulkOutcome, CreateLeaveRequestFor, TeamBalances, TeamLeaveBalances,
    TeamLeaveRequests, TeamRequest, TeamRequestsCsv,
};
use super::tests::{app, form_body, insert_request, login, page, post, type_id, PASSWORD};
use crate::leaves::annul::AnnulLeave;
use crate::leaves::{CreateLeaveRequest, DecideLeave, LeaveRequestView, MyLeaveRequests};
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";
const NOT_FOUND: &str = "La solicitud no existe.";
const OWN: &str = "No podés anular tu propia solicitud.";
const NOT_APPROVED: &str = "Solo se puede anular una solicitud aprobada.";
const REJ_REQ: &str = "Escribí el motivo del rechazo.";
const ANN_REQ: &str = "Escribí el motivo de la anulación.";
const TOO_LONG: &str = "El motivo puede tener hasta 300 caracteres.";
const DECIDED: &str = "La solicitud ya fue resuelta.";

async fn snap(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(lr)::text FROM leave_requests lr WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn json<T: serde::de::DeserializeOwned>(
    app: &axum::Router,
    path: &str,
    body: &str,
    session: &str,
) -> T {
    let (status, _, text) = post(app, path, body, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path} {body}: {text}");
    leptos::serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}: {text}"))
}

async fn annul_http(
    app: &axum::Router,
    session: Option<&str>,
    id: &str,
    reason: Option<&str>,
) -> (StatusCode, String) {
    let mut pairs = vec![("id", id)];
    if let Some(r) = reason {
        pairs.push(("reason", r));
    }
    let (status, _, text) = post(app, AnnulLeave::PATH, &form_body(&pairs), session).await;
    (status, text)
}

async fn decide_http(
    app: &axum::Router,
    session: &str,
    id: Uuid,
    approve: bool,
    reason: Option<&str>,
) -> (StatusCode, String) {
    let id = id.to_string();
    let approve = approve.to_string();
    let mut pairs = vec![("id", id.as_str()), ("approve", approve.as_str())];
    if let Some(r) = reason {
        pairs.push(("reason", r));
    }
    let (status, _, text) = post(app, DecideLeave::PATH, &form_body(&pairs), Some(session)).await;
    (status, text)
}

async fn bulk_http(
    app: &axum::Router,
    session: &str,
    ids: &[Uuid],
    approve: bool,
    reason: Option<&str>,
) -> (StatusCode, String) {
    let keys: Vec<String> = (0..ids.len()).map(|i| format!("ids[{i}]")).collect();
    let vals: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
    let approve = approve.to_string();
    let mut pairs: Vec<(&str, &str)> = keys
        .iter()
        .zip(vals.iter())
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    pairs.push(("approve", approve.as_str()));
    if let Some(r) = reason {
        pairs.push(("reason", r));
    }
    let (status, _, text) = post(
        app,
        BulkDecideLeaves::PATH,
        &form_body(&pairs),
        Some(session),
    )
    .await;
    (status, text)
}

async fn create_own(
    app: &axum::Router,
    session: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> (StatusCode, String) {
    let body = form_body(&[
        ("input[leave_type_code]", "vacaciones"),
        ("input[start_date]", &from.to_string()),
        ("input[end_date]", &to.to_string()),
    ]);
    let (status, _, text) = post(app, CreateLeaveRequest::PATH, &body, Some(session)).await;
    (status, text)
}

async fn create_for(
    app: &axum::Router,
    session: &str,
    employee: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Uuid {
    let body = form_body(&[
        ("employee_id", &employee.to_string()),
        ("input[leave_type_code]", "vacaciones"),
        ("input[start_date]", &from.to_string()),
        ("input[end_date]", &to.to_string()),
    ]);
    json(app, CreateLeaveRequestFor::PATH, &body, session).await
}

/// (base, carried, total, used, pending, remaining) of the vacation card.
fn card(b: &MyBalances) -> (i64, i64, i64, i64, i64, i64) {
    let v = b.balances.iter().find(|b| b.code == "vacaciones").unwrap();
    (
        v.base_days,
        v.carried_days,
        v.total_days,
        v.used_days,
        v.pending_days,
        v.remaining_days.unwrap_or(-999),
    )
}

async fn period_card(
    app: &axum::Router,
    session: &str,
    who: &str,
    p: i32,
) -> (i64, i64, i64, i64, i64, i64) {
    let body = form_body(&[("employee_id", who), ("period", &p.to_string())]);
    let b: MyBalances = json(app, LeaveBalancesInPeriod::PATH, &body, session).await;
    assert_eq!(b.period, p);
    card(&b)
}

async fn team_card(
    app: &axum::Router,
    session: &str,
    person: Uuid,
) -> (i64, i64, i64, i64, i64, i64) {
    let t: TeamBalances = json(app, TeamLeaveBalances::PATH, "", session).await;
    let m = t.members.iter().find(|m| m.id == person).unwrap();
    let v = m.balances.iter().find(|b| b.code == "vacaciones").unwrap();
    (
        v.base_days,
        v.carried_days,
        v.total_days,
        v.used_days,
        v.pending_days,
        v.remaining_days.unwrap_or(-999),
    )
}

async fn calendar_count(
    app: &axum::Router,
    path: &str,
    session: &str,
    person: Uuid,
    day: NaiveDate,
) -> usize {
    let month = format!("{}-{:02}", day.year(), day.month());
    let cal: AbsenceCalendar = json(app, path, &form_body(&[("month", &month)]), session).await;
    cal.people.iter().find(|p| p.id == person).map_or(0, |p| {
        p.absences
            .iter()
            .filter(|a| a.start <= day && day <= a.end)
            .count()
    })
}

async fn foreign_admin_session(pool: &sqlx::PgPool, app: &axum::Router) -> (Uuid, String) {
    let (tenant, vacation, _) = super::tests::org_b(pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, 'boss@orgb.test', $2, 'admin')",
    )
    .bind(tenant)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    let emp: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bea', 'B', 'bea@orgb.test', 'X', '2020-01-01') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    let d = crate::leaves::clock_tests::demo_today() + Days::new(200);
    let foreign_req = insert_request(pool, tenant, emp, vacation, (d, d), "approved", None).await;
    (foreign_req, login(app, "boss@orgb.test").await)
}

/// A request of `employee` with `status` on a day derived from `offset`.
async fn row(
    pool: &sqlx::PgPool,
    employee: Uuid,
    offset: u64,
    status: &str,
    approver: Option<Uuid>,
) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    let d = crate::leaves::clock_tests::demo_today() + Days::new(offset);
    let id = insert_request(pool, DEMO_ORG_ID, employee, vacation, (d, d), status, None).await;
    if let Some(a) = approver {
        sqlx::query("UPDATE leave_requests SET approver_id = $2, decided_at = now() WHERE id = $1")
            .bind(id)
            .bind(a)
            .execute(pool)
            .await
            .unwrap();
    }
    id
}

fn render_drawer(detail: RequestDetail) -> String {
    Owner::new().with(move || {
        let state = super::detail_view::DetailState::new();
        state.selected.set(Some(detail.id.to_string()));
        state.loaded.set(Some(Ok(detail)));
        let refresh = RwSignal::new(0);
        view! { <super::detail_view::RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    })
}

fn render_my_table(rows: Vec<LeaveRequestView>) -> String {
    Owner::new().with(move || {
        view! { <super::requests::MyRequestsTable requests=rows refresh=RwSignal::new(0)/> }
            .into_view()
            .to_html()
    })
}

// ---------------------------------------------------------------------------
// S4
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn v_s4_rejection_reason_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let lidia_s = login(&app, "lidia@nexo.test").await;
    let rita_s = login(&app, "rita@nexo.test").await;
    let admin_s = login(&app, "admin@nexo.test").await;
    let otto_s = login(&app, "otto@nexo.test").await;
    let raul_s = login(&app, "raul@nexo.test").await;

    let rp = row(&pool, t.rita, 40, "pending", None).await;
    let qp = row(&pool, t.raul, 41, "pending", None).await;
    let before = (snap(&pool, rp).await, snap(&pool, qp).await);
    let a301 = "a".repeat(301);
    let n301 = "ñ".repeat(301);
    let cases: [(Option<&str>, &str); 6] = [
        (None, REJ_REQ),
        (Some(""), REJ_REQ),
        (Some("   "), REJ_REQ),
        (Some(" \n\t "), REJ_REQ),
        (Some(a301.as_str()), TOO_LONG),
        (Some(n301.as_str()), TOO_LONG),
    ];
    for (reason, expected) in cases {
        let (status, body) = decide_http(&app, &lidia_s, rp, false, reason).await;
        assert_ne!(status, StatusCode::OK);
        assert!(body.contains(expected), "{body}");
        let (status, body) = bulk_http(&app, &lidia_s, &[rp, qp], false, reason).await;
        assert_eq!(status, StatusCode::OK);
        let out: BulkOutcome = leptos::serde_json::from_str(&body).unwrap();
        assert_eq!(out.rows.len(), 2);
        for r in &out.rows {
            assert_eq!(r.error.as_deref(), Some(expected));
        }
        assert_eq!((snap(&pool, rp).await, snap(&pool, qp).await), before);
    }

    // 300 "ñ" fit; a trimmed reason is stored; an approval stores none.
    let fits = "ñ".repeat(300);
    let (status, body) = decide_http(&app, &lidia_s, rp, false, Some(&format!("  {fits} "))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let stored: (String, Option<String>, Option<Uuid>) = sqlx::query_as(
        "SELECT status, rejection_reason, approver_id FROM leave_requests WHERE id = $1",
    )
    .bind(rp)
    .fetch_one(&pool)
    .await
    .unwrap();
    let lidia = auth(&pool, "lidia@nexo.test").await;
    assert_eq!(
        stored,
        ("rejected".into(), Some(fits.clone()), Some(lidia.id))
    );

    let rj = row(&pool, t.rita, 50, "pending", None).await;
    let rk = row(&pool, t.raul, 51, "pending", None).await;
    let (status, body) =
        bulk_http(&app, &lidia_s, &[rj, rk], false, Some(" Cierre, \"mes\" ")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let out: BulkOutcome = leptos::serde_json::from_str(&body).unwrap();
    assert!(out.rows.iter().all(|r| r.error.is_none()), "{body}");
    for id in [rj, rk] {
        let r: Option<String> =
            sqlx::query_scalar("SELECT rejection_reason FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(r.as_deref(), Some("Cierre, \"mes\""));
    }

    let ap = row(&pool, t.rita, 60, "pending", None).await;
    let (status, body) = decide_http(&app, &lidia_s, ap, true, Some("Igual")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ap2 = row(&pool, t.raul, 61, "pending", None).await;
    let (status, body) = decide_http(&app, &lidia_s, ap2, true, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ap3 = row(&pool, t.raul, 62, "pending", None).await;
    let (status, body) = bulk_http(&app, &lidia_s, &[ap3], true, Some("Igual")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for id in [ap, ap2, ap3] {
        let r: (String, Option<String>) =
            sqlx::query_as("SELECT status, rejection_reason FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(r, ("approved".into(), None));
    }

    // An already decided request is not decided again.
    for (id, approve) in [(rp, true), (rp, false), (ap, false), (ap, true)] {
        let b = snap(&pool, id).await;
        let (status, body) = decide_http(&app, &lidia_s, id, approve, Some("Otro")).await;
        assert_ne!(status, StatusCode::OK);
        assert!(body.contains(DECIDED), "{body}");
        let (status, body) = bulk_http(&app, &lidia_s, &[id], approve, Some("Otro")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(DECIDED), "{body}");
        assert_eq!(snap(&pool, id).await, b);
    }

    // Who sees the reason: detail for the requester, her leader, the admin.
    let rejected = rj;
    let reason = Some("Cierre, \"mes\"".to_owned());
    for s in [&rita_s, &lidia_s, &admin_s] {
        let d: RequestDetail = json(
            &app,
            LeaveRequestDetail::PATH,
            &form_body(&[("id", &rejected.to_string())]),
            s,
        )
        .await;
        assert_eq!(d.resolution.rejection_reason, reason);
        assert!(!d.resolution.can_annul);
        let html = render_drawer(d);
        assert!(html.contains("Motivo del rechazo"), "{html}");
        assert!(
            html.contains("Cierre, &quot;mes&quot;") || html.contains("Cierre, \"mes\""),
            "{html}"
        );
    }
    for s in [&otto_s, &raul_s] {
        let (status, _, body) = post(
            &app,
            LeaveRequestDetail::PATH,
            &form_body(&[("id", &rejected.to_string())]),
            Some(s),
        )
        .await;
        assert_ne!(status, StatusCode::OK);
        assert!(!body.contains("Cierre"));
    }
    let own: Vec<LeaveRequestView> = json(&app, MyLeaveRequests::PATH, "", &rita_s).await;
    let mine = own.iter().find(|r| r.id == rejected).unwrap();
    assert_eq!(mine.rejection_reason, reason);
    let mine300 = own.iter().find(|r| r.id == rp).unwrap();
    assert_eq!(mine300.rejection_reason.as_deref(), Some(fits.as_str()));
    assert!(own
        .iter()
        .filter(|r| r.status != "rejected")
        .all(|r| r.rejection_reason.is_none()));
    let html = render_my_table(own.clone());
    assert_eq!(
        html.matches(r#"data-vacaciones="motivo-rechazo""#).count(),
        2,
        "{html}"
    );
    let (status, html) = page(&app, "/panel/vacaciones", &rita_s).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("Cierre, "), "{html}");
    for s in [&lidia_s, &admin_s] {
        let rows: Vec<TeamRequest> = json(&app, TeamLeaveRequests::PATH, "", s).await;
        let r = rows.iter().find(|r| r.request.id == rejected).unwrap();
        assert_eq!(r.request.rejection_reason, reason);
    }
    // CSV.
    let csv: String = json(
        &app,
        TeamRequestsCsv::PATH,
        &form_body(&[("query[status]", "rejected")]),
        &lidia_s,
    )
    .await;
    let mut lines = csv.lines();
    assert!(lines
        .next()
        .unwrap()
        .ends_with(",Excepción,Motivo del rechazo,Anulada por,Anulada el,Motivo de la anulación"));
    let body: Vec<&str> = lines.collect();
    assert_eq!(body.len(), 3, "{csv}");
    assert_eq!(
        body.iter()
            .filter(|l| l.ends_with(",No,\"Cierre, \"\"mes\"\"\",,,"))
            .count(),
        2,
        "{csv}"
    );
    assert_eq!(
        body.iter()
            .filter(|l| l.ends_with(&format!(",No,{fits},,,")))
            .count(),
        1,
        "{csv}"
    );
    let csv: String = json(
        &app,
        TeamRequestsCsv::PATH,
        &form_body(&[("query[status]", "approved")]),
        &lidia_s,
    )
    .await;
    for line in csv.lines().skip(1) {
        assert!(line.ends_with(",No,,,,"), "{line}");
    }
}

// ---------------------------------------------------------------------------
// S5 authorization and rules
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn v_s5_authorization_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let s = |e: &'static str| {
        let app = app.clone();
        async move { login(&app, e).await }
    };
    let (lidia_s, admin_s, otto_s, raul_s, rita_s) = (
        s("lidia@nexo.test").await,
        s("admin@nexo.test").await,
        s("otto@nexo.test").await,
        s("raul@nexo.test").await,
        s("rita@nexo.test").await,
    );
    let (foreign_req, foreign_s) = foreign_admin_session(&pool, &app).await;

    let approved = row(&pool, t.rita, 30, "approved", Some(lidia.id)).await;
    let pending = row(&pool, t.rita, 31, "pending", None).await;
    let rejected = row(&pool, t.rita, 32, "rejected", Some(lidia.id)).await;
    let cancelled = row(&pool, t.rita, 33, "cancelled", None).await;
    let annulled_already = row(&pool, t.rita, 34, "approved", Some(lidia.id)).await;
    let (st, b) = annul_http(
        &app,
        Some(&admin_s),
        &annulled_already.to_string(),
        Some("Primera"),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let statuses = [approved, pending, rejected, cancelled, annulled_already];

    // Refused callers: the same answer whatever the status, row untouched.
    let callers: [(&str, Option<&str>, &str); 5] = [
        (
            "otto (leader of another team)",
            Some(otto_s.as_str()),
            DENIED,
        ),
        ("raul (collaborator)", Some(raul_s.as_str()), DENIED),
        (
            "rita (requester, collaborator)",
            Some(rita_s.as_str()),
            DENIED,
        ),
        ("foreign admin", Some(foreign_s.as_str()), NOT_FOUND),
        ("signed out", None, ""),
    ];
    for (who, session, expected) in callers {
        let mut answers = Vec::new();
        for id in statuses {
            let b = snap(&pool, id).await;
            let (st, body) = annul_http(&app, session, &id.to_string(), Some("Motivo")).await;
            assert_ne!(st, StatusCode::OK, "{who}");
            assert!(body.contains(expected), "{who}: {body}");
            assert_eq!(snap(&pool, id).await, b, "{who}");
            answers.push((st, body));
        }
        assert!(
            answers.iter().all(|a| *a == answers[0]),
            "{who} learns the status: {answers:?}"
        );
    }

    // The requester themselves as a leader and as an admin.
    let lidia_approved = row(&pool, t.lidia, 35, "approved", Some(admin.id)).await;
    let lidia_pending = row(&pool, t.lidia, 36, "pending", None).await;
    let admin_approved = row(&pool, t.admin, 37, "approved", Some(admin.id)).await;
    let admin_pending = row(&pool, t.admin, 38, "pending", None).await;
    for (who, session, ids) in [
        ("lidia own", &lidia_s, [lidia_approved, lidia_pending]),
        ("admin own", &admin_s, [admin_approved, admin_pending]),
    ] {
        let mut answers = Vec::new();
        for id in ids {
            let b = snap(&pool, id).await;
            let (st, body) = annul_http(&app, Some(session), &id.to_string(), Some("Motivo")).await;
            assert_ne!(st, StatusCode::OK);
            assert!(body.contains(OWN), "{who}: {body}");
            assert_eq!(snap(&pool, id).await, b);
            answers.push((st, body));
        }
        assert_eq!(answers[0], answers[1], "{who}");
    }

    // Unknown / malformed / other tenant: the generic not found.
    let mut nf = Vec::new();
    for raw in [
        Uuid::new_v4().to_string(),
        "x".into(),
        String::new(),
        "  ".into(),
        format!("{approved}x"),
        foreign_req.to_string(),
    ] {
        for session in [&lidia_s, &admin_s] {
            let (st, body) = annul_http(&app, Some(session), &raw, Some("Motivo")).await;
            assert_ne!(st, StatusCode::OK, "{raw}");
            assert!(body.contains(NOT_FOUND), "{raw}: {body}");
            nf.push((st, body));
        }
    }
    assert!(nf.iter().all(|a| *a == nf[0]));
    let foreign_before: String = snap(&pool, foreign_req).await;
    // A missing id field.
    let (st, _, _) = post(
        &app,
        AnnulLeave::PATH,
        &form_body(&[("reason", "x")]),
        Some(&lidia_s),
    )
    .await;
    assert_ne!(st, StatusCode::OK);
    assert_eq!(snap(&pool, foreign_req).await, foreign_before);

    // Status and reason rules, for the managing leader.
    for id in [pending, rejected, cancelled, annulled_already] {
        let b = snap(&pool, id).await;
        let (st, body) = annul_http(&app, Some(&lidia_s), &id.to_string(), Some("Motivo")).await;
        assert_ne!(st, StatusCode::OK);
        assert!(body.contains(NOT_APPROVED), "{body}");
        assert_eq!(snap(&pool, id).await, b);
    }
    let b = snap(&pool, approved).await;
    let a301 = "a".repeat(301);
    for (reason, expected) in [
        (None, ANN_REQ),
        (Some(""), ANN_REQ),
        (Some("   "), ANN_REQ),
        (Some(a301.as_str()), TOO_LONG),
    ] {
        let (st, body) = annul_http(&app, Some(&lidia_s), &approved.to_string(), reason).await;
        assert_ne!(st, StatusCode::OK);
        assert!(body.contains(expected), "{body}");
        assert_eq!(snap(&pool, approved).await, b);
    }

    // The managing leader annuls; the trail keeps who approved.
    let (appr_before, dec_before): (Option<Uuid>, Option<DateTime<Utc>>) =
        sqlx::query_as("SELECT approver_id, decided_at FROM leave_requests WHERE id = $1")
            .bind(approved)
            .fetch_one(&pool)
            .await
            .unwrap();
    let t0 = Utc::now();
    let fits = "a".repeat(300);
    let (st, body) = annul_http(
        &app,
        Some(&lidia_s),
        &approved.to_string(),
        Some(&format!(" {fits} ")),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let t1 = Utc::now();
    // status, approver and when, annuller and when, why.
    type Trail = (
        String,
        Option<Uuid>,
        Option<DateTime<Utc>>,
        Option<Uuid>,
        Option<DateTime<Utc>>,
        Option<String>,
    );
    let after: Trail = sqlx::query_as(
        "SELECT status, approver_id, decided_at, annulled_by, annulled_at, annulment_reason \
             FROM leave_requests WHERE id = $1",
    )
    .bind(approved)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after.0, "annulled");
    assert_eq!((after.1, after.2), (appr_before, dec_before));
    assert_eq!(after.3, Some(lidia.id));
    let at = after.4.unwrap();
    assert!(at >= t0 - Duration::seconds(2) && at <= t1 + Duration::seconds(2));
    assert_eq!(after.5.as_deref(), Some(fits.as_str()));

    // The admin annuls a request of someone two levels down, and Lidia's.
    let raul_appr = row(&pool, t.raul, 39, "approved", Some(lidia.id)).await;
    let (st, body) = annul_http(&app, Some(&admin_s), &raul_appr.to_string(), Some("RR.HH.")).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (st, body) = annul_http(
        &app,
        Some(&admin_s),
        &lidia_approved.to_string(),
        Some("RR.HH."),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    // Otto (other team leader) on Olga's (his own report): allowed.
    let otto = auth(&pool, "otto@nexo.test").await;
    let olga_appr = row(&pool, t.olga, 40, "approved", Some(otto.id)).await;
    let (st, body) = annul_http(&app, Some(&otto_s), &olga_appr.to_string(), Some("Equipo")).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    // But Lidia not on Olga's.
    let olga2 = row(&pool, t.olga, 41, "approved", Some(otto.id)).await;
    let (st, body) = annul_http(&app, Some(&lidia_s), &olga2.to_string(), Some("x")).await;
    assert_ne!(st, StatusCode::OK);
    assert!(body.contains(DENIED), "{body}");

    // Two concurrent annulments over HTTP: exactly one lands.
    for round in 0..3u64 {
        let id = row(&pool, t.rita, 70 + round, "approved", Some(lidia.id)).await;
        let raw = id.to_string();
        let (a, b) = crate::leaves::tests::race_behind_row_locks(
            &pool,
            "leave_requests",
            &[id],
            annul_http(&app, Some(&lidia_s), &raw, Some("Líder")),
            annul_http(&app, Some(&admin_s), &raw, Some("Admin")),
        )
        .await;
        let oks = [&a, &b].iter().filter(|r| r.0 == StatusCode::OK).count();
        assert_eq!(oks, 1);
        let loser = if a.0 == StatusCode::OK { &b } else { &a };
        assert!(loser.1.contains(NOT_APPROVED), "{loser:?}");
        let (by, reason): (Option<Uuid>, Option<String>) = sqlx::query_as(
            "SELECT annulled_by, annulment_reason FROM leave_requests WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let winner_lidia = a.0 == StatusCode::OK;
        assert_eq!(
            (by, reason.as_deref()),
            if winner_lidia {
                (Some(lidia.id), Some("Líder"))
            } else {
                (Some(admin.id), Some("Admin"))
            }
        );
    }
}

// ---------------------------------------------------------------------------
// S5 effects with computed numbers, and consistency across consumers
// ---------------------------------------------------------------------------

fn policy() -> crate::leaves::policy::LeavePolicy {
    crate::leaves::policy::LeavePolicy::default()
}

#[sqlx::test(migrations = "./migrations")]
async fn v_s5_effects_and_consistency(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let ventas: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, max_absent) VALUES ($1, 'Ventas', 1) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    for person in [t.rita, t.raul, t.lidia] {
        sqlx::query("UPDATE employees SET department_id = $2 WHERE id = $1")
            .bind(person)
            .bind(ventas)
            .execute(&pool)
            .await
            .unwrap();
    }
    let app = app(pool.clone());
    let lidia_s = login(&app, "lidia@nexo.test").await;
    let rita_s = login(&app, "rita@nexo.test").await;
    let admin_s = login(&app, "admin@nexo.test").await;
    let raul_s = login(&app, "raul@nexo.test").await;

    let today = crate::leaves::clock_tests::demo_today();
    let p0 = policy().current_period(today);
    let b_from = policy().period_bounds(p0).0; // Oct 1 of P0
    let b_to = b_from + Days::new(2); // 3 days
    let a_from = policy().period_bounds(p0 + 1).0; // Oct 1 of P0+1, always ahead
    let a_to = a_from + Days::new(9); // 10 days

    // Expected numbers (hire Mar 1 of P0 → 14 base days in P0, P0+1, P0+2;
    // carry-over All, from the company's start period P0).
    let rita = t.rita.to_string();
    let card0 = |s: &str| {
        let app = app.clone();
        let s = s.to_owned();
        async move {
            let b: MyBalances = json(&app, MyLeaveBalances::PATH, "", &s).await;
            assert_eq!(b.period, p0);
            card(&b)
        }
    };
    assert_eq!(card0(&rita_s).await, (14, 0, 14, 0, 0, 14));

    let b = create_for(&app, &admin_s, t.rita, b_from, b_to).await;
    let (st, body) = decide_http(&app, &lidia_s, b, true, None).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (st, body) = create_own(&app, &rita_s, a_from, a_to).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let a: Uuid = leptos::serde_json::from_str(&body).unwrap();
    let (st, body) = decide_http(&app, &lidia_s, a, true, None).await;
    assert_eq!(st, StatusCode::OK, "{body}");

    type C6 = (i64, i64, i64, i64, i64, i64);
    let check = |label: &'static str, e0: C6, e1: C6, e2: C6| {
        let app = app.clone();
        let (rita_s, lidia_s, rita) = (rita_s.clone(), lidia_s.clone(), rita.clone());
        async move {
            let got0 = card0(&rita_s).await;
            let got0b = period_card(&app, &rita_s, "", p0).await;
            let got0t = team_card(&app, &lidia_s, t.rita).await;
            let got1 = period_card(&app, &rita_s, "", p0 + 1).await;
            let got1l = period_card(&app, &lidia_s, &rita, p0 + 1).await;
            let got2 = period_card(&app, &rita_s, "", p0 + 2).await;
            assert_eq!((got0, got0b, got0t), (e0, e0, e0), "{label} P0");
            assert_eq!((got1, got1l), (e1, e1), "{label} P1");
            assert_eq!(got2, e2, "{label} P2");
        }
    };
    check(
        "both approved",
        (14, 0, 14, 3, 0, 11),
        (14, 11, 25, 10, 0, 15),
        (14, 15, 29, 0, 0, 29),
    )
    .await;

    // Calendars, overlap notice, quota, own overlap, before.
    let area = AreaAbsences::PATH;
    let teamc = TeamAbsenceCalendar::PATH;
    for (day, n) in [(a_from, 1), (b_from, 1)] {
        assert_eq!(calendar_count(&app, area, &raul_s, t.rita, day).await, n);
        assert_eq!(calendar_count(&app, teamc, &lidia_s, t.rita, day).await, n);
        assert_eq!(calendar_count(&app, teamc, &admin_s, t.rita, day).await, n);
    }
    let ov_body = form_body(&[
        ("start", &a_from.to_string()),
        ("end", &a_to.to_string()),
        ("employee_id", ""),
    ]);
    let ov: OverlapSummary = json(&app, AreaOverlaps::PATH, &ov_body, &raul_s).await;
    assert_eq!((ov.approved, ov.pending, ov.names.len()), (1, 0, 1));
    let q: QuotaAnswer = json(&app, AreaQuota::PATH, &ov_body, &raul_s).await;
    assert!(q.warning.is_some());
    let (st, body) = create_own(&app, &rita_s, a_from, a_to).await;
    let overlap_msg = format!(
        "Ya tenés una solicitud para esos días (del {}/{} al {}/{}).",
        a_from.day(),
        a_from.month(),
        a_to.day(),
        a_to.month()
    );
    assert_ne!(st, StatusCode::OK);
    assert!(body.contains(&overlap_msg), "{body}");

    // Annul B (P0, already started or past) as the admin.
    let (st, body) = annul_http(
        &app,
        Some(&admin_s),
        &b.to_string(),
        Some("Se cargó por error"),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    check(
        "B annulled",
        (14, 0, 14, 0, 0, 14),
        (14, 14, 28, 10, 0, 18),
        (14, 18, 32, 0, 0, 32),
    )
    .await;
    assert_eq!(calendar_count(&app, area, &raul_s, t.rita, b_from).await, 0);
    assert_eq!(
        calendar_count(&app, teamc, &lidia_s, t.rita, b_from).await,
        0
    );

    // Annul A (P0+1) as the managing leader.
    let (st, body) = annul_http(
        &app,
        Some(&lidia_s),
        &a.to_string(),
        Some("Cambio de planes"),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    check(
        "A annulled",
        (14, 0, 14, 0, 0, 14),
        (14, 14, 28, 0, 0, 28),
        (14, 28, 42, 0, 0, 42),
    )
    .await;
    assert_eq!(calendar_count(&app, area, &raul_s, t.rita, a_from).await, 0);
    assert_eq!(
        calendar_count(&app, teamc, &lidia_s, t.rita, a_from).await,
        0
    );
    assert_eq!(
        calendar_count(&app, teamc, &admin_s, t.rita, a_from).await,
        0
    );
    let ov: OverlapSummary = json(&app, AreaOverlaps::PATH, &ov_body, &raul_s).await;
    assert_eq!((ov.approved, ov.pending, ov.names.len()), (0, 0, 0));
    let q: QuotaAnswer = json(&app, AreaQuota::PATH, &ov_body, &raul_s).await;
    assert_eq!(q.warning, None);

    // The same days again: accepted, pending, and approvable.
    let (st, body) = create_own(&app, &rita_s, a_from, a_to).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let again: Uuid = leptos::serde_json::from_str(&body).unwrap();
    let (st, body) = decide_http(&app, &lidia_s, again, true, None).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    check(
        "again approved",
        (14, 0, 14, 0, 0, 14),
        (14, 14, 28, 10, 0, 18),
        (14, 18, 32, 0, 0, 32),
    )
    .await;

    // Consistency of every consumer for A (annulled by Lidia) and B (by Ada).
    let mine: Vec<LeaveRequestView> = json(&app, MyLeaveRequests::PATH, "", &rita_s).await;
    for id in [a, b] {
        let r = mine.iter().find(|r| r.id == id).unwrap();
        assert_eq!(r.status, "annulled");
        assert_eq!(r.rejection_reason, None);
    }
    let html = render_my_table(mine.clone());
    assert_eq!(html.matches(">Anulada</span>").count(), 2, "{html}");
    for s in [&lidia_s, &admin_s] {
        let rows: Vec<TeamRequest> = json(&app, TeamLeaveRequests::PATH, "", s).await;
        for id in [a, b] {
            let r = rows.iter().find(|r| r.request.id == id).unwrap();
            assert_eq!(r.request.status, "annulled");
            assert!(!r.can_annul && !r.can_decide && !r.can_cancel);
        }
        let r = rows.iter().find(|r| r.request.id == again).unwrap();
        assert!(r.can_annul, "approved again: annullable");
    }
    // Other statuses for the order: Raúl pending, rejected, cancelled.
    let lidia = auth(&pool, "lidia@nexo.test").await;
    row(&pool, t.raul, 20, "pending", None).await;
    let rj = row(&pool, t.raul, 21, "pending", None).await;
    let (st, body) = decide_http(&app, &lidia_s, rj, false, Some("No")).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    row(&pool, t.raul, 22, "cancelled", None).await;
    let _ = lidia;
    let csv: String = json(
        &app,
        TeamRequestsCsv::PATH,
        &form_body(&[("query[sort]", "estado")]),
        &lidia_s,
    )
    .await;
    let states: Vec<&str> = csv
        .lines()
        .skip(1)
        .map(|l| {
            ["Pendiente", "Aprobada", "Rechazada", "Cancelada", "Anulada"]
                .into_iter()
                .find(|s| l.contains(&format!(",{s},")))
                .unwrap()
        })
        .collect();
    let mut sorted = states.clone();
    let rank = |s: &str| {
        ["Pendiente", "Aprobada", "Rechazada", "Cancelada", "Anulada"]
            .iter()
            .position(|x| *x == s)
            .unwrap()
    };
    sorted.sort_by_key(|s| rank(s));
    assert_eq!(states, sorted);
    assert_eq!(states.last(), Some(&"Anulada"));
    let csv_desc: String = json(
        &app,
        TeamRequestsCsv::PATH,
        &form_body(&[("query[sort]", "estado"), ("query[descending]", "true")]),
        &lidia_s,
    )
    .await;
    assert!(
        csv_desc.lines().nth(1).unwrap().contains(",Anulada,"),
        "{csv_desc}"
    );
    let annulled_csv: String = json(
        &app,
        TeamRequestsCsv::PATH,
        &form_body(&[("query[status]", "annulled")]),
        &lidia_s,
    )
    .await;
    let lines: Vec<&str> = annulled_csv.lines().skip(1).collect();
    assert_eq!(lines.len(), 2);
    // An annulled row carries who annulled it, when and why (S5) in the
    // CSV's last three columns.
    assert!(lines
        .iter()
        .all(|l| l.contains(",Anulada,") && l.contains(",No,") && l.rsplit(',').count() >= 4));

    // Detail cards, for the requester, her leader and the admin.
    let zone_date = |at: DateTime<Utc>, hours: i64| (at + Duration::hours(hours)).date_naive();
    for (id, by, reason) in [
        (a, "Lidia Prueba", "Cambio de planes"),
        (b, "Ada Prueba", "Se cargó por error"),
    ] {
        let at: DateTime<Utc> =
            sqlx::query_scalar("SELECT annulled_at FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        for s in [&rita_s, &lidia_s, &admin_s] {
            let d: RequestDetail = json(
                &app,
                LeaveRequestDetail::PATH,
                &form_body(&[("id", &id.to_string())]),
                s,
            )
            .await;
            assert_eq!(d.status, "annulled");
            assert_eq!(d.responder, "Lidia Prueba", "approved by Lidia");
            let an = d.resolution.annulment.clone().unwrap();
            assert_eq!((an.by.as_str(), an.reason.as_str()), (by, reason));
            // Buenos Aires: UTC-3 all year.
            assert_eq!(an.on, zone_date(at, -3));
            assert!(!d.resolution.can_annul && !d.can_decide && !d.can_cancel);
            let html = render_drawer(d);
            assert!(html.contains(">Aprobada por</dt>"), "{html}");
            assert!(html.contains(">Anulada por</dt>"), "{html}");
            assert!(
                html.contains(&format!(">{}</p>", zone_date(at, -3).format("%d/%m/%Y"))),
                "{html}"
            );
            assert!(html.contains(reason), "{html}");
            assert!(html.contains(">Anulada</span>"), "{html}");
        }
    }
    // Pages.
    let (st, html) = page(&app, "/panel/vacaciones", &rita_s).await;
    assert_eq!(st, StatusCode::OK);
    assert!(html.contains("Anulada"), "{html}");
    let (st, html) = page(&app, "/panel/aprobaciones", &lidia_s).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        html.contains("Anulada") && html.contains("Anuladas"),
        "{html}"
    );

    // The day in the company's zone, at both ends of the clock.
    for (zone, hours) in [("Pacific/Kiritimati", 14), ("Pacific/Pago_Pago", -11)] {
        sqlx::query("UPDATE organizations SET time_zone = $2 WHERE id = $1")
            .bind(DEMO_ORG_ID)
            .bind(zone)
            .execute(&pool)
            .await
            .unwrap();
        let at: DateTime<Utc> =
            sqlx::query_scalar("SELECT annulled_at FROM leave_requests WHERE id = $1")
                .bind(a)
                .fetch_one(&pool)
                .await
                .unwrap();
        let d: RequestDetail = json(
            &app,
            LeaveRequestDetail::PATH,
            &form_body(&[("id", &a.to_string())]),
            &rita_s,
        )
        .await;
        assert_eq!(
            d.resolution.annulment.unwrap().on,
            zone_date(at, hours),
            "{zone}"
        );
    }
}

/// Annulling a request whose days a later period's approval relied on
/// (through the carry), and the reverse.
#[sqlx::test(migrations = "./migrations")]
async fn v_s5_annul_and_later_periods(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let lidia_s = login(&app, "lidia@nexo.test").await;
    let rita_s = login(&app, "rita@nexo.test").await;
    let admin_s = login(&app, "admin@nexo.test").await;
    let today = crate::leaves::clock_tests::demo_today();
    let p0 = policy().current_period(today);
    let x_from = policy().period_bounds(p0).0;
    let x_to = x_from + Days::new(3); // 4 days in P0
    let y_from = policy().period_bounds(p0 + 1).0;
    let y_to = y_from + Days::new(23); // 24 days in P0+1

    let x = create_for(&app, &admin_s, t.rita, x_from, x_to).await;
    let (st, body) = decide_http(&app, &lidia_s, x, true, None).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (st, body) = create_own(&app, &rita_s, y_from, y_to).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let y: Uuid = leptos::serde_json::from_str(&body).unwrap();
    let (st, body) = decide_http(&app, &lidia_s, y, true, None).await;
    assert_eq!(st, StatusCode::OK, "Y fits exactly 14 + 10 carried: {body}");
    let cards = || {
        let app = app.clone();
        let rita_s = rita_s.clone();
        async move {
            (
                period_card(&app, &rita_s, "", p0).await,
                period_card(&app, &rita_s, "", p0 + 1).await,
                period_card(&app, &rita_s, "", p0 + 2).await,
            )
        }
    };
    let before = cards().await;
    assert_eq!(
        before,
        (
            (14, 0, 14, 4, 0, 10),
            (14, 10, 24, 24, 0, 0),
            (14, 0, 14, 0, 0, 14)
        )
    );
    // Annul X (Y relied on its unused days? no: X *consumed* P0 days, so
    // annulling it only raises the carry into P0+1).
    let (st, body) = annul_http(&app, Some(&lidia_s), &x.to_string(), Some("X")).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let after = cards().await;
    assert_eq!(
        after,
        (
            (14, 0, 14, 0, 0, 14),
            (14, 14, 28, 24, 0, 4),
            (14, 4, 18, 0, 0, 18)
        )
    );

    // The reverse dependency: with Y approved using the full carry, a new
    // P0 request overdraws P0+1 and is refused; annulling Y lets it in.
    let z = create_for(&app, &admin_s, t.rita, x_from, x_to + Days::new(1)).await; // 5 days
    let (st, _) = decide_http(&app, &lidia_s, z, true, None).await;
    assert_ne!(st, StatusCode::OK, "would overdraw P0+1 (24 > 14 + 9)");
    let (st, body) = annul_http(&app, Some(&lidia_s), &y.to_string(), Some("Y")).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (st, body) = decide_http(&app, &lidia_s, z, true, None).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let end = cards().await;
    assert_eq!(
        end,
        (
            (14, 0, 14, 5, 0, 9),
            (14, 9, 23, 0, 0, 23),
            (14, 23, 37, 0, 0, 37)
        )
    );
}

// ---------------------------------------------------------------------------
// Migration 0022
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = false)]
async fn v_m0022_on_a_populated_0021(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for m in migrator.iter().filter(|m| m.version <= 21) {
        sqlx::raw_sql(&m.sql).execute(&pool).await.unwrap();
    }
    let ada = "00000000-0000-0000-0000-0000000000a1";
    let ana = "00000000-0000-0000-0000-0000000000e1";
    sqlx::raw_sql(&format!(
        "INSERT INTO users (id, tenant_id, email, password_hash, role) VALUES ('{ada}', '{DEMO_ORG_ID}', 'v@x.dev', 'x', 'admin'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
           VALUES ('{ana}', '{DEMO_ORG_ID}', 'Ana', 'R', 'ana@x.dev', 'A', '2015-01-01');"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let ins = |days: (&str, &str), status: &str, cols: &str, vals: &str| {
        let pool = pool.clone();
        let sql = format!(
            "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date, status, reason{cols}) \
             SELECT tenant_id, '{ana}', id, '{}', '{}', '{status}', 'c'{vals} FROM leave_types \
             WHERE tenant_id = '{DEMO_ORG_ID}' AND code = 'vacaciones'",
            days.0, days.1
        );
        async move { sqlx::raw_sql(&sql).execute(&pool).await.map(|_| ()) }
    };
    ins(
        ("2030-01-01", "2030-01-05"),
        "approved",
        ", approver_id, decided_at, created_by",
        &format!(", '{ada}', now(), '{ada}'"),
    )
    .await
    .unwrap();
    ins(("2030-02-01", "2030-02-01"), "pending", "", "")
        .await
        .unwrap();
    ins(
        ("2030-01-02", "2030-01-02"),
        "rejected",
        ", approver_id, decided_at",
        &format!(", '{ada}', now()"),
    )
    .await
    .unwrap();
    ins(
        ("2030-01-03", "2030-01-03"),
        "cancelled",
        ", cancelled_by, cancelled_at",
        &format!(", '{ada}', now()"),
    )
    .await
    .unwrap();
    ins(
        ("2030-03-01", "2030-03-02"),
        "approved",
        ", exception_reason, exception_by, exception_at",
        &format!(", 'exc', '{ada}', now()"),
    )
    .await
    .unwrap();
    let dump = |minus: &'static str| {
        let pool = pool.clone();
        async move {
            let v: Vec<String> = sqlx::query_scalar(&format!(
                "SELECT (to_jsonb(lr){minus})::text FROM leave_requests lr ORDER BY start_date, status"
            ))
            .fetch_all(&pool)
            .await
            .unwrap();
            v
        }
    };
    let before = dump("").await;
    assert_eq!(before.len(), 5);
    let m22 = migrator.iter().find(|m| m.version == 22).unwrap();
    sqlx::raw_sql(&m22.sql).execute(&pool).await.unwrap();
    let after =
        dump(" - 'rejection_reason' - 'annulled_by' - 'annulled_at' - 'annulment_reason'").await;
    assert_eq!(after, before);
    let nulls: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_requests WHERE rejection_reason IS NULL AND annulled_by IS NULL \
         AND annulled_at IS NULL AND annulment_reason IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(nulls, 5);

    // CHECKs.
    let trio = format!(", '{ada}', now(), 'r'");
    let ok = |r: Result<(), sqlx::Error>| r.is_ok();
    let partials: [(&str, String); 6] = [
        (", annulled_by", format!(", '{ada}'")),
        (", annulled_at", ", now()".into()),
        (", annulment_reason", ", 'r'".into()),
        (", annulled_by, annulled_at", format!(", '{ada}', now()")),
        (", annulled_by, annulment_reason", format!(", '{ada}', 'r'")),
        (", annulled_at, annulment_reason", ", now(), 'r'".into()),
    ];
    for (i, (cols, vals)) in partials.iter().enumerate() {
        let d = format!("2031-01-{:02}", i + 1);
        let r = ok(ins((d.as_str(), d.as_str()), "annulled", cols, vals).await);
        assert!(!r, "partial {cols}");
    }
    let full = ok(ins(
        ("2031-02-01", "2031-02-01"),
        "annulled",
        ", annulled_by, annulled_at, annulment_reason",
        &trio,
    )
    .await);
    assert!(full);
    for (label, reason, expect) in [
        ("empty", String::new(), false),
        ("301", "x".repeat(301), false),
        ("300", "x".repeat(300), true),
        ("300ñ", "ñ".repeat(300), true),
        ("301ñ", "ñ".repeat(301), false),
    ] {
        let d = if expect { "2031-03-01" } else { "2031-03-02" };
        let _ = sqlx::query("DELETE FROM leave_requests WHERE start_date = '2031-03-01'")
            .execute(&pool)
            .await;
        let r = ok(ins(
            (d, d),
            "annulled",
            ", annulled_by, annulled_at, annulment_reason",
            &format!(", '{ada}', now(), '{reason}'"),
        )
        .await);
        assert_eq!(r, expect, "annulment {label}");
        let r2 = ok(ins(
            ("2031-04-01", "2031-04-01"),
            "rejected",
            ", rejection_reason",
            &format!(", '{reason}'"),
        )
        .await);
        assert_eq!(r2, expect, "rejection {label}");
        let _ = sqlx::query("DELETE FROM leave_requests WHERE start_date = '2031-04-01'")
            .execute(&pool)
            .await;
    }
    for status in ["anulada", "ANNULLED", "annuled", ""] {
        assert!(
            !ok(ins(("2031-05-01", "2031-05-01"), status, "", "").await),
            "{status}"
        );
    }
    // 0022 alone does not tie the trail to the status (migration 0024
    // does, with CHECKs added NOT VALID): at 0022 these are all accepted.
    assert!(ok(
        ins(("2031-06-01", "2031-06-01"), "annulled", "", "").await
    ));
    assert!(ok(ins(
        ("2031-06-02", "2031-06-02"),
        "approved",
        ", annulled_by, annulled_at, annulment_reason",
        &trio
    )
    .await));
    assert!(ok(ins(
        ("2031-06-03", "2031-06-03"),
        "approved",
        ", rejection_reason",
        ", 'r'"
    )
    .await));
    assert!(ok(ins(
        ("2031-06-04", "2031-06-04"),
        "rejected",
        ", rejection_reason",
        ", '   '"
    )
    .await));
    // An annulled row does not block the same days (exclusion constraint).
    let reuse = ok(ins(("2031-02-01", "2031-02-01"), "pending", "", "").await);
    assert!(reuse);
}

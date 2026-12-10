//! S5 of `odd/tasks/vacaciones-cierre.md`, who may annul: an admin of the
//! company or the leader who manages the person, never the person, only
//! an approved request, always with a reason; every refusal leaves the row
//! as it was, and two annulments at once land once.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::{auth, pending, team};
use super::tests::{app, form_body, insert_request, login, org_b, post, type_id};
use crate::auth::{AuthUser, Role};
use crate::leaves::annul::ssr::{annul, NOT_APPROVED, OWN_REQUEST};
use crate::leaves::annul::AnnulLeave;
use crate::leaves::reasons::{ANNULMENT_REQUIRED, REASON_TOO_LONG};
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";
const NOT_FOUND: &str = "La solicitud no existe.";

pub(super) async fn snapshot(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(lr)::text FROM leave_requests lr WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn text(result: Result<(), leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(()) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

/// `employee`'s request on the first of `month` with `status`, decided by
/// `approver` when approved or rejected.
pub(super) async fn request(
    pool: &sqlx::PgPool,
    employee: Uuid,
    month: u32,
    status: &str,
    approver: Option<Uuid>,
) -> Uuid {
    let id = pending(pool, employee, (month, month)).await;
    sqlx::query(
        "UPDATE leave_requests SET status = $2, approver_id = $3, \
             decided_at = CASE WHEN $3::uuid IS NULL THEN NULL ELSE now() END \
         WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(approver)
    .execute(pool)
    .await
    .unwrap();
    id
}

/// An admin of another company.
async fn foreign_admin(pool: &sqlx::PgPool) -> AuthUser {
    let (tenant, _, _) = org_b(pool).await;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'admin@orgb.test', 'x', 'admin') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    AuthUser {
        id,
        tenant_id: tenant,
        email: "admin@orgb.test".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_or_the_managing_leader_annuls(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let rita_req = request(&pool, t.rita, 2, "approved", Some(lidia.id)).await;
    let lidia_req = request(&pool, t.lidia, 3, "approved", Some(admin.id)).await;
    let admin_req = request(&pool, t.admin, 4, "approved", Some(admin.id)).await;
    let foreign = foreign_admin(&pool).await;

    let refusals = [
        ("otto@nexo.test", rita_req, DENIED),
        ("raul@nexo.test", rita_req, DENIED),
        ("rita@nexo.test", rita_req, OWN_REQUEST),
        ("lidia@nexo.test", lidia_req, OWN_REQUEST),
        ("admin@nexo.test", admin_req, OWN_REQUEST),
    ];
    for (email, id, expected) in refusals {
        let before = snapshot(&pool, id).await;
        let caller = auth(&pool, email).await;
        assert_eq!(
            text(annul(&pool, &caller, &id.to_string(), Some("Motivo")).await),
            expected,
            "{email}"
        );
        assert_eq!(snapshot(&pool, id).await, before, "{email}");
    }
    let before = snapshot(&pool, rita_req).await;
    for raw in [rita_req.to_string(), Uuid::new_v4().to_string(), "x".into()] {
        assert_eq!(
            text(annul(&pool, &foreign, &raw, Some("Motivo")).await),
            NOT_FOUND
        );
    }

    // Over HTTP: a collaborator gets the role guard's refusal, nobody
    // signed in gets nothing done.
    let app = app(pool.clone());
    let body = form_body(&[("id", &rita_req.to_string()), ("reason", "Motivo")]);
    let raul = login(&app, "raul@nexo.test").await;
    let (status, _, answer) = post(&app, AnnulLeave::PATH, &body, Some(&raul)).await;
    assert_ne!(status, StatusCode::OK);
    assert!(answer.contains(DENIED), "{answer}");
    let (status, _, _) = post(&app, AnnulLeave::PATH, &body, None).await;
    assert_ne!(status, StatusCode::OK);
    assert_eq!(snapshot(&pool, rita_req).await, before);

    // The leader who manages the person, over HTTP; an admin directly.
    let session = login(&app, "lidia@nexo.test").await;
    let (status, _, answer) = post(&app, AnnulLeave::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let rita_too = request(&pool, t.rita, 5, "approved", Some(lidia.id)).await;
    annul(&pool, &admin, &rita_too.to_string(), Some("Motivo"))
        .await
        .unwrap();
    // Lidia's own request, annulled by the admin who leads her.
    annul(&pool, &admin, &lidia_req.to_string(), Some("Motivo"))
        .await
        .unwrap();
    for id in [rita_req, rita_too, lidia_req] {
        assert_eq!(super::gestion_tests::status_of(&pool, id).await, "annulled");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_approved_request_with_a_reason_is_annulled(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let otto = auth(&pool, "otto@nexo.test").await;
    let mut others = Vec::new();
    for (month, status) in [(2, "pending"), (3, "rejected"), (4, "cancelled")] {
        let approver = (status == "rejected").then_some(lidia.id);
        others.push(request(&pool, t.rita, month, status, approver).await);
    }
    let annulled = request(&pool, t.rita, 5, "approved", Some(lidia.id)).await;
    annul(&pool, &lidia, &annulled.to_string(), Some("Primera"))
        .await
        .unwrap();
    others.push(annulled);
    for id in &others {
        let before = snapshot(&pool, *id).await;
        let raw = id.to_string();
        assert_eq!(
            text(annul(&pool, &lidia, &raw, Some("Otra")).await),
            NOT_APPROVED
        );
        // A caller without authority never learns the status.
        assert_eq!(text(annul(&pool, &otto, &raw, Some("Otra")).await), DENIED);
        assert_eq!(snapshot(&pool, *id).await, before);
    }

    let approved = request(&pool, t.rita, 6, "approved", Some(lidia.id)).await;
    let before = snapshot(&pool, approved).await;
    let over = "ñ".repeat(301);
    for (reason, expected) in [
        (None, ANNULMENT_REQUIRED),
        (Some("  "), ANNULMENT_REQUIRED),
        (Some(over.as_str()), REASON_TOO_LONG),
    ] {
        let raw = approved.to_string();
        assert_eq!(text(annul(&pool, &lidia, &raw, reason).await), expected);
    }
    assert_eq!(snapshot(&pool, approved).await, before);
}

type Trail = (
    String,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<Uuid>,
    bool,
    Option<String>,
);

async fn trail(pool: &sqlx::PgPool, id: Uuid) -> Trail {
    sqlx::query_as(
        "SELECT status, approver_id, decided_at, annulled_by, annulled_at IS NOT NULL, \
                annulment_reason \
         FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_trail_keeps_who_approved_and_two_annulments_land_once(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let id = request(&pool, t.rita, 2, "approved", Some(lidia.id)).await;
    let (_, approver, decided, ..) = trail(&pool, id).await;
    let raw = id.to_string();

    let (a, b) = crate::leaves::tests::race_behind_row_locks(
        &pool,
        "leave_requests",
        &[id],
        annul(&pool, &lidia, &raw, Some("  De la líder  ")),
        annul(&pool, &admin, &raw, Some("De RR.HH.")),
    )
    .await;
    let mut outcomes = vec![text(a), text(b)];
    outcomes.sort();
    assert_eq!(
        outcomes,
        ["Solo se puede anular una solicitud aprobada.", "ok"]
    );

    let (status, approver_after, decided_after, by, at, reason) = trail(&pool, id).await;
    assert_eq!(status, "annulled");
    assert_eq!((approver_after, decided_after), (approver, decided));
    assert!(at);
    let expected = if by == Some(lidia.id) {
        "De la líder"
    } else {
        assert_eq!(by, Some(admin.id));
        "De RR.HH."
    };
    assert_eq!(reason.as_deref(), Some(expected));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_inactive_persons_request_is_not_annulled(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let day = super::tests::day(1, 2);
    let id = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.raul,
        vacation,
        (day, day),
        "approved",
        None,
    )
    .await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.raul)
        .execute(&pool)
        .await
        .unwrap();
    let before = snapshot(&pool, id).await;
    assert_eq!(
        text(annul(&pool, &lidia, &id.to_string(), Some("Motivo")).await),
        crate::leaves::annul::ssr::INACTIVE_REQUESTER
    );
    assert_eq!(snapshot(&pool, id).await, before);
    let rows = super::team::ssr::requests(&pool, &lidia).await.unwrap();
    let row = rows.iter().find(|r| r.request.id == id).unwrap();
    assert!(!row.can_annul);
}

/// The CSV says who annulled it, the day in the company's zone and why
/// (S5), in their own columns after the rejection's reason.
#[sqlx::test(migrations = "./migrations")]
async fn the_csv_carries_who_annulled_it_when_and_why(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let id = request(&pool, t.rita, 2, "approved", None).await;
    annul(&pool, &lidia, &id.to_string(), Some("Error de carga"))
        .await
        .unwrap();

    let rows = super::team::ssr::requests(&pool, &lidia).await.unwrap();
    let row = rows.iter().find(|row| row.request.id == id).unwrap();
    let annulment = row.annulment.as_ref().expect("the annulment's trail");
    let today = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    assert_eq!(
        (
            annulment.by.as_str(),
            annulment.on,
            annulment.reason.as_str()
        ),
        ("Lidia Prueba", today, "Error de carga")
    );
    // A request that was not annulled carries none.
    assert!(rows
        .iter()
        .filter(|row| row.request.id != id)
        .all(|row| row.annulment.is_none()));

    let csv = super::team::csv(&super::team::visible(
        &rows,
        &super::team::RequestQuery::default(),
    ));
    let line = csv
        .lines()
        .find(|line| line.contains(",Anulada,"))
        .expect("the annulled row");
    assert!(
        line.ends_with(&format!(",No,,Lidia Prueba,{today},Error de carga")),
        "{line}"
    );
}

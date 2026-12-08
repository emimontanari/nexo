//! The trail of a cancellation (S8 of `odd/tasks/vacaciones-periodo-lct.md`):
//! who cancelled a request and when live in their own columns, the
//! approval stays as it was, and the detail drawer shows both.

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use super::cancellation::Cancellation;
use super::detail::ssr as detail_db;
use super::detail_tests::{cards, drawer, sample};
use super::gestion_tests::{auth, org_b_request, pending, team};
use super::tests::{insert_request, region, type_id};
use crate::employees::ssr as legajo;
use crate::tenant::DEMO_ORG_ID;

type Moment = Option<DateTime<Utc>>;

/// `(status, approver_id, decided_at, cancelled_by, cancelled_at)`.
async fn trail(
    pool: &sqlx::PgPool,
    id: Uuid,
) -> (String, Option<Uuid>, Moment, Option<Uuid>, Moment) {
    sqlx::query_as(
        "SELECT status, approver_id, decided_at, cancelled_by, cancelled_at \
         FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The stored row as JSON text, to prove it is untouched.
async fn snapshot(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(lr)::text FROM leave_requests lr WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The day `id` was cancelled, by the database clock.
async fn cancelled_on(pool: &sqlx::PgPool, id: Uuid) -> NaiveDate {
    sqlx::query_scalar("SELECT cancelled_at::date FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn an_own_cancel_is_stored_apart_from_any_approval(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let (_, foreign) = org_b_request(&pool).await;
    let foreign_before = snapshot(&pool, foreign).await;
    let rita = auth(&pool, "rita@nexo.test").await;
    let id = pending(&pool, t.rita, (3, 3)).await;

    crate::leaves::ssr::cancel(&pool, &rita, &id.to_string())
        .await
        .unwrap();
    let (status, approver, decided, by, at) = trail(&pool, id).await;
    assert_eq!(
        (status.as_str(), approver, decided),
        ("cancelled", None, None)
    );
    assert_eq!(by, Some(rita.id));
    assert!(at.is_some());

    // Her detail: cancelled by herself, the leader still the responder.
    let detail = detail_db::detail(&pool, &rita, &id.to_string())
        .await
        .unwrap();
    assert_eq!(detail.responder, "Lidia Prueba");
    assert_eq!(
        detail.cancellation,
        Some(Cancellation {
            by: "Rita Prueba".into(),
            on: cancelled_on(&pool, id).await,
            by_offboarding: false,
            was_approved: false,
        })
    );
    assert_eq!(snapshot(&pool, foreign).await, foreign_before);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_offboarding_keeps_who_approved_and_stores_who_cancelled(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let (_, foreign) = org_b_request(&pool).await;
    let foreign_before = snapshot(&pool, foreign).await;
    let (admin, lidia) = (
        auth(&pool, "admin@nexo.test").await,
        auth(&pool, "lidia@nexo.test").await,
    );
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let day = |m, d| NaiveDate::from_ymd_opt(2099, m, d).unwrap();
    let approved = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (day(1, 5), day(1, 9)),
        "approved",
        None,
    )
    .await;
    sqlx::query(
        "UPDATE leave_requests SET approver_id = $2, decided_at = '2026-11-02 10:00:00+00' \
         WHERE id = $1",
    )
    .bind(approved)
    .bind(lidia.id)
    .execute(&pool)
    .await
    .unwrap();
    let waiting = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (day(2, 2), day(2, 2)),
        "pending",
        None,
    )
    .await;
    let decided_before = trail(&pool, approved).await.2;

    let today = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    assert_eq!(
        legajo::deactivate(&pool, &admin, t.rita, today)
            .await
            .unwrap(),
        2
    );

    let (status, approver, decided, by, at) = trail(&pool, approved).await;
    assert_eq!(status, "cancelled");
    assert_eq!((approver, decided), (Some(lidia.id), decided_before));
    assert_eq!(by, Some(admin.id));
    assert!(at.is_some());
    let (_, approver, decided, by, _) = trail(&pool, waiting).await;
    assert_eq!((approver, decided, by), (None, None, Some(admin.id)));
    assert_eq!(snapshot(&pool, foreign).await, foreign_before);

    // The admin's detail: approved by Lidia, cancelled by the admin.
    let detail = detail_db::detail(&pool, &admin, &approved.to_string())
        .await
        .unwrap();
    assert_eq!(detail.responder, "Lidia Prueba");
    assert_eq!(
        detail.cancellation,
        Some(Cancellation {
            by: "Ada Prueba".into(),
            on: cancelled_on(&pool, approved).await,
            by_offboarding: true,
            was_approved: true,
        })
    );
    let pending_one = detail_db::detail(&pool, &admin, &waiting.to_string())
        .await
        .unwrap();
    assert!(!pending_one.cancellation.unwrap().was_approved);
}

#[test]
fn the_drawer_shows_who_approved_and_who_cancelled() {
    let on = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    let offboarded = super::detail::RequestDetail {
        status: "cancelled".into(),
        can_decide: false,
        cancellation: Some(Cancellation {
            by: "Ada Prueba".into(),
            on,
            by_offboarding: true,
            was_approved: true,
        }),
        ..sample(true)
    };
    let html = drawer(Ok(offboarded), None);
    assert_eq!(
        cards(&html)[..5],
        [
            "solicitado-por",
            "tipo",
            "estado",
            "responsable",
            "cancelada"
        ]
    );
    let approved_by = region(&html, r#"data-detalle="responsable""#);
    assert!(approved_by.contains(">Aprobada por</dt>"), "{approved_by}");
    assert!(approved_by.contains(">Lidia Prueba</p>"), "{approved_by}");
    let cancelled = region(&html, r#"data-detalle="cancelada""#);
    assert!(cancelled.contains(">Cancelada por</dt>"), "{cancelled}");
    assert!(cancelled.contains(">Ada Prueba</p>"), "{cancelled}");
    assert!(cancelled.contains("07/12/2026"), "{cancelled}");
    assert!(cancelled.contains("por baja del legajo"), "{cancelled}");

    // Cancelled by the person while pending: no approver, no "baja".
    let own = super::detail::RequestDetail {
        status: "cancelled".into(),
        can_cancel: false,
        cancellation: Some(Cancellation {
            by: "Rita Prueba".into(),
            on,
            by_offboarding: false,
            was_approved: false,
        }),
        ..sample(false)
    };
    let html = drawer(Ok(own), None);
    let responder = region(&html, r#"data-detalle="responsable""#);
    assert!(
        responder.contains(">Responsable de respuesta</dt>"),
        "{responder}"
    );
    let cancelled = region(&html, r#"data-detalle="cancelada""#);
    assert!(cancelled.contains(">Rita Prueba</p>"), "{cancelled}");
    assert!(!cancelled.contains("por baja del legajo"), "{cancelled}");
    // Not cancelled: no such card.
    assert!(!cards(&drawer(Ok(sample(true)), None)).contains(&"cancelada"));
}

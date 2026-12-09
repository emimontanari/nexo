//! S4 of `odd/tasks/vacaciones-cierre.md`: a rejection needs a reason
//! (single and bulk, one reason for the whole batch), stored with the
//! decision and shown to the requester, their leader and admins (detail,
//! lists, CSV); an approval needs none.

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::{auth, pending, team};
use super::team::{ssr as team_db, BulkDecideLeaves, BulkOutcome, RequestQuery};
use super::tests::{app, form_body, insert_request, login, pday, post, type_id};
use crate::leaves::reasons::{REASON_TOO_LONG, REJECTION_REQUIRED};
use crate::leaves::ssr as leaves;
use crate::leaves::DecideLeave;
use crate::tenant::DEMO_ORG_ID;

/// The stored row as JSON text, to prove it is untouched.
async fn snapshot(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(lr)::text FROM leave_requests lr WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// `(status, approver set, rejection_reason)`.
async fn decision(pool: &sqlx::PgPool, id: Uuid) -> (String, bool, Option<String>) {
    sqlx::query_as(
        "SELECT status, approver_id IS NOT NULL, rejection_reason FROM leave_requests \
         WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The error of every row of a bulk decision.
fn row_errors(result: Result<BulkOutcome, leptos::prelude::ServerFnError>) -> Vec<String> {
    let rows = result.unwrap().rows;
    rows.into_iter()
        .map(|row| row.error.unwrap_or_default())
        .collect()
}

fn text<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_rejection_without_a_valid_reason_writes_nothing(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let (rita, raul) = (
        pending(&pool, t.rita, (2, 2)).await,
        pending(&pool, t.raul, (3, 3)).await,
    );
    let before = (snapshot(&pool, rita).await, snapshot(&pool, raul).await);
    let over = "ñ".repeat(301);
    let ids = [rita.to_string(), raul.to_string()];
    for (reason, expected) in [
        (None, REJECTION_REQUIRED),
        (Some(""), REJECTION_REQUIRED),
        (Some(" \n "), REJECTION_REQUIRED),
        (Some(over.as_str()), REASON_TOO_LONG),
    ] {
        let single = leaves::decide_with(&pool, &lidia, rita, false, reason).await;
        assert_eq!(text(single), expected, "{reason:?}");
        // In bulk, every row it would reject is refused with it.
        let bulk = team_db::bulk_decide_with(&pool, &lidia, &ids, false, reason).await;
        assert_eq!(row_errors(bulk), [expected, expected], "{reason:?}");
    }
    // Without a reason, the old entry points only ever approve.
    assert_eq!(
        text(leaves::decide(&pool, &lidia, rita, false).await),
        REJECTION_REQUIRED
    );
    assert_eq!(
        row_errors(team_db::bulk_decide(&pool, &lidia, &ids, false).await),
        [REJECTION_REQUIRED, REJECTION_REQUIRED]
    );

    // Over HTTP, with and without the field.
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;
    let id = rita.to_string();
    for body in [
        form_body(&[("id", &id), ("approve", "false")]),
        form_body(&[("id", &id), ("approve", "false"), ("reason", "   ")]),
    ] {
        let (status, _, answer) = post(&app, DecideLeave::PATH, &body, Some(&session)).await;
        assert_ne!(status, StatusCode::OK, "{answer}");
        assert!(answer.contains(REJECTION_REQUIRED), "{answer}");
    }
    let body = form_body(&[("ids[0]", &id), ("approve", "false"), ("reason", &over)]);
    let (status, _, answer) = post(&app, BulkDecideLeaves::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let outcome: BulkOutcome = leptos::serde_json::from_str(&answer).unwrap();
    assert_eq!(
        outcome.summary(),
        format!("0 rechazadas · 1 sin rechazar: {REASON_TOO_LONG}")
    );

    assert_eq!(
        (snapshot(&pool, rita).await, snapshot(&pool, raul).await),
        before
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_rejection_stores_its_trimmed_reason_and_an_approval_none(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    // Days of the period in force: approving them fits its balance.
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let mut ids = Vec::new();
    for (person, month) in [(t.rita, 2), (t.rita, 3), (t.raul, 4)] {
        let day = (pday(month, 1), pday(month, 1));
        ids.push(insert_request(&pool, DEMO_ORG_ID, person, vacation, day, "pending", None).await);
    }
    let (rejected, approved, with_reason) = (ids[0], ids[1], ids[2]);

    let fits = "ñ".repeat(300);
    leaves::decide_with(
        &pool,
        &lidia,
        rejected,
        false,
        Some(&format!("  {fits} \n")),
    )
    .await
    .unwrap();
    assert_eq!(
        decision(&pool, rejected).await,
        ("rejected".into(), true, Some(fits))
    );
    // Approving needs no reason, and one sent along is not stored.
    leaves::decide(&pool, &lidia, approved, true).await.unwrap();
    leaves::decide_with(&pool, &lidia, with_reason, true, Some("Igual"))
        .await
        .unwrap();
    for id in [approved, with_reason] {
        assert_eq!(decision(&pool, id).await, ("approved".into(), true, None));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_bulk_rejection_gives_every_row_the_same_reason(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let (rita, raul, olga) = (
        pending(&pool, t.rita, (2, 2)).await,
        pending(&pool, t.raul, (3, 3)).await,
        pending(&pool, t.olga, (4, 4)).await,
    );
    let olga_before = snapshot(&pool, olga).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;
    let body = form_body(&[
        ("ids[0]", &rita.to_string()),
        ("ids[1]", &raul.to_string()),
        ("ids[2]", &olga.to_string()),
        ("approve", "false"),
        ("reason", " Cierre de inventario "),
    ]);
    let (status, _, answer) = post(&app, BulkDecideLeaves::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let outcome: BulkOutcome = leptos::serde_json::from_str(&answer).unwrap();
    assert_eq!(
        outcome.summary(),
        "2 rechazadas · 1 sin rechazar: No tenés permisos para esta acción."
    );
    for id in [rita, raul] {
        assert_eq!(
            decision(&pool, id).await,
            ("rejected".into(), true, Some("Cierre de inventario".into()))
        );
    }
    assert_eq!(
        snapshot(&pool, olga).await,
        olga_before,
        "not hers to decide"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_reason_reaches_the_requester_the_leader_and_admins(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let id = pending(&pool, t.rita, (2, 2)).await;
    leaves::decide_with(&pool, &lidia, id, false, Some("Falta cobertura"))
        .await
        .unwrap();
    let reason = Some("Falta cobertura".to_owned());

    for email in ["rita@nexo.test", "lidia@nexo.test", "admin@nexo.test"] {
        let viewer = auth(&pool, email).await;
        let detail = super::detail::ssr::detail(&pool, &viewer, &id.to_string())
            .await
            .unwrap();
        assert_eq!(detail.resolution.rejection_reason, reason, "{email}");
        assert_eq!(detail.resolution.annulment, None);
        assert!(!detail.resolution.can_annul, "{email}");
    }
    // Her own list, and Gestión's.
    let own = leaves::list_own(&pool, DEMO_ORG_ID, t.rita).await.unwrap();
    assert_eq!(own[0].rejection_reason, reason);
    for email in ["lidia@nexo.test", "admin@nexo.test"] {
        let rows = team_db::requests(&pool, &auth(&pool, email).await)
            .await
            .unwrap();
        let row = rows.iter().find(|r| r.request.id == id).unwrap();
        assert_eq!(row.request.rejection_reason, reason, "{email}");
    }

    // The CSV: the reason in its own last column.
    let rows = team_db::requests(&pool, &lidia).await.unwrap();
    let csv = super::team::csv(&super::team::visible(&rows, &RequestQuery::default()));
    let mut lines = csv.lines();
    assert!(
        lines.next().unwrap().ends_with(
            ",Comentario,Excepción,Motivo del rechazo,Anulada por,Anulada el,\
                       Motivo de la anulación"
        ),
        "{csv}"
    );
    let line = lines.next().unwrap();
    assert!(line.contains(",Rechazada,"), "{line}");
    assert!(line.ends_with(",No,Falta cobertura,,,"), "{line}");
}

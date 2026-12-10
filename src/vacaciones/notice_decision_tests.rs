//! S7 of `odd/tasks/vacaciones-cierre.md`, who is told when a request is
//! decided or annulled: the person, once per request (in bulk too), with
//! the reason of a rejection or an annulment; never the one who decided,
//! and nobody when the decision does not land (rolled back or refused).
//! A cancellation goes to whoever decides; a deactivation tells nobody.

use axum::http::StatusCode;
use chrono::Days;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::pending;
use super::notice_tests::{company, fday, input, own, range, send, taken, who, Sent};
use super::team::BulkDecideLeaves;
use super::tests::{app, insert_request, login, pday, type_id};
use crate::leaves::annul::AnnulLeave;
use crate::leaves::{CancelLeaveRequest, CreateLeaveRequest, DecideLeave};
use crate::tenant::DEMO_ORG_ID;

/// Decides `id` over HTTP as `session`; the status and the answer.
async fn decide(
    app: &axum::Router,
    session: &str,
    id: Uuid,
    approve: bool,
    reason: Option<&str>,
) -> (StatusCode, String) {
    let mut pairs = vec![("id", id.to_string()), ("approve", approve.to_string())];
    if let Some(reason) = reason {
        pairs.push(("reason", reason.to_owned()));
    }
    send(app, DecideLeave::PATH, &pairs, session).await
}

/// A vacation request of `employee` on `from..=to` with `status`.
async fn request(
    pool: &sqlx::PgPool,
    employee: Uuid,
    (from, to): (chrono::NaiveDate, chrono::NaiveDate),
    status: &str,
) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        employee,
        vacation,
        (from, to),
        status,
        None,
    )
    .await
}

#[sqlx::test(migrations = "./migrations")]
async fn a_decision_goes_to_the_person_with_its_reason(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    let days = (pday(3, 2), pday(3, 4));
    let what = format!("Vacaciones · {}", range(days.0, days.1));

    let approved = request(&pool, t.rita, days, "pending").await;
    let (status, text) = decide(&app, &lidia, approved, true, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(who(&sent), [("rita@nexo.test", "Aprobaron tus vacaciones")]);
    let (_, kind, _, body, link) = &sent[0];
    assert_eq!(
        (kind.as_str(), body, link.as_str()),
        ("leave.approved", &what, "/panel/vacaciones")
    );

    // Annulled by the leader, with the reason.
    let pairs = vec![
        ("id", approved.to_string()),
        ("reason", "Error de carga".to_owned()),
    ];
    let (status, text) = send(&app, AnnulLeave::PATH, &pairs, &lidia).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [("rita@nexo.test", "Anularon tu solicitud aprobada")]
    );
    assert_eq!(sent[0].1, "leave.annulled");
    assert_eq!(sent[0].3, format!("{what}. Motivo: Error de carga"));

    // Rejected with its reason.
    let rejected = request(&pool, t.rita, days, "pending").await;
    let (status, text) = decide(&app, &lidia, rejected, false, Some("Sin cobertura")).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(who(&sent), [("rita@nexo.test", "Rechazaron tu solicitud")]);
    assert_eq!(sent[0].1, "leave.rejected");
    assert_eq!(sent[0].3, format!("{what}. Motivo: Sin cobertura"));

    // Refused decisions tell nobody: already decided, without a reason,
    // someone else's team.
    let (status, _) = decide(&app, &lidia, rejected, true, None).await;
    assert_ne!(status, StatusCode::OK);
    let other = request(&pool, t.raul, days, "pending").await;
    let (status, _) = decide(&app, &lidia, other, false, None).await;
    assert_ne!(status, StatusCode::OK);
    let otto = login(&app, "otto@nexo.test").await;
    let (status, _) = decide(&app, &otto, other, true, None).await;
    assert_ne!(status, StatusCode::OK);
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());

    // An admin's decision: the person only (not the admin, not Lidia).
    let admin = login(&app, "admin@nexo.test").await;
    let (status, text) = decide(&app, &admin, other, true, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        who(&taken(&pool).await),
        [("raul@nexo.test", "Aprobaron tus vacaciones")]
    );

    // Another type: "tu solicitud".
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let id = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        (pday(5, 4), pday(5, 4)),
        "pending",
        None,
    )
    .await;
    decide(&app, &lidia, id, true, None).await;
    assert_eq!(
        who(&taken(&pool).await),
        [("rita@nexo.test", "Aprobaron tu solicitud")]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_approval_rolled_back_for_the_balance_tells_nobody(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    // Rita's 14 days of the period are all taken.
    request(&pool, t.rita, (pday(1, 2), pday(1, 15)), "approved").await;
    let over = request(&pool, t.rita, (pday(3, 2), pday(3, 2)), "pending").await;
    let (status, text) = decide(&app, &lidia, over, true, None).await;
    assert_ne!(status, StatusCode::OK);
    assert!(text.contains("Saldo insuficiente"), "{text}");
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_bulk_decision_tells_each_person_once_per_request(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    let rita = pending(&pool, t.rita, (2, 2)).await;
    let raul = pending(&pool, t.raul, (3, 3)).await;
    let olga = pending(&pool, t.olga, (4, 4)).await; // not Lidia's
    let own = pending(&pool, t.lidia, (5, 5)).await; // her own
    let ids = [rita, raul, olga, own, rita];
    let mut pairs: Vec<(String, String)> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (format!("ids[{i}]"), id.to_string()))
        .collect();
    pairs.push(("approve".into(), "false".into()));
    pairs.push(("reason".into(), "Cierre de mes".into()));
    let pairs: Vec<(&str, String)> = pairs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let (status, text) = send(&app, BulkDecideLeaves::PATH, &pairs, &lidia).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [
            ("rita@nexo.test", "Rechazaron tu solicitud"),
            ("raul@nexo.test", "Rechazaron tu solicitud"),
        ]
    );
    assert!(sent
        .iter()
        .all(|(.., body, _)| body.ends_with(". Motivo: Cierre de mes")));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_without_an_account_is_told_nothing(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    let nadia: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
             manager_id) \
         VALUES ($1, 'Nadia', 'Sin Cuenta', 'nadia@nexo.test', 'Analista', '2020-01-02', $2) \
         RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(t.lidia)
    .fetch_one(&pool)
    .await
    .unwrap();
    let id = request(&pool, nadia, (pday(2, 2), pday(2, 2)), "pending").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let (status, text) = decide(&app, &lidia, id, true, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cancellation_goes_to_whoever_decides_and_a_refused_request_to_nobody(
    pool: sqlx::PgPool,
) {
    company(&pool).await;
    let app = app(pool.clone());
    let rita = login(&app, "rita@nexo.test").await;
    let id = own(&app, &rita, &input("vacaciones", fday(50), fday(51))).await;
    taken(&pool).await;

    // Refused: overlapping days, a past day. Nobody is told.
    for (from, to) in [
        (fday(51), fday(52)),
        (fday(0) - Days::new(3), fday(0) - Days::new(3)),
    ] {
        let (status, _) = send(
            &app,
            CreateLeaveRequest::PATH,
            &input("vacaciones", from, to),
            &rita,
        )
        .await;
        assert_ne!(status, StatusCode::OK);
    }
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());

    let body = vec![("id", id.to_string())];
    let (status, text) = send(&app, CancelLeaveRequest::PATH, &body, &rita).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [("lidia@nexo.test", "Rita Prueba canceló su solicitud")]
    );
    assert_eq!(sent[0].1, "leave.cancelled");
    assert_eq!(
        sent[0].3,
        format!("Vacaciones · {}", range(fday(50), fday(51)))
    );
    assert_eq!(sent[0].4, "/panel/aprobaciones");

    // Cancelling again is refused: nobody is told twice.
    let (status, _) = send(&app, CancelLeaveRequest::PATH, &body, &rita).await;
    assert_ne!(status, StatusCode::OK);
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deactivation_cancels_future_leave_without_telling_anyone(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    let rita = login(&app, "rita@nexo.test").await;
    own(&app, &rita, &input("vacaciones", fday(60), fday(61))).await;
    taken(&pool).await;

    let admin = login(&app, "admin@nexo.test").await;
    let body = vec![("id", t.rita.to_string())];
    let path = crate::employees::DeactivateEmployee::PATH;
    let (status, text) = send(&app, path, &body, &admin).await;
    assert_eq!((status, text.as_str()), (StatusCode::OK, "1"));
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());
}

/// A title or a body built from what a person wrote (their name, a reason)
/// never fails the columns' length (200 and 1000) and rolls the decision
/// back: it is cut with an ellipsis instead.
#[sqlx::test(migrations = "./migrations")]
async fn a_long_name_and_a_long_reason_are_stored_within_the_columns(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    // A name that does not fit a title on its own.
    let name = "A".repeat(240);
    sqlx::query("UPDATE employees SET first_name = $2 WHERE id = $1")
        .bind(t.rita)
        .bind(&name)
        .execute(&pool)
        .await
        .unwrap();

    let rita = login(&app, "rita@nexo.test").await;
    let id = own(&app, &rita, &input("vacaciones", fday(70), fday(71))).await;
    let sent = taken(&pool).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "lidia@nexo.test");
    let title = &sent[0].2;
    assert_eq!(title.chars().count(), crate::notifications::TITLE_MAX);
    assert_eq!(title, &format!("{}…", "A".repeat(199)));

    // A reason of the longest a rejection accepts: the decision lands and
    // the stored text fits the body's column, with the whole reason.
    let reason = "b".repeat(300);
    let lidia = login(&app, "lidia@nexo.test").await;
    let (status, text) = decide(&app, &lidia, id, false, Some(&reason)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "rita@nexo.test");
    assert_eq!(sent[0].1, "leave.rejected");
    assert!(sent[0].2.chars().count() <= crate::notifications::TITLE_MAX);
    assert!(sent[0].3.chars().count() <= crate::notifications::BODY_MAX);
    assert!(sent[0].3.ends_with(&reason), "{}", sent[0].3);
}

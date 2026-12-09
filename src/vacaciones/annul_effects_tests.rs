//! S5 of `odd/tasks/vacaciones-cierre.md`, what an annulment frees: the
//! days return to the balance of their period and to the carry of the
//! next one, the dates leave both absence calendars, the área overlap
//! notice and the área quota, and the person can ask for them again.

use chrono::{Datelike, Days, NaiveDate};
use uuid::Uuid;

use super::absences::ssr::{calendar, overlaps, Scope};
use super::gestion_tests::{auth, team};
use crate::auth::AuthUser;
use crate::leaves::annul::ssr::annul;
use crate::leaves::{ssr as leaves, LeaveRequestInput};
use crate::tenant::DEMO_ORG_ID;

fn period_of(date: NaiveDate) -> i32 {
    crate::leaves::policy::LeavePolicy::default().period_of(date)
}

fn input(start: NaiveDate, end: NaiveDate) -> LeaveRequestInput {
    LeaveRequestInput {
        hours: None,
        leave_type_code: "vacaciones".into(),
        start_date: start.to_string(),
        end_date: end.to_string(),
        reason: None,
    }
}

/// Rita's absences in the month of `start`, as `viewer` sees them.
async fn absences(
    pool: &sqlx::PgPool,
    viewer: &AuthUser,
    scope: Scope,
    rita: Uuid,
    start: NaiveDate,
) -> usize {
    let month = format!("{}-{:02}", start.year(), start.month());
    let found = calendar(pool, viewer, scope, &month, start).await.unwrap();
    found
        .people
        .iter()
        .find(|p| p.id == rita)
        .map_or(0, |p| p.absences.len())
}

#[sqlx::test(migrations = "./migrations")]
async fn an_annulment_frees_the_days_and_the_dates(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let ventas: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, max_absent) VALUES ($1, 'Ventas', 1) \
         RETURNING id",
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
    let (lidia, raul) = (
        auth(&pool, "lidia@nexo.test").await,
        auth(&pool, "raul@nexo.test").await,
    );
    // Ten days a month and a half from today (the derived dates never
    // depend on the year).
    let start = crate::leaves::clock_tests::demo_today() + Days::new(45);
    let end = start + Days::new(9);
    let period = period_of(start);
    let id = leaves::create(&pool, DEMO_ORG_ID, t.rita, &input(start, end))
        .await
        .unwrap();
    leaves::decide(&pool, &lidia, id, true).await.unwrap();

    let balance = |p| {
        let pool = pool.clone();
        async move {
            leaves::summary(&pool, DEMO_ORG_ID, t.rita, p)
                .await
                .unwrap()
        }
    };
    let (own, next) = (balance(period).await, balance(period + 1).await);
    assert_eq!(
        (own.used_days, own.remaining_days),
        (10, own.total_days - 10)
    );
    let (s, e) = (start.to_string(), end.to_string());
    let notice = overlaps(&pool, &lidia, "", &s, &e).await.unwrap();
    assert_eq!((notice.approved, notice.names.len()), (1, 1));
    let quota =
        crate::leaves::quota::ssr::area_quota_warning(&pool, DEMO_ORG_ID, t.raul, start, end)
            .await
            .unwrap();
    assert!(quota.is_some(), "Ventas allows one person out");
    assert_eq!(absences(&pool, &raul, Scope::Area, t.rita, start).await, 1);
    assert_eq!(absences(&pool, &lidia, Scope::Team, t.rita, start).await, 1);
    let again = leaves::create(&pool, DEMO_ORG_ID, t.rita, &input(start, start)).await;
    assert!(again.is_err(), "the days are taken");

    annul(
        &pool,
        &lidia,
        &id.to_string(),
        Some("Se superpone con un cierre"),
    )
    .await
    .unwrap();

    // The period's balance, and the carry into the next one.
    let (own_after, next_after) = (balance(period).await, balance(period + 1).await);
    assert_eq!((own_after.used_days, own_after.pending_days), (0, 0));
    assert_eq!(own_after.remaining_days, own.remaining_days + 10);
    assert_eq!(next_after.carried_days, next.carried_days + 10);
    assert_eq!(next_after.remaining_days, next.remaining_days + 10);
    // The notice, the quota and both calendars.
    let notice = overlaps(&pool, &lidia, "", &s, &e).await.unwrap();
    assert_eq!(
        (notice.approved, notice.pending, notice.names.len()),
        (0, 0, 0)
    );
    let quota =
        crate::leaves::quota::ssr::area_quota_warning(&pool, DEMO_ORG_ID, t.raul, start, end)
            .await
            .unwrap();
    assert_eq!(quota, None);
    assert_eq!(absences(&pool, &raul, Scope::Area, t.rita, start).await, 0);
    assert_eq!(absences(&pool, &lidia, Scope::Team, t.rita, start).await, 0);
    // She asks for the same days again.
    let anew = leaves::create(&pool, DEMO_ORG_ID, t.rita, &input(start, end))
        .await
        .unwrap();
    assert_eq!(
        super::gestion_tests::status_of(&pool, anew).await,
        "pending"
    );
    assert_eq!(super::gestion_tests::status_of(&pool, id).await, "annulled");

    // The detail: approved by Lidia, annulled by her, the reason; the
    // annul action is gone.
    let detail =
        super::detail::ssr::detail(&pool, &auth(&pool, "rita@nexo.test").await, &id.to_string())
            .await
            .unwrap();
    assert_eq!(detail.responder, "Lidia Prueba");
    let annulment = detail.resolution.annulment.unwrap();
    assert_eq!(annulment.by, "Lidia Prueba");
    assert_eq!(annulment.reason, "Se superpone con un cierre");
    let on: NaiveDate = sqlx::query_scalar(
        "SELECT (lr.annulled_at AT TIME ZONE o.time_zone)::date \
         FROM leave_requests lr JOIN organizations o ON o.id = lr.tenant_id WHERE lr.id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(annulment.on, on);
    assert!(!detail.resolution.can_annul);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_payloads_offer_annul_only_where_the_server_accepts_it(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let approved = super::annul_tests::request(&pool, t.rita, 2, "approved", Some(lidia.id)).await;
    let waiting = super::annul_tests::request(&pool, t.rita, 3, "pending", None).await;
    for (email, expected) in [
        ("lidia@nexo.test", true),
        ("admin@nexo.test", true),
        ("otto@nexo.test", false),
        ("rita@nexo.test", false),
    ] {
        let viewer = auth(&pool, email).await;
        let detail = super::detail::ssr::detail(&pool, &viewer, &approved.to_string()).await;
        let offered = detail.is_ok_and(|d| d.resolution.can_annul);
        assert_eq!(offered, expected, "{email} detail");
        let rows = super::team::ssr::requests(&pool, &viewer)
            .await
            .unwrap_or_default();
        let listed = rows.iter().any(|r| r.request.id == approved && r.can_annul);
        assert_eq!(listed, expected, "{email} list");
        assert!(!rows.iter().any(|r| r.request.id == waiting && r.can_annul));
    }
}

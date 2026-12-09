//! What the per-card side panel reads from the "Mis saldos" payload (S7 of
//! `odd/tasks/licencias-referencia.md`): each type's policy description,
//! the first day of the cycle and the next period's balance as the engine
//! computes it, scoped to the caller's company.

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;

use super::data::{ssr, MyBalances, MyLeaveBalances};
use super::tests::user_with_legajo;
use super::tests::{app, insert_request, login, org_b, page, pday, period, post, region, type_id};
use crate::auth::Role;
use crate::leaves::migration_0027_tests::SEEDED;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

/// The seeded text of `code`.
fn seeded(code: &str) -> Option<String> {
    SEEDED
        .iter()
        .find(|(seeded, _)| *seeded == code)
        .map(|(_, text)| (*text).to_owned())
}

#[sqlx::test(migrations = "./migrations")]
async fn the_payload_carries_descriptions_cycle_and_projection(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let range = (pday(11, 2), pday(11, 4));
    insert_request(&pool, DEMO_ORG_ID, ana, vacation, range, "approved", None).await;
    // Another company's text for its own "vacaciones" never shows up.
    let (other, other_vacation, _) = org_b(&pool).await;
    sqlx::query("UPDATE leave_types SET policy_description = 'Texto B' WHERE id = $1")
        .bind(other_vacation)
        .execute(&pool)
        .await
        .unwrap();
    assert_ne!(other, DEMO_ORG_ID);

    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;
    let (status, _, body) = post(&app, MyLeaveBalances::PATH, "", Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.contains("Texto B"), "{body}");
    let data: MyBalances = leptos::serde_json::from_str(&body).unwrap();

    // Every card carries its own text, or none.
    assert!(!data.balances.is_empty());
    for balance in &data.balances {
        assert_eq!(
            balance.policy_description,
            seeded(&balance.code),
            "{}",
            balance.code
        );
    }

    // The cycle in force, as the balance engine bounds it.
    let policy = crate::leaves::policy::LeavePolicy::default();
    let (start, end) = policy.period_bounds(period());
    assert_eq!(
        (data.period, data.period_start, data.period_end),
        (period(), Some(start), end)
    );

    // The next period, as the engine computes it today.
    let mut conn = pool.acquire().await.unwrap();
    let next = crate::leaves::balance::period_summary(&mut conn, DEMO_ORG_ID, ana, period() + 1)
        .await
        .unwrap();
    assert_eq!(data.projected, Some(next.clone()));
    assert_eq!(next.period_end, policy.period_bounds(period() + 1).1);

    // The same through the query the server fn uses.
    let direct = ssr::balances(&pool, DEMO_ORG_ID, ana, period())
        .await
        .unwrap();
    assert_eq!(direct.projected, Some(next));
    assert_eq!(direct.period_start, Some(start));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_draws_every_card_as_a_button_with_its_panel_closed(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;
    let (status, body) = page(&app, "/panel/vacaciones", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let track = region(&body, r#"data-vacaciones="saldos""#);
    let cards = open_tags(track, "data-balance=");
    let buttons = open_tags(track, r#"data-saldo="abrir""#);
    assert_eq!(buttons.len(), cards.len(), "{track}");
    for button in &buttons {
        assert!(button.starts_with("<button"), "{button}");
        assert_eq!(attr(button, "aria-expanded"), Some("false"));
    }
    // Every panel (and the request drawer) starts closed.
    assert!(open_tags(&body, r#"role="dialog""#).is_empty());
}

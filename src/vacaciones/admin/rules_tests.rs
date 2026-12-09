//! What archiving a leave type and flipping its balance rule do to the
//! rest of the app (S3, S4, S5): an archived type is not offered and
//! refuses new requests, existing requests keep their name and rule, the
//! balance cards follow the type, and the rule applies retroactively.

use super::super::data::ssr as balances;
use super::super::tests::{insert_request, pday, period, type_id, user_with_legajo};
use super::db_tests::{input, listed, said};
use super::server::ssr as catalog;
use super::types::ARCHIVED_TYPE;
use crate::auth::Role;
use crate::leaves::ssr as leaves;
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;

/// A request form input for `code` on one day.
fn request(code: &str, on: chrono::NaiveDate) -> LeaveRequestInput {
    LeaveRequestInput {
        hours: None,
        leave_type_code: code.into(),
        start_date: on.to_string(),
        end_date: on.to_string(),
        reason: None,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn archived_types_are_not_offered_and_reject_new_requests(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let beto = user_with_legajo(&pool, "beto@nexo.test", "Beto", Role::Employee).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let leave = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    let approved = (pday(3, 2), pday(3, 4));
    insert_request(
        &pool,
        DEMO_ORG_ID,
        ana,
        vacation,
        approved,
        "approved",
        None,
    )
    .await;
    // The week after: a person's requests never share a day (S1 of
    // `odd/tasks/vacaciones-cierre.md`).
    let next = (pday(3, 9), pday(3, 11));
    insert_request(&pool, DEMO_ORG_ID, ana, leave, next, "approved", None).await;
    for archived in [vacation, leave] {
        catalog::set_archived(&pool, DEMO_ORG_ID, &archived.to_string(), true)
            .await
            .unwrap();
    }

    // Not offered as a type to pick: the cards of "Mis saldos" are the
    // catalog the drawer offers (the unused `leave_types` list is gone,
    // S10 of `odd/tasks/vacaciones-cierre.md`).
    let pickable = |data: &super::super::data::MyBalances| -> Vec<String> {
        data.balances
            .iter()
            .filter(|b| !b.archived)
            .map(|b| b.code.clone())
            .collect()
    };

    // Rejected on create (own request and "por alguien" share this path).
    let count = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM leave_requests")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = count().await;
    // A future day: no request starts in the past (S2 of `vacaciones-cierre`).
    let on = crate::leaves::clock_tests::demo_today() + chrono::Days::new(30);
    for code in ["vacaciones", "permiso"] {
        let sent = leaves::create(&pool, DEMO_ORG_ID, beto, &request(code, on)).await;
        assert_eq!(said(sent), ARCHIVED_TYPE, "{code}");
    }
    assert_eq!(count().await, before, "nothing created");
    leaves::create(&pool, DEMO_ORG_ID, beto, &request("enfermedad", on))
        .await
        .unwrap();

    // Ana keeps the cards of the archived types she used in the vacation
    // period, with their icon; Beto, who never used them, does not get them.
    let in_force = period();
    let ana_cards = balances::balances(&pool, DEMO_ORG_ID, ana, in_force)
        .await
        .unwrap();
    let cards: Vec<(&str, &str, bool)> = ana_cards
        .balances
        .iter()
        .map(|b| (b.code.as_str(), b.icon.as_str(), b.archived))
        .collect();
    // Ana keeps the archived types she used in the period, with their icon;
    // the other catalog types stay active.
    assert!(
        cards.contains(&("vacaciones", "tree-palm", true)),
        "{cards:?}"
    );
    assert!(cards.contains(&("permiso", "briefcase", true)), "{cards:?}");
    assert!(
        cards
            .iter()
            .filter(|(_, _, archived)| *archived)
            .all(|(code, _, _)| ["vacaciones", "permiso"].contains(code)),
        "{cards:?}"
    );
    assert!(!pickable(&ana_cards).contains(&"vacaciones".to_owned()));
    assert!(!pickable(&ana_cards).contains(&"permiso".to_owned()));
    // Beto never used them: only the active catalog.
    let beto_cards = balances::balances(&pool, DEMO_ORG_ID, beto, in_force)
        .await
        .unwrap();
    assert!(beto_cards.balances.iter().all(|b| !b.archived));
    assert!(
        !beto_cards
            .balances
            .iter()
            .any(|b| b.code == "vacaciones" || b.code == "permiso"),
        "unused archived types are not listed"
    );

    // Existing requests keep their name and their balance rule.
    let own = leaves::list_own(&pool, DEMO_ORG_ID, ana).await.unwrap();
    let mut names: Vec<(&str, bool)> = own
        .iter()
        .map(|r| (r.leave_type_name.as_str(), r.deducts_balance))
        .collect();
    names.sort();
    assert_eq!(names, [("Permiso especial", false), ("Vacaciones", true)]);
    let summary = leaves::summary(&pool, DEMO_ORG_ID, ana, in_force)
        .await
        .unwrap();
    assert_eq!((summary.used_days, summary.remaining_days), (3, 11));
}

#[sqlx::test(migrations = "./migrations")]
async fn flipping_the_balance_rule_changes_existing_balances(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let leave = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    let range = (pday(4, 6), pday(4, 8));
    insert_request(&pool, DEMO_ORG_ID, ana, leave, range, "approved", None).await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        ana,
        leave,
        (pday(9, 1), pday(9, 1)),
        "pending",
        None,
    )
    .await;
    let in_force = period();
    let remaining = || async {
        let s = leaves::summary(&pool, DEMO_ORG_ID, ana, in_force)
            .await
            .unwrap();
        (s.used_days, s.pending_days, s.remaining_days)
    };
    assert_eq!(remaining().await, (0, 0, 14));
    assert_eq!(listed(&pool, "Permiso especial").await.approved_requests, 1);

    // S5: the approved days start counting against the period's balance…
    let id = leave.to_string();
    let deducts = input("Permiso especial", "briefcase", true);
    catalog::update(&pool, DEMO_ORG_ID, &id, &deducts)
        .await
        .unwrap();
    assert_eq!(remaining().await, (3, 1, 11));
    let card = balances::balances(&pool, DEMO_ORG_ID, ana, in_force)
        .await
        .unwrap()
        .balances
        .into_iter()
        .find(|b| b.code == "permiso")
        .unwrap();
    assert_eq!(
        (card.deducts_balance, card.remaining_days),
        (true, Some(11))
    );

    // …and stop counting when the rule is turned off again.
    let free = input("Permiso especial", "briefcase", false);
    catalog::update(&pool, DEMO_ORG_ID, &id, &free)
        .await
        .unwrap();
    assert_eq!(remaining().await, (0, 0, 14));
}

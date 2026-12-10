//! The archive/delete guards of the leave-type catalog (S3): a type some
//! request uses cannot be deleted, and the last active type can be
//! neither archived nor deleted.

use super::super::tests::{day, insert_request, type_id, user_with_legajo};
use super::db_tests::{catalog_rows, input, said};
use super::server::ssr as catalog;
use super::types::{IN_USE, LAST_ACTIVE};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;

#[sqlx::test(migrations = "./migrations")]
async fn a_used_type_cannot_be_deleted_but_an_unused_one_can(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let leave = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    // Even a cancelled request keeps the type in use.
    let range = (day(5, 4), day(5, 4));
    insert_request(&pool, DEMO_ORG_ID, ana, leave, range, "cancelled", None).await;
    let before = catalog_rows(&pool).await;
    let deleted = catalog::delete(&pool, DEMO_ORG_ID, &leave.to_string()).await;
    assert_eq!(said(deleted), IN_USE);
    assert_eq!(catalog_rows(&pool).await, before);

    let fresh = catalog::create(&pool, DEMO_ORG_ID, &input("Mudanza", "house", false))
        .await
        .unwrap();
    catalog::delete(&pool, DEMO_ORG_ID, &fresh.to_string())
        .await
        .unwrap();
    assert_eq!(catalog_rows(&pool).await, before, "the new type is gone");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_last_active_type_cannot_be_archived_or_deleted(pool: sqlx::PgPool) {
    let id = |code: &'static str| {
        let pool = pool.clone();
        async move { type_id(&pool, DEMO_ORG_ID, code).await.to_string() }
    };
    let (vacation, leave, illness) = (
        id("vacaciones").await,
        id("permiso").await,
        id("enfermedad").await,
    );
    // Every active type but `enfermedad`, so it is the last one.
    for kind in catalog::list(&pool, DEMO_ORG_ID).await.unwrap() {
        if !kind.archived && kind.id.to_string() != illness {
            catalog::set_archived(&pool, DEMO_ORG_ID, &kind.id.to_string(), true)
                .await
                .unwrap();
        }
    }
    let before = catalog_rows(&pool).await;
    let archive = catalog::set_archived(&pool, DEMO_ORG_ID, &illness, true).await;
    assert_eq!(said(archive), LAST_ACTIVE);
    assert_eq!(
        said(catalog::delete(&pool, DEMO_ORG_ID, &illness).await),
        LAST_ACTIVE
    );
    assert_eq!(catalog_rows(&pool).await, before);

    // An archived type can still be deleted (no requests), and archiving
    // twice is harmless.
    assert_eq!(
        said(catalog::set_archived(&pool, DEMO_ORG_ID, &leave, true).await),
        "ok"
    );
    assert_eq!(
        said(catalog::delete(&pool, DEMO_ORG_ID, &leave).await),
        "ok"
    );
    // Reactivating one frees the other.
    catalog::set_archived(&pool, DEMO_ORG_ID, &vacation, false)
        .await
        .unwrap();
    catalog::set_archived(&pool, DEMO_ORG_ID, &illness, true)
        .await
        .unwrap();
    let states: Vec<(String, bool)> = catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .map(|t| (t.name, t.archived))
        .collect();
    let state = |name: &str| {
        states
            .iter()
            .find(|(listed, _)| listed == name)
            .map(|(_, archived)| *archived)
    };
    assert_eq!(state("Vacaciones"), Some(false));
    assert_eq!(state("Licencia por Enfermedad"), Some(true));
}

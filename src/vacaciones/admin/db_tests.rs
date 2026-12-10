//! Catalog rules of the leave-type admin (S2, S3), on the database:
//! validation, per-tenant uniqueness and tenant isolation. The
//! archive/delete guards are in `guard_tests`; what archiving or flipping
//! the balance rule does to requests and balances, in `rules_tests`.

use leptos::prelude::*;
use uuid::Uuid;

use super::super::tests::{day, insert_request, org_b, type_id, user_with_legajo};
use super::server::ssr as catalog;
use super::types::*;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;

/// The outcome as the page would show it: `ok` or the error's message.
pub(super) fn said<T>(result: Result<T, ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::super::request::error_text(&err),
    }
}

pub(super) fn input(name: &str, icon: &str, deducts: bool) -> LeaveTypeInput {
    LeaveTypeInput {
        unit: "days".to_owned(),
        name: name.into(),
        icon: icon.into(),
        deducts_balance: deducts,
        policy_description: String::new(),
        cap_level: String::new(),
        cap_amount: String::new(),
    }
}

/// Every stored column of every leave type, in a stable order.
pub(super) async fn catalog_rows(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', tenant_id, id, code, name, icon, deducts_balance, \
                          archived_at IS NOT NULL) \
         FROM leave_types ORDER BY tenant_id, code",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(code, name, icon, deducts, archived)` of one type.
async fn stored(pool: &sqlx::PgPool, id: Uuid) -> (String, String, String, bool, bool) {
    sqlx::query_as(
        "SELECT code, name, icon, deducts_balance, archived_at IS NOT NULL \
         FROM leave_types WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The listed type named `name`.
pub(super) async fn listed(pool: &sqlx::PgPool, name: &str) -> AdminLeaveType {
    catalog::list(pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("{name} is not listed"))
}

#[sqlx::test(migrations = "./migrations")]
async fn seeded_types_get_icons_and_the_list_counts_requests(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let illness = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    // Each on its own days: a person's pending and approved requests never
    // share one (S1 of `odd/tasks/vacaciones-cierre.md`).
    let statuses = ["approved", "approved", "pending", "rejected", "cancelled"];
    for (week, status) in (0u32..).zip(statuses) {
        let range = (day(2, 2 + 5 * week), day(2, 4 + 5 * week));
        insert_request(&pool, DEMO_ORG_ID, ana, vacation, range, status, None).await;
    }
    let range = (day(3, 2), day(3, 4));
    insert_request(&pool, DEMO_ORG_ID, ana, illness, range, "pending", None).await;
    sqlx::query("UPDATE leave_types SET archived_at = now() WHERE id = $1")
        .bind(illness)
        .execute(&pool)
        .await
        .unwrap();
    // Another tenant's catalog and requests never show.
    org_b(&pool).await;

    let list = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    let rows: Vec<(&str, &str, bool, bool, i64, i64)> = list
        .iter()
        .map(|t| {
            let (name, icon) = (t.name.as_str(), t.icon.as_str());
            (
                name,
                icon,
                t.deducts_balance,
                t.archived,
                t.requests,
                t.approved_requests,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Vacaciones", "tree-palm", true, false, 5, 2),
            ("Permiso especial", "briefcase", false, false, 0, 0),
            ("Enfermedad", "stethoscope", false, true, 1, 0),
        ],
        "active first, then archived, each in the order RR.HH. chose (S5 of \
         `licencias-referencia`)"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn create_validates_and_generates_a_unique_code(pool: sqlx::PgPool) {
    let id = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("  Día de mudanza ", "house", false),
    )
    .await
    .unwrap();
    assert_eq!(
        stored(&pool, id).await,
        (
            "dia-de-mudanza".into(),
            "Día de mudanza".into(),
            "house".into(),
            false,
            false
        )
    );
    let tenant: Uuid = sqlx::query_scalar("SELECT tenant_id FROM leave_types WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tenant, DEMO_ORG_ID);

    // A different name with the same slug gets a suffix.
    let twin = catalog::create(&pool, DEMO_ORG_ID, &input("Día de mudanza!", "plane", true))
        .await
        .unwrap();
    assert_eq!(stored(&pool, twin).await.0, "dia-de-mudanza-2");
    // A name whose slug is a seeded code does not take it.
    let vac = catalog::create(&pool, DEMO_ORG_ID, &input("Vacaciones!", "sun", true)).await;
    assert_eq!(said(vac), ICON_INVALID, "sun is not in the set");
    let vac = catalog::create(&pool, DEMO_ORG_ID, &input("Vacaciones!", "heart", true))
        .await
        .unwrap();
    assert_eq!(stored(&pool, vac).await.0, "vacaciones-2");

    let before = catalog_rows(&pool).await;
    let sixty_one = "a".repeat(61);
    for (bad, expected) in [
        (input("", "house", false), NAME_REQUIRED),
        (input("   ", "house", false), NAME_REQUIRED),
        (input(&sixty_one, "house", false), NAME_TOO_LONG),
        (input("Examen", "", false), ICON_INVALID),
        (input("Examen", "bell", false), ICON_INVALID),
        (input("Examen", "<svg/>", false), ICON_INVALID),
        (input("día DE MUDANZA", "house", false), NAME_TAKEN),
        (input("  vacaciones ", "house", false), NAME_TAKEN),
    ] {
        let name = bad.name.clone();
        assert_eq!(
            said(catalog::create(&pool, DEMO_ORG_ID, &bad).await),
            expected,
            "{name}"
        );
    }
    assert_eq!(
        catalog_rows(&pool).await,
        before,
        "rejected input writes nothing"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn names_are_unique_per_tenant_ignoring_case_and_archive(pool: sqlx::PgPool) {
    let (tenant_b, _, _) = org_b(&pool).await;
    let illness = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let leave = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    catalog::set_archived(&pool, DEMO_ORG_ID, &illness.to_string(), true)
        .await
        .unwrap();

    // An archived type still holds its name.
    let again = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &input("LICENCIA POR ENFERMEDAD", "heart", false),
    )
    .await;
    assert_eq!(said(again), NAME_TAKEN);
    let rename = input("licencia por enfermedad", "briefcase", false);
    let renamed = catalog::update(&pool, DEMO_ORG_ID, &leave.to_string(), &rename).await;
    assert_eq!(said(renamed), NAME_TAKEN);
    assert_eq!(stored(&pool, leave).await.1, "Permiso especial");

    // Another organization may use the same names; its code gets a suffix
    // because its own catalog already has `enfermedad`.
    let b = catalog::create(&pool, tenant_b, &input("Enfermedad", "stethoscope", false))
        .await
        .unwrap();
    assert_eq!(stored(&pool, b).await.0, "enfermedad");

    // A type keeps its own name in another case.
    let own = input("PERMISO ESPECIAL", "clock", true);
    catalog::update(&pool, DEMO_ORG_ID, &leave.to_string(), &own)
        .await
        .unwrap();
    assert_eq!(
        stored(&pool, leave).await,
        (
            "permiso".into(),
            "PERMISO ESPECIAL".into(),
            "clock".into(),
            true,
            true
        ),
        "the code never changes"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn update_validates_like_create(pool: sqlx::PgPool) {
    let leave = type_id(&pool, DEMO_ORG_ID, "permiso").await.to_string();
    let before = catalog_rows(&pool).await;
    for (bad, expected) in [
        (input(" ", "house", false), NAME_REQUIRED),
        (input(&"b".repeat(61), "house", false), NAME_TOO_LONG),
        (input("Permiso", "bell", false), ICON_INVALID),
    ] {
        let result = catalog::update(&pool, DEMO_ORG_ID, &leave, &bad).await;
        assert_eq!(said(result), expected, "{bad:?}");
    }
    assert_eq!(catalog_rows(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn another_tenants_or_unknown_ids_are_not_found_and_untouched(pool: sqlx::PgPool) {
    let (_, vacation_b, extra_b) = org_b(&pool).await;
    let before = catalog_rows(&pool).await;
    let ids = [
        vacation_b.to_string(),
        extra_b.to_string(),
        Uuid::new_v4().to_string(),
        "no-es-un-id".to_string(),
        String::new(),
    ];
    let edit = input("Robado", "heart", true);
    for id in &ids {
        let attempts = [
            said(catalog::update(&pool, DEMO_ORG_ID, id, &edit).await),
            said(catalog::set_archived(&pool, DEMO_ORG_ID, id, true).await),
            said(catalog::set_archived(&pool, DEMO_ORG_ID, id, false).await),
            said(catalog::delete(&pool, DEMO_ORG_ID, id).await),
        ];
        assert_eq!(attempts, [NOT_FOUND; 4], "{id}");
    }
    assert_eq!(catalog_rows(&pool).await, before, "nothing changed");
    let names: Vec<String> = catalog::list(&pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names.len(), 9);
    assert!(names.contains(&"Vacaciones".to_owned()), "{names:?}");
    assert!(names.contains(&"Permiso especial".to_owned()), "{names:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_says_the_hours_bank_has_no_effect_while_it_is_off(pool: sqlx::PgPool) {
    let idle = |list: Vec<AdminLeaveType>| -> Vec<String> {
        list.into_iter()
            .filter(|kind| kind.no_effect)
            .map(|kind| kind.code)
            .collect()
    };
    let bank_on = |tenant: Uuid| {
        sqlx::query(
            "INSERT INTO leave_hours_bank_policy (tenant_id, enabled) VALUES ($1, TRUE) \
             ON CONFLICT (tenant_id) DO UPDATE SET enabled = TRUE",
        )
        .bind(tenant)
    };
    // Off by default: only the hours-bank type has no effect.
    let list = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(idle(list), [crate::leaves::hours::BANK_CODE]);
    // Another company's switch does not count.
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org bolsa', 'org-bolsa') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    bank_on(other).execute(&pool).await.unwrap();
    let list = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(idle(list), [crate::leaves::hours::BANK_CODE]);
    assert_eq!(
        idle(catalog::list(&pool, other).await.unwrap()),
        Vec::<String>::new()
    );
    // On: nothing is without effect.
    bank_on(DEMO_ORG_ID).execute(&pool).await.unwrap();
    let list = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(idle(list), Vec::<String>::new());
}

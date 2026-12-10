//! Migration 0028 (S4, S5 of `odd/tasks/licencias-referencia.md`): the
//! reference caps (Día de Cumpleaños 1 day, Días de estudio 9, Licencia
//! por Paternidad 2, at "Impide pedir", no longer deducting from the
//! vacation balance) and the reference order of the cards, in every
//! existing company and every new one, never over what RR.HH. set nor on
//! a type that already has requests; and the vacation balances of
//! existing data.

use chrono::{Datelike, Days};
use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

/// `(code, cap_level, cap_amount, deducts_balance)` of every type of
/// `tenant`, by code.
async fn caps(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(String, String, Option<i32>, bool)> {
    sqlx::query_as(
        "SELECT code, cap_level, cap_amount, deducts_balance FROM leave_types \
         WHERE tenant_id = $1 ORDER BY code",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The codes of `tenant` in their order.
async fn order(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT code FROM leave_types WHERE tenant_id = $1 ORDER BY position NULLS LAST, name",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn expected_caps() -> Vec<(String, String, Option<i32>, bool)> {
    [
        ("bolsa_horas", "off", None, false),
        ("cumpleanos", "block", Some(1), false),
        ("enfermedad", "off", None, false),
        ("estudio", "block", Some(9), false),
        ("excedencia", "off", None, false),
        ("maternidad", "off", None, false),
        ("paternidad", "block", Some(2), false),
        ("permiso", "off", None, false),
        ("vacaciones", "off", None, true),
    ]
    .into_iter()
    .map(|(code, level, amount, deducts)| (code.to_owned(), level.to_owned(), amount, deducts))
    .collect()
}

/// Vacaciones first (S8), then the reference order.
const REFERENCE_ORDER: [&str; 9] = [
    "vacaciones",
    "bolsa_horas",
    "cumpleanos",
    "estudio",
    "enfermedad",
    "maternidad",
    "excedencia",
    "paternidad",
    "permiso",
];

async fn new_company(pool: &sqlx::PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org 0028', 'org-0028') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn old_and_new_companies_get_the_reference_caps_and_order(pool: sqlx::PgPool) {
    assert_eq!(caps(&pool, DEMO_ORG_ID).await, expected_caps());
    assert_eq!(order(&pool, DEMO_ORG_ID).await, REFERENCE_ORDER);
    // A new company never had "Permiso especial".
    let tenant = new_company(&pool).await;
    let mut wanted = expected_caps();
    wanted.retain(|(code, ..)| code != "permiso");
    assert_eq!(caps(&pool, tenant).await, wanted);
    assert_eq!(order(&pool, tenant).await, REFERENCE_ORDER[..8]);
    let visible: bool =
        sqlx::query_scalar("SELECT bool_and(visible) FROM leave_types WHERE tenant_id = $1")
            .bind(tenant)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(visible, "every type starts visible");
}

#[sqlx::test(migrations = "./migrations")]
async fn seeding_again_never_overwrites_what_rrhh_set(pool: sqlx::PgPool) {
    sqlx::query(
        "UPDATE leave_types SET cap_level = CASE code WHEN 'estudio' THEN 'warn' ELSE 'off' END, \
                cap_amount = CASE code WHEN 'estudio' THEN 3 ELSE cap_amount END \
         WHERE tenant_id = $1 AND code IN ('estudio', 'cumpleanos')",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE leave_types SET position = 0 WHERE tenant_id = $1 AND code = 'permiso'")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let (before_caps, before_order) = (
        caps(&pool, DEMO_ORG_ID).await,
        order(&pool, DEMO_ORG_ID).await,
    );
    for seed in [
        "SELECT nexo_seed_leave_type_caps($1)",
        "SELECT nexo_seed_leave_type_order($1)",
    ] {
        sqlx::query(seed)
            .bind(DEMO_ORG_ID)
            .execute(&pool)
            .await
            .unwrap();
    }
    assert_eq!(caps(&pool, DEMO_ORG_ID).await, before_caps);
    assert_eq!(order(&pool, DEMO_ORG_ID).await, before_order);
    assert_eq!(before_order[0], "permiso");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_database_refuses_an_inconsistent_cap(pool: sqlx::PgPool) {
    for (code, set) in [
        (
            "vacaciones",
            "cap_level = 'block', cap_amount = 5, deducts_balance = FALSE",
        ),
        ("bolsa_horas", "cap_level = 'warn', cap_amount = 5"),
        ("enfermedad", "cap_level = 'block', cap_amount = NULL"),
        (
            "enfermedad",
            "cap_level = 'block', cap_amount = 5, deducts_balance = TRUE",
        ),
        ("enfermedad", "cap_level = 'never', cap_amount = 5"),
        ("enfermedad", "cap_level = 'block', cap_amount = 0"),
    ] {
        let result = sqlx::query(&format!(
            "UPDATE leave_types SET {set} WHERE tenant_id = $1 AND code = $2"
        ))
        .bind(DEMO_ORG_ID)
        .bind(code)
        .execute(&pool)
        .await;
        let error = result.expect_err(set);
        assert!(error.to_string().contains("check"), "{set}: {error}");
    }
}

#[sqlx::test(migrations = false)]
async fn migration_0028_over_data_at_0027_keeps_vacation_balances(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 27) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    // Two people with vacations of every status, a deducting type of the
    // company's own and, for one of them, Días de estudio (deducting
    // until 0028).
    let policy = super::policy::LeavePolicy::default();
    let today = super::clock_tests::demo_today();
    let period = policy.current_period(today);
    let first = policy.period_bounds(period).0;
    let at = |offset: u64| first.checked_add_days(Days::new(offset)).unwrap();
    let mut people = Vec::new();
    for (n, name) in ["Ana", "Beto"].into_iter().enumerate() {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, $2, 'Prueba', $3, 'Analista', $4) RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(name)
        .bind(format!("{n}@m0028.test"))
        .bind(chrono::NaiveDate::from_ymd_opt(first.year() - 3, 3, 1).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        people.push(id);
    }
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
         VALUES ($1, 'mudanza', 'Mudanza', TRUE)",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let rows = [
        (people[0], "vacaciones", 0, 4, "approved"),
        (people[0], "vacaciones", 10, 2, "pending"),
        (people[0], "vacaciones", 20, 3, "rejected"),
        (people[0], "mudanza", 30, 1, "approved"),
        (people[1], "vacaciones", 0, 5, "approved"),
        (people[1], "estudio", 10, 2, "approved"),
    ];
    for (person, code, offset, days, status) in rows {
        sqlx::query(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             SELECT $1, $2, id, $4, $5, $6 FROM leave_types WHERE tenant_id = $1 AND code = $3",
        )
        .bind(DEMO_ORG_ID)
        .bind(person)
        .bind(code)
        .bind(at(offset))
        .bind(at(offset + days - 1))
        .bind(status)
        .execute(&pool)
        .await
        .unwrap();
    }
    let summary = |person: Uuid| {
        let pool = pool.clone();
        async move {
            let mut conn = pool.acquire().await.unwrap();
            super::balance::period_summary(&mut conn, DEMO_ORG_ID, person, period)
                .await
                .unwrap()
        }
    };
    let (ana_before, beto_before) = (summary(people[0]).await, summary(people[1]).await);
    let requests_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();

    let m28 = migrator.iter().find(|m| m.version == 28).expect("0028");
    sqlx::raw_sql(&m28.sql).execute(&pool).await.unwrap();

    assert_eq!(
        caps(&pool, DEMO_ORG_ID).await.len(),
        10,
        "no type added or removed"
    );
    assert_eq!(
        summary(people[0]).await,
        ana_before,
        "vacations and the company's own deducting type count as before"
    );
    // Días de estudio already has requests: the seed leaves its rule and
    // gives it no cap, so its 2 days keep counting as before.
    assert_eq!(summary(people[1]).await, beto_before);
    let estudio: (String, Option<i32>, bool) = sqlx::query_as(
        "SELECT cap_level, cap_amount, deducts_balance FROM leave_types \
         WHERE tenant_id = $1 AND code = 'estudio'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(estudio, ("off".into(), None, true));
    let requests_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(requests_after, requests_before, "no request is touched");
    // The company's own types go after the reference ones, by name.
    let mut wanted = REFERENCE_ORDER.to_vec();
    wanted.insert(8, "mudanza");
    assert_eq!(order(&pool, DEMO_ORG_ID).await, wanted);
}

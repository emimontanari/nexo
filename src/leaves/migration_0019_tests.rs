//! Migration 0019 (S9 of `odd/tasks/politicas-empresa.md`): the exception
//! trail of a request, on a database at 0018 with requests and from
//! scratch. The three columns are all set or all empty, with a reason of
//! 1 to 300 characters.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

const ADA: &str = "00000000-0000-0000-0000-0000000000a1";
const ANA: &str = "00000000-0000-0000-0000-0000000000e1";

/// A user and a legajo of the demo company, and one pending request.
async fn seed(pool: &sqlx::PgPool) -> Uuid {
    sqlx::raw_sql(&format!(
        "INSERT INTO users (id, tenant_id, email, password_hash, role) \
         VALUES ('{ADA}', '{DEMO_ORG_ID}', 'ada@legacy.dev', 'x', 'admin'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('{ANA}', '{DEMO_ORG_ID}', 'Ana', 'Ríos', 'ana@legacy.dev', 'Analista', \
                 '2019-03-01');"
    ))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date) \
         SELECT tenant_id, $1, id, '2027-01-05', '2027-01-11' FROM leave_types \
         WHERE tenant_id = $2 AND code = 'vacaciones' RETURNING id",
    )
    .bind(Uuid::parse_str(ANA).unwrap())
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Sets the trail of `id`; whether the database accepted it.
async fn set(
    pool: &sqlx::PgPool,
    id: Uuid,
    reason: Option<&str>,
    by: Option<&str>,
    at: bool,
) -> bool {
    sqlx::query(
        "UPDATE leave_requests SET exception_reason = $2, exception_by = $3::uuid, \
             exception_at = CASE WHEN $4 THEN now() END \
         WHERE id = $1",
    )
    .bind(id)
    .bind(reason)
    .bind(by)
    .bind(at)
    .execute(pool)
    .await
    .is_ok()
}

async fn trail(pool: &sqlx::PgPool, id: Uuid) -> (Option<String>, Option<Uuid>, bool) {
    sqlx::query_as(
        "SELECT exception_reason, exception_by, exception_at IS NOT NULL \
         FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// What the CHECK accepts and refuses.
async fn check_rules(pool: &sqlx::PgPool, id: Uuid) {
    let long = "ñ".repeat(301);
    let most = "ñ".repeat(300);
    for (reason, by, at) in [
        (Some("Motivo"), None, false),
        (None, Some(ADA), false),
        (None, None, true),
        (Some("Motivo"), Some(ADA), false),
        (Some("Motivo"), None, true),
        (None, Some(ADA), true),
        (Some(""), Some(ADA), true),
        (Some("   "), Some(ADA), true),
        (Some(long.as_str()), Some(ADA), true),
    ] {
        assert!(
            !set(pool, id, reason, by, at).await,
            "accepted {reason:?} {by:?} {at}"
        );
        assert_eq!(trail(pool, id).await, (None, None, false));
    }
    // An id that is no user at all: refused by the foreign key. The key
    // does not tie the user to the request's tenant (another company's
    // user would pass here); `create_with` refuses that one
    // (`exception_tests::an_author_of_another_company_is_refused`).
    assert!(
        !set(
            pool,
            id,
            Some("Motivo"),
            Some("00000000-0000-0000-0000-0000000000ff"),
            true
        )
        .await
    );
    for reason in ["M", most.as_str()] {
        assert!(set(pool, id, Some(reason), Some(ADA), true).await);
        let ada = Uuid::parse_str(ADA).unwrap();
        assert_eq!(
            trail(pool, id).await,
            (Some(reason.to_owned()), Some(ada), true)
        );
    }
    assert!(set(pool, id, None, None, false).await, "back to none");
}

#[sqlx::test(migrations = false)]
async fn migration_0019_on_a_database_at_0018(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 18) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    let id = seed(&pool).await;
    let m19 = migrator.iter().find(|m| m.version == 19).expect("0019");
    sqlx::raw_sql(&m19.sql).execute(&pool).await.unwrap();

    // Existing requests are no exception.
    assert_eq!(trail(&pool, id).await, (None, None, false));
    check_rules(&pool, id).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_0019_from_scratch(pool: sqlx::PgPool) {
    let id = seed(&pool).await;
    assert_eq!(trail(&pool, id).await, (None, None, false));
    check_rules(&pool, id).await;
}

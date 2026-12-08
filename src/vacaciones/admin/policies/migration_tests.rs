//! Migration 0016 on a database that stood at 0015 with data in use: it
//! adds the policy tables without touching anything else, existing
//! companies read the law's policy, and its CHECKs keep the codes closed.

use crate::leaves::policy::LeavePolicy;
use crate::leaves::policy_store::policy_for;
use crate::tenant::DEMO_ORG_ID;

#[sqlx::test(migrations = false)]
async fn migration_0016_applies_on_a_populated_database_at_0015(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 15) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    sqlx::raw_sql(
        "UPDATE organizations SET time_zone = 'America/Bogota'; \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('00000000-0000-0000-0000-0000000000e1', \
                 '6e65786f-0000-4000-8000-000000000001', 'Ana', 'Ríos', 'ana@legacy.dev', \
                 'Analista', '2024-01-01'); \
         INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date) \
         SELECT tenant_id, '00000000-0000-0000-0000-0000000000e1', id, '2026-01-06', '2026-01-07' \
         FROM leave_types WHERE code = 'vacaciones';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = || async {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT concat_ws('|', id, start_date, end_date, status) FROM leave_requests \
             UNION ALL SELECT concat_ws('|', id, time_zone) FROM organizations ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        rows
    };
    let before = state().await;

    let latest = migrator.iter().find(|m| m.version == 16).expect("0016");
    sqlx::raw_sql(&latest.sql).execute(&pool).await.unwrap();

    assert_eq!(state().await, before, "nothing else changes");
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(
        policy_for(&mut conn, DEMO_ORG_ID).await.unwrap(),
        LeavePolicy::default()
    );
    // A row with only the tenant takes every default: the law's numbers.
    sqlx::query("INSERT INTO leave_request_rules (tenant_id) VALUES ($1)")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        policy_for(&mut conn, DEMO_ORG_ID).await.unwrap(),
        LeavePolicy::default()
    );
    for bad in [
        "INSERT INTO leave_balance_policies VALUES ($1, 2027, 'half', 'full')",
        "INSERT INTO leave_balance_policies VALUES ($1, 2027, 'all', 'some')",
        "UPDATE leave_request_rules SET monday_level = 'maybe' WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET min_stretch_days = 36 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET notice_days = 366 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_to_month = 13 WHERE tenant_id = $1",
    ] {
        let refused = sqlx::query(bad).bind(DEMO_ORG_ID).execute(&pool).await;
        assert!(refused.is_err(), "{bad}");
    }
}

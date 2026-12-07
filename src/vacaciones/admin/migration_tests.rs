//! Migration 0013 on a database that stood at 0012 with data in use: the
//! seeded types get their icons, other types the default, every type stays
//! active, requests keep pointing at their type, and names that only
//! differed in case are told apart so the per-tenant index can be built.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

#[sqlx::test(migrations = false)]
async fn migration_0013_applies_on_a_populated_database_at_0012(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 12) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    // Data as 0012 allowed it: an extra type, one whose name only differs
    // from a seeded one in case, and a request on a seeded type.
    sqlx::raw_sql(
        "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) VALUES \
           ('6e65786f-0000-4000-8000-000000000001', 'mudanza', 'Mudanza', FALSE), \
           ('6e65786f-0000-4000-8000-000000000001', 'vacaciones-bis', 'VACACIONES', TRUE); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('00000000-0000-0000-0000-0000000000e1', \
                 '6e65786f-0000-4000-8000-000000000001', 'Ana', 'Ríos', 'ana@legacy.dev', \
                 'Analista', '2024-01-01'); \
         INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date) \
         SELECT tenant_id, '00000000-0000-0000-0000-0000000000e1', id, '2026-01-05', '2026-01-06' \
         FROM leave_types WHERE code = 'vacaciones';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let request_type = || async {
        sqlx::query_scalar::<_, Uuid>("SELECT leave_type_id FROM leave_requests")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = request_type().await;

    let latest = migrator.iter().find(|m| m.version == 13).expect("0013");
    sqlx::raw_sql(&latest.sql).execute(&pool).await.unwrap();

    let rows: Vec<(String, String, String, bool)> = sqlx::query_as(
        "SELECT code, name, icon, archived_at IS NULL FROM leave_types \
         WHERE tenant_id = $1 ORDER BY code",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    let expected = [
        ("enfermedad", "Enfermedad", "stethoscope"),
        ("mudanza", "Mudanza", "calendar-days"),
        ("permiso", "Permiso especial", "briefcase"),
        ("vacaciones", "Vacaciones", "tree-palm"),
        ("vacaciones-bis", "VACACIONES (2)", "calendar-days"),
    ];
    let rows: Vec<(&str, &str, &str, bool)> = rows
        .iter()
        .map(|(c, n, i, active)| (c.as_str(), n.as_str(), i.as_str(), *active))
        .collect();
    let expected: Vec<(&str, &str, &str, bool)> =
        expected.iter().map(|&(c, n, i)| (c, n, i, true)).collect();
    assert_eq!(rows, expected);
    assert_eq!(request_type().await, before, "requests keep their type");

    // From now on the index refuses a name that differs only in case.
    let duplicate =
        sqlx::query("INSERT INTO leave_types (tenant_id, code, name) VALUES ($1, 'x', 'mudanza')")
            .bind(DEMO_ORG_ID)
            .execute(&pool)
            .await;
    assert!(
        duplicate.is_err(),
        "case-insensitive unique name per tenant"
    );
}

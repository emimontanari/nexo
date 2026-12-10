//! Migration 0025 (S8 of `odd/tasks/vacaciones-cierre.md`): the approver
//! rules and their substitutes, from scratch and on a database at 0024.
//! Nothing existing changes; the new tables hold one rule per target, one
//! substitute per (approver, first day), refuse a target that disagrees
//! with the scope, a substitute whose period is backwards or who is the
//! same account, and a user of another company.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

const ADA: &str = "00000000-0000-4000-8000-0000000000a1";
const LIDIA: &str = "00000000-0000-4000-8000-0000000000e1";
const ANA: &str = "00000000-0000-4000-8000-0000000000e2";
/// The demo company, as the SQL literals above write it.
const DEMO_ORG: &str = "6e65786f-0000-4000-8000-000000000001";
const ORG_B: &str = "00000000-0000-4000-8000-0000000000b0";
const OUTSIDER: &str = "00000000-0000-4000-8000-0000000000b1";

/// Two people with their accounts, an área and another company with one of
/// its own: the fixtures of every check below.
async fn seed(pool: &sqlx::PgPool) {
    sqlx::raw_sql(&format!(
        "INSERT INTO organizations (id, name, slug) \
         VALUES ('{ORG_B}', 'Org B 0025', 'org-b-0025'); \
         INSERT INTO users (id, tenant_id, email, password_hash, role) \
         VALUES ('{ADA}', '{DEMO_ORG_ID}', 'ada@0025.dev', 'x', 'admin'), \
                ('{LIDIA}', '{DEMO_ORG_ID}', 'lidia@0025.dev', 'x', 'leader'), \
                ('{OUTSIDER}', '{ORG_B}', 'outsider@0025.dev', 'x', 'leader'); \
         INSERT INTO departments (id, tenant_id, name) \
         VALUES ('00000000-0000-4000-8000-0000000000d1', '{DEMO_ORG_ID}', 'Operaciones 0025'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, \
                                hire_date, manager_id) \
         VALUES ('{LIDIA}', '{DEMO_ORG_ID}', 'Lidia', 'Prueba', 'lidia@0025.dev', 'Líder', \
                 '2019-03-01', NULL), \
                ('{ANA}', '{DEMO_ORG_ID}', 'Ana', 'Prueba', 'ana@0025.dev', 'Analista', \
                 '2019-03-01', '{LIDIA}'), \
                ('{ORG_B}', '{ORG_B}', 'Bruno', 'Ajeno', 'bruno@0025.dev', 'Ventas', \
                 '2019-03-01', NULL); \
         UPDATE users SET employee_id = '{LIDIA}' WHERE id = '{LIDIA}'"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// A rule of `tenant` for the person `employee` (or, with an empty
/// employee, for `area`), approved by `approver`; whether it was accepted.
async fn rule(
    pool: &sqlx::PgPool,
    tenant: &str,
    employee: &str,
    area: &str,
    approver: &str,
) -> bool {
    let scope = if employee.is_empty() {
        "department"
    } else {
        "employee"
    };
    let nullable = |id: &str| {
        if id.is_empty() {
            "NULL".to_owned()
        } else {
            format!("'{id}'::uuid")
        }
    };
    sqlx::raw_sql(&format!(
        "INSERT INTO leave_approver_rules (tenant_id, scope, employee_id, department_id, \
             approver_user_id) \
         VALUES ('{tenant}', '{scope}', {}, {}, '{approver}')",
        nullable(employee),
        nullable(area)
    ))
    .execute(pool)
    .await
    .is_ok()
}

/// A substitution of `approver` by `substitute` from `from` to `to`.
async fn substitute(
    pool: &sqlx::PgPool,
    tenant: &str,
    approver: &str,
    substitute: &str,
    (from, to): (&str, &str),
) -> bool {
    sqlx::raw_sql(&format!(
        "INSERT INTO leave_approver_substitutes (tenant_id, approver_user_id, \
             substitute_user_id, from_date, to_date) \
         VALUES ('{tenant}', '{approver}', '{substitute}', '{from}', '{to}')"
    ))
    .execute(pool)
    .await
    .is_ok()
}

/// The area of the seed.
const AREA: &str = "00000000-0000-4000-8000-0000000000d1";

/// Every check the two tables enforce.
async fn check_rules(pool: &sqlx::PgPool) {
    // One rule per person, and one per área.
    assert!(rule(pool, DEMO_ORG, ANA, "", LIDIA).await, "her rule");
    assert!(
        !rule(pool, DEMO_ORG, ANA, "", ADA).await,
        "a second rule for the same person"
    );
    assert!(rule(pool, DEMO_ORG, "", AREA, LIDIA).await, "the área's");
    assert!(
        !rule(pool, DEMO_ORG, "", AREA, ADA).await,
        "a second rule for the same área"
    );
    // The target must be the one the scope names, and only that one.
    assert!(!rule(pool, DEMO_ORG, "", "", LIDIA).await, "no target");
    assert!(
        !rule(pool, DEMO_ORG, ANA, AREA, LIDIA).await,
        "a person's rule with an área"
    );
    // Another company's user is not an approver of this one.
    assert!(
        !rule(pool, DEMO_ORG, ANA, "", OUTSIDER).await,
        "an approver of another company"
    );

    // One substitution per (approver, first day), a real range and two
    // different accounts.
    assert!(substitute(pool, DEMO_ORG, LIDIA, ADA, ("2027-03-01", "2027-03-05")).await);
    assert!(
        !substitute(pool, DEMO_ORG, LIDIA, ADA, ("2027-03-01", "2027-03-02")).await,
        "the same first day"
    );
    assert!(
        substitute(pool, DEMO_ORG, LIDIA, ADA, ("2027-03-06", "2027-03-09")).await,
        "another range"
    );
    assert!(
        !substitute(pool, DEMO_ORG, LIDIA, ADA, ("2027-03-10", "2027-03-09")).await,
        "backwards"
    );
    assert!(
        !substitute(pool, DEMO_ORG, ADA, ADA, ("2027-03-10", "2027-03-11")).await,
        "the same account twice"
    );
    assert!(
        !substitute(
            pool,
            DEMO_ORG,
            LIDIA,
            OUTSIDER,
            ("2027-03-10", "2027-03-11")
        )
        .await,
        "a substitute of another company"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM leave_approver_substitutes")
            .fetch_one(pool)
            .await
            .unwrap(),
        2
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_0025_from_scratch(pool: sqlx::PgPool) {
    seed(&pool).await;
    check_rules(&pool).await;
    // Everything of the company can be decided with the rules deleted, and
    // deleting a legajo takes its rules and its substitutions with it.
    sqlx::query("DELETE FROM employees WHERE id = $1")
        .bind(Uuid::parse_str(ANA).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let rules: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_approver_rules WHERE employee_id IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rules, 0, "the person's rule went with their legajo");
}

#[sqlx::test(migrations = false)]
async fn migration_0025_over_a_database_at_0024(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 24) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    seed(&pool).await;
    // What the previous version holds, untouched by 0025.
    let before: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws('|', 'e', id, first_name, status) FROM employees ORDER BY email",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables \
         WHERE table_name IN ('leave_approver_rules', 'leave_approver_substitutes')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tables, 0, "neither table exists yet");

    let m25 = migrator.iter().find(|m| m.version == 25).expect("0025");
    sqlx::raw_sql(&m25.sql).execute(&pool).await.unwrap();

    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT concat_ws('|', 'e', id, first_name, status) FROM employees ORDER BY email"
        )
        .fetch_all(&pool)
        .await
        .unwrap(),
        before,
        "no existing row changes"
    );
    check_rules(&pool).await;
    // And it is not re-applied over a database already at 0025 by hand: the
    // migrator's own bookkeeping refuses that (the UNIQUE constraints would
    // as well), so nothing here depends on running it twice.
    assert!(
        sqlx::raw_sql(&m25.sql).execute(&pool).await.is_err(),
        "0025 does not apply twice"
    );
}

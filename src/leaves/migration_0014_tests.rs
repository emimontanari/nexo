//! Migration 0014 (S7 and S8 of `odd/tasks/vacaciones-periodo-lct.md`) on a
//! database that stood at 0013 with data in use, and from scratch.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

/// `(status, approver_id, decided_at, cancelled_by, cancelled_at)`.
type Trail = (
    String,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
);

async fn trails(pool: &sqlx::PgPool) -> Vec<Trail> {
    sqlx::query_as(
        "SELECT status, approver_id, decided_at, cancelled_by, cancelled_at \
         FROM leave_requests ORDER BY start_date",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

fn moment(text: &str) -> Option<DateTime<Utc>> {
    Some(text.parse().unwrap())
}

#[sqlx::test(migrations = false)]
async fn migration_0014_moves_the_cancellations_of_a_database_at_0013(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 13) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    // As 0012 stored them: the canceller in approver_id / decided_at.
    let user = Uuid::parse_str("00000000-0000-0000-0000-0000000000a1").unwrap();
    sqlx::raw_sql(&format!(
        "INSERT INTO users (id, tenant_id, email, password_hash, role) \
         VALUES ('{user}', '{DEMO_ORG_ID}', 'ada@legacy.dev', 'x', 'admin'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('00000000-0000-0000-0000-0000000000e1', '{DEMO_ORG_ID}', 'Ana', 'Ríos', \
                 'ana@legacy.dev', 'Analista', '2019-03-01'); \
         INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date, \
                                     status, approver_id, decided_at) \
         SELECT tenant_id, '00000000-0000-0000-0000-0000000000e1', id, d::date, d::date, s, a, t \
         FROM leave_types, (VALUES \
             ('2026-01-05', 'cancelled', '{user}'::uuid, '2026-01-02 10:00:00+00'::timestamptz), \
             ('2026-02-02', 'approved', '{user}'::uuid, '2026-01-20 09:00:00+00'::timestamptz), \
             ('2026-03-02', 'rejected', '{user}'::uuid, '2026-02-20 09:00:00+00'::timestamptz), \
             ('2026-04-06', 'pending', NULL, NULL)) AS r(d, s, a, t) \
         WHERE code = 'vacaciones';"
    ))
    .execute(&pool)
    .await
    .unwrap();

    let m14 = migrator.iter().find(|m| m.version == 14).expect("0014");
    sqlx::raw_sql(&m14.sql).execute(&pool).await.unwrap();

    let cancelled = (
        "cancelled".to_owned(),
        None,
        None,
        Some(user),
        moment("2026-01-02T10:00:00Z"),
    );
    let approved = (
        "approved".to_owned(),
        Some(user),
        moment("2026-01-20T09:00:00Z"),
        None,
        None,
    );
    let rejected = (
        "rejected".to_owned(),
        Some(user),
        moment("2026-02-20T09:00:00Z"),
        None,
        None,
    );
    let pending = ("pending".to_owned(), None, None, None, None);
    assert_eq!(
        trails(&pool).await,
        [cancelled, approved, rejected, pending]
    );
    // No opening balance is made up.
    let openings: Vec<i32> = sqlx::query_scalar("SELECT opening_leave_days FROM employees")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(openings, [0]);
}

#[sqlx::test(migrations = "./migrations")]
async fn from_scratch_the_new_columns_hold_their_rules(pool: sqlx::PgPool) {
    let ana: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Ríos', 'ana@nexo.dev', 'Analista', '2019-03-01') \
         RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let opening: i32 = sqlx::query_scalar("SELECT opening_leave_days FROM employees WHERE id = $1")
        .bind(ana)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(opening, 0);
    let negative = sqlx::query("UPDATE employees SET opening_leave_days = -1 WHERE id = $1")
        .bind(ana)
        .execute(&pool)
        .await;
    assert!(negative.is_err(), "never negative");
    // cancelled_by names a user.
    let unknown = sqlx::query(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date, \
                                     status, cancelled_by, cancelled_at) \
         SELECT $1, $2, id, '2026-01-05', '2026-01-05', 'cancelled', $3, now() \
         FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    )
    .bind(DEMO_ORG_ID)
    .bind(ana)
    .bind(Uuid::new_v4())
    .execute(&pool)
    .await;
    assert!(unknown.is_err(), "cancelled_by references users");
}

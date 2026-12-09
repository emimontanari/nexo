//! Migration 0022 (S4, S5 of `odd/tasks/vacaciones-cierre.md`) on a
//! database at 0021 with requests of every status, and from scratch: no
//! existing row changes (a rejection keeps no reason), the new status and
//! columns are in, and the CHECKs refuse a reason out of range and a
//! partial annulment trail.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

const ADA: &str = "00000000-0000-0000-0000-0000000000a1";
const ANA: &str = "00000000-0000-0000-0000-0000000000e1";

/// An admin user and Ana's legajo in the demo company.
async fn seed_people(pool: &sqlx::PgPool) {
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
}

/// Inserts one of Ana's requests on `start..=end` with `status` and the
/// extra `columns = values` (SQL literals); whether it was accepted.
async fn insert(
    pool: &sqlx::PgPool,
    (start, end): (&str, &str),
    status: &str,
    extra: &str,
) -> bool {
    let (columns, values) = extra.split_once('|').unwrap_or(("", ""));
    sqlx::raw_sql(&format!(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, \
             end_date, status{columns}) \
         SELECT tenant_id, '{ANA}', id, '{start}', '{end}', '{status}'{values} \
         FROM leave_types WHERE tenant_id = '{DEMO_ORG_ID}' AND code = 'vacaciones'"
    ))
    .execute(pool)
    .await
    .is_ok()
}

/// Every stored request as JSON text, by start date.
async fn rows(pool: &sqlx::PgPool, without: &str) -> Vec<String> {
    sqlx::query_scalar(&format!(
        "SELECT (to_jsonb(lr){without})::text FROM leave_requests lr ORDER BY start_date"
    ))
    .fetch_all(pool)
    .await
    .unwrap()
}

/// What the constraints accept and refuse once 0022 is in.
async fn check_rules(pool: &sqlx::PgPool) {
    let trail = |reason: &str| {
        format!(", annulled_by, annulled_at, annulment_reason|, '{ADA}'::uuid, now(), '{reason}'")
    };
    // The new status, with its trail of three.
    assert!(
        insert(
            pool,
            ("2027-05-01", "2027-05-02"),
            "annulled",
            &trail("Error de carga")
        )
        .await
    );
    // An annulled request frees its days: a new one on them is accepted.
    assert!(insert(pool, ("2027-05-01", "2027-05-02"), "pending", "").await);
    // A partial trail is refused, whatever is missing.
    for partial in [
        format!(", annulled_by|, '{ADA}'::uuid"),
        ", annulled_at|, now()".to_owned(),
        ", annulment_reason|, 'x'".to_owned(),
        format!(", annulled_by, annulled_at|, '{ADA}'::uuid, now()"),
        ", annulled_at, annulment_reason|, now(), 'x'".to_owned(),
    ] {
        assert!(
            !insert(pool, ("2027-06-01", "2027-06-01"), "annulled", &partial).await,
            "{partial}"
        );
    }
    // The annulment's reason: 1 to 300 characters.
    assert!(
        insert(
            pool,
            ("2027-06-02", "2027-06-02"),
            "annulled",
            &trail(&"ñ".repeat(300))
        )
        .await
    );
    assert!(
        !insert(
            pool,
            ("2027-06-03", "2027-06-03"),
            "annulled",
            &trail(&"ñ".repeat(301))
        )
        .await
    );
    assert!(!insert(pool, ("2027-06-04", "2027-06-04"), "annulled", &trail("")).await);
    // The rejection's reason: none, or 1 to 300 characters.
    let reason = |text: &str| format!(", rejection_reason|, '{text}'");
    assert!(insert(pool, ("2027-07-01", "2027-07-01"), "rejected", "").await);
    assert!(
        insert(
            pool,
            ("2027-07-02", "2027-07-02"),
            "rejected",
            &reason(&"ñ".repeat(300))
        )
        .await
    );
    assert!(
        !insert(
            pool,
            ("2027-07-03", "2027-07-03"),
            "rejected",
            &reason(&"ñ".repeat(301))
        )
        .await
    );
    assert!(!insert(pool, ("2027-07-04", "2027-07-04"), "rejected", &reason("")).await);
    // Any other status is still refused.
    assert!(!insert(pool, ("2027-08-01", "2027-08-01"), "anulada", "").await);
}

#[sqlx::test(migrations = false)]
async fn migration_0022_keeps_every_row_of_a_database_at_0021(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 21) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    seed_people(&pool).await;
    let approved = format!(", approver_id, decided_at|, '{ADA}'::uuid, now()");
    for (days, status, extra) in [
        (("2027-01-04", "2027-01-08"), "approved", approved.as_str()),
        (("2027-02-01", "2027-02-01"), "pending", ""),
        (("2027-01-05", "2027-01-05"), "rejected", approved.as_str()),
        (("2027-01-06", "2027-01-06"), "cancelled", ""),
    ] {
        assert!(insert(&pool, days, status, extra).await, "{status}");
    }
    let before = rows(&pool, "").await;
    let m22 = migrator.iter().find(|m| m.version == 22).expect("0022");
    sqlx::raw_sql(&m22.sql).execute(&pool).await.unwrap();

    // Every row as it was, the four new columns empty.
    let new_columns = " - 'rejection_reason' - 'annulled_by' - 'annulled_at' - 'annulment_reason'";
    assert_eq!(rows(&pool, new_columns).await, before);
    let filled: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_requests WHERE rejection_reason IS NOT NULL \
            OR annulled_by IS NOT NULL OR annulled_at IS NOT NULL OR annulment_reason IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(filled, 0, "no reason nor annulment is made up");
    check_rules(&pool).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_0022_from_scratch_holds_its_rules(pool: sqlx::PgPool) {
    seed_people(&pool).await;
    check_rules(&pool).await;
    let ada = Uuid::parse_str(ADA).unwrap();
    let annulled: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT status, annulled_by FROM leave_requests WHERE status = 'annulled' \
         ORDER BY start_date",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        annulled,
        vec![
            ("annulled".to_owned(), Some(ada)),
            ("annulled".to_owned(), Some(ada)),
        ]
    );
}

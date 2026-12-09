//! Migration 0020 (S1–S3 of `odd/tasks/vacaciones-cierre.md`) on a
//! database at 0019 with overlapping requests and with a comment longer
//! than the limit, and from scratch: the overlaps are resolved without
//! losing a row, a longer comment is clamped instead of blocking the
//! deploy, then the exclusion constraint, the comment CHECK and
//! `created_by` hold.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

const ADA: &str = "00000000-0000-0000-0000-0000000000a1";
const ANA: &str = "00000000-0000-0000-0000-0000000000e1";
const BETO: &str = "00000000-0000-0000-0000-0000000000e2";
const ORG_B: &str = "00000000-0000-0000-0000-0000000000b0";

/// `(label, employee, tenant, start, end, status, created, exception)`.
type Seed = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    bool,
);

/// The rows of the seed. A tie of `created_at` is broken by the id, which
/// follows the order of this list.
fn rows() -> Vec<Seed> {
    let demo = "demo";
    vec![
        // Ana: A1 first; A2 shares days with it; A3 only with A2.
        (
            "a1",
            ANA,
            demo,
            "2027-01-04",
            "2027-01-10",
            "approved",
            "2026-11-01 10:00",
            false,
        ),
        (
            "a2",
            ANA,
            demo,
            "2027-01-08",
            "2027-01-12",
            "approved",
            "2026-11-02 10:00",
            false,
        ),
        (
            "a3",
            ANA,
            demo,
            "2027-01-12",
            "2027-01-14",
            "pending",
            "2026-11-03 10:00",
            false,
        ),
        // The day after A3: no shared day, an exception kept as it is.
        (
            "a4",
            ANA,
            demo,
            "2027-01-15",
            "2027-01-15",
            "pending",
            "2026-11-04 10:00",
            true,
        ),
        // Rejected and cancelled ones never count.
        (
            "a5",
            ANA,
            demo,
            "2027-01-05",
            "2027-01-06",
            "rejected",
            "2026-10-01 10:00",
            false,
        ),
        (
            "a6",
            ANA,
            demo,
            "2027-01-04",
            "2027-01-04",
            "cancelled",
            "2026-10-01 10:00",
            false,
        ),
        // Same moment, same days: the lower id stays.
        (
            "a7",
            ANA,
            demo,
            "2027-02-01",
            "2027-02-02",
            "pending",
            "2026-11-05 10:00",
            false,
        ),
        (
            "a8",
            ANA,
            demo,
            "2027-02-01",
            "2027-02-02",
            "pending",
            "2026-11-05 10:00",
            false,
        ),
        // Another person, and Ana's legajo in another company.
        (
            "b1",
            BETO,
            demo,
            "2027-01-04",
            "2027-01-10",
            "pending",
            "2026-11-06 10:00",
            false,
        ),
        (
            "o1",
            ANA,
            "b",
            "2027-01-04",
            "2027-01-10",
            "approved",
            "2026-11-07 10:00",
            false,
        ),
    ]
}

fn id_of(index: usize) -> Uuid {
    Uuid::parse_str(&format!("00000000-0000-0000-0000-00000000c{index:03}")).unwrap()
}

async fn seed(pool: &sqlx::PgPool) {
    sqlx::raw_sql(&format!(
        "INSERT INTO organizations (id, name, slug) VALUES ('{ORG_B}', 'Org B', 'org-b'); \
         INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
         VALUES ('{ORG_B}', 'vacaciones', 'Vacaciones B', TRUE); \
         INSERT INTO users (id, tenant_id, email, password_hash, role) \
         VALUES ('{ADA}', '{DEMO_ORG_ID}', 'ada@legacy.dev', 'x', 'admin'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('{ANA}', '{DEMO_ORG_ID}', 'Ana', 'Ríos', 'ana@legacy.dev', 'Analista', \
                 '2019-03-01'), \
                ('{BETO}', '{DEMO_ORG_ID}', 'Beto', 'Soto', 'beto@legacy.dev', 'Analista', \
                 '2019-03-01');"
    ))
    .execute(pool)
    .await
    .unwrap();
    for (index, (label, employee, tenant, start, end, status, created, exception)) in
        rows().into_iter().enumerate()
    {
        let tenant = if tenant == "b" {
            Uuid::parse_str(ORG_B).unwrap()
        } else {
            DEMO_ORG_ID
        };
        sqlx::query(
            "INSERT INTO leave_requests (id, tenant_id, employee_id, leave_type_id, start_date, \
                 end_date, status, reason, created_at, approver_id, decided_at, \
                 exception_reason, exception_by, exception_at) \
             SELECT $1, $2, $3::uuid, id, $4::date, $5::date, $6, $7, $8::timestamptz, \
                    CASE WHEN $6 = 'approved' THEN $9::uuid END, \
                    CASE WHEN $6 = 'approved' THEN now() END, \
                    CASE WHEN $10 THEN 'Excepción' END, CASE WHEN $10 THEN $9::uuid END, \
                    CASE WHEN $10 THEN now() END \
             FROM leave_types WHERE tenant_id = $2 AND code = 'vacaciones'",
        )
        .bind(id_of(index))
        .bind(tenant)
        .bind(employee)
        .bind(start)
        .bind(end)
        .bind(status)
        .bind(format!("Comentario {label}"))
        .bind(format!("{created}:00+00"))
        .bind(ADA)
        .bind(exception)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// `(label, status, reason, approver kept, cancelled_at set, cancelled_by,
/// created_by)` of every seeded row, in seed order.
type After = (
    String,
    String,
    String,
    bool,
    bool,
    Option<Uuid>,
    Option<Uuid>,
);

async fn after(pool: &sqlx::PgPool) -> Vec<After> {
    let mut out = Vec::new();
    for (index, (label, ..)) in rows().into_iter().enumerate() {
        let (status, reason, approver, cancelled_at, cancelled_by, created_by): (
            String,
            String,
            Option<Uuid>,
            bool,
            Option<Uuid>,
            Option<Uuid>,
        ) = sqlx::query_as(
            "SELECT status, reason, approver_id, cancelled_at IS NOT NULL, cancelled_by, \
                    created_by \
             FROM leave_requests WHERE id = $1",
        )
        .bind(id_of(index))
        .fetch_one(pool)
        .await
        .unwrap();
        out.push((
            label.to_owned(),
            status,
            reason,
            approver.is_some(),
            cancelled_at,
            cancelled_by,
            created_by,
        ));
    }
    out
}

/// Inserts a request of Ana's in the demo company; whether it was accepted.
async fn insert(pool: &sqlx::PgPool, start: &str, end: &str, status: &str, reason: &str) -> bool {
    sqlx::query(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, \
             end_date, status, reason) \
         SELECT tenant_id, $1::uuid, id, $2::date, $3::date, $4, $5 FROM leave_types \
         WHERE tenant_id = $6 AND code = 'vacaciones'",
    )
    .bind(ANA)
    .bind(start)
    .bind(end)
    .bind(status)
    .bind(reason)
    .bind(DEMO_ORG_ID)
    .execute(pool)
    .await
    .is_ok()
}

/// What the constraints accept and refuse once 0020 is in.
async fn check_rules(pool: &sqlx::PgPool) {
    // Shares the 10/1 with A1 (approved): refused, pending or approved.
    assert!(!insert(pool, "2027-01-10", "2027-01-11", "pending", "x").await);
    assert!(!insert(pool, "2027-01-01", "2027-01-31", "approved", "x").await);
    // Rejected or cancelled never collide.
    assert!(insert(pool, "2027-01-04", "2027-01-10", "rejected", "x").await);
    assert!(insert(pool, "2027-01-04", "2027-01-10", "cancelled", "x").await);
    // The day after A4 (kept): free.
    assert!(insert(pool, "2027-01-16", "2027-01-16", "pending", "x").await);
    // The comment: 250 characters fit, 251 do not.
    assert!(
        insert(
            pool,
            "2027-03-01",
            "2027-03-01",
            "pending",
            &"ñ".repeat(250)
        )
        .await
    );
    assert!(
        !insert(
            pool,
            "2027-03-02",
            "2027-03-02",
            "pending",
            &"ñ".repeat(251)
        )
        .await
    );
}

async fn count(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn migration_0020_resolves_the_overlaps_of_a_database_at_0019(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 19) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    seed(&pool).await;
    let seeded = count(&pool).await;
    let m20 = migrator.iter().find(|m| m.version == 20).expect("0020");
    sqlx::raw_sql(&m20.sql).execute(&pool).await.unwrap();

    assert_eq!(count(&pool).await, seeded, "no row is lost");
    let ada = Some(Uuid::parse_str(ADA).unwrap());
    let row = |label: &str, status: &str, approver: bool, cancelled: bool, by: Option<Uuid>| {
        (
            label.to_owned(),
            status.to_owned(),
            format!("Comentario {label}"),
            approver,
            cancelled,
            None,
            by,
        )
    };
    assert_eq!(
        after(&pool).await,
        vec![
            row("a1", "approved", true, false, None),
            // Cancelled by the migration: the approver and the comment stay.
            row("a2", "cancelled", true, true, None),
            row("a3", "cancelled", false, true, None),
            // RR.HH.'s exception: its author is who loaded it.
            row("a4", "pending", false, false, ada),
            row("a5", "rejected", false, false, None),
            // Seeded as cancelled without a moment: left alone.
            row("a6", "cancelled", false, false, None),
            row("a7", "pending", false, false, None),
            row("a8", "cancelled", false, true, None),
            row("b1", "pending", false, false, None),
            row("o1", "approved", true, false, None),
        ]
    );
    check_rules(&pool).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_0020_from_scratch(pool: sqlx::PgPool) {
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint \
         WHERE conname IN ('leave_requests_no_overlap', 'leave_requests_reason_length') \
         ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        kinds,
        ["leave_requests_no_overlap", "leave_requests_reason_length"]
    );
    sqlx::raw_sql(&format!(
        "INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('{ANA}', '{DEMO_ORG_ID}', 'Ana', 'Ríos', 'ana@legacy.dev', 'Analista', \
                 '2019-03-01');"
    ))
    .execute(&pool)
    .await
    .unwrap();
    assert!(insert(&pool, "2027-01-04", "2027-01-10", "approved", "x").await);
    let created_by: Option<Uuid> =
        sqlx::query_scalar("SELECT created_by FROM leave_requests LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(created_by, None, "no author unless the server sets it");
    check_rules(&pool).await;
}

/// The old server only trimmed the comment, so a database at 0019 can hold
/// one longer than 250 characters; 0020 clamps it instead of aborting.
#[sqlx::test(migrations = false)]
async fn migration_0020_truncates_a_comment_longer_than_250(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 19) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    sqlx::raw_sql(&format!(
        "INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('{ANA}', '{DEMO_ORG_ID}', 'Ana', 'Ríos', 'ana@legacy.dev', 'Analista', \
                 '2019-03-01');"
    ))
    .execute(&pool)
    .await
    .unwrap();
    // 300 characters, not bytes: the limit counts characters.
    let comment = "ñ".repeat(300);
    let id = id_of(0);
    sqlx::query(
        "INSERT INTO leave_requests (id, tenant_id, employee_id, leave_type_id, start_date, \
             end_date, status, reason, created_at) \
         SELECT $1, $2, $3::uuid, id, '2027-01-04'::date, '2027-01-06'::date, 'pending', $4, \
                '2026-12-01 09:00+00'::timestamptz \
         FROM leave_types WHERE tenant_id = $2 AND code = 'vacaciones'",
    )
    .bind(id)
    .bind(DEMO_ORG_ID)
    .bind(ANA)
    .bind(&comment)
    .execute(&pool)
    .await
    .unwrap();

    let m20 = migrator.iter().find(|m| m.version == 20).expect("0020");
    sqlx::raw_sql(&m20.sql)
        .execute(&pool)
        .await
        .expect("0020 applies over a comment longer than the limit");

    let (status, reason, start, end, created, approver, cancelled, author): (
        String,
        String,
        String,
        String,
        bool,
        Option<Uuid>,
        bool,
        Option<Uuid>,
    ) = sqlx::query_as(
        "SELECT status, reason, start_date::text, end_date::text, \
                created_at = '2026-12-01 09:00+00'::timestamptz, approver_id, \
                cancelled_at IS NOT NULL, created_by \
         FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        reason.chars().count(),
        250,
        "the comment is clamped: {reason}"
    );
    assert!(
        comment.starts_with(&reason),
        "the clamp keeps a prefix, nothing else is rewritten"
    );
    assert_eq!(
        (status.as_str(), start.as_str(), end.as_str()),
        ("pending", "2027-01-04", "2027-01-06"),
        "the row is otherwise untouched"
    );
    assert!(created, "the creation moment is untouched");
    assert_eq!(approver, None, "no approver is invented");
    assert!(!cancelled, "the request stays pending");
    assert_eq!(author, None, "no author is invented");
    assert_eq!(count(&pool).await, 1, "no row is lost");

    // The CHECK is in force for new rows from the end of the migration on.
    assert!(
        !insert(
            &pool,
            "2027-03-02",
            "2027-03-02",
            "pending",
            &"ñ".repeat(251)
        )
        .await
    );
}

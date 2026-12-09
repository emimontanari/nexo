//! Migration 0024 (S4, S5 of `odd/tasks/vacaciones-cierre.md`): the trail
//! of a rejection and of an annulment tied to the status that carries it,
//! from scratch and on a database at 0023 with rows written around the app.

use crate::tenant::DEMO_ORG_ID;

const ADA: &str = "00000000-0000-0000-0000-0000000000a1";
const ANA: &str = "00000000-0000-0000-0000-0000000000e1";

/// The three columns of an annulment's trail.
const TRAIL: &str = ", annulled_by, annulled_at, annulment_reason";

/// A user of the demo company (the annuller) and a legajo, at a database
/// where 0022 already added the trail's columns.
async fn seed(pool: &sqlx::PgPool) {
    sqlx::raw_sql(&format!(
        "INSERT INTO users (id, tenant_id, email, password_hash, role) \
           VALUES ('{ADA}', '{DEMO_ORG_ID}', 'ada@legacy.dev', 'x', 'admin'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
           VALUES ('{ANA}', '{DEMO_ORG_ID}', 'Ana', 'Prueba', 'ana@legacy.dev', 'Analista', \
                   '2015-01-01');"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// Inserts a request of the demo company's vacation type on `day` of 2030
/// (a fixed date, never the current year's rules) with `status` and the
/// extra columns `cols`/`vals`; whether the database accepted it.
async fn insert(
    pool: &sqlx::PgPool,
    day: u32,
    status: &str,
    cols: &str,
    vals: &str,
) -> Result<(), sqlx::Error> {
    let date = format!("2030-06-{day:02}");
    sqlx::raw_sql(&format!(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status{cols}) \
         SELECT tenant_id, '{ANA}', id, '{date}', '{date}', '{status}'{vals} FROM leave_types \
         WHERE tenant_id = '{DEMO_ORG_ID}' AND code = 'vacaciones'"
    ))
    .execute(pool)
    .await
    .map(|_| ())
}

/// The stored reasons of the request inserted on `day` of 2030.
async fn stored(pool: &sqlx::PgPool, day: u32) -> (Option<String>, Option<String>) {
    let date = chrono::NaiveDate::from_ymd_opt(2030, 6, day).unwrap();
    sqlx::query_as(
        "SELECT rejection_reason, annulment_reason FROM leave_requests WHERE start_date = $1",
    )
    .bind(date)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A complete annulment trail: who, when, why.
fn trail_values(reason: &str) -> String {
    format!(", '{ADA}', now(), '{reason}'")
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_0024_ties_the_trail_to_the_status_from_scratch(pool: sqlx::PgPool) {
    seed(&pool).await;

    // A rejection without a reason stays valid: the ones stored before S4
    // asked for one have none.
    assert!(insert(&pool, 1, "rejected", "", "").await.is_ok());
    // A reason only on a rejected request.
    for (day, status) in [(2, "pending"), (3, "approved"), (4, "cancelled")] {
        let result = insert(&pool, day, status, ", rejection_reason", ", 'r'").await;
        assert!(result.is_err(), "a rejection reason on {status}");
    }
    // A stored reason says something once trimmed.
    for (day, reason) in [(5, "   "), (6, "\t")] {
        let result = insert(
            &pool,
            6 + day,
            "rejected",
            ", rejection_reason",
            &format!(", '{reason}'"),
        )
        .await;
        assert!(result.is_err(), "blank rejection reason {reason:?}");
    }
    // Spaces around it are not blankness: the app trims, the database does
    // not refuse it.
    assert!(
        insert(&pool, 8, "rejected", ", rejection_reason", ", ' motivo '")
            .await
            .is_ok()
    );

    // The annulled status and its trail go together, both ways.
    assert!(insert(&pool, 9, "annulled", "", "").await.is_err());
    assert!(insert(
        &pool,
        10,
        "annulled",
        ", annulled_by, annulled_at",
        &format!(", '{ADA}', now()")
    )
    .await
    .is_err());
    assert!(
        insert(&pool, 11, "annulled", TRAIL, &trail_values("motivo"))
            .await
            .is_ok()
    );
    for (day, status) in [
        (12, "pending"),
        (13, "approved"),
        (14, "rejected"),
        (15, "cancelled"),
    ] {
        let result = insert(&pool, day, status, TRAIL, &trail_values("motivo")).await;
        assert!(result.is_err(), "an annulment's trail on {status}");
    }
    // A blank annulment reason says nothing.
    for (day, reason) in [(16, "   "), (17, "\t")] {
        let result = insert(&pool, day, "annulled", TRAIL, &trail_values(reason)).await;
        assert!(result.is_err(), "blank annulment reason {reason:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn migration_0024_never_fails_on_a_populated_0023(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 23) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    seed(&pool).await;

    // The rows a database written around the app can hold at 0023: a
    // rejection stored before S4 (no reason), reasons with spaces around
    // them, a reason of only spaces, and the two shapes the new CHECKs tie
    // to a status (a rejection reason on an approved request, an
    // annulment's trail on a pending one).
    assert!(insert(&pool, 1, "rejected", "", "").await.is_ok());
    assert!(
        insert(&pool, 2, "rejected", ", rejection_reason", ", '  viejo  '")
            .await
            .is_ok()
    );
    assert!(
        insert(&pool, 3, "annulled", TRAIL, &trail_values("  motivo  "))
            .await
            .is_ok()
    );
    assert!(insert(&pool, 4, "annulled", TRAIL, &trail_values("   "))
        .await
        .is_ok());
    assert!(
        insert(&pool, 5, "approved", ", rejection_reason", ", 'raro'")
            .await
            .is_ok()
    );
    assert!(insert(&pool, 6, "pending", TRAIL, &trail_values("raro"))
        .await
        .is_ok());
    let count = || {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM leave_requests")
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let before = count().await;

    // The migration lands on that data: nothing is refused.
    let m24 = migrator.iter().find(|m| m.version == 24).expect("0024");
    sqlx::raw_sql(&m24.sql)
        .execute(&pool)
        .await
        .unwrap_or_else(|e| panic!("migration 0024 failed on legacy rows: {e}"));

    // Every row is still there; the reasons with spaces around them are
    // trimmed, and a reason of only spaces is left as it was (trimming it
    // would leave nothing, and the row is not ours to rewrite).
    assert_eq!(count().await, before);
    assert_eq!(
        stored(&pool, 1).await,
        (None, None),
        "a rejection without a reason stays valid"
    );
    assert_eq!(stored(&pool, 2).await.0.as_deref(), Some("viejo"));
    assert_eq!(stored(&pool, 3).await.1.as_deref(), Some("motivo"));
    assert_eq!(stored(&pool, 4).await.1.as_deref(), Some("   "));
    assert_eq!(stored(&pool, 5).await.0.as_deref(), Some("raro"));
    assert_eq!(stored(&pool, 6).await.1.as_deref(), Some("raro"));

    // From now on every write must comply, also on this database: the
    // legacy rejection (no reason) can still be updated, and the shapes the
    // new CHECKs forbid are refused.
    let date = chrono::NaiveDate::from_ymd_opt(2030, 6, 1).unwrap();
    assert!(
        sqlx::query("UPDATE leave_requests SET end_date = $2 WHERE start_date = $1")
            .bind(date)
            .bind(date)
            .execute(&pool)
            .await
            .is_ok()
    );
    assert!(insert(&pool, 10, "rejected", "", "").await.is_ok());
    for (day, status, cols, vals) in [
        (11, "pending", ", rejection_reason", ", 'r'".to_owned()),
        (12, "rejected", ", rejection_reason", ", '   '".to_owned()),
        (13, "annulled", "", String::new()),
        (14, "approved", TRAIL, trail_values("r")),
    ] {
        let vals = if vals.is_empty() {
            trail_values("r")
        } else {
            vals
        };
        let result = insert(&pool, day, status, cols, &vals).await;
        assert!(result.is_err(), "{status} {cols}");
    }
}

/// The constraint names and their `NOT VALID` (the migration never fails on
/// existing rows, and says which rule a new write broke).
#[test]
fn migration_0024_names_its_constraints_and_tolerates_legacy_rows() {
    let sql = include_str!("../../migrations/0024_leave_trail_checks.sql");
    for name in [
        "leave_requests_rejection_reason_only_rejected",
        "leave_requests_rejection_reason_not_blank",
        "leave_requests_annulment_follows_status",
        "leave_requests_annulment_reason_not_blank",
    ] {
        assert!(sql.contains(name), "{name}");
    }
    assert_eq!(sql.matches(") NOT VALID;").count(), 4, "{sql}");
}

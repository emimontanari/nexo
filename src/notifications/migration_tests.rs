//! Migration 0023 (S7 of `odd/tasks/vacaciones-cierre.md`) on a database
//! at 0022 with users of two companies, and from scratch: no existing row
//! changes, and the table refuses a recipient of another company, a link
//! outside the app and a blank title; deleting the account deletes its
//! notifications.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

const ADA: &str = "00000000-0000-0000-0000-0000000000a1";
const BRUNO: &str = "00000000-0000-0000-0000-0000000000b1";
const ORG_B: &str = "00000000-0000-0000-0000-00000000000b";

async fn seed_users(pool: &sqlx::PgPool) {
    sqlx::raw_sql(&format!(
        "INSERT INTO organizations (id, name, slug) VALUES ('{ORG_B}', 'Org B', 'org-b'); \
         INSERT INTO users (id, tenant_id, email, password_hash, role) VALUES \
             ('{ADA}', '{DEMO_ORG_ID}', 'ada@legacy.dev', 'x', 'admin'), \
             ('{BRUNO}', '{ORG_B}', 'bruno@legacy.dev', 'x', 'employee');"
    ))
    .execute(pool)
    .await
    .unwrap();
}

/// Inserts a notification of `tenant` for `user` with `title` and `link`;
/// whether it was accepted.
async fn insert(pool: &sqlx::PgPool, tenant: &str, user: &str, title: &str, link: &str) -> bool {
    sqlx::query(
        "INSERT INTO notifications (tenant_id, user_id, kind, title, body, link) \
         VALUES ($1::uuid, $2::uuid, 'test', $3, '', $4)",
    )
    .bind(tenant)
    .bind(user)
    .bind(title)
    .bind(link)
    .execute(pool)
    .await
    .is_ok()
}

async fn check_rules(pool: &sqlx::PgPool) {
    let demo = DEMO_ORG_ID.to_string();
    assert!(insert(pool, &demo, ADA, "Hola", "/panel/vacaciones").await);
    // Bruno is not of the demo company, nor Ada of Org B.
    assert!(!insert(pool, &demo, BRUNO, "Hola", "/panel").await);
    assert!(!insert(pool, ORG_B, ADA, "Hola", "/panel").await);
    assert!(insert(pool, ORG_B, BRUNO, "Hola", "/panel").await);
    for link in [
        "",
        "https://x.test",
        "//x.test",
        "/\\x.test",
        "javascript:alert(1)",
    ] {
        assert!(!insert(pool, &demo, ADA, "Hola", link).await, "{link}");
    }
    assert!(!insert(pool, &demo, ADA, "", "/panel").await);
    // New ones are unread, ordered by `seq`.
    let unread: Vec<(bool, i64)> =
        sqlx::query_as("SELECT read_at IS NULL, seq FROM notifications ORDER BY seq")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(unread.len(), 2);
    assert!(unread.iter().all(|(unread, _)| *unread) && unread[0].1 < unread[1].1);
    // Deleting the account deletes its notifications.
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(Uuid::parse_str(BRUNO).unwrap())
        .execute(pool)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notifications")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

async fn users(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT to_jsonb(u)::text FROM users u ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn migration_0023_on_a_database_at_0022(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 22) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    seed_users(&pool).await;
    let before = users(&pool).await;
    let m23 = migrator.iter().find(|m| m.version == 23).expect("0023");
    sqlx::raw_sql(&m23.sql).execute(&pool).await.unwrap();
    assert_eq!(users(&pool).await, before);
    check_rules(&pool).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn migration_0023_from_scratch_holds_its_rules(pool: sqlx::PgPool) {
    seed_users(&pool).await;
    check_rules(&pool).await;
}

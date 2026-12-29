//! Migration 0053 (T6 of `odd/tasks/muro-interaccion.md`): the publications
//! of a database at 0052 are numbered in the order they were read in,
//! nothing else of them changes, and whatever is published later goes above
//! them, whatever its date.

use uuid::Uuid;

use super::migration_0049_tests::migrate;

/// The id that ends in the hexadecimal `suffix`.
fn id(suffix: u128) -> Uuid {
    Uuid::from_u128(suffix)
}

async fn run(pool: &sqlx::PgPool, sql: &str) {
    sqlx::raw_sql(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Two companies with a person each.
async fn people(pool: &sqlx::PgPool) {
    for (company, slug, person) in [(0x0a, "a", 0xa1), (0x0b, "b", 0xb1)] {
        run(
            pool,
            &format!(
                "INSERT INTO organizations (id, name, slug) VALUES ('{0}', '{slug}', '{slug}'); \
                 INSERT INTO employees \
                     (id, tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ('{1}', '{0}', 'Ana', 'Ríos', 'ana@{slug}.test', '', '2024-03-01');",
                id(company),
                id(person)
            ),
        )
        .await;
    }
}

/// Publishes `post`, dated on that day of January.
async fn publish(pool: &sqlx::PgPool, post: u128, b: bool, kind: &str, pinned: bool, day: u32) {
    let (company, author) = if b { (0x0b, 0xb1) } else { (0x0a, 0xa1) };
    let pin = if pinned {
        "nextval('posts_pin_seq')"
    } else {
        "NULL"
    };
    run(
        pool,
        &format!(
            "INSERT INTO posts \
                 (id, tenant_id, author_id, kind, body, pinned, pin_seq, created_at) \
             VALUES ('{}', '{}', '{}', '{kind}', 'Hola', {pinned}, {pin}, '2026-01-0{day} 10:00')",
            id(post),
            id(company),
            id(author)
        ),
    )
    .await;
}

async fn rows(pool: &sqlx::PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

/// Every publication, the last one first.
async fn order(pool: &sqlx::PgPool) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM posts ORDER BY seq DESC")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn migration_0053_keeps_the_order_of_the_publications(pool: sqlx::PgPool) {
    migrate(&pool, 1, 52).await;
    people(&pool).await;
    // Not inserted in the order of their dates, and two of the same instant.
    publish(&pool, 0x13, false, "post", false, 2).await;
    publish(&pool, 0x11, false, "news", true, 5).await;
    publish(&pool, 0x14, false, "post", false, 7).await;
    publish(&pool, 0x12, false, "news", false, 5).await;
    publish(&pool, 0x15, true, "post", false, 4).await;
    publish(&pool, 0x16, false, "post", true, 1).await;
    let before = rows(&pool, "SELECT to_jsonb(p)::text FROM posts p ORDER BY id").await;

    migrate(&pool, 53, 53).await;

    let after = "SELECT (to_jsonb(p) - 'seq')::text FROM posts p ORDER BY id";
    assert_eq!(rows(&pool, after).await, before);
    // The newest first, as they were read; of one instant, the highest id.
    let expected = [0x14, 0x12, 0x11, 0x15, 0x13, 0x16].map(id);
    assert_eq!(order(&pool).await, expected);
    let (kind, nullable): (String, String) = sqlx::query_as(
        "SELECT data_type, is_nullable FROM information_schema.columns \
         WHERE table_name = 'posts' AND column_name = 'seq'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((kind.as_str(), nullable.as_str()), ("bigint", "NO"));

    // The next one goes first, whatever its date.
    publish(&pool, 0x17, false, "post", false, 3).await;
    assert_eq!(order(&pool).await[..2], [id(0x17), id(0x14)]);
    // No two have the same place, and each has one.
    for seq in ["(SELECT max(seq) FROM posts)", "NULL"] {
        let sql = format!("UPDATE posts SET seq = {seq} WHERE id = '{}'", id(0x13));
        assert!(sqlx::raw_sql(&sql).execute(&pool).await.is_err(), "{seq}");
    }
}

/// With nothing published, the first one starts the order.
#[sqlx::test(migrations = false)]
async fn migration_0053_starts_the_order_when_there_is_nothing(pool: sqlx::PgPool) {
    migrate(&pool, 1, 52).await;
    migrate(&pool, 53, 53).await;
    people(&pool).await;
    publish(&pool, 0x11, false, "post", false, 5).await;
    let first: i64 = sqlx::query_scalar("SELECT seq FROM posts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(first, 1);
}

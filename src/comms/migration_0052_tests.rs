//! Migration 0052 (T5 of `odd/tasks/muro-interaccion.md`): the pinned
//! publications of a database at 0051 keep the order they were read in, the
//! rest have no place among them, and whatever is pinned later goes first.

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

/// The pinned publications, the first of the block first.
async fn block(pool: &sqlx::PgPool) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM posts WHERE pin_seq IS NOT NULL ORDER BY pin_seq DESC")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn migration_0052_keeps_the_order_of_the_pinned_ones(pool: sqlx::PgPool) {
    migrate(&pool, 1, 51).await;
    people(&pool).await;
    // (id, company, author, kind, pinned, day): not inserted in the order of
    // their dates, and two of the same instant.
    for (post, company, author, kind, pinned, day) in [
        (0x13, 0x0a, 0xa1, "news", true, 2),
        (0x11, 0x0a, 0xa1, "news", true, 5),
        (0x14, 0x0a, 0xa1, "news", false, 9),
        (0x12, 0x0a, 0xa1, "news", true, 5),
        (0x15, 0x0b, 0xb1, "news", true, 4),
        (0x16, 0x0a, 0xa1, "post", false, 1),
        (0x17, 0x0a, 0xa1, "post", true, 3),
    ] {
        run(
            &pool,
            &format!(
                "INSERT INTO posts (id, tenant_id, author_id, kind, body, pinned, created_at) \
                 VALUES ('{}', '{}', '{}', '{kind}', 'Hola', {pinned}, '2026-01-0{day} 10:00')",
                id(post),
                id(company),
                id(author)
            ),
        )
        .await;
    }
    let rows = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(sql)
                .fetch_all(&pool)
                .await
                .unwrap()
        }
    };
    let posts = rows("SELECT to_jsonb(p)::text FROM posts p ORDER BY id").await;

    migrate(&pool, 52, 52).await;

    let after = rows("SELECT (to_jsonb(p) - 'pin_seq')::text FROM posts p ORDER BY id").await;
    assert_eq!(after, posts);
    // The newest first, as they were read; of one instant, the highest id.
    let expected = [0x12, 0x11, 0x15, 0x17, 0x13].map(id);
    assert_eq!(block(&pool).await, expected);
    let column: (String, String, Option<String>) = sqlx::query_as(
        "SELECT data_type, is_nullable, column_default FROM information_schema.columns \
         WHERE table_name = 'posts' AND column_name = 'pin_seq'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, ("bigint".into(), "YES".into(), None));

    // The next one pinned goes first.
    run(
        &pool,
        &format!(
            "UPDATE posts SET pinned = TRUE, pin_seq = nextval('posts_pin_seq') WHERE id = '{}'",
            id(0x16)
        ),
    )
    .await;
    assert_eq!(block(&pool).await[..2], [id(0x16), id(0x12)]);
    // Pinned and its place go together, or not at all.
    for change in ["pinned = FALSE", "pin_seq = NULL"] {
        let sql = format!("UPDATE posts SET {change} WHERE id = '{}'", id(0x16));
        let refused = sqlx::raw_sql(&sql).execute(&pool).await.unwrap_err();
        assert!(refused.to_string().contains("posts_pin_check"), "{refused}");
    }
}

/// With nothing pinned, the first one pinned starts the order.
#[sqlx::test(migrations = false)]
async fn migration_0052_starts_the_order_when_nothing_is_pinned(pool: sqlx::PgPool) {
    migrate(&pool, 1, 51).await;
    migrate(&pool, 52, 52).await;
    assert_eq!(block(&pool).await, Vec::<Uuid>::new());
    let next: i64 = sqlx::query_scalar("SELECT nextval('posts_pin_seq')")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(next, 1);
}

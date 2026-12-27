//! Migration 0050 (T3 of `odd/tasks/muro-interaccion.md`): the
//! publications of a database at 0049 stay as they were, none edited.

use super::migration_0049_tests::migrate;

#[sqlx::test(migrations = false)]
async fn migration_0050_leaves_every_publication_unedited(pool: sqlx::PgPool) {
    migrate(&pool, 1, 49).await;
    sqlx::raw_sql(
        "INSERT INTO organizations (id, name, slug) \
         VALUES ('00000000-0000-0000-0000-00000000000a', 'a', 'a'); \
         INSERT INTO employees \
             (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('00000000-0000-0000-0000-0000000000a1', \
                 '00000000-0000-0000-0000-00000000000a', 'Ana', 'Ríos', 'ana@a.test', '', \
                 '2024-03-01'); \
         INSERT INTO posts (tenant_id, author_id, kind, title, body, pinned, automatic) \
         SELECT tenant_id, id, kind, title, 'Hola', pinned, automatic \
         FROM employees, (VALUES ('post', NULL, FALSE, FALSE), ('post', NULL, FALSE, TRUE), \
                                 ('news', 'Horarios', TRUE, FALSE)) \
                         AS p (kind, title, pinned, automatic) \
         WHERE tenant_id = '00000000-0000-0000-0000-00000000000a'",
    )
    .execute(&pool)
    .await
    .unwrap();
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
    assert_eq!(posts.len(), 3);

    migrate(&pool, 50, 50).await;

    let after = rows("SELECT (to_jsonb(p) - 'edited_at')::text FROM posts p ORDER BY id").await;
    assert_eq!(after, posts);
    let edited: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts WHERE edited_at IS NOT NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(edited, 0);
    let column: (String, String, Option<String>) = sqlx::query_as(
        "SELECT data_type, is_nullable, column_default FROM information_schema.columns \
         WHERE table_name = 'posts' AND column_name = 'edited_at'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        column,
        ("timestamp with time zone".into(), "YES".into(), None)
    );
}

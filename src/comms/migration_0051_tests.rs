//! Migration 0051 (T4 of `odd/tasks/muro-interaccion.md`): the comments of a
//! database at 0050 stay as they were, none edited.

use super::migration_0049_tests::migrate;

#[sqlx::test(migrations = false)]
async fn migration_0051_leaves_every_comment_unedited(pool: sqlx::PgPool) {
    migrate(&pool, 1, 50).await;
    sqlx::raw_sql(
        "INSERT INTO organizations (id, name, slug) \
         VALUES ('00000000-0000-0000-0000-00000000000a', 'a', 'a'); \
         INSERT INTO employees \
             (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('00000000-0000-0000-0000-0000000000a1', \
                 '00000000-0000-0000-0000-00000000000a', 'Ana', 'Ríos', 'ana@a.test', '', \
                 '2024-03-01'); \
         INSERT INTO posts (tenant_id, author_id, kind, body, edited_at) \
         SELECT tenant_id, id, kind, 'Hola', edited_at \
         FROM employees, (VALUES ('post', NULL), \
                                 ('news', timestamptz '2026-01-02 10:00')) \
                         AS p (kind, edited_at) \
         WHERE tenant_id = '00000000-0000-0000-0000-00000000000a'; \
         INSERT INTO post_comments (tenant_id, post_id, author_id, body) \
         SELECT tenant_id, id, author_id, 'Bien' FROM posts",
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
    const POSTS: &str = "SELECT to_jsonb(p)::text FROM posts p ORDER BY id";
    let posts = rows(POSTS).await;
    let comments = rows("SELECT to_jsonb(c)::text FROM post_comments c ORDER BY id").await;
    assert_eq!((posts.len(), comments.len()), (2, 2));

    migrate(&pool, 51, 51).await;

    assert_eq!(rows(POSTS).await, posts);
    let after =
        rows("SELECT (to_jsonb(c) - 'edited_at')::text FROM post_comments c ORDER BY id").await;
    assert_eq!(after, comments);
    let edited: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM post_comments WHERE edited_at IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(edited, 0);
    let column: (String, String, Option<String>) = sqlx::query_as(
        "SELECT data_type, is_nullable, column_default FROM information_schema.columns \
         WHERE table_name = 'post_comments' AND column_name = 'edited_at'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        column,
        ("timestamp with time zone".into(), "YES".into(), None)
    );
}

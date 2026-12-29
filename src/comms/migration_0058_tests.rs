//! Migration 0058 (T12 of `odd/tasks/muro-interaccion.md`): nothing of a
//! database at 0057 changes and no publication is scheduled; from then on one
//! of the wall may be, without a place until it comes out, and only such a
//! one lacks it.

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

/// The SQLSTATE and the constraint that refuse `sql`.
async fn refused(pool: &sqlx::PgPool, sql: &str) -> (String, String) {
    let why = match sqlx::raw_sql(sql).execute(pool).await {
        Ok(_) => panic!("it goes through: {sql}"),
        Err(sqlx::Error::Database(why)) => why,
        Err(why) => panic!("not refused by the database: {sql}: {why}"),
    };
    let of = why.constraint().unwrap_or_default().to_owned();
    (why.code().unwrap_or_default().into_owned(), of)
}

/// A publication of Ana, with the `also` columns saying `values`.
fn publication(post: u128, kind: &str, also: &str, values: &str) -> String {
    format!(
        "INSERT INTO posts (id, tenant_id, author_id, kind, body{also}) \
         VALUES ('{}', '{}', '{}', '{kind}', 'Hola'{values})",
        id(post),
        id(0x0a),
        id(0xa1)
    )
}

const WHOLE: &str = "SELECT (to_jsonb(p) - 'publish_at')::text FROM posts p ORDER BY id";

async fn rows(pool: &sqlx::PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn migration_0058_leaves_everything_published(pool: sqlx::PgPool) {
    migrate(&pool, 1, 57).await;
    run(
        &pool,
        &format!(
            "INSERT INTO organizations (id, name, slug) VALUES ('{0}', 'a', 'a'); \
             INSERT INTO employees \
                 (id, tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ('{1}', '{0}', 'Ana', 'Ríos', 'ana@a.test', '', '2024-03-01');",
            id(0x0a),
            id(0xa1)
        ),
    )
    .await;
    run(&pool, &publication(0x11, "post", "", "")).await;
    let pinned = (", pinned, pin_seq", ", TRUE, nextval('posts_pin_seq')");
    run(&pool, &publication(0x12, "news", pinned.0, pinned.1)).await;
    run(&pool, &publication(0x13, "post", ", automatic", ", TRUE")).await;
    let before = rows(&pool, WHOLE).await;

    migrate(&pool, 58, 58).await;

    assert_eq!(rows(&pool, WHOLE).await, before);
    let scheduled = "SELECT id::text FROM posts WHERE publish_at IS NOT NULL OR seq IS NULL";
    assert_eq!(rows(&pool, scheduled).await, Vec::<String>::new());

    // One without saying a place takes the next, as before; a scheduled one
    // has none until it comes out, and then it is like any other.
    let (when, at) = (", publish_at, seq", ", '2026-12-29 12:00Z', NULL");
    run(&pool, &publication(0x14, "post", when, at)).await;
    run(&pool, &publication(0x15, "post", "", "")).await;
    let places = "SELECT concat_ws(' ', right(id::text, 2), seq) FROM posts ORDER BY id";
    assert_eq!(
        rows(&pool, places).await,
        ["11 1", "12 2", "13 3", "14", "15 4"]
    );
    let whole = rows(&pool, WHOLE).await;
    let set = |what: &str, post: u128| format!("UPDATE posts SET {what} WHERE id = '{}'", id(post));
    let (check, scheduled, pending) = ("23514", "posts_schedule_check", "posts_pending_check");
    for (sql, code, of) in [
        // The news are not scheduled, nor what announces a recognition.
        (publication(0x21, "news", when, at), check, scheduled),
        (set("automatic = TRUE", 0x14), check, scheduled),
        (set("publish_at = now()", 0x12), check, scheduled),
        // Only a scheduled one lacks its place, and then it is not pinned.
        (publication(0x21, "post", ", seq", ", NULL"), check, pending),
        (set("seq = NULL", 0x11), check, pending),
        (set("publish_at = NULL", 0x14), check, pending),
        (set("pinned = TRUE, pin_seq = 9", 0x14), check, pending),
        (set("seq = 1", 0x14), "23505", "posts_seq_key"),
    ] {
        let expected = (code.to_owned(), of.to_owned());
        assert_eq!(refused(&pool, &sql).await, expected, "{sql}");
    }
    assert_eq!(rows(&pool, WHOLE).await, whole);
    run(&pool, &set("seq = nextval('posts_seq')", 0x14)).await;
    run(&pool, &set("pinned = TRUE, pin_seq = 9", 0x14)).await;
    let last = "SELECT right(id::text, 2) FROM posts ORDER BY seq DESC LIMIT 1";
    assert_eq!(rows(&pool, last).await, ["14"]);
}

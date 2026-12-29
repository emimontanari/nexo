//! Migration 0055 (T8 of `odd/tasks/muro-interaccion.md`): the comments of a
//! database at 0054 are numbered in the order they were read in, answer
//! nothing and do not change; from then on a reply is under a comment of its
//! own publication and company that is not a reply itself, and none is left
//! without it.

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

/// Why `sql` is refused: the SQLSTATE, and the constraint or, without one,
/// the column that it names.
async fn refused(pool: &sqlx::PgPool, sql: &str) -> (String, String) {
    let why = match sqlx::raw_sql(sql).execute(pool).await {
        Ok(_) => panic!("it goes through: {sql}"),
        Err(sqlx::Error::Database(why)) => why,
        Err(why) => panic!("not refused by the database: {sql}: {why}"),
    };
    let why = why.downcast_ref::<sqlx::postgres::PgDatabaseError>();
    let of = why.constraint().or(why.column()).unwrap_or_default();
    (why.code().to_owned(), of.to_owned())
}

/// What [`refused`] says.
fn because(code: &str, of: &str) -> (String, String) {
    (code.to_owned(), of.to_owned())
}

async fn rows(pool: &sqlx::PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

/// Two companies, a (0x0a) and b (0x0b), with a person (0xa1, 0xb1) and two
/// publications (0x11, 0x12 and 0x21, 0x22) each.
async fn publications(pool: &sqlx::PgPool) {
    for (company, slug, person, posts) in [
        (0x0a, "a", 0xa1, [0x11, 0x12]),
        (0x0b, "b", 0xb1, [0x21, 0x22]),
    ] {
        run(
            pool,
            &format!(
                "INSERT INTO organizations (id, name, slug) VALUES ('{0}', '{slug}', '{slug}'); \
                 INSERT INTO employees \
                     (id, tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ('{1}', '{0}', 'Ana', 'Ríos', 'ana@{slug}.test', '', '2024-03-01'); \
                 INSERT INTO posts (id, tenant_id, author_id, kind, body) \
                 VALUES ('{2}', '{0}', '{1}', 'post', 'Hola'), \
                        ('{3}', '{0}', '{1}', 'news', 'Hola');",
                id(company),
                id(person),
                id(posts[0]),
                id(posts[1])
            ),
        )
        .await;
    }
}

/// Writes `comment` on `post`, of the company a or of b.
fn comment(comment: u128, b: bool, post: u128, and: &str, values: &str) -> String {
    let (company, author) = if b { (0x0b, 0xb1) } else { (0x0a, 0xa1) };
    format!(
        "INSERT INTO post_comments (id, tenant_id, post_id, author_id, body, {and}) \
         VALUES ('{}', '{}', '{}', '{}', 'Bien', {values})",
        id(comment),
        id(company),
        id(post),
        id(author)
    )
}

/// Writes `reply` on `post` under the comment `to`.
fn reply(reply: u128, b: bool, post: u128, to: u128) -> String {
    comment(reply, b, post, "parent_id", &format!("'{}'", id(to)))
}

/// Every comment, the first one first.
async fn order(pool: &sqlx::PgPool) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM post_comments ORDER BY seq")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn migration_0055_keeps_the_order_of_the_comments(pool: sqlx::PgPool) {
    migrate(&pool, 1, 54).await;
    publications(&pool).await;
    // Not inserted in the order of their dates, and two of the same instant.
    for (n, b, post, day) in [
        (0x33, false, 0x11, 2),
        (0x32, false, 0x12, 5),
        (0x34, false, 0x11, 7),
        (0x31, true, 0x21, 5),
        (0x35, false, 0x11, 1),
    ] {
        let date = format!("'2026-01-0{day} 10:00'");
        run(&pool, &comment(n, b, post, "created_at", &date)).await;
    }
    let before = "SELECT to_jsonb(c)::text FROM post_comments c ORDER BY id";
    let before = rows(&pool, before).await;

    migrate(&pool, 55, 55).await;

    let after =
        "SELECT (to_jsonb(c) - 'seq' - 'parent_id' - 'is_reply' - 'parent_is_reply')::text \
                 FROM post_comments c ORDER BY id";
    assert_eq!(rows(&pool, after).await, before);
    // The oldest first, as they were read; of one instant, the lowest id.
    let expected = [0x35, 0x33, 0x31, 0x32, 0x34].map(id);
    assert_eq!(order(&pool).await, expected);
    let replies = "SELECT id::text FROM post_comments WHERE parent_id IS NOT NULL OR is_reply";
    assert_eq!(rows(&pool, replies).await, Vec::<String>::new());
    let columns = "SELECT concat_ws(' ', column_name, data_type, is_nullable) \
                   FROM information_schema.columns \
                   WHERE table_name = 'post_comments' AND column_name IN ('seq', 'parent_id') \
                   ORDER BY 1";
    assert_eq!(
        rows(&pool, columns).await,
        ["parent_id uuid YES", "seq bigint NO"]
    );

    // The next one goes last, whatever its date.
    let old = "'2026-01-03 10:00'";
    run(&pool, &comment(0x36, false, 0x11, "created_at", old)).await;
    assert_eq!(order(&pool).await.last(), Some(&id(0x36)));
    // No two have the same place, and each has one.
    for (seq, code, of) in [
        (
            "(SELECT max(seq) FROM post_comments)",
            "23505",
            "post_comments_seq_key",
        ),
        ("NULL", "23502", "seq"),
    ] {
        let sql = format!(
            "UPDATE post_comments SET seq = {seq} WHERE id = '{}'",
            id(0x33)
        );
        assert_eq!(refused(&pool, &sql).await, because(code, of), "{seq}");
    }
}

/// With nothing commented, the first one starts the order.
#[sqlx::test(migrations = false)]
async fn migration_0055_starts_the_order_when_there_is_nothing(pool: sqlx::PgPool) {
    migrate(&pool, 1, 54).await;
    migrate(&pool, 55, 55).await;
    publications(&pool).await;
    let date = "'2026-01-03 10:00'";
    run(&pool, &comment(0x31, false, 0x11, "created_at", date)).await;
    let first: i64 = sqlx::query_scalar("SELECT seq FROM post_comments")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(first, 1);
}

#[sqlx::test(migrations = false)]
async fn migration_0055_has_one_level_of_replies(pool: sqlx::PgPool) {
    migrate(&pool, 1, 55).await;
    publications(&pool).await;
    for (n, b, post) in [
        (0x31, false, 0x11),
        (0x32, false, 0x12),
        (0x33, false, 0x11),
        (0x41, true, 0x21),
    ] {
        run(&pool, &comment(n, b, post, "parent_id", "NULL")).await;
    }
    run(&pool, &reply(0x51, false, 0x11, 0x31)).await;
    run(&pool, &reply(0x52, false, 0x11, 0x31)).await;
    let whole = "SELECT to_jsonb(c)::text FROM post_comments c ORDER BY 1";
    let before = rows(&pool, whole).await;

    let foreign_key = because("23503", "post_comments_parent_fkey");
    let moved = |set: &str, n: u128| {
        let id = id(n);
        format!("UPDATE post_comments SET {set} WHERE id = '{id}'")
    };
    for (what, sql) in [
        ("to a reply", reply(0x61, false, 0x11, 0x51)),
        ("to itself", reply(0x61, false, 0x11, 0x61)),
        ("of another publication", reply(0x61, false, 0x11, 0x32)),
        ("of another company", reply(0x61, false, 0x11, 0x41)),
        // The same publication, said to be of the other company.
        ("as another company", reply(0x61, true, 0x11, 0x31)),
        ("to nothing", reply(0x61, false, 0x11, 0x99)),
        // One with replies does not become a reply, though it would be under
        // a comment of its publication; nor moves without them.
        (
            "a comment with replies",
            moved(&format!("parent_id = '{}'", id(0x33)), 0x31),
        ),
        // One without them does, but not of another publication.
        (
            "a comment, under one of another publication",
            moved(&format!("parent_id = '{}'", id(0x32)), 0x33),
        ),
        (
            "to another publication",
            moved(&format!("post_id = '{}'", id(0x12)), 0x31),
        ),
        // Nor do its replies go away by themselves.
        (
            "deleted without its replies",
            format!("DELETE FROM post_comments WHERE id = '{}'", id(0x31)),
        ),
    ] {
        assert_eq!(refused(&pool, &sql).await, foreign_key, "{what}");
        assert_eq!(rows(&pool, whole).await, before, "{what}");
    }
    // Which level it is is not said by whoever writes it.
    for said in ["is_reply = FALSE", "parent_is_reply = TRUE"] {
        let why = refused(&pool, &moved(said, 0x51)).await;
        assert_eq!(why, because("428C9", ""), "{said}");
    }

    // Its replies first, or all of the publication at once.
    let of = id(0x31);
    run(
        &pool,
        &format!("DELETE FROM post_comments WHERE parent_id = '{of}'"),
    )
    .await;
    run(
        &pool,
        &format!("DELETE FROM post_comments WHERE id = '{of}'"),
    )
    .await;
    run(&pool, &reply(0x62, true, 0x21, 0x41)).await;
    let post = id(0x21);
    run(
        &pool,
        &format!("DELETE FROM post_comments WHERE post_id = '{post}'"),
    )
    .await;
    assert_eq!(order(&pool).await, [id(0x32), id(0x33)]);
}

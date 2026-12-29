//! Migration 0057 (T10 of `odd/tasks/muro-interaccion.md`): nothing of a
//! database at 0056 changes and no publication has a poll; from then on one
//! of the wall may, with its options in their places and one vote per person,
//! all of its own company, and none is left without its publication.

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

async fn rows(pool: &sqlx::PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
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

/// A publication of `kind` of `company` by `person`, with a poll or not.
fn publication(post: u128, company: u128, person: u128, kind: &str, body: &str) -> String {
    format!(
        "INSERT INTO posts (id, tenant_id, author_id, kind, body, has_poll) \
         VALUES ('{}', '{}', '{}', '{kind}', '{body}', TRUE)",
        id(post),
        id(company),
        id(person)
    )
}

fn poll(company: u128, post: u128, question: &str) -> String {
    format!(
        "INSERT INTO polls (tenant_id, post_id, question) VALUES ('{}', '{}', '{question}')",
        id(company),
        id(post)
    )
}

fn option(company: u128, post: u128, option: u128, position: i16, body: &str) -> String {
    format!(
        "INSERT INTO poll_options (id, tenant_id, post_id, position, body) \
         VALUES ('{}', '{}', '{}', {position}, '{body}')",
        id(option),
        id(company),
        id(post)
    )
}

fn vote(company: u128, post: u128, person: u128, option: u128) -> String {
    format!(
        "INSERT INTO poll_votes (tenant_id, post_id, employee_id, option_id) \
         VALUES ('{}', '{}', '{}', '{}')",
        id(company),
        id(post),
        id(person),
        id(option)
    )
}

/// Two polls, of a (one without a text) and of b, with a vote each; and what
/// is refused of them, which changes nothing.
async fn what_holds_of_a_poll(pool: &sqlx::PgPool) {
    let long = |n: usize| "x".repeat(n);
    for sql in [
        publication(0x13, 0x0a, 0xa1, "post", ""),
        poll(0x0a, 0x13, &long(200)),
        option(0x0a, 0x13, 0xc1, 1, &long(100)),
        option(0x0a, 0x13, 0xc2, 6, "Dos"),
        vote(0x0a, 0x13, 0xa1, 0xc1),
        publication(0x14, 0x0a, 0xa1, "post", "Hola"),
        publication(0x23, 0x0b, 0xb1, "post", "Hola"),
        poll(0x0b, 0x23, "¿Dónde?"),
        option(0x0b, 0x23, 0xd1, 1, "Uno"),
        vote(0x0b, 0x23, 0xb1, 0xd1),
    ] {
        run(pool, &sql).await;
    }
    let whole = rows(pool, WHOLE).await;
    let delete = |table: &str, column: &str, of: u128| {
        format!("DELETE FROM {table} WHERE {column} = '{}'", id(of))
    };
    let plain = |body: &str| {
        let (company, author) = (id(0x0a), id(0xa1));
        format!("INSERT INTO posts (tenant_id, author_id, body) VALUES ('{company}', '{author}', '{body}')")
    };
    let (fk, check, unique) = ("23503", "23514", "23505");
    for (sql, code, of) in [
        // The publication: only one of the wall, and blank only with a poll.
        (
            publication(0x31, 0x0a, 0xa1, "news", "Hola"),
            check,
            "posts_poll_check",
        ),
        (
            publication(0x31, 0x0a, 0xa1, "post", &long(2001)),
            check,
            "posts_body_check",
        ),
        (plain(" "), check, "posts_body_check"),
        // The poll: one, asked of one that says it has it, of its company.
        (poll(0x0a, 0x13, "Otra"), unique, "polls_pkey"),
        (poll(0x0a, 0x11, "Otra"), fk, "polls_post_fk"),
        (poll(0x0b, 0x14, "Otra"), fk, "polls_post_fk"),
        (poll(0x0a, 0x14, " "), check, "polls_question_check"),
        (poll(0x0a, 0x14, &long(201)), check, "polls_question_check"),
        // Its options.
        (
            option(0x0a, 0x13, 0xc3, 1, "Tres"),
            unique,
            "poll_options_position_key",
        ),
        (
            option(0x0a, 0x13, 0xc3, 0, "Tres"),
            check,
            "poll_options_position_check",
        ),
        (
            option(0x0a, 0x13, 0xc3, 7, "Tres"),
            check,
            "poll_options_position_check",
        ),
        (
            option(0x0a, 0x13, 0xc3, 2, " "),
            check,
            "poll_options_body_check",
        ),
        (
            option(0x0a, 0x13, 0xc3, 2, &long(101)),
            check,
            "poll_options_body_check",
        ),
        (
            option(0x0b, 0x13, 0xc3, 2, "Tres"),
            fk,
            "poll_options_poll_fk",
        ),
        (
            option(0x0a, 0x14, 0xc3, 1, "Tres"),
            fk,
            "poll_options_poll_fk",
        ),
        // The votes.
        (vote(0x0a, 0x13, 0xa1, 0xc2), unique, "poll_votes_pkey"),
        (vote(0x0a, 0x13, 0xa2, 0xd1), fk, "poll_votes_option_fk"),
        (vote(0x0b, 0x13, 0xb1, 0xc1), fk, "poll_votes_option_fk"),
        (vote(0x0a, 0x13, 0xb1, 0xc1), fk, "poll_votes_employee_fk"),
        // Nor do they go away by themselves.
        (delete("posts", "id", 0x23), fk, "polls_post_fk"),
        (delete("polls", "post_id", 0x23), fk, "poll_options_poll_fk"),
        (
            delete("poll_options", "post_id", 0x23),
            fk,
            "poll_votes_option_fk",
        ),
    ] {
        let why = refused(pool, &sql).await;
        assert_eq!(why, (code.to_owned(), of.to_owned()), "{sql}");
        assert_eq!(rows(pool, WHOLE).await, whole, "{sql}");
    }
}

const WHOLE: &str = "SELECT 'post ' || to_jsonb(p)::text FROM posts p \
    UNION ALL SELECT 'poll ' || to_jsonb(p)::text FROM polls p \
    UNION ALL SELECT 'option ' || to_jsonb(o)::text FROM poll_options o \
    UNION ALL SELECT 'vote ' || to_jsonb(v)::text FROM poll_votes v ORDER BY 1";

#[sqlx::test(migrations = false)]
async fn migration_0057_keeps_a_poll_with_its_publication(pool: sqlx::PgPool) {
    migrate(&pool, 1, 56).await;
    // Two companies, a (0x0a) and b (0x0b), with two people and a
    // publication of each kind.
    for (company, slug, people, posts) in [
        (0x0a, "a", [0xa1, 0xa2], [0x11, 0x12]),
        (0x0b, "b", [0xb1, 0xb2], [0x21, 0x22]),
    ] {
        run(
            &pool,
            &format!(
                "INSERT INTO organizations (id, name, slug) VALUES ('{0}', '{slug}', '{slug}'); \
                 INSERT INTO employees \
                     (id, tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ('{1}', '{0}', 'Ana', 'Ríos', 'ana@{slug}.test', '', '2024-03-01'), \
                        ('{2}', '{0}', 'Beto', 'Soto', 'beto@{slug}.test', '', '2024-03-01'); \
                 INSERT INTO posts (id, tenant_id, author_id, kind, body) \
                 VALUES ('{3}', '{0}', '{1}', 'post', 'Hola'), \
                        ('{4}', '{0}', '{1}', 'news', 'Hola');",
                id(company),
                id(people[0]),
                id(people[1]),
                id(posts[0]),
                id(posts[1])
            ),
        )
        .await;
    }
    let posts = "SELECT (to_jsonb(p) - 'has_poll')::text FROM posts p ORDER BY 1";
    let before = rows(&pool, posts).await;

    migrate(&pool, 57, 57).await;

    assert_eq!(rows(&pool, posts).await, before);
    let without = "SELECT count(*)::text FROM posts WHERE NOT has_poll";
    assert_eq!(rows(&pool, without).await, ["4"]);
    assert_eq!(rows(&pool, WHOLE).await.len(), 4, "nothing is made up");
    let columns = "SELECT concat_ws(' ', table_name, column_name, data_type, is_nullable) \
                   FROM information_schema.columns \
                   WHERE table_name IN ('polls', 'poll_options', 'poll_votes') \
                   ORDER BY concat_ws(' ', table_name, column_name) COLLATE \"C\"";
    assert_eq!(
        rows(&pool, columns).await,
        [
            "poll_options body text NO",
            "poll_options id uuid NO",
            "poll_options position smallint NO",
            "poll_options post_id uuid NO",
            "poll_options tenant_id uuid NO",
            "poll_votes employee_id uuid NO",
            "poll_votes option_id uuid NO",
            "poll_votes post_id uuid NO",
            "poll_votes tenant_id uuid NO",
            "polls closes_at timestamp with time zone YES",
            "polls has_poll boolean NO",
            "polls post_id uuid NO",
            "polls question text NO",
            "polls tenant_id uuid NO",
        ]
    );

    what_holds_of_a_poll(&pool).await;
}

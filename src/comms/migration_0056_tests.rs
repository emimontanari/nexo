//! Migration 0056 (T9 of `odd/tasks/muro-interaccion.md`): nothing of a
//! database at 0055 changes and nobody viewed anything; from then on a view
//! is one per person and publication, of its own company, each has its place,
//! and none is left without its publication.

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

/// `person` viewed `post`, as said to be of `company`.
fn view(company: u128, post: u128, person: u128) -> String {
    format!(
        "INSERT INTO post_views (tenant_id, post_id, employee_id) VALUES ('{}', '{}', '{}')",
        id(company),
        id(post),
        id(person)
    )
}

#[sqlx::test(migrations = false)]
async fn migration_0056_keeps_one_view_per_person_and_publication(pool: sqlx::PgPool) {
    migrate(&pool, 1, 55).await;
    // Two companies, a (0x0a) and b (0x0b), with two people and two
    // publications each.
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
    let posts = "SELECT to_jsonb(p)::text FROM posts p ORDER BY 1";
    let before = rows(&pool, posts).await;

    migrate(&pool, 56, 56).await;

    assert_eq!(rows(&pool, posts).await, before);
    let whole = "SELECT to_jsonb(v)::text FROM post_views v ORDER BY 1";
    assert_eq!(rows(&pool, whole).await, Vec::<String>::new());
    let columns = "SELECT concat_ws(' ', column_name, data_type, is_nullable) \
                   FROM information_schema.columns WHERE table_name = 'post_views' ORDER BY 1";
    assert_eq!(
        rows(&pool, columns).await,
        [
            "employee_id uuid NO",
            "post_id uuid NO",
            "seq bigint NO",
            "tenant_id uuid NO",
        ]
    );

    // Each takes the place after the last one, whatever it is of.
    for (company, post, person) in [
        (0x0a, 0x11, 0xa2),
        (0x0b, 0x21, 0xb2),
        (0x0a, 0x12, 0xa2),
        (0x0a, 0x11, 0xa1),
    ] {
        run(&pool, &view(company, post, person)).await;
    }
    let order = "SELECT concat_ws(' ', seq, right(post_id::text, 2), right(employee_id::text, 2)) \
                 FROM post_views ORDER BY seq";
    assert_eq!(
        rows(&pool, order).await,
        ["1 11 a2", "2 21 b2", "3 12 a2", "4 11 a1"]
    );

    let before = rows(&pool, whole).await;
    let set = |set: &str| {
        let (post, person) = (id(0x11), id(0xa1));
        format!("UPDATE post_views SET {set} WHERE post_id = '{post}' AND employee_id = '{person}'")
    };
    for (what, sql, code, of) in [
        ("twice", view(0x0a, 0x11, 0xa2), "23505", "post_views_pkey"),
        (
            "of another company",
            view(0x0a, 0x21, 0xa1),
            "23503",
            "post_views_post_fk",
        ),
        (
            "by somebody of another company",
            view(0x0a, 0x12, 0xb1),
            "23503",
            "post_views_employee_fk",
        ),
        (
            "of nothing",
            view(0x0a, 0x99, 0xa1),
            "23503",
            "post_views_post_fk",
        ),
        (
            "in the same place",
            set("seq = 1"),
            "23505",
            "post_views_seq_key",
        ),
        ("in no place", set("seq = NULL"), "23502", "seq"),
        // Nor do they go away by themselves.
        (
            "deleted without its views",
            format!("DELETE FROM posts WHERE id = '{}'", id(0x21)),
            "23503",
            "post_views_post_fk",
        ),
    ] {
        let why = refused(&pool, &sql).await;
        assert_eq!(why, (code.to_owned(), of.to_owned()), "{what}");
        assert_eq!(rows(&pool, whole).await, before, "{what}");
    }
}

//! Migration 0054 (T7 of `odd/tasks/muro-interaccion.md`): the reactions of a
//! database at 0053 become 👍 and nothing else of them changes; from then on
//! each says which of the six it is, and a person has one per publication.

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

#[sqlx::test(migrations = false)]
async fn migration_0054_makes_every_reaction_a_like(pool: sqlx::PgPool) {
    migrate(&pool, 1, 53).await;
    // Two companies: two people and two publications in the first, one of
    // each in the second.
    for (company, slug, people, posts) in [
        (0x0a, "a", vec![0xa1, 0xa2], vec![0x11, 0x12]),
        (0x0b, "b", vec![0xb1], vec![0x21]),
    ] {
        let company = id(company);
        run(
            &pool,
            &format!(
                "INSERT INTO organizations (id, name, slug) VALUES ('{company}', '{slug}', '{slug}')"
            ),
        )
        .await;
        for person in &people {
            run(
                &pool,
                &format!(
                    "INSERT INTO employees \
                         (id, tenant_id, first_name, last_name, email, position, hire_date) \
                     VALUES ('{0}', '{company}', 'Ana', 'Ríos', '{0}@nexo.test', '', '2024-03-01')",
                    id(*person)
                ),
            )
            .await;
        }
        for post in &posts {
            run(
                &pool,
                &format!(
                    "INSERT INTO posts (id, tenant_id, author_id, kind, body) \
                     VALUES ('{}', '{company}', '{}', 'post', 'Hola')",
                    id(*post),
                    id(people[0])
                ),
            )
            .await;
        }
    }
    for (company, post, person) in [
        (0x0a, 0x11, 0xa1),
        (0x0a, 0x11, 0xa2),
        (0x0a, 0x12, 0xa2),
        (0x0b, 0x21, 0xb1),
    ] {
        run(
            &pool,
            &format!(
                "INSERT INTO post_reactions (tenant_id, post_id, employee_id, created_at) \
                 VALUES ('{}', '{}', '{}', '2026-01-05 10:00')",
                id(company),
                id(post),
                id(person)
            ),
        )
        .await;
    }
    let before = rows(
        &pool,
        "SELECT to_jsonb(r)::text FROM post_reactions r ORDER BY 1",
    )
    .await;

    migrate(&pool, 54, 54).await;

    let after = "SELECT (to_jsonb(r) - 'kind')::text FROM post_reactions r ORDER BY 1";
    assert_eq!(rows(&pool, after).await, before);
    let kinds = "SELECT kind FROM post_reactions";
    assert_eq!(rows(&pool, kinds).await, ["like"; 4]);
    let column: (String, String, Option<String>) = sqlx::query_as(
        "SELECT data_type, is_nullable, column_default FROM information_schema.columns \
         WHERE table_name = 'post_reactions' AND column_name = 'kind'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, ("text".into(), "NO".into(), None));

    // One of the six, always said, and never the emoji.
    let set = |kind: &str| {
        format!(
            "UPDATE post_reactions SET kind = {kind} WHERE post_id = '{}'",
            id(0x21)
        )
    };
    for kind in ["like", "love", "clap", "party", "laugh", "wow"] {
        run(&pool, &set(&format!("'{kind}'"))).await;
    }
    for kind in ["'fire'", "'Like'", "''", "'👍'", "NULL"] {
        let refused = sqlx::raw_sql(&set(kind)).execute(&pool).await;
        assert!(refused.is_err(), "{kind}");
    }
    // Still one per person and publication, whatever it is.
    let another = format!(
        "INSERT INTO post_reactions (tenant_id, post_id, employee_id, kind) \
         VALUES ('{}', '{}', '{}', 'love')",
        id(0x0a),
        id(0x11),
        id(0xa1)
    );
    let refused = sqlx::raw_sql(&another).execute(&pool).await.unwrap_err();
    assert!(
        refused.to_string().contains("post_reactions_pkey"),
        "{refused}"
    );
}

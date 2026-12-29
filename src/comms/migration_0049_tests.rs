//! Migration 0049 (T2 of `odd/tasks/muro-interaccion.md`): of the
//! publications of a database at 0048, the wall posts that announce a
//! recognition become automatic and nothing else changes; nobody is given
//! «Moderar el muro».

use uuid::Uuid;

/// Applies the migrations from `first` to `last` on the database of `pool`.
pub(super) async fn migrate(pool: &sqlx::PgPool, first: i64, last: i64) {
    let migrator = sqlx::migrate!("./migrations");
    let mut applied = 0;
    for migration in migrator
        .iter()
        .filter(|m| (first..=last).contains(&m.version))
    {
        sqlx::raw_sql(&migration.sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        applied += 1;
    }
    assert!(applied > 0, "no migration from {first} to {last}");
}

async fn run(pool: &sqlx::PgPool, sql: &str) {
    sqlx::raw_sql(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// The id that ends in the hexadecimal `suffix`.
fn id(suffix: u128) -> Uuid {
    Uuid::from_u128(suffix)
}

#[sqlx::test(migrations = false)]
async fn migration_0049_marks_the_posts_of_the_recognitions_and_nothing_else(pool: sqlx::PgPool) {
    migrate(&pool, 1, 48).await;
    // Two companies, each with two people, a value and a recognition with
    // the same words from the first person to the second.
    const WORDS: &str = "Gran idea: 100% tuya";
    for (company, slug, from, to, value) in
        [(0x0a, "a", 0xa1, 0xa2, 0xa3), (0x0b, "b", 0xb1, 0xb2, 0xb3)]
    {
        run(
            &pool,
            &format!(
                "INSERT INTO organizations (id, name, slug) VALUES ('{0}', '{slug}', '{slug}'); \
                 INSERT INTO employees \
                     (id, tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ('{1}', '{0}', 'Ana', 'Ríos', 'ana@{slug}.test', '', '2024-03-01'), \
                        ('{2}', '{0}', 'Beto', 'Soto', 'beto@{slug}.test', '', '2024-03-01'); \
                 INSERT INTO company_values (id, tenant_id, emoji, name) \
                 VALUES ('{3}', '{0}', '💡', 'Innovar'); \
                 INSERT INTO recognitions \
                     (tenant_id, from_employee_id, to_employee_id, value_id, message, points) \
                 VALUES ('{0}', '{1}', '{2}', '{3}', '{WORDS}', 25);",
                id(company),
                id(from),
                id(to),
                id(value)
            ),
        )
        .await;
    }
    let announced = format!("🏆 Ana Ríos reconoció a Beto Soto por Innovar: {WORDS}");
    let renamed = format!("🏆 Ana Paz reconoció a Beto Soto por Innovación: {WORDS}");
    let quoted = format!("Miren: {announced}");
    let other_words = "🏆 Ana Ríos reconoció a Beto Soto por Innovar: Otra cosa".to_owned();
    let mut automatic = Vec::new();
    let mut number = 0x100;
    for (company, author, kind, body, expected) in [
        (0x0a, 0xa1, "post", &announced, true),
        (0x0b, 0xb1, "post", &announced, true),
        // The names are those of the day it was given.
        (0x0a, 0xa1, "post", &renamed, true),
        // Written by hand: by somebody else, as news, around it, or about
        // a recognition that does not exist.
        (0x0a, 0xa2, "post", &announced, false),
        (0x0a, 0xa1, "news", &announced, false),
        (0x0a, 0xa1, "post", &quoted, false),
        (0x0a, 0xa1, "post", &other_words, false),
        (0x0a, 0xa1, "post", &WORDS.to_owned(), false),
    ] {
        number += 1;
        run(
            &pool,
            &format!(
                "INSERT INTO posts (id, tenant_id, author_id, kind, body) \
                 VALUES ('{}', '{}', '{}', '{kind}', '{body}')",
                id(number),
                id(company),
                id(author)
            ),
        )
        .await;
        if expected {
            automatic.push(id(number));
        }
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
    const REST: &str = "SELECT to_jsonb(g)::text FROM role_permissions g \
         UNION ALL SELECT 'default ' || role || permission FROM role_permission_defaults() \
         UNION ALL SELECT to_jsonb(r)::text FROM recognitions r ORDER BY 1";
    let posts = rows("SELECT to_jsonb(p)::text FROM posts p ORDER BY id").await;
    let rest = rows(REST).await;
    assert_eq!(posts.len(), 8);

    migrate(&pool, 49, 49).await;

    let after = rows("SELECT (to_jsonb(p) - 'automatic')::text FROM posts p ORDER BY id").await;
    assert_eq!(after, posts);
    assert_eq!(rows(REST).await, rest, "nobody is given anything");
    let marked: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM posts WHERE automatic ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(marked, automatic);
    // Required, and not automatic unless it is said.
    let column: (String, String, String) = sqlx::query_as(
        "SELECT data_type, is_nullable, column_default FROM information_schema.columns \
         WHERE table_name = 'posts' AND column_name = 'automatic'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        column,
        ("boolean".into(), "NO".into(), "false".into()),
        "{column:?}"
    );
}

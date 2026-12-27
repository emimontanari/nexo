//! Migration 0048 (T5 of `odd/tasks/segmentacion.md`): every publication of
//! a database at 0047 keeps whom it was addressed to (the whole company, or
//! one área as an audience with that one value), and the keys hold what an
//! audience may name.

use uuid::Uuid;

/// Applies the migrations from `first` to `last` on the database of `pool`.
async fn migrate(pool: &sqlx::PgPool, first: i64, last: i64) {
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

/// The constraint `sql` breaks.
async fn broken(pool: &sqlx::PgPool, sql: &str) -> String {
    match sqlx::raw_sql(sql).execute(pool).await {
        Err(sqlx::Error::Database(err)) => err.constraint().unwrap_or_default().to_owned(),
        other => panic!("{sql}: {other:?}"),
    }
}

/// The id that ends in the hexadecimal `suffix`.
fn id(suffix: u128) -> Uuid {
    Uuid::from_u128(suffix)
}

/// Two companies, each with an área and a person.
async fn companies(pool: &sqlx::PgPool) {
    for (company, slug, area, person) in [(0x0a, "a", 0xa1, 0xaa), (0x0b, "b", 0xb1, 0xbb)] {
        run(
            pool,
            &format!(
                "INSERT INTO organizations (id, name, slug) VALUES ('{0}', '{slug}', '{slug}'); \
                 INSERT INTO departments (id, tenant_id, name) VALUES ('{1}', '{0}', 'Ventas'); \
                 INSERT INTO employees \
                     (id, tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ('{2}', '{0}', 'Ana', 'Prueba', '{slug}@prueba.test', '', '2024-03-01');",
                id(company),
                id(area),
                id(person)
            ),
        )
        .await;
    }
}

#[sqlx::test(migrations = false)]
async fn migration_0048_keeps_whom_every_publication_was_addressed_to(pool: sqlx::PgPool) {
    migrate(&pool, 1, 47).await;
    companies(&pool).await;
    // Of each company and kind: one for everybody and one for its área. And
    // one that names another company's área, which no write path produces
    // but no key prevents: only RR.HH. reads it.
    let mut number = 0x100;
    for (company, person, area) in [(0x0a, 0xaa, 0xa1), (0x0b, 0xbb, 0xb1)] {
        for kind in ["post", "news"] {
            for area in ["NULL".to_owned(), format!("'{}'", id(area))] {
                number += 1;
                run(
                    &pool,
                    &format!(
                        "INSERT INTO posts (id, tenant_id, author_id, kind, title, body, \
                                            department_id, pinned) \
                         VALUES ('{}', '{}', '{}', '{kind}', 'Título', 'Texto {number}', {area}, \
                                 {})",
                        id(number),
                        id(company),
                        id(person),
                        number % 2 == 0
                    ),
                )
                .await;
            }
        }
    }
    let crossed = id(0x200);
    run(
        &pool,
        &format!(
            "INSERT INTO posts (id, tenant_id, author_id, kind, body, department_id) \
             VALUES ('{crossed}', '{}', '{}', 'post', 'Cruzada', '{}')",
            id(0x0a),
            id(0xaa),
            id(0xb1)
        ),
    )
    .await;
    // Every other column, and to whom.
    let rows = |sql: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(sql)
                .fetch_all(&pool)
                .await
                .unwrap()
        }
    };
    let before =
        rows("SELECT (to_jsonb(p) - 'department_id')::text FROM posts p ORDER BY id").await;
    let addressed = rows(
        "SELECT concat_ws('|', p.id, p.tenant_id, COALESCE(p.department_id::text, 'todos')) \
         FROM posts p ORDER BY p.id",
    )
    .await;
    assert_eq!(before.len(), 9);

    migrate(&pool, 48, 48).await;

    let after = rows("SELECT (to_jsonb(p) - 'audience_id')::text FROM posts p ORDER BY id").await;
    assert_eq!(after, before);
    let now = rows(
        "SELECT concat_ws('|', p.id, p.tenant_id, \
                CASE WHEN p.audience_id IS NULL THEN 'todos' \
                     ELSE COALESCE((SELECT string_agg(v.department_id::text, ',') \
                                    FROM audience_values v \
                                    WHERE v.tenant_id = p.tenant_id \
                                      AND v.audience_id = p.audience_id), 'nadie') END) \
         FROM posts p ORDER BY p.id",
    )
    .await;
    let mut expected = addressed.clone();
    // The crossed one is for nobody: an audience without values.
    let last = expected.last_mut().unwrap();
    *last = last.replace(&id(0xb1).to_string(), "nadie");
    assert_eq!(now, expected);
    // Four audiences with their one área, the empty one, and nothing else.
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM audiences), (SELECT count(*) FROM audience_values), \
                (SELECT count(*) FROM audience_values \
                 WHERE num_nonnulls(position_id, location_id, axis_id, value_id) > 0)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (5, 4, 0));
    let column: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_name = 'posts' AND column_name = 'department_id'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, 0, "one source of truth");
}

#[sqlx::test]
async fn the_keys_hold_what_an_audience_may_name(pool: sqlx::PgPool) {
    companies(&pool).await;
    let (a, b) = (id(0x0a), id(0x0b));
    run(
        &pool,
        &format!(
            "INSERT INTO positions (id, tenant_id, name) VALUES ('{}', '{a}', 'Cajero'); \
             INSERT INTO locations (id, tenant_id, name) VALUES ('{}', '{a}', 'Rosario'); \
             INSERT INTO segment_axes (id, tenant_id, name, visibility, position) \
             VALUES ('{}', '{a}', 'Proyecto', 'todos', 1), ('{}', '{a}', 'Turno', 'todos', 2); \
             INSERT INTO segment_values (id, tenant_id, axis_id, name, position) \
             VALUES ('{}', '{a}', '{}', 'Norte', 1); \
             INSERT INTO audiences (id, tenant_id) \
             VALUES ('{}', '{a}'), ('{}', '{b}'), ('{}', '{a}');",
            id(0xa2),
            id(0xa3),
            id(0xa4),
            id(0xa5),
            id(0xa6),
            id(0xa4),
            id(0xf1),
            id(0xf2),
            id(0xf3)
        ),
    )
    .await;
    let names = |company: Uuid, audience: u128, columns: &str, values: &[u128]| {
        let values: Vec<String> = values.iter().map(|v| format!("'{}'", id(*v))).collect();
        format!(
            "INSERT INTO audience_values (tenant_id, audience_id, {columns}) \
             VALUES ('{company}', '{}', {})",
            id(audience),
            values.join(", ")
        )
    };
    for sql in [
        names(a, 0xf1, "department_id", &[0xa1]),
        names(a, 0xf1, "position_id", &[0xa2]),
        names(a, 0xf1, "location_id", &[0xa3]),
        names(a, 0xf1, "axis_id, value_id", &[0xa4, 0xa6]),
        names(b, 0xf2, "department_id", &[0xb1]),
        format!(
            "INSERT INTO posts (tenant_id, author_id, body, audience_id) \
             VALUES ('{a}', '{}', 'Hola', '{}')",
            id(0xaa),
            id(0xf1)
        ),
    ] {
        run(&pool, &sql).await;
    }
    let delete = |table: &str, row: u128| format!("DELETE FROM {table} WHERE id = '{}'", id(row));
    for (sql, constraint) in [
        // One value a row, once in its audience.
        (
            names(a, 0xf1, "department_id, position_id", &[0xa1, 0xa2]),
            "audience_values_one_value_check",
        ),
        (
            names(a, 0xf1, "axis_id", &[0xa4]),
            "audience_values_one_value_check",
        ),
        (
            names(a, 0xf1, "department_id", &[0xa1]),
            "audience_values_once_key",
        ),
        // Of its axis, and everything of its company.
        (
            names(a, 0xf3, "axis_id, value_id", &[0xa5, 0xa6]),
            "audience_values_value_fk",
        ),
        (
            names(a, 0xf1, "department_id", &[0xb1]),
            "audience_values_department_fk",
        ),
        (
            names(b, 0xf2, "position_id", &[0xa2]),
            "audience_values_position_fk",
        ),
        (
            names(b, 0xf2, "location_id", &[0xa3]),
            "audience_values_location_fk",
        ),
        (
            names(b, 0xf1, "department_id", &[0xb1]),
            "audience_values_audience_fk",
        ),
        (
            format!(
                "INSERT INTO posts (tenant_id, author_id, body, audience_id) \
                 VALUES ('{b}', '{}', 'Hola', '{}')",
                id(0xbb),
                id(0xf1)
            ),
            "posts_audience_fk",
        ),
        // Nothing an audience names goes, nor an audience in use.
        (delete("departments", 0xa1), "audience_values_department_fk"),
        (delete("positions", 0xa2), "audience_values_position_fk"),
        (delete("locations", 0xa3), "audience_values_location_fk"),
        (delete("segment_values", 0xa6), "audience_values_value_fk"),
        (delete("audiences", 0xf1), "posts_audience_fk"),
    ] {
        assert_eq!(broken(&pool, &sql).await, constraint, "{sql}");
    }
}

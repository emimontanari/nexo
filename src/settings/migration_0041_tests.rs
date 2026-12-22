//! Migration 0041 (S5 of `odd/tasks/usuarios-roles-ajustes.md`, T5): the
//! catalogue of positions built from the legajos' free text on a database
//! at 0040, merging spellings that only differ in case or blanks, and the
//! keys that keep a legajo inside its company.

use uuid::Uuid;

/// Applies the migrations from `first` to `last` on the database of `pool`.
async fn migrate(pool: &sqlx::PgPool, first: i64, last: i64) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator
        .iter()
        .filter(|m| (first..=last).contains(&m.version))
    {
        sqlx::raw_sql(&migration.sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
}

async fn company(pool: &sqlx::PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
        .bind(slug)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A legajo of `tenant` whose position text is `position`.
async fn legajo(pool: &sqlx::PgPool, tenant: Uuid, email: &str, position: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', $2, $3, '2024-03-01') RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(position)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Every legajo of `tenant` by email: its position's name (none when it
/// has none) and the text it shows.
async fn linked(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(String, Option<String>, String)> {
    sqlx::query_as(
        "SELECT e.email, p.name, e.position FROM employees e \
         LEFT JOIN positions p ON p.id = e.position_id AND p.tenant_id = e.tenant_id \
         WHERE e.tenant_id = $1 ORDER BY e.email",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn catalogue(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT name FROM positions WHERE tenant_id = $1 ORDER BY name COLLATE \"C\"",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn row(email: &str, name: Option<&str>, text: &str) -> (String, Option<String>, String) {
    (email.into(), name.map(str::to_owned), text.into())
}

#[sqlx::test(migrations = false)]
async fn migration_0041_over_a_database_at_0040_builds_the_catalogue(pool: sqlx::PgPool) {
    migrate(&pool, 1, 40).await;
    let a = company(&pool, "empresa-a").await;
    let b = company(&pool, "empresa-b").await;
    // Company A: "Analista" written four ways by four legajos, "analista"
    // twice: the most used spelling wins over the one with capitals.
    for (email, position) in [
        ("a1@a.test", "analista"),
        ("a2@a.test", " analista  "),
        ("a3@a.test", "Analista"),
        ("a4@a.test", "ANALISTA"),
        // A tie (one each): the first in byte order, capitals first.
        ("b1@a.test", "Jefe  de\tdepósito"),
        ("b2@a.test", "jefe de depósito"),
        // Left as it is, and blank ones get no position.
        ("c1@a.test", "Cajero, turno tarde"),
        ("d1@a.test", ""),
        ("d2@a.test", "   "),
    ] {
        legajo(&pool, a, email, position).await;
    }
    // Company B has its own "analista", apart from A's.
    legajo(&pool, b, "z1@b.test", "analista").await;
    let others_before: Vec<String> =
        sqlx::query_scalar("SELECT (to_jsonb(e) - 'position')::text FROM employees e ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();

    migrate(&pool, 41, 41).await;

    assert_eq!(
        catalogue(&pool, a).await,
        ["Cajero, turno tarde", "Jefe de depósito", "analista"]
    );
    assert_eq!(catalogue(&pool, b).await, ["analista"]);
    assert_eq!(
        linked(&pool, a).await,
        [
            row("a1@a.test", Some("analista"), "analista"),
            row("a2@a.test", Some("analista"), "analista"),
            row("a3@a.test", Some("analista"), "analista"),
            row("a4@a.test", Some("analista"), "analista"),
            row("b1@a.test", Some("Jefe de depósito"), "Jefe de depósito"),
            row("b2@a.test", Some("Jefe de depósito"), "Jefe de depósito"),
            row(
                "c1@a.test",
                Some("Cajero, turno tarde"),
                "Cajero, turno tarde"
            ),
            row("d1@a.test", None, ""),
            row("d2@a.test", None, "   "),
        ]
    );
    assert_eq!(
        linked(&pool, b).await,
        [row("z1@b.test", Some("analista"), "analista")]
    );
    // Every other column of every legajo as it was, beside the new key.
    let others_after: Vec<String> = sqlx::query_scalar(
        "SELECT (to_jsonb(e) - 'position' - 'position_id')::text FROM employees e ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(others_after, others_before);
    // Áreas keep what they had, with no description.
    let described: i64 =
        sqlx::query_scalar("SELECT count(*) FROM departments WHERE description IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(described, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_keys_keep_names_unique_and_legajos_in_their_company(pool: sqlx::PgPool) {
    let a = crate::tenant::DEMO_ORG_ID;
    let b = company(&pool, "empresa-b").await;
    let insert = |tenant: Uuid, name: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO positions (tenant_id, name) VALUES ($1, $2) RETURNING id",
            )
            .bind(tenant)
            .bind(name)
            .fetch_one(&pool)
            .await
        }
    };
    let cajero = insert(a, "Cajero").await.unwrap();
    // The same name in another case: refused in the company, free in another.
    let clash = insert(a, "CAJERO")
        .await
        .expect_err("a name once per company");
    assert!(
        clash.to_string().contains("positions_tenant_name_ci_key"),
        "{clash}"
    );
    let theirs = insert(b, "cajero").await.unwrap();
    // Blank or with blanks around: refused.
    for bad in ["", " Cajero"] {
        let error = insert(a, bad).await.expect_err(bad);
        assert!(
            error.to_string().contains("positions_name_check"),
            "{error}"
        );
    }
    // A legajo points at a position of its own company only, and a position
    // somebody has cannot be deleted.
    let ana = legajo(&pool, a, "ana@a.test", "Cajero").await;
    let point = |position: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE employees SET position_id = $2 WHERE id = $1")
                .bind(ana)
                .bind(position)
                .execute(&pool)
                .await
        }
    };
    let foreign = point(theirs).await.expect_err("another company's position");
    assert!(
        foreign.to_string().contains("employees_position_fk"),
        "{foreign}"
    );
    point(cajero).await.unwrap();
    let in_use = sqlx::query("DELETE FROM positions WHERE id = $1")
        .bind(cajero)
        .execute(&pool)
        .await
        .expect_err("a position somebody has");
    assert!(
        in_use.to_string().contains("employees_position_fk"),
        "{in_use}"
    );
    // An área's description holds up to 100 characters.
    let area: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, description) VALUES ($1, 'Depósito', $2) \
         RETURNING id",
    )
    .bind(a)
    .bind("é".repeat(100))
    .fetch_one(&pool)
    .await
    .unwrap();
    let long = sqlx::query("UPDATE departments SET description = $2 WHERE id = $1")
        .bind(area)
        .bind("é".repeat(101))
        .execute(&pool)
        .await
        .expect_err("over 100 characters");
    assert!(
        long.to_string()
            .contains("departments_description_length_check"),
        "{long}"
    );
}

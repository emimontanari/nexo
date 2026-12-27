//! Migration 0046 (S3 of `odd/tasks/segmentacion.md`, T2): the catalogue of
//! sedes built from the legajos' free text on a database at 0045, merging
//! spellings that only differ in case or blanks, and the keys that keep a
//! legajo inside its company.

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

/// A legajo of `tenant` whose sede text is `location`.
async fn legajo(pool: &sqlx::PgPool, tenant: Uuid, email: &str, location: Option<&str>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
             location) \
         VALUES ($1, 'Ana', 'Prueba', $2, 'Cajero', '2024-03-01', $3) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(location)
    .fetch_one(pool)
    .await
    .unwrap()
}

type Linked = (String, Option<String>, Option<String>);

/// Every legajo of `tenant` by email: its sede's name (none when it has
/// none) and the text it shows.
async fn linked(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<Linked> {
    sqlx::query_as(
        "SELECT e.email, l.name, e.location FROM employees e \
         LEFT JOIN locations l ON l.id = e.location_id AND l.tenant_id = e.tenant_id \
         WHERE e.tenant_id = $1 ORDER BY e.email",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn catalogue(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT name FROM locations WHERE tenant_id = $1 ORDER BY name COLLATE \"C\"",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// A legajo linked to sede `name`, which is also its text (`None`: neither).
fn row(email: &str, name: Option<&str>) -> Linked {
    (
        email.into(),
        name.map(str::to_owned),
        name.map(str::to_owned),
    )
}

#[sqlx::test(migrations = false)]
async fn migration_0046_over_a_database_at_0045_builds_the_catalogue(pool: sqlx::PgPool) {
    migrate(&pool, 1, 45).await;
    let a = company(&pool, "empresa-a").await;
    let b = company(&pool, "empresa-b").await;
    for (email, location) in [
        // "casa central" twice: the most used spelling wins over the ones
        // with capitals.
        ("a1@a.test", Some("casa central")),
        ("a2@a.test", Some(" casa   central  ")),
        ("a3@a.test", Some("Casa Central")),
        ("a4@a.test", Some("CASA CENTRAL")),
        // A tie (one each): the first in byte order, capitals first.
        ("b1@a.test", Some("Sucursal\tRosario")),
        ("b2@a.test", Some("sucursal Rosario")),
        // Left as it is, and blank ones get no sede, nor its blanks.
        ("c1@a.test", Some("Córdoba, planta 2")),
        ("d1@a.test", None),
        ("d2@a.test", Some("")),
        ("d3@a.test", Some(" \t ")),
    ] {
        legajo(&pool, a, email, location).await;
    }
    // Company B has its own "casa central", apart from A's.
    legajo(&pool, b, "z1@b.test", Some("Casa central")).await;
    let others_before: Vec<String> =
        sqlx::query_scalar("SELECT (to_jsonb(e) - 'location')::text FROM employees e ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();

    migrate(&pool, 46, 46).await;

    assert_eq!(
        catalogue(&pool, a).await,
        ["Córdoba, planta 2", "Sucursal Rosario", "casa central"]
    );
    assert_eq!(catalogue(&pool, b).await, ["Casa central"]);
    assert_eq!(
        linked(&pool, a).await,
        [
            row("a1@a.test", Some("casa central")),
            row("a2@a.test", Some("casa central")),
            row("a3@a.test", Some("casa central")),
            row("a4@a.test", Some("casa central")),
            row("b1@a.test", Some("Sucursal Rosario")),
            row("b2@a.test", Some("Sucursal Rosario")),
            row("c1@a.test", Some("Córdoba, planta 2")),
            row("d1@a.test", None),
            row("d2@a.test", None),
            row("d3@a.test", None),
        ]
    );
    assert_eq!(
        linked(&pool, b).await,
        [row("z1@b.test", Some("Casa central"))]
    );
    // Every other column of every legajo as it was, beside the new key.
    let others_after: Vec<String> = sqlx::query_scalar(
        "SELECT (to_jsonb(e) - 'location' - 'location_id')::text FROM employees e ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(others_after, others_before);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_keys_keep_sedes_unique_and_legajos_in_their_company(pool: sqlx::PgPool) {
    let a = crate::tenant::DEMO_ORG_ID;
    let b = company(&pool, "empresa-b").await;
    let insert = |tenant: Uuid, name: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO locations (tenant_id, name) VALUES ($1, $2) RETURNING id",
            )
            .bind(tenant)
            .bind(name)
            .fetch_one(&pool)
            .await
        }
    };
    let rosario = insert(a, "Rosario").await.unwrap();
    // The same name in another case: refused in the company, free in another.
    let clash = insert(a, "ROSARIO")
        .await
        .expect_err("a name once per company");
    assert!(
        clash.to_string().contains("locations_tenant_name_ci_key"),
        "{clash}"
    );
    let theirs = insert(b, "rosario").await.unwrap();
    // Blank or with blanks around: refused.
    for bad in ["", " Rosario"] {
        let error = insert(a, bad).await.expect_err(bad);
        assert!(
            error.to_string().contains("locations_name_check"),
            "{error}"
        );
    }
    // A legajo points at a sede of its own company only, and a sede
    // somebody has cannot be deleted.
    let ana = legajo(&pool, a, "ana@a.test", Some("Rosario")).await;
    let point = |location: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE employees SET location_id = $2 WHERE id = $1")
                .bind(ana)
                .bind(location)
                .execute(&pool)
                .await
        }
    };
    let foreign = point(theirs).await.expect_err("another company's sede");
    assert!(
        foreign.to_string().contains("employees_location_fk"),
        "{foreign}"
    );
    point(rosario).await.unwrap();
    let in_use = sqlx::query("DELETE FROM locations WHERE id = $1")
        .bind(rosario)
        .execute(&pool)
        .await
        .expect_err("a sede somebody has");
    assert!(
        in_use.to_string().contains("employees_location_fk"),
        "{in_use}"
    );
    // Its description holds up to 100 characters.
    let long = sqlx::query("UPDATE locations SET description = $2 WHERE id = $1")
        .bind(rosario)
        .bind("é".repeat(101))
        .execute(&pool)
        .await
        .expect_err("over 100 characters");
    assert!(
        long.to_string()
            .contains("locations_description_length_check"),
        "{long}"
    );
}

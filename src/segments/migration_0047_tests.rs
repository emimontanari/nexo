//! Migration 0047 (T3 of `odd/tasks/segmentacion.md`): it only adds tables
//! to a database at 0046, and their keys hold the rules of the model: the
//! names, the visibility, the order, one value per person and axis (S4),
//! and everything inside its company.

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

/// Runs `sql` (its constants written in it).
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

const A: u128 = 0x0a;
const B: u128 = 0x0b;
const ANA: u128 = 0x1a;
const ZOE: u128 = 0x1b;

/// Two companies with one person each.
async fn companies(pool: &sqlx::PgPool) {
    for (company, slug, person) in [(A, "a", ANA), (B, "b", ZOE)] {
        sqlx::query("INSERT INTO organizations (id, name, slug) VALUES ($1, $2, $2)")
            .bind(id(company))
            .bind(slug)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO employees \
                 (id, tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, $2, 'Ana', 'Prueba', $3 || '@prueba.test', '', '2024-03-01')",
        )
        .bind(id(person))
        .bind(id(company))
        .bind(slug)
        .execute(pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn migration_0047_over_a_database_at_0046_only_adds_empty_tables(pool: sqlx::PgPool) {
    migrate(&pool, 1, 46).await;
    companies(&pool).await;
    let snapshot = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT to_jsonb(e)::text FROM employees e \
             UNION ALL SELECT to_jsonb(o)::text FROM organizations o ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    migrate(&pool, 47, 47).await;
    assert_eq!(snapshot().await, before);
    let rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM segment_axes) + (SELECT count(*) FROM segment_values) \
              + (SELECT count(*) FROM employee_segments)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
}

fn axis(axis: u128, company: u128, name: &str, visibility: &str, position: i32) -> String {
    format!(
        "INSERT INTO segment_axes (id, tenant_id, name, visibility, position) VALUES \
         ('{}', '{}', '{name}', '{visibility}', {position})",
        id(axis),
        id(company)
    )
}

fn value(value: u128, company: u128, axis: u128, name: &str, position: i32) -> String {
    format!(
        "INSERT INTO segment_values (id, tenant_id, axis_id, name, position) VALUES \
         ('{}', '{}', '{}', '{name}', {position})",
        id(value),
        id(company),
        id(axis)
    )
}

fn holds(company: u128, person: u128, axis: u128, value: u128) -> String {
    format!(
        "INSERT INTO employee_segments (tenant_id, employee_id, axis_id, value_id) VALUES \
         ('{}', '{}', '{}', '{}')",
        id(company),
        id(person),
        id(axis),
        id(value)
    )
}

#[sqlx::test]
async fn the_keys_hold_the_rules_of_the_model(pool: sqlx::PgPool) {
    companies(&pool).await;
    for sql in [
        axis(0xa1, A, "Convenio", "todos", 1),
        axis(0xa2, A, "Proyecto", "solo_admin", 2),
        // The same name in another company is its own.
        axis(0xb1, B, "convenio", "propia_y_admin", 1),
        value(0xa11, A, 0xa1, "Comercio", 1),
        value(0xa12, A, 0xa1, "Camioneros", 2),
        // The same name in another axis too.
        value(0xa21, A, 0xa2, "Comercio", 1),
        value(0xb11, B, 0xb1, "Comercio", 1),
        holds(A, ANA, 0xa1, 0xa11),
        holds(A, ANA, 0xa2, 0xa21),
    ] {
        run(&pool, &sql).await;
    }
    for (sql, constraint) in [
        (
            axis(0xa9, A, "CONVENIO", "todos", 9),
            "segment_axes_tenant_name_ci_key",
        ),
        (
            axis(0xa9, A, "Otra", "todos", 2),
            "segment_axes_position_key",
        ),
        (
            axis(0xa9, A, "Otra", "cualquiera", 9),
            "segment_axes_visibility_check",
        ),
        (
            axis(0xa9, A, "ÁREA", "todos", 9),
            "segment_axes_not_system_check",
        ),
        (
            axis(0xa9, A, "sede", "todos", 9),
            "segment_axes_not_system_check",
        ),
        (
            axis(0xa9, A, " Otra", "todos", 9),
            "segment_axes_name_check",
        ),
        (axis(0xa9, A, "", "todos", 9), "segment_axes_name_check"),
        (
            value(0xa19, A, 0xa1, "COMERCIO", 9),
            "segment_values_axis_name_ci_key",
        ),
        (
            value(0xa19, A, 0xa1, "Otro", 2),
            "segment_values_position_key",
        ),
        (
            value(0xa19, A, 0xa1, "Otro ", 9),
            "segment_values_name_check",
        ),
        // A value of another company's axis.
        (value(0xa19, A, 0xb1, "Otro", 9), "segment_values_axis_fk"),
        // A second value of the same axis (S4).
        (holds(A, ANA, 0xa1, 0xa12), "employee_segments_pkey"),
        // A value of another company, or another company's person.
        (holds(B, ZOE, 0xb1, 0xa11), "employee_segments_value_fk"),
        (holds(A, ZOE, 0xa1, 0xa11), "employee_segments_employee_fk"),
        // Nothing cascades.
        (
            format!("DELETE FROM segment_values WHERE id = '{}'", id(0xa11)),
            "employee_segments_value_fk",
        ),
        (
            format!("DELETE FROM segment_axes WHERE id = '{}'", id(0xa1)),
            "segment_values_axis_fk",
        ),
    ] {
        assert_eq!(broken(&pool, &sql).await, constraint, "{sql}");
    }
}

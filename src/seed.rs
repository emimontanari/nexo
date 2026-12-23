//! Idempotent demo seed. Creates the three demo accounts (see README) and
//! the demo company's departments and employees inside the demo
//! organization (`crate::tenant::DEMO_ORG_ID`), the first time the server
//! boots with that organization empty. Everything is written in a single
//! transaction: a failure leaves no partial demo data behind. Boots that
//! seed at once are serialized by a transaction-scoped advisory lock, so
//! the data is written once and every boot succeeds. The seed only runs in
//! `dev` (`NEXO_ENV`, see `seed_on_boot`): a production database is never
//! seeded, not even when its demo organization is empty.

use chrono::NaiveDate;
use leptos::prelude::*;
use std::collections::HashMap;
use uuid::Uuid;

/// One demo employee row:
/// (first, last, email, position, department, manager_email, hire_date, location).
#[cfg(feature = "ssr")]
type SeedEmployee<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    &'a str,
    &'a str,
);

/// Advisory-lock key ("nexoseed") that serializes concurrent seeds.
#[cfg(feature = "ssr")]
const SEED_LOCK_KEY: i64 = 0x6e65_786f_7365_6564;

/// The boot-time seed: runs [`seed`] in `dev` (with the configured
/// `NEXO_DEMO_PASSWORD`) and returns `true`; never touches the database in
/// `prod` and returns `false`.
#[cfg(feature = "ssr")]
pub async fn seed_on_boot(
    config: &crate::config::Config,
    pool: &sqlx::PgPool,
) -> Result<bool, ServerFnError> {
    if !config.seeds_demo() {
        return Ok(false);
    }
    seed(pool, &config.demo_password).await?;
    Ok(true)
}

/// Writes the demo organization; new demo accounts get `demo_password`.
#[cfg(feature = "ssr")]
pub async fn seed(pool: &sqlx::PgPool, demo_password: &str) -> Result<(), ServerFnError> {
    use crate::tenant::DEMO_ORG_ID;

    let mut tx = pool.begin().await?;
    // A concurrent boot waits here until the first one commits, then sees
    // the seeded rows and skips. Released at commit or rollback.
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(SEED_LOCK_KEY)
        .execute(&mut *tx)
        .await?;
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE tenant_id = $1")
        .bind(DEMO_ORG_ID)
        .fetch_one(&mut *tx)
        .await?;

    // Demo accounts (only when `users` is empty; password overridable).
    if existing == 0 {
        let users = [
            ("hr@nexo.dev", "admin"),
            ("lider@nexo.dev", "leader"),
            ("colabora@nexo.dev", "employee"),
        ];

        for (email, role) in users {
            let password_hash = crate::auth::ssr::hash_password(demo_password)
                .map_err(|e| ServerFnError::new(format!("password hashing failed: {e}")))?;
            // Counted as signed in (migration 0039): the demo accounts are
            // in use from the start, not waiting for a first sign-in.
            sqlx::query(
                "INSERT INTO users (tenant_id, email, password_hash, role, first_sign_in_at) \
                 VALUES ($1, $2, $3, $4, now())",
            )
            .bind(DEMO_ORG_ID)
            .bind(email)
            .bind(&password_hash)
            .bind(role)
            .execute(&mut *tx)
            .await?;
            leptos::logging::log!("seeded demo user {email} ({role})");
        }
    }

    // Demo organization: 5 departments, 14 employees, top-down so managers
    // exist before their reports. Only runs when `employees` is empty.
    let employees_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM employees WHERE tenant_id = $1")
            .bind(DEMO_ORG_ID)
            .fetch_one(&mut *tx)
            .await?;
    if employees_count == 0 {
        let departments = [
            "Dirección",
            "Operaciones",
            "Tecnología",
            "Comercial",
            "Recursos Humanos",
        ];
        let mut dept_id = HashMap::new();
        for name in departments {
            let (id,): (Uuid,) = sqlx::query_as(
                "INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id",
            )
            .bind(DEMO_ORG_ID)
            .bind(name)
            .fetch_one(&mut *tx)
            .await?;
            dept_id.insert(name, id);
        }

        // (first, last, email, position, department, manager_email, hire_date, location)
        let employees: &[SeedEmployee] = &[
            (
                "Marta",
                "Ibarra",
                "marta@nexo.dev",
                "CEO",
                "Dirección",
                None,
                "2019-01-02",
                "Quito",
            ),
            (
                "Paula",
                "Herrera",
                "hr@nexo.dev",
                "Jefa de RR.HH.",
                "Recursos Humanos",
                Some("marta@nexo.dev"),
                "2020-03-16",
                "Quito",
            ),
            (
                "Diego",
                "Fuentes",
                "lider@nexo.dev",
                "Líder de Operaciones",
                "Operaciones",
                Some("marta@nexo.dev"),
                "2019-08-05",
                "Buenos Aires",
            ),
            (
                "Ana",
                "Ríos",
                "colabora@nexo.dev",
                "Analista de Operaciones",
                "Operaciones",
                Some("lider@nexo.dev"),
                "2023-09-11",
                "Buenos Aires",
            ),
            (
                "Bruno",
                "Cárdenas",
                "bruno@nexo.dev",
                "Técnico de Planta",
                "Operaciones",
                Some("lider@nexo.dev"),
                "2021-02-01",
                "Quito",
            ),
            (
                "Camila",
                "Ortega",
                "camila@nexo.dev",
                "Coordinadora Logística",
                "Operaciones",
                Some("lider@nexo.dev"),
                "2022-06-13",
                "Remoto",
            ),
            (
                "Sofía",
                "Márquez",
                "sofia@nexo.dev",
                "Tech Lead",
                "Tecnología",
                Some("marta@nexo.dev"),
                "2020-11-09",
                "Remoto",
            ),
            (
                "Iván",
                "Petrov",
                "ivan@nexo.dev",
                "Desarrollador Backend",
                "Tecnología",
                Some("sofia@nexo.dev"),
                "2022-01-10",
                "Remoto",
            ),
            (
                "Julia",
                "Sandoval",
                "julia@nexo.dev",
                "Desarrolladora Frontend",
                "Tecnología",
                Some("sofia@nexo.dev"),
                "2023-03-20",
                "Remoto",
            ),
            (
                "Kevin",
                "Álvarez",
                "kevin@nexo.dev",
                "QA Engineer",
                "Tecnología",
                Some("sofia@nexo.dev"),
                "2024-02-05",
                "Remoto",
            ),
            (
                "Ricardo",
                "Paz",
                "ricardo@nexo.dev",
                "Director Comercial",
                "Comercial",
                Some("marta@nexo.dev"),
                "2019-05-06",
                "Buenos Aires",
            ),
            (
                "Lucía",
                "Fernández",
                "lucia@nexo.dev",
                "Ejecutiva de Ventas",
                "Comercial",
                Some("ricardo@nexo.dev"),
                "2021-09-15",
                "Buenos Aires",
            ),
            (
                "Tomás",
                "Giménez",
                "tomas@nexo.dev",
                "Ejecutivo de Ventas",
                "Comercial",
                Some("ricardo@nexo.dev"),
                "2022-10-03",
                "Quito",
            ),
            (
                "Marcos",
                "Duarte",
                "marcos@nexo.dev",
                "Analista de RR.HH.",
                "Recursos Humanos",
                Some("hr@nexo.dev"),
                "2023-01-23",
                "Quito",
            ),
        ];

        let mut emp_id: HashMap<&str, Uuid> = HashMap::new();
        for (first, last, email, position, department, manager_email, hire_date, location) in
            employees
        {
            let Some(department_id) = dept_id.get(*department) else {
                continue;
            };
            let manager_id = manager_email.and_then(|m| emp_id.get(m)).copied();
            // The position and the sede of the catalogues, each added the
            // first time it is named.
            let (position_id, position) = crate::settings::catalog::ssr::resolve_position(
                &mut tx,
                DEMO_ORG_ID,
                crate::settings::catalog::ssr::EntryChoice::Named(position),
            )
            .await?;
            let (location_id, location) = crate::settings::catalog::ssr::resolve_location(
                &mut tx,
                DEMO_ORG_ID,
                crate::settings::catalog::ssr::EntryChoice::Named(location),
            )
            .await?;
            let (id,): (Uuid,) = sqlx::query_as(
                "INSERT INTO employees \
                 (tenant_id, first_name, last_name, email, position, position_id, \
                  department_id, manager_id, location, hire_date, location_id) \
                 VALUES ($1, $2, $3, $4, $5, $10, $6, $7, $8, $9, $11) RETURNING id",
            )
            .bind(DEMO_ORG_ID)
            .bind(first)
            .bind(last)
            .bind(*email)
            .bind(&position)
            .bind(department_id)
            .bind(manager_id)
            .bind(&location)
            .bind(
                NaiveDate::parse_from_str(hire_date, "%Y-%m-%d")
                    .expect("hardcoded seed dates are valid"),
            )
            .bind(position_id)
            .bind(location_id)
            .fetch_one(&mut *tx)
            .await?;
            emp_id.insert(email, id);
        }

        // Link the demo accounts to their employee records.
        for email in ["hr@nexo.dev", "lider@nexo.dev", "colabora@nexo.dev"] {
            sqlx::query(
                "UPDATE users \
                 SET employee_id = (SELECT id FROM employees \
                                    WHERE email = $1 AND tenant_id = $2) \
                 WHERE email = $1 AND tenant_id = $2",
            )
            .bind(email)
            .bind(DEMO_ORG_ID)
            .execute(&mut *tx)
            .await?;
        }
        leptos::logging::log!("seeded demo organization ({} employees)", emp_id.len());
    }

    tx.commit().await?;
    Ok(())
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use crate::config::{Config, DEFAULT_DEMO_PASSWORD};
    use crate::tenant::DEMO_ORG_ID;

    /// A configuration from exactly these variables.
    fn config(vars: &[(&str, &str)]) -> Config {
        Config::from_lookup(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
        .unwrap()
    }

    const PROD: &[(&str, &str)] = &[
        ("NEXO_ENV", "prod"),
        ("DATABASE_URL", "postgres://app:placeholder@db:5432/nexo"),
    ];

    /// Rows of the tables the demo seed writes: (users, departments, employees).
    async fn seeded_rows(pool: &sqlx::PgPool) -> (i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM users), (SELECT COUNT(*) FROM departments), \
                    (SELECT COUNT(*) FROM employees)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_demo_seed_runs_on_boot_only_in_dev(pool: sqlx::PgPool) {
        let ran = super::seed_on_boot(&config(PROD), &pool).await.unwrap();
        assert!(!ran, "prod never seeds");
        assert_eq!(seeded_rows(&pool).await, (0, 0, 0), "prod writes nothing");

        let ran = super::seed_on_boot(&config(&[]), &pool).await.unwrap();
        assert!(ran, "dev seeds");
        assert_eq!(seeded_rows(&pool).await, (3, 5, 14));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn concurrent_boots_seed_the_demo_org_once(pool: sqlx::PgPool) {
        // Two processes booting against the same empty database at once:
        // both boots succeed and the demo data exists exactly once.
        let (first, second) = tokio::join!(
            super::seed(&pool, DEFAULT_DEMO_PASSWORD),
            super::seed(&pool, DEFAULT_DEMO_PASSWORD)
        );
        first.expect("first boot");
        second.expect("second boot");
        assert_eq!(seeded_rows(&pool).await, (3, 5, 14));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn eight_concurrent_dev_boots_seed_once(pool: sqlx::PgPool) {
        // Eight boots on separate tasks: all succeed, the data exists once,
        // and a later prod boot still writes nothing.
        let boots: Vec<_> = (0..8)
            .map(|_| {
                let pool = pool.clone();
                tokio::spawn(async move { super::seed_on_boot(&config(&[]), &pool).await })
            })
            .collect();
        for boot in boots {
            assert!(boot.await.unwrap().unwrap(), "dev boot seeds");
        }
        assert_eq!(seeded_rows(&pool).await, (3, 5, 14));
        assert!(!super::seed_on_boot(&config(PROD), &pool).await.unwrap());
        assert_eq!(seeded_rows(&pool).await, (3, 5, 14));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn seed_writes_the_demo_org_once(pool: sqlx::PgPool) {
        // Running twice must not duplicate anything (idempotent boot).
        super::seed(&pool, DEFAULT_DEMO_PASSWORD).await.unwrap();
        super::seed(&pool, DEFAULT_DEMO_PASSWORD).await.unwrap();

        for (table, expected) in [("users", 3), ("departments", 5), ("employees", 14)] {
            let (total, in_demo): (i64, i64) = sqlx::query_as(&format!(
                "SELECT COUNT(*), COUNT(*) FILTER (WHERE tenant_id = $1) FROM {table}"
            ))
            .bind(DEMO_ORG_ID)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(
                (total, in_demo),
                (expected, expected),
                "every seeded {table} row belongs to the demo org, exactly once"
            );
        }

        // The three demo accounts are linked to their legajos.
        let linked: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE employee_id IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(linked, 3);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_demo_person_comes_out_active(pool: sqlx::PgPool) {
        use crate::employees::users::{ssr, UserState, UsersInput};

        super::seed(&pool, DEFAULT_DEMO_PASSWORD).await.unwrap();
        let admin = crate::auth::AuthUser {
            id: uuid::Uuid::new_v4(),
            tenant_id: DEMO_ORG_ID,
            email: "hr@nexo.dev".into(),
            role: crate::auth::Role::Admin,
            employee_id: None,
            employee_full_name: None,
        };
        let mut seen = Vec::new();
        let mut after = None;
        for _ in 0..2 {
            let page = ssr::page_at(
                &pool,
                &admin,
                &UsersInput::default(),
                after,
                chrono::Utc::now(),
            )
            .await
            .unwrap();
            assert_eq!(page.total, 14);
            after = page.rows.last().map(|row| row.cursor());
            seen.extend(page.rows.into_iter().map(|row| (row.email, row.state)));
        }
        assert_eq!(seen.len(), 14);
        for (email, state) in seen {
            assert_eq!(state, UserState::Active, "{email}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_demo_legajo_has_a_position_of_the_catalogue(pool: sqlx::PgPool) {
        super::seed(&pool, DEFAULT_DEMO_PASSWORD).await.unwrap();
        let (unlinked, mismatched, positions): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employees WHERE position_id IS NULL), \
                    (SELECT COUNT(*) FROM employees e JOIN positions p ON p.id = e.position_id \
                     WHERE p.name <> e.position OR p.tenant_id <> e.tenant_id), \
                    (SELECT COUNT(*) FROM positions)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((unlinked, mismatched), (0, 0));
        assert!(positions > 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_demo_legajo_has_a_sede_of_the_catalogue(pool: sqlx::PgPool) {
        super::seed(&pool, DEFAULT_DEMO_PASSWORD).await.unwrap();
        let (unlinked, mismatched, locations): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employees WHERE location_id IS NULL), \
                    (SELECT COUNT(*) FROM employees e JOIN locations l ON l.id = e.location_id \
                     WHERE l.name IS DISTINCT FROM e.location OR l.tenant_id <> e.tenant_id), \
                    (SELECT COUNT(*) FROM locations)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((unlinked, mismatched), (0, 0));
        assert!(locations > 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_demo_ceo_has_a_neutral_surname(pool: sqlx::PgPool) {
        super::seed(&pool, DEFAULT_DEMO_PASSWORD).await.unwrap();
        let name: (String, String) = sqlx::query_as(
            "SELECT first_name, last_name FROM employees WHERE email = 'marta@nexo.dev'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(name, ("Marta".to_owned(), "Ibarra".to_owned()));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn demo_accounts_use_the_configured_password(pool: sqlx::PgPool) {
        use argon2::{password_hash::PasswordHash, Argon2, PasswordVerifier};

        let config = config(&[("NEXO_DEMO_PASSWORD", "otra-clave-9")]);
        assert!(super::seed_on_boot(&config, &pool).await.unwrap());
        let hashes: Vec<String> =
            sqlx::query_scalar("SELECT password_hash FROM users ORDER BY email")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(hashes.len(), 3);
        for hash in &hashes {
            let parsed = PasswordHash::new(hash).unwrap();
            assert!(Argon2::default()
                .verify_password(b"otra-clave-9", &parsed)
                .is_ok());
        }
        let parsed = PasswordHash::new(&hashes[0]).unwrap();
        assert!(
            Argon2::default()
                .verify_password(DEFAULT_DEMO_PASSWORD.as_bytes(), &parsed)
                .is_err(),
            "the default password no longer opens the demo accounts"
        );
    }
}

//! Idempotent demo seed. Creates the three demo accounts (see README) the
//! first time the server boots with an empty `users` table. Employee records
//! and the demo organization arrive with the legajo module (task T3).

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

#[cfg(feature = "ssr")]
pub async fn seed(pool: &sqlx::PgPool) -> Result<(), ServerFnError> {
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await?;

    // Demo accounts (only when `users` is empty; password overridable).
    if existing == 0 {
        let demo_password =
            std::env::var("NEXO_DEMO_PASSWORD").unwrap_or_else(|_| "nexo-demo123".to_string());

        let users = [
            ("hr@nexo.dev", "admin"),
            ("lider@nexo.dev", "leader"),
            ("colabora@nexo.dev", "employee"),
        ];

        for (email, role) in users {
            let password_hash = crate::auth::ssr::hash_password(&demo_password)
                .map_err(|e| ServerFnError::new(format!("password hashing failed: {e}")))?;
            sqlx::query("INSERT INTO users (email, password_hash, role) VALUES ($1, $2, $3)")
                .bind(email)
                .bind(&password_hash)
                .bind(role)
                .execute(pool)
                .await?;
            leptos::logging::log!("seeded demo user {email} ({role})");
        }
    }

    // Demo organization: 5 departments, 14 employees, top-down so managers
    // exist before their reports. Only runs when `employees` is empty.
    let employees_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
        .fetch_one(pool)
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
            let (id,): (Uuid,) =
                sqlx::query_as("INSERT INTO departments (name) VALUES ($1) RETURNING id")
                    .bind(name)
                    .fetch_one(pool)
                    .await?;
            dept_id.insert(name, id);
        }

        // (first, last, email, position, department, manager_email, hire_date, location)
        let employees: &[SeedEmployee] = &[
            (
                "Marta",
                "Intertron",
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
            let (id,): (Uuid,) = sqlx::query_as(
                "INSERT INTO employees \
                 (first_name, last_name, email, position, department_id, manager_id, \
                  location, hire_date) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
            )
            .bind(first)
            .bind(last)
            .bind(*email)
            .bind(position)
            .bind(department_id)
            .bind(manager_id)
            .bind(*location)
            .bind(
                NaiveDate::parse_from_str(hire_date, "%Y-%m-%d")
                    .expect("hardcoded seed dates are valid"),
            )
            .fetch_one(pool)
            .await?;
            emp_id.insert(email, id);
        }

        // Link the demo accounts to their employee records.
        for email in ["hr@nexo.dev", "lider@nexo.dev", "colabora@nexo.dev"] {
            sqlx::query(
                "UPDATE users \
                 SET employee_id = (SELECT id FROM employees WHERE email = $1) \
                 WHERE email = $1",
            )
            .bind(email)
            .execute(pool)
            .await?;
        }
        leptos::logging::log!("seeded demo organization ({} employees)", emp_id.len());
    }

    Ok(())
}

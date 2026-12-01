//! Idempotent demo seed. Creates the three demo accounts (see README) the
//! first time the server boots with an empty `users` table. Employee records
//! and the demo organization arrive with the legajo module (task T3).

use leptos::prelude::*;

#[cfg(feature = "ssr")]
pub async fn seed(pool: &sqlx::PgPool) -> Result<(), ServerFnError> {
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await?;
    if existing > 0 {
        return Ok(());
    }

    // Can be overridden for non-demo environments.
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
    Ok(())
}

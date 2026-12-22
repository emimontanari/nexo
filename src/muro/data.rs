//! Muro data that no other module serves: who is looking (name, role and
//! the database's today, for the celebration tabs) and how many people a
//! post would reach. Both are read-only and scoped to the session's tenant.

use crate::auth::Role;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The signed-in viewer as the Muro shows them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewer {
    /// The legajo's full name (the account email without a legajo).
    pub name: String,
    /// Decides the quick-access tiles.
    pub role: Role,
    /// Today as "DD/MM", the celebrations' date format (from the database
    /// clock: the wasm build has none).
    pub today_label: String,
}

/// The viewer of the Muro: name, role and today's date label.
#[server]
pub async fn muro_viewer() -> Result<Viewer, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let today = crate::attendance::ssr::db_today(&pool).await?;
    Ok(Viewer {
        name: user
            .employee_full_name
            .clone()
            .unwrap_or_else(|| user.email.clone()),
        role: user.role,
        today_label: today.format("%d/%m").to_string(),
    })
}

/// "Alcance" of the wall composer: the active people of the caller's
/// organization a post addressed to `department_id` reaches (the whole
/// organization when absent or blank).
#[server]
pub async fn audience_reach(department_id: Option<String>) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};
    use uuid::Uuid;

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallPost)?;
    let pool = pool().await?;
    let department_id = match department_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        None => None,
        Some(text) => Some(Uuid::parse_str(text).map_err(|_| ServerFnError::new("Id inválido."))?),
    };
    ssr::reach_for(&pool, user.tenant_id, department_id).await
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// Active employees of `tenant_id`, or of one of its departments. A
    /// department of another tenant matches nobody (the tenant filter
    /// comes first), so its existence never leaks.
    pub async fn reach_for(
        pool: &PgPool,
        tenant_id: Uuid,
        department_id: Option<Uuid>,
    ) -> Result<i64, ServerFnError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM employees \
             WHERE tenant_id = $1 AND status = 'active' \
               AND ($2::uuid IS NULL OR department_id = $2)",
        )
        .bind(tenant_id)
        .bind(department_id)
        .fetch_one(pool)
        .await?;
        Ok(count)
    }
}

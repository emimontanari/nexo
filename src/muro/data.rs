//! Muro data that no other module serves: who is looking (name, role and
//! the database's today, for the celebration tabs). Read-only.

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

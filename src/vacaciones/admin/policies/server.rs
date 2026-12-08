//! Server fns of the "Políticas" tab (S1–S5): admin only (checked in each
//! one), always inside the caller's organization; every value is checked
//! here before anything is written.

use leptos::prelude::*;

use super::types::{PolicyPage, RequestRulesInput};

/// The company's policy, its zone and its latest changes.
#[server]
pub async fn admin_leave_policy() -> Result<PolicyPage, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::db::load(&pool, admin.tenant_id).await
}

/// The carry-over and first-year rules, from the next period on.
#[server]
pub async fn save_balance_policy(
    carry_over: String,
    first_year: String,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::save::save_balance(&pool, &admin, &carry_over, &first_year).await
}

/// The request rules, in force at once.
#[server]
pub async fn save_request_rules(input: RequestRulesInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::save::save_rules(&pool, &admin, &input).await
}

/// The company's time zone, in force at once.
#[server]
pub async fn save_time_zone(time_zone: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::save::save_zone(&pool, &admin, &time_zone).await
}

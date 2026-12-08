//! Server fns of the "Políticas" tab (S1–S5): admin only (checked in each
//! one), always inside the caller's organization; every value is checked
//! here before anything is written.

use leptos::prelude::*;

use super::holiday_types::HolidayInput;
use super::limits::{AreaQuotaInput, BlockedDateInput};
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

/// The cap of each área (S6), in force at once.
#[server]
pub async fn save_area_quotas(quotas: Vec<AreaQuotaInput>) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::limits_db::save_quotas(&pool, &admin, &quotas).await
}

/// Adds or changes a blocked period (S7), in force at once.
#[server]
pub async fn save_blocked_date(input: BlockedDateInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::limits_db::save_blocked(&pool, &admin, &input).await
}

/// Deletes a blocked period (S7).
#[server]
pub async fn delete_blocked_date(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::limits_db::delete_blocked(&pool, &admin, &id).await
}

/// Adds or changes a holiday of the company (S8).
#[server]
pub async fn save_holiday(input: HolidayInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::holiday_db::save(&pool, &admin, &input).await
}

/// Deletes a holiday of the company (S8).
#[server]
pub async fn delete_holiday(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::holiday_db::delete(&pool, &admin, &id).await
}

/// Adds the national holidays of `year` whose day the company has none
/// on (S8); answers how many it added.
#[server]
pub async fn load_national_holidays(year: i32) -> Result<u32, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    super::holiday_db::load_missing(&pool, &admin, year).await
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

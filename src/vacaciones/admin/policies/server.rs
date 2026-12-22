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
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::db::load(&pool, admin.tenant_id).await
    };
    crate::leaves::failures::logged("admin_leave_policy", admin.tenant_id, result.await)
}

/// The carry-over and first-year rules, from the next period on.
#[server]
pub async fn save_balance_policy(
    carry_over: String,
    first_year: String,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::save::save_balance(&pool, &admin, &carry_over, &first_year).await
    };
    crate::leaves::failures::logged("save_balance_policy", admin.tenant_id, result.await)
}

/// The request rules, in force at once.
#[server]
pub async fn save_request_rules(input: RequestRulesInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::save::save_rules(&pool, &admin, &input).await
    };
    crate::leaves::failures::logged("save_request_rules", admin.tenant_id, result.await)
}

/// The cap of each área (S6), in force at once.
#[server]
pub async fn save_area_quotas(quotas: Vec<AreaQuotaInput>) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::limits_db::save_quotas(&pool, &admin, &quotas).await
    };
    crate::leaves::failures::logged("save_area_quotas", admin.tenant_id, result.await)
}

/// Adds or changes a blocked period (S7), in force at once.
#[server]
pub async fn save_blocked_date(input: BlockedDateInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::limits_db::save_blocked(&pool, &admin, &input).await
    };
    crate::leaves::failures::logged("save_blocked_date", admin.tenant_id, result.await)
}

/// Deletes a blocked period (S7).
#[server]
pub async fn delete_blocked_date(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::limits_db::delete_blocked(&pool, &admin, &id).await
    };
    crate::leaves::failures::logged("delete_blocked_date", admin.tenant_id, result.await)
}

/// Adds or changes a holiday of the company (S8).
#[server]
pub async fn save_holiday(input: HolidayInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::holiday_db::save(&pool, &admin, &input).await
    };
    crate::leaves::failures::logged("save_holiday", admin.tenant_id, result.await)
}

/// Deletes a holiday of the company (S8).
#[server]
pub async fn delete_holiday(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::holiday_db::delete(&pool, &admin, &id).await
    };
    crate::leaves::failures::logged("delete_holiday", admin.tenant_id, result.await)
}

/// Adds the national holidays of `year` whose day the company has none
/// on (S8); answers how many it added.
#[server]
pub async fn load_national_holidays(year: i32) -> Result<u32, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeavePolicies).await?;
    let result = async {
        let pool = pool().await?;
        super::holiday_db::load_missing(&pool, &admin, year).await
    };
    crate::leaves::failures::logged("load_national_holidays", admin.tenant_id, result.await)
}

/// The company's time zone, in force at once.
#[server]
pub async fn save_time_zone(time_zone: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::SettingsGeneral).await?;
    let result = async {
        let pool = pool().await?;
        super::save::save_zone(&pool, &admin, &time_zone).await
    };
    crate::leaves::failures::logged("save_time_zone", admin.tenant_id, result.await)
}

/// Fixes the approver of a person or of an área (S8 of
/// `odd/tasks/vacaciones-cierre.md`), in force at once.
#[server]
pub async fn save_approver_rule(
    input: super::approvers::ApproverRuleInput,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveApprovers).await?;
    let result = async {
        let pool = pool().await?;
        super::approver_db::save_rule(&pool, &admin, &input).await
    };
    crate::leaves::failures::logged("save_approver_rule", admin.tenant_id, result.await)
}

/// Removes the approver rule `id` (S8).
#[server]
pub async fn delete_approver_rule(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveApprovers).await?;
    let result = async {
        let pool = pool().await?;
        super::approver_db::delete_rule(&pool, &admin, &id).await
    };
    crate::leaves::failures::logged("delete_approver_rule", admin.tenant_id, result.await)
}

/// Designates an approver's substitute for a range of days (S8).
#[server]
pub async fn save_approver_substitute(
    input: super::approvers::SubstituteInput,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveApprovers).await?;
    let result = async {
        let pool = pool().await?;
        super::approver_db::save_substitute(&pool, &admin, &input).await
    };
    crate::leaves::failures::logged("save_approver_substitute", admin.tenant_id, result.await)
}

/// Removes the substitution `id` (S8).
#[server]
pub async fn delete_approver_substitute(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveApprovers).await?;
    let result = async {
        let pool = pool().await?;
        super::approver_db::delete_substitute(&pool, &admin, &id).await
    };
    crate::leaves::failures::logged("delete_approver_substitute", admin.tenant_id, result.await)
}

/// Turns the company's hours bank on or off (S3 of
/// `odd/tasks/licencias-referencia.md`), in force at once.
#[server]
pub async fn save_hours_bank(enabled: bool) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::HoursBank).await?;
    let result = async {
        let pool = pool().await?;
        crate::leaves::hours::ssr::set_enabled(&pool, &admin, enabled).await
    };
    crate::leaves::failures::logged("save_hours_bank", admin.tenant_id, result.await)
}

/// Loads extra hours for a person of the company (S3), under the policy
/// lock and with its change-log row.
#[server]
pub async fn add_hours_extra(
    employee_id: String,
    hours: String,
    reason: String,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::HoursBank).await?;
    let result = async {
        let pool = pool().await?;
        crate::leaves::hours::ssr::add_extra(&pool, &admin, &employee_id, &hours, &reason).await
    };
    crate::leaves::failures::logged("add_hours_extra", admin.tenant_id, result.await)
}

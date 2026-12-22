//! Server fns of the leave-type catalog (S1–S3): admin only, always inside
//! the caller's organization. An unknown, malformed or other-tenant id
//! gets [`NOT_FOUND`](super::types::NOT_FOUND), and nothing is written.

use leptos::prelude::*;
use uuid::Uuid;

use super::types::{AdminLeaveType, LeaveTypeInput};

/// Every leave type of the organization (archived ones too), with how many
/// requests use each one.
#[server]
pub async fn admin_leave_types() -> Result<Vec<AdminLeaveType>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::list(&pool, admin.tenant_id).await
    };
    crate::leaves::failures::logged("admin_leave_types", admin.tenant_id, result.await)
}

/// Creates a leave type; its code is generated from the name.
#[server]
pub async fn create_leave_type(input: LeaveTypeInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::create(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::logged("create_leave_type", admin.tenant_id, result.await)
}

/// Changes the name, icon and balance rule of a leave type.
#[server]
pub async fn update_leave_type(id: String, input: LeaveTypeInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update(&pool, admin.tenant_id, &id, &input).await
    };
    crate::leaves::failures::logged("update_leave_type", admin.tenant_id, result.await)
}

/// Archives a leave type: no longer offered for new requests.
#[server]
pub async fn archive_leave_type(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_archived(&pool, admin.tenant_id, &id, true).await
    };
    crate::leaves::failures::logged("archive_leave_type", admin.tenant_id, result.await)
}

/// Offers an archived leave type again.
#[server]
pub async fn unarchive_leave_type(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_archived(&pool, admin.tenant_id, &id, false).await
    };
    crate::leaves::failures::logged("unarchive_leave_type", admin.tenant_id, result.await)
}

/// Deletes a leave type no request uses.
#[server]
pub async fn delete_leave_type(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::delete(&pool, admin.tenant_id, &id).await
    };
    crate::leaves::failures::logged("delete_leave_type", admin.tenant_id, result.await)
}

/// Shows (`visible`) or hides a leave type from people: its card and the
/// request drawer (S5 of `odd/tasks/licencias-referencia.md`).
#[server]
pub async fn set_leave_type_visible(id: String, visible: bool) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::set_visible(&pool, admin.tenant_id, &id, visible).await
    };
    crate::leaves::failures::logged("set_leave_type_visible", admin.tenant_id, result.await)
}

/// Moves a leave type one place `up` (or down) in the order of the cards,
/// the request drawer and this list (S5).
#[server]
pub async fn move_leave_type(id: String, up: bool) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveTypes).await?;
    let result = async {
        let pool = pool().await?;
        ssr::move_type(&pool, admin.tenant_id, &id, up).await
    };
    crate::leaves::failures::logged("move_leave_type", admin.tenant_id, result.await)
}

/// The database side of these server fns (also used by the tests).
#[cfg(feature = "ssr")]
pub use super::db as ssr;

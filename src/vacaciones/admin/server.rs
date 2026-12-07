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
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    ssr::list(&pool, admin.tenant_id).await
}

/// Creates a leave type; its code is generated from the name.
#[server]
pub async fn create_leave_type(input: LeaveTypeInput) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    ssr::create(&pool, admin.tenant_id, &input).await
}

/// Changes the name, icon and balance rule of a leave type.
#[server]
pub async fn update_leave_type(id: String, input: LeaveTypeInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    ssr::update(&pool, admin.tenant_id, &id, &input).await
}

/// Archives a leave type: no longer offered for new requests.
#[server]
pub async fn archive_leave_type(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    ssr::set_archived(&pool, admin.tenant_id, &id, true).await
}

/// Offers an archived leave type again.
#[server]
pub async fn unarchive_leave_type(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    ssr::set_archived(&pool, admin.tenant_id, &id, false).await
}

/// Deletes a leave type no request uses.
#[server]
pub async fn delete_leave_type(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    ssr::delete(&pool, admin.tenant_id, &id).await
}

/// The database side of these server fns (also used by the tests).
#[cfg(feature = "ssr")]
pub use super::db as ssr;

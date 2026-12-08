//! Who cancelled a request and when (S8 of
//! `odd/tasks/vacaciones-periodo-lct.md`), stored apart from who approved
//! it (`leave_requests.cancelled_by`, `cancelled_at`), for the detail
//! drawer and the final settlement.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The cancellation of a cancelled request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cancellation {
    /// The canceller's legajo name ([`super::detail::HR`] for an account
    /// without one).
    pub by: String,
    /// The day it was cancelled, in the company's zone.
    pub on: NaiveDate,
    /// Someone other than the person cancelled it: an admin deactivating
    /// the legajo (S6), the only one who can.
    pub by_offboarding: bool,
    /// It had been approved before: the drawer keeps the approver as
    /// "Aprobada por".
    pub was_approved: bool,
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::Cancellation;
    use crate::vacaciones::detail::HR;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The cancellation of a request of legajo `requester` in `tenant`,
    /// cancelled by user `by` on `on`. `approved_by` is the request's
    /// stored approver: a cancelled request only keeps one when it had
    /// been approved (a rejected one is never cancelled).
    pub async fn load(
        pool: &PgPool,
        tenant: Uuid,
        requester: Uuid,
        by: Uuid,
        on: NaiveDate,
        approved_by: Option<Uuid>,
    ) -> Result<Cancellation, ServerFnError> {
        let canceller: Option<(Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT (e.first_name || ' ' || e.last_name), u.employee_id \
             FROM users u \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.id = $1 AND u.tenant_id = $2",
        )
        .bind(by)
        .bind(tenant)
        .fetch_optional(pool)
        .await?;
        let (name, legajo) = canceller.unwrap_or((None, None));
        Ok(Cancellation {
            by: name.unwrap_or_else(|| HR.to_owned()),
            on,
            by_offboarding: legajo != Some(requester),
            was_approved: approved_by.is_some(),
        })
    }
}

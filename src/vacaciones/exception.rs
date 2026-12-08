//! A request loaded as RR.HH.'s exception (S9 of
//! `odd/tasks/politicas-empresa.md`, `leave_requests.exception_*`), for
//! the detail drawer: who loaded it, the day and why. Everyone who may
//! open the detail sees it (the person, their leader, admins).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The exception of a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exception {
    /// The admin's legajo name ([`super::detail::HR`] for an account
    /// without one).
    pub by: String,
    /// The day it was loaded, in the company's zone.
    pub on: NaiveDate,
    pub reason: String,
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::Exception;
    use crate::vacaciones::detail::HR;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The exception loaded by user `by` of `tenant` on `on`. An author
    /// the company cannot name (none, a user that is not the tenant's, an
    /// account without a legajo) is [`HR`], as in the cancellation trail.
    pub async fn load(
        pool: &PgPool,
        tenant: Uuid,
        by: Option<Uuid>,
        on: NaiveDate,
        reason: String,
    ) -> Result<Exception, ServerFnError> {
        let Some(by) = by else {
            return Ok(Exception {
                by: HR.to_owned(),
                on,
                reason,
            });
        };
        let name: Option<Option<String>> = sqlx::query_scalar(
            "SELECT (e.first_name || ' ' || e.last_name) \
             FROM users u \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.id = $1 AND u.tenant_id = $2",
        )
        .bind(by)
        .bind(tenant)
        .fetch_optional(pool)
        .await?;
        Ok(Exception {
            by: name.flatten().unwrap_or_else(|| HR.to_owned()),
            on,
            reason,
        })
    }
}

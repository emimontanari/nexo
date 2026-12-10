//! Who loaded a request (S3 of `odd/tasks/vacaciones-cierre.md`,
//! `leave_requests.created_by`), for the detail drawer's "Cargada por":
//! only when it was someone else than the person.

#[cfg(feature = "ssr")]
pub mod ssr {
    use crate::vacaciones::detail::HR;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The name to show as the author of a request of legajo `requester`
    /// in `tenant`, loaded by user `created_by`: `None` when nobody is
    /// recorded (a request from before authors were kept) or the author is
    /// the person's own account; [`HR`] when the company cannot name the
    /// author (an account without a legajo, or not of the tenant).
    pub async fn loaded_by(
        pool: &PgPool,
        tenant: Uuid,
        requester: Uuid,
        created_by: Option<Uuid>,
    ) -> Result<Option<String>, ServerFnError> {
        let Some(created_by) = created_by else {
            return Ok(None);
        };
        let author: Option<(Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT u.employee_id, (e.first_name || ' ' || e.last_name) \
             FROM users u \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.id = $1 AND u.tenant_id = $2",
        )
        .bind(created_by)
        .bind(tenant)
        .fetch_optional(pool)
        .await?;
        Ok(match author {
            Some((Some(legajo), _)) if legajo == requester => None,
            Some((_, Some(name))) => Some(name),
            _ => Some(HR.to_owned()),
        })
    }
}

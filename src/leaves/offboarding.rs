//! A person leaves the company (S6 of `odd/tasks/vacaciones-periodo-lct.md`):
//! their leave requests that have not started yet are cancelled, so they
//! stop taking room in the área calendar and their days go back to the
//! balance. Requests already started or finished stay as they are: they
//! are the history the final settlement (LCT art. 156) is based on.
//!
//! Before deactivating, the legajo form says how many would be cancelled
//! ([`FutureLeave`], [`confirmation_text`]); the count and the
//! cancellation share one SQL predicate, so they cannot drift.

use serde::{Deserialize, Serialize};

/// The leave requests of a person that deactivating them would cancel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FutureLeave {
    pub pending: i64,
    pub approved: i64,
}

impl FutureLeave {
    pub fn total(&self) -> i64 {
        self.pending + self.approved
    }
}

/// "1 aprobada", "2 pendientes".
fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What the confirmation of a deactivation says about `leave`. The legajo
/// can be reactivated afterwards (S11 of `odd/tasks/vacaciones-cierre.md`),
/// but the requests it cancels are not restored.
pub fn confirmation_text(leave: &FutureLeave) -> String {
    let n = leave.total();
    if n == 0 {
        return "No tiene solicitudes de licencia futuras.".to_owned();
    }
    let (verb, noun) = if n == 1 {
        ("va", "solicitud de licencia futura")
    } else {
        ("van", "solicitudes de licencia futuras")
    };
    format!(
        "Se {verb} a cancelar {n} {noun} ({}, {}) y sus fechas quedan libres. \
         Podés reactivar el legajo después, pero estas solicitudes no se restauran.",
        count(leave.approved, "aprobada", "aprobadas"),
        count(leave.pending, "pendiente", "pendientes"),
    )
}

#[cfg(feature = "ssr")]
pub use self::ssr::{cancel_future_requests, count_future_requests};

#[cfg(feature = "ssr")]
mod ssr {
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgConnection;
    use uuid::Uuid;

    use super::FutureLeave;

    /// The requests of employee `$2` in tenant `$1` that have not started
    /// on day `$3`: pending or approved, starting after it.
    const NOT_STARTED: &str = "tenant_id = $1 AND employee_id = $2 \
         AND status IN ('pending', 'approved') AND start_date > $3";

    /// How many requests of `employee_id` in `tenant_id`
    /// [`cancel_future_requests`] would cancel on `today`, by status.
    /// Read-only.
    pub async fn count_future_requests(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        today: NaiveDate,
    ) -> Result<FutureLeave, ServerFnError> {
        let (pending, approved): (i64, i64) = sqlx::query_as(&format!(
            "SELECT COUNT(*) FILTER (WHERE status = 'pending'), \
                    COUNT(*) FILTER (WHERE status = 'approved') \
             FROM leave_requests WHERE {NOT_STARTED}"
        ))
        .bind(tenant_id)
        .bind(employee_id)
        .bind(today)
        .fetch_one(&mut *conn)
        .await?;
        Ok(FutureLeave { pending, approved })
    }

    /// Cancels the pending and approved requests of `employee_id` in
    /// `tenant_id` that start after `today`, storing `actor_id` and the
    /// moment as the cancellation (`cancelled_by`, `cancelled_at`, S8):
    /// an approved one keeps who approved it and when. Rejected and
    /// cancelled ones are left alone. Takes the employee's balance lock first
    /// ([`crate::leaves::ssr::lock_balance`]), so an approval of the same
    /// person either lands before (and is cancelled here) or finds the
    /// request no longer pending. Returns how many were cancelled.
    pub async fn cancel_future_requests(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        actor_id: Uuid,
        today: NaiveDate,
    ) -> Result<u64, ServerFnError> {
        crate::leaves::ssr::lock_balance(&mut *conn, "leave", tenant_id, employee_id).await?;
        let cancelled = sqlx::query(&format!(
            "UPDATE leave_requests \
             SET status = 'cancelled', cancelled_by = $4, cancelled_at = now() \
             WHERE {NOT_STARTED}"
        ))
        .bind(tenant_id)
        .bind(employee_id)
        .bind(today)
        .bind(actor_id)
        .execute(&mut *conn)
        .await?;
        Ok(cancelled.rows_affected())
    }
}

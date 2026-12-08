//! A person leaves the company (S6 of `odd/tasks/vacaciones-periodo-lct.md`):
//! their leave requests that have not started yet are cancelled, so they
//! stop taking room in the área calendar and their days go back to the
//! balance. Requests already started or finished stay as they are: they
//! are the history the final settlement (LCT art. 156) is based on.

use chrono::NaiveDate;
use leptos::prelude::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Cancels the pending and approved requests of `employee_id` in
/// `tenant_id` that start after `today`, stored like a cancellation
/// (`actor_id` and the moment). Rejected and cancelled ones are left
/// alone. Takes the employee's balance lock first
/// ([`super::ssr::lock_balance`]), so an approval of the same person
/// either lands before (and is cancelled here) or finds the request no
/// longer pending. Returns how many were cancelled.
pub async fn cancel_future_requests(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    employee_id: Uuid,
    actor_id: Uuid,
    today: NaiveDate,
) -> Result<u64, ServerFnError> {
    super::ssr::lock_balance(&mut *conn, "leave", tenant_id, employee_id).await?;
    let cancelled = sqlx::query(
        "UPDATE leave_requests \
         SET status = 'cancelled', approver_id = $3, decided_at = now() \
         WHERE tenant_id = $1 AND employee_id = $2 \
           AND status IN ('pending', 'approved') AND start_date > $4",
    )
    .bind(tenant_id)
    .bind(employee_id)
    .bind(actor_id)
    .bind(today)
    .execute(&mut *conn)
    .await?;
    Ok(cancelled.rows_affected())
}

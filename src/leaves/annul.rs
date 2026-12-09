//! Annulling an approved request (S5 of `odd/tasks/vacaciones-cierre.md`):
//! whoever may decide it (S8: the configured approver, a substitute in
//! force, the person's leader or an admin of the company) takes it back,
//! with a mandatory reason. The request becomes `annulled`: its days
//! return to the balance and its dates are free again, because every
//! balance, calendar, overlap and quota reader (and the exclusion
//! constraint of 0020) counts only pending and approved requests. Who
//! annulled it, when and why are stored in their own columns
//! (`annulled_by`, `annulled_at`, `annulment_reason`, migration 0022);
//! who approved it and when stay as they were. It may be annulled after
//! the leave started or ended: it is recorded. The person never annuls
//! their own request: they ask their leader.

use leptos::prelude::*;

/// Annuls the approved request `id` with `reason`, for an admin of the
/// tenant or the Leader who manages its person ([`ssr::annul`]).
#[server]
pub async fn annul_leave(id: String, reason: Option<String>) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;
    use crate::leaves::failures::logged;

    let user = require_any_role(&[Role::Leader]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::annul(&pool, &user, &id, reason.as_deref()).await
    };
    logged("annul_leave", user.tenant_id, result.await)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use crate::auth::AuthUser;
    use crate::leaves::approver::ssr::Deciders;
    use crate::leaves::ssr::{ensure_active_user, lock_balance, REQUEST_NOT_FOUND};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// Annulling one's own request, even as an admin.
    pub const OWN_REQUEST: &str = "No podés anular tu propia solicitud.";

    /// Annulling a request that is not (or no longer) approved.
    pub const NOT_APPROVED: &str = "Solo se puede anular una solicitud aprobada.";

    /// Annulling a request of someone whose legajo is inactive.
    pub const INACTIVE_REQUESTER: &str =
        "Esa persona tiene el legajo inactivo: su solicitud ya no se puede anular.";

    /// The permission error of a caller without authority.
    const DENIED: &str = "No tenés permisos para esta acción.";

    /// Whether `user` may annul a request of `requester_id` now: it is
    /// approved, it is not their own, they are one of its [`Deciders`] (or an
    /// admin, whose override stands) and the person is still active. The
    /// list and detail payloads use it, so they match [`annul`].
    pub fn can_annul(
        user: &AuthUser,
        requester_id: Uuid,
        deciders: &Deciders,
        requester_active: bool,
        status: &str,
    ) -> bool {
        status == "approved"
            && requester_active
            && crate::leaves::approver::ssr::decides(user, requester_id, deciders)
    }

    /// Annuls request `raw_id` for `user` (see the module docs). In order:
    /// an unknown, malformed or other-tenant id is not found; one's own
    /// request and a caller without authority are refused before the
    /// status is looked at, so they learn nothing about it; then only an
    /// approved request of an active person, with a valid reason
    /// ([`crate::leaves::reasons::annulment_reason`]). The write runs under
    /// the person's balance lock and is conditional on the request still
    /// being approved, so of two concurrent annulments (or an annulment and
    /// an offboarding) exactly one lands. `approver_id` and `decided_at`
    /// are never touched.
    pub async fn annul(
        pool: &PgPool,
        user: &AuthUser,
        raw_id: &str,
        reason: Option<&str>,
    ) -> Result<(), ServerFnError> {
        let tenant_id = user.tenant_id;
        ensure_active_user(&mut *pool.acquire().await?, tenant_id, user.id).await?;
        let not_found = || ServerFnError::new(REQUEST_NOT_FOUND);
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| not_found())?;
        let row: Option<(Uuid, String, bool, String, String, Option<i32>)> = sqlx::query_as(
            "SELECT e.id, lr.status, e.status = 'active', lt.code, lt.unit, lr.hours \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             WHERE lr.id = $1 AND lr.tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(pool)
        .await?;
        let Some((requester_id, status, active, code, unit, hours)) = row else {
            return Err(not_found());
        };
        if user.employee_id == Some(requester_id) {
            return Err(ServerFnError::new(OWN_REQUEST));
        }
        // S8: the same resolution `decide` uses (a person's rule, their
        // área's, their manager, the admins; a substitute in force included).
        let deciders =
            crate::leaves::approver::ssr::resolve_at(pool, tenant_id, requester_id).await?;
        if !crate::leaves::approver::ssr::decides(user, requester_id, &deciders) {
            return Err(ServerFnError::new(DENIED));
        }
        if status != "approved" {
            return Err(ServerFnError::new(NOT_APPROVED));
        }
        if !active {
            return Err(ServerFnError::new(INACTIVE_REQUESTER));
        }
        let reason =
            crate::leaves::reasons::annulment_reason(reason).map_err(ServerFnError::new)?;

        let bank_minutes = if unit == crate::leaves::hours::UNIT_HOURS
            && code == crate::leaves::hours::BANK_CODE
        {
            hours.map_or(0, |hours| {
                crate::leaves::hours::minutes_from_hours(i64::from(hours))
            })
        } else {
            0
        };
        let mut tx = pool.begin().await?;
        lock_balance(&mut tx, "leave", tenant_id, requester_id).await?;
        if bank_minutes > 0 {
            lock_balance(&mut tx, "hours", tenant_id, requester_id).await?;
        }
        let annulled = sqlx::query(
            "UPDATE leave_requests lr \
             SET status = 'annulled', annulled_by = $1, annulled_at = now(), \
                 annulment_reason = $2 \
             WHERE lr.id = $3 AND lr.tenant_id = $4 AND lr.status = 'approved' \
               AND EXISTS (SELECT 1 FROM employees e \
                           WHERE e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
                             AND e.status = 'active')",
        )
        .bind(user.id)
        .bind(&reason)
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
        if annulled.rows_affected() == 0 {
            let still_approved: bool = sqlx::query_scalar(
                "SELECT status = 'approved' FROM leave_requests WHERE id = $1 AND tenant_id = $2",
            )
            .bind(id)
            .bind(tenant_id)
            .fetch_one(&mut *tx)
            .await?;
            return Err(ServerFnError::new(if still_approved {
                INACTIVE_REQUESTER
            } else {
                NOT_APPROVED
            }));
        }
        // S3 of `licencias-referencia`: an annulled hours request returns
        // its hours to the bank, whatever the company's switch says now.
        if bank_minutes > 0 {
            crate::leaves::hours::ssr::refund(&mut tx, tenant_id, requester_id, bank_minutes)
                .await?;
        }
        // S7: the person is told, with the reason, in this transaction.
        crate::vacaciones::notices::ssr::resolved(&mut tx, tenant_id, id, user.id).await?;
        tx.commit().await?;
        Ok(())
    }
}

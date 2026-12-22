//! "Detalle de la solicitud" (S8 of `odd/tasks/vacaciones-humand.md`):
//! one request with what its viewer may see.
//!
//! Who may open it (checked on the server, within the session's tenant):
//! the person who asked, who reads their team (`vacaciones.ver_equipo`:
//! their leader, admins; T9 of `odd/tasks/usuarios-roles-ajustes.md`) and
//! whoever decides it (S8 of `odd/tasks/vacaciones-cierre.md`: the
//! configured approver or a substitute in force, Líder or not: S19).
//! Anyone else, another tenant's request, an unknown or a malformed id get
//! the same [`NOT_FOUND`] error, so the answer never tells whether the
//! request exists.
//!
//! The approver view (leader or admin, not the person) adds who asked and
//! their remaining balance for capped types. The person's own view never
//! carries those fields: they stay `None` in the payload.

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The one error for a request the viewer may not open (also unknown,
/// malformed and other tenants' ids).
pub const NOT_FOUND: &str = "No encontramos esa solicitud.";

/// "Responsable de respuesta" when nobody leads the person (or an admin
/// without a legajo decided).
pub const HR: &str = "Recursos Humanos";

/// Who asked (approver view only).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requester {
    pub id: Uuid,
    pub name: String,
    /// Their department, or their position without one.
    pub area: String,
}

/// One request as its detail panel shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestDetail {
    pub id: Uuid,
    pub leave_type_name: String,
    /// `days` or `hours` (S2 of `odd/tasks/licencias-referencia.md`).
    #[serde(default)]
    pub leave_type_unit: String,
    /// An hours request's total hours; `None` for a day request.
    #[serde(default)]
    pub hours: Option<i32>,
    /// `pending`, `approved`, `rejected`, `cancelled` or `annulled`.
    pub status: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    /// Calendar days, both ends included.
    pub days: i64,
    /// The day it was asked for, in the company's zone.
    pub requested_on: NaiveDate,
    /// The comment for whoever approves, if any.
    pub reason: Option<String>,
    /// "Responsable de respuesta": who decided it when stored, otherwise
    /// the person's effective approver ([`crate::leaves::approver`]) or
    /// [`HR`].
    pub responder: String,
    /// A substitute in force decides it: the last day of their range
    /// ("hasta el 5/1").
    #[serde(default)]
    pub responder_until: Option<NaiveDate>,
    /// Approver view only.
    pub requester: Option<Requester>,
    /// Approver view, capped types only: the person's balance for the
    /// vacation period of the request's start ("Saldo disponible" is its
    /// remaining days: approved days deducted, pending not).
    pub balance: Option<crate::leaves::LeaveSummary>,
    /// The viewer may approve or reject it now (approver view, pending).
    pub can_decide: bool,
    /// The viewer asked for it and may still cancel it (pending).
    pub can_cancel: bool,
    /// The viewer decides as an admin who does not lead the person.
    pub as_admin: bool,
    /// Approver view of a pending request of a type that deducts balance:
    /// its warnings (S5 of `odd/tasks/vacaciones-periodo-lct.md`), with
    /// the day it was asked for as the notice's reference. They never
    /// block the decision.
    pub warnings: Vec<crate::leaves::warnings::LeaveWarning>,
    /// A cancelled request: who cancelled it and when (S8 of
    /// `odd/tasks/vacaciones-periodo-lct.md`).
    #[serde(default)]
    pub cancellation: Option<super::cancellation::Cancellation>,
    /// Loaded as RR.HH.'s exception: by whom, when and why (S9 of
    /// `odd/tasks/politicas-empresa.md`); every viewer sees it.
    #[serde(default)]
    pub exception: Option<super::exception::Exception>,
    /// "Cargada por": who loaded it, only when that was not the person (S3
    /// of `odd/tasks/vacaciones-cierre.md`, [`super::author`]); every
    /// viewer sees it.
    #[serde(default)]
    pub loaded_by: Option<String>,
    /// The rejection's reason, the annulment and the annul action (S4, S5
    /// of `odd/tasks/vacaciones-cierre.md`); every viewer sees the first
    /// two.
    #[serde(default)]
    pub resolution: super::resolution::Resolution,
    /// The person's hours bank (balance and latest movements) for an hours
    /// request, when the company enabled it (S3 of
    /// `odd/tasks/licencias-referencia.md`).
    #[serde(default)]
    pub hours_bank: Option<crate::leaves::hours::HoursBank>,
}

/// The detail of request `id` for the session's user.
#[server]
pub async fn leave_request_detail(id: String) -> Result<RequestDetail, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    let result = async {
        let detail = ssr::detail_with(&pool().await?, &user, &grants, &id).await?;
        // The person's own view (no requester shown) is one's own request
        // (`vacaciones.solicitar`); the team's asks `vacaciones.ver_equipo`
        // or deciding it ([`ssr::detail_with`]).
        if detail.requester.is_none() {
            grants.check_own(Permission::LeaveRequestOwn)?;
        }
        Ok(detail)
    };
    crate::leaves::failures::logged("leave_request_detail", user.tenant_id, result.await)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{RequestDetail, Requester, HR, NOT_FOUND};
    use crate::auth::AuthUser;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// A request with its type and the person who asked, read within one
    /// tenant.
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        leave_type_name: String,
        leave_type_unit: String,
        hours: Option<i32>,
        deducts_balance: bool,
        status: String,
        start_date: NaiveDate,
        end_date: NaiveDate,
        requested_on: NaiveDate,
        reason: Option<String>,
        employee_id: Uuid,
        employee_name: String,
        area: String,
        manager_id: Option<Uuid>,
        approver_id: Option<Uuid>,
        cancelled_by: Option<Uuid>,
        cancelled_on: Option<NaiveDate>,
        exception_reason: Option<String>,
        exception_by: Option<Uuid>,
        exception_on: Option<NaiveDate>,
        created_by: Option<Uuid>,
        active: bool,
        rejection_reason: Option<String>,
        annulled_by: Option<Uuid>,
        annulled_on: Option<NaiveDate>,
        annulment_reason: Option<String>,
    }

    fn not_found() -> ServerFnError {
        ServerFnError::new(NOT_FOUND)
    }

    /// The detail of request `raw_id` for `user` (see the module docs),
    /// with their grants resolved here.
    pub async fn detail(
        pool: &PgPool,
        user: &AuthUser,
        raw_id: &str,
    ) -> Result<RequestDetail, ServerFnError> {
        let grants = crate::permissions::ssr::resolve(pool, user).await?;
        detail_with(pool, user, &grants, raw_id).await
    }

    /// [`detail`] with `user`'s grants.
    pub async fn detail_with(
        pool: &PgPool,
        user: &AuthUser,
        grants: &crate::permissions::ssr::Grants,
        raw_id: &str,
    ) -> Result<RequestDetail, ServerFnError> {
        use crate::permissions::{ssr::Target, Permission};

        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| not_found())?;
        // The days of the stored instants are the company's (S3 of
        // `odd/tasks/zona-horaria-empresa.md`).
        let zone = crate::leaves::clock::time_zone(pool, user.tenant_id).await?;
        let row = sqlx::query_as::<_, Row>(
            "SELECT lr.id, lt.name AS leave_type_name, lt.unit AS leave_type_unit, \
                    lr.hours, lt.deducts_balance, lr.status, \
                    lr.start_date, lr.end_date, \
                    (lr.created_at AT TIME ZONE $3)::date AS requested_on, \
                    lr.reason, e.id AS employee_id, \
                    (e.first_name || ' ' || e.last_name) AS employee_name, \
                    COALESCE(d.name, e.position) AS area, e.manager_id, lr.approver_id, \
                    lr.cancelled_by, (lr.cancelled_at AT TIME ZONE $3)::date AS cancelled_on, \
                    lr.exception_reason, lr.exception_by, \
                    (lr.exception_at AT TIME ZONE $3)::date AS exception_on, \
                    lr.created_by, e.status = 'active' AS active, lr.rejection_reason, \
                    lr.annulled_by, (lr.annulled_at AT TIME ZONE $3)::date AS annulled_on, \
                    lr.annulment_reason \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE lr.id = $1 AND lr.tenant_id = $2",
        )
        .bind(id)
        .bind(user.tenant_id)
        .bind(&zone)
        .fetch_optional(pool)
        .await?
        .ok_or_else(not_found)?;

        // Who may open it: the person, their team's reader
        // (`vacaciones.ver_equipo`: an admin, their leader) and, since S8 of
        // `odd/tasks/vacaciones-cierre.md`, whoever decides it (a
        // configured approver or a substitute in force, Líder or not: S19
        // of `odd/tasks/usuarios-roles-ajustes.md`). The row is the
        // tenant's, so the reach is checked over the company's legajo.
        // Anyone else gets the error of an unknown id.
        let deciders =
            crate::leaves::approver::ssr::resolve_at(pool, user.tenant_id, row.employee_id).await?;
        let owner = user.employee_id == Some(row.employee_id);
        let team = grants.can(Permission::LeaveTeam, Target::People(&[row.employee_id]));
        let decides = deciders.users.contains(&user.id);
        if !(owner || team || decides) {
            return Err(not_found());
        }
        // The person's own view carries no approver-only data.
        let approver = !owner;

        let responder = responder(pool, user.tenant_id, &row, &deciders).await?;
        let responder_until = if row.status == "pending" {
            deciders.substitute_until
        } else {
            None
        };
        let balance = if approver && row.deducts_balance {
            let period = crate::leaves::policy::LeavePolicy::default().period_of(row.start_date);
            let summary =
                crate::leaves::ssr::summary(pool, user.tenant_id, row.employee_id, period).await?;
            Some(summary)
        } else {
            None
        };
        // The rule `decide` enforces (one of the resolved deciders, or an
        // admin; never one's own, nor an inactive person's).
        let can_decide = crate::leaves::ssr::can_decide(
            user,
            row.employee_id,
            &deciders,
            row.active,
            &row.status,
        );
        let can_cancel = owner && row.status == "pending";
        // S5: an approver of a pending request sees its warnings, with the
        // day it was asked for as the reference of the notice.
        // The blocked dates (S7 of `odd/tasks/politicas-empresa.md`) show as
        // warnings here, whatever their level, and the área quota (S6) for
        // every type.
        let warnings = if approver && row.status == "pending" {
            let (tenant, start, end) = (user.tenant_id, row.start_date, row.end_date);
            let mut conn = pool.acquire().await?;
            let rules = crate::leaves::policy_store::request_rules(&mut conn, tenant).await?;
            let blocked = crate::leaves::blocked::ssr::blocked_ranges(
                &mut conn,
                tenant,
                Some(start),
                Some(end),
            )
            .await?;
            let mut found = crate::leaves::warnings::request_warnings(
                &rules.advice(),
                &blocked,
                start,
                end,
                row.requested_on,
                row.deducts_balance,
            );
            found.extend(
                crate::leaves::quota::ssr::area_quota_warning(
                    pool,
                    tenant,
                    row.employee_id,
                    start,
                    end,
                )
                .await?,
            );
            found
        } else {
            Vec::new()
        };
        // S8: who cancelled it and when, apart from who approved it.
        let cancellation = match (row.status.as_str(), row.cancelled_by, row.cancelled_on) {
            ("cancelled", Some(by), Some(on)) => Some(
                crate::vacaciones::cancellation::ssr::load(
                    pool,
                    user.tenant_id,
                    row.employee_id,
                    by,
                    on,
                    row.approver_id,
                )
                .await?,
            ),
            _ => None,
        };
        // S9: loaded as RR.HH.'s exception. A stored reason is what marks
        // it, as in the Gestión list and the CSV (migration 0019 sets the
        // three columns together); it is loaded when the request is
        // created, so its day falls back to the day it was asked for.
        let exception = match row.exception_reason.clone() {
            Some(reason) => Some(
                crate::vacaciones::exception::ssr::load(
                    pool,
                    user.tenant_id,
                    row.exception_by,
                    row.exception_on.unwrap_or(row.requested_on),
                    reason,
                )
                .await?,
            ),
            None => None,
        };
        // S4, S5 of `vacaciones-cierre`: why it was rejected, who annulled
        // it (the three columns are set together, migration 0022).
        let annulment = match (
            row.annulled_by,
            row.annulled_on,
            row.annulment_reason.clone(),
        ) {
            (Some(by), Some(on), Some(reason)) => Some(
                super::super::resolution::ssr::annulment(pool, user.tenant_id, by, on, reason)
                    .await?,
            ),
            _ => None,
        };
        let resolution = super::super::resolution::Resolution {
            rejection_reason: row.rejection_reason.clone(),
            annulment,
            // Annulling is `vacaciones.anular`'s, on top of deciding it.
            can_annul: grants.holds(Permission::LeaveAnnul)
                && crate::leaves::annul::ssr::can_annul(
                    user,
                    row.employee_id,
                    &deciders,
                    row.active,
                    &row.status,
                ),
        };
        let loaded_by = super::super::author::ssr::loaded_by(
            pool,
            user.tenant_id,
            row.employee_id,
            row.created_by,
        )
        .await?;
        // S3 of `licencias-referencia`: an hours request's detail carries
        // the person's bank and its latest movements, as the card does.
        let hours_bank = if row.leave_type_unit == crate::leaves::hours::UNIT_HOURS {
            let mut conn = pool.acquire().await?;
            Some(
                crate::leaves::hours::ssr::bank(&mut conn, user.tenant_id, row.employee_id, &zone)
                    .await?,
            )
        } else {
            None
        };
        Ok(RequestDetail {
            id: row.id,
            days: crate::leaves::ssr::days_between(row.start_date, row.end_date),
            requester: approver.then(|| Requester {
                id: row.employee_id,
                name: row.employee_name.clone(),
                area: row.area.clone(),
            }),
            balance,
            can_decide,
            can_cancel,
            // The callout of an admin who does not lead the person.
            as_admin: can_decide
                && grants.has_role(crate::permissions::SystemRole::Admin)
                && !(user.employee_id.is_some() && user.employee_id == row.manager_id),
            responder,
            responder_until,
            leave_type_name: row.leave_type_name,
            leave_type_unit: row.leave_type_unit,
            hours: row.hours,
            status: row.status,
            start_date: row.start_date,
            end_date: row.end_date,
            requested_on: row.requested_on,
            reason: row.reason,
            warnings,
            cancellation,
            exception,
            loaded_by,
            resolution,
            hours_bank,
        })
    }

    /// "Responsable de respuesta": the decider of a decided request when
    /// stored (their legajo's name; an account without one is HR), else the
    /// person's effective approver ([`crate::leaves::approver`]), else HR. A
    /// cancelled request keeps its approver only when it had been approved
    /// ("Aprobada por"); the canceller is never read from `approver_id`
    /// (S8).
    async fn responder(
        pool: &PgPool,
        tenant: Uuid,
        row: &Row,
        deciders: &crate::leaves::approver::ssr::Deciders,
    ) -> Result<String, ServerFnError> {
        if row.status != "pending" {
            if let Some(approver) = row.approver_id {
                let decider: Option<(Option<String>,)> = sqlx::query_as(
                    "SELECT (e.first_name || ' ' || e.last_name) \
                     FROM users u \
                     LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
                     WHERE u.id = $1 AND u.tenant_id = $2",
                )
                .bind(approver)
                .bind(tenant)
                .fetch_optional(pool)
                .await?;
                if let Some((name,)) = decider {
                    return Ok(name.unwrap_or_else(|| HR.to_owned()));
                }
            }
        }
        Ok(deciders.name.clone())
    }
}

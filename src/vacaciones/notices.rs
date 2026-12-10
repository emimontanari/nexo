//! The notifications of the leave module (S7 of
//! `odd/tasks/vacaciones-cierre.md`), written with
//! [`crate::notifications::store`] inside the transaction of each event:
//!
//! - a request decided (approved, rejected with its reason) or annulled
//!   (with its reason): to the person who asked;
//! - a request made or cancelled by the person: to whoever may decide it
//!   ([`ssr::deciders`]);
//! - a request loaded on someone's behalf: to that person and to whoever
//!   may decide it.
//!
//! Never to the one who acted, nor to an account whose legajo is inactive
//! (a person without an account gets nothing). Deactivating a legajo
//! cancels its future leave without any notification: the person can no
//! longer sign in.

use chrono::NaiveDate;

use super::format::date_range;

/// Where the person sees their requests.
pub const OWN_LINK: &str = "/panel/vacaciones";

/// Where an approver decides.
pub const DECIDE_LINK: &str = "/panel/aprobaciones";

/// The code of the vacation type.
const VACATION: &str = "vacaciones";

/// What a request is: "Vacaciones · 5–9 ene 2027".
pub fn what(type_name: &str, start: NaiveDate, end: NaiveDate) -> String {
    format!("{type_name} · {}", date_range(start, end))
}

/// `what` with a reason: "Vacaciones · 5–9 ene 2027. Motivo: …".
pub fn with_reason(what: &str, reason: Option<&str>) -> String {
    match reason {
        Some(reason) => format!("{what}. Motivo: {reason}"),
        None => what.to_owned(),
    }
}

/// Title of a request made by `name`: "Ana Ríos pidió vacaciones".
pub fn requested_title(name: &str, type_code: &str) -> String {
    if type_code == VACATION {
        format!("{name} pidió vacaciones")
    } else {
        format!("{name} pidió un permiso")
    }
}

/// Title of an approval: "Aprobaron tus vacaciones".
pub fn approved_title(type_code: &str) -> &'static str {
    if type_code == VACATION {
        "Aprobaron tus vacaciones"
    } else {
        "Aprobaron tu solicitud"
    }
}

/// Title of a rejection.
pub const REJECTED_TITLE: &str = "Rechazaron tu solicitud";

/// Title of an annulment.
pub const ANNULLED_TITLE: &str = "Anularon tu solicitud aprobada";

/// Title of a request loaded on the person's behalf.
pub const LOADED_TITLE: &str = "Te cargaron una solicitud";

/// Title of a request loaded on `name`'s behalf, for whoever may decide
/// it: "Cargaron una solicitud de Rita Prueba".
pub fn loaded_title(name: &str) -> String {
    format!("Cargaron una solicitud de {name}")
}

/// Title of a cancellation by `name`: "Ana Ríos canceló su solicitud".
pub fn cancelled_title(name: &str) -> String {
    format!("{name} canceló su solicitud")
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::*;
    use crate::notifications::store::{notify_each, Notice};
    use leptos::prelude::*;
    use sqlx::PgConnection;
    use uuid::Uuid;

    /// What the notifications of a request say about it.
    #[derive(sqlx::FromRow)]
    struct Facts {
        employee: Uuid,
        name: String,
        manager: Option<Uuid>,
        code: String,
        type_name: String,
        start_date: NaiveDate,
        end_date: NaiveDate,
        status: String,
        rejection: Option<String>,
        annulment: Option<String>,
    }

    impl Facts {
        fn what(&self) -> String {
            what(&self.type_name, self.start_date, self.end_date)
        }
    }

    /// The facts of request `id` of `tenant`, as the caller's transaction
    /// sees them.
    async fn facts(
        conn: &mut PgConnection,
        tenant: Uuid,
        id: Uuid,
    ) -> Result<Facts, ServerFnError> {
        let facts = sqlx::query_as(
            "SELECT e.id AS employee, (e.first_name || ' ' || e.last_name) AS name, \
                    e.manager_id AS manager, lt.code, lt.name AS type_name, \
                    lr.start_date, lr.end_date, lr.status, \
                    lr.rejection_reason AS rejection, lr.annulment_reason AS annulment \
             FROM leave_requests lr \
             JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             WHERE lr.tenant_id = $1 AND lr.id = $2",
        )
        .bind(tenant)
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        Ok(facts)
    }

    /// The accounts of legajo `employee` of `tenant`, while it is active.
    async fn accounts_of(
        conn: &mut PgConnection,
        tenant: Uuid,
        employee: Uuid,
    ) -> Result<Vec<Uuid>, ServerFnError> {
        let ids = sqlx::query_scalar(
            "SELECT u.id FROM users u \
             JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.tenant_id = $1 AND e.id = $2 AND e.status = 'active' \
             ORDER BY u.created_at, u.id",
        )
        .bind(tenant)
        .bind(employee)
        .fetch_all(&mut *conn)
        .await?;
        Ok(ids)
    }

    /// Who may decide a request of someone managed by `manager`: the
    /// manager's account when it has the Leader role and the manager's
    /// legajo is active; otherwise every admin of the company whose legajo
    /// (if any) is active.
    pub async fn deciders(
        conn: &mut PgConnection,
        tenant: Uuid,
        manager: Option<Uuid>,
    ) -> Result<Vec<Uuid>, ServerFnError> {
        if let Some(manager) = manager {
            let leaders: Vec<Uuid> = sqlx::query_scalar(
                "SELECT u.id FROM users u \
                 JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
                 WHERE u.tenant_id = $1 AND e.id = $2 AND e.status = 'active' \
                   AND u.role = 'leader' \
                 ORDER BY u.created_at, u.id",
            )
            .bind(tenant)
            .bind(manager)
            .fetch_all(&mut *conn)
            .await?;
            if !leaders.is_empty() {
                return Ok(leaders);
            }
        }
        let admins = sqlx::query_scalar(
            "SELECT u.id FROM users u \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.tenant_id = $1 AND u.role = 'admin' \
               AND (u.employee_id IS NULL OR e.status = 'active') \
             ORDER BY u.created_at, u.id",
        )
        .bind(tenant)
        .fetch_all(&mut *conn)
        .await?;
        Ok(admins)
    }

    /// `recipients` without `actor` and without anyone in `skip`.
    fn others(recipients: Vec<Uuid>, actor: Option<Uuid>, skip: &[Uuid]) -> Vec<Uuid> {
        recipients
            .into_iter()
            .filter(|id| Some(*id) != actor && !skip.contains(id))
            .collect()
    }

    /// The name of user `author` of `tenant` as the person sees it: their
    /// legajo's name, or "Recursos Humanos" for an account without one.
    async fn author_name(
        conn: &mut PgConnection,
        tenant: Uuid,
        author: Uuid,
    ) -> Result<String, ServerFnError> {
        let name: Option<Option<String>> = sqlx::query_scalar(
            "SELECT (e.first_name || ' ' || e.last_name) FROM users u \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.id = $1 AND u.tenant_id = $2",
        )
        .bind(author)
        .bind(tenant)
        .fetch_optional(&mut *conn)
        .await?;
        Ok(name
            .flatten()
            .unwrap_or_else(|| crate::vacaciones::detail::HR.to_owned()))
    }

    /// Request `id` was just made by `actor` (none: no account): for the
    /// person themselves, to whoever may decide it; loaded on someone's
    /// `behalf`, to that person and to whoever may decide it.
    pub async fn requested(
        conn: &mut PgConnection,
        tenant: Uuid,
        id: Uuid,
        actor: Option<Uuid>,
        behalf: bool,
    ) -> Result<(), ServerFnError> {
        let facts = facts(conn, tenant, id).await?;
        let own = accounts_of(conn, tenant, facts.employee).await?;
        if let (true, Some(author)) = (behalf, actor) {
            let body = format!(
                "Cargada por {}: {}",
                author_name(conn, tenant, author).await?,
                facts.what()
            );
            let notice = Notice {
                kind: "leave.loaded",
                title: LOADED_TITLE.to_owned(),
                body: body.clone(),
                link: OWN_LINK,
            };
            notify_each(conn, tenant, &others(own.clone(), actor, &[]), &notice).await?;
            // Whoever may decide it sees it too, as they would a request the
            // person made: it is one they will have to decide.
            let deciders = deciders(conn, tenant, facts.manager).await?;
            let notice = Notice {
                kind: "leave.loaded",
                title: loaded_title(&facts.name),
                body,
                link: DECIDE_LINK,
            };
            return notify_each(conn, tenant, &others(deciders, actor, &own), &notice).await;
        }
        let deciders = deciders(conn, tenant, facts.manager).await?;
        let notice = Notice {
            kind: "leave.requested",
            title: requested_title(&facts.name, &facts.code),
            body: facts.what(),
            link: DECIDE_LINK,
        };
        notify_each(conn, tenant, &others(deciders, actor, &own), &notice).await
    }

    /// Request `id` was just cancelled by its person, `actor`: to whoever
    /// may decide it.
    pub async fn cancelled(
        conn: &mut PgConnection,
        tenant: Uuid,
        id: Uuid,
        actor: Uuid,
    ) -> Result<(), ServerFnError> {
        let facts = facts(conn, tenant, id).await?;
        let own = accounts_of(conn, tenant, facts.employee).await?;
        let deciders = deciders(conn, tenant, facts.manager).await?;
        let notice = Notice {
            kind: "leave.cancelled",
            title: cancelled_title(&facts.name),
            body: facts.what(),
            link: DECIDE_LINK,
        };
        notify_each(conn, tenant, &others(deciders, Some(actor), &own), &notice).await
    }

    /// Request `id` was just approved, rejected or annulled by `actor`: to
    /// the person, with the reason of a rejection or an annulment.
    pub async fn resolved(
        conn: &mut PgConnection,
        tenant: Uuid,
        id: Uuid,
        actor: Uuid,
    ) -> Result<(), ServerFnError> {
        let facts = facts(conn, tenant, id).await?;
        let (kind, title, reason) = match facts.status.as_str() {
            "approved" => ("leave.approved", approved_title(&facts.code), None),
            "rejected" => ("leave.rejected", REJECTED_TITLE, facts.rejection.as_deref()),
            "annulled" => ("leave.annulled", ANNULLED_TITLE, facts.annulment.as_deref()),
            _ => return Ok(()),
        };
        let notice = Notice {
            kind,
            title: title.to_owned(),
            body: with_reason(&facts.what(), reason),
            link: OWN_LINK,
        };
        let own = accounts_of(conn, tenant, facts.employee).await?;
        notify_each(conn, tenant, &others(own, Some(actor), &[]), &notice).await
    }
}

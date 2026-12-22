//! Data of "Gestión" (`/panel/aprobaciones`): the team's requests, their
//! CSV export, bulk decisions, the team's balances and requests made on
//! someone's behalf.
//!
//! Scope (every server fn): the session's tenant only, and the permission
//! of each action (T9 of `odd/tasks/usuarios-roles-ajustes.md`): the team's
//! requests, balances and calendar `vacaciones.ver_equipo`, the CSV
//! `vacaciones.exportar_equipo`, deciding `vacaciones.decidir`, annulling
//! `vacaciones.anular`, requesting on someone's behalf
//! `vacaciones.solicitar_por_otro` (and, on top, `vacaciones.cargar_excepcion`
//! and `vacaciones.cargar_fechas_pasadas`). Admins act on the whole tenant,
//! a leader (an active direct report) on their direct reports, and since S8
//! of `odd/tasks/vacaciones-cierre.md` whoever the approver chain names (a
//! rule for a person or an área, or a substitution in force; S19: whether or
//! not they are Líder) on the requests they decide, which they also see.
//! Anyone else gets "No tenés permisos para esta acción.". Decisions keep
//! [`crate::leaves::ssr::decide`] (the chain, self-decision block, "ya
//! resuelta", per-employee balance lock) for every row.

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::data::LeaveBalance;
use crate::leaves::{LeaveRequestInput, LeaveRequestView};

/// Most requests one bulk decision may carry.
pub const BULK_MAX: usize = 200;

/// One request of the team table.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeamRequest {
    pub request: LeaveRequestView,
    /// Requester's email (the search matches it).
    pub email: String,
    /// Requester's área: their department, or their position without one.
    pub area: String,
    /// The viewer may approve or reject it now (pending, not their own,
    /// and theirs to decide).
    pub can_decide: bool,
    /// It is the viewer's own pending request, which only they may cancel.
    pub can_cancel: bool,
    /// Loaded as RR.HH.'s exception: its reason (S9 of
    /// `odd/tasks/politicas-empresa.md`).
    #[serde(default)]
    pub exception: Option<String>,
    /// The person's legajo is inactive (S6 of
    /// `odd/tasks/vacaciones-cierre.md`): only their resolved requests are
    /// listed, marked "Inactivo".
    #[serde(default)]
    pub inactive: bool,
    /// The viewer may annul it now (S5 of `odd/tasks/vacaciones-cierre.md`:
    /// approved, not their own, theirs to decide, the person active).
    #[serde(default)]
    pub can_annul: bool,
    /// An annulled request: who annulled it, the day in the company's zone
    /// and why (S5, the CSV's three columns).
    #[serde(default)]
    pub annulment: Option<crate::vacaciones::resolution::Annulment>,
}

/// Search, status filter and order of the team table (the CSV export
/// applies the same).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestQuery {
    /// Part of the requester's name or email (case-insensitive).
    pub search: String,
    /// `pending`, `approved`, `rejected`, `cancelled`, `annulled` or empty
    /// (every status).
    pub status: String,
    /// [`SORT_REQUESTED`] orders by request date; anything else by status
    /// (pending, approved, rejected, cancelled, annulled), newest first
    /// within a status.
    pub sort: String,
    /// Reverses the order (by status: the order of the groups only, each
    /// one stays newest first).
    pub descending: bool,
}

/// Sort key of "Estado".
pub const SORT_STATUS: &str = "estado";
/// Sort key of "Solicitada el".
pub const SORT_REQUESTED: &str = "solicitada";

/// The outcome of one request of a bulk decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkRow {
    pub id: Uuid,
    /// `None` when decided; otherwise the error the single decision gives.
    pub error: Option<String>,
}

/// Every outcome of a bulk decision, in the order sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkOutcome {
    pub approve: bool,
    pub rows: Vec<BulkRow>,
}

/// A person the viewer manages, with their balances.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberBalances {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub area: String,
    /// One per leave type of the tenant ([`super::data::ssr::balances`]).
    pub balances: Vec<LeaveBalance>,
}

/// The balances of everyone the viewer manages, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamBalances {
    /// The vacation period of every balance and its last day.
    pub period: i32,
    pub period_end: NaiveDate,
    pub members: Vec<MemberBalances>,
    /// The request drawer's warnings (S5), as [`super::data::MyBalances`].
    pub warning_rules: crate::leaves::warnings::WarningRules,
    /// The viewer holds `vacaciones.cargar_excepcion`: the drawer offers
    /// RR.HH.'s exception (S9 of `odd/tasks/politicas-empresa.md`) for
    /// someone else than `viewer_legajo`. The server decides anyway.
    #[serde(default)]
    pub may_except: bool,
    #[serde(default)]
    pub viewer_legajo: Option<Uuid>,
}

fn status_rank(status: &str) -> u8 {
    match status {
        "pending" => 0,
        "approved" => 1,
        "rejected" => 2,
        "cancelled" => 3,
        _ => 4,
    }
}

/// The rows the table shows for `query` (the export writes the same).
pub fn visible(rows: &[TeamRequest], query: &RequestQuery) -> Vec<TeamRequest> {
    let needle = query.search.trim().to_lowercase();
    let status = query.status.trim();
    let mut shown: Vec<TeamRequest> = rows
        .iter()
        .filter(|row| status.is_empty() || row.request.status == status)
        .filter(|row| {
            needle.is_empty()
                || row.request.requester_name.to_lowercase().contains(&needle)
                || row.email.to_lowercase().contains(&needle)
        })
        .cloned()
        .collect();
    // Server order is newest first; a stable sort keeps it within ties.
    // Ascending: oldest request first, or pending first.
    if query.sort == SORT_REQUESTED {
        shown.sort_by_key(|row| row.request.requested_on);
        if query.descending {
            shown.reverse();
        }
    } else if query.descending {
        shown.sort_by_key(|row| std::cmp::Reverse(status_rank(&row.request.status)));
    } else {
        shown.sort_by_key(|row| status_rank(&row.request.status));
    }
    shown
}

/// Spanish label of a request status.
pub fn status_label(status: &str) -> &'static str {
    match status {
        "approved" => "Aprobada",
        "rejected" => "Rechazada",
        "cancelled" => "Cancelada",
        "annulled" => "Anulada",
        _ => "Pendiente",
    }
}

/// One CSV field: quoted when it holds a comma, quote or line break
/// (quotes doubled); text a spreadsheet would run as a formula (`=`, `+`,
/// `-`, `@`, tab, CR first) gets a leading `'`.
pub fn csv_field(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

/// The CSV of `rows`: a UTF-8 BOM first, so a spreadsheet reads the
/// accents (S10 of `odd/tasks/vacaciones-cierre.md`), then the header, CRLF
/// line ends and ISO dates.
pub fn csv(rows: &[TeamRequest]) -> String {
    let mut out = String::from(
        "\u{FEFF}Nombre,Correo,Área,Legajo,Tipo de licencia,Estado,Solicitada el,Desde,Hasta,\
         Duración,Comentario,Excepción,Motivo del rechazo,Anulada por,Anulada el,\
         Motivo de la anulación\r\n",
    );
    for row in rows {
        let r = &row.request;
        let legajo = if row.inactive { "Inactivo" } else { "Activo" };
        let annulment = row.annulment.as_ref();
        let annulled = |of: fn(&crate::vacaciones::resolution::Annulment) -> String| {
            annulment.map(of).unwrap_or_default()
        };
        let fields = [
            r.requester_name.clone(),
            row.email.clone(),
            row.area.clone(),
            legajo.to_owned(),
            r.leave_type_name.clone(),
            status_label(&r.status).to_owned(),
            r.requested_on.to_string(),
            r.start_date.to_string(),
            r.end_date.to_string(),
            crate::vacaciones::format::duration(&r.leave_type_unit, r.days, r.hours),
            r.reason.clone().unwrap_or_default(),
            row.exception
                .as_ref()
                .map_or_else(|| "No".to_owned(), |reason| format!("Sí: {reason}")),
            r.rejection_reason.clone().unwrap_or_default(),
            annulled(|a| a.by.clone()),
            annulled(|a| a.on.to_string()),
            annulled(|a| a.reason.clone()),
        ];
        let line: Vec<String> = fields.iter().map(|field| csv_field(field)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

impl BulkOutcome {
    /// "3 aprobadas · 1 sin aprobar: Saldo insuficiente: …": the
    /// successes, then the failures grouped by their error.
    pub fn summary(&self) -> String {
        let done = self.rows.iter().filter(|row| row.error.is_none()).count();
        let (one, many, failed) = if self.approve {
            ("aprobada", "aprobadas", "sin aprobar")
        } else {
            ("rechazada", "rechazadas", "sin rechazar")
        };
        let mut parts = vec![format!("{done} {}", if done == 1 { one } else { many })];
        let mut errors: Vec<(&str, usize)> = Vec::new();
        for error in self.rows.iter().filter_map(|row| row.error.as_deref()) {
            match errors.iter_mut().find(|(text, _)| *text == error) {
                Some((_, count)) => *count += 1,
                None => errors.push((error, 1)),
            }
        }
        for (error, count) in errors {
            parts.push(format!("{count} {failed}: {error}"));
        }
        parts.join(" · ")
    }
}

/// The team's requests (any status), newest first.
#[server]
pub async fn team_leave_requests() -> Result<Vec<TeamRequest>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async { ssr::requests(&pool().await?, &user).await };
    crate::leaves::failures::logged("team_leave_requests", user.tenant_id, result.await)
}

/// The CSV of the team rows `query` shows.
#[server]
pub async fn team_requests_csv(query: RequestQuery) -> Result<String, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, grants) = require(Permission::LeaveTeamExport).await?;
    let result = async {
        let rows = ssr::requests_for(&pool().await?, &user, &grants).await?;
        Ok(csv(&visible(&rows, &query)))
    };
    crate::leaves::failures::logged("team_requests_csv", user.tenant_id, result.await)
}

/// Approves (`approve` = `"true"`) or rejects every request of `ids`, one
/// by one under the single decision's rules; one failure never stops the
/// rest. A rejection carries one `reason` for every row (S4 of
/// `odd/tasks/vacaciones-cierre.md`): without a valid one no row is
/// rejected.
#[server]
pub async fn bulk_decide_leaves(
    ids: Vec<String>,
    approve: String,
    reason: Option<String>,
) -> Result<BulkOutcome, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::LeaveDecide).await?;
    let approve = match approve.trim() {
        "true" => true,
        "false" => false,
        _ => return Err(ServerFnError::new("Decisión inválida.")),
    };
    let result = async {
        let pool = pool().await?;
        ssr::bulk_decide_with(&pool, &user, &ids, approve, reason.as_deref()).await
    };
    crate::leaves::failures::logged("bulk_decide_leaves", user.tenant_id, result.await)
}

/// The balances of everyone the viewer manages.
#[server]
pub async fn team_leave_balances() -> Result<TeamBalances, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as leaves;

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        let period = leaves::current_period(&pool, user.tenant_id).await?;
        ssr::team_balances(&pool, &user, period).await
    };
    crate::leaves::failures::logged("team_leave_balances", user.tenant_id, result.await)
}

/// Creates a PENDING request for `employee_id`, someone the viewer
/// requests for (`vacaciones.solicitar_por_otro`: admins anyone in the
/// tenant, a leader their direct reports), with the validation of
/// [`crate::leaves::create_leave_request`]. It is decided like any other.
/// `exception_reason`: RR.HH.'s exception, honoured only for who holds
/// `vacaciones.cargar_excepcion` over someone else
/// ([`crate::leaves::exception`]).
#[server]
pub async fn create_leave_request_for(
    employee_id: String,
    input: LeaveRequestInput,
    exception_reason: Option<String>,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::create_for_with(&pool, &user, &employee_id, &input, exception_reason).await
    };
    crate::leaves::failures::logged("create_leave_request_for", user.tenant_id, result.await)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{BulkOutcome, BulkRow, MemberBalances, TeamBalances, TeamRequest, BULK_MAX};
    use crate::auth::AuthUser;
    use crate::leaves::ssr::Author;
    use crate::leaves::LeaveRequestInput;
    use crate::permissions::ssr::{reaches, resolve, Grants, PeopleScope};
    use crate::permissions::Permission;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// Error for acting on someone the viewer does not manage (also for
    /// unknown ids and other tenants' ids).
    const DENIED: &str = "No tenés permisos para esta acción.";

    /// A person in the viewer's scope: `(id, name, email, área)`.
    type Person = (Uuid, String, String, String);

    /// The active people of `scope` (a list's [`PeopleScope`]) of
    /// `tenant`, by name: the whole tenant for admins, a leader's direct
    /// reports, nobody else.
    pub async fn people_in(
        pool: &PgPool,
        tenant: Uuid,
        scope: PeopleScope,
    ) -> Result<Vec<Person>, ServerFnError> {
        let sql = format!(
            "SELECT e.id, (e.first_name || ' ' || e.last_name), e.email, \
                    COALESCE(d.name, e.position) \
             FROM employees e \
             LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.status = 'active' AND ({}) \
             ORDER BY e.last_name, e.first_name",
            scope.condition()
        );
        let mut query = sqlx::query_as::<_, Person>(&sql).bind(tenant);
        if let Some(legajo) = scope.legajo() {
            query = query.bind(legajo);
        }
        Ok(query.fetch_all(pool).await?)
    }

    /// The viewer's team requests ([`crate::leaves::ssr::team_requests`])
    /// with each requester's email and área, and whether the viewer may
    /// decide each one now. The pending requests of someone whose legajo is
    /// inactive are left out: nobody can decide them any more (S6 of
    /// `odd/tasks/vacaciones-cierre.md`); their resolved ones stay, marked.
    pub async fn requests(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Vec<TeamRequest>, ServerFnError> {
        let grants = resolve(pool, user).await?;
        requests_for(pool, user, &grants).await
    }

    /// [`requests`] with `user`'s grants: refused unless they see the team
    /// (`vacaciones.ver_equipo`) or decide (`vacaciones.decidir`: whoever
    /// decides a request reaches it, S19); a request offers annulling only
    /// to who holds `vacaciones.anular`.
    pub async fn requests_for(
        pool: &PgPool,
        user: &AuthUser,
        grants: &Grants,
    ) -> Result<Vec<TeamRequest>, ServerFnError> {
        if !(grants.holds(Permission::LeaveTeam) || grants.holds(Permission::LeaveDecide)) {
            return Err(ServerFnError::new(DENIED));
        }
        let annuls = grants.holds(Permission::LeaveAnnul);
        let rows = crate::leaves::ssr::team_requests(pool, user, grants).await?;
        let requesters: Vec<Uuid> = rows.iter().map(|row| row.requester_id).collect();
        let people: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
            "SELECT e.id, e.email, COALESCE(d.name, e.position), e.status = 'active' \
             FROM employees e \
             LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.id = ANY($2)",
        )
        .bind(user.tenant_id)
        .bind(&requesters)
        .fetch_all(pool)
        .await?;
        // S8: who decides each of them now (a person's rule, their área's,
        // their manager, the admins; a substitute in force), resolved once
        // for the whole list.
        let deciders: std::collections::HashMap<Uuid, crate::leaves::approver::ssr::Deciders> =
            crate::leaves::approver::ssr::resolve_all(
                &mut *pool.acquire().await?,
                user.tenant_id,
                &requesters,
            )
            .await?;
        // S9: the reasons of the ones loaded as an exception.
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut exceptions: std::collections::HashMap<Uuid, String> = sqlx::query_as(
            "SELECT id, exception_reason FROM leave_requests \
             WHERE tenant_id = $1 AND id = ANY($2) AND exception_reason IS NOT NULL",
        )
        .bind(user.tenant_id)
        .bind(&ids)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();
        // S5: who annulled the annulled ones, the day in the company's zone
        // and why (the CSV's three columns), named as the detail names them.
        let mut annulments: std::collections::HashMap<
            Uuid,
            crate::vacaciones::resolution::Annulment,
        > = std::collections::HashMap::new();
        let mut conn = pool.acquire().await?;
        let zone = crate::leaves::clock::time_zone_in(&mut conn, user.tenant_id).await?;
        let annulled: Vec<(Uuid, Uuid, NaiveDate, String)> = sqlx::query_as(
            "SELECT id, annulled_by, (annulled_at AT TIME ZONE $3)::date, annulment_reason \
             FROM leave_requests \
             WHERE tenant_id = $1 AND id = ANY($2) AND annulled_by IS NOT NULL",
        )
        .bind(user.tenant_id)
        .bind(&ids)
        .bind(&zone)
        .fetch_all(&mut *conn)
        .await?;
        drop(conn);
        for (id, by, on, reason) in annulled {
            let annulment =
                crate::vacaciones::resolution::ssr::annulment(pool, user.tenant_id, by, on, reason)
                    .await?;
            annulments.insert(id, annulment);
        }
        Ok(rows
            .into_iter()
            .filter_map(|request| {
                let (email, area, active) = people
                    .iter()
                    .find(|person| person.0 == request.requester_id)
                    .map(|(_, email, area, active)| (email.clone(), area.clone(), *active))
                    .unwrap_or_default();
                if !active && request.status == "pending" {
                    return None;
                }
                // The rule `decide` enforces, so the table never offers
                // what the server refuses.
                let who = deciders
                    .get(&request.requester_id)
                    .cloned()
                    .unwrap_or_else(crate::leaves::approver::ssr::Deciders::none);
                let can_decide = crate::leaves::ssr::can_decide(
                    user,
                    request.requester_id,
                    &who,
                    active,
                    &request.status,
                );
                let can_annul = annuls
                    && crate::leaves::annul::ssr::can_annul(
                        user,
                        request.requester_id,
                        &who,
                        active,
                        &request.status,
                    );
                let can_cancel =
                    request.status == "pending" && user.employee_id == Some(request.requester_id);
                Some(TeamRequest {
                    exception: exceptions.remove(&request.id),
                    annulment: annulments.remove(&request.id),
                    request,
                    email,
                    area,
                    can_decide,
                    can_cancel,
                    inactive: !active,
                    can_annul,
                })
            })
            .collect())
    }

    /// [`bulk_decide_with`] without a reason: it only ever approves.
    pub async fn bulk_decide(
        pool: &PgPool,
        user: &AuthUser,
        ids: &[String],
        approve: bool,
    ) -> Result<BulkOutcome, ServerFnError> {
        bulk_decide_with(pool, user, ids, approve, None).await
    }

    /// Decides every id in order with [`crate::leaves::ssr::decide_with`]
    /// (its own transaction and balance lock each), collecting each
    /// outcome. A rejection's one `reason` goes to every row and is checked
    /// as the single decision checks it (after authorization and status):
    /// a missing or too long one refuses every row that would otherwise be
    /// rejected, with its error, and writes nothing.
    pub async fn bulk_decide_with(
        pool: &PgPool,
        user: &AuthUser,
        ids: &[String],
        approve: bool,
        reason: Option<&str>,
    ) -> Result<BulkOutcome, ServerFnError> {
        if ids.len() > BULK_MAX {
            return Err(ServerFnError::new(format!(
                "Elegí hasta {BULK_MAX} solicitudes."
            )));
        }
        let mut rows = Vec::with_capacity(ids.len());
        for raw in ids {
            let (id, error) = match Uuid::parse_str(raw.trim()) {
                Ok(id) => {
                    let result =
                        crate::leaves::ssr::decide_with(pool, user, id, approve, reason).await;
                    (
                        id,
                        result
                            .err()
                            .map(|err| super::super::request::error_text(&err)),
                    )
                }
                Err(_) => (Uuid::nil(), Some("Id inválido.".to_owned())),
            };
            rows.push(BulkRow { id, error });
        }
        Ok(BulkOutcome { approve, rows })
    }

    /// The balances ([`super::super::data::ssr::balances`]) of the team
    /// of `user` (`vacaciones.ver_equipo`; refused without it).
    pub async fn team_balances(
        pool: &PgPool,
        user: &AuthUser,
        period: i32,
    ) -> Result<TeamBalances, ServerFnError> {
        let grants = resolve(pool, user).await?;
        grants.check(Permission::LeaveTeam)?;
        // Every person's balances at once: a fixed number of queries,
        // whatever the team's size.
        let people = people_in(pool, user.tenant_id, grants.people(Permission::LeaveTeam)).await?;
        let ids: Vec<Uuid> = people.iter().map(|(id, ..)| *id).collect();
        let mut all =
            super::super::data::ssr::balances_of(pool, user.tenant_id, &ids, period).await?;
        let mut members = Vec::with_capacity(people.len());
        for (id, name, email, area) in people {
            let balances = all
                .remove(&id)
                .map(|data| data.balances)
                .unwrap_or_default();
            members.push(MemberBalances {
                id,
                name,
                email,
                area,
                balances,
            });
        }
        let mut conn = pool.acquire().await?;
        let rules = crate::leaves::policy_store::request_rules(&mut conn, user.tenant_id).await?;
        let (_, period_end) = crate::leaves::policy::LeavePolicy::default().period_bounds(period);
        Ok(TeamBalances {
            period,
            period_end,
            members,
            warning_rules: crate::leaves::blocked::ssr::warning_rules(
                &mut conn,
                user.tenant_id,
                rules.advice(),
            )
            .await?,
            may_except: grants.holds(Permission::LeaveException),
            viewer_legajo: user.employee_id,
        })
    }

    /// What a request on behalf of `target` (a legajo the caller reaches
    /// with `vacaciones.solicitar_por_otro`) may carry beyond the rules.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct BehalfExtras {
        /// RR.HH.'s exception (`vacaciones.cargar_excepcion` over them).
        pub exception: bool,
        /// A start in the past (`vacaciones.cargar_fechas_pasadas` over
        /// them).
        pub past: bool,
    }

    /// The [`BehalfExtras`] of `grants` over `target`: each permission over
    /// the person (Administrador anyone, Líder their direct reports when the
    /// company grants it; never oneself, which is one's own request).
    pub fn behalf_extras(grants: &Grants, target: Uuid) -> BehalfExtras {
        use crate::permissions::ssr::Target;
        let over = |permission| {
            grants.legajo() != Some(target) && grants.can(permission, Target::People(&[target]))
        };
        BehalfExtras {
            exception: over(Permission::LeaveException),
            past: over(Permission::LeavePastDates),
        }
    }

    /// Creates a pending request for someone the viewer requests for
    /// (`vacaciones.solicitar_por_otro`); anyone else (another team, another
    /// tenant, an unknown or malformed id) gets the same permission error.
    pub async fn create_for(
        pool: &PgPool,
        user: &AuthUser,
        employee_id: &str,
        input: &LeaveRequestInput,
    ) -> Result<Uuid, ServerFnError> {
        create_for_with(pool, user, employee_id, input, None).await
    }

    /// [`create_for`] with RR.HH.'s exception: `exception_reason` counts
    /// only for who holds `vacaciones.cargar_excepcion` over someone else
    /// ([`crate::leaves::exception::grant_for`]); anyone else's is ignored.
    /// A start in the past only for who holds
    /// `vacaciones.cargar_fechas_pasadas` over them. The viewer is the
    /// request's author (S3 of `odd/tasks/vacaciones-cierre.md`); for
    /// their own legajo (an admin's) it is their own request, under its
    /// rules.
    pub async fn create_for_with(
        pool: &PgPool,
        user: &AuthUser,
        employee_id: &str,
        input: &LeaveRequestInput,
        exception_reason: Option<String>,
    ) -> Result<Uuid, ServerFnError> {
        let grants = resolve(pool, user).await?;
        grants.check(Permission::LeaveOnBehalf)?;
        let target = Uuid::parse_str(employee_id.trim()).ok();
        let Some(target) = target else {
            return Err(ServerFnError::new(DENIED));
        };
        // Anyone of the tenant for an admin, a direct report (active or
        // not: an inactive one is then refused as such) for a leader.
        let mut conn = pool.acquire().await?;
        if !reaches(&mut conn, &grants, Permission::LeaveOnBehalf, &[target]).await? {
            return Err(ServerFnError::new(DENIED));
        }
        drop(conn);
        let extras = behalf_extras(&grants, target);
        let grant = crate::leaves::exception::grant_for(
            user.id,
            extras.exception,
            user.employee_id,
            target,
            exception_reason,
        );
        let author = if user.employee_id == Some(target) {
            Author::Own {
                user: Some(user.id),
            }
        } else {
            Author::OnBehalf {
                user: user.id,
                past: extras.past,
            }
        };
        let tenant = user.tenant_id;
        crate::leaves::ssr::create_with(pool, tenant, target, input, author, grant.as_ref()).await
    }
}

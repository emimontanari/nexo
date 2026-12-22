//! Who decides a leave request (S8 of `odd/tasks/vacaciones-cierre.md`).
//!
//! One resolution for every reader and every writer: the effective approver
//! of an employee is, in order,
//!
//! 1. the rule for that person ([`ssr::resolve`], `leave_approver_rules`);
//! 2. the rule for their área (their department);
//! 3. their direct leader: the account of `employees.manager_id` when that
//!    person is Líder (an active direct report of their own, T9 of
//!    `odd/tasks/usuarios-roles-ajustes.md`, whatever role is stored) and
//!    the company's Líder holds `vacaciones.decidir`; a manager who is an
//!    admin decides as one, so a person led by an admin falls to step 4
//!    (the parent's default of T9, as before);
//! 4. the company's admins.
//!
//! A substitute (`leave_approver_substitutes`) replaces the approver while
//! today in the company's zone is inside their range, both ends included,
//! and the substitute is a user of the company whose legajo is active or
//! who has none; out of range, or with an inactive legajo, it does
//! nothing. Nobody decides their own request, so the requester is dropped
//! from every step, and a step left empty falls through to the next one.
//! An admin keeps deciding anything (their override, as before): a
//! substitute of an admin adds a decider, it never takes the override away.
//!
//! [`ssr::decides`] is the only authority rule: `can_decide`,
//! `decide_with`, `can_annul`, `annul`, the detail, the team list and the
//! decider notifications all ask this module.
//!
//! Being named by a rule (steps 1 and 2) or as a substitute is RR.HH.'s
//! own grant (S19 of `odd/tasks/usuarios-roles-ajustes.md`, «Estar nombrado
//! alcanza para aprobar»): it decides the requests it names, whether or not
//! the person is Líder, and nothing else
//! ([`crate::permissions::ssr::Grants::named_approver`]). Step 3 is Líder's
//! `vacaciones.decidir`: revoking it from Líder sends the requests a leader
//! decided to the next step, and leaves every nomination as it was.

use chrono::NaiveDate;

/// A substitute's range as the screens say it: "hasta el 5/1".
pub fn substitute_note(until: NaiveDate) -> String {
    use chrono::Datelike;
    format!("hasta el {}/{}", until.day(), until.month())
}

/// Who it says decides when the resolution ends at the company's admins.
pub const HR_LABEL: &str = crate::vacaciones::detail::HR;

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{substitute_note, HR_LABEL};
    use crate::auth::{AuthUser, Role};
    use crate::permissions::{Permission, SystemRole};
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgConnection;
    use std::collections::HashMap;
    use uuid::Uuid;

    /// The steps of the chain, in the order they answer.
    const PERSON_RULE: i32 = 1;
    const AREA_RULE: i32 = 2;
    const MANAGER: i32 = 3;
    const ADMINS: i32 = 4;

    /// Who decides a request of one employee now, in the company's zone.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Deciders {
        /// The users that may decide it, substitutes already applied and
        /// the requester left out.
        pub users: Vec<Uuid>,
        /// Who the person's screens name: the approver's name, or
        /// [`HR_LABEL`] when the resolution ends at the admins.
        pub name: String,
        /// The last day of a substitute in force, when `name` is theirs.
        pub substitute_until: Option<NaiveDate>,
    }

    impl Deciders {
        /// Nobody decides it: the chain ran out (a company without admins).
        pub fn none() -> Self {
            Self {
                users: Vec::new(),
                name: HR_LABEL.to_owned(),
                substitute_until: None,
            }
        }

        /// The screens' sentence: "Ana Prueba" or "Ana Prueba (hasta el
        /// 5/1)" for a substitute in force.
        pub fn label(&self) -> String {
            match self.substitute_until {
                Some(until) => format!("{} ({})", self.name, substitute_note(until)),
                None => self.name.clone(),
            }
        }
    }

    /// Whether `approver` may decide a request of `requester`: never their
    /// own, and otherwise an admin (the override they always had) or one of
    /// the resolved deciders.
    pub fn decides(approver: &AuthUser, requester: Uuid, deciders: &Deciders) -> bool {
        approver.employee_id != Some(requester)
            && (approver.role == Role::Admin || deciders.users.contains(&approver.id))
    }

    /// One candidate of the chain, as read.
    #[derive(sqlx::FromRow)]
    struct Candidate {
        employee: Uuid,
        rank: i32,
        user_id: Uuid,
        /// The candidate's legajo, when they have one.
        legajo: Option<Uuid>,
        name: Option<String>,
        /// Their legajo is active, or they have none.
        usable: bool,
    }

    /// A substitute covering today, as read.
    #[derive(sqlx::FromRow)]
    struct Standing {
        approver: Uuid,
        substitute: Uuid,
        until: NaiveDate,
        legajo: Option<Uuid>,
        name: Option<String>,
        usable: bool,
    }

    /// The chain of `employees` of `tenant`, every step at once: the rules
    /// for them and for their áreas, their direct leader (Líder, while Líder
    /// holds `vacaciones.decidir`) and the company's admins. A candidate whose legajo is inactive is
    /// not read at all, so a rule that points at one falls through.
    async fn chain(
        conn: &mut PgConnection,
        tenant: Uuid,
        employees: &[Uuid],
    ) -> Result<Vec<Candidate>, ServerFnError> {
        let rows = sqlx::query_as::<_, Candidate>(
            "WITH chain AS ( \
                 SELECT e.id AS employee, 1 AS rank, r.approver_user_id AS user_id \
                   FROM employees e \
                   JOIN leave_approver_rules r ON r.tenant_id = e.tenant_id \
                    AND r.scope = 'employee' AND r.employee_id = e.id \
                  WHERE e.tenant_id = $1 AND e.id = ANY($2) \
                 UNION ALL \
                 SELECT e.id, 2, r.approver_user_id \
                   FROM employees e \
                   JOIN leave_approver_rules r ON r.tenant_id = e.tenant_id \
                    AND r.scope = 'department' AND r.department_id = e.department_id \
                  WHERE e.tenant_id = $1 AND e.id = ANY($2) AND e.department_id IS NOT NULL \
                 UNION ALL \
                 SELECT e.id, 3, u.id \
                   FROM employees e \
                   JOIN employees m ON m.id = e.manager_id AND m.tenant_id = e.tenant_id \
                    AND m.status = 'active' \
                   JOIN users u ON u.employee_id = m.id AND u.tenant_id = m.tenant_id \
                    AND u.role <> 'admin' \
                  WHERE e.tenant_id = $1 AND e.id = ANY($2) \
                    AND EXISTS (SELECT 1 FROM employees r \
                                WHERE r.tenant_id = m.tenant_id AND r.manager_id = m.id \
                                  AND r.id <> m.id AND r.status = 'active') \
                    AND EXISTS (SELECT 1 FROM role_permissions g \
                                WHERE g.tenant_id = $1 AND g.role = $3 \
                                  AND g.permission = $4) \
                 UNION ALL \
                 SELECT e.id, 4, u.id \
                   FROM employees e \
                   JOIN users u ON u.tenant_id = e.tenant_id AND u.role = 'admin' \
                  WHERE e.tenant_id = $1 AND e.id = ANY($2) \
             ) \
             SELECT c.employee, c.rank, c.user_id, a.id AS legajo, \
                    (a.first_name || ' ' || a.last_name) AS name, \
                    COALESCE(a.status = 'active', true) AS usable \
               FROM chain c \
               JOIN users u ON u.id = c.user_id AND u.tenant_id = $1 \
               LEFT JOIN employees a ON a.id = u.employee_id AND a.tenant_id = u.tenant_id \
              ORDER BY c.employee, c.rank, u.created_at, u.id",
        )
        .bind(tenant)
        .bind(employees)
        .bind(SystemRole::Leader.key())
        .bind(Permission::LeaveDecide.key())
        .fetch_all(conn)
        .await?;
        Ok(rows.into_iter().filter(|row| row.usable).collect())
    }

    /// The substitutes in force today for `approvers`, one per approver
    /// (the latest range that started); those whose legajo is inactive are
    /// not read, so they do not replace anyone.
    async fn standing(
        conn: &mut PgConnection,
        tenant: Uuid,
        approvers: &[Uuid],
        today: NaiveDate,
    ) -> Result<HashMap<Uuid, Standing>, ServerFnError> {
        let rows = sqlx::query_as::<_, Standing>(
            "SELECT DISTINCT ON (s.approver_user_id) s.approver_user_id AS approver, \
                    s.substitute_user_id AS substitute, s.to_date AS until, \
                    a.id AS legajo, (a.first_name || ' ' || a.last_name) AS name, \
                    COALESCE(a.status = 'active', true) AS usable \
               FROM leave_approver_substitutes s \
               JOIN users u ON u.id = s.substitute_user_id AND u.tenant_id = s.tenant_id \
               LEFT JOIN employees a ON a.id = u.employee_id AND a.tenant_id = u.tenant_id \
              WHERE s.tenant_id = $1 AND s.approver_user_id = ANY($2) \
                AND $3 BETWEEN s.from_date AND s.to_date \
              ORDER BY s.approver_user_id, s.from_date DESC, s.id",
        )
        .bind(tenant)
        .bind(approvers)
        .bind(today)
        .fetch_all(conn)
        .await?;
        Ok(rows
            .into_iter()
            .filter(|row| row.usable)
            .map(|row| (row.approver, row))
            .collect())
    }

    /// Who decides a request of each of `employees` of `tenant`, now.
    pub async fn resolve_all(
        conn: &mut PgConnection,
        tenant: Uuid,
        employees: &[Uuid],
    ) -> Result<HashMap<Uuid, Deciders>, ServerFnError> {
        let candidates = chain(conn, tenant, employees).await?;
        let approvers: Vec<Uuid> = candidates.iter().map(|row| row.user_id).collect();
        let today = crate::leaves::clock::today_in(conn, tenant).await?;
        let standing = standing(conn, tenant, &approvers, today).await?;

        let mut resolved: HashMap<Uuid, Deciders> = HashMap::new();
        for employee in employees {
            // The steps in order, each without the requester: nobody
            // decides their own request, and a step left empty falls
            // through to the next one.
            let mut chosen: Option<Deciders> = None;
            for rank in [PERSON_RULE, AREA_RULE, MANAGER, ADMINS] {
                let deciders: Vec<(&Candidate, Option<&Standing>)> = candidates
                    .iter()
                    .filter(|row| {
                        row.employee == *employee
                            && row.rank == rank
                            && row.legajo != Some(*employee)
                    })
                    .map(|row| {
                        let cover = standing
                            .get(&row.user_id)
                            .filter(|cover| cover.legajo != Some(*employee));
                        (row, cover)
                    })
                    .collect();
                if deciders.is_empty() {
                    continue;
                }
                let first = deciders[0];
                let named = |row: &Candidate| row.name.clone();
                let (name, until) = match first.1 {
                    Some(cover) => (cover.name.clone(), Some(cover.until)),
                    None => (named(first.0), None),
                };
                let name = if rank == ADMINS && until.is_none() {
                    HR_LABEL.to_owned()
                } else {
                    name.unwrap_or_else(|| HR_LABEL.to_owned())
                };
                chosen = Some(Deciders {
                    users: deciders
                        .iter()
                        .map(|(row, cover)| cover.map_or(row.user_id, |cover| cover.substitute))
                        .collect(),
                    name,
                    substitute_until: until,
                });
                break;
            }
            resolved.insert(*employee, chosen.unwrap_or_else(Deciders::none));
        }
        Ok(resolved)
    }

    /// [`resolve_all`] for one employee.
    pub async fn resolve(
        conn: &mut PgConnection,
        tenant: Uuid,
        employee: Uuid,
    ) -> Result<Deciders, ServerFnError> {
        let mut all = resolve_all(conn, tenant, &[employee]).await?;
        Ok(all.remove(&employee).unwrap_or_else(Deciders::none))
    }

    /// [`resolve`] on a connection of `pool`.
    pub async fn resolve_at(
        pool: &sqlx::PgPool,
        tenant: Uuid,
        employee: Uuid,
    ) -> Result<Deciders, ServerFnError> {
        resolve(&mut *pool.acquire().await?, tenant, employee).await
    }

    /// The active employees of `tenant` whose requests `user` may decide
    /// now: the ones the resolution names them for. Read through
    /// [`resolve_all`], so a substitute in force, an inactive legajo and
    /// the requester itself count exactly as they do when deciding.
    pub async fn decided_by(
        pool: &sqlx::PgPool,
        tenant: Uuid,
        user: Uuid,
    ) -> Result<Vec<Uuid>, ServerFnError> {
        let mut conn = pool.acquire().await?;
        let employees: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM employees WHERE tenant_id = $1 AND status = 'active' ORDER BY id",
        )
        .bind(tenant)
        .fetch_all(&mut *conn)
        .await?;
        let resolved = resolve_all(&mut conn, tenant, &employees).await?;
        Ok(employees
            .into_iter()
            .filter(|employee| {
                resolved
                    .get(employee)
                    .is_some_and(|deciders| deciders.users.contains(&user))
            })
            .collect())
    }
}

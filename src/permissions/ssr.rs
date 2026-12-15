//! The resolver (S7, S9 and S13 of `odd/tasks/usuarios-roles-ajustes.md`,
//! T7): who a signed-in user is, role by role, and what they may do over
//! whom.
//!
//! Roles are cumulative and read from data on every request, never stored
//! twice:
//!
//! - **Colaborador**: every signed-in user with a legajo (`AuthUser::
//!   employee_id`, which the session lookup already limits to a legajo of
//!   the user's own company that is not inactive);
//! - **Líder**: additionally, whoever has at least one active direct report
//!   in their company — the schedule's own team predicate
//!   ([`crate::turnos::assignment::ssr::TEAM`]: `manager_id` is them, never
//!   themselves) with `status = 'active'`;
//! - **Administrador**: `users.role = 'admin'`, exactly as before.
//!
//! The stored value `'leader'` is legacy: it no longer makes anyone a
//! leader here. Nothing reads this resolver yet (T9 migrates the guards),
//! so no behaviour changes in this unit.
//!
//! One query per resolution ([`resolve`]), whatever the size of the team
//! or of the grants table: whether the user leads, their direct reports,
//! and every grant of their company. [`Grants::can`] is pure.

use std::collections::{BTreeSet, HashSet};

use leptos::prelude::ServerFnError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::catalogue::{Permission, Reach, SystemRole};
use crate::auth::{AuthUser, Role};
use crate::turnos::assignment::ssr::TEAM;

/// Over whom a permission is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    /// The company as a whole (a catalogue, a setting, every person).
    Company,
    /// The user's own legajo.
    Own,
    /// These legajos, all of them: one out of reach refuses the whole set
    /// (an empty set is refused too).
    People(&'a [Uuid]),
}

/// The legajos a list may show for one permission, as a condition over a
/// legajo aliased `e`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeopleScope {
    /// Every legajo of the company.
    Company,
    /// The direct reports of this legajo ([`TEAM`]).
    Team(Uuid),
    /// Only this legajo.
    Own(Uuid),
    /// Nobody.
    Nobody,
}

impl PeopleScope {
    /// The condition over `e`, to AND with `e.tenant_id = $1`. When
    /// [`Self::legajo`] is `Some`, bind it as `$2`; otherwise bind nothing
    /// more (the condition does not mention `$2`).
    pub fn condition(self) -> &'static str {
        match self {
            PeopleScope::Company => "true",
            PeopleScope::Team(_) => TEAM,
            PeopleScope::Own(_) => "e.id = $2",
            PeopleScope::Nobody => "false",
        }
    }

    /// The legajo to bind as `$2`, if the condition needs one.
    pub fn legajo(self) -> Option<Uuid> {
        match self {
            PeopleScope::Team(id) | PeopleScope::Own(id) => Some(id),
            PeopleScope::Company | PeopleScope::Nobody => None,
        }
    }
}

/// What one user may do, resolved for one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grants {
    tenant_id: Uuid,
    legajo: Option<Uuid>,
    admin: bool,
    leader: bool,
    /// Direct reports, any status (the set the schedule's writes check).
    reports: BTreeSet<Uuid>,
    /// What the company granted to Líder, among what Líder may hold.
    leader_grants: BTreeSet<Permission>,
    /// What the company granted to Colaborador, among what it may hold.
    collaborator_grants: BTreeSet<Permission>,
}

impl Grants {
    /// The user's legajo, if they have one.
    pub fn legajo(&self) -> Option<Uuid> {
        self.legajo
    }

    /// Whether the user has `role`.
    pub fn has_role(&self, role: SystemRole) -> bool {
        match role {
            SystemRole::Admin => self.admin,
            SystemRole::Leader => self.leader,
            SystemRole::Collaborator => self.legajo.is_some(),
        }
    }

    /// The user's roles, in [`SystemRole::ALL`] order.
    pub fn roles(&self) -> Vec<SystemRole> {
        SystemRole::ALL
            .into_iter()
            .filter(|role| self.has_role(*role))
            .collect()
    }

    /// The user's direct reports (any status).
    pub fn reports(&self) -> &BTreeSet<Uuid> {
        &self.reports
    }

    /// How far `permission` reaches for this user, if they hold it:
    /// Administrador the company, anyone else the catalogue's reach of a
    /// role of theirs that the company granted it to.
    fn reach(&self, permission: Permission) -> Option<Reach> {
        if self.admin {
            return Some(Reach::Company);
        }
        let granted = (self.leader && self.leader_grants.contains(&permission))
            || (self.legajo.is_some() && self.collaborator_grants.contains(&permission));
        granted.then_some(permission.info().reach)
    }

    /// Whether the user holds `permission` at all (the gate of a page or
    /// of a list, which then shows [`Self::people`]).
    pub fn holds(&self, permission: Permission) -> bool {
        self.reach(permission).is_some()
    }

    /// Whether the user may use `permission` over `target`: Administrador
    /// over anything of the company; a Líder permission over direct
    /// reports only, never oneself; a Colaborador permission over oneself,
    /// or over the company when it is a company-wide read.
    ///
    /// `People` ids must be legajos of the user's company: for
    /// Administrador and company-wide reach this pure check cannot tell,
    /// so a write over ids received from a client goes through
    /// [`reaches`], which also checks the company.
    pub fn can(&self, permission: Permission, target: Target<'_>) -> bool {
        let Some(reach) = self.reach(permission) else {
            return false;
        };
        match target {
            Target::Company => reach == Reach::Company,
            Target::Own => match reach {
                Reach::Company => true,
                Reach::Own => self.legajo.is_some(),
                Reach::Team => false,
            },
            Target::People(ids) => {
                !ids.is_empty()
                    && ids.iter().all(|id| match reach {
                        Reach::Company => true,
                        Reach::Team => self.reports.contains(id) && Some(*id) != self.legajo,
                        Reach::Own => Some(*id) == self.legajo,
                    })
            }
        }
    }

    /// The legajos a list may show for `permission` ([`PeopleScope`]).
    pub fn people(&self, permission: Permission) -> PeopleScope {
        match (self.reach(permission), self.legajo) {
            (None, _) => PeopleScope::Nobody,
            (Some(Reach::Company), _) => PeopleScope::Company,
            (Some(Reach::Team), Some(me)) => PeopleScope::Team(me),
            (Some(Reach::Own), Some(me)) => PeopleScope::Own(me),
            (Some(_), None) => PeopleScope::Nobody,
        }
    }
}

/// The grants of `user` on `pool`, in one query: whether they lead, their
/// direct reports and their company's grants. A grant of an unknown key
/// (a removed permission) or of a permission its role may not hold is
/// ignored, so a stale row never breaks a sign-in.
pub async fn resolve(pool: &PgPool, user: &AuthUser) -> Result<Grants, ServerFnError> {
    let (leads, reports, rows): (bool, Vec<Uuid>, Vec<String>) = sqlx::query_as(&format!(
        "SELECT EXISTS (SELECT 1 FROM employees e \
                        WHERE e.tenant_id = $1 AND {TEAM} AND e.status = 'active'), \
                ARRAY(SELECT e.id FROM employees e \
                      WHERE e.tenant_id = $1 AND {TEAM} ORDER BY e.id), \
                ARRAY(SELECT g.role || ':' || g.permission FROM role_permissions g \
                      WHERE g.tenant_id = $1 ORDER BY 1)"
    ))
    .bind(user.tenant_id)
    .bind(user.employee_id)
    .fetch_one(pool)
    .await?;
    let mut leader_grants = BTreeSet::new();
    let mut collaborator_grants = BTreeSet::new();
    for row in &rows {
        let Some((role, key)) = row.split_once(':') else {
            continue;
        };
        let (Some(role), Some(permission)) =
            (SystemRole::from_key(role), Permission::from_key(key))
        else {
            continue;
        };
        if !permission.may_be_held_by(role) {
            continue;
        }
        match role {
            SystemRole::Leader => leader_grants.insert(permission),
            SystemRole::Collaborator => collaborator_grants.insert(permission),
            SystemRole::Admin => false,
        };
    }
    Ok(Grants {
        tenant_id: user.tenant_id,
        legajo: user.employee_id,
        admin: user.role == Role::Admin,
        leader: user.employee_id.is_some() && leads,
        reports: reports.into_iter().collect(),
        leader_grants,
        collaborator_grants,
    })
}

/// The grants of `user` for the current request ([`resolve`] on the
/// request's pool).
pub async fn grants(user: &AuthUser) -> Result<Grants, ServerFnError> {
    let pool = crate::auth::ssr::pool().await?;
    resolve(&pool, user).await
}

/// [`Grants::can`] over `People(ids)` that also checks every id is a
/// legajo of the user's company (one query): what a write over ids sent by
/// a client asks. `false` for an empty set.
pub async fn reaches(
    conn: &mut PgConnection,
    grants: &Grants,
    permission: Permission,
    ids: &[Uuid],
) -> Result<bool, ServerFnError> {
    if !grants.can(permission, Target::People(ids)) {
        return Ok(false);
    }
    let wanted: Vec<Uuid> = ids
        .iter()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let found: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM employees WHERE tenant_id = $1 AND id = ANY($2)")
            .bind(grants.tenant_id)
            .bind(&wanted)
            .fetch_one(conn)
            .await?;
    Ok(found as usize == wanted.len())
}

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
//! An account without a legajo has no role, but keeps the reads every
//! signed-in account had (S18, [`super::Info::general`]): Colaborador's
//! grants of those apply to it too, so revoking one for Colaborador takes
//! it from such an account as well. Colaborador always holds the locked
//! permissions ([`super::Info::locked`]), whatever is stored.
//!
//! The stored value `'leader'` is legacy: it no longer makes anyone a
//! leader. Every guard of the inventory of `super` asks this resolver
//! (T9).
//!
//! **A named leave approver (S19, the user's decision of 15/12: «Estar
//! nombrado alcanza para aprobar»).** RR.HH. may name anyone approver of a
//! person or an área, or substitute of an approver for a range
//! (`vacaciones.aprobadores`, Administrador's alone). Being named is its
//! own, explicit grant: whoever is named approver by a rule, or substitute
//! in a range in force ([`Grants::named_approver`]), holds
//! `vacaciones.decidir` whatever their roles — but only that, and only as
//! the gate: which requests they decide is always the approver chain's
//! answer per request (`crate::leaves::approver`, steps 1 and 2 and the
//! substitutes in force), never a reach over people ([`Grants::can`] and
//! [`Grants::people`] stay Líder's: their direct reports). So a named
//! approver decides exactly the requests the chain assigns them and sees
//! what deciding them needs (those requests in the list and their detail),
//! and nothing else: no team list, no balances, no calendar, no other
//! request, nothing of another module. Líder's own `vacaciones.decidir`
//! is step 3 of the chain (the direct leader decides their reports' requests
//! while Líder holds it); revoking it from Líder takes step 3 away and
//! leaves the nominations as RR.HH. made them.
//!
//! One query per resolution ([`resolve`]), whatever the size of the team
//! or of the grants table: whether the user leads, their direct reports,
//! every grant of their company and whether they are a named approver. [`Grants::can`] is pure. A server
//! function resolves once ([`require`] or [`signed_in`]) and reuses the
//! answer for every check of its request.
//!
//! Functions that receive a user rather than grants (the inner checks of
//! the console's writes, which tests also call directly) check an
//! Administrador-only permission with [`AdminOnly`]: the same answer
//! without the query.

use std::collections::{BTreeSet, HashSet};

use leptos::prelude::ServerFnError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::catalogue::{Held, Permission, Reach, SystemRole, CATALOGUE};
use super::roles::DENIED;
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
    /// Named leave approver by a rule, or substitute in a range that has
    /// not ended (S19, [`Self::named_approver`]).
    approver: bool,
}

impl Grants {
    /// The user's legajo, if they have one.
    pub fn legajo(&self) -> Option<Uuid> {
        self.legajo
    }

    /// Whether the user has `role`.
    pub fn has_role(&self, role: SystemRole) -> bool {
        self.facts().holds(role)
    }

    /// The user's roles, in [`SystemRole::ALL`] order.
    pub fn roles(&self) -> Vec<SystemRole> {
        self.facts().roles()
    }

    /// What the user's roles come from.
    fn facts(&self) -> RoleFacts {
        RoleFacts {
            admin: self.admin,
            legajo: self.legajo.is_some(),
            leads: self.leader,
        }
    }

    /// The user's direct reports (any status).
    pub fn reports(&self) -> &BTreeSet<Uuid> {
        &self.reports
    }

    /// How far `permission` reaches for this user, if they hold it:
    /// Administrador the company, anyone else the catalogue's reach of a
    /// role of theirs that the company granted it to. Exporting requires
    /// seeing: `control_horario.exportar` takes effect only together with
    /// `control_horario.ver_equipo` (the report is the listing's data), so
    /// the reports page and the CSV answer alike.
    fn reach(&self, permission: Permission) -> Option<Reach> {
        if self.admin {
            return Some(Reach::Company);
        }
        if permission == Permission::TimeControlExport
            && self.reach(Permission::TimeControlTeam).is_none()
        {
            return None;
        }
        // Colaborador is whoever has a legajo; its general reads apply to an
        // account without one too (S18).
        let collaborator = self.legajo.is_some() || permission.info().general;
        let granted = (self.leader && self.leader_grants.contains(&permission))
            || (collaborator && self.collaborator_grants.contains(&permission));
        granted.then_some(permission.info().reach)
    }

    /// Whether the user holds `permission` at all (the gate of a page or
    /// of a list, which then shows [`Self::people`]). A named approver
    /// holds `vacaciones.decidir` (S19, see the module docs).
    pub fn holds(&self, permission: Permission) -> bool {
        self.reach(permission).is_some() || (permission == Permission::LeaveDecide && self.approver)
    }

    /// Whether RR.HH. named the user leave approver: of a person or an área
    /// (`leave_approver_rules`), or substitute of an approver in a range
    /// in force (`leave_approver_substitutes`; the day before its end and
    /// the day after its start count too, so no company's zone ends it
    /// early or starts it late). It is the gate of
    /// deciding (S19); which requests is the chain's, per request.
    pub fn named_approver(&self) -> bool {
        self.approver
    }

    /// The guard of `permission`: `Ok` when the user holds it, the
    /// refusal every guard gives otherwise ("No tenés permisos para esta
    /// acción.").
    pub fn check(&self, permission: Permission) -> Result<(), ServerFnError> {
        if self.holds(permission) {
            Ok(())
        } else {
            Err(ServerFnError::new(DENIED))
        }
    }

    /// The guard of a permission of one's own (reach `Own`): as
    /// [`Self::check`] for an account with a legajo. An account without one
    /// has nothing of its own to use it on (S18): it goes on to the site's
    /// own legajo check, which answers exactly as before ('Tu usuario no
    /// tiene un legajo asociado.', or an empty answer).
    pub fn check_own(&self, permission: Permission) -> Result<(), ServerFnError> {
        if self.legajo.is_none() {
            return Ok(());
        }
        self.check(permission)
    }

    /// Every permission the user holds, for the screens.
    pub fn held(&self) -> Held {
        Held::of(Permission::all().filter(|permission| self.holds(*permission)))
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

/// What makes someone hold each system role: the one rule of the roles,
/// used by the resolver ([`Grants::roles`]) and by whatever shows a
/// person's roles without resolving a signed-in account (the user
/// profile, `crate::employees::profile`, for a legajo with no account or
/// several).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleFacts {
    /// The stored role is Administrador (`Role::Admin`).
    pub admin: bool,
    /// Has a legajo of the company.
    pub legajo: bool,
    /// Has at least one active direct report ([`leads_sql`]).
    pub leads: bool,
}

impl RoleFacts {
    /// Whether these facts hold `role`: Administrador as stored;
    /// Colaborador with a legajo; Líder with a legajo that leads.
    pub fn holds(self, role: SystemRole) -> bool {
        match role {
            SystemRole::Admin => self.admin,
            SystemRole::Leader => self.legajo && self.leads,
            SystemRole::Collaborator => self.legajo,
        }
    }

    /// The roles held, in [`SystemRole::ALL`] order.
    pub fn roles(self) -> Vec<SystemRole> {
        SystemRole::ALL
            .into_iter()
            .filter(|role| self.holds(*role))
            .collect()
    }
}

/// Whether legajo `$2` of company `$1` leads: at least one active direct
/// report (the schedule's team predicate, [`TEAM`], with
/// `status = 'active'`). The resolver's condition for Líder.
pub fn leads_sql() -> String {
    format!(
        "EXISTS (SELECT 1 FROM employees e \
                 WHERE e.tenant_id = $1 AND {TEAM} AND e.status = 'active')"
    )
}

/// The grants of `user` on `pool`, in one query: whether they lead, their
/// direct reports and their company's grants. A grant of an unknown key
/// (a removed permission) or of a permission its role may not hold is
/// ignored, so a stale row never breaks a sign-in.
pub async fn resolve(pool: &PgPool, user: &AuthUser) -> Result<Grants, ServerFnError> {
    let (leads, reports, rows, approver): (bool, Vec<Uuid>, Vec<String>, bool) =
        sqlx::query_as(&format!(
            "SELECT {leads}, \
                    ARRAY(SELECT e.id FROM employees e \
                          WHERE e.tenant_id = $1 AND {TEAM} ORDER BY e.id), \
                    ARRAY(SELECT g.role || ':' || g.permission FROM role_permissions g \
                          WHERE g.tenant_id = $1 ORDER BY 1), \
                    EXISTS (SELECT 1 FROM leave_approver_rules r \
                            WHERE r.tenant_id = $1 AND r.approver_user_id = $3) \
                    OR EXISTS (SELECT 1 FROM leave_approver_substitutes s \
                               WHERE s.tenant_id = $1 AND s.substitute_user_id = $3 \
                                 AND s.from_date <= CURRENT_DATE + 1 \
                                 AND s.to_date >= CURRENT_DATE - 1)",
            leads = leads_sql()
        ))
        .bind(user.tenant_id)
        .bind(user.employee_id)
        .bind(user.id)
        .fetch_one(pool)
        .await?;
    let mut leader_grants = BTreeSet::new();
    // What Colaborador may not lose (the floor), whatever is stored.
    let mut collaborator_grants: BTreeSet<Permission> = Permission::all()
        .filter(|permission| permission.info().locked.is_some())
        .collect();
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
        approver,
    })
}

/// The grants of `user` for the current request ([`resolve`] on the
/// request's pool).
pub async fn grants(user: &AuthUser) -> Result<Grants, ServerFnError> {
    let pool = crate::auth::ssr::pool().await?;
    resolve(&pool, user).await
}

/// The signed-in user of the request and their grants (signed out: the
/// sign-in refusal of `require_user`).
pub async fn signed_in() -> Result<(AuthUser, Grants), ServerFnError> {
    let user = crate::auth::ssr::require_user().await?;
    let grants = grants(&user).await?;
    Ok((user, grants))
}

/// The guard of a server function protected by `permission`: the
/// signed-in user and their grants when they hold it; otherwise the
/// refusal of [`Grants::check`] (signed out: the sign-in refusal).
pub async fn require(permission: Permission) -> Result<(AuthUser, Grants), ServerFnError> {
    let (user, grants) = signed_in().await?;
    grants.check(permission)?;
    Ok((user, grants))
}

/// Whether `user` uses `permission` over the whole company, for a
/// permission whose reach is one's own (and one's área) for anyone but
/// Administrador: exactly Administrador ([`Grants::can`] over
/// [`Target::Company`], without the query; Administrador holds every
/// permission). For functions that receive a user rather than grants: the
/// Muro's feeds and reactions, the organigrama.
pub fn over_company(user: &AuthUser, permission: Permission) -> bool {
    debug_assert_eq!(permission.info().reach, Reach::Own, "{}", permission.key());
    user.role == Role::Admin
}

/// A permission only Administrador may hold ([`super::Info::holders`]),
/// checked when it is built: `const { AdminOnly::new(P::UsersEdit) }`
/// does not compile for any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminOnly(Permission);

impl AdminOnly {
    /// `permission`, which only Administrador may hold.
    pub const fn new(permission: Permission) -> Self {
        let holders = CATALOGUE[permission as usize].holders;
        assert!(
            holders.len() == 1 && matches!(holders[0], SystemRole::Admin),
            "a permission other roles may hold needs the resolver's grants"
        );
        Self(permission)
    }

    /// The permission.
    pub fn permission(self) -> Permission {
        self.0
    }

    /// [`Grants::holds`] for `user`, without the resolver's query: only
    /// Administrador (`users.role = 'admin'`) holds it and no grant gives
    /// it to anyone else.
    pub fn held_by(self, user: &AuthUser) -> bool {
        user.role == Role::Admin
    }

    /// [`Grants::check`] for `user`, without the resolver's query.
    pub fn check(self, user: &AuthUser) -> Result<(), ServerFnError> {
        if self.held_by(user) {
            Ok(())
        } else {
            Err(ServerFnError::new(DENIED))
        }
    }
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

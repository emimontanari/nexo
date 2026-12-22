//! What the user profile shows (S1 and S3 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10d;
//! `design/usuarios-roles-ajustes/04-perfil-de-usuario.html`): the legajo
//! as the legajo form reads it, its state as the users list shows it, its
//! account and its roles as the resolver gives them. The page is
//! [`super::profile_page`].
//!
//! RR.HH.'s alone (`usuarios.ver`, and the legajo form's data, which needs
//! `usuarios.editar`; only Administrador holds them), inside the admin's
//! company: another company's legajo answers like one that does not exist.
//! Every change the page makes goes through the existing server functions
//! (the legajo's save, deactivation and reactivation, the access links, the
//! Administrador role) with their own guards and rules.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::users::UserRow;
use super::{Employee, EmployeeFormData};
use crate::permissions::SystemRole;

/// The accounts a legajo signs in with. Nothing in the schema keeps a
/// legajo to one account (`users.employee_id` has no unique constraint),
/// so a legajo may have several: it gets its own state, never "no account"
/// and never a made-up account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileAccount {
    /// No account: it cannot sign in.
    None,
    /// The account it signs in with.
    One(Uuid),
    /// This many accounts.
    Several(u32),
}

/// One person's profile.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserProfile {
    /// Its state, dates, account and invitation, as the list has them.
    pub row: UserRow,
    /// The legajo as stored.
    pub employee: Employee,
    /// The legajo as stored and the options of its selects.
    pub form: EmployeeFormData,
    pub account: ProfileAccount,
    /// Its roles: with one account, the resolver's answer for it; with none
    /// or several, the resolver's own rule
    /// (`crate::permissions::ssr::RoleFacts`) over the legajo and the
    /// stored roles of its accounts; deactivated, none (the resolver
    /// resolves nobody whose legajo is inactive).
    pub roles: Vec<SystemRole>,
    /// Its active direct reports.
    pub reports: u64,
}

/// The profile of legajo `id` (RR.HH. only).
#[server]
pub async fn load_profile(id: String) -> Result<UserProfile, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (actor, _) = require(Permission::UsersView).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    let id = super::parse_id(Some(id))?.ok_or_else(|| ServerFnError::new("Id inválido."))?;
    crate::leaves::failures::masked(
        "load_profile",
        actor.tenant_id,
        ssr::profile_at(&pool, &actor, id, now).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::{DateTime, Utc};
    use leptos::prelude::ServerFnError;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{ProfileAccount, UserProfile};
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr::{form_data, EMPLOYEE_NOT_FOUND};
    use crate::employees::users::UserState;
    use crate::permissions::ssr::{leads_sql, RoleFacts};
    use crate::permissions::{ssr::AdminOnly, Permission};
    use crate::turnos::assignment::ssr::TEAM;

    /// [`super::load_profile`] for `actor` at instant `now`.
    pub async fn profile_at(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<UserProfile, ServerFnError> {
        const { AdminOnly::new(Permission::UsersView) }.check(actor)?;
        let row = crate::employees::users::ssr::one_at(pool, actor, id, now)
            .await?
            .ok_or_else(|| ServerFnError::new(EMPLOYEE_NOT_FOUND))?;
        let today = crate::leaves::clock::today_at(pool, actor.tenant_id, now).await?;
        let form = form_data(pool, actor, Some(id), today).await?;
        let employee = form
            .employee
            .clone()
            .ok_or_else(|| ServerFnError::new(EMPLOYEE_NOT_FOUND))?;
        let accounts: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, role, email FROM users \
             WHERE tenant_id = $1 AND employee_id = $2 ORDER BY id",
        )
        .bind(actor.tenant_id)
        .bind(id)
        .fetch_all(pool)
        .await?;
        // The resolver's own team: direct reports, never oneself, active;
        // and whether it leads, by the resolver's own condition.
        let (reports, leads): (i64, bool) = sqlx::query_as(&format!(
            "SELECT (SELECT count(*) FROM employees e WHERE e.tenant_id = $1 AND {TEAM} \
                       AND e.status = 'active'), \
                    {}",
            leads_sql()
        ))
        .bind(actor.tenant_id)
        .bind(id)
        .fetch_one(pool)
        .await?;
        let (account, roles) = match accounts.as_slice() {
            // Its one account, as the resolver resolves it.
            [(user, role, email)] => {
                let person = AuthUser {
                    id: *user,
                    tenant_id: actor.tenant_id,
                    email: email.clone(),
                    role: Role::from_db(role).unwrap_or(Role::Employee),
                    employee_id: Some(id),
                    employee_full_name: None,
                };
                let roles = crate::permissions::ssr::resolve(pool, &person)
                    .await?
                    .roles();
                (ProfileAccount::One(*user), roles)
            }
            // No account (or several): no account to resolve, the
            // resolver's own rule over the legajo's facts ([`RoleFacts`]):
            // Colaborador and, when it leads, Líder; Administrador when any
            // of its accounts is stored as one.
            others => {
                let admin = others
                    .iter()
                    .any(|(_, role, _)| Role::from_db(role) == Some(Role::Admin));
                let roles = RoleFacts {
                    admin,
                    legajo: true,
                    leads,
                }
                .roles();
                let account = match others.len() {
                    0 => ProfileAccount::None,
                    n => ProfileAccount::Several(u32::try_from(n).unwrap_or(u32::MAX)),
                };
                (account, roles)
            }
        };
        // The resolver never resolves a deactivated person: the session
        // lookup refuses an inactive legajo (`LEGAJO_ALLOWS_SIGN_IN`), so
        // while it lasts they hold no role.
        let roles = if row.state == UserState::Inactive {
            Vec::new()
        } else {
            roles
        };
        Ok(UserProfile {
            row,
            employee,
            form,
            account,
            roles,
            reports: reports.max(0) as u64,
        })
    }
}

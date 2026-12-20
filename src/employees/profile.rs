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
use super::EmployeeFormData;
use crate::permissions::SystemRole;

/// One person's profile.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UserProfile {
    /// Its state, dates, account and invitation, as the list has them.
    pub row: UserRow,
    /// The legajo as stored and the options of its selects.
    pub form: EmployeeFormData,
    /// The account it signs in with, when it has exactly one.
    pub account: Option<Uuid>,
    /// Its roles, as the resolver gives them.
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

    use super::UserProfile;
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr::{form_data, EMPLOYEE_NOT_FOUND};
    use crate::permissions::{ssr::AdminOnly, Permission};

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
        let accounts: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, role, email FROM users WHERE tenant_id = $1 AND employee_id = $2",
        )
        .bind(actor.tenant_id)
        .bind(id)
        .fetch_all(pool)
        .await?;
        let account = match accounts.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        };
        // The roles as the resolver gives them to this person, whether or
        // not they have an account (Colaborador and Líder come from the
        // legajo; Administrador from the account).
        let person = AuthUser {
            id: account.as_ref().map_or(Uuid::nil(), |(user, ..)| *user),
            tenant_id: actor.tenant_id,
            email: account
                .as_ref()
                .map_or_else(String::new, |(.., email)| email.clone()),
            role: account
                .as_ref()
                .and_then(|(_, role, _)| Role::from_db(role))
                .unwrap_or(Role::Employee),
            employee_id: Some(id),
            employee_full_name: None,
        };
        let roles = crate::permissions::ssr::resolve(pool, &person)
            .await?
            .roles();
        let reports: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM employees \
             WHERE tenant_id = $1 AND manager_id = $2 AND id <> $2 AND status = 'active'",
        )
        .bind(actor.tenant_id)
        .bind(id)
        .fetch_one(pool)
        .await?;
        let account = account.map(|(user, ..)| user);
        Ok(UserProfile {
            row,
            form,
            account,
            roles,
            reports: reports.max(0) as u64,
        })
    }
}

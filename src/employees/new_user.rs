//! Creating a user with a password (S3 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10c;
//! `design/usuarios-roles-ajustes/02-crear-usuario.html`): RR.HH. loads
//! the person's data in the wizard ([`super::new_user_page`]) and chooses
//! the password they will sign in with; Nexo sends no e-mail, so RR.HH.
//! shares it.
//!
//! One server function, RR.HH.'s alone (`usuarios.editar`, which only
//! Administrador holds): the legajo goes through the legajo form's own
//! checks and write ([`super::ssr::save_legajo_in`]: names, e-mail and its
//! normalization and uniqueness, dates, área, manager and position of the
//! company), the account gets the legajo's e-mail and the Colaborador role,
//! all in one transaction; a refusal writes nothing. The password obeys
//! the rule of the access links ([`crate::auth::access::password_refusal`])
//! and only its Argon2 hash is stored: it is never logged, recorded nor
//! sent back. The person is "Sin ingresar" until they first sign in, and
//! no access link is created.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// What the wizard sends: every field as typed (blank: not loaded); the
/// server checks them.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewUser {
    pub first_name: String,
    pub last_name: String,
    /// The user to sign in with.
    pub email: String,
    pub password: String,
    /// `AAAA-MM-DD`.
    pub birth_date: String,
    /// `AAAA-MM-DD`; blank: today, in the company's zone.
    pub hire_date: String,
    pub phone: String,
    /// Ids of the company's catalogue and legajos.
    pub position_id: String,
    pub department_id: String,
    pub manager_id: String,
}

impl std::fmt::Debug for NewUser {
    /// Everything but the password.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewUser")
            .field("first_name", &self.first_name)
            .field("last_name", &self.last_name)
            .field("email", &self.email)
            .field("password", &"<redacted>")
            .field("birth_date", &self.birth_date)
            .field("hire_date", &self.hire_date)
            .field("phone", &self.phone)
            .field("position_id", &self.position_id)
            .field("department_id", &self.department_id)
            .field("manager_id", &self.manager_id)
            .finish()
    }
}

/// Creating a user with the e-mail of `name`, a person of the company who
/// already has an account (artboard 02, `#paso-1-error`).
pub fn already_registered(name: &str) -> String {
    format!("{ALREADY_REGISTERED}{name}.")
}

/// What precedes the name in [`already_registered`].
const ALREADY_REGISTERED: &str = "Ya hay un usuario con este email: ";

/// Whether `text` is an [`already_registered`] refusal.
pub fn is_already_registered(text: &str) -> bool {
    text.strip_prefix(ALREADY_REGISTERED)
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(|name| !name.trim().is_empty())
}

/// Creates the user (RR.HH. only): their legajo and an account with the
/// chosen password, "Sin ingresar" until they sign in. Returns the legajo.
#[server]
pub async fn create_user(user: NewUser) -> Result<Uuid, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (actor, _) = require(Permission::UsersEdit).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    crate::leaves::failures::masked(
        "create_user",
        actor.tenant_id,
        ssr::create_at(&pool, &actor, &user, now).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::{DateTime, Utc};
    use leptos::prelude::ServerFnError;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{already_registered, NewUser};
    use crate::auth::access::password_refusal;
    use crate::auth::access::ssr::hash_off_runtime;
    use crate::auth::AuthUser;
    use crate::employees::access::ssr::{account_holder, create_account};
    use crate::employees::ssr::{own_rules, save_legajo_in, LegajoError};
    use crate::employees::EmployeeInput;
    use crate::permissions::{ssr::AdminOnly, Permission};

    /// `Some` of a field that was loaded (not blank).
    fn loaded(value: &str) -> Option<String> {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_owned())
    }

    /// [`super::create_user`] for `actor` at instant `now`. Refused, writing
    /// nothing: the legajo's own rules first (names, e-mail, dates), then
    /// the password's, then what needs the database (the área, the
    /// manager and the position of the company, a taken e-mail). An e-mail
    /// a person of the company already has an account with names that
    /// person ([`already_registered`]); any other taken e-mail gets the
    /// generic refusal, which says nothing of another company.
    pub async fn create_at(
        pool: &PgPool,
        actor: &AuthUser,
        user: &NewUser,
        now: DateTime<Utc>,
    ) -> Result<Uuid, ServerFnError> {
        const { AdminOnly::new(Permission::UsersEdit) }.check(actor)?;
        let hire_date = match loaded(&user.hire_date) {
            Some(day) => day,
            None => crate::leaves::clock::today_at(pool, actor.tenant_id, now)
                .await?
                .format("%Y-%m-%d")
                .to_string(),
        };
        let input = EmployeeInput {
            first_name: user.first_name.clone(),
            last_name: user.last_name.clone(),
            email: user.email.clone(),
            position: String::new(),
            department_id: loaded(&user.department_id),
            manager_id: loaded(&user.manager_id),
            location: None,
            phone: loaded(&user.phone),
            hire_date,
            birth_date: loaded(&user.birth_date),
        };
        own_rules(&input, None)?;
        if let Some(refusal) = password_refusal(&user.password) {
            return Err(ServerFnError::new(refusal));
        }
        let password_hash = hash_off_runtime(user.password.clone()).await?;
        match create_with(pool, actor, &input, &user.position_id, &password_hash).await {
            Ok(id) => Ok(id),
            Err(LegajoError::DuplicateEmail) => {
                match account_holder(pool, actor.tenant_id, &input.email).await? {
                    Some(name) => Err(ServerFnError::new(already_registered(&name))),
                    None => Err(LegajoError::DuplicateEmail.into_server()),
                }
            }
            Err(LegajoError::Other(err)) => Err(err),
        }
    }

    /// The legajo and its account, in one transaction.
    async fn create_with(
        pool: &PgPool,
        actor: &AuthUser,
        input: &EmployeeInput,
        position_id: &str,
        password_hash: &str,
    ) -> Result<Uuid, LegajoError> {
        let mut tx = pool.begin().await?;
        let employee = save_legajo_in(
            &mut tx,
            actor.tenant_id,
            None,
            input,
            None,
            Some(position_id),
        )
        .await?;
        create_account(&mut tx, actor.tenant_id, employee, password_hash).await?;
        tx.commit().await?;
        Ok(employee)
    }
}

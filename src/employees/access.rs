//! RR.HH.'s side of the access links (S3 and S10 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10a; the defaults of L8): invite
//! a person, renew the invitation of someone who has not signed in yet
//! ("recordatorio") and issue a password-reset link. Each returns the link
//! for RR.HH. to copy ([`IssuedLink`]); the links themselves, their tokens
//! and the public page are [`crate::auth::access`].
//!
//! All three are RR.HH.'s alone (`usuarios.editar`, which only
//! Administrador holds: it creates people and changes their data), inside
//! the admin's company: another company's legajo is refused like one that
//! does not exist. A deactivated person gets no link; renewing and resetting
//! run under the company's deactivation lock
//! ([`super::ssr::lock_deactivations`]), so a deactivation never leaves a
//! link behind.

use leptos::prelude::*;

use crate::auth::access::IssuedLink;

/// The legajo has no account to sign in with.
pub const NO_ACCOUNT: &str = "Esta persona no tiene un usuario para ingresar.";
/// The legajo has more than one account (nothing in the schema keeps it to
/// one): a link would not say whose password it sets.
pub const SEVERAL_ACCOUNTS: &str = "Esta persona tiene más de un usuario para ingresar.";
/// Renewing the invitation of someone who already signed in.
pub const ALREADY_SIGNED_IN: &str =
    "Esta persona ya ingresó a Nexo. Si no puede entrar, restablecé su contraseña.";
/// A link for a deactivated person.
pub const DEACTIVATED: &str = "La persona está desactivada: reactivala antes de darle acceso.";

/// Inviting the e-mail of `name`, a person of the company who already has
/// an account (`design/usuarios-roles-ajustes/03-invitar-y-acceso.html`,
/// `#invitar-error`).
pub fn already_has_user(name: &str) -> String {
    format!("{name}{ALREADY_HAS_USER}")
}

/// What follows the name in [`already_has_user`].
const ALREADY_HAS_USER: &str = " ya tiene un usuario con este email. Si no puede entrar, \
                                restablecé su contraseña desde su perfil.";

/// Whether `text` is an [`already_has_user`] refusal.
pub fn is_already_has_user(text: &str) -> bool {
    text.strip_suffix(ALREADY_HAS_USER)
        .is_some_and(|name| !name.trim().is_empty())
}

/// Invites a person (RR.HH. only; L8: first name, last name and e-mail):
/// creates their legajo, hired today, and an account that has not signed in
/// ("Sin ingresar"), and returns the invitation link, valid for 7 days.
#[server]
pub async fn invite_user(
    first_name: String,
    last_name: String,
    email: String,
) -> Result<IssuedLink, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersEdit).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    crate::leaves::failures::masked(
        "invite_user",
        user.tenant_id,
        ssr::invite_at(&pool, &user, &first_name, &last_name, &email, now).await,
    )
}

/// A new invitation link for legajo `id`, whose account has not signed in
/// yet (RR.HH. only); the previous one stops working.
#[server]
pub async fn renew_invitation(id: String) -> Result<IssuedLink, ServerFnError> {
    use crate::auth::access::{ssr::request_instant, LinkPurpose};
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersEdit).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    let id = super::parse_id(Some(id))?.ok_or_else(|| ServerFnError::new("Id inválido."))?;
    crate::leaves::failures::masked(
        "renew_invitation",
        user.tenant_id,
        ssr::issue_at(&pool, &user, id, LinkPurpose::Invitation, now).await,
    )
}

/// A password-reset link for the account of legajo `id` (RR.HH. only),
/// valid for 24 hours; its current password keeps working until the link
/// is used.
#[server]
pub async fn reset_password_link(id: String) -> Result<IssuedLink, ServerFnError> {
    use crate::auth::access::{ssr::request_instant, LinkPurpose};
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersEdit).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    let id = super::parse_id(Some(id))?.ok_or_else(|| ServerFnError::new("Id inválido."))?;
    crate::leaves::failures::masked(
        "reset_password_link",
        user.tenant_id,
        ssr::issue_at(&pool, &user, id, LinkPurpose::Reset, now).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::{DateTime, Utc};
    use leptos::prelude::ServerFnError;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    use super::{already_has_user, ALREADY_SIGNED_IN, DEACTIVATED, NO_ACCOUNT, SEVERAL_ACCOUNTS};
    use crate::auth::access::ssr::{hash_off_runtime, issue, new_token};
    use crate::auth::access::{IssuedLink, LinkPurpose};
    use crate::auth::AuthUser;
    use crate::employees::ssr::{
        email_conflict, lock_deactivations, normalized_email, save_legajo_in, Chosen, LegajoError,
        EMPLOYEE_NOT_FOUND,
    };
    use crate::employees::EmployeeInput;
    use crate::permissions::{ssr::AdminOnly, Permission};

    /// [`super::invite_user`] for `actor` at instant `now`. The legajo goes
    /// through the legajo form's own checks and write
    /// ([`save_legajo_in`]: names, e-mail, its normalization and
    /// uniqueness); the account gets the legajo's e-mail, the Colaborador
    /// role and a password nobody knows (the hash of a token that is
    /// thrown away), so it signs in only through the link. All in one
    /// transaction: a refusal writes nothing. An e-mail a person of the
    /// same company already has an account with is refused naming that
    /// person ([`already_has_user`]); any other duplicate keeps the
    /// generic refusal, which says nothing of another company.
    pub async fn invite_at(
        pool: &PgPool,
        actor: &AuthUser,
        first_name: &str,
        last_name: &str,
        email: &str,
        now: DateTime<Utc>,
    ) -> Result<IssuedLink, ServerFnError> {
        const { AdminOnly::new(Permission::UsersEdit) }.check(actor)?;
        let today = crate::leaves::clock::today_at(pool, actor.tenant_id, now).await?;
        let input = EmployeeInput {
            first_name: first_name.to_owned(),
            last_name: last_name.to_owned(),
            email: email.to_owned(),
            hire_date: today.format("%Y-%m-%d").to_string(),
            ..EmployeeInput::default()
        };
        let unknown_password = hash_off_runtime(new_token()).await?;
        let created = create_invited(pool, actor, &input, &unknown_password, now).await;
        naming_the_holder(
            pool,
            actor.tenant_id,
            &input.email,
            created,
            already_has_user,
        )
        .await
    }

    /// `result` as a server function answers it, with a taken e-mail
    /// ([`LegajoError::DuplicateEmail`]) naming who has it with `named`
    /// only when that is a person of company `tenant_id` with an account;
    /// any other taken e-mail keeps the generic refusal, which says nothing
    /// of another company. The one rule of the invitation and of a new
    /// user ([`crate::employees::new_user`]).
    pub(crate) async fn naming_the_holder<T>(
        pool: &PgPool,
        tenant_id: Uuid,
        email: &str,
        result: Result<T, LegajoError>,
        named: fn(&str) -> String,
    ) -> Result<T, ServerFnError> {
        match result {
            Ok(value) => Ok(value),
            Err(LegajoError::DuplicateEmail) => {
                match account_holder(pool, tenant_id, email).await? {
                    Some(name) => Err(ServerFnError::new(named(&name))),
                    None => Err(LegajoError::DuplicateEmail.into_server()),
                }
            }
            Err(LegajoError::Other(err)) => Err(err),
        }
    }

    /// The name of the person of company `tenant_id` whose legajo has
    /// e-mail `email` and an account, if any: who a taken e-mail names.
    async fn account_holder(
        pool: &PgPool,
        tenant_id: Uuid,
        email: &str,
    ) -> Result<Option<String>, ServerFnError> {
        let name = sqlx::query_scalar(
            "SELECT e.first_name || ' ' || e.last_name FROM employees e \
             WHERE e.tenant_id = $1 AND e.email = $2 \
               AND EXISTS (SELECT 1 FROM users u \
                           WHERE u.employee_id = e.id AND u.tenant_id = e.tenant_id)",
        )
        .bind(tenant_id)
        .bind(normalized_email(email))
        .fetch_optional(pool)
        .await?;
        Ok(name)
    }

    /// The legajo, its account and its invitation, in one transaction.
    async fn create_invited(
        pool: &PgPool,
        actor: &AuthUser,
        input: &EmployeeInput,
        unknown_password: &str,
        now: DateTime<Utc>,
    ) -> Result<IssuedLink, LegajoError> {
        let mut tx = pool.begin().await?;
        let employee = save_legajo_in(
            &mut tx,
            actor.tenant_id,
            None,
            input,
            None,
            Chosen::default(),
        )
        .await?;
        let user = create_account(&mut tx, actor.tenant_id, employee, unknown_password).await?;
        let link = issue(
            &mut tx,
            actor.tenant_id,
            user,
            employee,
            LinkPurpose::Invitation,
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(link)
    }

    /// The account of legajo `employee` of `tenant_id`, inside the caller's
    /// transaction: the legajo's e-mail, the Colaborador role and
    /// `password_hash`; it has not signed in ("Sin ingresar"). An e-mail
    /// another account has is [`LegajoError::DuplicateEmail`].
    pub(crate) async fn create_account(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee: Uuid,
        password_hash: &str,
    ) -> Result<Uuid, LegajoError> {
        sqlx::query_scalar(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             SELECT e.tenant_id, e.email, $3, 'employee', e.id FROM employees e \
             WHERE e.id = $1 AND e.tenant_id = $2 \
             RETURNING id",
        )
        .bind(employee)
        .bind(tenant_id)
        .bind(password_hash)
        .fetch_one(conn)
        .await
        .map_err(email_conflict)
    }

    /// The link of `purpose` for the account of legajo `id` of `actor`'s
    /// company at instant `now` ([`super::renew_invitation`],
    /// [`super::reset_password_link`]), under the company's deactivation
    /// lock. Refused, writing nothing: another company's or an unknown
    /// legajo ([`EMPLOYEE_NOT_FOUND`]), a legajo without an account
    /// ([`NO_ACCOUNT`]) or with several ([`SEVERAL_ACCOUNTS`]), an inactive one ([`DEACTIVATED`]) and, for an
    /// invitation, an account that already signed in
    /// ([`ALREADY_SIGNED_IN`]).
    pub async fn issue_at(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
        purpose: LinkPurpose,
        now: DateTime<Utc>,
    ) -> Result<IssuedLink, ServerFnError> {
        const { AdminOnly::new(Permission::UsersEdit) }.check(actor)?;
        let mut tx = pool.begin().await?;
        lock_deactivations(&mut tx, actor.tenant_id).await?;
        let rows: Vec<(String, Option<Uuid>, bool)> = sqlx::query_as(
            "SELECT e.status, u.id, u.first_sign_in_at IS NOT NULL FROM employees e \
             LEFT JOIN users u ON u.employee_id = e.id AND u.tenant_id = e.tenant_id \
             WHERE e.id = $1 AND e.tenant_id = $2",
        )
        .bind(id)
        .bind(actor.tenant_id)
        .fetch_all(&mut *tx)
        .await?;
        let (status, user, signed_in) = match rows.as_slice() {
            [] => return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND)),
            [(status, Some(user), signed_in)] => (status, *user, *signed_in),
            [(_, None, _)] => return Err(ServerFnError::new(NO_ACCOUNT)),
            _ => return Err(ServerFnError::new(SEVERAL_ACCOUNTS)),
        };
        if status == "inactive" {
            return Err(ServerFnError::new(DEACTIVATED));
        }
        if purpose == LinkPurpose::Invitation && signed_in {
            return Err(ServerFnError::new(ALREADY_SIGNED_IN));
        }
        let link = issue(&mut tx, actor.tenant_id, user, id, purpose, now).await?;
        tx.commit().await?;
        Ok(link)
    }
}

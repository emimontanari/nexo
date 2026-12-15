//! The server side of the roles screen (S8, T8 builds it; S9 and the
//! parent's defaults of L8 of `odd/tasks/usuarios-roles-ajustes.md`): a
//! role's permissions with the catalogue, saving those of Líder or
//! Colaborador, who has each role, and adding or removing an
//! Administrador. RR.HH. (`users.role = 'admin'`) only, always within its
//! own company.
//!
//! - Administrador's permissions are fixed: every one, never stored, never
//!   saved.
//! - A saved set is validated whole before anything is written: an unknown
//!   key, or a permission the role may not hold, refuses it. Every grant
//!   and revocation it makes is recorded (`role_changes`: who, when, what).
//! - At least one administrator able to sign in always remains and nobody
//!   removes their own Administrador role. Both rules run under the same
//!   lock as deactivating a legajo
//!   ([`crate::employees::ssr::lock_deactivations`]), which keeps the same
//!   invariant, so two admins removing each other, or one deactivating the
//!   other while being removed, never leave the company without one.
//! - Removing the role leaves the account as `'leader'` when the person
//!   has an active direct report, `'employee'` otherwise, so the guards
//!   that still read `users.role` (until T9) keep treating them as before.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::catalogue::{Permission, SystemRole};

/// The refusal of whoever is not RR.HH.
pub const DENIED: &str = "No tenés permisos para esta acción.";
/// Saving Administrador's permissions.
pub const ADMIN_FIXED: &str = "Los permisos de Administrador no se pueden cambiar.";
/// The start of the refusal of a key the catalogue does not have.
pub const UNKNOWN_PREFIX: &str = "No existe el permiso «";
/// Removing one's own Administrador role.
pub const OWN_ADMIN: &str = "No podés quitarte tu propio rol de Administrador.";
/// Removing the last administrator able to sign in.
pub const LAST_ADMIN: &str = "Tiene que quedar al menos un administrador que pueda ingresar.";
/// A user who is not one of the company's.
pub const USER_NOT_FOUND: &str = "El usuario no existe.";

/// The refusal of a permission `role` may not hold.
pub fn not_holdable(role: SystemRole, permission: Permission) -> String {
    format!(
        "{} no puede tener el permiso «{}».",
        role.label(),
        permission.info().label
    )
}

/// One permission of a role: the screen reads its label, description,
/// module, surface and reach from the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionLine {
    pub permission: Permission,
    pub granted: bool,
}

/// A role's permissions: every one it may hold, in catalogue order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleGrants {
    pub role: SystemRole,
    /// `false` for Administrador.
    pub editable: bool,
    pub lines: Vec<PermissionLine>,
}

/// An administrator of the company.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub user_id: Uuid,
    /// The legajo's name, or the email without a legajo.
    pub name: String,
    pub email: String,
}

/// Who has each role.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleHolders {
    /// By name.
    pub admins: Vec<Member>,
    /// Accounts able to sign in with an active direct report.
    pub leaders: u64,
    /// Accounts able to sign in with a legajo.
    pub collaborators: u64,
}

/// `role`'s permissions in the caller's company (RR.HH. only).
#[server(input = Json)]
pub async fn role_permissions(role: SystemRole) -> Result<RoleGrants, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "role_permissions",
        admin.tenant_id,
        ssr::permissions(&pool, &admin, role).await,
    )
}

/// Replaces the permissions of the editable `role` with `keys` (RR.HH.
/// only) and answers them as stored.
#[server(input = Json)]
pub async fn save_role_permissions(
    role: SystemRole,
    keys: Vec<String>,
) -> Result<RoleGrants, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "save_role_permissions",
        admin.tenant_id,
        ssr::save(&pool, &admin, role, &keys).await,
    )
}

/// Who has each role in the caller's company (RR.HH. only).
#[server(input = Json)]
pub async fn role_members() -> Result<RoleHolders, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "role_members",
        admin.tenant_id,
        ssr::members(&pool, &admin).await,
    )
}

/// Makes `user` an administrator (RR.HH. only).
#[server(input = Json)]
pub async fn add_administrator(user: Uuid) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "add_administrator",
        admin.tenant_id,
        ssr::add_admin(&pool, &admin, user).await,
    )
}

/// Takes the Administrador role from `user` (RR.HH. only; never oneself,
/// never the last one).
#[server(input = Json)]
pub async fn remove_administrator(user: Uuid) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "remove_administrator",
        admin.tenant_id,
        ssr::remove_admin(&pool, &admin, user).await,
    )
}

/// The database side of the server functions above.
#[cfg(feature = "ssr")]
pub mod ssr {
    use std::collections::BTreeSet;

    use leptos::prelude::ServerFnError;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    use super::*;
    use crate::auth::ssr::LEGAJO_ALLOWS_SIGN_IN;
    use crate::auth::{AuthUser, Role};
    use crate::turnos::assignment::ssr::TEAM;

    /// RR.HH. only.
    fn allowed(actor: &AuthUser) -> Result<(), ServerFnError> {
        if actor.role == Role::Admin {
            Ok(())
        } else {
            Err(ServerFnError::new(DENIED))
        }
    }

    /// [`TEAM`] for the legajo `column` instead of the bound `$2`.
    fn team_of(column: &str) -> String {
        TEAM.replace("$2", column)
    }

    /// The editable `role`'s stored grants in `tenant`, known and holdable
    /// (what the resolver reads).
    async fn stored(
        pool: &PgPool,
        tenant: Uuid,
        role: SystemRole,
    ) -> Result<BTreeSet<Permission>, ServerFnError> {
        let keys: Vec<String> = sqlx::query_scalar(
            "SELECT permission FROM role_permissions WHERE tenant_id = $1 AND role = $2",
        )
        .bind(tenant)
        .bind(role.key())
        .fetch_all(pool)
        .await?;
        Ok(keys
            .iter()
            .filter_map(|key| Permission::from_key(key))
            .filter(|permission| permission.may_be_held_by(role))
            .collect())
    }

    /// `role`'s permissions in `actor`'s company.
    pub async fn permissions(
        pool: &PgPool,
        actor: &AuthUser,
        role: SystemRole,
    ) -> Result<RoleGrants, ServerFnError> {
        allowed(actor)?;
        let granted = if role.editable() {
            stored(pool, actor.tenant_id, role).await?
        } else {
            Permission::all().collect()
        };
        Ok(RoleGrants {
            role,
            editable: role.editable(),
            lines: Permission::all()
                .filter(|permission| permission.may_be_held_by(role))
                .map(|permission| PermissionLine {
                    permission,
                    granted: granted.contains(&permission),
                })
                .collect(),
        })
    }

    /// The permissions of `keys` for `role`, or the refusal of the first
    /// that is unknown or that `role` may not hold.
    fn validate(role: SystemRole, keys: &[String]) -> Result<Vec<Permission>, String> {
        let mut wanted = BTreeSet::new();
        for key in keys {
            let key = key.trim();
            let Some(permission) = Permission::from_key(key) else {
                return Err(format!("{UNKNOWN_PREFIX}{key}»."));
            };
            if !permission.may_be_held_by(role) {
                return Err(not_holdable(role, permission));
            }
            wanted.insert(permission);
        }
        Ok(wanted.into_iter().collect())
    }

    /// Replaces `role`'s grants in `actor`'s company with `keys`, in one
    /// transaction that records each grant and revocation it makes. Nothing
    /// is written when the set is refused.
    pub async fn save(
        pool: &PgPool,
        actor: &AuthUser,
        role: SystemRole,
        keys: &[String],
    ) -> Result<RoleGrants, ServerFnError> {
        allowed(actor)?;
        if !role.editable() {
            return Err(ServerFnError::new(ADMIN_FIXED));
        }
        let wanted = validate(role, keys).map_err(ServerFnError::new)?;
        let wanted: Vec<&str> = wanted.iter().map(|permission| permission.key()).collect();
        let mut tx = pool.begin().await?;
        // What this transaction changes, as the rows it deleted and
        // inserted: two concurrent saves never record the same change.
        let revoked: Vec<String> = sqlx::query_scalar(
            "DELETE FROM role_permissions \
             WHERE tenant_id = $1 AND role = $2 AND permission <> ALL($3) \
             RETURNING permission",
        )
        .bind(actor.tenant_id)
        .bind(role.key())
        .bind(&wanted)
        .fetch_all(&mut *tx)
        .await?;
        let granted: Vec<String> = sqlx::query_scalar(
            "INSERT INTO role_permissions (tenant_id, role, permission) \
             SELECT $1, $2, unnest($3::text[]) \
             ON CONFLICT DO NOTHING RETURNING permission",
        )
        .bind(actor.tenant_id)
        .bind(role.key())
        .bind(&wanted)
        .fetch_all(&mut *tx)
        .await?;
        for (action, keys) in [("revoke", &revoked), ("grant", &granted)] {
            sqlx::query(
                "INSERT INTO role_changes (tenant_id, changed_by, role, action, permission) \
                 SELECT $1, $2, $3, $4, unnest($5::text[])",
            )
            .bind(actor.tenant_id)
            .bind(actor.id)
            .bind(role.key())
            .bind(action)
            .bind(keys)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        permissions(pool, actor, role).await
    }

    /// Who has each role in `actor`'s company: the administrators by name,
    /// and how many accounts able to sign in are Líder and Colaborador.
    pub async fn members(pool: &PgPool, actor: &AuthUser) -> Result<RoleHolders, ServerFnError> {
        allowed(actor)?;
        let admins: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT u.id, COALESCE(e.first_name || ' ' || e.last_name, u.email), u.email \
             FROM users u \
             LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.tenant_id = $1 AND u.role = 'admin' \
             ORDER BY 2, u.email",
        )
        .bind(actor.tenant_id)
        .fetch_all(pool)
        .await?;
        let (leaders, collaborators): (i64, i64) = sqlx::query_as(&format!(
            "SELECT COUNT(*) FILTER (WHERE EXISTS ( \
                        SELECT 1 FROM employees e \
                        WHERE e.tenant_id = u.tenant_id AND {} AND e.status = 'active')), \
                    COUNT(*) \
             FROM users u \
             JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.tenant_id = $1 AND {LEGAJO_ALLOWS_SIGN_IN}",
            team_of("u.employee_id")
        ))
        .bind(actor.tenant_id)
        .fetch_one(pool)
        .await?;
        Ok(RoleHolders {
            admins: admins
                .into_iter()
                .map(|(user_id, name, email)| Member {
                    user_id,
                    name,
                    email,
                })
                .collect(),
            leaders: leaders.max(0) as u64,
            collaborators: collaborators.max(0) as u64,
        })
    }

    /// Takes the company's lock on its administrators (the one deactivating
    /// a legajo takes) and confirms `actor` is still one of them: an admin
    /// removed a moment ago acts no more.
    async fn lock_admins(conn: &mut PgConnection, actor: &AuthUser) -> Result<(), ServerFnError> {
        crate::employees::ssr::lock_deactivations(conn, actor.tenant_id).await?;
        let still: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM users \
                            WHERE id = $1 AND tenant_id = $2 AND role = 'admin')",
        )
        .bind(actor.id)
        .bind(actor.tenant_id)
        .fetch_one(&mut *conn)
        .await?;
        if still {
            Ok(())
        } else {
            Err(ServerFnError::new(DENIED))
        }
    }

    /// The stored role of `user` in `tenant`, locked for this transaction.
    async fn stored_role(
        conn: &mut PgConnection,
        tenant: Uuid,
        user: Uuid,
    ) -> Result<String, ServerFnError> {
        let role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM users WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
        )
        .bind(user)
        .bind(tenant)
        .fetch_optional(&mut *conn)
        .await?;
        role.ok_or_else(|| ServerFnError::new(USER_NOT_FOUND))
    }

    /// Records a change of who is an administrator.
    async fn record_member(
        conn: &mut PgConnection,
        actor: &AuthUser,
        action: &str,
        user: Uuid,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "INSERT INTO role_changes (tenant_id, changed_by, role, action, member_id) \
             VALUES ($1, $2, 'admin', $3, $4)",
        )
        .bind(actor.tenant_id)
        .bind(actor.id)
        .bind(action)
        .bind(user)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// Makes `user` of `actor`'s company an administrator; one already is
    /// changes nothing.
    pub async fn add_admin(
        pool: &PgPool,
        actor: &AuthUser,
        user: Uuid,
    ) -> Result<(), ServerFnError> {
        allowed(actor)?;
        let mut tx = pool.begin().await?;
        lock_admins(&mut tx, actor).await?;
        if stored_role(&mut tx, actor.tenant_id, user).await? == Role::Admin.as_str() {
            return Ok(());
        }
        sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1 AND tenant_id = $2")
            .bind(user)
            .bind(actor.tenant_id)
            .execute(&mut *tx)
            .await?;
        record_member(&mut tx, actor, "add", user).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Takes the Administrador role from `user` of `actor`'s company: never
    /// `actor`'s own, never when no other administrator able to sign in
    /// would remain (the rule deactivating a legajo keeps). Someone who is
    /// not an administrator changes nothing.
    pub async fn remove_admin(
        pool: &PgPool,
        actor: &AuthUser,
        user: Uuid,
    ) -> Result<(), ServerFnError> {
        allowed(actor)?;
        if user == actor.id {
            return Err(ServerFnError::new(OWN_ADMIN));
        }
        let mut tx = pool.begin().await?;
        lock_admins(&mut tx, actor).await?;
        if stored_role(&mut tx, actor.tenant_id, user).await? != Role::Admin.as_str() {
            return Ok(());
        }
        let (another, leads): (bool, bool) = sqlx::query_as(&format!(
            "SELECT EXISTS (SELECT 1 FROM users u \
                            LEFT JOIN employees e \
                              ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
                            WHERE u.tenant_id = $1 AND u.role = 'admin' AND u.id <> $2 \
                              AND {LEGAJO_ALLOWS_SIGN_IN}), \
                    EXISTS (SELECT 1 FROM users u \
                            JOIN employees e ON e.tenant_id = u.tenant_id AND {} \
                            WHERE u.id = $2 AND u.tenant_id = $1 AND e.status = 'active')",
            team_of("u.employee_id")
        ))
        .bind(actor.tenant_id)
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        if !another {
            return Err(ServerFnError::new(LAST_ADMIN));
        }
        let role = if leads { Role::Leader } else { Role::Employee };
        sqlx::query("UPDATE users SET role = $1 WHERE id = $2 AND tenant_id = $3")
            .bind(role.as_str())
            .bind(user)
            .bind(actor.tenant_id)
            .execute(&mut *tx)
            .await?;
        record_member(&mut tx, actor, "remove", user).await?;
        tx.commit().await?;
        Ok(())
    }
}

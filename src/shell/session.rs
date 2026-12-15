//! What each shell awaits before it renders: one server call that answers
//! the session (who is signed in, and for the console, the gate's
//! verdict) together with the brand of that person's organization (S6 and
//! S11 of `odd/tasks/usuarios-roles-ajustes.md`). One await per shell, so
//! the server renders the shell in place, with the name and the colour,
//! in the first response.

use super::admin::AdminAccess;
use crate::auth::AuthUser;
use crate::settings::OrgBrand;
use leptos::prelude::*;

/// The signed-in person and the brand of their organization, or `None`
/// when signed out (the panel's guard, as `crate::auth::current_user`).
#[server]
pub async fn panel_session() -> Result<Option<(AuthUser, OrgBrand)>, ServerFnError> {
    use crate::auth::ssr::current_user_from_session;
    use crate::settings::ssr::shell_brand;

    let Some(user) = current_user_from_session().await? else {
        return Ok(None);
    };
    let brand = shell_brand(&user).await;
    Ok(Some((user, brand)))
}

/// The console gate's verdict ([`super::check_admin_access`]) and the
/// brand of the signed-in person's organization (the default when signed
/// out: nothing is shown with it).
#[server]
pub async fn admin_session() -> Result<(AdminAccess, OrgBrand), ServerFnError> {
    use crate::settings::ssr::shell_brand;

    let access = super::check_admin_access().await?;
    let brand = match &access {
        AdminAccess::SignedOut => OrgBrand::default(),
        AdminAccess::Denied { user, .. } | AdminAccess::Admin(user) => shell_brand(user).await,
    };
    Ok((access, brand))
}

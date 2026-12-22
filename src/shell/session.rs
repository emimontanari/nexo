//! What each shell awaits before it renders: one server call that answers
//! the session (who is signed in, and for the console, the gate's
//! verdict) together with the brand of that person's organization (S6 and
//! S11 of `odd/tasks/usuarios-roles-ajustes.md`) and what they hold (the
//! resolver's answer, S7: the navigation and the pages offer only that).
//! One await per shell, so the server renders the shell in place, with the
//! name, the colour and the navigation, in the first response.

use super::admin::AdminAccess;
use crate::auth::AuthUser;
use crate::permissions::Held;
use crate::settings::OrgBrand;
use leptos::prelude::*;

/// The signed-in person, the brand of their organization and what they
/// hold, or `None` when signed out (the panel's guard, as
/// `crate::auth::current_user`).
#[server]
pub async fn panel_session() -> Result<Option<(AuthUser, OrgBrand, Held)>, ServerFnError> {
    use crate::auth::ssr::current_user_from_session;
    use crate::permissions::ssr::grants;
    use crate::settings::ssr::shell_brand;

    let Some(user) = current_user_from_session().await? else {
        return Ok(None);
    };
    let held = grants(&user).await?.held();
    let brand = shell_brand(&user).await;
    Ok(Some((user, brand, held)))
}

/// The console gate's verdict ([`super::check_admin_access`]), the brand
/// of the signed-in person's organization (the default when signed out:
/// nothing is shown with it) and what they hold.
#[server]
pub async fn admin_session() -> Result<(AdminAccess, OrgBrand, Held), ServerFnError> {
    use crate::settings::ssr::shell_brand;

    let (access, held) = super::admin::ssr::access().await?;
    let brand = match &access {
        AdminAccess::SignedOut => OrgBrand::default(),
        AdminAccess::Denied { user, .. } | AdminAccess::Admin(user) => shell_brand(user).await,
    };
    Ok((access, brand, held))
}

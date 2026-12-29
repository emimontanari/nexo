//! Admin console (F0-24, issue #41; admin.md §Shell, README §2.8 and §3.3):
//! the `/admin/*` area, for the admin role only.
//!
//! - Access is decided on the server by [`check_admin_access`], which asks
//!   the resolver for `consola.ingresar` (only Administrador holds it):
//!   signed out → `/acceso`; a leader or employee gets the same notice the
//!   Legajos page shows them ("No tenés permisos para esta acción.") inside
//!   the collaborator shell, never the admin chrome; an admin gets the
//!   console shell ([`crate::layout::AdminShell`]).
//! - The pages keep their own server-side guards (Usuarios is the Legajos
//!   page, whose server functions are admin-only).
//! - [`AdminHomePage`] is the console landing: one card per section of
//!   [`ADMIN_NAV`].

use super::nav::{
    ADMIN_LEAVE_ROUTE, ADMIN_NAV, ADMIN_ROLES_ROUTE, ADMIN_SETTINGS_ROUTE, ADMIN_SHIFTS_ROUTE,
    ADMIN_USERS_ROUTE,
};
use crate::auth::AuthUser;
use crate::ui::{HubCard, PageHeader};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// Verdict of the admin console gate for the current session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AdminAccess {
    /// No session: the console sends the visitor to sign in.
    SignedOut,
    /// Signed in without the admin role: `notice` is the role guard's
    /// message, shown in the collaborator shell of `user`.
    Denied { user: AuthUser, notice: String },
    /// An admin: the console renders.
    Admin(AuthUser),
}

/// Decides, on the server, whether the session may use the admin console
/// (`consola.ingresar`, [`ssr::access`]).
#[server]
pub async fn check_admin_access() -> Result<AdminAccess, ServerFnError> {
    ssr::access().await.map(|(access, _)| access)
}

#[cfg(feature = "ssr")]
pub(crate) mod ssr {
    use super::AdminAccess;
    use crate::attendance::clock::refusal_text;
    use crate::permissions::{Held, Permission};
    use leptos::prelude::ServerFnError;

    /// The console gate's verdict for the session, from its grants
    /// (`consola.ingresar`), and what the session holds (nothing when
    /// signed out).
    pub async fn access() -> Result<(AdminAccess, Held), ServerFnError> {
        use crate::auth::ssr::current_user_from_session;
        use crate::permissions::ssr::grants;

        let Some(user) = current_user_from_session().await? else {
            return Ok((AdminAccess::SignedOut, Held::default()));
        };
        let grants = grants(&user).await?;
        let access = match grants.check(Permission::Console) {
            Ok(()) => AdminAccess::Admin(user),
            Err(denied) => AdminAccess::Denied {
                user,
                notice: refusal_text(&denied),
            },
        };
        Ok((access, grants.held()))
    }
}

/// The notice an admin-only page shows a leader or an employee (same markup
/// as the Legajos page's).
#[component]
pub fn AdminDenied(
    /// The role guard's message.
    notice: String,
) -> impl IntoView {
    view! {
        <div class="max-w-6xl mx-auto">
            <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">{notice}</p>
        </div>
    }
}

/// One line about what a console section holds.
fn section_description(route: &str) -> &'static str {
    match route {
        ADMIN_USERS_ROUTE => "Legajos del personal: altas, ediciones y desactivaciones.",
        ADMIN_ROLES_ROUTE => "Qué puede hacer cada rol y quiénes son administradores.",
        crate::shell::nav::ADMIN_SEGMENTATION_ROUTE => {
            "Cómo agrupás a las personas: área, puesto, sede y las segmentaciones que crees."
        }
        ADMIN_LEAVE_ROUTE => "Tipos de licencia: cuáles se piden, su ícono y si descuentan saldo.",
        ADMIN_SHIFTS_ROUTE => {
            "Repositorio de turnos: cada turno con su color, horarios y descripción."
        }
        ADMIN_SETTINGS_ROUTE => {
            "Datos de la organización: nombre, email de soporte, zona horaria y color."
        }
        _ => "",
    }
}

/// Landing of the admin console (`/admin`): title plus one hub card per
/// section that exists ([`ADMIN_NAV`]). No data of its own.
#[component]
pub fn AdminHomePage() -> impl IntoView {
    let cards = ADMIN_NAV
        .iter()
        .map(|item| {
            view! {
                <HubCard
                    icon=item.icon
                    title=item.label
                    description=section_description(item.route)
                    href=item.route
                />
            }
        })
        .collect_view();

    view! {
        <div class="mx-auto max-w-content">
            <PageHeader
                title="Consola de administración"
                subtitle="Configurá tu organización: cada sección reúne sus altas, ediciones y ajustes."
            />
            <div class="grid gap-4 sm:grid-cols-2">{cards}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attr, open_tags};

    #[test]
    fn landing_links_every_section_once() {
        let html = Owner::new().with(|| view! { <AdminHomePage/> }.into_view().to_html());

        assert!(html.contains(">Consola de administración</h1>"), "{html}");
        let cards = open_tags(&html, "<a ");
        assert_eq!(cards.len(), ADMIN_NAV.len(), "{html}");
        for (card, item) in cards.iter().zip(ADMIN_NAV) {
            assert_eq!(attr(card, "href"), Some(item.route), "{card}");
            assert!(html.contains(&format!(">{}</span>", item.label)), "{html}");
            assert!(!section_description(item.route).is_empty(), "{item:?}");
        }
    }
}

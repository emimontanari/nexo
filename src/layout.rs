//! Chrome of the authenticated area: the collaborator shell (`/panel`) and
//! the admin console shell (`/admin`, F0-24). Both follow the artboard
//! `design/muro-humand/01-muro-desktop.html` (muro-humand S3): a full-width
//! top bar on top, and below it the sidebar (sticky under the top bar) next
//! to the content, on the `canvas` background. The navigation itself is
//! data in [`crate::shell::nav`]. Both shells also provide the revision the
//! clocks on screen share ([`ClockRevision`]), above the top bar and the
//! page, so acting on either one refreshes both, and the brand of the
//! organization ([`ShellBrand`], S6 and S11 of
//! `odd/tasks/usuarios-roles-ajustes.md`): its name in the top bar and its
//! colour on the shell's root. The brand arrives with the session the
//! parent route awaits ([`crate::shell::session`]), so the shells await
//! nothing of their own and the server renders them, already branded, in
//! the first response.

use crate::attendance::clock::ClockRevision;
use crate::auth::AuthUser;
use crate::permissions::Held;
use crate::settings::{OrgBrand, ShellBrand};
use crate::shell::{ShellKind, ShellPrefs, Sidebar, TopBar};
use leptos::prelude::*;

/// Classes of the shell root: the page canvas and the primary ink.
const ROOT: &str = "min-h-screen bg-canvas text-ink";

/// Classes of the content column, to the right of the sidebar.
const MAIN: &str = "flex-1 min-w-0 px-4 md:px-6 py-6";

/// Top bar + sidebar shell for the authenticated panel. Rendered once by
/// the `/panel` parent route (see `crate::app`), so it persists across page
/// navigation; `data-shell="panel"` marks its root.
#[component]
pub fn PanelShell(
    user: AuthUser,
    /// The organization of `user`, as the session call brought it.
    brand: OrgBrand,
    /// What `user` holds, as the session call brought it.
    held: Held,
    children: Children,
) -> impl IntoView {
    // What the navigation and the pages offer.
    provide_context(held.clone());
    // Rail mode and collapsed groups, shared by the sidebar and the top bar.
    ShellPrefs::provide();
    // The revision of the clocks on screen: the chip of the bar and the
    // Reloj page read it, so an action in either place refreshes both.
    ClockRevision::provide();
    // The organization's name and colour, for the top bar and the root.
    let brand = ShellBrand::provide(brand);
    let role = user.role;

    view! {
        // The organization's colour, when it has one (no `style` at all
        // otherwise: the default tokens).
        <div data-shell="panel" class=ROOT style=move || brand.style()>
            // Top bar (F0-23), full width: hamburger, brand, actions, avatar menu.
            <TopBar user held=held.clone()/>
            <div class="flex items-start">
                // Sidebar (desktop): light, icons, active pill (F0-20).
                <Sidebar role held/>
                <main class=MAIN>{children()}</main>
            </div>
        </div>
    }
}

/// Top bar + sidebar shell of the admin console (F0-24), for admins only:
/// rendered once by the `/admin` parent route after the server-side gate
/// ([`crate::shell::admin_session`]), so it persists across console
/// pages; `data-shell="admin"` marks its root. Dark grouped sidebar
/// (`sidebar-admin` tokens) with the console navigation, and a top bar with
/// the "Admin" badge and the switcher back to the collaborator app.
#[component]
pub fn AdminShell(
    user: AuthUser,
    /// The organization of `user`, as the session call brought it.
    brand: OrgBrand,
    /// What `user` holds, as the session call brought it.
    held: Held,
    children: Children,
) -> impl IntoView {
    // What the navigation and the pages offer.
    provide_context(held.clone());
    // Rail mode and collapsed groups (the same stored preference as the app).
    ShellPrefs::provide();
    // The top bar is the same component in both shells: it finds the
    // revision here even though the console does not punch.
    ClockRevision::provide();
    let brand = ShellBrand::provide(brand);
    let role = user.role;

    view! {
        <div data-shell="admin" class=ROOT style=move || brand.style()>
            <TopBar user held=held.clone() kind=ShellKind::Admin/>
            <div class="flex items-start">
                <Sidebar role held kind=ShellKind::Admin/>
                <main class=MAIN>{children()}</main>
            </div>
        </div>
    }
}

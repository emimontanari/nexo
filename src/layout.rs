//! Chrome of the authenticated area: the collaborator shell (`/panel`) and
//! the admin console shell (`/admin`, F0-24), each a sidebar + top bar. The
//! navigation itself is data in [`crate::shell::nav`].

use crate::auth::AuthUser;
use crate::shell::{ShellKind, ShellPrefs, Sidebar, TopBar};
use leptos::prelude::*;

/// Sidebar + topbar shell for the authenticated panel. Rendered once by
/// the `/panel` parent route (see `crate::app`), so it persists across page
/// navigation; `data-shell="panel"` marks its root.
#[component]
pub fn PanelShell(user: AuthUser, children: Children) -> impl IntoView {
    // Rail mode and collapsed groups, shared by the sidebar and the top bar.
    ShellPrefs::provide();
    let role = user.role;

    view! {
        <div data-shell="panel" class="min-h-screen bg-slate-50 text-slate-900">
            <div class="flex">
                // Sidebar (desktop): light, icons, active pill (F0-20).
                <Sidebar role/>

                // Main column
                <div class="flex-1 flex flex-col min-h-screen">
                    // Top bar (F0-23): hamburger, organization, help, avatar menu.
                    <TopBar user/>
                    <main class="flex-1 px-4 md:px-6 py-6">{children()}</main>
                </div>
            </div>
        </div>
    }
}

/// Sidebar + top bar shell of the admin console (F0-24), for admins only:
/// rendered once by the `/admin` parent route after the server-side gate
/// ([`crate::shell::check_admin_access`]), so it persists across console
/// pages; `data-shell="admin"` marks its root. Dark grouped sidebar
/// (`sidebar-admin` tokens) with the console navigation, and a top bar with
/// the "Admin" badge and the switcher back to the collaborator app.
#[component]
pub fn AdminShell(user: AuthUser, children: Children) -> impl IntoView {
    // Rail mode and collapsed groups (the same stored preference as the app).
    ShellPrefs::provide();
    let role = user.role;

    view! {
        <div data-shell="admin" class="min-h-screen bg-slate-50 text-slate-900">
            <div class="flex">
                <Sidebar role kind=ShellKind::Admin/>
                <div class="flex-1 flex flex-col min-h-screen min-w-0">
                    <TopBar user kind=ShellKind::Admin/>
                    <main class="flex-1 px-4 md:px-6 py-6">{children()}</main>
                </div>
            </div>
        </div>
    }
}

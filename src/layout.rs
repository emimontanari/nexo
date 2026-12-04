//! Panel chrome: sidebar + topbar shell for the authenticated area. The
//! navigation itself is data in [`crate::shell::nav`].

use crate::auth::AuthUser;
use crate::shell::{ShellPrefs, Sidebar, TopBar};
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

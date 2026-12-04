//! Panel chrome: sidebar + topbar shell for the authenticated area. The
//! navigation itself is data in [`crate::shell::nav`].

use crate::auth::{AuthUser, Logout};
use crate::shell::{items_for, Sidebar};
use leptos::prelude::*;

/// Sidebar + topbar shell for the authenticated panel. Rendered once by
/// the `/panel` parent route (see `crate::app`), so it persists across page
/// navigation; `data-shell="panel"` marks its root.
#[component]
pub fn PanelShell(user: AuthUser, children: Children) -> impl IntoView {
    let logout_action = ServerAction::<Logout>::new();
    let display_name = user
        .employee_full_name
        .clone()
        .unwrap_or_else(|| user.email.clone());

    view! {
        <div data-shell="panel" class="min-h-screen bg-slate-50 text-slate-900">
            <div class="flex">
                // Sidebar (desktop): light, icons, active pill (F0-20).
                <Sidebar role=user.role/>

                // Main column
                <div class="flex-1 flex flex-col min-h-screen">
                    <header class="flex items-center justify-between gap-4 px-4 md:px-6 h-14 bg-white border-b border-slate-200">
                        // Mobile nav: horizontal scroller (unchanged until F0-22),
                        // fed from the same navigation data as the sidebar.
                        <nav class="flex gap-3 overflow-x-auto md:hidden text-sm">
                            {items_for(user.role)
                                .into_iter()
                                .map(|item| view! {
                                    <a
                                        href=item.route
                                        class="whitespace-nowrap text-slate-600 hover:text-blue-600"
                                    >
                                        {item.label}
                                    </a>
                                })
                                .collect_view()}
                        </nav>
                        <div class="hidden md:block"></div>
                        <div class="flex items-center gap-3">
                            <div class="text-right leading-tight">
                                <div class="text-sm font-medium">{display_name}</div>
                                <div class="text-xs text-slate-500">{user.role.label()}</div>
                            </div>
                            <ActionForm action=logout_action>
                                <button
                                    type="submit"
                                    class="rounded-lg border border-slate-300 px-3 py-1.5 text-sm text-slate-600 hover:bg-slate-100"
                                >
                                    "Salir"
                                </button>
                            </ActionForm>
                        </div>
                    </header>
                    <main class="flex-1 px-4 md:px-6 py-6">{children()}</main>
                </div>
            </div>
        </div>
    }
}

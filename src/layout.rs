//! Panel chrome: sidebar + topbar shell for the authenticated area.

use crate::auth::{AuthUser, Logout, Role};
use leptos::prelude::*;

/// Navigation entries for a role. Grows one entry per finished module;
/// it only ever lists modules that are actually built.
fn nav_items(role: Role) -> Vec<(&'static str, &'static str)> {
    let mut items = vec![
        ("Escritorio", "/panel"),
        ("Mi legajo", "/panel/legajo"),
        ("Asistencia", "/panel/asistencia"),
        ("Turnos", "/panel/turnos"),
        ("Vacaciones", "/panel/vacaciones"),
        ("Organigrama", "/panel/organigrama"),
        ("Muro", "/panel/muro"),
        ("Noticias", "/panel/noticias"),
        ("Reconocimientos", "/panel/reconocimientos"),
        ("Canjes", "/panel/canjes"),
        ("Celebraciones", "/panel/celebraciones"),
    ];
    if role == Role::Admin {
        items.push(("Legajos", "/panel/colaboradores"));
    }
    if role == Role::Admin || role == Role::Leader {
        items.push(("Aprobaciones", "/panel/aprobaciones"));
    }
    items
}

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
                // Sidebar (desktop)
                <aside class="hidden md:flex md:flex-col w-60 shrink-0 min-h-screen bg-slate-900 text-slate-100">
                    <div class="px-5 py-5 border-b border-slate-800">
                        <span class="text-xl font-bold">"Nexo"</span>
                    </div>
                    <nav class="flex-1 px-3 py-4 space-y-1 text-sm">
                        {nav_items(user.role)
                            .into_iter()
                            .map(|(label, href)| view! {
                                <a
                                    href=href
                                    class="block rounded-lg px-3 py-2 hover:bg-slate-800 text-slate-200"
                                >
                                    {label}
                                </a>
                            })
                            .collect_view()}
                    </nav>
                </aside>

                // Main column
                <div class="flex-1 flex flex-col min-h-screen">
                    <header class="flex items-center justify-between gap-4 px-4 md:px-6 h-14 bg-white border-b border-slate-200">
                        // Mobile nav: horizontal scroller
                        <nav class="flex gap-3 overflow-x-auto md:hidden text-sm">
                            {nav_items(user.role)
                                .into_iter()
                                .map(|(label, href)| view! {
                                    <a
                                        href=href
                                        class="whitespace-nowrap text-slate-600 hover:text-blue-600"
                                    >
                                        {label}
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

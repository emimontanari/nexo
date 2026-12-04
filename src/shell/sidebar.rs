//! Light sidebar of the collaborator app (F0-20).

use super::nav::{active_route, items_for, NavGroup, NavItem};
use crate::auth::Role;
use crate::ui::{Icon, IconName};
use leptos::prelude::*;
use leptos_router::hooks::use_location;

/// Classes shared by every entry.
const ENTRY: &str = "flex items-center gap-3 h-11 rounded-xl px-3 text-sm transition-colors";
/// The current entry: full-width soft pill, no side bar or colored text.
const ENTRY_CURRENT: &str = "bg-sidebar-collab-active text-sidebar-collab-ink-active font-semibold";
/// Any other entry.
const ENTRY_IDLE: &str = "font-medium hover:bg-surface-muted hover:text-ink";

/// Desktop sidebar of the collaborator app: 280 px (`w-sidebar`), light
/// surface, the entries `role` sees grouped with light section titles, each
/// an icon + label row. The entry of the current URL wears the pill and
/// `aria-current="page"`; it follows client-side navigation, since the shell
/// persists across pages.
#[component]
pub fn Sidebar(role: Role) -> impl IntoView {
    let pathname = use_location().pathname;
    let items = items_for(role);
    let active = {
        let items = items.clone();
        Memo::new(move |_| active_route(&items, &pathname.get()))
    };

    let groups = NavGroup::ALL
        .into_iter()
        .filter_map(|group| {
            let entries: Vec<NavItem> = items
                .iter()
                .filter(|item| item.group == group)
                .copied()
                .collect();
            (!entries.is_empty()).then(|| {
                let title_id = format!("nav-grupo-{}", group.slug());
                view! {
                    <div class="mt-5 first:mt-0">
                        <p
                            id=title_id.clone()
                            class="px-3 mb-1 text-xs font-semibold uppercase tracking-wide text-ink-subtle"
                        >
                            {group.label()}
                        </p>
                        <ul aria-labelledby=title_id class="space-y-1">
                            {entries
                                .into_iter()
                                .map(|item| view! { <SidebarEntry item active/> })
                                .collect_view()}
                        </ul>
                    </div>
                }
            })
        })
        .collect_view();

    view! {
        <aside class="hidden md:flex md:flex-col md:sticky md:top-0 w-sidebar shrink-0 h-screen bg-sidebar-collab text-sidebar-collab-ink border-r border-line">
            <div class="flex items-center h-14 px-6 border-b border-line">
                <span class="text-xl font-bold text-ink">"Nexo"</span>
            </div>
            <nav aria-label="Navegación principal" class="flex-1 overflow-y-auto px-3 py-4">
                {groups}
            </nav>
        </aside>
    }
}

/// One icon + label row; current when its route is the active one.
#[component]
fn SidebarEntry(item: NavItem, active: Memo<Option<&'static str>>) -> impl IntoView {
    let route = item.route;
    let icon: IconName = item.icon;
    let current = move || active.get() == Some(route);
    view! {
        <li>
            <a
                href=route
                aria-current=move || current().then_some("page")
                class=move || {
                    format!("{ENTRY} {}", if current() { ENTRY_CURRENT } else { ENTRY_IDLE })
                }
            >
                <Icon name=icon class="shrink-0"/>
                <span class="truncate">{item.label}</span>
            </a>
        </li>
    }
}

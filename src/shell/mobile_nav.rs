//! Mobile navigation of both shells (F0-22): below the `lg` breakpoint the
//! desktop sidebar is hidden and the hamburger of the top bar opens the same
//! navigation in a left [`Drawer`] (README §3.3, §3.5).

use super::nav::NavItem;
use super::sidebar::{use_active_entry, SidebarNav};
use crate::ui::drawer::{Drawer, DrawerSide};
use crate::ui::{ButtonVariant, IconButton, IconName};
use leptos::prelude::*;
use leptos_router::hooks::use_location;

/// Id of the navigation drawer (its dialog).
pub const MOBILE_NAV_ID: &str = "menu-movil";

/// Hamburger (mobile only) plus the navigation drawer it opens. The drawer
/// lists `items` (the entries of the shell the user sees), grouped like the
/// sidebar and sharing its collapsed groups, on the drawer's light surface;
/// it closes on Escape, on its close button, on the overlay, when an entry
/// is followed and when the URL changes (back and forward included).
#[component]
pub fn MobileNav(
    /// The entries, in display order.
    items: Vec<NavItem>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let active = use_active_entry(items.clone());
    let pathname = use_location().pathname;
    // Close on navigation (runs in the browser only).
    Effect::new(move |previous: Option<String>| {
        let path = pathname.get();
        if previous.is_some_and(|previous| previous != path) {
            open.set(false);
        }
        path
    });
    let close = Callback::new(move |()| open.set(false));

    view! {
        <div class="lg:hidden">
            <IconButton
                icon=IconName::Menu
                label="Menú"
                variant=ButtonVariant::Text
                attr:aria-haspopup="dialog"
                attr:aria-expanded=move || if open.get() { "true" } else { "false" }
                attr:aria-controls=move || open.get().then_some(MOBILE_NAV_ID)
                on:click=move |_| open.set(true)
            />
        </div>
        <Drawer open on_close=close title="Menú" id=MOBILE_NAV_ID side=DrawerSide::Left>
            <SidebarNav
                items=items.clone()
                active
                rail=false
                id_prefix="nav-movil"
                on_navigate=close
            />
        </Drawer>
    }
}

//! Top bar of the collaborator app (F0-23, colaborador.md §0, README §2.1):
//! 72 px (`h-topbar`), white with a thin bottom border. On the left the
//! hamburger (drawer below `lg`, rail toggle from `lg`) and the
//! organization; on the right the help button and the avatar menu ("Mi
//! perfil", "Salir").

use super::mobile_nav::MobileNav;
use super::sidebar::RailToggle;
use crate::auth::{AuthUser, Logout};
use crate::ui::{Avatar, AvatarSize, ButtonVariant, Icon, IconButton, IconName};
use leptos::html;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

/// Shown when the organization has no name to show.
pub const DEFAULT_ORG_NAME: &str = "Nexo";

/// Route of "Mi perfil" in the avatar menu.
pub const PROFILE_ROUTE: &str = "/panel/legajo";

/// Id of the avatar menu (its trigger is `<id>-trigger`).
pub const USER_MENU_ID: &str = "menu-usuario";

/// The top bar of the panel for `user`. `org_name` is the organization
/// shown on the left; [`DEFAULT_ORG_NAME`] when absent or blank (the
/// session does not carry the organization name yet).
#[component]
pub fn TopBar(
    /// The signed-in user (name, role, navigation).
    user: AuthUser,
    /// Name of the user's organization.
    #[prop(optional, into)]
    org_name: Option<String>,
) -> impl IntoView {
    let org_name = org_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_ORG_NAME.to_string());
    let org_initial = org_name
        .chars()
        .next()
        .unwrap_or('N')
        .to_uppercase()
        .to_string();
    let display_name = user
        .employee_full_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| user.email.clone());

    view! {
        <header class="sticky top-0 z-30 flex h-topbar shrink-0 items-center justify-between gap-4 border-b border-line bg-surface px-4 lg:px-6">
            <div class="flex min-w-0 items-center gap-2">
                <MobileNav role=user.role/>
                <RailToggle/>
                <div data-org-name="" class="flex min-w-0 items-center gap-3">
                    <span
                        aria-hidden="true"
                        class="flex size-9 shrink-0 items-center justify-center rounded-control bg-brand-600 font-bold text-on-brand"
                    >
                        {org_initial}
                    </span>
                    <span class="truncate text-lg font-semibold text-ink">{org_name}</span>
                </div>
            </div>
            <div class="flex shrink-0 items-center gap-2">
                <IconButton icon=IconName::CircleHelp label="Ayuda" variant=ButtonVariant::Text/>
                <AvatarMenu name=display_name role_label=user.role.label()/>
            </div>
        </header>
    }
}

/// Classes of the menu panel (below the trigger, right-aligned).
const MENU: &str = "absolute top-full right-0 z-40 mt-1 flex min-w-48 flex-col \
    rounded-control border border-line bg-surface py-1 shadow-overlay";

/// Classes of a menu item.
const ITEM: &str = "flex w-full items-center gap-2 px-3 py-2 text-left text-sm font-medium \
    whitespace-nowrap text-ink outline-none hover:bg-surface-muted focus-visible:bg-surface-muted";

/// Avatar button that opens the user menu: "Mi perfil" (link to the
/// employee file) and "Salir" (the same logout action form as before).
/// Follows the menu button pattern of `KebabMenu`: `aria-haspopup`,
/// `aria-expanded`, `aria-controls`; the menu is labelled by the trigger,
/// its items are `menuitem`s with roving focus (arrows, Home/End), Escape
/// closes it and returns the focus, Tab or a click outside closes it. The
/// menu is always in the page and `hidden` while closed, so the logout form
/// exists in the server HTML.
#[component]
fn AvatarMenu(name: String, role_label: &'static str) -> impl IntoView {
    let open = RwSignal::new(false);
    let root = NodeRef::<html::Div>::new();
    let profile = NodeRef::<html::A>::new();
    let logout = NodeRef::<html::Button>::new();
    let logout_action = ServerAction::<Logout>::new();
    let trigger_id = format!("{USER_MENU_ID}-trigger");

    // 0 = "Mi perfil", 1 = "Salir".
    let focus_item = move |index: usize| {
        let element: Option<web_sys::HtmlElement> = if index == 0 {
            profile.get_untracked().map(|a| a.unchecked_into())
        } else {
            logout.get_untracked().map(|b| b.unchecked_into())
        };
        if let Some(element) = element {
            let _ = element.focus();
        }
    };
    let open_at = move |index: usize| {
        open.set(true);
        request_animation_frame(move || focus_item(index));
    };
    let close = move |restore_focus: bool| {
        open.set(false);
        if restore_focus {
            let trigger = document()
                .get_element_by_id(&format!("{USER_MENU_ID}-trigger"))
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
            if let Some(trigger) = trigger {
                let _ = trigger.focus();
            }
        }
    };
    let focused_index = move || {
        let active = document().active_element();
        let on_logout = logout
            .get_untracked()
            .is_some_and(|b| active.as_ref() == Some(b.unchecked_ref::<web_sys::Element>()));
        usize::from(on_logout)
    };

    // Close on a pointer press outside (browser only).
    Effect::new(move |_| {
        let handle = window_event_listener(leptos::ev::pointerdown, move |ev| {
            if !open.get_untracked() {
                return;
            }
            let Some(root) = root.get_untracked() else {
                return;
            };
            let target = ev.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
            if !root.contains(target.as_ref()) {
                open.set(false);
            }
        });
        on_cleanup(move || handle.remove());
    });

    let on_trigger_keydown = move |ev: leptos::ev::KeyboardEvent| {
        let index = match ev.key().as_str() {
            "ArrowDown" => 0,
            "ArrowUp" => 1,
            _ => return,
        };
        ev.prevent_default();
        open_at(index);
    };
    let on_menu_keydown = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Escape" => {
            ev.prevent_default();
            ev.stop_propagation();
            close(true);
        }
        "Tab" => close(false),
        // Two items: either arrow moves to the other one.
        "ArrowDown" | "ArrowUp" => {
            ev.prevent_default();
            focus_item(1 - focused_index());
        }
        "Home" | "PageUp" => {
            ev.prevent_default();
            focus_item(0);
        }
        "End" | "PageDown" => {
            ev.prevent_default();
            focus_item(1);
        }
        _ => {}
    };

    view! {
        <div node_ref=root class="relative inline-flex">
            <button
                type="button"
                id=trigger_id.clone()
                aria-haspopup="menu"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls=USER_MENU_ID
                aria-label=format!("Menú de {name}")
                title=name.clone()
                class="flex items-center gap-2 rounded-pill p-1 pr-2 text-ink hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                on:click=move |_| {
                    if open.get_untracked() {
                        close(false);
                    } else {
                        open_at(0);
                    }
                }
                on:keydown=on_trigger_keydown
            >
                <Avatar name=name.clone() size=AvatarSize::Sm decorative=true/>
                <span class="hidden text-left leading-tight md:block">
                    <span class="block max-w-48 truncate text-sm font-medium">{name.clone()}</span>
                    <span class="block text-xs text-ink-muted">{role_label}</span>
                </span>
                <Icon name=IconName::ChevronDown size=16 class="shrink-0 text-ink-muted"/>
            </button>
            <div
                role="menu"
                id=USER_MENU_ID
                aria-labelledby=trigger_id
                aria-orientation="vertical"
                hidden=move || !open.get()
                class=MENU
                on:keydown=on_menu_keydown
            >
                <a
                    role="menuitem"
                    tabindex="-1"
                    href=PROFILE_ROUTE
                    node_ref=profile
                    class=ITEM
                    on:click=move |_| open.set(false)
                >
                    <Icon name=IconName::User size=16 class="shrink-0"/>
                    "Mi perfil"
                </a>
                <ActionForm action=logout_action>
                    <button
                        type="submit"
                        role="menuitem"
                        tabindex="-1"
                        node_ref=logout
                        class=ITEM
                    >
                        <Icon name=IconName::LogOut size=16 class="shrink-0"/>
                        "Salir"
                    </button>
                </ActionForm>
            </div>
        </div>
    }
}

//! Top bar of both shells (F0-23, colaborador.md §0, admin.md §Shell,
//! README §2.1): 72 px (`h-topbar`), white with a thin bottom border, as
//! wide as the shell with the sidebar below it (muro-humand S3). On the
//! left the hamburger (drawer below `lg`, rail toggle from `lg`) and the
//! brand (the organization's mark and name, a link to the shell's home),
//! with an "Admin" badge in the admin console (F0-24); on the right the
//! actions that work today, as outline buttons ("Invitar personas" for
//! admins, the switcher to the other shell for admins, "Iniciar jornada"
//! in the app, a link to Asistencia), the bell of the user's notifications
//! ([`NotificationBell`], S7 of `odd/tasks/vacaciones-cierre.md`) and the
//! avatar menu ("Mi perfil", "Salir"). Only working controls are rendered
//! (muro-humand S5): no search or help until they have a target.

use super::mobile_nav::MobileNav;
use super::nav::{ShellKind, ADMIN_HOME, ADMIN_USERS_ROUTE, PANEL_HOME};
use super::sidebar::RailToggle;
use crate::auth::{AuthUser, Logout};
use crate::notifications::bell::NotificationBell;
use crate::ui::{Avatar, AvatarSize, Icon, IconName};
use leptos::html;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

/// Shown when the organization has no name to show.
pub const DEFAULT_ORG_NAME: &str = "Nexo";

/// Route of "Mi perfil" in the avatar menu.
pub const PROFILE_ROUTE: &str = "/panel/legajo";

/// Id of the avatar menu panel.
pub const USER_MENU_ID: &str = "menu-usuario";

/// Id of the avatar menu trigger (its `<summary>`).
pub const USER_MENU_TRIGGER_ID: &str = "menu-usuario-trigger";

/// Route of "Iniciar jornada": the attendance page, where the day starts.
pub const ATTENDANCE_ROUTE: &str = "/panel/asistencia";

/// Classes of a top bar action link (the artboard's outline button: 40 px,
/// 14/600, brand border and ink; at least 104 px wide when labelled).
const ACTION: &str = "inline-flex h-10 shrink-0 items-center justify-center gap-1.5 \
    whitespace-nowrap rounded-control border border-brand-600 bg-surface px-3 text-sm \
    font-semibold text-brand-600 transition-colors hover:bg-brand-50 lg:min-w-26 \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// One action of the top bar: an outline link with an icon; its label is
/// visible from `lg` (icon only, with the label as tooltip and accessible
/// name, below).
#[component]
fn TopBarAction(
    href: &'static str,
    label: &'static str,
    icon: IconName,
    /// Marks the shell switcher (`data-shell-switch`).
    #[prop(optional)]
    switcher: bool,
) -> impl IntoView {
    view! {
        <a
            href=href
            title=label
            data-shell-switch=switcher.then_some("")
            class=ACTION
        >
            <Icon name=icon size=16 class="shrink-0"/>
            <span class="sr-only lg:not-sr-only">{label}</span>
        </a>
    }
}

/// The top bar of the `kind` shell for `user`. `org_name` is the
/// organization shown on the left; [`DEFAULT_ORG_NAME`] when absent or
/// blank (the session does not carry the organization name yet).
#[component]
pub fn TopBar(
    /// The signed-in user (name, role, navigation).
    user: AuthUser,
    /// The shell (collaborator app by default).
    #[prop(optional)]
    kind: ShellKind,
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
    let badge = (kind == ShellKind::Admin).then(|| {
        view! {
            <span
                data-admin-badge=""
                class="shrink-0 rounded-pill bg-sidebar-admin px-2 py-0.5 text-xs font-semibold text-sidebar-admin-ink"
            >
                "Admin"
            </span>
        }
    });
    let is_admin = user.role == crate::auth::Role::Admin;
    let home = match kind {
        ShellKind::Collab => PANEL_HOME,
        ShellKind::Admin => ADMIN_HOME,
    };
    // Admins only: Usuarios is where people are added.
    let invite = is_admin.then(|| {
        view! {
            <TopBarAction
                href=ADMIN_USERS_ROUTE
                label="Invitar personas"
                icon=IconName::UserPlus
            />
        }
    });
    let switcher = kind.switcher(user.role).map(|(href, label, icon)| {
        view! { <TopBarAction href label icon switcher=true/> }
    });
    // The collaborator's day starts on the attendance page.
    let jornada = (kind == ShellKind::Collab).then(|| {
        view! {
            <TopBarAction href=ATTENDANCE_ROUTE label="Iniciar jornada" icon=IconName::Clock/>
        }
    });

    view! {
        <header class="sticky top-0 z-30 flex h-topbar w-full shrink-0 items-center justify-between gap-4 border-b border-line bg-surface px-4">
            <div class="flex min-w-0 items-center gap-2.5">
                <MobileNav items=kind.items_for(user.role)/>
                <RailToggle/>
                <a
                    href=home
                    data-org-name=""
                    aria-label=format!("{org_name}, ir al inicio")
                    class="flex min-w-0 items-center gap-3 rounded-control focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                    <span
                        aria-hidden="true"
                        class="flex size-9 shrink-0 items-center justify-center rounded-control bg-brand-600 text-lg font-bold text-on-brand"
                    >
                        {org_initial}
                    </span>
                    // Below `sm` only the mark shows (artboard 02); the
                    // link's label still names the organization.
                    <span aria-hidden="true" class="hidden truncate text-lg font-semibold text-ink sm:block">
                        {org_name.clone()}
                    </span>
                </a>
                {badge}
            </div>
            <div class="flex shrink-0 items-center gap-2">
                {invite}
                {switcher}
                {jornada}
                <NotificationBell/>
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

/// Classes of the trigger (`<summary>`, without its default marker).
const TRIGGER: &str = "flex cursor-pointer list-none items-center gap-2 rounded-pill p-1 pr-2 \
    text-ink hover:bg-surface-muted [&::-webkit-details-marker]:hidden \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// The key a keyboard event reports (`"ArrowDown"`, `"Escape"`, …).
fn pressed(event: &leptos::ev::KeyboardEvent) -> String {
    web_sys::KeyboardEvent::key(event)
}

/// Avatar menu of the user: "Mi perfil" (link to the employee file) and
/// "Salir" (the same logout `ActionForm` as before).
///
/// It is a native disclosure (`<details>`/`<summary>`), so it opens, and
/// "Salir" submits its form, without JavaScript: before hydration or if the
/// WASM bundle fails, a plain `POST` signs the user out (L13 advisory). The
/// browser exposes the open state of the summary (`aria-expanded`) itself,
/// and the items stay in the tab order. Once hydrated it adds the keyboard
/// of the former menu button: ArrowDown/ArrowUp on the trigger open it on
/// the first/last item, the arrows and Home/End move between the items,
/// Escape closes it and returns the focus to the trigger, and moving the
/// focus or pressing the pointer outside closes it.
#[component]
fn AvatarMenu(name: String, role_label: &'static str) -> impl IntoView {
    let root = NodeRef::<html::Details>::new();
    let trigger = NodeRef::<html::Summary>::new();
    let profile = NodeRef::<html::A>::new();
    let logout = NodeRef::<html::Button>::new();
    let logout_action = ServerAction::<Logout>::new();

    let is_open = move || root.get_untracked().is_some_and(|menu| menu.open());
    let set_open = move |open: bool| {
        if let Some(menu) = root.get_untracked() {
            menu.set_open(open);
        }
    };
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
        set_open(true);
        request_animation_frame(move || focus_item(index));
    };
    let close = move |restore_focus: bool| {
        set_open(false);
        if restore_focus {
            if let Some(trigger) = trigger.get_untracked() {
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
    let contains = move |node: Option<web_sys::Node>| {
        root.get_untracked()
            .is_some_and(|menu| menu.contains(node.as_ref()))
    };

    // Close on a pointer press outside (browser only).
    Effect::new(move |_| {
        let handle = window_event_listener(leptos::ev::pointerdown, move |ev| {
            if is_open() && !contains(ev.target().and_then(|t| t.dyn_into().ok())) {
                set_open(false);
            }
        });
        on_cleanup(move || handle.remove());
    });

    let on_trigger_keydown = move |ev: leptos::ev::KeyboardEvent| match pressed(&ev).as_str() {
        "ArrowDown" => {
            ev.prevent_default();
            open_at(0);
        }
        "ArrowUp" => {
            ev.prevent_default();
            open_at(1);
        }
        "Escape" if is_open() => {
            ev.prevent_default();
            close(true);
        }
        _ => {}
    };
    let on_menu_keydown = move |ev: leptos::ev::KeyboardEvent| match pressed(&ev).as_str() {
        "Escape" => {
            ev.prevent_default();
            ev.stop_propagation();
            close(true);
        }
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
    // Tab (or any focus move) out of the menu closes it.
    let on_focusout = move |ev: leptos::ev::FocusEvent| {
        let next = ev.related_target().and_then(|t| t.dyn_into().ok());
        if next.is_some() && !contains(next) {
            set_open(false);
        }
    };

    view! {
        <details node_ref=root class="relative" on:focusout=on_focusout>
            <summary
                node_ref=trigger
                id=USER_MENU_TRIGGER_ID
                aria-controls=USER_MENU_ID
                aria-label=format!("Menú de {name}")
                title=name.clone()
                class=TRIGGER
                on:keydown=on_trigger_keydown
            >
                <Avatar name=name.clone() size=AvatarSize::Sm decorative=true/>
                <span class="hidden text-left leading-tight md:block">
                    <span class="block max-w-48 truncate text-sm font-medium">{name.clone()}</span>
                    <span class="block text-xs text-ink-muted">{role_label}</span>
                </span>
                <Icon name=IconName::ChevronDown size=16 class="shrink-0 text-ink-muted"/>
            </summary>
            <div
                id=USER_MENU_ID
                aria-labelledby=USER_MENU_TRIGGER_ID
                class=MENU
                on:keydown=on_menu_keydown
            >
                <a href=PROFILE_ROUTE node_ref=profile class=ITEM on:click=move |_| set_open(false)>
                    <Icon name=IconName::User size=16 class="shrink-0"/>
                    "Mi perfil"
                </a>
                <ActionForm action=logout_action>
                    <button type="submit" node_ref=logout class=ITEM>
                        <Icon name=IconName::LogOut size=16 class="shrink-0"/>
                        "Salir"
                    </button>
                </ActionForm>
            </div>
        </details>
    }
}

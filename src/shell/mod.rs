//! Shells of the authenticated area: navigation data and the chrome that
//! renders it (the collaborator sidebar, F0-20, with collapsible groups and
//! a remembered rail mode, F0-21; in a drawer on mobile, F0-22), the top
//! bar with the avatar menu (F0-23) and the admin console (F0-24): its
//! access gate, landing and dark sidebar. [`session`] is what each shell
//! awaits before it renders.

pub mod admin;
pub mod mobile_nav;
pub mod nav;
pub mod prefs;
pub mod session;
pub mod sidebar;
pub mod topbar;

pub use admin::{check_admin_access, AdminAccess, AdminDenied, AdminHomePage, CheckAdminAccess};
pub use mobile_nav::MobileNav;
pub use nav::{
    active_route, items_for, NavGroup, NavItem, ShellKind, ADMIN_HOME, ADMIN_LEAVE_ROUTE,
    ADMIN_NAV, ADMIN_ROLES_ROUTE, ADMIN_SETTINGS_ROUTE, ADMIN_SHIFTS_ROUTE, ADMIN_USERS_ROUTE,
    COLLAB_NAV, HOME_ROUTE, LEGACY_LEGAJOS_ROUTE, PANEL_HOME,
};
pub use prefs::ShellPrefs;
pub use session::{admin_session, panel_session};
pub use sidebar::{RailToggle, Sidebar};
pub use topbar::{shell_route, TopBar};

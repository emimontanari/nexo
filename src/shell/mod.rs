//! Shells of the authenticated area: navigation data and the chrome that
//! renders it (the collaborator sidebar, F0-20, with collapsible groups and
//! a remembered rail mode, F0-21; in a drawer on mobile, F0-22) and the top
//! bar with the avatar menu (F0-23).

pub mod mobile_nav;
pub mod nav;
pub mod prefs;
pub mod sidebar;
pub mod topbar;

pub use mobile_nav::MobileNav;
pub use nav::{active_route, items_for, NavGroup, NavItem, COLLAB_NAV, HOME_ROUTE, PANEL_HOME};
pub use prefs::ShellPrefs;
pub use sidebar::{RailToggle, Sidebar};
pub use topbar::TopBar;

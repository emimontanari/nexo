//! Shells of the authenticated area: navigation data and the chrome that
//! renders it (the collaborator sidebar, F0-20).

pub mod nav;
pub mod sidebar;

pub use nav::{active_route, items_for, NavGroup, NavItem, COLLAB_NAV, HOME_ROUTE, PANEL_HOME};
pub use sidebar::Sidebar;

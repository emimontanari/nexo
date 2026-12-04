//! Navigation of the collaborator app (`/panel/*`) as data.
//!
//! Each entry carries its label, route, Lucide icon, sidebar group and the
//! roles that see it. The desktop sidebar (see [`super::Sidebar`]) and the
//! mobile navigation drawer (see [`super::MobileNav`]) render from
//! [`items_for`], and the current entry comes from [`active_route`], so a
//! new module only adds one [`NavItem`] here.

use crate::auth::Role;
use crate::ui::IconName;

/// Absolute path under the panel, built from one literal so every panel
/// route shares the same prefix: `panel_path!()` is the panel home,
/// `panel_path!("muro")` is `/panel/muro`.
macro_rules! panel_path {
    () => {
        "/panel"
    };
    ($child:literal) => {
        concat!(panel_path!(), "/", $child)
    };
}

/// URL of the panel home. It renders the Muro (user decision, S3), so the
/// Muro entry ([`HOME_ROUTE`]) is the current one there too.
pub const PANEL_HOME: &str = panel_path!();

/// Route of the entry the panel home stands for: the Muro, a direct child
/// of [`PANEL_HOME`] (both come from [`panel_path!`]).
pub const HOME_ROUTE: &str = panel_path!("muro");

/// Section of the collaborator sidebar, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavGroup {
    /// Muro, Noticias, Reconocimientos, Celebraciones, Canjes.
    Comunicacion,
    /// Vacaciones, Aprobaciones, Asistencia, Turnos.
    MiTrabajo,
    /// Mi legajo, Organigrama, Legajos.
    Personas,
}

impl NavGroup {
    /// Every group, in sidebar order.
    pub const ALL: [NavGroup; 3] = [
        NavGroup::Comunicacion,
        NavGroup::MiTrabajo,
        NavGroup::Personas,
    ];

    /// Section title shown above the group's entries.
    pub fn label(self) -> &'static str {
        match self {
            NavGroup::Comunicacion => "Comunicación",
            NavGroup::MiTrabajo => "Mi trabajo",
            NavGroup::Personas => "Personas",
        }
    }

    /// Stable id fragment (ASCII) for the group's title element.
    pub fn slug(self) -> &'static str {
        match self {
            NavGroup::Comunicacion => "comunicacion",
            NavGroup::MiTrabajo => "mi-trabajo",
            NavGroup::Personas => "personas",
        }
    }
}

/// One destination of the collaborator navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavItem {
    /// Visible label.
    pub label: &'static str,
    /// Absolute route under `/panel`.
    pub route: &'static str,
    /// Line icon drawn before the label.
    pub icon: IconName,
    /// Sidebar section.
    pub group: NavGroup,
    /// Roles that see the entry.
    pub roles: &'static [Role],
}

impl NavItem {
    /// Whether `role` sees this entry.
    pub fn visible_to(&self, role: Role) -> bool {
        self.roles.contains(&role)
    }
}

const EVERYONE: &[Role] = &[Role::Admin, Role::Leader, Role::Employee];
const LEADERS: &[Role] = &[Role::Admin, Role::Leader];
const ADMINS: &[Role] = &[Role::Admin];

/// The collaborator navigation, in display order (grouped by [`NavGroup`]).
/// Lists only modules that are built; role visibility matches the flat list
/// it replaced (Legajos: admin; Aprobaciones: leader and admin).
pub const COLLAB_NAV: &[NavItem] = &[
    NavItem {
        label: "Muro",
        route: HOME_ROUTE,
        icon: IconName::House,
        group: NavGroup::Comunicacion,
        roles: EVERYONE,
    },
    NavItem {
        label: "Noticias",
        route: "/panel/noticias",
        icon: IconName::Newspaper,
        group: NavGroup::Comunicacion,
        roles: EVERYONE,
    },
    NavItem {
        label: "Reconocimientos",
        route: "/panel/reconocimientos",
        icon: IconName::Award,
        group: NavGroup::Comunicacion,
        roles: EVERYONE,
    },
    NavItem {
        label: "Celebraciones",
        route: "/panel/celebraciones",
        icon: IconName::CalendarDays,
        group: NavGroup::Comunicacion,
        roles: EVERYONE,
    },
    NavItem {
        label: "Canjes",
        route: "/panel/canjes",
        icon: IconName::Gift,
        group: NavGroup::Comunicacion,
        roles: EVERYONE,
    },
    NavItem {
        label: "Vacaciones",
        route: "/panel/vacaciones",
        icon: IconName::Calendar,
        group: NavGroup::MiTrabajo,
        roles: EVERYONE,
    },
    NavItem {
        label: "Aprobaciones",
        route: "/panel/aprobaciones",
        icon: IconName::Check,
        group: NavGroup::MiTrabajo,
        roles: LEADERS,
    },
    NavItem {
        label: "Asistencia",
        route: "/panel/asistencia",
        icon: IconName::Clock,
        group: NavGroup::MiTrabajo,
        roles: EVERYONE,
    },
    NavItem {
        label: "Turnos",
        route: "/panel/turnos",
        icon: IconName::CalendarClock,
        group: NavGroup::MiTrabajo,
        roles: EVERYONE,
    },
    NavItem {
        label: "Mi legajo",
        route: "/panel/legajo",
        icon: IconName::User,
        group: NavGroup::Personas,
        roles: EVERYONE,
    },
    NavItem {
        label: "Organigrama",
        route: "/panel/organigrama",
        icon: IconName::Network,
        group: NavGroup::Personas,
        roles: EVERYONE,
    },
    NavItem {
        label: "Legajos",
        route: "/panel/colaboradores",
        icon: IconName::Users,
        group: NavGroup::Personas,
        roles: ADMINS,
    },
];

/// The entries `role` sees, in display order.
pub fn items_for(role: Role) -> Vec<NavItem> {
    COLLAB_NAV
        .iter()
        .filter(|item| item.visible_to(role))
        .copied()
        .collect()
}

/// Route of the entry that `path` (a URL pathname) belongs to, among
/// `items`: [`PANEL_HOME`] matches the home entry exactly; any other entry
/// matches its own route or a sub-path of it (`/panel/x` and `/panel/x/…`,
/// not `/panel/xy`). A trailing slash is ignored.
pub fn active_route<'a>(
    items: impl IntoIterator<Item = &'a NavItem>,
    path: &str,
) -> Option<&'static str> {
    let path = match path.strip_suffix('/') {
        Some(trimmed) if !trimmed.is_empty() => trimmed,
        _ => path,
    };
    let mut items = items.into_iter();
    if path == PANEL_HOME {
        return items
            .find(|item| item.route == HOME_ROUTE)
            .map(|item| item.route);
    }
    items
        .find(|item| {
            path.strip_prefix(item.route)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
        .map(|item| item.route)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes(role: Role) -> Vec<&'static str> {
        items_for(role).iter().map(|item| item.route).collect()
    }

    #[test]
    fn muro_is_the_first_entry_for_every_role() {
        for role in [Role::Admin, Role::Leader, Role::Employee] {
            assert_eq!(routes(role).first(), Some(&HOME_ROUTE), "{role:?}");
        }
    }

    #[test]
    fn home_route_is_a_direct_child_of_the_panel_home() {
        let child = HOME_ROUTE
            .strip_prefix(PANEL_HOME)
            .and_then(|rest| rest.strip_prefix('/'));
        assert_eq!(child, Some("muro"));
        let home_entries = COLLAB_NAV
            .iter()
            .filter(|item| item.route == HOME_ROUTE)
            .count();
        assert_eq!(home_entries, 1, "the home stands for exactly one entry");
    }

    #[test]
    fn role_only_entries_follow_the_role() {
        let employee = routes(Role::Employee);
        let leader = routes(Role::Leader);
        let admin = routes(Role::Admin);
        // Sizes derived from the data: entries for everyone, plus the
        // leader-and-admin ones, plus the admin-only ones.
        let with_roles =
            |roles: &[Role]| COLLAB_NAV.iter().filter(|item| item.roles == roles).count();
        let (everyone, leaders, admins) = (
            with_roles(EVERYONE),
            with_roles(LEADERS),
            with_roles(ADMINS),
        );
        assert_eq!(
            everyone + leaders + admins,
            COLLAB_NAV.len(),
            "no other role set"
        );
        assert!(leaders > 0 && admins > 0, "role-only entries exist");
        assert_eq!(employee.len(), everyone);
        assert!(!employee.contains(&"/panel/aprobaciones"));
        assert!(!employee.contains(&"/panel/colaboradores"));
        assert_eq!(leader.len(), everyone + leaders);
        assert!(leader.contains(&"/panel/aprobaciones"));
        assert!(!leader.contains(&"/panel/colaboradores"));
        assert_eq!(admin.len(), COLLAB_NAV.len());
        assert!(admin.contains(&"/panel/aprobaciones"));
        assert!(admin.contains(&"/panel/colaboradores"));
    }

    #[test]
    fn entries_are_unique_grouped_and_under_the_panel() {
        let mut seen = Vec::new();
        let mut last_group = 0;
        for item in COLLAB_NAV {
            assert!(item.route.starts_with("/panel/"), "{item:?}");
            assert!(!seen.contains(&item.route), "duplicate {}", item.route);
            seen.push(item.route);
            let group = NavGroup::ALL
                .iter()
                .position(|group| *group == item.group)
                .unwrap();
            assert!(group >= last_group, "{} breaks the group order", item.label);
            last_group = group;
            assert!(
                !item.roles.is_empty(),
                "{} is visible to nobody",
                item.label
            );
        }
    }

    #[test]
    fn panel_home_activates_the_muro_only_exactly() {
        assert_eq!(active_route(COLLAB_NAV, "/panel"), Some(HOME_ROUTE));
        assert_eq!(active_route(COLLAB_NAV, "/panel/"), Some(HOME_ROUTE));
        assert_eq!(active_route(COLLAB_NAV, "/panel/no-existe"), None);
        assert_eq!(active_route(COLLAB_NAV, "/"), None);
        assert_eq!(active_route(COLLAB_NAV, "/acceso"), None);
    }

    #[test]
    fn children_match_by_segment_prefix() {
        assert_eq!(
            active_route(COLLAB_NAV, "/panel/noticias"),
            Some("/panel/noticias")
        );
        assert_eq!(
            active_route(COLLAB_NAV, "/panel/vacaciones/"),
            Some("/panel/vacaciones")
        );
        assert_eq!(
            active_route(COLLAB_NAV, "/panel/vacaciones/123/editar"),
            Some("/panel/vacaciones")
        );
        assert_eq!(active_route(COLLAB_NAV, "/panel/muro"), Some(HOME_ROUTE));
        assert_eq!(active_route(COLLAB_NAV, "/panel/murox"), None);
    }

    #[test]
    fn hidden_entries_are_never_active() {
        let employee = items_for(Role::Employee);
        assert_eq!(active_route(&employee, "/panel/colaboradores"), None);
        assert_eq!(active_route(&employee, "/panel/aprobaciones"), None);
        let admin = items_for(Role::Admin);
        assert_eq!(
            active_route(&admin, "/panel/colaboradores"),
            Some("/panel/colaboradores")
        );
    }
}

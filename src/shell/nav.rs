//! Navigation of both shells as data: the collaborator app (`/panel/*`,
//! [`COLLAB_NAV`]) and the admin console (`/admin/*`, [`ADMIN_NAV`], F0-24).
//!
//! Each entry carries its label, route, Lucide icon, sidebar group and the
//! roles that see it. The desktop sidebar (see [`super::Sidebar`]) and the
//! mobile navigation drawer (see [`super::MobileNav`]) render from
//! [`ShellKind::items_for`], and the current entry comes from
//! [`active_route`], so a new module only adds one [`NavItem`] here.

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

/// Absolute path under the admin console, like [`panel_path!`]:
/// `admin_path!()` is the console home, `admin_path!("usuarios")` is
/// `/admin/usuarios`.
macro_rules! admin_path {
    () => {
        "/admin"
    };
    ($child:literal) => {
        concat!(admin_path!(), "/", $child)
    };
}

/// URL of the panel home. It renders the Muro (user decision, S3), so the
/// Muro entry ([`HOME_ROUTE`]) is the current one there too.
pub const PANEL_HOME: &str = panel_path!();

/// Route of the entry the panel home stands for: the Muro, a direct child
/// of [`PANEL_HOME`] (both come from [`panel_path!`]).
pub const HOME_ROUTE: &str = panel_path!("muro");

/// URL of the admin console home (a landing with one card per section).
pub const ADMIN_HOME: &str = admin_path!();

/// Usuarios: the Legajos page, in the admin console since F0-24.
pub const ADMIN_USERS_ROUTE: &str = admin_path!("usuarios");

/// Roles y permisos: the three system roles, their permissions and members
/// (S8 of `odd/tasks/usuarios-roles-ajustes.md`, issue #107).
pub const ADMIN_ROLES_ROUTE: &str = admin_path!("roles");

/// Vacaciones y permisos: the leave-type catalog (issue #51).
pub const ADMIN_LEAVE_ROUTE: &str = admin_path!("vacaciones");

/// Turnos: the shift-template catalog (issue #65).
pub const ADMIN_SHIFTS_ROUTE: &str = admin_path!("turnos");

/// Ajustes: the organization's general settings (S4 and S6 of
/// `odd/tasks/usuarios-roles-ajustes.md`).
pub const ADMIN_SETTINGS_ROUTE: &str = admin_path!("ajustes");

/// Where Legajos lived in the collaborator app before F0-24; it now sends
/// admins to [`ADMIN_USERS_ROUTE`] so old links and bookmarks keep working.
pub const LEGACY_LEGAJOS_ROUTE: &str = panel_path!("colaboradores");

/// Section of a sidebar, in display order. A shell shows only the groups
/// its entries use (the admin console: [`NavGroup::Personas`],
/// [`NavGroup::Tiempo`] and [`NavGroup::Organizacion`]; the collaborator
/// app: the first three).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavGroup {
    /// Muro, Noticias, Reconocimientos, Celebraciones, Canjes.
    Comunicacion,
    /// Vacaciones, Aprobaciones, Asistencia, Turnos, Control horario.
    MiTrabajo,
    /// Collaborator app: Mi legajo, Organigrama. Admin console: Usuarios,
    /// Roles y permisos.
    Personas,
    /// Admin console: Vacaciones y permisos, Turnos.
    Tiempo,
    /// Admin console: Ajustes.
    Organizacion,
}

impl NavGroup {
    /// Every group, in sidebar order.
    pub const ALL: [NavGroup; 5] = [
        NavGroup::Comunicacion,
        NavGroup::MiTrabajo,
        NavGroup::Personas,
        NavGroup::Tiempo,
        NavGroup::Organizacion,
    ];

    /// Section title shown above the group's entries.
    pub fn label(self) -> &'static str {
        match self {
            NavGroup::Comunicacion => "Comunicación",
            NavGroup::MiTrabajo => "Mi trabajo",
            NavGroup::Personas => "Personas",
            NavGroup::Tiempo => "Tiempo",
            NavGroup::Organizacion => "Organización",
        }
    }

    /// Stable id fragment (ASCII) for the group's title element.
    pub fn slug(self) -> &'static str {
        match self {
            NavGroup::Comunicacion => "comunicacion",
            NavGroup::MiTrabajo => "mi-trabajo",
            NavGroup::Personas => "personas",
            NavGroup::Tiempo => "tiempo",
            NavGroup::Organizacion => "organizacion",
        }
    }
}

/// One destination of a shell's navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavItem {
    /// Visible label.
    pub label: &'static str,
    /// Absolute route under the shell (`/panel` or `/admin`).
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
/// it replaced (Aprobaciones: leader and admin), except Legajos, which moved
/// to the admin console ([`ADMIN_NAV`], F0-24): admins reach it through the
/// shell switcher of the top bar.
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
        label: "Control horario",
        route: "/panel/control-horario",
        icon: IconName::CalendarCheck,
        group: NavGroup::MiTrabajo,
        roles: LEADERS,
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
];

/// The admin console navigation (README §3.3: Personas, Tiempo,
/// Comunicación, Cultura, Organización), in display order. Lists only the
/// sections that have a page today: Personas → Usuarios (the Legajos
/// page) and Roles y permisos, Tiempo → Vacaciones y permisos (the leave-type catalog) and
/// Turnos (the shift-template catalog, issue #65), and Organización →
/// Ajustes (the general settings).
pub const ADMIN_NAV: &[NavItem] = &[
    NavItem {
        label: "Usuarios",
        route: ADMIN_USERS_ROUTE,
        icon: IconName::Users,
        group: NavGroup::Personas,
        roles: ADMINS,
    },
    NavItem {
        label: "Roles y permisos",
        route: ADMIN_ROLES_ROUTE,
        icon: IconName::ShieldCheck,
        group: NavGroup::Personas,
        roles: ADMINS,
    },
    NavItem {
        label: "Vacaciones y permisos",
        route: ADMIN_LEAVE_ROUTE,
        icon: IconName::Calendar,
        group: NavGroup::Tiempo,
        roles: ADMINS,
    },
    NavItem {
        label: "Turnos",
        route: ADMIN_SHIFTS_ROUTE,
        icon: IconName::CalendarClock,
        group: NavGroup::Tiempo,
        roles: ADMINS,
    },
    NavItem {
        label: "Ajustes",
        route: ADMIN_SETTINGS_ROUTE,
        icon: IconName::Settings,
        group: NavGroup::Organizacion,
        roles: ADMINS,
    },
];

/// Which shell a piece of chrome belongs to: the collaborator app or the
/// admin console. Decides the navigation, the sidebar tone and the switcher
/// of the top bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShellKind {
    /// The collaborator app (`/panel/*`): light sidebar.
    #[default]
    Collab,
    /// The admin console (`/admin/*`, admins only): dark sidebar.
    Admin,
}

impl ShellKind {
    /// The navigation of this shell, in display order.
    pub fn nav(self) -> &'static [NavItem] {
        match self {
            ShellKind::Collab => COLLAB_NAV,
            ShellKind::Admin => ADMIN_NAV,
        }
    }

    /// The entries of this shell `role` sees, in display order.
    pub fn items_for(self, role: Role) -> Vec<NavItem> {
        self.nav()
            .iter()
            .filter(|item| item.visible_to(role))
            .copied()
            .collect()
    }

    /// Link of the top bar to the other shell, for `role`: `(href, label,
    /// icon)`. Only admins have two shells, so only they get one.
    pub fn switcher(self, role: Role) -> Option<(&'static str, &'static str, IconName)> {
        (role == Role::Admin).then_some(match self {
            ShellKind::Collab => (ADMIN_HOME, "Consola admin", IconName::Shield),
            ShellKind::Admin => (PANEL_HOME, "Ir a la app", IconName::ArrowLeft),
        })
    }
}

/// The collaborator entries `role` sees, in display order.
pub fn items_for(role: Role) -> Vec<NavItem> {
    ShellKind::Collab.items_for(role)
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
        // leader-and-admin ones. Since F0-24 the collaborator app has no
        // admin-only entry: Legajos moved to the admin console.
        let with_roles =
            |roles: &[Role]| COLLAB_NAV.iter().filter(|item| item.roles == roles).count();
        let (everyone, leaders, admins) = (
            with_roles(EVERYONE),
            with_roles(LEADERS),
            with_roles(ADMINS),
        );
        assert_eq!(everyone + leaders, COLLAB_NAV.len(), "no other role set");
        assert!(leaders > 0, "leader-only entries exist");
        assert_eq!(admins, 0, "admin-only entries live in the console");
        assert_eq!(employee.len(), everyone);
        assert!(!employee.contains(&"/panel/aprobaciones"));
        assert_eq!(leader.len(), everyone + leaders);
        assert!(leader.contains(&"/panel/aprobaciones"));
        assert_eq!(admin.len(), COLLAB_NAV.len());
        assert!(admin.contains(&"/panel/aprobaciones"));
        for routes in [&employee, &leader, &admin] {
            assert!(!routes.contains(&LEGACY_LEGAJOS_ROUTE), "{routes:?}");
        }
    }

    #[test]
    fn control_horario_is_for_rrhh_and_leaders_next_to_turnos() {
        for (role, sees) in [
            (Role::Admin, true),
            (Role::Leader, true),
            (Role::Employee, false),
        ] {
            assert_eq!(
                routes(role).contains(&"/panel/control-horario"),
                sees,
                "{role:?}"
            );
        }
        let at = |route: &str| COLLAB_NAV.iter().position(|item| item.route == route);
        let item = at("/panel/control-horario")
            .map(|index| COLLAB_NAV[index])
            .expect("the entry");
        assert_eq!(
            (item.label, item.group, item.icon),
            (
                "Control horario",
                NavGroup::MiTrabajo,
                IconName::CalendarCheck
            )
        );
        assert_eq!(
            at("/panel/control-horario"),
            at("/panel/turnos").map(|index| index + 1)
        );
    }

    #[test]
    fn admin_console_lists_only_built_sections_for_admins_only() {
        assert_eq!(
            ShellKind::Admin
                .items_for(Role::Admin)
                .iter()
                .map(|item| (item.label, item.route, item.group))
                .collect::<Vec<_>>(),
            [
                ("Usuarios", ADMIN_USERS_ROUTE, NavGroup::Personas),
                ("Roles y permisos", ADMIN_ROLES_ROUTE, NavGroup::Personas),
                ("Vacaciones y permisos", ADMIN_LEAVE_ROUTE, NavGroup::Tiempo),
                ("Turnos", ADMIN_SHIFTS_ROUTE, NavGroup::Tiempo),
                ("Ajustes", ADMIN_SETTINGS_ROUTE, NavGroup::Organizacion),
            ]
        );
        assert!(ShellKind::Admin.items_for(Role::Leader).is_empty());
        assert!(ShellKind::Admin.items_for(Role::Employee).is_empty());
        for item in ADMIN_NAV {
            assert!(item.route.starts_with("/admin/"), "{item:?}");
            assert_eq!(item.roles, ADMINS, "{item:?}");
        }
        assert_eq!(ADMIN_USERS_ROUTE, "/admin/usuarios");
        assert_eq!(ADMIN_ROLES_ROUTE, "/admin/roles");
        assert_eq!(ADMIN_LEAVE_ROUTE, "/admin/vacaciones");
        assert_eq!(ADMIN_SHIFTS_ROUTE, "/admin/turnos");
        assert_eq!(ADMIN_SETTINGS_ROUTE, "/admin/ajustes");
        assert_eq!(NavGroup::Organizacion.label(), "Organización");
        let settings = ADMIN_NAV
            .iter()
            .find(|item| item.route == ADMIN_SETTINGS_ROUTE)
            .expect("the entry");
        assert_eq!(settings.icon, IconName::Settings);
        let roles = ADMIN_NAV
            .iter()
            .find(|item| item.route == ADMIN_ROLES_ROUTE)
            .expect("the entry");
        assert_eq!(roles.icon, IconName::ShieldCheck);
        assert_eq!(LEGACY_LEGAJOS_ROUTE, "/panel/colaboradores");
    }

    #[test]
    fn switcher_goes_to_the_other_shell_for_admins_only() {
        assert_eq!(
            ShellKind::Collab
                .switcher(Role::Admin)
                .map(|(href, ..)| href),
            Some(ADMIN_HOME)
        );
        assert_eq!(
            ShellKind::Admin
                .switcher(Role::Admin)
                .map(|(href, ..)| href),
            Some(PANEL_HOME)
        );
        for role in [Role::Leader, Role::Employee] {
            for kind in [ShellKind::Collab, ShellKind::Admin] {
                assert_eq!(kind.switcher(role), None, "{kind:?} {role:?}");
            }
        }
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
        assert_eq!(active_route(&employee, "/panel/aprobaciones"), None);
        let leader = items_for(Role::Leader);
        assert_eq!(
            active_route(&leader, "/panel/aprobaciones"),
            Some("/panel/aprobaciones")
        );
        // Legajos left the panel: nothing there is current at its old URL.
        let admin = items_for(Role::Admin);
        assert_eq!(active_route(&admin, LEGACY_LEGAJOS_ROUTE), None);
    }

    #[test]
    fn admin_entries_match_their_own_routes_only() {
        let admin = ShellKind::Admin.items_for(Role::Admin);
        assert_eq!(
            active_route(&admin, "/admin/usuarios"),
            Some(ADMIN_USERS_ROUTE)
        );
        assert_eq!(
            active_route(&admin, "/admin/usuarios/123"),
            Some(ADMIN_USERS_ROUTE)
        );
        assert_eq!(
            active_route(&admin, "/admin/vacaciones"),
            Some(ADMIN_LEAVE_ROUTE)
        );
        assert_eq!(
            active_route(&admin, "/admin/turnos"),
            Some(ADMIN_SHIFTS_ROUTE)
        );
        assert_eq!(
            active_route(&admin, "/admin/turnos/123"),
            Some(ADMIN_SHIFTS_ROUTE)
        );
        assert_eq!(
            active_route(&admin, "/admin/ajustes"),
            Some(ADMIN_SETTINGS_ROUTE)
        );
        assert_eq!(
            active_route(&admin, "/admin/roles"),
            Some(ADMIN_ROLES_ROUTE)
        );
        assert_eq!(active_route(&admin, ADMIN_HOME), None);
        assert_eq!(active_route(&admin, "/admin/usuariosx"), None);
        assert_eq!(active_route(&admin, PANEL_HOME), None);
    }
}

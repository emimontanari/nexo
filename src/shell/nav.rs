//! Navigation of both shells as data: the collaborator app (`/panel/*`,
//! [`COLLAB_NAV`]) and the admin console (`/admin/*`, [`ADMIN_NAV`], F0-24).
//!
//! Each entry carries its label, route, Lucide icon, sidebar group and who
//! sees it: whoever holds one of its page's permissions (the resolver's
//! answer the shell brought, [`Held`]; T9 of
//! `odd/tasks/usuarios-roles-ajustes.md` moved every entry to them). The desktop sidebar (see [`super::Sidebar`]) and the
//! mobile navigation drawer (see [`super::MobileNav`]) render from
//! [`ShellKind::items_for`], and the current entry comes from
//! [`active_route`], so a new module only adds one [`NavItem`] here.

use crate::auth::Role;
use crate::permissions::{Held, Permission};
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

/// Control horario: the team's table (`control_horario.ver_equipo`). Whoever
/// only decides its corrections (`control_horario.decidir_correcciones`)
/// reaches the section at its "Aprobaciones" tab instead
/// ([`NavItem::landing`]).
pub const TIME_CONTROL_ROUTE: &str = panel_path!("control-horario");

/// Personas › Directorio: the people of the company (T2 of
/// `odd/tasks/personas.md`).
pub const DIRECTORY_ROUTE: &str = panel_path!("personas");

/// Personas › Organigrama.
pub const ORG_CHART_ROUTE: &str = panel_path!("organigrama");

/// Personas › Mi legajo: one's own legajo, read-only.
pub const OWN_LEGAJO_ROUTE: &str = panel_path!("legajo");

/// URL of the admin console home (a landing with one card per section).
pub const ADMIN_HOME: &str = admin_path!();

/// Usuarios: the Legajos page, in the admin console since F0-24.
pub const ADMIN_USERS_ROUTE: &str = admin_path!("usuarios");

/// Roles y permisos: the three system roles, their permissions and members
/// (S8 of `odd/tasks/usuarios-roles-ajustes.md`, issue #107).
pub const ADMIN_ROLES_ROUTE: &str = admin_path!("roles");

/// Segmentación: the axes the company groups its people by, their values
/// and who has each (T4 of `odd/tasks/segmentacion.md`, issue #101).
pub const ADMIN_SEGMENTATION_ROUTE: &str = admin_path!("segmentacion");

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
    /// Collaborator app: Directorio, Organigrama, Mi legajo. Admin console:
    /// Usuarios, Roles y permisos, Segmentación.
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
    /// Stored roles that see the entry whatever they hold. No entry uses it
    /// since T9 (every one follows its permissions); it stays because the
    /// shells' callers pass the stored role along.
    pub roles: &'static [Role],
    /// The permissions of its page: whoever holds any of them sees the
    /// entry (the page offers what each one allows).
    pub permissions: &'static [Permission],
}

impl NavItem {
    /// Whether a user stored as `role` who holds `held` sees this entry.
    pub fn visible_to(&self, role: Role, held: &Held) -> bool {
        self.roles.contains(&role) || self.permissions.iter().any(|p| held.has(*p))
    }

    /// This entry as a holder of `held` who sees it reaches it: Control
    /// horario opens its "Aprobaciones" tab for whoever does not see the
    /// team's table (they only decide the corrections; the table would
    /// refuse them). Every other entry is unchanged.
    pub fn landing(self, held: &Held) -> NavItem {
        if self.route == TIME_CONTROL_ROUTE && !held.has(Permission::TimeControlTeam) {
            NavItem {
                route: crate::control_horario::approvals::APPROVALS_HREF,
                ..self
            }
        } else {
            self
        }
    }
}

/// An entry only its permission shows.
const NOBODY: &[Role] = &[];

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
        roles: NOBODY,
        permissions: &[Permission::WallView],
    },
    NavItem {
        label: "Noticias",
        route: "/panel/noticias",
        icon: IconName::Newspaper,
        group: NavGroup::Comunicacion,
        roles: NOBODY,
        permissions: &[Permission::NewsView],
    },
    NavItem {
        label: "Reconocimientos",
        route: "/panel/reconocimientos",
        icon: IconName::Award,
        group: NavGroup::Comunicacion,
        roles: NOBODY,
        permissions: &[Permission::RecognitionsView],
    },
    NavItem {
        label: "Celebraciones",
        route: "/panel/celebraciones",
        icon: IconName::CalendarDays,
        group: NavGroup::Comunicacion,
        roles: NOBODY,
        permissions: &[Permission::Celebrations],
    },
    NavItem {
        label: "Canjes",
        route: "/panel/canjes",
        icon: IconName::Gift,
        group: NavGroup::Comunicacion,
        roles: NOBODY,
        permissions: &[Permission::Redeem, Permission::RedemptionsDecide],
    },
    NavItem {
        label: "Vacaciones",
        route: "/panel/vacaciones",
        icon: IconName::Calendar,
        group: NavGroup::MiTrabajo,
        roles: NOBODY,
        permissions: &[Permission::LeaveRequestOwn, Permission::LeaveArea],
    },
    NavItem {
        label: "Aprobaciones",
        route: "/panel/aprobaciones",
        icon: IconName::Check,
        group: NavGroup::MiTrabajo,
        roles: NOBODY,
        permissions: &[Permission::LeaveTeam, Permission::LeaveDecide],
    },
    NavItem {
        label: "Asistencia",
        route: "/panel/asistencia",
        icon: IconName::Clock,
        group: NavGroup::MiTrabajo,
        roles: NOBODY,
        permissions: &[
            Permission::Clock,
            Permission::ClockHistory,
            Permission::TimeControlAsk,
        ],
    },
    NavItem {
        label: "Turnos",
        route: "/panel/turnos",
        icon: IconName::CalendarClock,
        group: NavGroup::MiTrabajo,
        roles: NOBODY,
        permissions: &[Permission::ScheduleOwn, Permission::ScheduleTeam],
    },
    NavItem {
        label: "Control horario",
        route: TIME_CONTROL_ROUTE,
        icon: IconName::CalendarCheck,
        group: NavGroup::MiTrabajo,
        roles: NOBODY,
        permissions: &[Permission::TimeControlTeam, Permission::TimeControlDecide],
    },
    NavItem {
        label: "Directorio",
        route: DIRECTORY_ROUTE,
        icon: IconName::Users,
        group: NavGroup::Personas,
        roles: NOBODY,
        permissions: &[Permission::Directory],
    },
    NavItem {
        label: "Organigrama",
        route: ORG_CHART_ROUTE,
        icon: IconName::Network,
        group: NavGroup::Personas,
        roles: NOBODY,
        permissions: &[Permission::OrgChart],
    },
    NavItem {
        label: "Mi legajo",
        route: OWN_LEGAJO_ROUTE,
        icon: IconName::User,
        group: NavGroup::Personas,
        roles: NOBODY,
        permissions: &[Permission::OwnProfile],
    },
];

/// The admin console navigation (README §3.3: Personas, Tiempo,
/// Comunicación, Cultura, Organización), in display order. Lists only the
/// sections that have a page today: Personas → Usuarios (the Legajos
/// page), Roles y permisos and Segmentación, Tiempo → Vacaciones y permisos (the leave-type catalog) and
/// Turnos (the shift-template catalog, issue #65), and Organización →
/// Ajustes (the general settings).
pub const ADMIN_NAV: &[NavItem] = &[
    NavItem {
        label: "Usuarios",
        route: ADMIN_USERS_ROUTE,
        icon: IconName::Users,
        group: NavGroup::Personas,
        roles: NOBODY,
        permissions: &[Permission::Console],
    },
    NavItem {
        label: "Roles y permisos",
        route: ADMIN_ROLES_ROUTE,
        icon: IconName::ShieldCheck,
        group: NavGroup::Personas,
        roles: NOBODY,
        permissions: &[Permission::Console],
    },
    NavItem {
        label: "Segmentación",
        route: ADMIN_SEGMENTATION_ROUTE,
        icon: IconName::Network,
        group: NavGroup::Personas,
        roles: NOBODY,
        permissions: &[Permission::Segmentation],
    },
    NavItem {
        label: "Vacaciones y permisos",
        route: ADMIN_LEAVE_ROUTE,
        icon: IconName::Calendar,
        group: NavGroup::Tiempo,
        roles: NOBODY,
        permissions: &[Permission::Console],
    },
    NavItem {
        label: "Turnos",
        route: ADMIN_SHIFTS_ROUTE,
        icon: IconName::CalendarClock,
        group: NavGroup::Tiempo,
        roles: NOBODY,
        permissions: &[Permission::Console],
    },
    NavItem {
        label: "Ajustes",
        route: ADMIN_SETTINGS_ROUTE,
        icon: IconName::Settings,
        group: NavGroup::Organizacion,
        roles: NOBODY,
        permissions: &[Permission::Console],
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

    /// The entries of this shell a user stored as `role` who holds `held`
    /// sees, in display order, each where it takes them
    /// ([`NavItem::landing`]).
    pub fn items_for(self, role: Role, held: &Held) -> Vec<NavItem> {
        self.nav()
            .iter()
            .filter(|item| item.visible_to(role, held))
            .map(|item| item.landing(held))
            .collect()
    }

    /// Link of the top bar to the other shell, for whoever holds `held`:
    /// `(href, label, icon)`. Only who enters the console
    /// (`consola.ingresar`) has two shells, so only they get one.
    pub fn switcher(self, held: &Held) -> Option<(&'static str, &'static str, IconName)> {
        held.has(Permission::Console).then_some(match self {
            ShellKind::Collab => (ADMIN_HOME, "Consola admin", IconName::Shield),
            ShellKind::Admin => (PANEL_HOME, "Ir a la app", IconName::ArrowLeft),
        })
    }
}

/// The collaborator entries a user stored as `role` who holds `held` sees,
/// in display order.
pub fn items_for(role: Role, held: &Held) -> Vec<NavItem> {
    ShellKind::Collab.items_for(role, held)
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

    /// What a user stored as `role` holds with the default grants (a
    /// stored leader with reports).
    fn held(role: Role) -> Held {
        use crate::permissions::SystemRole;
        Held::of(Permission::all().filter(|p| match role {
            Role::Admin => true,
            Role::Leader => {
                p.default_for(SystemRole::Leader) || p.default_for(SystemRole::Collaborator)
            }
            Role::Employee => p.default_for(SystemRole::Collaborator),
        }))
    }

    fn routes(role: Role) -> Vec<&'static str> {
        items_for(role, &held(role))
            .iter()
            .map(|item| item.route)
            .collect()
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
    fn entries_follow_their_pages_permissions_and_the_leaders_their_role() {
        let employee = routes(Role::Employee);
        let leader = routes(Role::Leader);
        let admin = routes(Role::Admin);
        // Every entry follows its page's permissions (T9): Aprobaciones and
        // Control horario Líder's, the rest Colaborador's by default; none
        // follows the stored role any more. Since F0-24 the collaborator app
        // has no entry of the console.
        assert!(COLLAB_NAV
            .iter()
            .all(|item| item.roles.is_empty() && !item.permissions.is_empty()));
        assert!(COLLAB_NAV
            .iter()
            .all(|item| !item.permissions.contains(&Permission::Console)));
        let leaders_only = ["/panel/aprobaciones", "/panel/control-horario"];
        assert_eq!(employee.len(), COLLAB_NAV.len() - leaders_only.len());
        for route in leaders_only {
            assert!(!employee.contains(&route), "{route}");
        }
        assert_eq!(leader.len(), COLLAB_NAV.len());
        assert!(leader.contains(&"/panel/aprobaciones"));
        assert_eq!(admin.len(), COLLAB_NAV.len());
        for routes in [&employee, &leader, &admin] {
            assert!(!routes.contains(&LEGACY_LEGAJOS_ROUTE), "{routes:?}");
        }
    }

    /// Revoking a permission hides the entries only it shows; the
    /// schedule stays for a leader (its team view), and an account without
    /// a legajo sees the general reads only (S18).
    #[test]
    fn a_revoked_permission_hides_its_entries() {
        let without = |role: Role, gone: &[Permission]| {
            let held =
                Held::of(Permission::all().filter(|p| held(role).has(*p) && !gone.contains(p)));
            items_for(role, &held)
                .iter()
                .map(|item| item.label)
                .collect::<Vec<_>>()
        };
        for (gone, label) in [
            (vec![Permission::WallView], "Muro"),
            (vec![Permission::NewsView], "Noticias"),
            (vec![Permission::RecognitionsView], "Reconocimientos"),
            (vec![Permission::Celebrations], "Celebraciones"),
            (vec![Permission::Redeem], "Canjes"),
            (
                vec![Permission::LeaveRequestOwn, Permission::LeaveArea],
                "Vacaciones",
            ),
            (
                vec![
                    Permission::Clock,
                    Permission::ClockHistory,
                    Permission::TimeControlAsk,
                ],
                "Asistencia",
            ),
            (vec![Permission::ScheduleOwn], "Turnos"),
            (vec![Permission::Directory], "Directorio"),
            (vec![Permission::OrgChart], "Organigrama"),
        ] {
            assert!(without(Role::Employee, &[]).contains(&label), "{label}");
            assert!(!without(Role::Employee, &gone).contains(&label), "{label}");
        }
        // One of the page's permissions is enough.
        assert!(without(Role::Employee, &[Permission::LeaveRequestOwn]).contains(&"Vacaciones"));
        assert!(without(Role::Employee, &[Permission::Clock]).contains(&"Asistencia"));
        // A leader keeps the schedule of the team, and loses the entry
        // only without both.
        assert!(without(Role::Leader, &[Permission::ScheduleOwn]).contains(&"Turnos"));
        assert!(without(Role::Leader, &[Permission::ScheduleTeam]).contains(&"Turnos"));
        assert!(!without(
            Role::Leader,
            &[Permission::ScheduleOwn, Permission::ScheduleTeam]
        )
        .contains(&"Turnos"));
        // Control horario: the team's table or the queue of its requests.
        let both = [Permission::TimeControlTeam, Permission::TimeControlDecide];
        assert!(without(Role::Leader, &both[..1]).contains(&"Control horario"));
        assert!(without(Role::Leader, &both[1..]).contains(&"Control horario"));
        assert!(!without(Role::Leader, &both).contains(&"Control horario"));
        // No legajo: only the general reads (and the page of one's legajo).
        let general = Held::of(Permission::all().filter(|p| {
            p.default_for(crate::permissions::SystemRole::Collaborator) && p.info().general
        }));
        let labels: Vec<&str> = items_for(Role::Employee, &general)
            .iter()
            .map(|item| item.label)
            .collect();
        assert_eq!(
            labels,
            [
                "Muro",
                "Noticias",
                "Reconocimientos",
                "Celebraciones",
                "Directorio",
                "Organigrama",
                "Mi legajo"
            ]
        );
    }

    /// Personas › Directorio, Organigrama, Mi legajo (L4 of
    /// `odd/tasks/personas.md`), each with its own permission; the
    /// directory stays the current entry on a person's page under it.
    #[test]
    fn personas_lists_the_directory_the_chart_and_ones_legajo() {
        let personas: Vec<(&str, &str)> = COLLAB_NAV
            .iter()
            .filter(|item| item.group == NavGroup::Personas)
            .map(|item| (item.label, item.route))
            .collect();
        assert_eq!(
            personas,
            [
                ("Directorio", "/panel/personas"),
                ("Organigrama", "/panel/organigrama"),
                ("Mi legajo", "/panel/legajo"),
            ]
        );
        let directory = COLLAB_NAV
            .iter()
            .find(|item| item.route == DIRECTORY_ROUTE)
            .unwrap();
        assert_eq!(directory.permissions, [Permission::Directory]);
        assert_eq!(directory.icon, IconName::Users);
        assert_eq!(
            active_route(COLLAB_NAV, "/panel/personas"),
            Some(DIRECTORY_ROUTE)
        );
        assert_eq!(
            active_route(
                COLLAB_NAV,
                "/panel/personas/0b0e5c4e-0000-4000-8000-000000000001"
            ),
            Some(DIRECTORY_ROUTE)
        );
        assert_eq!(active_route(COLLAB_NAV, "/panel/personasx"), None);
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
                .items_for(Role::Admin, &held(Role::Admin))
                .iter()
                .map(|item| (item.label, item.route, item.group))
                .collect::<Vec<_>>(),
            [
                ("Usuarios", ADMIN_USERS_ROUTE, NavGroup::Personas),
                ("Roles y permisos", ADMIN_ROLES_ROUTE, NavGroup::Personas),
                ("Segmentación", ADMIN_SEGMENTATION_ROUTE, NavGroup::Personas),
                ("Vacaciones y permisos", ADMIN_LEAVE_ROUTE, NavGroup::Tiempo),
                ("Turnos", ADMIN_SHIFTS_ROUTE, NavGroup::Tiempo),
                ("Ajustes", ADMIN_SETTINGS_ROUTE, NavGroup::Organizacion),
            ]
        );
        assert!(ShellKind::Admin
            .items_for(Role::Leader, &held(Role::Leader))
            .is_empty());
        assert!(ShellKind::Admin
            .items_for(Role::Employee, &held(Role::Employee))
            .is_empty());
        for item in ADMIN_NAV {
            assert!(item.route.starts_with("/admin/"), "{item:?}");
            let permission = if item.route == ADMIN_SEGMENTATION_ROUTE {
                Permission::Segmentation
            } else {
                Permission::Console
            };
            assert_eq!(
                (item.roles, item.permissions),
                (NOBODY, &[permission][..]),
                "{item:?}"
            );
        }
        assert_eq!(ADMIN_USERS_ROUTE, "/admin/usuarios");
        assert_eq!(ADMIN_ROLES_ROUTE, "/admin/roles");
        assert_eq!(ADMIN_SEGMENTATION_ROUTE, "/admin/segmentacion");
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
    fn segmentation_is_listed_only_with_its_permission() {
        let listed = |held: &Held| {
            ShellKind::Admin
                .items_for(Role::Admin, held)
                .iter()
                .any(|item| item.route == ADMIN_SEGMENTATION_ROUTE)
        };
        assert!(listed(&Held::of([
            Permission::Console,
            Permission::Segmentation
        ])));
        let without = Permission::all().filter(|p| *p != Permission::Segmentation);
        assert!(!listed(&Held::of(without)));
    }

    #[test]
    fn switcher_goes_to_the_other_shell_for_admins_only() {
        assert_eq!(
            ShellKind::Collab
                .switcher(&held(Role::Admin))
                .map(|(href, ..)| href),
            Some(ADMIN_HOME)
        );
        assert_eq!(
            ShellKind::Admin
                .switcher(&held(Role::Admin))
                .map(|(href, ..)| href),
            Some(PANEL_HOME)
        );
        for role in [Role::Leader, Role::Employee] {
            for kind in [ShellKind::Collab, ShellKind::Admin] {
                assert_eq!(kind.switcher(&held(role)), None, "{kind:?} {role:?}");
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
                !item.roles.is_empty() || !item.permissions.is_empty(),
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
        let employee = items_for(Role::Employee, &held(Role::Employee));
        assert_eq!(active_route(&employee, "/panel/aprobaciones"), None);
        let leader = items_for(Role::Leader, &held(Role::Leader));
        assert_eq!(
            active_route(&leader, "/panel/aprobaciones"),
            Some("/panel/aprobaciones")
        );
        // Legajos left the panel: nothing there is current at its old URL.
        let admin = items_for(Role::Admin, &held(Role::Admin));
        assert_eq!(active_route(&admin, LEGACY_LEGAJOS_ROUTE), None);
    }

    #[test]
    fn admin_entries_match_their_own_routes_only() {
        let admin = ShellKind::Admin.items_for(Role::Admin, &held(Role::Admin));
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

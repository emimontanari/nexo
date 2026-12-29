//! The screen of `/admin/roles` (S8, S9, S13 and S14 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T8, issue #107), after
//! `design/usuarios-roles-ajustes/07-roles-lista.html` and built with
//! [`crate::ui`]: the three system roles with their description, members,
//! how each is assigned and its last change; the row menu (Ver detalle,
//! Editar); and the detail drawer with its tabs Asignación and Permisos.
//! The editor ([`super::editor`]) replaces the whole page while the URL
//! opens it.
//!
//! The URL holds what is on screen ([`screen_in`]): `?ver=<rol>&tab=…` the
//! drawer, `?editar=<rol>&tab=…` the editor and `&elegir=<módulo>` its
//! permission picker, so a reload, Back and Forward and a shared link show
//! the same. Everything is read through the server functions of
//! [`super::roles`], RR.HH. only.

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;

use super::catalogue::{Module, Permission, SystemRole, CATALOGUE};
use super::editor::{Pending, RoleEditor};
use super::roles::{
    role_people, role_permissions, roles_overview, Person, RoleGrants, RoleSummary,
};
use crate::attendance::clock::refusal_text;
use crate::ui::drawer::give_focus_back;
use crate::ui::{
    use_active_tab, Avatar, AvatarSize, Button, ButtonVariant, Column, DataTable, Drawer,
    DrawerFooter, Icon, IconName, MenuItem, PageHeader, RowActions, Skeleton, SkeletonKind,
    StatusPill, StatusTone, Tab, Tabs,
};

/// The page.
pub const PAGE_HREF: &str = crate::shell::ADMIN_ROLES_ROUTE;
/// The page's subtitle.
pub const SUBTITLE: &str =
    "Definí qué puede hacer cada rol en Nexo. Los tres roles vienen con Nexo: no se crean ni se \
     eliminan.";
/// The line under the table: roles add up.
pub const CUMULATIVE: &str = "Una persona puede tener más de un rol: quien tiene equipo a cargo \
     es Colaborador y también Líder, y tiene la suma de los permisos.";

/// The URL key of the drawer.
const VIEW_KEY: &str = "ver";
/// The URL key of the editor.
const EDIT_KEY: &str = "editar";
/// The URL key of the editor's permission picker.
const PICK_KEY: &str = "elegir";
/// The tabs, in the URL (`tab=`).
pub const TAB_INFO: &str = "info";
pub const TAB_ASSIGNMENT: &str = "asignacion";
pub const TAB_PERMISSIONS: &str = "permisos";

/// A role in the URL.
pub const fn role_slug(role: SystemRole) -> &'static str {
    match role {
        SystemRole::Admin => "administrador",
        SystemRole::Leader => "lider",
        SystemRole::Collaborator => "colaborador",
    }
}

/// The role of a URL value.
pub fn role_of(slug: &str) -> Option<SystemRole> {
    SystemRole::ALL
        .into_iter()
        .find(|role| role_slug(*role) == slug.trim())
}

/// A module in the URL.
pub const fn module_slug(module: Module) -> &'static str {
    match module {
        Module::Usuarios => "usuarios",
        Module::Ajustes => "ajustes",
        Module::Vacaciones => "vacaciones",
        Module::Reloj => "reloj",
        Module::Turnos => "turnos",
        Module::ControlHorario => "control-horario",
        Module::Comunicacion => "comunicacion",
        Module::Reconocimientos => "reconocimientos",
        Module::Organigrama => "organigrama",
        Module::Consola => "consola",
    }
}

/// The icon of a module, as the shells draw its section.
pub const fn module_icon(module: Module) -> IconName {
    match module {
        Module::Usuarios => IconName::Users,
        Module::Ajustes => IconName::Settings,
        Module::Vacaciones => IconName::Calendar,
        Module::Reloj => IconName::Clock,
        Module::Turnos => IconName::CalendarClock,
        Module::ControlHorario => IconName::CalendarCheck,
        Module::Comunicacion => IconName::Megaphone,
        Module::Reconocimientos => IconName::Award,
        Module::Organigrama => IconName::Network,
        Module::Consola => IconName::Shield,
    }
}

/// The modules with at least one permission `role` may hold, in catalogue
/// order.
pub fn modules_of(role: SystemRole) -> Vec<Module> {
    let mut modules = Vec::new();
    for info in CATALOGUE {
        if info.permission.may_be_held_by(role) && !modules.contains(&info.module) {
            modules.push(info.module);
        }
    }
    modules
}

/// What the URL shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    List,
    /// The drawer of a role over the list.
    Detail(SystemRole),
    /// The editor of a role, instead of the list.
    Editor(SystemRole),
}

/// What `query` shows (the editor wins over the drawer).
pub fn screen_in(query: &ParamsMap) -> Screen {
    if let Some(role) = query.get_str(EDIT_KEY).and_then(role_of) {
        Screen::Editor(role)
    } else if let Some(role) = query.get_str(VIEW_KEY).and_then(role_of) {
        Screen::Detail(role)
    } else {
        Screen::List
    }
}

/// The module whose permissions the picker of `role` shows, if `query`
/// opens it (a module `role` holds nothing of never opens it).
pub fn picker_in(query: &ParamsMap, role: SystemRole) -> Option<Module> {
    let slug = query.get_str(PICK_KEY)?.trim();
    modules_of(role)
        .into_iter()
        .find(|module| module_slug(*module) == slug)
}

/// The drawer of `role` on `tab`.
pub fn detail_href(role: SystemRole, tab: &str) -> String {
    format!("{PAGE_HREF}?{VIEW_KEY}={}&tab={tab}", role_slug(role))
}

/// The editor of `role` on `tab`.
pub fn editor_href(role: SystemRole, tab: &str) -> String {
    format!("{PAGE_HREF}?{EDIT_KEY}={}&tab={tab}", role_slug(role))
}

/// The editor of `role` with its picker on `module`.
pub fn picker_href(role: SystemRole, module: Module) -> String {
    format!(
        "{}&{PICK_KEY}={}",
        editor_href(role, TAB_PERMISSIONS),
        module_slug(module)
    )
}

/// Where "Editar" of `role` opens the editor: Administrador's permissions
/// are fixed, so on who has it; the others on their permissions.
pub fn edit_href(role: SystemRole) -> String {
    let tab = if role.editable() {
        TAB_PERMISSIONS
    } else {
        TAB_ASSIGNMENT
    };
    editor_href(role, tab)
}

// ---------------------------------------------------------------------------
// Pieces the list, the drawer and the editor share
// ---------------------------------------------------------------------------

/// "1 persona", "9 personas".
pub fn people_count(count: u64) -> String {
    if count == 1 {
        "1 persona".to_owned()
    } else {
        format!("{count} personas")
    }
}

/// The "De sistema" tag next to a role's name.
pub fn system_tag() -> AnyView {
    view! { <StatusPill tone=StatusTone::Neutral>"De sistema"</StatusPill> }.into_any()
}

/// How `role` is assigned, as a pill.
pub fn assignment_pill(role: SystemRole) -> AnyView {
    if role.editable() {
        view! { <StatusPill tone=StatusTone::Info>"Automática"</StatusPill> }.into_any()
    } else {
        view! { <StatusPill tone=StatusTone::Neutral>"Manual"</StatusPill> }.into_any()
    }
}

/// The rule that gives `role`: its icon, its title and what it says.
pub fn criterion(role: SystemRole) -> (IconName, &'static str, &'static str) {
    match role {
        SystemRole::Admin => (
            IconName::Shield,
            "Asignación manual",
            "Lo das y lo sacás vos, desde Editar rol.",
        ),
        SystemRole::Leader => (
            IconName::Network,
            "Personas con al menos un reporte directo",
            "Se actualiza solo: quien pasa a tener a alguien a cargo recibe el rol, y quien deja \
             de tenerlo lo pierde.",
        ),
        SystemRole::Collaborator => (
            IconName::Users,
            "Todas las personas activas con cuenta",
            "Se actualiza solo: cada persona con un legajo activo y una cuenta para ingresar \
             tiene el rol.",
        ),
    }
}

/// The round icon of a rule.
pub fn rule_icon(icon: IconName) -> AnyView {
    view! {
        <span aria-hidden="true" class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line-strong bg-surface text-ink">
            <Icon name=icon/>
        </span>
    }
    .into_any()
}

/// One person of a role: avatar, name (with "Vos"), puesto and área, and
/// how many people they lead when `reports` is asked.
pub fn person_row(person: &Person, reports: bool, end: Option<AnyView>) -> AnyView {
    let you = person
        .you
        .then(|| view! { <StatusPill tone=StatusTone::Neutral>"Vos"</StatusPill> });
    let detail = (!person.detail.is_empty()).then(|| {
        view! { <small class="block truncate text-sm text-ink-muted">{person.detail.clone()}</small> }
    });
    let led = (reports && person.reports > 0).then(|| {
        view! { <span class="shrink-0 text-sm tabular-nums text-ink-muted">{format!("{} a cargo", person.reports)}</span> }
    });
    view! {
        <li class="flex items-center gap-3 border-t border-line py-3 first:border-t-0">
            <Avatar name=person.name.clone() size=AvatarSize::Md decorative=true/>
            <span class="min-w-0 flex-1">
                <b class="flex items-center gap-2 font-semibold text-ink">{person.name.clone()}{you}</b>
                {detail}
            </span>
            {led}
            {end}
        </li>
    }
    .into_any()
}

/// "y 4 personas más", when the list shows fewer than `total`.
pub fn more_people(total: u64, shown: usize) -> Option<AnyView> {
    let rest = total.saturating_sub(shown as u64);
    (rest > 0).then(|| {
        let text = if rest == 1 {
            "y 1 persona más".to_owned()
        } else {
            format!("y {rest} personas más")
        };
        view! { <li class="border-t border-line py-3 text-sm text-ink-muted">{text}</li> }
            .into_any()
    })
}

/// A message on a muted background, with a leading icon.
pub fn note(icon: IconName, children: AnyView) -> AnyView {
    view! {
        <p class="flex items-start gap-2 rounded-control bg-surface-muted px-4 py-3 text-sm text-ink-muted">
            <Icon name=icon size=16 class="mt-0.5 shrink-0"/>
            <span>{children}</span>
        </p>
    }
    .into_any()
}

/// A refusal or failure of a read, as the alert of the page.
pub fn failure(err: &ServerFnError) -> AnyView {
    view! {
        <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
            {refusal_text(err)}
        </p>
    }
    .into_any()
}

/// What Administrador holds, said once.
pub const ADMIN_HOLDS: &str = "sobre toda la organización, incluidos Ajustes y Roles y permisos. \
     No se pueden quitar: así siempre hay alguien que puede administrar Nexo.";

/// The note of Administrador's permissions.
pub fn admin_note() -> AnyView {
    note(
        IconName::Lock,
        view! {
            <b class="font-semibold text-ink">"Tiene todos los permisos de todos los módulos"</b>
            ", "
            {ADMIN_HOLDS}
        }
        .into_any(),
    )
}

/// "8 permisos" over what `role` reaches.
pub fn scope_line(role: SystemRole, count: usize) -> String {
    let noun = if count == 1 { "permiso" } else { "permisos" };
    match role {
        SystemRole::Leader => format!("{count} {noun} sobre sus reportes directos."),
        _ => format!(
            "{count} {noun} sobre su propia información y lo que es de toda la organización."
        ),
    }
}

/// `permissions`, grouped by module in catalogue order: each module with
/// its icon, its count and the label, description and surface of each.
pub fn permission_groups(permissions: &[Permission]) -> AnyView {
    let mut groups: Vec<(Module, Vec<Permission>)> = Vec::new();
    for permission in permissions {
        let module = permission.info().module;
        match groups.iter_mut().find(|(m, _)| *m == module) {
            Some((_, list)) => list.push(*permission),
            None => groups.push((module, vec![*permission])),
        }
    }
    groups
        .into_iter()
        .map(|(module, list)| {
            let count = list.len();
            let items = list
                .into_iter()
                .map(|permission| {
                    let info = permission.info();
                    view! {
                        <li class="flex items-start gap-4 border-t border-line py-3 first:border-t-0">
                            <span class="min-w-0 flex-1 text-ink">
                                {info.label}
                                <small class="block text-sm text-ink-muted">{info.description}</small>
                            </span>
                            <span class="shrink-0 pt-1 text-xs text-ink-muted">{info.surface.label()}</span>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <section data-roles="modulo" class="flex flex-col gap-2">
                    <h3 class="flex items-center gap-2 text-base font-semibold text-ink">
                        <Icon name=module_icon(module) size=16/>
                        {module.label()}
                        <span class="min-w-5 rounded-pill bg-surface-muted px-1.5 text-center text-xs font-semibold tabular-nums text-ink-muted">
                            {count}
                        </span>
                    </h3>
                    <ul class="rounded-card bg-surface-muted px-4 py-1">{items}</ul>
                </section>
            }
        })
        .collect_view()
        .into_any()
}

/// The permissions a role holds, from the server's answer.
pub fn granted(grants: &RoleGrants) -> Vec<Permission> {
    grants
        .lines
        .iter()
        .filter(|line| line.granted)
        .map(|line| line.permission)
        .collect()
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// `/admin/roles`: the list (and its drawer), or the editor while the URL
/// opens it. The page keeps each role's unsaved permissions ([`Pending`]):
/// the editor is rebuilt for every role it opens.
#[component]
pub fn RolesPage() -> impl IntoView {
    let pending = Pending::default();
    let query = use_query_map();
    let screen = Memo::new(move |_| query.with(screen_in));
    let editing = Memo::new(move |_| match screen.get() {
        Screen::Editor(role) => Some(role),
        _ => None,
    });
    move || match editing.get() {
        Some(role) => view! { <RoleEditor role pending/> }.into_any(),
        None => view! { <RolesList screen/> }.into_any(),
    }
}

/// The title, the table of the three roles and the drawer the URL opens.
#[component]
fn RolesList(screen: Memo<Screen>) -> impl IntoView {
    let data = Resource::new(|| (), |_| roles_overview());
    let detail = Memo::new(move |_| match screen.get() {
        Screen::Detail(role) => Some(role),
        _ => None,
    });
    // The drawer's data is created here, before the list's transition, not
    // inside the drawer: a resource created after that transition got
    // another id in the browser than on the server, so a full load of
    // `?ver=…` hydrated the drawer's panel without its data and panicked
    // (defect 7 of L16).
    let people = Resource::new(
        move || detail.get(),
        |role| async move {
            match role {
                Some(role) => Some(role_people(role).await),
                None => None,
            }
        },
    );
    let grants = Resource::new(
        move || detail.get(),
        |role| async move {
            match role {
                Some(role) => Some(role_permissions(role).await),
                None => None,
            }
        },
    );
    view! {
        <div data-roles="lista" class="mx-auto flex w-full max-w-content flex-col gap-6">
            <PageHeader title="Roles y permisos" subtitle=SUBTITLE class="mb-0"/>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=3 columns=4/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(rows) => view! { <RolesTable rows/> }.into_any(),
                        Err(err) => failure(&err),
                    }
                })}
            </Transition>
            <p class="text-sm text-ink-muted">{CUMULATIVE}</p>
        </div>
        {move || detail.get().map(|role| view! { <RoleDetail role people grants/> })}
    }
}

/// "12/12/2026".
pub fn date(on: chrono::NaiveDate) -> String {
    on.format("%d/%m/%Y").to_string()
}

/// The row menu of a role.
pub fn role_actions() -> Vec<MenuItem> {
    vec![
        MenuItem::new("ver", "Ver detalle").with_icon(IconName::List),
        MenuItem::new("editar", "Editar").with_icon(IconName::SquarePen),
    ]
}

/// The table of the three roles.
#[component]
pub fn RolesTable(rows: Vec<RoleSummary>) -> impl IntoView {
    let navigate = use_navigate();
    let on_select = move |key: String, action: String| {
        let Some(role) = role_of(&key) else {
            return;
        };
        let href = match action.as_str() {
            "ver" => detail_href(role, TAB_ASSIGNMENT),
            "editar" => edit_href(role),
            _ => return,
        };
        navigate(&href, Default::default());
    };
    let actions = RowActions::new(|_: &RoleSummary| role_actions(), on_select)
        .label(|row: &RoleSummary| format!("Acciones del rol {}", row.role.label()));
    let columns = vec![
        Column::new("Nombre del rol", |row: &RoleSummary| {
            let role = row.role;
            view! {
                <span class="flex flex-col gap-0.5 py-1.5">
                    <span class="flex items-center gap-2">
                        <a
                            href=detail_href(role, TAB_ASSIGNMENT)
                            class="rounded-control font-semibold text-ink hover:text-brand-700 hover:underline hover:underline-offset-2"
                        >
                            {role.label()}
                        </a>
                        {system_tag()}
                    </span>
                    <small class="text-sm text-ink-muted">{role.description()}</small>
                </span>
            }
        }),
        Column::new("Miembros", |row: &RoleSummary| {
            view! { <span class="tabular-nums">{row.members}</span> }
        })
        .width_rem(8.0),
        Column::new("Asignación", |row: &RoleSummary| assignment_pill(row.role)).width_rem(12.0),
        Column::new("Última modificación", |row: &RoleSummary| {
            match &row.last {
                Some(last) => view! {
                    <span class="flex flex-col tabular-nums">
                        {date(last.on)}
                        <small class="text-sm text-ink-muted">{last.by.clone()}</small>
                    </span>
                }
                .into_any(),
                None => view! {
                    <span class="flex flex-col">
                        "Sin cambios"
                        <small class="text-sm text-ink-muted">"Valores de Nexo"</small>
                    </span>
                }
                .into_any(),
            }
        })
        .width_rem(13.0),
    ];
    view! {
        <DataTable
            rows=Signal::stored(rows)
            columns=columns
            row_key=|row: &RoleSummary| role_slug(row.role).to_owned()
            caption="Roles"
            row_actions=actions
            id="roles-tabla"
        />
    }
}

/// The tabs of the drawer.
pub fn detail_tabs() -> Vec<Tab> {
    vec![
        Tab::new(TAB_ASSIGNMENT, "Asignación"),
        Tab::new(TAB_PERMISSIONS, "Permisos"),
    ]
}

/// The people of the role a drawer shows (none while no drawer is open).
pub type PeopleOfRole = Resource<Option<Result<super::roles::PeopleWithRole, ServerFnError>>>;
/// The permissions of the role a drawer shows.
pub type GrantsOfRole = Resource<Option<Result<RoleGrants, ServerFnError>>>;

/// The drawer of a role: who has it and what it may do, from the list's
/// resources ([`RolesList`] creates them).
#[component]
pub fn RoleDetail(role: SystemRole, people: PeopleOfRole, grants: GrantsOfRole) -> impl IntoView {
    give_focus_back(format!("[data-row-key='{}'] a", role_slug(role)));
    let navigate = use_navigate();
    let close = Callback::new(move |()| navigate(PAGE_HREF, Default::default()));
    let active = use_active_tab("tab", &detail_tabs());
    let panel = move || {
        let skeleton = || view! { <Skeleton kind=SkeletonKind::Card class="h-48"/> };
        if active.get() == TAB_PERMISSIONS {
            view! {
                <Transition fallback=skeleton>
                    {move || Suspend::new(async move {
                        match grants.await {
                            Some(Ok(grants)) => detail_permissions(&grants),
                            Some(Err(err)) => failure(&err),
                            None => ().into_any(),
                        }
                    })}
                </Transition>
            }
            .into_any()
        } else {
            view! {
                <Transition fallback=skeleton>
                    {move || Suspend::new(async move {
                        match people.await {
                            Some(Ok(people)) => detail_assignment(role, &people),
                            Some(Err(err)) => failure(&err),
                            None => ().into_any(),
                        }
                    })}
                </Transition>
            }
            .into_any()
        }
    };
    let edit = move || {
        let tab = if active.get() == TAB_PERMISSIONS && role.editable() {
            TAB_PERMISSIONS
        } else {
            TAB_ASSIGNMENT
        };
        editor_href(role, tab)
    };
    view! {
        <Drawer
            open=true
            on_close=close
            title=format!("Detalle del rol {}", role.label())
            id="rol-detalle"
        >
            <Tabs tabs=detail_tabs() label="Detalle del rol" panel_id="rol-detalle-panel"/>
            <div
                id="rol-detalle-panel"
                role="tabpanel"
                aria-labelledby=move || format!("tab-tab-{}", active.get())
                data-roles="detalle"
                class="flex flex-col gap-4"
            >
                {panel}
            </div>
            <DrawerFooter slot>
                <div class="flex items-center justify-end gap-3">
                    <Button variant=ButtonVariant::Text on:click=move |_| close.run(())>"Cerrar"</Button>
                    {move || view! { <Button icon=IconName::SquarePen href=edit()>"Editar rol"</Button> }}
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

/// How many people the drawer lists before "y N personas más".
pub const DETAIL_PEOPLE: usize = 5;

/// The Asignación tab of the drawer: the rule, how many people it reaches
/// and the first of them.
pub fn detail_assignment(role: SystemRole, people: &super::roles::PeopleWithRole) -> AnyView {
    let (icon, title, text) = criterion(role);
    let shown = if role.editable() {
        DETAIL_PEOPLE
    } else {
        people.people.len()
    };
    let rows = people
        .people
        .iter()
        .take(shown)
        .map(|person| person_row(person, role == SystemRole::Leader, None))
        .collect_view();
    let more = more_people(people.total, shown.min(people.people.len()));
    view! {
        <div data-roles="regla" class="flex items-center gap-3 rounded-card bg-surface-muted p-4">
            {rule_icon(icon)}
            <div class="min-w-0 flex-1">
                <b class="font-semibold text-ink">{title}</b>
                <p class="text-sm text-ink-muted">{text}</p>
            </div>
            <span class="shrink-0 font-semibold whitespace-nowrap tabular-nums text-ink">
                {people_count(people.total)}
            </span>
        </div>
        <ul data-roles="personas">{rows}{more}</ul>
    }
    .into_any()
}

/// The Permisos tab of the drawer: what the role holds, by module.
pub fn detail_permissions(grants: &RoleGrants) -> AnyView {
    if !grants.editable {
        return admin_note();
    }
    let held = granted(grants);
    if held.is_empty() {
        return note(
            IconName::Info,
            view! { "Este rol no tiene permisos por ahora." }.into_any(),
        );
    }
    view! {
        <p class="flex items-center gap-2 text-sm text-ink-muted">
            <Icon name=IconName::Users size=16 class="shrink-0"/>
            <span>{scope_line(grants.role, held.len())}</span>
        </p>
        <div class="flex flex-col gap-5">{permission_groups(&held)}</div>
    }
    .into_any()
}

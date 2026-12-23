//! What the roles screen renders on the server for each state of
//! `design/usuarios-roles-ajustes/07-roles-lista.html` (`#lista`, `#menu`,
//! `#detalle-asignacion`, `#detalle-permisos`, `#detalle-admin`,
//! `#detalle-admin-permisos`) and `08-rol-editor.html` (`#info`,
//! `#asignacion`, `#miembros`, `#asignacion-admin`, `#agregar-admin`,
//! `#permisos`, `#alcance`, `#selector`, `#permisos-cambios`,
//! `#permisos-colaborador`), the notice of [`super::ENFORCED`] and the URL.
//! The data comes in fixed; the server functions are proven in
//! `super::tests` and `super::screen_tests`, and the whole page, through
//! HTTP, in `crate::router` (`roles_http`).

use chrono::NaiveDate;
use leptos::prelude::*;
use uuid::Uuid;

use super::catalogue::{Module, Permission, SystemRole, CATALOGUE};
use super::editor::{
    add_outcome, automatic, candidate_options, enforcement_notice, fixed_permissions, info_panel,
    leave_text, may_write, members_of, remove_outcome, save_outcome, still_asked, unsaved,
    AdminAssignment, AdminUi, Draft, EditablePermissions, Leave, LeaveDialog, Outcome, Pending,
    RemoveDialog, LEAVE_TITLE, NOT_ENFORCED, NOT_YOURSELF, NO_CHANGES,
};
use super::page::{
    detail_assignment, detail_href, detail_permissions, edit_href, editor_href, picker_href,
    picker_in, role_actions, screen_in, RolesTable, Screen, CUMULATIVE, PAGE_HREF,
};
use super::roles::{
    LastChange, PeopleWithRole, PermissionLine, Person, RoleGrants, RoleSummary, DENIED, LAST_ADMIN,
};
use crate::employees::users::params;
use crate::test_support::{attr, nesting_violations, open_tags};
use crate::ui::Toasts;

/// Renders `view` inside a router at `url` (links and menus need it).
fn render_at<V: IntoView + 'static>(
    url: &str,
    view: impl FnOnce() -> V + Send + Sync + 'static,
) -> String {
    let url = url.to_owned();
    Owner::new().with(move || {
        use leptos_router::components::Router;
        use leptos_router::location::RequestUrl;
        provide_context(RequestUrl::new(&url));
        view! { <Router>{view()}</Router> }.to_html()
    })
}

/// Asserts that `texts` appear in `html` in this order.
fn in_order(html: &str, texts: &[&str]) {
    let mut at = 0;
    for text in texts {
        let found = html[at..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
        at += found + text.len();
    }
}

fn person(n: u128, name: &str, detail: &str, reports: u64, you: bool) -> Person {
    Person {
        user_id: Uuid::from_u128(n),
        name: name.into(),
        email: format!("p{n}@nexo.test"),
        detail: detail.into(),
        reports,
        you,
    }
}

/// The leaders of the artboard: nine, the first six listed.
fn leaders() -> PeopleWithRole {
    PeopleWithRole {
        total: 9,
        people: vec![
            person(
                1,
                "Diego Fuentes",
                "Supervisor de reparto · Reparto",
                7,
                false,
            ),
            person(
                2,
                "Julia Vega",
                "Representante de atención · Atención",
                5,
                false,
            ),
            person(3, "Lucía Benítez", "Jefa de depósito · Depósito", 6, false),
            person(
                4,
                "Lucía Sosa",
                "Administrativa contable · Administración",
                2,
                false,
            ),
            person(
                5,
                "Sergio Acosta",
                "Gerente de operaciones · Depósito",
                4,
                false,
            ),
            person(6, "Bruno Salas", "Jefe de turno · Depósito", 3, false),
        ],
    }
}

/// The two administrators of the artboard, the first one the caller.
fn admins() -> PeopleWithRole {
    PeopleWithRole {
        total: 2,
        people: vec![
            person(
                10,
                "Paula Herrera",
                "Analista de RR.HH. · Administración",
                0,
                true,
            ),
            person(
                11,
                "Sergio Acosta",
                "Gerente de operaciones · Depósito",
                4,
                false,
            ),
        ],
    }
}

/// `role`'s grants with the catalogue's defaults (every one for
/// Administrador).
fn defaults(role: SystemRole) -> RoleGrants {
    RoleGrants {
        role,
        editable: role.editable(),
        lines: Permission::all()
            .filter(|p| p.may_be_held_by(role))
            .map(|permission| PermissionLine {
                permission,
                granted: !role.editable() || permission.default_for(role),
            })
            .collect(),
    }
}

fn leader_defaults() -> usize {
    Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader))
        .count()
}

// ---------------------------------------------------------------------------
// 07: the list and its drawer
// ---------------------------------------------------------------------------

fn summaries() -> Vec<RoleSummary> {
    let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
    vec![
        RoleSummary {
            role: SystemRole::Admin,
            members: 2,
            last: Some(LastChange {
                on: day(12),
                by: "Paula Herrera".into(),
            }),
        },
        RoleSummary {
            role: SystemRole::Leader,
            members: 9,
            last: Some(LastChange {
                on: day(10),
                by: "Paula Herrera".into(),
            }),
        },
        RoleSummary {
            role: SystemRole::Collaborator,
            members: 51,
            last: None,
        },
    ]
}

#[test]
fn lista_reads_as_the_artboard() {
    let html = render_at(PAGE_HREF, || view! { <RolesTable rows=summaries()/> });
    in_order(
        &html,
        &[
            "Nombre del rol",
            "Miembros",
            "Asignación",
            "Última modificación",
            ">Administrador</a>",
            "De sistema",
            "Acceso completo a la consola y a todos los módulos.",
            ">2<",
            "Manual",
            "12/12/2026",
            "Paula Herrera",
            ">Líder</a>",
            "De sistema",
            "Personas con al menos un reporte directo; trabajan sobre su equipo.",
            ">9<",
            "Automática",
            "10/12/2026",
            ">Colaborador</a>",
            "Todas las personas activas de la organización.",
            ">51<",
            "Automática",
            "Sin cambios",
            "Valores de Nexo",
        ],
    );
    // The name opens the drawer; one menu per row, named after the role.
    let names: Vec<_> = open_tags(&html, "href=\"/admin/roles?ver=")
        .into_iter()
        .filter_map(|tag| attr(tag, "href"))
        .collect();
    assert_eq!(
        names,
        [
            "/admin/roles?ver=administrador&amp;tab=asignacion",
            "/admin/roles?ver=lider&amp;tab=asignacion",
            "/admin/roles?ver=colaborador&amp;tab=asignacion",
        ]
    );
    for role in ["Administrador", "Líder", "Colaborador"] {
        assert_eq!(
            open_tags(&html, &format!(r#"aria-label="Acciones del rol {role}""#)).len(),
            1,
            "{role}: {html}"
        );
    }
    // Nothing to create, delete, search or filter: three fixed roles.
    for absent in ["Crear rol", "Eliminar", "Buscar", "Estado"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    assert!(!CUMULATIVE.is_empty());
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn menu_offers_the_detail_and_the_editor() {
    let items: Vec<(String, String)> = role_actions()
        .into_iter()
        .map(|item| (item.key, item.label))
        .collect();
    assert_eq!(
        items,
        [
            ("ver".to_owned(), "Ver detalle".to_owned()),
            ("editar".to_owned(), "Editar".to_owned()),
        ]
    );
    // "Editar" opens Líder and Colaborador on their permissions, and
    // Administrador (whose permissions are fixed) on who has it.
    assert_eq!(
        edit_href(SystemRole::Leader),
        "/admin/roles?editar=lider&tab=permisos"
    );
    assert_eq!(
        edit_href(SystemRole::Collaborator),
        "/admin/roles?editar=colaborador&tab=permisos"
    );
    assert_eq!(
        edit_href(SystemRole::Admin),
        "/admin/roles?editar=administrador&tab=asignacion"
    );
}

#[test]
fn detalle_asignacion_lists_the_first_leaders_and_how_many_more() {
    let html = render_at(PAGE_HREF, || {
        detail_assignment(SystemRole::Leader, &leaders())
    });
    in_order(
        &html,
        &[
            "Personas con al menos un reporte directo",
            "Se actualiza solo: quien pasa a tener a alguien a cargo recibe el rol, y quien deja \
             de tenerlo lo pierde.",
            "9 personas",
            "Diego Fuentes",
            "Supervisor de reparto · Reparto",
            "7 a cargo",
            "Julia Vega",
            "Lucía Benítez",
            "Lucía Sosa",
            "Sergio Acosta",
            "4 a cargo",
            "y 4 personas más",
        ],
    );
    assert!(!html.contains("Bruno Salas"), "five shown: {html}");
}

#[test]
fn detalle_permisos_shows_what_the_leader_holds_by_module() {
    let html = render_at(PAGE_HREF, || {
        detail_permissions(&defaults(SystemRole::Leader))
    });
    in_order(
        &html,
        &[
            &format!(
                "{} permisos sobre sus reportes directos.",
                leader_defaults()
            ),
            "Vacaciones y licencias",
            ">5<",
            "Ver solicitudes y saldos del equipo",
            "Las solicitudes, los saldos y el calendario de las personas a cargo.",
            "App",
            "Asistencia: Turnos",
            ">4<",
            "Asistencia: Control horario",
            ">4<",
        ],
    );
    // What it does not hold is not listed.
    assert!(!html.contains("Cargar una excepción"), "{html}");
}

#[test]
fn detalle_admin_lists_every_administrator_with_vos() {
    let html = render_at(PAGE_HREF, || {
        detail_assignment(SystemRole::Admin, &admins())
    });
    in_order(
        &html,
        &[
            "Asignación manual",
            "Lo das y lo sacás vos, desde Editar rol.",
            "2 personas",
            "Paula Herrera",
            ">Vos<",
            "Analista de RR.HH. · Administración",
            "Sergio Acosta",
        ],
    );
    assert!(!html.contains("a cargo"), "{html}");
    assert!(!html.contains("más"), "{html}");
}

#[test]
fn detalle_admin_permisos_is_the_fixed_note() {
    let html = render_at(PAGE_HREF, || {
        detail_permissions(&defaults(SystemRole::Admin))
    });
    assert!(
        html.contains("Tiene todos los permisos de todos los módulos"),
        "{html}"
    );
    assert!(html.contains("No se pueden quitar"), "{html}");
    assert!(html.contains(r#"data-icon="lock""#), "{html}");
}

// ---------------------------------------------------------------------------
// 08: the editor
// ---------------------------------------------------------------------------

#[test]
fn info_is_read_only() {
    let html = render_at(&editor_href(SystemRole::Leader, "info"), || {
        info_panel(SystemRole::Leader)
    });
    in_order(
        &html,
        &[
            ">Información básica</h2>",
            "Nombre del rol",
            "Descripción",
            "Personas con al menos un reporte directo; trabajan sobre su equipo.",
            "Los roles de sistema no se renombran ni cambian su descripción.",
            "Lo que sí podés cambiar son sus permisos.",
        ],
    );
    let name = open_tags(&html, r#"id="rol-nombre""#)[0];
    assert_eq!(attr(name, "value"), Some("Líder"));
    assert!(name.contains(" disabled"), "{name}");
    let description = open_tags(&html, r#"id="rol-descripcion""#)[0];
    assert!(description.contains(" disabled"), "{description}");
}

fn ui() -> AdminUi {
    AdminUi::new(RwSignal::new(0), Toasts::new())
}

#[test]
fn asignacion_explains_the_automatic_rule() {
    let html = render_at(&editor_href(SystemRole::Leader, "asignacion"), || {
        automatic(SystemRole::Leader, leaders(), ui())
    });
    in_order(
        &html,
        &[
            ">Asignación</h2>",
            "Ver las 9 personas",
            "Personas con al menos un reporte directo",
            "Para cambiarlo, cambiá el jefe directo en el perfil de la persona.",
            "Asignación automática",
        ],
    );
    assert!(!html.contains("Personas con el rol"), "closed: {html}");
}

#[test]
fn miembros_lists_the_people_of_the_role() {
    let html = render_at(&editor_href(SystemRole::Leader, "asignacion"), || {
        let ui = ui();
        ui.listing.set(true);
        automatic(SystemRole::Leader, leaders(), ui)
    });
    in_order(
        &html,
        &[
            "Personas con el rol Líder (9)",
            "Diego Fuentes",
            "Bruno Salas",
            "y 3 personas más",
            ">Cerrar<",
        ],
    );
}

#[test]
fn colaborador_asignacion_says_its_own_rule() {
    let people = PeopleWithRole {
        total: 1,
        people: vec![person(1, "Ana Prueba", "", 0, false)],
    };
    let html = render_at(&editor_href(SystemRole::Collaborator, "asignacion"), || {
        automatic(SystemRole::Collaborator, people, ui())
    });
    in_order(
        &html,
        &[
            "Ver a la persona",
            "Todas las personas activas con cuenta",
            "Asignación automática",
        ],
    );
    assert!(!html.contains("jefe directo"), "{html}");
}

#[test]
fn asignacion_admin_adds_and_removes_but_never_oneself() {
    let html = render_at(&editor_href(SystemRole::Admin, "asignacion"), || {
        view! { <AdminAssignment people=admins() ui=ui()/> }
    });
    in_order(
        &html,
        &[
            ">Asignación</h2>",
            "Asignación manual",
            "Siempre tiene que quedar al menos un administrador.",
            "2 personas",
            "Agregar administrador",
            "Paula Herrera",
            NOT_YOURSELF,
            "Sergio Acosta",
            ">Quitar<",
        ],
    );
    let search = open_tags(&html, r#"id="rol-agregar""#)[0];
    assert_eq!(attr(search, "role"), Some("combobox"));
    assert_eq!(attr(search, "aria-expanded"), Some("false"));
    assert_eq!(
        attr(search, "placeholder"),
        Some("Buscar por nombre o email")
    );
    let quitar = open_tags(&html, "aria-label=\"Quitar el rol de Administrador a");
    assert_eq!(quitar.len(), 1, "only the other one: {html}");
    assert!(quitar[0].contains("Sergio Acosta"), "{html}");
    assert!(!html.contains(r#"role="listbox""#), "{html}");
}

#[test]
fn agregar_admin_opens_the_options_while_searching() {
    let html = render_at(&editor_href(SystemRole::Admin, "asignacion"), || {
        let ui = ui();
        ui.search.set("luc".into());
        ui.candidates.set(Some(Ok(vec![
            person(3, "Lucía Benítez", "Jefa de depósito · Depósito", 6, false),
            person(
                4,
                "Lucía Sosa",
                "Administrativa contable · Administración",
                2,
                false,
            ),
        ])));
        view! { <AdminAssignment people=admins() ui/> }
    });
    let search = open_tags(&html, r#"id="rol-agregar""#)[0];
    assert_eq!(attr(search, "aria-expanded"), Some("true"));
    let listbox = open_tags(&html, r#"role="listbox""#);
    assert_eq!(listbox.len(), 1, "{html}");
    assert_eq!(attr(listbox[0], "id"), Some("rol-agregar-opciones"));
    assert_eq!(open_tags(&html, r#"role="option""#).len(), 2, "{html}");
    in_order(
        &html,
        &[
            "Lucía Benítez",
            "Jefa de depósito · Depósito",
            "Lucía Sosa",
            "Paula Herrera",
        ],
    );

    // Nobody matches, or the server refuses: said in the list.
    let html = render_at(PAGE_HREF, || candidate_options(Ok(Vec::new()), ui()));
    assert!(html.contains("No hay personas que coincidan."), "{html}");
    let html = render_at(PAGE_HREF, || {
        candidate_options(Err(DENIED.to_owned()), ui())
    });
    assert!(
        html.contains(DENIED) && html.contains(r#"role="alert""#),
        "{html}"
    );
}

#[test]
fn quitar_asks_first_and_shows_the_refusal_as_it_comes() {
    let html = render_at(&editor_href(SystemRole::Admin, "asignacion"), || {
        let ui = ui();
        ui.removing
            .set(Some(person(11, "Sergio Acosta", "", 0, false)));
        ui.remove_failed.set(Some(LAST_ADMIN.to_owned()));
        view! { <RemoveDialog ui/> }
    });
    in_order(
        &html,
        &[
            "¿Quitarle el rol de Administrador a Sergio Acosta?",
            "Deja de entrar a la consola.",
            LAST_ADMIN,
            ">Cancelar<",
            ">Quitar<",
        ],
    );
    let closed = render_at(PAGE_HREF, || view! { <RemoveDialog ui=ui()/> });
    assert!(!closed.contains("Quitarle"), "{closed}");
}

/// The permissions of `role` rendered with `setup` applied to its draft,
/// at `url`.
fn permissions_at(
    url: &str,
    role: SystemRole,
    setup: impl FnOnce(Draft) + Send + Sync + 'static,
) -> String {
    render_at(url, move || {
        let draft = Draft::new(&defaults(role), Some(9), Pending::default());
        setup(draft);
        view! { <EditablePermissions draft refresh=RwSignal::new(0) toasts=Toasts::new()/> }
    })
}

/// The open tag of the button whose text is `text`.
fn button<'a>(html: &'a str, text: &str) -> &'a str {
    let at = html
        .find(&format!(">{text}<"))
        .or_else(|| html.find(text))
        .unwrap_or_else(|| panic!("{text}: {html}"));
    let start = html[..at].rfind("<button").expect("a button");
    &html[start..=start + html[start..].find('>').unwrap()]
}

#[test]
fn permisos_of_the_leader_with_the_scope_fixed_to_direct_reports() {
    let url = editor_href(SystemRole::Leader, "permisos");
    let html = permissions_at(&url, SystemRole::Leader, |_| {});
    in_order(
        &html,
        &[
            "Específicos",
            "Les da a las personas con este rol permisos sobre su equipo.",
            "Seleccioná los permisos",
            &format!(">{}<", leader_defaults()),
            "Elegir permisos",
            "Grupo de colaboradores",
            "Reportes directos",
            "Las personas que tienen a este líder como jefe directo.",
            NO_CHANGES,
            "Descartar",
            "Guardar cambios",
        ],
    );
    // #alcance: one fixed group, nothing to choose.
    assert!(!html.contains("indirectos"), "{html}");
    assert!(!html.contains(r#"role="option""#), "{html}");
    assert!(!html.contains(r#"role="listbox""#), "{html}");
    // "Elegir permisos" opens the picker on the first module.
    let picker = open_tags(
        &html,
        "href=\"/admin/roles?editar=lider&amp;tab=permisos&amp;elegir=",
    );
    assert_eq!(
        attr(picker[0], "href"),
        Some("/admin/roles?editar=lider&amp;tab=permisos&amp;elegir=vacaciones")
    );
    // Nothing to save or discard yet; the picker is closed.
    assert!(
        button(&html, "Guardar cambios").contains(" disabled"),
        "{html}"
    );
    assert!(button(&html, "Descartar").contains(" disabled"), "{html}");
    assert!(!html.contains(r#"role="dialog""#), "{html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn permisos_cambios_lists_what_is_not_saved_and_enables_the_save() {
    let url = editor_href(SystemRole::Leader, "permisos");
    let html = permissions_at(&url, SystemRole::Leader, |draft| {
        draft.chosen.update(|chosen| {
            chosen.insert(Permission::LeaveException);
            chosen.remove(&Permission::SchedulePublish);
        });
    });
    in_order(
        &html,
        &[
            "Se agrega: ",
            "Cargar una excepción a las reglas (Vacaciones y licencias), sin guardar.",
            "Se quita: ",
            "Publicar o descartar cambios (Asistencia: Turnos), sin guardar.",
            &unsaved(SystemRole::Leader, Some(9)),
        ],
    );
    assert_eq!(
        unsaved(SystemRole::Leader, Some(9)),
        "Cambios sin guardar: afectan a las 9 personas con el rol Líder."
    );
    assert!(
        !button(&html, "Guardar cambios").contains(" disabled"),
        "{html}"
    );
    assert!(!button(&html, "Descartar").contains(" disabled"), "{html}");

    // "Descartar" goes back to what is stored.
    let html = permissions_at(&url, SystemRole::Leader, |draft| {
        draft.chosen.update(|chosen| {
            chosen.remove(&Permission::SchedulePublish);
        });
        draft.discard();
    });
    assert!(html.contains(NO_CHANGES), "{html}");
    assert!(!html.contains("), sin guardar."), "{html}");
}

#[test]
fn selector_shows_the_modules_and_the_permissions_of_the_one_in_the_url() {
    let url = picker_href(SystemRole::Leader, Module::Turnos);
    let html = permissions_at(&url, SystemRole::Leader, |_| {});
    in_order(
        &html,
        &[
            ">Permisos sobre el equipo</h2>",
            "Elegí los módulos para darle permisos a este rol.",
            "Buscar módulo",
            "Vacaciones y licencias",
            "Asistencia: Turnos",
            "Asistencia: Control horario",
            "Los demás módulos no tienen permisos sobre un equipo",
            ">Asistencia: Turnos</h3>",
            "Seleccionar todo",
            "Ver los turnos del equipo",
            "Asignar y editar turnos",
            "Publicar o descartar cambios",
            "Ver los turnos y patrones de la empresa",
            &format!("{} permisos elegidos en 3 módulos", leader_defaults()),
            ">Cancelar<",
            ">Aplicar<",
        ],
    );
    // Turnos is the current module; only the modules Líder may hold.
    let current = open_tags(&html, r#"aria-current="true""#);
    assert_eq!(current.len(), 1, "{html}");
    assert_eq!(
        attr(current[0], "href"),
        Some("/admin/roles?editar=lider&amp;tab=permisos&amp;elegir=turnos")
    );
    assert!(!html.contains("Ajustes"), "{html}");
    // A module with nothing chosen shows no count.
    let html_none = permissions_at(&url, SystemRole::Leader, |draft| {
        // All of Vacaciones, then none of it.
        draft.toggle_module(Module::Vacaciones);
        draft.toggle_module(Module::Vacaciones);
    });
    assert_eq!(
        html_none.matches("> elegidos</span>").count(),
        2,
        "{html_none}"
    );
    // Every permission of Turnos is checked by default, and nothing waits.
    let boxes = open_tags(&html, r#"type="checkbox""#);
    assert_eq!(boxes.len(), 5, "all, then four: {html}");
    assert!(boxes.iter().all(|tag| tag.contains(" checked")), "{html}");
    assert!(!html.contains("Sin aplicar"), "{html}");
    // The drawer is the wide one.
    let dialog = open_tags(&html, r#"role="dialog""#)[0];
    assert!(
        attr(dialog, "class").unwrap().contains("max-w-5xl"),
        "{dialog}"
    );
}

#[test]
fn selector_marks_what_is_not_applied_yet() {
    let url = picker_href(SystemRole::Leader, Module::Turnos);
    let html = permissions_at(&url, SystemRole::Leader, |draft| {
        draft.toggle(Permission::SchedulePublish);
    });
    assert_eq!(html.matches("Sin aplicar").count(), 1, "{html}");
    assert_eq!(
        html.matches("> elegidos</span>").count(),
        3,
        "every module counts: {html}"
    );
    assert!(
        html.contains(&format!(
            "{} permisos elegidos en 3 módulos",
            leader_defaults() - 1
        )),
        "{html}"
    );
    let unchecked: Vec<_> = open_tags(&html, r#"type="checkbox""#)
        .into_iter()
        .filter(|tag| !tag.contains(" checked"))
        .collect();
    assert_eq!(
        unchecked.len(),
        2,
        "the permission and «Seleccionar todo»: {html}"
    );
    // Not applied: the card still counts what the draft has.
    assert!(!html.contains("), sin guardar."), "{html}");
}

#[test]
fn the_picker_draft_applies_and_selects_a_whole_module() {
    Owner::new().with(|| {
        let draft = Draft::new(&defaults(SystemRole::Leader), Some(9), Pending::default());
        draft.toggle_module(Module::Turnos);
        assert!(
            !draft.picked().contains(&Permission::ScheduleAssign),
            "all of it chosen: «Seleccionar todo» clears it"
        );
        draft.toggle_module(Module::Turnos);
        assert!(draft.picked().contains(&Permission::ScheduleAssign));
        draft.toggle(Permission::LeaveException);
        assert!(!draft.dirty(), "not applied yet");
        draft.apply();
        assert!(draft.dirty());
        assert_eq!(draft.added(), [Permission::LeaveException]);
        assert!(draft.picking.get_untracked().is_none());
        assert!(draft
            .keys()
            .contains(&"vacaciones.cargar_excepcion".to_owned()));
    });
}

#[test]
fn permisos_colaborador_are_the_general_ones_as_tags() {
    let url = editor_href(SystemRole::Collaborator, "permisos");
    let html = permissions_at(&url, SystemRole::Collaborator, |_| {});
    in_order(
        &html,
        &[
            "Generales",
            "Lo que cada persona puede hacer con su propia información",
            "Seleccioná los permisos",
            "Elegir permisos",
            "Ver su legajo",
            "Pedir vacaciones y licencias",
            "Fichar",
        ],
    );
    assert!(!html.contains("Grupo de colaboradores"), "{html}");
    assert!(
        html.contains("elegir=usuarios"),
        "the first module it may hold: {html}"
    );
}

#[test]
fn administrador_permissions_are_read_only_without_a_save() {
    let html = render_at(&editor_href(SystemRole::Admin, "permisos"), || {
        fixed_permissions(&defaults(SystemRole::Admin))
    });
    assert!(
        html.contains("Tiene todos los permisos de todos los módulos"),
        "{html}"
    );
    for info in CATALOGUE {
        assert!(html.contains(info.label), "{}: {html}", info.key);
    }
    for absent in [
        "Guardar cambios",
        "Descartar",
        "Elegir permisos",
        "<button",
        "<input",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_notice_follows_enforced() {
    let html = render_at(PAGE_HREF, || enforcement_notice(false));
    assert!(html.contains(NOT_ENFORCED), "{html}");
    assert!(html.contains(r#"role="note""#), "{html}");
    let html = render_at(PAGE_HREF, || enforcement_notice(true));
    assert!(!html.contains(NOT_ENFORCED), "{html}");
    assert!(html.trim().is_empty() || !html.contains("<p"), "{html}");
}

// ---------------------------------------------------------------------------
// The URL
// ---------------------------------------------------------------------------

/// The query of `href`.
fn query_of(href: &str) -> leptos_router::params::ParamsMap {
    params(href.split_once('?').map_or("", |(_, query)| query))
}

#[test]
fn the_url_round_trips_every_state() {
    for role in SystemRole::ALL {
        for tab in ["asignacion", "permisos"] {
            assert_eq!(
                screen_in(&query_of(&detail_href(role, tab))),
                Screen::Detail(role)
            );
        }
        for tab in ["info", "asignacion", "permisos"] {
            let href = editor_href(role, tab);
            assert_eq!(screen_in(&query_of(&href)), Screen::Editor(role));
            assert_eq!(query_of(&href).get_str("tab"), Some(tab));
            assert_eq!(picker_in(&query_of(&href), role), None);
        }
    }
    for module in [Module::Vacaciones, Module::Turnos, Module::ControlHorario] {
        let href = picker_href(SystemRole::Leader, module);
        assert_eq!(
            screen_in(&query_of(&href)),
            Screen::Editor(SystemRole::Leader)
        );
        assert_eq!(
            picker_in(&query_of(&href), SystemRole::Leader),
            Some(module)
        );
    }
    // A module the role holds nothing of, an unknown role or nothing: the
    // picker stays closed, the list shows.
    assert_eq!(
        picker_in(
            &query_of("x?editar=lider&elegir=ajustes"),
            SystemRole::Leader
        ),
        None
    );
    assert_eq!(screen_in(&query_of("x?ver=gerente")), Screen::List);
    assert_eq!(screen_in(&query_of("x")), Screen::List);
    // The editor wins over the drawer.
    assert_eq!(
        screen_in(&query_of("x?ver=lider&editar=colaborador")),
        Screen::Editor(SystemRole::Collaborator)
    );
}

// ---------------------------------------------------------------------------
// Unsaved permissions are never lost silently
// ---------------------------------------------------------------------------

/// A Líder draft over the defaults, in `pending`, with "Cargar una
/// excepción" chosen and applied.
fn changed_draft(pending: Pending) -> Draft {
    let draft = Draft::new(&defaults(SystemRole::Leader), Some(9), pending);
    draft.toggle(Permission::LeaveException);
    draft.apply();
    draft
}

#[test]
fn switching_tabs_or_roles_keeps_the_unsaved_permissions() {
    Owner::new().with(|| {
        let pending = Pending::default();
        let first = changed_draft(pending);
        assert!(pending.has(SystemRole::Leader));
        assert!(!pending.has(SystemRole::Collaborator));

        // The Permisos tab is rebuilt after a tab switch (or Back and
        // Forward into the editor): the new draft starts with the change.
        let rebuilt = Draft::new(&defaults(SystemRole::Leader), Some(9), pending);
        assert!(rebuilt.dirty());
        assert_eq!(rebuilt.added(), [Permission::LeaveException]);
        assert_eq!(rebuilt.chosen.get_untracked(), first.chosen.get_untracked());

        // Another role opens without it, and keeps its own.
        let other = Draft::new(&defaults(SystemRole::Collaborator), Some(51), pending);
        assert!(!other.dirty());
        other.toggle(
            Permission::all()
                .find(|p| p.default_for(SystemRole::Collaborator) && p.info().locked.is_none())
                .unwrap(),
        );
        other.apply();
        assert!(pending.has(SystemRole::Collaborator));
        assert!(pending.has(SystemRole::Leader));

        // Choosing back what is stored, or "Descartar", leaves nothing.
        rebuilt.toggle(Permission::LeaveException);
        rebuilt.apply();
        assert!(!pending.has(SystemRole::Leader));
        other.discard();
        assert!(!pending.has(SystemRole::Collaborator));
        let fresh = Draft::new(&defaults(SystemRole::Collaborator), Some(51), pending);
        assert!(!fresh.dirty());
    });

    // Rendered: the rebuilt tab lists the change and offers the save.
    let html = render_at(&editor_href(SystemRole::Leader, "permisos"), || {
        let pending = Pending::default();
        changed_draft(pending);
        let draft = Draft::new(&defaults(SystemRole::Leader), Some(9), pending);
        view! { <EditablePermissions draft refresh=RwSignal::new(0) toasts=Toasts::new()/> }
    });
    assert!(
        html.contains("Cargar una excepción a las reglas (Vacaciones y licencias), sin guardar."),
        "{html}"
    );
    assert!(
        html.contains(&unsaved(SystemRole::Leader, Some(9))),
        "{html}"
    );
    assert!(
        !button(&html, "Guardar cambios").contains(" disabled"),
        "{html}"
    );
}

#[test]
fn a_save_clears_what_it_stored_but_not_a_later_choice() {
    Owner::new().with(|| {
        let pending = Pending::default();
        let draft = changed_draft(pending);
        let sent = draft.chosen.get_untracked();
        pending.stored(SystemRole::Leader, &sent);
        assert!(!pending.has(SystemRole::Leader));

        // Chosen again while the save was under way: still pending.
        let draft = changed_draft(pending);
        let sent = draft.chosen.get_untracked();
        draft.toggle(Permission::SchedulePublish);
        draft.apply();
        pending.stored(SystemRole::Leader, &sent);
        assert!(pending.has(SystemRole::Leader));
    });
}

#[test]
fn closing_the_editor_with_unsaved_changes_asks_first() {
    Owner::new().with(|| {
        let pending = Pending::default();
        let leave = Leave::new(SystemRole::Leader, pending);
        // Nothing pending: the close button goes.
        assert!(leave.closing());
        assert!(!leave.asking.get_untracked());

        changed_draft(pending);
        // Pending: it stays and asks.
        assert!(!leave.closing());
        assert!(leave.asking.get_untracked());
        // "Seguir editando": nothing lost.
        leave.keep_editing();
        assert!(!leave.asking.get_untracked());
        assert!(pending.has(SystemRole::Leader));
        // "Descartar cambios": dropped, and back to the list.
        assert!(!leave.closing());
        assert_eq!(leave.discard(), PAGE_HREF);
        assert!(!leave.asking.get_untracked());
        assert!(!pending.has(SystemRole::Leader));
        assert!(leave.closing());
        // Another role's changes do not hold this editor.
        let collaborator = Draft::new(&defaults(SystemRole::Collaborator), Some(51), pending);
        collaborator.toggle(
            Permission::all()
                .find(|p| p.default_for(SystemRole::Collaborator) && p.info().locked.is_none())
                .unwrap(),
        );
        collaborator.apply();
        assert!(pending.has(SystemRole::Collaborator));
        assert!(leave.closing());
    });
}

#[test]
fn the_question_offers_to_keep_editing_or_discard() {
    let html = render_at(&editor_href(SystemRole::Leader, "permisos"), || {
        let leave = Leave::new(SystemRole::Leader, Pending::default());
        leave.asking.set(true);
        view! { <LeaveDialog leave on_discard=|()| ()/> }
    });
    in_order(
        &html,
        &[
            &format!(">{LEAVE_TITLE}</h2>"),
            &leave_text(SystemRole::Leader),
            ">Seguir editando<",
            ">Descartar cambios<",
        ],
    );
    assert_eq!(
        leave_text(SystemRole::Leader),
        "Los cambios en los permisos del rol Líder todavía no se guardaron. Si cerrás el \
         editor, se pierden."
    );
    assert!(
        button(&html, "Seguir editando").contains("data-autofocus"),
        "the safe answer: {html}"
    );
    let closed = render_at(PAGE_HREF, || {
        view! { <LeaveDialog leave=Leave::new(SystemRole::Leader, Pending::default()) on_discard=|()| ()/> }
    });
    assert!(!closed.contains(LEAVE_TITLE), "{closed}");
}

// ---------------------------------------------------------------------------
// The answers of the writes
// ---------------------------------------------------------------------------

#[test]
fn typing_clears_the_last_refusal_of_an_add() {
    Owner::new().with(|| {
        let ui = ui();
        // Another search: the refusal goes, the server is asked.
        ui.add_failed.set(Some(LAST_ADMIN.to_owned()));
        assert!(ui.typed("ana"));
        assert_eq!(ui.add_failed.get_untracked(), None);

        // Emptied: the refusal and the options go, nothing is asked.
        ui.add_failed.set(Some(LAST_ADMIN.to_owned()));
        ui.candidates.set(Some(Ok(Vec::new())));
        assert!(!ui.typed("   "));
        assert_eq!(ui.add_failed.get_untracked(), None);
        assert_eq!(ui.candidates.get_untracked(), None);
    });
    let html = render_at(&editor_href(SystemRole::Admin, "asignacion"), || {
        let ui = ui();
        ui.add_failed.set(Some(LAST_ADMIN.to_owned()));
        ui.typed("sergio");
        view! { <AdminAssignment people=admins() ui/> }
    });
    assert!(!html.contains(LAST_ADMIN), "{html}");
}

#[test]
fn a_write_starts_only_when_none_is_under_way_and_it_is_ready() {
    assert!(may_write(false, true));
    assert!(!may_write(true, true), "busy");
    assert!(!may_write(false, false), "nothing to write");
    assert!(!may_write(true, false));
}

#[test]
fn only_the_answer_for_what_is_still_typed_is_shown() {
    assert!(still_asked(Some("luc"), "luc"));
    assert!(!still_asked(Some("luci"), "luc"), "typed on");
    assert!(!still_asked(Some(""), "luc"), "emptied");
    assert!(!still_asked(None, "luc"), "the editor is gone");
}

#[test]
fn each_answer_says_its_own_message() {
    let refused: Result<(), ServerFnError> = Err(ServerFnError::ServerError(LAST_ADMIN.into()));
    assert_eq!(
        add_outcome("Ana Prueba", &Ok(())),
        Outcome::Toast("Ana Prueba ahora es Administrador.".into())
    );
    assert_eq!(
        add_outcome("Ana Prueba", &refused),
        Outcome::Refusal(LAST_ADMIN.into())
    );
    assert_eq!(
        remove_outcome("Ana Prueba", &Ok(())),
        Outcome::Toast("Ana Prueba ya no es Administrador.".into())
    );
    assert_eq!(
        remove_outcome("Ana Prueba", &refused),
        Outcome::Refusal(LAST_ADMIN.into())
    );
    assert_eq!(
        save_outcome(SystemRole::Leader, &Ok(defaults(SystemRole::Leader))),
        Outcome::Toast("Guardamos los permisos de Líder.".into())
    );
    assert_eq!(
        save_outcome::<RoleGrants>(
            SystemRole::Leader,
            &Err(ServerFnError::ServerError(DENIED.into()))
        ),
        Outcome::Refusal(DENIED.into())
    );
}

// ---------------------------------------------------------------------------
// The count of the unsaved-changes line
// ---------------------------------------------------------------------------

#[test]
fn the_members_count_comes_from_the_overview_when_it_loads() {
    let members = members_of(Ok(summaries()), SystemRole::Leader);
    assert_eq!(members, Some(9));
    assert_eq!(
        unsaved(SystemRole::Leader, members),
        "Cambios sin guardar: afectan a las 9 personas con el rol Líder."
    );
    assert_eq!(
        unsaved(SystemRole::Leader, Some(1)),
        "Cambios sin guardar: afectan a la persona con el rol Líder."
    );
}

#[test]
fn a_failed_overview_only_drops_the_count() {
    let members = members_of(
        Err(ServerFnError::ServerError(DENIED.into())),
        SystemRole::Leader,
    );
    assert_eq!(members, None);
    assert_eq!(unsaved(SystemRole::Leader, members), "Cambios sin guardar.");
    // The permissions still show, with the line without a count.
    let html = render_at(&editor_href(SystemRole::Leader, "permisos"), || {
        let draft = Draft::new(&defaults(SystemRole::Leader), None, Pending::default());
        draft.toggle(Permission::LeaveException);
        draft.apply();
        view! { <EditablePermissions draft refresh=RwSignal::new(0) toasts=Toasts::new()/> }
    });
    assert!(html.contains("Seleccioná los permisos"), "{html}");
    assert!(html.contains("Cambios sin guardar."), "{html}");
    assert!(!html.contains("afectan"), "{html}");
}

// ---------------------------------------------------------------------------
// The permission Colaborador always holds (T9)
// ---------------------------------------------------------------------------

#[test]
fn the_legajo_of_colaborador_stays_chosen() {
    use super::editor::locked;

    assert!(locked(SystemRole::Collaborator, Permission::OwnProfile));
    assert!(!locked(SystemRole::Collaborator, Permission::WallView));
    assert!(!locked(SystemRole::Leader, Permission::LeaveTeam));
    Owner::new().with(|| {
        let draft = Draft::new(
            &defaults(SystemRole::Collaborator),
            Some(51),
            Pending::default(),
        );
        // Neither its own check nor "Seleccionar todo" takes it out.
        draft.toggle(Permission::OwnProfile);
        draft.apply();
        assert!(!draft.dirty());
        // "Seleccionar todo" takes out the rest of its module (the
        // directory, T2 of `odd/tasks/personas.md`), never it.
        draft.toggle_module(Module::Usuarios);
        draft.apply();
        assert_eq!(draft.removed(), [Permission::Directory]);
        assert!(draft
            .chosen
            .get_untracked()
            .contains(&Permission::OwnProfile));
        // Another one of the same role still goes.
        draft.toggle(Permission::WallView);
        draft.apply();
        assert_eq!(
            draft.removed(),
            [Permission::Directory, Permission::WallView]
        );
    });
}

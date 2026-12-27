//! What the user profile renders on the server for each state of
//! `design/usuarios-roles-ajustes/04-perfil-de-usuario.html` (`#general`,
//! `#editar`, `#trabajo`, `#roles`, `#acciones`, `#desactivado`), and its
//! pure rules. The data comes in fixed; the server function, the page and
//! the writes are proven through HTTP in `crate::router` (`profile_http`).

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos_router::components::Router;
use leptos_router::location::RequestUrl;
use uuid::Uuid;

use super::access_page::AccessUi;
use super::profile::{ProfileAccount, UserProfile};
use super::profile_page::{
    admin_switch, age_text, birthday_text, editing_of, leader_text, profile_actions, profile_href,
    profile_of, reports_warning, seniority_text, AdminFlow, AdminSwitch, DeactivateDialog,
    DeactivateFlow, ProfileSegments, ProfileView, Section,
};
use super::users::{params, Invitation, UserRow, UserState};
use super::users_page::{ROW_DEACTIVATE, ROW_LINK, ROW_RESET};
use super::{Department, Employee, EmployeeFormData, LegajoCard, Location, Position};
use crate::permissions::roles::{LAST_ADMIN, OWN_ADMIN};
use crate::permissions::{Held, Permission, SystemRole};
use crate::test_support::{attr, nesting_violations, open_tags};

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

const ID: Uuid = Uuid::from_u128(0x11);

fn employee(status: &str) -> Employee {
    Employee {
        id: ID,
        first_name: "Lucía".into(),
        last_name: "Benítez".into(),
        email: "lucia.benitez@nexo.dev".into(),
        position: "Jefa de depósito".into(),
        position_id: Some(Uuid::from_u128(0x21)),
        department_id: Some(Uuid::from_u128(0x31)),
        department: Some("Depósito".into()),
        manager_id: Some(Uuid::from_u128(0x41)),
        manager_name: Some("Sergio Acosta".into()),
        location: Some("Córdoba".into()),
        location_id: Some(Uuid::from_u128(0x61)),
        phone: Some("+54 9 11 4417-2290".into()),
        hire_date: day("2021-03-12"),
        birth_date: Some(day("1990-04-25")),
        status: status.into(),
    }
}

fn profile(state: UserState, account: bool) -> UserProfile {
    let status = if state == UserState::Inactive {
        "inactive"
    } else {
        "active"
    };
    UserProfile {
        row: UserRow {
            id: ID,
            created_at: chrono::DateTime::parse_from_rfc3339("2021-03-12T15:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            first_name: "Lucía".into(),
            last_name: "Benítez".into(),
            email: "lucia.benitez@nexo.dev".into(),
            area: Some("Depósito".into()),
            position: "Jefa de depósito".into(),
            hire_date: day("2021-03-12"),
            created_on: day("2021-03-12"),
            state,
            state_since: day("2026-12-14"),
            has_account: account,
            invitation: (state == UserState::NotSignedIn).then_some(Invitation {
                expires_on: day("2026-12-19"),
                expired: false,
            }),
        },
        form: EmployeeFormData {
            departments: vec![Department {
                id: Uuid::from_u128(0x31),
                name: "Depósito".into(),
            }],
            managers: Vec::new(),
            positions: vec![Position {
                id: Uuid::from_u128(0x21),
                name: "Jefa de depósito".into(),
            }],
            locations: vec![Location {
                id: Uuid::from_u128(0x61),
                name: "Córdoba".into(),
            }],
            employee: Some(employee(status)),
            today: day("2026-12-14"),
            opening_leave_days: 8,
        },
        employee: employee(status),
        account: if account {
            ProfileAccount::One(Uuid::from_u128(0x51))
        } else {
            ProfileAccount::None
        },
        roles: vec![SystemRole::Leader, SystemRole::Collaborator],
        reports: 6,
    }
}

/// Every permission of RR.HH.
fn rrhh() -> Held {
    Held::of(Permission::all())
}

fn render(path: &str, held: Held, profile: UserProfile) -> String {
    let path = path.to_owned();
    Owner::new().with(move || {
        provide_context(RequestUrl::new(&path));
        provide_context(held);
        view! {
            <Router>
                <ProfileView
                    profile
                    segments=ProfileSegments { axes: None, ui: Default::default() }
                    access=AccessUi::new()
                    refresh=RwSignal::new(0)
                />
            </Router>
        }
        .to_html()
    })
}

fn at(query: &str) -> String {
    format!("/admin/usuarios?perfil={ID}{query}")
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

#[test]
fn the_url_holds_the_person_the_section_and_the_card() {
    let url = params(&format!(
        "estado=sin-ingresar&perfil={ID}&seccion=trabajo&editar=trabajo"
    ));
    assert_eq!(profile_of(&url), Some(ID));
    assert_eq!(editing_of(&url), Some(LegajoCard::Work));
    assert_eq!(
        profile_href(&url, ID, Section::Roles, None),
        format!("/admin/usuarios?estado=sin-ingresar&perfil={ID}&seccion=roles")
    );
    assert_eq!(
        profile_href(&params(""), ID, Section::General, Some(LegajoCard::Basic)),
        format!("/admin/usuarios?perfil={ID}&seccion=general&editar=basica")
    );
    assert_eq!(profile_of(&params("perfil=no")), None);
    assert_eq!(editing_of(&params("editar=otra")), None);
    for section in Section::ALL {
        assert_eq!(Section::from_slug(Some(section.slug())), section);
    }
    assert_eq!(Section::from_slug(None), Section::General);
}

#[test]
fn the_texts_of_the_profile() {
    let today = day("2026-12-14");
    assert_eq!(birthday_text(day("1990-04-25")), "25 de abril");
    assert_eq!(age_text(day("1990-04-25"), today), "36 años");
    assert_eq!(age_text(day("2025-12-14"), today), "1 año");
    assert_eq!(
        seniority_text(day("2021-03-12"), today),
        "5 años en la organización"
    );
    assert_eq!(
        seniority_text(day("2025-12-14"), today),
        "1 año en la organización"
    );
    assert_eq!(
        seniority_text(day("2026-12-01"), today),
        "Menos de un año en la organización"
    );
    assert_eq!(
        leader_text("Lucía", 6),
        "Personas con al menos un reporte directo. Lucía tiene 6."
    );
    assert_eq!(
        leader_text("Lucía", 0),
        "Personas con al menos un reporte directo. Lucía no tiene."
    );
    assert_eq!(reports_warning(0), None);
    assert_eq!(
        reports_warning(1).as_deref(),
        Some(
            "Tiene 1 persona a cargo. Asignale otro jefe desde su perfil para que sus \
             solicitudes no queden sin aprobar."
        )
    );
    assert_eq!(
        reports_warning(6).as_deref(),
        Some(
            "Tiene 6 personas a cargo. Asignales otro jefe desde su perfil para que sus \
             solicitudes no queden sin aprobar."
        )
    );
}

#[test]
fn the_actions_are_the_list_s_for_the_same_state() {
    let keys = |state, account, editor| {
        profile_actions(&profile(state, account).row, editor)
            .into_iter()
            .map(|item| item.key)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        keys(UserState::Active, true, true),
        [ROW_RESET, ROW_DEACTIVATE]
    );
    assert_eq!(keys(UserState::Active, false, true), [ROW_DEACTIVATE]);
    assert_eq!(
        keys(UserState::NotSignedIn, true, true),
        [ROW_LINK, ROW_DEACTIVATE]
    );
    // Deactivated: the banner reactivates; the menu has nothing.
    assert!(keys(UserState::Inactive, true, true).is_empty());
    // Without `usuarios.editar`, no link.
    assert_eq!(keys(UserState::Active, true, false), [ROW_DEACTIVATE]);
    assert_eq!(keys(UserState::NotSignedIn, true, false), [ROW_DEACTIVATE]);
}

#[test]
fn the_general_section_reads_as_the_artboard() {
    let html = render(&at(""), rrhh(), profile(UserState::Active, true));
    in_order(
        &html,
        &[
            r#"aria-label="Volver a Usuarios""#,
            ">Lucía Benítez</h1>",
            "Activo",
            "Acciones sobre el usuario",
            r#"aria-label="Secciones del perfil""#,
            "Información general",
            "Trabajo",
            "Roles y permisos",
            ">Información del perfil</h2>",
            "Lucía Benítez",
            "Jefa de depósito · Depósito",
            "25 de abril",
            "5 años en la organización",
            ">Información básica</h3>",
            r#"aria-label="Editar información básica""#,
            "Nombre *",
            "Lucía",
            "Apellido *",
            "Benítez",
            "Fecha de nacimiento",
            "25/04/1990",
            "36 años",
            "Email (usuario para ingresar) *",
            r#"href="mailto:lucia.benitez@nexo.dev""#,
            "Celular",
            r#"href="tel:+54911441"#,
            "Fecha de ingreso *",
            "12/03/2021",
        ],
    );
    let current = open_tags(&html, r#"aria-current="page""#);
    assert_eq!(current.len(), 1, "{html}");
    assert!(
        attr(current[0], "href")
            .unwrap()
            .contains("seccion=general"),
        "{html}"
    );
    assert!(!html.contains("desactivado desde"), "{html}");
    assert!(!html.contains("<form"), "nothing edited: {html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn editing_a_card_opens_its_form_in_place() {
    let html = render(
        &at("&seccion=general&editar=basica"),
        rrhh(),
        profile(UserState::Active, true),
    );
    in_order(
        &html,
        &[
            ">Editar información básica</h3>",
            ">Nombre",
            ">Apellido",
            ">Fecha de nacimiento",
            ">Fecha de ingreso",
            ">Email",
            "Es su usuario: si lo cambiás, entra con el email nuevo.",
            ">Celular",
            "Cancelar",
            "Guardar cambios",
        ],
    );
    assert!(!html.contains(">Información básica</h3>"), "{html}");
    let html = render(
        &at("&seccion=trabajo&editar=trabajo"),
        rrhh(),
        profile(UserState::Active, true),
    );
    in_order(
        &html,
        &[
            ">Editar trabajo</h3>",
            ">Puesto",
            ">Área",
            ">Jefe directo",
            ">Sede",
            ">Días de vacaciones pendientes de períodos anteriores",
        ],
    );
    // Who may not edit gets neither the forms nor the buttons.
    let reader = Held::of([Permission::UsersView]);
    let html = render(
        &at("&seccion=general&editar=basica"),
        reader.clone(),
        profile(UserState::Active, true),
    );
    assert!(!html.contains("<form"), "{html}");
    assert!(!html.contains("Editar información básica"), "{html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn the_work_section_has_the_current_position_only() {
    let html = render(
        &at("&seccion=trabajo"),
        rrhh(),
        profile(UserState::Active, true),
    );
    in_order(
        &html,
        &[
            ">Trabajo</h2>",
            ">Puesto y equipo</h3>",
            r#"aria-label="Editar puesto, jefe directo y área""#,
            "Jefe directo",
            "Sergio Acosta",
            "Área",
            "Depósito",
            "Sede",
            "Córdoba",
            "Días de vacaciones pendientes de períodos anteriores",
            "8",
            "Puesto dentro de la organización",
            "Jefa de depósito",
            "Actual",
        ],
    );
    assert!(!html.contains("Agregar puesto"), "no history: {html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn a_deactivated_person_says_so_and_offers_the_reactivation() {
    let html = render(&at(""), rrhh(), profile(UserState::Inactive, true));
    in_order(
        &html,
        &[
            "Desactivado",
            "Usuario desactivado desde el 14/12/2026",
            "No puede ingresar a Nexo. Sus datos, marcajes y solicitudes se conservan.",
            "Reactivar usuario</button>",
        ],
    );
    assert!(!html.contains("Acciones sobre el usuario"), "{html}");
    assert!(!html.contains("Desactivar usuario"), "{html}");
    // Without `usuarios.desactivar`, the banner only says it.
    let html = render(
        &at(""),
        Held::of([Permission::UsersView]),
        profile(UserState::Inactive, true),
    );
    assert!(html.contains("Usuario desactivado desde"), "{html}");
    assert!(!html.contains("Reactivar usuario"), "{html}");
    // The banner is in every section, not only the first one.
    let mut gone = profile(UserState::Inactive, true);
    gone.roles = Vec::new();
    for section in ["trabajo", "roles"] {
        let html = render(&at(&format!("&seccion={section}")), rrhh(), gone.clone());
        in_order(
            &html,
            &[
                "Usuario desactivado desde el 14/12/2026",
                "Reactivar usuario</button>",
            ],
        );
    }
    // Its roles: none while deactivated (the resolver never resolves an
    // inactive legajo), and no switch.
    assert_eq!(admin_switch(&gone, true), AdminSwitch::Deactivated);
    let html = render(&at("&seccion=roles"), rrhh(), gone);
    assert!(!html.contains("Asignado automáticamente"), "{html}");
    assert!(!html.contains(r#"role="switch""#), "{html}");
    assert!(
        html.contains("Mientras esté desactivado no tiene ningún rol."),
        "{html}"
    );
}

#[test]
fn the_administrador_switch_says_whose_role_it_is() {
    let html = render(
        &at("&seccion=roles"),
        rrhh(),
        profile(UserState::Active, true),
    );
    let switch = open_tags(&html, r#"role="switch""#)[0];
    assert_eq!(
        attr(switch, "aria-label"),
        Some("Rol de Administrador de Lucía Benítez")
    );
}

#[test]
fn deactivating_reads_the_same_for_anyone() {
    let html = Owner::new().with(|| {
        let flow = DeactivateFlow::new();
        flow.open.set(true);
        view! {
            <DeactivateDialog
                profile=profile(UserState::Active, true)
                flow
                access=AccessUi::new()
                refresh=RwSignal::new(0)
            />
        }
        .to_html()
    });
    assert!(
        html.contains(
            "No va a poder ingresar a Nexo. Sus datos, marcajes y solicitudes se conservan, \
             y podés reactivar su usuario cuando quieras."
        ),
        "{html}"
    );
    assert!(!html.contains("la podés"), "{html}");
}

/// S21: deactivating takes the Administrador role, and the confirmation of
/// an administrator says so; nobody else's mentions it.
#[test]
fn deactivating_an_administrator_says_the_role_goes() {
    const ROLE_GOES: &str = "Tiene el rol de Administrador: al desactivar su usuario se le \
         quita, y si lo reactivás hay que volver a dárselo.";
    let dialog = |roles: Vec<SystemRole>| {
        Owner::new().with(move || {
            let flow = DeactivateFlow::new();
            flow.open.set(true);
            let profile = UserProfile {
                roles,
                ..profile(UserState::Active, true)
            };
            view! {
                <DeactivateDialog profile flow access=AccessUi::new() refresh=RwSignal::new(0)/>
            }
            .to_html()
        })
    };
    let html = dialog(vec![
        SystemRole::Admin,
        SystemRole::Leader,
        SystemRole::Collaborator,
    ]);
    in_order(
        &html,
        &[
            "Tiene 6 personas a cargo.",
            ROLE_GOES,
            "Revisando sus solicitudes",
        ],
    );
    let html = dialog(vec![SystemRole::Leader, SystemRole::Collaborator]);
    assert!(!html.contains("Administrador"), "{html}");
}

/// The resolver resolves nobody whose legajo is deactivated: the session
/// lookup refuses it, so such a person holds no role. The profile says so.
#[sqlx::test(migrations = "./migrations")]
async fn a_deactivated_person_has_the_roles_the_resolver_gives_nobody(pool: sqlx::PgPool) {
    use crate::auth::ssr::{create_session_row, session_user_by_token};
    use crate::auth::{AuthUser, Role};
    use crate::tenant::DEMO_ORG_ID;
    let legajo: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
             status) \
         VALUES ($1, 'Baja', 'Total', 'baja@nexo.test', '', '2024-01-01', 'inactive') \
         RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
             manager_id) \
         VALUES ($1, 'Rep', 'Orte', 'rep@nexo.test', '', '2024-01-01', $2)",
    )
    .bind(DEMO_ORG_ID)
    .bind(legajo)
    .execute(&pool)
    .await
    .unwrap();
    let account: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, 'baja@nexo.test', 'x', 'admin', $2) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(legajo)
    .fetch_one(&pool)
    .await
    .unwrap();
    // Even with a session row, it resolves to nobody: no grants at all.
    create_session_row(&pool, account, "token-de-baja")
        .await
        .unwrap();
    assert_eq!(
        session_user_by_token(&pool, "token-de-baja").await.unwrap(),
        None
    );
    let actor = AuthUser {
        id: Uuid::new_v4(),
        tenant_id: DEMO_ORG_ID,
        email: "rrhh@nexo.test".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    };
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-14T15:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let profile = super::profile::ssr::profile_at(&pool, &actor, legajo, now)
        .await
        .unwrap();
    assert_eq!(profile.row.state, UserState::Inactive);
    assert_eq!(profile.roles, Vec::<SystemRole>::new());
}

#[test]
fn the_roles_are_the_resolver_s_and_administrador_is_switched_by_hand() {
    let html = render(
        &at("&seccion=roles"),
        rrhh(),
        profile(UserState::Active, true),
    );
    in_order(
        &html,
        &[
            ">Roles y permisos</h2>",
            "Administrador",
            "Acceso completo a la consola y a todos los módulos.",
            "De sistema",
            r#"role="switch""#,
            "No asignado. Lo asignás a mano a cada persona.",
            "Líder",
            "Personas con al menos un reporte directo. Lucía tiene 6.",
            "Asignado automáticamente",
            "Mirá sus permisos en Roles y permisos",
            "Colaborador",
            "Todas las personas activas de la organización.",
            "Asignado automáticamente",
        ],
    );
    let switch = open_tags(&html, r#"role="switch""#)[0];
    assert_eq!(attr(switch, "aria-checked"), Some("false"));
    // An administrator, a legajo without account, a viewer who may not
    // change roles.
    let mut admin = profile(UserState::Active, true);
    admin.roles.push(SystemRole::Admin);
    assert_eq!(admin_switch(&admin, true), AdminSwitch::Switch { on: true });
    assert_eq!(admin_switch(&admin, false), AdminSwitch::ReadOnly);
    let html = render(&at("&seccion=roles"), rrhh(), admin);
    assert!(
        html.contains("Asignado. Lo asignás a mano a cada persona."),
        "{html}"
    );
    let mut several = profile(UserState::Active, true);
    several.account = ProfileAccount::Several(2);
    assert_eq!(admin_switch(&several, true), AdminSwitch::Several);
    let html = render(&at("&seccion=roles"), rrhh(), several);
    assert!(
        html.contains(
            "Tiene más de un usuario para ingresar: el rol de Administrador se cambia desde \
             Roles y permisos."
        ),
        "{html}"
    );
    assert!(
        !html.contains("No tiene un usuario para ingresar."),
        "{html}"
    );
    assert!(!html.contains(r#"role="switch""#), "{html}");
    let without = profile(UserState::Active, false);
    assert_eq!(admin_switch(&without, true), AdminSwitch::NoAccount);
    let html = render(&at("&seccion=roles"), rrhh(), without);
    assert!(
        html.contains("No tiene un usuario para ingresar."),
        "{html}"
    );
    assert!(!html.contains(r#"role="switch""#), "{html}");
    let html = render(
        &at("&seccion=roles"),
        Held::of([Permission::UsersView]),
        profile(UserState::Active, true),
    );
    assert!(!html.contains(r#"role="switch""#), "{html}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn deactivating_asks_once_and_lands_each_answer() {
    Owner::new().with(|| {
        let access = AccessUi::new();
        let refresh = RwSignal::new(0u64);
        let flow = DeactivateFlow::new();
        flow.open.set(true);
        assert!(flow.begin());
        assert!(!flow.begin(), "one at a time");
        // Refused (one's own legajo): the dialog stays and says why.
        let own = "No podés desactivar tu propio legajo. Pedile a otra persona de Recursos \
                   Humanos que lo haga.";
        flow.answered(access, refresh, Err(ServerFnError::new(own)));
        assert!(flow.open.get_untracked());
        assert_eq!(flow.failed.get_untracked().as_deref(), Some(own));
        assert!(!flow.busy.get_untracked());
        assert_eq!(
            (refresh.get_untracked(), access.refresh.get_untracked()),
            (0, 0)
        );
        // Done: closed, the profile and the list read again.
        assert!(flow.begin());
        assert_eq!(flow.failed.get_untracked(), None, "a new try clears it");
        flow.answered(access, refresh, Ok(2));
        assert!(!flow.open.get_untracked());
        assert!(!flow.busy.get_untracked());
        assert_eq!(
            (refresh.get_untracked(), access.refresh.get_untracked()),
            (1, 1)
        );
    });
}

#[test]
fn the_administrador_role_change_lands_each_answer() {
    Owner::new().with(|| {
        let access = AccessUi::new();
        let refresh = RwSignal::new(0u64);
        let flow = AdminFlow::new();
        assert_eq!(flow.begin(), None, "nothing asked");
        flow.change.set(Some(false));
        assert_eq!(flow.begin(), Some(false));
        assert_eq!(flow.begin(), None, "one at a time");
        // Not oneself, not the last one: the dialog stays and says why.
        for refusal in [OWN_ADMIN, LAST_ADMIN] {
            flow.answered(access, refresh, Err(ServerFnError::new(refusal)));
            assert_eq!(flow.change.get_untracked(), Some(false));
            assert_eq!(flow.failed.get_untracked().as_deref(), Some(refusal));
            assert!(!flow.busy.get_untracked());
            assert_eq!(flow.begin(), Some(false));
        }
        assert_eq!(flow.failed.get_untracked(), None, "a new try clears it");
        flow.answered(access, refresh, Ok(()));
        assert_eq!(flow.change.get_untracked(), None);
        assert!(!flow.busy.get_untracked());
        assert_eq!(
            (refresh.get_untracked(), access.refresh.get_untracked()),
            (1, 1)
        );
    });
}

#[test]
fn the_roles_of_a_legajo_follow_the_resolver_s_one_rule() {
    use crate::permissions::ssr::RoleFacts;
    use SystemRole::{Admin, Collaborator, Leader};
    let roles = |admin, legajo, leads| {
        RoleFacts {
            admin,
            legajo,
            leads,
        }
        .roles()
    };
    assert_eq!(roles(false, true, false), [Collaborator]);
    assert_eq!(roles(false, true, true), [Leader, Collaborator]);
    assert_eq!(roles(true, true, false), [Admin, Collaborator]);
    assert_eq!(roles(true, true, true), [Admin, Leader, Collaborator]);
    // Without a legajo, neither Colaborador nor Líder, whatever it leads.
    assert_eq!(roles(true, false, true), [Admin]);
    assert!(roles(false, false, true).is_empty());
}

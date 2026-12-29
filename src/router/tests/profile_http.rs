//! The user profile through HTTP (S1 and S3 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10d;
//! `design/usuarios-roles-ajustes/04-perfil-de-usuario.html`): its server
//! function with its guard and its company, the page from its URL, and its
//! edit cards posting what the legajo form posted (an untouched save
//! changes nothing, a change writes only itself, a refusal writes
//! nothing).

use super::*;
use crate::employees::profile::LoadProfile;
use crate::employees::SaveEmployee;

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGN_IN: &str = "Necesitás iniciar sesión.";
const NOT_FOUND: &str = "El legajo no existe.";

/// An admin without legajo, a real leader (with an active report) and a
/// collaborator; their sessions and the leader's legajo.
async fn people(pool: &sqlx::PgPool, app: axum::Router) -> (String, String, String, Uuid) {
    seed_user(pool, "admin@nexo.test", "admin").await;
    let leader = seed_linked_user(pool, DEMO_ORG_ID, "lider@nexo.test", "employee").await;
    let report = seed_linked_user(pool, DEMO_ORG_ID, "reporte@nexo.test", "employee").await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(leader)
        .bind(report)
        .execute(pool)
        .await
        .unwrap();
    seed_linked_user(pool, DEMO_ORG_ID, "colabora@nexo.test", "employee").await;
    (
        login(app.clone(), "admin@nexo.test").await,
        login(app.clone(), "lider@nexo.test").await,
        login(app, "colabora@nexo.test").await,
        leader,
    )
}

/// POSTs `LoadProfile` for `id`.
async fn load(app: axum::Router, id: &str, session: Option<&str>) -> (StatusCode, String) {
    let response = form_post(app, LoadProfile::PATH, &form_body(&[("id", id)]), session).await;
    let status = response.status();
    (status, body_text(response).await)
}

/// The stored row of legajo `id`.
async fn row_of(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(e)::text FROM employees e WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Every named control of the card `card` of `body`, with the value a
/// browser submits.
fn card_fields(body: &str, card: &str) -> Vec<(String, String)> {
    let marker = format!(r#"data-legajo="{card}""#);
    let at = body
        .find(&marker)
        .unwrap_or_else(|| panic!("no {card}: {body}"));
    let start = body[..at].rfind("<section").unwrap();
    let end = at + body[at..].find("</section>").unwrap();
    let html = &body[start..end];
    let mut out = Vec::new();
    for tag in open_tags(html, "<input") {
        if let Some(name) = attr(tag, "name") {
            out.push((
                name.to_owned(),
                attr(tag, "value").unwrap_or_default().to_owned(),
            ));
        }
    }
    let mut rest = html;
    while let Some(i) = rest.find("<select") {
        let block = &rest[i..i + rest[i..].find("</select>").unwrap()];
        let open = &block[..block.find('>').unwrap() + 1];
        let options = open_tags(block, "<option");
        let chosen = options
            .iter()
            .find(|tag| tag.contains(" selected"))
            .copied()
            .unwrap_or(options[0]);
        out.push((
            attr(open, "name").unwrap().to_owned(),
            attr(chosen, "value").unwrap_or_default().to_owned(),
        ));
        rest = &rest[i + block.len()..];
    }
    out
}

/// POSTs the legajo's save with `fields`.
async fn save(
    app: axum::Router,
    fields: &[(String, String)],
    session: &str,
) -> (StatusCode, String) {
    let pairs: Vec<(&str, &str)> = fields
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    let response = form_post(app, SaveEmployee::PATH, &form_body(&pairs), Some(session)).await;
    let status = response.status();
    (status, body_text(response).await)
}

fn with(fields: &[(String, String)], key: &str, value: &str) -> Vec<(String, String)> {
    let mut fields = fields.to_vec();
    fields
        .iter_mut()
        .find(|(name, _)| name == key)
        .unwrap_or_else(|| panic!("no {key}"))
        .1 = value.to_owned();
    fields
}

#[sqlx::test(migrations = "./migrations")]
async fn the_profile_is_rrhh_s_and_of_its_company(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, leader, collaborator, leader_legajo) = people(&pool, app.clone()).await;
    let id = leader_legajo.to_string();
    for (session, message) in [
        (Some(leader.as_str()), DENIED),
        (Some(collaborator.as_str()), DENIED),
        (None, SIGN_IN),
    ] {
        let (status, body) = load(app.clone(), &id, session).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        assert!(body.contains(message), "{body}");
        assert!(!body.contains("lider@nexo.test"), "{body}");
    }
    // RR.HH. reads it: the state, the account and the roles the resolver
    // gives (Líder: an active report).
    let (status, body) = load(app.clone(), &id, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let profile: crate::employees::profile::UserProfile =
        leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(profile.row.id, leader_legajo);
    assert_eq!(
        profile.row.state,
        crate::employees::users::UserState::Active
    );
    assert!(matches!(
        profile.account,
        crate::employees::profile::ProfileAccount::One(_)
    ));
    assert_eq!(
        profile.roles,
        [
            crate::permissions::SystemRole::Leader,
            crate::permissions::SystemRole::Collaborator
        ]
    );
    assert_eq!(profile.reports, 1);
    // Another company's legajo, an unknown one: not found, alike.
    let other = seed_org(&pool, "otra").await;
    let foreign = seed_linked_user(&pool, other, "ajena@otra.test", "employee").await;
    for unknown in [foreign, Uuid::new_v4()] {
        let (status, body) = load(app.clone(), &unknown.to_string(), Some(&admin)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        assert!(body.contains(NOT_FOUND), "{body}");
        assert!(!body.contains("ajena"), "{body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_profile_renders_each_section_from_its_url(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, _, _, leader) = people(&pool, app.clone()).await;
    for (query, texts) in [
        (
            "",
            vec![">Información del perfil</h2>", ">Información básica</h3>"],
        ),
        (
            "&seccion=general&editar=basica",
            vec![">Editar información básica</h3>", "Guardar cambios"],
        ),
        ("&seccion=trabajo", vec![">Puesto y equipo</h3>"]),
        (
            "&seccion=trabajo&editar=trabajo",
            vec![">Editar trabajo</h3>", "Guardar cambios"],
        ),
        (
            "&seccion=roles",
            vec![">Roles y permisos</h2>", "Colaborador"],
        ),
    ] {
        let path = format!("/admin/usuarios?perfil={leader}{query}");
        let (status, _, body) = page_get(app.clone(), &path, Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        for text in [
            r#"aria-label="Volver a Usuarios""#,
            "Acciones sobre el usuario",
        ]
        .into_iter()
        .chain(texts)
        {
            assert!(body.contains(text), "{path}: missing {text}: {body}");
        }
        assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    }
    // Another company's legajo: the refusal, nothing of it.
    let other = seed_org(&pool, "otra").await;
    let foreign = seed_linked_user(&pool, other, "ajena@otra.test", "employee").await;
    let (_, _, body) = page_get(
        app.clone(),
        &format!("/admin/usuarios?perfil={foreign}"),
        Some(&admin),
    )
    .await;
    assert!(body.contains(NOT_FOUND), "{body}");
    assert!(!body.contains("ajena@otra.test"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn each_card_saves_what_the_legajo_form_saved(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, _, _, leader) = people(&pool, app.clone()).await;
    // Its position and its sede are of the catalogues, as every legajo's
    // are since 0041 and 0046 (the seed writes only the text).
    sqlx::query(
        "WITH p AS (INSERT INTO positions (tenant_id, name) VALUES ($2, 'Cargo') RETURNING id), \
              l AS (INSERT INTO locations (tenant_id, name) VALUES ($2, 'Córdoba') RETURNING id) \
         UPDATE employees SET location = 'Córdoba', phone = '+54 351 555 0101', \
                birth_date = '1990-07-20', opening_leave_days = 8, \
                position_id = (SELECT id FROM p), location_id = (SELECT id FROM l) WHERE id = $1",
    )
    .bind(leader)
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    for (section, card) in [("general", "basica"), ("trabajo", "trabajo")] {
        let path = format!("/admin/usuarios?perfil={leader}&seccion={section}&editar={card}");
        let (_, _, body) = page_get(app.clone(), &path, Some(&admin)).await;
        let fields = card_fields(&body, card);
        // Every field of the legajo, as stored.
        for name in [
            "id",
            "input[first_name]",
            "input[last_name]",
            "input[email]",
            "input[department_id]",
            "input[manager_id]",
            "input[phone]",
            "input[hire_date]",
            "input[birth_date]",
            "opening_leave_days",
            "position_id",
            "location_id",
        ] {
            assert_eq!(
                fields.iter().filter(|(seen, _)| seen == name).count(),
                1,
                "{card}: {name}: {fields:?}"
            );
        }
        // Untouched: the row stays byte-identical.
        let before = row_of(&pool, leader).await;
        let (status, text) = save(app.clone(), &fields, &admin).await;
        assert_eq!(status, StatusCode::OK, "{card}: {text}");
        assert_eq!(row_of(&pool, leader).await, before, "{card}");
        // A refusal writes nothing.
        let (status, text) = save(
            app.clone(),
            &with(&fields, "input[first_name]", " "),
            &admin,
        )
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
        assert!(
            text.contains("Nombre y apellido son obligatorios."),
            "{text}"
        );
        assert_eq!(row_of(&pool, leader).await, before, "{card}");
    }
    // A change writes itself and nothing else.
    let path = format!("/admin/usuarios?perfil={leader}&editar=basica");
    let (_, _, body) = page_get(app.clone(), &path, Some(&admin)).await;
    let fields = card_fields(&body, "basica");
    let (status, text) = save(
        app.clone(),
        &with(&fields, "input[email]", " Lider.Nueva@Nexo.test "),
        &admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (email, location, opening): (String, Option<String>, i32) =
        sqlx::query_as("SELECT email, location, opening_leave_days FROM employees WHERE id = $1")
            .bind(leader)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (email.as_str(), location.as_deref(), opening),
        ("lider.nueva@nexo.test", Some("Córdoba"), 8)
    );
    let path = format!("/admin/usuarios?perfil={leader}&seccion=trabajo&editar=trabajo");
    let (_, _, body) = page_get(app.clone(), &path, Some(&admin)).await;
    let fields = card_fields(&body, "trabajo");
    let rosario: Uuid = sqlx::query_scalar(
        "INSERT INTO locations (tenant_id, name) VALUES ($1, 'Rosario') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let (status, text) = save(
        app.clone(),
        &with(&fields, "location_id", &rosario.to_string()),
        &admin,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (email, location, opening): (String, Option<String>, i32) =
        sqlx::query_as("SELECT email, location, opening_leave_days FROM employees WHERE id = $1")
            .bind(leader)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (email.as_str(), location.as_deref(), opening),
        ("lider.nueva@nexo.test", Some("Rosario"), 8)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_s_ver_perfil_leads_to_the_profile(pool: sqlx::PgPool) {
    // "Ver perfil" navigates to the profile's URL: the profile of the
    // URL is what the page shows, over the list.
    let app = test_router(pool.clone());
    let (admin, _, _, leader) = people(&pool, app.clone()).await;
    let (_, _, body) = page_get(
        app.clone(),
        &format!("/admin/usuarios?estado=activo&perfil={leader}&seccion=general"),
        Some(&admin),
    )
    .await;
    let back = open_tags(&body, r#"aria-label="Volver a Usuarios""#);
    assert!(!back.is_empty(), "{body}");
    assert_eq!(attr(back[0], "href"), Some("/admin/usuarios?estado=activo"));
    // Its title may take the focus, and closing it gives it back to the menu
    // of the person's row: both are where the page looks for them.
    let title = open_tags(&body, r#"id="perfil-titulo""#);
    assert_eq!(attr(title[0], "tabindex"), Some("-1"), "{}", title[0]);
    let row = body.find(&format!(r#"data-row-key="{leader}""#)).unwrap();
    let row = &body[row..row + body[row..].find("</tr>").unwrap()];
    let buttons = open_tags(row, "<button");
    assert_eq!(buttons.len(), 1, "{row}");
    assert_eq!(attr(buttons[0], "aria-haspopup"), Some("menu"));
    // Nothing asks until something is changed.
    assert!(!body.contains("Descartar cambios"), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_profile_loads_in_every_state(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    // Deactivated, with its account.
    let gone = seed_linked_user(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee").await;
    let response = form_post(
        app.clone(),
        crate::employees::DeactivateEmployee::PATH,
        &form_body(&[("id", &gone.to_string())]),
        Some(&admin),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    // "Sin ingresar": an account that never signed in.
    let pending = seed_linked_user(&pool, DEMO_ORG_ID, "pendiente@nexo.test", "employee").await;
    // No account at all.
    let alone: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Sin', 'Cuenta', 'sin.cuenta@nexo.test', '', '2026-01-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    use crate::employees::users::UserState;
    for (id, state) in [
        (gone, UserState::Inactive),
        (pending, UserState::NotSignedIn),
        (alone, UserState::Active),
    ] {
        let (status, body) = load(app.clone(), &id.to_string(), Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{state:?}: {body}");
        let profile: crate::employees::profile::UserProfile =
            leptos::serde_json::from_str(&body).unwrap();
        assert_eq!((profile.row.id, profile.row.state), (id, state));
    }
    // The page of the deactivated one: its banner, not a refusal.
    let (_, _, body) = page_get(
        app.clone(),
        &format!("/admin/usuarios?perfil={gone}"),
        Some(&admin),
    )
    .await;
    assert!(body.contains("Usuario desactivado desde el"), "{body}");
    assert!(!body.contains(NOT_FOUND), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_legajo_with_two_accounts_has_its_own_state(pool: sqlx::PgPool) {
    use crate::employees::profile::{ProfileAccount, UserProfile};
    use crate::permissions::SystemRole;
    let app = test_router(pool.clone());
    let (admin, _, _, leader) = people(&pool, app.clone()).await;
    // Nothing in the schema keeps a legajo to one account
    // (`users.employee_id` has no unique constraint): a second one.
    let hash = hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, 'lider.otra@nexo.test', $2, 'admin', $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(&hash)
    .bind(leader)
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = load(app.clone(), &leader.to_string(), Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let profile: UserProfile = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(profile.account, ProfileAccount::Several(2));
    // Its roles come from the legajo (Colaborador, Líder) and from its
    // accounts (one of them is an administrator); no account is made up.
    assert_eq!(
        profile.roles,
        [
            SystemRole::Admin,
            SystemRole::Leader,
            SystemRole::Collaborator
        ]
    );
    // No link to issue: the server issues none for it.
    assert!(!profile.row.has_account, "{body}");
    let (_, _, page) = page_get(
        app.clone(),
        &format!("/admin/usuarios?perfil={leader}&seccion=roles"),
        Some(&admin),
    )
    .await;
    assert!(
        page.contains(
            "Tiene más de un usuario para ingresar: el rol de Administrador se cambia desde \
             Roles y permisos."
        ),
        "{page}"
    );
    assert!(
        !page.contains("No tiene un usuario para ingresar."),
        "{page}"
    );
    assert!(!page.contains(r#"role="switch""#), "{page}");
    // The server says why, without "no tiene un usuario".
    for path in [
        crate::employees::access::ResetPasswordLink::PATH,
        crate::employees::access::RenewInvitation::PATH,
    ] {
        let response = form_post(
            app.clone(),
            path,
            &form_body(&[("id", &leader.to_string())]),
            Some(&admin),
        )
        .await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let text = body_text(response).await;
        assert!(
            text.contains("Esta persona tiene más de un usuario para ingresar."),
            "{text}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_profile_s_roles_are_the_resolver_s(pool: sqlx::PgPool) {
    use crate::auth::{AuthUser, Role};
    use crate::employees::profile::UserProfile;
    let app = test_router(pool.clone());
    let (admin, _, _, leader) = people(&pool, app.clone()).await;
    let (_, body) = load(app.clone(), &leader.to_string(), Some(&admin)).await;
    let profile: UserProfile = leptos::serde_json::from_str(&body).unwrap();
    let (user, email): (Uuid, String) =
        sqlx::query_as("SELECT id, email FROM users WHERE employee_id = $1")
            .bind(leader)
            .fetch_one(&pool)
            .await
            .unwrap();
    let resolved = crate::permissions::ssr::resolve(
        &pool,
        &AuthUser {
            id: user,
            tenant_id: DEMO_ORG_ID,
            email,
            role: Role::Employee,
            employee_id: Some(leader),
            employee_full_name: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(profile.roles, resolved.roles());
}

#[sqlx::test(migrations = "./migrations")]
async fn without_one_account_the_roles_are_still_the_resolver_s(pool: sqlx::PgPool) {
    use crate::auth::{AuthUser, Role};
    use crate::employees::profile::{ProfileAccount, UserProfile};
    use crate::permissions::SystemRole::{Admin, Collaborator, Leader};
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let legajo = |email: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
                 VALUES ($1, 'Sin', 'Cuenta', $2, '', '2026-01-01') RETURNING id",
            )
            .bind(DEMO_ORG_ID)
            .bind(email)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let report_of = |manager: Uuid, email: &'static str, status: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO employees (tenant_id, first_name, last_name, email, position, \
                     hire_date, manager_id, status) \
                 VALUES ($1, 'Rep', 'Orte', $2, '', '2026-01-01', $3, $4)",
            )
            .bind(DEMO_ORG_ID)
            .bind(email)
            .bind(manager)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    let account = |person: Uuid, email: &'static str, role: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
                 VALUES ($1, $2, 'x', $3, $4)",
            )
            .bind(DEMO_ORG_ID)
            .bind(email)
            .bind(role)
            .bind(person)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    // No account, no report; no account, an active report; no account, only
    // an inactive report.
    let plain = legajo("plain@nexo.test").await;
    let leading = legajo("leading@nexo.test").await;
    report_of(leading, "r1@nexo.test", "active").await;
    let lapsed = legajo("lapsed@nexo.test").await;
    report_of(lapsed, "r2@nexo.test", "inactive").await;
    // Several accounts: none an administrator (one with the legacy
    // 'leader' value), and one of them an administrator.
    let several = legajo("several@nexo.test").await;
    account(several, "several.a@nexo.test", "employee").await;
    account(several, "several.b@nexo.test", "leader").await;
    let several_admin = legajo("several.admin@nexo.test").await;
    report_of(several_admin, "r3@nexo.test", "active").await;
    account(several_admin, "sa.a@nexo.test", "employee").await;
    account(several_admin, "sa.b@nexo.test", "admin").await;

    for (person, accounts, stored, expected) in [
        (
            plain,
            ProfileAccount::None,
            Role::Employee,
            vec![Collaborator],
        ),
        (
            leading,
            ProfileAccount::None,
            Role::Employee,
            vec![Leader, Collaborator],
        ),
        (
            lapsed,
            ProfileAccount::None,
            Role::Employee,
            vec![Collaborator],
        ),
        (
            several,
            ProfileAccount::Several(2),
            Role::Employee,
            vec![Collaborator],
        ),
        (
            several_admin,
            ProfileAccount::Several(2),
            Role::Admin,
            vec![Admin, Leader, Collaborator],
        ),
    ] {
        let (status, body) = load(app.clone(), &person.to_string(), Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let profile: UserProfile = leptos::serde_json::from_str(&body).unwrap();
        assert_eq!(profile.account, accounts, "{person}");
        assert_eq!(profile.roles, expected, "{person}");
        // What the resolver gives any account of that legajo with that
        // stored role (an id of no account: test only).
        let resolved = crate::permissions::ssr::resolve(
            &pool,
            &AuthUser {
                id: Uuid::new_v4(),
                tenant_id: DEMO_ORG_ID,
                email: String::new(),
                role: stored,
                employee_id: Some(person),
                employee_full_name: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(profile.roles, resolved.roles(), "{person}");
    }
}

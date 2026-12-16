//! The roles screen of the admin console through HTTP (S8, S9, S13 and
//! S14 of `odd/tasks/usuarios-roles-ajustes.md`, T8): the page and every
//! state of its URL per role, and its server functions per role and per
//! company, with a save that round-trips and leaves its record. The rules
//! themselves are proven on the database in `crate::permissions::tests`
//! and `crate::permissions::screen_tests`.

use super::*;
use crate::permissions::editor::{NOT_ENFORCED, NOT_YOURSELF};
use crate::permissions::page::PAGE_HREF;
use crate::permissions::roles::{
    AddAdministrator, AdminCandidates, RemoveAdministrator, RoleMembers, RolePeople,
    RolePermissions, RolesOverview, SaveRolePermissions, ADMIN_FIXED, OWN_ADMIN, USER_NOT_FOUND,
};
use crate::permissions::{Permission, SystemRole};

/// POSTs a roles server function as the page does (JSON).
async fn call(
    app: axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/json");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .oneshot(builder.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

/// The id of the account `email`.
async fn user_id(pool: &sqlx::PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The stored role of the account `email`.
async fn stored_role(pool: &sqlx::PgPool, email: &str) -> String {
    sqlx::query_scalar("SELECT role FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Every grant and recorded change of `tenant`.
async fn written(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'grant', role, permission) FROM role_permissions \
         WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'change', changed_by, role, action, permission, \
                                    member_id) FROM role_changes WHERE tenant_id = $1 \
         ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every state of the page's URL.
const ROLE_STATES: [&str; 11] = [
    "/admin/roles",
    "/admin/roles?ver=lider&tab=asignacion",
    "/admin/roles?ver=lider&tab=permisos",
    "/admin/roles?ver=administrador&tab=asignacion",
    "/admin/roles?editar=lider&tab=info",
    "/admin/roles?editar=lider&tab=asignacion",
    "/admin/roles?editar=administrador&tab=asignacion",
    "/admin/roles?editar=administrador&tab=permisos",
    "/admin/roles?editar=lider&tab=permisos",
    "/admin/roles?editar=lider&tab=permisos&elegir=turnos",
    "/admin/roles?editar=colaborador&tab=permisos",
];

#[sqlx::test(migrations = "./migrations")]
async fn the_roles_page_is_for_rrhh_only_in_every_state(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let app = test_router(pool.clone());

    for path in ROLE_STATES {
        let (status, location, _) = page_get(app.clone(), path, None).await;
        assert_eq!(
            (status, location.as_deref()),
            (StatusCode::FOUND, Some("/acceso")),
            "{path}"
        );
    }
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        for path in ROLE_STATES {
            let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
            assert_eq!(status, StatusCode::OK, "{email} {path}");
            assert!(denied_notice(&body).is_some(), "{email} {path}: {body}");
            assert!(!body.contains(ADMIN_SHELL_MARKER), "{email} {path}");
            assert!(!body.contains("De sistema"), "{email} {path}");
        }
    }

    let session = login(app.clone(), admin).await;
    for path in ROLE_STATES {
        let (status, _, body) = page_get(app.clone(), path, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(body.matches(ADMIN_SHELL_MARKER).count(), 1, "{path}");
        assert!(denied_notice(&body).is_none(), "{path}: {body}");
        assert_eq!(body.matches("<h1").count(), 1, "{path}: one title");
        assert_eq!(
            nesting_violations(&body),
            Vec::<String>::new(),
            "{path}: the browser would rewrite this markup"
        );
        // The entry of the sidebar is the current one.
        let current = open_tags(sidebar(&body), r#"aria-current="page""#);
        assert_eq!(attr(current[0], "href"), Some(PAGE_HREF), "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn each_state_shows_what_its_artboard_shows(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;
    let page = |path: &'static str| {
        let app = app.clone();
        let session = session.clone();
        async move { page_get(app, path, Some(&session)).await.2 }
    };

    // The list: the three roles, how each is assigned, nobody changed them.
    let body = page("/admin/roles").await;
    for text in [
        ">Roles y permisos</h1>",
        ">Administrador</a>",
        ">Líder</a>",
        ">Colaborador</a>",
        "Manual",
        "Automática",
        "Sin cambios",
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    assert!(!body.contains(r#"role="dialog""#), "{body}");

    // The drawer of a role, over the list.
    let body = page("/admin/roles?ver=lider&tab=asignacion").await;
    assert!(body.contains(">Roles y permisos</h1>"), "{body}");
    assert!(body.contains(">Detalle del rol Líder</h2>"), "{body}");
    assert!(
        body.contains("Personas con al menos un reporte directo"),
        "{body}"
    );
    let body = page("/admin/roles?ver=lider&tab=permisos").await;
    assert!(
        body.contains("permisos sobre sus reportes directos."),
        "{body}"
    );
    let body = page("/admin/roles?ver=administrador&tab=asignacion").await;
    assert!(body.contains("admin@nexo.test"), "{body}");
    assert!(body.contains(">Vos<"), "{body}");

    // The editor replaces the list.
    let body = page("/admin/roles?editar=lider&tab=info").await;
    assert!(body.contains(">Líder</h1>"), "{body}");
    assert!(!body.contains(">Roles y permisos</h1>"), "{body}");
    assert!(body.contains(">Información básica</h2>"), "{body}");
    let body = page("/admin/roles?editar=administrador&tab=asignacion").await;
    assert!(body.contains("Agregar administrador"), "{body}");
    assert!(body.contains(NOT_YOURSELF), "{body}");
    let body = page("/admin/roles?editar=lider&tab=permisos").await;
    assert_eq!(
        body.contains(NOT_ENFORCED),
        !SystemRole::Leader.applied(),
        "{body}"
    );
    for text in ["Específicos", "Reportes directos", "Guardar cambios"] {
        assert!(body.contains(text), "{text}: {body}");
    }
    assert!(!body.contains("indirectos"), "{body}");
    let body = page("/admin/roles?editar=lider&tab=permisos&elegir=turnos").await;
    assert!(body.contains(">Permisos sobre el equipo</h2>"), "{body}");
    assert!(body.contains(">Asistencia: Turnos</h3>"), "{body}");
    let body = page("/admin/roles?editar=colaborador&tab=permisos").await;
    assert!(body.contains("Generales"), "{body}");
    // Its legajo is always on: checked, disabled, with why.
    let body = page("/admin/roles?editar=colaborador&tab=permisos&elegir=usuarios").await;
    assert!(
        body.contains(crate::permissions::catalogue::LEGAJO_FLOOR),
        "{body}"
    );
    assert!(body.contains(r#"data-roles="fijo""#), "{body}");
    let body = page("/admin/roles?editar=colaborador&tab=permisos").await;
    // The notice only where a permission of the role is not applied yet.
    assert_eq!(
        body.contains(NOT_ENFORCED),
        !SystemRole::Collaborator.applied(),
        "{body}"
    );
    // Administrador's permissions: all of them, nothing to save.
    let body = page("/admin/roles?editar=administrador&tab=permisos").await;
    assert!(
        body.contains("Tiene todos los permisos de todos los módulos"),
        "{body}"
    );
    assert!(!body.contains("Guardar cambios"), "{body}");
    assert!(!body.contains(NOT_ENFORCED), "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_roles_functions_answer_rrhh_of_its_company_only(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let leader_id = user_id(&pool, leader).await;
    let calls = [
        (RolePermissions::PATH, r#"{"role":"Leader"}"#.to_owned()),
        (
            SaveRolePermissions::PATH,
            r#"{"role":"Leader","keys":[]}"#.to_owned(),
        ),
        (RoleMembers::PATH, "{}".to_owned()),
        (RolesOverview::PATH, "{}".to_owned()),
        (RolePeople::PATH, r#"{"role":"Collaborator"}"#.to_owned()),
        (AdminCandidates::PATH, r#"{"search":""}"#.to_owned()),
        (
            AddAdministrator::PATH,
            format!(r#"{{"user":"{leader_id}"}}"#),
        ),
        (
            RemoveAdministrator::PATH,
            format!(r#"{{"user":"{leader_id}"}}"#),
        ),
    ];
    let before = written(&pool, DEMO_ORG_ID).await;

    // Signed out, a leader and an employee: refused, nothing written.
    for (path, body) in &calls {
        let (status, text) = call(app.clone(), path, body, None).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        assert!(text.contains("Necesitás iniciar sesión."), "{path}: {text}");
    }
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        for (path, body) in &calls {
            let (status, text) = call(app.clone(), path, body, Some(&session)).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email} {path}");
            assert!(text.contains(DENIED), "{email} {path}: {text}");
        }
    }
    assert_eq!(written(&pool, DEMO_ORG_ID).await, before);
    assert_eq!(stored_role(&pool, leader).await, "leader");

    // Another company's RR.HH.: never this company's people.
    let theirs = login(app.clone(), "admin@otra.test").await;
    let (status, text) = call(
        app.clone(),
        AdminCandidates::PATH,
        r#"{"search":""}"#,
        Some(&theirs),
    )
    .await;
    assert_eq!((status, text.as_str()), (StatusCode::OK, "[]"));
    let (_, text) = call(
        app.clone(),
        RolePeople::PATH,
        r#"{"role":"Admin"}"#,
        Some(&theirs),
    )
    .await;
    assert!(text.contains("admin@otra.test"), "{text}");
    assert!(!text.contains("nexo.test"), "{text}");
    let add_leader = format!(r#"{{"user":"{leader_id}"}}"#);
    let (status, text) = call(
        app.clone(),
        AddAdministrator::PATH,
        &add_leader,
        Some(&theirs),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(USER_NOT_FOUND), "{text}");
    assert_eq!(stored_role(&pool, leader).await, "leader");
    assert_eq!(written(&pool, DEMO_ORG_ID).await, before);

    // RR.HH. of the company: a save round-trips and leaves its record.
    let session = login(app.clone(), admin).await;
    let keys: Vec<String> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader) && *p != Permission::SchedulePublish)
        .map(|p| format!(r#""{}""#, p.key()))
        .collect();
    let save = format!(r#"{{"role":"Leader","keys":[{}]}}"#, keys.join(","));
    let (status, text) = call(
        app.clone(),
        SaveRolePermissions::PATH,
        &save,
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(
        text.contains(r#"{"permission":"SchedulePublish","granted":false}"#),
        "{text}"
    );
    let (_, text) = call(
        app.clone(),
        RolePermissions::PATH,
        r#"{"role":"Leader"}"#,
        Some(&session),
    )
    .await;
    assert!(
        text.contains(r#"{"permission":"SchedulePublish","granted":false}"#),
        "read again: {text}"
    );
    let admin_id = user_id(&pool, admin).await;
    let changes: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT changed_by, role, action, permission FROM role_changes WHERE tenant_id = $1",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        changes,
        vec![(
            admin_id,
            "leader".to_owned(),
            "revoke".to_owned(),
            Some("turnos.publicar".to_owned())
        )]
    );
    // The list shows it as Líder's last change, by who made it.
    let (_, text) = call(app.clone(), RolesOverview::PATH, "{}", Some(&session)).await;
    assert!(text.contains(r#""by":"admin@nexo.test""#), "{text}");
    let body = page_get(app.clone(), PAGE_HREF, Some(&session)).await.2;
    assert!(body.contains("admin@nexo.test"), "{body}");

    // Refused as they come, writing nothing: a key the role may not hold,
    // one that does not exist, and Administrador's permissions.
    let after = written(&pool, DEMO_ORG_ID).await;
    for (body, refusal) in [
        (
            r#"{"role":"Collaborator","keys":["control_horario.decidir_correcciones"]}"#,
            "Colaborador no puede tener el permiso «Decidir pedidos de corrección».",
        ),
        (
            r#"{"role":"Leader","keys":["vacaciones.inventado"]}"#,
            "No existe el permiso «vacaciones.inventado».",
        ),
        (r#"{"role":"Admin","keys":[]}"#, ADMIN_FIXED),
    ] {
        let (status, text) =
            call(app.clone(), SaveRolePermissions::PATH, body, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        assert!(text.contains(refusal), "{body}: {text}");
    }
    assert_eq!(written(&pool, DEMO_ORG_ID).await, after);
}

#[sqlx::test(migrations = "./migrations")]
async fn administrators_are_added_and_removed_but_never_oneself(pool: sqlx::PgPool) {
    let [admin, ..] = seed_roles(&pool).await;
    seed_linked_user(&pool, DEMO_ORG_ID, "nueva@nexo.test", "employee").await;
    let inactive = seed_linked_user(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee").await;
    set_legajo_status(&pool, inactive, "inactive").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;

    // The search offers the active person with an account, not the
    // inactive one nor the accounts without a legajo.
    let (status, text) = call(
        app.clone(),
        AdminCandidates::PATH,
        r#"{"search":"nexo"}"#,
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("nueva@nexo.test"), "{text}");
    for absent in ["baja@nexo.test", "lider@nexo.test", "colabora@nexo.test"] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }

    let new_id = user_id(&pool, "nueva@nexo.test").await;
    let body = format!(r#"{{"user":"{new_id}"}}"#);
    let (status, text) = call(app.clone(), AddAdministrator::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(stored_role(&pool, "nueva@nexo.test").await, "admin");
    let (_, text) = call(
        app.clone(),
        RolePeople::PATH,
        r#"{"role":"Admin"}"#,
        Some(&session),
    )
    .await;
    assert!(text.contains(r#""total":2"#), "{text}");

    // Never oneself.
    let own = format!(r#"{{"user":"{}"}}"#, user_id(&pool, admin).await);
    let (status, text) = call(app.clone(), RemoveAdministrator::PATH, &own, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(OWN_ADMIN), "{text}");
    assert_eq!(stored_role(&pool, admin).await, "admin");

    let (status, text) = call(
        app.clone(),
        RemoveAdministrator::PATH,
        &body,
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(stored_role(&pool, "nueva@nexo.test").await, "employee");
}

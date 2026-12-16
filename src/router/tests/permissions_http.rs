//! Rule 7 of T9 (`odd/tasks/usuarios-roles-ajustes.md`) through HTTP: a
//! permission Colaborador loses in the roles screen disappears from what
//! the server renders for a collaborator (the navigation, the part of the
//! page, the control), and comes back when it is granted again. The
//! refusals of the server functions themselves are pinned per situation in
//! `crate::permissions::characterization_tests`.

use super::*;
use crate::permissions::roles::SaveRolePermissions;
use crate::permissions::{Permission, SystemRole};
use crate::test_support::sidebar;

/// Saves Colaborador's permissions as the roles screen does (JSON).
async fn save_collaborator(app: axum::Router, session: &str, granted: &[Permission]) {
    let keys: Vec<String> = granted
        .iter()
        .map(|permission| format!("\"{}\"", Permission::key(*permission)))
        .collect();
    let body = format!(r#"{{"role":"Collaborator","keys":[{}]}}"#, keys.join(","));
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(SaveRolePermissions::PATH)
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("nexo_session={session}"))
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

/// A collaborator of the demo company with a legajo (and a post on the
/// Muro to react to).
async fn seed_collaborator(pool: &sqlx::PgPool, email: &str) {
    seed_user(pool, email, "employee").await;
    let legajo: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', $2, 'Analista', '2024-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
        .bind(legajo)
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO posts (tenant_id, author_id, kind, body) VALUES ($1, $2, 'post', 'Hola')",
    )
    .bind(DEMO_ORG_ID)
    .bind(legajo)
    .execute(pool)
    .await
    .unwrap();
}

/// Whether the page shows what the permission offers.
fn offers(body: &str, marker: &str) -> bool {
    match marker {
        // The quick punch of the top bar, in any of its states.
        "punch" => body.contains("data-punch=") || body.contains("Iniciar jornada"),
        href if href.starts_with("/panel/") => sidebar(body).contains(&format!(r#"href="{href}""#)),
        text => body.contains(text),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_revoked_permission_leaves_the_collaborators_screens_until_granted_back(
    pool: sqlx::PgPool,
) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    seed_collaborator(&pool, "ana@nexo.test").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let defaults: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Collaborator))
        .collect();

    // (permission, page, what it offers there)
    for (permission, path, marker) in [
        (Permission::WallView, "/panel/legajo", "/panel/muro"),
        (Permission::NewsView, "/panel/legajo", "/panel/noticias"),
        (
            Permission::WallPost,
            "/panel/muro",
            r#"data-muro="composer""#,
        ),
        (Permission::WallReact, "/panel/muro", ">Comentar<"),
        (
            Permission::Celebrations,
            "/panel/muro",
            r#"data-muro="celebraciones""#,
        ),
        (
            Permission::Celebrations,
            "/panel/legajo",
            "/panel/celebraciones",
        ),
        (
            Permission::RecognitionsView,
            "/panel/legajo",
            "/panel/reconocimientos",
        ),
        (
            Permission::Recognize,
            "/panel/reconocimientos",
            "Reconocer a alguien",
        ),
        (Permission::Redeem, "/panel/legajo", "/panel/canjes"),
        (Permission::Redeem, "/panel/canjes", "Solicitar canje"),
        (
            Permission::LeaveRequestOwn,
            "/panel/vacaciones",
            "Mis solicitudes",
        ),
        (Permission::LeaveArea, "/panel/vacaciones", ">Calendario<"),
        (Permission::Clock, "/panel/legajo", "punch"),
        (
            Permission::ClockHistory,
            "/panel/asistencia",
            "Historial de marcajes",
        ),
        (
            Permission::TimeControlAsk,
            "/panel/asistencia",
            "Solicitudes de corrección",
        ),
        (Permission::ScheduleOwn, "/panel/legajo", "/panel/turnos"),
        (Permission::OrgChart, "/panel/legajo", "/panel/organigrama"),
    ] {
        let page = || {
            let app = app.clone();
            let ana = ana.clone();
            async move {
                let (status, _, body) = page_get(app, path, Some(&ana)).await;
                assert_eq!(status, StatusCode::OK, "{path}");
                body
            }
        };
        let key = Permission::key(permission);
        assert!(offers(&page().await, marker), "{key}: {path} {marker}");
        let rest: Vec<Permission> = defaults
            .iter()
            .copied()
            .filter(|p| *p != permission)
            .collect();
        save_collaborator(app.clone(), &admin, &rest).await;
        assert!(
            !offers(&page().await, marker),
            "{key} revoked: {path} {marker}"
        );
        save_collaborator(app.clone(), &admin, &defaults).await;
        assert!(offers(&page().await, marker), "{key} back: {path} {marker}");
    }

    // Without both of its permissions, Vacaciones says why.
    let rest: Vec<Permission> = defaults
        .iter()
        .copied()
        .filter(|p| !matches!(p, Permission::LeaveRequestOwn | Permission::LeaveArea))
        .collect();
    save_collaborator(app.clone(), &admin, &rest).await;
    let (_, _, body) = page_get(app.clone(), "/panel/vacaciones", Some(&ana)).await;
    assert!(
        body.contains("No tenés permisos para esta acción."),
        "{body}"
    );
    assert!(!offers(&body, "/panel/vacaciones"), "{body}");
}

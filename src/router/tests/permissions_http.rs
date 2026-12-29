//! Rule 7 of T9 (`odd/tasks/usuarios-roles-ajustes.md`) through HTTP: a
//! permission Colaborador loses in the roles screen disappears from what
//! the server renders for a collaborator (the navigation, the part of the
//! page, the control), the server functions behind those controls refuse
//! it, and it comes back when it is granted again. The refusals of the
//! server functions themselves are also pinned per situation in
//! `crate::permissions::characterization_tests`.

use super::*;
use crate::attendance::clock::{AttendanceMonth, ClockState};
use crate::comms::{NewsFeed, ToggleReaction, WallFeed};
use crate::control_horario::requests::MyRequests;
use crate::culture::{CompanyValues, MyPoints, RecognizableEmployees, UpcomingCelebrations};
use crate::leaves::MyLeaveRequests;
use crate::orgchart::OrgChart;
use crate::permissions::roles::{SaveRolePermissions, DENIED};
use crate::permissions::{Permission, SystemRole};
use crate::segments::audience::AudienceOptions;
use crate::test_support::sidebar;
use crate::turnos::assignment::ScheduleWeek;
use crate::vacaciones::absences::AreaAbsences;

/// Saves Colaborador's permissions as the roles screen does (JSON).
pub(super) async fn save_collaborator(app: axum::Router, session: &str, granted: &[Permission]) {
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

    // (permission, page, what it offers there, the server function behind
    // it and the form body it takes)
    for (permission, path, marker, endpoint, call_body) in [
        (
            Permission::WallView,
            "/panel/legajo",
            "/panel/muro",
            WallFeed::PATH,
            "",
        ),
        (
            Permission::NewsView,
            "/panel/legajo",
            "/panel/noticias",
            NewsFeed::PATH,
            "",
        ),
        (
            Permission::WallPost,
            "/panel/muro",
            r#"data-muro="composer""#,
            AudienceOptions::PATH,
            "",
        ),
        (
            Permission::WallReact,
            "/panel/muro",
            ">Comentar<",
            ToggleReaction::PATH,
            "post_id=no-existe&kind=like",
        ),
        (
            Permission::Celebrations,
            "/panel/muro",
            r#"data-muro="celebraciones""#,
            UpcomingCelebrations::PATH,
            "",
        ),
        (
            Permission::Celebrations,
            "/panel/legajo",
            "/panel/celebraciones",
            UpcomingCelebrations::PATH,
            "",
        ),
        (
            Permission::RecognitionsView,
            "/panel/legajo",
            "/panel/reconocimientos",
            CompanyValues::PATH,
            "",
        ),
        (
            Permission::Recognize,
            "/panel/reconocimientos",
            "Reconocer a alguien",
            RecognizableEmployees::PATH,
            "",
        ),
        (
            Permission::Redeem,
            "/panel/legajo",
            "/panel/canjes",
            MyPoints::PATH,
            "",
        ),
        (
            Permission::Redeem,
            "/panel/canjes",
            "Solicitar canje",
            MyPoints::PATH,
            "",
        ),
        (
            Permission::LeaveRequestOwn,
            "/panel/vacaciones",
            "Mis solicitudes",
            MyLeaveRequests::PATH,
            "",
        ),
        (
            Permission::LeaveArea,
            "/panel/vacaciones",
            ">Calendario<",
            AreaAbsences::PATH,
            "month=",
        ),
        (
            Permission::Clock,
            "/panel/legajo",
            "punch",
            ClockState::PATH,
            "",
        ),
        (
            Permission::ClockHistory,
            "/panel/asistencia",
            "Historial de marcajes",
            AttendanceMonth::PATH,
            "month=",
        ),
        (
            Permission::TimeControlAsk,
            "/panel/asistencia",
            "Solicitudes de corrección",
            MyRequests::PATH,
            "",
        ),
        (
            Permission::ScheduleOwn,
            "/panel/legajo",
            "/panel/turnos",
            ScheduleWeek::PATH,
            "start_date=",
        ),
        (
            Permission::OrgChart,
            "/panel/legajo",
            "/panel/organigrama",
            OrgChart::PATH,
            "",
        ),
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
        // The server function behind the control refuses it too.
        let response = form_post(app.clone(), endpoint, call_body, Some(&ana)).await;
        assert_eq!(
            response.status(),
            StatusCode::INTERNAL_SERVER_ERROR,
            "{key} revoked: {endpoint}"
        );
        let text = body_text(response).await;
        assert!(text.contains(DENIED), "{key} revoked: {endpoint}: {text}");
        save_collaborator(app.clone(), &admin, &defaults).await;
        assert!(offers(&page().await, marker), "{key} back: {path} {marker}");
    }

    // Revoking the Muro read refuses the wall feed, and the page still
    // renders its other sections beside the feed's error.
    let rest: Vec<Permission> = defaults
        .iter()
        .copied()
        .filter(|p| *p != Permission::WallView)
        .collect();
    save_collaborator(app.clone(), &admin, &rest).await;
    let (_, _, body) = page_get(app.clone(), "/panel/muro", Some(&ana)).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(body.contains(r#"data-muro="composer""#), "{body}");
    assert!(body.contains(r#"data-muro="celebraciones""#), "{body}");
    save_collaborator(app.clone(), &admin, &defaults).await;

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

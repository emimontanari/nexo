//! Rule 4 of the second part of T9 (`odd/tasks/usuarios-roles-ajustes.md`)
//! through HTTP: a permission Líder loses in the roles screen disappears
//! from what the server renders for a leader (the navigation, the part of
//! the page, the control) and the server function behind it refuses it
//! with the module's message (or, for a read of the team, stops answering
//! the report), and both come back when it is granted again. The leader is
//! stored as `'employee'`: what makes them Líder is their active direct
//! report ((b) of `crate::permissions`). The refusals per situation are
//! pinned in `crate::permissions::characterization_tests`.

use super::*;
use crate::control_horario::corrections::OpenDay;
use crate::control_horario::export::EXPORT_PATH;
use crate::control_horario::filters::{PAGE_HREF, SHEET_HREF};
use crate::control_horario::requests::Approvals;
use crate::control_horario::TimeControl;
use crate::leaves::annul::AnnulLeave;
use crate::leaves::DecideLeave;
use crate::permissions::roles::{SaveRolePermissions, DENIED};
use crate::permissions::{Permission, SystemRole};
use crate::test_support::sidebar;
use crate::turnos::assignment::{AssignRestDay, PublishSchedule, ScheduleWeek};
use crate::turnos::server::AdminShiftTemplates;
use crate::vacaciones::team::{CreateLeaveRequestFor, TeamLeaveBalances, TeamRequestsCsv};

/// Saves Líder's permissions as the roles screen does (JSON).
async fn save_leader(app: axum::Router, session: &str, granted: &[Permission]) {
    let keys: Vec<String> = granted
        .iter()
        .map(|permission| format!("\"{}\"", Permission::key(*permission)))
        .collect();
    let body = format!(r#"{{"role":"Leader","keys":[{}]}}"#, keys.join(","));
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

/// A legajo of the demo company (`manager` its direct leader), linked to
/// the account `email` when there is one.
async fn legajo(
    pool: &sqlx::PgPool,
    first_name: &str,
    email: &str,
    manager: Option<Uuid>,
    account: bool,
) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, hire_date, manager_id) \
         VALUES ($1, $2, 'Prueba', $3, 'Analista', '2024-03-01', $4) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first_name)
    .bind(email)
    .bind(manager)
    .fetch_one(pool)
    .await
    .unwrap();
    if account {
        seed_user(pool, email, "employee").await;
        sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
            .bind(id)
            .bind(email)
            .execute(pool)
            .await
            .unwrap();
    }
    id
}

/// What the server function behind a control answers while revoked.
enum Refused {
    /// It refuses with the module's message.
    Denied,
    /// It answers, without the report (a read of the team).
    Without,
}

/// How the server function (or route) behind a control is called.
#[derive(Clone)]
enum Endpoint {
    /// A server function with a form body.
    Form(&'static str, String),
    /// A server function with a JSON body.
    Json(&'static str, String),
    /// A plain GET route.
    Get(String),
}

impl Endpoint {
    /// Where it is.
    fn path(&self) -> &str {
        match self {
            Endpoint::Form(path, _) | Endpoint::Json(path, _) => path,
            Endpoint::Get(path) => path,
        }
    }

    /// Calls it as `session`: the status and the text of the answer.
    async fn call(&self, app: axum::Router, session: &str) -> (StatusCode, String) {
        let (method, content_type, body) = match self {
            Endpoint::Form(_, body) => ("POST", "application/x-www-form-urlencoded", body.clone()),
            Endpoint::Json(_, body) => ("POST", "application/json", body.clone()),
            Endpoint::Get(_) => ("GET", "text/plain", String::new()),
        };
        let request = Request::builder()
            .method(method)
            .uri(self.path())
            .header(CONTENT_TYPE, content_type)
            .header(COOKIE, format!("nexo_session={session}"))
            .body(Body::from(body))
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        (response.status(), body_text(response).await)
    }
}

/// One permission: the page, what it offers there (`None`: nothing the
/// server renders), the server function behind it and what it answers
/// while revoked.
struct Case {
    permission: Permission,
    path: String,
    marker: Option<&'static str>,
    /// What the page shows only while the permission is revoked (a control
    /// disabled, a part gone): the other side of `marker`.
    revoked_marker: Option<&'static str>,
    endpoint: Endpoint,
    refused: Refused,
}

/// The answer of the server function while the permission is held: never
/// the permission error (a call with a made-up form may still be refused
/// for the form), and a read of the team answers.
fn granted(refused: &Refused, status: StatusCode, text: &str, what: &str) {
    assert!(!text.contains(DENIED), "{what}: {status} {text}");
    if matches!(refused, Refused::Without) {
        assert_eq!(status, StatusCode::OK, "{what}: {text}");
    }
}

/// Whether the page shows what the permission offers.
fn offers(body: &str, marker: &str) -> bool {
    match marker {
        href if href.starts_with("/panel/") => sidebar(body).contains(&format!(r#"href="{href}""#)),
        text => body.contains(text),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_revoked_leader_permission_leaves_the_leaders_screens_until_granted_back(
    pool: sqlx::PgPool,
) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let lead = legajo(&pool, "Lidia", "lidia@nexo.test", None, true).await;
    let report = legajo(&pool, "Renata", "renata@nexo.test", Some(lead), false).await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let lidia = login(app.clone(), "lidia@nexo.test").await;
    let defaults: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader))
        .collect();
    let rest_day = format!("input[employee_ids][0]={report}&input[date]=2026-12-11");
    // A pending request of the report, to decide and to try to annul.
    let leave: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
         SELECT $1, $2, id, '2030-05-06', '2030-05-07', 'pending' FROM leave_types \
         WHERE tenant_id = $1 AND code = 'vacaciones' RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(report)
    .fetch_one(&pool)
    .await
    .unwrap();

    let cases = vec![
        Case {
            permission: Permission::ScheduleTeam,
            path: "/panel/turnos".into(),
            marker: Some(r#"data-turnos="conflictos""#),
            revoked_marker: None,
            endpoint: Endpoint::Form(ScheduleWeek::PATH, "start_date=".into()),
            refused: Refused::Without,
        },
        Case {
            permission: Permission::ScheduleAssign,
            path: "/panel/turnos".into(),
            marker: Some(r#"aria-label="Asignar""#),
            revoked_marker: None,
            endpoint: Endpoint::Form(AssignRestDay::PATH, rest_day.clone()),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::SchedulePublish,
            path: "/panel/turnos".into(),
            marker: Some(r#"data-turnos="publicar""#),
            revoked_marker: None,
            endpoint: Endpoint::Form(PublishSchedule::PATH, String::new()),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::ShiftCatalogView,
            path: "/panel/turnos".into(),
            marker: None,
            revoked_marker: None,
            endpoint: Endpoint::Form(AdminShiftTemplates::PATH, String::new()),
            refused: Refused::Denied,
        },
        // Control horario (step 4).
        Case {
            permission: Permission::TimeControlTeam,
            path: PAGE_HREF.into(),
            marker: Some(r#"data-control="tabla""#),
            revoked_marker: None,
            endpoint: Endpoint::Json(TimeControl::PATH, r#"{"input":{}}"#.into()),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::TimeControlExport,
            path: PAGE_HREF.into(),
            marker: Some(r#"aria-label="Descargar reporte""#),
            revoked_marker: None,
            endpoint: Endpoint::Get(EXPORT_PATH.into()),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::TimeControlCorrect,
            path: format!("{SHEET_HREF}?persona={report}"),
            marker: Some(r#"aria-label="Abrir el "#),
            revoked_marker: None,
            endpoint: Endpoint::Json(
                OpenDay::PATH,
                format!(r#"{{"day":{{"employee":"{report}","date":"2026-12-10"}}}}"#),
            ),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::TimeControlDecide,
            path: PAGE_HREF.into(),
            marker: Some(r#"href="/panel/control-horario/aprobaciones""#),
            revoked_marker: None,
            endpoint: Endpoint::Form(Approvals::PATH, String::new()),
            refused: Refused::Denied,
        },
        // Vacaciones (step 5).
        Case {
            permission: Permission::LeaveTeam,
            path: "/panel/aprobaciones".into(),
            marker: Some("tab=saldos"),
            revoked_marker: None,
            endpoint: Endpoint::Form(TeamLeaveBalances::PATH, String::new()),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::LeaveTeamExport,
            path: "/panel/aprobaciones".into(),
            marker: Some(">Descargar CSV<"),
            revoked_marker: None,
            endpoint: Endpoint::Form(TeamRequestsCsv::PATH, "query[search]=".into()),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::LeaveDecide,
            path: "/panel/aprobaciones".into(),
            marker: None,
            revoked_marker: Some(r#"title="No se puede decidir esta solicitud""#),
            endpoint: Endpoint::Form(DecideLeave::PATH, format!("id={leave}&approve=false")),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::LeaveAnnul,
            path: "/panel/aprobaciones".into(),
            marker: None,
            revoked_marker: None,
            endpoint: Endpoint::Form(AnnulLeave::PATH, format!("id={leave}")),
            refused: Refused::Denied,
        },
        Case {
            permission: Permission::LeaveOnBehalf,
            path: "/panel/aprobaciones".into(),
            marker: Some(r#"data-gestion="por-alguien""#),
            revoked_marker: None,
            endpoint: Endpoint::Form(
                CreateLeaveRequestFor::PATH,
                format!(
                    "employee_id={report}&input[leave_type_code]=&input[start_date]=\
                     &input[end_date]="
                ),
            ),
            refused: Refused::Denied,
        },
    ];
    for Case {
        permission,
        path,
        marker,
        revoked_marker,
        endpoint: server,
        refused,
    } in cases
    {
        let path = path.as_str();
        let page = || {
            let app = app.clone();
            let lidia = lidia.clone();
            async move {
                let (status, _, body) = page_get(app, path, Some(&lidia)).await;
                assert_eq!(status, StatusCode::OK, "{path}");
                body
            }
        };
        let call = || server.call(app.clone(), &lidia);
        let endpoint = server.path();
        let key = Permission::key(permission);
        if let Some(marker) = marker {
            assert!(offers(&page().await, marker), "{key}: {path} {marker}");
        }
        let (status, text) = call().await;
        granted(&refused, status, &text, &format!("{key}: {endpoint}"));
        let rest: Vec<Permission> = defaults
            .iter()
            .copied()
            .filter(|p| *p != permission)
            .collect();
        save_leader(app.clone(), &admin, &rest).await;
        if let Some(marker) = marker {
            assert!(
                !offers(&page().await, marker),
                "{key} revoked: {path} {marker}"
            );
        }
        if let Some(marker) = revoked_marker {
            assert!(
                page().await.contains(marker),
                "{key} revoked: {path} {marker}"
            );
        }
        let (status, text) = call().await;
        match refused {
            Refused::Denied => {
                assert!(
                    [StatusCode::INTERNAL_SERVER_ERROR, StatusCode::FORBIDDEN].contains(&status),
                    "{key} revoked: {endpoint}: {status}"
                );
                assert!(text.contains(DENIED), "{key} revoked: {endpoint}: {text}");
            }
            Refused::Without => {
                assert_eq!(status, StatusCode::OK, "{key} revoked: {endpoint}");
                assert!(
                    !text.contains(&report.to_string()),
                    "{key} revoked: {endpoint}: {text}"
                );
                assert!(
                    text.contains(&lead.to_string()),
                    "{key}: one's own row stays"
                );
            }
        }
        save_leader(app.clone(), &admin, &defaults).await;
        if let Some(marker) = marker {
            assert!(offers(&page().await, marker), "{key} back: {path} {marker}");
        }
        if let Some(marker) = revoked_marker {
            assert!(
                !page().await.contains(marker),
                "{key} back: {path} {marker}"
            );
        }
        let (status, text) = call().await;
        granted(&refused, status, &text, &format!("{key} back: {endpoint}"));
    }
}

//! S7 of `odd/tasks/vacaciones-cierre.md`, who is told when a request is
//! made or cancelled: whoever may decide it (the leader who manages the
//! person, else the company's admins), or the person when someone else
//! loaded it; never the one who acted, nor an account whose legajo is
//! inactive. A request loaded on someone's behalf also tells whoever may
//! decide it, as one they will have to decide. Cancellations and
//! deactivations: [`super::notice_decision_tests`].

use axum::http::StatusCode;
use chrono::{Days, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::{team, Team};
use super::team::CreateLeaveRequestFor;
use super::tests::{app, form_body, login, post, user_with_legajo};
use crate::auth::Role;
use crate::leaves::CreateLeaveRequest;
use crate::tenant::DEMO_ORG_ID;

/// One notification: `(recipient email, kind, title, body, link)`.
pub(super) type Sent = (String, String, String, String, String);

/// Every notification written so far, in the order they were written, and
/// clears them for the next step.
pub(super) async fn taken(pool: &sqlx::PgPool) -> Vec<Sent> {
    let sent = sqlx::query_as(
        "SELECT u.email, n.kind, n.title, n.body, n.link FROM notifications n \
         JOIN users u ON u.id = n.user_id ORDER BY n.seq",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM notifications")
        .execute(pool)
        .await
        .unwrap();
    sent
}

/// The recipients and titles of `sent`.
pub(super) fn who(sent: &[Sent]) -> Vec<(&str, &str)> {
    sent.iter()
        .map(|(email, _, title, ..)| (email.as_str(), title.as_str()))
        .collect()
}

/// `n` days after today in the demo company (a free future day).
pub(super) fn fday(n: u64) -> NaiveDate {
    crate::leaves::clock_tests::demo_today() + Days::new(n)
}

/// "5–6 ene 2027" for `from..=to`.
pub(super) fn range(from: NaiveDate, to: NaiveDate) -> String {
    super::format::date_range(from, to)
}

/// The form of a request of `code` from `from` to `to`.
pub(super) fn input(code: &str, from: NaiveDate, to: NaiveDate) -> Vec<(&'static str, String)> {
    vec![
        ("input[leave_type_code]", code.to_owned()),
        ("input[start_date]", from.to_string()),
        ("input[end_date]", to.to_string()),
    ]
}

/// POSTs `pairs` to `path` as `session`; the status and the answer.
pub(super) async fn send(
    app: &axum::Router,
    path: &str,
    pairs: &[(&str, String)],
    session: &str,
) -> (StatusCode, String) {
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let (status, _, text) = post(app, path, &form_body(&pairs), Some(session)).await;
    (status, text)
}

/// Creates a request as `session` (its own); its id.
pub(super) async fn own(app: &axum::Router, session: &str, pairs: &[(&str, String)]) -> Uuid {
    let (status, text) = send(app, CreateLeaveRequest::PATH, pairs, session).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    leptos::serde_json::from_str(&text).unwrap()
}

async fn set_manager(pool: &sqlx::PgPool, employee: Uuid, manager: Option<Uuid>) {
    sqlx::query("UPDATE employees SET manager_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
}

async fn set_status(pool: &sqlx::PgPool, employee: Uuid, status: &str) {
    sqlx::query("UPDATE employees SET status = $2 WHERE id = $1")
        .bind(employee)
        .bind(status)
        .execute(pool)
        .await
        .unwrap();
}

/// The team plus a second admin without a legajo (`rrhh@`) and an admin
/// whose legajo is inactive (`ines@`, never told anything).
pub(super) async fn company(pool: &sqlx::PgPool) -> Team {
    let t = team(pool).await;
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'rrhh@nexo.test', 'x', 'admin')",
    )
    .bind(DEMO_ORG_ID)
    .execute(pool)
    .await
    .unwrap();
    let ines = user_with_legajo(pool, "ines@nexo.test", "Inés", Role::Admin).await;
    set_status(pool, ines, "inactive").await;
    t
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_goes_to_the_leader_or_else_to_the_admins(pool: sqlx::PgPool) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    let admins = |title: &str| {
        let title = title.to_owned();
        vec![
            ("admin@nexo.test".to_owned(), title.clone()),
            ("rrhh@nexo.test".to_owned(), title),
        ]
    };
    let owned = |sent: Vec<Sent>| -> Vec<(String, String)> {
        sent.into_iter()
            .map(|(email, _, title, ..)| (email, title))
            .collect()
    };

    // Rita's leader is Lidia: only she is told, with the dates.
    let rita = login(&app, "rita@nexo.test").await;
    own(&app, &rita, &input("vacaciones", fday(30), fday(31))).await;
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [("lidia@nexo.test", "Rita Prueba pidió vacaciones")]
    );
    let (_, kind, _, body, link) = &sent[0];
    assert_eq!(kind, "leave.requested");
    assert_eq!(body, &format!("Vacaciones · {}", range(fday(30), fday(31))));
    assert_eq!(link, "/panel/aprobaciones");
    // Another type is "un permiso".
    own(&app, &rita, &input("enfermedad", fday(33), fday(33))).await;
    assert_eq!(
        who(&taken(&pool).await),
        [("lidia@nexo.test", "Rita Prueba pidió un permiso")]
    );

    // Without a manager: the admins (not the inactive one).
    set_manager(&pool, t.raul, None).await;
    let raul = login(&app, "raul@nexo.test").await;
    own(&app, &raul, &input("enfermedad", fday(30), fday(30))).await;
    assert_eq!(
        owned(taken(&pool).await),
        admins("Raúl Prueba pidió un permiso")
    );

    // A manager stored as a plain employee, with an active report, is
    // Líder ((b) of T9 of `odd/tasks/usuarios-roles-ajustes.md`): step 3
    // names them, so they are told.
    set_manager(&pool, t.olga, Some(t.raul)).await;
    let olga = login(&app, "olga@nexo.test").await;
    own(&app, &olga, &input("enfermedad", fday(30), fday(30))).await;
    assert_eq!(
        owned(taken(&pool).await),
        [(
            "raul@nexo.test".to_owned(),
            "Olga Prueba pidió un permiso".to_owned()
        )]
    );

    // A leader whose legajo is inactive: the admins.
    set_manager(&pool, t.olga, Some(t.otto)).await;
    set_status(&pool, t.otto, "inactive").await;
    own(&app, &olga, &input("enfermedad", fday(32), fday(32))).await;
    assert_eq!(
        owned(taken(&pool).await),
        admins("Olga Prueba pidió un permiso")
    );

    // Lidia's manager is an admin (not a leader): the admins.
    let lidia = login(&app, "lidia@nexo.test").await;
    own(&app, &lidia, &input("enfermedad", fday(30), fday(30))).await;
    assert_eq!(
        owned(taken(&pool).await),
        admins("Lidia Prueba pidió un permiso")
    );

    // An admin asking: the other admins, never themselves.
    let admin = login(&app, "admin@nexo.test").await;
    own(&app, &admin, &input("enfermedad", fday(30), fday(30))).await;
    assert_eq!(
        who(&taken(&pool).await),
        [("rrhh@nexo.test", "Ada Prueba pidió un permiso")]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_loaded_for_someone_goes_to_that_person_and_to_whoever_decides(
    pool: sqlx::PgPool,
) {
    let t = company(&pool).await;
    let app = app(pool.clone());
    // A leader loading for their own report: only the person (the leader is
    // the one acting).
    let lidia = login(&app, "lidia@nexo.test").await;
    let mut pairs = input("vacaciones", fday(40), fday(42));
    pairs.push(("employee_id", t.rita.to_string()));
    let (status, text) = send(&app, CreateLeaveRequestFor::PATH, &pairs, &lidia).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [("rita@nexo.test", "Te cargaron una solicitud")]
    );
    let (_, kind, _, body, link) = &sent[0];
    assert_eq!(kind, "leave.loaded");
    assert_eq!(
        body,
        &format!(
            "Cargada por Lidia Prueba: Vacaciones · {}",
            range(fday(40), fday(42))
        )
    );
    assert_eq!(link, "/panel/vacaciones");

    // An admin loading for someone who has a leader: the person and the
    // leader, who will have to decide it.
    let admin = login(&app, "admin@nexo.test").await;
    let mut pairs = input("vacaciones", fday(44), fday(45));
    pairs.push(("employee_id", t.rita.to_string()));
    let (status, text) = send(&app, CreateLeaveRequestFor::PATH, &pairs, &admin).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [
            ("rita@nexo.test", "Te cargaron una solicitud"),
            ("lidia@nexo.test", "Cargaron una solicitud de Rita Prueba"),
        ]
    );
    let what = range(fday(44), fday(45));
    assert_eq!(sent[1].1, "leave.loaded");
    assert_eq!(
        sent[1].3,
        format!("Cargada por Ada Prueba: Vacaciones · {what}")
    );
    assert_eq!(sent[1].4, "/panel/aprobaciones");

    // An admin loading for themselves through the same form makes their
    // own request: the other admins are told.
    let mut pairs = input("enfermedad", fday(40), fday(40));
    pairs.push(("employee_id", t.admin.to_string()));
    let (status, text) = send(&app, CreateLeaveRequestFor::PATH, &pairs, &admin).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        who(&taken(&pool).await),
        [("rrhh@nexo.test", "Ada Prueba pidió un permiso")]
    );

    // An admin without a legajo is "Recursos Humanos", and the leader is
    // still told.
    let hash = crate::auth::ssr::hash_password(super::tests::PASSWORD).unwrap();
    sqlx::query("UPDATE users SET password_hash = $1 WHERE email = 'rrhh@nexo.test'")
        .bind(&hash)
        .execute(&pool)
        .await
        .unwrap();
    let rrhh = login(&app, "rrhh@nexo.test").await;
    let mut pairs = input("enfermedad", fday(47), fday(47));
    pairs.push(("employee_id", t.rita.to_string()));
    let (status, text) = send(&app, CreateLeaveRequestFor::PATH, &pairs, &rrhh).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let sent = taken(&pool).await;
    assert_eq!(
        who(&sent),
        [
            ("rita@nexo.test", "Te cargaron una solicitud"),
            ("lidia@nexo.test", "Cargaron una solicitud de Rita Prueba"),
        ]
    );
    assert!(
        sent[0]
            .3
            .starts_with("Cargada por Recursos Humanos: Enfermedad"),
        "{}",
        sent[0].3
    );

    // Without a manager: whoever decides it is the admins, the one acting
    // aside.
    sqlx::query("UPDATE employees SET manager_id = NULL WHERE id = $1")
        .bind(t.raul)
        .execute(&pool)
        .await
        .unwrap();
    let mut pairs = input("enfermedad", fday(49), fday(49));
    pairs.push(("employee_id", t.raul.to_string()));
    let (status, text) = send(&app, CreateLeaveRequestFor::PATH, &pairs, &admin).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        who(&taken(&pool).await),
        [
            ("raul@nexo.test", "Te cargaron una solicitud"),
            ("rrhh@nexo.test", "Cargaron una solicitud de Raúl Prueba"),
        ]
    );

    // A person without an account is told nothing; nothing fails.
    let nadia: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
             manager_id) \
         VALUES ($1, 'Nadia', 'Sin Cuenta', 'nadia@nexo.test', 'Analista', '2020-01-02', $2) \
         RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(t.lidia)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut pairs = input("enfermedad", fday(40), fday(40));
    pairs.push(("employee_id", nadia.to_string()));
    let (status, text) = send(&app, CreateLeaveRequestFor::PATH, &pairs, &lidia).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(taken(&pool).await, Vec::<Sent>::new());
}

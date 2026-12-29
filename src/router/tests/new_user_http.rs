//! The create-user wizard through HTTP (S3 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10c;
//! `design/usuarios-roles-ajustes/02-crear-usuario.html`): its server
//! function with every refusal (each writes nothing), the person it creates
//! signing in with the chosen password, and the wizard's pages.

use super::*;
use crate::employees::new_user::CreateUser;
use crate::employees::users::ListUsers;
use crate::employees::users_tests::{at, NOW};
use chrono::{DateTime, Utc};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGN_IN: &str = "Necesitás iniciar sesión.";
const DUPLICATE_EMAIL: &str = "Ya existe un legajo con ese email.";
const TOO_SHORT: &str = "La contraseña tiene que tener al menos 8 caracteres.";

/// POSTs `CreateUser` with `fields` (over Rocío Medina's defaults) at NOW.
async fn create(
    app: axum::Router,
    fields: &[(&str, &str)],
    session: Option<&str>,
) -> (StatusCode, String) {
    let mut pairs: Vec<(String, String)> = [
        ("first_name", "Rocío"),
        ("last_name", "Medina"),
        ("email", "rocio.medina@nexo.test"),
        ("password", "Brisa-Lunes-42"),
        ("birth_date", ""),
        ("hire_date", ""),
        ("phone", ""),
        ("position_id", ""),
        ("department_id", ""),
        ("manager_id", ""),
    ]
    .iter()
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect();
    for (key, value) in fields {
        pairs
            .iter_mut()
            .find(|(seen, _)| seen == key)
            .unwrap_or_else(|| panic!("unknown field {key}"))
            .1 = value.to_string();
    }
    let pairs: Vec<(String, String)> = pairs
        .into_iter()
        .map(|(key, value)| (format!("user[{key}]"), value))
        .collect();
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    let mut request = form_request(CreateUser::PATH, &form_body(&borrowed), session);
    request.headers_mut().insert(
        "x-test-now",
        axum::http::HeaderValue::from_str(&at(NOW).to_rfc3339()).unwrap(),
    );
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

/// A legajo as the test reads it back: names, e-mail, dates, phone, área,
/// manager, position and status.
type LegajoRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    String,
    String,
);

/// Everything a refused creation must leave as it was.
async fn snapshot(pool: &sqlx::PgPool) -> (i64, i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM employees), (SELECT COUNT(*) FROM users), \
                (SELECT COUNT(*) FROM access_links), (SELECT COUNT(*) FROM positions)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn refused(status: StatusCode, body: &str, message: &str) {
    assert_eq!(status, crate::refusals::status_of(message), "{body}");
    assert!(body.contains(message), "expected {message:?}, got: {body}");
}

/// An admin without legajo, a real leader and a collaborator; their
/// sessions.
async fn people(pool: &sqlx::PgPool, app: axum::Router) -> (String, String, String) {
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
    )
}

/// An área and a position of `tenant`.
async fn catalog(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> (Uuid, Uuid) {
    let area = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap();
    let position =
        sqlx::query_scalar("INSERT INTO positions (tenant_id, name) VALUES ($1, $2) RETURNING id")
            .bind(tenant)
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap();
    (area, position)
}

/// The state the list shows for the person with `email`.
async fn listed_state(app: axum::Router, admin: &str, email: &str) -> String {
    let body = format!(
        r#"{{"filter":{{"search":"{email}","states":[],"areas":[],"positions":[]}},"after":null}}"#
    );
    let request = Request::builder()
        .method("POST")
        .uri(ListUsers::PATH)
        .header(CONTENT_TYPE, "application/json")
        .header(COOKIE, format!("nexo_session={admin}"))
        .body(Body::from(body))
        .unwrap();
    let text = body_text(app.oneshot(request).await.unwrap()).await;
    let at = text
        .find(r#""state":""#)
        .unwrap_or_else(|| panic!("{text}"));
    text[at + 9..].split('"').next().unwrap().to_owned()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_created_person_signs_in_with_the_chosen_password(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    let (area, position) = catalog(&pool, DEMO_ORG_ID, "Atención").await;
    let manager: Uuid =
        sqlx::query_scalar("SELECT id FROM employees WHERE email = 'lider@nexo.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let (area, position, manager) = (area.to_string(), position.to_string(), manager.to_string());
    let (status, body) = create(
        app.clone(),
        &[
            ("first_name", " Rocío "),
            ("email", "  Rocio.Medina@Nexo.TEST "),
            ("password", "12345678"),
            ("birth_date", "1990-05-02"),
            ("phone", "+54 9 11 5832-4410"),
            ("position_id", &position),
            ("department_id", &area),
            ("manager_id", &manager),
        ],
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.contains("12345678"), "the password never comes back");
    let id: Uuid = leptos::serde_json::from_str(&body).unwrap();

    // The legajo, hired today (the company's day, NOW), with what was chosen.
    let row: LegajoRow = sqlx::query_as(
        "SELECT first_name, last_name, email, hire_date::text, birth_date::text, phone, \
                    department_id, manager_id, position, status FROM employees WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "Rocío".into(),
            "Medina".into(),
            "rocio.medina@nexo.test".into(),
            "2026-12-14".into(),
            Some("1990-05-02".into()),
            Some("+54 9 11 5832-4410".into()),
            Some(Uuid::parse_str(&area).unwrap()),
            Some(Uuid::parse_str(&manager).unwrap()),
            "Atención".into(),
            "active".into(),
        )
    );
    // A Colaborador account that never signed in, and no access link.
    let (role, linked, signed, hash): (String, Option<Uuid>, Option<DateTime<Utc>>, String) =
        sqlx::query_as(
            "SELECT role, employee_id, first_sign_in_at, password_hash FROM users \
             WHERE email = 'rocio.medina@nexo.test'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        (role.as_str(), linked, signed),
        ("employee", Some(id), None)
    );
    assert!(!hash.contains("12345678"), "only its hash is stored");
    let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM access_links")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 0);
    assert_eq!(
        listed_state(app.clone(), &admin, "rocio.medina").await,
        "NotSignedIn"
    );

    // Signs in with it, and is "Activo" from then on.
    let response = login_attempt(app.clone(), "rocio.medina@nexo.test", "12345678").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        listed_state(app.clone(), &admin, "rocio.medina").await,
        "Active"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn every_refusal_of_a_creation_writes_nothing(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, leader, collaborator) = people(&pool, app.clone()).await;
    let other = seed_org(&pool, "otra").await;
    seed_linked_user(&pool, other, "ajena@otra.test", "employee").await;
    sqlx::query("UPDATE employees SET first_name = 'Zoe', last_name = 'Ajena' WHERE email = 'ajena@otra.test'")
        .execute(&pool)
        .await
        .unwrap();
    let (their_area, their_position) = catalog(&pool, other, "Depósito").await;
    let their_person: Uuid =
        sqlx::query_scalar("SELECT id FROM employees WHERE email = 'ajena@otra.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Sin', 'Cuenta', 'sin.cuenta@nexo.test', '', '2026-01-01')",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let before = snapshot(&pool).await;

    for (session, message) in [
        (Some(leader.as_str()), DENIED),
        (Some(collaborator.as_str()), DENIED),
        (None, SIGN_IN),
    ] {
        let (status, body) = create(app.clone(), &[], session).await;
        refused(status, &body, message);
    }
    let (their_area, their_position, their_person) = (
        their_area.to_string(),
        their_position.to_string(),
        their_person.to_string(),
    );
    for (fields, message) in [
        (vec![("password", "1234567")], TOO_SHORT),
        (vec![("password", "ñandú-7")], TOO_SHORT),
        (
            vec![("first_name", " ")],
            "Nombre y apellido son obligatorios.",
        ),
        (vec![("email", "rocio")], "El email no parece válido."),
        (
            vec![("hire_date", "14/12/2026")],
            "La fecha de ingreso debe ser AAAA-MM-DD.",
        ),
        (
            vec![("birth_date", "02/05/1990")],
            "La fecha de nacimiento debe ser AAAA-MM-DD.",
        ),
        // Someone of this company with an account: named, as in the
        // artboard.
        (
            vec![("email", " Reporte@Nexo.test ")],
            "Ya hay un usuario con este email: Test Prueba.",
        ),
        // A legajo without account, or someone of another company: the
        // same generic words, nothing about them.
        (vec![("email", "sin.cuenta@nexo.test")], DUPLICATE_EMAIL),
        (vec![("email", "ajena@otra.test")], DUPLICATE_EMAIL),
        (
            vec![("department_id", &their_area)],
            "El área seleccionada no existe.",
        ),
        (
            vec![("position_id", &their_position)],
            "El puesto seleccionado no existe.",
        ),
        (
            vec![("manager_id", &their_person)],
            "El manager seleccionado no existe.",
        ),
    ] {
        let (status, body) = create(app.clone(), &fields, Some(&admin)).await;
        refused(status, &body, message);
        for leak in ["Zoe", "Ajena", "otra", "Brisa-Lunes-42", "1234567"] {
            assert!(!body.contains(leak), "{leak}: {body}");
        }
    }
    assert_eq!(snapshot(&pool).await, before);

    // Exactly 8 characters is enough.
    let (status, body) = create(app.clone(), &[("password", "ñandú-78")], Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_wizard_renders_each_step_from_its_url(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    for (step, heading) in [
        (
            "",
            ">Completá la información obligatoria para continuar</h2>",
        ),
        (
            "&paso=obligatoria",
            ">Completá la información obligatoria para continuar</h2>",
        ),
        ("&paso=general", ">Información general</h2>"),
        ("&paso=trabajo", ">Puesto y equipo</h3>"),
        ("&paso=revision", ">Revisión</h2>"),
    ] {
        let path = format!("/admin/usuarios?alta=usuario{step}");
        let (status, _, body) = page_get(app.clone(), &path, Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        for text in [
            ">Alta de usuario</h1>",
            r#"aria-label="Cerrar el alta de usuario""#,
            r#"aria-label="Pasos del alta""#,
            heading,
        ] {
            assert!(body.contains(text), "{path}: missing {text}: {body}");
        }
        assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
        // Its title may take the focus, and closing it gives it back to
        // "Nuevo usuario": both are where the page looks for them.
        let title = open_tags(&body, r#"id="alta-titulo""#);
        assert_eq!(attr(title[0], "tabindex"), Some("-1"), "{path}");
        // So may the heading of the step, which takes it when it changes.
        let step = open_tags(&body, r#"id="alta-paso""#);
        assert_eq!(step.len(), 1, "{path}");
        assert!(step[0].starts_with("<h2"), "{path}: {}", step[0]);
        assert_eq!(attr(step[0], "tabindex"), Some("-1"), "{path}");
        let opener = open_tags(&body, r#"id="usuarios-nuevo-trigger""#);
        assert_eq!(opener.len(), 1, "{path}");
    }
    // The list alone has no wizard.
    let (_, _, body) = page_get(app.clone(), "/admin/usuarios", Some(&admin)).await;
    assert!(!body.contains("Alta de usuario"), "{body}");
    // Its title, which takes the focus when nothing else can.
    let main = &body[body.find("<main").unwrap()..];
    let title = &main[main.find("<h1").unwrap()..];
    assert!(element(title, "h1").contains(">Usuarios"), "{title}");
}

/// The options of the wizard come before the list's rows, as the data of
/// the console profile does (`the_data_of_the_console_profile_is_created_before_the_list`):
/// created after the list's transition, their resource gets another number
/// in the browser and a full load of this URL does not hydrate.
#[sqlx::test(migrations = "./migrations")]
async fn the_data_of_the_wizard_is_created_before_the_list(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    let (admin, ..) = people(&pool, app.clone()).await;
    // The number of the resource whose answer holds `marker`.
    let resource = |body: &str, marker: &str| -> Option<u32> {
        body.split("__RESOLVED_RESOURCES[")
            .skip(1)
            .find(|rest| {
                rest.split("</script>")
                    .next()
                    .is_some_and(|answer| answer.contains(marker))
            })
            .map(|rest| rest.split(']').next().unwrap().parse().unwrap())
    };
    let (rows, managers) = (r#"{\"rows\":"#, r#"\"managers\":"#);
    let path = "/admin/usuarios?alta=usuario";
    let (status, _, body) = page_get(app.clone(), path, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK);
    let list = resource(&body, rows).expect("the list is streamed");
    let wizard = resource(&body, managers).expect("the wizard's options are streamed");
    assert!(wizard < list, "the wizard: {wizard}, the list: {list}");
    // Closed, they are not read, and the list keeps its number.
    let (_, _, body) = page_get(app, "/admin/usuarios", Some(&admin)).await;
    assert_eq!(resource(&body, managers), None);
    assert_eq!(resource(&body, rows), Some(list));
}

/// A session that is already resolved when the server renders (a database
/// that answers before the page is walked) serves the page once: the shells'
/// [`PageOutlet`](crate::app::PageOutlet) inside their `Await`, over a page
/// with one resource. Built twice, the page reads its data twice, sends it
/// twice and its resources get other numbers.
#[tokio::test]
async fn an_already_resolved_session_builds_the_page_once() {
    use crate::app::PageOutlet;
    use leptos::prelude::*;
    use leptos_router::components::{ParentRoute, Route, Router, Routes};
    use leptos_router::StaticSegment;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Default)]
    struct Reads(Arc<AtomicUsize>);

    #[component]
    fn Shell() -> impl IntoView {
        view! {
            <Await future=std::future::ready(()) blocking=true let:_session>
                <PageOutlet/>
            </Await>
        }
    }

    #[component]
    fn Page() -> impl IntoView {
        let reads = expect_context::<Reads>();
        let data = Resource::new(
            || (),
            move |_| {
                reads.0.fetch_add(1, Ordering::SeqCst);
                async { "datos-de-la-pagina".to_owned() }
            },
        );
        view! {
            <Suspense fallback=|| ()>
                {move || Suspend::new(async move { view! { <p>{data.await}</p> } })}
            </Suspense>
        }
    }

    // Sets the executor of the server render, as the router does.
    let _ = leptos_axum::generate_route_list(|| ());
    let reads = Reads::default();
    let render = leptos_axum::render_app_to_stream_with_context(
        {
            let reads = reads.clone();
            move || provide_context(reads.clone())
        },
        || {
            view! {
                <Router>
                    <Routes fallback=|| ()>
                        <ParentRoute path=StaticSegment("panel") view=Shell>
                            <Route path=StaticSegment("pagina") view=Page/>
                        </ParentRoute>
                    </Routes>
                </Router>
            }
        },
    );
    let request = Request::builder()
        .uri("/panel/pagina")
        .body(Body::empty())
        .unwrap();
    let body = body_text(render(request).await).await;
    assert!(body.contains("<p>datos-de-la-pagina"), "{body}");
    let sent = body
        .split("__RESOLVED_RESOURCES[")
        .skip(1)
        .filter(|rest| {
            rest.split("</script>")
                .next()
                .is_some_and(|answer| answer.contains("datos-de-la-pagina"))
        })
        .count();
    assert_eq!(
        (reads.0.load(Ordering::SeqCst), sent),
        (1, 1),
        "(reads, copies sent): {body}"
    );
}

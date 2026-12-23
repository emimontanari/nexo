//! The organigrama through HTTP (T4 of `odd/tasks/personas.md`; S3, S5 and
//! S10): its server function per caller (the company-wide reach, the
//! serialized node) and every state of `/panel/organigrama` the server
//! renders: the canvas with the top and the chain down to the reader open,
//! a collapsed branch, the área filter with its «Otra área» managers, the
//! empty company, without each permission, and the size of a 400-person
//! company. The layout itself is proven in `crate::orgchart::layout_tests`.

use super::*;
use crate::orgchart::OrgChart;
use crate::people::tests::person;
use crate::permissions::roles::DENIED;

/// 22/12/2026 at noon in Buenos Aires.
const NOW: &str = "2026-12-22T15:00:00Z";

/// GETs a page as a browser at [`NOW`].
async fn page_at(app: axum::Router, path: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(axum::http::header::ACCEPT, "text/html")
        .header("x-test-now", NOW)
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

/// POSTs the chart's server function at [`NOW`]: its answer carries the
/// company's day, so the instant is pinned like every page of these tests
/// (L21: a test never asserts a value derived from the real date).
async fn chart(app: axum::Router, session: Option<&str>) -> (StatusCode, String) {
    chart_at(app, session, NOW).await
}

/// POSTs the chart's server function at instant `now` (`x-test-now`).
async fn chart_at(app: axum::Router, session: Option<&str>, now: &str) -> (StatusCode, String) {
    let mut request = form_request(OrgChart::PATH, "", session);
    request
        .headers_mut()
        .insert("x-test-now", now.parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

async fn area(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn place(pool: &sqlx::PgPool, id: Uuid, manager: Option<Uuid>, area: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $1, department_id = $2 WHERE id = $3")
        .bind(manager)
        .bind(area)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

async fn link(pool: &sqlx::PgPool, email: &str, legajo: Uuid) {
    sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
        .bind(legajo)
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
}

async fn revoke(pool: &sqlx::PgPool, permission: &str) {
    sqlx::query(
        "DELETE FROM role_permissions \
         WHERE tenant_id = $1 AND role = 'collaborator' AND permission = $2",
    )
    .bind(DEMO_ORG_ID)
    .bind(permission)
    .execute(pool)
    .await
    .unwrap();
}

/// The people of the demo company, by first name.
struct People {
    carolina: Uuid,
    lucas: Uuid,
    natalia: Uuid,
    martina: Uuid,
    camila: Uuid,
    diego: Uuid,
    hector: Uuid,
    operaciones: Uuid,
}

/// Carolina (Dirección) leads Lucas (Tecnología) and Natalia
/// (Operaciones); Lucas leads Martina (the reader, hired 01/03/2021) and
/// Camila; Natalia leads Diego, who leads Héctor (Operaciones). Accounts:
/// Martina, Lucas, an admin and an account without a legajo.
async fn seed(pool: &sqlx::PgPool) -> People {
    for (email, role) in [
        ("admin@nexo.test", "admin"),
        ("lucas@nexo.test", "employee"),
        ("martina@nexo.test", "employee"),
        ("sin-legajo@nexo.test", "employee"),
    ] {
        seed_user(pool, email, role).await;
    }
    let direccion = area(pool, DEMO_ORG_ID, "Dirección").await;
    let tecnologia = area(pool, DEMO_ORG_ID, "Tecnología").await;
    let operaciones = area(pool, DEMO_ORG_ID, "Operaciones").await;
    let p = |first: &'static str, last: &'static str, email: &'static str, hired: &'static str| {
        let pool = pool.clone();
        async move { person(&pool, DEMO_ORG_ID, first, last, email, hired).await }
    };
    let people = People {
        carolina: p("Carolina", "Benítez", "carolina@nexo.test", "2015-08-01").await,
        lucas: p("Lucas", "Ferreyra", "lucas@nexo.test", "2018-10-15").await,
        natalia: p("Natalia", "Ríos", "natalia@nexo.test", "2017-03-06").await,
        martina: p("Martina", "Sosa", "martina@nexo.test", "2021-03-01").await,
        camila: p("Camila", "González", "camila@nexo.test", "2026-06-22").await,
        diego: p("Diego", "Fernández", "diego@nexo.test", "2026-12-10").await,
        hector: p("Héctor", "Villalba", "hector@nexo.test", "2021-01-11").await,
        operaciones,
    };
    place(pool, people.carolina, None, direccion).await;
    place(pool, people.lucas, Some(people.carolina), tecnologia).await;
    place(pool, people.natalia, Some(people.carolina), operaciones).await;
    place(pool, people.martina, Some(people.lucas), tecnologia).await;
    place(pool, people.camila, Some(people.lucas), tecnologia).await;
    place(pool, people.diego, Some(people.natalia), operaciones).await;
    place(pool, people.hector, Some(people.diego), operaciones).await;
    link(pool, "lucas@nexo.test", people.lucas).await;
    link(pool, "martina@nexo.test", people.martina).await;
    people
}

/// The cards drawn, in document order.
fn cards(body: &str) -> Vec<&str> {
    open_tags(body, "data-card=")
        .into_iter()
        .filter_map(|tag| attr(tag, "data-card"))
        .collect()
}

/// The card of `id` (its `<article>`).
fn card(body: &str, id: Uuid) -> &str {
    let start = body
        .find(&format!(r#"data-card="{id}""#))
        .unwrap_or_else(|| panic!("no card {id}"));
    let open = body[..start].rfind("<article").unwrap();
    let end = start + body[start..].find("</article>").unwrap();
    &body[open..end]
}

/// The counter of a card, if it has one.
fn counter(card: &str) -> Option<&str> {
    open_tags(card, "<button").into_iter().next()
}

#[sqlx::test(migrations = "./migrations")]
async fn every_holder_reads_the_whole_company(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let other = seed_org(&pool, "otra").await;
    person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    let gone = person(
        &pool,
        DEMO_ORG_ID,
        "Inactiva",
        "Prueba",
        "inactiva@nexo.test",
        "2019-01-02",
    )
    .await;
    sqlx::query("UPDATE employees SET status = 'inactive', manager_id = $1 WHERE id = $2")
        .bind(people.carolina)
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let app = test_router(pool.clone());

    let (status, text) = chart(app.clone(), None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");

    for email in [
        "admin@nexo.test",
        "lucas@nexo.test",
        "martina@nexo.test",
        "sin-legajo@nexo.test",
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = chart(app.clone(), Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{email}: {text}");
        for name in [
            "Carolina", "Lucas", "Natalia", "Martina", "Camila", "Diego", "Héctor",
        ] {
            assert!(
                text.contains(&format!(r#""first_name":"{name}""#)),
                "{email} {name}"
            );
        }
        assert!(
            !text.contains("Zoe") && !text.contains("Inactiva"),
            "{email}: {text}"
        );
        let answer: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        let root = &answer["tree"][0];
        assert_eq!(root["id"], people.carolina.to_string());
        assert_eq!(root["reports"], 2, "the inactive report is not counted");
        let mut keys: Vec<String> = root.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "children",
                "department",
                "department_id",
                "email",
                "first_name",
                "hire_date",
                "id",
                "last_name",
                "position",
                "reports"
            ]
        );
        assert_eq!(
            answer["today"], "2026-12-22",
            "the day of NOW in Buenos Aires"
        );
        for absent in [
            "5555",
            "1990",
            "Sede Centro",
            "phone",
            "birth",
            "status",
            "password",
        ] {
            assert!(!text.contains(absent), "{email} {absent}: {text}");
        }
    }

    // The day is the company's at the instant asked, whatever the real
    // clock: 01/03/2027 02:30 UTC is still 28/02 in Buenos Aires.
    let session = login(app.clone(), "martina@nexo.test").await;
    for (now, today) in [
        ("2027-03-01T02:30:00Z", "2027-02-28"),
        ("2027-03-01T03:30:00Z", "2027-03-01"),
    ] {
        let (status, text) = chart_at(app.clone(), Some(&session), now).await;
        assert_eq!(status, StatusCode::OK, "{now}");
        let answer: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        assert_eq!(answer["today"], today, "{now}");
    }

    // Without the permission: the refusal of every guard, nothing listed;
    // Administrador keeps it.
    revoke(&pool, "organigrama.ver").await;
    for email in [
        "lucas@nexo.test",
        "martina@nexo.test",
        "sin-legajo@nexo.test",
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = chart(app.clone(), Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
        assert!(!text.contains("Carolina"), "{email}: {text}");
    }
    let session = login(app.clone(), "admin@nexo.test").await;
    assert_eq!(chart(app.clone(), Some(&session)).await.0, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_renders_every_state_the_server_knows(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;

    // The top and the chain down to the reader: Carolina, her two reports,
    // Lucas's two; Natalia's branch collapsed.
    let (status, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(">Personas</h1>"), "{body}");
    let drawn = cards(&body);
    let expected: Vec<String> = [
        people.carolina,
        people.lucas,
        people.camila,
        people.martina,
        people.natalia,
    ]
    .iter()
    .map(Uuid::to_string)
    .collect();
    assert_eq!(drawn, expected, "parents first, reports by last name");
    let mine = card(&body, people.martina);
    assert!(mine.contains(">Vos</span>"), "{mine}");
    assert!(mine.contains("border-brand-600"), "{mine}");
    assert!(mine.contains(">5 años</span>"), "{mine}");
    assert!(mine.contains("martina@nexo.test"), "{mine}");
    assert!(mine.contains("Reporta a Lucas Ferreyra."), "{mine}");
    assert!(counter(mine).is_none(), "nobody reports to her");
    assert!(card(&body, people.camila).contains(">6 meses</span>"));
    assert!(!card(&body, people.lucas).contains(">Vos</span>"));
    // Open and collapsed branches: real buttons with aria-expanded.
    let lucas = counter(card(&body, people.lucas)).expect("Lucas's counter");
    assert_eq!(attr(lucas, "aria-expanded"), Some("true"));
    assert_eq!(
        attr(lucas, "aria-label"),
        Some("Ocultar los 2 reportes directos de Lucas Ferreyra")
    );
    let natalia = counter(card(&body, people.natalia)).expect("Natalia's counter");
    assert_eq!(attr(natalia, "aria-expanded"), Some("false"));
    assert_eq!(
        attr(natalia, "aria-label"),
        Some("Mostrar el reporte directo de Natalia Ríos")
    );
    assert!(!drawn.contains(&people.diego.to_string().as_str()));
    // "Ir al perfil" of each card; the connectors; the canvas and its tabs.
    assert!(
        card(&body, people.camila)
            .contains(&format!(r#"href="/panel/personas/{}""#, people.camila)),
        "{body}"
    );
    assert!(body.contains(r#"aria-label="Ir al perfil de Camila González""#));
    // The connectors' layer has the canvas's size: Lucas's two reports
    // side by side and Natalia beside them, three levels.
    let layer = open_tags(
        &body,
        "pointer-events-none absolute top-0 left-0 overflow-visible",
    );
    assert_eq!(layer.len(), 1, "{body}");
    assert_eq!(attr(layer[0], "width"), Some("944"));
    assert_eq!(attr(layer[0], "height"), Some("708"));
    let start = body
        .find("pointer-events-none absolute top-0 left-0 overflow-visible")
        .unwrap();
    let svg = &body[start..start + body[start..].find("</svg>").unwrap()];
    assert!(svg.contains(r#"<path d="M"#), "{svg}");
    let dashed = open_tags(svg, "stroke-dasharray");
    assert_eq!(attr(dashed[0], "d"), Some(""), "no dashed connector: {svg}");
    assert!(body.contains(r#"data-organigrama="lienzo""#));
    assert!(body.contains(r#"tabindex="0""#));
    assert!(body.contains(">Todas las áreas</option>"), "{body}");
    assert!(!body.contains("Quitar filtro"), "{body}");
    assert!(!body.contains("Otra área"), "{body}");

    // The área filter: Operaciones and Carolina above it as context.
    let path = format!("/panel/organigrama?area={}", people.operaciones);
    let (_, body) = page_at(app.clone(), &path, &session).await;
    let drawn = cards(&body);
    let expected: Vec<String> = [people.carolina, people.natalia, people.diego, people.hector]
        .iter()
        .map(Uuid::to_string)
        .collect();
    assert_eq!(drawn, expected);
    let context = card(&body, people.carolina);
    assert!(context.contains(">Otra área</span>"), "{context}");
    assert!(context.contains("border-dashed"), "{context}");
    assert!(counter(context).is_none(), "a context card has no button");
    assert!(!card(&body, people.natalia).contains("Otra área"));
    let dashed = open_tags(&body, "stroke-dasharray");
    assert!(
        attr(dashed[0], "d").is_some_and(|d| d.starts_with('M')),
        "{body}"
    );
    assert!(
        body.contains("Área <b class=\"font-semibold\">Operaciones</b>: 3 personas. Las tarjetas punteadas son jefes de otra área."),
        "{body}"
    );
    assert!(body.contains(r#"href="/panel/organigrama""#) && body.contains(">Quitar filtro</a>"));
    // An área nobody belongs to: the canvas says so.
    let lone = area(&pool, DEMO_ORG_ID, "Vacía").await;
    let (_, body) = page_at(
        app.clone(),
        &format!("/panel/organigrama?area={lone}"),
        &session,
    )
    .await;
    assert!(cards(&body).is_empty());
    assert!(
        body.contains("Nadie pertenece al área seleccionada."),
        "{body}"
    );
    // An unknown value is no filter.
    let (_, body) = page_at(app.clone(), "/panel/organigrama?area=no-es-un-id", &session).await;
    assert_eq!(cards(&body).len(), 5);

    // Without the directory: no "Ir al perfil".
    revoke(&pool, "usuarios.ver_directorio").await;
    let session = login(app.clone(), "martina@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(cards(&body).len(), 5);
    assert!(!body.contains("Ir al perfil de"), "{body}");
    // Without the organigrama: the refusal under the tabs.
    revoke(&pool, "organigrama.ver").await;
    let session = login(app.clone(), "martina@nexo.test").await;
    let (status, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "{body}");
    assert!(cards(&body).is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_company_without_people_says_so(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "admin@nexo.test").await;
    let (status, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(">Todavía no hay nadie en el organigrama</h2>"),
        "{body}"
    );
    assert!(
        body.contains("Cuando RR.HH. cargue a las personas de la empresa y a sus jefes, vas a ver acá cómo está organizada."),
        "{body}"
    );
    assert!(!body.contains("Todas las áreas"), "no filter: {body}");
    assert!(cards(&body).is_empty());
}

/// Largest server render of the 400-person company accepted, in bytes.
const MAX_BODY: usize = 300_000;

#[sqlx::test(migrations = "./migrations")]
async fn a_company_of_400_draws_only_the_open_branches(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    seed_user(&pool, "hoja@nexo.test", "employee").await;
    // One director, 19 managers, 20 reports each: 400 people.
    let root = person(
        &pool,
        DEMO_ORG_ID,
        "Directora",
        "General",
        "dg@nexo.test",
        "2010-01-04",
    )
    .await;
    sqlx::query(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, manager_id) \
         SELECT $1, 'Jefe', lpad(g::text, 2, '0'), 'jefe' || g || '@nexo.test', 'Gerente', '2015-01-05', $2 \
         FROM generate_series(1, 19) g",
    )
    .bind(DEMO_ORG_ID)
    .bind(root)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, manager_id) \
         SELECT $1, 'Persona', lpad(m::text, 2, '0') || '-' || lpad(r::text, 2, '0'), \
                'p' || m || '-' || r || '@nexo.test', 'Analista', '2022-06-01', j.id \
         FROM generate_series(1, 19) m CROSS JOIN generate_series(1, 20) r \
         JOIN employees j ON j.email = 'jefe' || m || '@nexo.test'",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM employees WHERE tenant_id = $1")
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 400);
    let leaf: Uuid = sqlx::query_scalar("SELECT id FROM employees WHERE email = 'p7-3@nexo.test'")
        .fetch_one(&pool)
        .await
        .unwrap();
    link(&pool, "hoja@nexo.test", leaf).await;
    let app = test_router(pool.clone());

    // Without a legajo: the director and her 19 managers.
    let session = login(app.clone(), "admin@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(cards(&body).len(), 20);
    eprintln!("400 people, admin: {} cards, {} bytes", 20, body.len());
    assert!(body.len() < MAX_BODY, "{} bytes", body.len());
    // A person at the bottom: also her manager's 20 reports.
    let session = login(app.clone(), "hoja@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(cards(&body).len(), 40);
    assert!(card(&body, leaf).contains(">Vos</span>"));
    eprintln!("400 people, leaf: {} cards, {} bytes", 40, body.len());
    assert!(body.len() < MAX_BODY, "{} bytes", body.len());
}

/// Follow-ups of the T4 review: the e-mail only with the directory
/// (R1-001), an área id that is not one of the company's is no filter and
/// an área nobody belongs to says only that (R2-001, R3-002).
#[sqlx::test(migrations = "./migrations")]
async fn the_email_needs_the_directory_and_a_foreign_area_is_no_filter(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let other = seed_org(&pool, "otra").await;
    let foreign_area = area(&pool, other, "Ventas").await;
    let lone = area(&pool, DEMO_ORG_ID, "Vacía").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;

    // With the directory: the e-mail in the answer and on the card.
    let (_, text) = chart(app.clone(), Some(&session)).await;
    assert!(text.contains(r#""email":"carolina@nexo.test""#), "{text}");
    let (_, plain) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert!(card(&plain, people.camila).contains(">camila@nexo.test</p>"));

    // An área id that is not the company's, well formed or not: the page
    // without a filter.
    let expected = cards(&plain).len();
    for query in [
        format!("?area={}", Uuid::new_v4()),
        format!("?area={foreign_area}"),
        "?area=no-es-un-id".to_owned(),
    ] {
        let (status, body) =
            page_at(app.clone(), &format!("/panel/organigrama{query}"), &session).await;
        assert_eq!(status, StatusCode::OK, "{query}");
        assert_eq!(cards(&body).len(), expected, "{query}");
        assert!(!body.contains("Quitar filtro"), "{query}: {body}");
        assert!(!body.contains("Área <b"), "{query}: {body}");
        assert!(!body.contains("Nadie pertenece"), "{query}: {body}");
    }
    // An área of the company nobody belongs to: exactly that.
    let (_, body) = page_at(
        app.clone(),
        &format!("/panel/organigrama?area={lone}"),
        &session,
    )
    .await;
    assert!(
        body.contains("<span>Nadie pertenece al área seleccionada.</span>"),
        "{body}"
    );
    assert!(!body.contains("Área <b"), "{body}");
    assert!(body.contains(">Quitar filtro</a>"), "{body}");

    // Without the directory: no e-mail in the answer nor on the cards;
    // the seniority stays.
    revoke(&pool, "usuarios.ver_directorio").await;
    let session = login(app.clone(), "martina@nexo.test").await;
    let (status, text) = chart(app.clone(), Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !text.contains("\"email\"") && !text.contains("@nexo.test"),
        "{text}"
    );
    assert!(text.contains("\"hire_date\""), "{text}");
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    let camila = card(&body, people.camila);
    assert!(!camila.contains("@nexo.test"), "{camila}");
    assert!(camila.contains(">6 meses</span>"), "{camila}");
    let _ = people.operaciones;
}

/// The floating controls of a rendered chart, by accessible name.
fn control(body: &str, label: &str) -> Option<String> {
    open_tags(body, &format!(r#"aria-label="{label}""#))
        .into_iter()
        .next()
        .map(str::to_owned)
}

/// T5 (S4 and S9): the reader arrives at their own card, with their
/// manager above and their own branch open; the controls and the search.
#[sqlx::test(migrations = "./migrations")]
async fn the_reader_arrives_at_their_card_with_the_controls(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "lucas@nexo.test").await;
    let (status, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert_eq!(status, StatusCode::OK);
    // Lucas: Carolina above, his two reports below (his branch opens one
    // level), Natalia's branch closed.
    let drawn = cards(&body);
    let expected: Vec<String> = [
        people.carolina,
        people.lucas,
        people.camila,
        people.martina,
        people.natalia,
    ]
    .iter()
    .map(Uuid::to_string)
    .collect();
    assert_eq!(drawn, expected);
    let lucas = card(&body, people.lucas);
    assert!(lucas.contains(">Vos</span>"), "{lucas}");
    assert_eq!(attr(counter(lucas).unwrap(), "aria-expanded"), Some("true"));
    assert!(
        lucas.contains(&format!(r#"id="org-card-{}""#, people.lucas)),
        "{lucas}"
    );
    assert!(lucas.contains(r#"tabindex="-1""#), "{lucas}");
    // The controls, at 100 %: nothing disabled yet.
    for label in ["Acercar", "Alejar", "Ver todo el organigrama", "Ir a mí"] {
        let button = control(&body, label).unwrap_or_else(|| panic!("{label}: {body}"));
        let class = attr(&button, "class").unwrap_or_default();
        let without_class = button.replace(class, "");
        assert!(!without_class.contains("disabled"), "{label}: {button}");
    }
    assert!(body.contains(r#"aria-label="Controles del organigrama""#));
    assert!(body.contains(">100 %</output>"), "{body}");
    // The search.
    assert!(body.contains(">Buscar en el organigrama</label>"), "{body}");
    assert!(
        body.contains(r#"placeholder="Buscar por nombre o email""#),
        "{body}"
    );
    assert!(!body.contains("data-ringed"), "nobody ringed: {body}");
    assert!(!body.contains("Mostrando a"), "{body}");

    // Without a legajo: the top, and no "Ir a mí".
    let session = login(app.clone(), "sin-legajo@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert!(control(&body, "Ir a mí").is_none(), "{body}");
    assert!(control(&body, "Acercar").is_some());
    assert_eq!(cards(&body).len(), 3, "Carolina and her two reports");

    // Without the directory: the search is by name only.
    revoke(&pool, "usuarios.ver_directorio").await;
    let session = login(app.clone(), "lucas@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert!(
        body.contains(r#"placeholder="Buscar por nombre""#),
        "{body}"
    );
}

/// `?persona=<id>` (the links of the directory and of the profile): the
/// chain opens and the card is ringed, already in the server's page; any
/// other value is no parameter.
#[sqlx::test(migrations = "./migrations")]
async fn a_person_asked_for_opens_their_chain_and_nothing_else_does(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let other = seed_org(&pool, "otra").await;
    let foreign = person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    let gone = person(
        &pool,
        DEMO_ORG_ID,
        "Inactiva",
        "Prueba",
        "inactiva@nexo.test",
        "2019-01-02",
    )
    .await;
    place(&pool, gone, Some(people.diego), people.operaciones).await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;

    let path = format!("/panel/organigrama?persona={}", people.diego);
    let (status, body) = page_at(app.clone(), &path, &session).await;
    assert_eq!(status, StatusCode::OK);
    let drawn = cards(&body);
    let expected: Vec<String> = [
        people.carolina,
        people.lucas,
        people.camila,
        people.martina,
        people.natalia,
        people.diego,
    ]
    .iter()
    .map(Uuid::to_string)
    .collect();
    assert_eq!(drawn, expected, "Diego's chain open, his branch closed");
    assert!(
        card(&body, people.diego).contains(r#"data-ringed="true""#),
        "the ring on the card itself: {body}"
    );
    assert_eq!(body.matches("data-ringed").count(), 1, "{body}");
    assert!(
        body.contains(r#"<span>Mostrando a <b class="font-semibold">Diego Fernández</b></span>"#),
        "{body}"
    );
    assert!(body.contains(">Volver al directorio</a>"), "{body}");

    // An unknown, malformed, inactive or another company's id: exactly
    // the page without the parameter.
    let (_, plain) = page_at(app.clone(), "/panel/organigrama", &session).await;
    for value in [
        Uuid::new_v4().to_string(),
        "no-es-un-id".to_owned(),
        gone.to_string(),
        foreign.to_string(),
    ] {
        let (status, body) = page_at(
            app.clone(),
            &format!("/panel/organigrama?persona={value}"),
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert_eq!(cards(&body), cards(&plain), "{value}");
        assert!(!body.contains("data-ringed"), "{value}");
        assert!(!body.contains("Mostrando a"), "{value}");
        assert!(
            !body.contains("Zoe") && !body.contains("Inactiva"),
            "{value}"
        );
    }
}

/// Defect A of the first browser check (L15): the avatar must rise over
/// the card's top edge (positioned by its own wrapper, not by the
/// avatar's root, which is `relative`), and the text lines must keep
/// their height inside the 156-px card (they never shrink).
#[sqlx::test(migrations = "./migrations")]
async fn a_card_keeps_its_avatar_over_the_edge_and_every_line(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    for id in [people.carolina, people.martina] {
        let html = card(&body, id);
        let risen: Vec<&str> = open_tags(html, "-top-")
            .into_iter()
            .filter(|tag| has_class(tag, "absolute"))
            .collect();
        assert_eq!(risen.len(), 1, "one positioned avatar wrapper: {html}");
        assert!(!has_class(risen[0], "relative"), "{}", risen[0]);
        let lines = open_tags(html, "<p ");
        assert_eq!(lines.len(), 2, "position and e-mail: {html}");
        for line in lines {
            assert!(has_class(line, "shrink-0"), "{line}");
        }
        let footer = open_tags(html, "mt-auto");
        assert!(has_class(footer[0], "shrink-0"), "{}", footer[0]);
    }
}

/// R3-003 of the T5 review: when the área filter does not show the
/// reader, "Ir a mí" is not offered (it would have nowhere to go).
#[sqlx::test(migrations = "./migrations")]
async fn ir_a_mi_hides_when_the_filter_hides_the_reader(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    assert!(control(&body, "Ir a mí").is_some());
    let path = format!("/panel/organigrama?area={}", people.operaciones);
    let (_, body) = page_at(app.clone(), &path, &session).await;
    assert!(!cards(&body).contains(&people.martina.to_string().as_str()));
    assert!(control(&body, "Ir a mí").is_none(), "{body}");
    assert!(control(&body, "Acercar").is_some());
}

/// The element of `html` that opens at byte `start` with `<tag`, up to its
/// own closing tag (nested elements of the same tag counted).
fn whole<'a>(html: &'a str, start: usize, tag: &str) -> &'a str {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut depth = 0;
    let mut at = start;
    loop {
        let next_open = html[at..].find(&open).map(|i| at + i);
        let next_close = html[at..].find(&close).map(|i| at + i).expect("closes");
        match next_open {
            Some(o) if o < next_close => {
                depth += 1;
                at = o + open.len();
            }
            _ => {
                depth -= 1;
                at = next_close + close.len();
                if depth == 0 {
                    return &html[start..at];
                }
            }
        }
    }
}

/// Defects 1 and 2 of L16: a banner never sits over the cards. The two
/// banners the server renders («Mostrando a …» and the área's) are inside
/// the banner row, and that row is not inside the canvas's container (the
/// surface that scrolls and the controls over it). The empty search's
/// banner lives in the same row but only the browser renders it (the
/// search is not in the URL): the browser verification of 23/12 saw it
/// there.
#[sqlx::test(migrations = "./migrations")]
async fn the_banners_sit_above_the_canvas_never_over_the_cards(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;
    for (path, text) in [
        (
            format!("/panel/organigrama?persona={}", people.diego),
            "Mostrando a ",
        ),
        (
            format!("/panel/organigrama?area={}", people.operaciones),
            "3 personas. Las tarjetas punteadas son jefes de otra área.",
        ),
    ] {
        let (_, body) = page_at(app.clone(), &path, &session).await;
        let at = body
            .find(r#"data-organigrama="avisos""#)
            .unwrap_or_else(|| panic!("{path}: the banner row: {body}"));
        let row = whole(&body, body[..at].rfind("<div").unwrap(), "div");
        assert!(row.contains(text), "{path}: the banner in its row: {row}");
        // The canvas's container: the element around the surface.
        let surface = body.find(r#"data-organigrama="lienzo""#).unwrap();
        let section = body[..surface].rfind("<section").unwrap();
        let container = whole(&body, body[..section].rfind("<div").unwrap(), "div");
        assert!(container.contains(r#"data-organigrama="lienzo""#));
        assert!(
            !container.contains(text),
            "{path}: no banner over the canvas"
        );
        assert!(
            !container.contains(r#"data-organigrama="avisos""#),
            "{path}"
        );
    }
}

/// What the server renders of the área select: the URL's área selected
/// (none: «Todas las áreas»). This passed before the fix of defect 3 of
/// L16 too: keeping the select in step on Back and Forward is the
/// browser's (its value follows the URL), and the browser verification of
/// 23/12 checked it.
#[sqlx::test(migrations = "./migrations")]
async fn the_server_renders_the_urls_area_selected(pool: sqlx::PgPool) {
    let people = seed(&pool).await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), "martina@nexo.test").await;
    let path = format!("/panel/organigrama?area={}", people.operaciones);
    let (_, body) = page_at(app.clone(), &path, &session).await;
    let selected: Vec<&str> = open_tags(&body, "<option")
        .into_iter()
        .filter(|tag| tag.contains(" selected"))
        .collect();
    assert_eq!(selected.len(), 1, "{body}");
    assert_eq!(
        attr(selected[0], "value"),
        Some(people.operaciones.to_string().as_str())
    );
    let (_, body) = page_at(app.clone(), "/panel/organigrama", &session).await;
    let selected: Vec<&str> = open_tags(&body, "<option")
        .into_iter()
        .filter(|tag| tag.contains(" selected"))
        .collect();
    assert_eq!(selected.len(), 1, "{body}");
    assert_eq!(attr(selected[0], "value"), Some(""));
}

/// The page fills the window under the top bar (`--spacing-topbar` plus
/// the main area's padding): that variable must exist in the stylesheet,
/// or the height would not compute and the page would collapse.
#[test]
fn the_page_height_uses_a_variable_the_stylesheet_defines() {
    let css = include_str!("../../../style/tailwind.css");
    assert!(css.contains("--spacing-topbar:"), "style/tailwind.css");
    let page = include_str!("../../orgchart/canvas.rs");
    assert!(page.contains("h-[calc(100dvh-var(--spacing-topbar)-3rem)]"));
}

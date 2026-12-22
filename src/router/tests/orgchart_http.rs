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

/// POSTs the chart's server function.
async fn chart(app: axum::Router, session: Option<&str>) -> (StatusCode, String) {
    let response = form_post(app, OrgChart::PATH, "", session).await;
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
        assert_eq!(answer["today"], "2026-12-22");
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
    let layer = open_tags(&body, "pointer-events-none absolute");
    assert_eq!(layer.len(), 1, "{body}");
    assert_eq!(attr(layer[0], "width"), Some("944"));
    assert_eq!(attr(layer[0], "height"), Some("708"));
    let start = body.find("pointer-events-none absolute").unwrap();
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

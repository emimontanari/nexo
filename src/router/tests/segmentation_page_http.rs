//! `/admin/segmentacion` and the segmentation on both profiles through HTTP
//! (T4 of `odd/tasks/segmentacion.md`; S1, S4, S8): what the server renders
//! for each state of the URL and for each viewer, and the serialized answer
//! of `public_segments`. The states that are not in the URL are proven in
//! `crate::segments::page_tests`; what is written, in
//! `crate::segments::tests`.

use super::*;
use crate::people::tests::person;
use crate::segments::{
    AxisKey, PersonAxes, PublicSegments, ValueCandidates, ValueKey, AXIS_NOT_FOUND, VALUE_ARCHIVED,
    VALUE_NOT_FOUND,
};
use leptos::serde_json::{from_str, Value};

const PAGE: &str = "/admin/segmentacion";

/// An axis of `tenant` with `values`, in order: the key of each value.
async fn axis(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    name: &str,
    visibility: &str,
    values: &[&str],
) -> Vec<ValueKey> {
    let axis: Uuid = sqlx::query_scalar(
        "INSERT INTO segment_axes (tenant_id, name, visibility, position) \
         SELECT $1, $2, $3, count(*) + 1 FROM segment_axes WHERE tenant_id = $1 RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .bind(visibility)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut keys = Vec::new();
    for (position, value) in (1i32..).zip(values) {
        let id = sqlx::query_scalar(
            "INSERT INTO segment_values (tenant_id, axis_id, name, position) \
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(tenant)
        .bind(axis)
        .bind(value)
        .bind(position)
        .fetch_one(pool)
        .await
        .unwrap();
        keys.push(ValueKey {
            axis: AxisKey::Custom(axis),
            id,
        });
    }
    keys
}

async fn hold(pool: &sqlx::PgPool, tenant: Uuid, person: Uuid, value: ValueKey) {
    let AxisKey::Custom(axis) = value.axis else {
        panic!("a value of the system");
    };
    sqlx::query(
        "INSERT INTO employee_segments (tenant_id, employee_id, axis_id, value_id) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(tenant)
    .bind(person)
    .bind(axis)
    .bind(value.id)
    .execute(pool)
    .await
    .unwrap();
}

async fn run(pool: &sqlx::PgPool, statement: &str, id: Uuid) {
    sqlx::query(statement).bind(id).execute(pool).await.unwrap();
}

async fn demo_person(pool: &sqlx::PgPool, first: &str, last: &str, email: &str) -> Uuid {
    person(pool, DEMO_ORG_ID, first, last, email, "2024-03-01").await
}

/// The page at `query` for `session`: always whole, valid and with one
/// title.
async fn page(app: &axum::Router, query: &str, session: &str) -> String {
    let (status, _, body) = page_get(app.clone(), &format!("{PAGE}{query}"), Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{query}");
    assert_eq!(body.matches("<h1").count(), 1, "{query}: one title");
    assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{query}");
    body
}

fn has(body: &str, texts: &[&str]) {
    for text in texts {
        assert!(body.contains(text), "{text}: {body}");
    }
}

fn lacks(body: &str, texts: &[&str]) {
    for text in texts {
        assert!(!body.contains(text), "{text}: {body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_page_lists_every_axis_of_its_company(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    // No axis of its own yet.
    let body = page(&app, "", &admin).await;
    has(
        &body,
        &[
            ">Segmentación</h1>",
            crate::segments::page::SUBTITLE,
            crate::segments::page::COUNTING,
            ">Área</h2>",
            ">Puesto</h2>",
            ">Sede</h2>",
            "Administrar en Ajustes › Áreas",
            "Administrar en Ajustes › Puestos",
            "Administrar en Ajustes › Sedes",
            r#"href="/admin/ajustes?tab=sedes""#,
            "Sumá las que use tu organización",
        ],
    );
    assert_eq!(body.matches(">De sistema<").count(), 3, "{body}");
    lacks(&body, &["aria-modal=\"true\" aria-labelledby=\"seg-"]);

    let norte = axis(
        &pool,
        DEMO_ORG_ID,
        "Proyecto",
        "propia_y_admin",
        &["Norte", "Sur"],
    )
    .await[0];
    let ana = demo_person(&pool, "Ana", "Paz", "ana@nexo.test").await;
    let gone = demo_person(&pool, "Eva", "Gil", "eva@nexo.test").await;
    run(
        &pool,
        "UPDATE employees SET status = 'inactive' WHERE id = $1",
        gone,
    )
    .await;
    hold(&pool, DEMO_ORG_ID, ana, norte).await;
    hold(&pool, DEMO_ORG_ID, gone, norte).await;
    let other = seed_org(&pool, "otra").await;
    axis(&pool, other, "Ajena", "todos", &["De ellos"]).await;
    let body = page(&app, "", &admin).await;
    has(
        &body,
        &[
            ">Proyecto</h2>",
            "Visibilidad: La propia persona y administradores",
            ">Norte</span>",
            r#"aria-label="Ver las 2 personas de Norte, 1 desactivada""#,
            r#"aria-label="Agregar personas a Sur""#,
        ],
    );
    lacks(&body, &["Ajena", "De ellos", "Sumá las que use"]);
    // What names no value opens nothing.
    for query in ["?ver=otra", "?ver=", "?agregar=si", "?buscar=ana"] {
        let body = page(&app, query, &admin).await;
        lacks(&body, &["seg-personas"]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_people_of_a_value_in_every_state_of_the_url(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let values = axis(
        &pool,
        DEMO_ORG_ID,
        "Convenio",
        "todos",
        &["Comercio", "Camioneros", "Vacío", "Viejo"],
    )
    .await;
    let [comercio, camioneros, vacio, viejo] = values[..] else {
        panic!("four values");
    };
    run(
        &pool,
        "UPDATE segment_values SET archived_at = now() WHERE id = $1",
        viejo.id,
    )
    .await;
    for n in 0..11 {
        let id = demo_person(
            &pool,
            &format!("Persona {n:02}"),
            "Prueba",
            &format!("p{n:02}@nexo.test"),
        )
        .await;
        hold(&pool, DEMO_ORG_ID, id, comercio).await;
    }
    let dario = demo_person(&pool, "Darío", "Quiroga", "dario@nexo.test").await;
    hold(&pool, DEMO_ORG_ID, dario, comercio).await;
    run(
        &pool,
        "UPDATE employees SET status = 'inactive' WHERE id = $1",
        dario,
    )
    .await;
    let nicolas = demo_person(&pool, "Nicolás", "Paz", "nicolas@nexo.test").await;
    hold(&pool, DEMO_ORG_ID, nicolas, camioneros).await;
    demo_person(&pool, "Nicole", "Ferrari", "nicole@nexo.test").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let at = |value: ValueKey, rest: &str| format!("?ver={}{rest}", value.slug());

    // The list: ten of them, the rest with "Cargar más".
    let body = page(&app, &at(comercio, ""), &admin).await;
    let dialog = open_tags(&body, r#"aria-labelledby="seg-personas-titulo""#);
    assert_eq!(dialog.len(), 1, "{body}");
    assert_eq!(attr(dialog[0], "role"), Some("dialog"));
    has(
        &body,
        &[
            r#"id="seg-personas-titulo""#,
            "Personas de Comercio",
            "Convenio · 12 personas, 1 desactivada",
            r#"aria-label="Buscar por nombre o email""#,
            "Darío Quiroga",
            ">Desactivado<",
            "dario@nexo.test",
            r#"aria-label="Quitar a Darío Quiroga""#,
            "Persona 08 Prueba",
            ">Cargar más<",
            "10 de 12",
        ],
    );
    lacks(&body, &["Persona 09 Prueba", "Nicolás"]);
    // The grid is still behind, and the way out is a link.
    assert!(body.contains(">Convenio</h2>"), "{body}");
    let add = open_tags(&body, r#"id="seg-agregar""#)[0].replace("&amp;", "&");
    assert_eq!(
        attr(&add, "href"),
        Some(format!("{PAGE}{}", at(comercio, "&agregar=si")).as_str())
    );

    // A search, marked in the names; one that finds nobody.
    let body = page(&app, &at(comercio, "&buscar=persona%2000"), &admin).await;
    has(&body, &["<mark", "p00@nexo.test", "1 de 1"]);
    lacks(&body, &["p01@nexo.test"]);
    let input = open_tags(&body, r#"id="seg-personas-buscar""#)[0];
    assert_eq!(attr(input, "value"), Some("persona 00"));
    let body = page(&app, &at(comercio, "&buscar=rodrigues"), &admin).await;
    has(
        &body,
        &[
            "No encontramos a nadie con «rodrigues»",
            "Buscamos entre las 12 personas de este valor. Probá con otro nombre o con el email.",
            "Borrar búsqueda",
        ],
    );

    let body = page(&app, &at(camioneros, "&buscar=rodrigues"), &admin).await;
    has(
        &body,
        &["Buscamos en la única persona de este valor. Probá con otro nombre o con el email."],
    );

    // Nobody yet.
    let body = page(&app, &at(vacio, ""), &admin).await;
    has(
        &body,
        &[
            "Personas de Vacío",
            "Convenio · 0 personas",
            "Nadie tiene este valor todavía",
            "Agregá personas desde acá o desde el perfil de cada una.",
        ],
    );

    // Adding: what to type; who is found, with the value they have now.
    let body = page(&app, &at(comercio, "&agregar=si"), &admin).await;
    has(
        &body,
        &[
            ">Agregar persona</h2>",
            "Convenio · Comercio",
            r#"aria-label="Volver a la lista""#,
            "Buscá a quién agregar",
            "Aparecen las personas activas. Cada persona tiene un solo valor de Convenio.",
        ],
    );
    let body = page(&app, &at(comercio, "&agregar=si&buscar=nico"), &admin).await;
    has(
        &body,
        &[
            "Hoy: Camioneros",
            r#"aria-label="Cambiar el valor de Nicolás Paz""#,
            "Sin valor de Convenio",
            r#"aria-label="Agregar a Nicole Ferrari""#,
        ],
    );
    let body = page(&app, &at(comercio, "&agregar=si&buscar=p01"), &admin).await;
    has(&body, &["Ya lo tiene"]);
    lacks(&body, &["Agregar a Persona"]);
    let body = page(&app, &at(comercio, "&agregar=si&buscar=dario"), &admin).await;
    has(
        &body,
        &[
            "No hay personas activas con «dario»",
            "Probá con otro nombre o con el email.",
        ],
    );
    lacks(&body, &["dario@nexo.test"]);
    let body = page(&app, &at(comercio, "&agregar=si&buscar=prueba"), &admin).await;
    has(
        &body,
        &["Hay más personas: escribí más del nombre o el email."],
    );

    // Archived (S8): its people, nobody to add.
    let body = page(&app, &at(viejo, ""), &admin).await;
    has(&body, &["Personas de Viejo", ">Archivado<"]);
    lacks(&body, &[r#"id="seg-agregar""#]);
    let body = page(&app, &at(viejo, "&agregar=si&buscar=nico"), &admin).await;
    has(&body, &[VALUE_ARCHIVED]);
    lacks(&body, &["nicolas@nexo.test"]);

    // Of nobody, or another company's: the same answer.
    let other = seed_org(&pool, "otra").await;
    let theirs = axis(&pool, other, "Ajena", "todos", &["De ellos"]).await[0];
    let unknown = ValueKey {
        axis: comercio.axis,
        id: Uuid::new_v4(),
    };
    for value in [theirs, unknown] {
        for rest in ["", "&agregar=si&buscar=nico"] {
            let body = page(&app, &at(value, rest), &admin).await;
            has(&body, &[VALUE_NOT_FOUND]);
            lacks(&body, &["Ajena", "De ellos", "nicolas@nexo.test"]);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_value_of_the_system_is_only_read(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let ana = demo_person(&pool, "Ana", "Paz", "ana@nexo.test").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    for (axis, table, column, note) in [
        (
            AxisKey::Area,
            "departments",
            "department_id",
            "El área de cada persona se cambia desde su perfil.",
        ),
        (
            AxisKey::Position,
            "positions",
            "position_id",
            "El puesto de cada persona se cambia desde su perfil.",
        ),
        (
            AxisKey::Location,
            "locations",
            "location_id",
            "La sede de cada persona se cambia desde su perfil.",
        ),
    ] {
        let id: Uuid = sqlx::query_scalar(&format!(
            "INSERT INTO {table} (tenant_id, name) VALUES ($1, 'Depósito') RETURNING id"
        ))
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(&format!("UPDATE employees SET {column} = $1 WHERE id = $2"))
            .bind(id)
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();
        let value = ValueKey { axis, id }.slug();
        for rest in ["", "&agregar=si"] {
            let body = page(&app, &format!("?ver={value}{rest}"), &admin).await;
            has(
                &body,
                &[
                    "Personas de Depósito",
                    "Esta lista es solo para consultar.",
                    note,
                    r#"aria-label="Ver el perfil de Ana Paz""#,
                ],
            );
            assert!(
                body.replace("&amp;", "&").contains(&format!(
                    r#"href="/admin/usuarios?perfil={ana}&seccion=trabajo""#
                )),
                "{body}"
            );
            lacks(&body, &[r#"id="seg-agregar""#, "Quitar a Ana"]);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn whoever_is_not_rrhh_gets_only_the_refusal(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    seed_linked_user(&pool, DEMO_ORG_ID, "legajo@nexo.test", "employee").await;
    let norte = axis(&pool, DEMO_ORG_ID, "Proyecto", "todos", &["Norte"]).await[0];
    let ana = demo_person(&pool, "Ana", "Paz", "ana@nexo.test").await;
    hold(&pool, DEMO_ORG_ID, ana, norte).await;
    let app = test_router(pool.clone());
    let queries = [
        String::new(),
        format!("?ver={}", norte.slug()),
        format!("?ver={}&agregar=si&buscar=ana", norte.slug()),
    ];
    for query in &queries {
        let (status, location, body) = page_get(app.clone(), &format!("{PAGE}{query}"), None).await;
        assert_eq!(status, StatusCode::FOUND, "{query}");
        assert_eq!(location.as_deref(), Some("/acceso"));
        lacks(&body, &["Norte", "Proyecto"]);
        for email in [leader, employee, "legajo@nexo.test"] {
            let session = login(app.clone(), email).await;
            let (_, _, body) =
                page_get(app.clone(), &format!("{PAGE}{query}"), Some(&session)).await;
            assert!(denied_notice(&body).is_some(), "{email} {query}: {body}");
            lacks(&body, &["Norte", "Proyecto", "ana@nexo.test", "seg-", PAGE]);
        }
    }
    // Its entry of the navigation: RR.HH.'s, and the current one there.
    let session = login(app.clone(), admin).await;
    let body = page(&app, "", &session).await;
    assert!(
        links(sidebar(&body)).contains(&(PAGE.to_owned(), true)),
        "{body}"
    );
    // The functions the page asks for beyond those of T3.
    let session = login(app.clone(), leader).await;
    for (path, body) in [
        (
            ValueCandidates::PATH,
            leptos::serde_json::json!({"value": norte, "search": "ana"}),
        ),
        (PersonAxes::PATH, leptos::serde_json::json!({"person": ana})),
    ] {
        for (session, message) in [
            (Some(&session), DENIED),
            (None, "Necesitás iniciar sesión."),
        ] {
            let mut request = Request::builder()
                .method("POST")
                .uri(path)
                .header(CONTENT_TYPE, "application/json");
            if let Some(session) = session {
                request = request.header(COOKIE, format!("nexo_session={session}"));
            }
            let request = request.body(Body::from(body.to_string())).unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            let text = body_text(response).await;
            assert!(text.contains(message), "{path}: {text}");
            lacks(&text, &["ana@nexo.test", "Norte", AXIS_NOT_FOUND]);
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_console_profile_has_the_card_and_its_form(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let ana = demo_person(&pool, "Ana", "Paz", "ana@nexo.test").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let get = |rest: &'static str| {
        let (app, admin) = (app.clone(), admin.clone());
        async move {
            let path = format!("/admin/usuarios?perfil={ana}&seccion=trabajo{rest}");
            let (status, _, body) = page_get(app, &path, Some(&admin)).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{rest}");
            body
        }
    };
    let body = get("").await;
    has(
        &body,
        &[
            ">Segmentación</h3>",
            "No hay otras segmentaciones para asignar.",
        ],
    );
    let values = axis(
        &pool,
        DEMO_ORG_ID,
        "Proyecto",
        "solo_admin",
        &["Norte", "Sur", "Viejo"],
    )
    .await;
    hold(&pool, DEMO_ORG_ID, ana, values[0]).await;
    run(
        &pool,
        "UPDATE segment_values SET archived_at = now() WHERE name <> 'Sur' AND tenant_id = $1",
        DEMO_ORG_ID,
    )
    .await;
    let body = get("").await;
    has(
        &body,
        &[
            ">Proyecto</dt>",
            "Norte",
            ">Archivado<",
            "Solo administradores",
            r#"aria-label="Editar segmentación""#,
        ],
    );
    lacks(&body, &["Sin asignar</option>"]);
    let body = get("&editar=segmentacion").await;
    has(
        &body,
        &[
            ">Sin asignar</option>",
            ">Norte (archivado)</option>",
            ">Sur</option>",
            ">Guardar cambios<",
        ],
    );
    // Archived and not theirs: not offered. The other card stays as it is.
    lacks(&body, &["Viejo", ">Editar trabajo</h3>"]);
    has(&body, &[">Puesto y equipo</h3>"]);
    // Its other section does not have it.
    let path = format!("/admin/usuarios?perfil={ana}&seccion=general");
    let (_, _, body) = page_get(app.clone(), &path, Some(&admin)).await;
    lacks(&body, &[">Segmentación</h3>"]);
}

/// A resource gets its number where it is created, and the browser counts
/// again while it hydrates: one created after the list's transition gets
/// another number there, and the profile would hydrate without its data
/// (defect 7 of L16 in `odd/tasks/personas.md`). So the profile's resources
/// come before the list's own, which the list creates before its
/// transition.
#[sqlx::test(migrations = "./migrations")]
async fn the_data_of_the_console_profile_is_created_before_the_list(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let ana = demo_person(&pool, "Ana", "Paz", "ana@nexo.test").await;
    axis(&pool, DEMO_ORG_ID, "Proyecto", "todos", &["Norte"]).await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let path = format!("/admin/usuarios?perfil={ana}&seccion=trabajo&editar=segmentacion");
    let (status, _, body) = page_get(app, &path, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK);
    let number = |text: &str| -> u32 {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        digits
            .parse()
            .unwrap_or_else(|_| panic!("no number: {text:.40}"))
    };
    // The number of the resource whose answer holds `marker`.
    let resource = |marker: &str| {
        body.split("__RESOLVED_RESOURCES[")
            .skip(1)
            .find(|rest| {
                rest.split("</script>")
                    .next()
                    .is_some_and(|r| r.contains(marker))
            })
            .map(number)
            .unwrap_or_else(|| panic!("no resource with {marker}: {body}"))
    };
    let list = resource(r#"{\"rows\":"#);
    for marker in ["opening_leave_days", "options"] {
        let number = resource(marker);
        assert!(number < list, "{marker}: {number}, the list: {list}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_public_profile_shows_each_viewer_only_what_they_may_see(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    seed_user(&pool, "sin-legajo@nexo.test", "employee").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let leader = seed_linked_user(&pool, DEMO_ORG_ID, "lider@nexo.test", "employee").await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(leader)
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
    let area: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Depósito') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE employees SET department_id = $1 WHERE id = $2")
        .bind(area)
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
    let all = [
        ("Convenio", "todos", "Comercio"),
        ("Proyecto", "propia_y_admin", "Stock"),
        ("Centro de costos", "solo_admin", "Logística"),
    ];
    for (name, visibility, value) in all {
        let key = axis(&pool, DEMO_ORG_ID, name, visibility, &[value]).await[0];
        hold(&pool, DEMO_ORG_ID, ana, key).await;
    }
    axis(&pool, DEMO_ORG_ID, "Turno", "todos", &["Noche"]).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let app = test_router(pool.clone());
    let ask = |id: String, session: Option<String>| {
        let app = app.clone();
        async move {
            let body = form_body(&[("id", id.as_str())]);
            let response = form_post(app, PublicSegments::PATH, &body, session.as_deref()).await;
            let status = response.status();
            (status, body_text(response).await)
        }
    };
    let profile = format!("/panel/personas/{ana}");
    let page = |session: String| {
        let (app, profile) = (app.clone(), profile.clone());
        async move {
            let (status, _, body) = page_get(app, &profile, Some(&session)).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(nesting_violations(&body), Vec::<String>::new());
            body
        }
    };
    let without_card = {
        let session = login(app.clone(), "admin@nexo.test").await;
        let (_, _, body) = page_get(
            app.clone(),
            &format!("/panel/personas/{leader}"),
            Some(&session),
        )
        .await;
        body
    };
    lacks(&without_card, &[">Segmentación</h2>"]);

    for (email, sees) in [
        ("admin@nexo.test", 3),
        ("ana@nexo.test", 2),
        ("lider@nexo.test", 1),
        ("sin-legajo@nexo.test", 1),
    ] {
        let session = login(app.clone(), email).await;
        let (status, text) = ask(ana.to_string(), Some(session.clone())).await;
        assert_eq!(status, StatusCode::OK, "{email}: {text}");
        let answer: Value = from_str(&text).unwrap();
        let axes: Vec<&str> = answer
            .as_array()
            .unwrap()
            .iter()
            .map(|segment| segment["axis"].as_str().unwrap())
            .collect();
        let expected: Vec<&str> = all[..sees].iter().map(|(name, ..)| *name).collect();
        assert_eq!(axes, expected, "{email}");
        let body = page(session).await;
        for (n, (name, visibility, value)) in all.into_iter().enumerate() {
            if n < sees {
                has(&body, &[&format!(">{name}</dt>"), value]);
            } else {
                // Not a trace: neither in the answer nor in the page.
                lacks(&text, &[name, visibility, value]);
                lacks(&body, &[name, value]);
            }
        }
        // Those of the system stay in "Trabajo", once; an axis they have
        // no value of is not there.
        lacks(&text, &["Área", "Depósito", "Turno"]);
        assert_eq!(body.matches(">Área</dt>").count(), 1, "{email}");
        lacks(&body, &["Turno</dt>", "Noche"]);
        let locked = "Así te ven tus compañeros, salvo lo que tiene candado.";
        assert_eq!(body.contains(locked), email == "ana@nexo.test", "{email}");
    }

    // Whoever is nobody to the reader: the same answer as an unknown id,
    // also for RR.HH. and also a deactivated person, as the profile's.
    let admin = login(app.clone(), "admin@nexo.test").await;
    let theirs = login(app.clone(), "admin@otra.test").await;
    let unknown = Uuid::new_v4().to_string();
    let (_, nobody) = ask(unknown, Some(admin.clone())).await;
    assert_eq!(nobody, "null");
    assert_eq!(ask("x".into(), Some(admin.clone())).await.1, nobody);
    assert_eq!(ask(ana.to_string(), Some(theirs)).await.1, nobody);
    run(
        &pool,
        "UPDATE employees SET status = 'inactive' WHERE id = $1",
        ana,
    )
    .await;
    assert_eq!(ask(ana.to_string(), Some(admin)).await.1, nobody);
    let (status, text) = ask(ana.to_string(), None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    has(&text, &["Necesitás iniciar sesión."]);
    // Without the directory, nothing.
    sqlx::query("DELETE FROM role_permissions WHERE permission = 'usuarios.ver_directorio'")
        .execute(&pool)
        .await
        .unwrap();
    let session = login(app.clone(), "lider@nexo.test").await;
    let (_, text) = ask(leader.to_string(), Some(session)).await;
    has(&text, &[DENIED]);
}

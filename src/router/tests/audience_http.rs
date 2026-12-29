//! Audiences by segment through HTTP (T5 of `odd/tasks/segmentacion.md`;
//! S2, S5, S9): the editor of Noticias and the composer of the Muro with the
//! axes each account may use, publishing as their forms do, and what the
//! pages say of an audience to each reader.

use super::*;
use crate::comms::{CreatePost, OLD_FORM};
use crate::segments::audience::{Audience, REACHES_NOBODY};
use crate::segments::audience_picker::AXES_UNAVAILABLE;
use crate::segments::{AxisKey, ValueKey, VALUE_NOT_FOUND};

/// An axis of the demo company with one value, and whoever has it.
async fn axis(
    pool: &sqlx::PgPool,
    name: &str,
    visibility: &str,
    value: &str,
    person: Option<Uuid>,
) -> ValueKey {
    let (axis, id): (Uuid, Uuid) = sqlx::query_as(
        "WITH a AS (INSERT INTO segment_axes (tenant_id, name, visibility, position) \
                    SELECT $1, $2, $3, count(*) + 1 FROM segment_axes WHERE tenant_id = $1 \
                    RETURNING id) \
         INSERT INTO segment_values (tenant_id, axis_id, name, position) \
         SELECT $1, id, $4, 1 FROM a RETURNING axis_id, id",
    )
    .bind(DEMO_ORG_ID)
    .bind(name)
    .bind(visibility)
    .bind(value)
    .fetch_one(pool)
    .await
    .unwrap();
    if let Some(person) = person {
        sqlx::query(
            "INSERT INTO employee_segments (tenant_id, employee_id, axis_id, value_id) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(DEMO_ORG_ID)
        .bind(person)
        .bind(axis)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    }
    ValueKey {
        axis: AxisKey::Custom(axis),
        id,
    }
}

async fn page(app: &axum::Router, path: &str, session: &str) -> String {
    let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}");
    assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    body
}

async fn publish(
    app: &axum::Router,
    session: &str,
    pairs: &[(&str, &str)],
) -> (StatusCode, String) {
    let response = form_post(
        app.clone(),
        CreatePost::PATH,
        &form_body(pairs),
        Some(session),
    )
    .await;
    let status = response.status();
    (status, body_text(response).await)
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
async fn each_account_composes_with_the_axes_it_may_use(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    axis(&pool, "Proyecto", "todos", "Norte", Some(ana)).await;
    axis(&pool, "Centro", "solo_admin", "Uno", Some(ana)).await;
    axis(&pool, "Turno", "todos", "Noche", None).await;
    sqlx::query("UPDATE segment_values SET archived_at = now() WHERE name = 'Noche'")
        .execute(&pool)
        .await
        .unwrap();
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let colleague = login(app.clone(), "ana@nexo.test").await;

    // Noticias: the editor in place, only for who publishes them.
    let body = page(&app, "/panel/noticias", &admin).await;
    has(
        &body,
        &[
            r#"data-noticias="editor""#,
            ">Nueva noticia</h2>",
            ">Audiencia</legend>",
            "Toda la empresa",
            "Segmentar",
            "Alcance: 2 personas",
            "Fijar arriba del canal",
            "Publicar noticia",
        ],
    );
    lacks(&body, &["Visible para", r#"name="department_id""#]);
    let audience = open_tags(&body, r#"name="audience""#);
    assert_eq!(audience.len(), 1, "{body}");
    let pill = open_tags(&body, r#"id="noticia-alcance""#)[0];
    assert!(pill.starts_with("<button"), "RR.HH. sees who: {pill}");
    let body = page(&app, "/panel/noticias", &colleague).await;
    lacks(
        &body,
        &[
            r#"data-noticias="editor""#,
            "Segmentar",
            "Alcance",
            "Centro",
        ],
    );

    // The Muro: what each one is offered travels with the page; an axis
    // they may not see does not, nor an axis whose values are archived.
    let body = page(&app, "/panel/muro", &admin).await;
    has(&body, &["Proyecto", "Norte", "Centro", "Uno"]);
    let pill = open_tags(&body, r#"id="muro-alcance""#)[0];
    assert!(pill.starts_with("<button"), "{pill}");
    let body = page(&app, "/panel/muro", &colleague).await;
    has(&body, &["Proyecto", "Norte", "Alcance: 2 personas"]);
    lacks(&body, &["Centro", "Uno<", "Turno<", "Noche"]);
}

/// A page loaded before audiences by segment says whom it is for in
/// `department_id` and sends no audience: what was for one área must not
/// reach everybody. Blank, its author chose the whole company.
#[sqlx::test(migrations = "./migrations")]
async fn a_form_from_before_the_audiences_never_reaches_more_people(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let area: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Depósito') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let area = area.to_string();
    let everyone = Audience::Everyone.to_field();
    let forms = [(&ana, "post"), (&admin, "post"), (&admin, "news")];
    let old = |kind: &'static str, department: &str| {
        [
            ("kind", kind.to_owned()),
            ("title", "Aviso".to_owned()),
            ("body", "Escrito antes".to_owned()),
            ("department_id", department.to_owned()),
        ]
    };
    // For one área: refused, and nothing written.
    for (session, kind) in forms {
        let form = old(kind, &area);
        let mut form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        for _ in 0..2 {
            let (status, text) = publish(&app, session, &form).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
            assert!(text.contains(OLD_FORM), "{text}");
            // Nor with an audience beside it.
            form.push(("audience", &everyone));
        }
    }
    let written: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM posts) + (SELECT count(*) FROM audiences)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, 0);
    // For everybody: published, to everybody.
    for (session, kind) in forms {
        let form = old(kind, "");
        let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let (status, text) = publish(&app, session, &form).await;
        assert_eq!(status, StatusCode::OK, "{text}");
    }
    let everybody: i64 = sqlx::query_scalar("SELECT count(*) FROM posts WHERE audience_id IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(everybody, 3);
}

/// When the axes cannot be read, the news can still go to everybody.
#[sqlx::test(migrations = "./migrations")]
async fn the_news_editor_works_without_the_axes(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let body = page(&app, "/panel/noticias", &admin).await;
    lacks(&body, &[AXES_UNAVAILABLE]);
    sqlx::query("ALTER TABLE segment_values RENAME TO segment_values_away")
        .execute(&pool)
        .await
        .unwrap();
    let body = page(&app, "/panel/noticias", &admin).await;
    has(
        &body,
        &[
            r#"data-noticias="editor""#,
            "Toda la empresa",
            "Alcance: 1 persona<",
            AXES_UNAVAILABLE,
            "Publicar noticia",
        ],
    );
    let segment = open_tags(&body, r#"value="segmentar""#)[0];
    assert!(segment.contains(" disabled"), "{segment}");
    let everyone = open_tags(&body, r#"value="todos""#)[0];
    assert!(everyone.contains(" checked"), "{everyone}");
    let (status, text) = publish(
        &app,
        &admin,
        &[
            ("kind", "news"),
            ("audience", &Audience::Everyone.to_field()),
            ("body", "Para todos"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_forms_publish_to_their_audience(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let norte = axis(&pool, "Proyecto", "todos", "Norte", Some(ana)).await;
    let uno = axis(&pool, "Centro", "solo_admin", "Uno", Some(ana)).await;
    let nadie = axis(&pool, "Turno", "todos", "Noche", None).await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let beto = login(app.clone(), "beto@nexo.test").await;
    let to = |value: ValueKey| Audience::of(vec![value]).to_field();

    // As the news editor sends it: also the radios of the selector, which
    // mean nothing to the server.
    let (status, text) = publish(
        &app,
        &admin,
        &[
            ("kind", "news"),
            ("audience", &to(norte)),
            ("title", "Aviso del norte"),
            ("body", "Texto"),
            ("audiencia-modo", "segmentar"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, text) = publish(
        &app,
        &admin,
        &[
            ("kind", "post"),
            ("audience", &to(uno)),
            ("body", "Del centro"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    // The forms without a selector (a greeting) are for everybody.
    let (status, text) = publish(&app, &beto, &[("kind", "post"), ("body", "Feliz cumple")]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    // Refused in Spanish, and nothing written.
    for (session, value, message) in [
        (&beto, uno, VALUE_NOT_FOUND),
        (&beto, nadie, REACHES_NOBODY),
        (&admin, nadie, REACHES_NOBODY),
    ] {
        let (status, text) = publish(
            &app,
            session,
            &[
                ("kind", "post"),
                ("audience", &to(value)),
                ("body", "No va"),
            ],
        )
        .await;
        assert_eq!(status, crate::refusals::status_of(message), "{text}");
        assert!(text.contains(message), "{text}");
    }
    let posts: i64 = sqlx::query_scalar("SELECT count(*) FROM posts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(posts, 3);

    // What each reader finds, and what they are told.
    let news = page(&app, "/panel/noticias", &ana).await;
    has(&news, &["Aviso del norte", "Proyecto: Norte"]);
    lacks(
        &page(&app, "/panel/noticias", &beto).await,
        &["Aviso del norte"],
    );
    has(
        &page(&app, "/panel/muro", &admin).await,
        &["Del centro", "Centro: Uno", "Feliz cumple"],
    );
    let wall = page(&app, "/panel/muro", &ana).await;
    has(
        &wall,
        &["Del centro", "Audiencia segmentada", "Feliz cumple"],
    );
    lacks(&wall, &["Centro: Uno", "Uno<"]);
    let wall = page(&app, "/panel/muro", &beto).await;
    has(&wall, &["Feliz cumple"]);
    lacks(&wall, &["Del centro", "Audiencia segmentada"]);
}

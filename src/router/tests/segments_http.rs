//! The segmentation through HTTP (T3 of `odd/tasks/segmentacion.md`): its
//! server functions are served, take the typed keys as JSON, and refuse
//! whoever is not RR.HH. of the company. The rules themselves are proven on
//! the database in `crate::segments::tests`.

use super::*;
use crate::segments::{
    AssignPerson, Axis, AxisValue, CreateAxis, CreateValue, HoldersPage, ListAxes, ValuePeople,
    AXIS_NOT_FOUND,
};
use leptos::serde_json::{from_str, json, to_string, Value};

/// POSTs a server function of the segmentation as the page does (JSON).
async fn call(
    app: axum::Router,
    path: &str,
    body: Value,
    session: Option<&str>,
) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/json");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let body = to_string(&body).unwrap();
    let response = app
        .oneshot(builder.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    (status, body_text(response).await)
}

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_segments_its_people_and_nobody_else_does(pool: sqlx::PgPool) {
    let [admin, leader, employee] = seed_roles(&pool).await;
    let other = seed_org(&pool, "otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let session = login(app.clone(), admin).await;
    let create = json!({"name": "Proyecto", "visibility": "SelfAndAdmins"});

    // Signed out, a leader and an employee: refused, nothing written.
    let (status, text) = call(app.clone(), CreateAxis::PATH, create.clone(), None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");
    for email in [leader, employee] {
        let session = login(app.clone(), email).await;
        let (status, text) = call(
            app.clone(),
            CreateAxis::PATH,
            create.clone(),
            Some(&session),
        )
        .await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}");
        assert!(text.contains(DENIED), "{email}: {text}");
        let (_, text) = call(app.clone(), ListAxes::PATH, json!({}), Some(&session)).await;
        assert!(text.contains(DENIED), "{email}: {text}");
    }
    let (status, text) = call(app.clone(), ListAxes::PATH, json!({}), Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let names: Vec<String> = from_str::<Vec<Axis>>(&text)
        .unwrap()
        .into_iter()
        .map(|axis| axis.name)
        .collect();
    assert_eq!(names, ["Área", "Puesto", "Sede"]);

    // RR.HH.: an axis, a value, a person, and the list says so.
    let (status, text) = call(app.clone(), CreateAxis::PATH, create, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let axis: Axis = from_str(&text).unwrap();
    let new_value = json!({"axis": axis.key, "name": "Norte"});
    let theirs = login(app.clone(), "admin@otra.test").await;
    let (status, text) = call(
        app.clone(),
        CreateValue::PATH,
        new_value.clone(),
        Some(&theirs),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text.contains(AXIS_NOT_FOUND), "{text}");
    let (status, text) = call(app.clone(), CreateValue::PATH, new_value, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let value: AxisValue = from_str(&text).unwrap();
    let (status, text) = call(
        app.clone(),
        AssignPerson::PATH,
        json!({"value": value.key, "person": ana}),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, text) = call(
        app.clone(),
        ValuePeople::PATH,
        json!({"value": value.key, "search": "", "after": null}),
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let page: HoldersPage = from_str(&text).unwrap();
    assert_eq!((page.total, page.rows[0].id), (1, ana));
}

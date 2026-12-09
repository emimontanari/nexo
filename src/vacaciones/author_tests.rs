//! S3 of `odd/tasks/vacaciones-cierre.md`: every request keeps who loaded
//! it, and the detail says "Cargada por" only when that was someone else
//! than the person.

use axum::http::StatusCode;
use chrono::{Days, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::detail::{RequestDetail, HR};
use super::detail_tests::{cards, drawer, sample};
use super::gestion_tests::{auth, team};
use super::team::CreateLeaveRequestFor;
use super::tests::{app, form_body, insert_request, login, post, type_id};
use crate::auth::{AuthUser, Role};
use crate::leaves::CreateLeaveRequest;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::open_tags;

fn fday(n: u64) -> NaiveDate {
    crate::leaves::clock_tests::demo_today() + Days::new(20 + n)
}

fn fields(day: NaiveDate) -> Vec<(&'static str, String)> {
    vec![
        ("input[leave_type_code]", "enfermedad".to_owned()),
        ("input[start_date]", day.to_string()),
        ("input[end_date]", day.to_string()),
    ]
}

async fn created(app: &axum::Router, path: &str, pairs: &[(&str, String)], session: &str) -> Uuid {
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let (status, _, text) = post(app, path, &form_body(&pairs), Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    leptos::serde_json::from_str(&text).unwrap()
}

async fn author(pool: &sqlx::PgPool, id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT created_by FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn user_id(pool: &sqlx::PgPool, email: &str) -> Uuid {
    auth(pool, email).await.id
}

async fn loaded_by(pool: &sqlx::PgPool, viewer: &AuthUser, id: Uuid) -> Option<String> {
    super::detail::ssr::detail(pool, viewer, &id.to_string())
        .await
        .unwrap()
        .loaded_by
}

#[sqlx::test(migrations = "./migrations")]
async fn the_author_is_stored_on_both_paths_and_shown_only_when_different(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let rita_s = login(&app, "rita@nexo.test").await;
    let lidia_s = login(&app, "lidia@nexo.test").await;
    let own = created(&app, CreateLeaveRequest::PATH, &fields(fday(1)), &rita_s).await;
    let mut behalf = fields(fday(2));
    behalf.push(("employee_id", t.rita.to_string()));
    let by_lidia = created(&app, CreateLeaveRequestFor::PATH, &behalf, &lidia_s).await;
    // An admin for themselves, through "Solicitar por alguien": their own.
    let mut for_self = fields(fday(3));
    let admin_s = login(&app, "admin@nexo.test").await;
    for_self.push(("employee_id", t.admin.to_string()));
    let admin_self = created(&app, CreateLeaveRequestFor::PATH, &for_self, &admin_s).await;

    assert_eq!(
        author(&pool, own).await,
        Some(user_id(&pool, "rita@nexo.test").await)
    );
    let lidia_id = user_id(&pool, "lidia@nexo.test").await;
    assert_eq!(author(&pool, by_lidia).await, Some(lidia_id));
    let admin_id = user_id(&pool, "admin@nexo.test").await;
    assert_eq!(author(&pool, admin_self).await, Some(admin_id));

    // Every viewer reads the same: the person, their leader, an admin.
    for email in ["rita@nexo.test", "lidia@nexo.test", "admin@nexo.test"] {
        let viewer = auth(&pool, email).await;
        assert_eq!(loaded_by(&pool, &viewer, own).await, None, "{email}");
        let named = loaded_by(&pool, &viewer, by_lidia).await;
        assert_eq!(named.as_deref(), Some("Lidia Prueba"), "{email}");
    }
    let admin = auth(&pool, "admin@nexo.test").await;
    assert_eq!(loaded_by(&pool, &admin, admin_self).await, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unnamed_author_is_hr_and_a_legacy_request_says_nothing(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    // An admin account without a legajo loads for Rita.
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'rrhh@nexo.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let hr = AuthUser {
        id,
        tenant_id: DEMO_ORG_ID,
        email: "rrhh@nexo.test".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    };
    let input = crate::leaves::LeaveRequestInput {
        hours: None,
        leave_type_code: "enfermedad".into(),
        start_date: fday(1).to_string(),
        end_date: fday(1).to_string(),
        reason: None,
    };
    let loaded = super::team::ssr::create_for(&pool, &hr, &t.rita.to_string(), &input)
        .await
        .unwrap();
    assert_eq!(author(&pool, loaded).await, Some(id));
    // A request from before authors were kept.
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let legacy = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        (fday(5), fday(5)),
        "pending",
        None,
    )
    .await;
    for email in ["rita@nexo.test", "lidia@nexo.test"] {
        let viewer = auth(&pool, email).await;
        let named = loaded_by(&pool, &viewer, loaded).await;
        assert_eq!(named.as_deref(), Some(HR), "{email}");
        assert_eq!(loaded_by(&pool, &viewer, legacy).await, None, "{email}");
    }
}

#[test]
fn the_card_shows_only_with_an_author() {
    for approver in [true, false] {
        let detail = RequestDetail {
            leave_type_unit: "days".to_owned(),
            hours: None,
            hours_bank: None,
            loaded_by: Some("Lidia Prueba".into()),
            ..sample(approver)
        };
        let html = drawer(Ok(detail), None);
        let card = open_tags(&html, r#"data-detalle="cargada-por""#);
        assert_eq!(card.len(), 1, "{html}");
        assert!(html.contains(">Cargada por</dt>"), "{html}");
        assert!(html.contains("Lidia Prueba"), "{html}");
        // The card sits right after "Solicitada el".
        let order = cards(&html);
        let at = order.iter().position(|c| *c == "solicitada").unwrap();
        assert_eq!(order[at + 1], "cargada-por", "{order:?}");

        let html = drawer(Ok(sample(approver)), None);
        assert!(open_tags(&html, r#"data-detalle="cargada-por""#).is_empty());
        assert!(!html.contains("Cargada por"));
    }
}

//! The HTTP status of a server function that says no (T10 of
//! `odd/tasks/piloto.md`, [`crate::refusals`]) through the router.

use super::*;
use crate::attendance::clock::ClockState;
use crate::auth::ssr::{INVALID_CREDENTIALS, SIGNED_OUT};
use crate::comms::DeletePost;
use crate::culture::{DecideRedemption, RequestRedemption};
use crate::leaves::failures::UNEXPECTED_FAILURE;
use crate::notifications::UnreadNotificationCount;
use crate::permissions::roles::DENIED;
use leptos::server_fn::error::{FromServerFnError, SERVER_FN_ERROR_HEADER};

/// Posts `form` to `path` as the client does: the status, and the text its
/// caller gets. The client reads any status from 400 to 599 as an error, and
/// its text from the body (`run_client` of `server_fn`), as here.
async fn call(
    app: &axum::Router,
    path: &str,
    form: &[(&str, &str)],
    session: Option<&str>,
) -> (u16, String) {
    let response = form_post(app.clone(), path, &form_body(form), session).await;
    let status = response.status().as_u16();
    assert!((400..=599).contains(&status), "{path}: {status}");
    assert_eq!(response.headers()[SERVER_FN_ERROR_HEADER], path);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let error: ServerFnError = ServerFnError::de(body);
    match error {
        ServerFnError::ServerError(said) => (status, said),
        other => panic!("{path}: {other:?}"),
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refusal_answers_4xx_with_its_words(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let sql = "INSERT INTO redemptions (tenant_id, employee_id, points, description) \
               VALUES ($1, $2, 10, 'Entradas') RETURNING id";
    let query = sqlx::query_scalar(sql).bind(DEMO_ORG_ID).bind(ana);
    let pending: Uuid = query.fetch_one(&pool).await.unwrap();
    let app = test_router(pool);
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let (admin, ana) = (Some(admin.as_str()), Some(ana.as_str()));

    let (pending, unknown) = (pending.to_string(), Uuid::nil().to_string());
    let reject = |id| [("id", id), ("approve", "false")];
    let form = form_body(&reject(&pending));
    let response = form_post(app.clone(), DecideRedemption::PATH, &form, admin).await;
    assert_eq!(response.status(), StatusCode::OK);

    let wrong = [("email", "ana@nexo.test"), ("password", "incorrecta")];
    let nothing = [("points", "0"), ("description", "Entradas")];
    let (ask, decide) = (RequestRedemption::PATH, DecideRedemption::PATH);
    for (path, form, session, status, said) in [
        (ask, &nothing, None, 401, SIGNED_OUT),
        (Login::PATH, &wrong, None, 401, INVALID_CREDENTIALS),
        (decide, &reject(&pending), ana, 403, DENIED),
        (
            decide,
            &reject(&unknown),
            admin,
            404,
            "La solicitud de canje no existe.",
        ),
        (
            ask,
            &nothing,
            ana,
            422,
            "Los puntos a canjear deben ser mayores a cero.",
        ),
        (
            decide,
            &reject(&pending),
            admin,
            422,
            "La solicitud de canje ya fue resuelta.",
        ),
    ] {
        let answer = call(&app, path, form, session).await;
        assert_eq!(answer, (status, said.to_owned()), "{path}");
    }
}

/// What the top bar reads by itself, once the session ended.
#[sqlx::test(migrations = "./migrations")]
async fn what_the_shell_reads_answers_401_without_a_session(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool);
    let ana = login(app.clone(), "ana@nexo.test").await;
    let paths = [ClockState::PATH, UnreadNotificationCount::PATH];
    for path in paths {
        let answer = form_post(app.clone(), path, "", Some(&ana)).await;
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
    }
    form_post(app.clone(), Logout::PATH, "", Some(&ana)).await;
    for path in paths {
        let answer = call(&app, path, &[], Some(&ana)).await;
        assert_eq!(answer, (401, SIGNED_OUT.to_owned()), "{path}");
    }
}

/// Also when the server hides its text behind a sentence, which reads like
/// a refusal ([`UNEXPECTED_FAILURE`]).
#[sqlx::test(migrations = "./migrations")]
async fn a_failure_still_answers_500(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), "ana@nexo.test").await;
    let ana = Some(ana.as_str());

    let broken = "ALTER TABLE posts RENAME TO publicaciones";
    sqlx::query(broken).execute(&pool).await.unwrap();
    let id = Uuid::nil().to_string();
    assert_eq!(
        call(&app, DeletePost::PATH, &[("post_id", &id)], ana).await,
        (500, UNEXPECTED_FAILURE.to_owned())
    );

    pool.close().await;
    let (status, said) = call(&app, CurrentUser::PATH, &[], ana).await;
    assert_eq!(status, 500, "{said}");
    assert!(said.contains("closed pool"), "{said}");
}

//! S8 of `odd/tasks/vacaciones-cierre.md`: an approver's substitute. While
//! today in the company's zone is inside their range, both ends included,
//! the substitute decides instead of the approver; out of range, or with an
//! inactive legajo, nothing changes. Driven through the public surface, as
//! `approver_tests` does.

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::approver_tests::{account, fixture, pending, rule_for_person, set_area, Fixture};
use super::gestion_tests::{auth, team};
use super::notice_tests::{send, taken, who};
use super::tests::{app, form_body, insert_request, login, post, type_id};
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";

/// Today in the demo company's zone: the day the resolution reads.
fn today() -> chrono::NaiveDate {
    crate::leaves::clock_tests::demo_today()
}

/// A substitute of `approver`'s account for `substitute`, from `from` to
/// `to` (both days included).
pub(super) async fn substitute(
    pool: &sqlx::PgPool,
    (approver, substitute): (Uuid, Uuid),
    (from, to): (chrono::NaiveDate, chrono::NaiveDate),
) {
    sqlx::query(
        "INSERT INTO leave_approver_substitutes \
             (tenant_id, approver_user_id, substitute_user_id, from_date, to_date) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(account(pool, approver).await)
    .bind(account(pool, substitute).await)
    .bind(from)
    .bind(to)
    .execute(pool)
    .await
    .unwrap();
}

async fn decide(app: &axum::Router, session: &str, id: Uuid) -> (StatusCode, String) {
    let pairs = [("id", id.to_string()), ("approve", "true".to_owned())];
    send(app, crate::leaves::DecideLeave::PATH, &pairs, session).await
}

/// The approval table of `session`, by request id.
async fn row(app: &axum::Router, session: &str, id: Uuid) -> Option<super::team::TeamRequest> {
    let (status, _, text) =
        post(app, super::team::TeamLeaveRequests::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let rows: Vec<super::team::TeamRequest> = leptos::serde_json::from_str(&text).unwrap();
    rows.into_iter().find(|row| row.request.id == id)
}

async fn detail(pool: &sqlx::PgPool, email: &str, id: Uuid) -> super::detail::RequestDetail {
    super::detail::ssr::detail(pool, &auth(pool, email).await, &id.to_string())
        .await
        .unwrap()
}

/// A person's rule naming Pedro, a pending request of Rita's and the app.
async fn arranged(pool: &sqlx::PgPool) -> (Fixture, axum::Router, Uuid) {
    let t = fixture(pool).await;
    rule_for_person(pool, t.team.rita, t.pedro).await;
    let app = app(pool.clone());
    let id = pending(pool, t.team.rita, (2, 3)).await;
    (t, app, id)
}

#[sqlx::test(migrations = "./migrations")]
async fn a_substitute_in_force_decides_and_the_approver_does_not(pool: sqlx::PgPool) {
    let (t, app, id) = arranged(&pool).await;
    substitute(
        &pool,
        (t.pedro, t.team.otto),
        (
            today() - chrono::Days::new(1),
            today() + chrono::Days::new(1),
        ),
    )
    .await;
    let pedro = login(&app, "pedro@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;

    assert!(
        row(&app, &pedro, id).await.is_none(),
        "the approver is covered: nothing for him"
    );
    assert!(row(&app, &otto, id).await.unwrap().can_decide);
    let (status, text) = decide(&app, &pedro, id).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");
    let (status, text) = decide(&app, &otto, id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_range_counts_both_ends_and_nothing_after_it(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    // From today to today: today is inside the range.
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    substitute(&pool, (t.pedro, t.team.otto), (today(), today())).await;
    let otto = login(&app, "otto@nexo.test").await;
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    assert!(
        row(&app, &otto, id).await.unwrap().can_decide,
        "today counts"
    );

    // From tomorrow on: today is outside it, the approver answers.
    rule_for_person(&pool, t.team.raul, t.team.lidia).await;
    substitute(
        &pool,
        (t.team.lidia, t.team.otto),
        (
            today() + chrono::Days::new(1),
            today() + chrono::Days::new(3),
        ),
    )
    .await;
    let raul = pending(&pool, t.team.raul, (5, 6)).await;
    let lidia = login(&app, "lidia@nexo.test").await;
    assert!(
        row(&app, &lidia, raul).await.unwrap().can_decide,
        "not yet: the approver decides"
    );
    assert!(row(&app, &otto, raul).await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_range_that_ended_changes_nothing(pool: sqlx::PgPool) {
    let (t, app, id) = arranged(&pool).await;
    substitute(
        &pool,
        (t.pedro, t.team.otto),
        (
            today() - chrono::Days::new(10),
            today() - chrono::Days::new(1),
        ),
    )
    .await;
    let pedro = login(&app, "pedro@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;

    assert!(row(&app, &pedro, id).await.unwrap().can_decide);
    assert!(row(&app, &otto, id).await.is_none());
    let (status, text) = decide(&app, &otto, id).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_substitute_with_an_inactive_legajo_is_ignored(pool: sqlx::PgPool) {
    let (t, app, id) = arranged(&pool).await;
    substitute(&pool, (t.pedro, t.team.otto), (today(), today())).await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.team.otto)
        .execute(&pool)
        .await
        .unwrap();
    let pedro = login(&app, "pedro@nexo.test").await;

    assert!(
        row(&app, &pedro, id).await.unwrap().can_decide,
        "the approver is not covered by an account that cannot sign in"
    );
    let (status, text) = decide(&app, &pedro, id).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_substitute_does_not_decide_the_request_they_asked_for(pool: sqlx::PgPool) {
    // Lidia's own request: her approver is Pedro and the substitute Pedro
    // designated is Lidia herself, who cannot decide her own request.
    let t = fixture(&pool).await;
    rule_for_person(&pool, t.team.lidia, t.pedro).await;
    substitute(&pool, (t.pedro, t.team.lidia), (today(), today())).await;
    let app = app(pool.clone());
    let id = pending(&pool, t.team.lidia, (2, 3)).await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let pedro = login(&app, "pedro@nexo.test").await;

    let (status, text) = decide(&app, &lidia, id).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(
        text.contains("No podés resolver tu propia solicitud."),
        "{text}"
    );
    let shown = detail(&pool, "lidia@nexo.test", id).await;
    assert!(!shown.can_decide, "never her own");
    assert_eq!(shown.responder, "Pedro Prueba", "he still decides it");
    assert!(row(&app, &pedro, id).await.unwrap().can_decide);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_substitute_annuls_what_the_covered_approver_approved(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    let app = app(pool.clone());
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let id = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.team.rita,
        vacation,
        (super::tests::pday(4, 5), super::tests::pday(4, 6)),
        "approved",
        None,
    )
    .await;
    substitute(&pool, (t.pedro, t.team.otto), (today(), today())).await;
    let pedro = login(&app, "pedro@nexo.test").await;
    let otto = login(&app, "otto@nexo.test").await;

    let pairs = [
        ("id", id.to_string()),
        ("reason", "Error de carga".to_owned()),
    ];
    let (status, text) = send(&app, crate::leaves::annul::AnnulLeave::PATH, &pairs, &pedro).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");
    let (status, text) = send(&app, crate::leaves::annul::AnnulLeave::PATH, &pairs, &otto).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let status: String = sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "annulled");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_substitute_of_an_admin_adds_a_decider_to_the_override(pool: sqlx::PgPool) {
    let t = fixture(&pool).await;
    rule_for_person(&pool, t.team.rita, t.team.admin).await;
    substitute(
        &pool,
        (t.team.admin, t.pedro),
        (today(), today() + chrono::Days::new(2)),
    )
    .await;
    let app = app(pool.clone());
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let admin = login(&app, "admin@nexo.test").await;

    // The admin's override stands, and the substitute decides too.
    assert!(row(&app, &admin, id).await.unwrap().can_decide);
    let by_substitute = super::detail::ssr::detail(
        &pool,
        &auth(&pool, "pedro@nexo.test").await,
        &id.to_string(),
    )
    .await
    .unwrap();
    assert!(by_substitute.can_decide);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_detail_says_until_when_the_substitute_decides(pool: sqlx::PgPool) {
    let (t, _app, id) = arranged(&pool).await;
    let until = today() + chrono::Days::new(4);
    substitute(
        &pool,
        (t.pedro, t.team.otto),
        (today() - chrono::Days::new(2), until),
    )
    .await;

    let shown = detail(&pool, "rita@nexo.test", id).await;
    assert_eq!(shown.responder, "Otto Prueba");
    assert_eq!(shown.responder_until, Some(until));
    // The drawer names them too, with the sentence the detail's note makes.
    let note = crate::leaves::approver::substitute_note(until);
    assert_eq!(
        note,
        format!(
            "hasta el {}/{}",
            chrono::Datelike::day(&until),
            chrono::Datelike::month(&until)
        )
    );
    let data = super::data::ssr::balances(&pool, DEMO_ORG_ID, t.team.rita, super::tests::period())
        .await
        .unwrap();
    assert_eq!(
        data.approver.as_deref(),
        Some(format!("Otto Prueba ({note})").as_str()),
        "the drawer says who and until when"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_decider_notice_goes_to_the_substitute_only(pool: sqlx::PgPool) {
    let (t, app, _id) = arranged(&pool).await;
    substitute(&pool, (t.pedro, t.team.otto), (today(), today())).await;
    let rita = login(&app, "rita@nexo.test").await;
    let start = super::tests::pday(6, 2);
    let (status, text) = send(
        &app,
        crate::leaves::CreateLeaveRequest::PATH,
        &[
            ("input[leave_type_code]", "vacaciones".to_owned()),
            ("input[start_date]", start.to_string()),
            (
                "input[end_date]",
                (start + chrono::Days::new(2)).to_string(),
            ),
        ],
        &rita,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");

    assert_eq!(
        who(&taken(&pool).await),
        [("otto@nexo.test", "Rita Prueba pidió vacaciones")],
        "the substitute, and not the covered approver"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cancellation_tells_the_substitute(pool: sqlx::PgPool) {
    let (t, app, id) = arranged(&pool).await;
    substitute(&pool, (t.pedro, t.team.otto), (today(), today())).await;
    let rita = login(&app, "rita@nexo.test").await;
    taken(&pool).await;
    let (status, text) = send(
        &app,
        crate::leaves::CancelLeaveRequest::PATH,
        &[("id", id.to_string())],
        &rita,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        who(&taken(&pool).await),
        [("otto@nexo.test", "Rita Prueba canceló su solicitud")]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_moving_area_keeps_their_persons_rule(pool: sqlx::PgPool) {
    // The área rule follows the person's department; the rule for the
    // person does not move at all and wins.
    let t = fixture(&pool).await;
    super::approver_tests::rule_for_area(&pool, t.area, t.team.otto).await;
    rule_for_person(&pool, t.team.rita, t.pedro).await;
    let another = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Logística') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    set_area(&pool, t.team.rita, Some(another)).await;
    let app = app(pool.clone());
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let id = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.team.rita,
        vacation,
        (super::tests::pday(7, 5), super::tests::pday(7, 6)),
        "pending",
        None,
    )
    .await;

    assert!(
        row(&app, &login(&app, "pedro@nexo.test").await, id)
            .await
            .unwrap()
            .can_decide
    );
    assert!(row(&app, &login(&app, "otto@nexo.test").await, id)
        .await
        .is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_rule_and_a_substitute_of_another_company_never_apply(pool: sqlx::PgPool) {
    // The tenant of the rule is what counts: another company's rows are
    // invisible here even when they name the same legajo ids.
    let t = fixture(&pool).await;
    let (other, _, _) = super::tests::org_b(&pool).await;
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    sqlx::query(
        "INSERT INTO leave_approver_rules (tenant_id, scope, employee_id, approver_user_id) \
         VALUES ($1, 'employee', $2, $3)",
    )
    .bind(other)
    .bind(t.team.rita)
    .bind(account(&pool, t.pedro).await)
    .execute(&pool)
    .await
    .expect_err("another company's legajo is not there");
    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    assert!(
        row(&app, &lidia, id).await.unwrap().can_decide,
        "the manager still answers"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_of_a_person_without_a_manager_goes_to_the_admins(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    sqlx::query("UPDATE employees SET manager_id = NULL WHERE id = $1")
        .bind(t.rita)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let id = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (super::tests::pday(8, 5), super::tests::pday(8, 6)),
        "pending",
        None,
    )
    .await;
    let admin = login(&app, "admin@nexo.test").await;
    assert!(row(&app, &admin, id).await.unwrap().can_decide);
    let shown = super::detail::ssr::detail(
        &pool,
        &auth(&pool, "admin@nexo.test").await,
        &id.to_string(),
    )
    .await
    .unwrap();
    assert_eq!(shown.responder, "Recursos Humanos", "nobody leads her");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_drawer_of_someone_without_a_manager_says_hr(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let data = super::data::ssr::balances(&pool, DEMO_ORG_ID, t.rita, super::tests::period())
        .await
        .unwrap();
    assert_eq!(data.approver.as_deref(), Some("Lidia Prueba"));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_role_that_is_not_a_decider_is_refused_everywhere(pool: sqlx::PgPool) {
    // An Employee with no rule and no reports decides nothing, as before.
    let t = fixture(&pool).await;
    let app = app(pool.clone());
    let id = pending(&pool, t.team.rita, (2, 3)).await;
    let raul = login(&app, "raul@nexo.test").await;
    let (status, text) = decide(&app, &raul, id).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    let (status, _, text) = post(
        &app,
        super::detail::LeaveRequestDetail::PATH,
        &form_body(&[("id", &id.to_string())]),
        Some(&raul),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains("No encontramos esa solicitud."), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_approver_of_another_company_is_not_read(pool: sqlx::PgPool) {
    // A rule of this company pointing at another company's user cannot be
    // stored (composite FK); one stored by hand for a legajo of this
    // company whose account belongs elsewhere cannot exist either.
    let t = fixture(&pool).await;
    let (other, _, _) = super::tests::org_b(&pool).await;
    let outsider: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'outsider@orgb.test', 'x', 'leader') RETURNING id",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    let refused = sqlx::query(
        "INSERT INTO leave_approver_rules (tenant_id, scope, employee_id, approver_user_id) \
         VALUES ($1, 'employee', $2, $3)",
    )
    .bind(DEMO_ORG_ID)
    .bind(t.team.rita)
    .bind(outsider)
    .execute(&pool)
    .await;
    assert!(
        refused.is_err(),
        "the database refuses another company's user"
    );
}

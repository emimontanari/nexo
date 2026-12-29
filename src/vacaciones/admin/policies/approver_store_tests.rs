//! S8 of `odd/tasks/vacaciones-cierre.md`, the admin side: the server fns
//! that fix an approver for a person or an área and that designate their
//! substitute. Admin only (checked in each one, inside the session's
//! tenant), every value checked before writing, one rule per target, and
//! one history row per real change.

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::approvers::{
    state_label, APPROVER_INVALID, ENDED, RULE_EXISTS, RULE_UNKNOWN, SAME_PERSON, STANDING,
    SUBSTITUTE_DATES, SUBSTITUTE_UNKNOWN, TARGET_REQUIRED, TARGET_UNKNOWN, UPCOMING,
};
use super::limits::DATES_ORDER;
use super::server::AdminLeavePolicy;
use super::server::{
    DeleteApproverRule, DeleteApproverSubstitute, SaveApproverRule, SaveApproverSubstitute,
};
use super::store_tests::snapshot;
use super::types::PolicyPage;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::vacaciones::tests::{app, form_body, login, post, user_with_legajo};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

/// A day `n` days from today in the demo company.
fn day(n: i64) -> chrono::NaiveDate {
    crate::leaves::clock_tests::demo_today() + chrono::Duration::days(n)
}

/// The company of these tests: Ada (admin, nobody's manager), Lidia (leader,
/// Rita's manager), Otto (leader, leads nobody) and Rita (employee, in the
/// "Operaciones" área).
pub(super) struct Cast {
    /// Legajos: a rule's targets and the people the resolution is asked
    /// about.
    pub rita: Uuid,
    pub raul: Uuid,
    pub lidia: Uuid,
    pub otto: Uuid,
    /// The account ids a rule or a substitution names.
    pub lidia_user: Uuid,
    pub otto_user: Uuid,
    pub rita_user: Uuid,
    pub area: Uuid,
}

pub(super) async fn cast(pool: &sqlx::PgPool) -> Cast {
    user_with_legajo(pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let lidia = user_with_legajo(pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    let otto = user_with_legajo(pool, "otto@nexo.test", "Otto", Role::Leader).await;
    let rita = user_with_legajo(pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let raul = user_with_legajo(pool, "raul@nexo.test", "Raúl", Role::Employee).await;
    let area = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Operaciones') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    for employee in [rita, raul] {
        sqlx::query("UPDATE employees SET manager_id = $2, department_id = $3 WHERE id = $1")
            .bind(employee)
            .bind(lidia)
            .bind(area)
            .execute(pool)
            .await
            .unwrap();
    }
    Cast {
        rita,
        raul,
        lidia,
        otto,
        lidia_user: account(pool, lidia).await,
        otto_user: account(pool, otto).await,
        rita_user: account(pool, rita).await,
        area,
    }
}

/// The body of a rule.
fn rule_body(scope: &str, target: Uuid, approver: Uuid) -> String {
    form_body(&[
        ("input[scope]", scope),
        ("input[target]", &target.to_string()),
        ("input[approver]", &approver.to_string()),
    ])
}

/// The body of a substitution.
fn substitute_body(
    (approver, substitute): (Uuid, Uuid),
    (from, to): (chrono::NaiveDate, chrono::NaiveDate),
) -> String {
    form_body(&[
        ("input[approver]", &approver.to_string()),
        ("input[substitute]", &substitute.to_string()),
        ("input[from]", &from.to_string()),
        ("input[to]", &to.to_string()),
    ])
}

async fn send(
    app: &axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, String) {
    let (status, _, text) = post(app, path, body, session).await;
    (status, text)
}

/// The account of a legajo.
async fn account(pool: &sqlx::PgPool, employee: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE employee_id = $1 AND tenant_id = $2")
        .bind(employee)
        .bind(DEMO_ORG_ID)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The page's payload for `session`.
async fn page(app: &axum::Router, session: &str) -> PolicyPage {
    let (status, _, text) = post(app, AdminLeavePolicy::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    leptos::serde_json::from_str(&text).unwrap()
}

/// The stored log rows of the approver fields, in the order they were
/// recorded.
async fn log(pool: &sqlx::PgPool) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "SELECT field, old_value, new_value FROM leave_policy_changes \
         WHERE tenant_id = $1 AND (field LIKE 'approver_rule:%' \
                                   OR field LIKE 'approver_substitute:%') \
         ORDER BY seq",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn every_approver_server_fn_refuses_non_admins(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let leader = login(&app, "lider@nexo.test").await;
    let employee = login(&app, "colab@nexo.test").await;
    let rule = rule_body("employee", t.rita, t.lidia_user);
    let substitute = substitute_body((t.lidia_user, t.otto_user), (day(0), day(2)));
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(employee.as_str()), DENIED),
    ] {
        for (path, body) in [
            (SaveApproverRule::PATH, rule.clone()),
            (SaveApproverSubstitute::PATH, substitute.clone()),
            (
                DeleteApproverRule::PATH,
                form_body(&[("id", &Uuid::new_v4().to_string())]),
            ),
            (
                DeleteApproverSubstitute::PATH,
                form_body(&[("id", &Uuid::new_v4().to_string())]),
            ),
        ] {
            let (status, text) = send(&app, path, &body, session).await;
            assert_eq!(
                status,
                crate::refusals::status_of(expected),
                "{path}: {text}"
            );
            assert!(text.contains(expected), "{path} as {session:?}: {text}");
        }
    }
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_of_another_company_writes_nothing(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let (other, _, _) = super::super::super::tests::org_b(&pool).await;
    let hash = crate::auth::ssr::hash_password(crate::vacaciones::tests::PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'ajena@orgb.test', $2, 'admin')",
    )
    .bind(other)
    .bind(&hash)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let outsider = login(&app, "ajena@orgb.test").await;
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("employee", t.rita, t.lidia_user),
        Some(&outsider),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{text}");
    assert!(text.contains(TARGET_UNKNOWN), "{text}");
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
    let foreign: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM leave_approver_rules WHERE tenant_id = $1")
            .bind(other)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(foreign, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_fixes_an_approver_for_a_person_and_for_an_area(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("employee", t.rita, t.lidia_user),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("department", t.area, t.otto_user),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");

    let shown = page(&app, &admin).await;
    assert_eq!(shown.approver_rules.len(), 2);
    let rita = shown
        .approver_rules
        .iter()
        .find(|row| row.target == "Rita Prueba")
        .expect("her rule");
    assert_eq!(
        (rita.scope.as_str(), rita.approver.as_str()),
        ("employee", "Lidia Prueba")
    );
    let area = shown
        .approver_rules
        .iter()
        .find(|row| row.target == "Operaciones")
        .expect("the área's rule");
    assert_eq!(
        (area.scope.as_str(), area.approver.as_str()),
        ("department", "Otto Prueba")
    );

    // And the resolution reads them: the área's approver decides hers and
    // her own rule beats it for the person who has one.
    let deciders = crate::leaves::approver::ssr::resolve_at(&pool, DEMO_ORG_ID, t.rita)
        .await
        .unwrap();
    assert_eq!(deciders.name, "Lidia Prueba");
    let deciders = crate::leaves::approver::ssr::resolve_at(&pool, DEMO_ORG_ID, t.raul)
        .await
        .unwrap();
    assert_eq!(deciders.name, "Otto Prueba");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_second_rule_for_the_same_person_is_refused(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let body = rule_body("employee", t.rita, t.lidia_user);
    let (status, text) = send(&app, SaveApproverRule::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("employee", t.rita, t.otto_user),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains(RULE_EXISTS), "{text}");
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_approver_who_could_not_decide_is_refused(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    // An employee (no reports, no admin rights), an inactive leader, and an
    // account of another company.
    for approver in [Some(t.rita_user), None] {
        let body = match approver {
            Some(approver) => rule_body("employee", t.rita, approver),
            None => rule_body("employee", t.rita, Uuid::new_v4()),
        };
        let (status, text) = send(&app, SaveApproverRule::PATH, &body, Some(&admin)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
        assert!(text.contains(APPROVER_INVALID), "{text}");
    }
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.otto)
        .execute(&pool)
        .await
        .unwrap();
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("employee", t.rita, t.otto_user),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains(APPROVER_INVALID), "{text}");
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_rule_without_a_known_target_is_refused(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("employee", t.rita, t.lidia_user).replace(t.rita.to_string().as_str(), "nada"),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains(TARGET_REQUIRED), "{text}");
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("employee", Uuid::new_v4(), t.lidia_user),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{text}");
    assert!(text.contains(TARGET_UNKNOWN), "{text}");
    let (status, text) = send(
        &app,
        SaveApproverRule::PATH,
        &rule_body("team", t.rita, t.lidia_user),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains(super::types::OPTION_INVALID), "{text}");
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_history_keeps_one_row_per_real_change(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let body = rule_body("employee", t.rita, t.lidia_user);
    let (status, text) = send(&app, SaveApproverRule::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        log(&pool).await,
        [(
            "approver_rule:Rita Prueba".to_owned(),
            String::new(),
            "Lidia Prueba".to_owned()
        )]
    );
    // A refused second rule writes no row.
    let (status, _) = send(&app, SaveApproverRule::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(log(&pool).await.len(), 1);
    // Deleting it is a change of its own.
    let rules = page(&app, &admin).await.approver_rules;
    let id = rules[0].id;
    let (status, text) = send(
        &app,
        DeleteApproverRule::PATH,
        &form_body(&[("id", &id.to_string())]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        log(&pool).await.last().cloned(),
        Some((
            "approver_rule:Rita Prueba".to_owned(),
            "Lidia Prueba".to_owned(),
            String::new()
        ))
    );
    assert!(page(&app, &admin).await.approver_rules.is_empty(), "gone");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unknown_rule_is_not_deleted(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, text) = send(
        &app,
        DeleteApproverRule::PATH,
        &form_body(&[("id", &Uuid::new_v4().to_string())]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{text}");
    assert!(text.contains(RULE_UNKNOWN), "{text}");
    let (status, text) = send(
        &app,
        DeleteApproverSubstitute::PATH,
        &form_body(&[("id", &Uuid::new_v4().to_string())]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{text}");
    assert!(text.contains(SUBSTITUTE_UNKNOWN), "{text}");
    assert!(log(&pool).await.is_empty(), "nothing logged");
    let _ = t;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_substitution_is_stored_with_its_state_on_today(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    for (range, state) in [
        ((day(-1), day(2)), STANDING),
        ((day(-9), day(-2)), ENDED),
        ((day(3), day(5)), UPCOMING),
    ] {
        let (status, text) = send(
            &app,
            SaveApproverSubstitute::PATH,
            &substitute_body((t.lidia_user, t.otto_user), range),
            Some(&admin),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let row = page(&app, &admin)
            .await
            .substitutes
            .into_iter()
            .find(|row| row.from == range.0)
            .unwrap_or_else(|| panic!("no row for {range:?}"));
        assert_eq!(row.state, state, "{row:?}");
        assert!(!state_label(&row.state).is_empty());
        assert_eq!(row.substitute, "Otto Prueba");
    }
    let shown = page(&app, &admin).await;
    assert_eq!(shown.substitutes.len(), 3);
    assert!(shown
        .substitutes
        .windows(2)
        .all(|pair| pair[0].from >= pair[1].from));
    assert_eq!(log(&pool).await.len(), 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_substitution_needs_two_different_people_and_two_days(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    for (range, expected) in [
        ((t.lidia, t.lidia), SAME_PERSON),
        ((t.lidia, t.otto), DATES_ORDER),
    ] {
        let (from, to) = if expected == DATES_ORDER {
            (day(5), day(1))
        } else {
            (day(0), day(1))
        };
        let (status, text) = send(
            &app,
            SaveApproverSubstitute::PATH,
            &substitute_body(range, (from, to)),
            Some(&admin),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
        assert!(text.contains(expected), "{text}");
    }
    let (status, text) = send(
        &app,
        SaveApproverSubstitute::PATH,
        &form_body(&[
            ("input[approver]", &t.lidia_user.to_string()),
            ("input[substitute]", &t.otto_user.to_string()),
            ("input[from]", ""),
            ("input[to]", ""),
        ]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains(SUBSTITUTE_DATES), "{text}");
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_second_substitution_starting_the_same_day_is_refused(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let body = substitute_body((t.lidia_user, t.otto_user), (day(0), day(2)));
    let (status, text) = send(&app, SaveApproverSubstitute::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let (status, text) = send(
        &app,
        SaveApproverSubstitute::PATH,
        &substitute_body((t.lidia_user, t.otto_user), (day(0), day(3))),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(text.contains("ya tiene una sustitución"), "{text}");
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_substitution_is_deleted_and_then_never_returns(pool: sqlx::PgPool) {
    let t = cast(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, text) = send(
        &app,
        SaveApproverSubstitute::PATH,
        &substitute_body((t.lidia_user, t.otto_user), (day(0), day(2))),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let id = page(&app, &admin).await.substitutes[0].id;
    let (status, text) = send(
        &app,
        DeleteApproverSubstitute::PATH,
        &form_body(&[("id", &id.to_string())]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(page(&app, &admin).await.substitutes.is_empty());
    // The resolution reads the table: nobody covers Lidia any more.
    let deciders = crate::leaves::approver::ssr::resolve_at(&pool, DEMO_ORG_ID, t.rita)
        .await
        .unwrap();
    assert_eq!(deciders.name, "Lidia Prueba");
    assert_eq!(
        log(&pool).await.last().cloned(),
        Some((
            "approver_substitute:Lidia Prueba".to_owned(),
            super::approvers::substitute_value("Otto Prueba", day(0), day(2)),
            String::new()
        ))
    );
}

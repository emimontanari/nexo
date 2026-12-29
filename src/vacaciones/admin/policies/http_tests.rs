//! The "Políticas" tab through the real router: every server fn is admin
//! only (signed out, leader and collaborator are refused and nothing is
//! written), the tab is deep-linkable (`?tab=politicas`) and shows its four
//! sections to admins only.

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;

use super::super::super::tests::{app, form_body, login, page, post, region, user_with_legajo};
use super::server::{AdminLeavePolicy, SaveBalancePolicy, SaveRequestRules, SaveTimeZone};
use super::store_tests::snapshot;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

/// One well-formed call to every endpoint, each one a real change.
fn every_call() -> Vec<(&'static str, String)> {
    let rules = [
        ("input[monday]", "block"),
        ("input[min_stretch]", "warn"),
        ("input[min_stretch_days]", "10"),
        ("input[window]", "warn"),
        ("input[window_from_day]", "1"),
        ("input[window_from_month]", "10"),
        ("input[window_to_day]", "30"),
        ("input[window_to_month]", "4"),
        ("input[notice]", "warn"),
        ("input[notice_days]", "30"),
    ];
    vec![
        (AdminLeavePolicy::PATH, String::new()),
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", "none"), ("first_year", "full")]),
        ),
        (SaveRequestRules::PATH, form_body(&rules)),
        (
            SaveTimeZone::PATH,
            form_body(&[("time_zone", "Europe/Madrid")]),
        ),
    ]
}

#[sqlx::test(migrations = "./migrations")]
async fn every_policy_server_fn_refuses_non_admins(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let leader = login(&app, "lider@nexo.test").await;
    let employee = login(&app, "colab@nexo.test").await;
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(employee.as_str()), DENIED),
    ] {
        for (path, body) in every_call() {
            let (status, _, text) = post(&app, path, &body, session).await;
            assert_eq!(
                status,
                crate::refusals::status_of(expected),
                "{path}: {text}"
            );
            assert!(text.contains(expected), "{path} as {session:?}: {text}");
            assert!(!text.contains("Buenos_Aires"), "{path}: leaks the policy");
        }
    }
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_saves_every_section_through_the_endpoints(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    for (path, body) in every_call() {
        let (status, _, text) = post(&app, path, &body, Some(&admin)).await;
        assert_eq!(status, StatusCode::OK, "{path}: {text}");
    }
    let (status, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    for expected in [
        r#""time_zone":"Europe/Madrid""#,
        r#""monday":"block""#,
        r#""min_stretch_days":"10""#,
        r#""pending":{"carry_over":"none","first_year":"full"}"#,
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    // A wrong value is refused with its message.
    let body = form_body(&[("time_zone", "UTC")]);
    let (status, _, text) = post(&app, SaveTimeZone::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(text.contains(super::types::ZONE_INVALID), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_policies_tab_is_deep_linkable_for_admins_only(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;

    let (status, body) = page(&app, "/admin/vacaciones?tab=politicas", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert_eq!(
        body.matches("<main").count(),
        2,
        "the app's and the shell's"
    );
    assert_eq!(body.matches("<aside").count(), 1, "only the sidebar");
    let tabs = open_tags(&body, r#"role="tab""#);
    assert_eq!(tabs.len(), 3, "{tabs:?}");
    assert_eq!(
        attr(tabs[1], "href"),
        Some("/admin/vacaciones?tab=politicas")
    );
    assert_eq!(attr(tabs[1], "aria-selected"), Some("true"));
    assert_eq!(attr(tabs[0], "aria-selected"), Some("false"));
    assert!(region(&body, r#"role="tab""#).contains("Tipos de licencia"));
    let panel = open_tags(&body, r#"role="tabpanel""#);
    assert_eq!(attr(panel[0], "aria-labelledby"), Some("tab-tab-politicas"));
    assert!(
        body.contains(r#"id="tab-tab-politicas""#),
        "the tab the panel names"
    );
    // The sections stream in with the resource (out of order), so they
    // are looked for in the whole page.
    for marker in [
        r#"data-politicas="saldo""#,
        r#"data-politicas="reglas""#,
        r#"data-politicas="zona""#,
        r#"data-politicas="historial-cambios""#,
    ] {
        assert_eq!(open_tags(&body, marker).len(), 1, "{marker}");
    }
    assert!(
        !body.contains(r#"data-licencias="grilla""#),
        "not the types tab"
    );

    // The types tab stays the default.
    let (_, body) = page(&app, "/admin/vacaciones", &admin).await;
    assert!(body.contains(r#"data-licencias="grilla""#));
    assert!(!body.contains(r#"data-politicas="saldo""#));

    let collaborator = login(&app, "colab@nexo.test").await;
    let (status, body) = page(&app, "/admin/vacaciones?tab=politicas", &collaborator).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(DENIED), "denied notice");
    assert!(!body.contains(r#"data-politicas="saldo""#));
}

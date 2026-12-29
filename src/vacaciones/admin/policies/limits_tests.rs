//! "Cupo por área" and "Fechas bloqueadas" (S6, S7 of
//! `odd/tasks/politicas-empresa.md`) through the real router: every new
//! server fn is admin only and tenant-scoped (signed out, leader,
//! collaborator and another company's admin change nothing), the values
//! are checked, only real changes reach the history, both cards render,
//! and migration 0017 applies on a database at 0016.

use axum::http::StatusCode;
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::super::super::tests::{app, form_body, login, org_b, page, post, user_with_legajo};
use super::limits::{
    AreaQuotaRow, BlockedDateRow, AREA_REPEATED, AREA_UNKNOWN, BLOCKED_UNKNOWN, DATES_ORDER,
    DATES_REQUIRED, NAME_REQUIRED, NAME_TOO_LONG, QUOTA_INVALID,
};
use super::page::{PolicySections, PolicyState};
use super::server::{AdminLeavePolicy, DeleteBlockedDate, SaveAreaQuotas, SaveBlockedDate};
use super::types::{field_label, value_label, OPTION_INVALID};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

/// Everything these fns may write for `tenant`: caps, blocked dates and
/// the log.
async fn rows(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'd', name, max_absent) FROM departments WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'b', id, name, start_date, end_date, level) \
           FROM leave_blocked_dates WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'c', field, old_value, new_value) \
           FROM leave_policy_changes WHERE tenant_id = $1 \
         ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(field, old, new)` of `tenant`'s log, in the order it was recorded
/// (`seq`; `changed_at` can step back between two writes).
async fn log(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "SELECT field, old_value, new_value FROM leave_policy_changes WHERE tenant_id = $1 \
         ORDER BY seq",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn department(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn blocked_id(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, $2, '2030-12-20', '2031-01-05', 'warn') RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn quota_body(id: Uuid, max: &str) -> String {
    form_body(&[("quotas[0][id]", &id.to_string()), ("quotas[0][max]", max)])
}

fn blocked_body(id: &str, name: &str, start: &str, end: &str, level: &str) -> String {
    form_body(&[
        ("input[id]", id),
        ("input[name]", name),
        ("input[start]", start),
        ("input[end]", end),
        ("input[level]", level),
    ])
}

/// An admin of another company (no legajo); returns the company.
async fn other_admin(pool: &sqlx::PgPool) -> Uuid {
    let (tenant, ..) = org_b(pool).await;
    let hash = crate::auth::ssr::hash_password(super::super::super::tests::PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'admin@b.test', $2, 'admin')",
    )
    .bind(tenant)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    tenant
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_of_the_company_changes_caps_and_blocked_dates(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let ops = department(&pool, DEMO_ORG_ID, "Operaciones").await;
    let closure = blocked_id(&pool, DEMO_ORG_ID, "Cierre").await;
    let other = other_admin(&pool).await;
    let app = app(pool.clone());
    let before = rows(&pool, DEMO_ORG_ID).await;
    let calls = [
        (SaveAreaQuotas::PATH, quota_body(ops, "2")),
        (
            SaveBlockedDate::PATH,
            blocked_body("", "Nuevo", "2030-02-01", "2030-02-02", "block"),
        ),
        (
            SaveBlockedDate::PATH,
            blocked_body(
                &closure.to_string(),
                "Otro",
                "2030-02-01",
                "2030-02-02",
                "block",
            ),
        ),
        (
            DeleteBlockedDate::PATH,
            form_body(&[("id", &closure.to_string())]),
        ),
    ];
    let leader = login(&app, "lider@nexo.test").await;
    let employee = login(&app, "colab@nexo.test").await;
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(employee.as_str()), DENIED),
    ] {
        for (path, body) in &calls {
            let (status, _, text) = post(&app, path, body, session).await;
            assert_eq!(
                status,
                crate::refusals::status_of(expected),
                "{path}: {text}"
            );
            assert!(text.contains(expected), "{path} as {session:?}: {text}");
        }
    }
    // Another company's admin: the ids of this one are unknown to them.
    let foreign = login(&app, "admin@b.test").await;
    for ((path, body), expected) in
        calls
            .iter()
            .zip([AREA_UNKNOWN, "", BLOCKED_UNKNOWN, BLOCKED_UNKNOWN])
    {
        let (status, _, text) = post(&app, path, body, Some(&foreign)).await;
        if expected.is_empty() {
            assert_eq!(status, StatusCode::OK, "a period of their own: {text}");
        } else {
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {text}");
            assert!(text.contains(expected), "{path}: {text}");
        }
    }
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, before, "nothing written");
    let (_, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&foreign)).await;
    assert!(
        !text.contains("Operaciones") && !text.contains("Cierre"),
        "{text}"
    );
    assert!(text.contains("Nuevo"), "their own period: {text}");
    assert_eq!(log(&pool, other).await.len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn caps_are_checked_and_only_real_changes_are_logged(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let ops = department(&pool, DEMO_ORG_ID, "Operaciones").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let save = |body: String| {
        let (app, admin) = (app.clone(), admin.clone());
        async move { post(&app, SaveAreaQuotas::PATH, &body, Some(&admin)).await }
    };
    for bad in ["0", "-1", "1001", "2.5", "dos"] {
        let (status, _, text) = save(quota_body(ops, bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert!(text.contains(QUOTA_INVALID), "{bad}: {text}");
    }
    let (_, _, text) = save(quota_body(Uuid::new_v4(), "2")).await;
    assert!(text.contains(AREA_UNKNOWN), "{text}");
    // A crafted batch that repeats an área, with different caps or the
    // same one: refused up front, nothing written.
    let ventas = department(&pool, DEMO_ORG_ID, "Ventas").await;
    let before = rows(&pool, DEMO_ORG_ID).await;
    for caps in [["2", "3"], ["2", "2"], ["", "4"]] {
        let (ops, ventas) = (ops.to_string(), ventas.to_string());
        let body = form_body(&[
            ("quotas[0][id]", ops.as_str()),
            ("quotas[0][max]", caps[0]),
            ("quotas[1][id]", ventas.as_str()),
            ("quotas[1][max]", "5"),
            ("quotas[2][id]", ops.as_str()),
            ("quotas[2][max]", caps[1]),
        ]);
        let (status, _, text) = save(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{caps:?}");
        assert!(text.contains(AREA_REPEATED), "{caps:?}: {text}");
        assert_eq!(rows(&pool, DEMO_ORG_ID).await, before, "{caps:?}");
    }
    assert_eq!(log(&pool, DEMO_ORG_ID).await, Vec::new(), "nothing written");

    let (status, _, text) = save(quota_body(ops, " 2 ")).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, _, _) = save(quota_body(ops, "2")).await;
    assert_eq!(status, StatusCode::OK, "the same value");
    let (status, _, _) = save(quota_body(ops, "")).await;
    assert_eq!(status, StatusCode::OK, "no cap");
    let field = "area_quota:Operaciones".to_owned();
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        vec![
            (field.clone(), String::new(), "2".to_owned()),
            (field.clone(), "2".to_owned(), String::new()),
        ]
    );
    let max: Option<i32> = sqlx::query_scalar("SELECT max_absent FROM departments WHERE id = $1")
        .bind(ops)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(max, None);
    assert_eq!(field_label(&field, None), "Cupo de Operaciones");
    assert_eq!(
        format!("{} → {}", value_label(&field, ""), value_label(&field, "2")),
        "sin tope → 2"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn blocked_dates_are_checked_and_every_change_is_logged(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let save = |body: String| {
        let (app, admin) = (app.clone(), admin.clone());
        async move { post(&app, SaveBlockedDate::PATH, &body, Some(&admin)).await }
    };
    let long = "x".repeat(61);
    for (body, expected) in [
        (
            blocked_body("", " ", "2030-12-20", "2031-01-05", "warn"),
            NAME_REQUIRED,
        ),
        (
            blocked_body("", &long, "2030-12-20", "2031-01-05", "warn"),
            NAME_TOO_LONG,
        ),
        (
            blocked_body("", "Cierre", "", "2031-01-05", "warn"),
            DATES_REQUIRED,
        ),
        (
            blocked_body("", "Cierre", "2030-12-20", "2030-12-19", "warn"),
            DATES_ORDER,
        ),
        (
            blocked_body("", "Cierre", "2030-12-20", "2031-01-05", "off"),
            OPTION_INVALID,
        ),
        (
            blocked_body(
                &Uuid::new_v4().to_string(),
                "Cierre",
                "2030-12-20",
                "2031-01-05",
                "warn",
            ),
            BLOCKED_UNKNOWN,
        ),
    ] {
        let (status, _, text) = save(body).await;
        assert_eq!(status, crate::refusals::status_of(expected), "{expected}");
        assert!(text.contains(expected), "{expected}: {text}");
    }
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, Vec::<String>::new());

    let sixty = "y".repeat(60);
    let (status, _, text) =
        save(blocked_body("", &sixty, "2030-12-20", "2030-12-20", "warn")).await;
    assert_eq!(status, StatusCode::OK, "60 characters, one day: {text}");
    let id: Uuid = sqlx::query_scalar("SELECT id FROM leave_blocked_dates")
        .fetch_one(&pool)
        .await
        .unwrap();
    let edit = |name: &str, level: &str| {
        blocked_body(&id.to_string(), name, "2030-12-20", "2031-01-05", level)
    };
    assert_eq!(save(edit("Cierre", "block")).await.0, StatusCode::OK);
    assert_eq!(
        save(edit("Cierre", "block")).await.0,
        StatusCode::OK,
        "same"
    );
    let (status, _, _) = post(
        &app,
        DeleteBlockedDate::PATH,
        &form_body(&[("id", &id.to_string())]),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let closure = "Cierre (del 20/12/2030 al 5/1/2031, Impide pedir)".to_owned();
    let field = "blocked_date".to_owned();
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        vec![
            (
                field.clone(),
                String::new(),
                format!("{sixty} (del 20/12/2030 al 20/12/2030, Avisa)")
            ),
            (
                field.clone(),
                format!("{sixty} (del 20/12/2030 al 20/12/2030, Avisa)"),
                closure.clone()
            ),
            (field.clone(), closure, String::new()),
        ]
    );
    assert_eq!(
        rows(&pool, DEMO_ORG_ID)
            .await
            .iter()
            .filter(|r| r.starts_with("b|"))
            .count(),
        0
    );
    assert_eq!(field_label(&field, None), "Fecha bloqueada");
    assert_eq!(value_label(&field, ""), "—");
    // Deleting it again: unknown.
    let (_, _, text) = post(
        &app,
        DeleteBlockedDate::PATH,
        &form_body(&[("id", &id.to_string())]),
        Some(&admin),
    )
    .await;
    assert!(text.contains(BLOCKED_UNKNOWN), "{text}");
}

/// The log keeps the order the changes were recorded in, whatever the
/// clock says. `changed_at` is the database's `now()`, and a clock can
/// step back between two writes (the test VM's is re-synced with the host
/// about every 10 s and goes back ~0.2 s), stamping a later change before
/// an earlier one. Here every change is stamped a day before the one
/// recorded before it (a day, so no slow run can undo the step); the history (newest first) and the log (oldest
/// first) still follow the recording order.
#[sqlx::test(migrations = "./migrations")]
async fn a_clock_that_steps_back_does_not_reorder_the_log(pool: sqlx::PgPool) {
    sqlx::raw_sql(
        "CREATE FUNCTION step_back() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN \
             NEW.changed_at := now() - make_interval(days => \
                 (SELECT count(*) FROM leave_policy_changes)::int); \
             RETURN NEW; \
         END $$; \
         CREATE TRIGGER step_back BEFORE INSERT ON leave_policy_changes \
             FOR EACH ROW EXECUTE FUNCTION step_back();",
    )
    .execute(&pool)
    .await
    .unwrap();
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, _, text) = post(
        &app,
        SaveBlockedDate::PATH,
        &blocked_body("", "Cierre", "2030-12-20", "2031-01-05", "warn"),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let id: Uuid = sqlx::query_scalar("SELECT id FROM leave_blocked_dates")
        .fetch_one(&pool)
        .await
        .unwrap();
    let id = id.to_string();
    let edit = blocked_body(&id, "Cierre", "2030-12-20", "2031-01-05", "block");
    let (status, _, text) = post(&app, SaveBlockedDate::PATH, &edit, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let delete = form_body(&[("id", &id)]);
    let (status, _, text) = post(&app, DeleteBlockedDate::PATH, &delete, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");

    // The clock went back at every write: each stamp is before the last.
    let stamps: Vec<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
        "SELECT changed_at FROM leave_policy_changes WHERE tenant_id = $1 ORDER BY seq",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stamps.len(), 3);
    assert!(stamps.windows(2).all(|w| w[1] < w[0]), "{stamps:?}");

    let warn = "Cierre (del 20/12/2030 al 5/1/2031, Avisa)".to_owned();
    let block = "Cierre (del 20/12/2030 al 5/1/2031, Impide pedir)".to_owned();
    let field = "blocked_date".to_owned();
    let recorded = vec![
        (field.clone(), String::new(), warn.clone()),
        (field.clone(), warn, block.clone()),
        (field.clone(), block, String::new()),
    ];
    let (status, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let shown: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
    let history: Vec<(String, String, String)> = shown["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let text = |key: &str| c[key].as_str().unwrap().to_owned();
            (text("field"), text("old_value"), text("new_value"))
        })
        .collect();
    let newest_first: Vec<_> = recorded.iter().rev().cloned().collect();
    assert_eq!(
        (history, log(&pool, DEMO_ORG_ID).await),
        (newest_first, recorded),
        "(history, log)"
    );
}

fn cards(quotas: Vec<AreaQuotaRow>, blocked: Vec<BlockedDateRow>) -> String {
    Owner::new().with(move || {
        let page = super::types::PolicyPage {
            hours_bank: false,
            hours_movements: Vec::new(),
            current_period: 2026,
            balance_now: super::types::BalanceValues {
                carry_over: "all".into(),
                first_year: "proportional".into(),
            },
            carry_over_since: None,
            first_year_since: None,
            pending: None,
            rules: crate::leaves::rules::RequestRules::default().into(),
            time_zone: "America/Bogota".into(),
            zones: vec!["America/Bogota".into()],
            history: Vec::new(),
            quotas,
            blocked,
            holidays: Default::default(),
            approver_rules: Vec::new(),
            substitutes: Vec::new(),
            people: Vec::new(),
            areas: Vec::new(),
            approvers: Vec::new(),
        };
        let state = PolicyState::new();
        view! { <PolicySections page state/> }.into_view().to_html()
    })
}

#[test]
fn the_cards_show_each_area_and_period() {
    let html = cards(Vec::new(), Vec::new());
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(html.contains(">Cupo por área</h3>"));
    assert!(html.contains(r#"data-politicas="sin-areas""#));
    assert!(html.contains(r#"data-politicas="sin-bloqueadas""#));
    assert!(html.contains(">Agregar fecha bloqueada<"), "{html}");

    let id = Uuid::new_v4();
    let html = cards(
        vec![
            AreaQuotaRow {
                id: Uuid::new_v4(),
                name: "Operaciones".into(),
                max: Some(2),
            },
            AreaQuotaRow {
                id: Uuid::new_v4(),
                name: "Ventas".into(),
                max: None,
            },
        ],
        vec![BlockedDateRow {
            id,
            name: "Cierre".into(),
            start: chrono::NaiveDate::from_ymd_opt(2030, 12, 20).unwrap(),
            end: chrono::NaiveDate::from_ymd_opt(2031, 1, 5).unwrap(),
            level: "block".into(),
        }],
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let fields = open_tags(&html, r#"id="politicas-cupo-"#);
    assert_eq!(fields.len(), 2, "{fields:?}");
    assert_eq!(attr(fields[0], "value"), Some("2"));
    assert_eq!(attr(fields[1], "value"), Some(""));
    assert_eq!(attr(fields[1], "placeholder"), Some("Sin tope"));
    assert!(
        html.contains(">Máximo de personas ausentes en Operaciones<"),
        "{html}"
    );
    let row = open_tags(&html, &format!(r#"data-bloqueada="{id}""#));
    assert_eq!(row.len(), 1);
    for text in [
        ">Cierre</td>",
        ">20/12/2030 – 5/1/2031</td>",
        ">Impide pedir</td>",
    ] {
        assert!(html.contains(text), "{text}");
    }
    assert!(html.contains(r#"aria-label="Eliminar Cierre""#));
    assert!(!html.contains("window.confirm"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_tab_shows_both_new_cards_to_admins(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    department(&pool, DEMO_ORG_ID, "Operaciones").await;
    blocked_id(&pool, DEMO_ORG_ID, "Cierre").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@nexo.test").await;
    let (status, body) = page(&app, "/admin/vacaciones?tab=politicas", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    for marker in [
        r#"data-politicas="cupo""#,
        r#"data-politicas="fechas-bloqueadas""#,
    ] {
        assert_eq!(open_tags(&body, marker).len(), 1, "{marker}");
    }
    assert!(body.contains(r#"data-cupo="Operaciones""#));
    assert!(body.contains(">Cierre</td>"));
}

#[sqlx::test(migrations = false)]
async fn migration_0017_applies_on_a_populated_database_at_0016(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 16) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    sqlx::raw_sql(
        "INSERT INTO departments (tenant_id, name) \
         VALUES ('6e65786f-0000-4000-8000-000000000001', 'Ventas'); \
         INSERT INTO leave_request_rules (tenant_id, monday_level) \
         VALUES ('6e65786f-0000-4000-8000-000000000001', 'block');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let state = || async {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT concat_ws('|', id, name) FROM departments \
             UNION ALL SELECT concat_ws('|', r.*) FROM leave_request_rules r ORDER BY 1",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        rows
    };
    let before = state().await;
    let latest = migrator.iter().find(|m| m.version == 17).expect("0017");
    sqlx::raw_sql(&latest.sql).execute(&pool).await.unwrap();
    assert_eq!(state().await, before, "nothing else changes");
    let caps: Vec<Option<i32>> = sqlx::query_scalar("SELECT max_absent FROM departments")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(caps, vec![None], "no cap");
    let tenant = DEMO_ORG_ID;
    for bad in [
        "UPDATE departments SET max_absent = 0 WHERE tenant_id = $1",
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, 'X', '2030-01-02', '2030-01-01', 'warn')",
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, 'X', '2030-01-01', '2030-01-01', 'off')",
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, '  ', '2030-01-01', '2030-01-01', 'warn')",
    ] {
        let refused = sqlx::query(bad).bind(tenant).execute(&pool).await;
        assert!(refused.is_err(), "{bad}");
    }
    sqlx::query("UPDATE departments SET max_absent = 1")
        .execute(&pool)
        .await
        .unwrap();
}

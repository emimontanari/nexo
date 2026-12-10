//! Independent verifier probes for odd/tasks/tipos-licencia.md (S1–S5 and
//! migration 0013), driven through the HTTP server-fn endpoints and the
//! rendered pages.

use axum::body::Body;
use axum::http::{
    header::{ACCEPT, LOCATION},
    Request, StatusCode,
};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::super::tests::{
    app, employee_input, form_body, insert_request, login, page, pday, post, region, type_id,
    user_with_legajo, PASSWORD,
};
use super::editor::{EditorState, LeaveTypeEditor};
use super::server::{
    AdminLeaveTypes, ArchiveLeaveType, CreateLeaveType, DeleteLeaveType, UnarchiveLeaveType,
    UpdateLeaveType,
};
use super::types::*;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::open_tags;

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

fn type_body(prefix_id: Option<&str>, name: &str, icon: &str, deducts: bool) -> String {
    let d = if deducts { "true" } else { "false" };
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    if let Some(id) = prefix_id {
        pairs.push(("id", id));
    }
    pairs.extend([
        ("input[name]", name),
        ("input[icon]", icon),
        ("input[deducts_balance]", d),
    ]);
    form_body(&pairs)
}

async fn org_admin(pool: &sqlx::PgPool, slug: &str, email: &str) -> Uuid {
    let tenant: Uuid =
        sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
            .bind(slug)
            .fetch_one(pool)
            .await
            .unwrap();
    for (code, name) in [
        ("vacaciones", "Vacaciones"),
        ("permiso", "Permiso especial"),
    ] {
        sqlx::query(
            "INSERT INTO leave_types (tenant_id, code, name) VALUES ($1, $2, $3) \
             ON CONFLICT (tenant_id, code) DO NOTHING",
        )
        .bind(tenant)
        .bind(code)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    }
    // The other feature tests count the three types of migration 0005.
    super::super::tests::legacy_catalog(pool, tenant).await;
    let emp = crate::employees::ssr::save(pool, tenant, None, &employee_input("Bea", email))
        .await
        .unwrap();
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, 'admin', $4)",
    )
    .bind(tenant)
    .bind(email)
    .bind(&hash)
    .bind(emp)
    .execute(pool)
    .await
    .unwrap();
    tenant
}

async fn list(app: &axum::Router, s: &str) -> String {
    let (st, _, t) = post(app, AdminLeaveTypes::PATH, "", Some(s)).await;
    assert_eq!(st, StatusCode::OK, "{t}");
    t
}

async fn expect_err(app: &axum::Router, path: &str, body: &str, s: Option<&str>, msg: &str) {
    let (st, _, t) = post(app, path, body, s).await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {t}");
    assert!(t.contains(msg), "{path}: expected {msg:?}, got {t}");
}

async fn expect_ok(app: &axum::Router, path: &str, body: &str, s: &str) -> String {
    let (st, _, t) = post(app, path, body, Some(s)).await;
    assert_eq!(st, StatusCode::OK, "{path} {body}: {t}");
    t
}

/// The balance of the period in force of session `s`, as JSON: what the
/// removed `my_leave_summary` answered ([`super::super::tests::my_summary`]).
async fn summary_json(app: &axum::Router, s: &str) -> String {
    leptos::serde_json::to_string(&super::super::tests::my_summary(app, s).await).unwrap()
}

/// The types session `s` may pick for a new request, as JSON: the cards of
/// "Mis saldos" that are not archived (the removed `leave_types` listed
/// the same catalog).
async fn offered_json(app: &axum::Router, s: &str) -> String {
    let body = expect_ok(app, super::super::data::MyLeaveBalances::PATH, "", s).await;
    let data: super::super::data::MyBalances = leptos::serde_json::from_str(&body).unwrap();
    let offered: Vec<_> = data.balances.iter().filter(|b| !b.archived).collect();
    leptos::serde_json::to_string(&offered).unwrap()
}

fn req(code: &str, from: &str, to: &str) -> String {
    form_body(&[
        ("input[leave_type_code]", code),
        ("input[start_date]", from),
        ("input[end_date]", to),
    ])
}

// S1/S2 authorization -------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_page_refused_signed_out_and_cross_tenant_admin_sees_not_found(
    pool: sqlx::PgPool,
) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    org_admin(&pool, "org-b", "adminb@nexo.test").await;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let b = login(&app, "adminb@nexo.test").await;

    // Signed out (no cookie, and a bogus cookie): redirected, no grid.
    for cookie in [None, Some("nexo_session=bogus")] {
        let mut r = Request::builder()
            .uri("/admin/vacaciones")
            .header(ACCEPT, "text/html");
        if let Some(c) = cookie {
            r = r.header(axum::http::header::COOKIE, c);
        }
        let resp = app
            .clone()
            .oneshot(r.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FOUND, "{cookie:?}");
        assert_eq!(resp.headers().get(LOCATION).unwrap(), "/acceso");
    }
    // Bogus cookie on a server fn.
    expect_err(&app, AdminLeaveTypes::PATH, "", Some("bogus"), SIGNED_OUT).await;

    let before_a = list(&app, &a).await;
    let list_b = list(&app, &b).await;
    let demo_permiso = type_id(&pool, DEMO_ORG_ID, "permiso").await.to_string();
    assert!(!list_b.contains(&demo_permiso));
    for (path, body) in [
        (
            UpdateLeaveType::PATH,
            type_body(Some(&demo_permiso), "Hackeado", "house", true),
        ),
        (ArchiveLeaveType::PATH, form_body(&[("id", &demo_permiso)])),
        (
            UnarchiveLeaveType::PATH,
            form_body(&[("id", &demo_permiso)]),
        ),
        (DeleteLeaveType::PATH, form_body(&[("id", &demo_permiso)])),
    ] {
        expect_err(&app, path, &body, Some(&b), NOT_FOUND).await;
    }
    // Same message for a random and a malformed id.
    let random = Uuid::new_v4().to_string();
    expect_err(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &random)]),
        Some(&a),
        NOT_FOUND,
    )
    .await;
    expect_err(
        &app,
        DeleteLeaveType::PATH,
        &form_body(&[("id", "nope")]),
        Some(&a),
        NOT_FOUND,
    )
    .await;
    assert_eq!(list(&app, &a).await, before_a, "demo row untouched");
    // The demo admin cannot reach org B's type either.
    let b_tenant: Uuid = sqlx::query_scalar("SELECT id FROM organizations WHERE slug='org-b'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let b_vac = type_id(&pool, b_tenant, "vacaciones").await.to_string();
    let before_b = list(&app, &b).await;
    expect_err(
        &app,
        DeleteLeaveType::PATH,
        &form_body(&[("id", &b_vac)]),
        Some(&a),
        NOT_FOUND,
    )
    .await;
    expect_err(
        &app,
        UpdateLeaveType::PATH,
        &type_body(Some(&b_vac), "X", "house", false),
        Some(&a),
        NOT_FOUND,
    )
    .await;
    assert_eq!(list(&app, &b).await, before_b);
}

// S2 rules --------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s2_name_and_icon_rules_through_the_endpoints(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    org_admin(&pool, "org-b", "adminb@nexo.test").await;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let b = login(&app, "adminb@nexo.test").await;
    let c = CreateLeaveType::PATH;

    let before = list(&app, &a).await;
    for (name, icon, msg) in [
        ("", "house", NAME_REQUIRED),
        ("   \t ", "house", NAME_REQUIRED),
        (&*"x".repeat(61), "house", NAME_TOO_LONG),
        ("VACACIONES", "house", NAME_TAKEN),
        ("  permiso ESPECIAL ", "house", NAME_TAKEN),
        ("Mudanza", "bell", ICON_INVALID),
        ("Mudanza", "", ICON_INVALID),
        ("Mudanza", "House", ICON_INVALID),
    ] {
        expect_err(&app, c, &type_body(None, name, icon, false), Some(&a), msg).await;
    }
    assert_eq!(
        list(&app, &a).await,
        before,
        "nothing written by rejections"
    );

    // Trimmed, 60 chars ok.
    expect_ok(&app, c, &type_body(None, "  Mudanza  ", "house", false), &a).await;
    let l = list(&app, &a).await;
    assert!(l.contains(r#""name":"Mudanza""#), "{l}");
    let sixty = "ñ".repeat(60);
    expect_ok(&app, c, &type_body(None, &sixty, "clock", false), &a).await;

    // Archive Mudanza: its name stays taken, case-insensitively.
    let mudanza: Uuid = sqlx::query_scalar("SELECT id FROM leave_types WHERE name='Mudanza'")
        .fetch_one(&pool)
        .await
        .unwrap();
    expect_ok(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &mudanza.to_string())]),
        &a,
    )
    .await;
    expect_err(
        &app,
        c,
        &type_body(None, "mudanza", "house", false),
        Some(&a),
        NAME_TAKEN,
    )
    .await;
    // Update to another type's name is refused; recasing its own name is fine.
    let permiso = type_id(&pool, DEMO_ORG_ID, "permiso").await.to_string();
    let snap = list(&app, &a).await;
    expect_err(
        &app,
        UpdateLeaveType::PATH,
        &type_body(Some(&permiso), "mudanza", "house", false),
        Some(&a),
        NAME_TAKEN,
    )
    .await;
    expect_err(
        &app,
        UpdateLeaveType::PATH,
        &type_body(Some(&permiso), " ", "house", false),
        Some(&a),
        NAME_REQUIRED,
    )
    .await;
    expect_err(
        &app,
        UpdateLeaveType::PATH,
        &type_body(Some(&permiso), "Ok", "bell", false),
        Some(&a),
        ICON_INVALID,
    )
    .await;
    assert_eq!(list(&app, &a).await, snap);
    expect_ok(
        &app,
        UpdateLeaveType::PATH,
        &type_body(Some(&permiso), "PERMISO ESPECIAL", "briefcase", false),
        &a,
    )
    .await;
    // The same name in another tenant is allowed.
    expect_ok(&app, c, &type_body(None, "Mudanza", "house", false), &b).await;
    expect_ok(&app, c, &type_body(None, "Descanso", "heart", false), &b).await;
}

// S3 archive / delete / last active ---------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s3_archive_hides_refuses_and_keeps_history(pool: sqlx::PgPool) {
    let admin = user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let rita = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let lidia = user_with_legajo(&pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    sqlx::query("UPDATE employees SET manager_id = $2 WHERE id = $1")
        .bind(rita)
        .bind(lidia)
        .execute(&pool)
        .await
        .unwrap();
    let _ = admin;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    let pid = permiso.to_string();
    insert_request(
        &pool,
        DEMO_ORG_ID,
        rita,
        permiso,
        (pday(1, 2), pday(1, 3)),
        "approved",
        None,
    )
    .await;

    let summary_before = summary_json(&app, &r).await;
    expect_ok(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &pid)]),
        &a,
    )
    .await;

    // Not offered: type list, own balances (card kept but archived), team balances.
    let types = offered_json(&app, &r).await;
    assert!(!types.contains("Permiso especial"), "{types}");
    let own = expect_ok(&app, super::super::data::MyLeaveBalances::PATH, "", &r).await;
    let at = own
        .find(r#""code":"permiso""#)
        .expect("card kept for a user of it");
    assert!(
        own[at..]
            .split('}')
            .next()
            .unwrap()
            .contains(r#""archived":true"#),
        "{own}"
    );
    let team = expect_ok(&app, super::super::team::TeamLeaveBalances::PATH, "", &l).await;
    assert!(
        team.contains(r#""code":"permiso""#) && team.contains(r#""archived":true"#),
        "{team}"
    );
    // Server refuses both entry paths.
    expect_err(
        &app,
        crate::leaves::CreateLeaveRequest::PATH,
        &req("permiso", "2030-03-04", "2030-03-05"),
        Some(&r),
        ARCHIVED_TYPE,
    )
    .await;
    let body = {
        let mut b = form_body(&[("employee_id", &rita.to_string())]);
        b.push('&');
        b.push_str(&req("permiso", "2030-03-04", "2030-03-05"));
        b
    };
    expect_err(
        &app,
        super::super::team::CreateLeaveRequestFor::PATH,
        &body,
        Some(&l),
        ARCHIVED_TYPE,
    )
    .await;
    // Existing requests keep their name and balance rule.
    let mine = expect_ok(&app, crate::leaves::MyLeaveRequests::PATH, "", &r).await;
    assert!(
        mine.contains(r#""leave_type_name":"Permiso especial""#),
        "{mine}"
    );
    assert_eq!(summary_json(&app, &r).await, summary_before);
    // Rendered page: the archived card is there with its icon.
    let (_, html) = page(&app, "/panel/vacaciones", &r).await;
    let track = region(&html, r#"data-vacaciones="saldos""#);
    let card = region(track, r#"data-balance="permiso""#);
    assert!(card.contains(r#"data-icon="briefcase""#), "{card}");

    // Delete refused while used.
    expect_err(
        &app,
        DeleteLeaveType::PATH,
        &form_body(&[("id", &pid)]),
        Some(&a),
        IN_USE,
    )
    .await;
    // Unarchive restores it.
    expect_ok(
        &app,
        UnarchiveLeaveType::PATH,
        &form_body(&[("id", &pid)]),
        &a,
    )
    .await;
    let types = offered_json(&app, &r).await;
    assert!(types.contains("Permiso especial"), "{types}");
    expect_ok(
        &app,
        crate::leaves::CreateLeaveRequest::PATH,
        &req("permiso", "2030-03-04", "2030-03-05"),
        &r,
    )
    .await;
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_s3_last_active_type_through_the_endpoints(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let ids: Vec<String> = futures_ids(&pool).await;
    expect_ok(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &ids[0])]),
        &a,
    )
    .await;
    expect_ok(
        &app,
        DeleteLeaveType::PATH,
        &form_body(&[("id", &ids[1])]),
        &a,
    )
    .await;
    let snap = list(&app, &a).await;
    expect_err(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &ids[2])]),
        Some(&a),
        LAST_ACTIVE,
    )
    .await;
    expect_err(
        &app,
        DeleteLeaveType::PATH,
        &form_body(&[("id", &ids[2])]),
        Some(&a),
        LAST_ACTIVE,
    )
    .await;
    assert_eq!(list(&app, &a).await, snap);
    // A new type frees the last one.
    expect_ok(
        &app,
        CreateLeaveType::PATH,
        &type_body(None, "Mudanza", "house", false),
        &a,
    )
    .await;
    expect_ok(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &ids[2])]),
        &a,
    )
    .await;
}

async fn futures_ids(pool: &sqlx::PgPool) -> Vec<String> {
    let mut out = Vec::new();
    for code in ["vacaciones", "permiso", "enfermedad"] {
        out.push(type_id(pool, DEMO_ORG_ID, code).await.to_string());
    }
    out
}

// S4 ----------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s4_new_type_offered_icon_rendered_archived_card_only_for_users(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let rita = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let raul = user_with_legajo(&pool, "raul@nexo.test", "Raúl", Role::Employee).await;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let r = login(&app, "rita@nexo.test").await;
    let u = login(&app, "raul@nexo.test").await;

    expect_ok(
        &app,
        CreateLeaveType::PATH,
        &type_body(None, "Día de mudanza", "plane", false),
        &a,
    )
    .await;
    let types = offered_json(&app, &r).await;
    assert!(types.contains(r#""code":"dia-de-mudanza""#), "{types}");
    expect_ok(
        &app,
        crate::leaves::CreateLeaveRequest::PATH,
        &req("dia-de-mudanza", "2030-03-04", "2030-03-04"),
        &r,
    )
    .await;
    let (_, html) = page(&app, "/panel/vacaciones", &u).await;
    let card = region(
        region(&html, r#"data-vacaciones="saldos""#),
        r#"data-balance="dia-de-mudanza""#,
    );
    assert!(card.contains(r#"data-icon="plane""#), "{card}");
    // Change its icon from the editor endpoint: the page follows.
    let id: Uuid = sqlx::query_scalar("SELECT id FROM leave_types WHERE code='dia-de-mudanza'")
        .fetch_one(&pool)
        .await
        .unwrap();
    expect_ok(
        &app,
        UpdateLeaveType::PATH,
        &type_body(Some(&id.to_string()), "Día de mudanza", "cake", false),
        &a,
    )
    .await;
    let (_, html) = page(&app, "/panel/vacaciones", &u).await;
    let card = region(
        region(&html, r#"data-vacaciones="saldos""#),
        r#"data-balance="dia-de-mudanza""#,
    );
    assert!(card.contains(r#"data-icon="cake""#), "{card}");

    // Archived "enfermedad": Rita used it in the vacation period in force,
    // Raúl only in the previous one.
    let ill = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        rita,
        ill,
        (pday(2, 2), pday(2, 2)),
        "rejected",
        None,
    )
    .await;
    let last = chrono::NaiveDate::from_ymd_opt(super::super::tests::period(), 6, 1).unwrap();
    insert_request(
        &pool,
        DEMO_ORG_ID,
        raul,
        ill,
        (last, last),
        "approved",
        None,
    )
    .await;
    expect_ok(
        &app,
        ArchiveLeaveType::PATH,
        &form_body(&[("id", &ill.to_string())]),
        &a,
    )
    .await;
    let (_, html) = page(&app, "/panel/vacaciones", &r).await;
    let track = region(&html, r#"data-vacaciones="saldos""#);
    assert_eq!(
        open_tags(track, r#"data-balance="enfermedad""#).len(),
        1,
        "Rita keeps it"
    );
    let (_, html) = page(&app, "/panel/vacaciones", &u).await;
    let track = region(&html, r#"data-vacaciones="saldos""#);
    assert_eq!(
        open_tags(track, r#"data-balance="enfermedad""#).len(),
        0,
        "Raúl does not"
    );
}

// S5 ----------------------------------------------------------------------------

fn remaining(summary: &str) -> i64 {
    let at = summary.find(r#""remaining_days":"#).unwrap() + 17;
    summary[at..]
        .split(|c: char| !c.is_ascii_digit() && c != '-')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_s5_flipping_the_rule_changes_balances_and_warns(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let rita = user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let raul = user_with_legajo(&pool, "raul@nexo.test", "Raúl", Role::Employee).await;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let r = login(&app, "rita@nexo.test").await;
    let u = login(&app, "raul@nexo.test").await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        rita,
        permiso,
        (pday(3, 2), pday(3, 4)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        raul,
        permiso,
        (pday(3, 2), pday(3, 3)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        raul,
        permiso,
        (pday(4, 2), pday(4, 9)),
        "pending",
        None,
    )
    .await;
    let (r0, u0) = (
        remaining(&summary_json(&app, &r).await),
        remaining(&summary_json(&app, &u).await),
    );
    let listed = list(&app, &a).await;
    let at = listed.find(r#""name":"Permiso especial""#).unwrap();
    assert!(
        listed[at..]
            .split('}')
            .next()
            .unwrap()
            .contains(r#""approved_requests":2"#),
        "{listed}"
    );

    // The editor warns with the exact N≠1 text.
    let kind = AdminLeaveType {
        unit: String::new(),
        id: permiso,
        name: "Permiso especial".into(),
        icon: "briefcase".into(),
        deducts_balance: false,
        archived: false,
        requests: 3,
        approved_requests: 2,
        policy_description: None,
        code: String::new(),
        visible: true,
        cap_level: "off".into(),
        cap_amount: None,
        no_effect: false,
    };
    let html = Owner::new().with(move || {
        let state = EditorState::new();
        state.open_edit(kind);
        state.deducts.set(true);
        let refresh = RwSignal::new(0);
        view! { <LeaveTypeEditor state refresh/> }
            .into_view()
            .to_html()
    });
    assert!(
        html.contains(
            "Hay 2 solicitudes aprobadas de este tipo: el saldo de esas personas va a cambiar."
        ),
        "{html}"
    );

    expect_ok(
        &app,
        UpdateLeaveType::PATH,
        &type_body(
            Some(&permiso.to_string()),
            "Permiso especial",
            "briefcase",
            true,
        ),
        &a,
    )
    .await;
    let (r1, u1) = (
        remaining(&summary_json(&app, &r).await),
        remaining(&summary_json(&app, &u).await),
    );
    assert_eq!((r0 - r1, u0 - u1), (3, 2), "approved days now deducted");
    expect_ok(
        &app,
        UpdateLeaveType::PATH,
        &type_body(
            Some(&permiso.to_string()),
            "Permiso especial",
            "briefcase",
            false,
        ),
        &a,
    )
    .await;
    let r2 = remaining(&summary_json(&app, &r).await);
    assert_eq!(r2, r0, "back to not deducting");
}

// Migration 0013 ------------------------------------------------------------------

async fn at_0012(pool: &sqlx::PgPool) -> sqlx::migrate::Migrator {
    let migrator = sqlx::migrate!("./migrations");
    for m in migrator.iter().filter(|m| m.version <= 12) {
        sqlx::raw_sql(&m.sql).execute(pool).await.unwrap();
    }
    migrator
}

#[sqlx::test(migrations = false)]
async fn probe_migration_renames_case_duplicates_per_tenant_and_keeps_requests(pool: sqlx::PgPool) {
    let migrator = at_0012(&pool).await;
    let other: Uuid =
        sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ('B','b') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name) VALUES \
         ($1, 'mud', 'Mudanza'), ($1, 'mud2', 'MUDANZA'), ($1, 'mud3', 'mudanza'), \
         ($2, 'mud', 'mudanza')",
    )
    .bind(DEMO_ORG_ID)
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(
        "INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ('00000000-0000-0000-0000-0000000000e1', '6e65786f-0000-4000-8000-000000000001', \
                 'Ana', 'R', 'ana@x.dev', 'A', '2024-01-01'); \
         INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date) \
         SELECT tenant_id, '00000000-0000-0000-0000-0000000000e1', id, '2026-01-05', '2026-01-06' \
         FROM leave_types WHERE tenant_id = '6e65786f-0000-4000-8000-000000000001' \
           AND code IN ('mud', 'mud2', 'mud3');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let pairs = || async {
        sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT id, leave_type_id FROM leave_requests ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = pairs().await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_types")
        .fetch_one(&pool)
        .await
        .unwrap();
    let m13 = migrator.iter().find(|m| m.version == 13).unwrap();
    sqlx::raw_sql(&m13.sql).execute(&pool).await.unwrap();
    assert_eq!(pairs().await, before);
    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_types")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, count, "nothing lost");
    let names: Vec<(String, String)> = sqlx::query_as(
        "SELECT code, name FROM leave_types WHERE code LIKE 'mud%' ORDER BY tenant_id <> $1, code",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        names,
        [
            ("mud".into(), "Mudanza".into()),
            ("mud2".into(), "MUDANZA (2)".into()),
            ("mud3".into(), "mudanza (3)".into()),
            ("mud".into(), "mudanza".into()),
        ]
    );
}

/// Advisory edge: a renamed duplicate whose suffixed name is already taken.
#[sqlx::test(migrations = false)]
async fn probe_migration_suffix_collision(pool: sqlx::PgPool) {
    let migrator = at_0012(&pool).await;
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name) VALUES \
         ($1, 'a', 'Mudanza'), ($1, 'b', 'MUDANZA'), ($1, 'c', 'Mudanza (2)')",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let m13 = migrator.iter().find(|m| m.version == 13).unwrap();
    let res = sqlx::raw_sql(&m13.sql).execute(&pool).await;
    assert!(res.is_ok(), "0013 fails on a suffix collision: {res:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_leader_and_collaborator_refused_and_seeded_icons(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let a = login(&app, "admin@nexo.test").await;
    let before = list(&app, &a).await;
    for (name, icon) in [
        ("Vacaciones", "tree-palm"),
        ("Permiso especial", "briefcase"),
        ("Enfermedad", "stethoscope"),
    ] {
        let at = before.find(&format!(r#""name":"{name}""#)).unwrap();
        assert!(
            before[at..]
                .split('}')
                .next()
                .unwrap()
                .contains(&format!(r#""icon":"{icon}""#)),
            "{before}"
        );
    }
    let id = type_id(&pool, DEMO_ORG_ID, "enfermedad").await.to_string();
    for email in ["lider@nexo.test", "colab@nexo.test"] {
        let s = login(&app, email).await;
        for (path, body) in [
            (AdminLeaveTypes::PATH, String::new()),
            (
                CreateLeaveType::PATH,
                type_body(None, "Nueva", "house", true),
            ),
            (
                UpdateLeaveType::PATH,
                type_body(Some(&id), "Nueva", "house", true),
            ),
            (ArchiveLeaveType::PATH, form_body(&[("id", &id)])),
            (UnarchiveLeaveType::PATH, form_body(&[("id", &id)])),
            (DeleteLeaveType::PATH, form_body(&[("id", &id)])),
        ] {
            expect_err(&app, path, &body, Some(&s), DENIED).await;
        }
        let (st, html) = page(&app, "/admin/vacaciones", &s).await;
        assert_eq!(st, StatusCode::OK);
        assert!(
            html.contains(DENIED) && !html.contains("data-leave-type="),
            "{email}"
        );
    }
    assert_eq!(list(&app, &a).await, before);
}

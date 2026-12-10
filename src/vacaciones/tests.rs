//! "Mis vacaciones" tests: the balances query and its endpoint, and the
//! page rendered through the real router (session cookie, shell, Suspense
//! streaming).

use super::data::{ssr, LeaveBalance, MyBalances};
use crate::auth::Role;
use crate::employees::ssr as legajo;
use crate::employees::EmployeeInput;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, nesting_violations, open_tags};
use axum::body::{to_bytes, Body};
use axum::http::{
    header::{ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

/// Password shared by every seeded user.
pub(super) const PASSWORD: &str = "vacaciones-pass-123";

// ---------------------------------------------------------------------------
// Seeding
// ---------------------------------------------------------------------------

pub(super) fn employee_input(first: &str, email: &str) -> EmployeeInput {
    EmployeeInput {
        first_name: first.into(),
        last_name: "Prueba".into(),
        email: email.into(),
        position: "Analista".into(),
        department_id: None,
        manager_id: None,
        location: None,
        phone: None,
        // Mar 1 of the current period's year: 14 days in that period and
        // nothing earlier to carry (S2, S3 of
        // `odd/tasks/vacaciones-periodo-lct.md`), whatever today is.
        hire_date: format!("{}-03-01", period()),
        birth_date: None,
    }
}

/// The demo catalog as migration 0005 left it: the three types, with
/// "permiso" active. Tests of other features use it so the reference
/// catalog of 0026 does not change what they count; the seed itself is
/// tested in `leaves::migration_0026_tests`.
pub(super) async fn legacy_catalog(pool: &sqlx::PgPool, tenant_id: Uuid) {
    sqlx::query(
        "DELETE FROM leave_types WHERE tenant_id = $1 \
           AND code NOT IN ('vacaciones', 'permiso', 'enfermedad')",
    )
    .bind(tenant_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE leave_types SET archived_at = NULL WHERE tenant_id = $1 AND code = 'permiso'",
    )
    .bind(tenant_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE leave_types SET name = 'Enfermedad' WHERE tenant_id = $1 AND code = 'enfermedad'",
    )
    .bind(tenant_id)
    .execute(pool)
    .await
    .unwrap();
}

/// A demo-organization user with a legajo of its own; returns the legajo.
pub(super) async fn user_with_legajo(
    pool: &sqlx::PgPool,
    email: &str,
    first: &str,
    role: Role,
) -> Uuid {
    legacy_catalog(pool, DEMO_ORG_ID).await;
    let employee_id = legajo::save(pool, DEMO_ORG_ID, None, &employee_input(first, email))
        .await
        .unwrap();
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .bind(employee_id)
    .execute(pool)
    .await
    .unwrap();
    employee_id
}

/// The id of `code` in the catalog of `tenant_id`.
pub(super) async fn type_id(pool: &sqlx::PgPool, tenant_id: Uuid, code: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM leave_types WHERE tenant_id = $1 AND code = $2")
        .bind(tenant_id)
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Adds a leave type to the catalog of `tenant_id`; returns its id.
pub(super) async fn add_type(
    pool: &sqlx::PgPool,
    tenant_id: Uuid,
    code: &str,
    name: &str,
    deducts: bool,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (tenant_id, code) \
         DO UPDATE SET name = $3, deducts_balance = $4 RETURNING id",
    )
    .bind(tenant_id)
    .bind(code)
    .bind(name)
    .bind(deducts)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Inserts a request row directly (any tenant, any status).
pub(super) async fn insert_request(
    pool: &sqlx::PgPool,
    tenant_id: Uuid,
    employee_id: Uuid,
    leave_type_id: Uuid,
    (start, end): (NaiveDate, NaiveDate),
    status: &str,
    reason: Option<&str>,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status, reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(tenant_id)
    .bind(employee_id)
    .bind(leave_type_id)
    .bind(start)
    .bind(end)
    .bind(status)
    .bind(reason)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A day of the current year in the demo company's zone.
pub(super) fn day(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year(), month, day).unwrap()
}

pub(super) fn year() -> i32 {
    crate::leaves::clock_tests::demo_today().year()
}

/// The vacation period in force today in the demo company's zone.
pub(super) fn period() -> i32 {
    let today = crate::leaves::clock_tests::demo_today();
    crate::leaves::policy::LeavePolicy::default().current_period(today)
}

/// A day of the vacation period in force: October to December of its
/// year, January to September of the next one.
pub(super) fn pday(month: u32, day: u32) -> NaiveDate {
    let year = if month >= 10 { period() } else { period() + 1 };
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// Another organization with its own catalog; returns `(tenant, vacation
/// type, extra type)`.
pub(super) async fn org_b(pool: &sqlx::PgPool) -> (Uuid, Uuid, Uuid) {
    let tenant_id: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let vacation = add_type(pool, tenant_id, "vacaciones", "Vacaciones B", true).await;
    let extra = add_type(pool, tenant_id, "sabatico", "Sabático B", false).await;
    // B keeps only those two: the rest of the reference seed goes.
    sqlx::query(
        "DELETE FROM leave_types WHERE tenant_id = $1 AND code NOT IN ('vacaciones', 'sabatico')",
    )
    .bind(tenant_id)
    .execute(pool)
    .await
    .unwrap();
    (tenant_id, vacation, extra)
}

/// `(name, capped, available, used, pending)` of each balance, in order.
fn summary(data: &MyBalances) -> Vec<(&str, bool, Option<i64>, i64, i64)> {
    data.balances
        .iter()
        .map(|b: &LeaveBalance| {
            (
                b.name.as_str(),
                b.deducts_balance,
                b.remaining_days,
                b.used_days,
                b.pending_days,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// HTTP helpers
// ---------------------------------------------------------------------------

pub(super) fn app(pool: sqlx::PgPool) -> axum::Router {
    crate::router::build_router(pool, get_configuration(None).unwrap().leptos_options)
}

pub(super) fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            let encode = |text: &str| -> String {
                text.bytes()
                    .map(|b| match b {
                        b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                            char::from(b).to_string()
                        }
                        b' ' => "+".to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect()
            };
            format!("{}={}", encode(key), encode(value))
        })
        .collect::<Vec<_>>()
        .join("&")
}

pub(super) async fn text(response: axum::http::Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// POSTs a form to a server-function endpoint; returns the status, the
/// `Set-Cookie` header and the body.
pub(super) async fn post(
    app: &axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, Option<String>, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let session_cookie = response
        .headers()
        .get(SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_string());
    (status, session_cookie, text(response).await)
}

/// The balance of the period in force as the removed `my_leave_summary`
/// answered it, read from the live "Mis saldos" payload of `session`
/// ([`super::data::MyLeaveBalances`], S10 of
/// `odd/tasks/vacaciones-cierre.md`): the vacation card's numbers, with
/// the used and pending days of every capped type, as the period's balance
/// counts them.
pub(super) async fn my_summary(app: &axum::Router, session: &str) -> crate::leaves::LeaveSummary {
    let (status, _, body) = post(app, super::data::MyLeaveBalances::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let data: MyBalances = leptos::serde_json::from_str(&body).unwrap();
    let vacation = data
        .balances
        .iter()
        .find(|b| b.code == "vacaciones")
        .expect("the vacation card");
    let capped = || data.balances.iter().filter(|b| b.deducts_balance);
    crate::leaves::LeaveSummary {
        period: data.period,
        period_end: data.period_end,
        base_days: vacation.base_days,
        carried_days: vacation.carried_days,
        total_days: vacation.total_days,
        used_days: capped().map(|b| b.used_days).sum(),
        pending_days: capped().map(|b| b.pending_days).sum(),
        remaining_days: vacation.remaining_days.unwrap_or_default(),
        carried_left_days: vacation.carried_left_days,
        carried_older: vacation.carried_older,
    }
}

/// A vacation request of the person signed in as `session`, from `from`
/// to `to`; returns its id. Starting today or later it is their own
/// request through the router. An earlier start only RR.HH. may load (S2
/// of `odd/tasks/vacaciones-cierre.md`): it is written as such a
/// historical load, pending, with no author.
pub(super) async fn request_as(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    session: &str,
    (from, to): (NaiveDate, NaiveDate),
) -> Uuid {
    if from >= crate::leaves::clock_tests::demo_today() {
        let body = form_body(&[
            ("input[leave_type_code]", "vacaciones"),
            ("input[start_date]", &from.to_string()),
            ("input[end_date]", &to.to_string()),
        ]);
        let (status, _, text) = post(
            app,
            crate::leaves::CreateLeaveRequest::PATH,
            &body,
            Some(session),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{from} {to}: {text}");
        return leptos::serde_json::from_str(&text).unwrap();
    }
    let (tenant, employee): (Uuid, Uuid) = sqlx::query_as(
        "SELECT u.tenant_id, u.employee_id FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = $1",
    )
    .bind(crate::auth::ssr::hash_token(session))
    .fetch_one(pool)
    .await
    .unwrap();
    let vacation = type_id(pool, tenant, "vacaciones").await;
    insert_request(
        pool,
        tenant,
        employee,
        vacation,
        (from, to),
        "pending",
        None,
    )
    .await
}

/// Signs `email` in through the login server fn; returns the session token.
pub(super) async fn login(app: &axum::Router, email: &str) -> String {
    let body = form_body(&[("email", email), ("password", PASSWORD)]);
    let (status, cookie, text) = post(app, crate::auth::Login::PATH, &body, None).await;
    assert_eq!(status, StatusCode::OK, "login for {email}: {text}");
    let cookie = cookie.expect("login sets the session cookie");
    cookie
        .strip_prefix("nexo_session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no session cookie: {cookie}"))
        .to_string()
}

/// GETs a page as a browser does; returns status and body.
pub(super) async fn page(app: &axum::Router, path: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(ACCEPT, "text/html")
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    (status, text(response).await)
}

/// The element that opens with the first tag containing `marker`, up to
/// its matching close (nesting-aware for the same tag name).
pub(super) fn region<'a>(html: &'a str, marker: &str) -> &'a str {
    let tag = open_tags(html, marker)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no tag with {marker}"));
    let start = html.find(tag).unwrap();
    let name: String = tag[1..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let find_open = |from: usize| {
        html[from..]
            .match_indices(&open)
            .map(|(i, _)| i + from)
            .find(|&i| {
                html[i + open.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_whitespace() || c == '>' || c == '/')
            })
    };
    let mut depth = 0usize;
    let mut at = start;
    loop {
        let next_open = find_open(at + 1);
        let next_close = html[at..].find(&close).map(|i| i + at).expect("closes");
        match next_open {
            Some(o) if o < next_close => {
                depth += 1;
                at = o;
            }
            _ => {
                if depth == 0 {
                    return &html[start..next_close + close.len()];
                }
                depth -= 1;
                at = next_close + 1;
            }
        }
    }
}

/// Whether the opening tag has the boolean attribute `name`.
pub(super) fn has_flag(tag: &str, name: &str) -> bool {
    tag.split(|c: char| c.is_whitespace() || c == '>')
        .any(|part| part == name || part.starts_with(&format!("{name}=")))
}

/// JSON payloads streamed for the client's resources.
pub(super) fn resolved_resources(body: &str) -> Vec<&str> {
    body.split("__RESOLVED_RESOURCES[")
        .skip(1)
        .filter_map(|rest| rest.split_once("] = \""))
        .map(|(_, value)| {
            let end = ["\";__", "\";</script>"]
                .iter()
                .filter_map(|close| value.find(close))
                .min()
                .unwrap_or(value.len());
            &value[..end]
        })
        .collect()
}

/// Suspense boundaries of the page (Leptos' `<!--s-…-o-->` markers).
pub(super) fn suspense_boundaries(body: &str) -> usize {
    body.split("<!--s-")
        .skip(1)
        .filter(|rest| {
            rest.split("-->")
                .next()
                .is_some_and(|marker| marker.ends_with("-o"))
        })
        .count()
}

// ---------------------------------------------------------------------------
// Balances
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn balances_show_available_for_capped_and_used_for_uncapped(pool: sqlx::PgPool) {
    let me = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    let vacaciones = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let enfermedad = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "permiso").await;
    let mut rows = vec![
        // Vacaciones: 3 approved, 2 pending (not subtracted), 5 rejected.
        (vacaciones, (pday(1, 5), pday(1, 7)), "approved"),
        (vacaciones, (pday(2, 2), pday(2, 3)), "pending"),
        (vacaciones, (pday(3, 2), pday(3, 6)), "rejected"),
        // Enfermedad: 4 approved; Permiso especial: 1 pending.
        (enfermedad, (pday(4, 6), pday(4, 9)), "approved"),
        (permiso, (pday(5, 4), pday(5, 4)), "pending"),
    ];
    // The previous period's approved vacation does not count in this one.
    let previous = |m, d| NaiveDate::from_ymd_opt(period() - 1, m, d).unwrap();
    rows.push((vacaciones, (previous(12, 1), previous(12, 10)), "approved"));
    for (leave_type, dates, status) in rows {
        insert_request(&pool, DEMO_ORG_ID, me, leave_type, dates, status, None).await;
    }

    let data = ssr::balances(&pool, DEMO_ORG_ID, me, period())
        .await
        .unwrap();

    assert_eq!(data.period, period());
    assert_eq!(
        summary(&data),
        vec![
            ("Vacaciones", true, Some(11), 3, 2),
            ("Enfermedad", false, None, 4, 0),
            ("Permiso especial", false, None, 0, 1),
        ],
        "in the order RR.HH. chose (S5 of `licencias-referencia`); \
         available = 14 − 3 approved, pending not subtracted"
    );
    let codes: Vec<&str> = data.balances.iter().map(|b| b.code.as_str()).collect();
    assert_eq!(codes, ["vacaciones", "enfermedad", "permiso"]);
    assert!(data.balances.iter().all(|b| b.total_days == 14));

    // An entitlement override moves the available days, nothing else.
    sqlx::query(
        "INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) \
         VALUES ($1, $2, $3, 20)",
    )
    .bind(DEMO_ORG_ID)
    .bind(me)
    .bind(period())
    .execute(&pool)
    .await
    .unwrap();
    let data = ssr::balances(&pool, DEMO_ORG_ID, me, period())
        .await
        .unwrap();
    assert_eq!(summary(&data)[0], ("Vacaciones", true, Some(17), 3, 2));
    assert_eq!(data.balances[0].total_days, 20);
}

#[sqlx::test(migrations = "./migrations")]
async fn balances_count_only_the_tenant_catalog_and_rows(pool: sqlx::PgPool) {
    let me = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    let (b, b_vacation, b_extra) = org_b(&pool).await;
    // B rows pointing at A's employee, and an A row typed with B's catalog.
    insert_request(
        &pool,
        b,
        me,
        b_vacation,
        (pday(1, 5), pday(1, 9)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        b,
        me,
        b_extra,
        (pday(2, 2), pday(2, 3)),
        "pending",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        b_vacation,
        (pday(3, 2), pday(3, 3)),
        "approved",
        None,
    )
    .await;

    let data = ssr::balances(&pool, DEMO_ORG_ID, me, period())
        .await
        .unwrap();

    assert_eq!(
        summary(&data),
        vec![
            ("Vacaciones", true, Some(14), 0, 0),
            ("Enfermedad", false, None, 0, 0),
            ("Permiso especial", false, None, 0, 0),
        ],
        "B's catalog and rows never reach A's balances"
    );

    // B sees exactly its own catalog.
    let data = ssr::balances(&pool, b, me, period()).await.unwrap();
    let names: Vec<&str> = data.balances.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Vacaciones B", "Sabático B"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn balances_endpoint_uses_the_session_tenant(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    org_b(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;

    let path = super::data::MyLeaveBalances::PATH;
    let (status, _, body) = post(&app, path, "", Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for name in ["Vacaciones", "Enfermedad", "Permiso especial"] {
        assert!(
            body.contains(&format!(r#""name":"{name}""#)),
            "{name}: {body}"
        );
    }
    assert!(!body.contains("Vacaciones B"), "{body}");
    assert!(!body.contains("Sab"), "{body}");

    // Signed out: no balances.
    let (status, _, body) = post(&app, path, "", None).await;
    assert_ne!(status, StatusCode::OK, "{body}");
    assert!(!body.contains("Vacaciones"), "{body}");
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn page_has_tabs_a_card_per_type_and_a_closed_drawer(pool: sqlx::PgPool) {
    let me = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    let enfermedad = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let vacaciones = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        enfermedad,
        (pday(1, 5), pday(1, 7)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        vacaciones,
        (pday(2, 2), pday(2, 5)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        vacaciones,
        (pday(3, 2), pday(3, 3)),
        "pending",
        None,
    )
    .await;
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;

    let (status, body) = page(&app, "/panel/vacaciones", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());

    // Hidden page title, then the tabs (40 px), Solicitudes selected.
    let h1 = open_tags(&body, "<h1")[0];
    assert!(has_class(h1, "sr-only"), "{h1}");
    assert!(body.contains(">Vacaciones y permisos</h1>"));
    let tabs = open_tags(&body, r#"role="tab""#);
    assert_eq!(tabs.len(), 2, "{tabs:?}");
    assert_eq!(
        attr(tabs[0], "href"),
        Some("/panel/vacaciones?tab=solicitudes")
    );
    assert_eq!(attr(tabs[0], "aria-selected"), Some("true"));
    assert_eq!(
        attr(tabs[1], "href"),
        Some("/panel/vacaciones?tab=calendario")
    );
    assert!(has_class(tabs[0], "h-10"), "{}", tabs[0]);
    let panel = open_tags(&body, r#"role="tabpanel""#)[0];
    assert_eq!(attr(panel, "aria-labelledby"), Some("tab-tab-solicitudes"));

    // One card per type of the tenant (147 px at least), in the order
    // RR.HH. chose (S5 of `licencias-referencia`; by default Vacaciones
    // first, S8).
    let track = region(&body, r#"data-vacaciones="saldos""#);
    assert_eq!(
        attr(open_tags(track, "<ul")[0], "aria-label"),
        Some("Saldo por tipo de licencia, 3 tipos")
    );
    let cards = open_tags(track, "data-balance=");
    let codes: Vec<&str> = cards
        .iter()
        .map(|card| attr(card, "data-balance").unwrap())
        .collect();
    assert_eq!(codes, ["vacaciones", "enfermedad", "permiso"]);
    for card in &cards {
        assert!(card.starts_with("<li"), "{card}");
        for class in ["min-h-[147px]", "snap-start", "rounded-card", "shadow-card"] {
            assert!(has_class(card, class), "{class} in {card}");
        }
    }
    // Vacaciones: 14 − 4 approved = 10 available (the 2 pending stay),
    // and the period it counts.
    let vac = region(track, r#"data-balance="vacaciones""#);
    assert!(vac.contains(">Vacaciones</h3>"), "{vac}");
    assert!(vac.contains(">10</b>"), "{vac}");
    let line = format!(
        ">Período {} · hasta el 30 sep {}</p>",
        period(),
        period() + 1
    );
    assert!(vac.contains(&line), "{vac}");
    assert!(vac.contains(">días</span>"), "{vac}");
    assert!(vac.contains(">Disponible</p>"), "{vac}");
    let info = open_tags(vac, r#"aria-label="Reglas de Vacaciones""#);
    assert_eq!(info.len(), 1, "{vac}");
    assert_eq!(attr(info[0], "aria-expanded"), Some("false"));
    // Enfermedad: no cap, shows what was used.
    let enf = region(track, r#"data-balance="enfermedad""#);
    assert!(enf.contains(">3</b>"), "{enf}");
    assert!(enf.contains(">Utilizado en el período</p>"), "{enf}");
    // Three types fit: the arrows' row stays hidden.
    let carousel = region(&body, r#"data-vacaciones="carrusel""#);
    let arrows = open_tags(carousel, r#"data-carousel="controles""#)[0];
    assert!(has_flag(arrows, "hidden"), "{arrows}");

    // Solicitar opens the drawer; closed, the dialog is not in the page.
    let solicitar = open_tags(&body, r#"data-vacaciones="solicitar""#);
    assert_eq!(solicitar.len(), 1, "{solicitar:?}");
    assert_eq!(attr(solicitar[0], "aria-haspopup"), Some("dialog"));
    assert_eq!(attr(solicitar[0], "aria-expanded"), Some("false"));
    assert!(has_class(solicitar[0], "bg-brand-600"), "{}", solicitar[0]);
    assert!(body.contains("Solicitar</button>"));
    assert!(
        !body.contains(r#"role="dialog" aria-modal"#),
        "drawer closed"
    );
    assert!(!body.contains("Enviar solicitud"), "drawer closed");
}

#[sqlx::test(migrations = "./migrations")]
async fn carousel_arrows_show_with_their_words_beyond_four_types(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    add_type(&pool, DEMO_ORG_ID, "examen", "Días de examen", true).await;
    add_type(&pool, DEMO_ORG_ID, "mudanza", "Mudanza", false).await;
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;

    let (_, body) = page(&app, "/panel/vacaciones", &session).await;

    let track = region(&body, r#"data-vacaciones="saldos""#);
    let cards = open_tags(track, "data-balance=");
    assert_eq!(cards.len(), 5);
    // As many whole cards as fit the area (S8): one, then two, three,
    // four and five as it widens.
    let carousel = region(&body, r#"data-vacaciones="carrusel""#);
    assert!(has_class(open_tags(carousel, "<div")[0], "@container"));
    for class in [
        "basis-full",
        "@lg:basis-[calc((100%-8px)/2)]",
        "@3xl:basis-[calc((100%-16px)/3)]",
        "@5xl:basis-[calc((100%-24px)/4)]",
        "@7xl:basis-[calc((100%-32px)/5)]",
    ] {
        assert!(has_class(cards[0], class), "{class}: {}", cards[0]);
    }
    // More cards than fit: the arrows show, with their words (S8), the
    // first one disabled at the start.
    let arrows = open_tags(carousel, r#"data-carousel="controles""#)[0];
    assert!(!has_flag(arrows, "hidden"), "{arrows}");
    let prev = open_tags(carousel, r#"data-carousel="prev""#)[0];
    let next = open_tags(carousel, r#"data-carousel="next""#)[0];
    assert!(has_flag(prev, "disabled"), "at the start: {prev}");
    assert!(
        !has_flag(next, "disabled"),
        "more cards to the right: {next}"
    );
    assert!(!has_flag(prev, "hidden") && !has_flag(next, "hidden"));
    assert!(region(carousel, r#"data-carousel="next""#).contains(">Siguientes</span>"));
    assert!(region(carousel, r#"data-carousel="prev""#).contains(">Anteriores</span>"));
    for arrow in [prev, next] {
        assert_eq!(attr(arrow, "aria-controls"), Some("vacaciones-saldos"));
        assert_eq!(attr(arrow, "type"), Some("button"));
    }
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn requests_table_lists_requests_or_the_empty_state(pool: sqlx::PgPool) {
    let me = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;

    // No requests yet: header kept, empty state inside.
    let (_, body) = page(&app, "/panel/vacaciones", &session).await;
    assert!(region(&body, r#"aria-labelledby="vac-mis-title""#).contains(">Mis solicitudes</h2>"));
    let section = region(&body, r#"data-vacaciones="tabla""#);
    assert!(section.contains("<table"), "{section}");
    assert!(
        section.contains(">Todavía no pediste licencias<"),
        "{section}"
    );
    assert!(!section.contains("data-row-key"), "{section}");

    let vacaciones = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let enfermedad = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let jan = |d| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
    let dec = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        vacaciones,
        (dec(28), jan(3)),
        "pending",
        Some("Viaje a Bariloche"),
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        enfermedad,
        (jan(11), jan(12)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        vacaciones,
        (jan(20), jan(20)),
        "rejected",
        None,
    )
    .await;

    let (_, body) = page(&app, "/panel/vacaciones", &session).await;
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let section = region(&body, r#"data-vacaciones="tabla""#);
    let headers: Vec<&str> = section
        .split("<th ")
        .skip(1)
        .map(|rest| &rest[..rest.find("</th>").unwrap()])
        .collect();
    assert_eq!(headers.len(), 6, "{section}");
    for (header, label) in headers.iter().zip([
        "Tipo de licencia",
        "Estado",
        "Solicitada el",
        "Fechas",
        "Duración",
        "Acciones",
    ]) {
        assert!(header.contains(label), "{label} in {header}");
    }
    let rows = open_tags(section, "data-row-key");
    assert_eq!(rows.len(), 3, "{section}");
    for cell in open_tags(section, "<td") {
        assert!(has_class(cell, "h-16"), "64 px rows: {cell}");
    }
    let pills: Vec<&str> = open_tags(section, "data-status=")
        .iter()
        .map(|pill| attr(pill, "data-status").unwrap())
        .collect();
    let mut sorted = pills.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["danger", "success", "warning"], "{section}");
    for label in [">Pendiente<", ">Aprobada<", ">Rechazada<"] {
        assert!(section.contains(label), "{label}");
    }
    // "Fechas": start → end (one date for a single day).
    for (start, end) in [
        ("28 dic 2026", "3 ene 2027"),
        ("11 ene 2027", "12 ene 2027"),
    ] {
        let at = section.find(&format!(">{start}<")).expect(start);
        let rest = &section[at..];
        let arrow = rest.find(r#"data-icon="arrow-right""#).expect("arrow");
        assert!(arrow < rest.find(&format!(">{end}<")).expect(end), "{rest}");
    }
    assert!(section.contains(">20 ene 2027<"), "{section}");
    assert_eq!(section.matches(r#"data-icon="arrow-right""#).count(), 2);
    // Every row has its menu ("Ver detalle"); the drawer starts closed.
    let menus = open_tags(section, r#"aria-haspopup="menu""#);
    assert_eq!(menus.len(), 3, "{section}");
    for menu in &menus {
        assert_eq!(attr(menu, "aria-label"), Some("Acciones de la solicitud"));
    }
    assert!(!body.contains(r#"role="dialog""#), "drawer closed");
    assert!(section.contains(">7 días<"), "{section}");
    assert!(section.contains(">2 días<"), "{section}");
    assert!(section.contains(">1 día<"), "{section}");
    assert!(section.contains(">Viaje a Bariloche<"), "{section}");
    assert!(!section.contains("Todavía no pediste"), "{section}");
}

#[sqlx::test(migrations = "./migrations")]
async fn calendar_tab_shows_the_area_calendar_to_everyone(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Employee).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    let app = app(pool.clone());

    for email in ["paula@nexo.test", "lider@nexo.test"] {
        let session = login(&app, email).await;
        let (status, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
        assert_eq!(status, StatusCode::OK);
        let tabs = open_tags(&body, r#"role="tab""#);
        assert_eq!(attr(tabs[1], "aria-selected"), Some("true"));
        let panel = open_tags(&body, r#"role="tabpanel""#)[0];
        assert_eq!(attr(panel, "aria-labelledby"), Some("tab-tab-calendario"));
        assert!(!body.contains("Mis saldos"), "only the active panel");
        let panel = region(&body, r#"data-vacaciones="calendario""#);
        assert!(
            panel.contains(">Calendario de tu área</h2>"),
            "{email}: {panel}"
        );
        assert!(!panel.contains("El calendario llega pronto"), "{email}");
        // Neither has an área (S7): each sees only themselves, listed
        // even without requests (S6 of `odd/tasks/licencias-referencia.md`).
        let toolbar = region(&body, r#"data-calendario="toolbar""#);
        assert!(
            toolbar.contains(">No tenés un área asignada: ves solo tus ausencias.</p>"),
            "{email}: {toolbar}"
        );
        let grid = region(&body, r#"data-calendario="grid""#);
        assert!(grid.contains(">1 de 1 · Sin área</small>"), "{grid}");
        assert!(grid.contains(">Sin ausencias en "), "{grid}");
        let other = if email.starts_with("paula") {
            "Lidia Prueba"
        } else {
            "Paula Prueba"
        };
        assert!(!body.contains(other), "{email}: {other} is not in the área");
        assert_eq!(nesting_violations(&body), Vec::<String>::new());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn vacaciones_streams_the_data_of_every_suspense(pool: sqlx::PgPool) {
    let me = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Leader).await;
    let vacaciones = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        me,
        vacaciones,
        (day(1, 5), day(1, 7)),
        "pending",
        Some("vacaciones-stream"),
    )
    .await;
    add_type(&pool, DEMO_ORG_ID, "streamtipo", "Tipostream", false).await;
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;

    for (path, markers) in [
        (
            "/panel/vacaciones",
            &["vacaciones-stream", "Tipostream"][..],
        ),
        ("/panel/vacaciones?tab=calendario", &["Paula Prueba"][..]),
    ] {
        let (_, body) = page(&app, path, &session).await;
        let boundaries = suspense_boundaries(&body);
        let resources = resolved_resources(&body);
        // One resource is the shell's session guard; every boundary needs
        // at least one more.
        assert!(boundaries >= 1, "{path}: {boundaries} boundaries");
        assert!(
            resources.len() > boundaries,
            "{path}: {boundaries} boundaries, {} resources",
            resources.len()
        );
        for marker in markers {
            assert!(
                resources.iter().any(|data| data.contains(marker)),
                "{path}: {marker} not streamed"
            );
        }
    }
}

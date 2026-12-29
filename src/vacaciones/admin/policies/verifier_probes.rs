//! The independent verifier's probes of politicas-empresa T1 (S1–S5),
//! adopted as regression tests: everything through the real router
//! (balance versioning, request rules at the three levels on own and
//! on-behalf creation, authorization, validation, history, zone,
//! migration 0015 → 0016). Every expected number is computed here by hand
//! from the facts seeded.

use axum::http::StatusCode;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::super::super::tests::{
    app, form_body, insert_request, login, org_b, page, period, post, type_id, user_with_legajo,
    PASSWORD,
};
use super::server::{AdminLeavePolicy, SaveBalancePolicy, SaveRequestRules, SaveTimeZone};
use super::store_tests::snapshot;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}
fn today() -> NaiveDate {
    crate::leaves::clock_tests::demo_today()
}
fn next_wd(from: NaiveDate, wd: Weekday) -> NaiveDate {
    let mut day = from;
    while day.weekday() != wd {
        day = day.succ_opt().unwrap();
    }
    day
}
fn weekdays(from: NaiveDate, to: NaiveDate) -> i64 {
    from.iter_days()
        .take_while(|x| *x <= to)
        .filter(|x| !matches!(x.weekday(), Weekday::Sat | Weekday::Sun))
        .count() as i64
}

async fn company_since(pool: &sqlx::PgPool, tenant: Uuid, day: NaiveDate) {
    sqlx::query("UPDATE organizations SET created_at = $2 WHERE id = $1")
        .bind(tenant)
        .bind(day.and_hms_opt(15, 0, 0).unwrap().and_utc())
        .execute(pool)
        .await
        .unwrap();
}
async fn set_emp(pool: &sqlx::PgPool, id: Uuid, hire: NaiveDate, manager: Option<Uuid>) {
    sqlx::query("UPDATE employees SET hire_date = $2, manager_id = $3 WHERE id = $1")
        .bind(id)
        .bind(hire)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
}
async fn ent(pool: &sqlx::PgPool, tenant: Uuid, id: Uuid, year: i32, days: i32) {
    sqlx::query("INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) VALUES ($1, $2, $3, $4)")
        .bind(tenant)
        .bind(id)
        .bind(year)
        .bind(days)
        .execute(pool)
        .await
        .unwrap();
}
async fn summary(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    id: Uuid,
    q: i32,
) -> crate::leaves::LeaveSummary {
    crate::leaves::ssr::summary(pool, tenant, id, q)
        .await
        .unwrap()
}
async fn rows(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', effective_from_period, carry_over, first_year) FROM leave_balance_policies \
         WHERE tenant_id = $1 ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}
async fn log(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', changed_by, field, coalesce(effective_from_period::text, '-'), old_value, new_value) \
         FROM leave_policy_changes WHERE tenant_id = $1 ORDER BY seq",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}
async fn user_id(pool: &sqlx::PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn request_count(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}
/// An admin of another tenant (no legajo); returns the tenant.
async fn tenant_b_admin(pool: &sqlx::PgPool, email: &str) -> Uuid {
    let (tenant, _, _) = org_b(pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, $2, $3, 'admin')",
    )
    .bind(tenant)
    .bind(email)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    tenant
}
async fn save_balance(
    app: &axum::Router,
    s: &str,
    carry: &str,
    first: &str,
) -> (StatusCode, String) {
    let (st, _, t) = post(
        app,
        SaveBalancePolicy::PATH,
        &form_body(&[("carry_over", carry), ("first_year", first)]),
        Some(s),
    )
    .await;
    (st, t)
}
fn rules_body(v: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = [
        ("monday", "off"),
        ("min_stretch", "off"),
        ("min_stretch_days", "7"),
        ("window", "off"),
        ("window_from_day", "1"),
        ("window_from_month", "1"),
        ("window_to_day", "31"),
        ("window_to_month", "12"),
        ("notice", "off"),
        ("notice_days", "30"),
    ]
    .iter()
    .map(|(k, x)| (k.to_string(), x.to_string()))
    .collect();
    for (k, x) in v {
        pairs.iter_mut().find(|(kk, _)| kk == k).unwrap().1 = x.to_string();
    }
    let named: Vec<(String, String)> = pairs
        .into_iter()
        .map(|(k, x)| (format!("input[{k}]"), x))
        .collect();
    let refs: Vec<(&str, &str)> = named
        .iter()
        .map(|(k, x)| (k.as_str(), x.as_str()))
        .collect();
    form_body(&refs)
}
async fn save_rules(app: &axum::Router, s: &str, v: &[(&str, &str)]) -> (StatusCode, String) {
    let (st, _, t) = post(app, SaveRequestRules::PATH, &rules_body(v), Some(s)).await;
    (st, t)
}
fn req_body(code: &str, start: NaiveDate, end: NaiveDate, behalf: Option<Uuid>) -> String {
    let (s, e) = (start.to_string(), end.to_string());
    let mut v = vec![
        ("input[leave_type_code]", code),
        ("input[start_date]", s.as_str()),
        ("input[end_date]", e.as_str()),
    ];
    let id = behalf.map(|x| x.to_string());
    if let Some(id) = id.as_deref() {
        v.insert(0, ("employee_id", id));
    }
    form_body(&v)
}

// ---------------------------------------------------------------- S2
#[sqlx::test(migrations = "./migrations")]
async fn zz_s2_versioning(pool: sqlx::PgPool) {
    let p = period();
    company_since(&pool, DEMO_ORG_ID, d(p - 3, 11, 1)).await;
    user_with_legajo(&pool, "admin@zz.test", "Ada", Role::Admin).await;
    let x = user_with_legajo(&pool, "x@zz.test", "Xavi", Role::Employee).await;
    set_emp(&pool, x, d(p - 10, 3, 1), None).await;
    for q in p - 3..=p + 2 {
        ent(&pool, DEMO_ORG_ID, x, q, 20).await;
    }
    let vac = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    for (s, n) in [
        (d(p - 3, 11, 2), 20u64),
        (d(p - 2, 11, 3), 5),
        (d(p - 1, 11, 3), 2),
    ] {
        insert_request(
            &pool,
            DEMO_ORG_ID,
            x,
            vac,
            (s, s + Days::new(n - 1)),
            "approved",
            None,
        )
        .await;
    }
    let app = app(pool.clone());
    let admin = login(&app, "admin@zz.test").await;
    let nums = |s: &crate::leaves::LeaveSummary| {
        (
            s.base_days,
            s.carried_days,
            s.total_days,
            s.used_days,
            s.remaining_days,
        )
    };
    let mut base = Vec::new();
    for q in p - 3..=p + 2 {
        base.push(format!("{:?}", summary(&pool, DEMO_ORG_ID, x, q).await));
    }
    // The law (All): p-3 (20,0,20,20,0); p-2 (20,0,20,5,15); p-1 (20,15,35,2,33); p (20,33,53,0,53); p+1 (20,53,73); p+2 (20,73,93).
    let expect_all = [
        (20, 0, 20, 20, 0),
        (20, 0, 20, 5, 15),
        (20, 15, 35, 2, 33),
        (20, 33, 53, 0, 53),
        (20, 53, 73, 0, 73),
        (20, 73, 93, 0, 93),
    ];
    for (k, q) in (p - 3..=p + 2).enumerate() {
        assert_eq!(
            nums(&summary(&pool, DEMO_ORG_ID, x, q).await),
            expect_all[k],
            "All, period {q}"
        );
    }
    let http_p = |app: axum::Router, s: String| async move {
        post(
            &app,
            crate::vacaciones::data::LeaveBalancesInPeriod::PATH,
            &form_body(&[("employee_id", &x.to_string()), ("period", &p.to_string())]),
            Some(&s),
        )
        .await
        .2
    };
    let http_before = http_p(app.clone(), admin.clone()).await;

    // All -> Third.
    assert_eq!(
        save_balance(&app, &admin, "third", "proportional").await.0,
        StatusCode::OK
    );
    assert_eq!(
        rows(&pool, DEMO_ORG_ID).await,
        vec![format!("{}|third|proportional", p + 1)]
    );
    for (k, q) in (p - 3..=p).enumerate() {
        assert_eq!(
            format!("{:?}", summary(&pool, DEMO_ORG_ID, x, q).await),
            base[k],
            "unchanged {q}"
        );
    }
    // Period p's own payload is unchanged; only its projection of p + 1
    // (S7 of `licencias-referencia`, "Saldo proyectado") follows the rule
    // that takes effect there.
    let own_period = |body: String| {
        let mut value: leptos::serde_json::Value = leptos::serde_json::from_str(&body).unwrap();
        value.as_object_mut().unwrap().remove("projected");
        value
    };
    assert_eq!(
        own_period(http_p(app.clone(), admin.clone()).await),
        own_period(http_before),
        "HTTP period p identical"
    );
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p + 1).await),
        (20, 6, 26, 0, 26)
    );
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p + 2).await),
        (20, 6, 26, 0, 26)
    );
    let (_, _, page_json) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert!(
        page_json.contains(r#""balance_now":{"carry_over":"all","first_year":"proportional"}"#),
        "{page_json}"
    );
    assert!(
        page_json.contains(r#""pending":{"carry_over":"third","first_year":"proportional"}"#),
        "{page_json}"
    );

    // Saving again before p+1 replaces the pending row: All -> None.
    assert_eq!(
        save_balance(&app, &admin, "none", "proportional").await.0,
        StatusCode::OK
    );
    assert_eq!(
        rows(&pool, DEMO_ORG_ID).await,
        vec![format!("{}|none|proportional", p + 1)]
    );
    for (k, q) in (p - 3..=p).enumerate() {
        assert_eq!(
            format!("{:?}", summary(&pool, DEMO_ORG_ID, x, q).await),
            base[k],
            "unchanged {q}"
        );
    }
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p + 1).await),
        (20, 0, 20, 0, 20)
    );
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p + 2).await),
        (20, 0, 20, 0, 20)
    );
    // Same value again: nothing.
    let log_before = log(&pool, DEMO_ORG_ID).await;
    assert_eq!(
        save_balance(&app, &admin, "none", "proportional").await.0,
        StatusCode::OK
    );
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        log_before,
        "no-op save logs nothing"
    );

    // Saving today's value cancels the pending change.
    assert_eq!(
        save_balance(&app, &admin, "all", "proportional").await.0,
        StatusCode::OK
    );
    assert_eq!(rows(&pool, DEMO_ORG_ID).await, Vec::<String>::new());
    let (_, _, page_json) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert!(page_json.contains(r#""pending":null"#), "{page_json}");
    for (k, q) in (p - 3..=p + 2).enumerate() {
        assert_eq!(
            format!("{:?}", summary(&pool, DEMO_ORG_ID, x, q).await),
            base[k],
            "back to law {q}"
        );
    }
    let admin_id = user_id(&pool, "admin@zz.test").await;
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        vec![
            format!("{admin_id}|carry_over|{}|all|third", p + 1),
            format!("{admin_id}|carry_over|{}|third|none", p + 1),
            format!("{admin_id}|carry_over|{}|none|all", p + 1),
        ]
    );

    // Third -> All: Third rules p (as if saved during p-1), All saved now for p+1.
    sqlx::query("INSERT INTO leave_balance_policies VALUES ($1, $2, 'third', 'proportional')")
        .bind(DEMO_ORG_ID)
        .bind(p)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p - 1).await),
        (20, 15, 35, 2, 33)
    );
    // p under Third: min(20/3 = 6, 20 - 2) = 6.
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p).await),
        (20, 6, 26, 0, 26)
    );
    let before_p: Vec<String> = {
        let mut v = Vec::new();
        for q in p - 3..=p {
            v.push(format!("{:?}", summary(&pool, DEMO_ORG_ID, x, q).await));
        }
        v
    };
    let (_, _, page_json) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert!(
        page_json.contains(r#""balance_now":{"carry_over":"third""#),
        "{page_json}"
    );
    assert_eq!(
        save_balance(&app, &admin, "all", "proportional").await.0,
        StatusCode::OK
    );
    assert_eq!(
        rows(&pool, DEMO_ORG_ID).await,
        vec![
            format!("{p}|third|proportional"),
            format!("{}|all|proportional", p + 1)
        ]
    );
    for (k, q) in (p - 3..=p).enumerate() {
        assert_eq!(
            format!("{:?}", summary(&pool, DEMO_ORG_ID, x, q).await),
            before_p[k],
            "unchanged {q}"
        );
    }
    // p+1 under All: what p left (6 from p-1 + 20 of p) = 26; the 27 lost under Third do not come back.
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p + 1).await),
        (20, 26, 46, 0, 46)
    );
    assert_eq!(
        nums(&summary(&pool, DEMO_ORG_ID, x, p + 2).await),
        (20, 46, 66, 0, 66)
    );
    // Cancelling it (today's value = Third) removes only the pending row.
    assert_eq!(
        save_balance(&app, &admin, "third", "proportional").await.0,
        StatusCode::OK
    );
    assert_eq!(
        rows(&pool, DEMO_ORG_ID).await,
        vec![format!("{p}|third|proportional")]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn zz_s2_first_year_and_tenants(pool: sqlx::PgPool) {
    let p = period();
    company_since(&pool, DEMO_ORG_ID, d(p - 3, 11, 1)).await;
    user_with_legajo(&pool, "admin@zz.test", "Ada", Role::Admin).await;
    let y = user_with_legajo(&pool, "y@zz.test", "Yago", Role::Employee).await;
    let z = user_with_legajo(&pool, "z@zz.test", "Zoe", Role::Employee).await;
    set_emp(&pool, y, d(p + 1, 8, 3), None).await;
    set_emp(&pool, z, d(p, 8, 3), None).await;
    let prop_y = weekdays(d(p + 1, 8, 3), d(p + 1, 12, 31)) / 20;
    let prop_z = weekdays(d(p, 8, 3), d(p, 12, 31)) / 20;
    assert!(
        weekdays(d(p + 1, 8, 3), d(p + 1, 12, 31)) * 2 < weekdays(d(p + 1, 1, 1), d(p + 1, 12, 31))
    );
    let tenant_b = tenant_b_admin(&pool, "adminb@zz.test").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@zz.test").await;
    let admin_b = login(&app, "adminb@zz.test").await;
    let before_y: Vec<_> = {
        let mut v = Vec::new();
        for q in p - 1..=p + 2 {
            v.push(summary(&pool, DEMO_ORG_ID, y, q).await);
        }
        v
    };
    assert_eq!(summary(&pool, DEMO_ORG_ID, y, p).await.base_days, 0);
    assert_eq!(
        summary(&pool, DEMO_ORG_ID, y, p + 1).await.base_days,
        prop_y
    );
    assert_eq!(summary(&pool, DEMO_ORG_ID, z, p).await.base_days, prop_z);
    // Tenant B saves None + Full: DEMO unchanged.
    let demo_snap = snapshot(&pool, DEMO_ORG_ID).await;
    assert_eq!(
        save_balance(&app, &admin_b, "none", "full").await.0,
        StatusCode::OK
    );
    assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, demo_snap);
    assert_eq!(
        rows(&pool, tenant_b).await,
        vec![format!("{}|none|full", p + 1)]
    );
    for (k, q) in (p - 1..=p + 2).enumerate() {
        assert_eq!(
            summary(&pool, DEMO_ORG_ID, y, q).await,
            before_y[k],
            "B's change leaks into DEMO {q}"
        );
    }
    // DEMO saves Full: from p+1.
    assert_eq!(
        save_balance(&app, &admin, "all", "full").await.0,
        StatusCode::OK
    );
    assert_eq!(summary(&pool, DEMO_ORG_ID, y, p + 1).await.base_days, 14);
    assert_eq!(summary(&pool, DEMO_ORG_ID, y, p).await.base_days, 0);
    assert_eq!(
        summary(&pool, DEMO_ORG_ID, z, p).await.base_days,
        prop_z,
        "p keeps proportional"
    );
    assert_eq!(summary(&pool, DEMO_ORG_ID, z, p + 1).await.base_days, 14);
    assert_eq!(
        rows(&pool, tenant_b).await,
        vec![format!("{}|none|full", p + 1)]
    );
    let (_, _, b_json) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin_b)).await;
    assert!(
        b_json.contains(r#""pending":{"carry_over":"none","first_year":"full"}"#),
        "{b_json}"
    );
    assert!(
        !b_json.contains("admin@zz.test")
            && !b_json.contains("Ada Prueba")
            && b_json.matches("\"who\"").count() == 2,
        "B sees DEMO history: {b_json}"
    );
    println!("ZZ prop_y={prop_y} prop_z={prop_z}");
}

// ---------------------------------------------------------------- S3

/// One rule's probe: (rule, extra settings, start, end, text).
type Case = (
    &'static str,
    Vec<(&'static str, String)>,
    NaiveDate,
    NaiveDate,
    String,
);

#[sqlx::test(migrations = "./migrations")]
async fn zz_s3_request_rules(pool: sqlx::PgPool) {
    let p = period();
    let _ = p;
    user_with_legajo(&pool, "admin@zz.test", "Ada", Role::Admin).await;
    let leader = user_with_legajo(&pool, "lider@zz.test", "Lidia", Role::Leader).await;
    let r = user_with_legajo(&pool, "r@zz.test", "Rita", Role::Employee).await;
    sqlx::query("UPDATE employees SET manager_id = $2, hire_date = $3 WHERE id = $1")
        .bind(r)
        .bind(leader)
        .bind(d(today().year() - 8, 1, 10))
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let admin = login(&app, "admin@zz.test").await;
    let lead = login(&app, "lider@zz.test").await;
    let own = login(&app, "r@zz.test").await;
    let t = today();
    let tue = next_wd(t + Days::new(60), Weekday::Tue);
    let mon = next_wd(t + Days::new(60), Weekday::Mon);
    let md = |x: NaiveDate| (x.day().to_string(), x.month().to_string());
    let (wf_d, wf_m) = md(tue + Days::new(1));
    let (wt_d, wt_m) = md(tue + Days::new(200));
    let months = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    let mdt = |x: NaiveDate| format!("{} de {}", x.day(), months[x.month0() as usize]);
    let not_monday = "No empieza un lunes. La ley pide que las vacaciones empiecen un lunes o el día hábil siguiente.".to_string();
    let stretch_6 =
        "Es un tramo de 6 días. Los tramos de menos de 7 días necesitan acuerdo.".to_string();
    let window_txt = format!(
        "Cae fuera del período habitual de vacaciones ({} al {}).",
        mdt(tue + Days::new(1)),
        mdt(tue + Days::new(200))
    );
    let notice_10 = "Se pide con 10 días de anticipación (lo habitual son 30).".to_string();
    let start_n = t + Days::new(10);
    let cases: Vec<Case> = vec![
        (
            "monday",
            vec![],
            tue,
            tue + Days::new(13),
            not_monday.clone(),
        ),
        (
            "min_stretch",
            vec![],
            mon,
            mon + Days::new(5),
            stretch_6.clone(),
        ),
        (
            "window",
            vec![
                ("window_from_day", wf_d.clone()),
                ("window_from_month", wf_m.clone()),
                ("window_to_day", wt_d.clone()),
                ("window_to_month", wt_m.clone()),
            ],
            tue,
            tue + Days::new(13),
            window_txt.clone(),
        ),
        (
            "notice",
            vec![],
            start_n,
            start_n + Days::new(13),
            notice_10.clone(),
        ),
    ];
    let paths: [(&str, &str, Option<Uuid>, &str); 3] = [
        (
            "own",
            own.as_str(),
            None,
            crate::leaves::CreateLeaveRequest::PATH,
        ),
        (
            "leader",
            lead.as_str(),
            Some(r),
            crate::vacaciones::team::CreateLeaveRequestFor::PATH,
        ),
        (
            "admin",
            admin.as_str(),
            Some(r),
            crate::vacaciones::team::CreateLeaveRequestFor::PATH,
        ),
    ];
    let mut report = Vec::new();
    for (rule, extra, start, end, text) in &cases {
        for level in ["off", "warn", "block"] {
            let mut v: Vec<(&str, &str)> = extra.iter().map(|(k, x)| (*k, x.as_str())).collect();
            v.push((*rule, level));
            let (st, body) = save_rules(&app, &admin, &v).await;
            assert_eq!(st, StatusCode::OK, "{body}");
            for (who, session, behalf, path) in paths {
                let before = request_count(&pool).await;
                let (st, _, body) = post(
                    &app,
                    path,
                    &req_body("vacaciones", *start, *end, behalf),
                    Some(session),
                )
                .await;
                if level == "block" {
                    assert_eq!(
                        st,
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "{rule} {who}: {body}"
                    );
                    let expected = format!("No se puede pedir: {text}");
                    assert!(
                        body.contains(&expected),
                        "{rule} {who}: {body} / {expected}"
                    );
                    assert_eq!(request_count(&pool).await, before, "nothing written");
                    report.push(format!("{rule} {level} {who}: {st} {body}"));
                } else {
                    assert_eq!(st, StatusCode::OK, "{rule} {level} {who}: {body}");
                    assert_eq!(request_count(&pool).await, before + 1);
                }
                sqlx::query("DELETE FROM leave_requests")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        }
    }
    // Every rule blocking: one request breaks all four, named in order.
    let all_block = |extra: &[(&'static str, String)]| {
        let mut v: Vec<(&'static str, String)> = vec![
            ("monday", "block".into()),
            ("min_stretch", "block".into()),
            ("window", "block".into()),
            ("notice", "block".into()),
        ];
        v.extend(extra.iter().cloned());
        v
    };
    let tue_n = next_wd(t + Days::new(3), Weekday::Tue);
    let (wf_d2, wf_m2) = md(tue_n + Days::new(30));
    let (wt_d2, wt_m2) = md(tue_n + Days::new(200));
    let v = all_block(&[
        ("window_from_day", wf_d2),
        ("window_from_month", wf_m2),
        ("window_to_day", wt_d2),
        ("window_to_month", wt_m2),
    ]);
    let vv: Vec<(&str, &str)> = v.iter().map(|(k, x)| (*k, x.as_str())).collect();
    assert_eq!(save_rules(&app, &admin, &vv).await.0, StatusCode::OK);
    let n = (tue_n - t).num_days();
    let all_text = format!(
        "No se puede pedir: {not_monday} Es un tramo de 3 días. Los tramos de menos de 7 días necesitan acuerdo. Cae fuera del período habitual de vacaciones ({} al {}). Se pide con {n} días de anticipación (lo habitual son 30).",
        mdt(tue_n + Days::new(30)),
        mdt(tue_n + Days::new(200))
    );
    for (who, session, behalf, path) in paths {
        let before = request_count(&pool).await;
        let (st, _, body) = post(
            &app,
            path,
            &req_body("vacaciones", tue_n, tue_n + Days::new(2), behalf),
            Some(session),
        )
        .await;
        assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body.contains(&all_text), "{who}: {body}\n{all_text}");
        assert_eq!(request_count(&pool).await, before);
        report.push(format!("all4 {who}: {body}"));
        // Non-deducting type: never blocked. Each path on its own week, as
        // the person's requests never share a day (S1 of
        // `vacaciones-cierre`).
        let week = Days::new(7 * (1 + paths.iter().position(|p| p.0 == who).unwrap() as u64));
        let (st, _, body) = post(
            &app,
            path,
            &req_body(
                "enfermedad",
                tue_n + week,
                tue_n + week + Days::new(2),
                behalf,
            ),
            Some(session),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "permiso {who}: {body}");
    }
    // The approver still sees them and can approve an already pending one.
    let vac = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let pending = insert_request(
        &pool,
        DEMO_ORG_ID,
        r,
        vac,
        (tue_n, tue_n + Days::new(2)),
        "pending",
        None,
    )
    .await;
    let (st, _, body) = post(
        &app,
        crate::vacaciones::detail::LeaveRequestDetail::PATH,
        &form_body(&[("id", &pending.to_string())]),
        Some(&lead),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    for w in [
        "\"NotMonday\"",
        "\"ShortStretch\"",
        "\"OutsideWindow\"",
        "\"ShortNotice\"",
    ] {
        assert!(body.contains(w), "detail lacks {w}: {body}");
    }
    report.push(format!("detail: {body}"));
    let (st, _, body) = post(
        &app,
        crate::leaves::DecideLeave::PATH,
        &form_body(&[("id", &pending.to_string()), ("approve", "true")]),
        Some(&lead),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "approve pending under block: {body}");
    let status: String = sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(pending)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "approved");
    sqlx::query("DELETE FROM leave_requests")
        .execute(&pool)
        .await
        .unwrap();

    // Boundaries, every rule blocking alone.
    // Stretch exactly N.
    for (min, len, ok) in [
        (7, 7, true),
        (7, 6, false),
        (1, 1, true),
        (35, 35, true),
        (35, 34, false),
    ] {
        let ms = min.to_string();
        assert_eq!(
            save_rules(
                &app,
                &admin,
                &[("min_stretch", "block"), ("min_stretch_days", &ms)]
            )
            .await
            .0,
            StatusCode::OK
        );
        let (st, _, body) = post(
            &app,
            crate::leaves::CreateLeaveRequest::PATH,
            &req_body("vacaciones", mon, mon + Days::new(len - 1), None),
            Some(&own),
        )
        .await;
        assert_eq!(
            st == StatusCode::OK,
            ok,
            "stretch min {min} len {len}: {body}"
        );
        sqlx::query("DELETE FROM leave_requests")
            .execute(&pool)
            .await
            .unwrap();
    }
    // Notice exactly N days.
    for (nd, ahead, ok) in [
        (30u64, 30u64, true),
        (30, 29, false),
        (0, 0, true),
        (365, 365, true),
        (365, 364, false),
    ] {
        let ns = nd.to_string();
        assert_eq!(
            save_rules(&app, &admin, &[("notice", "block"), ("notice_days", &ns)])
                .await
                .0,
            StatusCode::OK
        );
        let s = t + Days::new(ahead);
        let (st, _, body) = post(
            &app,
            crate::leaves::CreateLeaveRequest::PATH,
            &req_body("vacaciones", s, s + Days::new(6), None),
            Some(&own),
        )
        .await;
        assert_eq!(
            st == StatusCode::OK,
            ok,
            "notice {nd} ahead {ahead}: {body}"
        );
        if !ok {
            assert!(body.contains(&format!("No se puede pedir: Se pide con {ahead} días de anticipación (lo habitual son {nd}).")), "{body}");
        }
        sqlx::query("DELETE FROM leave_requests")
            .execute(&pool)
            .await
            .unwrap();
    }
    // Window first and last day.
    let f = t + Days::new(60);
    let l = t + Days::new(120);
    let (fd, fm) = md(f);
    let (ld, lm) = md(l);
    assert_eq!(
        save_rules(
            &app,
            &admin,
            &[
                ("window", "block"),
                ("window_from_day", &fd),
                ("window_from_month", &fm),
                ("window_to_day", &ld),
                ("window_to_month", &lm)
            ]
        )
        .await
        .0,
        StatusCode::OK
    );
    for (s, e, ok) in [
        (f, f + Days::new(6), true),
        (l - Days::new(6), l, true),
        (f, l, true),
        (f - Days::new(1), f + Days::new(5), false),
        (l - Days::new(5), l + Days::new(1), false),
    ] {
        let (st, _, body) = post(
            &app,
            crate::leaves::CreateLeaveRequest::PATH,
            &req_body("vacaciones", s, e, None),
            Some(&own),
        )
        .await;
        assert_eq!(st == StatusCode::OK, ok, "window {s}..{e}: {body}");
        sqlx::query("DELETE FROM leave_requests")
            .execute(&pool)
            .await
            .unwrap();
    }
    // Monday start accepted under block.
    assert_eq!(
        save_rules(&app, &admin, &[("monday", "block")]).await.0,
        StatusCode::OK
    );
    let (st, _, body) = post(
        &app,
        crate::leaves::CreateLeaveRequest::PATH,
        &req_body("vacaciones", mon, mon + Days::new(13), None),
        Some(&own),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    for line in report {
        println!("ZZ {line}");
    }
}

// ---------------------------------------------------------------- authorization + validation
#[sqlx::test(migrations = "./migrations")]
async fn zz_auth_and_validation(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@zz.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "lider@zz.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@zz.test", "Rita", Role::Employee).await;
    let tenant_b = tenant_b_admin(&pool, "adminb@zz.test").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@zz.test").await;
    let leader = login(&app, "lider@zz.test").await;
    let colab = login(&app, "colab@zz.test").await;
    let admin_b = login(&app, "adminb@zz.test").await;
    // DEMO admin sets something first, so another tenant's view could leak it.
    assert_eq!(
        save_rules(&app, &admin, &[("monday", "block"), ("notice_days", "45")])
            .await
            .0,
        StatusCode::OK
    );
    let demo = snapshot(&pool, DEMO_ORG_ID).await;
    let calls: Vec<(&str, String)> = vec![
        (AdminLeavePolicy::PATH, String::new()),
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", "none"), ("first_year", "full")]),
        ),
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", "all"), ("first_year", "proportional")]),
        ),
        (
            SaveRequestRules::PATH,
            rules_body(&[("min_stretch", "block")]),
        ),
        (
            SaveTimeZone::PATH,
            form_body(&[("time_zone", "Europe/Madrid")]),
        ),
    ];
    for (session, expected) in [
        (None, SIGNED_OUT),
        (Some(leader.as_str()), DENIED),
        (Some(colab.as_str()), DENIED),
    ] {
        for (path, body) in &calls {
            let (st, _, text) = post(&app, path, body, session).await;
            assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
            assert!(text.contains(expected), "{path} {session:?}: {text}");
            assert!(
                !text.contains("block") && !text.contains("45"),
                "leak {path}: {text}"
            );
        }
    }
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        demo,
        "non-admins changed nothing"
    );
    // Another tenant's admin: reads and writes only its own tenant.
    let (st, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin_b)).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        text.contains(r#""monday":"warn""#)
            && text.contains(r#""notice_days":"30""#)
            && text.contains(r#""history":[]"#),
        "{text}"
    );
    for (path, body) in &calls[1..] {
        let (st, _, text) = post(&app, path, body, Some(&admin_b)).await;
        assert_eq!(st, StatusCode::OK, "{path}: {text}");
    }
    assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, demo, "B changed DEMO");
    let b = snapshot(&pool, tenant_b).await;
    println!("ZZ tenant B snapshot: {b:?}");
    let (_, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert!(
        text.contains(r#""time_zone":"America/Argentina/Buenos_Aires""#),
        "DEMO sees B zone"
    );
    assert!(
        !text.contains("adminb@zz.test"),
        "DEMO sees B's history: {text}"
    );

    // Validation, as DEMO admin: refused with the message, nothing written.
    let option = "Elegí una de las opciones de la lista.";
    let stretch = "El tramo mínimo tiene que ser un número de 1 a 35 días.";
    let notice = "La anticipación tiene que ser un número de 0 a 365 días.";
    let window = "Revisá las fechas de la ventana: ese día no existe.";
    let zone = "Elegí una zona horaria de la lista.";
    let mut bad: Vec<(&str, String, &str)> = vec![
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", "half"), ("first_year", "full")]),
            option,
        ),
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", "ALL"), ("first_year", "full")]),
            option,
        ),
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", "all"), ("first_year", "some")]),
            option,
        ),
        (
            SaveBalancePolicy::PATH,
            form_body(&[("carry_over", ""), ("first_year", "")]),
            option,
        ),
    ];
    for (k, x, msg) in [
        ("monday", "maybe", option),
        ("notice", "Block", option),
        ("window", "", option),
        ("min_stretch_days", "0", stretch),
        ("min_stretch_days", "36", stretch),
        ("min_stretch_days", "7.5", stretch),
        ("min_stretch_days", "", stretch),
        ("notice_days", "-1", notice),
        ("notice_days", "366", notice),
        ("window_from_month", "13", window),
        ("window_from_month", "0", window),
        ("window_to_day", "0", window),
        ("window_to_day", "32", window),
    ] {
        bad.push((SaveRequestRules::PATH, rules_body(&[(k, x)]), msg));
    }
    bad.push((
        SaveRequestRules::PATH,
        rules_body(&[("window_to_day", "31"), ("window_to_month", "4")]),
        window,
    ));
    bad.push((
        SaveRequestRules::PATH,
        rules_body(&[("window_from_day", "30"), ("window_from_month", "2")]),
        window,
    ));
    for z in [
        "Mars/Olympus",
        "UTC",
        "Etc/GMT+3",
        "",
        "posix/America/Bogota",
        "EST",
        "America/Nowhere",
    ] {
        bad.push((SaveTimeZone::PATH, form_body(&[("time_zone", z)]), zone));
    }
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    for (path, body, msg) in &bad {
        let (st, _, text) = post(&app, path, body, Some(&admin)).await;
        assert_eq!(
            st,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{path} {body}: {text}"
        );
        assert!(text.contains(msg), "{path} {body}: {text}");
        println!("ZZ refused {body}: {text}");
    }
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "rejected saves wrote"
    );
    // Accepted bounds.
    for (k, x) in [
        ("min_stretch_days", "1"),
        ("min_stretch_days", "35"),
        ("notice_days", "0"),
        ("notice_days", "365"),
        ("window_to_day", "29"),
    ] {
        let mut v = vec![(k, x)];
        if k == "window_to_day" {
            v.push(("window_to_month", "2"));
        }
        let (st, text) = save_rules(&app, &admin, &v).await;
        assert_eq!(st, StatusCode::OK, "{k}={x}: {text}");
    }
}

// ---------------------------------------------------------------- S5 history + page
#[sqlx::test(migrations = "./migrations")]
async fn zz_history_and_page(pool: sqlx::PgPool) {
    let p = period();
    user_with_legajo(&pool, "admin@zz.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "lider@zz.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@zz.test", "Rita", Role::Employee).await;
    let tenant_b = tenant_b_admin(&pool, "adminb@zz.test").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@zz.test").await;
    let admin_b = login(&app, "adminb@zz.test").await;
    let aid = user_id(&pool, "admin@zz.test").await;

    let (st, html) = page(&app, "/admin/vacaciones?tab=politicas", &admin).await;
    assert_eq!(st, StatusCode::OK);
    for m in [
        r#"data-politicas="saldo""#,
        r#"data-politicas="reglas""#,
        r#"data-politicas="zona""#,
        r#"data-politicas="historial-cambios""#,
    ] {
        assert!(html.contains(m), "{m}");
    }
    assert_eq!(html.matches("Hoy rige: ").count(), 2, "Hoy rige lines");
    assert!(
        html.contains("Hoy rige: Todos los días sin usar (valor de la ley)."),
        "carry in force"
    );
    assert!(html.contains("Hoy rige: Proporcional, como dice la ley (valor de la ley)."));
    assert!(!html.contains(r#"data-politicas="pendiente""#));
    assert!(html.contains("Todavía no hay cambios: rige lo que dice la ley."));

    // Rules: two values change.
    assert_eq!(
        save_rules(
            &app,
            &admin,
            &[
                ("monday", "block"),
                ("min_stretch", "warn"),
                ("window", "warn"),
                ("notice", "warn"),
                ("window_from_day", "1"),
                ("window_from_month", "10"),
                ("window_to_day", "30"),
                ("window_to_month", "4"),
                ("notice_days", "15")
            ]
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        vec![
            format!("{aid}|monday|-|warn|block"),
            format!("{aid}|notice_days|-|30|15")
        ]
    );
    // No-op save: nothing.
    assert_eq!(
        save_rules(
            &app,
            &admin,
            &[
                ("monday", "block"),
                ("min_stretch", "warn"),
                ("window", "warn"),
                ("notice", "warn"),
                ("window_from_day", "1"),
                ("window_from_month", "10"),
                ("window_to_day", "30"),
                ("window_to_month", "4"),
                ("notice_days", "15")
            ]
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(log(&pool, DEMO_ORG_ID).await.len(), 2);
    let (st, _, _) = post(
        &app,
        SaveTimeZone::PATH,
        &form_body(&[("time_zone", "America/Argentina/Buenos_Aires")]),
        Some(&admin),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await.len(),
        2,
        "same zone logs nothing"
    );
    assert_eq!(
        save_balance(&app, &admin, "none", "proportional").await.0,
        StatusCode::OK
    );
    let (st, _, _) = post(
        &app,
        SaveTimeZone::PATH,
        &form_body(&[("time_zone", "America/Bogota")]),
        Some(&admin),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let l = log(&pool, DEMO_ORG_ID).await;
    assert_eq!(l[2], format!("{aid}|carry_over|{}|all|none", p + 1));
    assert_eq!(
        l[3],
        format!("{aid}|time_zone|-|America/Argentina/Buenos_Aires|America/Bogota")
    );
    assert_eq!(l.len(), 4);

    let (_, html) = page(&app, "/admin/vacaciones?tab=politicas", &admin).await;
    assert!(
        html.contains(&format!("Desde el período {}: ", p + 1)),
        "pending line"
    );
    assert!(html.contains("Ninguno."));
    assert!(html.contains(r#"data-politicas="pendiente""#));
    assert!(html.contains("cancelar-pendiente"));
    assert_eq!(html.matches("data-cambio=").count(), 4, "history rows");
    for t in [
        "Ada Prueba",
        "Empezar un lunes",
        "Avisa → Impide pedir",
        "Anticipación mínima (días)",
        "30 días → 15 días",
        &format!("Arrastre de días (desde el período {})", p + 1),
        "Todos los días sin usar → Ninguno",
        "Zona horaria",
        "America/Argentina/Buenos_Aires → America/Bogota",
    ] {
        assert!(html.contains(t), "page lacks {t}");
    }
    // Another tenant: no history, no DEMO data.
    let (_, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin_b)).await;
    assert!(text.contains(r#""history":[]"#), "{text}");
    let (_, html_b) = page(&app, "/admin/vacaciones?tab=politicas", &admin_b).await;
    assert!(
        !html_b.contains("Ada Prueba") && !html_b.contains("data-cambio="),
        "B sees DEMO history"
    );
    let _ = tenant_b;
    // Non-admins: denial, no data.
    for who in ["lider@zz.test", "colab@zz.test"] {
        let s = login(&app, who).await;
        let (st, html) = page(&app, "/admin/vacaciones?tab=politicas", &s).await;
        assert_eq!(st, StatusCode::OK);
        assert!(html.contains(DENIED), "{who} denial");
        for leak in [
            "Hoy rige",
            "data-politicas=\"saldo\"",
            "data-cambio",
            "America/Bogota",
            "Impide pedir",
        ] {
            assert!(!html.contains(leak), "{who} sees {leak}");
        }
    }
}

// ---------------------------------------------------------------- S4
#[sqlx::test(migrations = "./migrations")]
async fn zz_s4_zone_today(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "admin@zz.test", "Ada", Role::Admin).await;
    let tenant_b = tenant_b_admin(&pool, "adminb@zz.test").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@zz.test").await;
    let at: chrono::DateTime<chrono::Utc> = "2030-01-01T02:00:00Z".parse().unwrap();
    let at2: chrono::DateTime<chrono::Utc> = "2030-10-01T01:00:00Z".parse().unwrap();
    use crate::leaves::clock::{current_period_at, today_at};
    assert_eq!(
        today_at(&pool, DEMO_ORG_ID, at).await.unwrap(),
        d(2029, 12, 31)
    );
    assert_eq!(
        current_period_at(&pool, DEMO_ORG_ID, at2).await.unwrap(),
        2029
    );
    let (st, _, body) = post(
        &app,
        SaveTimeZone::PATH,
        &form_body(&[("time_zone", "Asia/Tokyo")]),
        Some(&admin),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(
        today_at(&pool, DEMO_ORG_ID, at).await.unwrap(),
        d(2030, 1, 1)
    );
    assert_eq!(
        current_period_at(&pool, DEMO_ORG_ID, at2).await.unwrap(),
        2030
    );
    assert_eq!(
        today_at(&pool, tenant_b, at).await.unwrap(),
        d(2029, 12, 31),
        "other tenant unchanged"
    );
    let (_, _, json) = post(&app, AdminLeavePolicy::PATH, "", Some(&admin)).await;
    assert!(json.contains(r#""time_zone":"Asia/Tokyo""#));
    assert!(json.contains(r#""zones":["Asia/Tokyo","#), "own zone first");
    // Zone list holds only region zones.
    assert!(!json.contains("\"UTC\"") && !json.contains("Etc/") && !json.contains("posix/"));
}

// ---------------------------------------------------------------- migration
#[sqlx::test(migrations = false)]
async fn zz_migration_at_0015_then_0016(pool: sqlx::PgPool) {
    let full = sqlx::migrate!("./migrations");
    let mut upto15 = sqlx::migrate!("./migrations");
    upto15.migrations =
        std::borrow::Cow::Owned(full.iter().filter(|m| m.version <= 15).cloned().collect());
    upto15.run(&pool).await.unwrap();
    let exists: bool =
        sqlx::query_scalar("SELECT to_regclass('leave_balance_policies') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!exists);
    sqlx::raw_sql("INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) VALUES ('00000000-0000-0000-0000-0000000000e1', '6e65786f-0000-4000-8000-000000000001', 'Ana', 'R', 'ana@legacy.dev', 'A', '2020-01-01')").execute(&pool).await.unwrap();
    let dump = || async {
        let v: Vec<String> = sqlx::query_scalar("SELECT concat_ws('|', table_name, column_name, data_type) FROM information_schema.columns WHERE table_schema = 'public' ORDER BY 1").fetch_all(&pool).await.unwrap();
        v
    };
    let before = dump().await;
    full.run(&pool).await.unwrap();
    let after = dump().await;
    let added: Vec<&String> = after.iter().filter(|x| !before.contains(x)).collect();
    let removed: Vec<&String> = before.iter().filter(|x| !after.contains(x)).collect();
    // 0048 (T5 of `segmentacion`) drops one: whom a publication is addressed
    // to moves from its área to its audience, which keeps every one of them
    // (`crate::segments::migration_0048_tests`). Nothing else goes.
    assert_eq!(removed, ["posts|department_id|uuid"]);
    assert!(
        added
            .iter()
            .all(|x| x.starts_with("leave_balance_policies|")
                || x.starts_with("leave_request_rules|")
                || x.starts_with("leave_policy_changes|")
                // 0017 (área cap and blocked dates) runs in the full run too.
                || x.as_str() == "departments|max_absent|integer"
                || x.starts_with("leave_blocked_dates|")
                // 0018 (holidays, S8) too.
                || x.starts_with("company_holidays|")
                // 0019 (RR.HH.'s exception, S9) too.
                || x.starts_with("leave_requests|exception_")
                // 0020 (the request's author, S3 of `vacaciones-cierre`) too.
                || x.as_str() == "leave_requests|created_by|uuid"
                // 0022 (rejection reason and annulment, S4 and S5 of
                // `vacaciones-cierre`) too.
                || x.as_str() == "leave_requests|rejection_reason|text"
                || x.starts_with("leave_requests|annul")
                // 0023 (notifications, S7 of `vacaciones-cierre`) too.
                || x.starts_with("notifications|")
                // 0025 (approvers and their substitutes, S8 of
                // `vacaciones-cierre`) too.
                || x.starts_with("leave_approver_rules|")
                || x.starts_with("leave_approver_substitutes|")
                // 0026 (reference catalog, hours and the bank) too.
                || x.as_str() == "leave_types|unit|text"
                || x.as_str() == "leave_requests|hours|integer"
                || x.starts_with("leave_hours_bank_policy|")
                || x.starts_with("employee_hours_bank|")
                || x.starts_with("hours_extra_entries|")
                // 0027 (policy description, S7 of `licencias-referencia`) too.
                || x.as_str() == "leave_types|policy_description|text"
                // 0028 (caps and card order, S4 and S5 of
                // `licencias-referencia`) too.
                || x.as_str() == "leave_types|cap_level|text"
                || x.as_str() == "leave_types|cap_amount|integer"
                || x.as_str() == "leave_types|visible|boolean"
                || x.as_str() == "leave_types|position|integer"
                // 0029 (the sheets' import trail, S9 of `vacaciones-cierre`)
                // too; its UNIQUE on leave_requests adds no column. 0031
                // adds the trail's `hours` (S9 of `licencias-referencia`).
                || x.starts_with("leave_sheet_imports|")
                || x.starts_with("leave_sheet_import_rows|")
                // 0030 (what an approval took from the bank) too.
                || x.as_str() == "leave_requests|bank_minutes_consumed|integer"
                // 0032 (the attendance mark's workplace, S1 of `asistencia`)
                // too; its widened kind CHECK and its index add no column.
                || x.as_str() == "attendance_events|workplace|text"
                // 0033 (the shift template's colour and archive trail, S10)
                // too; its CHECK, UNIQUE and partial index add no column.
                || x.as_str() == "shifts|color|text"
                || x.as_str() == "shifts|archived_at|timestamp with time zone"
                // 0034 (the shift's description and extra ranges, S14) too;
                // its CHECKs and keys add no other column.
                || x.as_str() == "shifts|description|text"
                || x.starts_with("shift_ranges|")
                // 0035 (the shift patterns of S13 and S14) too; its keys,
                // indexes and CHECKs add no column beyond these two tables.
                || x.starts_with("shift_patterns|")
                || x.starts_with("shift_pattern_days|")
                // 0036 (the schedule of a person, T5a) too; its keys,
                // indexes and CHECKs add no column beyond these two tables.
                || x.starts_with("shift_entry_rules|")
                || x.starts_with("shift_pattern_assignments|")
                // 0037 (corrections of punches by authority, T7) too: the
                // punch's voiding and the record; its keys, CHECKs, index
                // and triggers add no other column.
                || x.as_str() == "attendance_events|voided_at|timestamp with time zone"
                || x.starts_with("attendance_corrections|")
                // 0038 (corrections a person asks for, T7) too: the requests,
                // their changes and the record's `request_id` (under the
                // prefix above); its keys, CHECKs, indexes and triggers add
                // no other column.
                || x.starts_with("attendance_requests|")
                || x.starts_with("attendance_request_changes|")
                // 0039 (the user list's states, S1 of
                // `usuarios-roles-ajustes`) too: when the legajo's status
                // changed and the account's first sign-in; its index adds
                // no column.
                || x.as_str() == "employees|status_changed_at|timestamp with time zone"
                || x.as_str() == "users|first_sign_in_at|timestamp with time zone"
                // 0040 (the organization's general settings, S4 and S6 of
                // `usuarios-roles-ajustes`) too: its support e-mail, language
                // and brand colour; its CHECKs add no other column.
                || x.as_str() == "organizations|support_email|text"
                || x.as_str() == "organizations|locale|text"
                || x.as_str() == "organizations|brand_color|text"
                // 0041 (áreas and positions, S5 of `usuarios-roles-ajustes`)
                // too: the área's description, the catalogue of positions
                // and the legajo's position; its keys, index and CHECKs add
                // no other column.
                || x.as_str() == "departments|description|text"
                || x.starts_with("positions|")
                || x.as_str() == "employees|position_id|uuid"
                // 0042 (roles and permissions, S7 of
                // `usuarios-roles-ajustes`) too: each company's grants of
                // the editable roles and the record of their changes; its
                // keys, CHECKs, functions and trigger add no other column.
                // 0043 (the order of two audit records) too: the `seq` of
                // `role_changes` and of `attendance_corrections`, under
                // their prefixes; its unique indexes add no other column.
                || x.starts_with("role_permissions|")
                || x.starts_with("role_changes|")
                // 0044 (access links, T10a of `usuarios-roles-ajustes`)
                // too: the links to choose a password; its keys and CHECKs
                // add no other column.
                || x.starts_with("access_links|")
                // 0046 (sedes, S3 of `segmentacion`) too: the catalogue of
                // sedes and the legajo's sede; its keys, index and CHECKs
                // add no other column.
                || x.starts_with("locations|")
                || x.as_str() == "employees|location_id|uuid"
                // 0047 (the segmentation, T3 of `segmentacion`) too: its
                // axes, their values and each person's; its keys, indexes
                // and CHECKs add no other column.
                || x.starts_with("segment_axes|")
                || x.starts_with("segment_values|")
                || x.starts_with("employee_segments|")
                // 0048 (audiences by segment, T5 of `segmentacion`) too: an
                // audience, its values and the one a publication points at,
                // instead of its área (above); its keys, indexes and CHECKs
                // add no other column.
                || x.starts_with("audiences|")
                || x.starts_with("audience_values|")
                || x.as_str() == "posts|audience_id|uuid"
                // 0049 (moderating the wall, T2 of `muro-interaccion`) too:
                // whether a publication announces a recognition.
                || x.as_str() == "posts|automatic|boolean"
                // 0050 (editing a publication, T3 of the same) too: when it
                // was last edited.
                || x.as_str() == "posts|edited_at|timestamp with time zone"
                // 0051 (editing a comment, T4 of the same) too: when it was
                // last edited.
                || x.as_str() == "post_comments|edited_at|timestamp with time zone"
                // 0052 (pinning a publication, T5 of the same) too: its
                // place among the pinned ones; its sequence and CHECK add no
                // other column.
                || x.as_str() == "posts|pin_seq|bigint"
                // 0053 (the feed in pages, T6 of the same) too: the place
                // of a publication in the feed; its sequence, unique key and
                // index add no other column.
                || x.as_str() == "posts|seq|bigint"
                // 0054 (the six reactions, T7 of the same) too: which of
                // them each one is; its CHECK adds no other column.
                || x.as_str() == "post_reactions|kind|text"
                // 0055 (the replies to a comment, T8 of the same) too: the
                // place of a comment, the one it is a reply to, and the two
                // columns of its key that say the level of each; its
                // sequence, unique keys and index add no other column.
                || x.as_str() == "post_comments|seq|bigint"
                || x.as_str() == "post_comments|parent_id|uuid"
                || x.as_str() == "post_comments|is_reply|boolean"
                || x.as_str() == "post_comments|parent_is_reply|boolean"
                // 0056 (who viewed each publication, T9 of the same) too:
                // its table; the unique key it needs in `posts` adds no
                // other column.
                || x.starts_with("post_views|")
                // 0057 (the polls, T10 of the same) too: whether a
                // publication has one, and its three tables; its keys and
                // CHECKs add no other column.
                || x.as_str() == "posts|has_poll|boolean"
                || x.starts_with("polls|")
                || x.starts_with("poll_options|")
                || x.starts_with("poll_votes|")
                // 0058 (scheduling a publication, T12 of the same) too: when
                // it comes out; its CHECKs and index add no other column.
                || x.as_str() == "posts|publish_at|timestamp with time zone"),
        "{added:?}"
    );
    // 0016 ran (0017 and later follow it in the full run).
    let applied: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE version = 16 AND success")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(applied, 1);
    let t = DEMO_ORG_ID;
    sqlx::query("INSERT INTO leave_request_rules (tenant_id) VALUES ($1)")
        .bind(t)
        .execute(&pool)
        .await
        .unwrap();
    let ok = [
        "UPDATE leave_request_rules SET min_stretch_days = 1 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET min_stretch_days = 35 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET notice_days = 0 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET notice_days = 365 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_from_month = 1, window_from_day = 31, window_to_month = 12, window_to_day = 1 WHERE tenant_id = $1",
        "INSERT INTO leave_balance_policies VALUES ($1, 2030, 'third', 'full')",
    ];
    for q in ok {
        sqlx::query(q)
            .bind(t)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{q}: {e}"));
    }
    let bad = [
        "UPDATE leave_request_rules SET min_stretch_days = 0 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET min_stretch_days = 36 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET notice_days = -1 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET notice_days = 366 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_from_month = 0 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_to_month = 13 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_from_day = 0 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_to_day = 32 WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET monday_level = 'x' WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET min_stretch_level = 'Block' WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET window_level = NULL WHERE tenant_id = $1",
        "UPDATE leave_request_rules SET notice_level = '' WHERE tenant_id = $1",
        "INSERT INTO leave_request_rules (tenant_id) VALUES ($1)",
        "INSERT INTO leave_balance_policies VALUES ($1, 2030, 'all', 'full')",
        "INSERT INTO leave_balance_policies VALUES ($1, 2031, 'half', 'full')",
        "INSERT INTO leave_balance_policies VALUES ($1, 2031, 'all', 'some')",
        "INSERT INTO leave_balance_policies VALUES (gen_random_uuid(), 2031, 'all', 'full')",
        "INSERT INTO leave_policy_changes (tenant_id, field, old_value, new_value) VALUES (gen_random_uuid(), 'x', 'a', 'b')",
    ];
    for q in bad {
        let mut qq = sqlx::query(q);
        if q.contains("$1") {
            qq = qq.bind(t);
        }
        let r = qq.execute(&pool).await;
        assert!(r.is_err(), "accepted: {q}");
    }
}

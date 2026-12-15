//! Independent verifier probes for T2 (S6 área quota, S7 blocked dates)
//! of `odd/tasks/politicas-empresa.md`, through the real router, adopted
//! into the suite: they cover the database path of the quota count, of
//! `blocked_ranges` and of `refuse_blocked`. Dates are anchored on a
//! Monday at least 60 days from today, so nothing depends on the day the
//! suite runs.

use axum::http::StatusCode;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::admin::policies::limits::{
    AREA_UNKNOWN, BLOCKED_UNKNOWN, DATES_ORDER, DATES_REQUIRED, NAME_REQUIRED, NAME_TOO_LONG,
    QUOTA_INVALID,
};
use super::admin::policies::server::{
    AdminLeavePolicy, DeleteBlockedDate, SaveAreaQuotas, SaveBlockedDate,
};
use super::admin::policies::types::OPTION_INVALID;
use super::quota::AreaQuota;
use super::tests::{
    app, form_body, insert_request, login, org_b, page, post, type_id, user_with_legajo, PASSWORD,
};
use crate::auth::Role;
use crate::leaves::warnings::LeaveWarning;
use crate::leaves::{CreateLeaveRequest, DecideLeave};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

fn monday() -> NaiveDate {
    let mut day = crate::leaves::clock_tests::demo_today() + Days::new(60);
    while day.weekday() != Weekday::Mon {
        day = day.succ_opt().unwrap();
    }
    day
}
fn p(day: NaiveDate, n: u64) -> NaiveDate {
    day + Days::new(n)
}
fn dm(day: NaiveDate) -> String {
    format!("{}/{}", day.day(), day.month())
}

async fn dept(pool: &sqlx::PgPool, tenant: Uuid, name: &str, cap: Option<i32>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, max_absent) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .bind(cap)
    .fetch_one(pool)
    .await
    .unwrap()
}
async fn place(pool: &sqlx::PgPool, who: &[Uuid], dept: Uuid) {
    sqlx::query("UPDATE employees SET department_id = $1 WHERE id = ANY($2)")
        .bind(dept)
        .bind(who.to_vec())
        .execute(pool)
        .await
        .unwrap();
}
async fn manage(pool: &sqlx::PgPool, who: &[Uuid], leader: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = ANY($2)")
        .bind(leader)
        .bind(who.to_vec())
        .execute(pool)
        .await
        .unwrap();
}
async fn snapshot(pool: &sqlx::PgPool) -> String {
    sqlx::query_scalar(
        "SELECT concat_ws('#', \
           (SELECT md5(coalesce(string_agg(t::text, ',' ORDER BY t::text), '')) FROM leave_requests t), \
           (SELECT md5(coalesce(string_agg(t::text, ',' ORDER BY t::text), '')) FROM departments t), \
           (SELECT md5(coalesce(string_agg(t::text, ',' ORDER BY t::text), '')) FROM leave_blocked_dates t), \
           (SELECT md5(coalesce(string_agg(t::text, ',' ORDER BY t::text), '')) FROM leave_policy_changes t))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}
fn qbody(start: NaiveDate, end: NaiveDate, person: &str) -> String {
    form_body(&[
        ("start", &start.to_string()),
        ("end", &end.to_string()),
        ("employee_id", person),
    ])
}
fn quota_json(w: &LeaveWarning) -> String {
    match w {
        LeaveWarning::AreaQuota {
            area,
            absent,
            max,
            day,
            more,
        } => format!(
            r#""warning":{{"AreaQuota":{{"area":"{area}","absent":{absent},"max":{max},"day":"{day}","more":{more}}}}}"#
        ),
        _ => unreachable!(),
    }
}
fn aq(absent: i64, max: i64, day: NaiveDate, more: i64) -> LeaveWarning {
    LeaveWarning::AreaQuota {
        area: "Operaciones".into(),
        absent,
        max,
        day,
        more,
    }
}
fn create_body(code: &str, start: NaiveDate, end: NaiveDate) -> String {
    form_body(&[
        ("input[leave_type_code]", code),
        ("input[start_date]", &start.to_string()),
        ("input[end_date]", &end.to_string()),
    ])
}
fn behalf_body(who: Uuid, code: &str, start: NaiveDate, end: NaiveDate) -> String {
    format!(
        "{}&{}",
        form_body(&[("employee_id", &who.to_string())]),
        create_body(code, start, end)
    )
}
fn is_uuid(body: &str) -> bool {
    Uuid::parse_str(body.trim().trim_matches('"')).is_ok()
}

// ------------------------------------------------------------- S6 counting
#[sqlx::test(migrations = "./migrations")]
async fn t2_s6_counting(pool: sqlx::PgPool) {
    let m = monday();
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let bea = user_with_legajo(&pool, "bea@nexo.test", "Bea", Role::Employee).await;
    let cata = user_with_legajo(&pool, "cata@nexo.test", "Cata", Role::Employee).await;
    let dani = user_with_legajo(&pool, "dani@nexo.test", "Dani", Role::Employee).await;
    let eva = user_with_legajo(&pool, "eva@nexo.test", "Eva", Role::Employee).await;
    let fede = user_with_legajo(&pool, "fede@nexo.test", "Fede", Role::Employee).await;
    let gus = user_with_legajo(&pool, "gus@nexo.test", "Gus", Role::Employee).await;
    // Zoe: no área.
    user_with_legajo(&pool, "zoe@nexo.test", "Zoe", Role::Employee).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let ops = dept(&pool, DEMO_ORG_ID, "Operaciones", Some(2)).await;
    let ventas = dept(&pool, DEMO_ORG_ID, "Ventas", None).await;
    place(&pool, &[ana, bea, cata, dani, eva], ops).await;
    place(&pool, &[fede, gus], ventas).await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(eva)
        .execute(&pool)
        .await
        .unwrap();
    let vac = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let per = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let enf = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    // Another tenant: a person in a department row pointing to Ops.
    let (tb, vb, _) = org_b(&pool).await;
    let ghost: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ghost', 'B', 'ghost@b.test', 'x', '2020-01-01') RETURNING id",
    )
    .bind(tb)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ghost_placed = sqlx::query("UPDATE employees SET department_id = $1 WHERE id = $2")
        .bind(ops)
        .bind(ghost)
        .execute(&pool)
        .await
        .is_ok();
    let ins = |who: Uuid, ty: Uuid, a: NaiveDate, b: NaiveDate, st: &'static str| {
        let pool = pool.clone();
        async move { insert_request(&pool, DEMO_ORG_ID, who, ty, (a, b), st, None).await }
    };
    // Bea away (approved) every day m..m+6.
    ins(bea, vac, m, p(m, 5), "approved").await;
    // m+1: Cata pending -> 3.
    ins(cata, vac, p(m, 1), p(m, 1), "pending").await;
    // m+2: Cata cancelled, Dani rejected -> 2.
    ins(cata, vac, p(m, 2), p(m, 2), "cancelled").await;
    ins(dani, vac, p(m, 2), p(m, 2), "rejected").await;
    // m+3: Eva (inactive) pending -> 2.
    ins(eva, vac, p(m, 3), p(m, 3), "pending").await;
    // m+4: Fede (other área) approved, Ghost (other tenant) approved -> 2.
    ins(fede, vac, p(m, 4), p(m, 4), "approved").await;
    insert_request(&pool, tb, ghost, vb, (p(m, 4), p(m, 4)), "approved", None).await;
    // m+5: Bea, and Ana's own approved day -> 2. (A person's pending and
    // approved requests no longer share a day, S1 of `vacaciones-cierre`:
    // Bea's second request and Ana's second one on these days are gone.)
    ins(ana, vac, p(m, 5), p(m, 5), "approved").await;
    // m+6: Bea (enfermedad) and Cata (permiso), non-deducting -> 3.
    ins(bea, enf, p(m, 6), p(m, 6), "approved").await;
    ins(cata, per, p(m, 6), p(m, 6), "pending").await;
    // m+14..m+17: Bea and Cata approved -> 4 days at 3; m+20: Bea, Cata, Dani -> 4.
    ins(bea, vac, p(m, 14), p(m, 17), "approved").await;
    ins(cata, vac, p(m, 14), p(m, 17), "approved").await;
    for who in [bea, cata, dani] {
        ins(who, per, p(m, 20), p(m, 20), "approved").await;
    }
    // Ventas (no cap): Fede and Gus away m+30.
    ins(fede, vac, p(m, 30), p(m, 30), "approved").await;
    ins(gus, vac, p(m, 30), p(m, 30), "approved").await;

    let app = app(pool.clone());
    let s_ana = login(&app, "ana@nexo.test").await;
    let ask = |session: String, a: NaiveDate, b: NaiveDate| {
        let app = app.clone();
        async move {
            let (st, _, body) = post(&app, AreaQuota::PATH, &qbody(a, b, ""), Some(&session)).await;
            assert_eq!(st, StatusCode::OK, "{body}");
            body
        }
    };
    let none = r#""warning":null"#;
    let cases: Vec<(&str, NaiveDate, Option<LeaveWarning>)> = vec![
        ("exactly N", m, None),
        ("N+1 with a pending", p(m, 1), Some(aq(3, 2, p(m, 1), 0))),
        ("cancelled and rejected", p(m, 2), None),
        ("inactive", p(m, 3), None),
        ("other área and tenant", p(m, 4), None),
        ("no double count", p(m, 5), None),
        ("non-deducting count", p(m, 6), Some(aq(3, 2, p(m, 6), 0))),
        ("four away", p(m, 20), Some(aq(4, 2, p(m, 20), 0))),
    ];
    for (what, day, want) in cases {
        let body = ask(s_ana.clone(), day, day).await;
        match want {
            None => assert!(body.contains(none), "{what}: {body}"),
            Some(w) => assert!(body.contains(&quota_json(&w)), "{what}: {body}"),
        }
    }
    let body = ask(s_ana.clone(), m, p(m, 6)).await;
    assert!(body.contains(&quota_json(&aq(3, 2, p(m, 1), 1))), "{body}");
    assert_eq!(
        aq(3, 2, p(m, 1), 1).text(),
        format!(
            "El área Operaciones tendría 3 personas ausentes el {} (y 1 día más); el máximo es 2.",
            dm(p(m, 1))
        )
    );
    let body = ask(s_ana.clone(), p(m, 13), p(m, 18)).await;
    assert!(body.contains(&quota_json(&aq(3, 2, p(m, 14), 3))), "{body}");
    assert_eq!(
        aq(3, 2, p(m, 14), 3).text(),
        format!(
            "El área Operaciones tendría 3 personas ausentes el {} (y 3 días más); el máximo es 2.",
            dm(p(m, 14))
        )
    );
    assert_eq!(
        aq(3, 2, p(m, 1), 0).text(),
        format!(
            "El área Operaciones tendría 3 personas ausentes el {}; el máximo es 2.",
            dm(p(m, 1))
        )
    );
    // Without área / área without cap: nothing.
    let s_zoe = login(&app, "zoe@nexo.test").await;
    assert!(ask(s_zoe, p(m, 1), p(m, 1)).await.contains(none));
    let s_gus = login(&app, "gus@nexo.test").await;
    assert!(ask(s_gus, p(m, 30), p(m, 30)).await.contains(none));
    eprintln!("ghost placed in Ops across tenants: {ghost_placed}");

    // Never blocks: create (own, deducting and not) and approve over the cap.
    let before = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (st, _, id_vac) = post(
        &app,
        CreateLeaveRequest::PATH,
        &create_body("vacaciones", p(m, 14), p(m, 17)),
        Some(&s_ana),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{id_vac}");
    let (st, _, id_per) = post(
        &app,
        CreateLeaveRequest::PATH,
        &create_body("enfermedad", p(m, 20), p(m, 20)),
        Some(&s_ana),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{id_per}");
    let after = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, before + 2);
    let s_admin = login(&app, "admin@nexo.test").await;
    let id_vac = id_vac.trim().trim_matches('"').to_string();
    let id_per = id_per.trim().trim_matches('"').to_string();
    let detail = |id: String| {
        let (app, s) = (app.clone(), s_admin.clone());
        async move {
            let (st, _, b) = post(
                &app,
                super::detail::LeaveRequestDetail::PATH,
                &form_body(&[("id", &id)]),
                Some(&s),
            )
            .await;
            assert_eq!(st, StatusCode::OK, "{b}");
            b
        }
    };
    let d = detail(id_vac.clone()).await;
    assert!(
        d.contains(&quota_json(&aq(3, 2, p(m, 14), 3)).replacen(r#""warning":"#, "", 1)),
        "{d}"
    );
    let d = detail(id_per.clone()).await;
    assert!(
        d.contains(&quota_json(&aq(4, 2, p(m, 20), 0)).replacen(r#""warning":"#, "", 1)),
        "{d}"
    );
    for id in [&id_vac, &id_per] {
        let (st, _, b) = post(
            &app,
            DecideLeave::PATH,
            &form_body(&[("id", id), ("approve", "true")]),
            Some(&s_admin),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "approve over the cap: {b}");
    }
}

// ------------------------------------------------- S6 privacy and scope
#[sqlx::test(migrations = "./migrations")]
async fn t2_s6_quota_endpoint_scope(pool: sqlx::PgPool) {
    let m = monday();
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let bea = user_with_legajo(&pool, "bea@nexo.test", "Beatriz", Role::Employee).await;
    let lidia = user_with_legajo(&pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    let leo = user_with_legajo(&pool, "leo@nexo.test", "Leo", Role::Leader).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let ops = dept(&pool, DEMO_ORG_ID, "Operaciones", Some(1)).await;
    place(&pool, &[ana, bea], ops).await;
    manage(&pool, &[ana], lidia).await;
    manage(&pool, &[bea], leo).await;
    let vac = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(&pool, DEMO_ORG_ID, bea, vac, (m, p(m, 2)), "approved", None).await;
    let (tb, ..) = org_b(&pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query("INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, 'admin@b.test', $2, 'admin')")
        .bind(tb)
        .bind(&hash)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let want = quota_json(&aq(2, 1, m, 2));
    let me = ana.to_string();
    let call = |session: Option<String>, person: String| {
        let app = app.clone();
        async move {
            post(
                &app,
                AreaQuota::PATH,
                &qbody(m, p(m, 4), &person),
                session.as_deref(),
            )
            .await
        }
    };
    let s_ana = login(&app, "ana@nexo.test").await;
    let s_bea = login(&app, "bea@nexo.test").await;
    let s_lidia = login(&app, "lidia@nexo.test").await;
    let s_leo = login(&app, "leo@nexo.test").await;
    let s_admin = login(&app, "admin@nexo.test").await;
    let s_b = login(&app, "admin@b.test").await;
    let leaks = |body: &str| {
        let bea_id = bea.to_string();
        body.contains("Beatriz")
            || body.contains("bea@")
            || body.contains(&bea_id)
            || body.contains("Prueba")
    };
    // Allowed.
    for (who, s, person) in [
        ("self", s_ana.clone(), String::new()),
        ("manager", s_lidia.clone(), me.clone()),
        ("admin", s_admin.clone(), me.clone()),
    ] {
        let (st, _, body) = call(Some(s), person).await;
        assert_eq!(st, StatusCode::OK, "{who}: {body}");
        assert!(body.contains(&want), "{who}: {body}");
        assert!(!leaks(&body), "{who} leaks: {body}");
        let uuids = body.matches('-').count();
        eprintln!("{who}: {body} ({uuids} dashes)");
    }
    // Refused, and the same answer for a real person and a made-up one.
    let fake = Uuid::new_v4().to_string();
    for (who, s) in [
        ("colleague", s_bea.clone()),
        ("other leader", s_leo.clone()),
        ("other tenant admin", s_b.clone()),
    ] {
        let (st, _, real) = call(Some(s.clone()), me.clone()).await;
        let (st2, _, made) = call(Some(s.clone()), fake.clone()).await;
        let (_, _, junk) = call(Some(s), "x".into()).await;
        assert_ne!(st, StatusCode::OK, "{who}: {real}");
        assert_eq!(st, st2);
        assert!(real.contains(DENIED), "{who}: {real}");
        assert_eq!(real, made, "{who}: existence leaks");
        assert_eq!(real, junk, "{who}");
        assert!(
            !real.contains("Operaciones") && !leaks(&real),
            "{who}: {real}"
        );
    }
    let (st, _, body) = call(None, me.clone()).await;
    assert_ne!(st, StatusCode::OK);
    assert!(
        body.contains(SIGNED_OUT) && !body.contains("Operaciones"),
        "{body}"
    );
    let (st, _, body) = call(None, String::new()).await;
    assert_ne!(st, StatusCode::OK);
    assert!(body.contains(SIGNED_OUT), "{body}");
    // An admin without legajo asking for themselves: nothing.
    let (st, _, body) = call(Some(s_b.clone()), String::new()).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert!(body.contains(r#""warning":null"#), "{body}");
    // Malformed dates.
    let (st, _, body) = post(
        &app,
        AreaQuota::PATH,
        &form_body(&[("start", "2030-13-01"), ("end", "x"), ("employee_id", "")]),
        Some(&s_ana),
    )
    .await;
    eprintln!("malformed: {st} {body}");
    let (st, _, body) = post(&app, AreaQuota::PATH, &qbody(p(m, 3), m, ""), Some(&s_ana)).await;
    eprintln!("reversed: {st} {body}");
}

// ----------------------------------------------------------------- S7 rule
async fn block(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    name: &str,
    a: NaiveDate,
    b: NaiveDate,
    level: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .bind(a)
    .bind(b)
    .bind(level)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn t2_s7_blocked_dates(pool: sqlx::PgPool) {
    let m = monday();
    let (f, t) = (p(m, 14), p(m, 20));
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let lidia = user_with_legajo(&pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    manage(&pool, &[ana], lidia).await;
    let cierre = block(&pool, DEMO_ORG_ID, "Cierre anual", f, t, "block").await;
    // Another tenant's block on the days before: must not matter.
    let (tb, ..) = org_b(&pool).await;
    block(&pool, tb, "Ajeno", p(m, 7), p(m, 13), "block").await;
    let app = app(pool.clone());
    let s_ana = login(&app, "ana@nexo.test").await;
    let s_lidia = login(&app, "lidia@nexo.test").await;
    let s_admin = login(&app, "admin@nexo.test").await;
    let text = format!(
        "Cae en fechas bloqueadas: Cierre anual (del {} al {}).",
        dm(f),
        dm(t)
    );
    let refused = format!("No se puede pedir: {text}");
    let own = |code: &'static str, a: NaiveDate, b: NaiveDate| {
        let (app, s) = (app.clone(), s_ana.clone());
        async move {
            post(
                &app,
                CreateLeaveRequest::PATH,
                &create_body(code, a, b),
                Some(&s),
            )
            .await
        }
    };
    let before = snapshot(&pool).await;
    for (what, a, b) in [
        ("ends on first day", p(m, 7), f),
        ("starts on last day", t, p(m, 27)),
        ("inside", p(f, 1), p(f, 2)),
        ("around", p(m, 7), p(m, 27)),
        ("single first day", f, f),
    ] {
        let (st, _, body) = own("vacaciones", a, b).await;
        assert_ne!(st, StatusCode::OK, "{what}");
        assert!(body.contains(&refused), "{what}: {body}");
        eprintln!("refused body ({what}): {body}");
    }
    for (who, s) in [("admin", s_admin.clone()), ("leader", s_lidia.clone())] {
        let (st, _, body) = post(
            &app,
            super::team::CreateLeaveRequestFor::PATH,
            &behalf_body(ana, "vacaciones", f, p(f, 1)),
            Some(&s),
        )
        .await;
        assert_ne!(st, StatusCode::OK, "{who}");
        assert!(body.contains(&refused), "{who}: {body}");
    }
    assert_eq!(snapshot(&pool).await, before, "nothing written");
    // Adjacent outside days, other tenant's block, non-deducting types.
    // The latter are Lidia's and the admin's own: Ana takes the blocked
    // days below, and a person's requests never share a day (S1 of
    // `vacaciones-cierre`).
    for (code, a, b, s) in [
        ("vacaciones", p(m, 7), p(m, 13), &s_ana),
        ("vacaciones", p(t, 1), p(t, 7), &s_ana),
        ("enfermedad", f, t, &s_lidia),
        ("enfermedad", p(f, 2), p(f, 3), &s_admin),
    ] {
        let body = create_body(code, a, b);
        let (st, _, body) = post(&app, CreateLeaveRequest::PATH, &body, Some(s)).await;
        assert_eq!(st, StatusCode::OK, "{code} {a} {b}: {body}");
        assert!(is_uuid(&body), "{body}");
    }
    // Two blocking ranges in one message, by start; a warn one is not named.
    let inv = block(&pool, DEMO_ORG_ID, "Inventario", p(t, 2), p(t, 2), "block").await;
    let aud = block(&pool, DEMO_ORG_ID, "Auditoría", p(t, 3), p(t, 3), "warn").await;
    let before = snapshot(&pool).await;
    let (_, _, body) = own("vacaciones", t, p(t, 4)).await;
    let inv_text = format!(
        "Cae en fechas bloqueadas: Inventario (del {} al {}).",
        dm(p(t, 2)),
        dm(p(t, 2))
    );
    assert!(
        body.contains(&format!("No se puede pedir: {text} {inv_text}")),
        "{body}"
    );
    assert!(!body.contains("Auditoría"), "{body}");
    // Combined with another blocking rule (notice 365 at "impide pedir").
    sqlx::query("INSERT INTO leave_request_rules (tenant_id, notice_level, notice_days) VALUES ($1, 'block', 365)")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let today = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let notice = LeaveWarning::ShortNotice {
        days: (f - today).num_days(),
        usual: 365,
    }
    .text();
    let (st, _, body) = own("vacaciones", f, f).await;
    assert_ne!(st, StatusCode::OK);
    assert!(
        body.contains(&format!("No se puede pedir: {notice} {text}")),
        "{body}"
    );
    assert_eq!(snapshot(&pool).await, before, "nothing written");
    sqlx::query("DELETE FROM leave_request_rules")
        .execute(&pool)
        .await
        .unwrap();
    for id in [inv, aud] {
        sqlx::query("DELETE FROM leave_blocked_dates WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
    // Warn level: only warns; the approver sees it; then set to block, the
    // pending request is still approvable.
    sqlx::query("UPDATE leave_blocked_dates SET level = 'warn' WHERE id = $1")
        .bind(cierre)
        .execute(&pool)
        .await
        .unwrap();
    let (st, _, id) = own("vacaciones", f, t).await;
    assert_eq!(st, StatusCode::OK, "{id}");
    let id = id.trim().trim_matches('"').to_string();
    let detail = || {
        let (app, s, id) = (app.clone(), s_admin.clone(), id.clone());
        async move {
            post(
                &app,
                super::detail::LeaveRequestDetail::PATH,
                &form_body(&[("id", &id)]),
                Some(&s),
            )
            .await
            .2
        }
    };
    let warn_json = format!(
        r#"{{"BlockedDates":{{"name":"Cierre anual","start":"{f}","end":"{t}","blocks":false}}}}"#
    );
    let d = detail().await;
    assert!(d.contains(&warn_json), "{d}");
    sqlx::query("UPDATE leave_blocked_dates SET level = 'block' WHERE id = $1")
        .bind(cierre)
        .execute(&pool)
        .await
        .unwrap();
    let d = detail().await;
    assert!(d.contains(&warn_json.replace("false", "true")), "{d}");
    let (st, _, b) = post(
        &app,
        DecideLeave::PATH,
        &form_body(&[("id", &id), ("approve", "true")]),
        Some(&s_lidia),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "approve under a blocking period: {b}");
    let status: String =
        sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1::uuid")
            .bind(&id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "approved");
}

// ------------------------------------------------------- admin server fns
#[sqlx::test(migrations = "./migrations")]
async fn t2_admin_fns(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@nexo.test", "Rita", Role::Employee).await;
    user_with_legajo(&pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let admin_user: Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@nexo.test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let ops = dept(&pool, DEMO_ORG_ID, "Operaciones", None).await;
    let ventas = dept(&pool, DEMO_ORG_ID, "Ventas", Some(4)).await;
    let cierre = block(
        &pool,
        DEMO_ORG_ID,
        "Cierre",
        NaiveDate::from_ymd_opt(2030, 12, 20).unwrap(),
        NaiveDate::from_ymd_opt(2031, 1, 5).unwrap(),
        "block",
    )
    .await;
    let (tb, ..) = org_b(&pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query("INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, 'admin@b.test', $2, 'admin')")
        .bind(tb).bind(&hash).execute(&pool).await.unwrap();
    let ops_b = dept(&pool, tb, "OpsB", Some(3)).await;
    let cierre_b = block(
        &pool,
        tb,
        "CierreB",
        NaiveDate::from_ymd_opt(2030, 1, 1).unwrap(),
        NaiveDate::from_ymd_opt(2030, 1, 2).unwrap(),
        "warn",
    )
    .await;
    let app = app(pool.clone());
    let qb = |pairs: &[(Uuid, &str)]| {
        let mut v = Vec::new();
        for (i, (id, max)) in pairs.iter().enumerate() {
            v.push((format!("quotas[{i}][id]"), id.to_string()));
            v.push((format!("quotas[{i}][max]"), max.to_string()));
        }
        let r: Vec<(&str, &str)> = v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        form_body(&r)
    };
    let bb = |id: &str, name: &str, a: &str, b: &str, level: &str| {
        form_body(&[
            ("input[id]", id),
            ("input[name]", name),
            ("input[start]", a),
            ("input[end]", b),
            ("input[level]", level),
        ])
    };
    // Refusals.
    let s_lider = login(&app, "lider@nexo.test").await;
    let s_colab = login(&app, "colab@nexo.test").await;
    let s_b = login(&app, "admin@b.test").await;
    let before = snapshot(&pool).await;
    let calls = vec![
        (SaveAreaQuotas::PATH, qb(&[(ops, "2")])),
        (
            SaveBlockedDate::PATH,
            bb("", "Nuevo", "2030-02-01", "2030-02-02", "block"),
        ),
        (
            SaveBlockedDate::PATH,
            bb(
                &cierre.to_string(),
                "Otro",
                "2030-02-01",
                "2030-02-02",
                "warn",
            ),
        ),
        (
            DeleteBlockedDate::PATH,
            form_body(&[("id", &cierre.to_string())]),
        ),
        (AdminLeavePolicy::PATH, String::new()),
    ];
    for (who, s, msg) in [
        ("leader", Some(&s_lider), DENIED),
        ("collaborator", Some(&s_colab), DENIED),
        ("signed out", None, SIGNED_OUT),
    ] {
        for (path, body) in &calls {
            let (st, _, text) = post(&app, path, body, s.map(|x| x.as_str())).await;
            assert_ne!(st, StatusCode::OK, "{who} {path}");
            assert!(text.contains(msg), "{who} {path}: {text}");
        }
    }
    // Another company's admin: their own write paths cannot reach ours.
    for (path, body, msg) in [
        (SaveAreaQuotas::PATH, qb(&[(ops, "2")]), AREA_UNKNOWN),
        (
            SaveBlockedDate::PATH,
            bb(
                &cierre.to_string(),
                "Otro",
                "2030-02-01",
                "2030-02-02",
                "warn",
            ),
            BLOCKED_UNKNOWN,
        ),
        (
            DeleteBlockedDate::PATH,
            form_body(&[("id", &cierre.to_string())]),
            BLOCKED_UNKNOWN,
        ),
    ] {
        let (st, _, text) = post(&app, path, &body, Some(&s_b)).await;
        assert_ne!(st, StatusCode::OK, "{path}");
        assert!(text.contains(msg), "{path}: {text}");
    }
    let (st, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&s_b)).await;
    assert_eq!(st, StatusCode::OK);
    assert!(text.contains("OpsB") && text.contains("CierreB"), "{text}");
    assert!(
        !text.contains("Operaciones")
            && !text.contains("Ventas")
            && !text.contains(&cierre.to_string()),
        "{text}"
    );
    assert_eq!(snapshot(&pool).await, before, "refusals change nothing");

    // Validation (admin).
    let s_admin = login(&app, "admin@nexo.test").await;
    for bad in ["0", "-1", "abc", "1001", "2.5", "1e2", "99999999999"] {
        let (st, _, text) = post(
            &app,
            SaveAreaQuotas::PATH,
            &qb(&[(ops, "3"), (ventas, bad)]),
            Some(&s_admin),
        )
        .await;
        assert_ne!(st, StatusCode::OK, "{bad}");
        assert!(text.contains(QUOTA_INVALID), "{bad}: {text}");
    }
    let (_, _, text) = post(
        &app,
        SaveAreaQuotas::PATH,
        &qb(&[(ops_b, "3")]),
        Some(&s_admin),
    )
    .await;
    assert!(text.contains(AREA_UNKNOWN), "{text}");
    let (_, _, text) = post(
        &app,
        SaveAreaQuotas::PATH,
        &qb(&[(Uuid::new_v4(), "3")]),
        Some(&s_admin),
    )
    .await;
    assert!(text.contains(AREA_UNKNOWN), "{text}");
    let long61 = "x".repeat(61);
    let enye60 = "ñ".repeat(60);
    for (body, msg) in [
        (
            bb("", "", "2030-02-01", "2030-02-02", "warn"),
            NAME_REQUIRED,
        ),
        (
            bb("", "   ", "2030-02-01", "2030-02-02", "warn"),
            NAME_REQUIRED,
        ),
        (
            bb("", &long61, "2030-02-01", "2030-02-02", "warn"),
            NAME_TOO_LONG,
        ),
        (bb("", "X", "2030-02-03", "2030-02-02", "warn"), DATES_ORDER),
        (bb("", "X", "", "2030-02-02", "warn"), DATES_REQUIRED),
        (
            bb("", "X", "2030-02-30", "2030-03-02", "warn"),
            DATES_REQUIRED,
        ),
        (
            bb("", "X", "2030-02-01", "2030-02-02", "off"),
            OPTION_INVALID,
        ),
        (
            bb("", "X", "2030-02-01", "2030-02-02", "bloquea"),
            OPTION_INVALID,
        ),
        (bb("", "X", "2030-02-01", "2030-02-02", ""), OPTION_INVALID),
        (
            bb(
                &cierre_b.to_string(),
                "X",
                "2030-02-01",
                "2030-02-02",
                "warn",
            ),
            BLOCKED_UNKNOWN,
        ),
        (
            bb("nope", "X", "2030-02-01", "2030-02-02", "warn"),
            BLOCKED_UNKNOWN,
        ),
    ] {
        let (st, _, text) = post(&app, SaveBlockedDate::PATH, &body, Some(&s_admin)).await;
        assert_ne!(st, StatusCode::OK, "{msg}");
        assert!(text.contains(msg), "{msg}: {text}");
    }
    let (_, _, text) = post(
        &app,
        DeleteBlockedDate::PATH,
        &form_body(&[("id", &cierre_b.to_string())]),
        Some(&s_admin),
    )
    .await;
    assert!(text.contains(BLOCKED_UNKNOWN), "{text}");
    assert_eq!(
        snapshot(&pool).await,
        before,
        "rejected values change nothing"
    );

    // History: only real changes, before -> after, acting user.
    let logged = || {
        let pool = pool.clone();
        async move {
            let rows: Vec<(String, String, String, Uuid, Uuid)> = sqlx::query_as(
                "SELECT field, old_value, new_value, changed_by, tenant_id FROM leave_policy_changes ORDER BY changed_at, seq",
            ).fetch_all(&pool).await.unwrap();
            rows
        }
    };
    let ok = |path: &'static str, body: String| {
        let (app, s) = (app.clone(), s_admin.clone());
        async move {
            let (st, _, text) = post(&app, path, &body, Some(&s)).await;
            assert_eq!(st, StatusCode::OK, "{path}: {text}");
        }
    };
    ok(SaveAreaQuotas::PATH, qb(&[(ops, "2"), (ventas, "4")])).await; // ventas no-op
    ok(SaveAreaQuotas::PATH, qb(&[(ops, " 2 "), (ventas, "4")])).await; // no-op
    ok(SaveAreaQuotas::PATH, qb(&[(ops, "1000"), (ventas, "")])).await;
    let caps: Vec<(String, Option<i32>)> = sqlx::query_as(
        "SELECT name, max_absent FROM departments WHERE tenant_id = $1 ORDER BY name",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        caps,
        vec![("Operaciones".into(), Some(1000)), ("Ventas".into(), None)]
    );
    ok(
        SaveBlockedDate::PATH,
        bb("", &enye60, "2030-03-01", "2030-03-01", "warn"),
    )
    .await;
    ok(
        SaveBlockedDate::PATH,
        bb(
            &cierre.to_string(),
            "Cierre",
            "2030-12-20",
            "2031-01-05",
            "block",
        ),
    )
    .await; // no-op
    ok(
        SaveBlockedDate::PATH,
        bb(
            &cierre.to_string(),
            " Cierre ",
            " 2030-12-20",
            "2031-01-05 ",
            "block",
        ),
    )
    .await; // no-op after trim
    ok(
        SaveBlockedDate::PATH,
        bb(
            &cierre.to_string(),
            "Cierre anual",
            "2030-12-20",
            "2031-01-05",
            "warn",
        ),
    )
    .await;
    ok(
        DeleteBlockedDate::PATH,
        form_body(&[("id", &cierre.to_string())]),
    )
    .await;
    let got: Vec<(String, String, String)> = logged()
        .await
        .into_iter()
        .map(|(f, o, n, by, tenant)| {
            assert_eq!(by, admin_user);
            assert_eq!(tenant, DEMO_ORG_ID);
            (f, o, n)
        })
        .collect();
    let s = |x: &str| x.to_string();
    let want = vec![
        (s("area_quota:Operaciones"), s(""), s("2")),
        (s("area_quota:Operaciones"), s("2"), s("1000")),
        (s("area_quota:Ventas"), s("4"), s("")),
        (
            s("blocked_date"),
            s(""),
            format!("{enye60} (del 1/3/2030 al 1/3/2030, Avisa)"),
        ),
        (
            s("blocked_date"),
            s("Cierre (del 20/12/2030 al 5/1/2031, Impide pedir)"),
            s("Cierre anual (del 20/12/2030 al 5/1/2031, Avisa)"),
        ),
        (
            s("blocked_date"),
            s("Cierre anual (del 20/12/2030 al 5/1/2031, Avisa)"),
            s(""),
        ),
    ];
    let mut got_sorted = got.clone();
    got_sorted.sort();
    let mut want_sorted = want.clone();
    want_sorted.sort();
    assert_eq!(got_sorted, want_sorted, "{got:?}");
    // The other tenant untouched.
    let b_rows: (i64, i64, Option<i32>) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM leave_blocked_dates WHERE tenant_id = $1), \
                (SELECT COUNT(*) FROM leave_policy_changes WHERE tenant_id = $1), \
                (SELECT max_absent FROM departments WHERE id = $2)",
    )
    .bind(tb)
    .bind(ops_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(b_rows, (1, 0, Some(3)));
    // The page read shows them, with the history labels.
    let (st, _, text) = post(&app, AdminLeavePolicy::PATH, "", Some(&s_admin)).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        text.contains("area_quota:Operaciones")
            && text.contains("Operaciones")
            && !text.contains("OpsB")
            && !text.contains("CierreB"),
        "{text}"
    );
    let (st, html) = page(&app, "/admin/vacaciones?tab=politicas", &s_admin).await;
    eprintln!(
        "policies page status {st}; has 'Cupo de Operaciones': {}; has 'Fechas bloqueadas': {}",
        html.contains("Cupo de Operaciones"),
        html.contains("Fechas bloqueadas")
    );
}

// --------------------------------------------------------------- calendars
#[sqlx::test(migrations = "./migrations")]
async fn t2_calendars(pool: sqlx::PgPool) {
    let today = crate::leaves::clock_tests::demo_today();
    let first = today.with_day(1).unwrap();
    let last = crate::vacaciones::absences::month_last(first);
    let d = |n: u64| p(first, n);
    let pablo = user_with_legajo(&pool, "pablo@nexo.test", "Pablo", Role::Employee).await;
    let lidia = user_with_legajo(&pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    manage(&pool, &[pablo], lidia).await;
    let vac = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        pablo,
        vac,
        (d(15), d(16)),
        "approved",
        None,
    )
    .await;
    // Starts last month, ends on day 2.
    let prev = first.pred_opt().unwrap();
    block(
        &pool,
        DEMO_ORG_ID,
        "Cierre anual",
        p(prev, 0) - Days::new(1),
        d(1),
        "block",
    )
    .await;
    block(&pool, DEMO_ORG_ID, "Inventario", d(9), d(9), "warn").await;
    block(&pool, DEMO_ORG_ID, "Auditoría", d(9), d(10), "warn").await;
    block(
        &pool,
        DEMO_ORG_ID,
        "Futuro",
        p(last, 5),
        p(last, 6),
        "block",
    )
    .await;
    let (tb, ..) = org_b(&pool).await;
    block(&pool, tb, "Ajeno", d(5), d(5), "block").await;
    let app = app(pool.clone());
    let cierre = format!(
        "Cierre anual (del {} al {})",
        dm(prev - Days::new(1)),
        dm(d(1))
    );
    let inv = format!("Inventario (del {} al {})", dm(d(9)), dm(d(9)));
    let aud = format!("Auditoría (del {} al {})", dm(d(9)), dm(d(10)));
    for (email, path) in [
        ("pablo@nexo.test", "/panel/vacaciones?tab=calendario"),
        ("lidia@nexo.test", "/panel/aprobaciones?tab=calendario"),
    ] {
        let s = login(&app, email).await;
        let (st, body) = page(&app, path, &s).await;
        assert_eq!(st, StatusCode::OK);
        let head = |day: NaiveDate| open_tags(&body, &format!(r#"data-day="{day}""#))[0];
        assert_eq!(attr(head(d(0)), "title"), Some(cierre.as_str()), "{path}");
        assert_eq!(attr(head(d(1)), "title"), Some(cierre.as_str()), "{path}");
        assert_eq!(
            attr(head(d(9)), "title"),
            Some(format!("{inv}, {aud}").as_str()),
            "{path}"
        );
        assert_eq!(attr(head(d(10)), "title"), Some(aud.as_str()), "{path}");
        for n in [2, 5, 8, 11] {
            assert!(attr(head(d(n)), "data-marked").is_none(), "{path} {n}");
            assert!(attr(head(d(n)), "title").is_none(), "{path} {n}");
        }
        // Another tenant's range nowhere; next month's not in the grid or legend
        // (the drawer's rules carry every range of the company).
        let html_only = body.split("__RESOLVED_RESOURCES").next().unwrap();
        assert!(!body.contains("Ajeno"), "{path}");
        for w in ["Ajeno", "Futuro"] {
            if let Some(i) = html_only.find(w) {
                panic!(
                    "{path}: {w} at {}",
                    &body[i.saturating_sub(300)..(i + 100).min(body.len())]
                );
            }
        }
        // Each range read aloud with its level (S6 of
        // `odd/tasks/licencias-referencia.md`: no list in the legend).
        for item in [
            format!("Fecha bloqueada: {cierre}, impide pedir"),
            format!("Fecha bloqueada: {inv}, avisa"),
            format!("Fecha bloqueada: {aud}, avisa"),
        ] {
            assert!(html_only.contains(&item), "{path}: {item}");
        }
        // Marked day columns: a header and a shaded column each.
        let marked_td = open_tags(&body, "data-marked")
            .iter()
            .filter(|t| attr(t, "aria-hidden") == Some("true"))
            .count();
        let marked_th = open_tags(&body, "data-marked")
            .iter()
            .filter(|t| t.contains(r#"role="columnheader""#))
            .count();
        eprintln!("{path}: th marked {marked_th}, td marked {marked_td}");
        assert_eq!(marked_th, 4, "{path}");
    }
}

// --------------------------------------------------------------- migration
#[sqlx::test(migrations = false)]
async fn t2_migration_at_0016_then_0017(pool: sqlx::PgPool) {
    let full = sqlx::migrate!("./migrations");
    let mut upto16 = sqlx::migrate!("./migrations");
    upto16.migrations =
        std::borrow::Cow::Owned(full.iter().filter(|m| m.version <= 16).cloned().collect());
    upto16.run(&pool).await.unwrap();
    sqlx::raw_sql("INSERT INTO departments (id, tenant_id, name) VALUES ('00000000-0000-0000-0000-0000000000d1', '6e65786f-0000-4000-8000-000000000001', 'Legacy')").execute(&pool).await.unwrap();
    let dep_before: String = sqlx::query_scalar(
        "SELECT md5(string_agg(to_jsonb(t)::text, ',' ORDER BY id)) FROM departments t",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(*applied.last().unwrap(), 16);
    full.run(&pool).await.unwrap();
    let applied: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success ORDER BY version")
            .fetch_all(&pool)
            .await
            .unwrap();
    eprintln!("applied after: {applied:?}");
    assert!(applied.contains(&17));
    // 0041 (S5 of `usuarios-roles-ajustes`) runs in the full run too: it
    // adds the área's `description`, empty for every existing área (checked
    // below), so that column is left out.
    let dep_after: String = sqlx::query_scalar("SELECT md5(string_agg((to_jsonb(t) - 'max_absent' - 'description')::text, ',' ORDER BY id)) FROM departments t").fetch_one(&pool).await.unwrap();
    // 0017 only adds the cap: every other column of every área is kept.
    assert_eq!(dep_after, dep_before, "departments without max_absent");
    let nulls: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM departments WHERE max_absent IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(nulls, 0);
    let described: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM departments WHERE description IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(described, 0, "0041 leaves every área without description");
    eprintln!("departments fingerprint without max_absent: {dep_after}");
    constraints(&pool).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn t2_migration_from_scratch(pool: sqlx::PgPool) {
    constraints(&pool).await;
}

async fn constraints(pool: &sqlx::PgPool) {
    let t = DEMO_ORG_ID;
    let dep = |cap: i32| {
        let pool = pool.clone();
        async move {
            sqlx::query("INSERT INTO departments (tenant_id, name, max_absent) VALUES ($1, $2, $3)")
                .bind(t)
                .bind(format!("D{cap}"))
                .bind(cap)
                .execute(&pool)
                .await
        }
    };
    assert!(dep(0).await.is_err(), "cap 0");
    assert!(dep(-2).await.is_err(), "cap -2");
    assert!(dep(1).await.is_ok(), "cap 1");
    let bl = |name: String, a: &str, b: &str, level: &str| {
        let pool = pool.clone();
        let (a, b, level) = (a.to_string(), b.to_string(), level.to_string());
        async move {
            sqlx::query("INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) VALUES ($1, $2, $3::date, $4::date, $5)")
                .bind(t).bind(name).bind(a).bind(b).bind(level).execute(&pool).await
        }
    };
    assert!(
        bl("X".into(), "2030-01-02", "2030-01-01", "warn")
            .await
            .is_err(),
        "end < start"
    );
    assert!(
        bl("X".into(), "2030-01-01", "2030-01-01", "off")
            .await
            .is_err(),
        "bad level off"
    );
    assert!(
        bl("X".into(), "2030-01-01", "2030-01-01", "Block")
            .await
            .is_err(),
        "bad level case"
    );
    assert!(
        bl("".into(), "2030-01-01", "2030-01-01", "warn")
            .await
            .is_err(),
        "empty name"
    );
    assert!(
        bl("   ".into(), "2030-01-01", "2030-01-01", "warn")
            .await
            .is_err(),
        "blank name"
    );
    assert!(
        bl("x".repeat(61), "2030-01-01", "2030-01-01", "warn")
            .await
            .is_err(),
        "61 chars"
    );
    assert!(
        bl("ñ".repeat(60), "2030-01-01", "2030-01-01", "block")
            .await
            .is_ok(),
        "60 chars"
    );
    assert!(
        bl("X".into(), "2030-01-01", "2030-01-01", "warn")
            .await
            .is_ok(),
        "one day"
    );
}

//! Verifier probes for T4 (S7, S8) of odd/tasks/vacaciones-periodo-lct.md,
//! through the HTTP server fns with real sessions. Every date is built from
//! `period()`, so nothing depends on today's date.

use axum::http::StatusCode;
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::data::{LeaveBalance, LeaveBalancesInPeriod, MyBalances, MyLeaveBalances};
use super::detail::{LeaveRequestDetail, RequestDetail};
use super::gestion_tests::team;
use super::period_estimate::PeriodBalances;
use super::request::{RequestDrawer, RequestForm};
use super::team::{TeamBalances, TeamLeaveBalances};
use super::tests::{app, form_body, login, org_b, page, period, post, region, PASSWORD};
use crate::auth::Role;
use crate::employees::{DeactivateEmployee, SaveEmployee, OPENING_INVALID};
use crate::leaves::{CancelLeaveRequest, DecideLeave, LeaveSummary, NO_BALANCE};
use crate::tenant::DEMO_ORG_ID;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

async fn exec(pool: &sqlx::PgPool, sql: &str, a: Uuid, b: Option<NaiveDate>) {
    let q = sqlx::query(sql).bind(a);
    let q = if let Some(b) = b { q.bind(b) } else { q };
    q.execute(pool).await.unwrap();
}

async fn set_hire(pool: &sqlx::PgPool, emp: Uuid, hire: NaiveDate) {
    exec(
        pool,
        "UPDATE employees SET hire_date = $2 WHERE id = $1",
        emp,
        Some(hire),
    )
    .await;
}

async fn set_since(pool: &sqlx::PgPool, tenant: Uuid, day: NaiveDate) {
    exec(pool, "UPDATE organizations SET created_at = ($2::date + time '12:00')::timestamptz WHERE id = $1", tenant, Some(day)).await;
}

async fn ok_json<T: serde::de::DeserializeOwned>(
    app: &axum::Router,
    path: &str,
    body: &str,
    s: &str,
) -> T {
    let (st, _, t) = post(app, path, body, Some(s)).await;
    assert_eq!(st, StatusCode::OK, "{path} {body}: {t}");
    leptos::serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn bal(app: &axum::Router, s: &str, who: &str, p: i32) -> MyBalances {
    let body = form_body(&[("employee_id", who), ("period", &p.to_string())]);
    ok_json(app, LeaveBalancesInPeriod::PATH, &body, s).await
}

fn vac(b: &MyBalances) -> LeaveBalance {
    b.balances
        .iter()
        .find(|x| x.code == "vacaciones")
        .unwrap()
        .clone()
}

type Nums = (i64, i64, i64, i64, i64, i64, i64, bool);
fn nums(v: &LeaveBalance) -> Nums {
    (
        v.base_days,
        v.carried_days,
        v.total_days,
        v.used_days,
        v.pending_days,
        v.remaining_days.unwrap(),
        v.carried_left_days,
        v.carried_older,
    )
}
fn snums(v: &LeaveSummary) -> Nums {
    (
        v.base_days,
        v.carried_days,
        v.total_days,
        v.used_days,
        v.pending_days,
        v.remaining_days,
        v.carried_left_days,
        v.carried_older,
    )
}

/// A vacation request of session `s` (an own request, or a historical
/// load for a start in the past: [`super::tests::request_as`]).
async fn create(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    s: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> Uuid {
    super::tests::request_as(pool, app, s, (from, to)).await
}

async fn decide(app: &axum::Router, s: &str, id: Uuid, approve: bool) -> (StatusCode, String) {
    let body = form_body(&[
        ("id", &id.to_string()),
        ("approve", if approve { "true" } else { "false" }),
    ]);
    let (st, _, t) = post(app, DecideLeave::PATH, &body, Some(s)).await;
    (st, t)
}

async fn all_requests_md5(pool: &sqlx::PgPool) -> String {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT md5(string_agg(row_to_json(lr)::text, '|' ORDER BY id)) FROM leave_requests lr",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap_or_default()
}

async fn all_employees_md5(pool: &sqlx::PgPool) -> String {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT md5(string_agg(row_to_json(e)::text, '|' ORDER BY id)) FROM employees e",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap_or_default()
}

async fn row(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(e)::text FROM employees e WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn opening_of(pool: &sqlx::PgPool, id: Uuid) -> i32 {
    sqlx::query_scalar("SELECT opening_leave_days FROM employees WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The save body for legajo `id` as stored (every field), plus extra pairs.
async fn save_body(
    pool: &sqlx::PgPool,
    id: Option<Uuid>,
    email: &str,
    opening: Option<&str>,
) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    if let Some(id) = id {
        let (f, l, e, pos, hire): (String, String, String, String, NaiveDate) = sqlx::query_as(
            "SELECT first_name, last_name, email, position, hire_date FROM employees WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap();
        let mgr: Option<Uuid> =
            sqlx::query_scalar("SELECT manager_id FROM employees WHERE id = $1")
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap();
        pairs.push(("id".into(), id.to_string()));
        pairs.push(("input[first_name]".into(), f));
        pairs.push(("input[last_name]".into(), l));
        pairs.push(("input[email]".into(), e));
        pairs.push(("input[position]".into(), pos));
        pairs.push(("input[hire_date]".into(), hire.to_string()));
        if let Some(m) = mgr {
            pairs.push(("input[manager_id]".into(), m.to_string()));
        }
    } else {
        pairs.push(("input[first_name]".into(), "Nuevo".into()));
        pairs.push(("input[last_name]".into(), "Legajo".into()));
        pairs.push(("input[email]".into(), email.into()));
        pairs.push(("input[position]".into(), "Analista".into()));
        pairs.push(("input[hire_date]".into(), "2020-03-01".into()));
    }
    if let Some(o) = opening {
        pairs.push(("opening_leave_days".into(), o.into()));
    }
    let refs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    form_body(&refs)
}

async fn save(app: &axum::Router, s: Option<&str>, body: &str) -> (StatusCode, String) {
    let (st, _, t) = post(app, SaveEmployee::PATH, body, s).await;
    (st, t)
}

async fn user_in(pool: &sqlx::PgPool, tenant: Uuid, email: &str, role: Role) {
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query("INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1,$2,$3,$4)")
        .bind(tenant)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .execute(pool)
        .await
        .unwrap();
}

async fn set_opening_http(app: &axum::Router, pool: &sqlx::PgPool, admin: &str, id: Uuid, v: &str) {
    let (st, t) = save(
        app,
        Some(admin),
        &save_body(pool, Some(id), "", Some(v)).await,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
}

// ------------------------------------------------------------ S7 arithmetic

#[sqlx::test(migrations = "./migrations")]
async fn t4_probes_s7_arithmetic_and_consumers(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_since(&pool, DEMO_ORG_ID, d(p, 10, 1)).await;
    set_hire(&pool, t.rita, d(p - 7, 3, 1)).await;
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let ad = login(&app, "admin@nexo.test").await;
    set_opening_http(&app, &pool, &ad, t.rita, "8").await;
    assert_eq!(opening_of(&pool, t.rita).await, 8);

    let prev = nums(&vac(&bal(&app, &r, "", p - 1).await));
    let now = nums(&vac(&bal(&app, &r, "", p).await));
    println!("S7 P-1 {prev:?} expected (21,0,21,0,0,21,0,false)");
    println!("S7 P {now:?} expected (21,8,29,0,0,29,8,true)");
    let (_, html) = page(&app, "/panel/vacaciones", &r).await;
    let card = region(&html, r#"data-balance="vacaciones""#);
    println!("S7 card before requests: {}", card.replace('\n', ""));
    assert_eq!(prev, (21, 0, 21, 0, 0, 21, 0, false));
    assert_eq!(now, (21, 8, 29, 0, 0, 29, 8, true));
    assert!(card.contains(">29</b>"), "card total 29");
    assert!(
        card.contains(">8 de períodos anteriores</p>"),
        "card wording"
    );

    // 5 approved in P, 3 pending in P, 5 pending in P+1.
    let five = create(&pool, &app, &r, d(p, 11, 2), d(p, 11, 6)).await;
    let (st, b) = decide(&app, &l, five, true).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let in_p = create(&pool, &app, &r, d(p, 12, 1), d(p, 12, 3)).await;
    let in_next = create(&pool, &app, &r, d(p + 1, 10, 5), d(p + 1, 10, 9)).await;
    let want_p: Nums = (21, 8, 29, 5, 3, 24, 3, true);
    let want_n: Nums = (21, 24, 45, 0, 5, 45, 24, true);
    let want_n2: Nums = (21, 45, 66, 0, 0, 66, 45, true);

    let summary: LeaveSummary = super::tests::my_summary(&app, &r).await;
    let mine: MyBalances = ok_json(&app, MyLeaveBalances::PATH, "", &r).await;
    let own_p = bal(&app, &r, "", p).await;
    let own_n = bal(&app, &r, "", p + 1).await;
    let own_n2 = bal(&app, &r, "", p + 2).await;
    let lead_p = bal(&app, &l, &t.rita.to_string(), p).await;
    let lead_n = bal(&app, &l, &t.rita.to_string(), p + 1).await;
    let team_b: TeamBalances = ok_json(&app, TeamLeaveBalances::PATH, "", &l).await;
    let team_v = team_b
        .members
        .iter()
        .find(|m| m.id == t.rita)
        .unwrap()
        .balances
        .iter()
        .find(|b| b.code == "vacaciones")
        .unwrap()
        .clone();
    let det = |s: String, id: Uuid| {
        let app = app.clone();
        async move {
            ok_json::<RequestDetail>(
                &app,
                LeaveRequestDetail::PATH,
                &form_body(&[("id", &id.to_string())]),
                &s,
            )
            .await
        }
    };
    let d_l_p = det(l.clone(), in_p).await;
    let d_a_p = det(ad.clone(), in_p).await;
    let d_l_n = det(l.clone(), in_next).await;
    let rows_p = vec![
        ("summary of Mis saldos", snums(&summary)),
        ("my_leave_balances", nums(&vac(&mine))),
        ("period endpoint own P", nums(&vac(&own_p))),
        ("period endpoint leader P", nums(&vac(&lead_p))),
        ("team_leave_balances", nums(&team_v)),
        ("detail leader P", snums(d_l_p.balance.as_ref().unwrap())),
        ("detail admin P", snums(d_a_p.balance.as_ref().unwrap())),
    ];
    let rows_n = vec![
        ("period endpoint own P+1", nums(&vac(&own_n))),
        ("period endpoint leader P+1", nums(&vac(&lead_n))),
        ("detail leader P+1", snums(d_l_n.balance.as_ref().unwrap())),
    ];
    for (k, v) in &rows_p {
        println!("consumer {k}: {v:?} expected {want_p:?}");
    }
    for (k, v) in &rows_n {
        println!("consumer {k}: {v:?} expected {want_n:?}");
    }
    println!("P+2 own: {:?} expected {want_n2:?}", nums(&vac(&own_n2)));

    let (_, html) = page(&app, "/panel/vacaciones", &r).await;
    let card = region(&html, r#"data-balance="vacaciones""#).replace('\n', "");
    println!("card after: {card}");
    let (_, html) = page(&app, "/panel/aprobaciones?tab=saldos", &l).await;
    let srow = region(&html, &format!(r#"data-row-key="{}-vacaciones""#, t.rita)).to_string();
    println!("saldos row: {srow}");
    let drawer =
        |data: MyBalances, start: String, end: String, other: Option<(i32, Vec<LeaveBalance>)>| {
            Owner::new().with(move || {
                let cache = PeriodBalances::new();
                if let Some((q, b)) = other {
                    cache.answered((String::new(), q, 0), Ok(b));
                }
                provide_context(cache);
                let form = RequestForm::new();
                form.leave_type.set("vacaciones".into());
                form.start.set(start);
                form.end.set(end);
                let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
                view! { <RequestDrawer open data refresh form/> }
                    .into_view()
                    .to_html()
            })
        };
    let dp = drawer(
        mine.clone(),
        d(p, 12, 1).to_string(),
        d(p, 12, 3).to_string(),
        None,
    );
    let dn = drawer(
        mine.clone(),
        d(p + 1, 10, 5).to_string(),
        d(p + 1, 10, 9).to_string(),
        Some((p + 1, own_n.balances.clone())),
    );
    let grab = |h: &str, needle: &str| {
        h.find(needle)
            .map(|i| h[i..(i + 120).min(h.len())].to_string())
    };
    println!("drawer P option: {:?}", grab(&dp, ">Vacaciones ·"));
    println!("drawer P summary: {:?}", grab(&dp, "El saldo restante"));
    println!("drawer P+1 option: {:?}", grab(&dn, ">Vacaciones ·"));
    println!("drawer P+1 summary: {:?}", grab(&dn, "El saldo restante"));

    for (k, v) in &rows_p {
        assert_eq!(*v, want_p, "{k}");
    }
    for (k, v) in &rows_n {
        assert_eq!(*v, want_n, "{k}");
    }
    assert_eq!(nums(&vac(&own_n2)), want_n2);
    assert!(card.contains(">24</b>"), "card remaining 24");
    assert!(
        card.contains("3 de períodos anteriores"),
        "card carried left"
    );
    assert!(srow.contains(">24 días<"), "saldos 24");
    assert!(srow.contains("3 de períodos anteriores"), "saldos carried");
    assert!(dp.contains(">Vacaciones · 24 días disponibles</option>"));
    assert!(dp.contains("El saldo restante será de 21 días"));
    assert!(dn.contains(&format!(
        ">Vacaciones · 45 días disponibles del período {}</option>",
        p + 1
    )));
    assert!(dn.contains(&format!(
        "El saldo restante del período {} será de 40 días",
        p + 1
    )));
}

#[sqlx::test(migrations = "./migrations")]
async fn t4_probes_s7_approval_spends_opening(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_since(&pool, DEMO_ORG_ID, d(p, 10, 1)).await;
    set_hire(&pool, t.rita, d(p - 7, 3, 1)).await;
    set_hire(&pool, t.raul, d(p - 7, 3, 1)).await;
    let r = login(&app, "rita@nexo.test").await;
    let ra = login(&app, "raul@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let ad = login(&app, "admin@nexo.test").await;
    set_opening_http(&app, &pool, &ad, t.rita, "8").await;
    // Rita (opening 8, total 29): 25 fits only thanks to the opening days.
    let a = create(&pool, &app, &r, d(p, 11, 2), d(p, 11, 26)).await;
    let (st, body) = decide(&app, &l, a, true).await;
    println!("opening 8, approve 25: {} {body}", st.as_u16());
    assert_eq!(st, StatusCode::OK, "{body}");
    let b = create(&pool, &app, &r, d(p, 12, 1), d(p, 12, 5)).await;
    let before = all_requests_md5(&pool).await;
    let (st, body) = decide(&app, &l, b, true).await;
    println!("opening 8, then 5 more (30>29): {} {body}", st.as_u16());
    assert!(body.contains(NO_BALANCE), "{body}");
    assert_eq!(all_requests_md5(&pool).await, before);
    let c = create(&pool, &app, &r, d(p, 12, 10), d(p, 12, 13)).await;
    let (st, body) = decide(&app, &l, c, true).await;
    println!("opening 8, then 4 more (=29): {} {body}", st.as_u16());
    assert_eq!(st, StatusCode::OK, "{body}");
    let now = nums(&vac(&bal(&app, &r, "", p).await));
    println!("rita P after: {now:?} expected (21,8,29,29,5,0,0,false)");
    assert_eq!(now, (21, 8, 29, 29, 5, 0, 0, false));
    // Raúl (opening 0): the same 25 is refused.
    let x = create(&pool, &app, &ra, d(p, 11, 2), d(p, 11, 26)).await;
    let before = all_requests_md5(&pool).await;
    let (st, body) = decide(&app, &l, x, true).await;
    println!("opening 0, approve 25: {} {body}", st.as_u16());
    assert!(body.contains(NO_BALANCE), "{body}");
    assert_eq!(all_requests_md5(&pool).await, before);
}

// ------------------------------------------------------------ S7 endpoint

#[sqlx::test(migrations = "./migrations")]
async fn t4_probes_s7_save_endpoint(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let (tb, _, _) = org_b(&pool).await;
    user_in(&pool, tb, "adminb@orgb.test", Role::Admin).await;
    let ad = login(&app, "admin@nexo.test").await;
    let li = login(&app, "lidia@nexo.test").await;
    let ri = login(&app, "rita@nexo.test").await;
    let ab = login(&app, "adminb@orgb.test").await;
    set_opening_http(&app, &pool, &ad, t.rita, "8").await;
    let base_row = row(&pool, t.rita).await;
    let all = all_employees_md5(&pool).await;
    // Refused callers: try to set 20 on Rita.
    let body = save_body(&pool, Some(t.rita), "", Some("20")).await;
    for (k, s) in [
        ("signed-out", None),
        ("leader", Some(li.as_str())),
        ("collaborator", Some(ri.as_str())),
        ("other-tenant admin", Some(ab.as_str())),
    ] {
        let (st, txt) = save(&app, s, &body).await;
        println!("auth {k}: {} {txt}", st.as_u16());
        assert_ne!(st, StatusCode::OK, "{k}");
        assert_eq!(row(&pool, t.rita).await, base_row, "{k}");
        assert_eq!(all_employees_md5(&pool).await, all, "{k}");
    }
    // Collaborator on own legajo, without the field, too.
    let (st, txt) = save(
        &app,
        Some(&ri),
        &save_body(&pool, Some(t.rita), "", Some("0")).await,
    )
    .await;
    println!("auth collaborator own 0: {} {txt}", st.as_u16());
    assert_ne!(st, StatusCode::OK);
    assert_eq!(all_employees_md5(&pool).await, all);
    // Invalid values: edit and create.
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut bad_out = Vec::new();
    for (i, bad) in ["-1", "366", "abc", "", "2.5", "+8", " "]
        .iter()
        .enumerate()
    {
        let (st, txt) = save(
            &app,
            Some(&ad),
            &save_body(&pool, Some(t.rita), "", Some(bad)).await,
        )
        .await;
        let row_same = row(&pool, t.rita).await == base_row;
        println!(
            "edit {bad:?}: {} {txt} row unchanged={row_same} opening={}",
            st.as_u16(),
            opening_of(&pool, t.rita).await
        );
        if !txt.contains(OPENING_INVALID) || !row_same {
            bad_out.push(format!(
                "edit {bad:?}: {} {txt} row unchanged={row_same}",
                st.as_u16()
            ));
        }
        let email = format!("bad{i}@nexo.test");
        let (st2, txt2) = save(
            &app,
            Some(&ad),
            &save_body(&pool, None, &email, Some(bad)).await,
        )
        .await;
        let created: Option<i32> =
            sqlx::query_scalar("SELECT opening_leave_days FROM employees WHERE email = $1")
                .bind(&email)
                .fetch_optional(&pool)
                .await
                .unwrap();
        println!(
            "create {bad:?}: {} {txt2} created row opening={created:?}",
            st2.as_u16()
        );
        if !txt2.contains(OPENING_INVALID) || created.is_some() {
            bad_out.push(format!(
                "create {bad:?}: {} {txt2} created={created:?}",
                st2.as_u16()
            ));
        }
    }
    let count2: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "employees count {count} -> {count2}; all-employees md5 same={}",
        all_employees_md5(&pool).await == all
    );
    println!("VALIDATION FAILURES: {bad_out:#?}");
    // Edit without the field keeps 8; also change the position to prove it saved.
    let mut b = save_body(&pool, Some(t.rita), "", None).await;
    b = b.replace(
        "input%5Bposition%5D=Analista",
        "input%5Bposition%5D=Analista+Sr",
    );
    let (st, txt) = save(&app, Some(&ad), &b).await;
    println!("edit without field: {} {txt}", st.as_u16());
    assert_eq!(st, StatusCode::OK, "{txt}");
    let pos: String = sqlx::query_scalar("SELECT position FROM employees WHERE id=$1")
        .bind(t.rita)
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "after edit without field: position {pos:?} opening {}",
        opening_of(&pool, t.rita).await
    );
    assert_eq!(
        (pos.as_str(), opening_of(&pool, t.rita).await),
        ("Analista Sr", 8)
    );
    // Boundaries.
    for (v, want) in [("0", 0), ("365", 365), (" 7 ", 7)] {
        set_opening_http(&app, &pool, &ad, t.rita, v).await;
        println!("edit {v:?} -> {}", opening_of(&pool, t.rita).await);
        assert_eq!(opening_of(&pool, t.rita).await, want);
    }
    // Create defaults to 0, and takes a sent value.
    let (st, txt) = save(
        &app,
        Some(&ad),
        &save_body(&pool, None, "n0@nexo.test", None).await,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let n0: Uuid = leptos::serde_json::from_str(&txt).unwrap();
    let (st, txt) = save(
        &app,
        Some(&ad),
        &save_body(&pool, None, "n8@nexo.test", Some("8")).await,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let n8: Uuid = leptos::serde_json::from_str(&txt).unwrap();
    println!(
        "create without field -> {}, with 8 -> {}",
        opening_of(&pool, n0).await,
        opening_of(&pool, n8).await
    );
    assert_eq!(
        (opening_of(&pool, n0).await, opening_of(&pool, n8).await),
        (0, 8)
    );
    assert!(bad_out.is_empty(), "{bad_out:#?}");
}

// ------------------------------------------------------------ S8

type Trail = (
    String,
    Option<Uuid>,
    Option<chrono::DateTime<chrono::Utc>>,
    Option<Uuid>,
    Option<chrono::DateTime<chrono::Utc>>,
);

/// The company's day of a stored instant, through the same function the
/// server uses: the raw UTC date differs from what the app renders between
/// 21:00 and 24:00 in Argentina.
async fn company_day(pool: &sqlx::PgPool, at: chrono::DateTime<chrono::Utc>) -> NaiveDate {
    crate::leaves::clock::today_at(pool, DEMO_ORG_ID, at)
        .await
        .unwrap()
}

async fn trail(pool: &sqlx::PgPool, id: Uuid) -> Trail {
    sqlx::query_as("SELECT status, approver_id, decided_at, cancelled_by, cancelled_at FROM leave_requests WHERE id = $1")
        .bind(id).fetch_one(pool).await.unwrap()
}
async fn uid(pool: &sqlx::PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn t4_probes_s8_cancellation_trail(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    let (tb, _, _) = org_b(&pool).await;
    user_in(&pool, tb, "adminb@orgb.test", Role::Admin).await;
    let r = login(&app, "rita@nexo.test").await;
    let ra = login(&app, "raul@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let ad = login(&app, "admin@nexo.test").await;
    let ab = login(&app, "adminb@orgb.test").await;
    let (rita_u, lidia_u, admin_u) = (
        uid(&pool, "rita@nexo.test").await,
        uid(&pool, "lidia@nexo.test").await,
        uid(&pool, "admin@nexo.test").await,
    );
    let det_raw = |s: String, id: Uuid| {
        let app = app.clone();
        async move {
            post(
                &app,
                LeaveRequestDetail::PATH,
                &form_body(&[("id", &id.to_string())]),
                Some(&s),
            )
            .await
        }
    };
    let det = |s: String, id: Uuid| {
        let app = app.clone();
        async move {
            ok_json::<RequestDetail>(
                &app,
                LeaveRequestDetail::PATH,
                &form_body(&[("id", &id.to_string())]),
                &s,
            )
            .await
        }
    };

    // Own cancel.
    let own = create(&pool, &app, &r, d(p + 2, 10, 5), d(p + 2, 10, 7)).await;
    let (st, _, txt) = post(
        &app,
        CancelLeaveRequest::PATH,
        &form_body(&[("id", &own.to_string())]),
        Some(&r),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{txt}");
    let tr = trail(&pool, own).await;
    println!("own cancel trail: {tr:?} (rita user {rita_u})");
    assert_eq!(
        (tr.0.as_str(), tr.1, tr.2, tr.3),
        ("cancelled", None, None, Some(rita_u))
    );
    assert!(tr.4.is_some());
    let on = company_day(&pool, tr.4.unwrap()).await;
    for (who, s) in [
        ("rita", r.clone()),
        ("lidia", l.clone()),
        ("admin", ad.clone()),
    ] {
        let x = det(s, own).await;
        println!(
            "own cancel detail as {who}: responder {:?} cancellation {:?}",
            x.responder, x.cancellation
        );
        assert_eq!(x.responder, "Lidia Prueba", "{who}");
        let c = x.cancellation.unwrap();
        assert_eq!(
            (c.by.as_str(), c.on, c.by_offboarding, c.was_approved),
            ("Rita Prueba", on, false, false),
            "{who}"
        );
    }
    let (st, _, txt) = det_raw(ab.clone(), own).await;
    println!(
        "own cancel detail as other-tenant admin: {} {txt}",
        st.as_u16()
    );
    assert!(txt.contains("No encontramos esa solicitud."));

    // Offboarding: Raúl has one approved and one pending future request.
    let appr = create(&pool, &app, &ra, d(p + 2, 10, 12), d(p + 2, 10, 14)).await;
    let (st, b) = decide(&app, &l, appr, true).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let waiting = create(&pool, &app, &ra, d(p + 2, 11, 2), d(p + 2, 11, 3)).await;
    let before = trail(&pool, appr).await;
    println!("approved before baja: {before:?} (lidia user {lidia_u})");
    assert_eq!(before.1, Some(lidia_u));
    // Other-tenant admin cannot deactivate.
    let (st, _, txt) = post(
        &app,
        DeactivateEmployee::PATH,
        &form_body(&[("id", &t.raul.to_string())]),
        Some(&ab),
    )
    .await;
    println!("deactivate as other-tenant admin: {} {txt}", st.as_u16());
    assert_eq!(trail(&pool, appr).await, before);
    let (st, _, txt) = post(
        &app,
        DeactivateEmployee::PATH,
        &form_body(&[("id", &t.raul.to_string())]),
        Some(&ad),
    )
    .await;
    println!("deactivate as admin: {} {txt}", st.as_u16());
    assert_eq!((st, txt.as_str()), (StatusCode::OK, "2"));
    let after = trail(&pool, appr).await;
    println!("approved after baja: {after:?} (admin user {admin_u})");
    assert_eq!(
        (after.0.as_str(), after.1, after.2, after.3),
        ("cancelled", before.1, before.2, Some(admin_u))
    );
    assert!(after.4.is_some());
    let w = trail(&pool, waiting).await;
    println!("pending after baja: {w:?}");
    assert_eq!(
        (w.0.as_str(), w.1, w.2, w.3),
        ("cancelled", None, None, Some(admin_u))
    );
    let on = company_day(&pool, after.4.unwrap()).await;
    for (who, s) in [("lidia", l.clone()), ("admin", ad.clone())] {
        let x = det(s.clone(), appr).await;
        println!(
            "baja approved detail as {who}: responder {:?} cancellation {:?}",
            x.responder, x.cancellation
        );
        assert_eq!(x.responder, "Lidia Prueba", "{who}");
        let c = x.cancellation.clone().unwrap();
        assert_eq!(
            (c.by.as_str(), c.on, c.by_offboarding, c.was_approved),
            ("Ada Prueba", on, true, true),
            "{who}"
        );
        let y = det(s, waiting).await;
        println!(
            "baja pending detail as {who}: responder {:?} cancellation {:?}",
            y.responder, y.cancellation
        );
        assert_eq!(y.responder, "Lidia Prueba", "{who}");
        let c = y.cancellation.clone().unwrap();
        assert_eq!(
            (c.by.as_str(), c.by_offboarding, c.was_approved),
            ("Ada Prueba", true, false),
            "{who}"
        );
        // Rendered drawer with the real payload.
        let html = super::detail_tests::drawer(Ok(x), None);
        let resp = region(&html, r#"data-detalle="responsable""#).to_string();
        let canc = region(&html, r#"data-detalle="cancelada""#).to_string();
        println!("drawer as {who}: responsable={resp}\ncancelada={canc}");
        assert!(
            resp.contains(">Aprobada por</dt>")
                && resp.contains("Lidia Prueba")
                && !resp.contains("Ada Prueba")
        );
        assert!(
            canc.contains(">Cancelada por</dt>")
                && canc.contains("Ada Prueba")
                && canc.contains("por baja del legajo")
        );
        let html = super::detail_tests::drawer(Ok(y), None);
        let resp = region(&html, r#"data-detalle="responsable""#).to_string();
        assert!(
            resp.contains(">Responsable de respuesta</dt>") && !resp.contains("Ada Prueba"),
            "{resp}"
        );
    }
    // Raúl's own session (inactive legajo) looking at it.
    let (st, _, txt) = det_raw(ra.clone(), appr).await;
    println!(
        "raul own detail after baja: {} {}",
        st.as_u16(),
        &txt[..txt.len().min(600)]
    );
    let (st, _, txt) = det_raw(ab.clone(), appr).await;
    println!("baja detail as other-tenant admin: {} {txt}", st.as_u16());
    assert!(txt.contains("No encontramos esa solicitud."));
}

// ------------------------------------------------------------ migration 0014

#[sqlx::test(migrations = false)]
async fn t4_probes_migration_0014_on_a_database_at_0013(pool: sqlx::PgPool) {
    let mut at13 = sqlx::migrate!("./migrations");
    at13.migrations = std::borrow::Cow::Owned(
        at13.migrations
            .iter()
            .filter(|m| m.version <= 13)
            .cloned()
            .collect(),
    );
    at13.run(&pool).await.unwrap();
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    let sql = format!(
        "INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date, status) VALUES \
           ('00000000-0000-0000-0000-0000000000e1', '{DEMO_ORG_ID}', 'Olivia', 'Owner', 'o@legacy.dev', 'Analista', '2019-03-01', 'active'), \
           ('00000000-0000-0000-0000-0000000000e2', '{DEMO_ORG_ID}', 'Bruno', 'Baja', 'b@legacy.dev', 'Analista', '2019-03-01', 'inactive'), \
           ('00000000-0000-0000-0000-0000000000e3', '{DEMO_ORG_ID}', 'Ada', 'Admin', 'a@legacy.dev', 'RRHH', '2015-03-01', 'active'); \
         INSERT INTO users (id, tenant_id, email, password_hash, role, employee_id) VALUES \
           ('00000000-0000-0000-0000-0000000000a1', '{DEMO_ORG_ID}', 'o@legacy.dev', '{hash}', 'employee', '00000000-0000-0000-0000-0000000000e1'), \
           ('00000000-0000-0000-0000-0000000000a3', '{DEMO_ORG_ID}', 'a@legacy.dev', '{hash}', 'admin', '00000000-0000-0000-0000-0000000000e3'); \
         INSERT INTO leave_requests (id, tenant_id, employee_id, leave_type_id, start_date, end_date, status, approver_id, decided_at, reason) \
         SELECT v.id::uuid, tenant_id, v.e::uuid, lt.id, v.s::date, v.s::date, v.st, v.a::uuid, v.t::timestamptz, v.r \
         FROM leave_types lt, (VALUES \
           ('00000000-0000-0000-0000-0000000000c1', '00000000-0000-0000-0000-0000000000e1', '2026-01-05', 'cancelled', '00000000-0000-0000-0000-0000000000a1', '2026-01-02 10:00:00+00', 'own'), \
           ('00000000-0000-0000-0000-0000000000c2', '00000000-0000-0000-0000-0000000000e2', '2026-02-05', 'cancelled', '00000000-0000-0000-0000-0000000000a3', '2026-01-03 11:00:00+00', 'baja'), \
           ('00000000-0000-0000-0000-0000000000c3', '00000000-0000-0000-0000-0000000000e1', '2026-03-05', 'approved', '00000000-0000-0000-0000-0000000000a3', '2026-01-04 12:00:00+00', NULL), \
           ('00000000-0000-0000-0000-0000000000c4', '00000000-0000-0000-0000-0000000000e1', '2026-04-05', 'rejected', '00000000-0000-0000-0000-0000000000a3', '2026-01-05 13:00:00+00', NULL), \
           ('00000000-0000-0000-0000-0000000000c5', '00000000-0000-0000-0000-0000000000e1', '2026-05-05', 'pending', NULL, NULL, NULL)) AS v(id, e, s, st, a, t, r) \
         WHERE lt.tenant_id = '{DEMO_ORG_ID}' AND lt.code = 'vacaciones';"
    );
    sqlx::raw_sql(&sql).execute(&pool).await.unwrap();
    let q = |s: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<String>>(s)
                .fetch_one(&pool)
                .await
                .unwrap()
                .unwrap_or_default()
        }
    };
    let req_before =
        q("SELECT string_agg(row_to_json(lr)::text, '\n' ORDER BY id) FROM leave_requests lr")
            .await;
    let emp_before =
        q("SELECT md5(string_agg(to_jsonb(e)::text, '|' ORDER BY id)) FROM employees e").await;
    let nc_before = q("SELECT md5(string_agg(to_jsonb(lr)::text, '|' ORDER BY id)) FROM leave_requests lr WHERE status <> 'cancelled'").await;
    let c_before = q("SELECT md5(string_agg((to_jsonb(lr) - 'approver_id' - 'decided_at')::text, '|' ORDER BY id)) FROM leave_requests lr WHERE status = 'cancelled'").await;
    let n_before = q("SELECT COUNT(*)::text FROM leave_requests").await;

    let full = sqlx::migrate!("./migrations");
    full.run(&pool).await.unwrap();
    let applied = q("SELECT string_agg(version::text, ',' ORDER BY version) FROM _sqlx_migrations WHERE success").await;
    println!("applied: {applied}");
    // 0015 (company time zone) and 0016 (leave policies) follow 0014 in
    // the full run (and the later ones after them).
    assert!(applied.contains(",13,14,15,16"), "{applied}");

    let req_after_old_cols = q("SELECT string_agg((to_jsonb(lr) - 'cancelled_by' - 'cancelled_at')::text, '\n' ORDER BY id) FROM leave_requests lr").await;
    let trails = q("SELECT string_agg(concat_ws(' ', id, status, approver_id, decided_at, cancelled_by, cancelled_at), '\n' ORDER BY id) FROM leave_requests").await;
    // 0039 (S1 of `usuarios-roles-ajustes`) runs in the full run too: it
    // dates the legajo's status (`status_changed_at`, its creation for
    // every existing row, checked below), so that column is left out.
    // 0041 (S5 of `usuarios-roles-ajustes`) too: it links each legajo to
    // the position of its text (`position_id`, checked below; the text is
    // in the fingerprint), so that column is left out. 0046 (S3 of
    // `segmentacion`) does the same with the sede (`location_id`).
    let emp_after = q("SELECT md5(string_agg((to_jsonb(e) - 'opening_leave_days' - 'status_changed_at' - 'position_id' - 'location_id')::text, '|' ORDER BY id)) FROM employees e").await;
    let dated = q("SELECT bool_and(status_changed_at = created_at)::text FROM employees").await;
    assert_eq!(
        dated, "true",
        "0039 dates each status at the legajo's creation"
    );
    let linked = q("SELECT bool_and(COALESCE(p.name = e.position AND p.tenant_id = e.tenant_id, false))::text FROM employees e LEFT JOIN positions p ON p.id = e.position_id").await;
    assert_eq!(
        linked, "true",
        "0041 links each legajo to the position named as its text"
    );
    let linked = q("SELECT bool_and(l.name IS NOT DISTINCT FROM e.location AND (e.location IS NULL OR l.tenant_id = e.tenant_id))::text FROM employees e LEFT JOIN locations l ON l.id = e.location_id").await;
    assert_eq!(
        linked, "true",
        "0046 links each legajo to the sede named as its text"
    );
    let openings =
        q("SELECT string_agg(opening_leave_days::text, ',' ORDER BY id) FROM employees").await;
    let n_after = q("SELECT COUNT(*)::text FROM leave_requests").await;
    println!("before:\n{req_before}\nafter (old cols):\n{req_after_old_cols}\ntrails:\n{trails}\nopenings {openings} count {n_before}->{n_after}");
    assert_eq!(n_before, n_after);
    assert_eq!(openings, "0,0,0");
    println!("employees md5 before {emp_before} / after (old columns) {emp_after}");
    assert_eq!(emp_before, emp_after);
    let t = |id: &str| {
        let pool = pool.clone();
        let id = id.to_string();
        async move {
            sqlx::query_as::<_, (String, Option<Uuid>, Option<String>, Option<Uuid>, Option<String>)>(
            "SELECT status, approver_id, decided_at::text, cancelled_by, cancelled_at::text FROM leave_requests WHERE id = $1::uuid")
            .bind(id).fetch_one(&pool).await.unwrap()
        }
    };
    let a1 = Uuid::parse_str("00000000-0000-0000-0000-0000000000a1").unwrap();
    let a3 = Uuid::parse_str("00000000-0000-0000-0000-0000000000a3").unwrap();
    assert_eq!(
        t("00000000-0000-0000-0000-0000000000c1").await,
        (
            "cancelled".into(),
            None,
            None,
            Some(a1),
            Some("2026-01-02 10:00:00+00".into())
        )
    );
    assert_eq!(
        t("00000000-0000-0000-0000-0000000000c2").await,
        (
            "cancelled".into(),
            None,
            None,
            Some(a3),
            Some("2026-01-03 11:00:00+00".into())
        )
    );
    assert_eq!(
        t("00000000-0000-0000-0000-0000000000c3").await,
        (
            "approved".into(),
            Some(a3),
            Some("2026-01-04 12:00:00+00".into()),
            None,
            None
        )
    );
    assert_eq!(
        t("00000000-0000-0000-0000-0000000000c4").await,
        (
            "rejected".into(),
            Some(a3),
            Some("2026-01-05 13:00:00+00".into()),
            None,
            None
        )
    );
    assert_eq!(
        t("00000000-0000-0000-0000-0000000000c5").await,
        ("pending".into(), None, None, None, None)
    );
    // Non-cancelled rows byte-identical in their old columns.
    // 0019 (S9 of `politicas-empresa`), 0020 (S3 of `vacaciones-cierre`)
    // and 0022 (S4, S5 of `vacaciones-cierre`) run in the full run too:
    // their exception, author, rejection and annulment columns are left
    // out, and so are 0026's `hours` and 0030's `bank_minutes_consumed`.
    let nc_after = q("SELECT md5(string_agg((to_jsonb(lr) - 'cancelled_by' - 'cancelled_at' - 'exception_reason' - 'exception_by' - 'exception_at' - 'created_by' - 'rejection_reason' - 'annulled_by' - 'annulled_at' - 'annulment_reason' - 'hours' - 'bank_minutes_consumed')::text, '|' ORDER BY id)) FROM leave_requests lr WHERE status <> 'cancelled'").await;
    let c_after = q("SELECT md5(string_agg((to_jsonb(lr) - 'approver_id' - 'decided_at' - 'cancelled_by' - 'cancelled_at' - 'exception_reason' - 'exception_by' - 'exception_at' - 'created_by' - 'rejection_reason' - 'annulled_by' - 'annulled_at' - 'annulment_reason' - 'hours' - 'bank_minutes_consumed')::text, '|' ORDER BY id)) FROM leave_requests lr WHERE status = 'cancelled'").await;
    println!("non-cancelled md5 before {nc_before} after {nc_after}; cancelled other cols before {c_before} after {c_after}");
    assert_eq!(nc_before, nc_after);
    assert_eq!(c_before, c_after);
    // CHECK.
    let neg = sqlx::query("UPDATE employees SET opening_leave_days = -1 WHERE id = '00000000-0000-0000-0000-0000000000e1'").execute(&pool).await;
    println!(
        "negative opening: {:?}",
        neg.as_ref().err().map(|e| e.to_string())
    );
    assert!(neg.is_err());
    // Interaction: the details of the migrated cancellations.
    let app = app(pool.clone());
    let o = login(&app, "o@legacy.dev").await;
    let a = login(&app, "a@legacy.dev").await;
    for (who, s, id) in [
        ("owner", &o, "00000000-0000-0000-0000-0000000000c1"),
        ("admin", &a, "00000000-0000-0000-0000-0000000000c1"),
        ("admin", &a, "00000000-0000-0000-0000-0000000000c2"),
    ] {
        let x: RequestDetail =
            ok_json(&app, LeaveRequestDetail::PATH, &form_body(&[("id", id)]), s).await;
        println!(
            "migrated {id} as {who}: responder {:?} cancellation {:?}",
            x.responder, x.cancellation
        );
        assert_ne!(x.responder, "Ada Admin", "{id}");
    }
}

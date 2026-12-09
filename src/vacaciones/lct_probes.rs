//! Verifier probes for `odd/tasks/vacaciones-periodo-lct.md` T1 (S1–S4),
//! through the HTTP server fns with real sessions and the rendered pages.
//! Every date is built from `period()` (the period in force on the
//! server's date), so the expectations hold whatever today is.

use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::data::{LeaveBalance, LeaveBalancesInPeriod, MyBalances, MyLeaveBalances};
use super::detail::{LeaveRequestDetail, RequestDetail};
use super::format::{carried_line, request_summary_in, type_option_in};
use super::gestion_tests::team;
use super::period_estimate::PeriodBalances;
use super::request::{RequestDrawer, RequestForm};
use super::team::{TeamBalances, TeamLeaveBalances};
use super::tests::{app, form_body, login, org_b, page, period, post, region, PASSWORD};
use crate::auth::Role;
use crate::leaves::policy::{BalanceRules, CarryOver, FirstYear};
use crate::leaves::{no_balance_later, DecideLeave, LeaveSummary, NO_BALANCE};
use crate::tenant::DEMO_ORG_ID;

/// `tenant` carries over under `rule` from long before anyone was hired
/// (a saved policy row, as the admin page writes it).
async fn set_rule(pool: &sqlx::PgPool, tenant: Uuid, rule: CarryOver) {
    let rules = BalanceRules {
        carry_over: rule,
        first_year: FirstYear::Proportional,
    };
    crate::leaves::policy_store::set_balance_rules(pool, tenant, 1900, rules).await;
}

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

/// My own Monday–Friday counter (both ends included).
fn wk(from: NaiveDate, to: NaiveDate) -> i64 {
    let mut n = 0;
    let mut x = from;
    while x <= to {
        if x.weekday().number_from_monday() <= 5 {
            n += 1;
        }
        x = x.succ_opt().unwrap();
    }
    n
}

async fn set_hire(pool: &sqlx::PgPool, emp: Uuid, hire: NaiveDate) {
    sqlx::query("UPDATE employees SET hire_date = $2 WHERE id = $1")
        .bind(emp)
        .bind(hire)
        .execute(pool)
        .await
        .unwrap();
}

/// The company joined Nexo on `day` (noon, so the date is that day in any zone near UTC-3).
async fn set_since(pool: &sqlx::PgPool, tenant: Uuid, day: NaiveDate) {
    sqlx::query("UPDATE organizations SET created_at = ($2::date + time '12:00')::timestamptz WHERE id = $1")
        .bind(tenant)
        .bind(day)
        .execute(pool)
        .await
        .unwrap();
}

async fn new_org(pool: &sqlx::PgPool, slug: &str) -> Uuid {
    let tenant: Uuid =
        sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
            .bind(slug)
            .fetch_one(pool)
            .await
            .unwrap();
    sqlx::query("INSERT INTO leave_types (tenant_id, code, name, deducts_balance) VALUES ($1, 'vacaciones', 'Vacaciones', true) ON CONFLICT DO NOTHING")
        .bind(tenant)
        .execute(pool)
        .await
        .unwrap();
    tenant
}

async fn user_in(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    role: Role,
    legajo: bool,
) -> Option<Uuid> {
    let emp = if legajo {
        Some(
            crate::employees::ssr::save(
                pool,
                tenant,
                None,
                &super::tests::employee_input("X", email),
            )
            .await
            .unwrap(),
        )
    } else {
        None
    };
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query("INSERT INTO users (tenant_id, email, password_hash, role, employee_id) VALUES ($1,$2,$3,$4,$5)")
        .bind(tenant)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(emp)
        .execute(pool)
        .await
        .unwrap();
    emp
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

async fn bal_raw(app: &axum::Router, s: Option<&str>, who: &str, p: &str) -> (StatusCode, String) {
    let body = form_body(&[("employee_id", who), ("period", p)]);
    let (st, _, t) = post(app, LeaveBalancesInPeriod::PATH, &body, s).await;
    (st, t)
}

async fn bal(app: &axum::Router, s: &str, who: &str, p: i32) -> MyBalances {
    let (st, t) = bal_raw(app, Some(s), who, &p.to_string()).await;
    assert_eq!(st, StatusCode::OK, "{t}");
    leptos::serde_json::from_str(&t).unwrap()
}

fn vac(b: &MyBalances) -> LeaveBalance {
    b.balances
        .iter()
        .find(|x| x.code == "vacaciones")
        .unwrap()
        .clone()
}

/// (base, carried, total, used, pending, remaining, carried_left, older)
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
        ("reason", "Motivo de prueba"),
    ]);
    let (st, _, t) = post(app, DecideLeave::PATH, &body, Some(s)).await;
    (st, t)
}

async fn approve(app: &axum::Router, s: &str, id: Uuid) {
    let (st, t) = decide(app, s, id, true).await;
    assert_eq!(st, StatusCode::OK, "approve {id}: {t}");
}

async fn snapshot(pool: &sqlx::PgPool) -> String {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT md5(string_agg(row_to_json(lr)::text, '|' ORDER BY id)) FROM leave_requests lr",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .unwrap_or_default()
}

async fn status_of(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

// ---------------------------------------------------------------- S2

#[sqlx::test(migrations = "./migrations")]
async fn probe_s2_entitlement_by_seniority(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let s = login(&app, "rita@nexo.test").await;
    let p = period();
    let dec31 = d(p, 12, 31);
    let year_wk = wk(d(p, 1, 1), dec31);
    // First hire date in year P with fewer than half the weekdays left.
    let mut below = d(p, 1, 1);
    while 2 * wk(below, dec31) >= year_wk {
        below = below.succ_opt().unwrap();
    }
    let last_full = below.pred_opt().unwrap();
    let cases: Vec<(&str, NaiveDate, i64)> = vec![
        ("exactly 5y at Dec31", d(p - 5, 12, 31), 14),
        ("5y + 1 day", d(p - 5, 12, 30), 21),
        ("exactly 10y", d(p - 10, 12, 31), 21),
        ("10y + 1 day", d(p - 10, 12, 30), 28),
        ("exactly 20y", d(p - 20, 12, 31), 28),
        ("20y + 1 day", d(p - 20, 12, 30), 35),
        ("hired Jan 1 of P", d(p, 1, 1), 14),
        ("last hire date with >= half weekdays", last_full, 14),
        (
            "first hire date with < half weekdays",
            below,
            wk(below, dec31) / 20,
        ),
        ("hired Sep 1 of P", d(p, 9, 1), wk(d(p, 9, 1), dec31) / 20),
        ("hired Dec 1 of P", d(p, 12, 1), wk(d(p, 12, 1), dec31) / 20),
        ("hired Jan 1 of P+1", d(p + 1, 1, 1), 0),
        ("hired Sep 30 of P+1", d(p + 1, 9, 30), 0),
    ];
    let mut out = Vec::new();
    let mut bad = Vec::new();
    for (label, hire, want) in cases {
        set_hire(&pool, t.rita, hire).await;
        let v = vac(&bal(&app, &s, "", p).await);
        let line = format!("S2 P={p} {label}: hire {hire} expected base {want}, got base {} total {} remaining {:?}", v.base_days, v.total_days, v.remaining_days);
        if v.base_days != want || v.total_days != want {
            bad.push(line.clone());
        }
        out.push(line);
    }
    // RR.HH.'s row replaces only the base days of its period.
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await;
    sqlx::query(
        "INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) VALUES ($1,$2,$3,9)",
    )
    .bind(DEMO_ORG_ID)
    .bind(t.rita)
    .bind(p)
    .execute(&pool)
    .await
    .unwrap();
    let now = vac(&bal(&app, &s, "", p).await);
    let next = vac(&bal(&app, &s, "", p + 1).await);
    let prev = vac(&bal(&app, &s, "", p - 1).await);
    let line = format!(
        "S2 override P=9: P {:?}; P+1 {:?}; P-1 {:?}",
        nums(&now),
        nums(&next),
        nums(&prev)
    );
    // company joined in P: P+1 carries P's 9 unused.
    if (
        now.base_days,
        next.base_days,
        next.carried_days,
        prev.base_days,
    ) != (9, 14, 9, 14)
    {
        bad.push(line.clone());
    }
    out.push(line);
    println!("{}", out.join("\n"));
    assert!(bad.is_empty(), "{bad:#?}");
}

// ---------------------------------------------------------------- S1

#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_period_of_start(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await; // 14 in P-1, P, P+1
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let feb_prev = create(&pool, &app, &r, d(p, 2, 10), d(p, 2, 11)).await; // 2 days -> P-1
    let sep30 = create(&pool, &app, &r, d(p + 1, 9, 30), d(p + 1, 10, 2)).await; // 3 -> P
                                                                                 // The day after Sep 30's request ends: never a shared day (S1 of
                                                                                 // `vacaciones-cierre`).
    let oct1 = create(&pool, &app, &r, d(p + 1, 10, 3), d(p + 1, 10, 4)).await; // 2 -> P+1
    let xmas = create(&pool, &app, &r, d(p, 12, 28), d(p + 1, 1, 3)).await; // 7 -> P
    let feb = create(&pool, &app, &r, d(p + 1, 2, 10), d(p + 1, 2, 11)).await; // 2 -> P
    for id in [feb_prev, sep30, xmas, feb, oct1] {
        approve(&app, &l, id).await;
    }
    // pending: Sep 30 of P -> P-1, Oct 1 of P -> P
    create(&pool, &app, &r, d(p, 9, 30), d(p, 9, 30)).await;
    create(&pool, &app, &r, d(p, 10, 1), d(p, 10, 1)).await;
    let got = |b: MyBalances| (b.period, b.period_end, nums(&vac(&b)));
    let prev = got(bal(&app, &r, "", p - 1).await);
    let now = got(bal(&app, &r, "", p).await);
    let next = got(bal(&app, &r, "", p + 1).await);
    let summary: LeaveSummary = super::tests::my_summary(&app, &r).await;
    println!(
        "S1 P-1 {prev:?}\nS1 P {now:?}\nS1 P+1 {next:?}\nS1 summary {:?} end {}",
        snums(&summary),
        summary.period_end
    );
    assert_eq!(
        prev,
        (p - 1, d(p, 9, 30), (14, 0, 14, 2, 1, 12, 0, false)),
        "P-1"
    );
    assert_eq!(
        now,
        (p, d(p + 1, 9, 30), (14, 0, 14, 12, 1, 2, 0, false)),
        "P"
    );
    assert_eq!(
        next,
        (p + 1, d(p + 2, 9, 30), (14, 2, 16, 2, 0, 14, 0, false)),
        "P+1"
    );
    assert_eq!((summary.period, summary.period_end), (p, d(p + 1, 9, 30)));
    assert_eq!(snums(&summary), (14, 0, 14, 12, 1, 2, 0, false));
}

// ---------------------------------------------------------------- S3

#[sqlx::test(migrations = "./migrations")]
async fn probe_s3_reference_case_and_accumulation(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let mut out = Vec::new();

    // Reference: company since P-1, 14 base, 8 taken in P-1 -> 6 carried, 20 total.
    set_since(&pool, DEMO_ORG_ID, d(p - 1, 10, 15)).await;
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await;
    let id = create(&pool, &app, &r, d(p - 1, 11, 2), d(p - 1, 11, 9)).await;
    approve(&app, &l, id).await;
    let now = nums(&vac(&bal(&app, &r, "", p).await));
    out.push(format!(
        "S3 reference P: {now:?} (expected (14,6,20,0,0,20,6,false))"
    ));
    assert_eq!(now, (14, 6, 20, 0, 0, 20, 6, false));
    let id = create(&pool, &app, &r, d(p, 11, 2), d(p, 11, 4)).await;
    approve(&app, &l, id).await;
    let now = nums(&vac(&bal(&app, &r, "", p).await));
    out.push(format!(
        "S3 reference after 3 in P: {now:?} (expected (14,6,20,3,0,17,3,false))"
    ));
    assert_eq!(now, (14, 6, 20, 3, 0, 17, 3, false));

    // Three periods: Raúl, company since P-3, hire Mar 1 of P-4 (14 every period).
    set_since(&pool, DEMO_ORG_ID, d(p - 3, 11, 1)).await;
    set_hire(&pool, t.raul, d(p - 4, 3, 1)).await;
    let ra = login(&app, "raul@nexo.test").await;
    let a = create(&pool, &app, &ra, d(p - 3, 11, 2), d(p - 3, 11, 5)).await; // 4 in P-3
    approve(&app, &l, a).await;
    let b = create(&pool, &app, &ra, d(p - 2, 11, 2), d(p - 2, 11, 11)).await; // 10 in P-2
    approve(&app, &l, b).await;
    let series: Vec<(i32, Nums)> = {
        let mut v = Vec::new();
        for q in (p - 4)..=(p + 1) {
            v.push((q - p, nums(&vac(&bal(&app, &ra, "", q).await))));
        }
        v
    };
    out.push(format!("S3 three periods (offset, nums): {series:?}"));
    assert_eq!(
        series,
        vec![
            (-4, (14, 0, 14, 0, 0, 14, 0, false)),
            (-3, (14, 0, 14, 4, 0, 10, 0, false)),
            (-2, (14, 10, 24, 10, 0, 14, 0, false)),
            (-1, (14, 14, 28, 0, 0, 28, 14, false)),
            (0, (14, 28, 42, 0, 0, 42, 28, true)),
            (1, (21, 42, 63, 0, 0, 63, 42, true)),
        ]
    );

    // Hired long before the tenant: Olga hired P-10, company since P (today).
    set_since(&pool, DEMO_ORG_ID, d(p, 10, 2)).await;
    set_hire(&pool, t.olga, d(p - 10, 3, 1)).await;
    let o = login(&app, "olga@nexo.test").await;
    let olga: Vec<(i32, Nums)> = {
        let mut v = Vec::new();
        for q in [p - 2, p - 1, p] {
            v.push((q - p, nums(&vac(&bal(&app, &o, "", q).await))));
        }
        v
    };
    out.push(format!("S3 hired before tenant: {olga:?}"));
    assert_eq!(
        olga,
        vec![
            (-2, (21, 0, 21, 0, 0, 21, 0, false)),
            (-1, (21, 0, 21, 0, 0, 21, 0, false)),
            (0, (28, 0, 28, 0, 0, 28, 0, false))
        ]
    );

    // Hire after the company start: company since P-3, Lidia hired Mar 1 of P-1 (period P-2).
    set_since(&pool, DEMO_ORG_ID, d(p - 3, 11, 1)).await;
    set_hire(&pool, t.lidia, d(p - 1, 3, 1)).await;
    let li: Vec<(i32, Nums)> = {
        let mut v = Vec::new();
        for q in [p - 2, p - 1, p] {
            v.push((q - p, nums(&vac(&bal(&app, &l, "", q).await))));
        }
        v
    };
    out.push(format!("S3 hired after company start: {li:?}"));
    assert_eq!(
        li,
        vec![
            (-2, (0, 0, 0, 0, 0, 0, 0, false)),
            (-1, (14, 0, 14, 0, 0, 14, 0, false)),
            (0, (14, 14, 28, 0, 0, 28, 14, false))
        ]
    );
    println!("{}", out.join("\n"));
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_s3_third_and_none_via_saved_rules(pool: sqlx::PgPool) {
    let app = app(pool.clone());
    let p = period();
    let mut out = Vec::new();
    // Third: company since P-3, hire Mar 1 of P-4.
    let tb = new_org(&pool, "org-third").await;
    set_rule(&pool, tb, CarryOver::Third).await;
    set_since(&pool, tb, d(p - 3, 11, 1)).await;
    let e = user_in(&pool, tb, "e@third.test", Role::Employee, true)
        .await
        .unwrap();
    user_in(&pool, tb, "a@third.test", Role::Admin, false).await;
    set_hire(&pool, e, d(p - 4, 3, 1)).await;
    let es = login(&app, "e@third.test").await;
    let ad = login(&app, "a@third.test").await;
    let x = create(&pool, &app, &es, d(p - 1, 11, 2), d(p - 1, 11, 3)).await; // 2 in P-1
    approve(&app, &ad, x).await;
    let a1 = nums(&vac(&bal(&app, &es, "", p).await));
    out.push(format!(
        "Third, P-1 used 2: P {a1:?} expected carried 4 (=min(14/3, 12)), not chained"
    ));
    sqlx::query(
        "INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) VALUES ($1,$2,$3,10)",
    )
    .bind(tb)
    .bind(e)
    .bind(p - 1)
    .execute(&pool)
    .await
    .unwrap();
    let a2 = nums(&vac(&bal(&app, &es, "", p).await));
    out.push(format!(
        "Third, base(P-1)=10 used 2: P {a2:?} expected carried 3"
    ));
    let y = create(&pool, &app, &es, d(p - 1, 12, 2), d(p - 1, 12, 9)).await; // 8 more in P-1 -> 10 used
    approve(&app, &ad, y).await;
    let a3 = nums(&vac(&bal(&app, &es, "", p).await));
    out.push(format!(
        "Third, base(P-1)=10 used 10: P {a3:?} expected carried 0"
    ));

    // Third, hired long before the tenant, company since P.
    let tc = new_org(&pool, "org-third-new").await;
    set_rule(&pool, tc, CarryOver::Third).await;
    set_since(&pool, tc, d(p, 10, 2)).await;
    let f = user_in(&pool, tc, "f@thirdnew.test", Role::Employee, true)
        .await
        .unwrap();
    set_hire(&pool, f, d(p - 10, 3, 1)).await;
    let fs = login(&app, "f@thirdnew.test").await;
    let c1 = nums(&vac(&bal(&app, &fs, "", p).await));
    out.push(format!(
        "Third, hired P-10, company since P: P {c1:?} (All would carry 0)"
    ));

    // None.
    let tn = new_org(&pool, "org-none").await;
    set_rule(&pool, tn, CarryOver::None).await;
    set_since(&pool, tn, d(p - 3, 11, 1)).await;
    let g = user_in(&pool, tn, "g@none.test", Role::Employee, true)
        .await
        .unwrap();
    set_hire(&pool, g, d(p - 4, 3, 1)).await;
    let gs = login(&app, "g@none.test").await;
    let n1 = nums(&vac(&bal(&app, &gs, "", p).await));
    out.push(format!("None: P {n1:?} expected carried 0"));
    println!("{}", out.join("\n"));
    assert_eq!(a1, (14, 4, 18, 0, 0, 18, 4, false));
    assert_eq!(a2, (14, 3, 17, 0, 0, 17, 3, false));
    assert_eq!(a3.1, 0);
    assert_eq!(n1, (14, 0, 14, 0, 0, 14, 0, false));
    let _ = org_b;
}

// ---------------------------------------------------------------- approval integrity

#[sqlx::test(migrations = "./migrations")]
async fn probe_approval_integrity(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await;
    set_hire(&pool, t.raul, d(p - 3, 3, 1)).await;
    let r = login(&app, "rita@nexo.test").await;
    let ra = login(&app, "raul@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;

    // Own period does not fit: 10 approved + 5 > 14.
    let a = create(&pool, &app, &r, d(p, 11, 2), d(p, 11, 11)).await;
    approve(&app, &l, a).await;
    let b = create(&pool, &app, &r, d(p, 12, 1), d(p, 12, 5)).await;
    let before = snapshot(&pool).await;
    let (st, body) = decide(&app, &l, b, true).await;
    println!("own period short: {} {}", st.as_u16(), body);
    assert!(body.contains(NO_BALANCE), "{body}");
    assert_eq!(snapshot(&pool).await, before);
    assert_eq!(status_of(&pool, b).await, "pending");

    // Later period overdrawn: Raúl, P+1 has 20 approved (14 + 14 carried = 28).
    let n = create(&pool, &app, &ra, d(p + 1, 10, 5), d(p + 1, 10, 24)).await;
    approve(&app, &l, n).await;
    let ten = create(&pool, &app, &ra, d(p, 11, 2), d(p, 11, 11)).await;
    let before = snapshot(&pool).await;
    let (st, body) = decide(&app, &l, ten, true).await;
    println!("later period short: {} {}", st.as_u16(), body);
    assert!(body.contains(&no_balance_later(p + 1)), "{body}");
    assert_eq!(snapshot(&pool).await, before);
    let eight = create(&pool, &app, &ra, d(p, 12, 1), d(p, 12, 8)).await;
    approve(&app, &l, eight).await;
    let nb = nums(&vac(&bal(&app, &ra, "", p + 1).await));
    let nowb = nums(&vac(&bal(&app, &ra, "", p).await));
    println!("after 8 in P: P {nowb:?} P+1 {nb:?}");
    assert_eq!(nowb, (14, 0, 14, 8, 10, 6, 0, false));
    assert_eq!(nb, (14, 6, 20, 20, 0, 0, 0, false));
    // Rejecting the 10-day one is still allowed.
    let (st, _) = decide(&app, &l, ten, false).await;
    assert_eq!(st, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_pending_later_does_not_block(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await;
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    create(&pool, &app, &r, d(p + 1, 10, 5), d(p + 2, 1, 1)).await; // big pending in P+1
    let a = create(&pool, &app, &r, d(p, 11, 2), d(p, 11, 15)).await; // 14 in P
    let (st, body) = decide(&app, &l, a, true).await;
    println!("pending later: {} {}", st.as_u16(), body);
    assert_eq!(st, StatusCode::OK, "{body}");
}

async fn race_two(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    s1: &str,
    s2: &str,
    x: Uuid,
    y: Uuid,
) -> Vec<String> {
    let (a, b) = crate::leaves::tests::race_behind_row_locks(
        pool,
        "leave_requests",
        &[x, y],
        decide(app, s1, x, true),
        decide(app, s2, y, true),
    )
    .await;
    vec![
        format!("{} {}", a.0.as_u16(), a.1),
        format!("{} {}", b.0.as_u16(), b.1),
    ]
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_concurrent_approvals_across_periods(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await;
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let ad = login(&app, "admin@nexo.test").await;
    // Each fits alone; together P+1 (14 + carry) cannot hold 20 after 10 in P.
    let next = create(&pool, &app, &r, d(p + 1, 10, 5), d(p + 1, 10, 24)).await; // 20 in P+1
    let now = create(&pool, &app, &r, d(p, 11, 2), d(p, 11, 11)).await; // 10 in P
    let outs = race_two(&pool, &app, &l, &ad, next, now).await;
    println!("cross-period race: {outs:?}");
    let oks = outs.iter().filter(|o| o.starts_with("200")).count();
    assert_eq!(oks, 1, "{outs:?}");
    for q in [p, p + 1] {
        let v = vac(&bal(&app, &r, "", q).await);
        println!("after race P{:+}: {:?}", q - p, nums(&v));
        assert!(v.remaining_days.unwrap() >= 0);
    }
    // Same period race.
    set_hire(&pool, t.raul, d(p - 3, 3, 1)).await;
    let ra = login(&app, "raul@nexo.test").await;
    let x = create(&pool, &app, &ra, d(p, 11, 2), d(p, 11, 11)).await;
    let y = create(&pool, &app, &ra, d(p + 1, 2, 2), d(p + 1, 2, 11)).await;
    let outs = race_two(&pool, &app, &l, &ad, x, y).await;
    println!("same-period race: {outs:?}");
    assert_eq!(
        outs.iter().filter(|o| o.starts_with("200")).count(),
        1,
        "{outs:?}"
    );
    let v = vac(&bal(&app, &ra, "", p).await);
    assert_eq!(nums(&v).5, 4);
}

// ---------------------------------------------------------------- consumers

#[sqlx::test(migrations = "./migrations")]
async fn probe_consumers_agree(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    set_since(&pool, DEMO_ORG_ID, d(p - 1, 10, 15)).await;
    set_hire(&pool, t.rita, d(p - 3, 3, 1)).await;
    let r = login(&app, "rita@nexo.test").await;
    let l = login(&app, "lidia@nexo.test").await;
    let ad = login(&app, "admin@nexo.test").await;
    let old = create(&pool, &app, &r, d(p - 1, 11, 2), d(p - 1, 11, 9)).await; // 8 in P-1
    approve(&app, &l, old).await;
    let in_p = create(&pool, &app, &r, d(p, 12, 1), d(p, 12, 3)).await; // 3 pending in P
    let in_next = create(&pool, &app, &r, d(p + 1, 10, 4), d(p + 1, 10, 8)).await; // 5 pending in P+1
    let want_p: Nums = (14, 6, 20, 0, 3, 20, 6, false);
    let want_n: Nums = (14, 20, 34, 0, 5, 34, 20, true);

    let summary: LeaveSummary = super::tests::my_summary(&app, &r).await;
    let mine: MyBalances = ok_json(&app, MyLeaveBalances::PATH, "", &r).await;
    let own_p = bal(&app, &r, "", p).await;
    let own_n = bal(&app, &r, "", p + 1).await;
    let lead_p = bal(&app, &l, &t.rita.to_string(), p).await;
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
    let d_own = det(r.clone(), in_p).await;
    let rows = vec![
        ("summary of Mis saldos", snums(&summary)),
        ("my_leave_balances", nums(&vac(&mine))),
        ("leave_balances_in_period own P", nums(&vac(&own_p))),
        ("leave_balances_in_period leader P", nums(&vac(&lead_p))),
        ("team_leave_balances", nums(&team_v)),
        ("detail leader P", snums(d_l_p.balance.as_ref().unwrap())),
        ("detail admin P", snums(d_a_p.balance.as_ref().unwrap())),
    ];
    for (k, v) in &rows {
        println!("consumer {k}: {v:?}");
    }
    println!(
        "consumer own P+1: {:?}; detail leader P+1: {:?}",
        nums(&vac(&own_n)),
        snums(d_l_n.balance.as_ref().unwrap())
    );
    println!("own detail balance: {:?}", d_own.balance);
    for (k, v) in &rows {
        assert_eq!(*v, want_p, "{k}");
    }
    assert_eq!(nums(&vac(&own_n)), want_n);
    assert_eq!(snums(d_l_n.balance.as_ref().unwrap()), want_n);
    assert_eq!(
        (
            d_l_n.balance.as_ref().unwrap().period,
            d_l_n.balance.as_ref().unwrap().period_end
        ),
        (p + 1, d(p + 2, 9, 30))
    );
    assert!(d_own.balance.is_none());
    assert_eq!(
        (
            mine.period,
            mine.period_end,
            team_b.period,
            team_b.period_end
        ),
        (p, d(p + 1, 9, 30), p, d(p + 1, 9, 30))
    );

    // Rendered "Mis vacaciones".
    let line = format!("Período {p} · hasta el 30 sep {}", p + 1);
    let (_, html) = page(&app, "/panel/vacaciones", &r).await;
    let card = region(&html, r#"data-balance="vacaciones""#);
    println!(
        "card: {}",
        card.chars()
            .filter(|c| *c != '\n')
            .collect::<String>()
            .chars()
            .take(3000)
            .collect::<String>()
    );
    assert!(card.contains(">20</b>"), "card total");
    assert!(card.contains(">6 del período anterior</p>"), "carried line");
    assert!(card.contains(&format!(">{line}</p>")), "period line");
    assert!(card.contains(&format!("Descuenta de tu saldo del período {p}: 14 días más 6 que no usaste antes. Usaste 0 días y tenés 3 días en trámite.")), "rules");

    // Gestión → Saldos.
    let (_, html) = page(&app, "/panel/aprobaciones?tab=saldos", &l).await;
    let row = region(&html, &format!(r#"data-row-key="{}-vacaciones""#, t.rita));
    println!("saldos row: {row}");
    assert!(row.contains(">20 días<"), "saldos available");
    assert!(row.contains(">6 del período anterior<"), "saldos carried");
    assert!(row.contains(">3 días<"), "saldos pending");
    assert!(html.contains(&line), "saldos period line");

    // The drawer with the real data (period in force, then P+1 from the endpoint).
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
    let html = drawer(
        mine.clone(),
        d(p, 12, 1).to_string(),
        d(p, 12, 3).to_string(),
        None,
    );
    assert!(
        html.contains(">Vacaciones · 20 días disponibles</option>"),
        "drawer option P"
    );
    assert!(
        html.contains("El saldo restante será de 17 días"),
        "drawer summary P"
    );
    let html = drawer(
        mine.clone(),
        d(p + 1, 10, 4).to_string(),
        d(p + 1, 10, 8).to_string(),
        Some((p + 1, own_n.balances.clone())),
    );
    let opt = format!(
        ">Vacaciones · 34 días disponibles del período {}</option>",
        p + 1
    );
    assert!(html.contains(&opt), "drawer option P+1");
    assert!(
        html.contains(&format!(
            "El saldo restante del período {} será de 29 días",
            p + 1
        )),
        "drawer summary P+1"
    );
    // pure helpers agree too
    assert_eq!(
        type_option_in(&vac(&mine), None),
        "Vacaciones · 20 días disponibles"
    );
    assert!(request_summary_in(
        Some(&vac(&own_n)),
        &d(p + 1, 10, 4).to_string(),
        &d(p + 1, 10, 8).to_string(),
        Some(p + 1)
    )
    .unwrap()
    .detail
    .starts_with(&format!(
        "El saldo restante del período {} será de 29 días",
        p + 1
    )));
    assert_eq!(carried_line(20, true), "20 de períodos anteriores");
}

// ---------------------------------------------------------------- endpoint authorization

#[sqlx::test(migrations = "./migrations")]
async fn probe_period_endpoint_authorization(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let p = period();
    let (tb, _, _) = org_b(&pool).await;
    user_in(&pool, tb, "adminb@orgb.test", Role::Admin, true).await;
    let rita = t.rita.to_string();
    let ghost = Uuid::new_v4().to_string();
    let mut sessions = vec![("signed-out", None)];
    for (k, e) in [
        ("rita", "rita@nexo.test"),
        ("raul(colleague)", "raul@nexo.test"),
        ("otto(other leader)", "otto@nexo.test"),
        ("lidia(leader)", "lidia@nexo.test"),
        ("admin", "admin@nexo.test"),
        ("adminb(other tenant)", "adminb@orgb.test"),
    ] {
        sessions.push((k, Some(login(&app, e).await)));
    }
    let ps = p.to_string();
    let login_required = "ServerError|Necesitás iniciar sesión.";
    let denied = "ServerError|No tenés permisos para esta acción.";
    let invalid = "ServerError|Período inválido.";
    let session = |key: &str| {
        sessions
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, s)| s.clone())
            .unwrap()
    };
    // The answer is a period's balances for `period` (HTTP 200).
    let allowed = |k: &str, label: &str, st: StatusCode, body: &str, period: i32| {
        assert_eq!(st, StatusCode::OK, "{k} / {label}: {body}");
        let data: MyBalances = leptos::serde_json::from_str(body).unwrap();
        assert_eq!(data.period, period, "{k} / {label}");
    };
    // Signed out: the login message, whatever the id.
    for who in ["", &rita, &ghost] {
        let (st, body) = bal_raw(&app, None, who, &ps).await;
        assert_eq!(
            (st, body.as_str()),
            (StatusCode::INTERNAL_SERVER_ERROR, login_required),
            "signed-out / {who:?}"
        );
    }
    // A colleague, the leader of another team and another tenant's
    // admin: the same permission message for a real id and an unknown
    // one; each still gets their own balances.
    for k in [
        "raul(colleague)",
        "otto(other leader)",
        "adminb(other tenant)",
    ] {
        let s = session(k);
        for (label, who) in [("rita id", &rita), ("unknown id", &ghost)] {
            let (st, body) = bal_raw(&app, Some(&s), who, &ps).await;
            assert_eq!(
                (st, body.as_str()),
                (StatusCode::INTERNAL_SERVER_ERROR, denied),
                "{k} / {label}"
            );
        }
        let (st, body) = bal_raw(&app, Some(&s), "", &ps).await;
        allowed(k, "own ''", st, &body, p);
    }
    // Rita's leader and an admin of her tenant may ask for her; nobody
    // for an unknown id.
    for k in ["lidia(leader)", "admin", "rita"] {
        let s = session(k);
        let (st, body) = bal_raw(&app, Some(&s), &rita, &ps).await;
        allowed(k, "rita id", st, &body, p);
        let (st, body) = bal_raw(&app, Some(&s), &ghost, &ps).await;
        assert_eq!(
            (st, body.as_str()),
            (StatusCode::INTERNAL_SERVER_ERROR, denied),
            "{k} / unknown id"
        );
    }
    // Their own explicit id is the same as asking for oneself.
    for (k, own) in [("rita", t.rita), ("lidia(leader)", t.lidia)] {
        let s = session(k);
        let (st, explicit) = bal_raw(&app, Some(&s), &own.to_string(), &ps).await;
        allowed(k, "own id", st, &explicit, p);
        let (_, implicit) = bal_raw(&app, Some(&s), "", &ps).await;
        assert_eq!(explicit, implicit, "{k}");
    }
    // The period: P±50 accepted, P±51 and malformed values invalid.
    let r = session("rita");
    for q in [p - 50, p + 50] {
        let (st, body) = bal_raw(&app, Some(&r), "", &q.to_string()).await;
        allowed("rita", &format!("P{:+}", q - p), st, &body, q);
    }
    let out_of_range = [(p - 51).to_string(), (p + 51).to_string()];
    let malformed = ["abc", "", "99999999999", "-2147483648"].map(String::from);
    for q in out_of_range.iter().chain(&malformed) {
        let (st, body) = bal_raw(&app, Some(&r), "", q).await;
        assert_eq!(
            (st, body.as_str()),
            (StatusCode::INTERNAL_SERVER_ERROR, invalid),
            "period {q:?}"
        );
    }
    let _ = t.olga;
}

//! Verifier probes for S8 (calendars, holidays change nothing) and S9
//! (RR.HH. exception) of `odd/tasks/politicas-empresa.md`, through the real
//! router (adopted from the independent verification of T3/T4).
//! Independent of the writer's tests; dates are relative to today except
//! the national catalog checks.

use axum::http::StatusCode;
use chrono::{Datelike, Days, NaiveDate, Weekday};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::absences::{AreaAbsences, TeamAbsenceCalendar};
use super::detail::LeaveRequestDetail;
use super::team::{CreateLeaveRequestFor, TeamLeaveBalances, TeamLeaveRequests, TeamRequestsCsv};
use super::tests::{app, form_body, login, org_b, page, post, region, user_with_legajo, PASSWORD};
use crate::auth::Role;
use crate::leaves::{CreateLeaveRequest, DecideLeave};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";
const NO_REASON: &str = "Escribí el motivo de la excepción.";
const TOO_LONG: &str = "El motivo de la excepción puede tener hasta 300 caracteres.";
const NOT_FOUND: &str = "No encontramos esa solicitud.";

struct P {
    ada_user: Uuid,
    ada: Uuid,
    rita: Uuid,
    lidia: Uuid,
}

async fn setup(pool: &sqlx::PgPool) -> P {
    let ada = user_with_legajo(pool, "ada@nexo.test", "Ada", Role::Admin).await;
    let lidia = user_with_legajo(pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    let rita = user_with_legajo(pool, "rita@nexo.test", "Rita", Role::Employee).await;
    user_with_legajo(pool, "pablo@nexo.test", "Pablo", Role::Employee).await;
    user_with_legajo(pool, "leo@nexo.test", "Leo", Role::Leader).await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(lidia)
        .bind(rita)
        .execute(pool)
        .await
        .unwrap();
    let ada_user = sqlx::query_scalar("SELECT id FROM users WHERE email = 'ada@nexo.test'")
        .fetch_one(pool)
        .await
        .unwrap();
    P {
        ada_user,
        ada,
        rita,
        lidia,
    }
}

/// Org B with an admin (no legajo) and an employee; returns (tenant, employee).
async fn org_b_admin(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    let (tenant, ..) = org_b(pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, 'boss@b.test', $2, 'admin')",
    )
    .bind(tenant)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    let bruno: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'B', 'bruno@b.test', 'Analista', '2015-01-05') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    (tenant, bruno)
}

fn first_weekday_from(from: NaiveDate, wd: Weekday) -> NaiveDate {
    let mut d = from;
    while d.weekday() != wd {
        d = d.succ_opt().unwrap();
    }
    d
}

fn today() -> NaiveDate {
    crate::leaves::clock_tests::demo_today()
}

fn behalf(emp: Uuid, code: &str, start: NaiveDate, days: u64, reason: Option<&str>) -> String {
    let (e, s, t) = (
        emp.to_string(),
        start.to_string(),
        (start + Days::new(days - 1)).to_string(),
    );
    let mut pairs = vec![
        ("employee_id", e.as_str()),
        ("input[leave_type_code]", code),
        ("input[start_date]", s.as_str()),
        ("input[end_date]", t.as_str()),
    ];
    if let Some(r) = reason {
        pairs.push(("exception_reason", r));
    }
    form_body(&pairs)
}

fn own(code: &str, start: NaiveDate, days: u64, reason: Option<&str>) -> String {
    let (s, t) = (start.to_string(), (start + Days::new(days - 1)).to_string());
    let mut pairs = vec![
        ("input[leave_type_code]", code),
        ("input[start_date]", s.as_str()),
        ("input[end_date]", t.as_str()),
    ];
    if let Some(r) = reason {
        pairs.push(("exception_reason", r));
    }
    form_body(&pairs)
}

async fn snapshot(pool: &sqlx::PgPool) -> String {
    sqlx::query_scalar(
        "SELECT COALESCE(md5(string_agg(to_jsonb(t)::text, '|' ORDER BY id)), '') FROM leave_requests t",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn trail(pool: &sqlx::PgPool, id: Uuid) -> (Option<String>, Option<Uuid>, bool) {
    sqlx::query_as(
        "SELECT exception_reason, exception_by, exception_at IS NOT NULL FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn set_rules(pool: &sqlx::PgPool, monday: &str) {
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level) VALUES ($1, $2) \
         ON CONFLICT (tenant_id) DO UPDATE SET monday_level = $2",
    )
    .bind(DEMO_ORG_ID)
    .bind(monday)
    .execute(pool)
    .await
    .unwrap();
}

async fn block_dates(pool: &sqlx::PgPool, from: NaiveDate, to: NaiveDate, level: &str) {
    sqlx::query(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) VALUES ($1, 'Cierre', $2, $3, $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(from)
    .bind(to)
    .bind(level)
    .execute(pool)
    .await
    .unwrap();
}

/// Expects a refusal containing `expected` with nothing written.
async fn refused(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    path: &str,
    body: &str,
    s: Option<&str>,
    expected: &str,
    label: &str,
) {
    let before = snapshot(pool).await;
    let (status, _, text) = post(app, path, body, s).await;
    println!("PROBE {label}: {status} {text}");
    assert_ne!(status, StatusCode::OK, "{label}: {text}");
    assert!(
        text.contains(expected),
        "{label}: expected {expected:?} got {text}"
    );
    assert_eq!(snapshot(pool).await, before, "{label}: nothing written");
}

async fn created(app: &axum::Router, path: &str, body: &str, s: &str, label: &str) -> Uuid {
    let (status, _, text) = post(app, path, body, Some(s)).await;
    println!("PROBE {label}: {status} {text}");
    assert_eq!(status, StatusCode::OK, "{label}: {text}");
    leptos::serde_json::from_str(&text).unwrap()
}

// ---------------------------------------------------------------- S9 matrix

#[sqlx::test(migrations = "./migrations")]
async fn t34_s9_matrix(pool: sqlx::PgPool) {
    let p = setup(&pool).await;
    let (_tb, bruno) = org_b_admin(&pool).await;
    let app = app(pool.clone());
    let ada = login(&app, "ada@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let rita = login(&app, "rita@nexo.test").await;
    let boss = login(&app, "boss@b.test").await;
    let tue = first_weekday_from(today() + Days::new(45), Weekday::Tue);
    let mon = tue - Days::new(1);
    let f = CreateLeaveRequestFor::PATH;

    for case in ["rule", "date", "both"] {
        sqlx::query("DELETE FROM leave_request_rules")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM leave_blocked_dates")
            .execute(&pool)
            .await
            .unwrap();
        // start: a Tuesday when the rule should block, a Monday otherwise.
        let start = if case == "date" { mon } else { tue };
        if case != "date" {
            set_rules(&pool, "block").await;
        }
        if case != "rule" {
            block_dates(&pool, start + Days::new(1), start + Days::new(2), "block").await;
        }
        let blocked_msg = "No se puede pedir";
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, None),
            Some(&ada),
            blocked_msg,
            &format!("{case} admin no reason"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some("   ")),
            Some(&ada),
            NO_REASON,
            &format!("{case} admin blank"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some(&"x".repeat(301))),
            Some(&ada),
            TOO_LONG,
            &format!("{case} admin 301"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.ada, "vacaciones", start, 7, Some("Mío")),
            Some(&ada),
            blocked_msg,
            &format!("{case} admin own legajo"),
        )
        .await;
        refused(
            &pool,
            &app,
            CreateLeaveRequest::PATH,
            &own("vacaciones", start, 7, Some("Mío")),
            Some(&ada),
            blocked_msg,
            &format!("{case} admin own endpoint"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some("Lo autorizo")),
            Some(&lidia),
            blocked_msg,
            &format!("{case} leader"),
        )
        .await;
        refused(
            &pool,
            &app,
            CreateLeaveRequest::PATH,
            &own("vacaciones", start, 7, Some("Yo")),
            Some(&rita),
            blocked_msg,
            &format!("{case} collaborator own"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some("Yo")),
            Some(&rita),
            DENIED,
            &format!("{case} collaborator behalf"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some("Ajena")),
            Some(&boss),
            DENIED,
            &format!("{case} other-tenant admin"),
        )
        .await;
        refused(
            &pool,
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some("Anon")),
            None,
            "iniciar sesión",
            &format!("{case} signed out"),
        )
        .await;
        let id = created(
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some("  Viaje acordado \n")),
            &ada,
            &format!("{case} admin with reason"),
        )
        .await;
        assert_eq!(
            trail(&pool, id).await,
            (Some("Viaje acordado".to_owned()), Some(p.ada_user), true),
            "{case}"
        );
        // Out of the way: the next one takes the same days, and a person's
        // requests never share one (S1 of `vacaciones-cierre`).
        sqlx::query("DELETE FROM leave_requests WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        // 300 chars exactly is accepted.
        let id = created(
            &app,
            f,
            &behalf(p.rita, "vacaciones", start, 7, Some(&"y".repeat(300))),
            &ada,
            &format!("{case} admin 300"),
        )
        .await;
        assert_eq!(
            trail(&pool, id).await.0.map(|r| r.chars().count()),
            Some(300)
        );
        sqlx::query("DELETE FROM leave_requests")
            .execute(&pool)
            .await
            .unwrap();
    }
    // Other tenant admin for their own employee with a reason, nothing blocks there.
    let id = created(
        &app,
        f,
        &behalf(bruno, "vacaciones", tue, 7, Some("x")),
        &boss,
        "orgB admin own tenant nothing blocks",
    )
    .await;
    assert_eq!(trail(&pool, id).await, (None, None, false));
    // Nothing blocks: reason ignored, columns NULL (even an over-long one).
    sqlx::query("DELETE FROM leave_request_rules")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM leave_blocked_dates")
        .execute(&pool)
        .await
        .unwrap();
    let id = created(
        &app,
        f,
        &behalf(p.rita, "vacaciones", mon, 7, Some("Por las dudas")),
        &ada,
        "nothing blocks + reason",
    )
    .await;
    assert_eq!(trail(&pool, id).await, (None, None, false));
    let id = created(
        &app,
        f,
        &behalf(
            p.rita,
            "vacaciones",
            mon + Days::new(14),
            7,
            Some(&"z".repeat(400)),
        ),
        &ada,
        "nothing blocks + 400 reason",
    )
    .await;
    assert_eq!(trail(&pool, id).await, (None, None, false));
    let _ = p.lidia;
}

// ---------------------------------------------- S9 bypasses nothing else

#[sqlx::test(migrations = "./migrations")]
async fn t34_s9_bypasses_nothing_else(pool: sqlx::PgPool) {
    let p = setup(&pool).await;
    let app = app(pool.clone());
    let ada = login(&app, "ada@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let tue = first_weekday_from(today() + Days::new(45), Weekday::Tue);
    let f = CreateLeaveRequestFor::PATH;
    let decide = |id: Uuid| form_body(&[("id", &id.to_string()), ("approve", "true")]);

    // Over the balance (Rita has 14): exception created, approval refused (admin and leader).
    set_rules(&pool, "block").await;
    let id = created(
        &app,
        f,
        &behalf(p.rita, "vacaciones", tue, 30, Some("Largo")),
        &ada,
        "exception over balance",
    )
    .await;
    for s in [&ada, &lidia] {
        let (status, _, text) = post(&app, DecideLeave::PATH, &decide(id), Some(s)).await;
        println!("PROBE approve over balance: {status} {text}");
        assert_ne!(status, StatusCode::OK);
        assert!(text.contains("Saldo insuficiente"), "{text}");
    }
    let st: String = sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(st, "pending");

    // Warn level: reason ignored, warnings identical to a plain request.
    set_rules(&pool, "warn").await;
    let with = created(
        &app,
        f,
        &behalf(p.rita, "vacaciones", tue + Days::new(35), 3, Some("Motivo")),
        &ada,
        "warn + reason",
    )
    .await;
    let without = created(
        &app,
        f,
        &behalf(p.rita, "vacaciones", tue + Days::new(42), 3, None),
        &ada,
        "warn plain",
    )
    .await;
    assert_eq!(trail(&pool, with).await, (None, None, false));
    let warn = |id: Uuid| {
        let (app, lidia) = (app.clone(), lidia.clone());
        async move {
            let (_, _, t) = post(
                &app,
                LeaveRequestDetail::PATH,
                &form_body(&[("id", &id.to_string())]),
                Some(&lidia),
            )
            .await;
            let v: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
            (v["warnings"].clone(), v["exception"].clone())
        }
    };
    let (w1, e1) = warn(with).await;
    let (w2, e2) = warn(without).await;
    println!("PROBE warn warnings with={w1} without={w2}");
    assert!(e1.is_null() && e2.is_null());
    assert!(w1.to_string().contains("NotMonday"));
    // The two differ only by dates? compare kinds only.
    let kinds = |w: &leptos::serde_json::Value| -> Vec<String> {
        w.as_array()
            .unwrap()
            .iter()
            .map(|x| match x {
                leptos::serde_json::Value::String(s) => s.clone(),
                o => o.as_object().unwrap().keys().next().unwrap().clone(),
            })
            .collect()
    };
    assert_eq!(kinds(&w1), kinds(&w2));

    // Non-deducting type: not refused by blocking rules; reason ignored.
    // After the requests above (a person's never share a day, S1 of
    // `vacaciones-cierre`).
    let later = tue + Days::new(49);
    set_rules(&pool, "block").await;
    block_dates(&pool, later, later + Days::new(3), "block").await;
    let id = created(
        &app,
        f,
        &behalf(p.rita, "enfermedad", later, 2, None),
        &ada,
        "non-deducting no reason",
    )
    .await;
    assert_eq!(trail(&pool, id).await, (None, None, false));
    let id = created(
        &app,
        f,
        &behalf(p.rita, "enfermedad", later + Days::new(7), 2, Some("x")),
        &ada,
        "non-deducting with reason",
    )
    .await;
    assert_eq!(trail(&pool, id).await, (None, None, false));
}

// ------------------------------------------------------- S9 visibility

#[sqlx::test(migrations = "./migrations")]
async fn t34_s9_visibility(pool: sqlx::PgPool) {
    let p = setup(&pool).await;
    org_b_admin(&pool).await;
    let app = app(pool.clone());
    let s = |e: &'static str| {
        let app = app.clone();
        async move { login(&app, e).await }
    };
    let (ada, lidia, rita, pablo, leo, boss) = (
        s("ada@nexo.test").await,
        s("lidia@nexo.test").await,
        s("rita@nexo.test").await,
        s("pablo@nexo.test").await,
        s("leo@nexo.test").await,
        s("boss@b.test").await,
    );
    set_rules(&pool, "block").await;
    let tue = first_weekday_from(today() + Days::new(45), Weekday::Tue);
    let id = created(
        &app,
        CreateLeaveRequestFor::PATH,
        &behalf(
            p.rita,
            "vacaciones",
            tue,
            3,
            Some("Motivo, con \"comillas\""),
        ),
        &ada,
        "create exc",
    )
    .await;
    set_rules(&pool, "warn").await;
    let plain = created(
        &app,
        CreateLeaveRequestFor::PATH,
        &behalf(p.rita, "vacaciones", tue + Days::new(13), 3, None),
        &ada,
        "create plain",
    )
    .await;
    // Day in the company's zone: 01:30Z of a day is the day before in
    // Buenos Aires (today's date, whatever the year).
    let utc_day = today();
    let local_day = utc_day.pred_opt().unwrap();
    let at: chrono::DateTime<chrono::Utc> = format!("{utc_day}T01:30:00Z").parse().unwrap();
    sqlx::query("UPDATE leave_requests SET exception_at = $2 WHERE id = $1")
        .bind(id)
        .bind(at)
        .execute(&pool)
        .await
        .unwrap();
    let body = form_body(&[("id", &id.to_string())]);
    for (who, sess) in [("ada", &ada), ("lidia", &lidia), ("rita", &rita)] {
        let (status, _, t) = post(&app, LeaveRequestDetail::PATH, &body, Some(sess)).await;
        println!("PROBE detail {who}: {status} {t}");
        assert_eq!(status, StatusCode::OK);
        let v: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
        assert_eq!(v["exception"]["by"], "Ada Prueba");
        assert_eq!(v["exception"]["on"], local_day.to_string());
        assert_eq!(v["exception"]["reason"], "Motivo, con \"comillas\"");
        let (_, _, t) = post(
            &app,
            LeaveRequestDetail::PATH,
            &form_body(&[("id", &plain.to_string())]),
            Some(sess),
        )
        .await;
        let v: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
        assert!(v["exception"].is_null(), "{t}");
    }
    for (who, sess) in [("pablo", &pablo), ("leo", &leo), ("boss", &boss)] {
        let (status, _, t) = post(&app, LeaveRequestDetail::PATH, &body, Some(sess)).await;
        println!("PROBE detail other {who}: {status} {t}");
        assert_ne!(status, StatusCode::OK);
        assert!(t.contains(NOT_FOUND), "{t}");
        assert!(!t.contains("Motivo"));
    }
    let (status, _, t) = post(&app, LeaveRequestDetail::PATH, &body, None).await;
    println!("PROBE detail signed out: {status} {t}");
    assert!(!t.contains("Motivo"));
    // In UTC the same instant is Dec 8.
    sqlx::query("UPDATE organizations SET time_zone = 'UTC' WHERE id = $1")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let (_, _, t) = post(&app, LeaveRequestDetail::PATH, &body, Some(&rita)).await;
    let v: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
    assert_eq!(v["exception"]["on"], utc_day.to_string(), "{t}");
    sqlx::query(
        "UPDATE organizations SET time_zone = 'America/Argentina/Buenos_Aires' WHERE id = $1",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();

    // Gestión list: payload and rendered badge.
    for sess in [&ada, &lidia] {
        let (_, _, t) = post(&app, TeamLeaveRequests::PATH, "", Some(sess)).await;
        let rows: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
        let ex = |want: Uuid| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| r["request"]["id"] == want.to_string())
                .unwrap()["exception"]
                .clone()
        };
        assert_eq!(ex(id), "Motivo, con \"comillas\"");
        assert!(ex(plain).is_null());
    }
    for path in [
        "/panel/aprobaciones",
        "/panel/aprobaciones?tab=gestion",
        "/panel/aprobaciones?tab=solicitudes",
    ] {
        let (status, html) = page(&app, path, &ada).await;
        let badges = open_tags(&html, r#"data-vacaciones="excepcion""#).len();
        println!("PROBE page {path}: {status} badges={badges}");
    }
    // Rita's own list page and pablo's: never the reason in anyone else's view.
    let (_, html) = page(&app, "/panel/vacaciones", &pablo).await;
    assert!(!html.contains("comillas"), "pablo's page leaks the reason");
    // CSV.
    let q = form_body(&[
        ("query[search]", ""),
        ("query[status]", ""),
        ("query[sort]", "solicitada"),
        ("query[descending]", "false"),
    ]);
    for sess in [&ada, &lidia] {
        let (status, _, b) = post(&app, TeamRequestsCsv::PATH, &q, Some(sess)).await;
        assert_eq!(status, StatusCode::OK, "{b}");
        let csv: String = leptos::serde_json::from_str(&b).unwrap();
        println!("PROBE csv:\n{csv}");
        let lines: Vec<&str> = csv.split("\r\n").filter(|l| !l.is_empty()).collect();
        // A BOM first and the legajo's state after the área (S6, S10 of
        // `vacaciones-cierre`).
        assert_eq!(lines[0], "\u{FEFF}Nombre,Correo,Área,Legajo,Tipo de licencia,Estado,Solicitada el,Desde,Hasta,Duración,Comentario,Excepción,Motivo del rechazo,Anulada por,Anulada el,Motivo de la anulación");
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.ends_with(",\"Sí: Motivo, con \"\"comillas\"\"\",,,,"))
                .count(),
            1
        );
        assert_eq!(lines.iter().filter(|l| l.ends_with(",No,,,,")).count(), 1);
    }
    let (status, _, b) = post(&app, TeamRequestsCsv::PATH, &q, Some(&rita)).await;
    println!("PROBE csv rita: {status} {b}");
    assert_ne!(status, StatusCode::OK);
}

// --------------------------------------------------------- S8 calendars

async fn hol(pool: &sqlx::PgPool, t: Uuid, day: NaiveDate, name: &str, kind: &str) {
    sqlx::query("INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1,$2,$3,$4) ON CONFLICT (tenant_id, day) DO UPDATE SET name = $3, kind = $4")
        .bind(t).bind(day).bind(name).bind(kind).execute(pool).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn t34_s8_calendars(pool: sqlx::PgPool) {
    let p = setup(&pool).await;
    let app = app(pool.clone());
    let pablo = login(&app, "pablo@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    // Payload for a fixed month (March 2027) from both calendar fns.
    for (path, sess) in [
        (AreaAbsences::PATH, &pablo),
        (TeamAbsenceCalendar::PATH, &lidia),
    ] {
        let (status, _, t) =
            post(&app, path, &form_body(&[("month", "2027-03")]), Some(sess)).await;
        assert_eq!(status, StatusCode::OK, "{t}");
        let v: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
        println!("PROBE {path} 2027-03 holidays: {}", v["holidays"]);
        let days: Vec<String> = v["holidays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| {
                format!(
                    "{} {}",
                    h["day"].as_str().unwrap(),
                    h["kind"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            days,
            vec![
                "2027-03-24 Holiday",
                "2027-03-25 NonWorking",
                "2027-03-26 Holiday"
            ]
        );
    }
    // Rendered pages in the current month: own holidays on day 3 (holiday)
    // and 20 (blocked + holiday), nothing elsewhere.
    let t = today();
    let d = |n: u32| t.with_day(n).unwrap();
    sqlx::query("DELETE FROM company_holidays WHERE tenant_id = $1 AND day BETWEEN $2 AND $3")
        .bind(DEMO_ORG_ID)
        .bind(d(1))
        .bind(super::absences::month_last(d(1)))
        .execute(&pool)
        .await
        .unwrap();
    // Without holidays this month: no holiday legend.
    for (path, sess) in [
        ("/panel/vacaciones?tab=calendario", &pablo),
        ("/panel/aprobaciones?tab=calendario", &lidia),
    ] {
        let (status, html) = page(&app, path, sess).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!html.contains(r#"data-calendario="feriados""#), "{path}");
        assert!(!html.contains("data-tinted"), "{path}");
    }
    hol(&pool, DEMO_ORG_ID, d(3), "Fiesta Patronal", "holiday").await;
    hol(&pool, DEMO_ORG_ID, d(20), "Puente Local", "non_working").await;
    block_dates(&pool, d(19), d(21), "block").await;
    // A request of Rita over day 3 so Gestión draws rows.
    let vac = super::tests::type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    super::tests::insert_request(
        &pool,
        DEMO_ORG_ID,
        p.rita,
        vac,
        (d(2), d(4)),
        "approved",
        None,
    )
    .await;
    for (path, sess) in [
        ("/panel/vacaciones?tab=calendario", &pablo),
        ("/panel/aprobaciones?tab=calendario", &lidia),
    ] {
        let (status, html) = page(&app, path, sess).await;
        assert_eq!(status, StatusCode::OK);
        let h3 = open_tags(&html, &format!(r#"data-day="{}""#, d(3)))[0];
        let h20 = open_tags(&html, &format!(r#"data-day="{}""#, d(20)))[0];
        let h4 = open_tags(&html, &format!(r#"data-day="{}""#, d(4)))[0];
        println!("PROBE {path}\n h3={h3}\n h20={h20}\n h4={h4}");
        assert_eq!(attr(h3, "title"), Some("Fiesta Patronal"));
        assert!(
            attr(h20, "title").unwrap().contains("Cierre")
                && attr(h20, "title").unwrap().contains("Puente Local")
        );
        assert!(attr(h4, "data-tinted").is_none());
        // Named in their columns (S6 of `odd/tasks/licencias-referencia.md`).
        assert!(html.contains(">Fiesta Patronal</span>"), "{path}");
        assert!(html.contains("Puente Local · "), "{path}");
        let legend = region(&html, r#"data-calendario="leyenda""#);
        assert!(legend.contains(">Fin de semana</li>"), "{path}");
        assert!(legend.contains(">Feriado</li>"), "{path}");
    }
}

// -------------------------------- S8 holidays change nothing else (endpoints)

async fn scenario(pool: &sqlx::PgPool, app: &axum::Router, p: &P, start: NaiveDate) -> Vec<String> {
    let ada = login(app, "ada@nexo.test").await;
    let lidia = login(app, "lidia@nexo.test").await;
    let rita = login(app, "rita@nexo.test").await;
    let mut out = Vec::new();
    let mut ids = Vec::new();
    let strip = |t: &str, ids: &[Uuid]| {
        let mut t = t.to_owned();
        for (i, id) in ids.iter().enumerate() {
            t = t.replace(&id.to_string(), &format!("<id{i}>"));
        }
        t
    };
    // Own request starting on a Monday that is a holiday (with holidays loaded).
    let calls: Vec<(&str, String, &String)> = vec![
        (
            CreateLeaveRequest::PATH,
            own("vacaciones", start, 7, None),
            &rita,
        ),
        (
            CreateLeaveRequestFor::PATH,
            behalf(p.rita, "vacaciones", start + Days::new(8), 3, None),
            &lidia,
        ),
        (
            CreateLeaveRequestFor::PATH,
            behalf(p.rita, "vacaciones", start + Days::new(14), 10, None),
            &ada,
        ),
        (
            CreateLeaveRequestFor::PATH,
            behalf(p.rita, "enfermedad", start + Days::new(30), 2, None),
            &ada,
        ),
    ];
    for (path, body, s) in calls {
        let (status, _, t) = post(app, path, &body, Some(s)).await;
        if status == StatusCode::OK {
            ids.push(leptos::serde_json::from_str(&t).unwrap());
        }
        out.push(format!("create {status} {}", strip(&t, &ids)));
    }
    for id in ids.clone() {
        let b = form_body(&[("id", &id.to_string())]);
        let (s1, _, t) = post(app, LeaveRequestDetail::PATH, &b, Some(&lidia)).await;
        out.push(format!("detail {s1} {}", strip(&t, &ids)));
    }
    let (_, _, t) = post(app, super::MyLeaveBalances::PATH, "", Some(&rita)).await;
    out.push(format!("balances {}", strip(&t, &ids)));
    let (_, _, t) = post(app, TeamLeaveBalances::PATH, "", Some(&lidia)).await;
    out.push(format!("team balances {}", strip(&t, &ids)));
    for id in ids.clone() {
        let b = form_body(&[("id", &id.to_string()), ("approve", "true")]);
        let (s1, _, t) = post(app, DecideLeave::PATH, &b, Some(&lidia)).await;
        out.push(format!("approve {s1} {}", strip(&t, &ids)));
    }
    let (_, _, t) = post(app, super::MyLeaveBalances::PATH, "", Some(&rita)).await;
    out.push(format!("balances after {}", strip(&t, &ids)));
    // Monday rule at block: a holiday Monday start is still a Monday; a
    // Tuesday start after a holiday Monday is still refused.
    set_rules(pool, "block").await;
    for (label, off) in [("monday block own", 42u64), ("tuesday block own", 43)] {
        let (s1, _, t) = post(
            app,
            CreateLeaveRequest::PATH,
            &own("vacaciones", start + Days::new(off), 1, None),
            Some(&rita),
        )
        .await;
        if s1 == StatusCode::OK {
            ids.push(leptos::serde_json::from_str(&t).unwrap());
        }
        out.push(format!("{label} {s1} {}", strip(&t, &ids)));
    }
    set_rules(pool, "warn").await;
    let _ = pool;
    out
}

#[sqlx::test(migrations = "./migrations")]
async fn t34_s8_holidays_change_nothing(pool: sqlx::PgPool) {
    let p = setup(&pool).await;
    let app = app(pool.clone());
    let start = first_weekday_from(today() + Days::new(40), Weekday::Mon);
    sqlx::query("DELETE FROM company_holidays")
        .execute(&pool)
        .await
        .unwrap();
    let without = scenario(&pool, &app, &p, start).await;
    sqlx::query("DELETE FROM leave_requests")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM leave_request_rules")
        .execute(&pool)
        .await
        .unwrap();
    // Holidays on every day of the span (and the Mondays).
    let mut d = start;
    while d <= start + Days::new(50) {
        hol(
            &pool,
            DEMO_ORG_ID,
            d,
            "Feriado de prueba",
            if d.day().is_multiple_of(2) {
                "holiday"
            } else {
                "non_working"
            },
        )
        .await;
        d = d.succ_opt().unwrap();
    }
    let with = scenario(&pool, &app, &p, start).await;
    for line in &with {
        println!("PROBE scenario: {}", &line[..line.len().min(400)]);
    }
    assert_eq!(without.len(), with.len());
    for (a, b) in without.iter().zip(&with) {
        assert_eq!(a, b);
    }
    assert!(with.iter().any(|l| l.starts_with("approve 200")));
    assert!(!with.iter().any(|l| l.contains("Feriado de prueba")));
}

// ------------------------------------------------------------ Migrations

async fn upto(pool: &sqlx::PgPool, max: i64) {
    let migrator = sqlx::migrate!("./migrations");
    for m in migrator.iter().filter(|m| m.version <= max) {
        sqlx::raw_sql(&m.sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", m.version));
    }
}

async fn apply(pool: &sqlx::PgPool, v: i64) {
    let migrator = sqlx::migrate!("./migrations");
    let m = migrator.iter().find(|m| m.version == v).unwrap();
    sqlx::raw_sql(&m.sql).execute(pool).await.unwrap();
}

fn expected_catalog() -> Vec<(String, &'static str)> {
    // Typed from L8 of the spec, independently.
    let h = "holiday";
    let n = "non_working";
    [
        ("2026-01-01", h),
        ("2026-02-16", h),
        ("2026-02-17", h),
        ("2026-03-23", n),
        ("2026-03-24", h),
        ("2026-04-02", h),
        ("2026-04-03", h),
        ("2026-05-01", h),
        ("2026-05-25", h),
        ("2026-06-15", h),
        ("2026-06-20", h),
        ("2026-07-09", h),
        ("2026-07-10", n),
        ("2026-08-17", h),
        ("2026-10-12", h),
        ("2026-11-23", h),
        ("2026-12-07", n),
        ("2026-12-08", h),
        ("2026-12-25", h),
        ("2027-01-01", h),
        ("2027-02-08", h),
        ("2027-02-09", h),
        ("2027-03-24", h),
        ("2027-03-25", n),
        ("2027-03-26", h),
        ("2027-04-02", h),
        ("2027-05-01", h),
        ("2027-05-25", h),
        ("2027-06-20", h),
        ("2027-06-21", h),
        ("2027-07-09", h),
        ("2027-08-16", h),
        ("2027-10-11", h),
        ("2027-11-20", h),
        ("2027-12-08", h),
        ("2027-12-25", h),
    ]
    .into_iter()
    .map(|(d, k)| (d.to_owned(), k))
    .collect()
}

async fn catalog_of(pool: &sqlx::PgPool, t: Uuid) -> Vec<(String, String)> {
    sqlx::query_as("SELECT day::text, kind FROM company_holidays WHERE tenant_id = $1 ORDER BY day")
        .bind(t)
        .fetch_all(pool)
        .await
        .unwrap()
}

fn exp() -> Vec<(String, String)> {
    expected_catalog()
        .into_iter()
        .map(|(d, k)| (d, k.to_owned()))
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn t34_s8_catalog_from_scratch(pool: sqlx::PgPool) {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT day::text, kind, name FROM company_holidays WHERE tenant_id = $1 ORDER BY day",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    for r in &rows {
        println!("PROBE catalog {} {} {}", r.0, r.1, r.2);
    }
    assert_eq!(catalog_of(&pool, DEMO_ORG_ID).await, exp());
    let y26 = rows.iter().filter(|r| r.0.starts_with("2026")).count();
    let y27 = rows.iter().filter(|r| r.0.starts_with("2027")).count();
    assert_eq!((y26, y27), (19, 17));
    // A tenant inserted afterwards gets them.
    let t: Uuid =
        sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ('N','n') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(catalog_of(&pool, t).await, exp());
    // Constraints.
    let ins = |t: Uuid, day: &'static str, name: String, kind: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query("INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2::date, $3, $4)")
                .bind(t).bind(day).bind(name).bind(kind).execute(&pool).await
        }
    };
    let r = ins(t, "2026-12-25", "Dup".into(), "holiday").await;
    println!("PROBE dup: {r:?}");
    assert!(r.is_err());
    let r = ins(t, "2026-12-26", "X".into(), "feriado").await;
    println!("PROBE kind: {r:?}");
    assert!(r.is_err());
    let r = ins(t, "2026-12-27", "".into(), "holiday").await;
    println!("PROBE empty: {r:?}");
    assert!(r.is_err());
    let r = ins(t, "2026-12-27", "   ".into(), "holiday").await;
    println!("PROBE blank: {r:?}");
    assert!(r.is_err());
    let r = ins(t, "2026-12-28", "a".repeat(81), "holiday").await;
    println!("PROBE 81: {r:?}");
    assert!(r.is_err());
    let r = ins(t, "2026-12-28", "ñ".repeat(80), "holiday").await;
    assert!(r.is_ok(), "80 ok: {r:?}");
    // Same day in another tenant is fine.
    let r = ins(DEMO_ORG_ID, "2026-12-28", "Otro".into(), "holiday").await;
    assert!(r.is_ok());
}

#[sqlx::test(migrations = false)]
async fn t34_s8_migration_0018_on_0017(pool: sqlx::PgPool) {
    upto(&pool, 17).await;
    let t2: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Dos','dos') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let tenants: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM organizations")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("PROBE tenants at 0017: {tenants}");
    apply(&pool, 18).await;
    assert_eq!(catalog_of(&pool, DEMO_ORG_ID).await, exp());
    assert_eq!(catalog_of(&pool, t2).await, exp());
    let t3: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Tres','tres') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(catalog_of(&pool, t3).await, exp());
    apply(&pool, 19).await;
}

#[sqlx::test(migrations = false)]
async fn t34_s9_migration_0019(pool: sqlx::PgPool) {
    upto(&pool, 18).await;
    let emp: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) VALUES ($1,'A','B','a@b.c','X','2015-01-01') RETURNING id",
    ).bind(DEMO_ORG_ID).fetch_one(&pool).await.unwrap();
    let vt: Uuid = sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let rid: Uuid = sqlx::query_scalar("INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date) VALUES ($1,$2,$3,'2027-01-04','2027-01-10') RETURNING id")
        .bind(DEMO_ORG_ID).bind(emp).bind(vt).fetch_one(&pool).await.unwrap();
    let before: String =
        sqlx::query_scalar("SELECT to_jsonb(t)::text FROM leave_requests t WHERE id = $1")
            .bind(rid)
            .fetch_one(&pool)
            .await
            .unwrap();
    apply(&pool, 19).await;
    let after: String = sqlx::query_scalar("SELECT (to_jsonb(t) - 'exception_reason' - 'exception_by' - 'exception_at')::text FROM leave_requests t WHERE id = $1").bind(rid).fetch_one(&pool).await.unwrap();
    assert_eq!(before, after);
    let nulls: (
        Option<String>,
        Option<Uuid>,
        Option<chrono::DateTime<chrono::Utc>>,
    ) = sqlx::query_as(
        "SELECT exception_reason, exception_by, exception_at FROM leave_requests WHERE id = $1",
    )
    .bind(rid)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(nulls, (None, None, None));
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    let u: Uuid = sqlx::query_scalar("INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1,'u@x.y',$2,'admin') RETURNING id")
        .bind(DEMO_ORG_ID).bind(&hash).fetch_one(&pool).await.unwrap();
    let set = |r: Option<String>, by: Option<Uuid>, at: bool| {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE leave_requests SET exception_reason = $2, exception_by = $3, exception_at = CASE WHEN $4 THEN now() END WHERE id = $1")
                .bind(rid).bind(r).bind(by).bind(at).execute(&pool).await
        }
    };
    // (label, reason, by, at is set, accepted)
    type Case = (&'static str, Option<String>, Option<Uuid>, bool, bool);
    let cases: Vec<Case> = vec![
        ("reason only", Some("x".into()), None, false, false),
        ("by only", None, Some(u), false, false),
        ("at only", None, None, true, false),
        ("reason+by", Some("x".into()), Some(u), false, false),
        ("by+at", None, Some(u), true, false),
        ("empty reason", Some(String::new()), Some(u), true, false),
        ("blank reason", Some("   ".into()), Some(u), true, false),
        ("301", Some("a".repeat(301)), Some(u), true, false),
        ("300", Some("ñ".repeat(300)), Some(u), true, true),
        ("full", Some("ok".into()), Some(u), true, true),
        ("none", None, None, false, true),
    ];
    for (label, r, by, at, ok) in cases {
        let res = set(r, by, at).await;
        println!("PROBE 0019 {label}: ok={}", res.is_ok());
        assert_eq!(res.is_ok(), ok, "{label}: {res:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn t34_s9_migration_0019_from_scratch(pool: sqlx::PgPool) {
    let cols: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT column_name::text, data_type::text, is_nullable::text FROM information_schema.columns WHERE table_name = 'leave_requests' AND column_name LIKE 'exception_%' ORDER BY column_name",
    ).fetch_all(&pool).await.unwrap();
    println!("PROBE 0019 cols: {cols:?}");
    assert_eq!(cols.len(), 3);
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_constraint WHERE conname = 'leave_requests_exception_trail'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
}

//! Verifier probes for the S8 admin fns ("Feriados" card of
//! `odd/tasks/politicas-empresa.md`) through the router (adopted from the
//! independent verification of T3).

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::super::super::tests::{app, form_body, login, org_b, post, user_with_legajo, PASSWORD};
use super::server::{AdminLeavePolicy, DeleteHoliday, LoadNationalHolidays, SaveHoliday};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;

async fn state(pool: &sqlx::PgPool, t: Uuid) -> (String, i64) {
    let h: String = sqlx::query_scalar("SELECT COALESCE(md5(string_agg(concat_ws('|', id, day, name, kind), ',' ORDER BY day)), '') FROM company_holidays WHERE tenant_id = $1")
        .bind(t).fetch_one(pool).await.unwrap();
    let c: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM leave_policy_changes WHERE tenant_id = $1")
            .bind(t)
            .fetch_one(pool)
            .await
            .unwrap();
    (h, c)
}

async fn id_of(pool: &sqlx::PgPool, t: Uuid, day: &str) -> String {
    let id: Uuid = sqlx::query_scalar(
        "SELECT id FROM company_holidays WHERE tenant_id = $1 AND day = $2::date",
    )
    .bind(t)
    .bind(day)
    .fetch_one(pool)
    .await
    .unwrap();
    id.to_string()
}

fn save(id: &str, year: &str, day: &str, name: &str, kind: &str) -> String {
    form_body(&[
        ("input[id]", id),
        ("input[year]", year),
        ("input[day]", day),
        ("input[name]", name),
        ("input[kind]", kind),
    ])
}

#[sqlx::test(migrations = "./migrations")]
async fn holiday_probe_s8_admin_fns(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "ada@nexo.test", "Ada", Role::Admin).await;
    user_with_legajo(&pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let (tb, ..) = org_b(&pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query("INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1,'boss@b.test',$2,'admin')").bind(tb).bind(&hash).execute(&pool).await.unwrap();
    let app = app(pool.clone());
    let ada = login(&app, "ada@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let rita = login(&app, "rita@nexo.test").await;
    let boss = login(&app, "boss@b.test").await;
    let xmas = id_of(&pool, DEMO_ORG_ID, "2026-12-25").await;

    // Refusals: nothing changes in either tenant.
    let a0 = state(&pool, DEMO_ORG_ID).await;
    let b0 = state(&pool, tb).await;
    let calls = vec![
        (
            "save new",
            SaveHoliday::PATH,
            save("", "2026", "2026-03-05", "Nuevo", "holiday"),
        ),
        (
            "save edit",
            SaveHoliday::PATH,
            save(&xmas, "2026", "2026-12-25", "Navidad X", "holiday"),
        ),
        ("delete", DeleteHoliday::PATH, form_body(&[("id", &xmas)])),
        (
            "load",
            LoadNationalHolidays::PATH,
            form_body(&[("year", "2026")]),
        ),
        ("page", AdminLeavePolicy::PATH, String::new()),
    ];
    for (who, s) in [
        ("signed out", None),
        ("leader", Some(lidia.as_str())),
        ("collab", Some(rita.as_str())),
    ] {
        for (label, path, body) in &calls {
            let (status, _, t) = post(&app, path, body, s).await;
            println!("PROBE {who} {label}: {status} {t}");
            assert_ne!(status, StatusCode::OK, "{who} {label}");
        }
    }
    // Other-tenant admin: edits/deletes of demo ids are unknown.
    for (label, path, body) in &calls[1..3] {
        let (status, _, t) = post(&app, path, body, Some(&boss)).await;
        println!("PROBE boss {label}: {status} {t}");
        assert!(t.contains("Ese feriado ya no existe"), "{t}");
    }
    let (_, _, t) = post(&app, AdminLeavePolicy::PATH, "", Some(&boss)).await;
    assert!(!t.contains(&xmas), "boss page shows demo ids");
    assert_eq!(state(&pool, DEMO_ORG_ID).await, a0, "demo unchanged");
    assert_eq!(state(&pool, tb).await, b0, "b unchanged");

    // Validation.
    let cases = [
        (
            "empty name",
            save("", "2026", "2026-03-05", "  ", "holiday"),
            "Poné un nombre.",
        ),
        (
            "81 name",
            save("", "2026", "2026-03-05", &"a".repeat(81), "holiday"),
            "El nombre puede tener hasta 80 caracteres.",
        ),
        (
            "bad date",
            save("", "2026", "2026-02-30", "X", "holiday"),
            "Elegí la fecha.",
        ),
        (
            "no date",
            save("", "2026", "", "X", "holiday"),
            "Elegí la fecha.",
        ),
        (
            "outside year",
            save("", "2026", "2027-03-05", "X", "holiday"),
            "Elegí una fecha de 2026.",
        ),
        (
            "bad kind",
            save("", "2026", "2026-03-05", "X", "feriado"),
            "",
        ),
        (
            "dup day",
            save("", "2026", "2026-12-25", "Otra", "holiday"),
            "Ya hay un feriado cargado ese día.",
        ),
        (
            "move onto other",
            save(&xmas, "2026", "2026-12-08", "Navidad", "holiday"),
            "Ya hay un feriado cargado ese día.",
        ),
        (
            "bad id",
            save("nope", "2026", "2026-03-05", "X", "holiday"),
            "Ese feriado ya no existe",
        ),
    ];
    for (label, body, msg) in cases {
        let (status, _, t) = post(&app, SaveHoliday::PATH, &body, Some(&ada)).await;
        println!("PROBE validation {label}: {status} {t}");
        assert_ne!(status, StatusCode::OK, "{label}");
        assert!(t.contains(msg), "{label}: {t}");
    }
    let (status, _, t) = post(
        &app,
        DeleteHoliday::PATH,
        &form_body(&[("id", &Uuid::new_v4().to_string())]),
        Some(&ada),
    )
    .await;
    println!("PROBE delete unknown: {status} {t}");
    assert_eq!(
        state(&pool, DEMO_ORG_ID).await,
        a0,
        "validation wrote nothing"
    );
    // 80 chars accepted.
    let (status, _, t) = post(
        &app,
        SaveHoliday::PATH,
        &save("", "2026", "2026-03-05", &"ñ".repeat(80), "non_working"),
        Some(&ada),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{t}");

    // History only for real changes.
    let c = |pool: sqlx::PgPool| async move { state(&pool, DEMO_ORG_ID).await.1 };
    let n0 = c(pool.clone()).await;
    assert_eq!(n0, a0.1 + 1, "add logs one");
    let step = |body: String, expect_delta: i64, label: &'static str| {
        let (app, ada, pool) = (app.clone(), ada.clone(), pool.clone());
        async move {
            let before = state(&pool, DEMO_ORG_ID).await.1;
            let (status, _, t) = post(&app, SaveHoliday::PATH, &body, Some(&ada)).await;
            assert_eq!(status, StatusCode::OK, "{label}: {t}");
            let after = state(&pool, DEMO_ORG_ID).await.1;
            println!("PROBE history {label}: +{}", after - before);
            assert_eq!(after - before, expect_delta, "{label}");
        }
    };
    step(
        save(&xmas, "2026", "2026-12-25", "Navidad", "holiday"),
        0,
        "no-op save",
    )
    .await;
    step(
        save(&xmas, "2026", "2026-12-25", "  Navidad  ", "holiday"),
        0,
        "whitespace-only",
    )
    .await;
    step(
        save(&xmas, "2026", "2026-12-25", "Navidad", "non_working"),
        1,
        "kind change",
    )
    .await;
    step(
        save(&xmas, "2026", "2026-12-25", "Navidad", "holiday"),
        1,
        "kind back",
    )
    .await;
    step(
        save(&xmas, "2026", "2026-12-25", "Nochebuena+1", "holiday"),
        1,
        "rename",
    )
    .await;
    step(
        save(&xmas, "2026", "2026-12-26", "Nochebuena+1", "holiday"),
        2,
        "move",
    )
    .await;
    let hist: Vec<(String, String, String)> = sqlx::query_as("SELECT field, old_value, new_value FROM leave_policy_changes WHERE tenant_id = $1 ORDER BY changed_at, field").bind(DEMO_ORG_ID).fetch_all(&pool).await.unwrap();
    for h in &hist {
        println!("PROBE hist {h:?}");
    }

    // Load missing: 2026 adds the 25/12 back (moved away) and nothing renamed.
    let load = |year: &'static str| {
        let (app, ada) = (app.clone(), ada.clone());
        async move {
            post(
                &app,
                LoadNationalHolidays::PATH,
                &form_body(&[("year", year)]),
                Some(&ada),
            )
            .await
        }
    };
    let before = state(&pool, DEMO_ORG_ID).await.1;
    let (status, _, t) = load("2026").await;
    println!("PROBE load 2026 after move: {status} {t}");
    assert_eq!(t, "1");
    assert_eq!(state(&pool, DEMO_ORG_ID).await.1, before + 1);
    let name26: String = sqlx::query_scalar(
        "SELECT name FROM company_holidays WHERE tenant_id = $1 AND day = '2026-12-26'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(name26, "Nochebuena+1");
    let st = state(&pool, DEMO_ORG_ID).await;
    let (_, _, t) = load("2026").await;
    println!("PROBE load 2026 again: {t}");
    assert_eq!(t, "0");
    assert_eq!(
        state(&pool, DEMO_ORG_ID).await,
        st,
        "idempotent, no history"
    );
    // Delete two 2027 rows, load adds 2.
    for d in ["2027-03-25", "2027-11-20"] {
        let id = id_of(&pool, DEMO_ORG_ID, d).await;
        let (status, _, t) = post(
            &app,
            DeleteHoliday::PATH,
            &form_body(&[("id", &id)]),
            Some(&ada),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{t}");
    }
    let (_, _, t) = load("2027").await;
    println!("PROBE load 2027 after 2 deletes: {t}");
    assert_eq!(t, "2");
    let kind: String = sqlx::query_scalar(
        "SELECT kind FROM company_holidays WHERE tenant_id = $1 AND day = '2027-03-25'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kind, "non_working");
    for y in ["2025", "2028", "abc"] {
        let st = state(&pool, DEMO_ORG_ID).await;
        let (status, _, t) = load(y).await;
        println!("PROBE load {y}: {status} {t}");
        assert_ne!(status, StatusCode::OK);
        assert_eq!(state(&pool, DEMO_ORG_ID).await, st);
    }
    assert_eq!(state(&pool, tb).await, b0, "b untouched throughout");
    // Page read: admin sees own rows only, around the current year.
    let (status, _, t) = post(&app, AdminLeavePolicy::PATH, "", Some(&ada)).await;
    assert_eq!(status, StatusCode::OK);
    let v: leptos::serde_json::Value = leptos::serde_json::from_str(&t).unwrap();
    println!(
        "PROBE page holidays current_year={} rows={}",
        v["holidays"]["current_year"],
        v["holidays"]["rows"].as_array().unwrap().len()
    );
}

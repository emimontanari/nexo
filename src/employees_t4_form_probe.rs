//! Verifier probe (T4, item 5): the legajo edit form (since T10d, the
//! profile's "Trabajo" card), fetched over HTTP and
//! rendered, pre-fills the opening balance and keeps an inactive manager;
//! an untouched save over HTTP leaves the row byte-identical.
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};
use axum::body::{to_bytes, Body};
use axum::http::{
    header::{CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

const PW: &str = "t4-form-pass-123";

fn enc(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                char::from(b).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
fn body(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}
async fn post(
    app: &axum::Router,
    path: &str,
    b: String,
    s: Option<&str>,
) -> (StatusCode, Option<String>, String) {
    let mut req = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(s) = s {
        req = req.header(COOKIE, format!("nexo_session={s}"));
    }
    let resp = app
        .clone()
        .oneshot(req.body(Body::from(b)).unwrap())
        .await
        .unwrap();
    let st = resp.status();
    let c = resp
        .headers()
        .get(SET_COOKIE)
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    (st, c, String::from_utf8(bytes.to_vec()).unwrap())
}
async fn login(app: &axum::Router, email: &str) -> String {
    let (st, c, t) = post(
        app,
        crate::auth::Login::PATH,
        body(&[
            ("email".into(), email.into()),
            ("password".into(), PW.into()),
        ]),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
    c.unwrap()
        .strip_prefix("nexo_session=")
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}
async fn snap(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(e)::text FROM employees e WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Every named control of the rendered form with the value a browser submits.
fn submitted(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for tag in open_tags(html, "<input") {
        if let Some(name) = attr(tag, "name") {
            out.push((
                name.to_string(),
                attr(tag, "value").unwrap_or_default().to_string(),
            ));
        }
    }
    let mut rest = html;
    while let Some(i) = rest.find("<select") {
        let block = &rest[i..i + rest[i..].find("</select>").unwrap()];
        let open = &block[..block.find('>').unwrap() + 1];
        let name = attr(open, "name").unwrap().to_string();
        let opts = open_tags(block, "<option");
        let chosen = opts
            .iter()
            .find(|t| t.contains(" selected"))
            .copied()
            .unwrap_or(opts[0]);
        out.push((name, attr(chosen, "value").unwrap_or_default().to_string()));
        rest = &rest[i + block.len()..];
    }
    for tag in open_tags(html, "<textarea") {
        if let Some(name) = attr(tag, "name") {
            out.push((name.to_string(), String::new()));
        }
    }
    out
}

#[sqlx::test(migrations = "./migrations")]
async fn t4_form_probe_prefills_and_keeps_inactive_manager(pool: sqlx::PgPool) {
    let hash = crate::auth::ssr::hash_password(PW).unwrap();
    sqlx::query("INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, 'adm@t4.test', $2, 'admin')")
        .bind(DEMO_ORG_ID).bind(&hash).execute(&pool).await.unwrap();
    let app = crate::router::build_router(
        pool.clone(),
        get_configuration(None).unwrap().leptos_options,
    );
    let ad = login(&app, "adm@t4.test").await;
    let dept: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Operaciones') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let save = |pairs: Vec<(String, String)>| {
        let app = app.clone();
        let ad = ad.clone();
        async move { post(&app, super::SaveEmployee::PATH, body(&pairs), Some(&ad)).await }
    };
    let p = |k: &str, v: &str| (k.to_string(), v.to_string());
    let (st, _, t) = save(vec![
        p("input[first_name]", "Marta"),
        p("input[last_name]", "Jefa"),
        p("input[email]", "marta@t4.test"),
        p("input[position]", "Jefa"),
        p("input[hire_date]", "2015-02-01"),
        p("opening_leave_days", "0"),
    ])
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
    let mgr: Uuid = leptos::serde_json::from_str(&t).unwrap();
    let (st, _, t) = save(vec![
        p("input[first_name]", "Rita"),
        p("input[last_name]", "Ríos Paz"),
        p("input[email]", "rita@t4.test"),
        p("input[position]", "Analista Sr"),
        p("input[department_id]", &dept.to_string()),
        p("input[manager_id]", &mgr.to_string()),
        p("input[location]", "Córdoba"),
        p("input[phone]", "+54 351 555 0101"),
        p("input[hire_date]", "2019-04-15"),
        p("input[birth_date]", "1990-07-20"),
        p("opening_leave_days", "8"),
    ])
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
    let person: Uuid = leptos::serde_json::from_str(&t).unwrap();
    let (st, _, t) = post(
        &app,
        super::DeactivateEmployee::PATH,
        body(&[p("id", &mgr.to_string())]),
        Some(&ad),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");

    let (st, _, t) = post(
        &app,
        <super::EmployeeForm as ServerFn>::PATH,
        body(&[p("id", &person.to_string())]),
        Some(&ad),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
    let data: super::EmployeeFormData = leptos::serde_json::from_str(&t).unwrap();
    println!(
        "form data opening {} managers {:?}",
        data.opening_leave_days,
        data.managers
            .iter()
            .map(|m| (m.first_name.clone(), m.status.clone()))
            .collect::<Vec<_>>()
    );
    let html = Owner::new().with(move || {
        // The legajo form lives in the profile's "Trabajo" card (T10d): its
        // selects and the days brought from before, the rest as stored.
        let employee = data.employee.clone().expect("the data of a legajo");
        view! {
            <super::LegajoForm
                card=super::LegajoCard::Work
                employee
                data
                on_saved=Callback::new(|()| ())
                on_cancel=Callback::new(|()| ())
            />
        }
        .into_view()
        .to_html()
    });
    let sent = submitted(&html);
    println!("submitted untouched: {sent:?}");
    let get = |k: &str| sent.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let mstart = html.find(r#"name="input[manager_id]""#).unwrap();
    let mblock = &html[mstart..mstart + html[mstart..].find("</select>").unwrap()];
    println!("manager select: {mblock}");
    assert_eq!(get("opening_leave_days").as_deref(), Some("8"));
    assert_eq!(get("input[manager_id]"), Some(mgr.to_string()));
    assert!(
        mblock.contains("Marta Jefa (inactivo)</option>"),
        "{mblock}"
    );
    let before = snap(&pool, person).await;
    let (st, _, t) = save(sent.clone()).await;
    println!("untouched save: {} {t}", st.as_u16());
    assert_eq!(st, StatusCode::OK, "{t}");
    let after = snap(&pool, person).await;
    println!("row before {before}\nrow after  {after}");
    assert_eq!(before, after);
}

//! Holidays on both absence calendars (S8 of
//! `odd/tasks/politicas-empresa.md`) through the real router: the
//! company's holidays of the month shade their day columns, with the name
//! as tooltip, in the spoken text and written in the column (S6 of
//! `odd/tasks/licencias-referencia.md`); a day both blocked and a holiday names both; another
//! company's or another month's holidays are nowhere. And they change
//! nothing else: a request over holidays reads the same detail (days,
//! balance, warnings) and the same balances with or without them.

use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::detail::LeaveRequestDetail;
use super::format::month_long;
use super::tests::{
    app, form_body, insert_request, login, org_b, page, post, region, type_id, user_with_legajo,
};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

const PAGES: [(&str, &str); 2] = [
    ("pablo@nexo.test", "/panel/vacaciones?tab=calendario"),
    ("lidia@nexo.test", "/panel/aprobaciones?tab=calendario"),
];

/// Pablo (employee) and Lidia (leader of Rita); no holiday at all.
async fn people(pool: &sqlx::PgPool) -> Uuid {
    user_with_legajo(pool, "pablo@nexo.test", "Pablo", Role::Employee).await;
    let rita = user_with_legajo(pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let lidia = user_with_legajo(pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(lidia)
        .bind(rita)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM company_holidays")
        .execute(pool)
        .await
        .unwrap();
    rita
}

async fn holiday(pool: &sqlx::PgPool, tenant: Uuid, day: NaiveDate, name: &str, kind: &str) {
    sqlx::query(
        "INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2, $3, $4)",
    )
    .bind(tenant)
    .bind(day)
    .bind(name)
    .bind(kind)
    .execute(pool)
    .await
    .unwrap();
}

/// The header cell of `day` in a calendar page.
fn header(body: &str, day: NaiveDate) -> &str {
    open_tags(body, &format!(r#"data-day="{day}""#))[0]
}

#[sqlx::test(migrations = "./migrations")]
async fn both_calendars_tint_the_holidays_and_list_them(pool: sqlx::PgPool) {
    let today = crate::leaves::clock_tests::demo_today();
    let this = |n: u32| today.with_day(n).unwrap();
    people(&pool).await;
    holiday(&pool, DEMO_ORG_ID, this(10), "Aniversario", "holiday").await;
    holiday(&pool, DEMO_ORG_ID, this(12), "Puente", "non_working").await;
    let next_month = super::absences::month_last(this(1)).succ_opt().unwrap();
    holiday(
        &pool,
        DEMO_ORG_ID,
        next_month,
        "Del mes que viene",
        "holiday",
    )
    .await;
    sqlx::query(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, 'Cierre', $2, $2, 'warn')",
    )
    .bind(DEMO_ORG_ID)
    .bind(this(12))
    .execute(&pool)
    .await
    .unwrap();
    let (other, ..) = org_b(&pool).await;
    sqlx::query("DELETE FROM company_holidays WHERE tenant_id = $1")
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    holiday(&pool, other, this(11), "Ajeno", "holiday").await;
    let app = app(pool.clone());
    let m = today.month();
    let both = format!("Cierre (del 12/{m} al 12/{m}), Puente");
    for (email, path) in PAGES {
        let session = login(&app, email).await;
        let (status, body) = page(&app, path, &session).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        let tenth = header(&body, this(10));
        assert_eq!(attr(tenth, "data-tinted"), Some(""), "{path}");
        assert!(attr(tenth, "data-marked").is_none(), "{path}");
        assert_eq!(attr(tenth, "title"), Some("Aniversario"), "{path}");
        assert!(
            body.contains(", Feriado: Aniversario</span>"),
            "{path}: read aloud"
        );
        let twelfth = header(&body, this(12));
        assert_eq!(attr(twelfth, "data-tinted"), Some(""), "{path}");
        assert_eq!(attr(twelfth, "data-marked"), Some(""), "{path}");
        assert_eq!(attr(twelfth, "title"), Some(both.as_str()), "{path}");
        assert!(
            attr(header(&body, this(11)), "data-tinted").is_none(),
            "{path}"
        );
        // Both lists have rows (Pablo himself, Lidia's Rita): the day
        // columns under the header are shaded too, once per day.
        let body_cells = open_tags(&body, "data-tinted")
            .into_iter()
            .filter(|tag| attr(tag, "aria-hidden") == Some("true"))
            .count();
        assert_eq!(body_cells, 2, "{path}: the columns too");
        for absent in ["Ajeno", "Del mes que viene"] {
            assert!(!body.contains(absent), "{path}: {absent}");
        }
        // Their names are written in their columns, the blocked date's
        // after the holiday's; the legend names the shading.
        let names: Vec<&str> = open_tags(&body, r#"data-calendario="marca""#)
            .into_iter()
            .map(|tag| {
                let at = body.find(tag).unwrap() + tag.len();
                let rest = &body[at..];
                let text = &rest[rest.find('>').unwrap() + 1..];
                &text[..text.find('<').unwrap()]
            })
            .collect();
        assert_eq!(names, ["Aniversario", "Puente · Cierre"], "{path}");
        let legend = region(&body, r#"data-calendario="leyenda""#);
        assert!(legend.contains(">Fin de semana</li>"), "{path}");
        assert!(legend.contains(">Feriado</li>"), "{path}");
        // And the month's holidays in words, under the legend (S8).
        let short = |day: chrono::NaiveDate| {
            crate::ui::calendar::WEEKDAYS_SHORT[day.weekday().num_days_from_monday() as usize]
        };
        let list = format!(
            ">Feriados de {}: {} 10 Aniversario · {} 12 Puente</p>",
            month_long(this(1)),
            short(this(10)),
            short(this(12)),
        );
        let footer = region(&body, r#"data-calendario="feriados""#);
        assert!(footer.contains(&list), "{path}: {footer}");
        assert!(legend.contains("Fecha bloqueada</li>"), "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_month_without_holidays_draws_none(pool: sqlx::PgPool) {
    people(&pool).await;
    let app = app(pool.clone());
    for (email, path) in PAGES {
        let session = login(&app, email).await;
        let (_, body) = page(&app, path, &session).await;
        assert!(!body.contains("data-tinted"), "{path}");
        assert!(!body.contains("bg-danger-subtle"), "{path}");
        assert!(!body.contains("Feriados"), "{path}");
        assert!(!body.contains(r#""holidays":[{"#), "{path}");
        let legend = region(&body, r#"data-calendario="leyenda""#);
        assert!(!legend.contains("feriados"), "{legend}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn holidays_change_no_count_balance_or_warning(pool: sqlx::PgPool) {
    let rita = people(&pool).await;
    sqlx::query("SELECT nexo_seed_company_holidays($1)")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    // Monday 22 to Sunday 28 March 2027: 24/3, 25/3 and 26/3 inside.
    let vacaciones = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let span = (
        NaiveDate::from_ymd_opt(2027, 3, 22).unwrap(),
        NaiveDate::from_ymd_opt(2027, 3, 28).unwrap(),
    );
    let id = insert_request(&pool, DEMO_ORG_ID, rita, vacaciones, span, "pending", None).await;
    let approved = (
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
        NaiveDate::from_ymd_opt(2026, 12, 9).unwrap(),
    );
    insert_request(
        &pool,
        DEMO_ORG_ID,
        rita,
        vacaciones,
        approved,
        "approved",
        None,
    )
    .await;
    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    let rita = login(&app, "rita@nexo.test").await;
    let read = || {
        let (app, lidia, rita) = (app.clone(), lidia.clone(), rita.clone());
        let body = form_body(&[("id", &id.to_string())]);
        async move {
            let (status, _, detail) =
                post(&app, LeaveRequestDetail::PATH, &body, Some(&lidia)).await;
            assert_eq!(status, StatusCode::OK, "{detail}");
            let (status, _, balances) =
                post(&app, super::MyLeaveBalances::PATH, "", Some(&rita)).await;
            assert_eq!(status, StatusCode::OK, "{balances}");
            (detail, balances)
        }
    };
    let with = read().await;
    assert!(with.0.contains(r#""warnings":["#), "{}", with.0);
    sqlx::query("DELETE FROM company_holidays")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(read().await, with, "the same without holidays");
}

//! The request drawer's estimate in the period of the chosen start date
//! (S1 of `odd/tasks/vacaciones-periodo-lct.md`): the pure texts, the
//! drawer with an answer for another period, and the server fn's scope.

use chrono::NaiveDate;
use leptos::prelude::*;

use super::data::{ssr, LeaveBalance, MyBalances};
use super::format::{request_summary_in, type_option_in};
use super::gestion_tests::{auth, team};
use super::period_estimate::{period_of_start, PeriodBalances};
use super::request::{RequestDrawer, RequestForm};
use super::tests::period;
use crate::tenant::DEMO_ORG_ID;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn balance(code: &str, name: &str, remaining: Option<i64>) -> LeaveBalance {
    LeaveBalance {
        unit: "days".to_owned(),
        used_minutes: 0,
        pending_minutes: 0,
        bank_minutes: None,
        cap: None,
        cap_blocks: false,
        policy_description: None,
        code: code.into(),
        name: name.into(),
        icon: "tree-palm".into(),
        archived: false,
        deducts_balance: remaining.is_some(),
        base_days: 14,
        carried_days: 0,
        total_days: 14,
        remaining_days: remaining,
        carried_left_days: 0,
        carried_older: false,
        used_days: 0,
        pending_days: 0,
    }
}

/// Period 2026 in force, 9 days of Vacaciones left in it.
fn data() -> MyBalances {
    MyBalances {
        hours_bank: None,
        period: 2026,
        period_end: date(2027, 9, 30),
        period_start: None,
        projected: None,
        balances: vec![
            balance("vacaciones", "Vacaciones", Some(9)),
            balance("enfermedad", "Enfermedad", None),
        ],
        warning_rules: crate::leaves::warnings::WarningRules {
            advice: crate::leaves::policy::LeavePolicy::default().advice,
            today: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            blocked: Vec::new(),
        },
        approver: None,
    }
}

#[test]
fn the_start_date_picks_its_period() {
    let end = date(2027, 9, 30);
    assert_eq!(period_of_start("2027-09-30", end), Some(2026));
    assert_eq!(period_of_start("2027-10-01", end), Some(2027));
    assert_eq!(period_of_start("2026-10-01", end), Some(2026));
    assert_eq!(period_of_start("2026-09-30", end), Some(2025));
    assert_eq!(period_of_start("", end), None);
    assert_eq!(period_of_start("31/12/2026", end), None);
}

#[test]
fn texts_name_the_period_when_it_is_not_the_one_in_force() {
    let twenty = balance("vacaciones", "Vacaciones", Some(20));
    assert_eq!(
        type_option_in(&twenty, Some(2027)),
        "Vacaciones · 20 días disponibles del período 2027"
    );
    assert_eq!(
        type_option_in(&balance("v", "Vacaciones", Some(1)), Some(2027)),
        "Vacaciones · 1 día disponible del período 2027"
    );
    assert_eq!(
        type_option_in(&twenty, None),
        "Vacaciones · 20 días disponibles"
    );
    let sick = balance("enfermedad", "Enfermedad", None);
    assert_eq!(type_option_in(&sick, Some(2027)), "Enfermedad · sin tope");
    let left = request_summary_in(Some(&twenty), "2027-10-04", "2027-10-08", Some(2027)).unwrap();
    assert_eq!(
        left.detail,
        "El saldo restante del período 2027 será de 15 días · Volvés el lunes 11 de octubre."
    );
    let over = request_summary_in(Some(&twenty), "2027-10-04", "2027-10-31", Some(2027)).unwrap();
    assert!(over.over);
    assert!(
        over.detail
            .starts_with("Supera tu saldo disponible de 20 días del período 2027 · "),
        "{}",
        over.detail
    );
    let here = request_summary_in(Some(&twenty), "2027-01-04", "2027-01-08", None).unwrap();
    assert!(here.detail.starts_with("El saldo restante será de 15 días"));
}

/// The open drawer for Vacaciones from `start` to `end`, with `answer`
/// already kept by the page.
fn drawer(start: &'static str, end: &'static str, answer: Option<(i32, i64)>) -> String {
    Owner::new().with(move || {
        let cache = PeriodBalances::new();
        if let Some((period, remaining)) = answer {
            let balances = vec![balance("vacaciones", "Vacaciones", Some(remaining))];
            cache.answered((String::new(), period, 0), Ok(balances));
        }
        provide_context(cache);
        let form = RequestForm::new();
        form.leave_type.set("vacaciones".into());
        form.start.set(start.into());
        form.end.set(end.into());
        let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
        view! { <RequestDrawer open data=data() refresh form/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_drawer_uses_the_balance_of_the_start_date_period() {
    // October 2027: the answer for 2027 (20 left), named as such.
    let html = drawer("2027-10-04", "2027-10-08", Some((2027, 20)));
    assert!(
        html.contains(">Vacaciones · 20 días disponibles del período 2027</option>"),
        "{html}"
    );
    assert!(
        html.contains(">El saldo restante del período 2027 será de 15 días · Volvés el lunes 11 de octubre.</p>"),
        "{html}"
    );
    assert!(
        html.contains(">Se descuentan días corridos de tu saldo del período 2027.</p>"),
        "{html}"
    );
    // The period in force: its own balance, no period named.
    let html = drawer("2027-01-04", "2027-01-08", Some((2027, 20)));
    assert!(
        html.contains(">Vacaciones · 9 días disponibles</option>"),
        "{html}"
    );
    assert!(html.contains("El saldo restante será de 4 días"), "{html}");
}

#[test]
fn no_estimate_from_an_answer_about_another_period() {
    // Only an answer about 2028 is kept: 2027's is still on its way.
    for answer in [Some((2028, 20)), None] {
        let html = drawer("2027-10-04", "2027-10-08", answer);
        assert!(!html.contains("días disponibles"), "{html}");
        assert!(!html.contains("El saldo restante"), "{html}");
        assert!(html.contains(">Vacaciones</option>"), "{html}");
        assert!(
            html.contains(">Estás solicitando 5 días corridos</p>"),
            "{html}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn balances_of_another_period_only_for_the_person_or_who_requests_for_them(
    pool: sqlx::PgPool,
) {
    let t = team(&pool).await;
    let next = period() + 1;
    let said = |result: Result<MyBalances, leptos::prelude::ServerFnError>| match result {
        Ok(data) => format!("ok {}", data.period),
        Err(err) => super::request::error_text(&err),
    };
    // The person, for herself.
    let rita = auth(&pool, "rita@nexo.test").await;
    let own = ssr::balances_in_period(&pool, &rita, "", &next.to_string()).await;
    assert_eq!(said(own), format!("ok {next}"));
    // Her leader, and an admin, for her.
    for email in ["lidia@nexo.test", "admin@nexo.test"] {
        let viewer = auth(&pool, email).await;
        let theirs =
            ssr::balances_in_period(&pool, &viewer, &t.rita.to_string(), &next.to_string()).await;
        assert_eq!(said(theirs), format!("ok {next}"), "{email}");
    }
    // A colleague, another team's leader, an unknown id: denied alike.
    let denied = "No tenés permisos para esta acción.";
    for (email, id) in [
        ("raul@nexo.test", t.rita.to_string()),
        ("otto@nexo.test", t.rita.to_string()),
        ("lidia@nexo.test", uuid::Uuid::new_v4().to_string()),
    ] {
        let viewer = auth(&pool, email).await;
        let answer = ssr::balances_in_period(&pool, &viewer, &id, &next.to_string()).await;
        assert_eq!(said(answer), denied, "{email}");
    }
    // A period far from the one in force.
    let far = ssr::balances_in_period(&pool, &rita, "", &(period() + 60).to_string()).await;
    assert_eq!(said(far), "Período inválido.");
    let _ = DEMO_ORG_ID;
}

#[sqlx::test(migrations = "./migrations")]
async fn own_id_is_oneself_and_any_malformed_period_is_invalid(pool: sqlx::PgPool) {
    use leptos::server_fn::ServerFn;
    let t = team(&pool).await;
    let app = super::tests::app(pool.clone());
    let ask = |session: String, who: String, period: String| {
        let app = app.clone();
        async move {
            let body = super::tests::form_body(&[("employee_id", &who), ("period", &period)]);
            let (status, _, text) = super::tests::post(
                &app,
                super::data::LeaveBalancesInPeriod::PATH,
                &body,
                Some(&session),
            )
            .await;
            (status.as_u16(), text)
        }
    };
    let next = (period() + 1).to_string();
    // Their own id, sent explicitly, is the same as asking for oneself:
    // an employee and a leader (who does not manage themselves).
    for (email, id) in [("rita@nexo.test", t.rita), ("lidia@nexo.test", t.lidia)] {
        let session = super::tests::login(&app, email).await;
        let (status, text) = ask(session.clone(), id.to_string(), next.clone()).await;
        assert_eq!(status, 200, "{email}: {text}");
        let data: MyBalances = leptos::serde_json::from_str(&text).unwrap();
        assert_eq!(data.period, period() + 1, "{email}");
        let (_, empty) = ask(session, String::new(), next.clone()).await;
        assert_eq!(empty, text, "{email}: the same as asking with no id");
    }
    // Malformed periods get the same answer as one out of range.
    let session = super::tests::login(&app, "rita@nexo.test").await;
    let far = (period() + 60).to_string();
    let (status, expected) = ask(session.clone(), String::new(), far).await;
    assert_eq!(status, 500);
    assert!(expected.contains("Período inválido."), "{expected}");
    for malformed in ["abc", "", "99999999999", "-2147483648", "2026.5"] {
        let (status, text) = ask(session.clone(), String::new(), malformed.into()).await;
        assert_eq!(
            (status, text.as_str()),
            (500, expected.as_str()),
            "{malformed:?}"
        );
    }
}

//! The request warnings in both drawers and in the detail payload (S5 of
//! `odd/tasks/vacaciones-periodo-lct.md`): one warning-tone callout above
//! the actions, never a disabled button; creating and approving keep
//! working with every warning present.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use leptos::prelude::*;
use uuid::Uuid;

use super::data::{LeaveBalance, MyBalances};
use super::detail::{ssr as detail, RequestDetail, Requester};
use super::detail_view::{DetailState, RequestDetailDrawer};
use super::gestion_tests::{auth, team};
use super::request::{RequestDrawer, RequestForm};
use super::team::{MemberBalances, TeamBalances};
use super::tests::{insert_request, type_id};
use crate::leaves::policy::LeavePolicy;
use crate::leaves::warnings::{LeaveWarning, WarningRules};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, nesting_violations, open_tags};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// The law's thresholds, asked on Monday May 3 2027.
fn rules() -> WarningRules {
    WarningRules {
        advice: LeavePolicy::default().advice,
        today: date(2027, 5, 3),
        blocked: Vec::new(),
    }
}

/// Tuesday May 4 – Thursday May 6 2027 asked on May 3: every warning.
const EVERY: [&str; 4] = [
    "No empieza un lunes. La ley pide que las vacaciones empiecen un lunes o el día hábil \
     siguiente.",
    "Es un tramo de 3 días. Los tramos de menos de 7 días necesitan acuerdo.",
    "Cae fuera del período habitual de vacaciones (1 de octubre al 30 de abril).",
    "Se pide con 1 día de anticipación (lo habitual son 30).",
];

fn balance(code: &str, name: &str, deducts: bool) -> LeaveBalance {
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
        deducts_balance: deducts,
        base_days: 14,
        carried_days: 0,
        total_days: 14,
        remaining_days: deducts.then_some(14),
        carried_left_days: 0,
        carried_older: false,
        used_days: 0,
        pending_days: 0,
    }
}

fn balances() -> Vec<LeaveBalance> {
    vec![
        balance("vacaciones", "Vacaciones", true),
        balance("enfermedad", "Enfermedad", false),
    ]
}

/// Period 2026 in force (until Sep 30 2027).
fn data(balances: Vec<LeaveBalance>) -> MyBalances {
    MyBalances {
        hours_bank: None,
        period: 2026,
        period_end: date(2027, 9, 30),
        period_start: None,
        projected: None,
        balances,
        warning_rules: rules(),
        approver: None,
    }
}

/// The drawer (own, or on behalf of its only member) with `values` as
/// type, start and end.
fn drawer(behalf: bool, values: [&'static str; 3]) -> String {
    Owner::new().with(move || {
        let form = RequestForm::new();
        for (field, value) in [form.leave_type, form.start, form.end]
            .into_iter()
            .zip(values)
        {
            field.set(value.to_owned());
        }
        let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
        if behalf {
            let member = MemberBalances {
                id: Uuid::new_v4(),
                name: "Rita Ríos".into(),
                email: "rita@nexo.test".into(),
                area: "Ventas".into(),
                balances: balances(),
            };
            form.person.set(member.id.to_string());
            let team = TeamBalances {
                period: 2026,
                period_end: date(2027, 9, 30),
                members: vec![member],
                warning_rules: rules(),
                viewer_is_admin: false,
                viewer_legajo: None,
            };
            let data = data(Vec::new());
            view! { <RequestDrawer open data refresh form team/> }
                .into_view()
                .to_html()
        } else {
            let data = data(balances());
            view! { <RequestDrawer open data refresh form/> }
                .into_view()
                .to_html()
        }
    })
}

/// The lines of the warnings callout, if it is there, checking its tone.
fn callout_lines(html: &str) -> Option<Vec<String>> {
    let tag = *open_tags(html, r#"data-callout="avisos""#).first()?;
    assert_eq!(attr(tag, "data-tone"), Some("warning"), "{tag}");
    assert!(has_class(tag, "bg-warning-subtle"), "{tag}");
    assert!(has_class(tag, "text-warning-fg"), "{tag}");
    let start = html.find(r#"data-callout="avisos""#)?;
    let block = &html[start..start + html[start..].find("</ul>")?];
    Some(
        block
            .split("<li")
            .skip(1)
            .map(|item| {
                let text = &item[item.find('>').unwrap() + 1..];
                text[..text.find("</li>").unwrap()].to_owned()
            })
            .collect(),
    )
}

#[test]
fn the_request_drawer_lists_the_warnings_above_an_enabled_submit() {
    for behalf in [false, true] {
        let html = drawer(behalf, ["vacaciones", "2027-05-04", "2027-05-06"]);
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert_eq!(callout_lines(&html), Some(EVERY.map(String::from).to_vec()));
        let submit = open_tags(&html, r#"type="submit""#)[0];
        assert!(!submit.contains(" disabled"), "{behalf}: {submit}");
        // One callout, with the summary and the área notice, above the
        // submit.
        assert_eq!(open_tags(&html, r#"data-callout="avisos""#).len(), 1);
        let order = [
            html.find(r#"data-callout="resumen""#).unwrap(),
            html.find(r#"data-callout="avisos""#).unwrap(),
            html.find(r#"type="submit""#).unwrap(),
        ];
        assert!(order.is_sorted(), "{behalf}");
    }
}

#[test]
fn the_request_drawer_warns_only_for_vacations_with_complete_dates() {
    for behalf in [false, true] {
        // A type that does not deduct balance.
        let html = drawer(behalf, ["enfermedad", "2027-05-04", "2027-05-06"]);
        assert_eq!(callout_lines(&html), None, "{behalf}");
        // Nothing to say about a Monday fortnight in October.
        let html = drawer(behalf, ["vacaciones", "2027-10-04", "2027-10-17"]);
        assert_eq!(callout_lines(&html), None, "{behalf}");
        // Not before the dates are valid.
        let html = drawer(behalf, ["vacaciones", "2027-05-04", ""]);
        assert_eq!(callout_lines(&html), None, "{behalf}");
        // Only what applies: a short Monday stretch asked early enough.
        let html = drawer(behalf, ["vacaciones", "2027-10-04", "2027-10-06"]);
        assert_eq!(callout_lines(&html), Some(vec![EVERY[1].to_owned()]));
    }
}

/// A pending request as an approver sees it, with `warnings`.
fn detail_with(warnings: Vec<LeaveWarning>, approver: bool) -> String {
    let detail = RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        id: Uuid::new_v4(),
        leave_type_name: "Vacaciones".into(),
        status: "pending".into(),
        start_date: date(2027, 5, 4),
        end_date: date(2027, 5, 6),
        days: 3,
        requested_on: date(2027, 5, 3),
        reason: None,
        responder: "Lidia Prueba".into(),
        responder_until: None,
        requester: approver.then(|| Requester {
            id: Uuid::new_v4(),
            name: "Rita Prueba".into(),
            area: "Operaciones".into(),
        }),
        balance: None,
        can_decide: approver,
        can_cancel: !approver,
        as_admin: false,
        warnings,
        cancellation: None,
        exception: None,
        loaded_by: None,
        resolution: Default::default(),
    };
    Owner::new().with(move || {
        let state = DetailState::new();
        state.selected.set(Some(detail.id.to_string()));
        state.loaded.set(Some(Ok(detail)));
        let refresh = RwSignal::new(0);
        view! { <RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_approver_detail_lists_the_warnings_and_still_decides() {
    let every = rules().for_dates("2027-05-04", "2027-05-06", true);
    let html = detail_with(every, true);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert_eq!(callout_lines(&html), Some(EVERY.map(String::from).to_vec()));
    let buttons: Vec<&str> = ["Rechazar", "Aprobar"]
        .iter()
        .map(|label| {
            let end = html.find(&format!(">{label}")).unwrap();
            let start = html[..end].rfind("<button").unwrap();
            &html[start..end]
        })
        .collect();
    for button in &buttons {
        assert!(!button.contains(" disabled"), "{button}");
    }
    let order = [
        html.find(r#"data-callout="avisos""#).unwrap(),
        html.find(">Aprobar").unwrap(),
    ];
    assert!(order.is_sorted());
    // Without warnings, no callout; the owner's view never has one.
    assert_eq!(callout_lines(&detail_with(Vec::new(), true)), None);
    assert_eq!(callout_lines(&detail_with(Vec::new(), false)), None);
}

/// Rita's vacation (or of `code`) from Tuesday to Thursday of the `week`-th
/// week after Tuesday May 7 2030 (May to September: outside the usual
/// window), asked `notice` days before at noon. Each request of a test
/// takes its own week: a person's never share a day (S1 of
/// `odd/tasks/vacaciones-cierre.md`).
async fn rita_asks(pool: &sqlx::PgPool, rita: Uuid, code: &str, notice: i64, week: i64) -> Uuid {
    let kind = type_id(pool, DEMO_ORG_ID, code).await;
    let start = date(2030, 5, 7) + Duration::weeks(week);
    let end = start + Duration::days(2);
    let id = insert_request(pool, DEMO_ORG_ID, rita, kind, (start, end), "pending", None).await;
    let asked = (start - Duration::days(notice))
        .and_hms_opt(12, 0, 0)
        .unwrap();
    sqlx::query("UPDATE leave_requests SET created_at = $2::timestamp WHERE id = $1")
        .bind(id)
        .bind(asked)
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn warnings_for(pool: &sqlx::PgPool, email: &str, id: Uuid) -> Vec<String> {
    let user = auth(pool, email).await;
    let found = detail::detail(pool, &user, &id.to_string()).await.unwrap();
    found.warnings.iter().map(LeaveWarning::text).collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_detail_payload_warns_the_approvers_of_pending_vacations(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let late = rita_asks(&pool, t.rita, "vacaciones", 29, 0).await;
    let notice =
        |days: i64| format!("Se pide con {days} días de anticipación (lo habitual son 30).");
    let first_three: Vec<String> = [
        "No empieza un lunes. La ley pide que las vacaciones empiecen un lunes o el día hábil \
         siguiente.",
        "Es un tramo de 3 días. Los tramos de menos de 7 días necesitan acuerdo.",
        "Cae fuera del período habitual de vacaciones (1 de octubre al 30 de abril).",
    ]
    .map(String::from)
    .to_vec();
    let mut every = first_three.clone();
    every.push(notice(29));
    // Her leader and an admin; the notice counts from the day it was asked.
    for email in ["lidia@nexo.test", "admin@nexo.test"] {
        assert_eq!(warnings_for(&pool, email, late).await, every, "{email}");
    }
    let early = rita_asks(&pool, t.rita, "vacaciones", 30, 1).await;
    assert_eq!(
        warnings_for(&pool, "lidia@nexo.test", early).await,
        first_three
    );
    // Not in her own view, not for a type that does not deduct, not once
    // decided.
    assert_eq!(
        warnings_for(&pool, "rita@nexo.test", late).await,
        Vec::<String>::new()
    );
    let sick = rita_asks(&pool, t.rita, "enfermedad", 1, 2).await;
    assert_eq!(
        warnings_for(&pool, "lidia@nexo.test", sick).await,
        Vec::<String>::new()
    );
    sqlx::query("UPDATE leave_requests SET status = 'rejected' WHERE id = $1")
        .bind(late)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        warnings_for(&pool, "lidia@nexo.test", late).await,
        Vec::<String>::new()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_with_every_warning_is_created_and_approved(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    // A long-tenured person (21 days every period, nothing taken).
    sqlx::query("UPDATE employees SET hire_date = '2015-01-05' WHERE id = $1")
        .bind(t.rita)
        .execute(&pool)
        .await
        .unwrap();
    // The last Tuesday from May to September before today: not a Monday,
    // outside the window and already started (no notice at all).
    let today = crate::leaves::clock::today(&pool, crate::tenant::DEMO_ORG_ID)
        .await
        .unwrap();
    let start = (1..800)
        .map(|back| today - Duration::days(back))
        .find(|day| day.weekday() == Weekday::Tue && (5..=9).contains(&day.month()))
        .unwrap();
    let input = crate::leaves::LeaveRequestInput {
        hours: None,
        leave_type_code: "vacaciones".into(),
        start_date: start.to_string(),
        end_date: (start + Duration::days(2)).to_string(),
        reason: None,
    };
    // Already started: only RR.HH. loads it (S2 of `vacaciones-cierre`).
    let admin = auth(&pool, "admin@nexo.test").await;
    let id = super::team::ssr::create_for(&pool, &admin, &t.rita.to_string(), &input)
        .await
        .unwrap();
    assert_eq!(warnings_for(&pool, "lidia@nexo.test", id).await.len(), 4);
    let lidia = auth(&pool, "lidia@nexo.test").await;
    crate::leaves::ssr::decide(&pool, &lidia, id, true)
        .await
        .unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "approved");
}

/// The drawer's warnings for `code` from May 7 to May 9 2030, with the
/// balances the server serves.
fn drawer_lines(data: MyBalances, code: &'static str) -> Option<Vec<String>> {
    let html = Owner::new().with(move || {
        let form = RequestForm::new();
        form.leave_type.set(code.into());
        form.start.set("2030-05-07".into());
        form.end.set("2030-05-09".into());
        let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
        view! { <RequestDrawer open data refresh form/> }
            .into_view()
            .to_html()
    });
    callout_lines(&html)
}

/// R3-deducts-proxy: the drawer and the approver's detail decide the
/// warnings from the same field, the type's `leave_types.deducts_balance`,
/// also for a company type other than Vacaciones (one that deducts and
/// one that does not).
#[sqlx::test(migrations = "./migrations")]
async fn the_drawer_and_the_detail_share_the_types_deducts_balance(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    super::tests::add_type(&pool, DEMO_ORG_ID, "estudio", "Estudio", true).await;
    super::tests::add_type(&pool, DEMO_ORG_ID, "mudanza", "Mudanza", false).await;
    let data = super::data::ssr::balances(&pool, DEMO_ORG_ID, t.rita, super::tests::period())
        .await
        .unwrap();
    // The balances carry each type's own column.
    for b in &data.balances {
        let stored: bool = sqlx::query_scalar(
            "SELECT deducts_balance FROM leave_types WHERE tenant_id = $1 AND code = $2",
        )
        .bind(DEMO_ORG_ID)
        .bind(&b.code)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(b.deducts_balance, stored, "{}", b.code);
    }
    let lines: Vec<String> = EVERY[..3].iter().map(|s| s.to_string()).collect();
    for (week, (code, deducts)) in (0..).zip([
        ("vacaciones", true),
        ("estudio", true),
        ("enfermedad", false),
        ("mudanza", false),
    ]) {
        let offered = data.balances.iter().find(|b| b.code == code).unwrap();
        assert_eq!(offered.deducts_balance, deducts, "{code}");
        // Tue–Thu, outside the window, asked well ahead: three warnings
        // when the type deducts, none otherwise, in both places.
        let expected = deducts.then(|| lines.clone());
        assert_eq!(drawer_lines(data.clone(), code), expected, "drawer {code}");
        let id = rita_asks(&pool, t.rita, code, 400, week).await;
        let detail = warnings_for(&pool, "lidia@nexo.test", id).await;
        assert_eq!(
            Some(detail).filter(|w| !w.is_empty()),
            expected,
            "detail {code}"
        );
    }
}

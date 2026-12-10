//! The per-type caps (S4 of `odd/tasks/licencias-referencia.md`): a capped
//! type has its own balance per cycle (cap − approved − pending), asking
//! or approving beyond it at "Impide pedir" is refused with the type and
//! what is left, cancelling, rejecting and annulling free it, every cycle
//! starts fresh, "Avisa" and uncapped types never refuse, and each company
//! counts only its own.

use chrono::{Days, NaiveDate};
use uuid::Uuid;

use super::hours_tests::{account, input, linked, person, said, today};
use super::ssr;
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;

/// Day `offset` of the cycle `ahead` cycles after the one in force: always
/// in the future, whatever today is.
fn cycle_day(ahead: i32, offset: u64) -> NaiveDate {
    let policy = super::policy::LeavePolicy::default();
    let period = policy.current_period(today()) + ahead;
    policy
        .period_bounds(period)
        .0
        .checked_add_days(Days::new(offset))
        .unwrap()
}

/// `count` days from day `offset` of the next cycle.
fn next(offset: u64, count: u64) -> (NaiveDate, NaiveDate) {
    let start = cycle_day(1, offset);
    (start, start.checked_add_days(Days::new(count - 1)).unwrap())
}

/// Sets the cap of `code` in `tenant`.
async fn cap(pool: &sqlx::PgPool, tenant: Uuid, code: &str, level: &str, amount: Option<i32>) {
    sqlx::query(
        "UPDATE leave_types SET cap_level = $3, cap_amount = $4, deducts_balance = FALSE \
         WHERE tenant_id = $1 AND code = $2",
    )
    .bind(tenant)
    .bind(code)
    .bind(level)
    .bind(amount)
    .execute(pool)
    .await
    .unwrap();
}

/// Asks `code` for `employee` from `start` to `end` in the demo company.
async fn ask(
    pool: &sqlx::PgPool,
    employee: Uuid,
    code: &str,
    (start, end): (NaiveDate, NaiveDate),
) -> Result<Uuid, leptos::prelude::ServerFnError> {
    ssr::create(pool, DEMO_ORG_ID, employee, &input(code, start, end, None)).await
}

async fn requests(pool: &sqlx::PgPool, employee: Uuid) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests WHERE employee_id = $1")
        .bind(employee)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn status(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

const STUDY_NONE_LEFT: &str =
    "Saldo insuficiente: la solicitud supera el tope de Días de estudio. Quedan 0 días en el ciclo.";

#[sqlx::test(migrations = "./migrations")]
async fn a_capped_type_takes_requests_up_to_its_cap_and_refuses_beyond(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;

    // Día de Cumpleaños: 1 day per cycle. Two days are over it.
    let over = ask(&pool, ana, "cumpleanos", next(0, 2)).await;
    assert_eq!(
        said(over),
        "Saldo insuficiente: la solicitud supera el tope de Día de Cumpleaños. \
         Quedan 1 día en el ciclo."
    );
    assert_eq!(requests(&pool, ana).await, 0, "nothing written");
    ask(&pool, ana, "cumpleanos", next(0, 1)).await.unwrap();

    // Días de estudio: 9 days. Within (5), exactly at it (4 more, the first
    // still pending), and one day beyond.
    ask(&pool, ana, "estudio", next(10, 5)).await.unwrap();
    ask(&pool, ana, "estudio", next(20, 4)).await.unwrap();
    let beyond = ask(&pool, ana, "estudio", next(30, 1)).await;
    assert_eq!(said(beyond), STUDY_NONE_LEFT);
    assert_eq!(
        requests(&pool, ana).await,
        3,
        "the refused one wrote nothing"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn cancelling_rejecting_and_annulling_free_the_cap(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    let own = linked(&pool, ana, "ana@topes.test", Role::Employee).await;
    let boss = account(&pool, "jefa@topes.test", Role::Admin).await;
    let full = "Saldo insuficiente: la solicitud supera el tope de Día de Cumpleaños. \
                Quedan 0 días en el ciclo.";

    // Pending counts.
    let first = ask(&pool, ana, "cumpleanos", next(0, 1)).await.unwrap();
    assert_eq!(said(ask(&pool, ana, "cumpleanos", next(2, 1)).await), full);

    // Cancelled: free again.
    ssr::cancel(&pool, &own, &first.to_string()).await.unwrap();
    let second = ask(&pool, ana, "cumpleanos", next(2, 1)).await.unwrap();

    // Rejected: free again.
    ssr::decide_with(&pool, &boss, second, false, Some("No corresponde"))
        .await
        .unwrap();
    let third = ask(&pool, ana, "cumpleanos", next(4, 1)).await.unwrap();

    // Approved: used.
    ssr::decide(&pool, &boss, third, true).await.unwrap();
    assert_eq!(said(ask(&pool, ana, "cumpleanos", next(6, 1)).await), full);

    // Annulled: free again.
    super::annul::ssr::annul(&pool, &boss, &third.to_string(), Some("Error de carga"))
        .await
        .unwrap();
    ask(&pool, ana, "cumpleanos", next(6, 1)).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn approving_rechecks_the_cap_under_the_balance_lock(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    let boss = account(&pool, "jefa@topes.test", Role::Admin).await;
    let a = ask(&pool, ana, "estudio", next(0, 5)).await.unwrap();
    let b = ask(&pool, ana, "estudio", next(10, 4)).await.unwrap();
    // RR.HH. lowers the cap: the two pending ones together exceed it.
    cap(&pool, DEMO_ORG_ID, "estudio", "block", Some(6)).await;

    // Both approvals at once: exactly one lands.
    let (first, second) = tokio::join!(
        ssr::decide(&pool, &boss, a, true),
        ssr::decide(&pool, &boss, b, true)
    );
    let outcomes = [said(first), said(second)];
    assert_eq!(
        outcomes.iter().filter(|said| *said == "ok").count(),
        1,
        "{outcomes:?}"
    );
    let statuses = [status(&pool, a).await, status(&pool, b).await];
    let refused = if statuses[0] == "approved" {
        &outcomes[1]
    } else {
        &outcomes[0]
    };
    let left = if statuses[0] == "approved" {
        "1 día"
    } else {
        "2 días"
    };
    assert_eq!(
        refused,
        &format!(
            "Saldo insuficiente: la solicitud supera el tope de Días de estudio. \
             Quedan {left} en el ciclo."
        )
    );
    assert!(statuses.contains(&"pending".to_owned()), "{statuses:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn every_cycle_starts_fresh(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    ask(&pool, ana, "cumpleanos", next(0, 1)).await.unwrap();
    let following = cycle_day(2, 0);
    ask(&pool, ana, "cumpleanos", (following, following))
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn warning_caps_and_uncapped_types_never_refuse(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    // Licencia por Enfermedad has no cap.
    ask(&pool, ana, "enfermedad", next(0, 30)).await.unwrap();
    ask(&pool, ana, "enfermedad", next(40, 30)).await.unwrap();
    // Días de estudio at "Avisa": beyond is taken.
    cap(&pool, DEMO_ORG_ID, "estudio", "warn", Some(2)).await;
    ask(&pool, ana, "estudio", next(80, 5)).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn an_hours_type_is_capped_in_hours(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name, unit, cap_level, cap_amount) \
         VALUES ($1, 'tramites', 'Trámites', 'hours', 'block', 8)",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let day = |offset| (cycle_day(1, offset), cycle_day(1, offset));
    let six = input("tramites", day(0).0, day(0).1, Some("6"));
    ssr::create(&pool, DEMO_ORG_ID, ana, &six).await.unwrap();
    let three = input("tramites", day(1).0, day(1).1, Some("3"));
    assert_eq!(
        said(ssr::create(&pool, DEMO_ORG_ID, ana, &three).await),
        "Saldo insuficiente: la solicitud supera el tope de Trámites. Quedan 2 h en el ciclo."
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn another_company_counts_only_its_own(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    ask(&pool, ana, "cumpleanos", next(0, 1)).await.unwrap();
    // Org B's catalog comes with its own caps; lowering the demo's leaves
    // them alone.
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org Topes', 'org-topes') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    cap(&pool, DEMO_ORG_ID, "estudio", "block", Some(1)).await;
    let theirs: (String, Option<i32>) = sqlx::query_as(
        "SELECT cap_level, cap_amount FROM leave_types WHERE tenant_id = $1 AND code = 'estudio'",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(theirs, ("block".to_owned(), Some(9)));
    // The same code, the same days, someone of org B: nothing used there.
    let input = crate::employees::EmployeeInput {
        first_name: "Beto".into(),
        last_name: "Prueba".into(),
        email: "beto@topes.test".into(),
        position: "Analista".into(),
        department_id: None,
        manager_id: None,
        location: None,
        phone: None,
        hire_date: today().to_string(),
        birth_date: None,
    };
    let beto = crate::employees::ssr::save(&pool, other, None, &input)
        .await
        .unwrap();
    let (start, end) = next(0, 1);
    ssr::create(
        &pool,
        other,
        beto,
        &super::hours_tests::input("cumpleanos", start, end, None),
    )
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_cards_count_the_cap_and_the_vacation_balance_ignores_it(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@topes.test").await;
    let boss = account(&pool, "jefa@topes.test", Role::Admin).await;
    let approved = ask(&pool, ana, "estudio", next(0, 2)).await.unwrap();
    ssr::decide(&pool, &boss, approved, true).await.unwrap();
    ask(&pool, ana, "estudio", next(10, 3)).await.unwrap();

    let period = super::policy::LeavePolicy::default().current_period(today()) + 1;
    let data = crate::vacaciones::data::ssr::balances(&pool, DEMO_ORG_ID, ana, period)
        .await
        .unwrap();
    let study = data.balances.iter().find(|b| b.code == "estudio").unwrap();
    assert_eq!(
        (study.cap, study.cap_blocks, study.deducts_balance),
        (Some(9), true, false)
    );
    assert_eq!(
        (study.used_days, study.pending_days, study.remaining_days),
        (2, 3, Some(4)),
        "available = cap − approved − pending"
    );
    let vacation = data
        .balances
        .iter()
        .find(|b| b.code == "vacaciones")
        .unwrap();
    assert_eq!(vacation.cap, None);
    assert_eq!(
        vacation.remaining_days,
        Some(vacation.total_days),
        "Días de estudio no longer deducts from the vacation balance"
    );
}

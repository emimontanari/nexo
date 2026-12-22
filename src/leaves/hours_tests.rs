//! The units and the hours bank (S2, S3 of
//! `odd/tasks/licencias-referencia.md`): an hours request stores its hours
//! and consumes the bank on approval, annulling returns them, RR.HH. loads
//! extra hours (minutes internally, admin only, tenant-scoped), and the
//! company's switch hides and refuses the type.

use chrono::{Datelike, Days, NaiveDate};
use uuid::Uuid;

use super::hours::{self, ssr as bank};
use super::ssr;
use super::LeaveRequestInput;
use crate::auth::{AuthUser, Role};
use crate::employees::{ssr as legajo, EmployeeInput};
use crate::tenant::DEMO_ORG_ID;

/// A demo employee with `email`.
pub(super) async fn person(pool: &sqlx::PgPool, email: &str) -> Uuid {
    let input = EmployeeInput {
        first_name: "Ana".into(),
        last_name: "Prueba".into(),
        email: email.into(),
        position: "Analista".into(),
        department_id: None,
        manager_id: None,
        location: None,
        phone: None,
        // Mar 1 of the period's year: 14 days in force, whatever today is.
        hire_date: format!("{}-03-01", super::clock_tests::demo_today().year()),
        birth_date: None,
    };
    legajo::save(pool, DEMO_ORG_ID, None, &input).await.unwrap()
}

/// A user of the demo company with `role` and no legajo (an admin decides
/// every request; a leader decides nothing yet).
pub(super) async fn account(pool: &sqlx::PgPool, email: &str, role: Role) -> AuthUser {
    let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .fetch_one(pool)
    .await
    .unwrap();
    AuthUser {
        id,
        tenant_id: DEMO_ORG_ID,
        email: email.to_owned(),
        role,
        employee_id: None,
        employee_full_name: None,
    }
}

/// The account linked to `employee`, as the person themselves.
pub(super) async fn linked(
    pool: &sqlx::PgPool,
    employee: Uuid,
    email: &str,
    role: Role,
) -> AuthUser {
    let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .bind(employee)
    .fetch_one(pool)
    .await
    .unwrap();
    AuthUser {
        id,
        tenant_id: DEMO_ORG_ID,
        email: email.to_owned(),
        role,
        employee_id: Some(employee),
        employee_full_name: None,
    }
}

pub(super) fn today() -> NaiveDate {
    super::clock_tests::demo_today()
}

pub(super) fn future(days: u64) -> NaiveDate {
    today().checked_add_days(Days::new(days)).unwrap()
}

pub(super) fn input(
    code: &str,
    start: NaiveDate,
    end: NaiveDate,
    hours: Option<&str>,
) -> LeaveRequestInput {
    LeaveRequestInput {
        leave_type_code: code.into(),
        start_date: start.to_string(),
        end_date: end.to_string(),
        reason: None,
        hours: hours.map(str::to_owned),
    }
}

pub(super) fn said<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => match err {
            leptos::prelude::ServerFnError::ServerError(text) => text,
            other => other.to_string(),
        },
    }
}

/// The stored hours and unit of request `id`.
async fn stored(pool: &sqlx::PgPool, id: Uuid) -> (Option<i32>, String) {
    sqlx::query_as(
        "SELECT lr.hours, lt.unit FROM leave_requests lr \
         JOIN leave_types lt ON lt.id = lr.leave_type_id \
         WHERE lr.id = $1 AND lr.tenant_id = $2",
    )
    .bind(id)
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn minutes(pool: &sqlx::PgPool, employee: Uuid) -> i64 {
    let mut conn = pool.acquire().await.unwrap();
    bank::balance(&mut conn, DEMO_ORG_ID, employee)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn an_hours_request_needs_the_bank_and_consumes_and_returns_its_hours(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    let (start, end) = (future(10), future(12));

    // The bank is off: the type cannot be requested.
    let refused = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("bolsa_horas", start, end, Some("6")),
    )
    .await;
    assert_eq!(said(refused), hours::BANK_OFF);

    // A day type never takes hours, and an hours type always needs them.
    let days = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("vacaciones", start, end, Some("6")),
    )
    .await;
    assert_eq!(said(days), hours::HOURS_NOT_FOR_DAYS);

    bank::set_enabled(&pool, &boss, true).await.unwrap();
    let empty = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("bolsa_horas", start, end, None),
    )
    .await;
    assert_eq!(said(empty), hours::HOURS_INVALID);

    let id = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("bolsa_horas", start, end, Some("6")),
    )
    .await
    .unwrap();
    assert_eq!(stored(&pool, id).await, (Some(6), "hours".into()));

    // The detail of an hours request carries its hours, its unit and the
    // person's bank (S2, S3).
    let owner = linked(&pool, worker, "ana@horas.test", Role::Employee).await;
    let detail = crate::vacaciones::detail::ssr::detail(&pool, &owner, &id.to_string())
        .await
        .unwrap();
    assert_eq!(detail.leave_type_unit, "hours");
    assert_eq!(detail.hours, Some(6));
    assert!(detail.hours_bank.is_some());

    // The balance card carries the bank: 0 until RR.HH. loads hours.
    let period = ssr::current_period(&pool, DEMO_ORG_ID).await.unwrap();
    let data = crate::vacaciones::data::ssr::balances(&pool, DEMO_ORG_ID, worker, period)
        .await
        .unwrap();
    let card = data
        .balances
        .iter()
        .find(|balance| balance.code == "bolsa_horas")
        .expect("the bank type is offered");
    assert_eq!(card.unit, "hours");
    assert_eq!(card.bank_minutes, Some(0));
    assert!(data.hours_bank.is_some(), "the bank with its movements");

    // Approving it without hours in the bank is refused and writes nothing.
    let refused = ssr::decide(&pool, &boss, id, true).await;
    assert_eq!(said(refused), hours::NO_HOURS);
    let (status,): (String,) = sqlx::query_as("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "pending");
    assert_eq!(minutes(&pool, worker).await, 0);

    // RR.HH.'s extra hours feed the bank; the approval takes 6 h from it.
    bank::add_extra(
        &pool,
        &boss,
        &worker.to_string(),
        "6",
        "Horas extra de diciembre",
    )
    .await
    .unwrap();
    assert_eq!(minutes(&pool, worker).await, 6 * 60);
    ssr::decide(&pool, &boss, id, true).await.unwrap();
    assert_eq!(minutes(&pool, worker).await, 0);

    // Annulling it returns them, with its own movement.
    crate::leaves::annul::ssr::annul(&pool, &boss, &id.to_string(), Some("Se cargó por error"))
        .await
        .unwrap();
    assert_eq!(minutes(&pool, worker).await, 6 * 60);
    let mut conn = pool.acquire().await.unwrap();
    let zone = crate::leaves::clock::time_zone_in(&mut conn, DEMO_ORG_ID)
        .await
        .unwrap();
    let bank_now = bank::bank(&mut conn, DEMO_ORG_ID, worker, &zone)
        .await
        .unwrap();
    assert_eq!(bank_now.balance_minutes, 6 * 60);
    assert_eq!(bank_now.movements.len(), 3, "extra, use, return");
    assert_eq!(bank_now.movements[0].minutes, 6 * 60, "newest first");
    assert_eq!(bank_now.movements[1].minutes, -6 * 60);
    assert_eq!(bank_now.movements[2].minutes, 6 * 60);
}

#[sqlx::test(migrations = "./migrations")]
async fn extra_hours_are_admin_only_scoped_and_ordered_in_minutes(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    let leader = account(&pool, "lider@horas.test", Role::Leader).await;
    bank::set_enabled(&pool, &boss, true).await.unwrap();

    // Admin only.
    let denied = bank::add_extra(&pool, &leader, &worker.to_string(), "1", "Extra").await;
    assert_eq!(said(denied), "No tenés permisos para esta acción.");
    // The reason is required, and the hours are positive.
    for (hours, reason, expected) in [
        ("1", "   ", hours::REASON_REQUIRED),
        ("0", "Extra", hours::EXTRA_INVALID),
        ("-1", "Extra", hours::EXTRA_INVALID),
        ("1,25", "Extra", hours::EXTRA_INVALID),
    ] {
        let refused = bank::add_extra(&pool, &boss, &worker.to_string(), hours, reason).await;
        assert_eq!(said(refused), expected, "{hours} {reason:?}");
    }
    // Another company's person is never touched.
    let (other, other_person): (Uuid, Uuid) = sqlx::query_as(
        "WITH org AS (INSERT INTO organizations (name, slug) \
                       VALUES ('Org B horas', 'org-b-horas') RETURNING id) \
         INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         SELECT org.id, 'Bea', 'Ajena', 'bea@ajena.test', 'Analista', '2019-03-01' FROM org \
         RETURNING tenant_id, id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let refused = bank::add_extra(&pool, &boss, &other_person.to_string(), "1", "Extra").await;
    assert_eq!(said(refused), hours::PERSON_UNKNOWN);
    let untouched: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM employee_hours_bank WHERE tenant_id = $1 AND employee_id = $2",
    )
    .bind(other)
    .bind(other_person)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(untouched, 0);

    // Minutes, with a decimal: 1,5 + 2 = 3,5 h.
    bank::add_extra(&pool, &boss, &worker.to_string(), "1,5", "Primera carga")
        .await
        .unwrap();
    bank::add_extra(&pool, &boss, &worker.to_string(), "2", "Segunda carga")
        .await
        .unwrap();
    assert_eq!(minutes(&pool, worker).await, 210);
    // Both additions are logged in the policy history.
    let logged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_policy_changes \
         WHERE tenant_id = $1 AND field LIKE 'hours_extra:%'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(logged, 2);

    let mut conn = pool.acquire().await.unwrap();
    let zone = crate::leaves::clock::time_zone_in(&mut conn, DEMO_ORG_ID)
        .await
        .unwrap();
    let movements = bank::movements(&mut conn, DEMO_ORG_ID, worker, &zone)
        .await
        .unwrap();
    assert_eq!(movements.len(), 2);
    assert_eq!(movements[0].reason, "Segunda carga", "newest first");
    assert_eq!(movements[0].minutes, 120);
    assert_eq!(movements[1].reason, "Primera carga");
    assert_eq!(movements[1].minutes, 90);
    let company = bank::company_movements(&mut conn, DEMO_ORG_ID, &zone)
        .await
        .unwrap();
    assert_eq!(company.len(), 2);
    assert!(company.iter().all(|row| row.person == "Ana Prueba"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_switch_hides_the_type_and_refuses_requests_until_turned_on(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    let period = ssr::current_period(&pool, DEMO_ORG_ID).await.unwrap();
    let card = |data: &crate::vacaciones::data::MyBalances, code: &str| {
        data.balances.iter().any(|balance| balance.code == code)
    };

    // Off: the type is neither offered nor requestable.
    let data = crate::vacaciones::data::ssr::balances(&pool, DEMO_ORG_ID, worker, period)
        .await
        .unwrap();
    assert!(!card(&data, "bolsa_horas"), "hidden while off");
    assert!(data.hours_bank.is_none());
    let refused = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("bolsa_horas", future(20), future(20), Some("2")),
    )
    .await;
    assert_eq!(said(refused), hours::BANK_OFF);

    // On: it is offered with the person's bank, and the request is taken.
    bank::set_enabled(&pool, &boss, true).await.unwrap();
    let data = crate::vacaciones::data::ssr::balances(&pool, DEMO_ORG_ID, worker, period)
        .await
        .unwrap();
    assert!(card(&data, "bolsa_horas"), "offered while on");
    assert_eq!(
        data.balances
            .iter()
            .find(|balance| balance.code == "bolsa_horas")
            .unwrap()
            .bank_minutes,
        Some(0)
    );
    ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("bolsa_horas", future(20), future(20), Some("2")),
    )
    .await
    .unwrap();

    // Off again hides it, even for the person who used it.
    bank::set_enabled(&pool, &boss, false).await.unwrap();
    let data = crate::vacaciones::data::ssr::balances(&pool, DEMO_ORG_ID, worker, period)
        .await
        .unwrap();
    assert!(!card(&data, "bolsa_horas"));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_days_request_is_untouched_by_the_bank(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    let start = future(30);
    let end = start.checked_add_days(Days::new(2)).unwrap();
    let id = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("vacaciones", start, end, None),
    )
    .await
    .unwrap();
    assert_eq!(stored(&pool, id).await, (None, "days".into()));
    ssr::decide(&pool, &boss, id, true).await.unwrap();
    let period = ssr::current_period(&pool, DEMO_ORG_ID).await.unwrap();
    let summary = ssr::summary(&pool, DEMO_ORG_ID, worker, period)
        .await
        .unwrap();
    assert_eq!(summary.used_days, 3);
    assert_eq!(minutes(&pool, worker).await, 0, "the bank stays at 0");
}

#[test]
fn tables_and_the_csv_show_hours() {
    use crate::leaves::LeaveRequestView;
    use crate::vacaciones::team::{csv, TeamRequest};

    assert_eq!(
        crate::vacaciones::format::duration("hours", 1, Some(6)),
        "6 h"
    );
    assert_eq!(
        crate::vacaciones::format::duration("days", 7, None),
        "7 días"
    );
    let row = TeamRequest {
        request: LeaveRequestView {
            id: Uuid::new_v4(),
            leave_type_code: "bolsa_horas".into(),
            leave_type_name: "Bolsa de horas".into(),
            deducts_balance: false,
            start_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            days: 1,
            leave_type_unit: "hours".into(),
            hours: Some(6),
            reason: Some("Trámite".into()),
            status: "approved".into(),
            requested_on: NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
            requester_id: Uuid::new_v4(),
            requester_name: "Ana Prueba".into(),
            rejection_reason: None,
        },
        email: "ana@horas.test".into(),
        area: "Analista".into(),
        can_decide: false,
        can_cancel: false,
        exception: None,
        inactive: false,
        can_annul: false,
        annulment: None,
    };
    let text = csv(&[row]);
    assert!(text.contains(",6 h,Trámite,"), "{text}");
}

/// The minutes the approval of request `id` took from the bank, as stored.
async fn consumed(pool: &sqlx::PgPool, id: Uuid) -> Option<i32> {
    sqlx::query_scalar(
        "SELECT bank_minutes_consumed FROM leave_requests WHERE id = $1 AND tenant_id = $2",
    )
    .bind(id)
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn an_annulment_returns_exactly_what_the_approval_took(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    bank::set_enabled(&pool, &boss, true).await.unwrap();
    bank::add_extra(&pool, &boss, &worker.to_string(), "10", "Carga")
        .await
        .unwrap();
    let id = ssr::create(
        &pool,
        DEMO_ORG_ID,
        worker,
        &input("bolsa_horas", future(10), future(10), Some("6")),
    )
    .await
    .unwrap();
    assert_eq!(consumed(&pool, id).await, None, "pending takes nothing");
    ssr::decide(&pool, &boss, id, true).await.unwrap();
    assert_eq!(minutes(&pool, worker).await, 4 * 60);
    assert_eq!(consumed(&pool, id).await, Some(6 * 60));

    // The type is edited after the approval (its unit, and its code by
    // SQL): the annulment still returns the 6 h the approval took.
    sqlx::query(
        "UPDATE leave_types SET unit = 'days', code = 'bolsa_vieja' \
         WHERE tenant_id = $1 AND code = 'bolsa_horas'",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    crate::leaves::annul::ssr::annul(&pool, &boss, &id.to_string(), Some("Se cargó por error"))
        .await
        .unwrap();
    assert_eq!(minutes(&pool, worker).await, 10 * 60, "exactly the debit");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_approved_without_a_debit_refunds_nothing(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    bank::set_enabled(&pool, &boss, true).await.unwrap();
    bank::add_extra(&pool, &boss, &worker.to_string(), "2", "Carga")
        .await
        .unwrap();
    // Approved outside the approval (no debit), with 6 hours.
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status, hours) \
         SELECT $1, $2, id, $3, $3, 'approved', 6 FROM leave_types \
         WHERE tenant_id = $1 AND code = 'bolsa_horas' RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(worker)
    .bind(future(10))
    .fetch_one(&pool)
    .await
    .unwrap();
    crate::leaves::annul::ssr::annul(&pool, &boss, &id.to_string(), Some("Se cargó por error"))
        .await
        .unwrap();
    assert_eq!(minutes(&pool, worker).await, 2 * 60, "nothing was taken");
}

#[sqlx::test(migrations = false)]
async fn migration_0030_records_what_the_approved_bank_requests_took(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 29) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    let worker: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', 'ana@m0030.test', 'Analista', '2019-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let admin: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'jefe@m0030.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut ids = Vec::new();
    for (n, (code, status, hours)) in [
        ("bolsa_horas", "approved", Some(6)),
        ("bolsa_horas", "annulled", Some(3)),
        ("bolsa_horas", "pending", Some(2)),
        ("bolsa_horas", "rejected", Some(4)),
        ("vacaciones", "approved", None),
    ]
    .into_iter()
    .enumerate()
    {
        let day = future(10 + 2 * n as u64);
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status, hours, \
                  annulled_by, annulled_at, annulment_reason) \
             SELECT $1, $2, id, $4, $4, $5, $6, \
                    CASE WHEN $5 = 'annulled' THEN $7::uuid END, \
                    CASE WHEN $5 = 'annulled' THEN now() END, \
                    CASE WHEN $5 = 'annulled' THEN 'Error' END \
             FROM leave_types WHERE tenant_id = $1 AND code = $3 RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(worker)
        .bind(code)
        .bind(day)
        .bind(status)
        .bind(hours)
        .bind(admin)
        .fetch_one(&pool)
        .await
        .unwrap();
        ids.push(id);
    }
    for migration in migrator.iter().filter(|m| m.version >= 30) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    let mut stored = Vec::new();
    for id in &ids {
        stored.push(consumed(&pool, *id).await);
    }
    assert_eq!(stored, [Some(6 * 60), None, None, None, None]);
}

/// The person's visible movements and the company's, each summed, next to
/// the stored balance.
async fn sums(pool: &sqlx::PgPool, employee: Uuid) -> (i64, i64, i64) {
    let mut conn = pool.acquire().await.unwrap();
    let zone = crate::leaves::clock::time_zone_in(&mut conn, DEMO_ORG_ID)
        .await
        .unwrap();
    let own = bank::bank(&mut conn, DEMO_ORG_ID, employee, &zone)
        .await
        .unwrap();
    let company = bank::company_movements(&mut conn, DEMO_ORG_ID, &zone)
        .await
        .unwrap();
    (
        own.balance_minutes,
        own.movements.iter().map(|m| m.minutes).sum(),
        company.iter().map(|m| m.minutes).sum(),
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn the_movements_always_add_up_to_the_balance(pool: sqlx::PgPool) {
    let worker = person(&pool, "ana@horas.test").await;
    let boss = account(&pool, "jefe@horas.test", Role::Admin).await;
    bank::set_enabled(&pool, &boss, true).await.unwrap();
    bank::add_extra(&pool, &boss, &worker.to_string(), "10", "Carga")
        .await
        .unwrap();
    assert_eq!(sums(&pool, worker).await, (600, 600, 600), "extra hours");

    let mut approved = Vec::new();
    for (n, hours) in [(10, "6"), (12, "2")] {
        let id = ssr::create(
            &pool,
            DEMO_ORG_ID,
            worker,
            &input("bolsa_horas", future(n), future(n), Some(hours)),
        )
        .await
        .unwrap();
        ssr::decide(&pool, &boss, id, true).await.unwrap();
        approved.push(id);
    }
    assert_eq!(sums(&pool, worker).await, (120, 120, 120), "two approvals");

    // Approved without a debit (NULL): not a movement.
    sqlx::query(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status, hours, \
              approver_id, decided_at) \
         SELECT $1, $2, id, $3, $3, 'approved', 3, $4, now() FROM leave_types \
         WHERE tenant_id = $1 AND code = 'bolsa_horas'",
    )
    .bind(DEMO_ORG_ID)
    .bind(worker)
    .bind(future(14))
    .bind(boss.id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(sums(&pool, worker).await, (120, 120, 120), "no debit");

    // The type's unit and code change after the approvals: the debits
    // still show, with what was taken.
    sqlx::query(
        "UPDATE leave_types SET unit = 'days', code = 'bolsa_vieja' \
         WHERE tenant_id = $1 AND code = 'bolsa_horas'",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(sums(&pool, worker).await, (120, 120, 120), "type edited");

    // An annulment shows the debit and its refund with the same amount.
    crate::leaves::annul::ssr::annul(&pool, &boss, &approved[1].to_string(), Some("Error"))
        .await
        .unwrap();
    assert_eq!(sums(&pool, worker).await, (240, 240, 240), "annulled");
    let mut conn = pool.acquire().await.unwrap();
    let zone = crate::leaves::clock::time_zone_in(&mut conn, DEMO_ORG_ID)
        .await
        .unwrap();
    let mut seen: Vec<i64> = bank::movements(&mut conn, DEMO_ORG_ID, worker, &zone)
        .await
        .unwrap()
        .iter()
        .map(|m| m.minutes)
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, [-360, -120, 120, 600]);
}

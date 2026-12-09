//! The balance of a vacation period against the database (S1–S3 of
//! `odd/tasks/vacaciones-periodo-lct.md`), with explicit dates only.

use chrono::NaiveDate;
use uuid::Uuid;

use super::policy::CarryOver;
use super::{ssr, LeaveSummary};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

pub(super) use super::NO_BALANCE;

pub(super) fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// A legajo of `tenant` hired on `hire`.
pub(super) async fn person_in(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    hire: NaiveDate,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', $2, 'Analista', $3) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(hire)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// `tenant` joined Nexo on `day` (`organizations.created_at`, at the
/// midnight of `day` in its zone): unused days of periods before that one
/// never carry over.
pub(super) async fn joined(pool: &sqlx::PgPool, tenant: Uuid, day: NaiveDate) {
    sqlx::query(
        "UPDATE organizations SET created_at = $2::date::timestamp AT TIME ZONE time_zone \
         WHERE id = $1",
    )
    .bind(tenant)
    .bind(day)
    .execute(pool)
    .await
    .unwrap();
}

/// A legajo of the demo organization hired on `hire`.
pub(super) async fn person(pool: &sqlx::PgPool, email: &str, hire: NaiveDate) -> Uuid {
    person_in(pool, DEMO_ORG_ID, email, hire).await
}

/// An admin of `tenant` with their own legajo.
pub(super) async fn admin_in(pool: &sqlx::PgPool, tenant: Uuid) -> AuthUser {
    let email = format!("clara-{tenant}@nexo.dev");
    let employee = person_in(pool, tenant, &email, date(2015, 1, 5)).await;
    user_in(pool, tenant, employee, email).await
}

/// An admin user of `tenant` linked to `employee`.
pub(super) async fn user_in(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    employee: Uuid,
    email: String,
) -> AuthUser {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, 'x', 'admin', $3) RETURNING id",
    )
    .bind(tenant)
    .bind(&email)
    .bind(employee)
    .fetch_one(pool)
    .await
    .unwrap();
    AuthUser {
        id,
        tenant_id: tenant,
        email,
        role: Role::Admin,
        employee_id: Some(employee),
        employee_full_name: None,
    }
}

/// A new organization with a deducting `vacaciones` type and `rule` as
/// its carry-over policy.
pub(super) async fn org_with(pool: &sqlx::PgPool, slug: &str, rule: CarryOver) -> Uuid {
    let tenant: Uuid =
        sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
            .bind(slug)
            .fetch_one(pool)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
         VALUES ($1, 'vacaciones', 'Vacaciones', TRUE)
         ON CONFLICT DO NOTHING",
    )
    .bind(tenant)
    .execute(pool)
    .await
    .unwrap();
    // The rule from long before anyone was hired: a saved change, as the
    // admin page writes it.
    let rules = super::policy::BalanceRules {
        carry_over: rule,
        first_year: super::policy::FirstYear::Proportional,
    };
    super::policy_store::set_balance_rules(pool, tenant, 1900, rules).await;
    joined(pool, tenant, date(2020, 1, 2)).await;
    tenant
}

/// A vacation request of `employee` (in `tenant`) with `status`.
pub(super) async fn request_in(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    employee: Uuid,
    (start, end): (NaiveDate, NaiveDate),
    status: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
         SELECT $1, $2, id, $3, $4, $5 FROM leave_types \
         WHERE tenant_id = $1 AND code = 'vacaciones' RETURNING id",
    )
    .bind(tenant)
    .bind(employee)
    .bind(start)
    .bind(end)
    .bind(status)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A vacation request of a demo-organization `employee` with `status`.
pub(super) async fn request(
    pool: &sqlx::PgPool,
    employee: Uuid,
    dates: (NaiveDate, NaiveDate),
    status: &str,
) -> Uuid {
    request_in(pool, DEMO_ORG_ID, employee, dates, status).await
}

/// RR.HH.'s days for `employee` in period `period`.
async fn set_days(pool: &sqlx::PgPool, employee: Uuid, period: i32, days: i32) {
    sqlx::query(
        "INSERT INTO leave_entitlements (tenant_id, employee_id, year, days) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee)
    .bind(period)
    .bind(days)
    .execute(pool)
    .await
    .unwrap();
}

pub(super) async fn summary(pool: &sqlx::PgPool, employee: Uuid, period: i32) -> LeaveSummary {
    ssr::summary(pool, DEMO_ORG_ID, employee, period)
        .await
        .unwrap()
}

/// `(base, carried, available, used, pending, remaining)`.
pub(super) fn numbers(s: &LeaveSummary) -> (i64, i64, i64, i64, i64, i64) {
    (
        s.base_days,
        s.carried_days,
        s.total_days,
        s.used_days,
        s.pending_days,
        s.remaining_days,
    )
}

pub(super) async fn status(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_is_charged_once_to_the_period_of_its_start(pool: sqlx::PgPool) {
    // Hired Mar 3 2025: 14 days in 2025 (unused, all carried) and 2026.
    joined(&pool, DEMO_ORG_ID, date(2020, 1, 2)).await;
    let ana = person(&pool, "ana@nexo.dev", date(2025, 3, 3)).await;
    // Dec 28 – Jan 3 (7 days) and a February one (3): both of 2026.
    request(
        &pool,
        ana,
        (date(2026, 12, 28), date(2027, 1, 3)),
        "approved",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2027, 2, 10), date(2027, 2, 12)),
        "approved",
    )
    .await;
    // Sep 30 is still 2025; Oct 1 is already 2026.
    request(
        &pool,
        ana,
        (date(2026, 9, 28), date(2026, 9, 30)),
        "pending",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2026, 10, 1), date(2026, 10, 2)),
        "pending",
    )
    .await;

    let p2026 = summary(&pool, ana, 2026).await;
    assert_eq!((p2026.period, p2026.period_end), (2026, date(2027, 9, 30)));
    assert_eq!(numbers(&p2026), (14, 14, 28, 10, 2, 18));
    // The 10 taken come out of the carried 14 first.
    assert_eq!((p2026.carried_left_days, p2026.carried_older), (4, false));
    let p2025 = summary(&pool, ana, 2025).await;
    assert_eq!((p2025.used_days, p2025.pending_days), (0, 3));
    let p2027 = summary(&pool, ana, 2027).await;
    assert_eq!((p2027.used_days, p2027.pending_days), (0, 0));
}

#[sqlx::test(migrations = "./migrations")]
async fn seniority_proportional_days_and_the_override_row_set_the_base(pool: sqlx::PgPool) {
    // Exactly 10 years at Dec 31 2026: still 21.
    let senior = person(&pool, "senior@nexo.dev", date(2016, 12, 31)).await;
    let computed = summary(&pool, senior, 2026).await;
    assert_eq!(computed.base_days, 21);
    // RR.HH.'s row for 2026 replaces the base only; the carry-over stays.
    set_days(&pool, senior, 2026, 30).await;
    let manual = summary(&pool, senior, 2026).await;
    assert_eq!(
        (manual.base_days, manual.carried_days, manual.total_days),
        (30, computed.carried_days, 30 + computed.carried_days)
    );
    // Hired Dec 1 2026: 23 weekdays, 1 day; nothing in 2025.
    let new = person(&pool, "new@nexo.dev", date(2026, 12, 1)).await;
    assert_eq!(
        numbers(&summary(&pool, new, 2026).await),
        (1, 0, 1, 0, 0, 1)
    );
    // Hired Jan 2 2027: nothing for 2026.
    let later = person(&pool, "later@nexo.dev", date(2027, 1, 2)).await;
    assert_eq!(
        numbers(&summary(&pool, later, 2026).await),
        (0, 0, 0, 0, 0, 0)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn unused_days_accumulate_from_the_hire_date(pool: sqlx::PgPool) {
    // Hired Mar 1 2023: 2023 left 4 of 14, 2024 took 12 (those 4 first)
    // and left 6, 2025 left its 14: 20 reach 2026, some from 2024.
    joined(&pool, DEMO_ORG_ID, date(2020, 1, 2)).await;
    let ana = person(&pool, "ana@nexo.dev", date(2023, 3, 1)).await;
    request(
        &pool,
        ana,
        (date(2023, 11, 6), date(2023, 11, 15)),
        "approved",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2024, 11, 4), date(2024, 11, 15)),
        "approved",
    )
    .await;
    // Rejected and cancelled requests never count.
    request(
        &pool,
        ana,
        (date(2025, 11, 3), date(2025, 11, 7)),
        "rejected",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2025, 11, 10), date(2025, 11, 14)),
        "cancelled",
    )
    .await;
    let p2026 = summary(&pool, ana, 2026).await;
    assert_eq!(numbers(&p2026), (14, 20, 34, 0, 0, 34));
    assert_eq!((p2026.carried_left_days, p2026.carried_older), (20, true));
    // RR.HH. gave 2024 30 days: 30 - 8 = 22 of them pass, plus 2025's 14.
    set_days(&pool, ana, 2024, 30).await;
    assert_eq!(
        numbers(&summary(&pool, ana, 2026).await),
        (14, 36, 50, 0, 0, 50)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn nothing_carries_from_before_the_company_joined_nexo(pool: sqlx::PgPool) {
    // The company joined on Nov 15 2026 (period 2026); Ana was hired in
    // 2019 (21 days a period): 2019–2025 are unknown, nothing carries.
    joined(&pool, DEMO_ORG_ID, date(2026, 11, 15)).await;
    let ana = person(&pool, "ana@nexo.dev", date(2019, 3, 1)).await;
    request(
        &pool,
        ana,
        (date(2025, 11, 3), date(2025, 11, 7)),
        "approved",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2026, 11, 2), date(2026, 11, 6)),
        "approved",
    )
    .await;
    assert_eq!(
        numbers(&summary(&pool, ana, 2026).await),
        (21, 0, 21, 5, 0, 16)
    );
    // The next period accumulates as usual: 21 + the 16 left.
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (21, 16, 37, 0, 0, 37)
    );
    // Hired after the company joined: from the hire's period (nothing of
    // 2026, 14 days in 2027 that 2028 keeps).
    let new = person(&pool, "new@nexo.dev", date(2027, 3, 1)).await;
    assert_eq!(
        numbers(&summary(&pool, new, 2028).await),
        (14, 14, 28, 0, 0, 28)
    );
    // RR.HH.'s opening balance: a row for the first period, unused, passes.
    set_days(&pool, ana, 2026, 40).await;
    assert_eq!(
        numbers(&summary(&pool, ana, 2027).await),
        (21, 35, 56, 0, 0, 56)
    );
}

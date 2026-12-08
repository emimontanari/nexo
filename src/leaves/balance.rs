//! The vacation balance of people for one period, read from the database
//! (S1–S3 of `odd/tasks/vacaciones-periodo-lct.md`). The facts of any
//! number of people come from three queries (hire dates with the
//! company's first day in Nexo and the opening balance of S7, RR.HH.'s
//! rows, deducting requests since
//! the earliest period that can still carry over), whatever the team size
//! or the number of periods; the math is [`super::carry`]'s.

use std::collections::HashMap;

use chrono::NaiveDate;
use leptos::prelude::*;
use sqlx::PgConnection;
use uuid::Uuid;

use super::carry::PersonFacts;
use super::policy::LeavePolicy;
use super::policy_store::policy_for;
use super::LeaveSummary;

/// What is known of each of `employee_ids` in `tenant_id` to balance
/// period `period` and, with `until` (`None`: every later one), the
/// periods up to it: hire date, the company's first day in Nexo and the
/// opening balance (S7),
/// RR.HH.'s rows and the deducting requests since the earliest period that
/// can still carry over. A deducting request counts in the period of its
/// start date, whole (S1). Only rows of the tenant typed with its own
/// catalog count. `leave_entitlements.year` holds the period P of RR.HH.'s
/// manual days (the column keeps its old name).
async fn load_facts(
    conn: &mut PgConnection,
    policy: &LeavePolicy,
    tenant_id: Uuid,
    employee_ids: &[Uuid],
    period: i32,
    until: Option<i32>,
) -> Result<HashMap<Uuid, PersonFacts>, ServerFnError> {
    // The company's first day is the day it joined in its own zone (S3 of
    // `odd/tasks/zona-horaria-empresa.md`).
    let zone = super::clock::time_zone_in(&mut *conn, tenant_id).await?;
    let people: Vec<(Uuid, NaiveDate, NaiveDate, i64)> = sqlx::query_as(
        "SELECT e.id, e.hire_date, (o.created_at AT TIME ZONE $3)::date, \
                e.opening_leave_days::bigint \
         FROM employees e \
         JOIN organizations o ON o.id = e.tenant_id \
         WHERE e.tenant_id = $1 AND e.id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(employee_ids)
    .bind(&zone)
    .fetch_all(&mut *conn)
    .await?;
    let mut facts: HashMap<Uuid, PersonFacts> = HashMap::new();
    for (id, hire, since, opening) in people {
        let person = facts.entry(id).or_default();
        person.hire_date = Some(hire);
        person.company_since = Some(since);
        person.opening_days = opening;
    }
    // How far back requests matter: the earliest period that carries over
    // when some period carries every unused day, otherwise P-1.
    let mut from = policy.period_bounds(period - 1).0;
    if policy.ever_carries_all() {
        for person in facts.values() {
            if let Some(first) = policy.carry_start(person) {
                from = from.min(policy.period_bounds(first).0);
            }
        }
    }
    let end = until.map(|last| policy.period_bounds(last).1);

    let overrides: Vec<(Uuid, i32, i64)> = sqlx::query_as(
        "SELECT employee_id, year, days::bigint FROM leave_entitlements \
         WHERE tenant_id = $1 AND employee_id = ANY($2) AND ($3::int IS NULL OR year <= $3)",
    )
    .bind(tenant_id)
    .bind(employee_ids)
    .bind(until)
    .fetch_all(&mut *conn)
    .await?;
    for (id, year, days) in overrides {
        facts.entry(id).or_default().overrides.insert(year, days);
    }

    let requests: Vec<(Uuid, NaiveDate, i64, String)> = sqlx::query_as(
        "SELECT lr.employee_id, lr.start_date, (lr.end_date - lr.start_date + 1)::bigint, \
                lr.status \
         FROM leave_requests lr \
         JOIN leave_types lt ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
         WHERE lr.tenant_id = $1 AND lr.employee_id = ANY($2) AND lt.deducts_balance \
           AND lr.status IN ('approved', 'pending') AND lr.start_date >= $3 \
           AND ($4::date IS NULL OR lr.start_date <= $4)",
    )
    .bind(tenant_id)
    .bind(employee_ids)
    .bind(from)
    .bind(end)
    .fetch_all(&mut *conn)
    .await?;
    for (id, start, days, status) in requests {
        policy.count_request(facts.entry(id).or_default(), start, days, &status);
    }
    Ok(facts)
}

/// The balance of each of `employee_ids` in `tenant_id` for `period`,
/// under the tenant's policy (read once, [`policy_for`]), in a fixed
/// number of queries whatever their count; an id without a legajo in the
/// tenant gets an empty balance.
pub async fn period_summaries(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    employee_ids: &[Uuid],
    period: i32,
) -> Result<HashMap<Uuid, LeaveSummary>, ServerFnError> {
    let policy = policy_for(&mut *conn, tenant_id).await?;
    summaries_under(conn, &policy, tenant_id, employee_ids, period).await
}

/// [`period_summaries`] under `policy`, already read by the caller.
pub async fn summaries_under(
    conn: &mut PgConnection,
    policy: &LeavePolicy,
    tenant_id: Uuid,
    employee_ids: &[Uuid],
    period: i32,
) -> Result<HashMap<Uuid, LeaveSummary>, ServerFnError> {
    let facts = load_facts(conn, policy, tenant_id, employee_ids, period, Some(period)).await?;
    Ok(employee_ids
        .iter()
        .map(|id| {
            let person = facts.get(id).cloned().unwrap_or_default();
            (*id, policy.summary(period, &person))
        })
        .collect())
}

/// The balance of one person ([`period_summaries`]).
pub async fn period_summary(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    employee_id: Uuid,
    period: i32,
) -> Result<LeaveSummary, ServerFnError> {
    let mut all = period_summaries(conn, tenant_id, &[employee_id], period).await?;
    all.remove(&employee_id)
        .ok_or_else(|| ServerFnError::new("Saldo no disponible."))
}

/// What an approval of `days` days in `period`, already written, leaves
/// short with `employee_id`'s requests as they stand: `period` itself
/// when its approved days exceed its total days, otherwise the first
/// later period with approved days that the approval leaves overdrawn,
/// or more overdrawn than it was without it (approving days in P shrinks
/// what P+1, P+2… carry, S3). A later period already short by as much
/// before the approval (e.g. RR.HH. lowered its days) does not refuse an
/// approval that does not change it.
pub async fn overdrawn_period(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    employee_id: Uuid,
    period: i32,
    days: i64,
) -> Result<Option<i32>, ServerFnError> {
    let policy = policy_for(&mut *conn, tenant_id).await?;
    let after = load_facts(conn, &policy, tenant_id, &[employee_id], period, None)
        .await?
        .remove(&employee_id)
        .unwrap_or_default();
    let mut before = after.clone();
    if let Some(approved) = before.approved.get_mut(&period) {
        *approved -= days;
    }
    let short = |facts: &PersonFacts, p: i32| {
        let balance = policy.summary(p, facts);
        (balance.used_days - balance.total_days).max(0)
    };
    if short(&after, period) > 0 {
        return Ok(Some(period));
    }
    let mut later = after.approved.keys().copied().filter(|p| *p > period);
    Ok(later.find(|p| short(&after, *p) > short(&before, *p)))
}

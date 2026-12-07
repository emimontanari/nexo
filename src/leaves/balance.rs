//! The vacation balance of people for one period, read from the database
//! (S1–S3 of `odd/tasks/vacaciones-periodo-lct.md`). The facts of any
//! number of people come from three queries (hire dates, RR.HH.'s rows,
//! deducting requests since the earliest period that can still carry
//! over), whatever the team size or the number of periods; the math is
//! [`super::carry`]'s.

use std::collections::HashMap;

use chrono::NaiveDate;
use leptos::prelude::*;
use sqlx::PgConnection;
use uuid::Uuid;

use super::carry::PersonFacts;
use super::policy::{policy_for, CarryOver};
use super::LeaveSummary;

/// The balance of each of `employee_ids` in `tenant_id` for `period`,
/// under the tenant's policy. A deducting request counts in the period of
/// its start date, whole (S1). Only rows of the tenant typed with its own
/// catalog count; an id without a legajo in the tenant gets an empty
/// balance. `leave_entitlements.year` holds the period P of RR.HH.'s
/// manual days (the column keeps its old name).
pub async fn period_summaries(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    employee_ids: &[Uuid],
    period: i32,
) -> Result<HashMap<Uuid, LeaveSummary>, ServerFnError> {
    let policy = policy_for(tenant_id);
    let hires: Vec<(Uuid, NaiveDate)> =
        sqlx::query_as("SELECT id, hire_date FROM employees WHERE tenant_id = $1 AND id = ANY($2)")
            .bind(tenant_id)
            .bind(employee_ids)
            .fetch_all(&mut *conn)
            .await?;
    // How far back requests matter: the first period of the earliest hire
    // when every unused day carries over, otherwise P-1.
    let (mut from, end) = (
        policy.period_bounds(period - 1).0,
        policy.period_bounds(period).1,
    );
    if policy.carry_over == CarryOver::All {
        for (_, hire) in &hires {
            from = from.min(policy.period_bounds(policy.period_of(*hire)).0);
        }
    }
    let mut facts: HashMap<Uuid, PersonFacts> = HashMap::new();
    for (id, hire) in hires {
        facts.entry(id).or_default().hire_date = Some(hire);
    }

    let overrides: Vec<(Uuid, i32, i64)> = sqlx::query_as(
        "SELECT employee_id, year, days::bigint FROM leave_entitlements \
         WHERE tenant_id = $1 AND employee_id = ANY($2) AND year <= $3",
    )
    .bind(tenant_id)
    .bind(employee_ids)
    .bind(period)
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
           AND lr.status IN ('approved', 'pending') AND lr.start_date BETWEEN $3 AND $4",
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

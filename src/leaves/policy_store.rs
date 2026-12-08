//! The company's leave policy as stored (S1–S3 of
//! `odd/tasks/politicas-empresa.md`, migration 0016), server only: the
//! balance rules versioned by period (`leave_balance_policies`) and the
//! current request rules (`leave_request_rules`). Without rows a company
//! gets the law's values ([`LeavePolicy::default`]). [`policy_for`] is the
//! single place that reads them: two queries, whatever the number of
//! people or periods the caller then balances.

use leptos::prelude::*;
use sqlx::PgConnection;
use uuid::Uuid;

use super::policy::{BalanceChange, BalanceRules, CarryOver, FirstYear, LeavePolicy, MonthDay};
use super::rules::{Choice, RequestRules, RuleLevel};

/// A stored code the CHECKs of migration 0016 should have refused.
fn corrupt(what: &str, code: &str) -> ServerFnError {
    ServerFnError::new(format!("Política guardada inválida ({what}: {code:?})."))
}

fn parse<T: Choice>(what: &str, code: &str) -> Result<T, ServerFnError> {
    T::parse(code).ok_or_else(|| corrupt(what, code))
}

/// The tenant's balance-rule changes, oldest first.
pub async fn balance_changes(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<BalanceChange>, ServerFnError> {
    let rows: Vec<(i32, String, String)> = sqlx::query_as(
        "SELECT effective_from_period, carry_over, first_year FROM leave_balance_policies \
         WHERE tenant_id = $1 ORDER BY effective_from_period",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(from_period, carry, first)| {
            Ok(BalanceChange {
                from_period,
                rules: BalanceRules {
                    carry_over: parse::<CarryOver>("carry_over", &carry)?,
                    first_year: parse::<FirstYear>("first_year", &first)?,
                },
            })
        })
        .collect()
}

/// The tenant's request rules; the law's, all warning, without a row.
pub async fn request_rules(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<RequestRules, ServerFnError> {
    type Row = (String, String, i32, String, i32, i32, i32, i32, String, i32);
    let row: Option<Row> = sqlx::query_as(
        "SELECT monday_level, min_stretch_level, min_stretch_days, window_level, \
                window_from_month, window_from_day, window_to_month, window_to_day, \
                notice_level, notice_days \
         FROM leave_request_rules WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_optional(conn)
    .await?;
    let Some((monday, stretch, stretch_days, window, fm, fd, tm, td, notice, notice_days)) = row
    else {
        return Ok(RequestRules::default());
    };
    let level = |code: &str| parse::<RuleLevel>("level", code);
    let day = |month: i32, day: i32| MonthDay {
        month: month.unsigned_abs(),
        day: day.unsigned_abs(),
    };
    Ok(RequestRules {
        monday: level(&monday)?,
        min_stretch: level(&stretch)?,
        min_stretch_days: i64::from(stretch_days),
        window: level(&window)?,
        window_from: day(fm, fd),
        window_to: day(tm, td),
        notice: level(&notice)?,
        notice_days: i64::from(notice_days),
    })
}

/// The leave policy of `tenant_id`: the law's scale and period, the
/// company's balance-rule changes and its request rules.
pub async fn policy_for(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<LeavePolicy, ServerFnError> {
    let changes = balance_changes(&mut *conn, tenant_id).await?;
    let rules = request_rules(&mut *conn, tenant_id).await?;
    Ok(LeavePolicy {
        changes,
        advice: rules.advice(),
        ..LeavePolicy::default()
    })
}

/// Serializes the policy writes of one tenant until the transaction ends
/// (transaction-scoped advisory lock, as the leave-type catalog does).
pub async fn lock_policy(conn: &mut PgConnection, tenant_id: Uuid) -> Result<(), ServerFnError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("policy:leave:{tenant_id}"))
        .execute(conn)
        .await?;
    Ok(())
}

/// Tests only: `rules` rule `tenant_id` from period `from_period` on, as a
/// saved change would (replacing a row of that period).
#[cfg(test)]
pub(crate) async fn set_balance_rules(
    pool: &sqlx::PgPool,
    tenant_id: Uuid,
    from_period: i32,
    rules: BalanceRules,
) {
    sqlx::query(
        "INSERT INTO leave_balance_policies (tenant_id, effective_from_period, carry_over, \
                                             first_year) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (tenant_id, effective_from_period) \
         DO UPDATE SET carry_over = $3, first_year = $4",
    )
    .bind(tenant_id)
    .bind(from_period)
    .bind(rules.carry_over.code())
    .bind(rules.first_year.code())
    .execute(pool)
    .await
    .expect("balance rules");
}

//! The área quota (S6 of `odd/tasks/politicas-empresa.md`, migration
//! 0017): the most people of an área who may be away on the same day.
//! Only a warning, for every leave type, never a refusal.
//!
//! The count of a day: the distinct other active people of the área with
//! a pending or approved request (any type) covering it, plus the person
//! asking (once, whatever their own requests). A request warns when some
//! day's count exceeds the cap; the warning names the first such day and
//! how many more there are. Pure; [`ssr`] reads the área and its requests.

use chrono::NaiveDate;
use uuid::Uuid;

use super::warnings::LeaveWarning;

/// Longest request whose days are counted one by one (ten years).
const MAX_DAYS: usize = 3660;

/// How many distinct people of `requests` (person, start, end) are away
/// on `day`: the count of the quota rule, shared by the warning and the
/// calendar's "Ausentes por día".
pub fn away_on(day: NaiveDate, requests: &[(Uuid, NaiveDate, NaiveDate)]) -> usize {
    let mut away: Vec<Uuid> = requests
        .iter()
        .filter(|(_, from, to)| *from <= day && day <= *to)
        .map(|(person, ..)| *person)
        .collect();
    away.sort_unstable();
    away.dedup();
    away.len()
}

/// [`away_on`] for every day from `first` to `last`, in order.
pub fn away_per_day(
    first: NaiveDate,
    last: NaiveDate,
    requests: &[(Uuid, NaiveDate, NaiveDate)],
) -> Vec<u32> {
    first
        .iter_days()
        .take_while(|day| *day <= last)
        .take(MAX_DAYS)
        .map(|day| u32::try_from(away_on(day, requests)).unwrap_or(u32::MAX))
        .collect()
}

/// The warning of a request from `start` to `end` in `area`, capped at
/// `max`, given the requests `others` (person, start, end) of the other
/// active people of the área; `None` when no day goes over.
pub fn quota_warning(
    area: &str,
    max: i64,
    start: NaiveDate,
    end: NaiveDate,
    others: &[(Uuid, NaiveDate, NaiveDate)],
) -> Option<LeaveWarning> {
    let mut over = start
        .iter_days()
        .take_while(|day| *day <= end)
        .take(MAX_DAYS)
        .filter_map(|day| {
            let absent = away_on(day, others) as i64 + 1;
            (absent > max).then_some((day, absent))
        });
    let (day, absent) = over.next()?;
    Some(LeaveWarning::AreaQuota {
        area: area.to_owned(),
        absent,
        max,
        day,
        more: over.count() as i64,
    })
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::quota_warning;
    use crate::leaves::warnings::LeaveWarning;

    /// The quota warning of a request of `employee` from `start` to `end`
    /// in `tenant_id`; `None` without an área, without a cap or when no
    /// day goes over.
    pub async fn area_quota_warning(
        pool: &PgPool,
        tenant_id: Uuid,
        employee: Uuid,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Option<LeaveWarning>, ServerFnError> {
        let area: Option<(Uuid, String, Option<i32>)> = sqlx::query_as(
            "SELECT d.id, d.name, d.max_absent FROM employees e \
             JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.id = $2",
        )
        .bind(tenant_id)
        .bind(employee)
        .fetch_optional(pool)
        .await?;
        let Some((area, name, Some(max))) = area else {
            return Ok(None);
        };
        if end < start {
            return Ok(None);
        }
        let others: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT lr.employee_id, lr.start_date, lr.end_date FROM leave_requests lr \
             JOIN employees e ON e.id = lr.employee_id AND e.tenant_id = lr.tenant_id \
             WHERE lr.tenant_id = $1 AND e.department_id = $2 AND e.status = 'active' \
               AND e.id <> $3 AND lr.status IN ('approved', 'pending') \
               AND lr.start_date <= $5 AND lr.end_date >= $4",
        )
        .bind(tenant_id)
        .bind(area)
        .bind(employee)
        .bind(start)
        .bind(end)
        .fetch_all(pool)
        .await?;
        Ok(quota_warning(&name, i64::from(max), start, end, &others))
    }
}

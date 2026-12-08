//! The company's blocked dates (S7 of `odd/tasks/politicas-empresa.md`,
//! migration 0017): periods in which it gives no vacations. A request of
//! a type that deducts balance and touches one of them warns or, at
//! "impide pedir", is refused with the other blocking rules
//! ([`super::warnings::request_warnings`]). Pure; [`ssr`] reads them.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::warnings::LeaveWarning;

/// One blocked period, both days included.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedRange {
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Set to "impide pedir" (otherwise it only warns).
    pub blocks: bool,
}

impl BlockedRange {
    /// Whether it shares a day with `start`–`end`.
    pub fn overlaps(&self, start: NaiveDate, end: NaiveDate) -> bool {
        self.start <= end && start <= self.end
    }
}

/// One warning per range of `ranges` that a request from `start` to `end`
/// touches, by start; none when its type does not deduct balance.
pub fn blocked_warnings(
    ranges: &[BlockedRange],
    start: NaiveDate,
    end: NaiveDate,
    deducts_balance: bool,
) -> Vec<LeaveWarning> {
    if !deducts_balance || end < start {
        return Vec::new();
    }
    let mut hit: Vec<&BlockedRange> = ranges.iter().filter(|r| r.overlaps(start, end)).collect();
    hit.sort_by(|a, b| (a.start, a.end, &a.name).cmp(&(b.start, b.end, &b.name)));
    hit.into_iter()
        .map(|range| LeaveWarning::BlockedDates {
            name: range.name.clone(),
            start: range.start,
            end: range.end,
            blocks: range.blocks,
        })
        .collect()
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgConnection;
    use uuid::Uuid;

    use super::BlockedRange;
    use crate::leaves::policy::RequestAdvice;
    use crate::leaves::warnings::WarningRules;

    /// What the request drawer warns with: `advice`, the company's blocked
    /// dates and today in its zone.
    pub async fn warning_rules(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        advice: RequestAdvice,
    ) -> Result<WarningRules, ServerFnError> {
        Ok(WarningRules {
            advice,
            today: crate::leaves::clock::today_in(&mut *conn, tenant_id).await?,
            blocked: blocked_ranges(conn, tenant_id, None, None).await?,
        })
    }

    /// The blocked dates of `tenant_id` that touch `from`–`to` (every one
    /// when both are `None`), by start.
    pub async fn blocked_ranges(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        from: Option<NaiveDate>,
        to: Option<NaiveDate>,
    ) -> Result<Vec<BlockedRange>, ServerFnError> {
        let rows: Vec<(String, NaiveDate, NaiveDate, String)> = sqlx::query_as(
            "SELECT name, start_date, end_date, level FROM leave_blocked_dates \
             WHERE tenant_id = $1 \
               AND ($2::date IS NULL OR end_date >= $2) \
               AND ($3::date IS NULL OR start_date <= $3) \
             ORDER BY start_date, end_date, name",
        )
        .bind(tenant_id)
        .bind(from)
        .bind(to)
        .fetch_all(conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(name, start, end, level)| BlockedRange {
                name,
                start,
                end,
                blocks: level == "block",
            })
            .collect())
    }
}

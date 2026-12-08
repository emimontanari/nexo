//! The balance of a vacation period from what is known of a person (S1–S3
//! of `odd/tasks/vacaciones-periodo-lct.md`): base days, the carry-over
//! the policy allows and the approved and pending days. Pure: the facts
//! come from the database in [`super::balance`].

use std::collections::BTreeMap;

use chrono::NaiveDate;

use super::policy::{CarryOver, CarryOverStart, LeavePolicy};
use super::LeaveSummary;

/// What the database knows of one person, by vacation period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonFacts {
    /// The legajo's hire date (`None`: no legajo in the tenant).
    pub hire_date: Option<NaiveDate>,
    /// The day the company joined Nexo (`organizations.created_at`).
    pub company_since: Option<NaiveDate>,
    /// RR.HH.'s "días pendientes de períodos anteriores" (S7): the days the
    /// person had pending before the company used Nexo.
    pub opening_days: i64,
    /// RR.HH.'s days by period (`leave_entitlements`): they replace the
    /// computed base days of that period only.
    pub overrides: BTreeMap<i32, i64>,
    /// Approved and pending deducting days, by the period of their start.
    pub approved: BTreeMap<i32, i64>,
    pub pending: BTreeMap<i32, i64>,
}

/// Unused days carried into a period, oldest first: `(origin period, days)`.
type Ledger = Vec<(i32, i64)>;

/// The origin of the opening balance in a [`Ledger`] (S7): before every
/// period, so it is spent first and always counts as older.
const OPENING: i32 = i32::MIN;

/// Takes `used` days from the ledger, oldest first (carry-over is consumed
/// before the period's own days); returns what the ledger did not cover.
fn consume(ledger: &mut Ledger, mut used: i64) -> i64 {
    for (_, days) in ledger.iter_mut() {
        let taken = (*days).min(used.max(0));
        *days -= taken;
        used -= taken;
    }
    ledger.retain(|(_, days)| *days > 0);
    used
}

impl LeavePolicy {
    /// Adds a deducting request of `days` starting on `start` to the facts,
    /// in the period of its start (S1). Other statuses do not count.
    pub fn count_request(
        &self,
        facts: &mut PersonFacts,
        start: NaiveDate,
        days: i64,
        status: &str,
    ) {
        let by_period = match status {
            "approved" => &mut facts.approved,
            "pending" => &mut facts.pending,
            _ => return,
        };
        *by_period.entry(self.period_of(start)).or_default() += days;
    }

    /// The first period whose unused days count under [`CarryOver::All`]
    /// and [`CarryOver::Third`]: the hire's, or the policy's start when
    /// later (S3). The carry into it is 0. `None` without a legajo.
    pub fn carry_start(&self, facts: &PersonFacts) -> Option<i32> {
        let hired = self.period_of(facts.hire_date?);
        let start = match self.carry_over_from {
            CarryOverStart::CompanyStart => facts.company_since.map(|day| self.period_of(day)),
            CarryOverStart::Period(period) => Some(period),
        };
        Some(start.map_or(hired, |start| start.max(hired)))
    }

    /// The base days of period `period`: RR.HH.'s row, else the scale or
    /// the proportional rule (S2).
    fn base_of(&self, facts: &PersonFacts, period: i32) -> i64 {
        facts.overrides.get(&period).copied().unwrap_or_else(|| {
            facts
                .hire_date
                .map_or(0, |hire| self.base_days(hire, period))
        })
    }

    /// The opening balance (S7): the ledger of the first period that
    /// counts. Its origin is [`OPENING`], older than any period, so it
    /// reads "de períodos anteriores".
    fn opening(&self, facts: &PersonFacts) -> Ledger {
        if facts.opening_days > 0 {
            vec![(OPENING, facts.opening_days)]
        } else {
            Vec::new()
        }
    }

    /// The ledger of `period` from the one of `period - 1`, under the
    /// carry-over rule of `period` (S2 of `odd/tasks/politicas-empresa.md`:
    /// a rule rules the periods from the one it takes effect in, so a
    /// change never reaches back). Under [`CarryOver::All`] what P-1 left
    /// unused (its carry spent first) passes on whole; under
    /// [`CarryOver::Third`] the third of P-1's own base days, never carried
    /// ones; under [`CarryOver::None`] nothing.
    fn carry_step(&self, facts: &PersonFacts, period: i32, mut ledger: Ledger) -> Ledger {
        let earlier = period - 1;
        let used = facts.approved.get(&earlier).copied().unwrap_or(0);
        match self.rules_for(period).carry_over {
            CarryOver::None => Vec::new(),
            CarryOver::Third => {
                let base = self.base_of(facts, earlier);
                let days = if base > 0 {
                    (base / 3).min((base - used).max(0))
                } else {
                    0
                };
                if days > 0 {
                    vec![(earlier, days)]
                } else {
                    Vec::new()
                }
            }
            CarryOver::All => {
                let uncovered = consume(&mut ledger, used);
                let left = self.base_of(facts, earlier) - uncovered;
                if left > 0 {
                    ledger.push((earlier, left));
                }
                ledger
            }
        }
    }

    /// The unused days carried into `period` under the policy (S3), plus
    /// the opening balance (S7). Nothing computed carries into the first
    /// period that counts (the hire's, the company's first in Nexo or the
    /// chosen one): it holds the opening balance, a fact RR.HH. loaded, not
    /// a carry a rule computes. From there each period follows its own
    /// rule ([`Self::carry_step`]): under [`CarryOver::All`] what is left
    /// of the opening balance goes on accumulating; under the other rules
    /// it counts in that first period only.
    fn carried_into(&self, facts: &PersonFacts, period: i32) -> Ledger {
        let Some(first) = self.carry_start(facts).filter(|first| *first <= period) else {
            return Vec::new();
        };
        (first + 1..=period).fold(self.opening(facts), |ledger, next| {
            self.carry_step(facts, next, ledger)
        })
    }

    /// The balance of `period` from the person's facts (S1–S3).
    pub fn summary(&self, period: i32, facts: &PersonFacts) -> LeaveSummary {
        let base_days = self.base_of(facts, period);
        let mut ledger = self.carried_into(facts, period);
        let carried_days: i64 = ledger.iter().map(|(_, days)| days).sum();
        let total_days = base_days + carried_days;
        let used_days = facts.approved.get(&period).copied().unwrap_or(0);
        consume(&mut ledger, used_days);
        LeaveSummary {
            period,
            period_end: self.period_bounds(period).1,
            base_days,
            carried_days,
            total_days,
            used_days,
            pending_days: facts.pending.get(&period).copied().unwrap_or(0),
            remaining_days: total_days - used_days,
            carried_left_days: ledger.iter().map(|(_, days)| days).sum(),
            carried_older: ledger.iter().any(|(origin, _)| *origin < period - 1),
        }
    }
}

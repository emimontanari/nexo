//! The time-off policy of a company (S4 of
//! `odd/tasks/vacaciones-periodo-lct.md`): when the vacation period starts
//! (S1), how many days each person gets by seniority or in proportion to
//! their first year (S2), which unused days carry over (S3, the balance
//! math lives in [`super::carry`]), and the thresholds of the request
//! warnings (S5, read by T2). The defaults are those of the Ley de
//! Contrato de Trabajo (arts. 150–154), except the carry-over: the
//! company's choice is to keep every unused day ([`CarryOver::All`]).
//!
//! Every balance rule reads a [`LeavePolicy`] from [`policy_for`], never a
//! literal. Pure: the date of "today" is always passed in, so the rules
//! run on the server and in the browser alike.

use chrono::{Datelike, Days, NaiveDate, Weekday};
use uuid::Uuid;

/// A day of the year, without the year ("1 de octubre").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthDay {
    pub month: u32,
    pub day: u32,
}

impl MonthDay {
    /// This day in `year`. A day the year lacks (29 Feb) rolls forward.
    pub fn in_year(self, year: i32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, self.month, 1)
            .and_then(|first| first.checked_add_days(Days::new(u64::from(self.day.max(1) - 1))))
            .unwrap_or(NaiveDate::MAX)
    }
}

/// One row of the seniority scale: up to `max_years` full years
/// (inclusive; `None`: any number) give `days` calendar days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeniorityStep {
    pub max_years: Option<u32>,
    pub days: i64,
}

/// The thresholds of the request warnings (S5). Data only: T2 reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestAdvice {
    /// Vacations should start on a Monday (or the next working day).
    pub start_on_monday: bool,
    /// The shortest stretch, in calendar days.
    pub min_stretch_days: i64,
    /// The window vacations should fall in (Oct 1 – Apr 30 by law).
    pub window_start: MonthDay,
    pub window_end: MonthDay,
    /// Days of notice before the start.
    pub notice_days: i64,
}

/// Which unused days of earlier periods are added to a period (S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryOver {
    /// Every unused day passes, accumulating since the person's first
    /// period: carry(P) = max(0, available(P-1) - approved(P-1)).
    All,
    /// The statutory cap (LCT art. 164), from P-1 only, never chained:
    /// carry(P) = min(base(P-1) / 3, max(0, base(P-1) - approved(P-1))).
    Third,
    /// Nothing carries over.
    None,
}

/// The leave policy of one company.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeavePolicy {
    /// First day of the vacation period P (P runs until the day before
    /// this one in P+1).
    pub period_start: MonthDay,
    /// Days by full years of seniority at Dec 31 of P, first match wins.
    pub seniority_scale: Vec<SeniorityStep>,
    /// Someone hired during year P who worked less than this share
    /// (numerator, denominator) of the year's weekdays gets the
    /// proportional days instead of the scale.
    pub proportional_below: (i64, i64),
    /// Proportional days: one per this many weekdays worked (floor).
    pub weekdays_per_day: i64,
    /// Which unused days pass to the next period.
    pub carry_over: CarryOver,
    /// The thresholds of the request warnings (S5).
    pub advice: RequestAdvice,
}

impl Default for LeavePolicy {
    /// The values of the law (LCT 20.744); every unused day carries over.
    fn default() -> Self {
        let step = |max_years, days| SeniorityStep { max_years, days };
        let oct_1 = MonthDay { month: 10, day: 1 };
        LeavePolicy {
            period_start: oct_1,
            seniority_scale: vec![
                step(Some(5), 14),
                step(Some(10), 21),
                step(Some(20), 28),
                step(None, 35),
            ],
            proportional_below: (1, 2),
            weekdays_per_day: 20,
            carry_over: CarryOver::All,
            advice: RequestAdvice {
                start_on_monday: true,
                min_stretch_days: 7,
                window_start: oct_1,
                window_end: MonthDay { month: 4, day: 30 },
                notice_days: 30,
            },
        }
    }
}

/// The leave policy of `tenant_id`. Today every company gets the law's
/// values; when companies configure their own, this is the one place that
/// reads them.
pub fn policy_for(tenant_id: Uuid) -> LeavePolicy {
    #[cfg(test)]
    if let Some(policy) = test_policy(tenant_id) {
        return policy;
    }
    let _ = tenant_id;
    LeavePolicy::default()
}

/// Tests only: the policies of tenants that do not use the default, as a
/// company's own configuration will (each test uses its own tenant).
#[cfg(test)]
static TEST_POLICIES: std::sync::Mutex<Vec<(Uuid, LeavePolicy)>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn test_policy(tenant_id: Uuid) -> Option<LeavePolicy> {
    let policies = TEST_POLICIES.lock().unwrap_or_else(|err| err.into_inner());
    policies
        .iter()
        .find(|(tenant, _)| *tenant == tenant_id)
        .map(|(_, policy)| policy.clone())
}

/// Tests only: gives `tenant_id` its own policy.
#[cfg(test)]
pub(crate) fn set_test_policy(tenant_id: Uuid, policy: LeavePolicy) {
    let mut policies = TEST_POLICIES.lock().unwrap_or_else(|err| err.into_inner());
    policies.retain(|(tenant, _)| *tenant != tenant_id);
    policies.push((tenant_id, policy));
}

impl LeavePolicy {
    /// The period a date belongs to: from the period start of P to the day
    /// before the one of P+1.
    pub fn period_of(&self, date: NaiveDate) -> i32 {
        let start = (self.period_start.month, self.period_start.day);
        if (date.month(), date.day()) >= start {
            date.year()
        } else {
            date.year() - 1
        }
    }

    /// First and last day of period P.
    pub fn period_bounds(&self, period: i32) -> (NaiveDate, NaiveDate) {
        let start = self.period_start.in_year(period);
        let next = self.period_start.in_year(period + 1);
        (start, next.pred_opt().unwrap_or(next))
    }

    /// The period in force on `today`.
    pub fn current_period(&self, today: NaiveDate) -> i32 {
        self.period_of(today)
    }

    /// The days the scale or the proportional rule give someone hired on
    /// `hire` for period P (S2): nothing when hired after Dec 31 of P;
    /// one day per `weekdays_per_day` weekdays worked when hired during
    /// year P with less than `proportional_below` of its weekdays worked;
    /// otherwise the scale row of the full years at Dec 31 of P.
    pub fn base_days(&self, hire: NaiveDate, period: i32) -> i64 {
        let (Some(first), Some(last)) = (
            NaiveDate::from_ymd_opt(period, 1, 1),
            NaiveDate::from_ymd_opt(period, 12, 31),
        ) else {
            return 0;
        };
        if hire > last {
            return 0;
        }
        if hire >= first {
            let worked = weekdays(hire, last);
            let (share, of) = self.proportional_below;
            if worked * of < weekdays(first, last) * share {
                return worked.checked_div(self.weekdays_per_day).unwrap_or(0);
            }
        }
        let years = last.years_since(hire).unwrap_or(0);
        self.seniority_scale
            .iter()
            .find(|step| step.max_years.is_none_or(|max| years <= max))
            .map_or(0, |step| step.days)
    }
}

/// Monday-to-Friday days from `from` to `to`, both included (holidays
/// are not known).
pub fn weekdays(from: NaiveDate, to: NaiveDate) -> i64 {
    from.iter_days()
        .take_while(|day| *day <= to)
        .filter(|day| !matches!(day.weekday(), Weekday::Sat | Weekday::Sun))
        .count() as i64
}

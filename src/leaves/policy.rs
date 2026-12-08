//! The time-off policy of a company (S4 of
//! `odd/tasks/vacaciones-periodo-lct.md`): when the vacation period starts
//! (S1), how many days each person gets by seniority or in proportion to
//! their first year (S2), which unused days carry over (S3, the balance
//! math lives in [`super::carry`]), and the thresholds of the request
//! warnings (S5, applied by [`super::warnings`]). The defaults are those of the Ley de
//! Contrato de Trabajo (arts. 150–154), except the carry-over: the
//! company's choice is to keep every unused day ([`CarryOver::All`]).
//!
//! Every balance rule reads a [`LeavePolicy`] from [`policy_for`], never a
//! literal. Pure: the date of "today" is always passed in, so the rules
//! run on the server and in the browser alike.

use chrono::{Datelike, Days, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A day of the year, without the year ("1 de octubre").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

    /// The period a date belongs to when periods start on this day: the
    /// year of the last such day on or before it.
    pub fn period_of(self, date: NaiveDate) -> i32 {
        if (date.month(), date.day()) >= (self.month, self.day) {
            date.year()
        } else {
            date.year() - 1
        }
    }

    /// The start day of the periods whose last day is `last`.
    pub fn after(last: NaiveDate) -> Option<MonthDay> {
        let next = last.succ_opt()?;
        Some(MonthDay {
            month: next.month(),
            day: next.day(),
        })
    }
}

/// One row of the seniority scale: seniority that does not exceed
/// `max_years` years (`None`: any) gives `days` calendar days.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeniorityStep {
    pub max_years: Option<u32>,
    pub days: i64,
}

/// The thresholds of the request warnings (S5, [`super::warnings`]).
/// Each rule can be turned off (`false` / `None`): it then never warns.
/// The drawer gets them with its data, so they are serializable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestAdvice {
    /// Vacations should start on a Monday (or the next working day).
    pub start_on_monday: bool,
    /// The shortest stretch, in calendar days.
    pub min_stretch_days: Option<i64>,
    /// The window vacations should fall in, both days included (Oct 1 –
    /// Apr 30 by law; it may wrap the end of the year).
    pub window: Option<(MonthDay, MonthDay)>,
    /// Days of notice before the start.
    pub notice_days: Option<i64>,
}

/// Which unused days of earlier periods are added to a period (S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryOver {
    /// Every unused day passes, accumulating since the person's first
    /// period: carry(P) = max(0, total(P-1) - approved(P-1)), where
    /// total = base + carry.
    All,
    /// The statutory cap (LCT art. 164), from P-1 only, never chained:
    /// carry(P) = min(base(P-1) / 3, max(0, base(P-1) - approved(P-1))),
    /// and 0 into the first period that counts ([`CarryOverStart`]).
    Third,
    /// Nothing carries over.
    None,
}

/// From which period unused days start to count under [`CarryOver::All`]
/// and [`CarryOver::Third`] (S3): Nexo knows nothing of the days taken
/// before the company used it, so earlier periods never carry anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryOverStart {
    /// The period that contains the day the company joined Nexo
    /// (`organizations.created_at`).
    CompanyStart,
    /// A period the company chose.
    Period(i32),
}

/// The leave policy of one company.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeavePolicy {
    /// First day of the vacation period P (P runs until the day before
    /// this one in P+1).
    pub period_start: MonthDay,
    /// Days by seniority at Dec 31 of P, first row not exceeded wins.
    pub seniority_scale: Vec<SeniorityStep>,
    /// Someone hired during year P who worked less than this share
    /// (numerator, denominator) of the year's weekdays gets the
    /// proportional days instead of the scale.
    pub proportional_below: (i64, i64),
    /// Proportional days: one per this many weekdays worked (floor).
    pub weekdays_per_day: i64,
    /// Which unused days pass to the next period.
    pub carry_over: CarryOver,
    /// The first period whose unused days count (with the hire's period,
    /// whichever comes later); the carry into it is 0.
    pub carry_over_from: CarryOverStart,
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
            carry_over_from: CarryOverStart::CompanyStart,
            advice: RequestAdvice {
                start_on_monday: true,
                min_stretch_days: Some(7),
                window: Some((oct_1, MonthDay { month: 4, day: 30 })),
                notice_days: Some(30),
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
        self.period_start.period_of(date)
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
    /// otherwise the first scale row whose years are not exceeded at Dec
    /// 31 of P (LCT art. 150: N years are exceeded only when the hire date
    /// plus N years falls strictly before Dec 31; exactly N is not).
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
        // Feb 29 plus N years lands on Feb 28 when that year has no 29th.
        let exceeds = |years: u32| {
            hire.checked_add_months(chrono::Months::new(years.saturating_mul(12)))
                .is_some_and(|anniversary| anniversary < last)
        };
        self.seniority_scale
            .iter()
            .find(|step| step.max_years.is_none_or(|max| !exceeds(max)))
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

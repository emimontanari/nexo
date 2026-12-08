//! The rules a company chooses (S2–S3 of `odd/tasks/politicas-empresa.md`)
//! with their stored codes and Spanish names: the first-year rule, the
//! level of each request rule ("no aplica", "avisa", "impide pedir") and
//! the request rules as stored ([`RequestRules`]), which become the
//! [`RequestAdvice`] the warnings read. Pure: the admin page and the
//! server share them.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::policy::{Blocking, CarryOver, MonthDay, RequestAdvice};

/// Longest shortest-stretch a company can ask for, in days.
pub const MIN_STRETCH_MAX: i64 = 35;
/// Longest notice a company can ask for, in days.
pub const NOTICE_MAX: i64 = 365;

/// What someone hired during year P gets for P (S2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirstYear {
    /// The law's rule: the proportional days when they worked less than
    /// half the year's weekdays.
    Proportional,
    /// Every day of the scale from the hire date.
    Full,
}

/// How a request rule acts (S3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleLevel {
    /// Turned off: it says nothing.
    Off,
    /// It warns whoever asks and whoever approves.
    #[default]
    Warn,
    /// The server refuses the request; whoever approves still sees it.
    Block,
}

/// A rule with a stored code and a Spanish name.
pub trait Choice: Copy + Sized + 'static {
    /// Every value, in the order the page offers them.
    const ALL: &'static [Self];
    /// The stored code.
    fn code(self) -> &'static str;
    /// What the page calls it.
    fn label(self) -> &'static str;
    /// The value of a stored code; `None` for anything else.
    fn parse(code: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|value| value.code() == code)
    }
}

impl Choice for CarryOver {
    const ALL: &'static [Self] = &[CarryOver::All, CarryOver::Third, CarryOver::None];
    fn code(self) -> &'static str {
        match self {
            CarryOver::All => "all",
            CarryOver::Third => "third",
            CarryOver::None => "none",
        }
    }
    fn label(self) -> &'static str {
        match self {
            CarryOver::All => "Todos los días sin usar",
            CarryOver::Third => "Hasta un tercio de los días del período anterior",
            CarryOver::None => "Ninguno",
        }
    }
}

impl Choice for FirstYear {
    const ALL: &'static [Self] = &[FirstYear::Proportional, FirstYear::Full];
    fn code(self) -> &'static str {
        match self {
            FirstYear::Proportional => "proportional",
            FirstYear::Full => "full",
        }
    }
    fn label(self) -> &'static str {
        match self {
            FirstYear::Proportional => "Proporcional, como dice la ley",
            FirstYear::Full => "Todos los días desde el ingreso",
        }
    }
}

impl Choice for RuleLevel {
    const ALL: &'static [Self] = &[RuleLevel::Off, RuleLevel::Warn, RuleLevel::Block];
    fn code(self) -> &'static str {
        match self {
            RuleLevel::Off => "off",
            RuleLevel::Warn => "warn",
            RuleLevel::Block => "block",
        }
    }
    fn label(self) -> &'static str {
        match self {
            RuleLevel::Off => "No aplica",
            RuleLevel::Warn => "Avisa",
            RuleLevel::Block => "Impide pedir",
        }
    }
}

/// The request rules of a company as stored: a level and the numbers of
/// each one (kept while a rule is off, so turning it on again finds them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestRules {
    pub monday: RuleLevel,
    pub min_stretch: RuleLevel,
    pub min_stretch_days: i64,
    pub window: RuleLevel,
    pub window_from: MonthDay,
    pub window_to: MonthDay,
    pub notice: RuleLevel,
    pub notice_days: i64,
}

impl Default for RequestRules {
    /// The law's numbers, every rule warning (as before companies chose).
    fn default() -> Self {
        RequestRules {
            monday: RuleLevel::Warn,
            min_stretch: RuleLevel::Warn,
            min_stretch_days: 7,
            window: RuleLevel::Warn,
            window_from: MonthDay { month: 10, day: 1 },
            window_to: MonthDay { month: 4, day: 30 },
            notice: RuleLevel::Warn,
            notice_days: 30,
        }
    }
}

/// Whether `day` exists in some year (29 Feb does).
pub fn month_day_exists(day: MonthDay) -> bool {
    NaiveDate::from_ymd_opt(2000, day.month, day.day).is_some()
}

impl RequestRules {
    /// What the warnings read: an off rule is absent, a blocking one is
    /// also listed in [`Blocking`].
    pub fn advice(&self) -> RequestAdvice {
        let on = |level: RuleLevel| level != RuleLevel::Off;
        RequestAdvice {
            start_on_monday: on(self.monday),
            min_stretch_days: on(self.min_stretch).then_some(self.min_stretch_days),
            window: on(self.window).then_some((self.window_from, self.window_to)),
            notice_days: on(self.notice).then_some(self.notice_days),
            blocking: Blocking {
                monday: self.monday == RuleLevel::Block,
                min_stretch: self.min_stretch == RuleLevel::Block,
                window: self.window == RuleLevel::Block,
                notice: self.notice == RuleLevel::Block,
            },
        }
    }
}

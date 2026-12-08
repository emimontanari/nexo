//! The warnings of a vacation request (S5 of
//! `odd/tasks/vacaciones-periodo-lct.md`): it does not start on a Monday
//! (LCT art. 151), it is shorter than the shortest stretch, it falls
//! outside the usual window or it comes with little notice (art. 154).
//! They inform whoever asks and whoever approves; they never block. Only
//! types that deduct balance get them. Pure, with the thresholds of
//! [`RequestAdvice`]: the drawer computes them in the browser from the
//! rules sent with its data ([`WarningRules`]), the detail on the server.

use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

use super::policy::{MonthDay, RequestAdvice};

/// One warning about a request, with what its text says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeaveWarning {
    /// (a) It does not start on a Monday.
    NotMonday,
    /// (b) `days` calendar days, fewer than `min`.
    ShortStretch { days: i64, min: i64 },
    /// (c) Some day falls outside the window `from`–`to`.
    OutsideWindow { from: MonthDay, to: MonthDay },
    /// (d) Asked `days` days before the start (0 when it already started),
    /// fewer than the `usual`.
    ShortNotice { days: i64, usual: i64 },
}

/// "1 día", "6 días".
fn days(n: i64) -> String {
    format!("{n} {}", if n == 1 { "día" } else { "días" })
}

/// "1 de octubre".
fn month_day(day: MonthDay) -> String {
    const MONTHS: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    let month = MONTHS
        .get(day.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or_default();
    format!("{} de {month}", day.day)
}

impl LeaveWarning {
    /// What the callout says.
    pub fn text(&self) -> String {
        match *self {
            LeaveWarning::NotMonday => "No empieza un lunes. La ley pide que las vacaciones \
                                        empiecen un lunes o el día hábil siguiente."
                .to_owned(),
            LeaveWarning::ShortStretch { days: n, min } => format!(
                "Es un tramo de {}. Los tramos de menos de {} necesitan acuerdo.",
                days(n),
                days(min)
            ),
            LeaveWarning::OutsideWindow { from, to } => format!(
                "Cae fuera del período habitual de vacaciones ({} al {}).",
                month_day(from),
                month_day(to)
            ),
            LeaveWarning::ShortNotice { days: n, usual } => format!(
                "Se pide con {} de anticipación (lo habitual son {usual}).",
                days(n)
            ),
        }
    }
}

/// The warnings of a request from `start` to `end` asked for on
/// `requested_on`, in the order (a)–(d); none when its type does not
/// deduct balance or a rule is turned off.
pub fn leave_warnings(
    advice: &RequestAdvice,
    start: NaiveDate,
    end: NaiveDate,
    requested_on: NaiveDate,
    deducts_balance: bool,
) -> Vec<LeaveWarning> {
    let mut found = Vec::new();
    if !deducts_balance || end < start {
        return found;
    }
    if advice.start_on_monday && start.weekday() != Weekday::Mon {
        found.push(LeaveWarning::NotMonday);
    }
    let length = (end - start).num_days() + 1;
    if let Some(min) = advice.min_stretch_days.filter(|min| length < *min) {
        found.push(LeaveWarning::ShortStretch { days: length, min });
    }
    if let Some((from, to)) = advice.window {
        // A year of days holds every day of the year: no need to look
        // further in a longer request.
        let outside = start
            .iter_days()
            .take_while(|day| *day <= end)
            .take(367)
            .any(|day| !in_window(day, from, to));
        if outside {
            found.push(LeaveWarning::OutsideWindow { from, to });
        }
    }
    let notice = (start - requested_on).num_days().max(0);
    if let Some(usual) = advice.notice_days.filter(|usual| notice < *usual) {
        found.push(LeaveWarning::ShortNotice {
            days: notice,
            usual,
        });
    }
    found
}

/// Whether `day` falls from `from` to `to`, both included; the window may
/// wrap the end of the year (October to April).
fn in_window(day: NaiveDate, from: MonthDay, to: MonthDay) -> bool {
    let key = (day.month(), day.day());
    let (from, to) = ((from.month, from.day), (to.month, to.day));
    if from <= to {
        from <= key && key <= to
    } else {
        key >= from || key <= to
    }
}

/// What the request drawer needs to warn in the browser: the company's
/// thresholds and the server's date (the browser's clock is not trusted).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarningRules {
    pub advice: RequestAdvice,
    pub today: NaiveDate,
}

impl WarningRules {
    /// The warnings of the drawer's ISO dates ("aaaa-mm-dd") asked today;
    /// none until both are valid and in order.
    pub fn for_dates(&self, start: &str, end: &str, deducts_balance: bool) -> Vec<LeaveWarning> {
        let day = |value: &str| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok();
        match (day(start), day(end)) {
            (Some(start), Some(end)) if start <= end => {
                leave_warnings(&self.advice, start, end, self.today, deducts_balance)
            }
            _ => Vec::new(),
        }
    }
}

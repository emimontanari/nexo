//! The warnings of a vacation request (S5 of
//! `odd/tasks/vacaciones-periodo-lct.md`): it does not start on a Monday
//! (LCT art. 151), it is shorter than the shortest stretch, it falls
//! outside the usual window or it comes with little notice (art. 154).
//! They inform whoever asks and whoever approves; a rule the company set
//! to "impide pedir" also refuses the request ([`blocking`], S3 of
//! `odd/tasks/politicas-empresa.md`). Only types that deduct balance get
//! them. Pure, with the thresholds of [`RequestAdvice`]: the drawer
//! computes them in the browser from the rules sent with its data
//! ([`WarningRules`]), the detail and the request's creation on the
//! server. The company's blocked dates (S7) join them through
//! [`request_warnings`]; the área quota (S6) is computed on the server
//! ([`super::quota`]) and only ever warns.

use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

use super::blocked::{blocked_warnings, BlockedRange};
use super::policy::{Blocking, MonthDay, RequestAdvice};

/// One warning about a request, with what its text says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// It overlaps the company's blocked dates `name` (S7 of
    /// `odd/tasks/politicas-empresa.md`); `blocks`: set to "impide pedir".
    BlockedDates {
        name: String,
        start: NaiveDate,
        end: NaiveDate,
        blocks: bool,
    },
    /// With it, `absent` people of `area` would be away on `day`, more than
    /// its `max`; `more` other days are over too (S6). Never blocks.
    AreaQuota {
        area: String,
        absent: i64,
        max: i64,
        day: NaiveDate,
        more: i64,
    },
}

/// "12/1".
pub fn short_day(day: NaiveDate) -> String {
    format!("{}/{}", day.day(), day.month())
}

/// "1 día", "6 días".
fn days(n: i64) -> String {
    format!("{n} {}", if n == 1 { "día" } else { "días" })
}

/// "1 de octubre".
pub fn month_day_text(day: MonthDay) -> String {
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
            LeaveWarning::BlockedDates {
                ref name,
                start,
                end,
                ..
            } => format!(
                "Cae en fechas bloqueadas: {name} (del {} al {}).",
                short_day(start),
                short_day(end)
            ),
            LeaveWarning::AreaQuota {
                ref area,
                absent,
                max,
                day,
                more,
            } => {
                let more = match more {
                    0 => String::new(),
                    1 => " (y 1 día más)".to_owned(),
                    n => format!(" (y {n} días más)"),
                };
                format!(
                    "El área {area} tendría {absent} personas ausentes el {}{more}; \
                     el máximo es {max}.",
                    short_day(day)
                )
            }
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
                month_day_text(from),
                month_day_text(to)
            ),
            LeaveWarning::ShortNotice { days: n, usual } => format!(
                "Se pide con {} de anticipación (lo habitual son {usual}).",
                days(n)
            ),
        }
    }
}

/// What a refused request says: "No se puede pedir: " and the text of
/// every blocking rule it breaks.
pub const BLOCKED_PREFIX: &str = "No se puede pedir:";

impl LeaveWarning {
    /// Whether the company set this warning's rule to block.
    pub fn blocks(&self, blocking: &Blocking) -> bool {
        match self {
            LeaveWarning::NotMonday => blocking.monday,
            LeaveWarning::ShortStretch { .. } => blocking.min_stretch,
            LeaveWarning::OutsideWindow { .. } => blocking.window,
            LeaveWarning::ShortNotice { .. } => blocking.notice,
            LeaveWarning::BlockedDates { blocks, .. } => *blocks,
            LeaveWarning::AreaQuota { .. } => false,
        }
    }
}

/// The warnings of `found` whose rule blocks under `advice`, in order.
pub fn blocking(advice: &RequestAdvice, found: &[LeaveWarning]) -> Vec<LeaveWarning> {
    found
        .iter()
        .filter(|warning| warning.blocks(&advice.blocking))
        .cloned()
        .collect()
}

/// The refusal of a request that breaks the `blocking` rules; `None`
/// when it breaks none.
pub fn blocked_message(blocking: &[LeaveWarning]) -> Option<String> {
    if blocking.is_empty() {
        return None;
    }
    let texts: Vec<String> = blocking.iter().map(LeaveWarning::text).collect();
    Some(format!("{BLOCKED_PREFIX} {}", texts.join(" ")))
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

/// The warnings of [`leave_warnings`] followed by one per blocked range
/// of `blocked` the request overlaps (S7), by their start; none when its
/// type does not deduct balance.
pub fn request_warnings(
    advice: &RequestAdvice,
    blocked: &[BlockedRange],
    start: NaiveDate,
    end: NaiveDate,
    requested_on: NaiveDate,
    deducts_balance: bool,
) -> Vec<LeaveWarning> {
    let mut found = leave_warnings(advice, start, end, requested_on, deducts_balance);
    found.extend(blocked_warnings(blocked, start, end, deducts_balance));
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
/// thresholds, its blocked dates and the server's date (the browser's
/// clock is not trusted).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WarningRules {
    pub advice: RequestAdvice,
    pub today: NaiveDate,
    /// The company's blocked dates (S7 of `odd/tasks/politicas-empresa.md`).
    #[serde(default)]
    pub blocked: Vec<BlockedRange>,
}

impl WarningRules {
    /// The warnings of the drawer's ISO dates ("aaaa-mm-dd") asked today;
    /// none until both are valid and in order.
    pub fn for_dates(&self, start: &str, end: &str, deducts_balance: bool) -> Vec<LeaveWarning> {
        let day = |value: &str| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok();
        match (day(start), day(end)) {
            (Some(start), Some(end)) if start <= end => request_warnings(
                &self.advice,
                &self.blocked,
                start,
                end,
                self.today,
                deducts_balance,
            ),
            _ => Vec::new(),
        }
    }

    /// The warnings of [`Self::for_dates`] whose rule refuses the request.
    pub fn blocking_for_dates(
        &self,
        start: &str,
        end: &str,
        deducts_balance: bool,
    ) -> Vec<LeaveWarning> {
        blocking(&self.advice, &self.for_dates(start, end, deducts_balance))
    }
}

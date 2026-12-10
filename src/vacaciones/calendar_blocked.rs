//! The company's blocked dates on the absences timeline (S7 of
//! `odd/tasks/politicas-empresa.md`): each range hatches its day columns,
//! names itself in them, in the day header's tooltip ([`range_text`]) and
//! in the day's spoken text, with its level ([`level`]).

use chrono::NaiveDate;

use crate::leaves::blocked::BlockedRange;
use crate::leaves::warnings::short_day;

/// "Cierre anual (del 20/12 al 5/1)".
pub fn range_text(range: &BlockedRange) -> String {
    format!(
        "{} (del {} al {})",
        range.name,
        short_day(range.start),
        short_day(range.end)
    )
}

/// What the range does to a request on its days.
pub const fn level(range: &BlockedRange) -> &'static str {
    if range.blocks {
        "impide pedir"
    } else {
        "avisa"
    }
}

/// The ranges covering `day`, in the order given (by start).
pub fn on(blocked: &[BlockedRange], day: NaiveDate) -> Vec<&BlockedRange> {
    blocked
        .iter()
        .filter(|range| range.start <= day && day <= range.end)
        .collect()
}

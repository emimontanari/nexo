//! The company's holidays on the absences timeline (S8 of
//! `odd/tasks/politicas-empresa.md`): each one shades its day column like
//! a weekend, with its name in the column, as the day header's tooltip
//! and in the day's spoken text. They only show: no count, balance or
//! rule reads them.

use chrono::NaiveDate;

use crate::leaves::holidays::Holiday;

/// The names of the holidays on `day`.
pub fn on(holidays: &[Holiday], day: NaiveDate) -> Vec<String> {
    holidays
        .iter()
        .filter(|holiday| holiday.day == day)
        .map(|holiday| holiday.name.clone())
        .collect()
}

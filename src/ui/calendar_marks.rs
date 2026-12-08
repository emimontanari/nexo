//! Marked days of a [`super::CalendarGrid`]: ranges of days a page wants
//! to set apart (a closure, a company event…), drawn as a hatched column
//! with the range's label as tooltip and in the day's spoken text. Generic:
//! the grid knows nothing of what a mark means.

use chrono::NaiveDate;

/// A range of days, both ends included, with what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayMark {
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// What the day's tooltip and spoken text say ("Cierre anual").
    pub label: String,
}

impl DayMark {
    pub fn new(start: NaiveDate, end: NaiveDate, label: impl Into<String>) -> Self {
        Self {
            start,
            end,
            label: label.into(),
        }
    }
}

/// The labels of the marks covering `day`, joined ("A, B"); `None` when
/// no mark covers it.
pub fn mark_label(marks: &[DayMark], day: NaiveDate) -> Option<String> {
    let labels: Vec<&str> = marks
        .iter()
        .filter(|mark| mark.start <= day && day <= mark.end)
        .map(|mark| mark.label.as_str())
        .collect();
    (!labels.is_empty()).then(|| labels.join(", "))
}

/// The hatch of a marked day (literal, so Tailwind finds it); also the
/// swatch of a legend entry for marked days.
pub const MARK_CLASSES: &str =
    "bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_4px,transparent_4px_8px)]";

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use leptos::prelude::*;

    use super::DayMark;
    use crate::ui::{CalendarGrid, CalendarPeriod, CalendarPerson};

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    /// A week of December 2026 (Monday 7 to Sunday 13) with `marks`.
    fn grid(marks: Vec<DayMark>, dense: bool) -> String {
        Owner::new().with(move || {
            let people = Signal::stored(vec![CalendarPerson::new("a", "Ana")]);
            let anchor = RwSignal::new(day(9));
            view! {
                <CalendarGrid
                    people
                    anchor
                    today=day(1)
                    period=CalendarPeriod::Week
                    cell=|_: &CalendarPerson, _| None
                    dense
                    marks
                />
            }
            .into_view()
            .to_html()
        })
    }

    #[test]
    fn without_marks_no_day_is_marked() {
        for dense in [false, true] {
            let html = grid(Vec::new(), dense);
            assert!(!html.contains("data-marked"), "{html}");
            assert!(!html.contains("repeating-linear-gradient"), "{html}");
            for day in crate::test_support::open_tags(&html, "data-day=") {
                assert!(!day.contains(" title="), "{day}");
            }
        }
    }

    #[test]
    fn marked_days_are_hatched_named_and_read_aloud() {
        for dense in [false, true] {
            let html = grid(vec![DayMark::new(day(8), day(9), "Cierre")], dense);
            // Two header cells and two body cells.
            assert_eq!(html.matches("data-marked").count(), 4, "{html}");
            assert_eq!(html.matches(r#"title="Cierre""#).count(), 2, "{html}");
            assert!(
                html.contains("martes 8 de diciembre, Cierre</span>"),
                "{html}"
            );
            assert!(html.contains("lunes 7 de diciembre</span>"), "{html}");
        }
    }
}

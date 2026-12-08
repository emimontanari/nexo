//! Marked days of a [`super::CalendarGrid`]: ranges of days a page wants
//! to set apart (a closure, a holiday…), drawn as a hatched column or as
//! a tinted one with a dot under the day number, with the range's label as
//! tooltip and in the day's spoken text. A day can be both. Generic: the
//! grid knows nothing of what a mark means.

use chrono::NaiveDate;

/// How a mark is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkStyle {
    /// Hatched column ([`MARK_CLASSES`]).
    #[default]
    Hatch,
    /// Tinted column ([`TINT_CLASSES`]) and a dot in the header.
    Tint,
}

/// A range of days, both ends included, with what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayMark {
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// What the day's tooltip and spoken text say ("Cierre anual").
    pub label: String,
    pub style: MarkStyle,
}

impl DayMark {
    /// A hatched range.
    pub fn new(start: NaiveDate, end: NaiveDate, label: impl Into<String>) -> Self {
        Self {
            start,
            end,
            label: label.into(),
            style: MarkStyle::Hatch,
        }
    }

    /// A tinted range.
    pub fn tinted(start: NaiveDate, end: NaiveDate, label: impl Into<String>) -> Self {
        Self {
            style: MarkStyle::Tint,
            ..Self::new(start, end, label)
        }
    }

    fn covers(&self, day: NaiveDate) -> bool {
        self.start <= day && day <= self.end
    }
}

/// What the marks say of one day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DayMarks {
    /// [`mark_label`].
    pub label: Option<String>,
    /// A hatched mark covers it.
    pub hatch: bool,
    /// A tinted mark covers it.
    pub tint: bool,
}

/// The marks of `day`.
pub fn day_marks(marks: &[DayMark], day: NaiveDate) -> DayMarks {
    let style = |style| marks.iter().any(|m| m.style == style && m.covers(day));
    DayMarks {
        label: mark_label(marks, day),
        hatch: style(MarkStyle::Hatch),
        tint: style(MarkStyle::Tint),
    }
}

/// The labels of the marks covering `day`, joined ("A, B"); `None` when
/// no mark covers it.
pub fn mark_label(marks: &[DayMark], day: NaiveDate) -> Option<String> {
    let labels: Vec<&str> = marks
        .iter()
        .filter(|mark| mark.covers(day))
        .map(|mark| mark.label.as_str())
        .collect();
    (!labels.is_empty()).then(|| labels.join(", "))
}

/// The hatch of a marked day (literal, so Tailwind finds it); also the
/// swatch of a legend entry for marked days.
pub const MARK_CLASSES: &str =
    "bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_4px,transparent_4px_8px)]";

/// The tint of a tinted day (a background color, so it shows under a
/// hatch too); also the swatch of a legend entry for tinted days.
pub const TINT_CLASSES: &str = "bg-danger-subtle";

/// The dot under the day number of a tinted day's header: a pseudo
/// element, so the header keeps its elements.
pub const TINT_DOT_CLASSES: &str =
    "after:mx-auto after:mt-0.5 after:block after:size-1.5 after:rounded-full after:bg-danger";

/// The background of a body cell that is not today: hatched, tinted, both,
/// a weekend's (dense layout) or none.
pub fn body_tint(hatch: bool, tint: bool, weekend: bool) -> &'static str {
    match (hatch, tint) {
        (true, true) => " bg-danger-subtle bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_4px,transparent_4px_8px)]",
        (true, false) => " bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_4px,transparent_4px_8px)]",
        (false, true) => " bg-danger-subtle",
        (false, false) if weekend => " bg-canvas",
        (false, false) => "",
    }
}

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

    #[test]
    fn tinted_days_are_tinted_with_a_dot_named_and_read_aloud() {
        for dense in [false, true] {
            let html = grid(
                vec![DayMark::tinted(day(10), day(10), "Aniversario")],
                dense,
            );
            // One header cell and one body cell, tinted but not hatched.
            let tinted = crate::test_support::open_tags(&html, "data-tinted");
            assert_eq!(tinted.len(), 2, "{html}");
            assert!(
                tinted.iter().all(|tag| tag.contains(super::TINT_CLASSES)),
                "{tinted:?}"
            );
            assert!(!html.contains("data-marked"), "{html}");
            assert!(!html.contains("repeating-linear-gradient"), "{html}");
            assert_eq!(html.matches(super::TINT_DOT_CLASSES).count(), 1, "{html}");
            assert_eq!(html.matches(r#"title="Aniversario""#).count(), 1, "{html}");
            assert!(
                html.contains("jueves 10 de diciembre, Aniversario</span>"),
                "{html}"
            );
        }
    }

    #[test]
    fn a_day_both_hatched_and_tinted_names_both() {
        for dense in [false, true] {
            let html = grid(
                vec![
                    DayMark::new(day(8), day(9), "Cierre"),
                    DayMark::tinted(day(9), day(9), "Aniversario"),
                ],
                dense,
            );
            assert_eq!(html.matches("data-marked").count(), 4, "{html}");
            let tinted = crate::test_support::open_tags(&html, "data-tinted");
            assert_eq!(tinted.len(), 2, "{html}");
            assert!(
                tinted.iter().all(|tag| tag.contains("data-marked")),
                "{tinted:?}"
            );
            assert!(tinted
                .iter()
                .all(|tag| tag.contains("repeating-linear-gradient")));
            assert_eq!(html.matches(r#"title="Cierre, Aniversario""#).count(), 1);
            assert_eq!(html.matches(r#"title="Cierre""#).count(), 1, "{html}");
            assert!(
                html.contains("miércoles 9 de diciembre, Cierre, Aniversario</span>"),
                "{html}"
            );
        }
    }
}

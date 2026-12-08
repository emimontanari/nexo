//! The company's blocked dates on both absence calendars (S7 of
//! `odd/tasks/politicas-empresa.md`): each range marks its day columns of
//! the grid ([`crate::ui::DayMark`]) and is listed in the legend under
//! "Fechas bloqueadas", with its dates and whether it warns or blocks.

use chrono::NaiveDate;
use leptos::prelude::*;

use crate::leaves::blocked::BlockedRange;
use crate::leaves::warnings::short_day;
use crate::ui::calendar_marks::MARK_CLASSES;
use crate::ui::DayMark;

/// "Cierre anual (del 20/12 al 5/1)".
pub fn range_text(range: &BlockedRange) -> String {
    format!(
        "{} (del {} al {})",
        range.name,
        short_day(range.start),
        short_day(range.end)
    )
}

/// The marks of the grid: one per range, named as the legend names it.
pub fn marks(blocked: &[BlockedRange]) -> Vec<DayMark> {
    blocked
        .iter()
        .map(|range| DayMark::new(range.start, range.end, range_text(range)))
        .collect()
}

/// The legend's "Fechas bloqueadas" of the ranges touching `first`–`last`;
/// nothing without one.
pub fn blocked_legend(
    blocked: &[BlockedRange],
    first: NaiveDate,
    last: NaiveDate,
) -> Option<impl IntoView> {
    let items: Vec<_> = blocked
        .iter()
        .filter(|range| range.overlaps(first, last))
        .map(|range| {
            let level = if range.blocks {
                "impide pedir"
            } else {
                "avisa"
            };
            view! {
                <li class="text-sm text-ink">{format!("{}, {level}", range_text(range))}</li>
            }
        })
        .collect();
    (!items.is_empty()).then(|| {
        view! {
            <div data-calendario="bloqueadas" class="flex flex-wrap items-center gap-x-3 gap-y-2">
                <span class="flex items-center gap-2 text-sm font-semibold text-ink">
                    <span
                        aria-hidden="true"
                        class=format!("inline-block size-5 shrink-0 rounded border border-line {MARK_CLASSES}")
                    ></span>
                    <span id="calendario-bloqueadas">"Fechas bloqueadas"</span>
                </span>
                <ul aria-labelledby="calendario-bloqueadas" class="flex flex-wrap gap-x-4 gap-y-1">
                    {items}
                </ul>
            </div>
        }
    })
}

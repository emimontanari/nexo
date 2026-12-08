//! The company's holidays on both absence calendars (S8 of
//! `odd/tasks/politicas-empresa.md`): each one tints its day column of the
//! grid ([`crate::ui::DayMark::tinted`], apart from the hatch of the
//! blocked dates) with its name as tooltip and spoken text, and is listed
//! in the legend under "Feriados" ("25/5 Día de la Revolución de Mayo").
//! They only show: no count, balance or rule reads them.

use leptos::prelude::*;

use crate::leaves::holidays::Holiday;
use crate::leaves::warnings::short_day;
use crate::ui::calendar_marks::TINT_CLASSES;
use crate::ui::DayMark;

/// The marks of the grid: one per holiday, named.
pub fn marks(holidays: &[Holiday]) -> Vec<DayMark> {
    holidays
        .iter()
        .map(|holiday| DayMark::tinted(holiday.day, holiday.day, holiday.name.clone()))
        .collect()
}

/// The legend's "Feriados" of the month; nothing without one.
pub fn holidays_legend(holidays: &[Holiday]) -> Option<impl IntoView> {
    let items: Vec<_> = holidays
        .iter()
        .map(|holiday| {
            view! {
                <li class="text-sm text-ink">{format!("{} {}", short_day(holiday.day), holiday.name)}</li>
            }
        })
        .collect();
    (!items.is_empty()).then(|| {
        view! {
            <div data-calendario="feriados" class="flex flex-wrap items-center gap-x-3 gap-y-2">
                <span class="flex items-center gap-2 text-sm font-semibold text-ink">
                    <span
                        aria-hidden="true"
                        class=format!("inline-block size-5 shrink-0 rounded border border-line {TINT_CLASSES}")
                    ></span>
                    <span id="calendario-feriados">"Feriados"</span>
                </span>
                <ul aria-labelledby="calendario-feriados" class="flex flex-wrap gap-x-4 gap-y-1">
                    {items}
                </ul>
            </div>
        }
    })
}

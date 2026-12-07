//! Dates of a request: the "Fechas" cell of both tables ("1 mar 2027 →
//! 9 mar 2027") and the period tiles of the detail drawer. The arrow is
//! decorative; screen readers hear "al" between the dates.

use chrono::NaiveDate;
use leptos::prelude::*;

use super::format::{date_tile, short_date};
use crate::ui::{Icon, IconName};

/// The decorative arrow between two dates, read as "al".
fn arrow(size: u32) -> impl IntoView {
    view! {
        <Icon name=IconName::ArrowRight size=size class="shrink-0 text-ink-muted"/>
        <span class="sr-only">" al "</span>
    }
}

/// "1 mar 2027 → 9 mar 2027" (one date for a single day).
#[component]
pub(super) fn DateRange(start: NaiveDate, end: NaiveDate) -> impl IntoView {
    let end = (end != start).then(|| {
        view! {
            {arrow(16)}
            <span>{short_date(end)}</span>
        }
    });
    view! {
        <span class="inline-flex items-center gap-2 whitespace-nowrap tabular-nums">
            <span>{short_date(start)}</span>
            {end}
        </span>
    }
}

/// One tile: the big day number, below it "mar 27".
fn tile(date: NaiveDate) -> impl IntoView {
    let (day, month) = date_tile(date);
    view! {
        <time
            datetime=date.format("%Y-%m-%d").to_string()
            class="flex w-20 flex-col items-center rounded-control border border-line bg-surface px-3 py-2"
        >
            <span class="text-2xl font-semibold text-ink tabular-nums">{day}</span>
            <span class="text-sm text-ink-muted">{month}</span>
        </time>
    }
}

/// Day tiles of the period joined by an arrow (one tile for a single day).
#[component]
pub(super) fn PeriodTiles(start: NaiveDate, end: NaiveDate) -> impl IntoView {
    let end = (end != start).then(|| view! { {arrow(20)} {tile(end)} });
    view! {
        <div class="flex items-center gap-3">
            {tile(start)}
            {end}
        </div>
    }
}

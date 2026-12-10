//! Draws the month timeline ([`super::timeline`]) as three CSS grids that
//! share their columns (header, people, "Ausentes por día") inside one
//! horizontally scrolling region, with ARIA table roles: a column header
//! per day, a row header per person and a cell per bar. The name column
//! stays put while the days scroll.
//!
//! A bar the viewer may open is a button that opens the request's detail
//! drawer ([`DetailState::open`]); any other bar is a focusable image with
//! the same text alternative, never a button. Styling uses the tokens of
//! `style/tailwind.css` only.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;

use super::absences::{AbsentPerson, DailyQuota};
use super::detail_view::DetailState;
use super::timeline::{
    bar, body_min_rem, label_runs, row_summary, weeks, Bar, DayColumn, DAY_MIN_REM,
};
use crate::ui::calendar::WEEKDAYS_LETTER;
use crate::ui::{Avatar, AvatarSize, Icon, IconName};

/// Hatch of a blocked day, on the surface or on a shaded day (literal, so
/// Tailwind finds them).
pub const HATCH: &str =
    "bg-[repeating-linear-gradient(135deg,var(--color-surface)_0_6px,var(--color-line)_6px_8px)]";
const HATCH_OFF: &str = "bg-[repeating-linear-gradient(135deg,var(--color-surface-muted)_0_6px,var(--color-line)_6px_8px)]";
const HATCH_HOLIDAY: &str = "bg-[repeating-linear-gradient(135deg,var(--color-holiday-subtle)_0_6px,var(--color-line)_6px_8px)]";
/// A weekend day: neutral shading.
pub const WEEKEND: &str = "bg-surface-muted";
/// A holiday: its own tint, apart from weekends at a glance (S8 of
/// `odd/tasks/licencias-referencia.md`); never alone (see [`HOLIDAY_MARK`]).
pub const HOLIDAY: &str = "bg-holiday-subtle";
/// The small mark of a holiday's header, and of its legend entry.
pub const HOLIDAY_MARK: &str = "absolute top-0.5 right-0.5 size-1.5 rounded-pill bg-holiday-fg";
/// A highlighted column (the summary's warning pressed).
const FLASH: &str = " outline-2 -outline-offset-2 outline-warning-fg";
/// The sticky first column.
const STICKY: &str = "sticky left-0 z-[4] border-r border-line bg-surface";

/// Background of a day: hatched when blocked, tinted on holidays (even
/// on a weekend), shaded on weekends.
fn shade(column: &DayColumn) -> &'static str {
    match (!column.blocked.is_empty(), column.holiday(), column.weekend) {
        (true, true, _) => HATCH_HOLIDAY,
        (true, false, true) => HATCH_OFF,
        (true, false, false) => HATCH,
        (false, true, _) => HOLIDAY,
        (false, false, true) => WEEKEND,
        (false, false, false) => "",
    }
}

/// The week separator before every Monday but the first column.
fn edge(column: &DayColumn, at: usize) -> &'static str {
    if at > 0 && column.day.weekday().num_days_from_monday() == 0 {
        "border-l border-line-strong"
    } else {
        ""
    }
}

/// Grid column of day `at` (the names take the first one).
fn col(at: usize) -> usize {
    at + 2
}

/// The shared columns: names, then the days, never narrower than
/// [`DAY_MIN_REM`] (the width the bar labels are sized against).
fn template(days: usize) -> String {
    format!(
        "grid-template-columns: var(--cal-name) repeat({days}, minmax({DAY_MIN_REM}rem, 1fr)); \
         min-width: calc(var(--cal-name) + {days} * {DAY_MIN_REM}rem)"
    )
}

/// The timeline of one month.
#[component]
pub(super) fn Timeline(
    /// Base of the ids.
    id: &'static str,
    columns: Vec<DayColumn>,
    people: Arc<Vec<AbsentPerson>>,
    /// Indexes into `people` of the rows on screen.
    shown: Signal<Vec<usize>>,
    /// "4 de 8 · Ventas".
    count: Signal<String>,
    quota: Option<DailyQuota>,
    /// The over-cap columns are highlighted.
    flash: RwSignal<bool>,
    detail: Option<DetailState>,
    /// Accessible name of the table.
    #[prop(into)]
    caption: String,
    /// Accessible name of the scrolling region.
    #[prop(into)]
    region: String,
) -> impl IntoView {
    let (Some(first), Some(last)) = (
        columns.first().map(|c| c.day),
        columns.last().map(|c| c.day),
    ) else {
        return ().into_any();
    };
    let over: Arc<HashSet<usize>> = Arc::new(
        quota
            .iter()
            .flat_map(|q| q.daily.iter().enumerate().filter(|(_, n)| **n > q.max))
            .map(|(at, _)| at)
            .collect(),
    );
    let columns = Arc::new(columns);
    let style = template(columns.len());
    let head = header(&columns, &style, count);
    let body = {
        let (columns, over, style) = (columns.clone(), over.clone(), style.clone());
        move || {
            let rows: Vec<(usize, AbsentPerson)> = shown
                .get()
                .into_iter()
                .filter_map(|at| people.get(at).cloned())
                .enumerate()
                .map(|(row, person)| (row + 1, person))
                .collect();
            (!rows.is_empty())
                .then(|| body(&columns, &style, &rows, (first, last), &over, flash, detail))
        }
    };
    let foot = quota.map(|quota| footer(&columns, &style, &quota, &over, flash));
    // `relative`: the scroller is the containing block of the absolutely
    // positioned screen-reader text of its days, which would otherwise
    // escape it and widen the page on narrow screens.
    view! {
        <div
            id=format!("{id}-scroll")
            role="region"
            aria-label=region
            tabindex="0"
            class="relative overflow-x-auto [--cal-name:10.5rem] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 sm:[--cal-name:15.5rem]"
        >
            <div
                role="table"
                aria-label=caption
                aria-colcount=(columns.len() + 1).to_string()
                data-calendario="tabla"
            >
                {head}
                {body}
                {foot}
            </div>
        </div>
    }
    .into_any()
}

/// The week row and a column header per day, under "Personas".
fn header(columns: &[DayColumn], style: &str, count: Signal<String>) -> impl IntoView {
    let weeks = weeks(columns)
        .into_iter()
        .map(|week| {
            let (from, to, label) = (week.first, week.last, week.label);
            let edge = if from > 0 { "border-l border-line-strong" } else { "" };
            view! {
                <div
                    aria-hidden="true"
                    class=format!("h-6.5 overflow-hidden px-2 py-1 text-xs font-semibold whitespace-nowrap text-ink-muted {edge}")
                    style=format!("grid-row: 1; grid-column: {} / {}", col(from), col(to) + 1)
                >
                    {label}
                </div>
            }
        })
        .collect_view();
    let days = columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            let holiday = column.holiday();
            let number = match (column.today, holiday) {
                (true, _) => "bg-brand-600 text-on-brand",
                (false, true) => "text-holiday-fg",
                (false, false) => "text-ink",
            };
            let letter = if holiday { "text-holiday-fg" } else { "text-ink-muted" };
            let mark = holiday.then(|| view! {
                <span aria-hidden="true" data-calendario="feriado" class=HOLIDAY_MARK></span>
            });
            view! {
                <div
                    role="columnheader"
                    aria-colindex=col(at).to_string()
                    aria-current=column.today.then_some("date")
                    data-day=column.day.to_string()
                    data-today=column.today.then_some("")
                    data-weekend=column.weekend.then_some("")
                    data-marked=(!column.blocked.is_empty()).then_some("")
                    data-tinted=(!column.holidays.is_empty()).then_some("")
                    title=column.title()
                    class=format!(
                        "relative flex h-10.5 flex-col items-center justify-center border-b border-line tabular-nums {} {}",
                        shade(column),
                        edge(column, at),
                    )
                    style=format!("grid-row: 2; grid-column: {}", col(at))
                >
                    {mark}
                    <span aria-hidden="true" class=format!("text-xs {letter}")>
                        {WEEKDAYS_LETTER[column.day.weekday().num_days_from_monday() as usize]}
                    </span>
                    <b
                        aria-hidden="true"
                        class=format!("inline-flex size-5.5 items-center justify-center rounded-pill text-xs font-semibold {number}")
                    >
                        {column.day.day()}
                    </b>
                    <span class="sr-only">{column.spoken()}</span>
                </div>
            }
        })
        .collect_view();
    view! {
        <div role="rowgroup" class="grid" style=style.to_owned()>
            <div role="row" class="contents">
                <div
                    role="columnheader"
                    aria-colindex="1"
                    class=format!("{STICKY} flex flex-col justify-center border-b px-4")
                    style="grid-row: 1 / 3; grid-column: 1"
                >
                    <b class="text-sm font-semibold text-ink">"Personas"</b>
                    <small data-calendario="conteo" class="text-xs text-ink-muted">{move || count.get()}</small>
                </div>
                {weeks}
                {days}
            </div>
        </div>
    }
}

/// The people's rows over the day columns (shading, names of holidays
/// and blocked dates, today's line).
fn body(
    columns: &[DayColumn],
    style: &str,
    rows: &[(usize, AbsentPerson)],
    (first, last): (NaiveDate, NaiveDate),
    over: &Arc<HashSet<usize>>,
    flash: RwSignal<bool>,
    detail: Option<DetailState>,
) -> impl IntoView {
    let count = rows.len();
    // Every row and the room under them (S8).
    let span = "grid-row: 1 / -1";
    let backdrop = columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            let base = format!("z-0 {} {}", shade(column), edge(column, at));
            let lit = over.contains(&at);
            view! {
                <div
                    aria-hidden="true"
                    data-day=column.day.to_string()
                    data-marked=(!column.blocked.is_empty()).then_some("")
                    data-tinted=(!column.holidays.is_empty()).then_some("")
                    class=move || if lit && flash.get() { format!("{base}{FLASH}") } else { base.clone() }
                    style=format!("{span}; grid-column: {}", col(at))
                ></div>
            }
        })
        .collect_view();
    // A name longer than the rows ends in an ellipsis (its full text is in
    // the column header's title and spoken text); positioned, so it never
    // makes the rows taller.
    let labels = label_runs(columns)
        .into_iter()
        .map(|run| {
            view! {
                <div
                    aria-hidden="true"
                    data-calendario="marca"
                    class="pointer-events-none relative z-[1] flex items-center justify-center overflow-hidden"
                    style=format!("{span}; grid-column: {} / {}", col(run.first), col(run.last) + 1)
                >
                    <span class="absolute max-h-full rotate-180 overflow-hidden text-xs font-semibold text-ellipsis whitespace-nowrap text-ink-muted [writing-mode:vertical-rl]">
                        {run.label}
                    </span>
                </div>
            }
        })
        .collect_view();
    let today = columns.iter().position(|c| c.today).map(|at| {
        view! {
            <div
                aria-hidden="true"
                data-calendario="hoy"
                class="pointer-events-none z-[1] w-0.5 justify-self-center bg-brand-600"
                style=format!("{span}; grid-column: {}", col(at))
            ></div>
        }
    });
    let rows = rows
        .iter()
        .map(|(row, person)| person_row(*row, person, (first, last), detail))
        .collect_view();
    // Rows of 2.75rem; with few people the area is still tall enough for
    // the longest name in a column, and the room goes under the rows
    // (S8 of `odd/tasks/licencias-referencia.md`), where the name column
    // goes on so the days never show through it.
    let style = format!(
        "{style}; grid-template-rows: repeat({count}, 2.75rem) 1fr; min-height: {}rem",
        body_min_rem(columns)
    );
    view! {
        <div role="rowgroup" class="grid" style=style>
            {backdrop}
            {labels}
            {today}
            {rows}
            <div
                aria-hidden="true"
                data-calendario="relleno"
                class=STICKY
                style=format!("grid-row: {}; grid-column: 1", count + 1)
            ></div>
        </div>
    }
}

/// One person: the row header (avatar, name, absences in words) and a
/// cell per bar.
fn person_row(
    row: usize,
    person: &AbsentPerson,
    (first, last): (NaiveDate, NaiveDate),
    detail: Option<DetailState>,
) -> impl IntoView {
    let place = format!("grid-row: {row}");
    let bars = person
        .absences
        .iter()
        .filter_map(|absence| bar(&person.name, absence, first, last))
        .map(|bar| bar_cell(&place, bar, first, detail))
        .collect_view();
    view! {
        <div role="row" class="contents" data-persona=person.name.clone()>
            <div
                aria-hidden="true"
                class="pointer-events-none z-[1] border-b border-line"
                style=format!("{place}; grid-column: 1 / -1")
            ></div>
            <div
                role="rowheader"
                aria-colindex="1"
                class=format!("{STICKY} flex min-w-0 items-center gap-2.5 border-b px-4")
                style=format!("{place}; grid-column: 1")
            >
                <span aria-hidden="true" class="hidden sm:inline-flex">
                    <Avatar name=person.name.clone() size=AvatarSize::Sm decorative=true/>
                </span>
                <span class="min-w-0">
                    <b class="block truncate text-sm font-semibold text-ink">{person.name.clone()}</b>
                    <small class="block truncate text-xs text-ink-muted">
                        {row_summary(&person.absences, first, last)}
                    </small>
                </span>
            </div>
            {bars}
        </div>
    }
}

/// A bar in its cell: a button when the viewer may open the request,
/// a focusable image otherwise.
fn bar_cell(place: &str, bar: Bar, first: NaiveDate, detail: Option<DetailState>) -> impl IntoView {
    let from = (bar.from - first).num_days() as usize;
    let span = (bar.to - bar.from).num_days() as usize + 1;
    let tone = if bar.pending {
        "border-[1.5px] border-dashed border-info bg-info-subtle text-info-fg"
    } else {
        "border border-success bg-success-subtle text-success-fg"
    };
    let fit = if bar.label.is_some() {
        "px-1.5"
    } else {
        "justify-center"
    };
    let class = format!(
        "flex h-7 w-full min-w-0 items-center gap-1 overflow-hidden rounded-control text-left text-xs font-semibold whitespace-nowrap focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 motion-safe:transition-colors {tone} {fit}"
    );
    let icon = if bar.pending {
        IconName::Clock
    } else {
        IconName::Check
    };
    let face = view! {
        <Icon name=icon size=12/>
        {bar.label.clone().map(|label| view! { <span class="truncate">{label}</span> })}
    };
    let control = match (bar.request.clone(), detail) {
        (Some(request), Some(detail)) => view! {
            <button
                type="button"
                aria-label=bar.spoken.clone()
                aria-haspopup="dialog"
                title=bar.spoken.clone()
                class=format!("{class} cursor-pointer hover:[&>span]:underline")
                on:click=move |_| detail.open(request.clone())
            >
                {face}
            </button>
        }
        .into_any(),
        _ => view! {
            <span role="img" tabindex="0" aria-label=bar.spoken.clone() title=bar.spoken.clone() class=class>
                {face}
            </span>
        }
        .into_any(),
    };
    view! {
        <div
            role="cell"
            aria-colindex=col(from).to_string()
            aria-colspan=span.to_string()
            data-bar=if bar.pending { "solicitada" } else { "aprobada" }
            data-from=bar.from.to_string()
            data-to=bar.to.to_string()
            data-span=span.to_string()
            class="z-[2] mx-0.5 flex min-w-0 items-center"
            style=format!("{place}; grid-column: {} / {}", col(from), col(from) + span)
        >
            {control}
        </div>
    }
}

/// "Ausentes por día": the listed people away each day against the cap.
fn footer(
    columns: &[DayColumn],
    style: &str,
    quota: &DailyQuota,
    over: &Arc<HashSet<usize>>,
    flash: RwSignal<bool>,
) -> impl IntoView {
    let max = quota.max;
    let cells = columns
        .iter()
        .zip(quota.daily.iter().copied())
        .enumerate()
        .map(|(at, (column, away))| {
            let lit = over.contains(&at);
            let (tone, content) = if lit {
                (
                    "bg-warning-subtle text-warning-fg shadow-[inset_0_3px_0_var(--color-warning)]",
                    view! {
                        <Icon name=IconName::TriangleAlert size=12/>
                        {away}
                        <span class="sr-only">", supera el máximo"</span>
                    }
                    .into_any(),
                )
            } else if away == 0 {
                (
                    "font-normal text-ink-muted",
                    view! { <span aria-hidden="true">"·"</span><span class="sr-only">"0"</span> }
                        .into_any(),
                )
            } else if away == max {
                ("text-ink", view! { {away} }.into_any())
            } else {
                ("text-ink-muted", view! { {away} }.into_any())
            };
            let shade = if lit { "" } else { shade(column) };
            let base = format!(
                "flex h-10 items-center justify-center gap-px text-xs font-semibold tabular-nums {tone} {shade} {}",
                edge(column, at)
            );
            view! {
                <div
                    role="cell"
                    aria-colindex=col(at).to_string()
                    data-day=column.day.to_string()
                    data-over=lit.then_some("")
                    class=move || if lit && flash.get() { format!("{base}{FLASH}") } else { base.clone() }
                    style=format!("grid-column: {}", col(at))
                >
                    {content}
                </div>
            }
        })
        .collect_view();
    view! {
        <div role="rowgroup" data-calendario="por-dia" class="grid border-t border-line-strong" style=style.to_owned()>
            <div role="row" class="contents">
                <div
                    role="rowheader"
                    aria-colindex="1"
                    class=format!("{STICKY} flex h-10 flex-col justify-center px-4")
                    style="grid-column: 1"
                >
                    <b class="text-sm font-semibold text-ink">"Ausentes por día"</b>
                    <small class="text-xs text-ink-muted">{format!("Máximo {max} a la vez")}</small>
                </div>
                {cells}
            </div>
        </div>
    }
}

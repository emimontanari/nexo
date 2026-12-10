//! Person × day calendar (F0-17, issue #34).
//!
//! - [`CalendarGrid`]: a Gantt-like `<table>` (README §2.6 "Calendario",
//!   admin.md §3.1, colaborador.md §11–§12): a sticky first column of
//!   people (avatar + name, with the count in its header), one column per
//!   day of the period with weekday and day number, today highlighted
//!   (`aria-current="date"`), cells colored by a [`StatusTone`] with their
//!   text (color is never the only cue), a legend, and period navigation
//!   (previous / next / "Hoy") around the period label. The grid scrolls
//!   horizontally with the person column fixed.
//! - [`CalendarPeriod`]: a week (Monday to Sunday) or a calendar month
//!   around the `anchor` date; [`period_days`], [`period_label`] and
//!   [`shift_period`] are the date math behind it.
//!
//! `today` is a prop (not read from the clock) so server and browser
//! render the same grid.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use std::sync::Arc;

use chrono::{Datelike, Days, Months, NaiveDate};
use leptos::either::Either;
use leptos::prelude::*;

use super::avatar::{Avatar, AvatarSize};
use super::button::{Button, ButtonSize, ButtonVariant, IconButton};
use super::calendar_marks::{
    body_tint, day_marks, DayMark, DayMarks, MARK_CLASSES, TINT_CLASSES, TINT_DOT_CLASSES,
};
use super::card::StatusTone;
use super::form::field_id;
use super::icon::{Icon, IconName};

/// One row of a [`CalendarGrid`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarPerson {
    /// Stable id.
    pub key: String,
    /// Full name.
    pub name: String,
    /// Grey line under the name (position, area).
    pub subtitle: Option<String>,
    /// Photo URL.
    pub src: Option<String>,
}

impl CalendarPerson {
    /// A person shown with initials.
    pub fn new(key: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            subtitle: None,
            src: None,
        }
    }

    /// Adds the grey line under the name.
    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Adds a photo.
    pub fn with_photo(mut self, src: impl Into<String>) -> Self {
        self.src = Some(src.into());
        self
    }
}

/// Content of one person-day cell: its text and color.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarCell {
    /// Color of the cell.
    pub tone: StatusTone,
    /// Visible text ("Vacaciones", "09:00 - 18:00", "Descanso"); a bar
    /// shows it on its first day only.
    pub label: String,
    /// Part of a bar that spans several days; `None`: a chip of its own.
    pub bar: Option<CalendarBar>,
    /// Not settled yet ("En proceso"): dashed border and stripes.
    pub pending: bool,
    /// What a screen reader (and the tooltip) says instead of `label`.
    pub description: Option<String>,
}

/// Where a day sits in a bar: its first and/or last day get rounded ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarBar {
    pub first: bool,
    pub last: bool,
}

impl CalendarBar {
    /// Value of `data-bar`.
    pub const fn slug(self) -> &'static str {
        match (self.first, self.last) {
            (true, true) => "single",
            (true, false) => "first",
            (false, true) => "last",
            (false, false) => "middle",
        }
    }
}

impl CalendarCell {
    /// A colored cell with its text.
    pub fn new(tone: StatusTone, label: impl Into<String>) -> Self {
        Self {
            tone,
            label: label.into(),
            bar: None,
            pending: false,
            description: None,
        }
    }

    /// Makes the cell one day of a bar (`first` / `last`: its ends).
    pub fn bar(mut self, first: bool, last: bool) -> Self {
        self.bar = Some(CalendarBar { first, last });
        self
    }

    /// Marks it as not settled yet.
    pub fn pending(mut self) -> Self {
        self.pending = true;
        self
    }

    /// Adds the spoken text (and tooltip).
    pub fn described(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }
}

/// One entry of the legend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegendItem {
    /// Color.
    pub tone: StatusTone,
    /// Meaning ("Vacaciones").
    pub label: String,
}

impl LegendItem {
    /// A legend entry.
    pub fn new(tone: StatusTone, label: impl Into<String>) -> Self {
        Self {
            tone,
            label: label.into(),
        }
    }
}

/// Span of days shown by a [`CalendarGrid`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarPeriod {
    /// Monday to Sunday of the anchor's week.
    #[default]
    Week,
    /// Every day of the anchor's month.
    Month,
}

/// Days of the period that contains `anchor`, in order.
pub fn period_days(period: CalendarPeriod, anchor: NaiveDate) -> Vec<NaiveDate> {
    match period {
        CalendarPeriod::Week => {
            let back = u64::from(anchor.weekday().num_days_from_monday());
            let monday = anchor.checked_sub_days(Days::new(back)).unwrap_or(anchor);
            monday.iter_days().take(7).collect()
        }
        CalendarPeriod::Month => {
            let first = anchor.with_day(1).unwrap_or(anchor);
            first
                .iter_days()
                .take_while(|day| day.month() == first.month())
                .collect()
        }
    }
}

/// Short weekday names, Monday first.
pub const WEEKDAYS_SHORT: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];
/// Weekday names, Monday first.
const WEEKDAYS: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];
/// Short month names.
const MONTHS_SHORT: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];
/// Month names.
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

fn weekday_index(day: NaiveDate) -> usize {
    day.weekday().num_days_from_monday() as usize
}

fn month_index(day: NaiveDate) -> usize {
    day.month0() as usize
}

/// "lunes 30 de noviembre".
pub fn long_date(day: NaiveDate) -> String {
    format!(
        "{} {} de {}",
        WEEKDAYS[weekday_index(day)],
        day.day(),
        MONTHS[month_index(day)]
    )
}

/// Label of the period: "30 nov – 6 dic 2026" for a week, "diciembre 2026"
/// for a month.
pub fn period_label(period: CalendarPeriod, anchor: NaiveDate) -> String {
    let days = period_days(period, anchor);
    let (Some(&start), Some(&end)) = (days.first(), days.last()) else {
        return String::new();
    };
    let month = |day: NaiveDate| MONTHS_SHORT[month_index(day)];
    match period {
        CalendarPeriod::Month => format!("{} {}", MONTHS[month_index(start)], start.year()),
        CalendarPeriod::Week if start.year() != end.year() => format!(
            "{} {} {} – {} {} {}",
            start.day(),
            month(start),
            start.year(),
            end.day(),
            month(end),
            end.year()
        ),
        CalendarPeriod::Week if start.month() != end.month() => format!(
            "{} {} – {} {} {}",
            start.day(),
            month(start),
            end.day(),
            month(end),
            end.year()
        ),
        CalendarPeriod::Week => format!(
            "{} – {} {} {}",
            start.day(),
            end.day(),
            month(end),
            end.year()
        ),
    }
}

/// Anchor of the previous (`forward == false`) or next period: a week
/// moves 7 days, a month moves to the first day of the other month.
pub fn shift_period(period: CalendarPeriod, anchor: NaiveDate, forward: bool) -> NaiveDate {
    let shifted = match (period, forward) {
        (CalendarPeriod::Week, true) => anchor.checked_add_days(Days::new(7)),
        (CalendarPeriod::Week, false) => anchor.checked_sub_days(Days::new(7)),
        (CalendarPeriod::Month, true) => anchor
            .with_day(1)
            .and_then(|first| first.checked_add_months(Months::new(1))),
        (CalendarPeriod::Month, false) => anchor
            .with_day(1)
            .and_then(|first| first.checked_sub_months(Months::new(1))),
    };
    shifted.unwrap_or(anchor)
}

/// Background and text of a tone (literal, so Tailwind finds them).
const fn tone_classes(tone: StatusTone) -> &'static str {
    match tone {
        StatusTone::Success => "bg-success-subtle text-success-fg",
        StatusTone::Warning => "bg-warning-subtle text-warning-fg",
        StatusTone::Danger => "bg-danger-subtle text-danger-fg",
        StatusTone::Info => "bg-info-subtle text-info-fg",
        StatusTone::Neutral => "bg-neutral-subtle text-neutral-fg",
        StatusTone::Done => "bg-done-subtle text-done-fg",
    }
}

/// Border, background and text of a bar or swatch in `tone`; pending
/// ones get a dashed border and stripes (literal, so Tailwind finds them).
pub const fn bar_tone_classes(tone: StatusTone, pending: bool) -> &'static str {
    match (tone, pending) {
        (StatusTone::Success, false) => "border-success bg-success-subtle text-success-fg",
        (StatusTone::Warning, false) => "border-warning bg-warning-subtle text-warning-fg",
        (StatusTone::Danger, false) => "border-danger bg-danger-subtle text-danger-fg",
        (StatusTone::Info, false) => "border-info bg-info-subtle text-info-fg",
        (StatusTone::Neutral, false) => "border-neutral bg-neutral-subtle text-neutral-fg",
        (StatusTone::Done, false) => "border-done bg-done-subtle text-done-fg",
        (StatusTone::Success, true) => "border-dashed border-success bg-success-subtle text-success-fg bg-[repeating-linear-gradient(135deg,var(--color-success-subtle)_0_5px,var(--color-surface)_5px_10px)]",
        (StatusTone::Warning, true) => "border-dashed border-warning bg-warning-subtle text-warning-fg bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_5px,var(--color-surface)_5px_10px)]",
        (StatusTone::Danger, true) => "border-dashed border-danger bg-danger-subtle text-danger-fg bg-[repeating-linear-gradient(135deg,var(--color-danger-subtle)_0_5px,var(--color-surface)_5px_10px)]",
        (StatusTone::Info, true) => "border-dashed border-info bg-info-subtle text-info-fg bg-[repeating-linear-gradient(135deg,var(--color-info-subtle)_0_5px,var(--color-surface)_5px_10px)]",
        (StatusTone::Neutral, true) => "border-dashed border-neutral bg-neutral-subtle text-neutral-fg bg-[repeating-linear-gradient(135deg,var(--color-neutral-subtle)_0_5px,var(--color-surface)_5px_10px)]",
        (StatusTone::Done, true) => "border-dashed border-done bg-done-subtle text-done-fg bg-[repeating-linear-gradient(135deg,var(--color-done-subtle)_0_5px,var(--color-surface)_5px_10px)]",
    }
}

/// Ends of a bar day: rounded and bordered where the bar starts or stops.
const fn bar_end_classes(bar: CalendarBar) -> &'static str {
    match (bar.first, bar.last) {
        (true, true) => "mx-[3px] justify-center rounded-control border-x",
        (true, false) => "ml-[3px] rounded-l-control border-l pl-1.5",
        (false, true) => "mr-[3px] rounded-r-control border-r",
        (false, false) => "",
    }
}

/// One-letter weekday names, Monday first (dense header).
pub const WEEKDAYS_LETTER: [&str; 7] = ["L", "M", "M", "J", "V", "S", "D"];

/// Month names with a capital ("Diciembre").
pub fn month_title(day: NaiveDate) -> String {
    let name = MONTHS[month_index(day)];
    let mut chars = name.chars();
    let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
    format!(
        "{}{} {}",
        first.unwrap_or_default(),
        chars.as_str(),
        day.year()
    )
}

fn is_weekend(day: NaiveDate) -> bool {
    weekday_index(day) >= 5
}

/// Person × day grid.
#[component]
pub fn CalendarGrid<F>(
    /// The rows.
    #[prop(into)]
    people: Signal<Vec<CalendarPerson>>,
    /// A date inside the period on screen; the navigation moves it.
    anchor: RwSignal<NaiveDate>,
    /// Today's date (highlighted; target of "Hoy").
    today: NaiveDate,
    /// Week or month.
    #[prop(optional)]
    period: CalendarPeriod,
    /// Content of the cell of a person on a day; `None` leaves it empty.
    cell: F,
    /// Colors and their meaning, under the grid.
    #[prop(optional)]
    legend: Vec<LegendItem>,
    /// Accessible name of the grid (visually hidden `<caption>`).
    #[prop(default = "Calendario".into(), into)]
    caption: String,
    /// Header of the person column ("Colaboradores (N)").
    #[prop(default = "Colaboradores".into(), into)]
    people_label: String,
    /// Base of the generated ids; generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// Month planner layout: 32 px day columns in a fixed `colgroup`, a
    /// month row over the day row, sticky headers, tinted weekends and
    /// the period label between the arrows.
    #[prop(optional)]
    dense: bool,
    /// Extra controls at the right of the navigation (search, filters).
    #[prop(optional, into)]
    toolbar: Option<ViewFn>,
    /// Shown instead of the rows when there are no people.
    #[prop(optional, into)]
    empty: Option<ViewFn>,
    /// Ranges of days set apart: a hatched or tinted column with the
    /// label as tooltip and in the day's spoken text.
    #[prop(optional)]
    marks: Vec<DayMark>,
) -> impl IntoView
where
    F: Fn(&CalendarPerson, NaiveDate) -> Option<CalendarCell> + Send + Sync + 'static,
{
    let id = field_id(id);
    let period_id = format!("{id}-period");
    let cell = Arc::new(cell);
    let marks = Arc::new(marks);
    let days = Memo::new(move |_| period_days(period, anchor.get()));
    let label = Memo::new(move |_| {
        let anchor = anchor.get();
        if !dense {
            return period_label(period, anchor);
        }
        let days = period_days(period, anchor);
        let title = match (period, days.first()) {
            (CalendarPeriod::Month, Some(&first)) => month_title(first),
            _ => period_label(period, anchor),
        };
        format!("{title} · {} días", days.len())
    });
    let (prev_label, next_label) = match period {
        CalendarPeriod::Week => ("Semana anterior", "Semana siguiente"),
        CalendarPeriod::Month => ("Mes anterior", "Mes siguiente"),
    };
    let grid = {
        let period_id = period_id.clone();
        let caption = caption.clone();
        move || {
            let days = days.get();
            let people = people.get();
            let header = if dense {
                dense_header(&days, today, &people_label, people.len(), &marks).into_any()
            } else {
                plain_header(&days, today, &people_label, people.len(), &marks).into_any()
            };
            let rows = if people.is_empty() {
                let content = match empty.as_ref() {
                    Some(empty) => empty.run(),
                    None => "No hay personas para mostrar".into_any(),
                };
                Either::Left(view! {
                    <tr>
                        <td
                            colspan=(days.len() + 1).to_string()
                            class="border-t border-line px-4 py-8 text-center text-sm text-ink-muted"
                        >
                            {content}
                        </td>
                    </tr>
                })
            } else {
                Either::Right(
                    people
                        .iter()
                        .map(|person| {
                            person_row(person, &days, today, cell.as_ref(), dense, &marks)
                        })
                        .collect_view(),
                )
            };
            let (class, style) = if dense {
                (
                    "table-fixed border-separate border-spacing-0 text-sm",
                    Some(format!("width: {}px", PEOPLE_PX + DAY_PX * days.len())),
                )
            } else {
                ("w-full border-separate border-spacing-0 text-sm", None)
            };
            let columns = dense.then(|| {
                let days = days
                    .iter()
                    .map(|_| view! { <col style=format!("width: {DAY_PX}px")/> })
                    .collect_view();
                view! {
                    <colgroup>
                        <col style=format!("width: {PEOPLE_PX}px")/>
                        {days}
                    </colgroup>
                }
            });
            view! {
                <table aria-describedby=period_id.clone() class=class style=style>
                    <caption class="sr-only">{caption.clone()}</caption>
                    {columns}
                    <thead>{header}</thead>
                    <tbody>{rows}</tbody>
                </table>
            }
        }
    };
    let legend = (!legend.is_empty()).then(|| {
        let items = legend
            .into_iter()
            .map(|item| {
                view! {
                    <li class="flex items-center gap-2 text-sm text-ink-muted">
                        <span
                            aria-hidden="true"
                            data-tone=item.tone.slug()
                            class=format!("inline-block size-3 rounded-sm {}", tone_classes(item.tone))
                        ></span>
                        {item.label}
                    </li>
                }
            })
            .collect_view();
        view! {
            <ul aria-label="Leyenda" class="flex flex-wrap gap-4 border-t border-line px-4 py-3">
                {items}
            </ul>
        }
    });
    let previous = move |_| anchor.update(|day| *day = shift_period(period, *day, false));
    let following = move |_| anchor.update(|day| *day = shift_period(period, *day, true));
    let navigation = if dense {
        view! {
            <div class="flex flex-wrap items-center gap-2 p-3">
                <IconButton
                    icon=IconName::ChevronLeft
                    label=prev_label
                    variant=ButtonVariant::Text
                    on:click=previous
                />
                <p
                    id=period_id.clone()
                    aria-live="polite"
                    class="inline-flex items-center gap-2 px-2 text-base font-semibold text-ink"
                >
                    <Icon name=IconName::Calendar size=16 class="text-brand-600"/>
                    <span>{move || label.get()}</span>
                </p>
                <IconButton
                    icon=IconName::ChevronRight
                    label=next_label
                    variant=ButtonVariant::Text
                    on:click=following
                />
                <Button variant=ButtonVariant::Outline on:click=move |_| anchor.set(today)>
                    "Hoy"
                </Button>
                <span aria-hidden="true" class="flex-1"></span>
                {toolbar.map(|toolbar| toolbar.run())}
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="flex flex-wrap items-center gap-2 border-b border-line px-4 py-3">
                <IconButton icon=IconName::ChevronLeft label=prev_label size=ButtonSize::Sm on:click=previous/>
                <IconButton icon=IconName::ChevronRight label=next_label size=ButtonSize::Sm on:click=following/>
                <Button variant=ButtonVariant::Outline size=ButtonSize::Sm on:click=move |_| anchor.set(today)>
                    "Hoy"
                </Button>
                <h2 id=period_id.clone() aria-live="polite" class="ml-2 text-base font-semibold text-ink">
                    {move || label.get()}
                </h2>
                {toolbar.map(|toolbar| toolbar.run())}
            </div>
        }
        .into_any()
    };
    let (card, region) = if dense {
        (
            "overflow-hidden rounded-card border border-line bg-surface shadow-card",
            "max-h-[515px] overflow-auto border-t border-line focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600",
        )
    } else {
        (
            "overflow-hidden rounded-card border border-line bg-surface",
            "overflow-x-auto focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600",
        )
    };
    view! {
        <div class=card>
            {navigation}
            <div role="region" aria-label=caption.clone() tabindex="0" class=region>
                {grid}
            </div>
            {legend}
        </div>
    }
}

/// Width of the people column and of a day column in the dense layout.
const PEOPLE_PX: usize = 216;
const DAY_PX: usize = 32;

/// The dense header of a marked day: the header's color under the hatch
/// of [`MARK_CLASSES`].
const MARKED_HEADER: &str = "bg-surface-muted text-ink-muted bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_4px,transparent_4px_8px)]";
/// The dense header of a tinted day ([`TINT_CLASSES`]), hatched or not.
const TINTED_HEADER: &str = "bg-danger-subtle text-danger-fg";
const MARKED_TINTED_HEADER: &str = "bg-danger-subtle text-danger-fg bg-[repeating-linear-gradient(135deg,var(--color-warning-subtle)_0_4px,transparent_4px_8px)]";

/// The classes a tinted day adds under its day number (the dot).
fn dot(tint: bool) -> String {
    if tint {
        format!(" {TINT_DOT_CLASSES}")
    } else {
        String::new()
    }
}

/// [`spoken_day`] and, for a marked day, its mark ("…, Cierre anual").
fn spoken_marked(day: NaiveDate, today: NaiveDate, mark: Option<String>) -> String {
    match mark {
        Some(mark) => format!("{}, {mark}", spoken_day(day, today)),
        None => spoken_day(day, today),
    }
}

/// "lunes 30 de noviembre", or "Hoy, …" for today.
fn spoken_day(day: NaiveDate, today: NaiveDate) -> String {
    if day == today {
        format!("Hoy, {}", long_date(day))
    } else {
        long_date(day)
    }
}

/// One header row: the people column and a column per day (weekday and
/// day number).
fn plain_header(
    days: &[NaiveDate],
    today: NaiveDate,
    people_label: &str,
    count: usize,
    marks: &[DayMark],
) -> impl IntoView {
    let cells = days
        .iter()
        .map(|&day| {
            let is_today = day == today;
            let DayMarks {
                label: mark,
                hatch: marked,
                tint,
            } = day_marks(marks, day);
            let title = mark.clone();
            let colors = if is_today {
                "bg-brand-50 text-brand-600"
            } else {
                "text-ink-muted"
            };
            let hatch = match (marked, tint, is_today) {
                (_, _, true) | (false, false, _) => String::new(),
                (true, false, _) => format!(" {MARK_CLASSES}"),
                (false, true, _) => format!(" {TINT_CLASSES}"),
                (true, true, _) => format!(" {TINT_CLASSES} {MARK_CLASSES}"),
            };
            let spoken = spoken_marked(day, today, mark);
            view! {
                <th
                    scope="col"
                    data-day=day.format("%Y-%m-%d").to_string()
                    data-today=is_today.then_some("")
                    data-marked=marked.then_some("")
                    data-tinted=tint.then_some("")
                    title=title
                    aria-current=is_today.then_some("date")
                    class=format!("min-w-24 px-2 py-2 text-center text-xs font-semibold {colors}{hatch}")
                >
                    <span aria-hidden="true" class="block">{WEEKDAYS_SHORT[weekday_index(day)]}</span>
                    <span aria-hidden="true" class=format!("block text-sm{}", dot(tint))>{day.day()}</span>
                    <span class="sr-only">{spoken}</span>
                </th>
            }
        })
        .collect_view();
    view! {
        <tr class="bg-surface-muted">
            <th
                scope="col"
                class="sticky left-0 z-10 min-w-56 border-r border-line bg-surface-muted px-4 py-3 text-left text-xs font-semibold text-ink-muted"
            >
                {format!("{people_label} ({count})")}
            </th>
            {cells}
        </tr>
    }
}

/// Two sticky header rows: the people column (with the count) and the
/// month over a 32 px column per day (weekday letter and day number).
fn dense_header(
    days: &[NaiveDate],
    today: NaiveDate,
    people_label: &str,
    count: usize,
    marks: &[DayMark],
) -> impl IntoView {
    let month = days
        .first()
        .map(|&day| month_title(day))
        .unwrap_or_default();
    let cells = days
        .iter()
        .map(|&day| {
            let is_today = day == today;
            let weekend = is_weekend(day);
            let DayMarks {
                label: mark,
                hatch: marked,
                tint,
            } = day_marks(marks, day);
            let title = mark.clone();
            let spoken = spoken_marked(day, today, mark);
            let (colors, number) = if is_today {
                (
                    "bg-brand-50 text-brand-700 shadow-[inset_0_-2px_0_var(--color-brand-600)]",
                    "text-brand-700",
                )
            } else if marked && tint {
                (MARKED_TINTED_HEADER, "text-danger-fg")
            } else if marked {
                (MARKED_HEADER, "text-ink")
            } else if tint {
                (TINTED_HEADER, "text-danger-fg")
            } else if weekend {
                ("bg-surface-muted text-ink-muted", "text-ink-muted")
            } else {
                ("bg-surface-muted text-ink-muted", "text-ink")
            };
            view! {
                <th
                    scope="col"
                    data-day=day.format("%Y-%m-%d").to_string()
                    data-today=is_today.then_some("")
                    data-weekend=weekend.then_some("")
                    data-marked=marked.then_some("")
                    data-tinted=tint.then_some("")
                    title=title
                    aria-current=is_today.then_some("date")
                    class=format!("sticky top-7 z-20 h-11 w-8 p-0 text-center text-xs font-semibold {colors}")
                >
                    <span aria-hidden="true" class="block">{WEEKDAYS_LETTER[weekday_index(day)]}</span>
                    <b aria-hidden="true" class=format!("block text-sm {number}{}", dot(tint))>{day.day()}</b>
                    <span class="sr-only">{spoken}</span>
                </th>
            }
        })
        .collect_view();
    view! {
        <tr>
            <th
                scope="col"
                rowspan="2"
                class="sticky top-0 left-0 z-30 w-54 border-r border-line bg-surface-muted pr-3 pl-4 text-left text-base font-semibold text-ink"
            >
                {format!("{people_label} ")}
                <small class="text-sm font-normal text-ink-muted">{format!("({count})")}</small>
            </th>
            <th
                scope="colgroup"
                colspan=days.len().to_string()
                class="sticky top-0 z-20 h-7 bg-surface-muted px-2 pt-1.5 text-left text-sm font-semibold text-ink"
            >
                {month}
            </th>
        </tr>
        <tr>{cells}</tr>
    }
}

/// What a day of a person shows: a chip of its own, or one day of a bar
/// (label and spoken text on its first day only).
fn cell_view(content: CalendarCell) -> AnyView {
    let Some(bar) = content.bar else {
        let title = content.label.clone();
        return view! {
            <span
                data-tone=content.tone.slug()
                title=title
                class=format!(
                    "block truncate rounded-control px-2 py-1 text-xs font-medium {}",
                    tone_classes(content.tone),
                )
            >
                {content.label}
            </span>
        }
        .into_any();
    };
    let spoken = content.description.filter(|_| bar.first);
    let hidden = spoken.is_some().then_some("true");
    let title = spoken.clone();
    let label = bar.first.then(|| {
        view! { <span aria-hidden=hidden class="relative z-1">{content.label}</span> }
    });
    view! {
        <span
            data-tone=content.tone.slug()
            data-bar=bar.slug()
            data-pending=content.pending.then_some("")
            title=title
            class=format!(
                "flex h-7.5 min-w-0 items-center border-y text-xs font-semibold whitespace-nowrap {} {}",
                bar_tone_classes(content.tone, content.pending),
                bar_end_classes(bar),
            )
        >
            {label}
            {spoken.map(|text| view! { <span class="sr-only">{text}</span> })}
        </span>
    }
    .into_any()
}

/// One person: sticky name cell and one cell per day.
fn person_row<F>(
    person: &CalendarPerson,
    days: &[NaiveDate],
    today: NaiveDate,
    cell: &F,
    dense: bool,
    marks: &[DayMark],
) -> impl IntoView
where
    F: Fn(&CalendarPerson, NaiveDate) -> Option<CalendarCell>,
{
    let subtitle = person
        .subtitle
        .clone()
        .filter(|text| !text.trim().is_empty())
        .map(|text| view! { <p class="truncate text-xs text-ink-muted">{text}</p> });
    let cells = days
        .iter()
        .map(|&day| {
            let is_today = day == today;
            let weekend = dense && is_weekend(day);
            let DayMarks {
                hatch: marked,
                tint: tinted,
                ..
            } = day_marks(marks, day);
            let content = cell(person, day);
            // A day that continues a bar drops the line between the cells.
            let joined = content
                .as_ref()
                .and_then(|content| content.bar)
                .is_some_and(|bar| !bar.first);
            let class = if dense {
                let tint = if is_today {
                    " bg-brand-50"
                } else {
                    body_tint(marked, tinted, weekend)
                };
                let join = if joined { " border-l-transparent" } else { "" };
                format!("h-12 w-8 border-t border-l border-line p-0 text-center align-middle{tint}{join}")
            } else {
                let tint = if is_today {
                    " bg-brand-50"
                } else {
                    body_tint(marked, tinted, false)
                };
                format!("h-14 max-w-32 border-t border-l border-line p-1 align-middle{tint}")
            };
            view! {
                <td
                    data-today=is_today.then_some("")
                    data-weekend=weekend.then_some("")
                    data-marked=marked.then_some("")
                    data-tinted=tinted.then_some("")
                    class=class
                >
                    {content.map(cell_view)}
                </td>
            }
        })
        .collect_view();
    let (header, gap) = if dense {
        (
            "sticky left-0 z-10 h-12 w-54 bg-surface border-r border-t border-line pr-3 pl-4 text-left font-normal",
            "flex min-w-0 items-center gap-2",
        )
    } else {
        (
            "sticky left-0 z-10 bg-surface border-r border-t border-line px-4 py-2 text-left font-normal",
            "flex items-center gap-3",
        )
    };
    view! {
        <tr class="bg-surface">
            <th scope="row" class=header>
                <div class=gap>
                    <Avatar
                        name=person.name.clone()
                        src=person.src.clone().unwrap_or_default()
                        size=AvatarSize::Sm
                        decorative=true
                    />
                    <div class="min-w-0">
                        <p class="truncate text-sm font-semibold text-ink">{person.name.clone()}</p>
                        {subtitle}
                    </div>
                </div>
            </th>
            {cells}
        </tr>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    fn tags_with<'a>(html: &'a str, marker: &str) -> Vec<&'a str> {
        html.match_indices('<')
            .map(|(at, _)| &html[at..=at + html[at..].find('>').unwrap()])
            .filter(|tag| tag.contains(marker))
            .collect()
    }

    fn attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
        let needle = format!(r#" {attr}=""#);
        let start = tag.find(&needle)? + needle.len();
        let len = tag[start..].find('"').unwrap();
        Some(&tag[start..start + len])
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn equipo() -> Vec<CalendarPerson> {
        vec![
            CalendarPerson::new("p1", "Ana Pérez").with_subtitle("Ventas"),
            CalendarPerson::new("p2", "Bruno Díaz"),
        ]
    }

    /// Week of Friday 4 Dec 2026 (30 Nov – 6 Dec): Ana is on vacation on
    /// Monday and Tuesday, Bruno works 09:00 - 18:00 on Friday.
    fn semana(period: CalendarPeriod) -> String {
        render(move || {
            view! {
                <CalendarGrid
                    people=equipo()
                    anchor=RwSignal::new(date(2026, 12, 4))
                    today=date(2026, 12, 4)
                    period=period
                    cell=|p: &CalendarPerson, day: NaiveDate| match (p.key.as_str(), day.day()) {
                        ("p1", 30 | 1) => Some(CalendarCell::new(StatusTone::Info, "Vacaciones")),
                        ("p2", 4) => Some(CalendarCell::new(StatusTone::Success, "09:00 - 18:00")),
                        _ => None,
                    }
                    legend=vec![
                        LegendItem::new(StatusTone::Info, "Vacaciones"),
                        LegendItem::new(StatusTone::Success, "Turno"),
                    ]
                    caption="Turnos del equipo"
                    id="turnos"
                />
            }
        })
    }

    #[test]
    fn week_and_month_periods() {
        let days = period_days(CalendarPeriod::Week, date(2026, 12, 4));
        assert_eq!(days.len(), 7);
        assert_eq!(days[0], date(2026, 11, 30));
        assert_eq!(days[6], date(2026, 12, 6));
        assert_eq!(
            period_days(CalendarPeriod::Week, date(2026, 11, 30))[0],
            date(2026, 11, 30)
        );
        assert_eq!(
            period_days(CalendarPeriod::Week, date(2026, 12, 6))[0],
            date(2026, 11, 30)
        );
        let month = period_days(CalendarPeriod::Month, date(2026, 12, 4));
        assert_eq!(month.len(), 31);
        assert_eq!(month[0], date(2026, 12, 1));
        assert_eq!(month[30], date(2026, 12, 31));
        assert_eq!(
            period_days(CalendarPeriod::Month, date(2028, 2, 10)).len(),
            29
        );

        assert_eq!(
            period_label(CalendarPeriod::Week, date(2026, 12, 4)),
            "30 nov – 6 dic 2026"
        );
        assert_eq!(
            period_label(CalendarPeriod::Week, date(2026, 12, 9)),
            "7 – 13 dic 2026"
        );
        assert_eq!(
            period_label(CalendarPeriod::Week, date(2026, 12, 31)),
            "28 dic 2026 – 3 ene 2027"
        );
        assert_eq!(
            period_label(CalendarPeriod::Month, date(2026, 12, 4)),
            "diciembre 2026"
        );

        assert_eq!(
            shift_period(CalendarPeriod::Week, date(2026, 12, 4), true),
            date(2026, 12, 11)
        );
        assert_eq!(
            shift_period(CalendarPeriod::Week, date(2026, 12, 4), false),
            date(2026, 11, 27)
        );
        assert_eq!(
            shift_period(CalendarPeriod::Month, date(2026, 1, 31), true),
            date(2026, 2, 1)
        );
        assert_eq!(
            shift_period(CalendarPeriod::Month, date(2026, 12, 15), true),
            date(2027, 1, 1)
        );
        assert_eq!(
            shift_period(CalendarPeriod::Month, date(2026, 1, 15), false),
            date(2025, 12, 1)
        );
    }

    #[test]
    fn day_headers_show_weekday_and_day_number() {
        let html = semana(CalendarPeriod::Week);

        assert!(
            html.contains(r#"<caption class="sr-only">Turnos del equipo</caption>"#),
            "{html}"
        );
        let days = tags_with(&html, "data-day=");
        assert_eq!(days.len(), 7, "{html}");
        assert!(days.iter().all(|d| d.starts_with("<th ")), "{html}");
        assert!(days.iter().all(|d| attr(d, "scope") == Some("col")));
        assert_eq!(attr(days[0], "data-day"), Some("2026-11-30"));
        assert_eq!(attr(days[6], "data-day"), Some("2026-12-06"));
        let monday = &html[html.find(days[0]).unwrap()..html.find(days[1]).unwrap()];
        assert!(
            monday.contains(">lun<") && monday.contains(">30<"),
            "{monday}"
        );
        assert!(
            monday.contains(r#"<span class="sr-only">lunes 30 de noviembre</span>"#),
            "{monday}"
        );
        let sunday = &html[html.find(days[6]).unwrap()..];
        assert!(
            sunday.contains(">dom<") && sunday.contains(">6<"),
            "{sunday}"
        );

        let corner = tags_with(&html, "<th ")[0];
        assert_eq!(attr(corner, "scope"), Some("col"));
        assert!(html.contains(">Colaboradores (2)<"), "{html}");

        let html = semana(CalendarPeriod::Month);
        assert_eq!(tags_with(&html, "data-day=").len(), 31, "{html}");
    }

    #[test]
    fn today_is_highlighted_in_header_and_cells() {
        let html = semana(CalendarPeriod::Week);

        let current = tags_with(&html, r#"aria-current="date""#);
        assert_eq!(current.len(), 1, "{html}");
        assert_eq!(attr(current[0], "data-day"), Some("2026-12-04"));
        assert_has_classes(
            attr(current[0], "class").unwrap(),
            "bg-brand-50 text-brand-600",
        );
        let friday = &html[html.find(current[0]).unwrap()..];
        assert!(
            friday.contains(r#"<span class="sr-only">Hoy, viernes 4 de diciembre</span>"#),
            "{friday}"
        );
        // One today cell per person, tinted.
        let cells = tags_with(&html, "data-today");
        assert_eq!(cells.len(), 1 + 2, "{html}");
        for cell in &cells[1..] {
            assert!(cell.starts_with("<td"), "{cell}");
            assert_has_classes(attr(cell, "class").unwrap(), "bg-brand-50");
        }
    }

    #[test]
    fn cells_show_their_text_in_their_tone() {
        let html = semana(CalendarPeriod::Week);

        let tones = tags_with(&html, "data-tone=");
        // Three cells plus two legend swatches.
        let cells: Vec<&str> = tones
            .iter()
            .copied()
            .filter(|t| t.starts_with("<span data-tone"))
            .collect();
        assert_eq!(cells.len(), 3, "{html}");
        assert_eq!(attr(cells[0], "data-tone"), Some("info"));
        assert_has_classes(
            attr(cells[0], "class").unwrap(),
            "bg-info-subtle text-info-fg truncate",
        );
        assert_eq!(attr(cells[0], "title"), Some("Vacaciones"));
        assert_eq!(attr(cells[2], "data-tone"), Some("success"));
        assert_has_classes(
            attr(cells[2], "class").unwrap(),
            "bg-success-subtle text-success-fg",
        );
        assert!(html.contains("09:00 - 18:00</span>"), "{html}");
        // 2 people × 7 days.
        assert_eq!(tags_with(&html, "<td").len(), 14, "{html}");
    }

    #[test]
    fn person_column_is_sticky_with_avatar_and_name() {
        let html = semana(CalendarPeriod::Week);

        let people = tags_with(&html, r#"scope="row""#);
        assert_eq!(people.len(), 2, "{html}");
        for th in &people {
            assert!(th.starts_with("<th "), "{th}");
            assert_has_classes(
                attr(th, "class").unwrap(),
                "sticky left-0 z-10 bg-surface border-r border-line",
            );
        }
        let corner = tags_with(&html, "<th ")[0];
        assert_has_classes(attr(corner, "class").unwrap(), "sticky left-0 z-10");
        // Both row headers are the same tag: cut at the second one.
        let first = html.find(r#"scope="row""#).unwrap();
        let second = first + 1 + html[first + 1..].find(r#"scope="row""#).unwrap();
        let ana = &html[first..second];
        assert!(ana.contains(">AP<") && ana.contains("Ana Pérez"), "{ana}");
        assert!(ana.contains(">Ventas<"), "{ana}");
        let region = tags_with(&html, "overflow-x-auto")[0];
        assert_eq!(attr(region, "role"), Some("region"));
        assert_eq!(attr(region, "tabindex"), Some("0"));
        assert_eq!(attr(region, "aria-label"), Some("Turnos del equipo"));
    }

    #[test]
    fn legend_lists_tones_and_meanings() {
        let html = semana(CalendarPeriod::Week);

        let legend = tags_with(&html, r#"aria-label="Leyenda""#);
        assert_eq!(legend.len(), 1, "{html}");
        assert!(legend[0].starts_with("<ul"), "{}", legend[0]);
        let legend = &html[html.find(legend[0]).unwrap()..];
        let legend = &legend[..legend.find("</ul>").unwrap()];
        assert_eq!(legend.matches("<li").count(), 2, "{legend}");
        let swatches = tags_with(legend, "data-tone=");
        assert_eq!(attr(swatches[0], "data-tone"), Some("info"));
        assert_eq!(attr(swatches[0], "aria-hidden"), Some("true"));
        assert_has_classes(attr(swatches[0], "class").unwrap(), "bg-info-subtle");
        assert!(
            legend.contains(">Vacaciones<") && legend.contains(">Turno<"),
            "{legend}"
        );
    }

    /// December 2026 in the dense layout: Ana is away 21–27 (pending, in
    /// one bar), Bruno on the 7th (one-day bar); a search in the toolbar.
    fn mes(people: Vec<CalendarPerson>) -> String {
        render(move || {
            view! {
                <CalendarGrid
                    people=people
                    anchor=RwSignal::new(date(2026, 12, 4))
                    today=date(2026, 12, 4)
                    period=CalendarPeriod::Month
                    dense=true
                    cell=|p: &CalendarPerson, day: NaiveDate| match (p.key.as_str(), day.day()) {
                        ("p1", 21..=27) => Some(
                            CalendarCell::new(StatusTone::Info, "Vacaciones")
                                .bar(day.day() == 21, day.day() == 27)
                                .pending()
                                .described("Vacaciones, en proceso, 21–27 dic 2026"),
                        ),
                        ("p2", 7) => Some(
                            CalendarCell::new(StatusTone::Warning, "PE")
                                .bar(true, true)
                                .described("Permiso especial, aprobada, 7 dic 2026"),
                        ),
                        _ => None,
                    }
                    toolbar=|| view! { <input data-test="buscar"/> }
                    empty=|| view! { <p data-test="vacio">"Nadie coincide"</p> }
                    caption="Ausencias"
                    people_label="Personas"
                    id="aus"
                />
            }
        })
    }

    #[test]
    fn dense_month_has_two_header_rows_and_fixed_32px_columns() {
        let html = mes(equipo());

        // 216 px people column plus 31 days of 32 px.
        let table = tags_with(&html, "<table")[0];
        assert_has_classes(attr(table, "class").unwrap(), "table-fixed");
        assert_eq!(attr(table, "style"), Some("width: 1208px;"));
        let cols = tags_with(&html, "<col ");
        assert_eq!(cols.len(), 32, "{html}");
        assert_eq!(attr(cols[0], "style"), Some("width: 216px;"));
        assert!(cols[1..]
            .iter()
            .all(|c| attr(c, "style") == Some("width: 32px;")));

        let rows: Vec<&str> = html.split("<tr").skip(1).collect();
        let corner = tags_with(rows[0], "<th ")[0];
        assert_eq!(attr(corner, "rowspan"), Some("2"));
        assert_has_classes(attr(corner, "class").unwrap(), "sticky left-0 top-0");
        assert!(rows[0].contains("Personas <small") && rows[0].contains(">(2)</small>"));
        let month = tags_with(rows[0], r#"scope="colgroup""#)[0];
        assert_eq!(attr(month, "colspan"), Some("31"));
        assert!(rows[0].contains(">Diciembre 2026</th>"), "{}", rows[0]);
        let days = tags_with(rows[1], "data-day=");
        assert_eq!(days.len(), 31);
        assert_has_classes(attr(days[0], "class").unwrap(), "sticky top-7 w-8");
        let tuesday = &rows[1][rows[1].find(days[0]).unwrap()..rows[1].find(days[1]).unwrap()];
        assert!(
            tuesday.contains(">M</span>") && tuesday.contains(">1</b>"),
            "{tuesday}"
        );
        assert!(
            tuesday.contains(">martes 1 de diciembre</span>"),
            "{tuesday}"
        );

        // Today and weekends, in the header and in every row.
        let today = tags_with(&html, r#"aria-current="date""#);
        assert_eq!(today.len(), 1);
        assert_eq!(attr(today[0], "data-day"), Some("2026-12-04"));
        assert_has_classes(
            attr(today[0], "class").unwrap(),
            "bg-brand-50 text-brand-700",
        );
        let weekend = tags_with(&html, "data-weekend");
        // 8 weekend days (5, 6, 12, 13, 19, 20, 26, 27) × (header + 2 rows).
        assert_eq!(weekend.len(), 24, "{html}");
        assert!(weekend
            .iter()
            .filter(|t| t.starts_with("<td"))
            .all(|t| has(t, "bg-canvas")));
        let cells = tags_with(&html, "<td");
        assert_eq!(cells.len(), 62);
        assert!(cells.iter().all(|c| has(c, "h-12 w-8 border-t border-l")));

        // Toolbar: previous, label, next, Hoy, then the caller's controls.
        let label = tags_with(&html, r#"id="aus-period""#)[0];
        assert!(label.starts_with("<p"), "{label}");
        assert!(
            html.contains(">Diciembre 2026 · 31 días</span></p>"),
            "{html}"
        );
        let at = |marker: &str| html.find(marker).unwrap_or_else(|| panic!("{marker}"));
        assert!(at("Mes anterior") < at("aus-period"));
        assert!(at("aus-period") < at("Mes siguiente"));
        assert!(at("Mes siguiente") < at(">Hoy<"));
        assert!(at(">Hoy<") < at(r#"data-test="buscar""#));
        let region = tags_with(&html, r#"role="region""#)[0];
        assert_has_classes(attr(region, "class").unwrap(), "overflow-auto");
    }

    fn has(tag: &str, classes: &str) -> bool {
        let class = attr(tag, "class").unwrap_or_default();
        classes
            .split_whitespace()
            .all(|c| class.split_whitespace().any(|have| have == c))
    }

    #[test]
    fn bars_span_days_with_rounded_ends_and_pending_stripes() {
        let html = mes(equipo());

        let bars = tags_with(&html, "data-bar=");
        assert_eq!(bars.len(), 8, "7 days of Ana, 1 of Bruno: {html}");
        let parts: Vec<&str> = bars.iter().map(|b| attr(b, "data-bar").unwrap()).collect();
        assert_eq!(
            parts,
            ["first", "middle", "middle", "middle", "middle", "middle", "last", "single"]
        );
        assert!(has(
            bars[0],
            "rounded-l-control border-l bg-info-subtle text-info-fg border-info border-dashed"
        ));
        assert!(has(bars[6], "rounded-r-control border-r border-dashed"));
        assert!(!has(bars[3], "border-l") && !has(bars[3], "border-r"));
        assert!(bars[..7]
            .iter()
            .all(|b| attr(b, "data-pending") == Some("")));
        assert!(has(
            bars[7],
            "rounded-control border-x bg-warning-subtle border-warning"
        ));
        assert!(!has(bars[7], "border-dashed") && attr(bars[7], "data-pending").is_none());

        // The label and the spoken text only on the first day.
        let first = &html[html.find(bars[0]).unwrap()..html.find(bars[1]).unwrap()];
        assert!(
            first.contains(r#"aria-hidden="true" class="relative z-1">Vacaciones</span>"#),
            "{first}"
        );
        assert!(first
            .contains(r#"<span class="sr-only">Vacaciones, en proceso, 21–27 dic 2026</span>"#));
        assert_eq!(
            attr(bars[0], "title"),
            Some("Vacaciones, en proceso, 21–27 dic 2026")
        );
        let middle = &html[html.find(bars[1]).unwrap()..html.find(bars[2]).unwrap()];
        assert!(
            !middle.contains("Vacaciones") && attr(bars[1], "title").is_none(),
            "{middle}"
        );
        assert!(html.contains(">PE</span>"), "{html}");

        // A day that continues a bar drops the line between the two cells.
        let td = |bar: &str| {
            let at = html.find(bar).unwrap();
            let open = html[..at].rfind("<td").unwrap();
            &html[open..open + html[open..].find('>').unwrap() + 1]
        };
        assert!(!has(td(bars[0]), "border-l-transparent"));
        assert!(has(td(bars[1]), "border-l-transparent"));
        assert!(has(td(bars[6]), "border-l-transparent"));
    }

    #[test]
    fn dense_grid_shows_the_callers_empty_view() {
        let html = mes(Vec::new());
        let empty = tags_with(&html, "colspan=\"32\"");
        assert_eq!(empty.len(), 1, "{html}");
        assert!(
            html.contains(r#"<p data-test="vacio">Nadie coincide</p>"#),
            "{html}"
        );
        assert!(!html.contains("No hay personas para mostrar"));
        assert!(html.contains(">(0)</small>"));
        // Without one, the default text.
        let html = semana(CalendarPeriod::Week);
        assert!(!html.contains("data-bar"), "chips keep their style");
    }

    #[test]
    fn navigation_moves_by_period_and_shows_its_label() {
        let html = semana(CalendarPeriod::Week);

        let label = tags_with(&html, "<h2")[0];
        assert_eq!(attr(label, "aria-live"), Some("polite"));
        assert!(
            html.contains(&format!("{label}30 nov – 6 dic 2026</h2>")),
            "{html}"
        );
        let prev = tags_with(&html, r#"aria-label="Semana anterior""#);
        let next = tags_with(&html, r#"aria-label="Semana siguiente""#);
        assert_eq!((prev.len(), next.len()), (1, 1), "{html}");
        assert!(prev[0].starts_with("<button") && next[0].starts_with("<button"));
        assert!(html.contains(">Hoy</button>"), "{html}");
        assert!(html.find(prev[0]).unwrap() < html.find(next[0]).unwrap());

        let html = semana(CalendarPeriod::Month);
        assert!(html.contains("diciembre 2026</h2>"), "{html}");
        assert_eq!(tags_with(&html, r#"aria-label="Mes anterior""#).len(), 1);
        assert_eq!(tags_with(&html, r#"aria-label="Mes siguiente""#).len(), 1);
    }
}

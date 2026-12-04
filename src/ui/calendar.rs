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
use super::card::StatusTone;
use super::form::field_id;
use super::icon::IconName;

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
    /// Visible text ("Vacaciones", "09:00 - 18:00", "Descanso").
    pub label: String,
}

impl CalendarCell {
    /// A colored cell with its text.
    pub fn new(tone: StatusTone, label: impl Into<String>) -> Self {
        Self {
            tone,
            label: label.into(),
        }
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
const WEEKDAYS_SHORT: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];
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
fn long_date(day: NaiveDate) -> String {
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
) -> impl IntoView
where
    F: Fn(&CalendarPerson, NaiveDate) -> Option<CalendarCell> + Send + Sync + 'static,
{
    let id = field_id(id);
    let period_id = format!("{id}-period");
    let cell = Arc::new(cell);
    let days = Memo::new(move |_| period_days(period, anchor.get()));
    let label = Memo::new(move |_| period_label(period, anchor.get()));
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
            let header = days
            .iter()
            .map(|&day| {
                let is_today = day == today;
                let spoken = if is_today {
                    format!("Hoy, {}", long_date(day))
                } else {
                    long_date(day)
                };
                let colors = if is_today {
                    "bg-brand-50 text-brand-600"
                } else {
                    "text-ink-muted"
                };
                view! {
                    <th
                        scope="col"
                        data-day=day.format("%Y-%m-%d").to_string()
                        data-today=is_today.then_some("")
                        aria-current=is_today.then_some("date")
                        class=format!("min-w-24 px-2 py-2 text-center text-xs font-semibold {colors}")
                    >
                        <span aria-hidden="true" class="block">{WEEKDAYS_SHORT[weekday_index(day)]}</span>
                        <span aria-hidden="true" class="block text-sm">{day.day()}</span>
                        <span class="sr-only">{spoken}</span>
                    </th>
                }
            })
            .collect_view();
            let corner = format!("{} ({})", people_label, people.len());
            let rows = if people.is_empty() {
                Either::Left(view! {
                    <tr>
                        <td
                            colspan=(days.len() + 1).to_string()
                            class="border-t border-line px-4 py-8 text-center text-sm text-ink-muted"
                        >
                            "No hay personas para mostrar"
                        </td>
                    </tr>
                })
            } else {
                Either::Right(
                    people
                        .iter()
                        .map(|person| person_row(person, &days, today, cell.as_ref()))
                        .collect_view(),
                )
            };
            view! {
                <table aria-describedby=period_id.clone() class="w-full border-separate border-spacing-0 text-sm">
                    <caption class="sr-only">{caption.clone()}</caption>
                    <thead>
                        <tr class="bg-surface-muted">
                            <th
                                scope="col"
                                class="sticky left-0 z-10 min-w-56 border-r border-line bg-surface-muted px-4 py-3 text-left text-xs font-semibold text-ink-muted"
                            >
                                {corner}
                            </th>
                            {header}
                        </tr>
                    </thead>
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
    view! {
        <div class="overflow-hidden rounded-card border border-line bg-surface">
            <div class="flex flex-wrap items-center gap-2 border-b border-line px-4 py-3">
                <IconButton
                    icon=IconName::ChevronLeft
                    label=prev_label
                    size=ButtonSize::Sm
                    on:click=move |_| anchor.update(|day| *day = shift_period(period, *day, false))
                />
                <IconButton
                    icon=IconName::ChevronRight
                    label=next_label
                    size=ButtonSize::Sm
                    on:click=move |_| anchor.update(|day| *day = shift_period(period, *day, true))
                />
                <Button variant=ButtonVariant::Outline size=ButtonSize::Sm on:click=move |_| anchor.set(today)>
                    "Hoy"
                </Button>
                <h2 id=period_id.clone() aria-live="polite" class="ml-2 text-base font-semibold text-ink">
                    {move || label.get()}
                </h2>
            </div>
            <div
                role="region"
                aria-label=caption.clone()
                tabindex="0"
                class="overflow-x-auto focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
            >
                {grid}
            </div>
            {legend}
        </div>
    }
}

/// One person: sticky name cell and one cell per day.
fn person_row<F>(
    person: &CalendarPerson,
    days: &[NaiveDate],
    today: NaiveDate,
    cell: &F,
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
            let content = cell(person, day).map(|content| {
                let title = content.label.clone();
                view! {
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
            });
            let tint = if is_today { " bg-brand-50" } else { "" };
            view! {
                <td
                    data-today=is_today.then_some("")
                    class=format!("h-14 max-w-32 border-t border-l border-line p-1 align-middle{tint}")
                >
                    {content}
                </td>
            }
        })
        .collect_view();
    view! {
        <tr class="bg-surface">
            <th
                scope="row"
                class="sticky left-0 z-10 bg-surface border-r border-t border-line px-4 py-2 text-left font-normal"
            >
                <div class="flex items-center gap-3">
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

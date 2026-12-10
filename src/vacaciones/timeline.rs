//! The month timeline of the absences calendar, after the artboard
//! `design/calendario-ausencias/02-linea-de-tiempo.html` (S6 of
//! `odd/tasks/licencias-referencia.md`): a people × days grid with ARIA
//! table semantics, one continuous bar per absence and row, week
//! separators, weekends shaded and holidays tinted apart (S8), blocked
//! dates hatched (their names in their columns), a line on today and, with an área cap, the
//! "Ausentes por día" row.
//!
//! This module holds the pure pieces (what each column, bar and row says)
//! and [`super::timeline_view`] draws them. Everything comes from the
//! server's [`super::absences::AbsenceCalendar`]; nothing here decides
//! what a viewer may see.

use chrono::{Datelike, NaiveDate};

use super::absences::{clip, status_label, Absence, DailyQuota};
use super::calendar::AUSENTE;
use super::format::{day_short_month, days, long_span, month_long, short_span};
use crate::leaves::blocked::BlockedRange;
use crate::leaves::holidays::Holiday;
use crate::ui::calendar::{long_date, WEEKDAYS_SHORT};

/// Narrowest day column, in rem: the grid template of
/// [`super::timeline_view`] and the bar labels both use it.
pub const DAY_MIN_REM: f32 = 1.75;

// A bar's label is sized by estimate, without measuring text (the server
// renders it): `CHAR_PX` per character of its text-xs semibold type plus
// the icon and the padding must fit the bar, `span` narrowest columns
// (`DAY_MIN_REM`, the grid's minimum) minus its margins.
/// Pixels per rem (the root font size).
const REM_PX: f32 = 16.0;
/// The bar's cell margins (`mx-0.5` on each side).
const MARGIN_PX: f32 = 4.0;
/// The bar's padding (`px-1.5` on each side) and borders.
const PADDING_PX: f32 = 14.0;
/// The icon (12 px) and the gap after it.
const ICON_PX: f32 = 16.0;
/// Estimated width of one character of the label.
const CHAR_PX: f32 = 6.6;

/// One day column of the month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayColumn {
    pub day: NaiveDate,
    pub weekend: bool,
    pub today: bool,
    /// Names of its holidays.
    pub holidays: Vec<String>,
    /// The blocked ranges covering it: tooltip text and level.
    pub blocked: Vec<(String, &'static str)>,
    /// Names of those ranges, for the column.
    pub blocked_names: Vec<String>,
}

impl DayColumn {
    /// A holiday (it wins over a weekend: S8).
    pub fn holiday(&self) -> bool {
        !self.holidays.is_empty()
    }

    /// The header's tooltip: its blocked ranges, then its holidays
    /// ("Cierre (del 12/3 al 12/3), Puente").
    pub fn title(&self) -> Option<String> {
        let marks: Vec<&str> = self
            .blocked
            .iter()
            .map(|(text, _)| text.as_str())
            .chain(self.holidays.iter().map(String::as_str))
            .collect();
        (!marks.is_empty()).then(|| marks.join(", "))
    }

    /// The header read aloud: "Hoy, lunes 14 de diciembre, Feriado:
    /// Navidad, Fecha bloqueada: Cierre (del 20/12 al 5/1), impide pedir".
    pub fn spoken(&self) -> String {
        let mut text = long_date(self.day);
        if self.today {
            text = format!("Hoy, {text}");
        }
        for holiday in &self.holidays {
            text.push_str(&format!(", Feriado: {holiday}"));
        }
        for (range, level) in &self.blocked {
            text.push_str(&format!(", Fecha bloqueada: {range}, {level}"));
        }
        text
    }

    /// What its column says (vertically): holidays, then blocked ranges.
    pub fn label(&self) -> Option<String> {
        let names: Vec<&str> = self
            .holidays
            .iter()
            .chain(self.blocked_names.iter())
            .map(String::as_str)
            .collect();
        (!names.is_empty()).then(|| names.join(" · "))
    }
}

/// The columns of the month that starts on `first` and ends on `last`.
pub fn columns(
    first: NaiveDate,
    last: NaiveDate,
    today: NaiveDate,
    holidays: &[Holiday],
    blocked: &[BlockedRange],
) -> Vec<DayColumn> {
    first
        .iter_days()
        .take_while(|day| *day <= last)
        .map(|day| {
            let ranges = super::calendar_blocked::on(blocked, day);
            DayColumn {
                day,
                weekend: day.weekday().num_days_from_monday() >= 5,
                today: day == today,
                holidays: super::calendar_holidays::on(holidays, day),
                blocked: ranges
                    .iter()
                    .map(|range| {
                        (
                            super::calendar_blocked::range_text(range),
                            super::calendar_blocked::level(range),
                        )
                    })
                    .collect(),
                blocked_names: ranges.iter().map(|range| range.name.clone()).collect(),
            }
        })
        .collect()
}

/// Consecutive day columns that share a label: indexes into the month's
/// columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnRun {
    pub first: usize,
    /// Inclusive: the run's last column.
    pub last: usize,
    pub label: String,
}

impl ColumnRun {
    fn new(at: usize, label: String) -> Self {
        Self {
            first: at,
            last: at,
            label,
        }
    }
}

/// Runs of consecutive columns with the same label, so a range's name is
/// written once across its days.
pub fn label_runs(columns: &[DayColumn]) -> Vec<ColumnRun> {
    let mut runs: Vec<ColumnRun> = Vec::new();
    for (at, column) in columns.iter().enumerate() {
        let Some(label) = column.label() else {
            continue;
        };
        match runs.last_mut() {
            Some(run) if run.last + 1 == at && run.label == label => run.last = at,
            _ => runs.push(ColumnRun::new(at, label)),
        }
    }
    runs
}

/// Floor of the height under the header, in rem: with one or two people
/// a holiday's name still reads (S8 of `odd/tasks/licencias-referencia.md`).
const BODY_MIN_REM: f32 = 12.0;
/// Ceiling of that height: a longer name ends in an ellipsis (it is in
/// the header's title and in the month's list of holidays).
const BODY_MAX_REM: f32 = 24.0;
/// Room at both ends of a column's vertical name, in pixels.
const LABEL_ROOM_PX: f32 = 24.0;

/// The minimum height of the people's area, in rem: enough for the
/// longest name written in a column (`CHAR_PX` per character, as the bar
/// labels are estimated), rounded up to a quarter, between
/// [`BODY_MIN_REM`] and [`BODY_MAX_REM`].
pub fn body_min_rem(columns: &[DayColumn]) -> f32 {
    let longest = label_runs(columns)
        .iter()
        .map(|run| run.label.chars().count())
        .max()
        .unwrap_or_default();
    let wanted = (longest as f32 * CHAR_PX + LABEL_ROOM_PX) / REM_PX;
    ((wanted * 4.0).ceil() / 4.0).clamp(BODY_MIN_REM, BODY_MAX_REM)
}

/// The month's holidays in words, for the card's footer: "Feriados de
/// diciembre: lun 7 Puente turístico · vie 25 Navidad". Nothing without
/// holidays.
pub fn holiday_list(columns: &[DayColumn]) -> Option<String> {
    let first = columns.first()?;
    let items: Vec<String> = columns
        .iter()
        .filter(|column| column.holiday())
        .map(|column| {
            let weekday = WEEKDAYS_SHORT[column.day.weekday().num_days_from_monday() as usize];
            format!(
                "{weekday} {} {}",
                column.day.day(),
                column.holidays.join(", ")
            )
        })
        .collect();
    (!items.is_empty()).then(|| {
        format!(
            "Feriados de {}: {}",
            month_long(first.day),
            items.join(" · ")
        )
    })
}

/// Week segments of the month, the first one named by its Monday even in
/// the previous month ("Semana del 30 nov"), the others by their day
/// ("Semana del 7").
pub fn weeks(columns: &[DayColumn]) -> Vec<ColumnRun> {
    let mut weeks: Vec<ColumnRun> = Vec::new();
    for (at, column) in columns.iter().enumerate() {
        let monday = column.day.weekday().num_days_from_monday() == 0;
        if at == 0 || monday {
            let start = column.day
                - chrono::Days::new(u64::from(column.day.weekday().num_days_from_monday()));
            let label = if start.month() == column.day.month() {
                format!("Semana del {}", start.day())
            } else {
                format!("Semana del {}", day_short_month(start))
            };
            weeks.push(ColumnRun::new(at, label));
        } else if let Some(week) = weeks.last_mut() {
            week.last = at;
        }
    }
    weeks
}

/// The visible text of a bar `span` days wide (on screen): the full text
/// when it fits the narrowest columns, else the type, else nothing (the
/// icon alone; the type stays in the row's summary).
pub fn bar_label(span: i64, full: &str, short: &str) -> Option<String> {
    let width = span as f32 * DAY_MIN_REM * REM_PX - MARGIN_PX;
    let fits = |text: &str| text.chars().count() as f32 * CHAR_PX + (ICON_PX + PADDING_PX) <= width;
    [full, short]
        .into_iter()
        .find(|text| fits(text))
        .map(str::to_owned)
}

/// What the viewer may call an absence: its type, or "Ausente".
pub fn kind_name(absence: &Absence) -> &str {
    absence.kind.as_ref().map_or(AUSENTE, |kind| &kind.name)
}

/// One bar of a row: the absence's days inside the month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    /// First and last day on screen.
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub pending: bool,
    /// Visible text, if it fits.
    pub label: Option<String>,
    /// Accessible name and tooltip: "Ana Ríos, ausente del 14 al 18 de
    /// diciembre, aprobada".
    pub spoken: String,
    /// The request to open, when the viewer may.
    pub request: Option<String>,
}

/// The bar of `absence` of `person` in `first`–`last`, if it shows.
pub fn bar(person: &str, absence: &Absence, first: NaiveDate, last: NaiveDate) -> Option<Bar> {
    let (from, to) = clip(absence, first, last)?;
    let name = kind_name(absence);
    let status = status_label(absence.pending);
    let total = (absence.end - absence.start).num_days() + 1;
    let full = format!("{name} · {status} · {}", days(total));
    let what = if absence.kind.is_some() {
        name.to_owned()
    } else {
        AUSENTE.to_lowercase()
    };
    Some(Bar {
        from,
        to,
        pending: absence.pending,
        label: bar_label((to - from).num_days() + 1, &full, name),
        spoken: format!(
            "{person}, {what} {}, {}",
            long_span(absence.start, absence.end),
            status.to_lowercase()
        ),
        request: absence.request.map(|id| id.to_string()),
    })
}

/// The row's summary in words: "Vacaciones · 14 al 18 dic · Ausente · 28
/// dic", or "Sin ausencias en diciembre".
pub fn row_summary(absences: &[Absence], first: NaiveDate, last: NaiveDate) -> String {
    let parts: Vec<String> = absences
        .iter()
        .filter(|absence| clip(absence, first, last).is_some())
        .map(|absence| {
            format!(
                "{} · {}",
                kind_name(absence),
                short_span(absence.start, absence.end)
            )
        })
        .collect();
    if parts.is_empty() {
        format!("Sin ausencias en {}", month_long(first))
    } else {
        parts.join(" · ")
    }
}

/// The days of the month above the cap, with how many are away.
pub fn over_days(first: NaiveDate, quota: &DailyQuota) -> Vec<(NaiveDate, u32)> {
    first
        .iter_days()
        .zip(quota.daily.iter().copied())
        .filter(|(_, away)| *away > quota.max)
        .collect()
}

/// The summary's warning: "28 y 29 dic: 3 ausentes, máximo 2"; more than
/// three days: "5 días con más de 2 ausentes". Nothing without one.
pub fn over_text(over: &[(NaiveDate, u32)], max: u32) -> Option<String> {
    let (&(last, _), rest) = over.split_last()?;
    let peak = over.iter().map(|(_, away)| *away).max().unwrap_or_default();
    if over.len() > 3 {
        return Some(format!("{} días con más de {max} ausentes", over.len()));
    }
    let days = match rest {
        [] => day_short_month(last),
        _ => {
            let head: Vec<String> = rest.iter().map(|(day, _)| day.day().to_string()).collect();
            format!("{} y {}", head.join(", "), day_short_month(last))
        }
    };
    Some(format!("{days}: {peak} ausentes, máximo {max}"))
}

/// "Ana Ríos", "Ana Ríos y Bruno Paz", "Ana Ríos, Bruno Paz y 3 más".
pub fn names_text(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} y {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} y {} más", rest.len()),
    }
}

/// Lower case without Spanish accents, for the name search.
pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

/// The way out of a card without rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// "Limpiar búsqueda".
    ClearSearch,
    /// "Mostrar a todas las personas" (the chip off).
    ShowAll,
    Nothing,
}

/// What the card says when no row shows, out of `total` people: nobody
/// to list; nobody matching `query` (`matches`: who does, ignoring the
/// chip); the one match without absences in `month`; or nobody with
/// absences. `of_place`: " de Ventas", " de tu equipo" or nothing.
pub fn empty_text(
    total: usize,
    query: &str,
    matches: &[String],
    of_place: &str,
    month: &str,
) -> (String, Way) {
    if total == 0 {
        return ("No hay personas para mostrar.".to_owned(), Way::Nothing);
    }
    match (query.is_empty(), matches) {
        (false, []) => (
            format!("Nadie{of_place} coincide con “{query}”."),
            Way::ClearSearch,
        ),
        (false, [one]) => (
            format!("{one} no tiene ausencias en {month}."),
            Way::ShowAll,
        ),
        (false, _) => (
            format!("Nadie que coincida con “{query}” tiene ausencias en {month}."),
            Way::ShowAll,
        ),
        (true, _) => (format!("Nadie tiene ausencias en {month}."), Way::ShowAll),
    }
}

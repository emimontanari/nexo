//! What the "Feriados" card (S8 of `odd/tasks/politicas-empresa.md`)
//! exchanges with its server fns, the checks of its values (shared by the
//! form and the server, which has the last word) and its messages.

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::limits::full_day;
use super::types::OPTION_INVALID;
use crate::leaves::holidays::HolidayKind;

/// The longest name of a holiday.
pub const HOLIDAY_NAME_MAX: usize = 80;
pub const HOLIDAY_NAME_REQUIRED: &str = "Poné un nombre.";
pub const HOLIDAY_NAME_TOO_LONG: &str = "El nombre puede tener hasta 80 caracteres.";
pub const HOLIDAY_DAY_REQUIRED: &str = "Elegí la fecha.";
/// A day the company already has a holiday on.
pub const HOLIDAY_DAY_TAKEN: &str = "Ya hay un feriado cargado ese día.";
/// A holiday that is not (or no longer) one of the company's.
pub const HOLIDAY_UNKNOWN: &str = "Ese feriado ya no existe. Volvé a cargar la página.";
/// The prefix of a holiday's log field ("holiday:2026-05-25").
pub const HOLIDAY_FIELD: &str = "holiday:";

/// A new holiday dated outside the year on screen.
pub fn day_outside(year: i32) -> String {
    format!("Elegí una fecha de {year}.")
}

/// A holiday dated outside the years the card shows (`current_year`, the
/// year in force in the company's zone, the one before and the next).
pub fn day_outside_window(current_year: i32) -> String {
    format!(
        "Elegí una fecha entre {} y {}.",
        current_year - 1,
        current_year + 1
    )
}

/// A year the national catalog has no list for.
pub fn no_catalog(year: i32) -> String {
    format!("Todavía no hay lista nacional para {year}: cargalos a mano.")
}

/// What "Cargar los nacionales que falten" says it did.
pub fn loaded_text(year: i32, added: u32) -> String {
    match added {
        0 => format!("Ya estaban todos los feriados nacionales de {year}."),
        1 => "Cargamos 1 feriado nacional que faltaba.".to_owned(),
        n => format!("Cargamos {n} feriados nacionales que faltaban."),
    }
}

/// One holiday of the company.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolidayRow {
    pub id: Uuid,
    pub day: NaiveDate,
    pub name: String,
    /// `holiday` or `non_working`.
    pub kind: String,
}

/// The holidays the card can show: the year in force in the company's
/// zone and the rows of the year before, that one and the next.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolidayYears {
    pub current_year: i32,
    /// By date.
    pub rows: Vec<HolidayRow>,
}

/// A holiday as the form edits it (`id` empty: a new one, which must fall
/// in `year`, the year on screen).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolidayInput {
    pub id: String,
    pub year: i32,
    /// ISO date (`aaaa-mm-dd`).
    pub day: String,
    pub name: String,
    pub kind: String,
}

/// A checked holiday.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedHoliday {
    pub day: NaiveDate,
    pub name: String,
    pub kind: HolidayKind,
}

impl HolidayInput {
    /// The holiday, or the first problem: no name or a longer one than
    /// [`HOLIDAY_NAME_MAX`], no date, a new one outside `year`, a kind
    /// outside the two.
    pub fn parse(&self) -> Result<CheckedHoliday, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(HOLIDAY_NAME_REQUIRED.to_owned());
        }
        if name.chars().count() > HOLIDAY_NAME_MAX {
            return Err(HOLIDAY_NAME_TOO_LONG.to_owned());
        }
        let Ok(day) = NaiveDate::parse_from_str(self.day.trim(), "%Y-%m-%d") else {
            return Err(HOLIDAY_DAY_REQUIRED.to_owned());
        };
        if self.id.trim().is_empty() && day.year() != self.year {
            return Err(day_outside(self.year));
        }
        let kind = HolidayKind::parse(self.kind.trim()).ok_or(OPTION_INVALID)?;
        Ok(CheckedHoliday {
            day,
            name: name.to_owned(),
            kind,
        })
    }

    /// Whether `message` belongs under the date field.
    pub fn is_day_error(message: &str) -> bool {
        message == HOLIDAY_DAY_REQUIRED
            || message == HOLIDAY_DAY_TAKEN
            || message.starts_with("Elegí una fecha ")
    }
}

impl From<&HolidayRow> for HolidayInput {
    fn from(row: &HolidayRow) -> Self {
        HolidayInput {
            id: row.id.to_string(),
            year: row.day.year(),
            day: row.day.to_string(),
            name: row.name.clone(),
            kind: row.kind.clone(),
        }
    }
}

/// The log field of the holiday on `day`.
pub fn holiday_field(day: NaiveDate) -> String {
    format!("{HOLIDAY_FIELD}{day}")
}

/// "Feriado 25/5/2026": what the history calls `field`, when it is a
/// holiday's.
pub fn holiday_field_label(field: &str) -> Option<String> {
    let day = field.strip_prefix(HOLIDAY_FIELD)?;
    let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some(format!("Feriado {}", full_day(day)))
}

/// "Día de la Revolución de Mayo (Feriado)": a holiday as the history
/// says it.
pub fn holiday_text(name: &str, kind: &str) -> String {
    let kind = HolidayKind::parse(kind).map_or(kind, |k| k.label());
    format!("{name} ({kind})")
}

const WEEKDAYS: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];
const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// "lun 25 may": a holiday's date in the list.
pub fn list_day(day: NaiveDate) -> String {
    format!(
        "{} {} {}",
        WEEKDAYS[day.weekday().num_days_from_monday() as usize],
        day.day(),
        MONTHS[day.month0() as usize]
    )
}

/// The label of a stored kind.
pub fn kind_label(code: &str) -> &str {
    HolidayKind::parse(code).map_or(code, |k| k.label())
}

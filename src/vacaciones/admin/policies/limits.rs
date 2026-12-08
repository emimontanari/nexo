//! What the "Cupo por área" and "Fechas bloqueadas" cards (S6, S7 of
//! `odd/tasks/politicas-empresa.md`) exchange with their server fns, the
//! checks of their values (shared by the form and the server, which has
//! the last word) and their messages.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::types::OPTION_INVALID;
use crate::leaves::rules::{Choice, RuleLevel};

/// The highest cap an área can have.
pub const QUOTA_MAX: i32 = 1000;
/// A cap that is not a whole number from 1 to [`QUOTA_MAX`].
pub const QUOTA_INVALID: &str =
    "Poné un número entero de 1 a 1000, o dejalo vacío para no poner tope.";
/// An área that is not (or no longer) one of the company's.
pub const AREA_UNKNOWN: &str = "Una de las áreas ya no existe. Volvé a cargar la página.";
/// A batch of caps that names the same área more than once.
pub const AREA_REPEATED: &str = "Un área aparece más de una vez. Volvé a cargar la página.";
/// The longest name of a blocked period.
pub const NAME_MAX: usize = 60;
pub const NAME_REQUIRED: &str = "Poné un nombre.";
pub const NAME_TOO_LONG: &str = "El nombre puede tener hasta 60 caracteres.";
pub const DATES_REQUIRED: &str = "Elegí las dos fechas.";
pub const DATES_ORDER: &str = "La fecha \"hasta\" no puede ser anterior a la fecha \"desde\".";
/// A blocked period that is not (or no longer) one of the company's.
pub const BLOCKED_UNKNOWN: &str = "Esa fecha bloqueada ya no existe. Volvé a cargar la página.";

/// One área of the company and its cap (`None`: no cap).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaQuotaRow {
    pub id: Uuid,
    pub name: String,
    pub max: Option<i32>,
}

/// One área's cap as the form edits it: empty means no cap.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaQuotaInput {
    pub id: String,
    pub max: String,
}

/// The cap of `text`: `None` when empty, else a whole number from 1 to
/// [`QUOTA_MAX`].
pub fn parse_quota(text: &str) -> Result<Option<i32>, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<i32>()
        .ok()
        .filter(|n| (1..=QUOTA_MAX).contains(n))
        .map(Some)
        .ok_or(QUOTA_INVALID)
}

/// A cap as the history stores it: empty for none.
pub fn quota_code(max: Option<i32>) -> String {
    max.map(|n| n.to_string()).unwrap_or_default()
}

/// One blocked period of the company.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedDateRow {
    pub id: Uuid,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// `warn` or `block`.
    pub level: String,
}

/// A blocked period as the form edits it (`id` empty: a new one).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedDateInput {
    pub id: String,
    pub name: String,
    /// ISO date (`aaaa-mm-dd`).
    pub start: String,
    pub end: String,
    pub level: String,
}

/// A checked blocked period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedDate {
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub level: RuleLevel,
}

/// The levels a blocked period can have: "Avisa" and "Impide pedir".
pub const LEVELS: [RuleLevel; 2] = [RuleLevel::Warn, RuleLevel::Block];

impl BlockedDateInput {
    /// The period, or the first problem: no name or a longer one than
    /// [`NAME_MAX`], a missing date, dates out of order, a level outside
    /// the two.
    pub fn parse(&self) -> Result<BlockedDate, &'static str> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(NAME_REQUIRED);
        }
        if name.chars().count() > NAME_MAX {
            return Err(NAME_TOO_LONG);
        }
        let day = |text: &str| NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok();
        let (Some(start), Some(end)) = (day(&self.start), day(&self.end)) else {
            return Err(DATES_REQUIRED);
        };
        if end < start {
            return Err(DATES_ORDER);
        }
        let level = RuleLevel::parse(self.level.trim())
            .filter(|level| LEVELS.contains(level))
            .ok_or(OPTION_INVALID)?;
        Ok(BlockedDate {
            name: name.to_owned(),
            start,
            end,
            level,
        })
    }
}

impl From<&BlockedDateRow> for BlockedDateInput {
    fn from(row: &BlockedDateRow) -> Self {
        BlockedDateInput {
            id: row.id.to_string(),
            name: row.name.clone(),
            start: row.start.to_string(),
            end: row.end.to_string(),
            level: row.level.clone(),
        }
    }
}

/// "20/12/2026".
pub fn full_day(day: NaiveDate) -> String {
    day.format("%-d/%-m/%Y").to_string()
}

/// "Cierre anual (del 20/12/2026 al 5/1/2027, Impide pedir)": a period as
/// the list and the history say it.
pub fn blocked_text(name: &str, start: NaiveDate, end: NaiveDate, level: &str) -> String {
    let level = RuleLevel::parse(level).map_or_else(|| level.to_owned(), |l| l.label().to_owned());
    format!(
        "{name} (del {} al {}, {level})",
        full_day(start),
        full_day(end)
    )
}

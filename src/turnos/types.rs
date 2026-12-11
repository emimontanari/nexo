//! What the shift-template console and its server fns exchange, the six
//! palette colours a template may wear, the rules a name and a time range
//! follow, and every message they show, so the client can put a server
//! error next to the field it is about (S10 of `odd/tasks/asistencia.md`,
//! issue #65).
//!
//! A template ends the same day when its end is after its start, and the
//! next day when it is before (`Noche`, 22:00–06:00): the catalog shows
//! both the duration across midnight and a "+1 día" marker. An end equal
//! to the start is the only range refused, so the seeded rest-day marker
//! (00:00–00:00) stays readable and assigned but cannot be saved again.

use chrono::{NaiveTime, Timelike};
use leptos::prelude::ServerFnError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Longest name of a shift template, in characters.
pub const NAME_MAX: usize = 60;

/// Unknown id, malformed id or another tenant's id: one message for all.
pub const NOT_FOUND: &str = "Ese turno no existe.";
/// Blank name.
pub const NAME_REQUIRED: &str = "Escribí un nombre para el turno.";
/// Name over [`NAME_MAX`] characters.
pub const NAME_TOO_LONG: &str = "El nombre puede tener hasta 60 caracteres.";
/// Another active template of the organization has it, ignoring case.
pub const NAME_TAKEN: &str = "Ya existe un turno con ese nombre.";
/// Colour outside the six palette tokens.
pub const COLOR_INVALID: &str = "Elegí uno de los colores de la lista.";
/// A time that is not `HH:MM` (or `HH:MM:SS`).
pub const TIME_INVALID: &str = "Escribí un horario válido (HH:MM).";
/// The only refused range: an end equal to the start.
pub const SAME_START_END: &str = "El horario de fin no puede ser igual al de inicio.";

/// Token of the palette colour a new template wears.
pub const DEFAULT_COLOR: &str = "brand";

/// One of the six semantic colours of the palette (`style/tailwind.css`).
/// The stored value is the token name; the UI resolves it to these
/// literal classes (Tailwind needs them written out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShiftColor {
    /// Stored token (`brand`, `success`, …).
    pub token: &'static str,
    /// Visible name of the swatch.
    pub label: &'static str,
    /// Solid swatch of the catalog.
    pub swatch: &'static str,
    /// Soft chip of the catalog (background and text).
    pub chip: &'static str,
}

/// The six colours a template may wear, in the picker's order.
pub const COLORS: [ShiftColor; 6] = [
    ShiftColor {
        token: "brand",
        label: "Azul",
        swatch: "bg-brand-600",
        chip: "bg-brand-50 text-brand-700",
    },
    ShiftColor {
        token: "success",
        label: "Verde",
        swatch: "bg-success",
        chip: "bg-success-subtle text-success-fg",
    },
    ShiftColor {
        token: "warning",
        label: "Ámbar",
        swatch: "bg-warning",
        chip: "bg-warning-subtle text-warning-fg",
    },
    ShiftColor {
        token: "danger",
        label: "Rojo",
        swatch: "bg-danger",
        chip: "bg-danger-subtle text-danger-fg",
    },
    ShiftColor {
        token: "neutral",
        label: "Gris",
        swatch: "bg-neutral",
        chip: "bg-neutral-subtle text-neutral-fg",
    },
    ShiftColor {
        token: "done",
        label: "Turquesa",
        swatch: "bg-done",
        chip: "bg-done-subtle text-done-fg",
    },
];

/// The colour of `token`, or the default one for an unknown token (every
/// stored value is one of [`COLORS`]: the database CHECK says so).
pub fn color_of(token: &str) -> &'static ShiftColor {
    COLORS
        .iter()
        .find(|color| color.token == token)
        .unwrap_or(&COLORS[0])
}

/// Whether `token` is one of the six palette colours.
pub fn is_color(token: &str) -> bool {
    COLORS.iter().any(|color| color.token == token)
}

/// The stored colour of `raw`: trimmed, the default when empty and one of
/// [`COLORS`] otherwise; anything else is [`COLOR_INVALID`].
pub fn normalize_color(raw: &str) -> Result<String, &'static str> {
    let token = raw.trim();
    if token.is_empty() {
        Ok(DEFAULT_COLOR.to_owned())
    } else if is_color(token) {
        Ok(token.to_owned())
    } else {
        Err(COLOR_INVALID)
    }
}

/// The name as stored: trimmed, required and at most [`NAME_MAX`]
/// characters. The error is the field's message.
pub fn normalize_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        Err(NAME_REQUIRED)
    } else if name.chars().count() > NAME_MAX {
        Err(NAME_TOO_LONG)
    } else {
        Ok(name.to_owned())
    }
}

/// The time of `raw` (`HH:MM`, or `HH:MM:SS` as some browsers send); the
/// error is [`TIME_INVALID`].
pub fn parse_time(raw: &str) -> Result<NaiveTime, &'static str> {
    let text = raw.trim();
    NaiveTime::parse_from_str(text, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(text, "%H:%M:%S"))
        .map_err(|_| TIME_INVALID)
}

/// The start and end of a template as typed: both parse, and an end equal
/// to the start is refused ([`SAME_START_END`]). An end before the start is
/// valid: the shift ends the next day.
pub fn parse_range(start: &str, end: &str) -> Result<(NaiveTime, NaiveTime), &'static str> {
    let start = parse_time(start)?;
    let end = parse_time(end)?;
    if start == end {
        Err(SAME_START_END)
    } else {
        Ok((start, end))
    }
}

/// Whether a template starting at `start` and ending at `end` ends the
/// next day.
pub fn is_overnight(start: NaiveTime, end: NaiveTime) -> bool {
    end < start
}

/// Minutes a template lasts, across midnight when it ends the next day.
pub fn duration_minutes(start: NaiveTime, end: NaiveTime) -> i64 {
    let start = i64::from(start.num_seconds_from_midnight()) / 60;
    let end = i64::from(end.num_seconds_from_midnight()) / 60;
    if end >= start {
        end - start
    } else {
        24 * 60 - start + end
    }
}

/// "8 h", "7 h 30 min", "0 h" for a template's duration.
pub fn duration_label(start: NaiveTime, end: NaiveTime) -> String {
    let minutes = duration_minutes(start, end);
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (0, 0) => "0 h".to_owned(),
        (0, rest) => format!("{rest} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, rest) => format!("{hours} h {rest} min"),
    }
}

/// "22:00 a 06:00" for a template's range.
pub fn range_label(start: NaiveTime, end: NaiveTime) -> String {
    format!("{} a {}", start.format("%H:%M"), end.format("%H:%M"))
}

/// "3 asignaciones esta semana", "1 asignación esta semana", "Sin
/// asignaciones esta semana" (the catalog's usage column).
pub fn assignments_label(count: i64) -> String {
    match count {
        0 => "Sin asignaciones esta semana".to_owned(),
        1 => "1 asignación esta semana".to_owned(),
        count => format!("{count} asignaciones esta semana"),
    }
}

/// One template as the admin console lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct ShiftTemplate {
    pub id: Uuid,
    pub name: String,
    /// Token of [`COLORS`].
    pub color: String,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub archived: bool,
    /// Assignments of this template in the current week.
    pub assignments: i64,
}

impl ShiftTemplate {
    /// The published start and end as typed.
    pub fn overnight(&self) -> bool {
        is_overnight(self.start_time, self.end_time)
    }

    /// "8 h".
    pub fn duration(&self) -> String {
        duration_label(self.start_time, self.end_time)
    }

    /// "22:00 a 06:00".
    pub fn range(&self) -> String {
        range_label(self.start_time, self.end_time)
    }

    /// Whether the editor may open it: a legacy row whose end equals its
    /// start (the seeded rest-day marker) could never be saved as it is,
    /// so it is only archived or restored.
    pub fn editable(&self) -> bool {
        self.start_time != self.end_time
    }
}

/// The editor's values (create and update): times as typed (`HH:MM`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftInput {
    pub name: String,
    /// Empty means [`DEFAULT_COLOR`].
    #[serde(default)]
    pub color: String,
    pub start_time: String,
    pub end_time: String,
}

/// The server error's own message, without the transport prefix.
pub fn error_text(err: &ServerFnError) -> String {
    match err {
        ServerFnError::ServerError(message) => message.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(text: &str) -> NaiveTime {
        NaiveTime::parse_from_str(text, "%H:%M").unwrap()
    }

    #[test]
    fn names_are_trimmed_required_and_capped_at_sixty_characters() {
        assert_eq!(normalize_name("  Mañana \n"), Ok("Mañana".into()));
        assert_eq!(normalize_name(""), Err(NAME_REQUIRED));
        assert_eq!(normalize_name("   \t"), Err(NAME_REQUIRED));
        let sixty = "á".repeat(60);
        assert_eq!(normalize_name(&format!(" {sixty} ")), Ok(sixty.clone()));
        assert_eq!(normalize_name(&format!("{sixty}a")), Err(NAME_TOO_LONG));
    }

    #[test]
    fn the_six_palette_colours_are_known_and_the_empty_one_defaults() {
        let tokens: Vec<&str> = COLORS.iter().map(|color| color.token).collect();
        assert_eq!(
            tokens,
            ["brand", "success", "warning", "danger", "neutral", "done"]
        );
        assert!(COLORS
            .iter()
            .all(|color| color.swatch.starts_with("bg-") && !color.chip.is_empty()));
        assert_eq!(normalize_color(" neutral "), Ok("neutral".into()));
        assert_eq!(normalize_color(""), Ok(DEFAULT_COLOR.into()));
        for bad in ["#ff0000", "blue", "azul", "Brand", "info"] {
            assert_eq!(normalize_color(bad), Err(COLOR_INVALID), "{bad}");
        }
    }

    #[test]
    fn times_parse_and_only_an_equal_range_is_refused() {
        assert_eq!(parse_time("09:00"), Ok(time("09:00")));
        assert_eq!(parse_time("09:00:00"), Ok(time("09:00")));
        for bad in ["", "9", "24:00", "09:60", "mañana"] {
            assert_eq!(parse_time(bad), Err(TIME_INVALID), "{bad}");
        }
        // Before is an overnight shift, not an error; equal is refused.
        assert_eq!(
            parse_range("22:00", "06:00"),
            Ok((time("22:00"), time("06:00")))
        );
        assert_eq!(
            parse_range("09:00", "17:00"),
            Ok((time("09:00"), time("17:00")))
        );
        assert_eq!(parse_range("00:00", "00:00"), Err(SAME_START_END));
        assert_eq!(parse_range("11:11", "11:11"), Err(SAME_START_END));
    }

    #[test]
    fn durations_are_read_across_midnight() {
        assert!(is_overnight(time("22:00"), time("06:00")));
        assert!(!is_overnight(time("09:00"), time("17:00")));
        assert_eq!(duration_minutes(time("22:00"), time("06:00")), 8 * 60);
        assert_eq!(duration_minutes(time("23:30"), time("00:15")), 45);
        assert_eq!(duration_label(time("22:00"), time("06:00")), "8 h");
        assert_eq!(duration_label(time("08:15"), time("16:45")), "8 h 30 min");
        assert_eq!(duration_label(time("00:00"), time("00:00")), "0 h");
        assert_eq!(duration_label(time("09:00"), time("09:30")), "30 min");
        assert_eq!(range_label(time("22:00"), time("06:00")), "22:00 a 06:00");
    }

    #[test]
    fn usage_and_colour_are_read_in_spanish() {
        assert_eq!(assignments_label(0), "Sin asignaciones esta semana");
        assert_eq!(assignments_label(1), "1 asignación esta semana");
        assert_eq!(assignments_label(7), "7 asignaciones esta semana");
        assert_eq!(color_of("done").label, "Turquesa");
        assert_eq!(color_of("nope").token, DEFAULT_COLOR);
    }
}

//! What the "Repositorio de turnos" and its server fns exchange, the six
//! palette colours a shift may wear, the rules a name, a description and
//! the time ranges follow, and every message they show, so the client can
//! put a server error next to the field it is about (S10 and S14 of
//! `odd/tasks/asistencia.md`).
//!
//! A shift has one or more ranges (a split shift: 09:00–13:00 and
//! 14:00–18:00) and its scheduled time is their sum. A range ends the same
//! day when its end is after its start, and the next day when it is before
//! (`Noche`, 22:00–06:00). An end equal to the start is refused in every
//! range, so the seeded rest-day marker (00:00–00:00) stays readable and
//! assigned but cannot be saved again; and two ranges of one shift may not
//! cover the same minute of the day.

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

/// Longest description of a shift, in characters.
pub const DESCRIPTION_MAX: usize = 250;
/// Description over [`DESCRIPTION_MAX`] characters.
pub const DESCRIPTION_TOO_LONG: &str = "La descripción puede tener hasta 250 caracteres.";
/// A shift without any range (only a hand-made request can send it).
pub const RANGES_REQUIRED: &str = "Agregá al menos un horario.";
/// Two ranges of the same shift cover the same minute.
pub const RANGES_OVERLAP: &str = "Los horarios del turno no pueden superponerse.";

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
    /// Solid swatch (the dot of the colour picker).
    pub swatch: &'static str,
    /// Outline of the shift's row in the repository.
    pub border: &'static str,
}

/// The six colours a shift may wear, in the picker's order.
pub const COLORS: [ShiftColor; 6] = [
    ShiftColor {
        token: "brand",
        label: "Azul",
        swatch: "bg-brand-600",
        border: "border-brand-600",
    },
    ShiftColor {
        token: "success",
        label: "Verde",
        swatch: "bg-success",
        border: "border-success",
    },
    ShiftColor {
        token: "warning",
        label: "Ámbar",
        swatch: "bg-warning",
        border: "border-warning",
    },
    ShiftColor {
        token: "danger",
        label: "Rojo",
        swatch: "bg-danger",
        border: "border-danger",
    },
    ShiftColor {
        token: "neutral",
        label: "Gris",
        swatch: "bg-neutral",
        border: "border-neutral",
    },
    ShiftColor {
        token: "done",
        label: "Turquesa",
        swatch: "bg-done",
        border: "border-done",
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

/// Whether a range starting at `start` and ending at `end` ends the next
/// day.
pub fn is_overnight(start: NaiveTime, end: NaiveTime) -> bool {
    end < start
}

/// Minutes a range lasts, across midnight when it ends the next day.
pub fn duration_minutes(start: NaiveTime, end: NaiveTime) -> i64 {
    let start = i64::from(start.num_seconds_from_midnight()) / 60;
    let end = i64::from(end.num_seconds_from_midnight()) / 60;
    if end >= start {
        end - start
    } else {
        24 * 60 - start + end
    }
}

/// "08h 00m programadas", "07h 30m programadas" for a shift's total.
pub fn scheduled_label(minutes: i64) -> String {
    format!("{:02}h {:02}m programadas", minutes / 60, minutes % 60)
}

/// One time range of a shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftRange {
    pub start: NaiveTime,
    pub end: NaiveTime,
}

impl ShiftRange {
    /// Minutes it lasts, across midnight when it ends the next day.
    pub fn minutes(&self) -> i64 {
        duration_minutes(self.start, self.end)
    }

    /// "22:00 a 06:00", as the roster and the clock read it.
    pub fn label(&self) -> String {
        format!(
            "{} a {}",
            self.start.format("%H:%M"),
            self.end.format("%H:%M")
        )
    }

    /// "22:00 - 06:00", as the repository lists it.
    pub fn dashed(&self) -> String {
        format!(
            "{} - {}",
            self.start.format("%H:%M"),
            self.end.format("%H:%M")
        )
    }

    /// The minutes of the day it covers, as half-open stretches of
    /// `0..1440`: one, or two when it crosses midnight.
    fn stretches(&self) -> Vec<(i64, i64)> {
        let start = i64::from(self.start.num_seconds_from_midnight()) / 60;
        let end = i64::from(self.end.num_seconds_from_midnight()) / 60;
        if end > start {
            vec![(start, end)]
        } else {
            vec![(start, 24 * 60), (0, end)]
        }
    }
}

/// The ranges of a shift in order: the first is the row's own
/// (`shifts.start_time` / `end_time`), the rest come from `shift_ranges`.
/// Read from the flat `time[]` the readers select (`[start, end, start,
/// end, …]`, see `server::ssr::RANGES_OF_S`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftRanges(pub Vec<ShiftRange>);

impl From<Vec<NaiveTime>> for ShiftRanges {
    fn from(times: Vec<NaiveTime>) -> Self {
        let (pairs, _) = times.as_chunks::<2>();
        Self(
            pairs
                .iter()
                .map(|&[start, end]| ShiftRange { start, end })
                .collect(),
        )
    }
}

impl ShiftRanges {
    /// Total minutes: the sum of the ranges.
    pub fn minutes(&self) -> i64 {
        self.0.iter().map(ShiftRange::minutes).sum()
    }

    /// "08h 00m programadas".
    pub fn scheduled(&self) -> String {
        scheduled_label(self.minutes())
    }

    /// "09:00 a 13:00 y 14:00 a 18:00" (the roster and the clock).
    pub fn label(&self) -> String {
        let labels: Vec<String> = self.0.iter().map(ShiftRange::label).collect();
        match labels.split_last() {
            None => String::new(),
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} y {last}", rest.join(", ")),
        }
    }

    /// "09:00 - 13:00 · 14:00 - 18:00" (the repository's rows).
    pub fn dashed(&self) -> String {
        let labels: Vec<String> = self.0.iter().map(ShiftRange::dashed).collect();
        labels.join(" · ")
    }
}

/// Whether two of `ranges` cover the same minute of the day (a range that
/// ends when another starts does not overlap it).
pub fn ranges_overlap(ranges: &[ShiftRange]) -> bool {
    let mut stretches: Vec<(i64, i64)> = ranges.iter().flat_map(ShiftRange::stretches).collect();
    stretches.sort_unstable();
    stretches.windows(2).any(|pair| pair[1].0 < pair[0].1)
}

/// One range as typed in the editor (`HH:MM`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RangeInput {
    pub start: String,
    pub end: String,
}

impl RangeInput {
    pub fn new(start: impl Into<String>, end: impl Into<String>) -> Self {
        Self {
            start: start.into(),
            end: end.into(),
        }
    }
}

/// The ranges of a shift as typed: at least one ([`RANGES_REQUIRED`]), each
/// one parsed by [`parse_range`], and none overlapping another
/// ([`RANGES_OVERLAP`]).
pub fn parse_ranges(inputs: &[RangeInput]) -> Result<Vec<ShiftRange>, &'static str> {
    if inputs.is_empty() {
        return Err(RANGES_REQUIRED);
    }
    let ranges = inputs
        .iter()
        .map(|input| {
            parse_range(&input.start, &input.end).map(|(start, end)| ShiftRange { start, end })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if ranges_overlap(&ranges) {
        Err(RANGES_OVERLAP)
    } else {
        Ok(ranges)
    }
}

/// The description as stored: trimmed, optional and at most
/// [`DESCRIPTION_MAX`] characters.
pub fn normalize_description(raw: &str) -> Result<String, &'static str> {
    let description = raw.trim();
    if description.chars().count() > DESCRIPTION_MAX {
        Err(DESCRIPTION_TOO_LONG)
    } else {
        Ok(description.to_owned())
    }
}

/// One shift as the repository lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct ShiftTemplate {
    pub id: Uuid,
    pub name: String,
    /// Token of [`COLORS`].
    pub color: String,
    /// Empty when it has none.
    pub description: String,
    #[cfg_attr(feature = "ssr", sqlx(try_from = "Vec<NaiveTime>"))]
    pub ranges: ShiftRanges,
    pub archived: bool,
    /// Some assignment points at it: removing it archives it instead.
    pub in_use: bool,
}

impl ShiftTemplate {
    /// Whether the editor may open it: a legacy row whose end equals its
    /// start (the seeded rest-day marker) could never be saved as it is,
    /// so it is only removed, archived or restored.
    pub fn editable(&self) -> bool {
        !self.ranges.0.is_empty() && self.ranges.0.iter().all(|range| range.start != range.end)
    }
}

/// The editor's values (create and update): times as typed (`HH:MM`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftInput {
    pub name: String,
    /// Empty means [`DEFAULT_COLOR`].
    #[serde(default)]
    pub color: String,
    /// In order; the first one is the row's own.
    #[serde(default)]
    pub ranges: Vec<RangeInput>,
    /// Optional, up to [`DESCRIPTION_MAX`] characters.
    #[serde(default)]
    pub description: String,
}

/// What removing a shift did: an unused one is deleted, one that some
/// assignment points at is archived (kept for that assignment).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Removal {
    Deleted,
    Archived,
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

    fn range(start: &str, end: &str) -> ShiftRange {
        ShiftRange {
            start: time(start),
            end: time(end),
        }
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
    fn descriptions_are_trimmed_optional_and_capped_at_250_characters() {
        assert_eq!(normalize_description(""), Ok(String::new()));
        assert_eq!(normalize_description("  \n "), Ok(String::new()));
        assert_eq!(
            normalize_description(" Cubre caja "),
            Ok("Cubre caja".into())
        );
        let full = "ñ".repeat(250);
        assert_eq!(
            normalize_description(&format!(" {full} ")),
            Ok(full.clone())
        );
        assert_eq!(
            normalize_description(&format!("{full}a")),
            Err(DESCRIPTION_TOO_LONG)
        );
    }

    #[test]
    fn the_six_palette_colours_are_known_and_the_empty_one_defaults() {
        let tokens: Vec<&str> = COLORS.iter().map(|color| color.token).collect();
        assert_eq!(
            tokens,
            ["brand", "success", "warning", "danger", "neutral", "done"]
        );
        let labels: Vec<&str> = COLORS.iter().map(|color| color.label).collect();
        assert_eq!(
            labels,
            ["Azul", "Verde", "Ámbar", "Rojo", "Gris", "Turquesa"]
        );
        assert!(COLORS
            .iter()
            .all(|color| color.swatch.starts_with("bg-") && color.border.starts_with("border-")));
        assert_eq!(normalize_color(" neutral "), Ok("neutral".into()));
        assert_eq!(normalize_color(""), Ok(DEFAULT_COLOR.into()));
        for bad in ["#ff0000", "blue", "azul", "Brand", "info"] {
            assert_eq!(normalize_color(bad), Err(COLOR_INVALID), "{bad}");
        }
        assert_eq!(color_of("done").label, "Turquesa");
        assert_eq!(color_of("nope").token, DEFAULT_COLOR);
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
    fn ranges_are_required_valid_one_by_one_and_never_overlap() {
        let inputs = |pairs: &[(&str, &str)]| -> Vec<RangeInput> {
            pairs
                .iter()
                .map(|(start, end)| RangeInput::new(*start, *end))
                .collect()
        };
        assert_eq!(parse_ranges(&[]), Err(RANGES_REQUIRED));
        assert_eq!(
            parse_ranges(&inputs(&[("09:00", "13:00"), ("14:00", "18:00")])),
            Ok(vec![range("09:00", "13:00"), range("14:00", "18:00")])
        );
        // Touching ranges do not overlap; order is kept as typed.
        assert_eq!(
            parse_ranges(&inputs(&[("13:00", "17:00"), ("09:00", "13:00")])),
            Ok(vec![range("13:00", "17:00"), range("09:00", "13:00")])
        );
        // A split night shift: both parts after midnight are fine.
        assert_eq!(
            parse_ranges(&inputs(&[("22:00", "02:00"), ("03:00", "06:00")])),
            Ok(vec![range("22:00", "02:00"), range("03:00", "06:00")])
        );
        for (pairs, expected) in [
            (
                &[("09:00", "13:00"), ("12:00", "15:00")][..],
                RANGES_OVERLAP,
            ),
            (
                &[("09:00", "17:00"), ("10:00", "11:00")][..],
                RANGES_OVERLAP,
            ),
            (
                &[("22:00", "06:00"), ("05:00", "07:00")][..],
                RANGES_OVERLAP,
            ),
            (
                &[("22:00", "06:00"), ("23:00", "01:00")][..],
                RANGES_OVERLAP,
            ),
            (
                &[("09:00", "13:00"), ("09:00", "13:00")][..],
                RANGES_OVERLAP,
            ),
            (
                &[("09:00", "13:00"), ("14:00", "14:00")][..],
                SAME_START_END,
            ),
            (
                &[("10:00", "10:00"), ("14:00", "18:00")][..],
                SAME_START_END,
            ),
            (&[("09:00", "13:00"), ("14:00", "")][..], TIME_INVALID),
        ] {
            assert_eq!(parse_ranges(&inputs(pairs)), Err(expected), "{pairs:?}");
        }
    }

    #[test]
    fn totals_add_the_ranges_across_midnight() {
        assert!(is_overnight(time("22:00"), time("06:00")));
        assert!(!is_overnight(time("09:00"), time("17:00")));
        assert_eq!(duration_minutes(time("22:00"), time("06:00")), 8 * 60);
        assert_eq!(duration_minutes(time("23:30"), time("00:15")), 45);
        let split = ShiftRanges(vec![range("09:00", "13:00"), range("14:00", "18:30")]);
        assert_eq!(split.minutes(), 8 * 60 + 30);
        assert_eq!(split.scheduled(), "08h 30m programadas");
        assert_eq!(split.label(), "09:00 a 13:00 y 14:00 a 18:30");
        assert_eq!(split.dashed(), "09:00 - 13:00 · 14:00 - 18:30");
        let three = ShiftRanges(vec![
            range("06:00", "08:00"),
            range("12:00", "14:00"),
            range("22:00", "01:00"),
        ]);
        assert_eq!(
            three.label(),
            "06:00 a 08:00, 12:00 a 14:00 y 22:00 a 01:00"
        );
        assert_eq!(three.scheduled(), "07h 00m programadas");
        let night = ShiftRanges(vec![range("22:00", "06:00")]);
        assert_eq!(night.scheduled(), "08h 00m programadas");
        assert_eq!(night.label(), "22:00 a 06:00");
        assert_eq!(
            ShiftRanges(vec![range("00:00", "00:00")]).scheduled(),
            "00h 00m programadas"
        );
    }

    #[test]
    fn the_flat_time_array_reads_as_pairs_in_order() {
        let times = vec![time("09:00"), time("13:00"), time("14:00"), time("18:00")];
        assert_eq!(
            ShiftRanges::from(times),
            ShiftRanges(vec![range("09:00", "13:00"), range("14:00", "18:00")])
        );
    }
}

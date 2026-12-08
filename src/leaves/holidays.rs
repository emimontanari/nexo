//! Holidays (S8 of `odd/tasks/politicas-empresa.md`, migration 0018):
//! each company keeps its own list ("Feriados" in the "Políticas" tab),
//! preloaded with the national holidays of Argentina kept here by year
//! (L8, L9 of the feature document). They are only shown on the absence
//! calendars: they never change a day count, a balance or a request rule.
//! Pure; [`ssr`] reads a company's list.
//!
//! Migration 0018 writes the same catalog in SQL (it seeds the existing
//! companies and, through a trigger, every new one); a test keeps both
//! lists equal (`holidays_tests::the_sql_catalog_is_the_rust_catalog`).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// What kind of day off it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HolidayKind {
    /// "Feriado".
    Holiday,
    /// "Día no laborable" (tourist bridges, Holy Thursday).
    NonWorking,
}

impl HolidayKind {
    pub const ALL: [HolidayKind; 2] = [HolidayKind::Holiday, HolidayKind::NonWorking];

    /// As stored (`company_holidays.kind`).
    pub const fn code(self) -> &'static str {
        match self {
            HolidayKind::Holiday => "holiday",
            HolidayKind::NonWorking => "non_working",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            HolidayKind::Holiday => "Feriado",
            HolidayKind::NonWorking => "Día no laborable",
        }
    }

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// One day off of a company.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holiday {
    pub day: NaiveDate,
    pub name: String,
    pub kind: HolidayKind,
}

/// One entry of the national catalog: month, day, name and kind.
type Entry = (u32, u32, &'static str, HolidayKind);

const H: HolidayKind = HolidayKind::Holiday;
const N: HolidayKind = HolidayKind::NonWorking;

/// 2026: Ley 27.399, Decreto 614/2025 and the tourist bridges of
/// Resolución JGM 164/2025 (L8).
const NATIONAL_2026: [Entry; 19] = [
    (1, 1, "Año Nuevo", H),
    (2, 16, "Carnaval", H),
    (2, 17, "Carnaval", H),
    (3, 23, "Puente turístico", N),
    (
        3,
        24,
        "Día Nacional de la Memoria por la Verdad y la Justicia",
        H,
    ),
    (
        4,
        2,
        "Día del Veterano y de los Caídos en la Guerra de Malvinas",
        H,
    ),
    (4, 3, "Viernes Santo", H),
    (5, 1, "Día del Trabajo", H),
    (5, 25, "Día de la Revolución de Mayo", H),
    (
        6,
        15,
        "Paso a la Inmortalidad del General Güemes (trasladado del 17/6)",
        H,
    ),
    (6, 20, "Paso a la Inmortalidad del General Belgrano", H),
    (7, 9, "Día de la Independencia", H),
    (7, 10, "Puente turístico", N),
    (8, 17, "Paso a la Inmortalidad del General San Martín", H),
    (10, 12, "Día del Respeto a la Diversidad Cultural", H),
    (
        11,
        23,
        "Día de la Soberanía Nacional (trasladado del 20/11)",
        H,
    ),
    (12, 7, "Puente turístico", N),
    (12, 8, "Inmaculada Concepción de María", H),
    (12, 25, "Navidad", H),
];

/// 2027: only what the law sets (L8): no tourist bridges yet, and the
/// 20/11 on its own date until the official calendar moves it.
const NATIONAL_2027: [Entry; 17] = [
    (1, 1, "Año Nuevo", H),
    (2, 8, "Carnaval", H),
    (2, 9, "Carnaval", H),
    (
        3,
        24,
        "Día Nacional de la Memoria por la Verdad y la Justicia",
        H,
    ),
    (3, 25, "Jueves Santo", N),
    (3, 26, "Viernes Santo", H),
    (
        4,
        2,
        "Día del Veterano y de los Caídos en la Guerra de Malvinas",
        H,
    ),
    (5, 1, "Día del Trabajo", H),
    (5, 25, "Día de la Revolución de Mayo", H),
    (6, 20, "Paso a la Inmortalidad del General Belgrano", H),
    (
        6,
        21,
        "Paso a la Inmortalidad del General Güemes (trasladado del 17/6)",
        H,
    ),
    (7, 9, "Día de la Independencia", H),
    (
        8,
        16,
        "Paso a la Inmortalidad del General San Martín (trasladado del 17/8)",
        H,
    ),
    (
        10,
        11,
        "Día del Respeto a la Diversidad Cultural (trasladado del 12/10)",
        H,
    ),
    (11, 20, "Día de la Soberanía Nacional", H),
    (12, 8, "Inmaculada Concepción de María", H),
    (12, 25, "Navidad", H),
];

/// The years the catalog has a list for.
pub const NATIONAL_YEARS: [i32; 2] = [2026, 2027];

/// What the "Feriados" card says of the 2027 list.
pub const NOTE_2027: &str = "Lista según la ley. Todavía no se publicaron los puentes turísticos \
     de 2027 y el feriado del 20/11 puede trasladarse: revisala cuando salga el calendario \
     oficial.";

fn entries(year: i32) -> Option<&'static [Entry]> {
    match year {
        2026 => Some(&NATIONAL_2026),
        2027 => Some(&NATIONAL_2027),
        _ => None,
    }
}

/// The national holidays of `year`, by date; `None` for a year the
/// catalog has no list for.
pub fn national(year: i32) -> Option<Vec<Holiday>> {
    let list = entries(year)?
        .iter()
        .filter_map(|&(month, day, name, kind)| {
            Some(Holiday {
                day: NaiveDate::from_ymd_opt(year, month, day)?,
                name: name.to_owned(),
                kind,
            })
        })
        .collect();
    Some(list)
}

/// What to keep in mind about `year`'s list, when there is something.
pub fn national_note(year: i32) -> Option<&'static str> {
    (year == 2027).then_some(NOTE_2027)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgConnection;
    use uuid::Uuid;

    use super::{Holiday, HolidayKind};

    /// The holidays of `tenant_id` from `from` to `to`, both included, by
    /// date.
    pub async fn between(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<Holiday>, ServerFnError> {
        let rows: Vec<(NaiveDate, String, String)> = sqlx::query_as(
            "SELECT day, name, kind FROM company_holidays \
             WHERE tenant_id = $1 AND day BETWEEN $2 AND $3 ORDER BY day",
        )
        .bind(tenant_id)
        .bind(from)
        .bind(to)
        .fetch_all(conn)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(day, name, kind)| Holiday {
                day,
                name,
                kind: HolidayKind::parse(&kind).unwrap_or(HolidayKind::Holiday),
            })
            .collect())
    }
}

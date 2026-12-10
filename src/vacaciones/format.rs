//! Spanish date and duration texts of the page, and the request drawer's
//! validation. Pure: they run on the server and in the browser alike.

use chrono::{Datelike, NaiveDate, Weekday};

use super::data::LeaveBalance;
use crate::leaves::hours::{hours_text, minutes_from_hours, parse_hours, UNIT_HOURS};

const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

const MONTHS_LONG: [&str; 12] = [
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

fn month(date: NaiveDate) -> &'static str {
    MONTHS[date.month0() as usize]
}

/// "2 dic 2026".
pub fn short_date(date: NaiveDate) -> String {
    format!("{} {} {}", date.day(), month(date), date.year())
}

/// "diciembre".
pub fn month_long(date: NaiveDate) -> &'static str {
    MONTHS_LONG[date.month0() as usize]
}

/// "14 dic".
pub fn day_short_month(date: NaiveDate) -> String {
    format!("{} {}", date.day(), month(date))
}

/// The days of an absence in a timeline row: "15 dic", "14 y 15 dic",
/// "14 al 18 dic", "26 feb al 2 mar"; with the years when they differ
/// ("30 dic 2026 al 3 ene 2027").
pub fn short_span(start: NaiveDate, end: NaiveDate) -> String {
    if start.year() != end.year() {
        format!("{} al {}", short_date(start), short_date(end))
    } else if start == end {
        day_short_month(start)
    } else if start.month() != end.month() {
        format!("{} al {}", day_short_month(start), day_short_month(end))
    } else if start.succ_opt() == Some(end) {
        format!("{} y {}", start.day(), day_short_month(end))
    } else {
        format!("{} al {}", start.day(), day_short_month(end))
    }
}

/// The days of an absence read aloud: "el 15 de diciembre", "del 14 al
/// 18 de diciembre", "del 26 de febrero al 2 de marzo", "del 30 de
/// diciembre de 2026 al 3 de enero de 2027".
pub fn long_span(start: NaiveDate, end: NaiveDate) -> String {
    let long = |date: NaiveDate| format!("{} de {}", date.day(), month_long(date));
    if start.year() != end.year() {
        format!(
            "del {} de {} al {} de {}",
            long(start),
            start.year(),
            long(end),
            end.year()
        )
    } else if start == end {
        format!("el {}", long(start))
    } else if start.month() != end.month() {
        format!("del {} al {}", long(start), long(end))
    } else {
        format!("del {} al {}", start.day(), long(end))
    }
}

/// "20 ene 2027", "11–12 ene 2027", "28 nov – 3 dic 2026" or
/// "28 dic 2026 – 3 ene 2027".
pub fn date_range(start: NaiveDate, end: NaiveDate) -> String {
    if start == end {
        short_date(start)
    } else if start.year() != end.year() {
        format!("{} – {}", short_date(start), short_date(end))
    } else if start.month() != end.month() {
        format!("{} {} – {}", start.day(), month(start), short_date(end))
    } else {
        format!("{}–{}", start.day(), short_date(end))
    }
}

/// "1 día", "7 días".
pub fn days(count: i64) -> String {
    format!("{count} {}", day_word(count))
}

/// "día" or "días".
pub fn day_word(count: i64) -> &'static str {
    if count == 1 {
        "día"
    } else {
        "días"
    }
}

/// A request's length in its type's unit: "7 días", "6 h" (S2 of
/// `odd/tasks/licencias-referencia.md`).
pub fn duration(unit: &str, day_count: i64, hours: Option<i32>) -> String {
    if unit == UNIT_HOURS {
        // A day request written before its type became an hours one (or a
        // mis-stored row) still reads as days.
        match hours {
            Some(hours) => hours_text(minutes_from_hours(i64::from(hours))),
            None => days(day_count),
        }
    } else {
        days(day_count)
    }
}

/// "dd/mm/aaaa" ("03/02/2027").
pub fn dmy(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

fn weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "lunes",
        Weekday::Tue => "martes",
        Weekday::Wed => "miércoles",
        Weekday::Thu => "jueves",
        Weekday::Fri => "viernes",
        Weekday::Sat => "sábado",
        Weekday::Sun => "domingo",
    }
}

/// The first weekday after `end` (holidays are not known).
fn back_on(end: NaiveDate) -> Option<NaiveDate> {
    let mut day = end.succ_opt()?;
    while matches!(day.weekday(), Weekday::Sat | Weekday::Sun) {
        day = day.succ_opt()?;
    }
    Some(day)
}

/// "Período 2026 · hasta el 30 sep 2027": the vacation period a balance
/// counts and its last day.
pub fn period_line(period: i32, end: NaiveDate) -> String {
    format!("Período {period} · hasta el {}", short_date(end))
}

/// "6 del período anterior", or "6 de períodos anteriores" when some
/// of the days come from before the previous period.
pub fn carried_line(days: i64, older: bool) -> String {
    if older {
        format!("{days} de períodos anteriores")
    } else {
        format!("{days} del período anterior")
    }
}

/// A capped hours type's hours left in the cycle, in minutes: the cap
/// minus the approved and the pending hours (S4 of
/// `odd/tasks/licencias-referencia.md`); `None` without a cap.
pub fn cap_left_minutes(balance: &LeaveBalance) -> Option<i64> {
    let cap = balance.cap.filter(|_| balance.unit == UNIT_HOURS)?;
    Some((minutes_from_hours(cap) - balance.used_minutes - balance.pending_minutes).max(0))
}

/// A type's cap in its unit: "9 días", "8 h".
pub fn cap_text(balance: &LeaveBalance, cap: i64) -> String {
    if balance.unit == UNIT_HOURS {
        hours_text(minutes_from_hours(cap))
    } else {
        days(cap)
    }
}

/// The rules of a leave type that exist in the data, for its info button.
pub fn rules(balance: &LeaveBalance, period: i32) -> String {
    if let Some(cap) = balance.cap {
        let (used, pending) = if balance.unit == UNIT_HOURS {
            (
                hours_text(balance.used_minutes),
                hours_text(balance.pending_minutes),
            )
        } else {
            (days(balance.used_days), days(balance.pending_days))
        };
        return format!(
            "Tope de {} por ciclo. En el período {period} usaste {used} y tenés {pending} en \
             trámite.",
            cap_text(balance, cap)
        );
    }
    if balance.unit == UNIT_HOURS {
        let used = hours_text(balance.used_minutes);
        let pending = hours_text(balance.pending_minutes);
        return match balance.bank_minutes {
            Some(balance_minutes) => format!(
                "Tenés {} en la bolsa de horas. En el período {period} usaste {used} y tenés \
                 {pending} en trámite.",
                hours_text(balance_minutes)
            ),
            None => format!(
                "Sin tope de horas. En el período {period} usaste {used} y tenés {pending} en \
                 trámite."
            ),
        };
    }
    if !balance.deducts_balance {
        return format!(
            "Sin tope de días. En el período {period} usaste {} y tenés {} en trámite.",
            days(balance.used_days),
            days(balance.pending_days)
        );
    }
    let carried = if balance.carried_days > 0 {
        format!(" más {} que no usaste antes", balance.carried_days)
    } else {
        String::new()
    };
    format!(
        "Descuenta de tu saldo del período {period}: {}{carried}. Usaste {} y tenés {} \
         en trámite.",
        days(balance.base_days),
        days(balance.used_days),
        days(balance.pending_days)
    )
}

/// The choice of a type in the drawer: "Vacaciones · 9 días disponibles",
/// "Enfermedad · sin tope".
pub fn type_option(balance: &LeaveBalance) -> String {
    if balance.unit == UNIT_HOURS {
        return match balance.bank_minutes.or_else(|| cap_left_minutes(balance)) {
            Some(minutes) => format!("{} · {} disponibles", balance.name, hours_text(minutes)),
            None => format!("{} · sin tope", balance.name),
        };
    }
    match balance.remaining_days {
        Some(1) => format!("{} · 1 día disponible", balance.name),
        Some(available) => format!("{} · {available} días disponibles", balance.name),
        None => format!("{} · sin tope", balance.name),
    }
}

/// [`type_option`] once the dates fall in `other`, a period other than the
/// one in force: "Vacaciones · 14 días disponibles del período 2027".
pub fn type_option_in(balance: &LeaveBalance, other: Option<i32>) -> String {
    match (balance.remaining_days, other) {
        (Some(_), Some(period)) => format!("{} del período {period}", type_option(balance)),
        _ => type_option(balance),
    }
}

/// Help line of the chosen type.
pub fn type_help(balance: Option<&LeaveBalance>, period: i32) -> String {
    match balance {
        None => "Ves el saldo de cada tipo en la lista.".to_owned(),
        Some(balance) if balance.cap.is_some() => format!(
            "No descuenta de tu saldo anual: tiene su propio tope de {} por ciclo.",
            cap_text(balance, balance.cap.unwrap_or_default())
        ),
        Some(balance) if balance.unit == UNIT_HOURS => {
            "Se descuentan de tu bolsa de horas.".to_owned()
        }
        Some(balance) if balance.deducts_balance => {
            format!("Se descuentan días corridos de tu saldo del período {period}.")
        }
        Some(_) => "No descuenta de tu saldo anual.".to_owned(),
    }
}

/// What the drawer's fields say right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// Error under "¿Cuántas horas?" (an hours type only).
    pub hours_error: Option<String>,
    /// Error under "¿Qué día empezás?".
    pub start_error: Option<String>,
    /// Error under "¿Qué día terminás?".
    pub end_error: Option<String>,
    /// Whether "Enviar solicitud" is enabled.
    pub valid: bool,
    /// The line above the submit button.
    pub note: String,
}

fn parse(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
}

/// Validates the drawer: a type, a start and an end (ISO, as the date
/// inputs give them), the end not before the start.
pub fn check(leave_type: &str, start: &str, end: &str) -> Check {
    let bad_format = "Elegí una fecha válida.".to_owned();
    let start_date = parse(start);
    let end_date = parse(end);
    let start_error =
        (!start.trim().is_empty() && start_date.is_none()).then(|| bad_format.clone());
    let end_error = if !end.trim().is_empty() && end_date.is_none() {
        Some(bad_format)
    } else {
        match (start_date, end_date) {
            (Some(from), Some(to)) if to < from => Some(format!(
                "La fecha de fin no puede ser anterior al {}.",
                dmy(from)
            )),
            _ => None,
        }
    };
    let complete = !leave_type.trim().is_empty() && start_date.is_some() && end_date.is_some();
    let valid = complete && start_error.is_none() && end_error.is_none();
    let note = match (valid, start_date, end_date) {
        (true, Some(from), Some(to)) => {
            let count = (to - from).num_days() + 1;
            let corridos = if count == 1 {
                "día corrido"
            } else {
                "días corridos"
            };
            match back_on(to) {
                Some(back) => format!(
                    "Pedís {count} {corridos}. Volvés el {} {} de {}.",
                    weekday(back.weekday()),
                    back.day(),
                    MONTHS_LONG[back.month0() as usize]
                ),
                None => format!("Pedís {count} {corridos}."),
            }
        }
        _ if end_error.is_some() => "Corregí la fecha de fin para enviar la solicitud.".to_owned(),
        _ if start_error.is_some() => {
            "Corregí la fecha de inicio para enviar la solicitud.".to_owned()
        }
        _ => "Completá el tipo y las fechas para enviar la solicitud.".to_owned(),
    };
    Check {
        hours_error: None,
        start_error,
        end_error,
        valid,
        note,
    }
}

/// [`check`] for a type with its own unit: an hours request also needs its
/// hours, a whole number from 1 to 999 (S2 of
/// `odd/tasks/licencias-referencia.md`).
pub fn check_for(leave_type: &str, unit: &str, hours: &str, start: &str, end: &str) -> Check {
    if unit != UNIT_HOURS {
        return check(leave_type, start, end);
    }
    let mut state = check(leave_type, start, end);
    let asked = parse_hours(hours);
    state.hours_error = (asked.is_err() && !leave_type.trim().is_empty())
        .then(|| crate::leaves::hours::HOURS_INVALID.to_owned());
    state.valid = state.valid && asked.is_ok();
    let (from, to) = (parse(start), parse(end));
    state.note = match (asked, from, to) {
        (Ok(hours), Some(from), Some(to)) if to >= from => {
            let when = if from == to {
                format!(" para el {}", day_month(from))
            } else {
                format!(" del {} al {}", day_month(from), day_month(to))
            };
            format!("Pedís {}{when}.", hours_text(minutes_from_hours(hours)))
        }
        _ if state.hours_error.is_some() => "Poné las horas para enviar la solicitud.".to_owned(),
        _ => state.note,
    };
    state
}

/// The callout of an hours request: the hours asked for and what is left
/// in the person's bank (when the type has one).
pub fn hours_summary(
    balance: Option<&LeaveBalance>,
    start: &str,
    end: &str,
    hours: &str,
) -> Option<RequestSummary> {
    let (from, to) = (parse(start)?, parse(end)?);
    if to < from {
        return None;
    }
    let hours = parse_hours(hours).ok()?;
    let asked = minutes_from_hours(hours);
    let when = if from == to {
        format!(" el {}", day_month(from))
    } else {
        format!(" del {} al {}", day_month(from), day_month(to))
    };
    let mut parts = Vec::new();
    let mut over = false;
    if let Some(available) = balance.and_then(|b| b.bank_minutes) {
        let left = available - asked;
        over = left < 0;
        parts.push(if over {
            format!("Supera tu bolsa de {}", hours_text(available))
        } else {
            format!("Te quedarán {} en la bolsa", hours_text(left))
        });
    } else if let Some((balance, available)) =
        balance.and_then(|b| cap_left_minutes(b).map(|left| (b, left)))
    {
        // S4: what is left of the type's own cap in the cycle.
        let left = available - asked;
        over = left < 0;
        parts.push(if over {
            format!(
                "Supera el tope de {}: te quedan {}",
                balance.name,
                hours_text(available)
            )
        } else {
            format!("Te quedarán {} del tope", hours_text(left))
        });
    }
    Some(RequestSummary {
        title: format!("Estás pidiendo {}{when}", hours_text(asked)),
        detail: format!("{}.", parts.join(" · ")),
        over,
    })
}

/// The callout above the drawer's submit once the dates are valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestSummary {
    /// "Estás solicitando 7 días corridos".
    pub title: String,
    /// What is left of the balance (with a cap) and the way back.
    pub detail: String,
    /// More days than the balance has (an error box; the server decides).
    pub over: bool,
}

/// [`request_summary`] against the balance of `other`, a period other
/// than the one in force: "El saldo restante del período 2027 será de…".
pub fn request_summary_in(
    balance: Option<&LeaveBalance>,
    start: &str,
    end: &str,
    other: Option<i32>,
) -> Option<RequestSummary> {
    let (from, to) = (parse(start)?, parse(end)?);
    if to < from {
        return None;
    }
    let count = (to - from).num_days() + 1;
    let corridos = if count == 1 {
        "día corrido"
    } else {
        "días corridos"
    };
    let of_period = other.map(|period| format!(" del período {period}"));
    let of_period = of_period.as_deref().unwrap_or("");
    let mut parts = Vec::new();
    let mut over = false;
    // A type with a balance: the vacation one, or its own cap (S4).
    if let Some((balance, available)) = balance
        .filter(|b| b.deducts_balance || b.cap.is_some())
        .and_then(|b| b.remaining_days.map(|left| (b, left)))
    {
        let left = available - count;
        over = left < 0;
        parts.push(if over && balance.cap.is_some() {
            format!(
                "Supera el tope de {}: te quedan {}{of_period}",
                balance.name,
                days(available)
            )
        } else if over {
            format!(
                "Supera tu saldo disponible de {}{of_period}",
                days(available)
            )
        } else {
            format!("El saldo restante{of_period} será de {}", days(left))
        });
    }
    if let Some(back) = back_on(to) {
        parts.push(format!(
            "Volvés el {} {} de {}",
            weekday(back.weekday()),
            back.day(),
            MONTHS_LONG[back.month0() as usize]
        ));
    }
    Some(RequestSummary {
        title: format!("Estás solicitando {count} {corridos}"),
        detail: format!("{}.", parts.join(" · ")),
        over,
    })
}

/// The summary of a request from `start` to `end` (ISO; `None` while they
/// are incomplete or inverted): the days asked for, what is left of the
/// balance of a capped type (or that it is exceeded) and the way back.
pub fn request_summary(
    balance: Option<&LeaveBalance>,
    start: &str,
    end: &str,
) -> Option<RequestSummary> {
    request_summary_in(balance, start, end, None)
}

/// A period tile of the detail drawer: the day and "mar 27" (short
/// month and two-digit year).
pub fn date_tile(date: NaiveDate) -> (u32, String) {
    let year = date.year().rem_euclid(100);
    (date.day(), format!("{} {year:02}", month(date)))
}

/// "28/12": day and month of the área overlap notice.
pub fn day_month(date: NaiveDate) -> String {
    format!("{}/{}", date.day(), date.month())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn dates_and_ranges_read_like_the_artboard() {
        assert_eq!(short_date(date(2026, 12, 2)), "2 dic 2026");
        assert_eq!(
            date_range(date(2026, 11, 20), date(2026, 11, 20)),
            "20 nov 2026"
        );
        assert_eq!(
            date_range(date(2026, 11, 11), date(2026, 11, 12)),
            "11–12 nov 2026"
        );
        assert_eq!(
            date_range(date(2026, 11, 28), date(2026, 12, 3)),
            "28 nov – 3 dic 2026"
        );
        assert_eq!(
            date_range(date(2026, 12, 28), date(2027, 1, 3)),
            "28 dic 2026 – 3 ene 2027"
        );
        assert_eq!(days(1), "1 día");
        assert_eq!(days(7), "7 días");
        assert_eq!(days(0), "0 días");
    }

    fn balance(deducts: bool) -> LeaveBalance {
        LeaveBalance {
            unit: "days".to_owned(),
            used_minutes: 0,
            pending_minutes: 0,
            bank_minutes: None,
            cap: None,
            cap_blocks: false,
            policy_description: None,
            code: "vacaciones".into(),
            name: "Vacaciones".into(),
            icon: "tree-palm".into(),
            archived: false,
            deducts_balance: deducts,
            base_days: 15,
            carried_days: 0,
            total_days: 15,
            remaining_days: deducts.then_some(9),
            carried_left_days: 0,
            carried_older: false,
            used_days: 6,
            pending_days: 1,
        }
    }

    #[test]
    fn date_tiles_show_the_day_and_month_with_a_short_year() {
        assert_eq!(date_tile(date(2027, 3, 1)), (1, "mar 27".to_owned()));
        assert_eq!(date_tile(date(2026, 12, 28)), (28, "dic 26".to_owned()));
        assert_eq!(date_tile(date(2030, 1, 9)), (9, "ene 30".to_owned()));
    }

    #[test]
    fn rules_options_and_help_come_from_the_data() {
        assert_eq!(
            rules(&balance(true), 2026),
            "Descuenta de tu saldo del período 2026: 15 días. Usaste 6 días y tenés 1 día en \
             trámite."
        );
        assert_eq!(
            rules(&balance(false), 2026),
            "Sin tope de días. En el período 2026 usaste 6 días y tenés 1 día en trámite."
        );
        assert_eq!(
            type_option(&balance(true)),
            "Vacaciones · 9 días disponibles"
        );
        assert_eq!(type_option(&balance(false)), "Vacaciones · sin tope");
        let mut one = balance(true);
        one.remaining_days = Some(1);
        assert_eq!(type_option(&one), "Vacaciones · 1 día disponible");
        assert_eq!(
            type_help(None, 2026),
            "Ves el saldo de cada tipo en la lista."
        );
        assert_eq!(
            type_help(Some(&balance(true)), 2026),
            "Se descuentan días corridos de tu saldo del período 2026."
        );
        assert_eq!(
            type_help(Some(&balance(false)), 2026),
            "No descuenta de tu saldo anual."
        );
    }

    #[test]
    fn incomplete_form_cannot_be_sent() {
        for (kind, start, end) in [
            ("", "", ""),
            ("", "2026-12-28", "2026-12-30"),
            ("vacaciones", "", "2026-12-30"),
            ("vacaciones", "2026-12-28", ""),
        ] {
            let state = check(kind, start, end);
            assert!(!state.valid, "{kind} {start} {end}");
            assert_eq!(state.start_error, None);
            assert_eq!(state.end_error, None);
            assert_eq!(
                state.note,
                "Completá el tipo y las fechas para enviar la solicitud."
            );
        }
    }

    #[test]
    fn end_before_start_is_an_error_on_the_end() {
        let state = check("vacaciones", "2026-12-28", "2026-12-23");
        assert!(!state.valid);
        assert_eq!(state.start_error, None);
        assert_eq!(
            state.end_error.as_deref(),
            Some("La fecha de fin no puede ser anterior al 28/12/2026.")
        );
        assert_eq!(
            state.note,
            "Corregí la fecha de fin para enviar la solicitud."
        );
    }

    #[test]
    fn malformed_dates_are_errors() {
        let state = check("vacaciones", "28/12/2026", "2026-12-30");
        assert!(!state.valid);
        assert_eq!(
            state.start_error.as_deref(),
            Some("Elegí una fecha válida.")
        );
        assert_eq!(
            state.note,
            "Corregí la fecha de inicio para enviar la solicitud."
        );
    }

    #[test]
    fn valid_form_counts_days_and_the_way_back() {
        // Mon 28 Dec – Sun 3 Jan: back on Monday 4 January.
        let state = check("vacaciones", "2026-12-28", "2027-01-03");
        assert!(state.valid);
        assert_eq!(
            state.note,
            "Pedís 7 días corridos. Volvés el lunes 4 de enero."
        );
        // Friday → back on Monday.
        let state = check("permiso", "2026-12-04", "2026-12-04");
        assert!(state.valid);
        assert_eq!(
            state.note,
            "Pedís 1 día corrido. Volvés el lunes 7 de diciembre."
        );
    }

    #[test]
    fn request_summary_merges_count_balance_and_way_back() {
        let summary = |balance: Option<&LeaveBalance>, start, end| {
            request_summary(balance, start, end).map(|s| (s.title, s.detail, s.over))
        };
        let capped = balance(true);
        // 7 of 9 available days.
        assert_eq!(
            summary(Some(&capped), "2026-12-28", "2027-01-03"),
            Some((
                "Estás solicitando 7 días corridos".to_owned(),
                "El saldo restante será de 2 días · Volvés el lunes 4 de enero.".to_owned(),
                false
            ))
        );
        // All of them: 0 left. More: over the balance (informational).
        assert_eq!(
            summary(Some(&capped), "2026-12-01", "2026-12-09").map(|s| s.1),
            Some("El saldo restante será de 0 días · Volvés el jueves 10 de diciembre.".to_owned())
        );
        assert_eq!(
            summary(Some(&capped), "2026-12-01", "2026-12-20"),
            Some((
                "Estás solicitando 20 días corridos".to_owned(),
                "Supera tu saldo disponible de 9 días · Volvés el lunes 21 de diciembre."
                    .to_owned(),
                true
            ))
        );
        // Without a cap (or no type yet): the count and the way back.
        let open = balance(false);
        assert_eq!(
            summary(Some(&open), "2026-12-04", "2026-12-04"),
            Some((
                "Estás solicitando 1 día corrido".to_owned(),
                "Volvés el lunes 7 de diciembre.".to_owned(),
                false
            ))
        );
        assert_eq!(
            summary(None, "2026-12-04", "2026-12-04").map(|s| s.0),
            Some("Estás solicitando 1 día corrido".to_owned())
        );
        // Incomplete or inverted dates: nothing to sum up.
        assert_eq!(summary(Some(&capped), "", "2026-12-04"), None);
        assert_eq!(summary(Some(&capped), "2026-12-04", "2026-12-01"), None);
    }
}

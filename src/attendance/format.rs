//! Text of the Reloj: durations, the date chip and the page heading
//! (S1–S2 of `odd/tasks/asistencia.md`), pure so the server renders the
//! same strings the browser shows after hydration.
//!
//! Month and weekday names are not repeated here: they come from
//! [`crate::ui::calendar::long_date`] and
//! [`crate::ui::calendar::month_title`], the ones the leave calendars
//! already show.

use chrono::{Datelike, NaiveDate, NaiveDateTime};

use crate::ui::calendar::long_date;

/// "05h 12m": the big part of the counter and the total of a day.
pub fn hm(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{:02}h {:02}m", seconds / 3600, (seconds % 3600) / 60)
}

/// "47s": the seconds after the "05h 12m", in the muted part.
pub fn secs(seconds: i64) -> String {
    format!("{:02}s", seconds.max(0) % 60)
}

/// "00:45:12": an accumulated pause, which is minutes-scale and needs its
/// seconds.
pub fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// "08:03": the time of a mark.
pub fn time(at: NaiveDateTime) -> String {
    at.format("%H:%M").to_string()
}

/// "Jueves 10 de diciembre de 2026": the page's subtitle.
pub fn day_heading(day: NaiveDate) -> String {
    format!("{} de {}", capitalized(&long_date(day)), day.year())
}

/// "Jueves 10 de diciembre": read out for the day row (the number is in
/// the chip, so the row itself only says the day).
pub fn day_spoken(day: NaiveDate) -> String {
    capitalized(&long_date(day))
}

/// "Mié": the weekday of the date chip, the first three letters of the
/// Spanish name.
pub fn weekday_chip(day: NaiveDate) -> String {
    let name = long_date(day);
    let word = name.split_whitespace().next().unwrap_or_default();
    capitalized(&word.chars().take(3).collect::<String>())
}

/// "noviembre de 2025": the month of a "YYYY-MM" key, for the stepper's
/// buttons. A malformed key is returned as it came.
pub fn month_spoken(month: &str) -> String {
    let key = month.trim();
    let Ok(first) = NaiveDate::parse_from_str(&format!("{key}-01"), "%Y-%m-%d") else {
        return month.to_owned();
    };
    // `month_title` already ends with the year ("Diciembre 2025"); read it
    // as "diciembre de 2025".
    let title = crate::ui::calendar::month_title(first);
    let (name, _) = title.rsplit_once(' ').unwrap_or((title.as_str(), ""));
    format!("{} de {}", lower_first(name), first.year())
}

/// The first character in lower case, the rest untouched.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The first character in upper case, the rest untouched.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed day: no test reads the clock.
    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn the_counter_splits_into_hours_minutes_and_seconds() {
        assert_eq!(hm(0), "00h 00m");
        assert_eq!(secs(0), "00s");
        // 5 h 12 min 47 s, as the reference shows it.
        assert_eq!(hm(5 * 3600 + 12 * 60 + 47), "05h 12m");
        assert_eq!(secs(5 * 3600 + 12 * 60 + 47), "47s");
        assert_eq!(hm(9 * 3600 + 10 * 60), "09h 10m");
        assert_eq!(secs(9 * 3600 + 10 * 60), "00s");
        // A day is hours, never days.
        assert_eq!(hm(26 * 3600), "26h 00m");
    }

    #[test]
    fn nothing_renders_negative_time() {
        assert_eq!(hm(-5), "00h 00m");
        assert_eq!(secs(-5), "00s");
        assert_eq!(clock(-5), "00:00:00");
    }

    #[test]
    fn an_accumulated_pause_has_minutes_and_seconds() {
        assert_eq!(clock(45 * 60 + 12), "00:45:12");
        assert_eq!(clock(3600), "01:00:00");
    }

    #[test]
    fn a_mark_shows_its_wall_clock_time() {
        let at = day(2026, 3, 10).and_hms_opt(8, 3, 0).unwrap();

        assert_eq!(time(at), "08:03");
    }

    #[test]
    fn the_page_heading_is_the_company_day_in_words() {
        assert_eq!(
            day_heading(day(2026, 12, 10)),
            "Jueves 10 de diciembre de 2026"
        );
        assert_eq!(day_spoken(day(2026, 12, 10)), "Jueves 10 de diciembre");
    }

    #[test]
    fn a_month_is_read_out_for_the_stepper() {
        assert_eq!(month_spoken("2025-12"), "diciembre de 2025");
        assert_eq!(month_spoken("2026-01"), "enero de 2026");
        // A malformed key is returned as it came.
        assert_eq!(month_spoken("2026-13"), "2026-13");
        assert_eq!(month_spoken(""), "");
    }

    #[test]
    fn the_date_chip_has_three_letters() {
        // 10/03/2026 is a Tuesday, 11/03 a Wednesday, 14/03 a Saturday.
        assert_eq!(weekday_chip(day(2026, 3, 10)), "Mar");
        assert_eq!(weekday_chip(day(2026, 3, 11)), "Mié");
        assert_eq!(weekday_chip(day(2026, 3, 14)), "Sáb");
        assert_eq!(weekday_chip(day(2026, 3, 15)), "Dom");
        assert_eq!(weekday_chip(day(2026, 3, 9)), "Lun");
    }
}

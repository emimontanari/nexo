//! Units per leave type and the hours bank (S2, S3 of
//! `odd/tasks/licencias-referencia.md`).
//!
//! A type is requested in days ([`UNIT_DAYS`]) or in hours
//! ([`UNIT_HOURS`]); an hours request stores its total hours next to its
//! dates ([`parse_hours`]). The "Bolsa de horas" type ([`BANK_CODE`]) is
//! backed by the bank the company activates: every person starts at 0,
//! RR.HH. adds extra hours ([`ssr::add_extra`]) and an approved hours
//! request consumes them ([`ssr::consume`]); annulling it returns them
//! ([`ssr::refund`]). Internally minutes ([`minutes_from_hours`]); on
//! screen hours with at most one decimal ([`hours_text`]).
//!
//! Pure helpers (parsing, formatting) run on the server and in the browser;
//! the database side lives in [`ssr`].

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The unit of a type requested in calendar days.
pub const UNIT_DAYS: &str = "days";
/// The unit of a type requested in hours.
pub const UNIT_HOURS: &str = "hours";

/// The code of the type backed by the hours bank.
pub const BANK_CODE: &str = "bolsa_horas";

/// The most hours one request may ask for.
pub const HOURS_MAX: i64 = 999;

/// The most extra hours RR.HH. may load at once.
pub const EXTRA_MAX: i64 = HOURS_MAX;

/// An hours request whose hours are missing, not a whole number, or
/// outside 1..=[`HOURS_MAX`].
pub const HOURS_INVALID: &str = "Poné las horas: un número entero de 1 a 999.";
/// Hours sent for a type that is requested in days.
pub const HOURS_NOT_FOR_DAYS: &str = "Ese tipo de licencia se pide en días.";
/// The hours bank is off: its type cannot be requested.
pub const BANK_OFF: &str = "La bolsa de horas no está activada en tu empresa.";
/// Approving an hours request the bank cannot pay for.
pub const NO_HOURS: &str = "No te alcanzan las horas de la bolsa.";
/// Extra hours that are missing, zero, negative or beyond
/// 1..=[`EXTRA_MAX`] hours (one decimal at most).
pub const EXTRA_INVALID: &str = "Poné las horas extra: un número mayor a 0, con hasta un decimal.";
/// Extra hours without their reason.
pub const REASON_REQUIRED: &str = "Poné el motivo de las horas extra.";
/// The longest reason of an extra-hours entry.
pub const REASON_MAX: usize = 200;
/// An extra-hours reason over [`REASON_MAX`] characters.
pub const REASON_TOO_LONG: &str = "El motivo puede tener hasta 200 caracteres.";
/// The person the extra hours are for is not (or no longer) one of the
/// company's.
pub const PERSON_UNKNOWN: &str = "Esa persona ya no existe. Volvé a cargar la página.";

/// One movement of a person's bank: what moved the balance, when and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoursMovement {
    /// The day it was written, in the company's zone.
    pub on: NaiveDate,
    /// Signed minutes: positive for extra hours and annulments, negative
    /// for approved requests.
    pub minutes: i64,
    pub reason: String,
}

/// A person's hours bank: the balance and its latest movements (newest
/// first).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoursBank {
    pub balance_minutes: i64,
    pub movements: Vec<HoursMovement>,
}

/// One movement of the company's list (the "Bolsa de horas" card of
/// Políticas): the same, with whom it was for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyHoursMovement {
    pub on: NaiveDate,
    pub person: String,
    pub minutes: i64,
    pub reason: String,
}

/// How many movements a bank shows.
pub const MOVEMENTS_MAX: i64 = 20;

/// The hours of an hours request: a whole number from 1 to [`HOURS_MAX`].
pub fn parse_hours(raw: &str) -> Result<i64, &'static str> {
    raw.trim()
        .parse::<i64>()
        .ok()
        .filter(|hours| (1..=HOURS_MAX).contains(hours))
        .ok_or(HOURS_INVALID)
}

/// The minutes of `hours` whole hours.
pub fn minutes_from_hours(hours: i64) -> i64 {
    hours.saturating_mul(60)
}

/// The minutes of extra hours typed with at most one decimal ("1",
/// "1,5", "0.5", surrounding spaces allowed), positive and up to
/// [`EXTRA_MAX`] hours. Only ASCII digits: no sign, and with a separator
/// (`,` or `.`) both parts are written and the decimal is one digit, so
/// "-0,5", "1,x", "1,", ",5" and "1,25" are refused.
pub fn parse_extra_minutes(raw: &str) -> Result<i64, &'static str> {
    let text = raw.trim();
    let (whole, fraction) = match text.split_once([',', '.']) {
        Some((whole, fraction)) if fraction.len() == 1 => (whole, fraction),
        Some(_) => return Err(EXTRA_INVALID),
        None => (text, "0"),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(fraction) {
        return Err(EXTRA_INVALID);
    }
    let whole: i64 = whole.parse().map_err(|_| EXTRA_INVALID)?;
    let fraction: i64 = fraction.parse().map_err(|_| EXTRA_INVALID)?;
    let tenths = whole
        .checked_mul(10)
        .and_then(|tenths| tenths.checked_add(fraction))
        .ok_or(EXTRA_INVALID)?;
    if tenths <= 0 || whole > EXTRA_MAX || tenths > EXTRA_MAX * 10 {
        return Err(EXTRA_INVALID);
    }
    Ok(tenths * 6)
}

/// `minutes` as hours with at most one decimal: "6 h", "1,5 h", "-1,5 h".
pub fn hours_text(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let minutes = minutes.unsigned_abs();
    // Rounded to the nearest tenth of an hour, half up.
    let tenths = (minutes * 10 + 30) / 60;
    if tenths.is_multiple_of(10) {
        format!("{sign}{whole} h", whole = tenths / 10)
    } else {
        format!(
            "{sign}{whole},{fraction} h",
            whole = tenths / 10,
            fraction = tenths.rem_euclid(10)
        )
    }
}

/// The reason of an extra-hours entry: trimmed, required, up to
/// [`REASON_MAX`] characters.
pub fn normalize_reason(raw: &str) -> Result<String, &'static str> {
    let reason = raw.trim();
    if reason.is_empty() {
        Err(REASON_REQUIRED)
    } else if reason.chars().count() > REASON_MAX {
        Err(REASON_TOO_LONG)
    } else {
        Ok(reason.to_owned())
    }
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        hours_text, normalize_reason, parse_extra_minutes, CompanyHoursMovement, HoursBank,
        HoursMovement, BANK_OFF, MOVEMENTS_MAX, NO_HOURS, PERSON_UNKNOWN,
    };
    use crate::auth::{AuthUser, Role};
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    /// The permission error of a caller without authority.
    const DENIED: &str = "No tenés permisos para esta acción.";

    /// Whether the company activated the hours bank; off without a row.
    pub async fn enabled(conn: &mut PgConnection, tenant_id: Uuid) -> Result<bool, ServerFnError> {
        let enabled: Option<bool> =
            sqlx::query_scalar("SELECT enabled FROM leave_hours_bank_policy WHERE tenant_id = $1")
                .bind(tenant_id)
                .fetch_optional(conn)
                .await?;
        Ok(enabled.unwrap_or(false))
    }

    /// The person's bank balance in minutes (0 without a row).
    pub async fn balance(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<i64, ServerFnError> {
        let balance: Option<i32> = sqlx::query_scalar(
            "SELECT balance_minutes FROM employee_hours_bank \
             WHERE tenant_id = $1 AND employee_id = $2",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .fetch_optional(conn)
        .await?;
        Ok(i64::from(balance.unwrap_or(0)))
    }

    /// The movement rows of one person (`one`) or of the whole company.
    /// Extra hours are positive entries; every request whose approval took
    /// minutes from the bank (`bank_minutes_consumed`, whatever its type
    /// says now) is a negative movement of exactly those minutes on its
    /// decision's day, and one that was annulled adds the same minutes back
    /// on the annulment's day. A request approved without a debit is no
    /// movement, so the list always adds up to the balance.
    fn movements_sql(one: bool) -> String {
        let (extra_filter, request_filter, zone, limit) = if one {
            (
                "AND e.employee_id = $2",
                "AND lr.employee_id = $2",
                "$3",
                "$4",
            )
        } else {
            ("", "", "$2", "$3")
        };
        format!(
            "SELECT (m.at AT TIME ZONE {zone})::date, m.person, m.minutes, m.reason FROM ( \
                 SELECT e.created_at AS at, \
                        (p.first_name || ' ' || p.last_name) AS person, \
                        e.minutes, e.reason \
                 FROM hours_extra_entries e \
                 JOIN employees p ON p.id = e.employee_id AND p.tenant_id = e.tenant_id \
                 WHERE e.tenant_id = $1 {extra_filter} \
                 UNION ALL \
                 SELECT lr.decided_at, \
                        (p.first_name || ' ' || p.last_name), -lr.bank_minutes_consumed, \
                        COALESCE(NULLIF(btrim(lr.reason), ''), lt.name) \
                 FROM leave_requests lr \
                 JOIN leave_types lt \
                   ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
                 JOIN employees p ON p.id = lr.employee_id AND p.tenant_id = lr.tenant_id \
                 WHERE lr.tenant_id = $1 {request_filter} \
                   AND lr.status IN ('approved', 'annulled') \
                   AND lr.bank_minutes_consumed IS NOT NULL AND lr.decided_at IS NOT NULL \
                 UNION ALL \
                 SELECT lr.annulled_at, \
                        (p.first_name || ' ' || p.last_name), lr.bank_minutes_consumed, \
                        'Anulación: ' || COALESCE(NULLIF(btrim(lr.annulment_reason), ''), lt.name) \
                 FROM leave_requests lr \
                 JOIN leave_types lt \
                   ON lt.id = lr.leave_type_id AND lt.tenant_id = lr.tenant_id \
                 JOIN employees p ON p.id = lr.employee_id AND p.tenant_id = lr.tenant_id \
                 WHERE lr.tenant_id = $1 {request_filter} \
                   AND lr.status = 'annulled' \
                   AND lr.bank_minutes_consumed IS NOT NULL AND lr.annulled_at IS NOT NULL \
             ) m \
             ORDER BY m.at DESC, m.reason ASC \
             LIMIT {limit}"
        )
    }

    /// The last [`MOVEMENTS_MAX`] movements of one person, newest first.
    pub async fn movements(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        zone: &str,
    ) -> Result<Vec<HoursMovement>, ServerFnError> {
        type Row = (NaiveDate, String, i32, String);
        let rows: Vec<Row> = sqlx::query_as(&movements_sql(true))
            .bind(tenant_id)
            .bind(employee_id)
            .bind(zone)
            .bind(MOVEMENTS_MAX)
            .fetch_all(conn)
            .await?;
        Ok(rows
            .into_iter()
            .map(|(on, _, minutes, reason)| HoursMovement {
                on,
                minutes: i64::from(minutes),
                reason,
            })
            .collect())
    }

    /// The person's bank with its latest movements.
    pub async fn bank(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        zone: &str,
    ) -> Result<HoursBank, ServerFnError> {
        Ok(HoursBank {
            balance_minutes: balance(&mut *conn, tenant_id, employee_id).await?,
            movements: movements(conn, tenant_id, employee_id, zone).await?,
        })
    }

    /// The company's last [`MOVEMENTS_MAX`] movements, newest first.
    pub async fn company_movements(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        zone: &str,
    ) -> Result<Vec<CompanyHoursMovement>, ServerFnError> {
        type Row = (NaiveDate, String, i32, String);
        let rows: Vec<Row> = sqlx::query_as(&movements_sql(false))
            .bind(tenant_id)
            .bind(zone)
            .bind(MOVEMENTS_MAX)
            .fetch_all(conn)
            .await?;
        Ok(rows
            .into_iter()
            .map(|(on, person, minutes, reason)| CompanyHoursMovement {
                on,
                person,
                minutes: i64::from(minutes),
                reason,
            })
            .collect())
    }

    /// Takes `minutes` from the person's bank for the approval of request
    /// `request_id`, under the lock the caller already holds
    /// ([`crate::leaves::ssr::lock_balance`] with `"hours"`), and records
    /// them on the request (`bank_minutes_consumed`), which is what its
    /// annulment returns. The bank is off, or it does not have them,
    /// refuses with [`NO_HOURS`].
    pub async fn consume(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        request_id: Uuid,
        minutes: i64,
    ) -> Result<(), ServerFnError> {
        if !enabled(&mut *conn, tenant_id).await? {
            return Err(ServerFnError::new(BANK_OFF));
        }
        let current: Option<i32> = sqlx::query_scalar(
            "SELECT balance_minutes FROM employee_hours_bank \
             WHERE tenant_id = $1 AND employee_id = $2 FOR UPDATE",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some(current) = current else {
            return Err(ServerFnError::new(NO_HOURS));
        };
        if i64::from(current) < minutes {
            return Err(ServerFnError::new(NO_HOURS));
        }
        let minutes = i32::try_from(minutes).unwrap_or(i32::MAX);
        sqlx::query(
            "UPDATE employee_hours_bank SET balance_minutes = balance_minutes - $3 \
             WHERE tenant_id = $1 AND employee_id = $2",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(minutes)
        .execute(&mut *conn)
        .await?;
        sqlx::query(
            "UPDATE leave_requests SET bank_minutes_consumed = $3 \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(request_id)
        .bind(tenant_id)
        .bind(minutes)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// Returns `minutes` to the person's bank (extra hours, or what an
    /// annulled request's approval took), whatever the company's switch
    /// says now.
    pub async fn refund(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        minutes: i64,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "INSERT INTO employee_hours_bank (tenant_id, employee_id, balance_minutes) \
             VALUES ($1, $2, $3) \
             ON CONFLICT (tenant_id, employee_id) \
             DO UPDATE SET balance_minutes = employee_hours_bank.balance_minutes + $3",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(i32::try_from(minutes).unwrap_or(i32::MAX))
        .execute(conn)
        .await?;
        Ok(())
    }

    /// RR.HH. loads `hours` extra for the person `employee_raw`, with its
    /// `reason`: admin only, the person of the caller's company, under the
    /// company's policy lock and the person's hours lock, and logged in
    /// the same transaction.
    pub async fn add_extra(
        pool: &PgPool,
        user: &AuthUser,
        employee_raw: &str,
        hours_raw: &str,
        reason_raw: &str,
    ) -> Result<(), ServerFnError> {
        if user.role != Role::Admin {
            return Err(ServerFnError::new(DENIED));
        }
        let employee_id =
            Uuid::parse_str(employee_raw.trim()).map_err(|_| ServerFnError::new(PERSON_UNKNOWN))?;
        let minutes = parse_extra_minutes(hours_raw).map_err(ServerFnError::new)?;
        let reason = normalize_reason(reason_raw).map_err(ServerFnError::new)?;
        let mut tx = pool.begin().await?;
        crate::leaves::policy_store::lock_policy(&mut tx, user.tenant_id).await?;
        crate::leaves::ssr::lock_balance(&mut tx, "hours", user.tenant_id, employee_id).await?;
        let name: Option<String> = sqlx::query_scalar(
            "SELECT first_name || ' ' || last_name FROM employees \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(employee_id)
        .bind(user.tenant_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(name) = name else {
            return Err(ServerFnError::new(PERSON_UNKNOWN));
        };
        sqlx::query(
            "INSERT INTO hours_extra_entries \
                 (tenant_id, employee_id, minutes, reason, created_by) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(user.tenant_id)
        .bind(employee_id)
        .bind(i32::try_from(minutes).unwrap_or(i32::MAX))
        .bind(&reason)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
        refund(&mut tx, user.tenant_id, employee_id, minutes).await?;
        let field = format!("hours_extra:{name}");
        let value = format!("{} — {reason}", hours_text(minutes));
        crate::vacaciones::admin::policies::save::log_one(&mut tx, user, &field, "", &value)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Turns the company's hours bank on or off, under the policy lock,
    /// logging the change when it happens.
    pub async fn set_enabled(
        pool: &PgPool,
        user: &AuthUser,
        enabled_wanted: bool,
    ) -> Result<(), ServerFnError> {
        if user.role != Role::Admin {
            return Err(ServerFnError::new(DENIED));
        }
        let mut tx = pool.begin().await?;
        crate::leaves::policy_store::lock_policy(&mut tx, user.tenant_id).await?;
        let old = enabled(&mut tx, user.tenant_id).await?;
        if old == enabled_wanted {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO leave_hours_bank_policy (tenant_id, enabled) VALUES ($1, $2) \
             ON CONFLICT (tenant_id) DO UPDATE SET enabled = $2",
        )
        .bind(user.tenant_id)
        .bind(enabled_wanted)
        .execute(&mut *tx)
        .await?;
        let code = |on: bool| if on { "on" } else { "off" };
        crate::vacaciones::admin::policies::save::log_one(
            &mut tx,
            user,
            "hours_bank",
            code(old),
            code(enabled_wanted),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_are_whole_and_bounded() {
        assert_eq!(parse_hours("6"), Ok(6));
        assert_eq!(parse_hours(" 999 "), Ok(999));
        for bad in ["", "0", "1000", "-1", "6,5", "seis"] {
            assert_eq!(parse_hours(bad), Err(HOURS_INVALID), "{bad:?}");
        }
    }

    #[test]
    fn extra_hours_take_one_decimal_and_are_positive() {
        assert_eq!(parse_extra_minutes("1"), Ok(60));
        assert_eq!(parse_extra_minutes("1,5"), Ok(90));
        assert_eq!(parse_extra_minutes("0.5"), Ok(30));
        assert_eq!(parse_extra_minutes("2,25"), Err(EXTRA_INVALID));
        for bad in ["", "0", "0,0", "-1", "1000", "x"] {
            assert_eq!(parse_extra_minutes(bad), Err(EXTRA_INVALID), "{bad:?}");
        }
    }

    #[test]
    fn extra_hours_are_digits_with_one_optional_decimal_and_no_sign() {
        for (raw, minutes) in [
            ("1", 60),
            ("1,5", 90),
            ("1.5", 90),
            ("0,5", 30),
            ("  2,5 ", 150),
            ("999", 999 * 60),
            ("999,0", 999 * 60),
        ] {
            assert_eq!(parse_extra_minutes(raw), Ok(minutes), "{raw:?}");
        }
        // No sign, nothing but digits in either part, one decimal digit at
        // most, and both parts written when there is a separator.
        for raw in [
            "-0,5", "+1", "-1", "1,x", "x,5", "1,-5", "1,+5", "1,25", "1,", ",5", ",", "1,5,5",
            "1.5.5", "1 ,5", "1, 5", "1e2", "１", "999,1", "1000",
        ] {
            assert_eq!(parse_extra_minutes(raw), Err(EXTRA_INVALID), "{raw:?}");
        }
    }

    #[test]
    fn minutes_read_as_hours_with_one_decimal() {
        assert_eq!(hours_text(0), "0 h");
        assert_eq!(hours_text(60), "1 h");
        assert_eq!(hours_text(6 * 60), "6 h");
        assert_eq!(hours_text(90), "1,5 h");
        assert_eq!(hours_text(30), "0,5 h");
        assert_eq!(hours_text(-90), "-1,5 h");
        assert_eq!(hours_text(100), "1,7 h");
        assert_eq!(hours_text(23 * 60 + 59), "24 h");
    }

    #[test]
    fn reasons_are_trimmed_required_and_capped() {
        assert_eq!(
            normalize_reason("  Horas extra \n"),
            Ok("Horas extra".into())
        );
        assert_eq!(normalize_reason("   "), Err(REASON_REQUIRED));
        let long = "á".repeat(REASON_MAX);
        assert_eq!(normalize_reason(&long), Ok(long.clone()));
        assert_eq!(normalize_reason(&format!("{long}a")), Err(REASON_TOO_LONG));
    }
}

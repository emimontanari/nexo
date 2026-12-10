//! The own cap of a leave type (S4 of `odd/tasks/licencias-referencia.md`):
//! an amount per cycle in the type's unit (days, or hours for an hours
//! type) with the level of the request rules ([`RuleLevel`]): "No aplica"
//! (no cap), "Avisa" or "Impide pedir". A capped type has its own balance
//! in each cycle (the vacation period of the request's start, whole, as
//! the vacation engine counts): the cap minus its approved and pending
//! requests. At "Impide pedir", asking beyond it ([`ssr::check_request`])
//! and approving beyond it ([`ssr::check_approval`], under the person's
//! balance lock) are refused with [`exceeded`]; cancelling, rejecting and
//! annulling free it, as only pending and approved requests count.
//! "Vacaciones" keeps the law's engine and "Bolsa de horas" its bank: they
//! never carry one ([`may_cap`]).

use super::rules::{Choice, RuleLevel};

/// The most a cap can be, in days.
pub const CAP_DAYS_MAX: i64 = 365;
/// The most a cap can be, in hours.
pub const CAP_HOURS_MAX: i64 = 999;

/// A level without its amount, or an amount outside 1..=365 days (999
/// hours).
pub const CAP_INVALID: &str =
    "Poné el tope: un número entero de 1 a 365 días (o de 1 a 999 horas).";
/// A cap asked for "Vacaciones" or "Bolsa de horas".
pub const CAP_NOT_HERE: &str =
    "Vacaciones se rige por la ley y la Bolsa de horas por su saldo: no llevan tope propio.";

/// Whether a type with catalog code `code` may carry a cap.
pub fn may_cap(code: &str) -> bool {
    code != "vacaciones" && code != super::hours::BANK_CODE
}

/// The level of a stored code; anything unknown reads as "No aplica".
pub fn level(code: &str) -> RuleLevel {
    RuleLevel::parse(code).unwrap_or(RuleLevel::Off)
}

/// What is left, in the type's unit: "1 día", "0 días", "2 h".
pub fn left_text(left: i64, hours: bool) -> String {
    if hours {
        super::hours::hours_text(super::hours::minutes_from_hours(left))
    } else {
        format!("{left} {}", if left == 1 { "día" } else { "días" })
    }
}

/// The refusal of a request beyond the cap of type `name`, with what is
/// `left` of it in the cycle (in its unit).
pub fn exceeded(name: &str, left: i64, hours: bool) -> String {
    format!(
        "Saldo insuficiente: la solicitud supera el tope de {name}. Quedan {} en el ciclo.",
        left_text(left.max(0), hours)
    )
}

/// The cap amount typed in the editor, for a type in `hours` or days:
/// a whole number from 1 to [`CAP_DAYS_MAX`] days or [`CAP_HOURS_MAX`]
/// hours.
pub fn parse_amount(raw: &str, hours: bool) -> Result<i64, &'static str> {
    let max = if hours { CAP_HOURS_MAX } else { CAP_DAYS_MAX };
    raw.trim()
        .parse::<i64>()
        .ok()
        .filter(|amount| (1..=max).contains(amount))
        .ok_or(CAP_INVALID)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{exceeded, level};
    use crate::leaves::rules::RuleLevel;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgConnection;
    use uuid::Uuid;

    /// A type's cap as stored.
    #[derive(Clone, Debug)]
    pub struct Cap {
        pub type_id: Uuid,
        pub name: String,
        /// In the type's unit.
        pub amount: i64,
        pub hours: bool,
        pub blocks: bool,
    }

    /// The cap of type `type_id` of `tenant_id`, while it is on.
    pub async fn of_type(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        type_id: Uuid,
    ) -> Result<Option<Cap>, ServerFnError> {
        let row: Option<(String, String, Option<i32>, String)> = sqlx::query_as(
            "SELECT name, cap_level, cap_amount, unit FROM leave_types \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(type_id)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?;
        Ok(row.and_then(|(name, cap_level, amount, unit)| {
            let on = level(&cap_level);
            (on != RuleLevel::Off).then_some(())?;
            Some(Cap {
                type_id,
                name,
                amount: i64::from(amount?),
                hours: unit == crate::leaves::hours::UNIT_HOURS,
                blocks: on == RuleLevel::Block,
            })
        }))
    }

    /// What `employee_id`'s requests of the type with `statuses` take of
    /// the cycle of `start` (under the company's policy), in the type's
    /// unit.
    async fn taken(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        cap: &Cap,
        start: NaiveDate,
        statuses: &[&str],
    ) -> Result<i64, ServerFnError> {
        let policy = crate::leaves::policy_store::policy_for(&mut *conn, tenant_id).await?;
        let (from, to) = policy.period_bounds(policy.period_of(start));
        let statuses: Vec<String> = statuses.iter().map(|s| (*s).to_owned()).collect();
        let taken: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE WHEN $6 THEN COALESCE(hours, 0) \
                                      ELSE end_date - start_date + 1 END), 0)::bigint \
             FROM leave_requests \
             WHERE tenant_id = $1 AND employee_id = $2 AND leave_type_id = $3 \
               AND start_date BETWEEN $4 AND $5 AND status = ANY($7)",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(cap.type_id)
        .bind(from)
        .bind(to)
        .bind(cap.hours)
        .bind(&statuses)
        .fetch_one(conn)
        .await?;
        Ok(taken)
    }

    /// Refuses a new request of `amount` (days or hours) from `start`
    /// that does not fit what is left of a blocking cap: its approved and
    /// pending requests of the cycle count. The caller holds the person's
    /// balance lock.
    pub async fn check_request(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        cap: &Cap,
        start: NaiveDate,
        amount: i64,
    ) -> Result<(), ServerFnError> {
        if !cap.blocks {
            return Ok(());
        }
        let taken = taken(
            conn,
            tenant_id,
            employee_id,
            cap,
            start,
            &["approved", "pending"],
        )
        .await?;
        let left = cap.amount - taken;
        if amount > left {
            return Err(ServerFnError::new(exceeded(&cap.name, left, cap.hours)));
        }
        Ok(())
    }

    /// Refuses an approval, already written, of `amount` from `start` that
    /// leaves the approved requests of the cycle beyond a blocking cap;
    /// what is left is said as it was before it. The caller holds the
    /// person's balance lock and rolls back on a refusal.
    pub async fn check_approval(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        cap: &Cap,
        start: NaiveDate,
        amount: i64,
    ) -> Result<(), ServerFnError> {
        if !cap.blocks {
            return Ok(());
        }
        let approved = taken(conn, tenant_id, employee_id, cap, start, &["approved"]).await?;
        if approved > cap.amount {
            let left = cap.amount - (approved - amount);
            return Err(ServerFnError::new(exceeded(&cap.name, left, cap.hours)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_name_the_type_and_what_is_left() {
        assert_eq!(
            exceeded("Día de Cumpleaños", 1, false),
            "Saldo insuficiente: la solicitud supera el tope de Día de Cumpleaños. \
             Quedan 1 día en el ciclo."
        );
        assert_eq!(
            exceeded("Trámites", 2, true),
            "Saldo insuficiente: la solicitud supera el tope de Trámites. Quedan 2 h en el ciclo."
        );
        assert_eq!(
            exceeded("Días de estudio", -3, false),
            "Saldo insuficiente: la solicitud supera el tope de Días de estudio. \
             Quedan 0 días en el ciclo."
        );
    }

    #[test]
    fn amounts_are_whole_and_bounded_by_unit() {
        assert_eq!(parse_amount(" 9 ", false), Ok(9));
        assert_eq!(parse_amount("365", false), Ok(365));
        assert_eq!(parse_amount("366", false), Err(CAP_INVALID));
        assert_eq!(parse_amount("999", true), Ok(999));
        for bad in ["", "0", "-1", "1,5", "nueve"] {
            assert_eq!(parse_amount(bad, false), Err(CAP_INVALID), "{bad:?}");
        }
        assert!(!may_cap("vacaciones") && !may_cap("bolsa_horas") && may_cap("estudio"));
    }
}

//! Balance data that only "Mis vacaciones" serves: one balance per leave
//! type of the tenant. Read-only and scoped to the session's tenant; the
//! balance rules stay those of [`crate::leaves::ssr`].

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The balance of one leave type of the tenant for the signed-in employee.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveBalance {
    /// Catalog code (what a request sends).
    pub code: String,
    /// Visible name.
    pub name: String,
    /// Slug of the type's line icon ([`super::admin::icons::LEAVE_ICONS`]).
    pub icon: String,
    /// The type is archived: its card stays (the person used it in the
    /// period) but it is not offered for new requests (S3).
    pub archived: bool,
    /// The type's own `leave_types.deducts_balance`: it deducts from the
    /// period's balance, so the card shows what is left and a request of
    /// it gets the legal warnings (S5), exactly as the approver's detail
    /// decides them. Types that do not (e.g. Enfermedad) show what was
    /// used.
    pub deducts_balance: bool,
    /// `days` or `hours` (S2 of `odd/tasks/licencias-referencia.md`).
    #[serde(default)]
    pub unit: String,
    /// Hours types: approved hours of the period, in minutes.
    #[serde(default)]
    pub used_minutes: i64,
    /// Hours types: pending hours of the period, in minutes.
    #[serde(default)]
    pub pending_minutes: i64,
    /// The "Bolsa de horas" card's balance, in minutes, when the company
    /// enabled the bank (S3).
    #[serde(default)]
    pub bank_minutes: Option<i64>,
    /// The period's balance, shared by every deducting type
    /// ([`crate::leaves::LeaveSummary`]): days by seniority or by hand,
    /// days carried from the previous period, and their sum.
    pub base_days: i64,
    pub carried_days: i64,
    pub total_days: i64,
    /// Types with a balance ("Disponible" on the card). A deducting type:
    /// the total minus the approved days of every deducting type charged
    /// to the period, pending ones not subtracted. A day type with its own
    /// cap (S4): the cap minus its approved and pending days of the cycle.
    pub remaining_days: Option<i64>,
    /// Of the remaining days, those still carried from earlier periods,
    /// and whether some come from before the previous one.
    pub carried_left_days: i64,
    pub carried_older: bool,
    /// Approved days of this type whose start falls in the period.
    pub used_days: i64,
    /// Pending days of this type whose start falls in the period.
    pub pending_days: i64,
    /// RR.HH.'s summary of the type's rule or law (S7), when it has one.
    #[serde(default)]
    pub policy_description: Option<String>,
    /// The type's own cap per cycle, in its unit (days, or hours for an
    /// hours type), while it is on (S4 of `odd/tasks/licencias-referencia.md`).
    /// A capped day type's `remaining_days` is what is left of it: the cap
    /// minus the approved and the pending days of the cycle.
    #[serde(default)]
    pub cap: Option<i64>,
    /// The cap is at "Impide pedir": asking beyond it is refused.
    #[serde(default)]
    pub cap_blocks: bool,
}

/// Every balance card of the page, for one vacation period.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyBalances {
    /// The period the balances count (the one in force on the server's
    /// date) and its last day.
    pub period: i32,
    pub period_end: NaiveDate,
    /// The period's first day (S7: the cycle of every type, as the
    /// engine counts them); `None` when the payload is not one person's.
    #[serde(default)]
    pub period_start: Option<NaiveDate>,
    /// The next period's vacation balance as the engine computes it with
    /// the requests known today (S7: "Saldo proyectado"); only in one
    /// person's payload.
    #[serde(default)]
    pub projected: Option<crate::leaves::LeaveSummary>,
    /// One per visible leave type of the tenant (archived ones only when
    /// used in the period), in the order RR.HH. chose (S5 of
    /// `odd/tasks/licencias-referencia.md`).
    pub balances: Vec<LeaveBalance>,
    /// The request drawer's warnings (S5): the company's thresholds and
    /// today in the company's zone, as the server sees it.
    pub warning_rules: crate::leaves::warnings::WarningRules,
    /// Who decides this person's requests now (S8 of
    /// `odd/tasks/vacaciones-cierre.md`), as the drawer says it: "Lo aprueba
    /// <nombre>", with "(hasta el d/m)" while a substitute is in force.
    /// `None` when the payload is not about one person's own drawer.
    #[serde(default)]
    pub approver: Option<String>,
    /// The person's hours bank (balance and latest movements), when the
    /// company enabled it (S3).
    #[serde(default)]
    pub hours_bank: Option<crate::leaves::hours::HoursBank>,
}

/// The signed-in employee's balance for each leave type of their tenant.
#[server]
pub async fn my_leave_balances() -> Result<MyBalances, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::leaves::ssr as leaves;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::LeaveRequestOwn)?;
    let result = async {
        let pool = pool().await?;
        let employee_id = leaves::linked_employee_id(&user)?;
        let period = leaves::current_period(&pool, user.tenant_id).await?;
        ssr::balances(&pool, user.tenant_id, employee_id, period).await
    };
    crate::leaves::failures::logged("my_leave_balances", user.tenant_id, result.await)
}

/// The balances of `employee_id` (empty or their own id: the viewer) for
/// vacation period `period`, for the request drawer's estimate when the
/// chosen start date falls in a period other than the one in force.
/// Someone else's only for whoever may request on their behalf (their
/// leader, or an admin). The period travels as text and is validated
/// here: a malformed one gets the same error as one out of range.
#[server]
pub async fn leave_balances_in_period(
    employee_id: String,
    period: String,
) -> Result<MyBalances, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    // One's own balances (`vacaciones.solicitar`) or someone else's
    // (`vacaciones.solicitar_por_otro`): checked by
    // [`ssr::balances_in_period`] with the grants.
    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::balances_in_period(&pool, &user, &employee_id, &period).await
    };
    crate::leaves::failures::logged("leave_balances_in_period", user.tenant_id, result.await)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use std::collections::HashMap;

    use super::{LeaveBalance, MyBalances};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The balances of `employee_id` in `tenant_id` for vacation period
    /// `period` ([`balances_of`]).
    pub async fn balances(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        period: i32,
    ) -> Result<MyBalances, ServerFnError> {
        let mut all = balances_of(pool, tenant_id, &[employee_id], period).await?;
        let mut data = all
            .remove(&employee_id)
            .ok_or_else(|| ServerFnError::new("Saldo no disponible."))?;
        data.approver = Some(
            crate::leaves::approver::ssr::resolve_at(pool, tenant_id, employee_id)
                .await?
                .label(),
        );
        let mut conn = pool.acquire().await?;
        data.projected = Some(
            crate::leaves::balance::period_summary(&mut conn, tenant_id, employee_id, period + 1)
                .await?,
        );
        if crate::leaves::hours::ssr::enabled(&mut conn, tenant_id).await? {
            let zone = crate::leaves::clock::time_zone_in(&mut conn, tenant_id).await?;
            data.hours_bank = Some(
                crate::leaves::hours::ssr::bank(&mut conn, tenant_id, employee_id, &zone).await?,
            );
        }
        Ok(data)
    }

    /// [`super::leave_balances_in_period`] for `user`.
    pub async fn balances_in_period(
        pool: &PgPool,
        user: &crate::auth::AuthUser,
        employee_id: &str,
        period: &str,
    ) -> Result<MyBalances, ServerFnError> {
        use crate::permissions::{ssr::resolve, Permission};

        let grants = resolve(pool, user).await?;
        // Their own id, sent explicitly, is asking for oneself.
        let own = Uuid::parse_str(employee_id.trim()).is_ok_and(|id| Some(id) == user.employee_id);
        let target = if employee_id.trim().is_empty() || own {
            grants.check_own(Permission::LeaveRequestOwn)?;
            crate::leaves::ssr::linked_employee_id(user)?
        } else {
            // The scope of a request on someone's behalf
            // (`vacaciones.solicitar_por_otro`): a leader's active reports,
            // or anyone active for an admin.
            let denied = || ServerFnError::new("No tenés permisos para esta acción.");
            grants.check(Permission::LeaveOnBehalf)?;
            let id = Uuid::parse_str(employee_id.trim()).map_err(|_| denied())?;
            let scope = grants.people(Permission::LeaveOnBehalf);
            let people =
                crate::vacaciones::team::ssr::people_in(pool, user.tenant_id, scope).await?;
            if !people.iter().any(|person| person.0 == id) {
                return Err(denied());
            }
            id
        };
        let current = crate::leaves::ssr::current_period(pool, user.tenant_id).await?;
        let Some(period) = period
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|period| (current - 50..=current + 50).contains(period))
        else {
            return Err(ServerFnError::new("Período inválido."));
        };
        balances(pool, user.tenant_id, target, period).await
    }

    /// The balances of each of `employee_ids` in `tenant_id` for vacation
    /// period `period`, in a fixed number of queries whatever their
    /// count: one per visible type of the tenant's catalog, in RR.HH.'s
    /// order (S5 of `licencias-referencia`; without a position after the
    /// rest, by name), except archived types the person has no request of
    /// (any status) starting in the period. The remaining days of
    /// deducting types are the period summary's ([`crate::leaves::balance`]:
    /// base plus carry-over minus approved, pending not subtracted); those
    /// of a type with its own cap, the cap minus its approved and pending
    /// days (S4); the per-type
    /// days count only rows of the tenant typed with its own catalog, by
    /// the period of their start date.
    pub async fn balances_of(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_ids: &[Uuid],
        period: i32,
    ) -> Result<HashMap<Uuid, MyBalances>, ServerFnError> {
        let mut conn = pool.acquire().await?;
        // The company's policy, read once for everyone.
        let policy = crate::leaves::policy_store::policy_for(&mut conn, tenant_id).await?;
        let summaries = crate::leaves::balance::summaries_under(
            &mut conn,
            &policy,
            tenant_id,
            employee_ids,
            period,
        )
        .await?;
        let (start, end) = policy.period_bounds(period);
        let warning_rules =
            crate::leaves::blocked::ssr::warning_rules(&mut conn, tenant_id, policy.advice).await?;
        // S3 of `licencias-referencia`: with the hours bank off, its type
        // is not offered at all (neither its card nor its option).
        let bank_on = crate::leaves::hours::ssr::enabled(&mut conn, tenant_id).await?;
        type Row = (
            Uuid,
            String,
            String,
            String,
            bool,
            bool,
            String,
            i64,
            i64,
            i64,
            i64,
            Option<String>,
            Option<i64>,
            bool,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT e.id, lt.code, lt.name, lt.icon, lt.archived_at IS NOT NULL, \
                    lt.deducts_balance, lt.unit, \
                    COALESCE(SUM(lr.end_date - lr.start_date + 1) \
                             FILTER (WHERE lr.status = 'approved'), 0)::bigint, \
                    COALESCE(SUM(lr.end_date - lr.start_date + 1) \
                             FILTER (WHERE lr.status = 'pending'), 0)::bigint, \
                    COALESCE(SUM(lr.hours * 60) \
                             FILTER (WHERE lr.status = 'approved' \
                                       AND lr.hours IS NOT NULL), 0)::bigint, \
                    COALESCE(SUM(lr.hours * 60) \
                             FILTER (WHERE lr.status = 'pending' \
                                       AND lr.hours IS NOT NULL), 0)::bigint, \
                    lt.policy_description, \
                    (CASE WHEN lt.cap_level <> 'off' THEN lt.cap_amount END)::bigint, \
                    lt.cap_level = 'block' \
             FROM unnest($2::uuid[]) AS e(id) \
             CROSS JOIN leave_types lt \
             LEFT JOIN leave_requests lr \
               ON lr.leave_type_id = lt.id AND lr.tenant_id = lt.tenant_id \
              AND lr.employee_id = e.id AND lr.start_date BETWEEN $3 AND $4 \
             WHERE lt.tenant_id = $1 AND (lt.code <> $5 OR $6) AND lt.visible \
             GROUP BY e.id, lt.id \
             HAVING lt.archived_at IS NULL OR COUNT(lr.id) > 0 \
             ORDER BY e.id, lt.position NULLS LAST, lt.name",
        )
        .bind(tenant_id)
        .bind(employee_ids)
        .bind(start)
        .bind(end)
        .bind(crate::leaves::hours::BANK_CODE)
        .bind(bank_on)
        .fetch_all(&mut *conn)
        .await?;
        // The bank of every person asked about, once (none when it is off).
        let mut banks: HashMap<Uuid, i64> = HashMap::new();
        if bank_on {
            let balances: Vec<(Uuid, i32)> = sqlx::query_as(
                "SELECT employee_id, balance_minutes FROM employee_hours_bank \
                 WHERE tenant_id = $1 AND employee_id = ANY($2)",
            )
            .bind(tenant_id)
            .bind(employee_ids)
            .fetch_all(&mut *conn)
            .await?;
            banks.extend(
                balances
                    .into_iter()
                    .map(|(id, minutes)| (id, i64::from(minutes))),
            );
        }
        let mut all: HashMap<Uuid, MyBalances> = summaries
            .iter()
            .map(|(id, summary)| {
                let empty = MyBalances {
                    period: summary.period,
                    period_end: summary.period_end,
                    period_start: Some(start),
                    projected: None,
                    balances: Vec::new(),
                    warning_rules: warning_rules.clone(),
                    approver: None,
                    hours_bank: None,
                };
                (*id, empty)
            })
            .collect();
        for (
            id,
            code,
            name,
            icon,
            archived,
            deducts_balance,
            unit,
            used_days,
            pending_days,
            used_minutes,
            pending_minutes,
            policy_description,
            cap,
            cap_blocks,
        ) in rows
        {
            let (Some(summary), Some(mine)) = (summaries.get(&id), all.get_mut(&id)) else {
                continue;
            };
            let bank_minutes = (bank_on && code == crate::leaves::hours::BANK_CODE)
                .then(|| banks.get(&id).copied().unwrap_or(0));
            // S4: a capped day type's own balance: the cap minus the
            // approved and the pending days of the cycle.
            let remaining_days = match cap.filter(|_| unit != crate::leaves::hours::UNIT_HOURS) {
                Some(cap) => Some((cap - used_days - pending_days).max(0)),
                None => deducts_balance.then_some(summary.remaining_days),
            };
            mine.balances.push(LeaveBalance {
                code,
                name,
                icon,
                archived,
                deducts_balance,
                unit,
                used_minutes,
                pending_minutes,
                bank_minutes,
                base_days: summary.base_days,
                carried_days: summary.carried_days,
                total_days: summary.total_days,
                remaining_days,
                carried_left_days: summary.carried_left_days,
                carried_older: summary.carried_older,
                used_days,
                pending_days,
                policy_description,
                cap,
                cap_blocks,
            });
        }
        Ok(all)
    }
}

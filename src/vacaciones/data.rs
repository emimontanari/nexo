//! Balance data that only "Mis vacaciones" serves: one balance per leave
//! type of the tenant. Read-only and scoped to the session's tenant; the
//! balance rules stay those of [`crate::leaves::ssr`].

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
    /// The type is archived: its card stays (the person used it this
    /// year) but it is not offered for new requests (S3).
    pub archived: bool,
    /// The type deducts from the yearly balance: the card shows what is
    /// available. Uncapped types (e.g. Enfermedad) show what was used.
    pub capped: bool,
    /// Days of the yearly balance (shared by every capped type).
    pub entitlement_days: i64,
    /// Capped types only: entitlement minus the approved days of every
    /// capped type this year. Pending requests are not subtracted.
    pub available_days: Option<i64>,
    /// Approved days of this type whose start falls in the year.
    pub used_days: i64,
    /// Pending days of this type whose start falls in the year.
    pub pending_days: i64,
}

/// Every balance card of the page, for one year.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyBalances {
    /// The year the balances count (the server's current year).
    pub year: i32,
    /// One per leave type of the tenant (archived ones only when used this
    /// year): capped types first, then by name.
    pub balances: Vec<LeaveBalance>,
}

/// The signed-in employee's balance for each leave type of their tenant.
#[server]
pub async fn my_leave_balances() -> Result<MyBalances, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::leaves::ssr as leaves;

    let user = require_user().await?;
    let pool = pool().await?;
    let employee_id = leaves::linked_employee_id(&user)?;
    ssr::balances(&pool, user.tenant_id, employee_id, leaves::current_year()).await
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{LeaveBalance, MyBalances};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The balances of `employee_id` in `tenant_id` for `year`: one per
    /// type of the tenant's catalog (capped first, then by name), except
    /// archived types the person has no request of (any status) starting
    /// in `year`. The
    /// available days of capped types are the yearly summary's remaining
    /// days ([`crate::leaves::ssr::summary`]: entitlement minus approved,
    /// pending not subtracted); the per-type days count only rows of the
    /// tenant typed with its own catalog, by start year.
    pub async fn balances(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        year: i32,
    ) -> Result<MyBalances, ServerFnError> {
        let summary = crate::leaves::ssr::summary(pool, tenant_id, employee_id, year).await?;
        type Row = (String, String, String, bool, bool, i64, i64);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT lt.code, lt.name, lt.icon, lt.archived_at IS NOT NULL, lt.deducts_balance, \
                    COALESCE(SUM(lr.end_date - lr.start_date + 1) \
                             FILTER (WHERE lr.status = 'approved'), 0)::bigint, \
                    COALESCE(SUM(lr.end_date - lr.start_date + 1) \
                             FILTER (WHERE lr.status = 'pending'), 0)::bigint \
             FROM leave_types lt \
             LEFT JOIN leave_requests lr \
               ON lr.leave_type_id = lt.id AND lr.tenant_id = lt.tenant_id \
              AND lr.employee_id = $2 AND EXTRACT(YEAR FROM lr.start_date) = $3 \
             WHERE lt.tenant_id = $1 \
             GROUP BY lt.id \
             HAVING lt.archived_at IS NULL OR COUNT(lr.id) > 0 \
             ORDER BY lt.deducts_balance DESC, lt.name",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(year)
        .fetch_all(pool)
        .await?;
        let balances = rows
            .into_iter()
            .map(
                |(code, name, icon, archived, capped, used_days, pending_days)| LeaveBalance {
                    code,
                    name,
                    icon,
                    archived,
                    capped,
                    entitlement_days: summary.entitlement_days,
                    available_days: capped.then_some(summary.remaining_days),
                    used_days,
                    pending_days,
                },
            )
            .collect();
        Ok(MyBalances { year, balances })
    }
}

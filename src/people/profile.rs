//! The public profile of a person (T3 of `odd/tasks/personas.md`, issue
//! #95; S2, S6 and S11): what a colleague sees of somebody of their own
//! company, read-only.
//!
//! Whoever reads the directory (`usuarios.ver_directorio`) reads the
//! profile of any active legajo of their company ([`person_profile`]),
//! and only the public projection of S6 ([`PublicProfile`]): the name, the
//! position, the área, the direct manager while active, the sede, the
//! e-mail, the hire date with the seniority (in the company's day, worded
//! like the console's profile) and the birthday as day and month (S11: no
//! one may hide it). The year of birth, the phone, the status and anything
//! of the account never leave the database.
//!
//! An unknown id, a malformed one, somebody of another company and an
//! inactive person get the same answer (`None`), through the same
//! queries.

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The profile of `id`.
pub fn profile_href(id: Uuid) -> String {
    format!("{}/{id}", super::PAGE_HREF)
}

/// The direct manager of a person, while active.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manager {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
}

impl Manager {
    /// "Nombre Apellido".
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

/// A birthday: the day and the month, never the year.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Birthday {
    pub day: u32,
    pub month: u32,
}

impl Birthday {
    /// "14 de julio", worded like the console's profile (a leap year
    /// stands in for the year, so 29 February is a day too).
    pub fn text(self) -> String {
        NaiveDate::from_ymd_opt(2000, self.month, self.day)
            .map(crate::employees::profile_page::birthday_text)
            .unwrap_or_default()
    }
}

/// What a colleague sees of a person: the public data of S6 and nothing
/// else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicProfile {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Empty when the legajo has none.
    pub position: String,
    pub area: Option<String>,
    pub manager: Option<Manager>,
    /// The legajo's "Sede".
    pub site: Option<String>,
    pub email: String,
    pub hire_date: NaiveDate,
    /// "3 años en la organización", in the company's day.
    pub seniority: String,
    pub birthday: Option<Birthday>,
    /// Whether it is the reader's own legajo.
    pub own: bool,
}

impl PublicProfile {
    /// "Nombre Apellido".
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

/// The public profile of legajo `id` of the reader's company; `None` for
/// anybody the reader may not see that way.
#[server]
pub async fn person_profile(id: String) -> Result<Option<PublicProfile>, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, grants) = require(Permission::Directory).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    crate::leaves::failures::masked(
        "person_profile",
        user.tenant_id,
        ssr::profile_at(&pool, &user, &grants, &id, now).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::{DateTime, NaiveDate, Utc};
    use leptos::prelude::ServerFnError;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{Birthday, Manager, PublicProfile};
    use crate::auth::AuthUser;
    use crate::employees::profile_page::seniority_text;
    use crate::permissions::ssr::Grants;
    use crate::permissions::Permission;

    /// Active legajo `$2` of company `$1` with the profile's columns: the
    /// birthday as day and month (the year is never read out), the manager
    /// only while active and of the same company.
    const ONE: &str = "\
        SELECT e.id, e.first_name, e.last_name, e.position, d.name AS area, \
               NULLIF(btrim(e.location), '') AS site, e.email, e.hire_date, \
               EXTRACT(DAY FROM e.birth_date)::int4 AS birth_day, \
               EXTRACT(MONTH FROM e.birth_date)::int4 AS birth_month, \
               m.id AS manager_id, m.first_name AS manager_first_name, \
               m.last_name AS manager_last_name \
        FROM employees e \
        LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
        LEFT JOIN employees m ON m.id = e.manager_id AND m.tenant_id = e.tenant_id \
                             AND m.status = 'active' \
        WHERE e.tenant_id = $1 AND e.id = $2 AND e.status = 'active'";

    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        first_name: String,
        last_name: String,
        position: String,
        area: Option<String>,
        site: Option<String>,
        email: String,
        hire_date: NaiveDate,
        birth_day: Option<i32>,
        birth_month: Option<i32>,
        manager_id: Option<Uuid>,
        manager_first_name: Option<String>,
        manager_last_name: Option<String>,
    }

    /// The profile of `id` (as the client sent it) for `actor`, whose
    /// grants are `grants`, at instant `now`. A malformed id looks up
    /// nobody through the same queries as an unknown one.
    pub async fn profile_at(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        id: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<PublicProfile>, ServerFnError> {
        grants.check(Permission::Directory)?;
        let id = Uuid::parse_str(id.trim()).unwrap_or(Uuid::nil());
        let today = crate::leaves::clock::today_at(pool, actor.tenant_id, now).await?;
        let row = sqlx::query_as::<_, Row>(ONE)
            .bind(actor.tenant_id)
            .bind(id)
            .fetch_optional(pool)
            .await?;
        Ok(row.map(|row| {
            let manager = match (
                row.manager_id,
                row.manager_first_name,
                row.manager_last_name,
            ) {
                (Some(id), Some(first_name), Some(last_name)) => Some(Manager {
                    id,
                    first_name,
                    last_name,
                }),
                _ => None,
            };
            let birthday = match (row.birth_day, row.birth_month) {
                (Some(day), Some(month)) => Some(Birthday {
                    day: day as u32,
                    month: month as u32,
                }),
                _ => None,
            };
            PublicProfile {
                own: actor.employee_id == Some(row.id),
                id: row.id,
                first_name: row.first_name,
                last_name: row.last_name,
                position: row.position,
                area: row.area,
                manager,
                site: row.site,
                email: row.email,
                seniority: seniority_text(row.hire_date, today),
                hire_date: row.hire_date,
                birthday,
            }
        }))
    }
}

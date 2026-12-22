//! The timesheet of one person ("Hoja de marcaje", S5, S6 and S16 of
//! `odd/tasks/asistencia.md`, after `05-hoja-de-marcaje.html`): every day of
//! a period with what was scheduled, the time worked with its difference,
//! the punches and the incidents, and the period's totals.
//!
//! It is the time control's own computation ([`super::ssr::evaluate_at`])
//! for one person, never a second one: a day of the timesheet adds up to
//! exactly what the table shows for that day, and its totals to what the
//! table shows for the period. Who reads it is who sees the person in the
//! table: RR.HH. anybody of the company, a leader their direct reports, a
//! collaborator nobody.

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use super::{DayTotal, Window};
use crate::turnos::schedule::SchedulePerson;

/// What the timesheet asks for: whose, and the period as the time control
/// reads it ([`super::ControlInput`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SheetInput {
    pub employee: String,
    #[serde(default)]
    pub period: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
}

/// One person's timesheet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timesheet {
    pub window: Window,
    pub person: SchedulePerson,
    /// Their e-mail, over the name in the card.
    pub email: String,
    pub scheduled_minutes: i64,
    pub worked_minutes: i64,
    /// Every day of the period, newest first.
    pub days: Vec<DayTotal>,
}

impl Timesheet {
    /// Worked minus scheduled over the period ("Balance").
    pub fn balance(&self) -> i64 {
        self.worked_minutes - self.scheduled_minutes
    }

    /// The day `date`, when it is in the period.
    pub fn day(&self, date: NaiveDate) -> Option<&DayTotal> {
        self.days.iter().find(|day| day.day.date == date)
    }
}

/// The timesheet `input` asks for.
#[server(input = Json)]
pub async fn person_timesheet(input: SheetInput) -> Result<Timesheet, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::timesheet_at(&pool, &user, &input, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("person_timesheet", user.tenant_id, result.await)
}

/// The database side of [`person_timesheet`].
#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::{DateTime, Utc};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{SheetInput, Timesheet};
    use crate::auth::AuthUser;
    use crate::control_horario::ssr::evaluate_at;
    use crate::control_horario::{ControlInput, DENIED};

    /// The timesheet of `input` for `user` as of `now`: the time control of
    /// the period ([`evaluate_at`]) narrowed to the person, refused when
    /// the person is not one the caller sees there.
    pub async fn timesheet_at(
        pool: &PgPool,
        user: &AuthUser,
        input: &SheetInput,
        now: DateTime<Utc>,
    ) -> Result<Timesheet, ServerFnError> {
        let employee =
            Uuid::parse_str(input.employee.trim()).map_err(|_| ServerFnError::new(DENIED))?;
        let control = ControlInput {
            period: input.period.clone(),
            date: input.date.clone(),
            from: input.from.clone(),
            to: input.to.clone(),
            people: vec![employee.to_string()],
            areas: Vec::new(),
        };
        let mut evaluated = evaluate_at(
            pool,
            user,
            crate::permissions::Permission::TimeControlTeam,
            &control,
            now,
        )
        .await?;
        let window = evaluated.report.window();
        let row = evaluated
            .report
            .rows
            .into_iter()
            .find(|row| row.person.id == employee)
            .ok_or_else(|| ServerFnError::new(DENIED))?;
        let mut days = evaluated.days.remove(&employee).unwrap_or_default();
        days.reverse();
        let email: String =
            sqlx::query_scalar("SELECT email FROM employees WHERE tenant_id = $1 AND id = $2")
                .bind(user.tenant_id)
                .bind(employee)
                .fetch_one(pool)
                .await?;
        Ok(Timesheet {
            window,
            person: row.person,
            email,
            scheduled_minutes: row.scheduled_minutes,
            worked_minutes: row.worked_minutes,
            days,
        })
    }
}

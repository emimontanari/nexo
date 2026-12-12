//! Copy and paste, and "Duplicar planificación" (S9, S11 and S14 of
//! `odd/tasks/asistencia.md`, T5b): "Copiar" of a filled cell and the "Más
//! acciones" menu of artboard `03-menus-de-celda.html` (pegar, seleccionar
//! todo, duplicar planificación).
//!
//! What is copied is what a day holds with its drafts — its shifts, or a
//! rest day — read on the server when it is pasted, never what the browser
//! remembers. Pasting it on a day makes that day hold exactly the same, as
//! one-off drafts ([`ssr::replace_day`](super::assignment::ssr::replace_day)):
//! the person keeps the published version until it is published. A day
//! that already holds the same is left alone, so pasting or duplicating
//! twice writes nothing the second time.
//!
//! "Duplicar planificación" copies every day of the period on screen (a
//! week or a month) for the people on screen onto the same days of another
//! period: day 1 onto day 1, and so on; a day of a month that the
//! destination lacks is dropped, and an empty day copies nothing. Its
//! preview runs the same writes in a transaction it rolls back, so the
//! number the confirmation shows is exactly what "Duplicar" will do.
//!
//! RR.HH. writes any legajo of the company (another company's is refused
//! like a missing one); a leader only their direct reports, the copied day
//! included ([`View::confirm_writes`](super::assignment::ssr::View::confirm_writes)).
//! A paste or a duplicate that reaches anybody else is refused whole.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// A copied day that holds nothing.
pub const NOTHING_TO_PASTE: &str =
    "El día que copiaste no tiene turno ni descanso: no hay nada para pegar.";
/// A paste without anywhere to paste.
pub const TARGETS_REQUIRED: &str = "Elegí al menos un día donde pegar.";
/// A duplicate of something that is not a week or a month.
pub const PERIOD_INVALID: &str = "Elegí si duplicás una semana o un mes.";
/// A duplicate onto the period it copies.
pub const SAME_PERIOD: &str = "Elegí un período de destino distinto del que copiás.";

/// Value of [`DuplicateInput::period`] for a week.
pub const WEEK: &str = "semana";
/// Value of [`DuplicateInput::period`] for a month.
pub const MONTH: &str = "mes";

/// One person's day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellRef {
    pub employee_id: String,
    /// `AAAA-MM-DD`.
    pub date: String,
}

/// "Pegar": the day copied and the days it goes to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasteInput {
    pub source: CellRef,
    #[serde(default)]
    pub targets: Vec<CellRef>,
}

/// "Duplicar planificación": who, the period on screen (any day of it) and
/// the destination (any day of it).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateInput {
    #[serde(default)]
    pub employee_ids: Vec<String>,
    /// [`WEEK`] or [`MONTH`].
    pub period: String,
    pub from: String,
    pub to: String,
}

/// Pastes the copied day onto `targets`. Returns how many days changed.
#[server]
pub async fn paste_schedule(input: PasteInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let view = crate::turnos::assignment::ssr::View::of(&user);
    let result = async {
        let pool = pool().await?;
        ssr::paste(&pool, user.tenant_id, view, &input).await
    };
    crate::leaves::failures::masked("paste_schedule", user.tenant_id, result.await)
}

/// How many days "Duplicar planificación" would change, without changing
/// any.
#[server]
pub async fn preview_duplicate(input: DuplicateInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let view = crate::turnos::assignment::ssr::View::of(&user);
    let result = async {
        let pool = pool().await?;
        ssr::duplicate(&pool, user.tenant_id, view, &input, false).await
    };
    crate::leaves::failures::masked("preview_duplicate", user.tenant_id, result.await)
}

/// Copies the period onto another one as drafts. Returns how many days
/// changed.
#[server]
pub async fn duplicate_schedule(input: DuplicateInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let user = require_any_role(&[Role::Leader]).await?;
    let view = crate::turnos::assignment::ssr::View::of(&user);
    let result = async {
        let pool = pool().await?;
        ssr::duplicate(&pool, user.tenant_id, view, &input, true).await
    };
    crate::leaves::failures::masked("duplicate_schedule", user.tenant_id, result.await)
}

/// The database side of these server fns (also used by the tests).
#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        DuplicateInput, PasteInput, MONTH, NOTHING_TO_PASTE, PERIOD_INVALID, SAME_PERIOD,
        TARGETS_REQUIRED, WEEK,
    };
    use crate::turnos::assignment::ssr::{admin_days, replace_day, View};
    use crate::turnos::schedule::{
        month_bounds, parse_date, parse_employees, week_of, DaySchedule, EMPLOYEE_NOT_FOUND,
    };
    use crate::turnos::server::ssr::locked;
    use chrono::{Datelike, Days, NaiveDate};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::HashMap;
    use uuid::Uuid;

    /// What a copied day holds: its shifts in order, or a rest day.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Content {
        shifts: Vec<Uuid>,
        rest: bool,
    }

    /// What `day` holds, or `None` when it holds nothing to copy.
    fn content(day: &DaySchedule) -> Option<Content> {
        if day.is_empty() {
            return None;
        }
        Some(Content {
            shifts: day.shifts.iter().map(|shift| shift.id).collect(),
            rest: day.shifts.is_empty() && day.rest,
        })
    }

    /// Whether `day` already holds `content`: pasting there changes nothing.
    fn holds(day: &DaySchedule, content: &Content) -> bool {
        let mut have: Vec<Uuid> = day.shifts.iter().map(|shift| shift.id).collect();
        let mut want = content.shifts.clone();
        have.sort();
        want.sort();
        have == want && (day.shifts.is_empty() && day.rest) == content.rest
    }

    /// The day of a cell, or the field's message.
    fn cell(raw: &super::CellRef) -> Result<(Uuid, NaiveDate), ServerFnError> {
        let employee = Uuid::parse_str(raw.employee_id.trim())
            .map_err(|_| ServerFnError::new(EMPLOYEE_NOT_FOUND))?;
        let date = parse_date(&raw.date).map_err(ServerFnError::new)?;
        Ok((employee, date))
    }

    /// Writes `content` on every `target` that does not hold it yet; returns
    /// how many days changed.
    async fn write(
        tx: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        targets: &[((Uuid, NaiveDate), Content)],
        current: &HashMap<(Uuid, NaiveDate), DaySchedule>,
    ) -> Result<i64, ServerFnError> {
        let mut changed = 0;
        for ((employee, date), content) in targets {
            let Some(day) = current.get(&(*employee, *date)) else {
                continue;
            };
            if holds(day, content) {
                continue;
            }
            replace_day(
                tx,
                tenant_id,
                *employee,
                *date,
                &content.shifts,
                content.rest,
            )
            .await?;
            changed += 1;
        }
        Ok(changed)
    }

    /// The first and last day of the period of `raw` around `date`.
    fn bounds(raw: &str, date: NaiveDate) -> Result<(NaiveDate, NaiveDate), ServerFnError> {
        match raw.trim() {
            WEEK => Ok(week_of(date)),
            MONTH => month_bounds(date.year(), date.month())
                .ok_or_else(|| ServerFnError::new(PERIOD_INVALID)),
            _ => Err(ServerFnError::new(PERIOD_INVALID)),
        }
    }

    /// Pastes the copied day onto the targets as drafts.
    pub async fn paste(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        input: &PasteInput,
    ) -> Result<i64, ServerFnError> {
        let source = cell(&input.source)?;
        if input.targets.is_empty() {
            return Err(ServerFnError::new(TARGETS_REQUIRED));
        }
        let mut targets: Vec<(Uuid, NaiveDate)> = Vec::new();
        for raw in &input.targets {
            let target = cell(raw)?;
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
        let mut people: Vec<Uuid> = targets.iter().map(|(employee, _)| *employee).collect();
        people.push(source.0);
        people.sort();
        people.dedup();
        let from = targets
            .iter()
            .map(|(_, date)| *date)
            .min()
            .unwrap_or(source.1);
        let to = targets
            .iter()
            .map(|(_, date)| *date)
            .max()
            .unwrap_or(source.1);

        let mut tx = locked(pool, tenant_id).await?;
        view.confirm_writes(&mut tx, tenant_id, &people).await?;
        let copied = admin_days(&mut tx, tenant_id, &[source.0], source.1, source.1).await?;
        let content = copied
            .get(&source)
            .and_then(content)
            .ok_or_else(|| ServerFnError::new(NOTHING_TO_PASTE))?;
        let current = admin_days(&mut tx, tenant_id, &people, from, to).await?;
        let writes: Vec<((Uuid, NaiveDate), Content)> = targets
            .into_iter()
            .map(|target| (target, content.clone()))
            .collect();
        let changed = write(&mut tx, tenant_id, &writes, &current).await?;
        tx.commit().await?;
        Ok(changed)
    }

    /// Copies the period of `input.from` onto the period of `input.to` for
    /// its people, as drafts; returns how many days changed. Without
    /// `apply` the writes are rolled back: the preview of the same count.
    pub async fn duplicate(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        input: &DuplicateInput,
        apply: bool,
    ) -> Result<i64, ServerFnError> {
        let people = parse_employees(&input.employee_ids).map_err(ServerFnError::new)?;
        let from = parse_date(&input.from).map_err(ServerFnError::new)?;
        let to = parse_date(&input.to).map_err(ServerFnError::new)?;
        let (from_start, from_end) = bounds(&input.period, from)?;
        let (to_start, to_end) = bounds(&input.period, to)?;
        if from_start == to_start {
            return Err(ServerFnError::new(SAME_PERIOD));
        }

        let mut tx = locked(pool, tenant_id).await?;
        view.confirm_writes(&mut tx, tenant_id, &people).await?;
        let sources = admin_days(&mut tx, tenant_id, &people, from_start, from_end).await?;
        let current = admin_days(&mut tx, tenant_id, &people, to_start, to_end).await?;
        let mut writes: Vec<((Uuid, NaiveDate), Content)> = Vec::new();
        for employee in &people {
            for (offset, source) in from_start
                .iter_days()
                .take_while(|day| *day <= from_end)
                .enumerate()
            {
                let Some(target) = to_start.checked_add_days(Days::new(offset as u64)) else {
                    break;
                };
                if target > to_end {
                    break;
                }
                if let Some(content) = sources.get(&(*employee, source)).and_then(content) {
                    writes.push(((*employee, target), content));
                }
            }
        }
        let changed = write(&mut tx, tenant_id, &writes, &current).await?;
        if apply {
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }
        Ok(changed)
    }
}

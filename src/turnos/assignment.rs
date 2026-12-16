//! Server fns of the schedule (S9, S11, S13 and S14 of
//! `odd/tasks/asistencia.md`, T5a): assigning a shift, a rest day, an
//! explicit "empty" and a shift pattern to people, editing and deleting
//! them ("Editar turno" of the grid saves the shift and the rule of the day
//! in one transaction, [`save_schedule_edit`]), publishing the pending
//! changes (all of them or one) or discarding one, and reading a week or a
//! month of the grid.
//!
//! Every change is a draft the person does not see until it is published.
//! A published row is never changed in place: an edit is a draft that
//! replaces it and a deletion is a draft that removes it, so the person
//! keeps the published version until the change is published, and
//! discarding the draft brings the published version back for RR.HH. too.
//! Assigning what the schedule already holds is a no-op, so a double submit
//! or a retry never stores a second rule.
//!
//! Who does what is the permission model's (T9 of
//! `odd/tasks/usuarios-roles-ajustes.md`): the grants are resolved once per
//! request and turned into a [`ssr::View`]. Writing asks `turnos.asignar`
//! and publishing or discarding `turnos.publicar` ([`ssr::writer`]): RR.HH.
//! (Administrador) over anybody of the company; a leader — whoever has an
//! active direct report, whatever role is stored — over their direct
//! reports only, never their own (S15, "El líder también, en su equipo");
//! [`ssr::View::confirm_writes`] is the one rule every write asks, and a
//! list that reaches one person beyond it is refused whole. Reading asks
//! `turnos.ver_equipo` (the team, drafts included) and `turnos.ver_propios`
//! (one's own published schedule), and a leader reads both: their team and
//! their own row (S17, [`ssr::reader`]). The repository stays RR.HH.'s
//! (`turnos.administrar_catalogo`): a shift armed from scratch or a change
//! of a shift's own fields is refused to a leader
//! ([`ssr::View::confirm_repository`]). A legajo sees only what is published
//! of themselves, so a draft never reaches the person it is about.
//!
//! The rules — precedence, repetition, holidays and conflicts — are pure and
//! live in [`super::schedule`]; this module only loads what they need,
//! writes what they store and scopes what each reader may see.

use leptos::prelude::*;

use super::schedule::{
    DayClearInput, PatternAssignmentDetails, PatternAssignmentInput, RestDayInput, ScheduleEdit,
    ScheduleRange, ShiftEntryDetails, ShiftEntryInput,
};

// ---------------------------------------------------------------------------
// Writes (RR.HH., and a leader for their team)
// ---------------------------------------------------------------------------

/// Assigns one shift to people on a date, from the repository or armed from
/// scratch, repeating it when asked. Returns how many entries were created.
#[server]
pub async fn assign_shift_entries(input: ShiftEntryInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::assign_shift(&pool, user.tenant_id, view, &input).await
    };
    crate::leaves::failures::masked("assign_shift_entries", user.tenant_id, result.await)
}

/// Assigns a rest day to people on a date, repeating it when asked.
#[server]
pub async fn assign_rest_day(input: RestDayInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::assign_rest(&pool, user.tenant_id, view, &input).await
    };
    crate::leaves::failures::masked("assign_rest_day", user.tenant_id, result.await)
}

/// Marks a date as explicitly empty for people, which takes back the day a
/// shift pattern would fill.
#[server]
pub async fn clear_scheduled_day(input: DayClearInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::clear_day(&pool, user.tenant_id, view, &input).await
    };
    crate::leaves::failures::masked("clear_scheduled_day", user.tenant_id, result.await)
}

/// Assigns a shift pattern to people from a date: one cycle, or cycle after
/// cycle when it repeats.
#[server]
pub async fn assign_pattern(input: PatternAssignmentInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::assign_pattern(&pool, user.tenant_id, view, &input).await
    };
    crate::leaves::failures::masked("assign_pattern", user.tenant_id, result.await)
}

/// Changes a manual entry of the schedule. The change is a draft: the
/// person keeps the published version until it is published.
#[server]
pub async fn update_shift_entry(id: String, input: ShiftEntryDetails) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update_shift_entry(&pool, user.tenant_id, view, &id, &input).await
    };
    crate::leaves::failures::masked("update_shift_entry", user.tenant_id, result.await)
}

/// Changes a pattern assignment. The change is a draft, like any other
/// edit.
#[server]
pub async fn update_pattern_assignment(
    id: String,
    input: PatternAssignmentDetails,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update_pattern_assignment(&pool, user.tenant_id, view, &id, &input).await
    };
    crate::leaves::failures::masked("update_pattern_assignment", user.tenant_id, result.await)
}

/// "Editar turno": the shift's own fields and the rule of the day, saved
/// together in one transaction or not at all.
#[server]
pub async fn save_schedule_edit(input: ScheduleEdit) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::save_edit(&pool, user.tenant_id, view, &input).await
    };
    crate::leaves::failures::masked("save_schedule_edit", user.tenant_id, result.await)
}

/// Deletes a manual entry of the schedule. One never published simply goes
/// away; deleting a published one is a draft too, and the person keeps it
/// until the deletion is published.
#[server]
pub async fn delete_shift_entry(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::ScheduleAssign).await?;
    let result = async {
        let pool = pool().await?;
        ssr::delete_shift_entry(&pool, user.tenant_id, view, &id).await
    };
    crate::leaves::failures::masked("delete_shift_entry", user.tenant_id, result.await)
}

/// Publishes every pending change the caller may write in one batch (the
/// company's for RR.HH., the team's for a leader: what their "Publicar (n)"
/// counts), which is what makes them visible to the people they are about.
/// Returns how many changes were published.
#[server]
pub async fn publish_schedule() -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::SchedulePublish).await?;
    let result = async {
        let pool = pool().await?;
        ssr::publish(&pool, user.tenant_id, view).await
    };
    crate::leaves::failures::masked("publish_schedule", user.tenant_id, result.await)
}

/// Publishes the pending change of one entry or pattern assignment
/// ("Publicar turno"): `id` is the rule a cell names. Returns how many
/// changes were published (0 when it had none pending).
#[server]
pub async fn publish_schedule_change(id: String) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::SchedulePublish).await?;
    let result = async {
        let pool = pool().await?;
        ssr::publish_change(&pool, user.tenant_id, view, &id).await
    };
    crate::leaves::failures::masked("publish_schedule_change", user.tenant_id, result.await)
}

/// Discards the pending change of one entry or pattern assignment: a new
/// one disappears, an edit or a deletion falls back to the published
/// version. Returns how many changes were discarded (0 when none was
/// pending).
#[server]
pub async fn discard_schedule_change(id: String) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::Permission;

    let (user, view) = ssr::writer(Permission::SchedulePublish).await?;
    let result = async {
        let pool = pool().await?;
        ssr::discard_change(&pool, user.tenant_id, view, &id).await
    };
    crate::leaves::failures::masked("discard_schedule_change", user.tenant_id, result.await)
}

// ---------------------------------------------------------------------------
// Reads (every role, scoped by it)
// ---------------------------------------------------------------------------

/// The week `start_date` falls in (empty = the company's current week), for
/// the people the caller may see.
#[server]
pub async fn schedule_week(start_date: String) -> Result<ScheduleRange, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::turnos::schedule::{parse_date, DATE_INVALID};

    let (user, view) = ssr::reader().await?;
    let start = match start_date.trim() {
        "" => None,
        raw => Some(parse_date(raw).map_err(|_| ServerFnError::new(DATE_INVALID))?),
    };
    let result = async {
        let pool = pool().await?;
        ssr::week(&pool, user.tenant_id, view, start).await
    };
    crate::leaves::failures::masked("schedule_week", user.tenant_id, result.await)
}

/// The month `month` (`AAAA-MM`; empty = the company's current month), for
/// the people the caller may see.
#[server]
pub async fn schedule_month(month: String) -> Result<ScheduleRange, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::turnos::schedule::parse_month;

    let (user, view) = ssr::reader().await?;
    let bounds = match month.trim() {
        "" => None,
        raw => Some(parse_month(raw).map_err(ServerFnError::new)?),
    };
    let result = async {
        let pool = pool().await?;
        ssr::month(&pool, user.tenant_id, view, bounds).await
    };
    crate::leaves::failures::masked("schedule_month", user.tenant_id, result.await)
}

/// The database side of these server fns (also used by the tests, by the old
/// roster of `/panel/turnos` and by the line under the Reloj).
#[cfg(feature = "ssr")]
pub mod ssr {
    use super::super::schedule::{
        month_bounds, resolve, validate_day_off, validate_pattern_assignment,
        validate_pattern_details, validate_rest_day, validate_shift_details, DayClearInput,
        DayFacts, DaySchedule, EntryKind, Frequency, PatternAssignment, SchedulePerson,
        ScheduleRange, ScheduleShift, ShiftEntry, ENTRY_NOT_FOUND, PATTERN_ARCHIVED,
        SHIFT_ARCHIVED, SHIFT_REQUIRED,
    };
    use super::super::server::ssr::{
        create_locked, find, find_pattern, locked, pattern_days, ranges_expr_of_s,
    };
    use super::super::types::{PatternDay, ShiftRanges};
    use crate::auth::AuthUser;
    use crate::permissions::ssr::{Grants, PeopleScope};
    use crate::permissions::Permission;
    use crate::turnos::server::ssr::RANGES_OF_S;
    use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::{HashMap, HashSet};
    use uuid::Uuid;

    /// The refusal of a write the caller may not make.
    const DENIED: &str = "No tenés permisos para esta acción.";

    /// `turnos.administrar_catalogo` is one only Administrador may hold
    /// ([`View::confirm_repository`] relies on it): this does not build
    /// otherwise.
    const _: crate::permissions::ssr::AdminOnly =
        crate::permissions::ssr::AdminOnly::new(Permission::ShiftCatalogEdit);

    /// The legajos aliased `e` of a leader's team, with the leader's legajo
    /// bound to `$2`: their direct reports, never themselves. The grid reads
    /// it, the writes check it and a leader's publish covers it, so what a
    /// leader sees, counts and writes is one and the same set. The
    /// permission model reuses it ([`crate::permissions::ssr`]): who is a
    /// leader and who their reports are is this same set.
    pub(crate) const TEAM: &str = "e.manager_id = $2 AND e.id <> $2";

    /// The guard of the schedule's reads for the signed-in user: the
    /// team's schedule (`turnos.ver_equipo`) or one's own published one
    /// (`turnos.ver_propios`; an account without a legajo reads nobody, as
    /// before), and what the user reads ([`View::reading`]). One resolution
    /// of the grants for the request.
    pub async fn reader() -> Result<(AuthUser, View), ServerFnError> {
        let (user, grants) = crate::permissions::ssr::signed_in().await?;
        if !grants.holds(Permission::ScheduleTeam) {
            grants.check_own(Permission::ScheduleOwn)?;
        }
        Ok((user, View::reading(&grants)))
    }

    /// The guard of a write of the schedule protected by `permission`
    /// (`turnos.asignar` or `turnos.publicar`): the signed-in user when
    /// they hold it, and over whom they use it ([`View::over`]). One
    /// resolution of the grants for the request.
    pub async fn writer(permission: Permission) -> Result<(AuthUser, View), ServerFnError> {
        let (user, grants) = crate::permissions::ssr::require(permission).await?;
        Ok((user, View::over(&grants, permission)))
    }

    /// Which people a reader sees, and whether the drafts reach them.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum View {
        /// RR.HH.: every legajo of the company, drafts included.
        Admin,
        /// A leader's direct reports ([`TEAM`]), drafts included.
        Team(Uuid),
        /// A leader's direct reports, drafts included, and the leader's
        /// own published schedule ((c) of `crate::permissions`, S17).
        Lead(Uuid),
        /// One legajo's own schedule: published entries only.
        Person(Uuid),
        /// A signed-in user without a legajo sees nobody.
        Nobody,
    }

    impl View {
        /// The view of `user`: RR.HH. sees everybody, a leader their reports
        /// and everybody else only themselves. Legacy while Control horario
        /// and Vacaciones still ask it (T9 migrates them in the next steps).
        pub fn of(user: &AuthUser) -> Self {
            match user.role {
                crate::auth::Role::Admin => View::Admin,
                crate::auth::Role::Leader => user.employee_id.map_or(View::Nobody, View::Team),
                crate::auth::Role::Employee => user.employee_id.map_or(View::Nobody, View::Person),
            }
        }

        /// Over whom `grants` use `permission`, a permission over people
        /// (a write of the schedule, the time control's): RR.HH. the
        /// company, a leader their direct reports ([`Grants::people`]: the
        /// same [`TEAM`]), anybody else nobody.
        pub fn over(grants: &Grants, permission: Permission) -> Self {
            match grants.people(permission) {
                PeopleScope::Company => View::Admin,
                PeopleScope::Team(leader) => View::Team(leader),
                PeopleScope::Own(_) | PeopleScope::Nobody => View::Nobody,
            }
        }

        /// What `grants` read of the schedule: the team's
        /// (`turnos.ver_equipo`, drafts included) and one's own published
        /// schedule (`turnos.ver_propios`), each when held.
        pub fn reading(grants: &Grants) -> Self {
            let own = grants.people(Permission::ScheduleOwn);
            match (grants.people(Permission::ScheduleTeam), own) {
                (PeopleScope::Company, _) | (_, PeopleScope::Company) => View::Admin,
                (PeopleScope::Team(leader), PeopleScope::Own(_)) => View::Lead(leader),
                (PeopleScope::Team(leader), _) => View::Team(leader),
                (_, PeopleScope::Own(me)) => View::Person(me),
                _ => View::Nobody,
            }
        }

        /// Whether an unpublished change of the team is visible to this
        /// reader (never one of their own).
        pub fn drafts(&self) -> bool {
            matches!(self, View::Admin | View::Team(_) | View::Lead(_))
        }

        /// The reader's own row, published only and never written by them,
        /// when the view shows it.
        pub fn own(&self) -> Option<Uuid> {
            match self {
                View::Lead(me) | View::Person(me) => Some(*me),
                View::Admin | View::Team(_) | View::Nobody => None,
            }
        }

        /// The authority of every write of the schedule (S15): RR.HH.
        /// writes any legajo of the company; a leader only their direct
        /// reports — never themselves, nobody else's report and no other
        /// company's legajo; anybody else nothing. A list that reaches one
        /// person beyond that is refused whole, before anything is written.
        pub(crate) async fn confirm_writes(
            self,
            conn: &mut sqlx::PgConnection,
            tenant_id: Uuid,
            employees: &[Uuid],
        ) -> Result<(), ServerFnError> {
            let leader = match self {
                View::Admin => return confirm_employees(conn, tenant_id, employees).await,
                View::Team(leader) | View::Lead(leader) => leader,
                View::Person(_) | View::Nobody => return Err(ServerFnError::new(DENIED)),
            };
            let wanted: HashSet<Uuid> = employees.iter().copied().collect();
            let wanted: Vec<Uuid> = wanted.into_iter().collect();
            let found: i64 = sqlx::query_scalar(&format!(
                "SELECT COUNT(*) FROM employees e \
                 WHERE e.tenant_id = $1 AND {TEAM} AND e.id = ANY($3)"
            ))
            .bind(tenant_id)
            .bind(leader)
            .bind(&wanted)
            .fetch_one(conn)
            .await?;
            if found as usize != wanted.len() {
                return Err(ServerFnError::new(DENIED));
            }
            Ok(())
        }

        /// Only who holds `turnos.administrar_catalogo` writes the
        /// repository: a shift armed from scratch joins it and a shift's own
        /// fields reach everybody at once. It is Administrador's alone (the
        /// module checks it when it builds), so it is exactly the company's
        /// view of a write ([`View::over`] gives [`View::Admin`] to
        /// Administrador only).
        pub(crate) fn confirm_repository(self) -> Result<(), ServerFnError> {
            if self == View::Admin {
                Ok(())
            } else {
                Err(ServerFnError::new(DENIED))
            }
        }

        /// The people whose pending changes a batch publish covers: `None`
        /// for the whole company (RR.HH.), the team for a leader.
        async fn publishes(
            self,
            conn: &mut sqlx::PgConnection,
            tenant_id: Uuid,
        ) -> Result<Option<Vec<Uuid>>, ServerFnError> {
            match self {
                View::Admin => Ok(None),
                View::Team(leader) | View::Lead(leader) => {
                    let team = sqlx::query_scalar(&format!(
                        "SELECT e.id FROM employees e WHERE e.tenant_id = $1 AND {TEAM}"
                    ))
                    .bind(tenant_id)
                    .bind(leader)
                    .fetch_all(conn)
                    .await?;
                    Ok(Some(team))
                }
                View::Person(_) | View::Nobody => Err(ServerFnError::new(DENIED)),
            }
        }
    }

    /// The week `start` falls in: Monday to Sunday, from the company's clock
    /// when it is `None` (never the server's date).
    pub async fn week(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        start: Option<NaiveDate>,
    ) -> Result<ScheduleRange, ServerFnError> {
        let today = crate::leaves::clock::today(pool, tenant_id).await?;
        let (from, to) = super::super::schedule::week_of(start.unwrap_or(today));
        range_for(pool, tenant_id, view, from, to).await
    }

    /// The month `bounds`: its first and last day, from the company's clock
    /// when they are `None`.
    pub async fn month(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        bounds: Option<(NaiveDate, NaiveDate)>,
    ) -> Result<ScheduleRange, ServerFnError> {
        let (from, to) = match bounds {
            Some(bounds) => bounds,
            None => {
                use chrono::Datelike;
                let today = crate::leaves::clock::today(pool, tenant_id).await?;
                month_bounds(today.year(), today.month()).unwrap_or((today, today))
            }
        };
        range_for(pool, tenant_id, view, from, to).await
    }

    /// The schedule of `from`..`to` for the people `user` may see (their
    /// grants, resolved here: [`View::reading`]).
    pub async fn range(
        pool: &PgPool,
        user: &AuthUser,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<ScheduleRange, ServerFnError> {
        let grants = crate::permissions::ssr::resolve(pool, user).await?;
        range_for(pool, user.tenant_id, View::reading(&grants), from, to).await
    }

    /// The schedule of `from`..`to` for the people `view` reaches.
    pub async fn range_for(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<ScheduleRange, ServerFnError> {
        let people = people(pool, tenant_id, view).await?;
        let ids: Vec<Uuid> = people.iter().map(|person| person.id).collect();
        // The reader's own row, published only, apart from the rest.
        let own = view.own().filter(|me| ids.contains(me));
        let others: Vec<Uuid> = ids.iter().copied().filter(|id| Some(*id) != own).collect();
        // The pending changes of the people the reader sees: the whole
        // company for RR.HH., the team for a leader. A legajo is never told
        // how many drafts there are, not even of their own.
        let drafts = if view.drafts() && !others.is_empty() {
            draft_count(pool, tenant_id, Some(&others)).await?
        } else {
            0
        };
        let mut range = ScheduleRange {
            start: from,
            end: to,
            people: Vec::new(),
            days: Vec::new(),
            drafts,
            conflicts: 0,
            own,
        };
        if people.is_empty() {
            return Ok(range);
        }
        let mut conn = pool.acquire().await?;
        let mut loaded = load(&mut conn, tenant_id, &others, from, to, view.drafts()).await?;
        if let Some(me) = own {
            let mine = load(&mut conn, tenant_id, &[me], from, to, false).await?;
            loaded.extend(mine);
        }
        drop(conn);
        range.days = resolve_all(&loaded, &ids, from, to);
        range.conflicts = range.days.iter().filter(|day| day.conflicts()).count() as i64;
        range.people = people;
        Ok(range)
    }

    /// Every day of `ids` from `from` to `to`, by person and then by date.
    fn resolve_all(
        loaded: &Loaded,
        ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Vec<DaySchedule> {
        let dates = dates_between(from, to);
        let nothing: Vec<ShiftEntry> = Vec::new();
        let no_patterns: Vec<PatternAssignment> = Vec::new();
        let mut days = Vec::with_capacity(ids.len() * dates.len());
        for id in ids {
            let entries = loaded.entries.get(id).unwrap_or(&nothing);
            let patterns = loaded.patterns.get(id).unwrap_or(&no_patterns);
            for date in &dates {
                let facts = DayFacts {
                    date: *date,
                    holiday: loaded.holidays.get(date).map(String::as_str),
                    on_leave: loaded.leaves.contains(&(*id, *date)),
                    entries,
                    patterns,
                };
                days.push(resolve(*id, &facts));
            }
        }
        days
    }

    /// The published schedule of a range and the approved leaves that fall
    /// on it: what the time control (T6) counts as scheduled.
    pub struct Published {
        /// Every day of every person, by person and then by date.
        pub days: Vec<DaySchedule>,
        /// (legajo, date) of every day an approved leave covers.
        pub leaves: HashSet<(Uuid, NaiveDate)>,
    }

    /// The days of `ids` from `from` to `to` as the people themselves see
    /// them: published entries only, whoever reads (a draft is never
    /// scheduled). `ids` must come from [`people`], which is the reader's
    /// scope; the queries are a fixed handful for the whole range.
    pub async fn published(
        pool: &PgPool,
        tenant_id: Uuid,
        ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Published, ServerFnError> {
        let mut conn = pool.acquire().await?;
        let loaded = load(&mut conn, tenant_id, ids, from, to, false).await?;
        drop(conn);
        Ok(Published {
            days: resolve_all(&loaded, ids, from, to),
            leaves: loaded.leaves,
        })
    }

    /// One legajo's day, as the line under the Reloj reads it: published
    /// entries only, since it is the person's own view.
    pub async fn day_of(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        date: NaiveDate,
    ) -> Result<DaySchedule, ServerFnError> {
        let mut conn = pool.acquire().await?;
        let loaded = load(&mut conn, tenant_id, &[employee_id], date, date, false).await?;
        drop(conn);
        let nothing: Vec<ShiftEntry> = Vec::new();
        let no_patterns: Vec<PatternAssignment> = Vec::new();
        let facts = DayFacts {
            date,
            holiday: loaded.holidays.get(&date).map(String::as_str),
            on_leave: loaded.leaves.contains(&(employee_id, date)),
            entries: loaded.entries.get(&employee_id).unwrap_or(&nothing),
            patterns: loaded.patterns.get(&employee_id).unwrap_or(&no_patterns),
        };
        Ok(resolve(employee_id, &facts))
    }

    /// The people `view` reaches, in display order: RR.HH. every legajo of
    /// the company, a leader their direct reports ([`TEAM`]), a legajo
    /// themselves.
    pub async fn people(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
    ) -> Result<Vec<SchedulePerson>, ServerFnError> {
        let (scope, bind): (String, Option<Uuid>) = match view {
            View::Admin => (String::new(), None),
            View::Team(manager) => (format!(" AND {TEAM}"), Some(manager)),
            View::Lead(manager) => (format!(" AND ({TEAM} OR e.id = $2)"), Some(manager)),
            View::Person(id) => (" AND e.id = $2".to_owned(), Some(id)),
            View::Nobody => return Ok(Vec::new()),
        };
        let sql = format!(
            "SELECT e.id, (e.first_name || ' ' || e.last_name) AS name, d.id, d.name \
             FROM employees e \
             LEFT JOIN departments d ON d.tenant_id = e.tenant_id AND d.id = e.department_id \
             WHERE e.tenant_id = $1{scope} \
             ORDER BY e.last_name, e.first_name"
        );
        let mut query =
            sqlx::query_as::<_, (Uuid, String, Option<Uuid>, Option<String>)>(&sql).bind(tenant_id);
        if let Some(bind) = bind {
            query = query.bind(bind);
        }
        let rows = query.fetch_all(pool).await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, area_id, area)| SchedulePerson {
                id,
                name,
                area_id,
                area,
            })
            .collect())
    }

    /// Everything the resolution of a range reads: the manual entries and
    /// patterns of its people, the company holidays and the approved leaves.
    #[derive(Default)]
    struct Loaded {
        entries: HashMap<Uuid, Vec<ShiftEntry>>,
        patterns: HashMap<Uuid, Vec<PatternAssignment>>,
        holidays: HashMap<NaiveDate, String>,
        leaves: HashSet<(Uuid, NaiveDate)>,
    }

    impl Loaded {
        /// Adds what was loaded for other people of the same range.
        fn extend(&mut self, other: Loaded) {
            self.entries.extend(other.entries);
            self.patterns.extend(other.patterns);
            self.holidays.extend(other.holidays);
            self.leaves.extend(other.leaves);
        }
    }

    /// A stored manual entry, joined with its shift when it names one.
    #[derive(sqlx::FromRow)]
    struct EntryRow {
        /// `None` for a legacy row.
        id: Option<Uuid>,
        employee_id: Uuid,
        start_date: NaiveDate,
        kind: String,
        frequency: String,
        until_date: Option<NaiveDate>,
        include_holidays: bool,
        published: bool,
        removes: bool,
        shift_id: Option<Uuid>,
        shift_name: Option<String>,
        color: Option<String>,
        description: Option<String>,
        #[sqlx(try_from = "Vec<NaiveTime>")]
        ranges: ShiftRanges,
        created_at: Option<DateTime<Utc>>,
    }

    /// The entry of `row`, or `None` for a row the CHECKs make impossible.
    fn entry_of(row: EntryRow) -> Option<ShiftEntry> {
        let kind = EntryKind::parse(&row.kind)?;
        let frequency = Frequency::parse(&row.frequency)?;
        let shift = match (kind, row.shift_id, row.shift_name) {
            (EntryKind::Shift, Some(id), Some(name)) => Some(ScheduleShift {
                id,
                name,
                color: row.color.unwrap_or_default(),
                ranges: row.ranges,
                description: row.description.unwrap_or_default(),
            }),
            (EntryKind::Shift, _, _) => return None,
            _ => None,
        };
        Some(ShiftEntry {
            id: row.id,
            employee_id: row.employee_id,
            start: row.start_date,
            kind,
            frequency,
            until: row.until_date,
            include_holidays: row.include_holidays,
            published: row.published,
            removes: row.removes,
            shift,
            created_at: row.created_at,
        })
    }

    /// A stored pattern assignment.
    #[derive(sqlx::FromRow)]
    struct AssignmentRow {
        id: Uuid,
        employee_id: Uuid,
        pattern_id: Uuid,
        pattern_name: String,
        start_date: NaiveDate,
        repeat_cycle: bool,
        until_date: Option<NaiveDate>,
        include_holidays: bool,
        published: bool,
        removes: bool,
    }

    /// The two tables of the schedule: they share how drafts replace,
    /// remove and publish their rows.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Rules {
        /// `shift_entry_rules`: the manual entries.
        Entries,
        /// `shift_pattern_assignments`: the pattern assignments.
        Assignments,
    }

    impl Rules {
        fn table(self) -> &'static str {
            match self {
                Rules::Entries => "shift_entry_rules",
                Rules::Assignments => "shift_pattern_assignments",
            }
        }

        /// What a draft copies from the row it replaces (its decision time
        /// included, so an edit keeps its place among the day's entries).
        fn columns(self) -> &'static str {
            match self {
                Rules::Entries => {
                    "employee_id, start_date, kind, shift_id, frequency, until_date, \
                     include_holidays, created_at"
                }
                Rules::Assignments => {
                    "employee_id, pattern_id, start_date, repeat_cycle, until_date, \
                     include_holidays, created_at"
                }
            }
        }

        /// Whether the row aliased `r` has a pending draft replacing it.
        fn replaced(self) -> String {
            format!(
                "EXISTS (SELECT 1 FROM {} d \
                         WHERE d.tenant_id = r.tenant_id AND d.replaces_id = r.id)",
                self.table()
            )
        }

        /// The rows aliased `r` a reader sees: the person (`$5` false) only
        /// published ones; RR.HH. and leaders the drafts and every published
        /// row no draft replaces.
        fn visible(self) -> String {
            format!(
                "(CASE WHEN $5 THEN r.published_at IS NULL OR NOT {replaced} \
                       ELSE r.published_at IS NOT NULL END)",
                replaced = self.replaced()
            )
        }

        /// The rows aliased `r` that hold today's version of a rule for
        /// RR.HH.: a draft that removes nothing, or a published row no
        /// draft replaces. An identical assignment is checked against them.
        fn current(self) -> String {
            format!(
                "(NOT r.removes AND (r.published_at IS NULL OR NOT {replaced}))",
                replaced = self.replaced()
            )
        }
    }

    /// Loads what resolving `from`..`to` for `ids` reads, on `conn` (a
    /// writer reads inside its own transaction). Drafts are left out when
    /// the reader is the person.
    async fn load(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
        drafts: bool,
    ) -> Result<Loaded, ServerFnError> {
        let mut loaded = Loaded::default();
        let ids: Vec<Uuid> = ids.to_vec();

        // The manual entries of the company: the ones of migration 0036…
        // (entries written in one transaction, as a paste does, share their
        // `created_at`: the id keeps their order the same on every read)
        let ranges = ranges_expr_of_s();
        let visible = Rules::Entries.visible();
        let rows: Vec<EntryRow> = sqlx::query_as(&format!(
            "SELECT r.id, r.employee_id, r.start_date, r.kind, r.frequency, r.until_date, \
                    r.include_holidays, r.published_at IS NOT NULL AS published, r.removes, \
                    r.shift_id, s.name AS shift_name, s.color, s.description, \
                    CASE WHEN r.shift_id IS NULL THEN ARRAY[]::time[] \
                         ELSE ({ranges}) END AS ranges, r.created_at \
             FROM shift_entry_rules r \
             LEFT JOIN shifts s ON s.tenant_id = r.tenant_id AND s.id = r.shift_id \
             WHERE r.tenant_id = $1 AND r.employee_id = ANY($2) \
               AND r.start_date <= $4 AND (r.until_date IS NULL OR r.until_date >= $3) \
               AND {visible} \
             ORDER BY r.start_date, r.created_at, r.id"
        ))
        .bind(tenant_id)
        .bind(&ids)
        .bind(from)
        .bind(to)
        .bind(drafts)
        .fetch_all(&mut *conn)
        .await?;
        for row in rows.into_iter().filter_map(entry_of) {
            loaded.entries.entry(row.employee_id).or_default().push(row);
        }

        // …and the legacy `shift_assignments` of migration 0004, which are
        // published manual shift entries: the old grid and the new one read
        // the same story.
        let rows: Vec<EntryRow> = sqlx::query_as(&format!(
            "SELECT NULL::uuid AS id, sa.employee_id, sa.date AS start_date, 'shift' AS kind, \
                    'once' AS frequency, NULL::date AS until_date, \
                    TRUE AS include_holidays, TRUE AS published, FALSE AS removes, \
                    sa.shift_id, s.name AS shift_name, s.color, s.description, {RANGES_OF_S}, \
                    NULL::timestamptz AS created_at \
             FROM shift_assignments sa \
             JOIN shifts s ON s.id = sa.shift_id AND s.tenant_id = sa.tenant_id \
             WHERE sa.tenant_id = $1 AND sa.employee_id = ANY($2) \
               AND sa.date BETWEEN $3 AND $4 \
             ORDER BY sa.date"
        ))
        .bind(tenant_id)
        .bind(&ids)
        .bind(from)
        .bind(to)
        .fetch_all(&mut *conn)
        .await?;
        for row in rows.into_iter().filter_map(entry_of) {
            loaded.entries.entry(row.employee_id).or_default().push(row);
        }

        // The pattern assignments covering the range, and the days of their
        // cycles.
        let rows: Vec<AssignmentRow> = sqlx::query_as(&format!(
            "SELECT r.id, r.employee_id, r.pattern_id, p.name AS pattern_name, r.start_date, \
                    r.repeat_cycle, r.until_date, r.include_holidays, \
                    r.published_at IS NOT NULL AS published, r.removes \
             FROM shift_pattern_assignments r \
             JOIN shift_patterns p ON p.tenant_id = r.tenant_id AND p.id = r.pattern_id \
             WHERE r.tenant_id = $1 AND r.employee_id = ANY($2) \
               AND r.start_date <= $4 AND (r.until_date IS NULL OR r.until_date >= $3) \
               AND {visible} \
             ORDER BY r.start_date, r.created_at, r.id",
            visible = Rules::Assignments.visible()
        ))
        .bind(tenant_id)
        .bind(&ids)
        .bind(from)
        .bind(to)
        .bind(drafts)
        .fetch_all(&mut *conn)
        .await?;
        let pattern_ids: Vec<Uuid> = rows.iter().map(|row| row.pattern_id).collect();
        let mut days: HashMap<Uuid, Vec<PatternDay>> = HashMap::new();
        if !pattern_ids.is_empty() {
            days = pattern_days(&mut *conn, tenant_id, Some(&pattern_ids)).await?;
        }
        let nothing: Vec<PatternDay> = Vec::new();
        for row in rows {
            let cycle = days.get(&row.pattern_id).unwrap_or(&nothing).clone();
            loaded
                .patterns
                .entry(row.employee_id)
                .or_default()
                .push(PatternAssignment {
                    id: row.id,
                    employee_id: row.employee_id,
                    pattern_id: row.pattern_id,
                    pattern_name: row.pattern_name,
                    start: row.start_date,
                    cycle,
                    repeat: row.repeat_cycle,
                    until: row.until_date,
                    include_holidays: row.include_holidays,
                    published: row.published,
                    removes: row.removes,
                });
        }

        // The company's holidays of the range.
        let holidays =
            crate::leaves::holidays::ssr::between(&mut *conn, tenant_id, from, to).await?;
        for holiday in holidays {
            loaded.holidays.insert(holiday.day, holiday.name);
        }

        // The approved leaves of those people, day by day.
        let rows: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT employee_id, start_date, end_date FROM leave_requests \
             WHERE tenant_id = $1 AND status = 'approved' AND employee_id = ANY($2) \
               AND start_date <= $4 AND end_date >= $3",
        )
        .bind(tenant_id)
        .bind(&ids)
        .bind(from)
        .bind(to)
        .fetch_all(&mut *conn)
        .await?;
        for (employee_id, start, end) in rows {
            for date in dates_between(start.max(from), end.min(to)) {
                loaded.leaves.insert((employee_id, date));
            }
        }

        Ok(loaded)
    }

    /// Every date from `from` to `to`, both included.
    fn dates_between(from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let mut dates = Vec::new();
        let mut date = from;
        while date <= to {
            dates.push(date);
            let Some(next) = date.succ_opt() else {
                break;
            };
            date = next;
        }
        dates
    }

    /// The unpublished changes ("Publicar (n)") of `employees`, or of the
    /// whole company when it is `None`: every draft is one change (a new
    /// rule, an edit or a deletion).
    pub async fn draft_count(
        pool: &PgPool,
        tenant_id: Uuid,
        employees: Option<&[Uuid]>,
    ) -> Result<i64, ServerFnError> {
        let (entries, assignments): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM shift_entry_rules \
                     WHERE tenant_id = $1 AND published_at IS NULL \
                       AND ($2::uuid[] IS NULL OR employee_id = ANY($2))), \
                    (SELECT COUNT(*) FROM shift_pattern_assignments \
                     WHERE tenant_id = $1 AND published_at IS NULL \
                       AND ($2::uuid[] IS NULL OR employee_id = ANY($2)))",
        )
        .bind(tenant_id)
        .bind(employees)
        .fetch_one(pool)
        .await?;
        Ok(entries + assignments)
    }

    /// Publishes the drafts of `rules` (only draft `only`, when it is
    /// given; only those of `employees`, when they are given) and returns
    /// how many there were. A draft that replaces a published row retires
    /// it; a removal goes with the row it removes.
    async fn publish_drafts(
        conn: &mut sqlx::PgConnection,
        rules: Rules,
        tenant_id: Uuid,
        only: Option<Uuid>,
        employees: Option<&[Uuid]>,
    ) -> Result<i64, ServerFnError> {
        let table = rules.table();
        let drafts: Vec<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(&format!(
            "SELECT id, replaces_id, removes FROM {table} \
             WHERE tenant_id = $1 AND published_at IS NULL AND ($2::uuid IS NULL OR id = $2) \
               AND ($3::uuid[] IS NULL OR employee_id = ANY($3))"
        ))
        .bind(tenant_id)
        .bind(only)
        .bind(employees)
        .fetch_all(&mut *conn)
        .await?;
        let removed: Vec<Uuid> = drafts
            .iter()
            .filter(|(_, _, removes)| *removes)
            .filter_map(|(_, replaces, _)| *replaces)
            .collect();
        let kept: Vec<Uuid> = drafts
            .iter()
            .filter(|(_, _, removes)| !removes)
            .map(|(id, _, _)| *id)
            .collect();
        let replaced: Vec<Uuid> = drafts
            .iter()
            .filter(|(_, _, removes)| !removes)
            .filter_map(|(_, replaces, _)| *replaces)
            .collect();
        // The rows a removal deletes (the removal goes with them, ON DELETE
        // CASCADE)…
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE tenant_id = $1 AND id = ANY($2)"
        ))
        .bind(tenant_id)
        .bind(&removed)
        .execute(&mut *conn)
        .await?;
        // …the drafts that stay, published and no longer replacing anything…
        sqlx::query(&format!(
            "UPDATE {table} SET published_at = now(), replaces_id = NULL \
             WHERE tenant_id = $1 AND id = ANY($2)"
        ))
        .bind(tenant_id)
        .bind(&kept)
        .execute(&mut *conn)
        .await?;
        // …and the published versions they replace, retired.
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE tenant_id = $1 AND id = ANY($2)"
        ))
        .bind(tenant_id)
        .bind(&replaced)
        .execute(&mut *conn)
        .await?;
        Ok(drafts.len() as i64)
    }

    /// Publishes every pending change `view` may write (the company's for
    /// RR.HH., the team's for a leader) in one batch and returns how many
    /// there were.
    pub async fn publish(pool: &PgPool, tenant_id: Uuid, view: View) -> Result<i64, ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let people = view.publishes(&mut tx, tenant_id).await?;
        let people = people.as_deref();
        let entries = publish_drafts(&mut tx, Rules::Entries, tenant_id, None, people).await?;
        let assignments =
            publish_drafts(&mut tx, Rules::Assignments, tenant_id, None, people).await?;
        tx.commit().await?;
        Ok(entries + assignments)
    }

    /// A stored rule and where it stands: a draft (that may replace a
    /// published row) or a published row (that may have a pending draft).
    struct Stored {
        rules: Rules,
        id: Uuid,
        /// The legajo the rule is about.
        employee: Uuid,
        published: bool,
        replaces: Option<Uuid>,
        /// The draft replacing it, when it is published and has one.
        pending: Option<Uuid>,
    }

    impl Stored {
        /// The pending change of the rule: the draft itself, or the draft
        /// replacing the published row.
        fn change(&self) -> Option<Uuid> {
            if self.published {
                self.pending
            } else {
                Some(self.id)
            }
        }
    }

    /// The rule `raw_id` of `rules`, or `None` when the tenant has no such
    /// row there.
    async fn stored_in(
        conn: &mut sqlx::PgConnection,
        rules: Rules,
        tenant_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Stored>, ServerFnError> {
        let table = rules.table();
        let row: Option<(Uuid, bool, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(&format!(
            "SELECT r.employee_id, r.published_at IS NOT NULL, r.replaces_id, \
                    (SELECT d.id FROM {table} d \
                     WHERE d.tenant_id = r.tenant_id AND d.replaces_id = r.id) \
             FROM {table} r WHERE r.id = $1 AND r.tenant_id = $2"
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?;
        Ok(row.map(|(employee, published, replaces, pending)| Stored {
            rules,
            id,
            employee,
            published,
            replaces,
            pending,
        }))
    }

    /// The rule `raw_id` of `rules`, or [`ENTRY_NOT_FOUND`] (another
    /// company's id too); refused when `view` may not write its person.
    async fn stored(
        conn: &mut sqlx::PgConnection,
        rules: Rules,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
    ) -> Result<Stored, ServerFnError> {
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| ServerFnError::new(ENTRY_NOT_FOUND))?;
        let stored = stored_in(conn, rules, tenant_id, id)
            .await?
            .ok_or_else(|| ServerFnError::new(ENTRY_NOT_FOUND))?;
        view.confirm_writes(conn, tenant_id, &[stored.employee])
            .await?;
        Ok(stored)
    }

    /// The entry or pattern assignment `raw_id`, or [`ENTRY_NOT_FOUND`];
    /// refused when `view` may not write its person.
    async fn stored_any(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
    ) -> Result<Stored, ServerFnError> {
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| ServerFnError::new(ENTRY_NOT_FOUND))?;
        for rules in [Rules::Entries, Rules::Assignments] {
            if let Some(stored) = stored_in(conn, rules, tenant_id, id).await? {
                view.confirm_writes(conn, tenant_id, &[stored.employee])
                    .await?;
                return Ok(stored);
            }
        }
        Err(ServerFnError::new(ENTRY_NOT_FOUND))
    }

    /// A draft copy of the published row `id` that replaces it (and removes
    /// it, when `removes`); returns the copy's id.
    async fn draft_copy(
        conn: &mut sqlx::PgConnection,
        rules: Rules,
        tenant_id: Uuid,
        id: Uuid,
        removes: bool,
    ) -> Result<Uuid, ServerFnError> {
        let (table, columns) = (rules.table(), rules.columns());
        let copy = sqlx::query_scalar(&format!(
            "INSERT INTO {table} (tenant_id, replaces_id, removes, {columns}) \
             SELECT tenant_id, id, $3, {columns} FROM {table} WHERE id = $1 AND tenant_id = $2 \
             RETURNING id"
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(removes)
        .fetch_one(conn)
        .await?;
        Ok(copy)
    }

    /// The draft an edit of `stored` writes: a draft is edited in place, a
    /// published row through its pending draft or a new copy replacing it,
    /// so the person keeps the published version until it is published.
    async fn draft_to_edit(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        stored: &Stored,
    ) -> Result<Uuid, ServerFnError> {
        match stored.change() {
            Some(draft) => Ok(draft),
            None => draft_copy(conn, stored.rules, tenant_id, stored.id, false).await,
        }
    }

    /// Publishes the pending change of one entry or pattern assignment;
    /// returns 1, or 0 when it had nothing pending.
    pub async fn publish_change(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
    ) -> Result<i64, ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let stored = stored_any(&mut tx, tenant_id, view, raw_id).await?;
        let published = match stored.change() {
            Some(draft) => {
                publish_drafts(&mut tx, stored.rules, tenant_id, Some(draft), None).await?
            }
            None => 0,
        };
        tx.commit().await?;
        Ok(published)
    }

    /// Discards the pending change of one entry or pattern assignment: the
    /// draft is deleted, so a new rule disappears and an edit or a deletion
    /// falls back to the published version. Returns 1, or 0 when nothing
    /// was pending.
    pub async fn discard_change(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
    ) -> Result<i64, ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let stored = stored_any(&mut tx, tenant_id, view, raw_id).await?;
        let discarded = match stored.change() {
            Some(draft) => sqlx::query(&format!(
                "DELETE FROM {} WHERE id = $1 AND tenant_id = $2",
                stored.rules.table()
            ))
            .bind(draft)
            .bind(tenant_id)
            .execute(&mut *tx)
            .await?
            .rows_affected() as i64,
            None => 0,
        };
        tx.commit().await?;
        Ok(discarded)
    }

    /// Deletes a manual entry. One never published goes away; a published
    /// one gets a draft that removes it (replacing any pending edit), and
    /// the person keeps it until that draft is published.
    pub async fn delete_shift_entry(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
    ) -> Result<(), ServerFnError> {
        let mut tx = locked(pool, tenant_id).await?;
        let stored = stored(&mut tx, Rules::Entries, tenant_id, view, raw_id).await?;
        delete_entry_locked(&mut tx, tenant_id, &stored).await?;
        tx.commit().await?;
        Ok(())
    }

    /// [`delete_shift_entry`] of a stored entry, on the caller's
    /// transaction.
    async fn delete_entry_locked(
        tx: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        stored: &Stored,
    ) -> Result<(), ServerFnError> {
        let published = if stored.published {
            Some(stored.id)
        } else {
            stored.replaces
        };
        match published {
            None => {
                sqlx::query("DELETE FROM shift_entry_rules WHERE id = $1 AND tenant_id = $2")
                    .bind(stored.id)
                    .bind(tenant_id)
                    .execute(&mut *tx)
                    .await?;
            }
            Some(published) => {
                sqlx::query(
                    "DELETE FROM shift_entry_rules WHERE tenant_id = $1 AND replaces_id = $2",
                )
                .bind(tenant_id)
                .bind(published)
                .execute(&mut *tx)
                .await?;
                draft_copy(tx, Rules::Entries, tenant_id, published, true).await?;
            }
        }
        Ok(())
    }

    /// The days of `ids` from `from` to `to` as RR.HH. sees them (drafts
    /// included), keyed by person and date, read on the caller's
    /// transaction: what copy and paste reads before it writes.
    pub(crate) async fn admin_days(
        tx: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<HashMap<(Uuid, NaiveDate), DaySchedule>, ServerFnError> {
        let loaded = load(tx, tenant_id, ids, from, to, true).await?;
        let nothing: Vec<ShiftEntry> = Vec::new();
        let no_patterns: Vec<PatternAssignment> = Vec::new();
        let mut days = HashMap::new();
        for id in ids {
            for date in dates_between(from, to) {
                let facts = DayFacts {
                    date,
                    holiday: loaded.holidays.get(&date).map(String::as_str),
                    on_leave: loaded.leaves.contains(&(*id, date)),
                    entries: loaded.entries.get(id).unwrap_or(&nothing),
                    patterns: loaded.patterns.get(id).unwrap_or(&no_patterns),
                };
                days.insert((*id, date), resolve(*id, &facts));
            }
        }
        Ok(days)
    }

    /// Makes `employee_id`'s `date` hold exactly `shifts` (or a rest day,
    /// when `rest`), as drafts: the one-off entries of that date go the way
    /// "Eliminar" takes them (a draft disappears, a published one gets a
    /// removal draft) and one-off entries of what is pasted take their
    /// place, landing on a holiday too. A repetition or a pattern covering
    /// the date stays, and the one-off entry decides the day.
    pub(crate) async fn replace_day(
        tx: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        date: NaiveDate,
        shifts: &[Uuid],
        rest: bool,
    ) -> Result<(), ServerFnError> {
        let once: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT r.id FROM shift_entry_rules r \
             WHERE r.tenant_id = $1 AND r.employee_id = $2 AND r.start_date = $3 \
               AND r.frequency = 'once' AND {current}",
            current = Rules::Entries.current()
        ))
        .bind(tenant_id)
        .bind(employee_id)
        .bind(date)
        .fetch_all(&mut *tx)
        .await?;
        for id in once {
            if let Some(stored) = stored_in(tx, Rules::Entries, tenant_id, id).await? {
                delete_entry_locked(tx, tenant_id, &stored).await?;
            }
        }
        let day = |kind: EntryKind, shift_id: Option<Uuid>| EntryValues {
            start: date,
            kind,
            shift_id,
            frequency: Frequency::Once,
            until: None,
            include_holidays: true,
        };
        if rest {
            insert_entries(tx, tenant_id, &[employee_id], &day(EntryKind::Rest, None)).await?;
        }
        for shift in shifts {
            insert_entries(
                tx,
                tenant_id,
                &[employee_id],
                &day(EntryKind::Shift, Some(*shift)),
            )
            .await?;
        }
        Ok(())
    }

    /// The shift `details` names, created first when it is armed from
    /// scratch: an ad hoc shift joins the repository, as the reference does,
    /// so only RR.HH. arms one ([`View::confirm_repository`]).
    /// An archived shift is refused ([`SHIFT_ARCHIVED`]) unless it is
    /// `current`, the one the edited entry already has.
    async fn shift_of_details(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        view: View,
        details: &super::super::schedule::ValidShiftDetails,
        current: Option<Uuid>,
    ) -> Result<Option<Uuid>, ServerFnError> {
        match (&details.shift_id, &details.new_shift) {
            (Some(raw), _) => {
                let (id, _, archived) = find(conn, tenant_id, raw).await?;
                if archived && current != Some(id) {
                    return Err(ServerFnError::new(SHIFT_ARCHIVED));
                }
                Ok(Some(id))
            }
            (None, Some(new_shift)) => {
                view.confirm_repository()?;
                Ok(Some(create_locked(conn, tenant_id, new_shift).await?))
            }
            (None, None) => Ok(None),
        }
    }

    /// Every legajo of `employees` must be one of the company's.
    async fn confirm_employees(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        employees: &[Uuid],
    ) -> Result<(), ServerFnError> {
        let wanted: HashSet<Uuid> = employees.iter().copied().collect();
        let wanted: Vec<Uuid> = wanted.into_iter().collect();
        let found: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM employees WHERE tenant_id = $1 AND id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(&wanted)
        .fetch_one(conn)
        .await?;
        if found as usize != wanted.len() {
            return Err(ServerFnError::new(
                super::super::schedule::EMPLOYEE_NOT_FOUND,
            ));
        }
        Ok(())
    }

    /// What a manual entry of the schedule says, once checked.
    struct EntryValues {
        start: NaiveDate,
        kind: EntryKind,
        /// The shift of a [`EntryKind::Shift`] entry.
        shift_id: Option<Uuid>,
        frequency: Frequency,
        until: Option<NaiveDate>,
        include_holidays: bool,
    }

    /// Writes one entry of `values` for each of `employees` who does not
    /// hold that same rule already (a double submit or a retry is a no-op);
    /// returns how many were written.
    async fn insert_entries(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        employees: &[Uuid],
        values: &EntryValues,
    ) -> Result<i64, ServerFnError> {
        let written = sqlx::query(&format!(
            "INSERT INTO shift_entry_rules \
                 (tenant_id, employee_id, start_date, kind, shift_id, frequency, until_date, \
                  include_holidays) \
             SELECT $1, e, $3, $4, $5, $6, $7, $8 FROM UNNEST($2::uuid[]) AS e \
             WHERE NOT EXISTS (SELECT 1 FROM shift_entry_rules r \
                 WHERE r.tenant_id = $1 AND r.employee_id = e AND r.start_date = $3 \
                   AND r.kind = $4 AND r.shift_id IS NOT DISTINCT FROM $5 \
                   AND r.frequency = $6 AND r.until_date IS NOT DISTINCT FROM $7 \
                   AND r.include_holidays = $8 AND {current})",
            current = Rules::Entries.current()
        ))
        .bind(tenant_id)
        .bind(employees.to_vec())
        .bind(values.start)
        .bind(values.kind.as_str())
        .bind(values.shift_id)
        .bind(values.frequency.as_str())
        .bind(values.until)
        .bind(values.include_holidays)
        .execute(conn)
        .await?
        .rows_affected();
        Ok(written as i64)
    }

    /// Assigns a shift to people, from the repository or armed from scratch.
    pub async fn assign_shift(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        input: &super::ShiftEntryInput,
    ) -> Result<i64, ServerFnError> {
        let valid =
            super::super::schedule::validate_shift_entry(input).map_err(ServerFnError::new)?;
        let details = &valid.details;
        if details.shift_id.is_none() && details.new_shift.is_none() {
            return Err(ServerFnError::new(SHIFT_REQUIRED));
        }
        let mut tx = locked(pool, tenant_id).await?;
        view.confirm_writes(&mut tx, tenant_id, &valid.employees)
            .await?;
        let shift_id = shift_of_details(&mut tx, tenant_id, view, details, None).await?;
        let written = insert_entries(
            &mut tx,
            tenant_id,
            &valid.employees,
            &EntryValues {
                start: details.start,
                kind: EntryKind::Shift,
                shift_id,
                frequency: details.frequency,
                until: details.until,
                include_holidays: details.include_holidays,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(written)
    }

    /// Assigns a rest day to people.
    pub async fn assign_rest(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        input: &super::RestDayInput,
    ) -> Result<i64, ServerFnError> {
        let valid = validate_rest_day(input).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        view.confirm_writes(&mut tx, tenant_id, &valid.employees)
            .await?;
        let written = insert_entries(
            &mut tx,
            tenant_id,
            &valid.employees,
            &EntryValues {
                start: valid.start,
                kind: EntryKind::Rest,
                shift_id: None,
                frequency: valid.frequency,
                until: valid.until,
                include_holidays: true,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(written)
    }

    /// Marks a date as explicitly empty for people.
    pub async fn clear_day(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        input: &DayClearInput,
    ) -> Result<i64, ServerFnError> {
        let valid = validate_day_off(&input.employee_ids, &input.date, "", "")
            .map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        view.confirm_writes(&mut tx, tenant_id, &valid.employees)
            .await?;
        let written = insert_entries(
            &mut tx,
            tenant_id,
            &valid.employees,
            &EntryValues {
                start: valid.start,
                kind: EntryKind::Empty,
                shift_id: None,
                frequency: valid.frequency,
                until: valid.until,
                include_holidays: true,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(written)
    }

    /// Assigns a pattern to people from a date.
    pub async fn assign_pattern(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        input: &super::PatternAssignmentInput,
    ) -> Result<i64, ServerFnError> {
        let valid = validate_pattern_assignment(input).map_err(ServerFnError::new)?;
        let details = &valid.details;
        let mut tx = locked(pool, tenant_id).await?;
        view.confirm_writes(&mut tx, tenant_id, &valid.employees)
            .await?;
        let (pattern_id, _, archived) =
            find_pattern(&mut tx, tenant_id, &details.pattern_id).await?;
        if archived {
            return Err(ServerFnError::new(PATTERN_ARCHIVED));
        }
        // Somebody who already holds this same assignment gets no second one.
        let written = sqlx::query(&format!(
            "INSERT INTO shift_pattern_assignments \
                 (tenant_id, employee_id, pattern_id, start_date, repeat_cycle, until_date, \
                  include_holidays) \
             SELECT $1, e, $3, $4, $5, $6, $7 FROM UNNEST($2::uuid[]) AS e \
             WHERE NOT EXISTS (SELECT 1 FROM shift_pattern_assignments r \
                 WHERE r.tenant_id = $1 AND r.employee_id = e AND r.pattern_id = $3 \
                   AND r.start_date = $4 AND r.repeat_cycle = $5 \
                   AND r.until_date IS NOT DISTINCT FROM $6 AND r.include_holidays = $7 \
                   AND {current})",
            current = Rules::Assignments.current()
        ))
        .bind(tenant_id)
        .bind(valid.employees.clone())
        .bind(pattern_id)
        .bind(details.start)
        .bind(details.repeat)
        .bind(details.until)
        .bind(details.include_holidays)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok(written as i64)
    }

    /// Changes a manual entry. A draft is changed in place; a published one
    /// gets a draft that replaces it, so the person keeps seeing it until
    /// the change is published. Only a shift entry carries a shift, so the
    /// shift of a rest or empty entry is left alone.
    pub async fn update_shift_entry(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
        details: &super::ShiftEntryDetails,
    ) -> Result<(), ServerFnError> {
        let valid = validate_shift_details(details).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        update_entry_locked(&mut tx, tenant_id, view, raw_id, &valid).await?;
        tx.commit().await?;
        Ok(())
    }

    /// [`update_shift_entry`] on the caller's transaction, which already
    /// holds the catalog lock.
    async fn update_entry_locked(
        tx: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
        valid: &super::super::schedule::ValidShiftDetails,
    ) -> Result<(), ServerFnError> {
        let stored = stored(tx, Rules::Entries, tenant_id, view, raw_id).await?;
        let (kind, current): (String, Option<Uuid>) =
            sqlx::query_as("SELECT kind, shift_id FROM shift_entry_rules WHERE id = $1")
                .bind(stored.id)
                .fetch_one(&mut *tx)
                .await?;
        let shift_id = if EntryKind::parse(&kind) == Some(EntryKind::Shift) {
            match shift_of_details(tx, tenant_id, view, valid, current).await? {
                Some(shift_id) => Some(shift_id),
                None => return Err(ServerFnError::new(SHIFT_REQUIRED)),
            }
        } else {
            None
        };
        let draft = draft_to_edit(tx, tenant_id, &stored).await?;
        sqlx::query(
            "UPDATE shift_entry_rules \
             SET start_date = $3, frequency = $4, until_date = $5, include_holidays = $6, \
                 shift_id = CASE WHEN kind = 'shift' THEN $7 ELSE shift_id END, \
                 removes = false \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(draft)
        .bind(tenant_id)
        .bind(valid.start)
        .bind(valid.frequency.as_str())
        .bind(valid.until)
        .bind(valid.include_holidays)
        .bind(shift_id)
        .execute(&mut *tx)
        .await?;
        Ok(())
    }

    /// Changes a pattern assignment, the way [`update_shift_entry`] changes
    /// an entry. An archived pattern is refused unless it is the one the
    /// assignment already has.
    pub async fn update_pattern_assignment(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
        details: &super::PatternAssignmentDetails,
    ) -> Result<(), ServerFnError> {
        let valid = validate_pattern_details(details).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        update_assignment_locked(&mut tx, tenant_id, view, raw_id, &valid).await?;
        tx.commit().await?;
        Ok(())
    }

    /// [`update_pattern_assignment`] on the caller's transaction, which
    /// already holds the catalog lock.
    async fn update_assignment_locked(
        tx: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        view: View,
        raw_id: &str,
        valid: &super::super::schedule::ValidPatternDetails,
    ) -> Result<(), ServerFnError> {
        let stored = stored(tx, Rules::Assignments, tenant_id, view, raw_id).await?;
        let current: Uuid =
            sqlx::query_scalar("SELECT pattern_id FROM shift_pattern_assignments WHERE id = $1")
                .bind(stored.id)
                .fetch_one(&mut *tx)
                .await?;
        let (pattern_id, _, archived) = find_pattern(tx, tenant_id, &valid.pattern_id).await?;
        if archived && pattern_id != current {
            return Err(ServerFnError::new(PATTERN_ARCHIVED));
        }
        let draft = draft_to_edit(tx, tenant_id, &stored).await?;
        sqlx::query(
            "UPDATE shift_pattern_assignments \
             SET pattern_id = $3, start_date = $4, repeat_cycle = $5, until_date = $6, \
                 include_holidays = $7, removes = false \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(draft)
        .bind(tenant_id)
        .bind(pattern_id)
        .bind(valid.start)
        .bind(valid.repeat)
        .bind(valid.until)
        .bind(valid.include_holidays)
        .execute(&mut *tx)
        .await?;
        Ok(())
    }

    /// "Editar turno": the shift's own fields and the rule of the day in one
    /// transaction. Every field is checked before anything is written, and
    /// a refusal of any part (an entry that is not the company's, a name
    /// already taken) rolls the whole edit back, so the page never shows an
    /// error over a half-saved edit. The shift's own fields are the
    /// repository's, so only RR.HH. changes them.
    pub async fn save_edit(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
        edit: &super::ScheduleEdit,
    ) -> Result<(), ServerFnError> {
        if edit.shift.is_some() {
            view.confirm_repository()?;
        }
        let shift = edit
            .shift
            .as_ref()
            .map(super::super::server::ssr::validate)
            .transpose()?;
        let entry = edit
            .entry
            .as_ref()
            .map(validate_shift_details)
            .transpose()
            .map_err(ServerFnError::new)?;
        let pattern = edit
            .pattern
            .as_ref()
            .map(validate_pattern_details)
            .transpose()
            .map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        if let Some(shift) = &shift {
            super::super::server::ssr::update_locked(&mut tx, tenant_id, &edit.shift_id, shift)
                .await?;
        }
        if let Some(entry) = &entry {
            update_entry_locked(&mut tx, tenant_id, view, &edit.id, entry).await?;
        }
        if let Some(pattern) = &pattern {
            update_assignment_locked(&mut tx, tenant_id, view, &edit.id, pattern).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

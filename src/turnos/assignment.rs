//! Server fns of the schedule (S9, S11, S13 and S14 of
//! `odd/tasks/asistencia.md`, T5a): assigning a shift, a rest day, an
//! explicit "empty" and a shift pattern to people, editing them, publishing
//! the pending changes and reading a week or a month of the grid.
//!
//! Only RR.HH. writes ([`crate::auth::Role::Admin`]); a leader reads their
//! own team, drafts included, and stays read-only until the product decides
//! who else may assign (L15). A legajo sees only themselves and only what is
//! published, so a draft never reaches the person it is about.
//!
//! The rules — precedence, repetition, holidays and conflicts — are pure and
//! live in [`super::schedule`]; this module only loads what they need,
//! writes what they store and scopes what each reader may see.

use leptos::prelude::*;

use super::schedule::{
    DayClearInput, PatternAssignmentDetails, PatternAssignmentInput, RestDayInput, ScheduleRange,
    ShiftEntryDetails, ShiftEntryInput,
};

// ---------------------------------------------------------------------------
// Writes (RR.HH. only)
// ---------------------------------------------------------------------------

/// Assigns one shift to people on a date, from the repository or armed from
/// scratch, repeating it when asked. Returns how many entries were created.
#[server]
pub async fn assign_shift_entries(input: ShiftEntryInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::assign_shift(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::logged("assign_shift_entries", admin.tenant_id, result.await)
}

/// Assigns a rest day to people on a date, repeating it when asked.
#[server]
pub async fn assign_rest_day(input: RestDayInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::assign_rest(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::logged("assign_rest_day", admin.tenant_id, result.await)
}

/// Marks a date as explicitly empty for people, which takes back the day a
/// shift pattern would fill.
#[server]
pub async fn clear_scheduled_day(input: DayClearInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::clear_day(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::logged("clear_scheduled_day", admin.tenant_id, result.await)
}

/// Assigns a shift pattern to people from a date: one cycle, or cycle after
/// cycle when it repeats.
#[server]
pub async fn assign_pattern(input: PatternAssignmentInput) -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::assign_pattern(&pool, admin.tenant_id, &input).await
    };
    crate::leaves::failures::logged("assign_pattern", admin.tenant_id, result.await)
}

/// Changes a manual entry of the schedule. The change goes back to draft:
/// the person sees it again only when it is published.
#[server]
pub async fn update_shift_entry(id: String, input: ShiftEntryDetails) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update_shift_entry(&pool, admin.tenant_id, &id, &input).await
    };
    crate::leaves::failures::logged("update_shift_entry", admin.tenant_id, result.await)
}

/// Changes a pattern assignment. The change goes back to draft, like any
/// other edit.
#[server]
pub async fn update_pattern_assignment(
    id: String,
    input: PatternAssignmentDetails,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::update_pattern_assignment(&pool, admin.tenant_id, &id, &input).await
    };
    crate::leaves::failures::logged("update_pattern_assignment", admin.tenant_id, result.await)
}

/// Publishes every pending change of the company in one batch, which is what
/// makes them visible to the people they are about. Returns how many changes
/// were published.
#[server]
pub async fn publish_schedule() -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::auth::Role;

    let admin = require_any_role(&[Role::Admin]).await?;
    let result = async {
        let pool = pool().await?;
        ssr::publish(&pool, admin.tenant_id).await
    };
    crate::leaves::failures::logged("publish_schedule", admin.tenant_id, result.await)
}

// ---------------------------------------------------------------------------
// Reads (every role, scoped by it)
// ---------------------------------------------------------------------------

/// The week `start_date` falls in (empty = the company's current week), for
/// the people the caller may see.
#[server]
pub async fn schedule_week(start_date: String) -> Result<ScheduleRange, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::turnos::schedule::{parse_date, DATE_INVALID};

    let user = require_user().await?;
    let start = match start_date.trim() {
        "" => None,
        raw => Some(parse_date(raw).map_err(|_| ServerFnError::new(DATE_INVALID))?),
    };
    let result = async {
        let pool = pool().await?;
        ssr::week(&pool, &user, start).await
    };
    crate::leaves::failures::logged("schedule_week", user.tenant_id, result.await)
}

/// The month `month` (`AAAA-MM`; empty = the company's current month), for
/// the people the caller may see.
#[server]
pub async fn schedule_month(month: String) -> Result<ScheduleRange, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::turnos::schedule::parse_month;

    let user = require_user().await?;
    let bounds = match month.trim() {
        "" => None,
        raw => Some(parse_month(raw).map_err(ServerFnError::new)?),
    };
    let result = async {
        let pool = pool().await?;
        ssr::month(&pool, &user, bounds).await
    };
    crate::leaves::failures::logged("schedule_month", user.tenant_id, result.await)
}

/// The database side of these server fns (also used by the tests, by the old
/// roster of `/panel/turnos` and by the line under the Reloj).
#[cfg(feature = "ssr")]
pub mod ssr {
    use super::super::schedule::{
        month_bounds, resolve, validate_day_off, validate_pattern_assignment,
        validate_pattern_details, validate_rest_day, validate_shift_details, DayClearInput,
        DayFacts, DaySchedule, EntryKind, Frequency, PatternAssignment, SchedulePerson,
        ScheduleRange, ScheduleShift, ShiftEntry, ENTRY_NOT_FOUND, SHIFT_REQUIRED,
    };
    use super::super::server::ssr::{
        create_locked, find, find_pattern, locked, pattern_days, ranges_expr_of_s,
    };
    use super::super::types::{PatternDay, ShiftRanges};
    use crate::auth::{AuthUser, Role};
    use crate::turnos::server::ssr::RANGES_OF_S;
    use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::{HashMap, HashSet};
    use uuid::Uuid;

    /// Which people a reader sees, and whether the drafts reach them.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum View {
        /// RR.HH.: every legajo of the company, drafts included.
        Admin,
        /// A leader's own reports, drafts included (read-only, L15).
        Team(Uuid),
        /// One legajo's own schedule: published entries only.
        Person(Uuid),
        /// A signed-in user without a legajo sees nobody.
        Nobody,
    }

    impl View {
        /// The view of `user`: RR.HH. sees everybody, a leader their reports
        /// and everybody else only themselves.
        pub fn of(user: &AuthUser) -> Self {
            match user.role {
                Role::Admin => View::Admin,
                Role::Leader => user.employee_id.map_or(View::Nobody, View::Team),
                Role::Employee => user.employee_id.map_or(View::Nobody, View::Person),
            }
        }

        /// Whether an unpublished change is visible to this reader.
        pub fn drafts(&self) -> bool {
            matches!(self, View::Admin | View::Team(_))
        }
    }

    /// The week `start` falls in: Monday to Sunday, from the company's clock
    /// when it is `None` (never the server's date).
    pub async fn week(
        pool: &PgPool,
        user: &AuthUser,
        start: Option<NaiveDate>,
    ) -> Result<ScheduleRange, ServerFnError> {
        let today = crate::leaves::clock::today(pool, user.tenant_id).await?;
        let (from, to) = super::super::schedule::week_of(start.unwrap_or(today));
        range(pool, user, from, to).await
    }

    /// The month `bounds`: its first and last day, from the company's clock
    /// when they are `None`.
    pub async fn month(
        pool: &PgPool,
        user: &AuthUser,
        bounds: Option<(NaiveDate, NaiveDate)>,
    ) -> Result<ScheduleRange, ServerFnError> {
        let (from, to) = match bounds {
            Some(bounds) => bounds,
            None => {
                use chrono::Datelike;
                let today = crate::leaves::clock::today(pool, user.tenant_id).await?;
                month_bounds(today.year(), today.month()).unwrap_or((today, today))
            }
        };
        range(pool, user, from, to).await
    }

    /// The schedule of `from`..`to` for the people `user` may see.
    pub async fn range(
        pool: &PgPool,
        user: &AuthUser,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<ScheduleRange, ServerFnError> {
        range_for(pool, user.tenant_id, View::of(user), from, to).await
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
        // The pending changes are RR.HH.'s counter: a legajo is never told
        // how many drafts the company holds.
        let drafts = if view.drafts() {
            draft_count(pool, tenant_id).await?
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
        };
        if people.is_empty() {
            return Ok(range);
        }
        let ids: Vec<Uuid> = people.iter().map(|person| person.id).collect();
        let loaded = load(pool, tenant_id, &ids, from, to, view.drafts()).await?;
        let dates = dates_between(from, to);
        let nothing: Vec<ShiftEntry> = Vec::new();
        let no_patterns: Vec<PatternAssignment> = Vec::new();
        for person in &people {
            let entries = loaded.entries.get(&person.id).unwrap_or(&nothing);
            let patterns = loaded.patterns.get(&person.id).unwrap_or(&no_patterns);
            for date in &dates {
                let facts = DayFacts {
                    date: *date,
                    holiday: loaded.holidays.get(date).map(String::as_str),
                    on_leave: loaded.leaves.contains(&(person.id, *date)),
                    entries,
                    patterns,
                };
                range.days.push(resolve(person.id, &facts));
            }
        }
        range.conflicts = range.days.iter().filter(|day| day.conflicts()).count() as i64;
        range.people = people;
        Ok(range)
    }

    /// One legajo's day, as the line under the Reloj reads it: published
    /// entries only, since it is the person's own view.
    pub async fn day_of(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        date: NaiveDate,
    ) -> Result<DaySchedule, ServerFnError> {
        let loaded = load(pool, tenant_id, &[employee_id], date, date, false).await?;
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

    /// The people `view` reaches, in display order.
    async fn people(
        pool: &PgPool,
        tenant_id: Uuid,
        view: View,
    ) -> Result<Vec<SchedulePerson>, ServerFnError> {
        let (scope, bind): (&str, Option<Uuid>) = match view {
            View::Admin => ("", None),
            View::Team(manager) => (" AND e.manager_id = $2", Some(manager)),
            View::Person(id) => (" AND e.id = $2", Some(id)),
            View::Nobody => return Ok(Vec::new()),
        };
        let sql = format!(
            "SELECT e.id, (e.first_name || ' ' || e.last_name) AS name \
             FROM employees e WHERE e.tenant_id = $1{scope} \
             ORDER BY e.last_name, e.first_name"
        );
        let mut query = sqlx::query_as::<_, (Uuid, String)>(&sql).bind(tenant_id);
        if let Some(bind) = bind {
            query = query.bind(bind);
        }
        let rows = query.fetch_all(pool).await?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| SchedulePerson { id, name })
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

    /// A stored manual entry, joined with its shift when it names one.
    #[derive(sqlx::FromRow)]
    struct EntryRow {
        employee_id: Uuid,
        start_date: NaiveDate,
        kind: String,
        frequency: String,
        until_date: Option<NaiveDate>,
        include_holidays: bool,
        published: bool,
        shift_id: Option<Uuid>,
        shift_name: Option<String>,
        color: Option<String>,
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
            }),
            (EntryKind::Shift, _, _) => return None,
            _ => None,
        };
        Some(ShiftEntry {
            employee_id: row.employee_id,
            start: row.start_date,
            kind,
            frequency,
            until: row.until_date,
            include_holidays: row.include_holidays,
            published: row.published,
            shift,
            created_at: row.created_at,
        })
    }

    /// A stored pattern assignment.
    #[derive(sqlx::FromRow)]
    struct AssignmentRow {
        employee_id: Uuid,
        pattern_id: Uuid,
        start_date: NaiveDate,
        repeat_cycle: bool,
        until_date: Option<NaiveDate>,
        include_holidays: bool,
        published: bool,
    }

    /// Loads what resolving `from`..`to` for `ids` reads. Drafts are left
    /// out when the reader is the person.
    async fn load(
        pool: &PgPool,
        tenant_id: Uuid,
        ids: &[Uuid],
        from: NaiveDate,
        to: NaiveDate,
        drafts: bool,
    ) -> Result<Loaded, ServerFnError> {
        let mut loaded = Loaded::default();
        let mut conn = pool.acquire().await?;
        let ids: Vec<Uuid> = ids.to_vec();

        // The manual entries of the company: the ones of migration 0035…
        let ranges = ranges_expr_of_s();
        let rows: Vec<EntryRow> = sqlx::query_as(&format!(
            "SELECT r.employee_id, r.start_date, r.kind, r.frequency, r.until_date, \
                    r.include_holidays, r.published_at IS NOT NULL AS published, \
                    r.shift_id, s.name AS shift_name, s.color, \
                    CASE WHEN r.shift_id IS NULL THEN ARRAY[]::time[] \
                         ELSE ({ranges}) END AS ranges, r.created_at \
             FROM shift_entry_rules r \
             LEFT JOIN shifts s ON s.tenant_id = r.tenant_id AND s.id = r.shift_id \
             WHERE r.tenant_id = $1 AND r.employee_id = ANY($2) \
               AND r.start_date <= $4 AND (r.until_date IS NULL OR r.until_date >= $3) \
               AND ($5 OR r.published_at IS NOT NULL) \
             ORDER BY r.start_date, r.created_at"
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
            "SELECT sa.employee_id, sa.date AS start_date, 'shift' AS kind, \
                    'once' AS frequency, NULL::date AS until_date, \
                    TRUE AS include_holidays, TRUE AS published, \
                    sa.shift_id, s.name AS shift_name, s.color, {RANGES_OF_S}, \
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
        let rows: Vec<AssignmentRow> = sqlx::query_as(
            "SELECT a.employee_id, a.pattern_id, a.start_date, a.repeat_cycle, a.until_date, \
                    a.include_holidays, a.published_at IS NOT NULL AS published \
             FROM shift_pattern_assignments a \
             WHERE a.tenant_id = $1 AND a.employee_id = ANY($2) \
               AND a.start_date <= $4 AND (a.until_date IS NULL OR a.until_date >= $3) \
               AND ($5 OR a.published_at IS NOT NULL) \
             ORDER BY a.start_date, a.created_at",
        )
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
            days = pattern_days(&mut conn, tenant_id, Some(&pattern_ids)).await?;
        }
        let nothing: Vec<PatternDay> = Vec::new();
        for row in rows {
            let cycle = days.get(&row.pattern_id).unwrap_or(&nothing).clone();
            loaded
                .patterns
                .entry(row.employee_id)
                .or_default()
                .push(PatternAssignment {
                    employee_id: row.employee_id,
                    start: row.start_date,
                    cycle,
                    repeat: row.repeat_cycle,
                    until: row.until_date,
                    include_holidays: row.include_holidays,
                    published: row.published,
                });
        }

        // The company's holidays of the range.
        let holidays =
            crate::leaves::holidays::ssr::between(&mut conn, tenant_id, from, to).await?;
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

    /// The unpublished changes of the company: what "Publicar (n)" counts.
    pub async fn draft_count(pool: &PgPool, tenant_id: Uuid) -> Result<i64, ServerFnError> {
        let (entries, assignments): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM shift_entry_rules \
                     WHERE tenant_id = $1 AND published_at IS NULL), \
                    (SELECT COUNT(*) FROM shift_pattern_assignments \
                     WHERE tenant_id = $1 AND published_at IS NULL)",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await?;
        Ok(entries + assignments)
    }

    /// Publishes every pending change of the company in one batch and
    /// returns how many there were.
    pub async fn publish(pool: &PgPool, tenant_id: Uuid) -> Result<i64, ServerFnError> {
        let mut tx = pool.begin().await?;
        let entries = sqlx::query(
            "UPDATE shift_entry_rules SET published_at = now() \
             WHERE tenant_id = $1 AND published_at IS NULL",
        )
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let assignments = sqlx::query(
            "UPDATE shift_pattern_assignments SET published_at = now() \
             WHERE tenant_id = $1 AND published_at IS NULL",
        )
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok((entries + assignments) as i64)
    }

    /// The shift `details` names, created first when it is armed from
    /// scratch: an ad hoc shift joins the repository, as the reference does.
    async fn shift_of_details(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        details: &super::super::schedule::ValidShiftDetails,
    ) -> Result<Option<Uuid>, ServerFnError> {
        match (&details.shift_id, &details.new_shift) {
            (Some(raw), _) => Ok(Some(find(conn, tenant_id, raw).await?.0)),
            (None, Some(new_shift)) => Ok(Some(create_locked(conn, tenant_id, new_shift).await?)),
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

    /// Writes one entry of `values` for each of `employees`.
    async fn insert_entries(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        employees: &[Uuid],
        values: &EntryValues,
    ) -> Result<i64, ServerFnError> {
        let written = sqlx::query(
            "INSERT INTO shift_entry_rules \
                 (tenant_id, employee_id, start_date, kind, shift_id, frequency, until_date, \
                  include_holidays) \
             SELECT $1, e, $3, $4, $5, $6, $7, $8 FROM UNNEST($2::uuid[]) AS e",
        )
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
        input: &super::ShiftEntryInput,
    ) -> Result<i64, ServerFnError> {
        let valid =
            super::super::schedule::validate_shift_entry(input).map_err(ServerFnError::new)?;
        let details = &valid.details;
        if details.shift_id.is_none() && details.new_shift.is_none() {
            return Err(ServerFnError::new(SHIFT_REQUIRED));
        }
        let mut tx = locked(pool, tenant_id).await?;
        confirm_employees(&mut tx, tenant_id, &valid.employees).await?;
        let shift_id = shift_of_details(&mut tx, tenant_id, details).await?;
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
        input: &super::RestDayInput,
    ) -> Result<i64, ServerFnError> {
        let valid = validate_rest_day(input).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        confirm_employees(&mut tx, tenant_id, &valid.employees).await?;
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
        input: &DayClearInput,
    ) -> Result<i64, ServerFnError> {
        let valid = validate_day_off(&input.employee_ids, &input.date, "", "")
            .map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        confirm_employees(&mut tx, tenant_id, &valid.employees).await?;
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
        input: &super::PatternAssignmentInput,
    ) -> Result<i64, ServerFnError> {
        let valid = validate_pattern_assignment(input).map_err(ServerFnError::new)?;
        let details = &valid.details;
        let mut tx = locked(pool, tenant_id).await?;
        confirm_employees(&mut tx, tenant_id, &valid.employees).await?;
        let (pattern_id, _, _) = find_pattern(&mut tx, tenant_id, &details.pattern_id).await?;
        let written = sqlx::query(
            "INSERT INTO shift_pattern_assignments \
                 (tenant_id, employee_id, pattern_id, start_date, repeat_cycle, until_date, \
                  include_holidays) \
             SELECT $1, e, $3, $4, $5, $6, $7 FROM UNNEST($2::uuid[]) AS e",
        )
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

    /// The stored kind of a schedule entry, or [`ENTRY_NOT_FOUND`].
    async fn entry_kind(
        conn: &mut sqlx::PgConnection,
        tenant_id: Uuid,
        raw_id: &str,
    ) -> Result<EntryKind, ServerFnError> {
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| ServerFnError::new(ENTRY_NOT_FOUND))?;
        let kind: Option<(String,)> =
            sqlx::query_as("SELECT kind FROM shift_entry_rules WHERE id = $1 AND tenant_id = $2")
                .bind(id)
                .bind(tenant_id)
                .fetch_optional(conn)
                .await?;
        kind.as_ref()
            .and_then(|(kind,)| EntryKind::parse(kind))
            .ok_or_else(|| ServerFnError::new(ENTRY_NOT_FOUND))
    }

    /// Changes a manual entry; the change goes back to draft. Only a shift
    /// entry carries a shift, so the shift of a rest or empty entry is left
    /// alone.
    pub async fn update_shift_entry(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        details: &super::ShiftEntryDetails,
    ) -> Result<(), ServerFnError> {
        let valid = validate_shift_details(details).map_err(ServerFnError::new)?;
        let mut tx = locked(pool, tenant_id).await?;
        let kind = entry_kind(&mut tx, tenant_id, raw_id).await?;
        let shift_id = if kind == EntryKind::Shift {
            match shift_of_details(&mut tx, tenant_id, &valid).await? {
                Some(shift_id) => Some(shift_id),
                None => return Err(ServerFnError::new(SHIFT_REQUIRED)),
            }
        } else {
            None
        };
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| ServerFnError::new(ENTRY_NOT_FOUND))?;
        sqlx::query(
            "UPDATE shift_entry_rules \
             SET start_date = $3, frequency = $4, until_date = $5, include_holidays = $6, \
                 shift_id = CASE WHEN kind = 'shift' THEN $7 ELSE shift_id END, \
                 published_at = NULL \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(valid.start)
        .bind(valid.frequency.as_str())
        .bind(valid.until)
        .bind(valid.include_holidays)
        .bind(shift_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Changes a pattern assignment; the change goes back to draft.
    pub async fn update_pattern_assignment(
        pool: &PgPool,
        tenant_id: Uuid,
        raw_id: &str,
        details: &super::PatternAssignmentDetails,
    ) -> Result<(), ServerFnError> {
        let valid = validate_pattern_details(details).map_err(ServerFnError::new)?;
        let id = Uuid::parse_str(raw_id.trim()).map_err(|_| ServerFnError::new(ENTRY_NOT_FOUND))?;
        let mut tx = locked(pool, tenant_id).await?;
        let stored: Option<(Uuid,)> = sqlx::query_as(
            "SELECT pattern_id FROM shift_pattern_assignments WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await?;
        if stored.is_none() {
            return Err(ServerFnError::new(ENTRY_NOT_FOUND));
        }
        let (pattern_id, _, _) = find_pattern(&mut tx, tenant_id, &valid.pattern_id).await?;
        sqlx::query(
            "UPDATE shift_pattern_assignments \
             SET pattern_id = $3, start_date = $4, repeat_cycle = $5, until_date = $6, \
                 include_holidays = $7, published_at = NULL \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(pattern_id)
        .bind(valid.start)
        .bind(valid.repeat)
        .bind(valid.until)
        .bind(valid.include_holidays)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

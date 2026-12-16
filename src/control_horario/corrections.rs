//! Corrections of punches by authority (S7 and S15 of
//! `odd/tasks/asistencia.md`, T7; the record decided in L23).
//!
//! **Who corrects whose punches** ([`ssr::correct_at`]): RR.HH. (admin)
//! anybody of the company; a leader only their direct reports, with the
//! schedule's own team rule ([`crate::turnos::assignment::ssr::View`]) —
//! never their own punches; a collaborator nobody. A request that reaches
//! one person beyond that is refused whole, before anything is written.
//! The day editor ([`ssr::editor_at`]) is read by the same people.
//!
//! **What a correction does.** It adds a punch, changes the time of one, or
//! voids one, and never deletes nor rewrites a punch in place: changing the
//! time voids the punch and adds one of the same kind at the new time.
//! Every change is one row of `attendance_corrections` (migration 0037):
//! who, when, the reason, and the previous and new values. A voided punch
//! stays stored and the editor lists it as voided; every reader of the clock
//! reads only the effective ones.
//!
//! **What a correction may leave** ([`check_sequence`]). One request edits
//! one person's day with one reason ([`REASON_MAX`] characters at most) and
//! up to [`MAX_CHANGES`] changes, inside one transaction that holds the
//! clock's per-person lock, so a punch from the clock cannot interleave.
//! The person's effective punches around the day (the day before to the
//! day after, plus the phase before them and the first punch after them)
//! must still be a valid run after the change: no two entries in a row, no
//! exit before its entry, no pause or regreso outside a run (or a regreso
//! without its pause), no two punches at the same instant, no overlap with
//! another run of the person, and nothing in the future.
//!
//! **Which punches are the day's** ([`day_punches`]): the punches of the
//! runs whose entry falls on the day (a night run's exit the next morning
//! included, as the time control counts it), the day's punches that belong
//! to no run, and the punches a correction of that day voided.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::DayTotal;
use crate::attendance::marks::{ClockPhase, MarkKind};
use crate::turnos::schedule::SchedulePerson;

/// The longest reason, in characters (the reference's notes take 250).
pub const REASON_MAX: usize = 250;
/// The most changes one request may carry.
pub const MAX_CHANGES: usize = 20;

/// A request without a reason.
pub const REASON_REQUIRED: &str = "Escribí el motivo del cambio.";
/// A reason longer than [`REASON_MAX`].
pub const REASON_TOO_LONG: &str = "El motivo puede tener hasta 250 caracteres.";
/// A request without any change.
pub const NO_CHANGES: &str = "No hay cambios para guardar.";
/// A request with more than [`MAX_CHANGES`] changes.
pub const TOO_MANY_CHANGES: &str = "Podés guardar hasta 20 cambios por vez.";
/// A time that is not `hh:mm`.
pub const TIME_INVALID: &str = "La hora debe ser hh:mm.";
/// A punch that does not exist, is somebody else's or is not of the day.
pub const PUNCH_UNKNOWN: &str = "Ese marcaje no es de este día.";
/// A change of a punch that is already voided.
pub const PUNCH_VOIDED: &str = "Ese marcaje ya está anulado.";
/// The same punch twice in one request.
pub const PUNCH_REPEATED: &str = "No podés cambiar dos veces el mismo marcaje en un solo pedido.";
/// An entry while a run is still open, with one exit for both.
pub const TWO_ENTRIES: &str =
    "No puede haber dos entradas seguidas: falta la salida de la primera.";
/// An exit with no entry before it.
pub const EXIT_BEFORE_ENTRY: &str = "Una salida no puede quedar antes de su entrada.";
/// A pause or a regreso outside a run, or out of order.
pub const PAUSE_OUTSIDE: &str =
    "Las pausas tienen que quedar dentro de una jornada, cada una con su regreso.";
/// A punch after "now".
pub const IN_FUTURE: &str = "No podés cargar un marcaje en el futuro.";
/// A run that overlaps another run of the person.
pub const OVERLAP: &str = "La jornada se superpone con otra jornada de la persona.";
/// Two punches at the same instant.
pub const SAME_TIME: &str = "Ya hay otro marcaje a esa misma hora.";

/// One person's day: whose and which (`AAAA-MM-DD`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DayRef {
    pub employee: String,
    pub date: String,
}

/// One change of a request. Every time is `hh:mm` of the day edited, or of
/// the day after with `next_day` (a night run's exit).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PunchChange {
    /// A new punch.
    Add {
        kind: MarkKind,
        time: String,
        #[serde(default)]
        next_day: bool,
    },
    /// The punch `punch` at another time.
    Retime {
        punch: String,
        time: String,
        #[serde(default)]
        next_day: bool,
    },
    /// The punch `punch`, voided.
    Void { punch: String },
}

/// What the day editor sends: the day, the reason and the changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectionInput {
    pub day: DayRef,
    pub reason: String,
    pub changes: Vec<PunchChange>,
}

/// One punch of the day as the editor lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorPunch {
    pub id: Uuid,
    /// Wall-clock time in the company's zone.
    pub at: NaiveDateTime,
    pub kind: MarkKind,
    /// Voided by a correction: listed, never counted.
    pub voided: bool,
}

/// What a change of the record did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeAction {
    Add,
    Retime,
    Void,
}

impl ChangeAction {
    /// The value stored in `attendance_corrections.action`.
    pub const fn as_str(self) -> &'static str {
        match self {
            ChangeAction::Add => "add",
            ChangeAction::Retime => "retime",
            ChangeAction::Void => "void",
        }
    }

    /// The action stored under `value`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "add" => Some(ChangeAction::Add),
            "retime" => Some(ChangeAction::Retime),
            "void" => Some(ChangeAction::Void),
            _ => None,
        }
    }
}

/// One row of the day's record of changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeLine {
    /// When it was made, in the company's zone.
    pub when: NaiveDateTime,
    /// Who made it: their name, or their e-mail without a legajo.
    pub author: String,
    pub action: ChangeAction,
    pub kind: MarkKind,
    /// The punch's time before, and after (wall clock of the zone).
    pub before: Option<NaiveDateTime>,
    pub after: Option<NaiveDateTime>,
    pub reason: String,
}

/// The day editor: the day as the time control computes it, its punches
/// (voided ones too) and its record of changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayEditor {
    pub person: SchedulePerson,
    pub date: NaiveDate,
    /// The company's today.
    pub today: NaiveDate,
    /// The day's numbers and incidents ([`super::ssr::evaluate_at`]).
    pub total: DayTotal,
    /// Oldest first.
    pub punches: Vec<EditorPunch>,
    /// Oldest first.
    pub changes: Vec<ChangeLine>,
}

/// `hh:mm` as a time of the day.
pub fn parse_time(raw: &str) -> Result<NaiveTime, &'static str> {
    NaiveTime::parse_from_str(raw.trim(), "%H:%M").map_err(|_| TIME_INVALID)
}

/// The trimmed reason, or what is wrong with it.
pub fn checked_reason(raw: &str) -> Result<String, &'static str> {
    let reason = raw.trim();
    if reason.is_empty() {
        return Err(REASON_REQUIRED);
    }
    if reason.chars().count() > REASON_MAX {
        return Err(REASON_TOO_LONG);
    }
    Ok(reason.to_owned())
}

/// One punch of a person's sequence, for [`check_sequence`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub at: NaiveDateTime,
    pub kind: MarkKind,
}

/// Whether `steps` (oldest first), starting in `phase`, is a valid run of
/// the clock; the message of the first thing wrong otherwise.
///
/// An entry while a run is open is an overlap when what follows closes
/// both runs (two more exits than entries), and two entries in a row when
/// one exit is left for both.
pub fn check_sequence(phase: ClockPhase, steps: &[Step]) -> Result<(), &'static str> {
    if steps.windows(2).any(|pair| pair[0].at == pair[1].at) {
        return Err(SAME_TIME);
    }
    let mut phase = phase;
    for (index, step) in steps.iter().enumerate() {
        phase = match (phase, step.kind) {
            (ClockPhase::Idle, MarkKind::In) => ClockPhase::Running,
            (_, MarkKind::In) => {
                let rest = &steps[index + 1..];
                let count = |kind: MarkKind| rest.iter().filter(|step| step.kind == kind).count();
                return Err(if count(MarkKind::Out) >= count(MarkKind::In) + 2 {
                    OVERLAP
                } else {
                    TWO_ENTRIES
                });
            }
            (ClockPhase::Idle, MarkKind::Out) => return Err(EXIT_BEFORE_ENTRY),
            (_, MarkKind::Out) => ClockPhase::Idle,
            (ClockPhase::Running, MarkKind::Pause) => ClockPhase::Paused,
            (ClockPhase::Paused, MarkKind::Resume) => ClockPhase::Running,
            _ => return Err(PAUSE_OUTSIDE),
        };
    }
    Ok(())
}

/// The punches the editor of `date` lists, oldest first: from the person's
/// effective punches since `date` began (`effective`, oldest first, a run
/// still open before them when `open_before`), the punches of the runs that
/// start on `date` and the day's punches that belong to no run. A run is
/// read as [`super::rules::runs`] reads it: an entry opens it and its exit
/// closes it.
pub fn day_punches(
    effective: &[EditorPunch],
    open_before: bool,
    date: NaiveDate,
) -> Vec<EditorPunch> {
    let mut listed = Vec::new();
    // The day the run in course started on (`None` inside it: one from
    // before `date`); no run in course at all is `None` outside.
    let mut run: Option<Option<NaiveDate>> = open_before.then_some(None);
    for punch in effective {
        let ours = match run {
            None if punch.kind == MarkKind::In => {
                run = Some(Some(punch.at.date()));
                punch.at.date() == date
            }
            None => punch.at.date() == date,
            Some(started) => {
                if punch.kind == MarkKind::Out {
                    run = None;
                }
                started == Some(date)
            }
        };
        if ours {
            listed.push(punch.clone());
        }
    }
    listed
}

// ---------------------------------------------------------------------------
// Server functions
// ---------------------------------------------------------------------------

/// The day editor of `day`, for RR.HH. and the person's direct leader.
#[server(input = Json)]
pub async fn open_day(day: DayRef) -> Result<DayEditor, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::editor_at(&pool, &user, &day, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("open_day", user.tenant_id, result.await)
}

/// Applies the changes of `input` to the day, with its reason on record.
#[server(input = Json)]
pub async fn correct_day(input: CorrectionInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::correct_at(&pool, &user, &input, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("correct_day", user.tenant_id, result.await)
}

/// The database side of [`open_day`] and [`correct_day`].
#[cfg(feature = "ssr")]
pub mod ssr {
    use std::collections::HashSet;

    use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, TimeDelta, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    use super::{
        check_sequence, checked_reason, day_punches, parse_time, ChangeAction, ChangeLine,
        CorrectionInput, DayEditor, DayRef, EditorPunch, PunchChange, Step, IN_FUTURE, MAX_CHANGES,
        NO_CHANGES, PUNCH_REPEATED, PUNCH_UNKNOWN, PUNCH_VOIDED, TOO_MANY_CHANGES,
    };
    use crate::attendance::clock::ssr::lock_clock;
    use crate::attendance::marks::{ClockPhase, MarkKind};
    use crate::auth::AuthUser;
    use crate::control_horario::ssr::evaluate_at;
    use crate::control_horario::{ControlInput, DENIED};
    use crate::permissions::Permission;
    use crate::turnos::assignment::ssr::View;
    use crate::turnos::schedule::{parse_date, EMPLOYEE_NOT_FOUND};

    /// The legajo of a request: anything that is not an id is nobody the
    /// caller may reach.
    fn legajo(raw: &str) -> Result<Uuid, ServerFnError> {
        Uuid::parse_str(raw.trim()).map_err(|_| ServerFnError::new(DENIED))
    }

    /// The editor of `day` for `user` as of `now`: the day as the time
    /// control computes it ([`evaluate_at`], whose scope is who may read
    /// it), its punches and its record.
    pub async fn editor_at(
        pool: &PgPool,
        user: &AuthUser,
        day: &DayRef,
        now: DateTime<Utc>,
    ) -> Result<DayEditor, ServerFnError> {
        let employee = legajo(&day.employee)?;
        let date = parse_date(&day.date).map_err(ServerFnError::new)?;
        let input = ControlInput {
            date: day.date.trim().to_owned(),
            people: vec![employee.to_string()],
            ..ControlInput::default()
        };
        let mut evaluated = evaluate_at(
            pool,
            user,
            crate::permissions::Permission::TimeControlCorrect,
            &input,
            now,
        )
        .await?;
        let person = evaluated
            .report
            .rows
            .iter()
            .find(|row| row.person.id == employee)
            .map(|row| row.person.clone())
            .ok_or_else(|| ServerFnError::new(DENIED))?;
        let total = evaluated
            .days
            .remove(&employee)
            .and_then(|days| days.into_iter().next())
            .ok_or_else(|| ServerFnError::new(DENIED))?;
        let tenant_id = user.tenant_id;
        let mut conn = pool.acquire().await?;
        let zone = crate::leaves::clock::time_zone_in(&mut conn, tenant_id).await?;
        let punches = listed(&mut conn, tenant_id, employee, date, &zone).await?;
        let changes = record(&mut conn, tenant_id, employee, date, &zone).await?;
        Ok(DayEditor {
            person,
            date,
            today: evaluated.report.today,
            total,
            punches,
            changes,
        })
    }

    /// The punches the editor of `date` lists ([`day_punches`]), and the
    /// punches a correction of that day voided, oldest first. A person's
    /// own request form lists the same ([`super::super::requests`]).
    pub(crate) async fn listed(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee: Uuid,
        date: NaiveDate,
        zone: &str,
    ) -> Result<Vec<EditorPunch>, ServerFnError> {
        let before: Option<String> = sqlx::query_scalar(
            "SELECT kind FROM attendance_events \
             WHERE tenant_id = $1 AND employee_id = $2 AND voided_at IS NULL \
               AND event_time < ($3::date::timestamp AT TIME ZONE $4) \
             ORDER BY event_time DESC LIMIT 1",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(date)
        .bind(zone)
        .fetch_optional(&mut *conn)
        .await?;
        // From the day on, up to the first exit after it ends: the run of a
        // night shift closes the next morning.
        let effective: Vec<(Uuid, NaiveDateTime, String)> = sqlx::query_as(
            "SELECT id, (event_time AT TIME ZONE $4)::timestamp, kind FROM attendance_events \
             WHERE tenant_id = $1 AND employee_id = $2 AND voided_at IS NULL \
               AND event_time >= ($3::date::timestamp AT TIME ZONE $4) \
               AND event_time <= COALESCE(( \
                     SELECT min(closing.event_time) FROM attendance_events closing \
                     WHERE closing.tenant_id = $1 AND closing.employee_id = $2 \
                       AND closing.voided_at IS NULL AND closing.kind = 'out' \
                       AND closing.event_time >= (($3::date + 1)::timestamp AT TIME ZONE $4)), \
                   'infinity') \
             ORDER BY event_time",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(date)
        .bind(zone)
        .fetch_all(&mut *conn)
        .await?;
        let voided: Vec<(Uuid, NaiveDateTime, String)> = sqlx::query_as(
            "SELECT ae.id, (ae.event_time AT TIME ZONE $4)::timestamp, ae.kind \
             FROM attendance_corrections c \
             JOIN attendance_events ae ON ae.tenant_id = c.tenant_id AND ae.id = c.punch_id \
             WHERE c.tenant_id = $1 AND c.employee_id = $2 AND c.day = $3 \
               AND c.action IN ('retime', 'void')",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(date)
        .bind(zone)
        .fetch_all(&mut *conn)
        .await?;
        let punch = |voided: bool| {
            move |(id, at, kind): (Uuid, NaiveDateTime, String)| {
                Some(EditorPunch {
                    id,
                    at,
                    kind: MarkKind::parse(&kind)?,
                    voided,
                })
            }
        };
        let effective: Vec<EditorPunch> = effective.into_iter().filter_map(punch(false)).collect();
        let open_before = before.is_some_and(|kind| kind != MarkKind::Out.as_str());
        let mut punches = day_punches(&effective, open_before, date);
        punches.extend(voided.into_iter().filter_map(punch(true)));
        punches.sort_by_key(|punch| (punch.at, punch.voided));
        Ok(punches)
    }

    type RecordRow = (
        NaiveDateTime,
        String,
        String,
        String,
        Option<NaiveDateTime>,
        Option<NaiveDateTime>,
        String,
    );

    /// The record of `date`, oldest first; the author by name, or by e-mail
    /// when they have no legajo.
    ///
    /// "Oldest" is the order the corrections were recorded in (`seq`), not
    /// `created_at`: that instant is taken before the correction waits for
    /// the person's lock, and a clock can step back, so a later correction
    /// can carry an earlier one. The rows of one correction (one instant
    /// and author: [`apply`] writes them all with its `now`, under the
    /// lock, so no other correction of the person falls between them) read
    /// in the order of the day, by the punch's time: they are applied at
    /// once, and the order they were listed in carries no meaning.
    async fn record(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee: Uuid,
        date: NaiveDate,
        zone: &str,
    ) -> Result<Vec<ChangeLine>, ServerFnError> {
        let rows: Vec<RecordRow> = sqlx::query_as(
            "SELECT (c.created_at AT TIME ZONE $4)::timestamp, \
                    COALESCE(e.first_name || ' ' || e.last_name, u.email), c.action, c.kind, \
                    (c.previous_at AT TIME ZONE $4)::timestamp, \
                    (c.new_at AT TIME ZONE $4)::timestamp, c.reason \
             FROM attendance_corrections c \
             JOIN users u ON u.tenant_id = c.tenant_id AND u.id = c.author_id \
             LEFT JOIN employees e ON e.tenant_id = u.tenant_id AND e.id = u.employee_id \
             WHERE c.tenant_id = $1 AND c.employee_id = $2 AND c.day = $3 \
             ORDER BY min(c.seq) OVER (PARTITION BY c.created_at, c.author_id), \
                      COALESCE(c.new_at, c.previous_at), c.seq",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(date)
        .bind(zone)
        .fetch_all(conn)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(when, author, action, kind, before, after, reason)| {
                Some(ChangeLine {
                    when,
                    author,
                    action: ChangeAction::parse(&action)?,
                    kind: MarkKind::parse(&kind)?,
                    before,
                    after,
                    reason,
                })
            })
            .collect())
    }

    /// One change of a request, checked and placed on the clock.
    enum Planned {
        Add { kind: MarkKind, at: NaiveDateTime },
        Retime { punch: Uuid, at: NaiveDateTime },
        Void { punch: Uuid },
    }

    impl Planned {
        fn punch(&self) -> Option<Uuid> {
            match self {
                Planned::Add { .. } => None,
                Planned::Retime { punch, .. } | Planned::Void { punch } => Some(*punch),
            }
        }
    }

    /// The changes of a request, each placed on `date` (or the day after).
    fn planned(changes: &[PunchChange], date: NaiveDate) -> Result<Vec<Planned>, &'static str> {
        if changes.is_empty() {
            return Err(NO_CHANGES);
        }
        if changes.len() > MAX_CHANGES {
            return Err(TOO_MANY_CHANGES);
        }
        let at = |time: &str, next_day: bool| -> Result<NaiveDateTime, &'static str> {
            let time = parse_time(time)?;
            let day = if next_day {
                date.checked_add_days(Days::new(1)).unwrap_or(date)
            } else {
                date
            };
            Ok(day.and_time(time))
        };
        let id = |raw: &str| Uuid::parse_str(raw.trim()).map_err(|_| PUNCH_UNKNOWN);
        let mut plan = Vec::with_capacity(changes.len());
        let mut seen = HashSet::new();
        for change in changes {
            let step = match change {
                PunchChange::Add {
                    kind,
                    time,
                    next_day,
                } => Planned::Add {
                    kind: *kind,
                    at: at(time, *next_day)?,
                },
                PunchChange::Retime {
                    punch,
                    time,
                    next_day,
                } => Planned::Retime {
                    punch: id(punch)?,
                    at: at(time, *next_day)?,
                },
                PunchChange::Void { punch } => Planned::Void { punch: id(punch)? },
            };
            if let Some(punch) = step.punch() {
                if !seen.insert(punch) {
                    return Err(PUNCH_REPEATED);
                }
            }
            plan.push(step);
        }
        Ok(plan)
    }

    /// Applies `input` for `user` as of `now` (the instant every change is
    /// recorded at): one transaction, under the clock's lock of the person.
    pub async fn correct_at(
        pool: &PgPool,
        user: &AuthUser,
        input: &CorrectionInput,
        now: DateTime<Utc>,
    ) -> Result<(), ServerFnError> {
        // `control_horario.corregir`, over the people it reaches.
        let grants = crate::permissions::ssr::resolve(pool, user).await?;
        grants.check(Permission::TimeControlCorrect)?;
        let view = View::over(&grants, Permission::TimeControlCorrect);
        let mut tx = pool.begin().await?;
        apply(&mut tx, user, view, input, now, None).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Everything a correction does, inside the caller's transaction `conn`:
    /// the reach of `view` over everybody the request touches, the clock's
    /// lock of the person, the checks of the day as the request leaves it
    /// and the writes, each change recorded with `author` as its author and
    /// `request` (the person's request it applies, when there is one).
    ///
    /// The one implementation of a correction: [`correct_at`] commits it,
    /// a person's request is checked by running it and rolling it back, and
    /// an approval applies the request with it
    /// ([`super::super::requests`]).
    pub(crate) async fn apply(
        conn: &mut PgConnection,
        author: &AuthUser,
        view: View,
        input: &CorrectionInput,
        now: DateTime<Utc>,
        request: Option<Uuid>,
    ) -> Result<(), ServerFnError> {
        let tenant_id = author.tenant_id;
        let employee = legajo(&input.day.employee)?;
        let date = parse_date(&input.day.date).map_err(ServerFnError::new)?;
        let reason = checked_reason(&input.reason).map_err(ServerFnError::new)?;
        let plan = planned(&input.changes, date).map_err(ServerFnError::new)?;
        let referenced: Vec<Uuid> = plan.iter().filter_map(Planned::punch).collect();

        let tx = conn;
        // Everybody the request touches: the day's person and the owner of
        // every punch it names. One of them beyond the caller's reach
        // refuses the whole request, before anything is read or written.
        let owners: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, employee_id FROM attendance_events WHERE tenant_id = $1 AND id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(&referenced)
        .fetch_all(&mut *tx)
        .await?;
        let mut touched = vec![employee];
        touched.extend(owners.iter().map(|(_, owner)| *owner));
        view.confirm_writes(&mut *tx, tenant_id, &touched)
            .await
            .map_err(|err| {
                // RR.HH. of another company is refused like anybody else
                // out of reach, without saying whether the legajo exists.
                if crate::attendance::clock::refusal_text(&err) == EMPLOYEE_NOT_FOUND {
                    ServerFnError::new(DENIED)
                } else {
                    err
                }
            })?;
        if owners.len() != referenced.len() || owners.iter().any(|(_, owner)| *owner != employee) {
            return Err(ServerFnError::new(PUNCH_UNKNOWN));
        }
        lock_clock(&mut *tx, tenant_id, employee).await?;
        let zone = crate::leaves::clock::time_zone_in(&mut *tx, tenant_id).await?;
        let local_now: NaiveDateTime =
            sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE $2)::timestamp")
                .bind(now)
                .bind(&zone)
                .fetch_one(&mut *tx)
                .await?;
        let day = listed(&mut *tx, tenant_id, employee, date, &zone).await?;
        let mut old: Vec<&EditorPunch> = Vec::with_capacity(referenced.len());
        for id in &referenced {
            let punch = day
                .iter()
                .find(|punch| punch.id == *id)
                .ok_or_else(|| ServerFnError::new(PUNCH_UNKNOWN))?;
            if punch.voided {
                return Err(ServerFnError::new(PUNCH_VOIDED));
            }
            old.push(punch);
        }
        // A new time is what the editor shows and takes: hours and
        // minutes. The one the punch already has changes nothing, and a
        // change that changes nothing never reaches the record.
        let unchanged = plan.iter().any(|step| match step {
            Planned::Retime { punch, at } => old
                .iter()
                .any(|old| old.id == *punch && same_minute(old.at, *at)),
            _ => false,
        });
        if unchanged {
            return Err(ServerFnError::new(NO_CHANGES));
        }
        let added: Vec<Step> = plan
            .iter()
            .filter_map(|step| match step {
                Planned::Add { kind, at } => Some(Step {
                    at: *at,
                    kind: *kind,
                }),
                Planned::Retime { punch, at } => {
                    old.iter().find(|old| old.id == *punch).map(|old| Step {
                        at: *at,
                        kind: old.kind,
                    })
                }
                Planned::Void { .. } => None,
            })
            .collect();
        if added.iter().any(|step| step.at > local_now) {
            return Err(ServerFnError::new(IN_FUTURE));
        }
        sequence(&mut *tx, tenant_id, employee, date, &zone, &old, added).await?;

        let on_record = Record {
            author,
            employee,
            date,
            reason: &reason,
            now,
            request,
        };
        for step in &plan {
            match step {
                Planned::Add { kind, at } => {
                    let (id, new_at) =
                        insert(&mut *tx, tenant_id, employee, *at, *kind, None, &zone).await?;
                    let change = Change {
                        action: ChangeAction::Add,
                        kind: *kind,
                        punch: id,
                        replacement: None,
                        previous: None,
                        new: Some(new_at),
                    };
                    write(&mut *tx, &on_record, change).await?;
                }
                Planned::Retime { punch, at } => {
                    let (previous, kind, workplace) =
                        void(&mut *tx, tenant_id, *punch, now).await?;
                    let (id, new_at) =
                        insert(&mut *tx, tenant_id, employee, *at, kind, workplace, &zone).await?;
                    let change = Change {
                        action: ChangeAction::Retime,
                        kind,
                        punch: *punch,
                        replacement: Some(id),
                        previous: Some(previous),
                        new: Some(new_at),
                    };
                    write(&mut *tx, &on_record, change).await?;
                }
                Planned::Void { punch } => {
                    let (previous, kind, _) = void(&mut *tx, tenant_id, *punch, now).await?;
                    let change = Change {
                        action: ChangeAction::Void,
                        kind,
                        punch: *punch,
                        replacement: None,
                        previous: Some(previous),
                        new: None,
                    };
                    write(&mut *tx, &on_record, change).await?;
                }
            }
        }
        Ok(())
    }

    /// Whether two wall-clock times are the same minute of the same day.
    fn same_minute(a: NaiveDateTime, b: NaiveDateTime) -> bool {
        use chrono::Timelike;
        (a.date(), a.hour(), a.minute()) == (b.date(), b.hour(), b.minute())
    }

    /// Checks the person's effective punches around `date` as the request
    /// leaves them: from the day before to the day after (and up to the
    /// latest punch it names), with the phase before them and the first
    /// punch after them ([`check_sequence`]).
    async fn sequence(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee: Uuid,
        date: NaiveDate,
        zone: &str,
        old: &[&EditorPunch],
        added: Vec<Step>,
    ) -> Result<(), ServerFnError> {
        let midnight = |days: i64| (date + TimeDelta::days(days)).and_time(chrono::NaiveTime::MIN);
        let from = midnight(-1);
        let until = old
            .iter()
            .map(|punch| punch.at + TimeDelta::seconds(1))
            .fold(midnight(2), NaiveDateTime::max);
        let before: Option<String> = sqlx::query_scalar(
            "SELECT kind FROM attendance_events \
             WHERE tenant_id = $1 AND employee_id = $2 AND voided_at IS NULL \
               AND event_time < ($3::timestamp AT TIME ZONE $4) \
             ORDER BY event_time DESC LIMIT 1",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(from)
        .bind(zone)
        .fetch_optional(&mut *conn)
        .await?;
        let around: Vec<(Uuid, NaiveDateTime, String)> = sqlx::query_as(
            "(SELECT id, (event_time AT TIME ZONE $5)::timestamp, kind FROM attendance_events \
              WHERE tenant_id = $1 AND employee_id = $2 AND voided_at IS NULL \
                AND event_time >= ($3::timestamp AT TIME ZONE $5) \
                AND event_time < ($4::timestamp AT TIME ZONE $5)) \
             UNION ALL \
             (SELECT id, (event_time AT TIME ZONE $5)::timestamp, kind FROM attendance_events \
              WHERE tenant_id = $1 AND employee_id = $2 AND voided_at IS NULL \
                AND event_time >= ($4::timestamp AT TIME ZONE $5) \
              ORDER BY event_time LIMIT 1)",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(from)
        .bind(until)
        .bind(zone)
        .fetch_all(&mut *conn)
        .await?;
        let gone: HashSet<Uuid> = old.iter().map(|punch| punch.id).collect();
        let mut steps: Vec<Step> = around
            .into_iter()
            .filter(|(id, _, _)| !gone.contains(id))
            .filter_map(|(_, at, kind)| {
                Some(Step {
                    at,
                    kind: MarkKind::parse(&kind)?,
                })
            })
            .chain(added)
            .collect();
        steps.sort_by_key(|step| step.at);
        let phase = match before.as_deref().and_then(MarkKind::parse) {
            Some(MarkKind::In | MarkKind::Resume) => ClockPhase::Running,
            Some(MarkKind::Pause) => ClockPhase::Paused,
            Some(MarkKind::Out) | None => ClockPhase::Idle,
        };
        check_sequence(phase, &steps).map_err(ServerFnError::new)
    }

    /// Adds a punch at the wall-clock `at` of `zone`; its id and instant.
    async fn insert(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee: Uuid,
        at: NaiveDateTime,
        kind: MarkKind,
        workplace: Option<String>,
        zone: &str,
    ) -> Result<(Uuid, DateTime<Utc>), ServerFnError> {
        let row = sqlx::query_as(
            "INSERT INTO attendance_events (tenant_id, employee_id, event_time, kind, workplace) \
             VALUES ($1, $2, ($3::timestamp AT TIME ZONE $4), $5, $6) \
             RETURNING id, event_time",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(at)
        .bind(zone)
        .bind(kind.as_str())
        .bind(workplace)
        .fetch_one(conn)
        .await?;
        Ok(row)
    }

    /// Voids `punch` as of `now`; its instant, kind and place.
    async fn void(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        punch: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(DateTime<Utc>, MarkKind, Option<String>), ServerFnError> {
        let (at, kind, workplace): (DateTime<Utc>, String, Option<String>) = sqlx::query_as(
            "UPDATE attendance_events SET voided_at = $3 \
             WHERE tenant_id = $1 AND id = $2 AND voided_at IS NULL \
             RETURNING event_time, kind, workplace",
        )
        .bind(tenant_id)
        .bind(punch)
        .bind(now)
        .fetch_one(conn)
        .await?;
        let kind = MarkKind::parse(&kind).ok_or_else(|| ServerFnError::new(PUNCH_UNKNOWN))?;
        Ok((at, kind, workplace))
    }

    /// One row of the record, before it is written.
    struct Change {
        action: ChangeAction,
        kind: MarkKind,
        punch: Uuid,
        replacement: Option<Uuid>,
        previous: Option<DateTime<Utc>>,
        new: Option<DateTime<Utc>>,
    }

    /// What every row of one correction's record shares: its author, the
    /// day, the reason, the instant and the request it applies.
    struct Record<'a> {
        author: &'a AuthUser,
        employee: Uuid,
        date: NaiveDate,
        reason: &'a str,
        now: DateTime<Utc>,
        request: Option<Uuid>,
    }

    /// Writes `change` to the record of `on`.
    async fn write(
        conn: &mut PgConnection,
        on: &Record<'_>,
        change: Change,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "INSERT INTO attendance_corrections (tenant_id, employee_id, day, action, kind, \
                 punch_id, replacement_id, previous_at, new_at, reason, author_id, created_at, \
                 request_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(on.author.tenant_id)
        .bind(on.employee)
        .bind(on.date)
        .bind(change.action.as_str())
        .bind(change.kind.as_str())
        .bind(change.punch)
        .bind(change.replacement)
        .bind(change.previous)
        .bind(change.new)
        .bind(on.reason)
        .bind(on.author.id)
        .bind(on.now)
        .bind(on.request)
        .execute(conn)
        .await?;
        Ok(())
    }
}

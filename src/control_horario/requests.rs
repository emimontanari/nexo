//! Corrections asked by the person (S7 and S15 of `odd/tasks/asistencia.md`,
//! T7; L23: the collaborator does not edit their own punches, they ask, and
//! their direct leader or RR.HH. decides).
//!
//! **Who asks.** Anybody with a legajo, whatever their role, about their own
//! punches of one day: today or one of the [`REQUEST_DAYS_BACK`] days before
//! it, in the company's zone. A request carries the changes of a correction
//! by authority ([`super::corrections::PunchChange`]: add a punch, change
//! the time of one, void one; up to [`super::corrections::MAX_CHANGES`]) and
//! a mandatory reason, and it is checked when it is made by running the
//! correction itself ([`super::corrections::ssr::apply`]) and rolling it
//! back: a request that could not be applied now is refused with the same
//! message the day editor gives. One day of one person has at most one
//! pending request ([`ALREADY_PENDING`]). The person sees their requests
//! with their state and the decider's note, and cancels a pending one.
//!
//! **Who decides** ([`ssr::decide_at`]): RR.HH. anybody of the company; a
//! leader their direct reports, with the schedule's own team rule
//! ([`crate::turnos::assignment::ssr::View`]); nobody their own request. A
//! rejection needs a note, an approval may carry one.
//!
//! **What an approval does.** It applies the request's changes with
//! [`super::corrections::ssr::apply`], in the same transaction that writes
//! the decision: the same clock lock and the same checks, and every row of
//! the record names the decider as author, the request (`request_id`) and
//! its reason. When the day changed since the request and its changes no
//! longer leave a valid day — a punch it names was voided or changed by
//! another correction, or a punch added since overlaps — the approval is
//! refused with [`NO_LONGER_APPLIES`] and the reason, nothing is written and
//! the request stays pending (the decider may reject it). The request row is
//! locked while it is decided or cancelled, so two decisions, or a decision
//! and a cancellation, never both apply.
//!
//! Overtime requests (named by S7) are not here: S7 does not say what one
//! asks for nor what approving it does, and the time control already shows
//! the overtime of a day as an incident.

use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::corrections::{ChangeAction, CorrectionInput, EditorPunch};
use crate::attendance::marks::MarkKind;

/// How many days before today a person may ask about: the longest month,
/// so a forgotten punch can be asked for during a whole month after it
/// happened, and what a leader reviews stays as long as the longest range
/// the time control shows ([`super::MAX_CUSTOM_DAYS`]).
pub const REQUEST_DAYS_BACK: i64 = 31;
/// The most processed requests the approvals list shows (the latest ones).
pub const PROCESSED_SHOWN: i64 = 100;
/// The most requests a person's list shows (every pending one first).
pub const MINE_SHOWN: i64 = 100;

/// A day before [`REQUEST_DAYS_BACK`].
pub const DAY_TOO_OLD: &str = "Podés pedir correcciones de hasta 31 días atrás.";
/// A day after today.
pub const DAY_NOT_YET: &str = "No podés pedir una corrección de un día que todavía no llegó.";
/// A second pending request for the same day.
pub const ALREADY_PENDING: &str =
    "Ya tenés una solicitud pendiente para ese día: cancelala para pedir otra.";
/// A decision or a cancellation of a request that is no longer pending.
pub const NOT_PENDING: &str = "Esta solicitud ya no está pendiente.";
/// A rejection without a note.
pub const NOTE_REQUIRED: &str = "Escribí el motivo del rechazo.";
/// A note longer than 250 characters.
pub const NOTE_TOO_LONG: &str = "La nota puede tener hasta 250 caracteres.";
/// An approval whose changes no longer leave a valid day: followed by ": "
/// and what is wrong now.
pub const NO_LONGER_APPLIES: &str =
    "El día cambió desde la solicitud y estos cambios ya no se pueden aplicar";

/// Where a request is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RequestStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

impl RequestStatus {
    /// The value stored in `attendance_requests.status`.
    pub const fn as_str(self) -> &'static str {
        match self {
            RequestStatus::Pending => "pending",
            RequestStatus::Approved => "approved",
            RequestStatus::Rejected => "rejected",
            RequestStatus::Cancelled => "cancelled",
        }
    }

    /// The state stored as `value`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(RequestStatus::Pending),
            "approved" => Some(RequestStatus::Approved),
            "rejected" => Some(RequestStatus::Rejected),
            "cancelled" => Some(RequestStatus::Cancelled),
            _ => None,
        }
    }

    /// What its pill says.
    pub const fn label(self) -> &'static str {
        match self {
            RequestStatus::Pending => "Pendiente",
            RequestStatus::Approved => "Aprobada",
            RequestStatus::Rejected => "Rechazada",
            RequestStatus::Cancelled => "Cancelada",
        }
    }
}

/// One change of a request, as the lists show it: what it does to which
/// kind of punch, the time before and after (wall clock of the company).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestedChange {
    pub action: ChangeAction,
    pub kind: MarkKind,
    pub before: Option<NaiveDateTime>,
    pub after: Option<NaiveDateTime>,
    /// The punch it names is voided by now: while the request is pending,
    /// another correction got there first and approving it is refused.
    pub punch_voided: bool,
}

/// One request, with its decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestLine {
    pub id: Uuid,
    /// Whose day, and their name.
    pub employee: Uuid,
    pub name: String,
    pub date: NaiveDate,
    pub reason: String,
    pub status: RequestStatus,
    /// When it was asked, in the company's zone.
    pub asked_at: NaiveDateTime,
    /// In order.
    pub changes: Vec<RequestedChange>,
    /// Who decided (or cancelled): their name, or their e-mail.
    pub decided_by: Option<String>,
    pub decided_at: Option<NaiveDateTime>,
    pub note: Option<String>,
}

/// The "Aprobaciones" tab: the requests the reader decides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalList {
    /// Oldest first: the one waiting longest on top.
    pub pending: Vec<RequestLine>,
    /// Latest decision first, up to [`PROCESSED_SHOWN`].
    pub processed: Vec<RequestLine>,
}

/// A person's own requests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnRequests {
    /// The company's today: the last day they may ask about.
    pub today: NaiveDate,
    /// The first day they may ask about.
    pub earliest: NaiveDate,
    /// Pending first, then the latest; up to [`MINE_SHOWN`].
    pub requests: Vec<RequestLine>,
}

/// A person's own day, as their request form lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnDay {
    /// The person's legajo: whose day the request names.
    pub employee: Uuid,
    pub date: NaiveDate,
    /// Oldest first; the voided ones too, marked.
    pub punches: Vec<EditorPunch>,
}

/// What a decider sends: the request, approve or reject, and the note.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub request: String,
    pub approve: bool,
    #[serde(default)]
    pub note: String,
}

/// Whether `date` may be asked about on `today`; what is wrong otherwise.
pub fn within_reach(date: NaiveDate, today: NaiveDate) -> Result<(), &'static str> {
    if date > today {
        Err(DAY_NOT_YET)
    } else if (today - date).num_days() > REQUEST_DAYS_BACK {
        Err(DAY_TOO_OLD)
    } else {
        Ok(())
    }
}

/// The trimmed note of a decision (`None` when empty), or what is wrong.
pub fn checked_note(raw: &str, approve: bool) -> Result<Option<String>, &'static str> {
    let note = raw.trim();
    if note.chars().count() > super::corrections::REASON_MAX {
        return Err(NOTE_TOO_LONG);
    }
    match (note.is_empty(), approve) {
        (true, false) => Err(NOTE_REQUIRED),
        (true, true) => Ok(None),
        (false, _) => Ok(Some(note.to_owned())),
    }
}

// ---------------------------------------------------------------------------
// Server functions
// ---------------------------------------------------------------------------

/// Asks for the changes of `input` to the caller's own day.
#[server(input = Json)]
pub async fn ask_correction(input: CorrectionInput) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::TimeControlAsk)?;
    let result = async {
        let pool = pool().await?;
        ssr::ask_at(&pool, &user, &input, chrono::Utc::now())
            .await
            .map(|_| ())
    };
    crate::leaves::failures::masked("ask_correction", user.tenant_id, result.await)
}

/// Withdraws the caller's pending request `request`.
#[server]
pub async fn cancel_request(request: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::TimeControlAsk)?;
    let result = async {
        let pool = pool().await?;
        ssr::cancel_at(&pool, &user, &request, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("cancel_request", user.tenant_id, result.await)
}

/// The caller's own requests.
#[server]
pub async fn my_requests() -> Result<OwnRequests, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::TimeControlAsk)?;
    let result = async {
        let pool = pool().await?;
        ssr::mine_at(&pool, &user, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("my_requests", user.tenant_id, result.await)
}

/// The caller's own punches of `date` (`AAAA-MM-DD`), for their request.
#[server]
pub async fn my_day(date: String) -> Result<OwnDay, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::TimeControlAsk)?;
    let result = async {
        let pool = pool().await?;
        ssr::own_day_at(&pool, &user, &date, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("my_day", user.tenant_id, result.await)
}

/// The requests the caller decides: pending and processed.
#[server]
pub async fn approvals() -> Result<ApprovalList, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::approvals_at(&pool, &user).await
    };
    crate::leaves::failures::masked("approvals", user.tenant_id, result.await)
}

/// How many requests wait for the caller's decision (the tab's counter).
#[server]
pub async fn pending_requests() -> Result<u32, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::pending_count(&pool, &user).await
    };
    crate::leaves::failures::masked("pending_requests", user.tenant_id, result.await)
}

/// Approves or rejects a request.
#[server(input = Json)]
pub async fn decide_request(decision: Decision) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        ssr::decide_at(&pool, &user, &decision, chrono::Utc::now()).await
    };
    crate::leaves::failures::masked("decide_request", user.tenant_id, result.await)
}

/// The database side of the server functions above.
#[cfg(feature = "ssr")]
pub mod ssr {
    use std::collections::HashMap;

    use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, NaiveTime, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    use super::{
        checked_note, within_reach, ApprovalList, Decision, OwnDay, OwnRequests, RequestLine,
        RequestStatus, RequestedChange, ALREADY_PENDING, MINE_SHOWN, NOT_PENDING,
        NO_LONGER_APPLIES, PROCESSED_SHOWN, REQUEST_DAYS_BACK,
    };
    use crate::attendance::clock::refusal_text;
    use crate::attendance::marks::MarkKind;
    use crate::auth::AuthUser;
    use crate::control_horario::corrections::ssr::{apply, listed};
    use crate::control_horario::corrections::{
        checked_reason, parse_time, ChangeAction, CorrectionInput, DayRef, PunchChange,
        PUNCH_UNKNOWN,
    };
    use crate::control_horario::DENIED;
    use crate::permissions::Permission;
    use crate::turnos::assignment::ssr::{people, View};
    use crate::turnos::schedule::{parse_date, EMPLOYEE_NOT_FOUND};

    /// An id of a request or a legajo: anything that is not one is nobody
    /// the caller may reach.
    fn id_of(raw: &str) -> Result<Uuid, ServerFnError> {
        Uuid::parse_str(raw.trim()).map_err(|_| ServerFnError::new(DENIED))
    }

    /// The company's today at `now`.
    async fn today_at(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<NaiveDate, ServerFnError> {
        crate::leaves::clock::today_at_in(conn, tenant_id, now).await
    }

    /// The legajo of `user`, who asks about their own punches.
    fn own_legajo(user: &AuthUser) -> Result<Uuid, ServerFnError> {
        crate::leaves::ssr::linked_employee_id(user)
    }

    /// `date` of `raw`, in reach on the company's today at `now`.
    async fn day_in_reach(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        raw: &str,
        now: DateTime<Utc>,
    ) -> Result<NaiveDate, ServerFnError> {
        let date = parse_date(raw).map_err(ServerFnError::new)?;
        let today = today_at(conn, tenant_id, now).await?;
        within_reach(date, today).map_err(ServerFnError::new)?;
        Ok(date)
    }

    /// One change of a request, as stored.
    struct Stored {
        action: ChangeAction,
        kind: Option<MarkKind>,
        punch: Option<Uuid>,
        time: Option<NaiveTime>,
        next_day: bool,
    }

    /// `change` as stored. The request was checked before (its times and
    /// ids are what the correction itself read), so a refusal here is the
    /// same one the correction gives.
    fn stored(change: &PunchChange) -> Result<Stored, ServerFnError> {
        let punch =
            |raw: &str| Uuid::parse_str(raw.trim()).map_err(|_| ServerFnError::new(PUNCH_UNKNOWN));
        let time = |raw: &str| parse_time(raw).map_err(ServerFnError::new);
        Ok(match change {
            PunchChange::Add {
                kind,
                time: at,
                next_day,
            } => Stored {
                action: ChangeAction::Add,
                kind: Some(*kind),
                punch: None,
                time: Some(time(at)?),
                next_day: *next_day,
            },
            PunchChange::Retime {
                punch: id,
                time: at,
                next_day,
            } => Stored {
                action: ChangeAction::Retime,
                kind: None,
                punch: Some(punch(id)?),
                time: Some(time(at)?),
                next_day: *next_day,
            },
            PunchChange::Void { punch: id } => Stored {
                action: ChangeAction::Void,
                kind: None,
                punch: Some(punch(id)?),
                time: None,
                next_day: false,
            },
        })
    }

    /// Records the request of `input` by `user` as of `now`; its id.
    ///
    /// `input.day` must be the caller's own legajo and a day in reach. The
    /// request is checked by applying it as a correction of the caller's own
    /// day and rolling that back (a savepoint), so it is refused with the
    /// correction's own message when it could not be applied now; then it
    /// is stored, pending. All of it under the clock's lock of the person.
    pub async fn ask_at(
        pool: &PgPool,
        user: &AuthUser,
        input: &CorrectionInput,
        now: DateTime<Utc>,
    ) -> Result<Uuid, ServerFnError> {
        let employee = own_legajo(user)?;
        if id_of(&input.day.employee)? != employee {
            return Err(ServerFnError::new(DENIED));
        }
        let tenant_id = user.tenant_id;
        let reason = checked_reason(&input.reason).map_err(ServerFnError::new)?;
        let mut tx = pool.begin().await?;
        let date = day_in_reach(&mut tx, tenant_id, &input.day.date, now).await?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO attendance_requests \
                 (tenant_id, employee_id, day, reason, requested_by, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (tenant_id, employee_id, day) WHERE status = 'pending' DO NOTHING \
             RETURNING id",
        )
        .bind(tenant_id)
        .bind(employee)
        .bind(date)
        .bind(&reason)
        .bind(user.id)
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let id = id.ok_or_else(|| ServerFnError::new(ALREADY_PENDING))?;
        // The person's own day only: the input names their legajo, and the
        // correction refuses any punch that is not of that day of theirs.
        sqlx::query("SAVEPOINT attendance_request_check")
            .execute(&mut *tx)
            .await?;
        let checked = apply(&mut tx, user, View::Admin, input, now, None).await;
        sqlx::query("ROLLBACK TO SAVEPOINT attendance_request_check")
            .execute(&mut *tx)
            .await?;
        checked?;
        for (position, change) in input.changes.iter().enumerate() {
            let change = stored(change)?;
            sqlx::query(
                "INSERT INTO attendance_request_changes \
                     (tenant_id, request_id, position, action, kind, punch_id, new_time, next_day) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(tenant_id)
            .bind(id)
            .bind(position as i16 + 1)
            .bind(change.action.as_str())
            .bind(change.kind.map(MarkKind::as_str))
            .bind(change.punch)
            .bind(change.time)
            .bind(change.next_day)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// Cancels `user`'s pending request `request` as of `now`. Only the
    /// person who asked withdraws it; the row is locked, so a decision
    /// arriving at the same time finds it cancelled (or the other way
    /// around).
    pub async fn cancel_at(
        pool: &PgPool,
        user: &AuthUser,
        request: &str,
        now: DateTime<Utc>,
    ) -> Result<(), ServerFnError> {
        let id = id_of(request)?;
        let mut tx = pool.begin().await?;
        let row: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT requested_by, status FROM attendance_requests \
             WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(user.tenant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((requested_by, status)) = row else {
            return Err(ServerFnError::new(DENIED));
        };
        if requested_by != user.id {
            return Err(ServerFnError::new(DENIED));
        }
        if status != RequestStatus::Pending.as_str() {
            return Err(ServerFnError::new(NOT_PENDING));
        }
        sqlx::query(
            "UPDATE attendance_requests \
             SET status = 'cancelled', decided_by = $3, decided_at = $4 \
             WHERE tenant_id = $1 AND id = $2 AND status = 'pending'",
        )
        .bind(user.tenant_id)
        .bind(id)
        .bind(user.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// `user`'s own requests as of `now`: pending first, then the latest.
    pub async fn mine_at(
        pool: &PgPool,
        user: &AuthUser,
        now: DateTime<Utc>,
    ) -> Result<OwnRequests, ServerFnError> {
        let employee = own_legajo(user)?;
        let mut conn = pool.acquire().await?;
        let today = today_at(&mut conn, user.tenant_id, now).await?;
        let requests = lines(
            &mut conn,
            user.tenant_id,
            "r.employee_id = ANY($2) \
             ORDER BY (r.status = 'pending') DESC, r.created_at DESC, r.id LIMIT $3",
            vec![employee],
            MINE_SHOWN,
        )
        .await?;
        Ok(OwnRequests {
            today,
            earliest: today
                .checked_sub_days(Days::new(REQUEST_DAYS_BACK as u64))
                .unwrap_or(today),
            requests,
        })
    }

    /// `user`'s own punches of `date` (in reach) as of `now`.
    pub async fn own_day_at(
        pool: &PgPool,
        user: &AuthUser,
        date: &str,
        now: DateTime<Utc>,
    ) -> Result<OwnDay, ServerFnError> {
        let employee = own_legajo(user)?;
        let mut conn = pool.acquire().await?;
        let date = day_in_reach(&mut conn, user.tenant_id, date, now).await?;
        let zone = crate::leaves::clock::time_zone_in(&mut conn, user.tenant_id).await?;
        let punches = listed(&mut conn, user.tenant_id, employee, date, &zone).await?;
        Ok(OwnDay {
            employee,
            date,
            punches,
        })
    }

    /// The legajos whose requests `user` decides: the people
    /// `control_horario.decidir_correcciones` reaches ([`people`]: RR.HH.
    /// everybody, a leader their direct reports), never the reader.
    /// Refused to whoever does not hold it.
    async fn decided_by(pool: &PgPool, user: &AuthUser) -> Result<Vec<Uuid>, ServerFnError> {
        let grants = crate::permissions::ssr::resolve(pool, user).await?;
        grants.check(Permission::TimeControlDecide)?;
        let view = View::over(&grants, Permission::TimeControlDecide);
        let scope = people(pool, user.tenant_id, view).await?;
        Ok(scope
            .into_iter()
            .map(|person| person.id)
            .filter(|id| Some(*id) != user.employee_id)
            .collect())
    }

    /// The requests `user` decides: every pending one (the oldest first)
    /// and the latest [`PROCESSED_SHOWN`] decided or cancelled ones.
    pub async fn approvals_at(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<ApprovalList, ServerFnError> {
        let scope = decided_by(pool, user).await?;
        let mut conn = pool.acquire().await?;
        let pending = lines(
            &mut conn,
            user.tenant_id,
            "r.employee_id = ANY($2) AND r.status = 'pending' \
             ORDER BY r.created_at, r.id LIMIT $3",
            scope.clone(),
            i64::MAX,
        )
        .await?;
        let processed = lines(
            &mut conn,
            user.tenant_id,
            "r.employee_id = ANY($2) AND r.status <> 'pending' \
             ORDER BY r.decided_at DESC, r.created_at DESC, r.id LIMIT $3",
            scope,
            PROCESSED_SHOWN,
        )
        .await?;
        Ok(ApprovalList { pending, processed })
    }

    /// How many requests wait for `user` (the same ones [`approvals_at`]
    /// lists as pending).
    pub async fn pending_count(pool: &PgPool, user: &AuthUser) -> Result<u32, ServerFnError> {
        let scope = decided_by(pool, user).await?;
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM attendance_requests \
             WHERE tenant_id = $1 AND employee_id = ANY($2) AND status = 'pending'",
        )
        .bind(user.tenant_id)
        .bind(&scope)
        .fetch_one(pool)
        .await?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    type LineRow = (
        Uuid,
        Uuid,
        String,
        NaiveDate,
        String,
        String,
        NaiveDateTime,
        Option<String>,
        Option<NaiveDateTime>,
        Option<String>,
    );

    type ChangeRow = (
        Uuid,
        String,
        Option<String>,
        Option<NaiveDateTime>,
        Option<NaiveTime>,
        bool,
        bool,
    );

    /// The requests of the company of `tenant_id` that `filter` keeps (a
    /// condition on `r` with `$2` bound to `scope` and `$3` to `limit`,
    /// followed by its order), with their changes; times in the company's
    /// zone.
    async fn lines(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        filter: &str,
        scope: Vec<Uuid>,
        limit: i64,
    ) -> Result<Vec<RequestLine>, ServerFnError> {
        let zone = crate::leaves::clock::time_zone_in(&mut *conn, tenant_id).await?;
        let rows: Vec<LineRow> = sqlx::query_as(&format!(
            "SELECT r.id, r.employee_id, e.first_name || ' ' || e.last_name, r.day, r.reason, \
                    r.status, (r.created_at AT TIME ZONE $4)::timestamp, \
                    COALESCE(de.first_name || ' ' || de.last_name, du.email), \
                    (r.decided_at AT TIME ZONE $4)::timestamp, r.decision_note \
             FROM attendance_requests r \
             JOIN employees e ON e.tenant_id = r.tenant_id AND e.id = r.employee_id \
             LEFT JOIN users du ON du.tenant_id = r.tenant_id AND du.id = r.decided_by \
             LEFT JOIN employees de ON de.tenant_id = du.tenant_id AND de.id = du.employee_id \
             WHERE r.tenant_id = $1 AND {filter}"
        ))
        .bind(tenant_id)
        .bind(scope)
        .bind(limit)
        .bind(&zone)
        .fetch_all(&mut *conn)
        .await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.0).collect();
        let changes: Vec<ChangeRow> = sqlx::query_as(
            "SELECT c.request_id, c.action, COALESCE(c.kind, ae.kind), \
                    (ae.event_time AT TIME ZONE $3)::timestamp, c.new_time, c.next_day, \
                    ae.voided_at IS NOT NULL \
             FROM attendance_request_changes c \
             LEFT JOIN attendance_events ae ON ae.tenant_id = c.tenant_id AND ae.id = c.punch_id \
             WHERE c.tenant_id = $1 AND c.request_id = ANY($2) \
             ORDER BY c.request_id, c.position",
        )
        .bind(tenant_id)
        .bind(&ids)
        .bind(&zone)
        .fetch_all(&mut *conn)
        .await?;
        let days: HashMap<Uuid, NaiveDate> = rows.iter().map(|row| (row.0, row.3)).collect();
        let mut by_request: HashMap<Uuid, Vec<RequestedChange>> = HashMap::new();
        for (request, action, kind, before, time, next_day, voided) in changes {
            let (Some(action), Some(kind), Some(date)) = (
                ChangeAction::parse(&action),
                kind.as_deref().and_then(MarkKind::parse),
                days.get(&request).copied(),
            ) else {
                continue;
            };
            let day = if next_day {
                date.succ_opt().unwrap_or(date)
            } else {
                date
            };
            by_request
                .entry(request)
                .or_default()
                .push(RequestedChange {
                    action,
                    kind,
                    before,
                    after: time.map(|time| day.and_time(time)),
                    punch_voided: voided,
                });
        }
        Ok(rows
            .into_iter()
            .filter_map(
                |(id, employee, name, date, reason, status, asked_at, by, at, note)| {
                    Some(RequestLine {
                        id,
                        employee,
                        name,
                        date,
                        reason,
                        status: RequestStatus::parse(&status)?,
                        asked_at,
                        changes: by_request.remove(&id).unwrap_or_default(),
                        decided_by: by,
                        decided_at: at,
                        note,
                    })
                },
            )
            .collect())
    }

    /// A stored change: action, kind, punch, new time and `next_day`.
    type StoredRow = (
        String,
        Option<String>,
        Option<Uuid>,
        Option<NaiveTime>,
        bool,
    );

    /// The changes of `request` as a correction asks for them, in order.
    async fn requested(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        request: Uuid,
    ) -> Result<Vec<PunchChange>, ServerFnError> {
        let rows: Vec<StoredRow> = sqlx::query_as(
            "SELECT action, kind, punch_id, new_time, next_day \
                 FROM attendance_request_changes \
                 WHERE tenant_id = $1 AND request_id = $2 ORDER BY position",
        )
        .bind(tenant_id)
        .bind(request)
        .fetch_all(conn)
        .await?;
        let hm = |time: Option<NaiveTime>| {
            time.map(|time| time.format("%H:%M").to_string())
                .unwrap_or_default()
        };
        Ok(rows
            .into_iter()
            .filter_map(|(action, kind, punch, time, next_day)| {
                Some(match ChangeAction::parse(&action)? {
                    ChangeAction::Add => PunchChange::Add {
                        kind: MarkKind::parse(kind.as_deref()?)?,
                        time: hm(time),
                        next_day,
                    },
                    ChangeAction::Retime => PunchChange::Retime {
                        punch: punch?.to_string(),
                        time: hm(time),
                        next_day,
                    },
                    ChangeAction::Void => PunchChange::Void {
                        punch: punch?.to_string(),
                    },
                })
            })
            .collect())
    }

    /// `err` of a correction that no longer applies, said as such:
    /// "[`NO_LONGER_APPLIES`]: ese marcaje ya está anulado."; any other
    /// failure as it is.
    fn no_longer_applies(err: ServerFnError) -> ServerFnError {
        if !crate::leaves::failures::is_refusal(&err) {
            return err;
        }
        let why = refusal_text(&err);
        let mut chars = why.chars();
        let why = match chars.next() {
            Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
            None => why,
        };
        ServerFnError::new(format!("{NO_LONGER_APPLIES}: {why}"))
    }

    /// Approves or rejects as `user` as of `now`.
    ///
    /// The request row is locked first; then the decider's reach (RR.HH.
    /// the company, a leader their direct reports through the schedule's
    /// own rule [`View::confirm_writes`], nobody their own request), then
    /// its state. An approval applies its changes with [`apply`] in the
    /// same transaction, the decider as author; when they no longer apply,
    /// nothing is written and the request stays pending.
    pub async fn decide_at(
        pool: &PgPool,
        user: &AuthUser,
        decision: &Decision,
        now: DateTime<Utc>,
    ) -> Result<(), ServerFnError> {
        let id = id_of(&decision.request)?;
        let note = checked_note(&decision.note, decision.approve).map_err(ServerFnError::new)?;
        let tenant_id = user.tenant_id;
        // `control_horario.decidir_correcciones`, over the people it
        // reaches; an approval applies the changes over the same people.
        let grants = crate::permissions::ssr::resolve(pool, user).await?;
        grants.check(Permission::TimeControlDecide)?;
        let view = View::over(&grants, Permission::TimeControlDecide);
        let mut tx = pool.begin().await?;
        let row: Option<(Uuid, NaiveDate, String, String)> = sqlx::query_as(
            "SELECT employee_id, day, reason, status FROM attendance_requests \
             WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((employee, date, reason, status)) = row else {
            return Err(ServerFnError::new(DENIED));
        };
        if user.employee_id == Some(employee) {
            return Err(ServerFnError::new(DENIED));
        }
        view.confirm_writes(&mut tx, tenant_id, &[employee])
            .await
            .map_err(|err| {
                if refusal_text(&err) == EMPLOYEE_NOT_FOUND {
                    ServerFnError::new(DENIED)
                } else {
                    err
                }
            })?;
        if status != RequestStatus::Pending.as_str() {
            return Err(ServerFnError::new(NOT_PENDING));
        }
        let outcome = if decision.approve {
            let input = CorrectionInput {
                day: DayRef {
                    employee: employee.to_string(),
                    date: date.format("%Y-%m-%d").to_string(),
                },
                reason,
                changes: requested(&mut tx, tenant_id, id).await?,
            };
            apply(&mut tx, user, view, &input, now, Some(id))
                .await
                .map_err(no_longer_applies)?;
            RequestStatus::Approved
        } else {
            RequestStatus::Rejected
        };
        sqlx::query(
            "UPDATE attendance_requests \
             SET status = $3, decided_by = $4, decided_at = $5, decision_note = $6 \
             WHERE tenant_id = $1 AND id = $2 AND status = 'pending'",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(outcome.as_str())
        .bind(user.id)
        .bind(now)
        .bind(note)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

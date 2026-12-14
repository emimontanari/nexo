//! "Vacaciones ya otorgadas" rows (#53, server only): each valid row is a
//! request already approved, loaded and approved by the admin, under the
//! rules of an admin loading for someone else that apply to history (S2 of
//! `odd/tasks/vacaciones-cierre.md`): past dates allowed, an active legajo,
//! a type that is offered, up to 365 days, a comment of up to 250
//! characters and no day shared with another pending or approved request
//! of the person (S1; the database's exclusion constraint is what refuses
//! it, and a refusal is the row's error). The request rules, blocked
//! dates, balance and caps are about asking: they are not checked, but a
//! vacation balance the sheet leaves below 0 is a warning. No notice is
//! sent: it is history.
//!
//! A type in hours takes its `horas` as the request form does (S9 of
//! `odd/tasks/licencias-referencia.md`); a type in days refuses them. The
//! hours-bank type needs the company's bank on and takes the hours from
//! the person's bank as an approval does: the bank cannot go below 0, so
//! one that does not have them is the row's error, history or not.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use super::balances_db::days_text;
use super::db::{email_cell, Person, Written, EMAIL_REQUIRED, PERSON_UNKNOWN};
use super::parse::{fields, parse_date, Record};
use super::types::SheetRow;
use crate::auth::AuthUser;
use crate::leaves::create::{COMMENT_MAX, COMMENT_TOO_LONG, MAX_DAYS, TARGET_INACTIVE, TOO_LONG};
use crate::leaves::hours::{
    hours_text, minutes_from_hours, parse_hours, BANK_OFF, HOURS_NOT_FOR_DAYS, NO_HOURS,
};
use crate::vacaciones::admin::types::{ARCHIVED_TYPE, HIDDEN_TYPE};

pub const TYPE_REQUIRED: &str = "Falta el tipo.";
pub const TYPE_UNKNOWN: &str = "Ese tipo de permiso no existe.";
pub const OWN_ABSENCE: &str =
    "No podés cargarte una ausencia aprobada a vos: la tiene que cargar otra persona de RR.HH.";
pub const END_BEFORE_START: &str = "La fecha de fin no puede ser anterior a la de inicio.";

fn date_invalid(which: &str) -> String {
    format!("La fecha «{which}» no es válida: usá d/m/aaaa o aaaa-mm-dd.")
}

fn in_file_overlap(line: usize) -> String {
    format!("Se superpone con la fila {line} de esta planilla.")
}

/// The warning of a row that leaves `period`'s balance at `remaining`.
pub fn balance_warning(period: i32, remaining: i64) -> String {
    format!("Con esta planilla, el saldo del período {period} queda en {remaining} días.")
}

pub(super) fn dmy(day: NaiveDate) -> String {
    format!("{}/{}/{}", day.day(), day.month(), day.year())
}

/// A leave type of the company as a row reads it.
struct Kind {
    id: Uuid,
    code: String,
    name: String,
    archived: bool,
    visible: bool,
    hours: bool,
    /// The hours-bank type: it takes its hours from the bank.
    bank: bool,
    deducts: bool,
}

/// A row ready to write.
struct Absence<'a> {
    person: &'a Person,
    kind: &'a Kind,
    start: NaiveDate,
    end: NaiveDate,
    /// The hours of a type in hours.
    hours: Option<i64>,
    reason: Option<String>,
}

/// The type a cell names: its code, else its name (any case).
fn find_kind<'a>(kinds: &'a [Kind], cell: &str) -> Result<&'a Kind, String> {
    let wanted = cell.to_lowercase();
    if wanted.is_empty() {
        return Err(TYPE_REQUIRED.into());
    }
    let kind = kinds
        .iter()
        .find(|k| k.code == wanted)
        .or_else(|| kinds.iter().find(|k| k.name.to_lowercase() == wanted))
        .ok_or(TYPE_UNKNOWN)?;
    if kind.archived {
        return Err(ARCHIVED_TYPE.into());
    }
    if !kind.visible {
        return Err(HIDDEN_TYPE.into());
    }
    Ok(kind)
}

/// What `record` asks for, or why it cannot apply (before the database).
/// `bank_on`: the company's hours bank is on.
fn check<'a>(
    record: &Record,
    columns: &[Option<usize>],
    people: &'a HashMap<String, Person>,
    kinds: &'a [Kind],
    user: &AuthUser,
    bank_on: bool,
) -> Result<Absence<'a>, String> {
    let cells = fields(record, columns)?;
    let email = cells[0].to_lowercase();
    if email.is_empty() {
        return Err(EMAIL_REQUIRED.into());
    }
    let person = people.get(&email).ok_or(PERSON_UNKNOWN)?;
    if !person.active {
        return Err(TARGET_INACTIVE.into());
    }
    if user.employee_id == Some(person.id) {
        return Err(OWN_ABSENCE.into());
    }
    let kind = find_kind(kinds, cells[1])?;
    if kind.bank && !bank_on {
        return Err(BANK_OFF.into());
    }
    let hours = if kind.hours {
        Some(parse_hours(cells[4])?)
    } else if cells[4].is_empty() {
        None
    } else {
        return Err(HOURS_NOT_FOR_DAYS.into());
    };
    let start = parse_date(cells[2]).ok_or_else(|| date_invalid("desde"))?;
    let end = parse_date(cells[3]).ok_or_else(|| date_invalid("hasta"))?;
    if end < start {
        return Err(END_BEFORE_START.into());
    }
    if crate::leaves::ssr::days_between(start, end) > MAX_DAYS {
        return Err(TOO_LONG.into());
    }
    let reason = (!cells[5].is_empty()).then(|| cells[5].to_owned());
    if reason
        .as_deref()
        .is_some_and(|text| text.chars().count() > COMMENT_MAX)
    {
        return Err(COMMENT_TOO_LONG.into());
    }
    Ok(Absence {
        person,
        kind,
        start,
        end,
        hours,
        reason,
    })
}

/// The company's leave types.
async fn kinds(conn: &mut PgConnection, tenant_id: Uuid) -> Result<Vec<Kind>, ServerFnError> {
    type Row = (Uuid, String, String, bool, bool, String, bool);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, code, name, archived_at IS NOT NULL, visible, unit, deducts_balance \
         FROM leave_types WHERE tenant_id = $1 ORDER BY position NULLS LAST, name, id",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, code, name, archived, visible, unit, deducts)| Kind {
            id,
            name,
            archived,
            visible,
            hours: unit == crate::leaves::hours::UNIT_HOURS,
            bank: unit == crate::leaves::hours::UNIT_HOURS
                && code == crate::leaves::hours::BANK_CODE,
            code,
            deducts,
        })
        .collect())
}

/// Writes `absence` approved by `user`, in a savepoint, and returns the
/// request's id: a day shared with another request of the person (the
/// exclusion constraint) rolls back only this row and is its error. A row
/// of the hours-bank type takes its hours from the person's bank under
/// their hours lock, as an approval does
/// ([`crate::leaves::hours::ssr::consume`]); a bank that does not have them
/// rolls back only this row too.
async fn insert(
    conn: &mut PgConnection,
    user: &AuthUser,
    absence: &Absence<'_>,
) -> Result<Result<Uuid, String>, ServerFnError> {
    let mut row = conn.begin().await?;
    let inserted: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, reason, status, \
              approver_id, decided_at, created_by, hours) \
         VALUES ($1, $2, $3, $4, $5, $6, 'approved', $7, now(), $7, $8) RETURNING id",
    )
    .bind(user.tenant_id)
    .bind(absence.person.id)
    .bind(absence.kind.id)
    .bind(absence.start)
    .bind(absence.end)
    .bind(&absence.reason)
    .bind(user.id)
    .bind(absence.hours.and_then(|hours| i32::try_from(hours).ok()))
    .fetch_one(&mut *row)
    .await;
    match inserted {
        Ok(id) => {
            if let (true, Some(hours)) = (absence.kind.bank, absence.hours) {
                let (tenant_id, person) = (user.tenant_id, absence.person.id);
                crate::leaves::ssr::lock_balance(&mut row, "hours", tenant_id, person).await?;
                let minutes = minutes_from_hours(hours);
                let taken =
                    crate::leaves::hours::ssr::consume(&mut row, tenant_id, person, id, minutes)
                        .await;
                match taken {
                    Ok(()) => {}
                    Err(ServerFnError::ServerError(text))
                        if text == NO_HOURS || text == BANK_OFF =>
                    {
                        row.rollback().await?;
                        return Ok(Err(text));
                    }
                    Err(err) => return Err(err),
                }
            }
            row.commit().await?;
            Ok(Ok(id))
        }
        Err(err) if crate::leaves::create::ssr::overlap_violation(&err) => {
            row.rollback().await?;
            let (from, to) = crate::leaves::create::ssr::overlapping(
                conn,
                user.tenant_id,
                absence.person.id,
                absence.start,
                absence.end,
            )
            .await?
            .unwrap_or((absence.start, absence.end));
            Ok(Err(crate::leaves::create::overlap_message(from, to, true)))
        }
        Err(err) => Err(err.into()),
    }
}

/// Checks every row and writes each valid one (in the caller's
/// transaction) with the request it created, then warns on the rows of a
/// deducting type whose period balance ends below 0.
pub async fn apply(
    conn: &mut PgConnection,
    user: &AuthUser,
    rows: &[Record],
    columns: &[Option<usize>],
    people: &HashMap<String, Person>,
) -> Result<Vec<(SheetRow, Option<Written>)>, ServerFnError> {
    let kinds = kinds(&mut *conn, user.tenant_id).await?;
    let bank_on = crate::leaves::hours::ssr::enabled(&mut *conn, user.tenant_id).await?;
    let policy = crate::leaves::policy_store::policy_for(&mut *conn, user.tenant_id).await?;
    let mut written: Vec<(Uuid, NaiveDate, NaiveDate, usize)> = Vec::new();
    let mut deducting: BTreeMap<i32, Vec<(Uuid, usize)>> = BTreeMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for record in rows {
        let mut row = SheetRow {
            line: record.line,
            email: email_cell(record, columns),
            detail: String::new(),
            error: None,
            warning: None,
        };
        let checked = check(record, columns, people, &kinds, user, bank_on).and_then(|absence| {
            let earlier = written.iter().find(|(id, from, to, _)| {
                *id == absence.person.id && *from <= absence.end && *to >= absence.start
            });
            match earlier {
                Some((.., line)) => Err(in_file_overlap(*line)),
                None => Ok(absence),
            }
        });
        let result = match checked {
            Ok(absence) => insert(&mut *conn, user, &absence)
                .await?
                .map(|request| (absence, request)),
            Err(error) => Err(error),
        };
        let mut change = None;
        match result {
            Ok((absence, request)) => {
                let (id, start, end) = (absence.person.id, absence.start, absence.end);
                written.push((id, start, end, record.line));
                if absence.kind.deducts {
                    let period = policy.period_of(start);
                    deducting.entry(period).or_default().push((id, out.len()));
                }
                let amount = match absence.hours {
                    Some(hours) => hours_text(minutes_from_hours(hours)),
                    None => days_text(crate::leaves::ssr::days_between(start, end)),
                };
                row.detail = format!(
                    "{} del {} al {} ({amount})",
                    absence.kind.name,
                    dmy(start),
                    dmy(end),
                );
                change = Some(Written::Absence {
                    employee: id,
                    request,
                    kind: absence.kind.name.clone(),
                    start,
                    end,
                    hours: absence.hours,
                });
            }
            Err(error) => row.error = Some(error),
        }
        out.push((row, change));
    }
    for (period, members) in deducting {
        let mut ids: Vec<Uuid> = members.iter().map(|(id, _)| *id).collect();
        // A person's rows need not be next to each other.
        ids.sort_unstable();
        ids.dedup();
        let balances = crate::leaves::balance::summaries_under(
            &mut *conn,
            &policy,
            user.tenant_id,
            &ids,
            period,
        )
        .await?;
        for (id, at) in members {
            let remaining = balances.get(&id).map_or(0, |b| b.remaining_days);
            if remaining < 0 {
                out[at].0.warning = Some(balance_warning(period, remaining));
            }
        }
    }
    Ok(out)
}

//! Checking and writing a sheet (server only). Preview and confirm run the
//! same code: one transaction holding the tenant's policy lock and the
//! balance lock of every person the sheet names (in id order), where each
//! valid row is written as it is checked. The preview always rolls it
//! back; the confirm commits it, with one change-log entry and the
//! import's trail (`leave_sheet_imports` and a row of
//! `leave_sheet_import_rows` per written row), only when every row is
//! valid or the admin chose to skip the wrong ones.

use std::collections::HashMap;

use chrono::NaiveDate;
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::parse::{columns, fields, parse, Record};
use super::types::{
    rows_text, ImportedRow, SheetImport, SheetKind, SheetReport, IMPORTS_MAX,
    NOTHING_IMPORTED_ERRORS, NOTHING_VALID,
};
use crate::auth::AuthUser;
use crate::permissions::{ssr::AdminOnly, Permission};

pub const DENIED: &str = "No tenés permisos para esta acción.";
pub const EMAIL_REQUIRED: &str = "Falta el correo.";
/// Also for someone of another company: it reveals nothing of it.
pub const PERSON_UNKNOWN: &str = "No hay nadie con ese correo en tu empresa.";

/// The row that already named the same person.
pub fn repeated(line: usize) -> String {
    format!("Esa persona ya aparece en la fila {line}.")
}

/// What the call does with the checked rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Writes nothing.
    Preview,
    /// Writes every valid row; with any row in error, only if `valid_only`.
    Import { valid_only: bool },
}

/// A person of the company the sheet names, as read under their lock.
#[derive(Clone, Debug)]
pub struct Person {
    pub id: Uuid,
    pub active: bool,
    pub opening: i32,
}

/// What a written row changed, kept in the import's trail.
#[derive(Clone, Debug)]
pub enum Written {
    /// The opening balance of `employee`, from `old` to `new` days.
    Balance { employee: Uuid, old: i32, new: i32 },
    /// The approved `request` of `employee` created by the row, with its
    /// hours when its type is in hours.
    Absence {
        employee: Uuid,
        request: Uuid,
        kind: String,
        start: NaiveDate,
        end: NaiveDate,
        hours: Option<i64>,
    },
}

/// Writes the trail of an import of `kind` by `user`: one entry and a row
/// per written line (in the caller's transaction).
async fn write_trail(
    conn: &mut PgConnection,
    user: &AuthUser,
    kind: SheetKind,
    written: &[(usize, Written)],
) -> Result<(), ServerFnError> {
    let import_id: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_sheet_imports (tenant_id, kind, imported_by, row_count) \
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(user.tenant_id)
    .bind(kind.stored())
    .bind(user.id)
    .bind(i32::try_from(written.len()).unwrap_or(i32::MAX))
    .fetch_one(&mut *conn)
    .await?;
    for (line, row) in written {
        let line = i32::try_from(*line).unwrap_or(i32::MAX);
        let query = sqlx::query(
            "INSERT INTO leave_sheet_import_rows \
                 (tenant_id, import_id, line, employee_id, old_days, new_days, \
                  leave_request_id, leave_type_name, start_date, end_date, hours) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(user.tenant_id)
        .bind(import_id)
        .bind(line);
        let query = match row {
            Written::Balance { employee, old, new } => query
                .bind(employee)
                .bind(Some(*old))
                .bind(Some(*new))
                .bind(None::<Uuid>)
                .bind(None::<String>)
                .bind(None::<NaiveDate>)
                .bind(None::<NaiveDate>)
                .bind(None::<i32>),
            Written::Absence {
                employee,
                request,
                kind,
                start,
                end,
                hours,
            } => query
                .bind(employee)
                .bind(None::<i32>)
                .bind(None::<i32>)
                .bind(Some(*request))
                .bind(Some(kind))
                .bind(Some(*start))
                .bind(Some(*end))
                .bind(hours.and_then(|hours| i32::try_from(hours).ok())),
        };
        query.execute(&mut *conn).await?;
    }
    Ok(())
}

/// What a row of the trail changed, in words (an absence in hours says
/// them).
fn change_text(
    days: (Option<i32>, Option<i32>),
    request: Option<Uuid>,
    kind: Option<String>,
    dates: (Option<NaiveDate>, Option<NaiveDate>),
    hours: Option<i32>,
) -> String {
    match (days, request, kind, dates) {
        ((Some(old), Some(new)), ..) => {
            let new = super::balances_db::days_text(i64::from(new));
            format!("Saldo inicial: {old} → {new}")
        }
        (_, Some(request), Some(kind), (Some(start), Some(end))) => {
            let (start, end) = (super::absences_db::dmy(start), super::absences_db::dmy(end));
            let hours = hours.map_or_else(String::new, |hours| {
                let minutes = crate::leaves::hours::minutes_from_hours(i64::from(hours));
                format!(", {}", crate::leaves::hours::hours_text(minutes))
            });
            format!("{kind} del {start} al {end}{hours} (solicitud {request})")
        }
        _ => String::new(),
    }
}

/// The latest [`IMPORTS_MAX`] imports of `user`'s company, newest first,
/// with each written row. Admins only. "Newest" is the order they were
/// recorded in (`seq`, an identity given at the insert), never their
/// instant: `imported_at` is the start of the writing transaction, which
/// a clock that steps back can stamp earlier than the import before.
pub async fn recent_imports(
    pool: &PgPool,
    user: &AuthUser,
) -> Result<Vec<SheetImport>, ServerFnError> {
    const { AdminOnly::new(Permission::LeaveImport) }.check(user)?;
    let tenant_id = user.tenant_id;
    let mut conn = pool.acquire().await?;
    let zone = crate::leaves::clock::time_zone_in(&mut conn, tenant_id).await?;
    let heads: Vec<(Uuid, String, String, String, i32)> = sqlx::query_as(
        "SELECT i.id, COALESCE(e.first_name || ' ' || e.last_name, u.email), \
                to_char(i.imported_at AT TIME ZONE $2, 'DD/MM/YYYY HH24:MI'), \
                i.kind, i.row_count \
         FROM leave_sheet_imports i \
         JOIN users u ON u.id = i.imported_by AND u.tenant_id = i.tenant_id \
         LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = i.tenant_id \
         WHERE i.tenant_id = $1 \
         ORDER BY i.seq DESC \
         LIMIT $3",
    )
    .bind(tenant_id)
    .bind(&zone)
    .bind(IMPORTS_MAX)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = heads.iter().map(|head| head.0).collect();
    type Line = (
        Uuid,
        i32,
        String,
        Option<i32>,
        Option<i32>,
        Option<Uuid>,
        Option<String>,
        Option<NaiveDate>,
        Option<NaiveDate>,
        Option<i32>,
    );
    let lines: Vec<Line> = sqlx::query_as(
        "SELECT r.import_id, r.line, COALESCE(e.first_name || ' ' || e.last_name, e.email), \
                r.old_days, r.new_days, r.leave_request_id, r.leave_type_name, \
                r.start_date, r.end_date, r.hours \
         FROM leave_sheet_import_rows r \
         JOIN employees e ON e.id = r.employee_id AND e.tenant_id = r.tenant_id \
         WHERE r.tenant_id = $1 AND r.import_id = ANY($2) \
         ORDER BY r.line",
    )
    .bind(tenant_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let mut rows: HashMap<Uuid, Vec<ImportedRow>> = HashMap::new();
    for (import, line, person, old, new, request, kind, start, end, hours) in lines {
        rows.entry(import).or_default().push(ImportedRow {
            line: usize::try_from(line).unwrap_or_default(),
            person,
            change: change_text((old, new), request, kind, (start, end), hours),
        });
    }
    Ok(heads
        .into_iter()
        .map(|(id, who, when, kind, count)| SheetImport {
            when,
            who,
            kind: if kind == SheetKind::Absences.stored() {
                SheetKind::Absences
            } else {
                SheetKind::Balances
            },
            count: usize::try_from(count).unwrap_or_default(),
            rows: rows.remove(&id).unwrap_or_default(),
        })
        .collect())
}

/// `text` as shown back in the preview: without control characters and
/// at most 120 characters.
pub fn cell_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(120).collect()
}

/// The e-mail of `record` as written, for the preview.
pub fn email_cell(record: &Record, columns: &[Option<usize>]) -> String {
    columns[0]
        .and_then(|at| record.cells.get(at))
        .map_or_else(String::new, |cell| cell_text(cell.trim()))
}

/// The people of `tenant_id` named in `rows`, by lower-case e-mail, each
/// one's balance lock taken (in id order, so two sheets never deadlock)
/// before their status and opening balance are read.
async fn lock_people(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    rows: &[Record],
    columns: &[Option<usize>],
) -> Result<HashMap<String, Person>, ServerFnError> {
    let emails: Vec<String> = rows
        .iter()
        .filter_map(|record| fields(record, columns).ok())
        .map(|cells| cells[0].to_lowercase())
        .filter(|email| !email.is_empty())
        .collect();
    let query = "SELECT id, lower(email), status = 'active', opening_leave_days FROM employees \
                 WHERE tenant_id = $1 AND lower(email) = ANY($2) ORDER BY id";
    let ids: Vec<(Uuid, String, bool, i32)> = sqlx::query_as(query)
        .bind(tenant_id)
        .bind(&emails)
        .fetch_all(&mut *conn)
        .await?;
    for (id, ..) in &ids {
        crate::leaves::ssr::lock_balance(&mut *conn, "leave", tenant_id, *id).await?;
    }
    let people: Vec<(Uuid, String, bool, i32)> = sqlx::query_as(query)
        .bind(tenant_id)
        .bind(&emails)
        .fetch_all(&mut *conn)
        .await?;
    Ok(people
        .into_iter()
        .map(|(id, email, active, opening)| {
            (
                email,
                Person {
                    id,
                    active,
                    opening,
                },
            )
        })
        .collect())
}

/// Checks `content` as a sheet of `kind` for `user`'s company and, with
/// [`Mode::Import`], writes it. Only admins, with an active legajo (or
/// none); a file that cannot be read as the sheet is refused whole.
pub async fn run(
    pool: &PgPool,
    user: &AuthUser,
    kind: SheetKind,
    content: &str,
    mode: Mode,
) -> Result<SheetReport, ServerFnError> {
    const { AdminOnly::new(Permission::LeaveImport) }.check(user)?;
    let records = parse(content).map_err(ServerFnError::new)?;
    let (header, rows) = records
        .split_first()
        .ok_or_else(|| ServerFnError::new(super::types::EMPTY_SHEET))?;
    let columns = columns(kind, &header.cells).map_err(ServerFnError::new)?;
    let tenant_id = user.tenant_id;
    let mut tx = pool.begin().await?;
    crate::leaves::create::ssr::ensure_active_user(&mut tx, tenant_id, user.id).await?;
    crate::leaves::policy_store::lock_policy(&mut tx, tenant_id).await?;
    let people = lock_people(&mut tx, tenant_id, rows, &columns).await?;
    let checked = match kind {
        SheetKind::Balances => {
            super::balances_db::apply(&mut tx, user, rows, &columns, &people).await?
        }
        SheetKind::Absences => {
            super::absences_db::apply(&mut tx, user, rows, &columns, &people).await?
        }
    };
    let mut written = Vec::new();
    let mut rows = Vec::with_capacity(checked.len());
    for (row, change) in checked {
        if let Some(change) = change {
            written.push((row.line, change));
        }
        rows.push(row);
    }
    let invalid = rows.iter().filter(|row| row.error.is_some()).count();
    let mut report = SheetReport {
        valid: rows.len() - invalid,
        invalid,
        warnings: rows.iter().filter(|row| row.warning.is_some()).count(),
        rows,
        imported: None,
        notice: None,
    };
    let Mode::Import { valid_only } = mode else {
        tx.rollback().await?;
        return Ok(report);
    };
    if !report.importable(valid_only) {
        tx.rollback().await?;
        report.imported = Some(0);
        report.notice = Some(
            if report.valid == 0 {
                NOTHING_VALID
            } else {
                NOTHING_IMPORTED_ERRORS
            }
            .into(),
        );
        return Ok(report);
    }
    let summary = rows_text(report.valid);
    super::super::policies::save::log_one(&mut tx, user, kind.log_field(), "", &summary).await?;
    write_trail(&mut tx, user, kind, &written).await?;
    tx.commit().await?;
    report.imported = Some(report.valid);
    Ok(report)
}

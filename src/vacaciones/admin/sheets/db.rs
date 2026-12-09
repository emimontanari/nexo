//! Checking and writing a sheet (server only). Preview and confirm run the
//! same code: one transaction holding the tenant's policy lock and the
//! balance lock of every person the sheet names (in id order), where each
//! valid row is written as it is checked. The preview always rolls it
//! back; the confirm commits it, with one change-log entry, only when
//! every row is valid or the admin chose to skip the wrong ones.

use std::collections::HashMap;

use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::parse::{columns, fields, parse, Record};
use super::types::{
    rows_text, SheetKind, SheetReport, SheetRow, NOTHING_IMPORTED_ERRORS, NOTHING_VALID,
};
use crate::auth::{AuthUser, Role};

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
    if user.role != Role::Admin {
        return Err(ServerFnError::new(DENIED));
    }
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
    let rows: Vec<SheetRow> = match kind {
        SheetKind::Balances => {
            super::balances_db::apply(&mut tx, tenant_id, rows, &columns, &people).await?
        }
        SheetKind::Absences => {
            super::absences_db::apply(&mut tx, user, rows, &columns, &people).await?
        }
    };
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
    let written = rows_text(report.valid);
    super::super::policies::save::log_one(&mut tx, user, kind.log_field(), "", &written).await?;
    tx.commit().await?;
    report.imported = Some(report.valid);
    Ok(report)
}

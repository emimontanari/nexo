//! "Saldos iniciales" rows (#52, server only): `email;dias` sets the
//! person's opening balance (`employees.opening_leave_days`, S7 of
//! `odd/tasks/vacaciones-periodo-lct.md`), the value the balance engine
//! carries into their first period. The days follow the legajo form's
//! rule ([`crate::employees::parse_opening`]).

use std::collections::HashMap;

use leptos::prelude::*;
use sqlx::PgConnection;
use uuid::Uuid;

use super::db::{email_cell, repeated, Person, Written, EMAIL_REQUIRED, PERSON_UNKNOWN};
use super::parse::{fields, Record};
use super::types::SheetRow;
use crate::auth::AuthUser;

/// A row naming the admin's own legajo, as the absences sheet refuses it.
pub const OWN_BALANCE: &str =
    "No podés cargar tu propio saldo inicial; pedile a otra persona de RR.HH.";

/// "1 día", "8 días".
pub fn days_text(days: i64) -> String {
    if days == 1 {
        "1 día".into()
    } else {
        format!("{days} días")
    }
}

/// The person and the new balance of `record`, or why it cannot apply.
fn check<'a>(
    record: &Record,
    columns: &[Option<usize>],
    people: &'a HashMap<String, Person>,
    seen: &mut HashMap<Uuid, usize>,
    user: &AuthUser,
) -> Result<(&'a Person, i32), String> {
    let cells = fields(record, columns)?;
    let email = cells[0].to_lowercase();
    if email.is_empty() {
        return Err(EMAIL_REQUIRED.into());
    }
    let person = people.get(&email).ok_or(PERSON_UNKNOWN)?;
    if let Some(first) = seen.get(&person.id) {
        return Err(repeated(*first));
    }
    seen.insert(person.id, record.line);
    if !person.active {
        return Err(crate::leaves::create::TARGET_INACTIVE.into());
    }
    if user.employee_id == Some(person.id) {
        return Err(OWN_BALANCE.into());
    }
    let days = crate::employees::parse_opening(Some(cells[1]))?
        .ok_or(crate::employees::OPENING_INVALID)?;
    Ok((person, days))
}

/// Checks every row and writes each valid one (in the caller's
/// transaction), with what it changed.
pub async fn apply(
    conn: &mut PgConnection,
    user: &AuthUser,
    rows: &[Record],
    columns: &[Option<usize>],
    people: &HashMap<String, Person>,
) -> Result<Vec<(SheetRow, Option<Written>)>, ServerFnError> {
    let tenant_id = user.tenant_id;
    let mut seen = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for record in rows {
        let mut row = SheetRow {
            line: record.line,
            email: email_cell(record, columns),
            detail: String::new(),
            error: None,
            warning: None,
        };
        let mut change = None;
        match check(record, columns, people, &mut seen, user) {
            Ok((person, days)) => {
                sqlx::query(
                    "UPDATE employees SET opening_leave_days = $1 WHERE id = $2 AND tenant_id = $3",
                )
                .bind(days)
                .bind(person.id)
                .bind(tenant_id)
                .execute(&mut *conn)
                .await?;
                row.detail = format!("{} (antes {})", days_text(i64::from(days)), person.opening);
                change = Some(Written::Balance {
                    employee: person.id,
                    old: person.opening,
                    new: days,
                });
            }
            Err(error) => row.error = Some(error),
        }
        out.push((row, change));
    }
    Ok(out)
}

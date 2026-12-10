//! The "Aprobadores" card's reads and writes (S8 of
//! `odd/tasks/vacaciones-cierre.md`), server only. Every query is scoped to
//! the caller's tenant; each write checks its values first, runs under the
//! tenant's policy lock and logs the change in the same transaction, as the
//! other sections do ([`super::save::log_one`]).
//!
//! An approver or a substitute is only ever a user who could decide: a
//! leader or an admin of the company whose legajo is active (or who has
//! none). The resolution
//! ([`crate::leaves::approver`]) reads the same rule and, should one become
//! unusable later, ignores it and falls back to the next step.

use chrono::NaiveDate;
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::approvers::{
    rule_field, rule_value, state_of, substitute_field, substitute_value, ApproverOption,
    ApproverRuleInput, ApproverRuleRow, SubstituteInput, SubstituteRow, TargetOption,
    APPROVER_INVALID, AREA, PERSON, RULE_EXISTS, RULE_UNKNOWN, SUBSTITUTE_UNKNOWN, TARGET_UNKNOWN,
};
use super::save::log_one;
use crate::auth::AuthUser;
use crate::leaves::policy_store::lock_policy;

/// The users of `tenant_id` a rule or a substitution may name: leaders and
/// admins whose legajo is active, or who have none, by name.
pub async fn approvers(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<ApproverOption>, ServerFnError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT u.id, COALESCE(e.first_name || ' ' || e.last_name, u.email) \
         FROM users u \
         LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
         WHERE u.tenant_id = $1 AND u.role IN ('leader', 'admin') \
           AND (u.employee_id IS NULL OR e.status = 'active') \
         ORDER BY 2",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| ApproverOption { id, name })
        .collect())
}

/// The people of `tenant_id` a rule can target: their legajos, by name.
pub async fn people(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<TargetOption>, ServerFnError> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, (first_name || ' ' || last_name) FROM employees \
         WHERE tenant_id = $1 ORDER BY last_name, first_name",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| TargetOption { id, name })
        .collect())
}

/// The áreas of `tenant_id` a rule can target, by name.
pub async fn areas(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<TargetOption>, ServerFnError> {
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, name FROM departments WHERE tenant_id = $1 ORDER BY name")
            .bind(tenant_id)
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| TargetOption { id, name })
        .collect())
}

/// The rules of `tenant_id`, by target.
pub async fn rules(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<ApproverRuleRow>, ServerFnError> {
    type Row = (Uuid, String, Option<String>, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT r.id, r.scope, COALESCE(e.first_name || ' ' || e.last_name, d.name) AS target, \
                COALESCE(a.first_name || ' ' || a.last_name, u.email) AS approver \
         FROM leave_approver_rules r \
         JOIN users u ON u.id = r.approver_user_id AND u.tenant_id = r.tenant_id \
         LEFT JOIN employees a ON a.id = u.employee_id AND a.tenant_id = u.tenant_id \
         LEFT JOIN employees e ON e.id = r.employee_id AND e.tenant_id = r.tenant_id \
         LEFT JOIN departments d ON d.id = r.department_id AND d.tenant_id = r.tenant_id \
         WHERE r.tenant_id = $1 \
         ORDER BY target, r.id",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, scope, target, approver)| ApproverRuleRow {
            id,
            scope,
            target: target.unwrap_or_else(|| "—".to_owned()),
            approver,
        })
        .collect())
}

/// The substitutions of `tenant_id`, the latest range first, each with its
/// state on `today` ([`state_of`]).
pub async fn substitutes(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<SubstituteRow>, ServerFnError> {
    let today = crate::leaves::clock::today_in(&mut *conn, tenant_id).await?;
    type Row = (Uuid, NaiveDate, NaiveDate, String, String);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.id, s.from_date, s.to_date, \
                COALESCE(ae.first_name || ' ' || ae.last_name, au.email) AS approver, \
                COALESCE(se.first_name || ' ' || se.last_name, su.email) AS substitute \
         FROM leave_approver_substitutes s \
         JOIN users au ON au.id = s.approver_user_id AND au.tenant_id = s.tenant_id \
         LEFT JOIN employees ae ON ae.id = au.employee_id AND ae.tenant_id = au.tenant_id \
         JOIN users su ON su.id = s.substitute_user_id AND su.tenant_id = s.tenant_id \
         LEFT JOIN employees se ON se.id = su.employee_id AND se.tenant_id = su.tenant_id \
         WHERE s.tenant_id = $1 \
         ORDER BY s.from_date DESC, s.id",
    )
    .bind(tenant_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, from, to, approver, substitute)| SubstituteRow {
            id,
            approver,
            substitute,
            from,
            to,
            state: state_of(today, from, to).to_owned(),
        })
        .collect())
}

/// The name of the user `id` of `tenant_id`, as the history says it.
async fn user_name(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<Option<String>, ServerFnError> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT COALESCE(e.first_name || ' ' || e.last_name, u.email) \
         FROM users u \
         LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
         WHERE u.id = $1 AND u.tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(conn)
    .await?;
    Ok(name)
}

/// The name of the person or área a rule targets, when it is one of
/// `tenant_id`'s.
async fn target_name(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    person: bool,
    target: Uuid,
) -> Result<Option<String>, ServerFnError> {
    let name: Option<String> = if person {
        sqlx::query_scalar(
            "SELECT (first_name || ' ' || last_name) FROM employees \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(target)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?
    } else {
        sqlx::query_scalar("SELECT name FROM departments WHERE id = $1 AND tenant_id = $2")
            .bind(target)
            .bind(tenant_id)
            .fetch_optional(conn)
            .await?
    };
    Ok(name)
}

/// That `user` may be named as an approver or substitute of `tenant_id`.
async fn checked_approver(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<(), ServerFnError> {
    let offered = approvers(conn, tenant_id)
        .await?
        .iter()
        .any(|option| option.id == id);
    if offered {
        Ok(())
    } else {
        Err(ServerFnError::new(APPROVER_INVALID))
    }
}

/// Fixes the approver of a person or of an área (S8): one rule per target,
/// which replaces nothing and is changed by deleting it and adding another.
pub async fn save_rule(
    pool: &PgPool,
    user: &AuthUser,
    input: &ApproverRuleInput,
) -> Result<(), ServerFnError> {
    let rule = input.parse().map_err(ServerFnError::new)?;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    let target = target_name(&mut tx, user.tenant_id, rule.person, rule.target)
        .await?
        .ok_or_else(|| ServerFnError::new(TARGET_UNKNOWN))?;
    checked_approver(&mut tx, user.tenant_id, rule.approver).await?;
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM leave_approver_rules \
                        WHERE tenant_id = $1 AND scope = $2 \
                          AND employee_id IS NOT DISTINCT FROM $3 \
                          AND department_id IS NOT DISTINCT FROM $4)",
    )
    .bind(user.tenant_id)
    .bind(if rule.person { PERSON } else { AREA })
    .bind(rule.person.then_some(rule.target))
    .bind((!rule.person).then_some(rule.target))
    .fetch_one(&mut *tx)
    .await?;
    if taken {
        return Err(ServerFnError::new(RULE_EXISTS));
    }
    sqlx::query(
        "INSERT INTO leave_approver_rules \
             (tenant_id, scope, employee_id, department_id, approver_user_id, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user.tenant_id)
    .bind(if rule.person { PERSON } else { AREA })
    .bind(rule.person.then_some(rule.target))
    .bind((!rule.person).then_some(rule.target))
    .bind(rule.approver)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    let approver = user_name(&mut tx, user.tenant_id, rule.approver)
        .await?
        .unwrap_or_default();
    log_one(
        &mut tx,
        user,
        &rule_field(&target),
        "",
        &rule_value(&approver),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes the rule `id` of the tenant (S8).
pub async fn delete_rule(pool: &PgPool, user: &AuthUser, id: &str) -> Result<(), ServerFnError> {
    let unknown = || ServerFnError::new(RULE_UNKNOWN);
    let id = Uuid::parse_str(id.trim()).map_err(|_| unknown())?;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    type Row = (String, Option<Uuid>, Option<Uuid>, Uuid);
    let row: Option<Row> = sqlx::query_as(
        "SELECT scope, employee_id, department_id, approver_user_id \
         FROM leave_approver_rules WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(user.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((_scope, employee_id, department_id, approver_user_id)) = row else {
        return Err(unknown());
    };
    let target = match (employee_id, department_id) {
        (Some(employee), _) => target_name(&mut tx, user.tenant_id, true, employee).await?,
        (_, Some(area)) => target_name(&mut tx, user.tenant_id, false, area).await?,
        _ => None,
    };
    let approver = user_name(&mut tx, user.tenant_id, approver_user_id).await?;
    sqlx::query("DELETE FROM leave_approver_rules WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(user.tenant_id)
        .execute(&mut *tx)
        .await?;
    log_one(
        &mut tx,
        user,
        &rule_field(&target.unwrap_or_default()),
        &rule_value(&approver.unwrap_or_default()),
        "",
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Designates `substitute` as the decider while `approver` is away (S8):
/// one row per (approver, first day).
pub async fn save_substitute(
    pool: &PgPool,
    user: &AuthUser,
    input: &SubstituteInput,
) -> Result<(), ServerFnError> {
    let substitute = input.parse().map_err(ServerFnError::new)?;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    checked_approver(&mut tx, user.tenant_id, substitute.approver).await?;
    checked_approver(&mut tx, user.tenant_id, substitute.substitute).await?;
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM leave_approver_substitutes \
                        WHERE tenant_id = $1 AND approver_user_id = $2 AND from_date = $3)",
    )
    .bind(user.tenant_id)
    .bind(substitute.approver)
    .bind(substitute.from)
    .fetch_one(&mut *tx)
    .await?;
    if taken {
        return Err(ServerFnError::new(
            "Esa persona ya tiene una sustitución que empieza ese día.",
        ));
    }
    sqlx::query(
        "INSERT INTO leave_approver_substitutes \
             (tenant_id, approver_user_id, substitute_user_id, from_date, to_date, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user.tenant_id)
    .bind(substitute.approver)
    .bind(substitute.substitute)
    .bind(substitute.from)
    .bind(substitute.to)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    let approver = user_name(&mut tx, user.tenant_id, substitute.approver)
        .await?
        .unwrap_or_default();
    let covered = user_name(&mut tx, user.tenant_id, substitute.substitute)
        .await?
        .unwrap_or_default();
    log_one(
        &mut tx,
        user,
        &substitute_field(&approver),
        "",
        &substitute_value(&covered, substitute.from, substitute.to),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes the substitution `id` of the tenant (S8).
pub async fn delete_substitute(
    pool: &PgPool,
    user: &AuthUser,
    id: &str,
) -> Result<(), ServerFnError> {
    let unknown = || ServerFnError::new(SUBSTITUTE_UNKNOWN);
    let id = Uuid::parse_str(id.trim()).map_err(|_| unknown())?;
    let mut tx = pool.begin().await?;
    lock_policy(&mut tx, user.tenant_id).await?;
    type Row = (Uuid, Uuid, NaiveDate, NaiveDate);
    let row: Option<Row> = sqlx::query_as(
        "SELECT approver_user_id, substitute_user_id, from_date, to_date \
         FROM leave_approver_substitutes WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(user.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((approver, substitute, from, to)) = row else {
        return Err(unknown());
    };
    let approver_name = user_name(&mut tx, user.tenant_id, approver).await?;
    let covered = user_name(&mut tx, user.tenant_id, substitute).await?;
    sqlx::query("DELETE FROM leave_approver_substitutes WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(user.tenant_id)
        .execute(&mut *tx)
        .await?;
    log_one(
        &mut tx,
        user,
        &substitute_field(&approver_name.unwrap_or_default()),
        &substitute_value(&covered.unwrap_or_default(), from, to),
        "",
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

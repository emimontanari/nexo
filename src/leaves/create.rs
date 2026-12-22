//! Creating a request (S1–S3 of `odd/tasks/vacaciones-cierre.md`, on top
//! of the type, date and blocking checks of earlier features): who loads
//! it ([`ssr::Author`], stored as `created_by`), the limits of the comment
//! and of the length, no past dates (except RR.HH. loading history for
//! someone else), an active legajo, and no day shared with another
//! pending or approved request of the same person.

/// Longest comment, in characters (the drawer counts the same).
pub const COMMENT_MAX: usize = 250;

/// The refusal of a longer comment.
pub const COMMENT_TOO_LONG: &str = "El comentario puede tener hasta 250 caracteres.";

/// Longest request, in calendar days.
pub const MAX_DAYS: i64 = 365;

/// The refusal of a longer request.
pub const TOO_LONG: &str = "Una solicitud puede durar hasta 365 días.";

/// The refusal of a start before today, in the company's zone.
pub const PAST_DATES: &str = "No podés pedir fechas que ya pasaron.";

/// The refusal of anything the module writes for a user whose legajo is
/// inactive (their own request, one for someone else, a decision, a
/// cancellation).
pub const OWN_INACTIVE: &str = "Tu legajo está inactivo.";

/// The refusal of a request for someone whose legajo is inactive.
pub const TARGET_INACTIVE: &str = "Esa persona tiene el legajo inactivo.";

/// The refusal of a request that shares a day with the pending or
/// approved one from `start` to `end`, about oneself or (`behalf`) about
/// the person it is for: "Ya tenés una solicitud para esos días (del 5/1
/// al 9/1)."
pub fn overlap_message(start: chrono::NaiveDate, end: chrono::NaiveDate, behalf: bool) -> String {
    use chrono::Datelike;
    let verb = if behalf { "tiene" } else { "tenés" };
    format!(
        "Ya {verb} una solicitud para esos días (del {}/{} al {}/{}).",
        start.day(),
        start.month(),
        end.day(),
        end.month()
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        overlap_message, COMMENT_MAX, COMMENT_TOO_LONG, MAX_DAYS, OWN_INACTIVE, PAST_DATES,
        TARGET_INACTIVE, TOO_LONG,
    };
    use crate::leaves::exception::ExceptionGrant;
    use crate::leaves::LeaveRequestInput;
    use chrono::{DateTime, NaiveDate, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    /// The single error for a requester without a legajo in the tenant.
    const NO_LINKED_EMPLOYEE: &str = "Tu usuario no tiene un legajo asociado.";

    /// The name of the exclusion constraint of migration 0020.
    const NO_OVERLAP: &str = "leave_requests_no_overlap";

    /// Who loads a request (S3): stored as its `created_by`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Author {
        /// The person asks for themselves; `user` is their account (none
        /// when it is not known, as in a load without a session).
        Own { user: Option<Uuid> },
        /// User `user` loads it for someone else; `past`: they hold
        /// `vacaciones.cargar_fechas_pasadas` over the person (T9 of
        /// `odd/tasks/usuarios-roles-ajustes.md`), so it may start before
        /// today.
        OnBehalf { user: Uuid, past: bool },
    }

    impl Author {
        fn user(self) -> Option<Uuid> {
            match self {
                Author::Own { user } => user,
                Author::OnBehalf { user, .. } => Some(user),
            }
        }

        fn behalf(self) -> bool {
            matches!(self, Author::OnBehalf { .. })
        }

        /// Only who holds `vacaciones.cargar_fechas_pasadas` over the person,
        /// loading for them, may start in the past.
        fn may_load_past(self) -> bool {
            matches!(self, Author::OnBehalf { past: true, .. })
        }
    }

    /// Whether `err` is the violation of the no-overlap constraint.
    pub fn overlap_violation(err: &sqlx::Error) -> bool {
        err.as_database_error()
            .is_some_and(|db| db.constraint() == Some(NO_OVERLAP))
    }

    /// Refuses with [`OWN_INACTIVE`] a user of `tenant_id` whose legajo is
    /// inactive. A user without a legajo has none to check.
    pub async fn ensure_active_user(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        user: Uuid,
    ) -> Result<(), ServerFnError> {
        let status: Option<String> = sqlx::query_scalar(
            "SELECT e.status FROM users u \
             JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             WHERE u.id = $1 AND u.tenant_id = $2",
        )
        .bind(user)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?;
        if status.as_deref() == Some("inactive") {
            return Err(ServerFnError::new(OWN_INACTIVE));
        }
        Ok(())
    }

    /// The account linked to legajo `employee_id` in `tenant_id`, if any:
    /// the author of a request the person makes for themselves.
    pub async fn linked_user(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
    ) -> Result<Option<Uuid>, ServerFnError> {
        let user = sqlx::query_scalar(
            "SELECT id FROM users WHERE tenant_id = $1 AND employee_id = $2 \
             ORDER BY created_at, id LIMIT 1",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .fetch_optional(pool)
        .await?;
        Ok(user)
    }

    /// The person's own request, made by the account linked to their
    /// legajo ([`create_with`]). Returns its id.
    pub async fn create(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
    ) -> Result<Uuid, ServerFnError> {
        let user = linked_user(pool, tenant_id, employee_id).await?;
        create_with(
            pool,
            tenant_id,
            employee_id,
            input,
            Author::Own { user },
            None,
        )
        .await
    }

    /// [`create_at`] now.
    pub async fn create_with(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
        author: Author,
        grant: Option<&ExceptionGrant>,
    ) -> Result<Uuid, ServerFnError> {
        create_at(
            pool,
            tenant_id,
            employee_id,
            input,
            author,
            grant,
            Utc::now(),
        )
        .await
    }

    /// Validates input and inserts a PENDING request of `employee_id` into
    /// `tenant_id`, loaded by `author`, as of instant `at` (its day in the
    /// company's zone is "today"). The requester must be an employee of
    /// that tenant (another tenant's id gets the same error as a
    /// nonexistent one) with an active legajo, and the author's own legajo
    /// must be active too. The leave type is looked up in that tenant's
    /// catalog and must not be archived; the comment has up to
    /// [`COMMENT_MAX`] characters, the request up to [`MAX_DAYS`] days and
    /// it starts today or later, unless an admin loads it for someone
    /// else. A deducting request that breaks a blocking rule is refused
    /// ([`blocked_refusal`]), unless RR.HH.'s `grant` (S9 of
    /// `odd/tasks/politicas-empresa.md`, only an admin for someone else)
    /// comes with a valid reason, kept with who and when. Last, under the
    /// person's balance lock, nothing pending or approved of theirs may
    /// share a day with it (S1; the database refuses it too). Returns its
    /// id.
    pub async fn create_at(
        pool: &PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        input: &LeaveRequestInput,
        author: Author,
        grant: Option<&ExceptionGrant>,
        at: DateTime<Utc>,
    ) -> Result<Uuid, ServerFnError> {
        if crate::employees::ssr::get_in_tenant(pool, tenant_id, employee_id)
            .await?
            .is_none()
        {
            return Err(ServerFnError::new(NO_LINKED_EMPLOYEE));
        }
        if let Author::OnBehalf { user, .. } = author {
            ensure_active_user(&mut *pool.acquire().await?, tenant_id, user).await?;
        }
        let code = input.leave_type_code.trim();
        if code.is_empty() {
            return Err(ServerFnError::new("Elegí un tipo de permiso."));
        }
        type Kind = (Uuid, bool, bool, String, bool);
        let Some((leave_type_id, archived, deducts, unit, visible)): Option<Kind> = sqlx::query_as(
            "SELECT id, archived_at IS NOT NULL, deducts_balance, unit, visible \
                 FROM leave_types WHERE tenant_id = $1 AND code = $2",
        )
        .bind(tenant_id)
        .bind(code)
        .fetch_optional(pool)
        .await?
        else {
            return Err(ServerFnError::new("Ese tipo de permiso no existe."));
        };
        // An archived type is no longer offered: no new requests for it.
        if archived {
            return Err(ServerFnError::new(
                crate::vacaciones::admin::types::ARCHIVED_TYPE,
            ));
        }
        // S5 of `licencias-referencia`: nor for one RR.HH. hid.
        if !visible {
            return Err(ServerFnError::new(
                crate::vacaciones::admin::types::HIDDEN_TYPE,
            ));
        }
        // S2, S3 of `licencias-referencia`: a type is asked in days or in
        // hours, and the bank's type only while the company enabled it.
        let hours = if unit == crate::leaves::hours::UNIT_HOURS {
            if code == crate::leaves::hours::BANK_CODE
                && !crate::leaves::hours::ssr::enabled(&mut *pool.acquire().await?, tenant_id)
                    .await?
            {
                return Err(ServerFnError::new(crate::leaves::hours::BANK_OFF));
            }
            Some(
                crate::leaves::hours::parse_hours(input.hours.as_deref().unwrap_or(""))
                    .map_err(ServerFnError::new)?,
            )
        } else {
            if input
                .hours
                .as_deref()
                .is_some_and(|hours| !hours.trim().is_empty())
            {
                return Err(ServerFnError::new(crate::leaves::hours::HOURS_NOT_FOR_DAYS));
            }
            None
        };

        let start = NaiveDate::parse_from_str(input.start_date.trim(), "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de inicio debe ser AAAA-MM-DD."))?;
        let end = NaiveDate::parse_from_str(input.end_date.trim(), "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de fin debe ser AAAA-MM-DD."))?;
        if end < start {
            return Err(ServerFnError::new(
                "La fecha de fin no puede ser anterior a la de inicio.",
            ));
        }
        if crate::leaves::ssr::days_between(start, end) > MAX_DAYS {
            return Err(ServerFnError::new(TOO_LONG));
        }
        let reason = normalize_optional(&input.reason);
        if reason
            .as_deref()
            .is_some_and(|text| text.chars().count() > COMMENT_MAX)
        {
            return Err(ServerFnError::new(COMMENT_TOO_LONG));
        }
        let today = crate::leaves::clock::today_at(pool, tenant_id, at).await?;
        if start < today && !author.may_load_past() {
            return Err(ServerFnError::new(PAST_DATES));
        }
        let refusal = if deducts {
            blocked_refusal(pool, tenant_id, start, end, today).await?
        } else {
            None
        };
        // S9: what blocks it yields only to a granted, valid reason.
        let exception = match (refusal, grant) {
            (None, _) => None,
            (Some(message), None) => return Err(ServerFnError::new(message)),
            (Some(_), Some(grant)) => Some((
                crate::leaves::exception::exception_reason(&grant.reason)
                    .map_err(ServerFnError::new)?,
                grant.by,
            )),
        };
        let (exception_reason, exception_by) = exception.unzip();
        // The author is always a user of the request's company. The
        // foreign key of migration 0019 only refuses an unknown id, not
        // another company's; the grant carries the caller's own user, so
        // this never fails from a session, but the trail is never written
        // with someone else's.
        if let Some(by) = exception_by {
            let ours: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND tenant_id = $2)",
            )
            .bind(by)
            .bind(tenant_id)
            .fetch_one(pool)
            .await?;
            if !ours {
                return Err(ServerFnError::new(
                    crate::leaves::exception::EXCEPTION_DENIED,
                ));
            }
        }

        // S1: one creation of the person at a time (the lock deactivating
        // the legajo and approving also take), so two overlapping ones
        // cannot both find the days free.
        let mut tx = pool.begin().await?;
        crate::leaves::ssr::lock_balance(&mut tx, "leave", tenant_id, employee_id).await?;
        let status: String =
            sqlx::query_scalar("SELECT status FROM employees WHERE id = $1 AND tenant_id = $2")
                .bind(employee_id)
                .bind(tenant_id)
                .fetch_one(&mut *tx)
                .await?;
        if status == "inactive" {
            return Err(ServerFnError::new(if author.behalf() {
                TARGET_INACTIVE
            } else {
                OWN_INACTIVE
            }));
        }
        if let Some((from, to)) = overlapping(&mut tx, tenant_id, employee_id, start, end).await? {
            return Err(ServerFnError::new(overlap_message(
                from,
                to,
                author.behalf(),
            )));
        }
        // S4 of `licencias-referencia`: what is left of the type's own cap
        // in the cycle, under the same lock.
        if let Some(cap) =
            crate::leaves::caps::ssr::of_type(&mut tx, tenant_id, leave_type_id).await?
        {
            let amount = hours.unwrap_or_else(|| crate::leaves::ssr::days_between(start, end));
            crate::leaves::caps::ssr::check_request(
                &mut tx,
                tenant_id,
                employee_id,
                &cap,
                start,
                amount,
            )
            .await?;
        }
        let inserted: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, hours, reason, \
                  exception_reason, exception_by, exception_at, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
                     CASE WHEN $8::text IS NULL THEN NULL ELSE now() END, $10) \
             RETURNING id",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(start)
        .bind(end)
        .bind(hours.map(|hours| hours as i32))
        .bind(reason)
        .bind(exception_reason)
        .bind(exception_by)
        .bind(author.user())
        .fetch_one(&mut *tx)
        .await;
        let id = match inserted {
            Ok(id) => id,
            // The backstop: a row written without the lock got there first.
            Err(err) if overlap_violation(&err) => {
                tx.rollback().await?;
                let mut conn = pool.acquire().await?;
                let (from, to) = overlapping(&mut conn, tenant_id, employee_id, start, end)
                    .await?
                    .unwrap_or((start, end));
                return Err(ServerFnError::new(overlap_message(
                    from,
                    to,
                    author.behalf(),
                )));
            }
            Err(err) => return Err(err.into()),
        };
        // S7: whoever decides it (or the person it was loaded for) is told,
        // in this transaction.
        crate::vacaciones::notices::ssr::requested(
            &mut tx,
            tenant_id,
            id,
            author.user(),
            author.behalf(),
        )
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    /// The first pending or approved request of `employee_id` in
    /// `tenant_id` sharing a day with `start..=end`: its dates.
    pub async fn overlapping(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<Option<(NaiveDate, NaiveDate)>, ServerFnError> {
        let found = sqlx::query_as(
            "SELECT start_date, end_date FROM leave_requests \
             WHERE tenant_id = $1 AND employee_id = $2 \
               AND status IN ('pending', 'approved') \
               AND start_date <= $4 AND end_date >= $3 \
             ORDER BY start_date, created_at LIMIT 1",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(start)
        .bind(end)
        .fetch_optional(conn)
        .await?;
        Ok(found)
    }

    /// The refusal of a request of a deducting type that breaks a rule the
    /// company set to "impide pedir" (S3 of `odd/tasks/politicas-empresa.md`)
    /// or falls on blocked dates at that level (S7), naming every one
    /// ([`crate::leaves::warnings::blocked_message`]); asked on `today` in
    /// the company's zone, as the approver's detail counts the notice.
    /// `None` when nothing blocks it.
    async fn blocked_refusal(
        pool: &PgPool,
        tenant_id: Uuid,
        start: NaiveDate,
        end: NaiveDate,
        today: NaiveDate,
    ) -> Result<Option<String>, ServerFnError> {
        use crate::leaves::{blocked, policy_store, warnings};
        let mut conn = pool.acquire().await?;
        let advice = policy_store::request_rules(&mut conn, tenant_id)
            .await?
            .advice();
        // S7: the blocked dates at "impide pedir" refuse it with the rules.
        let blocked =
            blocked::ssr::blocked_ranges(&mut conn, tenant_id, Some(start), Some(end)).await?;
        let found = warnings::request_warnings(&advice, &blocked, start, end, today, true);
        Ok(warnings::blocked_message(&warnings::blocking(
            &advice, &found,
        )))
    }

    /// Trims an optional field; empty strings become `None`.
    fn normalize_optional(value: &Option<String>) -> Option<String> {
        value
            .as_deref()
            .map(str::trim)
            .filter(|trimmed| !trimmed.is_empty())
            .map(str::to_string)
    }
}

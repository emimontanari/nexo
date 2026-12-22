//! Control de asistencia + turnos: the Reloj (today's clock and the month
//! history, [`clock`]).
//!
//! The Reloj lives in [`clock`] and reads every "today", every day of a
//! mark and the month it shows in the company's zone
//! ([`crate::leaves::clock`], S12 of `odd/tasks/asistencia.md`); its text
//! is in [`format`] and its rules in [`marks`], both pure so the server
//! renders and the browser hydrates the same strings for the same input.
//!
//! The old roster's endpoints (`assign_shift`, `assignable_employees`,
//! `shift_templates`, `team_week`) are gone: the schedule belongs to
//! [`crate::turnos`] and only RR.HH. writes it (L15). The rows they wrote
//! (`shift_assignments`) are still read, as published manual entries, by
//! the resolver every reader shares ([`crate::turnos::schedule`]).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod clock;
pub mod format;
pub mod marks;
mod page;
mod requests;

pub use page::AsistenciaPage;

#[cfg(all(test, feature = "ssr"))]
mod clock_tests;

/// An employee option for a `<select>` of people (the wall of culture
/// reads it; the schedule has its own [`crate::turnos::schedule::SchedulePerson`]).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct EmployeeOption {
    pub id: Uuid,
    pub name: String,
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;

    /// Today's date straight from the database clock — the single source of
    /// truth for day boundaries (the wasm build has no clock at all).
    pub async fn db_today(pool: &PgPool) -> Result<NaiveDate, ServerFnError> {
        let (today,): (NaiveDate,) = sqlx::query_as("SELECT CURRENT_DATE")
            .fetch_one(pool)
            .await?;
        Ok(today)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    //! The rows of the old roster (`shift_assignments`, migration 0004) are
    //! still read by the schedule every page shares, as published manual
    //! entries, and another company's rows never are. What wrote them (the
    //! old endpoints) is gone: only RR.HH. writes the schedule now (L15),
    //! through [`crate::turnos::assignment`].

    use crate::tenant::DEMO_ORG_ID;
    use crate::turnos::assignment::ssr::{range_for, View};
    use crate::turnos::schedule::RuleOrigin;
    use chrono::NaiveDate;
    use uuid::Uuid;

    /// A Monday, so the whole fixture falls in one week.
    fn monday() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    }

    /// A legajo of the demo organization.
    async fn employee(pool: &sqlx::PgPool, email: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, 'Ana', 'Ríos', $2, 'Analista', '2024-03-01') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    /// The id of the seeded shift `name`.
    async fn shift_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM shifts WHERE tenant_id = $1 AND name = $2")
            .bind(DEMO_ORG_ID)
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// A second company with its own shift and one legajo.
    async fn other_org(pool: &sqlx::PgPool) -> (Uuid, Uuid, Uuid) {
        let (tenant_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let (shift_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO shifts (tenant_id, name, start_time, end_time) \
             VALUES ($1, 'Guardia', '20:00', '08:00') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let (employee_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
             VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.dev', 'Vendedor', '2023-01-02') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await
        .unwrap();
        (tenant_id, employee_id, shift_id)
    }

    /// Inserts a row of the old roster (any tenant, any pairing).
    async fn insert_assignment(
        pool: &sqlx::PgPool,
        tenant_id: Uuid,
        employee_id: Uuid,
        date: NaiveDate,
        shift_id: Uuid,
    ) {
        sqlx::query(
            "INSERT INTO shift_assignments (tenant_id, employee_id, date, shift_id) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(tenant_id)
        .bind(employee_id)
        .bind(date)
        .bind(shift_id)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn legacy_rows_resolve_in_the_grid_and_other_companies_never_do(pool: sqlx::PgPool) {
        let ana = employee(&pool, "ana@nexo.dev").await;
        let manana = shift_id(&pool, "Mañana").await;
        let (other, foreign_employee, foreign_shift) = other_org(&pool).await;

        let tuesday = monday().succ_opt().unwrap();
        // Ana's own row of the old grid…
        insert_assignment(&pool, DEMO_ORG_ID, ana, monday(), manana).await;
        // …another company's own row, a foreign row on Ana's legajo and a
        // row of this company on the foreign legajo: only the first one is
        // a day of this company's grid.
        insert_assignment(&pool, other, foreign_employee, monday(), foreign_shift).await;
        insert_assignment(&pool, other, ana, tuesday, foreign_shift).await;
        insert_assignment(&pool, DEMO_ORG_ID, foreign_employee, tuesday, manana).await;

        let sunday = monday().checked_add_days(chrono::Days::new(6)).unwrap();
        let range = range_for(&pool, DEMO_ORG_ID, View::Admin, monday(), sunday)
            .await
            .unwrap();
        assert_eq!(
            range
                .people
                .iter()
                .map(|person| person.id)
                .collect::<Vec<_>>(),
            vec![ana],
            "only the company's own legajo"
        );
        let day = range.day(ana, monday()).unwrap();
        assert_eq!(day.shifts.len(), 1, "the company's own row only");
        assert_eq!(day.shifts[0].id, manana);
        // A row of the old grid is a published manual entry: the person
        // sees it and no draft counter counts it.
        let rule = &day.rules[0];
        assert_eq!(rule.origin, RuleOrigin::Legacy);
        assert!(!rule.draft);
        assert_eq!(day.source, crate::turnos::schedule::Source::Manual);
        assert_eq!(range.drafts, 0);
        // Another company's row on this legajo is not a day of this grid.
        assert!(
            range.day(ana, tuesday).unwrap().shifts.is_empty(),
            "a row of another company reached the grid"
        );
    }
}

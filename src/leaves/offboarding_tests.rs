//! Deactivating a legajo cancels its leave requests that have not started
//! yet (S6 of `odd/tasks/vacaciones-periodo-lct.md`), with explicit dates
//! only: "today" is passed in.

use chrono::NaiveDate;
use uuid::Uuid;

use super::balance_tests::{
    admin_in, date, joined, numbers, person, person_in, request, request_in, status, summary,
};
use super::policy::CarryOver;
use crate::auth::{AuthUser, Role};
use crate::employees::ssr as legajo;
use crate::tenant::DEMO_ORG_ID;
use crate::vacaciones::absences::ssr::{calendar, Scope};

/// The day the tests deactivate on.
fn today() -> NaiveDate {
    date(2026, 6, 15)
}

/// Deactivates `id` as `actor` on [`today`]: the count or the error text.
async fn deactivate(pool: &sqlx::PgPool, actor: &AuthUser, id: Uuid) -> Result<u64, String> {
    legajo::deactivate(pool, actor, id, today())
        .await
        .map_err(|err| err.to_string())
}

/// Every stored request, as JSON text, to prove rows are byte-unchanged.
async fn requests_snapshot(pool: &sqlx::PgPool, ids: &[Uuid]) -> String {
    sqlx::query_scalar(
        "SELECT COALESCE(json_agg(lr ORDER BY lr.id)::text, '') \
         FROM leave_requests lr WHERE lr.id = ANY($1)",
    )
    .bind(ids)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn employee_status(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM employees WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Who cancelled a request and whether the moment is stored (S8).
async fn audit(pool: &sqlx::PgPool, id: Uuid) -> (Option<Uuid>, bool) {
    sqlx::query_as(
        "SELECT cancelled_by, cancelled_at IS NOT NULL FROM leave_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn deactivation_cancels_only_the_requests_not_started_yet(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@nexo.dev", date(2020, 3, 2)).await;
    let future_pending =
        request(&pool, ana, (date(2026, 7, 6), date(2026, 7, 10)), "pending").await;
    let future_approved =
        request(&pool, ana, (date(2026, 8, 3), date(2026, 8, 7)), "approved").await;
    // Tomorrow is the first day that counts as "not started".
    let tomorrow = request(
        &pool,
        ana,
        (date(2026, 6, 16), date(2026, 6, 16)),
        "pending",
    )
    .await;
    // Started today, started before, finished: history, untouched. (A
    // person's pending and approved requests never share a day, so only
    // one of them can be the one of today.)
    let kept = [
        request(
            &pool,
            ana,
            (date(2026, 6, 15), date(2026, 6, 15)),
            "approved",
        )
        .await,
        request(
            &pool,
            ana,
            (date(2026, 6, 12), date(2026, 6, 14)),
            "pending",
        )
        .await,
        request(
            &pool,
            ana,
            (date(2026, 6, 1), date(2026, 6, 11)),
            "approved",
        )
        .await,
        request(
            &pool,
            ana,
            (date(2025, 11, 3), date(2025, 11, 7)),
            "approved",
        )
        .await,
        request(&pool, ana, (date(2026, 9, 7), date(2026, 9, 9)), "rejected").await,
        request(
            &pool,
            ana,
            (date(2026, 9, 14), date(2026, 9, 16)),
            "cancelled",
        )
        .await,
    ];
    // Someone else of the company and someone of another one.
    let bruno = person(&pool, "bruno@nexo.dev", date(2020, 3, 2)).await;
    let bruno_future = request(
        &pool,
        bruno,
        (date(2026, 7, 6), date(2026, 7, 10)),
        "pending",
    )
    .await;
    let other = super::balance_tests::org_with(&pool, "otra", CarryOver::All).await;
    let carla = person_in(&pool, other, "carla@otra.dev", date(2020, 3, 2)).await;
    let carla_future = request_in(
        &pool,
        other,
        carla,
        (date(2026, 7, 6), date(2026, 7, 10)),
        "approved",
    )
    .await;
    let untouched: Vec<Uuid> = kept
        .iter()
        .copied()
        .chain([bruno_future, carla_future])
        .collect();
    let before = requests_snapshot(&pool, &untouched).await;

    assert_eq!(deactivate(&pool, &admin, ana).await, Ok(3));

    assert_eq!(employee_status(&pool, ana).await, "inactive");
    for id in [future_pending, future_approved, tomorrow] {
        assert_eq!(status(&pool, id).await, "cancelled");
        assert_eq!(audit(&pool, id).await, (Some(admin.id), true), "{id}");
    }
    assert_eq!(requests_snapshot(&pool, &untouched).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_deactivates(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@nexo.dev", date(2020, 3, 2)).await;
    let future = request(
        &pool,
        ana,
        (date(2026, 7, 6), date(2026, 7, 10)),
        "approved",
    )
    .await;
    let before = requests_snapshot(&pool, &[future]).await;
    for role in [Role::Leader, Role::Employee] {
        let caller = AuthUser {
            role,
            ..admin.clone()
        };
        assert_eq!(
            deactivate(&pool, &caller, ana).await,
            Err(
                leptos::prelude::ServerFnError::new("No tenés permisos para esta acción.")
                    .to_string()
            ),
            "{role:?}"
        );
        assert_eq!(employee_status(&pool, ana).await, "active");
        assert_eq!(requests_snapshot(&pool, &[future]).await, before);
    }
    // Another company's admin gets the error of an unknown legajo.
    let other = super::balance_tests::org_with(&pool, "otra", CarryOver::All).await;
    let foreign = admin_in(&pool, other).await;
    let refused = deactivate(&pool, &foreign, ana).await.unwrap_err();
    assert!(refused.contains("El legajo no existe."), "{refused}");
    assert_eq!(employee_status(&pool, ana).await, "active");
    assert_eq!(requests_snapshot(&pool, &[future]).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn freed_days_leave_the_calendar_and_return_to_the_balance(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    joined(&pool, DEMO_ORG_ID, date(2020, 1, 2)).await;
    let area: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Operaciones') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    // Hired Mar 3 2025: 14 days in 2025 and 14 more in 2026.
    let ana = person(&pool, "ana@nexo.dev", date(2025, 3, 3)).await;
    for employee in [ana, admin.employee_id.unwrap()] {
        sqlx::query("UPDATE employees SET department_id = $2 WHERE id = $1")
            .bind(employee)
            .bind(area)
            .execute(&pool)
            .await
            .unwrap();
    }
    // 2025: 3 days taken in June, 5 approved for July. 2026: 4 in October.
    request(&pool, ana, (date(2026, 6, 1), date(2026, 6, 3)), "approved").await;
    request(
        &pool,
        ana,
        (date(2026, 7, 6), date(2026, 7, 10)),
        "approved",
    )
    .await;
    request(
        &pool,
        ana,
        (date(2026, 10, 5), date(2026, 10, 8)),
        "approved",
    )
    .await;
    assert_eq!(
        numbers(&summary(&pool, ana, 2025).await),
        (14, 0, 14, 8, 0, 6)
    );
    assert_eq!(
        numbers(&summary(&pool, ana, 2026).await),
        (14, 6, 20, 4, 0, 16)
    );

    assert_eq!(deactivate(&pool, &admin, ana).await, Ok(2));

    // The July days are back in 2025 and carried into 2026, whose own
    // October days are free again.
    assert_eq!(
        numbers(&summary(&pool, ana, 2025).await),
        (14, 0, 14, 3, 0, 11)
    );
    assert_eq!(
        numbers(&summary(&pool, ana, 2026).await),
        (14, 11, 25, 0, 0, 25)
    );

    // Back as active: nothing comes back, in the área calendar either.
    legajo::set_status(&pool, DEMO_ORG_ID, ana, "active")
        .await
        .unwrap();
    for month in ["2026-06", "2026-07", "2026-10"] {
        let shown = calendar(&pool, &admin, Scope::Area, month, today())
            .await
            .unwrap();
        let dates: Vec<(NaiveDate, NaiveDate)> = shown
            .people
            .iter()
            .filter(|p| p.id == ana)
            .flat_map(|p| p.absences.iter().map(|a| (a.start, a.end)))
            .collect();
        let expected = if month == "2026-06" {
            vec![(date(2026, 6, 1), date(2026, 6, 3))]
        } else {
            Vec::new()
        };
        assert_eq!(dates, expected, "{month}");
    }
    assert_eq!(
        numbers(&summary(&pool, ana, 2026).await),
        (14, 11, 25, 0, 0, 25)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn deactivating_an_inactive_person_again_changes_nothing(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@nexo.dev", date(2020, 3, 2)).await;
    let ids = [
        request(&pool, ana, (date(2026, 7, 6), date(2026, 7, 10)), "pending").await,
        request(&pool, ana, (date(2026, 6, 1), date(2026, 6, 3)), "approved").await,
    ];
    assert_eq!(deactivate(&pool, &admin, ana).await, Ok(1));
    let before = requests_snapshot(&pool, &ids).await;
    assert_eq!(deactivate(&pool, &admin, ana).await, Ok(0));
    assert_eq!(employee_status(&pool, ana).await, "inactive");
    assert_eq!(requests_snapshot(&pool, &ids).await, before);
}

/// What `actor` is told deactivating `id` on [`today`] would cancel.
async fn to_cancel(
    pool: &sqlx::PgPool,
    actor: &AuthUser,
    id: Uuid,
) -> Result<super::offboarding::FutureLeave, String> {
    legajo::future_leave(pool, actor, id, today())
        .await
        .map_err(|err| err.to_string())
}

#[sqlx::test(migrations = "./migrations")]
async fn the_confirmation_counts_what_deactivating_cancels(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@nexo.dev", date(2020, 3, 2)).await;
    for (dates, status) in [
        ((date(2026, 7, 6), date(2026, 7, 10)), "pending"),
        ((date(2026, 6, 16), date(2026, 6, 16)), "pending"),
        ((date(2026, 8, 3), date(2026, 8, 7)), "approved"),
        // Started today or before, or already resolved: not counted.
        ((date(2026, 6, 15), date(2026, 6, 15)), "approved"),
        ((date(2026, 6, 12), date(2026, 6, 14)), "pending"),
        ((date(2025, 11, 3), date(2025, 11, 7)), "approved"),
        ((date(2026, 9, 7), date(2026, 9, 9)), "rejected"),
        ((date(2026, 9, 14), date(2026, 9, 16)), "cancelled"),
    ] {
        request(&pool, ana, dates, status).await;
    }
    // Someone else's future leave is not hers.
    let bruno = person(&pool, "bruno@nexo.dev", date(2020, 3, 2)).await;
    request(
        &pool,
        bruno,
        (date(2026, 7, 6), date(2026, 7, 10)),
        "approved",
    )
    .await;
    let snapshot = |pool: sqlx::PgPool| async move {
        sqlx::query_scalar::<_, String>(
            "SELECT json_agg(lr ORDER BY lr.id)::text FROM leave_requests lr",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = snapshot(pool.clone()).await;

    let counted = to_cancel(&pool, &admin, ana).await.unwrap();
    assert_eq!(
        counted,
        super::offboarding::FutureLeave {
            pending: 2,
            approved: 1
        }
    );
    assert_eq!(snapshot(pool.clone()).await, before, "read-only");
    assert_eq!(employee_status(&pool, ana).await, "active");

    // Exactly what the deactivation then cancels; nothing is left after.
    assert_eq!(
        deactivate(&pool, &admin, ana).await,
        Ok(counted.total() as u64)
    );
    assert_eq!(to_cancel(&pool, &admin, ana).await, Ok(Default::default()));
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_admin_of_the_company_sees_the_count(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@nexo.dev", date(2020, 3, 2)).await;
    request(&pool, ana, (date(2026, 7, 6), date(2026, 7, 10)), "pending").await;
    let denied =
        leptos::prelude::ServerFnError::new("No tenés permisos para esta acción.").to_string();
    for role in [Role::Leader, Role::Employee] {
        let caller = AuthUser {
            role,
            ..admin.clone()
        };
        assert_eq!(to_cancel(&pool, &caller, ana).await, Err(denied.clone()));
    }
    let other = super::balance_tests::org_with(&pool, "otra", CarryOver::All).await;
    let foreign = admin_in(&pool, other).await;
    for (caller, id) in [(&foreign, ana), (&admin, Uuid::new_v4())] {
        let refused = to_cancel(&pool, caller, id).await.unwrap_err();
        assert!(refused.contains("El legajo no existe."), "{refused}");
    }
}

const LAST_ADMIN: &str =
    "No se puede desactivar: es la única cuenta de administración activa de la empresa.";

/// A user of `tenant` with `role`, linked to `employee` when given.
async fn account(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    role: &str,
    employee: Option<Uuid>,
) {
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, 'x', $3, $4)",
    )
    .bind(tenant)
    .bind(email)
    .bind(role)
    .bind(employee)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn only_admins_of_the_company_able_to_sign_in_count(pool: sqlx::PgPool) {
    // A, the only admin of the company able to sign in.
    let a_admin = admin_in(&pool, DEMO_ORG_ID).await;
    let a = a_admin.employee_id.unwrap();
    // B, an admin whose legajo is already inactive (a stale caller).
    let b = person(&pool, "bea@nexo.dev", date(2020, 3, 2)).await;
    let b_admin = super::balance_tests::user_in(&pool, DEMO_ORG_ID, b, "bea@nexo.dev".into()).await;
    legajo::set_status(&pool, DEMO_ORG_ID, b, "inactive")
        .await
        .unwrap();
    // Not counted either: a leader with an active legajo, and another
    // company's admins (with and without legajo).
    let lidia = person(&pool, "lidia@nexo.dev", date(2020, 3, 2)).await;
    account(&pool, DEMO_ORG_ID, "lidia@nexo.dev", "leader", Some(lidia)).await;
    let other = super::balance_tests::org_with(&pool, "otra", CarryOver::All).await;
    admin_in(&pool, other).await;
    account(&pool, other, "rrhh@otra.dev", "admin", None).await;
    let leave = request(&pool, a, (date(2026, 7, 6), date(2026, 7, 10)), "approved").await;
    let before = requests_snapshot(&pool, &[leave]).await;

    let refused = to_cancel(&pool, &b_admin, a).await.unwrap_err();
    assert!(refused.contains(LAST_ADMIN), "{refused}");
    let refused = deactivate(&pool, &b_admin, a).await.unwrap_err();
    assert!(refused.contains(LAST_ADMIN), "{refused}");
    assert_eq!(employee_status(&pool, a).await, "active");
    assert_eq!(
        requests_snapshot(&pool, &[leave]).await,
        before,
        "no leave cancelled"
    );

    // An admin of the company without legajo can sign in: now it can go.
    account(&pool, DEMO_ORG_ID, "rrhh@nexo.dev", "admin", None).await;
    assert_eq!(
        to_cancel(&pool, &b_admin, a).await,
        Ok(super::offboarding::FutureLeave {
            pending: 0,
            approved: 1
        })
    );
    assert_eq!(deactivate(&pool, &b_admin, a).await, Ok(1));
    assert_eq!(employee_status(&pool, a).await, "inactive");
}

#[sqlx::test(migrations = "./migrations")]
async fn deactivating_someone_without_an_admin_account_is_never_refused(pool: sqlx::PgPool) {
    // Even a caller whose own legajo went inactive: the rule is about the
    // admin accounts the deactivated legajo takes away, and this one has none.
    let a_admin = admin_in(&pool, DEMO_ORG_ID).await;
    legajo::set_status(&pool, DEMO_ORG_ID, a_admin.employee_id.unwrap(), "inactive")
        .await
        .unwrap();
    let ana = person(&pool, "ana@nexo.dev", date(2020, 3, 2)).await;
    account(&pool, DEMO_ORG_ID, "ana@nexo.dev", "employee", Some(ana)).await;
    assert_eq!(
        to_cancel(&pool, &a_admin, ana).await,
        Ok(Default::default())
    );
    assert_eq!(deactivate(&pool, &a_admin, ana).await, Ok(0));
    assert_eq!(employee_status(&pool, ana).await, "inactive");
}

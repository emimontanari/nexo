//! Who may load RR.HH.'s exception and with which reason (S9 of
//! `odd/tasks/politicas-empresa.md`).

use uuid::Uuid;

use super::exception::{
    exception_reason, grant_for, ExceptionGrant, EXCEPTION_DENIED, EXCEPTION_REASON_TOO_LONG,
    NO_EXCEPTION_REASON,
};
use crate::auth::Role;

#[test]
fn the_reason_is_trimmed_required_and_at_most_300_characters() {
    assert_eq!(exception_reason("  Viaje \n"), Ok("Viaje".to_owned()));
    for blank in ["", "   ", "\n\t "] {
        assert_eq!(exception_reason(blank), Err(NO_EXCEPTION_REASON));
    }
    let most = "ñ".repeat(300);
    assert_eq!(exception_reason(&format!(" {most} ")), Ok(most));
    assert_eq!(
        exception_reason(&"ñ".repeat(301)),
        Err(EXCEPTION_REASON_TOO_LONG)
    );
}

#[test]
fn only_an_admin_for_someone_else_gets_a_grant() {
    let (user, legajo, target) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let reason = || Some("Viaje".to_owned());
    let granted = Some(ExceptionGrant {
        by: user,
        reason: "Viaje".into(),
    });
    assert_eq!(
        grant_for(user, Role::Admin, Some(legajo), target, reason()),
        granted
    );
    // An admin account without a legajo (RR.HH.) is someone else too.
    assert_eq!(
        grant_for(user, Role::Admin, None, target, reason()),
        granted
    );
    // Never on their own legajo, never a leader or a collaborator, never
    // without a reason.
    assert_eq!(
        grant_for(user, Role::Admin, Some(target), target, reason()),
        None
    );
    for role in [Role::Leader, Role::Employee] {
        assert_eq!(grant_for(user, role, Some(legajo), target, reason()), None);
    }
    assert_eq!(
        grant_for(user, Role::Admin, Some(legajo), target, None),
        None
    );
}

/// Rita (a legajo) and Ada (an admin account) of the demo company, with
/// "empezar un lunes" at "impide pedir".
async fn seed(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    use crate::tenant::DEMO_ORG_ID;

    let rita: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Rita', 'Ríos', 'rita@nexo.test', 'Analista', '2015-01-05') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    let admin: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'ada@nexo.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level) VALUES ($1, 'block') \
                  ON CONFLICT (tenant_id) DO UPDATE SET monday_level = 'block'",
    )
    .bind(DEMO_ORG_ID)
    .execute(pool)
    .await
    .unwrap();
    (rita, admin)
}

/// The first Tuesday at least 40 days from today (no notice warning).
fn tuesday() -> chrono::NaiveDate {
    use chrono::{Datelike, Days, Weekday};

    let mut start = super::clock_tests::demo_today() + Days::new(40);
    while start.weekday() != Weekday::Tue {
        start = start.succ_opt().unwrap();
    }
    start
}

/// RR.HH.'s load for someone else, by the grant's author.
fn rrhh(grant: &ExceptionGrant) -> super::ssr::Author {
    super::ssr::Author::OnBehalf {
        user: grant.by,
        role: Role::Admin,
    }
}

/// One day of vacations on `day`.
fn one_day(day: chrono::NaiveDate) -> super::LeaveRequestInput {
    super::LeaveRequestInput {
        hours: None,
        leave_type_code: "vacaciones".into(),
        start_date: day.to_string(),
        end_date: day.to_string(),
        reason: None,
    }
}

async fn count(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// `(reason, by, at set and recent, by's company is the request's)` of
/// request `id`.
async fn stored_trail(pool: &sqlx::PgPool, id: Uuid) -> (Option<String>, Option<Uuid>, bool, bool) {
    sqlx::query_as(
        "SELECT lr.exception_reason, lr.exception_by, \
                COALESCE(lr.exception_at BETWEEN now() - interval '1 minute' AND now(), false), \
                COALESCE(u.tenant_id = lr.tenant_id, false) \
         FROM leave_requests lr LEFT JOIN users u ON u.id = lr.exception_by \
         WHERE lr.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// An empty reason that reaches the server (the form encoding turns it
/// into none) is refused as a missing reason, writing nothing.
#[sqlx::test(migrations = "./migrations")]
async fn an_empty_granted_reason_is_refused(pool: sqlx::PgPool) {
    use crate::tenant::DEMO_ORG_ID;

    let (rita, admin) = seed(&pool).await;
    let before = count(&pool).await;
    let grant = ExceptionGrant {
        by: admin,
        reason: String::new(),
    };
    let input = one_day(tuesday());
    let result =
        super::ssr::create_with(&pool, DEMO_ORG_ID, rita, &input, rrhh(&grant), Some(&grant)).await;
    let err = result.expect_err("refused");
    assert!(err.to_string().contains(NO_EXCEPTION_REASON), "{err}");
    assert_eq!(count(&pool).await, before);
}

/// A grant on a blocked request inserts it with the trimmed reason, its
/// author (a user of the request's company) and the instant; on a request
/// nothing blocks the grant is ignored and the three columns stay empty.
#[sqlx::test(migrations = "./migrations")]
async fn a_granted_exception_is_stored_with_who_when_and_why(pool: sqlx::PgPool) {
    use crate::tenant::DEMO_ORG_ID;

    let (rita, admin) = seed(&pool).await;
    let grant = ExceptionGrant {
        by: admin,
        reason: "  Viaje acordado \n".into(),
    };
    let tue = tuesday();
    let id = super::ssr::create_with(
        &pool,
        DEMO_ORG_ID,
        rita,
        &one_day(tue),
        rrhh(&grant),
        Some(&grant),
    )
    .await
    .expect("created");
    assert_eq!(
        stored_trail(&pool, id).await,
        (Some("Viaje acordado".to_owned()), Some(admin), true, true)
    );

    // A Monday start: nothing blocks, the grant leaves no trail.
    let monday = tue.pred_opt().unwrap();
    let id = super::ssr::create_with(
        &pool,
        DEMO_ORG_ID,
        rita,
        &one_day(monday),
        rrhh(&grant),
        Some(&grant),
    )
    .await
    .expect("created");
    assert_eq!(stored_trail(&pool, id).await, (None, None, false, false));
    let at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT exception_at FROM leave_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(at, None);
}

/// The author of an exception always belongs to the request's company: a
/// grant carrying another company's user (or no user) is refused, writing
/// nothing.
#[sqlx::test(migrations = "./migrations")]
async fn an_author_of_another_company_is_refused(pool: sqlx::PgPool) {
    use crate::tenant::DEMO_ORG_ID;

    let (rita, _) = seed(&pool).await;
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let stranger: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'boss@otra.test', 'x', 'admin') RETURNING id",
    )
    .bind(other)
    .fetch_one(&pool)
    .await
    .unwrap();
    let before = count(&pool).await;
    for by in [stranger, Uuid::new_v4()] {
        let grant = ExceptionGrant {
            by,
            reason: "Ajena".into(),
        };
        let input = one_day(tuesday());
        let result =
            super::ssr::create_with(&pool, DEMO_ORG_ID, rita, &input, rrhh(&grant), Some(&grant))
                .await;
        let err = result.expect_err("refused");
        assert!(err.to_string().contains(EXCEPTION_DENIED), "{err}");
        assert_eq!(count(&pool).await, before, "nothing written");
    }
}

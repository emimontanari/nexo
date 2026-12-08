//! Who may load RR.HH.'s exception and with which reason (S9 of
//! `odd/tasks/politicas-empresa.md`).

use uuid::Uuid;

use super::exception::{
    exception_reason, grant_for, ExceptionGrant, EXCEPTION_REASON_TOO_LONG, NO_EXCEPTION_REASON,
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

/// An empty reason that reaches the server (the form encoding turns it
/// into none) is refused as a missing reason, writing nothing.
#[sqlx::test(migrations = "./migrations")]
async fn an_empty_granted_reason_is_refused(pool: sqlx::PgPool) {
    use crate::tenant::DEMO_ORG_ID;
    use chrono::{Datelike, Days, Weekday};

    let rita: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Rita', 'Ríos', 'rita@nexo.test', 'Analista', '2015-01-05') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let admin: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'ada@nexo.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO leave_request_rules (tenant_id, monday_level) VALUES ($1, 'block') \
                  ON CONFLICT (tenant_id) DO UPDATE SET monday_level = 'block'",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let mut start = super::clock_tests::demo_today() + Days::new(40);
    while start.weekday() != Weekday::Tue {
        start = start.succ_opt().unwrap();
    }
    let input = super::LeaveRequestInput {
        leave_type_code: "vacaciones".into(),
        start_date: start.to_string(),
        end_date: start.to_string(),
        reason: None,
    };
    let count = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM leave_requests")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = count().await;
    let grant = ExceptionGrant {
        by: admin,
        reason: String::new(),
    };
    let result = super::ssr::create_with(&pool, DEMO_ORG_ID, rita, &input, Some(&grant)).await;
    let err = result.expect_err("refused");
    assert!(err.to_string().contains(NO_EXCEPTION_REASON), "{err}");
    assert_eq!(count().await, before);
}

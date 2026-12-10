//! S1 of `odd/tasks/vacaciones-cierre.md`: a person never has two pending
//! or approved requests sharing a day, of any type. The server refuses it
//! when creating (own and on behalf), concurrent creations cannot both
//! pass and the database refuses it too.

use chrono::{Datelike, Days, NaiveDate};
use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::gestion_tests::{auth, team};
use super::team::ssr as team_ssr;
use super::tests::{insert_request, org_b, type_id};
use crate::leaves::ssr as leaves;
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;

/// A future day: `n` days after today plus two months.
fn fday(n: u64) -> NaiveDate {
    crate::leaves::clock_tests::demo_today() + Days::new(60 + n)
}

fn input(code: &str, (start, end): (NaiveDate, NaiveDate)) -> LeaveRequestInput {
    LeaveRequestInput {
        hours: None,
        leave_type_code: code.into(),
        start_date: start.to_string(),
        end_date: end.to_string(),
        reason: None,
    }
}

fn outcome<T>(result: Result<T, ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

fn dm(day: NaiveDate) -> String {
    format!("{}/{}", day.day(), day.month())
}

/// The refusal of the person's own request, naming `(start, end)`.
fn own(start: NaiveDate, end: NaiveDate) -> String {
    format!(
        "Ya tenés una solicitud para esos días (del {} al {}).",
        dm(start),
        dm(end)
    )
}

/// The refusal of a request on their behalf.
fn theirs(start: NaiveDate, end: NaiveDate) -> String {
    format!(
        "Ya tiene una solicitud para esos días (del {} al {}).",
        dm(start),
        dm(end)
    )
}

async fn count(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_sharing_a_day_with_a_pending_or_approved_one_is_refused(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let row = |range, status: &'static str, kind| {
        let pool = pool.clone();
        async move { insert_request(&pool, DEMO_ORG_ID, t.rita, kind, range, status, None).await }
    };
    let pending = (fday(10), fday(14));
    let approved = (fday(30), fday(31));
    row(pending, "pending", vacation).await;
    row(approved, "approved", permiso).await;
    row((fday(40), fday(41)), "rejected", vacation).await;
    row((fday(50), fday(51)), "cancelled", vacation).await;
    let (b_tenant, b_vacation, _) = org_b(&pool).await;
    insert_request(
        &pool,
        b_tenant,
        t.rita,
        b_vacation,
        (fday(60), fday(61)),
        "approved",
        None,
    )
    .await;
    let before = count(&pool).await;

    // Own requests, any type: every shared day refuses it, naming the
    // request already there.
    let refused = [
        ("touches the start", (fday(6), fday(10)), pending),
        ("touches the end", (fday(14), fday(18)), pending),
        ("contained", (fday(11), fday(12)), pending),
        ("containing", (fday(8), fday(16)), pending),
        ("the same days", pending, pending),
        ("an approved one", (fday(31), fday(33)), approved),
    ];
    for (label, range, existing) in refused {
        for code in ["vacaciones", "enfermedad"] {
            let got =
                outcome(leaves::create(&pool, DEMO_ORG_ID, t.rita, &input(code, range)).await);
            assert_eq!(got, own(existing.0, existing.1), "{label} ({code})");
        }
    }
    assert_eq!(count(&pool).await, before, "no refused request is stored");

    // On behalf (leader and admin): the same refusal, about them.
    for email in ["lidia@nexo.test", "admin@nexo.test"] {
        let user = auth(&pool, email).await;
        let got = team_ssr::create_for(
            &pool,
            &user,
            &t.rita.to_string(),
            &input("vacaciones", (fday(12), fday(13))),
        )
        .await;
        assert_eq!(outcome(got), theirs(pending.0, pending.1), "{email}");
    }
    assert_eq!(count(&pool).await, before);

    // Free: the days right before and after, over rejected and cancelled
    // ones, over another company's row, and another person on the same days.
    let accepted = [
        (t.rita, (fday(9), fday(9))),
        (t.rita, (fday(15), fday(15))),
        (t.rita, (fday(40), fday(41))),
        (t.rita, (fday(50), fday(51))),
        (t.rita, (fday(60), fday(61))),
        (t.raul, pending),
    ];
    for (person, range) in accepted {
        let got = leaves::create(&pool, DEMO_ORG_ID, person, &input("vacaciones", range)).await;
        assert_eq!(outcome(got), "ok", "{range:?}");
    }
    assert_eq!(count(&pool).await, before + 6);
}

#[sqlx::test(migrations = "./migrations")]
async fn concurrent_overlapping_requests_store_only_one(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let first = input("vacaciones", (fday(10), fday(14)));
    let second = input("enfermedad", (fday(14), fday(16)));
    // Both read before either writes: the first waits on Rita's legajo row
    // (its insert checks the foreign key), the second behind it.
    let (a, b) = crate::leaves::tests::race_behind_row_locks(
        &pool,
        "employees",
        &[t.rita],
        leaves::create(&pool, DEMO_ORG_ID, t.rita, &first),
        team_ssr::create_for(&pool, &lidia, &t.rita.to_string(), &second),
    )
    .await;
    // Whichever takes the lock first lands; the other names it.
    let (a, b) = (outcome(a), outcome(b));
    let expected = if a == "ok" {
        ("ok".to_owned(), theirs(fday(10), fday(14)))
    } else {
        (own(fday(14), fday(16)), "ok".to_owned())
    };
    assert_eq!((a, b), expected, "exactly one lands");
    assert_eq!(count(&pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_database_refuses_an_overlap_written_directly(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (fday(10), fday(14)),
        "approved",
        None,
    )
    .await;
    let direct = sqlx::query(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(t.rita)
    .bind(vacation)
    .bind(fday(14))
    .bind(fday(20))
    .execute(&pool)
    .await
    .expect_err("the constraint refuses it");
    assert_eq!(
        direct
            .as_database_error()
            .and_then(|e| e.constraint())
            .unwrap_or_default(),
        "leave_requests_no_overlap"
    );
    // Its violation reads as the server's refusal, never a raw error.
    let mapped = crate::leaves::create::ssr::overlap_violation(&direct);
    assert!(mapped, "{direct}");
    let other: Uuid = Uuid::new_v4();
    let unrelated = sqlx::query("INSERT INTO leave_requests (id, tenant_id) VALUES ($1, $2)")
        .bind(other)
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .expect_err("not null");
    assert!(!crate::leaves::create::ssr::overlap_violation(&unrelated));
    assert_eq!(count(&pool).await, 1);
}

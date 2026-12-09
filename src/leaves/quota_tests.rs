//! The área quota (S6 of `odd/tasks/politicas-empresa.md`): the count of
//! each day (distinct other people plus the requester), the boundary at
//! the cap, the first day and "(y N días más)", and against the database
//! which requests count (pending and approved of any type of active people
//! of the same área and tenant) and when nothing is said.

use chrono::NaiveDate;
use uuid::Uuid;

use super::quota::quota_warning;
use super::quota::ssr::area_quota_warning;
use super::warnings::LeaveWarning;
use crate::tenant::DEMO_ORG_ID;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn over(absent: i64, max: i64, day: NaiveDate, more: i64) -> Option<LeaveWarning> {
    Some(LeaveWarning::AreaQuota {
        area: "Operaciones".into(),
        absent,
        max,
        day,
        more,
    })
}

#[test]
fn the_cap_itself_is_fine_and_one_more_warns() {
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let day = date(2027, 1, 12);
    let others = [(a, day, day), (b, day, day)];
    // Two others and the requester: 3 people.
    assert_eq!(quota_warning("Operaciones", 3, day, day, &others), None);
    assert_eq!(
        quota_warning("Operaciones", 2, day, day, &others),
        over(3, 2, day, 0)
    );
    assert_eq!(
        over(3, 2, day, 0).unwrap().text(),
        "El área Operaciones tendría 3 personas ausentes el 12/1; el máximo es 2."
    );
}

#[test]
fn a_person_counts_once_a_day_whatever_their_requests() {
    let a = Uuid::new_v4();
    let day = date(2027, 1, 12);
    // Two overlapping requests of the same person: one person away.
    let others = [(a, day, day), (a, date(2027, 1, 10), date(2027, 1, 15))];
    assert_eq!(quota_warning("Operaciones", 2, day, day, &others), None);
    assert_eq!(
        quota_warning("Operaciones", 1, day, day, &others),
        over(2, 1, day, 0)
    );
}

#[test]
fn the_first_day_over_is_named_with_how_many_more() {
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    // a: 12–14; b: 13–16. Request 10–20, cap 2: over on 13 and 14.
    let others = [
        (a, date(2027, 1, 12), date(2027, 1, 14)),
        (b, date(2027, 1, 13), date(2027, 1, 16)),
    ];
    let (start, end) = (date(2027, 1, 10), date(2027, 1, 20));
    let found = quota_warning("Operaciones", 2, start, end, &others);
    assert_eq!(found, over(3, 2, date(2027, 1, 13), 1));
    assert_eq!(
        found.unwrap().text(),
        "El área Operaciones tendría 3 personas ausentes el 13/1 (y 1 día más); el máximo es 2."
    );
    // Cap 1: over from 12 to 16, five days.
    let found = quota_warning("Operaciones", 1, start, end, &others);
    assert_eq!(found, over(2, 1, date(2027, 1, 12), 4));
    assert_eq!(
        found.unwrap().text(),
        "El área Operaciones tendría 2 personas ausentes el 12/1 (y 4 días más); el máximo es 1."
    );
    // Days outside the request do not count.
    assert_eq!(
        quota_warning("Operaciones", 1, start, date(2027, 1, 11), &others),
        None
    );
}

// ---------------------------------------------------------------------------
// Against the database
// ---------------------------------------------------------------------------

/// A legajo of `tenant` in `department` (none: no área); returns its id.
async fn person(pool: &sqlx::PgPool, tenant: Uuid, name: &str, department: Option<Uuid>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
                                department_id) \
         VALUES ($1, $2, 'Prueba', $3, 'Analista', '2020-01-01', $4) RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .bind(format!(
        "{}-{}@quota.test",
        name.to_lowercase(),
        Uuid::new_v4()
    ))
    .bind(department)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn department(pool: &sqlx::PgPool, tenant: Uuid, name: &str, max: Option<i32>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name, max_absent) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(tenant)
    .bind(name)
    .bind(max)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A request of `employee` on `day` with `status`, of the type `code`.
async fn absent(pool: &sqlx::PgPool, tenant: Uuid, employee: Uuid, code: &str, status: &str) {
    sqlx::query(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
         SELECT $1, $2, id, '2030-03-12', '2030-03-12', $4 FROM leave_types \
         WHERE tenant_id = $1 AND code = $3",
    )
    .bind(tenant)
    .bind(employee)
    .bind(code)
    .bind(status)
    .execute(pool)
    .await
    .unwrap();
}

fn day() -> NaiveDate {
    date(2030, 3, 12)
}

#[sqlx::test(migrations = "./migrations")]
async fn pending_and_approved_requests_of_any_type_count(pool: sqlx::PgPool) {
    let ops = department(&pool, DEMO_ORG_ID, "Operaciones", Some(2)).await;
    let me = person(&pool, DEMO_ORG_ID, "Yo", Some(ops)).await;
    let check = || area_quota_warning(&pool, DEMO_ORG_ID, me, day(), day());
    assert_eq!(check().await.unwrap(), None, "nobody else away");

    let ana = person(&pool, DEMO_ORG_ID, "Ana", Some(ops)).await;
    absent(&pool, DEMO_ORG_ID, ana, "enfermedad", "approved").await;
    assert_eq!(check().await.unwrap(), None, "2 of 2");
    let bea = person(&pool, DEMO_ORG_ID, "Bea", Some(ops)).await;
    absent(&pool, DEMO_ORG_ID, bea, "enfermedad", "pending").await;
    let three = LeaveWarning::AreaQuota {
        area: "Operaciones".into(),
        absent: 3,
        max: 2,
        day: day(),
        more: 0,
    };
    assert_eq!(check().await.unwrap(), Some(three.clone()), "3 of 2");

    // The requester's own other request never adds a second count.
    absent(&pool, DEMO_ORG_ID, me, "vacaciones", "approved").await;
    assert_eq!(check().await.unwrap(), Some(three.clone()));

    // None of these count.
    let ceci = person(&pool, DEMO_ORG_ID, "Ceci", Some(ops)).await;
    absent(&pool, DEMO_ORG_ID, ceci, "vacaciones", "cancelled").await;
    absent(&pool, DEMO_ORG_ID, ceci, "vacaciones", "rejected").await;
    let gone = person(&pool, DEMO_ORG_ID, "Dani", Some(ops)).await;
    absent(&pool, DEMO_ORG_ID, gone, "vacaciones", "approved").await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let sales = department(&pool, DEMO_ORG_ID, "Ventas", Some(1)).await;
    let eva = person(&pool, DEMO_ORG_ID, "Eva", Some(sales)).await;
    absent(&pool, DEMO_ORG_ID, eva, "vacaciones", "approved").await;
    let nobody = person(&pool, DEMO_ORG_ID, "Fede", None).await;
    absent(&pool, DEMO_ORG_ID, nobody, "vacaciones", "approved").await;
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let other_ops = department(&pool, other, "Operaciones", Some(1)).await;
    let gil = person(&pool, other, "Gil", Some(other_ops)).await;
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
         VALUES ($1, 'vacaciones', 'Vacaciones B', true)
         ON CONFLICT DO NOTHING",
    )
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    absent(&pool, other, gil, "vacaciones", "approved").await;
    assert_eq!(check().await.unwrap(), Some(three), "still 3");
}

#[sqlx::test(migrations = "./migrations")]
async fn no_area_or_no_cap_says_nothing(pool: sqlx::PgPool) {
    let open = department(&pool, DEMO_ORG_ID, "Abierta", None).await;
    let (a, b) = (
        person(&pool, DEMO_ORG_ID, "Ana", Some(open)).await,
        person(&pool, DEMO_ORG_ID, "Bea", Some(open)).await,
    );
    absent(&pool, DEMO_ORG_ID, b, "vacaciones", "approved").await;
    assert_eq!(
        area_quota_warning(&pool, DEMO_ORG_ID, a, day(), day())
            .await
            .unwrap(),
        None,
        "no cap"
    );
    let loose = person(&pool, DEMO_ORG_ID, "Ciro", None).await;
    let other = person(&pool, DEMO_ORG_ID, "Dora", None).await;
    absent(&pool, DEMO_ORG_ID, other, "vacaciones", "approved").await;
    assert_eq!(
        area_quota_warning(&pool, DEMO_ORG_ID, loose, day(), day())
            .await
            .unwrap(),
        None,
        "no área"
    );
    // Another tenant's legajo id: nothing (never its área).
    assert_eq!(
        area_quota_warning(&pool, Uuid::new_v4(), a, day(), day())
            .await
            .unwrap(),
        None
    );
}

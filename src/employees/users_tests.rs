//! The user list of the admin console on the database (S1 and S2 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T2 and T3): the three states and
//! the date of each, who reads it, every filter alone and combined, the
//! search, the order, the pages and the total, the bounds, the options of
//! the filters, the URL and the exact bytes of the CSV. Every instant is
//! fixed; the HTTP boundary is proven in `crate::router` (`users_list`).

use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::users::{
    csv, filename, ssr, Facet, FilterOptions, Invitation, UserRow, UserState, UsersCursor,
    UsersInput, UsersPage, UsersQuery, CSV_TOO_MANY, DENIED, EXPORT_PATH, NO_AREA, SEARCH_TOO_LONG,
    TOO_MANY_AREAS, TOO_MANY_LOCATIONS, TOO_MANY_POSITIONS, TOO_MANY_STATES, UNKNOWN_AREA,
    UNKNOWN_STATE,
};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

/// An instant written as RFC 3339.
pub(crate) fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

pub(crate) fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

/// The instant every test reads the list at: 14/12/2026, midday in the
/// company's zone (Buenos Aires, UTC-3).
pub(crate) const NOW: &str = "2026-12-14T15:00:00Z";

fn reader(tenant_id: Uuid, role: Role) -> AuthUser {
    AuthUser {
        id: Uuid::new_v4(),
        tenant_id,
        email: "rrhh@nexo.test".into(),
        role,
        employee_id: None,
        employee_full_name: None,
    }
}

fn admin() -> AuthUser {
    reader(DEMO_ORG_ID, Role::Admin)
}

pub(crate) async fn area(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A legajo of `tenant`, created at `created` (also the date of its
/// status), active.
pub(crate) struct Person<'a> {
    pub first: &'a str,
    pub last: &'a str,
    pub email: &'a str,
    pub position: &'a str,
    pub area: Option<Uuid>,
    pub hire: &'a str,
    pub created: &'a str,
}

/// Its position is one of the company's catalogue (S5), added when new.
pub(crate) async fn person(pool: &sqlx::PgPool, tenant: Uuid, p: Person<'_>) -> Uuid {
    sqlx::query(
        "INSERT INTO positions (tenant_id, name) VALUES ($1, $2) \
         ON CONFLICT (tenant_id, lower(name)) DO NOTHING",
    )
    .bind(tenant)
    .bind(p.position)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, position_id, \
             department_id, hire_date, created_at, status_changed_at) \
         SELECT $1, $2, $3, $4, p.name, p.id, $6, $7::date, $8::timestamptz, $8::timestamptz \
         FROM positions p WHERE p.tenant_id = $1 AND lower(p.name) = lower($5) \
         RETURNING id",
    )
    .bind(tenant)
    .bind(p.first)
    .bind(p.last)
    .bind(p.email)
    .bind(p.position)
    .bind(p.area)
    .bind(p.hire)
    .bind(p.created)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A legajo with only what the test cares about.
pub(crate) async fn named(pool: &sqlx::PgPool, tenant: Uuid, first: &str, created: &str) -> Uuid {
    let email = format!("{}@usuarios.test", first.to_lowercase());
    person(
        pool,
        tenant,
        Person {
            first,
            last: "Prueba",
            email: &email,
            position: "Analista",
            area: None,
            hire: "2024-03-01",
            created,
        },
    )
    .await
}

/// Sets the legajo's status and the instant it changed.
pub(crate) async fn status(pool: &sqlx::PgPool, id: Uuid, status: &str, since: &str) {
    sqlx::query(
        "UPDATE employees SET status = $2, status_changed_at = $3::timestamptz WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(since)
    .execute(pool)
    .await
    .unwrap();
}

/// An account of `tenant` linked to `employee`, first signed in at
/// `signed_in` (never when `None`).
pub(crate) async fn account(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    employee: Uuid,
    signed_in: Option<&str>,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id, first_sign_in_at) \
         VALUES ($1, $2, 'x', 'employee', $3, $4::timestamptz) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(employee)
    .bind(signed_in)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn page(pool: &sqlx::PgPool, input: &UsersInput, after: Option<UsersCursor>) -> UsersPage {
    ssr::page_at(pool, &admin(), input, after, at(NOW))
        .await
        .unwrap()
}

/// Where "Cargar más" goes on after `page`: its last row.
fn next(page: &UsersPage) -> Option<UsersCursor> {
    page.rows.last().map(UserRow::cursor)
}

fn names(page: &UsersPage) -> Vec<String> {
    page.rows.iter().map(|row| row.first_name.clone()).collect()
}

fn refusal<T: std::fmt::Debug>(result: Result<T, ServerFnError>) -> String {
    match result.unwrap_err() {
        ServerFnError::ServerError(message) => message,
        other => other.to_string(),
    }
}

fn states(values: &[&str]) -> UsersInput {
    UsersInput {
        states: values.iter().map(|v| (*v).to_owned()).collect(),
        ..UsersInput::default()
    }
}

/// Six legajos covering the three states and the dates of each:
///
/// | name   | created (UTC)    | status                  | account            |
/// |--------|------------------|-------------------------|--------------------|
/// | Alba   | 12/12 15:00      | active                  | never signed in    |
/// | Bruno  | 10/12 15:00      | active                  | signed in 11/12    |
/// | Carla  | 03/12 02:00      | active                  | never signed in    |
/// | Dario  | 18/11 15:00      | active                  | none               |
/// | Elena  | 02/09 15:00      | inactive since 30/11    | signed in 02/09    |
/// | Fabio  | 14/07 15:00      | reactivated 01/12       | signed in 15/07    |
async fn six(pool: &sqlx::PgPool) -> [Uuid; 6] {
    let alba = named(pool, DEMO_ORG_ID, "Alba", "2026-12-12T15:00:00Z").await;
    account(pool, DEMO_ORG_ID, "alba.cuenta@usuarios.test", alba, None).await;
    let bruno = named(pool, DEMO_ORG_ID, "Bruno", "2026-12-10T15:00:00Z").await;
    account(
        pool,
        DEMO_ORG_ID,
        "bruno.cuenta@usuarios.test",
        bruno,
        Some("2026-12-11T13:00:00Z"),
    )
    .await;
    // 02:00 UTC is still the 2nd in Buenos Aires.
    let carla = named(pool, DEMO_ORG_ID, "Carla", "2026-12-03T02:00:00Z").await;
    account(pool, DEMO_ORG_ID, "carla.cuenta@usuarios.test", carla, None).await;
    let dario = named(pool, DEMO_ORG_ID, "Dario", "2026-11-18T15:00:00Z").await;
    let elena = named(pool, DEMO_ORG_ID, "Elena", "2026-09-02T15:00:00Z").await;
    account(
        pool,
        DEMO_ORG_ID,
        "elena.cuenta@usuarios.test",
        elena,
        Some("2026-09-02T16:00:00Z"),
    )
    .await;
    status(pool, elena, "inactive", "2026-11-30T15:00:00Z").await;
    let fabio = named(pool, DEMO_ORG_ID, "Fabio", "2026-07-14T15:00:00Z").await;
    account(
        pool,
        DEMO_ORG_ID,
        "fabio.cuenta@usuarios.test",
        fabio,
        Some("2026-07-15T13:00:00Z"),
    )
    .await;
    status(pool, fabio, "active", "2026-12-01T15:00:00Z").await;
    [alba, bruno, carla, dario, elena, fabio]
}

// ---------------------------------------------------------------------------
// The three states and their dates
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn each_state_comes_with_the_day_it_started(pool: sqlx::PgPool) {
    six(&pool).await;
    let page = page(&pool, &UsersInput::default(), None).await;
    let seen: Vec<(String, UserState, NaiveDate, NaiveDate)> = page
        .rows
        .iter()
        .map(|row| {
            (
                row.first_name.clone(),
                row.state,
                row.created_on,
                row.state_since,
            )
        })
        .collect();
    let expected = [
        ("Alba", UserState::NotSignedIn, "2026-12-12", "2026-12-12"),
        ("Bruno", UserState::Active, "2026-12-10", "2026-12-11"),
        ("Carla", UserState::NotSignedIn, "2026-12-02", "2026-12-02"),
        ("Dario", UserState::Active, "2026-11-18", "2026-11-18"),
        ("Elena", UserState::Inactive, "2026-09-02", "2026-11-30"),
        ("Fabio", UserState::Active, "2026-07-14", "2026-12-01"),
    ]
    .map(|(name, state, created, since)| (name.to_owned(), state, day(created), day(since)));
    assert_eq!(seen, expected);
    assert_eq!(page.total, 6);
    assert_eq!(page.today, day("2026-12-14"));
    let bruno = &page.rows[1];
    assert_eq!(
        (bruno.email.as_str(), bruno.hire_date, bruno.area.as_deref()),
        ("bruno@usuarios.test", day("2024-03-01"), None)
    );
}

/// The instant the status of `id` last changed, and the database's clock.
async fn changed_at(pool: &sqlx::PgPool, id: Uuid) -> DateTime<Utc> {
    sqlx::query_scalar("SELECT status_changed_at FROM employees WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn clock(pool: &sqlx::PgPool) -> DateTime<Utc> {
    sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The company's day of `instant`.
async fn company_day(pool: &sqlx::PgPool, instant: DateTime<Utc>) -> NaiveDate {
    crate::leaves::clock::today_at(pool, DEMO_ORG_ID, instant)
        .await
        .unwrap()
}

async fn row_of(pool: &sqlx::PgPool, id: Uuid) -> UserRow {
    let page = ssr::page_at(pool, &admin(), &UsersInput::default(), None, Utc::now())
        .await
        .unwrap();
    page.rows.into_iter().find(|row| row.id == id).unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn deactivating_and_reactivating_date_the_new_state(pool: sqlx::PgPool) {
    let alba = named(&pool, DEMO_ORG_ID, "Alba", "2026-01-05T15:00:00Z").await;
    account(
        &pool,
        DEMO_ORG_ID,
        "alba.cuenta@usuarios.test",
        alba,
        Some("2026-01-06T15:00:00Z"),
    )
    .await;
    let actor: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'rrhh@nexo.test', 'x', 'admin') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    let actor = AuthUser {
        id: actor,
        ..admin()
    };
    let today = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    assert_eq!(row_of(&pool, alba).await.state, UserState::Active);

    // The existing deactivation writes the date of the change…
    let before = clock(&pool).await;
    super::ssr::deactivate(&pool, &actor, alba, today)
        .await
        .unwrap();
    let after = clock(&pool).await;
    let deactivated = changed_at(&pool, alba).await;
    assert!(
        before <= deactivated && deactivated <= after,
        "{deactivated}"
    );
    let row = row_of(&pool, alba).await;
    assert_eq!(
        (row.state, row.state_since),
        (UserState::Inactive, company_day(&pool, deactivated).await)
    );
    // …and deactivating it again changes nothing, the date included.
    super::ssr::deactivate(&pool, &actor, alba, today)
        .await
        .unwrap();
    assert_eq!(changed_at(&pool, alba).await, deactivated);

    // The reactivation too: active again since then (its account had
    // already signed in).
    let before = clock(&pool).await;
    super::ssr::reactivate(&pool, &actor, alba).await.unwrap();
    let after = clock(&pool).await;
    let reactivated = changed_at(&pool, alba).await;
    assert!(
        before <= reactivated && reactivated <= after,
        "{reactivated}"
    );
    let row = row_of(&pool, alba).await;
    assert_eq!(
        (row.state, row.state_since),
        (UserState::Active, company_day(&pool, reactivated).await)
    );
    super::ssr::reactivate(&pool, &actor, alba).await.unwrap();
    assert_eq!(changed_at(&pool, alba).await, reactivated);

    // The soft status write dates a change, and only a change. The date
    // starts from a value the test sets, long past, so the check never
    // compares two readings of a clock that can step back.
    let long_ago: DateTime<Utc> = "2000-01-01T00:00:00Z".parse().unwrap();
    sqlx::query("UPDATE employees SET status_changed_at = $2 WHERE id = $1")
        .bind(alba)
        .bind(long_ago)
        .execute(&pool)
        .await
        .unwrap();
    super::ssr::set_status(&pool, DEMO_ORG_ID, alba, "active")
        .await
        .unwrap();
    assert_eq!(changed_at(&pool, alba).await, long_ago);
    super::ssr::set_status(&pool, DEMO_ORG_ID, alba, "inactive")
        .await
        .unwrap();
    assert!(changed_at(&pool, alba).await > long_ago);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_legajo_is_dated_when_it_is_created(pool: sqlx::PgPool) {
    let before = clock(&pool).await;
    let id = super::ssr::save(
        &pool,
        DEMO_ORG_ID,
        None,
        &super::EmployeeInput {
            first_name: "Nadia".into(),
            last_name: "Prueba".into(),
            email: "nadia@usuarios.test".into(),
            position: "Analista".into(),
            hire_date: "2026-12-01".into(),
            ..super::EmployeeInput::default()
        },
    )
    .await
    .unwrap();
    let after = clock(&pool).await;
    let (created, changed): (DateTime<Utc>, DateTime<Utc>) =
        sqlx::query_as("SELECT created_at, status_changed_at FROM employees WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(created, changed);
    assert!(before <= created && created <= after);
    // Without an account it is active.
    assert_eq!(row_of(&pool, id).await.state, UserState::Active);
}

// ---------------------------------------------------------------------------
// Who reads it
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn only_rrhh_reads_the_list_and_only_its_company(pool: sqlx::PgPool) {
    six(&pool).await;
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let other_area = area(&pool, other, "Depósito").await;
    let stranger = person(
        &pool,
        other,
        Person {
            first: "Zoe",
            last: "Ajena",
            email: "zoe@otra.test",
            position: "Analista",
            area: Some(other_area),
            hire: "2024-01-01",
            created: "2026-12-13T15:00:00Z",
        },
    )
    .await;

    for role in [Role::Leader, Role::Employee] {
        let user = reader(DEMO_ORG_ID, role);
        let input = UsersInput::default();
        assert_eq!(
            refusal(ssr::page_at(&pool, &user, &input, None, at(NOW)).await),
            DENIED
        );
        assert_eq!(refusal(ssr::filters(&pool, &user).await), DENIED);
        assert_eq!(
            refusal(ssr::export_at(&pool, &user, &input, at(NOW)).await),
            DENIED
        );
    }

    // RR.HH. of the demo company: its six, never the other company's.
    let all = page(&pool, &UsersInput::default(), None).await;
    assert_eq!(all.total, 6);
    assert!(all.rows.iter().all(|row| row.id != stranger));
    let csv = ssr::export_at(&pool, &admin(), &UsersInput::default(), at(NOW))
        .await
        .unwrap();
    assert!(!csv.body.contains("zoe@otra.test"), "{}", csv.body);
    // Another company's área filters nothing in (and says nothing).
    let foreign = page(
        &pool,
        &UsersInput {
            areas: vec![other_area.to_string()],
            ..UsersInput::default()
        },
        None,
    )
    .await;
    assert_eq!((foreign.total, foreign.rows.len()), (0, 0));
    let filters = ssr::filters(&pool, &admin()).await.unwrap();
    assert!(filters
        .areas
        .iter()
        .all(|f| f.value != other_area.to_string()));

    // RR.HH. of the other company sees only its own.
    let theirs = ssr::page_at(
        &pool,
        &reader(other, Role::Admin),
        &UsersInput::default(),
        None,
        at(NOW),
    )
    .await
    .unwrap();
    assert_eq!(names(&theirs), ["Zoe"]);
}

// ---------------------------------------------------------------------------
// Filters, search, order and pages
// ---------------------------------------------------------------------------

/// Four legajos in two áreas and one without, with three puestos.
async fn staffed(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    let deposito = area(pool, DEMO_ORG_ID, "Depósito").await;
    let atencion = area(pool, DEMO_ORG_ID, "Atención").await;
    let rows = [
        (
            "Ana",
            "Sosa",
            "ana.sosa@usuarios.test",
            "Repositor",
            Some(deposito),
            "2026-12-04T15:00:00Z",
        ),
        (
            "Beto",
            "Luna",
            "beto@usuarios.test",
            "Cajero, turno tarde",
            Some(atencion),
            "2026-12-03T15:00:00Z",
        ),
        (
            "Ciro",
            "Paz",
            "ciro@usuarios.test",
            "Repositor",
            None,
            "2026-12-02T15:00:00Z",
        ),
        (
            "Dora",
            "100% Sosa",
            "dora_s@usuarios.test",
            "Analista",
            Some(deposito),
            "2026-12-01T15:00:00Z",
        ),
    ];
    let mut ids = Vec::new();
    for (first, last, email, position, area, created) in rows {
        ids.push(
            person(
                pool,
                DEMO_ORG_ID,
                Person {
                    first,
                    last,
                    email,
                    position,
                    area,
                    hire: "2024-03-01",
                    created,
                },
            )
            .await,
        );
    }
    // Beto never signed in; Ciro is deactivated.
    account(pool, DEMO_ORG_ID, "beto.cuenta@usuarios.test", ids[1], None).await;
    status(pool, ids[2], "inactive", "2026-12-05T15:00:00Z").await;
    (deposito, atencion)
}

#[sqlx::test(migrations = "./migrations")]
async fn every_filter_alone_and_combined(pool: sqlx::PgPool) {
    let (deposito, atencion) = staffed(&pool).await;
    let shown = |input: UsersInput| {
        let pool = pool.clone();
        async move {
            let page = page(&pool, &input, None).await;
            assert_eq!(page.total as usize, page.rows.len());
            names(&page)
        }
    };
    assert_eq!(
        shown(UsersInput::default()).await,
        ["Ana", "Beto", "Ciro", "Dora"]
    );

    // Estado, one and several.
    assert_eq!(shown(states(&["activo"])).await, ["Ana", "Dora"]);
    assert_eq!(shown(states(&["sin-ingresar"])).await, ["Beto"]);
    assert_eq!(shown(states(&["desactivado"])).await, ["Ciro"]);
    assert_eq!(
        shown(states(&["desactivado", "sin-ingresar"])).await,
        ["Beto", "Ciro"]
    );

    // Área, one, several and "sin área".
    let areas = |values: Vec<String>| UsersInput {
        areas: values,
        ..UsersInput::default()
    };
    assert_eq!(
        shown(areas(vec![deposito.to_string()])).await,
        ["Ana", "Dora"]
    );
    assert_eq!(
        shown(areas(vec![atencion.to_string(), NO_AREA.into()])).await,
        ["Beto", "Ciro"]
    );
    assert_eq!(shown(areas(vec![NO_AREA.into()])).await, ["Ciro"]);

    // Puesto, exact (a puesto may hold a comma).
    let positions = |values: &[&str]| UsersInput {
        positions: values.iter().map(|v| (*v).to_owned()).collect(),
        ..UsersInput::default()
    };
    assert_eq!(shown(positions(&["Repositor"])).await, ["Ana", "Ciro"]);
    assert_eq!(
        shown(positions(&["Cajero, turno tarde", "Analista"])).await,
        ["Beto", "Dora"]
    );
    assert_eq!(shown(positions(&["Repo"])).await, Vec::<String>::new());

    // Search: name or surname or both, the email, any case; % and _ are
    // plain characters.
    let search = |text: &str| UsersInput {
        search: text.to_owned(),
        ..UsersInput::default()
    };
    assert_eq!(shown(search("  sosa ")).await, ["Ana", "Dora"]);
    assert_eq!(shown(search("ANA SOSA")).await, ["Ana"]);
    assert_eq!(shown(search("sosa ana")).await, ["Ana"]);
    assert_eq!(shown(search("beto@usu")).await, ["Beto"]);
    assert_eq!(shown(search("100%")).await, ["Dora"]);
    assert_eq!(shown(search("a_s")).await, ["Dora"]);
    assert_eq!(shown(search("%")).await, ["Dora"]);
    assert_eq!(shown(search("zapata")).await, Vec::<String>::new());

    // Combined: every filter that is on must match.
    assert_eq!(
        shown(UsersInput {
            states: vec!["activo".into()],
            areas: vec![deposito.to_string()],
            positions: vec!["Repositor".into()],
            search: "sosa".into(),
            ..UsersInput::default()
        })
        .await,
        ["Ana"]
    );
    assert_eq!(
        shown(UsersInput {
            states: vec!["desactivado".into()],
            areas: vec![deposito.to_string()],
            ..UsersInput::default()
        })
        .await,
        Vec::<String>::new()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn newest_first_ten_per_page_with_the_total(pool: sqlx::PgPool) {
    // 25 legajos, one a day; two of them created at the same instant.
    for n in 1..=25u32 {
        let created = format!("2026-11-{n:02}T15:00:00Z");
        named(&pool, DEMO_ORG_ID, &format!("P{n:02}"), &created).await;
    }
    let all = UsersInput::default();
    let first = page(&pool, &all, None).await;
    assert_eq!(first.total, 25);
    assert_eq!(
        names(&first),
        (16..=25)
            .rev()
            .map(|n| format!("P{n:02}"))
            .collect::<Vec<_>>()
    );
    let second = page(&pool, &all, next(&first)).await;
    assert_eq!(
        names(&second),
        (6..=15)
            .rev()
            .map(|n| format!("P{n:02}"))
            .collect::<Vec<_>>()
    );
    // The last page is partial, and past it there is nothing.
    let last = page(&pool, &all, next(&second)).await;
    assert_eq!(names(&last), ["P05", "P04", "P03", "P02", "P01"]);
    assert_eq!(last.total, 25);
    let past = page(&pool, &all, next(&last)).await;
    assert_eq!((past.rows.len(), past.total), (0, 25));

    // Exactly two pages: the second is full and the third is empty.
    let narrowed = UsersInput {
        search: "p".into(),
        ..UsersInput::default()
    };
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE first_name IN ('P01','P02','P03','P04','P05')")
        .execute(&pool)
        .await
        .unwrap();
    let active = UsersInput {
        states: vec!["activo".into()],
        ..narrowed
    };
    let one = page(&pool, &active, None).await;
    let two = page(&pool, &active, next(&one)).await;
    assert_eq!(two.rows.len(), 10);
    let after = page(&pool, &active, next(&two)).await;
    assert_eq!((after.rows.len(), after.total), (0, 20));

    // Nothing at all: no rows, total 0.
    let none = page(
        &pool,
        &UsersInput {
            search: "zapata".into(),
            ..UsersInput::default()
        },
        None,
    )
    .await;
    assert_eq!((none.rows.len(), none.total), (0, 0));

    // A tie on the instant keeps one order across pages (newest id first).
    sqlx::query(
        "UPDATE employees SET created_at = '2026-11-20T15:00:00Z' WHERE first_name = 'P10'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let one = page(&pool, &all, None).await;
    let two = page(&pool, &all, next(&one)).await;
    let three = page(&pool, &all, next(&two)).await;
    let mut seen: Vec<String> = [one, two, three].iter().flat_map(names).collect();
    assert_eq!(seen.len(), 25);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 25, "no row twice, none missing");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_created_or_deactivated_between_two_pages_moves_no_row(pool: sqlx::PgPool) {
    // 15 legajos, one a day, newest first: P15 … P01.
    for n in 1..=15u32 {
        let created = format!("2026-11-{n:02}T15:00:00Z");
        named(&pool, DEMO_ORG_ID, &format!("P{n:02}"), &created).await;
    }
    let expected: Vec<String> = (1..=15).rev().map(|n| format!("P{n:02}")).collect();
    let all = UsersInput::default();
    let first = page(&pool, &all, None).await;
    assert_eq!(names(&first), expected[..10]);
    // Somebody is created before "Cargar más": the next page goes on
    // right after the last row shown, never repeating it.
    named(&pool, DEMO_ORG_ID, "Nueva", "2026-12-13T15:00:00Z").await;
    let second = page(&pool, &all, next(&first)).await;
    assert_eq!(names(&second), expected[10..]);
    assert_eq!(second.total, 16, "the total counts the new one");

    // Somebody leaves the filter before "Cargar más": no row is skipped.
    let active = states(&["activo"]);
    let first = page(&pool, &active, None).await;
    assert_eq!(names(&first)[0], "Nueva");
    let shown_last = first.rows.last().unwrap().first_name.clone();
    assert_eq!(shown_last, "P07");
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE first_name = 'Nueva'")
        .execute(&pool)
        .await
        .unwrap();
    let second = page(&pool, &active, next(&first)).await;
    assert_eq!(names(&second), ["P06", "P05", "P04", "P03", "P02", "P01"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_csv_carries_up_to_ten_thousand_people(pool: sqlx::PgPool) {
    let bulk = |from: i32, to: i32| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO employees (tenant_id, first_name, last_name, email, position, \
                     hire_date, created_at, status_changed_at) \
                 SELECT $1, 'P' || g, 'Masiva', 'p' || g || '@masivo.test', 'Analista', \
                        '2024-03-01', '2026-11-01T15:00:00Z', '2026-11-01T15:00:00Z' \
                 FROM generate_series($2::int, $3::int) g",
            )
            .bind(DEMO_ORG_ID)
            .bind(from)
            .bind(to)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    bulk(1, 10_000).await;
    let export = ssr::export_at(&pool, &admin(), &UsersInput::default(), at(NOW))
        .await
        .unwrap();
    assert_eq!(export.body.matches("\r\n").count(), 1 + 10_000);

    // One more: refused in Spanish, asking to narrow it.
    bulk(10_001, 10_001).await;
    let too_many = "La descarga puede tener hasta 10.000 personas. \
                    Usá los filtros o la búsqueda para achicarla y probá de nuevo.";
    assert_eq!(CSV_TOO_MANY, too_many);
    assert_eq!(
        refusal(ssr::export_at(&pool, &admin(), &UsersInput::default(), at(NOW)).await),
        too_many
    );
    // Narrowed under the cap, it goes through.
    let narrowed = UsersInput {
        search: "p1000".into(),
        ..UsersInput::default()
    };
    let export = ssr::export_at(&pool, &admin(), &narrowed, at(NOW))
        .await
        .unwrap();
    // P1000 and P10000, P10001.
    assert_eq!(export.body.matches("\r\n").count(), 1 + 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn bounds_are_refused_in_spanish(pool: sqlx::PgPool) {
    let many = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>();
    let cases: Vec<(UsersInput, &str)> = vec![
        (
            UsersInput {
                search: "a".repeat(101),
                ..UsersInput::default()
            },
            SEARCH_TOO_LONG,
        ),
        (
            states(&["activo", "sin-ingresar", "desactivado", "activo"]),
            TOO_MANY_STATES,
        ),
        (states(&["borrado"]), UNKNOWN_STATE),
        (
            UsersInput {
                areas: many(51, &|_| Uuid::new_v4().to_string()),
                ..UsersInput::default()
            },
            TOO_MANY_AREAS,
        ),
        (
            UsersInput {
                areas: vec!["no-es-un-id".into()],
                ..UsersInput::default()
            },
            UNKNOWN_AREA,
        ),
        (
            UsersInput {
                positions: many(51, &|n| format!("Puesto {n}")),
                ..UsersInput::default()
            },
            TOO_MANY_POSITIONS,
        ),
        (
            UsersInput {
                locations: many(51, &|n| format!("Sede {n}")),
                ..UsersInput::default()
            },
            TOO_MANY_LOCATIONS,
        ),
    ];
    for (input, message) in cases {
        assert_eq!(
            refusal(ssr::page_at(&pool, &admin(), &input, None, at(NOW)).await),
            message,
            "{input:?}"
        );
        assert_eq!(
            refusal(ssr::export_at(&pool, &admin(), &input, at(NOW)).await),
            message
        );
    }
    // The limits themselves pass: 100 characters (not bytes), 50 áreas,
    // puestos and sedes.
    let edge = UsersInput {
        search: "ñ".repeat(100),
        states: vec!["activo".into(), "sin-ingresar".into(), "desactivado".into()],
        areas: many(50, &|_| Uuid::new_v4().to_string()),
        positions: many(50, &|n| format!("Puesto {n}")),
        locations: many(50, &|n| format!("Sede {n}")),
    };
    let page = ssr::page_at(&pool, &admin(), &edge, None, at(NOW))
        .await
        .unwrap();
    assert_eq!((page.rows.len(), page.total), (0, 0));
}

/// A puesto or a sede written before the catalogue's limit of 60 characters
/// (0041 and 0046 brought them as they were) filters like any other.
#[sqlx::test(migrations = "./migrations")]
async fn a_migrated_name_of_any_length_filters(pool: sqlx::PgPool) {
    staffed(&pool).await;
    let puesto = ["Repositor nocturno"; 150].join(" ");
    let sede = ["Depósito de la ruta 8"; 150].join(" ");
    sqlx::query(
        "WITH p AS (INSERT INTO positions (tenant_id, name) VALUES ($1, $2) RETURNING id), \
              l AS (INSERT INTO locations (tenant_id, name) VALUES ($1, $3) RETURNING id) \
         UPDATE employees SET position = $2, position_id = (SELECT id FROM p), \
                location = $3, location_id = (SELECT id FROM l) \
         WHERE tenant_id = $1 AND first_name = 'Ana'",
    )
    .bind(DEMO_ORG_ID)
    .bind(&puesto)
    .bind(&sede)
    .execute(&pool)
    .await
    .unwrap();
    let options = ssr::filters(&pool, &admin()).await.unwrap();
    let offered = |facets: &[Facet], name: &str| {
        let facet = facets.iter().find(|facet| facet.label == name).unwrap();
        assert_eq!(facet.count, 1);
        vec![facet.value.clone()]
    };
    for input in [
        UsersInput {
            positions: offered(&options.positions, &puesto),
            ..UsersInput::default()
        },
        UsersInput {
            locations: offered(&options.locations, &sede),
            ..UsersInput::default()
        },
    ] {
        let page = ssr::page_at(&pool, &admin(), &input, None, at(NOW))
            .await
            .unwrap();
        let names: Vec<&str> = page.rows.iter().map(|r| r.first_name.as_str()).collect();
        assert_eq!((names, page.total), (vec!["Ana"], 1));
        let export = ssr::export_at(&pool, &admin(), &input, at(NOW))
            .await
            .unwrap();
        assert_eq!(export.body.matches("\r\n").count(), 1 + 1);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_filters_offer_every_area_puesto_and_sede_with_their_counts(pool: sqlx::PgPool) {
    let (deposito, atencion) = staffed(&pool).await;
    let vacia = area(&pool, DEMO_ORG_ID, "Vacía").await;
    // A position of the catalogue nobody has is offered too (S5); another
    // company's never.
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO positions (tenant_id, name) VALUES ($1, 'Vacante'), ($2, 'Ajeno')")
        .bind(DEMO_ORG_ID)
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    // The sedes too: one two people are in, one nobody has.
    sqlx::query(
        "WITH l AS (INSERT INTO locations (tenant_id, name) \
                    VALUES ($1, 'Rosario'), ($1, 'Vacía'), ($2, 'Ajena') RETURNING id, name) \
         UPDATE employees SET location = 'Rosario', \
                location_id = (SELECT id FROM l WHERE name = 'Rosario') \
         WHERE tenant_id = $1 AND position = 'Repositor'",
    )
    .bind(DEMO_ORG_ID)
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    let filters = ssr::filters(&pool, &admin()).await.unwrap();
    let facet = |value: String, label: &str, count: u64| Facet {
        value,
        label: label.to_owned(),
        count,
    };
    assert_eq!(
        filters,
        FilterOptions {
            areas: vec![
                facet(atencion.to_string(), "Atención", 1),
                facet(deposito.to_string(), "Depósito", 2),
                facet(vacia.to_string(), "Vacía", 0),
                facet(NO_AREA.into(), "Sin área", 1),
            ],
            positions: vec![
                facet("Analista".into(), "Analista", 1),
                facet("Cajero, turno tarde".into(), "Cajero, turno tarde", 1),
                facet("Repositor".into(), "Repositor", 2),
                facet("Vacante".into(), "Vacante", 0),
            ],
            locations: vec![
                facet("Rosario".into(), "Rosario", 2),
                facet("Vacía".into(), "Vacía", 0),
            ],
        }
    );
}

// ---------------------------------------------------------------------------
// The URL
// ---------------------------------------------------------------------------

#[test]
fn the_query_goes_to_the_url_and_comes_back_the_same() {
    let area = Uuid::from_u128(7);
    let query = UsersQuery {
        search: "ana ríos".into(),
        states: vec![UserState::NotSignedIn, UserState::Inactive],
        areas: vec![area.to_string(), NO_AREA.into()],
        positions: vec!["Cajero, turno tarde".into(), "100% & más".into()],
        locations: vec!["Córdoba, planta 2".into()],
    };
    let href = query.href();
    assert_eq!(
        href,
        format!(
            "/admin/usuarios?estado=sin-ingresar&estado=desactivado&area={area}&area=sin-area\
             &puesto=Cajero%2C%20turno%20tarde&puesto=100%25%20%26%20m%C3%A1s\
             &sede=C%C3%B3rdoba%2C%20planta%202\
             &buscar=ana%20r%C3%ADos"
        )
    );
    let back = UsersQuery::from_params(&super::users::params(href.split_once('?').unwrap().1));
    assert_eq!(back, query);
    assert_eq!(
        query.export_href(),
        href.replacen("/admin/usuarios?", &format!("{EXPORT_PATH}?"), 1)
    );
    assert!(query.narrowed());
    // Nothing on is the bare page, and what the URL cannot mean is dropped.
    assert_eq!(UsersQuery::default().href(), "/admin/usuarios");
    assert!(!UsersQuery::default().narrowed());
    let garbage = super::users::params(
        "estado=borrado&estado=activo&estado=activo&area=no-es-un-id&puesto=%20%20&buscar=",
    );
    assert_eq!(
        UsersQuery::from_params(&garbage),
        UsersQuery {
            states: vec![UserState::Active],
            ..UsersQuery::default()
        }
    );
    // What the server is asked for.
    let input = query.input();
    assert_eq!(input.states, ["sin-ingresar", "desactivado"]);
    assert_eq!(input.areas, [area.to_string(), NO_AREA.to_owned()]);
    assert_eq!(input.search, "ana ríos");
}

// ---------------------------------------------------------------------------
// The CSV
// ---------------------------------------------------------------------------

const HEADER: &str = "Nombre,Apellido,Email,Área,Puesto,Fecha de ingreso,Fecha de creación,\
Estado,Fecha del estado\r\n";

/// Two legajos: one whose name exercises the formula guard and the quotes,
/// one without área whose puesto holds a comma.
async fn padron(pool: &sqlx::PgPool) {
    let deposito = area(pool, DEMO_ORG_ID, "Depósito").await;
    let formula = person(
        pool,
        DEMO_ORG_ID,
        Person {
            first: "=SUM(A1)",
            last: "Ríos, Ana \"x\"",
            email: "formula@usuarios.test",
            position: "Analista",
            area: Some(deposito),
            hire: "2024-03-01",
            created: "2026-12-10T15:00:00Z",
        },
    )
    .await;
    account(
        pool,
        DEMO_ORG_ID,
        "formula.cuenta@usuarios.test",
        formula,
        Some("2026-12-11T13:00:00Z"),
    )
    .await;
    let beto = person(
        pool,
        DEMO_ORG_ID,
        Person {
            first: "Beto",
            last: "Prueba",
            email: "beto@usuarios.test",
            position: "Cajero, turno tarde",
            area: None,
            hire: "2025-01-02",
            created: "2026-12-12T15:00:00Z",
        },
    )
    .await;
    account(pool, DEMO_ORG_ID, "beto.cuenta@usuarios.test", beto, None).await;
}

const BETO: &str =
    "Beto,Prueba,beto@usuarios.test,,\"Cajero, turno tarde\",02/01/2025,12/12/2026,Sin ingresar,12/12/2026\r\n";
const FORMULA: &str = "'=SUM(A1),\"Ríos, Ana \"\"x\"\"\",formula@usuarios.test,Depósito,Analista,\
01/03/2024,10/12/2026,Activo,11/12/2026\r\n";

#[sqlx::test(migrations = "./migrations")]
async fn the_csv_is_the_exact_bytes_of_the_fixture(pool: sqlx::PgPool) {
    padron(&pool).await;
    let export = ssr::export_at(&pool, &admin(), &UsersInput::default(), at(NOW))
        .await
        .unwrap();
    assert_eq!(export.filename, "usuarios-2026-12-14.csv");
    assert_eq!(export.body, format!("\u{FEFF}{HEADER}{BETO}{FORMULA}"));
    assert_eq!(filename(day("2026-01-02")), "usuarios-2026-01-02.csv");
    // An empty list is the header alone.
    assert_eq!(csv(&[]), format!("\u{FEFF}{HEADER}"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_csv_keeps_the_filters_and_every_page(pool: sqlx::PgPool) {
    padron(&pool).await;
    let only = |input: UsersInput| {
        let pool = pool.clone();
        async move {
            ssr::export_at(&pool, &admin(), &input, at(NOW))
                .await
                .unwrap()
                .body
        }
    };
    assert_eq!(
        only(states(&["sin-ingresar"])).await,
        format!("\u{FEFF}{HEADER}{BETO}")
    );
    assert_eq!(
        only(UsersInput {
            search: "ríos".into(),
            ..UsersInput::default()
        })
        .await,
        format!("\u{FEFF}{HEADER}{FORMULA}")
    );
    assert_eq!(
        only(UsersInput {
            areas: vec![NO_AREA.into()],
            ..UsersInput::default()
        })
        .await,
        format!("\u{FEFF}{HEADER}{BETO}")
    );
    // Every page, not only the first ten.
    for n in 1..=12u32 {
        named(
            &pool,
            DEMO_ORG_ID,
            &format!("Q{n:02}"),
            "2026-10-01T15:00:00Z",
        )
        .await;
    }
    let all = only(UsersInput::default()).await;
    assert_eq!(all.matches("\r\n").count(), 1 + 14);
    let page = page(&pool, &UsersInput::default(), None).await;
    assert_eq!((page.rows.len(), page.total), (10, 14));
}

/// Stores a link of `purpose` for account `user`, expiring at `expires`.
async fn link(pool: &sqlx::PgPool, user: Uuid, purpose: &str, expires: &str) {
    sqlx::query(
        "INSERT INTO access_links (user_id, purpose, tenant_id, token_hash, expires_at) \
         SELECT id, $2, tenant_id, sha256(id::text::bytea || $2::bytea), $3::timestamptz \
         FROM users WHERE id = $1",
    )
    .bind(user)
    .bind(purpose)
    .bind(expires)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn each_row_says_whether_it_has_an_account_and_how_its_invitation_stands(pool: sqlx::PgPool) {
    // NOW is 14/12/2026 12:00 in Buenos Aires (15:00 UTC).
    let alba = named(&pool, DEMO_ORG_ID, "Alba", "2026-12-01T15:00:00Z").await;
    let bruno = named(&pool, DEMO_ORG_ID, "Bruno", "2026-12-02T15:00:00Z").await;
    account(
        &pool,
        DEMO_ORG_ID,
        "bruno@cuenta.test",
        bruno,
        Some("2026-12-03T15:00:00Z"),
    )
    .await;
    let cata = named(&pool, DEMO_ORG_ID, "Cata", "2026-12-03T15:00:00Z").await;
    let user = account(&pool, DEMO_ORG_ID, "cata@cuenta.test", cata, None).await;
    // Live: it expires on the 19th at 00:30 local (03:30 UTC).
    link(&pool, user, "invitation", "2026-12-19T03:30:00Z").await;
    link(&pool, user, "reset", "2026-12-15T15:00:00Z").await;
    let dora = named(&pool, DEMO_ORG_ID, "Dora", "2026-12-04T15:00:00Z").await;
    let user = account(&pool, DEMO_ORG_ID, "dora@cuenta.test", dora, None).await;
    // Exactly NOW: it no longer works.
    link(&pool, user, "invitation", NOW).await;
    let eva = named(&pool, DEMO_ORG_ID, "Eva", "2026-12-05T15:00:00Z").await;
    account(&pool, DEMO_ORG_ID, "eva@cuenta.test", eva, None).await;

    let rows = page(&pool, &UsersInput::default(), None).await.rows;
    let of = |id: Uuid| {
        let row = rows.iter().find(|row| row.id == id).unwrap();
        (row.has_account, row.invitation)
    };
    assert_eq!(of(alba), (false, None));
    assert_eq!(of(bruno), (true, None));
    assert_eq!(
        of(cata),
        (
            true,
            Some(Invitation {
                expires_on: day("2026-12-19"),
                expired: false
            })
        )
    );
    assert_eq!(
        of(dora),
        (
            true,
            Some(Invitation {
                expires_on: day("2026-12-14"),
                expired: true
            })
        )
    );
    assert_eq!(of(eva), (true, None));
}

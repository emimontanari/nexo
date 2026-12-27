//! The directory on the database (T2 of `odd/tasks/personas.md`; S1, S5
//! and S6): the public projection only, the caller's company only, active
//! legajos only, the search, both sorts with their ties, the pages of ten
//! with their total, the refusals, and who may read it. Through HTTP (the
//! page, the serialized answer, a signed-out caller) in
//! `crate::router::tests::people_http`.

use chrono::NaiveDate;
use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::ssr::page;
use super::{PeopleCursor, PeopleInput, PeoplePage, Sort, PAGE_SIZE, UNKNOWN_SORT};
use crate::auth::{AuthUser, Role};
use crate::employees::users::SEARCH_TOO_LONG;
use crate::permissions::ssr::resolve;
use crate::tenant::DEMO_ORG_ID;

const DENIED: &str = "No tenés permisos para esta acción.";

/// A company.
pub(crate) async fn company(pool: &sqlx::PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
        .bind(slug)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// An área of `tenant`.
async fn area(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// An active legajo of `tenant` hired on `hired` (`YYYY-MM-DD`), with a
/// phone, a birth date and a location none of which the directory shows.
pub(crate) async fn person(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    first: &str,
    last: &str,
    email: &str,
    hired: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, hire_date, phone, birth_date, location) \
         VALUES ($1, $2, $3, $4, 'Analista', $5::date, '+54 9 11 5555-0101', '1990-07-14', 'Sede Centro') \
         RETURNING id",
    )
    .bind(tenant)
    .bind(first)
    .bind(last)
    .bind(email)
    .bind(hired)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Somebody of `tenant`: Administrador (`legajo` none), or whoever holds
/// `legajo` with `role` stored.
fn caller(tenant: Uuid, role: Role, legajo: Option<Uuid>) -> AuthUser {
    AuthUser {
        id: Uuid::new_v4(),
        tenant_id: tenant,
        email: "quien@nexo.test".into(),
        role,
        employee_id: legajo,
        employee_full_name: None,
    }
}

fn admin(tenant: Uuid) -> AuthUser {
    caller(tenant, Role::Admin, None)
}

fn input(search: &str, sort: &str) -> PeopleInput {
    PeopleInput {
        search: search.into(),
        sort_slug: sort.into(),
    }
}

/// The page `user` reads.
async fn read(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    input: &PeopleInput,
    after: Option<PeopleCursor>,
) -> Result<PeoplePage, ServerFnError> {
    let grants = resolve(pool, user).await.unwrap();
    page(pool, user, &grants, input, after).await
}

/// Every row of `input` for `user`, page after page, with each page's
/// size and the totals they answered.
async fn every_page(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    input: &PeopleInput,
) -> (Vec<String>, Vec<usize>, Vec<u64>) {
    let (mut names, mut sizes, mut totals) = (Vec::new(), Vec::new(), Vec::new());
    let mut after = None;
    loop {
        let page = read(pool, user, input, after).await.unwrap();
        sizes.push(page.rows.len());
        totals.push(page.total);
        names.extend(page.rows.iter().map(|row| row.full_name()));
        if (names.len() as u64) >= page.total || page.rows.is_empty() {
            break;
        }
        after = page.rows.last().map(super::PersonRow::cursor);
    }
    (names, sizes, totals)
}

fn names(page: &PeoplePage) -> Vec<String> {
    page.rows.iter().map(|row| row.full_name()).collect()
}

fn refusal(result: Result<PeoplePage, ServerFnError>) -> String {
    crate::attendance::clock::refusal_text(&result.expect_err("refused"))
}

#[sqlx::test(migrations = "./migrations")]
async fn a_row_carries_the_public_projection_and_nothing_else(pool: sqlx::PgPool) {
    let tech = area(&pool, DEMO_ORG_ID, "Tecnología").await;
    let camila = person(
        &pool,
        DEMO_ORG_ID,
        "Camila",
        "González",
        "camila@nexo.test",
        "2023-05-17",
    )
    .await;
    sqlx::query(
        "UPDATE employees SET department_id = $1, position = 'Diseñadora UX' WHERE id = $2",
    )
    .bind(tech)
    .bind(camila)
    .execute(&pool)
    .await
    .unwrap();
    let page = read(&pool, &admin(DEMO_ORG_ID), &input("", "nombre"), None)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let row = &page.rows[0];
    assert_eq!(
        (
            row.id,
            row.full_name(),
            row.position.as_str(),
            row.area.as_deref()
        ),
        (
            camila,
            "Camila González".to_owned(),
            "Diseñadora UX",
            Some("Tecnología")
        )
    );
    assert_eq!(row.email, "camila@nexo.test");
    assert_eq!(row.hire_date, NaiveDate::from_ymd_opt(2023, 5, 17).unwrap());

    let value = leptos::serde_json::to_value(row).unwrap();
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "area",
            "email",
            "first_name",
            "hire_date",
            "id",
            "last_name",
            "position"
        ]
    );
    let text = leptos::serde_json::to_string(&page).unwrap();
    for absent in [
        "5555",
        "1990",
        "07-14",
        "Sede Centro",
        "status",
        "active",
        "phone",
        "birth",
    ] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn another_companys_people_never_appear(pool: sqlx::PgPool) {
    let other = company(&pool, "otra").await;
    for n in 0..3 {
        person(
            &pool,
            DEMO_ORG_ID,
            "Ana",
            &format!("Propia{n}"),
            &format!("ana{n}@nexo.test"),
            "2024-01-02",
        )
        .await;
    }
    let mut foreign = Vec::new();
    for n in 0..12 {
        foreign.push(
            person(
                &pool,
                other,
                "Ana",
                &format!("Ajena{n:02}"),
                &format!("ana{n}@otra.test"),
                "2020-01-02",
            )
            .await,
        );
    }
    let mine = admin(DEMO_ORG_ID);
    let page = read(&pool, &mine, &input("ana", "nombre"), None)
        .await
        .unwrap();
    assert_eq!(page.total, 3);
    assert!(
        names(&page).iter().all(|name| name.contains("Propia")),
        "{page:?}"
    );
    let page = read(&pool, &mine, &input("otra.test", "nombre"), None)
        .await
        .unwrap();
    assert_eq!((page.rows.len(), page.total), (0, 0));

    // A cursor taken from the other company's list positions the page,
    // and the page still holds this company's people only.
    let theirs = read(&pool, &admin(other), &input("", "nombre"), None)
        .await
        .unwrap();
    assert_eq!(theirs.total, 12);
    for sort in ["nombre", "ingreso", "ingreso-desc"] {
        let after = Some(theirs.rows[0].cursor());
        let page = read(&pool, &mine, &input("", sort), after).await.unwrap();
        assert!(
            page.rows.iter().all(|row| !foreign.contains(&row.id)),
            "{sort}: {page:?}"
        );
        assert_eq!(page.total, 3, "{sort}");
    }
    // A collaborator of this company with a legajo: the same.
    let legajo = person(
        &pool,
        DEMO_ORG_ID,
        "Bea",
        "Propia",
        "bea@nexo.test",
        "2024-01-02",
    )
    .await;
    let colab = caller(DEMO_ORG_ID, Role::Employee, Some(legajo));
    let page = read(&pool, &colab, &input("", "nombre"), None)
        .await
        .unwrap();
    assert_eq!(page.total, 4);
    assert!(page.rows.iter().all(|row| !foreign.contains(&row.id)));
}

#[sqlx::test(migrations = "./migrations")]
async fn inactive_people_are_left_out(pool: sqlx::PgPool) {
    person(
        &pool,
        DEMO_ORG_ID,
        "Activa",
        "Prueba",
        "activa@nexo.test",
        "2024-01-02",
    )
    .await;
    let gone = person(
        &pool,
        DEMO_ORG_ID,
        "Inactiva",
        "Prueba",
        "inactiva@nexo.test",
        "2019-01-02",
    )
    .await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let who = admin(DEMO_ORG_ID);
    for sort in ["nombre", "ingreso", "ingreso-desc"] {
        let page = read(&pool, &who, &input("", sort), None).await.unwrap();
        assert_eq!(names(&page), ["Activa Prueba"], "{sort}");
        assert_eq!(page.total, 1, "{sort}");
    }
    let page = read(&pool, &who, &input("inactiva", "nombre"), None)
        .await
        .unwrap();
    assert_eq!((page.rows.len(), page.total), (0, 0));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_search_matches_the_name_either_way_or_the_email_ignoring_case(pool: sqlx::PgPool) {
    person(
        &pool,
        DEMO_ORG_ID,
        "Camila",
        "González",
        "camila.gonzalez@nexo.test",
        "2023-05-17",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "Gonzalo",
        "Pereyra",
        "gpereyra@nexo.test",
        "2025-10-25",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "Lucía",
        "Ríos",
        "lrios@nexo.test",
        "2025-02-10",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "Per_cent",
        "Prueba",
        "otro@nexo.test",
        "2025-02-10",
    )
    .await;
    let who = admin(DEMO_ORG_ID);
    let found = |search: &'static str| {
        let pool = pool.clone();
        let who = who.clone();
        async move {
            names(
                &read(&pool, &who, &input(search, "nombre"), None)
                    .await
                    .unwrap(),
            )
        }
    };
    assert_eq!(found("gonz").await, ["Camila González", "Gonzalo Pereyra"]);
    assert_eq!(found("  GONZÁLEZ ").await, ["Camila González"]);
    assert_eq!(found("pereyra gonzalo").await, ["Gonzalo Pereyra"]);
    assert_eq!(found("camila gonz").await, ["Camila González"]);
    assert_eq!(found("LRIOS@").await, ["Lucía Ríos"]);
    // `%` and `_` are letters of the search, not wildcards.
    assert_eq!(found("r_c").await, ["Per_cent Prueba"]);
    assert!(found("%").await.is_empty());
    assert!(found("rodrigues").await.is_empty());
    let page = read(&pool, &who, &input("gonz", "nombre"), None)
        .await
        .unwrap();
    assert_eq!(page.total, 2);

    let long = "a".repeat(101);
    assert_eq!(
        refusal(read(&pool, &who, &input(&long, "nombre"), None).await),
        SEARCH_TOO_LONG
    );
    assert!(read(&pool, &who, &input(&"a".repeat(100), "nombre"), None)
        .await
        .is_ok());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_name_sorts_alphabetically_with_ties_by_id(pool: sqlx::PgPool) {
    person(
        &pool,
        DEMO_ORG_ID,
        "Bruno",
        "Acosta",
        "bruno@nexo.test",
        "2024-01-08",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "ágata",
        "Luna",
        "agata@nexo.test",
        "2024-01-08",
    )
    .await;
    let twin_a = person(
        &pool,
        DEMO_ORG_ID,
        "Ana",
        "Paz",
        "ana1@nexo.test",
        "2024-01-08",
    )
    .await;
    let twin_b = person(
        &pool,
        DEMO_ORG_ID,
        "Ana",
        "Paz",
        "ana2@nexo.test",
        "2024-01-08",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "Álvaro",
        "Díaz",
        "alvaro@nexo.test",
        "2024-01-08",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "Ana",
        "Medina",
        "ana3@nexo.test",
        "2024-01-08",
    )
    .await;
    let page = read(&pool, &admin(DEMO_ORG_ID), &input("", "nombre"), None)
        .await
        .unwrap();
    assert_eq!(
        names(&page),
        [
            "ágata Luna",
            "Álvaro Díaz",
            "Ana Medina",
            "Ana Paz",
            "Ana Paz",
            "Bruno Acosta"
        ]
    );
    let twins: Vec<Uuid> = page.rows[3..5].iter().map(|row| row.id).collect();
    let mut by_id = vec![twin_a, twin_b];
    by_id.sort();
    assert_eq!(twins, by_id, "identical names: by id");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_hire_date_sorts_both_ways_with_ties_by_id(pool: sqlx::PgPool) {
    person(
        &pool,
        DEMO_ORG_ID,
        "Nueva",
        "Prueba",
        "nueva@nexo.test",
        "2026-06-01",
    )
    .await;
    let tie_a = person(
        &pool,
        DEMO_ORG_ID,
        "Par",
        "Uno",
        "par1@nexo.test",
        "2020-02-04",
    )
    .await;
    person(
        &pool,
        DEMO_ORG_ID,
        "Vieja",
        "Prueba",
        "vieja@nexo.test",
        "2015-08-01",
    )
    .await;
    let tie_b = person(
        &pool,
        DEMO_ORG_ID,
        "Par",
        "Dos",
        "par2@nexo.test",
        "2020-02-04",
    )
    .await;
    let who = admin(DEMO_ORG_ID);
    let mut ties = [tie_a, tie_b];
    ties.sort();

    let first = read(&pool, &who, &input("", "ingreso"), None)
        .await
        .unwrap();
    let ids: Vec<Uuid> = first.rows.iter().map(|row| row.id).collect();
    assert_eq!(first.rows[0].full_name(), "Vieja Prueba");
    assert_eq!(ids[1..3], ties[..], "the same day: by id");
    assert_eq!(first.rows[3].full_name(), "Nueva Prueba");

    let last = read(&pool, &who, &input("", "ingreso-desc"), None)
        .await
        .unwrap();
    let ids: Vec<Uuid> = last.rows.iter().map(|row| row.id).collect();
    assert_eq!(last.rows[0].full_name(), "Nueva Prueba");
    assert_eq!(
        ids[1..3],
        [ties[1], ties[0]],
        "the same day: by id, descending"
    );
    assert_eq!(last.rows[3].full_name(), "Vieja Prueba");
}

#[sqlx::test(migrations = "./migrations")]
async fn pages_of_ten_keep_a_stable_order_and_the_exact_total(pool: sqlx::PgPool) {
    let who = admin(DEMO_ORG_ID);
    let mut made = 0;
    for (people, sizes) in [(10, vec![10]), (11, vec![10, 1]), (21, vec![10, 10, 1])] {
        while made < people {
            // Every fourth person shares a name and a day with the one
            // before: the ties cross the page boundaries.
            let shared = made % 4 == 3;
            let (first, day) = if shared {
                (format!("P{:02}", made - 1), 2000 + made - 1)
            } else {
                (format!("P{made:02}"), 2000 + made)
            };
            person(
                &pool,
                DEMO_ORG_ID,
                &first,
                "Prueba",
                &format!("p{made}@nexo.test"),
                &format!("{day}-03-01"),
            )
            .await;
            made += 1;
        }
        for sort in Sort::ALL {
            let (seen, got, totals) = every_page(&pool, &who, &input("", sort.slug())).await;
            assert_eq!(got, sizes, "{people} by {sort:?}");
            assert!(
                totals.iter().all(|total| *total == people as u64),
                "{people} by {sort:?}"
            );
            assert_eq!(seen.len(), people as usize, "{people} by {sort:?}");
            // The same order as one query of everybody would give.
            let mut ids = Vec::new();
            let mut after = None;
            loop {
                let page = read(&pool, &who, &input("", sort.slug()), after)
                    .await
                    .unwrap();
                if page.rows.is_empty() {
                    break;
                }
                after = page.rows.last().map(super::PersonRow::cursor);
                ids.extend(page.rows.into_iter().map(|row| row.id));
            }
            let mut distinct = ids.clone();
            distinct.sort();
            distinct.dedup();
            assert_eq!(
                distinct.len(),
                ids.len(),
                "{people} by {sort:?}: a row twice"
            );
            let all: Vec<(String, NaiveDate, Uuid)> = sqlx::query_as(
                "SELECT first_name, hire_date, id FROM employees WHERE tenant_id = $1",
            )
            .bind(DEMO_ORG_ID)
            .fetch_all(&pool)
            .await
            .unwrap();
            let mut expected = all.clone();
            match sort {
                Sort::Name => expected.sort_by(|a, b| (&a.0, a.2).cmp(&(&b.0, b.2))),
                Sort::HiredFirst => expected.sort_by_key(|row| (row.1, row.2)),
                Sort::HiredLast => {
                    expected.sort_by_key(|row| (row.1, row.2));
                    expected.reverse();
                }
            }
            let expected: Vec<Uuid> = expected.into_iter().map(|row| row.2).collect();
            assert_eq!(ids, expected, "{people} by {sort:?}");
        }
    }
    assert_eq!(PAGE_SIZE, 10);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sort_the_server_does_not_know_is_refused(pool: sqlx::PgPool) {
    person(
        &pool,
        DEMO_ORG_ID,
        "Ana",
        "Prueba",
        "ana@nexo.test",
        "2024-01-02",
    )
    .await;
    let who = admin(DEMO_ORG_ID);
    for sort in ["", "apellido", "NOMBRE", "ingreso-asc", "nombre-desc"] {
        assert_eq!(
            refusal(read(&pool, &who, &input("", sort), None).await),
            UNKNOWN_SORT,
            "{sort:?}"
        );
    }
    for sort in Sort::ALL {
        assert!(read(&pool, &who, &input("", sort.slug()), None)
            .await
            .is_ok());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn who_reads_the_directory(pool: sqlx::PgPool) {
    let boss = person(
        &pool,
        DEMO_ORG_ID,
        "Jefa",
        "Prueba",
        "jefa@nexo.test",
        "2015-01-02",
    )
    .await;
    let report = person(
        &pool,
        DEMO_ORG_ID,
        "Reporte",
        "Prueba",
        "reporte@nexo.test",
        "2020-01-02",
    )
    .await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(boss)
        .bind(report)
        .execute(&pool)
        .await
        .unwrap();
    let callers = [
        ("Administrador", admin(DEMO_ORG_ID)),
        ("Líder", caller(DEMO_ORG_ID, Role::Employee, Some(boss))),
        (
            "Colaborador",
            caller(DEMO_ORG_ID, Role::Employee, Some(report)),
        ),
        // No legajo (S18): the directory is a general read.
        ("sin legajo", caller(DEMO_ORG_ID, Role::Employee, None)),
    ];
    for (who, user) in &callers {
        let page = read(&pool, user, &input("", "nombre"), None).await.unwrap();
        assert_eq!(page.total, 2, "{who}");
    }
    // RR.HH. takes it from Colaborador: everybody but Administrador loses
    // it, also the account without a legajo; Líder never held it.
    sqlx::query(
        "DELETE FROM role_permissions \
         WHERE tenant_id = $1 AND role = 'collaborator' AND permission = 'usuarios.ver_directorio'",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    for (who, user) in &callers {
        let result = read(&pool, user, &input("", "nombre"), None).await;
        if *who == "Administrador" {
            assert!(result.is_ok(), "{who}");
        } else {
            assert_eq!(refusal(result), DENIED, "{who}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_server_says_whether_a_next_page_exists(pool: sqlx::PgPool) {
    let who = admin(DEMO_ORG_ID);
    for n in 0..10 {
        person(
            &pool,
            DEMO_ORG_ID,
            &format!("P{n:02}"),
            "Prueba",
            &format!("p{n}@nexo.test"),
            "2020-03-01",
        )
        .await;
    }
    let page = read(&pool, &who, &input("", "nombre"), None).await.unwrap();
    assert_eq!((page.rows.len(), page.total, page.next), (10, 10, None));
    person(
        &pool,
        DEMO_ORG_ID,
        "P10",
        "Prueba",
        "p10@nexo.test",
        "2020-03-01",
    )
    .await;
    for sort in Sort::ALL {
        let first = read(&pool, &who, &input("", sort.slug()), None)
            .await
            .unwrap();
        assert_eq!(first.next, Some(first.rows[9].cursor()), "{sort:?}");
        let second = read(&pool, &who, &input("", sort.slug()), first.next.clone())
            .await
            .unwrap();
        assert_eq!(
            (second.rows.len(), second.total, second.next),
            (1, 11, None),
            "{sort:?}"
        );
    }
    // A search that keeps exactly ten: no next page either.
    let page = read(&pool, &who, &input("p0", "nombre"), None)
        .await
        .unwrap();
    assert_eq!((page.rows.len(), page.next), (10, None));
}

// ---------------------------------------------------------------------------
// "Cargar más" on the client (pure: `super::page::Paging`)
// ---------------------------------------------------------------------------

use super::page::Paging;
use super::PersonRow;

/// Person `n` of a made-up list, sorted by name.
fn someone(n: u8) -> PersonRow {
    PersonRow {
        id: Uuid::from_u128(u128::from(n) + 1),
        first_name: format!("P{n:02}"),
        last_name: "Prueba".into(),
        position: String::new(),
        area: None,
        email: format!("p{n}@nexo.test"),
        hire_date: NaiveDate::from_ymd_opt(2020, 3, 1).unwrap(),
    }
}

/// A page with people `ns`, the `total` and, when `more`, a next page
/// after its last row.
fn answer(ns: std::ops::Range<u8>, total: u64, more: bool) -> PeoplePage {
    let rows: Vec<PersonRow> = ns.map(someone).collect();
    let next = more.then(|| rows.last().unwrap().cursor());
    PeoplePage { rows, total, next }
}

fn shown(paging: &Paging) -> Vec<u8> {
    paging
        .rows()
        .iter()
        .map(|row| row.first_name[1..].parse().unwrap())
        .collect()
}

#[test]
fn paging_appends_the_next_page_once_and_follows_the_latest_total() {
    let all = input("", "nombre");
    let mut paging = Paging::new(all.clone(), answer(0..10, 21, true));
    assert!(paging.has_more());
    let after = paging.ask().expect("the second page");
    assert_eq!(after, someone(9).cursor());
    assert!(paging.loading());
    assert_eq!(paging.ask(), None, "one page at a time");
    // Somebody joined meanwhile: the answer repeats a row shown and says
    // there are 22 now.
    paging.answered(&after, &all, Ok(answer(9..19, 22, true)));
    assert_eq!(shown(&paging), (0..19).collect::<Vec<_>>());
    assert_eq!(paging.total(), 22);
    assert!(!paging.loading());
    let after = paging.ask().unwrap();
    assert_eq!(after, someone(18).cursor());
    // The same answer twice (a double click) appends nothing twice.
    paging.answered(&after, &all, Ok(answer(19..22, 22, false)));
    paging.answered(&after, &all, Ok(answer(19..22, 22, false)));
    assert_eq!(shown(&paging), (0..22).collect::<Vec<_>>());
    assert!(!paging.has_more());
    assert_eq!(paging.ask(), None);
}

#[test]
fn paging_ends_when_the_server_says_so_not_when_the_count_does() {
    let all = input("", "nombre");
    // Ten shown, the count says eleven, the server says no next page
    // (somebody left meanwhile).
    let paging = Paging::new(all.clone(), answer(0..10, 11, false));
    assert!(!paging.has_more());
    // Ten shown, the count said ten, the server says there is a next one
    // (somebody joined).
    let mut paging = Paging::new(all.clone(), answer(0..10, 10, true));
    assert!(paging.has_more());
    let after = paging.ask().unwrap();
    paging.answered(&after, &all, Ok(answer(10..11, 11, false)));
    assert_eq!(paging.total(), 11);
    assert!(!paging.has_more());
}

#[test]
fn paging_discards_an_answer_for_a_query_that_changed() {
    let all = input("", "nombre");
    let mut paging = Paging::new(all.clone(), answer(0..10, 21, true));
    let after = paging.ask().unwrap();
    let typed = input("p1", "nombre");
    paging.answered(&after, &typed, Ok(answer(10..20, 21, true)));
    assert_eq!(shown(&paging), (0..10).collect::<Vec<_>>());
    assert_eq!(paging.total(), 21);
    assert!(!paging.loading(), "the request is over");
    // An answer nobody is waiting for (another cursor) changes nothing.
    let after = paging.ask().unwrap();
    paging.answered(&someone(3).cursor(), &all, Ok(answer(4..14, 30, true)));
    assert_eq!(shown(&paging), (0..10).collect::<Vec<_>>());
    assert!(paging.loading());
    paging.answered(&after, &all, Ok(answer(10..20, 21, true)));
    assert_eq!(shown(&paging), (0..20).collect::<Vec<_>>());
}

#[test]
fn a_failed_page_keeps_the_rows_and_retries_the_same_cursor() {
    let all = input("", "nombre");
    let mut paging = Paging::new(all.clone(), answer(0..10, 21, true));
    let after = paging.ask().unwrap();
    paging.answered(&after, &all, Err("No pudimos completar la acción.".into()));
    assert_eq!(shown(&paging), (0..10).collect::<Vec<_>>());
    assert_eq!(paging.failed(), Some("No pudimos completar la acción."));
    assert!(!paging.loading());
    let again = paging.ask().expect("Reintentar");
    assert_eq!(again, after, "the same page");
    paging.answered(&again, &all, Ok(answer(10..20, 21, true)));
    assert_eq!(paging.failed(), None);
    assert_eq!(shown(&paging), (0..20).collect::<Vec<_>>());
    assert_eq!(paging.query(), &all);
}

/// The `orden` of the URL: absent or blank is the name, a known one is
/// kept, an unknown one goes to the server as sent (which refuses it).
#[test]
fn the_url_sort_has_one_default() {
    use super::PeopleQuery;
    use crate::employees::users::params;

    for (raw, sort, sent, href) in [
        ("", Some(Sort::Name), "nombre", "/panel/personas"),
        ("orden=", Some(Sort::Name), "nombre", "/panel/personas"),
        ("orden=%20", Some(Sort::Name), "nombre", "/panel/personas"),
        (
            "orden=nombre",
            Some(Sort::Name),
            "nombre",
            "/panel/personas",
        ),
        (
            "orden=ingreso",
            Some(Sort::HiredFirst),
            "ingreso",
            "/panel/personas?orden=ingreso",
        ),
        (
            "q=ana&orden=ingreso-desc",
            Some(Sort::HiredLast),
            "ingreso-desc",
            "/panel/personas?q=ana&orden=ingreso-desc",
        ),
        (
            "orden=apellido",
            None,
            "apellido",
            "/panel/personas?orden=apellido",
        ),
    ] {
        let query = PeopleQuery::from_params(&params(raw));
        assert_eq!(query.sort(), sort, "{raw}");
        assert_eq!(query.input().sort_slug, sent, "{raw}");
        assert_eq!(query.href(), href, "{raw}");
    }
}

// ---------------------------------------------------------------------------
// The copy's note (`super::page::CopyNote`)
// ---------------------------------------------------------------------------

use super::page::{CopyNote, NoteKind};

/// R3-copy-same-text and R3-copy-failure-icon of the 7867dba review: each
/// copy is a new note (a second copy of the same e-mail too), an older
/// note's timer never clears a newer one, and a failure says so.
#[test]
fn each_copy_is_its_own_note_with_its_kind() {
    let mut note = CopyNote::default();
    assert_eq!(note.text(), "");
    let first = note.say(NoteKind::Copied("Camila González".into()));
    assert_eq!(note.text(), "Copiaste el email de Camila González.");
    assert!(!note.failed());
    // The same e-mail again: another note, with its own time.
    let second = note.say(NoteKind::Copied("Camila González".into()));
    assert_ne!(first, second);
    assert!(!note.expire(first), "the first copy's timer is stale");
    assert_eq!(note.text(), "Copiaste el email de Camila González.");
    assert!(note.expire(second));
    assert_eq!(note.text(), "");
    let failed = note.say(NoteKind::Failed);
    assert!(note.failed());
    assert_eq!(
        note.text(),
        "No se pudo copiar el email. Seleccionalo y copialo."
    );
    assert!(note.expire(failed));
    assert!(!note.failed());
}

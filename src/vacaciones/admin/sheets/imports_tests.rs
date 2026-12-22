//! "Últimas importaciones": the latest 10 confirmed sheets of the company,
//! newest first, with who, when, the kind, the rows and what each row
//! changed; admins only and never another company's.

use uuid::Uuid;

use super::super::super::tests::{employee_input, org_b, pday, user_with_legajo};
use super::balances_tests::{admin, auth, refused};
use super::db::{recent_imports, run, Mode};
use super::types::{ImportedRow, SheetKind, IMPORTS_MAX};
use crate::auth::{AuthUser, Role};

const IMPORT_ALL: Mode = Mode::Import { valid_only: false };

/// Whether `when` reads `dd/mm/aaaa hh:mm`.
fn is_moment(when: &str) -> bool {
    let shape = "00/00/0000 00:00";
    when.len() == shape.len()
        && when
            .chars()
            .zip(shape.chars())
            .all(|(c, s)| if s == '0' { c.is_ascii_digit() } else { c == s })
}

#[sqlx::test(migrations = "./migrations")]
async fn the_latest_imports_say_who_when_what_and_each_row(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    assert!(recent_imports(&pool, &admin).await.unwrap().is_empty());
    let balances = "email;dias\nana@nexo.test;8\n";
    run(&pool, &admin, SheetKind::Balances, balances, IMPORT_ALL)
        .await
        .unwrap();
    let (from, to) = (pday(10, 1), pday(10, 5));
    let absences = format!("email;tipo;desde;hasta\nana@nexo.test;vacaciones;{from};{to}\n");
    run(&pool, &admin, SheetKind::Absences, &absences, Mode::Preview)
        .await
        .unwrap();
    run(&pool, &admin, SheetKind::Absences, &absences, IMPORT_ALL)
        .await
        .unwrap();
    let request: Uuid = sqlx::query_scalar("SELECT id FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();

    let list = recent_imports(&pool, &admin).await.unwrap();
    assert_eq!(list.len(), 2, "the preview is not an import: {list:?}");
    let kinds: Vec<_> = list.iter().map(|i| (i.kind, i.count)).collect();
    assert_eq!(
        kinds,
        vec![(SheetKind::Absences, 1), (SheetKind::Balances, 1)]
    );
    for import in &list {
        assert_eq!(import.who, "Ada Prueba");
        assert!(is_moment(&import.when), "{}", import.when);
    }
    let dmy = |d: chrono::NaiveDate| d.format("%-d/%-m/%Y").to_string();
    assert_eq!(
        list[0].rows,
        vec![ImportedRow {
            line: 2,
            person: "Ana Prueba".into(),
            change: format!(
                "Vacaciones del {} al {} (solicitud {request})",
                dmy(from),
                dmy(to)
            ),
        }]
    );
    assert_eq!(
        list[1].rows,
        vec![ImportedRow {
            line: 2,
            person: "Ana Prueba".into(),
            change: "Saldo inicial: 0 → 8 días".into(),
        }]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_latest_ten_are_listed(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    for days in 1..=11 {
        let sheet = format!("email;dias\nana@nexo.test;{days}\n");
        run(&pool, &admin, SheetKind::Balances, &sheet, IMPORT_ALL)
            .await
            .unwrap();
    }
    let list = recent_imports(&pool, &admin).await.unwrap();
    assert_eq!(list.len() as i64, IMPORTS_MAX);
    assert_eq!(list[0].rows[0].change, "Saldo inicial: 10 → 11 días");
    assert_eq!(list[9].rows[0].change, "Saldo inicial: 1 → 2 días");
}

/// "Newest first" is the order the imports were recorded in (their `seq`,
/// an identity given at the insert), never their wall-clock instant: the
/// instant is the start of the writing transaction and the test database's
/// clock can step back (L32 of `odd/tasks/usuarios-roles-ajustes.md`).
/// Here the instants are set by hand so they run backwards.
#[sqlx::test(migrations = "./migrations")]
async fn the_latest_imports_follow_the_record_not_the_clock(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    for days in 1..=3 {
        let sheet = format!("email;dias\nana@nexo.test;{days}\n");
        run(&pool, &admin, SheetKind::Balances, &sheet, IMPORT_ALL)
            .await
            .unwrap();
    }
    // The later the import was recorded, the earlier its instant reads.
    sqlx::query(
        "UPDATE leave_sheet_imports \
         SET imported_at = '2026-12-20T12:00:00Z'::timestamptz - seq * interval '1 second'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let list = recent_imports(&pool, &admin).await.unwrap();
    let changes: Vec<&str> = list
        .iter()
        .map(|import| import.rows[0].change.as_str())
        .collect();
    assert_eq!(
        changes,
        [
            "Saldo inicial: 2 → 3 días",
            "Saldo inicial: 1 → 2 días",
            "Saldo inicial: 0 → 1 día",
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn imports_stay_in_their_company_and_only_admins_see_them(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let (tenant_b, _, _) = org_b(&pool).await;
    crate::employees::ssr::save(
        &pool,
        tenant_b,
        None,
        &employee_input("Otra", "otra@b.test"),
    )
    .await
    .unwrap();
    let admin_b: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'admin@b.test', 'x', 'admin') RETURNING id",
    )
    .bind(tenant_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    let admin_b = AuthUser {
        id: admin_b,
        tenant_id: tenant_b,
        email: "admin@b.test".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    };
    run(
        &pool,
        &admin_b,
        SheetKind::Balances,
        "email;dias\notra@b.test;4\n",
        IMPORT_ALL,
    )
    .await
    .unwrap();
    assert!(recent_imports(&pool, &admin).await.unwrap().is_empty());
    let theirs = recent_imports(&pool, &admin_b).await.unwrap();
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].who, "admin@b.test", "no legajo: the e-mail");
    assert_eq!(theirs[0].rows[0].person, "Otra Prueba");

    let employee = auth(&pool, "ana@nexo.test").await;
    let result = recent_imports(&pool, &employee).await;
    assert_eq!(refused(result), "No tenés permisos para esta acción.");
}

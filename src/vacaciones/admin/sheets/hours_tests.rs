//! Hours types in "Vacaciones ya otorgadas" (S9 of
//! `odd/tasks/licencias-referencia.md`): the optional `horas` column is
//! required for a type in hours (a whole number from 1 to 999, as the
//! request form asks) and refused for a type in days; the row is written
//! approved with its hours. The hours-bank type needs the company's bank
//! on and takes the hours from the person's bank as an approval does
//! (recorded in `bank_minutes_consumed`); a bank that does not have them
//! is the row's error, history or not, since it cannot go below 0.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::super::super::tests::{add_type, pday, user_with_legajo};
use super::balances_tests::{admin, errors};
use super::db::{recent_imports, run, Mode};
use super::types::SheetKind;
use crate::auth::Role;
use crate::leaves::hours::{self, ssr as bank};
use crate::tenant::DEMO_ORG_ID;

const HEADER: &str = "email;tipo;desde;hasta;horas;comentario\n";
const VALID_ONLY: Mode = Mode::Import { valid_only: true };

fn dmy(day: NaiveDate) -> String {
    format!("{}/{}/{}", day.day(), day.month(), day.year())
}

/// `(start, hours, bank minutes taken)` of `employee`'s approved
/// requests, by start.
async fn approved(
    pool: &sqlx::PgPool,
    employee: Uuid,
) -> Vec<(NaiveDate, Option<i32>, Option<i32>)> {
    sqlx::query_as(
        "SELECT start_date, hours, bank_minutes_consumed FROM leave_requests \
         WHERE employee_id = $1 AND status = 'approved' ORDER BY start_date",
    )
    .bind(employee)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn balance(pool: &sqlx::PgPool, employee: Uuid) -> i64 {
    let mut conn = pool.acquire().await.unwrap();
    bank::balance(&mut conn, DEMO_ORG_ID, employee)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn hours_types_take_their_hours_and_day_types_refuse_them(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let errand = add_type(&pool, DEMO_ORG_ID, "tramite", "Trámite", false).await;
    sqlx::query("UPDATE leave_types SET unit = 'hours' WHERE id = $1")
        .bind(errand)
        .execute(&pool)
        .await
        .unwrap();
    let day = |n| pday(3, n);
    let rows = [
        format!("ana@nexo.test;Trámite;{0};{0};6;Banco", day(2)),
        format!("ana@nexo.test;Trámite;{0};{0};;", day(3)),
        format!("ana@nexo.test;tramite;{0};{0};0;", day(4)),
        format!("ana@nexo.test;Trámite;{0};{0};1000;", day(5)),
        format!("ana@nexo.test;Trámite;{0};{0};6,5;", day(6)),
        format!("ana@nexo.test;Vacaciones;{0};{0};3;", day(9)),
    ];
    let sheet = format!("{HEADER}{}\n", rows.join("\n"));
    let expected = vec![
        (2, None),
        (3, Some(hours::HOURS_INVALID)),
        (4, Some(hours::HOURS_INVALID)),
        (5, Some(hours::HOURS_INVALID)),
        (6, Some(hours::HOURS_INVALID)),
        (7, Some(hours::HOURS_NOT_FOR_DAYS)),
    ];
    let preview = run(&pool, &admin, SheetKind::Absences, &sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&preview), expected);
    let change = format!("Trámite del {0} al {0} (6 h)", dmy(day(2)));
    assert_eq!(preview.rows[0].detail, change);
    assert!(
        approved(&pool, ana).await.is_empty(),
        "preview writes nothing"
    );

    let done = run(&pool, &admin, SheetKind::Absences, &sheet, VALID_ONLY)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(1));
    assert_eq!(approved(&pool, ana).await, vec![(day(2), Some(6), None)]);
    // The trail keeps the hours.
    let stored: Vec<Option<i32>> =
        sqlx::query_scalar("SELECT hours FROM leave_sheet_import_rows ORDER BY line")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(stored, [Some(6)]);
    let imports = recent_imports(&pool, &admin).await.unwrap();
    let line = &imports[0].rows[0].change;
    assert!(
        line.starts_with(&format!(
            "Trámite del {0} al {0}, 6 h (solicitud ",
            dmy(day(2))
        )),
        "{line}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_bank_type_needs_the_bank_on_and_takes_its_hours(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let beto = user_with_legajo(&pool, "beto@nexo.test", "Beto", Role::Employee).await;
    // The test catalog is the legacy one: the bank type comes back.
    let kind = add_type(
        &pool,
        DEMO_ORG_ID,
        hours::BANK_CODE,
        "Bolsa de horas",
        false,
    )
    .await;
    sqlx::query("UPDATE leave_types SET unit = 'hours' WHERE id = $1")
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap();
    let day = |n| pday(4, n);
    let one = format!("{HEADER}ana@nexo.test;bolsa_horas;{0};{0};6;\n", day(1));

    // Off: the type cannot be loaded.
    let off = run(&pool, &admin, SheetKind::Absences, &one, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&off), vec![(2, Some(hours::BANK_OFF))]);

    bank::set_enabled(&pool, &admin, true).await.unwrap();
    bank::add_extra(&pool, &admin, &ana.to_string(), "8", "Carga")
        .await
        .unwrap();
    let rows = [
        format!("ana@nexo.test;Bolsa de horas;{0};{0};6;", day(1)),
        // Only 2 h are left after the row above.
        format!("ana@nexo.test;bolsa_horas;{0};{0};3;", day(2)),
        // Beto has no bank yet.
        format!("beto@nexo.test;bolsa_horas;{0};{0};1;", day(1)),
        format!("ana@nexo.test;bolsa_horas;{0};{0};;", day(3)),
    ];
    let sheet = format!("{HEADER}{}\n", rows.join("\n"));
    let expected = vec![
        (2, None),
        (3, Some(hours::NO_HOURS)),
        (4, Some(hours::NO_HOURS)),
        (5, Some(hours::HOURS_INVALID)),
    ];
    let preview = run(&pool, &admin, SheetKind::Absences, &sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&preview), expected);
    assert_eq!(balance(&pool, ana).await, 8 * 60, "preview takes nothing");

    let done = run(&pool, &admin, SheetKind::Absences, &sheet, VALID_ONLY)
        .await
        .unwrap();
    assert_eq!(errors(&done), expected);
    assert_eq!(done.imported, Some(1));
    assert_eq!(balance(&pool, ana).await, 2 * 60);
    assert_eq!(balance(&pool, beto).await, 0);
    assert_eq!(
        approved(&pool, ana).await,
        vec![(day(1), Some(6), Some(6 * 60))]
    );
    assert!(approved(&pool, beto).await.is_empty());

    // The movements show the debit and still add up to the balance.
    let mut conn = pool.acquire().await.unwrap();
    let zone = crate::leaves::clock::time_zone_in(&mut conn, DEMO_ORG_ID)
        .await
        .unwrap();
    let ana_bank = bank::bank(&mut conn, DEMO_ORG_ID, ana, &zone)
        .await
        .unwrap();
    let minutes: Vec<i64> = ana_bank.movements.iter().map(|m| m.minutes).collect();
    assert_eq!(minutes.iter().sum::<i64>(), ana_bank.balance_minutes);
    assert!(minutes.contains(&(-6 * 60)), "{minutes:?}");
}

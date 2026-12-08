//! The national catalog of holidays and migration 0018 (S8 of
//! `odd/tasks/politicas-empresa.md`): the lists of L8, the SQL seed equal
//! to them, every company (existing or new) preloaded, and the table's
//! constraints.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::holidays::{national, national_note, HolidayKind, NATIONAL_YEARS, NOTE_2027};
use crate::tenant::DEMO_ORG_ID;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// `(name, kind)` of `day` in its year's catalog.
fn entry(day: NaiveDate) -> Option<(String, HolidayKind)> {
    national(day.year())?
        .into_iter()
        .find(|h| h.day == day)
        .map(|h| (h.name, h.kind))
}

/// Every catalog row as the table stores it, by date.
fn catalog_rows() -> Vec<(NaiveDate, String, String)> {
    NATIONAL_YEARS
        .iter()
        .flat_map(|&year| national(year).unwrap())
        .map(|h| (h.day, h.name, h.kind.code().to_owned()))
        .collect()
}

#[test]
fn the_catalog_has_the_lists_of_2026_and_2027() {
    let y2026 = national(2026).unwrap();
    let y2027 = national(2027).unwrap();
    assert_eq!(y2026.len(), 19);
    assert_eq!(y2027.len(), 17);
    let non_working = |list: &[super::holidays::Holiday]| {
        list.iter()
            .filter(|h| h.kind == HolidayKind::NonWorking)
            .map(|h| h.day)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        non_working(&y2026),
        [date(2026, 3, 23), date(2026, 7, 10), date(2026, 12, 7)],
        "the three tourist bridges of 2026"
    );
    assert_eq!(
        non_working(&y2027),
        [date(2027, 3, 25)],
        "only Holy Thursday: no bridge in 2027"
    );
    let holiday = HolidayKind::Holiday;
    for (day, name, kind) in [
        (
            date(2026, 6, 15),
            "Paso a la Inmortalidad del General Güemes (trasladado del 17/6)",
            holiday,
        ),
        (
            date(2026, 11, 23),
            "Día de la Soberanía Nacional (trasladado del 20/11)",
            holiday,
        ),
        (
            date(2026, 12, 7),
            "Puente turístico",
            HolidayKind::NonWorking,
        ),
        (date(2026, 5, 25), "Día de la Revolución de Mayo", holiday),
        (
            date(2027, 6, 21),
            "Paso a la Inmortalidad del General Güemes (trasladado del 17/6)",
            holiday,
        ),
        (
            date(2027, 8, 16),
            "Paso a la Inmortalidad del General San Martín (trasladado del 17/8)",
            holiday,
        ),
        (
            date(2027, 10, 11),
            "Día del Respeto a la Diversidad Cultural (trasladado del 12/10)",
            holiday,
        ),
        (date(2027, 11, 20), "Día de la Soberanía Nacional", holiday),
    ] {
        assert_eq!(entry(day), Some((name.to_owned(), kind)), "{day}");
    }
    // The statutory days that 2026 and 2027 move are not in the lists.
    for day in [
        date(2026, 6, 17),
        date(2026, 11, 20),
        date(2027, 6, 17),
        date(2027, 8, 17),
        date(2027, 10, 12),
    ] {
        assert_eq!(entry(day), None, "{day}");
    }
}

#[test]
fn every_day_falls_in_its_year_once_and_other_years_have_no_list() {
    for year in NATIONAL_YEARS {
        let list = national(year).unwrap();
        let mut days: Vec<NaiveDate> = list.iter().map(|h| h.day).collect();
        assert!(days.iter().all(|d| d.year() == year), "{year}");
        assert!(days.windows(2).all(|w| w[0] < w[1]), "{year}: by date");
        days.dedup();
        assert_eq!(days.len(), list.len(), "{year}: one per day");
        assert!(list
            .iter()
            .all(|h| (1..=80).contains(&h.name.chars().count())));
    }
    for year in [2025, 2028] {
        assert_eq!(national(year), None, "{year}");
        assert_eq!(national_note(year), None, "{year}");
    }
    assert_eq!(national_note(2026), None);
    assert_eq!(national_note(2027), Some(NOTE_2027));
    assert_eq!(
        NOTE_2027,
        "Lista según la ley. Todavía no se publicaron los puentes turísticos de 2027 y el \
         feriado del 20/11 puede trasladarse: revisala cuando salga el calendario oficial."
    );
}

async fn stored(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(NaiveDate, String, String)> {
    sqlx::query_as("SELECT day, name, kind FROM company_holidays WHERE tenant_id = $1 ORDER BY day")
        .bind(tenant)
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_sql_catalog_is_the_rust_catalog(pool: sqlx::PgPool) {
    let sql: Vec<(NaiveDate, String, String)> =
        sqlx::query_as("SELECT day, name, kind FROM nexo_national_holidays() ORDER BY day")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(sql, catalog_rows());
    // From scratch: the demo company has them.
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, catalog_rows());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_company_gets_the_national_holidays(pool: sqlx::PgPool) {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Nueva', 'nueva') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored(&pool, id).await, catalog_rows());
    assert_eq!(
        stored(&pool, DEMO_ORG_ID).await,
        catalog_rows(),
        "untouched"
    );
}

#[sqlx::test(migrations = false)]
async fn migration_0018_preloads_every_existing_company(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 17) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let latest = migrator.iter().find(|m| m.version == 18).expect("0018");
    sqlx::raw_sql(&latest.sql).execute(&pool).await.unwrap();
    for tenant in [DEMO_ORG_ID, other] {
        assert_eq!(stored(&pool, tenant).await, catalog_rows(), "{tenant}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_table_refuses_a_second_entry_a_bad_kind_and_a_bad_name(pool: sqlx::PgPool) {
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let insert = |tenant: Uuid, day: NaiveDate, name: String, kind: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2, $3, $4)",
            )
            .bind(tenant)
            .bind(day)
            .bind(name)
            .bind(kind)
            .execute(&pool)
            .await
        }
    };
    let taken = date(2026, 5, 25);
    let free = date(2026, 5, 26);
    for (tenant, day, name, kind) in [
        (DEMO_ORG_ID, taken, "Otro".to_owned(), "holiday"),
        (DEMO_ORG_ID, free, "Día".to_owned(), "fiesta"),
        (DEMO_ORG_ID, free, "   ".to_owned(), "holiday"),
        (DEMO_ORG_ID, free, "x".repeat(81), "holiday"),
    ] {
        let refused = insert(tenant, day, name.clone(), kind).await;
        assert!(refused.is_err(), "{day} {name:?} {kind}");
    }
    // A day is per company; 80 characters fit.
    insert(DEMO_ORG_ID, free, "x".repeat(80), "non_working")
        .await
        .unwrap();
    sqlx::query("DELETE FROM company_holidays WHERE tenant_id = $1 AND day = $2")
        .bind(other)
        .bind(taken)
        .execute(&pool)
        .await
        .unwrap();
    insert(other, taken, "Propio".to_owned(), "holiday")
        .await
        .unwrap();
}

/// `ssr::between` (what the absence calendars read): the tenant's own
/// holidays from `from` to `to`, both included, by date, with their kind.
#[sqlx::test(migrations = "./migrations")]
async fn between_reads_one_tenants_holidays_in_a_closed_range_by_date(pool: sqlx::PgPool) {
    use super::holidays::{ssr::between, Holiday};

    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    // 2030 has no national list: only these rows. Inserted out of order.
    for (tenant, day, name, kind) in [
        (DEMO_ORG_ID, date(2030, 3, 20), "Veinte", "holiday"),
        (DEMO_ORG_ID, date(2030, 3, 1), "Uno", "non_working"),
        (DEMO_ORG_ID, date(2030, 3, 10), "Diez", "holiday"),
        (other, date(2030, 3, 5), "Ajeno cinco", "holiday"),
        (other, date(2030, 3, 10), "Ajeno diez", "non_working"),
    ] {
        sqlx::query(
            "INSERT INTO company_holidays (tenant_id, day, name, kind) VALUES ($1, $2, $3, $4)",
        )
        .bind(tenant)
        .bind(day)
        .bind(name)
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap();
    }
    let holiday = |day: NaiveDate, name: &str, kind: HolidayKind| Holiday {
        day,
        name: name.to_owned(),
        kind,
    };
    let (uno, diez, veinte) = (
        holiday(date(2030, 3, 1), "Uno", HolidayKind::NonWorking),
        holiday(date(2030, 3, 10), "Diez", HolidayKind::Holiday),
        holiday(date(2030, 3, 20), "Veinte", HolidayKind::Holiday),
    );
    let read = |tenant: Uuid, from: NaiveDate, to: NaiveDate| {
        let pool = pool.clone();
        async move {
            let mut conn = pool.acquire().await.unwrap();
            between(&mut conn, tenant, from, to).await.unwrap()
        }
    };

    // Both ends included, by date, whatever the insertion order.
    assert_eq!(
        read(DEMO_ORG_ID, date(2030, 3, 1), date(2030, 3, 20)).await,
        vec![uno.clone(), diez.clone(), veinte.clone()]
    );
    assert_eq!(
        read(DEMO_ORG_ID, date(2030, 3, 10), date(2030, 3, 10)).await,
        vec![diez.clone()]
    );
    // Just inside the ends: the ends are left out.
    assert_eq!(
        read(DEMO_ORG_ID, date(2030, 3, 2), date(2030, 3, 19)).await,
        vec![diez.clone()]
    );
    assert_eq!(
        read(DEMO_ORG_ID, date(2030, 3, 21), date(2030, 12, 31)).await,
        Vec::<Holiday>::new()
    );
    // Each tenant reads only its own.
    assert_eq!(
        read(other, date(2030, 3, 1), date(2030, 3, 20)).await,
        vec![
            holiday(date(2030, 3, 5), "Ajeno cinco", HolidayKind::Holiday),
            holiday(date(2030, 3, 10), "Ajeno diez", HolidayKind::NonWorking),
        ]
    );
    assert_eq!(
        read(Uuid::new_v4(), date(2030, 1, 1), date(2030, 12, 31)).await,
        Vec::<Holiday>::new()
    );
}

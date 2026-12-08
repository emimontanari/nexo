//! The company's clock (S1–S4 of `odd/tasks/zona-horaria-empresa.md`):
//! "today" and the dates shown from stored instants are days in the
//! company's zone, pinned at 2026-12-08T01:30:00Z (22:30 of Dec 7 in
//! Buenos Aires) instead of the real clock.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use uuid::Uuid;

use super::balance_tests::{admin_in, date, org_with, person, person_in, request, status};
use super::clock::{self, Lookup, ZoneCache, DEFAULT_TIME_ZONE, UNKNOWN_ZONE_TTL};
use super::offboarding::FutureLeave;
use super::policy::CarryOver;
use super::warnings::{LeaveWarning, WarningRules};
use super::{policy, ssr};
use crate::employees::ssr as legajo;
use crate::tenant::DEMO_ORG_ID;
use crate::vacaciones::detail::ssr::detail;

/// Today in the demo company, for test helpers that cannot wait on the
/// database: Buenos Aires is UTC−3 all year (no daylight saving since
/// 2009). [`the_test_today_is_the_demo_company_today`] keeps it honest.
pub(crate) fn demo_today() -> NaiveDate {
    let buenos_aires = FixedOffset::west_opt(3 * 3600).unwrap();
    Utc::now().with_timezone(&buenos_aires).date_naive()
}

/// 22:30 of Dec 7 in Buenos Aires, already Dec 8 in UTC.
const LATE: &str = "2026-12-08T01:30:00Z";

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// Puts `tenant` in `zone`, as a direct write would (no screen yet).
async fn in_zone(pool: &sqlx::PgPool, tenant: Uuid, zone: &str) {
    sqlx::query("UPDATE organizations SET time_zone = $2 WHERE id = $1")
        .bind(tenant)
        .bind(zone)
        .execute(pool)
        .await
        .unwrap();
}

/// A company that keeps UTC.
async fn utc_company(pool: &sqlx::PgPool, slug: &str) -> Uuid {
    let tenant = org_with(pool, slug, CarryOver::None).await;
    in_zone(pool, tenant, "UTC").await;
    tenant
}

/// Stores `moment` as the instant request `id` was made.
async fn requested_at(pool: &sqlx::PgPool, id: Uuid, moment: &str) {
    sqlx::query("UPDATE leave_requests SET created_at = $2::timestamptz WHERE id = $1")
        .bind(id)
        .bind(moment)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn today_is_the_day_in_the_company_zone(pool: sqlx::PgPool) {
    let utc = utc_company(&pool, "utc-co").await;
    assert_eq!(
        clock::time_zone(&pool, DEMO_ORG_ID).await.unwrap(),
        DEFAULT_TIME_ZONE
    );
    assert_eq!(clock::time_zone(&pool, utc).await.unwrap(), "UTC");
    let demo = clock::today_at(&pool, DEMO_ORG_ID, at(LATE)).await.unwrap();
    let other = clock::today_at(&pool, utc, at(LATE)).await.unwrap();
    assert_eq!((demo, other), (date(2026, 12, 7), date(2026, 12, 8)));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unknown_zone_falls_back_to_the_default(pool: sqlx::PgPool) {
    for stored in ["Mars/Olympus", "", "ART"] {
        in_zone(&pool, DEMO_ORG_ID, stored).await;
        assert_eq!(
            clock::time_zone(&pool, DEMO_ORG_ID).await.unwrap(),
            DEFAULT_TIME_ZONE,
            "{stored:?}"
        );
        let today = clock::today_at(&pool, DEMO_ORG_ID, at(LATE)).await;
        assert_eq!(today.unwrap(), date(2026, 12, 7), "{stored:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_test_today_is_the_demo_company_today(pool: sqlx::PgPool) {
    let before = demo_today();
    let server = clock::today(&pool, DEMO_ORG_ID).await.unwrap();
    let after = demo_today();
    assert!(server == before || server == after, "{server} {before}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_period_in_force_turns_at_local_midnight(pool: sqlx::PgPool) {
    let utc = utc_company(&pool, "utc-co").await;
    // 22:00 of Sep 30 in Buenos Aires: still the previous period there.
    let moment = at("2026-10-01T01:00:00Z");
    let demo = clock::current_period_at(&pool, DEMO_ORG_ID, moment).await;
    let other = clock::current_period_at(&pool, utc, moment).await;
    assert_eq!((demo.unwrap(), other.unwrap()), (2025, 2026));
}

#[sqlx::test(migrations = "./migrations")]
async fn requested_on_is_the_day_in_the_company_zone(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@zona.dev", date(2015, 1, 5)).await;
    let id = request(
        &pool,
        ana,
        (date(2026, 12, 16), date(2026, 12, 20)),
        "pending",
    )
    .await;
    requested_at(&pool, id, LATE).await;

    let own = ssr::list_own(&pool, DEMO_ORG_ID, ana).await.unwrap();
    assert_eq!(own[0].requested_on, date(2026, 12, 7));
    let shown = detail(&pool, &admin, &id.to_string()).await.unwrap();
    assert_eq!(shown.requested_on, date(2026, 12, 7));
    let rows = crate::vacaciones::team::ssr::requests(&pool, &admin)
        .await
        .unwrap();
    let csv = crate::vacaciones::team::csv(&rows);
    assert!(csv.contains(",Pendiente,2026-12-07,2026-12-16,"), "{csv}");

    // The same instant is already the 8th for a company in UTC.
    let utc = utc_company(&pool, "utc-co").await;
    let bob = person_in(&pool, utc, "bob@zona.dev", date(2015, 1, 5)).await;
    let other = super::balance_tests::request_in(
        &pool,
        utc,
        bob,
        (date(2026, 12, 16), date(2026, 12, 16)),
        "pending",
    )
    .await;
    requested_at(&pool, other, LATE).await;
    let theirs = ssr::list_own(&pool, utc, bob).await.unwrap();
    assert_eq!(theirs[0].requested_on, date(2026, 12, 8));
}

#[sqlx::test(migrations = "./migrations")]
async fn cancelled_on_is_the_day_in_the_company_zone(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@zona.dev", date(2015, 1, 5)).await;
    let id = request(
        &pool,
        ana,
        (date(2026, 12, 16), date(2026, 12, 20)),
        "cancelled",
    )
    .await;
    sqlx::query(
        "UPDATE leave_requests SET cancelled_by = $2, cancelled_at = $3::timestamptz \
         WHERE id = $1",
    )
    .bind(id)
    .bind(admin.id)
    .bind(LATE)
    .execute(&pool)
    .await
    .unwrap();
    let shown = detail(&pool, &admin, &id.to_string()).await.unwrap();
    assert_eq!(shown.cancellation.unwrap().on, date(2026, 12, 7));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_notice_counts_local_days(pool: sqlx::PgPool) {
    // L2 of the spec: asked at 22:30 of Dec 7 for Dec 16 is 9 days of
    // notice, not the 8 of the UTC day.
    let notice = LeaveWarning::ShortNotice { days: 9, usual: 30 };
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@zona.dev", date(2015, 1, 5)).await;
    let id = request(
        &pool,
        ana,
        (date(2026, 12, 16), date(2026, 12, 20)),
        "pending",
    )
    .await;
    requested_at(&pool, id, LATE).await;
    let shown = detail(&pool, &admin, &id.to_string()).await.unwrap();
    assert!(shown.warnings.contains(&notice), "{:?}", shown.warnings);

    // The drawer: the date the server sends for "today".
    let rules = WarningRules {
        advice: policy::LeavePolicy::default().advice,
        today: clock::today_at(&pool, DEMO_ORG_ID, at(LATE)).await.unwrap(),
        blocked: Vec::new(),
    };
    let warned = rules.for_dates("2026-12-16", "2026-12-20", true);
    assert!(warned.contains(&notice), "{warned:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn deactivation_cancels_what_starts_after_the_local_today(pool: sqlx::PgPool) {
    let admin = admin_in(&pool, DEMO_ORG_ID).await;
    let ana = person(&pool, "ana@zona.dev", date(2015, 1, 5)).await;
    let started = request(
        &pool,
        ana,
        (date(2026, 12, 7), date(2026, 12, 7)),
        "pending",
    )
    .await;
    let future = request(
        &pool,
        ana,
        (date(2026, 12, 8), date(2026, 12, 8)),
        "pending",
    )
    .await;
    let today = clock::today_at(&pool, DEMO_ORG_ID, at(LATE)).await.unwrap();
    assert_eq!(today, date(2026, 12, 7));

    let count = legajo::future_leave(&pool, &admin, ana, today).await;
    let expected = FutureLeave {
        pending: 1,
        approved: 0,
    };
    assert_eq!(count.unwrap(), expected);
    let cancelled = legajo::deactivate(&pool, &admin, ana, today).await;
    assert_eq!(cancelled.unwrap(), 1);
    assert_eq!(status(&pool, started).await, "pending");
    assert_eq!(status(&pool, future).await, "cancelled");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_company_first_period_is_its_local_day(pool: sqlx::PgPool) {
    // Joined at 22:00 of Sep 30 in Buenos Aires: its first period is
    // 2025, where the opening balance enters (CarryOver::None keeps it
    // in that period only).
    let tenant = org_with(&pool, "since-co", CarryOver::None).await;
    let ana = person_in(&pool, tenant, "ana@zona.dev", date(2015, 1, 5)).await;
    sqlx::query("UPDATE organizations SET created_at = '2026-10-01T01:00:00Z' WHERE id = $1")
        .bind(tenant)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE employees SET opening_leave_days = 5 WHERE id = $1")
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
    let carried = |period| {
        let pool = pool.clone();
        async move {
            ssr::summary(&pool, tenant, ana, period)
                .await
                .unwrap()
                .carried_days
        }
    };
    assert_eq!((carried(2025).await, carried(2026).await), (5, 0));
    in_zone(&pool, tenant, "UTC").await;
    assert_eq!((carried(2025).await, carried(2026).await), (0, 5));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_database_gives_every_company_the_default_zone(pool: sqlx::PgPool) {
    let other = org_with(&pool, "new-co", CarryOver::None).await;
    let zones: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, time_zone FROM organizations ORDER BY id = $1")
            .bind(other)
            .fetch_all(&pool)
            .await
            .unwrap();
    let default = DEFAULT_TIME_ZONE.to_owned();
    assert_eq!(zones, [(DEMO_ORG_ID, default.clone()), (other, default)]);
}

#[sqlx::test(migrations = false)]
async fn migration_0015_gives_the_companies_of_a_database_at_0014_the_default(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 14) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    sqlx::query("INSERT INTO organizations (name, slug) VALUES ('Vieja', 'vieja')")
        .execute(&pool)
        .await
        .unwrap();
    let before: Vec<(Uuid, String, DateTime<Utc>)> =
        sqlx::query_as("SELECT id, slug, created_at FROM organizations ORDER BY slug")
            .fetch_all(&pool)
            .await
            .unwrap();

    let m15 = migrator.iter().find(|m| m.version == 15).expect("0015");
    sqlx::raw_sql(&m15.sql).execute(&pool).await.unwrap();

    let after: Vec<(Uuid, String, DateTime<Utc>, String)> =
        sqlx::query_as("SELECT id, slug, created_at, time_zone FROM organizations ORDER BY slug")
            .fetch_all(&pool)
            .await
            .unwrap();
    let expected: Vec<_> = before
        .into_iter()
        .map(|(id, slug, created)| (id, slug, created, DEFAULT_TIME_ZONE.to_owned()))
        .collect();
    assert_eq!(after, expected);
}

/// Runs [`clock::lookup_at`] on `cache` at `now`, checking `zone` against
/// `pg_timezone_names` in `pool` and counting the checks in `checks`.
async fn counted_lookup(
    pool: &sqlx::PgPool,
    cache: &Mutex<ZoneCache>,
    zone: &str,
    now: Instant,
    checks: &AtomicUsize,
) -> Lookup {
    clock::lookup_at(cache, zone, now, || async {
        checks.fetch_add(1, Ordering::SeqCst);
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1)")
                .bind(zone)
                .fetch_one(pool)
                .await?;
        Ok(known)
    })
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unknown_zone_is_checked_once_per_window(pool: sqlx::PgPool) {
    let cache = Mutex::new(ZoneCache::default());
    let checks = AtomicUsize::new(0);
    let start = Instant::now();
    let first = counted_lookup(&pool, &cache, "Mars/Olympus", start, &checks).await;
    let later = start + Duration::from_secs(1);
    let second = counted_lookup(&pool, &cache, "Mars/Olympus", later, &checks).await;
    assert_eq!((first, second), (Lookup::Unknown, Lookup::StillUnknown));
    assert_eq!(checks.load(Ordering::SeqCst), 1);

    let edge = start + UNKNOWN_ZONE_TTL - Duration::from_millis(1);
    let inside = counted_lookup(&pool, &cache, "Mars/Olympus", edge, &checks).await;
    assert_eq!(
        (inside, checks.load(Ordering::SeqCst)),
        (Lookup::StillUnknown, 1)
    );

    let after = start + UNKNOWN_ZONE_TTL;
    let again = counted_lookup(&pool, &cache, "Mars/Olympus", after, &checks).await;
    assert_eq!((again, checks.load(Ordering::SeqCst)), (Lookup::Unknown, 2));
    let next = after + Duration::from_secs(1);
    let quiet = counted_lookup(&pool, &cache, "Mars/Olympus", next, &checks).await;
    assert_eq!(
        (quiet, checks.load(Ordering::SeqCst)),
        (Lookup::StillUnknown, 2)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_known_zone_is_checked_once(pool: sqlx::PgPool) {
    let cache = Mutex::new(ZoneCache::default());
    let checks = AtomicUsize::new(0);
    let start = Instant::now();
    for later in [0, 1, 3600] {
        let now = start + Duration::from_secs(later);
        let found = counted_lookup(&pool, &cache, "UTC", now, &checks).await;
        assert_eq!(found, Lookup::Known, "{later}");
    }
    assert_eq!(checks.load(Ordering::SeqCst), 1);
    // An unknown name remembered alongside does not touch the known one.
    let unknown = counted_lookup(&pool, &cache, "Mars/Olympus", start, &checks).await;
    let known = counted_lookup(&pool, &cache, "UTC", start, &checks).await;
    assert_eq!((unknown, known), (Lookup::Unknown, Lookup::Known));
    assert_eq!(checks.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_zone_that_becomes_known_is_accepted_after_the_window() {
    let cache = Mutex::new(ZoneCache::default());
    let start = Instant::now();
    let answer = |known: bool| move || async move { Ok(known) };
    let first = clock::lookup_at(&cache, "America/Nueva", start, answer(false)).await;
    let inside = start + UNKNOWN_ZONE_TTL / 2;
    let within = clock::lookup_at(&cache, "America/Nueva", inside, answer(true)).await;
    let after = start + UNKNOWN_ZONE_TTL;
    let fixed = clock::lookup_at(&cache, "America/Nueva", after, answer(true)).await;
    let then = clock::lookup_at(&cache, "America/Nueva", after, answer(false)).await;
    assert_eq!(
        (
            first.unwrap(),
            within.unwrap(),
            fixed.unwrap(),
            then.unwrap()
        ),
        (
            Lookup::Unknown,
            Lookup::StillUnknown,
            Lookup::Known,
            Lookup::Known
        )
    );
}

#[tokio::test]
async fn a_poisoned_zone_cache_still_answers() {
    let cache = Mutex::new(ZoneCache::default());
    let start = Instant::now();
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = cache.lock().unwrap();
        panic!("poison the cache");
    }));
    assert!(cache.is_poisoned());
    let answer = |known: bool| move || async move { Ok(known) };
    let first = clock::lookup_at(&cache, "Mars/Olympus", start, answer(false)).await;
    let second = clock::lookup_at(&cache, "Mars/Olympus", start, answer(true)).await;
    assert_eq!(
        (first.unwrap(), second.unwrap()),
        (Lookup::Unknown, Lookup::StillUnknown)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_corrected_zone_is_read_at_once(pool: sqlx::PgPool) {
    in_zone(&pool, DEMO_ORG_ID, "Mars/Olympus").await;
    let wrong = clock::time_zone(&pool, DEMO_ORG_ID).await.unwrap();
    let still = clock::time_zone(&pool, DEMO_ORG_ID).await.unwrap();
    in_zone(&pool, DEMO_ORG_ID, "UTC").await;
    let fixed = clock::time_zone(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(
        (wrong.as_str(), still.as_str(), fixed.as_str()),
        (DEFAULT_TIME_ZONE, DEFAULT_TIME_ZONE, "UTC")
    );
}

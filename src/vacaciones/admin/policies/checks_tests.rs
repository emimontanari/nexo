//! The server checks every value of the policy (S3, S4 of
//! `odd/tasks/politicas-empresa.md`): closed levels and rules, the bounds
//! of each number, real window days and known zones; a refused save
//! writes nothing. A new zone takes effect at once.

use chrono::{DateTime, NaiveDate, Utc};

use super::db::load;
use super::save::{save_balance, save_rules, save_zone};
use super::store_tests::{admin, law_input, said, snapshot};
use super::types::{
    RequestRulesInput, MIN_STRETCH_INVALID, NOTICE_INVALID, OPTION_INVALID, WINDOW_INVALID,
    ZONE_INVALID,
};
use crate::tenant::DEMO_ORG_ID;

/// The law's rules with one change.
fn with(change: impl FnOnce(&mut RequestRulesInput)) -> RequestRulesInput {
    let mut input = law_input();
    change(&mut input);
    input
}

#[sqlx::test(migrations = "./migrations")]
async fn the_server_checks_every_value(pool: sqlx::PgPool) {
    let ada = admin(&pool).await;
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let refused: Vec<(RequestRulesInput, &str)> = vec![
        (
            with(|i| i.min_stretch_days = "0".into()),
            MIN_STRETCH_INVALID,
        ),
        (
            with(|i| i.min_stretch_days = "36".into()),
            MIN_STRETCH_INVALID,
        ),
        (
            with(|i| i.min_stretch_days = "siete".into()),
            MIN_STRETCH_INVALID,
        ),
        (with(|i| i.notice_days = "-1".into()), NOTICE_INVALID),
        (with(|i| i.notice_days = "366".into()), NOTICE_INVALID),
        (with(|i| i.window_to_day = "31".into()), WINDOW_INVALID),
        (
            with(|i| {
                i.window_from_month = "2".into();
                i.window_from_day = "30".into();
            }),
            WINDOW_INVALID,
        ),
        (with(|i| i.window_from_month = "13".into()), WINDOW_INVALID),
        (with(|i| i.window_to_day = "0".into()), WINDOW_INVALID),
        (with(|i| i.window_to_month = "".into()), WINDOW_INVALID),
        (with(|i| i.monday = "maybe".into()), OPTION_INVALID),
        (with(|i| i.min_stretch = "".into()), OPTION_INVALID),
        (with(|i| i.window = "Block".into()), OPTION_INVALID),
        (with(|i| i.notice = "on".into()), OPTION_INVALID),
    ];
    for (input, expected) in refused {
        assert_eq!(
            said(save_rules(&pool, &ada, &input).await),
            expected,
            "{input:?}"
        );
    }
    for (carry, first) in [("most", "proportional"), ("all", "half"), ("", "")] {
        assert_eq!(
            said(save_balance(&pool, &ada, carry, first).await),
            OPTION_INVALID
        );
    }
    for zone in [
        "Mars/Olympus",
        "UTC",
        "EST",
        "posix/America/Bogota",
        "Etc/GMT+3",
        "",
    ] {
        assert_eq!(
            said(save_zone(&pool, &ada, zone).await),
            ZONE_INVALID,
            "{zone}"
        );
    }
    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        before,
        "nothing written"
    );

    // The bounds themselves are fine, and 29 Feb exists.
    let edges = with(|i| {
        i.min_stretch_days = "35".into();
        i.notice_days = "365".into();
        i.window_from_month = "2".into();
        i.window_from_day = "29".into();
    });
    assert_eq!(said(save_rules(&pool, &ada, &edges).await), "ok");
    let low = RequestRulesInput {
        min_stretch_days: "1".into(),
        notice_days: "0".into(),
        ..edges
    };
    assert_eq!(said(save_rules(&pool, &ada, &low).await), "ok");
    assert_eq!(load(&pool, DEMO_ORG_ID).await.unwrap().rules, low);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_time_zone_takes_effect_at_once(pool: sqlx::PgPool) {
    let ada = admin(&pool).await;
    // 22:30 of Dec 7 in Buenos Aires is 10:30 of Dec 8 in Tokyo.
    let at: DateTime<Utc> = "2026-12-08T01:30:00Z".parse().unwrap();
    let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
    let today = || crate::leaves::clock::today_at(&pool, DEMO_ORG_ID, at);
    assert_eq!(today().await.unwrap(), day(7));
    let page = load(&pool, DEMO_ORG_ID).await.unwrap();
    let first = |zones: &[String]| zones.first().cloned().unwrap_or_default();
    assert_eq!(first(&page.zones), "America/Argentina/Buenos_Aires");
    assert!(page.zones.iter().any(|z| z == "Asia/Tokyo"));
    let regional =
        |z: &String| z.contains('/') && !z.starts_with("posix/") && !z.starts_with("Etc/");
    assert!(page.zones.iter().all(regional));

    assert_eq!(said(save_zone(&pool, &ada, "Asia/Tokyo").await), "ok");
    assert_eq!(today().await.unwrap(), day(8));
    let page = load(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(page.time_zone, "Asia/Tokyo");
    assert_eq!(first(&page.zones), "Asia/Tokyo");
    assert_eq!(page.zones.iter().filter(|z| *z == "Asia/Tokyo").count(), 1);
}

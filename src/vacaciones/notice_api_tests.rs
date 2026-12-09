//! S7 of `odd/tasks/vacaciones-cierre.md`, the notifications' server fns
//! over HTTP: each user only lists, counts and marks their own (another
//! user's or company's id is a silent no-op), unread first then newest, at
//! most 30, dated in the company's zone; and the bell of the top bar, for
//! every role, with and without unread ones.

use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::{auth, team};
use super::tests::{app, login, org_b, page, post, PASSWORD};
use crate::notifications::{
    store, MarkAllNotificationsRead, MarkNotificationRead, MyNotifications, Notification,
    UnreadNotificationCount,
};
use crate::test_support::{attr, nesting_violations, open_tags, top_bar};

/// Writes a notification for `user` of `tenant` titled `title`, created
/// at `at` (an SQL timestamp), unread or read.
async fn seed(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    user: Uuid,
    title: &str,
    at: &str,
    read: bool,
) -> Uuid {
    let mut conn = pool.acquire().await.unwrap();
    assert!(store::notify(
        &mut conn,
        tenant,
        user,
        "test.kind",
        title,
        "Cuerpo",
        "/panel"
    )
    .await
    .unwrap());
    sqlx::query_scalar(
        "UPDATE notifications SET created_at = $1::timestamptz, \
             read_at = CASE WHEN $2 THEN now() END \
         WHERE id = (SELECT id FROM notifications ORDER BY seq DESC LIMIT 1) RETURNING id",
    )
    .bind(at)
    .bind(read)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn list(app: &axum::Router, session: &str) -> Vec<Notification> {
    let (status, _, body) = post(app, MyNotifications::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    leptos::serde_json::from_str(&body).unwrap()
}

async fn count(app: &axum::Router, session: &str) -> i64 {
    let (status, _, body) = post(app, UnreadNotificationCount::PATH, "", Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    leptos::serde_json::from_str(&body).unwrap()
}

async fn mark(app: &axum::Router, session: &str, id: &str) {
    let body = format!("id={id}");
    let (status, _, text) = post(app, MarkNotificationRead::PATH, &body, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
}

fn titles(items: &[Notification]) -> Vec<(&str, bool)> {
    items.iter().map(|n| (n.title.as_str(), n.unread)).collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn each_user_only_reads_counts_and_marks_their_own(pool: sqlx::PgPool) {
    team(&pool).await;
    let tenant = crate::tenant::DEMO_ORG_ID;
    let rita = auth(&pool, "rita@nexo.test").await;
    let raul = auth(&pool, "raul@nexo.test").await;
    let first = seed(
        &pool,
        tenant,
        rita.id,
        "Uno",
        "2024-12-08 17:30:00+00",
        false,
    )
    .await;
    seed(
        &pool,
        tenant,
        rita.id,
        "Dos",
        "2024-12-09 12:00:00+00",
        false,
    )
    .await;
    let theirs = seed(
        &pool,
        tenant,
        raul.id,
        "De Raúl",
        "2024-12-09 12:00:00+00",
        false,
    )
    .await;
    // A user of another company cannot be a recipient here.
    let (org, _, _) = org_b(&pool).await;
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    let bruno: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'bruno@orgb.test', $2, 'admin') RETURNING id",
    )
    .bind(org)
    .bind(&hash)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    assert!(
        !store::notify(&mut conn, tenant, bruno, "k", "t", "b", "/panel")
            .await
            .unwrap()
    );
    assert!(
        store::notify(&mut conn, tenant, rita.id, "k", "t", "b", "//x.test")
            .await
            .is_err()
    );
    drop(conn);

    let app = app(pool.clone());
    let (rita_s, raul_s) = (
        login(&app, "rita@nexo.test").await,
        login(&app, "raul@nexo.test").await,
    );
    let bruno_s = login(&app, "bruno@orgb.test").await;
    let mine = list(&app, &rita_s).await;
    assert_eq!(titles(&mine), [("Dos", true), ("Uno", true)]);
    // Dated in the company's zone: 17:30 UTC is 14:30 in Buenos Aires.
    assert_eq!(mine[1].when, "8 dic 2024");
    assert_eq!(
        (mine[1].link.as_str(), mine[1].body.as_str()),
        ("/panel", "Cuerpo")
    );
    assert_eq!(count(&app, &rita_s).await, 2);
    assert_eq!(titles(&list(&app, &raul_s).await), [("De Raúl", true)]);
    assert_eq!(
        (list(&app, &bruno_s).await, count(&app, &bruno_s).await),
        (vec![], 0)
    );

    // Raúl and Bruno marking Rita's: nothing happens, nothing is said.
    for session in [&raul_s, &bruno_s] {
        mark(&app, session, &first.to_string()).await;
        mark(&app, session, "no-es-un-id").await;
        mark(&app, session, &Uuid::new_v4().to_string()).await;
    }
    let (status, _, _) = post(&app, MarkAllNotificationsRead::PATH, "", Some(&bruno_s)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(count(&app, &rita_s).await, 2);
    assert_eq!(count(&app, &raul_s).await, 1);

    // Rita marks one, then all; Raúl's stays unread.
    mark(&app, &rita_s, &first.to_string()).await;
    assert_eq!(count(&app, &rita_s).await, 1);
    assert_eq!(
        titles(&list(&app, &rita_s).await),
        [("Dos", true), ("Uno", false)]
    );
    let (status, _, _) = post(&app, MarkAllNotificationsRead::PATH, "", Some(&rita_s)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(count(&app, &rita_s).await, 0);
    assert_eq!(count(&app, &raul_s).await, 1);
    mark(&app, &raul_s, &theirs.to_string()).await;
    assert_eq!(count(&app, &raul_s).await, 0);

    // Signed out: nothing.
    for path in [
        MyNotifications::PATH,
        UnreadNotificationCount::PATH,
        MarkAllNotificationsRead::PATH,
    ] {
        let (status, _, _) = post(&app, path, "", None).await;
        assert_ne!(status, StatusCode::OK, "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_list_has_the_unread_first_then_the_newest_up_to_30(pool: sqlx::PgPool) {
    team(&pool).await;
    let tenant = crate::tenant::DEMO_ORG_ID;
    let rita = auth(&pool, "rita@nexo.test").await;
    // N1..N35, an hour apart: the odd ones read (18), the even unread (17).
    let start = chrono::NaiveDate::from_ymd_opt(2024, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    for n in 1..=35u32 {
        let at = format!("{}+00", start + chrono::Duration::hours(n.into()));
        seed(&pool, tenant, rita.id, &format!("N{n}"), &at, n % 2 == 1).await;
    }
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;
    let items = list(&app, &session).await;
    assert_eq!(items.len(), 30);
    let unread: Vec<&Notification> = items.iter().take_while(|n| n.unread).collect();
    assert_eq!(unread.len(), 17);
    assert_eq!(count(&app, &session).await, 17);
    assert!(
        items[unread.len()..].iter().all(|n| !n.unread),
        "unread first"
    );
    let number = |n: &Notification| n.title[1..].parse::<u32>().unwrap();
    for part in [&items[..unread.len()], &items[unread.len()..]] {
        let numbers: Vec<u32> = part.iter().map(number).collect();
        let mut newest_first = numbers.clone();
        newest_first.sort_by(|a, b| b.cmp(a));
        assert_eq!(numbers, newest_first, "newest first");
    }
    assert_eq!(items.first().map(number), Some(34));
    assert_eq!(items.get(17).map(number), Some(35));
    // The 5 left out are the oldest read ones (N1..N9).
    assert_eq!(items.last().map(number), Some(11));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_bell_is_in_every_top_bar_with_its_unread_count(pool: sqlx::PgPool) {
    team(&pool).await;
    let tenant = crate::tenant::DEMO_ORG_ID;
    let app = app(pool.clone());
    let pages = [
        ("admin@nexo.test", "/admin"),
        ("admin@nexo.test", "/panel"),
        ("lidia@nexo.test", "/panel/aprobaciones"),
        ("rita@nexo.test", "/panel/vacaciones"),
    ];
    for unread in [0usize, 3] {
        for (email, path) in pages {
            let user = auth(&pool, email).await;
            sqlx::query("DELETE FROM notifications")
                .execute(&pool)
                .await
                .unwrap();
            for n in 0..unread {
                seed(
                    &pool,
                    tenant,
                    user.id,
                    &format!("A{n}"),
                    "2024-03-01 12:00:00+00",
                    false,
                )
                .await;
            }
            seed(
                &pool,
                tenant,
                user.id,
                "Leído",
                "2024-03-01 12:00:00+00",
                true,
            )
            .await;
            let session = login(&app, email).await;
            let (status, body) = page(&app, path, &session).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
            let bar = top_bar(&body);
            let bell = open_tags(bar, r#"data-notifications="bell""#);
            assert_eq!(bell.len(), 1, "{email} {path}: {bar}");
            assert_eq!(attr(bell[0], "aria-haspopup"), Some("dialog"));
            assert_eq!(attr(bell[0], "title"), Some("Avisos"));
            let name = crate::notifications::bell_label(unread as i64);
            assert!(
                body.contains(&format!(">{name}</span>")),
                "{email} {path}: {name}"
            );
            let badge = open_tags(&body, r#"data-notifications="count""#);
            assert_eq!(badge.len(), usize::from(unread > 0), "{email} {path}");
            if unread > 0 {
                assert!(body.contains(&format!(
                    "{}>{unread}</span>",
                    badge[0].trim_end_matches('>')
                )));
            }
            // The panel is closed: not rendered.
            assert!(!body.contains(r#"id="avisos""#), "{path}");
        }
    }
}

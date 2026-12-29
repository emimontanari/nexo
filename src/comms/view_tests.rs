//! Viewing a publication (T9 of `odd/tasks/muro-interaccion.md`; S4 and
//! S12) where HTTP does not reach: whoever stops being active halfway, two
//! people viewing one at once, and one deleted while somebody views it. The
//! rest, through HTTP, in `crate::router`'s `wall_view_http`.

use std::time::Duration;

use uuid::Uuid;

use super::delete_tests::Fixture;
use super::*;
use crate::permissions::ssr::resolve;
use crate::permissions::tests::Situation;

/// Who viewed `post`, as stored.
async fn viewers(pool: &sqlx::PgPool, post: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT employee_id FROM post_views WHERE post_id = $1 ORDER BY seq")
        .bind(post)
        .fetch_all(pool)
        .await
        .unwrap()
}

/// A legajo closed after the session was read: nothing is written, and
/// nothing is said.
#[sqlx::test]
async fn a_legajo_closed_halfway_views_nothing(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", false).await;
    let before = viewers(&pool, post).await;
    let user = &f.w.get(Situation::Leader).user;
    let grants = resolve(&pool, user).await.unwrap();
    let person = user.employee_id.unwrap();
    for (status, expected) in [
        ("inactive", before.clone()),
        ("active", [before.clone(), vec![person]].concat()),
    ] {
        sqlx::query("UPDATE employees SET status = $1 WHERE id = $2")
            .bind(status)
            .bind(person)
            .execute(&pool)
            .await
            .unwrap();
        views::ssr::record_views_for(&pool, user, &grants, &[post])
            .await
            .unwrap();
        assert_eq!(viewers(&pool, post).await, expected, "{status}");
    }
}

/// Until somebody waits for a lock.
async fn one_waits(pool: &sqlx::PgPool) {
    let waits = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity \
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let waited = tokio::time::timeout(Duration::from_secs(20), waits).await;
    waited.expect("the view waits");
}

/// Of two people viewing a publication at once, the second one takes their
/// place once the first one is there: whoever reads the list between both
/// finds nobody missing before where they are.
#[sqlx::test]
async fn a_view_takes_its_place_after_those_before_it(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", false).await;
    let before = viewers(&pool, post).await;
    let second = f.w.get(Situation::Leader).user.clone();
    let grants = resolve(&pool, &second).await.unwrap();
    let first: Uuid = sqlx::query_scalar(
        "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Eva', 'Paz', 'eva.paz@nexo.test', '', '2024-01-02') RETURNING id",
    )
    .bind(second.tenant_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // The first half of `record_views_for`: the publication is locked, and
    // the view is not there for anybody yet.
    let mut viewing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM posts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(post)
        .execute(&mut *viewing)
        .await
        .unwrap();
    let views = {
        let (pool, user) = (pool.clone(), second.clone());
        tokio::spawn(
            async move { views::ssr::record_views_for(&pool, &user, &grants, &[post]).await },
        )
    };
    one_waits(&pool).await;
    sqlx::query("INSERT INTO post_views (tenant_id, post_id, employee_id) VALUES ($1, $2, $3)")
        .bind(second.tenant_id)
        .bind(post)
        .bind(first)
        .execute(&mut *viewing)
        .await
        .unwrap();
    viewing.commit().await.unwrap();
    let recorded = tokio::time::timeout(Duration::from_secs(20), views).await;
    recorded.expect("it ends").unwrap().unwrap();
    let both = [before, vec![first, second.employee_id.unwrap()]].concat();
    assert_eq!(viewers(&pool, post).await, both);
}

/// A view that arrives while its publication is being deleted waits, and
/// then there is nothing to view: the others of the same request are written.
#[sqlx::test]
async fn viewing_one_being_deleted_records_the_others(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let gone = f.publication("post", false).await;
    let stays = f.publication("post", false).await;
    let before = viewers(&pool, stays).await;
    let user = f.w.get(Situation::Leader).user.clone();
    let grants = resolve(&pool, &user).await.unwrap();

    // The first half of `delete_post_for`: it is locked, and still there.
    let mut deletion = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM posts WHERE id = $1 FOR UPDATE")
        .bind(gone)
        .execute(&mut *deletion)
        .await
        .unwrap();
    let views = {
        let (pool, user) = (pool.clone(), user.clone());
        tokio::spawn(async move {
            views::ssr::record_views_for(&pool, &user, &grants, &[gone, stays]).await
        })
    };
    one_waits(&pool).await;
    for delete in [
        "DELETE FROM post_views WHERE post_id = $1",
        "DELETE FROM post_reactions WHERE post_id = $1",
        "DELETE FROM post_comments WHERE post_id = $1",
        "DELETE FROM posts WHERE id = $1",
    ] {
        sqlx::query(delete)
            .bind(gone)
            .execute(&mut *deletion)
            .await
            .unwrap();
    }
    deletion.commit().await.unwrap();
    let recorded = tokio::time::timeout(Duration::from_secs(20), views).await;
    recorded.expect("it ends").unwrap().unwrap();
    assert_eq!(viewers(&pool, gone).await, Vec::<Uuid>::new());
    let both = [before, vec![user.employee_id.unwrap()]].concat();
    assert_eq!(viewers(&pool, stays).await, both);
}

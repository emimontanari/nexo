//! Storage of the notifications (migration 0023): writing one inside the
//! caller's transaction, and the reads and marks of the session's user.
//! Every query names the company and the recipient, so a user only ever
//! touches their own rows.

use chrono::NaiveDateTime;
use leptos::prelude::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{fit, is_local_link, when_label, Notification, BODY_MAX, LIST_MAX, TITLE_MAX};

/// The refusal of a link that is not a path inside the app (a programming
/// error of the caller: lower case, so it is logged).
const NOT_LOCAL: &str = "notification link must be a path inside the app";

/// One notification to write: what [`notify`] stores besides the company
/// and the recipient, for [`notify_each`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The event, e.g. `"leave.approved"`.
    pub kind: &'static str,
    pub title: String,
    pub body: String,
    /// A path inside the app ([`is_local_link`]).
    pub link: &'static str,
}

/// Writes a notification of `kind` (`title`, `body`, `link`) for
/// `recipient`, a user of `tenant`, on `conn` (the event's transaction, so
/// it is rolled back with it). A user of another company (or none) gets
/// nothing: the row is only written when the account is the company's.
/// Returns whether it was written.
///
/// `title` and `body` are cut to their columns' length ([`TITLE_MAX`],
/// [`BODY_MAX`]) before they are stored: they are built from what a person
/// wrote (a reason, a name), and writing the notice must never fail for
/// length and roll the event back.
pub async fn notify(
    conn: &mut PgConnection,
    tenant: Uuid,
    recipient: Uuid,
    kind: &str,
    title: &str,
    body: &str,
    link: &str,
) -> Result<bool, ServerFnError> {
    if !is_local_link(link) {
        return Err(ServerFnError::new(NOT_LOCAL));
    }
    let title = fit(title, TITLE_MAX);
    let body = fit(body, BODY_MAX);
    let written = sqlx::query(
        "INSERT INTO notifications (tenant_id, user_id, kind, title, body, link) \
         SELECT tenant_id, id, $3, $4, $5, $6 FROM users WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(recipient)
    .bind(kind)
    .bind(&title)
    .bind(&body)
    .bind(link)
    .execute(conn)
    .await?;
    Ok(written.rows_affected() == 1)
}

/// [`notify`] `notice` to each of `recipients`, once each.
pub async fn notify_each(
    conn: &mut PgConnection,
    tenant: Uuid,
    recipients: &[Uuid],
    notice: &Notice,
) -> Result<(), ServerFnError> {
    let mut done = Vec::with_capacity(recipients.len());
    for &recipient in recipients {
        if done.contains(&recipient) {
            continue;
        }
        done.push(recipient);
        let Notice {
            kind,
            title,
            body,
            link,
        } = notice;
        notify(&mut *conn, tenant, recipient, kind, title, body, link).await?;
    }
    Ok(())
}

type Row = (Uuid, String, String, String, String, NaiveDateTime, bool);

/// The latest [`LIST_MAX`] notifications of `user` in `tenant`, unread
/// first and then newest (the last written: `seq`, never the clock's
/// stamp, which can step back between two writes), dated in the company's
/// zone.
pub async fn list(
    pool: &PgPool,
    tenant: Uuid,
    user: Uuid,
) -> Result<Vec<Notification>, ServerFnError> {
    let mut conn = pool.acquire().await?;
    let zone = crate::leaves::clock::time_zone_in(&mut conn, tenant).await?;
    let today = crate::leaves::clock::today_in(&mut conn, tenant).await?;
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, kind, title, body, link, created_at AT TIME ZONE $3, read_at IS NULL \
         FROM notifications WHERE tenant_id = $1 AND user_id = $2 \
         ORDER BY read_at IS NOT NULL, seq DESC LIMIT $4",
    )
    .bind(tenant)
    .bind(user)
    .bind(&zone)
    .bind(LIST_MAX)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, kind, title, body, link, local, unread)| Notification {
                id,
                kind,
                title,
                body,
                link,
                when: when_label(local, today),
                unread,
            },
        )
        .collect())
}

/// How many notifications of `user` in `tenant` are unread.
pub async fn unread_count(pool: &PgPool, tenant: Uuid, user: Uuid) -> Result<i64, ServerFnError> {
    let count = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notifications \
         WHERE tenant_id = $1 AND user_id = $2 AND read_at IS NULL",
    )
    .bind(tenant)
    .bind(user)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

/// Marks notification `id` of `user` in `tenant` as read; anyone else's
/// (or an unknown one) is left alone, silently. Already read keeps its
/// first reading.
pub async fn mark_read(
    pool: &PgPool,
    tenant: Uuid,
    user: Uuid,
    id: Uuid,
) -> Result<(), ServerFnError> {
    sqlx::query(
        "UPDATE notifications SET read_at = now() \
         WHERE id = $3 AND tenant_id = $1 AND user_id = $2 AND read_at IS NULL",
    )
    .bind(tenant)
    .bind(user)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Marks every unread notification of `user` in `tenant` as read.
pub async fn mark_all_read(pool: &PgPool, tenant: Uuid, user: Uuid) -> Result<(), ServerFnError> {
    sqlx::query(
        "UPDATE notifications SET read_at = now() \
         WHERE tenant_id = $1 AND user_id = $2 AND read_at IS NULL",
    )
    .bind(tenant)
    .bind(user)
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant::DEMO_ORG_ID;

    /// The titles `user` is listed, in order.
    async fn titles(pool: &PgPool, user: Uuid) -> Vec<String> {
        list(pool, DEMO_ORG_ID, user)
            .await
            .unwrap()
            .into_iter()
            .map(|notification| notification.title)
            .collect()
    }

    /// Newest is the one written last, whatever the clock stamped: a clock
    /// that steps back between two writes stamps the later one earlier,
    /// and it still comes first. Unread still come before read.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_list_follows_the_writing_order_not_the_clock(pool: PgPool) {
        let user: Uuid = sqlx::query_scalar(
            "INSERT INTO users (tenant_id, email, password_hash, role) \
             VALUES ($1, 'avisos@nexo.test', 'x', 'employee') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        for title in ["Primero", "Segundo"] {
            assert!(
                notify(&mut conn, DEMO_ORG_ID, user, "test", title, "", "/panel")
                    .await
                    .unwrap()
            );
        }
        drop(conn);
        // The clock went back a day before the second write.
        sqlx::query(
            "UPDATE notifications SET created_at = created_at - interval '1 day' \
             WHERE title = 'Segundo'",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(titles(&pool, user).await, ["Segundo", "Primero"]);

        // Read ones go after the unread, whatever their order.
        let second: Uuid =
            sqlx::query_scalar("SELECT id FROM notifications WHERE title = 'Segundo'")
                .fetch_one(&pool)
                .await
                .unwrap();
        mark_read(&pool, DEMO_ORG_ID, user, second).await.unwrap();
        assert_eq!(titles(&pool, user).await, ["Primero", "Segundo"]);
    }
}

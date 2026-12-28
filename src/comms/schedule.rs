//! Scheduling a publication of the wall (T12 of
//! `odd/tasks/muro-interaccion.md`; S7 and S12): who may publish it may say
//! when it comes out, on the clock of the company. The news are not
//! scheduled.
//!
//! Until it does, it has no place in the feed (`posts.seq` is NULL), and that
//! is all that says it: nobody sees it ([`super::ssr::sees`]), whoever
//! moderates and its author included, but in «Programadas»
//! ([`scheduled_posts`]), where its author changes it or cancels it.
//!
//! Nothing runs in the background. Once its time came, the first request that
//! reads the feed of its company, or publishes in it, gives it the next place
//! ([`ssr::come_out`]): above what was published before it and below what is
//! published after. From then on it is like any other, dated when it was for.
//! While its author may not publish it does not come out: it stays in
//! «Programadas», which says so.

use chrono::NaiveDateTime;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::NewPoll;
use crate::segments::audience::{Audience, AudienceLabel};

/// What is said of a time that is not whole.
pub const TIME_MISSING: &str = "Elegí la fecha y la hora de publicación.";

/// What is said of a time that already passed.
pub const TIME_PAST: &str = "Elegí una fecha y una hora que todavía no hayan pasado.";

/// What is said of a poll that closes before it comes out.
pub const CLOSES_BEFORE: &str = "La encuesta tiene que cerrar después de publicarse.";

/// What its author is told of one that came out meanwhile.
pub const CAME_OUT: &str = "La publicación ya salió: está en el Muro.";

/// One that has not come out, as its author sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledPost {
    pub id: Uuid,
    /// Blank only when it has a poll.
    pub body: String,
    /// Whom it is addressed to, in words, and to choose another one.
    pub label: AudienceLabel,
    pub audience: Audience,
    /// When it comes out, on the clock of the company.
    pub at: NaiveDateTime,
    /// Its time came and it did not come out: its author may not publish on
    /// the wall any more.
    pub withheld: bool,
    pub poll: Option<NewPoll>,
}

/// What is said of one that is [`ScheduledPost::withheld`].
pub const WITHHELD: &str = "No se publicó: ya no podés publicar en el Muro.";

/// Those of one person, the first one to come out first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scheduled {
    pub rows: Vec<ScheduledPost>,
    /// What time it is in the company, and what its zone is called.
    pub now: NaiveDateTime,
    pub zone: String,
}

/// The signed-in person's own that have not come out yet, by when they do.
#[server]
pub async fn scheduled_posts() -> Result<Scheduled, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::ssr::signed_in;

    let (user, _) = signed_in().await?;
    let pool = pool().await?;
    let listed = ssr::scheduled_for(&pool, &user, request_instant().await).await;
    crate::leaves::failures::masked("scheduled_posts", user.tenant_id, listed)
}

/// How many [`scheduled_posts`] would list for the signed-in person, without
/// reading them: what the wall says beside its title.
#[server]
pub async fn scheduled_count() -> Result<usize, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::ssr::signed_in;

    let (user, _) = signed_in().await?;
    let pool = pool().await?;
    let count = ssr::count_for(&pool, &user, request_instant().await).await;
    crate::leaves::failures::masked("scheduled_count", user.tenant_id, count)
}

/// Changes one that has not come out: its text, when it comes out
/// (`publish_at`), whom it is for (`audience`) and its `poll`, when it has
/// one, each as [`super::create_post`] takes it; without either of the last
/// two, that stays as it is. Only its author, while they may publish it, and
/// under the rules of a new one, for the audience it has too. Nobody read it
/// yet, so it is not said to be edited. Refused, nothing is written. Every
/// one of theirs since.
#[server]
pub async fn edit_scheduled(
    post_id: String,
    body: String,
    audience: Option<String>,
    publish_at: String,
    poll: Option<String>,
) -> Result<Scheduled, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallPost)?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let edit = ssr::Change {
        body: &body,
        audience: audience
            .filter(|field| !field.trim().is_empty())
            .map(|field| Audience::from_field(Some(&field)))
            .transpose()
            .map_err(ServerFnError::new)?,
        publish_at: &publish_at,
        poll: NewPoll::from_field(poll.as_deref()).map_err(ServerFnError::new)?,
        now: request_instant().await,
    };
    let edited = ssr::edit_scheduled_for(&pool, &user, post_id, edit).await;
    crate::leaves::failures::masked("edit_scheduled", user.tenant_id, edited)
}

/// Cancels one that has not come out: it is deleted with its audience and its
/// poll; only its author. Every other one of theirs since.
#[server]
pub async fn cancel_scheduled(post_id: String) -> Result<Scheduled, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::ssr::signed_in;

    let (user, _) = signed_in().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let cancelled = ssr::cancel_for(&pool, &user, post_id, request_instant().await).await;
    crate::leaves::failures::masked("cancel_scheduled", user.tenant_id, cancelled)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{Scheduled, ScheduledPost, CAME_OUT, CLOSES_BEFORE, TIME_MISSING, TIME_PAST};
    use crate::auth::AuthUser;
    use crate::comms::polls::ssr::{checked, edit_poll, polls_of, write_poll};
    use crate::comms::ssr::{active_employee_id, delete_in, insert_post, validated_text, NewPost};
    use crate::comms::{NewPoll, NOT_FOUND};
    use crate::leaves::clock::time_zone_in;
    use crate::muro::{company_clock, company_time};
    use crate::permissions::{Permission, SystemRole};
    use crate::segments::audience::{ssr as audiences, Audience, AudienceLabel};
    use crate::segments::{AxisKey, ValueKey};
    use chrono::{DateTime, NaiveDateTime, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use std::collections::HashMap;
    use uuid::Uuid;

    /// What is said of a news item with a time.
    pub const IN_NEWS: &str = "Las noticias no se programan.";

    /// What is said of a title that came with a time: only the news have one.
    pub const TITLED: &str = "Las publicaciones programadas no llevan título.";

    /// What a scheduled publication says from an instant on.
    pub struct Change<'a> {
        pub body: &'a str,
        /// None: it stays as it is, and so the poll.
        pub audience: Option<Audience>,
        pub publish_at: &'a str,
        pub poll: Option<NewPoll>,
        pub now: DateTime<Utc>,
    }

    /// Which `p`, of the company `$1`, come out by the instant `$2`, `$3` and
    /// `$4` being Colaborador and the permission to publish on the wall
    /// ([`come_out`]).
    const COMES_OUT: &str = "\
        p.tenant_id = $1 AND p.seq IS NULL AND p.publish_at <= $2 \
        AND EXISTS ( \
            SELECT 1 FROM employees e \
            JOIN users u ON u.tenant_id = e.tenant_id AND u.employee_id = e.id \
            WHERE e.tenant_id = p.tenant_id AND e.id = p.author_id \
              AND e.status = 'active' \
              AND (u.role = 'admin' OR EXISTS ( \
                  SELECT 1 FROM role_permissions g \
                  WHERE g.tenant_id = e.tenant_id \
                    AND g.role = $3 AND g.permission = $4)))";

    /// Gives its place in the feed to each publication of `tenant_id` whose
    /// time came by the instant `now`, in the order they were for: whoever
    /// reads the feed, or publishes in it, does it first.
    ///
    /// Not to one whose author may not publish on the wall by then: without
    /// an active legajo, or without the permission, as the resolver has it
    /// ([`crate::permissions::ssr::resolve`]: Administrador always holds it,
    /// anyone else as Colaborador). It waits, for its author only, and comes
    /// out once they may again.
    ///
    /// Of two at once, the second waits for the first and finds nothing left:
    /// each comes out once. A post that takes its place is above every one
    /// that had one before, so no page being read by its place moves.
    pub async fn come_out(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), ServerFnError> {
        sqlx::query(&format!(
            "WITH due AS MATERIALIZED ( \
                 SELECT p.id FROM posts p WHERE {COMES_OUT} \
                 ORDER BY p.publish_at, p.id \
                 FOR UPDATE OF p), \
             placed AS MATERIALIZED (SELECT id, nextval('posts_seq') AS seq FROM due) \
             UPDATE posts p SET seq = placed.seq FROM placed \
             WHERE p.tenant_id = $1 AND p.id = placed.id",
        ))
        .bind(tenant_id)
        .bind(now)
        .bind(SystemRole::Collaborator.key())
        .bind(Permission::WallPost.key())
        .execute(conn)
        .await?;
        Ok(())
    }

    /// The instant of `there`, a day and hour (`aaaa-mm-ddThh:mm`) on the
    /// clock of the company `tenant_id`; none when it is not one.
    pub async fn instant_there(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        there: &str,
    ) -> Result<Option<DateTime<Utc>>, ServerFnError> {
        let Ok(there) = NaiveDateTime::parse_from_str(there.trim(), "%Y-%m-%dT%H:%M") else {
            return Ok(None);
        };
        let zone = time_zone_in(&mut *conn, tenant_id).await?;
        let at = sqlx::query_scalar("SELECT $1::timestamp AT TIME ZONE $2")
            .bind(there)
            .bind(&zone)
            .fetch_one(conn)
            .await?;
        Ok(Some(at))
    }

    /// The instant `publish_at` says, after `now`.
    async fn time_of(
        conn: &mut PgConnection,
        actor: &AuthUser,
        publish_at: &str,
        now: DateTime<Utc>,
    ) -> Result<DateTime<Utc>, ServerFnError> {
        let at = instant_there(conn, actor.tenant_id, publish_at).await?;
        let at = at.ok_or_else(|| ServerFnError::new(TIME_MISSING))?;
        if at <= now {
            return Err(ServerFnError::new(TIME_PAST));
        }
        Ok(at)
    }

    /// Schedules `body`, with `poll` or without it, on the wall for `actor`,
    /// at `publish_at`, under the rules of
    /// [`crate::comms::ssr::create_post_for`], at the instant `now`. Refused,
    /// nothing is written.
    pub async fn schedule_for(
        pool: &PgPool,
        actor: &AuthUser,
        body: &str,
        audience: &Audience,
        poll: Option<&NewPoll>,
        publish_at: &str,
        now: DateTime<Utc>,
    ) -> Result<Uuid, ServerFnError> {
        let mut tx = pool.begin().await?;
        let author_id = active_employee_id(&mut *tx, actor).await?;
        let body = validated_text(body, poll.is_some())?;
        let at = time_of(&mut tx, actor, publish_at, now).await?;
        let closes_at = match poll {
            Some(poll) => checked(&mut tx, actor, poll, now).await?,
            None => None,
        };
        if closes_at.is_some_and(|closes_at| closes_at <= at) {
            return Err(ServerFnError::new(CLOSES_BEFORE));
        }
        let post = NewPost {
            author_id,
            kind: "post",
            title: None,
            body: &body,
            has_poll: poll.is_some(),
            publish_at: Some(at),
        };
        let id = insert_post(&mut tx, actor, post, Some(audience)).await?;
        if let Some(poll) = poll {
            write_poll(&mut tx, actor, id, poll, closes_at).await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// The five columns that name a value, after the audience it is of.
    type ValueRow = (
        Uuid,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
    );

    /// The stored `audiences` as they were chosen, by their id.
    async fn chosen(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        audiences: &[Uuid],
    ) -> Result<HashMap<Uuid, Audience>, ServerFnError> {
        let rows: Vec<ValueRow> = sqlx::query_as(
            "SELECT audience_id, department_id, position_id, location_id, axis_id, value_id \
             FROM audience_values WHERE tenant_id = $1 AND audience_id = ANY($2)",
        )
        .bind(tenant_id)
        .bind(audiences)
        .fetch_all(conn)
        .await?;
        // One without values is not the whole company.
        let mut chosen: HashMap<Uuid, Vec<ValueKey>> =
            audiences.iter().map(|id| (*id, Vec::new())).collect();
        for (audience, area, position, location, axis, value) in rows {
            let named = [
                (Some(AxisKey::Area), area),
                (Some(AxisKey::Position), position),
                (Some(AxisKey::Location), location),
                (axis.map(AxisKey::Custom), value),
            ];
            let values = named.into_iter().filter_map(|(axis, id)| axis.zip(id));
            let values = values.map(|(axis, id)| ValueKey { axis, id });
            chosen.entry(audience).or_default().extend(values);
        }
        let of = |(id, values)| (id, Audience::of(values));
        Ok(chosen.into_iter().map(of).collect())
    }

    /// [`super::scheduled_posts`] for `actor`, at the instant `now`. By when
    /// they come out: that is what the list says.
    pub async fn scheduled_for(
        pool: &PgPool,
        actor: &AuthUser,
        now: DateTime<Utc>,
    ) -> Result<Scheduled, ServerFnError> {
        let mut conn = pool.acquire().await?;
        come_out(&mut conn, actor.tenant_id, now).await?;
        list_in(&mut conn, actor, now).await
    }

    /// [`super::scheduled_count`] for `actor`, at the instant `now`. It
    /// brings none out, which whoever reads the feed does: one that comes out
    /// by now is not counted, whether somebody read it already or not.
    pub async fn count_for(
        pool: &PgPool,
        actor: &AuthUser,
        now: DateTime<Utc>,
    ) -> Result<usize, ServerFnError> {
        let count: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM posts p \
             WHERE p.tenant_id = $1 AND p.author_id = $5 AND p.seq IS NULL \
               AND NOT ({COMES_OUT})",
        ))
        .bind(actor.tenant_id)
        .bind(now)
        .bind(SystemRole::Collaborator.key())
        .bind(Permission::WallPost.key())
        .bind(actor.employee_id)
        .fetch_one(pool)
        .await?;
        Ok(usize::try_from(count).unwrap_or_default())
    }

    /// Those of `actor` that wait at the instant `now`, once the others came
    /// out ([`come_out`]); after a change, in its transaction: when they
    /// cannot be read, it is not made either, and what is answered is true.
    async fn list_in(
        conn: &mut PgConnection,
        actor: &AuthUser,
        now: DateTime<Utc>,
    ) -> Result<Scheduled, ServerFnError> {
        let zone = time_zone_in(&mut *conn, actor.tenant_id).await?;
        let rows: Vec<(Uuid, String, Option<Uuid>, NaiveDateTime, bool)> = sqlx::query_as(
            "SELECT id, body, audience_id, publish_at AT TIME ZONE $3, publish_at <= $4 \
             FROM posts \
             WHERE tenant_id = $1 AND author_id = $2 AND seq IS NULL ORDER BY publish_at, id",
        )
        .bind(actor.tenant_id)
        .bind(actor.employee_id)
        .bind(&zone)
        .bind(now)
        .fetch_all(&mut *conn)
        .await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.0).collect();
        let addressed: Vec<Uuid> = rows.iter().filter_map(|row| row.2).collect();
        let mut polls = polls_of(&mut *conn, actor, now, &ids, &ids).await?;
        let mut chosen = chosen(&mut *conn, actor.tenant_id, &addressed).await?;
        let clock = company_clock(&mut *conn, &zone, now).await?;
        let there = company_time(&mut *conn, &zone, now).await?;
        let mut labels = audiences::labels(&mut *conn, actor, &addressed).await?;
        let rows = rows.into_iter().map(|(id, body, audience, at, withheld)| {
            let label = audience.map(|id| labels.remove(&id).unwrap_or_default());
            ScheduledPost {
                id,
                body,
                label: label.unwrap_or(AudienceLabel::Everyone),
                audience: audience
                    .and_then(|id| chosen.remove(&id))
                    .unwrap_or_default(),
                at,
                withheld,
                poll: polls.remove(&id).and_then(|poll| poll.written()),
            }
        });
        Ok(Scheduled {
            rows: rows.collect(),
            now: there,
            zone: clock.zone,
        })
    }

    /// One of `actor`'s that has not come out, whose row stays locked: whether
    /// it has a poll, and its audience. Somebody else's is refused like one
    /// that does not exist, and one that came out, with why.
    async fn lock_pending(
        conn: &mut PgConnection,
        actor: &AuthUser,
        post_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(bool, Option<Uuid>), ServerFnError> {
        // Its time may have come though nobody read the feed since. One that
        // does not come out is still theirs.
        come_out(&mut *conn, actor.tenant_id, now).await?;
        let found: Option<(bool, Option<Uuid>)> = sqlx::query_as(
            "SELECT has_poll, audience_id FROM posts \
             WHERE id = $1 AND tenant_id = $2 AND author_id = $3 AND seq IS NULL \
             FOR UPDATE",
        )
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(actor.employee_id)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(found) = found {
            return Ok(found);
        }
        let came_out: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM posts \
                            WHERE id = $1 AND tenant_id = $2 AND author_id = $3 \
                              AND publish_at IS NOT NULL)",
        )
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(actor.employee_id)
        .fetch_one(conn)
        .await?;
        Err(ServerFnError::new(if came_out {
            CAME_OUT
        } else {
            NOT_FOUND
        }))
    }

    /// [`super::edit_scheduled`] for `actor`, who may publish on the wall.
    pub async fn edit_scheduled_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        edit: Change<'_>,
    ) -> Result<Scheduled, ServerFnError> {
        let mut tx = pool.begin().await?;
        let (has_poll, stored) = lock_pending(&mut tx, actor, post_id, edit.now).await?;
        active_employee_id(&mut *tx, actor).await?;
        let body = validated_text(edit.body, has_poll)?;
        let at = time_of(&mut tx, actor, edit.publish_at, edit.now).await?;
        // Checked as that of a new one, though it is the one it has: a value
        // of it may have been archived since, or have nobody left.
        let audience = match (edit.audience, stored) {
            (Some(audience), _) => audience,
            (None, None) => Audience::Everyone,
            (None, Some(id)) => chosen(&mut tx, actor.tenant_id, &[id])
                .await?
                .remove(&id)
                .unwrap_or(Audience::Segments(Vec::new())),
        };
        let audience_id = audiences::publish_to(&mut tx, actor, &audience).await?;
        sqlx::query(
            "UPDATE posts SET body = $3, publish_at = $4, audience_id = $5 \
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(&body)
        .bind(at)
        .bind(audience_id)
        .execute(&mut *tx)
        .await?;
        if let Some(id) = stored {
            audiences::discard(&mut tx, actor.tenant_id, id).await?;
        }
        if let Some(poll) = &edit.poll {
            edit_poll(&mut tx, actor, post_id, poll, edit.now).await?;
        }
        let closes_before: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM polls \
                            WHERE tenant_id = $1 AND post_id = $2 AND closes_at <= $3)",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(at)
        .fetch_one(&mut *tx)
        .await?;
        if closes_before {
            return Err(ServerFnError::new(CLOSES_BEFORE));
        }
        let listed = list_in(&mut tx, actor, edit.now).await?;
        tx.commit().await?;
        Ok(listed)
    }

    /// [`super::cancel_scheduled`] for `actor`: everything goes in one
    /// transaction, or nothing does.
    pub async fn cancel_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Scheduled, ServerFnError> {
        let mut tx = pool.begin().await?;
        let (_, audience_id) = lock_pending(&mut tx, actor, post_id, now).await?;
        delete_in(&mut tx, actor.tenant_id, post_id, audience_id).await?;
        let listed = list_in(&mut tx, actor, now).await?;
        tx.commit().await?;
        Ok(listed)
    }
}

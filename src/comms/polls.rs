//! Polls (T10 and T11 of `odd/tasks/muro-interaccion.md`; S6 and S12): a question
//! and from two to six options in a publication of the wall, never in the
//! news. Each person votes one option ([`vote_poll`]) and may change it until
//! it closes, when it has a closing date.
//!
//! The feed says how many voted, always; how many voted each option, only to
//! whoever voted, or to everybody once it closed (L4): until then it does not
//! leave the server ([`PollOption::votes`]). Who voted what is told to
//! nobody, its author and whoever moderates included.
//!
//! While nobody voted and it is open, its author changes the question, the
//! options and the closing date with the publication
//! ([`super::edit_post`], [`PollView::editing`]); then, nobody does.
//!
//! Whether it is closed is the only thing its date decides, compared with the
//! instant of the request.

use crate::muro::CompanyClock;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The fewest and the most options of a poll.
pub const POLL_OPTIONS_MIN: usize = 2;
pub const POLL_OPTIONS_MAX: usize = 6;

/// The longest question and option, in characters.
pub const POLL_QUESTION_MAX: usize = 200;
pub const POLL_OPTION_MAX: usize = 100;

/// What is said of a poll that is not one of ours.
const POLL_INVALID: &str = "La encuesta no es válida.";

/// What is said of a closing date that is not whole.
pub(crate) const POLL_CLOSING_MISSING: &str = "Elegí la fecha y la hora de cierre de la encuesta.";

/// What is said of a closing date that already passed.
pub(crate) const POLL_CLOSING_PAST: &str = "El cierre de la encuesta tiene que ser futuro.";

/// What whoever votes once it closed is told.
pub(crate) const POLL_CLOSED: &str = "La encuesta ya cerró.";

/// What whoever votes an option that is not of the poll is told: it was
/// edited since they read it.
pub(crate) const POLL_NO_OPTION: &str = "Esa opción no es de la encuesta.";

/// What its author is told of a poll that somebody voted (S12).
pub(crate) const POLL_VOTED: &str = "Ya hay votos: la encuesta no se puede cambiar.";

/// A poll as its author writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPoll {
    pub question: String,
    /// In the order they are shown.
    pub options: Vec<String>,
    /// The day and the hour from which nobody votes, on the clock of the
    /// company (`aaaa-mm-ddThh:mm`); none: never.
    pub closes: Option<String>,
}

impl NewPoll {
    /// As a form's hidden field carries it.
    pub fn to_field(&self) -> String {
        leptos::serde_json::to_string(self).unwrap_or_default()
    }

    /// The poll of a form's field: none without one, and a refusal for one
    /// that says something else, never a publication without its poll.
    pub fn from_field(field: Option<&str>) -> Result<Option<Self>, &'static str> {
        match field.map(str::trim).filter(|field| !field.is_empty()) {
            None => Ok(None),
            Some(field) => leptos::serde_json::from_str(field)
                .map(Some)
                .map_err(|_| POLL_INVALID),
        }
    }

    /// Why it cannot be published as it is written: the page says it before,
    /// and the server decides. Its closing date is only the server's.
    pub fn check(&self) -> Result<(), &'static str> {
        let long = |text: &str, max: usize| text.trim().chars().count() > max;
        let options: Vec<String> = self
            .options
            .iter()
            .map(|option| option.trim().to_lowercase())
            .collect();
        let repeated = |(at, option): (usize, &String)| options[..at].contains(option);
        if self.question.trim().is_empty() {
            Err("Falta la pregunta de la encuesta.")
        } else if long(&self.question, POLL_QUESTION_MAX) {
            Err("La pregunta de la encuesta puede tener hasta 200 caracteres.")
        } else if options.len() < POLL_OPTIONS_MIN {
            Err("La encuesta necesita al menos dos opciones.")
        } else if options.len() > POLL_OPTIONS_MAX {
            Err("La encuesta puede tener hasta 6 opciones.")
        } else if options.iter().any(String::is_empty) {
            Err("Las opciones de la encuesta no pueden estar vacías.")
        } else if self.options.iter().any(|of| long(of, POLL_OPTION_MAX)) {
            Err("Cada opción de la encuesta puede tener hasta 100 caracteres.")
        } else if options.iter().enumerate().any(repeated) {
            Err("La encuesta tiene opciones repetidas.")
        } else {
            Ok(())
        }
    }
}

/// An option of a poll as its reader sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOption {
    pub id: Uuid,
    pub text: String,
    /// How many voted it; none while its reader may not know.
    pub votes: Option<i64>,
}

/// The poll of a publication as its reader sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollView {
    pub question: String,
    pub options: Vec<PollOption>,
    /// When it closes, or closed ("DD/MM a las HH:MM"), on the clock of the
    /// company; none: never.
    pub closes: Option<String>,
    pub closed: bool,
    /// The option its reader voted.
    pub mine: Option<Uuid>,
    /// How many people voted.
    pub total: i64,
    /// What its reader needs to edit it ([`super::edit_post`]): only its
    /// author has it, while nobody voted and it is open.
    pub editing: Option<PollEditing>,
}

/// What editing a poll starts from, besides what everybody reads of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollEditing {
    /// When it closes, as [`NewPoll::closes`].
    pub closes: Option<String>,
    pub clock: CompanyClock,
}

impl PollView {
    /// It as its author wrote it, while they may edit it.
    pub fn written(&self) -> Option<NewPoll> {
        self.editing.as_ref().map(|editing| NewPoll {
            question: self.question.clone(),
            options: self.options.iter().map(|of| of.text.clone()).collect(),
            closes: editing.closes.clone(),
        })
    }
}

/// Votes the option `option_id` of the poll of a post, instead of the one the
/// signed-in person had voted, if any: one per person, until it closes. It
/// asks for what reacting and commenting do, and an active legajo; its author
/// votes like anybody. The poll as the feed says it to them since: the page
/// has it though it cannot read that one.
#[server]
pub async fn vote_poll(post_id: String, option_id: String) -> Result<PollView, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallReact)?;
    let pool = pool().await?;
    let (Ok(post_id), Ok(option_id)) = (
        Uuid::parse_str(post_id.trim()),
        Uuid::parse_str(option_id.trim()),
    ) else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let now = request_instant().await;
    let voted = ssr::vote_poll_for(&pool, &user, post_id, option_id, now).await;
    crate::leaves::failures::masked("vote_poll", user.tenant_id, voted)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        NewPoll, PollEditing, PollOption, PollView, POLL_CLOSED, POLL_CLOSING_MISSING,
        POLL_CLOSING_PAST, POLL_NO_OPTION, POLL_VOTED,
    };
    use crate::auth::AuthUser;
    use crate::comms::schedule::ssr::instant_there;
    use crate::comms::ssr::{
        active_employee_id, ensure_post_visible, insert_post, validated_text, NewPost,
    };
    use crate::comms::PostView;
    use crate::leaves::clock::time_zone_in;
    use crate::muro::company_clock;
    use crate::segments::audience::Audience;
    use chrono::{DateTime, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use std::collections::BTreeMap;
    use uuid::Uuid;

    /// What is said of a news item with a poll.
    pub const IN_NEWS: &str = "Las noticias no llevan encuesta.";

    /// What is said of a title that came with a poll: only the news have one.
    pub const TITLED: &str = "Las publicaciones con encuesta no llevan título.";

    /// What is said of editing the poll of a publication that has none.
    const NO_POLL: &str = "La publicación no tiene encuesta.";

    /// Publishes `poll` on the wall for `actor`, under the rules of
    /// [`crate::comms::ssr::create_post_for`], at the instant `now`. Its text
    /// may be blank: the question is enough (L4). Refused, nothing is written.
    pub async fn create_poll_for(
        pool: &PgPool,
        actor: &AuthUser,
        body: &str,
        audience: &Audience,
        poll: &NewPoll,
        now: DateTime<Utc>,
    ) -> Result<Uuid, ServerFnError> {
        let mut tx = pool.begin().await?;
        let author_id = active_employee_id(&mut *tx, actor).await?;
        let body = validated_text(body, true)?;
        let closes_at = checked(&mut tx, actor, poll, now).await?;
        let post = NewPost {
            author_id,
            kind: "post",
            title: None,
            body: &body,
            has_poll: true,
            publish_at: None,
        };
        let post_id = insert_post(&mut tx, actor, post, Some(audience)).await?;
        write_poll(&mut tx, actor, post_id, poll, closes_at).await?;
        tx.commit().await?;
        Ok(post_id)
    }

    /// When `poll` closes ([`closing`]), once it is right to be written.
    pub async fn checked(
        conn: &mut PgConnection,
        actor: &AuthUser,
        poll: &NewPoll,
        now: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>, ServerFnError> {
        poll.check().map_err(ServerFnError::new)?;
        closing(conn, actor, poll, now).await
    }

    /// Writes `poll`, [`checked`], as that of the publication `post_id`,
    /// which says that it has one.
    pub async fn write_poll(
        conn: &mut PgConnection,
        actor: &AuthUser,
        post_id: Uuid,
        poll: &NewPoll,
        closes_at: Option<DateTime<Utc>>,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "INSERT INTO polls (tenant_id, post_id, question, closes_at) VALUES ($1, $2, $3, $4)",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(poll.question.trim())
        .bind(closes_at)
        .execute(&mut *conn)
        .await?;
        write_options(conn, actor, post_id, poll).await
    }

    /// Writes the options of `poll`, that of the publication `post_id`, which
    /// has none.
    async fn write_options(
        conn: &mut PgConnection,
        actor: &AuthUser,
        post_id: Uuid,
        poll: &NewPoll,
    ) -> Result<(), ServerFnError> {
        let options: Vec<&str> = poll.options.iter().map(|option| option.trim()).collect();
        sqlx::query(
            "INSERT INTO poll_options (tenant_id, post_id, position, body) \
             SELECT $1, $2, o.position, o.body \
             FROM unnest($3::text[]) WITH ORDINALITY AS o (body, position)",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(&options)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// How a poll is, to be edited: its question, its options in order, when
    /// it closes as [`NewPoll::closes`], whether it did, and whether somebody
    /// voted.
    type Written = (String, Vec<String>, Option<String>, bool, bool);

    /// Changes the poll of `post_id` to `poll`, at the instant `now`, in the
    /// transaction of whoever may edit that publication and has it locked: no
    /// vote arrives meanwhile ([`ensure_post_visible`]). Whether it changed;
    /// once somebody voted, or closed, it does not (S12). Its options are
    /// other ones when they or the question are: nobody votes what they did
    /// not read.
    pub async fn edit_poll(
        conn: &mut PgConnection,
        actor: &AuthUser,
        post_id: Uuid,
        poll: &NewPoll,
        now: DateTime<Utc>,
    ) -> Result<bool, ServerFnError> {
        let zone = time_zone_in(&mut *conn, actor.tenant_id).await?;
        let written: Option<Written> = sqlx::query_as(
            "SELECT q.question, \
                    ARRAY(SELECT o.body FROM poll_options o \
                          WHERE o.post_id = q.post_id AND o.tenant_id = q.tenant_id \
                          ORDER BY o.position), \
                    to_char(q.closes_at AT TIME ZONE $4, 'YYYY-MM-DD\"T\"HH24:MI'), \
                    COALESCE(q.closes_at <= $3, FALSE), \
                    EXISTS (SELECT 1 FROM poll_votes v \
                            WHERE v.post_id = q.post_id AND v.tenant_id = q.tenant_id) \
             FROM polls q WHERE q.post_id = $1 AND q.tenant_id = $2",
        )
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(now)
        .bind(&zone)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((question, options, closes, closed, voted)) = written else {
            return Err(ServerFnError::new(NO_POLL));
        };
        let asks_the_same = poll.question.trim() == question
            && poll.options.iter().map(|option| option.trim()).eq(&options);
        if asks_the_same && poll.closes == closes {
            return Ok(false);
        }
        if voted {
            return Err(ServerFnError::new(POLL_VOTED));
        }
        if closed {
            return Err(ServerFnError::new(POLL_CLOSED));
        }
        let closes_at = checked(&mut *conn, actor, poll, now).await?;
        sqlx::query(
            "UPDATE polls SET question = $3, closes_at = $4 WHERE tenant_id = $1 AND post_id = $2",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(poll.question.trim())
        .bind(closes_at)
        .execute(&mut *conn)
        .await?;
        if !asks_the_same {
            sqlx::query("DELETE FROM poll_options WHERE tenant_id = $1 AND post_id = $2")
                .bind(actor.tenant_id)
                .bind(post_id)
                .execute(&mut *conn)
                .await?;
            write_options(conn, actor, post_id, poll).await?;
        }
        Ok(true)
    }

    /// The instant `poll` closes, when it does: its day and hour on the clock
    /// of the company of `actor`, after `now`.
    async fn closing(
        conn: &mut PgConnection,
        actor: &AuthUser,
        poll: &NewPoll,
        now: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>, ServerFnError> {
        let Some(closes) = &poll.closes else {
            return Ok(None);
        };
        let at = instant_there(conn, actor.tenant_id, closes).await?;
        let at = at.ok_or_else(|| ServerFnError::new(POLL_CLOSING_MISSING))?;
        if at <= now {
            return Err(ServerFnError::new(POLL_CLOSING_PAST));
        }
        Ok(Some(at))
    }

    /// [`super::vote_poll`] for `actor`, at the instant `now`: a post they do
    /// not see is refused like one that does not exist, and a poll that
    /// closed already, or an option that is not of that one, with why.
    /// Refused, nothing is written.
    pub async fn vote_poll_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        option_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<PollView, ServerFnError> {
        let mut tx = pool.begin().await?;
        let employee_id = active_employee_id(&mut *tx, actor).await?;
        ensure_post_visible(&mut *tx, actor, post_id).await?;
        let closed: Option<bool> = sqlx::query_scalar(
            "SELECT COALESCE(q.closes_at <= $4, FALSE) \
             FROM poll_options o \
             JOIN polls q ON q.post_id = o.post_id AND q.tenant_id = o.tenant_id \
             WHERE o.id = $1 AND o.post_id = $2 AND o.tenant_id = $3",
        )
        .bind(option_id)
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        match closed {
            None => return Err(ServerFnError::new(POLL_NO_OPTION)),
            Some(true) => return Err(ServerFnError::new(POLL_CLOSED)),
            Some(false) => {}
        }
        // The primary key makes it one per person: of two at once, the last
        // one waits for the other and takes its place.
        sqlx::query(
            "INSERT INTO poll_votes (tenant_id, post_id, employee_id, option_id) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (post_id, employee_id) DO UPDATE SET option_id = EXCLUDED.option_id",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(employee_id)
        .bind(option_id)
        .execute(&mut *tx)
        .await?;
        // Read before it is written for good: one written is never answered
        // as failed because it could not be read.
        let poll = polls_of(&mut tx, actor, now, &[post_id], &[])
            .await?
            .remove(&post_id)
            .ok_or_else(|| ServerFnError::new(POLL_NO_OPTION))?;
        tx.commit().await?;
        Ok(poll)
    }

    /// An option of a poll, with what is said of the whole poll.
    #[derive(sqlx::FromRow)]
    struct OptionRow {
        post_id: Uuid,
        question: String,
        closes: Option<String>,
        /// The same, as [`NewPoll::closes`].
        written_closes: Option<String>,
        closed: bool,
        mine: Option<Uuid>,
        id: Uuid,
        body: String,
        votes: i64,
    }

    /// The polls of the publications `posts`, as `user`, who reads them, may
    /// see each at the instant `now`: how many voted each option, only when
    /// they voted too or it closed; and what they need to edit it, only of
    /// the publications `editable`, which they may edit.
    pub async fn polls_of(
        conn: &mut PgConnection,
        user: &AuthUser,
        now: DateTime<Utc>,
        posts: &[Uuid],
        editable: &[Uuid],
    ) -> Result<BTreeMap<Uuid, PollView>, ServerFnError> {
        let zone = time_zone_in(&mut *conn, user.tenant_id).await?;
        let rows = sqlx::query_as::<_, OptionRow>(
            "SELECT q.post_id, q.question, \
                    to_char(q.closes_at AT TIME ZONE $5, 'DD/MM \"a las\" HH24:MI') AS closes, \
                    to_char(q.closes_at AT TIME ZONE $5, 'YYYY-MM-DD\"T\"HH24:MI') \
                        AS written_closes, \
                    COALESCE(q.closes_at <= $4, FALSE) AS closed, \
                    (SELECT v.option_id FROM poll_votes v \
                     WHERE v.post_id = q.post_id AND v.tenant_id = q.tenant_id \
                       AND v.employee_id = $3) AS mine, \
                    o.id, o.body, \
                    (SELECT count(*) FROM poll_votes v \
                     WHERE v.post_id = q.post_id AND v.tenant_id = q.tenant_id \
                       AND v.option_id = o.id) AS votes \
             FROM polls q \
             JOIN poll_options o ON o.post_id = q.post_id AND o.tenant_id = q.tenant_id \
             WHERE q.post_id = ANY($1) AND q.tenant_id = $2 \
             ORDER BY q.post_id, o.position",
        )
        .bind(posts)
        .bind(user.tenant_id)
        .bind(user.employee_id)
        .bind(now)
        .bind(&zone)
        .fetch_all(&mut *conn)
        .await?;
        let clock = match editable {
            [] => None,
            _ => Some(company_clock(conn, &zone, now).await?),
        };
        let mut polls: BTreeMap<Uuid, PollView> = BTreeMap::new();
        for row in rows {
            let knows = row.closed || row.mine.is_some();
            let edits = editable.contains(&row.post_id) && !row.closed;
            let poll = polls.entry(row.post_id).or_insert_with(|| PollView {
                question: row.question,
                options: Vec::new(),
                closes: row.closes,
                closed: row.closed,
                mine: row.mine,
                total: 0,
                editing: clock.clone().filter(|_| edits).map(|clock| PollEditing {
                    closes: row.written_closes,
                    clock,
                }),
            });
            poll.total += row.votes;
            // Not once somebody voted.
            poll.editing.take_if(|_| row.votes > 0);
            poll.options.push(PollOption {
                id: row.id,
                text: row.body,
                votes: knows.then_some(row.votes),
            });
        }
        Ok(polls)
    }

    /// Says the poll of each of `posts` that has one, as `user` may see it at
    /// the instant `now`, and edit it when the publication says they may.
    pub async fn attach_polls(
        pool: &PgPool,
        user: &AuthUser,
        now: DateTime<Utc>,
        posts: &mut [PostView],
    ) -> Result<(), ServerFnError> {
        let ids: Vec<Uuid> = posts.iter().map(|post| post.id).collect();
        let theirs = posts.iter().filter(|post| post.editable);
        let editable: Vec<Uuid> = theirs.map(|post| post.id).collect();
        let mut conn = pool.acquire().await?;
        let mut polls = polls_of(&mut conn, user, now, &ids, &editable).await?;
        for post in posts {
            post.poll = polls.remove(&post.id);
        }
        Ok(())
    }
}

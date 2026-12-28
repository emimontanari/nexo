//! Comunicación interna: the social wall (posts, reactions, comments) and
//! the institutional news channel — one `posts` table segmented by
//! `kind`.
//!
//! Each is addressed to the whole company or to an audience by segment
//! ([`crate::segments::audience`], T5 of `odd/tasks/segmentacion.md`). Who
//! reads one, reacts and comments: the people of its audience, its author
//! always (S10) and Administrador, who reads every one of the company. An
//! account without a legajo reads what is addressed to the whole company.
//!
//! Wall posts come from any employee with an active legajo; news is
//! admin-only and can be published pinned. Its author edits and deletes
//! either, and their comments; whoever holds «Moderar el muro» deletes them
//! too, and pins and unpins either (S8 of `odd/tasks/muro-interaccion.md`).
//! Editing asks for what publishing or commenting asks for today. The pinned
//! ones lead, the last one pinned first (`posts.pin_seq`); the rest, the last
//! one published first (`posts.seq`), are read in pages ([`FeedPage`]).
//!
//! A comment has one level of replies (S3). Both go in the order they were
//! written (`post_comments.seq`): the feed brings the first ones of each
//! thread ([`Thread`]) and [`more_comments`] the ones after them.
//!
//! Who viewed each is in [`views`] (S4): how many, for everybody; who, for
//! its author and whoever moderates (S9). A wall post may have a poll
//! ([`polls`], S6), and may be scheduled ([`schedule`], S7): until its time it
//! has no place in the feed and nobody sees it there.
//!
//! Timestamps are rendered server-side (`to_char`): the wasm build has no
//! clock.

// `server` leaves the `allow` of [`create_post`] out of what the browser
// calls; the build of the server still checks every function here.
#![cfg_attr(not(feature = "ssr"), allow(clippy::too_many_arguments))]

use crate::muro::delete::{DeleteDialog, TITLE_ID};
use crate::muro::pages::{FeedEnd, FeedStale};
use crate::muro::readers::ReadersDialog;
use crate::muro::refusal::why;
use crate::muro::{FeedUi, PostCard};
use crate::segments::audience::{
    audience_options, audience_reach, Audience, AudienceAxis, AudienceLabel,
};
use crate::segments::audience_picker::{AudiencePicker, Picker, ReachedDialog, Shown};
use crate::ui::{Button, ButtonType, Skeleton, SkeletonKind};
use crate::ui::{TextAreaField, TextField};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

mod polls;
pub use polls::*;
mod schedule;
pub use schedule::*;
mod views;
pub use views::*;

/// The refusal of a form from before audiences by segment.
pub const OLD_FORM: &str =
    "La página que tenés abierta quedó vieja y no publicamos nada. Recargala y volvé a publicar.";

/// What anyone is told of a post they do not see, or that is not there.
pub(crate) const NOT_FOUND: &str = "La publicación no existe.";

/// What anyone is told of a comment on a post they do not see, or that is
/// not there.
pub(crate) const COMMENT_NOT_FOUND: &str = "El comentario no existe.";

/// How many comments the feed brings of each publication.
pub const FIRST_COMMENTS: i64 = 3;

/// How many replies come with each comment.
pub const FIRST_REPLIES: i64 = 2;

/// How many of a thread [`more_comments`] brings.
pub const MORE_COMMENTS: i64 = crate::people::PAGE_SIZE;

/// The most of a thread that comes when the feed is read again
/// ([`feed_again`]).
pub const THREAD_AGAIN_MAX: i64 = 10 * MORE_COMMENTS;

/// The comments of a publication, or the replies to one of them, from one on
/// and in the order they were written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub rows: Vec<CommentView>,
    /// How many come after them.
    pub more: i64,
    /// Where those start: after the one of this place
    /// ([`CommentView::seq`]). `None`: there are none.
    pub next: Option<i64>,
}

/// How far down a thread is open on the page: every one up to the place
/// `through` ([`CommentView::seq`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    /// The publication, or the comment for its replies.
    pub thread: Uuid,
    pub through: i64,
}

/// A comment as shown under a post, or a reply as shown under a comment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommentView {
    pub id: Uuid,
    /// Its place among all of them: the last one written has the highest.
    pub seq: i64,
    /// The comment it is a reply to; none when it is not one.
    pub parent: Option<Uuid>,
    pub author_name: String,
    pub body: String,
    pub created_label: String,
    /// Whether its reader wrote it: they may delete it.
    pub own: bool,
    /// Whether its reader may edit it: theirs, while they may comment.
    pub editable: bool,
    /// Whether its author changed it after writing it.
    pub edited: bool,
    /// The first ones under it; a reply has none.
    pub replies: Thread,
}

impl CommentView {
    /// Its date, and that it was edited, as it says them.
    pub(crate) fn dated(&self) -> String {
        if self.edited {
            format!("{} · editado", self.created_label)
        } else {
            self.created_label.clone()
        }
    }
}

/// The six reactions to a publication, one per person (S10 of
/// `odd/tasks/muro-interaccion.md`), in the order they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reaction {
    Like,
    Love,
    Clap,
    Party,
    Laugh,
    Wow,
}

impl Reaction {
    pub const ALL: [Self; 6] = [
        Self::Like,
        Self::Love,
        Self::Clap,
        Self::Party,
        Self::Laugh,
        Self::Wow,
    ];

    /// How it is stored and asked for (`post_reactions.kind`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Like => "like",
            Self::Love => "love",
            Self::Clap => "clap",
            Self::Party => "party",
            Self::Laugh => "laugh",
            Self::Wow => "wow",
        }
    }

    pub fn emoji(self) -> &'static str {
        match self {
            Self::Like => "👍",
            Self::Love => "❤️",
            Self::Clap => "👏",
            Self::Party => "🎉",
            Self::Laugh => "😂",
            Self::Wow => "😮",
        }
    }

    /// What it is called, for who does not see the emoji.
    pub fn label(self) -> &'static str {
        match self {
            Self::Like => "Me gusta",
            Self::Love => "Me encanta",
            Self::Clap => "Aplausos",
            Self::Party => "Festejo",
            Self::Laugh => "Me divierte",
            Self::Wow => "Me asombra",
        }
    }

    /// The one of that [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

/// How many people reacted to a publication with `kind`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionCount {
    pub kind: Reaction,
    pub count: i64,
}

/// A wall post or news item as shown in a feed, with its comments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct PostView {
    pub id: Uuid,
    pub kind: String,
    pub title: Option<String>,
    pub body: String,
    pub author_name: String,
    /// The author's own department, if any.
    pub author_department: Option<Uuid>,
    /// Its stored audience (none: the whole company); only for the server's
    /// second pass, never in the answer.
    #[serde(skip)]
    pub audience_id: Option<Uuid>,
    /// Whom it is addressed to, as its reader may see it.
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub audience: AudienceLabel,
    /// Whether its reader wrote it: they may delete it. Never one that
    /// announces a recognition, whoever gave it (S12).
    pub own: bool,
    /// Whether its reader may edit it: theirs, while they may publish one
    /// like it.
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub editable: bool,
    pub pinned: bool,
    pub created_label: String,
    /// Whether its author changed it after publishing it.
    pub edited: bool,
    /// How many comments it has, with their replies.
    pub comment_count: i64,
    /// How many people viewed it ([`record_views`]).
    pub views: i64,
    /// Whether its reader may ask who ([`post_readers`]): its author, whoever
    /// gave the recognition that it announces too, or whoever moderates (S9).
    pub readers: bool,
    /// Whether its reader's view is still to be recorded: never its author's.
    pub unseen: bool,
    // Fetched in a second server-side pass; skipped by the row derive.
    /// Its poll ([`vote_poll`]); a news item has none.
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub poll: Option<PollView>,
    /// Those somebody reacted with, in the order of [`Reaction::ALL`].
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub reactions: Vec<ReactionCount>,
    /// Its reader's.
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub my_reaction: Option<Reaction>,
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub comments: Thread,
}

impl PostView {
    /// Its date, and that it was edited, as its card says them.
    pub(crate) fn dated(&self) -> String {
        if self.edited {
            format!("{} · editada", self.created_label)
        } else {
            self.created_label.clone()
        }
    }

    /// How many people reacted to it.
    pub(crate) fn reaction_count(&self) -> i64 {
        self.reactions.iter().map(|of| of.count).sum()
    }

    /// The title an edit may change: a news item's, when it has one.
    pub(crate) fn news_title(&self) -> Option<&str> {
        self.title.as_deref().filter(|_| self.kind == "news")
    }
}

/// One page of a feed, as its reader may see it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedPage {
    /// In the first page every pinned one, the last one pinned first; then,
    /// in each, at most [`crate::people::PAGE_SIZE`] of the rest, the last
    /// one published first; [`FEED_AGAIN_MAX`] when it is read again.
    pub rows: Vec<PostView>,
    /// Every one its reader reads, the pinned ones too.
    pub total: u64,
    /// Where the next page starts: after the publication of this place
    /// (`posts.seq`). `None`: this is the last one.
    pub next: Option<i64>,
}

/// The most a feed brings when it is read again, besides the pinned ones:
/// ten pages.
pub const FEED_AGAIN_MAX: i64 = 10 * crate::people::PAGE_SIZE;

/// Whether `a` and `b` say the same, whatever the spaces around them and
/// the end of their lines (a form sent before the page is ready ends them
/// with `\r\n`).
pub(crate) fn same_text(a: &str, b: &str) -> bool {
    a.trim().lines().eq(b.trim().lines())
}

/// A page of the wall feed: kind='post', the posts its reader may read (see
/// the module); the first one, or the one that starts after `after`
/// ([`FeedPage::next`]). Any other `after` only says where to start: nothing
/// else is read.
#[server]
pub async fn wall_feed(after: Option<i64>) -> Result<FeedPage, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::WallView)?;
    let pool = pool().await?;
    let now = request_instant().await;
    schedule::ssr::come_out(&mut *pool.acquire().await?, user.tenant_id, now).await?;
    let mut page = db::feed_for(&pool, &user, "post", after).await?;
    db::mark_allowed(&grants, &mut page.rows);
    polls::ssr::attach_polls(&pool, &user, now, &mut page.rows).await?;
    Ok(page)
}

/// A page of the news feed: kind='news', as [`wall_feed`].
#[server]
pub async fn news_feed(after: Option<i64>) -> Result<FeedPage, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::NewsView)?;
    let pool = pool().await?;
    let mut page = db::feed_for(&pool, &user, "news", after).await?;
    db::mark_allowed(&grants, &mut page.rows);
    Ok(page)
}

/// The feed read again, of Noticias (`news`) or of the wall: from the top
/// down to the publication of the place `down_to` ([`FeedPage::next`]), in
/// one answer; at least a page, and only the first one when that is more
/// than [`FEED_AGAIN_MAX`]. Each thread of `opened` comes down to where it
/// was open, at most [`THREAD_AGAIN_MAX`] of it.
#[server]
pub async fn feed_again(
    news: bool,
    down_to: i64,
    // An empty one is not sent.
    #[server(default)] opened: Vec<Opened>,
) -> Result<FeedPage, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    let (kind, permission) = if news {
        ("news", Permission::NewsView)
    } else {
        ("post", Permission::WallView)
    };
    grants.check(permission)?;
    let pool = pool().await?;
    let now = request_instant().await;
    if !news {
        schedule::ssr::come_out(&mut *pool.acquire().await?, user.tenant_id, now).await?;
    }
    let mut page = db::feed_again_for(&pool, &user, kind, down_to, &opened).await?;
    db::mark_allowed(&grants, &mut page.rows);
    if !news {
        polls::ssr::attach_polls(&pool, &user, now, &mut page.rows).await?;
    }
    Ok(page)
}

/// The comments of a post after the place `after` ([`Thread::next`]), or,
/// with `comment_id`, the replies to that one of its comments: the next
/// [`MORE_COMMENTS`], for whoever reads the post in its feed.
#[server]
pub async fn more_comments(
    post_id: String,
    comment_id: Option<String>,
    after: i64,
) -> Result<Thread, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let (Ok(post_id), Ok(comment_id)) = (
        Uuid::parse_str(post_id.trim()),
        comment_id.map(|id| Uuid::parse_str(id.trim())).transpose(),
    ) else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let thread = db::more_comments_for(&pool, &user, &grants, post_id, comment_id, after).await;
    crate::leaves::failures::masked("more_comments", user.tenant_id, thread)
}

/// Creates a wall post or a news item. News is admin-only; posts come
/// from any employee with an active legajo. `audience` is an
/// [`Audience::to_field`] (none: the whole company, for the forms that
/// offer no audience). `pinned` only applies to news (ignored for posts).
///
/// `department_id` is how a page loaded before audiences by segment says
/// which área it is for, and it sends no `audience`: the request is refused
/// ([`OLD_FORM`]), never published to the whole company.
///
/// `poll` is a [`NewPoll::to_field`] (none: without one), only of a wall
/// post without a `title`, whose `body` may then be blank.
///
/// `publish_at` is the day and the hour it comes out, on the clock of the
/// company (`aaaa-mm-ddThh:mm`; none, or a blank one: now), only of a wall
/// post without a `title` ([`schedule`]).
// Each argument is a field of the forms that publish.
#[allow(clippy::too_many_arguments)]
#[server]
pub async fn create_post(
    kind: String,
    body: String,
    title: Option<String>,
    audience: Option<String>,
    pinned: Option<String>,
    // A blank one arrives as none and is published: on that page it was
    // «Toda la comunidad», so its author chose the whole company.
    department_id: Option<String>,
    poll: Option<String>,
    publish_at: Option<String>,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    if department_id.is_some() {
        return Err(ServerFnError::new(OLD_FORM));
    }
    let pool = pool().await?;
    // The composers post the literal kind; anything else never lands. A
    // news item is checked where it is written (Administrador only).
    let kind = match kind.trim() {
        "post" => {
            grants.check_own(Permission::WallPost)?;
            "post"
        }
        "news" => "news",
        _ => return Err(ServerFnError::new("Tipo de publicación inválido.")),
    };
    let audience = Audience::from_field(audience.as_deref()).map_err(ServerFnError::new)?;
    // An unchecked checkbox sends nothing; a checked one sends its value.
    let pinned = matches!(pinned.as_deref(), Some("true") | Some("on"));
    let publish_at = publish_at.filter(|at| !at.trim().is_empty());
    let titled = title
        .as_deref()
        .is_some_and(|title| !title.trim().is_empty());
    let poll = NewPoll::from_field(poll.as_deref()).map_err(ServerFnError::new)?;
    let now = request_instant().await;
    if kind == "post" && publish_at.is_none() {
        // What was for before goes under it.
        schedule::ssr::come_out(&mut *pool.acquire().await?, user.tenant_id, now).await?;
    }
    let created = match (publish_at, poll) {
        (_, Some(_)) if kind == "news" => return Err(ServerFnError::new(polls::ssr::IN_NEWS)),
        (_, Some(_)) if titled => return Err(ServerFnError::new(polls::ssr::TITLED)),
        (Some(_), _) if kind == "news" => return Err(ServerFnError::new(schedule::ssr::IN_NEWS)),
        (Some(_), _) if titled => return Err(ServerFnError::new(schedule::ssr::TITLED)),
        (Some(at), poll) => {
            let poll = poll.as_ref();
            schedule::ssr::schedule_for(&pool, &user, &body, &audience, poll, &at, now).await
        }
        (None, None) => {
            db::create_post_for(&pool, &user, kind, &body, title, Some(&audience), pinned).await
        }
        (None, Some(poll)) => {
            polls::ssr::create_poll_for(&pool, &user, &body, &audience, &poll, now).await
        }
    };
    crate::leaves::failures::masked("create_post", user.tenant_id, created)
}

/// Reacts to a post with `kind`, one of the six ([`Reaction::key`]): it
/// replaces the reaction the signed-in employee had, and the same one again
/// removes it (one reaction per employee per post).
#[server]
pub async fn toggle_reaction(post_id: String, kind: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallReact)?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let Some(kind) = Reaction::from_key(&kind) else {
        return Err(ServerFnError::new("Esa reacción no existe."));
    };
    let reacted = db::toggle_reaction_for(&pool, &user, post_id, kind).await;
    crate::leaves::failures::masked("toggle_reaction", user.tenant_id, reacted)
}

/// Adds a comment to a post: any authenticated user with an active
/// legajo; the body follows the module-wide non-empty rule. With `parent_id`,
/// a comment of that post, it is a reply to it; there is one level of them,
/// so a reply to a reply goes beside that one. The comment, as the feed says
/// it to them: the page has it though it cannot read that one.
#[server]
pub async fn add_comment(
    post_id: String,
    body: String,
    parent_id: Option<String>,
) -> Result<CommentView, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallReact)?;
    let pool = pool().await?;
    let (Ok(post_id), Ok(parent_id)) = (
        Uuid::parse_str(post_id.trim()),
        parent_id.map(|id| Uuid::parse_str(id.trim())).transpose(),
    ) else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let mut comment = match parent_id {
        None => db::add_comment_for(&pool, &user, post_id, &body).await?,
        Some(parent) => db::add_reply_for(&pool, &user, post_id, parent, &body).await?,
    };
    db::mark_comment_editable(&grants, &mut comment);
    Ok(comment)
}

/// Changes the text of a publication of the wall or of the news, and the
/// `title` of a news item that has one: only its author (S8), while they may
/// publish one like it, and never one that announces a recognition (S12). Its
/// audience, its place in the feed and the rest stay; with a poll the text
/// may be left blank. The same again is not an edit.
///
/// `poll` is a [`NewPoll::to_field`] (none: it stays as it is), the poll of
/// the publication from now on: only while nobody voted and it is open, and
/// under the rules of a new one. Refused, the text is not changed either.
/// The poll as the feed says it to its author since, when there is one.
#[server]
pub async fn edit_post(
    post_id: String,
    body: String,
    title: Option<String>,
    poll: Option<String>,
) -> Result<Option<PollView>, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let edit = db::Edit {
        body: &body,
        title: title.as_deref(),
        poll: NewPoll::from_field(poll.as_deref()).map_err(ServerFnError::new)?,
        now: request_instant().await,
    };
    let edited = db::edit_post_for(&pool, &user, &grants, post_id, edit).await;
    crate::leaves::failures::masked("edit_post", user.tenant_id, edited)
}

/// Pins a publication of the wall or of the news, or unpins it when `pinned`
/// is false: whoever holds «Moderar el muro» (S8), theirs, somebody else's or
/// one that announces a recognition. The last one pinned goes first (S12);
/// one that already is as asked stays as it was.
#[server]
pub async fn pin_post(post_id: String, pinned: bool) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let done = db::pin_post_for(&pool, &user, &grants, post_id, pinned).await;
    crate::leaves::failures::masked("pin_post", user.tenant_id, done)
}

/// Deletes a publication of the wall or of the news, with its comments, its
/// reactions, its views, its poll and its audience: its author, or whoever holds
/// «Moderar el muro» (S8). One that announces a recognition, only the latter
/// (S12).
#[server]
pub async fn delete_post(post_id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let deleted = db::delete_post_for(&pool, &user, &grants, post_id).await;
    crate::leaves::failures::masked("delete_post", user.tenant_id, deleted)
}

/// Changes the text of a comment: only its author (S8), while they may
/// comment. Its place among the others stays. The same text again is not an
/// edit.
#[server]
pub async fn edit_comment(comment_id: String, body: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(comment_id) = Uuid::parse_str(comment_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let edited = db::edit_comment_for(&pool, &user, &grants, comment_id, &body).await;
    crate::leaves::failures::masked("edit_comment", user.tenant_id, edited)
}

/// Deletes a comment, with its replies, or a reply: its author, or whoever
/// holds «Moderar el muro» (S8).
#[server]
pub async fn delete_comment(comment_id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(comment_id) = Uuid::parse_str(comment_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let deleted = db::delete_comment_for(&pool, &user, &grants, comment_id).await;
    crate::leaves::failures::masked("delete_comment", user.tenant_id, deleted)
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        same_text, Audience, AudienceLabel, CommentView, FeedPage, Opened, PostView, Reaction,
        ReactionCount, Thread, COMMENT_NOT_FOUND, FEED_AGAIN_MAX, FIRST_COMMENTS, FIRST_REPLIES,
        MORE_COMMENTS, NOT_FOUND, THREAD_AGAIN_MAX,
    };
    use crate::auth::access::ssr::request_instant;
    use crate::auth::AuthUser;
    use crate::comms::polls::ssr::{edit_poll, polls_of};
    use crate::comms::schedule::ssr::come_out;
    use crate::comms::{NewPoll, PollView};
    use crate::leaves::clock::time_zone_in;
    use crate::people::PAGE_SIZE;
    use crate::permissions::roles::DENIED;
    use crate::permissions::ssr::{over_company, AdminOnly, Grants};
    use crate::permissions::Permission;
    use crate::segments::audience::ssr as audiences;
    use chrono::{DateTime, Utc};
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgExecutor, PgPool};
    use std::collections::BTreeMap;
    use uuid::Uuid;

    /// The shared feed SELECT: a post joined with its author (name + the
    /// author's department). Timestamps are rendered server-side (the wasm
    /// build has no clock), in the zone `$5`: the company's. A scheduled one
    /// is dated when it was for.
    ///
    /// Tenant isolation: callers filter `p.tenant_id`; joins only take rows
    /// of the post's own tenant (no composite FK prevents a cross-tenant
    /// link, so the query must not rely on it).
    const POST_SELECT: &str = "\
        SELECT p.id, p.seq, p.kind, p.title, p.body, \
               (e.first_name || ' ' || e.last_name) AS author_name, \
               e.department_id AS author_department, \
               p.audience_id, \
               COALESCE(p.author_id = $2 AND NOT p.automatic, FALSE) AS own, \
               p.pinned, \
               to_char(COALESCE(p.publish_at, p.created_at) AT TIME ZONE $5, 'DD/MM HH24:MI') \
                   AS created_label, \
               p.edited_at IS NOT NULL AS edited, \
               (SELECT count(*) FROM post_comments c \
                WHERE c.post_id = p.id AND c.tenant_id = p.tenant_id) AS comment_count, \
               (SELECT count(*) FROM post_views v \
                WHERE v.post_id = p.id AND v.tenant_id = p.tenant_id) AS views, \
               COALESCE(p.author_id = $2, FALSE) AS readers, \
               COALESCE(p.author_id <> $2 AND NOT EXISTS \
                   (SELECT 1 FROM post_views v \
                    WHERE v.post_id = p.id AND v.tenant_id = p.tenant_id \
                      AND v.employee_id = $2), FALSE) AS unseen \
        FROM posts p \
        JOIN employees e ON e.id = p.author_id AND e.tenant_id = p.tenant_id";

    /// Whether the legajo `employee` (a parameter, NULL without one) reads
    /// post `p` of their company: addressed to everybody, theirs (S10), or
    /// to an audience they are in.
    fn reads(employee: &str) -> String {
        let in_audience =
            audiences::in_audience("r", &audiences::stored("p.tenant_id", "p.audience_id"));
        format!(
            "(p.audience_id IS NULL OR p.author_id = {employee} \
              OR EXISTS (SELECT 1 FROM employees r \
                         WHERE r.id = {employee} AND r.tenant_id = p.tenant_id \
                           AND r.status = 'active' AND {in_audience}))"
        )
    }

    /// Whether a reader sees post `p` of their company, in the feed or by its
    /// id: every one when `whole` (Administrador), those the legajo
    /// `employee` reads ([`reads`]) otherwise; and never a scheduled one that
    /// has not come out, not even its author, who has it in «Programadas»
    /// ([`super::schedule`]).
    pub(super) fn sees(whole: &str, employee: &str) -> String {
        format!("(p.seq IS NOT NULL AND ({whole} OR {}))", reads(employee))
    }

    /// The post `$1` of company `$2` its reader [`sees`]: `$3`, whether every
    /// one, and `$4`, their legajo.
    pub(super) fn visible_post() -> String {
        format!(
            "posts p WHERE p.id = $1 AND p.tenant_id = $2 AND {}",
            sees("$3", "$4")
        )
    }

    /// Whether the legajo `$4` of [`visible_post`] wrote it: never one that
    /// announces a recognition (S12).
    const OWN: &str = "COALESCE(p.author_id = $4 AND NOT p.automatic, FALSE)";

    /// A post and its place in the feed, which only [`FeedPage::next`] says.
    #[derive(sqlx::FromRow)]
    struct PostRow {
        seq: i64,
        #[sqlx(flatten)]
        post: PostView,
    }

    /// A comment as it is read, without its replies.
    #[derive(sqlx::FromRow)]
    struct CommentRow {
        id: Uuid,
        seq: i64,
        parent_id: Option<Uuid>,
        author_name: String,
        body: String,
        created_label: String,
        own: bool,
        edited: bool,
    }

    impl From<CommentRow> for CommentView {
        /// What may be edited is [`mark_comment_editable`]'s.
        fn from(row: CommentRow) -> Self {
            CommentView {
                id: row.id,
                seq: row.seq,
                parent: row.parent_id,
                author_name: row.author_name,
                body: row.body,
                created_label: row.created_label,
                own: row.own,
                editable: false,
                edited: row.edited,
                replies: Thread::default(),
            }
        }
    }

    /// A comment in its thread: the publication, or the comment it is a
    /// reply to.
    #[derive(sqlx::FromRow)]
    struct ThreadRow {
        thread: Uuid,
        /// How many there are in it, from where it is read.
        total: i64,
        #[sqlx(flatten)]
        comment: CommentRow,
    }

    /// The [`CommentRow`]s of `comments`, those of the table or some of
    /// them, as the legajo `$3` reads them, dated in the zone `$4`; and the
    /// columns `also` of each. The join only takes authors of the comment's
    /// own tenant.
    fn select_comments(comments: &str, also: &str) -> String {
        format!(
            "SELECT {also} c.id, c.seq, c.parent_id, \
                    (e.first_name || ' ' || e.last_name) AS author_name, \
                    c.body, \
                    to_char(c.created_at AT TIME ZONE $4, 'DD/MM HH24:MI') AS created_label, \
                    COALESCE(c.author_id = $3, FALSE) AS own, \
                    c.edited_at IS NOT NULL AS edited \
             FROM {comments} c \
             JOIN employees e ON e.id = c.author_id AND e.tenant_id = c.tenant_id"
        )
    }

    /// What publishing one of `kind` asks for, and so editing it.
    fn publishing(kind: &str) -> Permission {
        if kind == "news" {
            Permission::NewsPublish
        } else {
            Permission::WallPost
        }
    }

    /// What reading the feed of `kind` asks for.
    pub(super) fn reading(kind: &str) -> Permission {
        if kind == "news" {
            Permission::NewsView
        } else {
            Permission::WallView
        }
    }

    /// Marks what the reader of `posts`, who holds `grants`, may do with
    /// them: edit, as [`edit_post_for`] and [`edit_comment_for`] answer,
    /// theirs, while they may publish or comment; and ask who viewed them, as
    /// `post_readers` answers, besides those of their own, when they moderate.
    pub fn mark_allowed(grants: &Grants, posts: &mut [PostView]) {
        let moderates = grants.holds(Permission::WallModerate);
        for post in posts {
            post.readers |= moderates;
            post.editable = post.own && grants.holds(publishing(&post.kind));
            mark_thread_editable(grants, &mut post.comments);
        }
    }

    /// [`mark_allowed`] of each comment of a thread.
    fn mark_thread_editable(grants: &Grants, thread: &mut Thread) {
        for comment in &mut thread.rows {
            mark_comment_editable(grants, comment);
        }
    }

    /// [`mark_allowed`] of one comment, and of its replies.
    pub fn mark_comment_editable(grants: &Grants, comment: &mut CommentView) {
        comment.editable = comment.own && grants.holds(Permission::WallReact);
        mark_thread_editable(grants, &mut comment.replies);
    }

    /// What is read of a feed.
    #[derive(Clone, Copy)]
    enum Part {
        /// The first page, or the one that starts after a place.
        Page(Option<i64>),
        /// From the top down to a place.
        DownTo(i64),
    }

    /// A page of the feed of one kind: `post` (muro) or `news` (noticias),
    /// of the caller's tenant only: every one for Administrador, those they
    /// read ([`reads`]) for anyone else, and so the total. The first one
    /// (without `after`) leads with every pinned one, the last one pinned
    /// first; no other has any. The first comments ride along
    /// ([`attach_comments`]): they are visible to everyone who can see the
    /// post. What may be done with each is [`mark_allowed`]'s.
    pub async fn feed_for(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
        after: Option<i64>,
    ) -> Result<FeedPage, ServerFnError> {
        read_feed(pool, user, kind, Part::Page(after), &[]).await
    }

    /// [`super::feed_again`] for `user`: as the first page of [`feed_for`],
    /// but down to the place `down_to`, and each thread of `opened` down to
    /// its own.
    pub async fn feed_again_for(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
        down_to: i64,
        opened: &[Opened],
    ) -> Result<FeedPage, ServerFnError> {
        read_feed(pool, user, kind, Part::DownTo(down_to), opened).await
    }

    async fn read_feed(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
        part: Part,
        opened: &[Opened],
    ) -> Result<FeedPage, ServerFnError> {
        let whole = over_company(user, reading(kind));
        let kept = format!(
            "{POST_SELECT} WHERE p.kind = $1 AND p.tenant_id = $3 AND {}",
            sees("$4", "$2")
        );
        // The pinned ones, the rest, the total and the comments of one
        // snapshot: one pinned or unpinned between two reads is neither twice
        // nor missing.
        let mut tx = pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let zone = time_zone_in(&mut tx, user.tenant_id).await?;
        let (after, size) = match part {
            Part::Page(after) => (after, PAGE_SIZE),
            Part::DownTo(floor) => {
                let loaded: i64 = sqlx::query_scalar(&format!(
                    "SELECT count(*) FROM \
                     ({kept} AND NOT p.pinned AND p.seq >= $6 LIMIT $7) loaded"
                ))
                .bind(kind)
                .bind(user.employee_id)
                .bind(user.tenant_id)
                .bind(whole)
                .bind(&zone)
                .bind(floor)
                .bind(FEED_AGAIN_MAX + 1)
                .fetch_one(&mut *tx)
                .await?;
                let size = if loaded > FEED_AGAIN_MAX {
                    PAGE_SIZE
                } else {
                    loaded.max(PAGE_SIZE)
                };
                (None, size)
            }
        };
        let mut posts = Vec::new();
        if after.is_none() {
            let sql = format!("{kept} AND p.pinned ORDER BY p.pin_seq DESC");
            posts = sqlx::query_as::<_, PostView>(&sql)
                .bind(kind)
                .bind(user.employee_id)
                .bind(user.tenant_id)
                .bind(whole)
                .bind(&zone)
                .fetch_all(&mut *tx)
                .await?;
        }
        // One row more says whether a next page exists.
        let mut rest = sqlx::query_as::<_, PostRow>(&format!(
            "{kept} AND NOT p.pinned AND ($6::bigint IS NULL OR p.seq < $6) \
             ORDER BY p.seq DESC LIMIT $7"
        ))
        .bind(kind)
        .bind(user.employee_id)
        .bind(user.tenant_id)
        .bind(whole)
        .bind(&zone)
        .bind(after)
        .bind(size + 1)
        .fetch_all(&mut *tx)
        .await?;
        let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM ({kept}) kept"))
            .bind(kind)
            .bind(user.employee_id)
            .bind(user.tenant_id)
            .bind(whole)
            .bind(&zone)
            .fetch_one(&mut *tx)
            .await?;
        let more = rest.len() > size as usize;
        rest.truncate(size as usize);
        let next = rest.last().filter(|_| more).map(|last| last.seq);
        posts.extend(rest.into_iter().map(|row| row.post));
        attach_comments(&mut tx, user, &zone, opened, &mut posts).await?;
        tx.commit().await?;
        attach_audiences(pool, user, &mut posts).await?;
        attach_reactions(pool, user, &mut posts).await?;
        Ok(FeedPage {
            rows: posts,
            total: total.max(0) as u64,
            next,
        })
    }

    /// Says whom each post is addressed to, as `user` may see it, in one
    /// extra query.
    async fn attach_audiences(
        pool: &PgPool,
        user: &AuthUser,
        posts: &mut [PostView],
    ) -> Result<(), ServerFnError> {
        let ids: Vec<Uuid> = posts.iter().filter_map(|post| post.audience_id).collect();
        let mut labels = audiences::labels(pool, user, &ids).await?;
        for post in posts {
            post.audience = match post.audience_id {
                None => AudienceLabel::Everyone,
                Some(id) => labels.remove(&id).unwrap_or_default(),
            };
        }
        Ok(())
    }

    /// Says how many people reacted to each post with each of the six, and
    /// which one is `user`'s, in one extra query. Only reactions of their
    /// tenant are taken, as [`attach_comments`] does.
    async fn attach_reactions(
        pool: &PgPool,
        user: &AuthUser,
        posts: &mut [PostView],
    ) -> Result<(), ServerFnError> {
        let post_ids: Vec<Uuid> = posts.iter().map(|post| post.id).collect();
        let rows: Vec<(Uuid, String, i64, bool)> = sqlx::query_as(
            "SELECT post_id, kind, COUNT(*), COALESCE(bool_or(employee_id = $3), FALSE) \
             FROM post_reactions \
             WHERE post_id = ANY($1) AND tenant_id = $2 \
             GROUP BY post_id, kind",
        )
        .bind(&post_ids)
        .bind(user.tenant_id)
        .bind(user.employee_id)
        .fetch_all(pool)
        .await?;
        let mut by_post: BTreeMap<(Uuid, &str), (i64, bool)> = BTreeMap::new();
        for (post_id, kind, count, mine) in &rows {
            by_post.insert((*post_id, kind), (*count, *mine));
        }
        for post in posts {
            for kind in Reaction::ALL {
                if let Some((count, mine)) = by_post.remove(&(post.id, kind.key())) {
                    post.reactions.push(ReactionCount { kind, count });
                    if mine {
                        post.my_reaction = Some(kind);
                    }
                }
            }
        }
        Ok(())
    }

    /// Attaches to each post its first comments, dated in `zone`, and to each
    /// of those its first replies; of the threads of `opened`, every one down
    /// to where it was open.
    async fn attach_comments(
        conn: &mut PgConnection,
        user: &AuthUser,
        zone: &str,
        opened: &[Opened],
        posts: &mut [PostView],
    ) -> Result<(), ServerFnError> {
        let post_ids: Vec<Uuid> = posts.iter().map(|post| post.id).collect();
        let first = Slice {
            after: None,
            size: FIRST_COMMENTS,
            opened,
        };
        let mut threads = threads(&mut *conn, user, zone, &post_ids, None, first).await?;
        attach_replies(conn, user, zone, opened, &post_ids, threads.values_mut()).await?;
        for post in posts {
            post.comments = threads.remove(&post.id).unwrap_or_default();
        }
        Ok(())
    }

    /// Attaches to each comment of `threads`, of the publications
    /// `post_ids`, its first replies, as [`attach_comments`].
    async fn attach_replies(
        conn: &mut PgConnection,
        user: &AuthUser,
        zone: &str,
        opened: &[Opened],
        post_ids: &[Uuid],
        threads_of: impl Iterator<Item = &mut Thread>,
    ) -> Result<(), ServerFnError> {
        let mut comments: Vec<&mut CommentView> =
            threads_of.flat_map(|thread| &mut thread.rows).collect();
        let ids: Vec<Uuid> = comments.iter().map(|comment| comment.id).collect();
        let first = Slice {
            after: None,
            size: FIRST_REPLIES,
            opened,
        };
        let mut replies = threads(conn, user, zone, post_ids, Some(&ids), first).await?;
        for comment in &mut comments {
            comment.replies = replies.remove(&comment.id).unwrap_or_default();
        }
        Ok(())
    }

    /// What is read of each of some threads.
    struct Slice<'a> {
        /// Only those after this place.
        after: Option<i64>,
        /// So many.
        size: i64,
        /// Or, of one of these, every one down to where it was open, at most
        /// [`THREAD_AGAIN_MAX`].
        opened: &'a [Opened],
    }

    /// A slice of the comments of each of the publications `posts`, or, with
    /// `comments`, of the replies to each of those that are of one of
    /// `posts`; without the replies to them. They go by `seq`, never by date:
    /// an edit, which rewrites the row, does not move one. Only comments (and
    /// authors) of `user`'s tenant are taken, so a row linked across tenants
    /// never surfaces. Who may read `posts` is the caller's to know.
    async fn threads(
        conn: &mut PgConnection,
        user: &AuthUser,
        zone: &str,
        posts: &[Uuid],
        comments: Option<&[Uuid]>,
        slice: Slice<'_>,
    ) -> Result<BTreeMap<Uuid, Thread>, ServerFnError> {
        // Said twice, a thread would come twice.
        let opened: BTreeMap<Uuid, i64> = slice
            .opened
            .iter()
            .map(|of| (of.thread, of.through))
            .collect();
        let (opened, through): (Vec<Uuid>, Vec<i64>) = opened.into_iter().unzip();
        let rows = sqlx::query_as::<_, ThreadRow>(&format!(
            "WITH placed AS ( \
                 SELECT c.*, COALESCE(c.parent_id, c.post_id) AS thread, \
                        row_number() OVER (PARTITION BY COALESCE(c.parent_id, c.post_id) \
                                           ORDER BY c.seq) AS place, \
                        count(*) OVER (PARTITION BY COALESCE(c.parent_id, c.post_id)) AS total \
                 FROM post_comments c \
                 WHERE c.post_id = ANY($1) AND c.tenant_id = $2 \
                   AND (($5::uuid[] IS NULL AND c.parent_id IS NULL) OR c.parent_id = ANY($5)) \
                   AND ($6::bigint IS NULL OR c.seq > $6)) \
             {} \
             LEFT JOIN unnest($8::uuid[], $9::bigint[]) AS o (thread, through) \
                    ON o.thread = c.thread \
             WHERE c.place <= $7 OR (c.seq <= o.through AND c.place <= $10) \
             ORDER BY c.seq",
            select_comments("placed", "c.thread, c.total,")
        ))
        .bind(posts)
        .bind(user.tenant_id)
        .bind(user.employee_id)
        .bind(zone)
        .bind(comments)
        .bind(slice.after)
        .bind(slice.size)
        .bind(&opened)
        .bind(&through)
        .bind(THREAD_AGAIN_MAX)
        .fetch_all(conn)
        .await?;
        let mut threads: BTreeMap<Uuid, Thread> = BTreeMap::new();
        for row in rows {
            let thread = threads.entry(row.thread).or_default();
            thread.rows.push(row.comment.into());
            thread.more = row.total - thread.rows.len() as i64;
            let last = thread.rows.last().map(|last| last.seq);
            thread.next = last.filter(|_| thread.more > 0);
        }
        Ok(threads)
    }

    /// [`super::more_comments`] for `user`, who holds `grants`: those of a
    /// publication they do not see are refused like those of one that does
    /// not exist. The replies to a comment that is not of that publication
    /// are none.
    pub async fn more_comments_for(
        pool: &PgPool,
        user: &AuthUser,
        grants: &Grants,
        post_id: Uuid,
        comment_id: Option<Uuid>,
        after: i64,
    ) -> Result<Thread, ServerFnError> {
        let mut conn = pool.acquire().await?;
        let kind: Option<String> =
            sqlx::query_scalar(&format!("SELECT p.kind FROM {}", visible_post()))
                .bind(post_id)
                .bind(user.tenant_id)
                .bind(over_company(user, Permission::WallView))
                .bind(user.employee_id)
                .fetch_optional(&mut *conn)
                .await?;
        let Some(kind) = kind else {
            return Err(ServerFnError::new(NOT_FOUND));
        };
        grants.check(reading(&kind))?;
        let zone = time_zone_in(&mut conn, user.tenant_id).await?;
        let next = Slice {
            after: Some(after),
            size: MORE_COMMENTS,
            opened: &[],
        };
        let of = comment_id.as_slice();
        let of = comment_id.is_some().then_some(of);
        let mut threads = threads(&mut conn, user, &zone, &[post_id], of, next).await?;
        if comment_id.is_none() {
            attach_replies(
                &mut conn,
                user,
                &zone,
                &[],
                &[post_id],
                threads.values_mut(),
            )
            .await?;
        }
        let mut thread = threads
            .remove(&comment_id.unwrap_or(post_id))
            .unwrap_or_default();
        mark_thread_editable(grants, &mut thread);
        Ok(thread)
    }

    /// Creates a post or news item under the module rules: the news
    /// channel is admin-only; every author needs an active legajo;
    /// bodies are non-empty and at most 2000 characters; the audience
    /// (none: the whole company) is one the author may choose and reaches
    /// somebody. Only news are published pinned. Refused, nothing is written.
    pub async fn create_post_for(
        pool: &PgPool,
        actor: &AuthUser,
        kind: &str,
        body: &str,
        title: Option<String>,
        audience: Option<&Audience>,
        pinned: bool,
    ) -> Result<Uuid, ServerFnError> {
        let mut tx = pool.begin().await?;
        let id = create_post_in(&mut tx, actor, kind, body, title, audience, pinned).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// The wall post, for the whole company, that announces a recognition
    /// `actor` gives, in its transaction. It is marked automatic: who gives
    /// it did not write it ([`delete_post_for`]).
    pub async fn announce_in(
        conn: &mut PgConnection,
        actor: &AuthUser,
        body: &str,
    ) -> Result<(), ServerFnError> {
        // What was for before goes under it.
        come_out(&mut *conn, actor.tenant_id, request_instant().await).await?;
        let id = create_post_in(&mut *conn, actor, "post", body, None, None, false).await?;
        sqlx::query("UPDATE posts SET automatic = TRUE WHERE id = $1 AND tenant_id = $2")
            .bind(id)
            .bind(actor.tenant_id)
            .execute(conn)
            .await?;
        Ok(())
    }

    /// What a publication says from an instant on.
    pub struct Edit<'a> {
        pub body: &'a str,
        /// Only of a news item that has one.
        pub title: Option<&'a str>,
        /// None: it stays as it is.
        pub poll: Option<NewPoll>,
        pub now: DateTime<Utc>,
    }

    /// [`super::edit_post`] for `actor`, who holds `grants`: one they do not
    /// see is refused like one that does not exist, and one they did not
    /// write, with the permission error, whoever they are; theirs, as
    /// publishing it today would be ([`super::create_post`]). Refused, or
    /// with nothing changed, nothing is written.
    pub async fn edit_post_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        post_id: Uuid,
        edit: Edit<'_>,
    ) -> Result<Option<PollView>, ServerFnError> {
        let mut tx = pool.begin().await?;
        // Locked: what is compared is what is written over, and nobody votes
        // meanwhile.
        let found: Option<(bool, String, Option<String>, String, bool)> = sqlx::query_as(&format!(
            "SELECT {OWN}, p.kind, p.title, p.body, p.has_poll FROM {} FOR UPDATE OF p",
            visible_post()
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((own, kind, old_title, old_body, has_poll)) = found else {
            return Err(ServerFnError::new(NOT_FOUND));
        };
        if !own {
            return Err(ServerFnError::new(DENIED));
        }
        grants.check_own(publishing(&kind))?;
        active_employee_id(&mut *tx, actor).await?;
        let body = validated_text(edit.body, has_poll)?;
        let title = match &old_title {
            Some(_) if kind == "news" => {
                let title = edit.title.unwrap_or_default().trim();
                if title.is_empty() {
                    return Err(ServerFnError::new("El título no puede estar vacío."));
                }
                Some(title.to_owned())
            }
            _ => old_title.clone(),
        };
        let words = |title: &Option<String>| title.clone().unwrap_or_default();
        let asks_other = match &edit.poll {
            Some(poll) => edit_poll(&mut tx, actor, post_id, poll, edit.now).await?,
            None => false,
        };
        let says_other =
            !same_text(&body, &old_body) || !same_text(&words(&title), &words(&old_title));
        if asks_other || says_other {
            sqlx::query(
                "UPDATE posts SET title = $3, body = $4, edited_at = now() \
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(actor.tenant_id)
            .bind(post_id)
            .bind(&title)
            .bind(&body)
            .execute(&mut *tx)
            .await?;
        }
        // Read before it is written for good, as [`super::vote_poll`] does.
        let ids = [post_id];
        let poll = polls_of(&mut tx, actor, edit.now, &ids, &ids).await?;
        tx.commit().await?;
        Ok(poll.into_values().next())
    }

    /// Whether `actor` wrote the comment `id`, and its text; the row stays
    /// locked. One on a post they do not see ([`sees`]) is refused like one
    /// that does not exist.
    async fn lock_comment(
        conn: &mut PgConnection,
        actor: &AuthUser,
        id: Uuid,
    ) -> Result<(bool, String), ServerFnError> {
        let found: Option<(bool, String)> = sqlx::query_as(&format!(
            "SELECT COALESCE(c.author_id = $4, FALSE), c.body \
             FROM post_comments c \
             JOIN posts p ON p.id = c.post_id AND p.tenant_id = c.tenant_id \
             WHERE c.id = $1 AND c.tenant_id = $2 AND {} \
             FOR UPDATE OF c",
            sees("$3", "$4")
        ))
        .bind(id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .fetch_optional(conn)
        .await?;
        found.ok_or_else(|| ServerFnError::new(COMMENT_NOT_FOUND))
    }

    /// [`super::edit_comment`] for `actor`, who holds `grants`: one they did
    /// not write is refused with the permission error, whoever they are;
    /// theirs, as commenting today would be. Refused, or with the same text,
    /// nothing is written.
    pub async fn edit_comment_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        id: Uuid,
        body: &str,
    ) -> Result<(), ServerFnError> {
        let mut tx = pool.begin().await?;
        let (own, old_body) = lock_comment(&mut tx, actor, id).await?;
        if !own {
            return Err(ServerFnError::new(DENIED));
        }
        grants.check_own(Permission::WallReact)?;
        active_employee_id(&mut *tx, actor).await?;
        let body = validated_comment_body(body)?;
        if same_text(&body, &old_body) {
            return Ok(());
        }
        sqlx::query(
            "UPDATE post_comments SET body = $3, edited_at = now() \
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(actor.tenant_id)
        .bind(id)
        .bind(&body)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// [`super::delete_comment`] for `actor`, who holds `grants`: one they
    /// see and may not delete is refused with the permission error, and
    /// nothing is written. Its replies go with it, whoever wrote them.
    pub async fn delete_comment_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        id: Uuid,
    ) -> Result<(), ServerFnError> {
        let mut tx = pool.begin().await?;
        let (own, _) = lock_comment(&mut tx, actor, id).await?;
        if !own {
            grants.check(Permission::WallModerate)?;
        }
        // Its replies first: nothing takes them with it, and none arrives
        // while it is locked.
        for delete in [
            "DELETE FROM post_comments WHERE tenant_id = $1 AND parent_id = $2",
            "DELETE FROM post_comments WHERE tenant_id = $1 AND id = $2",
        ] {
            sqlx::query(delete)
                .bind(actor.tenant_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// [`super::pin_post`] for `actor`, who holds `grants`: one they do not
    /// see is refused like one that does not exist, and one they see, without
    /// the permission, with its error. Refused, or already as asked, nothing
    /// is written.
    pub async fn pin_post_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        post_id: Uuid,
        pinned: bool,
    ) -> Result<(), ServerFnError> {
        let mut tx = pool.begin().await?;
        // Locked: pinned twice at once, it takes one place.
        let found: Option<bool> = sqlx::query_scalar(&format!(
            "SELECT p.pinned FROM {} FOR UPDATE OF p",
            visible_post()
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(is_pinned) = found else {
            return Err(ServerFnError::new(NOT_FOUND));
        };
        grants.check(Permission::WallModerate)?;
        if is_pinned != pinned {
            set_pin(&mut tx, actor.tenant_id, post_id, pinned).await?;
            tx.commit().await?;
        }
        Ok(())
    }

    /// Pins the publication `id` of `tenant_id` above every other pinned one,
    /// or unpins it.
    async fn set_pin(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Uuid,
        pinned: bool,
    ) -> Result<(), ServerFnError> {
        sqlx::query(
            "UPDATE posts SET pinned = $3, \
                 pin_seq = CASE WHEN $3 THEN nextval('posts_pin_seq') END \
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(id)
        .bind(pinned)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// [`super::delete_post`] for `actor`, who holds `grants`: one they do
    /// not see is refused like one that does not exist, and one they see and
    /// may not delete, with the permission error. Everything goes in one
    /// transaction, or nothing does.
    pub async fn delete_post_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        post_id: Uuid,
    ) -> Result<(), ServerFnError> {
        let mut tx = pool.begin().await?;
        // Locked: no comment, reaction, view nor vote arrives while it is
        // deleted.
        let found: Option<(bool, Option<Uuid>)> = sqlx::query_as(&format!(
            "SELECT {OWN}, p.audience_id FROM {} FOR UPDATE OF p",
            visible_post()
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((own, audience_id)) = found else {
            return Err(ServerFnError::new(NOT_FOUND));
        };
        if !own {
            grants.check(Permission::WallModerate)?;
        }
        delete_in(&mut tx, actor.tenant_id, post_id, audience_id).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Deletes the publication `post_id` of `tenant_id`, locked by the
    /// caller's transaction, with everything it has and its audience.
    pub(super) async fn delete_in(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        post_id: Uuid,
        audience_id: Option<Uuid>,
    ) -> Result<(), ServerFnError> {
        for delete in [
            "DELETE FROM poll_votes WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM poll_options WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM polls WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM post_views WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM post_reactions WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM post_comments WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM posts WHERE tenant_id = $1 AND id = $2",
        ] {
            sqlx::query(delete)
                .bind(tenant_id)
                .bind(post_id)
                .execute(&mut *conn)
                .await?;
        }
        if let Some(audience_id) = audience_id {
            audiences::discard(conn, tenant_id, audience_id).await?;
        }
        Ok(())
    }

    /// [`create_post_for`] inside the caller's transaction.
    pub async fn create_post_in(
        conn: &mut PgConnection,
        actor: &AuthUser,
        kind: &str,
        body: &str,
        title: Option<String>,
        audience: Option<&Audience>,
        pinned: bool,
    ) -> Result<Uuid, ServerFnError> {
        if !matches!(kind, "post" | "news") {
            return Err(ServerFnError::new("Tipo de publicación inválido."));
        }
        // The institutional channel is admin-only.
        if kind == "news" {
            const { AdminOnly::new(Permission::NewsPublish) }.check(actor)?;
        }
        let author_id = active_employee_id(&mut *conn, actor).await?;
        let body = validated_post_body(body)?;
        let title = title
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let post = NewPost {
            author_id,
            kind,
            title: title.as_deref(),
            body: &body,
            has_poll: false,
            publish_at: None,
        };
        let id = insert_post(&mut *conn, actor, post, audience).await?;
        // Only the news are published pinned; a wall post is pinned later,
        // from its menu.
        if kind == "news" && pinned {
            set_pin(conn, actor.tenant_id, id, true).await?;
        }
        Ok(id)
    }

    /// A publication already checked, to be written.
    pub(super) struct NewPost<'a> {
        pub author_id: Uuid,
        pub kind: &'a str,
        pub title: Option<&'a str>,
        /// Blank only when it has a poll.
        pub body: &'a str,
        pub has_poll: bool,
        /// When it comes out; none: now.
        pub publish_at: Option<DateTime<Utc>>,
    }

    /// Writes `post`, addressed to `audience` ([`create_post_for`]): its id.
    /// It takes the next place in the feed, unless it is to come out later.
    pub(super) async fn insert_post(
        conn: &mut PgConnection,
        actor: &AuthUser,
        post: NewPost<'_>,
        audience: Option<&Audience>,
    ) -> Result<Uuid, ServerFnError> {
        let audience_id = match audience {
            None => None,
            Some(audience) => audiences::publish_to(&mut *conn, actor, audience).await?,
        };
        let id = sqlx::query_scalar(
            "INSERT INTO posts \
                 (tenant_id, author_id, kind, title, body, audience_id, has_poll, \
                  publish_at, seq) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, \
                     CASE WHEN $8::timestamptz IS NULL THEN nextval('posts_seq') END) \
             RETURNING id",
        )
        .bind(actor.tenant_id)
        .bind(post.author_id)
        .bind(post.kind)
        .bind(post.title)
        .bind(post.body)
        .bind(audience_id)
        .bind(post.has_poll)
        .bind(post.publish_at)
        .fetch_one(conn)
        .await?;
        Ok(id)
    }

    /// [`super::toggle_reaction`] for `actor`, with an active legajo as for
    /// commenting (the (post, employee) primary key makes duplicates
    /// impossible). A post the actor cannot see (another tenant's, or for an
    /// audience they are not in) is rejected exactly like a nonexistent one,
    /// so the reaction always carries the post's tenant (= the actor's).
    pub async fn toggle_reaction_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        kind: Reaction,
    ) -> Result<(), ServerFnError> {
        let employee_id = active_employee_id(pool, actor).await?;
        ensure_post_visible(pool, actor, post_id).await?;
        // The reaction they had stays locked, even when it is this one and
        // nothing is written: of two requests at once, one goes after the
        // other.
        let mut tx = pool.begin().await?;
        let set = sqlx::query(
            "INSERT INTO post_reactions AS r (tenant_id, post_id, employee_id, kind) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (post_id, employee_id) DO UPDATE SET kind = EXCLUDED.kind \
             WHERE r.kind <> EXCLUDED.kind",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(employee_id)
        .bind(kind.key())
        .execute(&mut *tx)
        .await?;
        if set.rows_affected() == 0 {
            sqlx::query(
                "DELETE FROM post_reactions \
                 WHERE post_id = $1 AND employee_id = $2 AND tenant_id = $3",
            )
            .bind(post_id)
            .bind(employee_id)
            .bind(actor.tenant_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Adds a comment to a post: any authenticated user with an active
    /// legajo; bodies follow the module-wide non-empty rule. A post the
    /// actor cannot see (another tenant's, or for an audience they are not
    /// in) is rejected exactly like a nonexistent one, so the comment always
    /// carries the post's tenant (= the actor's). The comment, as they read
    /// it; whether they may edit it is [`mark_comment_editable`]'s.
    pub async fn add_comment_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        body: &str,
    ) -> Result<CommentView, ServerFnError> {
        write_comment(pool, actor, post_id, None, body).await
    }

    /// Adds a reply to `parent`, a comment of `post_id` or a reply to one,
    /// beside which it goes, under the rules of [`add_comment_for`]. One that
    /// is not of that post is refused like one that does not exist.
    pub async fn add_reply_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        parent: Uuid,
        body: &str,
    ) -> Result<CommentView, ServerFnError> {
        write_comment(pool, actor, post_id, Some(parent), body).await
    }

    async fn write_comment(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        parent: Option<Uuid>,
        body: &str,
    ) -> Result<CommentView, ServerFnError> {
        let author_id = active_employee_id(pool, actor).await?;
        let body = validated_comment_body(body)?;
        let mut tx = pool.begin().await?;
        ensure_post_visible(&mut *tx, actor, post_id).await?;
        let parent = match parent {
            None => None,
            Some(parent) => Some(lock_top(&mut tx, actor, post_id, parent).await?),
        };
        let zone = time_zone_in(&mut tx, actor.tenant_id).await?;
        // Written and read at once: one written is never answered as failed
        // because it could not be read.
        let row = sqlx::query_as::<_, CommentRow>(&format!(
            "WITH written AS ( \
                 INSERT INTO post_comments (tenant_id, post_id, author_id, body, parent_id) \
                 VALUES ($2, $1, $3, $5, $6) RETURNING *) \
             {}",
            select_comments("written", "")
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(author_id)
        .bind(&zone)
        .bind(&body)
        .bind(parent)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(row.into())
    }

    /// The comment of `post_id` that a reply to `answered` goes under: that
    /// one, or the one it is a reply to. It stays locked: it is not deleted
    /// meanwhile, and its replies take their places one after the other.
    async fn lock_top(
        conn: &mut PgConnection,
        actor: &AuthUser,
        post_id: Uuid,
        answered: Uuid,
    ) -> Result<Uuid, ServerFnError> {
        let top: Option<Uuid> = sqlx::query_scalar(
            "SELECT top.id FROM post_comments c \
             JOIN post_comments top ON top.id = COALESCE(c.parent_id, c.id) \
             WHERE c.id = $1 AND c.post_id = $2 AND c.tenant_id = $3 \
             FOR UPDATE OF top",
        )
        .bind(answered)
        .bind(post_id)
        .bind(actor.tenant_id)
        .fetch_optional(conn)
        .await?;
        top.ok_or_else(|| ServerFnError::new(COMMENT_NOT_FOUND))
    }

    /// The caller's linked employee id, requiring an ACTIVE legajo
    /// (authors and commenters must be current collaborators).
    pub(super) async fn active_employee_id<'e>(
        executor: impl PgExecutor<'e>,
        user: &AuthUser,
    ) -> Result<Uuid, ServerFnError> {
        let Some(employee_id) = user.employee_id else {
            return Err(ServerFnError::new(
                "Tu usuario no tiene un legajo asociado.",
            ));
        };
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM employees WHERE id = $1 AND tenant_id = $2")
                .bind(employee_id)
                .bind(user.tenant_id)
                .fetch_optional(executor)
                .await?;
        match status.as_deref() {
            Some("active") => Ok(employee_id),
            Some(_) => Err(ServerFnError::new("Tu legajo no está activo.")),
            None => Err(ServerFnError::new(
                "Tu usuario no tiene un legajo asociado.",
            )),
        }
    }

    /// Rejects a post `actor` cannot see in the feed with a friendly error
    /// (the FK would only surface a database message): a missing post,
    /// another tenant's, one that has not come out, or, for non-admins, one
    /// they do not read ([`sees`]). Same error for all, so a hidden post's
    /// existence never leaks. In a transaction it stays there until its end:
    /// whoever deletes one locks it before its comments, and so does whoever
    /// replies to one.
    pub(super) async fn ensure_post_visible<'e>(
        executor: impl PgExecutor<'e>,
        actor: &AuthUser,
        post_id: Uuid,
    ) -> Result<(), ServerFnError> {
        let visible: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT p.id FROM {} FOR KEY SHARE OF p",
            visible_post()
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallReact))
        .bind(actor.employee_id)
        .fetch_optional(executor)
        .await?;
        if visible.is_none() {
            return Err(ServerFnError::new(NOT_FOUND));
        }
        Ok(())
    }

    /// [`validated_post_body`] of one that has a poll, when `has_poll`: it
    /// may be blank, since the question is enough.
    pub(super) fn validated_text(body: &str, has_poll: bool) -> Result<String, ServerFnError> {
        if has_poll && body.trim().is_empty() {
            return Ok(String::new());
        }
        validated_post_body(body)
    }

    /// [`validated_body`] of a publication, new or edited.
    fn validated_post_body(body: &str) -> Result<String, ServerFnError> {
        validated_body(
            body,
            "La publicación no puede estar vacía.",
            "La publicación no puede superar 2000 caracteres.",
        )
    }

    /// [`validated_body`] of a comment, new or edited.
    fn validated_comment_body(body: &str) -> Result<String, ServerFnError> {
        validated_body(
            body,
            "El comentario no puede estar vacío.",
            "El comentario no puede superar 2000 caracteres.",
        )
    }

    /// Trims a body and enforces the module-wide rule: non-empty and at
    /// most 2000 characters (the DB CHECK backs both; character count
    /// matches the database's `length` semantics).
    fn validated_body(body: &str, empty: &str, too_long: &str) -> Result<String, ServerFnError> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(ServerFnError::new(empty));
        }
        if trimmed.chars().count() > 2000 {
            return Err(ServerFnError::new(too_long));
        }
        Ok(trimmed.to_string())
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// The social wall: since the Muro redesign it lives in [`crate::muro`]
/// (re-exported here so routes keep naming `comms::MuroPage`), with
/// «Programadas».
pub use crate::muro::{MuroPage, ScheduledPage};

/// What the composer of Noticias starts from: whom the news may be addressed
/// to (`None`: it could not be read), and the reach of the whole company, or
/// why it is not known.
type Addressing = (Option<Vec<AudienceAxis>>, Result<u64, String>);

/// [`Addressing`] for the signed-in account. Neither failure takes the
/// composer away: the news can still go to the whole company.
async fn addressing() -> Addressing {
    let everyone = audience_reach(Audience::Everyone)
        .await
        .map_err(|err| why(&err));
    (audience_options().await.ok(), everyone)
}

/// The institutional news channel: everyone reads; admins also get the
/// composer with title, pinning and audience.
#[component]
pub fn NoticiasPage() -> impl IntoView {
    // Bumped by every successful write: `ui.pages` reads the feed again.
    let refresh = RwSignal::new(0i64);
    // Resources, not bare server-fn futures: the server streams their value
    // with the HTML, so the client hydrates the same content it received.
    // The composer exists only for who publishes news
    // (`comunicacion.publicar_noticias`, as the shell brought it). What it
    // needs is read once: a refresh of the feed never rebuilds it, so what
    // is being written, and whom it is addressed to, stay.
    let publishes = crate::permissions::held().has(crate::permissions::Permission::NewsPublish);
    let audiences = Resource::new(
        || (),
        move |_| async move {
            if publishes {
                Some(addressing().await)
            } else {
                None
            }
        },
    );
    let ui = FeedUi::new(true, refresh);
    let feed = Resource::new(|| (), move |_| ui.pages.first());
    let failure = |err: ServerFnError| {
        view! {
            <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">{why(&err)}</p>
        }
        .into_any()
    };

    view! {
        <div class="max-w-3xl mx-auto">
            <h1 id=TITLE_ID tabindex="-1" class="text-2xl font-bold outline-none">"Noticias"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Comunicación institucional: novedades y anuncios de la organización."
            </p>
            <div
                class="space-y-6"
                on:mousedown:capture=move |ev| ui.reacting.on_press(&ev)
                on:click:capture=move |ev| ui.reacting.on_press(&ev)
            >
                {publishes.then(|| view! {
                    <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                        {move || Suspend::new(async move {
                            audiences.await.map(|(axes, everyone)| view! {
                                <NewsComposer axes everyone refresh/>
                            })
                        })}
                    </Suspense>
                })}
                <FeedStale pages=ui.pages/>
                <Transition fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let latest = ui.pages.latest();
                        Suspend::new(async move {
                            let page = match latest {
                                Some(page) => Ok(page),
                                None => feed.await,
                            };
                            match page {
                                Ok(page) => view! { <NewsList page ui/> }.into_any(),
                                Err(err) => failure(err),
                            }
                        })
                    }}
                </Transition>
            </div>
        </div>
        <DeleteDialog ui=ui.deleting/>
        <ReadersDialog ui=ui.readers/>
    }
}

/// The admin news composer: title, body, audience (chosen in place, after
/// `design/segmentacion/03-selector-de-audiencia.html`) and pin checkbox.
#[component]
fn NewsComposer(
    /// What the news may be addressed to besides the whole company (`None`:
    /// it could not be read).
    axes: Option<Vec<AudienceAxis>>,
    /// The reach of the whole company, or why it is not known.
    everyone: Result<u64, String>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let unavailable = axes.is_none();
    let axes = axes.unwrap_or_default();
    let create_action = ServerAction::<CreatePost>::new();
    let create_value = create_action.value();
    let pending = create_action.pending();
    let title = RwSignal::new(String::new());
    let body = RwSignal::new(String::new());
    let pinned = RwSignal::new(false);
    let picker = Picker::new(everyone);
    picker.watch();
    // The audience whose people are asked for.
    let asked = RwSignal::new(None::<Audience>);

    // On success, bump `refresh` (the feed re-fetches), start from a blank
    // one and clear the value so the same result does not re-trigger.
    Effect::new(move |_| {
        if let Some(Ok(_)) = create_value.get() {
            create_value.set(None);
            title.set(String::new());
            body.set(String::new());
            pinned.set(false);
            picker.reset();
            refresh.set(refresh.get_untracked() + 1);
        }
    });
    let blocked = Signal::derive(move || {
        body.with(|text| text.trim().is_empty()) || pending.get() || !picker.ready()
    });
    let named = axes.clone();
    let missing = move || match picker.shown() {
        Shown::Nothing => Some("Falta elegir a quién le llega."),
        Shown::Count(0) => Some("No se puede publicar: no le llega a nadie."),
        _ => None,
    };

    view! {
        <section
            data-noticias="editor"
            aria-labelledby="noticia-nueva"
            class="rounded-card border border-line bg-surface p-6 shadow-card"
        >
            <h2 id="noticia-nueva" class="mb-5 text-lg font-semibold text-ink">"Nueva noticia"</h2>
            <ActionForm action=create_action>
                // The channel always publishes kind='news'.
                <input type="hidden" name="kind" value="news"/>
                <input type="hidden" name="audience" value=move || picker.field()/>
                <div class="flex flex-col gap-5">
                    <TextField label="Título" value=title id="noticia-titulo" name="title"/>
                    <TextAreaField
                        label="Contenido"
                        value=body
                        id="noticia-contenido"
                        name="body"
                        rows=3
                        required=true
                        max_length=2000
                    />
                    <fieldset class="min-w-0">
                        <legend class="mb-2 text-sm font-medium text-ink">"Audiencia"</legend>
                        <AudiencePicker
                            picker
                            axes
                            unavailable
                            what="la noticia"
                            id="noticia"
                            asked
                        />
                    </fieldset>
                    <label class="flex items-center gap-2.5 text-base text-ink">
                        <input
                            type="checkbox"
                            name="pinned"
                            value="true"
                            prop:checked=move || pinned.get()
                            on:change=move |ev| pinned.set(event_target_checked(&ev))
                            class="size-4.5 shrink-0 accent-brand-600"
                        />
                        "Fijar arriba del canal"
                    </label>
                    <div class="flex flex-wrap items-center justify-end gap-4 border-t border-line pt-5">
                        {move || match create_value.get() {
                            Some(Err(ref err)) => view! {
                                <p role="alert" class="mr-auto text-sm text-danger-fg">
                                    {why(err)}
                                </p>
                            }
                            .into_any(),
                            _ => ().into_any(),
                        }}
                        <p class="text-right text-sm text-ink-muted">{missing}</p>
                        <Button kind=ButtonType::Submit disabled=blocked>"Publicar noticia"</Button>
                    </div>
                </div>
            </ActionForm>
        </section>
        // Outside the form: nothing in it is sent with the news.
        <ReachedDialog asked axes=named/>
    }
}

/// The news: one card ([`PostCard`], that of the wall) per item of `page`,
/// and those «Cargar más» adds. The pinned ones already lead: the server
/// orders them.
#[component]
fn NewsList(page: FeedPage, ui: FeedUi) -> impl IntoView {
    let listing = ui.pages.show(page);
    let any = Memo::new(move |_| listing.any(|_| true));
    view! {
        {move || if !any.get() {
            view! {
                <p class="rounded-xl border border-slate-200 bg-white px-5 py-4 text-sm text-slate-500">
                    "Todavía no hay noticias."
                </p>
            }
            .into_any()
        } else {
            view! {
                // One box: the page spaces it from the rest, not its end.
                <div>
                    <ul class="space-y-4">
                        <For each=move || listing.rows() key=move |post| ui.pages.key(post.id) let:post>
                            <li><PostCard post ui/></li>
                        </For>
                    </ul>
                    <FeedEnd listing/>
                </div>
            }
            .into_any()
        }}
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod audience_tests;
#[cfg(all(test, feature = "ssr"))]
mod comment_tests;
#[cfg(all(test, feature = "ssr"))]
mod delete_tests;
#[cfg(all(test, feature = "ssr"))]
mod edit_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0049_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0050_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0051_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0052_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0053_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0054_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0055_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0056_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0057_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0058_tests;
#[cfg(all(test, feature = "ssr"))]
mod pin_tests;
#[cfg(all(test, feature = "ssr"))]
mod view_tests;

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::{ssr, Reaction};
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr as legajo;
    use crate::employees::EmployeeInput;
    use crate::segments::audience::Audience;
    use crate::segments::{AxisKey, ValueKey};
    use crate::tenant::DEMO_ORG_ID;
    use uuid::Uuid;

    /// The people of the department `id`.
    fn area(id: Uuid) -> Audience {
        Audience::of(vec![ValueKey {
            axis: AxisKey::Area,
            id,
        }])
    }

    /// A minimal employee form input with an optional department line.
    fn employee_input(
        first: &str,
        last: &str,
        email: &str,
        department_id: Option<Uuid>,
    ) -> EmployeeInput {
        EmployeeInput {
            first_name: first.into(),
            last_name: last.into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: department_id.map(|id| id.to_string()),
            manager_id: None,
            location: None,
            phone: None,
            hire_date: "2024-03-01".into(),
            birth_date: None,
        }
    }

    /// Seeds a user linked to `employee_id` and returns the `AuthUser` the
    /// session resolver would produce, without going through HTTP.
    async fn linked_user(
        pool: &sqlx::PgPool,
        email: &str,
        employee_id: Uuid,
        role: Role,
    ) -> AuthUser {
        linked_user_in(pool, DEMO_ORG_ID, email, employee_id, role).await
    }

    /// [`linked_user`] for any tenant.
    async fn linked_user_in(
        pool: &sqlx::PgPool,
        tenant_id: Uuid,
        email: &str,
        employee_id: Uuid,
        role: Role,
    ) -> AuthUser {
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(tenant_id)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            tenant_id,
            email: email.to_string(),
            role,
            employee_id: Some(employee_id),
            employee_full_name: None,
        }
    }

    /// Inserts a department and returns its id (the employee module has
    /// no department writer; tests seed areas directly).
    async fn department(pool: &sqlx::PgPool, name: &str) -> Uuid {
        department_in(pool, DEMO_ORG_ID, name).await
    }

    /// [`department`] for any tenant.
    async fn department_in(pool: &sqlx::PgPool, tenant_id: Uuid, name: &str) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id",
        )
        .bind(tenant_id)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn news_publishing_requires_admin(pool: sqlx::PgPool) {
        let employee_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let employee = linked_user(&pool, "ana@nexo.dev", employee_id, Role::Employee).await;
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;

        // The employee's news attempt is denied…
        let denied = ssr::create_post_for(
            &pool,
            &employee,
            "news",
            "Nueva política de home office",
            Some("Comunicado".into()),
            None,
            true,
        )
        .await;
        let message = denied
            .expect_err("publishing news must require the admin role")
            .to_string();
        assert!(
            message.contains("No tenés permisos"),
            "unexpected error: {message}"
        );

        // …and leaves no row behind.
        let posts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(posts, 0, "a rejected news post must not create a row");

        // The admin publishes: kind, title and pin all land.
        let id = ssr::create_post_for(
            &pool,
            &admin,
            "news",
            "Nueva política de home office",
            Some("Comunicado".into()),
            None,
            true,
        )
        .await
        .unwrap();
        let row: (String, Option<String>, bool) =
            sqlx::query_as("SELECT kind, title, pinned FROM posts WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            row,
            ("news".to_string(), Some("Comunicado".to_string()), true)
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn reaction_toggles_once_per_user(pool: sqlx::PgPool) {
        let employee_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let user = linked_user(&pool, "ana@nexo.dev", employee_id, Role::Employee).await;
        let post_id = ssr::create_post_for(
            &pool,
            &user,
            "post",
            "¡Buen lunes para toda la comunidad!",
            None,
            None,
            false,
        )
        .await
        .unwrap();

        // First toggle: one reaction row, reflected in the feed.
        ssr::toggle_reaction_for(&pool, &user, post_id, Reaction::Like)
            .await
            .unwrap();
        let reactions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM post_reactions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(reactions, 1);
        let feed = ssr::feed_for(&pool, &user, "post", None)
            .await
            .unwrap()
            .rows;
        assert_eq!(feed.len(), 1);
        assert_eq!(feed[0].reaction_count(), 1);
        assert_eq!(
            feed[0].my_reaction,
            Some(Reaction::Like),
            "the caller sees their own reaction"
        );

        // Second toggle on the same post: the row is removed instead of
        // duplicated, and the feed count follows.
        ssr::toggle_reaction_for(&pool, &user, post_id, Reaction::Like)
            .await
            .unwrap();
        let reactions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM post_reactions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(reactions, 0, "toggling again removes the reaction");
        let feed = ssr::feed_for(&pool, &user, "post", None)
            .await
            .unwrap()
            .rows;
        assert_eq!(feed[0].reaction_count(), 0);
        assert_eq!(feed[0].my_reaction, None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn comment_requires_body(pool: sqlx::PgPool) {
        let employee_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let user = linked_user(&pool, "ana@nexo.dev", employee_id, Role::Employee).await;

        // Empty or whitespace-only bodies never become posts — and the
        // 2000-character ceiling is enforced before the DB CHECK.
        let long = "x".repeat(2001);
        for body in ["", "   ", long.as_str()] {
            let rejected =
                ssr::create_post_for(&pool, &user, "post", body, None, None, false).await;
            assert!(
                rejected.is_err(),
                "a post with body {body:?} must be rejected"
            );
        }
        let posts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(posts, 0, "rejected post bodies must not create rows");

        // Comments follow the same rule.
        let post_id = ssr::create_post_for(
            &pool,
            &user,
            "post",
            "Anuncio del sprint",
            None,
            None,
            false,
        )
        .await
        .unwrap();
        for body in ["", "   "] {
            let rejected = ssr::add_comment_for(&pool, &user, post_id, body).await;
            assert!(
                rejected.is_err(),
                "a comment with body {body:?} must be rejected"
            );
        }
        let comments: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM post_comments")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(comments, 0, "rejected comment bodies must not create rows");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn department_segmentation(pool: sqlx::PgPool) {
        let ventas = department(&pool, "Ventas").await;
        let tecnologia = department(&pool, "Tecnología").await;

        // One author in Ventas, one reader in Tecnología, one admin.
        let ventas_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(ventas)),
        )
        .await
        .unwrap();
        let ventas_user = linked_user(&pool, "ana@nexo.dev", ventas_id, Role::Employee).await;
        let tec_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "soto@nexo.dev", Some(tecnologia)),
        )
        .await
        .unwrap();
        let tec_user = linked_user(&pool, "beto@nexo.dev", tec_id, Role::Employee).await;
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;

        // One community post, one targeted at Ventas, one at Tecnología.
        ssr::create_post_for(
            &pool,
            &ventas_user,
            "post",
            "Bienvenidas las nuevas personas",
            None,
            None,
            false,
        )
        .await
        .unwrap();
        ssr::create_post_for(
            &pool,
            &ventas_user,
            "post",
            "Meta del trimestre",
            None,
            Some(&area(ventas)),
            false,
        )
        .await
        .unwrap();
        ssr::create_post_for(
            &pool,
            &tec_user,
            "post",
            "Deploy del viernes",
            None,
            Some(&area(tecnologia)),
            false,
        )
        .await
        .unwrap();

        // The Tecnología employee: community + own department, never Ventas.
        let feed = ssr::feed_for(&pool, &tec_user, "post", None)
            .await
            .unwrap()
            .rows;
        let bodies: Vec<&str> = feed.iter().map(|post| post.body.as_str()).collect();
        assert_eq!(
            feed.len(),
            2,
            "community + own department only, got: {bodies:?}"
        );
        assert!(bodies.contains(&"Bienvenidas las nuevas personas"));
        assert!(bodies.contains(&"Deploy del viernes"));
        assert!(
            !bodies.contains(&"Meta del trimestre"),
            "a post targeted at another department must be invisible"
        );

        // The admin sees all three.
        let admin_feed = ssr::feed_for(&pool, &admin, "post", None)
            .await
            .unwrap()
            .rows;
        assert_eq!(admin_feed.len(), 3, "admins see every wall post");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn reactions_and_comments_need_a_visible_post(pool: sqlx::PgPool) {
        let ventas = department(&pool, "Ventas").await;
        let tecnologia = department(&pool, "Tecnología").await;
        let mut users = Vec::new();
        for (first, email, area, role) in [
            ("Ana", "ana@nexo.dev", Some(ventas), Role::Employee),
            ("Beto", "beto@nexo.dev", Some(tecnologia), Role::Employee),
            ("Paula", "paula@nexo.dev", None, Role::Admin),
        ] {
            let input = employee_input(first, "Prueba", email, area);
            let id = legajo::save(&pool, DEMO_ORG_ID, None, &input)
                .await
                .unwrap();
            users.push(linked_user(&pool, email, id, role).await);
        }
        let [ventas_user, tec_user, admin] = &users[..] else {
            unreachable!()
        };
        let post = ssr::create_post_for(
            &pool,
            tec_user,
            "post",
            "Deploy",
            None,
            Some(&area(tecnologia)),
            false,
        )
        .await
        .unwrap();
        let count = |sql: &'static str| {
            let pool = &pool;
            async move {
                sqlx::query_scalar::<_, i64>(sql)
                    .fetch_one(pool)
                    .await
                    .unwrap()
            }
        };

        // Ventas cannot see a Tecnología post: reacting to or commenting on
        // it fails exactly like on a nonexistent post, and writes nothing.
        for post_id in [post, Uuid::new_v4()] {
            let reaction =
                ssr::toggle_reaction_for(&pool, ventas_user, post_id, Reaction::Like).await;
            let comment = ssr::add_comment_for(&pool, ventas_user, post_id, "Hola").await;
            for result in [reaction, comment.map(drop)] {
                let message = result.expect_err("invisible post").to_string();
                assert!(message.contains("La publicación no existe."), "{message}");
            }
        }
        assert_eq!(count("SELECT COUNT(*) FROM post_reactions").await, 0);
        assert_eq!(count("SELECT COUNT(*) FROM post_comments").await, 0);

        // Its own department and admins can.
        for user in [tec_user, admin] {
            ssr::toggle_reaction_for(&pool, user, post, Reaction::Like)
                .await
                .unwrap();
            ssr::add_comment_for(&pool, user, post, "Bien")
                .await
                .unwrap();
        }
        assert_eq!(count("SELECT COUNT(*) FROM post_reactions").await, 2);
        assert_eq!(count("SELECT COUNT(*) FROM post_comments").await, 2);

        // A legajo closed halfway neither changes its reaction nor removes it.
        sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
            .bind(tec_user.employee_id)
            .execute(&pool)
            .await
            .unwrap();
        for kind in [Reaction::Love, Reaction::Like] {
            let refused = ssr::toggle_reaction_for(&pool, tec_user, post, kind).await;
            let message = refused.expect_err("an inactive legajo").to_string();
            assert!(message.contains("Tu legajo no está activo."), "{message}");
        }
        let likes = "SELECT COUNT(*) FROM post_reactions WHERE kind = 'like'";
        assert_eq!(count(likes).await, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn news_pinned_first(pool: sqlx::PgPool) {
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;

        // The pinned news is one hour OLDER: pinning must beat recency.
        let (pinned_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO posts \
                 (tenant_id, author_id, kind, title, body, pinned, pin_seq, created_at) \
             VALUES ($1, $2, 'news', 'Comunicado fijado', 'Leé esto primero', true, \
                     nextval('posts_pin_seq'), now() - interval '1 hour') \
             RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(admin_legajo)
        .fetch_one(&pool)
        .await
        .unwrap();
        let (recent_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO posts (tenant_id, author_id, kind, title, body, pinned) \
             VALUES ($1, $2, 'news', 'Noticia nueva', 'Recién publicada', false) \
             RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(admin_legajo)
        .fetch_one(&pool)
        .await
        .unwrap();
        // A wall post must never leak into the news channel.
        sqlx::query(
            "INSERT INTO posts (tenant_id, author_id, kind, body) \
             VALUES ($1, $2, 'post', 'Post del muro')",
        )
        .bind(DEMO_ORG_ID)
        .bind(admin_legajo)
        .execute(&pool)
        .await
        .unwrap();

        let feed = ssr::feed_for(&pool, &admin, "news", None)
            .await
            .unwrap()
            .rows;
        assert_eq!(
            feed.len(),
            2,
            "the wall post must stay out of the news feed"
        );
        assert_eq!(
            feed[0].id, pinned_id,
            "the pinned news leads even though it is older"
        );
        assert!(feed[0].pinned);
        assert_eq!(feed[1].id, recent_id);
        assert!(!feed[1].pinned);
    }

    // -----------------------------------------------------------------------
    // Tenant isolation (org A = the demo organization, org B = a second one)
    // -----------------------------------------------------------------------

    /// A second tenant with its own department, an admin and an employee
    /// (both with legajos), a community wall post, a wall post addressed
    /// to B's department, a news item, one comment and one reaction on
    /// the community post.
    struct OrgB {
        tenant_id: Uuid,
        department_id: Uuid,
        admin: AuthUser,
        employee: AuthUser,
        post_id: Uuid,
    }

    async fn create_org_b(pool: &sqlx::PgPool) -> OrgB {
        let (tenant_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let department_id = department_in(pool, tenant_id, "Ventas B").await;
        let admin_legajo = legajo::save(
            pool,
            tenant_id,
            None,
            &employee_input("Berta", "Bianchi", "berta@orgb.dev", None),
        )
        .await
        .unwrap();
        let admin =
            linked_user_in(pool, tenant_id, "admin@orgb.dev", admin_legajo, Role::Admin).await;
        let employee_legajo = legajo::save(
            pool,
            tenant_id,
            None,
            &employee_input("Bruno", "Bravo", "bruno@orgb.dev", Some(department_id)),
        )
        .await
        .unwrap();
        let employee = linked_user_in(
            pool,
            tenant_id,
            "usuario@orgb.dev",
            employee_legajo,
            Role::Employee,
        )
        .await;
        let post_id = ssr::create_post_for(pool, &admin, "post", "Post de B", None, None, false)
            .await
            .unwrap();
        ssr::create_post_for(
            pool,
            &admin,
            "post",
            "Post de área B",
            None,
            Some(&area(department_id)),
            false,
        )
        .await
        .unwrap();
        ssr::create_post_for(
            pool,
            &admin,
            "news",
            "Noticia de B",
            Some("Comunicado B".into()),
            None,
            true,
        )
        .await
        .unwrap();
        ssr::add_comment_for(pool, &employee, post_id, "Comentario de B")
            .await
            .unwrap();
        ssr::toggle_reaction_for(pool, &employee, post_id, Reaction::Like)
            .await
            .unwrap();
        OrgB {
            tenant_id,
            department_id,
            admin,
            employee,
            post_id,
        }
    }

    /// Org A's admin and an employee in A's own department, both with
    /// legajos in the demo organization.
    async fn create_org_a(pool: &sqlx::PgPool) -> (AuthUser, AuthUser) {
        let ventas = department(pool, "Ventas").await;
        let admin_legajo = legajo::save(
            pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;
        let employee_legajo = legajo::save(
            pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(ventas)),
        )
        .await
        .unwrap();
        let employee = linked_user(pool, "ana@nexo.dev", employee_legajo, Role::Employee).await;
        (admin, employee)
    }

    async fn count(pool: &sqlx::PgPool, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
    }

    /// (body, comment bodies, reaction count) per post of a feed.
    fn summary(feed: &[super::PostView]) -> Vec<(String, Vec<String>, i64)> {
        feed.iter()
            .map(|post| {
                (
                    post.body.clone(),
                    post.comments.rows.iter().map(|c| c.body.clone()).collect(),
                    post.reaction_count(),
                )
            })
            .collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn feeds_never_include_another_tenants_posts_or_comments(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (a_admin, a_employee) = create_org_a(&pool).await;
        let a_post = ssr::create_post_for(&pool, &a_admin, "post", "Post de A", None, None, false)
            .await
            .unwrap();
        ssr::create_post_for(
            &pool,
            &a_admin,
            "news",
            "Noticia de A",
            Some("Comunicado A".into()),
            None,
            false,
        )
        .await
        .unwrap();
        // Cross-tenant rows no write path produces any more (written before
        // post ids were validated): a B comment and a B reaction on A's post.
        let b_legajo = b.employee.employee_id.unwrap();
        sqlx::query(
            "INSERT INTO post_comments (tenant_id, post_id, author_id, body) \
             VALUES ($1, $2, $3, 'Comentario infiltrado de B')",
        )
        .bind(b.tenant_id)
        .bind(a_post)
        .bind(b_legajo)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO post_reactions (tenant_id, post_id, employee_id, kind) \
             VALUES ($1, $2, $3, 'like')",
        )
        .bind(b.tenant_id)
        .bind(a_post)
        .bind(b_legajo)
        .execute(&pool)
        .await
        .unwrap();

        // Org A — admin (sees every department) and employee alike: only
        // A's posts, with none of B's comments or reactions.
        let a_wall = vec![("Post de A".to_string(), Vec::<String>::new(), 0)];
        let a_news = vec![("Noticia de A".to_string(), Vec::<String>::new(), 0)];
        for user in [&a_admin, &a_employee] {
            let wall = ssr::feed_for(&pool, user, "post", None).await.unwrap().rows;
            assert_eq!(summary(&wall), a_wall, "A's wall for {}", user.email);
            assert_eq!(wall[0].my_reaction, None);
            let news = ssr::feed_for(&pool, user, "news", None).await.unwrap().rows;
            assert_eq!(summary(&news), a_news, "A's news for {}", user.email);
        }

        // Org B keeps its own view: both wall posts (department audience
        // applies within B), its comment and reaction, never A's post.
        let b_wall = ssr::feed_for(&pool, &b.employee, "post", None)
            .await
            .unwrap()
            .rows;
        let mut b_bodies: Vec<&str> = b_wall.iter().map(|post| post.body.as_str()).collect();
        b_bodies.sort();
        assert_eq!(b_bodies, ["Post de B", "Post de área B"]);
        let b_post = b_wall.iter().find(|post| post.id == b.post_id).unwrap();
        assert_eq!(
            b_post
                .comments
                .rows
                .iter()
                .map(|c| c.body.as_str())
                .collect::<Vec<_>>(),
            ["Comentario de B"]
        );
        assert_eq!(b_post.reaction_count(), 1);
        assert_eq!(b_post.my_reaction, Some(Reaction::Like));
        let b_news = ssr::feed_for(&pool, &b.admin, "news", None)
            .await
            .unwrap()
            .rows;
        assert_eq!(
            b_news
                .iter()
                .map(|post| post.body.as_str())
                .collect::<Vec<_>>(),
            ["Noticia de B"]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn reacting_to_another_tenants_post_behaves_like_nonexistent(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (_, a_employee) = create_org_a(&pool).await;

        let missing = ssr::toggle_reaction_for(&pool, &a_employee, Uuid::new_v4(), Reaction::Like)
            .await
            .expect_err("a nonexistent post is rejected")
            .to_string();
        let foreign = ssr::toggle_reaction_for(&pool, &a_employee, b.post_id, Reaction::Like)
            .await
            .expect_err("another tenant's post must be rejected")
            .to_string();
        assert!(missing.contains("La publicación no existe."), "{missing}");
        assert_eq!(foreign, missing, "a foreign post must look nonexistent");

        // No reaction row was written; B's only reaction is untouched.
        assert_eq!(
            count(&pool, "SELECT COUNT(*) FROM post_reactions").await,
            1,
            "a rejected reaction must not create a row"
        );
        let b_wall = ssr::feed_for(&pool, &b.employee, "post", None)
            .await
            .unwrap()
            .rows;
        let b_post = b_wall.iter().find(|post| post.id == b.post_id).unwrap();
        assert_eq!(b_post.reaction_count(), 1);
        assert_eq!(b_post.my_reaction, Some(Reaction::Like));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn commenting_on_another_tenants_post_behaves_like_nonexistent(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (_, a_employee) = create_org_a(&pool).await;

        let missing = ssr::add_comment_for(&pool, &a_employee, Uuid::new_v4(), "Hola")
            .await
            .expect_err("a nonexistent post is rejected")
            .to_string();
        let foreign = ssr::add_comment_for(&pool, &a_employee, b.post_id, "Hola")
            .await
            .expect_err("another tenant's post must be rejected")
            .to_string();
        assert!(missing.contains("La publicación no existe."), "{missing}");
        assert_eq!(foreign, missing, "a foreign post must look nonexistent");

        // No comment row was written; B's post keeps exactly its comment.
        assert_eq!(
            count(&pool, "SELECT COUNT(*) FROM post_comments").await,
            1,
            "a rejected comment must not create a row"
        );
        let b_wall = ssr::feed_for(&pool, &b.admin, "post", None)
            .await
            .unwrap()
            .rows;
        let b_post = b_wall.iter().find(|post| post.id == b.post_id).unwrap();
        assert_eq!(
            b_post
                .comments
                .rows
                .iter()
                .map(|c| c.body.as_str())
                .collect::<Vec<_>>(),
            ["Comentario de B"]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn posting_to_another_tenants_department_behaves_like_nonexistent(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (a_admin, a_employee) = create_org_a(&pool).await;
        let posts_before = count(&pool, "SELECT COUNT(*) FROM posts").await;

        for (user, kind) in [(&a_employee, "post"), (&a_admin, "news")] {
            let missing = area(Uuid::new_v4());
            let missing =
                ssr::create_post_for(&pool, user, kind, "Hola", None, Some(&missing), false)
                    .await
                    .expect_err("a nonexistent department is rejected")
                    .to_string();
            let foreign = ssr::create_post_for(
                &pool,
                user,
                kind,
                "Hola",
                None,
                Some(&area(b.department_id)),
                false,
            )
            .await
            .expect_err("another tenant's department must be rejected")
            .to_string();
            assert!(
                missing.contains(crate::segments::VALUE_NOT_FOUND),
                "{missing}"
            );
            assert_eq!(
                foreign, missing,
                "a foreign department must look nonexistent"
            );
        }

        assert_eq!(
            count(&pool, "SELECT COUNT(*) FROM posts").await,
            posts_before,
            "a rejected audience must not create a row"
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn audience_catalog_lists_only_the_actors_departments(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (a_admin, a_employee) = create_org_a(&pool).await;
        let a_ids: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM departments WHERE tenant_id = $1 ORDER BY name")
                .bind(DEMO_ORG_ID)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(!a_ids.is_empty());
        let areas = |user: AuthUser| {
            let pool = pool.clone();
            async move {
                let axes = crate::segments::audience::ssr::options(&pool, &user)
                    .await
                    .unwrap();
                assert_eq!(axes[0].key, AxisKey::Area);
                let values = axes[0].values.iter();
                values.map(|value| value.key.id).collect::<Vec<Uuid>>()
            }
        };
        for user in [&a_admin, &a_employee] {
            assert_eq!(
                areas(user.clone()).await,
                a_ids,
                "A's catalog for {}",
                user.email
            );
        }
        assert_eq!(areas(b.employee.clone()).await, [b.department_id]);
    }
}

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
//! Timestamps are rendered server-side (`to_char`): the wasm build has no
//! clock.

use crate::attendance::clock::refusal_text;
use crate::muro::comment::CommentList;
use crate::muro::delete::{actions_menu, DeleteDialog, DeleteUi, TITLE_ID};
use crate::muro::edit::{EditUi, PostEditor};
use crate::muro::pages::{FeedEnd, FeedStale, Pages};
use crate::muro::target::{comments_button_id, Target};
use crate::muro::{comments_label, PostAudience};
use crate::segments::audience::{
    audience_options, audience_reach, Audience, AudienceAxis, AudienceLabel,
};
use crate::segments::audience_picker::{AudiencePicker, Picker, ReachedDialog, Shown};
use crate::ui::{Button, ButtonType, Icon, IconName, Skeleton, SkeletonKind};
use crate::ui::{TextAreaField, TextField};
use leptos::prelude::*;
use leptos::web_sys;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The refusal of a form from before audiences by segment.
pub const OLD_FORM: &str =
    "La página que tenés abierta quedó vieja y no publicamos nada. Recargala y volvé a publicar.";

/// What anyone is told of a post they do not see, or that is not there.
pub(crate) const NOT_FOUND: &str = "La publicación no existe.";

/// What anyone is told of a comment on a post they do not see, or that is
/// not there.
pub(crate) const COMMENT_NOT_FOUND: &str = "El comentario no existe.";

/// A comment as shown under a post.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct CommentView {
    pub id: Uuid,
    pub author_name: String,
    pub body: String,
    pub created_label: String,
    /// Whether its reader wrote it: they may delete it.
    pub own: bool,
    /// Whether its reader may edit it: theirs, while they may comment.
    pub editable: bool,
    /// Whether its author changed it after writing it.
    pub edited: bool,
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

/// A wall post or news item as shown in a feed, with its comments.
#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub reaction_count: i64,
    pub reacted_by_me: bool,
    // Fetched in a second server-side pass; skipped by the row derive.
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub comments: Vec<CommentView>,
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
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::WallView)?;
    let pool = pool().await?;
    let mut page = db::feed_for(&pool, &user, "post", after).await?;
    db::mark_editable(&grants, &mut page.rows);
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
    db::mark_editable(&grants, &mut page.rows);
    Ok(page)
}

/// The feed read again, of Noticias (`news`) or of the wall: from the top
/// down to the publication of the place `down_to` ([`FeedPage::next`]), in
/// one answer; at least a page, and only the first one when that is more
/// than [`FEED_AGAIN_MAX`].
#[server]
pub async fn feed_again(news: bool, down_to: i64) -> Result<FeedPage, ServerFnError> {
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
    let mut page = db::feed_again_for(&pool, &user, kind, down_to).await?;
    db::mark_editable(&grants, &mut page.rows);
    Ok(page)
}

/// Creates a wall post or a news item. News is admin-only; posts come
/// from any employee with an active legajo. `audience` is an
/// [`Audience::to_field`] (none: the whole company, for the forms that
/// offer no audience). `pinned` only applies to news (ignored for posts).
///
/// `department_id` is how a page loaded before audiences by segment says
/// which área it is for, and it sends no `audience`: the request is refused
/// ([`OLD_FORM`]), never published to the whole company.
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
) -> Result<Uuid, ServerFnError> {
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
    let created =
        db::create_post_for(&pool, &user, kind, &body, title, Some(&audience), pinned).await;
    crate::leaves::failures::masked("create_post", user.tenant_id, created)
}

/// Toggles the signed-in employee's reaction on a post: insert when
/// absent, delete when present (one reaction per employee per post).
#[server]
pub async fn toggle_reaction(post_id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallReact)?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    db::toggle_reaction_for(&pool, &user, post_id).await
}

/// Adds a comment to a post: any authenticated user with an active
/// legajo; the body follows the module-wide non-empty rule.
#[server]
pub async fn add_comment(post_id: String, body: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallReact)?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    db::add_comment_for(&pool, &user, post_id, &body).await
}

/// Changes the text of a publication of the wall or of the news, and the
/// `title` of a news item that has one: only its author (S8), while they may
/// publish one like it, and never one that announces a recognition (S12). Its audience, its place in the feed
/// and the rest stay. The same text again is not an edit.
#[server]
pub async fn edit_post(
    post_id: String,
    body: String,
    title: Option<String>,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::comms::ssr as db;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let edited = db::edit_post_for(&pool, &user, &grants, post_id, &body, title.as_deref()).await;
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
/// reactions and its audience: its author, or whoever holds «Moderar el
/// muro» (S8). One that announces a recognition, only the latter (S12).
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

/// Deletes a comment: its author, or whoever holds «Moderar el muro» (S8).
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
        same_text, Audience, AudienceLabel, CommentView, FeedPage, PostView, COMMENT_NOT_FOUND,
        FEED_AGAIN_MAX, NOT_FOUND,
    };
    use crate::auth::AuthUser;
    use crate::leaves::clock::time_zone_in;
    use crate::people::PAGE_SIZE;
    use crate::permissions::roles::DENIED;
    use crate::permissions::ssr::{over_company, AdminOnly, Grants};
    use crate::permissions::Permission;
    use crate::segments::audience::ssr as audiences;
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgExecutor, PgPool};
    use std::collections::BTreeMap;
    use uuid::Uuid;

    /// The shared feed SELECT: a post joined with its author (name + the
    /// author's department). Timestamps are rendered server-side (the wasm
    /// build has no clock), in the zone `$5`: the company's.
    ///
    /// Tenant isolation: callers filter `p.tenant_id`; joins and reaction
    /// counts only take rows of the post's own tenant (no composite FK
    /// prevents a cross-tenant link, so the query must not rely on it).
    const POST_SELECT: &str = "\
        SELECT p.id, p.seq, p.kind, p.title, p.body, \
               (e.first_name || ' ' || e.last_name) AS author_name, \
               e.department_id AS author_department, \
               p.audience_id, \
               COALESCE(p.author_id = $2 AND NOT p.automatic, FALSE) AS own, \
               p.pinned, \
               to_char(p.created_at AT TIME ZONE $5, 'DD/MM HH24:MI') AS created_label, \
               p.edited_at IS NOT NULL AS edited, \
               (SELECT COUNT(*) FROM post_reactions pr \
                WHERE pr.post_id = p.id \
                  AND pr.tenant_id = p.tenant_id)::bigint AS reaction_count, \
               EXISTS(SELECT 1 FROM post_reactions pr \
                      WHERE pr.post_id = p.id AND pr.employee_id = $2 \
                        AND pr.tenant_id = p.tenant_id) \
                   AS reacted_by_me \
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

    /// The post `$1` of company `$2` its reader sees: every one when `$3`
    /// (Administrador), those the legajo `$4` reads ([`reads`]) otherwise.
    fn visible_post() -> String {
        format!(
            "posts p WHERE p.id = $1 AND p.tenant_id = $2 AND ($3 OR {})",
            reads("$4")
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

    /// A comment row with its post id, for grouping (the shared
    /// `CommentView` deliberately omits the post id).
    #[derive(sqlx::FromRow)]
    struct CommentRow {
        post_id: Uuid,
        id: Uuid,
        author_name: String,
        body: String,
        created_label: String,
        own: bool,
        edited: bool,
    }

    /// What publishing one of `kind` asks for, and so editing it.
    fn publishing(kind: &str) -> Permission {
        if kind == "news" {
            Permission::NewsPublish
        } else {
            Permission::WallPost
        }
    }

    /// Marks what the reader of `posts`, who holds `grants`, may edit, as
    /// [`edit_post_for`] and [`edit_comment_for`] answer: theirs, while they
    /// may publish or comment.
    pub fn mark_editable(grants: &Grants, posts: &mut [PostView]) {
        for post in posts {
            post.editable = post.own && grants.holds(publishing(&post.kind));
            for comment in &mut post.comments {
                comment.editable = comment.own && grants.holds(Permission::WallReact);
            }
        }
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
    /// first; no other has any. Comments ride along: they are visible to
    /// everyone who can see the post. What may be edited is
    /// [`mark_editable`]'s.
    pub async fn feed_for(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
        after: Option<i64>,
    ) -> Result<FeedPage, ServerFnError> {
        read_feed(pool, user, kind, Part::Page(after)).await
    }

    /// [`super::feed_again`] for `user`: as the first page of [`feed_for`],
    /// but down to the place `down_to`.
    pub async fn feed_again_for(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
        down_to: i64,
    ) -> Result<FeedPage, ServerFnError> {
        read_feed(pool, user, kind, Part::DownTo(down_to)).await
    }

    async fn read_feed(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
        part: Part,
    ) -> Result<FeedPage, ServerFnError> {
        let permission = if kind == "news" {
            Permission::NewsView
        } else {
            Permission::WallView
        };
        let whole = over_company(user, permission);
        let kept = format!(
            "{POST_SELECT} WHERE p.kind = $1 AND p.tenant_id = $3 AND ($4 OR {})",
            reads("$2")
        );
        // The pinned ones, the rest and the total of one snapshot: one pinned
        // or unpinned between two reads is neither twice nor missing.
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
        tx.commit().await?;
        let more = rest.len() > size as usize;
        rest.truncate(size as usize);
        let next = rest.last().filter(|_| more).map(|last| last.seq);
        posts.extend(rest.into_iter().map(|row| row.post));
        attach_audiences(pool, user, &mut posts).await?;
        attach_comments(pool, user, &zone, &mut posts).await?;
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

    /// Attaches each post's comments, oldest first and dated in `zone`, in
    /// one extra query.
    /// Only comments (and authors) of `user`'s tenant are taken, so a row
    /// linked across tenants never surfaces. Those of the same instant go by
    /// id: an edit, which rewrites the row, does not move it.
    async fn attach_comments(
        pool: &PgPool,
        user: &AuthUser,
        zone: &str,
        posts: &mut [PostView],
    ) -> Result<(), ServerFnError> {
        if posts.is_empty() {
            return Ok(());
        }
        let post_ids: Vec<Uuid> = posts.iter().map(|post| post.id).collect();
        let rows = sqlx::query_as::<_, CommentRow>(
            "SELECT c.post_id, c.id, \
                    (e.first_name || ' ' || e.last_name) AS author_name, \
                    c.body, \
                    to_char(c.created_at AT TIME ZONE $4, 'DD/MM HH24:MI') AS created_label, \
                    COALESCE(c.author_id = $3, FALSE) AS own, \
                    c.edited_at IS NOT NULL AS edited \
             FROM post_comments c \
             JOIN employees e ON e.id = c.author_id AND e.tenant_id = c.tenant_id \
             WHERE c.post_id = ANY($1) AND c.tenant_id = $2 \
             ORDER BY c.post_id, c.created_at, c.id",
        )
        .bind(&post_ids)
        .bind(user.tenant_id)
        .bind(user.employee_id)
        .bind(zone)
        .fetch_all(pool)
        .await?;
        let mut by_post: BTreeMap<Uuid, Vec<CommentView>> = BTreeMap::new();
        for row in rows {
            by_post.entry(row.post_id).or_default().push(CommentView {
                id: row.id,
                author_name: row.author_name,
                body: row.body,
                created_label: row.created_label,
                own: row.own,
                editable: false,
                edited: row.edited,
            });
        }
        for post in posts.iter_mut() {
            post.comments = by_post.remove(&post.id).unwrap_or_default();
        }
        Ok(())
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
        let id = create_post_in(&mut *conn, actor, "post", body, None, None, false).await?;
        sqlx::query("UPDATE posts SET automatic = TRUE WHERE id = $1 AND tenant_id = $2")
            .bind(id)
            .bind(actor.tenant_id)
            .execute(conn)
            .await?;
        Ok(())
    }

    /// [`super::edit_post`] for `actor`, who holds `grants`: one they do not
    /// see is refused like one that does not exist, and one they did not
    /// write, with the permission error, whoever they are; theirs, as
    /// publishing it today would be ([`super::create_post`]). Refused, or
    /// with the same text, nothing is written.
    pub async fn edit_post_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        post_id: Uuid,
        body: &str,
        title: Option<&str>,
    ) -> Result<(), ServerFnError> {
        let mut tx = pool.begin().await?;
        // Locked: what is compared is what is written over.
        let found: Option<(bool, String, Option<String>, String)> = sqlx::query_as(&format!(
            "SELECT {OWN}, p.kind, p.title, p.body FROM {} FOR UPDATE OF p",
            visible_post()
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((own, kind, old_title, old_body)) = found else {
            return Err(ServerFnError::new(NOT_FOUND));
        };
        if !own {
            return Err(ServerFnError::new(DENIED));
        }
        grants.check_own(publishing(&kind))?;
        active_employee_id(&mut *tx, actor).await?;
        let body = validated_post_body(body)?;
        let title = match &old_title {
            Some(_) if kind == "news" => {
                let title = title.unwrap_or_default().trim();
                if title.is_empty() {
                    return Err(ServerFnError::new("El título no puede estar vacío."));
                }
                Some(title.to_owned())
            }
            _ => old_title.clone(),
        };
        let words = |title: &Option<String>| title.clone().unwrap_or_default();
        if same_text(&body, &old_body) && same_text(&words(&title), &words(&old_title)) {
            return Ok(());
        }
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
        tx.commit().await?;
        Ok(())
    }

    /// Whether `actor` wrote the comment `id`, and its text; the row stays
    /// locked. One on a post they do not see ([`reads`]) is refused like one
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
             WHERE c.id = $1 AND c.tenant_id = $2 AND ($3 OR {}) \
             FOR UPDATE OF c",
            reads("$4")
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
    /// nothing is written.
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
        sqlx::query("DELETE FROM post_comments WHERE tenant_id = $1 AND id = $2")
            .bind(actor.tenant_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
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
        // Locked: no comment nor reaction arrives while it is deleted.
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
        for delete in [
            "DELETE FROM post_reactions WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM post_comments WHERE tenant_id = $1 AND post_id = $2",
            "DELETE FROM posts WHERE tenant_id = $1 AND id = $2",
        ] {
            sqlx::query(delete)
                .bind(actor.tenant_id)
                .bind(post_id)
                .execute(&mut *tx)
                .await?;
        }
        if let Some(audience_id) = audience_id {
            audiences::discard(&mut tx, actor.tenant_id, audience_id).await?;
        }
        tx.commit().await?;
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
        let audience_id = match audience {
            None => None,
            Some(audience) => audiences::publish_to(&mut *conn, actor, audience).await?,
        };
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO posts \
                 (tenant_id, author_id, kind, title, body, audience_id) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(actor.tenant_id)
        .bind(author_id)
        .bind(kind)
        .bind(&title)
        .bind(&body)
        .bind(audience_id)
        .fetch_one(&mut *conn)
        .await?;
        // Only the news are published pinned; a wall post is pinned later,
        // from its menu.
        if kind == "news" && pinned {
            set_pin(conn, actor.tenant_id, id, true).await?;
        }
        Ok(id)
    }

    /// Toggles the caller's reaction on a post: insert when absent,
    /// delete when present (the (post, employee) primary key makes
    /// duplicates impossible). A post the actor cannot see (another
    /// tenant's, or for an audience they are not in) is rejected exactly
    /// like a nonexistent one, so the reaction always carries the post's tenant
    /// (= the actor's).
    pub async fn toggle_reaction_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
    ) -> Result<(), ServerFnError> {
        // Reactions belong to employees: the column requires the legajo.
        let employee_id = crate::leaves::ssr::linked_employee_id(actor)?;
        ensure_post_visible(pool, actor, post_id).await?;
        let insert = sqlx::query(
            "INSERT INTO post_reactions (tenant_id, post_id, employee_id) \
             VALUES ($1, $2, $3) ON CONFLICT (post_id, employee_id) DO NOTHING",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(employee_id)
        .execute(pool)
        .await?;
        if insert.rows_affected() == 0 {
            sqlx::query(
                "DELETE FROM post_reactions \
                 WHERE post_id = $1 AND employee_id = $2 AND tenant_id = $3",
            )
            .bind(post_id)
            .bind(employee_id)
            .bind(actor.tenant_id)
            .execute(pool)
            .await?;
        }
        Ok(())
    }

    /// Adds a comment to a post: any authenticated user with an active
    /// legajo; bodies follow the module-wide non-empty rule. A post the
    /// actor cannot see (another tenant's, or for an audience they are not
    /// in) is rejected exactly like a nonexistent one, so the comment always
    /// carries the post's tenant (= the actor's).
    pub async fn add_comment_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        body: &str,
    ) -> Result<(), ServerFnError> {
        let author_id = active_employee_id(pool, actor).await?;
        let body = validated_comment_body(body)?;
        ensure_post_visible(pool, actor, post_id).await?;
        sqlx::query(
            "INSERT INTO post_comments (tenant_id, post_id, author_id, body) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(author_id)
        .bind(&body)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The caller's linked employee id, requiring an ACTIVE legajo
    /// (authors and commenters must be current collaborators).
    async fn active_employee_id<'e>(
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
    /// another tenant's, or, for non-admins, one they do not read
    /// ([`reads`]). Same error for all, so a hidden post's existence never
    /// leaks.
    async fn ensure_post_visible(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
    ) -> Result<(), ServerFnError> {
        let (visible,): (bool,) =
            sqlx::query_as(&format!("SELECT EXISTS (SELECT 1 FROM {})", visible_post()))
                .bind(post_id)
                .bind(actor.tenant_id)
                .bind(over_company(actor, Permission::WallReact))
                .bind(actor.employee_id)
                .fetch_one(pool)
                .await?;
        if !visible {
            return Err(ServerFnError::new(NOT_FOUND));
        }
        Ok(())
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
/// (re-exported here so routes keep naming `comms::MuroPage`).
pub use crate::muro::MuroPage;

/// What the composer of Noticias starts from: whom the news may be addressed
/// to (`None`: it could not be read), and the reach of the whole company, or
/// why it is not known.
type Addressing = (Option<Vec<AudienceAxis>>, Result<u64, String>);

/// [`Addressing`] for the signed-in account. Neither failure takes the
/// composer away: the news can still go to the whole company.
async fn addressing() -> Addressing {
    let everyone = audience_reach(Audience::Everyone)
        .await
        .map_err(|err| refusal_text(&err));
    (audience_options().await.ok(), everyone)
}

/// The institutional news channel: everyone reads; admins also get the
/// composer with title, pinning and audience.
#[component]
pub fn NoticiasPage() -> impl IntoView {
    // Bumped by every successful write: `pages` reads the feed again.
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
    let pages = Pages::new(true, refresh);
    let feed = Resource::new(|| (), move |_| pages.first());
    let deleting = DeleteUi::new(refresh);
    let editing = EditUi::new(deleting);
    let failure = |err: ServerFnError| {
        view! {
            <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">{refusal_text(&err)}</p>
        }
        .into_any()
    };

    view! {
        <div class="max-w-3xl mx-auto">
            <h1 id=TITLE_ID tabindex="-1" class="text-2xl font-bold outline-none">"Noticias"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Comunicación institucional: novedades y anuncios de la organización."
            </p>
            <div class="space-y-6">
                {publishes.then(|| view! {
                    <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                        {move || Suspend::new(async move {
                            audiences.await.map(|(axes, everyone)| view! {
                                <NewsComposer axes everyone refresh/>
                            })
                        })}
                    </Suspense>
                })}
                <FeedStale pages/>
                <Transition fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let latest = pages.latest();
                        Suspend::new(async move {
                            let page = match latest {
                                Some(page) => Ok(page),
                                None => feed.await,
                            };
                            match page {
                                Ok(page) => view! {
                                    <PostFeed page pages refresh deleting editing news=true/>
                                }
                                .into_any(),
                                Err(err) => failure(err),
                            }
                        })
                    }}
                </Transition>
            </div>
        </div>
        <DeleteDialog ui=deleting/>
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
    let why = move || match picker.shown() {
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
                                    {refusal_text(err)}
                                </p>
                            }
                            .into_any(),
                            _ => ().into_any(),
                        }}
                        <p class="text-right text-sm text-ink-muted">{why}</p>
                        <Button kind=ButtonType::Submit disabled=blocked>"Publicar noticia"</Button>
                    </div>
                </div>
            </ActionForm>
        </section>
        // Outside the form: nothing in it is sent with the news.
        <ReachedDialog asked axes=named/>
    }
}

/// The feed: one card per post of `page`, and those «Cargar más» adds. The
/// news channel renders the same cards with institutional styling (pinned
/// news already lead — the server orders them).
#[component]
fn PostFeed(
    page: FeedPage,
    pages: Pages,
    refresh: RwSignal<i64>,
    deleting: DeleteUi,
    editing: EditUi,
    news: bool,
) -> impl IntoView {
    let empty = page.rows.is_empty();
    let listing = pages.show(page, deleting);
    view! {
        {if empty {
            view! {
                <p class="rounded-xl border border-slate-200 bg-white px-5 py-4 text-sm text-slate-500">
                    {if news { "Todavía no hay noticias." } else { "Todavía no hay publicaciones." }}
                </p>
            }
            .into_any()
        } else {
            view! {
                <ul class="space-y-4">
                    <For each=move || listing.rows() key=|post| post.id let:post>
                        <li><PostCard post refresh deleting editing news/></li>
                    </For>
                </ul>
                <FeedEnd listing/>
            }
            .into_any()
        }}
    }
}

/// One post: author + timestamp and its menu, its audience, the body (or
/// its editor), the reaction toggle, and expandable comments with their own
/// form.
#[component]
fn PostCard(
    post: PostView,
    refresh: RwSignal<i64>,
    deleting: DeleteUi,
    editing: EditUi,
    news: bool,
) -> impl IntoView {
    // Reacting and commenting, for who holds
    // `comunicacion.reaccionar_y_comentar` (what the shell brought).
    let reacts = crate::permissions::held().has(crate::permissions::Permission::WallReact);
    // Reaction toggle: one form per card, posting the post id.
    let react_action = ServerAction::<ToggleReaction>::new();
    let react_value = react_action.value();

    // A successful toggle re-fetches the feed: the card remounts with the
    // new count and button state.
    Effect::new(move |_| {
        if let Some(Ok(_)) = react_value.get() {
            react_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    // Comment form: same refresh contract.
    let comment_action = ServerAction::<AddComment>::new();
    let comment_value = comment_action.value();
    Effect::new(move |_| {
        if let Some(Ok(_)) = comment_value.get() {
            comment_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let open = editing.card(post.id);
    let edited = open.clone();
    let shown = post.clone();
    let menu_of = Target::from(post.clone());
    // Whether the comments are open is the page's, so a re-fetch, which
    // rebuilds the card, leaves them as they were.
    let id = post.id;
    let on_toggle = move |ev: leptos::ev::Event| {
        let opened = event_target::<web_sys::Element>(&ev).has_attribute("open");
        editing.open_comments.update(|open| {
            if opened {
                open.insert(id);
            } else {
                open.remove(&id);
            }
        });
    };
    // Each form owns its post-id string (the view macro moves attribute
    // values into per-branch closures).
    let react_id = post.id.to_string();
    let comment_id = post.id.to_string();
    // The institutional channel gets a distinct, blue-ruled card.
    let card_class = if news {
        "rounded-xl border border-slate-200 border-l-4 border-l-blue-600 bg-blue-50/50 px-5 py-4"
    } else {
        "rounded-xl border border-slate-200 bg-white px-5 py-4"
    };
    let reaction_class = if post.reacted_by_me {
        "rounded-full bg-red-100 text-red-700 text-sm px-3 py-1 font-medium hover:bg-red-200 transition-colors"
    } else {
        "rounded-full bg-slate-100 text-slate-600 text-sm px-3 py-1 hover:bg-slate-200 transition-colors"
    };
    let comment_count = post.comments.len();

    view! {
        <article class=card_class>
            <div class="flex items-start gap-2">
                <div class="min-w-0 flex-1">
                    <header class="flex flex-wrap items-center gap-2">
                        <span class="font-medium text-slate-900">{post.author_name.clone()}</span>
                        <span class="text-xs text-slate-400">{post.dated()}</span>
                        {(news && post.pinned).then(|| view! {
                            <span class="inline-flex items-center gap-1 whitespace-nowrap rounded-pill bg-brand-50 px-2.5 py-0.5 text-xs font-semibold text-brand-700">
                                <Icon name=IconName::Pin size=14 class="shrink-0"/>
                                <span>"Fijada"</span>
                            </span>
                        })}
                    </header>
                    <PostAudience text=post.audience.text()/>
                </div>
                {move || (!open.get()).then(|| actions_menu(&menu_of, deleting, editing))}
            </div>
            {move || if edited.get() {
                view! { <div class="mt-4"><PostEditor ui=editing/></div> }.into_any()
            } else {
                view! {
                    {shown.title.clone().map(|title| view! {
                        <h3 class="mt-1 font-semibold text-slate-900">{title}</h3>
                    })}
                    <p class="mt-2 text-sm text-slate-700 whitespace-pre-line">{shown.body.clone()}</p>
                }
                .into_any()
            }}
            <div class="mt-3 flex items-center gap-3">
                {if reacts {
                    view! {
                        <ActionForm action=react_action>
                            <input type="hidden" name="post_id" value=react_id/>
                            <button type="submit" class=reaction_class>
                                "❤️ " {post.reaction_count}
                            </button>
                        </ActionForm>
                    }
                    .into_any()
                } else {
                    view! {
                        <span class="text-sm text-slate-600">"❤️ " {post.reaction_count}</span>
                    }
                    .into_any()
                }}
            </div>
            <details
                class="mt-2"
                open=move || editing.open_comments.with(|open| open.contains(&id))
                on:toggle=on_toggle
            >
                <summary
                    id=comments_button_id(id)
                    class="text-sm text-slate-500 cursor-pointer select-none"
                >
                    {comments_label(comment_count)}
                </summary>
                <div class="mt-2">
                    <CommentList comments=post.comments post=id pinned=post.pinned deleting editing/>
                </div>
                {reacts.then(|| view! {
                <div class="mt-2">
                    <ActionForm action=comment_action>
                        <div class="flex flex-wrap items-center gap-2">
                            <input type="hidden" name="post_id" value=comment_id/>
                            <input
                                name="body"
                                required=true
                                placeholder="Escribí un comentario…"
                                class="flex-1 min-w-40 rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
                            />
                            <button
                                type="submit"
                                class="rounded-lg border border-slate-300 text-slate-600 hover:bg-slate-100 text-sm font-semibold px-3 py-2 transition-colors"
                            >
                                "Comentar"
                            </button>
                        </div>
                    </ActionForm>
                </div>
                })}
                {move || match comment_value.get() {
                    Some(Err(ref err)) => view! {
                        <p class="mt-1 text-sm text-red-600">{err.to_string()}</p>
                    }
                    .into_any(),
                    _ => ().into_any(),
                }}
            </details>
        </article>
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
mod pin_tests;

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ssr;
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
        ssr::toggle_reaction_for(&pool, &user, post_id)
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
        assert_eq!(feed[0].reaction_count, 1);
        assert!(feed[0].reacted_by_me, "the caller sees their own reaction");

        // Second toggle on the same post: the row is removed instead of
        // duplicated, and the feed count follows.
        ssr::toggle_reaction_for(&pool, &user, post_id)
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
        assert_eq!(feed[0].reaction_count, 0);
        assert!(!feed[0].reacted_by_me);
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
            let reaction = ssr::toggle_reaction_for(&pool, ventas_user, post_id).await;
            let comment = ssr::add_comment_for(&pool, ventas_user, post_id, "Hola").await;
            for result in [reaction, comment] {
                let message = result.expect_err("invisible post").to_string();
                assert!(message.contains("La publicación no existe."), "{message}");
            }
        }
        assert_eq!(count("SELECT COUNT(*) FROM post_reactions").await, 0);
        assert_eq!(count("SELECT COUNT(*) FROM post_comments").await, 0);

        // Its own department and admins can.
        for user in [tec_user, admin] {
            ssr::toggle_reaction_for(&pool, user, post).await.unwrap();
            ssr::add_comment_for(&pool, user, post, "Bien")
                .await
                .unwrap();
        }
        assert_eq!(count("SELECT COUNT(*) FROM post_reactions").await, 2);
        assert_eq!(count("SELECT COUNT(*) FROM post_comments").await, 2);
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
        ssr::toggle_reaction_for(pool, &employee, post_id)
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
                    post.comments.iter().map(|c| c.body.clone()).collect(),
                    post.reaction_count,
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
            "INSERT INTO post_reactions (tenant_id, post_id, employee_id) VALUES ($1, $2, $3)",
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
            assert!(!wall[0].reacted_by_me);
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
                .iter()
                .map(|c| c.body.as_str())
                .collect::<Vec<_>>(),
            ["Comentario de B"]
        );
        assert_eq!(b_post.reaction_count, 1);
        assert!(b_post.reacted_by_me);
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

        let missing = ssr::toggle_reaction_for(&pool, &a_employee, Uuid::new_v4())
            .await
            .expect_err("a nonexistent post is rejected")
            .to_string();
        let foreign = ssr::toggle_reaction_for(&pool, &a_employee, b.post_id)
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
        assert_eq!(b_post.reaction_count, 1);
        assert!(b_post.reacted_by_me);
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

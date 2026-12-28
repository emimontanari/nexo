//! What the menu of three dots of a card acts on, to pin or delete it
//! ([`super::delete`]) or to edit it ([`super::edit`]): a publication, or a
//! comment of one.

use leptos::prelude::ServerFnError;
use uuid::Uuid;

use crate::attendance::clock::refusal_text;
use crate::comms::{CommentView, PostView, COMMENT_NOT_FOUND, NOT_FOUND};

/// A publication or a comment, as it was when it was chosen.
#[derive(Clone)]
pub(crate) enum Target {
    Post(PostView),
    Comment {
        comment: CommentView,
        /// The publication it is of, and whether that one is pinned.
        post: Uuid,
        pinned: bool,
    },
}

impl From<PostView> for Target {
    fn from(post: PostView) -> Self {
        Target::Post(post)
    }
}

impl Target {
    pub fn id(&self) -> Uuid {
        match self {
            Target::Post(post) => post.id,
            Target::Comment { comment, .. } => comment.id,
        }
    }

    pub fn body(&self) -> &str {
        match self {
            Target::Post(post) => &post.body,
            Target::Comment { comment, .. } => &comment.body,
        }
    }

    /// The title an edit may change ([`PostView::news_title`]).
    pub fn title(&self) -> Option<&str> {
        match self {
            Target::Post(post) => post.news_title(),
            Target::Comment { .. } => None,
        }
    }

    pub fn author_name(&self) -> &str {
        match self {
            Target::Post(post) => &post.author_name,
            Target::Comment { comment, .. } => &comment.author_name,
        }
    }

    /// Whether the viewer wrote it.
    pub fn own(&self) -> bool {
        match self {
            Target::Post(post) => post.own,
            Target::Comment { comment, .. } => comment.own,
        }
    }

    /// Whether the viewer may edit it, as the server said.
    pub fn editable(&self) -> bool {
        match self {
            Target::Post(post) => post.editable,
            Target::Comment { comment, .. } => comment.editable,
        }
    }

    /// Whether it is in the card of a pinned publication.
    pub fn pinned(&self) -> bool {
        match self {
            Target::Post(post) => post.pinned,
            Target::Comment { pinned, .. } => *pinned,
        }
    }

    /// Base of the ids of its menu ([`crate::ui::MenuButton`]).
    pub fn menu_id(&self) -> String {
        match self {
            Target::Post(post) => format!("post-{}-acciones", post.id),
            Target::Comment { comment, .. } => format!("comentario-{}-acciones", comment.id),
        }
    }

    /// Id of the button that opens its menu.
    pub fn menu_button_id(&self) -> String {
        format!("{}-trigger", self.menu_id())
    }

    /// Whether `err`, an answer about it, says that it is not there.
    pub fn is_gone(&self, err: &ServerFnError) -> bool {
        refusal_text(err)
            == match self {
                Target::Post(_) => NOT_FOUND,
                Target::Comment { .. } => COMMENT_NOT_FOUND,
            }
    }

    /// What is said when it was no longer there: somebody else, or another
    /// tab, deleted it while it was still on the page.
    pub fn already_gone(&self) -> &'static str {
        match self {
            Target::Post(_) => "La publicación ya había sido eliminada.",
            Target::Comment { .. } => "El comentario ya había sido eliminado.",
        }
    }
}

/// Id of the button that opens the comments of `post` and says how many
/// there are.
pub(crate) fn comments_button_id(post: Uuid) -> String {
    format!("post-{post}-comentarios-cuenta")
}

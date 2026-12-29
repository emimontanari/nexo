//! What the menu of three dots of a card acts on, to pin or delete it
//! ([`super::delete`]) or to edit it ([`super::edit`]): a publication, or a
//! comment of one.

use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::refusal::refused;
use super::thread::Under;
use crate::comms::{CommentView, PollView, PostView, COMMENT_NOT_FOUND, NOT_FOUND};

/// A publication or a comment, as it was when it was chosen.
#[derive(Clone)]
pub(crate) enum Target {
    Post(Box<PostView>),
    Comment {
        comment: CommentView,
        /// The publication it is of, and whether that one is pinned.
        post: Uuid,
        pinned: bool,
    },
}

impl From<PostView> for Target {
    fn from(post: PostView) -> Self {
        Target::Post(Box::new(post))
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

    /// It, once edited to say `title`, if it has one to edit, and `body`, as
    /// the server keeps them, and with the `poll` that it answered.
    pub fn saying(mut self, title: &str, body: &str, poll: Option<PollView>) -> Self {
        let titled = self.title().is_some();
        let body = body.trim().to_owned();
        match &mut self {
            Target::Post(post) => {
                if titled {
                    post.title = Some(title.trim().to_owned());
                }
                post.body = body;
                post.poll = poll;
                post.edited = true;
            }
            Target::Comment { comment, .. } => {
                comment.body = body;
                comment.edited = true;
            }
        }
        self
    }

    /// Puts what it says in its place among `posts`, which may know more of
    /// the rest of it; nothing when it is not there.
    pub fn write_in(self, posts: &mut [PostView]) {
        match self {
            Target::Post(new) => {
                if let Some(post) = posts.iter_mut().find(|post| post.id == new.id) {
                    post.title = new.title;
                    post.body = new.body;
                    post.poll = new.poll;
                    post.edited = new.edited;
                }
            }
            Target::Comment {
                comment: new, post, ..
            } => {
                let under = Under {
                    post,
                    comment: new.parent,
                };
                let thread = under.thread_in(posts);
                let mut comments = thread.into_iter().flat_map(|thread| &mut thread.rows);
                if let Some(comment) = comments.find(|comment| comment.id == new.id) {
                    comment.body = new.body;
                    comment.edited = new.edited;
                }
            }
        }
    }

    /// The title an edit may change ([`PostView::news_title`]).
    pub fn title(&self) -> Option<&str> {
        match self {
            Target::Post(post) => post.news_title(),
            Target::Comment { .. } => None,
        }
    }

    /// The poll of a publication that has one: an edit may change it while
    /// [`PollView::editing`] says so, and may leave the text blank.
    pub fn poll(&self) -> Option<&PollView> {
        match self {
            Target::Post(post) => post.poll.as_ref(),
            Target::Comment { .. } => None,
        }
    }

    pub fn author_name(&self) -> &str {
        match self {
            Target::Post(post) => &post.author_name,
            Target::Comment { comment, .. } => &comment.author_name,
        }
    }

    /// Whether it is a reply to a comment.
    pub fn is_reply(&self) -> bool {
        matches!(self, Target::Comment { comment, .. } if comment.parent.is_some())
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
            Target::Comment { comment, .. } => format!("{}-acciones", comment_id(comment.id)),
        }
    }

    /// Id of the button that opens its menu.
    pub fn menu_button_id(&self) -> String {
        format!("{}-trigger", self.menu_id())
    }

    /// Whether `err`, an answer about it, says that it is not there.
    pub fn is_gone(&self, err: &ServerFnError) -> bool {
        let gone = match self {
            Target::Post(_) => NOT_FOUND,
            Target::Comment { .. } => COMMENT_NOT_FOUND,
        };
        refused(err).as_deref() == Some(gone)
    }

    /// What is said when it was no longer there: somebody else, or another
    /// tab, deleted it while it was still on the page.
    pub fn already_gone(&self) -> &'static str {
        match self {
            Target::Post(_) => POST_ALREADY_GONE,
            Target::Comment { .. } if self.is_reply() => "La respuesta ya había sido eliminada.",
            Target::Comment { .. } => "El comentario ya había sido eliminado.",
        }
    }
}

/// What is said of a publication that was no longer there.
pub(super) const POST_ALREADY_GONE: &str = "La publicación ya había sido eliminada.";

/// Id of the card of `post`, which may take the focus.
pub(crate) fn card_id(post: Uuid) -> String {
    format!("post-{post}")
}

/// Id of the comment or the reply `comment` in its card, which may take the
/// focus.
pub(super) fn comment_id(comment: Uuid) -> String {
    format!("comentario-{comment}")
}

/// Id of the button that opens the comments of `post` and says how many
/// there are.
pub(crate) fn comments_button_id(post: Uuid) -> String {
    format!("post-{post}-comentarios-cuenta")
}

//! The comments of a publication, in the Muro and in Noticias (T4 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/01-tarjeta-y-menu.html`): each with its menu
//! ([`super::delete`]) and, while its author edits it, its editor
//! ([`super::edit`]).

use leptos::prelude::*;
use uuid::Uuid;

use super::delete::{actions_menu, DeleteUi};
use super::edit::{CommentEditor, EditUi};
use super::target::Target;
use crate::comms::CommentView;
use crate::ui::{Avatar, AvatarSize};

/// The comments of `post`, oldest first; nothing without any.
#[component]
pub(crate) fn CommentList(
    comments: Vec<CommentView>,
    /// The publication they are of, and whether it is pinned.
    post: Uuid,
    pinned: bool,
    deleting: DeleteUi,
    editing: EditUi,
) -> impl IntoView {
    (!comments.is_empty()).then(|| {
        view! {
            <ul aria-label="Comentarios" class="flex flex-col gap-3">
                {comments
                    .into_iter()
                    .map(|comment| view! {
                        <CommentItem comment post pinned deleting editing/>
                    })
                    .collect_view()}
            </ul>
        }
    })
}

/// One comment: author, date and text beside its menu, or its editor.
#[component]
fn CommentItem(
    comment: CommentView,
    post: Uuid,
    pinned: bool,
    deleting: DeleteUi,
    editing: EditUi,
) -> impl IntoView {
    let open = editing.card(comment.id);
    let author = comment.author_name.clone();
    let line = move || {
        let item = Target::Comment {
            comment: comment.clone(),
            post,
            pinned,
        };
        view! {
            <div class="flex items-start gap-1">
                <div class="min-w-0 rounded-xl bg-surface-muted px-3 py-2 text-sm [overflow-wrap:anywhere]">
                    <p>
                        <span class="font-semibold text-ink">{comment.author_name.clone()}</span>
                        <span class="ml-1.5 text-xs text-ink-muted">{comment.dated()}</span>
                    </p>
                    <p class="whitespace-pre-line text-ink">{comment.body.clone()}</p>
                </div>
                // As big as a finger on a phone.
                <div class="flex shrink-0 max-sm:[&>div>button]:size-11">
                    {actions_menu(&item, deleting, editing)}
                </div>
            </div>
        }
    };
    view! {
        <li class="flex gap-2">
            <Avatar name=author size=AvatarSize::Sm decorative=true/>
            <div class="min-w-0 flex-1">
                {move || if open.get() {
                    view! { <CommentEditor ui=editing/> }.into_any()
                } else {
                    line().into_any()
                }}
            </div>
        </li>
    }
}

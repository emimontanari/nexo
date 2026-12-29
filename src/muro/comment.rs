//! The comments of a publication and the replies to them, in the Muro and in
//! Noticias (T4 and T8 of `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/01-tarjeta-y-menu.html` and
//! `02-reacciones-y-respuestas.html`): each with its menu
//! ([`super::delete`]) and, while its author edits it, its editor
//! ([`super::edit`]); the form that writes another comment ([`CommentForm`])
//! and, under each one, that of a reply ([`ReplyForm`]). How many of them
//! show is [`super::thread`]'s.
//!
//! The page holds [`CommentUi`], what is written and not sent, outside the
//! feed: a re-fetch rebuilds the cards that changed and loses none of it. When
//! the feed cannot be read again after publishing one, it goes on screen all
//! the same ([`CommentUi::take_unread`]).

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use leptos::web_sys;
use uuid::Uuid;

use super::delete::{actions_menu, DeleteUi};
use super::edit::CommentEditor;
use super::feed::FeedUi;
use super::focus::focus;
use super::refusal::{refused, why};
use super::target::{comment_id, Target, POST_ALREADY_GONE};
use super::thread::{ShowMore, ThreadUi, Under, LINK};
use crate::comms::{
    add_comment, AddComment, CommentView, FeedPage, PostView, Thread, COMMENT_NOT_FOUND, NOT_FOUND,
};
use crate::ui::{Avatar, AvatarSize, Button, ButtonSize, ButtonType, ButtonVariant};

/// What is said of a comment that is published and does not show.
const PUBLISHED: &str = "Comentario publicado.";

/// The comments and the replies being written, by what they are under: at
/// most one for each publication or comment that somebody wrote under since
/// the page was opened, so nothing bounds them but that. That of a reply is
/// there while its form is open.
#[derive(Clone, Copy)]
pub(crate) struct CommentUi {
    drafts: RwSignal<HashMap<Under, Draft>>,
    /// Those published since the feed was last read.
    unread: RwSignal<Vec<Published>>,
    /// How many show of each thread: those of `page`.
    pub(super) threads: ThreadUi,
    /// Re-reads the feed and says what happened.
    page: DeleteUi,
}

/// A comment or a reply just published, as the server says it.
#[derive(Clone)]
pub(super) struct Published {
    /// The publication it is for.
    post: Uuid,
    comment: CommentView,
}

impl Published {
    fn under(&self) -> Under {
        Under {
            post: self.post,
            comment: self.comment.parent,
        }
    }

    /// Whether it is a comment that `feed` does not bring, of a publication
    /// that it does.
    fn is_below(&self, feed: &FeedPage) -> bool {
        self.comment.parent.is_none()
            && feed.rows.iter().any(|post| {
                let rows = &post.comments.rows;
                post.id == self.post && rows.iter().all(|of| of.id != self.comment.id)
            })
    }

    /// Puts it after the others of its thread, among `posts`; nothing when
    /// that one is not there, or has it already.
    pub fn write_in(self, posts: &mut [PostView]) {
        let Some(thread) = self.under().thread_in(posts) else {
            return;
        };
        if thread.rows.iter().any(|of| of.id == self.comment.id) {
            return;
        }
        thread.rows.push(self.comment);
        if let Some(post) = posts.iter_mut().find(|post| post.id == self.post) {
            post.comment_count += 1;
        }
    }
}

/// A comment or a reply that is not published yet.
#[derive(Clone, Default)]
struct Draft {
    text: String,
    /// Whether it is on its way.
    sending: bool,
    /// Why the last attempt did not go through.
    failed: Option<String>,
}

impl CommentUi {
    /// Nothing written, on the page of `page`.
    pub fn new(page: DeleteUi) -> Self {
        Self {
            drafts: RwSignal::new(HashMap::new()),
            unread: RwSignal::new(Vec::new()),
            threads: page.threads,
            page,
        }
    }

    /// What is written under `under`.
    fn text(self, under: impl Into<Under>) -> String {
        let under = under.into();
        let text = |all: &HashMap<Under, Draft>| Some(all.get(&under)?.text.clone());
        self.drafts.with(text).unwrap_or_default()
    }

    fn failed(self, under: Under) -> Option<String> {
        self.drafts.with(|all| all.get(&under)?.failed.clone())
    }

    fn write(self, under: impl Into<Under>, text: String) {
        self.drafts
            .update(|all| all.entry(under.into()).or_default().text = text);
    }

    /// Whether the form of a reply under `under` is open. Not in the arena of
    /// its card, as [`super::edit::EditUi::card`].
    fn replying(self, under: Under) -> ArcMemo<bool> {
        ArcMemo::new(move |_| self.drafts.with(|all| all.contains_key(&under)))
    }

    /// Opens the form of a reply under `under`. Any other one with nothing
    /// written closes; with something, it stays.
    fn open(self, under: Under) {
        self.drafts.update(|all| {
            let blank = |draft: &Draft| !draft.sending && draft.text.trim().is_empty();
            all.retain(|of, draft| of.comment.is_none() || *of == under || !blank(draft));
            all.entry(under).or_default();
        });
    }

    /// «Responder»: the form, with the focus in its text.
    fn reply(self, under: Under) {
        self.open(under);
        // Once it is under its comment.
        request_animation_frame(move || focus(&field_id(under)));
    }

    /// Whether Escape closes the form of the reply under `under`: nothing is
    /// written.
    fn escapes(self, under: Under) -> bool {
        self.drafts.with_untracked(|all| {
            let draft = all.get(&under);
            draft.is_some_and(|draft| draft.text.trim().is_empty())
        })
    }

    /// Closes the form of the reply under `under` and forgets what was
    /// written; not while it is on its way. Whether it did.
    fn close(self, under: Under) -> bool {
        let sending = |all: &HashMap<_, Draft>| all.get(&under).is_some_and(|of| of.sending);
        if self.drafts.with_untracked(sending) {
            return false;
        }
        self.drafts.update(|all| drop(all.remove(&under)));
        true
    }

    /// «Cancelar»: without the form, the focus goes back to «Responder».
    fn cancel(self, under: Under) {
        if self.close(under) {
            request_animation_frame(move || focus(&reply_button_id(under)));
        }
    }

    /// The feed was read again: it has every one published. Forgets what is
    /// written for a publication or a comment that is known to be gone, one
    /// of `gone` or not where it would be ([`Under::is_gone`]). For any other
    /// it stays, until «Cargar más» or «Mostrar N … más» brings it back.
    ///
    /// A comment further down than the feed brings of its thread is said to
    /// be published: nobody sees it there.
    pub(super) fn read(self, feed: &FeedPage, gone: &[Uuid]) {
        let below = |all: &Vec<Published>| all.iter().any(|one| one.is_below(feed));
        if self.unread.with_untracked(below) {
            self.page.say(PUBLISHED);
        }
        self.unread.set(Vec::new());
        self.threads.read(feed, gone);
        self.drafts
            .update(|all| all.retain(|under, _| !under.is_gone(feed, gone)));
    }

    /// The feed could not be read again: takes those published since it was,
    /// once, for its cards to be built with them, and says that they were (a
    /// reply was said already): the page also says that it is not up to
    /// date.
    pub(super) fn take_unread(self) -> Vec<Published> {
        let published = self.unread.get_untracked();
        self.unread.set(Vec::new());
        if published.iter().any(|one| one.comment.parent.is_none()) {
            self.page.say(PUBLISHED);
        }
        published
    }

    /// Publishes what is written under `under`.
    fn send(self, under: Under) {
        let Some(text) = self.begins(under) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let parent = under.comment.map(|id| id.to_string());
            let result = add_comment(under.post.to_string(), text.clone(), parent).await;
            // The page may be gone when the answer arrives.
            if self.drafts.try_with_untracked(|_| ()).is_some() {
                self.answered(under, &text, result);
            }
        });
    }

    /// What to publish under `under`, now on its way; nothing while one is.
    fn begins(self, under: impl Into<Under>) -> Option<String> {
        let mut text = None;
        self.drafts.update(|all| {
            let draft = all.entry(under.into()).or_default();
            if !draft.sending {
                draft.sending = true;
                draft.failed = None;
                text = Some(draft.text.clone());
            }
        });
        text
    }

    /// Takes the answer to publishing `sent` under `under`: published, it is
    /// not a draft any more, unless something else was written meanwhile, and
    /// its thread opens down to it. Once the feed is read again, the field
    /// takes the focus, or, after a reply, whose form is closed, «Responder».
    /// For a publication that is not there any more, its card leaves.
    fn answered(
        self,
        under: impl Into<Under>,
        sent: &str,
        result: Result<CommentView, ServerFnError>,
    ) {
        let under = under.into();
        let refusal = result.as_ref().err().and_then(refused);
        let post_gone = refusal.as_deref() == Some(NOT_FOUND);
        self.drafts.update(|all| {
            let Some(draft) = all.get_mut(&under) else {
                return;
            };
            draft.sending = false;
            match &result {
                Ok(_) if draft.text == sent => {
                    all.remove(&under);
                }
                Ok(_) => {}
                Err(_) if post_gone => {}
                Err(err) => draft.failed = Some(why(err)),
            }
        });
        let post = under.post;
        match result {
            Ok(comment) => {
                self.threads.open_to(under, comment.seq);
                self.unread
                    .update(|all| all.push(Published { post, comment }));
                let closed = !untrack(|| self.replying(under).get());
                let focused = if under.comment.is_some() && closed {
                    reply_button_id(under)
                } else {
                    field_id(under)
                };
                self.page.awaits_in(post, focused, Some(send_id(under)));
                if under.comment.is_some() {
                    self.page.say("Respuesta publicada.");
                }
                self.page.reload();
            }
            Err(_) if post_gone => {
                self.page.is_gone(post);
                self.page.awaits_in(post, field_id(under), None);
                self.page.reload();
                self.page.say(POST_ALREADY_GONE);
            }
            // Its text stays on its card, while that one does.
            Err(_) => {
                let gone = refusal.as_deref() == Some(COMMENT_NOT_FOUND);
                if let Some(comment) = under.comment.filter(|_| gone) {
                    self.page.is_gone(comment);
                }
            }
        }
    }
}

/// Id of the «Responder» of the comment `under` is of.
pub(super) fn reply_button_id(under: Under) -> String {
    format!("{}-responder", comment_id(under.id()))
}

/// Id of the field that writes under `under`.
fn field_id(under: impl Into<Under>) -> String {
    let under = under.into();
    match under.comment {
        None => format!("post-{}-comentario", under.post),
        Some(comment) => format!("{}-respuesta", comment_id(comment)),
    }
}

/// Id of the button that sends what is written there.
fn send_id(under: Under) -> String {
    format!("{}-enviar", field_id(under))
}

/// The text being written under `under`, called `label` for who does not see
/// it: a pill, as big as a finger on a phone.
#[component]
fn Field(under: Under, ui: CommentUi, label: String, placeholder: String) -> impl IntoView {
    view! {
        <label for=field_id(under) class="sr-only">{label}</label>
        <input
            id=field_id(under)
            name="body"
            required=true
            maxlength="2000"
            autocomplete="off"
            placeholder=placeholder
            value=untrack(move || ui.text(under))
            prop:value=move || ui.text(under)
            on:input=move |ev| ui.write(under, event_target_value(&ev))
            class="h-10 min-w-0 flex-[1_1_10rem] rounded-pill border border-line-strong bg-surface px-4 text-sm text-ink placeholder:text-ink-subtle focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600 max-sm:h-11"
        />
    }
}

/// Why what is written under `under` could not be published.
#[component]
fn NotPublished(under: Under, ui: CommentUi) -> impl IntoView {
    move || {
        ui.failed(under).map(|why| {
            view! { <p role="alert" class="text-sm text-danger-fg">{why}</p> }
        })
    }
}

/// The form that writes a comment for `post`, of `author`, and why the last
/// one could not be published.
#[component]
pub(crate) fn CommentForm(post: Uuid, author: String, ui: CommentUi) -> impl IntoView {
    let under = Under::from(post);
    view! {
        // Before the page is awake, the browser sends it by itself.
        <form
            action=AddComment::url()
            method="post"
            on:submit=move |ev| {
                ev.prevent_default();
                ui.send(under);
            }
        >
            <input type="hidden" name="post_id" value=post.to_string()/>
            <div class="flex flex-wrap items-center gap-2">
                <Field
                    under
                    ui
                    label=format!("Escribí un comentario para {author}")
                    placeholder="Escribí un comentario…".to_owned()
                />
                <Button
                    kind=ButtonType::Submit
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    class="max-sm:h-11"
                    attr:id=send_id(under)
                >
                    "Enviar"
                </Button>
            </div>
        </form>
        <NotPublished under ui/>
    }
}

/// The comments of `post` that show, the first one written first, and
/// «Mostrar N comentarios más»; nothing without any.
#[component]
pub(crate) fn CommentList(
    comments: Thread,
    /// The publication they are of, and whether it is pinned.
    post: Uuid,
    pinned: bool,
    ui: FeedUi,
) -> impl IntoView {
    let under = Under::from(post);
    let threads = ui.commenting.threads;
    let any = !comments.rows.is_empty();
    let thread = threads.show(under, comments);
    let rows = thread.clone();
    any.then(|| {
        view! {
            <ul aria-label="Comentarios" class="flex flex-col gap-3">
                <For each=move || rows.get().rows key=|comment| comment.id let:comment>
                    <TopComment comment post pinned ui/>
                </For>
            </ul>
            <ShowMore under thread ui=threads/>
        }
    })
}

/// A comment of the publication with what is under it: «Responder», for who
/// comments and while it is not being edited, its replies and the form of
/// another one.
#[component]
fn TopComment(comment: CommentView, post: Uuid, pinned: bool, ui: FeedUi) -> impl IntoView {
    let under = Under {
        post,
        comment: Some(comment.id),
    };
    let writes = ui.commenting;
    let author = comment.author_name.clone();
    let thread = writes.threads.show(under, comment.replies.clone());
    let any = !comment.replies.rows.is_empty();
    let rows = thread.clone();
    let edited = ui.editing.card(comment.id);
    let replying = writes.replying(under);
    let (list_label, button_label) = (
        format!("Respuestas a {author}"),
        format!("Responder a {author}"),
    );
    let below = view! {
        {move || (ui.reacts && !edited.get()).then(|| view! {
            <button
                type="button"
                id=reply_button_id(under)
                aria-label=button_label.clone()
                class=LINK
                on:click=move |_| writes.reply(under)
            >
                "Responder"
            </button>
        })}
        // On a phone, under the picture of their comment too.
        <div class="mt-1 flex flex-col gap-2 empty:hidden max-sm:-ml-6">
            {any.then(|| view! {
                <ul aria-label=list_label class="flex flex-col gap-2">
                    <For each=move || rows.get().rows key=|reply| reply.id let:reply>
                        <CommentItem comment=reply post pinned ui/>
                    </For>
                </ul>
                <ShowMore under thread ui=writes.threads/>
            })}
            {move || (ui.reacts && replying.get()).then(|| view! {
                <ReplyForm under author=author.clone() ui=writes/>
            })}
        </div>
    }
    .into_any();
    view! { <CommentItem comment post pinned ui below/> }
}

/// One comment, or one reply: author, date and text beside its menu, or its
/// editor; and, of a comment, what goes below.
#[component]
fn CommentItem(
    comment: CommentView,
    post: Uuid,
    pinned: bool,
    ui: FeedUi,
    #[prop(optional)] below: Option<AnyView>,
) -> impl IntoView {
    let (deleting, editing) = (ui.deleting, ui.editing);
    let open = editing.card(comment.id);
    let id = comment_id(comment.id);
    let author = comment.author_name.clone();
    // Of a reply, smaller on a phone.
    let picture = if comment.parent.is_some() {
        "max-sm:*:size-6 max-sm:*:text-[0.625rem]"
    } else {
        ""
    };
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
                {actions_menu(&item, deleting, editing)}
            </div>
        }
    };
    view! {
        <li
            id=id
            // It takes the focus when what had it is gone.
            tabindex="-1"
            class="flex gap-2 rounded-control focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
        >
            <Avatar name=author size=AvatarSize::Sm decorative=true class=picture/>
            <div class="min-w-0 flex-1">
                {move || if open.get() {
                    view! { <CommentEditor ui=editing/> }.into_any()
                } else {
                    line().into_any()
                }}
                {below}
            </div>
        </li>
    }
}

/// The form of a reply to the comment `under` is of, by `author`: Escape
/// closes it when nothing is written, and «Cancelar» always.
#[component]
fn ReplyForm(under: Under, author: String, ui: CommentUi) -> impl IntoView {
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" && ui.escapes(under) {
            ev.prevent_default();
            ev.stop_propagation();
            ui.cancel(under);
        }
    };
    let first_name = author.split_whitespace().next().unwrap_or_default();
    let placeholder = format!("Respondé a {first_name}…");
    view! {
        <form
            on:submit=move |ev| {
                ev.prevent_default();
                ui.send(under);
            }
            on:keydown=on_keydown
        >
            <div class="flex flex-wrap items-center gap-2">
                <Field under ui label=format!("Tu respuesta a {author}") placeholder/>
                <Button
                    kind=ButtonType::Submit
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    class="max-sm:h-11"
                    attr:id=send_id(under)
                >
                    "Responder"
                </Button>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    class="max-sm:h-11"
                    attr:id=format!("{}-cancelar", field_id(under))
                    on:click=move |_| ui.cancel(under)
                >
                    "Cancelar"
                </Button>
            </div>
        </form>
        <NotPublished under ui/>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::muro::delete::DeleteDialog;
    use crate::muro::feed::{Feed, FeedUi};
    use crate::muro::pages::FeedStale;
    use crate::muro::target::{card_id, comments_button_id};
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    fn post(n: u128) -> PostView {
        PostView {
            id: Uuid::from_u128(n),
            kind: "post".into(),
            title: None,
            body: "Hola".into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: AudienceLabel::Everyone,
            own: false,
            editable: false,
            pinned: false,
            created_label: "hoy".into(),
            edited: false,
            reactions: Vec::new(),
            my_reaction: None,
            comment_count: 0,
            views: 0,
            readers: false,
            unseen: false,
            poll: None,
            comments: Thread::default(),
        }
    }

    /// The comment `n`, of the viewer.
    fn comment(n: u128, body: &str) -> CommentView {
        CommentView {
            id: Uuid::from_u128(n),
            seq: n as i64,
            parent: None,
            author_name: "Ana Prueba".into(),
            body: body.into(),
            created_label: "hoy".into(),
            own: true,
            editable: true,
            edited: false,
            replies: Thread::default(),
        }
    }

    fn page(posts: &[u128], next: Option<i64>) -> FeedPage {
        FeedPage {
            rows: posts.iter().map(|n| post(*n)).collect(),
            total: posts.len() as u64,
            next,
        }
    }

    /// Runs `test` with the state of the page of who comments.
    fn commenting(test: impl FnOnce(FeedUi)) {
        Owner::new().with(|| {
            let mut ui = FeedUi::new(false, RwSignal::new(0));
            ui.reacts = true;
            test(ui);
        });
    }

    /// The cards built with `feed`.
    fn cards(ui: FeedUi, feed: FeedPage) -> String {
        let html = view! { <Feed page=feed ui/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// What the field of the publication `n` has in `html`.
    fn written(html: &str, n: u128) -> String {
        let id = format!(r#"id="{}""#, field_id(Uuid::from_u128(n)));
        let field = open_tags(html, &id)[0];
        attr(field, "value").unwrap_or_default().to_owned()
    }

    /// A comment being written is there after any other change: the feed read
    /// again builds the cards again, and one that could not be, too. It goes
    /// with its publication.
    #[test]
    fn what_is_written_stays_when_the_cards_are_built_again() {
        commenting(|ui| {
            let (it, other) = (Uuid::from_u128(7), Uuid::from_u128(8));
            assert_eq!(written(&cards(ui, page(&[8, 7], None)), 7), "");
            ui.commenting.write(it, "Muy bi".into());
            ui.commenting.write(other, "Gracias".into());

            // Reacting on another card, or anything else.
            ui.deleting.reload();
            ui.pages.answered(1, Ok(page(&[9, 8, 7], None)));
            let html = cards(ui, ui.pages.on_screen().unwrap());
            assert_eq!(written(&html, 9), "");
            assert_eq!(written(&html, 8), "Gracias");
            assert_eq!(written(&html, 7), "Muy bi");

            ui.deleting.reload();
            let refused = Err(ServerFnError::new("Sin conexión"));
            ui.pages.answered(2, refused);
            assert_eq!(ui.commenting.text(it), "Muy bi");

            // Its publication left.
            ui.deleting.reload();
            ui.pages.answered(3, Ok(page(&[9, 8], None)));
            assert_eq!(ui.commenting.text(it), "");
            assert_eq!(ui.commenting.text(other), "Gracias");
        });
    }

    /// The feed may come back shorter than it was loaded: what was below is
    /// not gone, nor what was being written there.
    #[test]
    fn what_is_written_below_a_shorter_feed_stays() {
        commenting(|ui| {
            let below = Uuid::from_u128(3);
            cards(ui, page(&[9, 8, 3], Some(3)));
            ui.commenting.write(below, "Muy bi".into());
            ui.deleting.reload();
            ui.pages.answered(1, Ok(page(&[9, 8], Some(8))));
            assert_eq!(ui.commenting.text(below), "Muy bi");
        });
    }

    /// Read again as far down as it was loaded, the feed may go on below, and
    /// one that is not there may be there: an old one, unpinned. What was
    /// written for it comes back with its card.
    #[test]
    fn what_is_written_for_one_that_went_below_comes_back_with_it() {
        commenting(|ui| {
            let it = Uuid::from_u128(3);
            let mut first = page(&[3, 9, 8], Some(8));
            first.rows[0].pinned = true;
            cards(ui, first);
            ui.commenting.write(it, "Muy bi".into());
            ui.deleting.reload();
            ui.pages.answered(1, Ok(page(&[9, 8], Some(8))));
            assert_eq!(ui.commenting.text(it), "Muy bi");
            // «Cargar más».
            let html = cards(ui, page(&[9, 8, 3], None));
            assert_eq!(written(&html, 3), "Muy bi");
            // Read to its end without it, it is gone.
            ui.deleting.reload();
            ui.pages.answered(2, Ok(page(&[9, 8], None)));
            assert_eq!(ui.commenting.text(it), "");
        });
    }

    /// One deleted from here, or that the server says is not there, takes
    /// what was written for it with it, however much there is below; not
    /// while its card stays, nor when what is gone is one of its comments.
    #[test]
    fn what_is_written_for_one_deleted_goes_with_it() {
        let gone = |ui: FeedUi| ui.deleting.gone(&post(7).into(), false);
        let not_there = |ui: FeedUi| {
            let it = Uuid::from_u128(7);
            ui.commenting.begins(it);
            let said = Err(ServerFnError::new(NOT_FOUND));
            ui.commenting.answered(it, "Muy bi", said);
        };
        let its_comment = |ui: FeedUi| {
            let item = Target::Comment {
                comment: comment(70, "Hola"),
                post: Uuid::from_u128(7),
                pinned: false,
            };
            ui.deleting.gone(&item, false);
        };
        let cases: [(&dyn Fn(FeedUi), &str); 3] =
            [(&gone, ""), (&not_there, ""), (&its_comment, "Muy bi")];
        for (at, (happens, left)) in cases.into_iter().enumerate() {
            commenting(|ui| {
                let (it, other) = (Uuid::from_u128(7), Uuid::from_u128(8));
                cards(ui, page(&[9, 8, 7], Some(7)));
                ui.commenting.write(it, "Muy bi".into());
                ui.commenting.write(other, "Gracias".into());
                happens(ui);
                let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
                ui.pages.answered(1, Err(unreached));
                assert_eq!(ui.commenting.text(it), "Muy bi", "{at}: its card stays");
                ui.deleting.reload();
                ui.pages.answered(2, Ok(page(&[9], Some(6))));
                assert_eq!(ui.commenting.text(it), left, "{at}");
                assert_eq!(ui.commenting.text(other), "Gracias", "{at}: below");
            });
        }
    }

    /// Its publication was deleted elsewhere: as with any other action, the
    /// feed is read again without its card and it is said, only once.
    #[test]
    fn a_comment_for_one_deleted_elsewhere_takes_its_card_away() {
        for of in [Under::from(Uuid::from_u128(7)), under(70)] {
            commenting(|ui| {
                cards(ui, answered_page(&[8, 7], None, 0));
                ui.commenting.write(of, "Muy bien".into());
                ui.commenting.begins(of);
                let gone = Err(ServerFnError::new(NOT_FOUND));
                ui.commenting.answered(of, "Muy bien", gone);
                assert_eq!(ui.deleting.refresh.get_untracked(), 1);
                assert_eq!(said(ui, "La publicación ya había sido eliminada."), 1);
                let html = cards(ui, answered_page(&[8, 7], None, 0));
                assert!(!html.contains("La publicación no existe."), "{html}");
                ui.pages.answered(1, Ok(page(&[8], None)));
                assert_eq!(ui.commenting.text(of), "");
                let next = Uuid::from_u128(8);
                assert_eq!(ui.deleting.focused(&[next]), Some(card_id(next)));
            });
        }
    }

    /// Published, the field is empty, the feed is read again and the field
    /// takes the focus once its card is back; sent once, however many times
    /// it is asked.
    #[test]
    fn once_published_the_field_is_empty_and_has_the_focus() {
        commenting(|ui| {
            let it = Uuid::from_u128(7);
            ui.commenting.write(it, "Muy bien".into());
            assert_eq!(ui.commenting.begins(it).as_deref(), Some("Muy bien"));
            assert_eq!(ui.commenting.begins(it), None, "on its way");
            assert_eq!(ui.commenting.text(it), "Muy bien");
            ui.commenting
                .answered(it, "Muy bien", Ok(comment(70, "Muy bien")));
            assert_eq!(ui.commenting.text(it), "");
            assert_eq!(ui.deleting.refresh.get_untracked(), 1);
            assert_eq!(ui.deleting.focused(&[it]), Some(field_id(it)));

            // What was written meanwhile is another one.
            ui.commenting.write(it, "Otra".into());
            ui.commenting.begins(it);
            ui.commenting.write(it, "Otra cosa".into());
            ui.commenting.answered(it, "Otra", Ok(comment(71, "Otra")));
            assert_eq!(ui.commenting.text(it), "Otra cosa");
            assert_eq!(ui.commenting.begins(it).as_deref(), Some("Otra cosa"));
        });
    }

    /// Published, but the feed cannot be read again: its card has it, after
    /// the others, and the page says both things, so nobody publishes it
    /// twice. Read again, it is as the server says.
    #[test]
    fn one_published_is_on_screen_though_the_feed_cannot_be_read_again() {
        commenting(|ui| {
            let it = Uuid::from_u128(7);
            let not_read_again = || {
                let asked = ui.deleting.refresh.get_untracked();
                let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
                ui.pages.answered(asked, Err(unreached));
            };
            let publish = |n: u128, body: &str| {
                ui.commenting.write(it, body.into());
                assert_eq!(ui.commenting.begins(it).as_deref(), Some(body));
                ui.commenting.answered(it, body, Ok(comment(n, body)));
            };
            let said = || {
                let html = view! { <DeleteDialog ui=ui.deleting/> }.to_html();
                html.matches("Comentario publicado.").count()
            };
            let stale = || view! { <FeedStale pages=ui.pages/> }.to_html();
            let bodies = |feed: &FeedPage| -> Vec<Vec<String>> {
                let of =
                    |row: &PostView| row.comments.rows.iter().map(|c| c.body.clone()).collect();
                feed.rows.iter().map(of).collect()
            };
            let none = Vec::<String>::new();

            let mut first = page(&[8, 7], Some(7));
            first.rows[1].comments.rows = vec![comment(70, "Primero")];
            first.rows[1].comment_count = 1;
            cards(ui, first);
            publish(71, "Muy bien");
            // Until then, the card says it.
            assert_eq!(said(), 0);
            not_read_again();
            let shown = ui.pages.on_screen().expect("with what was published");
            assert_eq!((shown.total, shown.next), (2, Some(7)));
            assert_eq!(
                bodies(&shown),
                [none.clone(), vec!["Primero".into(), "Muy bien".into()]]
            );
            let html = cards(ui, shown);
            assert_eq!(written(&html, 7), "");
            assert_eq!(html.matches(">Muy bien</p>").count(), 1, "{html}");
            assert!(html.contains(">2 comentarios<"), "{html}");
            assert_eq!(said(), 1);
            assert!(stale().contains(">Reintentar</button>"), "{}", stale());

            // Asked again without luck, it is there once, and said once (only
            // the last message is on the page); and so is another.
            ui.deleting.say("Otro aviso.");
            ui.deleting.reload();
            not_read_again();
            assert_eq!(said(), 0);
            publish(72, "Gracias");
            // A page that came meanwhile may have it already.
            let mut brought = ui.pages.on_screen().unwrap();
            brought.rows[1].comments.rows.push(comment(72, "Gracias"));
            cards(ui, brought);
            not_read_again();
            let all = ["Primero", "Muy bien", "Gracias"]
                .map(String::from)
                .to_vec();
            assert_eq!(bodies(&ui.pages.on_screen().unwrap()), [none.clone(), all]);
            assert_eq!(said(), 1);

            // Read again, nothing is put back over what the server says.
            publish(73, "Otra");
            let asked = ui.deleting.refresh.get_untracked();
            ui.pages.answered(asked, Ok(page(&[8, 7], Some(7))));
            assert!(!stale().contains("alert"), "{}", stale());
            cards(ui, ui.pages.on_screen().unwrap());
            ui.deleting.reload();
            not_read_again();
            assert_eq!(bodies(&ui.pages.on_screen().unwrap()), [none.clone(), none]);
        });
    }

    /// The reply `n` to the comment `to`, of the viewer.
    fn reply(n: u128, to: u128, body: &str) -> CommentView {
        CommentView {
            parent: Some(Uuid::from_u128(to)),
            ..comment(n, body)
        }
    }

    /// Under the comment `n` of the publication 7.
    fn under(n: u128) -> Under {
        Under {
            post: Uuid::from_u128(7),
            comment: Some(Uuid::from_u128(n)),
        }
    }

    /// The publications `posts`, of which the 7 has the comments 70 (with
    /// the reply 700) and 71, and `more` after them.
    fn answered_page(posts: &[u128], next: Option<i64>, more: i64) -> FeedPage {
        let mut feed = page(posts, next);
        let of = feed.rows.iter_mut().find(|post| post.id.as_u128() == 7);
        let post = of.expect("the publication 7");
        let mut first = comment(70, "Primero");
        first.author_name = "Lucía Benítez".into();
        first.replies.rows = vec![reply(700, 70, "De nada")];
        post.comments.rows = vec![first, comment(71, "Segundo")];
        post.comments.more = more;
        post.comments.next = (more > 0).then_some(71);
        post.comment_count = 3 + more;
        feed
    }

    /// The feed could not be read again after the last change.
    fn not_read_again(ui: FeedUi) {
        let asked = ui.deleting.refresh.get_untracked();
        let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
        ui.pages.answered(asked, Err(unreached));
    }

    /// How many times the page says `what`.
    fn said(ui: FeedUi, what: &str) -> usize {
        let html = view! { <DeleteDialog ui=ui.deleting/> }.to_html();
        html.matches(what).count()
    }

    /// The forms of replies in `html`: the label and the text of each.
    fn replying(html: &str) -> Vec<(String, String)> {
        let fields = open_tags(html, "-respuesta\"").into_iter();
        fields
            .filter(|tag| tag.starts_with("<input"))
            .map(|tag| {
                let of = format!(r#"for="{}""#, attr(tag, "id").unwrap());
                let label = open_tags(html, &of)[0];
                let label = &html[html.find(label).unwrap() + label.len()..];
                let label = label[..label.find('<').unwrap()].to_owned();
                (label, attr(tag, "value").unwrap_or_default().to_owned())
            })
            .collect()
    }

    /// «Responder», under each comment and under no reply, opens the form
    /// there, as the design draws it; only for who comments.
    #[test]
    fn a_comment_is_replied_to_under_it() {
        commenting(|ui| {
            let feed = || answered_page(&[7], None, 0);
            let html = cards(ui, feed());
            assert_eq!(replying(&html), []);
            assert_eq!(html.matches(">Responder</button>").count(), 2, "{html}");
            ui.commenting.open(under(70));
            let html = cards(ui, feed());
            let label = "Tu respuesta a Lucía Benítez".to_owned();
            assert_eq!(replying(&html), [(label, String::new())]);
            let field = format!(r#"id="{}""#, field_id(under(70)));
            let field = open_tags(&html, &field)[0];
            assert_eq!(attr(field, "placeholder"), Some("Respondé a Lucía…"));
            assert_eq!(attr(field, "maxlength"), Some("2000"));
            // After the replies of its comment and before the next one.
            let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("{text}: {html}"));
            assert!(at(">De nada<") < at(field) && at(field) < at(">Segundo<"));
            let form = &html[at(field)..];
            let send = form.find(">Responder</button>").expect("it is sent");
            assert!(send < form.find(">Cancelar</button>").expect("or not"));

            let mut reader = ui;
            reader.reacts = false;
            let html = cards(reader, feed());
            assert!(!html.contains(">Responder<"), "{html}");
            assert_eq!(replying(&html), []);
        });
    }

    /// What is written stays when the cards are built again, and when another
    /// comment is replied to; only «Cancelar», or closing it with nothing
    /// written, forgets it.
    #[test]
    fn a_reply_being_written_stays_until_it_is_cancelled() {
        commenting(|ui| {
            let texts = || {
                let html = cards(ui, answered_page(&[7], None, 0));
                let all = replying(&html).into_iter();
                all.map(|(_, text)| text).collect::<Vec<_>>()
            };
            let it = ui.commenting;
            it.open(under(70));
            // Nothing is written there: only the other one is open.
            it.open(under(71));
            assert!(!it.replying(under(70)).get_untracked());
            assert!(it.replying(under(71)).get_untracked());
            it.write(under(71), "Muy bi".into());
            it.open(under(70));
            assert_eq!(texts(), ["", "Muy bi"]);
            it.write(under(70), " ".into());
            it.write(Uuid::from_u128(7), "Un comentario".into());

            // Reacting, or anything else, reads the feed again; or cannot.
            ui.deleting.reload();
            ui.pages.answered(1, Ok(answered_page(&[7], None, 0)));
            assert_eq!(texts(), [" ", "Muy bi"]);
            ui.deleting.reload();
            not_read_again(ui);
            assert_eq!(texts(), [" ", "Muy bi"]);

            // Escape closes only one with nothing written.
            assert!(it.escapes(under(70)) && !it.escapes(under(71)));
            assert!(it.close(under(70)));
            assert_eq!(texts(), ["Muy bi"]);
            // Not while it is on its way.
            assert_eq!(it.begins(under(71)).as_deref(), Some("Muy bi"));
            assert!(!it.close(under(71)));
            assert_eq!(texts(), ["Muy bi"]);
            it.answered(under(71), "Muy bi", Err(ServerFnError::new("No.")));
            assert!(it.close(under(71)));
            assert_eq!(texts(), Vec::<String>::new());
            assert_eq!(it.text(Uuid::from_u128(7)), "Un comentario");
        });
    }

    /// What is written under a comment goes with it, or with its publication,
    /// once either is known to be gone; what may only be further down stays.
    #[test]
    fn a_reply_being_written_goes_only_with_its_comment() {
        let of_comment = |n: u128| Target::Comment {
            comment: comment(n, "Hola"),
            post: Uuid::from_u128(7),
            pinned: false,
        };
        let nothing = |ui: FeedUi| ui.deleting.reload();
        let deleted = |ui: FeedUi| ui.deleting.gone(&of_comment(90), false);
        let another = |ui: FeedUi| ui.deleting.gone(&of_comment(91), false);
        let its_post = |ui: FeedUi| ui.deleting.gone(&post(7).into(), false);
        let not_there = |ui: FeedUi| {
            ui.commenting.begins(under(90));
            let said = Err(ServerFnError::new(COMMENT_NOT_FOUND));
            ui.commenting.answered(under(90), "Muy bi", said);
            ui.deleting.reload();
        };
        let whole = || answered_page(&[7], Some(7), 0);
        let part = || answered_page(&[7], Some(7), 5);
        type Case<'a> = (&'a str, &'a dyn Fn(FeedUi), FeedPage, bool);
        let cases: [Case; 8] = [
            ("not among all of them", &nothing, whole(), false),
            ("maybe further down", &nothing, part(), true),
            ("deleted", &deleted, part(), false),
            ("another one deleted", &another, part(), true),
            ("the server said so", &not_there, part(), false),
            ("below the feed", &nothing, page(&[8], Some(8)), true),
            ("not in the feed", &nothing, page(&[8], None), false),
            ("all deleted", &its_post, page(&[8], Some(8)), false),
        ];
        for (what, happens, feed, stays) in cases {
            commenting(|ui| {
                cards(ui, answered_page(&[8, 7], Some(7), 5));
                ui.commenting.open(under(90));
                ui.commenting.write(under(90), "Muy bi".into());
                happens(ui);
                assert_eq!(ui.commenting.text(under(90)), "Muy bi", "{what}");
                let asked = ui.deleting.refresh.get_untracked();
                ui.pages.answered(asked, Ok(feed));
                let open = ui.commenting.replying(under(90)).get_untracked();
                assert_eq!(open, stays, "{what}");
            });
        }
    }

    /// Deleted, what is beside it takes the focus, not the counter of the
    /// card, which may be far above: the next one that shows of its thread,
    /// or else the one before it. The last reply leaves it to «Responder»,
    /// or to its comment for who does not comment; the last comment, to the
    /// counter, which is then beside it.
    #[test]
    fn what_is_beside_the_one_deleted_takes_the_focus() {
        let of = |n: u128| comment_id(Uuid::from_u128(n));
        let counter = comments_button_id(Uuid::from_u128(7));
        let answer = reply_button_id(under(70));
        let (one, two) = (vec![700], vec![700, 701]);
        for (reacts, replies, deleted, parent, expected) in [
            (true, &one, 70, None, of(71)),
            (true, &one, 71, None, of(70)),
            (true, &two, 700, Some(70), of(701)),
            (true, &two, 701, Some(70), of(700)),
            (true, &one, 700, Some(70), answer),
            (false, &one, 700, Some(70), of(70)),
            (true, &one, 72, None, counter),
        ] {
            commenting(|mut ui| {
                ui.deleting.reacts = reacts;
                let mut feed = answered_page(&[8, 7], Some(7), 0);
                let rows = &mut feed.rows[1].comments.rows;
                rows[0].replies.rows = replies.iter().map(|n| reply(*n, 70, "Sí")).collect();
                if deleted == 72 {
                    *rows = vec![comment(72, "El único")];
                }
                cards(ui, feed);
                let mut gone = comment(deleted, "Hola");
                gone.parent = parent.map(Uuid::from_u128);
                let item = Target::Comment {
                    comment: gone,
                    post: Uuid::from_u128(7),
                    pinned: false,
                };
                ui.deleting.gone(&item, false);
                let focused = ui.deleting.focused(&[8, 7].map(Uuid::from_u128));
                assert_eq!(focused, Some(expected), "{deleted} {replies:?} {reacts}");
            });
        }
    }

    /// Published, its form closes, it is said, its thread opens down to it,
    /// and «Responder» takes the focus once the card is back.
    #[test]
    fn a_published_reply_closes_its_form_and_opens_its_thread() {
        commenting(|ui| {
            cards(ui, answered_page(&[7], None, 0));
            let (it, post) = (ui.commenting, Uuid::from_u128(7));
            it.open(under(70));
            it.write(under(70), "Gracias".into());
            assert_eq!(it.begins(under(70)).as_deref(), Some("Gracias"));
            assert_eq!(it.begins(under(70)), None, "on its way");
            it.answered(under(70), "Gracias", Ok(reply(705, 70, "Gracias")));
            assert!(!it.replying(under(70)).get_untracked());
            assert_eq!(said(ui, "Respuesta publicada."), 1);
            assert_eq!(ui.deleting.refresh.get_untracked(), 1);
            let button = reply_button_id(under(70));
            assert_eq!(ui.deleting.focused(&[post]).as_ref(), Some(&button));
            let html = cards(ui, answered_page(&[7], None, 0));
            assert_eq!(open_tags(&html, &format!(r#"id="{button}""#)).len(), 1);
            let opened = || {
                let all = it.threads.opened().expect("the page is there");
                let mut all: Vec<_> = all.iter().map(|of| (of.thread, of.through)).collect();
                all.sort();
                all
            };
            assert_eq!(opened(), [(Uuid::from_u128(70), 705)]);
            // A comment opens those of its publication.
            it.write(post, "Otro".into());
            it.begins(post);
            it.answered(post, "Otro", Ok(comment(80, "Otro")));
            assert_eq!(opened(), [(post, 80), (Uuid::from_u128(70), 705)]);

            // What was written meanwhile is another reply: its form stays,
            // and its field takes the focus.
            it.open(under(70));
            it.write(under(70), "Otra".into());
            it.begins(under(70));
            it.write(under(70), "Otra cosa".into());
            it.answered(under(70), "Otra", Ok(reply(706, 70, "Otra")));
            assert_eq!(it.text(under(70)), "Otra cosa");
            assert_eq!(ui.deleting.focused(&[post]), Some(field_id(under(70))));
        });
    }

    /// Published, but the feed cannot be read again: it is under its comment,
    /// after the others, with those that were asked for before, and counted.
    #[test]
    fn a_published_reply_is_on_screen_though_the_feed_cannot_be_read_again() {
        commenting(|ui| {
            let mut first = answered_page(&[8, 7], Some(7), 0);
            let replies = &mut first.rows[1].comments.rows[0].replies;
            (replies.more, replies.next) = (2, Some(700));
            first.rows[1].comment_count = 5;
            cards(ui, first);
            // «Mostrar 2 respuestas más», of which one came.
            let more = Thread {
                rows: vec![reply(701, 70, "Tercera")],
                more: 1,
                next: Some(701),
            };
            ui.commenting.threads.arrives(under(70), more);
            ui.commenting.open(under(70));
            ui.commenting.write(under(70), "Gracias".into());
            ui.commenting.begins(under(70));
            let sent = Ok(reply(705, 70, "Gracias"));
            ui.commenting.answered(under(70), "Gracias", sent);
            for _ in 0..2 {
                not_read_again(ui);
                let html = cards(ui, ui.pages.on_screen().expect("with what was published"));
                let at = |text: &str| html.find(text).unwrap_or_else(|| panic!("{text}: {html}"));
                assert!(at(">De nada<") < at(">Tercera<"), "{html}");
                assert!(at(">Tercera<") < at(">Gracias<"), "{html}");
                assert!(at(">Gracias<") < at(">Segundo<"), "{html}");
                assert_eq!(html.matches(">Gracias<").count(), 1, "{html}");
                assert!(html.contains(">6 comentarios<"), "{html}");
                // The one between them is still to come.
                assert!(html.contains(">Mostrar 1 respuesta más<"), "{html}");
                assert_eq!(said(ui, "Comentario publicado."), 0);
                ui.deleting.reload();
            }
        });
    }

    /// The feed brings only so many of a thread: a comment published beyond
    /// them is said, for nobody to publish it twice.
    #[test]
    fn a_comment_published_further_down_than_the_feed_brings_is_said() {
        for (brought, times) in [(false, 1), (true, 0)] {
            commenting(|ui| {
                let it = Uuid::from_u128(7);
                cards(ui, answered_page(&[7], None, 5));
                ui.commenting.write(it, "Otro".into());
                ui.commenting.begins(it);
                ui.commenting.answered(it, "Otro", Ok(comment(80, "Otro")));
                let mut feed = answered_page(&[7], None, 5);
                if brought {
                    feed.rows[0].comments.rows.push(comment(80, "Otro"));
                }
                ui.pages.answered(1, Ok(feed));
                assert_eq!(said(ui, "Comentario publicado."), times);
            });
        }
    }

    /// The feed is read again while a reply is written or published: the
    /// cards of before lose what they own while they are still on the page,
    /// and still read what changes there.
    #[test]
    fn a_card_left_by_a_refresh_still_reads_what_changes() {
        commenting(|ui| {
            let mut comments = answered_page(&[7], None, 5).rows.remove(0).comments;
            comments.rows[0].replies.more = 2;
            comments.rows[0].replies.next = Some(700);
            let post = Uuid::from_u128(7);
            ui.commenting.open(under(70));
            let card = Owner::current().unwrap().child();
            let list = card.with(|| {
                let list = view! { <CommentList comments post pinned=false ui/> };
                list.into_any()
            });
            card.cleanup();
            ui.commenting.write(under(70), "Gracias".into());
            let more = Thread {
                rows: vec![comment(72, "Tercero")],
                more: 4,
                next: Some(72),
            };
            ui.commenting.threads.arrives(Under::from(post), more);
            let html = list.to_html();
            assert_eq!(replying(&html)[0].1, "Gracias", "{html}");
            assert!(html.contains(">Tercero<"), "{html}");
            assert!(html.contains(">Mostrar 4 comentarios más<"), "{html}");
        });
    }

    /// On a phone, everything that is pressed or written in is as big as a
    /// finger; and nothing written without spaces is wider than its card.
    #[test]
    fn on_a_phone_it_is_as_big_as_a_finger_and_nothing_overflows() {
        commenting(|ui| {
            ui.commenting.open(under(70));
            let mut feed = answered_page(&[7], None, 5);
            let post = &mut feed.rows[0];
            post.comments.rows[0].replies.more = 5;
            post.comments.rows[0].replies.next = Some(700);
            let html = cards(ui, feed);
            let at = html.find(">Comentar</button>").expect("the card");
            let comments = &html[html[..at].rfind("<button").unwrap()..];
            let pressed = open_tags(comments, "<button").into_iter();
            let written = open_tags(comments, "<input").into_iter();
            let all: Vec<&str> = pressed
                .chain(written)
                .filter(|tag| attr(tag, "type") != Some("hidden"))
                .collect();
            for tag in &all {
                let big = ["max-sm:h-11", "max-sm:min-h-11", "size-11"];
                assert!(big.iter().any(|class| has_class(tag, class)), "{tag}");
            }
            // «Comentar» and the counter; the menu of each of the three;
            // «Responder» of two; the two «Mostrar»; the form of the reply,
            // of three, and that of the comment, of two.
            assert_eq!(all.len(), 14, "{comments}");
            let bubbles = open_tags(comments, "bg-surface-muted px-3 py-2");
            assert_eq!(bubbles.len(), 3, "{comments}");
            for bubble in bubbles {
                assert!(has_class(bubble, "min-w-0"), "{bubble}");
                assert!(has_class(bubble, "[overflow-wrap:anywhere]"), "{bubble}");
            }
        });
    }

    /// Before the page is awake the browser sends the form itself: to the
    /// server function, never in the address.
    #[test]
    fn before_the_page_is_awake_the_form_posts_by_itself() {
        commenting(|ui| {
            let html = cards(ui, page(&[7], None));
            let form = open_tags(&html, "<form")[0];
            assert_eq!(attr(form, "method"), Some("post"), "{form}");
            assert_eq!(attr(form, "action"), Some(AddComment::url()), "{form}");
            let post = open_tags(&html, r#"name="post_id""#)[0];
            assert_eq!(attr(post, "type"), Some("hidden"), "{post}");
            let id = Uuid::from_u128(7).to_string();
            assert_eq!(attr(post, "value"), Some(id.as_str()), "{post}");
            assert_eq!(open_tags(&html, r#"name="body""#).len(), 1, "{html}");
        });
    }

    /// Not published, its card says why in Spanish, the text stays and it can
    /// be sent again.
    #[test]
    fn one_not_published_says_why_and_stays() {
        for (err, said) in [
            (
                ServerFnError::Request("TypeError: Failed to fetch".into()),
                ">No pudimos conectarnos. Revisá tu conexión y volvé a intentar.</p>",
            ),
            (
                ServerFnError::new("No tenés permisos para esta acción."),
                ">No tenés permisos para esta acción.</p>",
            ),
        ] {
            commenting(|ui| {
                let it = Uuid::from_u128(7);
                ui.commenting.write(it, "Muy bien".into());
                ui.commenting.begins(it);
                ui.commenting.answered(it, "Muy bien", Err(err));
                assert_eq!(ui.deleting.refresh.get_untracked(), 0);
                let html = cards(ui, page(&[8, 7], None));
                assert_eq!(html.matches(said).count(), 1, "{said}: {html}");
                assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
                assert_eq!(written(&html, 7), "Muy bien");
                assert!(ui.commenting.begins(it).is_some());
                let html = cards(ui, page(&[8, 7], None));
                assert!(!html.contains(said), "asked again: {html}");
            });
        }
    }
}

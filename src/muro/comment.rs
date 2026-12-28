//! The comments of a publication, in the Muro and in Noticias (T4 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/01-tarjeta-y-menu.html`): each with its menu
//! ([`super::delete`]) and, while its author edits it, its editor
//! ([`super::edit`]); and the form that writes another one
//! ([`CommentForm`]).
//!
//! The page holds [`CommentUi`], what is written and not sent, outside the
//! feed: a re-fetch rebuilds the cards and loses none of it. When the feed
//! cannot be read again after publishing one, it goes on screen all the same
//! ([`CommentUi::take_unread`]).

use std::collections::HashMap;

use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::delete::{actions_menu, DeleteUi};
use super::edit::{CommentEditor, EditUi};
use super::refusal::{refused, why};
use super::target::Target;
use crate::comms::{add_comment, AddComment, CommentView, FeedPage, PostView, NOT_FOUND};
use crate::ui::{Avatar, AvatarSize, Button, ButtonSize, ButtonType, ButtonVariant};

/// The comments being written, by the publication they are for: at most one
/// for each that somebody wrote under since the page was opened, so nothing
/// bounds them but that.
#[derive(Clone, Copy)]
pub(crate) struct CommentUi {
    drafts: RwSignal<HashMap<Uuid, Draft>>,
    /// Those published since the feed was last read.
    unread: RwSignal<Vec<Published>>,
    /// Re-reads the feed and says what happened.
    page: DeleteUi,
}

/// A comment just published, as the server says it.
#[derive(Clone)]
pub(super) struct Published {
    /// The publication it is for.
    post: Uuid,
    comment: CommentView,
}

impl Published {
    /// Puts it after the others of its publication, among `posts`; nothing
    /// when that one is not there, or has it already.
    pub fn write_in(self, posts: &mut [PostView]) {
        if let Some(post) = posts.iter_mut().find(|post| post.id == self.post) {
            if post.comments.iter().all(|of| of.id != self.comment.id) {
                post.comments.push(self.comment);
            }
        }
    }
}

/// A comment that is not published yet.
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
            page,
        }
    }

    /// What is written for `post`.
    fn text(self, post: Uuid) -> String {
        let text = |all: &HashMap<Uuid, Draft>| Some(all.get(&post)?.text.clone());
        self.drafts.with(text).unwrap_or_default()
    }

    fn failed(self, post: Uuid) -> Option<String> {
        self.drafts.with(|all| all.get(&post)?.failed.clone())
    }

    fn write(self, post: Uuid, text: String) {
        self.drafts
            .update(|all| all.entry(post).or_default().text = text);
    }

    /// The feed was read again: it has every one published. Forgets what is written for a publication that
    /// it does not have and that is not below it either: it was read to its
    /// end, or the publication is one of `gone`. For any other it stays, until
    /// «Cargar más» brings its card back.
    pub(super) fn read(self, feed: &FeedPage, gone: &[Uuid]) {
        self.unread.set(Vec::new());
        let whole = feed.next.is_none();
        self.drafts.update(|all| {
            all.retain(|post, _| {
                feed.rows.iter().any(|row| row.id == *post) || !(whole || gone.contains(post))
            });
        });
    }

    /// The feed could not be read again: takes those published since it was,
    /// once, for its cards to be built with them, and says that they were:
    /// the page also says that it is not up to date.
    pub(super) fn take_unread(self) -> Vec<Published> {
        let published = self.unread.get_untracked();
        self.unread.set(Vec::new());
        if !published.is_empty() {
            self.page.say("Comentario publicado.");
        }
        published
    }

    /// Publishes what is written for `post`.
    fn send(self, post: Uuid) {
        let Some(text) = self.begins(post) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let result = add_comment(post.to_string(), text.clone()).await;
            // The page may be gone when the answer arrives.
            if self.drafts.try_with_untracked(|_| ()).is_some() {
                self.answered(post, &text, result);
            }
        });
    }

    /// What to publish for `post`, now on its way; nothing while one is.
    fn begins(self, post: Uuid) -> Option<String> {
        let mut text = None;
        self.drafts.update(|all| {
            let draft = all.entry(post).or_default();
            if !draft.sending {
                draft.sending = true;
                draft.failed = None;
                text = Some(draft.text.clone());
            }
        });
        text
    }

    /// Takes the answer to publishing `sent` for `post`: published, it is
    /// not a draft any more, unless something else was written meanwhile,
    /// and the field takes the focus once the card is back.
    fn answered(self, post: Uuid, sent: &str, result: Result<CommentView, ServerFnError>) {
        self.drafts.update(|all| {
            let Some(draft) = all.get_mut(&post) else {
                return;
            };
            draft.sending = false;
            match &result {
                Ok(_) if draft.text == sent => {
                    all.remove(&post);
                }
                Ok(_) => {}
                Err(err) => draft.failed = Some(why(err)),
            }
        });
        match result {
            Ok(comment) => {
                self.unread
                    .update(|all| all.push(Published { post, comment }));
                self.page.awaits_in(post, field_id(post));
                self.page.reload();
            }
            // Its text stays on its card, while that one does.
            Err(err) if refused(&err).as_deref() == Some(NOT_FOUND) => self.page.is_gone(post),
            Err(_) => {}
        }
    }
}

/// Id of the field that writes a comment for `post`.
fn field_id(post: Uuid) -> String {
    format!("post-{post}-comentario")
}

/// The form that writes a comment for `post`, of `author`, and why the last
/// one could not be published.
#[component]
pub(crate) fn CommentForm(post: Uuid, author: String, ui: CommentUi) -> impl IntoView {
    view! {
        // Before the page is awake, the browser sends it by itself.
        <form
            action=AddComment::url()
            method="post"
            on:submit=move |ev| {
                ev.prevent_default();
                ui.send(post);
            }
        >
            <input type="hidden" name="post_id" value=post.to_string()/>
            <div class="flex items-center gap-2">
                <label for=field_id(post) class="sr-only">
                    {format!("Escribí un comentario para {author}")}
                </label>
                <input
                    id=field_id(post)
                    name="body"
                    required=true
                    maxlength="2000"
                    autocomplete="off"
                    placeholder="Escribí un comentario…"
                    value=untrack(move || ui.text(post))
                    prop:value=move || ui.text(post)
                    on:input=move |ev| ui.write(post, event_target_value(&ev))
                    class="h-10 min-w-0 flex-1 rounded-pill border border-line-strong bg-surface px-4 text-sm text-ink placeholder:text-ink-subtle focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
                />
                <Button kind=ButtonType::Submit variant=ButtonVariant::Outline size=ButtonSize::Sm>
                    "Enviar"
                </Button>
            </div>
        </form>
        {move || ui.failed(post).map(|why| view! {
            <p role="alert" class="text-sm text-danger-fg">{why}</p>
        })}
    }
}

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
                {actions_menu(&item, deleting, editing)}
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

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::muro::delete::DeleteDialog;
    use crate::muro::feed::{Feed, FeedUi};
    use crate::muro::pages::FeedStale;
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{attr, nesting_violations, open_tags};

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
            comments: Vec::new(),
        }
    }

    /// The comment `n`, of the viewer.
    fn comment(n: u128, body: &str) -> CommentView {
        CommentView {
            id: Uuid::from_u128(n),
            author_name: "Ana Prueba".into(),
            body: body.into(),
            created_label: "hoy".into(),
            own: true,
            editable: true,
            edited: false,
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
            let html = cards(ui, ui.pages.latest().unwrap());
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
            let said = Err(ServerFnError::new(crate::comms::NOT_FOUND));
            ui.commenting.answered(it, "Muy bi", said);
            ui.deleting.reload();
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
            assert_eq!(ui.deleting.back(it), Some(field_id(it)));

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
                let of = |row: &PostView| row.comments.iter().map(|c| c.body.clone()).collect();
                feed.rows.iter().map(of).collect()
            };
            let none = Vec::<String>::new();

            let mut first = page(&[8, 7], Some(7));
            first.rows[1].comments = vec![comment(70, "Primero")];
            cards(ui, first);
            publish(71, "Muy bien");
            // Until then, the card says it.
            assert_eq!(said(), 0);
            not_read_again();
            let shown = ui.pages.latest().expect("with what was published");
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
            let mut brought = ui.pages.latest().unwrap();
            brought.rows[1].comments.push(comment(72, "Gracias"));
            cards(ui, brought);
            not_read_again();
            let all = ["Primero", "Muy bien", "Gracias"]
                .map(String::from)
                .to_vec();
            assert_eq!(bodies(&ui.pages.latest().unwrap()), [none.clone(), all]);
            assert_eq!(said(), 1);

            // Read again, nothing is put back over what the server says.
            publish(73, "Otra");
            let asked = ui.deleting.refresh.get_untracked();
            ui.pages.answered(asked, Ok(page(&[8, 7], Some(7))));
            assert!(!stale().contains("alert"), "{}", stale());
            cards(ui, ui.pages.latest().unwrap());
            ui.deleting.reload();
            not_read_again();
            assert_eq!(bodies(&ui.pages.latest().unwrap()), [none.clone(), none]);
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

//! Editing a publication or a comment, in the Muro and in Noticias (T3 and
//! T4 of `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/01-tarjeta-y-menu.html`): «Editar», in the menu
//! of either ([`super::delete::actions_menu`]), puts the editor
//! ([`PostEditor`], [`CommentEditor`]) in the place of its text.
//!
//! The page holds [`EditUi`], what is being written, outside the feed: a
//! re-fetch rebuilds the cards that changed and loses none of it. There is one
//! editor at a time, and one with something not saved stays until it is saved
//! or cancelled. When the feed cannot be read again after saving, what was saved
//! goes on screen all the same ([`EditUi::take_unread`]). Who may edit what is
//! the server's answer ([`crate::comms::edit_post`] and
//! [`crate::comms::edit_comment`]).

use std::collections::HashSet;

use leptos::prelude::*;
use leptos::web_sys;
use uuid::Uuid;

use super::delete::DeleteUi;
use super::focus::focus;
use super::poll::votes_label;
use super::refusal::why;
use super::target::Target;
use crate::comms::{edit_comment, edit_post, same_text, PollView};
use crate::ui::{Button, ButtonSize, ButtonType, ButtonVariant, TextField};

/// Id of the text of the editor (there is one at a time).
const TEXT_ID: &str = "publicacion-editar-texto";
/// Those of its answers.
const SAVE_ID: &str = "publicacion-editar-guardar";
const CANCEL_ID: &str = "publicacion-editar-cancelar";

/// The longest text of a publication or a comment, as the composers have it.
const MAX_BODY: usize = 2000;

/// What is said once saved.
const SAVED: &str = "Cambios guardados.";

/// The publication or the comment being edited and how it goes.
#[derive(Clone, Copy)]
pub(crate) struct EditUi {
    /// As it was when its editor opened.
    editing: RwSignal<Option<Target>>,
    title: RwSignal<String>,
    body: RwSignal<String>,
    busy: RwSignal<bool>,
    /// Saved: the editor stays until the feed is on screen with the new text
    /// ([`Self::settled`]), so the old one is not seen again.
    saved: RwSignal<bool>,
    /// What was saved since the feed was last read, as it says now.
    unread: RwSignal<Vec<Target>>,
    /// Why the last attempt did not go through.
    failed: RwSignal<Option<String>>,
    /// Whether what is written is being saved, or already is; and whether it
    /// cannot be saved now. Of the page, not of the editor: closing it is
    /// told to the one of before too, which the re-fetch left without what it
    /// owned.
    waiting: Signal<bool>,
    blocked: Signal<bool>,
    /// The publications whose comments are open, and whether every pinned
    /// one is shown: what may hide the editor ([`Self::reveal`]).
    pub open_comments: RwSignal<HashSet<Uuid>>,
    pub show_all_pinned: RwSignal<bool>,
    /// Re-reads the feed and says what happened.
    page: DeleteUi,
}

impl EditUi {
    /// Nothing being edited, on the page of `page`.
    pub fn new(page: DeleteUi) -> Self {
        let (busy, saved) = (RwSignal::new(false), RwSignal::new(false));
        let waiting = Signal::derive(move || busy.get() || saved.get());
        let ui = Self {
            editing: RwSignal::new(None),
            title: RwSignal::new(String::new()),
            body: RwSignal::new(String::new()),
            busy,
            saved,
            unread: RwSignal::new(Vec::new()),
            failed: RwSignal::new(None),
            waiting,
            blocked: waiting,
            open_comments: RwSignal::new(HashSet::new()),
            show_all_pinned: RwSignal::new(false),
            page,
        };
        Self {
            blocked: Signal::derive(move || waiting.get() || !ui.ready()),
            ..ui
        }
    }

    /// For the card of the publication or the comment `id`: whether it shows
    /// the editor. Not in the arena of the card, which a re-fetch clears
    /// while the card is still on the page and reads it.
    pub fn card(self, id: Uuid) -> ArcMemo<bool> {
        ArcMemo::new(move |_| self.is(id))
    }

    fn is(self, id: Uuid) -> bool {
        self.editing
            .with(|item| item.as_ref().is_some_and(|item| item.id() == id))
    }

    /// Opens the editor of `item` with the focus in its text; that of the
    /// open one, if it stays ([`Self::open`]).
    pub fn start(self, item: Target) {
        // One whose card left the page, deleted meanwhile, holds nothing.
        let on_page = document().get_element_by_id(TEXT_ID).is_some();
        if !on_page && !self.busy.get_untracked() {
            self.close();
        }
        let id = item.id();
        self.open(item);
        if !untrack(move || self.is(id)) {
            self.reveal();
        }
        // Once it is in the card.
        request_animation_frame(|| focus(TEXT_ID));
    }

    /// Opens the editor of `item`, unless the open one is being saved or has
    /// something not saved: nothing written is discarded without «Cancelar».
    pub(crate) fn open(self, item: impl Into<Target>) {
        let unsaved = untrack(move || !self.saved.get() && self.changed());
        if self.busy.get_untracked() || unsaved {
            return;
        }
        let item = item.into();
        self.title.set(item.title().unwrap_or_default().to_owned());
        self.body.set(item.body().to_owned());
        self.saved.set(false);
        self.failed.set(None);
        self.editing.set(Some(item));
    }

    /// Opens whatever hides the editor that stays.
    fn reveal(self) {
        let Some(item) = self.editing.get_untracked() else {
            return;
        };
        if let Target::Comment { post, .. } = item {
            self.open_comments.update(|open| {
                open.insert(post);
            });
        }
        if item.pinned() {
            self.show_all_pinned.set(true);
        }
    }

    fn close(self) {
        self.saved.set(false);
        self.editing.set(None);
    }

    /// Closes the editor as if nothing had been written, and gives the focus
    /// back to the menu of the card.
    fn cancel(self) {
        if self.waiting.get_untracked() {
            return;
        }
        let Some(item) = self.editing.get_untracked() else {
            return;
        };
        self.close();
        request_animation_frame(move || focus(&item.menu_button_id()));
    }

    /// Whether what is written is not what it said.
    fn changed(self) -> bool {
        let (title, body) = (self.title.read(), self.body.read());
        self.editing.with(|item| {
            item.as_ref().is_some_and(|item| {
                !same_text(&body, item.body())
                    || !same_text(&title, item.title().unwrap_or_default())
            })
        })
    }

    /// Whether there is something to save: a change, and nothing required
    /// left blank.
    fn ready(self) -> bool {
        let titled = self
            .editing
            .with(|item| item.as_ref().is_some_and(|item| item.title().is_some()));
        let asks = |item: &Option<Target>| item.as_ref().is_some_and(|item| item.poll().is_some());
        let blank = (self.body.read().trim().is_empty() && !self.editing.with(asks))
            || (titled && self.title.read().trim().is_empty());
        !blank && self.changed()
    }

    fn save(self) {
        if self.blocked.get_untracked() {
            return;
        }
        let Some(item) = self.editing.get_untracked() else {
            return;
        };
        let title = item.title().map(|_| self.title.get_untracked());
        let body = self.body.get_untracked();
        self.busy.set(true);
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            let id = item.id().to_string();
            let result = match item {
                Target::Post(_) => edit_post(id, body, title).await,
                Target::Comment { .. } => edit_comment(id, body).await,
            };
            // The page may be gone when the answer arrives.
            if self.busy.try_set(false).is_some() {
                return;
            }
            if let Some(id) = self.answered(result) {
                request_animation_frame(move || focus(id));
            }
        });
    }

    /// Takes the answer to the edit; the id of what gets the focus, unless
    /// the card itself does when it is back.
    fn answered(self, result: Result<(), ServerFnError>) -> Option<&'static str> {
        let item = self.editing.get_untracked()?;
        match result {
            Ok(()) => {
                self.saved.set(true);
                let (title, body) = (self.title.get_untracked(), self.body.get_untracked());
                let now = item.clone().saying(&title, &body);
                self.unread.update(|unread| unread.push(now));
                self.page.awaits(&item);
                self.page.reload();
                // A comment says so by itself, where it is («editado»).
                if let Target::Post(_) = item {
                    self.page.say(SAVED);
                }
                None
            }
            Err(err) if item.is_gone(&err) => {
                self.close();
                self.page.gone(&item, true);
                None
            }
            Err(err) => {
                self.failed.set(Some(why(&err)));
                Some(TEXT_ID)
            }
        }
    }

    /// The feed was read again: it has everything saved.
    pub(super) fn read(self) {
        self.unread.set(Vec::new());
    }

    /// The feed could not be read again: takes what was saved since it was,
    /// once, for its cards to be built with it, which closes the editor
    /// ([`Self::settled`]). A comment is said to be saved here too: the page
    /// also says that it is not up to date.
    pub(super) fn take_unread(self) -> Vec<Target> {
        let saved = self.unread.get_untracked();
        self.unread.set(Vec::new());
        if saved
            .iter()
            .any(|item| matches!(item, Target::Comment { .. }))
        {
            self.page.say(SAVED);
        }
        saved
    }

    /// The feed is on screen as it was read, or as it was saved, since the
    /// last change: closes the editor of one that was saved.
    pub(super) fn settled(self) {
        if self.saved.get_untracked() {
            self.close();
        }
    }
}

/// The form of an editor: sending it saves, and Escape cancels.
#[component]
fn EditorForm(ui: EditUi, children: Children) -> impl IntoView {
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            ev.stop_propagation();
            ui.cancel();
        }
    };
    view! {
        <form
            data-publicacion="editor"
            class="flex flex-col gap-3"
            on:submit=move |ev| {
                ev.prevent_default();
                ui.save();
            }
            on:keydown=on_keydown
        >
            {children()}
        </form>
    }
}

/// The text of an editor, which grows with what is written.
#[component]
fn EditorText(
    ui: EditUi,
    rows: &'static str,
    /// Id of what says how long it is.
    #[prop(optional, into)]
    describedby: Option<String>,
) -> impl IntoView {
    view! {
        <textarea
            id=TEXT_ID
            rows=rows
            maxlength=MAX_BODY
            bind:value=ui.body
            disabled=ui.waiting
            aria-describedby=describedby
            class="block min-h-11.5 w-full resize-none rounded-control border border-line-strong bg-surface px-3 py-2.5 text-base leading-6 text-ink field-sizing-content focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
        >
            {ui.body.get_untracked()}
        </textarea>
    }
}

/// Why the last attempt did not go through.
#[component]
fn EditorFailure(ui: EditUi) -> impl IntoView {
    move || {
        ui.failed.get().map(|message| {
            view! { <p role="alert" class="text-sm text-danger-fg">{message}</p> }
        })
    }
}

/// The poll of the publication being edited, which stays as it is, and why.
#[component]
fn EditorPoll(poll: PollView) -> impl IntoView {
    let why = if poll.total > 0 {
        let votes = votes_label(poll.total);
        format!("Ya hay {votes}: las opciones no se pueden cambiar.")
    } else {
        "La pregunta y las opciones no se pueden cambiar.".to_owned()
    };
    view! {
        <div class="flex flex-col gap-3 rounded-card bg-surface-muted p-4 [overflow-wrap:anywhere]">
            <p class="text-sm font-medium text-ink">{poll.question}</p>
            <ul class="text-sm text-ink-muted">
                {poll
                    .options
                    .into_iter()
                    .map(|option| view! { <li>{option.text}</li> })
                    .collect_view()}
            </ul>
            <p class="text-sm text-ink-muted">{why}</p>
        </div>
    }
}

/// The text of the publication being edited, in the place it has in its
/// card, the title of a news item that has one and the poll of a wall post
/// that has one. Escape cancels.
#[component]
pub(crate) fn PostEditor(ui: EditUi) -> impl IntoView {
    let poll = ui
        .editing
        .with_untracked(|item| item.as_ref().and_then(Target::poll).cloned());
    let titled = ui
        .editing
        .with_untracked(|item| item.as_ref().is_some_and(|item| item.title().is_some()));
    let count_id = format!("{TEXT_ID}-cuenta");
    view! {
        <EditorForm ui>
            {titled.then(|| view! {
                <TextField
                    label="Título"
                    value=ui.title
                    id="publicacion-editar-titulo"
                    disabled=ui.waiting
                />
            })}
            <div class="flex flex-col gap-1.5">
                <label for=TEXT_ID class="text-sm font-medium text-ink">
                    "Texto de la publicación"
                </label>
                <EditorText ui rows="2" describedby=count_id.clone()/>
                // As the browser counts for `maxlength`.
                <p id=count_id class="self-end text-xs tabular-nums text-ink-muted">
                    {move || {
                        let count = ui.body.with(|body| body.encode_utf16().count());
                        format!("{count} / {MAX_BODY}")
                    }}
                </p>
            </div>
            {poll.map(|poll| view! { <EditorPoll poll/> })}
            <EditorFailure ui/>
            // The answers, as big as a finger on a phone.
            <div class="flex flex-wrap items-center gap-2">
                <p class="flex-1 basis-full text-sm text-ink-muted sm:basis-48">
                    "La audiencia no se puede cambiar después de publicar."
                </p>
                <Button
                    variant=ButtonVariant::Text
                    disabled=ui.waiting
                    class="flex-1 max-sm:h-11 sm:flex-none"
                    attr:id=CANCEL_ID
                    on:click=move |_| ui.cancel()
                >
                    "Cancelar"
                </Button>
                <Button
                    kind=ButtonType::Submit
                    disabled=ui.blocked
                    class="flex-1 max-sm:h-11 sm:flex-none"
                    attr:id=SAVE_ID
                >
                    "Guardar cambios"
                </Button>
            </div>
        </EditorForm>
    }
}

/// The text of the comment being edited, in the place it has in its card.
/// Escape cancels.
#[component]
pub(crate) fn CommentEditor(ui: EditUi) -> impl IntoView {
    view! {
        <EditorForm ui>
            <label for=TEXT_ID class="sr-only">"Editar tu comentario"</label>
            <EditorText ui rows="1"/>
            <EditorFailure ui/>
            // As big as a finger on a phone.
            <div class="flex flex-wrap items-center gap-2">
                <Button
                    kind=ButtonType::Submit
                    size=ButtonSize::Sm
                    disabled=ui.blocked
                    class="flex-1 max-sm:h-11 sm:flex-none"
                    attr:id=SAVE_ID
                >
                    "Guardar"
                </Button>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    disabled=ui.waiting
                    class="flex-1 max-sm:h-11 sm:flex-none"
                    attr:id=CANCEL_ID
                    on:click=move |_| ui.cancel()
                >
                    "Cancelar"
                </Button>
            </div>
        </EditorForm>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{
        CommentView, FeedPage, PollOption, PostView, Reaction, ReactionCount, Thread,
    };
    use crate::muro::delete::{DeleteDialog, TITLE_ID};
    use crate::muro::feed::{Feed, FeedUi};
    use crate::muro::pages::FeedStale;
    use crate::muro::target::comments_button_id;
    use crate::test_support::{has_class, nesting_violations, open_tags};

    fn post(kind: &str, title: Option<&str>) -> PostView {
        PostView {
            id: Uuid::from_u128(7),
            kind: kind.into(),
            title: title.map(str::to_owned),
            body: "Son 412\ncasos".into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: crate::segments::audience::AudienceLabel::Everyone,
            own: true,
            editable: true,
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

    /// Runs `test` with the page's state, whose feed was read `refresh`
    /// times more.
    fn page(test: impl FnOnce(EditUi, RwSignal<i64>)) {
        Owner::new().with(|| {
            let refresh = RwSignal::new(0);
            test(EditUi::new(DeleteUi::new(refresh)), refresh);
        });
    }

    fn editor(ui: EditUi) -> String {
        let html = view! { <PostEditor ui/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// Whether the button that says `label` is disabled.
    fn disabled(html: &str, label: &str) -> bool {
        let at = html
            .find(&format!("{label}</button>"))
            .unwrap_or_else(|| panic!("no {label}: {html}"));
        let start = html[..at].rfind("<button").unwrap();
        open_tags(&html[start..], "<button")[0].contains(" disabled")
    }

    #[test]
    fn it_opens_with_the_text_and_saves_only_a_change() {
        page(|ui, _| {
            assert!(!ui.is(Uuid::from_u128(7)));
            ui.open(post("post", None));
            assert!(ui.is(Uuid::from_u128(7)) && !ui.is(Uuid::from_u128(8)));
            let html = editor(ui);
            assert!(html.contains("Texto de la publicación"), "{html}");
            assert!(html.contains("Son 412\ncasos</textarea>"), "{html}");
            assert!(html.contains(">13 / 2000<"), "{html}");
            assert!(
                html.contains("La audiencia no se puede cambiar después de publicar."),
                "{html}"
            );
            let text = open_tags(&html, "<textarea")[0];
            assert!(text.contains(r#"maxlength="2000""#), "{text}");
            assert!(!html.contains("Título"), "{html}");
            assert!(!html.contains(r#"role="alert""#), "{html}");
            assert!(!disabled(&html, "Cancelar"), "{html}");
            for (draft, blocked) in [
                ("Son 412\ncasos", true),
                (" Son 412\r\ncasos\n", true),
                ("", true),
                (" \n ", true),
                ("Son 418\ncasos", false),
            ] {
                ui.body.set(draft.into());
                assert_eq!(
                    disabled(&editor(ui), "Guardar cambios"),
                    blocked,
                    "{draft:?}"
                );
            }
        });
    }

    /// With a poll the text may be left blank, and the question and the
    /// options are there to read, with why they stay; without one, nothing of
    /// that.
    #[test]
    fn of_a_publication_with_a_poll_only_the_text_is_edited() {
        let option = |n: u128, text: &str| PollOption {
            id: Uuid::from_u128(n),
            text: text.into(),
            votes: None,
        };
        for (total, why) in [
            (0, "La pregunta y las opciones no se pueden cambiar."),
            (1, "Ya hay 1 voto: las opciones no se pueden cambiar."),
            (24, "Ya hay 24 votos: las opciones no se pueden cambiar."),
        ] {
            page(|ui, _| {
                let mut item = post("post", None);
                item.poll = Some(PollView {
                    question: "¿Dónde?".into(),
                    options: vec![option(1, "Terraza"), option(2, "Bar")],
                    closes: None,
                    closed: false,
                    mine: None,
                    total,
                });
                ui.open(item);
                ui.body.set(String::new());
                let html = editor(ui);
                assert!(!disabled(&html, "Guardar cambios"), "{html}");
                for said in [">¿Dónde?</p>", "<li>Terraza</li>", "<li>Bar</li>", why] {
                    assert!(html.contains(said), "{said}: {html}");
                }
                assert_eq!(open_tags(&html, "<input"), Vec::<&str>::new());
            });
        }
        page(|ui, _| {
            ui.open(post("post", None));
            assert!(!editor(ui).contains("no se pueden cambiar"));
        });
    }

    #[test]
    fn a_news_item_with_a_title_edits_it_too() {
        page(|ui, _| {
            ui.open(post("news", Some("Horarios")));
            let html = editor(ui);
            assert!(html.contains("Título"), "{html}");
            assert!(html.contains(r#"value="Horarios""#), "{html}");
            for (title, blocked) in [("Horarios ", true), (" ", true), ("Turnos", false)] {
                ui.title.set(title.into());
                assert_eq!(
                    disabled(&editor(ui), "Guardar cambios"),
                    blocked,
                    "{title:?}"
                );
            }
            ui.close();
            ui.open(post("news", None));
            assert!(!editor(ui).contains("Título"));
        });
    }

    #[test]
    fn a_failure_is_said_in_the_card_and_keeps_what_was_written() {
        page(|ui, refresh| {
            ui.open(post("post", None));
            ui.body.set("Son 418 casos".into());
            ui.busy.set(true);
            let html = editor(ui);
            assert!(disabled(&html, "Guardar cambios"), "{html}");
            assert!(disabled(&html, "Cancelar"), "{html}");
            // It neither closes nor opens another one meanwhile.
            ui.cancel();
            ui.open(post("news", Some("Otra")));
            assert_eq!(ui.body.get_untracked(), "Son 418 casos");
            assert!(ui.is(Uuid::from_u128(7)));

            ui.busy.set(false);
            let answer = Err(ServerFnError::new("Probá de nuevo."));
            assert_eq!(ui.answered(answer), Some(TEXT_ID));
            let html = editor(ui);
            let alert = html.find(r#"role="alert""#).expect("the failure");
            assert!(html[alert..].contains("Probá de nuevo."), "{html}");
            assert!(html.contains("Son 418 casos</textarea>"), "{html}");
            assert!(!disabled(&html, "Guardar cambios"), "{html}");
            assert_eq!(refresh.get_untracked(), 0);
        });
    }

    /// «Editar» of another card leaves what is written and not saved where it
    /// is; with nothing to lose, its editor takes the place of the open one.
    #[test]
    fn another_card_does_not_discard_what_is_not_saved() {
        page(|ui, _| {
            let (first, second) = (Uuid::from_u128(7), Uuid::from_u128(8));
            let mut other = post("news", Some("Otra"));
            other.id = second;
            for draft in ["Son 418 casos", ""] {
                ui.open(post("post", None));
                ui.body.set(draft.into());
                ui.failed.set(Some("Probá de nuevo.".into()));
                ui.open(other.clone());
                assert!(ui.is(first) && !ui.is(second), "{draft:?}");
                assert_eq!(ui.body.get_untracked(), draft);
                assert!(editor(ui).contains("Probá de nuevo."), "{draft:?}");
                ui.close();
            }
            // As it was, or already saved: nothing is lost.
            for draft in ["Son 412\ncasos", " Son 412\r\ncasos "] {
                ui.open(post("post", None));
                ui.body.set(draft.into());
                ui.open(other.clone());
                assert!(ui.is(second), "{draft:?}");
                ui.close();
            }
            ui.open(post("post", None));
            ui.body.set("Son 418 casos".into());
            ui.answered(Ok(()));
            ui.open(other.clone());
            assert!(ui.is(second) && ui.body.get_untracked() == "Son 412\ncasos");
            // The title is a draft too.
            ui.title.set("Otra más".into());
            ui.open(post("post", None));
            assert!(ui.is(second));
        });
    }

    #[test]
    fn once_saved_it_waits_for_the_feed_with_the_new_text() {
        page(|ui, refresh| {
            let id = Uuid::from_u128(7);
            ui.open(post("post", None));
            ui.body.set("Son 418 casos".into());
            ui.settled();
            assert!(ui.is(id), "not saved yet");
            assert_eq!(ui.answered(Ok(())), None);
            assert_eq!(refresh.get_untracked(), 1);
            let html = editor(ui);
            assert!(disabled(&html, "Guardar cambios"), "{html}");
            assert!(ui.is(id), "the text of before is not shown again");
            ui.settled();
            assert!(!ui.is(id));
            let button = Target::from(post("post", None)).menu_button_id();
            assert_eq!(ui.page.focused(&[id]), Some(button));
            assert_eq!(ui.page.focused(&[id]), None, "only once");
            let said = view! { <DeleteDialog ui=ui.page/> }.to_html();
            assert!(said.contains("Cambios guardados."), "{said}");
        });
    }

    #[test]
    fn one_already_deleted_closes_reads_the_feed_again_and_says_so() {
        page(|ui, refresh| {
            ui.open(post("post", None));
            ui.body.set("Son 418 casos".into());
            let gone = Err(ServerFnError::new("La publicación no existe."));
            assert_eq!(ui.answered(gone), None);
            assert!(!ui.is(Uuid::from_u128(7)));
            assert_eq!(refresh.get_untracked(), 1);
            // Its card does not come back.
            assert_eq!(ui.page.focused(&[]).as_deref(), Some(TITLE_ID));
            let said = view! { <DeleteDialog ui=ui.page/> }.to_html();
            assert!(
                said.contains("La publicación ya había sido eliminada."),
                "{said}"
            );
        });
    }

    /// The feed is read again after saving: the cards of before lose what
    /// they own while they are still on the page, and the editor closes. What
    /// the old ones react to must still be there.
    #[test]
    fn a_card_left_by_a_refresh_still_reads_what_closes_its_editor() {
        let texts = [
            Target::from(post("post", None)),
            post("news", Some("Horarios")).into(),
            comment(70, true),
        ];
        for item in texts {
            page(|ui, _| {
                let id = item.id();
                ui.open(item.clone());
                ui.body.set("Son 418 casos".into());
                let card = Owner::current().unwrap().child();
                let (open, editor) = card.with(|| {
                    let editor = match &item {
                        Target::Post(_) => view! { <PostEditor ui/> }.into_any(),
                        Target::Comment { .. } => view! { <CommentEditor ui/> }.into_any(),
                    };
                    (ui.card(id), editor)
                });
                assert!(open.get());
                assert_eq!(ui.answered(Ok(())), None);
                card.cleanup();
                ui.settled();
                assert!(!open.get(), "it is closed there too");
                let html = editor.to_html();
                assert!(html.contains("Son 418 casos</textarea>"), "{html}");
            });
        }
    }

    /// On a phone, as big as a finger; on a desktop, as the kit has them.
    #[test]
    fn the_answers_of_an_editor_are_as_big_as_a_finger_on_a_phone() {
        page(|ui, _| {
            ui.open(post("post", None));
            let html = editor(ui);
            let buttons = open_tags(&html, "<button");
            assert_eq!(buttons.len(), 2, "{html}");
            for button in buttons {
                for class in ["h-10", "max-sm:h-11", "flex-1", "sm:flex-none"] {
                    assert!(has_class(button, class), "{class}: {button}");
                }
            }
        });
    }

    /// A comment of the publication 7, pinned or not.
    fn comment(id: u128, pinned: bool) -> Target {
        Target::Comment {
            comment: CommentView {
                id: Uuid::from_u128(id),
                seq: id as i64,
                parent: None,
                author_name: "Ana Ríos".into(),
                body: "Muy\nbien".into(),
                created_label: "hoy".into(),
                own: true,
                editable: true,
                edited: false,
                replies: Thread::default(),
            },
            post: Uuid::from_u128(7),
            pinned,
        }
    }

    /// Between comments, and between one and a publication, as between
    /// publications: what is not saved stays, and it is brought into view.
    #[test]
    fn what_is_not_saved_stays_whatever_is_chosen() {
        for (open, chosen) in [
            (comment(70, true), comment(71, false)),
            (comment(70, true), post("post", None).into()),
            (post("post", None).into(), comment(70, true)),
        ] {
            page(|ui, _| {
                ui.open(open.clone());
                ui.open(chosen.clone());
                assert!(ui.is(chosen.id()), "nothing to lose");
                ui.close();

                ui.open(open.clone());
                ui.body.set("Otra cosa".into());
                ui.open(chosen.clone());
                assert!(ui.is(open.id()));
                assert_eq!(ui.body.get_untracked(), "Otra cosa");
                ui.reveal();
                let (of_comment, pinned) = match &open {
                    Target::Post(post) => (false, post.pinned),
                    Target::Comment { pinned, .. } => (true, *pinned),
                };
                let post = Uuid::from_u128(7);
                assert_eq!(
                    ui.open_comments.with_untracked(|set| set.contains(&post)),
                    of_comment
                );
                assert_eq!(ui.show_all_pinned.get_untracked(), pinned);
            });
        }
    }

    #[test]
    fn a_comment_saves_only_a_change_and_says_why_it_could_not() {
        page(|ui, refresh| {
            let render = || {
                let html = view! { <CommentEditor ui/> }.to_html();
                assert_eq!(nesting_violations(&html), Vec::<String>::new());
                html
            };
            ui.open(comment(70, false));
            for (draft, blocked) in [
                ("Muy\nbien", true),
                (" Muy\r\nbien\n", true),
                (" \n ", true),
                ("Excelente", false),
            ] {
                ui.body.set(draft.into());
                assert_eq!(disabled(&render(), "Guardar"), blocked, "{draft:?}");
            }
            ui.busy.set(true);
            let html = render();
            assert!(disabled(&html, "Guardar") && disabled(&html, "Cancelar"));
            ui.busy.set(false);
            // Any answer but that it is not there stays here.
            for (answer, why) in [
                (
                    ServerFnError::new("No tenés permisos para esta acción."),
                    "No tenés permisos para esta acción.",
                ),
                (
                    ServerFnError::new("La publicación no existe."),
                    "La publicación no existe.",
                ),
                (
                    ServerFnError::Request("TypeError: Failed to fetch".into()),
                    ">No pudimos conectarnos. Revisá tu conexión y volvé a intentar.<",
                ),
            ] {
                let answer = Err(answer);
                assert_eq!(ui.answered(answer), Some(TEXT_ID));
                let html = render();
                let alert = html.find(r#"role="alert""#).expect("the failure");
                assert!(html[alert..].contains(why), "{html}");
                assert!(html.contains("Excelente</textarea>"), "{html}");
                assert!(!disabled(&html, "Guardar"), "{html}");
            }
            assert_eq!(refresh.get_untracked(), 0);
        });
    }

    #[test]
    fn a_saved_comment_waits_for_its_card() {
        page(|ui, refresh| {
            let item = comment(70, false);
            ui.open(item.clone());
            ui.body.set("Excelente".into());
            assert_eq!(ui.answered(Ok(())), None);
            assert_eq!(refresh.get_untracked(), 1);
            let post = Uuid::from_u128(7);
            assert!(ui.is(item.id()));
            ui.settled();
            assert!(!ui.is(item.id()));
            // The card is that of its publication.
            assert_eq!(ui.page.focused(&[post]), Some(item.menu_button_id()));
        });
    }

    /// The Muro, or Noticias (`news`), with `rows` on screen and a page more
    /// below them.
    fn feed(news: bool, rows: Vec<PostView>, test: impl FnOnce(FeedUi)) {
        Owner::new().with(|| {
            let ui = FeedUi::new(news, RwSignal::new(0));
            ui.pages.show(on_screen(rows));
            test(ui);
        });
    }

    fn on_screen(rows: Vec<PostView>) -> FeedPage {
        FeedPage {
            rows,
            total: 25,
            next: Some(4),
        }
    }

    /// The feed could not be read again after the last change.
    fn not_read_again(ui: FeedUi) {
        let asked = ui.deleting.refresh.get_untracked();
        let refused = Err(ServerFnError::new("Sin conexión"));
        ui.pages.answered(asked, refused);
    }

    /// How many times the page says that the changes were saved.
    fn said_saved(ui: FeedUi) -> usize {
        let html = view! { <DeleteDialog ui=ui.deleting/> }.to_html();
        html.matches("Cambios guardados.").count()
    }

    /// Saved, but the feed cannot be read again: its card is back with the
    /// new text and without the editor, the rest stays as it was on screen,
    /// and the page says both things.
    #[test]
    fn one_saved_is_on_screen_though_the_feed_cannot_be_read_again() {
        for item in [
            Target::from(post("post", None)),
            post("news", Some("Horarios")).into(),
            comment(70, false),
        ] {
            let of_comment = matches!(item, Target::Comment { .. });
            let news = item.title().is_some();
            let mut edited = post(if news { "news" } else { "post" }, item.title());
            // Newer than when its editor opened.
            edited.reactions = vec![ReactionCount {
                kind: Reaction::Like,
                count: 3,
            }];
            let Target::Comment { comment: old, .. } = comment(70, false) else {
                unreachable!()
            };
            let mut other_comment = old.clone();
            other_comment.id = Uuid::from_u128(71);
            edited.comments.rows = vec![other_comment, old];
            let mut other = post("post", None);
            other.id = Uuid::from_u128(8);
            feed(news, vec![other, edited], |ui| {
                ui.editing.open(item.clone());
                ui.editing.title.set(" Turnos ".into());
                ui.editing.body.set(" Son 418 casos\n".into());
                assert_eq!(ui.editing.answered(Ok(())), None);
                // Until then, a comment says it only where it is.
                assert_eq!(said_saved(ui), usize::from(!of_comment));
                not_read_again(ui);

                let shown = ui.pages.on_screen().expect("with what was saved");
                assert_eq!((shown.total, shown.next), (25, Some(4)));
                let [other, edited] = &shown.rows[..] else {
                    panic!("{:?}", shown.rows);
                };
                assert_eq!(other.id, Uuid::from_u128(8));
                assert_eq!(
                    (other.body.as_str(), other.edited),
                    ("Son 412\ncasos", false)
                );
                assert_eq!(
                    (edited.id, edited.reaction_count()),
                    (Uuid::from_u128(7), 3)
                );
                let texts: Vec<(&str, bool)> = [(edited.body.as_str(), edited.edited)]
                    .into_iter()
                    .chain(
                        edited
                            .comments
                            .rows
                            .iter()
                            .map(|c| (c.body.as_str(), c.edited)),
                    )
                    .collect();
                let new = ("Son 418 casos", true);
                let expected = if of_comment {
                    [("Son 412\ncasos", false), ("Muy\nbien", false), new]
                } else {
                    [new, ("Muy\nbien", false), ("Muy\nbien", false)]
                };
                assert_eq!(texts, expected);
                assert_eq!(edited.title.as_deref(), news.then_some("Turnos"));

                // Its card, built again.
                let html = view! { <Feed page=shown ui/> }.to_html();
                assert_eq!(nesting_violations(&html), Vec::<String>::new());
                assert!(!html.contains("<textarea"), "{html}");
                assert!(html.contains(">Son 418 casos<"), "{html}");
                assert_eq!(said_saved(ui), 1);
                let stale = || view! { <FeedStale pages=ui.pages/> }.to_html();
                assert!(stale().contains("Sin conexión"), "{}", stale());
                assert!(stale().contains(">Reintentar</button>"), "{}", stale());

                // Asked again without luck, it stays; read again, it is as
                // the server says.
                ui.deleting.refresh.set(2);
                not_read_again(ui);
                let shown = ui.pages.on_screen().unwrap();
                assert_eq!(shown.rows.len(), 2);
                assert_eq!(said_saved(ui), 1);
                ui.deleting.refresh.set(3);
                ui.pages.answered(3, Ok(on_screen(Vec::new())));
                assert!(ui.pages.on_screen().unwrap().rows.is_empty());
                assert!(!stale().contains("alert"), "{}", stale());
                // Nor is it put back over what the server says.
                ui.deleting.refresh.set(4);
                not_read_again(ui);
                assert!(ui.pages.on_screen().unwrap().rows.is_empty());
            });
        }
    }

    /// A reply, too: it is under its comment.
    #[test]
    fn a_saved_reply_is_on_screen_though_the_feed_cannot_be_read_again() {
        let of = |item: Target| match item {
            Target::Comment { comment, .. } => comment,
            Target::Post(_) => unreachable!(),
        };
        let mut reply = of(comment(700, false));
        reply.parent = Some(Uuid::from_u128(70));
        let mut first = of(comment(70, false));
        first.replies.rows = vec![reply.clone()];
        let mut post = post("post", None);
        post.comments.rows = vec![first];
        let item = Target::Comment {
            comment: reply,
            post: post.id,
            pinned: false,
        };
        feed(false, vec![post], |ui| {
            ui.editing.open(item);
            ui.editing.body.set("Excelente".into());
            assert_eq!(ui.editing.answered(Ok(())), None);
            not_read_again(ui);
            let shown = ui.pages.on_screen().expect("with what was saved");
            let first = &shown.rows[0].comments.rows[0];
            let reply = &first.replies.rows[0];
            assert_eq!((reply.body.as_str(), reply.edited), ("Excelente", true));
            assert_eq!((first.body.as_str(), first.edited), ("Muy\nbien", false));
        });
    }

    /// Another one is edited, and saved or not, before the feed could be read
    /// again: nothing saved reads as before, and the open editor stays.
    #[test]
    fn every_one_saved_is_on_screen_though_the_feed_cannot_be_read_again() {
        for saved in [false, true] {
            let mut other = post("post", None);
            other.id = Uuid::from_u128(8);
            let rows = vec![other.clone(), post("post", None)];
            feed(false, rows, |ui| {
                ui.editing.open(post("post", None));
                ui.editing.body.set("Son 418 casos".into());
                ui.editing.answered(Ok(()));
                ui.editing.open(other.clone());
                ui.editing.body.set("Hasta mañana".into());
                if saved {
                    ui.editing.answered(Ok(()));
                }
                not_read_again(ui);
                let shown = ui.pages.on_screen().expect("with what was saved");
                let texts: Vec<&str> = shown.rows.iter().map(|row| row.body.as_str()).collect();
                let second = if saved {
                    "Hasta mañana"
                } else {
                    "Son 412\ncasos"
                };
                assert_eq!(texts, [second, "Son 418 casos"]);
                assert_eq!(ui.editing.is(other.id), !saved);
                assert_eq!(ui.editing.body.get_untracked(), "Hasta mañana");
            });
        }
    }

    /// Saved, its card may be below what the feed brings when it is read
    /// again: the title takes the focus without any other, the editor closes,
    /// and the card takes nothing when it comes.
    #[test]
    fn one_saved_that_is_not_brought_back_leaves_the_focus() {
        for item in [Target::from(post("post", None)), comment(70, false)] {
            page(|ui, _| {
                ui.open(item.clone());
                ui.body.set("Otra cosa".into());
                ui.answered(Ok(()));
                assert_eq!(ui.page.focused(&[]).as_deref(), Some(TITLE_ID));
                ui.settled();
                assert!(!ui.is(item.id()));
                assert_eq!(ui.page.focused(&[Uuid::from_u128(7)]), None);
            });
        }
    }

    #[test]
    fn a_comment_already_deleted_closes_reads_the_feed_again_and_says_so() {
        page(|ui, refresh| {
            ui.open(comment(70, false));
            ui.body.set("Excelente".into());
            let gone = Err(ServerFnError::new("El comentario no existe."));
            assert_eq!(ui.answered(gone), None);
            assert!(!ui.is(Uuid::from_u128(70)));
            assert_eq!(refresh.get_untracked(), 1);
            let post = Uuid::from_u128(7);
            assert_eq!(ui.page.focused(&[post]), Some(comments_button_id(post)));
            let said = view! { <DeleteDialog ui=ui.page/> }.to_html();
            assert!(
                said.contains("El comentario ya había sido eliminado."),
                "{said}"
            );
        });
    }
}

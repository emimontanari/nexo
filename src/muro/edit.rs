//! Editing a publication, in the Muro and in Noticias (T3 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/01-tarjeta-y-menu.html`): «Editar», in the menu
//! of the card ([`super::delete::post_menu`]), puts the editor
//! ([`PostEditor`]) in the place of its text.
//!
//! The page holds [`EditUi`], what is being written, outside the feed: a
//! re-fetch rebuilds the cards and loses none of it. Who may edit what is
//! the server's answer ([`crate::comms::edit_post`]).

use leptos::prelude::*;
use leptos::web_sys;
use uuid::Uuid;

use super::delete::{focus, is_gone, menu_button_id, DeleteUi, ALREADY_GONE, TITLE_ID};
use crate::attendance::clock::refusal_text;
use crate::comms::{edit_post, same_text, PostView};
use crate::ui::{Button, ButtonType, ButtonVariant, TextField};

/// Id of the text of the editor (there is one at a time).
const TEXT_ID: &str = "publicacion-editar-texto";

/// The longest text of a publication, as the composers have it.
const MAX_BODY: usize = 2000;

/// The publication being edited and how it goes.
#[derive(Clone, Copy)]
pub(crate) struct EditUi {
    /// As it was when its editor opened.
    editing: RwSignal<Option<PostView>>,
    title: RwSignal<String>,
    body: RwSignal<String>,
    busy: RwSignal<bool>,
    /// Saved: the editor stays until the feed brings the card with the new
    /// text ([`Self::settled`]), so the old one is not seen again.
    saved: RwSignal<bool>,
    /// Why the last attempt did not go through.
    failed: RwSignal<Option<String>>,
    /// Re-reads the feed and says what happened.
    page: DeleteUi,
}

impl EditUi {
    /// Nothing being edited, on the page of `page`.
    pub fn new(page: DeleteUi) -> Self {
        Self {
            editing: RwSignal::new(None),
            title: RwSignal::new(String::new()),
            body: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            saved: RwSignal::new(false),
            failed: RwSignal::new(None),
            page,
        }
    }

    /// For the card of `id`, as it is built: whether it shows the editor.
    pub fn card(self, id: Uuid) -> Memo<bool> {
        // Runs once the card is on the page.
        Effect::new(move |_| {
            if self.settled(id) {
                request_animation_frame(move || focus(&menu_button_id(id)));
            }
        });
        Memo::new(move |_| self.is(id))
    }

    fn is(self, id: Uuid) -> bool {
        self.editing
            .with(|post| post.as_ref().is_some_and(|post| post.id == id))
    }

    /// Opens the editor of `post` with the focus in its text.
    pub fn start(self, post: PostView) {
        self.open(post);
        // Once it is in the card.
        request_animation_frame(|| focus(TEXT_ID));
    }

    /// Opens the editor of `post`, unless another one is being saved.
    pub(crate) fn open(self, post: PostView) {
        if self.busy.get_untracked() {
            return;
        }
        self.title
            .set(post.news_title().unwrap_or_default().to_owned());
        self.body.set(post.body.clone());
        self.saved.set(false);
        self.failed.set(None);
        self.editing.set(Some(post));
    }

    fn close(self) {
        self.saved.set(false);
        self.editing.set(None);
    }

    /// Closes the editor as if nothing had been written, and gives the focus
    /// back to the menu of the card.
    fn cancel(self) {
        if untrack(move || self.waiting()) {
            return;
        }
        let Some(id) = self.editing.with_untracked(|p| p.as_ref().map(|p| p.id)) else {
            return;
        };
        self.close();
        request_animation_frame(move || focus(&menu_button_id(id)));
    }

    /// Whether what is written is being saved, or already is.
    fn waiting(self) -> bool {
        self.busy.get() || self.saved.get()
    }

    /// Whether there is something to save: a change, and nothing required
    /// left blank.
    fn ready(self) -> bool {
        let (title, body) = (self.title.read(), self.body.read());
        self.editing.with(|post| {
            post.as_ref().is_some_and(|post| {
                let old_title = post.news_title();
                let blank =
                    body.trim().is_empty() || (old_title.is_some() && title.trim().is_empty());
                let same = same_text(&body, &post.body)
                    && same_text(&title, old_title.unwrap_or_default());
                !blank && !same
            })
        })
    }

    fn save(self) {
        if untrack(move || self.waiting() || !self.ready()) {
            return;
        }
        let Some(post) = self.editing.get_untracked() else {
            return;
        };
        let title = post.news_title().map(|_| self.title.get_untracked());
        let body = self.body.get_untracked();
        self.busy.set(true);
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            let result = edit_post(post.id.to_string(), body, title).await;
            // The page may be gone when the answer arrives.
            if self.busy.try_set(false).is_some() {
                return;
            }
            if let Some(id) = self.answered(result) {
                request_animation_frame(move || focus(id));
            }
        });
    }

    /// Takes the answer to `edit_post`; the id of what gets the focus, unless
    /// the card itself does when it is back.
    fn answered(self, result: Result<(), ServerFnError>) -> Option<&'static str> {
        match result {
            Ok(()) => {
                self.saved.set(true);
                self.page.tell("Cambios guardados.");
                None
            }
            Err(err) if is_gone(&err) => {
                self.close();
                self.page.tell(ALREADY_GONE);
                Some(TITLE_ID)
            }
            Err(err) => {
                self.failed.set(Some(refusal_text(&err)));
                Some(TEXT_ID)
            }
        }
    }

    /// Closes the editor when the card of `id`, just built, is the one that
    /// was saved; whether it was.
    fn settled(self, id: Uuid) -> bool {
        let saved = self.saved.get_untracked() && untrack(move || self.is(id));
        if saved {
            self.close();
        }
        saved
    }
}

/// The text of the publication being edited, in the place it has in its
/// card, and the title of a news item that has one. Escape cancels.
#[component]
pub(crate) fn PostEditor(ui: EditUi) -> impl IntoView {
    let titled = ui
        .editing
        .with_untracked(|post| post.as_ref().is_some_and(|p| p.news_title().is_some()));
    let waiting = Signal::derive(move || ui.waiting());
    let blocked = Signal::derive(move || waiting.get() || !ui.ready());
    let count_id = format!("{TEXT_ID}-cuenta");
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
            {titled.then(|| view! {
                <TextField
                    label="Título"
                    value=ui.title
                    id="publicacion-editar-titulo"
                    disabled=waiting
                />
            })}
            <div class="flex flex-col gap-1.5">
                <label for=TEXT_ID class="text-sm font-medium text-ink">
                    "Texto de la publicación"
                </label>
                <textarea
                    id=TEXT_ID
                    rows="2"
                    maxlength=MAX_BODY
                    bind:value=ui.body
                    disabled=move || waiting.get()
                    aria-describedby=count_id.clone()
                    class="block min-h-11.5 w-full resize-none rounded-control border border-line-strong bg-surface px-3 py-2.5 text-base leading-6 text-ink field-sizing-content focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
                >
                    {ui.body.get_untracked()}
                </textarea>
                // As the browser counts for `maxlength`.
                <p id=count_id class="self-end text-xs tabular-nums text-ink-muted">
                    {move || {
                        let count = ui.body.with(|body| body.encode_utf16().count());
                        format!("{count} / {MAX_BODY}")
                    }}
                </p>
            </div>
            {move || ui.failed.get().map(|message| view! {
                <p role="alert" class="text-sm text-danger-fg">{message}</p>
            })}
            <div class="flex flex-wrap items-center gap-2">
                <p class="flex-1 basis-full text-sm text-ink-muted sm:basis-48">
                    "La audiencia no se puede cambiar después de publicar."
                </p>
                <Button
                    variant=ButtonVariant::Text
                    disabled=waiting
                    class="flex-1 sm:flex-none"
                    on:click=move |_| ui.cancel()
                >
                    "Cancelar"
                </Button>
                <Button kind=ButtonType::Submit disabled=blocked class="flex-1 sm:flex-none">
                    "Guardar cambios"
                </Button>
            </div>
        </form>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::muro::delete::{DeletePostDialog, ALREADY_GONE};
    use crate::test_support::{nesting_violations, open_tags};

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
            pinned: false,
            created_label: "hoy".into(),
            edited: false,
            reaction_count: 0,
            reacted_by_me: false,
            comments: Vec::new(),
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

    #[test]
    fn once_saved_it_waits_for_the_card_with_the_new_text() {
        page(|ui, refresh| {
            let id = Uuid::from_u128(7);
            ui.open(post("post", None));
            ui.body.set("Son 418 casos".into());
            assert!(!ui.settled(id), "not saved yet");
            assert_eq!(ui.answered(Ok(())), None);
            assert_eq!(refresh.get_untracked(), 1);
            let html = editor(ui);
            assert!(disabled(&html, "Guardar cambios"), "{html}");
            assert!(!ui.settled(Uuid::from_u128(8)), "another card");
            assert!(ui.is(id), "the text of before is not shown again");
            assert!(ui.settled(id));
            assert!(!ui.is(id));
            assert!(!ui.settled(id), "only once");
            let said = view! { <DeletePostDialog ui=ui.page/> }.to_html();
            assert!(said.contains("Cambios guardados."), "{said}");
        });
    }

    #[test]
    fn one_already_deleted_closes_reads_the_feed_again_and_says_so() {
        page(|ui, refresh| {
            ui.open(post("post", None));
            ui.body.set("Son 418 casos".into());
            let gone = Err(ServerFnError::new("La publicación no existe."));
            assert_eq!(ui.answered(gone), Some(TITLE_ID));
            assert!(!ui.is(Uuid::from_u128(7)));
            assert_eq!(refresh.get_untracked(), 1);
            let said = view! { <DeletePostDialog ui=ui.page/> }.to_html();
            assert!(said.contains(ALREADY_GONE), "{said}");
        });
    }
}

//! Deleting a publication, in the Muro and in Noticias (T2 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/01-tarjeta-y-menu.html`): the menu of three
//! dots of a card ([`post_menu`]), only for who may do something with it,
//! and the dialog that asks first ([`DeletePostDialog`]). «Editar», of the
//! same menu, is in [`super::edit`].
//!
//! The page holds [`DeleteUi`], the dialog and the message, outside the
//! feed: a re-fetch rebuilds the cards and leaves them alone. Who may
//! delete what is the server's answer ([`crate::comms::delete_post`]);
//! here, only what is offered.

use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

use super::edit::EditUi;
use crate::attendance::clock::refusal_text;
use crate::comms::{delete_post, PostView, NOT_FOUND};
use crate::permissions::{held, Permission};
use crate::ui::{
    Button, ButtonVariant, Dialog, DialogFooter, IconName, KebabMenu, MenuItem, ToastRegion, Toasts,
};
use uuid::Uuid;

/// Id of the title of the page (its `<h1>`, with `tabindex="-1"`): it takes
/// the focus once the card that had it is gone.
pub(crate) const TITLE_ID: &str = "publicaciones-titulo";

/// What is said when it was no longer there: somebody else, or another tab,
/// deleted it while its card was still on the page.
pub(super) const ALREADY_GONE: &str = "La publicación ya había sido eliminada.";

/// The publication being deleted and how it goes.
#[derive(Clone, Copy)]
pub(crate) struct DeleteUi {
    /// The one the open dialog asks about.
    pub asking: RwSignal<Option<PostView>>,
    pub busy: RwSignal<bool>,
    /// Why the last attempt did not go through.
    pub failed: RwSignal<Option<String>>,
    /// Bumped once deleted: the feed is read again.
    refresh: RwSignal<i64>,
    toasts: Toasts,
    /// Whether the viewer holds «Moderar el muro» (what the shell brought).
    moderates: bool,
}

impl DeleteUi {
    /// Nothing asked; `refresh` re-fetches the feed.
    pub fn new(refresh: RwSignal<i64>) -> Self {
        Self {
            asking: RwSignal::new(None),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            refresh,
            toasts: Toasts::new(),
            moderates: held().has(Permission::WallModerate),
        }
    }

    fn ask(self, post: PostView) {
        self.failed.set(None);
        self.asking.set(Some(post));
    }

    fn close(self) {
        if !self.busy.get_untracked() {
            self.asking.set(None);
        }
    }

    /// Deletes the publication of the open dialog.
    fn delete(self) {
        let Some(post) = self.asking.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            let result = delete_post(post.id.to_string()).await;
            // The page may be gone when the answer arrives.
            if self.busy.try_set(false).is_some() {
                return;
            }
            if self.answered(result) {
                // After the dialog gave the focus back to the card.
                request_animation_frame(|| focus(TITLE_ID));
            }
        });
    }

    /// Takes the answer to `delete_post`; whether its card goes: it was
    /// deleted, now or before.
    fn answered(self, result: Result<(), ServerFnError>) -> bool {
        let said = match result {
            Ok(()) => "Publicación eliminada.",
            Err(err) if is_gone(&err) => ALREADY_GONE,
            Err(err) => {
                self.failed.set(Some(refusal_text(&err)));
                return false;
            }
        };
        self.asking.set(None);
        self.tell(said);
        true
    }

    /// Reads the feed again and says `message`.
    pub(super) fn tell(self, message: &str) {
        self.refresh.update(|n| *n += 1);
        self.toasts.push(message, None);
    }
}

/// Whether `err` says that the publication is not there.
pub(super) fn is_gone(err: &ServerFnError) -> bool {
    refusal_text(err) == NOT_FOUND
}

/// Gives the focus to the element `id`, if it is there.
pub(super) fn focus(id: &str) {
    let element = document()
        .get_element_by_id(id)
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(element) = element {
        let _ = element.focus();
    }
}

/// Base of the ids of the menu of the card of `post` ([`KebabMenu`]).
fn menu_id(post: Uuid) -> String {
    format!("post-{post}-acciones")
}

/// Id of the button that opens it.
pub(super) fn menu_button_id(post: Uuid) -> String {
    format!("{}-trigger", menu_id(post))
}

/// What the viewer may do with a publication, theirs (`own`) or not.
fn actions(own: bool, moderates: bool) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if own {
        items.push(MenuItem::new("editar", "Editar").with_icon(IconName::Pencil));
    }
    if own || moderates {
        items.push(
            MenuItem::new("eliminar", "Eliminar")
                .with_icon(IconName::Trash)
                .danger(),
        );
    }
    items
}

/// The menu of three dots of the card of `post`; none when the viewer can
/// do nothing with it.
pub(crate) fn post_menu(post: &PostView, ui: DeleteUi, editing: EditUi) -> Option<impl IntoView> {
    let items = actions(post.own, ui.moderates);
    (!items.is_empty()).then(|| {
        let chosen = post.clone();
        view! {
            <KebabMenu
                items
                on_select=move |key: String| {
                    if key == "editar" {
                        editing.start(chosen.clone());
                    } else {
                        ui.ask(chosen.clone());
                    }
                }
                label=format!("Más acciones de la publicación de {}", post.author_name)
                id=menu_id(post.id)
            />
        }
    })
}

/// "1 comentario", "2 comentarios"; none of nothing.
fn counted(count: i64, one: &str, many: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    }
}

/// What happens to `post`, after naming it.
fn consequence(post: &PostView) -> String {
    let place = if post.kind == "news" {
        "de Noticias"
    } else {
        "del Muro"
    };
    let with: Vec<String> = [
        counted(post.comments.len() as i64, "comentario", "comentarios"),
        counted(post.reaction_count, "reacción", "reacciones"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let with = if with.is_empty() {
        String::new()
    } else {
        format!(", con {}", with.join(" y "))
    };
    format!(" desaparece {place} para todos{with}. No se puede deshacer.")
}

/// "¿Eliminar la publicación?", with what goes with it, and the message
/// that says it is done.
#[component]
pub(crate) fn DeletePostDialog(ui: DeleteUi) -> impl IntoView {
    let busy = Signal::derive(move || ui.busy.get());
    let body = move || {
        view! {
            {move || ui.asking.get().map(|post| {
                let author = (!post.own).then(|| post.author_name.clone());
                view! {
                    <p>
                        {match author {
                            None => "Tu publicación".into_any(),
                            Some(author) => view! {
                                "La publicación de "
                                <b class="font-semibold text-ink">{author}</b>
                            }
                            .into_any(),
                        }}
                        {consequence(&post)}
                    </p>
                }
            })}
            {move || ui.failed.get().map(|message| view! {
                <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p>
            })}
        }
    };
    view! {
        <Dialog
            open=Signal::derive(move || ui.asking.with(Option::is_some))
            on_close=move |()| ui.close()
            title="¿Eliminar la publicación?"
            id="publicacion-eliminar"
        >
            {body}
            <DialogFooter slot>
                <Button
                    variant=ButtonVariant::Outline
                    disabled=busy
                    attr:data-autofocus=""
                    on:click=move |_| ui.close()
                >
                    "Cancelar"
                </Button>
                <Button
                    variant=ButtonVariant::Danger
                    disabled=busy
                    on:click=move |_| ui.delete()
                >
                    "Eliminar"
                </Button>
            </DialogFooter>
        </Dialog>
        <ToastRegion toasts=ui.toasts/>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::CommentView;
    use crate::test_support::{attr, nesting_violations, open_tags};

    fn post(kind: &str, own: bool, comments: usize, reactions: i64) -> PostView {
        PostView {
            id: Uuid::from_u128(7),
            kind: kind.into(),
            title: None,
            body: "Hola".into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: crate::segments::audience::AudienceLabel::Everyone,
            own,
            pinned: false,
            created_label: "hoy".into(),
            edited: false,
            reaction_count: reactions,
            reacted_by_me: false,
            comments: (0..comments)
                .map(|n| CommentView {
                    id: Uuid::from_u128(n as u128),
                    author_name: "Ana".into(),
                    body: "Bien".into(),
                    created_label: "hoy".into(),
                })
                .collect(),
        }
    }

    /// The dialog about `post`, after `setup`.
    fn dialog(post: PostView, setup: impl FnOnce(DeleteUi)) -> String {
        Owner::new().with(|| {
            let ui = DeleteUi::new(RwSignal::new(0));
            ui.ask(post);
            setup(ui);
            view! { <DeletePostDialog ui/> }.to_html()
        })
    }

    /// The text of `html`, without its tags and comments.
    fn text(html: &str) -> String {
        let mut out = String::new();
        let mut inside = false;
        for c in html.chars() {
            match c {
                '<' => inside = true,
                '>' => inside = false,
                c if !inside => out.push(c),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn it_asks_first_and_says_what_goes_with_it() {
        for (post, expected) in [
            (
                post("post", true, 0, 0),
                "Tu publicación desaparece del Muro para todos. No se puede deshacer.",
            ),
            (
                post("post", false, 1, 0),
                "La publicación de Paula Prueba desaparece del Muro para todos, con 1 comentario. \
                 No se puede deshacer.",
            ),
            (
                post("news", true, 0, 1),
                "Tu publicación desaparece de Noticias para todos, con 1 reacción. \
                 No se puede deshacer.",
            ),
            (
                post("news", false, 2, 3),
                "La publicación de Paula Prueba desaparece de Noticias para todos, \
                 con 2 comentarios y 3 reacciones. No se puede deshacer.",
            ),
        ] {
            let html = dialog(post, |_| {});
            assert_eq!(open_tags(&html, r#"role="alertdialog""#).len(), 1, "{html}");
            let said = text(&html);
            assert!(said.contains("¿Eliminar la publicación?"), "{said}");
            assert!(said.contains(expected), "{expected}: {said}");
            assert_eq!(nesting_violations(&html), Vec::<String>::new());
            // The safe answer has the focus; nothing failed yet.
            let focus = open_tags(&html, "data-autofocus");
            assert_eq!(focus.len(), 1, "{html}");
            let cancel = html.find(focus[0]).unwrap();
            assert!(html[cancel..].contains("Cancelar"), "{html}");
            let answers = text(&html[cancel..]);
            assert!(answers.contains("Eliminar"), "{answers}");
            assert!(!html.contains(r#"role="alert""#), "{html}");
        }
    }

    #[test]
    fn a_failure_is_said_in_the_dialog_which_stays_open() {
        let html = dialog(post("post", true, 0, 0), |ui| {
            ui.failed.set(Some("La publicación no existe.".into()))
        });
        let at = html.find(r#"role="alert""#).expect("the failure");
        assert!(at > html.find(r#"role="alertdialog""#).unwrap(), "{html}");
        assert!(text(&html[at..]).contains("La publicación no existe."));
    }

    #[test]
    fn the_menu_offers_editar_only_to_the_author() {
        for (own, moderates, expected) in [
            (true, false, vec!["Editar", "Eliminar"]),
            (true, true, vec!["Editar", "Eliminar"]),
            // Also the post of a recognition, which is nobody's own.
            (false, true, vec!["Eliminar"]),
            (false, false, vec![]),
        ] {
            let items = actions(own, moderates);
            let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
            assert_eq!(labels, expected, "own {own}, moderates {moderates}");
        }
    }

    #[test]
    fn one_already_deleted_leaves_the_page_and_the_dialog_says_it() {
        for (answer, goes, said) in [
            (Ok(()), true, "Publicación eliminada."),
            (
                Err(ServerFnError::new("La publicación no existe.")),
                true,
                "La publicación ya había sido eliminada.",
            ),
            (
                Err(ServerFnError::new("No tenés permisos para esta acción.")),
                false,
                "No tenés permisos para esta acción.",
            ),
        ] {
            Owner::new().with(|| {
                let refresh = RwSignal::new(0);
                let ui = DeleteUi::new(refresh);
                ui.ask(post("post", true, 0, 0));
                assert_eq!(ui.answered(answer), goes, "{said}");
                assert_eq!(refresh.get_untracked(), i64::from(goes), "{said}");
                let html = view! { <DeletePostDialog ui/> }.to_html();
                assert_eq!(html.contains(r#"role="alertdialog""#), !goes, "{html}");
                assert!(text(&html).contains(said), "{said}: {html}");
            });
        }
    }

    #[test]
    fn while_it_deletes_it_neither_closes_nor_deletes_twice() {
        let html = dialog(post("post", true, 0, 0), |ui| {
            ui.busy.set(true);
            ui.close();
        });
        let start = html.find(r#"role="alertdialog""#).expect("still open");
        let disabled = open_tags(&html[start..], "<button")
            .into_iter()
            .filter(|tag| tag.contains(" disabled"))
            .count();
        assert_eq!(disabled, 2, "both answers: {html}");
    }

    #[test]
    fn closed_there_is_only_the_region_of_the_messages() {
        let html = dialog(post("post", true, 0, 0), DeleteUi::close);
        assert!(!html.contains(r#"role="alertdialog""#), "{html}");
        let region = open_tags(&html, r#"data-toasts="region""#);
        assert_eq!(region.len(), 1, "{html}");
        assert_eq!(attr(region[0], "role"), Some("region"));
    }
}

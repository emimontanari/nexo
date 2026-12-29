//! Deleting a publication or a comment, and pinning a publication, in the
//! Muro and in Noticias (T2, T4 and T5 of `odd/tasks/muro-interaccion.md`;
//! after `design/muro-interaccion/01-tarjeta-y-menu.html`): the menu of three
//! dots of either ([`actions_menu`]), only for who may do something with it,
//! and the dialog that asks before deleting ([`DeleteDialog`]). «Editar», of
//! the same menu, is in [`super::edit`].
//!
//! The page holds [`DeleteUi`], the dialog and the message, outside the
//! feed: a re-fetch rebuilds the cards and leaves them alone. Who may
//! delete or pin what is the server's answer ([`crate::comms::delete_post`],
//! [`crate::comms::delete_comment`] and [`crate::comms::pin_post`]); here,
//! only what is offered.

use leptos::prelude::*;

use super::comment::reply_button_id;
use super::edit::EditUi;
use super::focus::{next, Awaited, Focus, Held};
use super::refusal::why;
use super::target::{card_id, comment_id, comments_button_id, Target};
use super::thread::{ThreadUi, Under};
use crate::comms::{delete_comment, delete_post, pin_post, CommentView};
use crate::permissions::{held, Permission};
use crate::ui::feedback::ToastLink;
use crate::ui::{
    Button, ButtonVariant, Dialog, DialogFooter, Icon, IconName, MenuButton, MenuItem, ToastRegion,
    Toasts,
};
use uuid::Uuid;

/// Id of the title of the page (its `<h1>`, with `tabindex="-1"`): it takes
/// the focus when there is no card left to take it.
pub(crate) const TITLE_ID: &str = "publicaciones-titulo";

/// The publication or the comment being deleted and how it goes, and what
/// the page says of it or of one being pinned.
#[derive(Clone, Copy)]
pub(crate) struct DeleteUi {
    /// The one the open dialog asks about.
    pub asking: RwSignal<Option<Target>>,
    pub busy: RwSignal<bool>,
    /// Why the last attempt did not go through.
    pub failed: RwSignal<Option<String>>,
    /// Bumped by every change: the feed is read again.
    pub(super) refresh: RwSignal<i64>,
    /// A publication, and what takes the focus in its card once the feed was
    /// read again ([`Self::settled`]): what is beside a comment that is gone
    /// ([`Self::beside`]); the button of the menu of what was pinned, unpinned or edited
    /// ([`Self::awaits`]); that of the picker after reacting; the field after
    /// commenting.
    awaited: RwSignal<Option<(Uuid, Awaited)>>,
    /// The last one awaited since the feed was read again, for «Reintentar»
    /// ([`Self::awaits_again`]): it may have taken the focus already.
    acted: RwSignal<Option<(Uuid, Awaited)>>,
    /// The publications and the comments deleted from here, or that the
    /// server said are not there, since the feed was read again
    /// ([`Self::take_gone`]).
    gone: RwSignal<Vec<Uuid>>,
    /// What shows of each thread: what is beside a comment that is deleted.
    pub(super) threads: ThreadUi,
    toasts: Toasts,
    /// Whether the viewer holds «Moderar el muro» (what the shell brought).
    moderates: bool,
    /// Whether they react and comment: only then there is a «Responder».
    pub(super) reacts: bool,
}

impl DeleteUi {
    /// Nothing asked; `refresh` re-fetches the feed.
    pub fn new(refresh: RwSignal<i64>) -> Self {
        Self {
            asking: RwSignal::new(None),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            refresh,
            awaited: RwSignal::new(None),
            acted: RwSignal::new(None),
            gone: RwSignal::new(Vec::new()),
            threads: ThreadUi::new(),
            toasts: Toasts::new(),
            moderates: held().has(Permission::WallModerate),
            reacts: held().has(Permission::WallReact),
        }
    }

    fn ask(self, item: impl Into<Target>) {
        self.failed.set(None);
        self.asking.set(Some(item.into()));
    }

    fn close(self) {
        if !self.busy.get_untracked() {
            self.asking.set(None);
        }
    }

    /// Deletes what the open dialog asks about.
    fn delete(self) {
        let Some(item) = self.asking.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            let id = item.id().to_string();
            let result = match item {
                Target::Post(_) => delete_post(id).await,
                Target::Comment { .. } => delete_comment(id).await,
            };
            // The page may be gone when the answer arrives.
            if self.busy.try_set(false).is_none() {
                self.answered(result);
            }
        });
    }

    /// Takes the answer to the deletion.
    fn answered(self, result: Result<(), ServerFnError>) {
        let Some(item) = self.asking.get_untracked() else {
            return;
        };
        match result {
            Err(err) if !item.is_gone(&err) => self.failed.set(Some(why(&err))),
            answer => {
                self.asking.set(None);
                self.gone(&item, answer.is_err());
            }
        }
    }

    /// Reads the feed again without `item` and says that it was deleted, now
    /// or `before`. The focus goes to the card next to that of a publication
    /// ([`Self::settled`]), or to what is beside a comment
    /// ([`Self::beside`]): the reader stays where they were.
    pub(super) fn gone(self, item: &Target, before: bool) {
        match item {
            Target::Post(post) => {
                self.is_gone(post.id);
                self.awaits(item);
            }
            Target::Comment { comment, post, .. } => {
                self.is_gone(comment.id);
                let from = Some(item.menu_button_id());
                self.awaits_in(*post, self.beside(*post, comment), from);
            }
        }
        self.reload();
        self.say(match item {
            _ if before => item.already_gone(),
            Target::Post(_) => "Publicación eliminada.",
            Target::Comment { .. } if item.is_reply() => "Respuesta eliminada.",
            Target::Comment { .. } => "Comentario eliminado.",
        });
    }

    /// Id of what takes the focus of `comment`, of `post`, once it is gone:
    /// the one beside it in its thread ([`ThreadUi::beside`]); without any,
    /// the «Responder» of the comment it was a reply to, or that comment when
    /// there is none; and of the last comment, the counter of the card.
    fn beside(self, post: Uuid, comment: &CommentView) -> String {
        let under = Under {
            post,
            comment: comment.parent,
        };
        match (self.threads.beside(under, comment.id), comment.parent) {
            (Some(beside), _) => comment_id(beside),
            (None, Some(_)) if self.reacts => reply_button_id(under),
            (None, Some(parent)) => comment_id(parent),
            (None, None) => comments_button_id(post),
        }
    }

    /// The publication or the comment `id` was deleted, or the server said
    /// that it is not there.
    pub(super) fn is_gone(self, id: Uuid) {
        self.gone.update(|gone| gone.push(id));
    }

    /// The feed was read again: takes those known to be gone since the last
    /// time, and forgets what was acted on. Of any other that it does not
    /// bring, only its end says that it is not below.
    pub(super) fn take_gone(self) -> Vec<Uuid> {
        self.acted.set(None);
        let gone = self.gone.get_untracked();
        self.gone.set(Vec::new());
        gone
    }

    /// Pins `item`, a publication, or unpins the one that is.
    fn pin(self, item: Target) {
        let pinned = !item.pinned();
        leptos::task::spawn_local(async move {
            let result = pin_post(item.id().to_string(), pinned).await;
            // The page may be gone when the answer arrives.
            if self.refresh.try_get_untracked().is_some() {
                self.pin_answered(&item, pinned, result);
            }
        });
    }

    /// Takes the answer to pinning `item`, or to unpinning it.
    fn pin_answered(self, item: &Target, pinned: bool, result: Result<(), ServerFnError>) {
        match result {
            Ok(()) => {
                self.awaits(item);
                self.reload();
                self.say(if pinned {
                    "Publicación fijada: queda primera entre las fijadas."
                } else {
                    "La publicación ya no está fijada."
                });
            }
            Err(err) if item.is_gone(&err) => self.gone(item, true),
            Err(err) => self.say(&why(&err)),
        }
    }

    /// Once the feed is read again, the button of the menu of `item` takes
    /// the focus.
    pub(super) fn awaits(self, item: &Target) {
        let post = match item {
            Target::Post(post) => post.id,
            Target::Comment { post, .. } => *post,
        };
        self.awaits_in(post, item.menu_button_id(), None);
    }

    /// Once the feed is read again, the element `id` of the card of `post`
    /// takes the focus, which the action took from the control `from`, when
    /// that is another one.
    pub(super) fn awaits_in(self, post: Uuid, id: String, from: Option<String>) {
        let awaited = Some((post, Awaited { id, from }));
        self.acted.set(awaited.clone());
        self.awaited.set(awaited);
    }

    /// The feed is asked for again, from the button `from`, after it could
    /// not be read: what takes the focus is what would have taken it then, or
    /// else the card of `seen`.
    pub(super) fn awaits_again(self, seen: Option<Uuid>, from: &str) {
        let acted = self.acted.get_untracked().map(|(post, of)| (post, of.id));
        let awaited = acted.or_else(|| seen.map(|post| (post, card_id(post))));
        let from = Some(from.to_owned());
        self.awaited
            .set(awaited.map(|(post, id)| (post, Awaited { id, from })));
    }

    /// Asked again from the button `from`, it could not be read either: that
    /// button stays, with the focus.
    pub(super) fn awaits_no_more(self, from: &str) {
        self.awaited.update(|awaited| {
            awaited.take_if(|(_, of)| of.from.as_deref() == Some(from));
        });
    }

    /// The cards on the page, in order, went from `before` to `after` while
    /// `held` had the focus: who has it since, once ([`next`]). When the card
    /// of what was awaited is not there any more, the one that was below it
    /// takes its place, or else the one above it, or else the title.
    pub(super) fn settled(
        self,
        before: &[Uuid],
        after: &[Uuid],
        held: Option<Held>,
    ) -> Option<Focus> {
        let awaited = self.awaited.get_untracked();
        self.awaited.set(None);
        let Some((post, awaited)) = awaited else {
            return next(None, held);
        };
        if after.contains(&post) {
            return next(Some(awaited), held);
        }
        let there = |post: &&Uuid| after.contains(post);
        let at = before.iter().position(|of| *of == post);
        let (above, below) = before.split_at(at.unwrap_or_default());
        let card = below.iter().find(there);
        let card = card
            .or_else(|| above.iter().rev().find(there))
            .or(after.first());
        let id = card.map_or_else(|| TITLE_ID.to_owned(), |card| card_id(*card));
        // Whatever had it in that card left with it.
        let held = held.filter(|held| !held.is_in(&card_id(post)));
        let from = awaited.from;
        next(Some(Awaited { id, from }), held)
    }

    /// Reads the feed again.
    pub(super) fn reload(self) {
        self.refresh.update(|n| *n += 1);
    }

    pub(super) fn say(self, message: &str) {
        self.toasts.push(message, None);
    }

    /// Says `message`, with a `link` to see it.
    pub(super) fn say_with_link(self, message: String, link: ToastLink) {
        self.toasts.push_with_link(message, link);
    }
}

/// What the viewer may do with `item`: whoever moderates pins a publication,
/// never a comment.
fn actions(item: &Target, moderates: bool) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if let (true, Target::Post(post)) = (moderates, item) {
        let (label, icon) = match (post.kind == "news", post.pinned) {
            (false, false) => ("Fijar en el Muro", IconName::Pin),
            (false, true) => ("Desfijar del Muro", IconName::PinOff),
            (true, false) => ("Fijar en Noticias", IconName::Pin),
            (true, true) => ("Desfijar de Noticias", IconName::PinOff),
        };
        items.push(MenuItem::new("fijar", label).with_icon(icon));
    }
    if item.editable() {
        items.push(MenuItem::new("editar", "Editar").with_icon(IconName::Pencil));
    }
    if item.own() || moderates {
        items.push(
            MenuItem::new("eliminar", "Eliminar")
                .with_icon(IconName::Trash)
                .danger(),
        );
    }
    items
}

/// The button of the menu of a card: dark, lit while it is open, and as big
/// as a finger on a phone.
const MENU_BUTTON: &str = "inline-flex size-11 shrink-0 items-center justify-center \
    rounded-control text-ink transition-colors hover:bg-surface-muted \
    aria-expanded:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600";

/// The menu of three dots of `item`; none when the viewer can do nothing
/// with it.
pub(crate) fn actions_menu(item: &Target, ui: DeleteUi, editing: EditUi) -> Option<impl IntoView> {
    let items = actions(item, ui.moderates);
    (!items.is_empty()).then(|| {
        let chosen = item.clone();
        let (what, desktop) = match item {
            Target::Post(_) => ("de la publicación", "sm:size-10"),
            Target::Comment { .. } if item.is_reply() => ("de la respuesta", "sm:size-8"),
            Target::Comment { .. } => ("del comentario", "sm:size-8"),
        };
        view! {
            <MenuButton
                items
                on_select=move |key: String| {
                    let chosen = chosen.clone();
                    match key.as_str() {
                        "fijar" => ui.pin(chosen),
                        "editar" => editing.start(chosen),
                        _ => ui.ask(chosen),
                    }
                }
                label=format!("Más acciones {what} de {}", item.author_name())
                class=format!("{MENU_BUTTON} {desktop}")
                wrapper_class="inline-flex shrink-0"
                id=item.menu_id()
            >
                <Icon name=IconName::Ellipsis/>
            </MenuButton>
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

/// What happens to `item`, after naming it.
fn consequence(item: &Target) -> String {
    let post = match item {
        Target::Post(post) => post,
        Target::Comment { comment, .. } => {
            let replies = comment.replies.rows.len() as i64 + comment.replies.more;
            let with = counted(replies, "respuesta", "respuestas");
            let with = with.map_or_else(String::new, |with| format!(", con {with}"));
            return format!(" desaparece para todos{with}. No se puede deshacer.");
        }
    };
    let place = if post.kind == "news" {
        "de Noticias"
    } else {
        "del Muro"
    };
    let with: Vec<String> = [
        counted(post.comment_count, "comentario", "comentarios"),
        counted(post.reaction_count(), "reacción", "reacciones"),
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

/// "¿Eliminar la publicación?", "¿Eliminar el comentario?" or "¿Eliminar la
/// respuesta?", with what goes with it, and the message that says it is done.
#[component]
pub(crate) fn DeleteDialog(ui: DeleteUi) -> impl IntoView {
    let busy = Signal::derive(move || ui.busy.get());
    let title = Signal::derive(move || {
        ui.asking.with(|item| match item {
            Some(item) if item.is_reply() => "¿Eliminar la respuesta?".to_owned(),
            Some(Target::Comment { .. }) => "¿Eliminar el comentario?".to_owned(),
            _ => "¿Eliminar la publicación?".to_owned(),
        })
    });
    let body = move || {
        view! {
            {move || ui.asking.get().map(|item| {
                let (yours, whose) = match item {
                    Target::Post(_) => ("Tu publicación", "La publicación de "),
                    Target::Comment { .. } if item.is_reply() => {
                        ("Tu respuesta", "La respuesta de ")
                    }
                    Target::Comment { .. } => ("Tu comentario", "El comentario de "),
                };
                view! {
                    <p class="text-ink">
                        {if item.own() {
                            yours.into_any()
                        } else {
                            view! {
                                {whose}
                                <b class="font-semibold">{item.author_name().to_owned()}</b>
                            }
                            .into_any()
                        }}
                        {consequence(&item)}
                    </p>
                }
            })}
            {move || ui.failed.get().map(|message| view! {
                <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p>
            })}
        }
    };
    view! {
        // On a phone, the sides of the design: the kit has them wider.
        <div class="contents max-sm:[&_header]:px-4 max-sm:[&_#publicacion-eliminar-body]:px-4 max-sm:[&_footer]:px-4">
            <Dialog
                open=Signal::derive(move || ui.asking.with(Option::is_some))
                on_close=move |()| ui.close()
                title
                id="publicacion-eliminar"
                compact=true
            >
                {body}
                // On a phone, equal, as big as a finger and the whole width.
                <DialogFooter slot>
                    <Button
                        variant=ButtonVariant::Outline
                        disabled=busy
                        class="flex-1 max-sm:h-11 sm:flex-none"
                        attr:data-autofocus=""
                        on:click=move |_| ui.close()
                    >
                        "Cancelar"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        disabled=busy
                        class="flex-1 max-sm:h-11 sm:flex-none"
                        on:click=move |_| ui.delete()
                    >
                        "Eliminar"
                    </Button>
                </DialogFooter>
            </Dialog>
        </div>
        <ToastRegion toasts=ui.toasts/>
    }
}

#[cfg(all(test, feature = "ssr"))]
impl DeleteUi {
    /// The id of what takes the focus, which nothing has, once the feed is
    /// read again with the cards of `posts`.
    pub(super) fn focused(self, posts: &[Uuid]) -> Option<String> {
        match self.settled(posts, posts, None)? {
            Focus::Goes(id) => Some(id),
            other => panic!("nothing had it: {other:?}"),
        }
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{PostView, Reaction, ReactionCount, Thread};
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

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
            editable: own,
            pinned: false,
            created_label: "hoy".into(),
            edited: false,
            reactions: vec![ReactionCount {
                kind: Reaction::Like,
                count: reactions,
            }],
            my_reaction: None,
            comment_count: comments as i64,
            views: 0,
            readers: false,
            unseen: false,
            poll: None,
            comments: thread(
                (0..comments)
                    .map(|n| CommentView {
                        id: Uuid::from_u128(n as u128),
                        seq: n as i64,
                        parent: None,
                        author_name: "Ana".into(),
                        body: "Bien".into(),
                        created_label: "hoy".into(),
                        own: false,
                        editable: false,
                        edited: false,
                        replies: Thread::default(),
                    })
                    .collect(),
            ),
        }
    }

    /// Those and no more.
    fn thread(rows: Vec<CommentView>) -> Thread {
        Thread {
            rows,
            ..Thread::default()
        }
    }

    /// The dialog about `post`, after `setup`.
    fn dialog(item: impl Into<Target>, setup: impl FnOnce(DeleteUi)) -> String {
        Owner::new().with(|| {
            let ui = DeleteUi::new(RwSignal::new(0));
            ui.ask(item);
            setup(ui);
            view! { <DeleteDialog ui/> }.to_html()
        })
    }

    /// The comment of [`post`] number `n`, theirs or not.
    fn comment(own: bool) -> Target {
        let mut comment = post("post", false, 1, 0).comments.rows.remove(0);
        comment.own = own;
        comment.editable = own;
        Target::Comment {
            comment,
            post: Uuid::from_u128(7),
            pinned: false,
        }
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
    fn it_asks_before_deleting_a_comment_too() {
        for (own, expected) in [
            (
                true,
                "Tu comentario desaparece para todos. No se puede deshacer.",
            ),
            (
                false,
                "El comentario de Ana desaparece para todos. No se puede deshacer.",
            ),
        ] {
            let html = dialog(comment(own), |_| {});
            assert_eq!(nesting_violations(&html), Vec::<String>::new());
            let said = text(&html);
            assert!(said.contains("¿Eliminar el comentario?"), "{said}");
            assert!(said.contains(expected), "{expected}: {said}");
            assert!(!said.contains("publicación"), "{said}");
        }
    }

    /// A comment with `replies`, of which one is not on screen; or, with
    /// none, a reply; theirs or not.
    fn with_replies(own: bool, replies: Option<i64>) -> Target {
        let mut item = comment(own);
        if let Target::Comment { comment, .. } = &mut item {
            match replies {
                Some(count) => {
                    let one = comment.clone();
                    comment.replies.rows = (1..count).map(|_| one.clone()).collect();
                    comment.replies.more = 1;
                }
                None => comment.parent = Some(Uuid::from_u128(70)),
            }
        }
        item
    }

    /// Deleting a comment says how many replies go with it; and a reply is
    /// called what it is.
    #[test]
    fn it_says_how_many_replies_go_and_what_a_reply_is() {
        for (item, title, expected) in [
            (
                with_replies(true, Some(1)),
                "¿Eliminar el comentario?",
                "Tu comentario desaparece para todos, con 1 respuesta. No se puede deshacer.",
            ),
            (
                with_replies(false, Some(3)),
                "¿Eliminar el comentario?",
                "El comentario de Ana desaparece para todos, con 3 respuestas. \
                 No se puede deshacer.",
            ),
            (
                with_replies(true, None),
                "¿Eliminar la respuesta?",
                "Tu respuesta desaparece para todos. No se puede deshacer.",
            ),
            (
                with_replies(false, None),
                "¿Eliminar la respuesta?",
                "La respuesta de Ana desaparece para todos. No se puede deshacer.",
            ),
        ] {
            let html = dialog(item, |_| {});
            let said = text(&html);
            assert!(said.contains(title), "{title}: {said}");
            assert!(said.contains(expected), "{expected}: {said}");
        }
        for (answer, said) in [
            (Ok(()), "Respuesta eliminada."),
            (
                Err(ServerFnError::new("El comentario no existe.")),
                "La respuesta ya había sido eliminada.",
            ),
        ] {
            let html = dialog(with_replies(true, None), |ui| {
                ui.answered(answer);
                assert_eq!(ui.refresh.get_untracked(), 1);
                assert_eq!(ui.take_gone(), [Uuid::from_u128(0)], "known to be gone");
            });
            assert!(text(&html).contains(said), "{said}: {html}");
        }
        let html = Owner::new().with(|| {
            let ui = DeleteUi::new(RwSignal::new(0));
            view! { {actions_menu(&with_replies(true, None), ui, EditUi::new(ui))} }.to_html()
        });
        let button = open_tags(&html, r#"aria-haspopup="menu""#)[0];
        let label = attr(button, "aria-label");
        assert_eq!(label, Some("Más acciones de la respuesta de Ana"));
    }

    /// The menu of a comment, as each viewer finds it.
    #[test]
    fn the_menu_of_a_comment_is_only_for_who_may_do_something() {
        for (own, moderates, sees) in [
            (true, false, true),
            (false, true, true),
            (false, false, false),
        ] {
            let html = Owner::new().with(|| {
                let mut ui = DeleteUi::new(RwSignal::new(0));
                ui.moderates = moderates;
                view! { {actions_menu(&comment(own), ui, EditUi::new(ui))} }.to_html()
            });
            let buttons = open_tags(&html, r#"aria-haspopup="menu""#);
            assert_eq!(buttons.len(), usize::from(sees), "{html}");
            for button in buttons {
                assert_eq!(
                    attr(button, "aria-label"),
                    Some("Más acciones del comentario de Ana")
                );
                assert_eq!(attr(button, "id"), Some(&*comment(own).menu_button_id()));
            }
        }
    }

    /// The button of the menu: three dots in a row, dark, lit while it is
    /// open; as big as a finger on a phone, that of a comment smaller on a
    /// desktop.
    #[test]
    fn the_button_of_the_menu_is_as_the_design_draws_it() {
        for (item, desktop) in [
            (Target::from(post("post", true, 0, 0)), "sm:size-10"),
            (comment(true), "sm:size-8"),
        ] {
            let html = Owner::new().with(|| {
                let ui = DeleteUi::new(RwSignal::new(0));
                view! { {actions_menu(&item, ui, EditUi::new(ui))} }.to_html()
            });
            assert!(html.contains(r#"data-icon="ellipsis""#), "{html}");
            let button = open_tags(&html, r#"aria-haspopup="menu""#)[0];
            for class in [
                "size-11",
                desktop,
                "text-ink",
                "hover:bg-surface-muted",
                "aria-expanded:bg-surface-muted",
            ] {
                assert!(has_class(button, class), "{class}: {button}");
            }
        }
    }

    /// On a phone the answers are equal, as big as a finger and take the
    /// whole width; on a desktop, as the kit has them.
    #[test]
    fn the_answers_of_the_dialog_take_the_width_of_a_phone() {
        let html = dialog(post("post", true, 0, 0), |_| {});
        let panel = open_tags(&html, r#"role="alertdialog""#)[0];
        assert!(has_class(panel, "max-w-md"), "the compact one: {panel}");
        let footer = html.find("<footer").expect("the answers");
        let answers = open_tags(&html[footer..], "<button");
        assert_eq!(answers.len(), 2, "{html}");
        for answer in answers {
            for class in ["h-10", "max-sm:h-11", "flex-1", "sm:flex-none"] {
                assert!(has_class(answer, class), "{class}: {answer}");
            }
        }
    }

    /// On a phone, 16 px at each side of its three parts, as the design draws
    /// it; on a desktop, as the kit has them.
    #[test]
    fn the_dialog_has_the_sides_of_the_design_on_a_phone() {
        let html = dialog(post("post", true, 0, 0), |_| {});
        let sides = open_tags(&html, "max-sm:")[0];
        for part in ["_header", "_footer", "_#publicacion-eliminar-body"] {
            let class = format!("max-sm:[&amp;{part}]:px-4");
            assert!(has_class(sides, &class), "{class}: {sides}");
        }
        for part in ["<header", "<footer", r#"id="publicacion-eliminar-body""#] {
            assert!(html.find(sides) < html.find(part), "{part}: {html}");
        }
    }

    /// Once a comment is gone, the button of the comments of its
    /// publication takes the focus, when the card is back.
    #[test]
    fn a_comment_deleted_or_already_gone_leaves_the_page() {
        for (answer, said) in [
            (Ok(()), "Comentario eliminado."),
            (
                Err(ServerFnError::new("El comentario no existe.")),
                "El comentario ya había sido eliminado.",
            ),
        ] {
            Owner::new().with(|| {
                let refresh = RwSignal::new(0);
                let ui = DeleteUi::new(refresh);
                let post = Uuid::from_u128(7);
                ui.ask(comment(false));
                assert_eq!(ui.focused(&[post]), None);
                ui.answered(answer);
                assert_eq!(refresh.get_untracked(), 1, "{said}");
                let html = view! { <DeleteDialog ui/> }.to_html();
                assert!(!html.contains(r#"role="alertdialog""#), "{html}");
                assert!(text(&html).contains(said), "{said}: {html}");
                // From the button of its menu, which leaves with it.
                let menu = Held {
                    id: Some(comment(false).menu_button_id()),
                    within: vec![card_id(post)],
                    selected: None,
                };
                let focus = ui.settled(&[post], &[post], Some(menu));
                assert_eq!(focus, Some(Focus::Goes(comments_button_id(post))));
                assert_eq!(ui.focused(&[post]), None, "only once");
            });
        }
        // Any other answer stays in the dialog, that of a publication too.
        for why in [
            "No tenés permisos para esta acción.",
            "La publicación no existe.",
        ] {
            let html = dialog(comment(false), |ui| {
                ui.answered(Err(ServerFnError::new(why)));
                assert_eq!(ui.refresh.get_untracked(), 0);
            });
            assert!(html.contains(r#"role="alertdialog""#), "{html}");
            assert!(text(&html).contains(why), "{html}");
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

    /// The labels of the menu of `item`, in order.
    fn labels(item: &Target, moderates: bool) -> Vec<String> {
        let items = actions(item, moderates).into_iter();
        items.map(|item| item.label).collect()
    }

    #[test]
    fn the_menu_offers_only_what_the_viewer_may_do() {
        for (kind, pinned, pin, icon) in [
            ("post", false, "Fijar en el Muro", "pin"),
            ("post", true, "Desfijar del Muro", "pin-off"),
            ("news", false, "Fijar en Noticias", "pin"),
            ("news", true, "Desfijar de Noticias", "pin-off"),
        ] {
            // `editable`: theirs, while they may publish or comment.
            for (own, editable, moderates, expected) in [
                (true, true, false, vec!["Editar", "Eliminar"]),
                (true, false, false, vec!["Eliminar"]),
                (true, true, true, vec![pin, "Editar", "Eliminar"]),
                (true, false, true, vec![pin, "Eliminar"]),
                // Also the post of a recognition, which is nobody's own.
                (false, false, true, vec![pin, "Eliminar"]),
                (false, false, false, vec![]),
            ] {
                let mut post = post(kind, own, 0, 0);
                (post.editable, post.pinned) = (editable, pinned);
                let item = Target::from(post);
                assert_eq!(
                    labels(&item, moderates),
                    expected,
                    "{pin}: own {own}, {editable}, moderates {moderates}"
                );
                if moderates {
                    let first = actions(&item, moderates).remove(0);
                    assert_eq!(first.icon.map(IconName::slug), Some(icon), "{pin}");
                }
            }
        }
    }

    /// A comment is not pinned, whoever moderates.
    #[test]
    fn the_menu_of_a_comment_offers_only_what_the_viewer_may_do() {
        for (own, editable, moderates, expected) in [
            (true, true, false, vec!["Editar", "Eliminar"]),
            (true, false, false, vec!["Eliminar"]),
            (true, true, true, vec!["Editar", "Eliminar"]),
            (false, false, true, vec!["Eliminar"]),
            (false, false, false, vec![]),
        ] {
            let mut item = comment(own);
            if let Target::Comment { comment, .. } = &mut item {
                comment.editable = editable;
            }
            assert_eq!(
                labels(&item, moderates),
                expected,
                "own {own}, {editable}, moderates {moderates}"
            );
        }
    }

    /// Pinned or unpinned, the feed is read again, it is said, and the button
    /// of the menu takes the focus once the card is back, wherever it is.
    #[test]
    fn a_pinned_publication_moves_and_keeps_the_focus() {
        for (pinned, said) in [
            (true, "Publicación fijada: queda primera entre las fijadas."),
            (false, "La publicación ya no está fijada."),
        ] {
            Owner::new().with(|| {
                let refresh = RwSignal::new(0);
                let ui = DeleteUi::new(refresh);
                let item = Target::from(post("post", false, 0, 0));
                ui.pin_answered(&item, pinned, Ok(()));
                assert_eq!(refresh.get_untracked(), 1, "{said}");
                let html = view! { <DeleteDialog ui/> }.to_html();
                assert!(text(&html).contains(said), "{said}: {html}");
                let focused = ui.focused(&[Uuid::from_u128(8), item.id()]);
                assert_eq!(focused, Some(item.menu_button_id()));
                assert_eq!(ui.focused(&[item.id()]), None, "only once");
            });
        }
    }

    /// Unpinned, it goes back to its place, which may not be loaded: the card
    /// next to it takes the focus, or the title without any, and its own
    /// nothing when it comes later.
    #[test]
    fn one_that_went_below_what_is_loaded_leaves_the_focus() {
        Owner::new().with(|| {
            let ui = DeleteUi::new(RwSignal::new(0));
            let item = Target::from(post("post", false, 0, 0));
            let other = Uuid::from_u128(8);
            for (left, expected) in [(vec![other], card_id(other)), (vec![], TITLE_ID.into())] {
                ui.pin_answered(&item, false, Ok(()));
                assert_eq!(ui.focused(&left), Some(expected));
                assert_eq!(ui.focused(&[item.id()]), None);
            }
        });
    }

    #[test]
    fn a_publication_that_was_not_pinned_says_why() {
        for (answer, goes, said) in [
            (
                "La publicación no existe.",
                true,
                "La publicación ya había sido eliminada.",
            ),
            (
                "No tenés permisos para esta acción.",
                false,
                "No tenés permisos para esta acción.",
            ),
        ] {
            Owner::new().with(|| {
                let refresh = RwSignal::new(0);
                let ui = DeleteUi::new(refresh);
                let item = Target::from(post("post", false, 0, 0));
                let answer = Err(ServerFnError::new(answer));
                ui.pin_answered(&item, true, answer);
                assert_eq!(refresh.get_untracked(), i64::from(goes), "{said}");
                // Gone, there is no card that takes it.
                let title = goes.then_some(TITLE_ID);
                assert_eq!(ui.focused(&[]).as_deref(), title, "{said}");
                let html = view! { <DeleteDialog ui/> }.to_html();
                assert!(text(&html).contains(said), "{said}: {html}");
            });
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
                ui.answered(answer);
                assert_eq!(refresh.get_untracked(), i64::from(goes), "{said}");
                let title = goes.then_some(TITLE_ID);
                assert_eq!(ui.focused(&[]).as_deref(), title, "{said}");
                let html = view! { <DeleteDialog ui/> }.to_html();
                assert_eq!(html.contains(r#"role="alertdialog""#), !goes, "{html}");
                assert!(text(&html).contains(said), "{said}: {html}");
            });
        }
    }

    /// Without a connection, the dialog and the message of a pin say it in
    /// Spanish.
    #[test]
    fn without_a_connection_it_is_said_in_spanish() {
        let unreached = || ServerFnError::Request("TypeError: Failed to fetch".into());
        let item = post("post", true, 0, 0);
        for html in [
            dialog(item.clone(), |ui| ui.answered(Err(unreached()))),
            dialog(item.clone(), |ui| {
                ui.close();
                ui.pin_answered(&item.clone().into(), true, Err(unreached()));
            }),
        ] {
            let said = text(&html);
            assert!(
                said.contains("No pudimos conectarnos. Revisá tu conexión y volvé a intentar."),
                "{said}"
            );
            assert!(!said.contains("fetch"), "{said}");
        }
    }

    /// Deleted, the card that was below its own takes the focus, or else the
    /// one above; with none left, the title. What had it in its card left
    /// with it; anywhere else, the reader stays there.
    #[test]
    fn the_card_next_to_the_one_deleted_takes_the_focus() {
        let ids = |all: &[u128]| -> Vec<Uuid> { all.iter().map(|n| Uuid::from_u128(*n)).collect() };
        for (before, after, next) in [
            (vec![9, 7, 5], vec![9, 5], Some(5)),
            (vec![9, 7], vec![9], Some(9)),
            // Others left with it, and others came.
            (vec![9, 8, 7, 6, 5], vec![10, 9, 5], Some(5)),
            (vec![9, 8, 7, 6], vec![10, 9], Some(9)),
            // None of those on screen is left.
            (vec![7], vec![11, 10], Some(11)),
            (vec![7], vec![], None),
        ] {
            Owner::new().with(|| {
                let ui = DeleteUi::new(RwSignal::new(0));
                let next = next.map_or(TITLE_ID.to_owned(), |n| card_id(Uuid::from_u128(n)));
                let (before, after) = (ids(&before), ids(&after));
                let held = |post: u128| Held {
                    id: Some("comentar".into()),
                    within: vec![card_id(Uuid::from_u128(post))],
                    selected: None,
                };
                for (had, expected) in [
                    (None, Focus::Goes(next.clone())),
                    (Some(held(7)), Focus::Goes(next)),
                    (Some(held(9)), Focus::Stays(held(9))),
                ] {
                    ui.ask(post("post", true, 0, 0));
                    ui.answered(Ok(()));
                    let focus = ui.settled(&before, &after, had);
                    assert_eq!(focus, Some(expected), "{before:?} {after:?}");
                }
            });
        }
    }

    /// «Reintentar»: what was acted on takes the focus, though its card was
    /// back already; once the feed was read, or with nothing acted on, the
    /// card in sight.
    #[test]
    fn asked_again_the_feed_gives_the_focus_to_what_was_acted_on() {
        Owner::new().with(|| {
            let ui = DeleteUi::new(RwSignal::new(0));
            let (acted, seen) = (Uuid::from_u128(7), Uuid::from_u128(8));
            let cards = [acted, seen];
            ui.awaits_in(acted, "boton".into(), None);
            for _ in 0..2 {
                assert_eq!(ui.focused(&cards).as_deref(), Some("boton"));
                ui.awaits_again(Some(seen), "reintentar");
            }
            // Without luck, its button stays, with the focus.
            let button = Held {
                id: Some("reintentar".into()),
                within: Vec::new(),
                selected: None,
            };
            ui.awaits_no_more("reintentar");
            let focus = ui.settled(&cards, &cards, Some(button.clone()));
            assert_eq!(focus, Some(Focus::Stays(button.clone())));
            ui.awaits_again(Some(seen), "reintentar");
            let focus = ui.settled(&cards, &cards, Some(button));
            assert_eq!(focus, Some(Focus::Goes("boton".into())));

            ui.take_gone();
            ui.awaits_again(Some(seen), "reintentar");
            assert_eq!(ui.focused(&cards), Some(card_id(seen)));
            ui.awaits_again(None, "reintentar");
            assert_eq!(ui.focused(&cards), None);
        });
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

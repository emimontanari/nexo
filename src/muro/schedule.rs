//! «Programadas» (T12 of `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/05-programar.html`): what the viewer scheduled
//! and did not come out yet, with its editor in the place of its text and the
//! dialog that asks before cancelling it.
//!
//! It is a page of its own ([`ScheduledPage`], [`HREF`]), which holds
//! [`ScheduledUi`]: the list as it was last read, what is being edited and
//! what is being cancelled. One request goes at a time, and each brings the
//! whole list ([`crate::comms::edit_scheduled`]), so none leaves it as it was
//! before another one. One that came out meanwhile leaves the list, and it is
//! said; one that did not, because its author may not publish any more, stays
//! in it, marked.

use chrono::NaiveDateTime;
use leptos::prelude::*;
use leptos::web_sys;
use uuid::Uuid;

use super::composer::AudienceButton;
use super::feed::PostAudience;
use super::focus::{after_drawn, arrive, focus, focus_back};
use super::page::{load_error, offered_to, Offered};
use super::poll_form::{PollDraft, PollFields};
use super::refusal::{refused, why};
use super::schedule_form::{field, said, When, WhenFields};
use super::target::POST_ALREADY_GONE;
use crate::comms::{
    cancel_scheduled, edit_scheduled, same_text, scheduled_posts, NewPoll, Scheduled,
    ScheduledPost, CAME_OUT, CLOSES_BEFORE, NOT_FOUND, TIME_MISSING, TIME_PAST, WITHHELD,
};
use crate::permissions::{held, Permission};
use crate::segments::audience::{Audience, AudienceAxis};
use crate::segments::audience_picker::{
    summary, AudienceDialog, Picker, Reach, ReachedDialog, MURO_BUTTON_ID,
};
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Dialog, DialogFooter, EmptyState, Icon,
    IconName, Skeleton, SkeletonKind, ToastRegion, Toasts,
};

/// Where it is.
pub(super) const HREF: &str = "/panel/muro/programadas";
/// Where the wall is.
const WALL_HREF: &str = "/panel/muro";

/// The longest text, as the composer has it.
const MAX_BODY: usize = 2000;

/// Id of its title, which takes the focus on arriving, and when nothing else
/// is left to.
const TITLE_ID: &str = "programadas-titulo";
/// That of the text of the editor (there is one at a time), and what those of
/// its date start with.
const TEXT_ID: &str = "programada-editar-texto";
const WHEN_ID: &str = "programada-editar";

/// The request on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    Saving,
    Cancelling,
}

/// The publications of the viewer that did not come out, and what is being
/// done with them.
#[derive(Clone, Copy)]
struct ScheduledUi {
    /// As they were last read; none: they were not yet.
    listed: RwSignal<Option<Scheduled>>,
    doing: RwSignal<Option<Doing>>,
    /// Whether any is on its way. What a card reads is of the page: the card
    /// may be gone while it still does.
    busy: Signal<bool>,

    /// The one being edited, as it was when its editor opened, and what is
    /// written of it.
    editing: RwSignal<Option<ScheduledPost>>,
    body: RwSignal<String>,
    when: When,
    poll: PollDraft,
    /// Its audience, and the one being chosen in the dialog.
    audience: Picker,
    choosing: Picker,
    choosing_open: RwSignal<bool>,
    /// The audience whose people are asked for.
    reached: RwSignal<Option<Audience>>,
    /// Why it was not saved.
    failed: RwSignal<Option<String>>,
    /// Whether it is being saved, and whether it cannot be now.
    saving: Signal<bool>,
    blocked: Signal<bool>,

    /// The one the open dialog asks about, and why it was not cancelled.
    asking: RwSignal<Option<ScheduledPost>>,
    kept: RwSignal<Option<String>>,
    /// What happened.
    toasts: Toasts,
}

impl ScheduledUi {
    /// Nothing read.
    fn new() -> Self {
        let doing = RwSignal::new(None);
        let saving = Signal::derive(move || doing.get() == Some(Doing::Saving));
        // Until the page says how many are in the company.
        let nobody = || Picker::new(Err(String::new()));
        let ui = Self {
            listed: RwSignal::new(None),
            doing,
            busy: Signal::derive(move || doing.get().is_some()),
            editing: RwSignal::new(None),
            body: RwSignal::new(String::new()),
            when: When::new(WHEN_ID, saving),
            poll: PollDraft::of_editor(saving),
            audience: nobody(),
            choosing: nobody(),
            choosing_open: RwSignal::new(false),
            reached: RwSignal::new(None),
            failed: RwSignal::new(None),
            saving,
            blocked: saving,
            asking: RwSignal::new(None),
            kept: RwSignal::new(None),
            toasts: Toasts::new(),
        };
        ui.choosing.watch();
        Self {
            blocked: Signal::derive(move || doing.get().is_some() || !ui.ready()),
            ..ui
        }
    }

    fn ids(self) -> Vec<Uuid> {
        let ids = |of: &Scheduled| of.rows.iter().map(|row| row.id).collect();
        self.listed
            .with(|all| all.as_ref().map_or_else(Vec::new, ids))
    }

    /// What time it was in the company when they were read.
    fn now(self) -> NaiveDateTime {
        let now = |listed: &Option<Scheduled>| listed.as_ref().map(|of| of.now);
        self.listed.with(now).unwrap_or_default()
    }

    fn row(self, id: Uuid) -> Option<ScheduledPost> {
        let row = |of: &Scheduled| of.rows.iter().find(|row| row.id == id).cloned();
        self.listed.with(|all| all.as_ref().and_then(row))
    }

    /// Takes the list as it is now. What was being edited may not be in it: it
    /// came out, or was cancelled in another tab.
    fn take(self, listed: Scheduled) {
        let there = |id: Uuid| listed.rows.iter().any(|row| row.id == id);
        let edited = self
            .editing
            .with_untracked(|of| of.as_ref().map(|of| of.id));
        if edited.is_some_and(|id| !there(id)) {
            self.editing.set(None);
            self.say("La publicación que editabas ya no está programada.");
        }
        self.listed.set(Some(listed));
    }

    fn say(self, message: &str) {
        self.toasts.push(message, None);
    }

    /// The answer to what was on its way came; false when the page is gone.
    fn is_done(self) -> bool {
        self.doing.try_set(None).is_none()
    }

    /// Whether whom it is for is not what `post` says.
    fn is_for_others(self, post: &ScheduledPost) -> bool {
        self.audience.audience().as_ref() != Some(&post.audience)
    }

    /// Whether what is written is not what it said.
    fn changed(self) -> bool {
        self.editing.with(|post| {
            post.as_ref().is_some_and(|post| {
                !same_text(&self.body.read(), &post.body)
                    || self.when.is_other(post.at)
                    || self.is_for_others(post)
                    || self.asks_other(post)
            })
        })
    }

    fn asks_other(self, post: &ScheduledPost) -> bool {
        let is_other = |poll: &NewPoll| self.poll.is_other(poll);
        post.poll.as_ref().is_some_and(is_other)
    }

    /// What its poll lacks to be saved.
    fn missing(self) -> Option<&'static str> {
        let closes = |at| self.poll.closes_by(at).then_some(CLOSES_BEFORE);
        let missing = self.poll.missing();
        missing.or_else(|| self.when.at().ok().and_then(closes))
    }

    /// Whether there is something to save, and nothing required left blank; a
    /// date that cannot be used is said once it is saved, as the design has it.
    fn ready(self) -> bool {
        let blank = self.body.read().trim().is_empty() && !self.poll.is_open();
        !blank && self.missing().is_none() && self.changed()
    }

    /// «Editar»: opens the editor of `post` with the focus in its text; that
    /// of the open one, if it has something not saved: nothing written is
    /// discarded without «Descartar cambios».
    fn edit(self, post: ScheduledPost) {
        if self.doing.get_untracked().is_some() {
            return;
        }
        if !untrack(move || self.changed()) {
            self.open(post);
        }
        after_drawn(TEXT_ID);
    }

    fn open(self, post: ScheduledPost) {
        let now = untrack(move || self.now());
        self.body.set(post.body.clone());
        self.when.load(Some(post.at), now);
        match &post.poll {
            Some(poll) => self.poll.load(poll.clone(), now.date()),
            None => self.poll.reset(),
        }
        let values = match &post.audience {
            Audience::Everyone => None,
            Audience::Segments(values) => Some(values.clone()),
        };
        self.audience.segmented.set(values.is_some());
        self.audience.chosen.set(values.unwrap_or_default());
        self.failed.set(None);
        self.editing.set(Some(post));
    }

    /// «Descartar cambios»: the focus goes back to «Editar».
    fn discard(self) {
        if self.saving.get_untracked() {
            return;
        }
        if let Some(post) = self.editing.get_untracked() {
            self.editing.set(None);
            after_drawn(edit_id(post.id));
        }
    }

    /// What saving sends: the text, whom it is for and its poll when they
    /// change, and when it comes out; or why that cannot be.
    fn change(self, post: &ScheduledPost) -> Result<Change, &'static str> {
        let at = self.when.at()?;
        Ok(Change {
            body: self.body.get(),
            audience: self.is_for_others(post).then(|| self.audience.field()),
            publish_at: field(at),
            poll: self.asks_other(post).then(|| self.poll.field()),
        })
    }

    /// «Guardar cambios».
    fn save(self) {
        let Some(post) = self.editing.get_untracked() else {
            return;
        };
        if self.blocked.get_untracked() {
            return;
        }
        let id = post.id;
        let change = match untrack(move || self.change(&post)) {
            Ok(change) => change,
            Err(why) => {
                self.when.refuse(why);
                return after_drawn(self.when.day_id());
            }
        };
        self.doing.set(Some(Doing::Saving));
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            let Change {
                body,
                audience,
                publish_at,
                poll,
            } = change;
            let answer = edit_scheduled(id.to_string(), body, audience, publish_at, poll).await;
            if self.is_done() {
                self.saved(answer).give();
            }
        });
    }

    /// Takes the answer to saving the one being edited.
    fn saved(self, answer: Result<Scheduled, ServerFnError>) -> Next {
        let Some(post) = self.editing.get_untracked() else {
            return Next::Stays;
        };
        let err = match answer {
            Ok(listed) => {
                self.editing.set(None);
                self.take(listed);
                self.say("Cambios guardados.");
                return Next::Back(edit_id(post.id));
            }
            Err(err) => err,
        };
        if let Some(next) = self.left(post.id, &err) {
            self.editing.set(None);
            return next;
        }
        match refused(&err).as_deref() {
            // Its time passed since the page was read.
            Some(why @ (TIME_PAST | TIME_MISSING)) => {
                self.when.refuse(why);
                Next::To(self.when.day_id())
            }
            _ => {
                self.failed.set(Some(why(&err)));
                Next::To(TEXT_ID.to_owned())
            }
        }
    }

    /// When `err`, an answer about `post`, says that it came out or that it is
    /// not there: it leaves the list, and it is said.
    fn left(self, post: Uuid, err: &ServerFnError) -> Option<Next> {
        let said = match refused(err).as_deref() {
            Some(CAME_OUT) => CAME_OUT,
            Some(NOT_FOUND) => POST_ALREADY_GONE,
            _ => return None,
        };
        let next = self.beside(post);
        self.listed.update(|listed| {
            if let Some(listed) = listed {
                listed.rows.retain(|row| row.id != post);
            }
        });
        self.say(said);
        Some(Next::Back(next))
    }

    /// Id of what takes the focus of `post` once it leaves the list: the card
    /// below it, or else the one above; the title without any.
    fn beside(self, post: Uuid) -> String {
        let ids = untrack(move || self.ids());
        let at = ids.iter().position(|id| *id == post).unwrap_or(ids.len());
        let above = at.checked_sub(1).and_then(|above| ids.get(above));
        let card = ids.get(at + 1).or(above);
        card.map_or_else(|| TITLE_ID.to_owned(), |id| card_id(*id))
    }

    /// «Cancelar publicación» of its card: the dialog asks first.
    fn ask(self, post: ScheduledPost) {
        if self.doing.get_untracked().is_none() {
            self.kept.set(None);
            self.asking.set(Some(post));
        }
    }

    /// «Volver».
    fn keep(self) {
        if self.doing.get_untracked() != Some(Doing::Cancelling) {
            self.asking.set(None);
        }
    }

    /// «Cancelar publicación» of the dialog.
    fn cancel(self) {
        let Some(post) = self.asking.get_untracked() else {
            return;
        };
        if self.doing.get_untracked().is_some() {
            return;
        }
        self.doing.set(Some(Doing::Cancelling));
        self.kept.set(None);
        leptos::task::spawn_local(async move {
            let answer = cancel_scheduled(post.id.to_string()).await;
            if self.is_done() {
                self.cancelled(answer).give();
            }
        });
    }

    /// Takes the answer to cancelling the one the dialog asks about.
    fn cancelled(self, answer: Result<Scheduled, ServerFnError>) -> Next {
        let Some(post) = self.asking.get_untracked() else {
            return Next::Stays;
        };
        match answer {
            Ok(listed) => {
                let next = self.beside(post.id);
                self.asking.set(None);
                self.say("Publicación cancelada.");
                self.take(listed);
                Next::Back(next)
            }
            Err(err) => match self.left(post.id, &err) {
                Some(next) => {
                    self.asking.set(None);
                    next
                }
                None => {
                    self.kept.set(Some(why(&err)));
                    Next::Stays
                }
            },
        }
    }
}

/// What an edit sends ([`edit_scheduled`]).
#[derive(Debug, PartialEq, Eq)]
struct Change {
    body: String,
    audience: Option<String>,
    publish_at: String,
    poll: Option<String>,
}

/// What takes the focus once an answer is on the page.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    /// The element of this id, unless the reader went somewhere else.
    Back(String),
    /// The element of this id: what was refused is there.
    To(String),
    /// Whatever has it.
    Stays,
}

impl Next {
    fn give(self) {
        request_animation_frame(move || match self {
            Next::Back(id) => focus_back(&id),
            Next::To(id) => focus(&id),
            Next::Stays => {}
        });
    }
}

/// Id of the card of one of them, which may take the focus.
fn card_id(post: Uuid) -> String {
    format!("programada-{post}")
}

/// Id of its «Editar».
fn edit_id(post: Uuid) -> String {
    format!("programada-{post}-editar")
}

/// One of them: when it comes out and whom it is for; its text and what may
/// be done with it, or its editor.
#[component]
fn ScheduledCard(
    ui: ScheduledUi,
    id: Uuid,
    posts: bool,
    axes: Vec<AudienceAxis>,
    zone: String,
) -> impl IntoView {
    // Not in the arena of the card, which may leave the list with it.
    let post = ArcMemo::new(move |_| ui.row(id));
    let edited = ArcMemo::new(move |_| {
        let it = |of: &Option<ScheduledPost>| of.as_ref().is_some_and(|of| of.id == id);
        ui.editing.with(it)
    });
    let time_id = format!("{}-hora", card_id(id));
    let titled = time_id.clone();
    let head = post.clone();
    view! {
        <article
            id=card_id(id)
            data-programada=id.to_string()
            // It takes the focus when what had it is gone.
            tabindex="-1"
            aria-labelledby=titled
            class="mt-4 rounded-card border border-line bg-surface p-4 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
        >
            {move || head.get().map(|post| view! {
                <div class="flex items-start gap-3">
                    <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-canvas text-ink">
                        <Icon name=IconName::CalendarClock/>
                    </span>
                    <div class="min-w-0">
                        <h2
                            id=time_id.clone()
                            class="text-base font-semibold text-ink first-letter:uppercase"
                        >
                            {said(post.at, ui.now())}
                        </h2>
                        <PostAudience text=post.label.text()/>
                    </div>
                </div>
            })}
            {move || if edited.get() {
                view! { <ScheduledEditor ui axes=axes.clone() zone=zone.clone()/> }.into_any()
            } else {
                post.get().map(|post| view! { <Pending ui post posts/> }).into_any()
            }}
        </article>
    }
}

/// What one says, and its actions, which say which one they are of.
#[component]
fn Pending(ui: ScheduledUi, post: ScheduledPost, posts: bool) -> impl IntoView {
    let id = post.id;
    let time_id = format!("{}-hora", card_id(id));
    let (edits, cancels) = (post.clone(), post.clone());
    let question = post.poll.map(|poll| poll.question);
    view! {
        {post.withheld.then(|| view! {
            <p class="mt-4 flex items-start gap-2 rounded-control bg-warning-subtle px-3 py-2 text-sm font-semibold text-warning-fg">
                <Icon name=IconName::CircleAlert size=16 class="mt-0.5 shrink-0"/>
                {WITHHELD}
            </p>
        })}
        // Only one with a poll may have none.
        {(!post.body.is_empty()).then(|| view! {
            <p class="mt-4 text-base whitespace-pre-line text-ink [overflow-wrap:anywhere]">
                {post.body}
            </p>
        })}
        {question.map(|question| view! {
            <p class="mt-2 text-sm text-ink-muted [overflow-wrap:anywhere]">
                {format!("Encuesta: {question}")}
            </p>
        })}
        // On a phone, equal and as big as a finger.
        <div class="mt-4 flex flex-wrap gap-2 border-t border-line pt-3">
            {(posts && !post.withheld).then(|| view! {
                <Button
                    variant=ButtonVariant::Outline
                    icon=IconName::Pencil
                    disabled=ui.busy
                    class="flex-1 max-sm:h-11 sm:flex-none"
                    attr:id=edit_id(id)
                    attr:aria-describedby=time_id.clone()
                    on:click=move |_| ui.edit(edits.clone())
                >
                    "Editar"
                </Button>
            })}
            <Button
                variant=ButtonVariant::Text
                disabled=ui.busy
                class="flex-1 text-danger-fg! max-sm:h-11 sm:flex-none"
                attr:aria-describedby=time_id.clone()
                on:click=move |_| ui.ask(cancels.clone())
            >
                "Cancelar publicación"
            </Button>
        </div>
    }
}

/// The editor of the one being edited, in the place of its text: the text, its
/// poll, whom it is for and when it comes out. Escape discards.
#[component]
fn ScheduledEditor(ui: ScheduledUi, axes: Vec<AudienceAxis>, zone: String) -> impl IntoView {
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            ui.discard();
        }
    };
    let has_poll = untrack(move || ui.poll.is_open());
    let of_poll = zone.clone();
    // As it is written, or as it was chosen since. Not in the arena of the
    // card, as [`ScheduledCard`].
    let audience = ArcMemo::new(move |_| {
        let unchanged = |post: &Option<ScheduledPost>| {
            let same = post.as_ref().filter(|post| !ui.is_for_others(post));
            same.map(|post| post.label.text())
        };
        let chosen = || summary(ui.audience.audience().as_ref(), &axes);
        ui.editing.with(unchanged).unwrap_or_else(chosen)
    });
    view! {
        <form
            data-programada="editor"
            // What cannot be saved is said here, not by the browser.
            novalidate
            class="mt-4 flex flex-col gap-3"
            on:submit=move |ev| {
                ev.prevent_default();
                ui.save();
            }
            on:keydown=on_keydown
        >
            <EditedText ui/>
            {has_poll.then(|| view! { <EditedPoll ui zone=of_poll/> })}
            <div role="group" aria-label="Audiencia" class="flex flex-col items-start gap-1.5">
                <span class="text-sm font-medium text-ink">"Audiencia"</span>
                <AudienceButton
                    // The one its dialog leaves the focus to.
                    id=MURO_BUTTON_ID
                    said=audience
                    disabled=ui.saving
                    on_press=move |()| {
                        ui.choosing.copy_from(ui.audience);
                        ui.choosing_open.set(true);
                    }
                />
            </div>
            <WhenFields when=ui.when zone/>
            <EditorFoot ui/>
        </form>
    }
}

/// Its text, which grows with what is written, and how long it is.
#[component]
fn EditedText(ui: ScheduledUi) -> impl IntoView {
    let count_id = format!("{TEXT_ID}-cuenta");
    view! {
        <div class="flex flex-col gap-1.5">
            <label for=TEXT_ID class="text-sm font-medium text-ink">
                "Texto de la publicación"
            </label>
            <textarea
                id=TEXT_ID
                rows="2"
                maxlength=MAX_BODY
                bind:value=ui.body
                disabled=ui.saving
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
    }
}

/// Its poll, with the fields of the composer, and what it lacks.
#[component]
fn EditedPoll(ui: ScheduledUi, zone: String) -> impl IntoView {
    view! {
        <div
            role="group"
            aria-label="Encuesta"
            class="flex flex-col gap-3 rounded-card bg-surface-muted p-4"
        >
            <PollFields draft=ui.poll zone/>
            <p aria-live="polite" class="text-sm text-ink-muted">
                {move || ui.missing()}
            </p>
        </div>
    }
}

/// Why it was not saved, and the answers, as big as a finger on a phone.
#[component]
fn EditorFoot(ui: ScheduledUi) -> impl IntoView {
    view! {
        {move || ui.failed.get().map(|message| view! {
            <p role="alert" class="text-sm text-danger-fg">{message}</p>
        })}
        <div class="flex flex-wrap items-center gap-2 sm:justify-end">
            <Button
                variant=ButtonVariant::Text
                disabled=ui.saving
                class="flex-1 max-sm:h-11 sm:flex-none"
                on:click=move |_| ui.discard()
            >
                "Descartar cambios"
            </Button>
            <Button
                kind=ButtonType::Submit
                disabled=ui.blocked
                class="flex-1 max-sm:h-11 sm:flex-none"
            >
                "Guardar cambios"
            </Button>
        </div>
    }
}

/// «¿Cancelar la publicación?», with what is lost.
#[component]
fn CancelDialog(ui: ScheduledUi) -> impl IntoView {
    let busy = ui.busy;
    view! {
        // On a phone, the sides of the design: the kit has them wider.
        <div class="contents max-sm:[&_header]:px-4 max-sm:[&_#programada-cancelar-body]:px-4 max-sm:[&_footer]:px-4">
            <Dialog
                open=Signal::derive(move || ui.asking.with(Option::is_some))
                on_close=move |()| ui.keep()
                title=Signal::stored("¿Cancelar la publicación?".to_owned())
                id="programada-cancelar"
                compact=true
            >
                {move || ui.asking.get().map(|post| {
                    let lost = if post.withheld {
                        "No se publicó, y su texto se pierde.".to_owned()
                    } else {
                        let at = said(post.at, ui.now());
                        format!("No se va a publicar el {at} y su texto se pierde.")
                    };
                    view! { <p class="text-ink">{lost}</p> }
                })}
                {move || ui.kept.get().map(|message| view! {
                    <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p>
                })}
                <DialogFooter slot>
                    <Button
                        variant=ButtonVariant::Outline
                        disabled=busy
                        class="flex-1 max-sm:h-11 sm:flex-none"
                        attr:data-autofocus=""
                        on:click=move |_| ui.keep()
                    >
                        "Volver"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        disabled=busy
                        class="flex-1 max-sm:h-11 sm:flex-none"
                        on:click=move |_| ui.cancel()
                    >
                        "Cancelar publicación"
                    </Button>
                </DialogFooter>
            </Dialog>
        </div>
    }
}

/// «Programadas», beside the title of the Muro, and that there are `count`;
/// for who publishes, or still has any.
#[component]
pub(super) fn ScheduledEntry(count: usize, posts: bool) -> impl IntoView {
    let pending = if count == 1 {
        "1 pendiente".to_owned()
    } else {
        format!("{count} pendientes")
    };
    (posts || count > 0).then(|| {
        view! {
            <Button
                variant=ButtonVariant::Text
                icon=IconName::CalendarClock
                href=HREF
                class="max-sm:h-11"
            >
                "Programadas"
                {(count > 0).then(|| view! {
                    <span class="inline-flex h-5 min-w-5 items-center justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold text-on-brand tabular-nums">
                        <span aria-hidden="true">{count}</span>
                        <span class="sr-only">{pending}</span>
                    </span>
                })}
            </Button>
        }
    })
}

/// `/panel/muro/programadas`: the way back to the wall, the title and what
/// the viewer scheduled. Whom one may be for is only read for who publishes:
/// they edit theirs, and anyone cancels them.
#[component]
pub fn ScheduledPage() -> impl IntoView {
    let posts = held().has(Permission::WallPost);
    // Before anything that waits for them, whoever looks.
    let pending = Resource::new(|| (), |_| scheduled_posts());
    let offered = Resource::new(|| (), move |_| offered_to(posts));
    let ui = ScheduledUi::new();
    arrive(TITLE_ID);
    view! {
        <div data-muro="programadas" class="flex justify-center pt-6 pb-10">
            <div class="flex w-full min-w-0 max-w-150 flex-col">
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    icon=IconName::ArrowLeft
                    href=WALL_HREF
                    class="mb-2 -ml-2 self-start max-sm:h-11"
                >
                    "Volver al Muro"
                </Button>
                <h1
                    id=TITLE_ID
                    tabindex="-1"
                    class="text-[2rem] leading-[2.6rem] font-semibold text-ink outline-none"
                >
                    "Programadas"
                </h1>
                <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="mt-4"/> }>
                    {move || Suspend::new(async move {
                        let listed = pending.await;
                        let offered = offered.await;
                        match listed {
                            Ok(listed) => {
                                ui.listed.set(Some(listed));
                                view! { <ScheduledList ui offered/> }.into_any()
                            }
                            Err(err) => load_error(err).into_any(),
                        }
                    })}
                </Transition>
            </div>
        </div>
        <ToastRegion toasts=ui.toasts/>
    }
}

/// What is under the title of «Programadas»: whose they are and on which
/// clock, each of them, and what is said without any. Who may publish, whom
/// a post may be addressed to is in `offered`, edits them.
#[component]
fn ScheduledList(ui: ScheduledUi, offered: Option<Offered>) -> impl IntoView {
    let posts = offered.is_some();
    let (axes, everyone) = offered.unwrap_or((None, Err(String::new())));
    for picker in [ui.audience, ui.choosing] {
        let known = Reach::known(Audience::Everyone, everyone.clone());
        picker.reach.set(known);
    }
    let unavailable = axes.is_none();
    let axes = axes.unwrap_or_default();
    let of_cards = axes.clone();
    let zone = ui
        .listed
        .with_untracked(|of| of.as_ref().map(|of| of.zone.clone()));
    let zone = zone.unwrap_or_default();
    let of_editor = zone.clone();
    view! {
        <p class="mt-1 text-sm text-ink-muted">
            {format!("Solo vos las ves hasta la hora de publicación. {zone}, la de la empresa.")}
        </p>
        {move || ui.ids().is_empty().then(|| view! { <NoneScheduled/> })}
        <For each=move || ui.ids() key=|id| *id let:id>
            <ScheduledCard ui id posts axes=of_cards.clone() zone=of_editor.clone()/>
        </For>
        <AudienceDialog
            saved=ui.audience
            draft=ui.choosing
            open=ui.choosing_open
            axes=axes.clone()
            unavailable
            asked=ui.reached
        />
        <ReachedDialog asked=ui.reached axes/>
        <CancelDialog ui/>
    }
}

/// Without any.
#[component]
fn NoneScheduled() -> impl IntoView {
    view! {
        <div class="mt-4 rounded-card border border-line bg-surface">
            <EmptyState
                icon=IconName::CalendarClock
                title="No tenés publicaciones programadas"
                description="Escribí en el Muro y elegí «Programar» para que se publique en la fecha y hora que quieras."
                class="pb-0"
            />
            <div class="flex justify-center px-6 pt-5 pb-12">
                <Button href=WALL_HREF class="max-sm:h-11">"Ir al Muro"</Button>
            </div>
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{POLL_CLOSING_MISSING, POLL_CLOSING_PAST};
    use crate::muro::schedule_form::FIELD;
    use crate::segments::audience::AudienceLabel;
    use crate::segments::{AxisKey, NamedValue, ValueKey};
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    fn at(there: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(there, FIELD).unwrap()
    }

    fn post(n: u128, body: &str, there: &str) -> ScheduledPost {
        ScheduledPost {
            id: Uuid::from_u128(n),
            body: body.into(),
            label: AudienceLabel::Everyone,
            audience: Audience::Everyone,
            at: at(there),
            withheld: false,
            poll: None,
        }
    }

    fn list(rows: Vec<ScheduledPost>) -> Scheduled {
        Scheduled {
            rows,
            now: at("2026-12-28T11:00"),
            zone: "Hora de Buenos Aires (GMT-3)".into(),
        }
    }

    fn three() -> Scheduled {
        list(vec![
            post(1, "Una", "2026-12-29T09:00"),
            post(2, "Dos", "2026-12-30T09:00"),
            post(3, "Tres", "2027-01-04T08:30"),
        ])
    }

    /// Runs `test` with the page of `listed`.
    fn page(listed: Scheduled, test: impl FnOnce(ScheduledUi)) {
        Owner::new().with(|| {
            let ui = ScheduledUi::new();
            ui.listed.set(Some(listed));
            test(ui);
        });
    }

    fn ventas() -> ValueKey {
        ValueKey {
            axis: AxisKey::Area,
            id: Uuid::from_u128(70),
        }
    }

    /// The page as who may publish has it, with its messages.
    fn html(ui: ScheduledUi) -> String {
        let axes = vec![AudienceAxis {
            key: AxisKey::Area,
            name: "Área".into(),
            values: vec![NamedValue {
                key: ventas(),
                name: "Ventas".into(),
            }],
        }];
        let offered = Some((Some(axes), Ok(54)));
        let html = view! {
            <ScheduledList ui offered/>
            <ToastRegion toasts=ui.toasts/>
        }
        .to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// Whether the button that says `label` is disabled.
    fn disabled(html: &str, label: &str) -> bool {
        let at = html.find(&format!("{label}</button>"));
        let at = at.unwrap_or_else(|| panic!("no {label}: {html}"));
        let start = html[..at].rfind("<button").unwrap();
        open_tags(&html[start..], "<button")[0].contains(" disabled")
    }

    fn left(ui: ScheduledUi) -> Vec<u128> {
        let ids = untrack(move || ui.ids());
        ids.iter().map(Uuid::as_u128).collect()
    }

    fn sends(ui: ScheduledUi) -> Result<Change, &'static str> {
        let post = ui.editing.get_untracked().expect("one is edited");
        untrack(move || ui.change(&post))
    }

    /// In the place of its text: the text, the audience, the date and the hour
    /// it has; it is saved once something changes, and only that is sent
    /// besides the text and the date.
    #[test]
    fn the_editor_starts_from_what_it_says_and_sends_what_changes() {
        page(three(), |ui| {
            ui.open(post(2, "Dos", "2026-12-30T09:00"));
            let open = html(ui);
            assert_eq!(open_tags(&open, r#"data-programada="editor""#).len(), 1);
            for said in [
                "Dos</textarea>",
                ">3 / 2000<",
                "Audiencia: Toda la empresa. Cambiar",
                r#"value="2026-12-30""#,
                r#"value="09:00""#,
                "Descartar cambios</button>",
            ] {
                assert!(open.contains(said), "{said}: {open}");
            }
            assert!(!open.contains("Encuesta"), "{open}");
            let day = open_tags(&open, r#"type="date""#)[0];
            assert_eq!(attr(day, "min"), Some("2026-12-28"), "{day}");
            assert!(disabled(&open, "Guardar cambios"), "{open}");
            let same = Change {
                body: "Dos".into(),
                audience: None,
                publish_at: "2026-12-30T09:00".into(),
                poll: None,
            };
            assert_eq!(sends(ui), Ok(same));

            ui.body.set(" ".into());
            assert!(ui.blocked.get_untracked(), "blank");
            ui.body.set("Dos".into());
            ui.when
                .load(Some(at("2026-12-30T10:30")), at("2026-12-28T11:00"));
            assert!(!ui.blocked.get_untracked());
            ui.audience.segmented.set(true);
            ui.audience.chosen.set(vec![ventas()]);
            let to = Audience::of(vec![ventas()]).to_field();
            let change = sends(ui).unwrap();
            assert_eq!(change.publish_at, "2026-12-30T10:30");
            assert_eq!(change.audience, Some(to));
            assert!(html(ui).contains("Audiencia: Área: Ventas. Cambiar"));
        });
    }

    /// A day that passed may be sent, for the editor to say why it is not
    /// saved, and not the browser; nor does it for a closing date of its poll
    /// that passed, or for what is left blank: each is said, or not sent.
    #[test]
    fn what_cannot_be_saved_is_said_by_the_editor_and_not_by_the_browser() {
        let closes = |at: &str| NewPoll {
            question: "¿Dónde?".into(),
            options: vec!["Terraza".into(), "Bar".into()],
            closes: Some(at.into()),
        };
        let mut asks = post(1, "Una", "2026-12-29T09:00");
        asks.poll = Some(closes("2026-12-30T18:00"));
        page(list(vec![asks.clone()]), |ui| {
            ui.open(asks);
            let now = at("2026-12-28T11:00");
            ui.when.load(Some(at("2026-12-27T09:00")), now);
            let open = html(ui);
            let form = open_tags(&open, r#"data-programada="editor""#)[0];
            assert!(form.contains(" novalidate"), "{form}");
            assert!(!open.contains(" required"), "{open}");
            assert!(!disabled(&open, "Guardar cambios"), "{open}");
            assert_eq!(sends(ui), Err(TIME_PAST));

            for (there, why) in [
                ("2026-12-27T18:00", POLL_CLOSING_PAST),
                ("T18:00", POLL_CLOSING_MISSING),
                ("2026-12-30T", POLL_CLOSING_MISSING),
            ] {
                ui.poll.load(closes(there), now.date());
                let open = html(ui);
                assert!(open.contains(why), "{there}: {open}");
                assert!(disabled(&open, "Guardar cambios"), "{there}");
            }
        });
    }

    /// Its poll is edited too, and is sent only when it changes; one that
    /// would close before it comes out is not, and it is said.
    #[test]
    fn its_poll_is_edited_and_closes_after_it_comes_out() {
        let mut asks = post(1, "", "2026-12-29T09:00");
        let poll = NewPoll {
            question: "¿Dónde?".into(),
            options: vec!["Terraza".into(), "Bar".into()],
            closes: Some("2026-12-30T18:00".into()),
        };
        asks.poll = Some(poll.clone());
        page(list(vec![asks.clone()]), |ui| {
            assert!(html(ui).contains(">Encuesta: ¿Dónde?</p>"));
            ui.open(asks);
            let open = html(ui);
            for said in ["¿Dónde?", "Terraza", "Bar", "2026-12-30", "18:00"] {
                let field = format!(r#"value="{said}""#);
                assert!(open.contains(&field), "{said}: {open}");
            }
            let now = at("2026-12-28T11:00");
            for (there, blocked) in [("2026-12-30T17:59", false), ("2026-12-30T18:00", true)] {
                ui.when.load(Some(at(there)), now);
                assert_eq!(ui.blocked.get_untracked(), blocked, "{there}");
                assert_eq!(html(ui).contains(CLOSES_BEFORE), blocked, "{there}");
                assert_eq!(sends(ui).unwrap().poll, None);
            }
            let other = NewPoll {
                closes: None,
                ..poll
            };
            ui.poll.load(other.clone(), now.date());
            assert!(!ui.blocked.get_untracked());
            assert_eq!(sends(ui).unwrap().poll, Some(other.to_field()));
        });
    }

    /// Saved, it is where its time says and its «Editar» takes the focus.
    /// Refused, what is written stays, and why is said beside it.
    #[test]
    fn saving_ends_in_the_list_or_says_why_in_place() {
        let past = || Err(ServerFnError::new(TIME_PAST));
        page(three(), |ui| {
            ui.open(post(1, "Una", "2026-12-29T09:00"));
            ui.body.set("Una más".into());
            assert_eq!(ui.saved(past()), Next::To(ui.when.day_id()));
            let open = html(ui);
            let alert = &open[open.find(r#"role="alert""#).expect("it is said")..];
            assert!(alert.contains(TIME_PAST), "{open}");
            assert_eq!(open_tags(&open, r#"aria-invalid="true""#).len(), 2);
            assert!(open.contains("Una más</textarea>"), "{open}");

            let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
            assert_eq!(ui.saved(Err(unreached)), Next::To(TEXT_ID.into()));
            assert!(html(ui).contains(">No pudimos conectarnos. Revisá"));
            assert_eq!(left(ui), [1, 2, 3]);

            let mut now = three();
            now.rows.remove(0);
            now.rows.push(post(1, "Una más", "2027-01-05T09:00"));
            let next = ui.saved(Ok(now));
            assert_eq!(next, Next::Back(edit_id(Uuid::from_u128(1))));
            assert_eq!(left(ui), [2, 3, 1]);
            let saved = html(ui);
            assert!(saved.contains(">Cambios guardados.<"), "{saved}");
            assert!(!saved.contains("<textarea"), "{saved}");
        });
    }

    /// One that came out meanwhile, or that was cancelled in another tab,
    /// leaves the list, saved or cancelled, and it is said; what was beside it
    /// takes the focus.
    #[test]
    fn one_that_is_not_there_any_more_leaves_the_list() {
        for (why, said) in [(CAME_OUT, CAME_OUT), (NOT_FOUND, POST_ALREADY_GONE)] {
            for saves in [true, false] {
                page(three(), |ui| {
                    let it = post(2, "Dos", "2026-12-30T09:00");
                    let answer = Err(ServerFnError::new(why));
                    let next = if saves {
                        ui.open(it);
                        ui.saved(answer)
                    } else {
                        ui.ask(it);
                        ui.cancelled(answer)
                    };
                    assert_eq!(next, Next::Back(card_id(Uuid::from_u128(3))));
                    assert_eq!(left(ui), [1, 3]);
                    let html = html(ui);
                    assert!(html.contains(&format!(">{said}<")), "{said}: {html}");
                    assert!(!html.contains("<textarea"), "{html}");
                    assert!(!html.contains("alertdialog"), "{html}");
                });
            }
        }
        // Found out when another one was cancelled.
        page(three(), |ui| {
            ui.open(post(1, "Una", "2026-12-29T09:00"));
            ui.ask(post(2, "Dos", "2026-12-30T09:00"));
            let mut now = three();
            now.rows.clear();
            ui.cancelled(Ok(now));
            let html = html(ui);
            assert!(html.contains("ya no está programada."), "{html}");
            assert!(!html.contains("<textarea"), "{html}");
        });
    }

    /// The dialog says when it was for and what is lost, and marks the safe
    /// answer. Cancelled, the card below takes the focus, or the one above,
    /// or the title; not cancelled, it says why.
    #[test]
    fn cancelling_asks_first_and_the_focus_goes_beside() {
        page(three(), |ui| {
            assert!(!html(ui).contains("alertdialog"));
            ui.ask(post(3, "Tres", "2027-01-04T08:30"));
            let open = html(ui);
            for said in [
                ">¿Cancelar la publicación?</h2>",
                "No se va a publicar el lunes 4 de enero de 2027, 08:30 y su texto se pierde.",
                "Volver</button>",
            ] {
                assert!(open.contains(said), "{said}: {open}");
            }
            let safe = open_tags(&open, "data-autofocus")[0];
            assert!(has_class(safe, "max-sm:h-11"), "{safe}");
            let failed = Err(ServerFnError::new("pool timed out"));
            assert_eq!(ui.cancelled(failed), Next::Stays);
            assert!(html(ui).contains(">Algo falló de nuestro lado."));
            ui.keep();
            assert!(!html(ui).contains("alertdialog"));

            for (gone, next) in [
                (2, card_id(Uuid::from_u128(3))),
                (3, card_id(Uuid::from_u128(1))),
                (1, TITLE_ID.to_owned()),
            ] {
                let it = untrack(move || ui.row(Uuid::from_u128(gone))).unwrap();
                ui.ask(it);
                let mut now = ui.listed.get_untracked().unwrap();
                now.rows.retain(|row| row.id.as_u128() != gone);
                assert_eq!(ui.cancelled(Ok(now)), Next::Back(next), "{gone}");
                assert!(html(ui).contains(">Publicación cancelada.<"));
            }
            assert!(html(ui).contains("No tenés publicaciones programadas"));
        });
    }
}

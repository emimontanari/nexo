//! The wall composer: viewer, audience, reach, text, poll
//! ([`super::poll_form`]) and Publicar.
//!
//! The audience is chosen in a dialog
//! ([`crate::segments::audience_picker`], T5 of
//! `odd/tasks/segmentacion.md`, after
//! `design/segmentacion/03-selector-de-audiencia.html`); the button under
//! the name says it and opens it, and the reach is next to it.
//!
//! Only controls backed by Nexo today (S5): no attachments, GIF or
//! scheduling.

use leptos::prelude::*;

use super::poll_form::{PollDraft, PollEditor, START_ID};
use crate::comms::CreatePost;
use crate::segments::audience::{Audience, AudienceAxis};
use crate::segments::audience_picker::{
    summary, AudienceDialog, Picker, ReachPill, ReachedDialog, MURO_BUTTON_ID,
};
use crate::ui::{Avatar, Button, ButtonType, ButtonVariant, Icon, IconName};

/// The composer card. Publishes `kind=post` through the existing
/// `create_post`, then clears the text and the poll (the audience stays, said
/// on its button) and bumps `refresh`. With a poll the text may be blank.
#[component]
pub(super) fn Composer(
    viewer: super::data::Viewer,
    /// What the viewer may address a post to besides the whole company
    /// (`None`: it could not be read).
    axes: Option<Vec<AudienceAxis>>,
    /// The reach of the whole company, or why it is not known.
    everyone: Result<u64, String>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let unavailable = axes.is_none();
    let axes = axes.unwrap_or_default();
    let create = ServerAction::<CreatePost>::new();
    let result = create.value();
    let pending = create.pending();
    let body = RwSignal::new(String::new());
    let clock = viewer.clock.clone();
    let poll = PollDraft::new(clock.today);
    // The audience in use, and the one being chosen in the dialog.
    let saved = Picker::new(everyone.clone());
    let draft = Picker::new(everyone);
    saved.watch();
    draft.watch();
    let open = RwSignal::new(false);
    // The audience whose people are asked for.
    let asked = RwSignal::new(None::<Audience>);

    // On success: empty the fields, re-fetch the feed, forget the result so
    // it does not fire again.
    Effect::new(move |_| {
        if let Some(Ok(_)) = result.get() {
            result.set(None);
            body.set(String::new());
            poll.reset();
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let first_name = viewer
        .name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string();
    let placeholder = if first_name.contains('@') || first_name.is_empty() {
        "¿Qué querés compartir?".to_string()
    } else {
        format!("¿Qué querés compartir, {first_name}?")
    };
    let blocked = Signal::derive(move || {
        let blank = body.with(|text| text.trim().is_empty()) && !poll.is_open();
        blank || poll.missing().is_some() || pending.get() || !saved.ready()
    });
    let said = {
        let axes = axes.clone();
        Memo::new(move |_| summary(saved.audience().as_ref(), &axes))
    };

    view! {
        <section
            data-muro="composer"
            aria-label="Nueva publicación"
            class="mt-6 rounded-card border border-line bg-surface p-4"
        >
            <ActionForm action=create>
                // The wall always publishes kind='post'.
                <input type="hidden" name="kind" value="post"/>
                <input type="hidden" name="audience" value=move || saved.field()/>
                <input type="hidden" name="poll" value=move || poll.field()/>
                <div class="flex flex-wrap items-start gap-2">
                    <Avatar name=viewer.name.clone() decorative=true/>
                    <div class="min-w-0 flex-1 basis-48">
                        <p class="text-base font-semibold text-ink">{viewer.name.clone()}</p>
                        <button
                            type="button"
                            id=MURO_BUTTON_ID
                            aria-haspopup="dialog"
                            aria-label=move || format!("Audiencia: {}. Cambiar", said.get())
                            on:click=move |_| {
                                draft.copy_from(saved);
                                open.set(true);
                            }
                            class="mt-0.5 inline-flex min-h-6 max-w-full items-center gap-1 rounded-card border border-brand-100 bg-brand-50 px-2.5 py-0.5 text-left text-xs font-semibold text-brand-700 transition-colors hover:bg-brand-100 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 max-sm:min-h-11"
                        >
                            <span class="min-w-0 [overflow-wrap:anywhere]">{move || said.get()}</span>
                            <Icon name=IconName::ChevronDown size=14 class="shrink-0"/>
                        </button>
                    </div>
                    // On a phone it goes under the name, and starts where it
                    // does; as big as a finger, as the audience.
                    <div class="contents max-sm:[&_#muro-alcance]:min-h-11 max-sm:[&_#muro-alcance]:ml-12">
                        <ReachPill picker=saved id="muro-alcance" asked/>
                    </div>
                </div>
                <label for="muro-texto" class="sr-only">"Escribí tu publicación"</label>
                <textarea
                    id="muro-texto"
                    name="body"
                    rows="1"
                    maxlength="2000"
                    bind:value=body
                    placeholder=placeholder
                    class="mt-2 block min-h-11.5 max-h-60 w-full resize-none rounded-control border border-line-strong bg-surface px-3 py-2.5 text-base leading-6 text-ink field-sizing-content placeholder:text-ink-subtle focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
                >
                    {body.get_untracked()}
                </textarea>
                {move || poll.is_open().then(|| view! {
                    <PollEditor draft=poll clock=clock.clone()/>
                })}
                {move || match result.get() {
                    Some(Err(err)) => view! {
                        <p role="alert" class="mt-3 text-sm text-danger-fg">
                            {super::refusal::why(&err)}
                        </p>
                    }
                    .into_any(),
                    _ => ().into_any(),
                }}
                <div class="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1">
                    {move || (!poll.is_open()).then(|| view! {
                        <Button
                            variant=ButtonVariant::Text
                            icon=IconName::ChartColumn
                            class="max-sm:h-11"
                            attr:id=START_ID
                            on:click=move |_| poll.start()
                        >
                            "Encuesta"
                        </Button>
                    })}
                    // Why it cannot be published yet; on a phone, over the
                    // button, which takes the whole width.
                    <p
                        aria-live="polite"
                        class="min-w-0 flex-1 text-right text-sm text-ink-muted max-sm:basis-full max-sm:text-left max-sm:empty:hidden"
                    >
                        {move || poll.missing()}
                    </p>
                    <Button
                        kind=ButtonType::Submit
                        disabled=blocked
                        class="h-11.5! min-w-26 max-sm:w-full"
                    >
                        "Publicar"
                    </Button>
                </div>
            </ActionForm>
        </section>
        // Outside the form: nothing in them is sent with the post.
        <AudienceDialog saved draft open axes=axes.clone() unavailable asked/>
        <ReachedDialog asked axes/>
    }
}

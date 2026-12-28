//! The wall composer: viewer, audience, reach, text, poll
//! ([`super::poll_form`]), when it comes out ([`super::schedule_form`]) and
//! Publicar, which says «Programar» once there is a date.
//!
//! The audience is chosen in a dialog
//! ([`crate::segments::audience_picker`], T5 of
//! `odd/tasks/segmentacion.md`, after
//! `design/segmentacion/03-selector-de-audiencia.html`); the button under
//! the name says it and opens it, and the reach is next to it.
//!
//! Only controls backed by Nexo today (S5): no attachments or GIF.

use leptos::prelude::*;

use super::delete::DeleteUi;
use super::focus::{after_drawn, focus_back};
use super::poll_form::{PollDraft, PollEditor, START_ID};
use super::schedule::HREF;
use super::schedule_form::{ScheduleButton, ScheduleDialog, ScheduleStrip, ScheduleUi};
use crate::comms::{CreatePost, CLOSES_BEFORE};
use crate::segments::audience::{Audience, AudienceAxis};
use crate::segments::audience_picker::{
    summary, AudienceDialog, Picker, ReachPill, ReachedDialog, MURO_BUTTON_ID,
};
use crate::ui::feedback::ToastLink;
use crate::ui::{Avatar, Button, ButtonType, ButtonVariant, Icon, IconName};

/// Ids of its text and of the button that sends it.
const TEXT_ID: &str = "muro-texto";
const PUBLISH_ID: &str = "muro-publicar";

/// What was written was sent: its fields are empty again. Published, the feed
/// is read again (`refresh`); scheduled, it is not in it: `page` says for
/// when, `on_scheduled` is called, and the id of what takes the focus.
fn sent(
    body: RwSignal<String>,
    poll: PollDraft,
    schedule: ScheduleUi,
    refresh: RwSignal<i64>,
    page: DeleteUi,
    on_scheduled: Callback<()>,
) -> Option<&'static str> {
    body.set(String::new());
    poll.reset();
    let Some(said) = schedule.sent() else {
        refresh.set(refresh.get_untracked() + 1);
        return None;
    };
    let link = ToastLink {
        label: "Ver programadas".to_owned(),
        href: HREF.to_owned(),
    };
    page.say_with_link(format!("Programada para el {said}."), link);
    on_scheduled.run(());
    Some(TEXT_ID)
}

/// The composer card. Publishes `kind=post` through the existing
/// `create_post`, then clears the text and the poll (the audience stays, said
/// on its button) and bumps `refresh`; scheduled, `page` says for when, and
/// `on_scheduled` is called instead. With a poll the text may be blank.
#[component]
pub(super) fn Composer(
    viewer: super::data::Viewer,
    /// What the viewer may address a post to besides the whole company
    /// (`None`: it could not be read).
    axes: Option<Vec<AudienceAxis>>,
    /// The reach of the whole company, or why it is not known.
    everyone: Result<u64, String>,
    refresh: RwSignal<i64>,
    page: DeleteUi,
    #[prop(into)] on_scheduled: Callback<()>,
) -> impl IntoView {
    let unavailable = axes.is_none();
    let axes = axes.unwrap_or_default();
    let create = ServerAction::<CreatePost>::new();
    let result = create.value();
    let pending = create.pending();
    let body = RwSignal::new(String::new());
    let clock = viewer.clock.clone();
    let poll = PollDraft::new(clock.today);
    let schedule = ScheduleUi::new(viewer.now);
    let zone = clock.zone.clone();
    // The audience in use, and the one being chosen in the dialog.
    let saved = Picker::new(everyone.clone());
    let draft = Picker::new(everyone);
    saved.watch();
    draft.watch();
    let open = RwSignal::new(false);
    // The audience whose people are asked for.
    let asked = RwSignal::new(None::<Audience>);

    // On success, forget the result so it does not fire again.
    Effect::new(move |_| {
        if let Some(Ok(_)) = result.get() {
            result.set(None);
            if let Some(id) = sent(body, poll, schedule, refresh, page, on_scheduled) {
                request_animation_frame(move || focus_back(id));
            }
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
    // Why it cannot be published yet.
    let missing = move || {
        let before = |at| poll.closes_by(at).then_some(CLOSES_BEFORE);
        let missing = poll.missing();
        missing.or_else(|| schedule.at.get().and_then(before))
    };
    let blocked = Signal::derive(move || {
        let blank = body.with(|text| text.trim().is_empty()) && !poll.is_open();
        blank || missing().is_some() || pending.get() || !saved.ready()
    });
    let said = {
        let axes = axes.clone();
        ArcMemo::new(move |_| summary(saved.audience().as_ref(), &axes))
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
                <input type="hidden" name="publish_at" value=move || schedule.field()/>
                <div class="flex flex-wrap items-start gap-2">
                    <Avatar name=viewer.name.clone() decorative=true/>
                    <div class="min-w-0 flex-1 basis-48">
                        <p class="text-base font-semibold text-ink">{viewer.name.clone()}</p>
                        <AudienceButton
                            id=MURO_BUTTON_ID
                            said
                            on_press=move |()| {
                                draft.copy_from(saved);
                                open.set(true);
                            }
                        />
                    </div>
                    // On a phone it goes under the name, and starts where it
                    // does; as big as a finger, as the audience.
                    <div class="contents max-sm:[&_#muro-alcance]:min-h-11 max-sm:[&_#muro-alcance]:ml-12">
                        <ReachPill picker=saved id="muro-alcance" asked/>
                    </div>
                </div>
                <label for=TEXT_ID class="sr-only">"Escribí tu publicación"</label>
                <textarea
                    id=TEXT_ID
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
                <ScheduleStrip ui=schedule sending=pending/>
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
                    <ScheduleButton ui=schedule sending=pending/>
                    // Why it cannot be published yet; on a phone, over the
                    // button, which takes the whole width.
                    <p
                        aria-live="polite"
                        class="min-w-0 flex-1 text-right text-sm text-ink-muted max-sm:basis-full max-sm:text-left max-sm:empty:hidden"
                    >
                        {missing}
                    </p>
                    <Button
                        kind=ButtonType::Submit
                        disabled=blocked
                        class="h-11.5! min-w-26 max-sm:w-full"
                        attr:id=PUBLISH_ID
                    >
                        {move || schedule.action()}
                    </Button>
                </div>
            </ActionForm>
        </section>
        // Outside the form: nothing in them is sent with the post.
        <AudienceDialog saved draft open axes=axes.clone() unavailable asked/>
        <ReachedDialog asked axes/>
        // What follows is to send it, or else what it lacks.
        <ScheduleDialog
            ui=schedule
            zone
            on_use=move |()| {
                after_drawn(if blocked.get_untracked() { TEXT_ID } else { PUBLISH_ID });
            }
        />
    }
}

/// The button that says whom a publication is for, and changes it: `said` is
/// not in any arena, since an editor may close while it is still read.
#[component]
pub(super) fn AudienceButton(
    id: &'static str,
    said: ArcMemo<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(into)] on_press: Callback<()>,
) -> impl IntoView {
    let named = said.clone();
    view! {
        <button
            type="button"
            id=id
            aria-haspopup="dialog"
            aria-label=move || format!("Audiencia: {}. Cambiar", named.get())
            disabled=disabled
            on:click=move |_| on_press.run(())
            class="mt-0.5 inline-flex min-h-6 max-w-full items-center gap-1 rounded-card border border-brand-100 bg-brand-50 px-2.5 py-0.5 text-left text-xs font-semibold text-brand-700 transition-colors hover:bg-brand-100 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 max-sm:min-h-11"
        >
            <span class="min-w-0 [overflow-wrap:anywhere]">{move || said.get()}</span>
            <Icon name=IconName::ChevronDown size=14 class="shrink-0"/>
        </button>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::NewPoll;
    use crate::muro::delete::DeleteDialog;
    use chrono::NaiveDateTime;

    /// Sent, with a date or without one, nothing written is left. Scheduled,
    /// the page says for when, with the way to see it, how many there are is
    /// asked again and the feed is not, since it is not in it; published, the
    /// feed is, and nothing is said.
    #[test]
    fn once_sent_it_is_empty_and_only_what_changed_is_read_again() {
        let now: NaiveDateTime = "2026-12-28T11:00:00".parse().unwrap();
        for (at, feeds, counts, focus) in [
            (Some("2026-12-29T09:00:00"), 0, 1, Some(TEXT_ID)),
            (None, 1, 0, None),
        ] {
            Owner::new().with(|| {
                let body = RwSignal::new("Hola".to_owned());
                let poll = PollDraft::new(now.date());
                let asked = NewPoll {
                    question: "¿Dónde?".into(),
                    options: vec!["Terraza".into(), "Bar".into()],
                    closes: None,
                };
                poll.load(asked, now.date());
                let schedule = ScheduleUi::new(now);
                schedule.at.set(at.map(|at| at.parse().unwrap()));
                let (refresh, counted) = (RwSignal::new(0), RwSignal::new(0));
                let page = DeleteUi::new(refresh);
                let again = Callback::new(move |()| counted.update(|n| *n += 1));

                let next = sent(body, poll, schedule, refresh, page, again);
                assert_eq!(next, focus, "{at:?}");
                let left = [body.get(), poll.field(), schedule.field()];
                assert_eq!(left, ["", "", ""], "{at:?}");
                assert_eq!((refresh.get(), counted.get()), (feeds, counts), "{at:?}");
                let html = view! { <DeleteDialog ui=page/> }.to_html();
                for said in [
                    "Programada para el martes 29 de diciembre, 09:00.",
                    r#"href="/panel/muro/programadas""#,
                    "Ver programadas",
                ] {
                    assert_eq!(html.contains(said), at.is_some(), "{said}: {html}");
                }
            });
        }
    }
}

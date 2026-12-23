//! The audience selector (T5 of `odd/tasks/segmentacion.md`; S2, S5, S7 and
//! S9), after `design/segmentacion/03-selector-de-audiencia.html`: the same
//! block in the editor of Noticias ([`AudiencePicker`], in place) and in the
//! Muro ([`AudienceDialog`], over the composer): «Toda la empresa» or
//! «Segmentar» with a section per axis, how many people it reaches
//! ([`ReachPill`]) and, for RR.HH., who they are ([`ReachedDialog`]).
//!
//! What is chosen lives in a [`Picker`], never in the URL. The reach is the
//! server's, asked a moment after the last change ([`Picker::watch`]); an
//! answer for an older selection is dropped ([`Reach`]). Nothing is asked
//! while it renders on the server: the reach of the whole company, where it
//! starts, comes with the page.

use std::time::Duration;

use leptos::prelude::*;

use super::audience::{
    audience_reach, reached_people, Audience, AudienceAxis, AudienceLabel, AudienceLine, Reached,
    ReachedPage,
};
use super::people_dialog::focus_first;
use super::{AxisKey, ValueKey};
use crate::attendance::clock::refusal_text;
use crate::permissions::page::people_count;
use crate::permissions::{held, Permission};
use crate::ui::{
    Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, DialogPanel, Icon, IconButton, IconName,
    LoadMoreFooter, Paging, Skeleton, SkeletonKind,
};

/// What the selector says when the axes could not be read.
pub const AXES_UNAVAILABLE: &str = "No pudimos cargar las segmentaciones: por ahora solo podés \
    publicar para toda la empresa. Recargá la página para volver a intentarlo.";

/// How long after the last change the reach is asked.
const PAUSE: Duration = Duration::from_millis(300);

// ---------------------------------------------------------------------------
// What is chosen and whom it reaches
// ---------------------------------------------------------------------------

/// The last reach that was answered and the selection it is of, and the
/// request on its way: each has a number, so only the answer of the latest
/// one counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    answer: Option<(Audience, Result<u64, String>)>,
    /// The selection being asked and the number of its request.
    asking: Option<(Audience, u64)>,
    /// The number of the last request.
    sent: u64,
}

/// The reach of a selection, as it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Nothing is chosen.
    Nothing,
    /// It is not known yet.
    Loading,
    Count(u64),
    /// It could not be read, or the server refuses the selection.
    Failed(String),
}

impl Reach {
    /// The reach of `audience` as the page brought it.
    pub fn known(audience: Audience, reach: Result<u64, String>) -> Self {
        Self {
            answer: Some((audience, reach)),
            asking: None,
            sent: 0,
        }
    }

    /// To ask the reach of `wanted`, also again after a failure: the number
    /// of its request, now on its way. `None` while one for it already is, or
    /// when it is known (it was answered during the pause of [`PAUSE`]).
    pub fn ask(&mut self, wanted: &Audience) -> Option<u64> {
        let known = matches!(self.shown(Some(wanted)), Shown::Count(_));
        if known || self.is_asking(wanted) {
            return None;
        }
        self.sent += 1;
        self.asking = Some((wanted.clone(), self.sent));
        Some(self.sent)
    }

    /// The answer of request `number`, arriving while `current` is chosen:
    /// kept only if nothing was asked after it and what it asked is still
    /// what is chosen.
    pub fn answered(
        &mut self,
        current: Option<&Audience>,
        number: u64,
        reach: Result<u64, String>,
    ) {
        let Some((asked, _)) = self.asking.take_if(|(_, latest)| *latest == number) else {
            return;
        };
        if current == Some(&asked) {
            self.answer = Some((asked, reach));
        }
    }

    fn is_asking(&self, wanted: &Audience) -> bool {
        matches!(&self.asking, Some((asked, _)) if asked == wanted)
    }

    /// Takes what `other` knows; a request of this one no longer counts.
    fn take_answer(&mut self, other: &Reach) {
        self.answer = other.answer.clone();
        self.asking = None;
    }

    /// The reach of `current` (`None`: nothing is chosen), never the one of
    /// another selection.
    pub fn shown(&self, current: Option<&Audience>) -> Shown {
        let Some(current) = current else {
            return Shown::Nothing;
        };
        match &self.answer {
            Some((of, reach)) if of == current && !self.is_asking(current) => match reach {
                Ok(count) => Shown::Count(*count),
                Err(why) => Shown::Failed(why.clone()),
            },
            _ => Shown::Loading,
        }
    }
}

/// An audience being chosen.
#[derive(Clone, Copy)]
pub struct Picker {
    /// «Segmentar», instead of «Toda la empresa».
    pub segmented: RwSignal<bool>,
    /// The values marked, also while the whole company is chosen.
    pub chosen: RwSignal<Vec<ValueKey>>,
    /// The axes whose section is open.
    pub open: RwSignal<Vec<AxisKey>>,
    pub reach: RwSignal<Reach>,
}

impl Picker {
    /// The whole company, whose reach is `everyone`.
    pub fn new(everyone: Result<u64, String>) -> Self {
        Self {
            segmented: RwSignal::new(false),
            chosen: RwSignal::new(Vec::new()),
            open: RwSignal::new(Vec::new()),
            reach: RwSignal::new(Reach::known(Audience::Everyone, everyone)),
        }
    }

    /// What is chosen; `None` when it is to segment and nothing is marked.
    pub fn audience(self) -> Option<Audience> {
        if !self.segmented.get() {
            return Some(Audience::Everyone);
        }
        self.chosen
            .with(|chosen| (!chosen.is_empty()).then(|| Audience::of(chosen.clone())))
    }

    /// The reach of what is chosen.
    pub fn shown(self) -> Shown {
        let current = self.audience();
        self.reach.with(|reach| reach.shown(current.as_ref()))
    }

    /// Whether something can be published to it: to the whole company, or to
    /// a selection that is known to reach somebody.
    pub fn ready(self) -> bool {
        match self.audience() {
            Some(Audience::Everyone) => true,
            _ => matches!(self.shown(), Shown::Count(count) if count > 0),
        }
    }

    /// What a form sends ([`Audience::to_field`]): with nothing marked, an
    /// audience the server refuses, never the whole company.
    pub fn field(self) -> String {
        self.audience()
            .unwrap_or_else(|| Audience::of(Vec::new()))
            .to_field()
    }

    /// Chooses «Segmentar» (`on`) or «Toda la empresa»; what was marked is
    /// kept. With nothing marked, the axis `first` opens.
    pub fn segment(self, on: bool, first: Option<AxisKey>) {
        self.segmented.set(on);
        if let Some(first) = first {
            let empty = self.chosen.with_untracked(Vec::is_empty)
                && self.open.with_untracked(Vec::is_empty);
            if on && empty {
                self.open.set(vec![first]);
            }
        }
    }

    /// Marks (`on`) or clears `value`.
    pub fn toggle(self, value: ValueKey, on: bool) {
        self.chosen.update(|chosen| {
            chosen.retain(|other| *other != value);
            if on {
                chosen.push(value);
            }
        });
    }

    /// Takes everything from `other`; the axes with something marked open.
    pub fn copy_from(self, other: Picker) {
        let chosen = other.chosen.get_untracked();
        let mut open: Vec<AxisKey> = chosen.iter().map(|value| value.axis).collect();
        open.sort_unstable();
        open.dedup();
        self.open.set(open);
        self.chosen.set(chosen);
        self.segmented.set(other.segmented.get_untracked());
        self.reach.update(|reach| {
            other.reach.with_untracked(|other| reach.take_answer(other));
        });
    }

    /// Back to the whole company, with nothing marked.
    pub fn reset(self) {
        self.segmented.set(false);
        self.chosen.set(Vec::new());
        self.open.set(Vec::new());
    }

    /// Asks the reach of what is chosen, a moment after it last changed
    /// (only in the browser: it lives in an effect). What is already known
    /// is not asked.
    pub fn watch(self) {
        let audience = Memo::new(move |_| self.audience());
        Effect::new(move |_| {
            let Some(wanted) = audience.get() else {
                return;
            };
            let known = self
                .reach
                .with_untracked(|reach| reach.shown(Some(&wanted)));
            if known != Shown::Loading {
                return;
            }
            // Another change before the pause ends starts it again.
            let asking = set_timeout_with_handle(move || self.ask(wanted.clone()), PAUSE);
            if let Ok(asking) = asking {
                on_cleanup(move || asking.clear());
            }
        });
    }

    /// Asks the reach of `wanted` now, unless it is being asked.
    fn ask(self, wanted: Audience) {
        let number = self.reach.try_update(|reach| reach.ask(&wanted)).flatten();
        let Some(number) = number else {
            return;
        };
        leptos::task::spawn_local(async move {
            let answer = audience_reach(wanted)
                .await
                .map_err(|err| refusal_text(&err));
            // The selector may be gone when the answer arrives.
            if self.reach.is_disposed() {
                return;
            }
            let current = untrack(|| self.audience());
            self.reach
                .update(|reach| reach.answered(current.as_ref(), number, answer));
        });
    }

    /// Asks again the reach that failed.
    fn retry(self) {
        if let Some(wanted) = untrack(|| self.audience()) {
            self.ask(wanted);
        }
    }
}

/// `audience` in the words of `axes` (what the reader was offered), as
/// [`AudienceLabel::text`] says it.
pub fn summary(audience: Option<&Audience>, axes: &[AudienceAxis]) -> String {
    let chosen = match audience {
        None => return "Sin elegir".to_owned(),
        Some(Audience::Everyone) => return AudienceLabel::Everyone.text(),
        Some(Audience::Segments(chosen)) => chosen,
    };
    let lines = axes
        .iter()
        .map(|axis| AudienceLine {
            axis: axis.name.clone(),
            values: axis
                .values
                .iter()
                .filter(|value| chosen.contains(&value.key))
                .map(|value| value.name.clone())
                .collect(),
        })
        .filter(|line| !line.values.is_empty())
        .collect();
    AudienceLabel::Segments(lines).text()
}

/// The letter `name` is listed under: its first one, without its accent, or
/// "#" for anything else.
pub fn initial(name: &str) -> String {
    let first = name.trim().chars().next().unwrap_or('#');
    let letter = match first.to_lowercase().next().unwrap_or(first) {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        letter => letter,
    };
    if letter.is_alphabetic() {
        letter.to_uppercase().to_string()
    } else {
        "#".to_owned()
    }
}

// ---------------------------------------------------------------------------
// The selector
// ---------------------------------------------------------------------------

/// The selector: the whole company or by segment, the reach, and the axes.
#[component]
pub fn AudiencePicker(
    picker: Picker,
    /// The axes offered ([`super::audience::audience_options`]).
    axes: Vec<AudienceAxis>,
    /// They could not be read: there is only the whole company, and it says
    /// why.
    #[prop(optional)]
    unavailable: bool,
    /// What is being addressed ("la noticia").
    what: &'static str,
    /// The start of the ids of its controls.
    id: &'static str,
    /// Set to the audience whose people are asked for ([`ReachedDialog`]).
    asked: RwSignal<Option<Audience>>,
) -> impl IntoView {
    let first = axes.first().map(|axis| axis.key);
    let mode = move |segment: bool, label: &'static str| {
        view! {
            <label class="flex min-h-8 cursor-pointer items-center gap-2 font-medium text-ink has-disabled:cursor-not-allowed has-disabled:opacity-60">
                <input
                    type="radio"
                    id=mode_id(id, segment)
                    // Its own group; the server reads the hidden field.
                    name=format!("{id}-audiencia-modo")
                    value=if segment { "segmentar" } else { "todos" }
                    checked=picker.segmented.get_untracked() == segment
                    prop:checked=move || picker.segmented.get() == segment
                    disabled=segment && unavailable
                    on:change=move |_| picker.segment(segment, first)
                    class="size-4.5 shrink-0 accent-brand-600"
                />
                {label}
            </label>
        }
    };
    let axes = StoredValue::new(axes);
    let sections = move || {
        picker.segmented.get().then(|| {
            let sections = axes.with_value(|axes| {
                axes.iter()
                    .enumerate()
                    .map(|(n, axis)| {
                        let axis = axis.clone();
                        view! { <AxisSection picker axis id=format!("{id}-eje-{n}")/> }
                    })
                    .collect_view()
            });
            view! {
                <div class="flex flex-col gap-2">
                    <p class="mb-1 text-sm text-ink-muted">
                        "Le llega a quien tenga alguno de los valores marcados en cada segmentación."
                    </p>
                    {sections}
                </div>
            }
        })
    };
    view! {
        <div class="flex flex-col gap-4">
            <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-3">
                <div role="radiogroup" aria-label="Audiencia" class="flex flex-wrap gap-x-5 gap-y-2">
                    {mode(false, "Toda la empresa")}
                    {mode(true, "Segmentar")}
                </div>
                <ReachPill picker id=format!("{id}-alcance") asked/>
            </div>
            <Problem picker what id/>
            {unavailable.then(|| view! {
                <p class="flex items-start gap-2 text-sm text-ink-muted">
                    <Icon name=IconName::Info size=16 class="mt-0.5 shrink-0"/>
                    <span>{AXES_UNAVAILABLE}</span>
                </p>
            })}
            {sections}
        </div>
    }
}

/// The id of the radio of «Segmentar» (`segment`) or «Toda la empresa» in the
/// selector `id`.
fn mode_id(id: &str, segment: bool) -> String {
    format!("{id}-modo-{}", if segment { "segmentar" } else { "todos" })
}

/// Why nothing can be published to what is chosen.
#[component]
fn Problem(
    picker: Picker,
    what: &'static str,
    /// The one of the selector.
    id: &'static str,
) -> impl IntoView {
    // The kind of problem, so a reach that stays the same says it once.
    let shown = Memo::new(move |_| picker.shown());
    move || {
        let (text, retry) = match shown.get() {
            Shown::Nothing => (
                view! {
                    {format!("Elegí al menos un valor para saber a quién le llega {what}.")}
                }
                .into_any(),
                false,
            ),
            Shown::Count(0) => (
                view! {
                    <b class="font-semibold">"Nadie cumple con todo lo que elegiste."</b>
                    {format!(
                        " Sacá un valor de alguna segmentación para que {what} le llegue a alguien."
                    )}
                }
                .into_any(),
                false,
            ),
            Shown::Failed(why) => (why.into_any(), true),
            Shown::Loading | Shown::Count(_) => return None,
        };
        Some(view! {
            <div role="alert" class="flex items-start gap-3 rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                <Icon name=IconName::CircleAlert size=16 class="mt-0.5 shrink-0"/>
                <p class="min-w-0 flex-1">{text}</p>
                {retry.then(|| view! {
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        on:click=move |_| {
                            picker.retry();
                            // This button goes while it is asked again.
                            let segmented = picker.segmented.get_untracked();
                            focus_first(vec![mode_id(id, segmented)]);
                        }
                    >
                        "Reintentar"
                    </Button>
                })}
            </div>
        })
    }
}

/// One axis: its name, how many of its values are marked, and the values.
#[component]
fn AxisSection(picker: Picker, axis: AudienceAxis, id: String) -> impl IntoView {
    let key = axis.key;
    let total = axis.values.len();
    let open = Memo::new(move |_| picker.open.with(|open| open.contains(&key)));
    let marked = Memo::new(move |_| {
        picker
            .chosen
            .with(|chosen| chosen.iter().filter(|value| value.axis == key).count())
    });
    let list_id = format!("{id}-valores");
    let values = axis
        .values
        .into_iter()
        .map(|value| {
            let key = value.key;
            let on = move || picker.chosen.with(|chosen| chosen.contains(&key));
            view! {
                <li>
                    <label class="flex cursor-pointer items-start gap-2.5 py-1 text-ink [overflow-wrap:anywhere]">
                        <input
                            type="checkbox"
                            value=key.slug()
                            checked=untrack(on)
                            prop:checked=on
                            on:change=move |ev| picker.toggle(key, event_target_checked(&ev))
                            class="mt-0.75 size-4.5 shrink-0 accent-brand-600"
                        />
                        <span class="min-w-0">{value.name}</span>
                    </label>
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="overflow-hidden rounded-control border border-line">
            <button
                type="button"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls=list_id.clone()
                class="flex min-h-11 w-full items-center gap-2 bg-surface-muted py-2 pr-3 pl-4 text-left font-semibold text-ink transition-colors hover:bg-line focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600"
                on:click=move |_| picker.open.update(|open| {
                    if open.contains(&key) {
                        open.retain(|other| *other != key);
                    } else {
                        open.push(key);
                    }
                })
            >
                <span class="min-w-0 [overflow-wrap:anywhere]">{axis.name.clone()}</span>
                <span class=move || {
                    let tone = if marked.get() > 0 {
                        "font-semibold text-brand-700"
                    } else {
                        "font-medium text-ink-muted"
                    };
                    format!("shrink-0 text-sm tabular-nums {tone}")
                }>
                    <span aria-hidden="true">{move || format!("({}/{total})", marked.get())}</span>
                    <span class="sr-only">{move || format!("{} de {total} elegidos", marked.get())}</span>
                </span>
                <span class="ml-auto inline-flex shrink-0">
                    {move || {
                        let name = if open.get() { IconName::ChevronUp } else { IconName::ChevronDown };
                        view! { <Icon name=name size=20/> }
                    }}
                </span>
            </button>
            <ul
                id=list_id
                aria-label=axis.name
                hidden=move || !open.get()
                class="grid gap-x-4 px-4 py-3 sm:grid-cols-2"
            >
                {values}
            </ul>
        </div>
    }
}

/// «Alcance: N personas»: for RR.HH., the button that shows who.
#[component]
pub fn ReachPill(
    picker: Picker,
    /// Its id: the focus comes back to it from [`ReachedDialog`].
    #[prop(into)]
    id: String,
    asked: RwSignal<Option<Audience>>,
) -> impl IntoView {
    let lists = held().has(Permission::Segmentation);
    let shown = Memo::new(move |_| picker.shown());
    let text = move || match shown.get() {
        Shown::Nothing => "Alcance: 0 personas".to_owned(),
        Shown::Loading => "Alcance: …".to_owned(),
        Shown::Count(count) => format!("Alcance: {}", people_count(count)),
        Shown::Failed(_) => "Alcance no disponible".to_owned(),
    };
    let nobody = move || !matches!(shown.get(), Shown::Count(count) if count > 0);
    const PILL: &str = "inline-flex min-h-8 shrink-0 items-center gap-1.5 rounded-pill border px-3 text-sm font-semibold whitespace-nowrap tabular-nums";
    // The number changes in place, in a region that is there before it does
    // (beside the button: what is inside one is not announced).
    if lists {
        view! {
            <button
                type="button"
                id=id
                aria-haspopup="dialog"
                aria-label=move || {
                    if nobody() { text() } else { format!("{}. Ver quiénes", text()) }
                }
                disabled=nobody
                class=format!("{PILL} border-brand-600 bg-surface text-brand-700 transition-colors hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 disabled:cursor-not-allowed disabled:border-line-strong disabled:bg-surface-muted disabled:text-ink-muted")
                on:click=move |_| asked.set(untrack(|| picker.audience()))
            >
                <Icon name=IconName::Users size=16 class="shrink-0"/>
                {text}
            </button>
            <span role="status" aria-live="polite" class="sr-only">{text}</span>
        }
        .into_any()
    } else {
        view! {
            <span id=id class=format!("{PILL} border-line-strong bg-surface-muted text-ink-muted")>
                <Icon name=IconName::Users size=16 class="shrink-0"/>
                <span role="status" aria-live="polite">{text}</span>
            </span>
        }
        .into_any()
    }
}

// ---------------------------------------------------------------------------
// The dialogs
// ---------------------------------------------------------------------------

/// The id of the button that opens [`AudienceDialog`] in the Muro: the focus
/// goes back to it.
pub const MURO_BUTTON_ID: &str = "muro-audiencia";

/// «¿A quién le llega?»: chooses in `draft` and takes it into `saved`, or
/// leaves `saved` as it was.
#[component]
pub fn AudienceDialog(
    /// The audience in use.
    saved: Picker,
    /// The one being chosen, copied from `saved` when it opens.
    draft: Picker,
    open: RwSignal<bool>,
    axes: Vec<AudienceAxis>,
    /// The axes could not be read ([`AudiencePicker`]).
    #[prop(optional)]
    unavailable: bool,
    asked: RwSignal<Option<Audience>>,
) -> impl IntoView {
    let close = Callback::new(move |()| {
        open.set(false);
        focus_first(vec![MURO_BUTTON_ID.to_owned()]);
    });
    let blocked = Signal::derive(move || !draft.ready());
    move || {
        open.get().then(|| {
            let axes = axes.clone();
            view! {
                <DialogPanel on_close=close id="audiencia" labelledby="audiencia-titulo">
                    <header class="flex shrink-0 items-center gap-3 border-b border-line py-3 pr-4 pl-4 sm:pl-6">
                        <h2 id="audiencia-titulo" class="min-w-0 flex-1 text-lg font-semibold text-ink">
                            "¿A quién le llega?"
                        </h2>
                        <IconButton
                            icon=IconName::X
                            label="Cerrar sin cambiar la audiencia"
                            variant=ButtonVariant::Text
                            on:click=move |_| close.run(())
                        />
                    </header>
                    <div data-autofocus="" class="min-h-0 flex-1 overflow-y-auto p-4 sm:p-6">
                        <AudiencePicker
                            picker=draft
                            axes
                            unavailable
                            what="la publicación"
                            id="audiencia"
                            asked
                        />
                    </div>
                    <footer class="flex shrink-0 flex-wrap items-center justify-end gap-3 border-t border-line px-4 py-4 sm:px-6">
                        <Button variant=ButtonVariant::Text on:click=move |_| close.run(())>
                            "Cancelar"
                        </Button>
                        <Button
                            disabled=blocked
                            on:click=move |_| {
                                saved.copy_from(draft);
                                close.run(());
                            }
                        >
                            "Usar esta audiencia"
                        </Button>
                    </footer>
                </DialogPanel>
            }
        })
    }
}

/// Who an audience reaches, by their initial: while `asked` names one, over
/// whatever asked it. RR.HH. only (the server refuses anybody else).
#[component]
pub fn ReachedDialog(asked: RwSignal<Option<Audience>>, axes: Vec<AudienceAxis>) -> impl IntoView {
    move || {
        asked.get().map(|audience| {
            let said = summary(Some(&audience), &axes);
            view! { <ReachedPeople audience said asked/> }
        })
    }
}

/// The people of one audience, read when it opens: it is never open while
/// the server renders.
#[component]
fn ReachedPeople(
    audience: Audience,
    /// The audience, in words.
    said: String,
    asked: RwSignal<Option<Audience>>,
) -> impl IntoView {
    let paging = RwSignal::new(None::<Paging<Audience, ReachedPage>>);
    let failed = RwSignal::new(None::<String>);
    let audience = StoredValue::new(audience);
    // What had the focus gets it back.
    let before = RwSignal::new(None::<String>);
    let close = Callback::new(move |()| {
        let back = before.get_untracked();
        asked.set(None);
        focus_first(back.into_iter().collect());
    });
    let load = Callback::new(move |()| {
        failed.set(None);
        let audience = audience.get_value();
        leptos::task::spawn_local(async move {
            let answer = reached_people(audience.clone(), None).await;
            // It may be closed when the answer arrives.
            if paging.is_disposed() {
                return;
            }
            match answer {
                Ok(page) => paging.set(Some(Paging::new(audience, page))),
                Err(err) => failed.set(Some(refusal_text(&err))),
            }
        });
    });
    Effect::new(move |_| {
        before.set(document().active_element().map(|element| element.id()));
        load.run(());
    });
    let load_more = Callback::new(move |()| {
        let after = paging
            .try_update(|paging| paging.as_mut().and_then(Paging::ask))
            .flatten();
        let Some(after) = after else {
            return;
        };
        let audience = audience.get_value();
        leptos::task::spawn_local(async move {
            let answer = reached_people(audience.clone(), Some(after.clone()))
                .await
                .map_err(|err| refusal_text(&err));
            paging.try_update(|paging| {
                if let Some(paging) = paging {
                    paging.answered(&after, &audience, answer);
                }
            });
        });
    });
    let title = move || {
        paging.with(|paging| match paging {
            Some(paging) => format!("Alcance: {}", people_count(paging.total())),
            None => "Alcance".to_owned(),
        })
    };
    let alert = |message: String, retry: Callback<()>| {
        view! {
            <div role="alert" class="my-4 flex flex-wrap items-center gap-3 rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                <span class="flex-1">{message}</span>
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    on:click=move |_| retry.run(())
                >
                    "Reintentar"
                </Button>
            </div>
        }
        .into_any()
    };
    let known = move |read: fn(&Paging<Audience, ReachedPage>) -> usize| {
        Signal::derive(move || paging.with(|paging| paging.as_ref().map_or(0, read)))
    };
    let shown = known(|paging| paging.rows().len());
    let total = known(|paging| paging.total() as usize);
    let more =
        Signal::derive(move || paging.with(|paging| paging.as_ref().is_some_and(Paging::has_more)));
    let loading =
        Signal::derive(move || paging.with(|paging| paging.as_ref().is_some_and(Paging::loading)));
    let body = move || {
        if let Some(message) = failed.get() {
            return alert(message, load);
        }
        if paging.with(Option::is_none) {
            return view! { <Skeleton kind=SkeletonKind::List rows=5 label="Buscando personas…"/> }
                .into_any();
        }
        let foot = match paging.with(|paging| {
            paging
                .as_ref()
                .and_then(|paging| paging.failed().map(str::to_owned))
        }) {
            Some(message) => alert(message, load_more),
            None => view! {
                <LoadMoreFooter
                    shown
                    total
                    more
                    on_load_more=load_more
                    loading
                    end_message="Llegaste al final de la lista."
                    top_id="alcance-lista"
                />
            }
            .into_any(),
        };
        let groups = paging.with(|paging| paging.as_ref().map(|paging| by_initial(paging.rows())));
        view! {
            {groups.unwrap_or_default().into_iter().map(|(letter, people)| view! {
                <section>
                    <h3 class="sticky top-0 bg-surface-muted px-4 py-2 text-sm font-semibold text-ink-muted sm:px-6">
                        {letter}
                    </h3>
                    <ul class="px-4 sm:px-6">{people.into_iter().map(person_line).collect_view()}</ul>
                </section>
            }).collect_view()}
            <div class="px-4 sm:px-6">{foot}</div>
        }
        .into_any()
    };
    view! {
        <DialogPanel on_close=close id="alcance" labelledby="alcance-titulo">
            <header class="flex shrink-0 items-start gap-3 border-b border-line py-3 pr-4 pl-4 sm:pl-6">
                <div class="min-w-0 flex-1">
                    <h2 id="alcance-titulo" class="text-lg font-semibold text-ink">{title}</h2>
                    <p class="text-sm text-ink-muted [overflow-wrap:anywhere]">{said}</p>
                </div>
                <IconButton
                    icon=IconName::X
                    label="Cerrar"
                    variant=ButtonVariant::Text
                    on:click=move |_| close.run(())
                />
            </header>
            <div
                id="alcance-lista"
                role="group"
                aria-label="Personas alcanzadas"
                tabindex="0"
                class="min-h-0 flex-1 overflow-y-auto focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600"
            >
                {body}
            </div>
        </DialogPanel>
    }
}

/// `people`, in their order, under the initial of their name.
fn by_initial(people: &[Reached]) -> Vec<(String, Vec<Reached>)> {
    let mut groups: Vec<(String, Vec<Reached>)> = Vec::new();
    for person in people {
        let letter = initial(&person.first_name);
        match groups.last_mut() {
            Some((last, people)) if *last == letter => people.push(person.clone()),
            _ => groups.push((letter, vec![person.clone()])),
        }
    }
    groups
}

fn person_line(person: Reached) -> AnyView {
    let name = format!("{} {}", person.first_name, person.last_name);
    let position = Some(person.position).filter(|position| !position.trim().is_empty());
    let detail = format!(
        "{} · {}",
        position.unwrap_or_else(|| "Sin puesto".to_owned()),
        person.area.unwrap_or_else(|| "Sin área".to_owned())
    );
    view! {
        <li class="flex items-center gap-3 py-2.5">
            <Avatar name=name.clone() size=AvatarSize::Md decorative=true/>
            <div class="min-w-0">
                <p class="leading-5 font-semibold text-ink [overflow-wrap:anywhere]">{name}</p>
                <p class="text-sm text-ink-muted [overflow-wrap:anywhere]">{detail}</p>
            </div>
        </li>
    }
    .into_any()
}

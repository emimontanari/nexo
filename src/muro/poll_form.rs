//! The poll being written in the composer of the Muro (T10 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/04-encuesta.html`): its question, from two to six
//! options and, if wanted, when it closes, on the clock of the company; and
//! that of a publication being edited ([`super::edit`]), with the same fields
//! ([`PollFields`]), while nobody voted (T11).
//!
//! What it lacks is said before it is published or saved
//! ([`PollDraft::missing`]); whether its closing passed already, down to the
//! minute, is the server's to say.

use chrono::{Days, NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use leptos::web_sys;

use super::data::CompanyClock;
use super::focus::after_drawn;
use super::schedule_form::FIELD;
use crate::comms::{
    NewPoll, POLL_CLOSING_MISSING, POLL_CLOSING_PAST, POLL_OPTIONS_MAX, POLL_OPTIONS_MIN,
    POLL_OPTION_MAX, POLL_QUESTION_MAX,
};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, DateField, Icon, IconName, InputKind, TextField,
};

/// Id of «Encuesta», which starts it, and what those of its fields start
/// with.
pub(super) const START_ID: &str = "muro-encuesta";
/// What those of the poll being edited start with.
const EDIT_ID: &str = "publicacion-editar-encuesta";

/// The hour a closing date starts from, as the design has it.
const CLOSING_HOUR: &str = "18:00";

/// The poll being written; none until «Encuesta» is pressed, or a
/// publication that has one is edited.
#[derive(Clone, Copy)]
pub(super) struct PollDraft {
    /// What the ids of its fields start with.
    base: &'static str,
    /// Whether nothing can be written now.
    disabled: Signal<bool>,
    open: RwSignal<bool>,
    question: RwSignal<String>,
    /// Each with a number that tells it from the others while it is there.
    options: RwSignal<Vec<(usize, String)>>,
    /// Whether it closes, and when.
    closes: RwSignal<bool>,
    day: RwSignal<String>,
    hour: RwSignal<String>,
    /// The day it is in the company.
    today: RwSignal<NaiveDate>,
}

impl PollDraft {
    /// None, in the composer, on the day `today`.
    pub fn new(today: NaiveDate) -> Self {
        Self::blank(START_ID, Signal::stored(false), today)
    }

    /// None, in the editor of a publication, which is `disabled` while it is
    /// saved.
    pub fn of_editor(disabled: Signal<bool>) -> Self {
        Self::blank(EDIT_ID, disabled, NaiveDate::default())
    }

    fn blank(base: &'static str, disabled: Signal<bool>, today: NaiveDate) -> Self {
        let draft = Self {
            base,
            disabled,
            open: RwSignal::new(false),
            question: RwSignal::new(String::new()),
            options: RwSignal::new(Vec::new()),
            closes: RwSignal::new(false),
            day: RwSignal::new(String::new()),
            hour: RwSignal::new(String::new()),
            today: RwSignal::new(today),
        };
        draft.reset();
        draft
    }

    /// None again: «Quitar encuesta», or it was published.
    pub fn reset(self) {
        // Two days from now, until another one is chosen.
        let today = self.today.get_untracked();
        let day = today.checked_add_days(Days::new(2));
        self.open.set(false);
        self.question.set(String::new());
        self.options
            .set(vec![(0, String::new()), (1, String::new())]);
        self.closes.set(false);
        self.day.set(day.unwrap_or(today).to_string());
        self.hour.set(CLOSING_HOUR.to_owned());
    }

    /// `poll` as it was written, on the day `today`, to be edited.
    pub fn load(self, poll: NewPoll, today: NaiveDate) {
        self.today.set(today);
        self.reset();
        self.open.set(true);
        self.question.set(poll.question);
        self.options
            .set(poll.options.into_iter().enumerate().collect());
        if let Some((day, hour)) = poll.closes.as_deref().and_then(|at| at.split_once('T')) {
            self.closes.set(true);
            self.day.set(day.to_owned());
            self.hour.set(hour.to_owned());
        }
    }

    /// Whether it is not `poll`, whatever the spaces around its question.
    pub fn is_other(self, poll: &NewPoll) -> bool {
        self.poll().is_none_or(|now| {
            now.question.trim() != poll.question
                || now.options != poll.options
                || now.closes != poll.closes
        })
    }

    pub fn is_open(self) -> bool {
        self.open.get()
    }

    /// The poll as it is written, without the options left blank; none when
    /// there is none.
    fn poll(self) -> Option<NewPoll> {
        self.open.get().then(|| NewPoll {
            question: self.question.get(),
            options: self.options.with(|all| {
                let written = all.iter().map(|(_, text)| text.trim().to_owned());
                written.filter(|text| !text.is_empty()).collect()
            }),
            closes: self
                .closes
                .get()
                .then(|| format!("{}T{}", self.day.get(), self.hour.get())),
        })
    }

    /// Whether it closes by `at`: one that comes out then would be closed.
    pub fn closes_by(self, at: NaiveDateTime) -> bool {
        let closes = self.poll().and_then(|poll| poll.closes);
        let closes = closes.map(|there| NaiveDateTime::parse_from_str(&there, FIELD));
        matches!(closes, Some(Ok(closes)) if closes <= at)
    }

    /// What the composer sends of it: nothing when there is none.
    pub fn field(self) -> String {
        self.poll().map(|poll| poll.to_field()).unwrap_or_default()
    }

    /// Why it cannot be published yet; nothing when it can, or there is none.
    pub fn missing(self) -> Option<&'static str> {
        let poll = self.poll()?;
        if let Err(why) = poll.check() {
            return Some(why);
        }
        poll.closes.as_ref()?;
        let day = self.day.with(|day| day.parse::<NaiveDate>());
        match day {
            Ok(day) if !self.hour.with(String::is_empty) => {
                (day < self.today.get()).then_some(POLL_CLOSING_PAST)
            }
            _ => Some(POLL_CLOSING_MISSING),
        }
    }

    /// «Encuesta»: with the focus in its question.
    pub fn start(self) {
        self.open.set(true);
        after_drawn(self.id("pregunta"));
    }

    /// Id of its field `name`; that of «Agregar opción», or of what says that
    /// there are no more, is `agregar`.
    fn id(self, name: &str) -> String {
        format!("{}-{name}", self.base)
    }

    /// Id of the option `key`.
    fn option_id(self, key: usize) -> String {
        self.id(&format!("opcion-{key}"))
    }

    /// «Quitar encuesta»: the focus goes back to «Encuesta».
    fn remove(self) {
        self.reset();
        after_drawn(START_ID);
    }

    /// One option more, while there is room for it: its number.
    fn add(self) -> Option<usize> {
        let mut added = None;
        self.options.update(|all| {
            if all.len() < POLL_OPTIONS_MAX {
                let key = all.iter().map(|(key, _)| key + 1).max().unwrap_or(0);
                all.push((key, String::new()));
                added = Some(key);
            }
        });
        added
    }

    /// Takes the option `key` out, unless there would be too few.
    fn drop_option(self, key: usize) {
        self.options.update(|all| {
            if all.len() > POLL_OPTIONS_MIN {
                all.retain(|(of, _)| *of != key);
            }
        });
    }

    fn write(self, key: usize, text: String) {
        self.options.update(|all| {
            if let Some(option) = all.iter_mut().find(|(of, _)| *of == key) {
                option.1 = text;
            }
        });
    }

    /// What the option `key` says, and which one it is, from 1.
    fn option(self, key: usize) -> (usize, String) {
        self.options.with(|all| {
            let at = all.iter().position(|(of, _)| *of == key);
            at.map_or_else(Default::default, |at| (at + 1, all[at].1.clone()))
        })
    }
}

/// One option being written and, while there are more than the fewest, the
/// button that takes it out, which leaves the focus to «Agregar opción».
#[component]
fn OptionRow(draft: PollDraft, key: usize) -> impl IntoView {
    let spare = ArcMemo::new(move |_| draft.options.with(Vec::len) > POLL_OPTIONS_MIN);
    let number = move || draft.option(key).0;
    let text = move || draft.option(key).1;
    view! {
        <div class="flex items-center gap-2">
            <label for=draft.option_id(key) class="sr-only">
                {move || format!("Opción {}", number())}
            </label>
            <input
                type="text"
                id=draft.option_id(key)
                maxlength=POLL_OPTION_MAX
                disabled=draft.disabled
                autocomplete="off"
                placeholder=move || format!("Opción {}", number())
                value=untrack(text)
                prop:value=text
                on:input=move |ev| draft.write(key, event_target_value(&ev))
                class="h-11.5 w-full min-w-0 rounded-control border border-line-strong bg-surface px-3 text-base text-ink placeholder:text-ink-subtle focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
            />
            {move || spare.get().then(|| view! {
                <Button
                    variant=ButtonVariant::Text
                    disabled=draft.disabled
                    class="w-10 px-0! max-sm:size-11"
                    attr:aria-label=move || format!("Quitar la opción {}", number())
                    on:click=move |_| {
                        draft.drop_option(key);
                        after_drawn(draft.id("agregar"));
                    }
                >
                    <Icon name=IconName::X size=16/>
                </Button>
            })}
        </div>
    }
}

/// «Poner fecha de cierre» and, checked, its day and hour in the `zone` of
/// the company.
#[component]
fn Closing(draft: PollDraft, zone: String) -> impl IntoView {
    view! {
        <label class="flex cursor-pointer items-center gap-2.5 text-base text-ink max-sm:min-h-11">
            <input
                type="checkbox"
                id=draft.id("cierra")
                disabled=draft.disabled
                prop:checked=move || draft.closes.get()
                checked=draft.closes.get_untracked()
                on:change=move |ev| draft.closes.set(event_target_checked(&ev))
                class="size-4.5 shrink-0 accent-brand-600"
            />
            "Poner fecha de cierre"
        </label>
        {move || draft.closes.get().then(|| view! {
            <div role="group" aria-label="Cierre de la encuesta" class="flex flex-col gap-1.5">
                <div class="grid grid-cols-2 gap-3 *:min-w-0">
                    <DateField
                        label="Fecha"
                        value=draft.day
                        id=draft.id("dia")
                        min=draft.today.get_untracked().to_string()
                        disabled=draft.disabled
                    />
                    <TextField
                        label="Hora"
                        value=draft.hour
                        id=draft.id("hora")
                        kind=InputKind::Time
                        disabled=draft.disabled
                    />
                </div>
                <p class="text-sm text-ink-muted">
                    {format!("{zone}, la de la empresa.")}
                </p>
            </div>
        })}
    }
}

/// The poll being written, in the composer of `draft`, whose company goes by
/// `clock`. Enter in one of its fields does not publish.
#[component]
pub(super) fn PollEditor(draft: PollDraft, clock: CompanyClock) -> impl IntoView {
    let on_keydown = |ev: web_sys::KeyboardEvent| {
        let target = event_target::<web_sys::Element>(&ev);
        if ev.key() == "Enter" && target.tag_name() == "INPUT" {
            ev.prevent_default();
        }
    };
    view! {
        <section
            data-muro="encuesta"
            aria-labelledby="muro-encuesta-titulo"
            on:keydown=on_keydown
            class="mt-3 flex flex-col gap-3 rounded-card bg-surface-muted p-4"
        >
            <div class="flex items-center justify-between gap-2">
                <h2 id="muro-encuesta-titulo" class="text-base font-semibold text-ink">
                    "Encuesta"
                </h2>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    class="max-sm:h-11"
                    on:click=move |_| draft.remove()
                >
                    "Quitar encuesta"
                </Button>
            </div>
            <PollFields draft zone=clock.zone/>
            <p class="text-sm text-ink-muted">
                "Cada persona vota una sola opción. Se muestran cantidades de votos, no nombres."
            </p>
        </section>
    }
}

/// The fields of `draft`: the question, the options and when it closes, in
/// the `zone` of the company.
#[component]
pub(super) fn PollFields(draft: PollDraft, zone: String) -> impl IntoView {
    let full = ArcMemo::new(move |_| draft.options.with(Vec::len) >= POLL_OPTIONS_MAX);
    view! {
        <TextField
            label="Pregunta"
            value=draft.question
            id=draft.id("pregunta")
            placeholder="Por ejemplo: ¿Dónde hacemos el brindis?"
            max_length=POLL_QUESTION_MAX
            autocomplete="off"
            disabled=draft.disabled
        />
        <fieldset class="min-w-0">
            <legend class="mb-1.5 text-sm font-medium text-ink">"Opciones"</legend>
            <div class="flex flex-col gap-2">
                <For
                    each=move || draft.options.with(|all| {
                        all.iter().map(|(key, _)| *key).collect::<Vec<_>>()
                    })
                    key=|key| *key
                    let:key
                >
                    <OptionRow draft key/>
                </For>
            </div>
        </fieldset>
        {move || if full.get() {
            view! {
                <p id=draft.id("agregar") tabindex="-1" class="text-sm text-ink-muted outline-none">
                    "Llegaste al máximo de 6 opciones."
                </p>
            }
            .into_any()
        } else {
            view! {
                <div>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        icon=IconName::Plus
                        disabled=draft.disabled
                        class="max-sm:h-11"
                        attr:id=draft.id("agregar")
                        on:click=move |_| {
                            if let Some(key) = draft.add() {
                                after_drawn(draft.option_id(key));
                            }
                        }
                    >
                        "Agregar opción"
                    </Button>
                </div>
            }
            .into_any()
        }}
        <Closing draft zone/>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    /// Runs `test` with the composer of a Monday, the 28th.
    fn draft(test: impl FnOnce(PollDraft)) {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        Owner::new().with(|| test(PollDraft::new(today)));
    }

    fn editor(draft: PollDraft) -> String {
        let clock = CompanyClock {
            today: draft.today.get_untracked(),
            zone: "Hora de Buenos Aires (GMT-3)".into(),
        };
        let html = view! { <PollEditor draft clock/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// The options as the editor shows them: the placeholder and the text.
    fn options(html: &str) -> Vec<(String, String)> {
        let fields = open_tags(html, r#"id="muro-encuesta-opcion-"#).into_iter();
        fields
            .map(|tag| {
                let of = |name| attr(tag, name).unwrap_or_default().to_owned();
                (of("placeholder"), of("value"))
            })
            .collect()
    }

    /// It starts with two options blank, up to six are added and down to two
    /// taken out, each keeping what it says.
    #[test]
    fn it_has_from_two_to_six_options() {
        draft(|draft| {
            assert_eq!(draft.field(), "");
            assert_eq!(draft.missing(), None, "there is none");
            draft.open.set(true);
            let html = editor(draft);
            let blank = |n: usize| (format!("Opción {n}"), String::new());
            assert_eq!(options(&html), [blank(1), blank(2)]);
            assert_eq!(open_tags(&html, "Quitar la opción"), Vec::<&str>::new());
            draft.drop_option(0);
            assert_eq!(options(&editor(draft)).len(), 2, "never less");

            for n in 2..6 {
                assert!(editor(draft).contains("Agregar opción</button>"));
                assert_eq!(draft.add(), Some(n));
            }
            assert_eq!(draft.add(), None, "never more");
            for key in 0..6 {
                draft.write(key, format!("Lugar {key}"));
            }
            let html = editor(draft);
            assert!(html.contains("Llegaste al máximo de 6 opciones."), "{html}");
            assert!(!html.contains("Agregar opción"), "{html}");
            assert_eq!(open_tags(&html, "Quitar la opción").len(), 6);

            draft.drop_option(1);
            let left: Vec<String> = options(&editor(draft)).into_iter().map(|of| of.1).collect();
            let expected = [0, 2, 3, 4, 5].map(|key| format!("Lugar {key}"));
            assert_eq!(left, expected);
            let places: Vec<String> = options(&editor(draft)).into_iter().map(|of| of.0).collect();
            assert_eq!(places, [1, 2, 3, 4, 5].map(|n| format!("Opción {n}")));
            assert_eq!(draft.add(), Some(6), "it is another one");
            draft.reset();
            assert_eq!(draft.field(), "");
            draft.open.set(true);
            assert_eq!(options(&editor(draft)), [blank(1), blank(2)]);
        });
    }

    /// What it lacks is said, one thing at a time; then it is sent as it was
    /// written, without the options left blank.
    #[test]
    fn it_says_what_it_lacks_and_then_it_is_sent() {
        draft(|draft| {
            draft.open.set(true);
            assert_eq!(draft.missing(), Some("Falta la pregunta de la encuesta."));
            draft.question.set("¿Dónde?".into());
            draft.add();
            for (key, text, lacks) in [
                (
                    0,
                    "Terraza",
                    Some("La encuesta necesita al menos dos opciones."),
                ),
                (2, " terraza", Some("La encuesta tiene opciones repetidas.")),
                (2, " Bar ", None),
            ] {
                draft.write(key, text.into());
                assert_eq!(draft.missing(), lacks, "{text}");
            }
            let sent = || NewPoll::from_field(Some(&draft.field())).unwrap().unwrap();
            let mut expected = NewPoll {
                question: "¿Dónde?".into(),
                options: vec!["Terraza".into(), "Bar".into()],
                closes: None,
            };
            assert_eq!(sent(), expected);

            // Two days from now, at 18:00, until another one is chosen.
            draft.closes.set(true);
            expected.closes = Some("2026-12-30T18:00".into());
            assert_eq!((draft.missing(), sent()), (None, expected));
            for (day, hour, lacks) in [
                ("", "18:00", Some(POLL_CLOSING_MISSING)),
                ("2026-12-29", "", Some(POLL_CLOSING_MISSING)),
                ("2026-12-27", "18:00", Some(POLL_CLOSING_PAST)),
                // Whether the hour passed, the server says.
                ("2026-12-28", "00:01", None),
            ] {
                draft.day.set(day.into());
                draft.hour.set(hour.into());
                assert_eq!(draft.missing(), lacks, "{day} {hour}");
            }
        });
    }

    /// Its fields as the design draws them, named for who does not see them;
    /// the closing date only once it is asked for, in the company's zone. On
    /// a phone, everything that is pressed is as big as a finger.
    #[test]
    fn it_is_as_the_design_draws_it() {
        draft(|draft| {
            draft.open.set(true);
            draft.add();
            let html = editor(draft);
            for said in [
                ">Encuesta</h2>",
                "Quitar encuesta</button>",
                "Pregunta",
                ">Opciones</legend>",
                "Poner fecha de cierre",
                "Cada persona vota una sola opción. Se muestran cantidades de votos, no nombres.",
            ] {
                assert!(html.contains(said), "{said}: {html}");
            }
            assert!(!html.contains(r#"type="date""#), "{html}");
            assert!(!html.contains("la de la empresa"), "{html}");
            for n in 0..3 {
                let label = open_tags(&html, &format!(r#"for="muro-encuesta-opcion-{n}""#));
                assert!(has_class(label[0], "sr-only"), "{html}");
            }
            // «Quitar encuesta», one per option and «Agregar opción».
            let buttons = open_tags(&html, "<button");
            assert_eq!(buttons.len(), 5, "{html}");
            for button in buttons {
                assert_eq!(attr(button, "type"), Some("button"), "{button}");
                let big = ["max-sm:h-11", "max-sm:size-11"];
                assert!(big.iter().any(|of| has_class(button, of)), "{button}");
            }
            draft.closes.set(true);
            let html = editor(draft);
            let day = open_tags(&html, r#"type="date""#)[0];
            assert_eq!(attr(day, "min"), Some("2026-12-28"), "{day}");
            assert_eq!(attr(day, "value"), Some("2026-12-30"), "{day}");
            let hour = open_tags(&html, r#"type="time""#)[0];
            assert_eq!(attr(hour, "value"), Some("18:00"), "{hour}");
            let zone = "Hora de Buenos Aires (GMT-3), la de la empresa.";
            assert!(html.contains(zone), "{html}");
        });
    }
}

//! When a publication comes out, as it is being chosen (T12 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/05-programar.html`): a day and an hour on the
//! clock of the company ([`When`], [`WhenFields`]), in the dialog that
//! «Programar» of the composer opens ([`ScheduleDialog`]) and in the editor of
//! «Programadas» ([`super::schedule`]).
//!
//! The browser is not asked what time it is: what is chosen is compared with
//! the time of the company when the page was read, so what passed by then is
//! said here, and the rest by the server, with the same words.

use chrono::{Datelike, Days, NaiveDateTime};
use leptos::prelude::*;

use super::focus::after_drawn;
use crate::comms::{TIME_MISSING, TIME_PAST};
use crate::ui::calendar::long_date;
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Dialog, DialogFooter, Icon, IconName,
};

/// Id of «Programar», which opens the dialog.
pub(super) const OPEN_ID: &str = "muro-programar";
/// Those of the dialog and of its form.
const DIALOG_ID: &str = "programar";
const FORM_ID: &str = "programar-formulario";

/// The hour it starts from, of the day after, as the design has it.
const FIRST_HOUR: &str = "09:00";

/// How a form says a day and an hour ([`crate::comms::create_post`]).
pub(super) const FIELD: &str = "%Y-%m-%dT%H:%M";

/// `at` as a form says it.
pub(super) fn field(at: NaiveDateTime) -> String {
    at.format(FIELD).to_string()
}

/// "martes 29 de diciembre, 09:00", and its year when it is not that of
/// `now`.
pub(super) fn said(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let year = if at.year() == now.year() {
        String::new()
    } else {
        format!(" de {}", at.year())
    };
    format!("{}{year}, {}", long_date(at.date()), at.format("%H:%M"))
}

/// A day and an hour being chosen.
#[derive(Clone, Copy)]
pub(super) struct When {
    /// What the ids of its fields start with.
    base: &'static str,
    disabled: Signal<bool>,
    day: RwSignal<String>,
    hour: RwSignal<String>,
    /// What time it is in the company, as far as the page knows.
    now: RwSignal<NaiveDateTime>,
    /// Why the last one could not be used, until another one is chosen.
    refused: RwSignal<Option<String>>,
}

impl When {
    /// Nothing chosen, in fields whose ids start with `base`, which cannot be
    /// changed while they are `disabled`.
    pub fn new(base: &'static str, disabled: Signal<bool>) -> Self {
        Self {
            base,
            disabled,
            day: RwSignal::new(String::new()),
            hour: RwSignal::new(String::new()),
            now: RwSignal::new(NaiveDateTime::default()),
            refused: RwSignal::new(None),
        }
    }

    /// Starts from `at`, or from tomorrow in the morning, at `now`.
    pub fn load(self, at: Option<NaiveDateTime>, now: NaiveDateTime) {
        let (day, hour) = match at {
            Some(at) => (at.date(), at.format("%H:%M").to_string()),
            None => {
                let tomorrow = now.date().checked_add_days(Days::new(1));
                (tomorrow.unwrap_or(now.date()), FIRST_HOUR.to_owned())
            }
        };
        self.now.set(now);
        self.day.set(day.to_string());
        self.hour.set(hour);
        self.refused.set(None);
    }

    /// What is chosen, or why it cannot be used.
    pub fn at(self) -> Result<NaiveDateTime, &'static str> {
        let written = format!("{}T{}", self.day.get(), self.hour.get());
        match NaiveDateTime::parse_from_str(&written, FIELD) {
            Err(_) => Err(TIME_MISSING),
            Ok(at) if at <= self.now.get() => Err(TIME_PAST),
            Ok(at) => Ok(at),
        }
    }

    /// Whether what is written is not `at`.
    pub fn is_other(self, at: NaiveDateTime) -> bool {
        let written = format!("{}T{}", self.day.get(), self.hour.get());
        written != field(at)
    }

    /// It cannot be used, and `why`: the focus goes to its day
    /// ([`Self::day_id`]).
    pub fn refuse(self, why: impl Into<String>) {
        self.refused.set(Some(why.into()));
    }

    pub fn day_id(self) -> String {
        self.id("dia")
    }

    pub fn forgive(self) {
        self.refused.set(None);
    }

    fn id(self, name: &str) -> String {
        format!("{}-{name}", self.base)
    }
}

/// One of the two fields of [`WhenFields`], of `kind`.
#[component]
fn WhenField(
    when: When,
    label: &'static str,
    kind: &'static str,
    id: String,
    value: RwSignal<String>,
    /// The first day the browser offers; that one before it cannot be used is
    /// said by its form, which has `novalidate`.
    #[prop(optional)]
    min: Option<String>,
) -> impl IntoView {
    let invalid = move || when.refused.with(Option::is_some);
    let zone = when.id("zona");
    let refused = when.id("error");
    view! {
        <div class="flex flex-col gap-1.5">
            <label for=id.clone() class="text-sm font-medium text-ink">{label}</label>
            <input
                type=kind
                id=id
                min=min
                disabled=when.disabled
                value=value.get_untracked()
                prop:value=move || value.get()
                on:input=move |ev| {
                    when.forgive();
                    value.set(event_target_value(&ev));
                }
                aria-invalid=move || invalid().then_some("true")
                aria-describedby=move || {
                    if invalid() { format!("{zone} {refused}") } else { zone.clone() }
                }
                class=move || {
                    let border = if invalid() { "border-danger" } else { "border-line-strong" };
                    format!(
                        "h-11.5 w-full min-w-0 rounded-control border bg-surface px-3 text-base text-ink focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600 disabled:cursor-not-allowed disabled:bg-surface-muted disabled:text-ink-subtle {border}",
                    )
                }
            />
        </div>
    }
}

/// The day and the hour of `when`, in the `zone` of the company, and why the
/// last ones could not be used.
#[component]
pub(super) fn WhenFields(when: When, zone: String) -> impl IntoView {
    let min = when.now.get_untracked().date().to_string();
    view! {
        <div role="group" aria-label="Fecha y hora de publicación" class="flex flex-col gap-1.5">
            <div class="grid grid-cols-2 gap-3 *:min-w-0">
                <WhenField when label="Fecha" kind="date" id=when.id("dia") value=when.day min=min/>
                <WhenField when label="Hora" kind="time" id=when.id("hora") value=when.hour/>
            </div>
            <p id=when.id("zona") class="text-sm text-ink-muted">
                {format!("{zone}, la de la empresa.")}
            </p>
        </div>
        {move || when.refused.get().map(|why| view! {
            <p
                id=when.id("error")
                role="alert"
                class="flex items-center gap-1.5 text-sm text-danger-fg"
            >
                <Icon name=IconName::CircleAlert size=14 class="shrink-0"/>
                {why}
            </p>
        })}
    }
}

/// When the publication being written in the composer comes out.
#[derive(Clone, Copy)]
pub(super) struct ScheduleUi {
    /// The one in use; none: it is published now.
    pub at: RwSignal<Option<NaiveDateTime>>,
    /// The one being chosen, while the dialog is open.
    draft: When,
    open: RwSignal<bool>,
    /// What time it was in the company when the page was read.
    now: NaiveDateTime,
}

impl ScheduleUi {
    /// Now, at `now`.
    pub fn new(now: NaiveDateTime) -> Self {
        Self {
            at: RwSignal::new(None),
            draft: When::new(DIALOG_ID, Signal::stored(false)),
            open: RwSignal::new(false),
            now,
        }
    }

    /// What the composer sends of it: nothing to publish now.
    pub fn field(self) -> String {
        self.at.get().map(field).unwrap_or_default()
    }

    /// "martes 29 de diciembre, 09:00", when there is one.
    pub fn said(self) -> Option<String> {
        self.at.get().map(|at| said(at, self.now))
    }

    /// What the button that sends the publication says.
    pub fn action(self) -> &'static str {
        if self.at.get().is_some() {
            "Programar"
        } else {
            "Publicar"
        }
    }

    /// It was sent as it was written: when it comes out, if it was scheduled;
    /// the next one is published now, until it is said otherwise.
    pub fn sent(self) -> Option<String> {
        let said = untrack(move || self.said());
        self.at.set(None);
        said
    }

    fn ask(self) {
        self.draft.load(self.at.get_untracked(), self.now);
        self.open.set(true);
    }

    /// «Usar esta fecha»: whether it can be used.
    fn take(self) -> bool {
        match untrack(move || self.draft.at()) {
            Ok(at) => {
                self.at.set(Some(at));
                self.open.set(false);
                true
            }
            Err(why) => {
                self.draft.refuse(why);
                false
            }
        }
    }

    /// «Quitar fecha»: the focus goes back to «Programar».
    fn clear(self) {
        self.at.set(None);
        after_drawn(OPEN_ID);
    }
}

/// «Programar», while there is no time chosen; not to be pressed while the
/// publication is being sent, which goes without one.
#[component]
pub(super) fn ScheduleButton(ui: ScheduleUi, #[prop(into)] sending: Signal<bool>) -> impl IntoView {
    move || {
        ui.at.get().is_none().then(|| {
            view! {
                <Button
                    variant=ButtonVariant::Text
                    icon=IconName::CalendarClock
                    disabled=sending
                    class="max-sm:h-11"
                    attr:id=OPEN_ID
                    attr:aria-haspopup="dialog"
                    on:click=move |_| ui.ask()
                >
                    "Programar"
                </Button>
            }
        })
    }
}

/// The time chosen, with what changes it and what takes it out, while the
/// publication is not being sent.
#[component]
pub(super) fn ScheduleStrip(ui: ScheduleUi, #[prop(into)] sending: Signal<bool>) -> impl IntoView {
    move || {
        ui.said().map(|said| {
            view! {
                <div
                    data-muro="programada"
                    class="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 rounded-control bg-info-subtle py-2 pr-2 pl-3 text-sm font-semibold text-info-fg"
                >
                    <p class="flex flex-1 basis-56 items-start gap-2">
                        <Icon name=IconName::CalendarClock size=16 class="mt-0.5 shrink-0"/>
                        <span>{format!("Se publica el {said}")}</span>
                    </p>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        disabled=sending
                        class="max-sm:h-11"
                        attr:aria-haspopup="dialog"
                        on:click=move |_| ui.ask()
                    >
                        "Cambiar"
                    </Button>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        disabled=sending
                        class="max-sm:h-11"
                        on:click=move |_| ui.clear()
                    >
                        "Quitar fecha"
                    </Button>
                </div>
            }
        })
    }
}

/// «Programar publicación»: the day and the hour, in the `zone` of the
/// company, and what they say. Once used, `on_use` gives the focus to what
/// follows.
#[component]
pub(super) fn ScheduleDialog(
    ui: ScheduleUi,
    zone: String,
    #[prop(into)] on_use: Callback<()>,
) -> impl IntoView {
    let when = ui.draft;
    view! {
        // On a phone, the sides of the design: the kit has them wider.
        <div class="contents max-sm:[&_header]:px-4 max-sm:[&_#programar-body]:px-4 max-sm:[&_footer]:px-4">
            <Dialog
                open=ui.open
                on_close=move |()| ui.open.set(false)
                title=Signal::stored("Programar publicación".to_owned())
                id=DIALOG_ID
                role="dialog"
                compact=true
            >
                <form
                    id=FORM_ID
                    // What cannot be used is said here, not by the browser.
                    novalidate
                    class="flex flex-col gap-5"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        if ui.take() {
                            on_use.run(());
                        } else {
                            after_drawn(when.day_id());
                        }
                    }
                >
                    <p class="text-sm text-ink-muted">
                        "Elegí cuándo se publica. Hasta esa hora solo la ves vos, en Programadas."
                    </p>
                    <WhenFields when zone=zone.clone()/>
                    <p aria-live="polite" class="font-semibold text-ink empty:hidden">
                        {move || when.at().ok().map(|at| {
                            format!("Se publica el {}.", said(at, ui.now))
                        })}
                    </p>
                </form>
                <DialogFooter slot>
                    <Button
                        variant=ButtonVariant::Text
                        class="flex-1 max-sm:h-11 sm:flex-none"
                        on:click=move |_| ui.open.set(false)
                    >
                        "Cancelar"
                    </Button>
                    <Button
                        kind=ButtonType::Submit
                        class="flex-1 max-sm:h-11 sm:flex-none"
                        attr:form=FORM_ID
                    >
                        "Usar esta fecha"
                    </Button>
                </DialogFooter>
            </Dialog>
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    fn at(there: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(there, FIELD).unwrap()
    }

    /// Runs `test` with the composer of a Monday, the 28th, at 11:00.
    fn composer(test: impl FnOnce(ScheduleUi)) {
        Owner::new().with(|| test(ScheduleUi::new(at("2026-12-28T11:00"))));
    }

    /// What the composer shows of `ui`, with its dialog.
    fn html(ui: ScheduleUi) -> String {
        let zone = "Hora de Buenos Aires (GMT-3)".to_owned();
        let sending = Signal::stored(false);
        let html = view! {
            <ScheduleStrip ui sending/>
            <ScheduleButton ui sending/>
            <ScheduleDialog ui zone on_use=|()| ()/>
        }
        .to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    #[test]
    fn a_date_is_said_whole_with_its_year_when_it_is_another_one() {
        let now = at("2026-12-28T11:00");
        for (there, expected) in [
            ("2026-12-29T09:00", "martes 29 de diciembre, 09:00"),
            ("2027-01-04T08:30", "lunes 4 de enero de 2027, 08:30"),
        ] {
            assert_eq!(said(at(there), now), expected);
        }
    }

    /// The dialog starts from tomorrow at 9:00, in the zone of the company,
    /// and says what it would do; used, the composer shows it, sends it as the
    /// server reads it and offers to change it or take it out.
    #[test]
    fn a_date_is_chosen_used_changed_and_taken_out() {
        composer(|ui| {
            assert_eq!((ui.field(), ui.said()), (String::new(), None));
            assert!(!html(ui).contains(r#"role="dialog""#));
            ui.ask();
            let open = html(ui);
            let day = open_tags(&open, r#"type="date""#)[0];
            assert_eq!(attr(day, "value"), Some("2026-12-29"), "{day}");
            assert_eq!(attr(day, "min"), Some("2026-12-28"), "{day}");
            let hour = open_tags(&open, r#"type="time""#)[0];
            assert_eq!(attr(hour, "value"), Some("09:00"), "{hour}");
            for text in [
                ">Programar publicación</h2>",
                "Elegí cuándo se publica. Hasta esa hora solo la ves vos, en Programadas.",
                "Hora de Buenos Aires (GMT-3), la de la empresa.",
                "Se publica el martes 29 de diciembre, 09:00.",
                "Usar esta fecha</button>",
            ] {
                assert!(open.contains(text), "{text}: {open}");
            }
            assert_eq!((ui.field().as_str(), ui.action()), ("", "Publicar"));

            assert!(ui.take());
            assert_eq!(ui.field(), "2026-12-29T09:00");
            assert_eq!(ui.action(), "Programar");
            let used = html(ui);
            for text in [
                "Se publica el martes 29 de diciembre, 09:00<",
                "Cambiar</button>",
                "Quitar fecha</button>",
            ] {
                assert!(used.contains(text), "{text}: {used}");
            }
            assert!(!used.contains(OPEN_ID), "{used}");
            assert!(!used.contains(r#"role="dialog""#), "{used}");

            // It starts from the one in use; closed, that one stays.
            ui.ask();
            assert!(html(ui).contains(r#"value="09:00""#));
            ui.draft.hour.set("10:30".into());
            ui.open.set(false);
            assert_eq!(ui.field(), "2026-12-29T09:00");

            // Sent, the next one is published now.
            let sent = ui.sent();
            assert_eq!(sent.as_deref(), Some("martes 29 de diciembre, 09:00"));
            assert_eq!((ui.field(), ui.sent()), (String::new(), None));
            assert!(html(ui).contains("Programar</button>"));
        });
    }

    /// One that passed, a day before too, that very minute, or that is not
    /// whole is not used: it is said in the dialog, not by the browser, and
    /// its fields are marked and described by it, until they change.
    #[test]
    fn a_date_that_cannot_be_is_said_in_the_dialog() {
        for (day, hour, why) in [
            ("2026-12-27", "09:00", TIME_PAST),
            ("2026-12-28", "09:00", TIME_PAST),
            ("2026-12-28", "11:00", TIME_PAST),
            ("", "09:00", TIME_MISSING),
            ("2026-12-29", "", TIME_MISSING),
        ] {
            composer(|ui| {
                ui.ask();
                ui.draft.day.set(day.into());
                ui.draft.hour.set(hour.into());
                let before = html(ui);
                assert!(!before.contains(why), "not before it is used");
                assert!(!before.contains("aria-invalid"), "{before}");
                let form = open_tags(&before, "<form")[0];
                assert!(form.contains(" novalidate"), "{form}");
                assert!(!ui.take());
                assert_eq!(ui.field(), "", "{day} {hour}");
                let html = html(ui);
                let alert = html.find(r#"role="alert""#).expect("it is said");
                assert!(html[alert..].contains(why), "{html}");
                assert!(html.contains(r#"id="programar-error""#), "{html}");
                let marked = open_tags(&html, r#"aria-invalid="true""#);
                assert_eq!(marked.len(), 2, "{html}");
                for field in marked {
                    let by = attr(field, "aria-describedby");
                    assert_eq!(by, Some("programar-zona programar-error"), "{field}");
                    assert!(has_class(field, "border-danger"), "{field}");
                }
                assert!(!html.contains("Se publica el"), "{html}");
                ui.draft.forgive();
                ui.draft.day.set("2026-12-28".into());
                ui.draft.hour.set("11:01".into());
                assert!(ui.take(), "a minute from now");
            });
        }
    }

    /// On a phone, everything that is pressed is as big as a finger.
    #[test]
    fn it_is_as_big_as_a_finger_on_a_phone() {
        composer(|ui| {
            ui.at.set(Some(at("2026-12-29T09:00")));
            ui.ask();
            let html = html(ui);
            let named = |button: &&str| attr(button, "aria-label") != Some("Cerrar");
            let buttons: Vec<&str> = open_tags(&html, "<button");
            let buttons: Vec<&str> = buttons.into_iter().filter(named).collect();
            assert_eq!(buttons.len(), 4, "{html}");
            for button in buttons {
                assert!(has_class(button, "max-sm:h-11"), "{button}");
            }
        });
    }
}

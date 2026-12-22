//! Form controls (F0-13, issue #30).
//!
//! - [`TextField`], [`DateField`], [`SelectField`] and [`TextAreaField`]:
//!   a label (with `*` when required or "(opcional)" when optional), the
//!   control, an optional help line and an optional error message. The
//!   label points at the control (`for`/`id`); help, error and character
//!   counter are linked with `aria-describedby`; an error also sets
//!   `aria-invalid="true"`. Controls are 46 px tall with 16 px text;
//!   `hide_label` keeps the label for screen readers only, when the
//!   question is shown elsewhere (a drawer section heading).
//! - [`TextAreaField`] with `max_length` shows a "n/max" counter (counted
//!   like the browser's `maxlength`: UTF-16 units); [`TextField`] shows the
//!   same counter when it is also given `with_counter`.
//! - [`PasswordField`]: a password input with the button that shows it.
//! - [`Toggle`]: a `role="switch"` button with title and description at its
//!   left (README §2.6).
//! - [`RadioCardGroup`]: radio inputs styled as cards inside a
//!   `<fieldset>`/`<legend>`.
//!
//! Every control is bound to a signal the caller owns (`RwSignal`), so its
//! value is both read and written by the form. Ids are generated when not
//! given (see [`field_id`]) and are unique per render.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Id of a form control: `id` when given (and not blank), a fresh one
/// otherwise.
///
/// Fresh ids come from the hydration context when there is one, so the
/// server and the browser assign the same ids while hydrating (as they do
/// for resources); otherwise from a process-wide counter.
pub fn field_id(id: Option<String>) -> String {
    match id.filter(|id| !id.trim().is_empty()) {
        Some(id) => id,
        None => next_id(),
    }
}

fn next_id() -> String {
    #[cfg(any(feature = "ssr", feature = "hydrate"))]
    if let Some(shared) = Owner::current_shared_context() {
        // After hydration the browser context keeps counting too, but a
        // plain client-side context always answers 0: only trust it on the
        // server or while hydrating.
        if !shared.is_browser() || shared.during_hydration() {
            return format!("nx-{}", shared.next_id().into_inner());
        }
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("nx-f{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// `type` of a [`TextField`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputKind {
    /// `text`.
    #[default]
    Text,
    /// `email`.
    Email,
    /// `password`.
    Password,
    /// `tel`.
    Tel,
    /// `url`.
    Url,
    /// `number`.
    Number,
    /// `search`.
    Search,
    /// `time` (an hour of the day, `HH:MM`).
    Time,
}

impl InputKind {
    /// Value of the `type` attribute.
    pub const fn as_str(self) -> &'static str {
        match self {
            InputKind::Text => "text",
            InputKind::Email => "email",
            InputKind::Password => "password",
            InputKind::Tel => "tel",
            InputKind::Url => "url",
            InputKind::Number => "number",
            InputKind::Search => "search",
            InputKind::Time => "time",
        }
    }
}

/// Classes shared by inputs, selects and textareas (border color apart).
const CONTROL: &str = "w-full rounded-control border bg-surface px-3 text-base text-ink \
    placeholder:text-ink-subtle transition-colors \
    focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600 \
    disabled:cursor-not-allowed disabled:bg-surface-muted disabled:text-ink-subtle";

fn control_class(shape: &str, invalid: bool) -> String {
    let border = if invalid {
        "border-danger"
    } else {
        "border-line-strong"
    };
    format!("{CONTROL} {shape} {border}")
}

/// `*` for required fields, "(opcional)" for optional ones (README §2.7).
fn label_marks(optional: bool, required: bool) -> impl IntoView {
    view! {
        {required.then(|| view! { <span class="ml-0.5 text-danger" aria-hidden="true">"*"</span> })}
        {(optional && !required)
            .then(|| view! { <span class="ml-1 font-normal text-ink-muted">"(opcional)"</span> })}
    }
}

/// Joins the ids for `aria-describedby`; `None` when there are none.
fn join_ids(ids: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let ids: Vec<String> = ids.into_iter().flatten().collect();
    (!ids.is_empty()).then(|| ids.join(" "))
}

/// Current error message, if any (a blank message is no error).
fn current_error(error: MaybeProp<String>) -> Option<String> {
    error.get().filter(|e| !e.trim().is_empty())
}

/// The error line: red text with a warning icon, shown while there is one.
fn error_line(id: String, error: MaybeProp<String>) -> impl IntoView {
    move || {
        current_error(error).map(|message| {
            view! {
                <p id=id.clone() class="flex items-center gap-1 text-sm text-danger-fg">
                    <Icon name=IconName::TriangleAlert size=14 class="shrink-0"/>
                    {message}
                </p>
            }
        })
    }
}

/// Label, help and error of a single control, and the ids that link them.
struct Frame {
    id: String,
    label: String,
    help: Option<String>,
    error: MaybeProp<String>,
    optional: bool,
    required: bool,
    hide_label: bool,
}

impl Frame {
    fn new(
        id: Option<String>,
        label: String,
        help: Option<String>,
        error: MaybeProp<String>,
        optional: bool,
        required: bool,
    ) -> Self {
        Self {
            id: field_id(id),
            label,
            help: help.filter(|h| !h.trim().is_empty()),
            error,
            optional,
            required,
            hide_label: false,
        }
    }

    /// Keeps the label for screen readers only (the visible question is
    /// elsewhere, e.g. a [`super::drawer::DrawerSection`] heading).
    fn hidden_label(mut self, hide: bool) -> Self {
        self.hide_label = hide;
        self
    }

    fn help_id(&self) -> Option<String> {
        self.help.as_ref().map(|_| format!("{}-help", self.id))
    }

    fn error_id(&self) -> String {
        format!("{}-error", self.id)
    }

    fn count_id(&self) -> String {
        format!("{}-count", self.id)
    }

    /// Whether the control is currently invalid.
    fn invalid(&self) -> impl Fn() -> bool + Copy + Send + Sync + 'static {
        let error = self.error;
        move || current_error(error).is_some()
    }

    /// `aria-describedby` of the control: help, error (while shown) and
    /// `extra` (the counter).
    fn described_by(
        &self,
        extra: Option<String>,
    ) -> impl Fn() -> Option<String> + Send + Sync + 'static {
        let help = self.help_id();
        let error_id = self.error_id();
        let invalid = self.invalid();
        move || {
            join_ids([
                help.clone(),
                invalid().then(|| error_id.clone()),
                extra.clone(),
            ])
        }
    }

    /// Label on top, then the control, the help line (with the counter at
    /// its right) and the error.
    fn render(self, control: impl IntoView, counter: Option<AnyView>) -> impl IntoView {
        let help_id = self.help_id();
        let error_id = self.error_id();
        let footer = (self.help.is_some() || counter.is_some()).then(|| {
            view! {
                <div class="flex items-start justify-between gap-3">
                    {self.help.map(|help| view! {
                        <p id=help_id class="min-w-0 flex-1 text-sm text-ink-muted">{help}</p>
                    })}
                    {counter}
                </div>
            }
        });
        let label_class = if self.hide_label {
            "sr-only"
        } else {
            "text-sm font-medium text-ink"
        };
        view! {
            <div class="flex flex-col gap-1.5">
                <label for=self.id class=label_class>
                    {self.label}
                    {label_marks(self.optional, self.required)}
                </label>
                {control}
                {footer}
                {error_line(error_id, self.error)}
            </div>
        }
    }
}

/// One-line text input.
#[component]
pub fn TextField(
    /// Visible label.
    #[prop(into)]
    label: String,
    /// The value, read and written by the input.
    value: RwSignal<String>,
    /// `type` of the input.
    #[prop(optional)]
    kind: InputKind,
    /// Id of the input (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// `name` (for native form submission).
    #[prop(optional, into)]
    name: Option<String>,
    /// Placeholder.
    #[prop(optional, into)]
    placeholder: Option<String>,
    /// Help line under the input.
    #[prop(optional, into)]
    help: Option<String>,
    /// Error message; when present the input is `aria-invalid`.
    #[prop(optional, into)]
    error: MaybeProp<String>,
    /// Adds "(opcional)" to the label.
    #[prop(optional)]
    optional: bool,
    /// Sets `required` and marks the label with `*`.
    #[prop(optional)]
    required: bool,
    /// Keeps the label for screen readers only (the question is shown
    /// elsewhere, e.g. as a drawer section heading).
    #[prop(optional)]
    hide_label: bool,
    /// Disables the input.
    #[prop(optional, into)]
    disabled: Signal<bool>,
    /// `autocomplete` hint.
    #[prop(optional, into)]
    autocomplete: Option<String>,
    /// `maxlength`.
    #[prop(optional)]
    max_length: Option<usize>,
    /// Shows the "n/max" counter of `max_length` under the input.
    #[prop(optional)]
    with_counter: bool,
) -> impl IntoView {
    let frame = Frame::new(id, label, help, error, optional, required).hidden_label(hide_label);
    let invalid = frame.invalid();
    let count_id = (with_counter && max_length.is_some()).then(|| frame.count_id());
    let counter = max_length
        .zip(count_id.clone())
        .map(|(max, count_id)| counter_view(count_id, value, max));
    let control = view! {
        <input
            type=kind.as_str()
            id=frame.id.clone()
            name=name
            value=value.get_untracked()
            bind:value=value
            placeholder=placeholder
            autocomplete=autocomplete
            maxlength=max_length
            required=required
            disabled=move || disabled.get()
            aria-invalid=move || invalid().then_some("true")
            aria-describedby=frame.described_by(count_id)
            class=move || control_class("h-11.5", invalid())
        />
    };
    frame.render(control, counter)
}

/// A password input with the button that shows or hides what was typed
/// ("Mostrar la contraseña" / "Ocultar la contraseña", `aria-pressed`),
/// inside the control; label, help and error as [`TextField`]'s.
#[component]
pub fn PasswordField(
    /// Visible label.
    #[prop(into)]
    label: String,
    /// The value, read and written by the input.
    value: RwSignal<String>,
    /// Whether it is shown as text (the button toggles it).
    shown: RwSignal<bool>,
    /// Id of the input (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// `name` (for native form submission).
    #[prop(optional, into)]
    name: Option<String>,
    /// Placeholder.
    #[prop(optional, into)]
    placeholder: Option<String>,
    /// Help line under the input.
    #[prop(optional, into)]
    help: Option<String>,
    /// Error message; when present the input is `aria-invalid`.
    #[prop(optional, into)]
    error: MaybeProp<String>,
    /// Sets `required` and marks the label with `*`.
    #[prop(optional)]
    required: bool,
    /// `autocomplete` hint (`new-password` by default).
    #[prop(default = "new-password".into(), into)]
    autocomplete: String,
) -> impl IntoView {
    let frame = Frame::new(id, label, help, error, false, required);
    let invalid = frame.invalid();
    let control = view! {
        <div class=move || {
            let border = if invalid() { "border-danger" } else { "border-line-strong" };
            format!(
                "flex h-11.5 items-center gap-2 rounded-control border bg-surface px-3 \
                 focus-within:outline-2 focus-within:outline-brand-600 {border}"
            )
        }>
            <input
                type=move || if shown.get() { "text" } else { "password" }
                id=frame.id.clone()
                name=name
                value=value.get_untracked()
                bind:value=value
                placeholder=placeholder
                autocomplete=autocomplete
                required=required
                aria-invalid=move || invalid().then_some("true")
                aria-describedby=frame.described_by(None)
                class="h-full min-w-0 flex-1 border-0 bg-transparent text-base text-ink outline-none placeholder:text-ink-subtle"
            />
            <button
                type="button"
                class="-mr-1.5 inline-flex size-8 shrink-0 items-center justify-center rounded-control text-ink-muted transition-colors hover:bg-surface-muted hover:text-ink"
                aria-label=move || if shown.get() { "Ocultar la contraseña" } else { "Mostrar la contraseña" }
                aria-pressed=move || if shown.get() { "true" } else { "false" }
                on:click=move |_| shown.update(|shown| *shown = !*shown)
            >
                {move || {
                    let icon = if shown.get() { IconName::EyeOff } else { IconName::Eye };
                    view! { <Icon name=icon/> }
                }}
            </button>
        </div>
    };
    frame.render(control, None)
}

/// Native date input (`type="date"`); its display format (dd/mm/aaaa) is
/// the browser's, its value is ISO `aaaa-mm-dd`.
#[component]
pub fn DateField(
    /// Visible label.
    #[prop(into)]
    label: String,
    /// The value as `aaaa-mm-dd` (empty when unset).
    value: RwSignal<String>,
    /// Id of the input (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// `name` (for native form submission).
    #[prop(optional, into)]
    name: Option<String>,
    /// Earliest date (`aaaa-mm-dd`).
    #[prop(optional, into)]
    min: Option<String>,
    /// Latest date (`aaaa-mm-dd`).
    #[prop(optional, into)]
    max: Option<String>,
    /// Help line under the input.
    #[prop(optional, into)]
    help: Option<String>,
    /// Error message; when present the input is `aria-invalid`.
    #[prop(optional, into)]
    error: MaybeProp<String>,
    /// Adds "(opcional)" to the label.
    #[prop(optional)]
    optional: bool,
    /// Sets `required` and marks the label with `*`.
    #[prop(optional)]
    required: bool,
    /// Keeps the label for screen readers only (the question is shown
    /// elsewhere, e.g. as a drawer section heading).
    #[prop(optional)]
    hide_label: bool,
    /// Disables the input.
    #[prop(optional, into)]
    disabled: Signal<bool>,
) -> impl IntoView {
    let frame = Frame::new(id, label, help, error, optional, required).hidden_label(hide_label);
    let invalid = frame.invalid();
    let control = view! {
        <input
            type="date"
            id=frame.id.clone()
            name=name
            value=value.get_untracked()
            bind:value=value
            min=min
            max=max
            required=required
            disabled=move || disabled.get()
            aria-invalid=move || invalid().then_some("true")
            aria-describedby=frame.described_by(None)
            class=move || control_class("h-11.5", invalid())
        />
    };
    frame.render(control, None)
}

/// One choice of a [`SelectField`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    /// Submitted value.
    pub value: String,
    /// Visible text.
    pub label: String,
}

impl SelectOption {
    /// A choice with its value and visible text.
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Native `<select>`.
#[component]
pub fn SelectField(
    /// Visible label.
    #[prop(into)]
    label: String,
    /// Value of the selected option (empty: the placeholder).
    value: RwSignal<String>,
    /// The choices.
    options: Vec<SelectOption>,
    /// First, empty-valued option ("Seleccioná…").
    #[prop(optional, into)]
    placeholder: Option<String>,
    /// Id of the select (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// `name` (for native form submission).
    #[prop(optional, into)]
    name: Option<String>,
    /// Help line under the select.
    #[prop(optional, into)]
    help: Option<String>,
    /// Error message; when present the select is `aria-invalid`.
    #[prop(optional, into)]
    error: MaybeProp<String>,
    /// Adds "(opcional)" to the label.
    #[prop(optional)]
    optional: bool,
    /// Sets `required` and marks the label with `*`.
    #[prop(optional)]
    required: bool,
    /// Keeps the label for screen readers only (the question is shown
    /// elsewhere, e.g. as a drawer section heading).
    #[prop(optional)]
    hide_label: bool,
    /// Disables the select.
    #[prop(optional, into)]
    disabled: Signal<bool>,
    /// Drawn inside the control, at its left (a colour dot); the select
    /// leaves room for it.
    #[prop(optional, into)]
    leading: Option<ViewFn>,
) -> impl IntoView {
    let frame = Frame::new(id, label, help, error, optional, required).hidden_label(hide_label);
    let invalid = frame.invalid();
    let placeholder = placeholder.map(|text| {
        view! { <option value="" selected=move || value.with(String::is_empty)>{text}</option> }
    });
    let options = options
        .into_iter()
        .map(|option| {
            let this = option.value.clone();
            view! {
                <option value=option.value selected=move || value.with(|v| *v == this)>
                    {option.label}
                </option>
            }
        })
        .collect_view();
    let shape = if leading.is_some() {
        "h-11.5 appearance-none pr-11 pl-10"
    } else {
        "h-11.5 appearance-none pr-11"
    };
    let control = view! {
        <div class="relative">
            {leading.map(|leading| leading.run())}
            <select
                id=frame.id.clone()
                name=name
                prop:value=move || value.get()
                on:change=move |ev| value.set(event_target_value(&ev))
                required=required
                disabled=move || disabled.get()
                aria-invalid=move || invalid().then_some("true")
                aria-describedby=frame.described_by(None)
                class=move || control_class(shape, invalid())
            >
                {placeholder}
                {options}
            </select>
            <Icon
                name=IconName::ChevronDown
                size=16
                class="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-ink-muted"
            />
        </div>
    };
    frame.render(control, None)
}

/// Multi-line text with an optional "n/max" character counter.
#[component]
pub fn TextAreaField(
    /// Visible label.
    #[prop(into)]
    label: String,
    /// The value, read and written by the textarea.
    value: RwSignal<String>,
    /// `maxlength`; also shows the "n/max" counter.
    #[prop(optional)]
    max_length: Option<usize>,
    /// Visible rows.
    #[prop(default = 4)]
    rows: u32,
    /// Id of the textarea (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// `name` (for native form submission).
    #[prop(optional, into)]
    name: Option<String>,
    /// Placeholder.
    #[prop(optional, into)]
    placeholder: Option<String>,
    /// Help line under the textarea.
    #[prop(optional, into)]
    help: Option<String>,
    /// Error message; when present the textarea is `aria-invalid`.
    #[prop(optional, into)]
    error: MaybeProp<String>,
    /// Adds "(opcional)" to the label.
    #[prop(optional)]
    optional: bool,
    /// Sets `required` and marks the label with `*`.
    #[prop(optional)]
    required: bool,
    /// Keeps the label for screen readers only (the question is shown
    /// elsewhere, e.g. as a drawer section heading).
    #[prop(optional)]
    hide_label: bool,
    /// Disables the textarea.
    #[prop(optional, into)]
    disabled: Signal<bool>,
) -> impl IntoView {
    let frame = Frame::new(id, label, help, error, optional, required).hidden_label(hide_label);
    let invalid = frame.invalid();
    let count_id = max_length.map(|_| frame.count_id());
    let counter = max_length
        .zip(count_id.clone())
        .map(|(max, count_id)| counter_view(count_id, value, max));
    let control = view! {
        <textarea
            id=frame.id.clone()
            name=name
            rows=rows
            bind:value=value
            placeholder=placeholder
            maxlength=max_length
            required=required
            disabled=move || disabled.get()
            aria-invalid=move || invalid().then_some("true")
            aria-describedby=frame.described_by(count_id)
            class=move || control_class("min-h-24 resize-y py-2.5", invalid())
        >
            {value.get_untracked()}
        </textarea>
    };
    frame.render(control, counter)
}

/// Length as the browser's `maxlength` counts it (UTF-16 code units).
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The "n/max" line of a control that counts its characters.
fn counter_view(id: String, value: RwSignal<String>, max: usize) -> AnyView {
    view! {
        <p id=id class="ml-auto shrink-0 text-xs tabular-nums text-ink-muted">
            {move || format!("{}/{max}", value.with(|v| utf16_len(v)))}
        </p>
    }
    .into_any()
}

/// On/off switch with its title (and description) at the left.
#[component]
pub fn Toggle(
    /// Title; also the switch's accessible name.
    #[prop(into)]
    label: String,
    /// The state, read and written by the switch.
    checked: RwSignal<bool>,
    /// Grey line under the title.
    #[prop(optional, into)]
    description: Option<String>,
    /// Id of the switch (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// Submits `name=true|false` through a hidden input.
    #[prop(optional, into)]
    name: Option<String>,
    /// Disables the switch.
    #[prop(optional, into)]
    disabled: Signal<bool>,
) -> impl IntoView {
    let id = field_id(id);
    let label_id = format!("{id}-label");
    let description = description.filter(|d| !d.trim().is_empty());
    let description_id = description.as_ref().map(|_| format!("{id}-description"));
    let state = move || if checked.get() { "true" } else { "false" };
    view! {
        <div class="flex items-start justify-between gap-4">
            <div class="min-w-0">
                <label id=label_id.clone() for=id.clone() class="text-sm font-medium text-ink">
                    {label}
                </label>
                {description.map(|text| view! {
                    <p id=description_id.clone() class="mt-0.5 text-sm text-ink-muted">{text}</p>
                })}
            </div>
            <button
                type="button"
                role="switch"
                id=id
                aria-checked=state
                aria-labelledby=label_id
                aria-describedby=description_id.clone()
                disabled=move || disabled.get()
                on:click=move |_| checked.update(|on| *on = !*on)
                class=move || {
                    let track = if checked.get() { "bg-brand-600" } else { "bg-line-strong" };
                    format!(
                        "relative inline-flex h-6 w-11 shrink-0 items-center rounded-pill transition-colors \
                         focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 \
                         disabled:cursor-not-allowed disabled:opacity-50 {track}"
                    )
                }
            >
                <span
                    aria-hidden="true"
                    class=move || {
                        let at = if checked.get() { "translate-x-5.5" } else { "translate-x-0.5" };
                        format!("inline-block size-5 rounded-pill bg-surface shadow-card transition-transform {at}")
                    }
                ></span>
            </button>
            {name.map(|name| view! { <input type="hidden" name=name value=state/> })}
        </div>
    }
}

/// One choice of a [`RadioCardGroup`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadioCardOption {
    /// Submitted value.
    pub value: String,
    /// Title of the card.
    pub label: String,
    /// Grey explanation under the title.
    pub description: Option<String>,
}

impl RadioCardOption {
    /// A choice with its value and title.
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
        }
    }

    /// Adds the grey explanation.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// Radio group whose choices are cards (title + explanation).
#[component]
pub fn RadioCardGroup(
    /// Question of the group (`<legend>`).
    #[prop(into)]
    legend: String,
    /// Value of the chosen card (empty: none).
    value: RwSignal<String>,
    /// The choices.
    options: Vec<RadioCardOption>,
    /// `name` shared by the radios (generated when absent).
    #[prop(optional, into)]
    name: Option<String>,
    /// Help line under the legend.
    #[prop(optional, into)]
    help: Option<String>,
    /// Error message.
    #[prop(optional, into)]
    error: MaybeProp<String>,
    /// Adds "(opcional)" to the legend.
    #[prop(optional)]
    optional: bool,
    /// Sets `required` on the radios and marks the legend with `*`.
    #[prop(optional)]
    required: bool,
    /// Disables every radio.
    #[prop(optional, into)]
    disabled: Signal<bool>,
) -> impl IntoView {
    let name = field_id(name);
    let help = help.filter(|h| !h.trim().is_empty());
    let help_id = help.as_ref().map(|_| format!("{name}-help"));
    let error_id = format!("{name}-error");
    let described_by = {
        let help_id = help_id.clone();
        let error_id = error_id.clone();
        move || {
            join_ids([
                help_id.clone(),
                current_error(error).map(|_| error_id.clone()),
            ])
        }
    };
    let cards = options
        .into_iter()
        .enumerate()
        .map(|(i, option)| {
            let id = format!("{name}-{i}");
            let description_id = option
                .description
                .as_ref()
                .map(|_| format!("{id}-description"));
            let this = option.value.clone();
            let is_checked = move || value.with(|v| *v == this);
            let chosen = option.value.clone();
            let label_for = id.clone();
            view! {
                <label
                    for=label_for
                    class="flex cursor-pointer items-start gap-3 rounded-card border border-line bg-surface p-4 \
                           transition-colors hover:bg-surface-muted \
                           has-checked:border-brand-600 has-checked:bg-brand-50 \
                           has-focus-visible:outline-2 has-focus-visible:outline-brand-600 \
                           has-disabled:cursor-not-allowed has-disabled:opacity-60"
                >
                    <input
                        type="radio"
                        id=id
                        name=name.clone()
                        value=option.value
                        checked=is_checked.clone()
                        prop:checked=is_checked
                        on:change=move |_| value.set(chosen.clone())
                        required=required
                        disabled=move || disabled.get()
                        aria-describedby=description_id.clone()
                        class="mt-0.5 size-4 shrink-0 accent-brand-600"
                    />
                    <span class="min-w-0">
                        <span class="block text-sm font-semibold text-ink">{option.label}</span>
                        {option.description.map(|text| view! {
                            <span id=description_id class="mt-0.5 block text-sm text-ink-muted">{text}</span>
                        })}
                    </span>
                </label>
            }
        })
        .collect_view();
    view! {
        <fieldset aria-describedby=described_by class="flex flex-col gap-2">
            <legend class="mb-1 text-sm font-medium text-ink">
                {legend}
                {label_marks(optional, required)}
            </legend>
            {help.map(|help| view! { <p id=help_id class="text-sm text-ink-muted">{help}</p> })}
            <div class="grid gap-3">{cards}</div>
            {error_line(error_id, error)}
        </fieldset>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// Opening tag of the first element whose markup contains `marker`.
    fn tag_of<'a>(html: &'a str, marker: &str) -> &'a str {
        let at = html
            .find(marker)
            .unwrap_or_else(|| panic!("no {marker} in {html}"));
        let open = if marker.starts_with('<') {
            at
        } else {
            html[..at].rfind('<').unwrap()
        };
        let end = open + html[open..].find('>').unwrap();
        &html[open..=end]
    }

    /// Value of `attr` in `tag`, if present.
    fn attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
        let needle = format!(r#" {attr}=""#);
        let start = tag.find(&needle)? + needle.len();
        let len = tag[start..].find('"').unwrap();
        Some(&tag[start..start + len])
    }

    fn has_bool_attr(tag: &str, name: &str) -> bool {
        tag.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .any(|part| part == name || part.starts_with(&format!("{name}=")))
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    /// Text inside the element with `id` (up to its first child tag).
    fn text_of_id<'a>(html: &'a str, id: &str) -> &'a str {
        let tag = tag_of(html, &format!(r#"id="{id}""#));
        let start = html.find(tag).unwrap() + tag.len();
        let end = start + html[start..].find('<').unwrap();
        &html[start..end]
    }

    #[test]
    fn text_field_label_points_at_the_input() {
        let html = render(|| {
            view! { <TextField label="Nombre" value=RwSignal::new("Ana".to_owned()) name="nombre"/> }
        });

        let input = tag_of(&html, "<input");
        let id = attr(input, "id").unwrap_or_else(|| panic!("{input}"));
        assert!(!id.is_empty());
        let label = tag_of(&html, "<label");
        assert_eq!(attr(label, "for"), Some(id), "{html}");
        assert!(html.contains(">Nombre"), "{html}");
        assert_eq!(attr(input, "type"), Some("text"), "{input}");
        assert_eq!(attr(input, "value"), Some("Ana"), "{input}");
        assert_eq!(attr(input, "name"), Some("nombre"), "{input}");
        assert_eq!(attr(input, "aria-invalid"), None, "{input}");
        assert_eq!(attr(input, "aria-describedby"), None, "{input}");
        assert!(!has_bool_attr(input, "required"), "{input}");
        assert!(!html.contains("(opcional)"), "{html}");
        assert_has_classes(
            attr(input, "class").unwrap(),
            "h-11.5 w-full rounded-control border border-line-strong bg-surface \
             focus-visible:outline-brand-600",
        );
    }

    #[test]
    fn controls_are_46px_tall_with_16px_text() {
        let html = render(|| {
            view! {
                <TextField label="Nombre" value=RwSignal::new(String::new())/>
                <DateField label="Desde" value=RwSignal::new(String::new())/>
                <SelectField label="Tipo" value=RwSignal::new(String::new())
                    options=vec![SelectOption::new("a", "A")]/>
            }
        });

        for marker in [r#"type="text""#, r#"type="date""#, "<select"] {
            let class = attr(tag_of(&html, marker), "class").unwrap();
            assert_has_classes(class, "h-11.5 text-base");
            let classes: Vec<&str> = class.split_whitespace().collect();
            assert!(!classes.contains(&"h-10"), "{class}");
            assert!(!classes.contains(&"text-sm"), "{class}");
        }
        let area =
            render(|| view! { <TextAreaField label="Nota" value=RwSignal::new(String::new())/> });
        assert_has_classes(
            attr(tag_of(&area, "<textarea"), "class").unwrap(),
            "text-base",
        );
    }

    #[test]
    fn hidden_label_still_names_the_control() {
        let html = render(|| {
            view! {
                <SelectField label="¿Qué vas a pedir?" value=RwSignal::new(String::new())
                    hide_label=true id="tipo" options=vec![SelectOption::new("a", "A")]/>
                <DateField label="¿Qué día empezás?" value=RwSignal::new(String::new())
                    hide_label=true id="desde"/>
                <TextAreaField label="Comentario" value=RwSignal::new(String::new())
                    hide_label=true id="obs"/>
                <TextField label="Nombre" value=RwSignal::new(String::new())
                    hide_label=true id="nombre"/>
            }
        });

        for id in ["tipo", "desde", "obs", "nombre"] {
            let label = tag_of(&html, &format!(r#"for="{id}""#));
            assert!(label.starts_with("<label"), "{label}");
            assert_has_classes(attr(label, "class").unwrap(), "sr-only");
        }
        assert!(html.contains("¿Qué vas a pedir?"), "{html}");

        let shown =
            render(|| view! { <TextField label="Nombre" value=RwSignal::new(String::new())/> });
        let label = tag_of(&shown, "<label");
        assert!(
            !attr(label, "class").unwrap().contains("sr-only"),
            "{label}"
        );
    }

    #[test]
    fn text_field_help_is_linked_with_aria_describedby() {
        let html = render(|| {
            view! {
                <TextField label="Email" value=RwSignal::new(String::new()) kind=InputKind::Email
                    help="Te enviamos el recibo acá" placeholder="nombre@empresa.com"/>
            }
        });

        let input = tag_of(&html, "<input");
        let id = attr(input, "id").unwrap();
        let help_id = format!("{id}-help");
        assert_eq!(attr(input, "aria-describedby"), Some(help_id.as_str()));
        assert_eq!(text_of_id(&html, &help_id), "Te enviamos el recibo acá");
        assert_eq!(attr(input, "type"), Some("email"));
        assert_eq!(attr(input, "placeholder"), Some("nombre@empresa.com"));
    }

    #[test]
    fn optional_and_required_markers() {
        let html = render(|| {
            view! { <TextField label="Apodo" value=RwSignal::new(String::new()) optional=true/> }
        });
        assert!(html.contains("(opcional)"), "{html}");
        assert!(
            !has_bool_attr(tag_of(&html, "<input"), "required"),
            "{html}"
        );

        let html = render(|| {
            view! { <TextField label="Legajo" value=RwSignal::new(String::new()) required=true/> }
        });
        assert!(has_bool_attr(tag_of(&html, "<input"), "required"), "{html}");
        assert!(!html.contains("(opcional)"), "{html}");
        let star = tag_of(&html, ">*<");
        assert_eq!(attr(star, "aria-hidden"), Some("true"), "{html}");
    }

    #[test]
    fn error_sets_aria_invalid_and_is_described() {
        let html = render(|| {
            view! {
                <TextField label="CUIL" value=RwSignal::new("20-1".to_owned())
                    help="Con guiones" error="El CUIL no es válido"/>
            }
        });

        let input = tag_of(&html, "<input");
        let id = attr(input, "id").unwrap();
        assert_eq!(attr(input, "aria-invalid"), Some("true"), "{input}");
        assert_eq!(
            attr(input, "aria-describedby"),
            Some(format!("{id}-help {id}-error").as_str()),
            "{input}"
        );
        assert!(html.contains("El CUIL no es válido"), "{html}");
        assert!(tag_of(&html, &format!(r#"id="{id}-error""#)).contains("text-danger-fg"));
        assert_has_classes(attr(input, "class").unwrap(), "border-danger");
        assert!(
            !attr(input, "class").unwrap().contains("border-line-strong"),
            "{input}"
        );
    }

    #[test]
    fn blank_or_absent_error_is_no_error() {
        let html = render(|| {
            let error: Signal<Option<String>> = Signal::stored(None);
            view! { <TextField label="CUIL" value=RwSignal::new(String::new()) error=error/> }
        });
        let input = tag_of(&html, "<input");
        assert_eq!(attr(input, "aria-invalid"), None, "{input}");
        assert!(!html.contains("-error"), "{html}");
    }

    #[test]
    fn generated_ids_are_unique_and_explicit_ids_are_kept() {
        let html = render(|| {
            view! {
                <TextField label="A" value=RwSignal::new(String::new())/>
                <TextField label="B" value=RwSignal::new(String::new())/>
                <TextField label="C" value=RwSignal::new(String::new()) id="perfil-nombre"/>
            }
        });

        let ids: Vec<&str> = html
            .match_indices("<input")
            .map(|(at, _)| attr(tag_of(&html[at..], "<input"), "id").unwrap())
            .collect();
        assert_eq!(ids.len(), 3, "{html}");
        assert_ne!(ids[0], ids[1]);
        assert_eq!(ids[2], "perfil-nombre");
        assert!(html.contains(r#"for="perfil-nombre""#), "{html}");
    }

    #[test]
    fn text_field_disabled_and_maxlength() {
        let html = render(|| {
            view! {
                <TextField label="Código" value=RwSignal::new(String::new()) disabled=true max_length=10
                    autocomplete="off"/>
            }
        });
        let input = tag_of(&html, "<input");
        assert!(has_bool_attr(input, "disabled"), "{input}");
        assert_eq!(attr(input, "maxlength"), Some("10"));
        assert_eq!(attr(input, "autocomplete"), Some("off"));
    }

    #[test]
    fn textarea_counts_characters_against_max() {
        let html = render(|| {
            view! {
                <TextAreaField label="Observaciones" value=RwSignal::new("Ñandú".to_owned())
                    max_length=250 optional=true help="Contale a tu líder el motivo"/>
            }
        });

        let area = tag_of(&html, "<textarea");
        let id = attr(area, "id").unwrap();
        assert_eq!(attr(area, "maxlength"), Some("250"), "{area}");
        assert_eq!(attr(area, "rows"), Some("4"), "{area}");
        assert!(html.contains(">Ñandú</textarea>"), "{html}");
        assert_eq!(text_of_id(&html, &format!("{id}-count")), "5/250");
        assert_eq!(
            attr(area, "aria-describedby"),
            Some(format!("{id}-help {id}-count").as_str())
        );
        assert!(html.contains("(opcional)"), "{html}");
        assert_eq!(attr(tag_of(&html, "<label"), "for"), Some(id), "{html}");
    }

    #[test]
    fn textarea_counter_matches_browser_maxlength_units() {
        // Browsers count `maxlength` in UTF-16 code units: an emoji is 2.
        let html = render(|| {
            view! { <TextAreaField label="Nota" value=RwSignal::new("ok 😀".to_owned()) max_length=10/> }
        });
        let id = attr(tag_of(&html, "<textarea"), "id").unwrap();
        assert_eq!(text_of_id(&html, &format!("{id}-count")), "5/10");
    }

    #[test]
    fn textarea_without_max_has_no_counter() {
        let html = render(|| {
            view! { <TextAreaField label="Nota" value=RwSignal::new(String::new()) rows=6/> }
        });
        let area = tag_of(&html, "<textarea");
        assert_eq!(attr(area, "maxlength"), None);
        assert_eq!(attr(area, "rows"), Some("6"));
        assert!(!html.contains("-count"), "{html}");
    }

    #[test]
    fn text_field_counts_characters_only_when_asked() {
        let html = render(|| {
            view! {
                <TextField label="Nombre" value=RwSignal::new("Lunes a viernes".to_owned())
                    max_length=60 with_counter=true/>
            }
        });
        let input = tag_of(&html, "<input");
        let id = attr(input, "id").unwrap();
        assert_eq!(attr(input, "maxlength"), Some("60"), "{input}");
        assert_eq!(text_of_id(&html, &format!("{id}-count")), "15/60");
        assert_eq!(
            attr(input, "aria-describedby"),
            Some(format!("{id}-count").as_str())
        );

        // A maximum without `with_counter` stays silent.
        let html = render(|| {
            view! { <TextField label="Nombre" value=RwSignal::new(String::new()) max_length=60/> }
        });
        assert!(
            !html.contains("-count"),
            "no counter unless it is asked for: {html}"
        );
        let input = tag_of(&html, "<input");
        assert_eq!(attr(input, "aria-describedby"), None, "{input}");
    }

    #[test]
    fn select_marks_the_bound_option_as_selected() {
        let html = render(|| {
            view! {
                <SelectField label="Tipo de licencia" value=RwSignal::new("estudio".to_owned())
                    placeholder="Seleccioná un tipo" required=true
                    options=vec![
                        SelectOption::new("vacaciones", "Vacaciones"),
                        SelectOption::new("estudio", "Día de estudio"),
                    ]/>
            }
        });

        let select = tag_of(&html, "<select");
        let id = attr(select, "id").unwrap();
        assert_eq!(attr(tag_of(&html, "<label"), "for"), Some(id));
        assert!(has_bool_attr(select, "required"), "{select}");
        assert!(
            html.contains(r#"<option value="">Seleccioná un tipo</option>"#),
            "{html}"
        );
        assert!(!has_bool_attr(
            tag_of(&html, r#"value="vacaciones""#),
            "selected"
        ));
        assert!(has_bool_attr(
            tag_of(&html, r#"value="estudio""#),
            "selected"
        ));
        assert!(html.contains(">Día de estudio</option>"), "{html}");
        assert!(html.contains(r#"data-icon="chevron-down""#), "{html}");
    }

    #[test]
    fn select_draws_a_leading_adornment_inside_the_control() {
        let html = render(|| {
            view! {
                <SelectField label="Color" value=RwSignal::new("brand".to_owned())
                    leading=ViewFn::from(|| view! { <span data-adorno=""></span> })
                    options=vec![SelectOption::new("brand", "Azul")]/>
            }
        });
        let adornment = html.find("data-adorno").expect("the adornment");
        let select = html.find("<select").unwrap();
        // Inside the control's wrapper, before the select, and the select
        // leaves room for it.
        assert!(adornment < select, "{html}");
        assert!(
            html[..adornment].rfind(r#"<div class="relative">"#)
                > html[..adornment].rfind("<label"),
            "{html}"
        );
        assert_has_classes(attr(tag_of(&html, "<select"), "class").unwrap(), "pl-10");

        // Without one, the select keeps its own padding.
        let plain = render(|| {
            view! {
                <SelectField label="Color" value=RwSignal::new(String::new())
                    options=vec![SelectOption::new("brand", "Azul")]/>
            }
        });
        let class = attr(tag_of(&plain, "<select"), "class").unwrap();
        assert!(!class.split_whitespace().any(|c| c == "pl-10"), "{class}");
    }

    #[test]
    fn select_error_is_described() {
        let html = render(|| {
            view! {
                <SelectField label="Sede" value=RwSignal::new(String::new()) error="Elegí una sede"
                    options=vec![SelectOption::new("cba", "Córdoba")]/>
            }
        });
        let select = tag_of(&html, "<select");
        let id = attr(select, "id").unwrap();
        assert_eq!(attr(select, "aria-invalid"), Some("true"));
        assert_eq!(
            attr(select, "aria-describedby"),
            Some(format!("{id}-error").as_str())
        );
    }

    #[test]
    fn date_field_is_a_native_date_input() {
        let html = render(|| {
            view! {
                <DateField label="Desde" value=RwSignal::new("2026-12-04".to_owned())
                    min="2026-01-01" max="2026-12-31" required=true help="Primer día de la licencia"/>
            }
        });

        let input = tag_of(&html, "<input");
        let id = attr(input, "id").unwrap();
        assert_eq!(attr(input, "type"), Some("date"));
        assert_eq!(attr(input, "value"), Some("2026-12-04"));
        assert_eq!(attr(input, "min"), Some("2026-01-01"));
        assert_eq!(attr(input, "max"), Some("2026-12-31"));
        assert!(has_bool_attr(input, "required"));
        assert_eq!(attr(tag_of(&html, "<label"), "for"), Some(id));
        assert_eq!(
            attr(input, "aria-describedby"),
            Some(format!("{id}-help").as_str())
        );
    }

    #[test]
    fn toggle_is_a_labelled_switch() {
        let html = render(|| {
            view! {
                <Toggle label="Requiere aprobación" checked=RwSignal::new(false)
                    description="El líder aprueba cada solicitud"/>
            }
        });

        let switch = tag_of(&html, r#"role="switch""#);
        assert!(switch.starts_with("<button"), "{switch}");
        assert_eq!(attr(switch, "type"), Some("button"));
        assert_eq!(attr(switch, "aria-checked"), Some("false"));
        let id = attr(switch, "id").unwrap();
        assert_eq!(
            attr(switch, "aria-labelledby"),
            Some(format!("{id}-label").as_str())
        );
        assert_eq!(
            attr(switch, "aria-describedby"),
            Some(format!("{id}-description").as_str())
        );
        assert_eq!(
            text_of_id(&html, &format!("{id}-label")),
            "Requiere aprobación"
        );
        assert_eq!(
            text_of_id(&html, &format!("{id}-description")),
            "El líder aprueba cada solicitud"
        );
        assert_has_classes(
            attr(switch, "class").unwrap(),
            "rounded-pill bg-line-strong",
        );
        assert!(!html.contains(r#"type="hidden""#), "{html}");
    }

    #[test]
    fn toggle_on_and_hidden_input() {
        let html = render(|| {
            view! { <Toggle label="Activo" checked=RwSignal::new(true) name="activo" disabled=true/> }
        });

        let switch = tag_of(&html, r#"role="switch""#);
        assert_eq!(attr(switch, "aria-checked"), Some("true"));
        assert!(has_bool_attr(switch, "disabled"), "{switch}");
        assert_eq!(attr(switch, "aria-describedby"), None);
        assert_has_classes(attr(switch, "class").unwrap(), "rounded-pill");
        let hidden = tag_of(&html, r#"type="hidden""#);
        assert_eq!(attr(hidden, "name"), Some("activo"));
        assert_eq!(attr(hidden, "value"), Some("true"));
    }

    #[test]
    fn radio_cards_are_a_fieldset_of_radios() {
        let html = render(|| {
            view! {
                <RadioCardGroup legend="¿Quién aprueba?" value=RwSignal::new("lider".to_owned())
                    name="aprobador" required=true
                    options=vec![
                        RadioCardOption::new("lider", "Líder directo")
                            .with_description("La persona a la que reporta"),
                        RadioCardOption::new("rrhh", "Recursos humanos"),
                    ]/>
            }
        });

        assert!(html.starts_with("<fieldset"), "{html}");
        assert!(html.contains("¿Quién aprueba?"), "{html}");
        assert!(
            tag_of(&html, "¿Quién aprueba?").starts_with("<legend"),
            "{html}"
        );
        let radios: Vec<&str> = html
            .match_indices("<input")
            .map(|(at, _)| tag_of(&html[at..], "<input"))
            .filter(|tag| attr(tag, "type") == Some("radio"))
            .collect();
        assert_eq!(radios.len(), 2, "{html}");
        for radio in &radios {
            assert_eq!(attr(radio, "name"), Some("aprobador"), "{radio}");
            assert!(has_bool_attr(radio, "required"), "{radio}");
            let id = attr(radio, "id").unwrap();
            assert!(html.contains(&format!(r#"for="{id}""#)), "{html}");
        }
        assert_ne!(attr(radios[0], "id"), attr(radios[1], "id"));
        assert!(has_bool_attr(radios[0], "checked"), "{}", radios[0]);
        assert!(!has_bool_attr(radios[1], "checked"), "{}", radios[1]);
        let id0 = attr(radios[0], "id").unwrap();
        assert_eq!(
            attr(radios[0], "aria-describedby"),
            Some(format!("{id0}-description").as_str())
        );
        assert_eq!(
            text_of_id(&html, &format!("{id0}-description")),
            "La persona a la que reporta"
        );
        assert_eq!(attr(radios[1], "aria-describedby"), None);
        let card = tag_of(&html, &format!(r#"for="{id0}""#));
        assert_has_classes(
            attr(card, "class").unwrap(),
            "rounded-card border has-checked:border-brand-600 has-checked:bg-brand-50",
        );
    }

    #[test]
    fn radio_group_name_is_generated_and_help_error_described() {
        let html = render(|| {
            view! {
                <RadioCardGroup legend="Frecuencia" value=RwSignal::new(String::new())
                    help="Podés cambiarla después" error="Elegí una opción" optional=true
                    options=vec![RadioCardOption::new("mensual", "Mensual")]/>
            }
        });

        let fieldset = tag_of(&html, "<fieldset");
        let radio = tag_of(&html, r#"type="radio""#);
        let name = attr(radio, "name").unwrap();
        assert!(!name.is_empty());
        assert!(!has_bool_attr(radio, "checked"));
        assert_eq!(
            attr(fieldset, "aria-describedby"),
            Some(format!("{name}-help {name}-error").as_str())
        );
        assert_eq!(
            text_of_id(&html, &format!("{name}-help")),
            "Podés cambiarla después"
        );
        assert!(html.contains("Elegí una opción"), "{html}");
        assert!(html.contains("(opcional)"), "{html}");
    }

    #[test]
    fn a_password_field_shows_and_hides_what_was_typed() {
        let field = |shown: bool| {
            render(move || {
                view! {
                    <PasswordField
                        label="Contraseña"
                        value=RwSignal::new("Brisa-Lunes-42".to_owned())
                        shown=RwSignal::new(shown)
                        id="clave"
                        placeholder="Escribí una contraseña"
                        help="Al menos 8 caracteres."
                        required=true
                    />
                }
            })
        };
        let html = field(false);
        let input = tag_of(&html, "<input");
        assert!(input.contains(r#"type="password""#), "{input}");
        assert!(input.contains(r#"id="clave""#), "{input}");
        assert!(input.contains(" required"), "{input}");
        assert!(
            input.contains(r#"placeholder="Escribí una contraseña""#),
            "{input}"
        );
        assert!(
            input.contains(r#"aria-describedby="clave-help""#),
            "{input}"
        );
        assert!(html.contains(r#"<label for="clave""#), "{html}");
        let toggle = tag_of(&html, "aria-pressed");
        assert!(
            toggle.contains(r#"aria-label="Mostrar la contraseña""#),
            "{toggle}"
        );
        assert!(toggle.contains(r#"aria-pressed="false""#), "{toggle}");
        assert!(toggle.contains(r#"type="button""#), "{toggle}");
        assert!(html.contains(r#"data-icon="eye""#), "{html}");
        let html = field(true);
        let input = tag_of(&html, "<input");
        assert!(input.contains(r#"type="text""#), "{input}");
        let toggle = tag_of(&html, "aria-pressed");
        assert!(
            toggle.contains(r#"aria-label="Ocultar la contraseña""#),
            "{toggle}"
        );
        assert!(toggle.contains(r#"aria-pressed="true""#), "{toggle}");
        assert!(html.contains(r#"data-icon="eye-off""#), "{html}");
    }
}

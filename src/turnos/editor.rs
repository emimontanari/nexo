//! The create/edit drawer of a shift template (S10 of
//! `odd/tasks/asistencia.md`, issue #65): name, one of the six palette
//! colours, and the start and end hours. Errors stay inline, next to the
//! field they are about. Saving closes the drawer and bumps `refresh`.
//!
//! An end before the start is a valid night shift (it ends the next day);
//! an end equal to the start is refused, here and on the server.

use leptos::prelude::*;

use super::server::{create_shift_template, update_shift_template};
use super::types::{
    is_color, parse_time, ShiftInput, ShiftTemplate, COLOR_INVALID, COLORS, DEFAULT_COLOR,
    NAME_MAX, NAME_TAKEN, NAME_TOO_LONG, NAME_REQUIRED, SAME_START_END, TIME_INVALID,
};
use crate::ui::form::InputKind;
use crate::ui::{
    Drawer, DrawerFooter, DrawerSection, DrawerSubmit, TextField,
};

/// Id of the dialog.
const DRAWER_ID: &str = "turno-editor";
/// Shared `name` of the colour radios.
const COLOR_FIELD: &str = "turno-color";
/// Help of the two hour fields.
const RANGE_HELP: &str =
    "Si el fin es anterior al inicio, el turno termina al día siguiente.";

/// The drawer's values and state, shared with the page that opens it.
#[derive(Clone, Copy)]
pub struct EditorState {
    pub open: RwSignal<bool>,
    /// The template being edited (`None`: a new one).
    pub editing: RwSignal<Option<ShiftTemplate>>,
    pub name: RwSignal<String>,
    pub color: RwSignal<String>,
    pub start: RwSignal<String>,
    pub end: RwSignal<String>,
    pub name_error: RwSignal<Option<String>>,
    pub color_error: RwSignal<Option<String>>,
    pub time_error: RwSignal<Option<String>>,
    /// Any other server error, above the submit.
    pub form_error: RwSignal<Option<String>>,
    pub saving: RwSignal<bool>,
    /// Bumped on every opening: an answer for an older one is ignored.
    pub generation: RwSignal<u64>,
}

impl EditorState {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            editing: RwSignal::new(None),
            name: RwSignal::new(String::new()),
            color: RwSignal::new(DEFAULT_COLOR.to_owned()),
            start: RwSignal::new(String::new()),
            end: RwSignal::new(String::new()),
            name_error: RwSignal::new(None),
            color_error: RwSignal::new(None),
            time_error: RwSignal::new(None),
            form_error: RwSignal::new(None),
            saving: RwSignal::new(false),
            generation: RwSignal::new(0),
        }
    }

    fn reset(self, editing: Option<ShiftTemplate>) {
        let (name, color, start, end) = match &editing {
            Some(template) => (
                template.name.clone(),
                template.color.clone(),
                template.start_time.format("%H:%M").to_string(),
                template.end_time.format("%H:%M").to_string(),
            ),
            None => (
                String::new(),
                DEFAULT_COLOR.to_owned(),
                String::new(),
                String::new(),
            ),
        };
        self.name.set(name);
        self.color.set(color);
        self.start.set(start);
        self.end.set(end);
        self.editing.set(editing);
        for error in self.errors() {
            error.set(None);
        }
        self.saving.set(false);
        self.generation.update(|generation| *generation += 1);
        self.open.set(true);
    }

    /// Every inline error of the drawer.
    fn errors(self) -> [RwSignal<Option<String>>; 4] {
        [
            self.name_error,
            self.color_error,
            self.time_error,
            self.form_error,
        ]
    }

    /// Opens the drawer empty, for a new template.
    pub fn open_new(self) {
        self.reset(None);
    }

    /// Opens the drawer on `template`'s values.
    pub fn open_edit(self, template: ShiftTemplate) {
        self.reset(Some(template));
    }

    /// Both hours parse.
    fn time_fits(self) -> bool {
        self.start.with(|text| parse_time(text).is_ok())
            && self.end.with(|text| parse_time(text).is_ok())
    }

    /// The refused range: both hours parse and are the same minute.
    fn same_range(self) -> bool {
        let start = self.start.with(|text| parse_time(text).ok());
        let end = self.end.with(|text| parse_time(text).ok());
        matches!((start, end), (Some(start), Some(end)) if start == end)
    }

    /// Puts a server error next to its field, then moves the focus there
    /// (the submit was disabled while saving, so the focus was lost).
    fn show_error(self, message: String) {
        let target = error_focus(&message);
        match error_field(&message) {
            ErrorField::Name => self.name_error.set(Some(message)),
            ErrorField::Color => self.color_error.set(Some(message)),
            ErrorField::Time => self.time_error.set(Some(message)),
            ErrorField::Form => self.form_error.set(Some(message)),
        }
        // After the re-render (the submit is enabled again).
        request_animation_frame(move || {
            let found = document().query_selector(target).ok().flatten();
            if let Some(element) = found.and_then(|el| {
                leptos::wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::HtmlElement>(el).ok()
            }) {
                let _ = element.focus();
            }
        });
    }
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}

/// The part of the drawer a server error is about.
enum ErrorField {
    Name,
    Color,
    Time,
    /// Anything else: shown above the submit.
    Form,
}

fn error_field(message: &str) -> ErrorField {
    if [NAME_REQUIRED, NAME_TOO_LONG, NAME_TAKEN].contains(&message) {
        ErrorField::Name
    } else if message == COLOR_INVALID {
        ErrorField::Color
    } else if [TIME_INVALID, SAME_START_END].contains(&message) {
        ErrorField::Time
    } else {
        ErrorField::Form
    }
}

/// Where the focus goes after a failed save: the field the error is about
/// (the checked colour for the colour error), else the submit button.
fn error_focus(message: &str) -> &'static str {
    match error_field(message) {
        ErrorField::Name => "#turno-nombre",
        ErrorField::Color => r#"input[name="turno-color"]:checked"#,
        ErrorField::Time => "#turno-inicio",
        ErrorField::Form => r##"#turno-editor button[type="submit"]"##,
    }
}

/// The colour picker: a radio group of the six palette swatches, each
/// named for screen readers (arrow keys move between them, as in any radio
/// group).
#[component]
fn ColorPicker(state: EditorState) -> impl IntoView {
    let error_id = format!("{COLOR_FIELD}-error");
    let choices = COLORS
        .iter()
        .map(|color| {
            let checked = move || state.color.with(|token| token == color.token);
            view! {
                <label
                    title=color.label
                    class="flex h-11 cursor-pointer items-center justify-center gap-2 rounded-control border \
                        border-line bg-surface text-ink-muted transition-colors hover:bg-surface-muted \
                        has-checked:border-brand-600 has-checked:bg-brand-50 has-checked:text-brand-700 \
                        has-focus-visible:outline-2 has-focus-visible:outline-offset-2 \
                        has-focus-visible:outline-brand-600"
                >
                    <input
                        type="radio"
                        class="sr-only"
                        name=COLOR_FIELD
                        value=color.token
                        checked=checked
                        prop:checked=checked
                        on:change=move |_| {
                            state.color.set(color.token.to_owned());
                            state.color_error.set(None);
                        }
                    />
                    <span
                        aria-hidden="true"
                        data-turnos="muestra"
                        data-color=color.token
                        class=format!("inline-block size-4 rounded-pill {}", color.swatch)
                    ></span>
                    <span class="text-sm">{color.label}</span>
                </label>
            }
        })
        .collect_view();
    let described = move || {
        state
            .color_error
            .with(Option::is_some)
            .then(|| error_id.clone())
    };
    view! {
        <fieldset data-turnos="colores" aria-describedby=described>
            <legend class="mb-2 text-sm font-medium text-ink">"Color"</legend>
            <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">{choices}</div>
            {move || state.color_error.get().map(|text| view! {
                <p id=format!("{COLOR_FIELD}-error") class="mt-2 text-sm text-danger-fg">{text}</p>
            })}
        </fieldset>
    }
}

/// The drawer; `refresh` is bumped after a save.
#[component]
pub fn ShiftEditor(state: EditorState, refresh: RwSignal<i64>) -> impl IntoView {
    // A new answer about the name or the colour replaces the previous one.
    Effect::new(move |_| {
        state.name.track();
        state.name_error.set(None);
    });
    Effect::new(move |_| {
        state.start.track();
        state.end.track();
        state.time_error.set(None);
    });
    let valid = move || {
        state.name.with(|name| {
            let name = name.trim();
            !name.is_empty() && name.chars().count() <= NAME_MAX
        }) && state.color.with(|color| is_color(color))
            && state.time_fits()
            && !state.saving.get()
    };
    let submit = Callback::new(move |()| {
        if !valid() {
            return;
        }
        if state.same_range() {
            state.time_error.set(Some(SAME_START_END.to_owned()));
            return;
        }
        let input = ShiftInput {
            name: state.name.get_untracked(),
            color: state.color.get_untracked(),
            start_time: state.start.get_untracked(),
            end_time: state.end.get_untracked(),
        };
        let editing = state
            .editing
            .with_untracked(|e| e.as_ref().map(|t| t.id.to_string()));
        let generation = state.generation.get_untracked();
        for error in state.errors() {
            error.set(None);
        }
        state.saving.set(true);
        leptos::task::spawn_local(async move {
            let result = match editing {
                Some(id) => update_shift_template(id, input).await,
                None => create_shift_template(input).await.map(|_| ()),
            };
            // The catalog changed either way: the table re-fetches. The
            // drawer only reacts while it still shows the same opening.
            if result.is_ok() {
                refresh.try_update(|n| *n += 1);
            }
            if state.generation.try_get_untracked() != Some(generation)
                || state.open.try_get_untracked() != Some(true)
            {
                return;
            }
            state.saving.set(false);
            match result {
                Ok(()) => state.open.set(false),
                Err(err) => state.show_error(super::types::error_text(&err)),
            }
        });
    });
    let close = Callback::new(move |()| state.open.set(false));
    let name_error = Signal::derive(move || {
        state.name_error.get().or_else(|| {
            (state.name.with(|name| name.trim().chars().count()) > NAME_MAX)
                .then(|| NAME_TOO_LONG.to_owned())
        })
    });
    let time_error = Signal::derive(move || {
        state
            .time_error
            .get()
            .or_else(|| state.same_range().then(|| SAME_START_END.to_owned()))
    });
    let drawer = move || {
        let editing = state.editing.with(Option::is_some);
        let title = if editing {
            "Editar turno"
        } else {
            "Nuevo turno"
        };
        let action = if editing {
            "Guardar cambios"
        } else {
            "Crear turno"
        };
        view! {
            <Drawer open=state.open on_close=close title=title id=DRAWER_ID on_submit=submit>
                <DrawerSection>
                    <TextField
                        label="Nombre"
                        value=state.name
                        required=true
                        max_length=NAME_MAX
                        placeholder="Por ejemplo: Mañana"
                        error=name_error
                        id="turno-nombre"
                    />
                </DrawerSection>
                <DrawerSection>
                    <ColorPicker state/>
                </DrawerSection>
                <DrawerSection>
                    <div class="flex flex-col gap-3">
                        <div class="grid grid-cols-2 gap-3">
                            <TextField
                                label="Inicio"
                                value=state.start
                                kind=InputKind::Time
                                required=true
                                help=RANGE_HELP
                                error=time_error
                                id="turno-inicio"
                            />
                            <TextField
                                label="Fin"
                                value=state.end
                                kind=InputKind::Time
                                required=true
                                error=time_error
                                id="turno-fin"
                            />
                        </div>
                    </div>
                </DrawerSection>
                <DrawerFooter slot>
                    <div class="flex flex-col gap-2">
                        {move || state.form_error.get().map(|text| view! {
                            <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                                {text}
                            </p>
                        })}
                        <DrawerSubmit valid=Signal::derive(valid)>
                            {move || if state.saving.get() { "Guardando…" } else { action }}
                        </DrawerSubmit>
                    </div>
                </DrawerFooter>
            </Drawer>
        }
    };
    view! { {drawer} }
}

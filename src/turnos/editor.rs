//! The "Crear turno" / "Editar turno" panel of the repository (S10 and S14
//! of `odd/tasks/asistencia.md`): name, one of the six palette colours,
//! one or more time ranges ("+" adds another one: a split shift) and an
//! optional description of up to 250 characters, with "Descartar turno"
//! and the save button at the bottom. Errors stay inline, next to the
//! block they are about. Saving closes the panel and bumps `refresh`.
//!
//! An end before the start is a valid night range (it ends the next day);
//! an end equal to the start, or two ranges covering the same minute, are
//! refused here and on the server.

use leptos::prelude::*;

use super::server::{create_shift_template, update_shift_template};
use super::types::{
    color_of, is_color, normalize_description, parse_ranges, parse_time, RangeInput, ShiftInput,
    ShiftRanges, ShiftTemplate, COLORS, COLOR_INVALID, DEFAULT_COLOR, DESCRIPTION_MAX,
    DESCRIPTION_TOO_LONG, NAME_MAX, NAME_REQUIRED, NAME_TAKEN, NAME_TOO_LONG, RANGES_OVERLAP,
    RANGES_REQUIRED, SAME_START_END, TIME_INVALID,
};
use crate::ui::form::InputKind;
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Drawer, DrawerFooter, DrawerSection, Icon,
    IconButton, IconName, SelectField, SelectOption, TextAreaField, TextField,
};

/// Id of the dialog.
const DRAWER_ID: &str = "turno-editor";

/// What the editors say when what they edit is in use: the decision of
/// 11/12 is that an edit reaches those people at once, without publishing.
pub const IN_USE_SHIFT: &str =
    "Este turno ya está asignado. El cambio lo van a ver esas personas apenas lo guardes, sin \
     publicar.";
/// The same line for a shift pattern.
pub const IN_USE_PATTERN: &str =
    "Esta plantilla ya está asignada. El cambio lo van a ver esas personas apenas lo guardes, sin \
     publicar.";

/// The warning the two editors show while the item they edit is assigned.
#[component]
pub fn InUseWarning(text: &'static str) -> impl IntoView {
    view! {
        <p
            data-turnos="en-uso"
            role="status"
            class="flex items-start gap-3 rounded-control border-l-3 border-warning bg-warning-subtle p-4 text-sm font-semibold text-warning-fg"
        >
            <Icon name=IconName::TriangleAlert size=20 class="shrink-0"/>
            <span>{text}</span>
        </p>
    }
}

/// Id of the error line of the time ranges.
pub const RANGES_ERROR_ID: &str = "turno-horario-error";
/// Help of the "Horario" block.
pub const RANGE_HELP: &str = "Si la salida es anterior a la entrada, ese horario termina al día \
                              siguiente. Con + sumás otro horario al mismo turno.";

/// One time range of the panel, bound to its two inputs.
#[derive(Clone, Copy)]
pub struct RangeDraft {
    /// Stable key of the row (ids and `<For>`).
    pub key: u64,
    pub start: RwSignal<String>,
    pub end: RwSignal<String>,
}

/// The range rows of a form, with the owner their signals live in, so a row
/// added from a click is never disposed with the click's scope. Every editor
/// that edits a shift's hours (the repository's and the grid's) uses it.
#[derive(Clone, Copy)]
pub struct RangeList {
    owner: StoredValue<Owner>,
    next_key: StoredValue<u64>,
}

impl RangeList {
    pub fn new() -> Self {
        Self {
            owner: StoredValue::new(Owner::current().unwrap_or_default()),
            next_key: StoredValue::new(0),
        }
    }

    /// A new row with these values.
    pub fn draft(self, start: String, end: String) -> RangeDraft {
        let key = self.next_key.get_value();
        self.next_key.set_value(key + 1);
        self.owner.with_value(|owner| {
            owner.with(|| RangeDraft {
                key,
                start: RwSignal::new(start),
                end: RwSignal::new(end),
            })
        })
    }

    /// The rows of `ranges` as typed (`HH:MM`), in order.
    pub fn rows(self, ranges: &ShiftRanges) -> Vec<RangeDraft> {
        ranges
            .0
            .iter()
            .map(|range| {
                self.draft(
                    range.start.format("%H:%M").to_string(),
                    range.end.format("%H:%M").to_string(),
                )
            })
            .collect()
    }

    /// A single empty row: where a shift without ranges starts.
    pub fn empty_row(self) -> Vec<RangeDraft> {
        vec![self.draft(String::new(), String::new())]
    }

    /// Adds an empty row at the end.
    pub fn add(self, rows: RwSignal<Vec<RangeDraft>>) {
        let draft = self.draft(String::new(), String::new());
        rows.update(|rows| rows.push(draft));
    }

    /// Removes the row `key`; the last row always stays.
    pub fn remove(self, rows: RwSignal<Vec<RangeDraft>>, key: u64) {
        rows.update(|rows| {
            if rows.len() > 1 {
                rows.retain(|draft| draft.key != key);
            }
        });
    }

    /// What the rows hold, as the server takes it.
    pub fn inputs(rows: &[RangeDraft]) -> Vec<RangeInput> {
        rows.iter()
            .map(|draft| RangeInput {
                start: draft.start.get(),
                end: draft.end.get(),
            })
            .collect()
    }
}

impl Default for RangeList {
    fn default() -> Self {
        Self::new()
    }
}

/// The panel's values and state, shared with the page that opens it.
#[derive(Clone, Copy)]
pub struct EditorState {
    pub open: RwSignal<bool>,
    /// The shift being edited (`None`: a new one).
    pub editing: RwSignal<Option<ShiftTemplate>>,
    pub name: RwSignal<String>,
    pub color: RwSignal<String>,
    pub ranges: RwSignal<Vec<RangeDraft>>,
    pub description: RwSignal<String>,
    pub name_error: RwSignal<Option<String>>,
    pub color_error: RwSignal<Option<String>>,
    pub time_error: RwSignal<Option<String>>,
    pub description_error: RwSignal<Option<String>>,
    /// Any other server error, above the buttons.
    pub form_error: RwSignal<Option<String>>,
    pub saving: RwSignal<bool>,
    /// Bumped on every opening: an answer for an older one is ignored.
    pub generation: RwSignal<u64>,
    /// The rows of the hours and where their signals live.
    list: RangeList,
}

impl EditorState {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            editing: RwSignal::new(None),
            name: RwSignal::new(String::new()),
            color: RwSignal::new(DEFAULT_COLOR.to_owned()),
            ranges: RwSignal::new(Vec::new()),
            description: RwSignal::new(String::new()),
            name_error: RwSignal::new(None),
            color_error: RwSignal::new(None),
            time_error: RwSignal::new(None),
            description_error: RwSignal::new(None),
            form_error: RwSignal::new(None),
            saving: RwSignal::new(false),
            generation: RwSignal::new(0),
            list: RangeList::new(),
        }
    }

    fn reset(self, editing: Option<ShiftTemplate>) {
        let (name, color, description) = match &editing {
            Some(template) => (
                template.name.clone(),
                template.color.clone(),
                template.description.clone(),
            ),
            None => (String::new(), DEFAULT_COLOR.to_owned(), String::new()),
        };
        let ranges: Vec<RangeDraft> = match &editing {
            Some(template) if !template.ranges.0.is_empty() => self.list.rows(&template.ranges),
            _ => self.list.empty_row(),
        };
        self.name.set(name);
        self.color.set(color);
        self.ranges.set(ranges);
        self.description.set(description);
        self.editing.set(editing);
        for error in self.errors() {
            error.set(None);
        }
        self.saving.set(false);
        self.generation.update(|generation| *generation += 1);
        self.open.set(true);
    }

    /// Every inline error of the panel.
    fn errors(self) -> [RwSignal<Option<String>>; 5] {
        [
            self.name_error,
            self.color_error,
            self.time_error,
            self.description_error,
            self.form_error,
        ]
    }

    /// Opens the panel empty, for a new shift.
    pub fn open_new(self) {
        self.reset(None);
    }

    /// Opens the panel on `template`'s values.
    pub fn open_edit(self, template: ShiftTemplate) {
        self.reset(Some(template));
    }

    /// Adds an empty range row at the end.
    pub fn add_range(self) {
        self.list.add(self.ranges);
    }

    /// Removes the range row `key`; the last row always stays.
    pub fn remove_range(self, key: u64) {
        self.list.remove(self.ranges, key);
    }

    /// The ranges as typed, in order.
    fn range_inputs(self) -> Vec<RangeInput> {
        self.ranges.with(|rows| RangeList::inputs(rows))
    }

    /// Every hour of every range parses.
    fn times_fit(self) -> bool {
        self.range_inputs()
            .iter()
            .all(|range| parse_time(&range.start).is_ok() && parse_time(&range.end).is_ok())
    }

    /// What the ranges already break while typing: an equal range or an
    /// overlap (an hour not typed yet is no error).
    fn ranges_problem(self) -> Option<&'static str> {
        match parse_ranges(&self.range_inputs()) {
            Err(problem) if [SAME_START_END, RANGES_OVERLAP].contains(&problem) => Some(problem),
            _ => None,
        }
    }

    /// Puts a server error next to its block, then moves the focus there
    /// (the submit was disabled while saving, so the focus was lost).
    fn show_error(self, message: String) {
        let target = error_focus(&message);
        match error_field(&message) {
            ErrorField::Name => self.name_error.set(Some(message)),
            ErrorField::Color => self.color_error.set(Some(message)),
            ErrorField::Time => self.time_error.set(Some(message)),
            ErrorField::Description => self.description_error.set(Some(message)),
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

/// The part of the panel a server error is about.
enum ErrorField {
    Name,
    Color,
    Time,
    Description,
    /// Anything else: shown above the buttons.
    Form,
}

fn error_field(message: &str) -> ErrorField {
    if [NAME_REQUIRED, NAME_TOO_LONG, NAME_TAKEN].contains(&message) {
        ErrorField::Name
    } else if message == COLOR_INVALID {
        ErrorField::Color
    } else if [
        TIME_INVALID,
        SAME_START_END,
        RANGES_OVERLAP,
        RANGES_REQUIRED,
    ]
    .contains(&message)
    {
        ErrorField::Time
    } else if message == DESCRIPTION_TOO_LONG {
        ErrorField::Description
    } else {
        ErrorField::Form
    }
}

/// Where the focus goes after a failed save: the field the error is about
/// (the first hour for a range error), else the save button.
fn error_focus(message: &str) -> &'static str {
    match error_field(message) {
        ErrorField::Name => "#turno-nombre",
        ErrorField::Color => "#turno-color",
        ErrorField::Time => r#"[data-turnos="horarios"] input"#,
        ErrorField::Description => "#turno-descripcion",
        ErrorField::Form => r##"#turno-editor button[type="submit"]"##,
    }
}

/// The six colours as the select offers them, by their Nexo names.
pub fn color_options() -> Vec<SelectOption> {
    COLORS
        .iter()
        .map(|color| SelectOption::new(color.token, color.label))
        .collect()
}

/// The dot of the chosen colour, drawn inside the colour select.
pub fn color_dot(color: RwSignal<String>) -> ViewFn {
    ViewFn::from(move || {
        view! {
            <span
                aria-hidden="true"
                data-turnos="muestra"
                data-color=move || color.get()
                class=move || format!(
                    "pointer-events-none absolute top-1/2 left-3 block size-4.5 -translate-y-1/2 rounded-pill {}",
                    color_of(&color.get()).swatch
                )
            ></span>
        }
    })
}

/// One range row: entry and exit hours, and a remove button while the
/// shift has more than one range. Shared by every editor of a shift's
/// hours.
#[component]
pub fn RangeRow(
    rows: RwSignal<Vec<RangeDraft>>,
    draft: RangeDraft,
    /// Removes the row (the list decides whether the last one stays).
    on_remove: Callback<u64>,
    /// Prefix of the two ids (`turno`, `celda`).
    prefix: &'static str,
) -> impl IntoView {
    let key = draft.key;
    let removable = move || rows.with(|rows| rows.len() > 1);
    view! {
        <div data-turnos="rango" class="flex items-end gap-2">
            <div class="grid min-w-0 flex-1 grid-cols-2 gap-4">
                <TextField
                    label="Hora de entrada"
                    value=draft.start
                    kind=InputKind::Time
                    required=true
                    id=format!("{prefix}-entrada-{key}")
                />
                <TextField
                    label="Hora de salida"
                    value=draft.end
                    kind=InputKind::Time
                    required=true
                    id=format!("{prefix}-salida-{key}")
                />
            </div>
            {move || removable().then(|| view! {
                <IconButton
                    icon=IconName::X
                    label="Quitar este horario"
                    variant=ButtonVariant::Text
                    class="mb-1"
                    on:click=move |_| on_remove.run(key)
                />
            })}
        </div>
    }
}

/// The panel; `refresh` is bumped after a save.
#[component]
pub fn ShiftEditor(state: EditorState, refresh: RwSignal<i64>) -> impl IntoView {
    // A new answer about a block replaces the previous one.
    Effect::new(move |_| {
        state.name.track();
        state.name_error.set(None);
    });
    Effect::new(move |_| {
        state.range_inputs();
        state.time_error.set(None);
    });
    Effect::new(move |_| {
        state.description.track();
        state.description_error.set(None);
    });
    let valid = move || {
        state.name.with(|name| {
            let name = name.trim();
            !name.is_empty() && name.chars().count() <= NAME_MAX
        }) && state.color.with(|color| is_color(color))
            && state.times_fit()
            && state
                .description
                .with(|text| normalize_description(text).is_ok())
            && !state.saving.get()
    };
    let submit = Callback::new(move |()| {
        if !valid() {
            return;
        }
        if let Some(problem) = state.ranges_problem() {
            state.time_error.set(Some(problem.to_owned()));
            return;
        }
        let input = ShiftInput {
            name: state.name.get_untracked(),
            color: state.color.get_untracked(),
            ranges: state.range_inputs(),
            description: state.description.get_untracked(),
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
            // The repository changed either way: the list re-fetches. The
            // panel only reacts while it still shows the same opening.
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
    let remove_range = Callback::new(move |key: u64| state.remove_range(key));
    let name_error = Signal::derive(move || {
        state.name_error.get().or_else(|| {
            (state.name.with(|name| name.trim().chars().count()) > NAME_MAX)
                .then(|| NAME_TOO_LONG.to_owned())
        })
    });
    let color_error = Signal::derive(move || state.color_error.get());
    let description_error = Signal::derive(move || state.description_error.get());
    let time_error = move || {
        state
            .time_error
            .get()
            .or_else(|| state.ranges_problem().map(str::to_owned))
    };
    let drawer = move || {
        let editing = state.editing.with(Option::is_some);
        let title = if editing {
            "Editar turno"
        } else {
            "Crear turno"
        };
        let action = if editing {
            "Guardar cambios"
        } else {
            "Crear turno"
        };
        view! {
            <Drawer open=state.open on_close=close title=title id=DRAWER_ID on_submit=submit>
                {move || {
                    state
                        .editing
                        .with(|editing| editing.as_ref().is_some_and(|template| template.in_use))
                        .then(|| view! { <InUseWarning text=IN_USE_SHIFT/> })
                }}
                <DrawerSection>
                    <div class="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12.5rem]">
                        <TextField
                            label="Nombre del turno"
                            value=state.name
                            required=true
                            max_length=NAME_MAX
                            placeholder="Ej.: Turno mañana"
                            error=name_error
                            id="turno-nombre"
                        />
                        <SelectField
                            label="Color"
                            value=state.color
                            options=color_options()
                            error=color_error
                            leading=color_dot(state.color)
                            id="turno-color"
                        />
                    </div>
                </DrawerSection>
                <DrawerSection title="Horario" help=RANGE_HELP id="turno-horario">
                    <div data-turnos="horarios" class="flex flex-col gap-3">
                        <For each=move || state.ranges.get() key=|draft| draft.key let:draft>
                            <RangeRow rows=state.ranges draft on_remove=remove_range prefix="turno"/>
                        </For>
                    </div>
                    {move || time_error().map(|text| view! {
                        <p id=RANGES_ERROR_ID role="alert" class="text-sm text-danger-fg">{text}</p>
                    })}
                    <IconButton
                        icon=IconName::Plus
                        label="Agregar otro rango horario"
                        class="mt-2 self-center"
                        on:click=move |_| state.add_range()
                    />
                </DrawerSection>
                <DrawerSection>
                    <TextAreaField
                        label="Descripción"
                        value=state.description
                        max_length=DESCRIPTION_MAX
                        optional=true
                        rows=3
                        placeholder="Escribí una descripción"
                        error=description_error
                        id="turno-descripcion"
                    />
                </DrawerSection>
                <DrawerFooter slot>
                    <div class="flex flex-col gap-2">
                        {move || state.form_error.get().map(|text| view! {
                            <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                                {text}
                            </p>
                        })}
                        <div class="flex gap-4">
                            <Button
                                variant=ButtonVariant::Text
                                size=ButtonSize::Lg
                                class="flex-1"
                                on:click=move |_| close.run(())
                            >
                                "Descartar turno"
                            </Button>
                            <Button
                                kind=ButtonType::Submit
                                size=ButtonSize::Lg
                                class="flex-1"
                                disabled=Signal::derive(move || !valid())
                            >
                                {move || if state.saving.get() { "Guardando…" } else { action }}
                            </Button>
                        </div>
                    </div>
                </DrawerFooter>
            </Drawer>
        }
    };
    view! { {drawer} }
}

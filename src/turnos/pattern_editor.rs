//! The editor of a shift pattern ("Plantillas de turnos", S13 and S14 of
//! `odd/tasks/asistencia.md`, T4b; artboard `10-editor-de-plantilla.html`):
//! the name (60 characters, counted), the description (250, counted), the
//! numbered list of days — each one a shift of the company or a rest day —
//! and, at the side, the summary of the cycle: how long it is, how many
//! shifts and rest days it has and how many hours it adds up to.
//!
//! "Agregar turno" opens the picker of the company's active shifts and adds
//! the chosen one at the end of the cycle; "Agregar día de descanso" adds a
//! rest day. Every day can move up or down and be removed. Hours come from
//! the ranges of each shift ([`PatternShift`]), never from a second count.
//!
//! Errors stay inline, next to the field they are about, and the save button
//! writes the pattern through the same endpoints the list reads.

use leptos::prelude::*;

use super::editor::{InUseWarning, IN_USE_PATTERN};
use super::patterns::PANEL_HREF;
use super::server::{create_shift_pattern, update_shift_pattern};
use super::types::{
    color_of, error_text, hours_label, normalize_description, normalize_pattern_name,
    PatternDayInput, PatternInput, PatternShift, PatternTotals, ShiftPattern, ShiftTemplate,
    DESCRIPTION_MAX, DESCRIPTION_TOO_LONG, PATTERN_DAYS_MAX, PATTERN_DAYS_REQUIRED,
    PATTERN_DAYS_TOO_MANY, PATTERN_NAME_MAX, PATTERN_NAME_REQUIRED, PATTERN_NAME_TAKEN,
    PATTERN_NAME_TOO_LONG, PATTERN_SHIFT_NOT_FOUND,
};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Drawer, DrawerSection, Icon, IconButton, IconName,
    SearchInput, TextAreaField, TextField,
};

/// Id of the days' error line.
const DAYS_ERROR_ID: &str = "plantilla-dias-error";

/// One day of the cycle while it is being edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayDraft {
    /// Stable key of the row (its `<For>` identity).
    pub key: u64,
    /// The shift of the day; `None` is a rest day.
    pub shift: Option<PatternShift>,
}

/// The editor's values and state.
#[derive(Clone, Copy)]
pub struct PatternEditorState {
    pub name: RwSignal<String>,
    pub description: RwSignal<String>,
    pub days: RwSignal<Vec<DayDraft>>,
    pub name_error: RwSignal<Option<String>>,
    pub description_error: RwSignal<Option<String>>,
    pub days_error: RwSignal<Option<String>>,
    /// Any other server error, above the buttons.
    pub form_error: RwSignal<Option<String>>,
    pub saving: RwSignal<bool>,
    /// Bumped on every save attempt: an answer for an older one is ignored.
    pub generation: RwSignal<u64>,
    /// The picker of shifts.
    pub picker_open: RwSignal<bool>,
    pub picker_query: RwSignal<String>,
    /// Next key of a day row.
    next_key: StoredValue<u64>,
}

impl PatternEditorState {
    /// The editor on `pattern`'s values, or empty for a new one.
    pub fn new(pattern: Option<&ShiftPattern>) -> Self {
        let (name, description) = match pattern {
            Some(pattern) => (pattern.name.clone(), pattern.description.clone()),
            None => (String::new(), String::new()),
        };
        let days: Vec<DayDraft> = pattern
            .map(|pattern| {
                pattern
                    .days
                    .iter()
                    .enumerate()
                    .map(|(index, day)| DayDraft {
                        key: index as u64,
                        shift: day.shift.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            name: RwSignal::new(name),
            description: RwSignal::new(description),
            days: RwSignal::new(days.clone()),
            name_error: RwSignal::new(None),
            description_error: RwSignal::new(None),
            days_error: RwSignal::new(None),
            form_error: RwSignal::new(None),
            saving: RwSignal::new(false),
            generation: RwSignal::new(0),
            picker_open: RwSignal::new(false),
            picker_query: RwSignal::new(String::new()),
            next_key: StoredValue::new(days.len() as u64),
        }
    }

    /// A day row with a fresh key.
    fn draft(self, shift: Option<PatternShift>) -> DayDraft {
        let key = self.next_key.get_value();
        self.next_key.set_value(key + 1);
        DayDraft { key, shift }
    }

    /// Adds a rest day at the end of the cycle.
    pub fn add_rest_day(self) {
        let draft = self.draft(None);
        self.days.update(|days| days.push(draft));
        self.days_error.set(None);
    }

    /// Adds `shift` at the end of the cycle and closes the picker.
    pub fn add_shift(self, shift: ShiftTemplate) {
        let draft = self.draft(Some(PatternShift::of(&shift)));
        self.days.update(|days| days.push(draft));
        self.days_error.set(None);
        self.picker_open.set(false);
        self.picker_query.set(String::new());
    }

    /// Removes the day `key`.
    pub fn remove_day(self, key: u64) {
        self.days.update(|days| days.retain(|day| day.key != key));
    }

    /// Moves the day `key` one place up (`delta` -1) or down (+1); the ends
    /// stay where they are.
    pub fn move_day(self, key: u64, delta: i32) {
        self.days.update(|days| {
            let Some(index) = days.iter().position(|day| day.key == key) else {
                return;
            };
            let target = index as i32 + delta;
            if target < 0 || target as usize >= days.len() {
                return;
            }
            days.swap(index, target as usize);
        });
    }

    /// The days as typed, in order.
    pub fn day_inputs(self) -> Vec<PatternDayInput> {
        self.days.with(|days| {
            days.iter()
                .map(|day| match &day.shift {
                    Some(shift) => PatternDayInput::of(shift.id),
                    None => PatternDayInput::rest(),
                })
                .collect()
        })
    }

    /// What the cycle adds up to.
    pub fn totals(self) -> PatternTotals {
        let mut totals = PatternTotals::default();
        self.days.with(|days| {
            for day in days {
                match &day.shift {
                    Some(shift) => {
                        totals.shifts += 1;
                        totals.minutes += shift.minutes();
                    }
                    None => totals.rest_days += 1,
                }
            }
        });
        totals
    }

    /// Everything the server would refuse before the request: the name, the
    /// description and the days (all of them, in the server's own words).
    pub fn problem(self) -> Option<&'static str> {
        if let Err(message) = normalize_pattern_name(&self.name.get_untracked()) {
            return Some(message);
        }
        if let Err(message) = normalize_description(&self.description.get_untracked()) {
            return Some(message);
        }
        let days = self.days.with_untracked(Vec::len);
        if days == 0 {
            return Some(PATTERN_DAYS_REQUIRED);
        }
        if days > PATTERN_DAYS_MAX {
            return Some(PATTERN_DAYS_TOO_MANY);
        }
        None
    }

    /// Puts a server error next to the block it is about.
    fn show_error(self, message: String) {
        match error_field(&message) {
            ErrorField::Name => self.name_error.set(Some(message)),
            ErrorField::Description => self.description_error.set(Some(message)),
            ErrorField::Days => self.days_error.set(Some(message)),
            ErrorField::Form => self.form_error.set(Some(message)),
        }
    }
}

/// The part of the editor a server error is about.
enum ErrorField {
    Name,
    Description,
    Days,
    /// Anything else: shown above the buttons.
    Form,
}

fn error_field(message: &str) -> ErrorField {
    if [
        PATTERN_NAME_REQUIRED,
        PATTERN_NAME_TOO_LONG,
        PATTERN_NAME_TAKEN,
    ]
    .contains(&message)
    {
        ErrorField::Name
    } else if message == DESCRIPTION_TOO_LONG {
        ErrorField::Description
    } else if [
        PATTERN_DAYS_REQUIRED,
        PATTERN_DAYS_TOO_MANY,
        PATTERN_SHIFT_NOT_FOUND,
    ]
    .contains(&message)
    {
        ErrorField::Days
    } else {
        ErrorField::Form
    }
}

/// "7 días", "1 día".
fn cycle_label(days: usize) -> String {
    format!("{days} {}", if days == 1 { "día" } else { "días" })
}

/// One day of the cycle: its number, the shift it works (or the rest day)
/// and the buttons that move or remove it.
#[component]
fn DayRow(state: PatternEditorState, day: DayDraft) -> impl IntoView {
    let key = day.key;
    let index = move || {
        state
            .days
            .with(|days| days.iter().position(|d| d.key == key))
    };
    let number = move || index().map_or(0, |index| index + 1);
    let can_move_up = move || index().is_some_and(|index| index > 0);
    let can_move_down = move || index().is_some_and(|index| index + 1 < state.days.with(Vec::len));
    let content = match day.shift.clone() {
        Some(shift) => {
            let color = color_of(&shift.color);
            view! {
                <div
                    data-turnos="dia-turno"
                    data-color=shift.color.clone()
                    class=format!(
                        "flex min-h-13 flex-1 items-center gap-3 rounded-control border bg-surface px-3 py-1.5 {}",
                        color.border
                    )
                >
                    <div class="min-w-0 flex-1">
                        <p class="flex items-center gap-2 text-sm font-semibold text-ink">
                            <Icon name=IconName::List size=14 class="shrink-0"/>
                            <span class="truncate">{shift.name.clone()}</span>
                        </p>
                        <p class="text-xs tabular-nums text-ink-muted">
                            {shift.ranges.dashed()}
                        </p>
                    </div>
                    <span class="shrink-0 text-sm tabular-nums text-ink-muted">
                        {hours_label(shift.minutes())}
                    </span>
                </div>
            }
            .into_any()
        }
        None => view! {
            <div
                data-turnos="dia-descanso"
                class="flex min-h-13 flex-1 items-center justify-center gap-2 rounded-control border border-line bg-surface-muted px-3 py-1.5 text-sm font-semibold text-ink"
            >
                <Icon name=IconName::Bed size=16 class="shrink-0 text-ink-muted"/>
                "Día de descanso"
            </div>
        }
        .into_any(),
    };
    view! {
        <li data-turnos="dia" class="flex items-center gap-3">
            <span class="flex w-11 shrink-0 flex-col items-center justify-center rounded-control bg-surface-muted py-1">
                <small class="text-xs text-ink-muted">"Día"</small>
                <b class="text-base tabular-nums text-ink">{number}</b>
            </span>
            {content}
            <div class="flex shrink-0 items-center">
                <IconButton
                    icon=IconName::ChevronUp
                    label=format!("Mover el día {} arriba", number())
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    disabled=Signal::derive(move || !can_move_up())
                    on:click=move |_| state.move_day(key, -1)
                />
                <IconButton
                    icon=IconName::ChevronDown
                    label=format!("Mover el día {} abajo", number())
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    disabled=Signal::derive(move || !can_move_down())
                    on:click=move |_| state.move_day(key, 1)
                />
                <IconButton
                    icon=IconName::Trash
                    label=format!("Quitar el día {}", number())
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    on:click=move |_| state.remove_day(key)
                />
            </div>
        </li>
    }
}

/// The summary card of the cycle: how it looks, how long it is and what it
/// adds up to.
#[component]
fn SummaryCard(state: PatternEditorState) -> impl IntoView {
    let totals = Signal::derive(move || state.totals());
    view! {
        <section
            data-turnos="resumen"
            aria-labelledby="plantilla-resumen-titulo"
            class="flex flex-col gap-2 rounded-card border border-line bg-surface p-4"
        >
            <h2 id="plantilla-resumen-titulo" class="text-lg font-bold text-ink">"Resumen"</h2>
            <p class="text-sm text-ink-muted">"Así queda el ciclo."</p>
            <ol data-turnos="ciclo" aria-hidden="true" class="flex flex-wrap gap-1 py-2">
                <For each=move || state.days.get() key=|day| day.key let:day>
                    {
                        let class = match &day.shift {
                            Some(shift) => color_of(&shift.color).swatch,
                            None => "bg-line-strong",
                        };
                        view! {
                            <li class=format!("h-6 w-6 rounded-control border border-line {}", class)></li>
                        }
                    }
                </For>
            </ol>
            <dl class="flex flex-col gap-2 text-sm">
                <div>
                    <dt class="text-ink-muted">"Duración del ciclo"</dt>
                    <dd class="font-bold tabular-nums text-ink">
                        {move || cycle_label(totals.get().cycle())}
                    </dd>
                </div>
                <div>
                    <dt class="text-ink-muted">"Turnos"</dt>
                    <dd class="font-bold tabular-nums text-ink">
                        {move || totals.get().shifts}
                    </dd>
                </div>
                <div>
                    <dt class="text-ink-muted">"Días de descanso"</dt>
                    <dd class="font-bold tabular-nums text-ink">
                        {move || totals.get().rest_days}
                    </dd>
                </div>
                <div>
                    <dt class="text-ink-muted">"Horas de trabajo"</dt>
                    <dd class="font-bold tabular-nums text-ink">
                        {move || totals.get().hours()}
                    </dd>
                </div>
            </dl>
        </section>
    }
}

/// The picker of the shifts a day may really work, in a drawer: choosing one
/// adds it as the last day of the cycle. Only the company's active shifts are
/// offered, and only those a user may keep as a shift day: the seeded
/// rest-day marker (00:00–00:00) is never editable, so adding it would only
/// give a 0h "turno" that is a rest day ([`ShiftTemplate::editable`]).
#[component]
pub(super) fn ShiftPicker(state: PatternEditorState, shifts: Vec<ShiftTemplate>) -> impl IntoView {
    let active: Vec<ShiftTemplate> = shifts
        .into_iter()
        .filter(|shift| !shift.archived && shift.editable())
        .collect();
    let listed = active.clone();
    let available = Signal::derive(move || {
        let query = state.picker_query.get().trim().to_lowercase();
        listed
            .iter()
            .filter(|shift| query.is_empty() || shift.name.to_lowercase().contains(&query))
            .cloned()
            .collect::<Vec<ShiftTemplate>>()
    });
    let close = Callback::new(move |()| state.picker_open.set(false));
    view! {
        <Drawer open=state.picker_open on_close=close title="Agregar turno" id="plantilla-turnos">
            <DrawerSection title="Turnos" help="Elegí uno de los turnos activos de la empresa.">
                <SearchInput
                    value=state.picker_query
                    label="Buscar turnos por nombre"
                    placeholder="Buscar por nombre"
                />
                <div data-turnos="turnos-disponibles" class="flex flex-col gap-2">
                    {move || {
                        let rows = available.get();
                        if rows.is_empty() {
                            let empty = state.picker_query.with(|query| query.trim().to_string());
                            return view! {
                                <p class="rounded-control bg-surface px-4 py-3 text-sm text-ink-muted">
                                    {if empty.is_empty() {
                                        "Todavía no hay turnos activos.".to_owned()
                                    } else {
                                        format!("Ningún turno se llama como «{empty}».")
                                    }}
                                </p>
                            }
                            .into_any();
                        }
                        rows.into_iter()
                            .map(|shift| {
                                let color = color_of(&shift.color);
                                let hours = hours_label(shift.ranges.minutes());
                                let label = format!("Agregar {}", shift.name);
                                view! {
                                    <button
                                        type="button"
                                        data-turnos="turno-disponible"
                                        aria-label=label
                                        class=format!(
                                            "flex items-center justify-between gap-3 rounded-control border bg-surface px-3 py-2 text-left hover:bg-surface-muted {}",
                                            color.border
                                        )
                                        on:click=move |_| state.add_shift(shift.clone())
                                    >
                                        <span class="min-w-0">
                                            <b class="block truncate text-sm font-semibold text-ink">
                                                {shift.name.clone()}
                                            </b>
                                            <small class="block text-xs tabular-nums text-ink-muted">
                                                {shift.ranges.dashed()}
                                            </small>
                                        </span>
                                        <span class="shrink-0 text-sm tabular-nums text-ink-muted">
                                            {hours}
                                        </span>
                                    </button>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }}
                </div>
                <Button
                    icon=IconName::Plus
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    href="/admin/turnos?tab=turnos"
                >
                    "Crear turno"
                </Button>
            </DrawerSection>
        </Drawer>
    }
}

/// The editor of one pattern (`None`: a new one); `refresh` is bumped after a
/// save.
#[component]
pub(super) fn PatternEditor(
    pattern: Option<ShiftPattern>,
    shifts: Vec<ShiftTemplate>,
    refresh: RwSignal<i64>,
    /// What the page does after a save (the list it returns to); the app
    /// passes its navigation, so the editor itself needs no router.
    #[prop(optional)]
    on_saved: Option<Callback<()>>,
) -> impl IntoView {
    let editing = pattern;
    let state = PatternEditorState::new(editing.as_ref());
    let editing_id = editing.as_ref().map(|pattern| pattern.id.to_string());
    let in_use = editing.as_ref().is_some_and(|pattern| pattern.in_use);

    // A new answer about a block replaces the previous one.
    Effect::new(move |_| {
        state.name.track();
        state.name_error.set(None);
    });
    Effect::new(move |_| {
        state.description.track();
        state.description_error.set(None);
    });
    Effect::new(move |_| {
        state.days.track();
        state.days_error.set(None);
    });

    let submit = {
        let editing_id = editing_id.clone();
        Callback::new(move |()| {
            if state.saving.get_untracked() {
                return;
            }
            for error in [
                state.name_error,
                state.description_error,
                state.days_error,
                state.form_error,
            ] {
                error.set(None);
            }
            if let Some(message) = state.problem() {
                state.show_error(message.to_owned());
                return;
            }
            let input = PatternInput {
                name: state.name.get_untracked(),
                description: state.description.get_untracked(),
                days: state.day_inputs(),
            };
            let editing = editing_id.clone();
            state.generation.update(|n| *n += 1);
            let generation = state.generation.get_untracked();
            state.saving.set(true);
            leptos::task::spawn_local(async move {
                let result = match editing {
                    Some(id) => update_shift_pattern(id, input).await,
                    None => create_shift_pattern(input).await.map(|_| ()),
                };
                if result.is_ok() {
                    refresh.try_update(|n| *n += 1);
                }
                if state.generation.try_get_untracked() != Some(generation) {
                    return;
                }
                state.saving.set(false);
                match result {
                    Ok(()) => {
                        if let Some(on_saved) = on_saved {
                            on_saved.run(());
                        }
                    }
                    Err(err) => state.show_error(error_text(&err)),
                }
            });
        })
    };

    let title = if editing_id.is_some() {
        "Editar plantilla de turnos"
    } else {
        "Nueva plantilla de turnos"
    };
    let name_error = Signal::derive(move || {
        state.name_error.get().or_else(|| {
            (state.name.with(|name| name.trim().chars().count()) > PATTERN_NAME_MAX)
                .then(|| PATTERN_NAME_TOO_LONG.to_owned())
        })
    });
    let description_error = Signal::derive(move || state.description_error.get());
    let days_error = Signal::derive(move || {
        state.days_error.get().or_else(|| {
            let days = state.days.with(Vec::len);
            if days == 0 {
                Some(PATTERN_DAYS_REQUIRED.to_owned())
            } else if days > PATTERN_DAYS_MAX {
                Some(PATTERN_DAYS_TOO_MANY.to_owned())
            } else {
                None
            }
        })
    });
    view! {
        <div data-turnos="plantilla-editor">
            <div class="mt-7 mb-4 flex items-center gap-3">
                <IconButton
                    icon=IconName::ArrowLeft
                    label="Volver a Plantillas de turnos"
                    variant=ButtonVariant::Text
                    href=PANEL_HREF
                />
                // The page's one `<h1>` is "Repositorio de turnos".
                <h2 class="text-2xl font-bold text-ink">{title}</h2>
            </div>
            <div class="grid gap-4 lg:grid-cols-[minmax(0,1fr)_20rem] lg:items-start">
                <div class="flex flex-col gap-4">
                    {in_use.then(|| view! { <InUseWarning text=IN_USE_PATTERN/> })}
                    <section class="flex flex-col gap-2 rounded-card border border-line bg-surface p-4">
                        <TextField
                            label="Nombre de la plantilla"
                            value=state.name
                            required=true
                            max_length=PATTERN_NAME_MAX
                            with_counter=true
                            placeholder="Ej.: Lunes a viernes"
                            error=name_error
                            id="plantilla-nombre"
                        />
                    </section>
                    <section class="flex flex-col gap-2 rounded-card border border-line bg-surface p-4">
                        <TextAreaField
                            label="Descripción"
                            value=state.description
                            max_length=DESCRIPTION_MAX
                            rows=3
                            optional=true
                            placeholder="Contá de qué se trata el ciclo o a quién se aplica"
                            error=description_error
                            id="plantilla-descripcion"
                        />
                    </section>
                    <section
                        aria-labelledby="plantilla-dias-titulo"
                        class="flex flex-col gap-2 rounded-card border border-line bg-surface p-4"
                    >
                        <h2 id="plantilla-dias-titulo" class="text-base font-semibold text-ink">
                            "Días de la plantilla"
                        </h2>
                        <ol data-turnos="dias" class="flex flex-col gap-2">
                            <For
                                each=move || state.days.get()
                                key=move |day: &DayDraft| {
                                    let index = state
                                        .days
                                        .with(|days| days.iter().position(|d| d.key == day.key));
                                    (day.key, index)
                                }
                                let:day
                            >
                                <DayRow state day/>
                            </For>
                        </ol>
                        <p
                            id=DAYS_ERROR_ID
                            role="alert"
                            class=move || {
                                if days_error.get().is_some() {
                                    "text-sm text-danger-fg"
                                } else {
                                    "hidden"
                                }
                            }
                        >
                            {move || days_error.get().unwrap_or_default()}
                        </p>
                        <div class="flex flex-wrap gap-2">
                            <Button
                                icon=IconName::Bed
                                variant=ButtonVariant::Outline
                                size=ButtonSize::Sm
                                on:click=move |_| state.add_rest_day()
                            >
                                "Agregar día de descanso"
                            </Button>
                            <Button
                                icon=IconName::Plus
                                variant=ButtonVariant::Outline
                                size=ButtonSize::Sm
                                on:click=move |_| state.picker_open.set(true)
                            >
                                "Agregar turno"
                            </Button>
                        </div>
                    </section>
                </div>
                <SummaryCard state/>
            </div>
            <div class="mt-4 flex flex-col gap-2">
                {move || state.form_error.get().map(|text| view! {
                    <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                        {text}
                    </p>
                })}
                <div class="flex justify-end gap-2">
                    <Button variant=ButtonVariant::Text href=PANEL_HREF>"Volver"</Button>
                    <Button
                        class="min-w-50"
                        disabled=Signal::derive(move || state.saving.get())
                        on:click=move |_| submit.run(())
                    >
                        {move || if state.saving.get() { "Guardando…" } else { "Guardar plantilla" }}
                    </Button>
                </div>
            </div>
            <ShiftPicker state shifts/>
        </div>
    }
}

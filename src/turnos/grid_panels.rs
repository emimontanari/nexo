//! The side panels and the inline confirmation of the week of shifts
//! ([`super::grid`]): "Asignar" of an empty cell and "Asignar día de
//! descanso" (artboards `03-menus-de-celda.html#celda-vacia` and
//! `06-asignar-descanso-y-plantilla.html`), "Asignar turno"
//! (`05-asignar-turno.html`), "Asignar plantilla"
//! (`06-asignar-descanso-y-plantilla.html#plantilla`), "Detalle del turno"
//! and "Editar turno" (`04-detalle-y-edicion.html`), and the question before
//! publishing every change or removing a day.
//!
//! Every panel takes the people and the date of the cell it was opened from
//! (none and the week's Monday from the "+" menu). "Asignar turno" offers
//! the repository or a shift from scratch, repeating or not and including
//! holidays or not; "Asignar plantilla" offers the cycles with their counts
//! and hours, repeating by default and without holidays, as the reference
//! does; "Editar turno" changes the shift itself — a change the people
//! assigned to it see at once — and the rule of the day (its date, its
//! repetition, its holidays), which stays a draft; the panel says which is
//! which ([`IN_USE_EDIT`]) and both are saved in one server call.
//! Everything that is assigned or edited stays a draft until it is
//! published, except the shift's own fields.
//!
//! A leader gets these panels for their team (S15) but not the repository:
//! no shift from scratch, no "Crear plantilla", and "Editar turno" shows
//! the shift's own fields read-only ([`LEADER_EDIT`]) and changes only the
//! rule of the day.
//!
//! The detail says where the day comes from (a pattern, a manual entry), how
//! it repeats, whether it lands on holidays and whether it is a draft;
//! whoever writes the day publishes or discards its pending change from
//! there, or goes on to edit the shift.

use chrono::{Datelike, Days, Months, NaiveDate};
use leptos::prelude::*;
use uuid::Uuid;

use super::copy::{self, DuplicateInput};
use super::editor::{
    color_dot, color_options, InUseWarning, RangeDraft, RangeList, RangeRow, RANGES_ERROR_ID,
    RANGE_HELP,
};
use super::grid::{
    conflict_text, day_long, pending_ids, removal, shift_names, Act, CellKind, Confirm,
    EditDetails, GridState, Panel, Viewer,
};
use super::grid_filters::Period;
use super::patterns::NEW_HREF;
use super::schedule::{
    parse_date, DayRule, DaySchedule, EntryKind, Frequency, PatternAssignmentDetails,
    PatternAssignmentInput, RestDayInput, RuleOrigin, ScheduleRange, ScheduleShift,
    ShiftEntryDetails, ShiftEntryInput,
};
use super::types::{
    color_of, error_text, hours_label as shift_hours, is_color, normalize_description,
    normalize_name, parse_ranges, RangeInput, ShiftInput, ShiftPattern, ShiftRanges, ShiftTemplate,
    COLOR_INVALID, DEFAULT_COLOR, DESCRIPTION_MAX, DESCRIPTION_TOO_LONG, NAME_MAX, NAME_TOO_LONG,
    RANGES_OVERLAP, SAME_START_END,
};
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Chip, DateField, Drawer, DrawerFooter,
    DrawerSection, Icon, IconButton, IconName, SearchInput, SelectField, SelectOption, Skeleton,
    SkeletonKind, StatusPill, StatusTone, TextAreaField, TextField, Toggle,
};

// ---------------------------------------------------------------------------
// Text of the detail (pure)
// ---------------------------------------------------------------------------

/// Months as the detail writes a date ("09/DIC/2026").
const MONTHS: [&str; 12] = [
    "ENE", "FEB", "MAR", "ABR", "MAY", "JUN", "JUL", "AGO", "SEP", "OCT", "NOV", "DIC",
];

/// "09/DIC/2026".
pub fn date_label(day: NaiveDate) -> String {
    format!(
        "{:02}/{}/{}",
        day.day(),
        MONTHS[day.month0() as usize],
        day.year()
    )
}

/// Where a rule comes from, when it is a pattern.
pub fn origin_note(rule: &DayRule) -> Option<String> {
    match &rule.origin {
        RuleOrigin::Pattern { name, .. } if rule.shift.is_some() => {
            Some(format!("Este turno viene de la plantilla {name}."))
        }
        RuleOrigin::Pattern { name, .. } => {
            Some(format!("Este descanso viene de la plantilla {name}."))
        }
        _ => None,
    }
}

/// ", sin fecha de fin" or ", hasta el 31/12/2026".
fn until_text(until: Option<NaiveDate>) -> String {
    match until {
        None => "sin fecha de fin".to_owned(),
        Some(until) => format!("hasta el {}", until.format("%d/%m/%Y")),
    }
}

/// How a rule repeats.
pub fn recurrence_text(rule: &DayRule) -> String {
    match &rule.origin {
        RuleOrigin::Pattern { repeat: true, .. } => format!("Se repite {}", until_text(rule.until)),
        RuleOrigin::Pattern { length, .. } => {
            let days = if *length == 1 { "día" } else { "días" };
            format!("Un solo ciclo de {length} {days}, sin repetición")
        }
        RuleOrigin::Entry {
            frequency: Frequency::Daily,
            ..
        } => format!("Todos los días, {}", until_text(rule.until)),
        RuleOrigin::Entry {
            frequency: Frequency::Weekly,
            ..
        } => format!("Todas las semanas, {}", until_text(rule.until)),
        RuleOrigin::Entry { .. } | RuleOrigin::Legacy => "No se repite".to_owned(),
    }
}

/// Whether a rule lands on holidays.
pub fn holidays_text(rule: &DayRule) -> &'static str {
    if rule.include_holidays {
        "También se asigna en feriados"
    } else {
        "No se asigna en feriados"
    }
}

/// The fields of "Asignar día de descanso" as the server fn takes them: a
/// single day sends no repetition, and "Nunca" sends no end.
pub fn rest_input(
    people: &[Uuid],
    date: &str,
    repeat: bool,
    frequency: &str,
    ends_on_date: bool,
    until: &str,
) -> RestDayInput {
    RestDayInput {
        employee_ids: people.iter().map(Uuid::to_string).collect(),
        date: date.trim().to_owned(),
        frequency: if repeat {
            frequency.to_owned()
        } else {
            String::new()
        },
        until: if repeat && ends_on_date {
            until.trim().to_owned()
        } else {
            String::new()
        },
    }
}

/// "1 día", "6 días".
fn days_text(count: i64) -> String {
    if count == 1 {
        "1 día".to_owned()
    } else {
        format!("{count} días")
    }
}

/// "1 cambio", "3 cambios".
fn changes(count: i64) -> String {
    if count == 1 {
        "1 cambio".to_owned()
    } else {
        format!("{count} cambios")
    }
}

// ---------------------------------------------------------------------------
// The rest-day form
// ---------------------------------------------------------------------------

/// The repetition values of the rest-day form.
const DAILY: &str = "daily";
const WEEKLY: &str = "weekly";
const NEVER: &str = "never";
const ON_DATE: &str = "date";

/// The fields of "Asignar día de descanso". They live in the page's state,
/// so a refresh of the week does not empty an open form.
#[derive(Clone, Copy)]
pub struct RestForm {
    pub people: RwSignal<Vec<Uuid>>,
    /// The person just chosen in the list (it joins `people`).
    pub adding: RwSignal<String>,
    /// `AAAA-MM-DD`.
    pub date: RwSignal<String>,
    pub repeat: RwSignal<bool>,
    /// [`DAILY`] or [`WEEKLY`].
    pub frequency: RwSignal<String>,
    /// [`NEVER`] or [`ON_DATE`].
    pub ends: RwSignal<String>,
    /// `AAAA-MM-DD`, when it ends on a date.
    pub until: RwSignal<String>,
}

impl RestForm {
    pub fn new() -> Self {
        Self {
            people: RwSignal::new(Vec::new()),
            adding: RwSignal::new(String::new()),
            date: RwSignal::new(String::new()),
            repeat: RwSignal::new(false),
            frequency: RwSignal::new(WEEKLY.to_owned()),
            ends: RwSignal::new(NEVER.to_owned()),
            until: RwSignal::new(String::new()),
        }
    }

    /// A new form for `people` on `date`.
    pub fn reset(self, people: Vec<Uuid>, date: NaiveDate) {
        self.clear();
        self.people.set(people);
        self.date.set(date.format("%Y-%m-%d").to_string());
    }

    /// "Limpiar": nobody chosen and no repetition; the date stays.
    fn clear(self) {
        self.people.set(Vec::new());
        self.adding.set(String::new());
        self.repeat.set(false);
        self.frequency.set(WEEKLY.to_owned());
        self.ends.set(NEVER.to_owned());
        self.until.set(String::new());
    }

    /// Whether every required field is filled.
    fn valid(self) -> bool {
        !self.people.with(Vec::is_empty)
            && !self.date.with(|date| date.trim().is_empty())
            && (!self.repeat.get()
                || self.ends.get() != ON_DATE
                || !self.until.with(|until| until.trim().is_empty()))
    }

    /// What the server fn receives.
    fn input(self) -> RestDayInput {
        rest_input(
            &self.people.get_untracked(),
            &self.date.get_untracked(),
            self.repeat.get_untracked(),
            &self.frequency.get_untracked(),
            self.ends.get_untracked() == ON_DATE,
            &self.until.get_untracked(),
        )
    }
}

impl Default for RestForm {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Pieces shared by the panels
// ---------------------------------------------------------------------------

/// The error of the last action, inside an open panel.
fn panel_notice(state: GridState) -> impl IntoView {
    move || {
        state.notice.get().map(|text| {
            view! {
                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {text}
                </p>
            }
        })
    }
}

/// One read-only field of the detail: its label and its value.
fn field(label: &'static str, value: impl IntoView + 'static) -> impl IntoView {
    view! {
        <dl class="flex flex-col items-start gap-1 rounded-card bg-surface-muted p-4">
            <dt class="text-xs text-ink-muted">{label}</dt>
            <dd class="flex flex-wrap items-center gap-2 text-base font-semibold text-ink">{value}</dd>
        </dl>
    }
}

/// The name and the day of `key`, with the day itself.
fn day_of(
    range: StoredValue<ScheduleRange>,
    employee: Uuid,
    date: NaiveDate,
) -> Option<(String, DaySchedule)> {
    range.with_value(|range| {
        let name = range
            .people
            .iter()
            .find(|person| person.id == employee)?
            .name
            .clone();
        Some((name, range.day(employee, date)?.clone()))
    })
}

// ---------------------------------------------------------------------------
// The inline confirmation
// ---------------------------------------------------------------------------

/// The question before "Publicar (n)" or "Eliminar".
#[component]
pub fn Confirmation(range: StoredValue<ScheduleRange>, state: GridState) -> impl IntoView {
    move || {
        let Some(confirm) = state.confirm.get() else {
            return ().into_any();
        };
        let (title, detail, yes, danger, act) = match confirm {
            Confirm::PublishAll => {
                let drafts = range.with_value(|range| range.drafts);
                (
                    format!("¿Publicar {}?", changes(drafts)),
                    "Cada colaborador va a ver sus turnos publicados.".to_owned(),
                    "Sí, publicar",
                    false,
                    Some(Act::PublishAll),
                )
            }
            Confirm::Duplicate => {
                let Some((input, count)) = state.duplicate.preview.get() else {
                    return ().into_any();
                };
                if count == 0 {
                    (
                        "No hay días para cambiar".to_owned(),
                        "El destino ya tiene lo mismo, o lo que ves no tiene turnos ni \
                         descansos."
                            .to_owned(),
                        "Sí, duplicar",
                        false,
                        None,
                    )
                } else {
                    (
                        format!("¿Duplicar la planificación? Cambian {}.", days_text(count)),
                        "Se copian los turnos y descansos que ves en la grilla. Quedan en \
                         borrador: nadie los ve hasta que publiques."
                            .to_owned(),
                        "Sí, duplicar",
                        false,
                        Some(Act::Duplicate(input)),
                    )
                }
            }
            Confirm::Remove(key) => {
                let Some((name, day)) = day_of(range, key.employee, key.date) else {
                    return ().into_any();
                };
                let what = match CellKind::of(&day) {
                    CellKind::Rest => "el día de descanso".to_owned(),
                    _ => format!("el turno «{}»", shift_names(&day)),
                };
                let act = removal(&day);
                let detail = match &act {
                    Act::Remove { clear: Some(_), .. } => "Se quita solo este día: el resto de la \
                         repetición o de la plantilla sigue igual. Queda en borrador hasta que \
                         publiques."
                        .to_owned(),
                    _ if day.rules.iter().any(|rule| !rule.draft) => {
                        format!("Queda en borrador: {name} lo sigue viendo hasta que publiques.")
                    }
                    _ => "Todavía no se publicó, así que se borra.".to_owned(),
                };
                (
                    format!("¿Quitar {what} de {name} del {}?", day_long(day.date)),
                    detail,
                    "Sí, eliminar",
                    true,
                    Some(act),
                )
            }
        };
        let busy = Signal::derive(move || state.busy.get());
        let variant = if danger {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Primary
        };
        view! {
            <div
                data-turnos="confirmar"
                role="alertdialog"
                aria-labelledby="turnos-confirmar-titulo"
                aria-describedby="turnos-confirmar-detalle"
                class="mb-4 flex flex-col gap-3 rounded-card border border-line bg-surface p-4 shadow-card"
            >
                <div>
                    <p id="turnos-confirmar-titulo" class="text-sm font-semibold text-ink">{title}</p>
                    <p id="turnos-confirmar-detalle" class="text-sm text-ink-muted">{detail}</p>
                </div>
                <div class="flex flex-wrap justify-end gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.confirm.set(None)
                    >
                        "Volver"
                    </Button>
                    {act.map(|act| view! {
                        <Button
                            variant=variant
                            size=ButtonSize::Sm
                            disabled=busy
                            on:click=move |_| state.run(act.clone())
                        >
                            {yes}
                        </Button>
                    })}
                </div>
            </div>
        }
        .into_any()
    }
}

// ---------------------------------------------------------------------------
// "Asignar" of an empty cell
// ---------------------------------------------------------------------------

/// One option of the "Asignar" panel: what it assigns and what it does.
#[component]
fn AssignOption(
    icon: IconName,
    title: &'static str,
    help: &'static str,
    on_click: Callback<()>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="flex w-full items-center gap-3 rounded-card border border-line bg-surface p-4 text-left transition-colors hover:bg-canvas focus-visible:outline-2 focus-visible:outline-brand-600"
            on:click=move |_| on_click.run(())
        >
            <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-surface-muted text-ink">
                <Icon name=icon size=20/>
            </span>
            <span class="flex flex-1 flex-col">
                <span class="text-base font-semibold text-ink">{title}</span>
                <span class="text-sm text-ink-muted">{help}</span>
            </span>
            <Icon name=IconName::ChevronRight size=20 class="shrink-0 text-ink-muted"/>
        </button>
    }
}

/// The panel of an empty cell: assign a shift, a rest day or a pattern. A
/// day emptied by a change that is not published yet offers to publish or
/// discard it. Only RR.HH. is offered to create a shift.
#[component]
pub fn AssignPanel(
    viewer: Viewer,
    range: StoredValue<ScheduleRange>,
    state: GridState,
) -> impl IntoView {
    let open = Signal::derive(move || matches!(state.panel.get(), Panel::Assign(_)));
    let (shift_title, shift_help) = if viewer.repository() {
        (
            "Asignar o crear un turno",
            "Elegí uno del repositorio o armá uno nuevo para esta persona.",
        )
    } else {
        (
            "Asignar un turno",
            "Elegí uno del repositorio para esta persona.",
        )
    };
    view! {
        <Drawer open on_close=move |_| state.close() title="Asignar" id="turnos-asignar-panel">
            {move || {
                let Panel::Assign(key) = state.panel.get() else {
                    return ().into_any();
                };
                let pending = range
                    .with_value(|range| range.day(key.employee, key.date).map(pending_ids))
                    .unwrap_or_default();
                let pending = (!pending.is_empty()).then(|| {
                    let publish = pending.clone();
                    let busy = Signal::derive(move || state.busy.get());
                    view! {
                        <div class="flex flex-col gap-3 rounded-card bg-surface-muted p-4">
                            <p class="text-sm text-ink">"Este día tiene un cambio sin publicar."</p>
                            <div class="flex flex-wrap gap-2">
                                <Button
                                    variant=ButtonVariant::Outline
                                    size=ButtonSize::Sm
                                    disabled=busy
                                    on:click=move |_| state.run(Act::Discard(pending.clone()))
                                >
                                    "Descartar cambio"
                                </Button>
                                <Button
                                    size=ButtonSize::Sm
                                    disabled=busy
                                    on:click=move |_| state.run(Act::Publish(publish.clone()))
                                >
                                    "Publicar turno"
                                </Button>
                            </div>
                        </div>
                    }
                });
                view! {
                    <AssignOption
                        icon=IconName::CalendarDays
                        title=shift_title
                        help=shift_help
                        on_click=Callback::new(move |()| {
                            state.open_shift(vec![key.employee], key.date);
                        })
                    />
                    <AssignOption
                        icon=IconName::Bed
                        title="Asignar día de descanso"
                        help="Marcá este día como franco para esta persona."
                        on_click=Callback::new(move |()| {
                            state.open_rest(vec![key.employee], key.date);
                        })
                    />
                    <AssignOption
                        icon=IconName::LayoutList
                        title="Asignar plantilla"
                        help="Aplicale un ciclo de turnos a esta persona."
                        on_click=Callback::new(move |()| {
                            state.open_pattern(vec![key.employee], key.date);
                        })
                    />
                    {move || state.clipboard.with(Option::is_some).then(|| view! {
                        <AssignOption
                            icon=IconName::Clipboard
                            title="Pegar lo copiado"
                            help="Este día queda igual al que copiaste, en borrador."
                            on_click=Callback::new(move |()| {
                                if let Some(act) = state.paste_act(vec![key]) {
                                    state.run(act);
                                }
                            })
                        />
                    })}
                    {pending}
                }
                .into_any()
            }}
            {panel_notice(state)}
        </Drawer>
    }
}

// ---------------------------------------------------------------------------
// "Asignar día de descanso"
// ---------------------------------------------------------------------------

/// The rest-day form: who, which date and, optionally, how it repeats.
#[component]
pub fn RestPanel(range: StoredValue<ScheduleRange>, state: GridState) -> impl IntoView {
    let form = state.rest;
    let open = Signal::derive(move || state.panel.get() == Panel::Rest);
    let can_send = Signal::derive(move || form.valid() && !state.busy.get());
    let repetition = move || {
        form.repeat.get().then(|| {
            view! {
                <SelectField
                    label="Frecuencia"
                    value=form.frequency
                    options=vec![
                        SelectOption::new(DAILY, "Todos los días"),
                        SelectOption::new(WEEKLY, "Todas las semanas"),
                    ]
                    id="turnos-descanso-frecuencia"
                />
                <SelectField
                    label="Terminar repetición"
                    value=form.ends
                    options=vec![
                        SelectOption::new(NEVER, "Nunca"),
                        SelectOption::new(ON_DATE, "En una fecha"),
                    ]
                    id="turnos-descanso-fin"
                />
                {move || (form.ends.get() == ON_DATE).then(|| view! {
                    <DateField
                        label="Fecha de fin"
                        value=form.until
                        min=form.date.get_untracked()
                        required=true
                        id="turnos-descanso-hasta"
                    />
                })}
            }
        })
    };
    view! {
        <Drawer
            open
            on_close=move |_| state.close()
            title="Asignar día de descanso"
            id="turnos-descanso"
            on_submit=move |_| {
                if form.valid() {
                    state.run(Act::Rest(form.input()));
                }
            }
        >
            <DrawerSection title="Colaboradores" id="turnos-descanso-colaboradores">
                <PeopleField
                    people=form.people
                    adding=form.adding
                    range
                    id="turnos-descanso-agregar"
                />
            </DrawerSection>
            <DrawerSection title="Fecha" id="turnos-descanso-dia">
                <DateField
                    label="Fecha"
                    hide_label=true
                    value=form.date
                    required=true
                    id="turnos-descanso-fecha"
                />
            </DrawerSection>
            <DrawerSection title="Recurrencia" id="turnos-descanso-recurrencia">
                <Toggle
                    label="Repetir día de descanso"
                    description="Se vuelve a asignar solo, con la frecuencia que elijas."
                    checked=form.repeat
                    id="turnos-descanso-repetir"
                />
                {repetition}
            </DrawerSection>
            {panel_notice(state)}
            <DrawerFooter slot>
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        on:click=move |_| form.clear()
                    >
                        "Limpiar"
                    </Button>
                    <Button
                        kind=ButtonType::Submit
                        size=ButtonSize::Lg
                        class="flex-1"
                        disabled=Signal::derive(move || !can_send.get())
                    >
                        "Asignar"
                    </Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

// ---------------------------------------------------------------------------
// "Detalle del turno"
// ---------------------------------------------------------------------------

/// The detail of a filled cell; RR.HH. and the leader of the person publish
/// or discard its pending change from the footer.
#[component]
pub fn DetailPanel(
    viewer: Viewer,
    range: StoredValue<ScheduleRange>,
    state: GridState,
) -> impl IntoView {
    let open = Signal::derive(move || matches!(state.panel.get(), Panel::Detail(_)));
    let pending = move || match state.panel.get() {
        Panel::Detail(key) => range
            .with_value(|range| range.day(key.employee, key.date).map(pending_ids))
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let actions = move || {
        let Panel::Detail(key) = state.panel.get() else {
            return ().into_any();
        };
        let ids = pending();
        let busy = Signal::derive(move || state.busy.get());
        let pending_change = (viewer.publishes() && !ids.is_empty()).then(|| {
            let publish = ids.clone();
            view! {
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        disabled=busy
                        on:click=move |_| state.run(Act::Discard(ids.clone()))
                    >
                        "Descartar cambio"
                    </Button>
                    <Button
                        size=ButtonSize::Lg
                        class="flex-1"
                        disabled=busy
                        on:click=move |_| state.run(Act::Publish(publish.clone()))
                    >
                        "Publicar turno"
                    </Button>
                </div>
            }
        });
        let edit = viewer.writes().then(|| {
            let editable = range
                .with_value(|range| range.day(key.employee, key.date).cloned())
                .filter(|day| editable_rule(day).is_some());
            editable.map(|day| {
                view! {
                    <Button
                        size=ButtonSize::Lg
                        class="w-full"
                        on:click=move |_| state.open_edit(&day)
                    >
                        "Editar turno"
                    </Button>
                }
            })
        });
        view! {
            <div class="flex flex-col gap-2">
                {pending_change}
                {edit}
            </div>
        }
        .into_any()
    };
    view! {
        <Drawer open on_close=move |_| state.close() title="Detalle del turno" id="turnos-detalle">
            {move || {
                let Panel::Detail(key) = state.panel.get() else {
                    return ().into_any();
                };
                match day_of(range, key.employee, key.date) {
                    Some((name, day)) => view! { <DayDetail name day/> }.into_any(),
                    None => ().into_any(),
                }
            }}
            {panel_notice(state)}
            <DrawerFooter slot>{actions}</DrawerFooter>
        </Drawer>
    }
}

/// What a day holds, rule by rule: where it comes from, the shift, who and
/// when, its hours, whether it is published, and how it repeats.
#[component]
pub fn DayDetail(name: String, day: DaySchedule) -> impl IntoView {
    let conflict = day.conflicts().then(|| {
        view! {
            <p class="flex items-center gap-3 rounded-control bg-danger-subtle p-4 text-sm font-semibold text-danger-fg">
                <Icon name=IconName::TriangleAlert size=20 class="shrink-0"/>
                {conflict_text(&day)}
            </p>
        }
    });
    let rules: Vec<(DayRule, bool)> = day
        .rules
        .iter()
        .map(|rule| (rule.clone(), false))
        .chain(day.removed.iter().map(|rule| (rule.clone(), true)))
        .collect();
    let date = day.date;
    let blocks = rules
        .into_iter()
        .enumerate()
        .map(|(index, (rule, removing))| {
            let note = origin_note(&rule).map(|note| {
                view! {
                    <p class="flex items-center gap-3 rounded-control border-l-3 border-info bg-info-subtle p-4 font-semibold text-info-fg">
                        <Icon name=IconName::Info size=20 class="shrink-0"/>
                        {note}
                    </p>
                }
            });
            let what = match &rule.shift {
                Some(shift) => name_and_color(shift).into_any(),
                None => {
                    let kind = match rule.origin {
                        RuleOrigin::Entry {
                            kind: EntryKind::Empty,
                            ..
                        } => "Sin turno",
                        _ => "Día de descanso",
                    };
                    field("Tipo de día", kind).into_any()
                }
            };
            let who = (index == 0).then(|| {
                view! {
                    {field("Colaboradores", view! {
                        <span class="inline-flex h-10 items-center rounded-control border border-brand-100 bg-brand-50 px-3 text-base font-semibold text-brand-700">
                            {name.clone()}
                        </span>
                    })}
                    {field("Fecha del turno", date_label(date))}
                }
            });
            let hours = rule.shift.as_ref().map(hours_field);
            let description = rule.shift.as_ref().and_then(description_field);
            let status = if removing {
                view! { <StatusPill tone=StatusTone::Warning>"Se quita al publicar"</StatusPill> }
                    .into_any()
            } else if rule.draft {
                view! { <StatusPill tone=StatusTone::Neutral>"Borrador"</StatusPill> }.into_any()
            } else {
                view! { <StatusPill tone=StatusTone::Success>"Publicado"</StatusPill> }.into_any()
            };
            let (heading, help) = match rule.origin {
                RuleOrigin::Pattern { .. } => (
                    "Datos de la plantilla",
                    "Se definieron cuando se asignó la plantilla.",
                ),
                _ => ("Repetición", "Se definió cuando se asignó el día."),
            };
            view! {
                {note}
                {what}
                {who}
                {hours}
                {description}
                {field("Estado", status)}
                <div class="border-t border-line pt-6">
                    <h3 class="text-lg font-semibold text-ink">{heading}</h3>
                    <p class="text-sm text-ink-muted">{help}</p>
                </div>
                {field("Recurrencia", recurrence_text(&rule))}
                {field("Feriados", holidays_text(&rule))}
            }
        })
        .collect_view();
    view! {
        {conflict}
        {blocks}
    }
}

/// The name and the colour of a shift, as the detail shows them.
fn name_and_color(shift: &ScheduleShift) -> impl IntoView {
    let color = color_of(&shift.color);
    view! {
        <div class="grid grid-cols-2 gap-4">
            {field("Nombre del turno", shift.name.clone())}
            {field("Color", view! {
                <span aria-hidden="true" class=format!("size-4.5 rounded-pill {}", color.swatch)></span>
                {color.label}
            })}
        </div>
    }
}

/// Every range of a shift, one pill each.
fn hours_field(shift: &ScheduleShift) -> impl IntoView {
    let pills = shift
        .ranges
        .0
        .iter()
        .map(|range| view! {
            <span class="inline-flex h-8 items-center rounded-pill border border-line-strong bg-surface px-3 text-sm font-semibold tabular-nums">
                {range.dashed()}
            </span>
        })
        .collect_view();
    field("Horario", pills)
}

/// The description of a shift, when it has one.
fn description_field(shift: &ScheduleShift) -> Option<impl IntoView> {
    let description = shift.description.trim();
    (!description.is_empty()).then(|| field("Descripción", description.to_owned()))
}

// ---------------------------------------------------------------------------
// The repository the assign panels offer
// ---------------------------------------------------------------------------

/// The repository a panel offers: the company's shifts and its patterns.
/// It is read only while a panel that needs it is open, and only by who
/// assigns (RR.HH. and leaders).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Catalog {
    pub shifts: Vec<ShiftTemplate>,
    pub patterns: Vec<ShiftPattern>,
}

/// Whether `name` matches the search `query`, ignoring case and the spaces
/// around the query.
fn matches_name(name: &str, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || name.to_lowercase().contains(&query)
}

/// The shifts a panel offers: the active ones (an archived shift is gone
/// and the seeded rest-day marker is no shift), matching `query`.
pub fn offered_shifts(catalog: &Catalog, query: &str) -> Vec<ShiftTemplate> {
    catalog
        .shifts
        .iter()
        .filter(|shift| !shift.archived && shift.editable() && matches_name(&shift.name, query))
        .cloned()
        .collect()
}

/// The patterns a panel offers: the active ones, matching `query`.
pub fn offered_patterns(catalog: &Catalog, query: &str) -> Vec<ShiftPattern> {
    catalog
        .patterns
        .iter()
        .filter(|pattern| !pattern.archived && matches_name(&pattern.name, query))
        .cloned()
        .collect()
}

/// "Todos los días", "Todas las semanas": the repetition of a manual entry
/// as the summary sentence names it.
fn frequency_label(frequency: &str) -> &'static str {
    match frequency {
        "daily" => "Todos los días",
        "weekly" => "Todas las semanas",
        _ => "Una sola vez",
    }
}

/// "Se repite todos los días, sin fecha de fin.": the summary of the
/// repetition block, written with the same words as the detail.
pub fn repeat_summary(frequency: &str, until: Option<NaiveDate>) -> String {
    match frequency {
        "daily" | "weekly" => format!(
            "Se repite {}, {}.",
            frequency_label(frequency).to_lowercase(),
            until_text(until)
        ),
        _ => "No se repite: se asigna solo ese día.".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// The fields of a shift (its repository row)
// ---------------------------------------------------------------------------

/// The fields of a shift while it is typed: name, colour, ranges and
/// description, with the pieces of the repository's editor
/// ([`super::editor`]). Shared by "Asignar turno" (from scratch) and
/// "Editar turno".
#[derive(Clone, Copy)]
pub struct ShiftFields {
    pub name: RwSignal<String>,
    pub color: RwSignal<String>,
    pub ranges: RwSignal<Vec<RangeDraft>>,
    pub description: RwSignal<String>,
    list: RangeList,
}

impl ShiftFields {
    fn new() -> Self {
        Self {
            name: RwSignal::new(String::new()),
            color: RwSignal::new(DEFAULT_COLOR.to_owned()),
            ranges: RwSignal::new(Vec::new()),
            description: RwSignal::new(String::new()),
            list: RangeList::new(),
        }
    }

    /// Empty, with one range row.
    fn reset(self) {
        self.name.set(String::new());
        self.color.set(DEFAULT_COLOR.to_owned());
        self.description.set(String::new());
        self.ranges.set(self.list.empty_row());
    }

    /// The fields of the repository shift `shift`.
    fn show(self, shift: &ScheduleShift) {
        self.name.set(shift.name.clone());
        self.color.set(shift.color.clone());
        self.description.set(shift.description.clone());
        self.ranges.set(if shift.ranges.0.is_empty() {
            self.list.empty_row()
        } else {
            self.list.rows(&shift.ranges)
        });
    }

    pub fn add_range(self) {
        self.list.add(self.ranges);
    }

    pub fn remove_range(self, key: u64) {
        self.list.remove(self.ranges, key);
    }

    /// The ranges as typed, in order.
    fn inputs(self) -> Vec<RangeInput> {
        self.ranges.with(|rows| RangeList::inputs(rows))
    }

    /// The shift as the server takes it.
    fn input(self) -> ShiftInput {
        ShiftInput {
            name: self.name.get(),
            color: self.color.get(),
            ranges: self.inputs(),
            description: self.description.get(),
        }
    }

    /// The first problem the server would refuse, in its own words; `None`
    /// when the fields can be sent.
    fn problem(self) -> Option<String> {
        if let Err(problem) = normalize_name(&self.name.get()) {
            return Some(problem.to_owned());
        }
        if !is_color(&self.color.get()) {
            return Some(COLOR_INVALID.to_owned());
        }
        if let Err(problem) = parse_ranges(&self.inputs()) {
            return Some(problem.to_owned());
        }
        if let Err(problem) = normalize_description(&self.description.get()) {
            return Some(problem.to_owned());
        }
        None
    }

    fn valid(self) -> bool {
        self.problem().is_none()
    }

    /// What is worth showing while typing: an equal or an overlapping
    /// range, never the hour that is still empty.
    fn shown_problem(self) -> Option<&'static str> {
        match parse_ranges(&self.inputs()) {
            Err(problem) if [SAME_START_END, RANGES_OVERLAP].contains(&problem) => Some(problem),
            _ => None,
        }
    }
}

/// The fields of a shift, as both panels draw them: name and colour, the
/// ranges with "+", and the description with its counter.
#[component]
fn ShiftFieldsView(fields: ShiftFields, prefix: &'static str) -> impl IntoView {
    let name_error = Signal::derive(move || {
        (fields.name.with(|name| name.trim().chars().count()) > NAME_MAX)
            .then(|| NAME_TOO_LONG.to_owned())
    });
    let description_error = Signal::derive(move || {
        fields.description.with(|text| {
            (text.chars().count() > DESCRIPTION_MAX).then(|| DESCRIPTION_TOO_LONG.to_owned())
        })
    });
    let time_error = move || fields.shown_problem().map(str::to_owned);
    let remove_range = Callback::new(move |key: u64| fields.remove_range(key));
    view! {
        <DrawerSection>
            <div class="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12.5rem]">
                <TextField
                    label="Nombre del turno"
                    value=fields.name
                    required=true
                    max_length=NAME_MAX
                    placeholder="Ej.: Turno mañana"
                    error=name_error
                    id=format!("{prefix}-nombre")
                />
                <SelectField
                    label="Color"
                    value=fields.color
                    options=color_options()
                    leading=color_dot(fields.color)
                    id=format!("{prefix}-color")
                />
            </div>
        </DrawerSection>
        <DrawerSection title="Horario" help=RANGE_HELP id=format!("{prefix}-horario")>
            <div data-turnos="horarios" class="flex flex-col gap-3">
                <For each=move || fields.ranges.get() key=|draft| draft.key let:draft>
                    <RangeRow rows=fields.ranges draft on_remove=remove_range prefix/>
                </For>
            </div>
            {move || time_error().map(|text| view! {
                <p id=RANGES_ERROR_ID role="alert" class="text-sm text-danger-fg">{text}</p>
            })}
            <IconButton
                icon=IconName::Plus
                label="Agregar otro rango horario"
                class="mt-2 self-center"
                on:click=move |_| fields.add_range()
            />
        </DrawerSection>
        <DrawerSection>
            <TextAreaField
                label="Descripción"
                value=fields.description
                max_length=DESCRIPTION_MAX
                optional=true
                rows=3
                placeholder="Escribí una descripción"
                error=description_error
                id=format!("{prefix}-descripcion")
            />
        </DrawerSection>
    }
}

// ---------------------------------------------------------------------------
// "Asignar turno" (artboard 05)
// ---------------------------------------------------------------------------

/// The step of "Asignar turno": the repository, or the fields of the shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftStep {
    Repository,
    Fields,
}

/// The state of "Asignar turno": the repository shift chosen (or a shift
/// armed from scratch), who it is for, the date and the repetition.
#[derive(Clone, Copy)]
pub struct ShiftForm {
    pub step: RwSignal<ShiftStep>,
    pub query: RwSignal<String>,
    /// The repository shift chosen; `None` arms a new one in the fields.
    pub chosen: RwSignal<Option<ShiftTemplate>>,
    pub fields: ShiftFields,
    pub people: RwSignal<Vec<Uuid>>,
    pub adding: RwSignal<String>,
    /// `AAAA-MM-DD`.
    pub date: RwSignal<String>,
    pub repeat: RwSignal<bool>,
    /// [`DAILY`] or [`WEEKLY`].
    pub frequency: RwSignal<String>,
    /// [`NEVER`] or [`ON_DATE`].
    pub ends: RwSignal<String>,
    /// `AAAA-MM-DD`, when it ends on a date.
    pub until: RwSignal<String>,
    pub holidays: RwSignal<bool>,
}

impl ShiftForm {
    pub fn new() -> Self {
        Self {
            step: RwSignal::new(ShiftStep::Repository),
            query: RwSignal::new(String::new()),
            chosen: RwSignal::new(None),
            fields: ShiftFields::new(),
            people: RwSignal::new(Vec::new()),
            adding: RwSignal::new(String::new()),
            date: RwSignal::new(String::new()),
            repeat: RwSignal::new(false),
            frequency: RwSignal::new(DAILY.to_owned()),
            ends: RwSignal::new(NEVER.to_owned()),
            until: RwSignal::new(String::new()),
            holidays: RwSignal::new(false),
        }
    }

    /// A new form: the repository for `people` on `date`.
    pub fn reset(self, people: Vec<Uuid>, date: NaiveDate) {
        self.step.set(ShiftStep::Repository);
        self.query.set(String::new());
        self.chosen.set(None);
        self.fields.reset();
        self.people.set(people);
        self.adding.set(String::new());
        self.date.set(date.format("%Y-%m-%d").to_string());
        self.repeat.set(false);
        self.frequency.set(DAILY.to_owned());
        self.ends.set(NEVER.to_owned());
        self.until.set(String::new());
        self.holidays.set(false);
    }

    /// A shift armed from scratch in the fields.
    pub fn scratch(self) {
        self.chosen.set(None);
        self.fields.reset();
        self.step.set(ShiftStep::Fields);
    }

    /// Back to the repository list.
    pub fn back(self) {
        self.chosen.set(None);
        self.step.set(ShiftStep::Repository);
    }

    /// The repository shift `template` is the one assigned.
    pub fn choose(self, template: ShiftTemplate) {
        self.chosen.set(Some(template));
        self.step.set(ShiftStep::Fields);
    }

    /// Whether the repetition is complete (its end is only needed when it
    /// repeats and ends on a date).
    fn repetition_ok(self) -> bool {
        !self.repeat.get()
            || self.ends.get() != ON_DATE
            || !self.until.with(|until| until.trim().is_empty())
    }

    fn valid(self) -> bool {
        !self.people.with(Vec::is_empty)
            && !self.date.with(|date| date.trim().is_empty())
            && self.repetition_ok()
            && (self.chosen.with(Option::is_some) || self.fields.valid())
    }

    /// The assignment as the server takes it.
    fn input(self) -> ShiftEntryInput {
        let repeating = self.repeat.get_untracked();
        let chosen = self.chosen.get_untracked();
        let details = ShiftEntryDetails {
            date: self.date.get_untracked(),
            shift_id: chosen
                .as_ref()
                .map(|shift| shift.id.to_string())
                .unwrap_or_default(),
            new_shift: chosen.is_none().then(|| self.fields.input()),
            frequency: if repeating {
                self.frequency.get_untracked()
            } else {
                String::new()
            },
            until: if repeating && self.ends.get_untracked() == ON_DATE {
                self.until.get_untracked()
            } else {
                String::new()
            },
            include_holidays: self.holidays.get_untracked(),
        };
        ShiftEntryInput {
            employee_ids: self
                .people
                .get_untracked()
                .iter()
                .map(Uuid::to_string)
                .collect(),
            details,
        }
    }

    /// The sentence under the repetition switch.
    fn summary(self) -> String {
        if !self.repeat.get() {
            return repeat_summary("", None);
        }
        repeat_summary(
            &self.frequency.get(),
            if self.ends.get() == ON_DATE {
                parse_date(&self.until.get()).ok()
            } else {
                None
            },
        )
    }
}

impl Default for ShiftForm {
    fn default() -> Self {
        Self::new()
    }
}

/// "Asignar turno": the repository or a shift from scratch (RR.HH. only),
/// for the people the cell (or the "+" menu) starts with.
#[component]
pub fn ShiftPanel(
    viewer: Viewer,
    range: StoredValue<ScheduleRange>,
    state: GridState,
    catalog: Resource<Result<Catalog, ServerFnError>>,
) -> impl IntoView {
    let form = state.shift;
    let open = Signal::derive(move || state.panel.get() == Panel::Shift);
    let can_send = Signal::derive(move || form.valid() && !state.busy.get());
    let submit = Callback::new(move |()| {
        if form.valid() {
            state.run(Act::AssignShift(form.input()));
        }
    });
    view! {
        <Drawer
            open
            on_close=move |_| state.close()
            title="Asignar turno"
            id="turnos-asignar-turno"
            on_submit=submit
        >
            <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=4/> }>
                {move || Suspend::new(async move {
                    match catalog.await {
                        Ok(catalog) => view! { <ShiftBody viewer range form catalog/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {error_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Suspense>
            {panel_notice(state)}
            <DrawerFooter slot>
                {move || (form.step.get() == ShiftStep::Fields).then(|| view! {
                    <div class="flex gap-4">
                        <Button
                            variant=ButtonVariant::Text
                            size=ButtonSize::Lg
                            class="flex-1"
                            on:click=move |_| form.back()
                        >
                            "Volver al repositorio"
                        </Button>
                        <Button
                            kind=ButtonType::Submit
                            size=ButtonSize::Lg
                            class="flex-1"
                            disabled=Signal::derive(move || !can_send.get())
                        >
                            "Asignar turno"
                        </Button>
                    </div>
                })}
            </DrawerFooter>
        </Drawer>
    }
}

/// The body of "Asignar turno": the repository list, or the fields of the
/// shift with the people, the date and the repetition. Only RR.HH. arms a
/// shift from scratch: it joins the repository.
#[component]
fn ShiftBody(
    viewer: Viewer,
    range: StoredValue<ScheduleRange>,
    form: ShiftForm,
    catalog: Catalog,
) -> impl IntoView {
    let repository = move || {
        let query = form.query.get();
        let shifts = offered_shifts(&catalog, &query);
        let rows = if shifts.is_empty() {
            view! {
                <p class="rounded-control bg-surface-muted p-4 text-sm text-ink-muted">
                    "No hay turnos activos que coincidan con la búsqueda."
                </p>
            }
            .into_any()
        } else {
            shifts
                .into_iter()
                .map(|shift| {
                    let color = color_of(&shift.color);
                    let hours = format!("{} programadas", shift_hours(shift.ranges.minutes()));
                    let ranges = shift.ranges.dashed();
                    let name = shift.name.clone();
                    let label = format!("Asignar {name}, {ranges}");
                    view! {
                        <button
                            type="button"
                            role="listitem"
                            data-turnos="turno-disponible"
                            data-turno=shift.id.to_string()
                            aria-label=label
                            class=format!(
                                "flex items-center justify-between gap-3 rounded-control border bg-surface p-3 text-left transition-colors hover:bg-surface-muted {}",
                                color.border
                            )
                            on:click=move |_| form.choose(shift.clone())
                        >
                            <span class="min-w-0">
                                <b class="block truncate text-sm font-semibold text-ink">{name}</b>
                                <small class="block text-xs tabular-nums text-ink-muted">{ranges}</small>
                            </span>
                            <span class="shrink-0 text-sm tabular-nums text-ink-muted">{hours}</span>
                        </button>
                    }
                })
                .collect_view()
                .into_any()
        };
        let scratch = viewer.repository().then(|| view! {
            <button
                type="button"
                class="flex w-full items-center gap-3 rounded-control border border-line bg-surface-muted p-3 text-left transition-colors hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-brand-600"
                on:click=move |_| form.scratch()
            >
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-brand-50 text-brand-700">
                    <Icon name=IconName::Plus size=20/>
                </span>
                <span class="flex flex-1 flex-col">
                    <span class="text-base font-semibold text-ink">"Armar un turno desde cero"</span>
                    <span class="text-sm text-ink-muted">
                        "Cargá vos el nombre, el color y el horario."
                    </span>
                </span>
                <Icon name=IconName::ChevronRight size=20 class="shrink-0 text-ink-muted"/>
            </button>
            <hr class="border-line"/>
        });
        let list = viewer.catalog().then(|| {
            view! {
                <div>
                    <h3 class="text-base font-semibold text-ink">"Repositorio de turnos"</h3>
                    <p class="text-sm text-ink-muted">
                        "Elegí un turno guardado; después podés ajustar lo que haga falta."
                    </p>
                </div>
                <SearchInput
                    value=form.query
                    label="Buscar en el repositorio"
                    placeholder="Buscar"
                />
                <div
                    data-turnos="repositorio-turnos"
                    role="list"
                    class="flex max-h-80 flex-col gap-2 overflow-y-auto"
                >
                    {rows}
                </div>
            }
        });
        view! {
            {scratch}
            {list}
        }
    };
    let chosen = move || {
        form.chosen.get().map(|shift| {
            let color = color_of(&shift.color);
            let hours = format!("{} programadas", shift_hours(shift.ranges.minutes()));
            view! {
                <div
                    data-turnos="turno-elegido"
                    data-turno=shift.id.to_string()
                    class=format!(
                        "flex items-center justify-between gap-3 rounded-control border bg-surface p-3 {}",
                        color.border
                    )
                >
                    <span class="min-w-0">
                        <b class="block truncate text-sm font-semibold text-ink">
                            {shift.name.clone()}
                        </b>
                        <small class="block text-xs tabular-nums text-ink-muted">
                            {shift.ranges.dashed()}
                        </small>
                    </span>
                    <span class="shrink-0 text-sm tabular-nums text-ink-muted">{hours}</span>
                </div>
            }
        })
    };
    view! {
        {move || match form.step.get() {
            ShiftStep::Repository => repository().into_any(),
            ShiftStep::Fields => view! {
                {chosen}
                <Show when=move || form.chosen.with(Option::is_none)>
                    <ShiftFieldsView fields=form.fields prefix="turnos-turno"/>
                </Show>
                <DrawerSection title="Colaboradores" id="turnos-turno-colaboradores">
                    <PeopleField
                        people=form.people
                        adding=form.adding
                        range
                        id="turnos-turno-agregar"
                    />
                </DrawerSection>
                <DrawerSection title="Fecha del turno" id="turnos-turno-fecha">
                    <DateField
                        label="Fecha del turno"
                        hide_label=true
                        value=form.date
                        required=true
                        id="turnos-turno-dia"
                    />
                </DrawerSection>
                <DrawerSection title="Recurrencia" id="turnos-turno-recurrencia">
                    <Toggle
                        label="Repetir turno"
                        description="Se vuelve a asignar solo, con la frecuencia que elijas."
                        checked=form.repeat
                        id="turnos-turno-repetir"
                    />
                    <Show when=move || form.repeat.get()>
                        <SelectField
                            label="Frecuencia"
                            value=form.frequency
                            options=vec![
                                SelectOption::new(DAILY, "Todos los días"),
                                SelectOption::new(WEEKLY, "Todas las semanas"),
                            ]
                            id="turnos-turno-frecuencia"
                        />
                        <SelectField
                            label="Terminar repetición"
                            value=form.ends
                            options=vec![
                                SelectOption::new(NEVER, "Nunca"),
                                SelectOption::new(ON_DATE, "En una fecha"),
                            ]
                            id="turnos-turno-fin"
                        />
                        <Show when=move || form.ends.get() == ON_DATE>
                            <DateField
                                label="Fecha de fin"
                                value=form.until
                                min=form.date.get_untracked()
                                required=true
                                id="turnos-turno-hasta"
                            />
                        </Show>
                        <p data-turnos="repeticion" class="text-sm text-ink-muted">
                            {move || form.summary()}
                        </p>
                    </Show>
                </DrawerSection>
                <DrawerSection title="Feriados" id="turnos-turno-feriados">
                    <Toggle
                        label="Incluir feriados"
                        description="Si lo marcás, también se asigna los días feriados."
                        checked=form.holidays
                        id="turnos-turno-incluir-feriados"
                    />
                </DrawerSection>
            }
            .into_any(),
        }}
    }
}

// ---------------------------------------------------------------------------
// "Asignar plantilla" (artboard 06)
// ---------------------------------------------------------------------------

/// The state of "Asignar plantilla": who it is for, from when and which
/// cycle, repeating it and whether it lands on holidays.
#[derive(Clone, Copy)]
pub struct PatternForm {
    pub people: RwSignal<Vec<Uuid>>,
    pub adding: RwSignal<String>,
    /// `AAAA-MM-DD`: day 1 of the cycle.
    pub date: RwSignal<String>,
    pub query: RwSignal<String>,
    /// The pattern chosen, when one is.
    pub chosen: RwSignal<Option<Uuid>>,
    /// On by default: the fixed schedule is a cycle assigned again and
    /// again (S13).
    pub repeat: RwSignal<bool>,
    /// Off by default, as in the reference.
    pub holidays: RwSignal<bool>,
}

impl PatternForm {
    pub fn new() -> Self {
        Self {
            people: RwSignal::new(Vec::new()),
            adding: RwSignal::new(String::new()),
            date: RwSignal::new(String::new()),
            query: RwSignal::new(String::new()),
            chosen: RwSignal::new(None),
            repeat: RwSignal::new(true),
            holidays: RwSignal::new(false),
        }
    }

    /// A new form for `people` from `date`.
    pub fn reset(self, people: Vec<Uuid>, date: NaiveDate) {
        self.people.set(people);
        self.adding.set(String::new());
        self.query.set(String::new());
        self.chosen.set(None);
        self.date.set(date.format("%Y-%m-%d").to_string());
        self.repeat.set(true);
        self.holidays.set(false);
    }

    fn valid(self) -> bool {
        !self.people.with(Vec::is_empty)
            && !self.date.with(|date| date.trim().is_empty())
            && self.chosen.with(Option::is_some)
    }

    /// The assignment as the server takes it: it never ends (the end of a
    /// repetition is edited from the cell).
    fn input(self) -> Option<PatternAssignmentInput> {
        let pattern_id = self.chosen.get_untracked()?;
        Some(PatternAssignmentInput {
            employee_ids: self
                .people
                .get_untracked()
                .iter()
                .map(Uuid::to_string)
                .collect(),
            details: PatternAssignmentDetails {
                pattern_id: pattern_id.to_string(),
                start_date: self.date.get_untracked(),
                repeat: self.repeat.get_untracked(),
                until: String::new(),
                include_holidays: self.holidays.get_untracked(),
            },
        })
    }
}

impl Default for PatternForm {
    fn default() -> Self {
        Self::new()
    }
}

/// "Asignar plantilla": who, from when and which cycle.
#[component]
pub fn PatternPanel(
    viewer: Viewer,
    range: StoredValue<ScheduleRange>,
    state: GridState,
    catalog: Resource<Result<Catalog, ServerFnError>>,
) -> impl IntoView {
    let form = state.pattern;
    let open = Signal::derive(move || state.panel.get() == Panel::Pattern);
    let can_send = Signal::derive(move || form.valid() && !state.busy.get());
    let submit = Callback::new(move |()| {
        if let Some(input) = form.input() {
            state.run(Act::AssignPattern(input));
        }
    });
    view! {
        <Drawer
            open
            on_close=move |_| state.close()
            title="Asignar plantilla"
            id="turnos-asignar-plantilla"
            on_submit=submit
        >
            <DrawerSection title="Colaboradores" id="turnos-plantilla-colaboradores">
                <PeopleField
                    people=form.people
                    adding=form.adding
                    range
                    id="turnos-plantilla-agregar"
                />
            </DrawerSection>
            <DrawerSection title="Fecha de inicio" id="turnos-plantilla-fecha">
                <DateField
                    label="Fecha de inicio"
                    hide_label=true
                    value=form.date
                    required=true
                    id="turnos-plantilla-dia"
                />
            </DrawerSection>
            <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=3/> }>
                {move || Suspend::new(async move {
                    match catalog.await {
                        Ok(catalog) => view! { <PatternBody viewer form catalog/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {error_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Suspense>
            <DrawerSection title="Recurrencia" id="turnos-plantilla-recurrencia">
                <Toggle
                    label="Repetir plantilla"
                    description="Cuando termina el ciclo, arranca de nuevo."
                    checked=form.repeat
                    id="turnos-plantilla-repetir"
                />
            </DrawerSection>
            <DrawerSection title="Feriados" id="turnos-plantilla-feriados">
                <Toggle
                    label="Incluir feriados"
                    description="Si lo marcás, también se asigna los días feriados."
                    checked=form.holidays
                    id="turnos-plantilla-incluir-feriados"
                />
            </DrawerSection>
            {panel_notice(state)}
            <DrawerFooter slot>
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        on:click=move |_| {
                            form.chosen.set(None);
                            form.people.set(Vec::new());
                            form.adding.set(String::new());
                        }
                    >
                        "Limpiar"
                    </Button>
                    <Button
                        kind=ButtonType::Submit
                        size=ButtonSize::Lg
                        class="flex-1"
                        disabled=Signal::derive(move || !can_send.get())
                    >
                        "Asignar plantilla"
                    </Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

/// The list of patterns "Asignar plantilla" offers, with the way to create
/// one for RR.HH. (the patterns are the repository's).
#[component]
fn PatternBody(viewer: Viewer, form: PatternForm, catalog: Catalog) -> impl IntoView {
    let patterns = move || offered_patterns(&catalog, &form.query.get());
    let list = move || {
        let offered = patterns();
        if offered.is_empty() {
            return view! {
                <p class="rounded-control bg-surface-muted p-4 text-sm text-ink-muted">
                    "No hay plantillas activas que coincidan con la búsqueda."
                </p>
            }
            .into_any();
        }
        offered
            .into_iter()
            .map(|pattern| {
                let totals = pattern.totals();
                let id = pattern.id;
                let counts = totals.counts();
                let hours = totals.total_hours();
                let name = pattern.name.clone();
                view! {
                    <button
                        type="button"
                        role="option"
                        data-turnos="plantilla-disponible"
                        data-plantilla=id.to_string()
                        aria-selected=move || (form.chosen.get() == Some(id)).to_string()
                        class=move || {
                            let chosen = form.chosen.get() == Some(id);
                            format!(
                                "flex items-center justify-between gap-3 rounded-control border bg-surface p-3 text-left transition-colors hover:border-brand-600 hover:bg-surface-muted {}",
                                if chosen { "border-brand-600" } else { "border-line" }
                            )
                        }
                        on:click=move |_| {
                            form.chosen.set(Some(id));
                        }
                    >
                        <span class="min-w-0">
                            <small class="block text-xs tabular-nums text-ink-muted">{counts}</small>
                            <b class="block truncate text-sm font-semibold text-ink">{name}</b>
                        </span>
                        <span class="shrink-0 text-sm tabular-nums text-ink-muted">{hours}</span>
                    </button>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <DrawerSection title="Plantilla" id="turnos-plantilla-lista">
            {viewer.catalog().then(|| view! {
                <SearchInput value=form.query label="Buscar plantilla" placeholder="Buscar"/>
                <div
                    data-turnos="repositorio-plantillas"
                    role="listbox"
                    aria-label="Plantillas de turnos"
                    class="flex max-h-80 flex-col gap-2 overflow-y-auto"
                >
                    {list}
                </div>
            })}
            {viewer.repository().then(|| view! {
                <Button variant=ButtonVariant::Outline size=ButtonSize::Sm icon=IconName::Plus href=NEW_HREF>
                    "Crear plantilla"
                </Button>
            })}
        </DrawerSection>
    }
}

// ---------------------------------------------------------------------------
// "Editar turno" (artboard 04, #editar)
// ---------------------------------------------------------------------------

/// The warning of "Editar turno": what reaches the people at once (the
/// shift's own fields, decision of 11/12) and what stays a draft (the rule
/// of the day), so the panel never promises more than the save does.
pub const IN_USE_EDIT: &str = "Nombre, color, horarios y descripción son del turno: si los \
     cambiás, los ven al instante todas las personas que lo tienen asignado. Fecha, repetición \
     y feriados quedan en borrador hasta que publiques.";

/// The warning of a leader's "Editar turno": the shift's own fields are the
/// repository's, so they are shown and not edited; the rule of the day is a
/// draft like any other change.
pub const LEADER_EDIT: &str = "Nombre, color, horarios y descripción son del turno y solo los \
     cambia RR.HH. desde el repositorio. Fecha, repetición y feriados quedan en borrador hasta \
     que publiques.";

/// The rule a cell's "Editar" changes: one shift of the day, in the
/// repository and in its own rule.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EditTarget {
    rule: DayRule,
    employee: Uuid,
    date: NaiveDate,
}

/// The state of "Editar turno": the shift's own fields, the date and the
/// repetition of the rule.
#[derive(Clone, Copy)]
pub struct EditForm {
    target: RwSignal<Option<EditTarget>>,
    pub fields: ShiftFields,
    /// `AAAA-MM-DD` of a manual entry.
    pub date: RwSignal<String>,
    /// [`Frequency`] of a manual entry.
    pub frequency: RwSignal<String>,
    /// Whether a pattern assignment's cycle starts again.
    pub repeat: RwSignal<bool>,
    /// [`NEVER`] or [`ON_DATE`].
    pub ends: RwSignal<String>,
    /// `AAAA-MM-DD`, when it ends on a date.
    pub until: RwSignal<String>,
    pub holidays: RwSignal<bool>,
}

/// The rule of `day` "Editar turno" changes, when there is exactly one and
/// it is not a row of the old grid: with two shifts on the day the edit has
/// no single subject, and the detail shows both.
pub fn editable_rule(day: &DaySchedule) -> Option<&DayRule> {
    let [rule] = day.rules.as_slice() else {
        return None;
    };
    match rule.origin {
        RuleOrigin::Legacy => None,
        _ if rule.shift.is_none() => None,
        _ => Some(rule),
    }
}

impl EditForm {
    pub fn new() -> Self {
        Self {
            target: RwSignal::new(None),
            fields: ShiftFields::new(),
            date: RwSignal::new(String::new()),
            frequency: RwSignal::new(Frequency::Once.as_str().to_owned()),
            repeat: RwSignal::new(false),
            ends: RwSignal::new(NEVER.to_owned()),
            until: RwSignal::new(String::new()),
            holidays: RwSignal::new(false),
        }
    }

    /// The form of `day`'s editable rule.
    pub fn reset(self, day: &DaySchedule) {
        let rule = match editable_rule(day) {
            Some(rule) => rule.clone(),
            None => {
                self.target.set(None);
                return;
            }
        };
        match rule.shift.as_ref() {
            Some(shift) => self.fields.show(shift),
            None => self.fields.reset(),
        }
        self.date.set(rule.start.format("%Y-%m-%d").to_string());
        self.frequency.set(match rule.origin {
            RuleOrigin::Entry { frequency, .. } => frequency.as_str().to_owned(),
            _ => Frequency::Once.as_str().to_owned(),
        });
        self.repeat.set(matches!(
            rule.origin,
            RuleOrigin::Pattern { repeat: true, .. }
        ));
        self.ends
            .set(if rule.until.is_some() { ON_DATE } else { NEVER }.to_owned());
        self.until.set(
            rule.until
                .map(|until| until.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
        );
        self.holidays.set(rule.include_holidays);
        self.target.set(Some(EditTarget {
            rule,
            employee: day.employee_id,
            date: day.date,
        }));
    }

    /// Whether the rule is a day of a pattern (its repetition is the
    /// assignment's, not a manual frequency).
    fn pattern(self) -> bool {
        self.target.with(|target| {
            target
                .as_ref()
                .is_some_and(|target| matches!(target.rule.origin, RuleOrigin::Pattern { .. }))
        })
    }

    /// Whether the rule comes back after its first date.
    fn repeats(self) -> bool {
        if self.pattern() {
            self.repeat.get()
        } else {
            self.frequency.get() != Frequency::Once.as_str()
        }
    }

    /// The end of the repetition as the server takes it.
    fn until_input(self) -> Option<NaiveDate> {
        if !self.repeats() || self.ends.get() != ON_DATE {
            return None;
        }
        parse_date(&self.until.get()).ok()
    }

    /// The shift's own fields as the server takes them, when they changed.
    fn shift_input(self, shift: &ScheduleShift) -> Option<ShiftInput> {
        let input = self.fields.input();
        let same = input.name.trim() == shift.name
            && input.color == shift.color
            && normalize_description(&input.description).ok().as_deref()
                == Some(shift.description.as_str())
            && parse_ranges(&input.ranges)
                .ok()
                .is_some_and(|ranges| ShiftRanges(ranges) == shift.ranges);
        (!same).then_some(input)
    }

    /// The rule of the day as the form holds it, when it changed.
    fn rule_changed(self, rule: &DayRule) -> bool {
        let origin_frequency = match rule.origin {
            RuleOrigin::Entry { frequency, .. } => frequency.as_str().to_owned(),
            _ => Frequency::Once.as_str().to_owned(),
        };
        let origin_repeat = matches!(rule.origin, RuleOrigin::Pattern { repeat: true, .. });
        (self.date.get() != rule.start.format("%Y-%m-%d").to_string() && !self.pattern())
            || (!self.pattern() && self.frequency.get() != origin_frequency)
            || (self.pattern() && self.repeat.get() != origin_repeat)
            || self.until_input() != rule.until
            || self.holidays.get() != rule.include_holidays
    }

    /// Whether the form would change anything (the save button is off when
    /// nothing did); the shift's own fields count only when `shift` (the
    /// editor writes the repository: RR.HH.).
    pub(crate) fn changed(self, shift: bool) -> bool {
        let Some(target) = self.target.get() else {
            return false;
        };
        let rule = &target.rule;
        self.rule_changed(rule)
            || (shift
                && rule
                    .shift
                    .as_ref()
                    .is_some_and(|shift| self.shift_input(shift).is_some()))
    }

    pub(crate) fn valid(self) -> bool {
        self.target.get().is_some()
            && self.fields.valid()
            && !self.date.with(|date| date.trim().is_empty())
            && (!self.repeats()
                || self.ends.get() != ON_DATE
                || !self.until.with(|until| until.trim().is_empty()))
    }

    /// The write of the form; the shift's own fields go only when `shift`
    /// (RR.HH.).
    pub(crate) fn act(self, shift: bool) -> Option<Act> {
        let target = self.target.get_untracked()?;
        let rule = &target.rule;
        let shift = rule.shift.as_ref().filter(|_| shift).and_then(|shift| {
            self.shift_input(shift)
                .map(|input| (shift.id.to_string(), input))
        });
        let until = self
            .until_input()
            .map(|until| until.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        // Only what changed is written: a shift renamed from here does not
        // leave a draft of the rule behind.
        let details = self.rule_changed(rule).then(|| match rule.origin {
            RuleOrigin::Pattern { pattern_id, .. } => {
                EditDetails::Pattern(PatternAssignmentDetails {
                    pattern_id: pattern_id.to_string(),
                    start_date: rule.start.format("%Y-%m-%d").to_string(),
                    repeat: self.repeat.get_untracked(),
                    until,
                    include_holidays: self.holidays.get_untracked(),
                })
            }
            _ => EditDetails::Entry(ShiftEntryDetails {
                date: self.date.get_untracked(),
                shift_id: rule
                    .shift
                    .as_ref()
                    .map(|shift| shift.id.to_string())
                    .unwrap_or_default(),
                new_shift: None,
                frequency: if self.repeats() {
                    self.frequency.get_untracked()
                } else {
                    String::new()
                },
                until,
                include_holidays: self.holidays.get_untracked(),
            }),
        });
        if shift.is_none() && details.is_none() {
            return None;
        }
        Some(Act::Edit {
            id: rule.id()?.to_string(),
            shift,
            details,
        })
    }
}

impl Default for EditForm {
    fn default() -> Self {
        Self::new()
    }
}

/// "Editar turno" of a cell: the shift's own fields (the repository row
/// every assignment of it reads; RR.HH. only) and the rule of the day.
#[component]
pub fn EditPanel(
    viewer: Viewer,
    range: StoredValue<ScheduleRange>,
    state: GridState,
) -> impl IntoView {
    let form = state.edit;
    let shift = viewer.repository();
    let open = Signal::derive(move || matches!(state.panel.get(), Panel::Edit(_)));
    let can_send = Signal::derive(move || form.changed(shift) && form.valid() && !state.busy.get());
    let submit = Callback::new(move |()| {
        if let Some(act) = form.act(shift) {
            state.run(act);
        }
    });
    view! {
        <Drawer
            open
            on_close=move |_| state.close()
            title="Editar turno"
            id="turnos-editar-turno"
            on_submit=submit
        >
            {move || {
                let Panel::Edit(key) = state.panel.get() else {
                    return ().into_any();
                };
                match day_of(range, key.employee, key.date) {
                    Some((name, day)) => view! { <EditBody viewer form name day/> }.into_any(),
                    None => ().into_any(),
                }
            }}
            {panel_notice(state)}
            <DrawerFooter slot>
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        on:click=move |_| state.close()
                    >
                        "Descartar"
                    </Button>
                    <Button
                        kind=ButtonType::Submit
                        size=ButtonSize::Lg
                        class="flex-1"
                        disabled=Signal::derive(move || !can_send.get())
                    >
                        "Guardar"
                    </Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

/// The body of "Editar turno": the warning, the shift, who and when, and
/// the repetition of the rule. RR.HH. edits the shift's own fields; a leader
/// sees them read-only.
#[component]
fn EditBody(viewer: Viewer, form: EditForm, name: String, day: DaySchedule) -> impl IntoView {
    let date = day.date;
    let pattern = form.pattern();
    let shift = if viewer.repository() {
        view! {
            <InUseWarning text=IN_USE_EDIT/>
            <ShiftFieldsView fields=form.fields prefix="turnos-editar"/>
        }
        .into_any()
    } else {
        let shift = editable_rule(&day).and_then(|rule| rule.shift.clone());
        view! {
            <InUseWarning text=LEADER_EDIT/>
            {shift.map(|shift| view! {
                <div data-turnos="turno-fijo" class="flex flex-col gap-4">
                    {name_and_color(&shift)}
                    {hours_field(&shift)}
                    {description_field(&shift)}
                </div>
            })}
        }
        .into_any()
    };
    let frequency_options = vec![
        SelectOption::new(Frequency::Once.as_str(), "No se repite"),
        SelectOption::new(Frequency::Daily.as_str(), "Todos los días"),
        SelectOption::new(Frequency::Weekly.as_str(), "Todas las semanas"),
    ];
    view! {
        {shift}
        <DrawerSection title="Colaboradores" id="turnos-editar-colaboradores">
            <span class="inline-flex h-10 items-center rounded-control border border-brand-100 bg-brand-50 px-3 text-base font-semibold text-brand-700">
                {name}
            </span>
        </DrawerSection>
        {if pattern {
            view! {
                <DrawerSection title="Fecha del turno" id="turnos-editar-fecha">
                    {field("Fecha del turno", date_label(date))}
                </DrawerSection>
            }
            .into_any()
        } else {
            view! {
                <DrawerSection title="Fecha del turno" id="turnos-editar-fecha">
                    <DateField
                        label="Fecha del turno"
                        hide_label=true
                        value=form.date
                        required=true
                        id="turnos-editar-dia"
                    />
                </DrawerSection>
            }
            .into_any()
        }}
        <DrawerSection
            title=if pattern { "Datos de la plantilla" } else { "Recurrencia" }
            help=if pattern {
                "Se definieron cuando se asignó la plantilla."
            } else {
                "Se definió cuando se asignó el día."
            }
            id="turnos-editar-recurrencia"
        >
            {if pattern {
                view! {
                    <Toggle
                        label="Repetir plantilla"
                        description="Cuando termina el ciclo, arranca de nuevo."
                        checked=form.repeat
                        id="turnos-editar-repetir"
                    />
                    <p class="text-sm text-ink-muted">
                        "Estos campos valen para toda la plantilla asignada a esta persona, no solo para este día."
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <SelectField
                        label="Repetición"
                        value=form.frequency
                        options=frequency_options
                        id="turnos-editar-frecuencia"
                    />
                }
                .into_any()
            }}
            <Show when=move || form.repeats()>
                <SelectField
                    label="Terminar repetición"
                    value=form.ends
                    options=vec![
                        SelectOption::new(NEVER, "Nunca"),
                        SelectOption::new(ON_DATE, "En una fecha"),
                    ]
                    id="turnos-editar-fin"
                />
                <Show when=move || form.ends.get() == ON_DATE>
                    <DateField
                        label="Fecha de fin"
                        value=form.until
                        required=true
                        id="turnos-editar-hasta"
                    />
                </Show>
            </Show>
        </DrawerSection>
        <DrawerSection title="Feriados" id="turnos-editar-feriados">
            <Toggle
                label="Incluir feriados"
                description="Si lo marcás, también se asigna los días feriados."
                checked=form.holidays
                id="turnos-editar-incluir-feriados"
            />
        </DrawerSection>
    }
}

// ---------------------------------------------------------------------------
// "Duplicar planificación" (artboard 03, #lote)
// ---------------------------------------------------------------------------

/// The state of "Duplicar planificación": who and which period it copies
/// (what was on screen when it opened), the destination, and the count the
/// server answered for it.
#[derive(Clone, Copy)]
pub struct DuplicateForm {
    pub people: RwSignal<Vec<Uuid>>,
    pub period: RwSignal<Period>,
    /// The first day of the period copied.
    pub from: RwSignal<Option<NaiveDate>>,
    /// Any day of the destination (`AAAA-MM-DD`).
    pub to: RwSignal<String>,
    /// The request and how many days it changes, once previewed.
    pub preview: RwSignal<Option<(DuplicateInput, i64)>>,
}

impl DuplicateForm {
    pub fn new() -> Self {
        Self {
            people: RwSignal::new(Vec::new()),
            period: RwSignal::new(Period::Week),
            from: RwSignal::new(None),
            to: RwSignal::new(String::new()),
            preview: RwSignal::new(None),
        }
    }

    /// A new form for `people` and the `period` that starts on `start`;
    /// the destination starts as the next one.
    pub fn reset(self, people: Vec<Uuid>, period: Period, start: NaiveDate) {
        let next = match period {
            Period::Week => start.checked_add_days(Days::new(7)),
            Period::Month => start.checked_add_months(Months::new(1)),
        }
        .unwrap_or(start);
        self.people.set(people);
        self.period.set(period);
        self.from.set(Some(start));
        self.to.set(next.format("%Y-%m-%d").to_string());
        self.preview.set(None);
    }

    fn valid(self) -> bool {
        !self.people.with(Vec::is_empty)
            && self.from.get().is_some()
            && !self.to.with(|to| to.trim().is_empty())
    }

    /// What the server fns receive.
    pub fn input(self) -> DuplicateInput {
        DuplicateInput {
            employee_ids: self
                .people
                .get_untracked()
                .iter()
                .map(Uuid::to_string)
                .collect(),
            period: match self.period.get_untracked() {
                Period::Week => copy::WEEK,
                Period::Month => copy::MONTH,
            }
            .to_owned(),
            from: self
                .from
                .get_untracked()
                .map(|from| from.format("%Y-%m-%d").to_string())
                .unwrap_or_default(),
            to: self.to.get_untracked().trim().to_owned(),
        }
    }
}

impl Default for DuplicateForm {
    fn default() -> Self {
        Self::new()
    }
}

/// "Duplicar planificación": what is copied and where to. "Continuar" asks
/// the server how many days change, and the confirmation says it before
/// anything is written.
#[component]
pub fn DuplicatePanel(state: GridState) -> impl IntoView {
    let form = state.duplicate;
    let open = Signal::derive(move || state.panel.get() == Panel::Duplicate);
    let can_send = Signal::derive(move || form.valid() && !state.busy.get());
    let submit = Callback::new(move |()| state.preview(form.input()));
    let source = move || {
        let people = form.people.with(Vec::len);
        let who = if people == 1 {
            "de la persona que ves en la grilla".to_owned()
        } else {
            format!("de las {people} personas que ves en la grilla")
        };
        let what = match (form.period.get(), form.from.get()) {
            (Period::Week, Some(from)) => {
                let end = from.checked_add_days(Days::new(6)).unwrap_or(from);
                format!("de la semana del {}", super::grid::range_label(from, end))
            }
            (Period::Month, Some(from)) => {
                format!("de {}", crate::ui::calendar::month_title(from))
            }
            (_, None) => String::new(),
        };
        format!("Los turnos y descansos {what} {who}.")
    };
    let (destination, help) = match form.period.get_untracked() {
        Period::Week => (
            "Semana de destino",
            "Elegí cualquier día de la semana donde lo copiás.",
        ),
        Period::Month => (
            "Mes de destino",
            "Elegí cualquier día del mes donde lo copiás: cada día va al mismo número.",
        ),
    };
    view! {
        <Drawer
            open
            on_close=move |_| state.close()
            title="Duplicar planificación"
            id="turnos-duplicar"
            on_submit=submit
        >
            <DrawerSection title="Qué se copia" id="turnos-duplicar-origen">
                <p class="text-sm text-ink">{source}</p>
                <p class="text-sm text-ink-muted">
                    "Los días vacíos no cambian nada en el destino, y lo copiado queda en borrador hasta que publiques."
                </p>
            </DrawerSection>
            <DrawerSection title=destination help=help id="turnos-duplicar-destino">
                <DateField
                    label=destination
                    hide_label=true
                    value=form.to
                    required=true
                    id="turnos-duplicar-hasta"
                />
            </DrawerSection>
            {panel_notice(state)}
            <DrawerFooter slot>
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        on:click=move |_| state.close()
                    >
                        "Cancelar"
                    </Button>
                    <Button
                        kind=ButtonType::Submit
                        size=ButtonSize::Lg
                        class="flex-1"
                        disabled=Signal::derive(move || !can_send.get())
                    >
                        "Continuar"
                    </Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

// ---------------------------------------------------------------------------
// Who an assignment is for
// ---------------------------------------------------------------------------

/// The people an assignment is for: the chips of the chosen ones and the
/// list that adds another. Shared by the three panels.
#[component]
pub(crate) fn PeopleField(
    people: RwSignal<Vec<Uuid>>,
    adding: RwSignal<String>,
    range: StoredValue<ScheduleRange>,
    /// Prefix of the ids of the chips and the select.
    id: &'static str,
) -> impl IntoView {
    // The person chosen in the list joins the chosen ones (an effect: it
    // only runs in the browser, never while rendering).
    Effect::new(move |_| {
        let chosen = adding.get();
        if chosen.is_empty() {
            return;
        }
        if let Ok(id) = Uuid::parse_str(&chosen) {
            people.update(|people| {
                if !people.contains(&id) {
                    people.push(id);
                }
            });
        }
        adding.set(String::new());
    });
    let chosen = move || {
        let chosen = people.get();
        range.with_value(|range| {
            range
                .people
                .iter()
                .filter(|person| chosen.contains(&person.id))
                .map(|person| {
                    let id = person.id;
                    view! {
                        <Chip
                            label=person.name.clone()
                            remove_label=format!("Quitar a {}", person.name)
                            on_remove=Callback::new(move |_| {
                                people.update(|people| people.retain(|other| *other != id));
                            })
                        />
                    }
                })
                .collect_view()
        })
    };
    let others = move || {
        let chosen = people.get();
        let options: Vec<SelectOption> = range.with_value(|range| {
            range
                .people
                .iter()
                .filter(|person| !chosen.contains(&person.id))
                .map(|person| SelectOption::new(person.id.to_string(), person.name.clone()))
                .collect()
        });
        (!options.is_empty()).then(|| {
            view! {
                <SelectField
                    label="Agregar colaborador"
                    hide_label=true
                    value=adding
                    options
                    placeholder="Agregar colaborador"
                    id=id.to_string()
                />
            }
        })
    };
    view! {
        <div class="flex flex-wrap gap-2">{chosen}</div>
        {others}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turnos::grid::CellKey;
    use crate::turnos::schedule::{SchedulePerson, ScheduleShift};
    use crate::turnos::types::{PatternDay, PatternShift, ShiftRange, ShiftRanges};
    use chrono::NaiveTime;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn manana() -> ScheduleShift {
        ScheduleShift {
            id: Uuid::new_v4(),
            name: "Atención mañana".into(),
            color: "warning".into(),
            ranges: ShiftRanges(vec![ShiftRange {
                start: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                end: NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            }]),
            description: String::new(),
        }
    }

    fn pattern_rule(repeat: bool, until: Option<NaiveDate>, draft: bool) -> DayRule {
        DayRule {
            origin: RuleOrigin::Pattern {
                id: Uuid::new_v4(),
                pattern_id: Uuid::new_v4(),
                name: "Atención rotativa".into(),
                repeat,
                day: 3,
                length: 7,
            },
            start: date("2026-12-07"),
            until,
            include_holidays: false,
            draft,
            shift: Some(manana()),
        }
    }

    fn entry_rule(frequency: Frequency, until: Option<NaiveDate>) -> DayRule {
        DayRule {
            origin: RuleOrigin::Entry {
                id: Uuid::new_v4(),
                kind: EntryKind::Shift,
                frequency,
            },
            start: date("2026-12-07"),
            until,
            include_holidays: true,
            draft: false,
            shift: Some(manana()),
        }
    }

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    fn template(name: &str, color: &str, ranges: &[(&str, &str)]) -> ShiftTemplate {
        ShiftTemplate {
            id: Uuid::new_v4(),
            name: name.into(),
            color: color.into(),
            description: String::new(),
            ranges: ShiftRanges(
                ranges
                    .iter()
                    .map(|(start, end)| ShiftRange {
                        start: NaiveTime::parse_from_str(start, "%H:%M").unwrap(),
                        end: NaiveTime::parse_from_str(end, "%H:%M").unwrap(),
                    })
                    .collect(),
            ),
            archived: false,
            in_use: true,
        }
    }

    /// A week of one person with a published shift on Wednesday 09, for the
    /// panels' render tests.
    fn week_with_a_shift() -> (ScheduleRange, CellKey) {
        let ana = Uuid::new_v4();
        let mut wednesday = DaySchedule::new(ana, date("2026-12-09"));
        wednesday.rules.push(entry_rule(Frequency::Once, None));
        wednesday.shifts.push(manana());
        let range = ScheduleRange {
            start: date("2026-12-07"),
            end: date("2026-12-13"),
            people: vec![SchedulePerson {
                id: ana,
                name: "Ana Prueba".into(),
                ..Default::default()
            }],
            days: vec![
                wednesday,
                DaySchedule::new(ana, date("2026-12-10")),
                DaySchedule::new(ana, date("2026-12-11")),
            ],
            drafts: 0,
            conflicts: 0,
            own: None,
        };
        let key = CellKey {
            employee: ana,
            date: date("2026-12-09"),
        };
        (range, key)
    }

    #[test]
    fn an_empty_cell_offers_a_shift_a_rest_day_and_a_pattern() {
        let (range, key) = week_with_a_shift();
        let key = CellKey {
            employee: key.employee,
            date: date("2026-12-10"),
        };
        let html = render(|| {
            let state = GridState::new();
            state.open(Panel::Assign(key));
            let range = StoredValue::new(range);
            view! { <AssignPanel viewer=Viewer::ADMIN range state/> }
        });
        let order = [
            ">Asignar<",
            "Asignar o crear un turno",
            "Elegí uno del repositorio o armá uno nuevo para esta persona.",
            "Asignar día de descanso",
            "Asignar plantilla",
            "Aplicale un ciclo de turnos a esta persona.",
        ];
        let mut at = 0;
        for text in order {
            let found = html[at..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
            at += found + text.len();
        }
        for omitted in ["Sedes", "Ubicación"] {
            assert!(!html.contains(omitted), "{omitted}: {html}");
        }
    }

    #[test]
    fn the_detail_offers_to_edit_the_shift_to_who_writes_it() {
        let (range, key) = week_with_a_shift();
        let detail = |viewer: Viewer| {
            let range = range.clone();
            render(move || {
                let state = GridState::new();
                state.open(Panel::Detail(key));
                let range = StoredValue::new(range);
                view! { <DetailPanel viewer range state/> }
            })
        };
        // RR.HH. and the person's leader (S15) edit it.
        for viewer in [Viewer::ADMIN, Viewer::LEADER] {
            let html = detail(viewer);
            assert!(html.contains(">Editar turno<"), "{viewer:?}: {html}");
        }
        let html = detail(Viewer::PERSON);
        assert!(html.contains(">Detalle del turno<"), "{html}");
        assert!(!html.contains("Editar turno"), "{html}");
    }

    #[test]
    fn a_leader_assigns_from_the_repository_without_writing_it() {
        let (range, key) = week_with_a_shift();
        let empty = CellKey {
            employee: key.employee,
            date: date("2026-12-10"),
        };
        let assign = render({
            let range = range.clone();
            move || {
                let state = GridState::new();
                state.open(Panel::Assign(empty));
                let range = StoredValue::new(range);
                view! { <AssignPanel viewer=Viewer::LEADER range state/> }
            }
        });
        assert!(assign.contains(">Asignar un turno<"), "{assign}");
        assert!(!assign.contains("crear un turno"), "{assign}");
        assert!(!assign.contains("armá uno nuevo"), "{assign}");
        let catalog = Catalog {
            shifts: vec![template(
                "Atención mañana",
                "warning",
                &[("09:00", "15:00")],
            )],
            patterns: Vec::new(),
        };
        let shift_body = render({
            let (range, catalog) = (range.clone(), catalog.clone());
            move || {
                let state = GridState::new();
                state.open_shift(vec![key.employee], key.date);
                let range = StoredValue::new(range);
                view! { <ShiftBody viewer=Viewer::LEADER range form=state.shift catalog/> }
            }
        });
        assert!(shift_body.contains(">Atención mañana<"), "{shift_body}");
        assert!(
            !shift_body.contains("Armar un turno desde cero"),
            "a shift from scratch joins the repository: {shift_body}"
        );
        let pattern_body = render(move || {
            let state = GridState::new();
            state.open_pattern(Vec::new(), date("2026-12-07"));
            view! { <PatternBody viewer=Viewer::LEADER form=state.pattern catalog/> }
        });
        assert!(pattern_body.contains(">Plantilla</h3>"), "{pattern_body}");
        assert!(!pattern_body.contains("Crear plantilla"), "{pattern_body}");
        assert!(!pattern_body.contains("/admin/turnos"), "{pattern_body}");
    }

    #[test]
    fn a_leader_edits_the_rule_of_the_day_and_sees_the_shift_read_only() {
        let mut day = DaySchedule::new(Uuid::new_v4(), date("2026-12-09"));
        let mut rule = entry_rule(Frequency::Weekly, Some(date("2027-01-31")));
        rule.shift.as_mut().unwrap().description = "Caja".into();
        day.rules.push(rule);
        day.shifts.push(manana());
        let html = render(move || {
            let state = GridState::new();
            state.open_edit(&day);
            view! { <EditBody viewer=Viewer::LEADER form=state.edit name="Ana Prueba".to_owned() day/> }
        });
        // The shift's own fields are shown, not offered.
        assert!(html.contains(LEADER_EDIT), "{html}");
        assert!(!html.contains(IN_USE_EDIT), "{html}");
        let shown = crate::test_support::open_tags(&html, r#"data-turnos="turno-fijo""#);
        assert_eq!(shown.len(), 1, "{html}");
        assert!(html.contains(">Atención mañana<"), "{html}");
        assert!(html.contains(">09:00 - 15:00<"), "{html}");
        assert!(html.contains(">Caja<"), "{html}");
        assert!(!html.contains(r#"id="turnos-editar-nombre""#), "{html}");
        assert!(!html.contains(r#"type="time""#), "{html}");
        assert!(
            !html.contains(r#"aria-label="Agregar otro rango horario""#),
            "{html}"
        );
        // The rule of the day is edited as RR.HH. edits it.
        assert!(html.contains(r#"type="date""#), "{html}");
        assert!(html.contains(r#"value="2026-12-07""#), "{html}");
        assert!(html.contains(">Todas las semanas</option>"), "{html}");
        assert!(html.contains(">Incluir feriados<"), "{html}");
    }

    #[test]
    fn the_repository_step_offers_the_active_shifts_and_their_hours() {
        let (range, key) = week_with_a_shift();
        let catalog = Catalog {
            shifts: vec![
                template("Atención mañana", "warning", &[("09:00", "15:00")]),
                template(
                    "Partido",
                    "success",
                    &[("09:00", "13:00"), ("14:00", "18:00")],
                ),
            ],
            patterns: Vec::new(),
        };
        let html = render(move || {
            let state = GridState::new();
            state.open_shift(vec![key.employee], key.date);
            let range = StoredValue::new(range);
            view! { <ShiftBody viewer=Viewer::ADMIN range form=state.shift catalog/> }
        });
        let order = [
            "Armar un turno desde cero",
            "Cargá vos el nombre, el color y el horario.",
            "Repositorio de turnos",
            "Elegí un turno guardado; después podés ajustar lo que haga falta.",
            r#"placeholder="Buscar""#,
            ">Atención mañana<",
            ">09:00 - 15:00<",
            ">6h programadas<",
            ">Partido<",
            ">09:00 - 13:00 · 14:00 - 18:00<",
            ">8h programadas<",
        ];
        let mut at = 0;
        for text in order {
            let found = html[at..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
            at += found + text.len();
        }
        assert_eq!(
            crate::test_support::open_tags(&html, r#"data-turnos="turno-disponible""#).len(),
            2,
            "{html}"
        );
    }

    #[test]
    fn a_shift_from_scratch_has_its_fields_and_its_repetition() {
        let (range, key) = week_with_a_shift();
        let html = render(move || {
            let state = GridState::new();
            state.open_shift(vec![key.employee], key.date);
            state.shift.scratch();
            let range = StoredValue::new(range);
            view! { <ShiftBody viewer=Viewer::ADMIN range form=state.shift catalog=Catalog::default()/> }
        });
        // The fields of a shift, with the pieces of the repository's editor.
        assert!(html.contains("Nombre del turno"), "{html}");
        assert!(html.contains(">Azul</option>"), "{html}");
        assert!(html.contains(">Horario</h3>"), "{html}");
        assert_eq!(html.matches(r#"type="time""#).count(), 2, "{html}");
        assert!(
            html.contains(r#"aria-label="Agregar otro rango horario""#),
            "{html}"
        );
        assert!(
            html.contains(">0/250</p>"),
            "the description counter: {html}"
        );
        // The person and the date come from the cell.
        assert!(html.contains("Quitar a Ana Prueba"), "{html}");
        assert!(html.contains(r#"value="2026-12-09""#), "{html}");
        // The repetition and the holidays, as the artboard.
        assert!(html.contains("Repetir turno"), "{html}");
        assert!(html.contains("Incluir feriados"), "{html}");
    }

    #[test]
    fn a_repository_shift_is_not_edited_from_the_assign_panel() {
        let (range, key) = week_with_a_shift();
        let catalog = Catalog {
            shifts: vec![template(
                "Atención mañana",
                "warning",
                &[("09:00", "15:00")],
            )],
            patterns: Vec::new(),
        };
        let html = render(move || {
            let state = GridState::new();
            state.open_shift(vec![key.employee], key.date);
            let chosen = catalog.shifts[0].clone();
            state.shift.choose(chosen);
            let range = StoredValue::new(range);
            view! { <ShiftBody viewer=Viewer::ADMIN range form=state.shift catalog/> }
        });
        assert_eq!(
            crate::test_support::open_tags(&html, r#"data-turnos="turno-elegido""#).len(),
            1,
            "{html}"
        );
        assert!(html.contains(">Atención mañana<"), "{html}");
        assert!(!html.contains("Nombre del turno"), "no second copy: {html}");
    }

    #[test]
    fn the_pattern_step_offers_the_cycles_with_their_counts_and_hours() {
        let pattern = ShiftPattern {
            id: Uuid::new_v4(),
            name: "Lunes a viernes".into(),
            description: String::new(),
            archived: false,
            in_use: true,
            days: vec![
                PatternDay::worked(PatternShift::of(&template(
                    "Atención mañana",
                    "warning",
                    &[("09:00", "15:00")],
                ))),
                PatternDay::rest(),
            ],
        };
        let catalog = Catalog {
            shifts: Vec::new(),
            patterns: vec![pattern],
        };
        let html = render(move || {
            let state = GridState::new();
            state.open_pattern(Vec::new(), date("2026-12-07"));
            view! { <PatternBody viewer=Viewer::ADMIN form=state.pattern catalog/> }
        });
        let order = [
            ">Plantilla</h3>",
            r#"aria-label="Buscar plantilla""#,
            ">1 turno, 1 descanso<",
            ">Lunes a viernes<",
            ">6h totales<",
        ];
        let mut at = 0;
        for text in order {
            let found = html[at..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
            at += found + text.len();
        }
        assert_eq!(
            html.matches(r#"data-turnos="plantilla-disponible""#)
                .count(),
            1,
            "{html}"
        );
        assert!(
            html.contains(r#"href="/admin/turnos?tab=plantillas&amp;plantilla=nueva""#),
            "{html}"
        );
    }

    /// The warning of "Editar turno" says what reaches the people at once
    /// (the shift's own fields) and what stays a draft (the rule of the
    /// day), never that everything does.
    fn assert_truthful_warning(html: &str) {
        let warning = crate::test_support::open_tags(html, r#"data-turnos="en-uso""#);
        assert_eq!(warning.len(), 1, "{html}");
        assert!(
            html.contains(
                "Nombre, color, horarios y descripción son del turno: si los cambiás, los ven \
                 al instante todas las personas que lo tienen asignado. Fecha, repetición y \
                 feriados quedan en borrador hasta que publiques."
            ),
            "{html}"
        );
        assert!(
            !html.contains(super::super::editor::IN_USE_SHIFT),
            "the repository's line promises too much here: {html}"
        );
    }

    #[test]
    fn editing_a_pattern_day_shows_the_warning_and_the_pattern_block() {
        let mut day = DaySchedule::new(Uuid::new_v4(), date("2026-12-09"));
        day.rules.push(pattern_rule(true, None, false));
        day.shifts.push(manana());
        let html = render(move || {
            let state = GridState::new();
            state.open_edit(&day);
            let day = day.clone();
            view! { <EditBody viewer=Viewer::ADMIN form=state.edit name="Ana Prueba".to_owned() day/> }
        });
        assert_truthful_warning(&html);
        assert!(html.contains(">Datos de la plantilla</h3>"), "{html}");
        assert!(
            html.contains("Estos campos valen para toda la plantilla asignada"),
            "{html}"
        );
        assert!(html.contains(">Repetir plantilla<"), "{html}");
        assert!(html.contains(">Incluir feriados<"), "{html}");
        assert!(
            !html.contains(r#"type="date""#),
            "a pattern day has no date field: {html}"
        );
    }

    #[test]
    fn editing_a_manual_entry_shows_its_date_and_its_frequency() {
        let mut day = DaySchedule::new(Uuid::new_v4(), date("2026-12-09"));
        let mut rule = entry_rule(Frequency::Weekly, Some(date("2027-01-31")));
        rule.shift.as_mut().unwrap().description = "Caja".into();
        day.rules.push(rule);
        day.shifts.push(manana());
        let html = render(move || {
            let state = GridState::new();
            state.open_edit(&day);
            view! { <EditBody viewer=Viewer::ADMIN form=state.edit name="Ana Prueba".to_owned() day/> }
        });
        assert_truthful_warning(&html);
        assert!(html.contains(r#"type="date""#), "{html}");
        // The rule started on Monday 07; the form edits that start date.
        assert!(html.contains(r#"value="2026-12-07""#), "{html}");
        assert!(html.contains(">Repetición<"), "{html}");
        assert!(html.contains(">Todas las semanas</option>"), "{html}");
        assert!(html.contains(r#"value="2027-01-31""#), "{html}");
        assert!(
            html.contains("Caja"),
            "the description is in the fields: {html}"
        );
        assert!(!html.contains("Datos de la plantilla"), "{html}");
    }

    #[test]
    fn the_summary_of_the_repetition_reads_as_the_artboard() {
        assert_eq!(
            repeat_summary("daily", None),
            "Se repite todos los días, sin fecha de fin."
        );
        assert_eq!(
            repeat_summary("weekly", Some(date("2027-01-31"))),
            "Se repite todas las semanas, hasta el 31/01/2027."
        );
        assert_eq!(
            repeat_summary("", None),
            "No se repite: se asigna solo ese día."
        );
        assert_eq!(frequency_label("daily"), "Todos los días");
        assert_eq!(frequency_label("weekly"), "Todas las semanas");
    }

    #[test]
    fn a_pattern_is_assigned_repeating_and_without_holidays_by_default() {
        Owner::new().with(|| {
            let state = GridState::new();
            let ana = Uuid::new_v4();
            state.open_pattern(vec![ana], date("2026-12-09"));
            let form = state.pattern;
            assert!(form.repeat.get_untracked(), "repeating by default");
            assert!(!form.holidays.get_untracked(), "holidays off by default");
            assert_eq!(form.input(), None, "no pattern chosen yet");
            let pattern = Uuid::new_v4();
            form.chosen.set(Some(pattern));
            let input = form.input().unwrap();
            assert_eq!(input.employee_ids, vec![ana.to_string()]);
            assert_eq!(input.details.pattern_id, pattern.to_string());
            assert_eq!(input.details.start_date, "2026-12-09");
            assert!(input.details.repeat);
            assert_eq!(input.details.until, "");
            assert!(!input.details.include_holidays);
        });
    }

    #[test]
    fn the_repository_offers_only_the_active_items_that_match() {
        let mut archived = template("Vieja", "neutral", &[("09:00", "15:00")]);
        archived.archived = true;
        let rest_marker = template("Descanso", "neutral", &[("00:00", "00:00")]);
        let catalog = Catalog {
            shifts: vec![
                template("Mañana", "brand", &[("09:00", "17:00")]),
                template("Tarde", "warning", &[("14:00", "22:00")]),
                archived,
                rest_marker,
            ],
            patterns: vec![
                ShiftPattern {
                    id: Uuid::new_v4(),
                    name: "Rotativa".into(),
                    description: String::new(),
                    archived: false,
                    in_use: true,
                    days: vec![PatternDay::rest()],
                },
                ShiftPattern {
                    id: Uuid::new_v4(),
                    name: "Archivada".into(),
                    description: String::new(),
                    archived: true,
                    in_use: false,
                    days: vec![PatternDay::rest()],
                },
            ],
        };
        let names = |shifts: Vec<ShiftTemplate>| -> Vec<String> {
            shifts.into_iter().map(|shift| shift.name).collect()
        };
        assert_eq!(
            names(offered_shifts(&catalog, "")),
            ["Mañana", "Tarde"],
            "an archived shift and the rest-day row are no option"
        );
        assert_eq!(names(offered_shifts(&catalog, "  TARDE ")), ["Tarde"]);
        assert!(offered_shifts(&catalog, "noche").is_empty());
        let patterns: Vec<String> = offered_patterns(&catalog, "")
            .into_iter()
            .map(|pattern| pattern.name)
            .collect();
        assert_eq!(patterns, ["Rotativa"]);
    }

    #[test]
    fn the_detail_writes_dates_like_the_artboard() {
        assert_eq!(date_label(date("2026-12-09")), "09/DIC/2026");
        assert_eq!(date_label(date("2027-01-01")), "01/ENE/2027");
    }

    #[test]
    fn the_detail_says_where_a_day_comes_from_and_how_it_repeats() {
        let pattern = pattern_rule(true, None, false);
        assert_eq!(
            origin_note(&pattern).as_deref(),
            Some("Este turno viene de la plantilla Atención rotativa.")
        );
        assert_eq!(recurrence_text(&pattern), "Se repite sin fecha de fin");
        assert_eq!(holidays_text(&pattern), "No se asigna en feriados");
        let mut rest = pattern.clone();
        rest.shift = None;
        assert_eq!(
            origin_note(&rest).as_deref(),
            Some("Este descanso viene de la plantilla Atención rotativa.")
        );
        assert_eq!(
            recurrence_text(&pattern_rule(true, Some(date("2027-03-31")), false)),
            "Se repite hasta el 31/03/2027"
        );
        assert_eq!(
            recurrence_text(&pattern_rule(false, None, false)),
            "Un solo ciclo de 7 días, sin repetición"
        );

        let once = entry_rule(Frequency::Once, None);
        assert_eq!(origin_note(&once), None);
        assert_eq!(recurrence_text(&once), "No se repite");
        assert_eq!(holidays_text(&once), "También se asigna en feriados");
        assert_eq!(
            recurrence_text(&entry_rule(Frequency::Daily, None)),
            "Todos los días, sin fecha de fin"
        );
        assert_eq!(
            recurrence_text(&entry_rule(Frequency::Weekly, Some(date("2026-12-31")))),
            "Todas las semanas, hasta el 31/12/2026"
        );
    }

    #[test]
    fn a_rest_day_sends_its_repetition_only_when_it_repeats() {
        let ana = Uuid::new_v4();
        let single = rest_input(&[ana], "2026-12-11", false, WEEKLY, true, "2027-01-31");
        assert_eq!(
            single,
            RestDayInput {
                employee_ids: vec![ana.to_string()],
                date: "2026-12-11".into(),
                frequency: String::new(),
                until: String::new(),
            }
        );
        let forever = rest_input(&[ana], "2026-12-11", true, WEEKLY, false, "2027-01-31");
        assert_eq!(forever.frequency, "weekly");
        assert_eq!(forever.until, "");
        let until = rest_input(&[ana], " 2026-12-11 ", true, DAILY, true, "2027-01-31");
        assert_eq!(
            (
                until.date.as_str(),
                until.frequency.as_str(),
                until.until.as_str()
            ),
            ("2026-12-11", "daily", "2027-01-31")
        );
        assert_eq!(changes(1), "1 cambio");
        assert_eq!(changes(24), "24 cambios");
    }

    #[test]
    fn the_detail_of_a_pattern_day_reads_as_the_artboard() {
        let mut day = DaySchedule::new(Uuid::new_v4(), date("2026-12-09"));
        day.rules.push(pattern_rule(true, None, true));
        day.shifts.push(manana());
        day.draft = true;
        let html = render(|| view! { <DayDetail name="Ana Prueba".to_owned() day/> });

        let order = [
            "Este turno viene de la plantilla Atención rotativa.",
            ">Atención mañana<",
            ">Ámbar",
            ">Ana Prueba<",
            ">09/DIC/2026<",
            ">09:00 - 15:00<",
            ">Borrador<",
            ">Datos de la plantilla<",
            ">Se repite sin fecha de fin<",
            ">No se asigna en feriados<",
        ];
        let mut at = 0;
        for text in order {
            let found = html[at..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
            at += found + text.len();
        }
        assert!(html.contains("bg-warning"), "the colour's swatch: {html}");
        assert!(!html.contains("Publicado"), "{html}");
    }

    #[test]
    fn the_detail_shows_the_description_of_the_shift_when_it_has_one() {
        let mut day = DaySchedule::new(Uuid::new_v4(), date("2026-12-09"));
        let mut rule = entry_rule(Frequency::Once, None);
        if let Some(shift) = rule.shift.as_mut() {
            shift.description = "Apertura y atención al público hasta el mediodía.".into();
        }
        day.rules.push(rule);
        day.shifts.push(manana());
        let html = render(|| view! { <DayDetail name="Ana Prueba".to_owned() day/> });
        assert!(html.contains(">Descripción<"), "{html}");
        assert!(
            html.contains("Apertura y atención al público hasta el mediodía."),
            "{html}"
        );

        // A shift without one does not show an empty block.
        let mut plain = DaySchedule::new(Uuid::new_v4(), date("2026-12-09"));
        plain.rules.push(entry_rule(Frequency::Once, None));
        plain.shifts.push(manana());
        let html = render(|| view! { <DayDetail name="Ana Prueba".to_owned() day=plain/> });
        assert!(!html.contains(">Descripción<"), "{html}");
    }

    #[test]
    fn the_detail_of_a_pending_removal_says_so() {
        let mut day = DaySchedule::new(Uuid::new_v4(), date("2026-12-07"));
        let mut removed = entry_rule(Frequency::Once, None);
        removed.draft = true;
        day.removed.push(removed);
        day.draft = true;
        let html = render(|| view! { <DayDetail name="Ana Prueba".to_owned() day/> });
        assert!(html.contains(">Se quita al publicar<"), "{html}");
        assert!(html.contains(">No se repite<"), "{html}");
        assert!(html.contains(">Ana Prueba<"), "{html}");
    }
}

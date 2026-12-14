//! The side panels and the inline confirmation of the week of shifts
//! ([`super::grid`]): "Asignar" of an empty cell and "Asignar día de
//! descanso" (artboards `03-menus-de-celda.html#celda-vacia` and
//! `06-asignar-descanso-y-plantilla.html`), "Detalle del turno"
//! (`04-detalle-y-edicion.html`) and the question before publishing every
//! change or removing a day.
//!
//! The rest day takes the people and the date of the cell it was opened
//! from (none and the week's Monday from the "+" menu) and the repetition
//! the server supports: every day or every week, with or without an end.
//! The detail says where the day comes from (a pattern, a manual entry),
//! how it repeats, whether it lands on holidays and whether it is a draft;
//! RR.HH. publishes or discards the day's pending change from there.

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use uuid::Uuid;

use super::grid::{
    conflict_text, day_long, pending_ids, removal, shift_names, Act, CellKind, Confirm, GridState,
    Panel, Viewer,
};
use super::schedule::{
    DayRule, DaySchedule, EntryKind, Frequency, RestDayInput, RuleOrigin, ScheduleRange,
};
use super::types::color_of;
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Chip, DateField, Drawer, DrawerFooter,
    DrawerSection, Icon, IconName, SelectField, SelectOption, StatusPill, StatusTone, Toggle,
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
                    Act::PublishAll,
                )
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
                    act,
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
                    <Button
                        variant=variant
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.run(act.clone())
                    >
                        {yes}
                    </Button>
                </div>
            </div>
        }
        .into_any()
    }
}

// ---------------------------------------------------------------------------
// "Asignar" of an empty cell
// ---------------------------------------------------------------------------

/// The panel of an empty cell: its only option today is the rest day (a
/// shift and a pattern come with the next unit). A day emptied by a change
/// that is not published yet offers to publish or discard it.
#[component]
pub fn AssignPanel(range: StoredValue<ScheduleRange>, state: GridState) -> impl IntoView {
    let open = Signal::derive(move || matches!(state.panel.get(), Panel::Assign(_)));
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
                    <button
                        type="button"
                        class="flex w-full items-center gap-3 rounded-card border border-line bg-surface p-4 text-left transition-colors hover:bg-canvas focus-visible:outline-2 focus-visible:outline-brand-600"
                        on:click=move |_| state.open_rest(vec![key.employee], key.date)
                    >
                        <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-surface-muted text-ink">
                            <Icon name=IconName::Bed size=20/>
                        </span>
                        <span class="flex flex-1 flex-col">
                            <span class="text-base font-semibold text-ink">"Asignar día de descanso"</span>
                            <span class="text-sm text-ink-muted">
                                "Marcá este día como franco para esta persona."
                            </span>
                        </span>
                        <Icon name=IconName::ChevronRight size=20 class="shrink-0 text-ink-muted"/>
                    </button>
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
    // The person chosen in the list joins the chosen ones (an effect: it
    // only runs in the browser, never while rendering).
    Effect::new(move |_| {
        let chosen = form.adding.get();
        if chosen.is_empty() {
            return;
        }
        if let Ok(id) = Uuid::parse_str(&chosen) {
            form.people.update(|people| {
                if !people.contains(&id) {
                    people.push(id);
                }
            });
        }
        form.adding.set(String::new());
    });
    let can_send = Signal::derive(move || form.valid() && !state.busy.get());
    let chosen = move || {
        let people = form.people.get();
        range.with_value(|range| {
            range
                .people
                .iter()
                .filter(|person| people.contains(&person.id))
                .map(|person| {
                    let id = person.id;
                    view! {
                        <Chip
                            label=person.name.clone()
                            remove_label=format!("Quitar a {}", person.name)
                            on_remove=Callback::new(move |_| {
                                form.people.update(|people| people.retain(|other| *other != id));
                            })
                        />
                    }
                })
                .collect_view()
        })
    };
    let others = move || {
        let people = form.people.get();
        let options: Vec<SelectOption> = range.with_value(|range| {
            range
                .people
                .iter()
                .filter(|person| !people.contains(&person.id))
                .map(|person| SelectOption::new(person.id.to_string(), person.name.clone()))
                .collect()
        });
        (!options.is_empty()).then(|| {
            view! {
                <SelectField
                    label="Agregar colaborador"
                    hide_label=true
                    value=form.adding
                    options
                    placeholder="Agregar colaborador"
                    id="turnos-descanso-agregar"
                />
            }
        })
    };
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
                <div class="flex flex-wrap gap-2">{chosen}</div>
                {others}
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

/// The detail of a filled cell; RR.HH. publishes or discards its pending
/// change from the footer.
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
        let ids = pending();
        (viewer.writes() && !ids.is_empty()).then(|| {
            let publish = ids.clone();
            let busy = Signal::derive(move || state.busy.get());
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
        })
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
                Some(shift) => {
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
                    .into_any()
                }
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
            let hours = rule.shift.as_ref().map(|shift| {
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
            });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turnos::schedule::ScheduleShift;
    use crate::turnos::types::{ShiftRange, ShiftRanges};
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

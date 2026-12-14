//! The day editor of `04-editar-dia.html` (T7): one person's day in a side
//! panel, opened from a row's "Editar" in the time control or from a day of
//! the timesheet. It shows the time worked against the scheduled with its
//! bar, the scheduled shifts, the holiday or leave of the day, the punches
//! (the voided ones too, struck through) and the record of changes; RR.HH.
//! or the person's leader adds a record ("Nuevo registro": an entry, an
//! exit or both), changes the time of a punch or voids it, always with a
//! reason ([`super::corrections`]).
//!
//! Everything shown comes from [`open_day`]; a change goes through
//! [`correct_day`] and, once applied, the day, the table or timesheet
//! behind it and the person's clock read the server again.

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime};
use leptos::prelude::*;
use uuid::Uuid;

use super::corrections::{
    correct_day, open_day, parse_time, ChangeAction, ChangeLine, CorrectionInput, DayEditor,
    DayRef, EditorPunch, PunchChange, REASON_MAX,
};
use super::filters::hours;
use crate::attendance::clock::refusal_text;
use crate::attendance::format;
use crate::attendance::marks::MarkKind;
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Drawer, Icon, IconName, InputKind, KebabMenu,
    MenuItem, Skeleton, SkeletonKind, StatusPill, StatusTone, TextAreaField, TextField, Toasts,
};

/// The day the editor has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditTarget {
    pub employee: Uuid,
    pub date: NaiveDate,
}

/// What the editor is doing with its forms (one at a time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Only the day.
    #[default]
    Viewing,
    /// "Nuevo registro" open.
    Adding,
    /// "Cambiar hora" of a punch open.
    Retiming(Uuid),
    /// "Anular" of a punch open.
    Voiding(Uuid),
}

/// The fields of the editor and what it shares with the page behind it.
#[derive(Clone, Copy)]
pub struct EditorForm {
    pub mode: RwSignal<Mode>,
    /// "Nuevo registro": the entry and the exit (`hh:mm`, either may be empty).
    pub entry: RwSignal<String>,
    pub exit: RwSignal<String>,
    /// "Cambiar hora": the new time.
    pub time: RwSignal<String>,
    pub reason: RwSignal<String>,
    /// A change is on its way.
    pub busy: RwSignal<bool>,
    /// The refusal of the last change.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every change: only the latest one's answer is used.
    generation: RwSignal<u64>,
    /// Bumped once a change is applied: the day and the page read again.
    pub refresh: RwSignal<u64>,
    pub toasts: Toasts,
}

impl EditorForm {
    /// A form with its own refresh counter and messages.
    pub fn new() -> Self {
        Self::sharing(RwSignal::new(0), Toasts::new())
    }

    /// A form that refreshes the page's data and speaks with its messages.
    pub fn sharing(refresh: RwSignal<u64>, toasts: Toasts) -> Self {
        Self {
            mode: RwSignal::new(Mode::Viewing),
            entry: RwSignal::new(String::new()),
            exit: RwSignal::new(String::new()),
            time: RwSignal::new(String::new()),
            reason: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            refresh,
            toasts,
        }
    }

    /// Opens `mode` with empty fields.
    pub fn open(self, mode: Mode) {
        self.entry.set(String::new());
        self.exit.set(String::new());
        self.time.set(String::new());
        self.reason.set(String::new());
        self.notice.set(None);
        self.mode.set(mode);
    }

    /// Opens "Cambiar hora" of `punch`, with the time it has now.
    pub fn retime(self, punch: &EditorPunch) {
        self.open(Mode::Retiming(punch.id));
        self.time.set(format::time(punch.at));
    }

    /// Closes the open form; a change on its way is not waited for.
    pub fn close(self) {
        self.generation.update(|n| *n += 1);
        self.busy.set(false);
        self.open(Mode::Viewing);
    }

    /// Whether the reason has something to send.
    fn has_reason(self) -> bool {
        self.reason.with(|reason| !reason.trim().is_empty())
    }

    /// Sends `changes` of `day` with the reason; once applied, closes the
    /// form, reads everything again and says `done`. The answer is dropped
    /// when the editor is gone or a newer change started.
    fn send(self, day: DayRef, changes: Vec<PunchChange>, done: &'static str) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        let input = CorrectionInput {
            day,
            reason: self.reason.get_untracked(),
            changes,
        };
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let result = correct_day(input).await;
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(()) => {
                    self.open(Mode::Viewing);
                    self.refresh.update(|n| *n += 1);
                    self.toasts.push(
                        done,
                        Some("El cambio quedó registrado con su motivo.".to_owned()),
                    );
                }
                Err(err) => self.notice.set(Some(refusal_text(&err))),
            }
        });
    }
}

impl Default for EditorForm {
    fn default() -> Self {
        Self::new()
    }
}

/// "la entrada", "el regreso".
pub(crate) fn the(kind: MarkKind) -> &'static str {
    match kind {
        MarkKind::In => "la entrada",
        MarkKind::Out => "la salida",
        MarkKind::Pause => "la pausa",
        MarkKind::Resume => "el regreso",
    }
}

/// "de la entrada", "del regreso".
pub(crate) fn of_the(kind: MarkKind) -> &'static str {
    match kind {
        MarkKind::In => "de la entrada",
        MarkKind::Out => "de la salida",
        MarkKind::Pause => "de la pausa",
        MarkKind::Resume => "del regreso",
    }
}

/// "09:00" for a punch of `date`, "06:00 (día siguiente)" for one of the
/// day after, and its own date for any other ("08:00 (lunes 7 de
/// diciembre)": a run that started on a Friday and ended on a Monday).
pub fn time_on(at: NaiveDateTime, date: NaiveDate) -> String {
    let time = format::time(at);
    if at.date() == date {
        time
    } else if date.succ_opt() == Some(at.date()) {
        format!("{time} (día siguiente)")
    } else {
        format!("{time} ({})", crate::ui::calendar::long_date(at.date()))
    }
}

/// What a row of the record says it did.
pub fn change_text(change: &ChangeLine, date: NaiveDate) -> String {
    let at = |value: Option<NaiveDateTime>| value.map(|at| time_on(at, date)).unwrap_or_default();
    match change.action {
        ChangeAction::Add => format!("Agregó {} de las {}", the(change.kind), at(change.after)),
        ChangeAction::Retime => format!(
            "Cambió la hora {}: {} → {}",
            of_the(change.kind),
            at(change.before),
            at(change.after)
        ),
        ChangeAction::Void => format!("Anuló {} de las {}", the(change.kind), at(change.before)),
    }
}

/// "miércoles 9 de diciembre de 2026": the title of the panel.
pub fn title(date: NaiveDate) -> String {
    format!(
        "{} de {}",
        crate::ui::calendar::long_date(date),
        date.year()
    )
}

/// Whether an exit at `exit` closes, the morning after `date`, a run of the
/// day that started later than it: the new record's own entry when it has
/// one, or else the day's last effective entry with no exit after it.
pub fn exit_next_day(
    punches: &[EditorPunch],
    entry: Option<NaiveTime>,
    exit: NaiveTime,
    date: NaiveDate,
) -> bool {
    let started = entry.map(|entry| date.and_time(entry)).or_else(|| {
        let effective: Vec<&EditorPunch> = punches.iter().filter(|punch| !punch.voided).collect();
        let last_entry = effective
            .iter()
            .rposition(|punch| punch.kind == MarkKind::In)?;
        let closed = effective[last_entry..]
            .iter()
            .any(|punch| punch.kind == MarkKind::Out);
        (!closed).then(|| effective[last_entry].at)
    });
    started.is_some_and(|started| date.and_time(exit) <= started)
}

/// The changes of "Nuevo registro", or `None` while its times are not
/// complete and valid (at least one of them).
pub fn new_record(
    punches: &[EditorPunch],
    entry: &str,
    exit: &str,
    date: NaiveDate,
) -> Option<Vec<PunchChange>> {
    let read = |raw: &str| match raw.trim() {
        "" => Ok(None),
        raw => parse_time(raw).map(Some),
    };
    let (entry, exit) = (read(entry).ok()?, read(exit).ok()?);
    let mut changes = Vec::new();
    if let Some(entry) = entry {
        changes.push(PunchChange::Add {
            kind: MarkKind::In,
            time: entry.format("%H:%M").to_string(),
            next_day: false,
        });
    }
    if let Some(exit) = exit {
        changes.push(PunchChange::Add {
            kind: MarkKind::Out,
            time: exit.format("%H:%M").to_string(),
            next_day: exit_next_day(punches, entry, exit, date),
        });
    }
    (!changes.is_empty()).then_some(changes)
}

/// The side panel of the day `editing` names; nothing while it is `None`.
#[component]
pub fn DayEditorPanel(
    editing: RwSignal<Option<EditTarget>>,
    /// The page's data counter: bumped once a change is applied.
    refresh: RwSignal<u64>,
    toasts: Toasts,
) -> impl IntoView {
    let form = EditorForm::sharing(refresh, toasts);
    let data = Resource::new(
        move || (editing.get(), refresh.get()),
        |(target, _)| async move {
            match target {
                Some(target) => open_day(DayRef {
                    employee: target.employee.to_string(),
                    date: target.date.format("%Y-%m-%d").to_string(),
                })
                .await
                .map(Some),
                None => Ok(None),
            }
        },
    );
    let open = Signal::derive(move || editing.with(Option::is_some));
    let heading = move || {
        editing
            .get()
            .map(|target| title(target.date))
            .unwrap_or_default()
    };
    view! {
        {move || {
            let heading = heading();
            view! {
                <Drawer
                    open
                    on_close=move |_| {
                        form.close();
                        editing.set(None);
                    }
                    title=heading
                    id="control-editor"
                >
                    <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                        {move || Suspend::new(async move {
                            match data.await {
                                Ok(Some(editor)) => view! { <EditorBody editor form/> }.into_any(),
                                Ok(None) => ().into_any(),
                                Err(err) => view! {
                                    <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                        {refusal_text(&err)}
                                    </p>
                                }
                                .into_any(),
                            }
                        })}
                    </Transition>
                </Drawer>
            }
        }}
    }
}

/// The body of the editor for `editor`.
#[component]
pub fn EditorBody(editor: DayEditor, form: EditorForm) -> impl IntoView {
    let date = editor.date;
    let day_ref = DayRef {
        employee: editor.person.id.to_string(),
        date: date.format("%Y-%m-%d").to_string(),
    };
    let total = &editor.total;
    let line = &total.day;
    let percent = if total.scheduled_minutes > 0 {
        ((total.worked_minutes * 100 + total.scheduled_minutes / 2) / total.scheduled_minutes)
            .clamp(0, 100)
    } else {
        0
    };
    let scheduled = if line.leave {
        "Permiso aprobado".to_owned()
    } else if line.shifts.is_empty() && line.holiday.is_some() {
        "Feriado no laborable".to_owned()
    } else if line.shifts.is_empty() && line.rest {
        "Día de descanso".to_owned()
    } else {
        format!("{} programadas", hours(total.scheduled_minutes))
    };
    let shifts = line
        .shifts
        .iter()
        .map(|shift| {
            let name = match &shift.pattern {
                Some(pattern) => format!("{pattern} · {}", shift.name),
                None => shift.name.clone(),
            };
            view! {
                <div class="flex items-center gap-3 rounded-card border border-line bg-surface p-4">
                    <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-surface-muted text-ink-muted" aria-hidden="true">
                        <Icon name=IconName::CalendarClock size=20/>
                    </span>
                    <span class="flex min-w-0 flex-col">
                        <b class="truncate font-semibold text-ink">{name}</b>
                        <small class="text-sm tabular-nums text-ink-muted">{shift.ranges.clone()}</small>
                    </span>
                </div>
            }
        })
        .collect_view();
    let absences = absence_block(line.holiday.clone(), line.leave);
    let punches = StoredValue::new(editor.punches.clone());
    let list = editor
        .punches
        .iter()
        .map(|punch| view! { <PunchRow punch=punch.clone() date form day_ref=day_ref.clone()/> })
        .collect_view();
    let empty = editor.punches.is_empty().then(|| {
        view! {
            <p class="rounded-card bg-surface-muted p-4 text-center text-ink-muted">
                "Todavía no hay marcajes en este día."
            </p>
        }
    });
    let adding = {
        let day_ref = day_ref.clone();
        move || {
            (form.mode.get() == Mode::Adding).then(|| {
                view! { <NewRecord form punches date day_ref=day_ref.clone()/> }
            })
        }
    };
    view! {
        <div data-control="editor" class="flex flex-col gap-4">
            <div class="rounded-card bg-surface-muted p-4">
                <b class="block text-2xl font-semibold tabular-nums text-ink">{hours(total.worked_minutes)}</b>
                <div
                    role="img"
                    aria-label=format!("{percent}% de lo programado")
                    class="mt-3 h-1.5 overflow-hidden rounded-pill bg-line-strong"
                >
                    <span class="block h-full rounded-pill bg-brand-600" style=format!("width:{percent}%")></span>
                </div>
                <small class="mt-2 block text-right text-xs text-ink-muted">{scheduled}</small>
            </div>
            {shifts}
            {absences}
            <div class="flex items-center justify-between gap-4">
                <h3 class="text-base font-semibold text-ink">"Listado de marcajes"</h3>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    icon=IconName::Plus
                    on:click=move |_| form.open(Mode::Adding)
                >
                    "Nuevo registro"
                </Button>
            </div>
            {move || form.notice.get().map(|notice| view! {
                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">{notice}</p>
            })}
            {adding}
            {empty}
            <ul class="flex flex-col gap-2">{list}</ul>
            <Record changes=editor.changes.clone() date/>
        </div>
    }
}

/// "Vacaciones, permisos y feriados": the day's holiday and leave.
fn absence_block(holiday: Option<String>, leave: bool) -> Option<impl IntoView> {
    if holiday.is_none() && !leave {
        return None;
    }
    let item = |small: &'static str, name: String, pill: Option<&'static str>| {
        view! {
            <div class="flex items-center gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-surface-muted" aria-hidden="true">
                    <Icon name=IconName::Calendar size=20/>
                </span>
                <span class="flex min-w-0 flex-1 flex-col">
                    <small class="text-xs text-ink-muted">{small}</small>
                    <b class="font-semibold text-ink">{name}</b>
                </span>
                {pill.map(|pill| view! { <StatusPill tone=StatusTone::Danger>{pill}</StatusPill> })}
            </div>
        }
    };
    Some(view! {
        <section aria-labelledby="control-editor-ausencias" class="flex flex-col gap-3">
            <h3 id="control-editor-ausencias" class="text-base font-semibold text-ink">
                "Vacaciones, permisos y feriados"
            </h3>
            {holiday.map(|name| item("Feriado", name, Some("No laborable")))}
            {leave.then(|| item("Permiso", "Permiso aprobado".to_owned(), None))}
        </section>
    })
}

/// One punch of the list, with its actions, and its open form.
#[component]
fn PunchRow(
    punch: EditorPunch,
    date: NaiveDate,
    form: EditorForm,
    day_ref: DayRef,
) -> impl IntoView {
    let id = punch.id;
    let time = time_on(punch.at, date);
    let spoken = format!("{} de las {}", the(punch.kind), format::time(punch.at));
    let actions = (!punch.voided).then(|| {
        let target = punch.clone();
        let act = Callback::new(move |key: String| match key.as_str() {
            "hora" => form.retime(&target),
            "anular" => form.open(Mode::Voiding(id)),
            _ => {}
        });
        view! {
            <KebabMenu
                items=vec![
                    MenuItem::new("hora", "Cambiar hora").with_icon(IconName::Clock),
                    MenuItem::new("anular", "Anular").with_icon(IconName::X).danger(),
                ]
                on_select=act
                label=format!("Acciones {} de las {}", of_the(punch.kind), format::time(punch.at))
                size=ButtonSize::Sm
                id=format!("control-marcaje-{id}")
            />
        }
    });
    let voided = punch.voided.then(|| {
        view! { <StatusPill tone=StatusTone::Neutral>"Anulado"</StatusPill> }
    });
    let next_day = punch.at.date() != date;
    let retime_heading = format!(
        "Cambiar la hora {} de las {}",
        of_the(punch.kind),
        format::time(punch.at)
    );
    let void_heading = format!("Anular {spoken}");
    let open_form = {
        move || match form.mode.get() {
            Mode::Retiming(open) if open == id => Some(
                view! {
                    <Change
                        form
                        heading=retime_heading.clone()
                        help=None
                        with_time=true
                        submit="Guardar"
                        on_submit=Callback::new({
                            let day_ref = day_ref.clone();
                            move |_| {
                                let Ok(time) = parse_time(&form.time.get_untracked()) else {
                                    return;
                                };
                                form.send(
                                    day_ref.clone(),
                                    vec![PunchChange::Retime {
                                        punch: id.to_string(),
                                        time: time.format("%H:%M").to_string(),
                                        next_day,
                                    }],
                                    "Cambiaste la hora del marcaje",
                                );
                            }
                        })
                    />
                }
                .into_any(),
            ),
            Mode::Voiding(open) if open == id => Some(
                view! {
                    <Change
                        form
                        heading=void_heading.clone()
                        help=Some("El marcaje queda guardado y anulado: deja de contar.")
                        with_time=false
                        submit="Anular marcaje"
                        on_submit=Callback::new({
                            let day_ref = day_ref.clone();
                            move |_| {
                                form.send(
                                    day_ref.clone(),
                                    vec![PunchChange::Void { punch: id.to_string() }],
                                    "Anulaste el marcaje",
                                );
                            }
                        })
                    />
                }
                .into_any(),
            ),
            _ => None,
        }
    };
    let time_class = if punch.voided {
        "text-lg font-semibold tabular-nums text-ink-muted line-through"
    } else {
        "text-lg font-semibold tabular-nums text-ink"
    };
    view! {
        <li
            data-control="marcaje"
            data-anulado=punch.voided.then_some("true")
            class="flex items-center gap-3 rounded-control border border-line bg-surface px-4 py-3"
        >
            <span class="inline-flex size-9 shrink-0 items-center justify-center rounded-pill bg-surface-muted text-ink-muted" aria-hidden="true">
                <Icon name=punch.kind.icon() size=18/>
            </span>
            <span class="flex flex-1 flex-col">
                <b class="font-semibold text-ink">{punch.kind.label()}</b>
            </span>
            <span class=time_class>{time}</span>
            {voided}
            {actions}
        </li>
        {open_form}
    }
}

/// The form of a change of one punch: its new time (when `with_time`) and
/// the reason.
#[component]
fn Change(
    form: EditorForm,
    heading: String,
    help: Option<&'static str>,
    with_time: bool,
    submit: &'static str,
    on_submit: Callback<()>,
) -> impl IntoView {
    let disabled = Signal::derive(move || {
        form.busy.get()
            || !form.has_reason()
            || (with_time && form.time.with(|time| parse_time(time).is_err()))
    });
    view! {
        <li class="list-none">
            <form
                aria-label=heading.clone()
                class="flex flex-col gap-3 rounded-card bg-surface-muted p-4"
                on:submit=move |ev| {
                    ev.prevent_default();
                    on_submit.run(());
                }
            >
                <p class="font-semibold text-ink">{heading.clone()}</p>
                {help.map(|help| view! { <p class="text-sm text-ink-muted">{help}</p> })}
                {with_time.then(|| view! {
                    <TextField label="Nueva hora" value=form.time kind=InputKind::Time id="control-editor-hora" required=true/>
                })}
                <TextAreaField
                    label="Motivo"
                    value=form.reason
                    max_length=REASON_MAX
                    rows=3
                    required=true
                    id="control-editor-motivo"
                />
                <div class="flex gap-4">
                    <Button variant=ButtonVariant::Text class="flex-1" on:click=move |_| form.open(Mode::Viewing)>
                        "Cancelar"
                    </Button>
                    <Button
                        kind=ButtonType::Submit
                        variant=if with_time { ButtonVariant::Primary } else { ButtonVariant::Danger }
                        class="flex-1"
                        disabled
                    >
                        {submit}
                    </Button>
                </div>
            </form>
        </li>
    }
}

/// "Nuevo registro": an entry, an exit or both, and the reason.
#[component]
fn NewRecord(
    form: EditorForm,
    punches: StoredValue<Vec<EditorPunch>>,
    date: NaiveDate,
    day_ref: DayRef,
) -> impl IntoView {
    let changes = move || {
        punches.with_value(|punches| new_record(punches, &form.entry.get(), &form.exit.get(), date))
    };
    let disabled =
        Signal::derive(move || form.busy.get() || !form.has_reason() || changes().is_none());
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if let Some(changes) = punches.with_value(|punches| {
            new_record(
                punches,
                &form.entry.get_untracked(),
                &form.exit.get_untracked(),
                date,
            )
        }) {
            form.send(day_ref.clone(), changes, "Creaste el registro");
        }
    };
    view! {
        <form
            aria-labelledby="control-editor-nuevo"
            class="overflow-hidden rounded-card bg-surface-muted"
            on:submit=submit
        >
            <h4 id="control-editor-nuevo" class="px-6 py-4 font-semibold text-ink">"Nuevo registro"</h4>
            <div class="mx-px flex flex-col gap-3 bg-surface p-4">
                <TextField label="Entrada" value=form.entry kind=InputKind::Time id="control-editor-entrada"/>
                <div role="separator" class="border-t border-line"></div>
                <TextField label="Salida" value=form.exit kind=InputKind::Time id="control-editor-salida"/>
                <TextAreaField
                    label="Motivo"
                    value=form.reason
                    max_length=REASON_MAX
                    rows=3
                    required=true
                    id="control-editor-motivo"
                />
            </div>
            <div class="mx-px mb-px flex gap-4 rounded-b-card border-t border-line bg-surface px-4 py-3">
                <Button variant=ButtonVariant::Text class="flex-1" on:click=move |_| form.open(Mode::Viewing)>
                    "Cancelar"
                </Button>
                <Button kind=ButtonType::Submit class="flex-1" disabled>
                    "Crear registro"
                </Button>
            </div>
        </form>
    }
}

/// "Registro de cambios": who changed what, when, from what to what, and
/// why.
#[component]
fn Record(changes: Vec<ChangeLine>, date: NaiveDate) -> impl IntoView {
    let body = if changes.is_empty() {
        view! { <p class="text-sm text-ink-muted">"Sin cambios registrados."</p> }.into_any()
    } else {
        let rows = changes
            .iter()
            .map(|change| {
                let when = change.when.format("%d/%m/%Y %H:%M").to_string();
                view! {
                    <li class="flex flex-col gap-0.5 rounded-control border border-line bg-surface px-4 py-3 text-sm">
                        <p class="font-semibold text-ink">
                            {change.author.clone()}
                            <span class="font-normal text-ink-muted">{format!(" · {when}")}</span>
                        </p>
                        <p class="text-ink">{change_text(change, date)}</p>
                        <p class="text-ink-muted">{format!("Motivo: {}", change.reason)}</p>
                    </li>
                }
            })
            .collect_view();
        view! { <ol class="flex flex-col gap-2">{rows}</ol> }.into_any()
    };
    view! {
        <section aria-labelledby="control-editor-registro" class="flex flex-col gap-3">
            <h3 id="control-editor-registro" class="text-base font-semibold text-ink">"Registro de cambios"</h3>
            {body}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: &str, time: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M").unwrap()
    }

    fn time(text: &str) -> NaiveTime {
        NaiveTime::parse_from_str(text, "%H:%M").unwrap()
    }

    fn punch(time: &str, kind: MarkKind, voided: bool) -> EditorPunch {
        EditorPunch {
            id: Uuid::new_v4(),
            at: at("2026-12-09", time),
            kind,
            voided,
        }
    }

    #[test]
    fn a_punch_of_another_day_says_which() {
        let friday = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        assert_eq!(time_on(at("2026-12-04", "09:00"), friday), "09:00");
        assert_eq!(
            time_on(at("2026-12-05", "06:00"), friday),
            "06:00 (día siguiente)"
        );
        assert_eq!(
            time_on(at("2026-12-07", "08:00"), friday),
            "08:00 (lunes 7 de diciembre)"
        );
    }

    #[test]
    fn changing_the_time_starts_from_the_punchs_own() {
        leptos::prelude::Owner::new().with(|| {
            let form = EditorForm::new();
            form.reason.set("Algo de antes".into());
            let mut entry = punch("09:00", MarkKind::In, false);
            entry.at += chrono::TimeDelta::seconds(37);
            form.retime(&entry);
            assert_eq!(form.mode.get_untracked(), Mode::Retiming(entry.id));
            assert_eq!(form.time.get_untracked(), "09:00");
            assert_eq!(
                form.reason.get_untracked(),
                "",
                "a new change, a new reason"
            );
        });
    }

    #[test]
    fn a_new_records_exit_before_its_entry_is_the_morning_after() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let night = new_record(&[], "22:00", "06:00", date).unwrap();
        assert_eq!(
            night,
            vec![
                PunchChange::Add {
                    kind: MarkKind::In,
                    time: "22:00".into(),
                    next_day: false
                },
                PunchChange::Add {
                    kind: MarkKind::Out,
                    time: "06:00".into(),
                    next_day: true
                },
            ]
        );
        // A lone exit closes the day's open run: the morning after when it
        // started later.
        let open = [punch("22:00", MarkKind::In, false)];
        assert!(exit_next_day(&open, None, time("06:00"), date));
        assert!(!exit_next_day(&open, None, time("23:00"), date));
        let closed = [
            punch("09:00", MarkKind::In, false),
            punch("17:00", MarkKind::Out, false),
        ];
        assert!(!exit_next_day(&closed, None, time("08:00"), date));
        // Nothing typed, or a time that is not one: nothing to send.
        assert_eq!(new_record(&[], "", "", date), None);
        assert_eq!(new_record(&[], "9", "", date), None);
    }
}

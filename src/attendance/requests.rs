//! "Solicitudes de corrección" of the Reloj page (S7 and S15 of
//! `odd/tasks/asistencia.md`, T7; L23): the collaborator does not edit their
//! own punches, they ask for the correction of a day and their direct
//! leader or RR.HH. decides it
//! ([`crate::control_horario::requests`]).
//!
//! "Pedir corrección" opens a side panel: the day (today or up to
//! [`REQUEST_DAYS_BACK`] days before, the company's), the person's punches
//! of that day, each one with "Cambiar hora" or "Anular", "Agregar
//! marcajes" (an entry, an exit or both) and the mandatory reason. Below,
//! the person's requests with their state, the changes, the reason and the
//! decider's note; a pending one can be cancelled. Once one is approved, the
//! history above shows the corrected punches (it reads the same punches).
//!
//! Everything shown comes from the server; the form's state lives in the
//! section, above the lists a refresh rebuilds.

use chrono::NaiveDate;
use leptos::prelude::*;
use uuid::Uuid;

use super::clock::refusal_text;
use super::format;
use crate::control_horario::approvals::{status_tone, RequestSummary};
use crate::control_horario::corrections::{
    parse_time, CorrectionInput, DayRef, EditorPunch, PunchChange, REASON_MAX,
};
use crate::control_horario::editor::{new_record, of_the, time_on, title};
use crate::control_horario::requests::{
    ask_correction, cancel_request, my_day, my_requests, OwnDay, OwnRequests, RequestLine,
    RequestStatus, REQUEST_DAYS_BACK,
};
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, DateField, Drawer, Icon, IconName, InputKind,
    Skeleton, SkeletonKind, StatusPill, StatusTone, TextAreaField, TextField, Toasts,
};

/// What the form does with one of the day's punches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PunchEdit {
    /// "Cambiar hora": the new time (`hh:mm`), on the day after when the
    /// punch is a night run's exit.
    Retime { time: String, next_day: bool },
    /// "Anular".
    Void,
}

/// The changes the form asks for on `date`: the edits of `punches` (only the
/// effective ones, in order) and the new entry and exit; `None` while
/// nothing is asked or a time is not one.
pub fn requested_changes(
    punches: &[EditorPunch],
    edits: &[(Uuid, PunchEdit)],
    entry: &str,
    exit: &str,
    date: NaiveDate,
) -> Option<Vec<PunchChange>> {
    let mut changes = Vec::new();
    // The day as these edits leave it: a new exit closes what is still open
    // after them.
    let mut after = Vec::with_capacity(punches.len());
    for punch in punches {
        let mut left = punch.clone();
        let edit = (!punch.voided)
            .then(|| {
                edits
                    .iter()
                    .find(|(id, _)| *id == punch.id)
                    .map(|(_, edit)| edit)
            })
            .flatten();
        match edit {
            Some(PunchEdit::Retime { time, next_day }) => {
                let time = parse_time(time).ok()?;
                let day = if *next_day {
                    date.succ_opt().unwrap_or(date)
                } else {
                    date
                };
                left.at = day.and_time(time);
                changes.push(PunchChange::Retime {
                    punch: punch.id.to_string(),
                    time: time.format("%H:%M").to_string(),
                    next_day: *next_day,
                });
            }
            Some(PunchEdit::Void) => {
                left.voided = true;
                changes.push(PunchChange::Void {
                    punch: punch.id.to_string(),
                });
            }
            None => {}
        }
        after.push(left);
    }
    if !(entry.trim().is_empty() && exit.trim().is_empty()) {
        after.sort_by_key(|punch| punch.at);
        changes.extend(new_record(&after, entry, exit, date)?);
    }
    (!changes.is_empty()).then_some(changes)
}

/// The form of a request and what it shares with the section.
#[derive(Clone, Copy)]
pub struct AskForm {
    /// The side panel is open.
    pub open: RwSignal<bool>,
    /// The day (`AAAA-MM-DD`).
    pub date: RwSignal<String>,
    pub edits: RwSignal<Vec<(Uuid, PunchEdit)>>,
    /// "Agregar marcajes" (`hh:mm`, either may be empty).
    pub entry: RwSignal<String>,
    pub exit: RwSignal<String>,
    pub reason: RwSignal<String>,
    /// A request is on its way.
    pub busy: RwSignal<bool>,
    /// The refusal of the last request.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every request: only the latest one's answer is used.
    generation: RwSignal<u64>,
    /// Bumped once something changed: the list is read again.
    pub refresh: RwSignal<u64>,
    pub toasts: Toasts,
}

impl AskForm {
    pub fn new(toasts: Toasts) -> Self {
        Self {
            open: RwSignal::new(false),
            date: RwSignal::new(String::new()),
            edits: RwSignal::new(Vec::new()),
            entry: RwSignal::new(String::new()),
            exit: RwSignal::new(String::new()),
            reason: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            refresh: RwSignal::new(0),
            toasts,
        }
    }

    /// Opens the panel on `date`, with every field empty.
    pub fn start(self, date: NaiveDate) {
        self.generation.update(|n| *n += 1);
        self.busy.set(false);
        self.edits.set(Vec::new());
        self.entry.set(String::new());
        self.exit.set(String::new());
        self.reason.set(String::new());
        self.notice.set(None);
        self.date.set(date.format("%Y-%m-%d").to_string());
        self.open.set(true);
    }

    /// Closes the panel; a request on its way is not waited for.
    pub fn close(self) {
        self.generation.update(|n| *n += 1);
        self.busy.set(false);
        self.open.set(false);
    }

    /// Sets (or with `None` drops) what is done with the punch `id`.
    pub fn set_edit(self, id: Uuid, edit: Option<PunchEdit>) {
        self.edits.update(|edits| {
            edits.retain(|(seen, _)| *seen != id);
            if let Some(edit) = edit {
                edits.push((id, edit));
            }
        });
    }

    /// Sends `input`; once recorded, closes the panel, reads the list again
    /// and says so.
    fn send(self, input: CorrectionInput) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let result = ask_correction(input).await;
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(()) => {
                    self.open.set(false);
                    self.refresh.update(|n| *n += 1);
                    self.toasts.push(
                        "Enviaste la solicitud",
                        Some("Tu líder o RR.HH. la van a revisar.".to_owned()),
                    );
                }
                Err(err) => self.notice.set(Some(refusal_text(&err))),
            }
        });
    }
}

/// The section of the Reloj page: the person's requests and the panel to
/// ask for one.
#[component]
pub fn CorrectionRequests(toasts: Toasts) -> impl IntoView {
    let form = AskForm::new(toasts);
    let data = Resource::new(move || form.refresh.get(), |_| my_requests());
    let day = Resource::new(
        move || (form.open.get(), form.date.get()),
        |(open, date)| async move {
            if !open || date.trim().is_empty() {
                return Ok(None);
            }
            my_day(date).await.map(Some)
        },
    );
    let heading = || {
        view! {
            <h2 id="solicitudes-titulo" class="text-base font-semibold text-ink">
                "Solicitudes de corrección"
            </h2>
        }
    };
    view! {
        <section aria-labelledby="solicitudes-titulo" data-control="mis-solicitudes" class="flex flex-col gap-3">
            <Suspense fallback=move || view! { {heading()} <Skeleton kind=SkeletonKind::List rows=2/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(own) => view! { <RequestsList own form/> }.into_any(),
                        Err(err) => view! {
                            {heading()}
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Suspense>
        </section>
        <AskPanel form data day/>
    }
}

/// The heading with "Pedir corrección", and the person's requests.
#[component]
pub fn RequestsList(own: OwnRequests, form: AskForm) -> impl IntoView {
    let today = own.today;
    let body = if own.requests.is_empty() {
        view! {
            <p class="rounded-card border border-line bg-surface px-4 py-6 text-center text-sm text-ink-muted">
                "Todavía no pediste correcciones. Si te olvidaste de marcar o marcaste mal, pedí la corrección de ese día."
            </p>
        }
        .into_any()
    } else {
        view! {
            <ul class="flex flex-col gap-2">
                {own.requests.into_iter().map(|line| view! { <RequestCard line form/> }).collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        <div class="flex flex-wrap items-center justify-between gap-4">
            <h2 id="solicitudes-titulo" class="text-base font-semibold text-ink">
                "Solicitudes de corrección"
            </h2>
            <Button
                variant=ButtonVariant::Outline
                size=ButtonSize::Sm
                icon=IconName::Plus
                on:click=move |_| form.start(today)
            >
                "Pedir corrección"
            </Button>
        </div>
        {body}
    }
}

/// One request: the day, its state, the changes, the reason, the decision
/// and, while pending, "Cancelar solicitud".
#[component]
fn RequestCard(line: RequestLine, form: AskForm) -> impl IntoView {
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let id = line.id.to_string();
    let cancel = move |_| {
        if busy.get_untracked() {
            return;
        }
        let _ = busy.try_set(true);
        let _ = error.try_set(None);
        let id = id.clone();
        leptos::task::spawn_local(async move {
            let result = cancel_request(id).await;
            // This card is rebuilt by the refresh: its own state is written
            // with `try_*`.
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let _ = form.refresh.try_update(|n| *n += 1);
                    form.toasts.push("Cancelaste la solicitud", None);
                }
                Err(err) => {
                    let _ = error.try_set(Some(refusal_text(&err)));
                }
            }
        });
    };
    let pending = line.status == RequestStatus::Pending;
    view! {
        <li
            data-control="mi-solicitud"
            data-estado=line.status.as_str()
            class="flex flex-col gap-3 rounded-card border border-line bg-surface p-4 shadow-card"
        >
            <div class="flex flex-wrap items-center justify-between gap-3">
                <p class="font-semibold text-ink">{title(line.date)}</p>
                <StatusPill tone=status_tone(line.status)>{line.status.label()}</StatusPill>
            </div>
            <RequestSummary line=line.clone()/>
            {move || error.get().map(|text| view! { <p role="alert" class="text-sm text-danger-fg">{text}</p> })}
            {pending.then(|| view! {
                <div>
                    <Button variant=ButtonVariant::Text size=ButtonSize::Sm disabled=busy on:click=cancel>
                        "Cancelar solicitud"
                    </Button>
                </div>
            })}
        </li>
    }
}

/// The side panel of "Pedir corrección".
#[component]
fn AskPanel(
    form: AskForm,
    data: Resource<Result<OwnRequests, ServerFnError>>,
    day: Resource<Result<Option<OwnDay>, ServerFnError>>,
) -> impl IntoView {
    view! {
        <Drawer
            open=form.open
            on_close=move |_| form.close()
            title="Pedir corrección"
            id="asistencia-solicitud"
        >
            <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                {move || Suspend::new(async move {
                    data.await.ok().map(|own| view! { <AskBody own form day/> })
                })}
            </Suspense>
        </Drawer>
    }
}

/// The day and, once its punches are read, what to change of it.
#[component]
fn AskBody(
    own: OwnRequests,
    form: AskForm,
    day: Resource<Result<Option<OwnDay>, ServerFnError>>,
) -> impl IntoView {
    let help = format!("Hoy o hasta {REQUEST_DAYS_BACK} días atrás.");
    view! {
        <div data-control="pedir" class="flex flex-col gap-4">
            <p class="text-sm text-ink-muted">
                "Tu líder o RR.HH. revisan la solicitud; los marcajes cambian recién cuando la aprueban."
            </p>
            <DateField
                label="Día"
                value=form.date
                min=own.earliest.format("%Y-%m-%d").to_string()
                max=own.today.format("%Y-%m-%d").to_string()
                help=help
                required=true
                id="solicitud-dia"
            />
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::List rows=2/> }>
                {move || Suspend::new(async move {
                    match day.await {
                        Ok(Some(day)) => view! { <DayChoices day form/> }.into_any(),
                        Ok(None) => view! {
                            <p class="text-sm text-ink-muted">"Elegí un día para ver tus marcajes."</p>
                        }
                        .into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        </div>
    }
}

/// The day's punches with their changes, the new ones, the reason and
/// "Enviar solicitud".
#[component]
fn DayChoices(day: OwnDay, form: AskForm) -> impl IntoView {
    let date = day.date;
    let employee = day.employee;
    let punches = StoredValue::new(day.punches.clone());
    let changes = move |tracked: bool| {
        punches.with_value(|punches| {
            if tracked {
                requested_changes(
                    punches,
                    &form.edits.get(),
                    &form.entry.get(),
                    &form.exit.get(),
                    date,
                )
            } else {
                requested_changes(
                    punches,
                    &form.edits.get_untracked(),
                    &form.entry.get_untracked(),
                    &form.exit.get_untracked(),
                    date,
                )
            }
        })
    };
    let disabled = Signal::derive(move || {
        form.busy.get()
            || form.reason.with(|reason| reason.trim().is_empty())
            || changes(true).is_none()
    });
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if let Some(changes) = changes(false) {
            form.send(CorrectionInput {
                day: DayRef {
                    employee: employee.to_string(),
                    date: date.format("%Y-%m-%d").to_string(),
                },
                reason: form.reason.get_untracked(),
                changes,
            });
        }
    };
    let list = if day.punches.is_empty() {
        view! {
            <p class="rounded-card bg-surface-muted p-4 text-center text-sm text-ink-muted">
                "No tenés marcajes en ese día."
            </p>
        }
        .into_any()
    } else {
        view! {
            <ul class="flex flex-col gap-2">
                {day.punches.iter().map(|punch| view! { <PunchChoice punch=punch.clone() date form/> }).collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        <form aria-label="Pedir corrección" class="flex flex-col gap-4" on:submit=submit>
            <section aria-labelledby="solicitud-marcajes" class="flex flex-col gap-2">
                <h3 id="solicitud-marcajes" class="text-base font-semibold text-ink">"Tus marcajes de ese día"</h3>
                {list}
            </section>
            <section aria-labelledby="solicitud-nuevos" class="flex flex-col gap-3">
                <h3 id="solicitud-nuevos" class="text-base font-semibold text-ink">"Agregar marcajes"</h3>
                <TextField label="Entrada" value=form.entry kind=InputKind::Time id="solicitud-entrada" optional=true/>
                <TextField label="Salida" value=form.exit kind=InputKind::Time id="solicitud-salida" optional=true/>
            </section>
            <TextAreaField
                label="Motivo"
                value=form.reason
                max_length=REASON_MAX
                rows=3
                required=true
                id="solicitud-motivo"
            />
            {move || form.notice.get().map(|notice| view! {
                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">{notice}</p>
            })}
            <div class="flex gap-4">
                <Button variant=ButtonVariant::Text class="flex-1" on:click=move |_| form.close()>
                    "Cancelar"
                </Button>
                <Button kind=ButtonType::Submit class="flex-1" disabled>
                    "Enviar solicitud"
                </Button>
            </div>
        </form>
    }
}

/// What the form does with an edit: nothing, a new time, or voiding it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Keep,
    Retime,
    Void,
}

/// One punch of the day: its kind and time, and "Cambiar hora" / "Anular"
/// (a voided one only says so).
#[component]
fn PunchChoice(punch: EditorPunch, date: NaiveDate, form: AskForm) -> impl IntoView {
    let id = punch.id;
    let at = punch.at;
    let kind = punch.kind;
    let next_day = at.date() != date;
    let shown = time_on(at, date);
    let edit = move || {
        form.edits.with(|edits| {
            edits
                .iter()
                .find(|(seen, _)| *seen == id)
                .map(|(_, edit)| edit.clone())
        })
    };
    let mode = Memo::new(move |_| match edit() {
        None => Mode::Keep,
        Some(PunchEdit::Retime { .. }) => Mode::Retime,
        Some(PunchEdit::Void) => Mode::Void,
    });
    let new_time = move || match edit() {
        Some(PunchEdit::Retime { time, .. }) => time,
        _ => String::new(),
    };
    let spoken = format!("{} de las {}", of_the(kind), format::time(at));
    let controls = move || {
        if punch.voided {
            return view! { <StatusPill tone=StatusTone::Neutral>"Anulado"</StatusPill> }
                .into_any();
        }
        let undo = move |_| form.set_edit(id, None);
        match mode.get() {
            Mode::Keep => view! {
                <span class="flex gap-1">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        on:click=move |_| form.set_edit(id, Some(PunchEdit::Retime { time: format::time(at), next_day }))
                    >
                        "Cambiar hora"
                    </Button>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        on:click=move |_| form.set_edit(id, Some(PunchEdit::Void))
                    >
                        "Anular"
                    </Button>
                </span>
            }
            .into_any(),
            Mode::Retime => view! {
                <span class="flex items-center gap-2">
                    <input
                        type="time"
                        aria-label=format!("Nueva hora {spoken}")
                        class="h-9 rounded-control border border-line-strong bg-surface px-2 text-sm tabular-nums text-ink"
                        prop:value=new_time
                        on:input=move |ev| {
                            let time = event_target_value(&ev);
                            form.set_edit(id, Some(PunchEdit::Retime { time, next_day }));
                        }
                    />
                    <Button variant=ButtonVariant::Text size=ButtonSize::Sm on:click=undo>"Deshacer"</Button>
                </span>
            }
            .into_any(),
            Mode::Void => view! {
                <span class="flex items-center gap-2">
                    <StatusPill tone=StatusTone::Danger>"Se va a anular"</StatusPill>
                    <Button variant=ButtonVariant::Text size=ButtonSize::Sm on:click=undo>"Deshacer"</Button>
                </span>
            }
            .into_any(),
        }
    };
    let time_class = if punch.voided {
        "font-semibold tabular-nums text-ink-muted line-through"
    } else {
        "font-semibold tabular-nums text-ink"
    };
    view! {
        <li
            data-control="mi-marcaje"
            class="flex flex-wrap items-center gap-3 rounded-control border border-line bg-surface px-4 py-3"
        >
            <span class="inline-flex size-9 shrink-0 items-center justify-center rounded-pill bg-surface-muted text-ink-muted" aria-hidden="true">
                <Icon name=kind.icon() size=18/>
            </span>
            <span class="flex flex-1 flex-col">
                <b class="font-semibold text-ink">{kind.label()}</b>
                <span class=time_class>{shown}</span>
            </span>
            {controls}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attendance::marks::MarkKind;
    use chrono::NaiveDateTime;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()
    }

    fn punch(id: u128, time: &str, kind: MarkKind, voided: bool) -> EditorPunch {
        EditorPunch {
            id: Uuid::from_u128(id),
            at: NaiveDateTime::parse_from_str(&format!("2026-12-09 {time}"), "%Y-%m-%d %H:%M")
                .unwrap(),
            kind,
            voided,
        }
    }

    #[test]
    fn the_form_asks_for_its_edits_in_order_and_the_new_punches() {
        let punches = [
            punch(1, "09:10", MarkKind::In, false),
            punch(2, "12:00", MarkKind::Out, true),
            punch(3, "22:00", MarkKind::In, false),
        ];
        let edits = vec![
            (Uuid::from_u128(3), PunchEdit::Void),
            (
                Uuid::from_u128(1),
                PunchEdit::Retime {
                    time: "09:00".into(),
                    next_day: false,
                },
            ),
            // A voided punch is never asked about.
            (Uuid::from_u128(2), PunchEdit::Void),
        ];
        assert_eq!(
            requested_changes(&punches, &edits, "", "18:00", day()),
            Some(vec![
                PunchChange::Retime {
                    punch: Uuid::from_u128(1).to_string(),
                    time: "09:00".into(),
                    next_day: false,
                },
                PunchChange::Void {
                    punch: Uuid::from_u128(3).to_string(),
                },
                PunchChange::Add {
                    kind: MarkKind::Out,
                    time: "18:00".into(),
                    next_day: false,
                },
            ])
        );
        // Nothing asked, a new time that is not one, a new punch that is
        // not one: nothing to send.
        assert_eq!(requested_changes(&punches, &[], "", "", day()), None);
        let bad = vec![(
            Uuid::from_u128(1),
            PunchEdit::Retime {
                time: String::new(),
                next_day: false,
            },
        )];
        assert_eq!(requested_changes(&punches, &bad, "", "", day()), None);
        assert_eq!(requested_changes(&punches, &[], "9", "", day()), None);
    }

    #[test]
    fn a_request_card_shows_its_state_the_decision_and_cancel_while_pending() {
        use crate::control_horario::corrections::ChangeAction;
        use crate::control_horario::requests::RequestedChange;
        let at = |day: &str, time: &str| {
            NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M").unwrap()
        };
        let line = |status: RequestStatus| RequestLine {
            id: Uuid::from_u128(9),
            employee: Uuid::from_u128(1),
            name: "Ana Prueba".into(),
            date: day(),
            reason: "Olvidé marcar".into(),
            status,
            asked_at: at("2026-12-10", "08:00"),
            changes: vec![RequestedChange {
                action: ChangeAction::Add,
                kind: MarkKind::In,
                before: None,
                after: Some(at("2026-12-09", "09:00")),
                punch_voided: false,
            }],
            decided_by: (status == RequestStatus::Rejected).then(|| "Lidia Prueba".to_owned()),
            decided_at: (status == RequestStatus::Rejected).then(|| at("2026-12-10", "12:00")),
            note: (status == RequestStatus::Rejected).then(|| "No coincide".to_owned()),
        };
        let render = |requests: Vec<RequestLine>| {
            Owner::new().with(|| {
                let form = AskForm::new(Toasts::new());
                let own = OwnRequests {
                    today: NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
                    earliest: NaiveDate::from_ymd_opt(2026, 11, 9).unwrap(),
                    requests,
                };
                view! { <RequestsList own form/> }.into_view().to_html()
            })
        };
        let html = render(vec![
            line(RequestStatus::Pending),
            line(RequestStatus::Rejected),
        ]);
        let pending = &html[..html.find(r#"data-estado="rejected""#).unwrap()];
        for text in [
            ">Solicitudes de corrección<",
            ">Pedir corrección<",
            "miércoles 9 de diciembre de 2026",
            ">Pendiente<",
            "Agregar la entrada de las 09:00",
            "Motivo: Olvidé marcar",
            "Pedida el 10/12/2026 a las 08:00",
            ">Cancelar solicitud<",
        ] {
            assert!(pending.contains(text), "{text}: {pending}");
        }
        let rejected = &html[html.find(r#"data-estado="rejected""#).unwrap()..];
        for text in [
            ">Rechazada<",
            "Rechazada por Lidia Prueba el 10/12/2026 a las 12:00",
            "Nota: No coincide",
        ] {
            assert!(rejected.contains(text), "{text}: {rejected}");
        }
        assert!(!rejected.contains("Cancelar solicitud"), "{rejected}");
        let empty = render(Vec::new());
        assert!(
            empty.contains("Todavía no pediste correcciones."),
            "{empty}"
        );
        assert!(!empty.contains("<h1"), "{empty}");
    }
}

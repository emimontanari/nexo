//! The "Detalle de la solicitud" drawer (S8): stacked grey cards with a
//! small label and a bold value; for the approver of a pending request,
//! the área overlap notice, the request's warnings (S5 of
//! `odd/tasks/vacaciones-periodo-lct.md`) and Rechazar / Aprobar in the
//! footer.
//!
//! Opening a row's "Ver detalle" sets [`DetailState::selected`]; an
//! effect (browser only) asks [`LeaveRequestDetail`] for it, so the server
//! decides what the viewer gets. A decision goes through the same server
//! fn as the bulk bar with one id ([`single`]); on success the drawer
//! closes and `refresh` is bumped. A refused decision (e.g. the request
//! was resolved meanwhile) keeps its reason inline, reloads the detail
//! (so Aprobar / Rechazar go away when it is no longer pending) and bumps
//! `refresh` ([`decision_outcome`]).
//!
//! Rechazar asks for the reason in place first (S4 of
//! `odd/tasks/vacaciones-cierre.md`, [`super::reason_form`]); an approved
//! request the viewer may annul gets "Anular" with the same kind of form
//! (S5, [`super::resolution_view`]).
//!
//! The person who asked for a pending request gets "Cancelar solicitud" in
//! the footer: it asks for confirmation first ("¿Cancelar esta solicitud?")
//! and calls [`cancel_leave_request`]; on success the drawer closes and
//! `refresh` is bumped, otherwise the error stays inline.

use leptos::prelude::*;

use super::absences::{AreaOverlaps, OverlapSummary};
use super::detail::{leave_request_detail, RequestDetail};
use super::exception_view::exception_value;
use super::format::{carried_line, days, dmy, duration, period_line};
use super::period::PeriodTiles;
use super::request::{callout, error_text, overlap_text};
use super::requests::status;
use super::team::{BulkDecideLeaves, BulkOutcome};
use super::warnings_view::warnings_callout;
use crate::leaves::cancel_leave_request;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Drawer, DrawerFooter, PersonCell, Skeleton, SkeletonKind,
    StatusPill,
};

/// Id of the dialog (its title is `<id>-title`).
pub(super) const DETAIL_DRAWER_ID: &str = "vacaciones-detalle";
/// Key of "Ver detalle" in the row menus.
pub(super) const VIEW: &str = "ver";

/// The single decision of the drawer: the bulk server fn with one id.
pub(super) fn single(id: &str, approve: bool) -> BulkDecideLeaves {
    BulkDecideLeaves {
        ids: vec![id.to_owned()],
        approve: approve.to_string(),
        reason: None,
    }
}

/// The drawer's rejection with its `reason` (S4 of
/// `odd/tasks/vacaciones-cierre.md`).
pub(super) fn single_rejection(id: &str, reason: String) -> BulkDecideLeaves {
    BulkDecideLeaves {
        reason: Some(reason),
        ..single(id, false)
    }
}

/// The error of a single decision, if it failed.
pub(super) fn single_error(outcome: &BulkOutcome) -> Option<String> {
    outcome.rows.first().and_then(|row| row.error.clone())
}

/// What a decision answer does with the drawer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DecisionOutcome {
    /// Bump `refresh`.
    pub refresh: bool,
    /// Close the drawer (its request was decided).
    pub close: bool,
    /// Ask the server for the detail again, keeping `error` on screen.
    pub reload: bool,
    /// The message to show inline, if any.
    pub error: Option<String>,
}

/// What a decision answer does with the drawer: an applied decision
/// refreshes the list and closes its drawer; a refused one refreshes the
/// list too (what is stored may have changed since it was loaded) and,
/// while its request is on screen, shows why and reloads the detail. A
/// failed call only shows its error. Answers about another request than
/// the one on screen never touch the drawer.
pub(super) fn decision_outcome(
    current: Option<&str>,
    asked: &str,
    result: Result<BulkOutcome, ServerFnError>,
) -> DecisionOutcome {
    let mine = current == Some(asked);
    match result.map(|outcome| single_error(&outcome)) {
        Ok(None) => DecisionOutcome {
            refresh: true,
            close: mine,
            ..DecisionOutcome::default()
        },
        Ok(Some(text)) => DecisionOutcome {
            refresh: true,
            close: false,
            reload: mine,
            error: mine.then_some(text),
        },
        Err(err) => DecisionOutcome {
            error: mine.then(|| error_text(&err)),
            ..DecisionOutcome::default()
        },
    }
}

/// One thing the drawer does with a decision answer, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DrawerStep {
    ShowError(String),
    Close,
    Reload,
    /// Bump `refresh`: always the last step, because it is what disposes
    /// state of the list a page rebuilds.
    Refresh,
}

impl DecisionOutcome {
    /// The steps of this outcome, the refresh last.
    pub fn steps(&self) -> Vec<DrawerStep> {
        let mut steps = Vec::new();
        if let Some(text) = &self.error {
            steps.push(DrawerStep::ShowError(text.clone()));
        }
        if self.close {
            steps.push(DrawerStep::Close);
        }
        if self.reload {
            steps.push(DrawerStep::Reload);
        }
        if self.refresh {
            steps.push(DrawerStep::Refresh);
        }
        steps
    }
}

/// Bumps `refresh`, if any, without reading it (a write to a disposed
/// signal is a no-op; a read would panic).
pub(super) fn bump(refresh: Option<RwSignal<i64>>) {
    if let Some(refresh) = refresh {
        refresh.update(|n| *n += 1);
    }
}

/// What a cancel answer does with the drawer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CancelOutcome {
    /// Bump `refresh` (the stored status changed).
    pub refresh: bool,
    /// Close the drawer (its request is the one that was cancelled).
    pub close: bool,
    /// The message to show inline, if any.
    pub error: Option<String>,
}

/// What a cancel answer does with the drawer. A success always refreshes
/// the list: the stored request changed even if the drawer was closed (or
/// another request was opened) while the call was in flight. Closing the
/// drawer and showing a message only happen while the answer is about the
/// request still on screen; a failure writes nothing, so it never refreshes.
pub(super) fn cancel_outcome(
    current: Option<&str>,
    asked: &str,
    result: Result<(), ServerFnError>,
) -> CancelOutcome {
    let mine = current == Some(asked);
    match result {
        Ok(()) => CancelOutcome {
            refresh: true,
            close: mine,
            error: None,
        },
        Err(err) => CancelOutcome {
            refresh: false,
            close: false,
            error: mine.then(|| error_text(&err)),
        },
    }
}

/// What the drawer shows: the chosen request and its loaded detail.
#[derive(Clone, Copy)]
pub(super) struct DetailState {
    /// Id of the open request (`None`: closed).
    pub selected: RwSignal<Option<String>>,
    /// The server's answer (`Err`: its message).
    pub loaded: RwSignal<Option<Result<RequestDetail, String>>>,
    /// Who of the person's área asked for the same days (approver).
    pub overlap: RwSignal<Option<OverlapSummary>>,
    /// The last decision's error.
    pub error: RwSignal<Option<String>>,
    /// The cancel confirmation is on screen (instead of its trigger).
    pub confirm: RwSignal<bool>,
    /// The rejection's reason form is on screen (S4 of
    /// `odd/tasks/vacaciones-cierre.md`), instead of Rechazar / Aprobar.
    pub rejecting: RwSignal<bool>,
    /// The annulment's reason form is on screen (S5), instead of Anular.
    pub annulling: RwSignal<bool>,
    /// The reason being typed in either form.
    pub reason: RwSignal<String>,
}

impl DetailState {
    pub fn new() -> Self {
        Self {
            selected: RwSignal::new(None),
            loaded: RwSignal::new(None),
            overlap: RwSignal::new(None),
            error: RwSignal::new(None),
            confirm: RwSignal::new(false),
            rejecting: RwSignal::new(false),
            annulling: RwSignal::new(false),
            reason: RwSignal::new(String::new()),
        }
    }

    /// Opens the drawer on request `id`, with no form open.
    pub fn open(self, id: String) {
        self.selected.set(Some(id));
        self.confirm.set(false);
        self.rejecting.set(false);
        self.annulling.set(false);
        self.reason.set(String::new());
    }

    /// Opens the drawer on `id` already asking for the rejection's reason
    /// (the row menu's "Rechazar"), with no error left from before.
    pub fn open_rejecting(self, id: String) {
        self.error.set(None);
        self.open(id);
        self.rejecting.set(true);
    }

    /// Opens the drawer on `id` already asking for the annulment's reason
    /// (the row menu's "Anular").
    pub fn open_annulling(self, id: String) {
        self.error.set(None);
        self.open(id);
        self.annulling.set(true);
    }

    /// Opens the drawer on `id` already asking to confirm its cancellation
    /// (the row menu's "Cancelar solicitud"), with no error left from an
    /// earlier request.
    pub fn open_cancelling(self, id: String) {
        self.error.set(None);
        self.selected.set(Some(id));
        self.confirm.set(true);
    }
}

/// What the drawer stores for the answer of [`leave_request_detail`]:
/// `Some` only while the answer is about the request still on screen,
/// asked for by `asked`. Both outcomes are guarded: an error of request A
/// must never show as the answer of B.
pub(super) fn accept(
    asked: &str,
    current: Option<&str>,
    result: Result<RequestDetail, ServerFnError>,
) -> Option<Result<RequestDetail, String>> {
    if current != Some(asked) {
        return None;
    }
    match result {
        Ok(detail) if detail.id.to_string() == asked => Some(Ok(detail)),
        Ok(_) => None,
        Err(err) => Some(Err(error_text(&err))),
    }
}

/// One grey card: the muted label and the bold value.
pub(super) fn card(key: &'static str, label: &'static str, value: AnyView) -> AnyView {
    view! {
        <div data-detalle=key class="flex flex-col gap-1 rounded-card bg-surface-muted p-4">
            <dt class="text-sm text-ink-muted">{label}</dt>
            <dd class="text-ink">{value}</dd>
        </div>
    }
    .into_any()
}

/// "Saldo disponible": the days left of the period, the part carried
/// from the previous one (when there is any) and the period.
fn saldo(balance: crate::leaves::LeaveSummary) -> AnyView {
    let carried = (balance.carried_left_days > 0).then(|| {
        let line = carried_line(balance.carried_left_days, balance.carried_older);
        view! { <span class="block text-xs text-ink-muted">{line}</span> }
    });
    view! {
        <span class="block font-semibold">{days(balance.remaining_days)}</span>
        {carried}
        <span class="block text-xs text-ink-muted">
            {period_line(balance.period, balance.period_end)}
        </span>
    }
    .into_any()
}

/// "Bolsa de horas": the person's balance and its latest movements, on an
/// hours request (S3 of `odd/tasks/licencias-referencia.md`).
fn hours_bank(bank: &crate::leaves::hours::HoursBank) -> AnyView {
    let movements = bank
        .movements
        .iter()
        .map(|movement| {
            view! {
                <li data-detalle="movimiento" class="flex flex-wrap justify-between gap-2">
                    <span>{dmy(movement.on)}</span>
                    <span class="tabular-nums">
                        {crate::leaves::hours::hours_text(movement.minutes)}
                    </span>
                    <span class="min-w-0 flex-1 text-right text-ink-muted">
                        {movement.reason.clone()}
                    </span>
                </li>
            }
        })
        .collect_view();
    view! {
        <span class="block font-semibold">
            {crate::leaves::hours::hours_text(bank.balance_minutes)}
        </span>
        <ul class="mt-2 flex flex-col gap-1 text-xs">
            <li class="font-semibold">"Últimos movimientos"</li>
            {movements}
        </ul>
    }
    .into_any()
}

/// "Cancelada por": who cancelled it, the day, and "por baja del legajo"
/// when it was not the person (S8).
fn cancelled_by(cancellation: &crate::vacaciones::cancellation::Cancellation) -> AnyView {
    let offboarding = cancellation.by_offboarding.then(|| {
        view! { <span class="block text-xs text-ink-muted">"por baja del legajo"</span> }
    });
    view! {
        <PersonCell name=cancellation.by.clone() subtitle=dmy(cancellation.on)/>
        {offboarding}
    }
    .into_any()
}

pub(super) fn bold(text: String) -> AnyView {
    view! { <span class="font-semibold">{text}</span> }.into_any()
}

/// The last error of the drawer, if any.
pub(super) fn error_line(state: DetailState) -> impl IntoView {
    move || {
        state.error.get().map(|text| {
            view! {
                <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                    {text}
                </p>
            }
        })
    }
}

/// The cards of `detail`, in the order of S8; the approver-only ones
/// appear only when the server sent them.
fn cards(detail: &RequestDetail) -> impl IntoView {
    let mut cards = Vec::new();
    if let Some(who) = &detail.requester {
        let person = view! { <PersonCell name=who.name.clone() subtitle=who.area.clone()/> };
        cards.push(card("solicitado-por", "Solicitado por", person.into_any()));
    }
    let (tone, label) = status(&detail.status);
    let pill = view! { <StatusPill tone>{label}</StatusPill> }.into_any();
    // S8: a substitute in force is said to last "hasta el d/m".
    let responder = match detail.responder_until {
        Some(until) => view! {
            <PersonCell name=detail.responder.clone() subtitle=crate::leaves::approver::substitute_note(until)/>
        }
        .into_any(),
        None => view! { <PersonCell name=detail.responder.clone()/> }.into_any(),
    };
    // S8: a cancelled request that had been approved keeps its approver;
    // so does an annulled one (S5 of `vacaciones-cierre`).
    let approved =
        detail.cancellation.as_ref().is_some_and(|c| c.was_approved) || detail.status == "annulled";
    let responder_label = if approved {
        "Aprobada por"
    } else {
        "Responsable de respuesta"
    };
    cards.extend([
        card(
            "tipo",
            "Tipo de licencia",
            bold(detail.leave_type_name.clone()),
        ),
        card("estado", "Estado", pill),
        card("responsable", responder_label, responder),
    ]);
    if let Some(cancellation) = &detail.cancellation {
        cards.push(card(
            "cancelada",
            "Cancelada por",
            cancelled_by(cancellation),
        ));
    }
    // S4, S5 of `vacaciones-cierre`: why it was rejected, or annulled.
    cards.extend(super::resolution_view::rejection_card(detail));
    if let Some(annulment) = &detail.resolution.annulment {
        cards.extend(super::resolution_view::annulment_cards(annulment));
    }
    cards.push(card(
        "solicitada",
        "Solicitada el",
        bold(dmy(detail.requested_on)),
    ));
    // S3 of `vacaciones-cierre`: loaded by someone else than the person.
    if let Some(author) = detail.loaded_by.clone() {
        let person = view! { <PersonCell name=author/> }.into_any();
        cards.push(card("cargada-por", "Cargada por", person));
    }
    cards.push(card(
        "tiempo",
        "Tiempo solicitado",
        bold(duration(&detail.leave_type_unit, detail.days, detail.hours)),
    ));
    if let Some(balance) = detail.balance.clone() {
        cards.push(card("saldo", "Saldo disponible", saldo(balance)));
    }
    if let Some(bank) = detail.hours_bank.as_ref() {
        cards.push(card("bolsa-horas", "Bolsa de horas", hours_bank(bank)));
    }
    let (start, end) = (detail.start_date, detail.end_date);
    let period = view! { <PeriodTiles start end/> }.into_any();
    cards.push(card("periodo", "Período de la solicitud", period));
    if let Some(comment) = detail.reason.clone().filter(|text| !text.trim().is_empty()) {
        let text = view! {
            <p class="font-semibold whitespace-pre-line break-words">{comment}</p>
        };
        cards.push(card("comentario", "Comentario", text.into_any()));
    }
    // S9 of `politicas-empresa`: loaded as RR.HH.'s exception.
    if let Some(exception) = &detail.exception {
        cards.push(card("excepcion", "Excepción", exception_value(exception)));
    }
    view! { <dl class="flex flex-col gap-3">{cards}</dl> }
}

/// The área notice of the loaded request, while the answer is about it.
fn overlap_notice(state: DetailState) -> Option<AnyView> {
    let summary = state.overlap.get()?;
    let current = state.loaded.with(|loaded| match loaded {
        Some(Ok(detail)) => detail.requester.as_ref().is_some_and(|who| {
            summary.person == who.id.to_string()
                && summary.start == detail.start_date
                && summary.end == detail.end_date
        }),
        _ => false,
    });
    let text = overlap_text(&summary, true).filter(|_| current)?;
    Some(callout("solapamiento", false, None, text))
}

/// The footer of a request the viewer may decide: notices, then Rechazar
/// and Aprobar side by side; Rechazar asks for the reason in their place
/// (S4 of `vacaciones-cierre`) and `reject` sends it.
fn decision_footer(
    detail: &RequestDetail,
    state: DetailState,
    busy: Signal<bool>,
    send: Callback<bool>,
    reject: Callback<String>,
) -> impl IntoView {
    let admin = detail.as_admin.then(|| {
        callout(
            "administracion",
            false,
            Some("Estás resolviendo esta solicitud como administración.".to_owned()),
            "Tu decisión resuelve la solicitud aunque no seas quien lidera a esta persona."
                .to_owned(),
        )
    });
    let error = error_line(state);
    // S5: what the request does not follow, as the server computed it.
    let warnings = warnings_callout(detail.warnings.clone());
    view! {
        <div class="flex flex-col gap-3">
            {error}
            <div data-vacaciones="solapamiento" aria-live="polite" class="empty:hidden">
                {move || overlap_notice(state)}
            </div>
            {warnings}
            {admin}
            {move || decision_buttons(state, busy, send, reject)}
        </div>
    }
}

/// Rechazar and Aprobar, or the rejection's reason form once asked.
fn decision_buttons(
    state: DetailState,
    busy: Signal<bool>,
    send: Callback<bool>,
    reject: Callback<String>,
) -> AnyView {
    if state.rejecting.get() {
        let back = Callback::new(move |()| {
            state.rejecting.set(false);
            state.error.set(None);
        });
        let copy = super::reason_form::REJECT;
        return view! {
            <super::reason_form::ReasonForm copy value=state.reason busy on_confirm=reject on_back=back/>
        }
        .into_any();
    }
    let ask = move |_| {
        state.error.set(None);
        state.rejecting.set(true);
    };
    view! {
        <div class="grid grid-cols-2 gap-3">
            <Button
                variant=ButtonVariant::Outline
                size=ButtonSize::Lg
                class="w-full"
                disabled=busy
                on:click=ask
            >
                "Rechazar"
            </Button>
            <Button
                size=ButtonSize::Lg
                class="w-full"
                disabled=busy
                on:click=move |_| send.run(true)
            >
                "Aprobar"
            </Button>
        </div>
    }
    .into_any()
}

/// The footer of the viewer's own pending request: "Cancelar solicitud",
/// and the confirmation in its place once it is asked.
fn cancel_footer(
    state: DetailState,
    busy: Signal<bool>,
    cancel: Callback<()>,
    ask: Callback<()>,
    back: Callback<()>,
) -> impl IntoView {
    let error = error_line(state);
    let body = move || {
        if state.confirm.get() {
            view! {
                <div data-vacaciones="cancelar" class="flex flex-col gap-3">
                    <div class="rounded-control bg-surface-muted p-3">
                        <p class="font-semibold text-ink">"¿Cancelar esta solicitud?"</p>
                        <p class="text-sm text-ink-muted">
                            "La solicitud va a quedar cancelada y no se puede deshacer."
                        </p>
                    </div>
                    <div class="grid grid-cols-2 gap-3">
                        <Button
                            variant=ButtonVariant::Outline
                            size=ButtonSize::Lg
                            class="w-full"
                            disabled=busy
                            on:click=move |_| back.run(())
                        >
                            "Volver"
                        </Button>
                        <Button
                            variant=ButtonVariant::Danger
                            size=ButtonSize::Lg
                            class="w-full"
                            disabled=busy
                            on:click=move |_| cancel.run(())
                        >
                            "Sí, cancelar"
                        </Button>
                    </div>
                </div>
            }
            .into_any()
        } else {
            view! {
                <Button
                    variant=ButtonVariant::Danger
                    size=ButtonSize::Lg
                    class="w-full"
                    disabled=busy
                    on:click=move |_| ask.run(())
                >
                    "Cancelar solicitud"
                </Button>
            }
            .into_any()
        }
    };
    view! {
        <div class="flex flex-col gap-3">
            {error} {body}
        </div>
    }
}

/// The detail drawer; `refresh` is bumped after a decision or a
/// cancellation.
#[component]
pub(super) fn RequestDetailDrawer(
    state: DetailState,
    #[prop(optional)] refresh: Option<RwSignal<i64>>,
) -> impl IntoView {
    let open = Signal::derive(move || state.selected.with(Option::is_some));

    // Ask the server for the chosen request; the answer travels with the
    // id it was asked for, so a stale one is dropped (effects: browser
    // only).
    let load = move |id: String| {
        leptos::task::spawn_local(async move {
            let result = leave_request_detail(id.clone()).await;
            // The drawer may be gone by now (page left): drop the answer.
            let Some(current) = state.selected.try_get_untracked() else {
                return;
            };
            if let Some(answer) = accept(&id, current.as_deref(), result) {
                state.loaded.set(Some(answer));
            }
        });
    };
    Effect::new(move |_| {
        let Some(id) = state.selected.get() else {
            return;
        };
        state.loaded.set(None);
        state.overlap.set(None);
        state.error.set(None);
        load(id);
    });

    // S7 for the approver: who of the person's área asked for those days.
    let overlaps = ServerAction::<AreaOverlaps>::new();
    Effect::new(move |_| {
        let ask = state.loaded.with(|loaded| match loaded {
            Some(Ok(detail)) if detail.can_decide => detail
                .requester
                .as_ref()
                .map(|who| (who.id.to_string(), detail.start_date, detail.end_date)),
            _ => None,
        });
        if let Some((employee_id, start, end)) = ask {
            overlaps.dispatch(AreaOverlaps {
                start: start.to_string(),
                end: end.to_string(),
                employee_id,
            });
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(summary)) = overlaps.value().get() {
            state.overlap.set(Some(summary));
        }
    });

    // One decision: close and re-fetch, or keep the reason inline over a
    // reloaded detail ([`decision_outcome`]).
    let decide = ServerAction::<BulkDecideLeaves>::new();
    let busy: Signal<bool> = decide.pending().into();
    let asked = StoredValue::new(String::new());
    Effect::new(move |_| {
        let Some(done) = decide.value().get() else {
            return;
        };
        decide.value().set(None);
        let current = state.selected.get_untracked();
        let id = asked.get_value();
        // In the order of `steps`: every drawer write first, the refresh
        // of the list strictly last.
        for step in decision_outcome(current.as_deref(), &id, done).steps() {
            match step {
                DrawerStep::ShowError(text) => state.error.set(Some(text)),
                DrawerStep::Close => state.selected.set(None),
                DrawerStep::Reload => load(id.clone()),
                DrawerStep::Refresh => bump(refresh),
            }
        }
    });
    let send = Callback::new(move |approve: bool| {
        if busy.get_untracked() {
            return;
        }
        let Some(id) = state.selected.get_untracked() else {
            return;
        };
        state.error.set(None);
        asked.set_value(id.clone());
        decide.dispatch(single(&id, approve));
    });
    let reject = Callback::new(move |reason: String| {
        if busy.get_untracked() {
            return;
        }
        let Some(id) = state.selected.get_untracked() else {
            return;
        };
        state.error.set(None);
        asked.set_value(id.clone());
        decide.dispatch(single_rejection(&id, reason));
    });
    let (annul, annulling) = super::resolution_view::annul_action(state, refresh);

    let close = Callback::new(move |()| state.selected.set(None));

    // The owner's cancel: ask first, then call the server; the answer only
    // applies to the request still on screen (success closes and refreshes,
    // a failure stays inline).
    let cancelling = RwSignal::new(false);
    let ask = Callback::new(move |()| {
        state.error.set(None);
        state.confirm.set(true);
    });
    let back = Callback::new(move |()| {
        state.confirm.set(false);
        state.error.set(None);
    });
    let cancel = Callback::new(move |()| {
        if cancelling.get_untracked() {
            return;
        }
        let Some(id) = state.selected.get_untracked() else {
            return;
        };
        state.error.set(None);
        cancelling.set(true);
        leptos::task::spawn_local(async move {
            let result = cancel_leave_request(id.clone()).await;
            cancelling.set(false);
            // The drawer may be gone by now (page left): its writes are
            // dropped, but a landed cancel still refreshes the list.
            let current = state.selected.try_get_untracked().flatten();
            let outcome = cancel_outcome(current.as_deref(), &id, result);
            if outcome.close {
                state.confirm.set(false);
                state.selected.set(None);
            }
            if let Some(text) = outcome.error {
                state.error.set(Some(text));
            }
            if outcome.refresh {
                bump(refresh);
            }
        });
    });

    let footer = move || {
        state.loaded.with(|loaded| match loaded {
            Some(Ok(detail)) if detail.can_decide => {
                Some(decision_footer(detail, state, busy, send, reject).into_any())
            }
            Some(Ok(detail)) if detail.resolution.can_annul => Some(
                super::resolution_view::annul_footer(state, annulling.into(), annul).into_any(),
            ),
            Some(Ok(detail)) if detail.can_cancel => {
                Some(cancel_footer(state, cancelling.into(), cancel, ask, back).into_any())
            }
            // No action left (e.g. a refused decision reloaded a resolved
            // request): the reason still shows.
            Some(Ok(_)) if state.error.with(Option::is_some) => Some(error_line(state).into_any()),
            _ => None,
        })
    };
    let body = move || {
        match state.loaded.get() {
        None => view! { <Skeleton kind=SkeletonKind::Card label="Cargando la solicitud…"/> }
            .into_any(),
        Some(Err(text)) => view! {
            <p role="alert" class="rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                {text}
            </p>
        }
        .into_any(),
        Some(Ok(detail)) => cards(&detail).into_any(),
    }
    };
    view! {
        <Drawer open on_close=close title="Detalle de la solicitud" id=DETAIL_DRAWER_ID>
            {body}
            <DrawerFooter slot>{footer}</DrawerFooter>
        </Drawer>
    }
}

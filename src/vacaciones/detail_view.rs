//! The "Detalle de la solicitud" drawer (S8): stacked grey cards with a
//! small label and a bold value; for the approver of a pending request,
//! the área overlap notice and Rechazar / Aprobar in the footer.
//!
//! Opening a row's "Ver detalle" sets [`DetailState::selected`]; an
//! effect (browser only) asks [`LeaveRequestDetail`] for it, so the server
//! decides what the viewer gets. A decision goes through the same server
//! fn as the bulk bar with one id ([`single`]); on success the drawer
//! closes and `refresh` is bumped, otherwise the error stays inline.

use leptos::prelude::*;

use super::absences::{AreaOverlaps, OverlapSummary};
use super::detail::{leave_request_detail, RequestDetail};
use super::format::{days, dmy};
use super::period::PeriodTiles;
use super::request::{callout, error_text, overlap_text};
use super::requests::status;
use super::team::{BulkDecideLeaves, BulkOutcome};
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
    }
}

/// The error of a single decision, if it failed.
pub(super) fn single_error(outcome: &BulkOutcome) -> Option<String> {
    outcome.rows.first().and_then(|row| row.error.clone())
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
}

impl DetailState {
    pub fn new() -> Self {
        Self {
            selected: RwSignal::new(None),
            loaded: RwSignal::new(None),
            overlap: RwSignal::new(None),
            error: RwSignal::new(None),
        }
    }

    /// Opens the drawer on request `id`.
    pub fn open(self, id: String) {
        self.selected.set(Some(id));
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
fn card(key: &'static str, label: &'static str, value: AnyView) -> AnyView {
    view! {
        <div data-detalle=key class="flex flex-col gap-1 rounded-card bg-surface-muted p-4">
            <dt class="text-sm text-ink-muted">{label}</dt>
            <dd class="text-ink">{value}</dd>
        </div>
    }
    .into_any()
}

fn bold(text: String) -> AnyView {
    view! { <span class="font-semibold">{text}</span> }.into_any()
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
    let responder = view! { <PersonCell name=detail.responder.clone()/> }.into_any();
    cards.extend([
        card(
            "tipo",
            "Tipo de licencia",
            bold(detail.leave_type_name.clone()),
        ),
        card("estado", "Estado", pill),
        card("responsable", "Responsable de respuesta", responder),
        card(
            "solicitada",
            "Solicitada el",
            bold(dmy(detail.requested_on)),
        ),
        card("tiempo", "Tiempo solicitado", bold(days(detail.days))),
    ]);
    if let Some(available) = detail.available_days {
        cards.push(card("saldo", "Saldo disponible", bold(days(available))));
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
/// and Aprobar side by side.
fn decision_footer(
    detail: &RequestDetail,
    state: DetailState,
    busy: Signal<bool>,
    send: Callback<bool>,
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
    let error = move || {
        state.error.get().map(|text| {
            view! {
                <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                    {text}
                </p>
            }
        })
    };
    view! {
        <div class="flex flex-col gap-3">
            {error}
            <div data-vacaciones="solapamiento" aria-live="polite" class="empty:hidden">
                {move || overlap_notice(state)}
            </div>
            {admin}
            <div class="grid grid-cols-2 gap-3">
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Lg
                    class="w-full"
                    disabled=busy
                    on:click=move |_| send.run(false)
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
        </div>
    }
}

/// The detail drawer; `refresh` is bumped after a decision.
#[component]
pub(super) fn RequestDetailDrawer(
    state: DetailState,
    #[prop(optional)] refresh: Option<RwSignal<i64>>,
) -> impl IntoView {
    let open = Signal::derive(move || state.selected.with(Option::is_some));

    // Ask the server for the chosen request; the answer travels with the
    // id it was asked for, so a stale one is dropped (effects: browser
    // only).
    Effect::new(move |_| {
        let Some(id) = state.selected.get() else {
            return;
        };
        state.loaded.set(None);
        state.overlap.set(None);
        state.error.set(None);
        leptos::task::spawn_local(async move {
            let result = leave_request_detail(id.clone()).await;
            let current = state.selected.get_untracked();
            if let Some(answer) = accept(&id, current.as_deref(), result) {
                state.loaded.set(Some(answer));
            }
        });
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

    // One decision: close and re-fetch, or keep the error inline.
    let decide = ServerAction::<BulkDecideLeaves>::new();
    let busy: Signal<bool> = decide.pending().into();
    Effect::new(move |_| {
        let Some(done) = decide.value().get() else {
            return;
        };
        decide.value().set(None);
        let failed = match done {
            Ok(outcome) => single_error(&outcome),
            Err(err) => Some(error_text(&err)),
        };
        match failed {
            Some(text) => state.error.set(Some(text)),
            None => {
                state.selected.set(None);
                if let Some(refresh) = refresh {
                    refresh.set(refresh.get_untracked() + 1);
                }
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
        decide.dispatch(single(&id, approve));
    });

    let close = Callback::new(move |()| state.selected.set(None));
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
    let footer = move || {
        state.loaded.with(|loaded| match loaded {
            Some(Ok(detail)) if detail.can_decide => {
                Some(decision_footer(detail, state, busy, send))
            }
            _ => None,
        })
    };
    view! {
        <Drawer open on_close=close title="Detalle de la solicitud" id=DETAIL_DRAWER_ID>
            {body}
            <DrawerFooter slot>{footer}</DrawerFooter>
        </Drawer>
    }
}

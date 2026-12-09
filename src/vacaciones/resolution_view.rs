//! The drawer's part of S4 and S5 of `odd/tasks/vacaciones-cierre.md`:
//! the cards of a rejection's reason and of an annulment, and the annul
//! action of an approved request ("Anular", then the reason form in its
//! place, then [`annul_leave`]).
//!
//! The annul answer is applied as a cancel's ([`cancel_outcome`]): a
//! success closes the drawer of that request and refreshes the list (the
//! refresh strictly last); a refusal stays inline. After the `await` only
//! page-owned state is touched, with `try_*` where it may be gone.

use leptos::prelude::*;

use super::detail::RequestDetail;
use super::detail_view::{bold, bump, cancel_outcome, card, error_line, DetailState};
use super::format::dmy;
use super::reason_form::{ReasonForm, ANNUL};
use super::resolution::Annulment;
use crate::leaves::annul::annul_leave;
use crate::ui::{Button, ButtonSize, ButtonVariant, PersonCell};

/// "Motivo del rechazo" of a rejected request with a stored reason.
pub(super) fn rejection_card(detail: &RequestDetail) -> Option<AnyView> {
    let reason = detail.resolution.rejection_reason.clone()?;
    let text = view! { <p class="font-semibold whitespace-pre-line break-words">{reason}</p> };
    Some(card(
        "motivo-rechazo",
        "Motivo del rechazo",
        text.into_any(),
    ))
}

/// "Anulada por" (who and the day) and "Motivo de la anulación".
pub(super) fn annulment_cards(annulment: &Annulment) -> [AnyView; 2] {
    let by = view! { <PersonCell name=annulment.by.clone() subtitle=dmy(annulment.on)/> };
    [
        card("anulada", "Anulada por", by.into_any()),
        card(
            "motivo-anulacion",
            "Motivo de la anulación",
            bold(annulment.reason.clone()),
        ),
    ]
}

/// The footer of an approved request the viewer may annul: "Anular", and
/// the reason form in its place once it is asked.
pub(super) fn annul_footer(
    state: DetailState,
    busy: Signal<bool>,
    annul: Callback<String>,
) -> impl IntoView {
    let ask = move |_| {
        state.error.set(None);
        state.annulling.set(true);
    };
    let back = Callback::new(move |()| {
        state.annulling.set(false);
        state.error.set(None);
    });
    let body = move || {
        if state.annulling.get() {
            view! { <ReasonForm copy=ANNUL value=state.reason busy on_confirm=annul on_back=back/> }
                .into_any()
        } else {
            view! {
                <Button
                    variant=ButtonVariant::Danger
                    size=ButtonSize::Lg
                    class="w-full"
                    disabled=busy
                    on:click=ask
                >
                    "Anular"
                </Button>
            }
            .into_any()
        }
    };
    view! {
        <div class="flex flex-col gap-3">
            {error_line(state)} {body}
        </div>
    }
}

/// The annul action of the drawer and whether it is in flight.
pub(super) fn annul_action(
    state: DetailState,
    refresh: Option<RwSignal<i64>>,
) -> (Callback<String>, RwSignal<bool>) {
    let annulling = RwSignal::new(false);
    let annul = Callback::new(move |reason: String| {
        if annulling.get_untracked() {
            return;
        }
        let Some(id) = state.selected.get_untracked() else {
            return;
        };
        state.error.set(None);
        annulling.set(true);
        leptos::task::spawn_local(async move {
            let result = annul_leave(id.clone(), Some(reason)).await;
            let _ = annulling.try_set(false);
            let current = state.selected.try_get_untracked().flatten();
            let outcome = cancel_outcome(current.as_deref(), &id, result);
            if outcome.close {
                let _ = state.annulling.try_set(false);
                let _ = state.selected.try_set(None);
            }
            if let Some(text) = outcome.error {
                let _ = state.error.try_set(Some(text));
            }
            if outcome.refresh {
                bump(refresh);
            }
        });
    });
    (annul, annulling)
}

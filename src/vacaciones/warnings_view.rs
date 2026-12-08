//! The warnings callout (S5 of `odd/tasks/vacaciones-periodo-lct.md`):
//! one warning-tone box listing what a vacation request does not follow
//! ([`crate::leaves::warnings`]), above the actions of the request drawer
//! and of the approver's detail. The warnings callout never disables
//! anything; in the drawer, the rules the company set to "impide pedir"
//! (S3 of `odd/tasks/politicas-empresa.md`) show apart, as an error
//! ([`rule_callouts`]), and the drawer disables its submit.

use leptos::prelude::*;

use crate::leaves::policy::RequestAdvice;
use crate::leaves::warnings::{blocked_message, LeaveWarning, BLOCKED_PREFIX};

/// The callout of `warnings`; nothing when there are none.
pub(super) fn warnings_callout(warnings: Vec<LeaveWarning>) -> Option<AnyView> {
    if warnings.is_empty() {
        return None;
    }
    let lines = warnings
        .iter()
        .map(|warning| view! { <li>{warning.text()}</li> })
        .collect_view();
    Some(
        view! {
            <div
                data-callout="avisos"
                data-tone="warning"
                class="rounded-control bg-warning-subtle px-3 py-2 text-left text-sm text-warning-fg"
            >
                <ul class="flex list-disc flex-col gap-1 pl-4">{lines}</ul>
            </div>
        }
        .into_any(),
    )
}

/// The drawer's callouts for `found` under `advice`: the broken blocking
/// rules as one error box ("No se puede pedir:" and each rule), then the
/// other warnings in the warnings callout; nothing when there are none.
pub(super) fn rule_callouts(advice: &RequestAdvice, found: Vec<LeaveWarning>) -> Option<AnyView> {
    let (blocking, rest): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|warning| warning.blocks(&advice.blocking));
    let blocked = blocked_message(&blocking).map(|_| {
        let lines = blocking
            .iter()
            .map(|warning| view! { <li>{warning.text()}</li> })
            .collect_view();
        view! {
            <div
                data-callout="bloqueos"
                data-tone="danger"
                role="alert"
                class="rounded-control bg-danger-subtle px-3 py-2 text-left text-sm text-danger-fg"
            >
                <p class="font-semibold">{BLOCKED_PREFIX}</p>
                <ul class="flex list-disc flex-col gap-1 pl-4">{lines}</ul>
            </div>
        }
    });
    let warned = warnings_callout(rest);
    (blocked.is_some() || warned.is_some())
        .then(|| view! { <div class="flex flex-col gap-2">{blocked} {warned}</div> }.into_any())
}

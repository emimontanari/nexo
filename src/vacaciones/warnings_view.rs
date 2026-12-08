//! The warnings callout (S5 of `odd/tasks/vacaciones-periodo-lct.md`):
//! one warning-tone box listing what a vacation request does not follow
//! ([`crate::leaves::warnings`]), above the actions of the request drawer
//! and of the approver's detail. It never disables anything.

use leptos::prelude::*;

use crate::leaves::warnings::LeaveWarning;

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

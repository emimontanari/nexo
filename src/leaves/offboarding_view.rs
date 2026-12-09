//! "Desactivar legajo" in the legajo form (S6 of
//! `odd/tasks/vacaciones-periodo-lct.md`): deactivating cancels the
//! person's future leave and cannot be undone, so it asks first, inline,
//! saying how many requests go away ([`future_leave_to_cancel`]). Only
//! "Sí, desactivar" posts to [`DeactivateEmployee`], and only once that
//! count arrived; the form closes on success as before. When the server
//! would refuse the deactivation (the admin's own legajo, or the last
//! admin account able to sign in), the count comes back as that reason:
//! it is shown and "Sí, desactivar" stays disabled.
//!
//! The count is asked from the click (browser only) with the legajo's id;
//! an answer about another legajo, or one landing after the confirmation
//! closed or the form went away, is dropped (`try_*`).

use leptos::prelude::*;
use uuid::Uuid;

use super::offboarding::{confirmation_text, FutureLeave};
use crate::employees::{future_leave_to_cancel, DeactivateEmployee};

/// What the block shows: the confirmation, and the count it got.
#[derive(Clone, Copy)]
pub struct DeactivateState {
    /// The confirmation is on screen (instead of its trigger).
    pub confirm: RwSignal<bool>,
    /// The server's count, with the legajo it is about (`Err`: why not).
    pub answer: RwSignal<Option<(Uuid, Result<FutureLeave, String>)>>,
}

impl DeactivateState {
    pub fn new() -> Self {
        Self {
            confirm: RwSignal::new(false),
            answer: RwSignal::new(None),
        }
    }
}

impl Default for DeactivateState {
    fn default() -> Self {
        Self::new()
    }
}

/// The server error's own message, without the transport prefix.
fn error_text(err: &ServerFnError) -> String {
    match err {
        ServerFnError::ServerError(message) => message.clone(),
        other => other.to_string(),
    }
}

/// The trigger and, once clicked, the confirmation of deactivating legajo
/// `id` through `action`.
#[component]
pub fn DeactivateLegajo(
    id: Uuid,
    action: ServerAction<DeactivateEmployee>,
    /// The block's state (fresh when absent).
    #[prop(optional)]
    state: Option<DeactivateState>,
) -> impl IntoView {
    let state = state.unwrap_or_default();
    let ask = move |_| {
        action.value().set(None);
        state.answer.set(None);
        state.confirm.set(true);
        leptos::task::spawn_local(async move {
            let answer = future_leave_to_cancel(id.to_string())
                .await
                .map_err(|err| error_text(&err));
            // The confirmation may be closed, or the form gone, by now.
            if state.confirm.try_get_untracked() == Some(true) {
                state.answer.try_set(Some((id, answer)));
            }
        });
    };
    let back = move |_| {
        state.confirm.set(false);
        state.answer.set(None);
    };
    let count = move || {
        state.answer.with(|answer| {
            answer
                .as_ref()
                .filter(|(about, _)| *about == id)
                .map(|(_, count)| count.clone())
        })
    };
    let blocked = move || !matches!(count(), Some(Ok(_))) || action.pending().get();
    let line = move || match count() {
        None => view! {
            <p class="text-sm text-slate-500">"Revisando sus solicitudes de licencia…"</p>
        }
        .into_any(),
        Some(Ok(future)) => view! {
            <p class="text-sm text-slate-600">{confirmation_text(&future)}</p>
        }
        .into_any(),
        Some(Err(text)) => view! { <p class="text-sm text-red-600">{text}</p> }.into_any(),
    };
    let failed = move || {
        action.value().get().and_then(Result::err).map(|err| {
            view! { <p role="alert" class="text-sm text-red-600">{error_text(&err)}</p> }
        })
    };
    move || {
        if !state.confirm.get() {
            return view! {
                <button
                    type="button"
                    on:click=ask
                    class="text-sm text-red-600 hover:underline"
                >
                    "Desactivar legajo"
                </button>
            }
            .into_any();
        }
        view! {
            <div data-legajo="confirmar-baja" class="flex flex-col gap-3 rounded-lg bg-slate-50 p-3">
                <div>
                    <p class="font-semibold text-slate-800">"¿Desactivar este legajo?"</p>
                    {line}
                </div>
                {failed}
                <ActionForm action=action>
                    <input type="hidden" name="id" value=id.to_string()/>
                    <div class="flex gap-3">
                        <button
                            type="button"
                            on:click=back
                            class="rounded-lg border border-slate-300 px-4 py-2 text-sm font-medium"
                        >
                            "Volver"
                        </button>
                        <button
                            type="submit"
                            disabled=blocked
                            class="rounded-lg bg-red-600 px-4 py-2 text-sm font-semibold text-white hover:bg-red-700 disabled:opacity-50"
                        >
                            "Sí, desactivar"
                        </button>
                    </div>
                </ActionForm>
            </div>
        }
        .into_any()
    }
}

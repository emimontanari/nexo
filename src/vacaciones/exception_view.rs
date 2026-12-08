//! RR.HH.'s exception on screen (S9 of `odd/tasks/politicas-empresa.md`):
//! in "Solicitar por alguien", for an admin and someone else, a request
//! that a blocking rule refuses offers "Cargar igual como excepción" and,
//! once checked, the required reason; the submit is enabled only then
//! ([`ExceptionForm::ready`]). The server decides anyway
//! ([`crate::leaves::exception`]). The detail shows who loaded it, the day
//! and why; the Gestión list marks it next to its status.

use leptos::prelude::*;

use super::exception::Exception;
use super::format::dmy;
use crate::leaves::exception::{exception_reason, EXCEPTION_REASON_MAX};
use crate::ui::{StatusPill, StatusTone, TextAreaField};

/// The exception's fields of the request drawer.
#[derive(Clone, Copy)]
pub(super) struct ExceptionForm {
    /// "Cargar igual como excepción".
    pub checked: RwSignal<bool>,
    /// "Motivo de la excepción".
    pub reason: RwSignal<String>,
}

impl ExceptionForm {
    pub fn new() -> Self {
        Self {
            checked: RwSignal::new(false),
            reason: RwSignal::new(String::new()),
        }
    }

    /// Back to unchecked and empty (writing only what changes).
    pub fn clear(self) {
        if self.checked.get_untracked() {
            self.checked.set(false);
        }
        self.clear_reason();
    }

    fn clear_reason(self) {
        if !self.reason.with_untracked(String::is_empty) {
            self.reason.set(String::new());
        }
    }

    /// Checked with a reason the server takes.
    pub fn ready(self) -> bool {
        self.checked.get() && self.reason.with(|reason| exception_reason(reason).is_ok())
    }

    /// Keeps the fields only while `offered`, and the reason only while
    /// checked: changing the person or the dates so nothing blocks, or
    /// unchecking, clears them (an effect: browser only).
    pub fn follow(self, offered: Memo<bool>) {
        Effect::new(move |_| {
            if !offered.get() {
                self.clear();
            } else if !self.checked.get() {
                self.clear_reason();
            }
        });
    }
}

/// The checkbox and, once checked, the reason (under the blocking error).
pub(super) fn exception_fields(form: ExceptionForm) -> AnyView {
    let reason = move || {
        form.checked.get().then(|| {
            view! {
                <TextAreaField
                    label="Motivo de la excepción"
                    value=form.reason
                    max_length=EXCEPTION_REASON_MAX
                    rows=3
                    required=true
                    help="Queda registrado en la solicitud y lo ve quien la aprueba."
                    id="vac-excepcion-motivo"
                />
            }
        })
    };
    view! {
        <div data-vacaciones="excepcion" class="flex flex-col gap-2">
            <label class="flex items-center gap-2 text-sm font-medium text-ink">
                <input
                    type="checkbox"
                    id="vac-excepcion"
                    class="size-4 cursor-pointer accent-brand-600"
                    bind:checked=form.checked
                />
                "Cargar igual como excepción"
            </label>
            {reason}
        </div>
    }
    .into_any()
}

/// The value of the detail's "Excepción" card.
pub(super) fn exception_value(exception: &Exception) -> AnyView {
    let line = format!(
        "Cargada como excepción por {} el {}",
        exception.by,
        dmy(exception.on)
    );
    view! {
        <span class="block text-sm text-ink-muted">{line}</span>
        <p class="font-semibold whitespace-pre-line break-words">{exception.reason.clone()}</p>
    }
    .into_any()
}

/// The Gestión list's mark next to the status.
pub(super) fn exception_badge() -> AnyView {
    view! {
        <span data-vacaciones="excepcion" class="ml-1.5 inline-flex align-middle">
            <StatusPill tone=StatusTone::Info>"Excepción"</StatusPill>
        </span>
    }
    .into_any()
}

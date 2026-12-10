//! The inline form that asks for a reason before rejecting (S4 of
//! `odd/tasks/vacaciones-cierre.md`, drawer and bulk bar) or annulling
//! (S5): a question, a required textarea of up to 300 characters, the
//! action and "Volver". Same pattern as the drawer's cancel confirmation:
//! it replaces its trigger in place, nothing opens a browser dialog.
//!
//! The confirm button checks the reason as the server will
//! ([`crate::leaves::reasons`]); a missing or too long one stays inline
//! on the textarea and nothing is sent.

use leptos::prelude::*;

use crate::leaves::reasons::REASON_MAX;
use crate::ui::{Button, ButtonSize, ButtonVariant, TextAreaField};

/// What a reason form says and does.
#[derive(Clone, Copy)]
pub(super) struct ReasonCopy {
    /// `data-vacaciones` of the form (e.g. `rechazar`).
    pub marker: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    /// Label of the textarea.
    pub label: &'static str,
    /// Id of the textarea.
    pub id: &'static str,
    /// The confirm button.
    pub confirm: &'static str,
    /// The check of the reason ([`crate::leaves::reasons`]).
    pub check: fn(Option<&str>) -> Result<String, &'static str>,
}

/// The drawer's rejection.
pub(super) const REJECT: ReasonCopy = ReasonCopy {
    marker: "rechazar",
    title: "¿Rechazar esta solicitud?",
    text: "La persona va a ver el motivo en el detalle de su solicitud.",
    label: "Motivo del rechazo",
    id: "vacaciones-motivo-rechazo",
    confirm: "Rechazar",
    check: crate::leaves::reasons::rejection_reason,
};

/// The drawer's annulment.
pub(super) const ANNUL: ReasonCopy = ReasonCopy {
    marker: "anular",
    title: "¿Anular esta solicitud aprobada?",
    text: "Los días vuelven al saldo y las fechas quedan libres.",
    label: "Motivo de la anulación",
    id: "vacaciones-motivo-anulacion",
    confirm: "Sí, anular",
    check: crate::leaves::reasons::annulment_reason,
};

/// The form, marked `data-vacaciones=<marker>`. `title` overrides the
/// copy's question (the bulk bar counts its requests). `value` lives with
/// the page, so a re-render keeps what was typed.
#[component]
pub(super) fn ReasonForm(
    copy: ReasonCopy,
    value: RwSignal<String>,
    busy: Signal<bool>,
    on_confirm: Callback<String>,
    on_back: Callback<()>,
    #[prop(optional, into)] title: Option<Signal<String>>,
) -> impl IntoView {
    // Local to this form: only the clicks below write it.
    let error = RwSignal::new(None::<String>);
    let confirm = move |_| {
        if busy.get_untracked() {
            return;
        }
        match (copy.check)(Some(&value.get_untracked())) {
            Ok(reason) => {
                error.set(None);
                on_confirm.run(reason);
            }
            Err(text) => error.set(Some(text.to_owned())),
        }
    };
    let title = move || match title {
        Some(title) => title.get(),
        None => copy.title.to_owned(),
    };
    view! {
        <div data-vacaciones=copy.marker class="flex flex-col gap-3">
            <div class="rounded-control bg-surface-muted p-3">
                <p class="font-semibold text-ink">{title}</p>
                <p class="text-sm text-ink-muted">{copy.text}</p>
            </div>
            <TextAreaField
                label=copy.label
                value
                max_length=REASON_MAX
                rows=3
                id=copy.id
                required=true
                error=Signal::derive(move || error.get())
                disabled=busy
            />
            <div class="grid grid-cols-2 gap-3">
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Lg
                    class="w-full"
                    disabled=busy
                    on:click=move |_| on_back.run(())
                >
                    "Volver"
                </Button>
                <Button
                    variant=ButtonVariant::Danger
                    size=ButtonSize::Lg
                    class="w-full"
                    disabled=busy
                    on:click=confirm
                >
                    {copy.confirm}
                </Button>
            </div>
        </div>
    }
}

/// The bulk bar's rejection: one reason for every selected request (the
/// question counts them).
pub(super) const BULK_REJECT: ReasonCopy = ReasonCopy {
    marker: "rechazar-seleccion",
    title: "¿Rechazar las solicitudes seleccionadas?",
    text: "Un mismo motivo para todas: cada persona lo va a ver en su solicitud.",
    label: "Motivo del rechazo",
    id: "gestion-motivo-rechazo",
    confirm: "Rechazar",
    check: crate::leaves::reasons::rejection_reason,
};

/// The bulk form's question for `count` selected requests.
pub(super) fn bulk_question(count: usize) -> String {
    if count == 1 {
        "¿Rechazar la solicitud seleccionada?".to_owned()
    } else {
        format!("¿Rechazar las {count} solicitudes seleccionadas?")
    }
}

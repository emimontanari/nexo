//! Copying a value to the clipboard (T10b of
//! `odd/tasks/usuarios-roles-ajustes.md`: the access links RR.HH. shares,
//! `design/usuarios-roles-ajustes/03-invitar-y-acceso.html`).
//!
//! - [`copy_text`]: writes a text to the clipboard through the browser's
//!   asynchronous Clipboard API and says whether it could. Where the API
//!   is missing (an insecure origin, an old browser) or refuses, it says
//!   it could not; on the server it never can.
//! - [`CopyField`]: a labelled read-only field with the value, selectable
//!   (focusing it selects it all), and its copy button. A copy turns the
//!   button into "Copiado" and announces the message to screen readers; a
//!   failed one selects the value and says to copy it by hand.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::html;
use leptos::prelude::*;

use super::button::{button_class, ButtonSize, ButtonVariant};
use super::form::field_id;
use super::icon::{Icon, IconName};

/// Where a [`CopyField`] stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopyState {
    /// Not copied yet.
    #[default]
    Idle,
    /// On the clipboard.
    Copied,
    /// The browser could not copy it: it is to be copied by hand.
    Failed,
}

/// Writes `text` to the clipboard, then calls `done` with whether it could.
#[cfg(feature = "hydrate")]
pub fn copy_text(text: String, done: impl FnOnce(bool) + 'static) {
    use leptos::wasm_bindgen::{closure::Closure, JsCast, JsValue};
    use leptos::web_sys::js_sys::{Function, Promise, Reflect};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Done = Rc<RefCell<Option<Box<dyn FnOnce(bool)>>>>;
    let done: Done = Rc::new(RefCell::new(Some(Box::new(done))));
    let finish = move |copied: bool| {
        let callback = done.borrow_mut().take();
        if let Some(callback) = callback {
            callback(copied);
        }
    };
    // `navigator.clipboard.writeText(text)`, read by name: it is missing
    // where the page is not a secure context.
    let promise = (|| {
        let navigator = Reflect::get(&window(), &JsValue::from_str("navigator")).ok()?;
        let clipboard = Reflect::get(&navigator, &JsValue::from_str("clipboard")).ok()?;
        if clipboard.is_undefined() || clipboard.is_null() {
            return None;
        }
        let write = Reflect::get(&clipboard, &JsValue::from_str("writeText"))
            .ok()?
            .dyn_into::<Function>()
            .ok()?;
        write
            .call1(&clipboard, &JsValue::from_str(&text))
            .ok()?
            .dyn_into::<Promise>()
            .ok()
    })();
    let Some(promise) = promise else {
        finish(false);
        return;
    };
    let copied = {
        let finish = finish.clone();
        Closure::once_into_js(move |_: JsValue| finish(true))
    };
    let failed = Closure::once_into_js(move |_: JsValue| finish(false));
    // `promise.then(copied, failed)`.
    let then = Reflect::get(&promise, &JsValue::from_str("then"))
        .ok()
        .and_then(|then| then.dyn_into::<Function>().ok());
    if let Some(then) = then {
        let _ = then.call2(&promise, &copied, &failed);
    }
}

/// Writes `text` to the clipboard: never on the server.
#[cfg(not(feature = "hydrate"))]
pub fn copy_text(text: String, done: impl FnOnce(bool) + 'static) {
    let _ = text;
    done(false);
}

/// A labelled read-only field with `value` and its copy button.
#[component]
pub fn CopyField(
    /// Visible label of the field.
    #[prop(into)]
    label: String,
    /// What is shown and copied.
    #[prop(into)]
    value: String,
    /// Id of the field (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// Where it starts.
    #[prop(optional)]
    initial: CopyState,
    /// Text of the copy button.
    #[prop(default = "Copiar enlace".into(), into)]
    copy_label: String,
    /// What a copy announces.
    #[prop(default = "Enlace copiado.".into(), into)]
    copied_message: String,
    /// Called after each copy that worked.
    #[prop(optional, into)]
    on_copied: Option<Callback<()>>,
) -> impl IntoView {
    let id = field_id(id);
    let state = RwSignal::new(initial);
    let field = NodeRef::<html::Input>::new();
    let text = StoredValue::new(value.clone());
    let select = move || {
        if let Some(field) = field.get_untracked() {
            field.select();
        }
    };
    let copy = move |_| {
        copy_text(text.get_value(), move |copied| {
            if copied {
                // Still on screen (the set worked): its owner hears it.
                if state.try_set(CopyState::Copied).is_none() {
                    if let Some(on_copied) = on_copied {
                        on_copied.run(());
                    }
                }
            } else {
                state.try_set(CopyState::Failed);
                if let Some(field) = field.get_untracked() {
                    let _ = field.focus();
                    field.select();
                }
            }
        });
    };
    let copy_label = StoredValue::new(copy_label);
    let copied = move || state.get() == CopyState::Copied;
    let copied_message = StoredValue::new(copied_message);
    view! {
        <div class="flex flex-col gap-1.5">
            <label for=id.clone() class="text-sm font-medium text-ink">{label}</label>
            <div class="flex flex-wrap items-center gap-2">
                <input
                    node_ref=field
                    id=id
                    type="text"
                    readonly=true
                    value=value
                    class="h-12 min-w-0 flex-1 rounded-control border border-line-strong bg-surface-muted px-3 text-base text-ink-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                    on:focus=move |_| select()
                />
                // One button for both states, so a copy keeps the focus
                // on it.
                <button
                    type="button"
                    class=move || button_class(
                        if copied() { ButtonVariant::Outline } else { ButtonVariant::Primary },
                        ButtonSize::Lg,
                    )
                    on:click=copy
                >
                    {move || {
                        let icon = if copied() { IconName::Check } else { IconName::Copy };
                        view! { <Icon name=icon size=20 class="shrink-0"/> }
                    }}
                    {move || if copied() { "Copiado".to_owned() } else { copy_label.get_value() }}
                </button>
            </div>
            // Always there, so a copy is announced as a change inside it.
            <p role="status" class="sr-only">
                {move || copied().then(|| copied_message.get_value())}
            </p>
            {move || (state.get() == CopyState::Failed).then(|| view! {
                <p class="text-sm text-ink-muted">
                    "No se pudo copiar. Seleccioná el enlace y copialo."
                </p>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attr, open_tags};

    fn render(initial: CopyState) -> String {
        Owner::new().with(move || {
            view! {
                <CopyField
                    label="Enlace de invitación"
                    value="https://app.nexo.test/invitacion/k7Qm"
                    id="enlace"
                    initial
                />
            }
            .into_view()
            .to_html()
        })
    }

    #[test]
    fn the_value_is_read_only_and_selectable_beside_its_button() {
        let html = render(CopyState::Idle);
        let label = open_tags(&html, "<label");
        assert_eq!(label.len(), 1, "{html}");
        assert_eq!(attr(label[0], "for"), Some("enlace"));
        assert!(html.contains(">Enlace de invitación</label>"), "{html}");
        let input = open_tags(&html, "<input");
        assert_eq!(input.len(), 1, "{html}");
        assert_eq!(attr(input[0], "id"), Some("enlace"));
        assert_eq!(
            attr(input[0], "value"),
            Some("https://app.nexo.test/invitacion/k7Qm")
        );
        assert!(input[0].contains(" readonly"), "{html}");
        assert!(!input[0].contains(" disabled"), "selectable: {html}");
        let button = open_tags(&html, "<button");
        assert_eq!(button.len(), 1, "{html}");
        assert!(html.contains(r#"data-icon="copy""#), "{html}");
        assert!(html.contains("Copiar enlace</button>"), "{html}");
        // The live region is there before any copy, so the copy is
        // announced by a change inside it.
        let status = open_tags(&html, r#"role="status""#);
        assert_eq!(status.len(), 1, "{html}");
        assert!(!html.contains("Enlace copiado."), "{html}");
    }

    #[test]
    fn a_copy_says_so_and_a_failed_one_says_how_to_copy_by_hand() {
        let html = render(CopyState::Copied);
        assert!(html.contains("Copiado</button>"), "{html}");
        assert!(html.contains(r#"data-icon="check""#), "{html}");
        let status = open_tags(&html, r#"role="status""#);
        assert_eq!(status.len(), 1, "{html}");
        assert!(html.contains("Enlace copiado."), "{html}");
        let html = render(CopyState::Failed);
        assert!(html.contains("Copiar enlace</button>"), "{html}");
        assert!(
            html.contains("No se pudo copiar. Seleccioná el enlace y copialo."),
            "{html}"
        );
    }
}

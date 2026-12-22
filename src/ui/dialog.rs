//! Confirmation dialog: a centered modal that asks before an action or says
//! why it cannot be done (README §2.6 "Diálogo"; the delete dialogs of
//! `design/usuarios-roles-ajustes/06-areas-y-puestos.html`).
//!
//! - [`Dialog`]: a panel in the middle of the screen over the dark
//!   overlay of the [`super::Drawer`]: title (`<h2>`) and close button in
//!   its header, the body (what will happen, or why not) and a footer slot
//!   ([`DialogFooter`]) with the answers at the right. It is an
//!   `alertdialog` (or a `dialog`, for one that asks for data), labelled
//!   by its title and described by its body.
//! - It keeps the focus like the drawer (same helpers): Tab and Shift+Tab
//!   stay inside, Escape (even with the focus outside), the close button
//!   and a click on the overlay call `on_close`, the page behind does not
//!   scroll, and on close the focus goes back where it was. On open the
//!   focus goes to the control marked `data-autofocus` (the safe answer),
//!   else the first one. Closed, it renders nothing.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::html;
use leptos::prelude::*;

use super::button::{ButtonVariant, IconButton};
use super::drawer::{keys_from_outside, manage_focus_and_scroll, trap_tab};
use super::form::field_id;
use super::icon::IconName;

/// The answers of a [`Dialog`], at the right of its footer:
/// `<DialogFooter slot>…</DialogFooter>`.
#[slot]
pub struct DialogFooter {
    children: ChildrenFn,
}

/// Centered modal dialog.
#[component]
pub fn Dialog(
    /// Whether the dialog is shown.
    #[prop(into)]
    open: Signal<bool>,
    /// Called on Escape, on the close button and on an overlay click.
    #[prop(into)]
    on_close: Callback<()>,
    /// Heading of the dialog (`<h2>`); names it.
    #[prop(into)]
    title: Signal<String>,
    /// Id of the dialog (its title is `<id>-title`, its body `<id>-body`);
    /// generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// `role` of the panel: `alertdialog` (asks before an action, says why
    /// not) by default; `dialog` for one that asks for data.
    #[prop(default = "alertdialog")]
    role: &'static str,
    /// The answers.
    dialog_footer: DialogFooter,
    /// What will happen, or why it cannot.
    children: ChildrenFn,
) -> impl IntoView {
    let id = field_id(id);
    let title_id = format!("{id}-title");
    let body_id = format!("{id}-body");
    let panel = NodeRef::<html::Div>::new();
    manage_focus_and_scroll(open, panel);
    keys_from_outside(open, panel, on_close);
    let footer = dialog_footer.children;
    let on_keydown = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Escape" => {
            ev.prevent_default();
            ev.stop_propagation();
            on_close.run(());
        }
        "Tab" => {
            if let Some(panel) = panel.get_untracked() {
                trap_tab(&panel, &ev);
            }
        }
        _ => {}
    };
    move || {
        open.get().then(|| {
            view! {
                <div class="fixed inset-0 z-50 flex items-center justify-center p-4">
                    <div
                        class="absolute inset-0 bg-ink/50"
                        aria-hidden="true"
                        on:click=move |_| on_close.run(())
                    ></div>
                    <div
                        node_ref=panel
                        role=role
                        aria-modal="true"
                        aria-labelledby=title_id.clone()
                        aria-describedby=body_id.clone()
                        id=id.clone()
                        class="relative flex w-full max-w-lg flex-col rounded-card bg-surface shadow-overlay"
                        on:keydown=on_keydown
                    >
                        <header class="flex items-start justify-between gap-3 pt-5 pr-4 pl-6">
                            <h2 id=title_id.clone() class="pt-1.5 text-lg font-semibold text-ink">
                                {move || title.get()}
                            </h2>
                            <IconButton
                                icon=IconName::X
                                label="Cerrar"
                                variant=ButtonVariant::Text
                                on:click=move |_| on_close.run(())
                            />
                        </header>
                        <div id=body_id.clone() class="px-6 pt-2 pb-6 text-base text-ink-muted">
                            {children()}
                        </div>
                        <footer class="flex flex-wrap items-center justify-end gap-3 border-t border-line px-6 py-4">
                            {footer()}
                        </footer>
                    </div>
                </div>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attr, open_tags};
    use crate::ui::Button;

    fn render(open: bool) -> String {
        Owner::new().with(move || {
            view! {
                <Dialog
                    open=Signal::stored(open)
                    on_close=|()| ()
                    title="¿Eliminar el área Calidad?"
                    id="prueba"
                >
                    <p>"Se borra de la lista y no se puede deshacer."</p>
                    <DialogFooter slot>
                        <Button attr:data-autofocus="">"Cancelar"</Button>
                    </DialogFooter>
                </Dialog>
            }
            .into_view()
            .to_html()
        })
    }

    #[test]
    fn an_open_dialog_is_a_labelled_and_described_alertdialog() {
        let html = render(true);
        let dialog = open_tags(&html, r#"role="alertdialog""#);
        assert_eq!(dialog.len(), 1, "{html}");
        assert_eq!(attr(dialog[0], "aria-modal"), Some("true"));
        assert_eq!(attr(dialog[0], "aria-labelledby"), Some("prueba-title"));
        assert_eq!(attr(dialog[0], "aria-describedby"), Some("prueba-body"));
        assert!(html.contains(r#"<h2 id="prueba-title""#), "{html}");
        assert!(html.contains(">¿Eliminar el área Calidad?</h2>"), "{html}");
        assert!(html.contains(r#"aria-label="Cerrar""#), "{html}");
        assert!(html.contains("data-autofocus"), "{html}");
        // The answers come after the body.
        let body = html.find("Se borra de la lista").unwrap();
        assert!(html.find(">Cancelar<").unwrap() > body, "{html}");
    }

    #[test]
    fn a_dialog_that_asks_for_data_is_a_plain_dialog() {
        let html = Owner::new().with(|| {
            view! {
                <Dialog
                    open=Signal::stored(true)
                    on_close=|()| ()
                    title="Invitar usuario"
                    id="invitar"
                    role="dialog"
                >
                    <p>"Generamos un enlace."</p>
                    <DialogFooter slot>
                        <Button>"Cancelar"</Button>
                    </DialogFooter>
                </Dialog>
            }
            .into_view()
            .to_html()
        });
        let dialog = open_tags(&html, r#"aria-modal="true""#);
        assert_eq!(dialog.len(), 1, "{html}");
        assert_eq!(attr(dialog[0], "role"), Some("dialog"));
        assert_eq!(attr(dialog[0], "aria-labelledby"), Some("invitar-title"));
        assert!(!html.contains("alertdialog"), "{html}");
    }

    #[test]
    fn a_closed_dialog_renders_nothing() {
        let html = render(false);
        assert!(!html.contains("alertdialog"), "{html}");
        assert!(!html.contains("Calidad"), "{html}");
    }
}

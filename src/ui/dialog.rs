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
//! - [`DialogPanel`]: the same modal, open while it is on screen, for a
//!   dialog with a layout of its own (a list with its search): the whole
//!   screen on a narrow one. A [`Dialog`] rendered after it opens over it.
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
    /// A narrower one (28rem), with a line under a smaller title: a short
    /// question (`design/muro-interaccion/01-tarjeta-y-menu.html`).
    #[prop(optional)]
    compact: bool,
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
    let (size, header, heading, body) = if compact {
        (
            "max-w-md rounded-card",
            "flex items-center justify-between gap-3 min-h-16 border-b border-line py-3 pr-4 pl-6",
            "text-base font-semibold text-ink",
            "px-6 py-6 text-base text-ink-muted",
        )
    } else {
        (
            "max-w-lg rounded-card",
            "flex items-start justify-between gap-3 pt-5 pr-4 pl-6",
            "pt-1.5 text-lg font-semibold text-ink",
            "px-6 pt-2 pb-6 text-base text-ink-muted",
        )
    };
    move || {
        open.get().then(|| {
            let content = view! {
                <header class=header>
                    <h2 id=title_id.clone() class=heading>
                        {move || title.get()}
                    </h2>
                    <IconButton
                        icon=IconName::X
                        label="Cerrar"
                        variant=ButtonVariant::Text
                        on:click=move |_| on_close.run(())
                    />
                </header>
                <div id=body_id.clone() class=body>
                    {children()}
                </div>
                <footer class="flex flex-wrap items-center justify-end gap-3 border-t border-line px-6 py-4">
                    {footer()}
                </footer>
            };
            modal(
                Modal {
                    panel,
                    on_close,
                    role,
                    id: id.clone(),
                    labelledby: title_id.clone(),
                    describedby: Some(body_id.clone()),
                    wrapper: "p-4",
                    class: size,
                },
                content.into_any(),
            )
        })
    }
}

/// A centered modal that lays out its own content (its heading included),
/// open while it is on screen: up to 40rem wide and 46rem high, its parts
/// in a column, one of which may scroll; the whole screen on a narrow one.
#[component]
pub fn DialogPanel(
    /// Called on Escape, on an overlay click and by whatever closes it.
    #[prop(into)]
    on_close: Callback<()>,
    /// Id of the dialog.
    #[prop(into)]
    id: String,
    /// Id of the heading that names it.
    #[prop(into)]
    labelledby: String,
    children: Children,
) -> impl IntoView {
    let panel = NodeRef::<html::Div>::new();
    let open = Signal::stored(true);
    manage_focus_and_scroll(open, panel);
    keys_from_outside(open, panel, on_close);
    modal(
        Modal {
            panel,
            on_close,
            role: "dialog",
            id,
            labelledby,
            describedby: None,
            wrapper: "sm:p-4",
            class: "h-full sm:h-auto sm:max-h-[min(46rem,calc(100dvh-4rem))] sm:min-h-96 \
                    sm:max-w-160 sm:rounded-card",
        },
        children().into_any(),
    )
}

/// What tells one modal from another.
struct Modal {
    panel: NodeRef<html::Div>,
    on_close: Callback<()>,
    role: &'static str,
    id: String,
    labelledby: String,
    describedby: Option<String>,
    /// The space around the panel.
    wrapper: &'static str,
    /// The size and the corners of the panel.
    class: &'static str,
}

/// The overlay and the panel of an open modal, with its keys: Escape closes
/// it (unless a control inside took it, like a search it clears) and Tab
/// stays in.
fn modal(modal: Modal, content: AnyView) -> impl IntoView {
    let Modal {
        panel, on_close, ..
    } = modal;
    let on_keydown = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Escape" if !ev.default_prevented() => {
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
    view! {
        <div class=format!("fixed inset-0 z-50 flex items-center justify-center {}", modal.wrapper)>
            <div
                class="absolute inset-0 bg-ink/50"
                aria-hidden="true"
                on:click=move |_| on_close.run(())
            ></div>
            <div
                node_ref=panel
                role=modal.role
                aria-modal="true"
                aria-labelledby=modal.labelledby
                aria-describedby=modal.describedby
                id=modal.id
                class=format!("relative flex w-full flex-col bg-surface shadow-overlay {}", modal.class)
                on:keydown=on_keydown
            >
                {content}
            </div>
        </div>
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

    /// The classes of the panel, the header, the title and the body.
    fn look(html: &str) -> [String; 4] {
        [
            r#"role="alertdialog""#,
            "<header",
            r#"id="prueba-title""#,
            r#"id="prueba-body""#,
        ]
        .map(|mark| {
            attr(open_tags(html, mark)[0], "class")
                .unwrap_or_default()
                .to_owned()
        })
    }

    #[test]
    fn a_compact_dialog_is_narrower_with_a_line_under_its_title() {
        let html = Owner::new().with(|| {
            view! {
                <Dialog
                    open=Signal::stored(true)
                    on_close=|()| ()
                    title="¿Eliminar la publicación?"
                    id="prueba"
                    compact=true
                >
                    <p>"No se puede deshacer."</p>
                    <DialogFooter slot>
                        <Button>"Cancelar"</Button>
                    </DialogFooter>
                </Dialog>
            }
            .into_view()
            .to_html()
        });
        let compact = [
            "relative flex w-full flex-col bg-surface shadow-overlay max-w-md rounded-card",
            "flex items-center justify-between gap-3 min-h-16 border-b border-line py-3 pr-4 pl-6",
            "text-base font-semibold text-ink",
            "px-6 py-6 text-base text-ink-muted",
        ];
        assert_eq!(look(&html), compact);
        // Any other is as it was.
        let normal = [
            "relative flex w-full flex-col bg-surface shadow-overlay max-w-lg rounded-card",
            "flex items-start justify-between gap-3 pt-5 pr-4 pl-6",
            "pt-1.5 text-lg font-semibold text-ink",
            "px-6 pt-2 pb-6 text-base text-ink-muted",
        ];
        assert_eq!(look(&render(true)), normal);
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
    fn a_panel_is_a_modal_named_by_its_own_heading() {
        let html = Owner::new().with(|| {
            view! {
                <DialogPanel on_close=|()| () id="personas" labelledby="personas-titulo">
                    <h2 id="personas-titulo">"Personas de Norte"</h2>
                </DialogPanel>
            }
            .into_view()
            .to_html()
        });
        let dialog = open_tags(&html, r#"aria-modal="true""#);
        assert_eq!(dialog.len(), 1, "{html}");
        assert_eq!(attr(dialog[0], "role"), Some("dialog"));
        assert_eq!(attr(dialog[0], "id"), Some("personas"));
        assert_eq!(attr(dialog[0], "aria-labelledby"), Some("personas-titulo"));
        assert_eq!(attr(dialog[0], "aria-describedby"), None);
        assert!(html.contains(">Personas de Norte</h2>"), "{html}");
    }

    #[test]
    fn a_closed_dialog_renders_nothing() {
        let html = render(false);
        assert!(!html.contains("alertdialog"), "{html}");
        assert!(!html.contains("Calidad"), "{html}");
    }
}

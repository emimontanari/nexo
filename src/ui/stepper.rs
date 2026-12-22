//! Full-screen creation flow (F0-16, issue #33).
//!
//! - [`Stepper`]: horizontal numbered steps; each is complete (check),
//!   current (`aria-current="step"`) or upcoming ([`StepState`]).
//! - [`FullScreenForm`]: the full-screen view that covers the shell while
//!   creating something (README §2.6 "Pantalla completa / stepper",
//!   admin.md §Shell item 10 and §9): a header with the title and a close
//!   button, the [`Stepper`], a scrolling body and a footer fixed at the
//!   bottom with "Cancelar" (link style) on the left and "Atrás" and
//!   "Continuar" (or "Finalizar" on the last step) on the right.
//!   "Continuar" stays disabled until the caller's `valid` signal (the
//!   current step's validity) is true.
//!
//! The body and footer are one `<form>`: "Continuar" is its submit button,
//! so Enter in a field also advances, only when the step is valid. The
//! caller renders the body of the current step from the `current` signal.
//! Escape, "Cancelar" and the close button call `on_cancel`.
//!
//! The view is `fixed inset-0` over the page, labelled by its `<h1>`. It
//! does not trap the focus or make the page behind it inert: render it on
//! a route of its own (or hide the shell) so the covered controls are not
//! reachable with Tab.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::either::Either;
use leptos::prelude::*;

use super::button::{Button, ButtonType, ButtonVariant, IconButton};
use super::form::field_id;
use super::icon::{Icon, IconName};

/// State of one step of a [`Stepper`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Before the current step.
    Complete,
    /// The step on screen.
    Current,
    /// After the current step.
    Upcoming,
}

impl StepState {
    /// State of step `index` when `current` is on screen.
    pub fn of(index: usize, current: usize) -> Self {
        match index.cmp(&current) {
            std::cmp::Ordering::Less => StepState::Complete,
            std::cmp::Ordering::Equal => StepState::Current,
            std::cmp::Ordering::Greater => StepState::Upcoming,
        }
    }

    /// Classes of the numbered circle (literal, so Tailwind finds them).
    const fn marker(self) -> &'static str {
        match self {
            StepState::Complete => "border-brand-600 bg-brand-600 text-on-brand",
            StepState::Current => "border-brand-600 bg-surface text-brand-600",
            StepState::Upcoming => "border-line bg-surface text-ink-subtle",
        }
    }

    /// Classes of the step name.
    const fn label(self) -> &'static str {
        match self {
            StepState::Complete => "text-ink",
            StepState::Current => "font-semibold text-ink",
            StepState::Upcoming => "text-ink-muted",
        }
    }

    /// Value of `data-step-state`.
    pub const fn slug(self) -> &'static str {
        match self {
            StepState::Complete => "complete",
            StepState::Current => "current",
            StepState::Upcoming => "upcoming",
        }
    }
}

/// Numbered steps.
#[component]
pub fn Stepper(
    /// Step names, in order.
    steps: Vec<String>,
    /// Index of the current step (0-based).
    #[prop(into)]
    current: Signal<usize>,
    /// Accessible name of the steps navigation.
    #[prop(default = "Progreso".into(), into)]
    label: String,
) -> impl IntoView {
    let total = steps.len();
    let items = steps
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let state = move || StepState::of(index, current.get());
            let last = index + 1 == total;
            let marker = move || match state() {
                StepState::Complete => Either::Left(view! { <Icon name=IconName::Check size=16/> }),
                _ => Either::Right((index + 1).to_string()),
            };
            view! {
                <li
                    data-step-state=move || state().slug()
                    aria-current=move || (state() == StepState::Current).then_some("step")
                    class=if last { "flex items-center gap-3" } else { "flex flex-1 items-center gap-3" }
                >
                    <span
                        data-step-marker=""
                        class=move || {
                            format!(
                                "inline-flex size-8 shrink-0 items-center justify-center rounded-pill border-2 \
                                 text-sm font-semibold {}",
                                state().marker(),
                            )
                        }
                    >
                        {marker}
                    </span>
                    <span class=move || format!("text-sm whitespace-nowrap {}", state().label())>
                        {move || {
                            (state() == StepState::Complete)
                                .then(|| view! { <span class="sr-only">"Completado: "</span> })
                        }}
                        {name}
                    </span>
                    {(!last).then(|| view! { <span aria-hidden="true" class="h-px min-w-6 flex-1 bg-line"></span> })}
                </li>
            }
        })
        .collect_view();
    view! {
        <nav aria-label=label>
            <ol class="flex items-center gap-3">{items}</ol>
        </nav>
    }
}

/// Full-screen form with a stepper and a fixed footer.
#[component]
pub fn FullScreenForm(
    /// Heading of the view (`<h1>`).
    #[prop(into)]
    title: String,
    /// Step names; without steps there is no stepper and one page.
    #[prop(optional)]
    steps: Vec<String>,
    /// Index of the current step; "Atrás" and "Continuar" move it.
    current: RwSignal<usize>,
    /// Whether the current step is complete ("Continuar" is enabled).
    #[prop(into)]
    valid: Signal<bool>,
    /// Called by "Cancelar" and the close button.
    #[prop(into)]
    on_cancel: Callback<()>,
    /// Called by "Finalizar" on the last step.
    #[prop(into)]
    on_finish: Callback<()>,
    /// Text of the final button.
    #[prop(default = "Finalizar".into(), into)]
    finish_label: String,
    /// Base of the generated ids (`<id>-title`); generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// Body of the current step.
    children: ChildrenFn,
) -> impl IntoView {
    let id = field_id(id);
    let title_id = format!("{id}-title");
    let labelledby = title_id.clone();
    let total = steps.len();
    let is_last = move || next_step(current.get(), total).is_none();
    let stepper = (total > 0).then(|| {
        view! {
            <div class="shrink-0 border-b border-line bg-surface px-6 py-4">
                <div class="mx-auto max-w-content">
                    <Stepper steps=steps current=current/>
                </div>
            </div>
        }
    });
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if !valid.get_untracked() {
            return;
        }
        match next_step(current.get_untracked(), total) {
            Some(next) => current.set(next),
            None => on_finish.run(()),
        }
    };
    let back = move || {
        (current.get() > 0).then(|| {
            view! {
                <Button
                    variant=ButtonVariant::Outline
                    on:click=move |_| current.update(|step| *step = step.saturating_sub(1))
                >
                    "Atrás"
                </Button>
            }
        })
    };
    view! {
        <section
            data-full-screen-form=""
            aria-labelledby=labelledby
            class="fixed inset-0 z-50 flex flex-col bg-canvas"
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    on_cancel.run(());
                }
            }
        >
            <header class="flex shrink-0 items-center justify-between gap-3 border-b border-line bg-surface px-6 py-4">
                <h1 id=title_id class="text-xl font-semibold text-ink">{title}</h1>
                <IconButton
                    icon=IconName::X
                    label="Cerrar"
                    variant=ButtonVariant::Text
                    on:click=move |_| on_cancel.run(())
                />
            </header>
            {stepper}
            <form class="flex min-h-0 flex-1 flex-col" on:submit=on_submit>
                <div data-full-screen-body="" class="flex-1 overflow-y-auto px-6 py-8">
                    <div class="mx-auto flex max-w-content flex-col gap-6">{children()}</div>
                </div>
                <footer class="shrink-0 border-t border-line bg-surface px-6 py-4">
                    <div class="mx-auto flex max-w-content items-center gap-3">
                        <Button variant=ButtonVariant::Text on:click=move |_| on_cancel.run(())>
                            "Cancelar"
                        </Button>
                        <div class="ml-auto flex items-center gap-3">
                            {back}
                            <Button kind=ButtonType::Submit disabled=Signal::derive(move || !valid.get())>
                                {move || if is_last() { finish_label.clone() } else { "Continuar".to_owned() }}
                            </Button>
                        </div>
                    </div>
                </footer>
            </form>
        </section>
    }
}

/// Step after `current` when the user continues, or `None` on the last
/// step (the form finishes).
pub fn next_step(current: usize, steps: usize) -> Option<usize> {
    let next = current + 1;
    (next < steps).then_some(next)
}

/// While a full-screen view built without [`FullScreenForm`]'s route of
/// its own is on screen (it covers the shell with `fixed inset-0`), the
/// shell's top bar and sidebar behind it are `inert`: out of the Tab order
/// and of screen readers. They come back when the view goes. Call it from
/// the view's component; effects only run in the browser.
pub fn keep_shell_inert() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let inert = Arc::new(AtomicBool::new(false));
    Effect::new({
        let inert = Arc::clone(&inert);
        move |_| {
            set_shell_inert(true);
            inert.store(true, Ordering::Relaxed);
        }
    });
    on_cleanup(move || {
        if inert.swap(false, Ordering::Relaxed) {
            set_shell_inert(false);
        }
    });
}

/// The attribute that marks what a [`FullScreenLayer`] made inert, so it
/// gives back exactly that.
const INERT_BEHIND: &str = "data-inert-behind";

/// A full-screen view over the page (`fixed inset-0`, over the shell), as
/// a modal dialog named by its heading: while it is on screen everything
/// behind it is `inert` (out of the Tab order and of screen readers): the
/// shell's top bar and sidebar ([`keep_shell_inert`]) and the page itself
/// (every element beside the layer and beside each of its ancestors, up to
/// the shell). They come back when it goes. The inert parts are set from
/// an effect, so only in the browser.
#[component]
pub fn FullScreenLayer(
    /// Id of the heading that names it.
    #[prop(into)]
    labelledby: String,
    /// Extra classes of the layer (`overflow-y-auto`…).
    #[prop(optional, into)]
    class: Option<String>,
    children: Children,
) -> impl IntoView {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    keep_shell_inert();
    let layer = NodeRef::<leptos::html::Section>::new();
    let inert = Arc::new(AtomicBool::new(false));
    Effect::new({
        let inert = Arc::clone(&inert);
        move |_| {
            if let Some(layer) = layer.get() {
                set_inert_behind(&layer.into());
                inert.store(true, Ordering::Relaxed);
            }
        }
    });
    on_cleanup(move || {
        if inert.swap(false, Ordering::Relaxed) {
            set_inert_behind_off();
        }
    });
    let class = format!(
        "fixed inset-0 z-50 flex flex-col bg-canvas {}",
        class.unwrap_or_default()
    );
    view! {
        <section
            node_ref=layer
            data-full-screen-layer=""
            role="dialog"
            aria-modal="true"
            aria-labelledby=labelledby
            class=class
        >
            {children()}
        </section>
    }
}

/// Makes inert every element beside `layer` and beside each of its
/// ancestors up to the shell (or `<body>`), marking those it changed.
fn set_inert_behind(layer: &leptos::web_sys::Element) {
    let mut node = layer.clone();
    while let Some(parent) = node.parent_element() {
        let mut child = parent.first_element_child();
        while let Some(sibling) = child {
            if !sibling.is_same_node(Some(&node)) && !sibling.has_attribute("inert") {
                let _ = sibling.set_attribute("inert", "");
                let _ = sibling.set_attribute(INERT_BEHIND, "");
            }
            child = sibling.next_element_sibling();
        }
        if parent.has_attribute("data-shell") || parent.tag_name().eq_ignore_ascii_case("body") {
            break;
        }
        node = parent;
    }
}

/// Gives back what [`set_inert_behind`] made inert.
fn set_inert_behind_off() {
    while let Ok(Some(element)) = document().query_selector(&format!("[{INERT_BEHIND}]")) {
        let _ = element.remove_attribute("inert");
        let _ = element.remove_attribute(INERT_BEHIND);
    }
}

fn set_shell_inert(on: bool) {
    for selector in ["[data-shell] > header", "[data-shell] aside"] {
        let Ok(Some(element)) = document().query_selector(selector) else {
            continue;
        };
        let _ = if on {
            element.set_attribute("inert", "")
        } else {
            element.remove_attribute("inert")
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    fn tags_with<'a>(html: &'a str, marker: &str) -> Vec<&'a str> {
        html.match_indices('<')
            .map(|(at, _)| &html[at..=at + html[at..].find('>').unwrap()])
            .filter(|tag| tag.contains(marker))
            .collect()
    }

    fn attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
        let needle = format!(r#" {attr}=""#);
        let start = tag.find(&needle)? + needle.len();
        let len = tag[start..].find('"').unwrap();
        Some(&tag[start..start + len])
    }

    fn has_flag(tag: &str, name: &str) -> bool {
        tag.split(|c: char| c.is_whitespace() || c == '>')
            .any(|part| part == name || part.starts_with(&format!("{name}=")))
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    fn pasos() -> Vec<String> {
        vec![
            "Información básica".to_owned(),
            "Segmentación".to_owned(),
            "Revisión".to_owned(),
        ]
    }

    /// The category form of admin.md §9 on step `current`.
    fn alta(current: usize, valid: bool) -> String {
        render(move || {
            view! {
                <FullScreenForm
                    title="Nueva categoría"
                    steps=pasos()
                    current=RwSignal::new(current)
                    valid=valid
                    on_cancel=|()| {}
                    on_finish=|()| {}
                    id="categoria"
                >
                    <p>"Cuerpo del paso"</p>
                </FullScreenForm>
            }
        })
    }

    /// Footer `<button>` whose text is `label`.
    /// (Leptos may put a `<!>` hydration marker before the text.)
    fn footer_button<'a>(html: &'a str, label: &str) -> Option<&'a str> {
        let footer = &html[html.find("<footer")?..];
        tags_with(footer, "<button").into_iter().find(|tag| {
            let rest = &footer[footer.find(tag).unwrap() + tag.len()..];
            let rest = rest.strip_prefix("<!>").unwrap_or(rest);
            rest.starts_with(&format!("{label}<"))
        })
    }

    #[test]
    fn step_states_follow_the_current_step() {
        assert_eq!(StepState::of(0, 1), StepState::Complete);
        assert_eq!(StepState::of(1, 1), StepState::Current);
        assert_eq!(StepState::of(2, 1), StepState::Upcoming);
        assert_eq!(StepState::of(0, 0), StepState::Current);
        assert_eq!(next_step(0, 3), Some(1));
        assert_eq!(next_step(1, 3), Some(2));
        assert_eq!(next_step(2, 3), None);
        assert_eq!(next_step(0, 0), None);
    }

    #[test]
    fn stepper_numbers_steps_and_marks_the_current_one() {
        let html = render(|| view! { <Stepper steps=pasos() current=1usize/> });

        let nav = tags_with(&html, "<nav")[0];
        assert_eq!(attr(nav, "aria-label"), Some("Progreso"));
        assert_eq!(tags_with(&html, "<ol").len(), 1, "{html}");
        let steps = tags_with(&html, "data-step-state");
        assert_eq!(steps.len(), 3, "{html}");
        assert!(steps.iter().all(|s| s.starts_with("<li")), "{html}");
        assert_eq!(attr(steps[0], "data-step-state"), Some("complete"));
        assert_eq!(attr(steps[1], "data-step-state"), Some("current"));
        assert_eq!(attr(steps[2], "data-step-state"), Some("upcoming"));
        assert_eq!(attr(steps[0], "aria-current"), None);
        assert_eq!(attr(steps[1], "aria-current"), Some("step"));
        assert_eq!(attr(steps[2], "aria-current"), None);
        assert_eq!(html.matches(r#"aria-current="step""#).count(), 1);

        // Complete: check icon and a hidden "Completado"; others: number.
        let first = &html[html.find(steps[0]).unwrap()..html.find(steps[1]).unwrap()];
        assert!(first.contains(r#"data-icon="check""#), "{first}");
        assert!(
            first.contains(r#"<span class="sr-only">Completado: </span>"#),
            "{first}"
        );
        assert!(first.contains("Información básica"), "{first}");
        let second = &html[html.find(steps[1]).unwrap()..html.find(steps[2]).unwrap()];
        assert!(second.contains(">2<"), "{second}");
        assert!(!second.contains("data-icon"), "{second}");
        let third = &html[html.find(steps[2]).unwrap()..];
        assert!(
            third.contains(">3<") && third.contains("Revisión"),
            "{third}"
        );

        let circles = tags_with(&html, "data-step-marker");
        assert_eq!(circles.len(), 3, "{html}");
        assert_has_classes(
            attr(circles[0], "class").unwrap(),
            "bg-brand-600 text-on-brand",
        );
        assert_has_classes(
            attr(circles[1], "class").unwrap(),
            "border-brand-600 text-brand-600",
        );
        assert_has_classes(
            attr(circles[2], "class").unwrap(),
            "border-line text-ink-subtle",
        );
    }

    #[test]
    fn full_screen_form_has_header_stepper_body_and_fixed_footer() {
        let html = alta(0, false);

        let root = tags_with(&html, "data-full-screen-form")[0];
        assert_has_classes(
            attr(root, "class").unwrap(),
            "fixed inset-0 z-50 flex flex-col bg-canvas",
        );
        assert_eq!(attr(root, "aria-labelledby"), Some("categoria-title"));
        assert!(
            html.contains(r#"<h1 id="categoria-title" class="text-xl font-semibold text-ink">Nueva categoría</h1>"#),
            "{html}"
        );
        let close = tags_with(&html, r#"aria-label="Cerrar""#);
        assert_eq!(close.len(), 1, "{html}");
        assert!(close[0].starts_with("<button"), "{}", close[0]);
        assert_eq!(tags_with(&html, "data-step-state").len(), 3, "{html}");
        let body = tags_with(&html, "data-full-screen-body")[0];
        assert_has_classes(attr(body, "class").unwrap(), "flex-1 overflow-y-auto");
        assert!(html.contains("<p>Cuerpo del paso</p>"), "{html}");
        let form = tags_with(&html, "<form")[0];
        assert!(html.find(form).unwrap() < html.find("Cuerpo del paso").unwrap());
        let footer = tags_with(&html, "<footer")[0];
        assert_has_classes(
            attr(footer, "class").unwrap(),
            "shrink-0 border-t border-line bg-surface",
        );
        assert!(html.find("Cuerpo del paso").unwrap() < html.find(footer).unwrap());
    }

    #[test]
    fn first_step_cancels_and_continue_waits_for_validity() {
        let html = alta(0, false);

        let cancel = footer_button(&html, "Cancelar").expect("Cancelar");
        assert_eq!(attr(cancel, "type"), Some("button"));
        assert_has_classes(attr(cancel, "class").unwrap(), "bg-transparent");
        assert!(footer_button(&html, "Atrás").is_none(), "{html}");
        let next = footer_button(&html, "Continuar").expect("Continuar");
        assert_eq!(attr(next, "type"), Some("submit"));
        assert!(has_flag(next, "disabled"), "{next}");
        assert!(footer_button(&html, "Finalizar").is_none(), "{html}");
        // Cancelar comes first.
        assert!(html.find(cancel).unwrap() < html.find(next).unwrap());

        let html = alta(0, true);
        let next = footer_button(&html, "Continuar").expect("Continuar");
        assert!(!has_flag(next, "disabled"), "{next}");
    }

    #[test]
    fn middle_step_can_go_back_and_last_step_finishes() {
        let html = alta(1, true);
        let back = footer_button(&html, "Atrás").expect("Atrás");
        assert_eq!(attr(back, "type"), Some("button"));
        assert_has_classes(attr(back, "class").unwrap(), "border-brand-600");
        assert!(footer_button(&html, "Continuar").is_some(), "{html}");
        assert_eq!(
            attr(tags_with(&html, "data-step-state")[1], "aria-current"),
            Some("step")
        );

        let html = alta(2, false);
        assert!(footer_button(&html, "Continuar").is_none(), "{html}");
        let finish = footer_button(&html, "Finalizar").expect("Finalizar");
        assert_eq!(attr(finish, "type"), Some("submit"));
        assert!(has_flag(finish, "disabled"), "{finish}");
        assert!(footer_button(&html, "Atrás").is_some(), "{html}");
    }

    #[test]
    fn form_without_steps_has_no_stepper() {
        let html = render(|| {
            view! {
                <FullScreenForm
                    title="Nuevo grupo"
                    current=RwSignal::new(0)
                    valid=true
                    on_cancel=|()| {}
                    on_finish=|()| {}
                    finish_label="Crear grupo"
                >
                    <p>"Configuración"</p>
                </FullScreenForm>
            }
        });
        assert!(!html.contains("<nav"), "{html}");
        assert!(footer_button(&html, "Crear grupo").is_some(), "{html}");
        assert!(footer_button(&html, "Continuar").is_none(), "{html}");
    }

    #[test]
    fn a_full_screen_layer_is_a_modal_dialog_over_the_page() {
        let html = render(|| {
            view! {
                <FullScreenLayer labelledby="perfil-titulo" attr:data-usuarios="perfil">
                    <h1 id="perfil-titulo">"Lucía Benítez"</h1>
                </FullScreenLayer>
            }
        });
        let layer = tags_with(&html, "<section");
        assert_eq!(layer.len(), 1, "{html}");
        assert_eq!(attr(layer[0], "role"), Some("dialog"));
        assert_eq!(attr(layer[0], "aria-modal"), Some("true"));
        assert_eq!(attr(layer[0], "aria-labelledby"), Some("perfil-titulo"));
        assert_eq!(attr(layer[0], "data-usuarios"), Some("perfil"));
        assert_has_classes(attr(layer[0], "class").unwrap(), "fixed inset-0 z-50");
        assert!(has_flag(layer[0], "data-full-screen-layer"), "{html}");
        assert!(html.contains(">Lucía Benítez</h1>"), "{html}");
    }
}

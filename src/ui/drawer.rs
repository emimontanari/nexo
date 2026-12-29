//! Form drawer (F0-14, issue #31).
//!
//! - [`Drawer`]: a panel on the right over a dark overlay (README §2.6
//!   "Drawer", colaborador.md §11): title (16 px semibold) and close button
//!   in its 72 px header, a
//!   scrolling body and a footer slot ([`DrawerFooter`]) fixed at the
//!   bottom. It is a modal dialog (`role="dialog"`, `aria-modal`,
//!   `aria-labelledby` its title). Escape, the close button and a click on
//!   the overlay call `on_close`; Escape works even when the focus has left
//!   the panel (e.g. to `<body>`, when a focused button becomes disabled),
//!   and Tab then brings the focus back in. While open, Tab and Shift+Tab stay inside
//!   the panel, the page behind does not scroll, and the focus moves to the
//!   first control of the body; on close it returns to the element that
//!   had it before (usually the button that opened the drawer). Closed, it
//!   renders nothing.
//! - [`DrawerSection`]: one question block of the form (grey background,
//!   the question as its heading, optional help line) (README §2.7
//!   "Formularios en drawer").
//! - [`DrawerSubmit`]: the wide submit button for the footer, disabled
//!   until the caller's `valid` signal is true.
//!
//! With `on_submit` the body and footer are one `<form>`: the submit button
//! (or Enter in a field) calls it; the default submission is prevented.
//!
//! [`DrawerSide::Left`] slides a sidebar-wide panel from the left instead:
//! the mobile navigation of the shell (F0-22, README §3.3).
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use leptos::either::Either;
use leptos::html;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

use super::button::{Button, ButtonSize, ButtonType, ButtonVariant, IconButton};
use super::form::field_id;
use super::icon::IconName;

/// Footer of a [`Drawer`], fixed under its scrolling body:
/// `<DrawerFooter slot>…</DrawerFooter>`.
#[slot]
pub struct DrawerFooter {
    children: ChildrenFn,
}

/// Edge a [`Drawer`] is attached to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerSide {
    /// Form drawer: right edge, up to 600 px (`max-w-drawer`).
    #[default]
    Right,
    /// Navigation drawer: left edge, sidebar width (`max-w-sidebar`).
    Left,
    /// A picker with two columns (the permissions of a role): right edge,
    /// up to 1024 px (`max-w-5xl`).
    Wide,
}

impl DrawerSide {
    /// Alignment of the panel in the overlay (Tailwind scans these literals).
    const fn justify(self) -> &'static str {
        match self {
            DrawerSide::Right | DrawerSide::Wide => "justify-end",
            DrawerSide::Left => "justify-start",
        }
    }

    /// Maximum width of the panel.
    const fn max_width(self) -> &'static str {
        match self {
            DrawerSide::Right => "max-w-drawer",
            DrawerSide::Left => "max-w-sidebar",
            DrawerSide::Wide => "max-w-5xl",
        }
    }

    /// Rounded inner corners once the panel no longer fills the screen.
    const fn corners(self) -> &'static str {
        match self {
            DrawerSide::Right | DrawerSide::Wide => "sm:rounded-l-card",
            DrawerSide::Left => "sm:rounded-r-card",
        }
    }
}

/// Modal side panel for forms.
#[component]
pub fn Drawer(
    /// Whether the drawer is shown.
    #[prop(into)]
    open: Signal<bool>,
    /// Called on Escape, on the close button and on an overlay click.
    #[prop(into)]
    on_close: Callback<()>,
    /// Heading of the panel (`<h2>`); names the dialog.
    #[prop(into)]
    title: String,
    /// Wraps body and footer in a `<form>` whose submission calls this.
    #[prop(optional, into)]
    on_submit: Option<Callback<()>>,
    /// Id of the dialog (its title is `<id>-title`); generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// Accessible name of the close button.
    #[prop(default = "Cerrar".into(), into)]
    close_label: String,
    /// Footer fixed at the bottom (usually a [`DrawerSubmit`]).
    #[prop(optional)]
    drawer_footer: Option<DrawerFooter>,
    /// Edge the panel is attached to (right by default).
    #[prop(optional)]
    side: DrawerSide,
    /// Body: the question blocks.
    children: ChildrenFn,
) -> impl IntoView {
    let id = field_id(id);
    let title_id = format!("{id}-title");
    let panel = NodeRef::<html::Div>::new();
    manage_focus_and_scroll(open, panel);
    let footer = drawer_footer.map(|footer| footer.children);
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
    keys_from_outside(open, panel, on_close);
    move || {
        open.get().then(|| {
            let content = view! {
                <div data-drawer-body="" class="flex-1 overflow-y-auto p-6">
                    <div class="flex flex-col gap-6">{children()}</div>
                </div>
                {footer.clone().map(|footer| view! {
                    <footer class="shrink-0 border-t border-line bg-surface px-6 py-4 empty:hidden">
                        {footer()}
                    </footer>
                })}
            };
            let content = match on_submit {
                Some(on_submit) => Either::Left(view! {
                    <form
                        class="flex min-h-0 flex-1 flex-col"
                        on:submit=move |ev| {
                            ev.prevent_default();
                            on_submit.run(());
                        }
                    >
                        {content}
                    </form>
                }),
                None => Either::Right(view! {
                    <div class="flex min-h-0 flex-1 flex-col">{content}</div>
                }),
            };
            view! {
                <div class=format!("fixed inset-0 z-50 flex {}", side.justify())>
                    <div
                        class="absolute inset-0 bg-ink/50"
                        aria-hidden="true"
                        on:click=move |_| on_close.run(())
                    ></div>
                    <div
                        node_ref=panel
                        role="dialog"
                        aria-modal="true"
                        aria-labelledby=title_id.clone()
                        id=id.clone()
                        class=format!(
                            "relative flex h-full w-full {} flex-col bg-surface shadow-overlay {}",
                            side.max_width(),
                            side.corners(),
                        )
                        on:keydown=on_keydown
                    >
                        <header class="flex h-18 shrink-0 items-center justify-between gap-3 border-b border-line pl-6 pr-4">
                            <h2 id=title_id.clone() class="text-base font-semibold text-ink">
                                {title.clone()}
                            </h2>
                            <IconButton
                                icon=IconName::X
                                label=close_label.clone()
                                variant=ButtonVariant::Text
                                on:click=move |_| on_close.run(())
                            />
                        </header>
                        {content}
                    </div>
                </div>
            }
        })
    }
}

/// One question of a drawer form.
#[component]
pub fn DrawerSection(
    /// The question ("¿Desde cuándo?"), as the block heading.
    #[prop(optional, into)]
    title: Option<String>,
    /// Grey help line under the question.
    #[prop(optional, into)]
    help: Option<String>,
    /// Base of the heading id (`<id>-title`); generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// The field(s).
    children: Children,
) -> impl IntoView {
    let heading_id = title.as_ref().map(|_| format!("{}-title", field_id(id)));
    let heading = title.map(|title| {
        view! { <h3 id=heading_id.clone() class="text-base font-semibold text-ink">{title}</h3> }
    });
    let help = help
        .filter(|help| !help.trim().is_empty())
        .map(|help| view! { <p class="text-sm text-ink-muted">{help}</p> });
    view! {
        <section
            aria-labelledby=heading_id
            class="flex flex-col gap-2 rounded-card bg-surface-muted p-4"
        >
            {heading}
            {help}
            {children()}
        </section>
    }
}

/// Wide submit button, disabled until `valid`.
#[component]
pub fn DrawerSubmit(
    /// Whether the form can be sent (its required fields are complete).
    #[prop(into)]
    valid: Signal<bool>,
    /// Id of the `<form>` it submits, when it is not inside it.
    #[prop(optional, into)]
    form: Option<String>,
    /// Label ("Enviar solicitud").
    children: Children,
) -> impl IntoView {
    view! {
        <Button
            kind=ButtonType::Submit
            size=ButtonSize::Lg
            class="w-full"
            disabled=Signal::derive(move || !valid.get())
            attr:form=form
        >
            {children()}
        </Button>
    }
}

/// Elements that take part in the Tab order.
const FOCUSABLE: &str =
    "a[href], button:not([disabled]), input:not([disabled]):not([type=hidden]), \
    select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";

/// Where Tab must send the focus to stay inside the dialog.
#[derive(Debug, PartialEq, Eq)]
enum Wrap {
    First,
    Last,
}

/// `None` lets the browser move the focus; otherwise it wraps: from the
/// last element forward to the first, from the first backward to the last,
/// and from outside the dialog into it.
fn tab_wrap(shift: bool, inside: bool, at_first: bool, at_last: bool) -> Option<Wrap> {
    match (inside, shift) {
        (false, false) => Some(Wrap::First),
        (false, true) => Some(Wrap::Last),
        (true, true) if at_first => Some(Wrap::Last),
        (true, false) if at_last => Some(Wrap::First),
        _ => None,
    }
}

/// Whether the focus, which is at `position` from an edge of the Tab order
/// (`edge.compareDocumentPosition(focus)`), is that edge or `beyond` it: in
/// something that takes the focus and Tab does not reach (`tabindex="-1"`),
/// from where the browser would leave the dialog.
fn at_edge(position: u16, beyond: u16) -> bool {
    position == 0 || position & beyond != 0
}

/// What a key pressed while the focus is outside the panel does.
#[derive(Debug, PartialEq, Eq)]
enum OutsideKey {
    /// Escape: close.
    Close,
    /// Tab: bring the focus back into the panel.
    Trap,
}

/// The window-level fallback for keys the dialog never receives, because
/// the focus left the panel (e.g. a focused submit that became disabled
/// drops it to `<body>`). `None` when the drawer is closed or the dialog's
/// own handler gets the key.
fn outside_key(key: &str, open: bool, inside: bool) -> Option<OutsideKey> {
    if !open || inside {
        return None;
    }
    match key {
        "Escape" => Some(OutsideKey::Close),
        "Tab" => Some(OutsideKey::Trap),
        _ => None,
    }
}

/// Whether a press may still do `key`: an Escape that something already
/// `used` (`preventDefault`) does not close too. The press that opened a
/// dialog reaches the window with the dialog already drawn, and closed it.
fn still_free(key: &OutsideKey, used: bool) -> bool {
    !(used && *key == OutsideKey::Close)
}

/// Keeps Tab and Shift+Tab inside `panel` (also [`super::dialog`]'s).
pub(super) fn trap_tab(panel: &web_sys::Element, ev: &web_sys::KeyboardEvent) {
    let Some(first) = panel.query_selector(FOCUSABLE).ok().flatten() else {
        ev.prevent_default();
        return;
    };
    let last = last_focusable(panel).unwrap_or_else(|| first.clone());
    let active = document().active_element();
    let inside = active
        .as_ref()
        .is_some_and(|active| panel.contains(Some(active)));
    let past = |edge: &web_sys::Element, beyond: u16| {
        let position = |active| edge.compare_document_position(active);
        active
            .as_ref()
            .is_some_and(|active| at_edge(position(active), beyond))
    };
    let at_first = past(&first, web_sys::Node::DOCUMENT_POSITION_PRECEDING);
    let at_last = past(&last, web_sys::Node::DOCUMENT_POSITION_FOLLOWING);
    let target = match tab_wrap(ev.shift_key(), inside, at_first, at_last) {
        Some(Wrap::First) => first,
        Some(Wrap::Last) => last,
        None => return,
    };
    ev.prevent_default();
    focus(&target);
}

/// Last element of `root` (in document order) that takes the focus.
fn last_focusable(root: &web_sys::Element) -> Option<web_sys::Element> {
    last_matching(root, FOCUSABLE)
}

/// Last element inside `root` (in document order) that matches `selector`.
fn last_matching(root: &web_sys::Element, selector: &str) -> Option<web_sys::Element> {
    let mut child = root.last_element_child();
    while let Some(element) = child {
        if let Some(found) = last_matching(&element, selector) {
            return Some(found);
        }
        if element.matches(selector).unwrap_or(false) {
            return Some(element);
        }
        child = element.previous_element_sibling();
    }
    None
}

/// Whether no other modal is over `panel`: they share one `z-index`, so the
/// last one of the document is on top (a dialog that asks before an action
/// of another dialog).
pub(crate) fn on_top(panel: &web_sys::Element) -> bool {
    document()
        .body()
        .and_then(|body| last_matching(&body, "[aria-modal='true']"))
        .is_none_or(|last| last.is_same_node(Some(panel)))
}

fn focus(element: &web_sys::Element) {
    if let Some(element) = element.dyn_ref::<web_sys::HtmlElement>() {
        let _ = element.focus();
    }
}

/// While open: page scroll locked and focus moved into the panel (first
/// control of the body, else the close button). On close: scroll unlocked
/// and focus back where it was. Effects only run in the browser.
///
/// The element to give the focus back to is a browser handle (not `Send`),
/// so it lives in the effect's own state, which only exists in the browser,
/// never in reactive storage: a `StoredValue::new_local` made here during
/// the server render is a `SendWrapper` that panics when its owner is
/// cleaned up on another tokio worker, truncating the streamed page.
pub(super) fn manage_focus_and_scroll(open: Signal<bool>, panel: NodeRef<html::Div>) {
    let locked = Arc::new(AtomicBool::new(false));
    Effect::new({
        let locked = Arc::clone(&locked);
        move |state: Option<(bool, Option<web_sys::HtmlElement>)>| {
            let is_open = open.get();
            let (was_open, mut previous) = state.unwrap_or((false, None));
            if is_open && !was_open {
                previous = document()
                    .active_element()
                    .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
                lock_scroll(true);
                locked.store(true, Ordering::Relaxed);
                request_animation_frame(move || {
                    if let Some(panel) = panel.get_untracked() {
                        focus_initial(&panel);
                    }
                });
            } else if !is_open && was_open {
                lock_scroll(false);
                locked.store(false, Ordering::Relaxed);
                if let Some(previous) = previous.take() {
                    let _ = previous.focus();
                }
            }
            (is_open, previous)
        }
    });
    // Unmounted while open: release the page.
    on_cleanup(move || {
        if locked.swap(false, Ordering::Relaxed) {
            lock_scroll(false);
        }
    });
}

/// Keys pressed while the focus is outside the panel never reach the
/// dialog's own handler (e.g. after a focused submit became disabled and
/// dropped the focus to `<body>`): while open, a window listener still
/// closes on Escape and brings the focus back in on Tab. Registered from an
/// effect, so it only exists in the browser (nothing is created during the
/// server render), and removed with the drawer. With one dialog over
/// another, only the one on top answers.
pub(super) fn keys_from_outside(
    open: Signal<bool>,
    panel: NodeRef<html::Div>,
    on_close: Callback<()>,
) {
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::keydown, move |ev| {
            let Some(panel) = panel.get_untracked() else {
                return;
            };
            let inside = ev
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|node| panel.contains(Some(&node)));
            let pressed = web_sys::KeyboardEvent::key(&ev);
            let key = outside_key(&pressed, open.get_untracked(), inside);
            let free = |key: &OutsideKey| still_free(key, ev.default_prevented());
            match key.filter(|key| free(key) && on_top(&panel)) {
                Some(OutsideKey::Close) => {
                    ev.prevent_default();
                    on_close.run(());
                }
                Some(OutsideKey::Trap) => trap_tab(&panel, &ev),
                None => {}
            }
        });
        on_cleanup(move || listener.remove());
    });
}

/// Whether a key pressed while a full-screen view is on screen closes it:
/// Escape, when no menu or dialog `used` it and the view is on `top`.
fn closes_view(key: &str, used: bool, top: bool) -> bool {
    key == "Escape" && !used && top
}

/// What Escape does in a full-screen view: the answers registered for it, in
/// order, of which only the last one runs.
#[derive(Clone, Copy)]
pub(crate) struct EscapeLayer(StoredValue<Vec<(usize, Callback<()>)>>);

impl EscapeLayer {
    /// A view that `on_escape` answers for until its content does.
    pub(crate) fn new(on_escape: Callback<()>) -> Self {
        let layer = Self(StoredValue::new(Vec::new()));
        layer.answers(on_escape);
        layer
    }

    /// From now on `on_escape` answers, instead of whoever did, until the
    /// component that calls this goes.
    pub(crate) fn answers(self, on_escape: Callback<()>) {
        let id = self.0.try_update_value(|answers| {
            let id = answers.last().map_or(0, |(id, _)| id + 1);
            answers.push((id, on_escape));
            id
        });
        on_cleanup(move || {
            self.0
                .try_update_value(|answers| answers.retain(|(of, _)| Some(*of) != id));
        });
    }

    /// A key pressed, which something may have `used`, with the view on
    /// `top` or not: whether the view took it.
    pub(crate) fn press(self, key: &str, used: bool, top: bool) -> bool {
        let answer = self
            .0
            .try_with_value(|answers| answers.last().map(|(_, answer)| *answer))
            .flatten()
            .filter(|_| closes_view(key, used, top));
        if let Some(answer) = answer {
            answer.run(());
        }
        answer.is_some()
    }
}

/// Escape calls `on_escape` for the full-screen view that matches the
/// selector `view`, wherever the focus is (also on `<body>`): on the window,
/// after what is inside had the press. Call it once, from the component that
/// draws the layer.
///
/// The rule: one listener per layer, and one press closes one layer. Content
/// that arrives later and closes in another way (it asks first) does not
/// listen too: it takes over with [`EscapeLayer::answers`]. The fallback of a
/// `Suspense` is why: it is drawn even when the content is ready, and stays
/// alive, hidden, as long as the `Suspense` does, so a listener of its own
/// would answer before the content's. A press is not the layer's when a modal
/// is over it, nor when something `used` it (`preventDefault`): what it closed
/// may be gone by the time the window gets it.
pub(crate) fn escape_closes(view: &'static str, on_escape: Callback<()>) -> EscapeLayer {
    let escape = EscapeLayer::new(on_escape);
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::keydown, move |ev| {
            let layer = document().query_selector(view);
            let top = matches!(layer, Ok(Some(layer)) if on_top(&layer));
            let pressed = web_sys::KeyboardEvent::key(&ev);
            if escape.press(&pressed, ev.default_prevented(), top) {
                ev.prevent_default();
            }
        });
        on_cleanup(move || listener.remove());
    });
    escape
}

/// What takes the focus when a view goes.
#[derive(Debug, PartialEq, Eq)]
enum Back {
    /// What had it when the view came.
    Opener,
    /// What the view names instead or, if it is not there, the title of the
    /// page.
    Otherwise,
}

/// Who gets the focus back once a view went: nobody unless it is `lost`
/// (whatever took it keeps it).
fn goes_back(lost: bool, opener_there: bool) -> Option<Back> {
    match (lost, opener_there) {
        (true, true) => Some(Back::Opener),
        (true, false) => Some(Back::Otherwise),
        (false, _) => None,
    }
}

/// The element with the focus, if any does (`<body>` is none).
fn focused() -> Option<web_sys::HtmlElement> {
    document()
        .active_element()
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|el| el.tag_name() != "BODY")
}

/// For a view that is removed while it is open (the URL holds it), which
/// [`manage_focus_and_scroll`] does not see close: when it goes, the focus
/// goes back to what had it when the view came or, when that is not there
/// any more (its list was read again, the page was loaded with the view
/// open), to the first match of the selector `otherwise`; with none (a row
/// that is not on this page of its list), to the page's title. Call it from
/// the component of the view.
pub(crate) fn give_focus_back(otherwise: String) {
    Effect::new(move |_| {
        // A browser handle, made in an effect: never on the server.
        let opener = StoredValue::new_local(focused());
        let otherwise = otherwise.clone();
        on_cleanup(move || {
            let opener = opener.try_get_value().flatten();
            // Once the view is out and the page behind it is not inert.
            request_animation_frame(move || {
                let opener = opener.filter(|opener| opener.is_connected());
                match goes_back(focused().is_none(), opener.is_some()) {
                    Some(Back::Opener) => opener.iter().for_each(|opener| focus(opener)),
                    Some(Back::Otherwise) => {
                        match document().query_selector(&otherwise).ok().flatten() {
                            Some(found) => focus(&found),
                            None => focus_page_title(),
                        }
                    }
                    None => {}
                }
            });
        });
    });
}

/// Gives the focus to the title of the page (the `<h1>` of its `<main>`),
/// which does not take it until now.
fn focus_page_title() {
    if let Ok(Some(title)) = document().query_selector("main h1") {
        let _ = title.set_attribute("tabindex", "-1");
        focus(&title);
    }
}

/// For the content of a full-screen view, which may arrive after it: gives
/// the focus to the view's heading `id` (it needs `tabindex="-1"`), unless
/// the focus is in the view already or another modal is over it. Call it
/// from the component that draws the heading.
pub(crate) fn focus_heading(id: &'static str) {
    Effect::new(move |_| request_animation_frame(move || focus_in_view(id, false)));
}

/// For a view with steps: when `step` changes, gives the focus to the
/// heading `id` of the new one (it needs `tabindex="-1"`), wherever in the
/// view it was. Not when the view arrives, which is [`focus_heading`]'s.
pub(crate) fn focus_step_heading<T>(id: &'static str, step: Memo<T>)
where
    T: Send + Sync + 'static,
{
    Effect::new(move |arrived: Option<()>| {
        // Read, not only tracked: a memo nobody evaluated tells no change.
        step.with(|_| ());
        if arrived.is_some() {
            request_animation_frame(move || focus_in_view(id, true));
        }
    });
}

/// Focuses the heading `id` of the modal view on top; unless `from_inside`,
/// only when the focus is not in that view.
fn focus_in_view(id: &str, from_inside: bool) {
    let heading = document().get_element_by_id(id);
    let view = heading
        .as_ref()
        .and_then(|heading| heading.closest("[aria-modal='true']").ok().flatten());
    let (Some(heading), Some(view)) = (heading, view) else {
        return;
    };
    let active = document().active_element();
    let inside = active.is_some_and(|active| view.contains(Some(&active)));
    if (from_inside || !inside) && on_top(&view) {
        focus(&heading);
    }
}

fn focus_initial(panel: &web_sys::Element) {
    // The element the panel marks (a dialog's safe answer) or the first
    // control inside it (a field), else the first control of the body, else
    // the first one at all.
    let marked = panel
        .query_selector("[data-autofocus]")
        .ok()
        .flatten()
        .map(|marked| {
            if marked.matches(FOCUSABLE).unwrap_or(false) {
                return marked;
            }
            let inner = marked.query_selector(FOCUSABLE).ok().flatten();
            inner.unwrap_or(marked)
        });
    let in_body = || {
        panel
            .query_selector("[data-drawer-body]")
            .ok()
            .flatten()
            .and_then(|body| body.query_selector(FOCUSABLE).ok().flatten())
    };
    if let Some(target) = marked
        .or_else(in_body)
        .or_else(|| panel.query_selector(FOCUSABLE).ok().flatten())
    {
        focus(&target);
    }
}

/// The open modals that keep the page from scrolling.
static SCROLL_LOCKS: AtomicUsize = AtomicUsize::new(0);

/// Keeps the page behind from scrolling while any modal is open: closing
/// the one on top leaves it locked for the one under it.
fn lock_scroll(lock: bool) {
    let others = if lock {
        SCROLL_LOCKS.fetch_add(1, Ordering::Relaxed)
    } else {
        SCROLL_LOCKS.fetch_sub(1, Ordering::Relaxed) - 1
    };
    if others > 0 {
        return;
    }
    if let Some(body) = document().body() {
        let style = body.style();
        let _ = if lock {
            style.set_property("overflow", "hidden")
        } else {
            style.remove_property("overflow").map(|_| ())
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

    /// The leave-request drawer of colaborador.md §11, open or closed, with
    /// the submit enabled when `valid`.
    fn pedido(open: bool, valid: bool) -> String {
        render(move || {
            view! {
                <Drawer
                    open=open
                    on_close=|()| {}
                    title="Solicitar vacaciones o permisos"
                    id="pedido"
                    on_submit=|()| {}
                >
                    <DrawerSection title="¿Qué tipo de solicitud querés hacer?" id="tipo">
                        <select aria-label="tipo"></select>
                    </DrawerSection>
                    <DrawerFooter slot>
                        <DrawerSubmit valid=valid>"Enviar solicitud"</DrawerSubmit>
                    </DrawerFooter>
                </Drawer>
            }
        })
    }

    #[test]
    fn closed_drawer_renders_nothing() {
        let html = pedido(false, true);

        assert!(!html.contains("dialog"), "{html}");
        assert!(!html.contains("Solicitar vacaciones"), "{html}");
        assert!(!html.contains("Enviar solicitud"), "{html}");
        assert!(!html.contains("<div"), "{html}");
    }

    #[test]
    fn open_drawer_is_a_modal_dialog_labelled_by_its_title() {
        let html = pedido(true, true);

        let dialogs = tags_with(&html, r#"role="dialog""#);
        assert_eq!(dialogs.len(), 1, "{html}");
        let dialog = dialogs[0];
        assert_eq!(attr(dialog, "aria-modal"), Some("true"));
        assert_eq!(attr(dialog, "aria-labelledby"), Some("pedido-title"));
        assert_eq!(attr(dialog, "id"), Some("pedido"));
        assert_has_classes(
            attr(dialog, "class").unwrap(),
            "flex h-full w-full max-w-drawer flex-col bg-surface shadow-overlay",
        );
        let title = tags_with(&html, "<h2");
        assert_eq!(attr(title[0], "id"), Some("pedido-title"));
        assert!(
            html.contains(">Solicitar vacaciones o permisos</h2>"),
            "{html}"
        );
        let root = tags_with(&html, "<div")[0];
        assert_has_classes(
            attr(root, "class").unwrap(),
            "fixed inset-0 z-50 flex justify-end",
        );
    }

    #[test]
    fn open_drawer_has_overlay_close_button_scrolling_body_and_footer() {
        let html = pedido(true, true);

        let overlay = tags_with(&html, "bg-ink/50");
        assert_eq!(overlay.len(), 1, "{html}");
        assert_eq!(attr(overlay[0], "aria-hidden"), Some("true"));
        assert_has_classes(attr(overlay[0], "class").unwrap(), "absolute inset-0");
        let close = tags_with(&html, r#"aria-label="Cerrar""#);
        assert_eq!(close.len(), 1, "{html}");
        assert!(close[0].starts_with(r#"<button type="button""#), "{html}");
        assert!(html.contains(r#"data-icon="x""#), "{html}");
        let body = tags_with(&html, "data-drawer-body");
        assert_eq!(body.len(), 1, "{html}");
        assert_has_classes(attr(body[0], "class").unwrap(), "flex-1 overflow-y-auto");
        let footer = tags_with(&html, "<footer");
        assert_eq!(footer.len(), 1, "{html}");
        assert_has_classes(
            attr(footer[0], "class").unwrap(),
            "shrink-0 border-t border-line bg-surface",
        );
        // A footer whose content is conditional collapses when it is empty.
        assert_has_classes(attr(footer[0], "class").unwrap(), "empty:hidden");
        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("{needle}: {html}"))
        };
        assert!(at("<h2") < at("data-drawer-body"));
        assert!(at("data-drawer-body") < at("¿Qué tipo"));
        assert!(at("¿Qué tipo") < at("<footer"));
        assert!(at("<footer") < at("Enviar solicitud"));
        // With on_submit, body and footer live in one form.
        assert!(at("<form") < at("data-drawer-body"));
        assert!(at("Enviar solicitud") < at("</form>"));
    }

    #[test]
    fn header_is_72px_with_a_16px_semibold_title() {
        let html = pedido(true, true);

        let header = tags_with(&html, "<header")[0];
        let class = attr(header, "class").unwrap();
        assert_has_classes(class, "h-18 shrink-0 border-b border-line pl-6 pr-4");
        assert!(!class.split_whitespace().any(|c| c == "py-4"), "{class}");
        let title = tags_with(&html, "<h2")[0];
        let class = attr(title, "class").unwrap();
        assert_has_classes(class, "text-base font-semibold text-ink");
        assert!(!class.contains("text-xl"), "{class}");
        let body = tags_with(&html, "data-drawer-body")[0];
        assert_has_classes(attr(body, "class").unwrap(), "p-6");
        let dialog = tags_with(&html, r#"role="dialog""#)[0];
        assert_has_classes(attr(dialog, "class").unwrap(), "sm:rounded-l-card");
    }

    #[test]
    fn submit_stays_disabled_until_valid() {
        let invalid = pedido(true, false);
        let submit = tags_with(&invalid, r#"type="submit""#);
        assert_eq!(submit.len(), 1, "{invalid}");
        assert!(has_flag(submit[0], "disabled"), "{invalid}");
        assert_has_classes(attr(submit[0], "class").unwrap(), "w-full bg-surface-muted");

        let valid = pedido(true, true);
        let submit = tags_with(&valid, r#"type="submit""#);
        assert!(!has_flag(submit[0], "disabled"), "{valid}");
        assert_has_classes(attr(submit[0], "class").unwrap(), "w-full bg-brand-600");
    }

    #[test]
    fn submit_follows_the_valid_signal() {
        let html = render(|| {
            let valid = RwSignal::new(false);
            valid.set(true);
            view! { <DrawerSubmit valid=valid form="pedido-form">"Enviar"</DrawerSubmit> }
        });

        let submit = tags_with(&html, "<button")[0];
        assert!(!has_flag(submit, "disabled"), "{html}");
        assert_eq!(attr(submit, "form"), Some("pedido-form"));
    }

    #[test]
    fn left_drawer_is_a_sidebar_wide_panel_on_the_left() {
        let html = render(|| {
            view! {
                <Drawer open=true on_close=|()| {} title="Menú" id="menu-movil" side=DrawerSide::Left>
                    <nav aria-label="Navegación principal"></nav>
                </Drawer>
            }
        });

        let root = tags_with(&html, "<div")[0];
        assert_has_classes(
            attr(root, "class").unwrap(),
            "fixed inset-0 z-50 flex justify-start",
        );
        assert!(!attr(root, "class").unwrap().contains("justify-end"));
        let dialog = tags_with(&html, r#"role="dialog""#)[0];
        assert_eq!(attr(dialog, "aria-modal"), Some("true"));
        assert_eq!(attr(dialog, "aria-labelledby"), Some("menu-movil-title"));
        let class = attr(dialog, "class").unwrap();
        assert_has_classes(
            class,
            "flex h-full w-full max-w-sidebar flex-col bg-surface",
        );
        assert!(!class.contains("max-w-drawer"), "{class}");
        assert_eq!(
            tags_with(&html, r#"aria-label="Cerrar""#).len(),
            1,
            "{html}"
        );
    }

    #[test]
    fn drawer_without_on_submit_has_no_form() {
        let html = render(|| {
            view! {
                <Drawer open=true on_close=|()| {} title="Detalle">
                    <p>"Contenido"</p>
                </Drawer>
            }
        });

        assert!(!html.contains("<form"), "{html}");
        assert!(
            !html.contains("<footer"),
            "no footer without the slot: {html}"
        );
        assert!(html.contains(">Contenido</p>"), "{html}");
        let dialog = tags_with(&html, r#"role="dialog""#)[0];
        let title_id = attr(dialog, "aria-labelledby").unwrap();
        assert!(!title_id.is_empty());
        assert_eq!(attr(tags_with(&html, "<h2")[0], "id"), Some(title_id));
    }

    #[test]
    fn section_is_a_grey_question_block() {
        let html = render(|| {
            view! {
                <DrawerSection title="¿Desde cuándo?" help="Primer día de la licencia" id="desde">
                    <input aria-label="desde"/>
                </DrawerSection>
            }
        });

        let section = tags_with(&html, "<section")[0];
        assert_eq!(attr(section, "aria-labelledby"), Some("desde-title"));
        assert_has_classes(
            attr(section, "class").unwrap(),
            "rounded-card bg-surface-muted p-4",
        );
        assert!(html.contains(r#"<h3 id="desde-title""#), "{html}");
        let heading = tags_with(&html, "<h3")[0];
        assert_has_classes(
            attr(heading, "class").unwrap(),
            "text-base font-semibold text-ink",
        );
        assert_has_classes(attr(section, "class").unwrap(), "gap-2");
        assert!(html.contains(">¿Desde cuándo?</h3>"), "{html}");
        assert!(html.contains(">Primer día de la licencia</p>"), "{html}");
        assert!(html.find("</h3>").unwrap() < html.find("<input").unwrap());
    }

    #[test]
    fn untitled_section_has_no_heading() {
        let html = render(|| view! { <DrawerSection>"campo"</DrawerSection> });
        assert!(!html.contains("<h3"), "{html}");
        assert!(!html.contains("aria-labelledby"), "{html}");
    }

    #[test]
    fn keys_pressed_outside_the_open_panel_still_close_or_return_to_it() {
        assert_eq!(outside_key("Escape", true, false), Some(OutsideKey::Close));
        assert_eq!(outside_key("Tab", true, false), Some(OutsideKey::Trap));
        // The dialog's own handler takes keys pressed inside it.
        assert_eq!(outside_key("Escape", true, true), None);
        assert_eq!(outside_key("Tab", true, true), None);
        // Closed: the page's keys are its own.
        assert_eq!(outside_key("Escape", false, false), None);
        assert_eq!(outside_key("Tab", false, false), None);
        assert_eq!(outside_key("Enter", true, false), None);
    }

    #[test]
    fn the_press_that_opened_a_dialog_does_not_close_it() {
        // Escape in the wizard: it opened the question and used the press.
        assert!(!still_free(&OutsideKey::Close, true));
        // The next one, which nothing used, closes it.
        assert!(still_free(&OutsideKey::Close, false));
        // Tab comes back into the dialog as before.
        assert!(still_free(&OutsideKey::Trap, true));
        assert!(still_free(&OutsideKey::Trap, false));
    }

    #[test]
    fn escape_closes_a_view_unless_something_over_it_took_it() {
        assert!(closes_view("Escape", false, true));
        // It closed a menu of the view, or answered a question.
        assert!(!closes_view("Escape", true, true));
        // A dialog is over the view: it is the dialog's.
        assert!(!closes_view("Escape", false, false));
        for key in ["Tab", "Enter", "e"] {
            assert!(!closes_view(key, false, true), "{key}");
        }
    }

    /// An answer that writes down `name` each time it runs.
    fn noting(log: RwSignal<Vec<&'static str>>, name: &'static str) -> Callback<()> {
        Callback::new(move |()| log.update(|log| log.push(name)))
    }

    #[test]
    fn only_the_content_answers_escape_once_it_arrives() {
        let root = Owner::new();
        root.set();
        let log = RwSignal::new(Vec::new());
        let page = root.child();
        let layer = page.with(|| EscapeLayer::new(noting(log, "loading")));
        assert!(layer.press("Escape", false, true));
        assert_eq!(log.get_untracked(), ["loading"]);

        // The content arrives; what was there while it loaded stays alive.
        let content = page.child();
        content.with(|| layer.answers(noting(log, "content")));
        log.set(Vec::new());
        assert!(layer.press("Escape", false, true));
        assert_eq!(log.get_untracked(), ["content"]);

        // Replaced by another one: the one that went never answers again,
        // whichever comes first.
        let next = page.child();
        next.with(|| layer.answers(noting(log, "next")));
        content.cleanup();
        log.set(Vec::new());
        assert!(layer.press("Escape", false, true));
        assert_eq!(log.get_untracked(), ["next"]);
        next.cleanup();
        log.set(Vec::new());
        assert!(layer.press("Escape", false, true));
        assert_eq!(log.get_untracked(), ["loading"]);

        // The view closed: nobody.
        page.cleanup();
        log.set(Vec::new());
        assert!(!layer.press("Escape", false, true));
        assert!(log.get_untracked().is_empty());
    }

    #[test]
    fn one_escape_closes_only_the_dialog_over_a_view() {
        let root = Owner::new();
        root.set();
        let log = RwSignal::new(Vec::new());
        let layer = EscapeLayer::new(noting(log, "view"));
        // The dialog's own listener, with the focus outside it.
        let dialog = |used: bool| {
            outside_key("Escape", true, false).is_some_and(|key| still_free(&key, used))
        };
        // The view's listener runs first: the dialog is over it.
        let used = layer.press("Escape", false, false);
        assert!(!used && dialog(used));
        // The dialog's runs first: it is gone by then, but used the press.
        assert!(dialog(false));
        assert!(!layer.press("Escape", true, true));
        assert!(log.get_untracked().is_empty());
        // The next press is the view's, and opens no second answer.
        assert!(layer.press("Escape", false, true));
        assert!(!dialog(true));
        assert_eq!(log.get_untracked(), ["view"]);
    }

    #[test]
    fn a_view_that_goes_gives_the_focus_back_to_what_opened_it() {
        assert_eq!(goes_back(true, true), Some(Back::Opener));
        // Drawn again meanwhile, or there was none (a full load).
        assert_eq!(goes_back(true, false), Some(Back::Otherwise));
        // Something else has the focus by then: it keeps it.
        assert_eq!(goes_back(false, true), None);
        assert_eq!(goes_back(false, false), None);
    }

    #[test]
    fn tab_wraps_at_the_edges_of_the_dialog() {
        assert_eq!(tab_wrap(false, true, false, true), Some(Wrap::First));
        assert_eq!(tab_wrap(true, true, true, false), Some(Wrap::Last));
        assert_eq!(tab_wrap(false, true, true, false), None);
        assert_eq!(tab_wrap(true, true, false, true), None);
        assert_eq!(tab_wrap(false, false, false, false), Some(Wrap::First));
        assert_eq!(tab_wrap(true, false, false, false), Some(Wrap::Last));
    }

    /// The focus may be in something that Tab does not reach (a row that
    /// «Cargar más» brought, a title): past the last one that it does, or
    /// before the first, it wraps too; between them, the browser moves it.
    #[test]
    fn tab_wraps_from_what_is_past_the_edges_of_its_order() {
        const SAME: u16 = 0;
        const BEFORE: u16 = web_sys::Node::DOCUMENT_POSITION_PRECEDING;
        const AFTER: u16 = web_sys::Node::DOCUMENT_POSITION_FOLLOWING;
        const AROUND: u16 = BEFORE | web_sys::Node::DOCUMENT_POSITION_CONTAINS;
        const INSIDE: u16 = AFTER | web_sys::Node::DOCUMENT_POSITION_CONTAINED_BY;
        // Where the focus is from the first and from the last, and what Tab
        // and Shift+Tab do.
        for (from_first, from_last, tab, shift_tab) in [
            (SAME, BEFORE, None, Some(Wrap::Last)),
            (AFTER, SAME, Some(Wrap::First), None),
            (SAME, SAME, Some(Wrap::First), Some(Wrap::Last)),
            (AFTER, BEFORE, None, None),
            // A row after the last button, and in a list that takes the focus.
            (AFTER, AFTER, Some(Wrap::First), None),
            (AFTER, INSIDE, Some(Wrap::First), None),
            // The title, before the first button; what has every one in it.
            (BEFORE, BEFORE, None, Some(Wrap::Last)),
            (AROUND, AROUND, None, Some(Wrap::Last)),
        ] {
            let at_first = at_edge(from_first, BEFORE);
            let at_last = at_edge(from_last, AFTER);
            let places = format!("{from_first} {from_last}");
            assert_eq!(tab_wrap(false, true, at_first, at_last), tab, "{places}");
            assert_eq!(
                tab_wrap(true, true, at_first, at_last),
                shift_tab,
                "{places}"
            );
        }
    }

    #[test]
    fn a_wide_drawer_is_a_right_panel_up_to_1024_px() {
        let html = render(|| {
            view! {
                <Drawer open=true on_close=|()| {} title="Permisos sobre el equipo" side=DrawerSide::Wide>
                    "cuerpo"
                </Drawer>
            }
        });
        let dialog = tags_with(&html, r#"role="dialog""#)[0];
        assert_has_classes(
            attr(dialog, "class").unwrap(),
            "max-w-5xl sm:rounded-l-card",
        );
        assert!(!attr(dialog, "class").unwrap().contains("max-w-drawer"));
        let root = tags_with(&html, "<div")[0];
        assert_has_classes(
            attr(root, "class").unwrap(),
            "fixed inset-0 z-50 flex justify-end",
        );
    }
}

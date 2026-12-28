//! Where the focus goes in the Muro and in Noticias once what had it is
//! gone: reading the feed again builds every card again, and a button leaves
//! with what it did. The reader stays where they were: the page only scrolls
//! when what takes the focus is out of sight.

use leptos::prelude::{document, window};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Function, Object, Reflect};
use leptos::web_sys::HtmlElement;
use uuid::Uuid;

use super::target::card_id;

/// How much of the top of the window the bar of the shell covers
/// (`--spacing-topbar`), in pixels.
const TOP_BAR: f64 = 72.0;

/// Gives the focus to the element `id`, if it is there.
pub(super) fn focus(id: &str) {
    if let Some(element) = element(id) {
        if !in_sight(&element) || focus_in_place(&element).is_none() {
            let _ = element.focus();
        }
    }
}

/// [`focus`], unless something else has it: whoever went on somewhere else
/// meanwhile is not taken from there.
pub(super) fn focus_back(id: &str) {
    let elsewhere = document()
        .active_element()
        .is_some_and(|element| element.tag_name() != "BODY");
    if !elsewhere {
        focus(id);
    }
}

/// The first of `posts` whose card is in sight.
pub(super) fn first_in_sight(posts: &[Uuid]) -> Option<Uuid> {
    let mut posts = posts.iter().copied();
    posts.find(|post| element(&card_id(*post)).is_some_and(|card| in_sight(&card)))
}

fn element(id: &str) -> Option<HtmlElement> {
    document().get_element_by_id(id)?.dyn_into().ok()
}

fn in_sight(element: &HtmlElement) -> bool {
    let edges = || {
        let rect = method(element, "getBoundingClientRect")?
            .call0(element)
            .ok()?;
        let edge = |name: &str| Reflect::get(&rect, &name.into()).ok()?.as_f64();
        let height = window().inner_height().ok()?.as_f64()?;
        Some(overlaps(edge("top")?, edge("bottom")?, height))
    };
    edges().unwrap_or(false)
}

/// Whether something from `top` to `bottom` shows in a window of `height`,
/// under the bar. Nothing hidden does: it has no height.
fn overlaps(top: f64, bottom: f64, height: f64) -> bool {
    top < bottom && bottom > TOP_BAR && top < height
}

/// `focus({ preventScroll: true })`, through `Reflect`, so no extra `web-sys`
/// feature is needed; `None` when it cannot be asked.
fn focus_in_place(element: &HtmlElement) -> Option<()> {
    let options = Object::new();
    Reflect::set(&options, &"preventScroll".into(), &JsValue::TRUE).ok()?;
    method(element, "focus")?.call1(element, &options).ok()?;
    Some(())
}

fn method(target: &JsValue, name: &str) -> Option<Function> {
    Reflect::get(target, &name.into()).ok()?.dyn_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_shows_under_the_bar_is_in_sight() {
        for (top, bottom, seen) in [
            (300.0, 344.0, true),
            // Taller than the window, and cut by either edge.
            (-500.0, 2000.0, true),
            (-100.0, 90.0, true),
            (880.0, 1200.0, true),
            // Above, under the bar, below and hidden.
            (-400.0, -100.0, false),
            (10.0, 60.0, false),
            (900.0, 1200.0, false),
            (0.0, 0.0, false),
        ] {
            assert_eq!(overlaps(top, bottom, 900.0), seen, "{top} {bottom}");
        }
    }
}

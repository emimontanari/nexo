//! Where the focus goes in the Muro and in Noticias once what had it is
//! gone: reading the feed again builds again the cards that changed, and a
//! button leaves with what it did. The reader stays where they were: what an
//! action gives the focus to only takes it when they did not go somewhere
//! else meanwhile ([`next`]), and the page only scrolls when it is out of
//! sight.

use std::iter::successors;

use leptos::prelude::{document, request_animation_frame, window, Effect};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Array, Function, Object, Reflect};
use leptos::web_sys::{Element, HtmlElement};
use uuid::Uuid;

use super::target::card_id;

/// How much of the top of the window the bar of the shell covers
/// (`--spacing-topbar`), in pixels.
pub(super) const TOP_BAR: f64 = 72.0;

/// What has the focus, for it to be found once the cards are built again.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Held {
    /// Its id, when it has one.
    pub id: Option<String>,
    /// The ids of what it is in, the closest first.
    pub within: Vec<String>,
    /// What is selected of its text, from and to: the same place twice when
    /// it is only the caret.
    pub selected: Option<(u32, u32)>,
}

impl Held {
    /// Whether it is the element `id` or something in it.
    pub fn is_in(&self, id: &str) -> bool {
        self.id.iter().chain(&self.within).any(|of| of == id)
    }
}

/// What an action gives the focus to once it is done.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Awaited {
    /// Its id.
    pub id: String,
    /// That of the control the action came from, when it is another one.
    pub from: Option<String>,
}

/// Who has the focus once the cards are built again.
#[derive(Debug, PartialEq)]
pub(super) enum Focus {
    /// What had it: the same control, with the same selection, wherever the
    /// page is.
    Stays(Held),
    /// The same, which is what the action gives it to: in sight.
    Returns(Held),
    /// The element of this id.
    Goes(String),
    /// The element of this id, and the page does not move: the title of the
    /// one the reader arrived at, or the text of what they just sent.
    Arrives(String),
}

/// Who has the focus on arriving at the element `id`, found in `held` (none:
/// nowhere, as what took the reader there is gone).
fn arriving(id: &str, held: Option<Held>) -> Option<Focus> {
    held.is_none().then(|| Focus::Arrives(id.to_owned()))
}

/// Who has the focus after an action that gives it to `awaited`, when its
/// answer finds it in `held` (none: nowhere).
pub(super) fn next(awaited: Option<Awaited>, held: Option<Held>) -> Option<Focus> {
    let Some(held) = held else {
        return awaited.map(|awaited| Focus::Goes(awaited.id));
    };
    match awaited {
        Some(awaited) if held.id.as_ref() == Some(&awaited.id) => Some(Focus::Returns(held)),
        Some(Awaited { id, from }) if from.is_some() && from == held.id => Some(Focus::Goes(id)),
        _ => Some(Focus::Stays(held)),
    }
}

/// What has the focus now: nothing when it is nowhere, or in a control that
/// was disabled with it, which cannot be used.
pub(super) fn held() -> Option<Held> {
    let active = document().active_element()?;
    if active.tag_name() == "BODY" || active.matches(":disabled").unwrap_or(false) {
        return None;
    }
    let id = |element: Element| Some(element.id()).filter(|id| !id.is_empty());
    let place = |name: &str| {
        let place = Reflect::get(&active, &name.into()).ok()?.as_f64()?;
        Some(place as u32)
    };
    Some(Held {
        selected: place("selectionStart").zip(place("selectionEnd")),
        within: successors(active.parent_element(), |of| of.parent_element())
            .filter_map(id)
            .collect(),
        id: id(active.clone()),
    })
}

/// Gives the focus to who has it now, once the cards are on the page.
pub(super) fn give(to: Option<Focus>) {
    match to {
        Some(Focus::Stays(held)) => restore(&held, |element| {
            let _ = focus_in_place(element);
        }),
        Some(Focus::Returns(held)) => restore(&held, focus_in_sight),
        Some(Focus::Goes(id)) => focus(&id),
        Some(Focus::Arrives(id)) => focus_still(&id),
        None => {}
    }
}

/// Gives the focus to `title`, the id of that of the page being built, once
/// it is there ([`arriving`]).
pub(super) fn arrive(title: &'static str) {
    // Only the browser runs it.
    Effect::new(move |_| take_lost(title));
}

/// Gives the focus to the element `id` once what is being drawn is in the
/// page, if nothing else has it by then, without moving the page
/// ([`arriving`]).
pub(super) fn take_lost(id: &'static str) {
    request_animation_frame(move || give(arriving(id, held())));
}

/// Gives the focus back, as `focus` does, to what had it, when it was built
/// again; when it is not there any more, to the closest of what it was in.
fn restore(held: &Held, focus: impl Fn(&HtmlElement)) {
    if !is_nowhere() {
        return;
    }
    for id in held.id.iter().chain(&held.within) {
        let Some(element) = element(id) else {
            continue;
        };
        focus(&element);
        if is_nowhere() {
            continue;
        }
        if let (true, Some((from, to))) = (held.id.as_ref() == Some(id), held.selected) {
            let range = Array::of2(&from.into(), &to.into());
            let _ = method(&element, "setSelectionRange").map(|set| set.apply(&element, &range));
        }
        return;
    }
}

/// Whether nothing has the focus.
fn is_nowhere() -> bool {
    let active = document().active_element();
    active.is_none_or(|element| element.tag_name() == "BODY")
}

/// Gives the focus to the element `id`, if it is there, without moving the
/// page.
pub(super) fn focus_still(id: &str) {
    if let Some(element) = element(id) {
        let _ = focus_in_place(&element);
    }
}

/// Whether what opens beside the element `id`, `height` tall, goes over it
/// ([`goes_over`]).
pub(super) fn opens_over(id: &str, height: f64) -> bool {
    let edges = element(id).and_then(|element| edges(&element));
    edges.is_some_and(|(top, bottom, window)| goes_over(top, bottom, window, height))
}

/// Whether what opens beside something from `top` to `bottom`, `height`
/// tall, goes over it in a window of `window`: it does not fit under it, and
/// there is more room over it.
fn goes_over(top: f64, bottom: f64, window: f64, height: f64) -> bool {
    let (over, under) = (top - TOP_BAR, window - bottom);
    under < height && over > under
}

/// Gives the focus to the element `id`, if it is there.
pub(super) fn focus(id: &str) {
    if let Some(element) = element(id) {
        focus_in_sight(&element);
    }
}

/// [`focus`], once what is being drawn is in the page.
pub(super) fn after_drawn(id: impl Into<String>) {
    let id = id.into();
    request_animation_frame(move || focus(&id));
}

/// Gives the focus to `element`, and moves the page to it only when it is out
/// of sight.
fn focus_in_sight(element: &HtmlElement) {
    if !in_sight(element) || focus_in_place(element).is_none() {
        let _ = element.focus();
    }
}

/// [`focus`], unless something else has it: whoever went on somewhere else
/// meanwhile is not taken from there.
pub(super) fn focus_back(id: &str) {
    if is_nowhere() {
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
    edges(element).is_some_and(|(top, bottom, window)| overlaps(top, bottom, window))
}

/// Where `element` starts and ends in the window, and the height of that.
fn edges(element: &HtmlElement) -> Option<(f64, f64, f64)> {
    let rect = method(element, "getBoundingClientRect")?
        .call0(element)
        .ok()?;
    let edge = |name: &str| Reflect::get(&rect, &name.into()).ok()?.as_f64();
    let height = window().inner_height().ok()?.as_f64()?;
    Some((edge("top")?, edge("bottom")?, height))
}

/// Whether something from `top` to `bottom` shows in a window of `height`,
/// under the bar. Nothing hidden does: it has no height.
fn overlaps(top: f64, bottom: f64, height: f64) -> bool {
    top < bottom && bottom > TOP_BAR && top < height
}

/// Whether half of `element` is in sight ([`half_shows`]).
pub(super) fn half_in_sight(element: &HtmlElement) -> bool {
    edges(element).is_some_and(|(top, bottom, window)| half_shows(top, bottom, window))
}

/// Whether half of something from `top` to `bottom` shows in a window of
/// `height`, under the bar; of something taller than that, whether it fills
/// half of it.
fn half_shows(top: f64, bottom: f64, height: f64) -> bool {
    let shows = bottom.min(height) - top.max(TOP_BAR);
    let whole = (bottom - top).min(height - TOP_BAR);
    overlaps(top, bottom, height) && shows >= whole / 2.0
}

/// `focus({ preventScroll: true })`, through `Reflect`, so no extra `web-sys`
/// feature is needed; `None` when it cannot be asked.
fn focus_in_place(element: &HtmlElement) -> Option<()> {
    let options = Object::new();
    Reflect::set(&options, &"preventScroll".into(), &JsValue::TRUE).ok()?;
    method(element, "focus")?.call1(element, &options).ok()?;
    Some(())
}

pub(super) fn method(target: &JsValue, name: &str) -> Option<Function> {
    Reflect::get(target, &name.into()).ok()?.dyn_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The control `id`, in the card of `post`, with the caret in `at`.
    fn held(id: Option<&str>, post: &str, at: Option<u32>) -> Held {
        Held {
            id: id.map(str::to_owned),
            within: vec![post.to_owned()],
            selected: at.map(|at| (at, at)),
        }
    }

    /// Reacting on the card B while a comment is written on the card A: the
    /// focus stays in the field, with its caret; and the same in any other
    /// control the reader went to meanwhile. It only goes to what the action
    /// gives it to from nowhere, or from where the action came from.
    #[test]
    fn the_focus_goes_back_only_if_the_reader_did_not_take_it_elsewhere() {
        let awaited = |from: Option<&str>| {
            Some(Awaited {
                id: "b-reaccionar".into(),
                from: from.map(str::to_owned),
            })
        };
        let goes = Some(Focus::Goes("b-reaccionar".into()));
        let counter = "b-me-gusta";
        // Nowhere, or where the action came from.
        assert_eq!(next(awaited(None), None), goes);
        assert_eq!(next(awaited(Some(counter)), None), goes);
        let from = held(Some(counter), "b", None);
        assert_eq!(next(awaited(Some(counter)), Some(from.clone())), goes);
        // Elsewhere: a field of a comment or of a reply, an editor, and any
        // other control, with an id or without one, of that card too.
        for other in [
            held(Some("a-comentario"), "a", Some(7)),
            held(Some("a-respuesta"), "a", Some(0)),
            held(Some("publicacion-editar-texto"), "b", Some(40)),
            held(Some("b-comentario"), "b", Some(3)),
            held(Some("b-comentarios-cuenta"), "b", None),
            held(None, "publicacion-eliminar", None),
            from,
        ] {
            let stays = Some(Focus::Stays(other.clone()));
            assert_eq!(next(awaited(None), Some(other.clone())), stays);
            // And when nothing takes it.
            assert_eq!(next(None, Some(other)), stays);
        }
        // Where it goes already, the caret stays too.
        let there = held(Some("b-reaccionar"), "b", Some(5));
        let returns = Some(Focus::Returns(there.clone()));
        assert_eq!(next(awaited(Some(counter)), Some(there)), returns);
        assert_eq!(next(None, None), None);
    }

    /// The title takes it from nowhere, and the page stays where it is;
    /// whoever is in a control by then stays there.
    #[test]
    fn the_title_takes_the_focus_on_arriving() {
        let title = Some(Focus::Arrives("titulo".into()));
        assert_eq!(arriving("titulo", None), title);
        let menu = held(Some("menu"), "barra", None);
        assert_eq!(arriving("titulo", Some(menu)), None);
    }

    /// The picker, of 84 px, opens under its button as the design draws it,
    /// and over it when it would not fit there.
    #[test]
    fn it_opens_over_when_there_is_no_room_under() {
        for (top, bottom, window, over) in [
            (300.0, 332.0, 900.0, false),
            (770.0, 816.0, 900.0, false),
            // 30 and 60 px from the edge of either window.
            (838.0, 870.0, 900.0, true),
            (808.0, 840.0, 900.0, true),
            (770.0, 814.0, 844.0, true),
            (740.0, 784.0, 844.0, true),
            // In a window too short for either, where there is more room.
            (80.0, 112.0, 180.0, false),
            (120.0, 152.0, 180.0, true),
        ] {
            assert_eq!(goes_over(top, bottom, window, 84.0), over, "{top} {window}");
        }
    }

    /// In a window of 872 px, 800 under the bar.
    #[test]
    fn half_of_it_is_in_sight_or_it_fills_half_of_the_window() {
        for (top, bottom, seen) in [
            (300.0, 500.0, true),
            // Cut by the lower edge, by the bar, and by less or more of half.
            (772.0, 972.0, true),
            (773.0, 973.0, false),
            (-28.0, 172.0, true),
            (-29.0, 171.0, false),
            // Taller than the window.
            (100.0, 3000.0, true),
            (-2000.0, 3000.0, true),
            (472.0, 3000.0, true),
            (473.0, 3000.0, false),
            (-3000.0, 471.0, false),
            // Out of sight, and hidden.
            (-400.0, -100.0, false),
            (900.0, 1000.0, false),
            (0.0, 0.0, false),
            (300.0, 300.0, false),
        ] {
            assert_eq!(half_shows(top, bottom, 872.0), seen, "{top} {bottom}");
        }
    }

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

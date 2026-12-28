//! What the reader had on screen, in the Muro and in Noticias (T9 of
//! `odd/tasks/muro-interaccion.md`; S4 and S12): a publication counts as
//! viewed once half of its card, or of the window when the card is taller,
//! was in sight for a second ([`Watch`]). It is said to the server
//! ([`crate::comms::record_views`]), which has the last word, once per
//! publication since the page was opened and several at a time. Nothing on
//! the page waits for it nor changes with it, and when it cannot be said
//! nothing is shown: it goes with the next one.
//!
//! The page holds [`SeenUi`], outside the feed: a card that is built again
//! is not said twice.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use leptos::html;
use leptos::prelude::*;
use leptos::wasm_bindgen::closure::Closure;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Array, Function, Object, Reflect};
use leptos::web_sys::HtmlElement;
use uuid::Uuid;

use super::focus::{half_in_sight, method, TOP_BAR};
use crate::comms::{record_views, PostView, RECORD_VIEWS_MAX};

/// How long a card is in sight before it counts.
const IN_SIGHT: Duration = Duration::from_secs(1);

/// How long the first one waits for others to be said with it.
const GATHERED: Duration = Duration::from_secs(1);

/// The publications that were on screen since the page was opened.
#[derive(Clone, Copy)]
pub(crate) struct SeenUi {
    noted: StoredValue<HashSet<Uuid>>,
    /// Those of them that the server was not told of yet.
    waiting: StoredValue<Vec<Uuid>>,
    /// Whether some are on their way.
    sending: StoredValue<bool>,
}

impl SeenUi {
    pub fn new() -> Self {
        Self {
            noted: StoredValue::new(HashSet::new()),
            waiting: StoredValue::new(Vec::new()),
            sending: StoredValue::new(false),
        }
    }

    /// For the card of `post`: once it is on the page, it is followed until
    /// it leaves, if whether its reader viewed it is still to be known.
    pub fn follow(self, post: &PostView) -> NodeRef<html::Article> {
        let (id, unseen) = (post.id, post.unseen);
        let node = NodeRef::<html::Article>::new();
        // What it returns lives as long as the card: it is dropped with it.
        Effect::new(move |_: Option<Option<Watch>>| {
            // The card may be gone by the time this runs.
            let card = node.try_get().flatten()?;
            if self.follows(id, unseen) {
                Watch::new(self, id, card)
            } else {
                None
            }
        });
        node
    }

    /// Whether the card of `post` is followed: the feed says that its
    /// reader's view is still to be recorded, which it never says to its
    /// author, and it was not on screen since the page was opened.
    fn follows(self, post: Uuid, unseen: bool) -> bool {
        unseen && !self.is_noted(post)
    }

    /// Whether `post` was on screen already, or the page left.
    fn is_noted(self, post: Uuid) -> bool {
        self.noted
            .try_with_value(|noted| noted.contains(&post))
            .unwrap_or(true)
    }

    /// `post` was on screen: whether that is news.
    fn note(self, post: Uuid) -> bool {
        let new = self.noted.try_update_value(|noted| noted.insert(post));
        if new != Some(true) {
            return false;
        }
        self.waiting.update_value(|waiting| waiting.push(post));
        true
    }

    /// `post` was on screen: it is said, with those that follow it closely.
    fn was_seen(self, post: Uuid) {
        if self.note(post) {
            set_timeout(move || self.send(), GATHERED);
        }
    }

    /// Those to say now: nothing while others are on their way.
    fn take(self) -> Option<Vec<Uuid>> {
        if self.sending.try_get_value()? {
            return None;
        }
        let batch: Vec<Uuid> = self.waiting.try_update_value(|waiting| {
            let size = waiting.len().min(RECORD_VIEWS_MAX);
            waiting.drain(..size).collect()
        })?;
        if batch.is_empty() {
            return None;
        }
        self.sending.set_value(true);
        Some(batch)
    }

    /// `batch` was `saved`, or could not be: then it waits for the next one
    /// to be seen. Whether to go on with those that came meanwhile.
    fn answered(self, batch: Vec<Uuid>, saved: bool) -> bool {
        // The page may be gone.
        if self.sending.try_set_value(false).is_some() {
            return false;
        }
        if !saved {
            self.waiting
                .update_value(|waiting| drop(waiting.splice(..0, batch)));
        }
        saved
    }

    fn send(self) {
        let Some(batch) = self.take() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let saved = record_views(batch.clone()).await.is_ok();
            if self.answered(batch, saved) {
                self.send();
            }
        });
    }
}

/// A card being followed in the browser, until this is dropped.
struct Watch {
    /// The `IntersectionObserver`, which calls `_moved` as more or less of
    /// the card shows.
    observer: JsValue,
    _moved: Closure<dyn FnMut()>,
    timer: Timer,
}

/// What ends the second a card has been in sight for, while it is.
type Timer = Rc<Cell<Option<TimeoutHandle>>>;

impl Watch {
    /// Follows `card`, of `post`; `None` where it cannot be.
    fn new(ui: SeenUi, post: Uuid, card: HtmlElement) -> Option<Self> {
        let timer = Timer::default();
        let moved = Closure::<dyn FnMut()>::new({
            let (card, timer) = (card.clone(), timer.clone());
            move || {
                if ui.is_noted(post) || !half_in_sight(&card) {
                    stop(&timer);
                } else if timer.get().is_none() {
                    start(ui, post, &timer);
                }
            }
        });
        Some(Self {
            observer: observe(&card, &moved)?,
            _moved: moved,
            timer,
        })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        stop(&self.timer);
        // The second one, so nothing it still had to say calls `_moved`.
        for name in ["disconnect", "takeRecords"] {
            let _ = method(&self.observer, name).map(|end| end.call0(&self.observer));
        }
    }
}

fn stop(timer: &Timer) {
    if let Some(handle) = timer.take() {
        handle.clear();
    }
}

/// Counts `post` as seen in a second, unless `timer` is stopped before. In a
/// tab that nobody looks at, it starts again.
fn start(ui: SeenUi, post: Uuid, timer: &Timer) {
    let ends = {
        let timer = timer.clone();
        move || {
            timer.set(None);
            if document().hidden() {
                start(ui, post, &timer);
            } else {
                ui.was_seen(post);
            }
        }
    };
    timer.set(set_timeout_with_handle(ends, IN_SIGHT).ok());
}

/// Calls `moved` now and each time another twentieth of `card` shows or
/// hides, under the bar. Through `Reflect`, so no extra `web-sys` feature is
/// needed.
fn observe(card: &HtmlElement, moved: &Closure<dyn FnMut()>) -> Option<JsValue> {
    let observer: Function = Reflect::get(&window(), &"IntersectionObserver".into())
        .ok()?
        .dyn_into()
        .ok()?;
    let parts: Array = (0..=20)
        .map(|n| JsValue::from_f64(f64::from(n) / 20.0))
        .collect();
    let options = Object::new();
    for (name, value) in [
        ("threshold", parts.into()),
        ("rootMargin", format!("-{TOP_BAR}px 0px 0px 0px").into()),
    ] {
        Reflect::set(&options, &name.into(), &value).ok()?;
    }
    let observer = Reflect::construct(&observer, &Array::of2(moved.as_ref(), &options)).ok()?;
    method(&observer, "observe")?.call1(&observer, card).ok()?;
    Some(observer)
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn ids(range: impl IntoIterator<Item = usize>) -> Vec<Uuid> {
        range
            .into_iter()
            .map(|n| Uuid::from_u128(n as u128))
            .collect()
    }

    /// Runs `test` with nothing seen yet.
    fn page(test: impl FnOnce(SeenUi)) {
        Owner::new().with(|| test(SeenUi::new()));
    }

    /// Each is said once, with those seen until then, and the next ones only
    /// once the server answered.
    #[test]
    fn each_is_said_once_with_those_around_it() {
        page(|ui| {
            assert_eq!(ui.take(), None);
            for post in ids([1, 2]) {
                assert!(ui.note(post));
                assert!(!ui.note(post), "again, before it is said");
            }
            let first = ui.take().expect("to say");
            assert_eq!(first, ids([1, 2]));
            assert!(ui.note(ids([3])[0]));
            assert!(!ui.note(first[0]), "again, on its way");
            assert_eq!(ui.take(), None, "one request at a time");
            assert!(ui.answered(first.clone(), true));
            assert!(!ui.note(first[0]), "again, once said");
            assert_eq!(ui.take(), Some(ids([3])));
            ui.answered(ids([3]), true);
            assert_eq!(ui.take(), None);
        });
    }

    /// Only what the feed marks is followed, never what it does not (one's
    /// own, or viewed before), and only until it was on screen: its card
    /// built again is not, whether it was said or could not be.
    #[test]
    fn only_what_is_still_to_be_seen_is_followed() {
        page(|ui| {
            for (post, saved) in ids([1, 2]).into_iter().zip([true, false]) {
                assert!(!ui.follows(post, false));
                assert!(ui.follows(post, true));
                ui.note(post);
                assert!(!ui.follows(post, true), "on screen");
                let batch = ui.take().expect("to say");
                ui.answered(batch, saved);
                assert!(!ui.follows(post, true), "{saved}");
            }
        });
    }

    /// What could not be said goes with the next one that is seen, and not
    /// before.
    #[test]
    fn what_could_not_be_said_goes_with_the_next_one() {
        page(|ui| {
            for post in ids([1, 2]) {
                ui.note(post);
            }
            let first = ui.take().expect("to say");
            assert!(!ui.answered(first.clone(), false), "not on its own");
            assert!(!ui.note(first[0]), "it is known already");
            ui.note(ids([3])[0]);
            assert_eq!(ui.take(), Some(ids([1, 2, 3])));
        });
    }

    /// Never more than the server takes at once.
    #[test]
    fn many_go_in_several_requests() {
        page(|ui| {
            let all = ids(0..RECORD_VIEWS_MAX + 5);
            for post in &all {
                ui.note(*post);
            }
            let (first, rest) = all.split_at(RECORD_VIEWS_MAX);
            assert_eq!(ui.take().as_deref(), Some(first));
            assert!(ui.answered(first.to_vec(), true), "it goes on");
            assert_eq!(ui.take().as_deref(), Some(rest));
        });
    }

    /// Of a page that left, nothing is said nor noted.
    #[test]
    fn once_the_page_left_nothing_is_said() {
        let owner = Owner::new();
        let ui = owner.with(SeenUi::new);
        let post = ids([1])[0];
        ui.note(post);
        let batch = ui.take().expect("to say");
        owner.cleanup();
        drop(owner);
        assert!(ui.is_noted(post));
        assert!(!ui.note(ids([2])[0]));
        assert!(!ui.answered(batch, true));
        assert_eq!(ui.take(), None);
    }
}

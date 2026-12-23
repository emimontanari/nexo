//! The view over the canvas of the organigrama (T5 of
//! `odd/tasks/personas.md`; S4 and S9; `design/personas/03-organigrama.html`):
//! the zoom and its limits, "Ver todo", centring a card, and the search,
//! as pure functions the page calls.
//!
//! The canvas scrolls natively; the zoom scales the stage the cards sit on
//! ([`stage_style`], the one place it is applied) and keeps the point under
//! the centre of the viewport where it was ([`keep_centre`]).

use uuid::Uuid;

use super::layout::{Layout, CARD_H, CARD_W};
use super::{node_visible, OrgNode};
use crate::people::page::find_ignoring_case;

/// The zoom levels "Acercar" and "Alejar" step through: from 30 % to
/// 150 %.
pub const ZOOM_STEPS: [f64; 8] = [0.3, 0.4, 0.5, 0.65, 0.85, 1.0, 1.25, 1.5];
/// The smallest zoom.
pub const MIN_ZOOM: f64 = ZOOM_STEPS[0];
/// The largest zoom.
pub const MAX_ZOOM: f64 = ZOOM_STEPS[ZOOM_STEPS.len() - 1];
/// "Ver todo" never enlarges past this.
pub const FIT_MAX: f64 = 1.0;
/// Room left around the tree by "Ver todo", on each side, in px.
pub const FIT_MARGIN: f64 = 24.0;
/// How fast Ctrl/⌘ + wheel (or a pinch on a trackpad) zooms: the zoom is
/// multiplied by `exp(-delta_y × WHEEL_RATE)`, about one level per notch of
/// a mouse wheel (`delta_y` ≈ 100) and a little per pinch event.
pub const WHEEL_RATE: f64 = 0.002;

/// Two zooms closer than this are the same level.
const EPSILON: f64 = 1e-6;

/// Whether two zooms are the same level (R2-003 of the T5 review: the one
/// comparison of zooms).
pub fn same_zoom(a: f64, b: f64) -> bool {
    (a - b).abs() < EPSILON
}

/// `zoom` within [`MIN_ZOOM`] and [`MAX_ZOOM`].
pub fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// "Acercar": the next level above `zoom` (the largest stays).
pub fn zoom_in(zoom: f64) -> f64 {
    ZOOM_STEPS
        .into_iter()
        .find(|step| *step > zoom && !same_zoom(*step, zoom))
        .unwrap_or(MAX_ZOOM)
}

/// "Alejar": the next level below `zoom` (the smallest stays).
pub fn zoom_out(zoom: f64) -> f64 {
    ZOOM_STEPS
        .into_iter()
        .rev()
        .find(|step| *step < zoom && !same_zoom(*step, zoom))
        .unwrap_or(MIN_ZOOM)
}

/// Whether "Acercar" can do anything.
pub fn can_zoom_in(zoom: f64) -> bool {
    zoom < MAX_ZOOM && !same_zoom(zoom, MAX_ZOOM)
}

/// Whether "Alejar" can do anything.
pub fn can_zoom_out(zoom: f64) -> bool {
    zoom > MIN_ZOOM && !same_zoom(zoom, MIN_ZOOM)
}

/// Pixels per line of a wheel that reports lines (`WheelEvent.deltaMode`
/// 1, Firefox's mouse wheel: 3 lines a notch).
pub const WHEEL_LINE_PX: f64 = 40.0;
/// Pixels per page of a wheel that reports pages (`deltaMode` 2).
pub const WHEEL_PAGE_PX: f64 = 800.0;

/// A wheel's `delta` in pixels, whatever unit its `mode` reports
/// (`WheelEvent.deltaMode`: 0 pixels, 1 lines, 2 pages; anything else is
/// taken as pixels): what [`wheel_zoom`] expects.
pub fn wheel_pixels(delta: f64, mode: u32) -> f64 {
    match mode {
        1 => delta * WHEEL_LINE_PX,
        2 => delta * WHEEL_PAGE_PX,
        _ => delta,
    }
}

/// The zoom after Ctrl/⌘ + wheel turned `delta_y` pixels
/// ([`wheel_pixels`]; R3-002 of the T5 review): in when it goes up (negative), out when it goes down, in
/// proportion to the turn; no turn changes nothing.
pub fn wheel_zoom(zoom: f64, delta_y: f64) -> f64 {
    clamp_zoom(zoom * (-delta_y * WHEEL_RATE).exp())
}

/// "85 %".
pub fn zoom_label(zoom: f64) -> String {
    format!("{} %", (zoom * 100.0).round() as i64)
}

/// "Ver todo": the zoom at which the whole drawn tree (`width` ×
/// `height`) fits a viewport of `client_w` × `client_h` with
/// [`FIT_MARGIN`] around it, never above [`FIT_MAX`] nor below
/// [`MIN_ZOOM`].
pub fn fit_zoom(width: f64, height: f64, client_w: f64, client_h: f64) -> f64 {
    if width <= 0.0 || height <= 0.0 {
        return FIT_MAX;
    }
    let room_w = (client_w - 2.0 * FIT_MARGIN).max(1.0);
    let room_h = (client_h - 2.0 * FIT_MARGIN).max(1.0);
    (room_w / width)
        .min(room_h / height)
        .clamp(MIN_ZOOM, FIT_MAX)
}

/// The scroll offset, on one axis, that keeps the point under the centre
/// of a viewport `client` wide where it was when the zoom goes from `old`
/// to `new`.
pub fn keep_centre(scroll: f64, client: f64, old: f64, new: f64) -> f64 {
    ((scroll + client / 2.0) / old * new - client / 2.0).max(0.0)
}

/// The scroll offsets that put the centre of the card at `x`, `y` (its
/// top-left corner on the stage) in the centre of a `client_w` ×
/// `client_h` viewport at `zoom`; never negative (the browser keeps them
/// within the far edge).
pub fn centre_on(x: f64, y: f64, zoom: f64, client_w: f64, client_h: f64) -> (f64, f64) {
    (
        ((x + CARD_W / 2.0) * zoom - client_w / 2.0).max(0.0),
        ((y + CARD_H / 2.0) * zoom - client_h / 2.0).max(0.0),
    )
}

/// The styles of the stage at a zoom (R2-005 of the T5 review).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageStyle {
    /// The box the canvas scrolls over: the scaled size, centred when
    /// narrower than the canvas.
    pub outer: String,
    /// Where the cards sit: the layout's size, scaled from its top-left
    /// corner.
    pub inner: String,
}

/// The stage of `layout` at `zoom`.
pub fn stage_style(layout: &Layout, zoom: f64) -> StageStyle {
    StageStyle {
        outer: format!(
            "width:{}px;height:{}px;margin:0 auto",
            layout.width * zoom,
            layout.height * zoom
        ),
        inner: format!(
            "width:{}px;height:{}px;transform:scale({zoom});transform-origin:0 0",
            layout.width, layout.height
        ),
    }
}

/// Whether `node` matches the search `query`: its name, in either order,
/// or its e-mail when the reader has it, ignoring case like the directory
/// ([`find_ignoring_case`], which does not ignore accents either).
pub fn person_matches(node: &OrgNode, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return false;
    }
    let found = |text: &str| find_ignoring_case(text, query).is_some();
    found(&node.full_name())
        || found(&format!("{} {}", node.last_name, node.first_name))
        || node.email.as_deref().is_some_and(found)
}

/// Everybody the search `query` finds in the whole chart (not only in the
/// open branches), under the área `filter` only among whom it shows, in
/// the order of the canvas (each manager before their reports).
pub fn search(forest: &[OrgNode], query: &str, filter: Option<Uuid>) -> Vec<Uuid> {
    fn walk(node: &OrgNode, query: &str, filter: Option<Uuid>, out: &mut Vec<Uuid>) {
        if !node_visible(node, filter) {
            return;
        }
        if person_matches(node, query) {
            out.push(node.id);
        }
        for child in &node.children {
            walk(child, query, filter, out);
        }
    }
    let mut out = Vec::new();
    for root in forest {
        walk(root, query, filter, &mut out);
    }
    out
}

/// "1 de 3".
pub fn hits_text(current: usize, total: usize) -> String {
    if total == 0 {
        "Sin coincidencias".to_owned()
    } else {
        format!("{} de {total}", current + 1)
    }
}

/// The match after (`forward`) or before `current` among `total`, going
/// round.
pub fn step_match(current: usize, total: usize, forward: bool) -> usize {
    match (total, forward) {
        (0, _) => 0,
        (_, true) => (current + 1) % total,
        (_, false) => (current + total - 1) % total,
    }
}

/// The match the reader moved to, remembered with the filter and the
/// search it belongs to (R3-001 of the T5 review).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selected {
    pub filter: Option<Uuid>,
    pub query: String,
    pub index: usize,
}

/// Which of `total` matches is shown for the search `query` under
/// `filter`: the one the reader moved to while neither changed, the first
/// otherwise (a new search or another filter starts again; never «3 de
/// 2»).
pub fn current_match(
    selected: &Selected,
    filter: Option<Uuid>,
    query: &str,
    total: usize,
) -> usize {
    if total == 0 || selected.filter != filter || selected.query != query.trim() {
        0
    } else {
        selected.index.min(total - 1)
    }
}

/// The card with the ring: while searching, the match shown; otherwise
/// the person the URL asks for.
pub fn ringed_card(
    searching: bool,
    matches: &[Uuid],
    current: usize,
    persona: Option<Uuid>,
) -> Option<Uuid> {
    if searching {
        matches.get(current).copied()
    } else {
        persona
    }
}

/// Where the view rests on arrival and after the área changes, outside a
/// search (L17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// This card in the centre of the canvas.
    Centred(Uuid),
    /// This card, the first of the tree, centred across with the canvas
    /// scrolled to its top: the top of the tree fully in view, its avatar
    /// included.
    Top(Uuid),
}

/// The rule of L17: the person the URL asks for; otherwise the reader,
/// when the filter shows them (`me_shown`); otherwise the top of what the
/// filter shows (`first`, the tree's first card); nothing when nothing is
/// drawn.
pub fn landing(
    persona: Option<Uuid>,
    me_shown: Option<Uuid>,
    first: Option<Uuid>,
) -> Option<Landing> {
    persona
        .or(me_shown)
        .map(Landing::Centred)
        .or_else(|| first.map(Landing::Top))
}

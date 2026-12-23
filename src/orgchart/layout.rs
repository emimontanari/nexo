//! Where every card and connector of the organigrama goes (T4 of
//! `odd/tasks/personas.md`, `design/personas/03-organigrama.html`): a pure
//! function of the forest, the branches open and the área filter, so the
//! server and the browser draw the same canvas.
//!
//! Cards measure [`CARD_W`] × [`CARD_H`]. A person's reports sit one level
//! below, side by side [`GAP_X`] apart, in the order of the forest (the
//! order of the page: last name, then first name), and the person is
//! centred over them; a subtree is as wide as its widest level, so no two
//! cards overlap. The connector leaves the bottom of the card, splits on a
//! horizontal bar halfway down the gap and reaches each report above its
//! avatar, which rises [`AVATAR_RISE`] over the card's top edge.
//!
//! With an área filter only its people and their chain of managers are
//! drawn ([`super::node_visible`]); a manager of another área is a dashed
//! «Otra área» card whose branch stays open (it has no button), and the
//! connector below it is dashed too.

use std::collections::{BTreeMap, HashSet};

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::tree::{chain_to, find};
use super::{node_visible, OrgNode};

/// Width of a card, in px.
pub const CARD_W: f64 = 272.0;
/// Height of a card, in px.
pub const CARD_H: f64 = 156.0;
/// Space between two cards of one level.
pub const GAP_X: f64 = 24.0;
/// Space between two levels.
pub const GAP_Y: f64 = 80.0;
/// Space above the first level (the avatars rise into it).
pub const TOP: f64 = 40.0;
/// Space around the tree.
pub const PAD: f64 = 40.0;
/// How far the avatar rises over the top edge of its card.
pub const AVATAR_RISE: f64 = 24.0;

/// One card on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: Uuid,
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    pub depth: usize,
    /// A manager of another área kept for context under a filter.
    pub other_area: bool,
    /// Whether its reports are drawn below it.
    pub open: bool,
    /// The reports its counter counts: every active one, or under a filter
    /// the ones the filter shows.
    pub reports: u32,
    /// Whether its counter expands and collapses it (it counts reports and
    /// is not a context card).
    pub toggles: bool,
}

/// A straight piece of connector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// Below a context card.
    pub dashed: bool,
}

/// The canvas: its cards (parents before their reports, depth first),
/// its connectors and its size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub cards: Vec<Placed>,
    pub segments: Vec<Segment>,
    pub width: f64,
    pub height: f64,
}

impl Layout {
    /// The card of `id`, if drawn.
    pub fn card(&self, id: Uuid) -> Option<&Placed> {
        self.cards.iter().find(|card| card.id == id)
    }

    /// The SVG path of the solid or of the dashed connectors.
    pub fn path(&self, dashed: bool) -> String {
        let mut d = String::new();
        for s in self.segments.iter().filter(|s| s.dashed == dashed) {
            d.push_str(&format!("M{} {}L{} {}", s.x1, s.y1, s.x2, s.y2));
        }
        d
    }
}

/// What one subtree needs while it is measured.
struct Measured<'a> {
    node: &'a OrgNode,
    reports: u32,
    width: f64,
    other_area: bool,
    open: bool,
    kids: Vec<Measured<'a>>,
}

fn measure<'a>(node: &'a OrgNode, open: &HashSet<Uuid>, filter: Option<Uuid>) -> Measured<'a> {
    let other_area = filter.is_some_and(|area| node.department_id != Some(area));
    // A context card has no button: its branch toward the área is open.
    let is_open = other_area || open.contains(&node.id);
    let kids: Vec<Measured<'a>> = if is_open {
        node.children
            .iter()
            .filter(|child| node_visible(child, filter))
            .map(|child| measure(child, open, filter))
            .collect()
    } else {
        Vec::new()
    };
    let width = row_width(&kids).max(CARD_W);
    let reports = match filter {
        None => node.reports,
        Some(_) => node
            .children
            .iter()
            .filter(|child| node_visible(child, filter))
            .count() as u32,
    };
    Measured {
        node,
        reports,
        width,
        other_area,
        open: is_open,
        kids,
    }
}

/// The width of subtrees side by side.
fn row_width(row: &[Measured<'_>]) -> f64 {
    let sum: f64 = row.iter().map(|m| m.width).sum();
    sum + GAP_X * row.len().saturating_sub(1) as f64
}

/// Places `m` in the band starting at `left`, at `depth`; returns its
/// card's left edge.
fn place(m: &Measured<'_>, left: f64, depth: usize, out: &mut Layout) -> f64 {
    let y = TOP + depth as f64 * (CARD_H + GAP_Y);
    let at = out.cards.len();
    out.cards.push(Placed {
        id: m.node.id,
        x: 0.0,
        y,
        depth,
        other_area: m.other_area,
        open: m.open,
        reports: m.reports,
        toggles: m.reports > 0 && !m.other_area,
    });
    let x = if m.kids.is_empty() {
        left + (m.width - CARD_W) / 2.0
    } else {
        let mut cursor = left + (m.width - row_width(&m.kids)) / 2.0;
        let mut xs = Vec::with_capacity(m.kids.len());
        for kid in &m.kids {
            xs.push(place(kid, cursor, depth + 1, out));
            cursor += kid.width + GAP_X;
        }
        let first = xs[0];
        let last = xs[xs.len() - 1];
        let x = (first + last) / 2.0;
        // The connector: down, across, down to each report's avatar.
        let dashed = m.other_area;
        let px = x + CARD_W / 2.0;
        let py = y + CARD_H;
        let bar = py + (GAP_Y - AVATAR_RISE) / 2.0;
        let kid_top = y + CARD_H + GAP_Y - AVATAR_RISE;
        out.segments.push(Segment {
            x1: px,
            y1: py,
            x2: px,
            y2: bar,
            dashed,
        });
        if first < last {
            out.segments.push(Segment {
                x1: first + CARD_W / 2.0,
                y1: bar,
                x2: last + CARD_W / 2.0,
                y2: bar,
                dashed,
            });
        }
        for kx in xs {
            let cx = kx + CARD_W / 2.0;
            out.segments.push(Segment {
                x1: cx,
                y1: bar,
                x2: cx,
                y2: kid_top,
                dashed,
            });
        }
        x
    };
    out.cards[at].x = x;
    x
}

/// The canvas of `forest` with the branches of `open` expanded, under the
/// área `filter` (none: everybody).
pub fn layout(forest: &[OrgNode], open: &HashSet<Uuid>, filter: Option<Uuid>) -> Layout {
    let roots: Vec<Measured<'_>> = forest
        .iter()
        .filter(|node| node_visible(node, filter))
        .map(|node| measure(node, open, filter))
        .collect();
    let mut out = Layout::default();
    if roots.is_empty() {
        return out;
    }
    let mut left = PAD;
    for root in &roots {
        place(root, left, 0, &mut out);
        left += root.width + GAP_X;
    }
    let depth = out.cards.iter().map(|card| card.depth).max().unwrap_or(0);
    out.width = row_width(&roots) + PAD * 2.0;
    out.height = TOP + (depth + 1) as f64 * (CARD_H + GAP_Y) - GAP_Y + PAD;
    out
}

/// The branches open when the page is drawn: without a filter, the top of
/// the company, the chain of managers down to `me` and `me`'s own branch,
/// one level (S9: «Cada persona se ve a sí misma, con su jefe arriba y su
/// equipo abajo»), and the chain down to `focus` (the person the URL asks
/// for); with one, every branch that leads to the área. Anybody not in the
/// chart (or not shown by the filter) opens nothing.
pub fn initial_open(
    forest: &[OrgNode],
    me: Option<Uuid>,
    filter: Option<Uuid>,
    focus: Option<Uuid>,
) -> HashSet<Uuid> {
    let mut open = HashSet::new();
    if filter.is_some() {
        fn all(node: &OrgNode, filter: Option<Uuid>, open: &mut HashSet<Uuid>) {
            if !node_visible(node, filter) {
                return;
            }
            if node
                .children
                .iter()
                .any(|child| node_visible(child, filter))
            {
                open.insert(node.id);
            }
            for child in &node.children {
                all(child, filter, open);
            }
        }
        for root in forest {
            all(root, filter, &mut open);
        }
        return open;
    }
    open.extend(forest.iter().map(|root| root.id));
    if let Some(me) = me {
        if let Some(chain) = chain_to(forest, me, None) {
            open.extend(chain);
            if find(forest, me).is_some_and(|node| !node.children.is_empty()) {
                open.insert(me);
            }
        }
    }
    if let Some(focus) = focus {
        open.extend(chain_to(forest, focus, None).unwrap_or_default());
    }
    open
}

/// The branches the reader opened or closed by hand, for one filter
/// (changing the filter starts again from [`initial_open`]): each one's
/// state, which wins over what the page opens by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flips {
    filter: Option<Uuid>,
    states: BTreeMap<Uuid, bool>,
}

impl Flips {
    /// Starts again when the filter changed.
    fn under(&mut self, filter: Option<Uuid>) {
        if self.filter != filter {
            self.filter = filter;
            self.states.clear();
        }
    }

    /// The reader pressed the counter of `id` under `filter`, while the
    /// open branches were `current`.
    pub fn toggle(&mut self, filter: Option<Uuid>, current: &HashSet<Uuid>, id: Uuid) {
        self.under(filter);
        self.states.insert(id, !current.contains(&id));
    }

    /// Opens every one of `ids` under `filter` and keeps them open ("Ir a
    /// mí" and the person the URL asks for open their chains this way).
    pub fn open(&mut self, filter: Option<Uuid>, ids: impl IntoIterator<Item = Uuid>) {
        self.under(filter);
        for id in ids {
            self.states.insert(id, true);
        }
    }

    /// Forgets what the reader did to `ids` under `filter`: the search
    /// releases the chains of its matches, so a branch closed by hand opens
    /// for a match below it.
    pub fn release(&mut self, filter: Option<Uuid>, ids: impl IntoIterator<Item = Uuid>) {
        if self.filter == filter {
            for id in ids {
                self.states.remove(&id);
            }
        }
    }

    /// `base` with the reader's changes under `filter`.
    pub fn apply(&self, filter: Option<Uuid>, mut base: HashSet<Uuid>) -> HashSet<Uuid> {
        if self.filter == filter {
            for (id, open) in &self.states {
                if *open {
                    base.insert(*id);
                } else {
                    base.remove(id);
                }
            }
        }
        base
    }
}

/// The open branches (R2-002 of the T5 review): what the page opens by
/// itself (`initial`) and the chains of the search's CURRENT matches
/// (`searched`; earlier keystrokes' chains are not kept), with the reader's
/// changes by hand on top.
pub fn open_branches(
    initial: &HashSet<Uuid>,
    searched: &HashSet<Uuid>,
    flips: &Flips,
    filter: Option<Uuid>,
) -> HashSet<Uuid> {
    let base: HashSet<Uuid> = initial.union(searched).copied().collect();
    flips.apply(filter, base)
}

/// The seniority chip of a card: «3 años», «1 año», «6 meses», «1 mes»,
/// «Menos de 1 mes», whole years and months from `hire` to `today` (the
/// company's day).
pub fn seniority_chip(hire: NaiveDate, today: NaiveDate) -> String {
    match today.years_since(hire).unwrap_or(0) {
        0 => {
            let mut months =
                (today.year() - hire.year()) * 12 + today.month() as i32 - hire.month() as i32;
            if today.day() < hire.day() {
                months -= 1;
            }
            match months.max(0) {
                0 => "Menos de 1 mes".to_owned(),
                1 => "1 mes".to_owned(),
                n => format!("{n} meses"),
            }
        }
        1 => "1 año".to_owned(),
        n => format!("{n} años"),
    }
}

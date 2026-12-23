//! The canvas of the organigrama as a pure function (T4 of
//! `odd/tasks/personas.md`): positions and connectors, the branches open
//! at first, the reader's changes, and the seniority chip.

use std::collections::HashSet;

use chrono::NaiveDate;
use uuid::Uuid;

use super::layout::{
    initial_open, layout, seniority_chip, Flips, Layout, AVATAR_RISE, CARD_H, CARD_W, GAP_X, GAP_Y,
    PAD, TOP,
};
use super::OrgNode;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn area(n: u128) -> Uuid {
    Uuid::from_u128(1000 + n)
}

/// Person `n` of área `a`, with `children`.
fn node(n: u128, a: u128, children: Vec<OrgNode>) -> OrgNode {
    OrgNode {
        id: id(n),
        first_name: format!("P{n}"),
        last_name: "Prueba".into(),
        position: "Puesto".into(),
        department: Some(format!("Área {a}")),
        department_id: Some(area(a)),
        email: Some(format!("p{n}@nexo.test")),
        hire_date: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
        reports: children.len() as u32,
        children,
    }
}

fn leaf(n: u128) -> OrgNode {
    node(n, 1, Vec::new())
}

fn all_open(forest: &[OrgNode]) -> HashSet<Uuid> {
    fn walk(node: &OrgNode, out: &mut HashSet<Uuid>) {
        out.insert(node.id);
        node.children.iter().for_each(|child| walk(child, out));
    }
    let mut out = HashSet::new();
    forest.iter().for_each(|root| walk(root, &mut out));
    out
}

fn x(l: &Layout, n: u128) -> f64 {
    l.card(id(n)).expect("drawn").x
}

fn y(l: &Layout, n: u128) -> f64 {
    l.card(id(n)).expect("drawn").y
}

/// No two cards overlap and every card is inside the canvas.
fn assert_apart(l: &Layout) {
    for (i, a) in l.cards.iter().enumerate() {
        assert!(
            a.x >= PAD && a.x + CARD_W <= l.width - PAD + 0.001,
            "{a:?} in {}",
            l.width
        );
        assert!(a.y >= TOP && a.y + CARD_H <= l.height, "{a:?}");
        for b in &l.cards[i + 1..] {
            let apart = a.x + CARD_W + GAP_X <= b.x + 0.001
                || b.x + CARD_W + GAP_X <= a.x + 0.001
                || a.y != b.y;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn a_single_person_is_one_card_without_connectors() {
    let forest = vec![leaf(1)];
    let l = layout(&forest, &all_open(&forest), None);
    assert_eq!(l.cards.len(), 1);
    assert_eq!((x(&l, 1), y(&l, 1)), (PAD, TOP));
    assert!(l.segments.is_empty());
    assert_eq!(l.width, CARD_W + 2.0 * PAD);
    assert_eq!(l.height, TOP + CARD_H + PAD);
    assert!(!l.cards[0].toggles, "nobody reports to them");
}

#[test]
fn a_chain_stacks_and_connects_straight_down() {
    let forest = vec![node(1, 1, vec![node(2, 1, vec![leaf(3)])])];
    let l = layout(&forest, &all_open(&forest), None);
    assert_eq!(x(&l, 1), x(&l, 2));
    assert_eq!(x(&l, 2), x(&l, 3));
    assert_eq!(y(&l, 2) - y(&l, 1), CARD_H + GAP_Y);
    assert_eq!(y(&l, 3) - y(&l, 2), CARD_H + GAP_Y);
    // Down, then down to the avatar: no bar for a single report.
    let centre = PAD + CARD_W / 2.0;
    let bar = TOP + CARD_H + (GAP_Y - AVATAR_RISE) / 2.0;
    assert_eq!(l.segments.len(), 4);
    let from = |top: f64| {
        l.segments
            .iter()
            .filter(|s| s.y1 >= top && s.y2 <= top + CARD_H + GAP_Y)
            .map(|s| (s.x1, s.y1, s.x2, s.y2))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        from(TOP + CARD_H),
        [
            (centre, TOP + CARD_H, centre, bar),
            (centre, bar, centre, y(&l, 2) - AVATAR_RISE)
        ]
    );
    assert!(l.segments.iter().all(|s| s.x1 == centre && s.x2 == centre));
    assert!(l.segments.iter().all(|s| !s.dashed));
    assert_eq!(l.width, CARD_W + 2.0 * PAD);
}

#[test]
fn a_wide_level_sits_side_by_side_under_its_centred_manager() {
    let forest = vec![node(1, 1, (2..=6).map(leaf).collect())];
    let l = layout(&forest, &all_open(&forest), None);
    let xs: Vec<f64> = (2..=6).map(|n| x(&l, n)).collect();
    for pair in xs.windows(2) {
        assert_eq!(pair[1] - pair[0], CARD_W + GAP_X, "in the forest's order");
    }
    assert_eq!(x(&l, 1), (xs[0] + xs[4]) / 2.0, "centred over them");
    assert_eq!(l.width, 5.0 * CARD_W + 4.0 * GAP_X + 2.0 * PAD);
    assert_apart(&l);
    // One bar across the five, one drop to each.
    let bars: Vec<_> = l.segments.iter().filter(|s| s.y1 == s.y2).collect();
    assert_eq!(bars.len(), 1);
    assert_eq!(
        (bars[0].x1, bars[0].x2),
        (xs[0] + CARD_W / 2.0, xs[4] + CARD_W / 2.0)
    );
    assert_eq!(l.segments.len(), 1 + 1 + 5);
}

#[test]
fn uneven_subtrees_never_overlap_and_stay_centred() {
    let forest = vec![node(
        1,
        1,
        vec![
            node(2, 1, (10..=13).map(leaf).collect()),
            leaf(3),
            node(4, 1, vec![node(5, 1, (20..=22).map(leaf).collect())]),
        ],
    )];
    let l = layout(&forest, &all_open(&forest), None);
    assert_eq!(l.cards.len(), 1 + 3 + 4 + 1 + 3);
    assert_apart(&l);
    assert_eq!(x(&l, 2), (x(&l, 10) + x(&l, 13)) / 2.0);
    assert_eq!(x(&l, 5), (x(&l, 20) + x(&l, 22)) / 2.0);
    assert_eq!(x(&l, 1), (x(&l, 2) + x(&l, 4)) / 2.0);
    // Parents before their reports, depth first, in the forest's order.
    let order: Vec<Uuid> = l.cards.iter().map(|card| card.id).collect();
    let expected: Vec<Uuid> = [1, 2, 10, 11, 12, 13, 3, 4, 5, 20, 21, 22].map(id).to_vec();
    assert_eq!(order, expected);
    // The same input, the same canvas.
    assert_eq!(layout(&forest, &all_open(&forest), None), l);
}

#[test]
fn a_collapsed_branch_draws_its_card_and_nothing_below() {
    let forest = vec![node(
        1,
        1,
        vec![node(2, 1, (10..=13).map(leaf).collect()), leaf(3)],
    )];
    let mut open = all_open(&forest);
    open.remove(&id(2));
    let l = layout(&forest, &open, None);
    assert_eq!(l.cards.len(), 3);
    let two = l.card(id(2)).unwrap();
    assert!(two.toggles && !two.open);
    assert!(l.card(id(1)).unwrap().open);
    assert!(l.card(id(10)).is_none());
    assert_eq!(l.width, 2.0 * CARD_W + GAP_X + 2.0 * PAD);
    assert_eq!(l.height, TOP + 2.0 * CARD_H + GAP_Y + PAD);
    assert_apart(&l);
}

#[test]
fn the_filter_keeps_the_area_and_its_managers_as_dashed_context() {
    // 1 (área 1) → 2 (área 2) → 3 (área 2); 1 → 4 (área 1).
    let forest = vec![node(
        1,
        1,
        vec![node(2, 2, vec![node(3, 2, vec![])]), leaf(4)],
    )];
    let only = Some(area(2));
    // Even with nothing open, the context card's branch toward the área
    // stays open: it has no button.
    let l = layout(&forest, &HashSet::new(), only);
    let drawn: Vec<Uuid> = l.cards.iter().map(|card| card.id).collect();
    assert_eq!(drawn, [id(1), id(2)]);
    let one = l.card(id(1)).unwrap();
    assert!(one.other_area && !one.toggles && one.open);
    let l = layout(&forest, &initial_open(&forest, None, only, None), only);
    let drawn: Vec<Uuid> = l.cards.iter().map(|card| card.id).collect();
    assert_eq!(drawn, [id(1), id(2), id(3)], "4 is of another área");
    assert!(!l.card(id(2)).unwrap().other_area);
    assert!(l.card(id(2)).unwrap().toggles);
    let dashed: Vec<_> = l.segments.iter().filter(|s| s.dashed).collect();
    assert_eq!(dashed.len(), 2, "down from 1 to 2's avatar");
    assert!(
        l.segments.iter().filter(|s| !s.dashed).count() == 2,
        "2 to 3"
    );
    assert_eq!(x(&l, 1), x(&l, 2));
    // An área nobody belongs to: nothing.
    let l = layout(&forest, &all_open(&forest), Some(area(9)));
    assert!(l.cards.is_empty());
    assert_eq!((l.width, l.height), (0.0, 0.0));
}

#[test]
fn the_page_opens_the_top_and_the_chain_down_to_the_reader() {
    let forest = vec![
        node(
            1,
            1,
            vec![
                node(2, 1, vec![node(3, 1, vec![leaf(4)])]),
                node(5, 1, vec![leaf(6)]),
            ],
        ),
        node(7, 1, vec![leaf(8)]),
    ];
    let open = initial_open(&forest, Some(id(4)), None, None);
    let expected: HashSet<Uuid> = [1, 2, 3, 7].map(id).into_iter().collect();
    assert_eq!(open, expected);
    let l = layout(&forest, &open, None);
    assert!(l.card(id(4)).is_some(), "one's own card shows");
    assert!(l.card(id(6)).is_none());
    // Nobody to look for: the top only.
    let open = initial_open(&forest, None, None, None);
    assert_eq!(open, [1, 7].map(id).into_iter().collect());
    // Somebody who is not in the chart (no legajo, or outside it).
    assert_eq!(initial_open(&forest, Some(id(99)), None, None), open);
    // With a filter: every branch toward the área.
    let mixed = vec![node(
        1,
        1,
        vec![
            node(2, 2, vec![node(3, 2, vec![])]),
            node(5, 1, vec![leaf(6)]),
        ],
    )];
    let open = initial_open(&mixed, Some(id(6)), Some(area(2)), None);
    assert_eq!(open, [1, 2].map(id).into_iter().collect());
}

#[test]
fn the_readers_changes_hold_until_the_filter_changes() {
    let initial: HashSet<Uuid> = [1, 2].map(id).into_iter().collect();
    let mut flips = Flips::default();
    // A press flips what is shown: 2 open → closed, 3 closed → open.
    flips.toggle(None, &initial, id(2));
    let now = flips.apply(None, initial.clone());
    flips.toggle(None, &now, id(3));
    assert_eq!(
        flips.apply(None, initial.clone()),
        [1, 3].map(id).into_iter().collect()
    );
    let now = flips.apply(None, initial.clone());
    flips.toggle(None, &now, id(3));
    assert_eq!(
        flips.apply(None, initial.clone()),
        [1].map(id).into_iter().collect()
    );
    // Another filter starts from what it opens.
    assert_eq!(flips.apply(Some(area(1)), initial.clone()), initial);
    flips.toggle(Some(area(1)), &initial, id(1));
    assert_eq!(
        flips.apply(Some(area(1)), initial.clone()),
        [2].map(id).into_iter().collect()
    );
    assert_eq!(
        flips.apply(None, initial.clone()),
        initial,
        "the earlier changes are gone"
    );
}

#[test]
fn the_seniority_chip_counts_whole_years_or_months() {
    let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
    let today = day("2026-12-22");
    for (hire, chip) in [
        ("2026-12-22", "Menos de 1 mes"),
        ("2026-11-23", "Menos de 1 mes"),
        ("2026-11-22", "1 mes"),
        ("2026-06-22", "6 meses"),
        ("2025-12-23", "11 meses"),
        ("2025-12-22", "1 año"),
        ("2024-12-23", "1 año"),
        ("2024-12-22", "2 años"),
        ("2015-08-01", "11 años"),
        // Hired in the future (a legajo loaded ahead).
        ("2027-01-10", "Menos de 1 mes"),
    ] {
        assert_eq!(seniority_chip(day(hire), today), chip, "{hire}");
    }
    // The end of a month and 29 February.
    assert_eq!(
        seniority_chip(day("2026-01-31"), day("2026-02-28")),
        "Menos de 1 mes"
    );
    assert_eq!(
        seniority_chip(day("2026-01-31"), day("2026-03-01")),
        "1 mes"
    );
    assert_eq!(
        seniority_chip(day("2024-02-29"), day("2025-02-28")),
        "11 meses"
    );
    assert_eq!(
        seniority_chip(day("2024-02-29"), day("2025-03-01")),
        "1 año"
    );
}

/// Under a filter the counter counts and opens only the reports the filter
/// shows; a manager of the área whose reports are all of other áreas has
/// no counter.
#[test]
fn under_a_filter_the_counter_counts_the_reports_shown() {
    // 1 (área 2) leads 2 (área 2), 3 (área 1) and 4 (área 1); 5 (área 2)
    // leads only 6 (área 1).
    let forest = vec![
        node(1, 2, vec![node(2, 2, vec![]), leaf(3), leaf(4)]),
        node(5, 2, vec![leaf(6)]),
    ];
    let only = Some(area(2));
    let l = layout(&forest, &initial_open(&forest, None, only, None), only);
    let one = l.card(id(1)).unwrap();
    assert_eq!(one.reports, 1);
    assert!(one.toggles);
    let five = l.card(id(5)).unwrap();
    assert_eq!(five.reports, 0);
    assert!(!five.toggles, "nobody of the área reports to them");
    // Without a filter, every active report.
    let l = layout(&forest, &all_open(&forest), None);
    assert_eq!(l.card(id(1)).unwrap().reports, 3);
    assert_eq!(l.card(id(5)).unwrap().reports, 1);
}

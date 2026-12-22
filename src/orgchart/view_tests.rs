//! The view over the canvas as pure functions (T5 of
//! `odd/tasks/personas.md`; S4 and S9): zoom levels and limits, "Ver todo",
//! keeping the centre while zooming, centring a card, the search and the
//! chains it opens, and the branches open on arrival.

use std::collections::HashSet;

use chrono::NaiveDate;
use uuid::Uuid;

use super::layout::{initial_open, layout, Flips, CARD_H, CARD_W, GAP_X, PAD};
use super::view::{
    can_zoom_in, can_zoom_out, centre_on, chain_to, chains, clamp_zoom, fit_zoom, hits_text,
    keep_centre, person_matches, search, stage_style, step_match, wheel_zoom, zoom_in, zoom_label,
    zoom_out, FIT_MARGIN, MAX_ZOOM, MIN_ZOOM,
};
use super::OrgNode;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn area(n: u128) -> Uuid {
    Uuid::from_u128(1000 + n)
}

fn person(n: u128, first: &str, last: &str, a: u128, children: Vec<OrgNode>) -> OrgNode {
    OrgNode {
        id: id(n),
        first_name: first.into(),
        last_name: last.into(),
        position: "Puesto".into(),
        department: None,
        department_id: Some(area(a)),
        email: Some(format!(
            "{}.{}@nexo.test",
            first.to_lowercase(),
            last.to_lowercase()
        )),
        hire_date: NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(),
        reports: children.len() as u32,
        children,
    }
}

/// Carolina leads Lucas (who leads Martina and Camila González) and
/// Natalia (who leads Diego, who leads Gonzalo Pereyra and Lucía
/// González). Natalia, Diego, Gonzalo and Lucía are of área 2.
fn company() -> Vec<OrgNode> {
    vec![person(
        1,
        "Carolina",
        "Benítez",
        1,
        vec![
            person(
                2,
                "Lucas",
                "Ferreyra",
                1,
                vec![
                    person(3, "Martina", "Sosa", 1, vec![]),
                    person(4, "Camila", "González", 1, vec![]),
                ],
            ),
            person(
                5,
                "Natalia",
                "Ríos",
                2,
                vec![person(
                    6,
                    "Diego",
                    "Fernández",
                    2,
                    vec![
                        person(7, "Gonzalo", "Pereyra", 2, vec![]),
                        person(8, "Lucía", "González", 2, vec![]),
                    ],
                )],
            ),
        ],
    )]
}

fn set(ids: &[u128]) -> HashSet<Uuid> {
    ids.iter().map(|n| id(*n)).collect()
}

#[test]
fn zoom_steps_between_30_and_150_and_stop_at_the_limits() {
    assert_eq!((MIN_ZOOM, MAX_ZOOM), (0.3, 1.5));
    assert_eq!(zoom_in(1.0), 1.25);
    assert_eq!(zoom_out(1.0), 0.85);
    assert_eq!(zoom_in(0.85), 1.0);
    // From a level between steps (after "Ver todo" or the wheel).
    assert_eq!(zoom_in(0.72), 0.85);
    assert_eq!(zoom_out(0.72), 0.65);
    // The limits stay, and their buttons are disabled.
    assert_eq!(zoom_in(1.5), 1.5);
    assert_eq!(zoom_out(0.3), 0.3);
    assert!(!can_zoom_in(1.5) && can_zoom_out(1.5));
    assert!(!can_zoom_out(0.3) && can_zoom_in(0.3));
    assert!(can_zoom_in(1.0) && can_zoom_out(1.0));
    assert_eq!(clamp_zoom(9.0), 1.5);
    assert_eq!(clamp_zoom(0.01), 0.3);
    assert_eq!(wheel_zoom(1.0, -3.0), 1.1);
    assert!((wheel_zoom(1.0, 3.0) - 1.0 / 1.1).abs() < 1e-9);
    assert_eq!(wheel_zoom(1.45, -1.0), 1.5);
    assert_eq!(wheel_zoom(0.31, 1.0), 0.3);
    assert_eq!(zoom_label(0.85), "85 %");
    assert_eq!(zoom_label(1.0), "100 %");
}

#[test]
fn ver_todo_fits_the_drawn_tree_without_enlarging_it() {
    // One card in a large viewport: no larger than 100 %.
    let single = PAD * 2.0 + CARD_W;
    assert_eq!(fit_zoom(single, 300.0, 1200.0, 800.0), 1.0);
    // A very wide level: the width decides, never below 30 %.
    let wide = PAD * 2.0 + 40.0 * CARD_W + 39.0 * GAP_X;
    assert_eq!(fit_zoom(wide, 400.0, 1200.0, 800.0), 0.3);
    let medium = 2000.0;
    let z = fit_zoom(medium, 400.0, 1048.0, 800.0);
    assert!(
        (z - (1048.0 - 2.0 * FIT_MARGIN) / medium).abs() < 1e-9,
        "{z}"
    );
    // A tall tree: the height decides.
    let z = fit_zoom(500.0, 1600.0, 1200.0, 848.0);
    assert!((z - 0.5).abs() < 1e-9, "{z}");
    // Nothing drawn: 100 %.
    assert_eq!(fit_zoom(0.0, 0.0, 1200.0, 800.0), 1.0);
}

#[test]
fn zooming_keeps_the_centre_of_the_viewport_in_place() {
    // At 100 %, scrolled 400 px in a 1000 px viewport: the centre is at
    // 900; at 50 % it is at 450, so the scroll is 450 − 500, clamped to 0.
    assert_eq!(keep_centre(400.0, 1000.0, 1.0, 0.5), 0.0);
    assert_eq!(keep_centre(1400.0, 1000.0, 1.0, 0.5), 450.0);
    assert_eq!(keep_centre(450.0, 1000.0, 0.5, 1.0), 1400.0);
    assert_eq!(keep_centre(0.0, 1000.0, 1.0, 1.0), 0.0);
}

#[test]
fn a_card_is_centred_and_never_scrolled_past_the_start() {
    // A card far from the edges.
    let (left, top) = centre_on(1000.0, 600.0, 1.0, 800.0, 600.0);
    assert_eq!(left, 1000.0 + CARD_W / 2.0 - 400.0);
    assert_eq!(top, 600.0 + CARD_H / 2.0 - 300.0);
    // At half the size.
    let (left, _) = centre_on(1000.0, 600.0, 0.5, 800.0, 600.0);
    assert_eq!(left, (1000.0 + CARD_W / 2.0) * 0.5 - 400.0);
    // Near the top-left corner: the scroll stays at the start.
    assert_eq!(centre_on(40.0, 40.0, 1.0, 800.0, 600.0), (0.0, 0.0));
}

#[test]
fn the_stage_scales_from_its_corner_and_its_box_follows() {
    let forest = company();
    let l = layout(&forest, &set(&[1, 2, 5, 6]), None);
    let (outer, inner) = stage_style(&l, 0.5);
    assert_eq!(
        outer,
        format!(
            "width:{}px;height:{}px;margin:0 auto",
            l.width * 0.5,
            l.height * 0.5
        )
    );
    assert_eq!(
        inner,
        format!(
            "width:{}px;height:{}px;transform:scale(0.5);transform-origin:0 0",
            l.width, l.height
        )
    );
}

#[test]
fn the_search_matches_names_either_way_and_the_email_when_held() {
    let forest = company();
    let camila = &forest[0].children[0].children[1];
    assert!(person_matches(camila, "GONZ"));
    assert!(person_matches(camila, "  camila gonz "));
    assert!(person_matches(camila, "gonzález camila"));
    assert!(person_matches(camila, "camila.gonzález@"));
    // Accents count, as in the directory.
    assert!(!person_matches(camila, "gonzalez"));
    assert!(!person_matches(camila, ""));
    assert!(!person_matches(camila, "rodrigues"));
    // Without the directory there is no e-mail to match.
    let without = OrgNode {
        email: None,
        ..camila.clone()
    };
    assert!(!person_matches(&without, "camila.gonzález@"));
    assert!(person_matches(&without, "Camila"));
}

#[test]
fn the_search_covers_the_whole_chart_in_canvas_order() {
    let forest = company();
    // Matches in two branches, none of them open.
    assert_eq!(search(&forest, "gonz", None), [id(4), id(7), id(8)]);
    assert!(search(&forest, "rodrigues", None).is_empty());
    assert!(search(&forest, " ", None).is_empty());
    // Under área 2 only what the filter shows: Camila is of área 1.
    assert_eq!(search(&forest, "gonz", Some(area(2))), [id(7), id(8)]);
    // Carolina shows as the context of área 2.
    assert_eq!(search(&forest, "carolina", Some(area(2))), [id(1)]);
    assert!(search(&forest, "lucas", Some(area(2))).is_empty());
    assert_eq!(hits_text(0, 3), "1 de 3");
    assert_eq!(hits_text(2, 3), "3 de 3");
    assert_eq!(hits_text(0, 0), "Sin coincidencias");
    assert_eq!(step_match(2, 3, true), 0);
    assert_eq!(step_match(0, 3, false), 2);
    assert_eq!(step_match(0, 0, true), 0);
}

#[test]
fn a_search_opens_the_chain_of_every_match() {
    let forest = company();
    // On arrival Martina sees her chain: Carolina and Lucas.
    let initial = initial_open(&forest, Some(id(3)), None, None);
    assert_eq!(initial, set(&[1, 2]));
    let matches = search(&forest, "gonz", None);
    let mut flips = Flips::default();
    flips.open(None, &initial, chains(&forest, &matches, None));
    let open = flips.apply(None, initial.clone());
    assert_eq!(open, set(&[1, 2, 5, 6]));
    let drawn = layout(&forest, &open, None);
    for found in &matches {
        assert!(drawn.card(*found).is_some(), "{found}");
    }
    // A counter closed afterwards stays closed: one set of flips.
    flips.toggle(None, id(6));
    assert_eq!(flips.apply(None, initial.clone()), set(&[1, 2, 5]));
    // Opening what is already open changes nothing.
    flips.open(None, &initial, [id(1), id(2)]);
    assert_eq!(flips.apply(None, initial), set(&[1, 2, 5]));
}

#[test]
fn ir_a_mi_opens_the_chain_from_a_collapsed_state() {
    let forest = company();
    let initial = initial_open(&forest, Some(id(3)), None, None);
    let mut flips = Flips::default();
    // The reader closed the top.
    flips.toggle(None, id(1));
    assert!(layout(&forest, &flips.apply(None, initial.clone()), None)
        .card(id(3))
        .is_none());
    let chain = chain_to(&forest, id(3), None).unwrap();
    assert_eq!(chain, [id(1), id(2)]);
    flips.open(None, &initial, chain);
    let open = flips.apply(None, initial);
    assert!(layout(&forest, &open, None).card(id(3)).is_some());
}

#[test]
fn arrival_shows_the_reader_with_their_manager_and_their_team() {
    let forest = company();
    // Diego: his chain opens and so does his own branch, one level.
    let open = initial_open(&forest, Some(id(6)), None, None);
    assert_eq!(open, set(&[1, 5, 6]));
    let drawn = layout(&forest, &open, None);
    for n in [5, 6, 7, 8] {
        assert!(drawn.card(id(n)).is_some(), "{n}");
    }
    // Somebody outside the chart (no legajo, or not active): the top.
    assert_eq!(initial_open(&forest, None, None, None), set(&[1]));
    assert_eq!(initial_open(&forest, Some(id(99)), None, None), set(&[1]));
}

#[test]
fn a_person_asked_for_opens_their_chain_and_any_other_id_is_ignored() {
    let forest = company();
    // Martina, sent to Gonzalo: his chain opens besides hers.
    let open = initial_open(&forest, Some(id(3)), None, Some(id(7)));
    assert_eq!(open, set(&[1, 2, 5, 6]));
    assert!(layout(&forest, &open, None).card(id(7)).is_some());
    // An unknown id (malformed, inactive or another company's never reach
    // the chart): the same as without one.
    let without = initial_open(&forest, Some(id(3)), None, None);
    assert_eq!(
        initial_open(&forest, Some(id(3)), None, Some(id(99))),
        without
    );
    // Under a filter, somebody it does not show is ignored too.
    assert_eq!(chain_to(&forest, id(4), Some(area(2))), None);
    assert_eq!(
        initial_open(&forest, Some(id(3)), Some(area(2)), Some(id(4))),
        initial_open(&forest, Some(id(3)), Some(area(2)), None)
    );
}

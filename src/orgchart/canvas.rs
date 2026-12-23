//! `/panel/organigrama`: the canvas (T4 and T5 of `odd/tasks/personas.md`),
//! after `design/personas/03-organigrama.html` and built with [`crate::ui`]:
//! the tabs of Personas, the search, the área filter with "Quitar filtro",
//! and the cards with their connectors on a surface that pans by
//! scrolling, by dragging with the mouse and with the arrow keys once
//! focused, with floating controls to zoom, see everything and go to
//! oneself.
//!
//! The server draws the whole canvas ([`super::layout::layout`]) with the
//! branches [`super::layout::initial_open`] opens: the top, the chain down
//! to the reader and their own branch (S9), and the chain down to the
//! person the URL asks for (`?persona=<id>`). The browser keeps it, centres
//! the reader (or that person, with the focus), and redraws it when a
//! branch opens or closes (a counter, "Ir a mí", the search), the zoom
//! changes or the URL does (`?area=<id>`, `?persona=<id>`). Collapsed
//! branches are not drawn at all. The zoom scales the stage
//! ([`super::view::stage_style`]) and keeps the centre of the viewport in
//! place.

use std::collections::HashMap;

use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

use super::layout::{
    initial_open, layout, open_branches, seniority_chip, Flips, Layout, CARD_H, CARD_W,
};
use super::tree::{chain_to, chains, find};
use super::view::{
    can_zoom_in, can_zoom_out, centre_on, clamp_zoom, current_match, fit_zoom, hits_text,
    keep_centre, landing, ringed_card, same_zoom, search, stage_style, step_match, wheel_pixels,
    wheel_zoom, zoom_in, zoom_label, zoom_out, Landing, Selected,
};
use super::{org_chart, parse_filter, parse_person_id, ChartData, OrgNode};
use crate::attendance::clock::refusal_text;
use crate::people::page::highlight;
use crate::people::profile::profile_href;
use crate::people::{PeopleTab, PeopleTabs, NO_POSITION};
use crate::permissions::{held, Permission};
use crate::shell::nav::{DIRECTORY_ROUTE, ORG_CHART_ROUTE};
use crate::ui::{Avatar, AvatarSize, Icon, IconName, PageHeader};

/// The área filter's parameter of the URL.
pub const AREA_PARAM: &str = "area";

/// The parameter of the person to show (the links of the directory and of
/// the public profile, S4).
pub const PERSON_PARAM: &str = "persona";

/// The page with área `filter` (none: everybody).
pub fn chart_href(filter: Option<Uuid>) -> String {
    match filter {
        Some(area) => format!("{ORG_CHART_ROUTE}?{AREA_PARAM}={area}"),
        None => ORG_CHART_ROUTE.to_owned(),
    }
}

/// Organigrama: the tabs, the filter and the canvas of the reader's
/// company.
#[component]
pub fn OrgChartPage() -> impl IntoView {
    // The page fills the window under the top bar and never scrolls by
    // itself (L16): the top bar is `--spacing-topbar` (style/tailwind.css)
    // and `3rem` is the main area's padding, 1.5rem above and below. Below
    // 36rem of height the page stops shrinking (the canvas keeps its 20rem)
    // and scrolls instead.
    view! {
        <div
            data-organigrama="pagina"
            class="flex h-[calc(100dvh-var(--spacing-topbar)-3rem)] min-h-[36rem] flex-col gap-3 sm:gap-4"
        >
            <PageHeader title="Personas"/>
            <Await future=org_chart() let:data>
                {match data.clone() {
                    Ok(chart) => view! { <OrgChartView chart/> }.into_any(),
                    Err(err) => view! {
                        <PeopleTabs active=PeopleTab::OrgChart/>
                        <p role="alert" class="mt-4 rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                            {refusal_text(&err)}
                        </p>
                    }
                    .into_any(),
                }}
            </Await>
        </div>
    }
}

/// What a card shows of its person, beyond its place.
#[derive(Clone, Debug)]
struct CardData {
    name: String,
    position: String,
    /// Only for a reader who holds the directory.
    email: Option<String>,
    chip: String,
    manager: Option<String>,
}

/// Every person of the forest by id, with their manager's name.
fn cards_of(forest: &[OrgNode], today: chrono::NaiveDate) -> HashMap<Uuid, CardData> {
    fn walk(
        node: &OrgNode,
        manager: Option<&str>,
        today: chrono::NaiveDate,
        out: &mut HashMap<Uuid, CardData>,
    ) {
        let name = node.full_name();
        for child in &node.children {
            walk(child, Some(&name), today, out);
        }
        out.insert(
            node.id,
            CardData {
                position: node.position.trim().to_owned(),
                email: node.email.clone(),
                chip: seniority_chip(node.hire_date, today),
                manager: manager.map(str::to_owned),
                name,
            },
        );
    }
    let mut out = HashMap::new();
    for root in forest {
        walk(root, None, today, &mut out);
    }
    out
}

/// How many people of área `area` the chart holds.
fn people_in(forest: &[OrgNode], area: Uuid) -> usize {
    forest
        .iter()
        .map(|node| usize::from(node.department_id == Some(area)) + people_in(&node.children, area))
        .sum()
}

/// What follows "Área Operaciones: " for `count` people of the área (one
/// or more): "8 personas. Las tarjetas punteadas son jefes de otra área.".
fn filter_text(count: usize) -> String {
    match count {
        1 => "1 persona. Las tarjetas punteadas son jefes de otra área.".to_owned(),
        n => format!("{n} personas. Las tarjetas punteadas son jefes de otra área."),
    }
}

/// The banner of an área nobody belongs to.
const NOBODY_IN_AREA: &str = "Nadie pertenece al área seleccionada.";

const PILL: &str = "inline-flex items-center rounded-pill bg-neutral-subtle px-2.5 py-0.5 text-xs font-semibold whitespace-nowrap text-neutral-fg";
const PILL_BRAND: &str = "inline-flex items-center rounded-pill bg-brand-50 px-2.5 py-0.5 text-xs font-semibold whitespace-nowrap text-brand-700";

/// The chart once the server answered.
#[component]
fn OrgChartView(chart: ChartData) -> impl IntoView {
    let ChartData {
        tree,
        departments,
        today,
        me,
    } = chart;
    let empty = tree.is_empty();
    let cards = StoredValue::new(cards_of(&tree, today));
    // The reader, only when the chart holds them (no legajo, or somebody
    // left out of it, starts at the top and has no "Ir a mí").
    let me = me.filter(|me| find(&tree, *me).is_some());
    let forest = StoredValue::new(tree);
    let query = use_query_map();
    // Only an área of this company filters: any other value (unparsable,
    // deleted, another company's) is no filter.
    let areas = StoredValue::new(
        departments
            .iter()
            .map(|department| department.id)
            .collect::<std::collections::HashSet<Uuid>>(),
    );
    let filter = Memo::new(move |_| {
        query
            .with(|query| query.get_str(AREA_PARAM).and_then(parse_filter))
            .filter(|area| areas.with_value(|areas| areas.contains(area)))
    });
    // The person the URL asks for (`?persona=`): only somebody the chart
    // shows; any other value is no parameter at all.
    let persona = Memo::new(move |_| {
        let filter = filter.get();
        query
            .with(|query| query.get_str(PERSON_PARAM).and_then(parse_person_id))
            .filter(|id| forest.with_value(|forest| chain_to(forest, *id, filter).is_some()))
    });
    // The one source of the open branches (R2-002): what the page opens by
    // itself, the chains of the search's current matches, and the reader's
    // changes by hand (counters, "Ir a mí") on top.
    let flips = RwSignal::new(Flips::default());
    let initial = Memo::new(move |_| {
        let (filter, focus) = (filter.get(), persona.get());
        forest.with_value(|forest| initial_open(forest, me, filter, focus))
    });
    let search_text = RwSignal::new(String::new());
    let matches = Memo::new(move |_| {
        let filter = filter.get();
        search_text.with(|text| forest.with_value(|forest| search(forest, text, filter)))
    });
    let searched = Memo::new(move |_| {
        let filter = filter.get();
        matches.with(|found| forest.with_value(|forest| chains(forest, found, filter)))
    });
    let open = Memo::new(move |_| {
        let filter = filter.get();
        initial.with(|initial| {
            searched.with(|searched| {
                flips.with(|flips| open_branches(initial, searched, flips, filter))
            })
        })
    });
    let canvas_layout = Memo::new(move |_| {
        let filter = filter.get();
        open.with(|open| forest.with_value(|forest| layout(forest, open, filter)))
    });
    let directory = held().has(Permission::Directory);
    let zoom = RwSignal::new(1.0_f64);
    let selected = RwSignal::new(Selected::default());
    let searching = Memo::new(move |_| search_text.with(|text| !text.trim().is_empty()));
    // The match shown: the one moved to while the search and the filter
    // stay; the first after either changes (R3-001).
    let current = Memo::new(move |_| {
        let filter = filter.get();
        let total = matches.with(Vec::len);
        selected
            .with(|selected| search_text.with(|text| current_match(selected, filter, text, total)))
    });
    let ringed = Memo::new(move |_| {
        matches.with(|found| ringed_card(searching.get(), found, current.get(), persona.get()))
    });
    // "Ir a mí" while the filter shows the reader (R3-003).
    let me_shown = Memo::new(move |_| {
        let filter = filter.get();
        me.filter(|me| forest.with_value(|forest| chain_to(forest, *me, filter).is_some()))
    });
    let surface = NodeRef::<html::Section>::new();

    // The one centring routine (R2-001): puts the card of `id` in the
    // centre of the canvas (or, at the top, centred across) and gives it
    // the focus when asked. It acts at once, so the view and the focus are
    // right in the same task (defects B and C of L15), and again on the
    // next frame, once a branch it opened is drawn.
    let centre = move |id: Uuid, focus: Focus, rest: Rest| {
        let apply = move || {
            let Some(surface) = surface.get_untracked() else {
                return;
            };
            let Some(card) = canvas_layout.with_untracked(|l| l.card(id).cloned()) else {
                return;
            };
            if focus == Focus::Give {
                focus_card(id);
            }
            let (left, down) = centre_on(
                card.x,
                card.y,
                zoom.get_untracked(),
                f64::from(surface.client_width()),
                f64::from(surface.client_height()),
            );
            surface.set_scroll_left(left as i32);
            surface.set_scroll_top(match rest {
                Rest::Centred => down as i32,
                Rest::AtTop => 0,
            });
        };
        apply();
        request_animation_frame(apply);
    };
    // Opens the chain down to `id` and centres it.
    let go_to = move |id: Uuid, focus: Focus| {
        let filter = filter.get_untracked();
        if let Some(chain) = forest.with_value(|forest| chain_to(forest, id, filter)) {
            flips.update(|flips| flips.open(filter, chain));
        }
        centre(id, focus, Rest::Centred);
    };
    // The view the reader arrives at: the person asked for, or oneself
    // (S9), or the top of the company.
    // The rule of L17 ([`landing`]): the person asked for (with the focus
    // when `focus` says so), else the reader when the filter shows them,
    // else the top of the filtered tree, fully in view.
    let home = move |focus: Focus| {
        let persona = persona.get_untracked();
        let first = canvas_layout.with_untracked(|l| l.cards.first().map(|card| card.id));
        match landing(persona, me_shown.get_untracked(), first) {
            Some(Landing::Centred(id)) if Some(id) == persona => centre(id, focus, Rest::Centred),
            Some(Landing::Centred(id)) => centre(id, Focus::Keep, Rest::Centred),
            Some(Landing::Top(id)) => centre(id, Focus::Keep, Rest::AtTop),
            None => {}
        }
    };
    // In the browser, on arrival and whenever the URL asks for another
    // person: the view of S9, or that person with the focus.
    Effect::new(move |_| {
        persona.track();
        home(Focus::Give);
    });
    // The zoom keeps the point under the centre of the viewport in place.
    let zoom_to = move |next: f64| {
        let old = zoom.get_untracked();
        let next = clamp_zoom(next);
        if same_zoom(next, old) {
            return;
        }
        let scroll = surface.get_untracked().map(|surface| {
            (
                keep_centre(
                    f64::from(surface.scroll_left()),
                    f64::from(surface.client_width()),
                    old,
                    next,
                ),
                keep_centre(
                    f64::from(surface.scroll_top()),
                    f64::from(surface.client_height()),
                    old,
                    next,
                ),
            )
        });
        zoom.set(next);
        if let Some((left, top)) = scroll {
            request_animation_frame(move || {
                if let Some(surface) = surface.get_untracked() {
                    surface.set_scroll_left(left as i32);
                    surface.set_scroll_top(top as i32);
                }
            });
        }
    };
    let fit = move || {
        let Some(viewport) = surface.get_untracked() else {
            return;
        };
        let (width, height) = canvas_layout.with_untracked(|l| (l.width, l.height));
        zoom.set(fit_zoom(
            width,
            height,
            f64::from(viewport.client_width()),
            f64::from(viewport.client_height()),
        ));
        request_animation_frame(move || {
            if let Some(surface) = surface.get_untracked() {
                surface.set_scroll_left(0);
                surface.set_scroll_top(0);
            }
        });
    };
    // The search: the chains of the current matches open (a branch the
    // reader closed by hand above one opens again) and the match shown is
    // centred.
    let show_match = move |index: usize| {
        let filter = filter.get_untracked();
        let query = search_text.with_untracked(|text| text.trim().to_owned());
        selected.set(Selected {
            filter,
            query,
            index,
        });
        if let Some(id) = matches.with_untracked(|found| found.get(index).copied()) {
            centre(id, Focus::Keep, Rest::Centred);
        }
    };
    let on_search = move |text: String| {
        search_text.set(text);
        let filter = filter.get_untracked();
        let opened = searched.get_untracked();
        flips.update(|flips| flips.release(filter, opened));
        show_match(0);
    };
    let step = move |forward: bool| {
        let total = matches.with_untracked(Vec::len);
        show_match(step_match(current.get_untracked(), total, forward));
    };
    // Another área (defect 4 of L16 and the defect of L17), never on
    // arrival (the arrival is the effect above): during a search, the first
    // match under the new filter, through `show_match`, which resets the
    // index there, so the ringed card is the centred one; outside a search,
    // where the view lands by the rule of L17.
    Effect::new(move |previous: Option<Option<Uuid>>| {
        let now = filter.get();
        if previous.is_some_and(|before| before != now) {
            if searching.get_untracked() {
                show_match(0);
            } else {
                home(Focus::Keep);
            }
        }
        now
    });
    let clear = move || {
        search_text.set(String::new());
        selected.set(Selected::default());
        home(Focus::Keep);
    };

    let navigate = use_navigate();
    let on_area = move |ev: leptos::ev::Event| {
        let filter = parse_filter(&event_target_value(&ev));
        navigate(&chart_href(filter), Default::default());
    };
    let options = departments.clone();
    let area_name = move |area: Uuid| {
        departments
            .iter()
            .find(|department| department.id == area)
            .map(|department| department.name.clone())
            .unwrap_or_default()
    };
    let filter_banner = move || {
        filter.get().map(|area| {
            let count = forest.with_value(|forest| people_in(forest, area));
            let text = if count == 0 {
                view! { <span>{NOBODY_IN_AREA}</span> }.into_any()
            } else {
                view! {
                    <span>"Área " <b class="font-semibold">{area_name(area)}</b> {format!(": {}", filter_text(count))}</span>
                }
                .into_any()
            };
            view! { <p role="status" class=BANNER>{text}</p> }
        })
    };
    let person_banner = move || {
        (!searching.get())
            .then(|| persona.get())
            .flatten()
            .map(|id| {
                let name = cards.with_value(|cards| cards.get(&id).map(|card| card.name.clone()));
                view! {
                    <p role="status" class=BANNER>
                        <span>"Mostrando a " <b class="font-semibold">{name}</b></span>
                        <a href=DIRECTORY_ROUTE class=BANNER_ACTION>
                            <Icon name=IconName::ArrowLeft size=16/>
                            "Volver al directorio"
                        </a>
                    </p>
                }
            })
    };
    let nobody_banner = move || {
        (searching.get() && matches.with(Vec::is_empty)).then(|| {
            let text = search_text.get().trim().to_owned();
            view! {
                <p role="status" class=BANNER>
                    <span>"No hay nadie que coincida con " <b class="font-semibold">{format!("«{text}»")}</b> "."</span>
                    <button type="button" class=BANNER_ACTION on:click=move |_| clear()>"Limpiar búsqueda"</button>
                </p>
            }
        })
    };
    let placeholder = if directory {
        "Buscar por nombre o email"
    } else {
        "Buscar por nombre"
    };
    let hits = move || {
        if searching.get() {
            hits_text(current.get(), matches.with(Vec::len))
        } else {
            String::new()
        }
    };
    let tools = (!empty).then(|| {
        view! {
            <div class="flex flex-wrap items-center gap-2 pb-2">
                <form
                    role="search"
                    class="flex h-11 w-full min-w-0 items-center gap-1 rounded-control border border-line-strong bg-surface pr-1 pl-3 focus-within:outline-2 focus-within:outline-brand-600 sm:h-10 sm:w-80"
                    on:submit=|ev| ev.prevent_default()
                >
                    <Icon name=IconName::Search size=18 class="shrink-0 text-ink-muted"/>
                    <label for="org-buscar" class="sr-only">"Buscar en el organigrama"</label>
                    <input
                        id="org-buscar"
                        type="text"
                        role="searchbox"
                        enterkeyhint="search"
                        placeholder=placeholder
                        autocomplete="off"
                        class="h-full min-w-0 flex-1 border-0 bg-transparent text-sm text-ink outline-none placeholder:text-ink-subtle"
                        prop:value=move || search_text.get()
                        on:input=move |ev| on_search(event_target_value(&ev))
                        on:keydown=move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
                            "Enter" => {
                                ev.prevent_default();
                                step(!ev.shift_key());
                            }
                            "Escape" if searching.get_untracked() => {
                                ev.prevent_default();
                                clear();
                            }
                            _ => {}
                        }
                    />
                    <span role="status" aria-live="polite" class="px-1 text-xs whitespace-nowrap text-ink-muted tabular-nums">{hits}</span>
                    {move || (searching.get() && !matches.with(Vec::is_empty)).then(|| view! {
                        <button type="button" aria-label="Coincidencia anterior" title="Anterior" class=MINI on:click=move |_| step(false)>
                            <Icon name=IconName::ChevronUp size=16/>
                        </button>
                        <button type="button" aria-label="Coincidencia siguiente" title="Siguiente" class=MINI on:click=move |_| step(true)>
                            <Icon name=IconName::ChevronDown size=16/>
                        </button>
                    })}
                    {move || searching.get().then(|| view! {
                        <button type="button" aria-label="Limpiar búsqueda" title="Limpiar búsqueda" class=MINI on:click=move |_| clear()>
                            <Icon name=IconName::X size=16/>
                        </button>
                    })}
                </form>
                <label for="org-area" class="sr-only">"Filtrar por área"</label>
                <select
                    id="org-area"
                    prop:value=move || filter.get().map(|area| area.to_string()).unwrap_or_default()
                    class=move || if filter.get().is_some() {
                        "h-11 flex-1 rounded-control border border-brand-600 bg-brand-50 px-3 text-sm font-semibold text-brand-700 sm:h-10 sm:flex-none"
                    } else {
                        "h-11 flex-1 rounded-control border border-line-strong bg-surface px-3 text-sm text-ink sm:h-10 sm:flex-none"
                    }
                    on:change=on_area
                >
                    <option value="" selected=move || filter.get().is_none()>"Todas las áreas"</option>
                    {options.into_iter().map(|department| {
                        let id = department.id;
                        view! {
                            <option value=id.to_string() selected=move || filter.get() == Some(id)>
                                {department.name}
                            </option>
                        }
                    }).collect_view()}
                </select>
                {move || filter.get().is_some().then(|| view! {
                    <a
                        href=ORG_CHART_ROUTE
                        class="inline-flex h-8 items-center rounded-control px-2 text-sm font-semibold text-brand-600 hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-brand-600"
                    >
                        "Quitar filtro"
                    </a>
                })}
            </div>
        }
    });
    let drag = StoredValue::new(None::<(i32, i32)>);
    let on_down = move |ev: leptos::ev::PointerEvent| {
        if ev.pointer_type() != "mouse" || ev.button() != 0 {
            return;
        }
        if on_control(&ev) {
            return;
        }
        drag.set_value(Some((ev.client_x(), ev.client_y())));
    };
    let on_move = move |ev: leptos::ev::PointerEvent| {
        let Some((x, y)) = drag.get_value() else {
            return;
        };
        if let Some(surface) = surface.get_untracked() {
            surface.set_scroll_left(surface.scroll_left() - (ev.client_x() - x));
            surface.set_scroll_top(surface.scroll_top() - (ev.client_y() - y));
        }
        drag.set_value(Some((ev.client_x(), ev.client_y())));
    };
    let on_up = move |_: leptos::ev::PointerEvent| drag.set_value(None);
    // Ctrl/⌘ + wheel (and a pinch on a trackpad, which arrives as one)
    // zooms; the plain wheel scrolls as always.
    let on_wheel = move |ev: leptos::ev::WheelEvent| {
        if ev.ctrl_key() || ev.meta_key() {
            ev.prevent_default();
            let pixels = wheel_pixels(ev.delta_y(), ev.delta_mode());
            zoom_to(wheel_zoom(zoom.get_untracked(), pixels));
        }
    };
    let on_canvas_key = move |ev: leptos::ev::KeyboardEvent| {
        if !on_surface(&ev) {
            return;
        }
        match ev.key().as_str() {
            "+" | "=" => {
                ev.prevent_default();
                zoom_to(zoom_in(zoom.get_untracked()));
            }
            "-" => {
                ev.prevent_default();
                zoom_to(zoom_out(zoom.get_untracked()));
            }
            _ => {}
        }
    };
    let controls = (!empty).then(|| {
        view! {
            <div
                role="group"
                aria-label="Controles del organigrama"
                class="absolute right-3 bottom-4 z-10 flex flex-col items-center overflow-hidden rounded-control border border-line bg-surface shadow-overlay sm:top-4 sm:right-4 sm:bottom-auto"
            >
                <button
                    type="button"
                    aria-label="Acercar"
                    title="Acercar"
                    class=CONTROL
                    disabled=move || !can_zoom_in(zoom.get())
                    on:click=move |_| zoom_to(zoom_in(zoom.get_untracked()))
                >
                    <Icon name=IconName::Plus size=20/>
                </button>
                <output aria-label="Nivel de zoom" class="py-0.5 text-xs font-semibold text-ink-muted tabular-nums">
                    {move || zoom_label(zoom.get())}
                </output>
                <button
                    type="button"
                    aria-label="Alejar"
                    title="Alejar"
                    class=CONTROL
                    disabled=move || !can_zoom_out(zoom.get())
                    on:click=move |_| zoom_to(zoom_out(zoom.get_untracked()))
                >
                    <Icon name=IconName::Minus size=20/>
                </button>
                <button type="button" aria-label="Ver todo el organigrama" title="Ver todo" class=CONTROL on:click=move |_| fit()>
                    <Icon name=IconName::Scan size=20/>
                </button>
                {move || me_shown.get().map(|me| view! {
                    <button type="button" aria-label="Ir a mí" title="Ir a mí" class=CONTROL on:click=move |_| go_to(me, Focus::Give)>
                        <Icon name=IconName::CircleUser size=20/>
                    </button>
                })}
            </div>
        }
    });
    let body = if empty {
        view! {
            <div class="flex h-full flex-col items-center justify-center px-6 py-12 text-center">
                <span class="mb-4 inline-flex size-14 items-center justify-center rounded-pill bg-brand-50 text-brand-600">
                    <Icon name=IconName::Network size=28/>
                </span>
                <h2 class="text-base font-semibold text-ink">"Todavía no hay nadie en el organigrama"</h2>
                <p class="mt-1 max-w-md text-sm text-ink-muted">
                    "Cuando RR.HH. cargue a las personas de la empresa y a sus jefes, vas a ver acá cómo está organizada."
                </p>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="relative" style=move || canvas_layout.with(|l| stage_style(l, zoom.get()).outer)>
                <div class="absolute top-0 left-0" style=move || canvas_layout.with(|l| stage_style(l, zoom.get()).inner)>
                    <svg
                        aria-hidden="true"
                        class="pointer-events-none absolute top-0 left-0 overflow-visible"
                        width=move || canvas_layout.with(|l| l.width)
                        height=move || canvas_layout.with(|l| l.height)
                    >
                        <path d=move || canvas_layout.with(|l| l.path(false)) fill="none" class="stroke-neutral" stroke-width="1.5"/>
                        <path d=move || canvas_layout.with(|l| l.path(true)) fill="none" class="stroke-neutral" stroke-width="1.5" stroke-dasharray="4 4"/>
                    </svg>
                    <For
                        each=move || canvas_layout.with(|l| l.cards.iter().map(|card| card.id).collect::<Vec<_>>())
                        key=|id| *id
                        children=move |id| view! {
                            <Card id cards canvas_layout open flips filter ringed search_text me=me == Some(id) directory/>
                        }
                    />
                </div>
            </div>
        }
        .into_any()
    };
    view! {
        <div class="flex shrink-0 flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
            <PeopleTabs active=PeopleTab::OrgChart/>
            {tools}
        </div>
        // The banners never sit over the cards (defects 1 and 2 of L16):
        // they take their own row above the canvas.
        <div data-organigrama="avisos" class="flex shrink-0 flex-col items-start gap-2 empty:hidden">
            {person_banner}
            {nobody_banner}
            {filter_banner}
        </div>
        <div class="relative min-h-80 flex-1">
            <section
                node_ref=surface
                tabindex="0"
                aria-label="Organigrama de la empresa. Arrastrá o usá las flechas para moverte; + y − acercan y alejan."
                data-organigrama="lienzo"
                class="org-dots relative h-full cursor-grab overflow-auto rounded-card border border-line bg-canvas focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600 active:cursor-grabbing"
                on:pointerdown=on_down
                on:pointermove=on_move
                on:pointerup=on_up
                on:pointerleave=on_up
                on:wheel=on_wheel
                on:keydown=on_canvas_key
            >
                {body}
            </section>
            {controls}
        </div>
    }
}

const BANNER: &str = "flex max-w-full flex-wrap items-center gap-x-3 gap-y-1 rounded-control border border-line bg-surface py-2 pr-2 pl-3.5 text-sm";
const BANNER_ACTION: &str = "inline-flex h-8 shrink-0 items-center gap-1.5 rounded-control px-2 text-sm font-semibold text-brand-600 hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-brand-600";
const MINI: &str = "inline-flex size-8 shrink-0 items-center justify-center rounded-control text-ink-muted hover:bg-surface-muted hover:text-ink focus-visible:outline-2 focus-visible:outline-brand-600";
const CONTROL: &str = "inline-flex size-11 items-center justify-center text-ink hover:bg-surface-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600 disabled:cursor-not-allowed disabled:text-ink-subtle disabled:hover:bg-transparent sm:size-10";

/// The id of the card of `id` (what "Ir a mí" and `?persona=` focus).
fn card_id(id: Uuid) -> String {
    format!("org-card-{id}")
}

/// Gives the card of `id` the focus.
fn focus_card(id: Uuid) {
    use leptos::wasm_bindgen::JsCast;
    if let Some(card) = document()
        .get_element_by_id(&card_id(id))
        .and_then(|element| element.dyn_into::<leptos::web_sys::HtmlElement>().ok())
    {
        let _ = card.focus();
    }
}

/// Whether a key went down on the canvas itself (not on a card's link or
/// button, nor in a field).
fn on_surface(ev: &leptos::ev::KeyboardEvent) -> bool {
    ev.target() == ev.current_target()
}

/// Whether the pointer went down on a link or a button (they keep their
/// click; the surface does not pan).
fn on_control(ev: &leptos::ev::PointerEvent) -> bool {
    use leptos::wasm_bindgen::JsCast;
    ev.target()
        .and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .and_then(|element| element.closest("a, button").ok().flatten())
        .is_some()
}

/// One person on the canvas, placed by the layout.
#[component]
fn Card(
    id: Uuid,
    cards: StoredValue<HashMap<Uuid, CardData>>,
    canvas_layout: Memo<Layout>,
    open: Memo<std::collections::HashSet<Uuid>>,
    flips: RwSignal<Flips>,
    filter: Memo<Option<Uuid>>,
    /// The card the search or the URL points at.
    ringed: Memo<Option<Uuid>>,
    /// The search, marked in the name and the e-mail.
    search_text: RwSignal<String>,
    me: bool,
    directory: bool,
) -> impl IntoView {
    let Some(data) = cards.with_value(|cards| cards.get(&id).cloned()) else {
        return ().into_any();
    };
    let placed = move || canvas_layout.with(|l| l.card(id).cloned());
    let style = move || {
        placed()
            .map(|card| {
                format!(
                    "left:{}px;top:{}px;width:{CARD_W}px;height:{CARD_H}px",
                    card.x, card.y
                )
            })
            .unwrap_or_default()
    };
    // Memos: a new layout (another branch opened) re-renders what depends
    // on them only when they change, so the counter keeps the focus.
    let other_area = Memo::new(move |_| placed().is_some_and(|card| card.other_area));
    let toggles = Memo::new(move |_| placed().is_some_and(|card| card.toggles));
    let expanded = move || open.with(|open| open.contains(&id));
    let class = move || {
        let mut class = String::from("absolute flex flex-col rounded-card bg-surface shadow-card ");
        class.push_str(if me {
            "border-[3px] border-brand-600 px-3.5 pt-7 pb-2.5"
        } else if other_area.get() {
            "border border-dashed border-line-strong bg-surface-muted px-4 pt-[30px] pb-3"
        } else {
            "border border-line-strong px-4 pt-[30px] pb-3"
        });
        if ringed.get() == Some(id) {
            class.push_str(" ring-[3px] ring-warning-fg ring-offset-[3px] ring-offset-surface");
        }
        class
    };
    let heading = format!("org-n-{id}");
    let labelled_by = heading.clone();
    let name = data.name.clone();
    let reports = Memo::new(move |_| placed().map_or(0, |card| card.reports));
    let toggle_label = {
        let name = name.clone();
        move || {
            let verb = if expanded() { "Ocultar" } else { "Mostrar" };
            let reports = reports.get();
            if reports == 1 {
                format!("{verb} el reporte directo de {name}")
            } else {
                format!("{verb} los {reports} reportes directos de {name}")
            }
        }
    };
    let go = directory.then(|| {
        view! {
            <a
                href=profile_href(id)
                aria-label=format!("Ir al perfil de {name}")
                title="Ir al perfil"
                class="-mr-1.5 inline-flex size-8 shrink-0 items-center justify-center rounded-control text-brand-600 hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-brand-600"
            >
                <Icon name=IconName::ArrowUpRight size=16/>
            </a>
        }
    });
    let position = if data.position.is_empty() {
        NO_POSITION.to_owned()
    } else {
        data.position.clone()
    };
    view! {
        <article
            id=card_id(id)
            tabindex="-1"
            class=class
            style=style
            aria-labelledby=labelled_by
            data-card=id.to_string()
            data-ringed=move || (ringed.get() == Some(id)).then_some("true")
        >
            // The avatar rises over the top edge: its own wrapper is
            // positioned (the avatar's root is `relative`, defect A of L15).
            <span class=if me { "absolute -top-[26px] left-3.5 inline-flex rounded-pill ring-[3px] ring-surface" } else { "absolute -top-6 left-4 inline-flex rounded-pill ring-[3px] ring-surface" }>
                <Avatar name=data.name.clone() size=AvatarSize::Lg decorative=true/>
            </span>
            <div class="flex min-w-0 shrink-0 items-center gap-1">
                <h3 id=heading class="min-w-0 flex-1 truncate text-[0.9375rem] leading-[1.375rem] font-bold text-ink" title=data.name.clone()>
                    {
                        let name = data.name.clone();
                        move || search_text.with(|text| highlight(&name, text))
                    }
                </h3>
                {go}
            </div>
            <p class="shrink-0 truncate text-[0.8125rem] leading-5 text-ink-muted">{position}</p>
            {data.email.clone().map(|email| {
                let title = email.clone();
                view! {
                    <p class="shrink-0 truncate text-[0.8125rem] leading-5 text-ink-muted" title=title>
                        {move || search_text.with(|text| highlight(&email, text))}
                    </p>
                }
            })}
            {data.manager.clone().map(|manager| view! { <span class="sr-only">{format!("Reporta a {manager}.")}</span> })}
            <div class="mt-auto flex shrink-0 items-center gap-1.5">
                <span class=PILL title="Antigüedad">{data.chip.clone()}</span>
                {me.then(|| view! { <span class=PILL_BRAND>"Vos"</span> })}
                {move || other_area.get().then(|| view! { <span class=PILL>"Otra área"</span> })}
                <span class="flex-1"></span>
                {move || toggles.get().then(|| {
                    let toggle_label = toggle_label.clone();
                    view! {
                        <button
                            type="button"
                            aria-expanded=move || if expanded() { "true" } else { "false" }
                            aria-label=toggle_label
                            title="Reportes directos"
                            class="inline-flex h-8 items-center gap-1 rounded-pill border border-line-strong bg-surface pr-1.5 pl-2 text-[0.8125rem] font-semibold text-ink hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                            on:click=move |_| {
                                let filter = filter.get_untracked();
                                let current = open.get_untracked();
                                flips.update(|flips| flips.toggle(filter, &current, id));
                            }
                        >
                            <Icon name=IconName::Users size=14/>
                            <span class="tabular-nums">{move || reports.get()}</span>
                            {move || {
                                let turn = if expanded() { "rotate-180 text-ink-muted" } else { "text-ink-muted" };
                                view! { <Icon name=IconName::ChevronDown size=14 class=turn/> }
                            }}
                        </button>
                    }
                })}
            </div>
        </article>
    }
    .into_any()
}

/// Whether centring a card also gives it the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Give,
    Keep,
}

/// Where a centred card rests vertically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rest {
    /// In the middle of the canvas.
    Centred,
    /// At the top (the top of the company on arrival).
    AtTop,
}

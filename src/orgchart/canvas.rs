//! `/panel/organigrama`: the canvas (T4 of `odd/tasks/personas.md`), after
//! `design/personas/03-organigrama.html` and built with [`crate::ui`]: the
//! tabs of Personas, the área filter with "Quitar filtro", and the cards
//! with their connectors on a surface that pans by scrolling, by dragging
//! with the mouse and with the arrow keys once focused.
//!
//! The server draws the whole canvas ([`super::layout::layout`]) with the
//! branches [`super::layout::initial_open`] opens; the browser keeps it and
//! only redraws it when a counter opens or closes a branch, or the filter
//! of the URL changes (`?area=<id>`, which a reload or a shared link
//! keeps). Collapsed branches are not drawn at all.
//!
//! What T5 adds (zoom, "ir a mí", search, centring on a person) acts on the
//! surface's scroll and on [`stage_style`], the one place the stage is
//! sized.

use std::collections::HashMap;

use leptos::html;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

use super::layout::{initial_open, layout, seniority_chip, Flips, Layout, CARD_H, CARD_W};
use super::{org_chart, parse_filter, ChartData, OrgNode};
use crate::attendance::clock::refusal_text;
use crate::people::profile::profile_href;
use crate::people::{PeopleTab, PeopleTabs};
use crate::permissions::{held, Permission};
use crate::shell::nav::ORG_CHART_ROUTE;
use crate::ui::{Avatar, AvatarSize, Icon, IconName, PageHeader};

/// The área filter's parameter of the URL.
pub const AREA_PARAM: &str = "area";

/// The page with área `filter` (none: everybody).
pub fn chart_href(filter: Option<Uuid>) -> String {
    match filter {
        Some(area) => format!("{ORG_CHART_ROUTE}?{AREA_PARAM}={area}"),
        None => ORG_CHART_ROUTE.to_owned(),
    }
}

/// The size of the stage the cards are placed on: the one place a zoom
/// (T5) would scale it.
pub fn stage_style(layout: &Layout) -> String {
    format!("width:{}px;height:{}px", layout.width, layout.height)
}

/// Organigrama: the tabs, the filter and the canvas of the reader's
/// company.
#[component]
pub fn OrgChartPage() -> impl IntoView {
    view! {
        <div data-organigrama="pagina" class="pb-6">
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
    email: String,
    chip: String,
    reports: u32,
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
                reports: node.reports,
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

/// "Área Operaciones: 8 personas. Las tarjetas punteadas son jefes de otra
/// área." (or that nobody belongs to it).
fn filter_text(count: usize) -> String {
    match count {
        0 => "Nadie pertenece al área seleccionada.".to_owned(),
        1 => "1 persona. Las tarjetas punteadas son jefes de otra área.".to_owned(),
        n => format!("{n} personas. Las tarjetas punteadas son jefes de otra área."),
    }
}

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
    let forest = StoredValue::new(tree);
    let query = use_query_map();
    let filter =
        Memo::new(move |_| query.with(|query| query.get_str(AREA_PARAM).and_then(parse_filter)));
    let flips = RwSignal::new(Flips::default());
    let open = Memo::new(move |_| {
        let filter = filter.get();
        let initial = forest.with_value(|forest| initial_open(forest, me, filter));
        flips.with(|flips| flips.apply(filter, initial))
    });
    let canvas_layout = Memo::new(move |_| {
        let filter = filter.get();
        open.with(|open| forest.with_value(|forest| layout(forest, open, filter)))
    });
    let directory = held().has(Permission::Directory);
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
    let banner = move || {
        filter.get().map(|area| {
            let count = forest.with_value(|forest| people_in(forest, area));
            let name = area_name(area);
            view! {
                <p
                    role="status"
                    class="absolute top-3 left-3 z-10 flex max-w-[calc(100%-1.5rem)] items-center gap-3 rounded-control border border-line bg-surface px-3.5 py-2 text-sm shadow-overlay"
                >
                    <span>"Área " <b class="font-semibold">{name}</b> {format!(": {}", filter_text(count))}</span>
                </p>
            }
        })
    };
    let tools = (!empty).then(|| {
        view! {
            <div class="flex flex-wrap items-center gap-2 pb-2">
                <label for="org-area" class="sr-only">"Filtrar por área"</label>
                <select
                    id="org-area"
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
    let surface = NodeRef::<html::Section>::new();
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
    // Once in the browser: the top of the company in view, as the
    // artboard's first state.
    Effect::new(move |_| {
        if let Some(surface) = surface.get() {
            let root = canvas_layout.with_untracked(|l| l.cards.first().map(|card| card.x));
            if let Some(x) = root {
                let centre = x + CARD_W / 2.0 - f64::from(surface.client_width()) / 2.0;
                surface.set_scroll_left(centre.max(0.0) as i32);
            }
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
            <div class="relative" style=move || canvas_layout.with(stage_style)>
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
                        <Card id cards canvas_layout open flips filter me=me == Some(id) directory/>
                    }
                />
            </div>
            {banner}
        }
        .into_any()
    };
    view! {
        <div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
            <PeopleTabs active=PeopleTab::OrgChart/>
            {tools}
        </div>
        <section
            node_ref=surface
            tabindex="0"
            aria-label="Organigrama de la empresa. Arrastrá o usá las flechas para moverte."
            data-organigrama="lienzo"
            class="org-dots relative mt-3 h-[calc(100vh-19rem)] min-h-[26rem] cursor-grab overflow-auto rounded-card border border-line bg-canvas focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600 active:cursor-grabbing sm:mt-4 sm:h-[calc(100vh-15rem)]"
            on:pointerdown=on_down
            on:pointermove=on_move
            on:pointerup=on_up
            on:pointerleave=on_up
        >
            {body}
        </section>
    }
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
        class
    };
    let heading = format!("org-n-{id}");
    let labelled_by = heading.clone();
    let name = data.name.clone();
    let reports = data.reports;
    let toggle_label = {
        let name = name.clone();
        move || {
            let verb = if expanded() { "Ocultar" } else { "Mostrar" };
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
        "Sin puesto".to_owned()
    } else {
        data.position.clone()
    };
    view! {
        <article class=class style=style aria-labelledby=labelled_by data-card=id.to_string()>
            <Avatar
                name=data.name.clone()
                size=AvatarSize::Lg
                decorative=true
                class=if me { "absolute -top-[26px] left-3.5 rounded-pill ring-[3px] ring-surface" } else { "absolute -top-6 left-4 rounded-pill ring-[3px] ring-surface" }
            />
            <div class="flex min-w-0 items-center gap-1">
                <h3 id=heading class="min-w-0 flex-1 truncate text-[0.9375rem] leading-[1.375rem] font-bold text-ink" title=data.name.clone()>
                    {data.name.clone()}
                </h3>
                {go}
            </div>
            <p class="truncate text-[0.8125rem] leading-5 text-ink-muted">{position}</p>
            <p class="truncate text-[0.8125rem] leading-5 text-ink-muted" title=data.email.clone()>{data.email.clone()}</p>
            {data.manager.clone().map(|manager| view! { <span class="sr-only">{format!("Reporta a {manager}.")}</span> })}
            <div class="mt-auto flex items-center gap-1.5">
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
                                flips.update(|flips| flips.toggle(filter, id));
                            }
                        >
                            <Icon name=IconName::Users size=14/>
                            <span class="tabular-nums">{reports}</span>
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

//! The period and the filters of `/panel/turnos` (S9 and S14 of
//! `odd/tasks/asistencia.md`, T5b): artboards `02-grilla-mensual.html`
//! (weekly or monthly) and `07-filtros.html` ("Filtrar por").
//!
//! Everything the grid is narrowed by lives in the URL, so a reload or a
//! shared link shows the same grid:
//!
//! - the period: `?semana=AAAA-MM-DD` (any day of the week) or
//!   `?vista=mensual&mes=AAAA-MM`; without them the server answers the
//!   company's current week or month, never the browser's date;
//! - the filters, each one only when it is on: `personas` and `plantillas`
//!   and `areas` (comma-separated ids), `estado` (`borrador`, `publicado`
//!   or both) and `conflictos=1` (the "Conflictos (n)" button is the same
//!   switch).
//!
//! The filters narrow the rows the server already sent for the reader
//! ([`Filters::keeps`]), so they never widen what a profile may see; the
//! search of the toolbar is applied on top of them. Sedes, ubicación,
//! jerarquía and unidad de negocio are left out: Nexo has no data for them
//! (decision of 11/12).

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::grid::{GridState, Panel, PAGE_HREF, WEEK_PARAM};
use super::grid_panels::PeopleField;
use super::schedule::{DaySchedule, RuleOrigin, SchedulePerson, ScheduleRange};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Drawer, DrawerFooter, DrawerSection, Icon, IconName,
};

/// Query parameter of the view (`mensual`; anything else is the week).
pub const VIEW_PARAM: &str = "vista";
/// Value of [`VIEW_PARAM`] for the month.
pub const MONTHLY: &str = "mensual";
/// Query parameter of the month shown (`AAAA-MM`).
pub const MONTH_PARAM: &str = "mes";
const PEOPLE_PARAM: &str = "personas";
const PATTERNS_PARAM: &str = "plantillas";
const STATE_PARAM: &str = "estado";
const CONFLICTS_PARAM: &str = "conflictos";
const AREAS_PARAM: &str = "areas";
/// Values of [`STATE_PARAM`].
const DRAFT: &str = "borrador";
const PUBLISHED: &str = "publicado";

/// The span of days the grid shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Period {
    Week,
    Month,
}

impl Period {
    /// What the view selector says.
    pub fn label(self) -> &'static str {
        match self {
            Period::Week => "Semanal",
            Period::Month => "Mensual",
        }
    }
}

/// What narrows the rows of the grid. Every group that is on must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    /// Only these people.
    pub people: Vec<Uuid>,
    /// Only people with a day of one of these patterns.
    pub patterns: Vec<Uuid>,
    /// People with a pending change in the period.
    pub drafts: bool,
    /// People with a published day in the period.
    pub published: bool,
    /// People with a conflict in the period.
    pub conflicts: bool,
    /// Only people of these áreas.
    pub areas: Vec<Uuid>,
}

/// The ids of a comma-separated parameter; what is not an id is dropped.
fn ids(raw: Option<&str>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = Vec::new();
    for id in raw
        .unwrap_or_default()
        .split(',')
        .filter_map(|id| Uuid::parse_str(id.trim()).ok())
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn joined(ids: &[Uuid]) -> String {
    ids.iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

impl Filters {
    /// The filters of the page's URL.
    pub fn from_query(query: &ParamsMap) -> Self {
        let states = query.get_str(STATE_PARAM).unwrap_or_default();
        let has = |value: &str| states.split(',').any(|state| state.trim() == value);
        Self {
            people: ids(query.get_str(PEOPLE_PARAM)),
            patterns: ids(query.get_str(PATTERNS_PARAM)),
            drafts: has(DRAFT),
            published: has(PUBLISHED),
            conflicts: query.get_str(CONFLICTS_PARAM) == Some("1"),
            areas: ids(query.get_str(AREAS_PARAM)),
        }
    }

    /// The query pairs of the filters that are on, in a fixed order.
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if !self.people.is_empty() {
            pairs.push((PEOPLE_PARAM, joined(&self.people)));
        }
        if !self.patterns.is_empty() {
            pairs.push((PATTERNS_PARAM, joined(&self.patterns)));
        }
        let states: Vec<&str> = [(self.drafts, DRAFT), (self.published, PUBLISHED)]
            .into_iter()
            .filter_map(|(on, value)| on.then_some(value))
            .collect();
        if !states.is_empty() {
            pairs.push((STATE_PARAM, states.join(",")));
        }
        if self.conflicts {
            pairs.push((CONFLICTS_PARAM, "1".to_owned()));
        }
        if !self.areas.is_empty() {
            pairs.push((AREAS_PARAM, joined(&self.areas)));
        }
        pairs
    }

    /// How many groups are on (the badge of "Filtrar").
    pub fn count(&self) -> usize {
        [
            !self.people.is_empty(),
            !self.patterns.is_empty(),
            self.drafts || self.published,
            self.conflicts,
            !self.areas.is_empty(),
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }

    /// The same filters with the conflict switch flipped ("Conflictos (n)").
    pub fn toggled_conflicts(&self) -> Self {
        Self {
            conflicts: !self.conflicts,
            ..self.clone()
        }
    }

    /// Whether `person`, with the `days` of the period, stays in the grid.
    /// Both states on, or none, is no filter by state.
    pub fn keeps(&self, person: &SchedulePerson, days: &[DaySchedule]) -> bool {
        let own = || days.iter().filter(|day| day.employee_id == person.id);
        let by_state = match (self.drafts, self.published) {
            (true, false) => own().any(|day| day.draft),
            (false, true) => own().any(|day| day.rules.iter().any(|rule| !rule.draft)),
            _ => true,
        };
        (self.people.is_empty() || self.people.contains(&person.id))
            && (self.areas.is_empty()
                || person
                    .area_id
                    .is_some_and(|area| self.areas.contains(&area)))
            && (self.patterns.is_empty()
                || own().any(|day| {
                    day.rules.iter().any(|rule| {
                        matches!(
                            rule.origin,
                            RuleOrigin::Pattern { pattern_id, .. }
                                if self.patterns.contains(&pattern_id)
                        )
                    })
                }))
            && (!self.conflicts || own().any(DaySchedule::conflicts))
            && by_state
    }
}

/// The page showing `period` around `anchor` (any day of it) with
/// `filters` on.
pub fn grid_href(period: Period, anchor: NaiveDate, filters: &Filters) -> String {
    let mut href = match period {
        Period::Week => format!("{PAGE_HREF}?{WEEK_PARAM}={}", anchor.format("%Y-%m-%d")),
        Period::Month => format!(
            "{PAGE_HREF}?{VIEW_PARAM}={MONTHLY}&{MONTH_PARAM}={:04}-{:02}",
            anchor.year(),
            anchor.month()
        ),
    };
    for (key, value) in filters.pairs() {
        href.push_str(&format!("&{key}={value}"));
    }
    href
}

/// The period of the page's URL and the raw value the server reads for it
/// (empty: the company's current week or month).
pub fn period_of(query: &ParamsMap) -> (Period, String) {
    if query.get_str(VIEW_PARAM) == Some(MONTHLY) {
        (
            Period::Month,
            query.get_str(MONTH_PARAM).unwrap_or_default().to_owned(),
        )
    } else {
        (
            Period::Week,
            query.get_str(WEEK_PARAM).unwrap_or_default().to_owned(),
        )
    }
}

/// The patterns that appear in the period, by name: what "Plantilla"
/// offers.
pub fn patterns_of(range: &ScheduleRange) -> Vec<(Uuid, String)> {
    let mut patterns: Vec<(Uuid, String)> = Vec::new();
    for rule in range.days.iter().flat_map(|day| day.rules.iter()) {
        if let RuleOrigin::Pattern {
            pattern_id, name, ..
        } = &rule.origin
        {
            if !patterns.iter().any(|(id, _)| id == pattern_id) {
                patterns.push((*pattern_id, name.clone()));
            }
        }
    }
    patterns.sort_by_key(|(_, name)| name.to_lowercase());
    patterns
}

/// The áreas of the people the reader sees, by name: what "Área" offers.
pub fn areas_of(range: &ScheduleRange) -> Vec<(Uuid, String)> {
    let mut areas: Vec<(Uuid, String)> = Vec::new();
    for person in &range.people {
        if let (Some(id), Some(name)) = (person.area_id, person.area.as_ref()) {
            if !areas.iter().any(|(seen, _)| *seen == id) {
                areas.push((id, name.clone()));
            }
        }
    }
    areas.sort_by_key(|(_, name)| name.to_lowercase());
    areas
}

// ---------------------------------------------------------------------------
// "Filtrar por"
// ---------------------------------------------------------------------------

/// The fields of "Filtrar por": they start from the filters of the URL each
/// time the panel opens and reach the URL only with "Aplicar".
#[derive(Clone, Copy)]
pub struct FilterForm {
    pub people: RwSignal<Vec<Uuid>>,
    /// The person just chosen in the list (it joins `people`).
    pub adding: RwSignal<String>,
    pub patterns: RwSignal<Vec<Uuid>>,
    pub drafts: RwSignal<bool>,
    pub published: RwSignal<bool>,
    pub conflicts: RwSignal<bool>,
    pub areas: RwSignal<Vec<Uuid>>,
}

impl FilterForm {
    pub fn new() -> Self {
        Self {
            people: RwSignal::new(Vec::new()),
            adding: RwSignal::new(String::new()),
            patterns: RwSignal::new(Vec::new()),
            drafts: RwSignal::new(false),
            published: RwSignal::new(false),
            conflicts: RwSignal::new(false),
            areas: RwSignal::new(Vec::new()),
        }
    }

    /// The form of `filters`.
    pub fn reset(self, filters: &Filters) {
        self.people.set(filters.people.clone());
        self.adding.set(String::new());
        self.patterns.set(filters.patterns.clone());
        self.drafts.set(filters.drafts);
        self.published.set(filters.published);
        self.conflicts.set(filters.conflicts);
        self.areas.set(filters.areas.clone());
    }

    /// The filters the form holds.
    pub fn filters(self) -> Filters {
        Filters {
            people: self.people.get_untracked(),
            patterns: self.patterns.get_untracked(),
            drafts: self.drafts.get_untracked(),
            published: self.published.get_untracked(),
            conflicts: self.conflicts.get_untracked(),
            areas: self.areas.get_untracked(),
        }
    }
}

impl Default for FilterForm {
    fn default() -> Self {
        Self::new()
    }
}

/// One checkbox of a filter group.
#[component]
fn CheckOption(
    #[prop(into)] label: String,
    #[prop(into)] checked: Signal<bool>,
    on_toggle: Callback<bool>,
    id: String,
) -> impl IntoView {
    let input_id = id.clone();
    view! {
        <label for=id class="flex min-h-10 items-center gap-3 text-sm text-ink">
            <input
                type="checkbox"
                id=input_id
                class="size-4.5 shrink-0 accent-brand-600"
                checked=checked.get_untracked()
                prop:checked=move || checked.get()
                on:change=move |ev| on_toggle.run(event_target_checked(&ev))
            />
            {label}
        </label>
    }
}

/// A checkbox that adds or removes `id` from `chosen`.
fn id_option(chosen: RwSignal<Vec<Uuid>>, id: Uuid, label: String, prefix: &str) -> impl IntoView {
    let checked = Signal::derive(move || chosen.with(|chosen| chosen.contains(&id)));
    let on_toggle = Callback::new(move |on: bool| {
        chosen.update(|chosen| {
            chosen.retain(|other| *other != id);
            if on {
                chosen.push(id);
            }
        });
    });
    view! { <CheckOption label checked on_toggle id=format!("{prefix}-{id}")/> }
}

/// A group of the panel that opens and closes (the reference's accordion),
/// with the options inside.
fn group(title: impl IntoView + 'static, body: impl IntoView + 'static) -> impl IntoView {
    view! {
        <details class="group rounded-card border border-line bg-surface">
            <summary class="flex h-12 cursor-pointer list-none items-center justify-between gap-3 px-4 text-base font-semibold text-ink [&::-webkit-details-marker]:hidden">
                <span>{title}</span>
                <Icon name=IconName::ChevronDown size=20 class="shrink-0 transition-transform group-open:rotate-180"/>
            </summary>
            <div class="flex flex-col border-t border-line px-4 py-2">{body}</div>
        </details>
    }
}

/// The checkboxes of `options` (or `none` when there are none), each one
/// adding its id to `chosen`.
fn choices(
    chosen: RwSignal<Vec<Uuid>>,
    options: Vec<(Uuid, String)>,
    prefix: &'static str,
    none: &'static str,
) -> AnyView {
    if options.is_empty() {
        return view! { <p class="py-2 text-sm text-ink-muted">{none}</p> }.into_any();
    }
    options
        .into_iter()
        .map(|(id, name)| id_option(chosen, id, name, prefix))
        .collect_view()
        .into_any()
}

/// "Filtrar por": colaboradores, plantilla, estado de los turnos,
/// conflictos and área, with "Limpiar selección" and "Aplicar".
#[component]
pub fn FilterPanel(
    range: StoredValue<ScheduleRange>,
    state: GridState,
    period: Period,
    /// A day of the period shown: the URL keeps it.
    anchor: NaiveDate,
) -> impl IntoView {
    let form = state.filters;
    let open = Signal::derive(move || state.panel.get() == Panel::Filters);
    let navigate = use_navigate();
    let go = move |filters: Filters| {
        state.close();
        navigate(
            &grid_href(period, anchor, &filters),
            NavigateOptions {
                scroll: false,
                ..Default::default()
            },
        );
    };
    let apply = {
        let go = go.clone();
        move |_| go(form.filters())
    };
    let clear = move |_| {
        form.reset(&Filters::default());
        go(Filters::default());
    };
    let patterns = range.with_value(patterns_of);
    let areas = range.with_value(areas_of);
    let area_total = areas.len();
    let area_title = move || {
        let chosen = form.areas.with(Vec::len);
        format!("Área ({chosen}/{area_total})")
    };
    let check = |signal: RwSignal<bool>| Callback::new(move |on: bool| signal.set(on));
    view! {
        <Drawer open on_close=move |_| state.close() title="Filtrar por" id="turnos-filtros">
            <DrawerSection title="Colaboradores" id="turnos-filtro-colaboradores">
                <PeopleField
                    people=form.people
                    adding=form.adding
                    range
                    id="turnos-filtro-colaborador"
                />
            </DrawerSection>
            {group("Plantilla", choices(
                form.patterns,
                patterns.clone(),
                "turnos-filtro-plantilla",
                "Nadie tiene una plantilla en este período.",
            ))}
            {group("Estado de los turnos", view! {
                <CheckOption
                    label="Borrador"
                    checked=form.drafts
                    on_toggle=check(form.drafts)
                    id="turnos-filtro-borrador".to_owned()
                />
                <CheckOption
                    label="Publicado"
                    checked=form.published
                    on_toggle=check(form.published)
                    id="turnos-filtro-publicado".to_owned()
                />
            })}
            {group("Conflictos", view! {
                <CheckOption
                    label="Solo con conflictos"
                    checked=form.conflicts
                    on_toggle=check(form.conflicts)
                    id="turnos-filtro-conflictos".to_owned()
                />
            })}
            <h3 class="text-base font-semibold text-ink">"Segmentaciones"</h3>
            {group(area_title, choices(
                form.areas,
                areas.clone(),
                "turnos-filtro-area",
                "Nadie tiene un área asignada.",
            ))}
            <DrawerFooter slot>
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        on:click=clear.clone()
                    >
                        "Limpiar selección"
                    </Button>
                    <Button size=ButtonSize::Lg class="flex-1" on:click=apply.clone()>
                        "Aplicar"
                    </Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turnos::schedule::{DayRule, EntryKind, Frequency};

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn person(name: &str, area: Option<(Uuid, &str)>) -> SchedulePerson {
        SchedulePerson {
            id: Uuid::new_v4(),
            name: name.into(),
            area_id: area.map(|(id, _)| id),
            area: area.map(|(_, name)| name.to_owned()),
        }
    }

    fn rule(origin: RuleOrigin, draft: bool) -> DayRule {
        DayRule {
            origin,
            start: date("2026-12-07"),
            until: None,
            include_holidays: false,
            draft,
            shift: None,
        }
    }

    #[test]
    fn the_filters_go_to_the_url_and_come_back_the_same() {
        let filters = Filters {
            people: vec![Uuid::new_v4(), Uuid::new_v4()],
            patterns: vec![Uuid::new_v4()],
            drafts: true,
            published: true,
            conflicts: true,
            areas: vec![Uuid::new_v4()],
        };
        let href = grid_href(Period::Month, date("2026-12-07"), &filters);
        assert!(
            href.starts_with("/panel/turnos?vista=mensual&mes=2026-12&personas="),
            "{href}"
        );
        assert!(
            href.contains("&estado=borrador,publicado&conflictos=1&areas="),
            "{href}"
        );
        let query = ParamsMap::from_iter(
            href.split_once('?')
                .unwrap()
                .1
                .split('&')
                .map(|pair| pair.split_once('=').unwrap())
                .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        assert_eq!(Filters::from_query(&query), filters);
        assert_eq!(filters.count(), 5);
        assert_eq!(period_of(&query), (Period::Month, "2026-12".to_owned()));

        // Nothing on is the bare period; garbage ids are dropped.
        assert_eq!(
            grid_href(Period::Week, date("2026-12-09"), &Filters::default()),
            "/panel/turnos?semana=2026-12-09"
        );
        let query = ParamsMap::from_iter([
            ("personas".to_owned(), "no-es-un-id".to_owned()),
            ("conflictos".to_owned(), "si".to_owned()),
        ]);
        assert_eq!(Filters::from_query(&query), Filters::default());
        assert_eq!(period_of(&query), (Period::Week, String::new()));
    }

    #[test]
    fn every_group_that_is_on_must_match() {
        let deposito = Uuid::new_v4();
        let rotativa = Uuid::new_v4();
        let ana = person("Ana", Some((deposito, "Depósito")));
        let beto = person("Beto", None);
        let mut drafted = DaySchedule::new(ana.id, date("2026-12-07"));
        drafted.rules.push(rule(
            RuleOrigin::Entry {
                id: Uuid::new_v4(),
                kind: EntryKind::Shift,
                frequency: Frequency::Once,
            },
            true,
        ));
        drafted.draft = true;
        let mut cycle = DaySchedule::new(beto.id, date("2026-12-07"));
        cycle.rules.push(rule(
            RuleOrigin::Pattern {
                id: Uuid::new_v4(),
                pattern_id: rotativa,
                name: "Rotativa".into(),
                repeat: true,
                day: 1,
                length: 3,
            },
            false,
        ));
        cycle
            .conflicts
            .push(crate::turnos::schedule::Conflict::Overlap);
        let days = vec![drafted, cycle];
        let keeps = |filters: Filters| -> Vec<String> {
            [&ana, &beto]
                .into_iter()
                .filter(|person| filters.keeps(person, &days))
                .map(|person| person.name.clone())
                .collect()
        };
        assert_eq!(keeps(Filters::default()), ["Ana", "Beto"]);
        let on = |change: fn(&mut Filters)| {
            let mut filters = Filters::default();
            change(&mut filters);
            filters
        };
        assert_eq!(keeps(on(|f| f.drafts = true)), ["Ana"]);
        assert_eq!(keeps(on(|f| f.published = true)), ["Beto"]);
        assert_eq!(
            keeps(on(|f| {
                f.drafts = true;
                f.published = true;
            })),
            ["Ana", "Beto"]
        );
        assert_eq!(keeps(on(|f| f.conflicts = true)), ["Beto"]);
        assert_eq!(
            keeps(Filters {
                areas: vec![deposito],
                ..Default::default()
            }),
            ["Ana"]
        );
        assert_eq!(
            keeps(Filters {
                patterns: vec![rotativa],
                ..Default::default()
            }),
            ["Beto"]
        );
        assert_eq!(
            keeps(Filters {
                people: vec![ana.id],
                conflicts: true,
                ..Default::default()
            }),
            Vec::<String>::new()
        );
    }

    /// The panel of a range, open, as the server renders it on the page.
    fn render_panel(range: ScheduleRange) -> String {
        use leptos_router::components::Router;
        use leptos_router::location::RequestUrl;
        Owner::new().with(move || {
            provide_context(RequestUrl::new("/panel/turnos?semana=2026-12-07"));
            let state = GridState::new();
            state.open_filters(&Filters::default());
            let range = StoredValue::new(range);
            view! {
                <Router>
                    <FilterPanel range state period=Period::Week anchor=date("2026-12-07")/>
                </Router>
            }
            .to_html()
        })
    }

    fn range_of(people: Vec<SchedulePerson>, days: Vec<DaySchedule>) -> ScheduleRange {
        ScheduleRange {
            start: date("2026-12-07"),
            end: date("2026-12-13"),
            people,
            days,
            drafts: 0,
            conflicts: 0,
            own: None,
        }
    }

    #[test]
    fn the_panel_offers_what_the_reader_sees_and_nothing_nexo_lacks() {
        let deposito = Uuid::new_v4();
        let ana = person("Ana Prueba", Some((deposito, "Depósito")));
        let beto = person("Beto Prueba", Some((Uuid::new_v4(), "Caja")));
        let mut cycle = DaySchedule::new(ana.id, date("2026-12-07"));
        cycle.rules.push(rule(
            RuleOrigin::Pattern {
                id: Uuid::new_v4(),
                pattern_id: Uuid::new_v4(),
                name: "Rotativa".into(),
                repeat: true,
                day: 1,
                length: 3,
            },
            false,
        ));
        // RR.HH. sees the whole company.
        let html = render_panel(range_of(vec![ana.clone(), beto], vec![cycle.clone()]));
        let order = [
            ">Filtrar por</h2>",
            ">Colaboradores</h3>",
            "Agregar colaborador",
            ">Plantilla<",
            ">Rotativa<",
            ">Estado de los turnos<",
            ">Borrador<",
            ">Publicado<",
            ">Conflictos<",
            ">Solo con conflictos<",
            ">Segmentaciones</h3>",
            ">Área (0/2)<",
            ">Caja<",
            ">Depósito<",
            ">Limpiar selección<",
            ">Aplicar<",
        ];
        let mut at = 0;
        for text in order {
            let found = html[at..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
            at += found + text.len();
        }
        for absent in ["Sedes", "Ubicación", "Jerarquía", "Unidad de negocio"] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }

        // A leader's panel only offers their team, from what they see.
        let html = render_panel(range_of(vec![ana], vec![cycle]));
        assert!(html.contains(">Área (0/1)<"), "{html}");
        assert!(!html.contains(">Caja<"), "{html}");
        assert!(!html.contains("Beto"), "{html}");
    }
}

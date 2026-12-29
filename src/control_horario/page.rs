//! `/panel/control-horario`: the title, the "Colaboradores" tab, the
//! toolbar (Estados, Incidencias, Filtrar por, the period and its arrows),
//! the search and the table, after `01-colaboradores-diario.html`,
//! `02-filtros.html` and `03-semanal.html`, built with [`crate::ui`].
//!
//! The daily view has a row per person (scheduled, worked with the
//! difference, punches and incidents) that opens to show the scheduled
//! shifts of the day, with a menu to edit the day ([`super::editor`]) or
//! see the person's timesheet ([`super::sheet_page`]); the weekly, monthly
//! and custom views show each person's totals and the incidents with their
//! number of days, and an arrow to the timesheet of the period. Everything
//! the page shows comes from [`super::time_control`]; the URL holds the
//! period, the filters and the search ([`super::filters`]).

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;
use uuid::Uuid;

use super::approvals::{Section, SectionNav};
use super::editor::{DayEditorPanel, EditTarget};
use super::export::{download_drawer_href, reports_href, DownloadDrawer, DOWNLOAD_PARAM};
use super::filters::{difference, hours, incident_text, punches, step_noun, window_label, Query};
use super::requests::pending_requests;
use super::{time_control, ControlReport, DayLine, Incident, Period, PersonLine, Presence, Window};
use crate::permissions::Permission;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, DateField, Drawer, DrawerFooter, DrawerSection, Icon,
    IconButton, IconName, KebabMenu, MenuButton, MenuItem, PageActions, PageHeader, PersonCell,
    SearchInput, Skeleton, SkeletonKind, StatusPill, ToastRegion, Toasts,
};

/// Title of the page.
const TITLE: &str = "Control horario";

/// Which floating part of the page is open (one at a time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    States,
    Incidents,
    Filters,
    Help,
}

/// What the page remembers while it is on screen.
#[derive(Clone, Copy)]
pub struct Ui {
    pub popup: RwSignal<Option<Popup>>,
    /// The rows open in the daily view.
    pub expanded: RwSignal<Vec<Uuid>>,
    /// The search as it is typed (the URL follows it).
    pub search: RwSignal<String>,
    /// The fields of "Filtrar por", reset from the URL when it opens.
    pub people: RwSignal<Vec<Uuid>>,
    pub areas: RwSignal<Vec<Uuid>>,
    /// The day the editor has open.
    pub editing: RwSignal<Option<EditTarget>>,
    /// Whether the "Descargar reporte" drawer is open.
    pub download: RwSignal<bool>,
    /// Bumped after a correction: the data is read again.
    pub refresh: RwSignal<u64>,
    /// The page's transient messages.
    pub toasts: Toasts,
}

impl Ui {
    pub fn new(search: String) -> Self {
        Self {
            popup: RwSignal::new(None),
            expanded: RwSignal::new(Vec::new()),
            search: RwSignal::new(search),
            people: RwSignal::new(Vec::new()),
            areas: RwSignal::new(Vec::new()),
            editing: RwSignal::new(None),
            download: RwSignal::new(false),
            refresh: RwSignal::new(0),
            toasts: Toasts::new(),
        }
    }

    /// Starts with the download drawer open (the `descargar=1` link).
    pub fn with_download(mut self, open: bool) -> Self {
        self.download = RwSignal::new(open);
        self
    }

    /// Opens "Filtrar por" with the filters of `query`.
    pub fn open_filters(self, query: &Query) {
        self.people.set(query.people.clone());
        self.areas.set(query.areas.clone());
        self.popup.set(Some(Popup::Filters));
    }

    fn close(self) {
        self.popup.set(None);
    }

    fn toggle_row(self, id: Uuid) {
        self.expanded.update(|open| {
            if let Some(at) = open.iter().position(|seen| *seen == id) {
                open.remove(at);
            } else {
                open.push(id);
            }
        });
    }
}

/// `/panel/control-horario`.
#[component]
pub fn ControlHorarioPage() -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(Query::from_params));
    // The server reads the period and the scope filters; the rest narrows
    // what it sent, so it is not part of the key.
    let input = Memo::new(move |_| url.with(Query::input));
    let download_open = query.with_untracked(download_in_url);
    let ui = Ui::new(url.with_untracked(|url| url.search.clone())).with_download(download_open);
    follow_url_search(url, ui);
    follow_url_download(query, ui.download);
    // A correction reads the table again.
    let data = Resource::new(
        move || (input.get(), ui.refresh.get()),
        |(input, _)| time_control(input),
    );
    // What the reader holds here, as their shell brought it: the reports
    // (`control_horario.exportar`) and the queue of requests
    // (`control_horario.decidir_correcciones`).
    let held = crate::permissions::held();
    let exports = held.has(Permission::TimeControlExport);
    let decides = held.has(Permission::TimeControlDecide);
    // The count of the "Aprobaciones" tab: read once, outside the table a
    // refetch rebuilds, and only by who decides.
    let pending = Resource::new(
        || (),
        move |_| async move {
            if decides {
                pending_requests().await
            } else {
                Ok(0)
            }
        },
    );
    let navigate = use_navigate();
    let close_download = Callback::new(move |_| {
        ui.download.set(false);
        let target = url.get_untracked().href();
        navigate(
            &target,
            NavigateOptions {
                scroll: false,
                ..Default::default()
            },
        );
    });
    // The title stays out of the table's transition: the page has one
    // <h1>, also while the stream still carries the fallback. Its "Generar
    // reportes" action only appears when the server let the reader in (the
    // same data, awaited in its own small transition). The editor and the
    // messages too: a refresh rebuilds the table, not them.
    let header_data = data;
    view! {
        <div data-control="pagina" class="pb-6">
            <PageHeader title=TITLE>
                <PageActions slot>
                    <Transition fallback=|| ().into_view()>
                        {move || Suspend::new(async move {
                            match header_data.await {
                                Ok(_) if exports => view! {
                                    {move || {
                                        let href = reports_href(&url.get());
                                        view! {
                                            <Button
                                                variant=ButtonVariant::Outline
                                                icon=IconName::FileText
                                                href=href
                                            >
                                                "Generar reportes"
                                            </Button>
                                        }
                                    }}
                                }
                                .into_any(),
                                _ => ().into_any(),
                            }
                        })}
                    </Transition>
                </PageActions>
            </PageHeader>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=6/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(report) => view! {
                            <Board report url ui pending/>
                            {exports.then(|| view! {
                                <DownloadDrawer
                                    url=url
                                    open=Signal::derive(move || ui.download.get())
                                    on_close=close_download
                                />
                            })}
                        }
                        .into_any(),
                        Err(err) => view! { <Refused url message=crate::attendance::clock::refusal_text(&err)/> }
                            .into_any(),
                    }
                })}
            </Transition>
            <DayEditorPanel editing=ui.editing refresh=ui.refresh toasts=ui.toasts/>
            <ToastRegion toasts=ui.toasts/>
        </div>
    }
}

/// The text the search input must take from the URL's `wanted` search, or
/// `None` when it already shows it (`current`). Writing an equal text is
/// not harmless: it wakes every row that reads the search, also the rows of
/// a table a refetch is replacing, whose reactive values are already gone.
pub fn search_to_restore(current: &str, wanted: &str) -> Option<String> {
    (current != wanted).then(|| wanted.to_owned())
}

/// The search input follows the URL's search ([`follow_search`]).
fn follow_url_search(url: Memo<Query>, ui: Ui) {
    follow_search(move || url.with(|query| query.search.clone()), ui.search);
}

/// Whether the URL asks for the download drawer (`descargar=1`).
pub(super) fn download_in_url(query: &ParamsMap) -> bool {
    query.get_str(DOWNLOAD_PARAM) == Some("1")
}

/// The download drawer follows the URL's `descargar=1` ([`follow_download`]).
fn follow_url_download(query: Memo<ParamsMap>, download: RwSignal<bool>) {
    follow_download(move || query.with(download_in_url), download);
}

/// The download drawer `download` follows `wanted` when it changes, and on
/// every Back or Forward: it lives in the page, created once, outside the
/// table a refetch rebuilds. The router updates the URL in its own popstate
/// listener, registered before this one.
pub(super) fn follow_download(
    wanted: impl Fn() -> bool + Copy + Send + Sync + 'static,
    download: RwSignal<bool>,
) {
    let restore = move |open: bool| {
        if download.with_untracked(|current| *current != open) {
            download.set(open);
        }
    };
    let url_open = Memo::new(move |_| wanted());
    Effect::new(move |_| restore(url_open.get()));
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::popstate, move |_| {
            restore(untrack(wanted));
        });
        on_cleanup(move || listener.remove());
    });
}

/// Opens the drawer's signal and returns the URL of the listing that
/// carries `descargar=1`.
pub(super) fn open_download(download: RwSignal<bool>, query: &Query) -> String {
    download.set(true);
    download_drawer_href(query)
}

/// The search input `search` follows the URL's search (`wanted`) when it
/// changes, and on every Back or Forward even when it did not: text typed
/// before the debounce is in no history entry. It lives in the page,
/// created once: a table built again after a refetch (a new period, a
/// correction, a decision) never writes on mount. The router updates the
/// URL in its own popstate listener, registered before this one.
pub(super) fn follow_search(
    wanted: impl Fn() -> String + Copy + Send + Sync + 'static,
    search: RwSignal<String>,
) {
    let restore = move |wanted: String| {
        if let Some(text) = search.with_untracked(|current| search_to_restore(current, &wanted)) {
            search.set(text);
        }
    };
    let url_search = Memo::new(move |_| wanted());
    Effect::new(move |_| restore(url_search.get()));
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::popstate, move |_| {
            restore(untrack(wanted));
        });
        on_cleanup(move || listener.remove());
    });
}

/// The page when the server refused: the message, and the custom range
/// when that is what was refused (a range too long is fixed from here).
#[component]
fn Refused(url: Memo<Query>, message: String) -> impl IntoView {
    let custom = url.with_untracked(|url| url.period == Period::Custom);
    view! {
        {custom.then(|| view! { <CustomRange url/> })}
        <p role="alert" class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
            {message}
        </p>
    }
}

/// Navigates to `query` without scrolling.
fn go(navigate: &impl Fn(&str, NavigateOptions), query: &Query) {
    navigate(
        &query.href(),
        NavigateOptions {
            scroll: false,
            ..Default::default()
        },
    );
}

/// The table of one period.
#[component]
pub fn Board(
    report: ControlReport,
    url: Memo<Query>,
    ui: Ui,
    /// The count of the "Aprobaciones" tab, read by the page.
    #[prop(optional)]
    pending: Option<Resource<Result<u32, ServerFnError>>>,
) -> impl IntoView {
    let period = report.period;
    let window = report.window();
    let today_view = period == Period::Daily && report.start == report.today;
    let report = StoredValue::new(report);
    // The rows follow typing immediately; the URL follows after debounce.
    let navigate = use_navigate();
    let on_search = Callback::new(move |text: String| {
        // Typed over or restored by Back/Forward: this write is stale.
        if ui.search.with_untracked(|current| *current != text) {
            return;
        }
        let query = Query {
            search: text,
            ..url.get_untracked()
        };
        navigate(
            &query.href(),
            NavigateOptions {
                scroll: false,
                replace: true,
                ..Default::default()
            },
        );
    });
    let shown = move || {
        let query = Query {
            search: ui.search.get(),
            ..url.get()
        };
        report.with_value(|report| {
            report
                .rows
                .iter()
                .filter(|line| query.keeps(line))
                .cloned()
                .collect::<Vec<PersonLine>>()
        })
    };
    let total = report.with_value(|report| report.rows.len());
    let count = move || format!("Colaboradores ({}/{total})", shown().len());
    let empty = move || {
        report.with_value(|report| {
            if report.rows.is_empty() {
                "No hay colaboradores para mostrar.".to_owned()
            } else if !ui.search.with(|text| text.trim().is_empty()) {
                format!("Nadie coincide con «{}».", ui.search.get().trim())
            } else {
                "Nadie coincide con los filtros.".to_owned()
            }
        })
    };
    let table = if period == Period::Daily {
        view! { <DailyTable shown=Signal::derive(shown) count=Signal::derive(count) empty=Signal::derive(empty) window ui/> }
            .into_any()
    } else {
        view! { <TotalsTable shown=Signal::derive(shown) count=Signal::derive(count) empty=Signal::derive(empty) window ui/> }
            .into_any()
    };
    view! {
        <section data-control="tabla" aria-label="Colaboradores">
            {match pending {
                Some(pending) => view! {
                    <Suspense fallback=|| view! { <SectionNav active=Section::Collaborators/> }>
                        {move || Suspend::new(async move {
                            let count = pending.await.ok();
                            view! { <SectionNav active=Section::Collaborators pending=count/> }
                        })}
                    </Suspense>
                }
                .into_any(),
                None => view! { <SectionNav active=Section::Collaborators/> }.into_any(),
            }}
            <Toolbar report url ui today_view/>
            {(period == Period::Custom).then(|| view! { <CustomRange url/> })}
            <SearchInput
                value=ui.search
                label="Buscar colaborador"
                placeholder="Buscar colaborador"
                on_search
                debounce_ms=300
                class="mt-4"
            />
            {table}
        </section>
        <FilterPanel report url ui/>
    }
}

/// Classes of an outlined control of the toolbar.
const OUTLINE: &str = "inline-flex h-10 items-center gap-2 rounded-control border border-line-strong bg-surface px-4 text-sm font-semibold text-ink transition-colors hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// Estados (today only), Incidencias, the filter, the period and its arrows.
#[component]
fn Toolbar(
    report: StoredValue<ControlReport>,
    url: Memo<Query>,
    ui: Ui,
    /// The daily view of the company's today: the only one with a state.
    today_view: bool,
) -> impl IntoView {
    let navigate = use_navigate();
    // The download is `control_horario.exportar`'s.
    let exports = crate::permissions::held().has(Permission::TimeControlExport);
    let funnel_label = move || match url.with(Query::panel_count) {
        0 => "Filtrar".to_owned(),
        1 => "Filtrar, 1 filtro activo".to_owned(),
        n => format!("Filtrar, {n} filtros activos"),
    };
    view! {
        <div data-control="herramientas" class="mt-4 flex flex-wrap items-center gap-2">
            {today_view.then(|| view! {
                <Checklist
                    popup=Popup::States
                    title="Estados"
                    id="control-estados"
                    options=Presence::ALL.iter().map(|state| (state.slug(), state.label())).collect()
                    chosen=Signal::derive(move || url.with(|url| url.states.iter().map(|state| state.slug()).collect()))
                    apply=Callback::new(move |slugs: Vec<&'static str>| Query {
                        states: slugs.iter().filter_map(|slug| Presence::parse(slug)).collect(),
                        ..url.get_untracked()
                    })
                    ui
                />
            })}
            <Checklist
                popup=Popup::Incidents
                title="Incidencias"
                id="control-incidencias"
                options=Incident::ALL.iter().map(|incident| (incident.slug(), incident.label())).collect()
                chosen=Signal::derive(move || url.with(|url| url.incidents.iter().map(|incident| incident.slug()).collect()))
                apply=Callback::new(move |slugs: Vec<&'static str>| Query {
                    incidents: slugs.iter().filter_map(|slug| Incident::parse(slug)).collect(),
                    ..url.get_untracked()
                })
                ui
            />
            <span class="relative inline-flex">
                <button
                    type="button"
                    data-control="filtrar"
                    aria-haspopup="dialog"
                    aria-label=funnel_label
                    title=funnel_label
                    class="inline-flex size-10 items-center justify-center rounded-control border border-line-strong bg-surface text-ink transition-colors hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                    on:click=move |_| url.with_untracked(|url| ui.open_filters(url))
                >
                    <Icon name=IconName::Funnel size=20/>
                </button>
                {move || {
                    let count = url.with(Query::panel_count);
                    (count > 0).then(|| view! {
                        <span
                            aria-hidden="true"
                            class="absolute -top-1.5 -right-1.5 inline-flex min-w-5 justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold tabular-nums text-on-brand"
                        >
                            {count}
                        </span>
                    })
                }}
            </span>
            <span class="flex-1"></span>
            <PeriodControls window=report.with_value(ControlReport::window) url/>
            {move || exports.then(|| {
                let href = download_drawer_href(&url.get());
                let navigate = navigate.clone();
                view! {
                    <IconButton
                        icon=IconName::Download
                        label="Descargar reporte"
                        href=href
                        on:click=move |ev: leptos::ev::MouseEvent| {
                            if ev.meta_key()
                                || ev.ctrl_key()
                                || ev.shift_key()
                                || ev.alt_key()
                                || ev.button() != 0
                            {
                                return;
                            }
                            ev.prevent_default();
                            let target = open_download(ui.download, &url.get_untracked());
                            navigate(
                                &target,
                                NavigateOptions {
                                    scroll: false,
                                    ..Default::default()
                                },
                            );
                        }
                    />
                }
            })}
        </div>
    }
}

/// The period selector and its arrows, for the table and the timesheet:
/// both move through the URL of `url`.
#[component]
pub(super) fn PeriodControls(window: Window, url: Memo<Query>) -> impl IntoView {
    let period = window.period;
    let navigate = use_navigate();
    let switch = Callback::new(move |key: String| {
        let target = Period::parse(&key);
        if target != period {
            go(&navigate, &url.get_untracked().switched_in(&window, target));
        }
    });
    let periods: Vec<MenuItem> = Period::ALL
        .into_iter()
        .map(|period| MenuItem::new(period.slug(), period.label()))
        .collect();
    let noun = step_noun(period);
    let label = window_label(&window);
    let arrow = move |forward: bool| {
        let href = url.get().step_in(&window, forward).href();
        let text = match (forward, period) {
            (false, Period::Weekly) => format!("{} anterior", "Semana"),
            (true, Period::Weekly) => format!("{} siguiente", "Semana"),
            (false, _) => format!("{} anterior", capitalized(noun)),
            (true, _) => format!("{} siguiente", capitalized(noun)),
        };
        view! {
            <IconButton
                icon=if forward { IconName::ChevronRight } else { IconName::ChevronLeft }
                label=text
                variant=ButtonVariant::Text
                href=href
            />
        }
    };
    view! {
        <div data-control="periodo" class="contents">
            <MenuButton
                items=periods
                on_select=switch
                label=format!("Período: {}", period.label())
                id="control-periodo"
                class=format!("{OUTLINE} min-w-26 justify-between")
            >
                {period.label()}
                <Icon name=IconName::ChevronDown size=16/>
            </MenuButton>
        </div>
        <div
            role="group"
            aria-label=format!("Cambiar de {noun}")
            class="flex h-10 items-center gap-2 rounded-control border border-line-strong bg-surface"
        >
            {move || arrow(false)}
            <span data-control="rango" aria-live="polite" class="text-base tabular-nums text-ink">
                {label.clone()}
            </span>
            {move || arrow(true)}
        </div>
    }
}

/// "día" → "Día".
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// A button that opens a list of checkboxes with "Limpiar" and "Aplicar"
/// (Estados, Incidencias): what is chosen reaches the URL with "Aplicar".
#[component]
pub(super) fn Checklist(
    popup: Popup,
    title: &'static str,
    id: &'static str,
    /// (URL value, label), in order.
    options: Vec<(&'static str, &'static str)>,
    /// The values the URL has on.
    chosen: Signal<Vec<&'static str>>,
    /// The query with these values on.
    apply: Callback<Vec<&'static str>, Query>,
    ui: Ui,
) -> impl IntoView {
    let picked = RwSignal::new(Vec::<&'static str>::new());
    let open = Signal::derive(move || ui.popup.get() == Some(popup));
    let navigate = use_navigate();
    let send = move |values: Vec<&'static str>| {
        ui.close();
        go(&navigate, &apply.run(values));
    };
    let label = move || {
        let on = chosen.with(Vec::len);
        if on == 0 {
            title.to_owned()
        } else {
            format!("{title} ({on})")
        }
    };
    view! {
        <span class="relative inline-flex">
            <button
                type="button"
                id=format!("{id}-boton")
                data-control=id
                aria-haspopup="dialog"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                class=OUTLINE
                on:click=move |_| {
                    if open.get_untracked() {
                        ui.close();
                    } else {
                        picked.set(chosen.get_untracked());
                        ui.popup.set(Some(popup));
                    }
                }
            >
                {label}
                <span class="inline-flex" class:rotate-180=move || open.get()>
                    <Icon name=IconName::ChevronDown size=16/>
                </span>
            </button>
            <Floating open ui label=title>
                <div role="group" aria-label=title class="flex flex-col py-2">
                    {options.iter().map(|(value, text)| {
                        let value = *value;
                        let input_id = format!("{id}-{value}");
                        let label_for = input_id.clone();
                        view! {
                            <label for=label_for class="flex h-10 cursor-pointer items-center gap-2.5 px-4 text-base text-ink hover:bg-surface-muted">
                                <input
                                    type="checkbox"
                                    id=input_id
                                    class="size-5 accent-brand-600"
                                    prop:checked=move || picked.with(|picked| picked.contains(&value))
                                    on:change=move |ev| {
                                        let on = event_target_checked(&ev);
                                        picked.update(|picked| {
                                            picked.retain(|seen| *seen != value);
                                            if on {
                                                picked.push(value);
                                            }
                                        });
                                    }
                                />
                                {*text}
                            </label>
                        }
                    }).collect_view()}
                </div>
                <div class="flex gap-2 border-t border-line p-4">
                    <Button
                        variant=ButtonVariant::Text
                        class="flex-1"
                        on:click={
                            let send = send.clone();
                            move |_| send(Vec::new())
                        }
                    >
                        "Limpiar"
                    </Button>
                    <Button
                        class="flex-1"
                        on:click={
                            let send = send.clone();
                            move |_| send(picked.get_untracked())
                        }
                    >
                        "Aplicar"
                    </Button>
                </div>
            </Floating>
        </span>
    }
}

/// A floating panel under its trigger (the wrapper is its anchor): a
/// press outside or Escape closes it. `place` is its side and width.
#[component]
pub(super) fn Floating(
    open: Signal<bool>,
    ui: Ui,
    label: &'static str,
    #[prop(default = "left-0 w-78")] place: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let class = format!(
        "absolute top-full z-40 mt-2 rounded-card border border-line bg-surface shadow-overlay {place}"
    );
    move || {
        open.get().then(|| {
            view! {
                <div class="fixed inset-0 z-30" aria-hidden="true" on:click=move |_| ui.close()></div>
                <div
                    role="dialog"
                    aria-label=label
                    class=class.clone()
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ui.close();
                        }
                    }
                >
                    {children()}
                </div>
            }
        })
    }
}

/// "Desde" and "Hasta" of a custom period, with "Aplicar".
#[component]
fn CustomRange(url: Memo<Query>) -> impl IntoView {
    let (from, to) = url.with_untracked(|url| (url.from.clone(), url.to.clone()));
    let from = RwSignal::new(from);
    let to = RwSignal::new(to);
    let navigate = use_navigate();
    let apply = move |_| {
        let query = Query {
            period: Period::Custom,
            date: String::new(),
            from: from.get_untracked(),
            to: to.get_untracked(),
            ..url.get_untracked()
        };
        go(&navigate, &query);
    };
    view! {
        <div data-control="personalizado" class="mt-4 flex flex-wrap items-end gap-4">
            <DateField label="Desde" value=from id="control-desde"/>
            <DateField label="Hasta" value=to id="control-hasta"/>
            <Button
                variant=ButtonVariant::Outline
                disabled=Signal::derive(move || from.with(String::is_empty) || to.with(String::is_empty))
                on:click=apply
            >
                "Aplicar"
            </Button>
            <p class="text-sm text-ink-muted">"Hasta 31 días."</p>
        </div>
    }
}

/// The header of the incidents column, with what each one means.
#[component]
fn IncidentsHeader(ui: Ui) -> impl IntoView {
    let open = Signal::derive(move || ui.popup.get() == Some(Popup::Help));
    view! {
        <span class="relative inline-flex items-center gap-1.5">
            "Incidencias"
            <button
                type="button"
                aria-label="Sobre las incidencias"
                title="Sobre las incidencias"
                aria-haspopup="dialog"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                class="inline-flex size-7 items-center justify-center rounded-control text-ink-muted hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                on:click=move |_| ui.popup.update(|popup| {
                    *popup = if *popup == Some(Popup::Help) { None } else { Some(Popup::Help) };
                })
            >
                <Icon name=IconName::Info size=16/>
            </button>
            <Floating open ui label="Sobre las incidencias" place="right-0 w-96">
                <dl class="flex flex-col gap-3 p-4 text-sm font-normal whitespace-normal text-ink">
                    {Incident::ALL.into_iter().map(|incident| view! {
                        <div>
                            <dt class="font-semibold">{incident.label()}</dt>
                            <dd class="text-ink-muted">{incident.rule()}</dd>
                        </div>
                    }).collect_view()}
                </dl>
            </Floating>
        </span>
    }
}

/// Classes of a header cell and of a body cell.
const TH: &str =
    "h-15 bg-surface-muted px-4 text-left font-semibold whitespace-nowrap text-ink-muted";
const TD: &str = "h-16 border-t border-line px-4 py-2 align-middle text-ink";

/// The pills of a row's incidents.
fn pills(line: &PersonLine, period: Period) -> impl IntoView {
    let pills = line
        .incidents
        .iter()
        .map(|count| {
            let text = incident_text(count, period);
            view! {
                <StatusPill tone=count.incident.tone()>
                    <Icon name=IconName::CircleAlert size=14 class="mr-1"/>
                    {text}
                </StatusPill>
            }
        })
        .collect_view();
    view! { <span data-control="incidencias-fila" class="flex flex-wrap gap-1.5">{pills}</span> }
}

/// "06h 04m (+0h 04m)".
fn worked(line: &PersonLine) -> impl IntoView {
    worked_view(line.worked_minutes, line.difference())
}

/// `worked` minutes, with the difference `diff` when there is one.
pub(super) fn worked_view(worked: i64, diff: i64) -> impl IntoView {
    view! {
        <span class="tabular-nums whitespace-nowrap">{hours(worked)}</span>
        {(diff != 0).then(|| view! {
            <span class=format!(
                "ml-1 text-xs font-semibold {}",
                if diff < 0 { "text-danger-fg" } else { "text-success-fg" },
            )>
                {format!("({})", difference(diff))}
            </span>
        })}
    }
}

/// A chip of the "Programado" cell (a holiday, a leave).
fn chip(text: String) -> AnyView {
    view! {
        <span class="flex min-w-0 items-center gap-2 text-sm">
            <span class="inline-flex size-8 shrink-0 items-center justify-center rounded-pill border border-line bg-surface-muted" aria-hidden="true">
                <Icon name=IconName::Calendar size=16/>
            </span>
            <span class="truncate">{text}</span>
        </span>
    }
    .into_any()
}

/// What the "Programado" cell of a day says.
fn scheduled_cell(line: &PersonLine) -> AnyView {
    scheduled_view(line.day.as_ref(), line.scheduled_minutes)
}

/// The "Programado" cell of `day` (the period's total without one).
pub(super) fn scheduled_view(day: Option<&DayLine>, minutes: i64) -> AnyView {
    let Some(day) = day else {
        return view! { <span class="tabular-nums">{hours(minutes)}</span> }.into_any();
    };
    if day.leave {
        chip("Permiso aprobado".to_owned())
    } else if let (true, Some(name)) = (day.shifts.is_empty(), &day.holiday) {
        chip(format!("Feriado: {name}"))
    } else if day.shifts.is_empty() && day.rest {
        view! { <span class="text-sm">"Día de descanso"</span> }.into_any()
    } else {
        view! { <span class="tabular-nums">{hours(minutes)}</span> }.into_any()
    }
}

/// The daily table: a row per person that opens to its scheduled shifts.
#[component]
fn DailyTable(
    shown: Signal<Vec<PersonLine>>,
    count: Signal<String>,
    empty: Signal<String>,
    window: Window,
    ui: Ui,
) -> impl IntoView {
    let rows = move || {
        let lines = shown.get();
        if lines.is_empty() {
            return view! {
                <tr><td colspan="7" class="px-6 py-8 text-center text-sm text-ink-muted">{empty.get()}</td></tr>
            }
            .into_any();
        }
        lines
            .into_iter()
            .map(|line| view! { <DayRow line window ui/> })
            .collect_view()
            .into_any()
    };
    view! {
        // `relative`: as the table of the timesheet ([`super::sheet_page`]).
        <div class="relative mt-4 overflow-x-auto rounded-card border border-line bg-surface shadow-card">
            <table class="w-full min-w-240 table-fixed border-collapse text-base">
                <colgroup>
                    <col class="w-14"/>
                    <col class="w-64"/>
                    <col class="w-44"/>
                    <col class="w-50"/>
                    <col class="w-46"/>
                    <col/>
                    <col class="w-14"/>
                </colgroup>
                <thead>
                    <tr>
                        <th scope="col" class=format!("{TH} w-14 px-2")><span class="sr-only">"Abrir fila"</span></th>
                        <th scope="col" class=TH>{count}</th>
                        <th scope="col" class=TH>"Programado"</th>
                        <th scope="col" class=TH>"Trabajado"</th>
                        <th scope="col" class=TH>"Marcajes"</th>
                        <th scope="col" class=TH><IncidentsHeader ui/></th>
                        <th scope="col" class=format!("{TH} w-14 px-2")><span class="sr-only">"Acciones"</span></th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}

/// One person of the daily table, and its open part.
#[component]
fn DayRow(line: PersonLine, window: Window, ui: Ui) -> impl IntoView {
    // Editing the day is `control_horario.corregir`'s.
    let corrects = crate::permissions::held().has(Permission::TimeControlCorrect);
    let id = line.person.id;
    let navigate = use_navigate();
    let act = Callback::new(move |key: String| match key.as_str() {
        "editar" => ui.editing.set(Some(EditTarget {
            employee: id,
            date: window.start,
        })),
        "hoja" => navigate(
            &Query::sheet_of(id, &window).href(),
            NavigateOptions::default(),
        ),
        _ => {}
    });
    let detail_id = format!("control-detalle-{id}");
    let open = Signal::derive(move || ui.expanded.with(|open| open.contains(&id)));
    let name = line.person.name.clone();
    let marks = line.day.as_ref().map(punches).unwrap_or_default();
    let detail = {
        let line = line.clone();
        let detail_id = detail_id.clone();
        move || {
            open.get()
                .then(|| view! { <DayDetail line=line.clone() id=detail_id.clone()/> })
        }
    };
    view! {
        <tr data-control="fila" data-persona=id.to_string() class="bg-surface hover:bg-canvas">
            <td class=format!("{TD} px-2 text-center")>
                <button
                    type="button"
                    aria-label=format!("Ver el detalle de {name}")
                    aria-expanded=move || if open.get() { "true" } else { "false" }
                    aria-controls=detail_id
                    class="inline-flex size-8 items-center justify-center rounded-control text-ink hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                    on:click=move |_| ui.toggle_row(id)
                >
                    <span class="inline-flex" class:rotate-180=move || open.get()>
                        <Icon name=IconName::ChevronDown size=16/>
                    </span>
                </button>
            </td>
            <td class=TD><PersonCell name=name.clone()/></td>
            <td class=TD>{scheduled_cell(&line)}</td>
            <td class=TD>{worked(&line)}</td>
            <td class=TD>
                <span data-control="marcajes" class="text-sm whitespace-nowrap tabular-nums text-ink-muted">{marks}</span>
            </td>
            <td class=TD>{pills(&line, Period::Daily)}</td>
            <td class=format!("{TD} px-2 text-center")>
                <KebabMenu
                    items=row_actions(corrects)
                    on_select=act
                    label=format!("Acciones de {name}")
                    size=ButtonSize::Sm
                    id=format!("control-acciones-{id}")
                />
            </td>
        </tr>
        {detail}
    }
}

/// The open part of a row: each scheduled shift of the day (its hours, the
/// pattern it comes from and its ranges) and the time worked.
#[component]
fn DayDetail(line: PersonLine, id: String) -> impl IntoView {
    let cards = match &line.day {
        Some(day) if !day.shifts.is_empty() => day
            .shifts
            .iter()
            .map(|shift| {
                view! {
                    <div class="flex max-w-full flex-col rounded-control bg-surface-muted px-3 py-2.5">
                        <small class="truncate text-xs text-ink-muted">{format!("{} programadas", hours(shift.minutes))}</small>
                        <b class="truncate text-sm font-semibold" title=shift.name.clone()>{shift.name.clone()}</b>
                        <span class="text-sm tabular-nums text-ink-muted">{shift.ranges.clone()}</span>
                        {shift.pattern.clone().map(|pattern| view! {
                            <small class="truncate text-xs text-ink-muted">{format!("Plantilla: {pattern}")}</small>
                        })}
                    </div>
                }
            })
            .collect_view()
            .into_any(),
        Some(day) => {
            let text = if day.leave {
                "Permiso aprobado".to_owned()
            } else if let Some(name) = &day.holiday {
                format!("Feriado: {name}")
            } else if day.rest {
                "Día de descanso".to_owned()
            } else {
                "Sin turno programado".to_owned()
            };
            view! {
                <div class="rounded-control bg-surface-muted px-3 py-2.5 text-sm text-ink-muted">{text}</div>
            }
            .into_any()
        }
        None => ().into_any(),
    };
    view! {
        <tr id=id data-control="detalle" class="bg-surface">
            <td class="border-t border-line"></td>
            <td class="border-t border-line"></td>
            <td class="border-t border-line px-4 py-4 align-top">
                <div class="flex flex-col gap-2">{cards}</div>
            </td>
            <td class="border-t border-line px-4 py-4 align-top">
                <span class="text-lg tabular-nums">{hours(line.worked_minutes)}</span>
            </td>
            <td class="border-t border-line"></td>
            <td class="border-t border-line"></td>
            <td class="border-t border-line"></td>
        </tr>
    }
}

/// The weekly, monthly and custom table: each person's totals.
#[component]
fn TotalsTable(
    shown: Signal<Vec<PersonLine>>,
    count: Signal<String>,
    empty: Signal<String>,
    window: Window,
    ui: Ui,
) -> impl IntoView {
    let period = window.period;
    let rows = move || {
        let lines = shown.get();
        if lines.is_empty() {
            return view! {
                <tr><td colspan="5" class="px-6 py-8 text-center text-sm text-ink-muted">{empty.get()}</td></tr>
            }
            .into_any();
        }
        lines
            .into_iter()
            .map(|line| {
                let sheet = Query::sheet_of(line.person.id, &window).href();
                view! {
                    <tr data-control="fila" data-persona=line.person.id.to_string() class="bg-surface hover:bg-canvas">
                        <td class=TD><PersonCell name=line.person.name.clone()/></td>
                        <td class=format!("{TD} tabular-nums")>{hours(line.scheduled_minutes)}</td>
                        <td class=TD>{worked(&line)}</td>
                        <td class=TD>{pills(&line, period)}</td>
                        <td class=format!("{TD} px-2 text-center")>
                            <IconButton
                                icon=IconName::ChevronRight
                                label=format!("Ver la hoja de marcaje de {}", line.person.name)
                                variant=ButtonVariant::Text
                                size=ButtonSize::Sm
                                href=sheet
                            />
                        </td>
                    </tr>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        // `relative`: as the table of the timesheet ([`super::sheet_page`]).
        <div class="relative mt-4 overflow-x-auto rounded-card border border-line bg-surface shadow-card">
            <table class="w-full min-w-200 table-fixed border-collapse text-base">
                <colgroup>
                    <col class="w-76"/>
                    <col class="w-56"/>
                    <col class="w-56"/>
                    <col/>
                    <col class="w-14"/>
                </colgroup>
                <thead>
                    <tr>
                        <th scope="col" class=TH>{count}</th>
                        <th scope="col" class=TH>"Programado"</th>
                        <th scope="col" class=TH>"Trabajado"</th>
                        <th scope="col" class=TH><IncidentsHeader ui/></th>
                        <th scope="col" class=format!("{TH} w-14 px-2")><span class="sr-only">"Ver hoja de marcaje"</span></th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}

/// "Filtrar por": the collaborators and the área of the reader's scope,
/// with "Limpiar selección" and "Aplicar".
#[component]
fn FilterPanel(report: StoredValue<ControlReport>, url: Memo<Query>, ui: Ui) -> impl IntoView {
    let open = Signal::derive(move || ui.popup.get() == Some(Popup::Filters));
    let (people, areas) = (ui.people, ui.areas);
    let find = RwSignal::new(String::new());
    let navigate = use_navigate();
    let send = move |people: Vec<Uuid>, areas: Vec<Uuid>| {
        ui.close();
        go(
            &navigate,
            &Query {
                people,
                areas,
                ..url.get_untracked()
            },
        );
    };
    let scope = report.with_value(|report| report.scope.clone());
    let mut area_options: Vec<(Uuid, String)> = Vec::new();
    for person in &scope {
        if let (Some(id), Some(name)) = (person.area_id, person.area.as_ref()) {
            if !area_options.iter().any(|(seen, _)| *seen == id) {
                area_options.push((id, name.clone()));
            }
        }
    }
    area_options.sort_by_key(|(_, name)| name.to_lowercase());
    let area_total = area_options.len();
    let scope = StoredValue::new(scope);
    let area_options = StoredValue::new(area_options);
    let checkbox = move |chosen: RwSignal<Vec<Uuid>>,
                         id: Uuid,
                         label: String,
                         prefix: &'static str| {
        let input_id = format!("{prefix}-{id}");
        let label_for = input_id.clone();
        view! {
            <label for=label_for class="flex min-h-10 cursor-pointer items-center gap-3 text-sm text-ink">
                <input
                    type="checkbox"
                    id=input_id
                    class="size-4.5 shrink-0 accent-brand-600"
                    prop:checked=move || chosen.with(|chosen| chosen.contains(&id))
                    on:change=move |ev| {
                        let on = event_target_checked(&ev);
                        chosen.update(|chosen| {
                            chosen.retain(|seen| *seen != id);
                            if on {
                                chosen.push(id);
                            }
                        });
                    }
                />
                {label}
            </label>
        }
    };
    let people_list = move || {
        let text = find.get().trim().to_lowercase();
        scope.with_value(|scope| {
            scope
                .iter()
                .filter(|person| text.is_empty() || person.name.to_lowercase().contains(&text))
                .map(|person| {
                    checkbox(
                        people,
                        person.id,
                        person.name.clone(),
                        "control-filtro-persona",
                    )
                })
                .collect_view()
        })
    };
    let area_title = move || format!("Área ({}/{area_total})", areas.with(Vec::len));
    let apply = {
        let send = send.clone();
        move |_| send(people.get_untracked(), areas.get_untracked())
    };
    view! {
        <Drawer open on_close=move |_| ui.close() title="Filtrar por" id="control-filtros">
            <DrawerSection title="Colaboradores" id="control-filtro-colaboradores">
                <SearchInput value=find label="Buscar colaborador" placeholder="Buscar"/>
                <div class="flex max-h-72 flex-col overflow-y-auto">{people_list}</div>
            </DrawerSection>
            <h3 class="text-lg font-semibold text-ink">"Segmentaciones"</h3>
            <details class="group rounded-card border border-line bg-surface">
                <summary class="flex h-14 cursor-pointer list-none items-center justify-between gap-3 px-4 text-base font-semibold text-ink [&::-webkit-details-marker]:hidden">
                    <span>{area_title}</span>
                    <Icon name=IconName::ChevronDown size=20 class="shrink-0 transition-transform group-open:rotate-180"/>
                </summary>
                <div class="flex flex-col border-t border-line px-4 py-2">
                    {move || area_options.with_value(|options| {
                        if options.is_empty() {
                            view! { <p class="py-2 text-sm text-ink-muted">"Nadie tiene un área asignada."</p> }.into_any()
                        } else {
                            options
                                .iter()
                                .map(|(id, name)| checkbox(areas, *id, name.clone(), "control-filtro-area"))
                                .collect_view()
                                .into_any()
                        }
                    })}
                </div>
            </details>
            <DrawerFooter slot>
                <div class="flex gap-4">
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Lg
                        class="flex-1"
                        on:click={
                            let send = send.clone();
                            move |_| send(Vec::new(), Vec::new())
                        }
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

/// The actions of a row of the daily table: edit the day (for who
/// `corrects`), see the person's timesheet.
pub fn row_actions(corrects: bool) -> Vec<MenuItem> {
    let edit = corrects.then(|| MenuItem::new("editar", "Editar").with_icon(IconName::Pencil));
    edit.into_iter()
        .chain([MenuItem::new("hoja", "Ver hoja de marcaje").with_icon(IconName::List)])
        .collect()
}

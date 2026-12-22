//! The Muro's right column: Celebraciones and Accesos rápidos.

use leptos::html;
use leptos::prelude::*;

use crate::auth::Role;
use crate::culture::CelebrationView;
use crate::ui::{Avatar, EmptyState, Icon, IconName};

/// Date tabs shown at most (the footer links to the full calendar).
const MAX_DATE_TABS: usize = 4;

/// Celebration filter of the chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    All,
    Birthdays,
    Anniversaries,
}

impl Filter {
    const ALL: [Filter; 3] = [Filter::All, Filter::Birthdays, Filter::Anniversaries];

    fn label(self) -> &'static str {
        match self {
            Filter::All => "Todas",
            Filter::Birthdays => "Cumpleaños",
            Filter::Anniversaries => "Aniversarios",
        }
    }

    fn keeps(self, celebration: &CelebrationView) -> bool {
        match self {
            Filter::All => true,
            Filter::Birthdays => celebration.kind != "anniversary",
            Filter::Anniversaries => celebration.kind == "anniversary",
        }
    }

    /// Empty-state title of a date tab with nothing under this filter.
    fn empty_title(self) -> &'static str {
        match self {
            Filter::All => "No hay celebraciones este día",
            Filter::Birthdays => "No hay cumpleaños este día",
            Filter::Anniversaries => "No hay aniversarios este día",
        }
    }
}

/// One filter chip of Celebraciones, after the artboard: 40 px, radius
/// `control`, 14/600, soft brand fill; the pressed one has a stronger fill,
/// a brand border and a check. Local to the Muro (`ui::Chip` is the
/// outlined pill other pages use).
#[component]
fn FilterChip(option: Filter, filter: RwSignal<Filter>) -> impl IntoView {
    let pressed = move || filter.get() == option;
    view! {
        <button
            type="button"
            data-muro="filtro"
            aria-pressed=move || if pressed() { "true" } else { "false" }
            on:click=move |_| filter.set(option)
            class=move || {
                let state = if pressed() {
                    "border-brand-600 bg-brand-100"
                } else {
                    "border-brand-100 bg-brand-50 hover:bg-brand-100"
                };
                format!(
                    "inline-flex h-10 items-center gap-1.5 rounded-control border px-3 text-sm font-semibold text-brand-700 transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 {state}"
                )
            }
        >
            {move || pressed().then(|| view! { <Icon name=IconName::Check size=16 class="shrink-0"/> })}
            {option.label()}
        </button>
    }
}

/// "04/12" → "4 dic", plus " (hoy)" when it is `today_label`.
fn date_tab_label(date_label: &str, today_label: &str) -> String {
    const MONTHS: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    let pretty = date_label
        .split_once('/')
        .and_then(|(day, month)| {
            let day: u32 = day.parse().ok()?;
            let month: usize = month.parse().ok()?;
            let name = MONTHS.get(month.checked_sub(1)?)?;
            Some(format!("{day} {name}"))
        })
        .unwrap_or_else(|| date_label.to_string());
    if date_label == today_label {
        format!("{pretty} (hoy)")
    } else {
        pretty
    }
}

/// Second line of a celebration row.
fn kind_label(celebration: &CelebrationView) -> String {
    match (celebration.kind.as_str(), celebration.years) {
        ("anniversary", Some(1)) => "Aniversario · 1 año".to_string(),
        ("anniversary", Some(years)) => format!("Aniversario · {years} años"),
        ("anniversary", None) => "Aniversario".to_string(),
        _ => "Cumpleaños".to_string(),
    }
}

/// "Celebraciones": filter chips, one tab per upcoming date (the server
/// sorts by date), the people of the selected date and a link to the
/// full calendar.
#[component]
pub(super) fn CelebrationsCard(
    celebrations: Vec<CelebrationView>,
    #[prop(into)] today_label: String,
) -> impl IntoView {
    let mut dates: Vec<String> = Vec::new();
    for celebration in &celebrations {
        if !dates.contains(&celebration.date_label) && dates.len() < MAX_DATE_TABS {
            dates.push(celebration.date_label.clone());
        }
    }
    let filter = RwSignal::new(Filter::All);
    let selected = RwSignal::new(0usize);
    let count = dates.len();
    // Plain owned data, never `StoredValue`: reading a stored value holds
    // the reactive arena's lock, and touching a signal or another stored
    // value under it can deadlock every thread of the server.
    let tab_refs: Vec<NodeRef<html::Button>> = (0..count).map(|_| NodeRef::new()).collect();
    let key_refs = tab_refs.clone();

    // Arrow keys, Home and End move between the date tabs (roving focus).
    let on_key = move |ev: leptos::ev::KeyboardEvent| {
        if count == 0 {
            return;
        }
        let current = selected.get_untracked();
        let next = match ev.key().as_str() {
            "ArrowRight" => (current + 1) % count,
            "ArrowLeft" => (current + count - 1) % count,
            "Home" => 0,
            "End" => count - 1,
            _ => return,
        };
        ev.prevent_default();
        selected.set(next);
        if let Some(button) = key_refs.get(next).and_then(|node| node.get()) {
            let _ = button.focus();
        }
    };

    let tabs = dates
            .iter()
            .zip(tab_refs)
            .enumerate()
            .map(|(index, (date, node))| {
                let label = date_tab_label(date, &today_label);
                let is_selected = move || selected.get() == index;
                view! {
                    <button
                        node_ref=node
                        type="button"
                        role="tab"
                        id=format!("muro-celebracion-tab-{index}")
                        aria-controls="muro-celebraciones-panel"
                        aria-selected=move || if is_selected() { "true" } else { "false" }
                        tabindex=move || if is_selected() { "0" } else { "-1" }
                        on:click=move |_| selected.set(index)
                        class=move || {
                            let state = if is_selected() {
                                "border-brand-600 bg-brand-50 text-brand-700"
                            } else {
                                "border-transparent text-ink-muted hover:bg-surface-muted hover:text-ink"
                            };
                            format!(
                                "-mb-px h-10 min-w-19 shrink-0 whitespace-nowrap rounded-t-control border-b-2 px-2 text-sm font-semibold transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 {state}"
                            )
                        }
                    >
                        {label}
                    </button>
                }
            })
            .collect_view();

    // The rows of the selected date under the current filter.
    let panel = move || {
        let active = filter.get();
        let index = selected.get();
        let Some(date) = dates.get(index) else {
            return view! {
                <EmptyState
                    icon=IconName::CalendarDays
                    title="No hay celebraciones próximas"
                    description="Cumpleaños y aniversarios de los próximos 30 días."
                />
            }
            .into_any();
        };
        let rows: Vec<CelebrationView> = celebrations
            .iter()
            .filter(|c| c.date_label == *date && active.keeps(c))
            .cloned()
            .collect();
        if rows.is_empty() {
            return view! { <EmptyState icon=IconName::CalendarDays title=active.empty_title()/> }
                .into_any();
        }
        view! {
            <ul class="divide-y divide-line">
                {rows
                    .into_iter()
                    .map(|celebration| {
                        let kind = kind_label(&celebration);
                        view! {
                            <li class="flex items-center gap-2 px-4 py-4">
                                <Avatar name=celebration.name.clone() decorative=true/>
                                <div class="min-w-0">
                                    <p class="text-base leading-5 font-semibold text-ink">{celebration.name}</p>
                                    <p class="text-sm text-ink-muted">{kind}</p>
                                </div>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
        .into_any()
    };

    view! {
        <section
            data-muro="celebraciones"
            aria-labelledby="muro-celebraciones"
            class="flex flex-col rounded-card border border-line bg-surface"
        >
            <div class="px-4 pt-4">
                <h2 id="muro-celebraciones" class="text-lg font-semibold text-ink">"Celebraciones"</h2>
                <div
                    role="group"
                    aria-label="Filtrar celebraciones"
                    class="mt-4 flex flex-wrap gap-2"
                >
                    {Filter::ALL
                        .into_iter()
                        .map(|option| view! { <FilterChip option filter/> })
                        .collect_view()}
                </div>
            </div>
            {(count > 0).then(|| view! {
                <div
                    role="tablist"
                    aria-label="Fecha"
                    on:keydown=on_key
                    class="mt-6 flex gap-1 overflow-x-auto border-b border-line px-4"
                >
                    {tabs}
                </div>
            })}
            <div
                id="muro-celebraciones-panel"
                role="tabpanel"
                aria-labelledby=move || (count > 0).then(|| format!("muro-celebracion-tab-{}", selected.get()))
                class="max-h-80 overflow-y-auto"
            >
                {panel}
            </div>
            <div class="flex h-15 items-center justify-center border-t border-line">
                <a
                    href="/panel/celebraciones"
                    class="inline-flex items-center gap-1.5 rounded-control px-2 py-1.5 text-sm font-semibold text-brand-600 transition-colors hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                    <Icon name=IconName::CalendarDays size=16/>
                    "Ver calendario de celebraciones"
                </a>
            </div>
        </section>
    }
}

/// Sections offered as quick-access tiles, in display order. Each shows
/// only when the role sees it in the panel navigation.
const QUICK_ROUTES: [&str; 6] = [
    "/panel/vacaciones",
    "/panel/aprobaciones",
    "/panel/asistencia",
    "/panel/legajo",
    "/panel/organigrama",
    "/panel/reconocimientos",
];

/// "Accesos rápidos": 64 px circles linking to the Nexo sections `role`
/// can open (the panel navigation decides visibility), each with an
/// accessible name and a tooltip on hover and focus.
#[component]
pub(super) fn QuickAccessCard(role: Role) -> impl IntoView {
    let items = crate::shell::items_for(role, &crate::permissions::held());
    let tiles: Vec<_> = QUICK_ROUTES
        .iter()
        .filter_map(|route| items.iter().find(|item| item.route == *route).copied())
        .collect();
    view! {
        <section
            data-muro="accesos"
            aria-labelledby="muro-accesos"
            class="rounded-card border border-line bg-surface px-4 pt-4 pb-6"
        >
            <h2 id="muro-accesos" class="text-lg font-semibold text-ink">"Accesos rápidos"</h2>
            <ul class="mt-4 grid grid-cols-[repeat(auto-fill,4rem)] justify-between gap-y-3">
                {tiles
                    .into_iter()
                    .map(|item| view! {
                        <li>
                            <a
                                href=item.route
                                aria-label=item.label
                                class="group relative flex size-16 items-center justify-center rounded-pill bg-surface-muted text-brand-600 transition-colors hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                            >
                                <Icon name=item.icon size=28/>
                                <span
                                    aria-hidden="true"
                                    class="pointer-events-none absolute bottom-full left-1/2 z-10 mb-1.5 -translate-x-1/2 whitespace-nowrap rounded-md bg-ink px-2 py-1 text-xs font-medium text-white opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100"
                                >
                                    {item.label}
                                </span>
                            </a>
                        </li>
                    })
                    .collect_view()}
            </ul>
        </section>
    }
}

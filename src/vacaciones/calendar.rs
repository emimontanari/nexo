//! The absences calendar of both Calendario tabs, after the artboard
//! `design/vacaciones-humand/04-calendario.html` (issue #46, S7):
//!
//! - toolbar: previous / period / next / "Hoy", then "Buscar persona" and
//!   the área: the viewer's own ("Tu área: …") in Mis vacaciones, a filter
//!   of áreas in Gestión (the artboard's "Filtrar" and "Descargar" have no
//!   Nexo feature behind them and are not rendered, S4);
//! - the dense month [`CalendarGrid`]: people column (avatar, name,
//!   área), 32 px days, today and weekends tinted, one bar per absence
//!   colored by its status: requested in blue and dashed, approved in
//!   green. The bar's label is the leave type where the viewer may see it
//!   and "Ausente" otherwise. The company's blocked dates hatch their day
//!   columns ([`super::calendar_blocked`], S7 of
//!   `odd/tasks/politicas-empresa.md`) and its holidays tint theirs
//!   ([`super::calendar_holidays`], S8);
//! - the legend card: both states, the types on screen (only for viewers
//!   who were sent them), the month's blocked dates and holidays, and its
//!   total.
//!
//! What a viewer may see is decided by the server
//! ([`super::absences`]); this view only draws what arrived. Its
//! Transition awaits a Resource, so the server streams the month with the
//! HTML (L17 of `odd/tasks/ui-foundation.md`).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;

use super::absences::{
    area_absences, clip, month_last, short_code, status_label, status_tone, team_absence_calendar,
    Absence, AbsenceCalendar, AbsentPerson,
};
use super::format::date_range;
use super::page::load_error;
use crate::ui::calendar::period_label;
use crate::ui::{
    bar_tone_classes, Button, ButtonSize, ButtonVariant, CalendarCell, CalendarGrid,
    CalendarPeriod, CalendarPerson, SearchInput, SelectField, SelectOption, Skeleton, SkeletonKind,
    StatusTone, Toggle,
};

/// The label of an absence whose type the viewer may not see (S6).
pub const AUSENTE: &str = "Ausente";

/// Which calendar: the viewer's área ("Mis vacaciones") or the people
/// they manage ("Gestión").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Area,
    Team,
}

impl Scope {
    /// Base of the ids of the grid and its controls.
    const fn id(self) -> &'static str {
        match self {
            Scope::Area => "vac-cal",
            Scope::Team => "gestion-cal",
        }
    }

    /// What the total counts ("3 ausencias", "1 solicitud").
    const fn nouns(self) -> (&'static str, &'static str) {
        match self {
            Scope::Area => ("ausencia", "ausencias"),
            Scope::Team => ("solicitud", "solicitudes"),
        }
    }
}

/// Search, área filter (Gestión) and "Mostrar solo personas con
/// solicitudes" (Mis vacaciones); they survive a change of month.
#[derive(Clone, Copy)]
struct Filters {
    search: RwSignal<String>,
    area: RwSignal<String>,
    /// Hide the people without absences in the month (área scope only).
    active_only: RwSignal<bool>,
}

/// The day of a person: the absence that covers it (first by start) as
/// one day of its bar, clipped to `[first, last]`. The bar's color is the
/// status (requested: blue and dashed; approved: green); its label the
/// type where the viewer may see it, "Ausente" otherwise. Bars of three
/// or more days carry the name, shorter ones the short code. The spoken
/// text (and tooltip) says label, status and real dates.
pub fn absence_cell(
    absences: &[Absence],
    day: NaiveDate,
    first: NaiveDate,
    last: NaiveDate,
) -> Option<CalendarCell> {
    let absence = absences.iter().find(|a| a.start <= day && day <= a.end)?;
    let (from, to) = clip(absence, first, last)?;
    let wide = (to - from).num_days() >= 2;
    let name = absence.kind.as_ref().map_or(AUSENTE, |kind| &kind.name);
    let label = match (&absence.kind, wide) {
        (_, true) => name.to_owned(),
        (Some(kind), false) => short_code(&kind.name),
        (None, false) => "AUS".to_owned(),
    };
    let spoken = format!(
        "{name}, {}, {}",
        status_label(absence.pending).to_lowercase(),
        date_range(absence.start, absence.end)
    );
    let cell = CalendarCell::new(status_tone(absence.pending), label);
    let cell = if absence.pending {
        cell.pending()
    } else {
        cell
    };
    Some(cell.bar(day == from, day == to).described(spoken))
}
/// The calendar of `scope`, one month at a time (the current one first).
/// A bump of `refresh` (a request made on someone's behalf) re-fetches.
#[component]
pub fn AbsencesCalendar(
    scope: Scope,
    #[prop(optional)] refresh: Option<RwSignal<i64>>,
) -> impl IntoView {
    // "YYYY-MM"; empty: the server's current month.
    let month = RwSignal::new(String::new());
    let filters = Filters {
        search: RwSignal::new(String::new()),
        area: RwSignal::new(String::new()),
        active_only: RwSignal::new(scope == Scope::Area),
    };
    let data = Resource::new(
        move || (month.get(), refresh.map(|r| r.get()).unwrap_or_default()),
        move |(month, _)| async move {
            match scope {
                Scope::Area => area_absences(month).await,
                Scope::Team => team_absence_calendar(month).await,
            }
        },
    );
    view! {
        <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table class="mt-6"/> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(calendar) => view! { <MonthView calendar month filters scope/> }.into_any(),
                    Err(err) => load_error(err).into_any(),
                }
            })}
        </Transition>
    }
}

/// The grid and the legend of one month.
#[component]
fn MonthView(
    calendar: AbsenceCalendar,
    month: RwSignal<String>,
    filters: Filters,
    scope: Scope,
) -> impl IntoView {
    let AbsenceCalendar {
        first,
        today,
        area,
        people,
        blocked,
        holidays,
    } = calendar;
    let mut marks = super::calendar_blocked::marks(&blocked);
    marks.extend(super::calendar_holidays::marks(&holidays));
    let last = month_last(first);
    let anchor = RwSignal::new(first);
    // Another month on screen: fetch it.
    Effect::watch(
        move || anchor.get(),
        move |day, _, _| {
            if (day.year(), day.month()) != (first.year(), first.month()) {
                month.set(day.format("%Y-%m").to_string());
            }
        },
        false,
    );
    let total = people.len();
    let areas: BTreeSet<String> = people
        .iter()
        .map(|p| p.area.clone())
        .filter(|a| !a.trim().is_empty())
        .collect();
    let areas: Vec<SelectOption> = areas
        .into_iter()
        .map(|a| SelectOption::new(a.clone(), a))
        .collect();
    let by_id: Arc<HashMap<String, Vec<Absence>>> = Arc::new(
        people
            .iter()
            .map(|p| (p.id.to_string(), p.absences.clone()))
            .collect(),
    );
    let people = Arc::new(people);
    let shown = {
        let people = people.clone();
        Signal::derive(move || {
            let needle = filters.search.get().trim().to_lowercase();
            let area = filters.area.get();
            let active_only = filters.active_only.get();
            people
                .iter()
                .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle))
                .filter(|p| area.is_empty() || p.area == area)
                .filter(|p| {
                    !active_only || p.absences.iter().any(|a| clip(a, first, last).is_some())
                })
                .map(|p| {
                    CalendarPerson::new(p.id.to_string(), p.name.clone())
                        .with_subtitle(p.area.clone())
                })
                .collect::<Vec<_>>()
        })
    };
    let cell = move |CalendarPerson { key: row, .. }: &CalendarPerson, day: NaiveDate| {
        absence_cell(by_id.get(row)?, day, first, last)
    };
    let id = scope.id();
    // Mis vacaciones lists one área: say which instead of a filter, and
    // hide the people without requests (on by default).
    let area_control = move || match scope {
        Scope::Area => view! {
            <p data-calendario="area" class="text-sm font-semibold text-ink">
                {match area.clone() {
                    Some(name) => format!("Tu área: {name}"),
                    None => "No tenés un área asignada: ves solo tus ausencias.".to_owned(),
                }}
            </p>
            <div class="w-full sm:w-80">
                <Toggle
                    label="Mostrar solo personas con solicitudes"
                    description="Oculta a quienes no tienen solicitudes en el mes."
                    checked=filters.active_only
                    id=format!("{id}-activas")
                />
            </div>
        }
        .into_any(),
        Scope::Team => view! {
            <div class="w-full sm:w-56">
                <SelectField
                    label="Área"
                    hide_label=true
                    value=filters.area
                    options=areas.clone()
                    placeholder="Todas las áreas"
                    id=format!("{id}-area")
                />
            </div>
        }
        .into_any(),
    };
    let toolbar = move || {
        view! {
            <SearchInput
                value=filters.search
                label="Buscar persona"
                placeholder="Buscar persona"
                id=format!("{id}-buscar")
                class="w-full sm:w-56"
            />
            {area_control()}
        }
    };
    let empty = move || empty_rows(total, filters);
    view! {
        <div data-calendario="grid" class="mt-6">
            <CalendarGrid
                people=shown
                anchor
                today
                period=CalendarPeriod::Month
                dense=true
                cell
                toolbar
                empty
                caption="Ausencias por persona y día"
                people_label="Personas"
                id=id
                marks
            />
        </div>
        <Legend people shown first last scope blocked holidays/>
    }
}

/// What the grid shows without rows: nobody in scope, nobody with
/// requests this month (with a way to show everyone), or nobody matching
/// the filters (with a way back).
fn empty_rows(total: usize, filters: Filters) -> AnyView {
    if total == 0 {
        return view! { <p>"No hay personas para mostrar."</p> }.into_any();
    }
    let unfiltered = filters.search.get().trim().is_empty() && filters.area.get().is_empty();
    if unfiltered && filters.active_only.get() {
        return view! {
            <p>
                "No hay solicitudes en este mes. "
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    on:click=move |_| filters.active_only.set(false)
                >
                    "Mostrar a todas las personas"
                </Button>
            </p>
        }
        .into_any();
    }
    view! {
        <p>
            "Nadie coincide con la búsqueda o los filtros elegidos. "
            <Button
                variant=ButtonVariant::Text
                size=ButtonSize::Sm
                on:click=move |_| {
                    filters.search.set(String::new());
                    filters.area.set(String::new());
                    filters.active_only.set(false);
                }
            >
                "Limpiar filtros"
            </Button>
        </p>
    }
    .into_any()
}

fn swatch(tone: StatusTone, pending: bool) -> String {
    format!(
        "inline-block size-5 shrink-0 rounded border {}",
        bar_tone_classes(tone, pending)
    )
}

/// The legend card: both states with their colors (requested: blue and
/// dashed; approved: green), the leave types on screen this month (only
/// those the viewer was sent, so none for colleagues' absences) and the
/// total of the people shown.
#[component]
fn Legend(
    people: Arc<Vec<AbsentPerson>>,
    shown: Signal<Vec<CalendarPerson>>,
    first: NaiveDate,
    last: NaiveDate,
    scope: Scope,
    blocked: Vec<crate::leaves::blocked::BlockedRange>,
    holidays: Vec<crate::leaves::holidays::Holiday>,
) -> impl IntoView {
    let blocked = super::calendar_blocked::blocked_legend(&blocked, first, last);
    let holidays = super::calendar_holidays::holidays_legend(&holidays);
    let in_month = move |absence: &&Absence| clip(absence, first, last).is_some();
    // Names of the types on screen, sorted.
    let types: BTreeSet<String> = people
        .iter()
        .flat_map(|p| p.absences.iter())
        .filter(in_month)
        .filter_map(|absence| absence.kind.as_ref().map(|kind| kind.name.clone()))
        .collect();
    let types = (!types.is_empty()).then(|| {
        let items = types
            .into_iter()
            .map(|name| {
                view! {
                    <li class="flex items-center gap-2 text-sm font-semibold text-ink">
                        <small class="rounded border border-line px-1.5 py-0.5 text-xs font-semibold text-ink-muted">
                            {short_code(&name)}
                        </small>
                        <span>{name.clone()}</span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <ul aria-label="Tipos de licencia" class="flex flex-wrap items-center gap-x-5 gap-y-2">
                {items}
            </ul>
        }
    });
    // Blocked dates and holidays share the types' slot, so a month without
    // them renders the legend as before S7, without an empty marker of
    // their own.
    let types = match (blocked, holidays) {
        (None, None) => types.map(IntoAny::into_any),
        (blocked, holidays) => Some((types, blocked, holidays).into_any()),
    };
    let states = [true, false]
        .into_iter()
        .map(|pending| {
            let tone = status_tone(pending);
            let label = status_label(pending);
            view! {
                <li class="flex items-center gap-2 text-sm font-semibold text-ink">
                    <span
                        aria-hidden="true"
                        data-estado=label.to_lowercase()
                        data-tone=tone.slug()
                        data-pending=pending.then_some("")
                        class=swatch(tone, pending)
                    ></span>
                    <span>{label}</span>
                </li>
            }
        })
        .collect_view();
    let states = view! {
        <ul aria-label="Estados" class="flex flex-wrap items-center gap-x-5 gap-y-2">
            {states}
        </ul>
    };
    let month_name = period_label(CalendarPeriod::Month, first)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let (one, many) = scope.nouns();
    let total = move || {
        let ids: BTreeSet<String> = shown
            .get()
            .into_iter()
            .map(|CalendarPerson { key, .. }| key)
            .collect();
        let count: usize = people
            .iter()
            .filter(|p| ids.contains(&p.id.to_string()))
            .map(|p| p.absences.iter().filter(in_month).count())
            .sum();
        format!(
            "{count} {} en {month_name}",
            if count == 1 { one } else { many }
        )
    };
    view! {
        <div
            role="group"
            aria-label="Leyenda"
            data-calendario="leyenda"
            class="mt-2 flex flex-wrap items-center gap-x-8 gap-y-4 rounded-card border border-line bg-surface p-4"
        >
            {states}
            {types}
            <p data-calendario="total" class="ml-auto text-base text-ink-muted tabular-nums">{total}</p>
        </div>
    }
}

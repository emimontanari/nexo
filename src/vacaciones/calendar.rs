//! The absences calendar of both Calendario tabs, after the artboard
//! `design/vacaciones-humand/04-calendario.html` (issue #46):
//!
//! - toolbar: previous / period / next / "Hoy", then "Buscar persona" and
//!   the área filter (the artboard's "Filtrar" and "Descargar" have no
//!   Nexo feature behind them and are not rendered, S4);
//! - the dense month [`CalendarGrid`]: people column (avatar, name,
//!   área), 32 px days, today and weekends tinted, one bar per absence
//!   (dashed and striped while "en proceso"), colored by leave type where
//!   the viewer may see it and neutral "Ausente" otherwise. Holidays are
//!   not drawn: Nexo has no holiday data (S4);
//! - the legend card: only the types, states and marks on screen, and the
//!   month's total.
//!
//! What a viewer may see is decided by the server
//! ([`super::absences`]); this view only draws what arrived. Its
//! Transition awaits a Resource, so the server streams the month with the
//! HTML (L17 of `odd/tasks/ui-foundation.md`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;

use super::absences::{
    clip, company_absences, month_last, short_code, team_absence_calendar, type_tone, Absence,
    AbsenceCalendar, AbsentPerson,
};
use super::format::date_range;
use super::page::load_error;
use crate::ui::calendar::period_label;
use crate::ui::{
    bar_tone_classes, Button, ButtonSize, ButtonVariant, CalendarCell, CalendarGrid,
    CalendarPeriod, CalendarPerson, SearchInput, SelectField, SelectOption, Skeleton, SkeletonKind,
    StatusTone,
};

/// The label of an absence whose type the viewer may not see (S6).
pub const AUSENTE: &str = "Ausente";

/// Which calendar: the company's ("Mis vacaciones") or the viewer's
/// team ("Gestión").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Company,
    Team,
}

impl Scope {
    /// Base of the ids of the grid and its controls.
    const fn id(self) -> &'static str {
        match self {
            Scope::Company => "vac-cal",
            Scope::Team => "gestion-cal",
        }
    }

    /// What the total counts ("3 ausencias", "1 solicitud").
    const fn nouns(self) -> (&'static str, &'static str) {
        match self {
            Scope::Company => ("ausencia", "ausencias"),
            Scope::Team => ("solicitud", "solicitudes"),
        }
    }
}

/// Search and área filter; they survive a change of month.
#[derive(Clone, Copy)]
struct Filters {
    search: RwSignal<String>,
    area: RwSignal<String>,
}

/// The day of a person: the absence that covers it (first by start) as
/// one day of its bar, clipped to `[first, last]`. Bars of three or more
/// days carry the name, shorter ones the short code.
pub fn absence_cell(
    absences: &[Absence],
    day: NaiveDate,
    first: NaiveDate,
    last: NaiveDate,
) -> Option<CalendarCell> {
    let absence = absences.iter().find(|a| a.start <= day && day <= a.end)?;
    let (from, to) = clip(absence, first, last)?;
    let wide = (to - from).num_days() >= 2;
    let dates = date_range(absence.start, absence.end);
    let (cell, spoken) = match &absence.detail {
        Some(detail) => {
            let label = if wide {
                detail.name.clone()
            } else {
                short_code(&detail.name)
            };
            let state = if detail.pending {
                "en proceso"
            } else {
                "aprobada"
            };
            let cell = CalendarCell::new(type_tone(&detail.code), label);
            let cell = if detail.pending { cell.pending() } else { cell };
            (cell, format!("{}, {state}, {dates}", detail.name))
        }
        None => {
            let label = if wide { AUSENTE } else { "AUS" };
            (
                CalendarCell::new(StatusTone::Neutral, label),
                format!("{AUSENTE}, {dates}"),
            )
        }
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
    };
    let data = Resource::new(
        move || (month.get(), refresh.map(|r| r.get()).unwrap_or_default()),
        move |(month, _)| async move {
            match scope {
                Scope::Company => company_absences(month).await,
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
        people,
    } = calendar;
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
            people
                .iter()
                .filter(|p| needle.is_empty() || p.name.to_lowercase().contains(&needle))
                .filter(|p| area.is_empty() || p.area == area)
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
    let toolbar = move || {
        view! {
            <SearchInput
                value=filters.search
                label="Buscar persona"
                placeholder="Buscar persona"
                id=format!("{id}-buscar")
                class="w-full sm:w-56"
            />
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
            />
        </div>
        <Legend people shown first last scope/>
    }
}

/// What the grid shows without rows: nobody in scope, or nobody matching
/// the filters (with a way back).
fn empty_rows(total: usize, filters: Filters) -> AnyView {
    if total == 0 {
        return view! { <p>"No hay personas para mostrar."</p> }.into_any();
    }
    view! {
        <p>
            "Nadie coincide con la búsqueda o el área elegida. "
            <Button
                variant=ButtonVariant::Text
                size=ButtonSize::Sm
                on:click=move |_| {
                    filters.search.set(String::new());
                    filters.area.set(String::new());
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

/// The legend card: the leave types and states on screen this month
/// (never a type the viewer was not sent) and the total of the people
/// shown.
#[component]
fn Legend(
    people: Arc<Vec<AbsentPerson>>,
    shown: Signal<Vec<CalendarPerson>>,
    first: NaiveDate,
    last: NaiveDate,
    scope: Scope,
) -> impl IntoView {
    let in_month = move |absence: &&Absence| clip(absence, first, last).is_some();
    // Name → code, by name.
    let mut types: BTreeMap<String, String> = BTreeMap::new();
    let (mut approved, mut pending, mut hidden) = (false, false, false);
    for absence in people
        .iter()
        .flat_map(|p| p.absences.iter())
        .filter(in_month)
    {
        match &absence.detail {
            Some(detail) => {
                types.insert(detail.name.clone(), detail.code.clone());
                pending |= detail.pending;
                approved |= !detail.pending;
            }
            None => hidden = true,
        }
    }
    let types = (!types.is_empty()).then(|| {
        let items = types
            .into_iter()
            .map(|(name, code)| {
                let tone = type_tone(&code);
                view! {
                    <li class="flex items-center gap-2 text-sm font-semibold text-ink">
                        <span aria-hidden="true" data-tone=tone.slug() class=swatch(tone, false)></span>
                        <span>{name.clone()}</span>
                        <small class="font-normal text-ink-muted">{short_code(&name)}</small>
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
    let states: Vec<(&str, bool)> = [
        ("Aprobada", false, approved),
        ("En proceso", true, pending),
        (AUSENTE, false, hidden),
    ]
    .into_iter()
    .filter(|(_, _, on)| *on)
    .map(|(label, striped, _)| (label, striped))
    .collect();
    let states = (!states.is_empty()).then(|| {
        let items = states
            .into_iter()
            .map(|(label, striped)| {
                view! {
                    <li class="flex items-center gap-2 text-sm font-semibold text-ink">
                        <span
                            aria-hidden="true"
                            data-tone="neutral"
                            data-pending=striped.then_some("")
                            class=swatch(StatusTone::Neutral, striped)
                        ></span>
                        <span>{label}</span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <ul aria-label="Estados" class="flex flex-wrap items-center gap-x-5 gap-y-2">
                {items}
            </ul>
        }
    });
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
            {types}
            {states}
            <p data-calendario="total" class="ml-auto text-base text-ink-muted tabular-nums">{total}</p>
        </div>
    }
}

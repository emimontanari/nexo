//! The absences calendar of both Calendario tabs, after the artboard
//! `design/calendario-ausencias/02-linea-de-tiempo.html` (S6 of
//! `odd/tasks/licencias-referencia.md`):
//!
//! - one toolbar row: previous / month / next / "Hoy", the área (a
//!   selector for admins in Gestión, text for everyone else), "Buscar
//!   persona" and the "Solo con ausencias" chip (off: everyone listed);
//! - the summary strip: who is away today and this week (by the company's
//!   clock, from the server) and, with an área cap, the days above it (a
//!   toggle that highlights their columns);
//! - the privacy line: whose leave types the viewer sees;
//! - the card: the month timeline ([`super::timeline_view::Timeline`]),
//!   the message when no row shows, and the legend in its footer with the
//!   month's holidays in words (S8).
//!
//! What a viewer may see is decided by the server
//! ([`super::absences`]); this view only draws what arrived. Its
//! Transition awaits a Resource keyed on the month, the admin's área and
//! the page's `refresh`, so the server streams the month with the HTML
//! (L17 of `odd/tasks/ui-foundation.md`) and a stale answer never lands.

use std::sync::Arc;

use chrono::{Datelike, Months, NaiveDate};
use leptos::prelude::*;

use super::absences::{
    area_absences, clip, month_last, team_absence_calendar, AbsenceCalendar, AbsentPerson,
    AreaChoice, AwaySummary, DailyQuota, TypeVisibility,
};
use super::detail_view::DetailState;
use super::format::month_long;
use super::page::load_error;
use super::timeline::{
    columns, empty_text, fold, holiday_list, names_text, over_days, over_text, Way,
};
use super::timeline_view::{Timeline, HATCH, HOLIDAY, HOLIDAY_MARK, WEEKEND};
use crate::ui::calendar::{month_title, period_label};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, CalendarPeriod, Chip, Icon, IconButton, IconName,
    SearchInput, SelectField, SelectOption, Skeleton, SkeletonKind,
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
    /// Base of the ids of the timeline and its controls.
    const fn id(self) -> &'static str {
        match self {
            Scope::Area => "vac-cal",
            Scope::Team => "gestion-cal",
        }
    }
}

/// The month asked for ("YYYY-MM"; empty: the server's current one), the
/// admin's área (a department id; empty: the whole company), the search
/// and the chip. Kept above the Transition, so they survive a new month.
#[derive(Clone, Copy)]
struct Controls {
    month: RwSignal<String>,
    area: RwSignal<String>,
    search: RwSignal<String>,
    only: RwSignal<bool>,
}

/// The calendar of `scope`, one month at a time (the current one first).
/// A bump of `refresh` (a request made or cancelled) re-fetches; with
/// `detail`, a bar the viewer may open opens that request's drawer.
#[component]
pub(super) fn AbsencesCalendar(
    scope: Scope,
    #[prop(optional)] refresh: Option<RwSignal<i64>>,
    #[prop(optional)] detail: Option<DetailState>,
) -> impl IntoView {
    let controls = Controls {
        month: RwSignal::new(String::new()),
        area: RwSignal::new(String::new()),
        search: RwSignal::new(String::new()),
        only: RwSignal::new(false),
    };
    let data = Resource::new(
        move || {
            (
                controls.month.get(),
                controls.area.get(),
                refresh.map(|r| r.get()).unwrap_or_default(),
            )
        },
        move |(month, area, _)| async move {
            match scope {
                Scope::Area => area_absences(month).await,
                Scope::Team => team_absence_calendar(month, area).await,
            }
        },
    );
    view! {
        <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table class="mt-6"/> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(calendar) => view! { <MonthView calendar controls scope detail/> }.into_any(),
                    Err(err) => load_error(err).into_any(),
                }
            })}
        </Transition>
    }
}

/// Who the list is, as the count and the messages name it: the área, the
/// whole company (admin), the leader's team, or nobody's área.
fn place(scope: Scope, area: Option<&str>, areas: &[AreaChoice]) -> (String, String) {
    match (scope, area) {
        (_, Some(name)) => (name.to_owned(), format!(" de {name}")),
        (Scope::Area, None) => ("Sin área".to_owned(), String::new()),
        (Scope::Team, None) if !areas.is_empty() => {
            ("Toda la empresa".to_owned(), " de la empresa".to_owned())
        }
        (Scope::Team, None) => ("Tu equipo".to_owned(), " de tu equipo".to_owned()),
    }
}

/// "YYYY-MM" of the month of `day`.
fn key(day: NaiveDate) -> String {
    day.format("%Y-%m").to_string()
}

/// Brings today's column into view (browser only: an event handler).
fn scroll_to_today(id: &str) {
    use leptos::wasm_bindgen::JsCast;
    let Some(region) = document().get_element_by_id(&format!("{id}-scroll")) else {
        return;
    };
    let today = region
        .query_selector(r#"[aria-current="date"]"#)
        .ok()
        .flatten()
        .and_then(|day| day.dyn_into::<leptos::web_sys::HtmlElement>().ok());
    if let Some(today) = today {
        region.set_scroll_left((today.offset_left() - region.client_width() / 2).max(0));
    }
}

/// The toolbar, the summary, the privacy line and the card of one month.
#[component]
fn MonthView(
    calendar: AbsenceCalendar,
    controls: Controls,
    scope: Scope,
    detail: Option<DetailState>,
) -> impl IntoView {
    let AbsenceCalendar {
        first,
        today,
        area,
        people,
        blocked,
        holidays,
        areas,
        quota,
        away,
        visibility,
        ..
    } = calendar;
    let last = month_last(first);
    let id = scope.id();
    let month = month_long(first);
    let (name, of_place) = place(scope, area.as_deref(), &areas);
    let total = people.len();
    let people = Arc::new(people);
    let shown = {
        let people = people.clone();
        Signal::derive(move || {
            let needle = fold(controls.search.get().trim());
            let only = controls.only.get();
            people
                .iter()
                .enumerate()
                .filter(|(_, p)| needle.is_empty() || fold(&p.name).contains(&needle))
                .filter(|(_, p)| !only || away_in(p, first, last))
                .map(|(at, _)| at)
                .collect::<Vec<_>>()
        })
    };
    let count = {
        let name = name.clone();
        Signal::derive(move || format!("{} de {total} · {name}", shown.with(Vec::len)))
    };
    let flash = RwSignal::new(false);
    let empty = {
        let people = people.clone();
        move || {
            if !shown.with(Vec::is_empty) {
                return None;
            }
            let query = controls.search.get().trim().to_owned();
            let needle = fold(&query);
            let matches: Vec<String> = people
                .iter()
                .filter(|p| !query.is_empty() && fold(&p.name).contains(&needle))
                .map(|p| p.name.clone())
                .collect();
            let (text, way) = empty_text(total, &query, &matches, &of_place, month);
            Some(empty_view(text, way, controls))
        }
    };
    let days = columns(first, last, today, &holidays, &blocked);
    let holidays_text = holiday_list(&days).map(|text| {
        view! { <p data-calendario="feriados" class="px-4 pb-2.5 text-xs text-ink-muted">{text}</p> }
    });
    let toolbar = toolbar(first, today, id, controls, &areas, scope, area.as_deref());
    let summary = summary(&away, quota.as_ref(), first, flash);
    view! {
        {toolbar}
        {summary}
        <p data-calendario="privacidad" class="mt-2 flex items-center gap-1.5 text-sm text-ink-muted">
            <Icon name=IconName::Info size=16/>
            {privacy(visibility)}
        </p>
        <section
            data-calendario="grid"
            aria-label=format!("Ausencias de {}", month_title(first))
            class="mt-3 max-w-full overflow-hidden rounded-card border border-line bg-surface shadow-card"
        >
            <Timeline
                id
                columns=days
                people
                shown
                count
                quota=quota.clone()
                flash
                detail
                caption=format!("Ausencias por persona y día, {}", period_label(CalendarPeriod::Month, first))
                region=format!("Línea de tiempo de {month}, se desplaza en horizontal en pantallas angostas")
            />
            {empty}
            {legend(quota.as_ref())}
            {holidays_text}
        </section>
    }
}

/// Whether `person` has an absence in the month.
fn away_in(person: &AbsentPerson, first: NaiveDate, last: NaiveDate) -> bool {
    person
        .absences
        .iter()
        .any(|absence| clip(absence, first, last).is_some())
}

/// The privacy line (wording of `design/calendario-ausencias/04-estados.html`).
const fn privacy(visibility: TypeVisibility) -> &'static str {
    match visibility {
        TypeVisibility::Own => "Solo ves el tipo de licencia en tus propias ausencias.",
        TypeVisibility::OwnAndReports => {
            "Ves el tipo de licencia en tus ausencias y en las de las personas a tu cargo."
        }
        TypeVisibility::Everyone => "Ves el tipo de licencia de todas las personas de la lista.",
    }
}

/// "1 persona", "8 personas".
fn people_word(count: u32) -> String {
    if count == 1 {
        "1 persona".to_owned()
    } else {
        format!("{count} personas")
    }
}

/// One row: month navigation, the área, the search and the chip.
fn toolbar(
    first: NaiveDate,
    today: NaiveDate,
    id: &'static str,
    controls: Controls,
    areas: &[AreaChoice],
    scope: Scope,
    area: Option<&str>,
) -> impl IntoView {
    let previous = first.checked_sub_months(Months::new(1)).unwrap_or(first);
    let next = first.checked_add_months(Months::new(1)).unwrap_or(first);
    let this_month = (first.year(), first.month()) == (today.year(), today.month());
    let go = move |day: NaiveDate| controls.month.set(key(day));
    let area_control = if areas.is_empty() {
        let text = match (scope, area) {
            (Scope::Area, Some(name)) => format!("Tu área: {name}"),
            (Scope::Area, None) => "No tenés un área asignada: ves solo tus ausencias.".to_owned(),
            (Scope::Team, _) => "Tu equipo: las personas a tu cargo".to_owned(),
        };
        view! { <p data-calendario="area" class="text-sm font-semibold text-ink">{text}</p> }
            .into_any()
    } else {
        let options = areas
            .iter()
            .map(|choice| {
                SelectOption::new(
                    choice.id.map(|id| id.to_string()).unwrap_or_default(),
                    format!("{} · {}", choice.name, people_word(choice.people)),
                )
            })
            .collect();
        // No fixed width: the selector sizes to its longest option and the
        // toolbar wraps.
        view! {
            <div data-calendario="area" class="flex items-center gap-2">
                <span aria-hidden="true" class="text-sm font-medium text-ink">"Área"</span>
                <SelectField label="Área" hide_label=true value=controls.area options id=format!("{id}-area")/>
            </div>
        }
        .into_any()
    };
    view! {
        <div
            role="toolbar"
            aria-label="Navegación y filtros del calendario"
            data-calendario="toolbar"
            class="mt-6 flex flex-wrap items-center gap-2"
        >
            <IconButton
                icon=IconName::ChevronLeft
                label=format!("Mes anterior: {}", period_label(CalendarPeriod::Month, previous))
                on:click=move |_| go(previous)
            />
            <p id=format!("{id}-mes") aria-live="polite" class="min-w-39 text-center text-lg font-semibold text-ink">
                {month_title(first)}
            </p>
            <IconButton
                icon=IconName::ChevronRight
                label=format!("Mes siguiente: {}", period_label(CalendarPeriod::Month, next))
                on:click=move |_| go(next)
            />
            <Button
                variant=ButtonVariant::Outline
                on:click=move |_| if this_month { scroll_to_today(id) } else { go(today) }
            >
                "Hoy"
            </Button>
            <span aria-hidden="true" class="mx-2 hidden h-8 w-px bg-line md:block"></span>
            {area_control}
            <span aria-hidden="true" class="hidden flex-1 lg:block"></span>
            <SearchInput
                value=controls.search
                label="Buscar persona"
                placeholder="Buscar persona"
                id=format!("{id}-buscar")
                class="w-full sm:w-64"
            />
            <Chip
                label="Solo con ausencias"
                selected=controls.only
                on:click=move |_| controls.only.update(|only| *only = !*only)
            />
        </div>
    }
}

/// "Hoy no falta nadie" / "Hoy falta 1" / "Hoy faltan 3".
fn away_count(when: &str, names: &[String]) -> String {
    match names.len() {
        0 => format!("{when} no falta nadie"),
        1 => format!("{when} falta 1"),
        count => format!("{when} faltan {count}"),
    }
}

/// The strip under the toolbar: today, this week and the cap.
pub(super) fn summary(
    away: &AwaySummary,
    quota: Option<&DailyQuota>,
    first: NaiveDate,
    flash: RwSignal<bool>,
) -> impl IntoView {
    let item = |label: String, names: &[String]| {
        // Nobody away: the label says it all.
        let who = (!names.is_empty()).then(|| {
            view! { <span class="text-sm text-ink-muted">{names_text(names)}</span> }
        });
        view! {
            <li class="flex items-baseline gap-2 border-line px-4 py-3 not-first:border-t sm:not-first:border-t-0 sm:not-first:border-l">
                <b class="text-base font-semibold text-ink tabular-nums">{label}</b>
                {who}
            </li>
        }
    };
    let warning = quota.and_then(|quota| over_text(&over_days(first, quota), quota.max));
    let warning = warning.map(|text| {
        view! {
            <li class="flex items-center border-t border-line px-2 py-1.5 sm:ml-auto sm:border-t-0">
                <button
                    type="button"
                    data-calendario="tope"
                    aria-pressed=move || if flash.get() { "true" } else { "false" }
                    class="inline-flex h-9 items-center gap-2 rounded-control border border-warning bg-warning-subtle px-3 text-sm font-semibold text-warning-fg hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                    on:click=move |_| flash.update(|on| *on = !*on)
                >
                    <Icon name=IconName::TriangleAlert size=16/>
                    {text}
                </button>
            </li>
        }
    });
    view! {
        <ul
            aria-label=format!("Resumen de {}", month_long(first))
            data-calendario="resumen"
            class="mt-3 flex flex-col rounded-card border border-line bg-surface sm:flex-row sm:flex-wrap"
        >
            {item(away_count("Hoy", &away.today), &away.today)}
            {item(away_count("Esta semana", &away.week), &away.week)}
            {warning}
        </ul>
    }
}

/// The message without rows and its way out.
fn empty_view(text: String, way: Way, controls: Controls) -> impl IntoView {
    let action = match way {
        Way::ClearSearch => Some(view! {
            <Button variant=ButtonVariant::Text size=ButtonSize::Sm on:click=move |_| controls.search.set(String::new())>
                "Limpiar búsqueda"
            </Button>
        }
        .into_any()),
        Way::ShowAll => Some(view! {
            <Button variant=ButtonVariant::Text size=ButtonSize::Sm on:click=move |_| controls.only.set(false)>
                "Mostrar a todas las personas"
            </Button>
        }
        .into_any()),
        Way::Nothing => None,
    };
    view! {
        <p data-calendario="vacio" class="flex flex-wrap items-center gap-2 border-t border-line px-4 py-3 text-sm text-ink-muted">
            {text}
            {action}
        </p>
    }
}

/// The legend in the card's footer; the cap's entry only with one.
fn legend(quota: Option<&DailyQuota>) -> impl IntoView {
    let swatch = "inline-flex h-4 w-5.5 shrink-0 items-center justify-center rounded";
    let over = quota.map(|quota| {
        view! {
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" class=format!("{swatch} border border-warning bg-warning-subtle text-warning-fg")>
                    <Icon name=IconName::TriangleAlert size=12/>
                </span>
                {format!("Más de {} ausentes", quota.max)}
            </li>
        }
    });
    view! {
        <ul
            aria-label="Referencias"
            data-calendario="leyenda"
            class="flex flex-wrap items-center gap-x-5 gap-y-1.5 border-t border-line px-4 py-2.5 text-xs text-ink-muted"
        >
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" data-estado="aprobada" class=format!("{swatch} border border-success bg-success-subtle text-success-fg")>
                    <Icon name=IconName::Check size=12/>
                </span>
                "Aprobada"
            </li>
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" data-estado="solicitada" class=format!("{swatch} border-[1.5px] border-dashed border-info bg-info-subtle text-info-fg")>
                    <Icon name=IconName::Clock size=12/>
                </span>
                "Solicitada, sin aprobar"
            </li>
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" class=format!("{swatch} border border-line-strong {WEEKEND}")></span>
                "Fin de semana"
            </li>
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" class=format!("{swatch} relative border border-line-strong {HOLIDAY}")>
                    <span class=HOLIDAY_MARK></span>
                </span>
                "Feriado"
            </li>
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" class=format!("{swatch} border border-line-strong {HATCH}")></span>
                "Fecha bloqueada"
            </li>
            {over}
            <li class="inline-flex items-center gap-1.5">
                <span aria-hidden="true" class="inline-block h-4 w-0.5 bg-brand-600"></span>
                "Hoy"
            </li>
        </ul>
    }
}

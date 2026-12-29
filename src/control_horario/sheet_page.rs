//! `/panel/control-horario/hoja`: the timesheet of
//! `05-hoja-de-marcaje.html` ([`super::timesheet`]), built with
//! [`crate::ui`]: back to the time control and the title, "Historial" with
//! the incidents filter, the period and its arrows, the person's card with
//! worked, scheduled and balance, and a row per day (newest first) with
//! scheduled, worked with the difference, punches and incidents, each one
//! opening the day editor ([`super::editor`]).
//!
//! The URL holds the person, the period and the incidents
//! ([`super::filters::Query`] with `persona`), so a reload shows the same
//! timesheet; the incidents narrow the days the server sent.

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::editor::{DayEditorPanel, EditTarget};
use super::filters::{difference, hours, punches, Query, PAGE_HREF};
use super::page::{scheduled_view, worked_view, Checklist, PeriodControls, Popup, Ui};
use super::timesheet::{person_timesheet, Timesheet};
use super::{DayTotal, Incident};
use crate::ui::{
    Avatar, AvatarSize, ButtonVariant, Icon, IconButton, IconName, Skeleton, SkeletonKind,
    StatusPill, ToastRegion,
};

/// A timesheet URL without a person.
pub const NO_PERSON: &str = "Elegí a una persona desde el control horario.";

/// `/panel/control-horario/hoja`.
#[component]
pub fn TimesheetPage() -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(Query::from_params));
    // The server reads the person and the period; the incidents narrow
    // what it sent, so they are not part of the key.
    let input = Memo::new(move |_| url.with(Query::sheet_input));
    let ui = Ui::new(String::new());
    let data = Resource::new(
        move || (input.get(), ui.refresh.get()),
        |(input, _)| async move {
            match input {
                Some(input) => person_timesheet(input).await,
                None => Err(ServerFnError::new(NO_PERSON)),
            }
        },
    );
    view! {
        <div data-control="hoja" class="pb-6">
            <header class="mb-6 flex items-center gap-2">
                <IconButton
                    icon=IconName::ArrowLeft
                    label="Volver a control horario"
                    variant=ButtonVariant::Text
                    href=PAGE_HREF
                />
                <h1 class="text-lg font-semibold text-ink">"Hoja de marcaje"</h1>
            </header>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=6/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(sheet) => view! { <Sheet sheet url ui/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {crate::attendance::clock::refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
            <DayEditorPanel editing=ui.editing refresh=ui.refresh toasts=ui.toasts/>
            <ToastRegion toasts=ui.toasts/>
        </div>
    }
}

/// Classes of a header cell and of a body cell.
const TH: &str =
    "h-15 bg-surface-muted px-4 text-left font-semibold whitespace-nowrap text-ink-muted";
const TD: &str = "h-19 border-t border-line px-4 py-2 align-middle text-ink";

/// "Diciembre, 9" and "Miércoles".
fn date_cell(date: NaiveDate) -> (String, String) {
    let month = crate::ui::calendar::month_title(date);
    let month = month
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let weekday = crate::attendance::format::day_spoken(date);
    let weekday = weekday
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    (
        format!("{month}, {}", chrono::Datelike::day(&date)),
        weekday,
    )
}

/// "9 de diciembre".
fn spoken_day(date: NaiveDate) -> String {
    let long = crate::ui::calendar::long_date(date);
    long.split_once(' ')
        .map(|(_, rest)| rest.to_owned())
        .unwrap_or(long)
}

/// One of the three numbers of the card.
fn figure(icon: IconName, label: &'static str, value: String) -> impl IntoView {
    view! {
        <div class="flex h-18 w-39 items-center gap-3 rounded-card border border-line bg-surface px-4">
            <span class="inline-flex size-8 shrink-0 items-center justify-center rounded-pill bg-surface-muted text-ink-muted" aria-hidden="true">
                <Icon name=icon size=16/>
            </span>
            <span class="flex flex-col">
                <small class="text-xs text-ink-muted">{label}</small>
                <b class="font-semibold whitespace-nowrap tabular-nums text-ink">{value}</b>
            </span>
        </div>
    }
}

/// The timesheet of one person.
#[component]
pub fn Sheet(sheet: Timesheet, url: Memo<Query>, ui: Ui) -> impl IntoView {
    let window = sheet.window;
    let person = sheet.person.id;
    let balance = sheet.balance();
    let balance = if balance < 0 {
        difference(balance)
    } else {
        hours(balance)
    };
    let days = StoredValue::new(sheet.days.clone());
    let rows = move || {
        let wanted = url.with(|url| url.incidents.clone());
        let shown: Vec<DayTotal> = days.with_value(|days| {
            days.iter()
                .filter(|day| {
                    wanted.is_empty()
                        || wanted
                            .iter()
                            .any(|incident| day.incidents.contains(incident))
                })
                .cloned()
                .collect()
        });
        if shown.is_empty() {
            return view! {
                <tr><td colspan="6" class="px-6 py-8 text-center text-sm text-ink-muted">
                    "Ningún día coincide con las incidencias."
                </td></tr>
            }
            .into_any();
        }
        shown
            .into_iter()
            .map(|total| view! { <SheetRow total person ui/> })
            .collect_view()
            .into_any()
    };
    view! {
        <section aria-labelledby="hoja-historial" class="mx-auto w-full max-w-250">
            <div class="flex flex-wrap items-center gap-2">
                <h2 id="hoja-historial" class="flex-1 text-3xl font-bold text-ink">"Historial"</h2>
                <Checklist
                    popup=Popup::Incidents
                    title="Incidencias"
                    id="hoja-incidencias"
                    options=Incident::ALL.iter().map(|incident| (incident.slug(), incident.label())).collect()
                    chosen=Signal::derive(move || url.with(|url| url.incidents.iter().map(|incident| incident.slug()).collect()))
                    apply=Callback::new(move |slugs: Vec<&'static str>| Query {
                        incidents: slugs.iter().filter_map(|slug| Incident::parse(slug)).collect(),
                        ..url.get_untracked()
                    })
                    ui
                />
                <PeriodControls window url/>
            </div>
            <section
                aria-label=format!("Resumen de {}", sheet.person.name)
                class="mt-6 flex flex-wrap items-center gap-4 rounded-card border border-line bg-surface p-4 shadow-card"
            >
                <Avatar name=sheet.person.name.clone() size=AvatarSize::Lg decorative=true/>
                <span class="flex min-w-0 flex-1 flex-col">
                    <small class="truncate text-xs text-ink-muted">{sheet.email.clone()}</small>
                    <b class="truncate text-base font-semibold text-ink">{sheet.person.name.clone()}</b>
                </span>
                {figure(IconName::Briefcase, "Trabajado", hours(sheet.worked_minutes))}
                {figure(IconName::CalendarClock, "Programado", hours(sheet.scheduled_minutes))}
                {figure(IconName::Scale, "Balance", balance)}
            </section>
            // `relative` keeps the hidden text of its header inside the scroll:
            // without it, it widens the page on a phone.
            <div class="relative mt-6 overflow-x-auto rounded-card border border-line bg-surface shadow-card">
                <table class="w-full min-w-200 table-fixed border-collapse text-base">
                    <colgroup>
                        <col class="w-40"/>
                        <col class="w-60"/>
                        <col class="w-50"/>
                        <col class="w-46"/>
                        <col/>
                        <col class="w-14"/>
                    </colgroup>
                    <thead>
                        <tr>
                            <th scope="col" class=TH>"Fecha"</th>
                            <th scope="col" class=TH>"Programado"</th>
                            <th scope="col" class=TH>"Trabajado"</th>
                            <th scope="col" class=TH>"Marcajes"</th>
                            <th scope="col" class=TH>"Incidencias"</th>
                            <th scope="col" class=format!("{TH} px-2")><span class="sr-only">"Abrir el día"</span></th>
                        </tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </table>
            </div>
        </section>
    }
}

/// One day of the timesheet.
#[component]
fn SheetRow(total: DayTotal, person: uuid::Uuid, ui: Ui) -> impl IntoView {
    // Opening the day to correct it is `control_horario.corregir`'s.
    let corrects =
        crate::permissions::held().has(crate::permissions::Permission::TimeControlCorrect);
    let date = total.day.date;
    let (day, weekday) = date_cell(date);
    let pills = total
        .incidents
        .clone()
        .into_iter()
        .map(|incident| {
            view! {
                <StatusPill tone=incident.tone()>
                    <Icon name=IconName::CircleAlert size=14 class="mr-1"/>
                    {incident.label()}
                </StatusPill>
            }
        })
        .collect_view();
    view! {
        <tr data-control="dia" class="bg-surface hover:bg-canvas">
            <td class=format!("{TD} leading-5")>
                {day}
                <small class="block text-sm text-ink-muted">{weekday}</small>
            </td>
            <td class=TD>{scheduled_view(Some(&total.day), total.scheduled_minutes)}</td>
            <td class=format!("{TD} text-sm")>{worked_view(total.worked_minutes, total.difference())}</td>
            <td class=TD>
                <span class="text-sm whitespace-nowrap tabular-nums text-ink-muted">{punches(&total.day)}</span>
            </td>
            <td class=TD><span class="flex flex-wrap gap-1.5">{pills}</span></td>
            <td class=format!("{TD} px-2 text-center")>
                {corrects.then(|| view! {
                    <button
                        type="button"
                        aria-label=format!("Abrir el {}", spoken_day(date))
                        title=format!("Abrir el {}", spoken_day(date))
                        class="inline-flex size-8 items-center justify-center rounded-control text-ink hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                        on:click=move |_| ui.editing.set(Some(EditTarget { employee: person, date }))
                    >
                        <Icon name=IconName::ChevronRight size=16/>
                    </button>
                })}
            </td>
        </tr>
    }
}

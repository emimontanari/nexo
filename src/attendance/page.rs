//! The Reloj of the collaborator app (`design/asistencia/01-tablero-vivo.html`,
//! S1–S3 of `odd/tasks/asistencia.md`): the timer card with the single
//! button that carries the state, the month history with one row per day
//! inside one card, and the person's requests of correction of their own
//! punches ([`super::requests`], S7).
//!
//! The counter ticks in the browser from the snapshot the server sends
//! ([`ClockValue`]): the server hands the worked seconds and the instant it
//! took them, and the browser only adds the time elapsed since it received
//! them, measured with its own clock but never trusting its absolute value.
//! The server render therefore already carries a plausible running value.
//!
//! What a day shows is decided by the server (its marks, its total, whether
//! it is a holiday, which day is today): expanding a row is the only thing
//! the browser decides, and that state lives in the page, above the
//! suspense that a refresh rebuilds.

use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;

use super::clock::{
    attendance_month, clock_state, iso_duration, live_secs, refusal_text, ClockAction,
    ClockRevision, DayRow, MonthHistory, TodayClock,
};
use super::format;
use super::marks::{ClockPhase, Mark};
use super::requests::CorrectionRequests;
use crate::control_horario::editor::time_on;
use crate::permissions::Permission;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, PageHeader, Skeleton,
    SkeletonKind, StatusPill, StatusTone, ToastRegion, Toasts,
};

/// Attendance page: the Reloj, for the signed-in employee only (nobody
/// reads another person's marks here).
#[component]
pub fn AsistenciaPage() -> impl IntoView {
    // The revision of the shell: bumped after every clock action, here or in
    // the top bar's chip, so both read the clock again.
    let revision = ClockRevision::get();
    // "" = the month in force, which the server resolves in the company's
    // zone.
    let month = RwSignal::new(String::new());
    // Which day row is expanded (see [`OpenDay`]); page-owned so a refresh
    // keeps it.
    let open = RwSignal::new(OpenDay::default());
    // The page's transient messages and the last refusal of the clock.
    let toasts = Toasts::new();
    let error = RwSignal::new(None::<String>);
    // Resources, not bare server-fn futures: the server streams their
    // values with the HTML, so the client hydrates the same content. Their
    // data key carries the shared revision, as the chip of the bar does.
    // Each section for who holds its permission (what the shell brought):
    // the clock `reloj.fichar`, the history `reloj.ver_mis_fichadas`, the
    // requests of correction `control_horario.pedir_correccion`.
    let held = crate::permissions::held();
    let clocks = held.has(Permission::Clock);
    let reads_history = held.has(Permission::ClockHistory);
    let asks = held.has(Permission::TimeControlAsk);
    // The resources are created unconditionally (hooks never sit behind a
    // conditional); what the user does not hold is not asked or rendered.
    let clock = Resource::new(
        move || revision.revision(),
        move |_| async move {
            if clocks {
                clock_state().await.map(Some)
            } else {
                Ok(None)
            }
        },
    );
    let history = Resource::new(
        move || (revision.revision(), month.get()),
        move |(_, month_req)| async move {
            if reads_history {
                attendance_month(month_req).await.map(Some)
            } else {
                Ok(None)
            }
        },
    );
    let timer = clocks.then(|| {
        view! {
            <Suspense fallback=move || {
                view! {
                    <div class="flex flex-col gap-8">
                        <PageHeader title="Asistencia"/>
                        <Skeleton kind=SkeletonKind::Card/>
                    </div>
                }
            }>
                {move || {
                    Suspend::new(async move {
                        match clock.await {
                            Ok(Some(today)) => view! {
                                <div class="flex flex-col gap-8">
                                    <PageHeader
                                        title="Asistencia"
                                        subtitle=format::day_heading(today.today)
                                    />
                                    <TimerCard today revision error toasts/>
                                </div>
                            }
                            .into_any(),
                            Ok(None) => ().into_any(),
                            Err(err) => view! {
                                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                    {refusal_text(&err)}
                                </p>
                            }
                            .into_any(),
                        }
                    })
                    .into_any()
                }}
            </Suspense>
        }
    });
    let history = reads_history.then(|| {
        view! {
            <Suspense fallback=move || {
                view! {
                    <div class="flex flex-col gap-3">
                        <h2 class="text-base font-semibold text-ink">"Historial de marcajes"</h2>
                        <Skeleton kind=SkeletonKind::List rows=5/>
                    </div>
                }
            }>
                {move || {
                    Suspend::new(async move {
                        match history.await {
                            Ok(Some(history)) => view! {
                                <HistorySection month open history/>
                            }
                            .into_any(),
                            Ok(None) => ().into_any(),
                            Err(err) => view! {
                                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                    {refusal_text(&err)}
                                </p>
                            }
                            .into_any(),
                        }
                    })
                    .into_any()
                }}
            </Suspense>
        }
    });
    let requests = asks.then(|| view! { <CorrectionRequests toasts/> });
    // Without the clock, the title still heads the page.
    let title = (!clocks).then(|| view! { <PageHeader title="Asistencia"/> });

    view! {
        <div class="mx-auto flex max-w-3xl flex-col gap-8">
            {title}
            {timer}
            {history}
            {requests}
            <ToastRegion toasts/>
        </div>
    }
}

// ---------------------------------------------------------------------------
// The timer card
// ---------------------------------------------------------------------------

/// "Tiempo trabajado", the counter and the line under it, plus the one
/// button that carries the state (and the pause control while running).
#[component]
fn TimerCard(
    today: TodayClock,
    revision: ClockRevision,
    error: RwSignal<Option<String>>,
    toasts: Toasts,
) -> impl IntoView {
    // A request is on its way: the buttons wait for it.
    let busy = RwSignal::new(false);
    let phase = today.phase;
    let act = move |action: ClockAction| {
        if busy.get_untracked() {
            return;
        }
        let _ = error.try_set(None);
        let _ = busy.try_set(true);
        leptos::task::spawn_local(async move {
            let result = action.send().await;
            // This card may already be gone (the refresh below rebuilds
            // it), so its own state is written with `try_*`.
            let _ = busy.try_set(false);
            match result {
                Ok(()) => {
                    let (title, help) = action.toast();
                    toasts.push(title, Some(help.to_owned()));
                    // The shell's revision: the chip of the top bar reads
                    // its clock again on it.
                    revision.bump();
                }
                Err(err) => {
                    let _ = error.try_set(Some(refusal_text(&err)));
                }
            }
        });
    };

    let state_button = match phase {
        ClockPhase::Running => view! {
            <Button
                variant=ButtonVariant::Danger
                size=ButtonSize::Lg
                icon=IconName::Square
                disabled=busy
                on:click=move |_| act(ClockAction::Stop)
            >
                "Detener"
            </Button>
        }
        .into_any(),
        ClockPhase::Paused => view! {
            <Button
                variant=ButtonVariant::Outline
                size=ButtonSize::Lg
                icon=IconName::RotateCcw
                disabled=busy
                on:click=move |_| act(ClockAction::Resume)
            >
                "Reanudar"
            </Button>
        }
        .into_any(),
        ClockPhase::Idle => view! {
            <Button
                variant=ButtonVariant::Primary
                size=ButtonSize::Lg
                icon=IconName::Play
                disabled=busy
                on:click=move |_| act(ClockAction::Start)
            >
                "Arrancar jornada"
            </Button>
        }
        .into_any(),
    };
    // The secondary control pauses while running (the paused state's own
    // button is "Reanudar").
    let pause_button = (phase == ClockPhase::Running).then(|| {
        view! {
            <Button
                variant=ButtonVariant::Outline
                size=ButtonSize::Lg
                icon=IconName::Pause
                disabled=busy
                on:click=move |_| act(ClockAction::Pause)
            >
                "Pausar"
            </Button>
        }
    });
    let line = today.line();

    view! {
        <section
            aria-labelledby="reloj-titulo"
            class="flex flex-wrap items-center justify-between gap-6 rounded-card border border-line bg-surface p-6 shadow-card"
        >
            <div class="min-w-0">
                <h2 id="reloj-titulo" class="text-sm font-medium text-ink-muted">
                    "Tiempo trabajado"
                </h2>
                <ClockValue snapshot_secs=today.worked_secs running=phase.is_open()/>
                <p class="mt-1.5 text-sm text-ink-muted">{line}</p>
            </div>
            <div class="flex flex-wrap items-center gap-3">
                {state_button} {pause_button}
            </div>
            {move || {
                error
                    .get()
                    .map(|text| {
                        view! {
                            <p role="alert" class="w-full text-sm text-danger-fg">
                                {text}
                            </p>
                        }
                    })
            }}
        </section>
    }
}

/// The counter: "05h 12m" with the seconds in the muted part.
///
/// It ticks on [`live_secs`], the timer the top bar's chip shares: the value
/// starts from the server's snapshot and, while the shift is open, the
/// browser only adds the time elapsed since it received it. Before
/// hydration — and with the script disabled — the snapshot is what is on
/// screen.
#[component]
fn ClockValue(
    /// Worked seconds at the instant of the snapshot.
    snapshot_secs: i64,
    /// Whether the shift is open (only then does it tick).
    running: bool,
) -> impl IntoView {
    let total = live_secs(snapshot_secs, running);
    let stamp = move || iso_duration(total.get());
    view! {
        <p class="mt-2 flex items-baseline gap-2 text-4xl font-bold tracking-tight text-ink tabular-nums">
            <time role="timer" aria-live="off" datetime=stamp data-clock="value">
                <span>{move || format::hm(total.get())}</span>
                <span class="ml-2 text-base font-semibold text-ink-muted">
                    {move || format::secs(total.get())}
                </span>
            </time>
        </p>
    }
}

// ---------------------------------------------------------------------------
// The month history
// ---------------------------------------------------------------------------

/// Which day row is expanded.
///
/// `None` until the page is touched: today's row is open, as in the
/// reference. `Some(None)` means the person closed it and nothing is open;
/// `Some(Some(day))` is the row they opened. The page owns it, so a refresh
/// of the history keeps what is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OpenDay(Option<Option<NaiveDate>>);

impl OpenDay {
    /// The row on screen as expanded.
    fn shown(self, today: NaiveDate) -> Option<NaiveDate> {
        match self.0 {
            None => Some(today),
            Some(open) => open,
        }
    }

    /// The state after pressing `day`: open it, or close it if it was open.
    fn toggle(self, today: NaiveDate, day: NaiveDate) -> Self {
        if self.shown(today) == Some(day) {
            Self(Some(None))
        } else {
            Self(Some(Some(day)))
        }
    }
}

/// "Historial de marcajes" with the month stepper and the single card that
/// holds a row per day.
#[component]
fn HistorySection(
    month: RwSignal<String>,
    open: RwSignal<OpenDay>,
    history: MonthHistory,
) -> impl IntoView {
    let previous = history.previous.clone();
    let next = history.next.clone();
    let previous_label = format::month_spoken(&history.previous);
    let next_label = format::month_spoken(&history.next);
    let label = history.label.clone();
    let today = history.today;
    let days = history.days.clone();

    view! {
        <section aria-labelledby="historial-titulo" class="flex flex-col gap-3">
            <div class="flex flex-wrap items-center justify-between gap-4">
                <h2 id="historial-titulo" class="text-base font-semibold text-ink">
                    "Historial de marcajes"
                </h2>
                <div
                    role="group"
                    aria-label="Cambiar de mes"
                    class="inline-flex h-10 items-center gap-1 rounded-control border border-line bg-surface px-1"
                >
                    <IconButton
                        icon=IconName::ChevronLeft
                        label=format!("Mes anterior: {previous_label}")
                        size=ButtonSize::Sm
                        class="border-transparent"
                        on:click=move |_| month.set(previous.clone())
                    />
                    <p
                        aria-live="polite"
                        data-clock="mes"
                        class="min-w-34 text-center text-sm font-semibold tabular-nums text-ink"
                    >
                        {label}
                    </p>
                    <IconButton
                        icon=IconName::ChevronRight
                        label=format!("Mes siguiente: {next_label}")
                        size=ButtonSize::Sm
                        class="border-transparent"
                        on:click=move |_| month.set(next.clone())
                    />
                </div>
            </div>
            <div class="overflow-hidden rounded-card border border-line bg-surface shadow-card">
                <For each=move || days.clone() key=|row| row.date let:row>
                    <DaySection row today open/>
                </For>
            </div>
        </section>
    }
}

/// One day: the date chip, the day's total and the chevron that opens its
/// marks.
#[component]
fn DaySection(row: DayRow, today: NaiveDate, open: RwSignal<OpenDay>) -> impl IntoView {
    let date = row.date;
    let is_today = date == today;
    let panel = format!("dia-{}", date.format("%Y%m%d"));
    let is_open = move || open.get().shown(today) == Some(date);
    let toggle = move |_| open.update(|state| *state = state.toggle(today, date));
    let spoken = format!("{} {}", format::day_spoken(date), date.day());
    // The chip of today is tinted with the brand tone; the others are plain.
    let chip = if is_today {
        "flex size-13 shrink-0 flex-col items-center justify-center gap-0.5 rounded-control border border-brand-100 bg-brand-50"
    } else {
        "flex size-13 shrink-0 flex-col items-center justify-center gap-0.5 rounded-control border border-line bg-surface"
    };
    let chip_text = if is_today {
        "text-brand-700"
    } else {
        "text-ink"
    };
    let chip_weekday = if is_today {
        "text-xs font-semibold uppercase tracking-wide text-brand-700"
    } else {
        "text-xs font-semibold uppercase tracking-wide text-ink-muted"
    };
    let holiday = row.holiday.clone();
    // The run in course shows on the row of its entry, also yesterday's.
    let in_course = row.phase().is_open();
    let total = row.total();
    let marks = row.marks.clone();

    view! {
        <div data-day=date.format("%Y-%m-%d").to_string() class="border-t border-line first:border-t-0">
            <button
                type="button"
                aria-expanded=move || if is_open() { "true" } else { "false" }
                aria-controls=panel.clone()
                on:click=toggle
                class="group grid w-full grid-cols-[3.25rem_minmax(0,1fr)_1.25rem] items-center gap-5 px-6 py-3 text-left transition-colors hover:bg-canvas focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600"
            >
                <span class="sr-only">{spoken}</span>
                <span aria-hidden="true" class=chip>
                    <span class=chip_weekday>{format::weekday_chip(date)}</span>
                    <span class=format!("text-xl font-bold tabular-nums {chip_text}")>
                        {date.day()}
                    </span>
                </span>
                <span class="flex min-w-0 flex-col items-start gap-0.5">
                    <span class="flex flex-wrap items-center gap-3">
                        <span class="text-base font-semibold tabular-nums text-ink">{total}</span>
                        {holiday
                            .clone()
                            .map(|name| {
                                view! {
                                    <span title=name data-day-holiday="">
                                        <StatusPill tone=StatusTone::Neutral>"Feriado"</StatusPill>
                                    </span>
                                }
                            })}
                        {in_course
                            .then(|| view! { <StatusPill tone=StatusTone::Success>"En curso"</StatusPill> })}
                    </span>
                </span>
                <span aria-hidden="true" class="justify-self-end text-ink-muted">
                    <Icon
                        name=IconName::ChevronDown
                        class="transition-transform group-aria-expanded:rotate-180"
                    />
                </span>
            </button>
            {move || {
                is_open()
                    .then(|| {
                        view! {
                            <div class="px-6 pb-6 sm:pl-24" id=panel.clone()>
                                <h3 class="text-base font-semibold text-ink">"Marcajes"</h3>
                                <Marks marks=marks.clone() date/>
                            </div>
                        }
                    })
            }}
        </div>
    }
}

/// The "Marcajes" subsection of the day `date`: each mark as its own card,
/// or the empty state when the day has none.
#[component]
fn Marks(marks: Vec<Mark>, date: NaiveDate) -> impl IntoView {
    if marks.is_empty() {
        return view! {
            <div class="mt-3 flex flex-col items-center gap-0.5 rounded-card border border-line bg-surface px-4 py-6 text-center">
                <span
                    aria-hidden="true"
                    class="mb-1 inline-flex size-10 items-center justify-center rounded-pill bg-warning-subtle text-warning-fg"
                >
                    <Icon name=IconName::Info/>
                </span>
                <p class="text-base font-semibold text-ink">
                    "Todavía no tenés marcajes en este día"
                </p>
                <p class="text-sm text-ink-muted">"Cuando marques, lo vas a ver acá."</p>
            </div>
        }
        .into_any();
    }
    view! {
        <ul class="mt-3 flex flex-col gap-2">
            {marks.into_iter().map(|mark| mark_row(mark, date)).collect_view()}
        </ul>
    }
    .into_any()
}

/// One mark of the day `date`: its time (with the day it fell on when it is
/// a later one, as the exit of a night run: "06:00 (día siguiente)"), its
/// kind and, when known, where it was made.
fn mark_row(mark: Mark, date: NaiveDate) -> impl IntoView {
    let time = time_on(mark.at, date);
    let kind = mark.kind;
    let workplace = mark.workplace;
    view! {
        <li class="flex items-center gap-3.5 rounded-card border border-line bg-surface px-4 py-3">
            <span
                aria-hidden="true"
                class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-surface-muted text-ink-muted"
            >
                <Icon name=kind.icon()/>
            </span>
            <span class="min-w-0">
                <span class="block text-lg font-semibold tabular-nums text-ink">
                    {time}
                </span>
                <span class="flex flex-wrap items-center gap-1 text-sm text-ink-muted">
                    {kind.label()}
                    {workplace
                        .map(|place| {
                            view! {
                                <span aria-hidden="true">"·"</span>
                                <span class="inline-flex items-center gap-1">
                                    <Icon name=place.icon() size=14/>
                                    {place.label()}
                                </span>
                            }
                        })}
                </span>
            </span>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attendance::marks::{MarkKind, Workplace};

    /// Builds and renders inside a reactive owner, as SSR does.
    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// A day of March 2026 (a Tuesday).
    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()
    }

    #[test]
    fn the_counter_renders_the_servers_snapshot_before_hydration() {
        let html = render(|| {
            view! { <ClockValue snapshot_secs=5 * 3600 + 12 * 60 + 47 running=false/> }
        });

        // 5 h 12 min 47 s: the running value the server already computed.
        assert!(html.contains(">05h 12m<"), "{html}");
        assert!(html.contains(">47s<"), "{html}");
        assert!(html.contains(r#"role="timer""#), "{html}");
        // A timer never interrupts a screen reader once a second.
        assert!(html.contains(r#"aria-live="off""#), "{html}");
        assert!(html.contains(r#"datetime="PT5H12M47S""#), "{html}");
    }

    #[test]
    fn the_rows_open_today_by_default_and_close_on_a_second_press() {
        let today = day();
        let default = OpenDay::default();
        assert_eq!(default.shown(today), Some(today));

        let closed = default.toggle(today, today);
        assert_eq!(closed.shown(today), None);

        let other = today.pred_opt().unwrap();
        let opened = closed.toggle(today, other);
        assert_eq!(opened.shown(today), Some(other));
    }

    #[test]
    fn todays_row_shows_its_chip_open_and_the_empty_state() {
        let row = DayRow {
            date: day(),
            worked_secs: 0,
            marks: Vec::new(),
            in_course: false,
            holiday: None,
        };
        let html = render(move || {
            view! {
                <DaySection row=row.clone() today=day() open=RwSignal::new(OpenDay::default())/>
            }
        });

        // The date chip: weekday and number, tinted for today.
        assert!(html.contains(">Mar<"), "{html}");
        assert!(html.contains(">10<"), "{html}");
        assert!(html.contains("bg-brand-50"), "{html}");
        assert!(html.contains("text-brand-700"), "{html}");
        assert!(html.contains(r#"aria-expanded="true""#), "{html}");
        // A working day without marks shows no total.
        assert!(html.contains(">—<"), "{html}");
        assert!(
            html.contains(">Todavía no tenés marcajes en este día<"),
            "{html}"
        );
        assert!(
            html.contains(">Cuando marques, lo vas a ver acá.<"),
            "{html}"
        );
    }

    #[test]
    fn a_holiday_row_shows_its_pill_and_zero_hours() {
        let holiday = NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
        let row = DayRow {
            date: holiday,
            worked_secs: 0,
            marks: Vec::new(),
            in_course: false,
            holiday: Some("Feriado de prueba".to_owned()),
        };
        let html = render(move || {
            view! {
                <DaySection row=row.clone() today=day() open=RwSignal::new(OpenDay::default())/>
            }
        });

        assert!(html.contains(">00h 00m<"), "{html}");
        assert!(html.contains(">Feriado<"), "{html}");
        // Another day of the month is closed, and its chip is not tinted.
        assert!(html.contains(r#"aria-expanded="false""#), "{html}");
        assert!(!html.contains("bg-brand-50"), "{html}");
        assert!(!html.contains(">Marcajes<"), "{html}");
    }

    #[test]
    fn an_open_day_lists_each_mark_with_its_kind_and_place() {
        let row = DayRow {
            date: day(),
            worked_secs: 5 * 3600 + 12 * 60,
            marks: vec![
                Mark {
                    at: day().and_hms_opt(8, 3, 0).unwrap(),
                    kind: MarkKind::In,
                    workplace: Some(Workplace::Office),
                },
                Mark {
                    at: day().and_hms_opt(12, 6, 0).unwrap(),
                    kind: MarkKind::Pause,
                    workplace: None,
                },
            ],
            in_course: false,
            holiday: None,
        };
        let html = render(move || {
            view! {
                <DaySection row=row.clone() today=day() open=RwSignal::new(OpenDay::default())/>
            }
        });

        assert!(html.contains(">05h 12m<"), "{html}");
        assert!(html.contains(">En curso<"), "{html}");
        assert!(html.contains(">Marcajes<"), "{html}");
        // Each mark is its own card: time, kind, place and icon.
        assert!(html.contains(">08:03<"), "{html}");
        assert!(html.contains(">Entrada<"), "{html}");
        assert!(html.contains(">Presencial<"), "{html}");
        assert!(html.contains(r#"data-icon="log-in""#), "{html}");
        assert!(html.contains(">12:06<"), "{html}");
        assert!(html.contains(">Pausa<"), "{html}");
        assert!(html.contains(r#"data-icon="pause""#), "{html}");
        // A mark without a place shows none.
        assert_eq!(html.matches(">Presencial<").count(), 1, "{html}");
    }

    #[test]
    fn a_night_row_lists_its_exit_with_the_day_it_fell_on() {
        let next = day().succ_opt().unwrap();
        let row = DayRow {
            date: day(),
            worked_secs: 8 * 3600,
            marks: vec![
                Mark::new(day().and_hms_opt(22, 0, 0).unwrap(), MarkKind::In),
                Mark::new(next.and_hms_opt(6, 0, 0).unwrap(), MarkKind::Out),
            ],
            in_course: false,
            holiday: None,
        };
        let html = render(move || {
            view! {
                <DaySection
                    row=row.clone()
                    today=next
                    open=RwSignal::new(OpenDay(Some(Some(day()))))
                />
            }
        });

        assert!(html.contains(">08h 00m<"), "{html}");
        assert!(html.contains(">22:00<"), "{html}");
        assert!(html.contains(">06:00 (día siguiente)<"), "{html}");
        assert!(!html.contains(">En curso<"), "{html}");
    }

    #[test]
    fn the_row_of_a_run_still_open_since_yesterday_is_in_course() {
        let row = DayRow {
            date: day(),
            worked_secs: 5 * 3600,
            marks: vec![Mark::new(
                day().and_hms_opt(22, 0, 0).unwrap(),
                MarkKind::In,
            )],
            in_course: true,
            holiday: None,
        };
        let html = render(move || {
            view! {
                <DaySection
                    row=row.clone()
                    today=day().succ_opt().unwrap()
                    open=RwSignal::new(OpenDay::default())
                />
            }
        });

        assert!(html.contains(">05h 00m<"), "{html}");
        assert!(html.contains(">En curso<"), "{html}");
    }
}

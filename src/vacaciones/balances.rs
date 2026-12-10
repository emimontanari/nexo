//! "Mis saldos": the section title with "Ver más" and Solicitar, and one
//! 147 px card per leave type of the tenant in a carousel that shows as
//! many whole cards as its width fits (one to five, by container query).
//!
//! The arrows, with their words ("Anteriores", "Siguientes"), show while
//! some card does not fit (S8 of `odd/tasks/licencias-referencia.md`), the
//! one at an end disabled: on the server, while there are more than four;
//! in the browser, measured on the track on mount, scroll and resize.
//! Cards snap to the start; Tab into an off-screen card's info button
//! scrolls it in. "Ver más" lists them all.
//!
//! Every card is a button that opens the type's side panel
//! ([`super::balance_panel`], S7 of `odd/tasks/licencias-referencia.md`);
//! which panel is open is the page's state.

use leptos::html;
use leptos::prelude::*;
use leptos::web_sys;

use super::admin::icons::leave_icon;
use super::balance_panel::BalancePanels;
use super::data::{LeaveBalance, MyBalances};
use super::format::{cap_left_minutes, carried_line, day_word, dmy, period_line, rules};
use super::request::{RequestDrawer, RequestForm};
use super::types_panel::VER_MAS_ID;
use crate::leaves::hours::{hours_text, HoursBank, BANK_CODE, UNIT_HOURS};
use crate::ui::{Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconButton, IconName};

/// Cards taken to fit before the browser measures (the server render).
const CARDS_PER_VIEW: usize = 4;
/// Id of the track the arrows control.
const TRACK_ID: &str = "vacaciones-saldos";
/// Id of the section title.
pub(super) const TITLE_ID: &str = "vac-saldos-title";

/// The title row of "Mis saldos"; `action` goes at its right.
#[component]
pub(super) fn BalancesTitle(#[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <div class="mt-6 flex min-h-10 flex-wrap items-center justify-between gap-4">
            <h2 id=TITLE_ID class="text-2xl font-semibold text-ink">"Mis saldos"</h2>
            {children.map(|children| view! {
                <div class="flex shrink-0 items-center gap-4">{children()}</div>
            })}
        </div>
    }
}

/// Title with "Ver más" and Solicitar, the carousel, each card's panel
/// and the request drawer. `panel` holds the code of the open panel and
/// `types_open` whether "Ver más" is (the page's state).
#[component]
pub(super) fn BalancesSection(
    data: MyBalances,
    refresh: RwSignal<i64>,
    panel: RwSignal<Option<String>>,
    types_open: RwSignal<bool>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let form = RequestForm::new();
    // Archived types keep their card but cannot be requested (S3).
    let can_request = data.balances.iter().any(|balance| !balance.archived);
    let drawer = can_request.then(|| {
        let data = data.clone();
        view! { <RequestDrawer open data refresh form/> }
    });
    // A panel's "Solicitar": the drawer on that type, opened once the
    // closing panel gave the focus back to its card (so the drawer gives
    // it back there too).
    let request = Callback::new(move |code: String| {
        form.leave_type.set(code);
        request_animation_frame(move || open.set(true));
    });
    let panels = view! {
        <BalancePanels data=data.clone() panel request=can_request.then_some(request)/>
    };
    view! {
        <BalancesTitle>
            <Button
                variant=ButtonVariant::Outline
                attr:id=VER_MAS_ID
                attr:data-vacaciones="ver-mas"
                attr:aria-haspopup="dialog"
                attr:aria-expanded=move || if types_open.get() { "true" } else { "false" }
                on:click=move |_| types_open.set(true)
            >
                "Ver más"
            </Button>
            <Button
                icon=IconName::Plus
                disabled=!can_request
                attr:data-vacaciones="solicitar"
                attr:aria-haspopup="dialog"
                attr:aria-expanded=move || if open.get() { "true" } else { "false" }
                on:click=move |_| open.set(true)
            >
                "Solicitar"
            </Button>
        </BalancesTitle>
        {if !data.balances.is_empty() {
            view! { <BalanceCarousel data panel/> }.into_any()
        } else {
            view! {
                <div class="mt-6 rounded-card border border-line bg-surface shadow-card">
                    <EmptyState
                        icon=IconName::CalendarDays
                        title="Tu organización todavía no cargó tipos de licencia"
                        description="Cuando los cargue, vas a ver acá el saldo de cada uno."
                    />
                </div>
            }
            .into_any()
        }}
        {panels}
        {drawer}
    }
}

/// Classes of a carousel arrow.
const ARROW: &str = "inline-flex h-8 items-center gap-1 rounded-control border border-line-strong \
    bg-surface px-2.5 text-sm font-semibold text-ink transition-colors hover:bg-surface-muted \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 \
    disabled:cursor-not-allowed disabled:text-ink-subtle disabled:hover:bg-surface";

/// The cards with their prev/next arrows.
#[component]
fn BalanceCarousel(data: MyBalances, panel: RwSignal<Option<String>>) -> impl IntoView {
    let count = data.balances.len();
    let (period, period_end) = (data.period, data.period_end);
    let track = NodeRef::<html::Ul>::new();
    let prev = NodeRef::<html::Button>::new();
    let next = NodeRef::<html::Button>::new();
    let at_start = RwSignal::new(true);
    let at_end = RwSignal::new(count <= CARDS_PER_VIEW);

    // Which arrows apply, from the track's scroll position. An arrow that
    // turns disabled while focused hands the focus to the other one.
    let measure = move || {
        let Some(el) = track.get_untracked() else {
            return;
        };
        let left = el.scroll_left();
        let max = el.scroll_width() - el.client_width();
        let (start, end) = (left <= 2, left >= max - 2);
        at_start.set(start);
        at_end.set(end);
        let active = document().active_element();
        let is_active = |button: Option<web_sys::HtmlButtonElement>| {
            button.is_some_and(|button| {
                let button: &web_sys::Element = &button;
                active.as_ref() == Some(button)
            })
        };
        let focus = |button: Option<web_sys::HtmlButtonElement>| {
            if let Some(button) = button {
                let _ = button.focus();
            }
        };
        if start && !end && is_active(prev.get_untracked()) {
            focus(next.get_untracked());
        } else if end && !start && is_active(next.get_untracked()) {
            focus(prev.get_untracked());
        }
    };
    // Effects only run in the browser: measure once mounted, and again
    // whenever the window resizes (two cards per view below `lg`).
    Effect::new(move |_| {
        if track.get().is_some() {
            measure();
        }
    });
    let resize = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || resize.remove());

    // One card (its width plus the 8 px gap) per press.
    let step = move |direction: i32| {
        if let Some(el) = track.get_untracked() {
            let card = el
                .first_element_child()
                .map(|card| card.client_width())
                .unwrap_or_else(|| el.client_width());
            el.set_scroll_left(el.scroll_left() + direction * (card + 8));
        }
    };

    let label = format!(
        "Saldo por tipo de licencia, {count} {}",
        if count == 1 { "tipo" } else { "tipos" }
    );
    // The "Bolsa de horas" card also shows the bank's latest movements.
    let bank = data.hours_bank;
    let cards = data
        .balances
        .into_iter()
        .map(|balance| {
            let bank = (balance.code == BANK_CODE).then(|| bank.clone()).flatten();
            view! { <BalanceCard balance period period_end bank panel/> }
        })
        .collect_view();
    view! {
        <div data-vacaciones="carrusel" class="@container mt-6">
            <div
                data-carousel="controles"
                hidden=move || at_start.get() && at_end.get()
                class="mb-2 flex justify-end gap-2"
            >
                <button
                    node_ref=prev
                    type="button"
                    data-carousel="prev"
                    aria-controls=TRACK_ID
                    disabled=move || at_start.get()
                    class=ARROW
                    on:click=move |_| step(-1)
                >
                    <Icon name=IconName::ChevronLeft size=16/>
                    <span>"Anteriores"</span>
                </button>
                <button
                    node_ref=next
                    type="button"
                    data-carousel="next"
                    aria-controls=TRACK_ID
                    disabled=move || at_end.get()
                    class=ARROW
                    on:click=move |_| step(1)
                >
                    <span>"Siguientes"</span>
                    <Icon name=IconName::ChevronRight size=16/>
                </button>
            </div>
            <ul
                node_ref=track
                id=TRACK_ID
                data-vacaciones="saldos"
                aria-label=label
                on:scroll=move |_| measure()
                class="flex snap-x snap-mandatory scroll-px-1 gap-2 overflow-x-auto p-1 \
                    [scrollbar-width:none] motion-safe:scroll-smooth [&::-webkit-scrollbar]:hidden"
            >
                {cards}
            </ul>
        </div>
    }
}

/// One leave type: name, info button, and the days left (capped types,
/// with the part carried from the previous period when there is one) or
/// the days used in the period (uncapped ones), after the type's own icon
/// (S4 of `odd/tasks/tipos-licencia.md`), and the period with its last
/// day (S1, S3 of `odd/tasks/vacaciones-periodo-lct.md`). The info
/// button swaps the number for the type's rules.
#[component]
pub(super) fn BalanceCard(
    balance: LeaveBalance,
    period: i32,
    period_end: chrono::NaiveDate,
    /// The person's hours bank, for the "Bolsa de horas" card (S3).
    bank: Option<HoursBank>,
    /// The code of the open side panel (S7), owned by the page.
    panel: RwSignal<Option<String>>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let code = balance.code.clone();
    let expanded = {
        let code = code.clone();
        move || {
            let mine = panel.with(|open| open.as_deref() == Some(code.as_str()));
            if mine {
                "true"
            } else {
                "false"
            }
        }
    };
    let rules_id = format!("vacaciones-reglas-{}", balance.code);
    let rules = rules(&balance, period);
    let carried = (balance.deducts_balance && balance.carried_left_days > 0).then(|| {
        let line = carried_line(balance.carried_left_days, balance.carried_older);
        view! { <p data-saldo="arrastre" class="text-xs text-ink-muted">{line}</p> }
    });
    // An hours type shows its bank (when it has one) or the hours used in
    // the period; a day type keeps the days left or used (S2).
    let (value, unit_word, caption, tone, icon) = if balance.unit == UNIT_HOURS {
        // The bank's balance, or what is left of the type's cap (S4).
        match balance.bank_minutes.or_else(|| cap_left_minutes(&balance)) {
            Some(minutes) => (
                hours_text(minutes),
                "",
                "Disponible",
                "text-brand-700",
                "shrink-0 text-brand-600",
            ),
            None => (
                hours_text(balance.used_minutes),
                "",
                "Utilizado en el período",
                "text-ink",
                "shrink-0 text-ink",
            ),
        }
    } else {
        match balance.remaining_days {
            Some(available) => (
                available.to_string(),
                day_word(available),
                "Disponible",
                "text-brand-700",
                "shrink-0 text-brand-600",
            ),
            None => (
                balance.used_days.to_string(),
                day_word(balance.used_days),
                "Utilizado en el período",
                "text-ink",
                "shrink-0 text-ink",
            ),
        }
    };
    let movements: AnyView = bank
        .as_ref()
        .map(|bank| {
            bank.movements
                .iter()
                .map(|movement| {
                    view! {
                        <li data-saldo="movimiento" class="flex justify-between gap-2">
                            <span>{dmy(movement.on)}</span>
                            <span class="tabular-nums">{hours_text(movement.minutes)}</span>
                            <span class="min-w-0 flex-1 truncate text-right">{movement.reason.clone()}</span>
                        </li>
                    }
                    .into_any()
                })
                .collect::<Vec<AnyView>>()
                .into_any()
        })
        .unwrap_or_else(|| {
            view! { <li class="text-ink-muted">"Todavía no hay movimientos."</li> }.into_any()
        });
    let name = balance.name.clone();
    let glyph = leave_icon(&balance.icon);
    view! {
        <li
            data-balance=balance.code.clone()
            class="relative flex min-h-[147px] min-w-60 shrink-0 basis-full snap-start flex-col \
                rounded-card border border-line bg-surface p-4 shadow-card @lg:basis-[calc((100%-8px)/2)] \
                @3xl:basis-[calc((100%-16px)/3)] @5xl:basis-[calc((100%-24px)/4)] \
                @7xl:basis-[calc((100%-32px)/5)]"
        >
            // The whole card opens its panel; the info button and the rules
            // stay above it.
            <button
                type="button"
                data-saldo="abrir"
                aria-haspopup="dialog"
                aria-expanded=expanded
                aria-label=format!("Ver detalle de {name}")
                class="absolute inset-0 cursor-pointer rounded-card transition-colors \
                    hover:bg-brand-50/40 focus-visible:outline-2 focus-visible:outline-offset-2 \
                    focus-visible:outline-brand-600"
                on:click=move |_| panel.set(Some(code.clone()))
            ></button>
            <div class="flex items-start justify-between gap-2">
                <h3 class="text-base font-semibold text-ink">{name.clone()}</h3>
                <IconButton
                    icon=IconName::Info
                    label=format!("Reglas de {name}")
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    class="relative z-10 -mt-1 -mr-1.5"
                    attr:aria-expanded=move || if open.get() { "true" } else { "false" }
                    attr:aria-controls=rules_id.clone()
                    on:click=move |_| open.update(|open| *open = !*open)
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            open.set(false);
                        }
                    }
                />
            </div>
            <div hidden=move || !open.get() class="relative z-10 mt-2 min-h-0 flex-1 overflow-y-auto text-sm text-ink-muted">
                <p id=rules_id.clone()>{rules}</p>
                <ul data-saldo="movimientos" class="mt-2 flex flex-col gap-1">
                    <li class="font-semibold text-ink">"Últimos movimientos"</li>
                    {movements}
                </ul>
            </div>
            <div hidden=move || open.get() class="mt-auto">
                <p class=format!("flex items-center gap-2 {tone}")>
                    <Icon name=glyph size=24 class=icon/>
                    <b class="text-[1.75rem] leading-8 font-bold tabular-nums">{value}</b>
                    <span class="mt-0.5 text-base font-semibold">{unit_word}</span>
                </p>
                {carried}
                <p class="mt-1 text-sm font-semibold text-ink">{caption}</p>
                <p class="text-xs text-ink-muted">{period_line(period, period_end)}</p>
            </div>
        </li>
    }
}

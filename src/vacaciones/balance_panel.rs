//! The side panel of a balance card (S7 of
//! `odd/tasks/licencias-referencia.md`): clicking a card opens it on the
//! right, titled with the type. Three views share the panel:
//!
//! - "Detalle del saldo": the type, the cycle in force, the time used and,
//!   for a type with a balance, the time left; the hours bank adds its
//!   latest movements, the other types "Ver conformación del saldo".
//! - The composition: the current cycle with what the engine knows and,
//!   when the engine projected the next period, a "Saldo proyectado" tab.
//! - "Descripción de la política": RR.HH.'s text, plain and escaped.
//!
//! The footer always offers "Solicitar" (closes the panel and opens the
//! request drawer on that type) and, when the type has a text,
//! "Descripción de la política". Which panel is open is the page's state.

use chrono::NaiveDate;
use leptos::prelude::*;

use super::data::{LeaveBalance, MyBalances};
use super::format::{cap_left_minutes, days};
use crate::leaves::hours::{hours_text, HoursBank, BANK_CODE, UNIT_HOURS};
use crate::leaves::LeaveSummary;
use crate::ui::{Button, ButtonVariant, Drawer, DrawerFooter, Icon, IconName};
use crate::ui::{StatusPill, StatusTone};

/// Which view of the panel is on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanelView {
    #[default]
    Detail,
    Composition,
    Policy,
}

/// "1/10/2026".
fn day(date: NaiveDate) -> String {
    date.format("%-d/%-m/%Y").to_string()
}

/// "1/10/2026 – 30/9/2027"; "hasta el 30/9/2027" without the first day.
fn cycle(start: Option<NaiveDate>, end: NaiveDate) -> String {
    match start {
        Some(start) => format!("{} – {}", day(start), day(end)),
        None => format!("hasta el {}", day(end)),
    }
}

/// Id of the panel (dialog) of type `code`.
fn panel_id(code: &str) -> String {
    format!("saldo-panel-{code}")
}

/// One row of a details list.
fn row(term: &'static str, value: String) -> impl IntoView {
    view! {
        <div class="flex justify-between gap-4 py-2">
            <dt class="text-sm text-ink-muted">{term}</dt>
            <dd class="text-sm font-semibold text-ink tabular-nums">{value}</dd>
        </div>
    }
}

/// The class of a details list.
const LIST: &str = "divide-y divide-line";

/// Moves the focus to the element `id` once the new view is drawn.
pub(super) fn focus_later(id: String) {
    request_animation_frame(move || {
        if let Some(element) = document().get_element_by_id(&id) {
            if let Ok(element) =
                leptos::wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::HtmlElement>(element)
            {
                let _ = element.focus();
            }
        }
    });
}

/// The time used in the cycle, in the type's unit.
pub(super) fn used(balance: &LeaveBalance) -> String {
    if balance.unit == UNIT_HOURS {
        hours_text(balance.used_minutes)
    } else {
        days(balance.used_days)
    }
}

/// The time left, only for a type with a balance (the vacation one, the
/// bank or its own cap).
pub(super) fn available(balance: &LeaveBalance) -> Option<String> {
    if balance.unit == UNIT_HOURS {
        balance
            .bank_minutes
            .or_else(|| cap_left_minutes(balance))
            .map(hours_text)
    } else {
        balance.remaining_days.map(days)
    }
}

/// "Detalle del saldo", with the bank's movements or the link to the
/// composition.
fn detail(
    balance: &LeaveBalance,
    start: Option<NaiveDate>,
    end: NaiveDate,
    bank: Option<&HoursBank>,
    show: Callback<PanelView>,
    id: &str,
) -> AnyView {
    let more = if balance.code == BANK_CODE {
        let movements = bank.map(|bank| bank.movements.clone()).unwrap_or_default();
        let items = if movements.is_empty() {
            view! { <li class="text-ink-muted">"Todavía no hay movimientos."</li> }.into_any()
        } else {
            movements
                .into_iter()
                .map(|movement| {
                    view! {
                        <li data-saldo="movimiento" class="flex justify-between gap-2">
                            <span>{day(movement.on)}</span>
                            <span class="tabular-nums">{hours_text(movement.minutes)}</span>
                            <span class="min-w-0 flex-1 truncate text-right">{movement.reason}</span>
                        </li>
                    }
                })
                .collect_view()
                .into_any()
        };
        view! {
            <section class="rounded-card border border-line p-4">
                <h3 class="text-base font-semibold text-ink">"Últimos movimientos"</h3>
                <ul data-panel="movimientos" class="mt-2 flex flex-col gap-1 text-sm text-ink">
                    {items}
                </ul>
            </section>
        }
        .into_any()
    } else {
        view! {
            <Button
                variant=ButtonVariant::Text
                class="self-start"
                attr:id=format!("{id}-conformacion")
                on:click=move |_| show.run(PanelView::Composition)
            >
                "Ver conformación del saldo"
                <Icon name=IconName::ChevronRight size=16/>
            </Button>
        }
        .into_any()
    };
    view! {
        <section class="rounded-card border border-line p-4" aria-labelledby=format!("{id}-detalle")>
            <h3 id=format!("{id}-detalle") class="text-base font-semibold text-ink">
                "Detalle del saldo"
            </h3>
            <dl class=format!("mt-2 {LIST}")>
                {row("Tipo de solicitud", balance.name.clone())}
                {row("Ciclo actual", cycle(start, end))}
                {row("Tiempo utilizado", used(balance))}
                {available(balance).map(|left| row("Tiempo disponible", left))}
            </dl>
        </section>
        {more}
    }
    .into_any()
}

/// The back arrow and the heading of a second view.
fn back(id: &str, title: &'static str, show: Callback<PanelView>) -> impl IntoView {
    view! {
        <div class="flex items-center gap-2">
            <Button
                variant=ButtonVariant::Text
                attr:id=format!("{id}-volver")
                on:click=move |_| show.run(PanelView::Detail)
            >
                <Icon name=IconName::ArrowLeft size=16/>
                "Volver"
            </Button>
            <h3 class="text-base font-semibold text-ink">{title}</h3>
        </div>
    }
}

/// "Descripción de la política": the text as RR.HH. wrote it (escaped,
/// line breaks kept).
fn policy(id: &str, text: String, show: Callback<PanelView>) -> AnyView {
    view! {
        {back(id, "Descripción de la política", show)}
        <p data-panel="politica" class="whitespace-pre-line text-sm text-ink">{text}</p>
    }
    .into_any()
}

/// The parts of a type's own cap (S4): the cap, what is pending, what is
/// left, and "Consumidos: N de M" with the type's own numbers.
fn cap_parts(balance: &LeaveBalance, cap: i64) -> AnyView {
    let hours = balance.unit == UNIT_HOURS;
    let (amount, used, pending, show): (i64, i64, i64, fn(i64) -> String) = if hours {
        (
            cap * 60,
            balance.used_minutes,
            balance.pending_minutes,
            hours_text,
        )
    } else {
        (cap, balance.used_days, balance.pending_days, days)
    };
    let left = (amount - used - pending).max(0);
    let consumed = if hours {
        format!("Consumidos: {} de {}", show(used), show(amount))
    } else {
        format!("Consumidos: {used} de {}", show(amount))
    };
    view! {
        <dl class=LIST>
            {row("Tope del ciclo", show(amount))}
            {(pending > 0).then(|| row("En solicitudes pendientes", show(pending)))}
            {row("Saldo final", show(left))}
        </dl>
        <p class="text-sm font-semibold text-ink">{consumed}</p>
    }
    .into_any()
}

/// The current cycle: for a type with a balance its parts and "Consumidos:
/// N de M días"; otherwise what was used.
fn current(balance: &LeaveBalance, start: Option<NaiveDate>, end: NaiveDate) -> AnyView {
    let parts = match (balance.unit == UNIT_HOURS, balance.remaining_days) {
        _ if balance.cap.is_some() => cap_parts(balance, balance.cap.unwrap_or_default()),
        (false, Some(left)) => {
            let consumed = balance.total_days - left;
            let pending = (balance.pending_days > 0)
                .then(|| row("En solicitudes pendientes", days(balance.pending_days)));
            view! {
                <dl class=LIST>
                    {row("Saldo inicial", days(balance.base_days))}
                    {row("Días de ciclos anteriores", days(balance.carried_days))}
                    {pending}
                    {row("Saldo final", days(left))}
                </dl>
                <p class="text-sm font-semibold text-ink">
                    {format!("Consumidos: {consumed} de {}", days(balance.total_days))}
                </p>
            }
            .into_any()
        }
        _ => view! {
            <p class="text-sm font-semibold text-ink">{format!("Consumidos: {}", used(balance))}</p>
        }
        .into_any(),
    };
    view! {
        <dl class=LIST>
            <div class="flex items-center justify-between gap-4 py-2">
                <dt class="text-sm text-ink-muted">"Ciclo"</dt>
                <dd class="text-sm font-semibold text-ink tabular-nums">{cycle(start, end)}</dd>
            </div>
        </dl>
        <p><StatusPill tone=StatusTone::Success>"Activo"</StatusPill></p>
        {parts}
    }
    .into_any()
}

/// The next cycle as the engine projected it, from the day after `end`.
fn projection(next: &LeaveSummary, end: NaiveDate) -> AnyView {
    view! {
        <dl class=LIST>
            {row("Próximo ciclo", cycle(end.succ_opt(), next.period_end))}
            {row("Disponible proyectado", days(next.remaining_days))}
            {row("Acreditación", days(next.base_days))}
            {row("Remanente esperado", days(next.carried_days))}
            {row("Tiempo solicitado", days(next.used_days))}
            {(next.pending_days > 0).then(|| row("Pendiente de aprobación", days(next.pending_days)))}
        </dl>
    }
    .into_any()
}

/// The composition view; the tabs only when there is a projection.
fn composition(
    id: &str,
    balance: &LeaveBalance,
    (start, end): (Option<NaiveDate>, NaiveDate),
    next: Option<&LeaveSummary>,
    projected_tab: RwSignal<bool>,
    show: Callback<PanelView>,
) -> AnyView {
    let now = current(balance, start, end);
    let body = match next {
        None => view! { <div class="flex flex-col gap-3">{now}</div> }.into_any(),
        Some(next) => {
            let ahead = projection(next, end);
            let tab = move |key: &'static str, label: &'static str, projected: bool| {
                view! {
                    <button
                        type="button"
                        role="tab"
                        id=format!("{id}-tab-{key}")
                        aria-controls=format!("{id}-{key}")
                        aria-selected=move || (projected_tab.get() == projected).to_string()
                        class="border-b-2 px-3 py-2 text-sm font-semibold aria-selected:border-brand-600 \
                            aria-selected:text-brand-700 border-transparent text-ink-muted \
                            focus-visible:outline-2 focus-visible:outline-brand-600"
                        on:click=move |_| projected_tab.set(projected)
                    >
                        {label}
                    </button>
                }
            };
            let id = id.to_owned();
            view! {
                <div role="tablist" aria-label="Conformación del saldo" class="flex gap-2 border-b border-line">
                    {tab("actual", "Saldo actual", false)}
                    {tab("proyectado", "Saldo proyectado", true)}
                </div>
                <div
                    role="tabpanel"
                    id=format!("{id}-actual")
                    aria-labelledby=format!("{id}-tab-actual")
                    hidden=move || projected_tab.get()
                    class="flex flex-col gap-3"
                >
                    {now}
                </div>
                <div
                    role="tabpanel"
                    id=format!("{id}-proyectado")
                    aria-labelledby=format!("{id}-tab-proyectado")
                    hidden=move || !projected_tab.get()
                    class="flex flex-col gap-3"
                >
                    {ahead}
                </div>
            }
            .into_any()
        }
    };
    view! {
        {back(id, "Conformación del saldo", show)}
        {body}
    }
    .into_any()
}

/// The panel of one type: open while the page's `panel` holds its code.
#[component]
pub(super) fn BalancePanel(
    balance: LeaveBalance,
    /// The cycle in force (its first day may be unknown).
    period_start: Option<NaiveDate>,
    period_end: NaiveDate,
    /// The engine's next period (vacation-like types only).
    projected: Option<LeaveSummary>,
    /// The person's hours bank (the "Bolsa de horas" type).
    bank: Option<HoursBank>,
    /// The code of the open panel, owned by the page.
    panel: RwSignal<Option<String>>,
    /// Opens the request drawer on a type; `None` when this one cannot be
    /// requested (archived), so "Solicitar" is disabled.
    on_request: Option<Callback<String>>,
    /// The view it opens on.
    #[prop(optional)]
    initial: PanelView,
) -> impl IntoView {
    let id = panel_id(&balance.code);
    let code = balance.code.clone();
    let open = Signal::derive({
        let code = code.clone();
        move || panel.with(|open| open.as_deref() == Some(code.as_str()))
    });
    let view_on = RwSignal::new(initial);
    let projected_tab = RwSignal::new(false);
    // A projection only for a day type with the vacation balance (the
    // engine's), never for one with its own cap.
    let next = projected.filter(|_| {
        balance.unit != UNIT_HOURS && balance.remaining_days.is_some() && balance.cap.is_none()
    });
    let text = balance
        .policy_description
        .clone()
        .filter(|text| !text.trim().is_empty());
    let has_text = text.is_some();
    let title = balance.name.clone();
    let data = StoredValue::new((balance, bank, next, text));
    let show = {
        let id = id.clone();
        Callback::new(move |next: PanelView| {
            let from = view_on.get_untracked();
            view_on.set(next);
            // The focus follows: to the back arrow, or back to the control
            // that opened the view.
            let target = match (next, from) {
                (PanelView::Detail, PanelView::Policy) => format!("{id}-politica"),
                (PanelView::Detail, _) => format!("{id}-conformacion"),
                _ => format!("{id}-volver"),
            };
            focus_later(target);
        })
    };
    let close = Callback::new(move |()| {
        panel.set(None);
        view_on.set(PanelView::Detail);
        projected_tab.set(false);
    });
    let body = {
        let id = id.clone();
        move || {
            data.with_value(|(balance, bank, next, text)| match view_on.get() {
                PanelView::Detail => {
                    detail(balance, period_start, period_end, bank.as_ref(), show, &id)
                }
                PanelView::Composition => composition(
                    &id,
                    balance,
                    (period_start, period_end),
                    next.as_ref(),
                    projected_tab,
                    show,
                ),
                PanelView::Policy => policy(&id, text.clone().unwrap_or_default(), show),
            })
        }
    };
    let request = move |_| {
        if let Some(on_request) = on_request {
            close.run(());
            on_request.run(code.clone());
        }
    };
    let footer = {
        let id = id.clone();
        move || {
            let policy_button = (has_text && view_on.get() != PanelView::Policy).then(|| {
                view! {
                    <Button
                        variant=ButtonVariant::Outline
                        attr:id=format!("{id}-politica")
                        on:click=move |_| show.run(PanelView::Policy)
                    >
                        "Descripción de la política"
                    </Button>
                }
            });
            let request = request.clone();
            view! {
                <div class="flex flex-wrap justify-end gap-2">
                    {policy_button}
                    <Button disabled=on_request.is_none() on:click=request>"Solicitar"</Button>
                </div>
            }
        }
    };
    view! {
        <Drawer open on_close=close title=title id=id>
            {body.clone()}
            <DrawerFooter slot>{footer.clone()}</DrawerFooter>
        </Drawer>
    }
}

/// One panel per card of `data`. `request` opens the request drawer on a
/// type (`None` when nothing can be requested); archived types cannot.
#[component]
pub(super) fn BalancePanels(
    data: MyBalances,
    panel: RwSignal<Option<String>>,
    request: Option<Callback<String>>,
) -> impl IntoView {
    let MyBalances {
        balances,
        period_start,
        period_end,
        projected,
        hours_bank,
        ..
    } = data;
    balances
        .into_iter()
        .map(|balance| {
            let bank = (balance.code == BANK_CODE)
                .then(|| hours_bank.clone())
                .flatten();
            let on_request = request.filter(|_| !balance.archived);
            view! {
                <BalancePanel
                    balance
                    period_start
                    period_end
                    projected=projected.clone()
                    bank
                    panel
                    on_request
                />
            }
        })
        .collect_view()
}

//! "Saldo" (S2): the carry-over and first-year rules. Each says what rules
//! today and, when a saved change differs, from which period the new
//! value rules; the form edits the values of the next period, and a
//! pending change can be cancelled (back to today's values).

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::page::{outcome, SectionState};
use super::server::save_balance_policy;
use super::types::BalanceValues;
use crate::leaves::policy::{CarryOver, FirstYear};
use crate::leaves::rules::Choice;
use crate::ui::{Button, ButtonType, ButtonVariant, Card, SelectField, SelectOption};

/// Every value of `T` as select options.
pub(super) fn options<T: Choice>() -> Vec<SelectOption> {
    T::ALL
        .iter()
        .map(|value| SelectOption::new(value.code(), value.label()))
        .collect()
}

/// The Spanish name of a stored code (the code itself if unknown).
pub(super) fn label_of<T: Choice>(code: &str) -> String {
    T::parse(code).map_or_else(|| code.to_owned(), |value| value.label().to_owned())
}

/// "Hoy rige: X." and, when `pending` differs, "Desde el período N: Y.".
fn in_force(now: String, pending: Option<String>, from: i32) -> impl IntoView {
    view! {
        <p data-politicas="rige" class="text-sm text-ink">
            <span class="font-medium">"Hoy rige: "</span>
            {format!("{now}.")}
        </p>
        {pending.map(|value| view! {
            <p data-politicas="pendiente" class="text-sm text-warning-fg">
                <span class="font-medium">{format!("Desde el período {from}: ")}</span>
                {format!("{value}.")}
            </p>
        })}
    }
}

#[component]
pub fn BalanceCard(
    current_period: i32,
    now: BalanceValues,
    pending: Option<BalanceValues>,
    state: SectionState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let from = current_period + 1;
    let next = pending.clone().unwrap_or_else(|| now.clone());
    let carry = RwSignal::new(next.carry_over.clone());
    let first = RwSignal::new(next.first_year.clone());
    let unchanged = {
        let next = next.clone();
        move || carry.with(|c| *c == next.carry_over) && first.with(|f| *f == next.first_year)
    };
    let blocked = Signal::derive(move || unchanged() || state.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if blocked.get_untracked() {
            return;
        }
        let (carry, first) = (carry.get_untracked(), first.get_untracked());
        state.save(refresh, move || save_balance_policy(carry, first));
    };
    let cancel = pending.is_some().then(|| {
        let now = now.clone();
        view! {
            <Button
                variant=ButtonVariant::Text
                disabled=state.busy
                attr:data-politicas="cancelar-pendiente"
                on:click=move |_| {
                    let now = now.clone();
                    state.save(refresh, move || save_balance_policy(now.carry_over, now.first_year));
                }
            >
                "Cancelar el cambio pendiente"
            </Button>
        }
    });
    let differs = |pick: fn(&BalanceValues) -> &String| {
        pending
            .as_ref()
            .filter(|p| pick(p) != pick(&now))
            .map(|p| pick(p).clone())
    };
    let carry_pending = differs(|v| &v.carry_over).map(|c| label_of::<CarryOver>(&c));
    let first_pending = differs(|v| &v.first_year).map(|f| label_of::<FirstYear>(&f));
    view! {
        <section data-politicas="saldo" aria-labelledby="politicas-saldo">
            <Card>
                <h3 id="politicas-saldo" class="text-lg font-semibold text-ink">"Saldo"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    {format!(
                        "Estas reglas cambian saldos: un cambio rige desde el próximo período ({from}). \
                         El período en curso ({current_period}) y los anteriores se siguen calculando \
                         con la regla que tenían al empezar."
                    )}
                </p>
                <form on:submit=on_submit class="mt-4 flex flex-col gap-5">
                    <div class="flex flex-col gap-2">
                        <h4 class="font-medium text-ink">"Arrastre de días"</h4>
                        <p class="text-sm text-ink-muted">
                            "Qué pasa con los días de vacaciones que alguien no usó cuando termina un período."
                        </p>
                        {in_force(label_of::<CarryOver>(&now.carry_over), carry_pending, from)}
                        <SelectField
                            label=format!("Arrastre desde el período {from}")
                            value=carry
                            options={options::<CarryOver>()}
                            id="politicas-arrastre"
                        />
                    </div>
                    <div class="flex flex-col gap-2">
                        <h4 class="font-medium text-ink">"Primer año"</h4>
                        <p class="text-sm text-ink-muted">
                            "Cuántos días tiene quien entró durante el año. La ley da 1 día cada 20 \
                             trabajados a quien trabajó menos de la mitad del año."
                        </p>
                        {in_force(label_of::<FirstYear>(&now.first_year), first_pending, from)}
                        <SelectField
                            label=format!("Primer año desde el período {from}")
                            value=first
                            options={options::<FirstYear>()}
                            id="politicas-primer-anio"
                        />
                    </div>
                    <div aria-live="polite" class="empty:hidden">{outcome(state, &[])}</div>
                    <div class="flex flex-wrap items-center gap-3">
                        <Button kind=ButtonType::Submit disabled=blocked>
                            {move || if state.busy.get() { "Guardando…" } else { "Guardar cambios" }}
                        </Button>
                        {cancel}
                    </div>
                </form>
            </Card>
        </section>
    }
}

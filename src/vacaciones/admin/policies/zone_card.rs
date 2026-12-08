//! "Zona horaria" (S4): the company's zone, from the ones Postgres knows
//! under a world region (its own first). It rules at once: the day it is
//! for requests, balances and warnings is counted in it.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::page::{outcome, SectionState};
use super::server::save_time_zone;
use super::types::ZONE_INVALID;
use crate::ui::{Button, ButtonType, Card, SelectField, SelectOption};

#[component]
pub fn ZoneCard(
    time_zone: String,
    zones: Vec<String>,
    state: SectionState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let zone = RwSignal::new(time_zone.clone());
    let blocked = Signal::derive(move || zone.with(|z| *z == time_zone) || state.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if blocked.get_untracked() {
            return;
        }
        let zone = zone.get_untracked();
        state.save(refresh, move || save_time_zone(zone));
    };
    let options = zones
        .into_iter()
        .map(|name| SelectOption::new(name.clone(), name.replace('_', " ")))
        .collect::<Vec<_>>();
    let error = Signal::derive(move || state.error.get().filter(|e| e == ZONE_INVALID));
    view! {
        <section data-politicas="zona" aria-labelledby="politicas-zona">
            <Card>
                <h3 id="politicas-zona" class="text-lg font-semibold text-ink">"Zona horaria"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Con esta zona se calcula qué día es hoy para tu empresa: la anticipación de las \
                     solicitudes, el período en curso y las fechas que se muestran. Rige de inmediato."
                </p>
                <form on:submit=on_submit class="mt-4 flex flex-col gap-4">
                    <SelectField
                        label="Zona horaria de la empresa"
                        value=zone
                        options=options
                        error=error
                        id="politicas-zona-campo"
                    />
                    <div aria-live="polite" class="empty:hidden">{outcome(state, &[ZONE_INVALID])}</div>
                    <div>
                        <Button kind=ButtonType::Submit disabled=blocked>
                            {move || if state.busy.get() { "Guardando…" } else { "Guardar cambios" }}
                        </Button>
                    </div>
                </form>
            </Card>
        </section>
    }
}

//! "Zona horaria" (S4): the company's zone, shown here and changed in the
//! organization's settings (`/admin/ajustes`), the one place that edits
//! it: besides the day it is for requests, balances and warnings, it rules
//! the attendance clock and the shifts.

use leptos::prelude::*;

use crate::ui::{Button, ButtonVariant, Card};

#[component]
pub fn ZoneCard(time_zone: String) -> impl IntoView {
    view! {
        <section data-politicas="zona" aria-labelledby="politicas-zona">
            <Card>
                <h3 id="politicas-zona" class="text-lg font-semibold text-ink">"Zona horaria"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Tu empresa usa la zona "
                    <b class="font-semibold text-ink">{time_zone.replace('_', " ")}</b>
                    ". Con ella se calcula qué día es hoy para tu empresa: la anticipación de las \
                     solicitudes, el período en curso y las fechas que se muestran. También rige la \
                     asistencia y los turnos, por eso se cambia en Ajustes."
                </p>
                <div class="mt-4">
                    <Button variant=ButtonVariant::Outline href=crate::settings::PAGE_HREF>
                        "Cambiar en Ajustes"
                    </Button>
                </div>
            </Card>
        </section>
    }
}

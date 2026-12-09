//! "Bolsa de horas" (S3 of `odd/tasks/licencias-referencia.md`): the
//! company's switch, the form RR.HH. loads extra hours with and the latest
//! movements. The switch saves as it changes; the form checks its values
//! against the same rules as the server, which has the last word.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::approvers::TargetOption;
use super::page::{outcome, SectionState};
use super::server::{add_hours_extra, save_hours_bank};
use crate::leaves::hours::{
    hours_text, normalize_reason, parse_extra_minutes, CompanyHoursMovement, EXTRA_INVALID,
    PERSON_UNKNOWN, REASON_REQUIRED, REASON_TOO_LONG,
};
use crate::ui::{Button, ButtonType, Card, SelectField, SelectOption, TextField, Toggle};
use crate::vacaciones::format::dmy;

/// The values of the extra-hours form.
#[derive(Clone, Copy)]
pub(super) struct Form {
    person: RwSignal<String>,
    hours: RwSignal<String>,
    reason: RwSignal<String>,
}

impl Form {
    fn new() -> Self {
        Self {
            person: RwSignal::new(String::new()),
            hours: RwSignal::new(String::new()),
            reason: RwSignal::new(String::new()),
        }
    }
}

/// The errors shown next to their field.
const INLINE: &[&str] = &[
    EXTRA_INVALID,
    REASON_REQUIRED,
    REASON_TOO_LONG,
    PERSON_UNKNOWN,
];

#[component]
pub(super) fn HoursCard(
    enabled: bool,
    movements: Vec<CompanyHoursMovement>,
    people: Vec<TargetOption>,
    state: SectionState,
    refresh: RwSignal<i64>,
    /// The form's fields (fresh and empty when absent).
    #[prop(optional)]
    form: Option<Form>,
) -> impl IntoView {
    let form = form.unwrap_or_else(Form::new);
    let switch = RwSignal::new(enabled);
    let initial = StoredValue::new(enabled);
    let armed = RwSignal::new(false);
    // The switch saves its own change (an effect runs in the browser only).
    Effect::new(move |_| {
        let value = switch.get();
        if !armed.get_untracked() {
            armed.set(true);
            return;
        }
        if value == initial.get_value() {
            return;
        }
        state.save(refresh, move || save_hours_bank(value));
    });
    let options: Vec<SelectOption> = people
        .iter()
        .map(|person| SelectOption::new(person.id.to_string(), person.name.clone()))
        .collect();
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if state.busy.get_untracked() {
            return;
        }
        let (person, hours, reason) = (
            form.person.get_untracked(),
            form.hours.get_untracked(),
            form.reason.get_untracked(),
        );
        if person.trim().is_empty() {
            state.refuse(PERSON_UNKNOWN);
        } else if let Err(message) = parse_extra_minutes(&hours) {
            state.refuse(message);
        } else if let Err(message) = normalize_reason(&reason) {
            state.refuse(message);
        } else {
            state.save(refresh, move || add_hours_extra(person, hours, reason));
        }
    };
    let hours_error =
        Signal::derive(move || state.error.get().filter(|e| e.as_str() == EXTRA_INVALID));
    let reason_error = Signal::derive(move || {
        state
            .error
            .get()
            .filter(|e| e.as_str() == REASON_REQUIRED || e.as_str() == REASON_TOO_LONG)
    });
    let rows = movements
        .into_iter()
        .map(|movement| {
            view! {
                <li
                    data-horas="movimiento"
                    class="flex flex-wrap items-baseline justify-between gap-2 border-b border-line py-2 last:border-0"
                >
                    <span class="tabular-nums text-ink-muted">{dmy(movement.on)}</span>
                    <span class="min-w-0 flex-1 font-medium text-ink">{movement.person.clone()}</span>
                    <span class="tabular-nums font-semibold text-ink">
                        {hours_text(movement.minutes)}
                    </span>
                    <span class="min-w-0 basis-full text-sm text-ink-muted sm:basis-auto sm:flex-1 sm:text-right">
                        {movement.reason.clone()}
                    </span>
                </li>
            }
        })
        .collect_view();
    let body = view! {
            <div hidden=move || !switch.get() class="mt-4 flex flex-col gap-4">
                <form data-horas="form" on:submit=on_submit class="flex flex-col gap-3">
                    <SelectField
                        label="¿Para quién son las horas extra?"
                        value=form.person
                        options=options.clone()
                        placeholder="Elegí una persona"
                        required=true
                        id="politicas-horas-persona"
                    />
                    <TextField
                        label="Horas"
                        value=form.hours
                        placeholder="Por ejemplo: 1,5"
                        help="Horas a favor de la persona, con hasta un decimal."
                        error=hours_error
                        required=true
                        id="politicas-horas-cantidad"
                    />
                    <TextField
                        label="Motivo"
                        value=form.reason
                        placeholder="Por ejemplo: horas extra de diciembre"
                        max_length=crate::leaves::hours::REASON_MAX
                        error=reason_error
                        required=true
                        id="politicas-horas-motivo"
                    />
                    <div aria-live="polite" class="empty:hidden">{outcome(state, INLINE)}</div>
                    <div>
                        <Button kind=ButtonType::Submit disabled=Signal::derive(move || state.busy.get())>
                            {move || if state.busy.get() { "Cargando…" } else { "Cargar horas" }}
                        </Button>
                    </div>
                </form>
                <div data-horas="movimientos">
                    <h4 class="text-sm font-semibold text-ink">"Últimos movimientos"</h4>
                    <ul class="mt-1 flex flex-col">{rows}</ul>
                </div>
            </div>
    };
    view! {
        <section data-politicas="bolsa-horas" aria-labelledby="politicas-bolsa-horas">
            <Card>
                <h3 id="politicas-bolsa-horas" class="text-lg font-semibold text-ink">
                    "Bolsa de horas"
                </h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Con la bolsa activada, las personas pueden pedir horas del tipo \
                     \"Bolsa de horas\" y las horas extra que cargues acá se suman a su saldo. \
                     Apagada, el tipo no se ofrece ni se muestra."
                </p>
                <div class="mt-4">
                    <Toggle
                        label="Activar la bolsa de horas"
                        checked=switch
                        description="El saldo de cada persona es en horas y arranca en 0."
                        id="politicas-bolsa-horas-switch"
                    />
                </div>
                {body}
            </Card>
        </section>
    }
}

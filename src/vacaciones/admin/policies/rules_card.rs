//! "Reglas al pedir" (S3): each rule with its level ("No aplica", "Avisa",
//! "Impide pedir") and its numbers; the window as two day-and-month
//! pairs. They rule at once. The form checks the numbers before asking
//! the server, which checks them again; a field's problem shows under it.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::balance_card::options;
use super::page::{outcome, SectionState};
use super::server::save_request_rules;
use super::types::{
    RequestRulesInput, MIN_STRETCH_HELP, MIN_STRETCH_INVALID, NOTICE_HELP, NOTICE_INVALID,
    WINDOW_INVALID,
};
use crate::leaves::rules::RuleLevel;
use crate::ui::form::InputKind;
use crate::ui::{Button, ButtonType, Card, SelectField, SelectOption, TextField};

const MONTHS: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

fn months() -> Vec<SelectOption> {
    (1..=12)
        .zip(MONTHS)
        .map(|(n, name)| SelectOption::new(n.to_string(), name))
        .collect()
}

/// Which end of the window a day-and-month pair edits.
#[derive(Clone, Copy)]
enum WindowSide {
    From,
    To,
}

impl WindowSide {
    /// "desde" / "hasta", as the month's label says it.
    fn word(self) -> &'static str {
        match self {
            WindowSide::From => "desde",
            WindowSide::To => "hasta",
        }
    }

    fn day_label(self) -> &'static str {
        match self {
            WindowSide::From => "Desde el día",
            WindowSide::To => "Hasta el día",
        }
    }

    fn day_id(self) -> &'static str {
        match self {
            WindowSide::From => "politicas-ventana-desde-dia",
            WindowSide::To => "politicas-ventana-hasta-dia",
        }
    }

    fn month_id(self) -> &'static str {
        match self {
            WindowSide::From => "politicas-ventana-desde-mes",
            WindowSide::To => "politicas-ventana-hasta-mes",
        }
    }
}

/// The form's fields, one signal each.
#[derive(Clone, Copy)]
struct Fields {
    monday: RwSignal<String>,
    min_stretch: RwSignal<String>,
    min_stretch_days: RwSignal<String>,
    window: RwSignal<String>,
    window_from_day: RwSignal<String>,
    window_from_month: RwSignal<String>,
    window_to_day: RwSignal<String>,
    window_to_month: RwSignal<String>,
    notice: RwSignal<String>,
    notice_days: RwSignal<String>,
}

impl Fields {
    fn new(rules: RequestRulesInput) -> Self {
        Self {
            monday: RwSignal::new(rules.monday),
            min_stretch: RwSignal::new(rules.min_stretch),
            min_stretch_days: RwSignal::new(rules.min_stretch_days),
            window: RwSignal::new(rules.window),
            window_from_day: RwSignal::new(rules.window_from_day),
            window_from_month: RwSignal::new(rules.window_from_month),
            window_to_day: RwSignal::new(rules.window_to_day),
            window_to_month: RwSignal::new(rules.window_to_month),
            notice: RwSignal::new(rules.notice),
            notice_days: RwSignal::new(rules.notice_days),
        }
    }

    fn input(self) -> RequestRulesInput {
        RequestRulesInput {
            monday: self.monday.get(),
            min_stretch: self.min_stretch.get(),
            min_stretch_days: self.min_stretch_days.get(),
            window: self.window.get(),
            window_from_day: self.window_from_day.get(),
            window_from_month: self.window_from_month.get(),
            window_to_day: self.window_to_day.get(),
            window_to_month: self.window_to_month.get(),
            notice: self.notice.get(),
            notice_days: self.notice_days.get(),
        }
    }
}

/// One rule: its name, what it means and its controls.
fn rule(
    key: &'static str,
    title: &'static str,
    help: &'static str,
    controls: AnyView,
) -> impl IntoView {
    view! {
        <fieldset data-regla=key class="flex flex-col gap-3 border-t border-line pt-4 first:border-t-0 first:pt-0">
            <legend class="sr-only">{title}</legend>
            <h4 class="font-medium text-ink" aria-hidden="true">{title}</h4>
            <p class="-mt-2 text-sm text-ink-muted">{help}</p>
            <div class="grid gap-3 sm:grid-cols-2">{controls}</div>
        </fieldset>
    }
}

/// The level select of rule `key`.
fn level(key: &'static str, title: &'static str, value: RwSignal<String>) -> impl IntoView {
    view! {
        <SelectField
            label=format!("{title}: qué pasa si no se cumple")
            value=value
            options={options::<RuleLevel>()}
            id=format!("politicas-{key}-nivel")
        />
    }
}

/// The error of the field `message` is about, while it is the one shown.
fn field_error(state: SectionState, message: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || state.error.get().filter(|e| e == message))
}

#[component]
pub fn RulesCard(
    rules: RequestRulesInput,
    state: SectionState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let saved = rules.clone();
    let fields = Fields::new(rules);
    let unchanged = move || fields.input() == saved;
    let blocked = Signal::derive(move || unchanged() || state.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if blocked.get_untracked() {
            return;
        }
        let input = fields.input();
        match input.parse() {
            Err(message) => state.refuse(message),
            Ok(_) => state.save(refresh, move || save_request_rules(input)),
        }
    };
    let number = |label: &'static str, id: &'static str, value, help: &'static str, error| {
        view! {
            <TextField label=label value=value kind=InputKind::Number id=id help=help error=error/>
        }
    };
    let day_month = |side: WindowSide, day, month| {
        view! {
            <div class="grid grid-cols-[6rem_1fr] gap-2 sm:col-span-2">
                {number(
                    side.day_label(),
                    side.day_id(),
                    day,
                    "Día",
                    field_error(state, WINDOW_INVALID),
                )}
                <SelectField
                    label=format!("Mes ({})", side.word())
                    value=month
                    options=months()
                    id=side.month_id()
                />
            </div>
        }
    };
    // The check is strictly the weekday: holidays do not move it (out of
    // scope for this rule in the spec).
    let monday = rule(
        "lunes",
        "Empezar un lunes",
        "Las vacaciones empiezan un lunes: si el primer día pedido es otro día de la \
         semana, se aplica la regla, aunque ese lunes sea feriado.",
        level("lunes", "Empezar un lunes", fields.monday).into_any(),
    );
    let stretch = rule(
        "tramo",
        "Tramo mínimo",
        "La menor cantidad de días corridos que se puede pedir de una vez.",
        view! {
            {level("tramo", "Tramo mínimo", fields.min_stretch)}
            {number("Días como mínimo", "politicas-tramo-dias", fields.min_stretch_days, MIN_STRETCH_HELP, field_error(state, MIN_STRETCH_INVALID))}
        }
        .into_any(),
    );
    let window = rule(
        "ventana",
        "Ventana habitual",
        "Las fechas del año en que se toman las vacaciones. La ley dice del 1 de octubre al 30 de abril.",
        view! {
            {level("ventana", "Ventana habitual", fields.window)}
            {day_month(WindowSide::From, fields.window_from_day, fields.window_from_month)}
            {day_month(WindowSide::To, fields.window_to_day, fields.window_to_month)}
        }
        .into_any(),
    );
    let notice = rule(
        "anticipacion",
        "Anticipación mínima",
        "Con cuántos días de anticipación hay que pedir. La ley dice 30 días.",
        view! {
            {level("anticipacion", "Anticipación mínima", fields.notice)}
            {number("Días de anticipación", "politicas-anticipacion-dias", fields.notice_days, NOTICE_HELP, field_error(state, NOTICE_INVALID))}
        }
        .into_any(),
    );
    view! {
        <section data-politicas="reglas" aria-labelledby="politicas-reglas">
            <Card>
                <h3 id="politicas-reglas" class="text-lg font-semibold text-ink">"Reglas al pedir"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Para los tipos de licencia que descuentan saldo. \"Avisa\" muestra un aviso a quien \
                     pide y a quien aprueba; \"Impide pedir\" no deja enviar la solicitud. Los cambios \
                     rigen de inmediato."
                </p>
                <form on:submit=on_submit class="mt-4 flex flex-col gap-4">
                    {monday}
                    {stretch}
                    {window}
                    {notice}
                    <div aria-live="polite" class="empty:hidden">
                        {outcome(state, &[MIN_STRETCH_INVALID, NOTICE_INVALID, WINDOW_INVALID])}
                    </div>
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

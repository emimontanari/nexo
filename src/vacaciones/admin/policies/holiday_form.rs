//! The add / edit form of "Feriados" (S8 of
//! `odd/tasks/politicas-empresa.md`): date, name (up to 80 characters) and
//! kind ("Feriado" or "Día no laborable"). A new one must fall in the year
//! on screen. The form checks the values before asking the server, which
//! checks them again; a field's problem shows under it.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use uuid::Uuid;

use super::holiday_types::{HolidayInput, HOLIDAY_NAME_REQUIRED, HOLIDAY_NAME_TOO_LONG};
use super::page::SectionState;
use super::server::save_holiday;
use crate::leaves::holidays::HolidayKind;
use crate::ui::{
    Button, ButtonType, ButtonVariant, DateField, SelectField, SelectOption, TextField,
};

/// The form's fields and what the card shows.
#[derive(Clone, Copy)]
pub(super) struct Form {
    /// `Some("")`: adding one; `Some(id)`: editing it; `None`: closed.
    pub open: RwSignal<Option<String>>,
    /// The holiday whose deletion is being confirmed.
    pub confirm: RwSignal<Option<Uuid>>,
    day: RwSignal<String>,
    name: RwSignal<String>,
    kind: RwSignal<String>,
}

impl Form {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(None),
            confirm: RwSignal::new(None),
            day: RwSignal::new(String::new()),
            name: RwSignal::new(String::new()),
            kind: RwSignal::new(HolidayKind::Holiday.code().to_owned()),
        }
    }

    /// Opens the form with `input`'s values; forgets the last outcome.
    pub fn show(self, state: SectionState, loaded: RwSignal<Option<String>>, input: HolidayInput) {
        state.error.set(None);
        state.saved.set(false);
        loaded.set(None);
        self.confirm.set(None);
        self.day.set(input.day);
        self.name.set(input.name);
        self.kind.set(if input.kind.is_empty() {
            HolidayKind::Holiday.code().to_owned()
        } else {
            input.kind
        });
        self.open.set(Some(input.id));
    }

    fn input(self, year: i32) -> HolidayInput {
        HolidayInput {
            id: self.open.get_untracked().unwrap_or_default(),
            year,
            day: self.day.get_untracked(),
            name: self.name.get_untracked(),
            kind: self.kind.get_untracked(),
        }
    }
}

/// Whether `message` shows next to a field rather than under the form.
pub(super) fn inline(message: &str) -> bool {
    message == HOLIDAY_NAME_REQUIRED
        || message == HOLIDAY_NAME_TOO_LONG
        || HolidayInput::is_day_error(message)
}

/// The add / edit form, for a new holiday of `year`.
pub(super) fn editor(
    form: Form,
    state: SectionState,
    refresh: RwSignal<i64>,
    year: i32,
    outcome: impl IntoView + 'static,
) -> impl IntoView {
    let busy = Signal::derive(move || state.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if state.busy.get_untracked() {
            return;
        }
        let input = form.input(year);
        match input.parse() {
            Err(message) => state.refuse(&message),
            Ok(_) => state.save(refresh, move || save_holiday(input)),
        }
    };
    let kinds: Vec<SelectOption> = HolidayKind::ALL
        .iter()
        .map(|kind| SelectOption::new(kind.code(), kind.label()))
        .collect();
    let adding = form.open.get_untracked().as_deref() == Some("");
    let name_error = Signal::derive(move || {
        state
            .error
            .get()
            .filter(|e| e == HOLIDAY_NAME_REQUIRED || e == HOLIDAY_NAME_TOO_LONG)
    });
    let day_error =
        Signal::derive(move || state.error.get().filter(|e| HolidayInput::is_day_error(e)));
    // A new one: only days of the year on screen.
    let (title, date) = if adding {
        let date = view! {
            <DateField
                label="Fecha"
                value=form.day
                min=format!("{year}-01-01")
                max=format!("{year}-12-31")
                error=day_error
                id="politicas-feriado-fecha"
            />
        };
        (format!("Nuevo feriado de {year}"), date.into_any())
    } else {
        let date = view! {
            <DateField label="Fecha" value=form.day error=day_error id="politicas-feriado-fecha"/>
        };
        ("Editar feriado".to_owned(), date.into_any())
    };
    view! {
        <form data-feriados="formulario" on:submit=on_submit class="mt-4 flex flex-col gap-4 rounded-control border border-line p-4">
            <h4 class="font-medium text-ink">{title}</h4>
            <div class="grid gap-3 sm:grid-cols-2">
                {date}
                <SelectField label="Tipo" value=form.kind options=kinds id="politicas-feriado-tipo"/>
            </div>
            <TextField
                label="Nombre"
                value=form.name
                help="Hasta 80 caracteres. Por ejemplo: Día de la Revolución de Mayo."
                error=name_error
                id="politicas-feriado-nombre"
            />
            <div aria-live="polite" class="empty:hidden">{outcome}</div>
            <div class="flex flex-wrap gap-2">
                <Button kind=ButtonType::Submit disabled=busy>
                    {move || if state.busy.get() { "Guardando…" } else { "Guardar" }}
                </Button>
                <Button
                    variant=ButtonVariant::Outline
                    disabled=busy
                    on:click=move |_| {
                        state.error.set(None);
                        form.open.set(None);
                    }
                >
                    "Cancelar"
                </Button>
            </div>
        </form>
    }
}

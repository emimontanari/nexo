//! The add / edit form of "Fechas bloqueadas" (S7 of
//! `odd/tasks/politicas-empresa.md`): name (up to 60 characters), the two
//! dates and the level ("Avisa" or "Impide pedir"). The form checks the
//! values before asking the server, which checks them again; a field's
//! problem shows under it.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use uuid::Uuid;

use super::limits::{
    BlockedDateInput, DATES_ORDER, DATES_REQUIRED, LEVELS, NAME_REQUIRED, NAME_TOO_LONG,
};
use super::page::{outcome, SectionState};
use super::server::save_blocked_date;
use crate::leaves::rules::{Choice, RuleLevel};
use crate::ui::{
    Button, ButtonType, ButtonVariant, DateField, SelectField, SelectOption, TextField,
};

/// The errors shown next to their field.
pub(super) const INLINE: &[&str] = &[NAME_REQUIRED, NAME_TOO_LONG, DATES_REQUIRED, DATES_ORDER];

/// The form's fields and what the card shows.
#[derive(Clone, Copy)]
pub(super) struct Form {
    /// `Some("")`: adding one; `Some(id)`: editing it; `None`: closed.
    pub open: RwSignal<Option<String>>,
    /// The period whose deletion is being confirmed.
    pub confirm: RwSignal<Option<Uuid>>,
    name: RwSignal<String>,
    start: RwSignal<String>,
    end: RwSignal<String>,
    level: RwSignal<String>,
}

impl Form {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(None),
            confirm: RwSignal::new(None),
            name: RwSignal::new(String::new()),
            start: RwSignal::new(String::new()),
            end: RwSignal::new(String::new()),
            level: RwSignal::new(RuleLevel::Warn.code().to_owned()),
        }
    }

    /// Opens the form with `input`'s values.
    pub fn show(self, state: SectionState, input: BlockedDateInput) {
        state.error.set(None);
        state.saved.set(false);
        self.confirm.set(None);
        self.name.set(input.name);
        self.start.set(input.start);
        self.end.set(input.end);
        self.level.set(if input.level.is_empty() {
            RuleLevel::Warn.code().to_owned()
        } else {
            input.level
        });
        self.open.set(Some(input.id));
    }

    fn input(self) -> BlockedDateInput {
        BlockedDateInput {
            id: self.open.get_untracked().unwrap_or_default(),
            name: self.name.get_untracked(),
            start: self.start.get_untracked(),
            end: self.end.get_untracked(),
            level: self.level.get_untracked(),
        }
    }
}

/// The error of a field, while it is one of `messages`.
fn field_error(state: SectionState, messages: &'static [&'static str]) -> Signal<Option<String>> {
    Signal::derive(move || state.error.get().filter(|e| messages.contains(&e.as_str())))
}

/// The add / edit form.
pub(super) fn editor(form: Form, state: SectionState, refresh: RwSignal<i64>) -> impl IntoView {
    let busy = Signal::derive(move || state.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if state.busy.get_untracked() {
            return;
        }
        let input = form.input();
        match input.parse() {
            Err(message) => state.refuse(message),
            Ok(_) => state.save(refresh, move || save_blocked_date(input)),
        }
    };
    let levels: Vec<SelectOption> = LEVELS
        .iter()
        .map(|level| SelectOption::new(level.code(), level.label()))
        .collect();
    let title = move || match form.open.get().as_deref() {
        Some("") => "Nueva fecha bloqueada",
        _ => "Editar fecha bloqueada",
    };
    view! {
        <form data-bloqueadas="formulario" on:submit=on_submit class="mt-4 flex flex-col gap-4 rounded-control border border-line p-4">
            <h4 class="font-medium text-ink">{title}</h4>
            <TextField
                label="Nombre"
                value=form.name
                help="Hasta 60 caracteres. Por ejemplo: Cierre de balance."
                error=field_error(state, &[NAME_REQUIRED, NAME_TOO_LONG])
                id="politicas-bloqueada-nombre"
            />
            <div class="grid gap-3 sm:grid-cols-2">
                <DateField
                    label="Desde"
                    value=form.start
                    error=field_error(state, &[DATES_REQUIRED, DATES_ORDER])
                    id="politicas-bloqueada-desde"
                />
                <DateField label="Hasta" value=form.end id="politicas-bloqueada-hasta"/>
            </div>
            <SelectField
                label="Qué pasa si alguien pide vacaciones en estas fechas"
                value=form.level
                options=levels
                id="politicas-bloqueada-nivel"
            />
            <div aria-live="polite" class="empty:hidden">{outcome(state, INLINE)}</div>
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

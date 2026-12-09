//! The create/edit drawer of a leave type (S2, S5): name, icon picker,
//! "Descuenta del saldo anual" and the optional "Descripción de la
//! política" (S7 of `odd/tasks/licencias-referencia.md`). Errors stay inline, next to the field
//! they are about; when the balance rule of a type with approved requests
//! changes, the drawer warns before saving. Saving closes it and bumps
//! `refresh`.

use leptos::prelude::*;

use super::errors::{error_field, error_focus, ErrorField};
use super::icons::{DEFAULT_ICON, LEAVE_ICONS};
use super::server::{create_leave_type, update_leave_type};
use super::types::{
    balance_warning, AdminLeaveType, LeaveTypeInput, DESCRIPTION_MAX, DESCRIPTION_TOO_LONG,
    NAME_MAX, NAME_TOO_LONG,
};
use crate::leaves::hours::{UNIT_DAYS, UNIT_HOURS};
use crate::ui::{
    Drawer, DrawerFooter, DrawerSection, DrawerSubmit, Icon, IconName, SelectField, SelectOption,
    TextAreaField, TextField, Toggle,
};

/// Id of the dialog.
const DRAWER_ID: &str = "licencia-editor";
/// Shared `name` of the icon radios.
const ICON_FIELD: &str = "licencia-icono";
/// Help of the balance switch (S2).
const DEDUCTS_HELP: &str =
    "Los días aprobados de este tipo se restan del saldo anual de la persona.";

/// The drawer's values and state, shared with the page that opens it.
#[derive(Clone, Copy)]
pub struct EditorState {
    pub open: RwSignal<bool>,
    /// The type being edited (`None`: a new one).
    pub editing: RwSignal<Option<AdminLeaveType>>,
    pub name: RwSignal<String>,
    pub icon: RwSignal<String>,
    /// `days` or `hours` (S2 of `odd/tasks/licencias-referencia.md`).
    pub unit: RwSignal<String>,
    pub deducts: RwSignal<bool>,
    /// The policy description as typed (S7).
    pub description: RwSignal<String>,
    pub name_error: RwSignal<Option<String>>,
    pub icon_error: RwSignal<Option<String>>,
    pub description_error: RwSignal<Option<String>>,
    /// Any other server error, above the submit.
    pub form_error: RwSignal<Option<String>>,
    pub saving: RwSignal<bool>,
    /// Bumped on every opening: an answer for an older one is ignored.
    pub generation: RwSignal<u64>,
}

impl EditorState {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            editing: RwSignal::new(None),
            name: RwSignal::new(String::new()),
            icon: RwSignal::new(DEFAULT_ICON.to_owned()),
            unit: RwSignal::new(UNIT_DAYS.to_owned()),
            deducts: RwSignal::new(false),
            description: RwSignal::new(String::new()),
            name_error: RwSignal::new(None),
            icon_error: RwSignal::new(None),
            description_error: RwSignal::new(None),
            form_error: RwSignal::new(None),
            saving: RwSignal::new(false),
            generation: RwSignal::new(0),
        }
    }

    fn reset(self, editing: Option<AdminLeaveType>) {
        let (name, icon, unit, deducts, description) = match &editing {
            Some(kind) => (
                kind.name.clone(),
                kind.icon.clone(),
                if kind.unit == UNIT_HOURS {
                    UNIT_HOURS.to_owned()
                } else {
                    UNIT_DAYS.to_owned()
                },
                kind.deducts_balance,
                kind.policy_description.clone().unwrap_or_default(),
            ),
            None => (
                String::new(),
                DEFAULT_ICON.to_owned(),
                UNIT_DAYS.to_owned(),
                false,
                String::new(),
            ),
        };
        self.name.set(name);
        self.icon.set(icon);
        self.unit.set(unit);
        self.deducts.set(deducts);
        self.description.set(description);
        self.editing.set(editing);
        for error in self.errors() {
            error.set(None);
        }
        self.saving.set(false);
        self.generation.update(|generation| *generation += 1);
        self.open.set(true);
    }

    /// Every inline error of the drawer.
    fn errors(self) -> [RwSignal<Option<String>>; 4] {
        [
            self.name_error,
            self.icon_error,
            self.description_error,
            self.form_error,
        ]
    }

    /// Opens the drawer empty, for a new type.
    pub fn open_new(self) {
        self.reset(None);
    }

    /// Opens the drawer on `kind`'s values.
    pub fn open_edit(self, kind: AdminLeaveType) {
        self.reset(Some(kind));
    }

    /// Puts a server error next to its field, then moves the focus there
    /// (the submit was disabled while saving, so the focus was lost).
    fn show_error(self, message: String) {
        let target = error_focus(&message);
        match error_field(&message) {
            ErrorField::Name => self.name_error.set(Some(message)),
            ErrorField::Icon => self.icon_error.set(Some(message)),
            ErrorField::Description => self.description_error.set(Some(message)),
            ErrorField::Form => self.form_error.set(Some(message)),
        }
        // After the re-render (the submit is enabled again).
        request_animation_frame(move || {
            let found = document().query_selector(target).ok().flatten();
            if let Some(element) = found.and_then(|el| {
                leptos::wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::HtmlElement>(el).ok()
            }) {
                let _ = element.focus();
            }
        });
    }
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new()
    }
}

/// The S5 warning, while it applies.
fn warning(state: EditorState) -> Option<String> {
    let changed = state.deducts.get();
    state.editing.with(|editing| {
        editing
            .as_ref()
            .filter(|kind| kind.approved_requests > 0 && kind.deducts_balance != changed)
            .map(|kind| balance_warning(kind.approved_requests))
    })
}

/// The icon picker: a radio group of line icons, each named for screen
/// readers (arrow keys move between them, as in any radio group).
#[component]
fn IconPicker(state: EditorState) -> impl IntoView {
    let error_id = format!("{ICON_FIELD}-error");
    let choices = LEAVE_ICONS
        .iter()
        .map(|&(slug, glyph, label)| {
            let checked = move || state.icon.with(|icon| icon == slug);
            view! {
                <label
                    title=label
                    class="flex h-11 cursor-pointer items-center justify-center rounded-control border \
                        border-line bg-surface text-ink-muted transition-colors hover:bg-surface-muted \
                        has-checked:border-brand-600 has-checked:bg-brand-50 has-checked:text-brand-700 \
                        has-focus-visible:outline-2 has-focus-visible:outline-offset-2 \
                        has-focus-visible:outline-brand-600"
                >
                    <input
                        type="radio"
                        class="sr-only"
                        name=ICON_FIELD
                        value=slug
                        checked=checked
                        prop:checked=checked
                        on:change=move |_| {
                            state.icon.set(slug.to_owned());
                            state.icon_error.set(None);
                        }
                    />
                    <Icon name=glyph size=24/>
                    <span class="sr-only">{label}</span>
                </label>
            }
        })
        .collect_view();
    let described = move || {
        state
            .icon_error
            .with(Option::is_some)
            .then(|| error_id.clone())
    };
    view! {
        <fieldset data-licencias="iconos" aria-describedby=described>
            <legend class="mb-2 text-sm font-medium text-ink">"Ícono"</legend>
            <div class="grid grid-cols-6 gap-2">{choices}</div>
            {move || state.icon_error.get().map(|text| view! {
                <p id=format!("{ICON_FIELD}-error") class="mt-2 text-sm text-danger-fg">{text}</p>
            })}
        </fieldset>
    }
}

/// The drawer; `refresh` is bumped after a save.
#[component]
pub fn LeaveTypeEditor(state: EditorState, refresh: RwSignal<i64>) -> impl IntoView {
    // A new answer about the name replaces the previous one.
    Effect::new(move |_| {
        state.name.track();
        state.name_error.set(None);
    });
    // Likewise for the description.
    Effect::new(move |_| {
        state.description.track();
        state.description_error.set(None);
    });
    let description_fits = move || {
        state
            .description
            .with(|text| text.trim().chars().count() <= DESCRIPTION_MAX)
    };
    let valid = move || {
        state.name.with(|name| {
            let name = name.trim();
            !name.is_empty() && name.chars().count() <= NAME_MAX
        }) && description_fits()
            && !state.saving.get()
    };
    let submit = Callback::new(move |()| {
        if !valid() {
            return;
        }
        let input = LeaveTypeInput {
            name: state.name.get_untracked(),
            icon: state.icon.get_untracked(),
            unit: state.unit.get_untracked(),
            deducts_balance: state.deducts.get_untracked(),
            policy_description: state.description.get_untracked(),
        };
        let editing = state
            .editing
            .with_untracked(|e| e.as_ref().map(|k| k.id.to_string()));
        let generation = state.generation.get_untracked();
        for error in state.errors() {
            error.set(None);
        }
        state.saving.set(true);
        leptos::task::spawn_local(async move {
            let result = match editing {
                Some(id) => update_leave_type(id, input).await,
                None => create_leave_type(input).await.map(|_| ()),
            };
            // The catalog changed either way: the grid re-fetches. The
            // drawer only reacts while it still shows the same opening.
            // The tab may be gone by now (another tab was chosen).
            if result.is_ok() {
                refresh.try_update(|n| *n += 1);
            }
            if state.generation.try_get_untracked() != Some(generation)
                || state.open.try_get_untracked() != Some(true)
            {
                return;
            }
            state.saving.set(false);
            match result {
                Ok(()) => state.open.set(false),
                Err(err) => state.show_error(super::super::request::error_text(&err)),
            }
        });
    });
    let close = Callback::new(move |()| state.open.set(false));
    let name_error = Signal::derive(move || {
        state.name_error.get().or_else(|| {
            (state.name.with(|name| name.trim().chars().count()) > NAME_MAX)
                .then(|| NAME_TOO_LONG.to_owned())
        })
    });
    let description_error = Signal::derive(move || {
        state
            .description_error
            .get()
            .or_else(|| (!description_fits()).then(|| DESCRIPTION_TOO_LONG.to_owned()))
    });
    let drawer = move || {
        let editing = state.editing.with(Option::is_some);
        let title = if editing {
            "Editar tipo de licencia"
        } else {
            "Nuevo tipo de licencia"
        };
        let action = if editing {
            "Guardar cambios"
        } else {
            "Crear tipo"
        };
        view! {
            <Drawer open=state.open on_close=close title=title id=DRAWER_ID on_submit=submit>
                <DrawerSection>
                    <TextField
                        label="Nombre"
                        value=state.name
                        required=true
                        max_length=NAME_MAX
                        placeholder="Por ejemplo: Mudanza"
                        error=name_error
                        id="licencia-nombre"
                    />
                </DrawerSection>
                <DrawerSection>
                    <IconPicker state/>
                </DrawerSection>
                <DrawerSection>
                    <SelectField
                        label="Unidad"
                        value=state.unit
                        options=vec![
                            SelectOption::new(UNIT_DAYS, "Días"),
                            SelectOption::new(UNIT_HOURS, "Horas"),
                        ]
                        help="Un tipo en horas se pide indicando las horas y las fechas."
                        required=true
                        id="licencia-unidad"
                    />
                </DrawerSection>
                <DrawerSection>
                    <Toggle
                        label="Descuenta del saldo anual"
                        checked=state.deducts
                        description=DEDUCTS_HELP
                        id="licencia-descuenta"
                    />
                    <div aria-live="polite">
                        {move || warning(state).map(|text| view! {
                            <p
                                data-licencias="aviso-saldo"
                                class="mt-3 flex gap-2 rounded-control bg-warning-subtle px-3 py-2 text-sm text-warning-fg"
                            >
                                <Icon name=IconName::TriangleAlert size=16 class="mt-0.5 shrink-0"/>
                                <span>{text}</span>
                            </p>
                        })}
                    </div>
                </DrawerSection>
                <DrawerSection>
                    <TextAreaField
                        label="Descripción de la política"
                        optional=true
                        value=state.description
                        max_length=DESCRIPTION_MAX
                        rows=5
                        help="Un resumen de la regla o de la ley. Si queda vacío, no se muestra."
                        error=description_error
                        id="licencia-descripcion"
                    />
                </DrawerSection>
                <DrawerFooter slot>
                    <div class="flex flex-col gap-2">
                        {move || state.form_error.get().map(|text| view! {
                            <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                                {text}
                            </p>
                        })}
                        <DrawerSubmit valid=Signal::derive(valid)>
                            {move || if state.saving.get() { "Guardando…" } else { action }}
                        </DrawerSubmit>
                    </div>
                </DrawerFooter>
            </Drawer>
        }
    };
    view! { {drawer} }
}

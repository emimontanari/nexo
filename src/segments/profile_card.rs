//! The segmentation on a person's profiles (T4 of
//! `odd/tasks/segmentacion.md`; S1, S4 and S8), after
//! `design/segmentacion/04-segmentos-en-el-perfil.html`.
//!
//! - [`SegmentsCard`], in "Trabajo" of the console's user profile: every
//!   axis, those of the system read-only, and a select per axis of the
//!   company's own while it is edited. Saving sends one change per axis
//!   that changed ([`changes`], [`send`]); one that is refused says why
//!   under its select and does not stop the others.
//! - [`PublicSegments`], on the public profile: what the server let the
//!   reader see ([`super::public_segments`]), marking what not everybody
//!   sees.

use leptos::prelude::*;
use uuid::Uuid;

use super::page::PAGE_HREF;
use super::{
    assign_person, remove_person, Assignment, AxisKey, NamedValue, PersonAxis, PersonSegment,
    ValueKey, Visibility,
};
use crate::attendance::clock::refusal_text;
use crate::ui::{
    Button, ButtonType, ButtonVariant, Icon, IconButton, IconName, SelectField, SelectOption,
    StatusPill, StatusTone,
};

const LINK: &str = "font-semibold text-brand-700 underline underline-offset-2";

// ---------------------------------------------------------------------------
// The console's profile
// ---------------------------------------------------------------------------

/// What saving sends for one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The person gets `value`, instead of the one the card read (`from`,
    /// its id; none, when they had none).
    Give { value: ValueKey, from: Option<Uuid> },
    /// The person loses this value and gets none.
    Take(ValueKey),
}

/// What changes between the values `axes` say the person has and the
/// `chosen` ones (the id of a value, or blank for none), an axis each.
pub fn changes(axes: &[PersonAxis], chosen: &[(AxisKey, String)]) -> Vec<Change> {
    chosen
        .iter()
        .filter_map(|(key, wanted)| {
            let axis = axes.iter().find(|axis| axis.key == *key)?;
            let current = axis.current.as_ref().map(|value| value.key);
            let wanted = Uuid::parse_str(wanted)
                .ok()
                .map(|id| ValueKey { axis: *key, id });
            match (current, wanted) {
                (current, Some(wanted)) if current != Some(wanted) => Some(Change::Give {
                    value: wanted,
                    from: current.map(|current| current.id),
                }),
                (Some(current), None) => Some(Change::Take(current)),
                _ => None,
            }
        })
        .collect()
}

/// Sends `changes` of `person`, one after the other, and answers the ones
/// not made: the axis and why (the server refused, or the person had
/// another value by then).
pub async fn send(person: Uuid, changes: Vec<Change>) -> Vec<(AxisKey, String)> {
    let mut refused = Vec::new();
    for change in changes {
        let (axis, answer) = match change {
            Change::Give { value, from } => (value.axis, assign_person(value, person, from).await),
            Change::Take(value) => (
                value.axis,
                remove_person(value, person)
                    .await
                    .map(|()| Assignment::Done),
            ),
        };
        match answer {
            Ok(Assignment::Done) => {}
            Ok(Assignment::Changed { current }) => refused.push((axis, changed_text(current))),
            Err(err) => refused.push((axis, refusal_text(&err))),
        }
    }
    refused
}

/// Why a value was not given to somebody who has `current` by now.
fn changed_text(current: Option<NamedValue>) -> String {
    let now = match current {
        Some(value) => format!("hoy tiene {}", value.name),
        None => "hoy no tiene ninguno".to_owned(),
    };
    format!("Cambió mientras lo editabas: {now}. Revisalo y volvé a guardar.")
}

/// What the card remembers above the profile a save reads again.
#[derive(Clone, Copy)]
pub struct SegmentsUi {
    /// The changes the last save could not make, by axis.
    pub errors: RwSignal<Vec<(AxisKey, String)>>,
    pub busy: RwSignal<bool>,
    /// What the last save did.
    pub saved: RwSignal<Option<String>>,
}

impl SegmentsUi {
    pub fn new() -> Self {
        Self {
            errors: RwSignal::new(Vec::new()),
            busy: RwSignal::new(false),
            saved: RwSignal::new(None),
        }
    }

    fn clear(self) {
        self.errors.set(Vec::new());
        self.saved.set(None);
    }
}

impl Default for SegmentsUi {
    fn default() -> Self {
        Self::new()
    }
}

/// Who sees an axis, as the console's profile says it, read or edited.
fn seen_by(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Everyone => "Visible para todos",
        narrower => narrower.label(),
    }
}

/// [`seen_by`], under the value of the axis.
fn seen_by_line(visibility: Visibility) -> AnyView {
    let icon = match visibility {
        Visibility::Everyone => IconName::Users,
        _ => IconName::Lock,
    };
    lock_line(icon, seen_by(visibility).to_owned())
}

fn lock_line(icon: IconName, text: String) -> AnyView {
    view! {
        <small class="mt-0.5 flex items-start gap-1 text-xs font-normal text-ink-muted">
            <Icon name=icon size=14 class="mt-px shrink-0"/>
            <span>{text}</span>
        </small>
    }
    .into_any()
}

fn archived_pill(archived: bool) -> Option<AnyView> {
    archived
        .then(|| view! { <StatusPill tone=StatusTone::Neutral>"Archivado"</StatusPill> }.into_any())
}

/// One axis and the value the person has.
fn axis_line(axis: &PersonAxis) -> AnyView {
    let own = matches!(axis.key, AxisKey::Custom(_));
    let missing = match axis.key {
        AxisKey::Area => "Sin área",
        AxisKey::Position => "Sin puesto",
        AxisKey::Location => "Sin sede",
        AxisKey::Custom(_) => "Sin asignar",
    };
    let value = match &axis.current {
        Some(value) => view! {
            <span class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-ink">
                <span class="min-w-0 [overflow-wrap:anywhere]">{value.name.clone()}</span>
                {archived_pill(axis.archived)}
            </span>
        }
        .into_any(),
        None => view! { <span class="text-ink-subtle">{missing}</span> }.into_any(),
    };
    view! {
        <div class="min-w-0">
            <dt class="text-sm text-ink-muted [overflow-wrap:anywhere]">{axis.name.clone()}</dt>
            <dd>
                {value}
                {own.then(|| seen_by_line(axis.visibility))}
            </dd>
        </div>
    }
    .into_any()
}

/// "Segmentación" on the console's profile of `person`.
#[component]
pub fn SegmentsCard(
    person: Uuid,
    #[prop(into)] first_name: String,
    /// Every axis with what the person has ([`super::person_axes`]).
    axes: Vec<PersonAxis>,
    /// The URL has its form open.
    #[prop(into)]
    editing: Signal<bool>,
    /// Opens (`true`) or closes the form.
    on_edit: Callback<bool>,
    /// Something was sent: the profile is read again, and the form closes
    /// when nothing was refused (`true`).
    on_saved: Callback<bool>,
    ui: SegmentsUi,
) -> impl IntoView {
    let (own, system): (Vec<PersonAxis>, Vec<PersonAxis>) = axes
        .into_iter()
        .partition(|axis| matches!(axis.key, AxisKey::Custom(_)));
    let editable = !own.is_empty();
    let own = StoredValue::new(own);
    let first_name = StoredValue::new(first_name);
    let edit = move || {
        (editable && !editing.get()).then(|| {
            view! {
                <IconButton
                    icon=IconName::SquarePen
                    label="Editar segmentación"
                    variant=ButtonVariant::Text
                    on:click=move |_| {
                        ui.clear();
                        on_edit.run(true);
                    }
                />
            }
        })
    };
    let body = move || {
        if !editable {
            return view! {
                <p class="text-sm text-ink-muted">
                    "No hay otras segmentaciones para asignar. "
                    <a href=PAGE_HREF class=LINK>"Crear una en Segmentación"</a>
                </p>
            }
            .into_any();
        }
        if editing.get() {
            return view! {
                <SegmentsForm person first_name=first_name.get_value() axes=own.get_value() on_edit on_saved ui/>
            }
            .into_any();
        }
        view! {
            <dl class="grid gap-4 sm:grid-cols-3">
                {own.with_value(|own| own.iter().map(axis_line).collect_view())}
            </dl>
        }
        .into_any()
    };
    // Shown here; announced by the region of the page, which a save does
    // not rebuild.
    let saved = move || {
        ui.saved.get().map(|text| {
            view! {
                <p class="mb-4 flex items-start gap-2 rounded-control bg-success-subtle px-4 py-3 text-sm font-medium text-success-fg">
                    <Icon name=IconName::CircleCheck size=16 class="mt-0.5 shrink-0"/>
                    <span>{text}</span>
                </p>
            }
        })
    };
    view! {
        <section
            data-perfil="segmentacion"
            aria-labelledby="perfil-segmentacion"
            class="rounded-card border border-line bg-surface p-6 shadow-card"
        >
            <div class="mb-3 flex items-center justify-between gap-3">
                <h3 id="perfil-segmentacion" class="text-lg font-semibold text-ink">"Segmentación"</h3>
                {edit}
            </div>
            {saved}
            <dl class="grid gap-4 sm:grid-cols-3">
                {system.iter().map(axis_line).collect_view()}
            </dl>
            <p class="mt-3 text-sm text-ink-muted">
                "Son de sistema: cambian con los datos de su legajo."
            </p>
            <div class="mt-5 border-t border-line pt-5">{body}</div>
        </section>
    }
}

/// A select per axis of the company's own.
#[component]
fn SegmentsForm(
    person: Uuid,
    first_name: String,
    axes: Vec<PersonAxis>,
    on_edit: Callback<bool>,
    on_saved: Callback<bool>,
    ui: SegmentsUi,
) -> impl IntoView {
    let chosen: Vec<(AxisKey, RwSignal<String>)> = axes
        .iter()
        .map(|axis| {
            let id = axis.current.as_ref().map(|value| value.key.id.to_string());
            (axis.key, RwSignal::new(id.unwrap_or_default()))
        })
        .collect();
    let fields = axes
        .iter()
        .zip(&chosen)
        .map(|(axis, (key, value))| {
            let (key, value) = (*key, *value);
            // An archived value is not offered (S8), but the one they have
            // may stay.
            let kept = axis
                .current
                .iter()
                .filter(|_| axis.archived)
                .map(|value| (value, format!("{} (archivado)", value.name)));
            let offered = axis.options.iter().map(|value| (value, value.name.clone()));
            let options = kept
                .chain(offered)
                .map(|(value, label)| SelectOption::new(value.key.id.to_string(), label))
                .collect();
            let error = Signal::derive(move || {
                ui.errors.with(|errors| {
                    errors
                        .iter()
                        .find(|(axis, _)| *axis == key)
                        .map(|(_, why)| why.clone())
                })
            });
            view! {
                <SelectField
                    label=axis.name.clone()
                    value
                    options
                    placeholder="Sin asignar"
                    id=format!("perfil-segmento-{}", key.slug())
                    help=seen_by(axis.visibility)
                    error
                    disabled=ui.busy
                />
            }
        })
        .collect_view();
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if ui.busy.get_untracked() {
            return;
        }
        ui.clear();
        let wanted: Vec<(AxisKey, String)> = chosen
            .iter()
            .map(|(key, value)| (*key, value.get_untracked()))
            .collect();
        let changes = changes(&axes, &wanted);
        if changes.is_empty() {
            on_edit.run(false);
            return;
        }
        ui.busy.set(true);
        let done = format!("Guardaste la segmentación de {first_name}.");
        leptos::task::spawn_local(async move {
            let refused = send(person, changes).await;
            // The profile may be closed when the answer arrives.
            if ui.busy.is_disposed() {
                return;
            }
            ui.busy.set(false);
            let whole = refused.is_empty();
            if whole {
                ui.saved.set(Some(done));
            } else {
                ui.errors.set(refused);
            }
            on_saved.run(whole);
        });
    };
    view! {
        <form aria-label="Editar segmentación" on:submit=on_submit>
            <div class="grid items-start gap-x-6 gap-y-4 sm:grid-cols-2">{fields}</div>
            {move || ui.errors.with(|errors| !errors.is_empty()).then(|| view! {
                <p role="alert" class="mt-4 text-sm text-danger-fg">
                    "No se guardaron todos los cambios: el motivo está en cada uno."
                </p>
            })}
            <div class="mt-5 flex justify-end gap-3">
                <Button
                    variant=ButtonVariant::Text
                    disabled=ui.busy
                    on:click=move |_| {
                        ui.clear();
                        on_edit.run(false);
                    }
                >
                    "Cancelar"
                </Button>
                <Button kind=ButtonType::Submit disabled=ui.busy>
                    {move || if ui.busy.get() { "Guardando…" } else { "Guardar cambios" }}
                </Button>
            </div>
        </form>
    }
}

// ---------------------------------------------------------------------------
// The public profile
// ---------------------------------------------------------------------------

/// "Segmentación" on the public profile of `first_name` (`own`: the
/// reader's); nothing at all when there is nothing the reader may see.
#[component]
pub fn PublicSegments(
    segments: Vec<PersonSegment>,
    own: bool,
    #[prop(into)] first_name: String,
) -> impl IntoView {
    if segments.is_empty() {
        return ().into_any();
    }
    let lines = segments
        .into_iter()
        .map(|segment| {
            let lock = match segment.visibility {
                Visibility::Everyone => None,
                Visibility::SelfAndAdmins if own => {
                    Some("Solo lo ven vos y los administradores".to_owned())
                }
                Visibility::SelfAndAdmins => {
                    Some(format!("Lo ven {first_name} y los administradores"))
                }
                Visibility::AdminsOnly => Some("Lo ven solo los administradores".to_owned()),
            };
            view! {
                <dt class="text-ink-muted [overflow-wrap:anywhere]">{segment.axis}</dt>
                <dd class="mb-2.5 min-w-0 font-medium text-ink [overflow-wrap:anywhere] sm:mb-0">
                    {segment.value_name}
                    {lock.map(|text| lock_line(IconName::Lock, text))}
                </dd>
            }
        })
        .collect_view();
    view! {
        <section
            data-perfil="segmentacion"
            aria-labelledby="perfil-segmentacion"
            class="rounded-card border border-line bg-surface p-5 shadow-card"
        >
            <h2 id="perfil-segmentacion" class="text-base font-semibold text-ink">"Segmentación"</h2>
            <dl class="mt-4 grid grid-cols-1 gap-y-0.5 text-sm sm:grid-cols-[9rem_1fr] sm:gap-x-4 sm:gap-y-3.5">
                {lines}
            </dl>
        </section>
    }
    .into_any()
}

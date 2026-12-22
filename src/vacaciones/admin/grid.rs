//! The cards of "Tipos de licencia" (S1, S3): icon, name, balance rule,
//! usage and a menu whose items follow the type's state; deleting asks
//! first, inside the card. Each card also turns its type on or off for
//! people ("Activa", S5 and S8 of `odd/tasks/licencias-referencia.md`)
//! and moves it up or down, saved at once; "Mis saldos" reuses those
//! controls in its "Tipos de solicitudes" panel. The hours-bank type
//! says it has no effect while the company's bank is off (S9), here and
//! in that panel.

use leptos::prelude::*;
use uuid::Uuid;

use super::icons::leave_icon;
use super::page::{CatalogAction, CatalogState, TITLE_ID};
use super::types::{requests_label, AdminLeaveType};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconButton, IconName, KebabMenu, MenuItem,
    StatusPill, StatusTone,
};

/// The menu keys and labels, and the action each one stands for: the only
/// place a key turns into an action. [`CatalogAction::Delete`] has no key.
const MENU: [(&str, &str, CatalogAction); 4] = [
    ("editar", "Editar", CatalogAction::Edit),
    ("archivar", "Archivar", CatalogAction::Archive),
    ("reactivar", "Reactivar", CatalogAction::Unarchive),
    ("eliminar", "Eliminar", CatalogAction::AskDelete),
];

impl CatalogAction {
    /// The action of a menu key; an unknown key is no action at all.
    pub fn from_key(key: &str) -> Option<Self> {
        MENU.into_iter()
            .find(|(menu_key, ..)| *menu_key == key)
            .map(|(.., action)| action)
    }
}

/// The menu item of `action` (only the actions [`MENU`] lists have one).
fn menu_item(action: CatalogAction) -> MenuItem {
    let (key, label, _) = MENU
        .into_iter()
        .find(|(_, _, of)| *of == action)
        .unwrap_or(MENU[0]);
    MenuItem::new(key, label)
}

/// The menu of a card: always "Editar"; "Archivar" or "Reactivar"; and
/// "Eliminar" only while no request uses the type. The last active type
/// cannot be archived or deleted (S3): those items show disabled.
pub fn menu_items(kind: &AdminLeaveType, last_active: bool) -> Vec<MenuItem> {
    let locked = |item: MenuItem| {
        if last_active && !kind.archived {
            item.disabled()
        } else {
            item
        }
    };
    let mut items = vec![menu_item(CatalogAction::Edit)];
    items.push(if kind.archived {
        menu_item(CatalogAction::Unarchive)
    } else {
        locked(menu_item(CatalogAction::Archive))
    });
    if kind.requests == 0 {
        items.push(locked(menu_item(CatalogAction::AskDelete).danger()));
    }
    items
}

/// What choosing the menu item `key` on `kind`'s card does. An unknown key
/// does nothing; "Eliminar" only asks.
pub fn on_menu(state: CatalogState, kind: &AdminLeaveType, key: &str) {
    let Some(action) = CatalogAction::from_key(key) else {
        return;
    };
    match action {
        CatalogAction::Edit => state.editor.open_edit(kind.clone()),
        CatalogAction::AskDelete => {
            state.notice.set(None);
            state.confirm_delete.set(Some(kind.id));
        }
        _ => state.act(action, kind.id),
    }
}

/// Where the company's hours bank is turned on.
const POLICIES_HREF: &str = "/admin/vacaciones?tab=politicas";

/// "Sin efecto" next to the name of a type that has none (S9: the hours
/// bank while it is off in Políticas).
pub(crate) fn no_effect_pill(kind: &AdminLeaveType) -> Option<impl IntoView + use<>> {
    kind.no_effect
        .then(|| view! { <StatusPill tone=StatusTone::Warning>"Sin efecto"</StatusPill> })
}

/// Why it has none, with a link to where the bank is turned on.
pub(crate) fn no_effect_note(kind: &AdminLeaveType) -> Option<impl IntoView + use<>> {
    kind.no_effect.then(|| {
        view! {
            <p data-tipos="bolsa-apagada" class="text-sm text-ink-muted">
                "La bolsa de horas está apagada en "
                <a
                    href=POLICIES_HREF
                    class="font-medium text-brand-700 underline-offset-2 hover:underline \
                        focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                    "Políticas"
                </a>
            </p>
        }
    })
}

/// Focuses the button `id` if it is there and enabled.
fn focus_button(id: &str) -> bool {
    let found = document().get_element_by_id(id).and_then(|element| {
        leptos::wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::HtmlButtonElement>(element).ok()
    });
    match found {
        Some(button) if !button.disabled() => button.focus().is_ok(),
        _ => false,
    }
}

/// The ends of each group of `types` (active, then archived): whether a
/// type is the first or the last of its group, for its arrows.
pub(crate) fn group_ends(types: &[AdminLeaveType]) -> Vec<(bool, bool)> {
    let group = |at: Option<&AdminLeaveType>, kind: &AdminLeaveType| {
        at.is_some_and(|other| other.archived == kind.archived)
    };
    types
        .iter()
        .enumerate()
        .map(|(at, kind)| {
            let previous = at.checked_sub(1).and_then(|before| types.get(before));
            (!group(previous, kind), !group(types.get(at + 1), kind))
        })
        .collect()
}

/// The switch and the arrows of a card (S5): "<tipo> activa" (on: people
/// see its card and may request it, S8), "Subir <tipo>", "Bajar <tipo>".
/// The arrows are disabled at the ends of the card's group (active or
/// archived).
pub(crate) fn card_controls(
    state: CatalogState,
    kind: &AdminLeaveType,
    first: bool,
    last: bool,
) -> impl IntoView {
    let (id, visible, name) = (kind.id, kind.visible, kind.name.clone());
    let control = |action: CatalogAction| action.control_id(id).unwrap_or_default();
    let (switch_id, up_id, down_id) = (
        control(CatalogAction::Show),
        control(CatalogAction::MoveUp),
        control(CatalogAction::MoveDown),
    );
    // Once the grid is drawn again after one of them, the focus comes
    // back to it (or to the other arrow, when it reached an end).
    let mine = [switch_id.clone(), up_id.clone(), down_id.clone()];
    Effect::new(move |_| {
        let Some(target) = state.focus.get_untracked() else {
            return;
        };
        if !mine.contains(&target) {
            return;
        }
        state.focus.set(None);
        let others = mine.iter().filter(|other| **other != target);
        let _ = std::iter::once(&target)
            .chain(others)
            .any(|id| focus_button(id));
    });
    let busy = move || state.busy.get();
    let track = if visible {
        "bg-brand-600"
    } else {
        "bg-line-strong"
    };
    let knob = if visible {
        "translate-x-5.5"
    } else {
        "translate-x-0.5"
    };
    let toggle = if visible {
        CatalogAction::Hide
    } else {
        CatalogAction::Show
    };
    view! {
        <div class="mt-auto flex items-center justify-between gap-2 border-t border-line pt-3">
            <div class="flex items-center gap-2">
                <button
                    type="button"
                    role="switch"
                    id=switch_id
                    aria-checked=if visible { "true" } else { "false" }
                    aria-label=format!("{name} activa")
                    disabled=busy
                    on:click=move |_| state.act(toggle, id)
                    class=format!(
                        "relative inline-flex h-6 w-11 shrink-0 items-center rounded-pill transition-colors \
                         focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 \
                         disabled:cursor-not-allowed disabled:opacity-50 {track}"
                    )
                >
                    <span
                        aria-hidden="true"
                        class=format!("inline-block size-5 rounded-pill bg-surface shadow-card transition-transform {knob}")
                    ></span>
                </button>
                <span aria-hidden="true" class="text-sm text-ink-muted">"Activa"</span>
            </div>
            <div class="flex gap-1">
                <IconButton
                    icon=IconName::ChevronUp
                    label=format!("Subir {name}")
                    size=ButtonSize::Sm
                    disabled=Signal::derive(move || first || busy())
                    attr:id=up_id
                    attr:data-licencias="mover"
                    on:click=move |_| state.act(CatalogAction::MoveUp, id)
                />
                <IconButton
                    icon=IconName::ChevronDown
                    label=format!("Bajar {name}")
                    size=ButtonSize::Sm
                    disabled=Signal::derive(move || last || busy())
                    attr:id=down_id
                    attr:data-licencias="mover"
                    on:click=move |_| state.act(CatalogAction::MoveDown, id)
                />
            </div>
        </div>
    }
}

/// "¿Eliminar este tipo de licencia?" inside the card (the cancel
/// confirmation pattern of "Detalle de la solicitud").
fn delete_confirmation(state: CatalogState, id: Uuid) -> impl IntoView {
    let busy = Signal::derive(move || state.busy.get());
    view! {
        <div data-licencias="confirmar-eliminar" class="flex flex-col gap-3">
            <div class="rounded-control bg-surface-muted p-3">
                <p class="text-sm font-semibold text-ink">"¿Eliminar este tipo de licencia?"</p>
                <p class="text-sm text-ink-muted">"Se borra del catálogo y no se puede deshacer."</p>
            </div>
            <div class="grid grid-cols-2 gap-2">
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    class="w-full"
                    disabled=busy
                    on:click=move |_| state.confirm_delete.set(None)
                >
                    "Volver"
                </Button>
                <Button
                    variant=ButtonVariant::Danger
                    size=ButtonSize::Sm
                    class="w-full"
                    disabled=busy
                    on:click=move |_| state.act(CatalogAction::Delete, id)
                >
                    "Sí, eliminar"
                </Button>
            </div>
        </div>
    }
}

/// The balance rule of a card: whether it deducts, and its own cap per
/// cycle when it has one in force (S4 of `odd/tasks/licencias-referencia.md`),
/// in the type's unit: "Tope propio: 1 día por ciclo".
fn balance_rule(kind: &AdminLeaveType) -> String {
    use crate::leaves::hours::{hours_text, minutes_from_hours, UNIT_HOURS};
    let cap = kind
        .cap_amount
        .filter(|_| kind.cap_level != "off")
        .map(|amount| {
            let amount = if kind.unit == UNIT_HOURS {
                hours_text(minutes_from_hours(amount))
            } else {
                crate::vacaciones::format::days(amount)
            };
            format!("Tope propio: {amount} por ciclo")
        });
    match (kind.deducts_balance, cap) {
        (true, Some(cap)) => format!("Descuenta saldo · {cap}"),
        (false, Some(cap)) => cap,
        (true, None) => "Descuenta saldo".to_owned(),
        (false, None) => "No descuenta saldo".to_owned(),
    }
}

/// One type: icon, name, balance rule, usage, menu, and its switch and
/// arrows (S5). Archived types are dimmed and labelled; turned-off ones
/// are labelled "Desactivada" (S8). `first` and `last`: at an end of its group.
#[component]
fn TypeCard(
    kind: AdminLeaveType,
    last_active: bool,
    state: CatalogState,
    first: bool,
    last: bool,
) -> impl IntoView {
    let id = kind.id;
    let controls = card_controls(state, &kind, first, last);
    let items = menu_items(&kind, last_active);
    let chosen = kind.clone();
    let on_select = move |key: String| on_menu(state, &chosen, &key);
    let rule = balance_rule(&kind);
    let (idle_pill, idle_note) = (no_effect_pill(&kind), no_effect_note(&kind));
    let tone = if kind.archived {
        "bg-surface-muted opacity-70"
    } else {
        "bg-surface"
    };
    let details = move || {
        if state.confirm_delete.get() == Some(id) {
            delete_confirmation(state, id).into_any()
        } else {
            view! {
                <div class="flex flex-col gap-1">
                    <p class="text-sm text-ink-muted">{rule.clone()}</p>
                    <p class="text-sm text-ink-muted">{requests_label(kind.requests)}</p>
                </div>
            }
            .into_any()
        }
    };
    view! {
        <li
            data-leave-type=kind.name.clone()
            data-archived=if kind.archived { "true" } else { "false" }
            class=format!("flex flex-col gap-3 rounded-card border border-line p-4 shadow-card {tone}")
        >
            <div class="flex items-start justify-between gap-2">
                <span class="inline-flex size-10 items-center justify-center rounded-control bg-brand-50 text-brand-700">
                    <Icon name=leave_icon(&kind.icon) size=24/>
                </span>
                <KebabMenu
                    items
                    id=format!("licencia-{id}")
                    label=format!("Acciones de {}", kind.name)
                    size=ButtonSize::Sm
                    on_select
                />
            </div>
            <div class="flex flex-wrap items-center gap-2">
                <h3 class="text-base font-semibold text-ink">{kind.name.clone()}</h3>
                {kind.archived.then(|| view! { <StatusPill tone=StatusTone::Neutral>"Archivado"</StatusPill> })}
                {(!kind.visible).then(|| view! { <StatusPill tone=StatusTone::Neutral>"Desactivada"</StatusPill> })}
                {idle_pill}
            </div>
            {idle_note}
            {details}
            {controls}
        </li>
    }
}

/// The grid of types (or the empty state).
#[component]
pub fn TypeGrid(types: Vec<AdminLeaveType>, state: CatalogState) -> impl IntoView {
    if types.is_empty() {
        return view! {
            <div class="mt-6 rounded-card border border-line bg-surface shadow-card">
                <EmptyState
                    icon=IconName::CalendarDays
                    title="Todavía no hay tipos de licencia"
                    description="Creá el primero con “Nuevo tipo” para que tu equipo pueda pedir días."
                />
            </div>
        }
        .into_any();
    }
    let last_active = types.iter().filter(|kind| !kind.archived).count() == 1;
    // The ends of each group (active, then archived) for the arrows.
    let ends = group_ends(&types);
    let cards = types
        .into_iter()
        .zip(ends)
        .map(|(kind, (first, last))| view! { <TypeCard kind last_active state first last/> })
        .collect_view();
    view! {
        <ul
            data-licencias="grilla"
            aria-labelledby=TITLE_ID
            class="mt-6 grid gap-4 sm:grid-cols-2 lg:grid-cols-4"
        >
            {cards}
        </ul>
    }
    .into_any()
}

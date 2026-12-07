//! The cards of "Tipos de licencia" (S1, S3): icon, name, balance rule,
//! usage and a menu whose items follow the type's state; deleting asks
//! first, inside the card.

use leptos::prelude::*;
use uuid::Uuid;

use super::icons::leave_icon;
use super::page::{CatalogAction, CatalogState, TITLE_ID};
use super::types::{requests_label, AdminLeaveType};
use crate::ui::{
    Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconName, KebabMenu, MenuItem, StatusPill,
    StatusTone,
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
        CatalogAction::Archive | CatalogAction::Unarchive | CatalogAction::Delete => {
            state.act(action, kind.id)
        }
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

/// One type: icon, name, balance rule, usage and menu. Archived types are
/// dimmed and labelled.
#[component]
fn TypeCard(kind: AdminLeaveType, last_active: bool, state: CatalogState) -> impl IntoView {
    let id = kind.id;
    let items = menu_items(&kind, last_active);
    let chosen = kind.clone();
    let on_select = move |key: String| on_menu(state, &chosen, &key);
    let rule = if kind.deducts_balance {
        "Descuenta saldo"
    } else {
        "No descuenta saldo"
    };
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
                    <p class="text-sm text-ink-muted">{rule}</p>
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
            </div>
            {details}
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
    let cards = types
        .into_iter()
        .map(|kind| view! { <TypeCard kind last_active state/> })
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

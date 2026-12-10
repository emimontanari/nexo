//! "Ver más" of "Mis saldos" (S8 of `odd/tasks/licencias-referencia.md`):
//! the "Tipos de solicitudes" panel on the right, one card per visible
//! type in the company's order (icon, name, "Tiempo utilizado", "Tiempo
//! disponible" or "—"); a card opens that type's balance panel
//! ([`super::balance_panel`]).
//!
//! Admins also get "Administrar": each type that is not archived with its
//! "Activa" switch and its arrows (the console's own controls,
//! [`card_controls`]), "Editar" and "Agregar tipo de licencia", which
//! open the console's type editor. Every write goes through the admin
//! server fns (admin only, checked there); whether the section shows is
//! only the session's role, asked for when the panel opens. A change
//! bumps the page's `refresh`: the cards, this list and the admin list
//! re-fetch.
//!
//! While the company's hours bank is off (Políticas), the hours-bank type
//! has no card for anyone whatever its switch says: its row is tagged
//! "Sin efecto" and links to where the bank is turned on.
//!
//! The editor is a drawer of its own: the panel closes while it is open
//! and comes back when it closes, so only one dialog traps the focus.
//! The open flags, the catalog state and the editor are the page's.

use leptos::prelude::*;

use super::admin::icons::leave_icon;
use super::admin::page::{card_controls, group_ends, CatalogState};
use super::admin::server::admin_leave_types;
use super::admin::types::AdminLeaveType;
use super::balance_panel::{available, focus_later, used};
use super::data::{LeaveBalance, MyBalances};
use super::page::load_error;
use crate::auth::{AuthUser, Role};
use crate::leaves::hours::BANK_CODE;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Drawer, Icon, IconName, Skeleton, SkeletonKind, StatusPill,
    StatusTone,
};

/// Id of the panel (dialog).
const DRAWER_ID: &str = "tipos-solicitudes";
/// Id of the "Ver más" button, where the focus goes back when the button
/// that opened the panel was drawn again meanwhile.
pub(super) const VER_MAS_ID: &str = "vac-ver-mas";
/// The help under "Administrar" (S8).
pub(super) const HELP: &str = "Desactivá los tipos que tu empresa no otorga, como el día de \
     cumpleaños. Las solicitudes anteriores se conservan.";

/// Where the company's hours bank is turned on.
const POLICIES_HREF: &str = "/admin/vacaciones?tab=politicas";

/// Whether the session may manage the types (the server fns check again).
pub(super) fn manages(user: Option<&AuthUser>) -> bool {
    user.is_some_and(|user| user.role == Role::Admin)
}

/// One card per type of `balances`; `choose` gets the code of the one
/// pressed.
#[component]
pub(super) fn TypeSummaryList(
    balances: Vec<LeaveBalance>,
    choose: Callback<String>,
) -> impl IntoView {
    if balances.is_empty() {
        return view! {
            <p class="text-sm text-ink-muted">"Tu organización todavía no cargó tipos de licencia."</p>
        }
        .into_any();
    }
    let cards = balances
        .into_iter()
        .map(|balance| {
            let code = balance.code.clone();
            let left = available(&balance).unwrap_or_else(|| "—".to_owned());
            let figure = |term: &'static str, value: String| {
                view! {
                    <span class="flex flex-col">
                        <span class="text-xs text-ink-muted">{term}</span>
                        <span class="text-sm font-semibold text-ink tabular-nums">{value}</span>
                    </span>
                }
            };
            view! {
                <li>
                    <button
                        type="button"
                        data-tipo=balance.code.clone()
                        aria-haspopup="dialog"
                        class="flex w-full cursor-pointer items-start gap-3 rounded-card border border-line \
                            bg-surface p-4 text-left shadow-card transition-colors hover:bg-surface-muted \
                            focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                        on:click=move |_| choose.run(code.clone())
                    >
                        <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-control bg-brand-50 text-brand-700">
                            <Icon name=leave_icon(&balance.icon) size=24/>
                        </span>
                        <span class="flex min-w-0 flex-1 flex-col gap-2">
                            <span class="text-base font-semibold text-ink">{balance.name.clone()}</span>
                            <span class="grid grid-cols-2 gap-4">
                                {figure("Tiempo utilizado", used(&balance))}
                                {figure("Tiempo disponible", left)}
                            </span>
                        </span>
                        <Icon name=IconName::ChevronRight size=20 class="mt-2.5 shrink-0 text-ink-muted"/>
                    </button>
                </li>
            }
        })
        .collect_view();
    view! {
        <ul data-tipos="lista" aria-label="Tipos de solicitudes" class="flex flex-col gap-3">
            {cards}
        </ul>
    }
    .into_any()
}

/// The admin rows: every type that is not archived (archives stay in the
/// console), with its switch, arrows and "Editar". `bank_off`: the
/// company's hours bank is off, so the hours-bank type has no effect.
#[component]
pub(super) fn ManageList(
    types: Vec<AdminLeaveType>,
    state: CatalogState,
    edit: Callback<AdminLeaveType>,
    bank_off: bool,
) -> impl IntoView {
    let types: Vec<AdminLeaveType> = types.into_iter().filter(|kind| !kind.archived).collect();
    let ends = group_ends(&types);
    let rows = types
        .into_iter()
        .zip(ends)
        .map(|(kind, (first, last))| {
            let controls = card_controls(state, &kind, first, last);
            let name = kind.name.clone();
            let off = (!kind.visible)
                .then(|| view! { <StatusPill tone=StatusTone::Neutral>"Desactivada"</StatusPill> });
            let idle = bank_off && kind.code == BANK_CODE;
            let idle_pill = idle
                .then(|| view! { <StatusPill tone=StatusTone::Warning>"Sin efecto"</StatusPill> });
            let idle_note = idle.then(|| view! {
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
            });
            let (icon, code) = (leave_icon(&kind.icon), kind.code.clone());
            view! {
                <li data-gestion=code class="flex flex-col gap-3 rounded-card border border-line bg-surface p-4">
                    <div class="flex items-center justify-between gap-2">
                        <div class="flex min-w-0 flex-wrap items-center gap-2">
                            <Icon name=icon size=20 class="shrink-0 text-brand-700"/>
                            <span class="text-sm font-semibold text-ink">{name.clone()}</span>
                            {off}
                            {idle_pill}
                        </div>
                        <Button
                            variant=ButtonVariant::Text
                            size=ButtonSize::Sm
                            attr:aria-label=format!("Editar {name}")
                            attr:aria-haspopup="dialog"
                            on:click=move |_| edit.run(kind.clone())
                        >
                            "Editar"
                        </Button>
                    </div>
                    {idle_note}
                    {controls}
                </li>
            }
        })
        .collect_view();
    view! { <ul data-tipos="administrar-lista" class="flex flex-col gap-3">{rows}</ul> }
}

/// "Administrar": the help, the last error, the list and "Agregar tipo de
/// licencia". `to_editor` closes the panel and opens the editor (on a
/// type, or empty). `balances` is the page's: it carries the hours bank
/// only while the company has it on.
#[component]
fn ManageSection(
    state: CatalogState,
    to_editor: Callback<Option<AdminLeaveType>>,
    balances: Resource<Result<MyBalances, ServerFnError>>,
) -> impl IntoView {
    let types = Resource::new(move || state.refresh.get(), |_| admin_leave_types());
    let edit = Callback::new(move |kind: AdminLeaveType| to_editor.run(Some(kind)));
    view! {
        <section
            data-tipos="administrar"
            aria-labelledby="tipos-administrar-title"
            class="flex flex-col gap-3 border-t border-line pt-6"
        >
            <div class="flex flex-wrap items-center justify-between gap-3">
                <h3 id="tipos-administrar-title" class="text-base font-semibold text-ink">"Administrar"</h3>
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    icon=IconName::Plus
                    attr:aria-haspopup="dialog"
                    on:click=move |_| to_editor.run(None)
                >
                    "Agregar tipo de licencia"
                </Button>
            </div>
            <p class="text-sm text-ink-muted">{HELP}</p>
            <div aria-live="polite">
                {move || state.notice.get().map(|text| view! {
                    <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">{text}</p>
                })}
            </div>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                {move || Suspend::new(async move {
                    let bank_off = matches!(balances.await, Ok(data) if data.hours_bank.is_none());
                    match types.await {
                        Ok(types) => view! { <ManageList types state edit bank_off/> }.into_any(),
                        Err(err) => load_error(err).into_any(),
                    }
                })}
            </Transition>
        </section>
    }
}

/// The section for admins only, once the session's role is known.
#[component]
fn AdminArea(
    state: CatalogState,
    to_editor: Callback<Option<AdminLeaveType>>,
    balances: Resource<Result<MyBalances, ServerFnError>>,
) -> impl IntoView {
    let me = Resource::new(|| (), |_| crate::auth::current_user());
    view! {
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                let user = me.await.ok().flatten();
                manages(user.as_ref()).then(|| view! { <ManageSection state to_editor balances/> })
            })}
        </Transition>
    }
}

/// The panel, open while `open` is; `panel` is the page's open balance
/// panel and `state` its catalog state (its `refresh` is the page's).
#[component]
pub(super) fn TypesDrawer(
    open: RwSignal<bool>,
    balances: Resource<Result<MyBalances, ServerFnError>>,
    panel: RwSignal<Option<String>>,
    state: CatalogState,
) -> impl IntoView {
    // The panel closed to let the editor open: it comes back once the
    // editor closes (saved or not).
    let back = RwSignal::new(false);
    Effect::new(move |was: Option<bool>| {
        let now = state.editor.open.get();
        if was == Some(true) && !now && back.get_untracked() {
            back.set(false);
            request_animation_frame(move || {
                open.try_set(true);
            });
        }
        now
    });
    let close = Callback::new(move |()| {
        open.set(false);
        state.notice.set(None);
        // The button that opened the panel may have been drawn again (the
        // cards re-fetched after a change): the focus goes to the new one.
        request_animation_frame(|| {
            let lost = document()
                .active_element()
                .is_none_or(|element| element.tag_name() == "BODY");
            if lost {
                focus_later(VER_MAS_ID.to_owned());
            }
        });
    });
    // A card: this panel closes, then the type's own opens (once the focus
    // is back on "Ver más", so that panel gives it back there).
    let choose = Callback::new(move |code: String| {
        open.set(false);
        request_animation_frame(move || {
            panel.try_set(Some(code));
        });
    });
    let to_editor = Callback::new(move |kind: Option<AdminLeaveType>| {
        back.set(true);
        open.set(false);
        request_animation_frame(move || match kind {
            Some(kind) => state.editor.open_edit(kind),
            None => state.editor.open_new(),
        });
    });
    view! {
        <Drawer open on_close=close title="Tipos de solicitudes" id=DRAWER_ID>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                {move || Suspend::new(async move {
                    match balances.await {
                        Ok(data) => view! { <TypeSummaryList balances=data.balances choose/> }.into_any(),
                        Err(err) => load_error(err).into_any(),
                    }
                })}
            </Transition>
            <AdminArea state to_editor balances/>
        </Drawer>
    }
}

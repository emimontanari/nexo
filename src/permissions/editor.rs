//! The editor of a role (S8, S9, S13 and S14 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T8), after
//! `design/usuarios-roles-ajustes/08-rol-editor.html` and built with
//! [`crate::ui`]: a full-screen page over the shell with the role's name,
//! "De sistema" and the close button, and three tabs in the URL:
//!
//! - **Información básica**: the name and the description, read-only
//!   (system roles are not renamed).
//! - **Asignación**: Líder and Colaborador, the automatic rule and the
//!   people it reaches; Administrador, who has it, adding one from a search
//!   of the company's active people with an account and taking it from one
//!   (asked first; never oneself, never the last one: the server's
//!   refusals are shown as they come).
//! - **Permisos**: the permissions the role may hold, chosen per module in
//!   the picker (`&elegir=<módulo>`), with the unsaved changes and the bar
//!   to discard or save them; Líder's group of people is shown, fixed to
//!   direct reports (S14). Administrador's are all of them, read-only.
//!   While a permission the role may hold is not applied yet (its guards
//!   do not read the model, [`super::Info::applied`]) the tab says so.
//!
//! The editor owns what a refetch must not rebuild (the tab's answers, the
//! messages, the search and the dialogs); the drafts are built from each
//! answer and write nothing when they mount. After every write the tab's
//! data is read again.
//!
//! Unsaved permissions are never dropped silently. The page keeps them per
//! role ([`Pending`]), so switching tabs, Back and Forward (between tabs,
//! between roles, or out of the editor and in again) lose nothing; the
//! close button asks first while there are any ([`Leave`]: "Seguir
//! editando" or "Descartar cambios"). The kit and the settings form have
//! no pattern that stops Back, so the history is never intercepted.

use std::collections::{BTreeMap, BTreeSet};

use leptos::ev::MouseEvent;
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};

use super::catalogue::{Module, Permission, SystemRole};
use super::page::{
    admin_note, editor_href, failure, granted, module_icon, modules_of, note, people_count,
    permission_groups, person_row, picker_href, picker_in, rule_icon, system_tag, PAGE_HREF,
    TAB_ASSIGNMENT, TAB_INFO, TAB_PERMISSIONS,
};
use super::roles::{
    add_administrator, admin_candidates, remove_administrator, role_people, role_permissions,
    roles_overview, save_role_permissions, PeopleWithRole, Person, RoleGrants, RoleSummary,
};
use crate::attendance::clock::refusal_text;
use crate::ui::drawer::DrawerSide;
use crate::ui::{
    keep_shell_inert, use_active_tab, Avatar, AvatarSize, Button, ButtonVariant, Dialog,
    DialogFooter, Drawer, DrawerFooter, Icon, IconButton, IconName, SearchInput, Skeleton,
    SkeletonKind, StatusPill, StatusTone, Tab, Tabs, TextAreaField, TextField, ToastRegion, Toasts,
};

/// The notice of the Permisos tab while the guards do not read the model.
pub const NOT_ENFORCED: &str = "Estos permisos todavía no se aplican en la app: se activan en la \
     próxima actualización. Lo que guardes acá queda listo para ese momento.";
/// The save bar without changes.
pub const NO_CHANGES: &str = "No hay cambios sin guardar.";
/// Líder's group of people (S14): direct reports, fixed.
pub const DIRECT_REPORTS: &str = "Reportes directos";
/// What "Reportes directos" means.
pub const DIRECT_REPORTS_HELP: &str = "Las personas que tienen a este líder como jefe directo.";
/// The refusal of oneself, in the row (the design's words).
pub const NOT_YOURSELF: &str = "No podés quitarte el rol a vos";

/// Classes of a tab's title (`<h2>`, 24/700 as in the design).
const TITLE: &str = "text-2xl font-bold text-ink";

/// The tabs of the editor.
pub fn editor_tabs() -> Vec<Tab> {
    vec![
        Tab::new(TAB_INFO, "Información básica"),
        Tab::new(TAB_ASSIGNMENT, "Asignación"),
        Tab::new(TAB_PERMISSIONS, "Permisos"),
    ]
}

/// The notice of the Permisos tab, unless every permission of the role is
/// applied ([`SystemRole::applied`]).
pub fn enforcement_notice(enforced: bool) -> Option<AnyView> {
    (!enforced).then(|| {
        view! {
            <p role="note" data-roles="aviso" class="flex items-start gap-2 rounded-control bg-info-subtle px-4 py-3 text-sm text-info-fg">
                <Icon name=IconName::Info size=16 class="mt-0.5 shrink-0"/>
                <span>{NOT_ENFORCED}</span>
            </p>
        }
        .into_any()
    })
}

/// The permissions chosen and not saved yet, per role. The roles page owns
/// it, so neither a tab switch (which rebuilds the Permisos tab) nor Back
/// and Forward lose them; only "Descartar", a save and "Descartar cambios"
/// do. Written by those actions and "Aplicar", never when a tab mounts.
#[derive(Clone, Copy)]
pub struct Pending(RwSignal<BTreeMap<SystemRole, BTreeSet<Permission>>>);

impl Default for Pending {
    fn default() -> Self {
        Self(RwSignal::new(BTreeMap::new()))
    }
}

impl Pending {
    /// What `role` has chosen and not saved, if anything.
    pub fn get(self, role: SystemRole) -> Option<BTreeSet<Permission>> {
        self.0.with_untracked(|pending| pending.get(&role).cloned())
    }

    /// Whether `role` has unsaved changes.
    pub fn has(self, role: SystemRole) -> bool {
        self.0.with_untracked(|pending| pending.contains_key(&role))
    }

    /// `chosen` is what `role` would save over `saved`: pending unless
    /// they are the same.
    fn keep(self, role: SystemRole, chosen: &BTreeSet<Permission>, saved: &BTreeSet<Permission>) {
        self.0.update(|pending| {
            if chosen == saved {
                pending.remove(&role);
            } else {
                pending.insert(role, chosen.clone());
            }
        });
    }

    /// `role`'s changes are dropped.
    pub fn forget(self, role: SystemRole) {
        self.0.try_update(|pending| {
            pending.remove(&role);
        });
    }

    /// `sent` was stored for `role`: no longer pending, unless the choice
    /// changed meanwhile.
    pub fn stored(self, role: SystemRole, sent: &BTreeSet<Permission>) {
        self.0.try_update(|pending| {
            if pending.get(&role) == Some(sent) {
                pending.remove(&role);
            }
        });
    }
}

/// The title of the question before closing with unsaved changes.
pub const LEAVE_TITLE: &str = "Tenés cambios sin guardar";

/// What the question says of `role`.
pub fn leave_text(role: SystemRole) -> String {
    format!(
        "Los cambios en los permisos del rol {} todavía no se guardaron. Si cerrás el editor, \
         se pierden.",
        role.label()
    )
}

/// Closing the editor of `role`: with unsaved changes it asks first.
#[derive(Clone, Copy)]
pub struct Leave {
    pub role: SystemRole,
    pub pending: Pending,
    /// "Tenés cambios sin guardar" is asking.
    pub asking: RwSignal<bool>,
}

impl Leave {
    pub fn new(role: SystemRole, pending: Pending) -> Self {
        Self {
            role,
            pending,
            asking: RwSignal::new(false),
        }
    }

    /// The close button was pressed: whether it may close now. With
    /// unsaved changes the editor stays and asks.
    pub fn closing(self) -> bool {
        if self.pending.has(self.role) {
            self.asking.set(true);
            false
        } else {
            true
        }
    }

    /// "Seguir editando": the editor stays as it was.
    pub fn keep_editing(self) {
        self.asking.set(false);
    }

    /// "Descartar cambios": the changes are dropped; where the editor goes.
    pub fn discard(self) -> &'static str {
        self.pending.forget(self.role);
        self.asking.set(false);
        PAGE_HREF
    }
}

/// "Tenés cambios sin guardar": "Seguir editando" (the safe answer) or
/// "Descartar cambios".
#[component]
pub fn LeaveDialog(leave: Leave, #[prop(into)] on_discard: Callback<()>) -> impl IntoView {
    view! {
        <Dialog
            open=Signal::derive(move || leave.asking.get())
            on_close=move |()| leave.keep_editing()
            title=LEAVE_TITLE.to_owned()
            id="rol-salir"
        >
            <p>{leave_text(leave.role)}</p>
            <DialogFooter slot>
                <Button
                    variant=ButtonVariant::Text
                    attr:data-autofocus=""
                    on:click=move |_| leave.keep_editing()
                >
                    "Seguir editando"
                </Button>
                <Button variant=ButtonVariant::Danger on:click=move |_| on_discard.run(())>
                    "Descartar cambios"
                </Button>
            </DialogFooter>
        </Dialog>
    }
}

/// The editor of `role`, over the shell: its header, the tabs and the
/// panel of the tab in the URL.
#[component]
pub fn RoleEditor(role: SystemRole, pending: Pending) -> impl IntoView {
    keep_shell_inert();
    let active = use_active_tab("tab", &editor_tabs());
    let toasts = Toasts::new();
    // Bumped after every write: the tab reads its data again.
    let refresh = RwSignal::new(0u64);
    let admin = AdminUi::new(refresh, toasts);
    let leave = Leave::new(role, pending);
    let navigate = use_navigate();
    let discard = Callback::new(move |()| navigate(leave.discard(), Default::default()));
    let panel = move || match active.get().as_str() {
        TAB_ASSIGNMENT => view! { <AssignmentPanel role refresh admin/> }.into_any(),
        TAB_PERMISSIONS => view! { <PermissionsPanel role refresh toasts pending/> }.into_any(),
        _ => info_panel(role),
    };
    view! {
        <section
            data-roles="editor"
            aria-labelledby="rol-editor-titulo"
            class="fixed inset-0 z-50 flex flex-col overflow-y-auto bg-canvas"
        >
            <header class="sticky top-0 z-30 flex h-topbar shrink-0 items-center gap-3 border-b border-line bg-surface pr-4 pl-6">
                <h1 id="rol-editor-titulo" class="text-2xl font-bold text-ink">{role.label()}</h1>
                {system_tag()}
                <span class="flex-1"></span>
                <IconButton
                    icon=IconName::X
                    label="Cerrar el editor"
                    variant=ButtonVariant::Text
                    href=PAGE_HREF
                    on:click=move |ev: MouseEvent| {
                        if !leave.closing() {
                            ev.prevent_default();
                        }
                    }
                />
            </header>
            <div class="flex-1 px-6 pt-6 pb-28">
                <div class="mx-auto flex w-full max-w-4xl flex-col gap-6">
                    <Tabs tabs=editor_tabs() label="Secciones del rol" panel_id="rol-editor-panel"/>
                    <div
                        id="rol-editor-panel"
                        role="tabpanel"
                        aria-labelledby=move || format!("tab-tab-{}", active.get())
                        class="flex flex-col gap-5"
                    >
                        {panel}
                    </div>
                </div>
            </div>
            <RemoveDialog ui=admin/>
            <LeaveDialog leave on_discard=discard/>
            <ToastRegion toasts/>
        </section>
    }
}

// ---------------------------------------------------------------------------
// Información básica
// ---------------------------------------------------------------------------

/// The name and the description, read-only.
pub fn info_panel(role: SystemRole) -> AnyView {
    let changeable = if role.editable() {
        "Lo que sí podés cambiar son sus permisos."
    } else {
        "Lo que sí podés cambiar es quién lo tiene."
    };
    view! {
        <h2 class=TITLE>"Información básica"</h2>
        <TextField
            label="Nombre del rol"
            value=RwSignal::new(role.label().to_owned())
            id="rol-nombre"
            disabled=true
        />
        <TextAreaField
            label="Descripción"
            value=RwSignal::new(role.description().to_owned())
            id="rol-descripcion"
            rows=3
            disabled=true
        />
        {note(
            IconName::Lock,
            view! { "Los roles de sistema no se renombran ni cambian su descripción. " {changeable} }
                .into_any(),
        )}
    }
    .into_any()
}

// ---------------------------------------------------------------------------
// Asignación
// ---------------------------------------------------------------------------

/// What the Asignación tab of Administrador remembers above the list a
/// refetch rebuilds: the search, the removal being asked and the messages.
#[derive(Clone, Copy)]
pub struct AdminUi {
    pub search: RwSignal<String>,
    /// The answer for what is typed: who may be added, or why not.
    pub candidates: RwSignal<Option<Result<Vec<Person>, String>>>,
    /// The administrator whose removal is being asked.
    pub removing: RwSignal<Option<Person>>,
    pub busy: RwSignal<bool>,
    /// Why the last add did not go through.
    pub add_failed: RwSignal<Option<String>>,
    /// Why the last removal did not go through (shown in its dialog).
    pub remove_failed: RwSignal<Option<String>>,
    /// Lists people in a dialog (Líder and Colaborador).
    pub listing: RwSignal<bool>,
    pub refresh: RwSignal<u64>,
    pub toasts: Toasts,
}

/// Whether a write may start: none is under way and it has what it needs.
pub fn may_write(busy: bool, ready: bool) -> bool {
    !busy && ready
}

/// Whether the candidates answered for `asked` are still the ones to show:
/// the search (`None` once the editor is gone) still holds it.
pub fn still_asked(now: Option<&str>, asked: &str) -> bool {
    now == Some(asked)
}

/// What the answer of a write shows.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It went through: the toast.
    Toast(String),
    /// Why not, shown where it was asked.
    Refusal(String),
}

fn outcome<T>(result: &Result<T, ServerFnError>, done: impl FnOnce() -> String) -> Outcome {
    match result {
        Ok(_) => Outcome::Toast(done()),
        Err(err) => Outcome::Refusal(refusal_text(err)),
    }
}

/// The answer of making `name` an administrator.
pub fn add_outcome(name: &str, result: &Result<(), ServerFnError>) -> Outcome {
    outcome(result, || format!("{name} ahora es Administrador."))
}

/// The answer of taking the role from `name`.
pub fn remove_outcome(name: &str, result: &Result<(), ServerFnError>) -> Outcome {
    outcome(result, || format!("{name} ya no es Administrador."))
}

/// The answer of saving `role`'s permissions.
pub fn save_outcome<T>(role: SystemRole, result: &Result<T, ServerFnError>) -> Outcome {
    outcome(result, || {
        format!("Guardamos los permisos de {}.", role.label())
    })
}

impl AdminUi {
    pub fn new(refresh: RwSignal<u64>, toasts: Toasts) -> Self {
        Self {
            search: RwSignal::new(String::new()),
            candidates: RwSignal::new(None),
            removing: RwSignal::new(None),
            busy: RwSignal::new(false),
            add_failed: RwSignal::new(None),
            remove_failed: RwSignal::new(None),
            listing: RwSignal::new(false),
            refresh,
            toasts,
        }
    }

    /// `text` was typed: the last add's refusal no longer applies, and an
    /// empty search closes the options. Whether to ask who matches it.
    pub fn typed(self, text: &str) -> bool {
        self.add_failed.set(None);
        if text.trim().is_empty() {
            self.candidates.set(None);
            false
        } else {
            true
        }
    }

    /// `text` was typed (the input wrote it to `search`): who may be added
    /// for it (only the answer for what is still typed is kept).
    fn look_up(self, text: String) {
        if !self.typed(&text) {
            return;
        }
        leptos::task::spawn_local(async move {
            let answer = admin_candidates(text.clone())
                .await
                .map_err(|err| refusal_text(&err));
            if still_asked(self.search.try_get_untracked().as_deref(), &text) {
                self.candidates.try_set(Some(answer));
            }
        });
    }

    /// Makes `person` an administrator; the list is read again.
    fn add(self, person: Person) {
        if !may_write(self.busy.get_untracked(), true) {
            return;
        }
        self.busy.set(true);
        self.add_failed.set(None);
        leptos::task::spawn_local(async move {
            let result = add_administrator(person.user_id).await;
            // The editor may be gone when the answer arrives.
            if self.busy.try_set(false).is_some() {
                return;
            }
            match add_outcome(&person.name, &result) {
                Outcome::Toast(text) => {
                    self.search.set(String::new());
                    self.candidates.set(None);
                    self.toasts.push(text, None);
                    self.refresh.update(|n| *n += 1);
                }
                Outcome::Refusal(text) => self.add_failed.set(Some(text)),
            }
        });
    }

    /// Asks before taking the role from `person`.
    fn ask(self, person: Person) {
        self.remove_failed.set(None);
        self.removing.set(Some(person));
    }

    fn close(self) {
        if !self.busy.get_untracked() {
            self.removing.set(None);
        }
    }

    /// Takes the role from the one being asked; the list is read again.
    fn remove(self) {
        let asked = self.removing.get_untracked();
        if !may_write(self.busy.get_untracked(), asked.is_some()) {
            return;
        }
        let Some(person) = asked else {
            return;
        };
        self.busy.set(true);
        self.remove_failed.set(None);
        leptos::task::spawn_local(async move {
            let result = remove_administrator(person.user_id).await;
            if self.busy.try_set(false).is_some() {
                return;
            }
            match remove_outcome(&person.name, &result) {
                Outcome::Toast(text) => {
                    self.removing.set(None);
                    self.toasts.push(text, None);
                    self.refresh.update(|n| *n += 1);
                }
                Outcome::Refusal(text) => self.remove_failed.set(Some(text)),
            }
        });
    }
}

/// The Asignación tab, once its people arrive.
#[component]
fn AssignmentPanel(role: SystemRole, refresh: RwSignal<u64>, admin: AdminUi) -> impl IntoView {
    let data = Resource::new(move || refresh.get(), move |_| role_people(role));
    let fallback = || {
        view! {
            <h2 class=TITLE>"Asignación"</h2>
            <Skeleton kind=SkeletonKind::Card class="h-40"/>
        }
    };
    view! {
        <Transition fallback>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(people) if role.editable() => automatic(role, people, admin),
                    Ok(people) => view! { <AdminAssignment people ui=admin/> }.into_any(),
                    Err(err) => failure(&err),
                }
            })}
        </Transition>
    }
}

/// Líder and Colaborador: the rule, a pill and the people it reaches (in a
/// dialog).
pub fn automatic(role: SystemRole, people: PeopleWithRole, ui: AdminUi) -> AnyView {
    let (icon, title, text) = super::page::criterion(role);
    let text = if role == SystemRole::Leader {
        format!("{text} Para cambiarlo, cambiá el jefe directo en el perfil de la persona.")
    } else {
        text.to_owned()
    };
    let total = people.total;
    let open = (total > 0).then(|| {
        let label = if total == 1 {
            "Ver a la persona".to_owned()
        } else {
            format!("Ver las {total} personas")
        };
        view! {
            <Button variant=ButtonVariant::Outline icon=IconName::Users on:click=move |_| ui.listing.set(true)>
                {label}
            </Button>
        }
    });
    let shown = people.people.len();
    let listed = StoredValue::new(people.people);
    let rows = move || {
        listed.with_value(|people| {
            people
                .iter()
                .map(|person| person_row(person, role == SystemRole::Leader, None))
                .collect_view()
        })
    };
    let more = move || super::page::more_people(total, shown);
    view! {
        <div class="flex items-center justify-between gap-4">
            <h2 class=TITLE>"Asignación"</h2>
            {open}
        </div>
        <div data-roles="regla" class="flex items-center gap-4 rounded-card border border-line bg-surface px-5 py-4 shadow-card">
            {rule_icon(icon)}
            <div class="min-w-0 flex-1">
                <b class="font-semibold text-ink">{title}</b>
                <p class="text-sm text-ink-muted">{text}</p>
            </div>
            <StatusPill tone=StatusTone::Info>"Asignación automática"</StatusPill>
        </div>
        <Dialog
            open=Signal::derive(move || ui.listing.get())
            on_close=move |()| ui.listing.set(false)
            title=format!("Personas con el rol {} ({total})", role.label())
            id="rol-personas"
        >
            <ul data-roles="personas">{rows}{more}</ul>
            <DialogFooter slot>
                <Button attr:data-autofocus="" on:click=move |_| ui.listing.set(false)>"Cerrar"</Button>
            </DialogFooter>
        </Dialog>
    }
    .into_any()
}

/// Administrador: who has it, the search to add one and "Quitar".
#[component]
pub fn AdminAssignment(people: PeopleWithRole, ui: AdminUi) -> impl IntoView {
    let (icon, title, _) = super::page::criterion(SystemRole::Admin);
    let rows = people
        .people
        .iter()
        .map(|person| {
            let end = if person.you {
                view! { <span class="shrink-0 text-sm text-ink-muted">{NOT_YOURSELF}</span> }
                    .into_any()
            } else {
                let asked = person.clone();
                view! {
                    <Button
                        variant=ButtonVariant::Text
                        icon=IconName::UserX
                        attr:aria-label=format!("Quitar el rol de Administrador a {}", person.name)
                        on:click=move |_| ui.ask(asked.clone())
                    >
                        "Quitar"
                    </Button>
                }
                .into_any()
            };
            person_row(person, false, Some(end))
        })
        .collect_view();
    view! {
        <h2 class=TITLE>"Asignación"</h2>
        <div class="rounded-card border border-line bg-surface shadow-card">
            <div data-roles="regla" class="flex items-center gap-4 px-5 py-4">
                {rule_icon(icon)}
                <div class="min-w-0 flex-1">
                    <b class="font-semibold text-ink">{title}</b>
                    <p class="text-sm text-ink-muted">
                        "Las personas que agregues pueden entrar a la consola con todos los permisos. \
                         Siempre tiene que quedar al menos un administrador."
                    </p>
                </div>
                <StatusPill tone=StatusTone::Neutral>{people_count(people.total)}</StatusPill>
            </div>
            <AddAdministrator ui/>
            <ul data-roles="personas" class="border-t border-line px-5">{rows}</ul>
        </div>
    }
}

/// The options of the search: who may be made Administrador, or why not.
pub fn candidate_options(answer: Result<Vec<Person>, String>, ui: AdminUi) -> AnyView {
    match answer {
        Ok(people) if people.is_empty() => view! {
            <p class="px-3 py-2 text-sm text-ink-muted">"No hay personas que coincidan."</p>
        }
        .into_any(),
        Ok(people) => people
            .into_iter()
            .map(|person| {
                let name = person.name.clone();
                let detail = (!person.detail.is_empty()).then(|| {
                    view! { <small class="block truncate text-sm text-ink-muted">{person.detail.clone()}</small> }
                });
                view! {
                    <button
                        type="button"
                        role="option"
                        aria-selected="false"
                        class="flex w-full items-center gap-3 px-3 py-2 text-left hover:bg-surface-muted focus-visible:bg-surface-muted"
                        on:click=move |_| ui.add(person.clone())
                    >
                        <Avatar name=name.clone() size=AvatarSize::Sm decorative=true/>
                        <span class="min-w-0">
                            <span class="block font-medium text-ink">{name}</span>
                            {detail}
                        </span>
                    </button>
                }
            })
            .collect_view()
            .into_any(),
        Err(message) => view! {
            <p role="alert" class="px-3 py-2 text-sm text-danger-fg">{message}</p>
        }
        .into_any(),
    }
}

/// "Agregar administrador": a search of who may be one, and its options.
#[component]
fn AddAdministrator(ui: AdminUi) -> impl IntoView {
    let open = move || {
        ui.search.with(|text| !text.trim().is_empty()) && ui.candidates.with(Option::is_some)
    };
    view! {
        <div data-roles="agregar" class="relative px-5 pb-5">
            <span id="rol-agregar-etiqueta" class="mb-1.5 block text-sm font-medium text-ink">
                "Agregar administrador"
            </span>
            <label class="relative block">
                <span class="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-ink-muted">
                    <Icon name=IconName::Search size=20/>
                </span>
                <input
                    type="search"
                    id="rol-agregar"
                    role="combobox"
                    autocomplete="off"
                    placeholder="Buscar por nombre o email"
                    aria-labelledby="rol-agregar-etiqueta"
                    aria-controls="rol-agregar-opciones"
                    aria-expanded=move || if open() { "true" } else { "false" }
                    disabled=move || ui.busy.get()
                    value=ui.search.get_untracked()
                    bind:value=ui.search
                    on:input=move |ev| ui.look_up(event_target_value(&ev))
                    class="h-11.5 w-full rounded-control border border-line-strong bg-surface pr-3 pl-10 text-base text-ink placeholder:text-ink-subtle focus:outline-2 focus:outline-offset-0 focus:outline-brand-600"
                />
            </label>
            {move || {
                open().then(|| {
                    let answer = ui.candidates.get().unwrap_or(Ok(Vec::new()));
                    view! {
                        <div
                            id="rol-agregar-opciones"
                            role="listbox"
                            aria-labelledby="rol-agregar-etiqueta"
                            class="absolute inset-x-5 top-full z-40 -mt-4 flex max-h-72 flex-col overflow-y-auto rounded-control border border-line bg-surface py-1 shadow-overlay"
                        >
                            {candidate_options(answer, ui)}
                        </div>
                    }
                })
            }}
            {move || ui.add_failed.get().map(|message| view! {
                <p role="alert" class="mt-2 flex items-center gap-2 text-sm text-danger-fg">
                    <Icon name=IconName::CircleAlert size=16 class="shrink-0"/>
                    {message}
                </p>
            })}
        </div>
    }
}

/// "¿Quitarle el rol de Administrador a …?", with the server's refusal.
#[component]
pub fn RemoveDialog(ui: AdminUi) -> impl IntoView {
    let title = Signal::derive(move || {
        ui.removing.with(|person| {
            person
                .as_ref()
                .map(|person| format!("¿Quitarle el rol de Administrador a {}?", person.name))
                .unwrap_or_default()
        })
    });
    let busy = Signal::derive(move || ui.busy.get());
    view! {
        <Dialog
            open=Signal::derive(move || ui.removing.with(Option::is_some))
            on_close=move |()| ui.close()
            title=title
            id="rol-quitar"
        >
            <p>
                "Deja de entrar a la consola. Sigue en Nexo con sus otros roles: Colaborador y, si \
                 tiene equipo, Líder."
            </p>
            {move || ui.remove_failed.get().map(|message| view! {
                <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p>
            })}
            <DialogFooter slot>
                <Button
                    variant=ButtonVariant::Text
                    disabled=busy
                    attr:data-autofocus=""
                    on:click=move |_| ui.close()
                >
                    "Cancelar"
                </Button>
                <Button
                    variant=ButtonVariant::Danger
                    icon=IconName::UserX
                    disabled=busy
                    on:click=move |_| ui.remove()
                >
                    "Quitar"
                </Button>
            </DialogFooter>
        </Dialog>
    }
}

// ---------------------------------------------------------------------------
// Permisos
// ---------------------------------------------------------------------------

/// The draft of an editable role's permissions and what it last stored.
#[derive(Clone, Copy)]
pub struct Draft {
    pub role: SystemRole,
    /// What the server stored.
    pub saved: StoredValue<BTreeSet<Permission>>,
    /// What the editor would save.
    pub chosen: RwSignal<BTreeSet<Permission>>,
    /// The picker's choice while it is open; `None` is "as `chosen`".
    pub picking: RwSignal<Option<BTreeSet<Permission>>>,
    /// How many people have the role (`None` when it could not be read).
    pub members: Option<u64>,
    pub busy: RwSignal<bool>,
    /// Why the last save did not go through.
    pub failed: RwSignal<Option<String>>,
    /// The page's unsaved changes, which outlive this draft.
    pub pending: Pending,
}

impl Draft {
    /// A draft over `grants` with the role's unsaved changes in `pending`
    /// (read, not written).
    pub fn new(grants: &RoleGrants, members: Option<u64>, pending: Pending) -> Self {
        let saved: BTreeSet<Permission> = granted(grants).into_iter().collect();
        let chosen = pending.get(grants.role).unwrap_or_else(|| saved.clone());
        Self {
            role: grants.role,
            chosen: RwSignal::new(chosen),
            saved: StoredValue::new(saved),
            picking: RwSignal::new(None),
            members,
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            pending,
        }
    }

    /// Chosen and not stored, in catalogue order.
    pub fn added(self) -> Vec<Permission> {
        self.chosen.with(|chosen| {
            self.saved
                .with_value(|saved| chosen.difference(saved).copied().collect())
        })
    }

    /// Stored and no longer chosen, in catalogue order.
    pub fn removed(self) -> Vec<Permission> {
        self.chosen.with(|chosen| {
            self.saved
                .with_value(|saved| saved.difference(chosen).copied().collect())
        })
    }

    /// Whether anything differs from what is stored.
    pub fn dirty(self) -> bool {
        self.chosen
            .with(|chosen| self.saved.with_value(|saved| chosen != saved))
    }

    /// What the picker shows as chosen.
    pub fn picked(self) -> BTreeSet<Permission> {
        self.picking.get().unwrap_or_else(|| self.chosen.get())
    }

    /// Changes the picker's choice with `change`.
    fn pick(self, change: impl FnOnce(&mut BTreeSet<Permission>)) {
        let mut set = self
            .picking
            .get_untracked()
            .unwrap_or_else(|| self.chosen.get_untracked());
        change(&mut set);
        self.picking.set(Some(set));
    }

    /// Checks or unchecks `permission` in the picker; a locked one
    /// ([`super::Info::locked`]) stays as it is.
    pub fn toggle(self, permission: Permission) {
        if locked(self.role, permission) {
            return;
        }
        self.pick(|set| {
            if !set.remove(&permission) {
                set.insert(permission);
            }
        });
    }

    /// "Seleccionar todo" of `module` in the picker: all of it, or none
    /// (but the locked ones) when all of it was chosen.
    pub fn toggle_module(self, module: Module) {
        let all = module_permissions(self.role, module);
        let role = self.role;
        self.pick(|set| {
            if all.iter().all(|p| set.contains(p)) {
                for permission in all.iter().filter(|p| !locked(role, **p)) {
                    set.remove(permission);
                }
            } else {
                set.extend(all.iter().copied());
            }
        });
    }

    /// "Aplicar": the picker's choice becomes the draft (not saved yet).
    pub fn apply(self) {
        if let Some(set) = self.picking.get_untracked() {
            self.saved
                .with_value(|saved| self.pending.keep(self.role, &set, saved));
            self.chosen.set(set);
        }
        self.picking.set(None);
    }

    /// "Descartar": back to what is stored.
    pub fn discard(self) {
        self.pending.forget(self.role);
        self.chosen.set(self.saved.get_value());
        self.picking.set(None);
        self.failed.set(None);
    }

    /// The keys a save sends.
    pub fn keys(self) -> Vec<String> {
        self.chosen.with_untracked(|chosen| {
            chosen
                .iter()
                .map(|permission| permission.key().to_owned())
                .collect()
        })
    }
}

/// Whether `role` always holds `permission`: Colaborador's locked ones
/// ([`super::Info::locked`]), shown checked and disabled.
pub fn locked(role: SystemRole, permission: Permission) -> bool {
    role == SystemRole::Collaborator && permission.info().locked.is_some()
}

/// The permissions of `module` that `role` may hold, in catalogue order.
pub fn module_permissions(role: SystemRole, module: Module) -> Vec<Permission> {
    Permission::all()
        .filter(|p| p.info().module == module && p.may_be_held_by(role))
        .collect()
}

/// "Cambios sin guardar: afectan a las 9 personas con el rol Líder."; with
/// no count (`None`, it could not be read) or nobody, only the first words.
pub fn unsaved(role: SystemRole, members: Option<u64>) -> String {
    match members {
        None | Some(0) => "Cambios sin guardar.".to_owned(),
        Some(1) => format!(
            "Cambios sin guardar: afectan a la persona con el rol {}.",
            role.label()
        ),
        Some(n) => format!(
            "Cambios sin guardar: afectan a las {n} personas con el rol {}.",
            role.label()
        ),
    }
}

/// Saves the draft; the tab reads its data again.
fn save(draft: Draft, refresh: RwSignal<u64>, toasts: Toasts) {
    if !may_write(draft.busy.get_untracked(), untrack(|| draft.dirty())) {
        return;
    }
    let sent = draft.chosen.get_untracked();
    let keys = draft.keys();
    let role = draft.role;
    draft.busy.set(true);
    draft.failed.set(None);
    leptos::task::spawn_local(async move {
        let result = save_role_permissions(role, keys).await;
        if result.is_ok() {
            // The page outlives the tab: what was stored is not pending.
            draft.pending.stored(role, &sent);
        }
        // The tab may be gone when the answer arrives.
        if draft.busy.try_set(false).is_some() {
            return;
        }
        match save_outcome(role, &result) {
            Outcome::Toast(text) => {
                toasts.push(text, None);
                refresh.update(|n| *n += 1);
            }
            Outcome::Refusal(text) => draft.failed.set(Some(text)),
        }
    });
}

/// How many people have `role`, from the roles' overview (`None` when it
/// could not be read: only the unsaved-changes line uses it).
pub fn members_of(
    overview: Result<Vec<RoleSummary>, ServerFnError>,
    role: SystemRole,
) -> Option<u64> {
    overview
        .ok()?
        .into_iter()
        .find(|row| row.role == role)
        .map(|row| row.members)
}

/// The Permisos tab: the notice, the title and the role's permissions once
/// they arrive.
#[component]
fn PermissionsPanel(
    role: SystemRole,
    refresh: RwSignal<u64>,
    toasts: Toasts,
    pending: Pending,
) -> impl IntoView {
    let data = Resource::new(
        move || refresh.get(),
        move |_| async move {
            let grants = role_permissions(role).await?;
            // Read on its own: a failure only drops the count.
            let members = members_of(roles_overview().await, role);
            Ok::<_, ServerFnError>((grants, members))
        },
    );
    let notice = role.editable().then(|| enforcement_notice(role.applied()));
    view! {
        {notice}
        <h2 class=TITLE>"Permisos"</h2>
        <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="h-64"/> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok((grants, members)) if grants.editable => {
                        let draft = Draft::new(&grants, members, pending);
                        view! { <EditablePermissions draft refresh toasts/> }.into_any()
                    }
                    Ok((grants, _)) => fixed_permissions(&grants),
                    Err(err) => failure(&err),
                }
            })}
        </Transition>
    }
}

/// Administrador's permissions: every one, read-only, without a save.
pub fn fixed_permissions(grants: &RoleGrants) -> AnyView {
    let all = granted(grants);
    view! {
        {admin_note()}
        <div data-roles="permisos" class="flex flex-col gap-5">{permission_groups(&all)}</div>
    }
    .into_any()
}

/// The card of an editable role's permissions, its save bar and its
/// picker.
#[component]
pub fn EditablePermissions(draft: Draft, refresh: RwSignal<u64>, toasts: Toasts) -> impl IntoView {
    let role = draft.role;
    let (title, text) = if role == SystemRole::Leader {
        (
            "Específicos",
            "Les da a las personas con este rol permisos sobre su equipo.",
        )
    } else {
        (
            "Generales",
            "Lo que cada persona puede hacer con su propia información y en los espacios de toda \
             la organización.",
        )
    };
    let first = modules_of(role)
        .first()
        .copied()
        .unwrap_or(Module::Vacaciones);
    let count = move || draft.chosen.with(BTreeSet::len);
    let changes = move || {
        let added = draft.added().into_iter().map(|p| (p, true));
        let removed = draft.removed().into_iter().map(|p| (p, false));
        added
            .chain(removed)
            .map(|(permission, adds)| {
                let info = permission.info();
                let (icon, said) = if adds {
                    (IconName::Plus, "Se agrega: ")
                } else {
                    (IconName::X, "Se quita: ")
                };
                view! {
                    <li class="flex items-center gap-2 text-sm font-medium text-warning-fg">
                        <Icon name=icon size=16 class="shrink-0"/>
                        <span>
                            <span class="sr-only">{said}</span>
                            {format!("{} ({}), sin guardar.", info.label, info.module.label())}
                        </span>
                    </li>
                }
            })
            .collect_view()
    };
    let scope = (role == SystemRole::Leader).then(|| {
        view! {
            <div data-roles="alcance" class="flex flex-col gap-3 border-t border-line p-5">
                <div class="flex items-center gap-3">
                    {step_mark()}
                    <b id="rol-alcance" class="flex-1 font-semibold text-ink">"Grupo de colaboradores"</b>
                </div>
                <div
                    role="group"
                    aria-labelledby="rol-alcance"
                    class="flex items-center gap-3 rounded-control border border-line bg-surface-muted px-3 py-2.5"
                >
                    <span class="min-w-0 flex-1">
                        <span class="block font-medium text-ink">{DIRECT_REPORTS}</span>
                        <small class="block text-sm text-ink-muted">{DIRECT_REPORTS_HELP}</small>
                    </span>
                    <Icon name=IconName::Lock size=16 class="shrink-0 text-ink-muted"/>
                </div>
            </div>
        }
    });
    let tags = move || {
        draft
            .chosen
            .get()
            .into_iter()
            .map(|p| {
                view! {
                    <li class="rounded-pill bg-surface-muted px-2.5 py-0.5 text-xs font-semibold text-ink-muted">
                        {p.info().label}
                    </li>
                }
            })
            .collect_view()
    };
    let tags = (role == SystemRole::Collaborator).then_some(tags);
    view! {
        <div data-roles="permisos" class="rounded-card border border-line bg-surface shadow-card">
            <div class="p-5">
                <b class="font-semibold text-ink">{title}</b>
                <p class="text-sm text-ink-muted">{text}</p>
            </div>
            <div class="flex flex-col gap-3 border-t border-line p-5">
                <div class="flex items-center gap-3">
                    {step_mark()}
                    <b class="flex-1 font-semibold text-ink">"Seleccioná los permisos"</b>
                    <span
                        data-roles="elegidos"
                        class="min-w-5 rounded-pill bg-brand-600 px-1.5 text-center text-xs font-semibold tabular-nums text-on-brand"
                    >
                        {count}
                        <span class="sr-only">" permisos elegidos"</span>
                    </span>
                </div>
                <Button variant=ButtonVariant::Outline href=picker_href(role, first) class="w-full">
                    "Elegir permisos"
                    <Icon name=IconName::ChevronRight size=16/>
                </Button>
                <ul data-roles="cambios" class="flex flex-col gap-1">{changes}</ul>
                {tags.map(|tags| view! { <ul class="flex flex-wrap gap-2">{tags}</ul> })}
            </div>
            {scope}
        </div>
        {save_bar(draft, refresh, toasts)}
        <PermissionPicker draft/>
    }
}

/// The check of a step of the card.
fn step_mark() -> AnyView {
    view! {
        <span aria-hidden="true" class="inline-flex size-8 shrink-0 items-center justify-center rounded-pill border-2 border-brand-600 text-brand-600">
            <Icon name=IconName::Check size=16/>
        </span>
    }
    .into_any()
}

/// The bar fixed at the bottom: what changed, "Descartar" and "Guardar
/// cambios".
fn save_bar(draft: Draft, refresh: RwSignal<u64>, toasts: Toasts) -> AnyView {
    let message = move || {
        match draft.failed.get() {
        Some(failed) => view! {
            <span role="alert" data-roles="estado" class="flex items-center gap-2 text-sm font-medium text-danger-fg">
                <Icon name=IconName::CircleAlert size=16 class="shrink-0"/>
                {failed}
            </span>
        }
        .into_any(),
        None if draft.dirty() => view! {
            <span role="status" data-roles="estado" class="flex items-center gap-2 text-sm font-medium text-warning-fg">
                <Icon name=IconName::CircleAlert size=16 class="shrink-0"/>
                {unsaved(draft.role, draft.members)}
            </span>
        }
        .into_any(),
        None => view! {
            <span data-roles="estado" class="text-sm text-ink-muted">{NO_CHANGES}</span>
        }
        .into_any(),
    }
    };
    let unchanged = Signal::derive(move || !draft.dirty() || draft.busy.get());
    view! {
        <div
            role="region"
            aria-label="Guardar permisos"
            data-roles="barra"
            class="fixed inset-x-0 bottom-0 z-20 border-t border-line bg-surface px-6 py-4"
        >
            <div class="mx-auto flex w-full max-w-4xl items-center gap-3">
                {message}
                <span class="flex-1"></span>
                <Button variant=ButtonVariant::Text disabled=unchanged on:click=move |_| draft.discard()>
                    "Descartar"
                </Button>
                <Button disabled=unchanged on:click=move |_| save(draft, refresh, toasts)>
                    {move || if draft.busy.get() { "Guardando…" } else { "Guardar cambios" }}
                </Button>
            </div>
        </div>
    }
    .into_any()
}

/// The title of the picker of `role`.
pub fn picker_title(role: SystemRole) -> &'static str {
    if role == SystemRole::Leader {
        "Permisos sobre el equipo"
    } else {
        "Permisos de cada persona"
    }
}

/// Why the picker of `role` does not list the other modules.
pub fn picker_help(role: SystemRole) -> &'static str {
    if role == SystemRole::Leader {
        "Los demás módulos no tienen permisos sobre un equipo: los de cada persona están en el rol \
         Colaborador y los de administración son solo del Administrador."
    } else {
        "Los demás módulos no tienen permisos de cada persona: los de un equipo están en el rol \
         Líder y los de administración son solo del Administrador."
    }
}

/// "9 permisos elegidos en 3 módulos".
pub fn picked_summary(role: SystemRole, picked: &BTreeSet<Permission>) -> String {
    let modules = modules_of(role)
        .into_iter()
        .filter(|module| {
            module_permissions(role, *module)
                .iter()
                .any(|p| picked.contains(p))
        })
        .count();
    let count = picked.len();
    format!(
        "{count} {} en {modules} {}",
        if count == 1 {
            "permiso elegido"
        } else {
            "permisos elegidos"
        },
        if modules == 1 { "módulo" } else { "módulos" },
    )
}

/// The permission picker: the modules on the left, the permissions of the
/// one in the URL on the right; "Aplicar" makes the choice the draft.
#[component]
pub fn PermissionPicker(draft: Draft) -> impl IntoView {
    let role = draft.role;
    let query = use_query_map();
    let module = Memo::new(move |_| query.with(|query| picker_in(query, role)));
    let open = Memo::new(move |_| module.with(Option::is_some));
    let navigate = use_navigate();
    let back = editor_href(role, TAB_PERMISSIONS);
    let leave = Callback::new(move |apply: bool| {
        if apply {
            draft.apply();
        } else {
            draft.picking.set(None);
        }
        navigate(&back, Default::default());
    });
    // Closed by Back or by a link: its choice was not applied.
    Effect::new(move |_| {
        if !open.get() && draft.picking.with_untracked(Option::is_some) {
            draft.picking.set(None);
        }
    });
    let search = RwSignal::new(String::new());
    let modules = move || {
        let needle = search.with(|text| text.trim().to_lowercase());
        modules_of(role)
            .into_iter()
            .filter(|m| needle.is_empty() || m.label().to_lowercase().contains(&needle))
            .map(|m| {
                let current = move || module.get() == Some(m);
                let chosen = move || {
                    let picked = draft.picked();
                    module_permissions(role, m)
                        .iter()
                        .filter(|p| picked.contains(p))
                        .count()
                };
                view! {
                    <a
                        href=picker_href(role, m)
                        aria-current=move || current().then_some("true")
                        class=move || {
                            let tone = if current() {
                                "border-brand-600 bg-brand-50"
                            } else {
                                "border-line bg-surface hover:bg-canvas"
                            };
                            format!("flex w-full items-center gap-3 rounded-card border px-4 py-3.5 text-left font-semibold text-ink {tone}")
                        }
                    >
                        <span class="relative inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-surface">
                            <Icon name=module_icon(m)/>
                            {move || {
                                let count = chosen();
                                (count > 0).then(|| view! {
                                    <span class="absolute -right-1.5 -bottom-1.5 min-w-5 rounded-pill bg-brand-600 px-1.5 text-center text-xs font-semibold tabular-nums text-on-brand ring-2 ring-surface">
                                        {count}
                                        <span class="sr-only">" elegidos"</span>
                                    </span>
                                })
                            }}
                        </span>
                        <span class="flex-1">{m.label()}</span>
                        <Icon name=IconName::ChevronRight size=16/>
                    </a>
                }
            })
            .collect_view()
    };
    let permissions = move || {
        let m = module.get()?;
        let all = module_permissions(role, m);
        let every = {
            let all = all.clone();
            move || {
                let picked = draft.picked();
                all.iter().all(|p| picked.contains(p))
            }
        };
        let lines = all
            .into_iter()
            .map(|permission| {
                let info = permission.info();
                let checked = move || draft.picked().contains(&permission);
                let pending = move || {
                    let applied = draft.chosen.with(|chosen| chosen.contains(&permission));
                    (checked() != applied).then(|| {
                        view! { <span class="ml-2"><StatusPill tone=StatusTone::Warning>"Sin aplicar"</StatusPill></span> }
                    })
                };
                // Always held: checked, disabled, with why (the floor).
                let fixed = locked(role, permission).then_some(info.locked).flatten();
                view! {
                    <label class="flex cursor-pointer items-start gap-3 rounded-card border border-line bg-surface p-4 has-[:checked]:border-brand-600">
                        <input
                            type="checkbox"
                            class="mt-0.5 size-4.5 shrink-0 accent-brand-600"
                            checked=checked
                            prop:checked=checked
                            disabled=fixed.is_some()
                            on:change=move |_| draft.toggle(permission)
                        />
                        <span class="min-w-0 flex-1 text-ink">
                            {info.label}
                            {pending}
                            <small class="block text-sm text-ink-muted">{info.description}</small>
                            {fixed.map(|reason| view! {
                                <small data-roles="fijo" class="mt-1 flex items-center gap-1.5 text-sm text-ink-muted">
                                    <Icon name=IconName::Lock size=14 class="shrink-0"/>
                                    {reason}
                                </small>
                            })}
                        </span>
                        <span class="shrink-0 pt-1 text-xs text-ink-muted">{info.surface.label()}</span>
                    </label>
                }
            })
            .collect_view();
        Some(view! {
            <h3 class="text-xl font-bold text-ink">{m.label()}</h3>
            <label class="flex cursor-pointer items-center gap-3 rounded-card border border-line bg-surface p-4 font-semibold text-ink has-[:checked]:border-brand-600">
                <input
                    type="checkbox"
                    class="size-4.5 shrink-0 accent-brand-600"
                    checked=every.clone()
                    prop:checked=every
                    on:change=move |_| draft.toggle_module(m)
                />
                "Seleccionar todo"
            </label>
            {lines}
        })
    };
    let summary = move || picked_summary(role, &draft.picked());
    view! {
        <Drawer
            open=Signal::from(open)
            on_close=Callback::new(move |()| leave.run(false))
            title=picker_title(role)
            id="rol-selector"
            side=DrawerSide::Wide
        >
            <div class="grid gap-6 md:grid-cols-3">
                <div data-roles="modulos" class="flex flex-col gap-4 md:col-span-1">
                    <p class="font-semibold text-ink">"Elegí los módulos para darle permisos a este rol."</p>
                    <SearchInput value=search label="Buscar módulo" placeholder="Buscar módulo"/>
                    <nav aria-label="Módulos" class="flex flex-col gap-3">{modules}</nav>
                    <p class="text-sm text-ink-muted">{picker_help(role)}</p>
                </div>
                <div data-roles="selector" class="flex flex-col gap-3 rounded-card bg-surface-muted p-4 md:col-span-2">
                    {permissions}
                </div>
            </div>
            <DrawerFooter slot>
                <div class="flex items-center gap-3">
                    <span data-roles="resumen" class="mr-auto text-sm text-ink-muted">{summary}</span>
                    <Button variant=ButtonVariant::Text on:click=move |_| leave.run(false)>"Cancelar"</Button>
                    <Button on:click=move |_| leave.run(true)>"Aplicar"</Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

//! The user profile (S1 and S3 of `odd/tasks/usuarios-roles-ajustes.md`,
//! T10d), after `design/usuarios-roles-ajustes/04-perfil-de-usuario.html`
//! and built with [`crate::ui`]: a full-screen view over the users list
//! with "Volver a Usuarios", the person's name and state, "Acciones sobre
//! el usuario" and the sections "Información general", "Trabajo" and
//! "Roles y permisos".
//!
//! - The cards are read-only; "Editar" turns one into its form
//!   ([`super::LegajoForm`]), which saves through the legajo's one write
//!   path ([`super::SaveEmployee`]).
//! - "Trabajo" shows the current position only (S15: no history), the
//!   área, the direct manager, the sede and the vacation days brought from
//!   before; and the segmentation
//!   ([`crate::segments::profile_card::SegmentsCard`]), whose own changes
//!   go through its server functions.
//! - "Roles y permisos": the person's roles as the resolver gives them
//!   (Colaborador and Líder are derived; Administrador is assigned, through
//!   the roles screen's own server functions and rules).
//! - "Acciones sobre el usuario": what the list's row menu offers for the
//!   same state ([`super::users_page::row_actions`]: "Restablecer
//!   contraseña" or "Copiar enlace de nuevo" through T10b's dialogs, and
//!   "Desactivar usuario"); a deactivated person gets "Reactivar usuario"
//!   in the banner that says so.
//!
//! The URL holds the person, the section and the card being edited
//! (`?perfil=<id>&seccion=…&editar=…`, beside the list's own filters), so
//! Back and Forward move between them; nothing secret is in it.
//!
//! Escape closes the profile as "Volver a Usuarios" does. With something
//! changed in the card being edited, both ask first, and so does whatever
//! else inside the profile leaves that card: its links, the edit button of
//! another card, a reactivation ([`Leaving`]). Its title has the focus when
//! it arrives, and the row that opened it gets it back when it goes.

use chrono::{Datelike, NaiveDate};
use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;
use uuid::Uuid;

use super::access_page::{row_dialog, AccessUi};
use super::new_user_page::list_href;
use super::profile::{load_profile, ProfileAccount, UserProfile};
use super::users::{UserRow, UserState};
use super::users_page::{row_actions, ROW_DEACTIVATE, ROW_PROFILE, ROW_REACTIVATE};
use super::{
    deactivate_employee, future_leave_to_cancel, LegajoCard, LegajoForm, ReactivateEmployee,
    ReactivateLegajo,
};
use crate::attendance::clock::refusal_text;
use crate::leaves::offboarding::{confirmation_text, FutureLeave};
use crate::permissions::editor::LEAVE_TITLE;
use crate::permissions::roles::{add_administrator, remove_administrator};
use crate::permissions::{held, Permission, SystemRole};
use crate::segments::profile_card::{SegmentsCard, SegmentsUi};
use crate::segments::{person_axes, PersonAxis};
use crate::ui::drawer::{escape_closes, focus_heading, give_focus_back};
use crate::ui::{
    button_class, Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, Dialog, DialogFooter,
    FullScreenLayer, Icon, IconButton, IconName, MenuButton, MenuItem, Skeleton, SkeletonKind,
    StatusPill,
};

/// The keys of the URL: the person, the section, the card being edited.
pub const PROFILE_KEY: &str = "perfil";
pub const SECTION_KEY: &str = "seccion";
pub const EDIT_KEY: &str = "editar";
/// The segmentation card being edited (the others are [`LegajoCard`]s).
const EDIT_SEGMENTS: &str = "segmentacion";

/// The sections of the profile, in the menu's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    General,
    Work,
    Roles,
}

impl Section {
    pub const ALL: [Section; 3] = [Section::General, Section::Work, Section::Roles];

    /// Its value in the URL.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::General => "general",
            Section::Work => "trabajo",
            Section::Roles => "roles",
        }
    }

    /// Its name in the menu.
    pub const fn title(self) -> &'static str {
        match self {
            Section::General => "Información general",
            Section::Work => "Trabajo",
            Section::Roles => "Roles y permisos",
        }
    }

    const fn icon(self) -> IconName {
        match self {
            Section::General => IconName::FileText,
            Section::Work => IconName::Briefcase,
            Section::Roles => IconName::ShieldCheck,
        }
    }

    /// The section of the URL's value (the first one when absent or
    /// unknown).
    pub fn from_slug(slug: Option<&str>) -> Self {
        Self::ALL
            .into_iter()
            .find(|section| Some(section.slug()) == slug)
            .unwrap_or(Section::General)
    }

    /// The section a card is in.
    pub const fn of(card: LegajoCard) -> Self {
        match card {
            LegajoCard::Basic => Section::General,
            LegajoCard::Work => Section::Work,
        }
    }
}

/// The legajo whose profile the URL `params` opens, if any.
pub fn profile_of(params: &ParamsMap) -> Option<Uuid> {
    params
        .get_str(PROFILE_KEY)
        .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
}

/// The card the URL `params` edits, if any.
pub fn editing_of(params: &ParamsMap) -> Option<LegajoCard> {
    params.get_str(EDIT_KEY).and_then(LegajoCard::from_slug)
}

/// The profile of `id` at `section` (editing `card`), over the list as the
/// URL `params` has it.
pub fn profile_href(
    params: &ParamsMap,
    id: Uuid,
    section: Section,
    card: Option<LegajoCard>,
) -> String {
    let base = list_href(params);
    let sep = if base.contains('?') { '&' } else { '?' };
    let mut href = format!(
        "{base}{sep}{PROFILE_KEY}={id}&{SECTION_KEY}={}",
        section.slug()
    );
    if let Some(card) = card {
        href.push_str(&format!("&{EDIT_KEY}={}", card.slug()));
    }
    href
}

/// Whether the URL `params` edits the segmentation card.
pub fn editing_segments(params: &ParamsMap) -> bool {
    params.get_str(EDIT_KEY) == Some(EDIT_SEGMENTS)
}

/// The segmentation of the profile of `id`, being edited or not.
pub fn segments_href(params: &ParamsMap, id: Uuid, editing: bool) -> String {
    let mut href = profile_href(params, id, Section::Work, None);
    if editing {
        href.push_str(&format!("&{EDIT_KEY}={EDIT_SEGMENTS}"));
    }
    href
}

/// The person's segmentation as the profile read it (`None` for who may not
/// manage it), and what its card remembers.
#[derive(Clone)]
pub struct ProfileSegments {
    pub axes: Option<Result<Vec<PersonAxis>, String>>,
    pub ui: SegmentsUi,
}

/// "Acciones sobre el usuario": the row menu's entries for the same state
/// (one rule for both), without "Ver perfil" and with the reactivation in
/// the banner of a deactivated person instead.
pub fn profile_actions(row: &UserRow, editor: bool) -> Vec<MenuItem> {
    row_actions(row, editor)
        .into_iter()
        .filter(|item| !matches!(item.key.as_str(), ROW_PROFILE | ROW_REACTIVATE))
        .collect()
}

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

/// "25 de abril".
pub fn birthday_text(birth: NaiveDate) -> String {
    format!("{} de {}", birth.day(), MONTHS[birth.month0() as usize])
}

/// Whole years from `since` to `today`.
fn years(since: NaiveDate, today: NaiveDate) -> u32 {
    today.years_since(since).unwrap_or(0)
}

/// "36 años".
pub fn age_text(birth: NaiveDate, today: NaiveDate) -> String {
    match years(birth, today) {
        1 => "1 año".to_owned(),
        n => format!("{n} años"),
    }
}

/// "5 años en la organización".
pub fn seniority_text(hire: NaiveDate, today: NaiveDate) -> String {
    match years(hire, today) {
        0 => "Menos de un año en la organización".to_owned(),
        1 => "1 año en la organización".to_owned(),
        n => format!("{n} años en la organización"),
    }
}

/// What the Líder card says of `first_name`'s direct reports.
pub fn leader_text(first_name: &str, reports: u64) -> String {
    let count = match reports {
        0 => format!("{first_name} no tiene."),
        n => format!("{first_name} tiene {n}."),
    };
    format!("Personas con al menos un reporte directo. {count}")
}

/// The warning of deactivating someone with `reports` active direct
/// reports.
pub fn reports_warning(reports: u64) -> Option<String> {
    match reports {
        0 => None,
        1 => Some(
            "Tiene 1 persona a cargo. Asignale otro jefe desde su perfil para que sus \
             solicitudes no queden sin aprobar."
                .to_owned(),
        ),
        n => Some(format!(
            "Tiene {n} personas a cargo. Asignales otro jefe desde su perfil para que sus \
             solicitudes no queden sin aprobar."
        )),
    }
}

/// The line of deactivating an administrator: the role goes with it (S21).
pub const ADMIN_ROLE_GOES: &str = "Tiene el rol de Administrador: al desactivar su usuario se le \
     quita, y si lo reactivás hay que volver a dárselo.";

/// What the Administrador card offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminSwitch {
    /// Who may not change roles sees the state only.
    ReadOnly,
    /// The legajo has no account to make administrator.
    NoAccount,
    /// The legajo has several accounts: which one is the roles screen's.
    Several,
    /// Deactivated: no role while it lasts (the resolver resolves nobody
    /// whose legajo is inactive).
    Deactivated,
    /// The switch, on or off.
    Switch { on: bool },
}

/// The Administrador card of `profile` for a viewer who may (`console`)
/// change roles.
pub fn admin_switch(profile: &UserProfile, console: bool) -> AdminSwitch {
    let on = profile.roles.contains(&SystemRole::Admin);
    if profile.row.state == UserState::Inactive {
        return AdminSwitch::Deactivated;
    }
    match (profile.account, console) {
        (ProfileAccount::None, _) => AdminSwitch::NoAccount,
        (ProfileAccount::Several(_), _) => AdminSwitch::Several,
        (ProfileAccount::One(_), false) => AdminSwitch::ReadOnly,
        (ProfileAccount::One(_), true) => AdminSwitch::Switch { on },
    }
}

/// An answer about the person whose profile is open, with who that was.
type AnswerOf<T> = Option<(Uuid, Result<T, ServerFnError>)>;

/// What the page of the users reads for the profile the URL opens, each
/// answer with the person it is of (`None` while none is open). The page
/// creates it before the users list: a resource created after the list's
/// transition gets another id in the browser than on the server, and a full
/// load of the profile would hydrate without its data (defect 7 of L16 in
/// `odd/tasks/personas.md`).
#[derive(Clone, Copy)]
pub struct ProfileData {
    /// Bumped after every write: the profile is read again.
    refresh: RwSignal<u64>,
    profile: Resource<AnswerOf<UserProfile>>,
    /// The person's segmentation (`None` too for who may not manage it, who
    /// is not asked about it).
    axes: Resource<AnswerOf<Vec<PersonAxis>>>,
}

impl ProfileData {
    /// The data of the legajo `open`.
    pub fn new(open: Memo<Option<Uuid>>) -> Self {
        let refresh = RwSignal::new(0u64);
        let managed = held().has(Permission::Segmentation);
        Self {
            refresh,
            profile: Resource::new(
                move || (open.get(), refresh.get()),
                |(id, _)| async move {
                    let id = id?;
                    Some((id, load_profile(id.to_string()).await))
                },
            ),
            axes: Resource::new(
                move || (open.get().filter(|_| managed), refresh.get()),
                |(id, _)| async move {
                    let id = id?;
                    Some((id, person_axes(id).await))
                },
            ),
        }
    }
}

/// Leaving the card being edited, for the list, another section or another
/// card: with something changed in it, it asks first.
#[derive(Clone, Copy)]
struct Leaving {
    /// Something was changed in the card being edited.
    touched: RwSignal<bool>,
    /// The question is open: where discarding the changes goes.
    asking: RwSignal<Option<String>>,
}

impl Leaving {
    fn new() -> Self {
        Self {
            touched: RwSignal::new(false),
            asking: RwSignal::new(None),
        }
    }

    /// What an effect runs: what was changed in a card is gone once it is
    /// not the one being edited (`card`) any more.
    fn follow(self, card: Memo<Option<String>>) -> impl Fn() + Copy {
        move || {
            // Read, not only tracked: tracking does not evaluate the memo,
            // so its first reader (the first change) would run this again.
            card.with(|_| ());
            self.touched.set(false);
        }
    }

    /// A control changed, with `card` being edited or none.
    fn changed(self, card: Memo<Option<String>>) {
        if card.with_untracked(Option::is_some) {
            self.touched.set(true);
        }
    }

    /// Whether to go to `href` now; otherwise the question opens.
    fn to(self, href: String) -> bool {
        let ask = self.touched.get_untracked();
        if ask {
            self.asking.set(Some(href));
        }
        !ask
    }

    /// The changes are discarded: where to go.
    fn discard(self) -> Option<String> {
        self.touched.set(false);
        self.asking.try_update(Option::take).flatten()
    }
}

/// Whether a link to `href` leaves the page on screen (a `mailto:` or a
/// `tel:` does not).
fn leads_away(href: &str) -> bool {
    href.starts_with('/')
}

/// Where a press on a link of the profile goes in this tab, if it leaves
/// the page on screen.
fn link_pressed(ev: &web_sys::MouseEvent) -> Option<String> {
    // Another tab leaves this one as it is.
    if ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key() {
        return None;
    }
    let pressed = ev.target()?.dyn_into::<web_sys::Element>().ok()?;
    let link = pressed.closest("a[href]").ok()??;
    link.get_attribute("href").filter(|href| leads_away(href))
}

/// The profile of legajo `id`, over the list.
#[component]
pub fn UserProfilePage(id: Uuid, access: AccessUi, data: ProfileData) -> impl IntoView {
    give_focus_back(format!("[data-row-key='{id}'] button"));
    let query = use_query_map();
    let navigate = use_navigate();
    let leaving = Leaving::new();
    provide_context(leaving);
    let card = Memo::new(move |_| query.with(|q| q.get_str(EDIT_KEY).map(str::to_owned)));
    Effect::new(leaving.follow(card));
    let go = Callback::new(move |href: String| navigate(&href, Default::default()));
    let close = Callback::new(move |()| {
        let list = list_href(&query.get_untracked());
        if leaving.to(list.clone()) {
            go.run(list);
        }
    });
    escape_closes("[data-usuarios='perfil']", close);
    let refresh = data.refresh;
    let segments_ui = SegmentsUi::new();
    let loading = || view! { <Skeleton kind=SkeletonKind::Card label="Cargando el perfil…"/> };
    view! {
        <FullScreenLayer
            labelledby="perfil-titulo"
            attr:data-usuarios="perfil"
            class="overflow-y-auto"
            on:input=move |_| leaving.changed(card)
            on:click=move |ev| {
                if link_pressed(&ev).is_some_and(|href| !leaving.to(href)) {
                    ev.prevent_default();
                }
            }
        >
            <Transition fallback=move || view! { <div class="p-6">{loading()}</div> }>
                {move || Suspend::new(async move {
                    let axes = data.axes.await.filter(|(of, _)| *of == id);
                    let answer = match data.profile.await {
                        Some((of, answer)) if of == id => answer,
                        // Still the answer of whoever was open before.
                        _ => return EitherOf3::C(view! { <div class="p-6">{loading()}</div> }),
                    };
                    match answer {
                        Ok(profile) => {
                            let axes = axes.map(|(_, axes)| axes.map_err(|err| refusal_text(&err)));
                            let segments = ProfileSegments { axes, ui: segments_ui };
                            EitherOf3::A(view! { <ProfileView profile segments access refresh/> })
                        }
                        Err(err) => EitherOf3::B(view! {
                            <header class="flex h-topbar shrink-0 items-center gap-3 border-b border-line bg-surface px-6">
                                <IconButton
                                    icon=IconName::ArrowLeft
                                    label="Volver a Usuarios"
                                    variant=ButtonVariant::Text
                                    href=list_href(&query.get_untracked())
                                />
                                <ProfileTitle name="Perfil".to_owned()/>
                            </header>
                            <p role="alert" class="m-6 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }),
                    }
                })}
            </Transition>
            // A save of the segmentation reads the profile again: what it
            // did is announced from here, which stays, and shown in its card.
            <p role="status" aria-live="polite" class="sr-only">{move || segments_ui.saved.get()}</p>
            <LeaveDialog leaving on_discard=go/>
        </FullScreenLayer>
    }
}

/// The heading of the profile, which has the focus when it arrives.
#[component]
fn ProfileTitle(name: String) -> impl IntoView {
    focus_heading("perfil-titulo");
    view! {
        <h1 id="perfil-titulo" tabindex="-1" class="text-xl font-semibold text-ink outline-none">
            {name}
        </h1>
    }
}

/// "Tenés cambios sin guardar": "Seguir editando" (the safe answer) or
/// "Descartar cambios", as the editor of a role asks.
#[component]
fn LeaveDialog(
    leaving: Leaving,
    /// Goes to where the changes were being left for.
    on_discard: Callback<String>,
) -> impl IntoView {
    let asking = leaving.asking;
    view! {
        <Dialog
            open=Signal::derive(move || asking.with(Option::is_some))
            on_close=move |()| asking.set(None)
            title=LEAVE_TITLE.to_owned()
            id="perfil-salir"
        >
            <p>"Los cambios todavía no se guardaron. Si salís, se pierden."</p>
            <DialogFooter slot>
                <Button
                    variant=ButtonVariant::Text
                    attr:data-autofocus=""
                    on:click=move |_| asking.set(None)
                >
                    "Seguir editando"
                </Button>
                <Button
                    variant=ButtonVariant::Danger
                    on:click=move |_| {
                        if let Some(href) = leaving.discard() {
                            on_discard.run(href);
                        }
                    }
                >
                    "Descartar cambios"
                </Button>
            </DialogFooter>
        </Dialog>
    }
}

/// The profile once read: header, sections and dialogs.
#[component]
pub fn ProfileView(
    profile: UserProfile,
    segments: ProfileSegments,
    access: AccessUi,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    let query = use_query_map();
    let navigate = use_navigate();
    // None when it is drawn outside its page.
    let leaving = use_context::<Leaving>();
    let held = held();
    let editor = held.has(Permission::UsersEdit);
    let console = held.has(Permission::Console);
    let id = profile.row.id;
    let section = Memo::new(move |_| query.with(|q| Section::from_slug(q.get_str(SECTION_KEY))));
    let editing = Memo::new(move |_| query.with(editing_of).filter(|_| editor));
    // Whether to go to `href` now, which leaves the card being edited.
    let may_go = move |href: String| leaving.is_none_or(|leaving| leaving.to(href));
    let go = Callback::new(move |(to, card): (Section, Option<LegajoCard>)| {
        let href = profile_href(&query.get_untracked(), id, to, card);
        // Closing a card is its own "Cancelar", or its save.
        if card.is_some() && !may_go(href.clone()) {
            return;
        }
        navigate(
            &href,
            NavigateOptions {
                scroll: false,
                ..Default::default()
            },
        );
    });
    let saved = Callback::new(move |()| {
        refresh.update(|n| *n += 1);
        access.refresh.update(|n| *n += 1);
        go.run((section.get_untracked(), None));
    });
    let navigate = use_navigate();
    let edit_segments = Callback::new(move |editing: bool| {
        let href = segments_href(&query.get_untracked(), id, editing);
        if editing && !may_go(href.clone()) {
            return;
        }
        navigate(
            &href,
            NavigateOptions {
                scroll: false,
                ..Default::default()
            },
        );
    });
    let segments = StoredValue::new(segments);
    let first_name = StoredValue::new(profile.row.first_name.clone());
    let segments_card = move || {
        let ProfileSegments { axes, ui } = segments.get_value();
        axes.map(|axes| match axes {
            Ok(axes) => view! {
                <SegmentsCard
                    person=id
                    first_name=first_name.get_value()
                    axes
                    editing=Signal::derive(move || query.with(editing_segments))
                    on_edit=edit_segments
                    on_saved=Callback::new(move |whole: bool| {
                        refresh.update(|n| *n += 1);
                        if whole {
                            edit_segments.run(false);
                        }
                    })
                    ui
                />
            }
            .into_any(),
            Err(message) => view! {
                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {message}
                </p>
            }
            .into_any(),
        })
    };
    let deactivate = DeactivateFlow::new();
    let admin = AdminFlow::new();
    let row = StoredValue::new(profile.row.clone());
    let actions = profile_actions(&profile.row, editor);
    let on_action = move |key: String| match key.as_str() {
        ROW_DEACTIVATE => deactivate.open.set(true),
        other => {
            if let Some(dialog) = row.with_value(|row| row_dialog(other, row)) {
                access.dialog.set(Some(dialog));
            }
        }
    };
    // A deactivated person says so in every section.
    let deactivator = held.has(Permission::UsersDeactivate);
    let banner = (profile.row.state == UserState::Inactive).then(|| {
        let action = ServerAction::<ReactivateEmployee>::new();
        let value = action.value();
        Effect::new(move |_| {
            if let Some(Ok(())) = value.get() {
                value.set(None);
                saved.run(());
            }
        });
        view! {
            <div
                role="status"
                class="flex flex-wrap items-start gap-3 rounded-card border border-line bg-neutral-subtle p-4"
                // Reactivating reads the profile again, without the card.
                on:submit:capture=move |ev| {
                    let here = section.get_untracked();
                    if !may_go(profile_href(&query.get_untracked(), id, here, None)) {
                        ev.prevent_default();
                    }
                }
            >
                <Icon name=IconName::UserX class="mt-0.5 shrink-0 text-neutral-fg"/>
                <div class="min-w-0 flex-1">
                    <b class="font-semibold text-ink">
                        {format!("Usuario desactivado desde el {}", profile.row.state_since.format("%d/%m/%Y"))}
                    </b>
                    <p class="text-sm text-ink-muted">
                        "No puede ingresar a Nexo. Sus datos, marcajes y solicitudes se conservan."
                    </p>
                </div>
                {deactivator.then(|| view! {
                    <ReactivateLegajo id=id action/>
                })}
            </div>
        }
    });
    let name = profile.row.full_name();
    let state = profile.row.state;
    let profile = StoredValue::new(profile);
    let body = move || {
        let profile = profile.get_value();
        match section.get() {
            Section::General => EitherOf3::A(view! {
                <GeneralSection profile editing=editing.into() go saved/>
            }),
            Section::Work => EitherOf3::B(view! {
                <WorkSection profile editing=editing.into() go saved/>
                {segments_card()}
            }),
            Section::Roles => EitherOf3::C(view! {
                <RolesSection profile console admin_change=admin.change/>
            }),
        }
    };
    view! {
        <header class="sticky top-0 z-30 flex h-topbar shrink-0 items-center gap-3 border-b border-line bg-surface px-6">
            <IconButton
                icon=IconName::ArrowLeft
                label="Volver a Usuarios"
                variant=ButtonVariant::Text
                href=list_href(&query.get_untracked())
            />
            <ProfileTitle name=name.clone()/>
            <StatusPill tone=state.tone()>{state.label()}</StatusPill>
            <span class="flex-1"></span>
            {(!actions.is_empty()).then(|| view! {
                <MenuButton
                    items=actions
                    on_select=on_action
                    label="Acciones sobre el usuario"
                    id="perfil-acciones"
                    class=button_class(ButtonVariant::Outline, ButtonSize::Md)
                >
                    "Acciones sobre el usuario"
                    <Icon name=IconName::ChevronDown size=18 class="shrink-0"/>
                </MenuButton>
            })}
        </header>
        <div class="mx-auto flex w-full max-w-content flex-col gap-6 px-6 py-8 md:flex-row">
            <nav aria-label="Secciones del perfil" class="shrink-0 md:w-56">
                <ul class="flex flex-col gap-1">
                    {Section::ALL
                        .into_iter()
                        .map(|to| {
                            let href = profile_href(&query.get_untracked(), id, to, None);
                            view! {
                                <li>
                                    <a
                                        href=href
                                        aria-current=move || (section.get() == to).then_some("page")
                                        class=move || {
                                            let current = if section.get() == to {
                                                "bg-brand-50 text-brand-600"
                                            } else {
                                                "text-ink hover:bg-surface-muted"
                                            };
                                            format!("flex items-center gap-3 rounded-control px-3 py-2 text-sm font-medium {current}")
                                        }
                                    >
                                        <Icon name=to.icon() size=20 class="shrink-0"/>
                                        {to.title()}
                                    </a>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </nav>
            <div class="flex min-w-0 flex-1 flex-col gap-6">{banner}{body}</div>
        </div>
        <DeactivateDialog profile=profile.get_value() flow=deactivate access refresh/>
        <AdminDialog profile=profile.get_value() flow=admin access refresh/>
    }
}

/// A value of a read-only card: "Sin cargar" when blank.
fn shown(value: Option<String>) -> AnyView {
    match value.filter(|value| !value.trim().is_empty()) {
        Some(value) => view! { <dd class="text-ink">{value}</dd> }.into_any(),
        None => view! { <dd class="text-ink-subtle">"Sin cargar"</dd> }.into_any(),
    }
}

/// A date with a line under it ("36 años").
fn dated(day: Option<NaiveDate>, under: impl Fn(NaiveDate) -> String) -> AnyView {
    match day {
        Some(day) => view! {
            <dd class="flex flex-col text-ink">
                <span class="tabular-nums">{day.format("%d/%m/%Y").to_string()}</span>
                <small class="text-sm text-ink-muted">{under(day)}</small>
            </dd>
        }
        .into_any(),
        None => shown(None),
    }
}

/// A read-only card with its title and "Editar".
#[component]
fn ReadCard(
    title: &'static str,
    /// The edit button's name; none: not editable here.
    edit_label: Option<&'static str>,
    on_edit: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <section class="rounded-card border border-line bg-surface p-6 shadow-card">
            <div class="mb-3 flex items-center justify-between gap-3">
                <h3 class="text-lg font-semibold text-ink">{title}</h3>
                {edit_label.map(|label| view! {
                    <IconButton
                        icon=IconName::SquarePen
                        label=label
                        variant=ButtonVariant::Text
                        on:click=move |_| on_edit.run(())
                    />
                })}
            </div>
            {children()}
        </section>
    }
}

/// "Información general": the banner of a deactivated person, the
/// summary and "Información básica".
#[component]
fn GeneralSection(
    profile: UserProfile,
    editing: Signal<Option<LegajoCard>>,
    go: Callback<(Section, Option<LegajoCard>)>,
    saved: Callback<()>,
) -> impl IntoView {
    let editor = held().has(Permission::UsersEdit);
    let today = profile.form.today;
    let employee = profile.employee.clone();
    let row = profile.row.clone();
    let work = [
        employee.position.clone(),
        employee.department.clone().unwrap_or_default(),
    ]
    .into_iter()
    .filter(|part| !part.trim().is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let summary = view! {
        <section aria-label="Resumen" class="flex flex-wrap items-center gap-5 rounded-card border border-line bg-surface p-6 shadow-card">
            <Avatar name=row.full_name() size=AvatarSize::Xl decorative=true/>
            <div class="flex min-w-0 flex-1 flex-col gap-1">
                <h3 class="text-xl font-semibold text-ink">{row.full_name()}</h3>
                {(!work.is_empty()).then(|| view! {
                    <p class="flex items-center gap-2 text-sm text-ink-muted">
                        <Icon name=IconName::Briefcase size=16 class="shrink-0"/>{work}
                    </p>
                })}
                {employee.birth_date.map(|birth| view! {
                    <p class="flex items-center gap-2 text-sm text-ink-muted">
                        <Icon name=IconName::Cake size=16 class="shrink-0"/>{birthday_text(birth)}
                    </p>
                })}
                <p class="flex items-center gap-2 text-sm text-ink-muted">
                    <Icon name=IconName::Calendar size=16 class="shrink-0"/>
                    {seniority_text(employee.hire_date, today)}
                </p>
            </div>
            <StatusPill tone=row.state.tone()>{row.state.label()}</StatusPill>
        </section>
    };
    let form = StoredValue::new(profile.form.clone());
    let profile_employee = StoredValue::new(profile.employee.clone());
    let read = {
        let employee = employee.clone();
        move || {
            let employee = employee.clone();
            view! {
                <ReadCard
                    title="Información básica"
                    edit_label=editor.then_some("Editar información básica")
                    on_edit=Callback::new(move |()| go.run((Section::General, Some(LegajoCard::Basic))))
                >
                    <dl class="grid gap-4 sm:grid-cols-3">
                        <div><dt class="text-sm text-ink-muted">"Nombre *"</dt>{shown(Some(employee.first_name.clone()))}</div>
                        <div><dt class="text-sm text-ink-muted">"Apellido *"</dt>{shown(Some(employee.last_name.clone()))}</div>
                        <div>
                            <dt class="text-sm text-ink-muted">"Fecha de nacimiento"</dt>
                            {dated(employee.birth_date, move |birth| age_text(birth, today))}
                        </div>
                        <div>
                            <dt class="text-sm text-ink-muted">"Email (usuario para ingresar) *"</dt>
                            <dd><a class="text-brand-600 underline" href=format!("mailto:{}", employee.email)>{employee.email.clone()}</a></dd>
                        </div>
                        <div>
                            <dt class="text-sm text-ink-muted">"Celular"</dt>
                            {match employee.phone.clone().filter(|phone| !phone.trim().is_empty()) {
                                Some(phone) => {
                                    let href = format!("tel:{}", phone.replace(' ', ""));
                                    view! {
                                        <dd><a class="text-brand-600 underline tabular-nums" href=href>{phone}</a></dd>
                                    }
                                    .into_any()
                                }
                                None => shown(None),
                            }}
                        </div>
                        <div>
                            <dt class="text-sm text-ink-muted">"Fecha de ingreso *"</dt>
                            {dated(Some(employee.hire_date), move |hire| seniority_text(hire, today))}
                        </div>
                    </dl>
                </ReadCard>
            }
        }
    };
    view! {
        <h2 class="text-xl font-semibold text-ink">"Información del perfil"</h2>
        {summary}
        {move || match editing.get() {
            Some(LegajoCard::Basic) => Either::Left(view! {
                <LegajoForm
                    card=LegajoCard::Basic
                    employee=profile_employee.get_value()
                    data=form.get_value()
                    on_saved=saved
                    on_cancel=Callback::new(move |()| go.run((Section::General, None)))
                />
            }),
            _ => Either::Right(read()),
        }}
    }
    .into_any()
}

/// "Trabajo": the current position (S15: no history), the área, the
/// direct manager, the sede and the days brought from before.
#[component]
fn WorkSection(
    profile: UserProfile,
    editing: Signal<Option<LegajoCard>>,
    go: Callback<(Section, Option<LegajoCard>)>,
    saved: Callback<()>,
) -> impl IntoView {
    let editor = held().has(Permission::UsersEdit);
    let employee = profile.employee.clone();
    let opening = profile.form.opening_leave_days;
    let form = StoredValue::new(profile.form.clone());
    let profile_employee = StoredValue::new(profile.employee.clone());
    let read = move || {
        let employee = employee.clone();
        let position = (!employee.position.trim().is_empty()).then(|| employee.position.clone());
        view! {
            <ReadCard
                title="Puesto y equipo"
                edit_label=editor.then_some("Editar puesto, jefe directo y área")
                on_edit=Callback::new(move |()| go.run((Section::Work, Some(LegajoCard::Work))))
            >
                <dl class="grid gap-4 sm:grid-cols-3">
                    <div>
                        <dt class="text-sm text-ink-muted">"Jefe directo"</dt>
                        {match employee.manager_name.clone() {
                            Some(manager) => view! {
                                <dd class="flex items-center gap-2 text-ink">
                                    <Avatar name=manager.clone() size=AvatarSize::Sm decorative=true/>
                                    {manager}
                                </dd>
                            }.into_any(),
                            None => shown(None),
                        }}
                    </div>
                    <div><dt class="text-sm text-ink-muted">"Área"</dt>{shown(employee.department.clone())}</div>
                    <div><dt class="text-sm text-ink-muted">"Sede"</dt>{shown(employee.location.clone())}</div>
                    <div class="sm:col-span-3">
                        <dt class="text-sm text-ink-muted">"Días de vacaciones pendientes de períodos anteriores"</dt>
                        <dd class="tabular-nums text-ink">{opening}</dd>
                    </div>
                </dl>
                <h4 class="mt-5 mb-2 text-base font-semibold text-ink">"Puesto dentro de la organización"</h4>
                {match position {
                    Some(position) => view! {
                        <div class="flex items-center gap-3 rounded-control border border-line px-4 py-3">
                            <Icon name=IconName::Briefcase class="shrink-0 text-ink-muted"/>
                            <span class="flex min-w-0 flex-1 flex-col">
                                <b class="font-semibold text-ink">{position}</b>
                                {employee.department.clone().map(|area| view! {
                                    <small class="text-sm text-ink-muted">{area}</small>
                                })}
                            </span>
                            <StatusPill tone=crate::ui::StatusTone::Info>"Actual"</StatusPill>
                        </div>
                    }.into_any(),
                    None => view! { <p class="text-sm text-ink-muted">"Sin puesto."</p> }.into_any(),
                }}
            </ReadCard>
        }
    };
    view! {
        <h2 class="text-xl font-semibold text-ink">"Trabajo"</h2>
        {move || match editing.get() {
            Some(LegajoCard::Work) => Either::Left(view! {
                <LegajoForm
                    card=LegajoCard::Work
                    employee=profile_employee.get_value()
                    data=form.get_value()
                    on_saved=saved
                    on_cancel=Callback::new(move |()| go.run((Section::Work, None)))
                />
            }),
            _ => Either::Right(read()),
        }}
    }
    .into_any()
}

/// "Roles y permisos": the three system roles and whether the person has
/// each.
#[component]
fn RolesSection(
    profile: UserProfile,
    /// The viewer may change roles (`consola.ingresar`).
    console: bool,
    /// The Administrador change being asked (`Some(true)`: give it).
    admin_change: RwSignal<Option<bool>>,
) -> impl IntoView {
    let has = |role: SystemRole| profile.roles.contains(&role);
    let first = profile.row.first_name.clone();
    let switch = admin_switch(&profile, console);
    let admin = has(SystemRole::Admin);
    let assigned = |on: bool| {
        if on {
            Either::Left(view! {
                <StatusPill tone=crate::ui::StatusTone::Success>"Asignado automáticamente"</StatusPill>
            })
        } else {
            Either::Right(view! { <span class="text-sm text-ink-muted">"No asignado"</span> })
        }
    };
    let permissions_link = |role: &'static str| {
        view! {
            <a
                class="text-sm font-semibold text-brand-600 underline"
                href=format!("/admin/roles?ver={role}&tab=permisos")
            >
                "Mirá sus permisos en Roles y permisos"
            </a>
        }
    };
    view! {
        <h2 class="text-xl font-semibold text-ink">"Roles y permisos"</h2>
        <section aria-labelledby="perfil-rol-admin" class="flex flex-col gap-2 rounded-card border border-line bg-surface p-5 shadow-card">
            <div class="flex flex-wrap items-start gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-brand-50 text-brand-600"><Icon name=IconName::Shield/></span>
                <div class="min-w-0 flex-1">
                    <b id="perfil-rol-admin" class="font-semibold text-ink">"Administrador"</b>
                    <p class="text-sm text-ink-muted">"Acceso completo a la consola y a todos los módulos."</p>
                </div>
                <span class="rounded-pill bg-surface-muted px-2 py-0.5 text-xs font-semibold text-ink-muted">"De sistema"</span>
                {match switch {
                    AdminSwitch::Switch { on } => Some(view! {
                        <button
                            type="button"
                            role="switch"
                            aria-checked=if on { "true" } else { "false" }
                            aria-label=format!("Rol de Administrador de {}", profile.row.full_name())
                            aria-describedby="perfil-rol-admin-ayuda"
                            class=format!(
                                "relative inline-flex h-6 w-11 shrink-0 items-center rounded-pill transition-colors {}",
                                if on { "bg-brand-600" } else { "bg-line-strong" }
                            )
                            on:click=move |_| admin_change.set(Some(!on))
                        >
                            <span class=format!(
                                "inline-block size-5 rounded-pill bg-surface shadow-card transition-transform {}",
                                if on { "translate-x-5.5" } else { "translate-x-0.5" }
                            )></span>
                        </button>
                    }),
                    AdminSwitch::ReadOnly
                    | AdminSwitch::NoAccount
                    | AdminSwitch::Several
                    | AdminSwitch::Deactivated => None,
                }}
            </div>
            <p id="perfil-rol-admin-ayuda" class="pl-13 text-sm text-ink-muted">
                {match switch {
                    AdminSwitch::NoAccount => "No tiene un usuario para ingresar.",
                    AdminSwitch::Deactivated => "Mientras esté desactivado no tiene ningún rol.",
                    AdminSwitch::Several => {
                        "Tiene más de un usuario para ingresar: el rol de Administrador se cambia \
                         desde Roles y permisos."
                    }
                    _ if admin => "Asignado. Lo asignás a mano a cada persona.",
                    _ => "No asignado. Lo asignás a mano a cada persona.",
                }}
            </p>
        </section>
        <section aria-labelledby="perfil-rol-lider" class="flex flex-col gap-2 rounded-card border border-line bg-surface p-5 shadow-card">
            <div class="flex flex-wrap items-start gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-brand-50 text-brand-600"><Icon name=IconName::Network/></span>
                <div class="min-w-0 flex-1">
                    <b id="perfil-rol-lider" class="font-semibold text-ink">"Líder"</b>
                    <p class="text-sm text-ink-muted">{leader_text(&first, profile.reports)}</p>
                </div>
                <span class="rounded-pill bg-surface-muted px-2 py-0.5 text-xs font-semibold text-ink-muted">"De sistema"</span>
                {assigned(has(SystemRole::Leader))}
            </div>
            <div class="pl-13">{permissions_link("lider")}</div>
        </section>
        <section aria-labelledby="perfil-rol-colaborador" class="flex flex-col gap-2 rounded-card border border-line bg-surface p-5 shadow-card">
            <div class="flex flex-wrap items-start gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-brand-50 text-brand-600"><Icon name=IconName::Users/></span>
                <div class="min-w-0 flex-1">
                    <b id="perfil-rol-colaborador" class="font-semibold text-ink">"Colaborador"</b>
                    <p class="text-sm text-ink-muted">"Todas las personas activas de la organización."</p>
                </div>
                <span class="rounded-pill bg-surface-muted px-2 py-0.5 text-xs font-semibold text-ink-muted">"De sistema"</span>
                {assigned(has(SystemRole::Collaborator))}
            </div>
            <div class="pl-13">{permissions_link("colaborador")}</div>
        </section>
    }
}

/// "Desactivar" in flight: one at a time, and where its answer lands.
#[derive(Clone, Copy)]
pub struct DeactivateFlow {
    /// The dialog is open.
    pub open: RwSignal<bool>,
    pub busy: RwSignal<bool>,
    /// The last refusal, shown in the dialog.
    pub failed: RwSignal<Option<String>>,
}

impl DeactivateFlow {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
        }
    }

    /// Whether to send it: nothing in flight; the previous refusal goes.
    pub fn begin(self) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        self.busy.set(true);
        self.failed.set(None);
        true
    }

    /// The server's `answer`: done, the dialog closes and the profile and
    /// the list are read again; refused, it stays open and says why.
    pub fn answered(
        self,
        access: AccessUi,
        refresh: RwSignal<u64>,
        answer: Result<u64, ServerFnError>,
    ) {
        match answer {
            Ok(_) => {
                self.open.try_set(false);
                refresh.try_update(|n| *n += 1);
                access.refresh.try_update(|n| *n += 1);
            }
            Err(err) => {
                self.failed.try_set(Some(refusal_text(&err)));
            }
        }
        self.busy.try_set(false);
    }
}

impl Default for DeactivateFlow {
    fn default() -> Self {
        Self::new()
    }
}

/// Giving (`Some(true)`) or taking (`Some(false)`) the Administrador role
/// in flight: one at a time, and where its answer lands.
#[derive(Clone, Copy)]
pub struct AdminFlow {
    /// The change being asked; `None`: the dialog is closed.
    pub change: RwSignal<Option<bool>>,
    pub busy: RwSignal<bool>,
    /// The last refusal (not oneself, not the last one), in the dialog.
    pub failed: RwSignal<Option<String>>,
}

impl AdminFlow {
    pub fn new() -> Self {
        Self {
            change: RwSignal::new(None),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
        }
    }

    /// The change to send, when one is asked and nothing is in flight; the
    /// previous refusal goes.
    pub fn begin(self) -> Option<bool> {
        let giving = self.change.get_untracked()?;
        if self.busy.get_untracked() {
            return None;
        }
        self.busy.set(true);
        self.failed.set(None);
        Some(giving)
    }

    /// The server's `answer`: done, the dialog closes and the profile and
    /// the list are read again; refused, it stays open and says why.
    pub fn answered(
        self,
        access: AccessUi,
        refresh: RwSignal<u64>,
        answer: Result<(), ServerFnError>,
    ) {
        match answer {
            Ok(()) => {
                self.change.try_set(None);
                refresh.try_update(|n| *n += 1);
                access.refresh.try_update(|n| *n += 1);
            }
            Err(err) => {
                self.failed.try_set(Some(refusal_text(&err)));
            }
        }
        self.busy.try_set(false);
    }

    fn close(self) {
        self.change.set(None);
        self.failed.set(None);
    }
}

impl Default for AdminFlow {
    fn default() -> Self {
        Self::new()
    }
}

/// "¿Desactivar a …?": what it means, the team left without a manager, the
/// Administrador role it takes ([`ADMIN_ROLE_GOES`]) and the leave it
/// cancels (as the list says it), through the existing deactivation.
#[component]
pub(super) fn DeactivateDialog(
    profile: UserProfile,
    flow: DeactivateFlow,
    access: AccessUi,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    let id = profile.row.id;
    let leave = RwSignal::new(None::<Result<FutureLeave, String>>);
    let DeactivateFlow { open, busy, failed } = flow;
    // Asked each time it opens.
    Effect::new(move |_| {
        if open.get() {
            leave.set(None);
            failed.set(None);
            leptos::task::spawn_local(async move {
                let answer = future_leave_to_cancel(id.to_string())
                    .await
                    .map_err(|err| refusal_text(&err));
                leave.try_set(Some(answer));
            });
        }
    });
    let confirm = move |_| {
        if !flow.begin() {
            return;
        }
        leptos::task::spawn_local(async move {
            flow.answered(access, refresh, deactivate_employee(id.to_string()).await);
        });
    };
    let warning = reports_warning(profile.reports);
    let admin = profile.roles.contains(&SystemRole::Admin);
    let detail = move || {
        leave.with(|leave| match leave {
            Some(Ok(future)) => Some(confirmation_text(future)),
            Some(Err(reason)) => Some(reason.clone()),
            None => None,
        })
    };
    let blocked =
        Signal::derive(move || busy.get() || !leave.with(|leave| matches!(leave, Some(Ok(_)))));
    view! {
        <Dialog
            open=Signal::derive(move || open.get())
            on_close=move |()| open.set(false)
            title=format!("¿Desactivar a {}?", profile.row.full_name())
            id="perfil-desactivar"
        >
            <p>
                "No va a poder ingresar a Nexo. Sus datos, marcajes y solicitudes se conservan, \
                 y podés reactivar su usuario cuando quieras."
            </p>
            {warning.clone().map(|text| view! {
                <p class="mt-3 flex items-start gap-2 rounded-control bg-warning-subtle px-3 py-2 text-sm text-warning-fg">
                    <Icon name=IconName::CircleAlert size=16 class="mt-0.5 shrink-0"/>
                    <span>{text}</span>
                </p>
            })}
            {admin.then(|| view! {
                <p class="mt-3 flex items-start gap-2 rounded-control bg-warning-subtle px-3 py-2 text-sm text-warning-fg">
                    <Icon name=IconName::CircleAlert size=16 class="mt-0.5 shrink-0"/>
                    <span>{ADMIN_ROLE_GOES}</span>
                </p>
            })}
            <p class="mt-3 text-sm">{move || detail().unwrap_or_else(|| "Revisando sus solicitudes de licencia…".to_owned())}</p>
            {move || failed.get().map(|text| view! {
                <p role="alert" class="mt-3 text-sm text-danger-fg">{text}</p>
            })}
            <DialogFooter slot>
                <Button variant=ButtonVariant::Text attr:data-autofocus="" on:click=move |_| open.set(false)>
                    "Cancelar"
                </Button>
                <Button variant=ButtonVariant::Danger icon=IconName::UserX disabled=blocked on:click=confirm>
                    "Desactivar"
                </Button>
            </DialogFooter>
        </Dialog>
    }
}

/// Giving or taking the Administrador role, through the roles screen's own
/// server functions (never one's own, never the last one).
#[component]
fn AdminDialog(
    profile: UserProfile,
    flow: AdminFlow,
    access: AccessUi,
    refresh: RwSignal<u64>,
) -> impl IntoView {
    let name = profile.row.full_name();
    let account = match profile.account {
        ProfileAccount::One(user) => Some(user),
        ProfileAccount::None | ProfileAccount::Several(_) => None,
    };
    let AdminFlow {
        change,
        busy,
        failed,
    } = flow;
    let title = {
        let name = name.clone();
        Signal::derive(move || match change.get() {
            Some(true) => format!("¿Darle el rol de Administrador a {name}?"),
            Some(false) => format!("¿Quitarle el rol de Administrador a {name}?"),
            None => String::new(),
        })
    };
    let confirm = move |_| {
        let Some(user) = account else {
            return;
        };
        let Some(giving) = flow.begin() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let answer = if giving {
                add_administrator(user).await
            } else {
                remove_administrator(user).await
            };
            flow.answered(access, refresh, answer);
        });
    };
    let close = move || flow.close();
    view! {
        <Dialog
            open=Signal::derive(move || change.with(Option::is_some))
            on_close=move |()| close()
            title=title
            id="perfil-admin"
        >
            <p>
                {move || if change.get() == Some(true) {
                    "Va a poder entrar a la consola y hacer todo lo que hace un administrador: ver y \
                     editar a todas las personas, cambiar los ajustes de la organización y los \
                     permisos de los roles."
                } else {
                    "Deja de entrar a la consola. Sigue en Nexo con sus otros roles: Colaborador y, \
                     si tiene equipo, Líder."
                }}
            </p>
            {move || failed.get().map(|text| view! {
                <p role="alert" class="mt-3 text-sm text-danger-fg">{text}</p>
            })}
            <DialogFooter slot>
                <Button variant=ButtonVariant::Text attr:data-autofocus="" on:click=move |_| close()>
                    "Cancelar"
                </Button>
                {move || if change.get() == Some(true) {
                    Either::Left(view! {
                        <Button icon=IconName::Shield disabled=Signal::derive(move || busy.get()) on:click=confirm>
                            "Darle el rol"
                        </Button>
                    })
                } else {
                    Either::Right(view! {
                        <Button variant=ButtonVariant::Danger icon=IconName::UserX disabled=Signal::derive(move || busy.get()) on:click=confirm>
                            "Quitar"
                        </Button>
                    })
                }}
            </DialogFooter>
        </Dialog>
    }
}

#[cfg(test)]
mod tests {
    use super::super::users::PAGE_HREF;
    use super::*;

    #[test]
    fn leaving_asks_first_only_with_something_changed() {
        Owner::new().with(|| {
            let leaving = Leaving::new();
            assert!(leaving.to(PAGE_HREF.to_owned()));
            assert_eq!(leaving.asking.get_untracked(), None);
            leaving.touched.set(true);
            assert!(!leaving.to(PAGE_HREF.to_owned()));
            assert_eq!(leaving.asking.get_untracked().as_deref(), Some(PAGE_HREF));
            // Discarded: it goes where it was going, and nothing is left to
            // ask about.
            assert_eq!(leaving.discard().as_deref(), Some(PAGE_HREF));
            assert_eq!(leaving.asking.get_untracked(), None);
            assert!(leaving.to(PAGE_HREF.to_owned()));
        });
    }

    /// The effect and the input's handler of [`UserProfilePage`], with the
    /// card of the URL: a full load with a card open, then one input.
    #[tokio::test]
    async fn one_change_of_a_card_is_unsaved_until_another_one_opens() {
        // The executor that a server sets up with its routes.
        let _ = leptos_axum::generate_route_list(|| ());
        let owner = Owner::new();
        owner.set();
        let url = RwSignal::new(Some("trabajo"));
        let card = Memo::new(move |_| url.get().map(str::to_owned));
        let leaving = Leaving::new();
        Effect::new_isomorphic(leaving.follow(card));
        settle().await;
        assert!(!leaving.touched.get_untracked(), "just opened");
        leaving.changed(card);
        settle().await;
        assert!(leaving.touched.get_untracked(), "one change");

        // Closed (saved, or "Cancelar"): nothing is left to ask about, and
        // what is typed outside a card is not a change of one.
        url.set(None);
        settle().await;
        assert!(!leaving.touched.get_untracked(), "closed");
        leaving.changed(card);
        assert!(!leaving.touched.get_untracked(), "no card");

        // Opened again: the first change counts here too.
        url.set(Some("basica"));
        settle().await;
        leaving.changed(card);
        settle().await;
        assert!(leaving.touched.get_untracked(), "another card");
    }

    /// Lets the effects that are due run.
    async fn settle() {
        for _ in 0..5 {
            leptos::task::tick().await;
        }
    }

    #[test]
    fn every_link_to_another_page_leaves_the_card() {
        let params = ParamsMap::new();
        for section in Section::ALL {
            let href = profile_href(&params, Uuid::nil(), section, None);
            assert!(leads_away(&href), "{href}");
        }
        for href in [PAGE_HREF, "/admin/segmentacion", "/admin/roles?ver=lider"] {
            assert!(leads_away(href), "{href}");
        }
        for href in ["mailto:ana@nexo.test", "tel:+5491112345678"] {
            assert!(!leads_away(href), "{href}");
        }
    }
}

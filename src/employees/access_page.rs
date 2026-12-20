//! RR.HH.'s side of the access links in the users list (S3 and S10 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10b), after the "Nuevo
//! usuario" menu of `design/usuarios-roles-ajustes/01-usuarios-lista.html`
//! and the admin states of `03-invitar-y-acceso.html`, built with
//! [`crate::ui`]:
//!
//! - "Nuevo usuario" opens a menu ([`new_user_items`]): "Crear usuario"
//!   (the create-user wizard, [`super::new_user_page`]), "Invitar usuario"
//!   and "Recordar ingreso". Only who holds `usuarios.editar` gets it.
//! - "Invitar usuario": first name, last name and e-mail
//!   ([`super::access::invite_user`]), then the link ready to copy with
//!   its expiry in the company's zone; the list is read again, so the
//!   person shows up "Sin ingresar".
//! - "Recordar ingreso": the people who never signed in, each with
//!   "Copiar enlace nuevo" ([`super::access::renew_invitation`]): S10 has
//!   no e-mail, so the reminder is a new link to copy. The new link shows
//!   up with its own copy button: the click that copies it is a gesture
//!   of its own, which Safari requires once a request was awaited. A
//!   failed page keeps the rows shown and offers to try it again. A row's
//!   "Copiar enlace de nuevo" opens it for that person alone.
//! - Where a refusal of the invitation shows: [`invite_refusal_field`],
//!   over the known refusals of the e-mail.
//! - "Restablecer contraseña" of a row: the reset link
//!   ([`super::access::reset_password_link`]), valid for 24 hours.
//!
//! The server answers a path; the screen prefixes the origin it is served
//! from (`window.location.origin`, [`link_url`]). A link lives only in the
//! dialog that asked for it: in a signal created when the dialog opens and
//! disposed when it closes, never in the URL nor in storage.

use chrono::{NaiveDate, NaiveDateTime};
use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use uuid::Uuid;

use super::access::{invite_user, is_already_has_user, renew_invitation, reset_password_link};
use super::new_user_page::{wizard_href, WizardStep};
use super::users::{
    list_users, Invitation, UserRow, UserState, UsersCursor, UsersInput, UsersPage,
};
use super::users_page::{ROW_LINK, ROW_RESET};
use super::{DUPLICATE_EMAIL, EMAIL_INVALID};
use crate::attendance::clock::refusal_text;
use crate::auth::access::{IssuedLink, LinkPurpose};
use crate::permissions::{held, Permission};
use crate::ui::{
    button_class, Avatar, Button, ButtonSize, ButtonType, ButtonVariant, CopyField, CopyState,
    Dialog, DialogFooter, Icon, IconName, InputKind, MenuButton, MenuItem, Skeleton, SkeletonKind,
    TextField,
};

/// Which dialog of the access links is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessDialog {
    /// "Invitar usuario".
    Invite,
    /// "Recordar ingreso": everyone who never signed in, or this one row.
    Remind(Option<UserRow>),
    /// "Restablecer contraseña" of the legajo `id`.
    Reset {
        id: Uuid,
        name: String,
        first_name: String,
    },
}

/// What the page keeps of the access links: which dialog is open, and the
/// counter the list is read again with (it is the list's own refresh).
#[derive(Clone, Copy)]
pub struct AccessUi {
    pub dialog: RwSignal<Option<AccessDialog>>,
    pub refresh: RwSignal<u64>,
}

impl AccessUi {
    pub fn new() -> Self {
        Self {
            dialog: RwSignal::new(None),
            refresh: RwSignal::new(0),
        }
    }

    fn close(self) {
        self.dialog.set(None);
    }
}

impl Default for AccessUi {
    fn default() -> Self {
        Self::new()
    }
}

/// Where a reminder row stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RowCopy {
    /// Nothing asked yet.
    #[default]
    Idle,
    /// The new link is on its way.
    Busy,
    /// A new link arrived: shown with its own copy button, so the click
    /// that copies it is a gesture of its own (Safari drops the one of a
    /// click once a request was awaited); `copied` once it was copied.
    Ready {
        url: String,
        expires_on: NaiveDate,
        copied: bool,
    },
    /// The server refused it.
    Failed(String),
}

/// Where a refusal of the invitation is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InviteField {
    /// Under the e-mail, instead of its help.
    Email,
    /// Above the answers.
    General,
}

/// Where the invitation shows the refusal `text`: one of the known
/// refusals of the e-mail goes under it, anything else above the answers.
pub fn invite_refusal_field(text: &str) -> InviteField {
    if text == EMAIL_INVALID || text == DUPLICATE_EMAIL || is_already_has_user(text) {
        InviteField::Email
    } else {
        InviteField::General
    }
}

/// The dialog a row's menu entry `action` opens for `row`, if any.
pub fn row_dialog(action: &str, row: &UserRow) -> Option<AccessDialog> {
    match action {
        ROW_RESET => Some(AccessDialog::Reset {
            id: row.id,
            name: row.full_name(),
            first_name: row.first_name.clone(),
        }),
        ROW_LINK => Some(AccessDialog::Remind(Some(row.clone()))),
        _ => None,
    }
}

const DATE: &str = "%d/%m/%Y";

/// The entries of "Nuevo usuario", in the artboard's order.
pub fn new_user_items() -> Vec<MenuItem> {
    vec![
        // The create-user wizard (T10c, [`super::new_user_page`]).
        MenuItem::new("crear", "Crear usuario")
            .with_icon(IconName::UserPlus)
            .with_detail("Cargás sus datos y le elegís una contraseña."),
        MenuItem::new("invitar", "Invitar usuario")
            .with_icon(IconName::Link)
            .with_detail("Generás un enlace para que elija su contraseña."),
        MenuItem::new("recordar", "Recordar ingreso")
            .with_icon(IconName::RotateCcw)
            .with_detail("Volvés a copiar el enlace de quienes no ingresaron."),
    ]
}

/// "Vence el 21/12/2026 a las 18:40 (en 7 días)." for a link of `purpose`
/// expiring at `local` (the company's zone).
pub fn expiry_text(local: NaiveDateTime, purpose: LinkPurpose) -> String {
    format!(
        "Vence el {} a las {} (en {}).",
        local.format(DATE),
        local.format("%H:%M"),
        purpose.validity_text()
    )
}

/// Where the stored invitation of a row stands: "Su invitación vence el …"
/// or "venció el …"; `None` without one.
pub fn invitation_text(invitation: Option<Invitation>) -> Option<String> {
    invitation.map(|invitation| {
        let verb = if invitation.expired {
            "venció"
        } else {
            "vence"
        };
        format!(
            "Su invitación {verb} el {}",
            invitation.expires_on.format(DATE)
        )
    })
}

/// The link at `path` as the browser at `origin` opens it.
pub fn link_url(origin: &str, path: &str) -> String {
    format!("{origin}{path}")
}

/// The link at `path` with the origin the page is served from.
fn absolute(path: &str) -> String {
    #[cfg(feature = "hydrate")]
    if let Ok(origin) = window().location().origin() {
        return link_url(&origin, path);
    }
    path.to_owned()
}

/// The first line of "Recordar ingreso" for `total` people.
pub fn remind_intro(total: u64) -> String {
    let how = format!(
        "Copiá un enlace nuevo y mandáselo: cada vez que copiás uno, el anterior deja de \
         funcionar. Vence a los {}.",
        LinkPurpose::Invitation.validity_text()
    );
    match total {
        0 => "Todas las personas con usuario ya entraron a Nexo.".to_owned(),
        1 => format!("Esta persona todavía no entró a Nexo. {how}"),
        n => format!("Estas {n} personas todavía no entraron a Nexo. {how}"),
    }
}

/// "Nuevo usuario" and its menu, for who holds `usuarios.editar`.
#[component]
pub fn NewUserActions(access: AccessUi) -> impl IntoView {
    let editor = held().has(Permission::UsersEdit);
    let query = use_query_map();
    let navigate = use_navigate();
    editor.then(|| {
        let on_select = move |key: String| match key.as_str() {
            "crear" => navigate(
                &wizard_href(&query.get_untracked(), WizardStep::Required),
                Default::default(),
            ),
            "invitar" => access.dialog.set(Some(AccessDialog::Invite)),
            "recordar" => access.dialog.set(Some(AccessDialog::Remind(None))),
            _ => {}
        };
        view! {
            <MenuButton
                items=new_user_items()
                on_select
                label="Nuevo usuario"
                id="usuarios-nuevo"
                class=button_class(ButtonVariant::Primary, ButtonSize::Md)
            >
                <Icon name=IconName::UserPlus size=18 class="shrink-0"/>
                "Nuevo usuario"
                <Icon name=IconName::ChevronDown size=18 class="shrink-0"/>
            </MenuButton>
        }
    })
}

/// The three dialogs, each shown while [`AccessUi::dialog`] says so.
#[component]
pub fn AccessDialogs(access: AccessUi) -> impl IntoView {
    view! {
        <InviteDialog access/>
        <RemindDialog access/>
        <ResetDialog access/>
    }
}

// ---------------------------------------------------------------------------
// Invitar usuario
// ---------------------------------------------------------------------------

/// Where the invitation stands, as the footer shows it (the link itself
/// stays in the body).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InviteStep {
    #[default]
    Form,
    Busy,
    Done,
}

const INVITE_FORM: &str = "usuarios-invitar-form";

#[component]
fn InviteDialog(access: AccessUi) -> impl IntoView {
    let open = Memo::new(move |_| matches!(access.dialog.get(), Some(AccessDialog::Invite)));
    let step = RwSignal::new(InviteStep::Form);
    // The next opening starts with the form again.
    let close = move || {
        step.set(InviteStep::Form);
        access.close();
    };
    view! {
        <Dialog
            open
            on_close=move |()| close()
            title="Invitar usuario"
            id="usuarios-invitar"
            role="dialog"
        >
            <InviteBody access step/>
            <DialogFooter slot>
                {move || match step.get() {
                    InviteStep::Done => Either::Left(view! {
                        <Button on:click=move |_| close()>"Listo"</Button>
                    }),
                    current => Either::Right(view! {
                        <Button variant=ButtonVariant::Text on:click=move |_| close()>
                            "Cancelar"
                        </Button>
                        <Button
                            kind=ButtonType::Submit
                            icon=IconName::Link
                            disabled=current == InviteStep::Busy
                            attr:form=INVITE_FORM
                        >
                            "Generar enlace"
                        </Button>
                    }),
                }}
            </DialogFooter>
        </Dialog>
    }
}

/// The link of an invitation, once issued.
#[derive(Clone, Debug)]
pub struct Ready {
    pub name: String,
    pub first_name: String,
    pub url: String,
    pub expires_local: NaiveDateTime,
}

/// The invitation's own state: created with each opening of its dialog and
/// dropped with it.
#[derive(Clone, Copy)]
pub struct InviteState {
    pub first: RwSignal<String>,
    pub last: RwSignal<String>,
    pub email: RwSignal<String>,
    pub error: RwSignal<Option<String>>,
    pub email_error: RwSignal<Option<String>>,
    pub ready: RwSignal<Option<Ready>>,
}

impl InviteState {
    pub fn new() -> Self {
        Self {
            first: RwSignal::new(String::new()),
            last: RwSignal::new(String::new()),
            email: RwSignal::new(String::new()),
            error: RwSignal::new(None),
            email_error: RwSignal::new(None),
            ready: RwSignal::new(None),
        }
    }

    /// The server's `answer`: the link, with the list read again (the
    /// person exists now, whether or not the dialog is still open), or the
    /// refusal where it belongs ([`invite_refusal_field`]). The step moves
    /// only while the dialog is open.
    pub fn answered(
        self,
        access: AccessUi,
        step: RwSignal<InviteStep>,
        answer: Result<IssuedLink, ServerFnError>,
    ) {
        match answer {
            Ok(link) => {
                access.refresh.try_update(|n| *n += 1);
                let (first, last) = (
                    self.first.try_get_untracked().unwrap_or_default(),
                    self.last.try_get_untracked().unwrap_or_default(),
                );
                let shown = self.ready.try_set(Some(Ready {
                    name: format!("{} {}", first.trim(), last.trim()),
                    first_name: first.trim().to_owned(),
                    url: absolute(&link.path),
                    expires_local: link.expires_local,
                }));
                if shown.is_none() {
                    step.try_set(InviteStep::Done);
                }
            }
            Err(err) => {
                let text = refusal_text(&err);
                let target = match invite_refusal_field(&text) {
                    InviteField::Email => self.email_error,
                    InviteField::General => self.error,
                };
                if target.try_set(Some(text)).is_none() {
                    step.try_set(InviteStep::Form);
                }
            }
        }
    }
}

impl Default for InviteState {
    fn default() -> Self {
        Self::new()
    }
}

/// The form, then the link: its state is created with each opening and
/// dropped with it.
#[component]
fn InviteBody(access: AccessUi, step: RwSignal<InviteStep>) -> impl IntoView {
    let form = InviteState::new();
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if step.get_untracked() == InviteStep::Busy {
            return;
        }
        step.set(InviteStep::Busy);
        form.error.set(None);
        form.email_error.set(None);
        let (first_name, last_name, address) = (
            form.first.get_untracked(),
            form.last.get_untracked(),
            form.email.get_untracked(),
        );
        leptos::task::spawn_local(async move {
            let answer = invite_user(first_name, last_name, address).await;
            form.answered(access, step, answer);
        });
    };
    move || match form.ready.get() {
        Some(ready) => Either::Left(view! {
            <InvitationReady
                name=ready.name
                first_name=ready.first_name
                url=ready.url
                expires_local=ready.expires_local
            />
        }),
        None => Either::Right(view! {
            <form id=INVITE_FORM on:submit=submit>
                <InviteForm
                    first=form.first
                    last=form.last
                    email=form.email
                    error=form.error.into()
                    email_error=form.email_error.into()
                />
            </form>
        }),
    }
}

/// `#invitar` and `#invitar-error`: the explanation and the three fields.
#[component]
pub fn InviteForm(
    first: RwSignal<String>,
    last: RwSignal<String>,
    email: RwSignal<String>,
    /// A refusal that is not about the e-mail.
    error: Signal<Option<String>>,
    /// A refusal of the e-mail: shown under it, instead of its help.
    email_error: Signal<Option<String>>,
) -> impl IntoView {
    let failing = Memo::new(move |_| email_error.with(Option::is_some));
    view! {
        <p class="mb-5">
            "Generamos un enlace para que la persona elija su contraseña y entre a Nexo. \
             Nexo no manda correos: el enlace lo compartís vos."
        </p>
        <div class="grid gap-4 sm:grid-cols-2">
            <TextField label="Nombre" value=first required=true/>
            <TextField label="Apellido" value=last required=true/>
            <div class="sm:col-span-2">
                {move || {
                    // A blank help is none: the error takes its place.
                    let help = if failing.get() { "" } else { "Va a ser su usuario para ingresar." };
                    view! {
                        <TextField
                            label="Email"
                            value=email
                            kind=InputKind::Email
                            required=true
                            placeholder="nombre@empresa.com"
                            help=help
                            error=email_error
                        />
                    }
                }}
            </div>
        </div>
        {move || error.get().map(|text| view! {
            <p role="alert" class="mt-4 rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                {text}
            </p>
        })}
    }
}

/// `#enlace` and `#copiado`: the person is invited, the link is ready.
#[component]
pub fn InvitationReady(
    name: String,
    first_name: String,
    url: String,
    expires_local: NaiveDateTime,
) -> impl IntoView {
    view! {
        <div class="flex flex-col gap-5">
            <div class="flex items-start gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-success-subtle text-success-fg">
                    <Icon name=IconName::CircleCheck/>
                </span>
                <div>
                    <b class="font-semibold text-ink">{format!("Listo: {name} quedó invitada")}</b>
                    <p>"Aparece en Usuarios como «Sin ingresar» hasta que elija su contraseña."</p>
                </div>
            </div>
            <div class="flex flex-col gap-2">
                <CopyField label="Enlace de invitación" value=url id="usuarios-enlace"/>
                <Expiry text=expiry_text(expires_local, LinkPurpose::Invitation)/>
            </div>
            <Note text=format!(
                "Mandáselo por el canal que uses con {first_name}. Quien tenga el enlace puede \
                 elegir la contraseña de esta cuenta: no lo compartas en grupos."
            )/>
        </div>
    }
}

/// The expiry of a link, with its clock.
#[component]
fn Expiry(text: String) -> impl IntoView {
    view! {
        <span class="flex items-center gap-2 text-sm text-ink-muted">
            <Icon name=IconName::Clock size=16 class="shrink-0"/>
            {text}
        </span>
    }
}

/// The informative note of a link.
#[component]
fn Note(text: String) -> impl IntoView {
    view! {
        <p class="flex items-start gap-2 rounded-control bg-info-subtle px-3 py-2 text-sm text-info-fg">
            <Icon name=IconName::Info size=16 class="mt-0.5 shrink-0"/>
            <span>{text}</span>
        </p>
    }
}

// ---------------------------------------------------------------------------
// Recordar ingreso
// ---------------------------------------------------------------------------

#[component]
fn RemindDialog(access: AccessUi) -> impl IntoView {
    let open = Memo::new(move |_| matches!(access.dialog.get(), Some(AccessDialog::Remind(_))));
    view! {
        <Dialog
            open
            on_close=move |()| access.close()
            title="Recordar ingreso"
            id="usuarios-recordar"
            role="dialog"
        >
            {move || {
                let only = match access.dialog.get_untracked() {
                    Some(AccessDialog::Remind(only)) => only,
                    _ => None,
                };
                view! { <RemindBody access only/> }
            }}
            <DialogFooter slot>
                <Button on:click=move |_| access.close()>"Listo"</Button>
            </DialogFooter>
        </Dialog>
    }
}

/// What "Recordar ingreso" holds: the rows shown, how many there are, the
/// page that failed (and where it starts) and whether one is on its way.
/// A failed page never takes away the rows already shown.
#[derive(Clone, Copy)]
pub struct RemindState {
    pub rows: RwSignal<Vec<UserRow>>,
    pub total: RwSignal<Option<u64>>,
    pub failed: RwSignal<Option<(Option<UsersCursor>, String)>>,
    pub loading: RwSignal<bool>,
}

impl RemindState {
    /// Everyone who never signed in (to be read), or `only` that one.
    pub fn new(only: Option<UserRow>) -> Self {
        let total = only.is_some().then_some(1);
        Self {
            rows: RwSignal::new(only.into_iter().collect()),
            total: RwSignal::new(total),
            failed: RwSignal::new(None),
            loading: RwSignal::new(false),
        }
    }

    /// A page arrived: its rows join the ones shown (never twice).
    pub fn loaded(self, page: UsersPage) {
        self.rows.try_update(|rows| {
            for row in page.rows {
                if !rows.iter().any(|seen| seen.id == row.id) {
                    rows.push(row);
                }
            }
        });
        self.total.try_set(Some(page.total));
        self.failed.try_set(None);
        self.loading.try_set(false);
    }

    /// The page after `after` (the first one: `None`) was refused.
    pub fn refused(self, after: Option<UsersCursor>, text: String) {
        self.failed.try_set(Some((after, text)));
        self.loading.try_set(false);
    }
}

/// The people who never signed in (or `only` that one), each with its
/// button. Everyone is read from the list's server function, filtered by
/// "Sin ingresar", a page at a time.
#[component]
fn RemindBody(access: AccessUi, only: Option<UserRow>) -> impl IntoView {
    let single = only.is_some();
    let state = RemindState::new(only);
    let on_fetch = Callback::new(move |after: Option<UsersCursor>| {
        if state.loading.get_untracked() {
            return;
        }
        state.loading.set(true);
        leptos::task::spawn_local(async move {
            let filter = UsersInput {
                states: vec![UserState::NotSignedIn.slug().to_owned()],
                ..UsersInput::default()
            };
            match list_users(filter, after).await {
                Ok(page) => state.loaded(page),
                Err(err) => state.refused(after, refusal_text(&err)),
            }
        });
    });
    // Everyone: asked once the dialog is up in the browser.
    Effect::new(move |_| {
        if !single {
            on_fetch.run(None);
        }
    });
    view! { <RemindList state access on_fetch/> }
}

/// What [`RemindList`] is showing: only a new phase rebuilds it, so the
/// rows a page appends (or a new count) keep the state of the ones shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RemindPhase {
    /// The first page failed: its refusal and the retry.
    FirstFailed,
    /// The first page is on its way.
    Loading,
    /// Rows to show.
    Shown,
}

/// The rows of "Recordar ingreso", "Cargar más" and, when a page failed,
/// its refusal with "Reintentar" for that same page.
#[component]
pub fn RemindList(
    state: RemindState,
    access: AccessUi,
    /// Asks for the page after this row (the first one: `None`).
    on_fetch: Callback<Option<UsersCursor>>,
) -> impl IntoView {
    let phase = Memo::new(move |_| {
        let failed_first = state
            .failed
            .with(|failed| matches!(failed, Some((None, _))));
        match state.total.get() {
            Some(_) => RemindPhase::Shown,
            None if failed_first => RemindPhase::FirstFailed,
            None => RemindPhase::Loading,
        }
    });
    let retry = move || {
        state.failed.with(|failed| {
            failed.clone().map(|(after, text)| {
                view! {
                    <div role="alert" class="mt-3 flex flex-wrap items-center gap-3 rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                        <span class="flex-1">{text}</span>
                        <Button
                            variant=ButtonVariant::Outline
                            size=ButtonSize::Sm
                            disabled=Signal::derive(move || state.loading.get())
                            on:click=move |_| on_fetch.run(after)
                        >
                            "Reintentar"
                        </Button>
                    </div>
                }
            })
        })
    };
    let more = move || {
        let pending = state
            .total
            .get()
            .is_some_and(|total| state.rows.with(|rows| (rows.len() as u64) < total));
        (pending && state.failed.with(Option::is_none)).then(|| {
            view! {
                <div class="mt-3 flex justify-center">
                    <Button
                        variant=ButtonVariant::Outline
                        disabled=Signal::derive(move || state.loading.get())
                        on:click=move |_| {
                            let last = state.rows.with_untracked(|rows| rows.last().map(UserRow::cursor));
                            if last.is_some() {
                                on_fetch.run(last);
                            }
                        }
                    >
                        "Cargar más"
                    </Button>
                </div>
            }
        })
    };
    move || match phase.get() {
        RemindPhase::FirstFailed => EitherOf3::A(view! { {retry} }),
        RemindPhase::Loading => EitherOf3::B(view! {
            <Skeleton kind=SkeletonKind::List rows=3 label="Cargando a quienes no ingresaron…"/>
        }),
        RemindPhase::Shown => EitherOf3::C(view! {
            <p class="mb-4">{move || remind_intro(state.total.get().unwrap_or_default())}</p>
            <ul class="flex flex-col divide-y divide-line">
                <For
                    each=move || state.rows.get()
                    key=|row| row.id
                    children=move |row| view! { <RemindRow row copy=RowCopy::Idle access/> }
                />
            </ul>
            {retry}
            {more}
        }),
    }
}

/// A new invitation link's `answer` for one reminder row: shown to copy,
/// with the list read again (its rows show the expiry), or the refusal.
pub fn renewed(
    state: RwSignal<RowCopy>,
    access: Option<AccessUi>,
    answer: Result<IssuedLink, ServerFnError>,
) {
    match answer {
        Ok(link) => {
            if let Some(access) = access {
                access.refresh.try_update(|n| *n += 1);
            }
            state.try_set(RowCopy::Ready {
                url: absolute(&link.path),
                expires_on: link.expires_local.date(),
                copied: false,
            });
        }
        Err(err) => {
            state.try_set(RowCopy::Failed(refusal_text(&err)));
        }
    }
}

/// One person of "Recordar ingreso": their invitation and "Copiar enlace
/// nuevo", which issues a new link (the previous one stops working) and
/// shows it with its own copy button.
#[component]
pub fn RemindRow(
    row: UserRow,
    /// Where it starts.
    copy: RowCopy,
    /// The list, read again after a new link (its rows show the expiry).
    #[prop(optional)]
    access: Option<AccessUi>,
) -> impl IntoView {
    let state = RwSignal::new(copy);
    let name = row.full_name();
    let id = row.id;
    let status = invitation_text(row.invitation);
    let issue = move |_| {
        if state.get_untracked() == RowCopy::Busy {
            return;
        }
        state.set(RowCopy::Busy);
        leptos::task::spawn_local(async move {
            renewed(state, access, renew_invitation(id.to_string()).await);
        });
    };
    let mark_copied = Callback::new(move |()| {
        state.update(|current| {
            if let RowCopy::Ready { copied, .. } = current {
                *copied = true;
            }
        });
    });
    let field_label = format!("Enlace de invitación de {name}");
    let ready_url = Memo::new(move |_| {
        state.with(|state| match state {
            RowCopy::Ready { url, .. } => Some(url.clone()),
            _ => None,
        })
    });
    view! {
        <li class="flex flex-wrap items-center gap-3 py-3">
            <Avatar name=name.clone() size=crate::ui::AvatarSize::Md decorative=true/>
            <span class="flex min-w-0 flex-1 flex-col">
                <b class="font-semibold text-ink">{name}</b>
                {move || match state.get() {
                    RowCopy::Ready { expires_on, copied, .. } => {
                        let text = if copied {
                            format!("Enlace nuevo copiado. Vence el {}.", expires_on.format(DATE))
                        } else {
                            format!("Enlace nuevo listo. Vence el {}.", expires_on.format(DATE))
                        };
                        EitherOf3::A(view! {
                            <small class="flex items-center gap-1 text-sm text-success-fg">
                                <Icon name=IconName::Check size=14 class="shrink-0"/>
                                {text}
                            </small>
                        })
                    }
                    RowCopy::Failed(text) => EitherOf3::B(view! {
                        <small class="text-sm text-danger-fg">{text}</small>
                    }),
                    RowCopy::Idle | RowCopy::Busy => EitherOf3::C(
                        status.clone().map(|text| view! { <small class="text-sm text-ink-muted">{text}</small> }),
                    ),
                }}
            </span>
            {move || {
                let current = state.get();
                (!matches!(current, RowCopy::Ready { .. })).then(|| view! {
                    <Button
                        variant=ButtonVariant::Outline
                        icon=IconName::Copy
                        disabled=current == RowCopy::Busy
                        on:click=issue
                    >
                        "Copiar enlace nuevo"
                    </Button>
                })
            }}
            // Mounted once per new link: copying it changes the row's state
            // without rebuilding the field (its button keeps the focus).
            {move || ready_url.get().map(|url| {
                let copied = state.with_untracked(|state| {
                    matches!(state, RowCopy::Ready { copied: true, .. })
                });
                view! {
                    <div class="w-full">
                        <CopyField
                            label=field_label.clone()
                            value=url
                            initial=if copied { CopyState::Copied } else { CopyState::Idle }
                            on_copied=mark_copied
                        />
                    </div>
                }
            })}
        </li>
    }
}

// ---------------------------------------------------------------------------
// Restablecer contraseña
// ---------------------------------------------------------------------------

#[component]
fn ResetDialog(access: AccessUi) -> impl IntoView {
    let open = Memo::new(move |_| matches!(access.dialog.get(), Some(AccessDialog::Reset { .. })));
    let title = Signal::derive(move || match access.dialog.get() {
        Some(AccessDialog::Reset { name, .. }) => format!("Restablecer la contraseña de {name}"),
        _ => String::new(),
    });
    view! {
        <Dialog
            open
            on_close=move |()| access.close()
            title
            id="usuarios-restablecer"
            role="dialog"
        >
            {move || match access.dialog.get_untracked() {
                Some(AccessDialog::Reset { id, first_name, .. }) => {
                    Some(view! { <ResetBody id first_name/> })
                }
                _ => None,
            }}
            <DialogFooter slot>
                <Button on:click=move |_| access.close()>"Listo"</Button>
            </DialogFooter>
        </Dialog>
    }
}

/// Asks for the reset link once the dialog is up in the browser; the link
/// is dropped with the dialog.
#[component]
fn ResetBody(id: Uuid, first_name: String) -> impl IntoView {
    let outcome = RwSignal::new(None::<Result<(String, NaiveDateTime), String>>);
    Effect::new(move |_| {
        leptos::task::spawn_local(async move {
            let answer = reset_password_link(id.to_string())
                .await
                .map(|link| (absolute(&link.path), link.expires_local))
                .map_err(|err| refusal_text(&err));
            outcome.try_set(Some(answer));
        });
    });
    view! { <ResetOutcome first_name outcome=outcome.into()/> }
}

/// `#restablecer`: while the link comes, the link, or why not.
#[component]
pub fn ResetOutcome(
    first_name: String,
    outcome: Signal<Option<Result<(String, NaiveDateTime), String>>>,
) -> impl IntoView {
    let first_name = StoredValue::new(first_name);
    move || match outcome.get() {
        None => EitherOf3::A(view! { <p aria-live="polite">"Generando el enlace…"</p> }),
        Some(Err(text)) => EitherOf3::B(view! {
            <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                {text}
            </p>
        }),
        Some(Ok((url, expires_local))) => {
            let first = first_name.get_value();
            EitherOf3::C(view! {
                <div class="flex flex-col gap-5">
                    <p>
                        {format!(
                            "Con este enlace {first} elige una contraseña nueva. Hasta que lo \
                             use, sigue entrando con la actual."
                        )}
                    </p>
                    <div class="flex flex-col gap-2">
                        <CopyField label="Enlace para restablecer" value=url id="usuarios-restablecer-enlace"/>
                        <Expiry text=expiry_text(expires_local, LinkPurpose::Reset)/>
                    </div>
                    <Note text=format!(
                        "Nexo no manda correos: compartí el enlace solo con {first}, por un canal privado."
                    )/>
                </div>
            })
        }
    }
}

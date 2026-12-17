//! RR.HH.'s side of the access links in the users list (S3 and S10 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10b), after the "Nuevo
//! usuario" menu of `design/usuarios-roles-ajustes/01-usuarios-lista.html`
//! and the admin states of `03-invitar-y-acceso.html`, built with
//! [`crate::ui`]:
//!
//! - "Nuevo usuario" opens a menu ([`new_user_items`]): "Crear usuario"
//!   (until T10c, the legajo form as before), "Invitar usuario" and
//!   "Recordar ingreso". Only who holds `usuarios.editar` gets it.
//! - "Invitar usuario": first name, last name and e-mail
//!   ([`super::access::invite_user`]), then the link ready to copy with
//!   its expiry in the company's zone; the list is read again, so the
//!   person shows up "Sin ingresar".
//! - "Recordar ingreso": the people who never signed in, each with
//!   "Copiar enlace nuevo" ([`super::access::renew_invitation`]): S10 has
//!   no e-mail, so the reminder is a new link on the clipboard. A row's
//!   "Copiar enlace de nuevo" opens it for that person alone.
//! - "Restablecer contraseña" of a row: the reset link
//!   ([`super::access::reset_password_link`]), valid for 24 hours.
//!
//! The server answers a path; the screen prefixes the origin it is served
//! from (`window.location.origin`, [`link_url`]). A link lives only in the
//! dialog that asked for it: in a signal created when the dialog opens and
//! disposed when it closes, never in the URL nor in storage.

use chrono::{NaiveDate, NaiveDateTime};
use leptos::either::{Either, EitherOf3, EitherOf4};
use leptos::prelude::*;
use uuid::Uuid;

use super::access::{invite_user, renew_invitation, reset_password_link};
use super::users::{list_users, Invitation, UserRow, UserState, UsersInput};
use crate::attendance::clock::refusal_text;
use crate::auth::access::LinkPurpose;
use crate::permissions::{held, Permission};
use crate::ui::{
    button_class, copy_text, Avatar, Button, ButtonSize, ButtonType, ButtonVariant, CopyField,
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
    /// A new link is on the clipboard.
    Copied { expires_on: NaiveDate },
    /// A new link the browser could not copy: shown to copy by hand.
    Manual { url: String, expires_on: NaiveDate },
    /// The server refused it.
    Failed(String),
}

const DATE: &str = "%d/%m/%Y";

/// The entries of "Nuevo usuario", in the artboard's order.
pub fn new_user_items() -> Vec<MenuItem> {
    vec![
        // T10c gives it the wizard and its line (L41).
        MenuItem::new("crear", "Crear usuario").with_icon(IconName::UserPlus),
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
    const HOW: &str = "Copiá un enlace nuevo y mandáselo: cada vez que copiás uno, el \
                       anterior deja de funcionar. Vence a los 7 días.";
    match total {
        0 => "Todas las personas con usuario ya entraron a Nexo.".to_owned(),
        1 => format!("Esta persona todavía no entró a Nexo. {HOW}"),
        n => format!("Estas {n} personas todavía no entraron a Nexo. {HOW}"),
    }
}

/// "Nuevo usuario" and its menu, for who holds `usuarios.editar`.
#[component]
pub fn NewUserActions(
    access: AccessUi,
    /// The page's new legajo form ("Crear usuario").
    creating: RwSignal<bool>,
) -> impl IntoView {
    let editor = held().has(Permission::UsersEdit);
    editor.then(|| {
        let on_select = move |key: String| match key.as_str() {
            "crear" => creating.set(true),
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
enum InviteStep {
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
struct Ready {
    name: String,
    first_name: String,
    url: String,
    expires_local: NaiveDateTime,
}

/// The form, then the link: its state is created with each opening and
/// dropped with it.
#[component]
fn InviteBody(access: AccessUi, step: RwSignal<InviteStep>) -> impl IntoView {
    let first = RwSignal::new(String::new());
    let last = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let email_error = RwSignal::new(None::<String>);
    let ready = RwSignal::new(None::<Ready>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if step.get_untracked() == InviteStep::Busy {
            return;
        }
        step.set(InviteStep::Busy);
        error.set(None);
        email_error.set(None);
        let (first_name, last_name, address) = (
            first.get_untracked(),
            last.get_untracked(),
            email.get_untracked(),
        );
        leptos::task::spawn_local(async move {
            let answer = invite_user(first_name.clone(), last_name.clone(), address).await;
            match answer {
                Ok(link) => {
                    // The person exists now, whether or not the dialog is
                    // still open: the list shows them "Sin ingresar".
                    access.refresh.try_update(|n| *n += 1);
                    let shown = ready.try_set(Some(Ready {
                        name: format!("{} {}", first_name.trim(), last_name.trim()),
                        first_name: first_name.trim().to_owned(),
                        url: absolute(&link.path),
                        expires_local: link.expires_local,
                    }));
                    if shown.is_none() {
                        step.try_set(InviteStep::Done);
                    }
                }
                Err(err) => {
                    let text = refusal_text(&err);
                    let target = if text.contains("email") {
                        email_error
                    } else {
                        error
                    };
                    if target.try_set(Some(text)).is_none() {
                        step.try_set(InviteStep::Form);
                    }
                }
            }
        });
    };
    move || match ready.get() {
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
                    first
                    last
                    email
                    error=error.into()
                    email_error=email_error.into()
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

/// The people who never signed in (or `only` that one), each with its
/// button. Everyone is read from the list's server function, filtered by
/// "Sin ingresar", a page at a time.
#[component]
fn RemindBody(access: AccessUi, only: Option<UserRow>) -> impl IntoView {
    let single = only.is_some();
    let rows = RwSignal::new(only.into_iter().collect::<Vec<_>>());
    let total = RwSignal::new(single.then_some(1_u64));
    let failed = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let fetch = move |after: Option<super::users::UsersCursor>| {
        loading.set(true);
        leptos::task::spawn_local(async move {
            let filter = UsersInput {
                states: vec![UserState::NotSignedIn.slug().to_owned()],
                ..UsersInput::default()
            };
            match list_users(filter, after).await {
                Ok(page) => {
                    rows.try_update(|rows| {
                        for row in page.rows {
                            if !rows.iter().any(|seen| seen.id == row.id) {
                                rows.push(row);
                            }
                        }
                    });
                    total.try_set(Some(page.total));
                }
                Err(err) => {
                    failed.try_set(Some(refusal_text(&err)));
                }
            }
            loading.try_set(false);
        });
    };
    // Everyone: asked once the dialog is up in the browser.
    Effect::new(move |_| {
        if !single {
            fetch(None);
        }
    });
    let more = move |_| {
        if let Some(last) = rows.with_untracked(|rows| rows.last().map(UserRow::cursor)) {
            fetch(Some(last));
        }
    };
    // Only a new count rebuilds the list: the rows a page appends join
    // it without resetting the ones already copied.
    let known = Memo::new(move |_| total.get());
    let has_more = move || {
        known
            .get()
            .is_some_and(|total| rows.with(|rows| (rows.len() as u64) < total))
    };
    move || {
        if let Some(text) = failed.get() {
            return EitherOf3::A(view! {
                <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                    {text}
                </p>
            });
        }
        let Some(count) = known.get() else {
            return EitherOf3::B(view! {
                <Skeleton kind=SkeletonKind::List rows=3 label="Cargando a quienes no ingresaron…"/>
            });
        };
        EitherOf3::C(view! {
            <p class="mb-4">{remind_intro(count)}</p>
            <ul class="flex flex-col divide-y divide-line">
                <For
                    each=move || rows.get()
                    key=|row| row.id
                    children=move |row| view! { <RemindRow row copy=RowCopy::Idle access/> }
                />
            </ul>
            {move || has_more().then(|| view! {
                <div class="mt-3 flex justify-center">
                    <Button
                        variant=ButtonVariant::Outline
                        disabled=Signal::derive(move || loading.get())
                        on:click=more
                    >
                        "Cargar más"
                    </Button>
                </div>
            })}
        })
    }
}

/// One person of "Recordar ingreso": their invitation and "Copiar enlace
/// nuevo", which issues a new link (the previous one stops working) and
/// copies it.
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
            match renew_invitation(id.to_string()).await {
                Ok(link) => {
                    if let Some(access) = access {
                        access.refresh.try_update(|n| *n += 1);
                    }
                    let url = absolute(&link.path);
                    let expires_on = link.expires_local.date();
                    copy_text(url.clone(), move |copied| {
                        state.try_set(if copied {
                            RowCopy::Copied { expires_on }
                        } else {
                            RowCopy::Manual { url, expires_on }
                        });
                    });
                }
                Err(err) => {
                    state.try_set(RowCopy::Failed(refusal_text(&err)));
                }
            }
        });
    };
    let field_label = format!("Enlace de invitación de {name}");
    view! {
        <li class="flex flex-wrap items-center gap-3 py-3">
            <Avatar name=name.clone() size=crate::ui::AvatarSize::Md decorative=true/>
            <span class="flex min-w-0 flex-1 flex-col">
                <b class="font-semibold text-ink">{name}</b>
                {move || match state.get() {
                    RowCopy::Copied { expires_on } => EitherOf4::A(view! {
                        <small role="status" class="flex items-center gap-1 text-sm text-success-fg">
                            <Icon name=IconName::Check size=14 class="shrink-0"/>
                            {format!("Enlace nuevo copiado. Vence el {}.", expires_on.format(DATE))}
                        </small>
                    }),
                    RowCopy::Manual { expires_on, .. } => EitherOf4::B(view! {
                        <small class="text-sm text-ink-muted">
                            {format!("Vence el {}.", expires_on.format(DATE))}
                        </small>
                    }),
                    RowCopy::Failed(text) => EitherOf4::C(view! {
                        <small class="text-sm text-danger-fg">{text}</small>
                    }),
                    RowCopy::Idle | RowCopy::Busy => EitherOf4::D(
                        status.clone().map(|text| view! { <small class="text-sm text-ink-muted">{text}</small> }),
                    ),
                }}
            </span>
            {move || {
                let current = state.get();
                let copied = matches!(current, RowCopy::Copied { .. });
                view! {
                    <Button
                        variant=ButtonVariant::Outline
                        icon=if copied { IconName::Check } else { IconName::Copy }
                        disabled=current == RowCopy::Busy
                        on:click=issue
                    >
                        {if copied { "Copiado" } else { "Copiar enlace nuevo" }}
                    </Button>
                }
            }}
            {move || match state.get() {
                RowCopy::Manual { url, .. } => Some(view! {
                    <input
                        type="text"
                        readonly=true
                        value=url
                        aria-label=field_label.clone()
                        class="h-10 w-full rounded-control border border-line-strong bg-surface-muted px-3 text-sm text-ink-muted"
                        on:focus=move |ev| {
                            use leptos::wasm_bindgen::JsCast;
                            if let Some(input) = ev
                                .target()
                                .and_then(|target| target.dyn_into::<leptos::web_sys::HtmlInputElement>().ok())
                            {
                                input.select();
                            }
                        }
                    />
                }),
                _ => None,
            }}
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

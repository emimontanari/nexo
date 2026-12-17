//! Access links (S3 and S10 of `odd/tasks/usuarios-roles-ajustes.md`, T10a;
//! the parent's defaults of L8; the public states of
//! `design/usuarios-roles-ajustes/03-invitar-y-acceso.html`).
//!
//! Nexo sends no e-mail (S10, «Enlace de invitación copiable, sin correo
//! por ahora»): RR.HH. gets a link, copies it and shares it, and the person
//! chooses their password on a public page. Two purposes
//! ([`LinkPurpose`]): an invitation, for an account that has not signed in
//! yet, valid for 7 days (`/invitacion/<token>`); a password reset, valid
//! for 24 hours (`/restablecer/<token>`), while the current password keeps
//! working until the link is used.
//!
//! - The token is 256 bits from the operating system's CSPRNG, written in
//!   hex. Only its SHA-256 is stored (`access_links.token_hash`, migration
//!   0044, like the sessions'), so a link is looked up by its hash and the
//!   token is never stored, logged nor written to any record.
//! - One live link per account and purpose: issuing a new one replaces the
//!   previous one ([`ssr::issue`]). Using a link sets the password, deletes
//!   every link of the account (single use; a reset also takes any pending
//!   invitation), ends the account's other sessions and signs the person in
//!   ([`ssr::choose_at`]).
//! - A link works while its expiry is after the instant of the request and
//!   the account's legajo is not inactive (the session lookup's rule,
//!   [`super::ssr::LEGAJO_ALLOWS_SIGN_IN`]); deactivating the legajo deletes
//!   its links. A link that does not work (unknown, expired, used, replaced,
//!   or of a deactivated person) always gets the same error card, which
//!   names neither the person nor the company.
//! - Who issues links is RR.HH.: [`crate::employees::access`].

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use leptos::either::Either;
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::attendance::clock::refusal_text;
use crate::ui::{
    field_id, Button, ButtonSize, ButtonType, ButtonVariant, Icon, IconName, InputKind, TextField,
};

/// What a link is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkPurpose {
    /// The first password of an account that has not signed in yet
    /// ("Sin ingresar"); valid for 7 days.
    Invitation,
    /// A new password for an existing account; valid for 24 hours.
    Reset,
}

impl LinkPurpose {
    /// Its value in `access_links.purpose` and in the page's form.
    pub const fn key(self) -> &'static str {
        match self {
            LinkPurpose::Invitation => "invitation",
            LinkPurpose::Reset => "reset",
        }
    }

    /// How long a link lasts, as the error card says it.
    pub const fn validity_text(self) -> &'static str {
        match self {
            LinkPurpose::Invitation => "7 días",
            LinkPurpose::Reset => "24 horas",
        }
    }
}

/// A link just issued, as RR.HH. copies it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssuedLink {
    /// The legajo of the person.
    pub employee_id: Uuid,
    /// The link's path (`/invitacion/<token>`, `/restablecer/<token>`): no
    /// public base URL is configured, so the screen that shows it prefixes
    /// the origin it is served from.
    pub path: String,
    /// When it stops working.
    pub expires_at: DateTime<Utc>,
    /// The same instant in the company's zone ("Vence el … a las …").
    pub expires_local: NaiveDateTime,
}

/// What the public page shows for a link that works.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkInfo {
    pub first_name: String,
    /// The account's e-mail: the user to sign in with.
    pub email: String,
    /// The company's name.
    pub organization: String,
    /// The day it stops working, in the company's zone.
    pub expires_on: NaiveDate,
}

/// The fewest characters a password has (L8).
pub const MIN_PASSWORD_CHARS: usize = 8;
/// The refusal of a link that does not work, whatever the reason: the
/// page shows its error card.
pub const EXPIRED: &str = "Este enlace venció.";
/// A password under [`MIN_PASSWORD_CHARS`].
pub const TOO_SHORT: &str = "La contraseña tiene que tener al menos 8 caracteres.";
/// A confirmation that differs from the password.
pub const MISMATCH: &str = "Las contraseñas no coinciden.";

/// What the public page shows for the link of `purpose` with `token`:
/// `None` when it does not work (no reason given).
#[server]
pub async fn access_link(
    purpose: LinkPurpose,
    token: String,
) -> Result<Option<LinkInfo>, ServerFnError> {
    use crate::auth::ssr::pool;

    let pool = pool().await?;
    let now = ssr::request_instant().await;
    crate::leaves::failures::masked(
        "access_link",
        Uuid::nil(),
        ssr::info_at(&pool, purpose, &token, now).await,
    )
}

/// Sets the password of the account of the link of `purpose` with
/// `token` ([`ssr::choose_at`]), signs the person in and sends them to the
/// panel.
#[server]
pub async fn choose_password(
    purpose: LinkPurpose,
    token: String,
    password: String,
    confirmation: String,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, set_cookie_header, SESSION_TTL_SECONDS};

    let pool = pool().await?;
    let now = ssr::request_instant().await;
    let session = crate::leaves::failures::masked(
        "choose_password",
        Uuid::nil(),
        ssr::choose_at(&pool, purpose, &token, &password, &confirmation, now).await,
    )?;
    set_cookie_header(&session, SESSION_TTL_SECONDS);
    leptos_axum::redirect("/panel");
    Ok(())
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{
        IssuedLink, LinkInfo, LinkPurpose, EXPIRED, MIN_PASSWORD_CHARS, MISMATCH, TOO_SHORT,
    };
    use crate::auth::ssr::{create_session_row, hash_password, hash_token, LEGAJO_ALLOWS_SIGN_IN};
    use argon2::password_hash::rand_core::{OsRng, RngCore};
    use axum::http::HeaderMap;
    use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Utc};
    use leptos::prelude::ServerFnError;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    /// How long a link of `purpose` lasts (L8).
    pub fn validity(purpose: LinkPurpose) -> TimeDelta {
        match purpose {
            LinkPurpose::Invitation => TimeDelta::days(7),
            LinkPurpose::Reset => TimeDelta::hours(24),
        }
    }

    /// The path of the link of `purpose` with `token`.
    fn path(purpose: LinkPurpose, token: &str) -> String {
        match purpose {
            LinkPurpose::Invitation => format!("/invitacion/{token}"),
            LinkPurpose::Reset => format!("/restablecer/{token}"),
        }
    }

    /// A new token: 256 bits of the operating system's CSPRNG, in hex.
    pub fn new_token() -> String {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The instant of the request ([`crate::employees::users::ssr::request_now`]:
    /// the server's clock; test builds may fix it with `x-test-now`).
    pub async fn request_instant() -> DateTime<Utc> {
        let headers: HeaderMap = leptos_axum::extract().await.unwrap_or_default();
        crate::employees::users::ssr::request_now(&headers)
    }

    /// The Argon2 hash of `password`, computed off the async runtime (it is
    /// CPU-bound for hundreds of milliseconds).
    pub async fn hash_off_runtime(password: String) -> Result<String, ServerFnError> {
        tokio::task::spawn_blocking(move || hash_password(&password))
            .await
            .map_err(|e| ServerFnError::new(format!("internal: password hash: {e}")))?
            .map_err(|e| ServerFnError::new(format!("internal: password hash: {e}")))
    }

    /// The links that work, joined to their account (`u`), its legajo
    /// (`e`) and its company (`o`): the hash `$1`, the purpose `$2`, not
    /// expired at instant `$3`, of an account whose legajo is not inactive.
    fn live() -> String {
        format!(
            "FROM access_links l \
             JOIN users u ON u.id = l.user_id AND u.tenant_id = l.tenant_id \
             JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
             JOIN organizations o ON o.id = l.tenant_id \
             WHERE l.token_hash = $1 AND l.purpose = $2 AND l.expires_at > $3 \
               AND {LEGAJO_ALLOWS_SIGN_IN}"
        )
    }

    /// Issues the link of `purpose` for account `user_id` (of legajo
    /// `employee_id`, company `tenant_id`) at instant `now`, inside the
    /// caller's transaction, replacing the account's previous link of the
    /// same purpose. The caller has checked who asks and for whom.
    pub async fn issue(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        user_id: Uuid,
        employee_id: Uuid,
        purpose: LinkPurpose,
        now: DateTime<Utc>,
    ) -> Result<IssuedLink, ServerFnError> {
        let token = new_token();
        let expires_at = now + validity(purpose);
        let expires_local: NaiveDateTime = sqlx::query_scalar(
            "INSERT INTO access_links (user_id, purpose, tenant_id, token_hash, expires_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (user_id, purpose) DO UPDATE \
                SET tenant_id = EXCLUDED.tenant_id, token_hash = EXCLUDED.token_hash, \
                    expires_at = EXCLUDED.expires_at \
             RETURNING expires_at AT TIME ZONE \
                (SELECT time_zone FROM organizations WHERE id = $3)",
        )
        .bind(user_id)
        .bind(purpose.key())
        .bind(tenant_id)
        .bind(hash_token(&token))
        .bind(expires_at)
        .fetch_one(conn)
        .await?;
        Ok(IssuedLink {
            employee_id,
            path: path(purpose, &token),
            expires_at,
            expires_local,
        })
    }

    /// What the page shows for the link of `purpose` with `token` at
    /// instant `now`; `None` when it does not work.
    pub async fn info_at(
        pool: &PgPool,
        purpose: LinkPurpose,
        token: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<LinkInfo>, ServerFnError> {
        let row: Option<(String, String, String, NaiveDate)> = sqlx::query_as(&format!(
            "SELECT e.first_name, u.email, o.name, (l.expires_at AT TIME ZONE o.time_zone)::date \
             {}",
            live()
        ))
        .bind(hash_token(token))
        .bind(purpose.key())
        .bind(now)
        .fetch_optional(pool)
        .await?;
        Ok(
            row.map(|(first_name, email, organization, expires_on)| LinkInfo {
                first_name,
                email,
                organization,
                expires_on,
            }),
        )
    }

    /// Sets `password` (confirmed by `confirmation`) on the account of the
    /// link of `purpose` with `token` at instant `now`, and opens a session
    /// for it; returns the session's token. In one transaction, under the
    /// company's deactivation lock (so a deactivation and the use of a link
    /// never interleave): the password changes, every link of the account
    /// is deleted, every other session of it ends and the first sign-in is
    /// recorded if there was none. Refused, writing nothing, with
    /// [`TOO_SHORT`], [`MISMATCH`] or [`EXPIRED`].
    pub async fn choose_at(
        pool: &PgPool,
        purpose: LinkPurpose,
        token: &str,
        password: &str,
        confirmation: &str,
        now: DateTime<Utc>,
    ) -> Result<String, ServerFnError> {
        if password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(ServerFnError::new(TOO_SHORT));
        }
        if password != confirmation {
            return Err(ServerFnError::new(MISMATCH));
        }
        let hash = hash_token(token);
        // Checked before hashing, so a link that does not work costs no
        // Argon2 hash; checked again under the lock below.
        let tenant: Option<Uuid> = sqlx::query_scalar(&format!("SELECT l.tenant_id {}", live()))
            .bind(&hash)
            .bind(purpose.key())
            .bind(now)
            .fetch_optional(pool)
            .await?;
        let Some(tenant) = tenant else {
            return Err(ServerFnError::new(EXPIRED));
        };
        let password_hash = hash_off_runtime(password.to_owned()).await?;
        let mut tx = pool.begin().await?;
        crate::employees::ssr::lock_deactivations(&mut tx, tenant).await?;
        let user: Option<Uuid> =
            sqlx::query_scalar(&format!("SELECT l.user_id {} FOR UPDATE OF l", live()))
                .bind(&hash)
                .bind(purpose.key())
                .bind(now)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(user) = user else {
            return Err(ServerFnError::new(EXPIRED));
        };
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(&password_hash)
            .bind(user)
            .execute(&mut *tx)
            .await?;
        for table in ["access_links", "sessions"] {
            sqlx::query(&format!("DELETE FROM {table} WHERE user_id = $1"))
                .bind(user)
                .execute(&mut *tx)
                .await?;
        }
        let session = Uuid::new_v4().to_string();
        create_session_row(&mut *tx, user, &session).await?;
        tx.commit().await?;
        Ok(session)
    }
}

// ---------------------------------------------------------------------------
// The public page
// ---------------------------------------------------------------------------

/// `/invitacion/:token`: the invited person chooses their password.
#[component]
pub fn InvitationPage() -> impl IntoView {
    view! { <AccessPage purpose=LinkPurpose::Invitation/> }
}

/// `/restablecer/:token`: the person chooses a new password.
#[component]
pub fn ResetPage() -> impl IntoView {
    view! { <AccessPage purpose=LinkPurpose::Reset/> }
}

/// The public page of a link: the form when it works, the error card
/// otherwise (artboard 03, states "alta", "alta-error" and "vencido").
#[component]
fn AccessPage(purpose: LinkPurpose) -> impl IntoView {
    let token = use_params_map().with_untracked(|params| params.get("token").unwrap_or_default());
    let info = access_link(purpose, token.clone());
    view! {
        <div class="flex min-h-screen items-center justify-center bg-sidebar-admin px-4 py-10">
            <div class="w-full max-w-md">
                <Await future=info blocking=true let:info>
                    {match info.clone() {
                        Ok(Some(info)) => Either::Left(view! {
                            <ChooseForm purpose token=token.clone() info/>
                        }),
                        _ => Either::Right(view! {
                            <Brand name="Nexo".to_owned()/>
                            <ExpiredCard purpose/>
                        }),
                    }}
                </Await>
                <p class="mt-5 text-center text-sm text-sidebar-admin-ink-muted">
                    "Nexo · Plataforma de recursos humanos"
                </p>
            </div>
        </div>
    }
}

/// The mark and the name above the card.
#[component]
fn Brand(name: String) -> impl IntoView {
    let initial: String = name
        .chars()
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    view! {
        <div class="mb-8 flex flex-col items-center gap-3 text-center text-white">
            <span
                class="flex size-12 items-center justify-center rounded-control bg-brand-600 text-2xl font-bold text-on-brand"
                aria-hidden="true"
            >
                {initial}
            </span>
            <b class="text-xl font-semibold">{name}</b>
        </div>
    }
}

/// The card of a link that does not work, whatever the reason.
#[component]
fn ExpiredCard(purpose: LinkPurpose) -> impl IntoView {
    let explanation = format!(
        "Los enlaces para elegir la contraseña duran {}. Pedile uno nuevo a quien \
         administra Nexo en tu organización.",
        purpose.validity_text()
    );
    view! {
        <section
            class="flex flex-col gap-5 rounded-card bg-surface p-6 shadow-overlay"
            aria-labelledby="t-venc"
        >
            <div class="flex flex-col items-center gap-3 text-center">
                <span class="inline-flex size-14 items-center justify-center rounded-pill bg-warning-subtle text-warning-fg">
                    <Icon name=IconName::Clock size=24/>
                </span>
                <h1 id="t-venc" class="text-2xl font-bold text-ink">"Este enlace venció"</h1>
                <p class="text-ink-muted">{explanation}</p>
            </div>
            <Button
                href="/acceso"
                variant=ButtonVariant::Outline
                size=ButtonSize::Lg
                icon=IconName::LogIn
                class="w-full"
            >
                "Ya tengo contraseña: iniciar sesión"
            </Button>
        </section>
    }
}

/// The form of a link that works. A refusal of the link itself (used,
/// expired or replaced meanwhile) turns it into the error card.
#[component]
fn ChooseForm(purpose: LinkPurpose, token: String, info: LinkInfo) -> impl IntoView {
    let action = ServerAction::<ChoosePassword>::new();
    let value = action.value();
    let refusal = move || {
        value
            .get()
            .and_then(Result::err)
            .map(|err| refusal_text(&err))
    };
    let refused_with = move |message: &'static str| {
        Signal::derive(move || (refusal().as_deref() == Some(message)).then(|| message.to_owned()))
    };
    let other_refusal =
        move || refusal().filter(|text| ![EXPIRED, TOO_SHORT, MISMATCH].contains(&text.as_str()));
    let password = RwSignal::new(String::new());
    let confirmation = RwSignal::new(String::new());
    let email = RwSignal::new(info.email.clone());
    // Copied into the form each time it shows (it is rebuilt after the
    // error card would have replaced it).
    let token = StoredValue::new(token);
    let greeting = StoredValue::new(format!("Hola, {}", info.first_name));
    let lead = StoredValue::new(format!(
        "Elegí una contraseña para entrar a {}.",
        info.organization
    ));
    let expiry = StoredValue::new(format!(
        "Este enlace vence el {}.",
        info.expires_on.format("%d/%m/%Y")
    ));
    let usable = move || refusal().as_deref() != Some(EXPIRED);

    view! {
        <Brand name=info.organization.clone()/>
        <Show when=usable fallback=move || view! { <ExpiredCard purpose/> }>
            <div class="rounded-card bg-surface p-6 shadow-overlay">
                <ActionForm action=action>
                    <div class="flex flex-col gap-5">
                        <input type="hidden" name="purpose" value=purpose.key()/>
                        <input type="hidden" name="token" value=token.get_value()/>
                        <div class="flex flex-col gap-2">
                            <h1 class="text-2xl font-bold text-ink">{greeting.get_value()}</h1>
                            <p class="text-ink-muted">{lead.get_value()}</p>
                        </div>
                        <TextField
                            label="Tu email"
                            value=email
                            disabled=true
                            autocomplete="username"
                            help="Es tu usuario para ingresar."
                        />
                        <NewPassword value=password error=refused_with(TOO_SHORT)/>
                        <TextField
                            label="Repetí la contraseña"
                            value=confirmation
                            kind=InputKind::Password
                            name="confirmation"
                            autocomplete="new-password"
                            error=refused_with(MISMATCH)
                        />
                        {move || other_refusal().map(|text| view! {
                            <p class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                                {text}
                            </p>
                        })}
                        <Button kind=ButtonType::Submit size=ButtonSize::Lg class="w-full">
                            "Guardar contraseña e ingresar"
                        </Button>
                        <p class="text-center text-sm text-ink-muted">{expiry.get_value()}</p>
                    </div>
                </ActionForm>
            </div>
        </Show>
    }
}

/// "Contraseña nueva": a password input with the button that shows it
/// (the kit's [`TextField`] has no button inside its control).
#[component]
fn NewPassword(value: RwSignal<String>, error: Signal<Option<String>>) -> impl IntoView {
    let id = field_id(None);
    let help_id = format!("{id}-help");
    let error_id = format!("{id}-error");
    let shown = RwSignal::new(false);
    let described_by = {
        let (help_id, error_id) = (help_id.clone(), error_id.clone());
        move || match error.get() {
            Some(_) => format!("{help_id} {error_id}"),
            None => help_id.clone(),
        }
    };
    let border = move || {
        if error.get().is_some() {
            "border-danger"
        } else {
            "border-line-strong"
        }
    };
    view! {
        <div class="flex flex-col gap-1.5">
            <label for=id.clone() class="text-sm font-medium text-ink">"Contraseña nueva"</label>
            <div class=move || format!(
                "flex h-11.5 items-center gap-2 rounded-control border bg-surface px-3 \
                 focus-within:outline-2 focus-within:outline-brand-600 {}",
                border()
            )>
                <input
                    id=id
                    type=move || if shown.get() { "text" } else { "password" }
                    name="password"
                    autocomplete="new-password"
                    value=value.get_untracked()
                    bind:value=value
                    aria-invalid=move || error.get().is_some().then_some("true")
                    aria-describedby=described_by
                    class="h-full min-w-0 flex-1 border-0 bg-transparent text-base text-ink outline-none"
                />
                <button
                    type="button"
                    class="-mr-1.5 inline-flex size-8 items-center justify-center rounded-control text-ink-muted transition-colors hover:bg-surface-muted hover:text-ink"
                    aria-label="Mostrar la contraseña"
                    aria-pressed=move || if shown.get() { "true" } else { "false" }
                    on:click=move |_| shown.update(|shown| *shown = !*shown)
                >
                    <Icon name=IconName::Eye/>
                </button>
            </div>
            <p id=help_id class="text-sm text-ink-muted">"Al menos 8 caracteres."</p>
            {move || error.get().map(|message| view! {
                <p id=error_id.clone() class="flex items-center gap-1 text-sm text-danger-fg">
                    <Icon name=IconName::TriangleAlert size=14 class="shrink-0"/>
                    {message}
                </p>
            })}
        </div>
    }
}

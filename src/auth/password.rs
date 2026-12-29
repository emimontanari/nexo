//! Changing one's own password (T9 of `odd/tasks/piloto.md`): the form of
//! «Mi legajo» and its server function. RR.HH.'s reset link
//! ([`super::access`]) is for who does not know the current one.
//!
//! - The new password follows the one rule of every password
//!   ([`super::access::password_refusal`]) and is not the current one.
//! - The current one is checked as a login attempt of the account
//!   ([`super::ssr::attempt`]): same cost, same delays and same limit per
//!   address, so an open session is no way around them to guess it.
//! - Changing it closes the person's other sessions and keeps this one.
//! - Every refusal writes nothing. An account whose password was never
//!   chosen (invited, "Sin ingresar") has one nobody knows and no session;
//!   if it had one, the answer would be [`WRONG_CURRENT`].

use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::access::{NewPassword, RefusalNote, MISMATCH, TOO_SHORT};
use crate::attendance::clock::refusal_text;
use crate::ui::{Button, ButtonType, Card, InputKind, TextField};

/// The current password is not the one typed.
pub const WRONG_CURRENT: &str = "La contraseña actual no es correcta.";
/// The new password is the current one.
pub const SAME: &str = "La contraseña nueva tiene que ser distinta de la actual.";
/// What the page says once it changed.
pub const CHANGED: &str = "Cambiaste tu contraseña. Cerramos tus otras sesiones.";
/// The query a form posted without JavaScript comes back with once it
/// changed: the page has no other way to know.
const CHANGED_QUERY: (&str, &str) = ("contrasena", "cambiada");

/// Changes the signed-in person's password ([`ssr::change`]). A form posted
/// without JavaScript goes back to «Mi legajo», which says how it went.
#[server]
pub async fn change_password(
    current: String,
    password: String,
    confirmation: String,
) -> Result<(), ServerFnError> {
    use super::access::ssr::{back_to, posted_natively};
    use crate::shell::nav::OWN_LEGAJO_ROUTE;
    use leptos::server_fn::ServerFn;

    let user = super::ssr::require_user().await?;
    let changed = crate::leaves::failures::masked(
        "change_password",
        user.tenant_id,
        ssr::change(&user, &current, &password, &confirmation).await,
    );
    match &changed {
        Err(refusal) => back_to(OWN_LEGAJO_ROUTE, ChangePassword::PATH, refusal).await,
        Ok(()) if posted_natively().await => {
            let (name, value) = CHANGED_QUERY;
            leptos_axum::redirect(&format!("{OWN_LEGAJO_ROUTE}?{name}={value}"));
        }
        Ok(()) => {}
    }
    changed
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{MISMATCH, SAME, WRONG_CURRENT};
    use crate::auth::access::password_refusal;
    use crate::auth::access::ssr::hash_off_runtime;
    use crate::auth::ssr::{attempt, hash_token, login_limiter, pool, session_token, SIGNED_OUT};
    use crate::auth::AuthUser;
    use crate::employees::ssr::lock_deactivations;
    use leptos::prelude::ServerFnError;

    /// Changes `user`'s password from `current` to `password` (confirmed by
    /// `confirmation`) and ends their sessions but the request's own, in one
    /// transaction. Refused, writing nothing: what the new one may not be
    /// first, which spends no attempt; then [`WRONG_CURRENT`].
    ///
    /// It takes the company's deactivation lock, as the use of an access
    /// link does, and then asks for its own session again: a reset, a
    /// deactivation or another change that ended it meanwhile wins, so
    /// whoever was put out cannot set a password on the way.
    pub async fn change(
        user: &AuthUser,
        current: &str,
        password: &str,
        confirmation: &str,
    ) -> Result<(), ServerFnError> {
        let refusal = password_refusal(password)
            .or((password != confirmation).then_some(MISMATCH))
            .or((password == current).then_some(SAME));
        if let Some(refusal) = refusal {
            return Err(ServerFnError::new(refusal));
        }
        let pool = pool().await?;
        let limiter = login_limiter()?;
        let checked = attempt(&pool, &limiter, &user.email, current).await?;
        let Some((account, permit)) = checked else {
            return Err(ServerFnError::new(WRONG_CURRENT));
        };
        limiter.record_success(&user.email, permit);
        let password_hash = hash_off_runtime(password.to_owned()).await?;
        let session = hash_token(&session_token().await?.unwrap_or_default());
        let mut tx = pool.begin().await?;
        lock_deactivations(&mut tx, user.tenant_id).await?;
        let signed_in: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sessions \
             WHERE token_hash = $1 AND user_id = $2 AND expires_at > now())",
        )
        .bind(&session)
        .bind(account)
        .fetch_one(&mut *tx)
        .await?;
        if !signed_in {
            return Err(ServerFnError::new(SIGNED_OUT));
        }
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(&password_hash)
            .bind(account)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2")
            .bind(account)
            .bind(&session)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// «Cambiar contraseña», in «Mi legajo». Each refusal is said under its
/// field.
#[component]
pub fn PasswordCard() -> impl IntoView {
    let action = ServerAction::<ChangePassword>::new();
    let value = action.value();
    let refusal = move || {
        let refused = value.get().and_then(Result::err);
        refused.map(|err| refusal_text(&err))
    };
    let refused_with = move |messages: &'static [&'static str]| {
        Signal::derive(move || refusal().filter(|text| messages.contains(&text.as_str())))
    };
    let other_refusal = move || {
        refusal()
            .filter(|text| ![WRONG_CURRENT, TOO_SHORT, SAME, MISMATCH].contains(&text.as_str()))
    };
    // Posted without JavaScript: the answer is in the address.
    let came_back = use_query_map().with_untracked(|query| {
        let (name, value) = CHANGED_QUERY;
        query.get_str(name) == Some(value)
    });
    let changed = move || value.with(|value| value.as_ref().map_or(came_back, Result::is_ok));
    let fields: [RwSignal<String>; 3] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let [current, password, confirmation] = fields;
    Effect::new(move |_| {
        if value.with(|value| matches!(value, Some(Ok(())))) {
            for field in fields {
                field.set(String::new());
            }
        }
    });
    view! {
        <Card title="Cambiar contraseña" class="mt-6">
            <ActionForm action=action>
                <div class="flex max-w-md flex-col gap-5">
                    <p class="text-sm text-ink-muted">
                        "Al cambiarla se cierran tus sesiones en otros dispositivos."
                    </p>
                    <TextField
                        label="Contraseña actual"
                        value=current
                        kind=InputKind::Password
                        name="current"
                        autocomplete="current-password"
                        error=refused_with(&[WRONG_CURRENT])
                    />
                    <NewPassword value=password error=refused_with(&[TOO_SHORT, SAME])/>
                    <TextField
                        label="Repetí la contraseña nueva"
                        value=confirmation
                        kind=InputKind::Password
                        name="confirmation"
                        autocomplete="new-password"
                        error=refused_with(&[MISMATCH])
                    />
                    {move || other_refusal().map(|text| view! { <RefusalNote text/> })}
                    <div class="flex flex-wrap items-center gap-3">
                        <Button kind=ButtonType::Submit>"Cambiar contraseña"</Button>
                        <p role="status" class="text-sm text-success-fg">
                            {move || changed().then_some(CHANGED)}
                        </p>
                    </div>
                </div>
            </ActionForm>
        </Card>
    }
}

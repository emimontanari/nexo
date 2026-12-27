//! General settings of the organization, `/admin/ajustes` (S4, S6 and S11
//! of `odd/tasks/usuarios-roles-ajustes.md`, T4 and T6;
//! `design/usuarios-roles-ajustes/05-ajustes-generales.html`): its name,
//! the support e-mail, the language, the time zone and the brand colour
//! (colour only, no logo: S11), saved together.
//!
//! - Only RR.HH. (the admin role) reads or writes them, always those of its
//!   own company: nothing in the input names a company.
//! - Every rule is checked on the server ([`check`]); the page applies the
//!   same functions to decide when "Guardar cambios" is usable.
//! - The time zone goes through the write path of the vacation policies
//!   (`crate::vacaciones::admin::policies::save::save_zone_in`): the same
//!   check (a zone Postgres knows, under a world region), the same change
//!   log and the same reader afterwards (`crate::leaves::clock::time_zone`).
//!   It is only edited here: Vacaciones › Políticas shows it and links to
//!   this page.
//! - The language is shown, not chosen: Nexo only speaks `es-AR` for now
//!   (the database refuses any other).
//! - A save is one transaction: the zone (under the policy lock, that write
//!   path's), then the rest. A failure anywhere writes nothing at all, so
//!   "No se guardaron los cambios" is always true. Two admins saving at
//!   once: the last save wins, for the whole form (no version check).
//!
//! [`brand`] derives and applies the colour; [`page`] is the screen;
//! [`catalog`] and [`catalog_page`] are the Áreas, Puestos and
//! Sedes tabs.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

pub mod brand;
pub mod catalog;
pub mod catalog_page;
pub mod page;

#[cfg(all(test, feature = "ssr"))]
mod catalog_page_tests;
#[cfg(all(test, feature = "ssr"))]
mod catalog_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0041_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0046_tests;
#[cfg(all(test, feature = "ssr"))]
mod page_tests;
#[cfg(all(test, feature = "ssr"))]
pub(crate) mod tests;

pub use brand::{OrgBrand, ShellBrand};
pub use page::SettingsPage;

/// The page.
pub const PAGE_HREF: &str = crate::shell::ADMIN_SETTINGS_ROUTE;
/// The longest name, in characters (after trimming).
pub const MAX_NAME_CHARS: usize = 80;
/// The longest support e-mail, in characters.
pub const MAX_EMAIL_CHARS: usize = 254;
/// The longest part of an e-mail before the `@`.
const MAX_LOCAL_CHARS: usize = 64;
/// The only language for now.
pub const LOCALE: &str = "es-AR";
/// How [`LOCALE`] reads on screen.
pub const LOCALE_LABEL: &str = "Español (Argentina)";

/// A reader or writer who is not RR.HH.
pub const DENIED: &str = "No tenés permisos para esta acción.";
/// A blank name.
pub const NAME_REQUIRED: &str = "Escribí el nombre de la organización.";
/// A name over [`MAX_NAME_CHARS`].
pub const NAME_TOO_LONG: &str = "El nombre puede tener hasta 80 caracteres.";
/// A blank support e-mail.
pub const EMAIL_REQUIRED: &str = "Escribí el email de soporte.";
/// A support e-mail over [`MAX_EMAIL_CHARS`].
pub const EMAIL_TOO_LONG: &str = "El email puede tener hasta 254 caracteres.";
/// A support e-mail that is not one.
pub const EMAIL_INVALID: &str = "Revisá el email: tiene que ser como nombre@empresa.com.";
/// A zone outside the list (the vacation policies' own message).
pub use crate::vacaciones::admin::policies::types::ZONE_INVALID;
/// A colour that is not `#RRGGBB`.
pub const COLOR_INVALID: &str = "Escribí el color como #RRGGBB, con 6 dígitos hexadecimales.";
/// The start of the refusal of a colour without enough contrast.
pub const LOW_CONTRAST_PREFIX: &str = "Con este color, el texto blanco de los botones no se lee";

/// What the save bar says when the save did not go through for a reason
/// the form cannot fix (connection, server).
pub const SAVE_FAILED: &str =
    "No se guardaron los cambios. Revisá tu conexión y probá de nuevo; lo que cambiaste sigue acá.";

/// The refusal of a colour whose contrast with white text is `ratio`
/// (shown truncated to one decimal, so it never reads as enough).
pub fn low_contrast(ratio: f64) -> String {
    let shown = (ratio * 10.0).floor() / 10.0;
    format!(
        "{LOW_CONTRAST_PREFIX} (contraste {}:1; hace falta 4,5:1). Elegí un tono más oscuro.",
        format!("{shown:.1}").replace('.', ",")
    )
}

/// The settings as they are stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgSettings {
    pub name: String,
    /// Empty until an admin saves one.
    pub support_email: String,
    pub locale: String,
    /// The zone the rest of the app reads.
    pub time_zone: String,
    /// Upper-case `#RRGGBB`; `None` is the default Nexo blue.
    pub brand_color: Option<String>,
}

/// What the page needs: the settings and the zones it can choose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsView {
    pub settings: OrgSettings,
    /// The company's own zone first, then the rest by name.
    pub zones: Vec<String>,
}

/// What the form sends (checked on the server).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsInput {
    pub name: String,
    pub support_email: String,
    pub time_zone: String,
    /// `#RRGGBB` in either case; `None` or the default is the default.
    pub brand_color: Option<String>,
}

/// The values of an input that passed [`check`], normalized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub support_email: String,
    pub brand_color: Option<String>,
}

/// The name, trimmed, or its refusal.
pub fn check_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        Err(NAME_REQUIRED)
    } else if name.chars().count() > MAX_NAME_CHARS {
        Err(NAME_TOO_LONG)
    } else {
        Ok(name.to_owned())
    }
}

/// The support e-mail, trimmed, or its refusal: one `@` with up to 64
/// characters before it and a domain with a dot after it, no blanks nor
/// the characters an address cannot carry unquoted.
pub fn check_email(raw: &str) -> Result<String, &'static str> {
    let email = raw.trim();
    if email.is_empty() {
        return Err(EMAIL_REQUIRED);
    }
    if email.chars().count() > MAX_EMAIL_CHARS {
        return Err(EMAIL_TOO_LONG);
    }
    let forbidden = |c: char| c.is_whitespace() || c.is_control() || "<>()[]\\,;:\"".contains(c);
    let valid = email.split_once('@').is_some_and(|(local, domain)| {
        let labels: Vec<&str> = domain.split('.').collect();
        !local.is_empty()
            && local.chars().count() <= MAX_LOCAL_CHARS
            && !local.starts_with('.')
            && !local.ends_with('.')
            && !local.contains("..")
            && !local.chars().any(forbidden)
            && labels.len() >= 2
            && labels.iter().all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label.chars().all(|c| c.is_alphanumeric() || c == '-')
            })
    });
    if valid {
        Ok(email.to_owned())
    } else {
        Err(EMAIL_INVALID)
    }
}

/// The colour to store, or its refusal: `None` for no colour or the
/// default; otherwise an upper-case `#RRGGBB` whose contrast with white
/// text reaches [`brand::MIN_CONTRAST`].
pub fn check_color(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };
    let rgb = brand::parse_hex(raw).ok_or_else(|| COLOR_INVALID.to_owned())?;
    let ratio = brand::contrast_with_white(rgb);
    if ratio < brand::MIN_CONTRAST {
        return Err(low_contrast(ratio));
    }
    let hex = brand::to_hex(rgb);
    Ok((hex != brand::DEFAULT_BRAND).then_some(hex))
}

/// `input` checked (name, e-mail, colour, in the form's order), or the
/// first refusal. The zone is checked by its write path.
pub fn check(input: &SettingsInput) -> Result<Checked, String> {
    Ok(Checked {
        name: check_name(&input.name)?,
        support_email: check_email(&input.support_email)?,
        brand_color: check_color(input.brand_color.as_deref())?,
    })
}

/// Whether `message` is a refusal the form can show as it is (a rule or a
/// permission), not a failure of the connection or of the server.
pub fn is_rule(message: &str) -> bool {
    [
        DENIED,
        NAME_REQUIRED,
        NAME_TOO_LONG,
        EMAIL_REQUIRED,
        EMAIL_TOO_LONG,
        EMAIL_INVALID,
        ZONE_INVALID,
        COLOR_INVALID,
    ]
    .contains(&message)
        || message.starts_with(LOW_CONTRAST_PREFIX)
}

/// The settings of the caller's company and the zones it can choose
/// (RR.HH. only).
#[server]
pub async fn load_settings() -> Result<SettingsView, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::SettingsGeneral).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "load_settings",
        admin.tenant_id,
        ssr::load(&pool, &admin).await,
    )
}

/// Saves the whole form for the caller's company (RR.HH. only) and answers
/// what is stored now.
#[server(input = Json)]
pub async fn save_settings(input: SettingsInput) -> Result<OrgSettings, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::SettingsGeneral).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "save_settings",
        admin.tenant_id,
        ssr::save(&pool, &admin, &input).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use leptos::prelude::ServerFnError;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::auth::AuthUser;
    use crate::permissions::{ssr::AdminOnly, Permission};
    use crate::vacaciones::admin::policies::db::ZONE_PATTERN;

    /// RR.HH. only: `permission`, which only Administrador holds.
    fn allowed(actor: &AuthUser, permission: AdminOnly) -> Result<(), ServerFnError> {
        permission.check(actor)
    }

    /// The stored settings of `tenant_id`; the zone through the clock's
    /// reader (an unknown stored name reads as the default).
    pub async fn settings(pool: &PgPool, tenant_id: Uuid) -> Result<OrgSettings, ServerFnError> {
        let (name, support_email, locale, brand_color): (
            String,
            Option<String>,
            String,
            Option<String>,
        ) = sqlx::query_as(
            "SELECT name, support_email, locale, brand_color FROM organizations WHERE id = $1",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await?;
        Ok(OrgSettings {
            name,
            support_email: support_email.unwrap_or_default(),
            locale,
            time_zone: crate::leaves::clock::time_zone(pool, tenant_id).await?,
            brand_color,
        })
    }

    /// The page for `actor`: its company's settings and the zones it can
    /// choose (the vacation policies' list: its own first).
    pub async fn load(pool: &PgPool, actor: &AuthUser) -> Result<SettingsView, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::SettingsGeneral) })?;
        let settings = settings(pool, actor.tenant_id).await?;
        let mut zones: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT name FROM pg_timezone_names WHERE name ~ $1 ORDER BY name",
        )
        .bind(ZONE_PATTERN)
        .fetch_all(pool)
        .await?;
        zones.retain(|zone| *zone != settings.time_zone);
        zones.insert(0, settings.time_zone.clone());
        Ok(SettingsView { settings, zones })
    }

    /// Saves `input` for `actor`'s company, in one transaction. Every rule
    /// is checked before anything is written; the zone first, through its
    /// own write path, which refuses an unknown one before writing; then
    /// the rest. Any failure writes nothing.
    pub async fn save(
        pool: &PgPool,
        actor: &AuthUser,
        input: &SettingsInput,
    ) -> Result<OrgSettings, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::SettingsGeneral) })?;
        let checked = check(input).map_err(ServerFnError::new)?;
        let mut tx = pool.begin().await?;
        crate::vacaciones::admin::policies::save::save_zone_in(&mut tx, actor, &input.time_zone)
            .await?;
        sqlx::query(
            "UPDATE organizations SET name = $2, support_email = $3, brand_color = $4 \
             WHERE id = $1",
        )
        .bind(actor.tenant_id)
        .bind(&checked.name)
        .bind(&checked.support_email)
        .bind(&checked.brand_color)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        settings(pool, actor.tenant_id).await
    }

    /// The name and colour of `tenant_id`.
    pub async fn brand(pool: &PgPool, tenant_id: Uuid) -> Result<OrgBrand, ServerFnError> {
        let (name, brand_color): (String, Option<String>) =
            sqlx::query_as("SELECT name, brand_color FROM organizations WHERE id = $1")
                .bind(tenant_id)
                .fetch_one(pool)
                .await?;
        Ok(OrgBrand { name, brand_color })
    }

    /// The brand the shells of `user` show (`crate::shell::session`),
    /// through [`shown_brand`].
    pub async fn shell_brand(user: &AuthUser) -> OrgBrand {
        let read = match crate::auth::ssr::pool().await {
            Ok(pool) => brand(&pool, user.tenant_id).await,
            Err(err) => Err(err),
        };
        shown_brand(user.tenant_id, read)
    }

    /// What the shells of `tenant_id` show after reading its brand: a
    /// failed read is logged and shows the defaults (the Nexo blue, no
    /// name), so it never keeps anyone out of the app.
    pub fn shown_brand(tenant_id: Uuid, read: Result<OrgBrand, ServerFnError>) -> OrgBrand {
        crate::leaves::failures::logged("shell_brand", tenant_id, read).unwrap_or_default()
    }
}

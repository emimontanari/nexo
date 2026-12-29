//! `nexo setup`, the operator's command that gives a production database
//! its company and its first administrator (T3 of `odd/tasks/piloto.md`).
//!
//! An installation has one company. Migration 0010 already inserts its row
//! ("Nexo Demo", [`DEMO_ORG_ID`]) with everything a company starts with, so
//! the command renames that row instead of inserting a second one, and only
//! while the installation has neither people nor accounts: it cannot run
//! twice, nor over the demo data.
//!
//! The administrator goes through the app's own invitation: the legajo
//! ([`save_legajo_in`]), the account ([`create_account`], with a password
//! nobody knows) and the link to choose one ([`issue`]), plus the
//! Administrador role, all in one transaction with the company. The link is
//! only in the text the command prints: the database keeps its hash.
//!
//! That link lasts 7 days and nobody else can issue another one, so
//! `--reissue` does while the administrator has not signed in yet.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use leptos::prelude::ServerFnError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::access::ssr::{hash_off_runtime, issue, new_token};
use crate::auth::access::{IssuedLink, LinkPurpose};
use crate::auth::{AuthUser, Role};
use crate::employees::access::ssr::{create_account, issue_at};
use crate::employees::ssr::{normalized_email, save_legajo_in, Chosen, LegajoError};
use crate::employees::EmployeeInput;
use crate::leaves::clock::today_at_in;
use crate::settings::check_name;
use crate::tenant::DEMO_ORG_ID;
use crate::vacaciones::admin::policies::db::zone_allowed;

/// `nexo setup --help`.
pub const HELP: &str = "\
nexo setup: prepara la empresa de esta instalación y su primer administrador.

Uso:
  nexo setup --company <nombre> --admin-first-name <nombre> \\
             --admin-last-name <apellido> --admin-email <email> [--time-zone <zona>]
  nexo setup --reissue --admin-email <email>

  --company            Nombre de la empresa (hasta 80 caracteres).
  --admin-first-name   Nombre de quien va a administrar Nexo.
  --admin-last-name    Su apellido.
  --admin-email        Su email: es el usuario para ingresar.
  --time-zone          Zona horaria de la empresa, como America/Montevideo.
                       Sin esta opción: America/Argentina/Buenos_Aires.
  --reissue            Solo da un enlace nuevo a un administrador que todavía no
                       ingresó; el anterior deja de funcionar.
  --help               Muestra esta ayuda y no toca nada.

Imprime una única vez el enlace para elegir la contraseña, que vale 7 días.
Aplica las migraciones pendientes, como el servidor al arrancar. Si la
instalación ya tiene personas o usuarios, no cambia nada y termina con error.";

/// The installation already has people or accounts.
pub const ALREADY_SET_UP: &str =
    "Esta instalación ya tiene personas o usuarios: no se cambió nada. Para darle un enlace \
     nuevo a un administrador que todavía no ingresó, usá --reissue.";
/// The row migration 0010 inserts is gone.
pub const NO_COMPANY: &str = "Esta base no tiene la empresa que crean las migraciones.";
/// `--reissue` for an e-mail no administrator of Nexo has.
pub const NOT_AN_ADMIN: &str = "No hay ningún administrador con ese email.";

/// A zone a company cannot choose.
pub fn unknown_zone(zone: &str) -> String {
    format!(
        "La zona horaria «{zone}» no existe. Tiene que ser como America/Argentina/Buenos_Aires."
    )
}

/// The company and its administrator, as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewCompany {
    pub company: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    /// `None`: the zone the row already has.
    pub time_zone: Option<String>,
}

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Create(NewCompany),
    /// A new link for the administrator with this e-mail.
    Reissue(String),
}

/// The options that take a value.
const VALUED: [&str; 5] = [
    "--company",
    "--admin-first-name",
    "--admin-last-name",
    "--admin-email",
    "--time-zone",
];

/// The command in `args` (what follows `nexo setup`), or why there is none.
/// It checks the shape only: the values are checked when it [`run`]s.
pub fn parse(args: &[String]) -> Result<Command, String> {
    if args.iter().any(|arg| arg == "--help") {
        return Ok(Command::Help);
    }
    let mut values = HashMap::new();
    let mut reissue = false;
    let mut args = args.iter().map(String::as_str);
    while let Some(option) = args.next() {
        if option == "--reissue" {
            reissue = true;
        } else if VALUED.contains(&option) {
            let value = args
                .next()
                .filter(|value| !value.starts_with("--"))
                .ok_or_else(|| format!("Falta el valor de {option}."))?;
            if values.insert(option, value.to_owned()).is_some() {
                return Err(format!("{option} está dos veces."));
            }
        } else {
            return Err(format!("Opción desconocida: {option}."));
        }
    }
    if reissue && values.keys().any(|option| *option != "--admin-email") {
        return Err("--reissue va solo con --admin-email.".to_owned());
    }
    let required = |option| {
        let value = values.get(option).cloned();
        value.ok_or_else(|| format!("Falta {option}."))
    };
    if reissue {
        return Ok(Command::Reissue(required("--admin-email")?));
    }
    Ok(Command::Create(NewCompany {
        company: required("--company")?,
        first_name: required("--admin-first-name")?,
        last_name: required("--admin-last-name")?,
        email: required("--admin-email")?,
        time_zone: values.get("--time-zone").cloned(),
    }))
}

/// Runs `command` at instant `now` on a migrated database: the text to
/// print, or why nothing was written. The text has the only copy of the
/// link; `public_url` (`NEXO_PUBLIC_URL`) makes it whole.
pub async fn run(
    pool: &PgPool,
    command: Command,
    public_url: Option<&str>,
    now: DateTime<Utc>,
) -> Result<String, String> {
    let done = match command {
        Command::Help => return Ok(HELP.to_owned()),
        Command::Create(new) => create(pool, &new, now).await,
        Command::Reissue(email) => reissue(pool, &email, now).await,
    };
    let (done, link) = done.map_err(|err| match err {
        ServerFnError::ServerError(reason) => reason,
        other => other.to_string(),
    })?;
    Ok(format!(
        "{done}\n\nEnlace para elegir la contraseña:\n\n{}{}\n\n\
         Sirve una sola vez y vence el {} (dura {}).\n\
         Nexo no lo guarda ni lo vuelve a mostrar: copialo ahora y pasáselo solo a esa persona.",
        public_url.unwrap_or_default(),
        link.path,
        link.expires_local.format("%d/%m/%Y a las %H:%M"),
        LinkPurpose::Invitation.validity_text(),
    ))
}

/// Names the company and creates its administrator, in one transaction:
/// what was done and their link. Any refusal or failure writes nothing.
async fn create(
    pool: &PgPool,
    new: &NewCompany,
    now: DateTime<Utc>,
) -> Result<(String, IssuedLink), ServerFnError> {
    let name = check_name(&new.company).map_err(ServerFnError::new)?;
    let unknown_password = hash_off_runtime(new_token()).await?;
    let mut tx = pool.begin().await?;
    // Locks the row: a second run waits here, then finds this one's people.
    let stored: Option<String> =
        sqlx::query_scalar("SELECT time_zone FROM organizations WHERE id = $1 FOR UPDATE")
            .bind(DEMO_ORG_ID)
            .fetch_optional(&mut *tx)
            .await?;
    let mut zone = stored.ok_or_else(|| ServerFnError::new(NO_COMPANY))?;
    let in_use: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees) OR EXISTS (SELECT 1 FROM users)",
    )
    .fetch_one(&mut *tx)
    .await?;
    if in_use {
        return Err(ServerFnError::new(ALREADY_SET_UP));
    }
    if let Some(chosen) = new.time_zone.as_deref().map(str::trim) {
        if !zone_allowed(&mut tx, chosen).await? {
            return Err(ServerFnError::new(unknown_zone(chosen)));
        }
        zone = chosen.to_owned();
    }
    sqlx::query("UPDATE organizations SET name = $2, time_zone = $3 WHERE id = $1")
        .bind(DEMO_ORG_ID)
        .bind(&name)
        .bind(&zone)
        .execute(&mut *tx)
        .await?;

    let today = today_at_in(&mut tx, DEMO_ORG_ID, now).await?;
    let input = EmployeeInput {
        first_name: new.first_name.clone(),
        last_name: new.last_name.clone(),
        email: new.email.clone(),
        hire_date: today.format("%Y-%m-%d").to_string(),
        ..EmployeeInput::default()
    };
    let chosen = Chosen::default();
    let employee = save_legajo_in(&mut tx, DEMO_ORG_ID, None, &input, None, chosen)
        .await
        .map_err(LegajoError::into_server)?;
    let user = create_account(&mut tx, DEMO_ORG_ID, employee, &unknown_password)
        .await
        .map_err(LegajoError::into_server)?;
    // Not in the record of role changes: nobody of the company made it.
    sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let purpose = LinkPurpose::Invitation;
    let link = issue(&mut tx, DEMO_ORG_ID, user, employee, purpose, now).await?;
    tx.commit().await?;
    let done = format!(
        "Listo: «{name}» ya está en Nexo, con la zona horaria {zone}.\n\
         {} {} ({}) tiene el rol Administrador.",
        new.first_name.trim(),
        new.last_name.trim(),
        normalized_email(&new.email),
    );
    Ok((done, link))
}

/// A new invitation for the administrator with `email`, through the app's
/// own renewal ([`issue_at`]): refused once they signed in, or while they
/// are deactivated.
async fn reissue(
    pool: &PgPool,
    email: &str,
    now: DateTime<Utc>,
) -> Result<(String, IssuedLink), ServerFnError> {
    let email = normalized_email(email);
    let found: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, tenant_id, employee_id FROM users \
         WHERE email = $1 AND role = 'admin' AND employee_id IS NOT NULL",
    )
    .bind(&email)
    .fetch_optional(pool)
    .await?;
    let (id, tenant_id, employee) = found.ok_or_else(|| ServerFnError::new(NOT_AN_ADMIN))?;
    // The renewal is an administrator's: this one's own.
    let admin = AuthUser {
        id,
        tenant_id,
        email,
        role: Role::Admin,
        employee_id: Some(employee),
        employee_full_name: None,
    };
    let link = issue_at(pool, &admin, employee, LinkPurpose::Invitation, now).await?;
    let done = format!(
        "Listo: enlace nuevo para {}. El anterior ya no funciona.",
        admin.email
    );
    Ok((done, link))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &[&str]) -> Result<Command, String> {
        parse(&line.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
    }

    const FULL: [&str; 8] = [
        "--company",
        "Acme SA",
        "--admin-first-name",
        "Ana",
        "--admin-last-name",
        "Ruiz",
        "--admin-email",
        "ana@acme.test",
    ];

    #[test]
    fn the_options_are_the_company_and_its_administrator() {
        let company = NewCompany {
            company: "Acme SA".into(),
            first_name: "Ana".into(),
            last_name: "Ruiz".into(),
            email: "ana@acme.test".into(),
            time_zone: None,
        };
        assert_eq!(parsed(&FULL), Ok(Command::Create(company.clone())));
        // In any order, with the zone.
        let zone = [&["--time-zone", "America/Lima"], &FULL[..]].concat();
        let company = NewCompany {
            time_zone: Some("America/Lima".into()),
            ..company
        };
        assert_eq!(parsed(&zone), Ok(Command::Create(company)));
        assert_eq!(
            parsed(&["--reissue", "--admin-email", "ana@acme.test"]),
            Ok(Command::Reissue("ana@acme.test".into()))
        );
        assert_eq!(parsed(&["--help"]), Ok(Command::Help));
        let with_help = [&FULL[..], &["--help"]].concat();
        assert_eq!(parsed(&with_help), Ok(Command::Help));
    }

    #[test]
    fn a_line_that_is_not_understood_says_why() {
        for (line, reason) in [
            (vec![], "Falta --company."),
            (FULL[..6].to_vec(), "Falta --admin-email."),
            (FULL[..7].to_vec(), "Falta el valor de --admin-email."),
            (
                vec!["--company", "--admin-email", "ana@acme.test"],
                "Falta el valor de --company.",
            ),
            (
                [&FULL[..], &["--company", "Otra"]].concat(),
                "--company está dos veces.",
            ),
            (vec!["--empresa", "Acme"], "Opción desconocida: --empresa."),
            (vec!["Acme"], "Opción desconocida: Acme."),
            (vec!["--reissue"], "Falta --admin-email."),
            (
                [&FULL[..], &["--reissue"]].concat(),
                "--reissue va solo con --admin-email.",
            ),
        ] {
            assert_eq!(parsed(&line), Err(reason.to_owned()), "{line:?}");
        }
    }
}

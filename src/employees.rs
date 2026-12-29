//! Legajo digital: employee records — CRUD for admins (no physical deletes),
//! self-view for every collaborator, and a manager-cycle guard.

use crate::attendance::clock::refusal_text;
use crate::auth::password::PasswordCard;
use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod access;
pub mod access_page;
pub mod new_user;
pub mod new_user_page;
pub mod profile;
pub mod profile_page;
pub mod users;
pub mod users_page;

/// A department ("área") of the organization.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Department {
    pub id: Uuid,
    pub name: String,
}

/// A position ("puesto") of the organization's catalogue (S5 of
/// `odd/tasks/usuarios-roles-ajustes.md`), as the legajo form offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Position {
    pub id: Uuid,
    pub name: String,
}

/// A sede of the organization's catalogue (S3 of
/// `odd/tasks/segmentacion.md`), as the legajo form offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Location {
    pub id: Uuid,
    pub name: String,
}

/// An employee record ("legajo digital").
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Employee {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    /// The position's name, as every screen shows it (blank without one).
    pub position: String,
    /// The position of the catalogue (`None`: sin puesto). A reader that
    /// selects only the display text (the org chart's own query) gets
    /// `None` here.
    #[cfg_attr(feature = "ssr", sqlx(default))]
    pub position_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub department: Option<String>,
    pub manager_id: Option<Uuid>,
    pub manager_name: Option<String>,
    /// The sede's name, as every screen shows it.
    pub location: Option<String>,
    /// The sede of the catalogue (`None`: sin sede; like `position_id` for
    /// a reader that selects only the display text).
    #[cfg_attr(feature = "ssr", sqlx(default))]
    pub location_id: Option<Uuid>,
    pub phone: Option<String>,
    pub hire_date: NaiveDate,
    pub birth_date: Option<NaiveDate>,
    pub status: String,
}

/// Form input for creating/editing an employee (all strings; validated server-side).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeeInput {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    /// The position as a name (blank: none), for clients that write it as
    /// text; the admin form chooses one of the catalogue instead
    /// ([`POSITION_FIELD`] of [`save_employee`]), and then this is unused.
    #[serde(default)]
    pub position: String,
    pub department_id: Option<String>,
    pub manager_id: Option<String>,
    /// The sede as a name (blank: none), for clients that write it as text;
    /// the admin form chooses one of the catalogue instead
    /// ([`LOCATION_FIELD`] of [`save_employee`]), and then this is unused.
    pub location: Option<String>,
    pub phone: Option<String>,
    pub hire_date: String,
    pub birth_date: Option<String>,
}

/// A legajo without first or last name.
pub const NAMES_REQUIRED: &str = "Nombre y apellido son obligatorios.";
/// An e-mail that does not look like one.
pub const EMAIL_INVALID: &str = "El email no parece válido.";
/// An e-mail another legajo or account already has, in this company or in
/// another one (it never says which): the in-tenant pre-check and the
/// global constraints of legajos and accounts give the same words.
pub const DUPLICATE_EMAIL: &str = "Ya existe un legajo con ese email.";
/// A hire date that is not `AAAA-MM-DD`.
pub const HIRE_DATE_INVALID: &str = "La fecha de ingreso debe ser AAAA-MM-DD.";
/// A birth date that is not `AAAA-MM-DD`.
pub const BIRTH_DATE_INVALID: &str = "La fecha de nacimiento debe ser AAAA-MM-DD.";
/// An área that is not one of the company's.
pub const AREA_NOT_CHOSEN: &str = "El área seleccionada no existe.";
/// A manager who is not a legajo of the company.
pub const MANAGER_NOT_CHOSEN: &str = "El manager seleccionado no existe.";

/// Lists all employees (admin only).
#[server]
pub async fn list_employees() -> Result<Vec<Employee>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersView).await?;
    let pool = pool().await?;
    db::list(&pool, user.tenant_id).await
}

/// The current user's own record, if linked to one.
#[server]
pub async fn my_employee() -> Result<Option<Employee>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::OwnProfile)?;
    let pool = pool().await?;
    db::my_record(&pool, &user).await
}

/// Departments for the form's `<select>`.
#[server]
pub async fn list_departments() -> Result<Vec<Department>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::OrgChart)?;
    let pool = pool().await?;
    db::list_departments_in_tenant(&pool, user.tenant_id).await
}

/// What the legajo form shows (admin only): the catalogs of its selects,
/// the legajo being edited (`None`: a new one), the server's
/// date (the new legajo's default hire date) and the legajo's opening
/// vacation balance (S7 of `odd/tasks/vacaciones-periodo-lct.md`; 0 for a
/// new one).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmployeeFormData {
    pub departments: Vec<Department>,
    pub managers: Vec<Employee>,
    /// The positions of the catalogue, by name.
    pub positions: Vec<Position>,
    /// The sedes of the catalogue, by name.
    pub locations: Vec<Location>,
    pub employee: Option<Employee>,
    pub today: NaiveDate,
    pub opening_leave_days: i32,
}

/// The field of the opening vacation balance (S7), outside
/// [`EmployeeInput`] so only the admin form sends it.
pub const OPENING_FIELD: &str = "opening_leave_days";

/// The field of the position chosen from the catalogue (S5 of
/// `odd/tasks/usuarios-roles-ajustes.md`): its id, or blank for none.
/// Outside [`EmployeeInput`], so only the admin form sends it; without it
/// the position is `input[position]`, a name.
pub const POSITION_FIELD: &str = "position_id";

/// The field of the sede chosen from the catalogue (S3 of
/// `odd/tasks/segmentacion.md`), like [`POSITION_FIELD`]; without it the
/// sede is `input[location]`, a name.
pub const LOCATION_FIELD: &str = "location_id";

/// The refusal of an opening balance that is not a whole number of days
/// from 0 to 365.
pub const OPENING_INVALID: &str =
    "Los días pendientes de períodos anteriores tienen que ser un número entero entre 0 y 365.";

/// The opening balance as sent: `None` (not sent) leaves it as stored,
/// otherwise, once trimmed, plain ASCII digits from 0 to 365 (no sign,
/// so `""` and `"+8"` are refused).
pub fn parse_opening(raw: Option<&str>) -> Result<Option<i32>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let raw = raw.trim();
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(OPENING_INVALID.to_owned());
    }
    match raw.parse::<i32>() {
        Ok(days) if (0..=365).contains(&days) => Ok(Some(days)),
        _ => Err(OPENING_INVALID.to_owned()),
    }
}

/// An optional argument of [`save_employee`] as sent ([`OPENING_FIELD`],
/// [`POSITION_FIELD`], [`LOCATION_FIELD`]): `None` only when the request
/// omits the field.
/// Unlike `Option<String>`, which the form decoding turns into `None` for
/// an empty value, a present but empty field stays `Some("")`: an empty
/// opening balance is refused ([`parse_opening`]), an empty position or
/// sede is none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SentField(pub Option<String>);

impl Serialize for SentField {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SentField {
    /// A present field is always `Some`, even empty; an omitted one gets
    /// [`Default`] through `#[server(default)]`.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|raw| Self(Some(raw)))
    }
}

impl EmployeeInput {
    /// The form's values for `employee` as stored: saving them untouched
    /// writes back exactly what is there.
    pub fn from_employee(employee: &Employee) -> Self {
        Self {
            first_name: employee.first_name.clone(),
            last_name: employee.last_name.clone(),
            email: employee.email.clone(),
            position: employee.position.clone(),
            department_id: employee.department_id.map(|id| id.to_string()),
            manager_id: employee.manager_id.map(|id| id.to_string()),
            location: employee.location.clone(),
            phone: employee.phone.clone(),
            hire_date: employee.hire_date.format("%Y-%m-%d").to_string(),
            birth_date: employee
                .birth_date
                .map(|date| date.format("%Y-%m-%d").to_string()),
        }
    }

    /// A new legajo's values: blank, hired `today`.
    pub fn blank(today: NaiveDate) -> Self {
        Self {
            hire_date: today.format("%Y-%m-%d").to_string(),
            ..Self::default()
        }
    }

    /// The values `data` opens the form with.
    pub fn for_form(data: &EmployeeFormData) -> Self {
        data.employee
            .as_ref()
            .map_or_else(|| Self::blank(data.today), Self::from_employee)
    }
}

/// The legajo form's data for legajo `id` (`None`: a new legajo), admin
/// only ([`ssr::form_data`]).
#[server]
pub async fn employee_form(id: Option<String>) -> Result<EmployeeFormData, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersEdit).await?;
    let pool = pool().await?;
    let id = parse_id(id)?;
    let today = crate::leaves::clock::today(&pool, user.tenant_id).await?;
    db::form_data(&pool, &user, id, today).await
}

/// Creates (`id` empty) or updates (`id` set) an employee (admin only),
/// with the opening vacation balance when sent ([`parse_opening`]) and the
/// position and the sede of the catalogues when chosen ([`POSITION_FIELD`],
/// [`LOCATION_FIELD`]).
#[server]
pub async fn save_employee(
    id: Option<String>,
    input: EmployeeInput,
    #[server(default)] opening_leave_days: SentField,
    #[server(default)] position_id: SentField,
    #[server(default)] location_id: SentField,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersEdit).await?;
    let pool = pool().await?;
    let id = parse_id(id)?;
    db::save_legajo(
        &pool,
        user.tenant_id,
        id,
        &input,
        opening_leave_days.0.as_deref(),
        db::Chosen {
            position_id: position_id.0.as_deref(),
            location_id: location_id.0.as_deref(),
        },
    )
    .await
}

/// Soft-deactivates an employee (admin only; records are never deleted)
/// and cancels their leave requests that have not started yet and their
/// open sessions; returns how many requests (`ssr::deactivate`).
#[server]
pub async fn deactivate_employee(id: String) -> Result<u64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersDeactivate).await?;
    let pool = pool().await?;
    let Some(id) = parse_id(Some(id))? else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let today = crate::leaves::clock::today(&pool, user.tenant_id).await?;
    db::deactivate(&pool, &user, id, today).await
}

/// Reactivates a deactivated employee (admin only): the person can sign in
/// again. The leave requests the deactivation cancelled stay cancelled and
/// their sessions do not come back (`ssr::reactivate`, S11 of
/// `odd/tasks/vacaciones-cierre.md`).
#[server]
pub async fn reactivate_employee(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersDeactivate).await?;
    let pool = pool().await?;
    let Some(id) = parse_id(Some(id))? else {
        return Err(ServerFnError::new("Id inválido."));
    };
    db::reactivate(&pool, &user, id).await
}

/// How many leave requests of legajo `id` deactivating it would cancel
/// (admin only, read-only): its confirmation says so first. Refused with
/// the reason when the deactivation itself would be (`ssr::future_leave`).
#[server]
pub async fn future_leave_to_cancel(
    id: String,
) -> Result<crate::leaves::offboarding::FutureLeave, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::employees::ssr as db;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersDeactivate).await?;
    let pool = pool().await?;
    let Some(id) = parse_id(Some(id))? else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let today = crate::leaves::clock::today(&pool, user.tenant_id).await?;
    db::future_leave(&pool, &user, id, today).await
}

// Server-only on purpose: its only callers are `#[server]` fn bodies, which
// the macro compiles only under `ssr` (the hydrate build gets client stubs),
// so without the cfg it would be dead code in the WASM build.
#[cfg(feature = "ssr")]
fn parse_id(id: Option<String>) -> Result<Option<Uuid>, ServerFnError> {
    match id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => Uuid::parse_str(&s)
            .map(Some)
            .map_err(|_| ServerFnError::new("Id inválido.")),
    }
}

// ---------------------------------------------------------------------------
// Server-only database layer
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{Department, Employee, EmployeeInput, Location, Position};
    use crate::auth::{AuthUser, Role};
    use crate::permissions::{ssr::AdminOnly, Permission};
    use crate::settings::catalog::ssr::{resolve_location, resolve_position, EntryChoice};
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::{PgConnection, PgPool};
    use std::collections::HashSet;
    use uuid::Uuid;

    const EMPLOYEE_SELECT: &str = "\
        SELECT e.id, e.first_name, e.last_name, e.email, e.position, e.position_id, \
               e.department_id, d.name AS department, \
               e.manager_id, (m.first_name || ' ' || m.last_name) AS manager_name, \
               e.location, e.location_id, e.phone, e.hire_date, e.birth_date, e.status \
        FROM employees e \
        LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
        LEFT JOIN employees m ON m.id = e.manager_id AND m.tenant_id = e.tenant_id";

    use super::{
        AREA_NOT_CHOSEN, BIRTH_DATE_INVALID, DUPLICATE_EMAIL, EMAIL_INVALID, HIRE_DATE_INVALID,
        MANAGER_NOT_CHOSEN, NAMES_REQUIRED,
    };

    /// Why a legajo was not saved: its e-mail is taken (a typed answer,
    /// so a caller can say who has it, [`super::access`]), or any other
    /// refusal or failure.
    #[derive(Debug)]
    pub(crate) enum LegajoError {
        DuplicateEmail,
        Other(ServerFnError),
    }

    impl LegajoError {
        /// The answer of a server function: the duplicate with
        /// [`DUPLICATE_EMAIL`].
        pub(crate) fn into_server(self) -> ServerFnError {
            match self {
                LegajoError::DuplicateEmail => ServerFnError::new(DUPLICATE_EMAIL),
                LegajoError::Other(err) => err,
            }
        }
    }

    impl From<ServerFnError> for LegajoError {
        fn from(err: ServerFnError) -> Self {
            LegajoError::Other(err)
        }
    }

    impl From<sqlx::Error> for LegajoError {
        fn from(err: sqlx::Error) -> Self {
            LegajoError::Other(err.into())
        }
    }

    /// The single error for writing to an unknown employee id; another
    /// tenant's id gets exactly this one too.
    pub(crate) const EMPLOYEE_NOT_FOUND: &str = "El legajo no existe.";

    /// An admin deactivating the legajo linked to their own account.
    const OWN_LEGAJO: &str = "No podés desactivar tu propio legajo. \
        Pedile a otra persona de Recursos Humanos que lo haga.";

    /// A deactivation that would leave the company with no admin account
    /// able to sign in.
    const LAST_ADMIN: &str =
        "No se puede desactivar: es la única cuenta de administración activa de la empresa.";

    /// The tenant's employees ordered by name (search is applied client-side).
    pub async fn list(pool: &PgPool, tenant_id: Uuid) -> Result<Vec<Employee>, ServerFnError> {
        let rows = sqlx::query_as::<_, Employee>(&format!(
            "{EMPLOYEE_SELECT} WHERE e.tenant_id = $1 ORDER BY e.last_name, e.first_name"
        ))
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// One employee of `tenant_id` by id; another tenant's id is `None`,
    /// exactly like a nonexistent one.
    pub async fn get_in_tenant(
        pool: &PgPool,
        tenant_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Employee>, ServerFnError> {
        let row = sqlx::query_as::<_, Employee>(&format!(
            "{EMPLOYEE_SELECT} WHERE e.id = $1 AND e.tenant_id = $2"
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(pool)
        .await?;
        Ok(row)
    }

    /// The legajo form's data for `actor` (admins only): their tenant's
    /// catalogs and, for `id`, that legajo as stored. Another tenant's id
    /// is rejected exactly like a nonexistent one.
    pub async fn form_data(
        pool: &PgPool,
        actor: &AuthUser,
        id: Option<Uuid>,
        today: NaiveDate,
    ) -> Result<super::EmployeeFormData, ServerFnError> {
        const { AdminOnly::new(Permission::UsersEdit) }.check(actor)?;
        let employee = match id {
            None => None,
            Some(id) => Some(
                get_in_tenant(pool, actor.tenant_id, id)
                    .await?
                    .ok_or_else(|| ServerFnError::new(EMPLOYEE_NOT_FOUND))?,
            ),
        };
        let opening_leave_days = match &employee {
            None => 0,
            Some(employee) => {
                sqlx::query_scalar(
                    "SELECT opening_leave_days FROM employees WHERE id = $1 AND tenant_id = $2",
                )
                .bind(employee.id)
                .bind(actor.tenant_id)
                .fetch_one(pool)
                .await?
            }
        };
        let positions = sqlx::query_as::<_, Position>(
            "SELECT id, name FROM positions WHERE tenant_id = $1 ORDER BY name, id",
        )
        .bind(actor.tenant_id)
        .fetch_all(pool)
        .await?;
        let locations = sqlx::query_as::<_, Location>(
            "SELECT id, name FROM locations WHERE tenant_id = $1 ORDER BY name, id",
        )
        .bind(actor.tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(super::EmployeeFormData {
            departments: list_departments_in_tenant(pool, actor.tenant_id).await?,
            managers: list(pool, actor.tenant_id).await?,
            positions,
            locations,
            employee,
            today,
            opening_leave_days,
        })
    }

    /// The tenant's departments ordered by name.
    pub async fn list_departments_in_tenant(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<Department>, ServerFnError> {
        let rows = sqlx::query_as::<_, Department>(
            "SELECT id, name FROM departments WHERE tenant_id = $1 ORDER BY name",
        )
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Whether `id` names a department of `tenant_id`.
    async fn department_in_tenant(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Uuid,
    ) -> Result<bool, ServerFnError> {
        let (found,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM departments WHERE id = $1 AND tenant_id = $2)",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_one(conn)
        .await?;
        Ok(found)
    }

    /// Whether `id` names an employee of `tenant_id`.
    pub(crate) async fn employee_in_tenant(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Uuid,
    ) -> Result<bool, ServerFnError> {
        let (found,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM employees WHERE id = $1 AND tenant_id = $2)",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_one(conn)
        .await?;
        Ok(found)
    }

    /// The record linked to `user`, if any.
    pub async fn my_record(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Option<Employee>, ServerFnError> {
        match user.employee_id {
            Some(employee_id) => get_in_tenant(pool, user.tenant_id, employee_id).await,
            None => Ok(None),
        }
    }

    /// Validates input, guards against manager cycles and duplicate emails,
    /// then inserts (into `tenant_id`) or updates. Returns the employee id.
    ///
    /// Tenant isolation: every client-supplied UUID (the updated `id`,
    /// `department_id`, `manager_id`) must belong to `tenant_id`. Another
    /// tenant's UUID behaves exactly like a nonexistent one: same error
    /// text and nothing is written (an unknown updated `id` is rejected
    /// before any other check that could tell the two apart).
    pub async fn save(
        pool: &PgPool,
        tenant_id: Uuid,
        id: Option<Uuid>,
        input: &EmployeeInput,
    ) -> Result<Uuid, ServerFnError> {
        save_with_opening(pool, tenant_id, id, input, None).await
    }

    /// [`save`] with the opening vacation balance (S7) as the admin form
    /// sends it ([`super::parse_opening`]): checked before anything else
    /// and written in the same statement. Not sent: a new legajo gets 0
    /// and an updated one keeps what it had.
    pub async fn save_with_opening(
        pool: &PgPool,
        tenant_id: Uuid,
        id: Option<Uuid>,
        input: &EmployeeInput,
        opening: Option<&str>,
    ) -> Result<Uuid, ServerFnError> {
        save_legajo(pool, tenant_id, id, input, opening, Chosen::default()).await
    }

    /// The entries of the catalogues the admin form chooses, as it sends
    /// them: an id, or blank for none. Not sent, each one is the name in
    /// the input (`input.position`, `input.location`).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Chosen<'a> {
        /// [`super::POSITION_FIELD`].
        pub position_id: Option<&'a str>,
        /// [`super::LOCATION_FIELD`].
        pub location_id: Option<&'a str>,
    }

    /// `chosen` when the form sent it, else the name `typed`.
    fn choice<'a>(chosen: Option<&'a str>, typed: &'a str) -> EntryChoice<'a> {
        chosen.map_or(EntryChoice::Named(typed), EntryChoice::Chosen)
    }

    /// [`save_with_opening`] with the position and the sede as the admin
    /// form chooses them ([`Chosen`]). Either way the legajo stores each
    /// entry and shows its name ([`resolve_position`],
    /// [`resolve_location`]), in one transaction with the rest.
    pub async fn save_legajo(
        pool: &PgPool,
        tenant_id: Uuid,
        id: Option<Uuid>,
        input: &EmployeeInput,
        opening: Option<&str>,
        chosen: Chosen<'_>,
    ) -> Result<Uuid, ServerFnError> {
        // The legajo's own rules need no database: checked before the
        // transaction opens.
        let opening = own_rules(input, opening)?;
        let mut tx = pool.begin().await?;
        let saved = save_checked_in(&mut tx, tenant_id, id, input, opening, chosen)
            .await
            .map_err(LegajoError::into_server)?;
        tx.commit().await?;
        Ok(saved)
    }

    /// [`save_legajo`] inside the caller's transaction, which commits it
    /// (an invitation creates the legajo and its account together,
    /// [`super::access`]). On a refusal the caller drops the transaction (a
    /// position or a sede written as a new name may be in it already); a
    /// taken e-mail is [`LegajoError::DuplicateEmail`].
    pub(crate) async fn save_legajo_in(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Option<Uuid>,
        input: &EmployeeInput,
        opening: Option<&str>,
        chosen: Chosen<'_>,
    ) -> Result<Uuid, LegajoError> {
        let opening = own_rules(input, opening)?;
        save_checked_in(conn, tenant_id, id, input, opening, chosen).await
    }

    /// The opening balance as sent ([`super::parse_opening`]), then the
    /// legajo's own rules ([`validate`]): the first refusals of a save, in
    /// that order, without the database (a new user checks them before its
    /// password, [`super::new_user`]).
    pub(crate) fn own_rules(
        input: &EmployeeInput,
        opening: Option<&str>,
    ) -> Result<Option<i32>, ServerFnError> {
        let opening = super::parse_opening(opening).map_err(ServerFnError::new)?;
        validate(input)?;
        Ok(opening)
    }

    /// The rest of a save, once [`own_rules`] passed (`opening` parsed).
    async fn save_checked_in(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        id: Option<Uuid>,
        input: &EmployeeInput,
        opening: Option<i32>,
        chosen: Chosen<'_>,
    ) -> Result<Uuid, LegajoError> {
        if let Some(id) = id {
            if !employee_in_tenant(&mut *conn, tenant_id, id).await? {
                return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND).into());
            }
        }
        let email = normalized_email(&input.email);
        let hire_date = NaiveDate::parse_from_str(&input.hire_date, "%Y-%m-%d")
            .map_err(|_| ServerFnError::new(HIRE_DATE_INVALID))?;
        // Optional birth date: empty means "sin fecha" (NULL).
        let birth_date = match normalize_optional(&input.birth_date) {
            None => None,
            Some(text) => Some(
                NaiveDate::parse_from_str(&text, "%Y-%m-%d")
                    .map_err(|_| ServerFnError::new(BIRTH_DATE_INVALID))?,
            ),
        };
        let department_id = parse_opt_uuid(input.department_id.as_deref())?;
        let manager_id = parse_opt_uuid(input.manager_id.as_deref())?;
        let phone = normalize_optional(&input.phone);

        if let Some(department_id) = department_id {
            if !department_in_tenant(&mut *conn, tenant_id, department_id).await? {
                return Err(ServerFnError::new(AREA_NOT_CHOSEN).into());
            }
        }
        if let Some(manager_id) = manager_id {
            if !employee_in_tenant(&mut *conn, tenant_id, manager_id).await? {
                return Err(ServerFnError::new(MANAGER_NOT_CHOSEN).into());
            }
        }

        if let Some(id) = id {
            ensure_no_cycle(&mut *conn, tenant_id, id, manager_id).await?;
        }

        // employees.email is globally unique (decision L8: one user = one
        // company, login by email). The pre-check only looks inside the
        // actor's tenant; a collision with another tenant's email is left to
        // the `employees_email_key` constraint and mapped to this same
        // generic message, so it never reveals the other tenant or its row.
        let duplicate: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM employees \
             WHERE tenant_id = $1 AND email = $2 AND ($3::uuid IS NULL OR id <> $3)",
        )
        .bind(tenant_id)
        .bind(&email)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
        if duplicate.is_some() {
            return Err(LegajoError::DuplicateEmail);
        }

        let position = choice(chosen.position_id, &input.position);
        let (position_id, position) = resolve_position(&mut *conn, tenant_id, position).await?;
        let location = choice(
            chosen.location_id,
            input.location.as_deref().unwrap_or_default(),
        );
        let (location_id, location) = resolve_location(&mut *conn, tenant_id, location).await?;
        let saved = match id {
            Some(id) => {
                // Scoped to the tenant: another tenant's id matches no row,
                // and a row gone since the check above is rejected too.
                let updated = sqlx::query(
                    "UPDATE employees \
                     SET first_name = $1, last_name = $2, email = $3, position = $4, \
                         department_id = $5, manager_id = $6, location = $7, phone = $8, \
                         hire_date = $9, birth_date = $10, \
                         opening_leave_days = COALESCE($13, opening_leave_days), \
                         position_id = $14, location_id = $15 \
                     WHERE id = $11 AND tenant_id = $12",
                )
                .bind(input.first_name.trim())
                .bind(input.last_name.trim())
                .bind(&email)
                .bind(&position)
                .bind(department_id)
                .bind(manager_id)
                .bind(&location)
                .bind(&phone)
                .bind(hire_date)
                .bind(birth_date)
                .bind(id)
                .bind(tenant_id)
                .bind(opening)
                .bind(position_id)
                .bind(location_id)
                .execute(&mut *conn)
                .await
                .map_err(email_conflict)?;
                if updated.rows_affected() == 0 {
                    return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND).into());
                }
                id
            }
            None => {
                let (new_id,): (Uuid,) = sqlx::query_as(
                    "INSERT INTO employees \
                     (tenant_id, first_name, last_name, email, position, department_id, \
                      manager_id, location, phone, hire_date, birth_date, opening_leave_days, \
                      position_id, location_id) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, COALESCE($12, 0), \
                             $13, $14) \
                     RETURNING id",
                )
                .bind(tenant_id)
                .bind(input.first_name.trim())
                .bind(input.last_name.trim())
                .bind(&email)
                .bind(&position)
                .bind(department_id)
                .bind(manager_id)
                .bind(&location)
                .bind(&phone)
                .bind(hire_date)
                .bind(birth_date)
                .bind(opening)
                .bind(position_id)
                .bind(location_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(email_conflict)?;
                new_id
            }
        };
        Ok(saved)
    }

    /// Maps a violation of the global email constraint of the legajos or of
    /// the accounts (an invitation creates both) to
    /// [`LegajoError::DuplicateEmail`] (see [`save`]); any other error
    /// passes through.
    pub(crate) fn email_conflict(err: sqlx::Error) -> LegajoError {
        match &err {
            sqlx::Error::Database(db)
                if matches!(
                    db.constraint(),
                    Some("employees_email_key" | "users_email_key")
                ) =>
            {
                LegajoError::DuplicateEmail
            }
            _ => err.into(),
        }
    }

    /// Soft status change (`active` / `inactive`); no physical deletes.
    /// A change dates itself (`status_changed_at`, migration 0039); writing
    /// the status it already has keeps the date. Scoped to `tenant_id`:
    /// another tenant's id matches no row and is rejected exactly like a
    /// nonexistent one. Tests only: it bypasses every rule of [`deactivate`]
    /// (lock, refusals, sessions, links, the Administrador role), which the
    /// app's only way to deactivate a legajo is.
    #[cfg(test)]
    pub async fn set_status(
        pool: &PgPool,
        tenant_id: Uuid,
        id: Uuid,
        status: &str,
    ) -> Result<(), ServerFnError> {
        let updated = sqlx::query(
            "UPDATE employees SET status = $1, \
                 status_changed_at = CASE WHEN status = $1 THEN status_changed_at ELSE now() END \
             WHERE id = $2 AND tenant_id = $3",
        )
        .bind(status)
        .bind(id)
        .bind(tenant_id)
        .execute(pool)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND));
        }
        Ok(())
    }

    /// What [`deactivate`] would cancel for legajo `id` of `actor`'s
    /// tenant on `today` (admins only, read-only): its future leave while
    /// it is active, nothing once inactive. Another tenant's id is
    /// rejected like a nonexistent one; an active legajo that [`deactivate`]
    /// would refuse is refused with the same reason ([`refusal`]).
    pub async fn future_leave(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
        today: NaiveDate,
    ) -> Result<crate::leaves::offboarding::FutureLeave, ServerFnError> {
        const { AdminOnly::new(Permission::UsersDeactivate) }.check(actor)?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM employees WHERE id = $1 AND tenant_id = $2")
                .bind(id)
                .bind(actor.tenant_id)
                .fetch_optional(pool)
                .await?;
        match status.as_deref() {
            None => Err(ServerFnError::new(EMPLOYEE_NOT_FOUND)),
            Some("inactive") => Ok(Default::default()),
            Some(_) => {
                let mut conn = pool.acquire().await?;
                if let Some(reason) = refusal(&mut conn, actor, id).await? {
                    return Err(ServerFnError::new(reason));
                }
                crate::leaves::offboarding::count_future_requests(
                    &mut conn,
                    actor.tenant_id,
                    id,
                    today,
                )
                .await
            }
        }
    }

    /// Why deactivating the active legajo `id` of `actor`'s tenant must be
    /// refused, if it must: it is linked to `actor`'s own account
    /// ([`OWN_LEGAJO`]), or it is linked to an admin account and no other
    /// admin account of the tenant could still sign in ([`LAST_ADMIN`]; one
    /// can when it has no legajo or its legajo is not inactive, exactly as
    /// the session lookup decides,
    /// [`crate::auth::ssr::LEGAJO_ALLOWS_SIGN_IN`]). Read-only; only
    /// [`deactivate`], under [`lock_deactivations`], makes it final.
    async fn refusal(
        conn: &mut PgConnection,
        actor: &AuthUser,
        id: Uuid,
    ) -> Result<Option<&'static str>, ServerFnError> {
        let (own, takes_admin, admin_left): (bool, bool, bool) = sqlx::query_as(&format!(
            "SELECT \
               EXISTS (SELECT 1 FROM users \
                       WHERE id = $3 AND tenant_id = $1 AND employee_id = $2), \
               EXISTS (SELECT 1 FROM users \
                       WHERE tenant_id = $1 AND role = 'admin' AND employee_id = $2), \
               EXISTS (SELECT 1 FROM users u \
                       LEFT JOIN employees e \
                         ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
                       WHERE u.tenant_id = $1 AND u.role = 'admin' \
                         AND u.employee_id IS DISTINCT FROM $2 AND {})",
            crate::auth::ssr::LEGAJO_ALLOWS_SIGN_IN
        ))
        .bind(actor.tenant_id)
        .bind(id)
        .bind(actor.id)
        .fetch_one(&mut *conn)
        .await?;
        Ok(if own {
            Some(OWN_LEGAJO)
        } else if takes_admin && !admin_left {
            Some(LAST_ADMIN)
        } else {
            None
        })
    }

    /// Serializes the deactivations of `tenant_id` until the transaction
    /// ends (transaction-scoped advisory lock): two admins deactivating each
    /// other check [`refusal`] one after the other, so the second one sees
    /// the first one's legajo inactive and at least one admin remains.
    pub(crate) async fn lock_deactivations(
        conn: &mut PgConnection,
        tenant_id: Uuid,
    ) -> Result<(), ServerFnError> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("deactivate:employees:{tenant_id}"))
            .execute(conn)
            .await?;
        Ok(())
    }

    /// Deactivates legajo `id` of `actor`'s tenant (admins only). When it
    /// goes from active to inactive, the same transaction cancels its
    /// leave requests that start after `today`
    /// ([`crate::leaves::offboarding::cancel_future_requests`], S6 of
    /// `odd/tasks/vacaciones-periodo-lct.md`) and deletes the sessions of
    /// the accounts linked to it (S11 of `odd/tasks/vacaciones-cierre.md`)
    /// and their access links ([`crate::auth::access`]), and takes the
    /// Administrador role from those accounts through the roles screen's
    /// own removal ([`crate::permissions::roles::ssr::take_admin`], S21 of
    /// `odd/tasks/usuarios-roles-ajustes.md`; reactivating does not give
    /// it back); deactivating an inactive legajo again changes nothing.
    /// Returns how many were cancelled.
    /// Another tenant's id is rejected like a nonexistent one. Refused,
    /// writing nothing, when [`refusal`] says so.
    pub async fn deactivate(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
        today: NaiveDate,
    ) -> Result<u64, ServerFnError> {
        const { AdminOnly::new(Permission::UsersDeactivate) }.check(actor)?;
        let tenant_id = actor.tenant_id;
        let mut tx = pool.begin().await?;
        // The tenant's deactivation lock first (only deactivations take it),
        // then the balance lock, as an approval takes it: never the other
        // way round.
        lock_deactivations(&mut tx, tenant_id).await?;
        crate::leaves::ssr::lock_balance(&mut tx, "leave", tenant_id, id).await?;
        let previous: Option<String> = sqlx::query_scalar(
            "SELECT status FROM employees WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(previous) = previous else {
            return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND));
        };
        if previous == "inactive" {
            return Ok(0);
        }
        if let Some(reason) = refusal(&mut tx, actor, id).await? {
            return Err(ServerFnError::new(reason));
        }
        sqlx::query(
            "UPDATE employees SET status = 'inactive', status_changed_at = now() \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
        let cancelled = crate::leaves::offboarding::cancel_future_requests(
            &mut tx, tenant_id, id, actor.id, today,
        )
        .await?;
        // S21: a deactivated person holds no Administrador role. [`refusal`]
        // already kept an administrator able to sign in outside this legajo,
        // so the removal's own last-administrator rule never refuses here.
        let admins: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM users \
             WHERE tenant_id = $1 AND employee_id = $2 AND role = 'admin' ORDER BY id",
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        for user in admins {
            crate::permissions::roles::ssr::take_admin(&mut tx, actor, user).await?;
        }
        // S11 of `odd/tasks/vacaciones-cierre.md`: the person loses access.
        // The session lookup already refuses an inactive legajo; deleting
        // the sessions of the accounts linked to it is defence in depth.
        // Their access links go too (T10a of
        // `odd/tasks/usuarios-roles-ajustes.md`), so a reactivation brings
        // none back.
        for table in ["sessions", "access_links"] {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE user_id IN \
                 (SELECT id FROM users WHERE tenant_id = $1 AND employee_id = $2)"
            ))
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(cancelled)
    }

    /// Reactivates legajo `id` of `actor`'s tenant (admins only), under the
    /// same per-tenant deactivation lock as [`deactivate`]: the person can
    /// sign in again (S11 of `odd/tasks/vacaciones-cierre.md`). Nothing else
    /// comes back: the leave requests the deactivation cancelled stay
    /// cancelled and their sessions were deleted for good. Reactivating an
    /// active legajo changes nothing. Another tenant's id is rejected like a
    /// nonexistent one.
    pub async fn reactivate(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
    ) -> Result<(), ServerFnError> {
        const { AdminOnly::new(Permission::UsersDeactivate) }.check(actor)?;
        let tenant_id = actor.tenant_id;
        let mut tx = pool.begin().await?;
        // The same lock the deactivations take: a reactivation and a
        // deactivation of the tenant's admins never interleave.
        lock_deactivations(&mut tx, tenant_id).await?;
        let previous: Option<String> = sqlx::query_scalar(
            "SELECT status FROM employees WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(previous) = previous else {
            return Err(ServerFnError::new(EMPLOYEE_NOT_FOUND));
        };
        if previous == "active" {
            return Ok(());
        }
        sqlx::query(
            "UPDATE employees SET status = 'active', status_changed_at = now() \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Rejects a manager chain that loops back to `employee_id` (or itself).
    /// The walk stays inside `tenant_id`: a chain never leaves the tenant.
    pub async fn ensure_no_cycle(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        employee_id: Uuid,
        new_manager_id: Option<Uuid>,
    ) -> Result<(), ServerFnError> {
        let Some(mut current) = new_manager_id else {
            return Ok(());
        };
        // Managers already walked: revisiting one means the existing chain
        // already loops (only possible via a direct SQL write), so stop with
        // an error instead of walking forever.
        let mut visited = HashSet::new();
        loop {
            if current == employee_id {
                return Err(ServerFnError::new(
                    "Ese manager crearía un ciclo en la línea de reporte.",
                ));
            }
            if !visited.insert(current) {
                return Err(ServerFnError::new(
                    "Ciclo detectado en la línea de reporte.",
                ));
            }
            let next: Option<(Option<Uuid>,)> =
                sqlx::query_as("SELECT manager_id FROM employees WHERE id = $1 AND tenant_id = $2")
                    .bind(current)
                    .bind(tenant_id)
                    .fetch_optional(&mut *conn)
                    .await?;
            match next {
                Some((Some(next_id),)) => current = next_id,
                _ => return Ok(()),
            }
        }
    }

    fn validate(input: &EmployeeInput) -> Result<(), ServerFnError> {
        if input.first_name.trim().is_empty() || input.last_name.trim().is_empty() {
            return Err(ServerFnError::new(NAMES_REQUIRED));
        }
        let email = normalized_email(&input.email);
        if !email.contains('@') || email.len() < 5 {
            return Err(ServerFnError::new(EMAIL_INVALID));
        }
        if NaiveDate::parse_from_str(&input.hire_date, "%Y-%m-%d").is_err() {
            return Err(ServerFnError::new(HIRE_DATE_INVALID));
        }
        Ok(())
    }

    /// An e-mail as legajos and accounts store it: trimmed, in lower case.
    pub(crate) fn normalized_email(raw: &str) -> String {
        raw.trim().to_lowercase()
    }

    fn normalize_optional(value: &Option<String>) -> Option<String> {
        value
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    fn parse_opt_uuid(value: Option<&str>) -> Result<Option<Uuid>, ServerFnError> {
        match normalize_optional(&value.map(str::to_string)) {
            None => Ok(None),
            Some(s) => Uuid::parse_str(&s)
                .map(Some)
                .map_err(|_| ServerFnError::new("Id inválido en el formulario.")),
        }
    }

    /// Role helper used by this module's server functions.
    #[allow(dead_code)]
    pub async fn _unused_role_check(role: Role) -> bool {
        matches!(role, Role::Admin)
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// Admin page `/admin/usuarios`: the user list
/// ([`users_page::UsersDirectory`]), the profile of a person that "Ver
/// perfil" opens ([`profile_page`], T10d: it shows and edits the legajo),
/// the create-user wizard of "Nuevo usuario › Crear usuario"
/// ([`new_user_page`], T10c) and the dialogs of the access links
/// ([`access_page`]: "Invitar usuario", "Recordar ingreso", "Restablecer
/// contraseña"). The wizard and the profile cover the list while the URL
/// has them; the dialogs come last, over both.
#[component]
pub fn LegajosPage() -> impl IntoView {
    let access = access_page::AccessUi::new();
    let query = leptos_router::hooks::use_query_map();
    let held = crate::permissions::held();
    let editor = held.has(crate::permissions::Permission::UsersEdit);
    let viewer = held.has(crate::permissions::Permission::UsersView);
    // The create-user wizard, while the URL has it (only for who may
    // create users).
    let wizard = Memo::new(move |_| {
        editor
            && query.with(|query| {
                query.get_str(new_user_page::WIZARD_KEY) == Some(new_user_page::WIZARD_VALUE)
            })
    });
    // The profile of the legajo the URL names (only for who reads users).
    let profile = Memo::new(move |_| query.with(profile_page::profile_of).filter(|_| viewer));
    // Its data, before the list ([`profile_page::ProfileData`]).
    let profile_data = profile_page::ProfileData::new(profile);
    // What the wizard needs, before the list too ([`new_user_page::WizardData`]).
    let wizard_data = new_user_page::WizardData::new(wizard);

    view! {
        <div class="mx-auto max-w-content">
            <PageHeader
                title="Usuarios"
                subtitle="Mirá a todas las personas de la organización, sumá nuevas y cambiá su estado."
            >
                <PageActions slot>
                    <access_page::NewUserActions access/>
                </PageActions>
            </PageHeader>
            // The list has its own boundary: it streams its rows.
            <users_page::UsersDirectory access/>
            {move || wizard.get().then(|| view! { <new_user_page::NewUserWizard access data=wizard_data/> })}
            {move || profile.get().map(|id| view! {
                <profile_page::UserProfilePage id access data=profile_data/>
            })}
            <access_page::AccessDialogs access/>
        </div>
    }
}

use crate::ui::{PageActions, PageHeader};

/// One option of a select: `(value, label)`.
type Choice = (String, String);

/// A manager option: the name, marked "(inactivo)" when deactivated.
fn manager_choice(m: Employee) -> Choice {
    let inactive = if m.status == "active" {
        ""
    } else {
        " (inactivo)"
    };
    (
        m.id.to_string(),
        format!("{} {}{inactive}", m.first_name, m.last_name),
    )
}

/// The options of a select whose stored value is `current`: the catalog
/// with `current` appended (labelled by `label`) when the catalog lacks
/// it, so the form always opens on the stored value and an untouched save
/// keeps it.
fn choices(
    mut catalog: Vec<Choice>,
    current: Option<&str>,
    label: impl FnOnce() -> String,
) -> Vec<Choice> {
    if let Some(current) = current.filter(|id| !catalog.iter().any(|(v, _)| v == id)) {
        catalog.push((current.to_owned(), label()));
    }
    catalog
}

/// Which card of the profile a legajo form edits
/// (`design/usuarios-roles-ajustes/04-perfil-de-usuario.html`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LegajoCard {
    /// "Información básica": names, dates, e-mail and phone.
    Basic,
    /// "Trabajo": position, área, direct manager, sede and the vacation
    /// days brought from before.
    Work,
}

impl LegajoCard {
    /// Its value in the URL.
    pub const fn slug(self) -> &'static str {
        match self {
            LegajoCard::Basic => "basica",
            LegajoCard::Work => "trabajo",
        }
    }

    /// The card of the URL's value, if it is one.
    pub fn from_slug(slug: &str) -> Option<Self> {
        [LegajoCard::Basic, LegajoCard::Work]
            .into_iter()
            .find(|card| card.slug() == slug)
    }

    /// Its heading while it is edited.
    pub const fn title(self) -> &'static str {
        match self {
            LegajoCard::Basic => "Editar información básica",
            LegajoCard::Work => "Editar trabajo",
        }
    }
}

/// A field of the legajo as its form posts it, and the card that changes
/// it: the one list each card takes its own fields from, posting every
/// other one as stored (a field added here is posted by both cards).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LegajoField {
    FirstName,
    LastName,
    BirthDate,
    HireDate,
    Email,
    Phone,
    Position,
    Area,
    Manager,
    Location,
    Opening,
}

impl LegajoField {
    /// Every field, in the order the cards show them.
    pub const ALL: [LegajoField; 11] = [
        LegajoField::FirstName,
        LegajoField::LastName,
        LegajoField::BirthDate,
        LegajoField::HireDate,
        LegajoField::Email,
        LegajoField::Phone,
        LegajoField::Position,
        LegajoField::Area,
        LegajoField::Manager,
        LegajoField::Location,
        LegajoField::Opening,
    ];

    /// Its name in the form ([`SaveEmployee`]'s arguments).
    pub const fn name(self) -> &'static str {
        match self {
            LegajoField::FirstName => "input[first_name]",
            LegajoField::LastName => "input[last_name]",
            LegajoField::BirthDate => "input[birth_date]",
            LegajoField::HireDate => "input[hire_date]",
            LegajoField::Email => "input[email]",
            LegajoField::Phone => "input[phone]",
            LegajoField::Position => POSITION_FIELD,
            LegajoField::Area => "input[department_id]",
            LegajoField::Manager => "input[manager_id]",
            LegajoField::Location => LOCATION_FIELD,
            LegajoField::Opening => OPENING_FIELD,
        }
    }

    /// The card that changes it.
    pub const fn card(self) -> LegajoCard {
        match self {
            LegajoField::FirstName
            | LegajoField::LastName
            | LegajoField::BirthDate
            | LegajoField::HireDate
            | LegajoField::Email
            | LegajoField::Phone => LegajoCard::Basic,
            LegajoField::Position
            | LegajoField::Area
            | LegajoField::Manager
            | LegajoField::Location
            | LegajoField::Opening => LegajoCard::Work,
        }
    }
}

/// The edit form of one card of a legajo, opened with `data` (the legajo
/// as stored, every field): the card's fields to change, and every other
/// field of the legajo as stored, so it posts to [`SaveEmployee`] exactly
/// what the whole legajo form posted (the one write path: its checks and
/// its transaction). Its values are the elements' initial ones (rendered
/// fresh for each legajo), so saving it untouched writes back exactly what
/// is stored. Creating is the wizard's ([`new_user_page`]).
#[component]
pub fn LegajoForm(
    card: LegajoCard,
    /// The legajo as stored.
    employee: Employee,
    /// The options of its selects and the days brought from before.
    data: EmployeeFormData,
    /// Called once the save worked.
    on_saved: Callback<()>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    use crate::ui::{
        Button, ButtonType, ButtonVariant, DateField, InputKind, SelectField, SelectOption,
        TextField,
    };

    let values = EmployeeInput::from_employee(&employee);
    let opening = data.opening_leave_days.to_string();
    let EmployeeFormData {
        departments,
        managers,
        positions,
        locations,
        ..
    } = data;
    let position_id = employee
        .position_id
        .map(|id| id.to_string())
        .unwrap_or_default();
    let positions: Vec<SelectOption> = positions
        .into_iter()
        .map(|position| SelectOption::new(position.id.to_string(), position.name))
        .collect();
    let location_id = employee
        .location_id
        .map(|id| id.to_string())
        .unwrap_or_default();
    let locations: Vec<SelectOption> = locations
        .into_iter()
        .map(|location| SelectOption::new(location.id.to_string(), location.name))
        .collect();
    let departments = choices(
        departments
            .into_iter()
            .map(|d| (d.id.to_string(), d.name))
            .collect(),
        values.department_id.as_deref(),
        || {
            employee
                .department
                .clone()
                .unwrap_or_else(|| "Área actual".to_owned())
        },
    );
    let managers = choices(
        managers.into_iter().map(manager_choice).collect(),
        values.manager_id.as_deref(),
        || {
            employee
                .manager_name
                .clone()
                .unwrap_or_else(|| "Jefe directo actual".to_owned())
        },
    );
    let select = |choices: Vec<Choice>| {
        choices
            .into_iter()
            .map(|(value, label)| SelectOption::new(value, label))
            .collect::<Vec<_>>()
    };
    let save_action = ServerAction::<SaveEmployee>::new();
    let save_value = save_action.value();
    Effect::new(move |_| {
        if let Some(Ok(_)) = save_value.get() {
            save_value.set(None);
            on_saved.run(());
        }
    });
    let failed = move || {
        save_value.get().and_then(Result::err).map(|err| {
            view! {
                <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                    {crate::attendance::clock::refusal_text(&err)}
                </p>
            }
        })
    };
    // What each field holds as stored, as the form posts it.
    let stored = |field: LegajoField| match field {
        LegajoField::FirstName => values.first_name.clone(),
        LegajoField::LastName => values.last_name.clone(),
        LegajoField::BirthDate => values.birth_date.clone().unwrap_or_default(),
        LegajoField::HireDate => values.hire_date.clone(),
        LegajoField::Email => values.email.clone(),
        LegajoField::Phone => values.phone.clone().unwrap_or_default(),
        LegajoField::Position => position_id.clone(),
        LegajoField::Area => values.department_id.clone().unwrap_or_default(),
        LegajoField::Manager => values.manager_id.clone().unwrap_or_default(),
        LegajoField::Location => location_id.clone(),
        LegajoField::Opening => opening.clone(),
    };
    // The card's own fields, to change: each one once.
    let mut positions = Some(positions);
    let mut locations = Some(locations);
    let mut departments = Some(departments);
    let mut managers = Some(managers);
    let visible = LegajoField::ALL
        .into_iter()
        .filter(|field| field.card() == card)
        .map(|field| {
            let name = field.name();
            let value = RwSignal::new(stored(field));
            match field {
                LegajoField::FirstName => view! { <TextField label="Nombre" name value required=true/> }.into_any(),
                LegajoField::LastName => view! { <TextField label="Apellido" name value required=true/> }.into_any(),
                LegajoField::BirthDate => view! { <DateField label="Fecha de nacimiento" name value/> }.into_any(),
                LegajoField::HireDate => view! { <DateField label="Fecha de ingreso" name value required=true/> }.into_any(),
                LegajoField::Email => view! {
                    <TextField
                        label="Email"
                        name
                        kind=InputKind::Email
                        value
                        required=true
                        help="Es su usuario: si lo cambiás, entra con el email nuevo."
                    />
                }
                .into_any(),
                LegajoField::Phone => view! { <TextField label="Celular" name kind=InputKind::Tel value/> }.into_any(),
                LegajoField::Position => view! {
                    <SelectField
                        label="Puesto"
                        name
                        value
                        options=positions.take().unwrap_or_default()
                        placeholder="Sin puesto"
                        help="Los puestos se cargan en Ajustes › Puestos."
                    />
                }
                .into_any(),
                LegajoField::Area => view! {
                    <SelectField
                        label="Área"
                        name
                        value
                        options=select(departments.take().unwrap_or_default())
                        placeholder="Sin área"
                    />
                }
                .into_any(),
                LegajoField::Manager => view! {
                    <SelectField
                        label="Jefe directo"
                        name
                        value
                        options=select(managers.take().unwrap_or_default())
                        placeholder="Sin jefe directo"
                    />
                }
                .into_any(),
                LegajoField::Location => view! {
                    <SelectField
                        label="Sede"
                        name
                        value
                        options=locations.take().unwrap_or_default()
                        placeholder="Sin sede"
                        help="Las sedes se cargan en Ajustes › Sedes."
                    />
                }
                .into_any(),
                LegajoField::Opening => view! {
                    <div class="sm:col-span-2">
                        <TextField
                            label="Días de vacaciones pendientes de períodos anteriores"
                            name
                            kind=InputKind::Number
                            value
                            required=true
                            help="Los que la persona ya traía sin tomar cuando la empresa empezó a usar Nexo. Se suman a su saldo."
                        />
                    </div>
                }
                .into_any(),
            }
        })
        .collect_view();
    // Every other field of the legajo, as stored.
    let hidden = LegajoField::ALL
        .into_iter()
        .filter(|field| field.card() != card)
        .map(|field| view! { <input type="hidden" name=field.name() value=stored(field)/> })
        .collect_view();
    let fields = view! {
        <div class="grid gap-5 sm:grid-cols-2">{visible}</div>
        {hidden}
    };
    view! {
        <section
            data-legajo=card.slug()
            aria-labelledby=format!("legajo-{}", card.slug())
            class="rounded-card border border-line bg-surface p-6 shadow-card"
        >
            <h3 id=format!("legajo-{}", card.slug()) class="mb-4 text-lg font-semibold text-ink">
                {card.title()}
            </h3>
            <ActionForm action=save_action>
                <div class="flex flex-col gap-5">
                    <input type="hidden" name="id" value=employee.id.to_string()/>
                    {fields}
                    {failed}
                    <div class="flex justify-end gap-3">
                        <Button variant=ButtonVariant::Text on:click=move |_| on_cancel.run(())>
                            "Cancelar"
                        </Button>
                        <Button kind=ButtonType::Submit>"Guardar cambios"</Button>
                    </div>
                </div>
            </ActionForm>
        </section>
    }
    .into_any()
}

/// "Reactivar usuario" in the profile of a deactivated person (S11 of
/// `odd/tasks/vacaciones-cierre.md`): it asks first, inline, and only "Sí,
/// reactivar" posts to [`ReactivateEmployee`]. Reactivating gives the
/// person their access back; the leave requests the deactivation cancelled
/// are not restored, and neither are their sessions.
#[component]
pub(crate) fn ReactivateLegajo(
    id: Uuid,
    action: ServerAction<ReactivateEmployee>,
    /// Whether the confirmation is open (fresh when absent): the test opens
    /// it without a click.
    #[prop(optional)]
    confirm: Option<RwSignal<bool>>,
) -> impl IntoView {
    let confirm = confirm.unwrap_or_default();
    let ask = move |_| {
        action.value().set(None);
        confirm.set(true);
    };
    let back = move |_| confirm.set(false);
    let failed = move || {
        action.value().get().and_then(Result::err).map(|err| {
            let text = match &err {
                ServerFnError::ServerError(message) => message.clone(),
                other => other.to_string(),
            };
            view! { <p role="alert" class="text-sm text-red-600">{text}</p> }
        })
    };
    move || {
        if !confirm.get() {
            return view! {
                <button type="button" on:click=ask class=crate::ui::button_class(crate::ui::ButtonVariant::Outline, crate::ui::ButtonSize::Md)>
                    <crate::ui::Icon name=crate::ui::IconName::RotateCcw size=18 class="shrink-0"/>
                    "Reactivar usuario"
                </button>
            }
            .into_any();
        }
        view! {
            <div
                data-legajo="confirmar-reactivacion"
                class="flex flex-col gap-3 rounded-lg bg-slate-50 p-3"
            >
                <div>
                    <p class="font-semibold text-slate-800">"¿Reactivar este legajo?"</p>
                    <p class="text-sm text-slate-600">
                        "La persona vuelve a poder iniciar sesión. Las solicitudes de licencia \
                         que se cancelaron al darla de baja no se restauran."
                    </p>
                </div>
                {failed}
                <ActionForm action=action>
                    <input type="hidden" name="id" value=id.to_string()/>
                    <div class="flex gap-3">
                        <button
                            type="button"
                            on:click=back
                            class="rounded-lg border border-slate-300 px-4 py-2 text-sm font-medium"
                        >
                            "Volver"
                        </button>
                        <button
                            type="submit"
                            disabled=move || action.pending().get()
                            class="rounded-lg bg-blue-600 px-4 py-2 text-sm font-semibold text-white hover:bg-blue-700 disabled:opacity-50"
                        >
                            "Sí, reactivar"
                        </button>
                    </div>
                </ActionForm>
            </div>
        }
        .into_any()
    }
}

/// Self-service view of the signed-in collaborator's own record, and the
/// password of their account ([`PasswordCard`], which needs no legajo).
#[component]
pub fn MiLegajoPage() -> impl IntoView {
    view! {
        <div class="max-w-2xl mx-auto">
            <h1 class="text-2xl font-bold">"Mi legajo"</h1>
            <p class="mt-1 mb-4 text-sm text-slate-500">
                "Tus datos registrados. Para corregir algo, escribile a Recursos Humanos."
            </p>
            <Await future=my_employee() let:employee>
                {match employee.clone() {
                    Ok(None) => view! {
                        <p class="rounded-lg bg-amber-50 text-amber-700 px-4 py-3 text-sm">
                            "Tu usuario todavía no tiene un legajo asociado."
                        </p>
                    }
                    .into_any(),
                    Err(err) => view! {
                        <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                            {refusal_text(&err)}
                        </p>
                    }
                    .into_any(),
                    Ok(Some(e)) => view! {
                        <div class="rounded-xl border border-slate-200 bg-white divide-y divide-slate-100">
                            <div class="px-5 py-4 flex items-center justify-between">
                                <div>
                                    <div class="text-lg font-semibold">
                                        {e.first_name.clone()} " " {e.last_name.clone()}
                                    </div>
                                    <div class="text-sm text-slate-500">{e.position.clone()}</div>
                                </div>
                                <span class="rounded-full bg-green-100 text-green-700 px-3 py-1 text-xs font-medium">
                                    {if e.status == "active" { "Activo" } else { "Inactivo" }}
                                </span>
                            </div>
                            <dl class="px-5 py-2 text-sm grid grid-cols-[auto_1fr] gap-x-6 gap-y-2">
                                <dt class="text-slate-500">"Email"</dt>
                                <dd>{e.email.clone()}</dd>
                                <dt class="text-slate-500">"Área"</dt>
                                <dd>{e.department.clone().unwrap_or_else(|| "—".into())}</dd>
                                <dt class="text-slate-500">"Manager"</dt>
                                <dd>{e.manager_name.clone().unwrap_or_else(|| "—".into())}</dd>
                                <dt class="text-slate-500">"Sede"</dt>
                                <dd>{e.location.clone().unwrap_or_else(|| "—".into())}</dd>
                                <dt class="text-slate-500">"Teléfono"</dt>
                                <dd>{e.phone.clone().unwrap_or_else(|| "—".into())}</dd>
                                <dt class="text-slate-500">"Fecha de ingreso"</dt>
                                <dd>{e.hire_date.format("%d/%m/%Y").to_string()}</dd>
                            </dl>
                        </div>
                    }
                    .into_any(),
                }}
            </Await>
            <PasswordCard/>
        </div>
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
#[path = "employees_t4_form_probe.rs"]
mod t4_form_probe;

#[cfg(all(test, feature = "ssr"))]
pub(crate) mod users_tests;

#[cfg(all(test, feature = "ssr"))]
mod users_page_tests;

#[cfg(all(test, feature = "ssr"))]
mod access_page_tests;

#[cfg(all(test, feature = "ssr"))]
mod new_user_tests;

#[cfg(all(test, feature = "ssr"))]
mod profile_tests;

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ssr;
    use super::{EmployeeInput, ReactivateEmployee, ReactivateLegajo};
    use crate::auth::{AuthUser, Role};
    use crate::tenant::DEMO_ORG_ID;
    use crate::test_support::{attr, nesting_violations, open_tags};
    use chrono::Days;
    use leptos::prelude::*;
    use leptos::server_fn::ServerFn;
    use uuid::Uuid;

    /// A second tenant ("org B") with its own department, admin user and
    /// employee, for the isolation tests. Org A is the demo organization.
    struct OrgB {
        tenant_id: Uuid,
        department_id: Uuid,
        employee_id: Uuid,
    }

    async fn create_org_b(pool: &sqlx::PgPool) -> OrgB {
        let (tenant_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let (department_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas B') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let (employee_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, department_id, hire_date) \
             VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.dev', 'Vendedor', $2, '2023-01-02') \
             RETURNING id",
        )
        .bind(tenant_id)
        .bind(department_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        sqlx::query(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, 'admin@orgb.dev', $2, 'admin', $3)",
        )
        .bind(tenant_id)
        .bind(&hash)
        .bind(employee_id)
        .execute(pool)
        .await
        .unwrap();
        OrgB {
            tenant_id,
            department_id,
            employee_id,
        }
    }

    /// The full stored row as JSON text, to prove a row is byte-unchanged.
    async fn row_snapshot(pool: &sqlx::PgPool, id: Uuid) -> String {
        let (json,): (String,) =
            sqlx::query_as("SELECT row_to_json(e)::text FROM employees e WHERE e.id = $1")
                .bind(id)
                .fetch_one(pool)
                .await
                .unwrap();
        json
    }

    async fn employee_count(pool: &sqlx::PgPool) -> i64 {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM employees")
            .fetch_one(pool)
            .await
            .unwrap();
        count
    }

    fn err_text<T: std::fmt::Debug>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
        result.unwrap_err().to_string()
    }

    fn demo_admin(employee_id: Option<Uuid>) -> AuthUser {
        AuthUser {
            id: Uuid::new_v4(),
            tenant_id: DEMO_ORG_ID,
            email: "admin@nexo.dev".into(),
            role: Role::Admin,
            employee_id,
            employee_full_name: None,
        }
    }

    fn sample_input(email: &str, manager_id: Option<String>) -> EmployeeInput {
        EmployeeInput {
            first_name: "Ana".into(),
            last_name: "Ríos".into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: None,
            manager_id,
            location: Some("Quito".into()),
            phone: None,
            hire_date: "2024-03-01".into(),
            birth_date: None,
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_and_fetch_employee(pool: sqlx::PgPool) {
        let id = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("ana@nexo.dev", None),
        )
        .await
        .unwrap();
        let employee = ssr::get_in_tenant(&pool, DEMO_ORG_ID, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(employee.first_name, "Ana");
        assert_eq!(employee.email, "ana@nexo.dev");
        assert_eq!(employee.status, "active");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rejects_invalid_input(pool: sqlx::PgPool) {
        let bad = EmployeeInput {
            first_name: "  ".into(),
            ..sample_input("x@nexo.dev", None)
        };
        assert!(ssr::save(&pool, DEMO_ORG_ID, None, &bad).await.is_err());

        let bad_date = EmployeeInput {
            hire_date: "01-02-2024".into(),
            ..sample_input("y@nexo.dev", None)
        };
        assert!(ssr::save(&pool, DEMO_ORG_ID, None, &bad_date)
            .await
            .is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rejects_duplicate_email(pool: sqlx::PgPool) {
        ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("dup@nexo.dev", None),
        )
        .await
        .unwrap();
        assert!(ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("dup@nexo.dev", None)
        )
        .await
        .is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn update_requires_no_manager_cycle(pool: sqlx::PgPool) {
        // a -> b  (a manages b)
        let a = ssr::save(&pool, DEMO_ORG_ID, None, &sample_input("a@nexo.dev", None))
            .await
            .unwrap();
        let b = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("b@nexo.dev", Some(a.to_string())),
        )
        .await
        .unwrap();

        // Setting a's manager to b closes a cycle: must be rejected.
        let result = ssr::save(
            &pool,
            DEMO_ORG_ID,
            Some(a),
            &sample_input("a@nexo.dev", Some(b.to_string())),
        )
        .await;
        assert!(result.is_err());

        // A valid manager chain still works.
        ssr::save(
            &pool,
            DEMO_ORG_ID,
            Some(b),
            &sample_input("b@nexo.dev", Some(a.to_string())),
        )
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deactivate_is_soft(pool: sqlx::PgPool) {
        let id = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("soft@nexo.dev", None),
        )
        .await
        .unwrap();
        ssr::set_status(&pool, DEMO_ORG_ID, id, "inactive")
            .await
            .unwrap();
        let employee = ssr::get_in_tenant(&pool, DEMO_ORG_ID, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(employee.status, "inactive");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn tenant_reads_never_include_other_tenant(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (dept_a,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas A') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        let a = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &EmployeeInput {
                department_id: Some(dept_a.to_string()),
                ..sample_input("ana@nexo.dev", None)
            },
        )
        .await
        .unwrap();

        // Employee list (also the form's manager catalog).
        let ids: Vec<Uuid> = ssr::list(&pool, DEMO_ORG_ID)
            .await
            .unwrap()
            .iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, vec![a]);

        // Department catalog.
        let departments: Vec<Uuid> = ssr::list_departments_in_tenant(&pool, DEMO_ORG_ID)
            .await
            .unwrap()
            .iter()
            .map(|d| d.id)
            .collect();
        assert!(departments.contains(&dept_a));
        assert!(!departments.contains(&b.department_id));

        // Single-record reads: B's employee is invisible from A.
        assert!(ssr::get_in_tenant(&pool, DEMO_ORG_ID, b.employee_id)
            .await
            .unwrap()
            .is_none());
        // Own legajo: an A user pointing at B's employee resolves to nothing,
        // an A user pointing at A's employee still sees it.
        assert!(ssr::my_record(&pool, &demo_admin(Some(b.employee_id)))
            .await
            .unwrap()
            .is_none());
        let own = ssr::my_record(&pool, &demo_admin(Some(a)))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(own.id, a);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn update_of_other_tenant_or_missing_employee_is_rejected(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let before = row_snapshot(&pool, b.employee_id).await;
        let unknown = Uuid::new_v4();

        // B's id is rejected exactly like a nonexistent one, nothing is
        // written; reusing B's own email reveals nothing either.
        for email in ["hijack@nexo.dev", "bruno@orgb.dev"] {
            let input = EmployeeInput {
                first_name: "Hijack".into(),
                ..sample_input(email, None)
            };
            let foreign =
                err_text(ssr::save(&pool, DEMO_ORG_ID, Some(b.employee_id), &input).await);
            let missing = err_text(ssr::save(&pool, DEMO_ORG_ID, Some(unknown), &input).await);
            assert_eq!(foreign, missing, "{email}");
            assert!(foreign.contains("El legajo no existe."), "{foreign}");
            assert_eq!(row_snapshot(&pool, b.employee_id).await, before);
        }
        assert_eq!(employee_count(&pool).await, 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn other_tenant_department_or_manager_is_rejected(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let unknown = Uuid::new_v4().to_string();
        let b_department = b.department_id.to_string();
        let b_employee = b.employee_id.to_string();

        // Create path: B's department behaves exactly like a nonexistent one.
        let foreign = err_text(
            ssr::save(
                &pool,
                DEMO_ORG_ID,
                None,
                &EmployeeInput {
                    department_id: Some(b_department.clone()),
                    ..sample_input("d1@nexo.dev", None)
                },
            )
            .await,
        );
        let missing = err_text(
            ssr::save(
                &pool,
                DEMO_ORG_ID,
                None,
                &EmployeeInput {
                    department_id: Some(unknown.clone()),
                    ..sample_input("d2@nexo.dev", None)
                },
            )
            .await,
        );
        assert_eq!(foreign, missing);
        assert!(foreign.contains("El área seleccionada no existe."));

        // Create path: B's employee as manager, same as a nonexistent one.
        let foreign = err_text(
            ssr::save(
                &pool,
                DEMO_ORG_ID,
                None,
                &sample_input("m1@nexo.dev", Some(b_employee.clone())),
            )
            .await,
        );
        let missing = err_text(
            ssr::save(
                &pool,
                DEMO_ORG_ID,
                None,
                &sample_input("m2@nexo.dev", Some(unknown.clone())),
            )
            .await,
        );
        assert_eq!(foreign, missing);
        assert!(foreign.contains("El manager seleccionado no existe."));
        assert_eq!(employee_count(&pool).await, 1, "no row inserted");

        // Update path: an A employee cannot be moved under B's catalogs.
        let a = ssr::save(&pool, DEMO_ORG_ID, None, &sample_input("a@nexo.dev", None))
            .await
            .unwrap();
        let before = row_snapshot(&pool, a).await;
        let result = ssr::save(
            &pool,
            DEMO_ORG_ID,
            Some(a),
            &EmployeeInput {
                department_id: Some(b_department),
                ..sample_input("a@nexo.dev", Some(b_employee))
            },
        )
        .await;
        assert!(result.is_err());
        assert_eq!(row_snapshot(&pool, a).await, before);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn other_tenant_email_gets_the_generic_duplicate_error(pool: sqlx::PgPool) {
        create_org_b(&pool).await;
        ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("dup@nexo.dev", None),
        )
        .await
        .unwrap();

        let in_tenant = err_text(
            ssr::save(
                &pool,
                DEMO_ORG_ID,
                None,
                &sample_input("dup@nexo.dev", None),
            )
            .await,
        );
        let cross_tenant = err_text(
            ssr::save(
                &pool,
                DEMO_ORG_ID,
                None,
                &sample_input("bruno@orgb.dev", None),
            )
            .await,
        );
        assert_eq!(in_tenant, cross_tenant);
        assert!(in_tenant.contains("Ya existe un legajo con ese email."));
        assert_eq!(employee_count(&pool).await, 2, "no row inserted");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deactivate_of_other_tenant_or_missing_employee_is_rejected(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let before = row_snapshot(&pool, b.employee_id).await;

        // Same error as a nonexistent id, and B's row stays active.
        let foreign =
            err_text(ssr::set_status(&pool, DEMO_ORG_ID, b.employee_id, "inactive").await);
        let missing =
            err_text(ssr::set_status(&pool, DEMO_ORG_ID, Uuid::new_v4(), "inactive").await);
        assert_eq!(foreign, missing);
        assert!(foreign.contains("El legajo no existe."), "{foreign}");
        assert_eq!(row_snapshot(&pool, b.employee_id).await, before);
        assert!(before.contains(r#""status":"active""#), "{before}");
    }

    // -- The legajo form opens with the person's data -----------------------

    fn day(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// A department "Operaciones", a manager and a legajo with every field
    /// set under that manager; returns `(department, manager, person)`.
    async fn full_legajo(pool: &sqlx::PgPool) -> (Uuid, Uuid, Uuid) {
        let (department,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Operaciones') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(pool)
        .await
        .unwrap();
        let manager = ssr::save(
            pool,
            DEMO_ORG_ID,
            None,
            &sample_input("lidia@nexo.dev", None),
        )
        .await
        .unwrap();
        let input = EmployeeInput {
            first_name: "Rita".into(),
            last_name: "Ríos Paz".into(),
            email: "rita@nexo.dev".into(),
            position: "Analista Sr".into(),
            department_id: Some(department.to_string()),
            manager_id: Some(manager.to_string()),
            location: Some("Córdoba".into()),
            phone: Some("+54 351 555 0101".into()),
            hire_date: "2019-04-15".into(),
            birth_date: Some("1990-07-20".into()),
        };
        let person = ssr::save(pool, DEMO_ORG_ID, None, &input).await.unwrap();
        (department, manager, person)
    }

    fn user_of(tenant_id: Uuid, role: Role) -> AuthUser {
        AuthUser {
            tenant_id,
            role,
            ..demo_admin(None)
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_form_data_is_the_legajo_for_its_tenants_admin_only(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let (department, manager, person) = full_legajo(&pool).await;
        let today = day(2026, 12, 7);
        let admin = demo_admin(None);

        let data = ssr::form_data(&pool, &admin, Some(person), today)
            .await
            .unwrap();
        let e = data.employee.unwrap();
        assert_eq!(e.id, person);
        assert_eq!(
            (
                e.first_name.as_str(),
                e.last_name.as_str(),
                e.email.as_str()
            ),
            ("Rita", "Ríos Paz", "rita@nexo.dev")
        );
        assert_eq!(e.position, "Analista Sr");
        assert_eq!(
            (e.department_id, e.manager_id),
            (Some(department), Some(manager))
        );
        assert_eq!(e.location.as_deref(), Some("Córdoba"));
        assert_eq!(e.phone.as_deref(), Some("+54 351 555 0101"));
        assert_eq!(
            (e.hire_date, e.birth_date),
            (day(2019, 4, 15), Some(day(1990, 7, 20)))
        );
        assert_eq!(data.today, today);
        // The selects' catalogs: this tenant's only.
        let departments: Vec<Uuid> = data.departments.iter().map(|d| d.id).collect();
        assert!(departments.contains(&department), "{departments:?}");
        assert!(!departments.contains(&b.department_id));
        let managers: Vec<Uuid> = data.managers.iter().map(|m| m.id).collect();
        assert!(managers.contains(&manager), "{managers:?}");
        assert!(!managers.contains(&b.employee_id));

        // A new legajo: no person, the same catalogs.
        let blank = ssr::form_data(&pool, &admin, None, today).await.unwrap();
        assert!(blank.employee.is_none());
        assert_eq!(blank.departments.len(), data.departments.len());

        // Another tenant's admin: the error of an unknown id, for both.
        let other = user_of(b.tenant_id, Role::Admin);
        let foreign = err_text(ssr::form_data(&pool, &other, Some(person), today).await);
        let missing = err_text(ssr::form_data(&pool, &admin, Some(Uuid::new_v4()), today).await);
        assert_eq!(foreign, missing);
        assert!(foreign.contains("El legajo no existe."), "{foreign}");
        // Not an admin: no data at all.
        for role in [Role::Employee, Role::Leader] {
            let viewer = user_of(DEMO_ORG_ID, role);
            for id in [Some(person), None] {
                let denied = err_text(ssr::form_data(&pool, &viewer, id, today).await);
                assert!(
                    denied.contains("No tenés permisos para esta acción."),
                    "{denied}"
                );
            }
        }
    }

    /// The profile's "Trabajo" form, rendered with `data` as it arrived:
    /// its selects and the days brought from before to change, every other
    /// field of the legajo as stored (T10d moved the legajo form into the
    /// profile's cards; the rules pinned here stay).
    fn render_form(data: super::EmployeeFormData) -> String {
        render_card(super::LegajoCard::Work, data)
    }

    /// The profile's form of `card`, rendered with `data` (of a legajo).
    fn render_card(card: super::LegajoCard, data: super::EmployeeFormData) -> String {
        use leptos::prelude::*;
        let employee = data.employee.clone().expect("the data of a legajo");
        Owner::new().with(move || {
            view! {
                <super::LegajoForm
                    card
                    employee
                    data
                    on_saved=Callback::new(|()| ())
                    on_cancel=Callback::new(|()| ())
                />
            }
            .into_view()
            .to_html()
        })
    }

    /// The `value` of the `<input>` named `name`.
    fn input_value(html: &str, name: &str) -> String {
        let tags = open_tags(html, &format!(r#"name="{name}""#));
        assert_eq!(tags.len(), 1, "{name}: {html}");
        assert!(tags[0].starts_with("<input"), "{}", tags[0]);
        attr(tags[0], "value").unwrap_or_default().to_string()
    }

    /// The value the `<select>` named `name` submits: its option marked
    /// `selected`, else its first one (as a browser does).
    /// A field the card does not change goes as stored, hidden.
    fn selected(html: &str, name: &str) -> String {
        let named = format!(r#"name="{name}""#);
        let Some(tag) = open_tags(html, &named)
            .into_iter()
            .find(|tag| tag.starts_with("<select"))
        else {
            return input_value(html, name);
        };
        let start = html.find(tag).unwrap();
        let block = &html[start..start + html[start..].find("</select>").unwrap()];
        let options = open_tags(block, "<option");
        let marked: Vec<&&str> = options
            .iter()
            .filter(|tag| tag.contains(" selected"))
            .collect();
        assert!(marked.len() <= 1, "{block}");
        let chosen = marked.first().map_or(options[0], |tag| **tag);
        attr(chosen, "value").unwrap().to_string()
    }

    /// What submitting the form untouched sends, as the server fn reads it
    /// (the position and the sede go apart: [`chosen_position`],
    /// [`chosen_location`]).
    fn submitted(html: &str) -> (String, EmployeeInput) {
        let text = |name: &str| input_value(html, &format!("input[{name}]"));
        assert!(!html.contains(r#"name="input[position]""#), "{html}");
        assert!(!html.contains(r#"name="input[location]""#), "{html}");
        let input = EmployeeInput {
            first_name: text("first_name"),
            last_name: text("last_name"),
            email: text("email"),
            position: String::new(),
            department_id: Some(selected(html, "input[department_id]")),
            manager_id: Some(selected(html, "input[manager_id]")),
            location: None,
            phone: Some(text("phone")),
            hire_date: text("hire_date"),
            birth_date: Some(text("birth_date")),
        };
        (input_value(html, "id"), input)
    }

    /// The position the form sends untouched ([`super::POSITION_FIELD`]).
    fn chosen_position(html: &str) -> String {
        selected(html, super::POSITION_FIELD)
    }

    /// The sede the form sends untouched ([`super::LOCATION_FIELD`]).
    fn chosen_location(html: &str) -> String {
        selected(html, super::LOCATION_FIELD)
    }

    /// Saves what the form `html` of legajo `id` sends untouched.
    async fn save_untouched(pool: &sqlx::PgPool, id: Uuid, html: &str) {
        let (_, sent) = submitted(html);
        let opening = input_value(html, super::OPENING_FIELD);
        ssr::save_legajo(
            pool,
            DEMO_ORG_ID,
            Some(id),
            &sent,
            Some(&opening),
            ssr::Chosen {
                position_id: Some(&chosen_position(html)),
                location_id: Some(&chosen_location(html)),
            },
        )
        .await
        .unwrap();
    }

    /// The id of position `name` of the demo company.
    async fn position_named(pool: &sqlx::PgPool, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM positions WHERE tenant_id = $1 AND name = $2")
            .bind(DEMO_ORG_ID)
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_edit_form_shows_the_legajo_and_an_untouched_save_changes_nothing(
        pool: sqlx::PgPool,
    ) {
        let (department, manager, person) = full_legajo(&pool).await;
        // The manager's own legajo has no área, manager or birth date.
        for id in [person, manager] {
            let data = ssr::form_data(&pool, &demo_admin(None), Some(id), day(2026, 12, 7))
                .await
                .unwrap();
            let html = render_form(data.clone());
            assert!(html.contains(">Editar trabajo</h3>"), "{html}");
            // The other card sends the same legajo, and saving it
            // untouched changes nothing either.
            let basic = render_card(super::LegajoCard::Basic, data);
            assert!(basic.contains(">Editar información básica</h3>"), "{basic}");
            assert_eq!(submitted(&basic), submitted(&html));
            assert_eq!(chosen_position(&basic), chosen_position(&html));
            assert_eq!(chosen_location(&basic), chosen_location(&html));
            assert_eq!(
                input_value(&basic, super::OPENING_FIELD),
                input_value(&html, super::OPENING_FIELD)
            );
            let (sent_id, input) = submitted(&html);
            assert_eq!(sent_id, id.to_string());
            if id == person {
                assert_eq!(
                    [&input.first_name, &input.last_name, &input.email],
                    ["Rita", "Ríos Paz", "rita@nexo.dev"]
                );
                // The position of the catalogue, chosen in its select.
                let analista_sr = position_named(&pool, "Analista Sr").await;
                assert_eq!(chosen_position(&html), analista_sr.to_string());
                assert!(html.contains(">Analista Sr</option>"), "{html}");
                assert_eq!(input.department_id, Some(department.to_string()));
                assert_eq!(input.manager_id, Some(manager.to_string()));
                // Its sede too.
                let cordoba: Uuid = sqlx::query_scalar(
                    "SELECT id FROM locations WHERE tenant_id = $1 AND name = 'Córdoba'",
                )
                .bind(DEMO_ORG_ID)
                .fetch_one(&pool)
                .await
                .unwrap();
                assert_eq!(chosen_location(&html), cordoba.to_string());
                assert!(html.contains(">Córdoba</option>"), "{html}");
                assert!(html.contains(">Sin sede</option>"), "{html}");
                assert_eq!(input.phone.as_deref(), Some("+54 351 555 0101"));
                assert_eq!(input.hire_date, "2019-04-15");
                assert_eq!(input.birth_date.as_deref(), Some("1990-07-20"));
            } else {
                assert_eq!(
                    (input.first_name.as_str(), input.email.as_str()),
                    ("Ana", "lidia@nexo.dev")
                );
                assert_eq!(
                    (input.department_id.as_deref(), input.manager_id.as_deref()),
                    (Some(""), Some(""))
                );
                assert_eq!(
                    (input.hire_date.as_str(), input.birth_date.as_deref()),
                    ("2024-03-01", Some(""))
                );
            }
            // Saving it untouched leaves the stored row byte-identical.
            let before = row_snapshot(&pool, id).await;
            save_untouched(&pool, id, &html).await;
            assert_eq!(row_snapshot(&pool, id).await, before, "{id}");
        }
    }

    async fn opening_of(pool: &sqlx::PgPool, id: Uuid) -> i32 {
        sqlx::query_scalar("SELECT opening_leave_days FROM employees WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_opening_balance_is_checked_saved_and_kept_by_the_form(pool: sqlx::PgPool) {
        let admin = demo_admin(None);
        let today = day(2026, 12, 7);
        let new = |email: &'static str, opening: Option<&'static str>| {
            let pool = pool.clone();
            async move {
                let input = sample_input(email, None);
                ssr::save_with_opening(&pool, DEMO_ORG_ID, None, &input, opening).await
            }
        };
        // Created without it: 0; with it: what was sent.
        let plain = new("plain@nexo.dev", None).await.unwrap();
        assert_eq!(opening_of(&pool, plain).await, 0);
        let ana = new("ana@nexo.dev", Some(" 8 ")).await.unwrap();
        assert_eq!(opening_of(&pool, ana).await, 8);

        // Out of range or not a whole number: refused, nothing written.
        let count = employee_count(&pool).await;
        let before = row_snapshot(&pool, ana).await;
        let input = sample_input("ana@nexo.dev", None);
        for bad in ["-1", "366", "abc", "", "  ", "2.5", "+8", "1e2"] {
            let created = err_text(new("bad@nexo.dev", Some(bad)).await);
            assert!(created.contains(super::OPENING_INVALID), "{bad}: {created}");
            let updated = ssr::save_with_opening(&pool, DEMO_ORG_ID, Some(ana), &input, Some(bad));
            let updated = err_text(updated.await);
            assert!(updated.contains(super::OPENING_INVALID), "{bad}: {updated}");
        }
        assert_eq!(employee_count(&pool).await, count);
        assert_eq!(row_snapshot(&pool, ana).await, before);
        for edge in ["0", "365"] {
            ssr::save_with_opening(
                &pool,
                DEMO_ORG_ID,
                Some(plain),
                &input_for(&pool, plain).await,
                Some(edge),
            )
            .await
            .unwrap();
            assert_eq!(opening_of(&pool, plain).await.to_string(), edge);
        }

        // The edit form shows it with its help; an untouched save keeps
        // the row, and a save that does not send it (any other caller)
        // keeps it too.
        let data = ssr::form_data(&pool, &admin, Some(ana), today)
            .await
            .unwrap();
        assert_eq!(data.opening_leave_days, 8);
        let html = render_form(data);
        assert_eq!(input_value(&html, super::OPENING_FIELD), "8");
        assert!(html.contains("Días de vacaciones pendientes de períodos anteriores"));
        assert!(html.contains(
            "Los que la persona ya traía sin tomar cuando la empresa empezó a usar Nexo. \
             Se suman a su saldo."
        ));
        let (_, sent) = submitted(&html);
        save_untouched(&pool, ana, &html).await;
        assert_eq!(row_snapshot(&pool, ana).await, before);
        // Any other caller names the position and the sede (and sends no
        // opening).
        let named = EmployeeInput {
            position: "Analista".into(),
            location: Some("Quito".into()),
            ..sent.clone()
        };
        ssr::save(&pool, DEMO_ORG_ID, Some(ana), &named)
            .await
            .unwrap();
        assert_eq!(row_snapshot(&pool, ana).await, before);
        // A change lands.
        ssr::save_with_opening(&pool, DEMO_ORG_ID, Some(ana), &sent, Some("12"))
            .await
            .unwrap();
        assert_eq!(opening_of(&pool, ana).await, 12);
    }

    #[test]
    fn the_opening_balance_is_plain_digits_from_0_to_365() {
        assert_eq!(super::parse_opening(None), Ok(None));
        for (raw, days) in [("0", 0), ("365", 365), (" 7 ", 7), ("08", 8)] {
            assert_eq!(super::parse_opening(Some(raw)), Ok(Some(days)), "{raw:?}");
        }
        for bad in [
            "",
            "  ",
            "-1",
            "366",
            "+8",
            "2.5",
            "abc",
            "1e2",
            "٣",
            "99999999999",
        ] {
            assert_eq!(
                super::parse_opening(Some(bad)),
                Err(super::OPENING_INVALID.to_owned()),
                "{bad:?}"
            );
        }
    }

    /// What the form of `id` submits untouched.
    async fn input_for(pool: &sqlx::PgPool, id: Uuid) -> EmployeeInput {
        let data = ssr::form_data(pool, &demo_admin(None), Some(id), day(2026, 12, 7))
            .await
            .unwrap();
        submitted(&render_form(data)).1
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_field_of_the_legajo_is_in_one_card_and_hidden_in_the_other(pool: sqlx::PgPool) {
        use super::{LegajoCard, LegajoField};
        let names: Vec<&str> = LegajoField::ALL.iter().map(|field| field.name()).collect();
        assert_eq!(
            names,
            [
                "input[first_name]",
                "input[last_name]",
                "input[birth_date]",
                "input[hire_date]",
                "input[email]",
                "input[phone]",
                super::POSITION_FIELD,
                "input[department_id]",
                "input[manager_id]",
                super::LOCATION_FIELD,
                super::OPENING_FIELD,
            ]
        );
        let (_, _, person) = full_legajo(&pool).await;
        let data = ssr::form_data(&pool, &demo_admin(None), Some(person), day(2026, 12, 7))
            .await
            .unwrap();
        for card in [LegajoCard::Basic, LegajoCard::Work] {
            let html = render_card(card, data.clone());
            for field in LegajoField::ALL {
                let tags = open_tags(&html, &format!(r#"name="{}""#, field.name()));
                assert_eq!(tags.len(), 1, "{card:?}: {}: {html}", field.name());
                let hidden = tags[0].contains(r#"type="hidden""#);
                assert_eq!(hidden, field.card() != card, "{card:?}: {}", field.name());
            }
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_stored_manager_without_a_name_is_the_current_direct_manager(pool: sqlx::PgPool) {
        let (_, manager, person) = full_legajo(&pool).await;
        let mut data = ssr::form_data(&pool, &demo_admin(None), Some(person), day(2026, 12, 7))
            .await
            .unwrap();
        data.managers.clear();
        if let Some(employee) = data.employee.as_mut() {
            employee.manager_name = None;
        }
        let html = render_form(data);
        assert_eq!(selected(&html, "input[manager_id]"), manager.to_string());
        assert!(html.contains(">Jefe directo actual</option>"), "{html}");
        assert!(!html.contains("Manager"), "{html}");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_stored_manager_and_area_stay_options_even_inactive(pool: sqlx::PgPool) {
        let (department, manager, person) = full_legajo(&pool).await;
        ssr::set_status(&pool, DEMO_ORG_ID, manager, "inactive")
            .await
            .unwrap();
        let data = ssr::form_data(&pool, &demo_admin(None), Some(person), day(2026, 12, 7))
            .await
            .unwrap();
        let html = render_form(data.clone());
        assert_eq!(selected(&html, "input[manager_id]"), manager.to_string());
        assert!(html.contains(">Ana Ríos (inactivo)</option>"), "{html}");
        let before = row_snapshot(&pool, person).await;
        save_untouched(&pool, person, &html).await;
        assert_eq!(row_snapshot(&pool, person).await, before);

        // Even when the catalogs lack them, the stored ones are offered
        // (by their stored names) and stay selected.
        let bare = super::EmployeeFormData {
            departments: Vec::new(),
            managers: Vec::new(),
            ..data
        };
        let html = render_form(bare);
        assert_eq!(selected(&html, "input[manager_id]"), manager.to_string());
        assert_eq!(
            selected(&html, "input[department_id]"),
            department.to_string()
        );
        assert!(html.contains(">Ana Ríos</option>"), "{html}");
        assert!(html.contains(">Operaciones</option>"), "{html}");
    }

    /// A user of the demo company linked to `person`, with one open session.
    async fn account(pool: &sqlx::PgPool, person: Uuid) -> Uuid {
        let (user,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, 'rita@nexo.dev', 'x', 'employee', $2) RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(person)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, expires_at) \
             VALUES (decode(repeat('ab', 32), 'hex'), $1, now() + interval '1 day')",
        )
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
        user
    }

    async fn status_of(pool: &sqlx::PgPool, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM employees WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// The admin acting on the legajos: a stored account, because the
    /// cancellation it causes records who did it.
    async fn admin_account(pool: &sqlx::PgPool) -> AuthUser {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role) \
             VALUES ($1, 'admin@nexo.dev', 'x', 'admin') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            ..demo_admin(None)
        }
    }

    async fn sessions_of(pool: &sqlx::PgPool, user: Uuid) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = $1")
            .bind(user)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// A future approved request of `person`; its id.
    async fn future_request(pool: &sqlx::PgPool, person: Uuid, today: chrono::NaiveDate) -> Uuid {
        let (from, to) = (today + Days::new(60), today + Days::new(62));
        sqlx::query_scalar(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             SELECT $1, $2, id, $3, $4, 'approved' FROM leave_types \
             WHERE tenant_id = $1 AND code = 'vacaciones' RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(person)
        .bind(from)
        .bind(to)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn status_of_request(pool: &sqlx::PgPool, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
            .bind(id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn reactivation_gives_access_back_and_restores_nothing(pool: sqlx::PgPool) {
        let (_, _, person) = full_legajo(&pool).await;
        let user = account(&pool, person).await;
        let admin = admin_account(&pool).await;
        let today = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
            .await
            .unwrap();
        let leave = future_request(&pool, person, today).await;

        // The deactivation cancels the future leave and ends the sessions.
        let cancelled = ssr::deactivate(&pool, &admin, person, today).await.unwrap();
        assert_eq!(cancelled, 1);
        assert_eq!(status_of(&pool, person).await, "inactive");
        assert_eq!(status_of_request(&pool, leave).await, "cancelled");
        assert_eq!(sessions_of(&pool, user).await, 0);

        // Reactivating gives the access back: the person can sign in again.
        ssr::reactivate(&pool, &admin, person).await.unwrap();
        assert_eq!(status_of(&pool, person).await, "active");
        // Nothing else comes back: the cancelled leave stays cancelled and
        // the sessions stay gone.
        assert_eq!(status_of_request(&pool, leave).await, "cancelled");
        assert_eq!(sessions_of(&pool, user).await, 0);

        // Already active: a no-op that writes nothing.
        let before = row_snapshot(&pool, person).await;
        ssr::reactivate(&pool, &admin, person).await.unwrap();
        assert_eq!(row_snapshot(&pool, person).await, before);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn reactivation_is_the_tenants_admins_and_nothing_else(pool: sqlx::PgPool) {
        let b = create_org_b(&pool).await;
        let admin = demo_admin(None);
        // A legajo of another company, deactivated in its own tenant, is
        // not found for this tenant's admin.
        sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
            .bind(b.employee_id)
            .execute(&pool)
            .await
            .unwrap();
        let before = row_snapshot(&pool, b.employee_id).await;
        let foreign = err_text(ssr::reactivate(&pool, &admin, b.employee_id).await);
        let missing = err_text(ssr::reactivate(&pool, &admin, Uuid::new_v4()).await);
        assert_eq!(foreign, missing);
        assert!(foreign.contains("El legajo no existe."), "{foreign}");
        assert_eq!(row_snapshot(&pool, b.employee_id).await, before);

        // Employees and leaders cannot reactivate anything.
        let (_, _, person) = full_legajo(&pool).await;
        sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
            .bind(person)
            .execute(&pool)
            .await
            .unwrap();
        for role in [Role::Employee, Role::Leader] {
            let viewer = AuthUser {
                role,
                ..demo_admin(None)
            };
            let denied = err_text(ssr::reactivate(&pool, &viewer, person).await);
            assert!(
                denied.contains("No tenés permisos para esta acción."),
                "{denied}"
            );
        }
        assert_eq!(status_of(&pool, person).await, "inactive");
    }

    /// The reactivation block, rendered with its confirmation `open`.
    fn render_reactivation(id: Uuid, open: bool) -> String {
        Owner::new().with(move || {
            let confirm = RwSignal::new(open);
            let action = ServerAction::<ReactivateEmployee>::new();
            view! { <ReactivateLegajo id action confirm/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn the_reactivation_confirmation_says_what_comes_back_and_what_does_not() {
        let id = Uuid::new_v4();
        // Closed: only the button that asks.
        let html = render_reactivation(id, false);
        assert!(html.contains("Reactivar usuario</button>"), "{html}");
        assert!(!html.contains("¿Reactivar este legajo?"), "{html}");
        assert!(!html.contains("Sí, reactivar"), "{html}");

        // Open: the question, what comes back, and both ways out.
        let html = render_reactivation(id, true);
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert!(html.contains(">¿Reactivar este legajo?</p>"), "{html}");
        assert!(
            html.contains(
                "La persona vuelve a poder iniciar sesión. Las solicitudes de licencia que se \
                 cancelaron al darla de baja no se restauran."
            ),
            "{html}"
        );
        assert!(html.contains(">Volver</button>"), "{html}");
        assert!(html.contains(">Sí, reactivar</button>"), "{html}");
        // Its own form, posting the legajo's id to the reactivation.
        let forms = open_tags(&html, "<form")
            .iter()
            .filter(|tag| attr(tag, "action") == Some(ReactivateEmployee::PATH))
            .count();
        assert_eq!(forms, 1, "{html}");
        let hidden = open_tags(&html, r#"name="id""#)[0];
        assert_eq!(attr(hidden, "value"), Some(id.to_string().as_str()));
    }

    /// A legajo its own rules refuse is refused before the database is
    /// needed (the pool here is closed), with the same messages in the same
    /// order: the opening balance, then the names.
    #[sqlx::test(migrations = "./migrations")]
    async fn a_legajo_its_rules_refuse_needs_no_database(pool: sqlx::PgPool) {
        pool.close().await;
        let blank = EmployeeInput {
            first_name: " ".into(),
            last_name: "Paz".into(),
            email: "eva@nexo.test".into(),
            hire_date: "2026-01-01".into(),
            ..EmployeeInput::default()
        };
        for (opening, message) in [
            (None, "Nombre y apellido son obligatorios."),
            (Some("x"), super::OPENING_INVALID),
        ] {
            let refused = ssr::save_with_opening(&pool, DEMO_ORG_ID, None, &blank, opening)
                .await
                .unwrap_err()
                .to_string();
            assert!(refused.contains(message), "{refused}");
        }
    }
}

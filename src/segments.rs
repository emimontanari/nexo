//! Segmentación: the axes a company groups its people by and their values
//! (T3 of `odd/tasks/segmentacion.md`, issue #101; S1, S3, S4 and S8).
//!
//! **Axes.** Área, Puesto and Sede are of the system: they stay in their
//! own catalogues (`departments`, `positions`, `locations`, managed in
//! Ajustes) and in the legajo, never copied here. The others are the
//! company's own (`segment_axes`, `segment_values`, migration 0047). Both
//! kinds are read through one model ([`Axis`], [`ssr::axes`]): Área, Puesto,
//! Sede, then the company's own in their order. An axis and a value are
//! named by a typed key ([`AxisKey`], [`ValueKey`]).
//!
//! **Counting.** A value counts its people twice, by name:
//! [`AxisValue::people_total`] is every legajo that has it, active or not
//! (what Ajustes shows for the same área, position or sede, and what keeps
//! a value from being deleted); [`AxisValue::people_active`] only the
//! active ones (whom an audience reaches).
//!
//! **Values of a person.** At most one per axis (S4), by the key of
//! `employee_segments`: assigning moves the person from the value the
//! caller saw them with, and nobody if that changed ([`Assignment`]),
//! in one statement ([`ssr::assign_in`]). An archived value (S8) stays with
//! whoever has it but receives nobody. Deactivating or reactivating a
//! person changes nothing here.
//!
//! **Who manages.** Only `usuarios.segmentacion` (Administrador), always in
//! its own company: another company's axis, value or person is refused like
//! one that does not exist. The system axes are read here, never written
//! ([`SYSTEM_AXIS`]). Nothing that a person has or a publication is
//! addressed to is deleted, and nothing cascades ([`ssr::value_in_use`]).
//!
//! **Who sees.** Each axis says who sees a person's value of it
//! ([`Visibility`]); [`may_see`] is the one rule, for every reader, and
//! [`ssr::person_segments`] applies it.
//!
//! **Audiences** (T5): [`audience`], whom a publication is addressed to by
//! these values.
//!
//! **Screens** (T4): the console page ([`page`]) and the people of a value
//! ([`people_dialog`]); the cards of the console's user profile and of the
//! public profile ([`profile_card`]).

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod audience;
pub mod audience_picker;
pub mod page;
pub mod people_dialog;
pub mod profile_card;
#[cfg(feature = "ssr")]
pub mod ssr;

#[cfg(all(test, feature = "ssr"))]
mod audience_picker_tests;
#[cfg(all(test, feature = "ssr"))]
mod audience_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0047_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_0048_tests;
#[cfg(all(test, feature = "ssr"))]
mod page_tests;
#[cfg(all(test, feature = "ssr"))]
mod tests;

/// A blank axis name.
pub const AXIS_NAME_REQUIRED: &str = "Escribí el nombre de la segmentación.";
/// A blank value name.
pub const VALUE_NAME_REQUIRED: &str = "Escribí el nombre del valor.";
/// An axis that is not one of the company.
pub const AXIS_NOT_FOUND: &str = "La segmentación no existe.";
/// A value that is not one of that axis of the company.
pub const VALUE_NOT_FOUND: &str = "El valor no existe.";
/// A person who does not have the value they are removed from.
pub const NOT_HELD: &str = "Esa persona ya no tiene este valor.";
/// An archived value asked to receive somebody.
pub const VALUE_ARCHIVED: &str =
    "Este valor está archivado: no se le pueden agregar personas. Desarchivalo primero.";
/// A write over an axis of the system.
pub const SYSTEM_AXIS: &str = "Área, Puesto y Sede son de sistema: sus valores se administran en \
    Ajustes, y el de cada persona se cambia desde su perfil.";

/// An axis: one of the system, or one of the company's own by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AxisKey {
    /// Área (`departments`).
    Area,
    /// Puesto (`positions`).
    Position,
    /// Sede (`locations`).
    Location,
    /// One of the company's own (`segment_axes`).
    Custom(Uuid),
}

impl AxisKey {
    /// The axes of the system, in their order.
    pub const SYSTEM: [AxisKey; 3] = [AxisKey::Area, AxisKey::Position, AxisKey::Location];

    /// The name of an axis of the system (`None` for the company's own).
    pub const fn system_name(self) -> Option<&'static str> {
        match self {
            AxisKey::Area => Some("Área"),
            AxisKey::Position => Some("Puesto"),
            AxisKey::Location => Some("Sede"),
            AxisKey::Custom(_) => None,
        }
    }

    /// The axis in a URL ([`ValueKey::slug`]).
    fn slug(self) -> String {
        match self {
            AxisKey::Area => "area".to_owned(),
            AxisKey::Position => "puesto".to_owned(),
            AxisKey::Location => "sede".to_owned(),
            AxisKey::Custom(id) => id.to_string(),
        }
    }

    /// The axis of a URL's slug.
    fn parse(slug: &str) -> Option<Self> {
        Self::SYSTEM
            .into_iter()
            .find(|axis| axis.slug() == slug)
            .or_else(|| Uuid::parse_str(slug).ok().map(AxisKey::Custom))
    }
}

/// A value of an axis: its axis and its id there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ValueKey {
    pub axis: AxisKey,
    pub id: Uuid,
}

impl ValueKey {
    /// The value in a URL: `area.<id>`, `puesto.<id>`, `sede.<id>`, or the
    /// axis' own id and the value's.
    pub fn slug(self) -> String {
        format!("{}.{}", self.axis.slug(), self.id)
    }

    /// The value of a URL's slug.
    pub fn parse(slug: &str) -> Option<Self> {
        let (axis, id) = slug.trim().split_once('.')?;
        Some(Self {
            axis: AxisKey::parse(axis)?,
            id: Uuid::parse_str(id).ok()?,
        })
    }
}

/// Who sees a person's value of an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Visibility {
    /// Todos: whoever sees the person's profile.
    Everyone,
    /// La propia persona y administradores.
    SelfAndAdmins,
    /// Solo administradores.
    AdminsOnly,
}

impl Visibility {
    /// Every visibility, from the widest.
    pub const ALL: [Visibility; 3] = [
        Visibility::Everyone,
        Visibility::SelfAndAdmins,
        Visibility::AdminsOnly,
    ];

    /// What `segment_axes.visibility` stores.
    pub const fn slug(self) -> &'static str {
        match self {
            Visibility::Everyone => "todos",
            Visibility::SelfAndAdmins => "propia_y_admin",
            Visibility::AdminsOnly => "solo_admin",
        }
    }

    /// As the screens name it.
    pub const fn label(self) -> &'static str {
        match self {
            Visibility::Everyone => "Todos",
            Visibility::SelfAndAdmins => "La propia persona y administradores",
            Visibility::AdminsOnly => "Solo administradores",
        }
    }

    /// Who does not see it, said when choosing it.
    pub const fn detail(self) -> &'static str {
        match self {
            Visibility::Everyone => "Cualquiera que pueda ver el perfil.",
            Visibility::SelfAndAdmins => "Sus compañeros no lo ven.",
            Visibility::AdminsOnly => "La persona tampoco lo ve en su perfil.",
        }
    }

    /// The visibility of a stored slug.
    pub fn parse(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.slug() == slug)
    }
}

/// Who looks at a person's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// Administrador.
    Admin,
    /// The person themself.
    Oneself,
    /// Anybody else of the company who may read the directory.
    Colleague,
}

/// Whether `viewer` sees a person's value of an axis of `visibility`: the
/// one rule every reader asks (the axes of the system are
/// [`Visibility::Everyone`]).
pub const fn may_see(visibility: Visibility, viewer: Viewer) -> bool {
    match visibility {
        Visibility::Everyone => true,
        Visibility::SelfAndAdmins => matches!(viewer, Viewer::Admin | Viewer::Oneself),
        Visibility::AdminsOnly => matches!(viewer, Viewer::Admin),
    }
}

/// One axis with its values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Axis {
    pub key: AxisKey,
    pub name: String,
    /// Área, Puesto or Sede: managed in Ajustes, not here.
    pub system: bool,
    pub visibility: Visibility,
    /// Of the system: by name, as Ajustes lists them. Of the company's own:
    /// in their order, the archived ones last.
    pub values: Vec<AxisValue>,
    /// The publications addressed to any of its values, each once.
    pub posts: u64,
}

/// One value of an axis, with its people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxisValue {
    pub key: ValueKey,
    pub name: String,
    /// Not offered for new people nor new audiences (never one of the
    /// system).
    pub archived: bool,
    /// The legajos that have it, active or not.
    pub people_total: u64,
    /// The active ones.
    pub people_active: u64,
    /// The publications of the Muro and Noticias addressed to it.
    pub posts: u64,
}

/// What uses a value, or any value of an axis: nothing used is deleted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ValueUse {
    /// The legajos that have it, active or not.
    pub people: u64,
    /// The publications addressed to it.
    pub posts: u64,
}

impl ValueUse {
    /// Whether anything uses it.
    pub const fn any(self) -> bool {
        self.people > 0 || self.posts > 0
    }

    /// "1 publicación del Muro o de Noticias dirigida", in the number of
    /// [`Self::posts`].
    fn posts_text(self) -> String {
        if self.posts == 1 {
            "1 publicación del Muro o de Noticias dirigida".to_owned()
        } else {
            format!(
                "{} publicaciones del Muro o de Noticias dirigidas",
                self.posts
            )
        }
    }
}

/// Where a page of the people of a value starts: right after the row with
/// this name and id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolderCursor {
    pub first_name: String,
    pub last_name: String,
    pub id: Uuid,
}

/// One person who has a value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    /// Whether the legajo is active (a deactivated person keeps the value).
    pub active: bool,
}

/// One page of the people of a value, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldersPage {
    /// At most [`crate::people::PAGE_SIZE`].
    pub rows: Vec<Holder>,
    /// Everybody the search keeps.
    pub total: u64,
    /// Where the next page starts; `None` when this one is the last.
    pub next: Option<HolderCursor>,
}

/// The value one person has in one axis, as [`ssr::person_segments`]
/// answers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonSegment {
    pub axis: String,
    pub visibility: Visibility,
    pub value: ValueKey,
    pub value_name: String,
    pub archived: bool,
}

/// A value by its key and its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedValue {
    pub key: ValueKey,
    pub name: String,
}

/// What became of giving somebody a value ([`assign_person`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Assignment {
    /// They have it.
    Done,
    /// Nobody was moved: they no longer had what the caller saw. What they
    /// have now in that axis, for the caller to ask again (S4).
    Changed { current: Option<NamedValue> },
}

/// One active person who may receive a value, with the one they have now in
/// its axis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub current: Option<NamedValue>,
}

/// The first people a search finds to receive a value, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidates {
    /// At most [`crate::people::PAGE_SIZE`].
    pub rows: Vec<Candidate>,
    /// The search finds more people than these.
    pub more: bool,
}

/// One axis on a person's profile in the console.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonAxis {
    pub key: AxisKey,
    pub name: String,
    pub visibility: Visibility,
    /// The value they have.
    pub current: Option<NamedValue>,
    /// It is archived: kept, but not offered again.
    pub archived: bool,
    /// What can be chosen: the values that are not archived (none for an
    /// axis of the system, which changes with the legajo).
    pub options: Vec<NamedValue>,
}

/// How the refusals of a taken name start.
const AXIS_TAKEN: &str = "Ya existe una segmentación llamada";
const VALUE_TAKEN: &str = "Ya existe un valor llamado";

/// The refusal of an axis name already taken (`existing`, as it is shown).
pub fn axis_taken(existing: &str) -> String {
    format!("{AXIS_TAKEN} «{existing}».")
}

/// The refusal of a value name its axis already has.
pub fn value_taken(existing: &str) -> String {
    format!("{VALUE_TAKEN} «{existing}» en esta segmentación.")
}

/// Whether `refusal` is [`axis_taken`] or [`value_taken`].
pub fn is_name_taken(refusal: &str) -> bool {
    refusal.starts_with(AXIS_TAKEN) || refusal.starts_with(VALUE_TAKEN)
}

/// How the refusals to delete something in use start: who has it, or what
/// there is.
const HELD_BY: &str = "Lo tiene";
const THERE_IS: &str = "Hay ";

/// Whether `refusal` is [`value_in_use_text`] or [`axis_in_use_text`].
pub fn is_in_use(refusal: &str) -> bool {
    refusal.starts_with(HELD_BY) || refusal.starts_with(THERE_IS)
}

/// Why a value `used` is not deleted, and what can be done instead (S8):
/// taking it from its people, when only they use it (a publication is not
/// deleted), and archiving it, unless it already is.
pub fn value_in_use_text(used: ValueUse, archived: bool) -> String {
    let who = match used.people {
        0 => None,
        1 => Some(format!("{HELD_BY} 1 persona.")),
        n => Some(format!("{HELD_BY}n {n} personas.")),
    };
    let mut parts: Vec<String> = who.into_iter().collect();
    if used.posts > 0 {
        let exist = if used.posts == 1 { "exista" } else { "existan" };
        parts.push(format!(
            "{THERE_IS}{} a este valor: mientras {exist} no se puede borrar{}.",
            used.posts_text(),
            if archived {
                ""
            } else {
                ", pero sí archivar. Deja de ofrecerse, y lo conservan las publicaciones y las \
                 personas que lo tienen"
            }
        ));
    } else if archived {
        parts.push("Quitáselo desde la lista de personas y volvé a intentarlo.".to_owned());
    } else {
        parts.push(
            "Quitáselo desde la lista de personas y volvé a intentarlo, o archivalo: deja de \
             ofrecerse y quien lo tiene lo conserva."
                .to_owned(),
        );
    }
    parts.join(" ")
}

/// Why axis `name`, whose values are `used`, is not deleted.
pub fn axis_in_use_text(name: &str, used: ValueUse) -> String {
    let people = match used.people {
        1 => format!("1 persona con un valor de {name}"),
        n => format!("{n} personas con un valor de {name}"),
    };
    let what = match (used.people, used.posts) {
        (_, 0) => people,
        (0, _) => format!("{} a valores de {name}", used.posts_text()),
        _ => format!("{people} y {} a sus valores", used.posts_text()),
    };
    format!(
        "{THERE_IS}{what}. Mientras tanto, podés cambiarle el nombre o la visibilidad, o archivar sus \
         valores."
    )
}

/// The body of a server function of this module: whoever holds
/// `usuarios.segmentacion`, over their own company, an unexpected failure
/// kept in the server's log.
#[cfg(feature = "ssr")]
macro_rules! managed {
    ($operation:literal, |$pool:ident, $admin:ident| $body:expr) => {{
        use crate::auth::ssr::pool;
        use crate::permissions::{ssr::require, Permission};

        let ($admin, _) = require(Permission::Segmentation).await?;
        let $pool = pool().await?;
        crate::leaves::failures::masked($operation, $admin.tenant_id, $body.await)
    }};
}

/// Every axis of the caller's company with its values and their people.
#[server(input = Json)]
pub async fn list_axes() -> Result<Vec<Axis>, ServerFnError> {
    managed!("list_axes", |pool, admin| ssr::list(&pool, &admin))
}

/// Creates an axis of the caller's company, after the others.
#[server(input = Json)]
pub async fn create_axis(name: String, visibility: Visibility) -> Result<Axis, ServerFnError> {
    managed!("create_axis", |pool, admin| ssr::create_axis(
        &pool, &admin, &name, visibility
    ))
}

/// Renames an axis and says who sees its values.
#[server(input = Json)]
pub async fn update_axis(
    axis: AxisKey,
    name: String,
    visibility: Visibility,
) -> Result<Axis, ServerFnError> {
    managed!("update_axis", |pool, admin| ssr::update_axis(
        &pool, &admin, axis, &name, visibility
    ))
}

/// Deletes an axis whose values nobody has, with its values.
#[server(input = Json)]
pub async fn delete_axis(axis: AxisKey) -> Result<(), ServerFnError> {
    managed!("delete_axis", |pool, admin| ssr::delete_axis(
        &pool, &admin, axis
    ))
}

/// Adds a value to an axis, after the others.
#[server(input = Json)]
pub async fn create_value(axis: AxisKey, name: String) -> Result<AxisValue, ServerFnError> {
    managed!("create_value", |pool, admin| ssr::create_value(
        &pool, &admin, axis, &name
    ))
}

/// Renames a value.
#[server(input = Json)]
pub async fn rename_value(value: ValueKey, name: String) -> Result<AxisValue, ServerFnError> {
    managed!("rename_value", |pool, admin| ssr::rename_value(
        &pool, &admin, value, &name
    ))
}

/// Archives a value (S8), or offers it again.
#[server(input = Json)]
pub async fn archive_value(value: ValueKey, archived: bool) -> Result<AxisValue, ServerFnError> {
    managed!("archive_value", |pool, admin| ssr::archive_value(
        &pool, &admin, value, archived
    ))
}

/// Deletes a value nobody has.
#[server(input = Json)]
pub async fn delete_value(value: ValueKey) -> Result<(), ServerFnError> {
    managed!("delete_value", |pool, admin| ssr::delete_value(
        &pool, &admin, value
    ))
}

/// Gives `person` the value, instead of the one they have in its axis:
/// `expected`, the id of the value the caller saw them with (none, when they
/// had none). If that changed, nobody is moved and the answer says what they
/// have now.
#[server(input = Json)]
pub async fn assign_person(
    value: ValueKey,
    person: Uuid,
    expected: Option<Uuid>,
) -> Result<Assignment, ServerFnError> {
    managed!("assign_person", |pool, admin| ssr::assign_person(
        &pool, &admin, value, person, expected
    ))
}

/// Leaves `person` without the value.
#[server(input = Json)]
pub async fn remove_person(value: ValueKey, person: Uuid) -> Result<(), ServerFnError> {
    managed!("remove_person", |pool, admin| ssr::remove_person(
        &pool, &admin, value, person
    ))
}

/// One page of the people of a value, of the system's axes too: the first
/// rows the search keeps, or those right after `after`.
#[server(input = Json)]
pub async fn value_people(
    value: ValueKey,
    search: String,
    after: Option<HolderCursor>,
) -> Result<HoldersPage, ServerFnError> {
    managed!("value_people", |pool, admin| ssr::value_people(
        &pool, &admin, value, &search, after
    ))
}

/// The first active people `search` finds (none for a blank one) to give
/// `value` to, each with the value they have now in its axis.
#[server(input = Json)]
pub async fn value_candidates(
    value: ValueKey,
    search: String,
) -> Result<Candidates, ServerFnError> {
    managed!("value_candidates", |pool, admin| ssr::value_candidates(
        &pool, &admin, value, &search
    ))
}

/// Every axis for `person`, active or not: the value they have and the ones
/// they may be given.
#[server(input = Json)]
pub async fn person_axes(person: Uuid) -> Result<Vec<PersonAxis>, ServerFnError> {
    managed!("person_axes", |pool, admin| ssr::person_axes(
        &pool, &admin, person
    ))
}

/// The company's own axes of person `id` that the reader may see
/// ([`may_see`]), for the public profile: with its guard and its answer
/// (`None`) for anybody the reader may not see that way. An axis they may
/// not see is not in the answer.
#[server]
pub async fn public_segments(id: String) -> Result<Option<Vec<PersonSegment>>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, grants) = require(Permission::Directory).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "public_segments",
        user.tenant_id,
        ssr::public_segments(&pool, &user, &grants, &id).await,
    )
}

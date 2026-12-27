//! Áreas, Puestos and Sedes of the organization (S5 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T5, issue #104; the sedes, S3 of
//! `odd/tasks/segmentacion.md`, T2): the lists of `/admin/ajustes`
//! (`?tab=areas`, `?tab=puestos`, `?tab=sedes`), with the people in each,
//! their create, rename, description and delete. A position is the
//! catalogue entry a legajo points at (`employees.position_id`, migration
//! 0041); by the user's decision of 14/12 only the current one is kept, no
//! history. A sede is the same (`employees.location_id`, migration 0046).
//!
//! - Only RR.HH. (the admin role) reads or writes them, always those of its
//!   own company: an id of another company is refused like one that does
//!   not exist.
//! - A name is trimmed, its inner blanks collapsed ([`normalize`]), 1 to
//!   [`MAX_NAME_CHARS`] characters, unique in its list ignoring case; a
//!   description is optional, up to [`MAX_DESCRIPTION_CHARS`].
//! - Renaming a position or a sede rewrites the text every legajo with it
//!   shows (`employees.position`, `employees.location`, which the existing
//!   screens, filters and CSV read), in the same transaction
//!   ([`ssr::save`]).
//! - Nothing in use is deleted and nothing cascades: an área with people,
//!   approval rules of vacations or publications of the Muro or Noticias
//!   addressed to it, or a position or a sede somebody has, is refused with
//!   what uses it ([`in_use_text`]).
//! - The legajo form chooses a position and a sede of the lists
//!   ([`ssr::resolve_position`], [`ssr::resolve_location`]); the same
//!   functions give the text it shows.
//!
//! The maximum absence per área and its approvers stay where they are
//! edited today (Vacaciones › Políticas).

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use super::DENIED;

/// The longest name, in characters (the design's counter).
pub const MAX_NAME_CHARS: usize = 60;
/// The longest description, in characters (the design's counter).
pub const MAX_DESCRIPTION_CHARS: usize = 100;

/// A name over [`MAX_NAME_CHARS`].
pub const NAME_TOO_LONG: &str = "El nombre puede tener hasta 60 caracteres.";
/// A description over [`MAX_DESCRIPTION_CHARS`].
pub const DESCRIPTION_TOO_LONG: &str = "La descripción puede tener hasta 100 caracteres.";
/// A blank área name.
pub const AREA_NAME_REQUIRED: &str = "Escribí el nombre del área.";
/// A blank position name.
pub const POSITION_NAME_REQUIRED: &str = "Escribí el nombre del puesto.";
/// A blank sede name.
pub const LOCATION_NAME_REQUIRED: &str = "Escribí el nombre de la sede.";
/// An área that is not one of the company.
pub const AREA_NOT_FOUND: &str = "El área no existe.";
/// A position that is not one of the company.
pub const POSITION_NOT_FOUND: &str = "El puesto no existe.";
/// A sede that is not one of the company.
pub const LOCATION_NOT_FOUND: &str = "La sede no existe.";
/// The legajo form's position that is not one of the company.
pub const POSITION_NOT_CHOSEN: &str = "El puesto seleccionado no existe.";
/// The legajo form's sede that is not one of the company.
pub const LOCATION_NOT_CHOSEN: &str = "La sede seleccionada no existe.";
/// The start of the refusal of an área name already taken.
pub const AREA_TAKEN_PREFIX: &str = "Ya existe un área llamada «";
/// The start of the refusal of a position name already taken.
pub const POSITION_TAKEN_PREFIX: &str = "Ya existe un puesto llamado «";
/// The start of the refusal of a sede name already taken.
pub const LOCATION_TAKEN_PREFIX: &str = "Ya existe una sede llamada «";

/// Which list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// Áreas (`departments`).
    Area,
    /// Puestos (`positions`).
    Position,
    /// Sedes (`locations`).
    Location,
}

impl Kind {
    /// Every list, in the tabs' order.
    pub const ALL: [Kind; 3] = [Kind::Area, Kind::Position, Kind::Location];

    /// Its tab of `/admin/ajustes` (`?tab=`).
    pub const fn tab(self) -> &'static str {
        match self {
            Kind::Area => "areas",
            Kind::Position => "puestos",
            Kind::Location => "sedes",
        }
    }

    /// The URL key of its full-screen form (`?area=nueva`, `?puesto=<id>`).
    pub const fn form_key(self) -> &'static str {
        match self {
            Kind::Area => "area",
            Kind::Position => "puesto",
            Kind::Location => "sede",
        }
    }

    /// The value of [`Kind::form_key`] that opens a new one.
    pub const fn new_value(self) -> &'static str {
        match self {
            Kind::Area | Kind::Location => "nueva",
            Kind::Position => "nuevo",
        }
    }

    /// The refusal of a blank name.
    pub const fn name_required(self) -> &'static str {
        match self {
            Kind::Area => AREA_NAME_REQUIRED,
            Kind::Position => POSITION_NAME_REQUIRED,
            Kind::Location => LOCATION_NAME_REQUIRED,
        }
    }

    /// The refusal of an id that is not one of the company.
    pub const fn not_found(self) -> &'static str {
        match self {
            Kind::Area => AREA_NOT_FOUND,
            Kind::Position => POSITION_NOT_FOUND,
            Kind::Location => LOCATION_NOT_FOUND,
        }
    }

    /// The start of the refusal of a taken name ([`Kind::taken`]).
    pub const fn taken_prefix(self) -> &'static str {
        match self {
            Kind::Area => AREA_TAKEN_PREFIX,
            Kind::Position => POSITION_TAKEN_PREFIX,
            Kind::Location => LOCATION_TAKEN_PREFIX,
        }
    }

    /// The refusal of a name another one of the list already has
    /// (`existing`, as it is stored).
    pub fn taken(self, existing: &str) -> String {
        format!("{}{existing}».", self.taken_prefix())
    }
}

/// One área, position or sede, with what uses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// The legajos (active or not) in the área, or with the position or
    /// the sede.
    pub people: u64,
    /// Áreas: the approval rules of vacations that name it.
    pub rules: u64,
    /// The publications of the Muro or Noticias addressed to it.
    pub posts: u64,
}

/// A list and the legajos without an área (or a position, or a sede).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// By name.
    pub entries: Vec<Entry>,
    pub without: u64,
}

/// What the form sends (checked on the server).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryInput {
    pub name: String,
    pub description: String,
}

/// The values of an input that passed [`check`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub description: Option<String>,
}

/// `raw` trimmed, every inner run of blanks one space.
pub fn normalize(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The name, normalized, or its refusal.
pub fn check_name(kind: Kind, raw: &str) -> Result<String, &'static str> {
    let name = normalize(raw);
    if name.is_empty() {
        Err(kind.name_required())
    } else if name.chars().count() > MAX_NAME_CHARS {
        Err(NAME_TOO_LONG)
    } else {
        Ok(name)
    }
}

/// The description, trimmed (`None` when blank), or its refusal.
pub fn check_description(raw: &str) -> Result<Option<String>, &'static str> {
    let description = raw.trim();
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        Err(DESCRIPTION_TOO_LONG)
    } else {
        Ok((!description.is_empty()).then(|| description.to_owned()))
    }
}

/// `input` checked (name, then description), or the first refusal.
pub fn check(kind: Kind, input: &EntryInput) -> Result<Checked, &'static str> {
    Ok(Checked {
        name: check_name(kind, &input.name)?,
        description: check_description(&input.description)?,
    })
}

/// "1 persona" or "N personas".
pub fn people(count: u64) -> String {
    if count == 1 {
        "1 persona".to_owned()
    } else {
        format!("{count} personas")
    }
}

/// Why `entry` cannot be deleted, naming what uses it; `None` when nothing
/// does. The server refuses with it and the page shows it before asking.
pub fn in_use_text(kind: Kind, entry: &Entry) -> Option<String> {
    let name = &entry.name;
    let mut parts = Vec::new();
    match kind {
        Kind::Area => {
            match entry.people {
                0 => {}
                1 => parts.push(
                    "Tiene 1 persona asignada. Pasala a otra área desde su perfil y volvé a \
                     intentarlo."
                        .to_owned(),
                ),
                n => parts.push(format!(
                    "Tiene {n} personas asignadas. Pasalas a otra área desde su perfil y volvé a \
                     intentarlo."
                )),
            }
            if entry.rules > 0 {
                parts.push(if entry.people > 0 {
                    format!(
                        "Las reglas de aprobación que usan {name} también tienen que cambiar de \
                         área."
                    )
                } else {
                    format!(
                        "Las reglas de aprobación de Vacaciones › Políticas que usan {name} \
                         tienen que cambiar de área antes."
                    )
                });
            }
        }
        Kind::Position => match entry.people {
            0 => {}
            1 => parts.push(
                "Lo tiene 1 persona. Cambiale el puesto desde su perfil y volvé a intentarlo."
                    .to_owned(),
            ),
            n => parts.push(format!(
                "Lo tienen {n} personas. Cambiales el puesto desde su perfil y volvé a \
                 intentarlo."
            )),
        },
        Kind::Location => match entry.people {
            0 => {}
            1 => parts.push(
                "Tiene 1 persona asignada. Pasala a otra sede desde su perfil y volvé a \
                 intentarlo."
                    .to_owned(),
            ),
            n => parts.push(format!(
                "Tiene {n} personas asignadas. Pasalas a otra sede desde su perfil y volvé a \
                 intentarlo."
            )),
        },
    }
    match entry.posts {
        0 => {}
        1 => parts.push(format!(
            "Hay 1 publicación del Muro o de Noticias dirigida a {name}."
        )),
        n => parts.push(format!(
            "Hay {n} publicaciones del Muro o de Noticias dirigidas a {name}."
        )),
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The list `kind` of the caller's company (RR.HH. only).
#[server(input = Json)]
pub async fn list_catalog(kind: Kind) -> Result<Catalog, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::SettingsCatalog).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "list_catalog",
        admin.tenant_id,
        ssr::list(&pool, &admin, kind).await,
    )
}

/// Creates (`id` empty) or updates one área, position or sede of the caller's
/// company (RR.HH. only) and answers it as stored.
#[server(input = Json)]
pub async fn save_catalog_entry(
    kind: Kind,
    id: Option<Uuid>,
    input: EntryInput,
) -> Result<Entry, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::SettingsCatalog).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "save_catalog_entry",
        admin.tenant_id,
        ssr::save(&pool, &admin, kind, id, &input).await,
    )
}

/// Deletes one área, position or sede nothing uses (RR.HH. only).
#[server(input = Json)]
pub async fn delete_catalog_entry(kind: Kind, id: Uuid) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::SettingsCatalog).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "delete_catalog_entry",
        admin.tenant_id,
        ssr::delete(&pool, &admin, kind, id).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use leptos::prelude::ServerFnError;
    use sqlx::{PgConnection, PgPool};
    use uuid::Uuid;

    use super::*;
    use crate::auth::AuthUser;
    use crate::permissions::{ssr::AdminOnly, Permission};
    use crate::segments::audience::ssr::posts_addressed;

    /// RR.HH. only: `permission`, which only Administrador holds.
    fn allowed(actor: &AuthUser, permission: AdminOnly) -> Result<(), ServerFnError> {
        permission.check(actor)
    }

    /// The table of `kind`.
    const fn table(kind: Kind) -> &'static str {
        match kind {
            Kind::Area => "departments",
            Kind::Position => "positions",
            Kind::Location => "locations",
        }
    }

    /// The entries of company `$1` (only `$2` when it is not NULL), by name,
    /// with what uses each. Every row that points at an entry counts, as
    /// its key does.
    fn entries_sql(kind: Kind) -> String {
        // The audiences that name the entry, as `crate::segments` reads them.
        let posts = |entry: &str, column: &str| {
            posts_addressed(
                &format!("{entry}.tenant_id"),
                &format!("av.{column} = {entry}.id"),
            )
        };
        match kind {
            Kind::Area => format!(
                "SELECT d.id, d.name, d.description, \
                    (SELECT count(*) FROM employees e WHERE e.department_id = d.id) AS people, \
                    (SELECT count(*) FROM leave_approver_rules r \
                     WHERE r.tenant_id = d.tenant_id AND r.department_id = d.id) AS rules, \
                    {} AS posts \
                 FROM departments d \
                 WHERE d.tenant_id = $1 AND ($2::uuid IS NULL OR d.id = $2) \
                 ORDER BY d.name, d.id",
                posts("d", "department_id")
            ),
            Kind::Position => format!(
                "SELECT x.id, x.name, x.description, \
                    (SELECT count(*) FROM employees e \
                     WHERE e.tenant_id = x.tenant_id AND e.position_id = x.id) AS people, \
                    0::bigint AS rules, {} AS posts \
                 FROM positions x \
                 WHERE x.tenant_id = $1 AND ($2::uuid IS NULL OR x.id = $2) \
                 ORDER BY x.name, x.id",
                posts("x", "position_id")
            ),
            Kind::Location => format!(
                "SELECT l.id, l.name, l.description, \
                    (SELECT count(*) FROM employees e \
                     WHERE e.tenant_id = l.tenant_id AND e.location_id = l.id) AS people, \
                    0::bigint AS rules, {} AS posts \
                 FROM locations l \
                 WHERE l.tenant_id = $1 AND ($2::uuid IS NULL OR l.id = $2) \
                 ORDER BY l.name, l.id",
                posts("l", "location_id")
            ),
        }
    }

    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        description: Option<String>,
        people: i64,
        rules: i64,
        posts: i64,
    }

    impl From<Row> for Entry {
        fn from(row: Row) -> Self {
            Entry {
                id: row.id,
                name: row.name,
                description: row.description,
                people: row.people.max(0) as u64,
                rules: row.rules.max(0) as u64,
                posts: row.posts.max(0) as u64,
            }
        }
    }

    /// The entries of `tenant_id` (only `id` when given).
    async fn entries(
        conn: &mut PgConnection,
        kind: Kind,
        tenant_id: Uuid,
        id: Option<Uuid>,
    ) -> Result<Vec<Entry>, ServerFnError> {
        let rows = sqlx::query_as::<_, Row>(&entries_sql(kind))
            .bind(tenant_id)
            .bind(id)
            .fetch_all(conn)
            .await?;
        Ok(rows.into_iter().map(Entry::from).collect())
    }

    /// The list `kind` of `actor`'s company and its legajos without one.
    pub async fn list(
        pool: &PgPool,
        actor: &AuthUser,
        kind: Kind,
    ) -> Result<Catalog, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::SettingsCatalog) })?;
        let mut conn = pool.acquire().await?;
        let entries = entries(&mut conn, kind, actor.tenant_id, None).await?;
        let column = match kind {
            Kind::Area => "department_id",
            Kind::Position => "position_id",
            Kind::Location => "location_id",
        };
        let without: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM employees WHERE tenant_id = $1 AND {column} IS NULL"
        ))
        .bind(actor.tenant_id)
        .fetch_one(&mut *conn)
        .await?;
        Ok(Catalog {
            entries,
            without: without.max(0) as u64,
        })
    }

    /// Serializes the writes of the list `kind` of `tenant_id` until the
    /// transaction ends: two saves never both find a name free.
    async fn lock(
        conn: &mut PgConnection,
        kind: Kind,
        tenant_id: Uuid,
    ) -> Result<(), ServerFnError> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("catalog:{}:{tenant_id}", kind.tab()))
            .execute(conn)
            .await?;
        Ok(())
    }

    /// Locks entry `id` of `tenant_id` until the transaction ends (a legajo
    /// that points at it waits) and answers whether it exists.
    async fn lock_entry(
        conn: &mut PgConnection,
        kind: Kind,
        tenant_id: Uuid,
        id: Uuid,
    ) -> Result<bool, ServerFnError> {
        let found: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT id FROM {} WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
            table(kind)
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(conn)
        .await?;
        Ok(found.is_some())
    }

    /// The refusal of a name the database found taken (a write that raced
    /// past the check); any other error passes through.
    fn name_conflict(kind: Kind, name: &str, err: sqlx::Error) -> ServerFnError {
        match &err {
            sqlx::Error::Database(db)
                if matches!(
                    db.constraint(),
                    Some(
                        "departments_tenant_name_key"
                            | "positions_tenant_name_ci_key"
                            | "locations_tenant_name_ci_key"
                    )
                ) =>
            {
                ServerFnError::new(kind.taken(name))
            }
            _ => ServerFnError::from(err),
        }
    }

    /// Creates (`id` `None`) or updates an entry of `actor`'s company and
    /// answers it. Every rule is checked before anything is written; a
    /// renamed position's or sede's text is rewritten in every legajo with
    /// it, in the same transaction.
    pub async fn save(
        pool: &PgPool,
        actor: &AuthUser,
        kind: Kind,
        id: Option<Uuid>,
        input: &EntryInput,
    ) -> Result<Entry, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::SettingsCatalog) })?;
        let checked = check(kind, input).map_err(ServerFnError::new)?;
        let tenant_id = actor.tenant_id;
        let table = table(kind);
        let mut tx = pool.begin().await?;
        lock(&mut tx, kind, tenant_id).await?;
        if let Some(id) = id {
            if !lock_entry(&mut tx, kind, tenant_id, id).await? {
                return Err(ServerFnError::new(kind.not_found()));
            }
        }
        let taken: Option<String> = sqlx::query_scalar(&format!(
            "SELECT name FROM {table} \
             WHERE tenant_id = $1 AND lower(name) = lower($2) AND ($3::uuid IS NULL OR id <> $3) \
             ORDER BY name LIMIT 1"
        ))
        .bind(tenant_id)
        .bind(&checked.name)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(existing) = taken {
            return Err(ServerFnError::new(kind.taken(&existing)));
        }
        let id = match id {
            None => sqlx::query_scalar(&format!(
                "INSERT INTO {table} (tenant_id, name, description) VALUES ($1, $2, $3) \
                 RETURNING id"
            ))
            .bind(tenant_id)
            .bind(&checked.name)
            .bind(&checked.description)
            .fetch_one(&mut *tx)
            .await
            .map_err(|err| name_conflict(kind, &checked.name, err))?,
            Some(id) => {
                sqlx::query(&format!(
                    "UPDATE {table} SET name = $3, description = $4 \
                     WHERE id = $1 AND tenant_id = $2"
                ))
                .bind(id)
                .bind(tenant_id)
                .bind(&checked.name)
                .bind(&checked.description)
                .execute(&mut *tx)
                .await
                .map_err(|err| name_conflict(kind, &checked.name, err))?;
                // The text every existing screen reads (an área's name is
                // read from its own table).
                let shown = match kind {
                    Kind::Area => None,
                    Kind::Position => Some(
                        "UPDATE employees SET position = $3 \
                         WHERE tenant_id = $1 AND position_id = $2 AND position <> $3",
                    ),
                    Kind::Location => Some(
                        "UPDATE employees SET location = $3 \
                         WHERE tenant_id = $1 AND location_id = $2 \
                           AND location IS DISTINCT FROM $3",
                    ),
                };
                if let Some(rewrite) = shown {
                    sqlx::query(rewrite)
                        .bind(tenant_id)
                        .bind(id)
                        .bind(&checked.name)
                        .execute(&mut *tx)
                        .await?;
                }
                id
            }
        };
        let entry = entries(&mut tx, kind, tenant_id, Some(id))
            .await?
            .pop()
            .ok_or_else(|| ServerFnError::new(kind.not_found()))?;
        tx.commit().await?;
        Ok(entry)
    }

    /// Deletes entry `id` of `actor`'s company when nothing uses it;
    /// otherwise refuses with what does ([`in_use_text`]), deleting nothing.
    /// The entry is locked first, so nothing can start using it meanwhile.
    pub async fn delete(
        pool: &PgPool,
        actor: &AuthUser,
        kind: Kind,
        id: Uuid,
    ) -> Result<(), ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::SettingsCatalog) })?;
        let tenant_id = actor.tenant_id;
        let mut tx = pool.begin().await?;
        if !lock_entry(&mut tx, kind, tenant_id, id).await? {
            return Err(ServerFnError::new(kind.not_found()));
        }
        let entry = entries(&mut tx, kind, tenant_id, Some(id))
            .await?
            .pop()
            .ok_or_else(|| ServerFnError::new(kind.not_found()))?;
        if let Some(why) = in_use_text(kind, &entry) {
            return Err(ServerFnError::new(why));
        }
        sqlx::query(&format!(
            "DELETE FROM {} WHERE id = $1 AND tenant_id = $2",
            table(kind)
        ))
        .bind(id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// The legajo's position or sede as a client sends it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EntryChoice<'a> {
        /// The form's select: an id of the list, or blank for none.
        Chosen(&'a str),
        /// A name, as clients that write it as text send it
        /// (`input[position]`, `input[location]`): blank is none, a name of
        /// the list (ignoring case and blanks) is that entry, any other
        /// joins the list.
        Named(&'a str),
    }

    /// The lists whose entry a legajo write resolves ([`resolve`]). Not the
    /// áreas: they are never written as text, and their names may differ
    /// only in case.
    #[derive(Clone, Copy)]
    enum LegajoList {
        Position,
        Location,
    }

    impl LegajoList {
        const fn kind(self) -> Kind {
            match self {
                LegajoList::Position => Kind::Position,
                LegajoList::Location => Kind::Location,
            }
        }

        /// The refusal of a choice that is not one of the company.
        const fn not_chosen(self) -> &'static str {
            match self {
                LegajoList::Position => POSITION_NOT_CHOSEN,
                LegajoList::Location => LOCATION_NOT_CHOSEN,
            }
        }
    }

    /// The position a legajo write of `tenant_id` stores for `choice`: its
    /// id and the text the legajo shows (its name; blank without one)
    /// ([`resolve`]).
    pub async fn resolve_position(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        choice: EntryChoice<'_>,
    ) -> Result<(Option<Uuid>, String), ServerFnError> {
        let found = resolve(conn, tenant_id, LegajoList::Position, choice).await?;
        Ok(found.map_or((None, String::new()), |(id, name)| (Some(id), name)))
    }

    /// The sede a legajo write of `tenant_id` stores for `choice`: its id
    /// and the text the legajo shows (its name; NULL without one)
    /// ([`resolve`]).
    pub async fn resolve_location(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        choice: EntryChoice<'_>,
    ) -> Result<(Option<Uuid>, Option<String>), ServerFnError> {
        let found = resolve(conn, tenant_id, LegajoList::Location, choice).await?;
        Ok(found.unzip())
    }

    /// The entry of `list` for `choice`, or [`LegajoList::not_chosen`] when
    /// it is not one of `tenant_id`. The entry stays locked until the
    /// transaction ends, so a rename rewrites this legajo too and a delete
    /// sees it.
    async fn resolve(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        list: LegajoList,
        choice: EntryChoice<'_>,
    ) -> Result<Option<(Uuid, String)>, ServerFnError> {
        let (kind, not_chosen) = (list.kind(), list.not_chosen());
        let table = table(kind);
        match choice {
            EntryChoice::Chosen(raw) => {
                let raw = raw.trim();
                if raw.is_empty() {
                    return Ok(None);
                }
                let id = Uuid::parse_str(raw).map_err(|_| ServerFnError::new(not_chosen))?;
                sqlx::query_as::<_, (Uuid, String)>(&format!(
                    "SELECT id, name FROM {table} WHERE id = $1 AND tenant_id = $2 FOR SHARE"
                ))
                .bind(id)
                .bind(tenant_id)
                .fetch_optional(&mut *conn)
                .await?
                .ok_or_else(|| ServerFnError::new(not_chosen))
                .map(Some)
            }
            EntryChoice::Named(raw) => {
                let name = normalize(raw);
                if name.is_empty() {
                    return Ok(None);
                }
                if let Some(found) = entry_named(&mut *conn, table, tenant_id, &name).await? {
                    return Ok(Some(found));
                }
                let name = check_name(kind, &name).map_err(ServerFnError::new)?;
                sqlx::query(&format!(
                    "INSERT INTO {table} (tenant_id, name) VALUES ($1, $2) \
                     ON CONFLICT (tenant_id, lower(name)) DO NOTHING"
                ))
                .bind(tenant_id)
                .bind(&name)
                .execute(&mut *conn)
                .await?;
                entry_named(&mut *conn, table, tenant_id, &name)
                    .await?
                    .ok_or_else(|| ServerFnError::new(not_chosen))
                    .map(Some)
            }
        }
    }

    /// The entry of `table` of `tenant_id` named `name` ignoring case,
    /// locked until the transaction ends.
    async fn entry_named(
        conn: &mut PgConnection,
        table: &'static str,
        tenant_id: Uuid,
        name: &str,
    ) -> Result<Option<(Uuid, String)>, ServerFnError> {
        Ok(sqlx::query_as::<_, (Uuid, String)>(&format!(
            "SELECT id, name FROM {table} \
             WHERE tenant_id = $1 AND lower(name) = lower($2) FOR SHARE"
        ))
        .bind(tenant_id)
        .bind(name)
        .fetch_optional(conn)
        .await?)
    }
}

//! Áreas and Puestos of the organization (S5 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T5, issue #104): the two lists of
//! `/admin/ajustes` (`?tab=areas`, `?tab=puestos`), with the people in each,
//! their create, rename, description and delete. A position is the
//! catalogue entry a legajo points at (`employees.position_id`, migration
//! 0041); by the user's decision of 14/12 only the current one is kept, no
//! history.
//!
//! - Only RR.HH. (the admin role) reads or writes them, always those of its
//!   own company: an id of another company is refused like one that does
//!   not exist.
//! - A name is trimmed, its inner blanks collapsed ([`normalize`]), 1 to
//!   [`MAX_NAME_CHARS`] characters, unique in its list ignoring case; a
//!   description is optional, up to [`MAX_DESCRIPTION_CHARS`].
//! - Renaming a position rewrites the text every legajo with it shows
//!   (`employees.position`, which the existing screens, filters and CSV
//!   read), in the same transaction ([`ssr::save`]).
//! - Nothing in use is deleted and nothing cascades: an área with people,
//!   approval rules of vacations or publications of the Muro or Noticias
//!   addressed to it, or a position somebody has, is refused with what uses
//!   it ([`in_use_text`]).
//! - The legajo form chooses a position of the list
//!   ([`ssr::resolve_position`]); the same function writes the text.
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
/// An área that is not one of the company.
pub const AREA_NOT_FOUND: &str = "El área no existe.";
/// A position that is not one of the company.
pub const POSITION_NOT_FOUND: &str = "El puesto no existe.";
/// The legajo form's position that is not one of the company.
pub const POSITION_NOT_CHOSEN: &str = "El puesto seleccionado no existe.";
/// The start of the refusal of an área name already taken.
pub const AREA_TAKEN_PREFIX: &str = "Ya existe un área llamada «";
/// The start of the refusal of a position name already taken.
pub const POSITION_TAKEN_PREFIX: &str = "Ya existe un puesto llamado «";

/// Which list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// Áreas (`departments`).
    Area,
    /// Puestos (`positions`).
    Position,
}

impl Kind {
    /// Both, in the tabs' order.
    pub const ALL: [Kind; 2] = [Kind::Area, Kind::Position];

    /// Its tab of `/admin/ajustes` (`?tab=`).
    pub const fn tab(self) -> &'static str {
        match self {
            Kind::Area => "areas",
            Kind::Position => "puestos",
        }
    }

    /// The URL key of its full-screen form (`?area=nueva`, `?puesto=<id>`).
    pub const fn form_key(self) -> &'static str {
        match self {
            Kind::Area => "area",
            Kind::Position => "puesto",
        }
    }

    /// The value of [`Kind::form_key`] that opens a new one.
    pub const fn new_value(self) -> &'static str {
        match self {
            Kind::Area => "nueva",
            Kind::Position => "nuevo",
        }
    }

    /// The refusal of a blank name.
    pub const fn name_required(self) -> &'static str {
        match self {
            Kind::Area => AREA_NAME_REQUIRED,
            Kind::Position => POSITION_NAME_REQUIRED,
        }
    }

    /// The refusal of an id that is not one of the company.
    pub const fn not_found(self) -> &'static str {
        match self {
            Kind::Area => AREA_NOT_FOUND,
            Kind::Position => POSITION_NOT_FOUND,
        }
    }

    /// The start of the refusal of a taken name ([`Kind::taken`]).
    pub const fn taken_prefix(self) -> &'static str {
        match self {
            Kind::Area => AREA_TAKEN_PREFIX,
            Kind::Position => POSITION_TAKEN_PREFIX,
        }
    }

    /// The refusal of a name another one of the list already has
    /// (`existing`, as it is stored).
    pub fn taken(self, existing: &str) -> String {
        format!("{}{existing}».", self.taken_prefix())
    }
}

/// One área or position, with what uses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// The legajos (active or not) in the área, or with the position.
    pub people: u64,
    /// Áreas: the approval rules of vacations that name it.
    pub rules: u64,
    /// Áreas: the publications of the Muro or Noticias addressed to it.
    pub posts: u64,
}

/// A list and the legajos without an área (or a position).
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
            match entry.posts {
                0 => {}
                1 => parts.push(format!(
                    "Hay 1 publicación del Muro o de Noticias dirigida a {name}."
                )),
                n => parts.push(format!(
                    "Hay {n} publicaciones del Muro o de Noticias dirigidas a {name}."
                )),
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

/// Creates (`id` empty) or updates one área or position of the caller's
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

/// Deletes one área or position nothing uses (RR.HH. only).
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

    /// RR.HH. only: `permission`, which only Administrador holds.
    fn allowed(actor: &AuthUser, permission: AdminOnly) -> Result<(), ServerFnError> {
        permission.check(actor)
    }

    /// The table of `kind`.
    const fn table(kind: Kind) -> &'static str {
        match kind {
            Kind::Area => "departments",
            Kind::Position => "positions",
        }
    }

    /// The entries of company `$1` (only `$2` when it is not NULL), by name,
    /// with what uses each. Every row that points at an entry counts, as
    /// its key does.
    fn entries_sql(kind: Kind) -> &'static str {
        match kind {
            Kind::Area => {
                "SELECT d.id, d.name, d.description, \
                    (SELECT count(*) FROM employees e WHERE e.department_id = d.id) AS people, \
                    (SELECT count(*) FROM leave_approver_rules r \
                     WHERE r.tenant_id = d.tenant_id AND r.department_id = d.id) AS rules, \
                    (SELECT count(*) FROM posts p WHERE p.department_id = d.id) AS posts \
                 FROM departments d \
                 WHERE d.tenant_id = $1 AND ($2::uuid IS NULL OR d.id = $2) \
                 ORDER BY d.name, d.id"
            }
            Kind::Position => {
                "SELECT p.id, p.name, p.description, \
                    (SELECT count(*) FROM employees e \
                     WHERE e.tenant_id = p.tenant_id AND e.position_id = p.id) AS people, \
                    0::bigint AS rules, 0::bigint AS posts \
                 FROM positions p \
                 WHERE p.tenant_id = $1 AND ($2::uuid IS NULL OR p.id = $2) \
                 ORDER BY p.name, p.id"
            }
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
        let rows = sqlx::query_as::<_, Row>(entries_sql(kind))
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
                    Some("departments_tenant_name_key" | "positions_tenant_name_ci_key")
                ) =>
            {
                ServerFnError::new(kind.taken(name))
            }
            _ => ServerFnError::from(err),
        }
    }

    /// Creates (`id` `None`) or updates an entry of `actor`'s company and
    /// answers it. Every rule is checked before anything is written; a
    /// renamed position's text is rewritten in every legajo with it, in the
    /// same transaction.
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
                if kind == Kind::Position {
                    // The text every existing screen reads.
                    sqlx::query(
                        "UPDATE employees SET position = $3 \
                         WHERE tenant_id = $1 AND position_id = $2 AND position <> $3",
                    )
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

    /// The legajo's position as its form sends it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum PositionChoice<'a> {
        /// The form's select: an id of the list, or blank for none.
        Chosen(&'a str),
        /// A name, as clients that write the position as text send it
        /// (`input[position]`): blank is none, a name of the list (ignoring
        /// case and blanks) is that position, any other joins the list.
        Named(&'a str),
    }

    /// The position a legajo write of `tenant_id` stores for `choice`: its
    /// id and the text the legajo shows (its name; blank without one). The
    /// position stays locked until the transaction ends, so a rename
    /// rewrites this legajo too and a delete sees it.
    pub async fn resolve_position(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        choice: PositionChoice<'_>,
    ) -> Result<(Option<Uuid>, String), ServerFnError> {
        let found = match choice {
            PositionChoice::Chosen(raw) => {
                let raw = raw.trim();
                if raw.is_empty() {
                    return Ok((None, String::new()));
                }
                let id =
                    Uuid::parse_str(raw).map_err(|_| ServerFnError::new(POSITION_NOT_CHOSEN))?;
                sqlx::query_as::<_, (Uuid, String)>(
                    "SELECT id, name FROM positions WHERE id = $1 AND tenant_id = $2 FOR SHARE",
                )
                .bind(id)
                .bind(tenant_id)
                .fetch_optional(&mut *conn)
                .await?
                .ok_or_else(|| ServerFnError::new(POSITION_NOT_CHOSEN))?
            }
            PositionChoice::Named(raw) => {
                let name = normalize(raw);
                if name.is_empty() {
                    return Ok((None, String::new()));
                }
                match position_named(&mut *conn, tenant_id, &name).await? {
                    Some(found) => found,
                    None => {
                        let name = check_name(Kind::Position, &name).map_err(ServerFnError::new)?;
                        sqlx::query(
                            "INSERT INTO positions (tenant_id, name) VALUES ($1, $2) \
                             ON CONFLICT (tenant_id, lower(name)) DO NOTHING",
                        )
                        .bind(tenant_id)
                        .bind(&name)
                        .execute(&mut *conn)
                        .await?;
                        position_named(&mut *conn, tenant_id, &name)
                            .await?
                            .ok_or_else(|| ServerFnError::new(POSITION_NOT_CHOSEN))?
                    }
                }
            }
        };
        let (id, name) = found;
        Ok((Some(id), name))
    }

    /// The position of `tenant_id` named `name` ignoring case, locked until
    /// the transaction ends.
    async fn position_named(
        conn: &mut PgConnection,
        tenant_id: Uuid,
        name: &str,
    ) -> Result<Option<(Uuid, String)>, ServerFnError> {
        Ok(sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, name FROM positions \
             WHERE tenant_id = $1 AND lower(name) = lower($2) FOR SHARE",
        )
        .bind(tenant_id)
        .bind(name)
        .fetch_optional(conn)
        .await?)
    }
}

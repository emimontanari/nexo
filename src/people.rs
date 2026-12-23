//! Personas: the directory of people of the collaborator app (T2 of
//! `odd/tasks/personas.md`, issue #94; S1, S5 and S6;
//! `design/personas/01-directorio.html`).
//!
//! Everybody who holds `usuarios.ver_directorio` (Colaborador by default,
//! and an account without a legajo while Colaborador holds it, like the
//! organigrama: S18 of `odd/tasks/usuarios-roles-ajustes.md`) reads the
//! active legajos of their own company, never another's, a page at a time
//! ([`list_people`]). A row carries only the public data of S6 that the
//! directory shows ([`PersonRow`]): the name, the position, the área, the
//! e-mail and the hire date. The phone, the birth date, the status and its
//! dates and anything of the account are never read.
//!
//! The search matches the name (in either order) or the e-mail ignoring
//! case, like the user list of the console. The sort is the name (default,
//! A to Z) or the hire date in either direction ([`Sort`]); a page goes on
//! right after the last row shown ([`PeopleCursor`], keyset on the sort key
//! with the id as the tie-breaker), so a person joining or leaving
//! meanwhile moves no row from one page to the next. A sort the server
//! does not know is refused, never replaced by the default.

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use leptos_router::params::ParamsMap;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::employees::users::encoded;

pub mod page;
pub mod profile;
pub mod profile_page;

pub use page::{PeopleTab, PeopleTabs, PersonasPage};
pub use profile_page::PersonProfilePage;

/// The page of the directory.
pub const PAGE_HREF: &str = crate::shell::nav::DIRECTORY_ROUTE;
/// Rows per page ("Cargar más" asks for the next ones).
pub const PAGE_SIZE: i64 = 10;
/// What a person without a position shows, wherever a position goes (the
/// directory, the public profile, the organigrama).
pub const NO_POSITION: &str = "Sin puesto";
/// A sort that is not one of [`Sort::ALL`].
pub const UNKNOWN_SORT: &str = "El orden elegido no existe.";

/// The search parameter of the page's URL.
const SEARCH: &str = "q";
/// The sort parameter of the page's URL.
const SORT: &str = "orden";

/// How the directory is sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sort {
    /// By name, A to Z (first name, then last name).
    #[default]
    Name,
    /// By hire date, the oldest first.
    HiredFirst,
    /// By hire date, the newest first.
    HiredLast,
}

impl Sort {
    /// Every sort, in the order of the "Ordenar por" select.
    pub const ALL: [Sort; 3] = [Sort::Name, Sort::HiredFirst, Sort::HiredLast];

    /// What the URL and the server carry.
    pub const fn slug(self) -> &'static str {
        match self {
            Sort::Name => "nombre",
            Sort::HiredFirst => "ingreso",
            Sort::HiredLast => "ingreso-desc",
        }
    }

    /// The sort of a slug, if it is one of [`Sort::ALL`].
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        Self::ALL.into_iter().find(|sort| sort.slug() == raw)
    }

    /// The option of the "Ordenar por" select.
    pub const fn label(self) -> &'static str {
        match self {
            Sort::Name => "Nombre (A a Z)",
            Sort::HiredFirst => "Fecha de ingreso (más antigua primero)",
            Sort::HiredLast => "Fecha de ingreso (más nueva primero)",
        }
    }
}

/// What the page's URL says: `q` (the search) and `orden` (the sort, as
/// sent: an unknown one reaches the server, which refuses it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeopleQuery {
    /// As typed (the server trims it).
    pub search: String,
    /// The sort's slug as the URL's `orden` brought it, empty without one:
    /// read it through [`Self::sort`] (what it means) or [`Self::input`]
    /// (what is sent).
    pub sort_slug: String,
}

impl PeopleQuery {
    /// The query of the page's URL.
    pub fn from_params(params: &ParamsMap) -> Self {
        Self {
            search: params.get_str(SEARCH).unwrap_or_default().to_owned(),
            sort_slug: params.get_str(SORT).unwrap_or_default().to_owned(),
        }
    }

    /// The slug asked for: the `orden` of the URL, or the name's without
    /// one (the one place the default is decided).
    fn requested(&self) -> &str {
        match self.sort_slug.trim() {
            "" => Sort::Name.slug(),
            slug => slug,
        }
    }

    /// The sort asked for, when the server knows it.
    pub fn sort(&self) -> Option<Sort> {
        Sort::parse(self.requested())
    }

    /// The page with this query: the search when there is one, the sort
    /// when it is not the name.
    pub fn href(&self) -> String {
        let mut pairs = Vec::new();
        let search = self.search.trim();
        if !search.is_empty() {
            pairs.push(format!("{SEARCH}={}", encoded(search)));
        }
        if self.sort() != Some(Sort::Name) {
            pairs.push(format!("{SORT}={}", encoded(self.requested())));
        }
        if pairs.is_empty() {
            PAGE_HREF.to_owned()
        } else {
            format!("{PAGE_HREF}?{}", pairs.join("&"))
        }
    }

    /// This query sorted by `sort`.
    pub fn sorted(&self, sort: Sort) -> Self {
        Self {
            search: self.search.clone(),
            sort_slug: sort.slug().to_owned(),
        }
    }

    /// What the server is asked for: the sort as the URL says it (the name
    /// without one).
    pub fn input(&self) -> PeopleInput {
        PeopleInput {
            search: self.search.clone(),
            sort_slug: self.requested().to_owned(),
        }
    }
}

/// The search and the sort as the server receives them (checked there).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PeopleInput {
    pub search: String,
    /// A [`Sort::slug`].
    pub sort_slug: String,
}

/// Where a page starts: right after the row with this sort key (the name
/// or the hire date, then the id).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PeopleCursor {
    pub first_name: String,
    pub last_name: String,
    pub hire_date: NaiveDate,
    pub id: Uuid,
}

/// One person of the directory: the public data of S6 it shows, and
/// nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonRow {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Empty when the legajo has none.
    pub position: String,
    pub area: Option<String>,
    pub email: String,
    pub hire_date: NaiveDate,
}

impl PersonRow {
    /// "Nombre Apellido".
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    /// The page that follows this row starts here.
    pub fn cursor(&self) -> PeopleCursor {
        PeopleCursor {
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            hire_date: self.hire_date,
            id: self.id,
        }
    }
}

/// One page of the directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeoplePage {
    /// At most [`PAGE_SIZE`], in the order asked for.
    pub rows: Vec<PersonRow>,
    /// Every person the search keeps, when this page was read.
    pub total: u64,
    /// Where the next page starts; `None` when this one is the last (what
    /// ends the list, never a comparison with `total`).
    pub next: Option<PeopleCursor>,
}

/// One page of the directory of the caller's company: the first rows, or
/// those right after `after`.
#[server(input = Json)]
pub async fn list_people(
    filter: PeopleInput,
    after: Option<PeopleCursor>,
) -> Result<PeoplePage, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, grants) = require(Permission::Directory).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "people_directory",
        user.tenant_id,
        ssr::page(&pool, &user, &grants, &filter, after).await,
    )
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use chrono::NaiveDate;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{PeopleCursor, PeopleInput, PeoplePage, PersonRow, Sort, PAGE_SIZE, UNKNOWN_SORT};
    use crate::auth::AuthUser;
    use crate::employees::users::ssr::literal;
    use crate::employees::users::{MAX_SEARCH_CHARS, SEARCH_TOO_LONG};
    use crate::permissions::ssr::Grants;
    use crate::permissions::Permission;
    use leptos::prelude::ServerFnError;

    /// The search and the sort once checked.
    struct Filter {
        /// The `ILIKE` pattern of the search, `None` without one.
        pattern: Option<String>,
        sort: Sort,
    }

    /// `input` checked, or the refusal.
    fn check(input: &PeopleInput) -> Result<Filter, &'static str> {
        let search = input.search.trim();
        if search.chars().count() > MAX_SEARCH_CHARS {
            return Err(SEARCH_TOO_LONG);
        }
        let sort = Sort::parse(&input.sort_slug).ok_or(UNKNOWN_SORT)?;
        Ok(Filter {
            pattern: (!search.is_empty()).then(|| format!("%{}%", literal(search))),
            sort,
        })
    }

    /// The active legajos of company `$1` the search `$2` keeps, with the
    /// directory's columns only. Names compare with the ICU collation, so
    /// "Á" sorts with "A" and case does not split the alphabet whatever the
    /// database's own collation is.
    const KEPT: &str = "\
        SELECT e.id, e.first_name, e.last_name, e.position, d.name AS area, e.email, e.hire_date \
        FROM employees e \
        LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
        WHERE e.tenant_id = $1 AND e.status = 'active' \
          AND ($2::text IS NULL \
               OR (e.first_name || ' ' || e.last_name) ILIKE $2 \
               OR (e.last_name || ' ' || e.first_name) ILIKE $2 \
               OR e.email ILIKE $2)";

    /// The rows after the cursor (`$3` first name, `$4` last name, `$5`
    /// hire date, `$6` id; none when `$6` is NULL) and their order.
    const fn order(sort: Sort) -> &'static str {
        match sort {
            Sort::Name => {
                " AND ($6::uuid IS NULL \
                   OR (e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id) \
                    > ($3::text COLLATE \"und-x-icu\", $4::text COLLATE \"und-x-icu\", $6::uuid)) \
                 ORDER BY e.first_name COLLATE \"und-x-icu\", e.last_name COLLATE \"und-x-icu\", e.id"
            }
            Sort::HiredFirst => {
                " AND ($6::uuid IS NULL OR (e.hire_date, e.id) > ($5::date, $6::uuid)) \
                 ORDER BY e.hire_date, e.id"
            }
            Sort::HiredLast => {
                " AND ($6::uuid IS NULL OR (e.hire_date, e.id) < ($5::date, $6::uuid)) \
                 ORDER BY e.hire_date DESC, e.id DESC"
            }
        }
    }

    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        first_name: String,
        last_name: String,
        position: String,
        area: Option<String>,
        email: String,
        hire_date: NaiveDate,
    }

    /// The page of `input` (the first, or the one right after `after`)
    /// for `actor`, whose grants are `grants`, in their company.
    pub async fn page(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        input: &PeopleInput,
        after: Option<PeopleCursor>,
    ) -> Result<PeoplePage, ServerFnError> {
        grants.check(Permission::Directory)?;
        let filter = check(input).map_err(ServerFnError::new)?;
        let tenant_id = actor.tenant_id;
        // The rows and the total of one snapshot: a person joining or
        // leaving between the two reads moves neither.
        let mut tx = pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        // One row more than a page says whether a next page exists.
        let mut rows = sqlx::query_as::<_, Row>(&format!("{KEPT}{} LIMIT $7", order(filter.sort)))
            .bind(tenant_id)
            .bind(&filter.pattern)
            .bind(after.as_ref().map(|after| after.first_name.as_str()))
            .bind(after.as_ref().map(|after| after.last_name.as_str()))
            .bind(after.as_ref().map(|after| after.hire_date))
            .bind(after.as_ref().map(|after| after.id))
            .bind(PAGE_SIZE + 1)
            .fetch_all(&mut *tx)
            .await?;
        let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM ({KEPT}) kept"))
            .bind(tenant_id)
            .bind(&filter.pattern)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        let more = rows.len() > PAGE_SIZE as usize;
        rows.truncate(PAGE_SIZE as usize);
        let rows: Vec<PersonRow> = rows
            .into_iter()
            .map(|row| PersonRow {
                id: row.id,
                first_name: row.first_name,
                last_name: row.last_name,
                position: row.position,
                area: row.area,
                email: row.email,
                hire_date: row.hire_date,
            })
            .collect();
        let next = if more {
            rows.last().map(PersonRow::cursor)
        } else {
            None
        };
        Ok(PeoplePage {
            rows,
            total: total.max(0) as u64,
            next,
        })
    }
}

#[cfg(all(test, feature = "ssr"))]
mod profile_tests;
#[cfg(all(test, feature = "ssr"))]
pub(crate) mod tests;

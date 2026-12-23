//! The user list of the admin console (S1 and S2 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T2 and T3;
//! `design/usuarios-roles-ajustes/01-usuarios-lista.html`): one listing,
//! filtered, searched, sorted and paginated on the server, its filters'
//! options, and the CSV of the padrón with the same filters.
//!
//! Every row is a legajo of the admin's company, with the state the list
//! shows (migration 0039):
//!
//! - [`UserState::Inactive`] (Desactivado): the legajo is inactive;
//! - [`UserState::NotSignedIn`] (Sin ingresar): it is active and has an
//!   account that never signed in;
//! - [`UserState::Active`] (Activo): any other active legajo (its account
//!   signed in at least once, or it has no account).
//!
//! Each row also says whether the legajo has an account and how the
//! invitation link stored for it stands ([`Invitation`]): what its menu
//! offers (T10b, [`super::access_page`]).
//!
//! The date of the state is when it started, in the company's zone: the
//! deactivation for a deactivated legajo; the last change of status (its
//! creation or its reactivation) for one without a sign-in; the later of
//! that change and the first sign-in for an active one.
//!
//! The URL holds the search and the filters ([`UsersQuery`]): `buscar`, and
//! the repeated keys `estado`, `area`, `puesto` and `sede` (a puesto or a
//! sede is a name of its catalogue, so it may hold a comma). The list and the
//! CSV read the same filters and go through the same query, sorted by
//! creation, newest first. Only RR.HH. (the admin role) reads them, always
//! inside its company.
//!
//! "Cargar más" asks for the rows after the last one shown ([`UsersCursor`],
//! keyset on the sort key): a person created or leaving the filter
//! meanwhile moves no row from one page to the next. The CSV refuses an
//! `estado` or an `area` its URL cannot mean (like the list's server
//! function), and carries up to [`MAX_CSV_ROWS`] people.

use chrono::{DateTime, NaiveDate, Utc};
use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use leptos_router::params::ParamsMap;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ui::StatusTone;

/// The page of the list.
pub const PAGE_HREF: &str = crate::shell::ADMIN_USERS_ROUTE;
/// The CSV of the padrón, with the list's filters.
pub const EXPORT_PATH: &str = "/admin/usuarios.csv";
/// Rows per page of the list ("Cargar más" asks for the next ones).
pub const PAGE_SIZE: i64 = 10;
/// The longest search, in characters.
pub const MAX_SEARCH_CHARS: usize = 100;
/// The most áreas one filter takes.
pub const MAX_AREAS: usize = 50;
/// The most puestos one filter takes.
pub const MAX_POSITIONS: usize = 50;
/// The longest puesto of the filter, in characters.
pub const MAX_POSITION_CHARS: usize = 200;
/// The most sedes one filter takes.
pub const MAX_LOCATIONS: usize = 50;
/// The longest sede of the filter, in characters.
pub const MAX_LOCATION_CHARS: usize = 200;
/// The most people one CSV carries. The file is built in memory for one
/// request: 10.000 rows are about 1,5 MB, more than any company Nexo is
/// sized for has today, and the cap keeps one download from holding the
/// server for an unbounded time. Above it the filters narrow the file.
pub const MAX_CSV_ROWS: usize = 10_000;
/// The value of the área filter for the legajos without área.
pub const NO_AREA: &str = "sin-area";

/// A reader who is not RR.HH.
pub const DENIED: &str = "No tenés permisos para esta acción.";
/// A search over [`MAX_SEARCH_CHARS`].
pub const SEARCH_TOO_LONG: &str = "La búsqueda puede tener hasta 100 caracteres.";
/// A state that is not one of [`UserState::ALL`].
pub const UNKNOWN_STATE: &str = "El estado elegido no existe.";
/// More states than exist.
pub const TOO_MANY_STATES: &str = "Podés filtrar por hasta 3 estados.";
/// An área that is not an id nor [`NO_AREA`].
pub const UNKNOWN_AREA: &str = "El área elegida no existe.";
/// More than [`MAX_AREAS`] áreas.
pub const TOO_MANY_AREAS: &str = "Podés filtrar por hasta 50 áreas.";
/// More than [`MAX_POSITIONS`] puestos.
pub const TOO_MANY_POSITIONS: &str = "Podés filtrar por hasta 50 puestos.";
/// A puesto over [`MAX_POSITION_CHARS`].
pub const POSITION_TOO_LONG: &str = "Cada puesto del filtro puede tener hasta 200 caracteres.";
/// More than [`MAX_LOCATIONS`] sedes.
pub const TOO_MANY_LOCATIONS: &str = "Podés filtrar por hasta 50 sedes.";
/// A sede over [`MAX_LOCATION_CHARS`].
pub const LOCATION_TOO_LONG: &str = "Cada sede del filtro puede tener hasta 200 caracteres.";
/// A CSV over [`MAX_CSV_ROWS`].
pub const CSV_TOO_MANY: &str = "La descarga puede tener hasta 10.000 personas. \
    Usá los filtros o la búsqueda para achicarla y probá de nuevo.";

const SEARCH: &str = "buscar";
const STATE: &str = "estado";
const AREA: &str = "area";
const POSITION: &str = "puesto";
const LOCATION: &str = "sede";

/// The state of a person in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UserState {
    /// Activo.
    Active,
    /// Sin ingresar.
    NotSignedIn,
    /// Desactivado.
    Inactive,
}

impl UserState {
    /// Every state, in the filter's order.
    pub const ALL: [UserState; 3] = [
        UserState::Active,
        UserState::NotSignedIn,
        UserState::Inactive,
    ];

    /// Its value in the URL and in the query.
    pub const fn slug(self) -> &'static str {
        match self {
            UserState::Active => "activo",
            UserState::NotSignedIn => "sin-ingresar",
            UserState::Inactive => "desactivado",
        }
    }

    /// Its name on screen and in the CSV.
    pub const fn label(self) -> &'static str {
        match self {
            UserState::Active => "Activo",
            UserState::NotSignedIn => "Sin ingresar",
            UserState::Inactive => "Desactivado",
        }
    }

    /// The colour of its pill.
    pub const fn tone(self) -> StatusTone {
        match self {
            UserState::Active => StatusTone::Success,
            UserState::NotSignedIn => StatusTone::Warning,
            UserState::Inactive => StatusTone::Neutral,
        }
    }

    /// The state of a slug, if it is one of [`UserState::ALL`].
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        Self::ALL.into_iter().find(|state| state.slug() == raw)
    }
}

/// Everything the URL says: the search and the filters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsersQuery {
    /// As typed (the server trims it).
    pub search: String,
    pub states: Vec<UserState>,
    /// Área ids (lowercase, hyphenated) and [`NO_AREA`].
    pub areas: Vec<String>,
    /// Puestos, trimmed.
    pub positions: Vec<String>,
    /// Sedes, trimmed.
    pub locations: Vec<String>,
}

/// `values` without blanks nor repeats, in order.
fn distinct(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for value in values {
        if !value.is_empty() && !kept.contains(&value) {
            kept.push(value);
        }
    }
    kept
}

/// `value` for a URL: letters, digits, `-`, `.`, `_` and `~` as they are,
/// every other byte percent-encoded (the same text on the server and in
/// the browser).
pub fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// The parameters of a raw query string (`a=1&b=2`), each value decoded
/// once like the router decodes the page's URL (`+` is a space), a
/// repeated key keeping every value.
pub fn params(raw: &str) -> ParamsMap {
    let mut params = ParamsMap::new();
    for pair in raw.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = leptos_router::location::Url::unescape(&key.replace('+', " "));
        // `insert` decodes the value itself.
        params.insert(key, value.replace('+', "%20"));
    }
    params
}

impl UsersQuery {
    /// The query of the page's URL: values it does not know are dropped.
    pub fn from_params(params: &ParamsMap) -> Self {
        let all = |key: &str| params.get_all(key).unwrap_or_default();
        let states = {
            let mut states = Vec::new();
            for state in all(STATE).iter().filter_map(|raw| UserState::parse(raw)) {
                if !states.contains(&state) {
                    states.push(state);
                }
            }
            states
        };
        let areas = distinct(all(AREA).into_iter().filter_map(|raw| {
            let raw = raw.trim();
            if raw == NO_AREA {
                Some(NO_AREA.to_owned())
            } else {
                Uuid::parse_str(raw).ok().map(|id| id.to_string())
            }
        }));
        let names = |key: &str| distinct(all(key).into_iter().map(|raw| raw.trim().to_owned()));
        Self {
            search: params.get_str(SEARCH).unwrap_or_default().to_owned(),
            states,
            areas,
            positions: names(POSITION),
            locations: names(LOCATION),
        }
    }

    /// The parameters of the URL, in a fixed order, the empty ones left out.
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        for state in &self.states {
            pairs.push((STATE, state.slug().to_owned()));
        }
        for area in &self.areas {
            pairs.push((AREA, area.clone()));
        }
        for position in &self.positions {
            pairs.push((POSITION, position.clone()));
        }
        for location in &self.locations {
            pairs.push((LOCATION, location.clone()));
        }
        if !self.search.trim().is_empty() {
            pairs.push((SEARCH, self.search.trim().to_owned()));
        }
        pairs
    }

    fn query_string(&self) -> String {
        let pairs: Vec<String> = self
            .pairs()
            .into_iter()
            .map(|(key, value)| format!("{key}={}", encoded(&value)))
            .collect();
        if pairs.is_empty() {
            String::new()
        } else {
            format!("?{}", pairs.join("&"))
        }
    }

    /// The list with this query.
    pub fn href(&self) -> String {
        format!("{PAGE_HREF}{}", self.query_string())
    }

    /// The CSV with this query.
    pub fn export_href(&self) -> String {
        format!("{EXPORT_PATH}{}", self.query_string())
    }

    /// Whether a search or a filter is on.
    pub fn narrowed(&self) -> bool {
        !self.search.trim().is_empty()
            || !self.states.is_empty()
            || !self.areas.is_empty()
            || !self.positions.is_empty()
            || !self.locations.is_empty()
    }

    /// What the server is asked for.
    pub fn input(&self) -> UsersInput {
        UsersInput {
            search: self.search.clone(),
            states: self.states.iter().map(|s| s.slug().to_owned()).collect(),
            areas: self.areas.clone(),
            positions: self.positions.clone(),
            locations: self.locations.clone(),
        }
    }
}

/// What a URL asks the server for, as it says it: unlike
/// [`UsersQuery::from_params`] (the page, which drops what it cannot mean),
/// every `estado` and `area` goes to the server, which refuses an unknown
/// one, so a download never carries more than was asked.
pub fn input_as_sent(params: &ParamsMap) -> UsersInput {
    let all = |key: &str| params.get_all(key).unwrap_or_default();
    UsersInput {
        states: all(STATE),
        areas: all(AREA),
        ..UsersQuery::from_params(params).input()
    }
}

/// The search and the filters as the server receives them (checked there).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UsersInput {
    pub search: String,
    /// [`UserState::slug`]s.
    pub states: Vec<String>,
    /// Área ids and [`NO_AREA`].
    pub areas: Vec<String>,
    pub positions: Vec<String>,
    /// None when the caller does not send them (a page loaded before the
    /// filter existed).
    #[serde(default)]
    pub locations: Vec<String>,
}

/// Where a page of the list starts: right after the row with this sort
/// key (creation, then id, both newest first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct UsersCursor {
    pub created_at: DateTime<Utc>,
    pub id: Uuid,
}

/// One row of the list and of the CSV.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRow {
    pub id: Uuid,
    /// When the legajo was created (the sort key, with the id).
    pub created_at: DateTime<Utc>,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub area: Option<String>,
    pub position: String,
    pub hire_date: NaiveDate,
    /// The day the legajo was created, in the company's zone.
    pub created_on: NaiveDate,
    pub state: UserState,
    /// The day its state started, in the company's zone.
    pub state_since: NaiveDate,
    /// Whether the legajo has one account to sign in with: exactly one,
    /// what the access links need (a legajo with several gets no link).
    pub has_account: bool,
    /// The invitation link of its account, when one is stored (T10b).
    pub invitation: Option<Invitation>,
}

/// The invitation link stored for an account (S3 of
/// `odd/tasks/usuarios-roles-ajustes.md`): when it stops working, in the
/// company's zone, and whether it already did at the instant of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Invitation {
    pub expires_on: NaiveDate,
    pub expired: bool,
}

impl UserRow {
    /// "Nombre Apellido".
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    /// The page that follows this row starts here.
    pub fn cursor(&self) -> UsersCursor {
        UsersCursor {
            created_at: self.created_at,
            id: self.id,
        }
    }
}

/// One page of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsersPage {
    /// At most [`PAGE_SIZE`], newest first.
    pub rows: Vec<UserRow>,
    /// Every row the search and the filters keep.
    pub total: u64,
    /// The company's day (the CSV's name).
    pub today: NaiveDate,
}

/// One option of the Área, Puesto or Sede filter, with how many legajos of the
/// company have it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facet {
    /// What goes to the URL.
    pub value: String,
    pub label: String,
    pub count: u64,
}

/// The options of the Área, Puesto and Sede filters.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterOptions {
    pub areas: Vec<Facet>,
    pub positions: Vec<Facet>,
    pub locations: Vec<Facet>,
}

/// The name of the CSV downloaded on `today`.
pub fn filename(today: NaiveDate) -> String {
    format!("usuarios-{}.csv", today.format("%Y-%m-%d"))
}

/// The CSV of `rows`: a UTF-8 BOM, the header, one line per row, CRLF line
/// ends, dates `dd/mm/aaaa`, every field through the product's CSV helper
/// ([`crate::vacaciones::team::csv_field`]: quotes and formula guard).
pub fn csv(rows: &[UserRow]) -> String {
    let mut out = String::from("\u{FEFF}");
    push_row(
        &mut out,
        &[
            "Nombre",
            "Apellido",
            "Email",
            "Área",
            "Puesto",
            "Fecha de ingreso",
            "Fecha de creación",
            "Estado",
            "Fecha del estado",
        ]
        .map(str::to_owned),
    );
    let date = |day: NaiveDate| day.format("%d/%m/%Y").to_string();
    for row in rows {
        push_row(
            &mut out,
            &[
                row.first_name.clone(),
                row.last_name.clone(),
                row.email.clone(),
                row.area.clone().unwrap_or_default(),
                row.position.clone(),
                date(row.hire_date),
                date(row.created_on),
                row.state.label().to_owned(),
                date(row.state_since),
            ],
        );
    }
    out
}

/// One CSV line, every field escaped and guarded, CRLF ended.
fn push_row(out: &mut String, fields: &[String]) {
    let line: Vec<String> = fields
        .iter()
        .map(|field| crate::vacaciones::team::csv_field(field))
        .collect();
    out.push_str(&line.join(","));
    out.push_str("\r\n");
}

/// One page of the list (RR.HH. only): the first rows, or those right
/// after `after`.
#[server(input = Json)]
pub async fn list_users(
    filter: UsersInput,
    after: Option<UsersCursor>,
) -> Result<UsersPage, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersView).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "users_list",
        user.tenant_id,
        ssr::page_at(&pool, &user, &filter, after, chrono::Utc::now()).await,
    )
}

/// The options of the Área, Puesto and Sede filters (RR.HH. only).
#[server]
pub async fn user_filters() -> Result<FilterOptions, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::UsersView).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "users_filters",
        user.tenant_id,
        ssr::filters(&pool, &user).await,
    )
}

// ---------------------------------------------------------------------------
// The server side and the CSV route
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use axum::body::Body;
    use axum::http::{
        header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE},
        HeaderMap, StatusCode,
    };
    use axum::response::Response;
    use axum_extra::extract::CookieJar;
    use chrono::{DateTime, NaiveDate, Utc};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::auth::ssr::{session_user_by_token, SESSION_COOKIE};
    use crate::auth::AuthUser;
    use crate::leaves::failures::{masked, UNEXPECTED_FAILURE};
    use crate::permissions::{ssr::AdminOnly, Permission};

    /// A CSV ready to send.
    #[derive(Debug)]
    pub struct CsvExport {
        pub filename: String,
        pub body: String,
    }

    /// The search and the filters once checked.
    struct Filter {
        /// The `ILIKE` pattern of the search, `None` without one.
        pattern: Option<String>,
        states: Vec<String>,
        areas: Vec<Uuid>,
        no_area: bool,
        positions: Vec<String>,
        locations: Vec<String>,
    }

    /// `text` as a literal inside an `ILIKE` pattern (`\` is the escape).
    pub fn literal(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, '\\' | '%' | '_') {
                out.push('\\');
            }
            out.push(c);
        }
        out
    }

    /// `input` checked against the bounds, or the refusal.
    fn check(input: &UsersInput) -> Result<Filter, &'static str> {
        let search = input.search.trim();
        if search.chars().count() > MAX_SEARCH_CHARS {
            return Err(SEARCH_TOO_LONG);
        }
        if input.states.len() > UserState::ALL.len() {
            return Err(TOO_MANY_STATES);
        }
        let mut states = Vec::new();
        for raw in &input.states {
            let state = UserState::parse(raw).ok_or(UNKNOWN_STATE)?;
            states.push(state.slug().to_owned());
        }
        if input.areas.len() > MAX_AREAS {
            return Err(TOO_MANY_AREAS);
        }
        let mut areas = Vec::new();
        let mut no_area = false;
        for raw in &input.areas {
            let raw = raw.trim();
            if raw == NO_AREA {
                no_area = true;
            } else {
                areas.push(Uuid::parse_str(raw).map_err(|_| UNKNOWN_AREA)?);
            }
        }
        if input.positions.len() > MAX_POSITIONS {
            return Err(TOO_MANY_POSITIONS);
        }
        let mut positions = Vec::new();
        for raw in &input.positions {
            let position = raw.trim();
            if position.chars().count() > MAX_POSITION_CHARS {
                return Err(POSITION_TOO_LONG);
            }
            positions.push(position.to_owned());
        }
        if input.locations.len() > MAX_LOCATIONS {
            return Err(TOO_MANY_LOCATIONS);
        }
        let mut locations = Vec::new();
        for raw in &input.locations {
            let location = raw.trim();
            if location.chars().count() > MAX_LOCATION_CHARS {
                return Err(LOCATION_TOO_LONG);
            }
            locations.push(location.to_owned());
        }
        Ok(Filter {
            pattern: (!search.is_empty()).then(|| format!("%{}%", literal(search))),
            states,
            areas,
            no_area,
            positions,
            locations,
        })
    }

    /// The legajos of company `$1` with their state and dates in zone
    /// `$2`, as `people`: the one statement of the rules of the state, read
    /// by the list ([`FILTERED`]) and by one legajo ([`ONE`]).
    macro_rules! people {
        () => {
            "\
        WITH people AS ( \
            SELECT e.id, e.first_name, e.last_name, e.email, d.id AS department_id, \
                   d.name AS area, e.position, e.location, e.hire_date, e.created_at, \
                   (e.created_at AT TIME ZONE $2)::date AS created_on, \
                   CASE WHEN e.status = 'inactive' THEN 'desactivado' \
                        WHEN a.accounts > 0 AND a.first_sign_in IS NULL THEN 'sin-ingresar' \
                        ELSE 'activo' END AS state, \
                   (CASE WHEN e.status = 'inactive' THEN e.status_changed_at \
                         ELSE GREATEST(e.status_changed_at, a.first_sign_in) END \
                    AT TIME ZONE $2)::date AS state_since, \
                   a.accounts = 1 AS has_account, \
                   i.expires_at AS invitation_expires_at, \
                   (i.expires_at AT TIME ZONE $2)::date AS invitation_expires_on \
            FROM employees e \
            LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
            CROSS JOIN LATERAL ( \
                SELECT count(*) AS accounts, min(u.first_sign_in_at) AS first_sign_in \
                FROM users u WHERE u.tenant_id = e.tenant_id AND u.employee_id = e.id \
            ) a \
            CROSS JOIN LATERAL ( \
                SELECT min(l.expires_at) AS expires_at FROM access_links l \
                JOIN users u ON u.id = l.user_id AND u.tenant_id = l.tenant_id \
                WHERE u.tenant_id = e.tenant_id AND u.employee_id = e.id \
                  AND l.purpose = 'invitation' \
            ) i \
            WHERE e.tenant_id = $1 \
        ) "
        };
    }

    /// The legajos of `people` kept by the search `$3` and the filters
    /// `$4` (states), `$5` and `$6` (áreas and "sin área"), `$7`
    /// (puestos) and `$8` (sedes).
    const FILTERED: &str = concat!(
        people!(),
        "SELECT p.* FROM people p \
        WHERE ($3::text IS NULL \
               OR (p.first_name || ' ' || p.last_name) ILIKE $3 \
               OR (p.last_name || ' ' || p.first_name) ILIKE $3 \
               OR p.email ILIKE $3) \
          AND (cardinality($4::text[]) = 0 OR p.state = ANY($4::text[])) \
          AND ((cardinality($5::uuid[]) = 0 AND NOT $6) \
               OR p.department_id = ANY($5::uuid[]) \
               OR ($6 AND p.department_id IS NULL)) \
          AND (cardinality($7::text[]) = 0 OR p.position = ANY($7::text[])) \
          AND (cardinality($8::text[]) = 0 OR p.location = ANY($8::text[]))"
    );

    /// Legajo `$3` of `people`, whatever the list's search and filters.
    const ONE: &str = concat!(people!(), "SELECT p.* FROM people p WHERE p.id = $3");

    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        created_at: DateTime<Utc>,
        first_name: String,
        last_name: String,
        email: String,
        area: Option<String>,
        position: String,
        hire_date: NaiveDate,
        created_on: NaiveDate,
        state: String,
        state_since: NaiveDate,
        has_account: bool,
        invitation_expires_at: Option<DateTime<Utc>>,
        invitation_expires_on: Option<NaiveDate>,
    }

    impl Row {
        /// The row as the list shows it at instant `now` (an invitation
        /// expired when its expiry is not after `now`, as the link page
        /// decides).
        fn into_user(self, now: DateTime<Utc>) -> UserRow {
            let invitation = self
                .invitation_expires_at
                .zip(self.invitation_expires_on)
                .map(|(at, expires_on)| Invitation {
                    expires_on,
                    expired: at <= now,
                });
            UserRow {
                id: self.id,
                created_at: self.created_at,
                first_name: self.first_name,
                last_name: self.last_name,
                email: self.email,
                area: self.area,
                position: self.position,
                hire_date: self.hire_date,
                created_on: self.created_on,
                // The query only writes the three slugs.
                state: UserState::parse(&self.state).unwrap_or(UserState::Active),
                state_since: self.state_since,
                has_account: self.has_account,
                invitation,
            }
        }
    }

    /// The rows of `filter`, newest first, `limit` of them, from the first
    /// one or right after `after`, as at instant `now`.
    async fn rows(
        pool: &PgPool,
        tenant_id: Uuid,
        zone: &str,
        filter: &Filter,
        limit: i64,
        after: Option<UsersCursor>,
        now: DateTime<Utc>,
    ) -> Result<Vec<UserRow>, ServerFnError> {
        let rows = sqlx::query_as::<_, Row>(&format!(
            "{FILTERED} \
               AND ($9::timestamptz IS NULL OR (p.created_at, p.id) < ($9, $10::uuid)) \
             ORDER BY p.created_at DESC, p.id DESC LIMIT $11"
        ))
        .bind(tenant_id)
        .bind(zone)
        .bind(&filter.pattern)
        .bind(&filter.states)
        .bind(&filter.areas)
        .bind(filter.no_area)
        .bind(&filter.positions)
        .bind(&filter.locations)
        .bind(after.map(|after| after.created_at))
        .bind(after.map(|after| after.id))
        .bind(limit)
        .fetch_all(pool)
        .await?;
        Ok(rows.into_iter().map(|row| row.into_user(now)).collect())
    }

    /// How many rows `filter` keeps.
    async fn count(
        pool: &PgPool,
        tenant_id: Uuid,
        zone: &str,
        filter: &Filter,
    ) -> Result<u64, ServerFnError> {
        let total: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM ({FILTERED}) kept"))
            .bind(tenant_id)
            .bind(zone)
            .bind(&filter.pattern)
            .bind(&filter.states)
            .bind(&filter.areas)
            .bind(filter.no_area)
            .bind(&filter.positions)
            .bind(&filter.locations)
            .fetch_one(pool)
            .await?;
        Ok(total.max(0) as u64)
    }

    /// RR.HH. only: `permission`, which only Administrador holds.
    fn allowed(actor: &AuthUser, permission: AdminOnly) -> Result<(), ServerFnError> {
        permission.check(actor)
    }

    /// The page of `input` (the first, or the one right after `after`),
    /// for `actor` at instant `now`.
    pub async fn page_at(
        pool: &PgPool,
        actor: &AuthUser,
        input: &UsersInput,
        after: Option<UsersCursor>,
        now: DateTime<Utc>,
    ) -> Result<UsersPage, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::UsersView) })?;
        let filter = check(input).map_err(ServerFnError::new)?;
        let zone = crate::leaves::clock::time_zone(pool, actor.tenant_id).await?;
        Ok(UsersPage {
            rows: rows(pool, actor.tenant_id, &zone, &filter, PAGE_SIZE, after, now).await?,
            total: count(pool, actor.tenant_id, &zone, &filter).await?,
            today: crate::leaves::clock::today_at(pool, actor.tenant_id, now).await?,
        })
    }

    /// The row of legajo `id` of `actor`'s company at instant `now`, with
    /// its state as the list shows it (the profile's header, T10d), never
    /// through the list's search, filters or pages; another company's id
    /// is `None`, like an unknown one.
    pub async fn one_at(
        pool: &PgPool,
        actor: &AuthUser,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Option<UserRow>, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::UsersView) })?;
        let zone = crate::leaves::clock::time_zone(pool, actor.tenant_id).await?;
        let row = sqlx::query_as::<_, Row>(ONE)
            .bind(actor.tenant_id)
            .bind(&zone)
            .bind(id)
            .fetch_optional(pool)
            .await?;
        Ok(row.map(|row| row.into_user(now)))
    }

    /// The options of the filters, for `actor`: every área of the company
    /// by name, then "Sin área" when some legajo has none; every position
    /// and every sede of the company's catalogues by name, that name being
    /// the text the legajos with it show, which the filter matches.
    pub async fn filters(pool: &PgPool, actor: &AuthUser) -> Result<FilterOptions, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::UsersView) })?;
        let facets = |rows: Vec<(String, String, i64)>| {
            rows.into_iter()
                .map(|(value, label, count)| Facet {
                    value,
                    label,
                    count: count.max(0) as u64,
                })
                .collect::<Vec<_>>()
        };
        let mut areas = facets(
            sqlx::query_as(
                "SELECT d.id::text, d.name, count(e.id) FROM departments d \
                 LEFT JOIN employees e ON e.department_id = d.id AND e.tenant_id = d.tenant_id \
                 WHERE d.tenant_id = $1 GROUP BY d.id, d.name ORDER BY d.name, d.id",
            )
            .bind(actor.tenant_id)
            .fetch_all(pool)
            .await?,
        );
        let without: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM employees e WHERE e.tenant_id = $1 AND NOT EXISTS \
             (SELECT 1 FROM departments d WHERE d.id = e.department_id AND d.tenant_id = e.tenant_id)",
        )
        .bind(actor.tenant_id)
        .fetch_one(pool)
        .await?;
        if without > 0 {
            areas.push(Facet {
                value: NO_AREA.to_owned(),
                label: "Sin área".to_owned(),
                count: without as u64,
            });
        }
        let positions = facets(
            sqlx::query_as(
                "SELECT p.name, p.name, count(e.id) FROM positions p \
                 LEFT JOIN employees e ON e.position_id = p.id AND e.tenant_id = p.tenant_id \
                 WHERE p.tenant_id = $1 GROUP BY p.id, p.name ORDER BY p.name, p.id",
            )
            .bind(actor.tenant_id)
            .fetch_all(pool)
            .await?,
        );
        let locations = facets(
            sqlx::query_as(
                "SELECT l.name, l.name, count(e.id) FROM locations l \
                 LEFT JOIN employees e ON e.location_id = l.id AND e.tenant_id = l.tenant_id \
                 WHERE l.tenant_id = $1 GROUP BY l.id, l.name ORDER BY l.name, l.id",
            )
            .bind(actor.tenant_id)
            .fetch_all(pool)
            .await?,
        );
        Ok(FilterOptions {
            areas,
            positions,
            locations,
        })
    }

    /// The CSV of `input` (every page), for `actor` at instant `now`;
    /// refused over [`MAX_CSV_ROWS`] people.
    pub async fn export_at(
        pool: &PgPool,
        actor: &AuthUser,
        input: &UsersInput,
        now: DateTime<Utc>,
    ) -> Result<CsvExport, ServerFnError> {
        allowed(actor, const { AdminOnly::new(Permission::UsersExport) })?;
        let filter = check(input).map_err(ServerFnError::new)?;
        let zone = crate::leaves::clock::time_zone(pool, actor.tenant_id).await?;
        // One more than the cap tells a file over it without counting.
        let over = MAX_CSV_ROWS as i64 + 1;
        let rows = rows(pool, actor.tenant_id, &zone, &filter, over, None, now).await?;
        if rows.len() > MAX_CSV_ROWS {
            return Err(ServerFnError::new(CSV_TOO_MANY));
        }
        let today = crate::leaves::clock::today_at(pool, actor.tenant_id, now).await?;
        Ok(CsvExport {
            filename: filename(today),
            body: csv(&rows),
        })
    }

    /// The instant of the request: in test builds a fixed `x-test-now`
    /// header can inject it; production always reads the server's clock.
    /// The access links read their instant here too
    /// ([`crate::auth::access`]).
    pub(crate) fn request_now(headers: &HeaderMap) -> DateTime<Utc> {
        #[cfg(test)]
        if let Some(raw) = headers
            .get("x-test-now")
            .and_then(|value| value.to_str().ok())
        {
            if let Ok(now) = DateTime::parse_from_rfc3339(raw) {
                return now.with_timezone(&Utc);
            }
        }
        let _ = headers;
        Utc::now()
    }

    fn text_response(status: StatusCode, message: &str) -> Response {
        Response::builder()
            .status(status)
            .header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Body::from(message.to_owned()))
            .unwrap()
    }

    /// The HTTP handler of [`super::EXPORT_PATH`]: a plain GET with the
    /// session cookie and the list's URL query.
    pub async fn download(
        pool: PgPool,
        headers: HeaderMap,
        jar: CookieJar,
        raw_query: Option<String>,
    ) -> Response {
        const SIGN_IN: &str = "Necesitás iniciar sesión.";
        let Some(token) = jar
            .get(SESSION_COOKIE)
            .map(|cookie| cookie.value().to_owned())
        else {
            return text_response(StatusCode::UNAUTHORIZED, SIGN_IN);
        };
        let user = match session_user_by_token(&pool, &token).await {
            Ok(Some(user)) => user,
            Ok(None) => return text_response(StatusCode::UNAUTHORIZED, SIGN_IN),
            Err(_) => return text_response(StatusCode::INTERNAL_SERVER_ERROR, UNEXPECTED_FAILURE),
        };
        let input = input_as_sent(&params(raw_query.as_deref().unwrap_or_default()));
        let result = masked(
            "users_csv",
            user.tenant_id,
            export_at(&pool, &user, &input, request_now(&headers)).await,
        );
        match result {
            Ok(export) => Response::builder()
                .status(StatusCode::OK)
                .header(CONTENT_TYPE, "text/csv; charset=utf-8")
                .header(
                    CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{}\"", export.filename),
                )
                .header(CACHE_CONTROL, "no-store")
                .body(Body::from(export.body))
                .unwrap(),
            Err(err) => {
                let message = crate::attendance::clock::refusal_text(&err);
                let status = if message == DENIED {
                    StatusCode::FORBIDDEN
                } else if message == UNEXPECTED_FAILURE {
                    StatusCode::INTERNAL_SERVER_ERROR
                } else {
                    StatusCode::BAD_REQUEST
                };
                text_response(status, &message)
            }
        }
    }
}

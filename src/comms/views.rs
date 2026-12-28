//! Who viewed a publication (T9 of `odd/tasks/muro-interaccion.md`; S4 and
//! S9), of the wall or of the news: once per person, and never its author
//! (S12). The page says what was on screen ([`record_views`]). How many
//! there are comes with the feed, for everybody ([`super::PostView::views`]);
//! who they are, only from [`post_readers`], for the author and whoever holds
//! «Moderar el muro».
//!
//! They go in the order they viewed it (`post_views.seq`), never by date:
//! whoever views it while somebody reads the list comes at its end.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How many publications [`record_views`] takes at once.
pub const RECORD_VIEWS_MAX: usize = 50;

/// One person who viewed a publication.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Reader {
    pub id: Uuid,
    pub name: String,
    /// Empty when the legajo has none.
    pub position: String,
    pub area: Option<String>,
    /// Whether the legajo is active: whoever viewed it still did.
    pub active: bool,
}

/// One page of the people who viewed a publication, the first one first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadersPage {
    /// At most [`crate::people::PAGE_SIZE`].
    pub rows: Vec<Reader>,
    /// Everybody who viewed it, whatever is searched.
    pub everyone: u64,
    /// Those the search finds.
    pub total: u64,
    /// Where the next page starts: after the view of this place
    /// (`post_views.seq`). `None`: this is the last one.
    pub next: Option<i64>,
}

impl crate::ui::Page for ReadersPage {
    type Row = Reader;
    type Cursor = i64;

    fn row_id(row: &Reader) -> Uuid {
        row.id
    }

    fn into_parts(self) -> (Vec<Reader>, u64, Option<i64>) {
        (self.rows, self.total, self.next)
    }
}

/// Records that the signed-in person viewed `post_ids`, those they had on
/// screen: at most [`RECORD_VIEWS_MAX`]. What they viewed before, wrote, or
/// may not read is skipped without a word. Reading the feed of each is all it
/// asks for.
#[server]
pub async fn record_views(
    // None is not sent.
    #[server(default)] post_ids: Vec<Uuid>,
) -> Result<(), ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    if post_ids.len() > RECORD_VIEWS_MAX {
        return Err(ServerFnError::new("Son demasiadas publicaciones."));
    }
    let pool = pool().await?;
    let recorded = ssr::record_views_for(&pool, &user, &grants, &post_ids).await;
    crate::leaves::failures::masked("record_views", user.tenant_id, recorded)
}

/// Who viewed a post, a page of them after the place `after`
/// ([`ReadersPage::next`]), of those whose name has `search`: for its author
/// and whoever holds «Moderar el muro» (S9), of what they read.
#[server]
pub async fn post_readers(
    post_id: String,
    search: String,
    after: Option<i64>,
) -> Result<ReadersPage, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::ssr::signed_in;

    let (user, grants) = signed_in().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    let readers = ssr::post_readers_for(&pool, &user, &grants, post_id, &search, after).await;
    crate::leaves::failures::masked("post_readers", user.tenant_id, readers)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{Reader, ReadersPage};
    use crate::auth::AuthUser;
    use crate::comms::ssr::{reading, reads, visible_post};
    use crate::comms::NOT_FOUND;
    use crate::employees::users::ssr::literal;
    use crate::employees::users::{MAX_SEARCH_CHARS, SEARCH_TOO_LONG};
    use crate::people::PAGE_SIZE;
    use crate::permissions::ssr::{over_company, Grants};
    use crate::permissions::Permission;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// [`super::record_views`] for `actor`, who holds `grants`; only with an
    /// active legajo. The primary key makes it one per person.
    pub async fn record_views_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        posts: &[Uuid],
    ) -> Result<(), ServerFnError> {
        let kinds: Vec<&str> = ["post", "news"]
            .into_iter()
            .filter(|kind| grants.holds(reading(kind)))
            .collect();
        // Locked, so one being deleted is waited for and then is not there,
        // and those who view one at once take their places one after the
        // other: a place is never there before a lower one, which whoever
        // reads the list by pages would miss. In one order, so two requests
        // do not wait for each other.
        sqlx::query(&format!(
            "INSERT INTO post_views (tenant_id, post_id, employee_id) \
             SELECT p.tenant_id, p.id, v.id \
             FROM posts p \
             JOIN employees v ON v.id = $4 AND v.tenant_id = p.tenant_id \
                             AND v.status = 'active' \
             WHERE p.id = ANY($1) AND p.tenant_id = $2 AND p.kind = ANY($5) \
               AND p.author_id <> v.id AND ($3 OR {}) \
             ORDER BY p.id \
             FOR NO KEY UPDATE OF p \
             ON CONFLICT (post_id, employee_id) DO NOTHING",
            reads("$4")
        ))
        .bind(posts)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .bind(&kinds)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// `text`, without its accents.
    fn plain(text: &str) -> String {
        format!("regexp_replace(normalize({text}, NFD), '[\\u0300-\\u036f]', '', 'g')")
    }

    /// The views `v` of the post `$1` of the company `$2`, each with the
    /// legajo `e` it is of; the join only takes those of that company.
    const VIEWS: &str = "FROM post_views v \
        JOIN employees e ON e.id = v.employee_id AND e.tenant_id = v.tenant_id \
        LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
        WHERE v.post_id = $1 AND v.tenant_id = $2";

    /// A reader and their place, which only [`ReadersPage::next`] says.
    #[derive(sqlx::FromRow)]
    struct ReaderRow {
        seq: i64,
        #[sqlx(flatten)]
        reader: Reader,
    }

    /// [`super::post_readers`] for `actor`, who holds `grants`: one they do
    /// not see is refused like one that does not exist, and one they see,
    /// without being its author or moderating, with the permission error.
    pub async fn post_readers_for(
        pool: &PgPool,
        actor: &AuthUser,
        grants: &Grants,
        post_id: Uuid,
        search: &str,
        after: Option<i64>,
    ) -> Result<ReadersPage, ServerFnError> {
        let search = search.trim();
        if search.chars().count() > MAX_SEARCH_CHARS {
            return Err(ServerFnError::new(SEARCH_TOO_LONG));
        }
        let pattern = (!search.is_empty()).then(|| format!("%{}%", literal(search)));
        // The page and the counts of one snapshot.
        let mut tx = pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let found: Option<(String, bool)> = sqlx::query_as(&format!(
            "SELECT p.kind, COALESCE(p.author_id = $4, FALSE) FROM {}",
            visible_post()
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(over_company(actor, Permission::WallView))
        .bind(actor.employee_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((kind, author)) = found else {
            return Err(ServerFnError::new(NOT_FOUND));
        };
        grants.check(reading(&kind))?;
        if !author {
            grants.check(Permission::WallModerate)?;
        }
        let named = format!(
            "($3::text IS NULL \
              OR {} ILIKE {pattern} \
              OR {} ILIKE {pattern})",
            plain("e.first_name || ' ' || e.last_name"),
            plain("e.last_name || ' ' || e.first_name"),
            pattern = plain("$3"),
        );
        let (everyone, total): (i64, i64) = sqlx::query_as(&format!(
            "SELECT count(*), count(*) FILTER (WHERE {named}) {VIEWS}"
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(&pattern)
        .fetch_one(&mut *tx)
        .await?;
        // One row more says whether a next page exists.
        let mut rows = sqlx::query_as::<_, ReaderRow>(&format!(
            "SELECT v.seq, e.id, (e.first_name || ' ' || e.last_name) AS name, e.position, \
                    d.name AS area, e.status = 'active' AS active \
             {VIEWS} AND {named} AND ($4::bigint IS NULL OR v.seq > $4) \
             ORDER BY v.seq LIMIT $5"
        ))
        .bind(post_id)
        .bind(actor.tenant_id)
        .bind(&pattern)
        .bind(after)
        .bind(PAGE_SIZE + 1)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let more = rows.len() > PAGE_SIZE as usize;
        rows.truncate(PAGE_SIZE as usize);
        let next = rows.last().filter(|_| more).map(|last| last.seq);
        Ok(ReadersPage {
            rows: rows.into_iter().map(|row| row.reader).collect(),
            everyone: everyone.max(0) as u64,
            total: total.max(0) as u64,
            next,
        })
    }
}

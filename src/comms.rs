//! Comunicación interna: the social wall (posts, reactions, comments) and
//! the institutional news channel — one `posts` table segmented by
//! `kind`, with department-scoped visibility.
//!
//! Wall posts come from any employee with an active legajo; news is
//! admin-only and can be pinned. Timestamps are rendered server-side
//! (`to_char`): the wasm build has no clock.

use crate::employees::Department;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A comment as shown under a post.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct CommentView {
    pub id: Uuid,
    pub author_name: String,
    pub body: String,
    pub created_label: String,
}

/// A wall post or news item as shown in a feed, with its comments.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct PostView {
    pub id: Uuid,
    pub kind: String,
    pub title: Option<String>,
    pub body: String,
    pub author_name: String,
    /// The author's own department, if any.
    pub author_department: Option<Uuid>,
    /// The department the post is addressed to (`None` = toda la comunidad).
    pub department_name: Option<String>,
    pub pinned: bool,
    pub created_label: String,
    pub reaction_count: i64,
    pub reacted_by_me: bool,
    // Fetched in a second server-side pass; skipped by the row derive.
    #[cfg_attr(feature = "ssr", sqlx(skip))]
    pub comments: Vec<CommentView>,
}

/// The wall feed: kind='post', newest first, for every authenticated
/// user (department posts only reach their own department; admins see
/// everything).
#[server]
pub async fn wall_feed() -> Result<Vec<PostView>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::comms::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    db::feed_for(&pool, &user, "post").await
}

/// The news feed: kind='news', pinned first then newest, for every
/// authenticated user.
#[server]
pub async fn news_feed() -> Result<Vec<PostView>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::comms::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    db::feed_for(&pool, &user, "news").await
}

/// Departments for the composers' audience `<select>`.
#[server]
pub async fn community_departments() -> Result<Vec<Department>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::employees::ssr as legajos;

    require_user().await?;
    let pool = pool().await?;
    legajos::list_departments(&pool).await
}

/// Creates a wall post or a news item. News is admin-only; posts come
/// from any employee with an active legajo. `pinned` only applies to
/// news (ignored for posts).
#[server]
pub async fn create_post(
    kind: String,
    body: String,
    title: Option<String>,
    department_id: Option<String>,
    pinned: Option<String>,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::comms::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    // The composers post the literal kind; anything else never lands.
    let kind = match kind.trim() {
        "post" => "post",
        "news" => "news",
        _ => return Err(ServerFnError::new("Tipo de publicación inválido.")),
    };
    // Optional uuids arrive as strings; empty means "no department".
    let department_id = match department_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        None => None,
        Some(text) => Some(Uuid::parse_str(text).map_err(|_| ServerFnError::new("Id inválido."))?),
    };
    // An unchecked checkbox sends nothing; a checked one sends its value.
    let pinned = matches!(pinned.as_deref(), Some("true") | Some("on"));
    db::create_post_for(&pool, &user, kind, &body, title, department_id, pinned).await
}

/// Toggles the signed-in employee's reaction on a post: insert when
/// absent, delete when present (one reaction per employee per post).
#[server]
pub async fn toggle_reaction(post_id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::comms::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    db::toggle_reaction_for(&pool, &user, post_id).await
}

/// Adds a comment to a post: any authenticated user with an active
/// legajo; the body follows the module-wide non-empty rule.
#[server]
pub async fn add_comment(post_id: String, body: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::comms::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    let Some(post_id) = Uuid::parse_str(post_id.trim()).ok() else {
        return Err(ServerFnError::new("Id inválido."));
    };
    db::add_comment_for(&pool, &user, post_id, &body).await
}

/// Shared Tailwind class for form fields.
const FIELD_CLASS: &str =
    "w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500";

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{CommentView, PostView};
    use crate::auth::{AuthUser, Role};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::BTreeMap;
    use uuid::Uuid;

    /// The shared feed SELECT: a post joined with its author (name + the
    /// author's department) and its audience department. Timestamps are
    /// rendered server-side (the wasm build has no clock).
    const POST_SELECT: &str = "\
        SELECT p.id, p.kind, p.title, p.body, \
               (e.first_name || ' ' || e.last_name) AS author_name, \
               e.department_id AS author_department, \
               d.name AS department_name, \
               p.pinned, \
               to_char(p.created_at, 'DD/MM HH24:MI') AS created_label, \
               (SELECT COUNT(*) FROM post_reactions pr \
                WHERE pr.post_id = p.id)::bigint AS reaction_count, \
               EXISTS(SELECT 1 FROM post_reactions pr \
                      WHERE pr.post_id = p.id AND pr.employee_id = $2) \
                   AS reacted_by_me \
        FROM posts p \
        JOIN employees e ON e.id = p.author_id \
        LEFT JOIN departments d ON d.id = p.department_id";

    /// A comment row with its post id, for grouping (the shared
    /// `CommentView` deliberately omits the post id).
    #[derive(sqlx::FromRow)]
    struct CommentRow {
        post_id: Uuid,
        id: Uuid,
        author_name: String,
        body: String,
        created_label: String,
    }

    /// The feed of one kind: `post` (muro) or `news` (noticias), pinned
    /// first then newest. Community-wide posts reach everyone; a
    /// department post only that department; admins see everything.
    /// Comments ride along: they are visible to everyone who can see
    /// the post.
    pub async fn feed_for(
        pool: &PgPool,
        user: &AuthUser,
        kind: &str,
    ) -> Result<Vec<PostView>, ServerFnError> {
        // The caller's department: without a legajo or department, only
        // community-wide posts remain visible.
        let my_department: Option<Uuid> = match user.employee_id {
            Some(employee_id) => sqlx::query_as::<_, (Option<Uuid>,)>(
                "SELECT department_id FROM employees WHERE id = $1",
            )
            .bind(employee_id)
            .fetch_optional(pool)
            .await?
            .and_then(|(department_id,)| department_id),
            None => None,
        };

        // Admins see every post of the kind; everyone else sees the
        // community plus their own department.
        let visibility_sql = if user.role == Role::Admin {
            ""
        } else {
            " AND (p.department_id IS NULL OR p.department_id = $3)"
        };
        let sql = format!(
            "{POST_SELECT} \
             WHERE p.kind = $1{visibility_sql} \
             ORDER BY p.pinned DESC, p.created_at DESC"
        );
        let mut query = sqlx::query_as::<_, PostView>(&sql)
            .bind(kind)
            .bind(user.employee_id);
        if user.role != Role::Admin {
            query = query.bind(my_department);
        }
        let mut posts = query.fetch_all(pool).await?;
        attach_comments(pool, &mut posts).await?;
        Ok(posts)
    }

    /// Attaches each post's comments, oldest first, in one extra query.
    async fn attach_comments(pool: &PgPool, posts: &mut [PostView]) -> Result<(), ServerFnError> {
        if posts.is_empty() {
            return Ok(());
        }
        let post_ids: Vec<Uuid> = posts.iter().map(|post| post.id).collect();
        let rows = sqlx::query_as::<_, CommentRow>(
            "SELECT c.post_id, c.id, \
                    (e.first_name || ' ' || e.last_name) AS author_name, \
                    c.body, \
                    to_char(c.created_at, 'DD/MM HH24:MI') AS created_label \
             FROM post_comments c \
             JOIN employees e ON e.id = c.author_id \
             WHERE c.post_id = ANY($1) \
             ORDER BY c.post_id, c.created_at",
        )
        .bind(&post_ids)
        .fetch_all(pool)
        .await?;
        let mut by_post: BTreeMap<Uuid, Vec<CommentView>> = BTreeMap::new();
        for row in rows {
            by_post.entry(row.post_id).or_default().push(CommentView {
                id: row.id,
                author_name: row.author_name,
                body: row.body,
                created_label: row.created_label,
            });
        }
        for post in posts.iter_mut() {
            post.comments = by_post.remove(&post.id).unwrap_or_default();
        }
        Ok(())
    }

    /// Creates a post or news item under the module rules: the news
    /// channel is admin-only; every author needs an active legajo;
    /// bodies are non-empty and at most 2000 characters. Pinning only
    /// applies to news.
    pub async fn create_post_for(
        pool: &PgPool,
        actor: &AuthUser,
        kind: &str,
        body: &str,
        title: Option<String>,
        department_id: Option<Uuid>,
        pinned: bool,
    ) -> Result<Uuid, ServerFnError> {
        if !matches!(kind, "post" | "news") {
            return Err(ServerFnError::new("Tipo de publicación inválido."));
        }
        // The institutional channel is admin-only.
        if kind == "news" && actor.role != Role::Admin {
            return Err(ServerFnError::new("No tenés permisos para esta acción."));
        }
        let author_id = active_employee_id(pool, actor).await?;
        let body = validated_body(
            body,
            "La publicación no puede estar vacía.",
            "La publicación no puede superar 2000 caracteres.",
        )?;
        let title = title
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        // The audience department must exist in the actor's organization
        // (friendlier than the FK error).
        if let Some(department_id) = department_id {
            let exists: Option<(Uuid,)> =
                sqlx::query_as("SELECT id FROM departments WHERE id = $1 AND tenant_id = $2")
                    .bind(department_id)
                    .bind(actor.tenant_id)
                    .fetch_optional(pool)
                    .await?;
            if exists.is_none() {
                return Err(ServerFnError::new("Esa área no existe."));
            }
        }
        // Pinning is a news-channel feature; wall posts ignore it.
        let pinned = kind == "news" && pinned;
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO posts \
                 (tenant_id, author_id, kind, title, body, department_id, pinned) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(actor.tenant_id)
        .bind(author_id)
        .bind(kind)
        .bind(&title)
        .bind(&body)
        .bind(department_id)
        .bind(pinned)
        .fetch_one(pool)
        .await?;
        Ok(id)
    }

    /// Toggles the caller's reaction on a post: insert when absent,
    /// delete when present (the (post, employee) primary key makes
    /// duplicates impossible).
    pub async fn toggle_reaction_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
    ) -> Result<(), ServerFnError> {
        // Reactions belong to employees: the column requires the legajo.
        let employee_id = crate::leaves::ssr::linked_employee_id(actor)?;
        ensure_post_exists(pool, post_id).await?;
        let insert = sqlx::query(
            "INSERT INTO post_reactions (tenant_id, post_id, employee_id) \
             VALUES ($1, $2, $3) ON CONFLICT (post_id, employee_id) DO NOTHING",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(employee_id)
        .execute(pool)
        .await?;
        if insert.rows_affected() == 0 {
            sqlx::query(
                "DELETE FROM post_reactions \
                 WHERE post_id = $1 AND employee_id = $2",
            )
            .bind(post_id)
            .bind(employee_id)
            .execute(pool)
            .await?;
        }
        Ok(())
    }

    /// Adds a comment to a post: any authenticated user with an active
    /// legajo; bodies follow the module-wide non-empty rule.
    pub async fn add_comment_for(
        pool: &PgPool,
        actor: &AuthUser,
        post_id: Uuid,
        body: &str,
    ) -> Result<(), ServerFnError> {
        let author_id = active_employee_id(pool, actor).await?;
        let body = validated_body(
            body,
            "El comentario no puede estar vacío.",
            "El comentario no puede superar 2000 caracteres.",
        )?;
        ensure_post_exists(pool, post_id).await?;
        sqlx::query(
            "INSERT INTO post_comments (tenant_id, post_id, author_id, body) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(actor.tenant_id)
        .bind(post_id)
        .bind(author_id)
        .bind(&body)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// The caller's linked employee id, requiring an ACTIVE legajo
    /// (authors and commenters must be current collaborators).
    async fn active_employee_id(pool: &PgPool, user: &AuthUser) -> Result<Uuid, ServerFnError> {
        let Some(employee_id) = user.employee_id else {
            return Err(ServerFnError::new(
                "Tu usuario no tiene un legajo asociado.",
            ));
        };
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM employees WHERE id = $1")
                .bind(employee_id)
                .fetch_optional(pool)
                .await?;
        match status.as_deref() {
            Some("active") => Ok(employee_id),
            Some(_) => Err(ServerFnError::new("Tu legajo no está activo.")),
            None => Err(ServerFnError::new(
                "Tu usuario no tiene un legajo asociado.",
            )),
        }
    }

    /// Rejects a missing post with a friendly error (the FK would only
    /// surface a database message).
    async fn ensure_post_exists(pool: &PgPool, post_id: Uuid) -> Result<(), ServerFnError> {
        let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM posts WHERE id = $1")
            .bind(post_id)
            .fetch_optional(pool)
            .await?;
        if exists.is_none() {
            return Err(ServerFnError::new("La publicación no existe."));
        }
        Ok(())
    }

    /// Trims a body and enforces the module-wide rule: non-empty and at
    /// most 2000 characters (the DB CHECK backs both; character count
    /// matches the database's `length` semantics).
    fn validated_body(body: &str, empty: &str, too_long: &str) -> Result<String, ServerFnError> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return Err(ServerFnError::new(empty));
        }
        if trimmed.chars().count() > 2000 {
            return Err(ServerFnError::new(too_long));
        }
        Ok(trimmed.to_string())
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// The social wall for every role: a composer (community-wide or one
/// department) plus the feed with reactions and comments.
#[component]
pub fn MuroPage() -> impl IntoView {
    // Bumped by every successful write: the branch below re-fetches.
    let refresh = RwSignal::new(0i64);

    view! {
        <crate::auth::WithAuth>
            <div class="max-w-2xl mx-auto">
                <h1 class="text-2xl font-bold">"Muro"</h1>
                <p class="mt-1 mb-4 text-sm text-slate-500">
                    "Compartí con la comunidad: publicaciones, reacciones y comentarios."
                </p>
                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let _version = refresh.get();
                        Suspend::new(async move {
                            let feed = wall_feed().await;
                            let departments = community_departments().await;
                            match (feed, departments) {
                                (Ok(posts), Ok(departments)) => view! {
                                    <div class="space-y-6">
                                        <PostComposer departments refresh/>
                                        <PostFeed posts refresh news=false/>
                                    </div>
                                }
                                .into_any(),
                                (Err(err), _) | (_, Err(err)) => view! {
                                    <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                        {err.to_string()}
                                    </p>
                                }
                                .into_any(),
                            }
                        })
                        .into_any()
                    }}
                </Suspense>
            </div>
        </crate::auth::WithAuth>
    }
}

/// The institutional news channel: everyone reads; admins also get the
/// composer with title, pinning and audience.
#[component]
pub fn NoticiasPage() -> impl IntoView {
    // Bumped by every successful write: the branch below re-fetches.
    let refresh = RwSignal::new(0i64);

    view! {
        <crate::auth::WithAuth>
            <div class="max-w-2xl mx-auto">
                <h1 class="text-2xl font-bold">"Noticias"</h1>
                <p class="mt-1 mb-4 text-sm text-slate-500">
                    "Comunicación institucional: novedades y anuncios de la organización."
                </p>
                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                        let _version = refresh.get();
                        Suspend::new(async move {
                            // The composer exists only for admins.
                            let me = crate::auth::current_user().await.ok().flatten();
                            let is_admin =
                                me.is_some_and(|user| user.role == crate::auth::Role::Admin);
                            let departments = if is_admin {
                                community_departments().await.ok().unwrap_or_default()
                            } else {
                                Vec::new()
                            };
                            match news_feed().await {
                                Ok(posts) => view! {
                                    <div class="space-y-6">
                                        {if is_admin {
                                            view! { <NewsComposer departments refresh/> }.into_any()
                                        } else {
                                            ().into_any()
                                        }}
                                        <PostFeed posts refresh news=true/>
                                    </div>
                                }
                                .into_any(),
                                Err(err) => view! {
                                    <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                        {err.to_string()}
                                    </p>
                                }
                                .into_any(),
                            }
                        })
                        .into_any()
                    }}
                </Suspense>
            </div>
        </crate::auth::WithAuth>
    }
}

/// The wall composer: a body plus the audience select ("Toda la
/// comunidad" or one department).
#[component]
fn PostComposer(departments: Vec<Department>, refresh: RwSignal<i64>) -> impl IntoView {
    let create_action = ServerAction::<CreatePost>::new();
    let create_value = create_action.value();

    // On success, bump `refresh` (the parent branch re-fetches) and clear
    // the value so the same result does not re-trigger.
    Effect::new(move |_| {
        if let Some(Ok(_)) = create_value.get() {
            create_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    view! {
        <div class="rounded-xl border border-slate-200 bg-white p-5">
            <ActionForm action=create_action>
                // The wall always publishes kind='post'.
                <input type="hidden" name="kind" value="post"/>
                <label class="block">
                    <span class="block text-sm font-medium text-slate-700 mb-1">
                        "¿Qué querés compartir?"
                    </span>
                    <textarea
                        name="body"
                        rows="3"
                        required=true
                        class=FIELD_CLASS
                        placeholder="Escribí algo para tu comunidad…"
                    ></textarea>
                </label>
                <div class="mt-3 grid grid-cols-1 sm:grid-cols-2 gap-4">
                    <label class="block">
                        <span class="block text-sm font-medium text-slate-700 mb-1">
                            "Visible para"
                        </span>
                        <select name="department_id" class=FIELD_CLASS>
                            <option value="">"Toda la comunidad"</option>
                            {departments.iter().map(|department| view! {
                                <option value=department.id.to_string()>
                                    {department.name.clone()}
                                </option>
                            }).collect_view()}
                        </select>
                    </label>
                </div>
                <div class="mt-3 flex flex-wrap items-center gap-3">
                    <button
                        type="submit"
                        class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                    >
                        "Publicar"
                    </button>
                    {move || match create_value.get() {
                        Some(Err(ref err)) => view! {
                            <span class="text-sm text-red-600">{err.to_string()}</span>
                        }
                        .into_any(),
                        _ => ().into_any(),
                    }}
                </div>
            </ActionForm>
        </div>
    }
}

/// The admin news composer: title, body, pin checkbox and audience.
#[component]
fn NewsComposer(departments: Vec<Department>, refresh: RwSignal<i64>) -> impl IntoView {
    let create_action = ServerAction::<CreatePost>::new();
    let create_value = create_action.value();

    // Same refresh contract as the wall composer.
    Effect::new(move |_| {
        if let Some(Ok(_)) = create_value.get() {
            create_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    view! {
        <div class="rounded-xl border border-blue-200 bg-white p-5">
            <h2 class="text-lg font-semibold mb-4">"Nueva noticia"</h2>
            <ActionForm action=create_action>
                // The channel always publishes kind='news'.
                <input type="hidden" name="kind" value="news"/>
                <div class="space-y-4">
                    <label class="block">
                        <span class="block text-sm font-medium text-slate-700 mb-1">
                            "Título"
                        </span>
                        <input name="title" class=FIELD_CLASS placeholder="Título de la noticia"/>
                    </label>
                    <label class="block">
                        <span class="block text-sm font-medium text-slate-700 mb-1">
                            "Contenido"
                        </span>
                        <textarea
                            name="body"
                            rows="3"
                            required=true
                            class=FIELD_CLASS
                            placeholder="Escribí el comunicado…"
                        ></textarea>
                    </label>
                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-4 items-center">
                        <label class="block">
                            <span class="block text-sm font-medium text-slate-700 mb-1">
                                "Visible para"
                            </span>
                            <select name="department_id" class=FIELD_CLASS>
                                <option value="">"Toda la comunidad"</option>
                                {departments.iter().map(|department| view! {
                                    <option value=department.id.to_string()>
                                        {department.name.clone()}
                                    </option>
                                }).collect_view()}
                            </select>
                        </label>
                        <label class="flex items-center gap-2 text-sm text-slate-700">
                            <input
                                type="checkbox"
                                name="pinned"
                                value="true"
                                class="rounded border-slate-300"
                            />
                            "Fijar arriba del canal"
                        </label>
                    </div>
                    <div class="flex flex-wrap items-center gap-3">
                        <button
                            type="submit"
                            class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                        >
                            "Publicar noticia"
                        </button>
                        {move || match create_value.get() {
                            Some(Err(ref err)) => view! {
                                <span class="text-sm text-red-600">{err.to_string()}</span>
                            }
                            .into_any(),
                            _ => ().into_any(),
                        }}
                    </div>
                </div>
            </ActionForm>
        </div>
    }
}

/// The feed: one card per post. The news channel renders the same cards
/// with institutional styling (pinned news already lead — the server
/// orders them).
#[component]
fn PostFeed(posts: Vec<PostView>, refresh: RwSignal<i64>, news: bool) -> impl IntoView {
    let empty = posts.is_empty();
    view! {
        {if empty {
            view! {
                <p class="rounded-xl border border-slate-200 bg-white px-5 py-4 text-sm text-slate-500">
                    {if news { "Todavía no hay noticias." } else { "Todavía no hay publicaciones." }}
                </p>
            }
            .into_any()
        } else {
            view! {
                <ul class="space-y-4">
                    <For each=move || posts.clone() key=|post| post.id let:post>
                        <li><PostCard post refresh news/></li>
                    </For>
                </ul>
            }
            .into_any()
        }}
    }
}

/// One post: author + audience badge + timestamp, the body, the reaction
/// toggle, and expandable comments with their own form.
#[component]
fn PostCard(post: PostView, refresh: RwSignal<i64>, news: bool) -> impl IntoView {
    // Reaction toggle: one form per card, posting the post id.
    let react_action = ServerAction::<ToggleReaction>::new();
    let react_value = react_action.value();

    // A successful toggle re-fetches the feed: the card remounts with the
    // new count and button state.
    Effect::new(move |_| {
        if let Some(Ok(_)) = react_value.get() {
            react_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    // Comment form: same refresh contract.
    let comment_action = ServerAction::<AddComment>::new();
    let comment_value = comment_action.value();
    Effect::new(move |_| {
        if let Some(Ok(_)) = comment_value.get() {
            comment_value.set(None);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    // Each form owns its post-id string (the view macro moves attribute
    // values into per-branch closures).
    let react_id = post.id.to_string();
    let comment_id = post.id.to_string();
    // The institutional channel gets a distinct, blue-ruled card.
    let card_class = if news {
        "rounded-xl border border-slate-200 border-l-4 border-l-blue-600 bg-blue-50/50 px-5 py-4"
    } else {
        "rounded-xl border border-slate-200 bg-white px-5 py-4"
    };
    let reaction_class = if post.reacted_by_me {
        "rounded-full bg-red-100 text-red-700 text-sm px-3 py-1 font-medium hover:bg-red-200 transition-colors"
    } else {
        "rounded-full bg-slate-100 text-slate-600 text-sm px-3 py-1 hover:bg-slate-200 transition-colors"
    };
    let comment_count = post.comments.len();

    view! {
        <article class=card_class>
            <header class="flex flex-wrap items-center gap-2">
                <span class="font-medium text-slate-900">{post.author_name.clone()}</span>
                {match post.department_name.clone() {
                    Some(name) => view! {
                        <span class="rounded-full px-2 py-0.5 text-xs font-medium bg-blue-100 text-blue-700">
                            {name}
                        </span>
                    }
                    .into_any(),
                    None => view! {
                        <span class="rounded-full px-2 py-0.5 text-xs font-medium bg-slate-100 text-slate-500">
                            "Toda la comunidad"
                        </span>
                    }
                    .into_any(),
                }}
                {if news && post.pinned {
                    view! { <span title="Fijada">"📌"</span> }.into_any()
                } else {
                    ().into_any()
                }}
                <span class="text-xs text-slate-400">{post.created_label.clone()}</span>
            </header>
            {post.title.clone().map(|title| view! {
                <h3 class="mt-1 font-semibold text-slate-900">{title}</h3>
            })}
            <p class="mt-2 text-sm text-slate-700 whitespace-pre-line">{post.body.clone()}</p>
            <div class="mt-3 flex items-center gap-3">
                <ActionForm action=react_action>
                    <input type="hidden" name="post_id" value=react_id/>
                    <button type="submit" class=reaction_class>
                        "❤️ " {post.reaction_count}
                    </button>
                </ActionForm>
            </div>
            <details class="mt-2">
                <summary class="text-sm text-slate-500 cursor-pointer select-none">
                    {format!("{} comentarios", comment_count)}
                </summary>
                <div class="mt-2 space-y-2">
                    {post.comments.iter().map(|comment| view! {
                        <div class="rounded-lg bg-white/70 px-3 py-2">
                            <div class="text-xs text-slate-500">
                                <span class="font-medium text-slate-700">
                                    {comment.author_name.clone()}
                                </span>
                                " · " {comment.created_label.clone()}
                            </div>
                            <p class="text-sm text-slate-700">{comment.body.clone()}</p>
                        </div>
                    }).collect_view()}
                </div>
                <div class="mt-2">
                    <ActionForm action=comment_action>
                        <div class="flex flex-wrap items-center gap-2">
                            <input type="hidden" name="post_id" value=comment_id/>
                            <input
                                name="body"
                                required=true
                                placeholder="Escribí un comentario…"
                                class="flex-1 min-w-40 rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
                            />
                            <button
                                type="submit"
                                class="rounded-lg border border-slate-300 text-slate-600 hover:bg-slate-100 text-sm font-semibold px-3 py-2 transition-colors"
                            >
                                "Comentar"
                            </button>
                        </div>
                    </ActionForm>
                </div>
                {move || match comment_value.get() {
                    Some(Err(ref err)) => view! {
                        <p class="mt-1 text-sm text-red-600">{err.to_string()}</p>
                    }
                    .into_any(),
                    _ => ().into_any(),
                }}
            </details>
        </article>
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ssr;
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr as legajo;
    use crate::employees::EmployeeInput;
    use crate::tenant::DEMO_ORG_ID;
    use uuid::Uuid;

    /// A minimal employee form input with an optional department line.
    fn employee_input(
        first: &str,
        last: &str,
        email: &str,
        department_id: Option<Uuid>,
    ) -> EmployeeInput {
        EmployeeInput {
            first_name: first.into(),
            last_name: last.into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: department_id.map(|id| id.to_string()),
            manager_id: None,
            location: None,
            phone: None,
            hire_date: "2024-03-01".into(),
            birth_date: None,
        }
    }

    /// Seeds a user linked to `employee_id` and returns the `AuthUser` the
    /// session resolver would produce, without going through HTTP.
    async fn linked_user(
        pool: &sqlx::PgPool,
        email: &str,
        employee_id: Uuid,
        role: Role,
    ) -> AuthUser {
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            tenant_id: DEMO_ORG_ID,
            email: email.to_string(),
            role,
            employee_id: Some(employee_id),
            employee_full_name: None,
        }
    }

    /// Inserts a department and returns its id (the employee module has
    /// no department writer; tests seed areas directly).
    async fn department(pool: &sqlx::PgPool, name: &str) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn news_publishing_requires_admin(pool: sqlx::PgPool) {
        let employee_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let employee = linked_user(&pool, "ana@nexo.dev", employee_id, Role::Employee).await;
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;

        // The employee's news attempt is denied…
        let denied = ssr::create_post_for(
            &pool,
            &employee,
            "news",
            "Nueva política de home office",
            Some("Comunicado".into()),
            None,
            true,
        )
        .await;
        let message = denied
            .expect_err("publishing news must require the admin role")
            .to_string();
        assert!(
            message.contains("No tenés permisos"),
            "unexpected error: {message}"
        );

        // …and leaves no row behind.
        let posts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(posts, 0, "a rejected news post must not create a row");

        // The admin publishes: kind, title and pin all land.
        let id = ssr::create_post_for(
            &pool,
            &admin,
            "news",
            "Nueva política de home office",
            Some("Comunicado".into()),
            None,
            true,
        )
        .await
        .unwrap();
        let row: (String, Option<String>, bool) =
            sqlx::query_as("SELECT kind, title, pinned FROM posts WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            row,
            ("news".to_string(), Some("Comunicado".to_string()), true)
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn reaction_toggles_once_per_user(pool: sqlx::PgPool) {
        let employee_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let user = linked_user(&pool, "ana@nexo.dev", employee_id, Role::Employee).await;
        let post_id = ssr::create_post_for(
            &pool,
            &user,
            "post",
            "¡Buen lunes para toda la comunidad!",
            None,
            None,
            false,
        )
        .await
        .unwrap();

        // First toggle: one reaction row, reflected in the feed.
        ssr::toggle_reaction_for(&pool, &user, post_id)
            .await
            .unwrap();
        let reactions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM post_reactions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(reactions, 1);
        let feed = ssr::feed_for(&pool, &user, "post").await.unwrap();
        assert_eq!(feed.len(), 1);
        assert_eq!(feed[0].reaction_count, 1);
        assert!(feed[0].reacted_by_me, "the caller sees their own reaction");

        // Second toggle on the same post: the row is removed instead of
        // duplicated, and the feed count follows.
        ssr::toggle_reaction_for(&pool, &user, post_id)
            .await
            .unwrap();
        let reactions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM post_reactions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(reactions, 0, "toggling again removes the reaction");
        let feed = ssr::feed_for(&pool, &user, "post").await.unwrap();
        assert_eq!(feed[0].reaction_count, 0);
        assert!(!feed[0].reacted_by_me);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn comment_requires_body(pool: sqlx::PgPool) {
        let employee_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", None),
        )
        .await
        .unwrap();
        let user = linked_user(&pool, "ana@nexo.dev", employee_id, Role::Employee).await;

        // Empty or whitespace-only bodies never become posts — and the
        // 2000-character ceiling is enforced before the DB CHECK.
        let long = "x".repeat(2001);
        for body in ["", "   ", long.as_str()] {
            let rejected =
                ssr::create_post_for(&pool, &user, "post", body, None, None, false).await;
            assert!(
                rejected.is_err(),
                "a post with body {body:?} must be rejected"
            );
        }
        let posts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(posts, 0, "rejected post bodies must not create rows");

        // Comments follow the same rule.
        let post_id = ssr::create_post_for(
            &pool,
            &user,
            "post",
            "Anuncio del sprint",
            None,
            None,
            false,
        )
        .await
        .unwrap();
        for body in ["", "   "] {
            let rejected = ssr::add_comment_for(&pool, &user, post_id, body).await;
            assert!(
                rejected.is_err(),
                "a comment with body {body:?} must be rejected"
            );
        }
        let comments: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM post_comments")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(comments, 0, "rejected comment bodies must not create rows");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn department_segmentation(pool: sqlx::PgPool) {
        let ventas = department(&pool, "Ventas").await;
        let tecnologia = department(&pool, "Tecnología").await;

        // One author in Ventas, one reader in Tecnología, one admin.
        let ventas_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Ana", "Ríos", "rios@nexo.dev", Some(ventas)),
        )
        .await
        .unwrap();
        let ventas_user = linked_user(&pool, "ana@nexo.dev", ventas_id, Role::Employee).await;
        let tec_id = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Beto", "Soto", "soto@nexo.dev", Some(tecnologia)),
        )
        .await
        .unwrap();
        let tec_user = linked_user(&pool, "beto@nexo.dev", tec_id, Role::Employee).await;
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;

        // One community post, one targeted at Ventas, one at Tecnología.
        ssr::create_post_for(
            &pool,
            &ventas_user,
            "post",
            "Bienvenidas las nuevas personas",
            None,
            None,
            false,
        )
        .await
        .unwrap();
        ssr::create_post_for(
            &pool,
            &ventas_user,
            "post",
            "Meta del trimestre",
            None,
            Some(ventas),
            false,
        )
        .await
        .unwrap();
        ssr::create_post_for(
            &pool,
            &tec_user,
            "post",
            "Deploy del viernes",
            None,
            Some(tecnologia),
            false,
        )
        .await
        .unwrap();

        // The Tecnología employee: community + own department, never Ventas.
        let feed = ssr::feed_for(&pool, &tec_user, "post").await.unwrap();
        let bodies: Vec<&str> = feed.iter().map(|post| post.body.as_str()).collect();
        assert_eq!(
            feed.len(),
            2,
            "community + own department only, got: {bodies:?}"
        );
        assert!(bodies.contains(&"Bienvenidas las nuevas personas"));
        assert!(bodies.contains(&"Deploy del viernes"));
        assert!(
            !bodies.contains(&"Meta del trimestre"),
            "a post targeted at another department must be invisible"
        );

        // The admin sees all three.
        let admin_feed = ssr::feed_for(&pool, &admin, "post").await.unwrap();
        assert_eq!(admin_feed.len(), 3, "admins see every wall post");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn news_pinned_first(pool: sqlx::PgPool) {
        let admin_legajo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &employee_input("Paula", "Gómez", "paula@nexo.dev", None),
        )
        .await
        .unwrap();
        let admin = linked_user(&pool, "paula@nexo.dev", admin_legajo, Role::Admin).await;

        // The pinned news is one hour OLDER: pinning must beat recency.
        let (pinned_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO posts (tenant_id, author_id, kind, title, body, pinned, created_at) \
             VALUES ($1, $2, 'news', 'Comunicado fijado', 'Leé esto primero', true, \
                     now() - interval '1 hour') \
             RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(admin_legajo)
        .fetch_one(&pool)
        .await
        .unwrap();
        let (recent_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO posts (tenant_id, author_id, kind, title, body, pinned) \
             VALUES ($1, $2, 'news', 'Noticia nueva', 'Recién publicada', false) \
             RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(admin_legajo)
        .fetch_one(&pool)
        .await
        .unwrap();
        // A wall post must never leak into the news channel.
        sqlx::query(
            "INSERT INTO posts (tenant_id, author_id, kind, body) \
             VALUES ($1, $2, 'post', 'Post del muro')",
        )
        .bind(DEMO_ORG_ID)
        .bind(admin_legajo)
        .execute(&pool)
        .await
        .unwrap();

        let feed = ssr::feed_for(&pool, &admin, "news").await.unwrap();
        assert_eq!(
            feed.len(),
            2,
            "the wall post must stay out of the news feed"
        );
        assert_eq!(
            feed[0].id, pinned_id,
            "the pinned news leads even though it is older"
        );
        assert!(feed[0].pinned);
        assert_eq!(feed[1].id, recent_id);
        assert!(!feed[1].pinned);
    }
}

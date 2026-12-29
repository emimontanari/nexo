//! Editing a publication (T3 of `odd/tasks/muro-interaccion.md`; S1, S11
//! and S12), through the server function as the signed-in account runs it:
//! only its author, never the one of a recognition; what changes and what
//! does not; and that a refusal, or the same text, writes nothing.

use uuid::Uuid;

use super::delete_tests::Fixture;
use super::*;
use crate::muro::edit::EditUi;
use crate::muro::target::Target;
use crate::permissions::roles::DENIED;
use crate::permissions::tests::{account, in_session, refusal, Situation};
use crate::permissions::{Permission, SystemRole};
use crate::test_support::{attr, nesting_violations, open_tags};

const GONE: &str = "La publicación no existe.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

impl Fixture {
    /// Makes ana somebody who publishes `kind` today: the news, only
    /// Administrador.
    async fn ana_publishes(&self, kind: &str) {
        let role = if kind == "news" { "admin" } else { "employee" };
        self.ana_is(role).await;
    }

    async fn ana_is(&self, role: &str) {
        sqlx::query("UPDATE users SET role = $2 WHERE id = $1")
            .bind(self.w.get(Situation::Plain).user.id)
            .bind(role)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn edit(
        &self,
        who: Situation,
        id: Uuid,
        body: &str,
        title: Option<&str>,
    ) -> Result<(), ServerFnError> {
        let token = &self.w.get(who).token;
        let (body, title) = (body.to_owned(), title.map(str::to_owned));
        let edit = || edit_post(id.to_string(), body, title, None);
        let edited = in_session(&self.pool, token, edit).await?;
        assert_eq!(edited, None, "it has no poll");
        Ok(())
    }

    /// The feed of `kind` as `who` reads it.
    pub(super) async fn feed(&self, who: Situation, kind: &str) -> Vec<PostView> {
        let token = &self.w.get(who).token;
        let feed = if kind == "news" {
            in_session(&self.pool, token, || news_feed(None)).await
        } else {
            in_session(&self.pool, token, || wall_feed(None)).await
        };
        feed.unwrap().rows
    }

    /// The publication `id`, as `who` reads it.
    pub(super) async fn read(&self, who: Situation, id: Uuid) -> PostView {
        let mut posts = self.feed(who, "post").await;
        posts.extend(self.feed(who, "news").await);
        posts.into_iter().find(|post| post.id == id).unwrap()
    }

    /// (title, text, whether it was edited) of `id`, as stored.
    async fn words(&self, id: Uuid) -> (Option<String>, String, bool) {
        sqlx::query_as("SELECT title, body, edited_at IS NOT NULL FROM posts WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The version of the row `id`: every write of it gives it another.
    pub(super) async fn version(&self, id: Uuid) -> String {
        sqlx::query_scalar("SELECT xmin::text FROM posts WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// What no edit changes: every other row, and the rest of its own.
    async fn untouched(&self, id: Uuid) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT 'edited ' || (to_jsonb(p) - 'title' - 'body' - 'edited_at')::text \
             FROM posts p WHERE id = $1 \
             UNION ALL SELECT 'post ' || to_jsonb(p)::text FROM posts p WHERE id <> $1 \
             UNION ALL SELECT 'comment ' || to_jsonb(c)::text FROM post_comments c \
             UNION ALL SELECT 'reaction ' || to_jsonb(r)::text FROM post_reactions r \
             UNION ALL SELECT 'audience ' || to_jsonb(a)::text FROM audiences a \
             UNION ALL SELECT 'value ' || to_jsonb(v)::text FROM audience_values v \
             ORDER BY 1",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn sql(&self, sql: &str, id: Uuid) {
        sqlx::query(sql).bind(id).execute(&self.pool).await.unwrap();
    }
}

/// Of a publication of `kind`: its author edits it, and it says so to
/// whoever reads it; nobody else does, whoever moderates included, and a
/// refused one leaves every row.
async fn its_author_edits_it_and_nobody_else(pool: sqlx::PgPool, kind: &str) {
    let f = Fixture::new(&pool).await;
    f.ana_publishes(kind).await;
    let (_, no_legajo) = account(&pool, f.w.a, "sin-legajo@a.dev", "employee", None).await;
    let other = f.publication(kind, true).await;
    let id = f.publication(kind, true).await;
    // Beto moderates, as Administrador does.
    f.moderation(SystemRole::Collaborator, true).await;
    let whole = f.stored().await;

    let session = |who: Situation| f.w.get(who).token.clone();
    for (who, token, why) in [
        ("admin", session(Situation::Admin), DENIED),
        ("beto", session(Situation::EmployeeWithReports), DENIED),
        ("lucas", session(Situation::Leader), GONE),
        ("sin legajo", no_legajo, GONE),
        ("other admin", session(Situation::OtherAdmin), GONE),
        ("other leader", session(Situation::OtherLeader), GONE),
        ("signed out", "no-session".into(), SIGNED_OUT),
    ] {
        let answer = in_session(&pool, &token, || {
            edit_post(id.to_string(), "Otra cosa".into(), None, None)
        })
        .await;
        assert_eq!(refusal(answer), why, "{who}");
        assert_eq!(f.stored().await, whole, "{who}");
    }
    let answer = f.edit(Situation::Plain, Uuid::new_v4(), "Chau", None).await;
    assert_eq!(refusal(answer), GONE);
    let token = session(Situation::Plain);
    let answer = in_session(&pool, &token, || {
        edit_post("no-es-un-id".into(), "Chau".into(), None, None)
    })
    .await;
    assert_eq!(refusal(answer), "Id inválido.");
    assert_eq!(f.stored().await, whole);

    let (before, untouched) = (f.read(Situation::Plain, id).await, f.untouched(id).await);
    assert!(!before.edited);
    f.edit(Situation::Plain, id, "  Hola a\ntodos \n", None)
        .await
        .unwrap();
    assert_eq!(f.words(id).await, (None, "Hola a\ntodos".into(), true));
    assert_eq!(f.untouched(id).await, untouched);
    for who in [
        Situation::Plain,
        Situation::EmployeeWithReports,
        Situation::Admin,
    ] {
        let read = f.read(who, id).await;
        assert_eq!((read.body.as_str(), read.edited), ("Hola a\ntodos", true));
        assert_eq!(read.own, who == Situation::Plain, "{who:?}");
        assert_eq!(read.editable, read.own, "{who:?}");
        assert_eq!(read.audience, f.read(who, other).await.audience, "{who:?}");
        assert_eq!((read.comments.rows.len(), read.reaction_count()), (1, 2));
        assert_eq!(read.created_label, before.created_label);
        assert!(!f.read(who, other).await.edited, "only the edited one");
    }
}

#[sqlx::test]
async fn the_author_of_a_wall_post_edits_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_edits_it_and_nobody_else(pool, "post").await;
}

#[sqlx::test]
async fn the_author_of_a_news_item_edits_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_edits_it_and_nobody_else(pool, "news").await;
}

/// Editing asks for what publishing asks for today: an author who may no
/// longer publish of that kind keeps theirs as it is.
#[sqlx::test]
async fn an_author_who_may_no_longer_publish_does_not_edit(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let ids = [
        f.publication("post", false).await,
        f.publication("news", false).await,
    ];
    let [post, news] = ids;
    let whole = f.stored().await;
    let publishes = Permission::WallPost.key();
    // What their cards offer: «Editar», only what would not be refused; they
    // are always theirs, to delete.
    let offered = || async {
        let mut offered = Vec::new();
        for id in ids {
            let read = f.read(Situation::Plain, id).await;
            assert!(read.own);
            offered.push(read.editable);
        }
        offered
    };
    assert_eq!(offered().await, [true, false]);

    // The news, only while Administrador; the wall, with its permission.
    let answer = f.edit(Situation::Plain, news, "Chau", None).await;
    assert_eq!(refusal(answer), DENIED);
    f.grant(SystemRole::Collaborator, publishes, false).await;
    for id in ids {
        let answer = f.edit(Situation::Plain, id, "Chau", None).await;
        assert_eq!(refusal(answer), DENIED);
        assert_eq!(f.stored().await, whole);
    }
    assert_eq!(offered().await, [false, false]);
    // Neither with an inactive legajo: its session is closed, and one that
    // was closed halfway is refused too.
    f.grant(SystemRole::Collaborator, publishes, true).await;
    f.ana_is("admin").await;
    let ana = crate::auth::ssr::session_user_by_token(&pool, &f.w.get(Situation::Plain).token)
        .await
        .unwrap()
        .unwrap();
    let grants = crate::permissions::ssr::resolve(&pool, &ana).await.unwrap();
    let status = "UPDATE employees SET status = $2 WHERE id = $1";
    let set = |status_now: &'static str| {
        sqlx::query(status)
            .bind(f.w.r1)
            .bind(status_now)
            .execute(&pool)
    };
    set("inactive").await.unwrap();
    for id in ids {
        let answer = f.edit(Situation::Plain, id, "Chau", None).await;
        assert_eq!(refusal(answer), SIGNED_OUT);
        let edit = ssr::Edit {
            body: "Chau",
            title: None,
            poll: None,
            now: chrono::DateTime::UNIX_EPOCH,
        };
        let answer = ssr::edit_post_for(&pool, &ana, &grants, id, edit).await;
        assert_eq!(refusal(answer), "Tu legajo no está activo.");
        assert_eq!(f.stored().await, whole);
    }
    set("active").await.unwrap();
    assert_eq!(offered().await, [true, true]);
    for id in [post, news] {
        f.edit(Situation::Plain, id, "Chau", None).await.unwrap();
        assert_eq!(f.words(id).await, (None, "Chau".into(), true));
    }
}

/// The text follows the rules of a new one.
#[sqlx::test]
async fn an_edited_text_is_required_and_has_a_limit(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        f.ana_publishes(kind).await;
        let id = f.publication(kind, false).await;
        let whole = f.stored().await;
        for (body, why) in [
            (String::new(), "La publicación no puede estar vacía."),
            (" \n\t ".into(), "La publicación no puede estar vacía."),
            (
                "ñ".repeat(2001),
                "La publicación no puede superar 2000 caracteres.",
            ),
        ] {
            let answer = f.edit(Situation::Plain, id, &body, None).await;
            assert_eq!(refusal(answer), why, "{kind}");
            assert_eq!(f.stored().await, whole, "{kind}");
        }
        let longest = "ñ".repeat(2000);
        f.edit(Situation::Plain, id, &format!(" {longest} "), None)
            .await
            .unwrap();
        assert_eq!(f.words(id).await, (None, longest, true), "{kind}");
    }
}

/// The title of a news item that has one: it changes, and it cannot go. A
/// publication without one does not get it, nor does a wall post change it.
#[sqlx::test]
async fn the_title_of_a_news_item_is_edited_too(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    f.ana_publishes("news").await;
    const TITLED: &str = "UPDATE posts SET title = 'Horarios' WHERE id = $1";
    let id = f.publication("news", false).await;
    f.sql(TITLED, id).await;
    let whole = f.stored().await;
    for title in [None, Some(""), Some("  ")] {
        let answer = f.edit(Situation::Plain, id, "Chau", title).await;
        assert_eq!(refusal(answer), "El título no puede estar vacío.");
        assert_eq!(f.stored().await, whole, "{title:?}");
    }
    f.edit(Situation::Plain, id, "Hola", Some(" Horarios de enero "))
        .await
        .unwrap();
    let title = Some("Horarios de enero".to_owned());
    assert_eq!(f.words(id).await, (title.clone(), "Hola".into(), true));
    assert_eq!(f.read(Situation::Admin, id).await.title, title);

    let untitled = f.publication("news", false).await;
    f.edit(Situation::Plain, untitled, "Chau", Some("Nuevo"))
        .await
        .unwrap();
    assert_eq!(f.words(untitled).await, (None, "Chau".into(), true));
    let wall = f.publication("post", false).await;
    f.sql(TITLED, wall).await;
    f.edit(Situation::Plain, wall, "Chau", Some("Nuevo"))
        .await
        .unwrap();
    let kept = Some("Horarios".to_owned());
    assert_eq!(f.words(wall).await, (kept, "Chau".into(), true));
}

/// Saving what it already says is not an edit: nothing is written, and it
/// is not marked. Neither is the end of its lines, which a browser sends
/// its own way.
#[sqlx::test]
async fn saving_the_same_text_writes_nothing(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for (kind, title) in [("post", None), ("news", Some("Horarios"))] {
        f.ana_publishes(kind).await;
        let id = f.publication(kind, false).await;
        sqlx::query("UPDATE posts SET title = $2, body = E'Hola\r\na todos' WHERE id = $1")
            .bind(id)
            .bind(title)
            .execute(&pool)
            .await
            .unwrap();
        let (whole, version) = (f.stored().await, f.version(id).await);
        let spaced = title.map(|title| format!(" {title} "));
        for body in ["Hola\r\na todos", "Hola\na todos", "  Hola\na todos\n"] {
            f.edit(Situation::Plain, id, body, spaced.as_deref())
                .await
                .unwrap();
            assert_eq!(f.stored().await, whole, "{kind}: {body:?}");
            assert_eq!(f.version(id).await, version, "{kind}: {body:?}");
        }
        assert!(!f.read(Situation::Plain, id).await.edited, "{kind}");

        // Once edited, too: the mark stays as it was.
        f.edit(Situation::Plain, id, "Chau", title).await.unwrap();
        let (edited, version) = (f.stored().await, f.version(id).await);
        assert_ne!(edited, whole);
        f.edit(Situation::Plain, id, "Chau", title).await.unwrap();
        assert_eq!(f.stored().await, edited, "{kind}");
        assert_eq!(f.version(id).await, version, "{kind}");
    }
}

/// Nobody edits the post that announces a recognition: neither who gave
/// it, nor who received it, nor who moderates.
#[sqlx::test]
async fn the_post_of_a_recognition_is_not_edited(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let value: Uuid =
        sqlx::query_scalar("SELECT id FROM company_values WHERE tenant_id = $1 ORDER BY name")
            .bind(f.w.a)
            .fetch_one(&pool)
            .await
            .unwrap();
    in_session(&pool, &f.w.get(Situation::Plain).token, || {
        crate::culture::create_recognition(
            f.w.boss.to_string(),
            value.to_string(),
            "Gran idea".into(),
            "25".into(),
        )
    })
    .await
    .unwrap();
    let id: Uuid = sqlx::query_scalar("SELECT id FROM posts WHERE automatic")
        .fetch_one(&pool)
        .await
        .unwrap();
    let whole = f.stored().await;
    for who in [
        Situation::Plain,
        Situation::EmployeeWithReports,
        Situation::Admin,
    ] {
        let answer = f.edit(who, id, "Otra cosa", None).await;
        assert_eq!(refusal(answer), DENIED, "{who:?}");
        assert_eq!(f.stored().await, whole, "{who:?}");
        let read = f.read(who, id).await;
        assert!(!read.own && !read.editable, "{who:?}: nothing to edit");
    }
}

/// An edit moves nothing in the feed and pins or unpins nothing.
#[sqlx::test]
async fn an_edited_publication_keeps_its_place(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        f.ana_publishes(kind).await;
        let mut ids = Vec::new();
        // Their dates go the other way: they say nothing of their place.
        for (pinned, day) in [(true, "02"), (false, "04"), (false, "03"), (false, "01")] {
            let id = f.publication(kind, day == "03").await;
            f.sql(
                &format!(
                    "UPDATE posts SET pinned = {pinned}, \
                         pin_seq = CASE WHEN {pinned} THEN nextval('posts_pin_seq') END, \
                         created_at = '2026-01-{day} 10:00' \
                     WHERE id = $1"
                ),
                id,
            )
            .await;
            ids.push(id);
        }
        let order = |feed: Vec<PostView>| -> Vec<(Uuid, bool)> {
            feed.into_iter()
                .map(|post| (post.id, post.pinned))
                .collect()
        };
        let expected = [0, 3, 2, 1].map(|n| (ids[n], n == 0)).to_vec();
        assert_eq!(order(f.feed(Situation::Admin, kind).await), expected);
        for &id in ids.iter().rev() {
            f.edit(Situation::Plain, id, "Chau", None).await.unwrap();
            let feed = f.feed(Situation::Admin, kind).await;
            assert_eq!(order(feed), expected, "{kind}");
        }
    }
}

/// A news item of its reader, without comments.
fn news_item() -> PostView {
    PostView {
        id: Uuid::from_u128(7),
        kind: "news".into(),
        title: Some("Horarios".into()),
        body: "Hola a todos".into(),
        author_name: "Paula Prueba".into(),
        author_department: None,
        audience_id: None,
        audience: AudienceLabel::Everyone,
        own: true,
        editable: true,
        pinned: false,
        created_label: "04/12 11:05".into(),
        edited: true,
        reactions: Vec::new(),
        my_reaction: None,
        comment_count: 0,
        views: 0,
        readers: false,
        unseen: false,
        poll: None,
        comments: Thread::default(),
    }
}

/// The card of `post` in Noticias, after `setup`.
fn news_card(post: PostView, setup: impl FnOnce(EditUi)) -> String {
    Owner::new().with(|| {
        let ui = FeedUi::new(true, RwSignal::new(0));
        setup(ui.editing);
        view! { <PostCard post ui/> }.to_html()
    })
}

/// The comments of a news item, one of them being edited; open or not, they
/// are as the page has them.
#[test]
fn a_comment_of_a_news_item_is_edited_in_its_place() {
    let mut post = news_item();
    post.comments.rows = vec![CommentView {
        id: Uuid::from_u128(70),
        seq: 1,
        parent: None,
        author_name: "Ana Ríos".into(),
        body: "Muy bien".into(),
        created_label: "05/12 10:00".into(),
        own: true,
        editable: true,
        edited: false,
        replies: Thread::default(),
    }];
    let item = Target::Comment {
        comment: post.comments.rows[0].clone(),
        post: post.id,
        pinned: false,
    };
    for open in [false, true] {
        let html = news_card(post.clone(), |editing| {
            if open {
                editing.open(item.clone());
                editing.open_comments.update(|open| {
                    open.insert(Uuid::from_u128(7));
                });
            }
        });
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert_eq!(html.contains(">Muy bien</p>"), !open, "{html}");
        assert_eq!(html.contains("Muy bien</textarea>"), open, "{html}");
        assert!(html.contains(">Hola a todos</p>"), "{html}");
        let comments = format!(r#"id="post-{}-comentarios""#, post.id);
        let comments = open_tags(&html, &comments)[0];
        assert_eq!(comments.contains(" hidden"), !open, "{comments}");
        let button = open_tags(&html, r#"data-muro="comentarios""#)[0];
        let expanded = if open { "true" } else { "false" };
        assert_eq!(attr(button, "aria-expanded"), Some(expanded), "{button}");
        // The menu of the publication, and that of the comment.
        let menus = open_tags(&html, r#"aria-haspopup="menu""#).len();
        assert_eq!(menus, if open { 1 } else { 2 }, "{html}");
    }
}

/// The card of Noticias while its author edits it: the editor takes the
/// place of the text, the title and the menu; the rest stays.
#[test]
fn the_card_of_a_news_item_is_edited_in_place() {
    let card = |open: bool| {
        news_card(news_item(), |editing| {
            if open {
                editing.open(news_item());
            }
        })
    };
    for (html, open) in [(card(false), false), (card(true), true)] {
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert!(html.contains(">04/12 11:05 · editada<"), "{html}");
        assert_eq!(html.contains("<textarea"), open, "{html}");
        assert_eq!(html.contains(">Horarios</h3>"), !open, "{html}");
        assert_eq!(html.contains(">Hola a todos</p>"), !open, "{html}");
        let menus = open_tags(&html, r#"aria-haspopup="menu""#).len();
        assert_eq!(menus, usize::from(!open), "{html}");
        assert!(html.contains("0 comentarios"), "{html}");
    }
}

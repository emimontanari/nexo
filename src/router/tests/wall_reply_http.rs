//! The replies to the comments through HTTP (T8 of
//! `odd/tasks/muro-interaccion.md`; S3 and S11), on the wall and in the news:
//! one level of them, under a comment of the same publication; that a
//! refusal writes nothing; who edits and deletes one, and that a comment
//! takes its replies with it; the first ones the feed brings, the ones after
//! them, none twice nor missing, and those already open when it is read
//! again; and the card as each one finds it. What the page does with them is
//! proven in `crate::muro::comment` and `crate::muro::thread`.

use leptos::serde_json::{from_str, json, Value};

use super::permissions_http::save_collaborator;
use super::*;
use crate::comms::{
    AddComment, CreatePost, DeleteComment, DeletePost, EditComment, FeedAgain, MoreComments,
    NewsFeed, WallFeed, THREAD_AGAIN_MAX,
};
use crate::permissions::roles::DENIED;
use crate::permissions::{Permission, SystemRole};
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};

/// The kinds of publication, and the page of each.
const PAGES: [(&str, &str); 2] = [("post", "/panel/muro"), ("news", "/panel/noticias")];

const GONE: &str = "El comentario no existe.";
const NO_POST: &str = "La publicación no existe.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

/// Publishes for the whole company, straight into the table.
async fn insert(pool: &sqlx::PgPool, author: Uuid, kind: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO posts (tenant_id, author_id, kind, body) \
         SELECT tenant_id, id, $2, 'Hola' FROM employees WHERE id = $1 RETURNING id",
    )
    .bind(author)
    .bind(kind)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A comment on `post`, or a reply under `parent`, straight into the table.
async fn says(
    pool: &sqlx::PgPool,
    author: Uuid,
    post: Uuid,
    parent: Option<Uuid>,
    body: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO post_comments (tenant_id, author_id, post_id, parent_id, body) \
         SELECT tenant_id, id, $2, $3, $4 FROM employees WHERE id = $1 RETURNING id",
    )
    .bind(author)
    .bind(post)
    .bind(parent)
    .bind(body)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Asks for `path` with `form`: the status and what it answers.
async fn ask(
    app: &axum::Router,
    path: &str,
    session: Option<&str>,
    form: &[(&str, &str)],
) -> (StatusCode, String) {
    let answer = form_post(app.clone(), path, &form_body(form), session).await;
    (answer.status(), body_text(answer).await)
}

/// [`ask`], which goes through.
async fn does(app: &axum::Router, path: &str, session: &str, form: &[(&str, &str)]) -> Value {
    let (status, text) = ask(app, path, Some(session), form).await;
    assert_eq!(status, StatusCode::OK, "{path}: {text}");
    from_str(&text).unwrap_or(Value::Null)
}

/// Replies on `post` to `to`; what it answers.
async fn reply(app: &axum::Router, session: &str, post: Uuid, to: &str, body: &str) -> Value {
    let post = post.to_string();
    let form = [
        ("post_id", post.as_str()),
        ("parent_id", to),
        ("body", body),
    ];
    does(app, AddComment::PATH, session, &form).await
}

/// The publication `post` in the feed of `kind`, as `session` reads it.
async fn read(app: &axum::Router, session: &str, kind: &str, post: Uuid) -> Value {
    let path = if kind == "news" {
        NewsFeed::PATH
    } else {
        WallFeed::PATH
    };
    row(does(app, path, session, &[]).await, post)
}

/// [`read`] again, with each thread of `opened` down to its place.
async fn again(
    app: &axum::Router,
    session: &str,
    kind: &str,
    post: Uuid,
    opened: &[(String, i64)],
) -> Value {
    let mut form = vec![
        ("news".to_owned(), (kind == "news").to_string()),
        ("down_to".to_owned(), i64::MAX.to_string()),
    ];
    for (n, (thread, through)) in opened.iter().enumerate() {
        form.push((format!("opened[{n}][thread]"), thread.clone()));
        form.push((format!("opened[{n}][through]"), through.to_string()));
    }
    let form: Vec<(&str, &str)> = form
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    row(does(app, FeedAgain::PATH, session, &form).await, post)
}

/// The publication `post` in a page of a feed.
fn row(page: Value, post: Uuid) -> Value {
    let rows = page["rows"].as_array().expect("a page has rows");
    let found = rows.iter().find(|row| row["id"] == json!(post));
    found.expect("the publication").clone()
}

/// The comments of `post` after the place `after`, or the replies to
/// `comment`.
async fn more(
    app: &axum::Router,
    session: &str,
    post: Uuid,
    comment: Option<Uuid>,
    after: i64,
) -> Value {
    let (post, after) = (post.to_string(), after.to_string());
    let comment = comment.map(|id| id.to_string());
    let mut form = vec![("post_id", post.as_str()), ("after", after.as_str())];
    if let Some(comment) = &comment {
        form.push(("comment_id", comment));
    }
    does(app, MoreComments::PATH, session, &form).await
}

/// What the comments of `thread` say, in order.
fn bodies(thread: &Value) -> Vec<String> {
    let rows = thread["rows"].as_array().expect("a thread has rows");
    rows.iter()
        .map(|row| row["body"].as_str().unwrap().to_owned())
        .collect()
}

/// `name` followed by each number from `first` to `last`.
fn numbered(name: &str, first: usize, last: usize) -> Vec<String> {
    (first..=last).map(|n| format!("{name}-{n:02}")).collect()
}

fn id_of(comment: &Value) -> Uuid {
    comment["id"].as_str().unwrap().parse().unwrap()
}

/// Every comment stored, whole.
async fn stored(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT to_jsonb(c)::text FROM post_comments c ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// What the card of `post` has in the page of `path`.
async fn card(app: &axum::Router, session: &str, path: &str, post: Uuid) -> String {
    let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}");
    assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    let start = body.find(&format!(r#"data-post="{post}""#)).expect("card");
    let end = start + body[start..].find("</article>").expect("it closes");
    body[start..end].to_owned()
}

/// Colaborador with its defaults but `without`.
async fn takes(app: &axum::Router, admin: &str, without: &[Permission]) {
    let granted: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Collaborator) && !without.contains(p))
        .collect();
    save_collaborator(app.clone(), admin, &granted).await;
}

/// The app of a company with admin, ana and beto, all with a legajo; ana's
/// id and beto's, and the session of each.
struct Company {
    pool: sqlx::PgPool,
    app: axum::Router,
    ana_id: Uuid,
    beto_id: Uuid,
    admin: String,
    ana: String,
    beto: String,
}

impl Company {
    async fn new(pool: sqlx::PgPool) -> Self {
        seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
        let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
        let beto_id = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
        let app = test_router(pool.clone());
        Self {
            admin: login(app.clone(), "admin@nexo.test").await,
            ana: login(app.clone(), "ana@nexo.test").await,
            beto: login(app.clone(), "beto@nexo.test").await,
            pool,
            app,
            ana_id,
            beto_id,
        }
    }

    /// A publication of `kind` by ana that only the área of beto reads, and
    /// ana, who wrote it, no longer does.
    async fn hidden(&self, kind: &str) -> Uuid {
        let area: Uuid = sqlx::query_scalar(
            "WITH d AS (INSERT INTO departments (tenant_id, name) \
                        VALUES ($1, 'Pañol ' || $3) RETURNING id) \
             UPDATE employees SET department_id = d.id FROM d \
             WHERE employees.id = $2 RETURNING d.id",
        )
        .bind(DEMO_ORG_ID)
        .bind(self.beto_id)
        .bind(kind)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let to_the_area = Audience::of(vec![ValueKey {
            axis: AxisKey::Area,
            id: area,
        }])
        .to_field();
        let form = [
            ("kind", kind),
            ("body", "Del pañol"),
            ("audience", &to_the_area),
        ];
        let id = does(&self.app, CreatePost::PATH, &self.admin, &form).await;
        id.as_str().unwrap().parse().unwrap()
    }
}

/// A reply goes under its comment, and one to a reply beside that one: there
/// is one level. Whoever writes it is answered what the feed says, and the
/// counter of the card has them all.
#[sqlx::test(migrations = "./migrations")]
async fn a_reply_goes_under_the_comment_whatever_it_answers(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, path) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        let form = [("post_id", &*post.to_string()), ("body", "Uno")];
        let one = does(&c.app, AddComment::PATH, &c.beto, &form).await;
        let form = [("post_id", &*post.to_string()), ("body", "Dos")];
        does(&c.app, AddComment::PATH, &c.ana, &form).await;
        assert_eq!(one["parent"], Value::Null, "{kind}");
        let one = id_of(&one);

        let first = reply(&c.app, &c.ana, post, &one.to_string(), "  Sí,\nuno ").await;
        assert_eq!(first["body"], "Sí,\nuno", "{kind}");
        let to_a_reply = id_of(&first).to_string();
        let second = reply(&c.app, &c.beto, post, &to_a_reply, "Gracias").await;
        for answer in [&first, &second] {
            assert_eq!(answer["parent"], json!(one), "{kind}");
            assert_eq!(
                (&answer["own"], &answer["editable"]),
                (&json!(true), &json!(true))
            );
        }

        let read_ = read(&c.app, &c.ana, kind, post).await;
        assert_eq!(bodies(&read_["comments"]), ["Uno", "Dos"], "{kind}");
        assert_eq!(read_["comment_count"], 4, "{kind}");
        let [one_, two] = &read_["comments"]["rows"].as_array().unwrap()[..] else {
            panic!("two comments");
        };
        assert_eq!(bodies(&one_["replies"]), ["Sí,\nuno", "Gracias"], "{kind}");
        assert_eq!(bodies(&two["replies"]), Vec::<String>::new(), "{kind}");
        // As ana reads them: hers, and not beto's.
        assert_eq!(one_["replies"]["rows"][0], first, "{kind}");
        assert_eq!(one_["replies"]["rows"][1]["own"], json!(false), "{kind}");
        let as_beto = read(&c.app, &c.beto, kind, post).await;
        let replies = &as_beto["comments"]["rows"][0]["replies"]["rows"];
        assert_eq!(replies[1], second, "{kind}");

        for session in [&c.admin, &c.ana, &c.beto] {
            let card = card(&c.app, session, path, post).await;
            assert!(card.contains(">4 comentarios<"), "{path}: {card}");
        }
    }
}

/// A reply that is refused: to one of another publication, of another
/// company or that is not there; on what one does not read; and by whoever
/// may not comment. Every comment stays as it was.
#[sqlx::test(migrations = "./migrations")]
async fn a_refused_reply_writes_nothing(pool: sqlx::PgPool) {
    seed_user(&pool, "sin-legajo@nexo.test", "admin").await;
    let caro_id = seed_linked_user(&pool, DEMO_ORG_ID, "caro@nexo.test", "employee").await;
    let other = seed_org(&pool, "otra").await;
    let eva_id = seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
    let c = Company::new(pool).await;
    let caro = login(c.app.clone(), "caro@nexo.test").await;
    let eva = login(c.app.clone(), "eva@otra.test").await;
    let no_legajo = login(c.app.clone(), "sin-legajo@nexo.test").await;
    let theirs = insert(&c.pool, eva_id, "post").await;
    let of_theirs = says(&c.pool, eva_id, theirs, None, "Ajeno").await;

    let refused = |session: Option<String>, post: Uuid, to: String, body: String, why: String| {
        let (app, pool) = (c.app.clone(), c.pool.clone());
        async move {
            let before = stored(&pool).await;
            let post = post.to_string();
            let form = [
                ("post_id", post.as_str()),
                ("parent_id", to.as_str()),
                ("body", body.as_str()),
            ];
            let (status, text) = ask(&app, AddComment::PATH, session.as_deref(), &form).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{why}: {text}");
            assert!(text.contains(&why), "{why}: {text}");
            assert_eq!(stored(&pool).await, before, "{why}");
        }
    };
    for (kind, _) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        let one = says(&c.pool, c.beto_id, post, None, "Uno").await;
        let its_reply = says(&c.pool, c.ana_id, post, Some(one), "Sí").await;
        let elsewhere = insert(&c.pool, c.ana_id, kind).await;
        let of_elsewhere = says(&c.pool, c.beto_id, elsewhere, None, "Otro").await;
        let reply_elsewhere = says(&c.pool, c.beto_id, elsewhere, Some(of_elsewhere), "Y").await;
        let hidden = c.hidden(kind).await;
        let of_hidden = says(&c.pool, c.beto_id, hidden, None, "Del pañol").await;
        let deleted = says(&c.pool, c.beto_id, post, None, "Chau").await;
        let form = [("comment_id", &*deleted.to_string())];
        does(&c.app, DeleteComment::PATH, &c.beto, &form).await;

        let ana = Some(c.ana.clone());
        for (to, why) in [
            (of_elsewhere.to_string(), GONE),
            (reply_elsewhere.to_string(), GONE),
            (of_theirs.to_string(), GONE),
            (of_hidden.to_string(), GONE),
            (deleted.to_string(), GONE),
            (Uuid::new_v4().to_string(), GONE),
            ("no-es-un-id".into(), "Id inválido."),
        ] {
            refused(ana.clone(), post, to, "Hola".into(), why.into()).await;
        }
        // On what one does not read, though the comment is there.
        for (session, post, to) in [
            (&c.ana, hidden, of_hidden),
            (&c.ana, theirs, of_theirs),
            (&eva, post, one),
        ] {
            let session = Some(session.clone());
            refused(session, post, to.to_string(), "Hola".into(), NO_POST.into()).await;
        }
        for (session, why) in [
            (None, SIGNED_OUT),
            (Some(&no_legajo), "Tu usuario no tiene un legajo asociado."),
        ] {
            let session = session.cloned();
            refused(session, post, one.to_string(), "Hola".into(), why.into()).await;
        }
        for (body, why) in [
            (" \n ".to_owned(), "El comentario no puede estar vacío."),
            (
                "ñ".repeat(2001),
                "El comentario no puede superar 2000 caracteres.",
            ),
        ] {
            refused(ana.clone(), post, its_reply.to_string(), body, why.into()).await;
        }

        // Without the permission, to either level; and with it back, it goes.
        takes(&c.app, &c.admin, &[Permission::WallReact]).await;
        for to in [one, its_reply] {
            refused(
                ana.clone(),
                post,
                to.to_string(),
                "Hola".into(),
                DENIED.into(),
            )
            .await;
        }
        takes(&c.app, &c.admin, &[]).await;
        reply(&c.app, &c.ana, post, &one.to_string(), "Hola").await;
        reply(&c.app, &c.beto, hidden, &of_hidden.to_string(), "Hola").await;
    }
    // Nor whoever is not active any more.
    let post = insert(&c.pool, c.ana_id, "post").await;
    let one = says(&c.pool, c.beto_id, post, None, "Uno").await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(caro_id)
        .execute(&c.pool)
        .await
        .unwrap();
    let out = SIGNED_OUT.to_owned();
    refused(Some(caro), post, one.to_string(), "Hola".into(), out).await;
}

/// A reply is edited by its author, and deleted by them or by who moderates;
/// a comment takes its replies with it, and only those; and the counters say
/// what is left.
#[sqlx::test(migrations = "./migrations")]
async fn a_reply_follows_the_rules_of_a_comment(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, path) in PAGES {
        // Beto's comment, with a reply of ana and one of beto; and another.
        let post = insert(&c.pool, c.ana_id, kind).await;
        let one = says(&c.pool, c.beto_id, post, None, "Uno").await;
        let of_ana = says(&c.pool, c.ana_id, post, Some(one), "De Ana").await;
        let of_beto = says(&c.pool, c.beto_id, post, Some(one), "De Beto").await;
        let two = says(&c.pool, c.beto_id, post, None, "Dos").await;
        let under_two = says(&c.pool, c.ana_id, post, Some(two), "Otra").await;

        let change = |path: &'static str, id: Uuid, session: Option<&String>| {
            let (app, session) = (c.app.clone(), session.cloned());
            async move {
                let id = id.to_string();
                let form = [("comment_id", id.as_str()), ("body", "Editada")];
                let form = if path == EditComment::PATH {
                    &form[..]
                } else {
                    &form[..1]
                };
                ask(&app, path, session.as_deref(), form).await
            }
        };
        let before = stored(&c.pool).await;
        for (path, session, why) in [
            // Whoever wrote the comment or the publication is nobody here.
            (EditComment::PATH, Some(&c.beto), DENIED),
            (EditComment::PATH, Some(&c.admin), DENIED),
            (EditComment::PATH, None, SIGNED_OUT),
            (DeleteComment::PATH, Some(&c.beto), DENIED),
            (DeleteComment::PATH, None, SIGNED_OUT),
        ] {
            let (status, text) = change(path, of_ana, session).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
            assert!(text.contains(why), "{why}: {text}");
            assert_eq!(stored(&c.pool).await, before, "{kind}: {why}");
        }
        // Edited, it says so where it was.
        let (status, text) = change(EditComment::PATH, of_ana, Some(&c.ana)).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let read_ = read(&c.app, &c.beto, kind, post).await;
        let replies = &read_["comments"]["rows"][0]["replies"];
        assert_eq!(bodies(replies), ["Editada", "De Beto"], "{kind}");
        assert_eq!(replies["rows"][0]["edited"], json!(true), "{kind}");
        assert_eq!(replies["rows"][1]["edited"], json!(false), "{kind}");

        // Its menu, for who may do something with it.
        for (session, name) in [(&c.ana, true), (&c.beto, false), (&c.admin, true)] {
            let card = card(&c.app, session, path, post).await;
            let id = format!(r#"id="comentario-{of_ana}-acciones-trigger""#);
            let menus = open_tags(&card, &id);
            assert_eq!(menus.len(), usize::from(name), "{path}: {card}");
            for menu in menus {
                let label = attr(menu, "aria-label");
                assert_eq!(label, Some("Más acciones de la respuesta de Test Prueba"));
            }
        }

        // Deleted, only it goes: by who moderates and by its author.
        for (id, session, left) in [(of_ana, &c.admin, 4), (of_beto, &c.beto, 3)] {
            let (status, text) = change(DeleteComment::PATH, id, Some(session)).await;
            assert_eq!(status, StatusCode::OK, "{text}");
            let read = read(&c.app, &c.ana, kind, post).await;
            assert_eq!(read["comment_count"], left, "{kind}");
            assert_eq!(bodies(&read["comments"]), ["Uno", "Dos"], "{kind}");
        }

        // A comment, with its replies; the other one and its own stay.
        says(&c.pool, c.ana_id, post, Some(one), "Una más").await;
        says(&c.pool, c.beto_id, post, Some(one), "Y otra").await;
        let before = stored(&c.pool).await;
        let (_, text) = change(DeleteComment::PATH, one, Some(&c.ana)).await;
        assert!(text.contains(DENIED), "{text}");
        assert_eq!(stored(&c.pool).await, before, "{kind}");
        let (status, text) = change(DeleteComment::PATH, one, Some(&c.beto)).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(stored(&c.pool).await.len(), before.len() - 3, "{kind}");
        let read_ = read(&c.app, &c.ana, kind, post).await;
        assert_eq!(read_["comment_count"], 2, "{kind}");
        assert_eq!(bodies(&read_["comments"]), ["Dos"], "{kind}");
        let left = &read_["comments"]["rows"][0]["replies"]["rows"];
        assert_eq!(left[0]["id"], json!(under_two), "{kind}");
        let card = card(&c.app, &c.ana, path, post).await;
        assert!(card.contains(">2 comentarios<"), "{path}: {card}");

        // And the publication, with everything.
        let form = [("post_id", &*post.to_string())];
        does(&c.app, DeletePost::PATH, &c.ana, &form).await;
        assert_eq!(stored(&c.pool).await, Vec::<String>::new(), "{kind}");
    }
}

/// The feed brings the first three comments and, under each, the first two
/// replies, and how many come after; the rest comes by tens, in the order
/// they were written, whatever their dates say and whatever is written,
/// edited or deleted between two requests.
#[sqlx::test(migrations = "./migrations")]
async fn the_rest_comes_in_pages_without_repeating_or_missing_any(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, path) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        let mut ids = Vec::new();
        for body in numbered("Uno", 1, 15) {
            ids.push(says(&c.pool, c.ana_id, post, None, &body).await);
        }
        let mut replies = Vec::new();
        for body in numbered("Resp", 1, 14) {
            replies.push(says(&c.pool, c.beto_id, post, Some(ids[0]), &body).await);
        }
        says(&c.pool, c.beto_id, post, Some(ids[1]), "Sola").await;
        // The clock says the opposite of the order they were written in.
        sqlx::query("UPDATE post_comments SET created_at = now() - seq * interval '1 day'")
            .execute(&c.pool)
            .await
            .unwrap();

        let read_ = read(&c.app, &c.beto, kind, post).await;
        assert_eq!(read_["comment_count"], 30, "{kind}");
        let first = &read_["comments"];
        assert_eq!(bodies(first), numbered("Uno", 1, 3), "{kind}");
        assert_eq!(first["more"], 12, "{kind}");
        let under = |n: usize| first["rows"][n]["replies"].clone();
        assert_eq!(bodies(&under(0)), numbered("Resp", 1, 2), "{kind}");
        assert_eq!(under(0)["more"], 12, "{kind}");
        assert_eq!(bodies(&under(1)), ["Sola"], "{kind}");
        for whole in [under(1), under(2)] {
            assert_eq!((&whole["more"], &whole["next"]), (&json!(0), &Value::Null));
        }
        let html = card(&c.app, &c.beto, path, post).await;
        for (text, times) in [
            (">Mostrar 10 comentarios más<", 1),
            (">Mostrar 10 respuestas más<", 1),
            (">Uno-03<", 1),
            (">Uno-04<", 0),
            (">Resp-02<", 1),
            (">Resp-03<", 0),
            (">30 comentarios<", 1),
        ] {
            assert_eq!(html.matches(text).count(), times, "{text}: {html}");
        }

        // Of the replies: one is written, the last one read is deleted and
        // one is edited before the next page is asked for.
        let after = under(0)["next"].as_i64().unwrap();
        reply(&c.app, &c.beto, post, &ids[0].to_string(), "Resp-15").await;
        let gone = [("comment_id", &*replies[1].to_string())];
        does(&c.app, DeleteComment::PATH, &c.beto, &gone).await;
        let edit = [
            ("comment_id", &*replies[4].to_string()),
            ("body", "Resp-05"),
        ];
        does(&c.app, EditComment::PATH, &c.beto, &edit).await;
        let second = more(&c.app, &c.ana, post, Some(ids[0]), after).await;
        assert_eq!(bodies(&second), numbered("Resp", 3, 12), "{kind}");
        assert_eq!(second["more"], 3, "{kind}");
        reply(&c.app, &c.beto, post, &ids[0].to_string(), "Resp-16").await;
        let after = second["next"].as_i64().unwrap();
        let third = more(&c.app, &c.ana, post, Some(ids[0]), after).await;
        assert_eq!(bodies(&third), numbered("Resp", 13, 16), "{kind}");
        assert_eq!((&third["more"], &third["next"]), (&json!(0), &Value::Null));

        // Of the comments, each with its own first replies.
        says(&c.pool, c.beto_id, post, Some(ids[3]), "Bajo el 4").await;
        let after = first["next"].as_i64().unwrap();
        let second = more(&c.app, &c.ana, post, None, after).await;
        assert_eq!(bodies(&second), numbered("Uno", 4, 13), "{kind}");
        assert_eq!(second["more"], 2, "{kind}");
        assert_eq!(bodies(&second["rows"][0]["replies"]), ["Bajo el 4"]);
        // As whoever asks reads them.
        assert_eq!(second["rows"][0]["editable"], json!(true), "{kind}");
        let as_beto = more(&c.app, &c.beto, post, None, after).await;
        assert_eq!(as_beto["rows"][0]["own"], json!(false), "{kind}");
        let of_beto = &as_beto["rows"][0]["replies"]["rows"][0];
        assert_eq!(of_beto["editable"], json!(true), "{kind}");
        let after = second["next"].as_i64().unwrap();
        let third = more(&c.app, &c.ana, post, None, after).await;
        assert_eq!(bodies(&third), numbered("Uno", 14, 15), "{kind}");
        assert_eq!(third["next"], Value::Null, "{kind}");
    }
}

/// The comments of a publication are for who reads it, and the replies are
/// those of its own comments: nothing else is ever brought.
#[sqlx::test(migrations = "./migrations")]
async fn the_rest_is_only_for_who_reads_the_publication(pool: sqlx::PgPool) {
    let other = seed_org(&pool, "otra").await;
    seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
    let c = Company::new(pool).await;
    let eva = login(c.app.clone(), "eva@otra.test").await;
    for (kind, _) in PAGES {
        let hidden = c.hidden(kind).await;
        let one = says(&c.pool, c.beto_id, hidden, None, "Del pañol").await;
        says(&c.pool, c.beto_id, hidden, Some(one), "También").await;
        let post = insert(&c.pool, c.ana_id, kind).await;
        says(&c.pool, c.beto_id, post, None, "De todos").await;

        let asked = |session: Option<&String>, post: Uuid, comment: Option<Uuid>| {
            let (app, session) = (c.app.clone(), session.cloned());
            async move {
                let post = post.to_string();
                let comment = comment.map(|id| id.to_string());
                let mut form = vec![("post_id", post.as_str()), ("after", "0")];
                if let Some(comment) = &comment {
                    form.push(("comment_id", comment));
                }
                ask(&app, MoreComments::PATH, session.as_deref(), &form).await
            }
        };
        for comment in [None, Some(one)] {
            for (session, why) in [
                (Some(&c.ana), NO_POST),
                (Some(&eva), NO_POST),
                (None, SIGNED_OUT),
            ] {
                let (status, text) = asked(session, hidden, comment).await;
                assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
                assert!(text.contains(why), "{kind}: {why}: {text}");
                assert!(!text.contains("pañol"), "{text}");
            }
            for session in [&c.beto, &c.admin] {
                let (status, text) = asked(Some(session), hidden, comment).await;
                assert_eq!(status, StatusCode::OK, "{text}");
                let thread: Value = from_str(&text).unwrap();
                let expected = if comment.is_some() {
                    "También"
                } else {
                    "Del pañol"
                };
                assert_eq!(bodies(&thread), [expected], "{kind}");
            }
        }
        // Of a comment of another publication, nothing.
        let (status, text) = asked(Some(&c.ana), post, Some(one)).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(bodies(&from_str(&text).unwrap()), Vec::<String>::new());
        for (post, comment) in [("no-es-un-id", ""), (&*post.to_string(), "tampoco")] {
            let form = [("post_id", post), ("comment_id", comment), ("after", "0")];
            let (_, text) = ask(&c.app, MoreComments::PATH, Some(&c.ana), &form).await;
            assert!(text.contains("Id inválido."), "{text}");
        }

        // Each feed asks for its own permission, and so does this.
        let sees = if kind == "news" {
            Permission::NewsView
        } else {
            Permission::WallView
        };
        takes(&c.app, &c.admin, &[sees]).await;
        let (status, text) = asked(Some(&c.beto), post, None).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
        assert!(text.contains(DENIED), "{kind}: {text}");
        // Reading asks for no permission to comment.
        takes(&c.app, &c.admin, &[Permission::WallReact]).await;
        let (status, text) = asked(Some(&c.beto), post, None).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        takes(&c.app, &c.admin, &[]).await;
    }
}

/// Read again, the feed brings each thread down to where it was open, with
/// what was written up to there; never less than the first ones, nor more
/// than so many, nor any thread of what one does not read.
#[sqlx::test(migrations = "./migrations")]
async fn read_again_the_feed_brings_what_was_open(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, _) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        let mut ids = Vec::new();
        for body in numbered("Uno", 1, 30) {
            ids.push(says(&c.pool, c.ana_id, post, None, &body).await);
        }
        let mut replies = Vec::new();
        for body in numbered("Resp", 1, 5) {
            replies.push(says(&c.pool, c.beto_id, post, Some(ids[19]), &body).await);
        }
        let place = |id: Uuid| {
            sqlx::query_scalar::<_, i64>("SELECT seq FROM post_comments WHERE id = $1")
                .bind(id)
                .fetch_one(&c.pool)
        };
        // Nothing was open: as the first time.
        let read_ = again(&c.app, &c.beto, kind, post, &[]).await;
        assert_eq!(read_, read(&c.app, &c.beto, kind, post).await, "{kind}");

        let opened = [
            (post.to_string(), place(ids[22]).await.unwrap()),
            (ids[19].to_string(), place(replies[3]).await.unwrap()),
            // Less than the first ones are those.
            (ids[0].to_string(), 0),
            // Not a thread of this feed.
            (Uuid::new_v4().to_string(), i64::MAX),
        ];
        let read_ = again(&c.app, &c.beto, kind, post, &opened).await;
        let thread = &read_["comments"];
        assert_eq!(bodies(thread), numbered("Uno", 1, 23), "{kind}");
        assert_eq!(thread["more"], 7, "{kind}");
        let under = &thread["rows"][19]["replies"];
        assert_eq!(bodies(under), numbered("Resp", 1, 4), "{kind}");
        assert_eq!(under["more"], 1, "{kind}");
        // It goes on from there.
        let rest = more(
            &c.app,
            &c.beto,
            post,
            None,
            thread["next"].as_i64().unwrap(),
        )
        .await;
        assert_eq!(bodies(&rest), numbered("Uno", 24, 30), "{kind}");

        // The one it was open down to is deleted, and so is another.
        for id in [ids[22], ids[5]] {
            let form = [("comment_id", &*id.to_string())];
            does(&c.app, DeleteComment::PATH, &c.ana, &form).await;
        }
        let read_ = again(&c.app, &c.beto, kind, post, &opened).await;
        let mut expected = numbered("Uno", 1, 22);
        expected.remove(5);
        assert_eq!(bodies(&read_["comments"]), expected, "{kind}");
        assert_eq!(read_["comments"]["more"], 7, "{kind}");

        // However far it says, only so many; the rest, as any other.
        for n in 0..THREAD_AGAIN_MAX {
            says(&c.pool, c.ana_id, post, None, &format!("Más {n}")).await;
        }
        let far = [(post.to_string(), i64::MAX)];
        let read_ = again(&c.app, &c.beto, kind, post, &far).await;
        let thread = &read_["comments"];
        assert_eq!(bodies(thread).len() as i64, THREAD_AGAIN_MAX, "{kind}");
        assert_eq!(thread["more"], 28, "{kind}");
        let rest = more(
            &c.app,
            &c.beto,
            post,
            None,
            thread["next"].as_i64().unwrap(),
        )
        .await;
        assert_eq!(bodies(&rest)[0], format!("Más {}", THREAD_AGAIN_MAX - 28));

        // Of what ana does not read she is told nothing, whatever she asks.
        let hidden = c.hidden(kind).await;
        let one = says(&c.pool, c.beto_id, hidden, None, "Del pañol").await;
        let opened = [(hidden.to_string(), i64::MAX), (one.to_string(), i64::MAX)];
        let read_ = again(&c.app, &c.ana, kind, post, &opened).await;
        assert_eq!(read_, read(&c.app, &c.ana, kind, post).await, "{kind}");
    }
}

/// What each one finds in the card, on the wall and in the news: «Responder»
/// under a comment, never under a reply, for who comments; the replies under
/// theirs; and how many come after.
#[sqlx::test(migrations = "./migrations")]
async fn the_card_has_the_replies_under_their_comment(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let mut posts = Vec::new();
    for (kind, path) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        let one = says(&c.pool, c.beto_id, post, None, "Uno").await;
        let mut replies = Vec::new();
        for body in numbered("Resp", 1, 3) {
            replies.push(says(&c.pool, c.ana_id, post, Some(one), &body).await);
        }
        for body in numbered("Otro", 1, 3) {
            says(&c.pool, c.beto_id, post, None, &body).await;
        }
        posts.push((path, post, one, replies));
    }
    for (path, post, one, replies) in &posts {
        let html = card(&c.app, &c.beto, path, *post).await;
        let of = open_tags(&html, r#"aria-label="Respuestas a Test Prueba""#);
        assert_eq!(of.len(), 1, "{path}: {html}");
        let list = &html[html.find(of[0]).unwrap()..];
        let list = &list[..list.find("</ul>").expect("it closes")];
        for (n, id) in replies.iter().enumerate() {
            let here = open_tags(list, &format!(r#"id="comentario-{id}""#)).len();
            assert_eq!(here, usize::from(n < 2), "{path}: {list}");
        }
        assert!(!list.contains("Responder"), "{path}: {list}");
        // One is said as one.
        assert!(html.contains(">Mostrar 1 respuesta más</button>"), "{html}");
        assert!(
            html.contains(">Mostrar 1 comentario más</button>"),
            "{html}"
        );
        // One for each of the three comments; nothing is being written.
        assert_eq!(html.matches(">Responder</button>").count(), 3, "{html}");
        let button = format!(r#"id="comentario-{one}-responder""#);
        let button = open_tags(&html, &button)[0];
        let label = Some("Responder a Test Prueba");
        assert_eq!(attr(button, "aria-label"), label, "{button}");
        assert!(!html.contains("Tu respuesta a"), "{html}");
    }
    // Whoever does not comment reads them and asks for the rest.
    takes(&c.app, &c.admin, &[Permission::WallReact]).await;
    for (path, post, ..) in &posts {
        let html = card(&c.app, &c.beto, path, *post).await;
        assert!(!html.contains(">Responder<"), "{path}: {html}");
        assert!(html.contains(">Resp-02<"), "{path}: {html}");
        assert!(html.contains(">Mostrar 1 respuesta más</button>"), "{html}");
        assert!(
            html.contains(">Mostrar 1 comentario más</button>"),
            "{html}"
        );
    }
}

/// Locks the comment `id` until the returned transaction ends.
async fn hold(pool: &sqlx::PgPool, id: Uuid) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM post_comments WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_one(&mut *held)
        .await
        .unwrap();
    held
}

/// Asks for `path` with `form` while the test goes on, and comes back once
/// `n` wait for a lock, this one the last: they get it in the order they
/// came.
async fn queue(
    c: &Company,
    n: i64,
    path: &'static str,
    session: &str,
    form: Vec<(&'static str, String)>,
) -> tokio::task::JoinHandle<(StatusCode, String)> {
    let (app, session) = (c.app.clone(), session.to_owned());
    let task = tokio::spawn(async move {
        let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        ask(&app, path, Some(&session), &form).await
    });
    let mut waiting = 0;
    for _ in 0..1_500 {
        waiting = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&c.pool)
        .await
        .unwrap();
        if waiting >= n {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(waiting, n, "{path} waits");
    task
}

/// What one of [`queue`] is answered, which does not take forever.
async fn answer(task: tokio::task::JoinHandle<(StatusCode, String)>) -> (StatusCode, String) {
    let ended = tokio::time::timeout(Duration::from_secs(30), task).await;
    ended.expect("it is answered in time").unwrap()
}

/// A reply being written when its comment is deleted: the deletion waits for
/// it, and takes it too.
#[sqlx::test(migrations = "./migrations")]
async fn a_reply_that_comes_before_the_deletion_goes_with_its_comment(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = insert(&c.pool, c.ana_id, "post").await;
    let one = says(&c.pool, c.beto_id, post, None, "Uno").await;
    let first = says(&c.pool, c.beto_id, post, Some(one), "Sí").await;

    let held = hold(&c.pool, one).await;
    // Stops the deletion once the comment is its own, to see what there is.
    let held_reply = hold(&c.pool, first).await;
    let reply = vec![
        ("post_id", post.to_string()),
        ("parent_id", first.to_string()),
        ("body", "Hola".to_owned()),
    ];
    let reply = queue(&c, 1, AddComment::PATH, &c.ana, reply).await;
    let delete = vec![("comment_id", one.to_string())];
    let delete = queue(&c, 2, DeleteComment::PATH, &c.beto, delete).await;
    held.rollback().await.unwrap();

    let (status, text) = answer(reply).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let written: Value = from_str(&text).unwrap();
    assert_eq!(written["parent"], json!(one));
    let there: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM post_comments ORDER BY seq")
        .fetch_all(&c.pool)
        .await
        .unwrap();
    assert_eq!(there, [one, first, id_of(&written)]);

    held_reply.rollback().await.unwrap();
    let (status, text) = answer(delete).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(stored(&c.pool).await, Vec::<String>::new());
}

/// A reply to a comment being deleted: it waits, and is told that the comment
/// is not there; nothing is written.
#[sqlx::test(migrations = "./migrations")]
async fn a_reply_that_comes_after_the_deletion_is_refused(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = insert(&c.pool, c.ana_id, "post").await;
    let one = says(&c.pool, c.beto_id, post, None, "Uno").await;
    let first = says(&c.pool, c.beto_id, post, Some(one), "Sí").await;

    let held = hold(&c.pool, one).await;
    let delete = vec![("comment_id", one.to_string())];
    let delete = queue(&c, 1, DeleteComment::PATH, &c.beto, delete).await;
    let reply = vec![
        ("post_id", post.to_string()),
        ("parent_id", first.to_string()),
        ("body", "Hola".to_owned()),
    ];
    let reply = queue(&c, 2, AddComment::PATH, &c.ana, reply).await;
    held.rollback().await.unwrap();

    let (status, text) = answer(delete).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, text) = answer(reply).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(GONE), "{text}");
    assert_eq!(stored(&c.pool).await, Vec::<String>::new());
}

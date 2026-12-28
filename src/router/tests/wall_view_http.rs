//! Who viewed a publication through HTTP (T9 of
//! `odd/tasks/muro-interaccion.md`; S4, S9, S11 and S12), on the wall and in
//! the news: a view counts once per person and never the author's; what one
//! does not read, or may not, is skipped without a word; the number that
//! everybody reads, and the names, only for the author and whoever
//! moderates, by pages and by name; and the card as each one finds it.

use leptos::serde_json::{from_str, json, Value};

use super::permissions_http::save_collaborator;
use super::*;
use crate::comms::{
    CreatePost, FeedAgain, NewsFeed, PostReaders, RecordViews, WallFeed, RECORD_VIEWS_MAX,
};
use crate::permissions::roles::DENIED;
use crate::permissions::{Permission, SystemRole};
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};

/// The kinds of publication, and the page of each.
const PAGES: [(&str, &str); 2] = [("post", "/panel/muro"), ("news", "/panel/noticias")];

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

/// A person of the demo company, with an account, called `first` `last`.
async fn person(pool: &sqlx::PgPool, email: &str, role: &str, first: &str, last: &str) -> Uuid {
    let id = seed_linked_user(pool, DEMO_ORG_ID, email, role).await;
    named(pool, id, first, last).await;
    id
}

async fn named(pool: &sqlx::PgPool, id: Uuid, first: &str, last: &str) {
    sqlx::query("UPDATE employees SET first_name = $2, last_name = $3 WHERE id = $1")
        .bind(id)
        .bind(first)
        .bind(last)
        .execute(pool)
        .await
        .unwrap();
}

/// A person without an account who viewed `post`, straight into the tables.
async fn viewed_by(pool: &sqlx::PgPool, post: Uuid, first: &str, last: &str) -> Uuid {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, $2, $3, gen_random_uuid() || '@nexo.test', '', '2024-01-02') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first)
    .bind(last)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO post_views (tenant_id, post_id, employee_id) VALUES ($1, $2, $3)")
        .bind(DEMO_ORG_ID)
        .bind(post)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    id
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

/// Says that `session` had `posts` on screen: the status and the answer.
async fn sees(app: &axum::Router, session: Option<&str>, posts: &[String]) -> (StatusCode, String) {
    let form: Vec<(String, &str)> = posts
        .iter()
        .enumerate()
        .map(|(n, post)| (format!("post_ids[{n}]"), post.as_str()))
        .collect();
    let form: Vec<(&str, &str)> = form.iter().map(|(name, id)| (name.as_str(), *id)).collect();
    ask(app, RecordViews::PATH, session, &form).await
}

/// [`sees`], which goes through; nothing is said.
async fn saw(app: &axum::Router, session: &str, posts: &[Uuid]) {
    let posts: Vec<String> = posts.iter().map(Uuid::to_string).collect();
    let (status, text) = sees(app, Some(session), &posts).await;
    assert_eq!((status, text.as_str()), (StatusCode::OK, "null"));
}

/// Every view stored, whole.
async fn stored(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT to_jsonb(v)::text FROM post_views v ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Who viewed `post`, as stored, the first one first.
async fn viewers(pool: &sqlx::PgPool, post: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT employee_id FROM post_views WHERE post_id = $1 ORDER BY seq")
        .bind(post)
        .fetch_all(pool)
        .await
        .unwrap()
}

/// The feed of `kind` as `session` reads it, as it is answered: the first
/// page, and the feed read again.
async fn feeds(app: &axum::Router, session: &str, kind: &str) -> [String; 2] {
    let first = if kind == "news" {
        NewsFeed::PATH
    } else {
        WallFeed::PATH
    };
    let news = (kind == "news").to_string();
    let again = [("news", news.as_str()), ("down_to", &i64::MAX.to_string())];
    let mut answers = Vec::new();
    for (path, form) in [(first, &[][..]), (FeedAgain::PATH, &again[..])] {
        let (status, text) = ask(app, path, Some(session), form).await;
        assert_eq!(status, StatusCode::OK, "{path}: {text}");
        answers.push(text);
    }
    answers.try_into().unwrap()
}

/// What both feeds of `kind` say to `session` of `post`: how many viewed it,
/// whether they may see who, and whether theirs is still to be recorded.
async fn told(app: &axum::Router, session: &str, kind: &str, post: Uuid) -> (i64, bool, bool) {
    let said = feeds(app, session, kind).await.map(|text| {
        let page: Value = from_str(&text).unwrap();
        let rows = page["rows"].as_array().expect("a page has rows");
        let row = rows.iter().find(|row| row["id"] == json!(post));
        let row = row.expect("the publication");
        (
            row["views"].as_i64().expect("a number"),
            row["readers"].as_bool().expect("yes or no"),
            row["unseen"].as_bool().expect("yes or no"),
        )
    });
    assert_eq!(said[0], said[1], "{kind}: read again");
    said[0]
}

/// Asks who viewed `post`.
async fn readers(
    app: &axum::Router,
    session: Option<&str>,
    post: &str,
    search: &str,
    after: Option<i64>,
) -> (StatusCode, String) {
    let after = after.map(|after| after.to_string());
    let mut form = vec![("post_id", post), ("search", search)];
    if let Some(after) = &after {
        form.push(("after", after));
    }
    ask(app, PostReaders::PATH, session, &form).await
}

/// [`readers`], which goes through.
async fn page(
    app: &axum::Router,
    session: &str,
    post: Uuid,
    search: &str,
    after: Option<i64>,
) -> Value {
    let (status, text) = readers(app, Some(session), &post.to_string(), search, after).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    from_str(&text).unwrap()
}

/// The names of a page of readers, in order.
fn names(page: &Value) -> Vec<String> {
    let rows = page["rows"].as_array().expect("a page has rows");
    rows.iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

/// What the card of `post` has in the page of `path`, and the whole page.
async fn card(app: &axum::Router, session: &str, path: &str, post: Uuid) -> (String, String) {
    let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}");
    assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    let start = body.find(&format!(r#"data-post="{post}""#)).expect("card");
    let end = start + body[start..].find("</article>").expect("it closes");
    (body[start..end].to_owned(), body)
}

/// Colaborador with its defaults, `with` and `without` those.
async fn takes(app: &axum::Router, admin: &str, with: &[Permission], without: &[Permission]) {
    let granted: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Collaborator) || with.contains(p))
        .filter(|p| !without.contains(p))
        .collect();
    save_collaborator(app.clone(), admin, &granted).await;
}

/// The app of a company with Paula (admin), Ana and Beto, all with a legajo;
/// the id of each and their sessions.
struct Company {
    pool: sqlx::PgPool,
    app: axum::Router,
    admin_id: Uuid,
    ana_id: Uuid,
    beto_id: Uuid,
    admin: String,
    ana: String,
    beto: String,
}

impl Company {
    async fn new(pool: sqlx::PgPool) -> Self {
        let admin_id = person(&pool, "admin@nexo.test", "admin", "Paula", "Herrera").await;
        let ana_id = person(&pool, "ana@nexo.test", "employee", "Ana", "Ríos").await;
        let beto_id = person(&pool, "beto@nexo.test", "employee", "Beto", "Soto").await;
        let app = test_router(pool.clone());
        Self {
            admin: login(app.clone(), "admin@nexo.test").await,
            ana: login(app.clone(), "ana@nexo.test").await,
            beto: login(app.clone(), "beto@nexo.test").await,
            pool,
            app,
            admin_id,
            ana_id,
            beto_id,
        }
    }

    /// A publication of `kind` by Paula that, besides her, only the área of
    /// Beto reads.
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
        let (status, id) = ask(&self.app, CreatePost::PATH, Some(&self.admin), &form).await;
        assert_eq!(status, StatusCode::OK, "{id}");
        id.trim_matches('"').parse().unwrap()
    }
}

/// Said twice, in one request or in two, a view is one; its author's is
/// none. The number is the same for everybody.
#[sqlx::test(migrations = "./migrations")]
async fn a_view_counts_once_and_never_the_authors(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, _) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        assert_eq!(told(&c.app, &c.ana, kind, post).await, (0, true, false));
        assert_eq!(told(&c.app, &c.beto, kind, post).await, (0, false, true));
        assert_eq!(told(&c.app, &c.admin, kind, post).await, (0, true, true));

        saw(&c.app, &c.beto, &[post, post]).await;
        assert_eq!(viewers(&c.pool, post).await, [c.beto_id], "{kind}");
        let once = stored(&c.pool).await;
        saw(&c.app, &c.beto, &[post]).await;
        saw(&c.app, &c.ana, &[post]).await;
        saw(&c.app, &c.ana, &[]).await;
        assert_eq!(stored(&c.pool).await, once, "{kind}");
        assert_eq!(told(&c.app, &c.ana, kind, post).await, (1, true, false));
        assert_eq!(told(&c.app, &c.beto, kind, post).await, (1, false, false));
        assert_eq!(told(&c.app, &c.admin, kind, post).await, (1, true, true));

        saw(&c.app, &c.admin, &[post]).await;
        let both = [c.beto_id, c.admin_id];
        assert_eq!(viewers(&c.pool, post).await, both, "{kind}");
        assert_eq!(told(&c.app, &c.ana, kind, post).await, (2, true, false));
        assert_eq!(told(&c.app, &c.beto, kind, post).await, (2, false, false));

        // Whoever gives a recognition is the author of what announces it.
        let announced = insert(&c.pool, c.beto_id, kind).await;
        sqlx::query("UPDATE posts SET automatic = TRUE WHERE id = $1")
            .bind(announced)
            .execute(&c.pool)
            .await
            .unwrap();
        saw(&c.app, &c.beto, &[announced]).await;
        let as_beto = told(&c.app, &c.beto, kind, announced).await;
        assert_eq!(as_beto, (0, true, false), "{kind}");
        assert_eq!(viewers(&c.pool, announced).await, Vec::<Uuid>::new());
    }
}

/// Of what one does not read, nothing is written and nothing is said: the
/// answer is that of any other. Nor of whoever may not view it.
#[sqlx::test(migrations = "./migrations")]
async fn what_one_does_not_read_is_skipped_without_a_word(pool: sqlx::PgPool) {
    let other = seed_org(&pool, "otra").await;
    let eva_id = seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
    let caro_id = person(&pool, "caro@nexo.test", "employee", "Caro", "Luna").await;
    seed_user(&pool, "sin-legajo@nexo.test", "admin").await;
    let c = Company::new(pool).await;
    let eva = login(c.app.clone(), "eva@otra.test").await;
    let caro = login(c.app.clone(), "caro@nexo.test").await;
    let no_legajo = login(c.app.clone(), "sin-legajo@nexo.test").await;
    for (kind, _) in PAGES {
        let hidden = c.hidden(kind).await;
        let theirs = insert(&c.pool, eva_id, kind).await;
        let post = insert(&c.pool, c.beto_id, kind).await;

        // One she does not read, one of another company, one that is not
        // there, and one she reads, the only one that is written.
        saw(&c.app, &c.ana, &[hidden, theirs, Uuid::new_v4(), post]).await;
        for none in [hidden, theirs] {
            assert_eq!(viewers(&c.pool, none).await, Vec::<Uuid>::new(), "{kind}");
        }
        assert_eq!(viewers(&c.pool, post).await, [c.ana_id], "{kind}");
        saw(&c.app, &eva, &[hidden, post]).await;
        assert_eq!(viewers(&c.pool, hidden).await, Vec::<Uuid>::new());
        assert_eq!(viewers(&c.pool, post).await, [c.ana_id], "{kind}");

        // Without a legajo there is nobody to count.
        let before = stored(&c.pool).await;
        saw(&c.app, &no_legajo, &[hidden, post]).await;
        assert_eq!(told(&c.app, &no_legajo, kind, post).await, (1, true, false));
        let (status, text) = sees(&c.app, None, &[post.to_string()]).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
        assert!(text.contains(SIGNED_OUT), "{text}");
        let (status, _) = sees(&c.app, Some(&caro), &["no-es-un-id".into()]).await;
        assert!(!status.is_success(), "{status}");
        assert_eq!(stored(&c.pool).await, before, "{kind}");

        // Each feed asks for its own permission, and so does this.
        let sees_it = if kind == "news" {
            Permission::NewsView
        } else {
            Permission::WallView
        };
        takes(&c.app, &c.admin, &[], &[sees_it]).await;
        saw(&c.app, &caro, &[post]).await;
        assert_eq!(stored(&c.pool).await, before, "{kind}");
        // Reading asks for no permission to react.
        takes(&c.app, &c.admin, &[], &[Permission::WallReact]).await;
        saw(&c.app, &caro, &[post]).await;
        assert_eq!(viewers(&c.pool, post).await, [c.ana_id, caro_id], "{kind}");
        takes(&c.app, &c.admin, &[], &[]).await;
        // Whoever it is for.
        saw(&c.app, &c.beto, &[hidden]).await;
        assert_eq!(viewers(&c.pool, hidden).await, [c.beto_id], "{kind}");
    }
    // Nor whoever is not active any more.
    let post = insert(&c.pool, c.beto_id, "post").await;
    set_legajo_status(&c.pool, caro_id, "inactive").await;
    let (_, text) = sees(&c.app, Some(&caro), &[post.to_string()]).await;
    assert!(text.contains(SIGNED_OUT), "{text}");
    assert_eq!(viewers(&c.pool, post).await, Vec::<Uuid>::new());
}

/// So many at once, and not one more: then none is written.
#[sqlx::test(migrations = "./migrations")]
async fn a_request_with_too_many_is_refused_whole(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let mut posts = Vec::new();
    for _ in 0..=RECORD_VIEWS_MAX {
        posts.push(insert(&c.pool, c.ana_id, "post").await.to_string());
    }
    let (status, text) = sees(&c.app, Some(&c.beto), &posts).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains("Son demasiadas publicaciones."), "{text}");
    assert_eq!(stored(&c.pool).await, Vec::<String>::new());
    let (status, text) = sees(&c.app, Some(&c.beto), &posts[1..]).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(stored(&c.pool).await.len(), RECORD_VIEWS_MAX);
}

/// The number is for everybody; it is a button only for the author and for
/// whoever moderates, and text for the rest.
#[sqlx::test(migrations = "./migrations")]
#[ignore = "the card is the next unit of T9"]
async fn the_card_says_how_many_and_who_may_ask_who(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let said = |card: &str, count: i64, button: bool, who: &str| {
        let text = format!("Visto por {count}<");
        assert_eq!(card.matches(&text).count(), 1, "{who}: {card}");
        let id = open_tags(card, r#"-visto-por""#);
        assert_eq!(id.len(), usize::from(button), "{who}: {card}");
        for tag in id {
            assert!(tag.starts_with("<button"), "{who}: {tag}");
            assert_eq!(attr(tag, "aria-haspopup"), Some("dialog"), "{tag}");
            let label = format!("Visto por {count}. Ver quiénes");
            assert_eq!(attr(tag, "aria-label"), Some(label.as_str()), "{tag}");
        }
        assert_eq!(card.contains("Ver quiénes"), button, "{who}: {card}");
    };
    for (kind, path) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        for (count, by) in [(0, None), (1, Some(&c.beto)), (2, Some(&c.admin))] {
            if let Some(by) = by {
                saw(&c.app, by, &[post]).await;
            }
            for (session, button, who) in [
                (&c.ana, true, "ana"),
                (&c.admin, true, "admin"),
                (&c.beto, false, "beto"),
            ] {
                let (card, body) = card(&c.app, session, path, post).await;
                said(&card, count, button, &format!("{path} {who}"));
                // Nobody asked yet.
                assert!(!body.contains(r#"role="dialog""#), "{path} {who}");
            }
        }
        // Whoever does not react reads it too; and once they moderate, asks.
        takes(&c.app, &c.admin, &[], &[Permission::WallReact]).await;
        said(&card(&c.app, &c.beto, path, post).await.0, 2, false, path);
        takes(&c.app, &c.admin, &[Permission::WallModerate], &[]).await;
        said(&card(&c.app, &c.beto, path, post).await.0, 2, true, path);
        takes(&c.app, &c.admin, &[], &[]).await;
    }
}

/// Who viewed it, the first one first, with their position and área; one
/// whose legajo was deactivated is there and says so. Only for its author
/// and whoever moderates, of what they read.
#[sqlx::test(migrations = "./migrations")]
async fn the_names_are_for_the_author_and_whoever_moderates(pool: sqlx::PgPool) {
    let other = seed_org(&pool, "otra").await;
    seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
    let caro_id = person(&pool, "caro@nexo.test", "employee", "Caro", "Luna").await;
    seed_user(&pool, "sin-legajo@nexo.test", "admin").await;
    let c = Company::new(pool).await;
    let eva = login(c.app.clone(), "eva@otra.test").await;
    let caro = login(c.app.clone(), "caro@nexo.test").await;
    let no_legajo = login(c.app.clone(), "sin-legajo@nexo.test").await;
    for (kind, _) in PAGES {
        let hidden = c.hidden(kind).await;
        let post = insert(&c.pool, c.ana_id, kind).await;
        let nobody = page(&c.app, &c.ana, post, "", None).await;
        assert_eq!(nobody["rows"], json!([]), "{kind}");
        assert_eq!(
            (&nobody["everyone"], &nobody["total"]),
            (&json!(0), &json!(0))
        );
        assert_eq!(nobody["next"], Value::Null, "{kind}");

        for session in [&c.beto, &caro, &c.admin] {
            saw(&c.app, session, &[post, hidden]).await;
        }
        set_legajo_status(&c.pool, caro_id, "inactive").await;
        let area = format!("Pañol {kind}");
        let expected = json!([
            { "id": c.beto_id, "name": "Beto Soto", "position": "Cargo", "area": area, "active": true },
            { "id": caro_id, "name": "Caro Luna", "position": "Cargo", "area": null, "active": false },
            { "id": c.admin_id, "name": "Paula Herrera", "position": "Cargo", "area": null, "active": true },
        ]);
        for session in [&c.ana, &c.admin, &no_legajo] {
            let page = page(&c.app, session, post, "", None).await;
            assert_eq!(page["rows"], expected, "{kind}");
            assert_eq!((&page["everyone"], &page["total"]), (&json!(3), &json!(3)));
        }
        // They still count.
        assert_eq!(told(&c.app, &c.beto, kind, post).await, (3, false, false));

        let refused = |session: Option<String>, post: String, why: &'static str| {
            let app = c.app.clone();
            async move {
                let (status, text) = readers(&app, session.as_deref(), &post, "", None).await;
                assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{why}: {text}");
                assert!(text.contains(why), "{why}: {text}");
                for name in ["Beto", "Caro", "Paula"] {
                    assert!(!text.contains(name), "{text}");
                }
            }
        };
        let gone = Uuid::new_v4().to_string();
        for (session, of, why) in [
            (Some(&c.beto), post.to_string(), DENIED),
            (Some(&c.beto), hidden.to_string(), DENIED),
            (Some(&c.ana), hidden.to_string(), NO_POST),
            (Some(&eva), post.to_string(), NO_POST),
            (Some(&c.ana), gone, NO_POST),
            (Some(&c.ana), "no-es-un-id".into(), "Id inválido."),
            (None, post.to_string(), SIGNED_OUT),
        ] {
            refused(session.cloned(), of, why).await;
        }
        // Moderating is over what one reads.
        takes(&c.app, &c.admin, &[Permission::WallModerate], &[]).await;
        refused(Some(c.ana.clone()), hidden.to_string(), NO_POST).await;
        let page = page(&c.app, &c.beto, hidden, "", None).await;
        assert_eq!(names(&page), ["Beto Soto"], "{kind}");
        // And over the feeds one has.
        let sees_it = if kind == "news" {
            Permission::NewsView
        } else {
            Permission::WallView
        };
        takes(&c.app, &c.admin, &[Permission::WallModerate], &[sees_it]).await;
        refused(Some(c.beto.clone()), post.to_string(), DENIED).await;
        takes(&c.app, &c.admin, &[], &[]).await;
        set_legajo_status(&c.pool, caro_id, "active").await;
    }
}

/// By tens, in the order they viewed it: whoever views it between two
/// requests comes at the end, and nobody comes twice nor is missing.
#[sqlx::test(migrations = "./migrations")]
async fn the_readers_come_in_pages_without_repeating_or_missing_any(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, _) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        // Of another publication, none.
        let elsewhere = insert(&c.pool, c.ana_id, kind).await;
        viewed_by(&c.pool, elsewhere, "Otra", "Persona").await;
        let mut expected = Vec::new();
        for n in 1..=21 {
            // The alphabet says the opposite of the order they viewed it in.
            let first = format!("P{:02}", 50 - n);
            viewed_by(&c.pool, post, &first, "Paz").await;
            expected.push(format!("{first} Paz"));
        }
        let first = page(&c.app, &c.ana, post, "", None).await;
        assert_eq!(names(&first), expected[..10], "{kind}");
        assert_eq!(first["total"], 21, "{kind}");
        saw(&c.app, &c.beto, &[post]).await;
        expected.push("Beto Soto".into());
        let second = page(&c.app, &c.ana, post, "", first["next"].as_i64()).await;
        assert_eq!(names(&second), expected[10..20], "{kind}");
        assert_eq!(
            (&second["total"], &second["everyone"]),
            (&json!(22), &json!(22))
        );
        saw(&c.app, &c.admin, &[post]).await;
        expected.push("Paula Herrera".into());
        let third = page(&c.app, &c.ana, post, "", second["next"].as_i64()).await;
        assert_eq!(names(&third), expected[20..], "{kind}");
        assert_eq!(
            (&third["total"], &third["next"]),
            (&json!(23), &Value::Null)
        );

        // By name, by pages too: whoever is not called that never comes.
        let first = page(&c.app, &c.ana, post, " paz ", None).await;
        assert_eq!(names(&first), expected[..10], "{kind}");
        assert_eq!(
            (&first["total"], &first["everyone"]),
            (&json!(21), &json!(23))
        );
        viewed_by(&c.pool, post, "Última", "Paz").await;
        let second = page(&c.app, &c.ana, post, "paz", first["next"].as_i64()).await;
        assert_eq!(names(&second), expected[10..20], "{kind}");
        let third = page(&c.app, &c.ana, post, "paz", second["next"].as_i64()).await;
        assert_eq!(names(&third), [&expected[20], "Última Paz"], "{kind}");
        assert_eq!(third["next"], Value::Null, "{kind}");
    }
}

/// By name, in either order, whatever the case and the accents; nothing of
/// what is typed is a pattern.
#[sqlx::test(migrations = "./migrations")]
async fn the_readers_are_found_by_name(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = insert(&c.pool, c.ana_id, "post").await;
    for (first, last) in [("María", "Peña"), ("Martín", "Soto"), ("Omar", "D%Ángelo")] {
        viewed_by(&c.pool, post, first, last).await;
    }
    for (search, expected) in [
        ("mar", &["María Peña", "Martín Soto", "Omar D%Ángelo"][..]),
        ("MARIA", &["María Peña"]),
        ("maría pe", &["María Peña"]),
        ("pena mar", &["María Peña"]),
        ("ángelo", &["Omar D%Ángelo"]),
        ("d%", &["Omar D%Ángelo"]),
        ("%", &["Omar D%Ángelo"]),
        ("_", &[]),
        ("\\", &[]),
        // Not by e-mail, which the list does not say.
        ("nexo.test", &[]),
        ("Ramiro Paz", &[]),
    ] {
        let page = page(&c.app, &c.ana, post, search, None).await;
        assert_eq!(names(&page), expected, "{search}");
        assert_eq!(page["total"], expected.len(), "{search}");
        assert_eq!(page["everyone"], 3, "{search}");
    }
    let long = "a".repeat(crate::employees::users::MAX_SEARCH_CHARS + 1);
    let (_, text) = readers(&c.app, Some(&c.ana), &post.to_string(), &long, None).await;
    let why = crate::employees::users::SEARCH_TOO_LONG;
    assert!(text.contains(why), "{text}");
}

/// Neither the feeds nor the pages say who viewed anything, not even to who
/// may ask for it.
#[sqlx::test(migrations = "./migrations")]
async fn the_names_are_in_no_feed_nor_page(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for (kind, path) in PAGES {
        let post = insert(&c.pool, c.ana_id, kind).await;
        let id = viewed_by(&c.pool, post, "Zulema", "Quispe").await;
        let unsaid = |text: &str| {
            for secret in ["Zulema", "Quispe", &id.to_string()] {
                assert!(!text.contains(secret), "{kind}: {secret}: {text}");
            }
        };
        for session in [&c.ana, &c.beto, &c.admin] {
            assert_eq!(told(&c.app, session, kind, post).await.0, 1, "{kind}");
            for text in feeds(&c.app, session, kind).await {
                unsaid(&text);
            }
        }
        // Still counted; and Celebraciones, which is beside the feed and has
        // the anniversaries of whoever is active, does not say it either.
        set_legajo_status(&c.pool, id, "inactive").await;
        for session in [&c.ana, &c.beto, &c.admin] {
            assert_eq!(told(&c.app, session, kind, post).await.0, 1, "{kind}");
            let (_, body) = card(&c.app, session, path, post).await;
            for text in feeds(&c.app, session, kind).await.into_iter().chain([body]) {
                unsaid(&text);
            }
        }
    }
}

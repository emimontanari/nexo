//! The six reactions through HTTP (T7 of `odd/tasks/muro-interaccion.md`;
//! S5, S10 and S11), on the wall and in the news: setting, replacing and
//! removing one's own; that a refusal writes nothing; one per person, also
//! with two requests at once; and the counters and the button of the card as
//! each one reads them. The picker, which opens in the browser, is proven in
//! `crate::muro::reactions`.

use leptos::serde_json::{from_str, json, Value};

use super::permissions_http::save_collaborator;
use super::*;
use crate::comms::{CreatePost, NewsFeed, ToggleReaction, WallFeed};
use crate::permissions::roles::DENIED;
use crate::permissions::{Permission, SystemRole};
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};

/// The kinds of publication, and the page of each.
const PAGES: [(&str, &str); 2] = [("post", "/panel/muro"), ("news", "/panel/noticias")];

/// The six, in the order of the design: (key, emoji, name).
const SIX: [(&str, &str, &str); 6] = [
    ("like", "👍", "Me gusta"),
    ("love", "❤️", "Me encanta"),
    ("clap", "👏", "Aplausos"),
    ("party", "🎉", "Festejo"),
    ("laugh", "😂", "Me divierte"),
    ("wow", "😮", "Me asombra"),
];

const GONE: &str = "La publicación no existe.";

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

/// Reacts to `post` with `kind`: the status and what is said.
async fn react(
    app: &axum::Router,
    session: Option<&str>,
    post: &str,
    kind: &str,
) -> (StatusCode, String) {
    let form = form_body(&[("post_id", post), ("kind", kind)]);
    let answer = form_post(app.clone(), ToggleReaction::PATH, &form, session).await;
    (answer.status(), body_text(answer).await)
}

/// [`react`], which goes through.
async fn reacts(app: &axum::Router, session: &str, post: Uuid, kind: &str) {
    let (status, text) = react(app, Some(session), &post.to_string(), kind).await;
    assert_eq!(status, StatusCode::OK, "{kind}: {text}");
}

/// Every reaction stored, whole.
async fn stored(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT to_jsonb(r)::text FROM post_reactions r ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// What the feed of `kind` says to `session` of the reactions to `post`:
/// how many of each, and theirs.
async fn told(app: &axum::Router, session: &str, kind: &str, post: Uuid) -> (Value, Value) {
    let path = if kind == "news" {
        NewsFeed::PATH
    } else {
        WallFeed::PATH
    };
    let answer = form_post(app.clone(), path, "", Some(session)).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let page: Value = from_str(&body_text(answer).await).unwrap();
    let rows = page["rows"].as_array().expect("a page has rows");
    let row = rows
        .iter()
        .find(|row| row["id"] == json!(post))
        .expect("the publication");
    (row["reactions"].clone(), row["my_reaction"].clone())
}

/// How many of each, as the feed says it.
fn counts(of: &[(&str, i64)]) -> Value {
    of.iter()
        .map(|(kind, count)| json!({ "kind": kind, "count": count }))
        .collect()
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

/// The names of the counters of a card, each with whether it is pressed.
fn counters(card: &str) -> Vec<(String, String)> {
    open_tags(card, "aria-pressed")
        .into_iter()
        .map(|tag| {
            assert!(tag.starts_with("<button"), "{tag}");
            let of = |name| attr(tag, name).unwrap_or_default().to_owned();
            (of("aria-label"), of("aria-pressed"))
        })
        .collect()
}

/// Each of the six sets it, another one replaces it and the same one removes
/// it: never more than one of the same person, and everybody reads it.
#[sqlx::test(migrations = "./migrations")]
async fn a_person_has_one_reaction_of_the_six(pool: sqlx::PgPool) {
    let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), "ana@nexo.test").await;
    let beto = login(app.clone(), "beto@nexo.test").await;
    for (of, path) in PAGES {
        let post = insert(&pool, ana_id, of).await;
        // From none, each one, and the same again.
        for (kind, _, _) in SIX {
            reacts(&app, &ana, post, kind).await;
            let one = counts(&[(kind, 1)]);
            assert_eq!(
                told(&app, &ana, of, post).await,
                (one.clone(), json!(kind)),
                "{of}"
            );
            assert_eq!(
                told(&app, &beto, of, post).await,
                (one, Value::Null),
                "{of}"
            );
            assert_eq!(stored(&pool).await.len(), 1, "{of}: {kind}");
            reacts(&app, &ana, post, kind).await;
            assert_eq!(
                told(&app, &ana, of, post).await,
                (json!([]), Value::Null),
                "{of}"
            );
            assert_eq!(stored(&pool).await, Vec::<String>::new(), "{of}: {kind}");
        }
        // One after the other, without removing it.
        for (kind, emoji, name) in SIX {
            reacts(&app, &ana, post, kind).await;
            assert_eq!(stored(&pool).await.len(), 1, "{of}: {kind}");
            let mine = card(&app, &ana, path, post).await;
            assert!(mine.contains(emoji), "{emoji}: {mine}");
            let own = format!("{name}, 1. Es tu reacción: tocá para quitarla");
            assert_eq!(counters(&mine), [(own, "true".into())], "{path}");
            let theirs = card(&app, &beto, path, post).await;
            let label = format!("{name}, 1");
            assert_eq!(counters(&theirs), [(label, "false".into())], "{path}");
        }
        reacts(&app, &ana, post, "wow").await;
        assert_eq!(stored(&pool).await, Vec::<String>::new(), "{of}");
    }
}

/// How many of each and the total, and what each one does with them; whoever
/// does not react reads them, without buttons.
#[sqlx::test(migrations = "./migrations")]
async fn the_card_counts_them_for_each_reader(pool: sqlx::PgPool) {
    seed_user(&pool, "sin-legajo@nexo.test", "admin").await;
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let mut people = vec![login(app.clone(), "ana@nexo.test").await];
    for name in ["beto", "caro", "dani", "eva"] {
        let email = format!("{name}@nexo.test");
        seed_linked_user(&pool, DEMO_ORG_ID, &email, "employee").await;
        people.push(login(app.clone(), &email).await);
    }
    let mut posts = Vec::new();
    for (of, path) in PAGES {
        let post = insert(&pool, author, of).await;
        // Nobody reacted: only the button, which says what it is for.
        let empty = card(&app, &people[0], path, post).await;
        assert_eq!(counters(&empty), [], "{path}");
        let group = open_tags(&empty, r#"aria-label="0 reacciones""#);
        assert_eq!(group.len(), 1, "{empty}");
        let button = open_tags(&empty, r#"aria-haspopup="true""#)[0];
        assert_eq!(attr(button, "aria-label"), Some("Reaccionar"), "{button}");
        assert_eq!(attr(button, "aria-expanded"), Some("false"), "{button}");
        assert!(empty.contains(">Reaccionar</span>"), "{empty}");

        for (person, kind) in people.iter().zip(["wow", "like", "clap", "like"]) {
            reacts(&app, person, post, kind).await;
        }
        let expected = counts(&[("like", 2), ("clap", 1), ("wow", 1)]);
        for (person, mine) in [
            (0, json!("wow")),
            (1, json!("like")),
            (2, json!("clap")),
            (3, json!("like")),
            (4, Value::Null),
        ] {
            let said = told(&app, &people[person], of, post).await;
            assert_eq!(said, (expected.clone(), mine), "{of}: {person}");
        }

        let seen = card(&app, &people[1], path, post).await;
        assert_eq!(
            counters(&seen),
            [
                ("Me gusta, 2. Es tu reacción: tocá para quitarla", "true"),
                ("Aplausos, 1", "false"),
                ("Me asombra, 1", "false"),
            ]
            .map(|(label, pressed)| (label.to_owned(), pressed.to_owned())),
            "{path}"
        );
        let group = open_tags(&seen, r#"aria-label="4 reacciones""#);
        assert_eq!(group.len(), 1, "{seen}");
        assert_eq!(attr(group[0], "role"), Some("group"), "{seen}");
        let button = open_tags(&seen, r#"aria-haspopup="true""#)[0];
        let change = Some("Cambiar tu reacción, Me gusta");
        assert_eq!(attr(button, "aria-label"), change, "{button}");
        // Beside the counters, the icon is enough.
        assert!(!seen.contains(">Reaccionar</span>"), "{seen}");
        // Nothing is open until it is asked for.
        assert!(!seen.contains("Elegí una reacción"), "{seen}");
        let other = card(&app, &people[4], path, post).await;
        let button = open_tags(&other, r#"aria-haspopup="true""#)[0];
        assert_eq!(attr(button, "aria-label"), Some("Reaccionar"), "{button}");
        posts.push((path, post));
    }

    // Without the permission, how many there are and nothing to press.
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let admin = login(app.clone(), "admin@nexo.test").await;
    let without: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Collaborator) && *p != Permission::WallReact)
        .collect();
    save_collaborator(app.clone(), &admin, &without).await;
    for (path, post) in posts {
        let seen = card(&app, &people[1], path, post).await;
        assert_eq!(counters(&seen), [], "{path}");
        assert!(!seen.contains(r#"aria-haspopup="true""#), "{seen}");
        for label in ["Me gusta, 2", "Aplausos, 1", "Me asombra, 1"] {
            let label = format!(r#"aria-label="{label}""#);
            assert_eq!(open_tags(&seen, &label).len(), 1, "{label}: {seen}");
        }
    }
}

/// What is not one of the six, a publication one does not read, and whoever
/// may not react: refused, and every reaction stays as it was.
#[sqlx::test(migrations = "./migrations")]
async fn what_is_refused_writes_nothing(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let beto_id = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let caro_id = seed_linked_user(&pool, DEMO_ORG_ID, "caro@nexo.test", "employee").await;
    let other = seed_org(&pool, "otra").await;
    seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
    let area: Uuid = sqlx::query_scalar(
        "WITH d AS (INSERT INTO departments (tenant_id, name) VALUES ($1, 'Pañol') RETURNING id) \
         UPDATE employees SET department_id = d.id FROM d WHERE employees.id = $2 RETURNING d.id",
    )
    .bind(DEMO_ORG_ID)
    .bind(beto_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let beto = login(app.clone(), "beto@nexo.test").await;
    let caro = login(app.clone(), "caro@nexo.test").await;
    let eva = login(app.clone(), "eva@otra.test").await;

    // One for everybody of each kind, with beto's reaction; and one that
    // only beto's área reads.
    let mut posts = Vec::new();
    for (of, _) in PAGES {
        let post = insert(&pool, ana_id, of).await;
        reacts(&app, &beto, post, "love").await;
        reacts(&app, &ana, post, "like").await;
        posts.push(post.to_string());
    }
    let to_the_area = Audience::of(vec![ValueKey {
        axis: AxisKey::Area,
        id: area,
    }])
    .to_field();
    let form = form_body(&[
        ("kind", "post"),
        ("body", "Del pañol"),
        ("audience", &to_the_area),
    ]);
    let answer = form_post(app.clone(), CreatePost::PATH, &form, Some(&beto)).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let hidden = body_text(answer).await.trim_matches('"').to_owned();
    let before = stored(&pool).await;
    assert_eq!(before.len(), 4);

    let missing = Uuid::new_v4().to_string();
    let refused = |session: Option<String>, post: String, kind: &'static str, why: &'static str| {
        let (app, pool, before) = (app.clone(), pool.clone(), before.clone());
        async move {
            let (status, text) = react(&app, session.as_deref(), &post, kind).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{kind}: {text}");
            assert!(text.contains(why), "{kind}: {text}");
            assert_eq!(stored(&pool).await, before, "{kind}: {why}");
        }
    };
    let as_ = |session: &String| Some(session.clone());
    for post in &posts {
        for kind in ["fire", "Like", "haha", "👍", ""] {
            refused(as_(&ana), post.clone(), kind, "Esa reacción no existe.").await;
            refused(as_(&beto), post.clone(), kind, "Esa reacción no existe.").await;
        }
        refused(None, post.clone(), "wow", "Necesitás iniciar sesión.").await;
        // Another company's, even for who administers theirs.
        refused(as_(&eva), post.clone(), "wow", GONE).await;
        // Nobody reacts without a legajo.
        let no_legajo = "Tu usuario no tiene un legajo asociado.";
        refused(as_(&admin), post.clone(), "wow", no_legajo).await;
    }
    refused(as_(&ana), hidden.clone(), "like", GONE).await;
    refused(as_(&ana), missing, "like", GONE).await;
    refused(as_(&ana), "no-es-un-id".into(), "like", "Id inválido.").await;

    // Whoever stopped being active, and whoever lost the permission: neither
    // theirs nor a new one.
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(caro_id)
        .execute(&pool)
        .await
        .unwrap();
    let signed_out = "Necesitás iniciar sesión.";
    refused(as_(&caro), posts[0].clone(), "like", signed_out).await;
    let without: Vec<Permission> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Collaborator) && *p != Permission::WallReact)
        .collect();
    save_collaborator(app.clone(), &admin, &without).await;
    for kind in ["love", "wow"] {
        refused(as_(&beto), posts[0].clone(), kind, DENIED).await;
        refused(as_(&beto), hidden.clone(), kind, DENIED).await;
    }
}

/// Two requests of the same person at once: as if one came after the other,
/// and never two reactions.
#[sqlx::test(migrations = "./migrations")]
async fn two_at_once_are_one_after_the_other(pool: sqlx::PgPool) {
    let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let ana = login(app.clone(), "ana@nexo.test").await;
    let both = |post: Uuid, one: &'static str, other: &'static str| {
        let (app, ana) = (app.clone(), ana.clone());
        async move {
            tokio::join!(
                reacts(&app, &ana, post, one),
                reacts(&app, &ana, post, other)
            );
        }
    };
    for _ in 0..15 {
        let post = insert(&pool, ana_id, "post").await;
        let kinds = || {
            sqlx::query_scalar::<_, String>("SELECT kind FROM post_reactions WHERE post_id = $1")
                .bind(post)
                .fetch_all(&pool)
        };
        // The same one, set and removed.
        both(post, "like", "like").await;
        assert_eq!(kinds().await.unwrap(), Vec::<String>::new());
        // Two others: whichever came last.
        both(post, "love", "wow").await;
        let now = kinds().await.unwrap();
        assert!(now == ["love"] || now == ["wow"], "{now:?}");
        reacts(&app, &ana, post, "clap").await;
        both(post, "party", "laugh").await;
        let now = kinds().await.unwrap();
        assert!(now == ["party"] || now == ["laugh"], "{now:?}");
        // Theirs, twice: removed and set again.
        reacts(&app, &ana, post, "like").await;
        both(post, "like", "like").await;
        assert_eq!(kinds().await.unwrap(), ["like"]);
        // Theirs and another one: removing the first never takes the other.
        both(post, "like", "wow").await;
        let now = kinds().await.unwrap();
        assert!(now == ["like"] || now == ["wow"], "{now:?}");
    }
}

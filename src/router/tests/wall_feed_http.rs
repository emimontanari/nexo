//! The feed of the Muro and of Noticias in pages, through HTTP (T6 of
//! `odd/tasks/muro-interaccion.md`; S11): the page each one gets with its
//! «Cargar más», and the pages after it as the browser asks for them, whole
//! and without repeating whatever is published, deleted or pinned meanwhile,
//! and only with what each one may read. What the page does with them is
//! proven in `crate::muro::pages`.

use leptos::serde_json::{from_str, Value};

use super::*;
use crate::comms::{
    CreatePost, DeletePost, FeedAgain, NewsFeed, PinPost, WallFeed, FEED_AGAIN_MAX,
};
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};

/// The kinds of publication, and the page of each.
const PAGES: [(&str, &str); 2] = [("post", "/panel/muro"), ("news", "/panel/noticias")];

/// Publishes `body` for the whole company, straight into the table.
async fn insert(pool: &sqlx::PgPool, author: Uuid, kind: &str, body: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO posts (tenant_id, author_id, kind, body) \
         SELECT tenant_id, id, $2, $3 FROM employees WHERE id = $1 RETURNING id",
    )
    .bind(author)
    .bind(kind)
    .bind(body)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// «Aviso-01» to «Aviso-`last`», from the last one to the first.
fn notices(first: usize, last: usize) -> Vec<String> {
    (first..=last)
        .rev()
        .map(|n| format!("Aviso-{n:02}"))
        .collect()
}

/// Does `form` as `session`, which goes through; what it answers.
async fn does(app: &axum::Router, path: &str, session: &str, form: &[(&str, &str)]) -> String {
    let answer = form_post(app.clone(), path, &form_body(form), Some(session)).await;
    let (status, text) = (answer.status(), body_text(answer).await);
    assert_eq!(status, StatusCode::OK, "{text}");
    text.trim_matches('"').to_owned()
}

/// Asks for the page of the feed of `kind` after `after`: the status and
/// what it answers.
async fn ask(
    app: &axum::Router,
    kind: &str,
    session: &str,
    after: Option<&str>,
) -> (StatusCode, String) {
    let path = if kind == "news" {
        NewsFeed::PATH
    } else {
        WallFeed::PATH
    };
    let form: Vec<(&str, &str)> = after.map(|after| ("after", after)).into_iter().collect();
    let answer = form_post(app.clone(), path, &form_body(&form), Some(session)).await;
    (answer.status(), body_text(answer).await)
}

/// A page of a feed: what it says of each publication, how many there are,
/// and where the next one starts.
struct Page {
    bodies: Vec<String>,
    total: u64,
    next: Option<String>,
}

/// [`ask`], which goes through.
async fn read(app: &axum::Router, kind: &str, session: &str, after: Option<&str>) -> Page {
    page_in(ask(app, kind, session, after).await)
}

/// The feed of `kind` read again down to the place `down_to`.
async fn again(app: &axum::Router, kind: &str, session: &str, down_to: &str) -> Page {
    let news = (kind == "news").to_string();
    let form = form_body(&[("news", &news), ("down_to", down_to)]);
    let answer = form_post(app.clone(), FeedAgain::PATH, &form, Some(session)).await;
    page_in((answer.status(), body_text(answer).await))
}

/// The page in an answer that went through.
fn page_in((status, text): (StatusCode, String)) -> Page {
    assert_eq!(status, StatusCode::OK, "{text}");
    let page: Value = from_str(&text).unwrap();
    let rows = page["rows"].as_array().expect("a page has rows");
    Page {
        bodies: rows
            .iter()
            .map(|row| row["body"].as_str().unwrap().to_owned())
            .collect(),
        total: page["total"].as_u64().expect("a page has a total"),
        next: page["next"].as_i64().map(|next| next.to_string()),
    }
}

/// Every page of the feed of `kind`, from the first one, and the total each
/// one says.
async fn walk(app: &axum::Router, kind: &str, session: &str) -> (Vec<Vec<String>>, Vec<u64>) {
    let (mut pages, mut totals) = (Vec::new(), Vec::new());
    let mut after = None;
    loop {
        let page = read(app, kind, session, after.as_deref()).await;
        pages.push(page.bodies);
        totals.push(page.total);
        assert!(pages.len() < 20, "it ends: {pages:?}");
        match page.next {
            Some(next) => after = Some(next),
            None => return (pages, totals),
        }
    }
}

/// The «Aviso» shown in `html`, in its order.
fn shown(html: &str) -> Vec<String> {
    html.match_indices(">Aviso-")
        .map(|(at, _)| html[at + 1..at + 9].to_owned())
        .collect()
}

/// The page of `path` for `session`.
async fn screen(app: &axum::Router, path: &str, session: &str) -> String {
    let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}");
    assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    body
}

/// How many «Cargar más» `html` has.
fn buttons(html: &str) -> usize {
    html.matches(">Cargar más<").count()
}

/// The page comes with the pinned ones, all of them, and the ten newest of
/// the rest, by the order they were published in and not by their dates; the
/// next pages bring the rest, each one once.
#[sqlx::test(migrations = "./migrations")]
async fn the_page_has_the_first_ones_and_the_rest_comes_in_pages(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    for (kind, path) in PAGES {
        let mut ids = Vec::new();
        for body in notices(1, 25).iter().rev() {
            ids.push(insert(&pool, author, kind, body).await);
        }
        // Every one of the same instant: the dates say nothing.
        sqlx::query("UPDATE posts SET created_at = '2026-01-05 10:00'")
            .execute(&pool)
            .await
            .unwrap();
        // One of the first page, one of the last, and one between them.
        for n in [2, 24, 12] {
            let id = ids[n - 1].to_string();
            does(
                &app,
                PinPost::PATH,
                &admin,
                &[("post_id", &id), ("pinned", "true")],
            )
            .await;
        }
        let pinned = ["Aviso-12", "Aviso-24", "Aviso-02"].map(str::to_owned);
        let rest: Vec<String> = notices(1, 25)
            .into_iter()
            .filter(|body| !pinned.contains(body))
            .collect();
        let first = [&pinned[..], &rest[..10]].concat();

        for session in [&admin, &ana] {
            let html = screen(&app, path, session).await;
            assert_eq!(shown(&html), first, "{path}");
            assert_eq!(buttons(&html), 1, "{path}");
            assert!(!html.contains(" de 25<"), "{path}: {html}");
            assert!(!html.contains("Volver arriba"), "{path}: {html}");
            assert!(!html.contains("No hay más"), "{path}");
            // Its own room is all there is between it and the last card: the
            // box of the list and it does not space them.
            if kind == "news" {
                let list = html.find(r#"<ul class="space-y-4">"#).expect("the news");
                assert!(html[..list].ends_with("<div>"), "{path}: {html}");
            }
            // Nothing else is sent with it.
            for body in &rest[10..] {
                assert!(!html.contains(body.as_str()), "{path}: {body}");
            }
            let (pages, totals) = walk(&app, kind, session).await;
            let expected = [first.clone(), rest[10..20].to_vec(), rest[20..].to_vec()];
            assert_eq!(pages, expected, "{kind}");
            assert_eq!(totals, [25; 3], "{kind}");
        }
    }
}

/// A publication, pinned or not, and its comments are dated in the zone of
/// the company, which may be another day than in UTC.
#[sqlx::test(migrations = "./migrations")]
async fn the_dates_are_those_of_the_company(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    for (kind, _) in PAGES {
        let pinned = insert(&pool, author, kind, "Aviso-01").await;
        insert(&pool, author, kind, "Aviso-02").await;
        let form = [("post_id", &*pinned.to_string()), ("pinned", "true")];
        does(&app, PinPost::PATH, &admin, &form).await;
    }
    for sql in [
        "UPDATE posts SET created_at = '2026-03-05T01:30:00Z'",
        "INSERT INTO post_comments (tenant_id, post_id, author_id, body, created_at) \
         SELECT tenant_id, id, author_id, 'Listo', '2026-03-05T02:45:00Z' FROM posts",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    for (zone, post, comment) in [
        (
            "America/Argentina/Buenos_Aires",
            ">04/03 22:30<",
            ">04/03 23:45<",
        ),
        ("Europe/Madrid", ">05/03 02:30<", ">05/03 03:45<"),
    ] {
        sqlx::query("UPDATE organizations SET time_zone = $2 WHERE id = $1")
            .bind(DEMO_ORG_ID)
            .bind(zone)
            .execute(&pool)
            .await
            .unwrap();
        for (_, path) in PAGES {
            let html = screen(&app, path, &admin).await;
            assert_eq!(html.matches(post).count(), 2, "{zone}: {path}: {html}");
            assert_eq!(html.matches(comment).count(), 2, "{zone}: {path}: {html}");
        }
    }
}

/// The tag of the card of the publication `id` and what is in it, without
/// the ids of `without`.
fn card(html: &str, id: Uuid, without: &[Uuid]) -> (String, String) {
    let tag = open_tags(html, &format!(r#"data-post="{id}""#))
        .into_iter()
        .find(|tag| tag.starts_with("<article"))
        .unwrap_or_else(|| panic!("no card of the wall: {html}"));
    let inside = &html[html.find(tag).unwrap() + tag.len()..];
    let mut inside = inside[..inside.find("</article>").unwrap()].to_owned();
    for id in without {
        inside = inside.replace(&id.to_string(), "ID");
    }
    (tag.to_owned(), inside)
}

/// Noticias has the card of the Muro: the same publication reads the same in
/// both, for who moderates and for who does not. Only a news item has the
/// blue rule and, pinned, says so in its card.
#[sqlx::test(migrations = "./migrations")]
async fn the_wall_and_the_news_have_the_same_card(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let long = "Hola a todos. ".repeat(30);
    let mut ids = Vec::new();
    for (kind, _) in PAGES {
        let id = insert(&pool, author, kind, long.trim()).await;
        sqlx::query(
            "UPDATE posts SET title = 'Horarios', created_at = '2026-12-04 11:05-03' \
             WHERE id = $1",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO post_reactions (tenant_id, post_id, employee_id, kind) \
             VALUES ($1, $2, $3, 'like')",
        )
        .bind(DEMO_ORG_ID)
        .bind(id)
        .bind(ana_id)
        .execute(&pool)
        .await
        .unwrap();
        let comment: Uuid = sqlx::query_scalar(
            "INSERT INTO post_comments (tenant_id, post_id, author_id, body, created_at) \
             VALUES ($1, $2, $3, 'Muy bien', '2026-12-05 10:00-03') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(id)
        .bind(ana_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        ids.push([id, comment]);
    }
    // Who reads it, whether they reacted, and the menus they find.
    for (session, pressed, menus) in [(&admin, "false", 2), (&ana, "true", 1)] {
        let mut cards = Vec::new();
        for ((_, path), ids) in PAGES.iter().zip(&ids) {
            cards.push(card(&screen(&app, path, session).await, ids[0], ids));
        }
        let [(wall_tag, wall), (news_tag, news)] = &cards[..] else {
            panic!("two cards");
        };
        assert_eq!(news, wall);
        assert!(has_class(news_tag, "border-l-brand-600"), "{news_tag}");
        assert!(!has_class(wall_tag, "border-l-brand-600"), "{wall_tag}");
        for text in [
            ">Test Prueba<",
            ">04/12 11:05<",
            ">Horarios</h3>",
            ">Ver más</button>",
            ">Comentar</button>",
            ">1 comentario<",
            ">Muy bien<",
            ">Enviar</button>",
        ] {
            assert!(news.contains(text), "{text}: {news}");
        }
        let reaction = open_tags(news, "aria-pressed")[0];
        assert_eq!(attr(reaction, "aria-pressed"), Some(pressed), "{news}");
        let found = open_tags(news, r#"aria-haspopup="menu""#).len();
        assert_eq!(found, menus, "{news}");
        for old in ["<details", "❤️"] {
            assert!(!news.contains(old), "{old}: {news}");
        }
    }
    for ((_, path), [id, _]) in PAGES.iter().zip(&ids) {
        let form = [("post_id", &*id.to_string()), ("pinned", "true")];
        does(&app, PinPost::PATH, &admin, &form).await;
        let (_, card) = card(&screen(&app, path, &ana).await, *id, &[]);
        let marks = card.matches(">Fijada<").count();
        assert_eq!(marks, usize::from(*path == "/panel/noticias"), "{card}");
    }
}

/// Without more than a page there is nothing to load, and nothing says so.
#[sqlx::test(migrations = "./migrations")]
async fn there_is_a_button_only_when_there_is_more(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    for (kind, path) in PAGES {
        let html = screen(&app, path, &admin).await;
        assert!(html.contains("Todavía no hay"), "{path}: {html}");
        assert_eq!(buttons(&html), 0, "{path}");
        assert!(!html.contains("No hay más"), "{path}");
        for body in notices(1, 10).iter().rev() {
            insert(&pool, author, kind, body).await;
        }
        let html = screen(&app, path, &admin).await;
        assert_eq!(shown(&html), notices(1, 10), "{path}");
        assert_eq!(buttons(&html), 0, "{path}");
        assert!(!html.contains("No hay más"), "{path}");
        assert!(!html.contains("Todavía no hay"), "{path}");

        insert(&pool, author, kind, "Aviso-11").await;
        let html = screen(&app, path, &admin).await;
        assert_eq!(shown(&html), notices(2, 11), "{path}");
        assert_eq!(buttons(&html), 1, "{path}");
    }
}

/// What is published, deleted or pinned between two pages neither repeats
/// nor hides any other, not even when the page ended in the deleted one.
#[sqlx::test(migrations = "./migrations")]
async fn a_page_goes_on_where_the_other_ended(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    for (kind, _) in PAGES {
        let mut ids = Vec::new();
        for body in notices(1, 25).iter().rev() {
            ids.push(insert(&pool, author, kind, body).await.to_string());
        }
        let first = read(&app, kind, &admin, None).await;
        assert_eq!(first.bodies, notices(16, 25), "{kind}");
        let after = first.next.as_deref();

        does(
            &app,
            CreatePost::PATH,
            &admin,
            &[("kind", kind), ("body", "Recién publicada")],
        )
        .await;
        // The last one of that page, and one of the next.
        for n in [16, 13] {
            does(
                &app,
                DeletePost::PATH,
                &admin,
                &[("post_id", ids[n - 1].as_str())],
            )
            .await;
        }
        let second = read(&app, kind, &admin, after).await;
        let expected: Vec<String> = notices(5, 15)
            .into_iter()
            .filter(|body| body != "Aviso-13")
            .collect();
        assert_eq!(second.bodies, expected, "{kind}");
        assert_eq!(second.total, 24, "{kind}");

        // A pinned one is only among the pinned ones.
        does(
            &app,
            PinPost::PATH,
            &admin,
            &[("post_id", ids[2].as_str()), ("pinned", "true")],
        )
        .await;
        let last = read(&app, kind, &admin, second.next.as_deref()).await;
        assert_eq!(last.bodies, ["Aviso-04", "Aviso-02", "Aviso-01"], "{kind}");
        assert_eq!(last.next, None, "{kind}");
        let first = read(&app, kind, &admin, None).await;
        assert_eq!(first.bodies[..2], ["Aviso-03", "Recién publicada"]);
        assert_eq!(first.bodies.len(), 11, "{kind}");
    }
}

/// Read again, it comes whole in one answer, from the top down to where it
/// was loaded, whatever was published, deleted, pinned or unpinned
/// meanwhile: nothing is missing nor twice, and the next page goes on there.
#[sqlx::test(migrations = "./migrations")]
async fn read_again_it_comes_whole_down_to_where_it_was_loaded(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let everything = i64::MIN.to_string();
    for (kind, _) in PAGES {
        let nothing = again(&app, kind, &admin, &everything).await;
        assert_eq!((nothing.bodies.len(), nothing.total), (0, 0), "{kind}");
        assert_eq!(nothing.next, None, "{kind}");
        let mut ids = Vec::new();
        for body in notices(1, 25).iter().rev() {
            ids.push(insert(&pool, author, kind, body).await.to_string());
        }
        // Two pages are loaded: down to the sixth.
        let first = read(&app, kind, &admin, None).await;
        let second = read(&app, kind, &admin, first.next.as_deref()).await;
        let floor = second.next.unwrap();

        let page = again(&app, kind, &admin, &floor).await;
        assert_eq!(page.bodies, notices(6, 25), "{kind}");
        assert_eq!((page.total, page.next.as_ref()), (25, Some(&floor)));
        // Nothing was loaded, or less than a page: the first one.
        for less in [i64::MAX.to_string(), first.next.clone().unwrap()] {
            let page = again(&app, kind, &admin, &less).await;
            assert_eq!(page.bodies, first.bodies, "{kind}: {less}");
            assert_eq!(page.next, first.next, "{kind}: {less}");
        }
        // To the end.
        let page = again(&app, kind, &admin, &everything).await;
        assert_eq!(page.bodies, notices(1, 25), "{kind}");
        assert_eq!((page.total, page.next), (25, None), "{kind}");

        // One of the second page is pinned; it is only at the top.
        let pin = |n: usize, pinned: &'static str| {
            let form = [("post_id", ids[n - 1].clone()), ("pinned", pinned.into())];
            let (app, admin) = (&app, &admin);
            async move {
                let form = form.each_ref().map(|(name, value)| (*name, value.as_str()));
                does(app, PinPost::PATH, admin, &form).await;
            }
        };
        pin(8, "true").await;
        let page = again(&app, kind, &admin, &floor).await;
        let mut rest = notices(6, 25);
        rest.retain(|body| body != "Aviso-08");
        let expected = [vec!["Aviso-08".to_owned()], rest].concat();
        assert_eq!(page.bodies, expected, "{kind}");
        assert_eq!((page.total, page.next.as_ref()), (25, Some(&floor)));
        // Unpinned, it is back in its place.
        pin(8, "false").await;
        let page = again(&app, kind, &admin, &floor).await;
        assert_eq!(page.bodies, notices(6, 25), "{kind}");

        // The one it was loaded down to is pinned: the next page brings the
        // rest all the same. Unpinned, it is there again.
        pin(6, "true").await;
        let page = again(&app, kind, &admin, &floor).await;
        let expected = [vec!["Aviso-06".to_owned()], notices(7, 25)].concat();
        assert_eq!(page.bodies, expected, "{kind}");
        let below = read(&app, kind, &admin, page.next.as_deref()).await;
        assert_eq!(below.bodies, notices(1, 5), "{kind}");
        pin(6, "false").await;

        // One is published, and one of each page is deleted.
        insert(&pool, author, kind, "Aviso-26").await;
        for n in [20, 9] {
            let form = [("post_id", ids[n - 1].as_str())];
            does(&app, DeletePost::PATH, &admin, &form).await;
        }
        let page = again(&app, kind, &admin, &floor).await;
        let mut expected = notices(6, 26);
        expected.retain(|body| body != "Aviso-20" && body != "Aviso-09");
        assert_eq!(page.bodies, expected, "{kind}");
        assert_eq!((page.total, page.next), (24, Some(floor)), "{kind}");
    }
}

/// It never brings more than so many: beyond that, the first page, and the
/// rest as it was loaded the first time.
#[sqlx::test(migrations = "./migrations")]
async fn read_again_it_brings_only_so_many(pool: sqlx::PgPool) {
    let author = seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let everything = i64::MIN.to_string();
    for (kind, _) in PAGES {
        for n in 1..=FEED_AGAIN_MAX {
            insert(&pool, author, kind, &format!("Aviso {n}")).await;
        }
        let page = again(&app, kind, &admin, &everything).await;
        assert_eq!(page.bodies.len(), FEED_AGAIN_MAX as usize, "{kind}");
        assert_eq!(page.next, None, "{kind}");

        insert(&pool, author, kind, "Una más").await;
        let page = again(&app, kind, &admin, &everything).await;
        let first = read(&app, kind, &admin, None).await;
        assert_eq!(page.bodies, first.bodies, "{kind}");
        assert_eq!(page.bodies.len(), 10, "{kind}");
        assert_eq!(page.total, FEED_AGAIN_MAX as u64 + 1, "{kind}");
        assert!(page.next.is_some() && page.next == first.next, "{kind}");
    }
}

/// Each one reads, page by page, what is addressed to them and what they
/// wrote, and no count says that there is more; whatever the page says it
/// starts after, it never brings anything else.
#[sqlx::test(migrations = "./migrations")]
async fn no_page_has_what_its_reader_does_not_read(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let beto_id = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Otra', 'otra') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mara_id = seed_linked_user(&pool, other, "mara@otra.test", "admin").await;
    let area: Uuid = sqlx::query_scalar(
        "WITH d AS (INSERT INTO departments (tenant_id, name) VALUES ($1, 'Pañol') RETURNING id) \
         UPDATE employees SET department_id = d.id FROM d WHERE employees.id = $2 RETURNING d.id",
    )
    .bind(DEMO_ORG_ID)
    .bind(beto_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let to_the_area = Audience::of(vec![ValueKey {
        axis: AxisKey::Area,
        id: area,
    }])
    .to_field();
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let beto = login(app.clone(), "beto@nexo.test").await;
    let mara = login(app.clone(), "mara@otra.test").await;

    for (kind, path) in PAGES {
        // The even ones are only for beto's área; ana wrote one of those.
        for n in 1..=24 {
            let body = format!("Aviso-{n:02}");
            let mut form = vec![("kind", kind), ("body", body.as_str())];
            if n % 2 == 0 {
                form.push(("audience", &to_the_area));
            }
            let id = does(&app, CreatePost::PATH, &admin, &form).await;
            if n == 4 {
                sqlx::query("UPDATE posts SET author_id = $1 WHERE id = $2::uuid")
                    .bind(ana_id)
                    .bind(&id)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            if n % 5 == 0 {
                insert(&pool, mara_id, kind, "De la otra empresa").await;
            }
        }
        let all = notices(1, 24);
        let anas: Vec<String> = (1..=24)
            .rev()
            .filter(|n| n % 2 == 1 || *n == 4)
            .map(|n| format!("Aviso-{n:02}"))
            .collect();
        for (session, expected) in [(&admin, &all), (&beto, &all), (&ana, &anas)] {
            let (pages, totals) = walk(&app, kind, session).await;
            assert_eq!(pages.concat(), *expected, "{kind}");
            assert!(pages[..pages.len() - 1].iter().all(|page| page.len() == 10));
            assert!(totals.iter().all(|total| *total == expected.len() as u64));
            let page = again(&app, kind, session, &i64::MIN.to_string()).await;
            assert_eq!(page.bodies, *expected, "{kind}");
            assert_eq!(page.total, expected.len() as u64, "{kind}");
        }
        let page = again(&app, kind, &mara, &i64::MIN.to_string()).await;
        assert_eq!(page.bodies, ["De la otra empresa"; 4], "{kind}");
        let html = screen(&app, path, &ana).await;
        assert_eq!(shown(&html), anas[..10], "{path}");
        assert_eq!(buttons(&html), 1, "{path}");
        let (pages, totals) = walk(&app, kind, &mara).await;
        assert_eq!(pages, [vec!["De la otra empresa".to_owned(); 4]], "{kind}");
        assert_eq!(totals, [4], "{kind}");

        // Where a page of somebody else starts, or nowhere.
        let beyond = i64::MAX.to_string();
        let admins = read(&app, kind, &admin, None).await.next.unwrap();
        for after in [beyond.as_str(), admins.as_str(), "0", "-1"] {
            for (session, theirs) in [(&ana, &anas), (&mara, &pages[0])] {
                let page = read(&app, kind, session, Some(after)).await;
                assert!(
                    page.bodies.iter().all(|body| theirs.contains(body)),
                    "{kind}: {after}: {:?}",
                    page.bodies
                );
                assert_eq!(page.total, theirs.len() as u64, "{kind}: {after}");
                assert!(page.bodies.len() <= 10, "{kind}: {after}");
                if ["0", "-1"].contains(&after) {
                    assert!(page.bodies.is_empty(), "{kind}: {after}");
                }
            }
        }
        for after in ["hola", "1 OR 1=1", "9223372036854775808"] {
            let (status, text) = ask(&app, kind, &ana, Some(after)).await;
            assert!(!status.is_success(), "{kind}: {after}: {text}");
            assert!(!text.contains("Aviso"), "{kind}: {after}: {text}");
        }
    }
}

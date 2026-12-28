//! Scheduling a publication of the wall through HTTP (T12 of
//! `odd/tasks/muro-interaccion.md`; S7 and S12): what is scheduled and what
//! is refused; that until its time only its author has it, and only in
//! «Programadas»; that then it comes out once, above what was published
//! before and below what is published after; changing it and cancelling it.
//!
//! Every instant is that of the test-only `x-test-now`.

use leptos::serde_json::{from_str, json, Value};

use super::permissions_http::save_collaborator;
use super::*;
use crate::comms::{
    AddComment, CancelScheduled, CreatePost, DeleteComment, DeletePost, EditComment, EditPost,
    EditScheduled, FeedAgain, MoreComments, PinPost, PostReaders, RecordViews, ScheduledPosts,
    ToggleReaction, VotePoll, WallFeed,
};
use crate::culture::CreateRecognition;
use crate::permissions::roles::DENIED;
use crate::permissions::{Permission, SystemRole};
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};
use crate::settings::catalog::DeleteCatalogEntry;

/// 11:00 of a Monday in Buenos Aires, the zone of the company.
const NOW: &str = "2026-12-28T14:00:00Z";
/// Tomorrow at 9:00 there; a second before, that instant, and later.
const TIME: &str = "2026-12-29T09:00";
const BEFORE: &str = "2026-12-29T11:59:59Z";
const DUE: &str = "2026-12-29T12:00:00Z";
const LATER: &str = "2026-12-31T15:00:00Z";

const GONE: &str = "La publicación no existe.";
const COMMENT_GONE: &str = "El comentario no existe.";
const PAST: &str = "Elegí una fecha y una hora que todavía no hayan pasado.";
const NO_TIME: &str = "Elegí la fecha y la hora de publicación.";
const CAME_OUT: &str = "La publicación ya salió: está en el Muro.";
const CLOSES_BEFORE: &str = "La encuesta tiene que cerrar después de publicarse.";

/// Asks for `path` with `form` at the instant `now`.
async fn ask(
    app: &axum::Router,
    path: &str,
    session: Option<&str>,
    now: &str,
    form: &[(&str, &str)],
) -> (StatusCode, String) {
    let mut request = form_request(path, &form_body(form), session);
    request
        .headers_mut()
        .insert("x-test-now", now.parse().unwrap());
    let answer = app.clone().oneshot(request).await.unwrap();
    (answer.status(), body_text(answer).await)
}

/// [`ask`], which goes through.
async fn does(
    app: &axum::Router,
    path: &str,
    session: &str,
    now: &str,
    form: &[(&str, &str)],
) -> Value {
    let (status, text) = ask(app, path, Some(session), now, form).await;
    assert_eq!(status, StatusCode::OK, "{path}: {text}");
    from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}: {text}"))
}

/// Tomorrow at 9:00, or a minute from now: its author has it in
/// «Programadas», by when each comes out, on the clock of the company, and
/// whoever else asks, theirs. One without a time is published, as before.
#[sqlx::test(migrations = "./migrations")]
async fn it_is_scheduled_for_its_author_only(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let ventas = area(c.ventas);
    let poll = brindis().to_string();
    let one = [("publish_at", TIME), ("audience", ventas.as_str())];
    let one = publishes(&c.app, &c.ana, NOW, " Mañana ", &one).await;
    let two = [("publish_at", " 2026-12-28T11:01 "), ("poll", &poll)];
    let two = publishes(&c.app, &c.ana, NOW, "", &two).await;
    // A blank time is none: it is what the composer sends without one.
    publishes(&c.app, &c.ana, NOW, "Ahora", &[("publish_at", "")]).await;

    let expected = json!({
        "rows": [
            {
                "id": two,
                "body": "",
                "label": "Everyone",
                "audience": "Everyone",
                "at": "2026-12-28T11:01:00",
                "poll": brindis(),
            },
            {
                "id": one,
                "body": "Mañana",
                "label": { "Segments": [{ "axis": "Área", "values": ["Ventas"] }] },
                "audience": { "Segments": [{ "axis": "Area", "id": c.ventas }] },
                "at": "2026-12-29T09:00:00",
                "poll": null,
            },
        ],
        "now": "2026-12-28T11:00:00",
        "zone": "Hora de Buenos Aires (GMT-3)",
    });
    assert_eq!(pending(&c.app, &c.ana, NOW).await, expected);
    for session in [&c.beto, &c.admin, &c.eva] {
        assert_eq!(pending(&c.app, session, NOW).await["rows"], json!([]));
    }
    for session in [&c.ana, &c.beto, &c.admin] {
        let page = feed(&c.app, session, NOW, None).await;
        assert_eq!((bodies(&page), &page["total"]), (vec!["Ahora"], &json!(1)));
    }
}

/// Now, a minute ago, a time that is none, a poll that closes before; and
/// who may not publish, or not to that audience: nothing is written.
#[sqlx::test(migrations = "./migrations")]
async fn what_is_not_right_is_not_scheduled(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let create = CreatePost::PATH;
    let form = |at: &'static str| [("kind", "post"), ("body", "Hola"), ("publish_at", at)];
    for (at, why) in [
        ("2026-12-28T11:00", PAST),
        ("2026-12-28T10:59", PAST),
        ("2025-12-29T09:00", PAST),
        ("T09:00", NO_TIME),
        ("2026-12-29T", NO_TIME),
        ("2026-02-30T09:00", NO_TIME),
        ("mañana", NO_TIME),
    ] {
        refused(&c, create, Some(&c.ana), NOW, &form(at), why).await;
    }
    let blank = [("kind", "post"), ("body", " "), ("publish_at", TIME)];
    let empty = "La publicación no puede estar vacía.";
    refused(&c, create, Some(&c.ana), NOW, &blank, empty).await;
    // The news are not scheduled.
    let news = [("kind", "news"), ("body", "Hola"), ("publish_at", TIME)];
    let never = "Las noticias no se programan.";
    refused(&c, create, Some(&c.admin), NOW, &news, never).await;
    // To one of nobody's: chosen and checked as it is scheduled.
    let nowhere = area(Uuid::new_v4());
    let mut to = form(TIME).to_vec();
    to.push(("audience", &nowhere));
    let missing = crate::segments::VALUE_NOT_FOUND;
    refused(&c, create, Some(&c.ana), NOW, &to, missing).await;
    // The poll closes after it comes out.
    for closes in ["2026-12-29T09:00", "2026-12-28T18:00"] {
        let mut poll = brindis();
        poll["closes"] = json!(closes);
        let poll = poll.to_string();
        let mut asks = form(TIME).to_vec();
        asks.push(("poll", &poll));
        refused(&c, create, Some(&c.ana), NOW, &asks, CLOSES_BEFORE).await;
    }
    let session = "Necesitás iniciar sesión.";
    refused(&c, create, None, NOW, &form(TIME), session).await;
    c.collaborators(&[], &[Permission::WallPost]).await;
    refused(&c, create, Some(&c.ana), NOW, &form(TIME), DENIED).await;
}

/// Publishes `body` now, or at `publish_at` when it says so: its id.
async fn publishes(
    app: &axum::Router,
    session: &str,
    now: &str,
    body: &str,
    also: &[(&str, &str)],
) -> Uuid {
    let mut form = vec![("kind", "post"), ("body", body)];
    form.extend(also);
    let id = does(app, CreatePost::PATH, session, now, &form).await;
    id.as_str().unwrap().parse().unwrap()
}

/// The feed of the wall: its page, and the texts in it.
async fn feed(app: &axum::Router, session: &str, now: &str, after: Option<i64>) -> Value {
    let after = after.map(|after| after.to_string());
    let form: Vec<(&str, &str)> = after.iter().map(|at| ("after", at.as_str())).collect();
    does(app, WallFeed::PATH, session, now, &form).await
}

fn bodies(page: &Value) -> Vec<&str> {
    let rows = page["rows"].as_array().expect("it has rows").iter();
    rows.map(|row| row["body"].as_str().unwrap()).collect()
}

/// What `session` has in «Programadas».
async fn pending(app: &axum::Router, session: &str, now: &str) -> Value {
    does(app, ScheduledPosts::PATH, session, now, &[]).await
}

/// Everything a publication is made of, as stored.
async fn stored(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT 'post ' || to_jsonb(p)::text FROM posts p \
         UNION ALL SELECT 'poll ' || to_jsonb(p)::text FROM polls p \
         UNION ALL SELECT 'option ' || to_jsonb(o)::text FROM poll_options o \
         UNION ALL SELECT 'vote ' || to_jsonb(v)::text FROM poll_votes v \
         UNION ALL SELECT 'comment ' || to_jsonb(c)::text FROM post_comments c \
         UNION ALL SELECT 'reaction ' || to_jsonb(r)::text FROM post_reactions r \
         UNION ALL SELECT 'view ' || to_jsonb(v)::text FROM post_views v \
         UNION ALL SELECT 'audience ' || to_jsonb(a)::text FROM audiences a \
         UNION ALL SELECT 'value ' || to_jsonb(v)::text FROM audience_values v ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `path` with `form` is refused saying `why`, and writes nothing.
async fn refused(
    c: &Company,
    path: &str,
    session: Option<&str>,
    now: &str,
    form: &[(&str, &str)],
    why: &str,
) {
    let before = stored(&c.pool).await;
    let (status, text) = ask(&c.app, path, session, now, form).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {text}");
    assert!(text.contains(why), "{path} {form:?}: {why}: {text}");
    assert_eq!(stored(&c.pool).await, before, "{path} {form:?}");
}

/// The people of the área `id`, as a form says it.
fn area(id: Uuid) -> String {
    let axis = AxisKey::Area;
    Audience::of(vec![ValueKey { axis, id }]).to_field()
}

/// A poll that closes on the 30th at 18:00 in the company's zone.
fn brindis() -> Value {
    json!({
        "question": "¿Dónde hacemos el brindis?",
        "options": ["Terraza", "Bar"],
        "closes": "2026-12-30T18:00",
    })
}

/// The app of a company with an admin, Ana (of Ventas) and Beto, all with a
/// legajo, and Eva, of another company; and their sessions.
struct Company {
    pool: sqlx::PgPool,
    app: axum::Router,
    ana_id: Uuid,
    ventas: Uuid,
    admin: String,
    ana: String,
    beto: String,
    eva: String,
}

impl Company {
    async fn new(pool: sqlx::PgPool) -> Self {
        let other = seed_org(&pool, "otra").await;
        seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
        let ana_id = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
        seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
        seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
        let ventas: Uuid = sqlx::query_scalar(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE employees SET department_id = $1 WHERE id = $2")
            .bind(ventas)
            .bind(ana_id)
            .execute(&pool)
            .await
            .unwrap();
        let app = test_router(pool.clone());
        Self {
            admin: login(app.clone(), "admin@nexo.test").await,
            ana: login(app.clone(), "ana@nexo.test").await,
            beto: login(app.clone(), "beto@nexo.test").await,
            eva: login(app.clone(), "eva@otra.test").await,
            pool,
            app,
            ana_id,
            ventas,
        }
    }

    /// Colaborador with its defaults, and `more`, but not `less`.
    async fn collaborators(&self, more: &[Permission], less: &[Permission]) {
        let granted: Vec<Permission> = Permission::all()
            .filter(|p| p.default_for(SystemRole::Collaborator) || more.contains(p))
            .filter(|p| !less.contains(p))
            .collect();
        save_collaborator(self.app.clone(), &self.admin, &granted).await;
    }
}

/// Until its time nobody has it, its author, whoever moderates and
/// Administrador included: not in the feed, nor read again, nor by its id in
/// anything that takes one; as one that is not there, and nothing is
/// written.
#[sqlx::test(migrations = "./migrations")]
async fn until_its_time_it_is_not_there_for_anybody(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    // Beto moderates too; Administrador does already.
    c.collaborators(&[Permission::WallModerate], &[]).await;
    let poll = brindis().to_string();
    let also = [("publish_at", TIME), ("poll", poll.as_str())];
    let post = publishes(&c.app, &c.ana, NOW, "Mañana", &also).await;
    let one = |sql: &'static str| {
        let pool = c.pool.clone();
        async move {
            let id: Uuid = sqlx::query_scalar(sql)
                .bind(post)
                .fetch_one(&pool)
                .await
                .unwrap();
            id.to_string()
        }
    };
    let option = one("SELECT id FROM poll_options WHERE post_id = $1 AND position = 1").await;
    // One that no request writes, to ask for what is under it.
    let comment = one(
        "INSERT INTO post_comments (tenant_id, post_id, author_id, body) \
         SELECT tenant_id, id, author_id, 'Hola' FROM posts WHERE id = $1 RETURNING id",
    )
    .await;
    let it = post.to_string();
    let top = i64::MAX.to_string();
    for session in [&c.ana, &c.beto, &c.admin, &c.eva] {
        for now in [NOW, BEFORE] {
            let page = feed(&c.app, session, now, None).await;
            assert_eq!((&page["rows"], &page["total"]), (&json!([]), &json!(0)));
            let again = [("news", "false"), ("down_to", top.as_str())];
            let again = does(&c.app, FeedAgain::PATH, session, now, &again).await;
            assert_eq!((&again["rows"], &again["total"]), (&json!([]), &json!(0)));
        }
        let by_post = ("post_id", it.as_str());
        for (path, form, why) in [
            (MoreComments::PATH, vec![by_post, ("after", "0")], GONE),
            (ToggleReaction::PATH, vec![by_post, ("kind", "like")], GONE),
            (AddComment::PATH, vec![by_post, ("body", "Hola")], GONE),
            (
                AddComment::PATH,
                vec![by_post, ("body", "Hola"), ("parent_id", &comment)],
                GONE,
            ),
            (VotePoll::PATH, vec![by_post, ("option_id", &option)], GONE),
            (PostReaders::PATH, vec![by_post, ("search", "")], GONE),
            (PinPost::PATH, vec![by_post, ("pinned", "true")], GONE),
            (EditPost::PATH, vec![by_post, ("body", "Otra")], GONE),
            (DeletePost::PATH, vec![by_post], GONE),
            (
                EditComment::PATH,
                vec![("comment_id", &comment), ("body", "Otra")],
                COMMENT_GONE,
            ),
            (
                DeleteComment::PATH,
                vec![("comment_id", &comment)],
                COMMENT_GONE,
            ),
        ] {
            refused(&c, path, Some(session), BEFORE, &form, why).await;
        }
        let before = stored(&c.pool).await;
        let views = [("post_ids[0]", it.as_str())];
        does(&c.app, RecordViews::PATH, session, BEFORE, &views).await;
        assert_eq!(stored(&c.pool).await, before, "a view");
    }
    // Nor changes it nor cancels it anybody else.
    for session in [&c.beto, &c.admin, &c.eva] {
        let edit = [
            ("post_id", it.as_str()),
            ("body", "Otra"),
            ("publish_at", TIME),
        ];
        refused(&c, EditScheduled::PATH, Some(session), NOW, &edit, GONE).await;
        refused(
            &c,
            CancelScheduled::PATH,
            Some(session),
            NOW,
            &edit[..1],
            GONE,
        )
        .await;
    }
    let own = pending(&c.app, &c.ana, BEFORE).await;
    assert_eq!(own["rows"][0]["id"], json!(post));
}

/// It comes out at its time, dated then, above what was published before and
/// below what is after, also when nobody read the feed in between; then it
/// is like any other, once, and it left «Programadas».
#[sqlx::test(migrations = "./migrations")]
async fn it_comes_out_in_its_place_at_its_time(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let at = |time: &'static str| [("publish_at", time)];
    // Written in another order than they come out in.
    publishes(&c.app, &c.ana, NOW, "9:30", &at("2026-12-29T09:30")).await;
    let nine = publishes(&c.app, &c.ana, NOW, "9:00", &at(TIME)).await;
    publishes(&c.app, &c.beto, BEFORE, "Antes", &[]).await;
    let page = feed(&c.app, &c.beto, BEFORE, None).await;
    assert_eq!(bodies(&page), ["Antes"]);

    // Published between the two, before anybody read the feed.
    publishes(&c.app, &c.beto, "2026-12-29T12:10:00Z", "9:10", &[]).await;
    for session in [&c.beto, &c.ana, &c.admin] {
        for _ in 0..2 {
            let page = feed(&c.app, session, "2026-12-29T12:10:00Z", None).await;
            assert_eq!(bodies(&page), ["9:10", "9:00", "Antes"]);
            assert_eq!(page["total"], json!(3));
            let row = &page["rows"][1];
            assert_eq!(row["created_label"], json!("29/12 09:00"));
            assert_eq!(row["edited"], json!(false));
        }
    }
    let left = pending(&c.app, &c.ana, "2026-12-29T12:10:00Z").await;
    assert_eq!(bodies(&left), ["9:30"]);
    // Read again, it brings the next one.
    let again = [("news", "false"), ("down_to", &i64::MAX.to_string())];
    let half_past = "2026-12-29T12:30:00Z";
    let page = does(&c.app, FeedAgain::PATH, &c.beto, half_past, &again).await;
    assert_eq!(bodies(&page), ["9:30", "9:10", "9:00", "Antes"]);
    assert_eq!(pending(&c.app, &c.ana, half_past).await["rows"], json!([]));

    // Out, its time does not change, and the rest is as ever.
    let nine = nine.to_string();
    let edit = [
        ("post_id", nine.as_str()),
        ("body", "Otra"),
        ("publish_at", "2026-12-31T09:00"),
    ];
    refused(
        &c,
        EditScheduled::PATH,
        Some(&c.ana),
        LATER,
        &edit,
        CAME_OUT,
    )
    .await;
    refused(
        &c,
        CancelScheduled::PATH,
        Some(&c.ana),
        LATER,
        &edit[..1],
        CAME_OUT,
    )
    .await;
    does(&c.app, EditPost::PATH, &c.ana, LATER, &edit[..2]).await;
    let react = [("post_id", nine.as_str()), ("kind", "like")];
    does(&c.app, ToggleReaction::PATH, &c.beto, LATER, &react).await;
    let page = feed(&c.app, &c.beto, LATER, None).await;
    let row = &page["rows"][2];
    assert_eq!(
        (&row["body"], &row["edited"]),
        (&json!("Otra"), &json!(true))
    );
    assert_eq!(row["created_label"], json!("29/12 09:00"));
    assert_eq!(row["my_reaction"], json!("like"));
    does(&c.app, DeletePost::PATH, &c.ana, LATER, &edit[..1]).await;
    let page = feed(&c.app, &c.beto, LATER, None).await;
    assert_eq!(bodies(&page), ["9:30", "9:10", "Antes"]);
}

/// Its author changes the text, the time, whom it is for and the poll of one
/// that did not come out, under the rules of a new one; it is not said to be
/// edited, since nobody read it.
#[sqlx::test(migrations = "./migrations")]
async fn its_author_changes_it_until_it_comes_out(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let (ventas, poll) = (area(c.ventas), brindis().to_string());
    let also = [
        ("publish_at", TIME),
        ("audience", ventas.as_str()),
        ("poll", poll.as_str()),
    ];
    let post = publishes(&c.app, &c.ana, NOW, "Una", &also).await;
    let it = post.to_string();
    let changes = |body: &'static str, audience: &str, at: &str, poll: Option<&Value>| {
        let mut form = vec![
            ("post_id", it.clone()),
            ("body", body.to_owned()),
            ("audience", audience.to_owned()),
            ("publish_at", at.to_owned()),
        ];
        form.extend(poll.map(|poll| ("poll", poll.to_string())));
        form
    };
    let edit = EditScheduled::PATH;
    let ana = Some(c.ana.as_str());
    let nowhere = area(Uuid::new_v4());
    let missing = crate::segments::VALUE_NOT_FOUND;
    let mut few = brindis();
    few["options"] = json!(["Terraza"]);
    let few_why = "La encuesta necesita al menos dos opciones.";
    for (form, why) in [
        (changes("Otra", &ventas, "2026-12-28T11:00", None), PAST),
        (changes("Otra", &ventas, "2026-12-27T09:00", None), PAST),
        (changes("Otra", &ventas, "", None), NO_TIME),
        (changes("Otra", &nowhere, TIME, None), missing),
        (changes("Otra", &ventas, TIME, Some(&few)), few_why),
        // The poll it has would close before it comes out.
        (
            changes("Otra", &ventas, "2026-12-30T18:00", None),
            CLOSES_BEFORE,
        ),
    ] {
        let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        refused(&c, edit, ana, NOW, &form, why).await;
    }

    // What it is not told stays as it was; another audience takes the place
    // of the one of before, which goes.
    let audiences =
        || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audiences").fetch_one(&c.pool);
    let everyone = Audience::Everyone.to_field();
    let mut other = brindis();
    other["question"] = json!("¿Cuándo?");
    other["closes"] = json!("2027-01-05T18:00");
    let of_ventas = json!({ "Segments": [{ "axis": "Area", "id": c.ventas }] });
    for (body, to, at, poll, addressed, left) in [
        (
            "Dos",
            ventas.as_str(),
            "2026-12-30T10:00",
            None,
            &of_ventas,
            1,
        ),
        ("", "", "2027-01-04T08:30", Some(&other), &of_ventas, 1),
        (
            "Dos",
            &everyone,
            "2027-01-04T08:30",
            None,
            &json!("Everyone"),
            0,
        ),
        ("Dos", &ventas, "2027-01-04T08:30", None, &of_ventas, 1),
    ] {
        let form = changes(body, to, at, poll);
        let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let listed = does(&c.app, edit, &c.ana, NOW, &form).await;
        assert_eq!(listed, pending(&c.app, &c.ana, NOW).await);
        let row = &listed["rows"][0];
        assert_eq!(
            (&row["body"], &row["at"]),
            (&json!(body), &json!(format!("{at}:00")))
        );
        assert_eq!(
            (&row["audience"], audiences().await.unwrap()),
            (addressed, left)
        );
    }
    let row = pending(&c.app, &c.ana, NOW).await["rows"][0].clone();
    assert_eq!(row["poll"], other);
    // The one it has is checked again too: nobody is in it any more.
    let moved = "UPDATE employees SET department_id = NULL WHERE id = $1";
    sqlx::query(moved)
        .bind(c.ana_id)
        .execute(&c.pool)
        .await
        .unwrap();
    let nobody = crate::segments::audience::REACHES_NOBODY;
    let form = [
        ("post_id", it.as_str()),
        ("body", "Tres"),
        ("publish_at", "2027-01-04T08:30"),
    ];
    refused(&c, edit, ana, NOW, &form, nobody).await;
    let to_all = [form[0], form[1], form[2], ("audience", &everyone)];
    does(&c.app, edit, &c.ana, NOW, &to_all).await;

    // It is for who may publish, as a new one.
    c.collaborators(&[], &[Permission::WallPost]).await;
    let form = [
        ("post_id", it.as_str()),
        ("body", "Otra"),
        ("publish_at", TIME),
    ];
    refused(&c, edit, ana, NOW, &form, DENIED).await;
    let page = feed(&c.app, &c.beto, "2027-01-04T11:30:00Z", None).await;
    let row = &page["rows"][0];
    assert_eq!(row["body"], json!("Tres"));
    assert_eq!(
        (&row["edited"], &row["created_label"]),
        (&json!(false), &json!("04/01 08:30"))
    );
}

/// Cancelled, it goes with its audience, its poll and its options, the área
/// that only it named may be deleted, and the others stay.
#[sqlx::test(migrations = "./migrations")]
async fn its_author_cancels_it_with_all_that_it_has(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    publishes(&c.app, &c.ana, NOW, "Publicada", &[]).await;
    publishes(&c.app, &c.ana, NOW, "Otra", &[("publish_at", TIME)]).await;
    let before = stored(&c.pool).await;
    let (ventas, poll) = (area(c.ventas), brindis().to_string());
    let also = [
        ("publish_at", TIME),
        ("audience", ventas.as_str()),
        ("poll", poll.as_str()),
    ];
    let post = publishes(&c.app, &c.ana, NOW, "Una", &also)
        .await
        .to_string();
    assert_eq!(stored(&c.pool).await.len(), before.len() + 6);
    // Without the permission to publish too: it is theirs.
    c.collaborators(&[], &[Permission::WallPost]).await;
    let form = [("post_id", post.as_str())];
    let listed = does(&c.app, CancelScheduled::PATH, &c.ana, NOW, &form).await;
    assert_eq!(bodies(&listed), ["Otra"]);
    assert_eq!(stored(&c.pool).await, before);
    refused(&c, CancelScheduled::PATH, Some(&c.ana), NOW, &form, GONE).await;
    let nothing = [("post_id", "no-es-un-id")];
    refused(
        &c,
        CancelScheduled::PATH,
        Some(&c.ana),
        NOW,
        &nothing,
        "Id inválido.",
    )
    .await;
    sqlx::query("UPDATE employees SET department_id = NULL")
        .execute(&c.pool)
        .await
        .unwrap();
    let area = json!({ "kind": "Area", "id": c.ventas }).to_string();
    let mut request = form_request(DeleteCatalogEntry::PATH, &area, Some(&c.admin));
    let as_json = "application/json".parse().unwrap();
    request.headers_mut().insert(CONTENT_TYPE, as_json);
    let answer = c.app.clone().oneshot(request).await.unwrap();
    let status = answer.status();
    assert_eq!(status, StatusCode::OK, "{}", body_text(answer).await);
}

/// A recognition given once its time came, before anybody read the feed, is
/// announced above it, and is not scheduled itself.
#[sqlx::test(migrations = "./migrations")]
async fn a_recognition_goes_above_what_came_out_before(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    publishes(&c.app, &c.ana, NOW, "Programada", &[("publish_at", TIME)]).await;
    assert_eq!(feed(&c.app, &c.beto, BEFORE, None).await["rows"], json!([]));
    let value = "SELECT id FROM company_values WHERE tenant_id = $1 ORDER BY name";
    let value: Uuid = sqlx::query_scalar(value)
        .bind(DEMO_ORG_ID)
        .fetch_one(&c.pool)
        .await
        .unwrap();
    let (to, value) = (c.ana_id.to_string(), value.to_string());
    let form = [
        ("to_employee_id", to.as_str()),
        ("value_id", &value),
        ("message", "Gracias"),
        ("points", "10"),
    ];
    does(&c.app, CreateRecognition::PATH, &c.beto, DUE, &form).await;
    let page = feed(&c.app, &c.beto, DUE, None).await;
    let said = bodies(&page);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("🏆"), "{said:?}");
    assert_eq!(said[1], "Programada");
}

/// A poll that comes out with its publication is voted from then on.
#[sqlx::test(migrations = "./migrations")]
async fn a_scheduled_poll_is_voted_once_it_comes_out(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let poll = brindis().to_string();
    let also = [("publish_at", TIME), ("poll", poll.as_str())];
    let post = publishes(&c.app, &c.ana, NOW, "", &also).await.to_string();
    assert_eq!(feed(&c.app, &c.beto, BEFORE, None).await["rows"], json!([]));
    let page = feed(&c.app, &c.beto, DUE, None).await;
    let told = &page["rows"][0]["poll"];
    assert_eq!(
        (&told["total"], &told["closed"]),
        (&json!(0), &json!(false))
    );
    let option = told["options"][1]["id"].as_str().unwrap();
    let vote = [("post_id", post.as_str()), ("option_id", option)];
    let voted = does(&c.app, VotePoll::PATH, &c.beto, DUE, &vote).await;
    assert_eq!(
        (&voted["total"], &voted["mine"]),
        (&json!(1), &json!(option))
    );
}

/// One that comes out between two pages is in neither twice and moves none:
/// the second goes on where the first ended, and it is on top when the feed
/// is read again.
#[sqlx::test(migrations = "./migrations")]
async fn it_comes_out_between_two_pages(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    publishes(&c.app, &c.ana, NOW, "Programada", &[("publish_at", TIME)]).await;
    let names: Vec<String> = (1..=12).rev().map(|n| format!("Aviso {n}")).collect();
    for name in names.iter().rev() {
        publishes(&c.app, &c.beto, NOW, name, &[]).await;
    }
    let first = feed(&c.app, &c.beto, BEFORE, None).await;
    assert_eq!(
        (bodies(&first), &first["total"]),
        (names[..10].iter().map(String::as_str).collect(), &json!(12))
    );
    let next = first["next"].as_i64().expect("there is more");
    let second = feed(&c.app, &c.beto, DUE, Some(next)).await;
    assert_eq!(bodies(&second), names[10..]);
    assert_eq!(
        (&second["total"], &second["next"]),
        (&json!(13), &Value::Null)
    );

    let again = [("news", "false"), ("down_to", &next.to_string())];
    let again = does(&c.app, FeedAgain::PATH, &c.beto, DUE, &again).await;
    let mut whole = vec!["Programada"];
    whole.extend(names.iter().map(String::as_str));
    assert_eq!(bodies(&again), whole[..11]);
    assert_eq!(again["next"], json!(next));
    // From the top, page by page, each is once.
    let first = feed(&c.app, &c.beto, DUE, None).await;
    let next = first["next"].as_i64();
    let second = feed(&c.app, &c.beto, DUE, next).await;
    assert_eq!([bodies(&first), bodies(&second)].concat(), whole);
}

/// Locks the publication `id` until the returned transaction ends.
async fn hold(pool: &sqlx::PgPool, id: Uuid) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM posts WHERE id = $1 FOR UPDATE")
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
    now: &'static str,
    form: Vec<(&'static str, String)>,
) -> tokio::task::JoinHandle<(StatusCode, String)> {
    let (app, session) = (c.app.clone(), session.to_owned());
    let task = tokio::spawn(async move {
        let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        ask(&app, path, Some(&session), now, &form).await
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
async fn answer(task: tokio::task::JoinHandle<(StatusCode, String)>) -> (StatusCode, Value) {
    let ended = tokio::time::timeout(Duration::from_secs(30), task).await;
    let (status, text) = ended.expect("it is answered in time").unwrap();
    (status, from_str(&text).unwrap_or(Value::String(text)))
}

/// Two who read the feed at once when its time came: it comes out once, with
/// one place, and both have it.
#[sqlx::test(migrations = "./migrations")]
async fn two_readers_at_once_bring_it_out_once(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = publishes(&c.app, &c.ana, NOW, "Programada", &[("publish_at", TIME)]).await;
    publishes(&c.app, &c.beto, NOW, "Antes", &[]).await;
    let last = "SELECT last_value FROM posts_seq";
    let last = || sqlx::query_scalar::<_, i64>(last).fetch_one(&c.pool);
    let before = last().await.unwrap();

    let held = hold(&c.pool, post).await;
    let one = queue(&c, 1, WallFeed::PATH, &c.beto, DUE, vec![]).await;
    let two = queue(&c, 2, WallFeed::PATH, &c.admin, DUE, vec![]).await;
    held.rollback().await.unwrap();
    for reader in [one, two] {
        let (status, page) = answer(reader).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(bodies(&page), ["Programada", "Antes"]);
    }
    assert_eq!(last().await.unwrap(), before + 1);
    let seq: i64 = sqlx::query_scalar("SELECT seq FROM posts WHERE id = $1")
        .bind(post)
        .fetch_one(&c.pool)
        .await
        .unwrap();
    assert_eq!(seq, before + 1);
}

/// Its author puts it off while somebody reads the feed at its time: whoever
/// is first, the other finds what they did.
#[sqlx::test(migrations = "./migrations")]
async fn a_reader_and_its_author_go_one_after_the_other(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let put_off = |post: Uuid| {
        vec![
            ("post_id", post.to_string()),
            ("body", "Más tarde".to_owned()),
            ("publish_at", "2026-12-30T09:00".to_owned()),
        ]
    };
    let post = publishes(&c.app, &c.ana, NOW, "Una", &[("publish_at", TIME)]).await;
    let held = hold(&c.pool, post).await;
    let edit = queue(&c, 1, EditScheduled::PATH, &c.ana, BEFORE, put_off(post)).await;
    let read = queue(&c, 2, WallFeed::PATH, &c.beto, DUE, vec![]).await;
    held.rollback().await.unwrap();
    let (status, listed) = answer(edit).await;
    assert_eq!(
        (status, bodies(&listed)),
        (StatusCode::OK, vec!["Más tarde"])
    );
    assert_eq!(answer(read).await.1["rows"], json!([]));

    let post = publishes(&c.app, &c.ana, NOW, "Otra", &[("publish_at", TIME)]).await;
    let held = hold(&c.pool, post).await;
    let read = queue(&c, 1, WallFeed::PATH, &c.beto, DUE, vec![]).await;
    let edit = queue(&c, 2, EditScheduled::PATH, &c.ana, BEFORE, put_off(post)).await;
    held.rollback().await.unwrap();
    assert_eq!(bodies(&answer(read).await.1), ["Otra"]);
    let (status, why) = answer(edit).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{why}");
    assert!(why.to_string().contains(CAME_OUT), "{why}");
    let page = feed(&c.app, &c.beto, DUE, None).await;
    assert_eq!(bodies(&page), ["Otra"]);
}

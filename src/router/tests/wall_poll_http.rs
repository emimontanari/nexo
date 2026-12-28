//! Polls through HTTP (T10 of `odd/tasks/muro-interaccion.md`; S6 and S12):
//! publishing one from the wall, and what is refused of it; voting, once per
//! person, and changing the vote until it closes; that how many voted each
//! option leaves the server only for whoever voted, or once it closed, and
//! who voted what never does; and the card and the composer as each one
//! finds them.
//!
//! Every instant is that of the test-only `x-test-now`.

use leptos::serde_json::{from_str, json, Value};

use super::permissions_http::save_collaborator;
use super::*;
use crate::comms::{CreatePost, DeletePost, EditPost, FeedAgain, VotePoll, WallFeed};
use crate::permissions::roles::DENIED;
use crate::permissions::{Permission, SystemRole};
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};

/// 11:00 of a Monday in Buenos Aires, the zone of the company.
const NOW: &str = "2026-12-28T14:00:00Z";
/// A minute before the closing of [`brindis`], that instant, and later.
const BEFORE: &str = "2026-12-29T20:59:00Z";
const CLOSING: &str = "2026-12-29T21:00:00Z";
const LATER: &str = "2026-12-31T15:00:00Z";

const GONE: &str = "La publicación no existe.";
const NO_OPTION: &str = "Esa opción no es de la encuesta.";
const CLOSED: &str = "La encuesta ya cerró.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";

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

/// A poll that closes on the 29th at 18:00 in the company's zone.
fn brindis() -> Value {
    json!({
        "question": "¿Dónde hacemos el brindis?",
        "options": ["Terraza", "Parrilla", "Bar"],
        "closes": "2026-12-29T18:00",
    })
}

/// Publishes `body` with `poll` for the whole company.
async fn publishes(
    app: &axum::Router,
    session: Option<&str>,
    body: &str,
    poll: &str,
) -> (StatusCode, String) {
    let form = [("kind", "post"), ("body", body), ("poll", poll)];
    ask(app, CreatePost::PATH, session, NOW, &form).await
}

/// [`publishes`], which goes through: its id.
async fn published(app: &axum::Router, session: &str, body: &str, poll: Value) -> Uuid {
    let (status, id) = publishes(app, Some(session), body, &poll.to_string()).await;
    assert_eq!(status, StatusCode::OK, "{id}");
    id.trim_matches('"').parse().unwrap()
}

async fn votes(
    app: &axum::Router,
    session: Option<&str>,
    now: &str,
    post: &str,
    option: &str,
) -> (StatusCode, String) {
    let form = [("post_id", post), ("option_id", option)];
    ask(app, VotePoll::PATH, session, now, &form).await
}

/// The feed of the wall as `session` reads it at the instant `now`, as it is
/// answered: the first page, and the feed read again.
async fn feeds(app: &axum::Router, session: &str, now: &str) -> [String; 2] {
    let again = [("news", "false"), ("down_to", &i64::MAX.to_string())];
    let mut answers = Vec::new();
    for (path, form) in [(WallFeed::PATH, &[][..]), (FeedAgain::PATH, &again[..])] {
        let (status, text) = ask(app, path, Some(session), now, form).await;
        assert_eq!(status, StatusCode::OK, "{path}: {text}");
        answers.push(text);
    }
    answers.try_into().unwrap()
}

/// The poll of `post` as both feeds say it to `session` at the instant `now`.
async fn told(app: &axum::Router, session: &str, now: &str, post: Uuid) -> Value {
    let said = feeds(app, session, now).await.map(|text| {
        let page: Value = from_str(&text).unwrap();
        let rows = page["rows"].as_array().expect("a page has rows");
        let row = rows.iter().find(|row| row["id"] == json!(post));
        row.expect("the publication")["poll"].clone()
    });
    assert_eq!(said[0], said[1], "read again");
    said[0].clone()
}

/// The ids of the options of a poll, in order.
fn ids(poll: &Value) -> Vec<String> {
    let options = poll["options"].as_array().expect("a poll has options");
    let id = |option: &Value| option["id"].as_str().unwrap().to_owned();
    options.iter().map(id).collect()
}

/// How many voted each option of a poll, as it is told.
fn counts(poll: &Value) -> Vec<Option<i64>> {
    let options = poll["options"].as_array().expect("a poll has options");
    options
        .iter()
        .map(|option| option["votes"].as_i64())
        .collect()
}

/// Everything a publication with a poll is made of, as stored.
async fn stored(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT 'post ' || to_jsonb(p)::text FROM posts p \
         UNION ALL SELECT 'poll ' || to_jsonb(p)::text FROM polls p \
         UNION ALL SELECT 'option ' || to_jsonb(o)::text FROM poll_options o \
         UNION ALL SELECT 'vote ' || to_jsonb(v)::text FROM poll_votes v \
         UNION ALL SELECT 'audience ' || to_jsonb(a)::text FROM audiences a ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Who voted in `post`, and the option of each.
async fn voters(pool: &sqlx::PgPool, post: Uuid) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT employee_id, option_id::text FROM poll_votes WHERE post_id = $1 ORDER BY 1",
    )
    .bind(post)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// [`votes`], which goes through: the poll it answers.
async fn voted(app: &axum::Router, session: &str, now: &str, post: Uuid, option: &str) -> Value {
    let (status, text) = votes(app, Some(session), now, &post.to_string(), option).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    from_str(&text).unwrap()
}

/// The app of a company with Paula (admin), Ana and Beto, all with a legajo;
/// the id of each and their sessions.
struct Company {
    pool: sqlx::PgPool,
    app: axum::Router,
    beto_id: Uuid,
    admin: String,
    ana: String,
    beto: String,
}

impl Company {
    async fn new(pool: sqlx::PgPool) -> Self {
        let mut ids = Vec::new();
        for (name, last, role) in [
            ("admin", "Herrera", "admin"),
            ("ana", "Ríos", "employee"),
            ("beto", "Soto", "employee"),
        ] {
            let email = format!("{name}@nexo.test");
            let id = seed_linked_user(&pool, DEMO_ORG_ID, &email, role).await;
            sqlx::query("UPDATE employees SET last_name = $2 WHERE id = $1")
                .bind(id)
                .bind(last)
                .execute(&pool)
                .await
                .unwrap();
            ids.push(id);
        }
        let app = test_router(pool.clone());
        Self {
            admin: login(app.clone(), "admin@nexo.test").await,
            ana: login(app.clone(), "ana@nexo.test").await,
            beto: login(app.clone(), "beto@nexo.test").await,
            pool,
            app,
            beto_id: ids[2],
        }
    }

    /// Colaborador with its defaults, without `permission`.
    async fn takes(&self, permission: Permission) {
        let granted: Vec<Permission> = Permission::all()
            .filter(|p| p.default_for(SystemRole::Collaborator) && *p != permission)
            .collect();
        save_collaborator(self.app.clone(), &self.admin, &granted).await;
    }
}

/// With two options or six, with a text or without it, closing or not:
/// everybody reads it as it was written, and that nobody voted.
#[sqlx::test(migrations = "./migrations")]
async fn a_poll_is_published_with_two_to_six_options(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let six = ["Uno", "Dos", "Tres", "Cuatro", "Cinco", "Seis"];
    for (body, options, closes, says) in [
        ("Cerramos el año juntos.", &six[..2], None, Value::Null),
        (
            "",
            &six[..],
            Some("2026-12-29T18:00"),
            json!("29/12 a las 18:00"),
        ),
        // A minute from now, and spaces around.
        (
            "  ",
            &[" Sí ", "No"],
            Some("2026-12-28T11:01"),
            json!("28/12 a las 11:01"),
        ),
    ] {
        let poll = json!({ "question": " ¿Cuál? ", "options": options, "closes": closes });
        let post = published(&c.app, &c.ana, body, poll).await;
        for session in [&c.ana, &c.beto, &c.admin] {
            let told = told(&c.app, session, NOW, post).await;
            let trimmed = options.iter().map(|option| option.trim());
            let expected: Vec<Value> = ids(&told)
                .iter()
                .zip(trimmed)
                .map(|(id, text)| json!({ "id": id, "text": text, "votes": null }))
                .collect();
            assert_eq!(expected.len(), options.len());
            assert_eq!(
                told,
                json!({
                    "question": "¿Cuál?",
                    "options": expected,
                    "closes": says,
                    "closed": false,
                    "mine": null,
                    "total": 0,
                })
            );
        }
        let stored: String = sqlx::query_scalar("SELECT body FROM posts WHERE id = $1")
            .bind(post)
            .fetch_one(&c.pool)
            .await
            .unwrap();
        assert_eq!(stored, body.trim());
    }
    // One without a poll is as it was.
    let form = [("kind", "post"), ("body", "Hola")];
    let (status, id) = ask(&c.app, CreatePost::PATH, Some(&c.ana), NOW, &form).await;
    assert_eq!(status, StatusCode::OK, "{id}");
    let plain = id.trim_matches('"').parse().unwrap();
    assert_eq!(told(&c.app, &c.beto, NOW, plain).await, Value::Null);
    let polls: i64 = sqlx::query_scalar("SELECT count(*) FROM polls")
        .fetch_one(&c.pool)
        .await
        .unwrap();
    assert_eq!(polls, 3);
}

/// Fewer than two options or more than six, blank or repeated; a question or
/// an option too long; a closing that passed, or is no date; and one in the
/// news: refused, and nothing is written.
#[sqlx::test(migrations = "./migrations")]
async fn a_poll_that_is_not_right_is_refused_and_writes_nothing(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    const FEW: &str = "La encuesta necesita al menos dos opciones.";
    const PAST: &str = "El cierre de la encuesta tiene que ser futuro.";
    const NO_DATE: &str = "Elegí la fecha y la hora de cierre de la encuesta.";
    const REPEATED: &str = "La encuesta tiene opciones repetidas.";
    let before = stored(&c.pool).await;
    let with = |field: &str, value: Value| {
        let mut poll = brindis();
        poll[field] = value;
        poll.to_string()
    };
    let long = |n: usize| "ñ".repeat(n);
    let seven = ["1", "2", "3", "4", "5", "6", "7"];
    for (poll, why) in [
        (with("options", json!([])), FEW),
        (with("options", json!(["Terraza"])), FEW),
        (
            with("options", json!(seven)),
            "La encuesta puede tener hasta 6 opciones.",
        ),
        (
            with("options", json!(["Terraza", " ", "Bar"])),
            "Las opciones de la encuesta no pueden estar vacías.",
        ),
        (with("options", json!(["Terraza", "Terraza"])), REPEATED),
        (
            with("options", json!(["Terraza", "Bar", " terraza "])),
            REPEATED,
        ),
        (
            with("options", json!(["Terraza", long(101)])),
            "Cada opción de la encuesta puede tener hasta 100 caracteres.",
        ),
        (
            with("question", json!(" ")),
            "Falta la pregunta de la encuesta.",
        ),
        (
            with("question", json!(long(201))),
            "La pregunta de la encuesta puede tener hasta 200 caracteres.",
        ),
        // Yesterday, an hour ago, and this very instant: 11:00 there.
        (with("closes", json!("2026-12-27T18:00")), PAST),
        (with("closes", json!("2026-12-28T10:00")), PAST),
        (with("closes", json!("2026-12-28T11:00")), PAST),
        (with("closes", json!("T18:00")), NO_DATE),
        (with("closes", json!("2026-12-29T")), NO_DATE),
        (with("closes", json!("2026-02-30T18:00")), NO_DATE),
        (
            with("options", json!("Terraza")),
            "La encuesta no es válida.",
        ),
        ("encuesta".into(), "La encuesta no es válida."),
    ] {
        for body in ["Hola", ""] {
            let (status, text) = publishes(&c.app, Some(&c.ana), body, &poll).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{poll}: {text}");
            assert!(text.contains(why), "{poll}: {text}");
            assert_eq!(stored(&c.pool).await, before, "{poll}");
        }
    }
    // At its most it goes through.
    let mut whole = brindis();
    whole["question"] = json!(long(200));
    whole["options"] = json!([long(100), "Bar"]);
    published(&c.app, &c.ana, "", whole).await;
}

/// Publishing one asks for what publishing on the wall does; its text and
/// its audience are those of any other; and there is none in the news.
#[sqlx::test(migrations = "./migrations")]
async fn only_who_publishes_on_the_wall_publishes_a_poll(pool: sqlx::PgPool) {
    seed_user(&pool, "sin-legajo@nexo.test", "admin").await;
    let c = Company::new(pool).await;
    let no_legajo = login(c.app.clone(), "sin-legajo@nexo.test").await;
    let before = stored(&c.pool).await;
    let poll = brindis().to_string();
    let nobodys = Audience::of(vec![ValueKey {
        axis: AxisKey::Area,
        id: Uuid::new_v4(),
    }])
    .to_field();
    let long = "x".repeat(2001);
    let refused = |session: Option<String>,
                   form: Vec<(&'static str, String)>,
                   why: &'static str| {
        let (app, pool, before) = (c.app.clone(), c.pool.clone(), before.clone());
        let mut form = form;
        form.push(("poll", poll.clone()));
        async move {
            let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let (status, text) = ask(&app, CreatePost::PATH, session.as_deref(), NOW, &form).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{why}: {text}");
            assert!(text.contains(why), "{why}: {text}");
            assert_eq!(stored(&pool).await, before, "{why}");
        }
    };
    let wall = |body: &str| vec![("kind", "post".to_owned()), ("body", body.to_owned())];
    let as_ = |session: &String| Some(session.clone());
    refused(None, wall("Hola"), SIGNED_OUT).await;
    let why = "Tu usuario no tiene un legajo asociado.";
    refused(as_(&no_legajo), wall("Hola"), why).await;
    let why = "La publicación no puede superar 2000 caracteres.";
    refused(as_(&c.ana), wall(&long), why).await;
    let mut elsewhere = wall("");
    elsewhere.push(("audience", nobodys));
    refused(as_(&c.ana), elsewhere, crate::segments::VALUE_NOT_FOUND).await;
    let news = vec![("kind", "news".to_owned()), ("body", "Hola".to_owned())];
    refused(as_(&c.admin), news, "Las noticias no llevan encuesta.").await;
    c.takes(Permission::WallPost).await;
    refused(as_(&c.ana), wall("Hola"), DENIED).await;

    // Without one, the text is still needed.
    let form = [("kind", "post"), ("body", " "), ("poll", "")];
    let (status, text) = ask(&c.app, CreatePost::PATH, Some(&c.admin), NOW, &form).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        text.contains("La publicación no puede estar vacía."),
        "{text}"
    );
    assert_eq!(stored(&c.pool).await, before);
}

/// One vote per person, which another one changes; everybody is told how
/// many voted, and only whoever voted, how many each option. Who voted what,
/// nobody: neither the author, who votes like anybody, nor who moderates.
#[sqlx::test(migrations = "./migrations")]
async fn a_person_votes_once_and_only_then_reads_the_counts(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = published(&c.app, &c.ana, "", brindis()).await;
    let options = ids(&told(&c.app, &c.beto, NOW, post).await);
    let [one, two, three] = &options[..] else {
        panic!("three options: {options:?}")
    };
    let none = [None, None, None];
    // Beto votes, changes it, and votes the same again.
    for (option, expected) in [
        (one, [1, 0, 0]),
        (three, [0, 0, 1]),
        (two, [0, 1, 0]),
        (two, [0, 1, 0]),
    ] {
        let answer = voted(&c.app, &c.beto, NOW, post, option).await;
        assert_eq!(voters(&c.pool, post).await, [(c.beto_id, option.clone())]);
        assert_eq!(counts(&answer), expected.map(Some));
        assert_eq!(
            (&answer["mine"], &answer["total"]),
            (&json!(option), &json!(1))
        );
        assert_eq!(told(&c.app, &c.beto, NOW, post).await, answer);
        for session in [&c.ana, &c.admin] {
            let told = told(&c.app, session, NOW, post).await;
            assert_eq!(counts(&told), none);
            assert_eq!((&told["mine"], &told["total"]), (&Value::Null, &json!(1)));
        }
    }
    // Its author votes too, and then reads them; the admin still does not.
    voted(&c.app, &c.ana, NOW, post, one).await;
    for session in [&c.ana, &c.beto] {
        let told = told(&c.app, session, NOW, post).await;
        assert_eq!(counts(&told), [Some(1), Some(1), Some(0)]);
        assert_eq!(told["total"], json!(2));
    }
    let told = told(&c.app, &c.admin, NOW, post).await;
    assert_eq!((counts(&told), &told["total"]), (none.to_vec(), &json!(2)));
    // The name of its author is that of a publication; of who voted, nothing.
    for session in [&c.ana, &c.beto, &c.admin] {
        for text in feeds(&c.app, session, NOW).await {
            assert!(!text.contains("Soto"), "{text}");
            assert!(!text.contains(&c.beto_id.to_string()), "{text}");
        }
    }
}

/// Until it closes; from that very instant nobody votes nor changes a vote,
/// and everybody reads the counts, whoever did not vote too.
#[sqlx::test(migrations = "./migrations")]
async fn once_closed_nobody_votes_and_everybody_reads_the_counts(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = published(&c.app, &c.ana, "Hola", brindis()).await;
    let options = ids(&told(&c.app, &c.beto, NOW, post).await);
    voted(&c.app, &c.beto, BEFORE, post, &options[1]).await;
    let open = told(&c.app, &c.ana, BEFORE, post).await;
    assert_eq!(
        (&open["closed"], counts(&open)),
        (&json!(false), vec![None; 3])
    );

    let before = stored(&c.pool).await;
    for now in [CLOSING, LATER] {
        for (session, option) in [(&c.beto, &options[0]), (&c.ana, &options[0])] {
            let (status, text) = votes(&c.app, Some(session), now, &post.to_string(), option).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{now}: {text}");
            assert!(text.contains(CLOSED), "{now}: {text}");
            assert_eq!(stored(&c.pool).await, before, "{now}");
        }
        for (session, mine) in [(&c.beto, json!(options[1])), (&c.ana, Value::Null)] {
            let told = told(&c.app, session, now, post).await;
            assert_eq!(told["closed"], json!(true), "{now}");
            assert_eq!(told["closes"], json!("29/12 a las 18:00"), "{now}");
            assert_eq!(counts(&told), [Some(0), Some(1), Some(0)], "{now}");
            assert_eq!((&told["mine"], &told["total"]), (&mine, &json!(1)), "{now}");
        }
    }
    // Without a closing date, never.
    let mut open = brindis();
    open["closes"] = Value::Null;
    let post = published(&c.app, &c.ana, "Hola", open).await;
    let options = ids(&told(&c.app, &c.beto, LATER, post).await);
    let answer = voted(&c.app, &c.beto, LATER, post, &options[0]).await;
    assert_eq!(
        (&answer["closed"], &answer["closes"]),
        (&json!(false), &Value::Null)
    );
}

/// An option that is not of that poll, a publication one does not read, and
/// whoever may not vote: refused, and every vote stays as it was.
#[sqlx::test(migrations = "./migrations")]
async fn a_vote_that_is_refused_writes_nothing(pool: sqlx::PgPool) {
    seed_user(&pool, "sin-legajo@nexo.test", "admin").await;
    let other = seed_org(&pool, "otra").await;
    seed_linked_user(&pool, other, "eva@otra.test", "admin").await;
    let c = Company::new(pool).await;
    let no_legajo = login(c.app.clone(), "sin-legajo@nexo.test").await;
    let eva = login(c.app.clone(), "eva@otra.test").await;
    let post = published(&c.app, &c.ana, "Hola", brindis()).await;
    let another = published(&c.app, &c.ana, "Otra", brindis()).await;
    let option = ids(&told(&c.app, &c.beto, NOW, post).await).remove(0);
    let elsewhere = ids(&told(&c.app, &c.beto, NOW, another).await).remove(0);
    let form = [("kind", "post"), ("body", "Sin encuesta")];
    let (_, plain) = ask(&c.app, CreatePost::PATH, Some(&c.ana), NOW, &form).await;
    let plain = plain.trim_matches('"').to_owned();
    voted(&c.app, &c.beto, NOW, post, &option).await;
    // One that only the área of Beto reads.
    let area: Uuid = sqlx::query_scalar(
        "WITH d AS (INSERT INTO departments (tenant_id, name) VALUES ($1, 'Pañol') RETURNING id) \
         UPDATE employees SET department_id = d.id FROM d WHERE employees.id = $2 RETURNING d.id",
    )
    .bind(DEMO_ORG_ID)
    .bind(c.beto_id)
    .fetch_one(&c.pool)
    .await
    .unwrap();
    let to_the_area = Audience::of(vec![ValueKey {
        axis: AxisKey::Area,
        id: area,
    }])
    .to_field();
    let poll = brindis().to_string();
    let form = [
        ("kind", "post"),
        ("body", ""),
        ("audience", &to_the_area),
        ("poll", &poll),
    ];
    let (status, hidden) = ask(&c.app, CreatePost::PATH, Some(&c.beto), NOW, &form).await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let hidden: Uuid = hidden.trim_matches('"').parse().unwrap();
    let of_hidden = ids(&told(&c.app, &c.beto, NOW, hidden).await).remove(0);
    for text in feeds(&c.app, &c.ana, NOW).await {
        assert!(!text.contains(&of_hidden), "{text}");
    }

    let before = stored(&c.pool).await;
    let (it, hidden) = (post.to_string(), hidden.to_string());
    let nowhere = Uuid::new_v4().to_string();
    let refused = |session: Option<&String>, post: &str, option: &str, why: &'static str| {
        let session = session.cloned();
        let (post, option) = (post.to_owned(), option.to_owned());
        let (app, pool, before) = (c.app.clone(), c.pool.clone(), before.clone());
        async move {
            let (status, text) = votes(&app, session.as_deref(), NOW, &post, &option).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{why}: {text}");
            assert!(text.contains(why), "{why}: {text}");
            assert_eq!(stored(&pool).await, before, "{why}");
        }
    };
    for session in [&c.beto, &c.ana] {
        refused(Some(session), &it, &elsewhere, NO_OPTION).await;
        refused(Some(session), &it, &nowhere, NO_OPTION).await;
        refused(Some(session), &plain, &option, NO_OPTION).await;
        refused(Some(session), &nowhere, &option, GONE).await;
        refused(Some(session), "no-es-un-id", &option, "Id inválido.").await;
        refused(Some(session), &it, "no-es-un-id", "Id inválido.").await;
    }
    refused(Some(&c.ana), &hidden, &of_hidden, GONE).await;
    refused(Some(&eva), &it, &option, GONE).await;
    refused(None, &it, &option, SIGNED_OUT).await;
    refused(
        Some(&no_legajo),
        &it,
        &option,
        "Tu usuario no tiene un legajo asociado.",
    )
    .await;
    // Voting asks for what reacting and commenting do.
    c.takes(Permission::WallReact).await;
    refused(Some(&c.ana), &it, &option, DENIED).await;
    refused(Some(&c.beto), &it, &option, DENIED).await;
    // Whoever voted still reads the counts.
    assert_eq!(counts(&told(&c.app, &c.beto, NOW, post).await)[0], Some(1));
}

/// Two votes of the same person at once: one row, that of whichever came
/// last; of two people, both.
#[sqlx::test(migrations = "./migrations")]
async fn two_votes_at_once_are_one_per_person(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    for _ in 0..10 {
        let post = published(&c.app, &c.ana, "Hola", brindis()).await;
        let options = ids(&told(&c.app, &c.beto, NOW, post).await);
        for (one, two) in [(0, 1), (1, 2), (2, 2)] {
            tokio::join!(
                voted(&c.app, &c.beto, NOW, post, &options[one]),
                voted(&c.app, &c.beto, NOW, post, &options[two]),
            );
            let now = voters(&c.pool, post).await;
            assert_eq!(now.len(), 1, "{now:?}");
            assert_eq!(now[0].0, c.beto_id);
            assert!(
                [&options[one], &options[two]].contains(&&now[0].1),
                "{now:?}"
            );
        }
        tokio::join!(
            voted(&c.app, &c.beto, NOW, post, &options[0]),
            voted(&c.app, &c.ana, NOW, post, &options[0]),
        );
        let told = told(&c.app, &c.ana, NOW, post).await;
        assert_eq!((counts(&told)[0], &told["total"]), (Some(2), &json!(2)));
    }
}

/// The card of `post` in the Muro of `session` at the instant `now`.
async fn card(app: &axum::Router, session: &str, now: &str, post: Uuid) -> String {
    let request = Request::builder()
        .method("GET")
        .uri("/panel/muro")
        .header(axum::http::header::ACCEPT, "text/html")
        .header(COOKIE, format!("nexo_session={session}"))
        .header("x-test-now", now)
        .body(Body::empty())
        .unwrap();
    let answer = app.clone().oneshot(request).await.unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let body = body_text(answer).await;
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let start = body.find(&format!(r#"data-post="{post}""#)).expect("card");
    let end = start + body[start..].find("</article>").expect("it closes");
    body[start..end].to_owned()
}

/// The card, before voting, after, once closed, and for who may not vote.
#[sqlx::test(migrations = "./migrations")]
async fn the_card_says_the_poll_as_each_one_may_know_it(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = published(&c.app, &c.ana, "", brindis()).await;
    let options = ids(&told(&c.app, &c.beto, NOW, post).await);
    voted(&c.app, &c.beto, NOW, post, &options[1]).await;
    let has = |html: &str, those: &[&str], lacks: &[&str]| {
        for text in those {
            assert!(html.contains(text), "{text}: {html}");
        }
        for text in lacks {
            assert!(!html.contains(text), "{text}: {html}");
        }
    };
    let open = "1 voto · Cierra el 29/12 a las 18:00";
    let closed = "1 voto · Cerró el 29/12 a las 18:00";
    let results = ["100 %", "0 %", "1 voto</small>", "0 votos</small>"];

    let ana = card(&c.app, &c.ana, NOW, post).await;
    has(
        &ana,
        &["<legend", "Votar</button>", open, "después de votar."],
        &[" %", "Tu voto"],
    );
    assert_eq!(open_tags(&ana, r#"type="radio""#).len(), 3);
    // Without a text, there is no paragraph for it.
    assert!(!ana.contains("-cuerpo"), "{ana}");
    let beto = card(&c.app, &c.beto, NOW, post).await;
    has(&beto, &results, &["radio"]);
    has(
        &beto,
        &["Tu voto", "Cambiar voto", open],
        &["Encuesta cerrada"],
    );
    for (session, mine) in [(&c.ana, false), (&c.beto, true)] {
        let html = card(&c.app, session, CLOSING, post).await;
        has(&html, &results, &["radio", "Cambiar voto"]);
        has(&html, &[closed, "Encuesta cerrada"], &[]);
        assert_eq!(html.contains("Tu voto"), mine, "{html}");
    }
    c.takes(Permission::WallReact).await;
    let ana = card(&c.app, &c.ana, NOW, post).await;
    has(
        &ana,
        &["Terraza", "Parrilla", "Bar", open],
        &["radio", " %", "Votar"],
    );
}

/// Deleted, its publication takes the poll, its options and its votes with
/// it, and nothing of another one.
#[sqlx::test(migrations = "./migrations")]
async fn a_poll_is_deleted_with_its_publication(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let mut left = Vec::new();
    for session in [&c.ana, &c.admin] {
        let post = published(&c.app, &c.ana, "", brindis()).await;
        let option = ids(&told(&c.app, &c.beto, NOW, post).await).remove(0);
        for voter in [&c.ana, &c.beto] {
            voted(&c.app, voter, NOW, post, &option).await;
        }
        let whole = stored(&c.pool).await;
        assert_eq!(whole.len(), left.len() + 7, "{whole:?}");
        if left.is_empty() {
            left = whole;
            continue;
        }
        // Who may not delete it leaves it whole.
        let form = [("post_id", &*post.to_string())];
        let (_, text) = ask(&c.app, DeletePost::PATH, Some(&c.beto), NOW, &form).await;
        assert!(text.contains(DENIED), "{text}");
        assert_eq!(stored(&c.pool).await, whole);
        let (status, text) = ask(&c.app, DeletePost::PATH, Some(session), NOW, &form).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        assert_eq!(stored(&c.pool).await, left);
        let (_, text) = votes(&c.app, Some(&c.beto), NOW, &post.to_string(), &option).await;
        assert!(text.contains(GONE), "{text}");
    }
}

/// Its author edits the text, which may be left blank; the question, the
/// options, the closing and the votes stay.
#[sqlx::test(migrations = "./migrations")]
async fn editing_its_publication_leaves_the_poll_as_it_was(pool: sqlx::PgPool) {
    let c = Company::new(pool).await;
    let post = published(&c.app, &c.ana, "Hola", brindis()).await;
    let option = ids(&told(&c.app, &c.beto, NOW, post).await).remove(0);
    voted(&c.app, &c.beto, NOW, post, &option).await;
    let poll = told(&c.app, &c.beto, NOW, post).await;
    let id = post.to_string();
    for text in ["Hola a todos", " ", "Otra vez"] {
        let form = [("post_id", id.as_str()), ("body", text)];
        let (status, answer) = ask(&c.app, EditPost::PATH, Some(&c.ana), NOW, &form).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let stored: String = sqlx::query_scalar("SELECT body FROM posts WHERE id = $1")
            .bind(post)
            .fetch_one(&c.pool)
            .await
            .unwrap();
        assert_eq!(stored, text.trim());
        assert_eq!(told(&c.app, &c.beto, NOW, post).await, poll);
    }
    // Without a poll, it still needs one.
    let form = [("kind", "post"), ("body", "Hola")];
    let (_, plain) = ask(&c.app, CreatePost::PATH, Some(&c.ana), NOW, &form).await;
    let before = stored(&c.pool).await;
    let form = [("post_id", plain.trim_matches('"')), ("body", " ")];
    let (_, answer) = ask(&c.app, EditPost::PATH, Some(&c.ana), NOW, &form).await;
    assert!(
        answer.contains("La publicación no puede estar vacía."),
        "{answer}"
    );
    assert_eq!(stored(&c.pool).await, before);
}

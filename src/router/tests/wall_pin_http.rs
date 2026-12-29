//! Pinning and unpinning a publication through HTTP (T5 of
//! `odd/tasks/muro-interaccion.md`; S2, S8, S11 and S12): the block of the
//! pinned ones of the Muro and its counter, the mark of a pinned news item
//! in Noticias and the banner of the Muro, as each one reads them. Who may
//! pin what, row by row, is proven in `crate::comms::pin_tests`.

use super::*;
use crate::comms::{CreatePost, PinPost};
use crate::permissions::roles::DENIED;
use crate::segments::audience::Audience;
use crate::segments::{AxisKey, ValueKey};

/// The `<section>` whose first tag has `marker`; none without it.
fn section<'a>(body: &'a str, marker: &str) -> Option<&'a str> {
    let start = body[..body.find(marker)?].rfind("<section")?;
    let end = start + body[start..].find("</section>").expect("it closes");
    Some(&body[start..end])
}

/// Which of `texts` are in `html`, in the order they have there.
fn order<'a>(html: &str, texts: &[&'a str]) -> Vec<&'a str> {
    let mut found: Vec<(usize, &str)> = texts
        .iter()
        .filter_map(|text| Some((html.find(&format!(">{text}<"))?, *text)))
        .collect();
    found.sort();
    found.into_iter().map(|(_, text)| text).collect()
}

/// Publishes with `form` as `session`, and says its id.
async fn publish(app: &axum::Router, session: &str, form: &[(&str, &str)]) -> String {
    let answer = form_post(
        app.clone(),
        CreatePost::PATH,
        &form_body(form),
        Some(session),
    )
    .await;
    let (status, text) = (answer.status(), body_text(answer).await);
    assert_eq!(status, StatusCode::OK, "{text}");
    text.trim_matches('"').to_owned()
}

/// Asks to pin or unpin `id`: the status and what is said.
async fn pin(
    app: &axum::Router,
    session: Option<&str>,
    id: &str,
    pinned: &str,
) -> (StatusCode, String) {
    let form = form_body(&[("post_id", id), ("pinned", pinned)]);
    let answer = form_post(app.clone(), PinPost::PATH, &form, session).await;
    (answer.status(), body_text(answer).await)
}

/// The page of `path` for `session`.
async fn read(app: &axum::Router, path: &str, session: &str) -> String {
    let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}");
    assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    body
}

#[sqlx::test(migrations = "./migrations")]
async fn the_block_of_the_muro_has_the_pinned_ones_each_one_reads(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let beto = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let area: Uuid = sqlx::query_scalar(
        "WITH d AS (INSERT INTO departments (tenant_id, name) VALUES ($1, 'Pañol') RETURNING id) \
         UPDATE employees SET department_id = d.id FROM d WHERE employees.id = $2 RETURNING d.id",
    )
    .bind(DEMO_ORG_ID)
    .bind(beto)
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let beto = login(app.clone(), "beto@nexo.test").await;
    let to_the_area = Audience::of(vec![ValueKey {
        axis: AxisKey::Area,
        id: area,
    }])
    .to_field();

    let everybodys = |body| [("kind", "post"), ("body", body)];
    let uno = publish(&app, &ana, &everybodys("Uno")).await;
    let dos = publish(
        &app,
        &beto,
        &[
            ("kind", "post"),
            ("body", "Dos"),
            ("audience", &to_the_area),
        ],
    )
    .await;
    let tres = publish(&app, &ana, &everybodys("Tres")).await;
    let texts = ["Uno", "Dos", "Tres"];

    // Refused, nothing is pinned: not even by who wrote it.
    for (session, why) in [
        (Some(ana.as_str()), DENIED),
        (Some(beto.as_str()), DENIED),
        (None, "Necesitás iniciar sesión."),
    ] {
        let (status, text) = pin(&app, session, &uno, "true").await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
        assert!(text.contains(why), "{text}");
    }
    let (_, text) = pin(&app, Some(&ana), &dos, "true").await;
    assert!(text.contains("La publicación no existe."), "{text}");
    for session in [&admin, &ana, &beto] {
        let body = read(&app, "/panel/muro", session).await;
        assert!(section(&body, r#"data-muro="pinned""#).is_none(), "{body}");
    }

    for id in [&tres, &uno, &dos] {
        let (status, text) = pin(&app, Some(&admin), id, "true").await;
        assert_eq!(status, StatusCode::OK, "{text}");
    }
    for (session, expected, badge) in [
        (&admin, vec!["Dos", "Uno", "Tres"], "3 fijadas"),
        (&beto, vec!["Dos", "Uno", "Tres"], "3 fijadas"),
        (&ana, vec!["Uno", "Tres"], "2 fijadas"),
    ] {
        let body = read(&app, "/panel/muro", session).await;
        let block = section(&body, r#"data-muro="pinned""#).expect("the block");
        assert_eq!(order(block, &texts), expected);
        let badge = format!(r#"aria-label="{badge}""#);
        assert_eq!(open_tags(block, &badge).len(), 1, "{block}");
        // The first one is seen; the rest, with «Ver todas».
        let rest = block.find(r#"id="muro-fijadas-resto""#).expect("the rest");
        assert_eq!(order(&block[..rest], &texts), expected[..1]);
        assert!(block.contains("Ver todas"), "{block}");
        let feed = section(&body, r#"data-muro="feed""#).expect("the feed");
        assert_eq!(order(feed, &texts), Vec::<&str>::new());
    }

    // Unpinned, they go back among the rest; one alone needs no toggle.
    for id in [&dos, &uno] {
        let (status, text) = pin(&app, Some(&admin), id, "false").await;
        assert_eq!(status, StatusCode::OK, "{text}");
    }
    for (session, others) in [
        (&admin, vec!["Dos", "Uno"]),
        (&beto, vec!["Dos", "Uno"]),
        (&ana, vec!["Uno"]),
    ] {
        let body = read(&app, "/panel/muro", session).await;
        let block = section(&body, r#"data-muro="pinned""#).expect("the block");
        assert_eq!(order(block, &texts), ["Tres"]);
        assert_eq!(open_tags(block, r#"aria-label="1 fijada""#).len(), 1);
        assert!(!block.contains("Ver todas"), "{block}");
        let feed = section(&body, r#"data-muro="feed""#).expect("the feed");
        let mut found = order(feed, &texts);
        found.sort();
        assert_eq!(found, others);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn noticias_and_the_banner_have_the_pinned_ones_in_their_order(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let ana = login(app.clone(), "ana@nexo.test").await;
    let texts = ["Uno", "Dos", "Tres"];
    let mut ids = Vec::new();
    for title in texts {
        let mut form = vec![("kind", "news"), ("body", "Hola"), ("title", title)];
        // The second one is published pinned.
        if title == "Dos" {
            form.push(("pinned", "true"));
        }
        ids.push(publish(&app, &admin, &form).await);
    }
    /// How many cards say that they are pinned.
    fn marks(body: &str) -> usize {
        body.matches(">Fijada<").count()
    }
    let banner = |body: &str| {
        section(body, r#"aria-label="Comunicados importantes""#)
            .map(|banner| order(banner, &texts))
            .unwrap_or_default()
    };

    for (change, pinned) in [
        (None, vec!["Dos"]),
        (Some((&ids[2], "true")), vec!["Tres", "Dos"]),
        (Some((&ids[0], "true")), vec!["Uno", "Tres", "Dos"]),
        (Some((&ids[2], "false")), vec!["Uno", "Dos"]),
        (Some((&ids[1], "false")), vec!["Uno"]),
        (Some((&ids[0], "false")), vec![]),
    ] {
        if let Some((id, asked)) = change {
            let (status, text) = pin(&app, Some(&ana), id, asked).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert!(text.contains(DENIED), "{text}");
            let (status, text) = pin(&app, Some(&admin), id, asked).await;
            assert_eq!(status, StatusCode::OK, "{text}");
        }
        for session in [&admin, &ana] {
            let body = read(&app, "/panel/noticias", session).await;
            let read_in = order(&body, &texts);
            assert_eq!(read_in.len(), 3, "{body}");
            assert_eq!(read_in[..pinned.len()], pinned);
            assert_eq!(marks(&body), pinned.len(), "{body}");
            let body = read(&app, "/panel/muro", session).await;
            assert_eq!(banner(&body), pinned, "{body}");
            // A news item is never in the block of the wall.
            assert!(section(&body, r#"data-muro="pinned""#).is_none());
        }
    }
}

//! Deleting a publication through HTTP (T2 of
//! `odd/tasks/muro-interaccion.md`; S1, S8, S11 and S12): who finds the
//! menu of three dots on a card of the Muro and of Noticias, and that what
//! was deleted leaves the page. Who may delete what, row by row, is proven
//! in `crate::comms::delete_tests`.

use super::*;
use crate::comms::DeletePost;
use crate::culture::CreateRecognition;
use crate::permissions::roles::DENIED;

/// The `<article>` that holds `text`.
fn card<'a>(body: &'a str, text: &str) -> &'a str {
    let at = body
        .find(&format!(">{text}<"))
        .unwrap_or_else(|| panic!("no {text}: {body}"));
    let start = body[..at].rfind("<article").expect("inside a card");
    let end = at + body[at..].find("</article>").expect("the card closes");
    &body[start..end]
}

/// The menus of a card: (id, name, whether it is open).
fn menus(card: &str) -> Vec<(String, String, bool)> {
    open_tags(card, r#"aria-haspopup="menu""#)
        .into_iter()
        .map(|tag| {
            (
                attr(tag, "id").unwrap_or_default().to_owned(),
                attr(tag, "aria-label").unwrap_or_default().to_owned(),
                attr(tag, "aria-expanded") == Some("true"),
            )
        })
        .collect()
}

async fn insert(pool: &sqlx::PgPool, author: Uuid, kind: &str, body: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO posts (tenant_id, author_id, kind, body) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(author)
    .bind(kind)
    .bind(body)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn only_who_may_delete_a_publication_finds_its_menu(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let beto = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let author = login(app.clone(), "ana@nexo.test").await;
    let colleague = login(app.clone(), "beto@nexo.test").await;

    for (kind, path) in [("post", "/panel/muro"), ("news", "/panel/noticias")] {
        let hers = insert(&pool, ana, kind, "De Ana").await;
        for (session, sees) in [(&admin, true), (&author, true), (&colleague, false)] {
            let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
            let found = menus(card(&body, "De Ana"));
            let expected = (
                format!("post-{hers}-acciones-trigger"),
                "Más acciones de la publicación de Test Prueba".to_owned(),
                false,
            );
            let expected = if sees { vec![expected] } else { Vec::new() };
            assert_eq!(found, expected, "{path}");
            // Nothing is asked until «Eliminar» is chosen, and the title
            // takes the focus afterwards.
            assert!(!body.contains(r#"role="alertdialog""#), "{path}");
            let title = open_tags(&body, "<h1");
            let title = title
                .iter()
                .find(|tag| tag.contains(r#"id="publicaciones-titulo""#))
                .unwrap_or_else(|| panic!("{path}: {title:?}"));
            assert_eq!(attr(title, "tabindex"), Some("-1"), "{path}");
        }

        // Refused, it stays; signed out, too.
        let form = form_body(&[("post_id", &hers.to_string())]);
        for (session, why) in [
            (Some(colleague.as_str()), DENIED),
            (None, "Necesitás iniciar sesión."),
        ] {
            let answer = form_post(app.clone(), DeletePost::PATH, &form, session).await;
            assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
            let text = body_text(answer).await;
            assert!(text.contains(why), "{path}: {text}");
        }
        let (_, _, body) = page_get(app.clone(), path, Some(&author)).await;
        assert!(body.contains(">De Ana<"), "{path}");
        // Deleted, it leaves the page of everybody, and only it does.
        insert(&pool, beto, kind, "De Beto").await;
        let answer = form_post(app.clone(), DeletePost::PATH, &form, Some(&author)).await;
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
        for session in [&admin, &author, &colleague] {
            let (_, _, body) = page_get(app.clone(), path, Some(session)).await;
            assert!(!body.contains(">De Ana<"), "{path}");
            assert!(body.contains(">De Beto<"), "{path}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_post_of_a_recognition_has_a_menu_only_for_moderators(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let beto = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let giver = login(app.clone(), "ana@nexo.test").await;
    let value: Uuid =
        sqlx::query_scalar("SELECT id FROM company_values WHERE tenant_id = $1 ORDER BY name")
            .bind(DEMO_ORG_ID)
            .fetch_one(&pool)
            .await
            .unwrap();
    let form = form_body(&[
        ("to_employee_id", &beto.to_string()),
        ("value_id", &value.to_string()),
        ("message", "Gran idea"),
        ("points", "25"),
    ]);
    let answer = form_post(app.clone(), CreateRecognition::PATH, &form, Some(&giver)).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let text: String = sqlx::query_scalar("SELECT body FROM posts")
        .fetch_one(&pool)
        .await
        .unwrap();
    for (session, count) in [(&giver, 0), (&admin, 1)] {
        let (_, _, body) = page_get(app.clone(), "/panel/muro", Some(session)).await;
        assert_eq!(menus(card(&body, &text)).len(), count, "{body}");
    }
}

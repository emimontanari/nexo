//! Editing and deleting a comment through HTTP (T4 of
//! `odd/tasks/muro-interaccion.md`; S8, S11 and S12): who finds the menu of
//! three dots on a comment of the Muro and of Noticias, that an edited one
//! says so to whoever reads it, and that a deleted one leaves the page and
//! its count. Who may do what, row by row, is proven in
//! `crate::comms::comment_tests`.

use super::*;
use crate::comms::{DeleteComment, EditComment};
use crate::permissions::roles::DENIED;

/// The `<li>` of the comment that says `text`.
fn comment<'a>(body: &'a str, text: &str) -> &'a str {
    let at = body
        .find(&format!(">{text}<"))
        .unwrap_or_else(|| panic!("no {text}: {body}"));
    let start = body[..at].rfind("<li").expect("inside a comment");
    let end = at + body[at..].find("</li>").expect("it closes");
    &body[start..end]
}

/// The menus in `html`: (id, name).
fn menus(html: &str) -> Vec<(String, String)> {
    open_tags(html, r#"aria-haspopup="menu""#)
        .into_iter()
        .map(|tag| {
            assert_eq!(attr(tag, "aria-expanded"), Some("false"), "{tag}");
            (
                attr(tag, "id").unwrap_or_default().to_owned(),
                attr(tag, "aria-label").unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_comment_is_edited_and_deleted_on_the_page_of_whoever_reads_it(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    let beto = seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let author = login(app.clone(), "beto@nexo.test").await;
    let reader = login(app.clone(), "ana@nexo.test").await;
    const DATED: &str = ">04/12 11:05<";
    const EDITED: &str = ">04/12 11:05 · editado<";

    for (kind, path, one, none) in [
        ("post", "/panel/muro", ">1 comentario<", ">0 comentarios<"),
        (
            "news",
            "/panel/noticias",
            ">1 comentarios<",
            ">0 comentarios<",
        ),
    ] {
        // A comment of beto on what ana published.
        let id: Uuid = sqlx::query_scalar(
            "WITH p AS (INSERT INTO posts (tenant_id, author_id, kind, body) \
                        VALUES ($1, $2, $3, 'De Ana') RETURNING id) \
             INSERT INTO post_comments (tenant_id, post_id, author_id, body, created_at) \
             SELECT $1, p.id, $4, 'De Beto', '2026-12-04 11:05' FROM p RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(ana)
        .bind(kind)
        .bind(beto)
        .fetch_one(&pool)
        .await
        .unwrap();

        // Its author and who moderates find its menu; ana, who wrote the
        // publication, only that of hers.
        let menu = (
            format!("comentario-{id}-acciones-trigger"),
            "Más acciones del comentario de Test Prueba".to_owned(),
        );
        for (session, sees) in [(&author, true), (&admin, true), (&reader, false)] {
            let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
            let comment = comment(&body, "De Beto");
            let expected = if sees { vec![menu.clone()] } else { Vec::new() };
            assert_eq!(menus(comment), expected, "{path}");
            assert!(comment.contains(DATED), "{path}: {comment}");
            assert!(body.contains(one), "{path}: {body}");
            // Nothing is asked nor edited until it is chosen.
            assert!(!body.contains(r#"role="alertdialog""#), "{path}");
            assert!(!body.contains(r#"data-publicacion="editor""#), "{path}");
        }

        let id = id.to_string();
        let edit = form_body(&[("comment_id", &id), ("body", "Editado por Beto")]);
        let delete = form_body(&[("comment_id", &id)]);
        const SIGNED_OUT: &str = "Necesitás iniciar sesión.";
        for (function, form, session, why) in [
            (EditComment::PATH, &edit, Some(&reader), DENIED),
            (EditComment::PATH, &edit, Some(&admin), DENIED),
            (EditComment::PATH, &edit, None, SIGNED_OUT),
            (DeleteComment::PATH, &delete, Some(&reader), DENIED),
            (DeleteComment::PATH, &delete, None, SIGNED_OUT),
        ] {
            let session = session.map(String::as_str);
            let answer = form_post(app.clone(), function, form, session).await;
            assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
            let text = body_text(answer).await;
            assert!(text.contains(why), "{function}: {text}");
        }
        let (_, _, body) = page_get(app.clone(), path, Some(&reader)).await;
        assert!(comment(&body, "De Beto").contains(DATED), "{path}");

        let answer = form_post(app.clone(), EditComment::PATH, &edit, Some(&author)).await;
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
        for session in [&author, &reader, &admin] {
            let (_, _, body) = page_get(app.clone(), path, Some(session)).await;
            let comment = comment(&body, "Editado por Beto");
            assert!(comment.contains(EDITED), "{path}: {comment}");
            assert!(body.contains(one) && !body.contains(">De Beto<"), "{path}");
        }

        // Who moderates deletes it.
        let answer = form_post(app.clone(), DeleteComment::PATH, &delete, Some(&admin)).await;
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
        for session in [&author, &reader, &admin] {
            let (_, _, body) = page_get(app.clone(), path, Some(session)).await;
            assert!(!body.contains(">Editado por Beto<"), "{path}");
            assert!(body.contains(none), "{path}: {body}");
            assert!(body.contains(">De Ana<"), "{path}");
        }
    }
}

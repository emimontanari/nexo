//! Editing a publication through HTTP (T3 of
//! `odd/tasks/muro-interaccion.md`; S1, S11 and S12): what its author saves
//! is on the page of whoever reads it, marked as edited, in the Muro and in
//! Noticias. Who may edit what, row by row, is proven in
//! `crate::comms::edit_tests`.

use super::*;
use crate::comms::EditPost;
use crate::permissions::roles::DENIED;

#[sqlx::test(migrations = "./migrations")]
async fn an_edited_publication_says_so_to_whoever_reads_it(pool: sqlx::PgPool) {
    seed_linked_user(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin").await;
    let ana = seed_linked_user(&pool, DEMO_ORG_ID, "ana@nexo.test", "employee").await;
    seed_linked_user(&pool, DEMO_ORG_ID, "beto@nexo.test", "employee").await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let author = login(app.clone(), "ana@nexo.test").await;
    let reader = login(app.clone(), "beto@nexo.test").await;
    const DATED: &str = ">04/12 11:05<";
    const EDITED: &str = ">04/12 11:05 · editada<";

    for (kind, path) in [("post", "/panel/muro"), ("news", "/panel/noticias")] {
        if kind == "news" {
            // Only Administrador publishes news, and edits theirs.
            sqlx::query("UPDATE users SET role = 'admin' WHERE employee_id = $1")
                .bind(ana)
                .execute(&pool)
                .await
                .unwrap();
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO posts (tenant_id, author_id, kind, body, created_at) \
             VALUES ($1, $2, $3, 'Son 412 casos', '2026-12-04 11:05-03') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(ana)
        .bind(kind)
        .fetch_one(&pool)
        .await
        .unwrap();
        let id = id.to_string();
        let form = form_body(&[("post_id", &id), ("body", "Son 418 casos")]);
        let same = form_body(&[("post_id", &id), ("body", "Son 412 casos")]);

        // Refused, or saved with the same text, it reads as before.
        for (session, form, why) in [
            (Some(&admin), &form, Some(DENIED)),
            (Some(&reader), &form, Some(DENIED)),
            (None, &form, Some("Necesitás iniciar sesión.")),
            (Some(&author), &same, None),
        ] {
            let session = session.map(String::as_str);
            let answer = form_post(app.clone(), EditPost::PATH, form, session).await;
            let (status, text) = (answer.status(), body_text(answer).await);
            match why {
                Some(why) => {
                    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
                    assert!(text.contains(why), "{path}: {text}");
                }
                None => assert_eq!(status, StatusCode::OK, "{path}: {text}"),
            }
        }
        let (_, _, body) = page_get(app.clone(), path, Some(&reader)).await;
        assert!(body.contains(">Son 412 casos<"), "{path}: {body}");
        assert!(body.contains(DATED) && !body.contains(EDITED), "{path}");

        let answer = form_post(app.clone(), EditPost::PATH, &form, Some(&author)).await;
        assert_eq!(answer.status(), StatusCode::OK, "{path}");
        for session in [&author, &reader, &admin] {
            let (status, _, body) = page_get(app.clone(), path, Some(session)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
            assert!(body.contains(">Son 418 casos<"), "{path}: {body}");
            assert!(body.contains(EDITED) && !body.contains(DATED), "{path}");
            // Nothing is being edited until «Editar» is chosen.
            assert!(!body.contains(r#"data-publicacion="editor""#), "{path}");
        }
    }
}

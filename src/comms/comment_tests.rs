//! Editing and deleting a comment (T4 of `odd/tasks/muro-interaccion.md`;
//! S8, S11 and S12), through the server functions as the signed-in account
//! runs them, on the wall and in the news: its author does both, whoever
//! holds «Moderar el muro» deletes it, and nobody else anything; and that a
//! refusal, or the same text, writes nothing.

use uuid::Uuid;

use super::delete_tests::Fixture;
use super::*;
use crate::permissions::roles::DENIED;
use crate::permissions::tests::{account, in_session, refusal, Situation};
use crate::permissions::{Permission, SystemRole};

const GONE: &str = "El comentario no existe.";
const SIGNED_OUT: &str = "Necesitás iniciar sesión.";
/// Beto, who writes the comment of [`Fixture::publication`]; ana, who
/// wrote the publication, reads it.
const BETO: Situation = Situation::EmployeeWithReports;
const ANA: Situation = Situation::Plain;

impl Fixture {
    /// The oldest comment of the publication `post`.
    async fn comment_of(&self, post: Uuid) -> Uuid {
        sqlx::query_scalar(
            "SELECT id FROM post_comments WHERE post_id = $1 ORDER BY created_at, id LIMIT 1",
        )
        .bind(post)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn edit_comment(
        &self,
        who: Situation,
        id: Uuid,
        body: &str,
    ) -> Result<(), ServerFnError> {
        let (token, body) = (&self.w.get(who).token, body.to_owned());
        in_session(&self.pool, token, || edit_comment(id.to_string(), body)).await
    }

    async fn delete_comment(&self, who: Situation, id: Uuid) -> Result<(), ServerFnError> {
        let token = &self.w.get(who).token;
        in_session(&self.pool, token, || delete_comment(id.to_string())).await
    }

    /// The comments of `post`, as `who` reads them: those of the feed and
    /// the ones after them.
    async fn comments(&self, who: Situation, post: Uuid) -> Vec<CommentView> {
        let Thread { mut rows, next, .. } = self.read(who, post).await.comments;
        let (token, mut next) = (&self.w.get(who).token, next);
        while let Some(after) = next {
            let more = in_session(&self.pool, token, || {
                more_comments(post.to_string(), None, after)
            });
            let more = more.await.unwrap();
            rows.extend(more.rows);
            next = more.next;
        }
        rows
    }

    /// Every row but the comment `id`, and what an edit leaves of it.
    async fn around(&self, id: Uuid) -> (Vec<String>, String) {
        let kept: String = sqlx::query_scalar(
            "SELECT (to_jsonb(c) - 'body' - 'edited_at')::text FROM post_comments c WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let mut rows = self.stored().await;
        rows.retain(|row| !(row.starts_with("comment ") && row.contains(&id.to_string())));
        (rows, kept)
    }

    /// The version of the comment `id`: every write gives it another.
    async fn comment_version(&self, id: Uuid) -> String {
        sqlx::query_scalar("SELECT xmin::text FROM post_comments WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// Of a comment on a publication of `kind`: its author edits it, and it says
/// so to whoever reads it; nobody else does, neither who moderates nor who
/// wrote the publication, and a refused one leaves every row.
async fn its_author_edits_it_and_nobody_else(pool: sqlx::PgPool, kind: &str) {
    let f = Fixture::new(&pool).await;
    let (_, no_legajo) = account(&pool, f.w.a, "sin-legajo@a.dev", "employee", None).await;
    let other = f.publication(kind, true).await;
    let post = f.publication(kind, true).await;
    let id = f.comment_of(post).await;
    // Ana moderates, as Administrador does.
    f.moderation(SystemRole::Collaborator, true).await;
    let whole = f.stored().await;

    let session = |who: Situation| f.w.get(who).token.clone();
    for (who, token, why) in [
        ("admin", session(Situation::Admin), DENIED),
        ("ana", session(ANA), DENIED),
        ("lucas", session(Situation::Leader), GONE),
        ("sin legajo", no_legajo, GONE),
        ("other admin", session(Situation::OtherAdmin), GONE),
        ("other leader", session(Situation::OtherLeader), GONE),
        ("signed out", "no-session".into(), SIGNED_OUT),
    ] {
        let answer = in_session(&pool, &token, || {
            edit_comment(id.to_string(), "Otra cosa".into())
        })
        .await;
        assert_eq!(refusal(answer), why, "{who}");
        assert_eq!(f.stored().await, whole, "{who}");
    }
    let answer = f.edit_comment(BETO, Uuid::new_v4(), "Chau").await;
    assert_eq!(refusal(answer), GONE);
    let answer = in_session(&pool, &session(BETO), || {
        edit_comment("no-es-un-id".into(), "Chau".into())
    })
    .await;
    assert_eq!(refusal(answer), "Id inválido.");
    assert_eq!(f.stored().await, whole);

    let (before, around) = (f.comments(BETO, post).await, f.around(id).await);
    assert_eq!((before.len(), before[0].edited), (1, false));
    f.edit_comment(BETO, id, "  Bien\nhecho \n").await.unwrap();
    assert_eq!(f.around(id).await, around);
    for who in [BETO, ANA, Situation::Admin] {
        let read = f.comments(who, post).await;
        assert_eq!(read.len(), 1, "{who:?}");
        assert_eq!(read[0].body, "Bien\nhecho", "{who:?}");
        assert!(read[0].edited, "{who:?}");
        assert_eq!(read[0].own, who == BETO, "{who:?}");
        assert_eq!(read[0].editable, who == BETO, "{who:?}");
        assert_eq!(read[0].created_label, before[0].created_label, "{who:?}");
        let others = f.comments(who, other).await;
        assert_eq!((others[0].body.as_str(), others[0].edited), ("Bien", false));
        assert!(!f.read(who, post).await.edited, "not the publication");
    }
}

#[sqlx::test]
async fn the_author_of_a_comment_edits_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_edits_it_and_nobody_else(pool, "post").await;
}

#[sqlx::test]
async fn the_author_of_a_comment_on_the_news_edits_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_edits_it_and_nobody_else(pool, "news").await;
}

/// Of a comment on a publication of `kind`: its author deletes it, and only
/// it goes; nobody else does, not even who wrote the publication, and a
/// refused one leaves every row.
async fn its_author_deletes_it_and_nobody_else(pool: sqlx::PgPool, kind: &str) {
    let f = Fixture::new(&pool).await;
    let (_, no_legajo) = account(&pool, f.w.a, "sin-legajo@a.dev", "employee", None).await;
    let other = f.publication(kind, true).await;
    let post = f.publication(kind, true).await;
    let id = f.comment_of(post).await;
    let whole = f.stored().await;

    let session = |who: Situation| f.w.get(who).token.clone();
    for (who, token, why) in [
        ("ana", session(ANA), DENIED),
        ("lucas", session(Situation::Leader), GONE),
        ("sin legajo", no_legajo, GONE),
        ("other admin", session(Situation::OtherAdmin), GONE),
        ("other leader", session(Situation::OtherLeader), GONE),
        ("signed out", "no-session".into(), SIGNED_OUT),
    ] {
        let answer = in_session(&pool, &token, || delete_comment(id.to_string())).await;
        assert_eq!(refusal(answer), why, "{who}");
        assert_eq!(f.stored().await, whole, "{who}");
    }
    let answer = f.delete_comment(BETO, Uuid::new_v4()).await;
    assert_eq!(refusal(answer), GONE);
    let answer = in_session(&pool, &session(BETO), || {
        delete_comment("no-es-un-id".into())
    })
    .await;
    assert_eq!(refusal(answer), "Id inválido.");
    assert_eq!(f.stored().await, whole);

    let (rest, _) = f.around(id).await;
    assert_eq!(rest.len(), whole.len() - 1);
    f.delete_comment(BETO, id).await.unwrap();
    assert_eq!(f.stored().await, rest);
    for who in [BETO, ANA, Situation::Admin] {
        assert_eq!(f.comments(who, post).await.len(), 0, "{who:?}");
        assert_eq!(f.comments(who, other).await.len(), 1, "{who:?}");
    }
    // Already gone, for both.
    assert_eq!(refusal(f.delete_comment(BETO, id).await), GONE);
    assert_eq!(refusal(f.edit_comment(BETO, id, "Chau").await), GONE);
    assert_eq!(f.stored().await, rest);
}

#[sqlx::test]
async fn the_author_of_a_comment_deletes_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_deletes_it_and_nobody_else(pool, "post").await;
}

#[sqlx::test]
async fn the_author_of_a_comment_on_the_news_deletes_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_deletes_it_and_nobody_else(pool, "news").await;
}

/// «Moderar el muro»: whoever holds it deletes anybody's comment, on the
/// wall and in the news, among what they read; Administrador by default.
#[sqlx::test]
async fn whoever_moderates_deletes_the_comments_of_others(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        let everybodys = f.publication(kind, false).await;
        let nortes = f.publication(kind, true).await;
        let by_default = f.comment_of(nortes).await;
        f.delete_comment(Situation::Admin, by_default)
            .await
            .unwrap();
        assert_eq!(f.comments(ANA, nortes).await.len(), 0, "{kind}");

        // Lucas is given it, and does not read what is for Norte.
        let id = f.comment_of(everybodys).await;
        let nortes = f.publication(kind, true).await;
        let unread = f.comment_of(nortes).await;
        let whole = f.stored().await;
        let answer = f.delete_comment(Situation::Leader, id).await;
        assert_eq!(refusal(answer), DENIED, "{kind}");
        f.moderation(SystemRole::Leader, true).await;
        let answer = f.delete_comment(ANA, id).await;
        assert_eq!(refusal(answer), DENIED, "{kind}: not their role");
        let answer = f.delete_comment(Situation::Leader, unread).await;
        assert_eq!(refusal(answer), GONE, "{kind}");
        assert_eq!(f.stored().await, whole, "{kind}");
        f.delete_comment(Situation::Leader, id).await.unwrap();
        assert_eq!(f.comments(ANA, everybodys).await.len(), 0, "{kind}");
        f.moderation(SystemRole::Leader, false).await;
    }
}

/// Whoever comments is told the comment as the feed says it to them: the
/// page shows it when the feed cannot be read again.
#[sqlx::test]
async fn a_new_comment_is_answered_as_the_feed_says_it(pool: sqlx::PgPool) {
    use leptos::serde_json::to_value;
    let f = Fixture::new(&pool).await;
    // Whatever the hour, it is not that of the database.
    sqlx::query("UPDATE organizations SET time_zone = 'Pacific/Kiritimati' WHERE id = $1")
        .bind(f.w.a)
        .execute(&pool)
        .await
        .unwrap();
    for kind in ["post", "news"] {
        let post = f.publication(kind, false).await;
        for who in [ANA, BETO] {
            let token = &f.w.get(who).token;
            let answer = in_session(&pool, token, || {
                add_comment(post.to_string(), "  Muy\nbien ".into(), None)
            });
            let answer = to_value(answer.await.unwrap()).unwrap();
            let id = &answer["id"];
            let read = to_value(f.comments(who, post).await).unwrap();
            let read = read.as_array().unwrap();
            let same: Vec<_> = read.iter().filter(|one| one["id"] == *id).collect();
            assert_eq!(same, [&answer], "{kind}: {read:?}");
            assert_eq!(answer["body"], "Muy\nbien", "{kind}");
            assert_eq!(
                (&answer["own"], &answer["editable"]),
                (&true.into(), &true.into())
            );
        }
    }
}

/// Editing asks for what commenting asks for today; deleting one's own asks
/// for nothing.
#[sqlx::test]
async fn an_author_who_may_no_longer_comment_deletes_and_does_not_edit(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", false).await;
    let id = f.comment_of(post).await;
    let whole = f.stored().await;
    let beto = &f.w.get(BETO).user;
    let grants = crate::permissions::ssr::resolve(&pool, beto).await.unwrap();
    let set = |status: &'static str| {
        sqlx::query("UPDATE employees SET status = $2 WHERE id = $1")
            .bind(f.w.boss)
            .bind(status)
            .execute(&pool)
    };
    // An inactive legajo: its session is closed, and one that was closed
    // halfway is refused too.
    set("inactive").await.unwrap();
    let answer = f.edit_comment(BETO, id, "Chau").await;
    assert_eq!(refusal(answer), SIGNED_OUT);
    let answer = ssr::edit_comment_for(&pool, beto, &grants, id, "Chau").await;
    assert_eq!(refusal(answer), "Tu legajo no está activo.");
    set("active").await.unwrap();

    // Their card offers «Editar» only while it would not be refused; the
    // comment is theirs, to delete, either way.
    let offered = || async {
        let read = f.comments(BETO, post).await;
        (read[0].own, read[0].editable)
    };
    assert_eq!(offered().await, (true, true));
    let comments = Permission::WallReact.key();
    f.grant(SystemRole::Collaborator, comments, false).await;
    assert_eq!(offered().await, (true, false));
    let answer = f.edit_comment(BETO, id, "Chau").await;
    assert_eq!(refusal(answer), DENIED);
    assert_eq!(f.stored().await, whole);
    f.delete_comment(BETO, id).await.unwrap();
    assert_eq!(f.comments(ANA, post).await.len(), 0);
}

/// A comment on a publication its author no longer reads does not exist for
/// them either.
#[sqlx::test]
async fn a_comment_on_what_one_no_longer_reads_does_not_exist(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", true).await;
    let id = f.comment_of(post).await;
    f.leaves_norte(f.w.boss).await;
    let whole = f.stored().await;
    assert_eq!(refusal(f.edit_comment(BETO, id, "Chau").await), GONE);
    assert_eq!(refusal(f.delete_comment(BETO, id).await), GONE);
    assert_eq!(f.stored().await, whole);
}

/// The text follows the rules of a new comment.
#[sqlx::test]
async fn an_edited_comment_is_required_and_has_a_limit(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", false).await;
    let id = f.comment_of(post).await;
    let whole = f.stored().await;
    let add = |body: String| {
        let token = &f.w.get(BETO).token;
        in_session(&f.pool, token, move || {
            add_comment(post.to_string(), body, None)
        })
    };
    for (body, why) in [
        (String::new(), "El comentario no puede estar vacío."),
        (" \n\t ".into(), "El comentario no puede estar vacío."),
        (
            "ñ".repeat(2001),
            "El comentario no puede superar 2000 caracteres.",
        ),
    ] {
        assert_eq!(refusal(f.edit_comment(BETO, id, &body).await), why);
        assert_eq!(refusal(add(body).await), why, "a new one");
        assert_eq!(f.stored().await, whole);
    }
    let longest = "ñ".repeat(2000);
    f.edit_comment(BETO, id, &format!(" {longest} "))
        .await
        .unwrap();
    assert_eq!(f.comments(ANA, post).await[0].body, longest);
}

/// Saving what it already says is not an edit: nothing is written, and it
/// is not marked, whatever the end of its lines.
#[sqlx::test]
async fn saving_the_same_comment_writes_nothing(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", false).await;
    let id = f.comment_of(post).await;
    sqlx::query("UPDATE post_comments SET body = E'Muy\r\nbien' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let (whole, version) = (f.stored().await, f.comment_version(id).await);
    for body in ["Muy\r\nbien", "Muy\nbien", "  Muy\nbien\n"] {
        f.edit_comment(BETO, id, body).await.unwrap();
        assert_eq!(f.stored().await, whole, "{body:?}");
        assert_eq!(f.comment_version(id).await, version, "{body:?}");
    }
    assert!(!f.comments(ANA, post).await[0].edited);

    // Once edited, too: the mark stays as it was.
    f.edit_comment(BETO, id, "Chau").await.unwrap();
    let (edited, version) = (f.stored().await, f.comment_version(id).await);
    assert_ne!(edited, whole);
    f.edit_comment(BETO, id, "Chau").await.unwrap();
    assert_eq!(f.stored().await, edited);
    assert_eq!(f.comment_version(id).await, version);
}

/// An edit moves no comment, not even among those of the same instant; nor
/// does deleting one move the rest.
#[sqlx::test]
async fn the_comments_keep_their_order(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let post = f.publication("post", false).await;
    let first = f.comment_of(post).await;
    let author = &f.w.get(BETO).token;
    for body in ["Dos", "Tres", "Cuatro", "Cinco"] {
        in_session(&pool, author, || {
            add_comment(post.to_string(), body.into(), None)
        })
        .await
        .unwrap();
    }
    sqlx::query(
        "UPDATE post_comments SET created_at = CASE WHEN id = $1 \
             THEN timestamptz '2026-01-01 10:00' ELSE timestamptz '2026-01-02 10:00' END",
    )
    .bind(first)
    .execute(&pool)
    .await
    .unwrap();
    let ids = |comments: Vec<CommentView>| -> Vec<Uuid> {
        comments.into_iter().map(|comment| comment.id).collect()
    };
    let mut order = ids(f.comments(ANA, post).await);
    assert_eq!((order.len(), order[0]), (5, first));
    for id in order.clone() {
        f.edit_comment(BETO, id, "Chau").await.unwrap();
        assert_eq!(ids(f.comments(ANA, post).await), order);
    }
    let gone = order.remove(2);
    f.delete_comment(BETO, gone).await.unwrap();
    assert_eq!(ids(f.comments(ANA, post).await), order);
}

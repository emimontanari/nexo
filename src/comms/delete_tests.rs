//! Deleting a publication (T2 of `odd/tasks/muro-interaccion.md`; S1, S8,
//! S11 and S12), through the server function as the signed-in account runs
//! it: who may and who may not, on the wall and in the news; everything
//! that goes with it, its audience included; and that a refusal writes
//! nothing.

use uuid::Uuid;

use super::*;
use crate::leaves::failures::UNEXPECTED_FAILURE;
use crate::permissions::roles::{save_role_permissions, DENIED};
use crate::permissions::tests::{account, in_session, refusal, Situation, World};
use crate::permissions::{Permission, SystemRole};
use crate::segments::{
    assign_person, create_axis, create_value, delete_value, remove_person, value_in_use_text,
    ValueKey, ValueUse, Visibility,
};

/// The key of «Moderar el muro».
const MODERATE: &str = "comunicacion.moderar";
const NOT_FOUND: &str = "La publicación no existe.";

macro_rules! as_user {
    ($f:ident, $who:ident, $call:expr) => {
        in_session(&$f.pool, &$f.w.get(Situation::$who).token, || $call).await
    };
}

/// Company A of [`World`], where Norte (of an axis everybody sees) has ana
/// ("Plain") and beto ("EmployeeWithReports"): lucas, the leader, does not
/// read what is addressed to it.
pub(super) struct Fixture {
    pub(super) pool: sqlx::PgPool,
    pub(super) w: World,
    norte: ValueKey,
}

impl Fixture {
    pub(super) async fn new(pool: &sqlx::PgPool) -> Self {
        let w = World::build(pool).await;
        let token = &w.get(Situation::Admin).token;
        let axis = in_session(pool, token, || {
            create_axis("Proyecto".into(), Visibility::Everyone)
        })
        .await
        .unwrap();
        let norte = in_session(pool, token, || create_value(axis.key, "Norte".into()))
            .await
            .unwrap()
            .key;
        for person in [w.r1, w.boss] {
            in_session(pool, token, || assign_person(norte, person, None))
                .await
                .unwrap();
        }
        Self {
            pool: pool.clone(),
            w,
            norte,
        }
    }

    /// A publication of `kind` by ana, to Norte or to the whole company,
    /// with a comment of beto, the reactions of ana and beto, and his view.
    pub(super) async fn publication(&self, kind: &str, to_norte: bool) -> Uuid {
        let f = self;
        let audience = to_norte.then(|| Audience::of(vec![f.norte]).to_field());
        let id = as_user!(
            f,
            Admin,
            create_post(
                kind.into(),
                "Hola".into(),
                None,
                audience,
                None,
                None,
                None,
                None
            )
        )
        .unwrap();
        // Only Administrador publishes news; whoever stops being one keeps
        // theirs.
        sqlx::query("UPDATE posts SET author_id = $1 WHERE id = $2")
            .bind(f.w.r1)
            .bind(id)
            .execute(&f.pool)
            .await
            .unwrap();
        as_user!(
            f,
            EmployeeWithReports,
            add_comment(id.to_string(), "Bien".into(), None)
        )
        .unwrap();
        as_user!(
            f,
            EmployeeWithReports,
            toggle_reaction(id.to_string(), "love".into())
        )
        .unwrap();
        as_user!(f, Plain, toggle_reaction(id.to_string(), "like".into())).unwrap();
        as_user!(f, EmployeeWithReports, record_views(vec![id])).unwrap();
        id
    }

    /// Every row a publication is made of, as stored.
    pub(super) async fn stored(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT 'post ' || to_jsonb(p)::text FROM posts p \
             UNION ALL SELECT 'comment ' || to_jsonb(c)::text FROM post_comments c \
             UNION ALL SELECT 'reaction ' || to_jsonb(r)::text FROM post_reactions r \
             UNION ALL SELECT 'view ' || to_jsonb(v)::text FROM post_views v \
             UNION ALL SELECT 'audience ' || to_jsonb(a)::text FROM audiences a \
             UNION ALL SELECT 'value ' || to_jsonb(v)::text FROM audience_values v \
             ORDER BY 1",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// The ids of the feed of `kind` for `who`.
    async fn reads(&self, who: Situation, kind: &str) -> Vec<Uuid> {
        let token = &self.w.get(who).token;
        let feed = if kind == "news" {
            in_session(&self.pool, token, || news_feed(None)).await
        } else {
            in_session(&self.pool, token, || wall_feed(None)).await
        };
        feed.unwrap().rows.into_iter().map(|post| post.id).collect()
    }

    /// Gives `role` its defaults and «Moderar el muro», or only its
    /// defaults, as the roles screen does.
    pub(super) async fn moderation(&self, role: SystemRole, granted: bool) {
        self.grant(role, MODERATE, granted).await;
    }

    /// Gives `role` its defaults, with the permission `key` or without it,
    /// as the roles screen does.
    pub(super) async fn grant(&self, role: SystemRole, key: &str, granted: bool) {
        let f = self;
        let mut keys: Vec<String> = Permission::all()
            .filter(|p| p.default_for(role) && p.key() != key)
            .map(|p| p.key().to_owned())
            .collect();
        if granted {
            keys.push(key.into());
        }
        as_user!(f, Admin, save_role_permissions(role, keys)).unwrap();
    }

    /// Takes `person` out of Norte.
    pub(super) async fn leaves_norte(&self, person: Uuid) {
        let f = self;
        as_user!(f, Admin, remove_person(f.norte, person)).unwrap();
    }
}

/// Of a publication on `kind`: the author deletes theirs, with everything
/// it is made of and nothing else; nobody else does, and a refused one
/// leaves every row.
async fn its_author_deletes_it_and_nobody_else(pool: sqlx::PgPool, kind: &str) {
    let f = Fixture::new(&pool).await;
    let (_, no_legajo) = account(&pool, f.w.a, "sin-legajo@a.dev", "employee", None).await;
    // One more of the same people, which stays.
    f.publication(kind, true).await;
    let rest = f.stored().await;
    assert_eq!(
        rest.len(),
        7,
        "a post, a comment, two reactions, a view, an audience and its value: {rest:?}"
    );
    let id = f.publication(kind, true).await;
    let whole = f.stored().await;
    assert_eq!(whole.len(), 14);

    // Beto reads it, but it is not theirs. Who does not read it is told
    // the same as of one that does not exist: lucas, an account without a
    // legajo and the other company.
    let session = |who: Situation| f.w.get(who).token.clone();
    for (who, token, why) in [
        ("beto", session(Situation::EmployeeWithReports), DENIED),
        ("lucas", session(Situation::Leader), NOT_FOUND),
        ("sin legajo", no_legajo, NOT_FOUND),
        ("other admin", session(Situation::OtherAdmin), NOT_FOUND),
        ("other leader", session(Situation::OtherLeader), NOT_FOUND),
        (
            "signed out",
            "no-session".into(),
            "Necesitás iniciar sesión.",
        ),
    ] {
        let answer = in_session(&pool, &token, || delete_post(id.to_string())).await;
        assert_eq!(refusal(answer), why, "{who}");
        assert_eq!(f.stored().await, whole, "{who}");
    }
    for (sent, why) in [
        (Uuid::new_v4().to_string(), NOT_FOUND),
        ("no-es-un-id".into(), "Id inválido."),
    ] {
        let answer = as_user!(f, Plain, delete_post(sent.clone()));
        assert_eq!(refusal(answer), why, "{sent}");
    }
    assert_eq!(f.stored().await, whole);

    as_user!(f, Plain, delete_post(id.to_string())).unwrap();
    assert_eq!(f.stored().await, rest);
    for who in [
        Situation::Plain,
        Situation::EmployeeWithReports,
        Situation::Admin,
    ] {
        let feed = f.reads(who, kind).await;
        assert_eq!(feed.len(), 1, "{who:?}");
        assert!(!feed.contains(&id), "{who:?}");
    }
    // Already gone.
    let again = as_user!(f, Plain, delete_post(id.to_string()));
    assert_eq!(refusal(again), NOT_FOUND);
    assert_eq!(f.stored().await, rest);
}

#[sqlx::test]
async fn the_author_of_a_wall_post_deletes_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_deletes_it_and_nobody_else(pool, "post").await;
}

#[sqlx::test]
async fn the_author_of_a_news_item_deletes_it_and_nobody_else(pool: sqlx::PgPool) {
    its_author_deletes_it_and_nobody_else(pool, "news").await;
}

/// A value only that publication used can be deleted again.
#[sqlx::test]
async fn deleting_a_publication_frees_the_values_of_its_audience(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let id = f.publication("post", true).await;
    for person in [f.w.r1, f.w.boss] {
        as_user!(f, Admin, remove_person(f.norte, person)).unwrap();
    }
    let used = ValueUse {
        people: 0,
        posts: 1,
    };
    let refused = as_user!(f, Admin, delete_value(f.norte));
    assert_eq!(refusal(refused), value_in_use_text(used, false));
    as_user!(f, Plain, delete_post(id.to_string())).unwrap();
    assert_eq!(f.stored().await, Vec::<String>::new());
    as_user!(f, Admin, delete_value(f.norte)).unwrap();
}

/// «Moderar el muro»: whoever holds it deletes anybody's, wall and news;
/// only Administrador by default, and any role RR.HH. gives it to; always
/// in their company and among what they read.
#[sqlx::test]
async fn whoever_moderates_deletes_what_others_published(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let (_, no_legajo) = account(&pool, f.w.a, "sin-legajo@a.dev", "employee", None).await;
    for kind in ["post", "news"] {
        // By default: Administrador, also what is not addressed to them.
        let id = f.publication(kind, true).await;
        as_user!(f, Admin, delete_post(id.to_string())).unwrap();
        assert_eq!(f.stored().await, Vec::<String>::new(), "{kind}");

        for (role, holder, other) in [
            (
                SystemRole::Collaborator,
                Situation::EmployeeWithReports,
                Situation::OtherLeader,
            ),
            (
                SystemRole::Leader,
                Situation::Leader,
                Situation::StoredLeaderWithoutReports,
            ),
        ] {
            let everybodys = f.publication(kind, false).await.to_string();
            let whole = f.stored().await;
            let delete = |who: Situation| {
                let (pool, token) = (&f.pool, &f.w.get(who).token);
                in_session(pool, token, || delete_post(everybodys.clone()))
            };
            assert_eq!(refusal(delete(holder).await), DENIED, "{role:?}");
            f.moderation(role, true).await;
            // Not of the role that holds it, or of another company.
            let why = if other == Situation::OtherLeader {
                NOT_FOUND
            } else {
                DENIED
            };
            assert_eq!(refusal(delete(other).await), why, "{role:?}");
            // A role is of whoever has a legajo.
            let answer = in_session(&pool, &no_legajo, || delete_post(everybodys.clone())).await;
            assert_eq!(refusal(answer), DENIED, "{role:?}");
            assert_eq!(f.stored().await, whole, "{role:?}");
            delete(holder).await.unwrap();
            assert_eq!(f.stored().await, Vec::<String>::new(), "{role:?}");

            // What a moderator does not read does not exist for them.
            let nortes = f.publication(kind, true).await.to_string();
            let whole = f.stored().await;
            let answer = as_user!(f, Leader, delete_post(nortes.clone()));
            assert_eq!(refusal(answer), NOT_FOUND, "{role:?}");
            assert_eq!(f.stored().await, whole, "{role:?}");
            f.moderation(role, false).await;
            as_user!(f, Admin, delete_post(nortes)).unwrap();
        }
    }
}

/// The post that announces a recognition: only moderators delete it, not
/// who gave it nor who received it; the recognition and its points stay.
#[sqlx::test]
async fn the_post_of_a_recognition_is_deleted_only_by_moderators(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let value: Uuid = sqlx::query_scalar(
        "SELECT id FROM company_values WHERE tenant_id = $1 AND name = 'Innovación'",
    )
    .bind(f.w.a)
    .fetch_one(&pool)
    .await
    .unwrap();
    // What ana writes by hand is not automatic, even about a recognition.
    let written = as_user!(
        f,
        Plain,
        create_post(
            "post".into(),
            "🏆 Felicitaciones".into(),
            None,
            None,
            None,
            None,
            None,
            None
        )
    )
    .unwrap();
    as_user!(
        f,
        Plain,
        crate::culture::create_recognition(
            f.w.boss.to_string(),
            value.to_string(),
            "Gran idea".into(),
            "25".into()
        )
    )
    .unwrap();
    let posts: Vec<(Uuid, bool, Uuid)> =
        sqlx::query_as("SELECT id, automatic, author_id FROM posts ORDER BY automatic")
            .fetch_all(&pool)
            .await
            .unwrap();
    let automatic = posts[1].0;
    assert_eq!(posts, [(written, false, f.w.r1), (automatic, true, f.w.r1)]);
    let whole = f.stored().await;
    for who in [Situation::Plain, Situation::EmployeeWithReports] {
        let token = &f.w.get(who).token;
        let answer = in_session(&pool, token, || delete_post(automatic.to_string())).await;
        assert_eq!(refusal(answer), DENIED, "{who:?}");
        assert_eq!(f.stored().await, whole, "{who:?}");
    }
    as_user!(f, Admin, delete_post(automatic.to_string())).unwrap();
    assert_eq!(f.reads(Situation::Plain, "post").await, [written]);
    let given: (i64, i64) = sqlx::query_as("SELECT count(*), sum(points) FROM recognitions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(given, (1, 25));
}

/// Everything goes or nothing does: when the last step fails, the
/// publication stays whole and the database's words are not shown.
#[sqlx::test]
async fn a_deletion_that_fails_halfway_leaves_the_publication(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let id = f.publication("post", true).await;
    let whole = f.stored().await;
    for sql in [
        "CREATE FUNCTION fail_audience() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'no'; END $$",
        "CREATE TRIGGER fail_audience BEFORE DELETE ON audiences \
         FOR EACH ROW EXECUTE FUNCTION fail_audience()",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let answer = as_user!(f, Plain, delete_post(id.to_string()));
    assert_eq!(refusal(answer), UNEXPECTED_FAILURE);
    assert_eq!(f.stored().await, whole);
}

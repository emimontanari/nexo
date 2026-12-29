//! Pinning and unpinning a publication (T5 of `odd/tasks/muro-interaccion.md`;
//! S2, S8, S11 and S12), through the server function as the signed-in account
//! runs it, on the wall and in the news: only whoever holds «Moderar el
//! muro»; the order in which they were pinned, whatever their dates; that
//! each one reads the pinned ones addressed to them; and that a refusal, or
//! what already is as asked, writes nothing.

use uuid::Uuid;

use super::delete_tests::Fixture;
use super::*;
use crate::permissions::roles::DENIED;
use crate::permissions::tests::{account, in_session, refusal, Situation};
use crate::permissions::SystemRole;

const GONE: &str = "La publicación no existe.";
/// Ana, who wrote the publications of [`Fixture::publication`]; beto, who
/// reads them; lucas, the leader, who does not read those for Norte.
const ANA: Situation = Situation::Plain;
const BETO: Situation = Situation::EmployeeWithReports;
const LUCAS: Situation = Situation::Leader;

impl Fixture {
    async fn pin(&self, who: Situation, id: Uuid, pinned: bool) -> Result<(), ServerFnError> {
        let token = &self.w.get(who).token;
        in_session(&self.pool, token, || pin_post(id.to_string(), pinned)).await
    }

    /// The feed of `kind` as `who` reads it: the pinned ones, and the rest.
    async fn split(&self, who: Situation, kind: &str) -> (Vec<Uuid>, Vec<Uuid>) {
        let feed = self.feed(who, kind).await;
        let first_not = feed.iter().take_while(|post| post.pinned).count();
        let ids = |posts: &[PostView]| posts.iter().map(|post| post.id).collect();
        assert!(
            feed[first_not..].iter().all(|post| !post.pinned),
            "the pinned ones lead"
        );
        (ids(&feed[..first_not]), ids(&feed[first_not..]))
    }

    /// Every row, but what says whether a publication is pinned, and when.
    async fn but_the_pins(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT 'post ' || (to_jsonb(p) - 'pinned' - 'pin_seq')::text FROM posts p \
             UNION ALL SELECT 'comment ' || to_jsonb(c)::text FROM post_comments c \
             UNION ALL SELECT 'reaction ' || to_jsonb(r)::text FROM post_reactions r \
             UNION ALL SELECT 'audience ' || to_jsonb(a)::text FROM audiences a \
             UNION ALL SELECT 'value ' || to_jsonb(v)::text FROM audience_values v \
             ORDER BY 1",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// Dates the publication `id` on that day of January.
    async fn dated(&self, id: Uuid, day: u32) {
        sqlx::query(
            "UPDATE posts SET created_at = make_timestamptz(2026, 1, $2, 10, 0, 0) WHERE id = $1",
        )
        .bind(id)
        .bind(day as i32)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// The post that announces a recognition ana gives to beto.
    async fn automatic(&self) -> Uuid {
        let value: Uuid =
            sqlx::query_scalar("SELECT id FROM company_values WHERE tenant_id = $1 ORDER BY name")
                .bind(self.w.a)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        in_session(&self.pool, &self.w.get(ANA).token, || {
            crate::culture::create_recognition(
                self.w.boss.to_string(),
                value.to_string(),
                "Gran idea".into(),
                "25".into(),
            )
        })
        .await
        .unwrap();
        sqlx::query_scalar("SELECT id FROM posts WHERE automatic")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

/// Administrador pins and unpins theirs, somebody else's and the post of a
/// recognition: whoever reads it finds it so, and nothing else changes.
#[sqlx::test]
async fn whoever_moderates_pins_and_unpins_any_publication(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        let token = &f.w.get(Situation::Admin).token;
        let own = in_session(&pool, token, || {
            create_post(
                kind.into(),
                "De Paula".into(),
                None,
                None,
                None,
                None,
                None,
                None,
            )
        })
        .await
        .unwrap();
        let mut ids = vec![own, f.publication(kind, true).await];
        if kind == "post" {
            ids.push(f.automatic().await);
        }
        let other = f.publication(kind, false).await;
        let rest = f.but_the_pins().await;
        for id in ids {
            assert!(!f.read(ANA, id).await.pinned, "{kind}");
            f.pin(Situation::Admin, id, true).await.unwrap();
            for who in [ANA, BETO, Situation::Admin] {
                assert_eq!(f.split(who, kind).await.0, [id], "{kind}: {who:?}");
                assert!(!f.read(who, other).await.pinned, "{kind}: {who:?}");
            }
            assert_eq!(f.but_the_pins().await, rest, "{kind}");
            f.pin(Situation::Admin, id, false).await.unwrap();
            for who in [ANA, BETO, Situation::Admin] {
                assert!(f.split(who, kind).await.0.is_empty(), "{kind}: {who:?}");
            }
            assert_eq!(f.but_the_pins().await, rest, "{kind}");
        }
    }
}

/// Nobody without the permission pins or unpins, not even who wrote it, and
/// what one does not read does not exist; refused, every row stays.
#[sqlx::test]
async fn nobody_else_pins_nor_unpins(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let (_, no_legajo) = account(&pool, f.w.a, "sin-legajo@a.dev", "employee", None).await;
    for kind in ["post", "news"] {
        let plain = f.publication(kind, true).await;
        let pinned = f.publication(kind, true).await;
        f.pin(Situation::Admin, pinned, true).await.unwrap();
        assert!(f.read(ANA, pinned).await.pinned);
        let whole = f.stored().await;
        let session = |who: Situation| f.w.get(who).token.clone();
        for (who, token, why) in [
            ("ana, its author", session(ANA), DENIED),
            ("beto", session(BETO), DENIED),
            ("lucas", session(LUCAS), GONE),
            ("sin legajo", no_legajo.clone(), GONE),
            ("other admin", session(Situation::OtherAdmin), GONE),
            ("other leader", session(Situation::OtherLeader), GONE),
            (
                "signed out",
                "no-session".into(),
                "Necesitás iniciar sesión.",
            ),
        ] {
            // Also asking for what it already is.
            for (id, asked) in [
                (plain, true),
                (pinned, false),
                (plain, false),
                (pinned, true),
            ] {
                let answer = in_session(&pool, &token, || pin_post(id.to_string(), asked)).await;
                assert_eq!(refusal(answer), why, "{kind}: {who}, {asked}");
                assert_eq!(f.stored().await, whole, "{kind}: {who}, {asked}");
            }
        }
        for (sent, why) in [
            (Uuid::new_v4().to_string(), GONE),
            ("no-es-un-id".into(), "Id inválido."),
        ] {
            let token = session(Situation::Admin);
            let answer = in_session(&pool, &token, || pin_post(sent.clone(), true)).await;
            assert_eq!(refusal(answer), why, "{sent}");
        }
        assert_eq!(f.stored().await, whole, "{kind}");
    }
}

/// The permission is of any role RR.HH. gives it to, over what its holder
/// reads: somebody else's, and theirs.
#[sqlx::test]
async fn a_role_given_the_permission_pins_what_it_reads(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        let everybodys = f.publication(kind, false).await;
        let nortes = f.publication(kind, true).await;
        assert_eq!(refusal(f.pin(LUCAS, everybodys, true).await), DENIED);
        f.moderation(SystemRole::Leader, true).await;
        let whole = f.stored().await;
        assert_eq!(refusal(f.pin(LUCAS, nortes, true).await), GONE, "{kind}");
        assert_eq!(refusal(f.pin(ANA, everybodys, true).await), DENIED);
        assert_eq!(f.stored().await, whole, "{kind}");
        f.pin(LUCAS, everybodys, true).await.unwrap();
        assert_eq!(f.split(ANA, kind).await.0, [everybodys], "{kind}");
        f.moderation(SystemRole::Leader, false).await;
        assert_eq!(refusal(f.pin(LUCAS, everybodys, false).await), DENIED);

        // Ana wrote both.
        f.moderation(SystemRole::Collaborator, true).await;
        f.pin(ANA, nortes, true).await.unwrap();
        assert_eq!(f.split(ANA, kind).await.0, [nortes, everybodys], "{kind}");
        f.pin(ANA, everybodys, false).await.unwrap();
        assert_eq!(f.split(ANA, kind).await.0, [nortes], "{kind}");
        f.moderation(SystemRole::Collaborator, false).await;
    }
}

/// The last one pinned goes first, whatever the date of each; unpinned, it
/// goes back to the place it was published in, and pinned again, it is the
/// last one.
#[sqlx::test]
async fn the_last_one_pinned_goes_first(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        let mut ids = Vec::new();
        for day in 1..=4 {
            let id = f.publication(kind, false).await;
            // Their dates go the other way.
            f.dated(id, 9 - day).await;
            ids.push(id);
        }
        let [one, two, three, four] = ids[..] else {
            unreachable!()
        };
        let admin = Situation::Admin;
        // Neither the order of their dates nor its opposite.
        for id in [two, three, one] {
            f.pin(admin, id, true).await.unwrap();
        }
        let expected = (vec![one, three, two], vec![four]);
        assert_eq!(f.split(ANA, kind).await, expected, "{kind}");

        f.pin(admin, three, false).await.unwrap();
        let expected = (vec![one, two], vec![four, three]);
        assert_eq!(f.split(ANA, kind).await, expected, "{kind}");
        f.pin(admin, two, false).await.unwrap();
        f.pin(admin, two, true).await.unwrap();
        let expected = (vec![two, one], vec![four, three]);
        assert_eq!(f.split(ANA, kind).await, expected, "{kind}");
        // Its date says nothing of when it was pinned.
        f.dated(one, 9).await;
        assert_eq!(f.split(ANA, kind).await, expected, "{kind}");
    }
}

/// Pinning what is pinned, or unpinning what is not, writes nothing: it
/// keeps its place.
#[sqlx::test]
async fn asking_for_what_it_already_is_writes_nothing(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        let [first, last, never] = [
            f.publication(kind, false).await,
            f.publication(kind, false).await,
            f.publication(kind, false).await,
        ];
        let admin = Situation::Admin;
        f.pin(admin, first, true).await.unwrap();
        f.pin(admin, last, true).await.unwrap();
        let order = (vec![last, first], vec![never]);
        assert_eq!(f.split(ANA, kind).await, order, "{kind}");
        let whole = f.stored().await;
        for (id, pinned) in [(first, true), (last, true), (never, false)] {
            let version = f.version(id).await;
            f.pin(admin, id, pinned).await.unwrap();
            assert_eq!(f.version(id).await, version, "{kind}: {pinned}");
        }
        assert_eq!(f.stored().await, whole, "{kind}");
        assert_eq!(f.split(ANA, kind).await, order, "{kind}");
    }
}

/// Two who pin the same one at once: the second waits for the first, and
/// then finds it pinned and writes nothing.
#[sqlx::test]
async fn pinned_twice_at_once_it_takes_one_place(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let id = f.publication("post", false).await;
    let mut first = pool.begin().await.unwrap();
    sqlx::query("UPDATE posts SET pinned = TRUE, pin_seq = nextval('posts_pin_seq') WHERE id = $1")
        .bind(id)
        .execute(&mut *first)
        .await
        .unwrap();
    let version: String = sqlx::query_scalar("SELECT xmin::text FROM posts WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *first)
        .await
        .unwrap();
    let (other, admin) = (pool.clone(), f.w.get(Situation::Admin).user.clone());
    let second = tokio::spawn(async move {
        let grants = crate::permissions::ssr::resolve(&other, &admin)
            .await
            .unwrap();
        ssr::pin_post_for(&other, &admin, &grants, id, true).await
    });
    one_waits(&pool).await;
    first.commit().await.unwrap();
    second.await.unwrap().unwrap();
    assert_eq!(f.version(id).await, version);
    assert_eq!(f.split(ANA, "post").await.0, [id]);
}

/// Goes on once somebody waits for a lock.
async fn one_waits(pool: &sqlx::PgPool) {
    let mut waiting = 0;
    for _ in 0..1_500 {
        waiting = sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(waiting, 1, "the second waits");
}

/// Pinned or unpinned by somebody else while the feed is being read again,
/// it is all as it was when the reading started: nothing is missing nor
/// twice, and the total counts what is there.
#[sqlx::test]
async fn read_again_it_is_all_of_one_moment(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    // More than a page, the first one published is the one that moves.
    let id = f.publication("post", false).await;
    for _ in 0..11 {
        f.publication("post", false).await;
    }
    let admin = f.w.get(Situation::Admin).user.clone();
    for pinned in [true, false] {
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE posts IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *writer)
            .await
            .unwrap();
        let (other, reader) = (pool.clone(), admin.clone());
        let read = tokio::spawn(async move {
            ssr::feed_again_for(&other, &reader, "post", i64::MIN, &[]).await
        });
        one_waits(&pool).await;
        sqlx::query(
            "UPDATE posts SET pinned = $2, \
                 pin_seq = CASE WHEN $2 THEN nextval('posts_pin_seq') END WHERE id = $1",
        )
        .bind(id)
        .bind(pinned)
        .execute(&mut *writer)
        .await
        .unwrap();
        writer.commit().await.unwrap();

        let meanwhile = read.await.unwrap().unwrap();
        let after = ssr::feed_again_for(&pool, &admin, "post", i64::MIN, &[]).await;
        for (page, pinned) in [(meanwhile, !pinned), (after.unwrap(), pinned)] {
            assert_eq!((page.rows.len(), page.total), (12, 12), "{pinned}");
            let places: Vec<usize> = (0..12).filter(|n| page.rows[*n].id == id).collect();
            assert_eq!(places, [if pinned { 0 } else { 11 }], "{pinned}");
            assert_eq!(page.rows[places[0]].pinned, pinned);
        }
    }
}

/// Read again, a feed asks for what reading it asks for, each its own.
#[sqlx::test]
async fn read_again_it_is_for_who_reads_it(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let token = &f.w.get(ANA).token;
    for (news, key) in [
        (false, "comunicacion.ver_muro"),
        (true, "comunicacion.ver_noticias"),
    ] {
        f.grant(SystemRole::Collaborator, key, false).await;
        let answer = in_session(&pool, token, || feed_again(news, i64::MIN, Vec::new())).await;
        assert_eq!(refusal(answer.map(|_| ())), DENIED, "{key}");
        let other = in_session(&pool, token, || feed_again(!news, i64::MIN, Vec::new())).await;
        assert!(other.is_ok(), "{key}");
        let answer = in_session(&pool, "no-session", || {
            feed_again(news, i64::MIN, Vec::new())
        })
        .await;
        assert_eq!(refusal(answer.map(|_| ())), "Necesitás iniciar sesión.");
    }
}

/// Pinned or not, a publication is for its audience.
#[sqlx::test]
async fn each_one_reads_the_pinned_ones_addressed_to_them(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for kind in ["post", "news"] {
        let everybodys = f.publication(kind, false).await;
        let nortes = f.publication(kind, true).await;
        for id in [everybodys, nortes] {
            f.pin(Situation::Admin, id, true).await.unwrap();
        }
        for (who, expected) in [
            (ANA, vec![nortes, everybodys]),
            (BETO, vec![nortes, everybodys]),
            (Situation::Admin, vec![nortes, everybodys]),
            (LUCAS, vec![everybodys]),
            (Situation::OtherAdmin, vec![]),
        ] {
            let read = f.split(who, kind).await;
            assert_eq!(read, (expected, vec![]), "{kind}: {who:?}");
        }
    }
}

/// A news item pinned as it is published is the last one pinned; a wall
/// post is never published pinned.
#[sqlx::test]
async fn a_news_item_is_published_pinned_and_takes_its_place(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let publish = |kind: &'static str, pinned: Option<&str>| {
        let token = &f.w.get(Situation::Admin).token;
        let pinned = pinned.map(str::to_owned);
        in_session(&f.pool, token, move || {
            create_post(
                kind.into(),
                "Hola".into(),
                None,
                None,
                pinned,
                None,
                None,
                None,
            )
        })
    };
    let before = publish("news", None).await.unwrap();
    let created = publish("news", Some("true")).await.unwrap();
    let plain = publish("news", None).await.unwrap();
    f.dated(before, 3).await;
    f.dated(created, 2).await;
    f.dated(plain, 1).await;
    // Their dates go the other way.
    let expected = (vec![created], vec![plain, before]);
    assert_eq!(f.split(ANA, "news").await, expected);

    f.pin(Situation::Admin, plain, true).await.unwrap();
    let another = publish("news", Some("on")).await.unwrap();
    let expected = (vec![another, plain, created], vec![before]);
    assert_eq!(f.split(ANA, "news").await, expected);
    f.pin(Situation::Admin, created, false).await.unwrap();
    let expected = (vec![another, plain], vec![created, before]);
    assert_eq!(f.split(ANA, "news").await, expected);

    let wall = publish("post", Some("true")).await.unwrap();
    assert_eq!(f.split(ANA, "post").await, (vec![], vec![wall]));
}

//! Publications addressed by segment (T5 of `odd/tasks/segmentacion.md`;
//! S2, S5, S8, S9 and S10), through the server functions as the signed-in
//! account runs them: who may publish to whom, who reads, reacts and
//! comments, and what each reader is told of the audience. What an audience
//! means is proven in `crate::segments::audience_tests`.

use uuid::Uuid;

use super::*;
use crate::permissions::tests::{in_session, refusal, Situation, World};
use crate::segments::audience::{
    ARCHIVED_CHOSEN, AUDIENCE_INVALID, MAX_VALUES, NOTHING_CHOSEN, REACHES_NOBODY, TOO_MANY_VALUES,
};
use crate::segments::{
    archive_value, assign_person, create_axis, create_value, delete_axis, delete_value, list_axes,
    update_axis, value_in_use_text, AxisKey, ValueKey, ValueUse, Visibility, VALUE_NOT_FOUND,
};

/// Company A of [`World`]: Ventas is lucas (the leader), ana ("Plain") and
/// sole; Tecnología, the admin, beto ("EmployeeWithReports") and caro.
/// Proyecto (everybody sees it) has Norte, with ana and beto, and Sur, with
/// nobody; Centro (only RR.HH. sees it) has Uno, with ana.
struct Fixture {
    pool: sqlx::PgPool,
    w: World,
    ventas: ValueKey,
    norte: ValueKey,
    sur: ValueKey,
    uno: ValueKey,
}

macro_rules! as_user {
    ($f:ident, $who:ident, $call:expr) => {
        in_session(&$f.pool, &$f.w.get(Situation::$who).token, || $call).await
    };
}

impl Fixture {
    async fn new(pool: &sqlx::PgPool) -> Self {
        let w = World::build(pool).await;
        let ventas: Uuid = sqlx::query_scalar(
            "SELECT id FROM departments WHERE tenant_id = $1 AND name = 'Ventas'",
        )
        .bind(w.a)
        .fetch_one(pool)
        .await
        .unwrap();
        let mut f = Self {
            pool: pool.clone(),
            ventas: ValueKey {
                axis: AxisKey::Area,
                id: ventas,
            },
            norte: ValueKey {
                axis: AxisKey::Area,
                id: ventas,
            },
            sur: ValueKey {
                axis: AxisKey::Area,
                id: ventas,
            },
            uno: ValueKey {
                axis: AxisKey::Area,
                id: ventas,
            },
            w,
        };
        f.norte = f.value("Proyecto", Visibility::Everyone, "Norte").await;
        let axis = f.norte.axis;
        let this = &f;
        let sur = as_user!(this, Admin, create_value(axis, "Sur".into())).unwrap();
        f.sur = sur.key;
        f.uno = f.value("Centro", Visibility::AdminsOnly, "Uno").await;
        for (value, person) in [(f.norte, f.w.r1), (f.norte, f.w.boss), (f.uno, f.w.r1)] {
            as_user!(f, Admin, assign_person(value, person, None)).unwrap();
        }
        f
    }

    /// A new axis with one value.
    async fn value(&self, axis: &str, visibility: Visibility, value: &str) -> ValueKey {
        let f = self;
        let axis = as_user!(f, Admin, create_axis(axis.into(), visibility)).unwrap();
        let value = as_user!(f, Admin, create_value(axis.key, value.into())).unwrap();
        value.key
    }

    /// Everything a publication writes.
    async fn stored(&self) -> (i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM posts), (SELECT count(*) FROM audiences), \
                    (SELECT count(*) FROM audience_values)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// The bodies of the feed of `kind` for `who`, oldest first.
    async fn reads(&self, who: Situation, kind: &str) -> Vec<String> {
        let mut feed = self.feed(who, kind).await;
        feed.reverse();
        feed.into_iter().map(|post| post.body).collect()
    }

    async fn feed(&self, who: Situation, kind: &str) -> Vec<PostView> {
        let token = &self.w.get(who).token;
        if kind == "news" {
            in_session(&self.pool, token, || news_feed(None)).await
        } else {
            in_session(&self.pool, token, || wall_feed(None)).await
        }
        .unwrap()
        .rows
    }
}

fn field(values: &[ValueKey]) -> Option<String> {
    Some(Audience::of(values.to_vec()).to_field())
}

/// Publishes `$body` on the wall as `$who` to the values `$to`.
macro_rules! publish {
    ($f:ident, $who:ident, $body:expr, $to:expr) => {
        as_user!(
            $f,
            $who,
            create_post(
                "post".into(),
                $body.into(),
                None,
                field(&$to),
                None,
                None,
                None,
                None
            )
        )
    };
}

#[sqlx::test]
async fn each_one_reads_what_is_addressed_to_them_and_what_they_wrote(pool: sqlx::PgPool) {
    use Situation::{Admin, EmployeeWithReports, Leader, OtherAdmin, OtherLeader, Plain};
    let f = Fixture::new(&pool).await;
    let everyone = as_user!(
        f,
        Leader,
        create_post(
            "post".into(),
            "a todos".into(),
            None,
            None,
            None,
            None,
            None,
            None
        )
    );
    everyone.unwrap();
    publish!(f, Leader, "a ventas", [f.ventas]).unwrap();
    // The leader has no value of Proyecto: outside their own audience.
    publish!(f, Leader, "a norte", [f.norte]).unwrap();
    publish!(f, Leader, "a ventas y norte", [f.ventas, f.norte]).unwrap();
    publish!(f, Admin, "a uno", [f.uno]).unwrap();
    let all = [
        "a todos",
        "a ventas",
        "a norte",
        "a ventas y norte",
        "a uno",
    ];
    // Ana (Ventas, Norte, Uno) is in all of them; Beto (Tecnología, Norte)
    // has only one of the two of the fourth; the author reads all of theirs
    // (S10), and not the one of somebody else's audience.
    assert_eq!(f.reads(Plain, "post").await, all);
    assert_eq!(
        f.reads(EmployeeWithReports, "post").await,
        ["a todos", "a norte"]
    );
    assert_eq!(f.reads(Leader, "post").await, all[..4]);
    // RR.HH. reads every one of the company; another company, none.
    assert_eq!(f.reads(Admin, "post").await, all);
    for other in [OtherAdmin, OtherLeader] {
        assert_eq!(f.reads(other, "post").await, Vec::<String>::new());
    }
    // An account without a legajo reads what is for everybody.
    let (_, token) =
        crate::permissions::tests::account(&pool, f.w.a, "sin@a.dev", "employee", None).await;
    let feed = in_session(&pool, &token, || wall_feed(None)).await.unwrap();
    let bodies: Vec<&str> = feed.rows.iter().map(|post| post.body.as_str()).collect();
    assert_eq!(bodies, ["a todos"]);

    // It follows the person: out of Norte, they stop reading it.
    let sur = f.sur;
    let (beto, norte) = (f.w.boss, f.norte.id);
    as_user!(f, Admin, assign_person(sur, beto, Some(norte))).unwrap();
    assert_eq!(f.reads(EmployeeWithReports, "post").await, ["a todos"]);

    // Reacting and commenting need reading it; the author may.
    let id = |body: &'static str| {
        let f = &f;
        async move {
            let feed = f.feed(Admin, "post").await;
            let post = feed.into_iter().find(|post| post.body == body).unwrap();
            post.id.to_string()
        }
    };
    let hidden = id("a norte").await;
    for answer in [
        as_user!(
            f,
            EmployeeWithReports,
            toggle_reaction(hidden.clone(), "like".into())
        ),
        as_user!(
            f,
            EmployeeWithReports,
            add_comment(hidden.clone(), "Hola".into(), None)
        )
        .map(drop),
    ] {
        assert_eq!(refusal(answer), "La publicación no existe.");
    }
    as_user!(f, Leader, toggle_reaction(hidden.clone(), "like".into())).unwrap();
    as_user!(f, Leader, add_comment(hidden, "Mía".into(), None)).unwrap();
}

#[sqlx::test]
async fn news_are_addressed_the_same_way(pool: sqlx::PgPool) {
    use Situation::{Admin, EmployeeWithReports, Leader, Plain};
    let f = Fixture::new(&pool).await;
    for (body, audience) in [("todas", None), ("ventas", field(&[f.ventas]))] {
        let news = create_post(
            "news".into(),
            body.into(),
            Some("Título".into()),
            audience,
            None,
            None,
            None,
            None,
        );
        as_user!(f, Admin, news).unwrap();
    }
    assert_eq!(f.reads(Plain, "news").await, ["todas", "ventas"]);
    assert_eq!(f.reads(Leader, "news").await, ["todas", "ventas"]);
    assert_eq!(f.reads(EmployeeWithReports, "news").await, ["todas"]);
    assert_eq!(f.reads(Admin, "news").await, ["todas", "ventas"]);
}

#[sqlx::test]
async fn a_refused_audience_writes_nothing(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let before = f.stored().await;
    let foreign: Uuid =
        sqlx::query_scalar("SELECT id FROM departments WHERE tenant_id = $1 LIMIT 1")
            .bind(f.w.b)
            .fetch_one(&pool)
            .await
            .unwrap();
    let foreign = ValueKey {
        axis: AxisKey::Area,
        id: foreign,
    };
    let unknown = ValueKey {
        axis: f.norte.axis,
        id: Uuid::new_v4(),
    };
    for (answer, message) in [
        // Another company's, unknown, or an axis they may not see (S9), also
        // next to one they may.
        (publish!(f, Plain, "x", [foreign]), VALUE_NOT_FOUND),
        (publish!(f, Plain, "x", [unknown]), VALUE_NOT_FOUND),
        (publish!(f, Plain, "x", [f.uno]), VALUE_NOT_FOUND),
        (publish!(f, Plain, "x", [f.ventas, f.uno]), VALUE_NOT_FOUND),
        (publish!(f, Leader, "x", [f.uno]), VALUE_NOT_FOUND),
        (publish!(f, Admin, "x", [foreign]), VALUE_NOT_FOUND),
        // Nobody has it, or nobody meets it all.
        (publish!(f, Plain, "x", [f.sur]), REACHES_NOBODY),
        (publish!(f, Admin, "x", [f.sur, f.ventas]), REACHES_NOBODY),
        (publish!(f, Plain, "x", []), NOTHING_CHOSEN),
    ] {
        assert_eq!(refusal(answer), message);
        assert_eq!(f.stored().await, before, "{message}");
    }
    // Something else than an audience is not the whole company.
    for bad in ["todos", "{\"Segments\":\"x\"}"] {
        let call = create_post(
            "post".into(),
            "x".into(),
            None,
            Some(bad.into()),
            None,
            None,
            None,
            None,
        );
        assert_eq!(refusal(as_user!(f, Plain, call)), AUDIENCE_INVALID);
    }
    // More values than an audience has, whatever they are.
    let many: Vec<ValueKey> = (0..=MAX_VALUES as u128)
        .map(|n| ValueKey {
            id: Uuid::from_u128(n),
            ..f.ventas
        })
        .collect();
    assert_eq!(refusal(publish!(f, Admin, "x", many)), TOO_MANY_VALUES);
    assert_eq!(f.stored().await, before);
    // Archived (S8).
    let norte = f.norte;
    as_user!(f, Admin, archive_value(norte, true)).unwrap();
    assert_eq!(refusal(publish!(f, Admin, "x", [f.norte])), ARCHIVED_CHOSEN);
    assert_eq!(f.stored().await, before);
}

/// Publishing news and publishing on the wall are two permissions: whoever
/// has only the first is told nothing of the axes nor the reach, and still
/// writes news for the whole company.
#[sqlx::test]
async fn the_news_editor_does_not_need_the_permission_of_the_wall(pool: sqlx::PgPool) {
    use crate::permissions::{Held, Permission};
    use crate::segments::audience_picker::AXES_UNAVAILABLE;
    use crate::test_support::open_tags;
    let f = Fixture::new(&pool).await;
    sqlx::query("DELETE FROM role_permissions WHERE permission = 'comunicacion.publicar'")
        .execute(&pool)
        .await
        .unwrap();
    let (axes, everyone) = as_user!(f, Plain, addressing());
    assert!(axes.is_none() && everyone.is_err(), "{axes:?} {everyone:?}");
    let html = Owner::new().with(|| {
        provide_context(Held::of([Permission::NewsPublish]));
        view! { <NewsComposer axes everyone refresh=RwSignal::new(0)/> }.to_html()
    });
    assert!(html.contains(r#"data-noticias="editor""#), "{html}");
    assert!(html.contains(AXES_UNAVAILABLE), "{html}");
    assert!(html.contains("Publicar noticia"), "{html}");
    let segment = open_tags(&html, r#"value="segmentar""#)[0];
    assert!(segment.contains(" disabled"), "{segment}");
}

/// What the reader is told, as it is sent to them.
#[sqlx::test]
async fn a_private_axis_is_never_named_to_who_may_not_see_it(pool: sqlx::PgPool) {
    use Situation::{Admin, Leader, Plain};
    let f = Fixture::new(&pool).await;
    publish!(f, Leader, "visible", [f.ventas, f.norte]).unwrap();
    publish!(f, Admin, "privada", [f.uno, f.ventas]).unwrap();
    let label = |feed: &[PostView], body: &str| {
        let post = feed.iter().find(|post| post.body == body).unwrap();
        post.audience.text()
    };
    let shown = "Área: Ventas · Proyecto: Norte";
    let admin = f.feed(Admin, "post").await;
    assert_eq!(label(&admin, "visible"), shown);
    assert_eq!(label(&admin, "privada"), "Área: Ventas · Centro: Uno");
    // Ana is in it, and still is told only that it is segmented.
    let ana = f.feed(Plain, "post").await;
    assert_eq!(label(&ana, "visible"), shown);
    assert_eq!(label(&ana, "privada"), "Audiencia segmentada");
    let sent = leptos::serde_json::to_string(&ana).unwrap();
    assert!(sent.contains("Norte"), "{sent}");
    for absent in ["Centro", "Uno", "audience_id", &f.uno.id.to_string()] {
        assert!(!sent.contains(absent), "{absent}: {sent}");
    }

    // The axis turned private: from then on it hides the older one too,
    // also from its author.
    let axis = f.norte.axis;
    let private = update_axis(axis, "Proyecto".into(), Visibility::SelfAndAdmins);
    as_user!(f, Admin, private).unwrap();
    for who in [Plain, Leader] {
        let feed = f.feed(who, "post").await;
        assert_eq!(label(&feed, "visible"), "Audiencia segmentada", "{who:?}");
    }
    let admin = f.feed(Admin, "post").await;
    assert_eq!(label(&admin, "visible"), shown);
}

#[sqlx::test]
async fn a_value_of_an_audience_stays_and_may_be_archived(pool: sqlx::PgPool) {
    use Situation::EmployeeWithReports;
    let f = Fixture::new(&pool).await;
    // A value only a publication uses: its people left it afterwards.
    publish!(f, Admin, "a norte", [f.norte]).unwrap();
    publish!(f, Admin, "a ventas y norte", [f.ventas, f.norte]).unwrap();
    let (norte, axis) = (f.norte, f.norte.axis);
    let used = ValueUse {
        people: 2,
        posts: 2,
    };
    let answer = as_user!(f, Admin, delete_value(norte));
    assert_eq!(refusal(answer), value_in_use_text(used, false));
    for person in [f.w.r1, f.w.boss] {
        as_user!(f, Admin, crate::segments::remove_person(norte, person)).unwrap();
    }
    let answer = as_user!(f, Admin, delete_value(norte));
    assert_eq!(
        refusal(answer),
        "Hay 2 publicaciones del Muro o de Noticias dirigidas a este valor: mientras existan no \
         se puede borrar, pero sí archivar. Deja de ofrecerse, y lo conservan las publicaciones y \
         las personas que lo tienen."
    );
    let answer = as_user!(f, Admin, delete_axis(axis));
    assert_eq!(
        refusal(answer),
        "Hay 2 publicaciones del Muro o de Noticias dirigidas a valores de Proyecto. Mientras \
         tanto, podés cambiarle el nombre o la visibilidad, o archivar sus valores."
    );
    // The page knows before asking: each value, and the axis (a
    // publication with two of its values once).
    let axes = as_user!(f, Admin, list_axes()).unwrap();
    let proyecto = axes.iter().find(|own| own.key == axis).unwrap();
    assert_eq!((proyecto.posts, proyecto.values[0].posts), (2, 2));
    assert_eq!(proyecto.values[1].posts, 0);
    assert_eq!(axes[0].posts, 1, "the one addressed to an área too");

    // Archived: it says so, keeps its people and is still shown.
    let (sur, beto) = (f.sur, f.w.boss);
    as_user!(f, Admin, assign_person(norte, beto, None)).unwrap();
    as_user!(f, Admin, archive_value(norte, true)).unwrap();
    assert_eq!(f.reads(EmployeeWithReports, "post").await, ["a norte"]);
    let feed = f.feed(EmployeeWithReports, "post").await;
    assert_eq!(feed[0].audience.text(), "Proyecto: Norte");
    let answer = as_user!(f, Admin, delete_value(norte));
    assert_eq!(
        refusal(answer),
        "Lo tiene 1 persona. Hay 2 publicaciones del Muro o de Noticias dirigidas a este valor: \
         mientras existan no se puede borrar."
    );
    // What nothing uses goes.
    as_user!(f, Admin, delete_value(sur)).unwrap();
}

/// A publication shares the values it is addressed to until it is written,
/// so one being deleted or archived meanwhile is seen, in both orders.
#[sqlx::test]
async fn a_publication_and_the_end_of_its_value_wait_for_each_other(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let waiting = || async {
        for _ in 0..1_500 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity \
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting > 0 {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        false
    };
    let before = f.stored().await;
    // The value is being archived: the publication waits, and is refused.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE segment_values SET archived_at = now() WHERE id = $1")
        .bind(f.norte.id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let audience = Audience::of(vec![f.norte]);
    let (other, admin) = (pool.clone(), f.w.get(Situation::Admin).user.clone());
    let task = tokio::spawn(async move {
        ssr::create_post_for(&other, &admin, "post", "x", None, Some(&audience), false).await
    });
    assert!(waiting().await, "the publication waits");
    tx.commit().await.unwrap();
    assert_eq!(refusal(task.await.unwrap()), ARCHIVED_CHOSEN);
    assert_eq!(f.stored().await, before);
    // The publication is being written: the deletion waits, and is refused.
    let uno = f.uno;
    let ana = f.w.r1;
    let audience = Audience::of(vec![uno]);
    let admin = f.w.get(Situation::Admin).user.clone();
    let mut tx = pool.begin().await.unwrap();
    ssr::create_post_in(&mut tx, &admin, "post", "x", None, Some(&audience), false)
        .await
        .unwrap();
    sqlx::query("DELETE FROM employee_segments WHERE employee_id = $1 AND value_id = $2")
        .bind(ana)
        .bind(uno.id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let (other, deleter) = (pool.clone(), admin.clone());
    let task =
        tokio::spawn(
            async move { crate::segments::ssr::delete_value(&other, &deleter, uno).await },
        );
    assert!(waiting().await, "the deletion waits");
    tx.commit().await.unwrap();
    let used = ValueUse {
        people: 0,
        posts: 1,
    };
    assert_eq!(refusal(task.await.unwrap()), value_in_use_text(used, false));
}

//! What the roles screen reads besides the model (S8, T8 of
//! `odd/tasks/usuarios-roles-ajustes.md`): the list's members and last
//! change, the people who have each role and who may be made
//! Administrador. RR.HH. only, always within its own company. The world is
//! the one of `super::tests`.

use chrono::{DateTime, Utc};

use super::catalogue::{Permission, SystemRole};
use super::roles::{self, ssr as screen, Person, CANDIDATES_LIMIT, DENIED};
use super::tests::{account, in_session, legajo, refusal, Situation, World};

/// The names of `people`, in order.
fn names(people: &[Person]) -> Vec<String> {
    people.iter().map(|person| person.name.clone()).collect()
}

/// The legajo name the world gives the account `email`.
fn named(email: &str) -> String {
    format!("{email} Prueba")
}

#[sqlx::test]
async fn only_rrhh_reads_the_screen_and_only_its_company(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    for situation in [
        Situation::Leader,
        Situation::StoredLeaderWithoutReports,
        Situation::EmployeeWithReports,
        Situation::Plain,
        Situation::OtherLeader,
    ] {
        let token = &w.get(situation).token;
        assert_eq!(
            refusal(in_session(&pool, token, roles::roles_overview).await),
            DENIED,
            "{situation:?}"
        );
        for role in SystemRole::ALL {
            assert_eq!(
                refusal(in_session(&pool, token, || roles::role_people(role)).await),
                DENIED,
                "{situation:?} {role:?}"
            );
        }
        assert_eq!(
            refusal(in_session(&pool, token, || roles::admin_candidates(String::new())).await),
            DENIED,
            "{situation:?}"
        );
    }

    // The other company's admin sees its own people only.
    let other = &w.get(Situation::OtherAdmin).token;
    let candidates = in_session(&pool, other, || roles::admin_candidates(String::new()))
        .await
        .unwrap();
    assert_eq!(names(&candidates), [named("omar@b.dev")]);
    for role in SystemRole::ALL {
        let listed = in_session(&pool, other, || roles::role_people(role))
            .await
            .unwrap();
        assert!(
            listed
                .people
                .iter()
                .all(|person| person.email.ends_with("@b.dev")),
            "{role:?}: {listed:?}"
        );
    }
}

#[sqlx::test]
async fn the_people_of_each_role_are_the_ones_role_members_counts(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let token = &w.get(Situation::Admin).token;
    // An admin without a legajo: listed by email, with nothing else.
    let (zeta, _) = account(&pool, w.a, "zeta@a.dev", "admin", None).await;
    let members = in_session(&pool, token, roles::role_members).await.unwrap();

    let admins = in_session(&pool, token, || roles::role_people(SystemRole::Admin))
        .await
        .unwrap();
    assert_eq!(admins.total, members.admins.len() as u64);
    assert_eq!(
        admins.people,
        vec![
            Person {
                user_id: w.get(Situation::Admin).user.id,
                name: named("paula@a.dev"),
                email: "paula@a.dev".into(),
                detail: "Analista · Tecnología".into(),
                reports: 0,
                you: true,
            },
            Person {
                user_id: zeta.id,
                name: "zeta@a.dev".into(),
                email: "zeta@a.dev".into(),
                detail: String::new(),
                reports: 0,
                you: false,
            }
        ]
    );

    // Líder: who has an active direct report, with how many.
    let leaders = in_session(&pool, token, || roles::role_people(SystemRole::Leader))
        .await
        .unwrap();
    assert_eq!(leaders.total, members.leaders);
    let led: Vec<(String, String, u64, bool)> = leaders
        .people
        .iter()
        .map(|p| (p.name.clone(), p.detail.clone(), p.reports, p.you))
        .collect();
    assert_eq!(
        led,
        vec![
            (
                named("beto@a.dev"),
                "Analista · Tecnología".into(),
                1,
                false
            ),
            (named("lucas@a.dev"), "Analista · Ventas".into(), 1, false),
        ]
    );

    // Colaborador: every account able to sign in with a legajo.
    let collaborators = in_session(&pool, token, || {
        roles::role_people(SystemRole::Collaborator)
    })
    .await
    .unwrap();
    assert_eq!(collaborators.total, members.collaborators);
    assert_eq!(
        names(&collaborators.people),
        [
            named("ana@a.dev"),
            named("beto@a.dev"),
            named("lucas@a.dev"),
            named("paula@a.dev"),
            named("sole@a.dev"),
        ]
    );
}

#[sqlx::test]
async fn candidates_are_the_companys_active_people_with_an_account(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let token = &w.get(Situation::Admin).token;
    // Not offered: an account whose legajo is inactive, one without a
    // legajo, a legajo without an account (`r3`) and the admin herself.
    for (email, legajo) in [("ines@a.dev", Some(w.r1x)), ("sinlegajo@a.dev", None)] {
        sqlx::query(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, 'x', 'employee', $3)",
        )
        .bind(w.a)
        .bind(email)
        .bind(legajo)
        .execute(&pool)
        .await
        .unwrap();
    }
    let search = |text: &str| {
        let text = text.to_owned();
        in_session(&pool, token, move || roles::admin_candidates(text))
    };

    assert_eq!(
        names(&search("").await.unwrap()),
        [
            named("ana@a.dev"),
            named("beto@a.dev"),
            named("lucas@a.dev"),
            named("sole@a.dev"),
        ]
    );
    // By name or email, any case; nothing in the search is a wildcard.
    assert_eq!(
        names(&search("  LUC ").await.unwrap()),
        [named("lucas@a.dev")]
    );
    assert_eq!(
        names(&search("sole@a").await.unwrap()),
        [named("sole@a.dev")]
    );
    assert!(search("%").await.unwrap().is_empty());
    assert!(search("_").await.unwrap().is_empty());
    assert!(
        search("omar").await.unwrap().is_empty(),
        "another company's"
    );
    let found = search("beto").await.unwrap();
    assert_eq!(found[0].detail, "Analista · Tecnología");
    assert_eq!(found[0].reports, 1);
    assert!(!found[0].you);

    // Once one is Administrador, it is no longer offered.
    let ana = w.get(Situation::Plain).user.id;
    in_session(&pool, token, || roles::add_administrator(ana))
        .await
        .unwrap();
    assert!(search("ana@").await.unwrap().is_empty());

    // Never more than the limit.
    for n in 0..CANDIDATES_LIMIT {
        let email = format!("extra{n}@a.dev");
        let id = legajo(&pool, w.a, &email, None, None, "active").await;
        account(&pool, w.a, &email, "employee", Some(id)).await;
    }
    assert_eq!(search("").await.unwrap().len() as i64, CANDIDATES_LIMIT);
}

#[sqlx::test]
async fn the_overview_counts_members_and_shows_the_last_change(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = w.get(Situation::Admin).clone();
    let overview = in_session(&pool, &admin.token, roles::roles_overview)
        .await
        .unwrap();
    let rows: Vec<(SystemRole, u64, bool)> = overview
        .iter()
        .map(|row| (row.role, row.members, row.last.is_some()))
        .collect();
    assert_eq!(
        rows,
        vec![
            (SystemRole::Admin, 1, false),
            (SystemRole::Leader, 2, false),
            (SystemRole::Collaborator, 5, false),
        ],
        "nobody changed anything yet"
    );

    // A save of Líder's permissions and an administrator added: each is
    // the last change of its role, by whoever made it, today.
    let keys: Vec<String> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader) && *p != Permission::SchedulePublish)
        .map(|p| p.key().to_owned())
        .collect();
    in_session(&pool, &admin.token, || {
        roles::save_role_permissions(SystemRole::Leader, keys)
    })
    .await
    .unwrap();
    let ana = w.get(Situation::Plain).user.id;
    in_session(&pool, &admin.token, || roles::add_administrator(ana))
        .await
        .unwrap();
    let overview = screen::overview(&pool, &admin.user).await.unwrap();
    let admin_day = stored_day(&pool, w.a, SystemRole::Admin).await;
    let leader_day = stored_day(&pool, w.a, SystemRole::Leader).await;
    type Row = (SystemRole, u64, Option<(chrono::NaiveDate, String)>);
    let rows: Vec<Row> = overview
        .iter()
        .map(|row| {
            (
                row.role,
                row.members,
                row.last.as_ref().map(|last| (last.on, last.by.clone())),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                SystemRole::Admin,
                2,
                Some((admin_day, named("paula@a.dev")))
            ),
            (
                SystemRole::Leader,
                2,
                Some((leader_day, named("paula@a.dev")))
            ),
            (SystemRole::Collaborator, 5, None),
        ]
    );

    // The other company sees none of it.
    let other = w.get(Situation::OtherAdmin).user.clone();
    let theirs = screen::overview(&pool, &other).await.unwrap();
    assert!(theirs.iter().all(|row| row.last.is_none()), "{theirs:?}");
    assert_eq!(theirs[0].members, 1);
}

/// The last change of a role is the last one recorded, whatever its
/// instant says. `changed_at` is the database's `now()`, the start of the
/// writing transaction, and a clock can step back between two writes (the
/// test VM's goes back ~0.2 s about every 10 s). Here every change is
/// stamped a day before the one recorded before it: the list still shows
/// the second administrator's save as Líder's last change, on its day.
#[sqlx::test]
async fn a_clock_that_steps_back_does_not_change_the_last_change(pool: sqlx::PgPool) {
    sqlx::raw_sql(
        "CREATE FUNCTION step_back() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN \
             NEW.changed_at := now() - make_interval(days => \
                 (SELECT count(*) FROM role_changes)::int); \
             RETURN NEW; \
         END $$; \
         CREATE TRIGGER step_back BEFORE INSERT ON role_changes \
             FOR EACH ROW EXECUTE FUNCTION step_back();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let w = World::build(&pool).await;
    let paula = w.get(Situation::Admin).clone();
    let (zeta, zeta_token) = account(&pool, w.a, "zeta@a.dev", "admin", None).await;
    let defaults: Vec<String> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader))
        .map(|p| p.key().to_owned())
        .collect();
    let without_publish: Vec<String> = defaults
        .iter()
        .filter(|key| key.as_str() != Permission::SchedulePublish.key())
        .cloned()
        .collect();
    in_session(&pool, &paula.token, || {
        roles::save_role_permissions(SystemRole::Leader, without_publish)
    })
    .await
    .unwrap();
    in_session(&pool, &zeta_token, || {
        roles::save_role_permissions(SystemRole::Leader, defaults)
    })
    .await
    .unwrap();

    // The clock went back: zeta's change is stamped a day before Paula's.
    let stamps: Vec<(uuid::Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT changed_by, changed_at FROM role_changes WHERE tenant_id = $1 \
         ORDER BY changed_at DESC",
    )
    .bind(w.a)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        stamps.iter().map(|(by, _)| *by).collect::<Vec<_>>(),
        [paula.user.id, zeta.id],
        "{stamps:?}"
    );
    let zeta_day = crate::leaves::clock::today_at(&pool, w.a, stamps[1].1)
        .await
        .unwrap();

    let overview = screen::overview(&pool, &paula.user).await.unwrap();
    let leader = overview
        .iter()
        .find(|row| row.role == SystemRole::Leader)
        .unwrap();
    assert_eq!(
        leader.last.as_ref().map(|last| (last.on, last.by.clone())),
        Some((zeta_day, "zeta@a.dev".to_owned()))
    );
}

/// The day `tenant`'s last recorded change of `role` was stored on, in the
/// company's zone (read through [`crate::leaves::clock::today_at`], never
/// the machine's clock or a fixed offset).
async fn stored_day(
    pool: &sqlx::PgPool,
    tenant: uuid::Uuid,
    role: SystemRole,
) -> chrono::NaiveDate {
    let at: DateTime<Utc> = sqlx::query_scalar(
        "SELECT changed_at FROM role_changes WHERE tenant_id = $1 AND role = $2 \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(tenant)
    .bind(role.key())
    .fetch_one(pool)
    .await
    .unwrap();
    crate::leaves::clock::today_at(pool, tenant, at)
        .await
        .unwrap()
}

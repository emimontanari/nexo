//! The permission model on the database (S7, S9 and S13 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T7): the catalogue, the default
//! grants of migration 0042, the resolver (cumulative roles, the scope
//! rule, one grant revoked flips exactly that permission, stale rows
//! ignored, tenant isolation) and the server functions of the roles screen
//! (who may use them, validation, the record of each change, the rules on
//! administrators and their lock, shared with deactivating a legajo).
//! The equivalence with today's guards is in `super::equivalence_tests`.

use std::collections::BTreeSet;
use std::future::Future;

use chrono::NaiveDate;
use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::catalogue::{Permission, Reach, SystemRole, CATALOGUE};
use super::roles::{
    self, ssr as screen, PermissionLine, ADMIN_FIXED, DENIED, LAST_ADMIN, OWN_ADMIN, USER_NOT_FOUND,
};
use super::ssr::{reaches, resolve, Grants, PeopleScope, Target};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;
use crate::turnos::assignment::ssr::{people, View};

// ---------------------------------------------------------------------------
// Fixture: one world shared with the equivalence tests
// ---------------------------------------------------------------------------

/// A company.
pub(crate) async fn company(pool: &sqlx::PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
        .bind(slug)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// An área of `tenant`.
pub(crate) async fn area(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A legajo of `tenant`.
pub(crate) async fn legajo(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    area: Option<Uuid>,
    manager: Option<Uuid>,
    status: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, hire_date, \
              department_id, manager_id, status) \
         VALUES ($1, $2, 'Prueba', $2, 'Analista', '2024-03-01', $3, $4, $5) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(area)
    .bind(manager)
    .bind(status)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// An account of `tenant` stored with `role`, linked to `legajo`, with an
/// open session: the user as the session lookup resolves it, and the token.
pub(crate) async fn account(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    role: &str,
    legajo: Option<Uuid>,
) -> (AuthUser, String) {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, 'x', $3, $4) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(role)
    .bind(legajo)
    .fetch_one(pool)
    .await
    .unwrap();
    let token = Uuid::new_v4().to_string();
    crate::auth::ssr::create_session_row(pool, id, &token)
        .await
        .unwrap();
    let user = crate::auth::ssr::session_user_by_token(pool, &token)
        .await
        .unwrap()
        .expect("the session resolves");
    (user, token)
}

/// Runs `f` as a request of the session `token`: the pool and the cookie
/// in its context, as the Leptos integration provides them, so the real
/// guards and server functions run.
pub(crate) async fn in_session<T, F: Future<Output = T>>(
    pool: &sqlx::PgPool,
    token: &str,
    f: impl FnOnce() -> F,
) -> T {
    use leptos::prelude::{provide_context, Owner};
    use leptos::reactive::computed::ScopedFuture;

    let owner = Owner::new();
    let future = owner.with(|| {
        provide_context(pool.clone());
        let (parts, ()) = axum::http::Request::builder()
            .header(
                axum::http::header::COOKIE,
                format!("{}={token}", crate::auth::ssr::SESSION_COOKIE),
            )
            .body(())
            .unwrap()
            .into_parts();
        provide_context(parts);
        ScopedFuture::new(f())
    });
    future.await
}

/// The text of a refusal.
pub(crate) fn refusal<T: std::fmt::Debug>(result: Result<T, ServerFnError>) -> String {
    crate::attendance::clock::refusal_text(&result.expect_err("refused"))
}

/// The situations every rule is checked in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Situation {
    /// Stored `'admin'`, with a legajo and no reports.
    Admin,
    /// Stored `'leader'`, with an active and an inactive direct report.
    Leader,
    /// (a) Stored `'leader'` without any direct report.
    StoredLeaderWithoutReports,
    /// (b) Stored `'employee'` with an active direct report.
    EmployeeWithReports,
    /// Stored `'employee'`, no reports (the leader's active report).
    Plain,
    /// An admin of another company.
    OtherAdmin,
    /// A stored leader of another company, with an active report there.
    OtherLeader,
}

impl Situation {
    pub(crate) const ALL: [Situation; 7] = [
        Situation::Admin,
        Situation::Leader,
        Situation::StoredLeaderWithoutReports,
        Situation::EmployeeWithReports,
        Situation::Plain,
        Situation::OtherAdmin,
        Situation::OtherLeader,
    ];
}

/// One signed-in user of the world.
#[derive(Clone)]
pub(crate) struct Someone {
    pub user: AuthUser,
    pub token: String,
}

/// Company A (the demo company, which has the seeded catalogues: leave
/// types, shifts) and company B, with every situation.
pub(crate) struct World {
    pub a: Uuid,
    pub b: Uuid,
    /// The admin's legajo (Tecnología).
    pub admin_legajo: Uuid,
    /// The leader's legajo (Ventas).
    pub lead: Uuid,
    /// The leader's active report (Ventas): the plain employee's legajo.
    pub r1: Uuid,
    /// The leader's inactive report.
    pub r1x: Uuid,
    /// The stored leader's legajo, without reports (Ventas).
    pub lone: Uuid,
    /// The legajo of the employee with reports (Tecnología).
    pub boss: Uuid,
    /// Their active report (Tecnología), without an account.
    pub r3: Uuid,
    /// The other company's leader and their report.
    pub b_lead: Uuid,
    pub b_report: Uuid,
    pub b_admin_legajo: Uuid,
    pub people: Vec<(Situation, Someone)>,
}

impl World {
    pub(crate) fn get(&self, situation: Situation) -> &Someone {
        &self
            .people
            .iter()
            .find(|(s, _)| *s == situation)
            .expect("every situation is built")
            .1
    }

    pub(crate) async fn build(pool: &sqlx::PgPool) -> World {
        let a = DEMO_ORG_ID;
        let b = company(pool, "otra").await;
        let sales = area(pool, a, "Ventas").await;
        let tech = area(pool, a, "Tecnología").await;
        let admin_legajo = legajo(pool, a, "paula@a.dev", Some(tech), None, "active").await;
        let lead = legajo(pool, a, "lucas@a.dev", Some(sales), None, "active").await;
        let r1 = legajo(pool, a, "ana@a.dev", Some(sales), Some(lead), "active").await;
        let r1x = legajo(pool, a, "ines@a.dev", Some(sales), Some(lead), "inactive").await;
        let lone = legajo(pool, a, "sole@a.dev", Some(sales), None, "active").await;
        let boss = legajo(pool, a, "beto@a.dev", Some(tech), None, "active").await;
        let r3 = legajo(pool, a, "caro@a.dev", Some(tech), Some(boss), "active").await;
        let b_area = area(pool, b, "Planta").await;
        area(pool, b, "Oficina").await;
        let b_admin_legajo = legajo(pool, b, "olga@b.dev", None, None, "active").await;
        let b_lead = legajo(pool, b, "omar@b.dev", Some(b_area), None, "active").await;
        let b_report = legajo(pool, b, "otto@b.dev", Some(b_area), Some(b_lead), "active").await;
        let mut people = Vec::new();
        for (situation, tenant, email, role, legajo) in [
            (Situation::Admin, a, "paula@a.dev", "admin", admin_legajo),
            (Situation::Leader, a, "lucas@a.dev", "leader", lead),
            (
                Situation::StoredLeaderWithoutReports,
                a,
                "sole@a.dev",
                "leader",
                lone,
            ),
            (
                Situation::EmployeeWithReports,
                a,
                "beto@a.dev",
                "employee",
                boss,
            ),
            (Situation::Plain, a, "ana@a.dev", "employee", r1),
            (
                Situation::OtherAdmin,
                b,
                "olga@b.dev",
                "admin",
                b_admin_legajo,
            ),
            (Situation::OtherLeader, b, "omar@b.dev", "leader", b_lead),
        ] {
            let (user, token) = account(pool, tenant, email, role, Some(legajo)).await;
            people.push((situation, Someone { user, token }));
        }
        World {
            a,
            b,
            admin_legajo,
            lead,
            r1,
            r1x,
            lone,
            boss,
            r3,
            b_lead,
            b_report,
            b_admin_legajo,
            people,
        }
    }
}

/// Every stored grant of `tenant`, as `role:permission`.
async fn stored(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT role || ':' || permission FROM role_permissions WHERE tenant_id = $1 ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The catalogue's defaults, as `role:permission`.
fn catalogue_defaults() -> Vec<String> {
    let mut rows: Vec<String> = CATALOGUE
        .iter()
        .flat_map(|info| {
            info.defaults
                .iter()
                .map(move |role| format!("{}:{}", role.key(), info.key))
        })
        .collect();
    rows.sort();
    rows
}

/// Everything the screen's writes touch in `tenant`.
async fn snapshot(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'grant', role, permission) FROM role_permissions \
         WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'change', changed_by, role, action, permission, \
                                    member_id) FROM role_changes WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'user', id, role) FROM users WHERE tenant_id = $1 \
         ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every change recorded in `tenant`, in the order it was recorded
/// (`seq`; `changed_at` can step back between two writes): (who, role,
/// action, permission, member).
async fn changes(
    pool: &sqlx::PgPool,
    tenant: Uuid,
) -> Vec<(Uuid, String, String, Option<String>, Option<Uuid>)> {
    sqlx::query_as(
        "SELECT changed_by, role, action, permission, member_id FROM role_changes \
         WHERE tenant_id = $1 ORDER BY seq",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn stored_role(pool: &sqlx::PgPool, user: Uuid) -> String {
    sqlx::query_scalar("SELECT role FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .unwrap()
}

// ---------------------------------------------------------------------------
// The catalogue and the migration
// ---------------------------------------------------------------------------

#[test]
fn the_catalogue_is_one_entry_per_permission_with_consistent_holders() {
    let mut keys = BTreeSet::new();
    for (index, info) in CATALOGUE.iter().enumerate() {
        assert_eq!(info.permission as usize, index, "{} out of order", info.key);
        assert_eq!(Permission::from_key(info.key), Some(info.permission));
        assert!(keys.insert(info.key), "{} twice", info.key);
        let (module, action) = info.key.split_once('.').expect("module.action");
        assert!(
            [module, action]
                .iter()
                .all(|part| !part.is_empty()
                    && part.chars().all(|c| c.is_ascii_lowercase() || c == '_')),
            "{} is not a stable key",
            info.key
        );
        assert!(!info.label.is_empty() && !info.description.is_empty());
        assert!(info.holders.contains(&SystemRole::Admin), "{}", info.key);
        assert!(
            info.defaults
                .iter()
                .all(|role| role.editable() && info.holders.contains(role)),
            "{}: a default its role may not hold",
            info.key
        );
        // Líder reaches direct reports, Colaborador oneself or the company.
        for role in info.holders {
            match role {
                SystemRole::Leader => assert_ne!(info.reach, Reach::Own, "{}", info.key),
                SystemRole::Collaborator => assert_ne!(info.reach, Reach::Team, "{}", info.key),
                SystemRole::Admin => {}
            }
        }
    }
    assert_eq!(Permission::all().count(), CATALOGUE.len());
    assert_eq!(Permission::from_key("no.existe"), None);
    for role in SystemRole::ALL {
        assert_eq!(SystemRole::from_key(role.key()), Some(role));
    }
}

/// «Moderar el muro» (S8 of `odd/tasks/muro-interaccion.md`): only
/// Administrador holds it by default, and RR.HH. may give it to either
/// editable role, over the whole company.
#[test]
fn moderating_the_wall_is_administradors_until_it_is_given() {
    let moderate = Permission::from_key("comunicacion.moderar").expect("in the catalogue");
    let info = moderate.info();
    assert_eq!(info.label, "Moderar el muro");
    assert_eq!(info.reach, Reach::Company);
    for role in SystemRole::ALL {
        assert!(moderate.may_be_held_by(role), "{role:?}");
        assert!(!moderate.default_for(role), "{role:?}");
    }
    assert!(!info.general && info.locked.is_none());
}

/// T9 migrated every guard of the inventory: every permission is applied,
/// so `ENFORCED` holds and every role's screen saves what the app applies
/// (the notice of a role whose permissions are not applied keeps its own
/// test in `super::page_tests`).
#[test]
fn every_permission_is_applied_once_t9_migrated_every_guard() {
    let pending: Vec<&str> = CATALOGUE
        .iter()
        .filter(|info| !info.applied)
        .map(|info| info.key)
        .collect();
    assert!(pending.is_empty(), "not applied: {pending:?}");
    // `ENFORCED` is derived: true exactly when nothing is pending.
    assert_eq!(super::ENFORCED, pending.is_empty());
    for role in SystemRole::ALL {
        assert!(role.applied(), "{role:?}");
    }
    // The general reads (S18) and the floor.
    let general: BTreeSet<&str> = CATALOGUE
        .iter()
        .filter(|info| info.general)
        .map(|info| info.key)
        .collect();
    assert_eq!(
        general,
        BTreeSet::from([
            "usuarios.ver_mi_legajo",
            "comunicacion.ver_muro",
            "comunicacion.ver_noticias",
            "reconocimientos.ver",
            "reconocimientos.ver_celebraciones",
            "organigrama.ver",
            "usuarios.ver_directorio",
        ])
    );
    for info in CATALOGUE
        .iter()
        .filter(|info| info.general || info.locked.is_some())
    {
        assert!(
            info.defaults.contains(&SystemRole::Collaborator),
            "{}",
            info.label
        );
    }
}

#[sqlx::test]
async fn migration_0042_seeds_the_catalogue_defaults_for_every_company(pool: sqlx::PgPool) {
    let defaults = catalogue_defaults();
    let function: Vec<String> = sqlx::query_scalar(
        "SELECT role || ':' || permission FROM role_permission_defaults() ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        function, defaults,
        "the migration's defaults are the catalogue's"
    );
    // The demo company existed before 0042; this one is created after it.
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, defaults);
    let later = company(&pool, "despues").await;
    assert_eq!(stored(&pool, later).await, defaults);
    let recorded: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM role_changes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(recorded, 0, "seeding the defaults records no change");
}

/// Applies the migrations from `first` to `last` on the database of `pool`.
async fn migrate(pool: &sqlx::PgPool, first: i64, last: i64) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator
        .iter()
        .filter(|m| (first..=last).contains(&m.version))
    {
        sqlx::raw_sql(&migration.sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
}

/// Migration 0043 over a database at 0042 with recorded changes: every
/// existing change is numbered in the order the roles list read it (the
/// instant, and within one instant the lowest id shown as the last), so
/// the list shows the same last change; a change written afterwards, even
/// at an old instant, is the new last one.
#[sqlx::test(migrations = false)]
async fn migration_0043_numbers_the_existing_changes_in_their_shown_order(pool: sqlx::PgPool) {
    migrate(&pool, 1, 42).await;
    let mut admins = Vec::new();
    for email in ["uno@0043.test", "dos@0043.test", "tres@0043.test"] {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO users (tenant_id, email, password_hash, role) \
             VALUES ($1, $2, 'x', 'admin') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .fetch_one(&pool)
        .await
        .unwrap();
        admins.push(id);
    }
    let (uno, dos, tres) = (admins[0], admins[1], admins[2]);
    // Stored in an order unlike the list's: `(id, day at 10:00, author,
    // role, action, permission, member)`.
    let rows = [
        (
            "b1",
            "02",
            tres,
            "leader",
            "grant",
            Some("turnos.publicar"),
            None,
        ),
        ("b4", "03", uno, "admin", "add", None, Some(dos)),
        (
            "b3",
            "01",
            uno,
            "leader",
            "grant",
            Some("turnos.asignar"),
            None,
        ),
        (
            "b2",
            "02",
            dos,
            "leader",
            "revoke",
            Some("turnos.publicar"),
            None,
        ),
    ];
    for (id, day, by, role, action, permission, member) in rows {
        sqlx::query(
            "INSERT INTO role_changes \
                 (id, tenant_id, changed_by, changed_at, role, action, permission, member_id) \
             VALUES (('00000000-0000-0000-0000-0000000000' || $1)::uuid, $2, $3, \
                     ('2026-12-' || $4 || ' 10:00+00')::timestamptz, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(DEMO_ORG_ID)
        .bind(by)
        .bind(day)
        .bind(role)
        .bind(action)
        .bind(permission)
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
    }

    migrate(&pool, 43, 43).await;
    let numbered: Vec<(String, i64)> =
        sqlx::query_as("SELECT right(id::text, 2), seq FROM role_changes ORDER BY seq")
            .fetch_all(&pool)
            .await
            .unwrap();
    let numbered: Vec<(&str, i64)> = numbered.iter().map(|(id, n)| (id.as_str(), *n)).collect();
    assert_eq!(numbered, [("b3", 1), ("b2", 2), ("b1", 3), ("b4", 4)]);

    let actor = AuthUser {
        id: uno,
        tenant_id: DEMO_ORG_ID,
        email: "uno@0043.test".into(),
        role: Role::Admin,
        employee_id: None,
        employee_full_name: None,
    };
    let last = |overview: Vec<roles::RoleSummary>| -> Vec<Option<(NaiveDate, String)>> {
        overview
            .into_iter()
            .map(|row| row.last.map(|last| (last.on, last.by)))
            .collect()
    };
    let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
    assert_eq!(
        last(screen::overview(&pool, &actor).await.unwrap()),
        vec![
            Some((day("2026-12-03"), "uno@0043.test".into())),
            Some((day("2026-12-02"), "tres@0043.test".into())),
            None,
        ],
        "the list shows the last change it showed before"
    );

    // A change written now, at an old instant, is the new last one.
    let next: i64 = sqlx::query_scalar(
        "INSERT INTO role_changes (tenant_id, changed_by, changed_at, role, action, permission) \
         VALUES ($1, $2, '2026-01-01 10:00+00', 'leader', 'revoke', 'turnos.asignar') \
         RETURNING seq",
    )
    .bind(DEMO_ORG_ID)
    .bind(dos)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(next, 5);
    assert_eq!(
        last(screen::overview(&pool, &actor).await.unwrap())[1],
        Some((day("2026-01-01"), "dos@0043.test".into()))
    );
    // `seq` is the database's to give, required and unique.
    let column: (String, String, String) = sqlx::query_as(
        "SELECT is_nullable, is_identity, identity_generation \
         FROM information_schema.columns \
         WHERE table_name = 'role_changes' AND column_name = 'seq'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(column, ("NO".into(), "YES".into(), "ALWAYS".into()));
    let unique: bool = sqlx::query_scalar(
        "SELECT indisunique FROM pg_index WHERE indexrelid = 'role_changes_seq'::regclass",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(unique);
}

/// Migration 0045 over a database at 0044 (T2 of `odd/tasks/personas.md`):
/// Colaborador of every existing company gets `usuarios.ver_directorio`,
/// also where RR.HH. already changed Colaborador's grants, and nothing else
/// of anybody's grants changes; a company created afterwards starts with
/// it among the defaults, and no change is recorded.
#[sqlx::test(migrations = false)]
async fn migration_0045_grants_the_directory_to_every_companys_collaborator(pool: sqlx::PgPool) {
    migrate(&pool, 1, 44).await;
    let edited = company(&pool, "editada").await;
    // RR.HH. of `edited` took the organigrama from Colaborador and gave
    // Líder nothing more: their grants stay as they are.
    sqlx::query(
        "DELETE FROM role_permissions \
         WHERE tenant_id = $1 AND role = 'collaborator' AND permission = 'organigrama.ver'",
    )
    .bind(edited)
    .execute(&pool)
    .await
    .unwrap();
    let before_demo = stored(&pool, DEMO_ORG_ID).await;
    let before_edited = stored(&pool, edited).await;
    assert!(!before_demo.contains(&"collaborator:usuarios.ver_directorio".to_owned()));

    migrate(&pool, 45, 45).await;
    let added = |before: &[String]| {
        let mut after = before.to_vec();
        after.push("collaborator:usuarios.ver_directorio".to_owned());
        after.sort();
        after
    };
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, added(&before_demo));
    assert_eq!(stored(&pool, edited).await, added(&before_edited));
    assert!(!stored(&pool, edited)
        .await
        .contains(&"collaborator:organigrama.ver".to_owned()));
    // The defaults are the catalogue's again, for a company created now.
    let later = company(&pool, "posterior").await;
    assert_eq!(stored(&pool, later).await, catalogue_defaults());
    let recorded: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM role_changes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(recorded, 0, "the backfill records no change");
}

// ---------------------------------------------------------------------------
// The resolver
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn roles_accumulate_and_are_read_from_data(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    use SystemRole::{Admin, Collaborator, Leader};
    for (situation, roles) in [
        (Situation::Admin, vec![Admin, Collaborator]),
        (Situation::Leader, vec![Leader, Collaborator]),
        (Situation::StoredLeaderWithoutReports, vec![Collaborator]),
        (Situation::EmployeeWithReports, vec![Leader, Collaborator]),
        (Situation::Plain, vec![Collaborator]),
        (Situation::OtherAdmin, vec![Admin, Collaborator]),
        (Situation::OtherLeader, vec![Leader, Collaborator]),
    ] {
        let grants = resolve(&pool, &w.get(situation).user).await.unwrap();
        assert_eq!(grants.roles(), roles, "{situation:?}");
    }
    // Only inactive reports: not a leader.
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(w.r3)
        .execute(&pool)
        .await
        .unwrap();
    let boss = resolve(&pool, &w.get(Situation::EmployeeWithReports).user)
        .await
        .unwrap();
    assert_eq!(boss.roles(), vec![Collaborator]);
    // Without a legajo: an admin is only Administrador, anyone else has no
    // role and keeps only Colaborador's general reads (S18).
    let (admin, _) = account(&pool, w.a, "sin-legajo@a.dev", "admin", None).await;
    let (leader, _) = account(&pool, w.a, "nadie@a.dev", "leader", None).await;
    assert_eq!(resolve(&pool, &admin).await.unwrap().roles(), vec![Admin]);
    let nobody = resolve(&pool, &leader).await.unwrap();
    assert_eq!(nobody.roles(), Vec::<SystemRole>::new());
    for p in Permission::all() {
        let general = p.default_for(Collaborator) && p.info().general;
        assert_eq!(nobody.holds(p), general, "{}", p.info().label);
    }
    let admin = resolve(&pool, &admin).await.unwrap();
    assert!(Permission::all().all(|p| admin.holds(p)));
}

#[sqlx::test]
async fn the_reports_are_the_schedules_team(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    for situation in Situation::ALL {
        let user = &w.get(situation).user;
        let grants = resolve(&pool, user).await.unwrap();
        let team: BTreeSet<Uuid> = match user.employee_id {
            Some(me) => people(&pool, user.tenant_id, View::Team(me))
                .await
                .unwrap()
                .into_iter()
                .map(|person| person.id)
                .collect(),
            None => BTreeSet::new(),
        };
        assert_eq!(grants.reports(), &team, "{situation:?}");
    }
    let leader = resolve(&pool, &w.get(Situation::Leader).user)
        .await
        .unwrap();
    assert_eq!(
        leader.reports(),
        &BTreeSet::from([w.r1, w.r1x]),
        "inactive included"
    );
}

#[sqlx::test]
async fn can_follows_the_scope_rule(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = resolve(&pool, &w.get(Situation::Admin).user).await.unwrap();
    let leader = resolve(&pool, &w.get(Situation::Leader).user)
        .await
        .unwrap();
    let plain = resolve(&pool, &w.get(Situation::Plain).user).await.unwrap();
    let team = Permission::ScheduleAssign;
    let own = Permission::Clock;
    let read = Permission::RecognitionsView;
    let console = Permission::SettingsGeneral;

    // Administrador: every permission, over the whole company.
    for p in Permission::all() {
        assert!(admin.can(p, Target::Company), "{}", p.key());
        assert!(admin.can(p, Target::Own));
        assert!(admin.can(p, Target::People(&[w.r1, w.r3, w.admin_legajo])));
        assert!(
            !admin.can(p, Target::People(&[])),
            "an empty set is refused"
        );
    }
    // Líder: direct reports only (inactive ones included), never oneself;
    // a set with one person out of reach is refused whole.
    assert!(leader.can(team, Target::People(&[w.r1])));
    assert!(leader.can(team, Target::People(&[w.r1, w.r1x])));
    assert!(!leader.can(team, Target::People(&[w.lead])));
    assert!(!leader.can(team, Target::People(&[w.r1, w.r3])));
    assert!(!leader.can(team, Target::People(&[w.r1, w.lead])));
    assert!(!leader.can(team, Target::Own));
    assert!(!leader.can(team, Target::Company));
    assert!(leader.holds(team));
    // Colaborador: oneself; the company only for a company-wide read.
    assert!(plain.can(own, Target::Own));
    assert!(plain.can(own, Target::People(&[w.r1])));
    assert!(!plain.can(own, Target::People(&[w.r1, w.lead])));
    assert!(!plain.can(own, Target::Company));
    assert!(plain.can(read, Target::Company));
    assert!(!plain.can(team, Target::People(&[w.r1])));
    assert!(!plain.holds(team));
    // The console's permissions are Administrador's alone by default.
    for grants in [&leader, &plain] {
        assert!(!grants.holds(console));
        assert!(!grants.can(console, Target::Company));
    }
    // A leader is a collaborator too.
    assert!(leader.can(own, Target::Own));
    // Lists: the people of the scope.
    assert_eq!(admin.people(team), PeopleScope::Company);
    assert_eq!(leader.people(team), PeopleScope::Team(w.lead));
    assert_eq!(plain.people(team), PeopleScope::Nobody);
    assert_eq!(plain.people(own), PeopleScope::Own(w.r1));
    assert_eq!(plain.people(read), PeopleScope::Company);
}

/// The legajos `scope` lets a list of `tenant` show.
async fn listed(pool: &sqlx::PgPool, tenant: Uuid, scope: PeopleScope) -> BTreeSet<Uuid> {
    let sql = format!(
        "SELECT e.id FROM employees e WHERE e.tenant_id = $1 AND {}",
        scope.condition()
    );
    let mut query = sqlx::query_scalar::<_, Uuid>(&sql).bind(tenant);
    if let Some(legajo) = scope.legajo() {
        query = query.bind(legajo);
    }
    query.fetch_all(pool).await.unwrap().into_iter().collect()
}

#[sqlx::test]
async fn the_scope_fragment_lists_what_the_schedule_lists(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    for situation in Situation::ALL {
        let user = &w.get(situation).user;
        let grants = resolve(&pool, user).await.unwrap();
        // The schedule's own view of this user, read by its own query.
        let view = people(&pool, user.tenant_id, View::reading(&grants))
            .await
            .unwrap();
        let view: BTreeSet<Uuid> = view.into_iter().map(|person| person.id).collect();
        let team = listed(
            &pool,
            user.tenant_id,
            grants.people(Permission::ScheduleTeam),
        )
        .await;
        let own = listed(
            &pool,
            user.tenant_id,
            grants.people(Permission::ScheduleOwn),
        )
        .await;
        match situation {
            // RR.HH.: the company, either way.
            Situation::Admin | Situation::OtherAdmin => {
                assert_eq!(team, view, "{situation:?}");
                assert_eq!(own, view, "{situation:?}");
            }
            // A leader's team and, (c), their own row.
            Situation::Leader | Situation::OtherLeader => {
                let me = user.employee_id.unwrap();
                assert_eq!(own, BTreeSet::from([me]));
                assert_eq!(team.union(&own).copied().collect::<BTreeSet<_>>(), view);
            }
            // (a): no team any more, their own row instead.
            Situation::StoredLeaderWithoutReports => {
                assert_eq!(view, BTreeSet::from([w.lone]));
                assert_eq!(team, BTreeSet::new());
                assert_eq!(own, view);
            }
            // (b): their team, newly, beside their own row.
            Situation::EmployeeWithReports => {
                assert_eq!(view, BTreeSet::from([w.boss, w.r3]));
                assert_eq!(team, BTreeSet::from([w.r3]));
                assert_eq!(own, BTreeSet::from([w.boss]));
            }
            Situation::Plain => {
                assert_eq!(team, BTreeSet::new());
                assert_eq!(own, view);
            }
        }
    }
}

/// Every answer of `grants` over the world: each permission, held, over
/// the company, oneself and each single legajo.
fn answers(grants: &Grants, w: &World) -> Vec<(Permission, String, bool)> {
    let mut out = Vec::new();
    for p in Permission::all() {
        out.push((p, "holds".into(), grants.holds(p)));
        out.push((p, "company".into(), grants.can(p, Target::Company)));
        out.push((p, "own".into(), grants.can(p, Target::Own)));
        for id in [w.admin_legajo, w.lead, w.r1, w.r1x, w.lone, w.boss, w.r3] {
            out.push((p, id.to_string(), grants.can(p, Target::People(&[id]))));
        }
    }
    out
}

#[sqlx::test]
async fn revoking_a_default_flips_exactly_that_permission(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = &w.get(Situation::Admin).user;
    for (role, situation) in [
        (SystemRole::Leader, Situation::Leader),
        (SystemRole::Collaborator, Situation::Plain),
    ] {
        let user = &w.get(situation).user;
        let before = resolve(&pool, user).await.unwrap();
        let defaults: Vec<Permission> = Permission::all().filter(|p| p.default_for(role)).collect();
        // The locked one is never revoked (`a_revoked_collaborator_...`).
        for revoked in defaults.iter().filter(|p| p.info().locked.is_none()) {
            let keys: Vec<String> = defaults
                .iter()
                .filter(|p| *p != revoked)
                .map(|p| p.key().to_owned())
                .collect();
            screen::save(&pool, admin, role, &keys).await.unwrap();
            let after = resolve(&pool, user).await.unwrap();
            let flipped: BTreeSet<Permission> = answers(&before, &w)
                .into_iter()
                .zip(answers(&after, &w))
                .filter(|(was, is)| was != is)
                .map(|(was, _)| was.0)
                .collect();
            // Exporting requires seeing: `control_horario.exportar` goes
            // with `control_horario.ver_equipo`.
            let mut expected = BTreeSet::from([*revoked]);
            if *revoked == Permission::TimeControlTeam {
                expected.insert(Permission::TimeControlExport);
            }
            assert_eq!(flipped, expected, "{}", revoked.key());
            assert!(!after.holds(*revoked));
            // Granting it back restores everything.
            let all: Vec<String> = defaults.iter().map(|p| p.key().to_owned()).collect();
            screen::save(&pool, admin, role, &all).await.unwrap();
            assert_eq!(resolve(&pool, user).await.unwrap(), before);
        }
    }
}

#[sqlx::test]
async fn unknown_and_unholdable_rows_are_ignored(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let plain = &w.get(Situation::Plain).user;
    let leader = &w.get(Situation::Leader).user;
    let before = (
        resolve(&pool, plain).await.unwrap(),
        resolve(&pool, leader).await.unwrap(),
    );
    sqlx::query(
        "INSERT INTO role_permissions (tenant_id, role, permission) VALUES \
         ($1, 'collaborator', 'modulo.que_ya_no_existe'), \
         ($1, 'collaborator', 'vacaciones.decidir'), \
         ($1, 'leader', 'ajustes.generales'), \
         ($1, 'leader', 'reloj.fichar')",
    )
    .bind(w.a)
    .execute(&pool)
    .await
    .unwrap();
    let after = (
        resolve(&pool, plain).await.unwrap(),
        resolve(&pool, leader).await.unwrap(),
    );
    assert_eq!(after, before);
    // Signing in still works with such rows.
    let token = &w.get(Situation::Plain).token;
    assert!(crate::auth::ssr::session_user_by_token(&pool, token)
        .await
        .unwrap()
        .is_some());
}

#[sqlx::test]
async fn grants_and_reach_stay_within_the_company(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = &w.get(Situation::Admin).user;
    let b_admin = &w.get(Situation::OtherAdmin).user;
    let b_leader = &w.get(Situation::OtherLeader).user;
    let before = resolve(&pool, b_leader).await.unwrap();
    // Company A revokes everything: B's people keep theirs.
    screen::save(&pool, admin, SystemRole::Leader, &[])
        .await
        .unwrap();
    // (all but what Colaborador always holds)
    let floor: Vec<String> = Permission::all()
        .filter(|p| p.info().locked.is_some())
        .map(|p| p.info().key.to_owned())
        .collect();
    screen::save(&pool, admin, SystemRole::Collaborator, &floor)
        .await
        .unwrap();
    assert_eq!(resolve(&pool, b_leader).await.unwrap(), before);
    assert!(before.holds(Permission::ScheduleAssign));
    assert!(!resolve(&pool, &w.get(Situation::Leader).user)
        .await
        .unwrap()
        .holds(Permission::ScheduleAssign));
    // B's leader reaches B's report, never A's people.
    assert_eq!(before.reports(), &BTreeSet::from([w.b_report]));
    let mut conn = pool.acquire().await.unwrap();
    assert!(reaches(
        &mut conn,
        &before,
        Permission::ScheduleAssign,
        &[w.b_report]
    )
    .await
    .unwrap());
    for ids in [vec![w.r1], vec![w.b_report, w.r1]] {
        assert!(
            !reaches(&mut conn, &before, Permission::ScheduleAssign, &ids)
                .await
                .unwrap()
        );
    }
    // B's admin reaches B's company only: an id of A is refused whole.
    let b_admin = resolve(&pool, b_admin).await.unwrap();
    assert!(reaches(
        &mut conn,
        &b_admin,
        Permission::ScheduleAssign,
        &[w.b_report]
    )
    .await
    .unwrap());
    for ids in [vec![w.r1], vec![w.b_report, w.r1]] {
        assert!(
            !reaches(&mut conn, &b_admin, Permission::ScheduleAssign, &ids)
                .await
                .unwrap()
        );
    }
    // A list of B's admin is B's legajos.
    let listed = listed(&pool, w.b, b_admin.people(Permission::UsersView)).await;
    assert_eq!(
        listed,
        BTreeSet::from([w.b_admin_legajo, w.b_lead, w.b_report])
    );
}

// ---------------------------------------------------------------------------
// The server functions of the roles screen
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn only_an_admin_uses_the_roles_screen(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let before = snapshot(&pool, w.a).await;
    for situation in [
        Situation::Leader,
        Situation::StoredLeaderWithoutReports,
        Situation::EmployeeWithReports,
        Situation::Plain,
    ] {
        let token = &w.get(situation).token;
        let leader = SystemRole::Leader;
        let some = w.get(Situation::Admin).user.id;
        assert_eq!(
            refusal(in_session(&pool, token, || roles::role_permissions(leader)).await),
            DENIED
        );
        assert_eq!(
            refusal(
                in_session(&pool, token, || roles::save_role_permissions(
                    leader,
                    vec![]
                ))
                .await
            ),
            DENIED
        );
        assert_eq!(
            refusal(in_session(&pool, token, roles::role_members).await),
            DENIED
        );
        let me = w.get(situation).user.id;
        assert_eq!(
            refusal(in_session(&pool, token, || roles::add_administrator(me)).await),
            DENIED
        );
        assert_eq!(
            refusal(in_session(&pool, token, || roles::remove_administrator(some)).await),
            DENIED
        );
    }
    assert_eq!(
        snapshot(&pool, w.a).await,
        before,
        "a refusal writes nothing"
    );
}

#[sqlx::test]
async fn each_role_reads_with_the_catalogue(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let token = &w.get(Situation::Admin).token;
    let admin = in_session(&pool, token, || roles::role_permissions(SystemRole::Admin))
        .await
        .unwrap();
    assert!(!admin.editable);
    assert_eq!(admin.lines.len(), CATALOGUE.len());
    assert!(admin.lines.iter().all(|line| line.granted));
    for role in [SystemRole::Leader, SystemRole::Collaborator] {
        let read = in_session(&pool, token, || roles::role_permissions(role))
            .await
            .unwrap();
        assert!(read.editable);
        let expected: Vec<PermissionLine> = Permission::all()
            .filter(|p| p.may_be_held_by(role))
            .map(|permission| PermissionLine {
                permission,
                granted: permission.default_for(role),
            })
            .collect();
        assert_eq!(read.lines, expected, "{role:?}");
    }
}

#[sqlx::test]
async fn a_refused_save_writes_nothing(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let token = &w.get(Situation::Admin).token;
    let before = snapshot(&pool, w.a).await;
    let defaults = |role: SystemRole| -> Vec<String> {
        Permission::all()
            .filter(|p| p.default_for(role))
            .map(|p| p.key().to_owned())
            .collect()
    };
    let save = |role: SystemRole, keys: Vec<String>| {
        in_session(&pool, token, move || {
            roles::save_role_permissions(role, keys)
        })
    };
    assert_eq!(refusal(save(SystemRole::Admin, vec![]).await), ADMIN_FIXED);
    let mut unknown = defaults(SystemRole::Leader);
    unknown.push("vacaciones.inventado".into());
    assert_eq!(
        refusal(save(SystemRole::Leader, unknown).await),
        "No existe el permiso «vacaciones.inventado»."
    );
    let mut wrong = defaults(SystemRole::Collaborator);
    wrong.push("control_horario.decidir_correcciones".into());
    assert_eq!(
        refusal(save(SystemRole::Collaborator, wrong).await),
        "Colaborador no puede tener el permiso «Decidir pedidos de corrección»."
    );
    let mut console = defaults(SystemRole::Leader);
    console.push("ajustes.generales".into());
    assert_eq!(
        refusal(save(SystemRole::Leader, console).await),
        "Líder no puede tener el permiso «Editar los ajustes de la empresa»."
    );
    assert_eq!(snapshot(&pool, w.a).await, before);
}

#[sqlx::test]
async fn a_save_records_who_changed_what(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = &w.get(Situation::Admin);
    let mut keys: Vec<String> = Permission::all()
        .filter(|p| p.default_for(SystemRole::Leader) && *p != Permission::SchedulePublish)
        .map(|p| p.key().to_owned())
        .collect();
    keys.push(" vacaciones.cargar_excepcion ".into());
    keys.push("vacaciones.cargar_excepcion".into());
    let saved = in_session(&pool, &admin.token, || {
        roles::save_role_permissions(SystemRole::Leader, keys.clone())
    })
    .await
    .unwrap();
    let granted: BTreeSet<Permission> = saved
        .lines
        .iter()
        .filter(|line| line.granted)
        .map(|line| line.permission)
        .collect();
    assert!(granted.contains(&Permission::LeaveException));
    assert!(!granted.contains(&Permission::SchedulePublish));
    // One save records its revocations, then its grants.
    assert_eq!(
        changes(&pool, w.a).await,
        vec![
            (
                admin.user.id,
                "leader".into(),
                "revoke".into(),
                Some("turnos.publicar".into()),
                None
            ),
            (
                admin.user.id,
                "leader".into(),
                "grant".into(),
                Some("vacaciones.cargar_excepcion".into()),
                None
            ),
        ]
    );
    // The leader now holds exactly that.
    let leader = resolve(&pool, &w.get(Situation::Leader).user)
        .await
        .unwrap();
    assert!(leader.holds(Permission::LeaveException));
    assert!(!leader.holds(Permission::SchedulePublish));
    // Saving the same set again changes and records nothing.
    let before = snapshot(&pool, w.a).await;
    in_session(&pool, &admin.token, || {
        roles::save_role_permissions(SystemRole::Leader, keys.clone())
    })
    .await
    .unwrap();
    assert_eq!(snapshot(&pool, w.a).await, before);
    // Another company's grants are untouched.
    assert_eq!(stored(&pool, w.b).await, catalogue_defaults());
}

#[sqlx::test]
async fn the_members_of_each_role(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let token = &w.get(Situation::Admin).token;
    // An admin without a legajo is listed by email.
    account(&pool, w.a, "zeta@a.dev", "admin", None).await;
    let members = in_session(&pool, token, roles::role_members).await.unwrap();
    let admins: Vec<(String, String)> = members
        .admins
        .iter()
        .map(|m| (m.name.clone(), m.email.clone()))
        .collect();
    assert_eq!(
        admins,
        vec![
            ("paula@a.dev Prueba".into(), "paula@a.dev".into()),
            ("zeta@a.dev".into(), "zeta@a.dev".into()),
        ]
    );
    // Líder: the leader and the employee with reports (not the stored
    // leader without any). Colaborador: the five accounts with a legajo.
    assert_eq!((members.leaders, members.collaborators), (2, 5));
}

#[sqlx::test]
async fn adding_and_removing_an_administrator(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = w.get(Situation::Admin).clone();
    let plain = w.get(Situation::Plain).user.clone();
    let boss = w.get(Situation::EmployeeWithReports).user.clone();
    let add = |user: Uuid| in_session(&pool, &admin.token, move || roles::add_administrator(user));
    let remove = |user: Uuid| {
        in_session(&pool, &admin.token, move || {
            roles::remove_administrator(user)
        })
    };

    add(plain.id).await.unwrap();
    add(plain.id).await.unwrap();
    assert_eq!(stored_role(&pool, plain.id).await, "admin");
    add(boss.id).await.unwrap();
    // Removing it leaves 'leader' to whoever leads, 'employee' otherwise.
    remove(plain.id).await.unwrap();
    remove(boss.id).await.unwrap();
    remove(boss.id).await.unwrap();
    assert_eq!(stored_role(&pool, plain.id).await, "employee");
    assert_eq!(stored_role(&pool, boss.id).await, "leader");
    let actor = admin.user.id;
    assert_eq!(
        changes(&pool, w.a).await,
        vec![
            (actor, "admin".into(), "add".into(), None, Some(plain.id)),
            (actor, "admin".into(), "add".into(), None, Some(boss.id)),
            (actor, "admin".into(), "remove".into(), None, Some(plain.id)),
            (actor, "admin".into(), "remove".into(), None, Some(boss.id)),
        ],
        "one record per change, none for a change that changes nothing"
    );

    let before = snapshot(&pool, w.a).await;
    // Never oneself.
    assert_eq!(refusal(remove(actor).await), OWN_ADMIN);
    // Another company's account is not one of this company's.
    let other = w.get(Situation::OtherLeader).user.id;
    assert_eq!(refusal(add(other).await), USER_NOT_FOUND);
    assert_eq!(refusal(remove(other).await), USER_NOT_FOUND);
    assert_eq!(snapshot(&pool, w.a).await, before);
    assert_eq!(stored_role(&pool, other).await, "leader");
}

#[sqlx::test]
async fn the_last_administrator_able_to_sign_in_stays(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let paula = w.get(Situation::Admin).clone();
    // A second admin whose legajo is inactive cannot sign in: removing
    // Paula would leave nobody.
    let gone = legajo(&pool, w.a, "gone@a.dev", None, None, "active").await;
    let (gone_user, gone_token) = account(&pool, w.a, "gone@a.dev", "admin", Some(gone)).await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let before = snapshot(&pool, w.a).await;
    // Gone's session no longer resolves; even acting with the user loaded
    // before, the rule holds.
    assert!(crate::auth::ssr::session_user_by_token(&pool, &gone_token)
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        refusal(screen::remove_admin(&pool, &gone_user, paula.user.id).await),
        LAST_ADMIN
    );
    assert_eq!(snapshot(&pool, w.a).await, before);
    // Paula removes gone: fine, she remains.
    screen::remove_admin(&pool, &paula.user, gone_user.id)
        .await
        .unwrap();
    assert_eq!(stored_role(&pool, gone_user.id).await, "employee");
}

#[sqlx::test]
async fn two_admins_removing_each_other_leave_one(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let paula = w.get(Situation::Admin).user.clone();
    let plain = w.get(Situation::Plain).user.clone();
    screen::add_admin(&pool, &paula, plain.id).await.unwrap();
    let ana = AuthUser {
        role: Role::Admin,
        ..plain
    };
    let (first, second) = tokio::join!(
        screen::remove_admin(&pool, &paula, ana.id),
        screen::remove_admin(&pool, &ana, paula.id),
    );
    assert!(
        first.is_ok() != second.is_ok(),
        "exactly one lands: {first:?} {second:?}"
    );
    let admins: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE tenant_id = $1 AND role = 'admin'")
            .bind(w.a)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(admins, 1);
    let refused = if first.is_err() { first } else { second };
    assert_eq!(
        refusal(refused),
        DENIED,
        "the one already removed acts no more"
    );
}

/// Whether `task` is still running after a while.
async fn still_waiting<T>(task: &tokio::task::JoinHandle<T>) -> bool {
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    !task.is_finished()
}

#[sqlx::test]
async fn removing_an_admin_waits_for_a_deactivation_in_progress(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let paula = w.get(Situation::Admin).user.clone();
    let plain = w.get(Situation::Plain).user.clone();
    screen::add_admin(&pool, &paula, plain.id).await.unwrap();
    let ana = AuthUser {
        role: Role::Admin,
        ..plain
    };
    // Paula deactivates Ana's legajo (connection 1: the deactivation's lock
    // and its write, not committed yet) while Ana removes Paula
    // (connection 2).
    let mut deactivation = pool.begin().await.unwrap();
    crate::employees::ssr::lock_deactivations(&mut deactivation, w.a)
        .await
        .unwrap();
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(w.r1)
        .execute(&mut *deactivation)
        .await
        .unwrap();
    let removal = {
        let pool = pool.clone();
        let ana = ana.clone();
        tokio::spawn(async move { screen::remove_admin(&pool, &ana, paula.id).await })
    };
    assert!(
        still_waiting(&removal).await,
        "the removal waits for the lock"
    );
    deactivation.commit().await.unwrap();
    // Ana can no longer sign in: Paula is the last one and stays.
    assert_eq!(refusal(removal.await.unwrap()), LAST_ADMIN);
    assert_eq!(stored_role(&pool, paula.id).await, "admin");
}

#[sqlx::test]
async fn a_deactivation_waits_for_a_removal_in_progress(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let paula = w.get(Situation::Admin).user.clone();
    let plain = w.get(Situation::Plain).user.clone();
    screen::add_admin(&pool, &paula, plain.id).await.unwrap();
    // Ana removes Paula (connection 1: the lock the removal takes and its
    // write, not committed yet) while Paula deactivates Ana's legajo
    // (connection 2, the real deactivation).
    let mut removal = pool.begin().await.unwrap();
    crate::employees::ssr::lock_deactivations(&mut removal, w.a)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET role = 'employee' WHERE id = $1")
        .bind(paula.id)
        .execute(&mut *removal)
        .await
        .unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
    let deactivation = {
        let pool = pool.clone();
        let paula = paula.clone();
        let r1 = w.r1;
        tokio::spawn(
            async move { crate::employees::ssr::deactivate(&pool, &paula, r1, today).await },
        )
    };
    assert!(still_waiting(&deactivation).await, "the deactivation waits");
    removal.commit().await.unwrap();
    // Ana is the last admin able to sign in: her legajo stays active.
    let refused = refusal(deactivation.await.unwrap());
    assert!(
        refused.contains("única cuenta de administración"),
        "{refused}"
    );
    let status: String = sqlx::query_scalar("SELECT status FROM employees WHERE id = $1")
        .bind(w.r1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "active");
}

/// Líder needs the legajo the account signs in with: an account resolved
/// without one (no legajo, or one the session lookup does not give it) is
/// never Líder, even when its stored legajo leads; with it, it is.
#[sqlx::test]
async fn the_resolver_never_makes_a_leader_without_a_legajo(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let leader = w.get(Situation::Leader).user.clone();
    assert_eq!(leader.employee_id, Some(w.lead));
    let with = resolve(&pool, &leader).await.unwrap();
    assert!(with.has_role(SystemRole::Leader));
    assert!(with.roles().contains(&SystemRole::Leader));
    let without = AuthUser {
        employee_id: None,
        ..leader
    };
    let without = resolve(&pool, &without).await.unwrap();
    assert!(!without.has_role(SystemRole::Leader));
    assert_eq!(without.roles(), Vec::<SystemRole>::new());
}

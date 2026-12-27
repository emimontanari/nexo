//! The segmentation on the database (T3 of `odd/tasks/segmentacion.md`):
//! its server functions as the signed-in account runs them, guards
//! included, in a world with two companies. Every refusal writes nothing
//! ([`refused`]).

use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::*;
use crate::employees::ssr::EMPLOYEE_NOT_FOUND;
use crate::permissions::roles::DENIED;
use crate::permissions::ssr::resolve;
use crate::permissions::tests::{account, in_session, legajo, refusal, Situation, Someone, World};
use crate::settings::catalog::{self, Kind, NAME_TOO_LONG};

/// The world and its database.
struct Fixture {
    pool: sqlx::PgPool,
    w: World,
}

/// Runs a server function as `$who` (a [`Situation`]) of the fixture.
macro_rules! as_user {
    ($f:ident, $who:ident, $call:expr) => {
        in_session(&$f.pool, &$f.w.get(Situation::$who).token, || $call).await
    };
}

/// Asserts that `$call` as `$who` is refused with `$message` and writes
/// nothing.
macro_rules! refused {
    ($f:ident, $who:ident, $call:expr, $message:expr) => {{
        let before = $f.stored().await;
        assert_eq!(
            refusal(as_user!($f, $who, $call)),
            $message,
            stringify!($call)
        );
        assert_eq!($f.stored().await, before, stringify!($call));
    }};
}

impl Fixture {
    async fn new(pool: &sqlx::PgPool) -> Self {
        Self {
            pool: pool.clone(),
            w: World::build(pool).await,
        }
    }

    fn admin(&self) -> &Someone {
        self.w.get(Situation::Admin)
    }

    async fn axis(&self, name: &str, visibility: Visibility) -> AxisKey {
        let f = self;
        let axis = as_user!(f, Admin, create_axis(name.to_owned(), visibility)).unwrap();
        axis.key
    }

    async fn value(&self, axis: AxisKey, name: &str) -> ValueKey {
        let f = self;
        let value = as_user!(f, Admin, create_value(axis, name.to_owned())).unwrap();
        value.key
    }

    async fn assign(&self, value: ValueKey, person: Uuid) {
        let f = self;
        let AxisKey::Custom(axis) = value.axis else {
            panic!("a value of the system");
        };
        let expected: Option<Uuid> = sqlx::query_scalar(
            "SELECT value_id FROM employee_segments WHERE employee_id = $1 AND axis_id = $2",
        )
        .bind(person)
        .bind(axis)
        .fetch_optional(&self.pool)
        .await
        .unwrap();
        let answer = as_user!(f, Admin, assign_person(value, person, expected)).unwrap();
        assert_eq!(answer, Assignment::Done);
    }

    async fn axes(&self) -> Vec<Axis> {
        let f = self;
        as_user!(f, Admin, list_axes()).unwrap()
    }

    async fn found(&self, wanted: AxisKey) -> Axis {
        let axes = self.axes().await;
        axes.into_iter().find(|axis| axis.key == wanted).unwrap()
    }

    /// Everything stored of the segmentation of both companies, and every
    /// legajo.
    async fn stored(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT to_jsonb(a)::text FROM segment_axes a \
             UNION ALL SELECT to_jsonb(v)::text FROM segment_values v \
             UNION ALL SELECT to_jsonb(s)::text FROM employee_segments s \
             UNION ALL SELECT to_jsonb(e)::text FROM employees e ORDER BY 1",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// The names of the values person `id` has.
    async fn values_of(&self, id: Uuid) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT v.name FROM employee_segments s JOIN segment_values v ON v.id = s.value_id \
             WHERE s.employee_id = $1 ORDER BY v.name",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

/// Used by `people` persons and no publication.
fn held(people: u64) -> ValueUse {
    ValueUse { people, posts: 0 }
}

fn names(axis: &Axis) -> Vec<(&str, bool)> {
    let values = axis.values.iter();
    values.map(|v| (v.name.as_str(), v.archived)).collect()
}

/// `(name, people_total, people_active)` of every value of `axis`.
fn counts(axis: &Axis) -> Vec<(&str, u64, u64)> {
    axis.values
        .iter()
        .map(|v| (v.name.as_str(), v.people_total, v.people_active))
        .collect()
}

// ---------------------------------------------------------------------------
// Who sees
// ---------------------------------------------------------------------------

#[test]
fn may_see_is_the_whole_matrix() {
    use Viewer::{Admin, Colleague, Oneself};
    use Visibility::{AdminsOnly, Everyone, SelfAndAdmins};
    for (visibility, admin, oneself, colleague) in [
        (Everyone, true, true, true),
        (SelfAndAdmins, true, true, false),
        (AdminsOnly, true, false, false),
    ] {
        assert_eq!(may_see(visibility, Admin), admin, "{visibility:?}");
        assert_eq!(may_see(visibility, Oneself), oneself, "{visibility:?}");
        assert_eq!(may_see(visibility, Colleague), colleague, "{visibility:?}");
        assert_eq!(Visibility::parse(visibility.slug()), Some(visibility));
    }
    assert_eq!(Visibility::parse("otra"), None);
}

/// What `who` reads of `person`: the axis and the value, by name.
async fn seen(f: &Fixture, who: &Someone, person: Uuid) -> Option<Vec<(String, String)>> {
    let grants = resolve(&f.pool, &who.user).await.unwrap();
    let mut conn = f.pool.acquire().await.unwrap();
    let segments = ssr::person_segments(&mut conn, &who.user, &grants, person)
        .await
        .unwrap()?;
    Some(
        segments
            .into_iter()
            .map(|segment| (segment.axis, segment.value_name))
            .collect(),
    )
}

fn pairs(pairs: &[(&str, &str)]) -> Option<Vec<(String, String)>> {
    let pairs = pairs.iter();
    Some(
        pairs
            .map(|(axis, value)| ((*axis).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

#[sqlx::test]
async fn a_person_shows_each_viewer_only_what_they_may_see(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let ana = f.w.r1;
    let mut given = Vec::new();
    for (name, visibility, value) in [
        ("Convenio", Visibility::Everyone, "Comercio"),
        ("Proyecto", Visibility::SelfAndAdmins, "Stock"),
        ("Centro de costos", Visibility::AdminsOnly, "Logística"),
    ] {
        let axis = f.axis(name, visibility).await;
        let value = f.value(axis, value).await;
        f.assign(value, ana).await;
        given.push(value);
    }
    // An axis she has no value of is not there, for anybody.
    f.axis("Turno", Visibility::Everyone).await;
    let all = [
        ("Área", "Ventas"),
        ("Convenio", "Comercio"),
        ("Proyecto", "Stock"),
        ("Centro de costos", "Logística"),
    ];
    let public = &all[..2];
    let own = &all[..3];
    assert_eq!(seen(&f, f.admin(), ana).await, pairs(&all));
    assert_eq!(
        seen(&f, f.w.get(Situation::Plain), ana).await,
        pairs(own),
        "herself"
    );
    // Her leader is a colleague like any other.
    for colleague in [Situation::Leader, Situation::EmployeeWithReports] {
        assert_eq!(seen(&f, f.w.get(colleague), ana).await, pairs(public));
    }
    // An account without a legajo reads the directory too (S18).
    let (user, token) = account(&pool, f.w.a, "sin@a.dev", "employee", None).await;
    let without = Someone { user, token };
    assert_eq!(seen(&f, &without, ana).await, pairs(public));
    // Another company's people are nobody, like an unknown id.
    for (who, person) in [
        (Situation::OtherAdmin, ana),
        (Situation::OtherLeader, ana),
        (Situation::Admin, f.w.b_report),
        (Situation::Admin, Uuid::new_v4()),
        (Situation::Plain, Uuid::new_v4()),
    ] {
        assert_eq!(seen(&f, f.w.get(who), person).await, None, "{who:?}");
    }

    // An archived value still shows where it is held.
    as_user!(f, Admin, archive_value(given[1], true)).unwrap();
    assert_eq!(seen(&f, f.w.get(Situation::Plain), ana).await, pairs(own));

    // A deactivated person is not in the directory: only RR.HH. reads them.
    assert_eq!(
        seen(&f, f.admin(), f.w.r1x).await,
        pairs(&[("Área", "Ventas")])
    );
    assert_eq!(seen(&f, f.w.get(Situation::Leader), f.w.r1x).await, None);

    // Without the directory, nobody but oneself; and Administrador.
    sqlx::query("DELETE FROM role_permissions WHERE permission = 'usuarios.ver_directorio'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(seen(&f, f.w.get(Situation::Leader), ana).await, None);
    assert_eq!(seen(&f, &without, ana).await, None);
    assert_eq!(seen(&f, f.w.get(Situation::Plain), ana).await, pairs(own));
    assert_eq!(seen(&f, f.admin(), ana).await, pairs(&all));
}

// ---------------------------------------------------------------------------
// The read model
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn the_axes_come_in_order_with_both_counts(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    // Names out of alphabetical order: the order is the creation's.
    let turno = f.axis("Turno", Visibility::Everyone).await;
    let convenio = f.axis("Convenio", Visibility::AdminsOnly).await;
    let noche = f.value(turno, "Noche").await;
    let manana = f.value(turno, "Mañana").await;
    f.value(turno, "Tarde").await;
    f.assign(noche, f.w.r1).await;
    f.assign(noche, f.w.r1x).await; // deactivated
    f.assign(manana, f.w.boss).await;
    as_user!(f, Admin, archive_value(noche, true)).unwrap();
    // A position and a sede, each held by an active and a deactivated one.
    sqlx::query(
        "WITH p AS (INSERT INTO positions (tenant_id, name) VALUES ($1, 'Cajero') RETURNING id), \
              l AS (INSERT INTO locations (tenant_id, name) VALUES ($1, 'Rosario'), ($1, 'Vacía') \
                    RETURNING id, name) \
         UPDATE employees SET position_id = (SELECT id FROM p), position = 'Cajero', \
                location_id = (SELECT id FROM l WHERE name = 'Rosario'), location = 'Rosario' \
         WHERE id IN ($2, $3)",
    )
    .bind(f.w.a)
    .bind(f.w.r1)
    .bind(f.w.r1x)
    .execute(&pool)
    .await
    .unwrap();

    let axes = f.axes().await;
    let heads: Vec<(AxisKey, &str, bool, Visibility)> = axes
        .iter()
        .map(|axis| (axis.key, axis.name.as_str(), axis.system, axis.visibility))
        .collect();
    assert_eq!(
        heads,
        [
            (AxisKey::Area, "Área", true, Visibility::Everyone),
            (AxisKey::Position, "Puesto", true, Visibility::Everyone),
            (AxisKey::Location, "Sede", true, Visibility::Everyone),
            (turno, "Turno", false, Visibility::Everyone),
            (convenio, "Convenio", false, Visibility::AdminsOnly),
        ]
    );
    // Ventas: Lucas, Ana, Sole and Inés, who is deactivated.
    assert_eq!(counts(&axes[0]), [("Tecnología", 3, 3), ("Ventas", 4, 3)]);
    assert_eq!(counts(&axes[1]), [("Cajero", 2, 1)]);
    assert_eq!(counts(&axes[2]), [("Rosario", 2, 1), ("Vacía", 0, 0)]);
    // The company's own in their order, the archived one last.
    assert_eq!(
        counts(&axes[3]),
        [("Mañana", 1, 1), ("Tarde", 0, 0), ("Noche", 2, 1)]
    );
    assert_eq!(
        names(&axes[3]),
        [("Mañana", false), ("Tarde", false), ("Noche", true)]
    );
    assert_eq!(counts(&axes[4]), []);
    // The total is what Ajustes shows for the same entry.
    for (axis, kind) in axes.iter().zip(Kind::ALL) {
        let shown = catalog::ssr::list(&pool, &f.admin().user, kind)
            .await
            .unwrap();
        let shown: Vec<(Uuid, &str, u64)> = shown
            .entries
            .iter()
            .map(|entry| (entry.id, entry.name.as_str(), entry.people))
            .collect();
        let read: Vec<(Uuid, &str, u64)> = axis
            .values
            .iter()
            .map(|v| (v.key.id, v.name.as_str(), v.people_total))
            .collect();
        assert_eq!(read, shown, "{kind:?}");
        assert!(axis.values.iter().all(|v| v.key.axis == axis.key));
    }
    // The other company has its own catalogues and none of these.
    let theirs = as_user!(f, OtherAdmin, list_axes()).unwrap();
    assert_eq!(theirs.len(), 3);
    assert_eq!(counts(&theirs[0]), [("Oficina", 0, 0), ("Planta", 2, 2)]);
}

// ---------------------------------------------------------------------------
// Axes and values
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn an_axis_is_created_renamed_and_deleted(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let all = Visibility::Everyone;
    let created = as_user!(
        f,
        Admin,
        create_axis("  Centro  de costos ".into(), Visibility::AdminsOnly)
    )
    .unwrap();
    assert_eq!(created.name, "Centro de costos");
    assert_eq!(created.visibility, Visibility::AdminsOnly);
    assert!(!created.system && created.values.is_empty());
    let centro = created.key;
    let proyecto = f.axis("Proyecto", all).await;

    let long = "x".repeat(61);
    for (name, message) in [
        ("  ", AXIS_NAME_REQUIRED.to_owned()),
        (long.as_str(), NAME_TOO_LONG.to_owned()),
        (" PROYECTO ", axis_taken("Proyecto")),
        ("área", axis_taken("Área")),
        ("PUESTO", axis_taken("Puesto")),
        (" Sede", axis_taken("Sede")),
    ] {
        refused!(f, Admin, create_axis(name.into(), all), message);
        refused!(f, Admin, update_axis(centro, name.into(), all), message);
    }
    // Its own name in another case is no clash; the visibility goes along.
    let renamed = as_user!(
        f,
        Admin,
        update_axis(centro, "CENTRO de costos".into(), Visibility::SelfAndAdmins)
    )
    .unwrap();
    assert_eq!(renamed.name, "CENTRO de costos");
    assert_eq!(renamed.visibility, Visibility::SelfAndAdmins);
    assert_eq!(f.found(centro).await, renamed);

    // Another company's axis, or none: the same answer.
    refused!(
        f,
        OtherAdmin,
        update_axis(centro, "X".into(), all),
        AXIS_NOT_FOUND
    );
    refused!(f, OtherAdmin, delete_axis(centro), AXIS_NOT_FOUND);
    refused!(
        f,
        OtherAdmin,
        create_value(centro, "X".into()),
        AXIS_NOT_FOUND
    );
    let unknown = AxisKey::Custom(Uuid::new_v4());
    refused!(
        f,
        Admin,
        update_axis(unknown, "X".into(), all),
        AXIS_NOT_FOUND
    );
    refused!(f, Admin, delete_axis(unknown), AXIS_NOT_FOUND);
    refused!(f, Admin, create_value(unknown, "X".into()), AXIS_NOT_FOUND);
    // The other company may use the same name.
    as_user!(f, OtherAdmin, create_axis("Proyecto".into(), all)).unwrap();

    // Not deleted while anybody, deactivated too, has one of its values.
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    f.assign(norte, f.w.r1).await;
    f.assign(sur, f.w.r1x).await;
    refused!(
        f,
        Admin,
        delete_axis(proyecto),
        axis_in_use_text("Proyecto", held(2))
    );
    as_user!(f, Admin, remove_person(norte, f.w.r1)).unwrap();
    refused!(
        f,
        Admin,
        delete_axis(proyecto),
        axis_in_use_text("Proyecto", held(1))
    );
    as_user!(f, Admin, remove_person(sur, f.w.r1x)).unwrap();
    as_user!(f, Admin, delete_axis(proyecto)).unwrap();
    let left: Vec<String> = f.axes().await.into_iter().map(|axis| axis.name).collect();
    assert_eq!(left, ["Área", "Puesto", "Sede", "CENTRO de costos"]);
    let orphans: i64 = sqlx::query_scalar("SELECT count(*) FROM segment_values")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orphans, 0, "its values went with it");
}

#[sqlx::test]
async fn a_value_is_created_renamed_archived_and_deleted(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let otra = f.axis("Otra", Visibility::Everyone).await;
    let norte = f.value(proyecto, " Norte ").await;
    let sur = f.value(proyecto, "Sur").await;
    // The same name in another axis is another value.
    f.value(otra, "Norte").await;
    assert_eq!(
        names(&f.found(proyecto).await),
        [("Norte", false), ("Sur", false)]
    );
    let long = "x".repeat(61);
    for (name, message) in [
        (" ", VALUE_NAME_REQUIRED.to_owned()),
        (long.as_str(), NAME_TOO_LONG.to_owned()),
        ("NORTE", value_taken("Norte")),
    ] {
        refused!(f, Admin, create_value(proyecto, name.into()), message);
        refused!(f, Admin, rename_value(sur, name.into()), message);
    }
    let renamed = as_user!(f, Admin, rename_value(sur, "Sur  chico".into())).unwrap();
    assert_eq!((renamed.key, renamed.name.as_str()), (sur, "Sur chico"));

    // Another company's, none, or a value named with the wrong axis.
    let person = f.w.r1;
    refused!(
        f,
        OtherAdmin,
        rename_value(norte, "X".into()),
        VALUE_NOT_FOUND
    );
    refused!(f, OtherAdmin, archive_value(norte, true), VALUE_NOT_FOUND);
    refused!(f, OtherAdmin, delete_value(norte), VALUE_NOT_FOUND);
    refused!(
        f,
        OtherAdmin,
        assign_person(norte, f.w.b_report, None),
        VALUE_NOT_FOUND
    );
    refused!(f, OtherAdmin, remove_person(norte, person), VALUE_NOT_FOUND);
    refused!(
        f,
        OtherAdmin,
        value_people(norte, String::new(), None),
        VALUE_NOT_FOUND
    );
    let unknown = ValueKey {
        axis: proyecto,
        id: Uuid::new_v4(),
    };
    let crossed = ValueKey {
        axis: otra,
        id: norte.id,
    };
    for bad in [unknown, crossed] {
        refused!(f, Admin, rename_value(bad, "X".into()), VALUE_NOT_FOUND);
        refused!(f, Admin, archive_value(bad, true), VALUE_NOT_FOUND);
        refused!(f, Admin, delete_value(bad), VALUE_NOT_FOUND);
        refused!(f, Admin, assign_person(bad, person, None), VALUE_NOT_FOUND);
        refused!(f, Admin, remove_person(bad, person), VALUE_NOT_FOUND);
        refused!(
            f,
            Admin,
            value_people(bad, String::new(), None),
            VALUE_NOT_FOUND
        );
    }

    // In use, by a deactivated person too: refused, saying what to do.
    f.assign(norte, person).await;
    refused!(
        f,
        Admin,
        delete_value(norte),
        "Lo tiene 1 persona. Quitáselo desde la lista de personas y volvé a intentarlo, o \
         archivalo: deja de ofrecerse y quien lo tiene lo conserva."
    );
    f.assign(norte, f.w.r1x).await;
    refused!(
        f,
        Admin,
        delete_value(norte),
        value_in_use_text(held(2), false)
    );

    // Archived: who has it keeps it, nobody else gets it, it is renamed.
    let archived = as_user!(f, Admin, archive_value(norte, true)).unwrap();
    assert!(archived.archived);
    assert_eq!((archived.people_total, archived.people_active), (2, 1));
    refused!(
        f,
        Admin,
        assign_person(norte, f.w.boss, None),
        VALUE_ARCHIVED
    );
    let before = f.stored().await;
    as_user!(f, Admin, archive_value(norte, true)).unwrap();
    assert_eq!(f.stored().await, before, "archiving again changes nothing");
    as_user!(f, Admin, rename_value(norte, "Norte viejo".into())).unwrap();
    assert_eq!(f.values_of(person).await, ["Norte viejo"]);
    // Its name stays taken; offered again, it receives people.
    refused!(
        f,
        Admin,
        create_value(proyecto, "norte viejo".into()),
        value_taken("Norte viejo")
    );
    let back = as_user!(f, Admin, archive_value(norte, false)).unwrap();
    assert!(!back.archived);
    f.assign(norte, f.w.boss).await;

    // Nobody has it: deleted, only it.
    as_user!(f, Admin, delete_value(sur)).unwrap();
    assert_eq!(names(&f.found(proyecto).await), [("Norte viejo", false)]);
    refused!(f, Admin, delete_value(sur), VALUE_NOT_FOUND);
}

#[sqlx::test]
async fn the_axes_of_the_system_are_read_never_written(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let areas = f.found(AxisKey::Area).await;
    let ventas = areas.values.iter().find(|v| v.name == "Ventas").unwrap();
    let ventas = ventas.key;
    let person = f.w.r1;
    for axis in AxisKey::SYSTEM {
        refused!(
            f,
            Admin,
            update_axis(axis, "X".into(), Visibility::AdminsOnly),
            SYSTEM_AXIS
        );
        refused!(f, Admin, delete_axis(axis), SYSTEM_AXIS);
        refused!(f, Admin, create_value(axis, "X".into()), SYSTEM_AXIS);
    }
    refused!(f, Admin, rename_value(ventas, "X".into()), SYSTEM_AXIS);
    refused!(f, Admin, archive_value(ventas, true), SYSTEM_AXIS);
    refused!(f, Admin, delete_value(ventas), SYSTEM_AXIS);
    refused!(f, Admin, assign_person(ventas, person, None), SYSTEM_AXIS);
    refused!(f, Admin, remove_person(ventas, person), SYSTEM_AXIS);
    // Its people are listed like any other's.
    let page = as_user!(f, Admin, value_people(ventas, String::new(), None)).unwrap();
    let rows: Vec<(&str, bool)> = page
        .rows
        .iter()
        .map(|row| (row.email.as_str(), row.active))
        .collect();
    assert_eq!(
        rows,
        [
            ("ana@a.dev", true),
            ("ines@a.dev", false),
            ("lucas@a.dev", true),
            ("sole@a.dev", true)
        ]
    );
    assert_eq!((page.total, page.next), (4, None));
    refused!(
        f,
        OtherAdmin,
        value_people(ventas, String::new(), None),
        VALUE_NOT_FOUND
    );
}

// ---------------------------------------------------------------------------
// The people of a value
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn a_person_has_one_value_per_axis(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let turno = f.axis("Turno", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let noche = f.value(turno, "Noche").await;
    let ana = f.w.r1;
    f.assign(norte, ana).await;
    f.assign(noche, ana).await;
    f.assign(norte, f.w.boss).await;
    // Moved: out of one, into the other; the other axis and people stay.
    f.assign(sur, ana).await;
    assert_eq!(f.values_of(ana).await, ["Noche", "Sur"]);
    assert_eq!(f.values_of(f.w.boss).await, ["Norte"]);
    assert_eq!(
        counts(&f.found(proyecto).await),
        [("Norte", 1, 1), ("Sur", 1, 1)]
    );
    // Again: nothing changes.
    let before = f.stored().await;
    f.assign(sur, ana).await;
    assert_eq!(f.stored().await, before);
    // Removed from a value they were moved out of: nothing taken away.
    refused!(f, Admin, remove_person(norte, ana), NOT_HELD);
    as_user!(f, Admin, remove_person(sur, ana)).unwrap();
    assert_eq!(f.values_of(ana).await, ["Noche"]);
    // Another company's person, or nobody.
    for person in [f.w.b_report, Uuid::new_v4()] {
        refused!(
            f,
            Admin,
            assign_person(norte, person, None),
            EMPLOYEE_NOT_FOUND
        );
        refused!(f, Admin, remove_person(norte, person), EMPLOYEE_NOT_FOUND);
    }
}

#[sqlx::test]
async fn deactivating_or_reactivating_keeps_the_values(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let caro = f.w.r3;
    f.assign(norte, caro).await;
    let stored = || async {
        sqlx::query_scalar::<_, String>("SELECT to_jsonb(s)::text FROM employee_segments s")
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    let before = stored().await;
    as_user!(
        f,
        Admin,
        crate::employees::deactivate_employee(caro.to_string())
    )
    .unwrap();
    assert_eq!(stored().await, before);
    assert_eq!(counts(&f.found(proyecto).await), [("Norte", 1, 0)]);
    as_user!(
        f,
        Admin,
        crate::employees::reactivate_employee(caro.to_string())
    )
    .unwrap();
    assert_eq!(stored().await, before);
    assert_eq!(counts(&f.found(proyecto).await), [("Norte", 1, 1)]);
}

#[sqlx::test]
async fn the_people_of_a_value_are_searched_and_paged_by_name(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    // Thirteen people whose names repeat or only differ in case or accents:
    // the pages never skip nor repeat one.
    let mut expected = vec!["ines@a.dev".to_owned()];
    for n in 0..13 {
        let email = format!("p{n:02}@norte.dev");
        let id = legajo(&pool, f.w.a, &email, None, None, "active").await;
        sqlx::query("UPDATE employees SET first_name = $2 WHERE id = $1")
            .bind(id)
            .bind(["Ágata", "agustín", "Bruno", "bruno", "Zoe"][n % 5])
            .execute(&pool)
            .await
            .unwrap();
        f.assign(norte, id).await;
        expected.push(email);
    }
    f.assign(norte, f.w.r1x).await;
    let first = as_user!(f, Admin, value_people(norte, String::new(), None)).unwrap();
    assert_eq!((first.rows.len(), first.total), (10, 14));
    let next = first.next.clone();
    assert!(next.is_some(), "a second page");
    let second = as_user!(f, Admin, value_people(norte, String::new(), next)).unwrap();
    assert_eq!((second.rows.len(), second.total), (4, 14));
    assert_eq!(second.next, None);
    let rows: Vec<Holder> = first.rows.into_iter().chain(second.rows).collect();
    let initials: Vec<char> = rows
        .iter()
        .filter_map(|row| {
            row.first_name
                .to_lowercase()
                .replace('á', "a")
                .chars()
                .next()
        })
        .collect();
    assert!(initials.is_sorted(), "{initials:?}");
    let mut seen: Vec<String> = rows.into_iter().map(|row| row.email).collect();
    seen.sort();
    assert_eq!(seen, expected);
    // The search: name in either order or e-mail, ignoring case, literally.
    for (search, total) in [
        ("ZOE", 2),
        ("prueba zo", 2),
        ("P03@NORTE", 1),
        (" ines ", 1),
        ("%", 0),
        ("ana@a.dev", 0),
    ] {
        let page = as_user!(f, Admin, value_people(norte, search.into(), None)).unwrap();
        assert_eq!(page.total, total, "{search}");
        assert_eq!(page.rows.len() as u64, total, "{search}");
    }
    refused!(
        f,
        Admin,
        value_people(norte, "x".repeat(101), None),
        crate::employees::users::SEARCH_TOO_LONG
    );
}

// ---------------------------------------------------------------------------
// Two at once
// ---------------------------------------------------------------------------

/// Whether `n` operations of this test's database end up waiting for a lock
/// (as `lock_waiters` of the access links' tests, which only counts the
/// company's advisory lock: here they wait for a row).
async fn row_waiters(pool: &sqlx::PgPool, n: i64) -> bool {
    for _ in 0..1_500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting >= n {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    false
}

#[sqlx::test]
async fn two_assignments_at_once_leave_one_value(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let viejo = f.value(proyecto, "Viejo").await;
    let person = f.w.r1;
    for (first, second, kept) in [(norte, sur, "Norte"), (sur, norte, "Sur")] {
        // Both saw the same: nobody has a value yet, then the old one. The
        // first to write wins; the second moves nobody and is told what the
        // person has now.
        for seen in [None, Some(viejo)] {
            sqlx::query("DELETE FROM employee_segments")
                .execute(&pool)
                .await
                .unwrap();
            if let Some(seen) = seen {
                f.assign(seen, person).await;
            }
            let expected = seen.map(|value| value.id);
            let mut tx = pool.begin().await.unwrap();
            let answer = ssr::assign_in(&mut tx, f.w.a, first, person, expected).await;
            assert_eq!(answer.unwrap(), Assignment::Done);
            let (other, admin) = (pool.clone(), f.admin().user.clone());
            let task = tokio::spawn(async move {
                ssr::assign_person(&other, &admin, second, person, expected).await
            });
            assert!(
                row_waiters(&pool, 1).await,
                "the second waits for the first"
            );
            tx.commit().await.unwrap();
            assert_eq!(
                task.await.unwrap().unwrap(),
                Assignment::Changed {
                    current: Some(NamedValue {
                        key: first,
                        name: kept.to_owned(),
                    })
                }
            );
            assert_eq!(f.values_of(person).await, [kept]);
        }
    }
}

#[sqlx::test]
async fn a_person_is_moved_only_from_the_value_they_were_seen_with(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let este = f.value(proyecto, "Este").await;
    let ana = f.w.r1;
    let has = |key: ValueKey, name: &str| Assignment::Changed {
        current: Some(NamedValue {
            key,
            name: name.to_owned(),
        }),
    };
    // Seen with a value, but she has none.
    let before = f.stored().await;
    let answer = as_user!(f, Admin, assign_person(norte, ana, Some(sur.id))).unwrap();
    assert_eq!(answer, Assignment::Changed { current: None });
    assert_eq!(f.stored().await, before);
    f.assign(norte, ana).await;
    // Seen without one, or with another one.
    let before = f.stored().await;
    for expected in [None, Some(este.id), Some(Uuid::new_v4())] {
        let answer = as_user!(f, Admin, assign_person(sur, ana, expected)).unwrap();
        assert_eq!(answer, has(norte, "Norte"), "{expected:?}");
        // She has what was asked for: there is nothing to ask again.
        let answer = as_user!(f, Admin, assign_person(norte, ana, expected)).unwrap();
        assert_eq!(answer, Assignment::Done, "{expected:?}");
        assert_eq!(f.stored().await, before);
    }
    // Seen with the one she has: moved.
    let answer = as_user!(f, Admin, assign_person(sur, ana, Some(norte.id))).unwrap();
    assert_eq!(answer, Assignment::Done);
    assert_eq!(f.values_of(ana).await, ["Sur"]);
}

#[sqlx::test]
async fn an_assignment_in_progress_keeps_its_value_from_going(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let mut tx = pool.begin().await.unwrap();
    ssr::assign_in(&mut tx, f.w.a, norte, f.w.r1, None)
        .await
        .unwrap();
    let (other, admin) = (pool.clone(), f.admin().user.clone());
    let value = tokio::spawn(async move { ssr::delete_value(&other, &admin, norte).await });
    assert!(row_waiters(&pool, 1).await, "the value waits");
    let (other, admin) = (pool.clone(), f.admin().user.clone());
    let axis = tokio::spawn(async move { ssr::delete_axis(&other, &admin, proyecto).await });
    assert!(row_waiters(&pool, 2).await, "the axis waits too");
    tx.commit().await.unwrap();
    assert_eq!(
        refusal(value.await.unwrap()),
        value_in_use_text(held(1), false)
    );
    assert_eq!(
        refusal(axis.await.unwrap()),
        axis_in_use_text("Proyecto", held(1))
    );
    assert_eq!(f.values_of(f.w.r1).await, ["Norte"]);
}

/// The other order: the assignment waits for the value being archived or
/// deleted, and then finds it so.
#[sqlx::test]
async fn an_assignment_waits_for_its_value_being_archived_or_deleted(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    for (write, message) in [
        (
            "UPDATE segment_values SET archived_at = now() WHERE id = $1",
            VALUE_ARCHIVED,
        ),
        ("DELETE FROM segment_values WHERE id = $1", VALUE_NOT_FOUND),
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query(write)
            .bind(norte.id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let (other, admin, person) = (pool.clone(), f.admin().user.clone(), f.w.r1);
        let task =
            tokio::spawn(
                async move { ssr::assign_person(&other, &admin, norte, person, None).await },
            );
        assert!(row_waiters(&pool, 1).await, "the assignment waits");
        tx.commit().await.unwrap();
        assert_eq!(refusal(task.await.unwrap()), message);
        assert_eq!(f.values_of(person).await, Vec::<String>::new());
    }
}

// ---------------------------------------------------------------------------
// Who manages
// ---------------------------------------------------------------------------

#[sqlx::test]
async fn only_administrador_manages(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let all = Visibility::Everyone;
    let proyecto = f.axis("Proyecto", all).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let ana = f.w.r1;
    f.assign(norte, ana).await;
    let (_, without) = account(&pool, f.w.a, "sin@a.dev", "employee", None).await;
    let token = |who: Situation| f.w.get(who).token.clone();
    let before = f.stored().await;
    for (token, message) in [
        (token(Situation::Leader), DENIED),
        (token(Situation::EmployeeWithReports), DENIED),
        (token(Situation::Plain), DENIED),
        (without, DENIED),
        ("nadie".to_owned(), "Necesitás iniciar sesión."),
    ] {
        macro_rules! denied {
            ($call:expr) => {
                let answer: Result<(), ServerFnError> =
                    in_session(&pool, &token, || $call).await.map(|_| ());
                assert_eq!(refusal(answer), message, stringify!($call));
            };
        }
        denied!(list_axes());
        denied!(create_axis("X".into(), all));
        denied!(update_axis(proyecto, "X".into(), all));
        denied!(delete_axis(proyecto));
        denied!(create_value(proyecto, "X".into()));
        denied!(rename_value(sur, "X".into()));
        denied!(archive_value(sur, true));
        denied!(delete_value(sur));
        denied!(assign_person(sur, ana, None));
        denied!(remove_person(norte, ana));
        denied!(value_people(norte, String::new(), None));
        denied!(value_candidates(norte, "ana".into()));
        denied!(person_axes(ana));
    }
    assert_eq!(f.stored().await, before);
}

// ---------------------------------------------------------------------------
// What the screens ask (T4)
// ---------------------------------------------------------------------------

#[test]
fn a_value_goes_to_a_url_and_comes_back() {
    let id = Uuid::from_u128(7);
    for (axis, slug) in [
        (AxisKey::Area, "area"),
        (AxisKey::Position, "puesto"),
        (AxisKey::Location, "sede"),
        (
            AxisKey::Custom(Uuid::from_u128(9)),
            "00000000-0000-0000-0000-000000000009",
        ),
    ] {
        let value = ValueKey { axis, id };
        assert_eq!(value.slug(), format!("{slug}.{id}"));
        assert_eq!(ValueKey::parse(&value.slug()), Some(value));
    }
    for bad in [
        "",
        "area",
        "area.",
        "otro.x",
        "area.x",
        ".",
        &id.to_string(),
    ] {
        assert_eq!(ValueKey::parse(bad), None, "{bad}");
    }
}

#[sqlx::test]
async fn the_search_to_add_somebody_finds_active_people_with_their_value(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::AdminsOnly).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let turno = f.axis("Turno", Visibility::Everyone).await;
    let noche = f.value(turno, "Noche").await;
    f.assign(norte, f.w.r1).await;
    f.assign(sur, f.w.boss).await;
    // Another axis' value says nothing here.
    f.assign(noche, f.w.r3).await;
    let found = |search: &str| {
        let (f, search) = (&f, search.to_owned());
        async move {
            let answer = as_user!(f, Admin, value_candidates(norte, search)).unwrap();
            let rows: Vec<(String, Option<String>)> = answer
                .rows
                .into_iter()
                .map(|row| (row.email, row.current.map(|value| value.name)))
                .collect();
            (rows, answer.more)
        }
    };
    let row = |email: &str, value: Option<&str>| (email.to_owned(), value.map(str::to_owned));
    assert_eq!(
        found("a.dev")
            .await
            .0
            .iter()
            .filter(|(_, v)| v.is_some())
            .count(),
        2,
        "only the two with a value of this axis"
    );
    assert_eq!(
        found("ANA@A").await,
        (vec![row("ana@a.dev", Some("Norte"))], false)
    );
    assert_eq!(
        found("beto@a").await,
        (vec![row("beto@a.dev", Some("Sur"))], false)
    );
    // Deactivated, another company's, nothing typed, a pattern: nobody.
    for nobody in ["ines@a.dev", "b.dev", "", "   ", "%"] {
        assert_eq!(found(nobody).await, (Vec::new(), false), "{nobody}");
    }
    // Ten at most, saying that there are more; by name.
    for n in 0..11 {
        let email = format!("p{n:02}@muchos.dev");
        let id = legajo(&pool, f.w.a, &email, None, None, "active").await;
        sqlx::query("UPDATE employees SET first_name = $2 WHERE id = $1")
            .bind(id)
            .bind(format!("Persona {n:02}"))
            .execute(&pool)
            .await
            .unwrap();
    }
    let (rows, more) = found("muchos").await;
    let emails: Vec<String> = (0..10).map(|n| format!("p{n:02}@muchos.dev")).collect();
    assert_eq!(
        rows.into_iter().map(|(email, _)| email).collect::<Vec<_>>(),
        emails
    );
    assert!(more);

    // Not a value people are given: refused.
    let areas = f.found(AxisKey::Area).await;
    refused!(
        f,
        Admin,
        value_candidates(areas.values[0].key, "ana".into()),
        SYSTEM_AXIS
    );
    refused!(
        f,
        OtherAdmin,
        value_candidates(norte, "ana".into()),
        VALUE_NOT_FOUND
    );
    refused!(
        f,
        Admin,
        value_candidates(norte, "x".repeat(101)),
        crate::employees::users::SEARCH_TOO_LONG
    );
    as_user!(f, Admin, archive_value(norte, true)).unwrap();
    refused!(
        f,
        Admin,
        value_candidates(norte, "ana".into()),
        VALUE_ARCHIVED
    );
}

#[sqlx::test]
async fn the_axes_of_a_person_say_what_they_have_and_may_be_given(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::AdminsOnly).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let viejo = f.value(proyecto, "Viejo").await;
    let turno = f.axis("Turno", Visibility::Everyone).await;
    f.assign(norte, f.w.r1).await;
    as_user!(f, Admin, archive_value(norte, true)).unwrap();
    as_user!(f, Admin, archive_value(viejo, true)).unwrap();
    let axes = as_user!(f, Admin, person_axes(f.w.r1)).unwrap();
    let read: Vec<_> = axes
        .iter()
        .map(|axis| {
            (
                axis.key,
                axis.name.as_str(),
                axis.current.as_ref().map(|value| value.name.as_str()),
                axis.archived,
                axis.options
                    .iter()
                    .map(|o| o.name.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            (AxisKey::Area, "Área", Some("Ventas"), false, vec![]),
            (AxisKey::Position, "Puesto", None, false, vec![]),
            (AxisKey::Location, "Sede", None, false, vec![]),
            // The archived one they have is said, and not offered.
            (proyecto, "Proyecto", Some("Norte"), true, vec!["Sur"]),
            (turno, "Turno", None, false, vec![]),
        ]
    );
    assert_eq!(axes[3].visibility, Visibility::AdminsOnly);
    assert_eq!(axes[3].current.as_ref().unwrap().key, norte);
    assert_eq!(axes[3].options[0].key, sur);
    // A deactivated person too; another company's, or nobody, never.
    assert!(as_user!(f, Admin, person_axes(f.w.r1x)).is_ok());
    for person in [f.w.b_report, Uuid::new_v4()] {
        refused!(f, Admin, person_axes(person), EMPLOYEE_NOT_FOUND);
    }
}

#[sqlx::test]
async fn the_dialogs_of_the_page_write_and_say_what_they_did(pool: sqlx::PgPool) {
    use super::page::{archive, send, Ask};
    let all = Visibility::Everyone;
    let f = Fixture::new(&pool).await;
    let said = as_user!(
        f,
        Admin,
        send(&Ask::NewAxis, "Turno".into(), Visibility::SelfAndAdmins)
    );
    assert_eq!(said.unwrap(), "Creaste la segmentación Turno.");
    let axis = |axes: Vec<Axis>| axes.into_iter().nth(3).unwrap();
    let turno = axis(f.axes().await);
    assert_eq!(turno.visibility, Visibility::SelfAndAdmins);
    let ask = Ask::EditAxis(turno.clone());
    let said = as_user!(f, Admin, send(&ask, "Horario".into(), all));
    assert_eq!(said.unwrap(), "Guardaste la segmentación Horario.");
    let ask = Ask::NewValue {
        axis: turno.key,
        axis_name: "Horario".into(),
    };
    let said = as_user!(f, Admin, send(&ask, " Noche ".into(), all));
    assert_eq!(said.unwrap(), "Agregaste el valor Noche a Horario.");
    let noche = axis(f.axes().await).values.remove(0);
    let ask = Ask::EditValue {
        axis_name: "Horario".into(),
        value: noche.clone(),
    };
    let said = as_user!(f, Admin, send(&ask, "Nocturno".into(), all));
    assert_eq!(said.unwrap(), "Guardaste el valor Nocturno.");
    let said = as_user!(f, Admin, archive(&noche, true));
    assert_eq!(said.unwrap(), "Archivaste el valor Nocturno.");
    assert_eq!(names(&axis(f.axes().await)), [("Nocturno", true)]);
    let said = as_user!(f, Admin, archive(&noche, false));
    assert_eq!(said.unwrap(), "Desarchivaste el valor Nocturno.");
    // Refused: as the server says it, nothing written.
    f.assign(noche.key, f.w.r1).await;
    let noche = axis(f.axes().await).values.remove(0);
    let ask = Ask::DeleteValue {
        axis_name: "Horario".into(),
        value: noche.clone(),
    };
    let blank = String::new;
    refused!(
        f,
        Admin,
        send(&ask, blank(), all),
        value_in_use_text(held(1), false)
    );
    let whole = Ask::DeleteAxis(turno.clone());
    refused!(
        f,
        Admin,
        send(&whole, blank(), all),
        axis_in_use_text("Horario", held(1))
    );
    as_user!(f, Admin, remove_person(noche.key, f.w.r1)).unwrap();
    let said = as_user!(f, Admin, send(&ask, blank(), all));
    assert_eq!(said.unwrap(), "Eliminaste el valor Nocturno.");
    let mut horario = turno;
    horario.name = "Horario".into();
    let whole = Ask::DeleteAxis(horario);
    let said = as_user!(f, Admin, send(&whole, blank(), all));
    assert_eq!(said.unwrap(), "Eliminaste la segmentación Horario.");
    assert_eq!(f.axes().await.len(), 3);
}

#[sqlx::test]
async fn the_people_dialog_gives_moves_and_takes_a_value(pool: sqlx::PgPool) {
    use super::people_dialog::{give, take, Given};
    let f = Fixture::new(&pool).await;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let ana = f.w.r1;
    let found = |value| {
        let f = &f;
        async move {
            let answer = as_user!(f, Admin, value_candidates(value, "ana@a".into())).unwrap();
            answer.rows.into_iter().next().unwrap()
        }
    };
    let person = found(norte).await;
    let name = format!("{} {}", person.first_name, person.last_name);
    let said = as_user!(f, Admin, give(norte, "Norte", &person)).unwrap();
    assert_eq!(said, Given::Done(format!("Agregaste a {name} a Norte.")));
    // Asked again from the same search, now stale: nobody is moved, and the
    // person comes back with what they have, to ask first (S4).
    let said = as_user!(f, Admin, give(sur, "Sur", &person)).unwrap();
    let person = found(sur).await;
    assert_eq!(person.current.as_ref().unwrap().key, norte);
    assert_eq!(said, Given::Changed(person.clone()));
    assert_eq!(f.values_of(ana).await, ["Norte"]);
    let said = as_user!(f, Admin, give(sur, "Sur", &person)).unwrap();
    assert_eq!(said, Given::Done(format!("{name} pasó a Sur.")));
    assert_eq!(f.values_of(ana).await, ["Sur"]);
    refused!(f, Admin, take(norte, "Norte", ana, "Ana"), NOT_HELD);
    let said = as_user!(f, Admin, take(sur, "Sur", ana, "Ana Prueba")).unwrap();
    assert_eq!(said, "Quitaste a Ana Prueba de Sur.");
    assert_eq!(f.values_of(ana).await, Vec::<String>::new());
}

#[sqlx::test]
async fn the_card_of_the_profile_writes_one_change_per_axis(pool: sqlx::PgPool) {
    use super::profile_card::{changes, send, Change};
    let f = Fixture::new(&pool).await;
    let ana = f.w.r1;
    let proyecto = f.axis("Proyecto", Visibility::Everyone).await;
    let norte = f.value(proyecto, "Norte").await;
    let sur = f.value(proyecto, "Sur").await;
    let turno = f.axis("Turno", Visibility::Everyone).await;
    let noche = f.value(turno, "Noche").await;
    let centro = f.axis("Centro", Visibility::Everyone).await;
    let uno = f.value(centro, "Uno").await;
    f.assign(norte, ana).await;
    f.assign(uno, ana).await;
    // The one they have is archived: left as it is, it is no change.
    as_user!(f, Admin, archive_value(uno, true)).unwrap();
    let choose = |wanted: &[(ValueKey, bool)]| -> Vec<(AxisKey, String)> {
        wanted
            .iter()
            .map(|(value, on)| {
                let id = if *on {
                    value.id.to_string()
                } else {
                    String::new()
                };
                (value.axis, id)
            })
            .collect()
    };
    let axes = as_user!(f, Admin, person_axes(ana)).unwrap();
    let same = choose(&[(norte, true), (noche, false), (uno, true)]);
    assert_eq!(changes(&axes, &same), Vec::<Change>::new());
    // Moved, given, taken away.
    let wanted = choose(&[(sur, true), (noche, true), (uno, false)]);
    let todo = changes(&axes, &wanted);
    let give = |value: ValueKey, from: Option<ValueKey>| Change::Give {
        value,
        from: from.map(|from| from.id),
    };
    assert_eq!(
        todo,
        [give(sur, Some(norte)), give(noche, None), Change::Take(uno)]
    );
    let sent = in_session(&pool, &f.admin().token, || send(ana, todo)).await;
    assert_eq!(sent, Vec::new());
    assert_eq!(f.values_of(ana).await, ["Noche", "Sur"]);
    // One refused does not stop the others, and says so on its axis.
    as_user!(f, Admin, archive_value(norte, true)).unwrap();
    let sent = in_session(&pool, &f.admin().token, || {
        send(ana, vec![give(norte, Some(sur)), Change::Take(noche)])
    })
    .await;
    assert_eq!(sent, [(proyecto, VALUE_ARCHIVED.to_owned())]);
    assert_eq!(f.values_of(ana).await, ["Sur"]);
    // Changed since the profile was read: not moved, and it says what they
    // have now.
    as_user!(f, Admin, archive_value(norte, false)).unwrap();
    let sent = in_session(&pool, &f.admin().token, || {
        send(ana, vec![give(norte, None), give(noche, Some(noche))])
    })
    .await;
    assert_eq!(
        sent,
        [
            (
                proyecto,
                "Cambió mientras lo editabas: hoy tiene Sur. Revisalo y volvé a guardar."
                    .to_owned()
            ),
            (
                turno,
                "Cambió mientras lo editabas: hoy no tiene ninguno. Revisalo y volvé a guardar."
                    .to_owned()
            )
        ]
    );
    assert_eq!(f.values_of(ana).await, ["Sur"]);
    // Nobody else writes through it.
    let sent = in_session(&pool, &f.w.get(Situation::Plain).token, || {
        send(ana, vec![Change::Take(sur)])
    })
    .await;
    assert_eq!(sent, [(proyecto, DENIED.to_owned())]);
    assert_eq!(f.values_of(ana).await, ["Sur"]);
}

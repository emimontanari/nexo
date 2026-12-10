//! Migration 0026 (S1–S3 of `odd/tasks/licencias-referencia.md`): the
//! reference leave-type catalog, the unit per type and the hours bank, on
//! a fresh database and on one at 0025 with requests of the old catalog.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

/// The eight reference types: `(code, name, deducts, icon, unit)`.
const REFERENCE: [(&str, &str, bool, &str, &str); 8] = [
    ("vacaciones", "Vacaciones", true, "tree-palm", "days"),
    ("cumpleanos", "Día de Cumpleaños", true, "cake", "days"),
    ("estudio", "Días de estudio", true, "graduation-cap", "days"),
    (
        "enfermedad",
        "Licencia por Enfermedad",
        false,
        "stethoscope",
        "days",
    ),
    (
        "maternidad",
        "Licencia por maternidad",
        false,
        "baby",
        "days",
    ),
    (
        "paternidad",
        "Licencia por Paternidad",
        false,
        "baby",
        "days",
    ),
    (
        "excedencia",
        "Licencia por Excedencia",
        false,
        "briefcase",
        "days",
    ),
    ("bolsa_horas", "Bolsa de horas", false, "clock", "hours"),
];

/// One type as the checks read it: `(code, name, deducts, icon, unit,
/// archived)`.
async fn catalog(
    pool: &sqlx::PgPool,
    tenant: Uuid,
) -> Vec<(String, String, bool, String, String, bool)> {
    sqlx::query_as(
        "SELECT code, name, deducts_balance, icon, unit, archived_at IS NOT NULL \
         FROM leave_types WHERE tenant_id = $1 ORDER BY code",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The reference rows of `tenant`, as `(code, name, deducts, icon, unit)`.
async fn reference_rows(
    pool: &sqlx::PgPool,
    tenant: Uuid,
) -> Vec<(String, String, bool, String, String)> {
    catalog(pool, tenant)
        .await
        .into_iter()
        .filter(|(code, ..)| code != "permiso")
        .map(|(code, name, deducts, icon, unit, _)| (code, name, deducts, icon, unit))
        .collect()
}

/// One demo employee, and a request of `code` for them; returns the
/// request's id and type id.
async fn request_of(pool: &sqlx::PgPool, code: &str, day: &str) -> (Uuid, Uuid) {
    let employee: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Ana', 'Prueba', $2, 'Analista', '2019-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(format!("{code}@legacy.test"))
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query_as(
        "WITH kind AS (SELECT id FROM leave_types WHERE tenant_id = $1 AND code = $2) \
         INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
         SELECT $1, $3, kind.id, $4::date, $4::date, 'approved' FROM kind \
         RETURNING id, leave_type_id",
    )
    .bind(DEMO_ORG_ID)
    .bind(code)
    .bind(employee)
    .bind(day)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn every_tenant_gets_the_reference_catalog_and_keeps_permiso(pool: sqlx::PgPool) {
    // The demo company keeps its three seeded types (two updated in place,
    // `permiso` archived) and gets the five missing reference ones.
    let owner = catalog(&pool, DEMO_ORG_ID).await;
    assert_eq!(owner.len(), 9, "{owner:?}");
    let reference = reference_rows(&pool, DEMO_ORG_ID).await;
    let mut expected: Vec<(String, String, bool, String, String)> = REFERENCE
        .iter()
        .map(|(code, name, deducts, icon, unit)| {
            // 0028 (S4) gives Día de Cumpleaños and Días de estudio their
            // own cap, which replaces the vacation balance.
            let capped = ["cumpleanos", "estudio"].contains(code);
            (
                (*code).into(),
                (*name).into(),
                *deducts && !capped,
                (*icon).into(),
                (*unit).into(),
            )
        })
        .collect();
    expected.sort();
    assert_eq!(reference, expected, "the eight reference types");
    let permiso = owner
        .iter()
        .find(|(code, ..)| code == "permiso")
        .expect("permiso stays");
    assert_eq!(permiso.1, "Permiso especial");
    assert!(permiso.5, "permiso is archived, never deleted");

    // A company created after the migration starts with the eight.
    let tenant: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org B 0026', 'org-b-0026') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let b = catalog(&pool, tenant).await;
    assert_eq!(reference_rows(&pool, tenant).await, expected, "{b:?}");
    assert!(
        b.iter().all(|(code, ..)| code != "permiso"),
        "new tenants do not get permiso: {b:?}"
    );

    // A request of `permiso` keeps its type and its name.
    let (id, type_id) = request_of(&pool, "permiso", "2026-01-05").await;
    let (name, archived): (String, bool) = sqlx::query_as(
        "SELECT lt.name, lt.archived_at IS NOT NULL FROM leave_requests lr \
         JOIN leave_types lt ON lt.id = lr.leave_type_id \
         WHERE lr.id = $1 AND lt.tenant_id = $2",
    )
    .bind(id)
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(name, "Permiso especial");
    assert!(archived);

    // A type with requests is never deleted: the catalog refuses it.
    let error = crate::vacaciones::admin::db::delete(&pool, DEMO_ORG_ID, &type_id.to_string())
        .await
        .expect_err("a used type is never deleted")
        .to_string();
    assert!(
        error.contains(crate::vacaciones::admin::types::IN_USE),
        "{error}"
    );
}

#[sqlx::test(migrations = false)]
async fn migration_0026_over_a_database_at_0025_keeps_the_requests(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 25) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    // The old three types, each with an approved request of its own.
    let before = [
        request_of(&pool, "vacaciones", "2026-01-05").await,
        request_of(&pool, "permiso", "2026-02-05").await,
        request_of(&pool, "enfermedad", "2026-03-05").await,
    ];
    let names_before: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT lr.id, lt.name FROM leave_requests lr \
         JOIN leave_types lt ON lt.id = lr.leave_type_id WHERE lr.tenant_id = $1 ORDER BY lr.id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(names_before.len(), 3);

    let m26 = migrator.iter().find(|m| m.version == 26).expect("0026");
    sqlx::raw_sql(&m26.sql).execute(&pool).await.unwrap();

    // The catalog: the reference types plus the archived permiso.
    let owner = catalog(&pool, DEMO_ORG_ID).await;
    assert_eq!(owner.len(), 9, "{owner:?}");
    let by_code = |code: &str| {
        owner
            .iter()
            .find(|(listed, ..)| listed == code)
            .unwrap_or_else(|| panic!("{code} is missing"))
            .clone()
    };
    let vacation = by_code("vacaciones");
    assert_eq!(
        (
            &vacation.1,
            vacation.2,
            &vacation.3,
            &vacation.4,
            vacation.5
        ),
        (
            &"Vacaciones".to_owned(),
            true,
            &"tree-palm".to_owned(),
            &"days".to_owned(),
            false
        )
    );
    let illness = by_code("enfermedad");
    assert_eq!(
        (&illness.1, illness.2, &illness.3, illness.5),
        (
            &"Licencia por Enfermedad".to_owned(),
            false,
            &"stethoscope".to_owned(),
            false
        )
    );
    assert_eq!(by_code("permiso").1, "Permiso especial");
    assert!(by_code("permiso").5, "permiso is archived");

    // Every request keeps its id and its type, and now carries no hours.
    let after: Vec<(Uuid, Uuid, Option<i32>, String)> = sqlx::query_as(
        "SELECT lr.id, lr.leave_type_id, lr.hours, lt.name FROM leave_requests lr \
         JOIN leave_types lt ON lt.id = lr.leave_type_id \
         WHERE lr.tenant_id = $1 ORDER BY lr.id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut kept: Vec<(Uuid, String)> = after
        .iter()
        .map(|(id, _, _, name)| (*id, name.clone()))
        .collect();
    kept.sort();
    // The two seeded types are updated in place, so their requests show
    // the new name; `permiso` is only archived, so its requests keep it.
    let mut expected: Vec<(Uuid, String)> = names_before
        .into_iter()
        .map(|(id, name)| {
            let name = if name == "Enfermedad" {
                "Licencia por Enfermedad".to_owned()
            } else {
                name
            };
            (id, name)
        })
        .collect();
    expected.sort();
    assert_eq!(kept, expected, "the requests keep their id and type name");
    for (id, type_id, hours, _) in &after {
        assert!(
            before
                .iter()
                .any(|(request, kind)| request == id && kind == type_id),
            "request {id} keeps its type"
        );
        assert_eq!(*hours, None, "a legacy request has no hours");
    }
}

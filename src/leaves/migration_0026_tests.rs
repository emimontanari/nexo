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

/// Every type of `tenant` as it stood before 0026: `(id, code, name,
/// deducts, icon, archived)`.
type OwnType = (Uuid, String, String, bool, String, bool);

async fn own_types(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<OwnType> {
    sqlx::query_as(
        "SELECT id, code, name, deducts_balance, icon, archived_at IS NOT NULL \
         FROM leave_types WHERE tenant_id = $1 ORDER BY code",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every request with what makes it count: `(id, type id, status,
/// start, end, deducts)`.
async fn counted(pool: &sqlx::PgPool) -> Vec<(Uuid, Uuid, String, String, String, bool)> {
    sqlx::query_as(
        "SELECT lr.id, lr.leave_type_id, lr.status, lr.start_date::text, lr.end_date::text, \
                lt.deducts_balance \
         FROM leave_requests lr JOIN leave_types lt ON lt.id = lr.leave_type_id \
         ORDER BY lr.id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_reference_seed_never_touches_a_catalog_the_company_owns(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 25) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    request_of(&pool, "permiso", "2026-02-05").await;
    // A second company with its own catalog: its `vacaciones` renamed,
    // another type called "Vacaciones", a `permiso` in use, an
    // `enfermedad` that deducts and its own "Días de estudio" in use.
    let tenant: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org propia', 'org-propia') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO leave_types (tenant_id, code, name, deducts_balance, icon) VALUES \
             ($1, 'vacaciones', 'Licencia anual', TRUE, 'tree-palm'), \
             ($1, 'vacaciones-2', 'Vacaciones', FALSE, 'calendar-days'), \
             ($1, 'permiso', 'Permiso especial', FALSE, 'briefcase'), \
             ($1, 'enfermedad', 'Enfermedad', TRUE, 'stethoscope'), \
             ($1, 'estudio', 'Días de estudio', TRUE, 'graduation-cap')",
    )
    .bind(tenant)
    .execute(&pool)
    .await
    .unwrap();
    let employee: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bea', 'Propia', 'bea@propia.test', 'Analista', '2019-03-01') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (code, day, status) in [
        ("permiso", "2026-01-05", "approved"),
        ("permiso", "2026-01-12", "pending"),
        ("enfermedad", "2026-02-05", "approved"),
        ("estudio", "2026-03-05", "approved"),
        ("vacaciones", "2026-04-06", "approved"),
    ] {
        sqlx::query(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             SELECT $1, $2, id, $4::date, $4::date, $5 FROM leave_types \
             WHERE tenant_id = $1 AND code = $3",
        )
        .bind(tenant)
        .bind(employee)
        .bind(code)
        .bind(day)
        .bind(status)
        .execute(&pool)
        .await
        .unwrap();
    }
    let types_before = own_types(&pool, tenant).await;
    let requests_before = counted(&pool).await;

    for migration in migrator.iter().filter(|m| m.version >= 26) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }

    // Nothing of theirs changed: name, rule, icon, archive, and no unit,
    // description or cap of the reference.
    let after = own_types(&pool, tenant).await;
    let kept: Vec<OwnType> = after
        .iter()
        .filter(|row| types_before.iter().any(|before| before.0 == row.0))
        .cloned()
        .collect();
    assert_eq!(kept, types_before, "the company's own types are untouched");
    let extras: Vec<(String, Option<String>, String, Option<i32>)> = sqlx::query_as(
        "SELECT unit, policy_description, cap_level, cap_amount FROM leave_types \
         WHERE id = ANY($1) ORDER BY code",
    )
    .bind(types_before.iter().map(|row| row.0).collect::<Vec<_>>())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        extras
            .iter()
            .all(|row| *row == ("days".into(), None, "off".into(), None)),
        "{extras:?}"
    );
    // The missing reference types were added; none duplicates a code or a
    // name the company already had.
    let added: Vec<(String, String)> = after
        .iter()
        .filter(|row| types_before.iter().all(|before| before.0 != row.0))
        .map(|row| (row.1.clone(), row.2.clone()))
        .collect();
    assert_eq!(
        added,
        [
            ("bolsa_horas".to_owned(), "Bolsa de horas".to_owned()),
            ("cumpleanos".into(), "Día de Cumpleaños".into()),
            ("excedencia".into(), "Licencia por Excedencia".into()),
            ("maternidad".into(), "Licencia por maternidad".into()),
            ("paternidad".into(), "Licencia por Paternidad".into()),
        ]
    );
    // Every request keeps its type, its status, its dates and its rule.
    assert_eq!(counted(&pool).await, requests_before);
    let capped: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_requests lr JOIN leave_types lt ON lt.id = lr.leave_type_id \
         WHERE lt.cap_level <> 'off'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(capped, 0, "no type with requests gets a cap");

    // The demo company still ends with the reference catalog.
    let demo = reference_rows(&pool, DEMO_ORG_ID).await;
    assert_eq!(demo.len(), 8, "{demo:?}");
    assert!(catalog(&pool, DEMO_ORG_ID)
        .await
        .iter()
        .any(|row| row.0 == "permiso" && row.5));
}

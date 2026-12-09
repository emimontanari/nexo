//! Migration 0027 (S7 of `odd/tasks/licencias-referencia.md`): the
//! optional policy description of a leave type, capped at 1000
//! characters, seeded only for `vacaciones`, `paternidad`, `excedencia`
//! and `bolsa_horas`, in every existing company and in every new one,
//! never over a text RR.HH. already wrote.

use uuid::Uuid;

use crate::tenant::DEMO_ORG_ID;

/// The seeded texts, by code.
pub(crate) const SEEDED: [(&str, &str); 4] = [
    (
        "bolsa_horas",
        "Las horas extra trabajadas se suman a la bolsa de horas para tomarlas más adelante \
         como tiempo libre. Cada solicitud aprobada descuenta de la bolsa las horas pedidas.",
    ),
    (
        "excedencia",
        "Al terminar la licencia por maternidad se puede optar por un período de excedencia \
         sin goce de sueldo, de 3 a 6 meses. Hace falta tener al menos 1 año de antigüedad en \
         la empresa, y ese tiempo no se computa como tiempo de servicio.\n\
         Ley de Contrato de Trabajo, arts. 183 a 186.",
    ),
    (
        "paternidad",
        "Licencia paga de 2 días corridos por el nacimiento de un hijo o una hija.\n\
         Ley de Contrato de Trabajo, art. 158.",
    ),
    (
        "vacaciones",
        "Vacaciones anuales pagas, en días corridos, según la antigüedad al 31 de diciembre \
         de cada año:\n\
         • Hasta 5 años: 14 días.\n\
         • Más de 5 años: 21 días.\n\
         • Más de 10 años: 28 días.\n\
         • Más de 20 años: 35 días.\n\
         Ley de Contrato de Trabajo, art. 150.",
    ),
];

/// Every `(code, description)` of `tenant` that has one, by code.
async fn described(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT code, policy_description FROM leave_types \
         WHERE tenant_id = $1 AND policy_description IS NOT NULL ORDER BY code",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn expected() -> Vec<(String, String)> {
    SEEDED
        .iter()
        .map(|(code, text)| ((*code).to_owned(), (*text).to_owned()))
        .collect()
}

/// Writes `text` as the description of `code` in the demo company.
async fn write(pool: &sqlx::PgPool, code: &str, text: Option<&str>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE leave_types SET policy_description = $3 WHERE tenant_id = $1 AND code = $2")
        .bind(DEMO_ORG_ID)
        .bind(code)
        .bind(text)
        .execute(pool)
        .await
        .map(|_| ())
}

#[sqlx::test(migrations = "./migrations")]
async fn the_column_is_optional_text_capped_at_a_thousand_characters(pool: sqlx::PgPool) {
    let (kind, nullable): (String, String) = sqlx::query_as(
        "SELECT data_type, is_nullable FROM information_schema.columns \
         WHERE table_name = 'leave_types' AND column_name = 'policy_description'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((kind.as_str(), nullable.as_str()), ("text", "YES"));

    // Characters, not bytes: 1000 accented letters fit, 1001 do not.
    let thousand = "á".repeat(1000);
    write(&pool, "estudio", Some(&thousand)).await.unwrap();
    let error = write(&pool, "estudio", Some(&format!("{thousand}a")))
        .await
        .expect_err("over 1000 characters is refused");
    assert!(error.to_string().contains("check"), "{error}");
    write(&pool, "estudio", None).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn only_four_types_get_a_description_in_old_and_new_companies(pool: sqlx::PgPool) {
    assert_eq!(described(&pool, DEMO_ORG_ID).await, expected());

    let tenant: Uuid = sqlx::query_scalar(
        "INSERT INTO organizations (name, slug) VALUES ('Org B 0027', 'org-b-0027') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(described(&pool, tenant).await, expected());
}

#[sqlx::test(migrations = "./migrations")]
async fn seeding_again_never_overwrites_a_written_text(pool: sqlx::PgPool) {
    write(&pool, "vacaciones", Some("Texto de RR.HH."))
        .await
        .unwrap();
    write(&pool, "paternidad", None).await.unwrap();
    sqlx::query("SELECT nexo_seed_leave_type_descriptions($1)")
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
    let mut wanted = expected();
    for (code, text) in &mut wanted {
        if code == "vacaciones" {
            *text = "Texto de RR.HH.".to_owned();
        }
    }
    assert_eq!(described(&pool, DEMO_ORG_ID).await, wanted);
}

#[sqlx::test(migrations = false)]
async fn migration_0027_over_a_database_at_0026_describes_the_four(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 26) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
    }
    let before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_types")
        .fetch_one(&pool)
        .await
        .unwrap();
    let m27 = migrator.iter().find(|m| m.version == 27).expect("0027");
    sqlx::raw_sql(&m27.sql).execute(&pool).await.unwrap();
    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_types")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, before, "no type is added or removed");
    assert_eq!(described(&pool, DEMO_ORG_ID).await, expected());
}

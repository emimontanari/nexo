//! Áreas and Puestos on the database (S5 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T5): who reads and writes them,
//! every rule and its message with nothing written by a refusal, the
//! rename of a position reaching every legajo with it, the delete refused
//! while something uses the entry, and the position a legajo stores. The
//! HTTP boundary is proven in `crate::router` (`catalog_http`); the
//! migration in `super::migration_0041_tests`.

use uuid::Uuid;

use super::catalog::ssr::{self, resolve_location, resolve_position, EntryChoice};
use super::catalog::{
    check, check_description, check_name, in_use_text, normalize, Catalog, Entry, EntryInput, Kind,
    AREA_NAME_REQUIRED, AREA_NOT_FOUND, DENIED, DESCRIPTION_TOO_LONG, NAME_TOO_LONG,
    POSITION_NAME_REQUIRED, POSITION_NOT_CHOSEN, POSITION_NOT_FOUND,
};
use super::tests::{account, other_company};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

fn refusal<T: std::fmt::Debug>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    crate::attendance::clock::refusal_text(&result.expect_err("refused"))
}

fn input(name: &str, description: &str) -> EntryInput {
    EntryInput {
        name: name.into(),
        description: description.into(),
    }
}

fn entry(id: Uuid, name: &str, description: Option<&str>, people: u64) -> Entry {
    Entry {
        id,
        name: name.into(),
        description: description.map(str::to_owned),
        people,
        rules: 0,
        posts: 0,
    }
}

/// Everything stored of both lists of `tenant`, and the position and its
/// text of every legajo of `tenant`: a refusal leaves all of it as it was.
async fn snapshot(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'area', id, name, description, max_absent) FROM departments \
         WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'puesto', id, name, description) FROM positions \
         WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'legajo', id, department_id, position_id, position) \
         FROM employees WHERE tenant_id = $1 \
         ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// A legajo of `tenant` in `area`, with position `position` (a name, as
/// any client that writes it as text sends it).
async fn legajo(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    area: Option<Uuid>,
    position: &str,
) -> Uuid {
    let input = crate::employees::EmployeeInput {
        first_name: "Ana".into(),
        last_name: "Prueba".into(),
        email: email.into(),
        position: position.into(),
        department_id: area.map(|id| id.to_string()),
        hire_date: "2024-03-01".into(),
        ..Default::default()
    };
    crate::employees::ssr::save(pool, tenant, None, &input)
        .await
        .unwrap()
}

/// The position and the text legajo `id` stores.
async fn position_of(pool: &sqlx::PgPool, id: Uuid) -> (Option<Uuid>, String) {
    sqlx::query_as("SELECT position_id, position FROM employees WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn admin(pool: &sqlx::PgPool) -> AuthUser {
    account(pool, DEMO_ORG_ID, "rrhh@nexo.test", Role::Admin).await
}

async fn create(pool: &sqlx::PgPool, actor: &AuthUser, kind: Kind, name: &str) -> Entry {
    ssr::save(pool, actor, kind, None, &input(name, ""))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------------
// The rules
// ---------------------------------------------------------------------------

#[test]
fn a_name_is_normalized_and_holds_one_to_sixty_characters() {
    assert_eq!(normalize("  Depósito \t central\n "), "Depósito central");
    assert_eq!(
        check_name(Kind::Area, " Depósito   central "),
        Ok("Depósito central".to_owned())
    );
    assert_eq!(check_name(Kind::Area, " \t "), Err(AREA_NAME_REQUIRED));
    assert_eq!(check_name(Kind::Position, ""), Err(POSITION_NAME_REQUIRED));
    let sixty = "ñ".repeat(60);
    assert_eq!(
        check_name(Kind::Position, &format!(" {sixty} ")),
        Ok(sixty.clone())
    );
    assert_eq!(
        check_name(Kind::Position, &format!("{sixty}a")),
        Err(NAME_TOO_LONG)
    );
    // The description: optional, trimmed, up to 100 characters.
    assert_eq!(check_description("   "), Ok(None));
    let hundred = "é".repeat(100);
    assert_eq!(
        check_description(&format!(" {hundred} ")),
        Ok(Some(hundred.clone()))
    );
    assert_eq!(
        check_description(&format!("{hundred}a")),
        Err(DESCRIPTION_TOO_LONG)
    );
    // Name first.
    assert_eq!(
        check(Kind::Area, &input("", &"x".repeat(101))),
        Err(AREA_NAME_REQUIRED)
    );
    assert_eq!(
        Kind::Area.taken("Depósito"),
        "Ya existe un área llamada «Depósito»."
    );
    assert_eq!(
        Kind::Position.taken("Cajero"),
        "Ya existe un puesto llamado «Cajero»."
    );
}

#[test]
fn what_uses_an_entry_is_named_before_it_can_go() {
    let mut deposito = entry(Uuid::nil(), "Depósito", None, 19);
    deposito.rules = 1;
    // The design's message.
    assert_eq!(
        in_use_text(Kind::Area, &deposito).as_deref(),
        Some(
            "Tiene 19 personas asignadas. Pasalas a otra área desde su perfil y volvé a \
             intentarlo. Las reglas de aprobación que usan Depósito también tienen que cambiar \
             de área."
        )
    );
    let one = entry(Uuid::nil(), "Calidad", None, 1);
    assert_eq!(
        in_use_text(Kind::Area, &one).as_deref(),
        Some("Tiene 1 persona asignada. Pasala a otra área desde su perfil y volvé a intentarlo.")
    );
    let mut rules_only = entry(Uuid::nil(), "Calidad", None, 0);
    rules_only.rules = 2;
    assert_eq!(
        in_use_text(Kind::Area, &rules_only).as_deref(),
        Some(
            "Las reglas de aprobación de Vacaciones › Políticas que usan Calidad tienen que \
             cambiar de área antes."
        )
    );
    let mut posts = entry(Uuid::nil(), "Calidad", None, 0);
    posts.posts = 3;
    assert_eq!(
        in_use_text(Kind::Area, &posts).as_deref(),
        Some("Hay 3 publicaciones del Muro o de Noticias dirigidas a Calidad.")
    );
    posts.posts = 1;
    assert_eq!(
        in_use_text(Kind::Area, &posts).as_deref(),
        Some("Hay 1 publicación del Muro o de Noticias dirigida a Calidad.")
    );
    // A position and a sede say theirs too (T5 of
    // `odd/tasks/segmentacion.md`), after their people.
    posts.people = 2;
    assert_eq!(
        in_use_text(Kind::Position, &posts).as_deref(),
        Some(
            "Lo tienen 2 personas. Cambiales el puesto desde su perfil y volvé a intentarlo. \
             Hay 1 publicación del Muro o de Noticias dirigida a Calidad."
        )
    );
    posts.people = 0;
    posts.posts = 2;
    assert_eq!(
        in_use_text(Kind::Location, &posts).as_deref(),
        Some("Hay 2 publicaciones del Muro o de Noticias dirigidas a Calidad.")
    );
    assert_eq!(
        in_use_text(Kind::Area, &entry(Uuid::nil(), "Calidad", None, 0)),
        None
    );
    assert_eq!(
        in_use_text(Kind::Position, &entry(Uuid::nil(), "Cajero", None, 12)).as_deref(),
        Some("Lo tienen 12 personas. Cambiales el puesto desde su perfil y volvé a intentarlo.")
    );
    assert_eq!(
        in_use_text(Kind::Position, &entry(Uuid::nil(), "Cajero", None, 1)).as_deref(),
        Some("Lo tiene 1 persona. Cambiale el puesto desde su perfil y volvé a intentarlo.")
    );
    assert_eq!(
        in_use_text(Kind::Location, &entry(Uuid::nil(), "Rosario", None, 7)).as_deref(),
        Some(
            "Tiene 7 personas asignadas. Pasalas a otra sede desde su perfil y volvé a \
             intentarlo."
        )
    );
    assert_eq!(
        in_use_text(Kind::Location, &entry(Uuid::nil(), "Rosario", None, 0)),
        None
    );
    assert_eq!(
        in_use_text(Kind::Position, &entry(Uuid::nil(), "Cajero", None, 0)),
        None
    );
}

// ---------------------------------------------------------------------------
// Who
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn only_rrhh_reads_and_writes_and_only_its_company(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let other = other_company(&pool).await;
    let other_admin = account(&pool, other, "rrhh@otra.test", Role::Admin).await;
    let deposito = create(&pool, &admin, Kind::Area, "Depósito").await;
    let cajero = create(&pool, &admin, Kind::Position, "Cajero").await;
    let theirs = create(&pool, &other_admin, Kind::Area, "Ajena").await;

    // Each company reads its own lists.
    let names = |catalog: Catalog| -> Vec<String> {
        catalog
            .entries
            .into_iter()
            .map(|entry| entry.name)
            .collect()
    };
    assert_eq!(
        names(ssr::list(&pool, &admin, Kind::Area).await.unwrap()),
        ["Depósito"]
    );
    assert_eq!(
        names(ssr::list(&pool, &other_admin, Kind::Area).await.unwrap()),
        ["Ajena"]
    );
    assert!(names(
        ssr::list(&pool, &other_admin, Kind::Position)
            .await
            .unwrap()
    )
    .is_empty());

    // A leader or an employee: nothing read, nothing written.
    let demo_before = snapshot(&pool, DEMO_ORG_ID).await;
    for role in [Role::Leader, Role::Employee] {
        let user = account(&pool, DEMO_ORG_ID, &format!("{role:?}@nexo.test"), role).await;
        for kind in Kind::ALL {
            assert_eq!(
                refusal(ssr::list(&pool, &user, kind).await),
                DENIED,
                "{role:?}"
            );
            assert_eq!(
                refusal(ssr::save(&pool, &user, kind, None, &input("Nueva", "")).await),
                DENIED
            );
        }
        assert_eq!(
            refusal(
                ssr::save(
                    &pool,
                    &user,
                    Kind::Area,
                    Some(deposito.id),
                    &input("Otra", "")
                )
                .await
            ),
            DENIED
        );
        assert_eq!(
            refusal(ssr::delete(&pool, &user, Kind::Position, cajero.id).await),
            DENIED
        );
    }
    assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, demo_before);

    // Another company's id is refused like one that does not exist, and
    // nothing of either company changes.
    let other_before = snapshot(&pool, other).await;
    for id in [deposito.id, Uuid::new_v4()] {
        assert_eq!(
            refusal(ssr::save(&pool, &other_admin, Kind::Area, Some(id), &input("X", "")).await),
            AREA_NOT_FOUND
        );
        assert_eq!(
            refusal(ssr::delete(&pool, &other_admin, Kind::Area, id).await),
            AREA_NOT_FOUND
        );
    }
    assert_eq!(
        refusal(ssr::delete(&pool, &admin, Kind::Area, theirs.id).await),
        AREA_NOT_FOUND
    );
    assert_eq!(
        refusal(ssr::delete(&pool, &other_admin, Kind::Position, cajero.id).await),
        POSITION_NOT_FOUND
    );
    assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, demo_before);
    assert_eq!(snapshot(&pool, other).await, other_before);
    // The same name is free in another company.
    create(&pool, &other_admin, Kind::Area, "Depósito").await;
}

// ---------------------------------------------------------------------------
// Create, rename, describe
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn each_refusal_leaves_both_lists_as_they_were(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let deposito = create(&pool, &admin, Kind::Area, "Depósito").await;
    create(&pool, &admin, Kind::Area, "Atención").await;
    let cajero = create(&pool, &admin, Kind::Position, "Cajero de turno").await;
    create(&pool, &admin, Kind::Position, "Repositor").await;
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let cases: Vec<(Kind, Option<Uuid>, EntryInput, String)> = vec![
        (Kind::Area, None, input("  ", ""), AREA_NAME_REQUIRED.into()),
        (
            Kind::Position,
            None,
            input("", ""),
            POSITION_NAME_REQUIRED.into(),
        ),
        (
            Kind::Area,
            None,
            input(&"a".repeat(61), ""),
            NAME_TOO_LONG.into(),
        ),
        (
            Kind::Area,
            None,
            input("Calidad", &"d".repeat(101)),
            DESCRIPTION_TOO_LONG.into(),
        ),
        // Taken, ignoring case and blanks, named as it is stored.
        (
            Kind::Area,
            None,
            input("  depósito ", ""),
            "Ya existe un área llamada «Depósito».".into(),
        ),
        (
            Kind::Area,
            Some(deposito.id),
            input("ATENCIÓN", ""),
            "Ya existe un área llamada «Atención».".into(),
        ),
        (
            Kind::Position,
            None,
            input("cajero   DE turno", ""),
            "Ya existe un puesto llamado «Cajero de turno».".into(),
        ),
        (
            Kind::Position,
            Some(cajero.id),
            input("repositor", ""),
            "Ya existe un puesto llamado «Repositor».".into(),
        ),
        (
            Kind::Position,
            Some(Uuid::new_v4()),
            input("Nuevo", ""),
            POSITION_NOT_FOUND.into(),
        ),
    ];
    for (kind, id, input, message) in cases {
        assert_eq!(
            refusal(ssr::save(&pool, &admin, kind, id, &input).await),
            message,
            "{kind:?} {input:?}"
        );
        assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, before, "{input:?}");
    }
    // Its own name in another case is no clash: the rename lands.
    let renamed = ssr::save(
        &pool,
        &admin,
        Kind::Area,
        Some(deposito.id),
        &input("DEPÓSITO", ""),
    )
    .await
    .unwrap();
    assert_eq!(renamed.name, "DEPÓSITO");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_area_is_created_renamed_and_described(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let created = ssr::save(
        &pool,
        &admin,
        Kind::Area,
        None,
        &input("  Depósito   central ", "  Recepción y guarda.  "),
    )
    .await
    .unwrap();
    assert_eq!(
        created,
        entry(
            created.id,
            "Depósito central",
            Some("Recepción y guarda."),
            0
        )
    );
    let ana = legajo(
        &pool,
        DEMO_ORG_ID,
        "ana@nexo.test",
        Some(created.id),
        "Repositor",
    )
    .await;
    legajo(&pool, DEMO_ORG_ID, "bruno@nexo.test", None, "Repositor").await;
    let max_absent: Option<i32> = Some(3);
    sqlx::query("UPDATE departments SET max_absent = $2 WHERE id = $1")
        .bind(created.id)
        .bind(max_absent)
        .execute(&pool)
        .await
        .unwrap();

    let renamed = ssr::save(
        &pool,
        &admin,
        Kind::Area,
        Some(created.id),
        &input("Depósito", ""),
    )
    .await
    .unwrap();
    assert_eq!(renamed, entry(created.id, "Depósito", None, 1));
    // The people stay in it, and what Vacaciones › Políticas edits stays.
    let (area, cap): (Option<Uuid>, Option<i32>) = sqlx::query_as(
        "SELECT e.department_id, d.max_absent FROM employees e \
         JOIN departments d ON d.id = e.department_id WHERE e.id = $1",
    )
    .bind(ana)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((area, cap), (Some(created.id), max_absent));
    // The list: by name, with its people and those without an área.
    let list = ssr::list(&pool, &admin, Kind::Area).await.unwrap();
    assert_eq!(list.entries, [renamed]);
    assert_eq!(list.without, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn renaming_a_position_renames_it_for_everybody_with_it(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let other = other_company(&pool).await;
    let ana = legajo(&pool, DEMO_ORG_ID, "ana@nexo.test", None, "Cajero").await;
    let bruno = legajo(&pool, DEMO_ORG_ID, "bruno@nexo.test", None, "cajero ").await;
    let ciro = legajo(&pool, DEMO_ORG_ID, "ciro@nexo.test", None, "Repositor").await;
    let dora = legajo(&pool, DEMO_ORG_ID, "dora@nexo.test", None, "").await;
    let zoe = legajo(&pool, other, "zoe@otra.test", None, "Cajero").await;
    let (cajero, text) = position_of(&pool, ana).await;
    let cajero = cajero.expect("a position");
    assert_eq!(text, "Cajero");
    assert_eq!(
        position_of(&pool, bruno).await,
        (Some(cajero), "Cajero".into())
    );
    assert_eq!(position_of(&pool, dora).await, (None, String::new()));
    let zoe_before = position_of(&pool, zoe).await;

    let renamed = ssr::save(
        &pool,
        &admin,
        Kind::Position,
        Some(cajero),
        &input("Cajera o cajero", "Atiende la caja."),
    )
    .await
    .unwrap();
    assert_eq!(
        renamed,
        entry(cajero, "Cajera o cajero", Some("Atiende la caja."), 2)
    );
    for id in [ana, bruno] {
        assert_eq!(
            position_of(&pool, id).await,
            (Some(cajero), "Cajera o cajero".into())
        );
    }
    // Nobody else's text moves, in this company or another.
    assert_eq!(position_of(&pool, ciro).await.1, "Repositor");
    assert_eq!(position_of(&pool, dora).await, (None, String::new()));
    assert_eq!(position_of(&pool, zoe).await, zoe_before);
    // The legajo form and the users list read the new name.
    let shown = crate::employees::ssr::get_in_tenant(&pool, DEMO_ORG_ID, ana)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(shown.position, "Cajera o cajero");
    let list = ssr::list(&pool, &admin, Kind::Position).await.unwrap();
    let names: Vec<(&str, u64)> = list
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.people))
        .collect();
    assert_eq!(names, [("Cajera o cajero", 2), ("Repositor", 1)]);
    assert_eq!(list.without, 1);
}

// ---------------------------------------------------------------------------
// Delete
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn nothing_in_use_is_deleted_and_nothing_cascades(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let deposito = create(&pool, &admin, Kind::Area, "Depósito").await;
    let calidad = create(&pool, &admin, Kind::Area, "Calidad").await;
    let noticias = create(&pool, &admin, Kind::Area, "Prensa").await;
    let vacia = create(&pool, &admin, Kind::Area, "Vacía").await;
    let ana = legajo(
        &pool,
        DEMO_ORG_ID,
        "ana@nexo.test",
        Some(deposito.id),
        "Cajero",
    )
    .await;
    legajo(
        &pool,
        DEMO_ORG_ID,
        "bruno@nexo.test",
        Some(deposito.id),
        "Cajero",
    )
    .await;
    // An approval rule names Depósito and Calidad; a publication is
    // addressed to Prensa.
    for area in [deposito.id, calidad.id] {
        sqlx::query(
            "INSERT INTO leave_approver_rules (tenant_id, scope, department_id, approver_user_id) \
             VALUES ($1, 'department', $2, $3)",
        )
        .bind(DEMO_ORG_ID)
        .bind(area)
        .bind(admin.id)
        .execute(&pool)
        .await
        .unwrap();
    }
    let cajero = position_of(&pool, ana).await.0.unwrap();
    let vacante = create(&pool, &admin, Kind::Position, "Vacante").await;
    // To a position and to a sede too, alone or among others.
    let gerente = create(&pool, &admin, Kind::Position, "Gerente").await;
    let rosario = create(&pool, &admin, Kind::Location, "Rosario").await;
    for (department, position, location) in [
        (Some(noticias.id), None, None),
        (None, Some(gerente.id), None),
        (None, Some(gerente.id), Some(rosario.id)),
    ] {
        sqlx::query(
            "WITH a AS (INSERT INTO audiences (tenant_id) VALUES ($1) RETURNING id), \
                  v AS (INSERT INTO audience_values \
                            (tenant_id, audience_id, department_id, position_id, location_id) \
                        SELECT $1, a.id, c.d, c.p, c.l FROM a, \
                               (VALUES ($3::uuid, NULL::uuid, NULL::uuid), \
                                       (NULL, $4::uuid, NULL), \
                                       (NULL, NULL, $5::uuid)) c (d, p, l) \
                        WHERE num_nonnulls(c.d, c.p, c.l) = 1) \
             INSERT INTO posts (tenant_id, author_id, kind, title, body, audience_id) \
             SELECT $1, $2, 'news', 'Aviso', 'Texto', id FROM a",
        )
        .bind(DEMO_ORG_ID)
        .bind(ana)
        .bind(department)
        .bind(position)
        .bind(location)
        .execute(&pool)
        .await
        .unwrap();
    }

    let rules = || async {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM leave_approver_rules")
            .fetch_one(&pool)
            .await
            .unwrap();
        count
    };
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    let cases = [
        (
            Kind::Area,
            deposito.id,
            "Tiene 2 personas asignadas. Pasalas a otra área desde su perfil y volvé a \
             intentarlo. Las reglas de aprobación que usan Depósito también tienen que cambiar \
             de área.",
        ),
        (
            Kind::Area,
            calidad.id,
            "Las reglas de aprobación de Vacaciones › Políticas que usan Calidad tienen que \
             cambiar de área antes.",
        ),
        (
            Kind::Area,
            noticias.id,
            "Hay 1 publicación del Muro o de Noticias dirigida a Prensa.",
        ),
        (
            Kind::Position,
            cajero,
            "Lo tienen 2 personas. Cambiales el puesto desde su perfil y volvé a intentarlo.",
        ),
        (
            Kind::Position,
            gerente.id,
            "Hay 2 publicaciones del Muro o de Noticias dirigidas a Gerente.",
        ),
        (
            Kind::Location,
            rosario.id,
            "Hay 1 publicación del Muro o de Noticias dirigida a Rosario.",
        ),
    ];
    for (kind, id, message) in cases {
        assert_eq!(refusal(ssr::delete(&pool, &admin, kind, id).await), message);
        assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, before, "{message}");
        assert_eq!(rules().await, 2, "no rule goes with it");
    }
    // The list says what each one has, so the page knows before asking.
    let areas = ssr::list(&pool, &admin, Kind::Area).await.unwrap();
    let uses: Vec<(&str, u64, u64, u64)> = areas
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.people, entry.rules, entry.posts))
        .collect();
    assert_eq!(
        uses,
        [
            ("Calidad", 0, 1, 0),
            ("Depósito", 2, 1, 0),
            ("Prensa", 0, 0, 1),
            ("Vacía", 0, 0, 0),
        ]
    );

    // What nothing uses goes, and only it.
    ssr::delete(&pool, &admin, Kind::Area, vacia.id)
        .await
        .unwrap();
    ssr::delete(&pool, &admin, Kind::Position, vacante.id)
        .await
        .unwrap();
    let after = snapshot(&pool, DEMO_ORG_ID).await;
    let gone: Vec<&String> = before.iter().filter(|row| !after.contains(row)).collect();
    assert_eq!(gone.len(), 2, "{gone:?}");
    assert!(gone
        .iter()
        .all(|row| row.contains("Vacía") || row.contains("Vacante")));
    assert_eq!(
        refusal(ssr::delete(&pool, &admin, Kind::Area, vacia.id).await),
        AREA_NOT_FOUND
    );
    // Once nobody has it, a position goes too.
    for email in ["ana@nexo.test", "bruno@nexo.test"] {
        sqlx::query("UPDATE employees SET position_id = NULL, position = '' WHERE email = $1")
            .bind(email)
            .execute(&pool)
            .await
            .unwrap();
    }
    ssr::delete(&pool, &admin, Kind::Position, cajero)
        .await
        .unwrap();
}

// ---------------------------------------------------------------------------
// The position of a legajo
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_legajo_stores_the_chosen_position_and_shows_its_name(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let other = other_company(&pool).await;
    let other_admin = account(&pool, other, "rrhh@otra.test", Role::Admin).await;
    let cajero = create(&pool, &admin, Kind::Position, "Cajero").await;
    let ajeno = create(&pool, &other_admin, Kind::Position, "Ajeno").await;
    let ana = legajo(&pool, DEMO_ORG_ID, "ana@nexo.test", None, "").await;
    let base = crate::employees::EmployeeInput::from_employee(
        &crate::employees::ssr::get_in_tenant(&pool, DEMO_ORG_ID, ana)
            .await
            .unwrap()
            .unwrap(),
    );
    let save = |chosen: &'static str| {
        let pool = pool.clone();
        let base = base.clone();
        async move {
            crate::employees::ssr::save_legajo(
                &pool,
                DEMO_ORG_ID,
                Some(ana),
                &base,
                None,
                crate::employees::ssr::Chosen {
                    position_id: Some(chosen),
                    ..Default::default()
                },
            )
            .await
        }
    };
    // Chosen from the list: its id and its name.
    let chosen: &'static str = Box::leak(cajero.id.to_string().into_boxed_str());
    save(chosen).await.unwrap();
    assert_eq!(
        position_of(&pool, ana).await,
        (Some(cajero.id), "Cajero".into())
    );
    // Another company's position, or an id that is none: refused, the
    // legajo as it was.
    let foreign: &'static str = Box::leak(ajeno.id.to_string().into_boxed_str());
    let before = snapshot(&pool, DEMO_ORG_ID).await;
    for bad in [
        foreign,
        "no-es-un-id",
        "00000000-0000-0000-0000-000000000001",
    ] {
        assert_eq!(refusal(save(bad).await), POSITION_NOT_CHOSEN, "{bad}");
        assert_eq!(snapshot(&pool, DEMO_ORG_ID).await, before, "{bad}");
    }
    // None: no position, no text.
    save("").await.unwrap();
    assert_eq!(position_of(&pool, ana).await, (None, String::new()));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_position_written_as_text_is_the_one_of_the_list(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let cajero = create(&pool, &admin, Kind::Position, "Cajero").await;
    let mut tx = pool.begin().await.unwrap();
    // A name of the list, in any case and with any blanks: that one.
    assert_eq!(
        resolve_position(&mut tx, DEMO_ORG_ID, EntryChoice::Named("  CAJERO "))
            .await
            .unwrap(),
        (Some(cajero.id), "Cajero".to_owned())
    );
    // Blank: none.
    assert_eq!(
        resolve_position(&mut tx, DEMO_ORG_ID, EntryChoice::Named(" "))
            .await
            .unwrap(),
        (None, String::new())
    );
    // Any other joins the list, normalized, once.
    let (new, name) = resolve_position(
        &mut tx,
        DEMO_ORG_ID,
        EntryChoice::Named(" Jefa  de depósito "),
    )
    .await
    .unwrap();
    assert_eq!(name, "Jefa de depósito");
    assert_eq!(
        resolve_position(&mut tx, DEMO_ORG_ID, EntryChoice::Named("jefa de depósito"))
            .await
            .unwrap(),
        (new, "Jefa de depósito".to_owned())
    );
    // Too long to join the list: refused.
    assert_eq!(
        refusal(resolve_position(&mut tx, DEMO_ORG_ID, EntryChoice::Named(&"x".repeat(61))).await),
        NAME_TOO_LONG
    );
    tx.commit().await.unwrap();
    let list = ssr::list(&pool, &admin, Kind::Position).await.unwrap();
    let names: Vec<&str> = list
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["Cajero", "Jefa de depósito"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sede_written_as_text_is_the_one_of_the_list(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let rosario = create(&pool, &admin, Kind::Location, "Rosario").await;
    let mut tx = pool.begin().await.unwrap();
    // A name of the list, in any case and with any blanks: that one.
    assert_eq!(
        resolve_location(&mut tx, DEMO_ORG_ID, EntryChoice::Named("  ROSARIO "))
            .await
            .unwrap(),
        (Some(rosario.id), Some("Rosario".to_owned()))
    );
    // Blank: none, and no text either.
    assert_eq!(
        resolve_location(&mut tx, DEMO_ORG_ID, EntryChoice::Named(" "))
            .await
            .unwrap(),
        (None, None)
    );
    // Any other joins the list, normalized.
    let (new, name) =
        resolve_location(&mut tx, DEMO_ORG_ID, EntryChoice::Named(" Casa   central "))
            .await
            .unwrap();
    assert!(new.is_some());
    assert_eq!(name.as_deref(), Some("Casa central"));
    // Too long to join the list: refused.
    assert_eq!(
        refusal(resolve_location(&mut tx, DEMO_ORG_ID, EntryChoice::Named(&"x".repeat(61))).await),
        NAME_TOO_LONG
    );
    tx.commit().await.unwrap();
    let list = ssr::list(&pool, &admin, Kind::Location).await.unwrap();
    let names: Vec<&str> = list
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["Casa central", "Rosario"]);
}

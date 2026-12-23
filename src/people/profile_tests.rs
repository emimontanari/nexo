//! The public profile on the database (T3 of `odd/tasks/personas.md`; S2,
//! S6 and S11): the projection only (the birthday as day and month, never
//! the year), the missing data, the direct manager while active, the same
//! answer for every person one may not see, one's own profile, the
//! seniority in the company's day, and who may read it. Through HTTP (the
//! page and the serialized answer) in
//! `crate::router::tests::public_profile_http`.

use chrono::{DateTime, Utc};
use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::profile::ssr::profile_at;
use super::profile::{Birthday, Manager, PublicProfile};
use super::tests::{company, person};
use crate::auth::{AuthUser, Role};
use crate::permissions::roles::DENIED;
use crate::permissions::ssr::resolve;
use crate::tenant::DEMO_ORG_ID;

/// 22/12/2026 at noon in Buenos Aires.
fn now() -> DateTime<Utc> {
    "2026-12-22T15:00:00Z".parse().unwrap()
}

fn caller(tenant: Uuid, role: Role, legajo: Option<Uuid>) -> AuthUser {
    AuthUser {
        id: Uuid::new_v4(),
        tenant_id: tenant,
        email: "quien@nexo.test".into(),
        role,
        employee_id: legajo,
        employee_full_name: None,
    }
}

fn admin() -> AuthUser {
    caller(DEMO_ORG_ID, Role::Admin, None)
}

async fn read_at(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    id: &str,
    at: DateTime<Utc>,
) -> Result<Option<PublicProfile>, ServerFnError> {
    let grants = resolve(pool, user).await.unwrap();
    profile_at(pool, user, &grants, id, at).await
}

async fn read(pool: &sqlx::PgPool, user: &AuthUser, id: Uuid) -> Option<PublicProfile> {
    read_at(pool, user, &id.to_string(), now()).await.unwrap()
}

async fn sql(pool: &sqlx::PgPool, statement: &str, id: Uuid) {
    sqlx::query(statement).bind(id).execute(pool).await.unwrap();
}

/// Camila (Diseñadora UX of Tecnología, born 14/07/1990, hired 17/05/2023
/// in "Sede Centro") reporting to Lucas.
async fn camila_and_her_boss(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    let boss = person(
        pool,
        DEMO_ORG_ID,
        "Lucas",
        "Ferreyra",
        "lucas@nexo.test",
        "2018-10-15",
    )
    .await;
    let camila = person(
        pool,
        DEMO_ORG_ID,
        "Camila",
        "González",
        "camila@nexo.test",
        "2023-05-17",
    )
    .await;
    let tech: Uuid = sqlx::query_scalar(
        "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Tecnología') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE employees SET manager_id = $1, department_id = $2, position = 'Diseñadora UX' \
         WHERE id = $3",
    )
    .bind(boss)
    .bind(tech)
    .bind(camila)
    .execute(pool)
    .await
    .unwrap();
    (camila, boss)
}

#[sqlx::test(migrations = "./migrations")]
async fn the_profile_carries_the_public_projection_and_never_the_year(pool: sqlx::PgPool) {
    let (camila, boss) = camila_and_her_boss(&pool).await;
    let profile = read(&pool, &admin(), camila).await.expect("found");
    assert_eq!(
        profile,
        PublicProfile {
            id: camila,
            first_name: "Camila".into(),
            last_name: "González".into(),
            position: "Diseñadora UX".into(),
            area: Some("Tecnología".into()),
            manager: Some(Manager {
                id: boss,
                first_name: "Lucas".into(),
                last_name: "Ferreyra".into(),
            }),
            site: Some("Sede Centro".into()),
            email: "camila@nexo.test".into(),
            hire_date: chrono::NaiveDate::from_ymd_opt(2023, 5, 17).unwrap(),
            seniority: "3 años en la organización".into(),
            birthday: Some(Birthday { day: 14, month: 7 }),
            own: false,
        }
    );
    let value = leptos::serde_json::to_value(&profile).unwrap();
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "area",
            "birthday",
            "email",
            "first_name",
            "hire_date",
            "id",
            "last_name",
            "manager",
            "own",
            "position",
            "seniority",
            "site"
        ]
    );
    let text = leptos::serde_json::to_string(&profile).unwrap();
    for absent in [
        "1990",
        "5555",
        "phone",
        "birth_date",
        "status",
        "role",
        "user",
        "account",
    ] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_birthday_on_29_february_keeps_its_day(pool: sqlx::PgPool) {
    let leap = person(
        &pool,
        DEMO_ORG_ID,
        "Bisiesta",
        "Prueba",
        "bisiesta@nexo.test",
        "2020-01-02",
    )
    .await;
    sql(
        &pool,
        "UPDATE employees SET birth_date = '1992-02-29' WHERE id = $1",
        leap,
    )
    .await;
    let profile = read(&pool, &admin(), leap).await.unwrap();
    assert_eq!(profile.birthday, Some(Birthday { day: 29, month: 2 }));
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_data_stays_missing(pool: sqlx::PgPool) {
    let bare = person(
        &pool,
        DEMO_ORG_ID,
        "Ramiro",
        "Ledesma",
        "ramiro@nexo.test",
        "2026-12-09",
    )
    .await;
    sql(
        &pool,
        "UPDATE employees SET birth_date = NULL, position = '', location = NULL, \
         department_id = NULL, manager_id = NULL WHERE id = $1",
        bare,
    )
    .await;
    let profile = read(&pool, &admin(), bare).await.unwrap();
    assert_eq!(profile.birthday, None);
    assert_eq!(profile.manager, None);
    assert_eq!(profile.position, "");
    assert_eq!(profile.area, None);
    assert_eq!(profile.site, None);
    assert_eq!(profile.seniority, "Menos de un año en la organización");
    // A blank sede is no sede.
    sql(
        &pool,
        "UPDATE employees SET location = '  ' WHERE id = $1",
        bare,
    )
    .await;
    assert_eq!(read(&pool, &admin(), bare).await.unwrap().site, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_manager_shows_only_while_active_and_of_the_company(pool: sqlx::PgPool) {
    let (camila, boss) = camila_and_her_boss(&pool).await;
    sql(
        &pool,
        "UPDATE employees SET status = 'inactive' WHERE id = $1",
        boss,
    )
    .await;
    assert_eq!(read(&pool, &admin(), camila).await.unwrap().manager, None);
    // A manager of another company (only a direct write could make it).
    let other = company(&pool, "otra").await;
    let stranger = person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(stranger)
        .bind(camila)
        .execute(&pool)
        .await
        .unwrap();
    let profile = read(&pool, &admin(), camila).await.unwrap();
    assert_eq!(profile.manager, None);
    assert!(!leptos::serde_json::to_string(&profile)
        .unwrap()
        .contains("Zoe"));
}

#[sqlx::test(migrations = "./migrations")]
async fn whoever_one_may_not_see_is_not_found_alike(pool: sqlx::PgPool) {
    let (camila, _) = camila_and_her_boss(&pool).await;
    let other = company(&pool, "otra").await;
    let foreign = person(&pool, other, "Zoe", "Ajena", "zoe@otra.test", "2020-01-02").await;
    let gone = person(
        &pool,
        DEMO_ORG_ID,
        "Inactiva",
        "Prueba",
        "inactiva@nexo.test",
        "2019-01-02",
    )
    .await;
    sql(
        &pool,
        "UPDATE employees SET status = 'inactive' WHERE id = $1",
        gone,
    )
    .await;
    let colab = caller(DEMO_ORG_ID, Role::Employee, Some(camila));
    for (case, id) in [
        ("unknown", Uuid::new_v4().to_string()),
        ("malformed", "no-es-un-id".to_owned()),
        ("empty", String::new()),
        ("another company", foreign.to_string()),
        ("inactive", gone.to_string()),
    ] {
        for user in [admin(), colab.clone()] {
            let answer = read_at(&pool, &user, &id, now()).await;
            assert_eq!(answer.unwrap(), None, "{case}");
        }
    }
    // The other company's own people do see her.
    let theirs = caller(other, Role::Admin, None);
    assert!(read(&pool, &theirs, foreign).await.is_some());
    assert!(read(&pool, &theirs, camila).await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn ones_own_profile_says_so(pool: sqlx::PgPool) {
    let (camila, boss) = camila_and_her_boss(&pool).await;
    let colab = caller(DEMO_ORG_ID, Role::Employee, Some(camila));
    assert!(read(&pool, &colab, camila).await.unwrap().own);
    assert!(!read(&pool, &colab, boss).await.unwrap().own);
    assert!(!read(&pool, &admin(), camila).await.unwrap().own);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_seniority_counts_in_the_companys_day(pool: sqlx::PgPool) {
    let hired = person(
        &pool,
        DEMO_ORG_ID,
        "Ana",
        "Prueba",
        "ana@nexo.test",
        "2025-05-17",
    )
    .await;
    let id = hired.to_string();
    // 17/05/2026 at 02:00 UTC is still the 16th in Buenos Aires.
    let before: DateTime<Utc> = "2026-05-17T02:00:00Z".parse().unwrap();
    let after: DateTime<Utc> = "2026-05-17T03:00:00Z".parse().unwrap();
    let seniority = |at| {
        let pool = pool.clone();
        let id = id.clone();
        async move {
            read_at(&pool, &admin(), &id, at)
                .await
                .unwrap()
                .unwrap()
                .seniority
        }
    };
    assert_eq!(
        seniority(before).await,
        "Menos de un año en la organización"
    );
    assert_eq!(seniority(after).await, "1 año en la organización");
    sql(
        &pool,
        "UPDATE organizations SET time_zone = 'UTC' WHERE id = $1",
        DEMO_ORG_ID,
    )
    .await;
    assert_eq!(seniority(before).await, "1 año en la organización");
}

#[sqlx::test(migrations = "./migrations")]
async fn who_reads_a_profile(pool: sqlx::PgPool) {
    let (camila, boss) = camila_and_her_boss(&pool).await;
    let callers = [
        ("Administrador", admin()),
        ("Líder", caller(DEMO_ORG_ID, Role::Employee, Some(boss))),
        (
            "Colaborador",
            caller(DEMO_ORG_ID, Role::Employee, Some(camila)),
        ),
        ("sin legajo", caller(DEMO_ORG_ID, Role::Employee, None)),
    ];
    for (who, user) in &callers {
        assert!(read(&pool, user, boss).await.is_some(), "{who}");
    }
    sql(
        &pool,
        "DELETE FROM role_permissions WHERE tenant_id = $1 \
         AND role = 'collaborator' AND permission = 'usuarios.ver_directorio'",
        DEMO_ORG_ID,
    )
    .await;
    for (who, user) in &callers {
        let answer = read_at(&pool, user, &boss.to_string(), now()).await;
        if *who == "Administrador" {
            assert!(answer.unwrap().is_some(), "{who}");
        } else {
            let text = crate::attendance::clock::refusal_text(&answer.expect_err(who));
            assert_eq!(text, DENIED, "{who}");
        }
        // Refused before anything is looked up: the same for nobody.
        let nobody = read_at(&pool, user, &Uuid::new_v4().to_string(), now()).await;
        assert_eq!(nobody.is_ok(), *who == "Administrador", "{who}");
    }
}

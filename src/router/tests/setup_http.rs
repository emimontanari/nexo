//! `nexo setup` (T3 of `odd/tasks/piloto.md`): from a database with only
//! its migrations to an administrator signed in through the link the
//! command prints, and every way it refuses. Every instant is fixed.

use super::access_http::{choose, page_at, signs_in};
use super::*;
use crate::auth::{AuthUser, Role};
use crate::employees::access::ssr::invite_at;
use crate::employees::users_tests::{at, NOW};
use crate::permissions::{roles::ssr::add_admin, ssr::resolve};
use crate::setup::{self, Command, NewCompany};
use chrono::{DateTime, Duration as Span, Utc};

const ANA: &str = "ana.ruiz@acme.test";

fn acme() -> NewCompany {
    NewCompany {
        company: " Acme SA ".into(),
        first_name: " Ana ".into(),
        last_name: "Ruiz".into(),
        email: "  Ana.Ruiz@Acme.TEST ".into(),
        time_zone: Some("America/Lima".into()),
    }
}

/// Runs the command at `now`, without a public address.
async fn run(pool: &sqlx::PgPool, command: Command, now: DateTime<Utc>) -> Result<String, String> {
    setup::run(pool, command, None, now).await
}

/// The path of the only link in `output`.
fn link_in(output: &str) -> &str {
    assert_eq!(output.matches("/invitacion/").count(), 1, "{output}");
    let at = output.find("/invitacion/").unwrap();
    let path = output[at..].split_whitespace().next().unwrap();
    assert_eq!(path.len(), "/invitacion/".len() + 64, "{path}");
    path
}

/// Everything the command writes, to tell that it wrote nothing.
async fn stored(pool: &sqlx::PgPool) -> Vec<Option<String>> {
    let mut rows = Vec::new();
    for table in [
        "organizations",
        "employees",
        "users",
        "access_links",
        "positions",
        "locations",
        "role_changes",
        "leave_policy_changes",
    ] {
        let query = format!(
            "SELECT string_agg(to_jsonb(t)::text, ',' ORDER BY to_jsonb(t)::text) FROM {table} t"
        );
        rows.push(sqlx::query_scalar(&query).fetch_one(pool).await.unwrap());
    }
    rows
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_company_gets_an_administrator_who_signs_in_with_the_link(pool: sqlx::PgPool) {
    let now = at(NOW);
    let output = run(&pool, Command::Create(acme()), now).await.unwrap();
    let path = link_in(&output).to_owned();
    for text in [
        "«Acme SA»",
        "America/Lima",
        "Ana Ruiz",
        ANA,
        "vence el 21/12/2026 a las 10:00",
        "7 días",
    ] {
        assert!(output.contains(text), "{text}: {output}");
    }

    // The only company is the row the migrations made, renamed.
    let companies: Vec<(Uuid, String, String)> =
        sqlx::query_as("SELECT id, name, time_zone FROM organizations")
            .fetch_all(&pool)
            .await
            .unwrap();
    let zone = "America/Lima".to_owned();
    assert_eq!(companies, [(DEMO_ORG_ID, "Acme SA".to_owned(), zone)]);
    // With what the migrations gave it: active leave types, holidays,
    // grants, shifts and values.
    let catalogs: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM leave_types WHERE archived_at IS NULL), \
                (SELECT COUNT(*) FROM company_holidays), \
                (SELECT COUNT(*) FROM role_permissions), \
                (SELECT COUNT(*) FROM shifts), (SELECT COUNT(*) FROM company_values)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(catalogs, (8, 36, 30, 4, 4));
    // One person, hired that day, and their account: "Sin ingresar".
    let people: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT first_name, last_name, email, status, hire_date::text FROM employees",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let ana = ["Ana", "Ruiz", ANA, "active", "2026-12-14"].map(str::to_owned);
    assert_eq!(people, [ana.into()]);
    let accounts: Vec<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT u.email, u.role, u.first_sign_in_at IS NULL, u.employee_id = e.id \
         FROM users u LEFT JOIN employees e USING (tenant_id)",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(accounts, [(ANA.into(), "admin".into(), true, true)]);
    let token = path.strip_prefix("/invitacion/").unwrap();
    let links: String = sqlx::query_scalar("SELECT to_jsonb(l)::text FROM access_links l")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!links.contains(token), "only its hash is stored: {links}");

    // The link's page, the password, and signed in.
    let app = test_router(pool.clone());
    let (status, body) = page_at(app.clone(), &path, now).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains("Hola, Ana") && body.contains("Acme SA"),
        "{body}"
    );
    let password = "nubes-de-marzo";
    assert!(!signs_in(app.clone(), ANA, password).await);
    let (status, cookie, location, body) =
        choose(app.clone(), "invitation", token, password, password, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(location.as_deref(), Some("/panel"));
    let cookie = cookie.unwrap();
    let session = cookie.strip_prefix("nexo_session=").unwrap();
    let session = session.split(';').next().unwrap();
    let (status, _, body) = page_get(app.clone(), "/admin", Some(session)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(ADMIN_SHELL_MARKER), "{body}");
    assert!(!body.contains(DENIED), "{body}");
    assert!(signs_in(app, ANA, password).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_or_failed_setup_writes_nothing(pool: sqlx::PgPool) {
    let now = at(NOW);
    let untouched = stored(&pool).await;
    let company = |company: &str| NewCompany {
        company: company.into(),
        ..acme()
    };
    let zone = |zone: &str| NewCompany {
        time_zone: Some(zone.into()),
        ..acme()
    };
    let no_name = NewCompany {
        first_name: " ".into(),
        ..acme()
    };
    let no_last_name = NewCompany {
        last_name: String::new(),
        ..acme()
    };
    let no_email = NewCompany {
        email: "ana.acme.test".into(),
        ..acme()
    };
    let names = "Nombre y apellido son obligatorios.";
    for (input, reason) in [
        (company("  "), "Escribí el nombre de la organización."),
        (
            company(&"a".repeat(81)),
            "El nombre puede tener hasta 80 caracteres.",
        ),
        (no_name, names),
        (no_last_name, names),
        (no_email, "El email no parece válido."),
        // Neither an unknown name nor an offset: what Ajustes accepts.
        (
            zone("America/Cordoba_"),
            "La zona horaria «America/Cordoba_» no existe. Tiene que ser como \
             America/Argentina/Buenos_Aires.",
        ),
        (
            zone("UTC"),
            "La zona horaria «UTC» no existe. Tiene que ser como \
             America/Argentina/Buenos_Aires.",
        ),
    ] {
        let refused = run(&pool, Command::Create(input.clone()), now).await;
        assert_eq!(refused, Err(reason.to_owned()), "{input:?}");
        assert_eq!(stored(&pool).await, untouched, "{input:?}");
    }

    // The last write fails: the company, the person and the account with
    // it are gone too.
    sqlx::raw_sql(
        "CREATE FUNCTION broken() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'disk full'; END $$; \
         CREATE TRIGGER broken BEFORE INSERT ON access_links \
         FOR EACH ROW EXECUTE FUNCTION broken()",
    )
    .execute(&pool)
    .await
    .unwrap();
    let failed = run(&pool, Command::Create(acme()), now).await.unwrap_err();
    assert!(failed.contains("disk full"), "{failed}");
    assert_eq!(stored(&pool).await, untouched);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_company_is_set_up_only_once(pool: sqlx::PgPool) {
    let now = at(NOW);
    // Two operators at once: one company, one administrator.
    let other = NewCompany {
        company: "Otra".into(),
        email: "otra@acme.test".into(),
        ..acme()
    };
    let (first, second) = tokio::join!(
        run(&pool, Command::Create(acme()), now),
        run(&pool, Command::Create(other.clone()), now),
    );
    assert_eq!(first.is_ok() as u8 + second.is_ok() as u8, 1);
    let refused = Err(setup::ALREADY_SET_UP.to_owned());
    assert!(first == refused || second == refused);

    let done = stored(&pool).await;
    for input in [acme(), other] {
        assert_eq!(run(&pool, Command::Create(input), now).await, refused);
    }
    assert_eq!(stored(&pool).await, done);
}

/// The demo data, too, are people and accounts; and a database that has
/// its company gets no demo data afterwards.
#[sqlx::test(migrations = "./migrations")]
async fn the_demo_data_and_a_company_never_mix(pool: sqlx::PgPool) {
    sqlx::query(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Sin', 'Cuenta', 'sin@acme.test', '', '2026-01-01')",
    )
    .bind(DEMO_ORG_ID)
    .execute(&pool)
    .await
    .unwrap();
    let person_only = stored(&pool).await;
    let refused = run(&pool, Command::Create(acme()), at(NOW)).await;
    assert_eq!(refused, Err(setup::ALREADY_SET_UP.to_owned()));
    assert_eq!(stored(&pool).await, person_only);

    sqlx::query("DELETE FROM employees")
        .execute(&pool)
        .await
        .unwrap();
    run(&pool, Command::Create(acme()), at(NOW)).await.unwrap();
    let done = stored(&pool).await;
    crate::seed::seed(&pool, "nexo-demo123").await.unwrap();
    assert_eq!(stored(&pool).await, done);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_link_until_the_administrator_signs_in(pool: sqlx::PgPool) {
    let now = at(NOW);
    let site = Some("https://nexo.acme.test");
    let output = setup::run(&pool, Command::Create(acme()), site, now)
        .await
        .unwrap();
    let first = link_in(&output).to_owned();
    // With the site's address, the whole link (once: `link_in`).
    let whole = format!("\nhttps://nexo.acme.test{first}\n");
    assert!(output.contains(&whole), "{output}");

    // The first one expired: only a new one works, for 7 days more.
    let later = now + Span::days(8);
    let again = || Command::Reissue(" Ana.Ruiz@acme.test ".into());
    let output = run(&pool, again(), later).await.unwrap();
    let second = link_in(&output).to_owned();
    assert!(
        output.contains("vence el 29/12/2026 a las 10:00"),
        "{output}"
    );
    let app = test_router(pool.clone());
    let (_, body) = page_at(app.clone(), &first, later).await;
    assert!(body.contains("Este enlace venció"), "{body}");
    let (_, body) = page_at(app.clone(), &second, later).await;
    assert!(body.contains("Hola, Ana"), "{body}");

    // Nobody else gets one: neither an unknown e-mail nor a person who
    // is no administrator; nor the administrator once they signed in.
    let ana = account(&pool, ANA).await;
    invite_at(&pool, &ana, "Eva", "Paz", "eva@acme.test", later)
        .await
        .unwrap();
    let before = stored(&pool).await;
    for email in ["nadie@acme.test", "eva@acme.test", ""] {
        let refused = run(&pool, Command::Reissue(email.into()), later).await;
        assert_eq!(refused, Err(setup::NOT_AN_ADMIN.to_owned()), "{email}");
    }
    assert_eq!(stored(&pool).await, before);
    let token = second.strip_prefix("/invitacion/").unwrap();
    let password = "nubes-de-marzo";
    let (status, ..) = choose(app, "invitation", token, password, password, later).await;
    assert_eq!(status, StatusCode::OK);
    let before = stored(&pool).await;
    let refused = run(&pool, again(), later).await;
    assert_eq!(
        refused,
        Err(crate::employees::access::ALREADY_SIGNED_IN.to_owned())
    );
    assert_eq!(stored(&pool).await, before);
}

/// A deactivated administrator gets no new link, whether the app
/// deactivated them (which takes the role too) or only their legajo is
/// inactive.
#[sqlx::test(migrations = "./migrations")]
async fn a_deactivated_administrator_gets_no_new_link(pool: sqlx::PgPool) {
    let now = at(NOW);
    run(&pool, Command::Create(acme()), now).await.unwrap();
    let again = || Command::Reissue(ANA.into());
    let ana = account(&pool, ANA).await;
    let legajo = ana.employee_id.unwrap();
    let deactivated = crate::employees::access::DEACTIVATED;

    set_legajo_status(&pool, legajo, "inactive").await;
    let before = stored(&pool).await;
    let refused = run(&pool, again(), now).await;
    assert_eq!(refused, Err(deactivated.to_owned()));
    assert_eq!(stored(&pool).await, before);
    set_legajo_status(&pool, legajo, "active").await;

    // Another administrator deactivates her from the app.
    let beto = invite_at(&pool, &ana, "Beto", "Soto", "beto@acme.test", now)
        .await
        .unwrap();
    let beto: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE employee_id = $1")
        .bind(beto.employee_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    add_admin(&pool, &ana, beto).await.unwrap();
    let beto = account(&pool, "beto@acme.test").await;
    crate::employees::ssr::deactivate(&pool, &beto, legajo, now.date_naive())
        .await
        .unwrap();
    let before = stored(&pool).await;
    let refused = run(&pool, again(), now).await;
    assert_eq!(refused, Err(setup::NOT_AN_ADMIN.to_owned()));
    assert_eq!(stored(&pool).await, before);
}

/// The administrator of `email` as the app knows them.
async fn account(pool: &sqlx::PgPool, email: &str) -> AuthUser {
    let (id, employee): (Uuid, Uuid) =
        sqlx::query_as("SELECT id, employee_id FROM users WHERE email = $1 AND role = 'admin'")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap();
    AuthUser {
        id,
        tenant_id: DEMO_ORG_ID,
        email: email.to_owned(),
        role: Role::Admin,
        employee_id: Some(employee),
        employee_full_name: None,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_administrator_is_the_one_the_app_makes(pool: sqlx::PgPool) {
    let now = at(NOW);
    run(&pool, Command::Create(acme()), now).await.unwrap();
    let ana = account(&pool, ANA).await;
    // Beto, invited and made an administrator by Ana from the app.
    let beto = invite_at(&pool, &ana, "Beto", "Soto", "beto@acme.test", now)
        .await
        .unwrap();
    let beto: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE employee_id = $1")
        .bind(beto.employee_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    add_admin(&pool, &ana, beto).await.unwrap();
    let beto = account(&pool, "beto@acme.test").await;

    let ana = resolve(&pool, &ana).await.unwrap();
    let beto = resolve(&pool, &beto).await.unwrap();
    assert_eq!(ana.roles(), beto.roles());
    assert_eq!(ana.held(), beto.held());
    // And the rows differ only in who they are.
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT (to_jsonb(u) - 'id' - 'email' - 'password_hash' - 'employee_id' \
                 - 'created_at')::text FROM users u",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], rows[1]);
}

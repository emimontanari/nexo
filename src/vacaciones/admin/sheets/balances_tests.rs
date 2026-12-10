//! "Saldos iniciales" (#52): valid rows set `opening_leave_days`, every
//! wrong row says why, the preview writes nothing, the confirm writes all
//! or (when chosen) the valid rows only, once logged; admins only.

use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::super::super::tests::{employee_input, org_b, user_with_legajo};
use super::db::{run, Mode, PERSON_UNKNOWN};
use super::types::{SheetKind, SheetReport, NOTHING_IMPORTED_ERRORS, NOTHING_VALID};
use crate::auth::{AuthUser, Role};

pub(super) async fn auth(pool: &sqlx::PgPool, email: &str) -> AuthUser {
    let (id, tenant_id, role, employee_id): (Uuid, Uuid, String, Option<Uuid>) =
        sqlx::query_as("SELECT id, tenant_id, role, employee_id FROM users WHERE email = $1")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap();
    AuthUser {
        id,
        tenant_id,
        email: email.into(),
        role: [Role::Admin, Role::Leader, Role::Employee]
            .into_iter()
            .find(|r| r.as_str() == role)
            .unwrap(),
        employee_id,
        employee_full_name: None,
    }
}

pub(super) async fn admin(pool: &sqlx::PgPool) -> AuthUser {
    user_with_legajo(pool, "admin@nexo.test", "Ada", Role::Admin).await;
    auth(pool, "admin@nexo.test").await
}

/// `(line, error)` of every row.
pub(super) fn errors(report: &SheetReport) -> Vec<(usize, Option<&str>)> {
    report
        .rows
        .iter()
        .map(|row| (row.line, row.error.as_deref()))
        .collect()
}

pub(super) fn refused<T: std::fmt::Debug>(result: Result<T, ServerFnError>) -> String {
    crate::vacaciones::request::error_text(&result.unwrap_err())
}

/// `(field, new value, author)` of every sheet entry of the change log.
pub(super) async fn log(pool: &sqlx::PgPool) -> Vec<(String, String, Option<Uuid>)> {
    sqlx::query_as(
        "SELECT field, new_value, changed_by FROM leave_policy_changes \
         WHERE field LIKE 'sheet_%' ORDER BY seq",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every opening balance, by e-mail.
async fn openings(pool: &sqlx::PgPool) -> Vec<(String, i32)> {
    sqlx::query_as("SELECT email, opening_leave_days FROM employees ORDER BY email")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn opening(pool: &sqlx::PgPool, email: &str) -> i32 {
    sqlx::query_scalar("SELECT opening_leave_days FROM employees WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

const IMPORT_ALL: Mode = Mode::Import { valid_only: false };

#[sqlx::test(migrations = "./migrations")]
async fn valid_rows_set_the_opening_balance_once_confirmed(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "beto@nexo.test", "Beto", Role::Employee).await;
    sqlx::query("UPDATE employees SET opening_leave_days = 3 WHERE email = 'beto@nexo.test'")
        .execute(&pool)
        .await
        .unwrap();
    let sheet = "\u{FEFF}email;días\r\nana@nexo.test;8\r\n BETO@nexo.test ;0\r\n";

    let preview = run(&pool, &admin, SheetKind::Balances, sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(
        (preview.valid, preview.invalid, preview.imported),
        (2, 0, None)
    );
    assert_eq!(errors(&preview), vec![(2, None), (3, None)]);
    assert_eq!(preview.rows[0].detail, "8 días (antes 0)");
    assert_eq!(preview.rows[1].detail, "0 días (antes 3)");
    assert_eq!(preview.rows[1].email, "BETO@nexo.test");
    assert_eq!(
        opening(&pool, "ana@nexo.test").await,
        0,
        "preview writes nothing"
    );
    assert_eq!(opening(&pool, "beto@nexo.test").await, 3);
    assert!(log(&pool).await.is_empty());

    let done = run(&pool, &admin, SheetKind::Balances, sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert_eq!((done.imported, done.notice.as_deref()), (Some(2), None));
    assert_eq!(opening(&pool, "ana@nexo.test").await, 8);
    assert_eq!(opening(&pool, "beto@nexo.test").await, 0);
    assert_eq!(
        log(&pool).await,
        vec![("sheet_balances".into(), "2 filas".into(), Some(admin.id))]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_rows_say_why_and_all_or_nothing_writes_nothing(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    for (email, name) in [
        ("beto@nexo.test", "Beto"),
        ("carla@nexo.test", "Carla"),
        ("dani@nexo.test", "Dani"),
        ("eva@nexo.test", "Eva"),
        ("fede@nexo.test", "Fede"),
        ("baja@nexo.test", "Baja"),
    ] {
        user_with_legajo(&pool, email, name, Role::Employee).await;
    }
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE email = 'baja@nexo.test'")
        .execute(&pool)
        .await
        .unwrap();
    let (tenant_b, _, _) = org_b(&pool).await;
    crate::employees::ssr::save(
        &pool,
        tenant_b,
        None,
        &employee_input("Otra", "otra@b.test"),
    )
    .await
    .unwrap();
    let sheet = "email,dias\n\
                 ana@nexo.test,8\n\
                 nadie@nexo.test,5\n\
                 otra@b.test,5\n\
                 ana@nexo.test,9\n\
                 beto@nexo.test,-1\n\
                 carla@nexo.test,abc\n\
                 baja@nexo.test,4\n\
                 ,4\n\
                 dani@nexo.test,8,sobra\n\
                 eva@nexo.test,400\n\
                 fede@nexo.test,2.5\n";
    let invalid = crate::employees::OPENING_INVALID;
    let expected = vec![
        (2, None),
        (3, Some(PERSON_UNKNOWN)),
        (4, Some(PERSON_UNKNOWN)),
        (5, Some("Esa persona ya aparece en la fila 2.")),
        (6, Some(invalid)),
        (7, Some(invalid)),
        (8, Some(crate::leaves::create::TARGET_INACTIVE)),
        (9, Some("Falta el correo.")),
        (10, Some(super::parse::EXTRA_CELLS)),
        (11, Some(invalid)),
        (12, Some(invalid)),
    ];
    let before = openings(&pool).await;

    let preview = run(&pool, &admin, SheetKind::Balances, sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&preview), expected);
    assert_eq!((preview.valid, preview.invalid), (1, 10));

    let refused = run(&pool, &admin, SheetKind::Balances, sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert_eq!(errors(&refused), expected, "the confirm checks again");
    assert_eq!(refused.imported, Some(0));
    assert_eq!(refused.notice.as_deref(), Some(NOTHING_IMPORTED_ERRORS));
    assert_eq!(openings(&pool).await, before, "nothing written");
    assert!(log(&pool).await.is_empty());

    let valid_only = Mode::Import { valid_only: true };
    let done = run(&pool, &admin, SheetKind::Balances, sheet, valid_only)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(1));
    assert_eq!(opening(&pool, "ana@nexo.test").await, 8);
    assert_eq!(opening(&pool, "beto@nexo.test").await, 0);
    assert_eq!(opening(&pool, "otra@b.test").await, 0, "other company");
    assert_eq!(log(&pool).await.len(), 1);
    assert_eq!(log(&pool).await[0].1, "1 fila");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sheet_without_valid_rows_imports_nothing_even_skipping_errors(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let sheet = "email;dias\nnadie@nexo.test;5\n";
    let mode = Mode::Import { valid_only: true };
    let done = run(&pool, &admin, SheetKind::Balances, sheet, mode)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(0));
    assert_eq!(done.notice.as_deref(), Some(NOTHING_VALID));
    assert!(log(&pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn non_admins_and_broken_files_are_refused_before_anything(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let admin = admin(&pool).await;
    let sheet = "email;dias\nana@nexo.test;8\n";
    for email in ["lider@nexo.test", "ana@nexo.test"] {
        let user = auth(&pool, email).await;
        for mode in [Mode::Preview, IMPORT_ALL] {
            let result = run(&pool, &user, SheetKind::Balances, sheet, mode).await;
            assert_eq!(refused(result), "No tenés permisos para esta acción.");
        }
    }
    for (bad, message) in [
        ("email\nana@nexo.test\n", "Falta la columna «dias»."),
        ("", super::types::EMPTY_SHEET),
        (
            "email;dias\nana@nexo.test;\"8\n",
            "Las comillas que abren en la línea 2 no se cierran.",
        ),
    ] {
        let result = run(&pool, &admin, SheetKind::Balances, bad, IMPORT_ALL).await;
        assert_eq!(refused(result), message);
    }
    assert_eq!(opening(&pool, "ana@nexo.test").await, 0);
    assert!(log(&pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_cannot_set_their_own_opening_balance(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let sheet = "email;dias\nADMIN@nexo.test;30\nana@nexo.test;8\n";
    let own = "No podés cargar tu propio saldo inicial; pedile a otra persona de RR.HH.";
    let preview = run(&pool, &admin, SheetKind::Balances, sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&preview), vec![(2, Some(own)), (3, None)]);
    let refused = run(&pool, &admin, SheetKind::Balances, sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert_eq!(refused.imported, Some(0));
    let done = run(
        &pool,
        &admin,
        SheetKind::Balances,
        sheet,
        Mode::Import { valid_only: true },
    )
    .await
    .unwrap();
    assert_eq!(done.imported, Some(1));
    assert_eq!(opening(&pool, "admin@nexo.test").await, 0, "own untouched");
    assert_eq!(opening(&pool, "ana@nexo.test").await, 8);
}

/// `(tenant, kind, author, rows)` of every import, oldest first.
pub(super) async fn imports(pool: &sqlx::PgPool) -> Vec<(Uuid, String, Uuid, i32)> {
    sqlx::query_as(
        "SELECT tenant_id, kind, imported_by, row_count FROM leave_sheet_imports \
         ORDER BY imported_at, id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(line, person, before, after)` of every imported balance row.
async fn balance_trail(pool: &sqlx::PgPool) -> Vec<(i32, Uuid, Option<i32>, Option<i32>)> {
    sqlx::query_as(
        "SELECT line, employee_id, old_days, new_days FROM leave_sheet_import_rows ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_balance_import_keeps_who_and_before_and_after_of_each_row(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let beto = user_with_legajo(&pool, "beto@nexo.test", "Beto", Role::Employee).await;
    sqlx::query("UPDATE employees SET opening_leave_days = 3 WHERE email = 'ana@nexo.test'")
        .execute(&pool)
        .await
        .unwrap();
    let sheet = "email;dias\nana@nexo.test;8\nnadie@nexo.test;5\nbeto@nexo.test;2\n";
    run(&pool, &admin, SheetKind::Balances, sheet, Mode::Preview)
        .await
        .unwrap();
    run(&pool, &admin, SheetKind::Balances, sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert!(imports(&pool).await.is_empty(), "preview and refusal: none");
    assert!(balance_trail(&pool).await.is_empty());

    let mode = Mode::Import { valid_only: true };
    let done = run(&pool, &admin, SheetKind::Balances, sheet, mode)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(2));
    assert_eq!(
        imports(&pool).await,
        vec![(admin.tenant_id, "balances".into(), admin.id, 2)]
    );
    assert_eq!(
        balance_trail(&pool).await,
        vec![(2, ana, Some(3), Some(8)), (4, beto, Some(0), Some(2))]
    );
    assert_eq!(log(&pool).await.len(), 1, "still one summary entry");
}

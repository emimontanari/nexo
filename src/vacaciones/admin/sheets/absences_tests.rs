//! "Vacaciones ya otorgadas" (#53): each valid row becomes an approved
//! request authored and approved by the admin, without notices; every
//! wrong row says why (an overlap with the database or inside the file is
//! a row error, never a failure); the engine reads them afterwards and a
//! balance left below 0 is a warning, not an error.

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::super::super::tests::{add_type, insert_request, pday, type_id, user_with_legajo};
use super::absences_db::{balance_warning, OWN_ABSENCE};
use super::balances_tests::{admin, auth, errors, imports, log, refused};
use super::db::{run, Mode, PERSON_UNKNOWN};
use super::types::{SheetKind, NOTHING_IMPORTED_ERRORS};
use crate::auth::Role;
use crate::leaves::create::{overlap_message, COMMENT_TOO_LONG, TARGET_INACTIVE, TOO_LONG};
use crate::tenant::DEMO_ORG_ID;
use crate::vacaciones::admin::types::{ARCHIVED_TYPE, HIDDEN_TYPE};

const HEADER: &str = "email;tipo;desde;hasta;comentario\n";
const IMPORT_ALL: Mode = Mode::Import { valid_only: false };

fn dmy(day: NaiveDate) -> String {
    format!("{}/{}/{}", day.day(), day.month(), day.year())
}

/// `(status, start, end, reason, approver, author, decided)` of `employee`'s
/// requests, by start.
type Stored = (
    String,
    NaiveDate,
    NaiveDate,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    bool,
);

async fn requests(pool: &sqlx::PgPool, employee: Uuid) -> Vec<Stored> {
    sqlx::query_as(
        "SELECT status, start_date, end_date, reason, approver_id, created_by, \
                decided_at IS NOT NULL \
         FROM leave_requests WHERE employee_id = $1 ORDER BY start_date",
    )
    .bind(employee)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn notices(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM notifications")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn used(pool: &sqlx::PgPool, employee: Uuid, day: NaiveDate) -> crate::leaves::LeaveSummary {
    let period = crate::leaves::policy::LeavePolicy::default().period_of(day);
    crate::leaves::ssr::summary(pool, DEMO_ORG_ID, employee, period)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn valid_rows_become_approved_requests_of_the_admin_without_notices(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let (from, to, other) = (pday(10, 1), pday(10, 5), pday(10, 10));
    let sheet = format!(
        "\u{FEFF}{HEADER}ana@nexo.test;Vacaciones;{};{};Histórico\n\
         ANA@nexo.test;permiso especial;{other};{other}\n",
        dmy(from),
        to
    );
    let before = used(&pool, ana, from).await;

    let preview = run(&pool, &admin, SheetKind::Absences, &sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&preview), vec![(2, None), (3, None)]);
    assert_eq!(
        preview.rows[0].detail,
        format!("Vacaciones del {} al {} (5 días)", dmy(from), dmy(to))
    );
    assert_eq!(
        preview.rows[1].detail,
        format!("Permiso especial del {0} al {0} (1 día)", dmy(other))
    );
    assert!(
        requests(&pool, ana).await.is_empty(),
        "preview writes nothing"
    );

    let done = run(&pool, &admin, SheetKind::Absences, &sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(2));
    let by = Some(admin.id);
    assert_eq!(
        requests(&pool, ana).await,
        vec![
            (
                "approved".into(),
                from,
                to,
                Some("Histórico".into()),
                by,
                by,
                true
            ),
            ("approved".into(), other, other, None, by, by, true),
        ]
    );
    assert_eq!(notices(&pool).await, 0, "no notice for history");
    assert_eq!(
        log(&pool).await,
        vec![("sheet_absences".into(), "2 filas".into(), by)]
    );
    // The engine counts them: 5 deducting days, the permit deducts none.
    let after = used(&pool, ana, from).await;
    assert_eq!(after.used_days, before.used_days + 5);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_balance_left_below_zero_is_a_warning_and_still_imports(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let (from, to) = (pday(11, 1), pday(12, 30));
    let sheet = format!("{HEADER}ana@nexo.test;vacaciones;{from};{to};\n");
    let preview = run(&pool, &admin, SheetKind::Absences, &sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(
        (preview.valid, preview.invalid, preview.warnings),
        (1, 0, 1)
    );
    let done = run(&pool, &admin, SheetKind::Absences, &sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(1));
    let summary = used(&pool, ana, from).await;
    assert!(summary.remaining_days < 0, "{summary:?}");
    let expected = balance_warning(summary.period, summary.remaining_days);
    assert_eq!(preview.rows[0].warning.as_deref(), Some(expected.as_str()));
    assert_eq!(done.rows[0].warning.as_deref(), Some(expected.as_str()));
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_rows_say_why_and_nothing_is_written_unless_skipped(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "baja@nexo.test", "Baja", Role::Employee).await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE email = 'baja@nexo.test'")
        .execute(&pool)
        .await
        .unwrap();
    let hidden = add_type(&pool, DEMO_ORG_ID, "oculta", "Oculta", false).await;
    let old = add_type(&pool, DEMO_ORG_ID, "vieja", "Vieja", false).await;
    let hours = add_type(&pool, DEMO_ORG_ID, "tramite", "Trámite", false).await;
    for (sql, id) in [
        (
            "UPDATE leave_types SET visible = FALSE WHERE id = $1",
            hidden,
        ),
        (
            "UPDATE leave_types SET archived_at = now() WHERE id = $1",
            old,
        ),
        ("UPDATE leave_types SET unit = 'hours' WHERE id = $1", hours),
    ] {
        sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
    }
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let taken = (pday(1, 10), pday(1, 15));
    insert_request(&pool, DEMO_ORG_ID, ana, vacation, taken, "approved", None).await;
    let long_end = pday(1, 1) + chrono::Days::new(400);
    let rows = [
        format!("ana@nexo.test;Vacaciones;{};{};", pday(1, 12), pday(1, 13)),
        format!("ana@nexo.test;Vacaciones;{};{};", pday(2, 1), pday(2, 3)),
        format!("ana@nexo.test;Vacaciones;{};{};", pday(2, 3), pday(2, 4)),
        format!("nadie@nexo.test;Vacaciones;{0};{0};", pday(3, 1)),
        format!("baja@nexo.test;Vacaciones;{0};{0};", pday(3, 1)),
        format!("ana@nexo.test;Inexistente;{0};{0};", pday(3, 1)),
        format!("ana@nexo.test;Oculta;{0};{0};", pday(3, 1)),
        format!("ana@nexo.test;vieja;{0};{0};", pday(3, 1)),
        format!("ana@nexo.test;Trámite;{0};{0};", pday(3, 1)),
        format!("ana@nexo.test;Vacaciones;{};{};", pday(3, 5), pday(3, 1)),
        format!("ana@nexo.test;Vacaciones;{};{long_end};", pday(1, 1)),
        format!("ana@nexo.test;Vacaciones;31/2/2024;{};", pday(3, 1)),
        format!(
            "ana@nexo.test;Vacaciones;{0};{0};{1}",
            pday(4, 1),
            "x".repeat(251)
        ),
        format!("admin@nexo.test;Vacaciones;{0};{0};", pday(4, 1)),
        format!("ana@nexo.test;;{0};{0};", pday(4, 1)),
        format!("ana@nexo.test;Vacaciones;{};mañana;", pday(4, 1)),
    ];
    let sheet = format!("{HEADER}{}\n", rows.join("\n"));
    let overlap = overlap_message(taken.0, taken.1, true);
    let expected = vec![
        (2, Some(overlap.as_str())),
        (3, None),
        (4, Some("Se superpone con la fila 3 de esta planilla.")),
        (5, Some(PERSON_UNKNOWN)),
        (6, Some(TARGET_INACTIVE)),
        (7, Some("Ese tipo de permiso no existe.")),
        (8, Some(HIDDEN_TYPE)),
        (9, Some(ARCHIVED_TYPE)),
        // A type in hours needs its `horas` (`hours_tests`).
        (10, Some(crate::leaves::hours::HOURS_INVALID)),
        (
            11,
            Some("La fecha de fin no puede ser anterior a la de inicio."),
        ),
        (12, Some(TOO_LONG)),
        (
            13,
            Some("La fecha «desde» no es válida: usá d/m/aaaa o aaaa-mm-dd."),
        ),
        (14, Some(COMMENT_TOO_LONG)),
        (15, Some(OWN_ABSENCE)),
        (16, Some("Falta el tipo.")),
        (
            17,
            Some("La fecha «hasta» no es válida: usá d/m/aaaa o aaaa-mm-dd."),
        ),
    ];
    let preview = run(&pool, &admin, SheetKind::Absences, &sheet, Mode::Preview)
        .await
        .unwrap();
    assert_eq!(errors(&preview), expected);

    let refused_all = run(&pool, &admin, SheetKind::Absences, &sheet, IMPORT_ALL)
        .await
        .unwrap();
    assert_eq!(errors(&refused_all), expected);
    assert_eq!(refused_all.notice.as_deref(), Some(NOTHING_IMPORTED_ERRORS));
    assert_eq!(requests(&pool, ana).await.len(), 1, "nothing written");
    assert!(log(&pool).await.is_empty());

    let valid_only = Mode::Import { valid_only: true };
    let done = run(&pool, &admin, SheetKind::Absences, &sheet, valid_only)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(1));
    let stored = requests(&pool, ana).await;
    assert_eq!(stored.len(), 2);
    assert_eq!((stored[1].1, stored[1].2), (pday(2, 1), pday(2, 3)));
    assert_eq!(log(&pool).await.len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn non_admins_cannot_load_absences(pool: sqlx::PgPool) {
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    user_with_legajo(&pool, "lider@nexo.test", "Lidia", Role::Leader).await;
    let leader = auth(&pool, "lider@nexo.test").await;
    let sheet = format!("{HEADER}ana@nexo.test;Vacaciones;{0};{0};\n", pday(2, 1));
    for mode in [Mode::Preview, IMPORT_ALL] {
        let result = run(&pool, &leader, SheetKind::Absences, &sheet, mode).await;
        assert_eq!(refused(result), "No tenés permisos para esta acción.");
    }
    assert!(requests(&pool, ana).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn an_absence_import_keeps_person_type_dates_and_request_of_each_row(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let (from, to, other) = (pday(10, 1), pday(10, 5), pday(10, 10));
    let sheet = format!(
        "{HEADER}ana@nexo.test;vacaciones;{from};{to};\n\
         nadie@nexo.test;vacaciones;{from};{to};\n\
         ana@nexo.test;Permiso especial;{other};{other};\n"
    );
    run(&pool, &admin, SheetKind::Absences, &sheet, Mode::Preview)
        .await
        .unwrap();
    assert!(imports(&pool).await.is_empty(), "the preview writes none");
    let mode = Mode::Import { valid_only: true };
    run(&pool, &admin, SheetKind::Absences, &sheet, mode)
        .await
        .unwrap();
    assert_eq!(
        imports(&pool).await,
        vec![(admin.tenant_id, "absences".into(), admin.id, 2)]
    );
    type Trail = (
        i32,
        Uuid,
        Option<String>,
        Option<NaiveDate>,
        Option<NaiveDate>,
        bool,
    );
    let trail: Vec<Trail> = sqlx::query_as(
        "SELECT t.line, t.employee_id, t.leave_type_name, t.start_date, t.end_date, \
                r.id IS NOT NULL AND r.employee_id = t.employee_id \
                    AND r.start_date = t.start_date AND r.end_date = t.end_date \
         FROM leave_sheet_import_rows t \
         LEFT JOIN leave_requests r ON r.id = t.leave_request_id \
         ORDER BY t.line",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        trail,
        vec![
            (
                2,
                ana,
                Some("Vacaciones".into()),
                Some(from),
                Some(to),
                true
            ),
            (
                4,
                ana,
                Some("Permiso especial".into()),
                Some(other),
                Some(other),
                true
            ),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_on_rows_apart_gets_the_warning_on_each_of_them(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let beto = user_with_legajo(&pool, "beto@nexo.test", "Beto", Role::Employee).await;
    let sheet = format!(
        "{HEADER}ana@nexo.test;vacaciones;{};{};\n\
         beto@nexo.test;vacaciones;{};{};\n\
         ana@nexo.test;vacaciones;{};{};\n",
        pday(11, 1),
        pday(11, 30),
        pday(11, 1),
        pday(11, 2),
        pday(12, 1),
        pday(12, 30),
    );
    let mode = Mode::Import { valid_only: false };
    let done = run(&pool, &admin, SheetKind::Absences, &sheet, mode)
        .await
        .unwrap();
    assert_eq!(done.imported, Some(3));
    let summary = used(&pool, ana, pday(11, 1)).await;
    assert!(summary.remaining_days < 0, "{summary:?}");
    let expected = balance_warning(summary.period, summary.remaining_days);
    assert_eq!(done.rows[0].warning.as_deref(), Some(expected.as_str()));
    let beto = used(&pool, beto, pday(11, 1)).await;
    assert!(beto.remaining_days >= 0, "{beto:?}");
    assert_eq!(done.rows[1].warning, None, "Beto keeps a balance");
    assert_eq!(done.rows[2].warning.as_deref(), Some(expected.as_str()));
}

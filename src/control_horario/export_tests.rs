//! CSV reports of the time control (S8 and S16 of
//! `odd/tasks/asistencia.md`, T8), on the database and through the HTTP
//! route: authorization per profile, the exact bytes of both reports, the
//! values equal to the page's own computation, the 31-day cap, the
//! filenames, and the controls the page, the drawer and the report page
//! render for each profile.
//!
//! Every instant is fixed: the HTTP route takes a test-only `x-test-now`
//! header in test builds (the production handler always reads the server's
//! clock), and the expected values come from the same `evaluate_at` the
//! page uses.

use axum::body::{to_bytes, Body};
use axum::http::{
    header::{CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE},
    HeaderMap, Request, StatusCode,
};
use chrono::{DateTime, Utc};
use tower::ServiceExt;
use uuid::Uuid;

use super::export::{self, ReportKind};
use super::filters::Query;
use super::tests::{
    app, approved_leave, assign, company, date, employee, holiday, instant, leader_without, login,
    mark, page, publish, shift_id, D, NEXT,
};
use super::{Incident, Period, DENIED, RANGE_BACKWARDS, RANGE_TOO_LONG};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

// ---------------------------------------------------------------------------
// HTTP and CSV helpers
// ---------------------------------------------------------------------------

/// One GET to `path`, with an optional session and a fixed test instant.
async fn get(
    app: &axum::Router,
    path: &str,
    session: Option<&str>,
    now: Option<DateTime<Utc>>,
) -> (StatusCode, HeaderMap, String) {
    let mut builder = Request::builder().method("GET").uri(path);
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    if let Some(now) = now {
        builder = builder.header("x-test-now", now.to_rfc3339());
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn export(
    app: &axum::Router,
    path: &str,
    session: &str,
    now: DateTime<Utc>,
) -> (StatusCode, HeaderMap, String) {
    get(app, path, Some(session), Some(now)).await
}

/// A CSV body as rows of unquoted fields (BOM dropped, quotes and doubled
/// quotes decoded, CRLF or LF accepted).
fn parse_csv(body: &str) -> Vec<Vec<String>> {
    let body = body.strip_prefix('\u{FEFF}').unwrap_or(body);
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = body.chars().peekable();
    let mut quoted = false;
    let mut start = true;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if start && c == '"' {
            quoted = true;
            start = false;
        } else if c == ',' {
            row.push(std::mem::take(&mut field));
            start = true;
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            start = true;
        } else {
            field.push(c);
            start = false;
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Minutes of an `hh:mm` duration cell, after the formula guard's optional
/// leading apostrophe.
fn minutes(text: &str) -> i64 {
    let text = text.strip_prefix('\'').unwrap_or(text);
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let text = text.trim_start_matches('-');
    let (hours, mins) = text.split_once(':').unwrap_or_else(|| panic!("{text}"));
    sign * (hours.parse::<i64>().unwrap() * 60 + mins.parse::<i64>().unwrap())
}

async fn employee_named(pool: &sqlx::PgPool, first: &str, last: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, $2, $3, $4, 'Analista', '2024-03-01') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first)
    .bind(last)
    .bind(format!("reporte-{}@control.test", Uuid::new_v4()))
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The test company plus one person whose name exercises quoting and the
/// formula guard: `=SUM(A1) Ríos, Ana "x"`, late five minutes and out an
/// hour early on [`D`].
struct Fixture {
    person: Uuid,
    app: axum::Router,
    admin: String,
    now: DateTime<Utc>,
}

async fn fixture(pool: &sqlx::PgPool) -> Fixture {
    company(pool).await;
    let person = employee_named(pool, "=SUM(A1)", "Ríos, Ana \"x\"").await;
    let manana = shift_id(pool, "Mañana").await;
    assign(pool, &[person], manana, D, false).await;
    publish(pool).await;
    mark(pool, person, D, "09:05", "in").await;
    mark(pool, person, D, "16:00", "out").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let now = instant(pool, NEXT, "12:00").await;
    Fixture {
        person,
        app,
        admin,
        now,
    }
}

fn consolidated_path(person: Uuid) -> String {
    format!(
        "{EXPORT}?periodo=diario&fecha={D}&tipo=consolidado&personas={person}",
        EXPORT = export::EXPORT_PATH
    )
}

fn detailed_path(person: Uuid) -> String {
    format!(
        "{EXPORT}?periodo=diario&fecha={D}&tipo=detallado&personas={person}",
        EXPORT = export::EXPORT_PATH
    )
}

// ---------------------------------------------------------------------------
// Exact bytes of both reports
// ---------------------------------------------------------------------------

const CONSOLIDATED_HEADER: &str = "Nombre,Área,Programado,Trabajado,Diferencia,\
Tardanza (días),Ausente (días),Día con permiso (días),Olvido de marcaje (días),\
Incumplimiento (días),Tiempo extra diario (días)\r\n";

const DETAILED_HEADER: &str = "Nombre,Área,Fecha,Turnos programados,Programado,Trabajado,\
Diferencia,Marcajes,Incidencias,Permiso o feriado\r\n";

/// `=SUM(A1) Ríos, Ana "x"` after the CSV guard (leading `'`), then quoted
/// because of the comma and with its quotes doubled.
const ESCAPED_NAME: &str = r#""'=SUM(A1) Ríos, Ana ""x""""#;

#[sqlx::test(migrations = "./migrations")]
async fn the_consolidated_csv_is_the_exact_bytes_of_the_fixture(pool: sqlx::PgPool) {
    let f = fixture(&pool).await;
    let (status, headers, body) =
        export(&f.app, &consolidated_path(f.person), &f.admin, f.now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.starts_with('\u{FEFF}'), "BOM first: {body:?}");
    assert_eq!(
        headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("text/csv; charset=utf-8")
    );
    assert_eq!(
        headers
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some(r#"attachment; filename="control-horario-consolidado-diario-2026-12-09.csv""#)
    );
    let expected =
        format!("\u{FEFF}{CONSOLIDATED_HEADER}{ESCAPED_NAME},,08:00,06:55,'-01:05,1,0,0,0,1,0\r\n");
    assert_eq!(body, expected);
    assert_eq!(
        body.matches("\r\n").count(),
        2,
        "header and one row: {body:?}"
    );
    assert_eq!(body.matches('\n').count(), 2, "CRLF only: {body:?}");
    assert!(!body.contains("\r\r"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_detailed_csv_is_the_exact_bytes_of_the_fixture(pool: sqlx::PgPool) {
    let f = fixture(&pool).await;
    let (status, headers, body) = export(&f.app, &detailed_path(f.person), &f.admin, f.now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.starts_with('\u{FEFF}'), "BOM first: {body:?}");
    assert_eq!(
        headers
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some(r#"attachment; filename="control-horario-detallado-diario-2026-12-09.csv""#)
    );
    let expected = format!(
        "\u{FEFF}{DETAILED_HEADER}{ESCAPED_NAME},,09/12/2026,\
Mañana (09:00 a 17:00),08:00,06:55,'-01:05,09:05 - 16:00,\
\"Tardanza, Incumplimiento\",\r\n"
    );
    assert_eq!(body, expected);
    assert_eq!(
        body.matches("\r\n").count(),
        2,
        "header and one row: {body:?}"
    );
    assert_eq!(body.matches('\n').count(), 2, "CRLF only: {body:?}");
}

#[test]
fn durations_dates_and_filenames_follow_the_contract() {
    assert_eq!(export::duration(0), "00:00");
    assert_eq!(export::duration(480), "08:00");
    assert_eq!(export::duration(-65), "-01:05");
    assert_eq!(export::duration(25 * 60 + 7), "25:07");
    let d = date("2026-12-09");
    let e = date("2026-12-13");
    let monthly = (date("2026-12-01"), date("2026-12-31"));
    assert_eq!(
        export::filename(ReportKind::Consolidated, Period::Daily, d, d),
        "control-horario-consolidado-diario-2026-12-09.csv"
    );
    assert_eq!(
        export::filename(ReportKind::Detailed, Period::Weekly, date("2026-12-07"), e),
        "control-horario-detallado-semanal-2026-12-07_2026-12-13.csv"
    );
    assert_eq!(
        export::filename(
            ReportKind::Consolidated,
            Period::Monthly,
            monthly.0,
            monthly.1
        ),
        "control-horario-consolidado-mensual-2026-12-01_2026-12-31.csv"
    );
    assert_eq!(
        export::filename(ReportKind::Detailed, Period::Custom, d, date("2026-12-10")),
        "control-horario-detallado-personalizado-2026-12-09_2026-12-10.csv"
    );
}

// ---------------------------------------------------------------------------
// Authorization per profile
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_export_scopes_every_profile_and_refuses_a_collaborator(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let zoe: Uuid = sqlx::query_scalar("SELECT id FROM employees WHERE email = 'zoe@otra.test'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let leader = login(&app, "lidia@control.test").await;
    let collaborator = login(&app, "ana@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;
    let path = format!(
        "{EXPORT}?periodo=diario&fecha={D}&tipo=consolidado",
        EXPORT = export::EXPORT_PATH
    );

    // RR.HH. exports the whole company, never another company's legajo.
    let (status, _, body) = export(&app, &path, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for name in [
        "Ana Prueba",
        "Beto Prueba",
        "Dani Prueba",
        "Lidia Prueba",
        "Otto Prueba",
    ] {
        assert!(body.contains(name), "{name}: {body}");
    }
    assert!(!body.contains("Zoe"), "{body}");
    // Asking for another company's legajo by id leaves them out.
    let foreign = format!("{path}&personas={zoe}");
    let (status, _, body) = export(&app, &foreign, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body.matches("\r\n").count(), 1, "header only: {body:?}");
    assert!(!body.contains("Zoe"), "{body}");

    // The leader can only ever export their direct reports: parameters
    // naming other people cannot widen the scope.
    let widen = format!(
        "{path}&personas={},{},{},{}",
        c.ana, c.dani, c.lead, c.other_lead
    );
    let (status, _, body) = export(&app, &widen, &leader, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Ana Prueba"), "{body}");
    for absent in [
        "Beto Prueba",
        "Caro Prueba",
        "Dani Prueba",
        "Lidia Prueba",
        "Otto Prueba",
        "Zoe",
    ] {
        assert!(!body.contains(absent), "{absent}: {body}");
    }
    assert_eq!(
        body.matches("\r\n").count(),
        2,
        "header and Ana only: {body:?}"
    );

    // A collaborator is refused, with the module's message and no CSV.
    let (status, _, body) = export(&app, &path, &collaborator, now).await;
    assert_ne!(status, StatusCode::OK, "{body}");
    assert_eq!(body, DENIED);
    assert!(!body.starts_with('\u{FEFF}'), "{body:?}");
    assert!(!body.contains("Prueba"), "{body}");

    // A signed-out request gets no file either.
    let (status, _, body) = get(&app, &path, None, Some(now)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert!(!body.starts_with('\u{FEFF}'), "{body:?}");
}

/// Exporting requires seeing: `control_horario.exportar` takes effect only
/// together with `control_horario.ver_equipo` (the report is the
/// listing's data), so the reports page and the CSV agree. Without either
/// one, a leader is refused on both; with `ver_equipo` alone they keep the
/// table, without the report controls.
#[sqlx::test(migrations = "./migrations")]
async fn exporting_takes_effect_only_together_with_seeing_the_team(pool: sqlx::PgPool) {
    use crate::permissions::Permission;

    company(&pool).await;
    let app = app(pool.clone());
    let leader = login(&app, "lidia@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;
    let csv = format!(
        "{EXPORT}?periodo=diario&fecha={D}&tipo=consolidado",
        EXPORT = export::EXPORT_PATH
    );
    let reports = format!("{}?periodo=diario&fecha={D}", export::REPORTS_HREF);

    for gone in [Permission::TimeControlTeam, Permission::TimeControlExport] {
        let key = gone.key();
        leader_without(&pool, &[gone]).await;
        let (status, _, body) = export(&app, &csv, &leader, now).await;
        assert_ne!(status, StatusCode::OK, "without {key}: {body}");
        assert_eq!(body, DENIED, "without {key}");
        let body = page(&app, &reports, &leader).await;
        assert!(body.contains(DENIED), "without {key}: {body}");
        for absent in [">Generar<", "Reportes de horas", "reportes.csv"] {
            assert!(!body.contains(absent), "without {key}: {absent}: {body}");
        }
    }
    // `ver_equipo` without `exportar` (the last one revoked above): the
    // table, without the report controls.
    let body = page(&app, "/panel/control-horario", &leader).await;
    assert!(body.contains(r#"data-control="tabla""#), "{body}");
    for absent in [
        "Generar reportes",
        r#"aria-label="Descargar reporte""#,
        "reportes.csv",
    ] {
        assert!(!body.contains(absent), "{absent}: {body}");
    }

    // Both: the page and the CSV serve them.
    leader_without(&pool, &[]).await;
    let (status, _, body) = export(&app, &csv, &leader, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("Ana Prueba"), "{body}");
    let body = page(&app, &reports, &leader).await;
    assert!(body.contains(">Generar<"), "{body}");
    assert!(!body.contains(DENIED), "{body}");
}

// ---------------------------------------------------------------------------
// The 31-day cap and the period message
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_export_refuses_an_unknown_kind(pool: sqlx::PgPool) {
    company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;
    for kind in ["otro", "consolidados", "DETALLADO"] {
        let path = format!(
            "{EXPORT}?periodo=diario&fecha={D}&tipo={kind}",
            EXPORT = export::EXPORT_PATH
        );
        let (status, headers, body) = export(&app, &path, &admin, now).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}: {body}");
        assert_eq!(body, export::UNKNOWN_KIND, "{kind}");
        assert!(
            headers.get(CONTENT_DISPOSITION).is_none(),
            "{kind}: no attachment"
        );
        assert!(!body.starts_with('\u{FEFF}'), "{kind}: {body:?}");
    }
    // No kind at all is still the consolidated report.
    let path = format!(
        "{EXPORT}?periodo=diario&fecha={D}",
        EXPORT = export::EXPORT_PATH
    );
    let (status, _, body) = export(&app, &path, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.starts_with('\u{FEFF}'));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_route_refuses_a_repeated_key_and_keeps_a_multi_person_filter(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[c.ana, c.beto], manana, D, false).await;
    publish(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;

    // Two people in one filter survive the round trip through the route.
    let query = Query {
        period: Period::Daily,
        date: D.into(),
        people: vec![c.ana, c.beto],
        ..Query::default()
    };
    let path = export::export_href(&query, ReportKind::Consolidated);
    assert_eq!(path.matches("tipo=").count(), 1, "{path}");
    let (status, _, body) = export(&app, &path, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = parse_csv(&body);
    let names: Vec<&str> = rows.iter().skip(1).map(|row| row[0].as_str()).collect();
    assert_eq!(names, ["Ana Prueba", "Beto Prueba"], "{body}");

    // A repeated filter key is refused, not silently narrowed to one value.
    let duplicated = format!(
        "{}?periodo=diario&fecha={D}&personas={}&personas={}&tipo=consolidado",
        export::EXPORT_PATH,
        c.ana,
        c.beto
    );
    let (status, headers, body) = export(&app, &duplicated, &admin, now).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body, export::REPEATED_FILTER);
    assert!(headers.get(CONTENT_DISPOSITION).is_none());
    assert!(!body.starts_with('\u{FEFF}'), "{body:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_export_refuses_an_over_cap_or_backwards_range(pool: sqlx::PgPool) {
    company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;
    let custom = |from: &str, to: &str| {
        format!(
            "{EXPORT}?periodo=personalizado&desde={from}&hasta={to}&tipo=consolidado",
            EXPORT = export::EXPORT_PATH
        )
    };

    let (status, _, body) = export(&app, &custom("2026-12-01", "2027-01-01"), &admin, now).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body, RANGE_TOO_LONG);
    assert!(!body.starts_with('\u{FEFF}'), "{body:?}");

    let (status, _, body) = export(&app, &custom("2026-12-10", "2026-12-09"), &admin, now).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body, RANGE_BACKWARDS);

    let (status, headers, body) =
        export(&app, &custom("2026-12-01", "2026-12-31"), &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok()),
        Some(
            r#"attachment; filename="control-horario-consolidado-personalizado-2026-12-01_2026-12-31.csv""#
        )
    );
    assert!(body.starts_with('\u{FEFF}'));
}

// ---------------------------------------------------------------------------
// Equal to the page's own computation, with the page's filters
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn both_reports_equal_the_computation_of_the_page_with_its_filters(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[c.ana, c.beto], manana, D, false).await;
    assign(&pool, &[c.ana], manana, NEXT, false).await;
    publish(&pool).await;
    mark(&pool, c.ana, D, "09:10", "in").await;
    mark(&pool, c.ana, D, "17:05", "out").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;

    // Search and incident filters, as the page carries them in the URL.
    let query = Query {
        period: Period::Custom,
        from: D.into(),
        to: NEXT.into(),
        people: vec![c.ana, c.beto],
        incidents: vec![Incident::Late],
        search: "ana".into(),
        ..Query::default()
    };
    let auth = super::tests::admin();
    let evaluated = super::ssr::evaluate_at(
        &pool,
        &auth,
        crate::permissions::Permission::TimeControlExport,
        &query.input(),
        now,
    )
    .await
    .unwrap();
    let visible: Vec<&super::PersonLine> = evaluated
        .report
        .rows
        .iter()
        .filter(|line| query.keeps(line))
        .collect();
    assert_eq!(
        visible
            .iter()
            .map(|line| line.person.name.as_str())
            .collect::<Vec<_>>(),
        ["Ana Prueba"],
        "the same row the page keeps with its filters"
    );

    // Consolidated: exact bytes equal to the same function over evaluate_at,
    // and each value equals what the page's row carries.
    let path = export::export_href(&query, ReportKind::Consolidated);
    let (status, _, body) = export(&app, &path, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let expected = export::csv(
        ReportKind::Consolidated,
        &query,
        &evaluated.report,
        &evaluated.days,
    );
    assert_eq!(body, expected);
    let rows = parse_csv(&body);
    assert_eq!(rows.len(), 2, "{body}");
    assert_eq!(rows[0].len(), 11, "{body}");
    let line = visible[0];
    let row = &rows[1];
    assert_eq!(row[0], "Ana Prueba");
    assert_eq!(minutes(&row[2]), line.scheduled_minutes);
    assert_eq!(minutes(&row[3]), line.worked_minutes);
    assert_eq!(minutes(&row[4]), line.difference());
    for (index, incident) in Incident::ALL.into_iter().enumerate() {
        let days = line
            .incidents
            .iter()
            .find(|count| count.incident == incident)
            .map_or(0, |count| count.days);
        assert_eq!(
            row[5 + index].parse::<u32>().unwrap(),
            days,
            "{incident:?}: {body}"
        );
    }
    assert_eq!(line.scheduled_minutes, 2 * 480);
    assert_eq!(line.worked_minutes, 475);
    assert_eq!(line.difference(), 475 - 960);
    assert_eq!(
        line.incidents
            .iter()
            .map(|count| (count.incident, count.days))
            .collect::<Vec<_>>(),
        [
            (Incident::Late, 1),
            (Incident::Absent, 1),
            (Incident::Shortfall, 1)
        ]
    );

    // Detailed: one row per day of the visible people, equal to each day of
    // evaluate_at (date, shifts, minutes, punches, incidents and marks).
    let path = export::export_href(&query, ReportKind::Detailed);
    let (status, _, body) = export(&app, &path, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let expected = export::csv(
        ReportKind::Detailed,
        &query,
        &evaluated.report,
        &evaluated.days,
    );
    assert_eq!(body, expected);
    let rows = parse_csv(&body);
    assert_eq!(rows[0].len(), 10, "{body}");
    let days = &evaluated.days[&c.ana];
    assert_eq!(rows.len(), 1 + days.len(), "{body}");
    for (index, day) in days.iter().enumerate() {
        let row = &rows[1 + index];
        assert_eq!(row[0], "Ana Prueba");
        assert_eq!(
            row[2],
            day.day.date.format("%d/%m/%Y").to_string(),
            "{body}"
        );
        let shifts = day
            .day
            .shifts
            .iter()
            .map(|shift| format!("{} ({})", shift.name, shift.ranges))
            .collect::<Vec<_>>()
            .join(" | ");
        assert_eq!(row[3], shifts, "{body}");
        assert_eq!(minutes(&row[4]), day.scheduled_minutes);
        assert_eq!(minutes(&row[5]), day.worked_minutes);
        assert_eq!(minutes(&row[6]), day.difference());
        assert_eq!(row[7], super::filters::punches(&day.day));
        let incidents = day
            .incidents
            .iter()
            .map(|incident| incident.label())
            .collect::<Vec<_>>()
            .join(", ");
        assert_eq!(row[8], incidents, "{body}");
        if day.day.leave {
            assert_eq!(row[9], "Permiso aprobado", "{body}");
        } else if let Some(name) = &day.day.holiday {
            assert_eq!(row[9], format!("Feriado: {name}"), "{body}");
        } else if day.day.rest {
            assert_eq!(row[9], "Día de descanso", "{body}");
        } else {
            assert_eq!(row[9], "", "{body}");
        }
    }
    let day_row = &rows[1];
    assert_eq!(day_row[2], "09/12/2026");
    assert_eq!(day_row[3], "Mañana (09:00 a 17:00)");
    assert_eq!(minutes(&day_row[4]), 480);
    assert_eq!(minutes(&day_row[5]), 475);
    assert_eq!(&day_row[7], "09:10 - 17:05");
    assert_eq!(day_row[8], "Tardanza, Incumplimiento");
    assert_eq!(rows[2][8], "Ausente");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_detailed_csv_marks_leave_holiday_and_rest(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let ana = employee(&pool, "Nora", Some(c.lead), None).await;
    let manana = shift_id(&pool, "Mañana").await;
    assign(&pool, &[ana], manana, D, false).await;
    assign(&pool, &[ana], manana, NEXT, false).await;
    publish(&pool).await;
    approved_leave(&pool, ana, D).await;
    holiday(&pool, NEXT, "Feriado de prueba").await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;
    let query = Query {
        period: Period::Custom,
        from: D.into(),
        to: NEXT.into(),
        people: vec![ana],
        ..Query::default()
    };
    let path = export::export_href(&query, ReportKind::Detailed);
    let (status, _, body) = export(&app, &path, &admin, now).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = parse_csv(&body);
    assert_eq!(rows.len(), 3, "{body}");
    assert_eq!(rows[1][2], "09/12/2026");
    assert_eq!(rows[1][8], "Día con permiso");
    assert_eq!(rows[1][9], "Permiso aprobado");
    assert_eq!(minutes(&rows[1][4]), 0);
    assert_eq!(rows[2][2], "10/12/2026");
    assert_eq!(rows[2][9], "Feriado: Feriado de prueba");
}

// ---------------------------------------------------------------------------
// The controls on screen, per profile
// ---------------------------------------------------------------------------

/// The client router leaves a link to the browser when it carries
/// `download`; without it, it looks for a page at the CSV's URL and shows
/// "Página no encontrada.". Each "Generar" carries it, and what it points
/// at is a file for who sees it and a refusal for anybody else.
#[sqlx::test(migrations = "./migrations")]
async fn the_generar_links_download_their_report(pool: sqlx::PgPool) {
    company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let leader = login(&app, "lidia@control.test").await;
    let collaborator = login(&app, "ana@control.test").await;
    let now = instant(&pool, NEXT, "12:00").await;
    let reports = format!("{}?periodo=diario&fecha={D}", export::REPORTS_HREF);

    for session in [&admin, &leader] {
        let body = page(&app, &reports, session).await;
        let links = open_tags(&body, export::EXPORT_PATH);
        assert_eq!(links.len(), 2, "one per report: {body}");
        for (link, kind) in links.iter().zip(ReportKind::ALL) {
            assert!(link.starts_with("<a "), "{link}");
            assert_eq!(attr(link, "download"), Some(""), "{link}");
            let href = attr(link, "href").unwrap().replace("&amp;", "&");
            assert!(href.contains(&format!("tipo={}", kind.slug())), "{href}");
            let (status, headers, body) = export(&app, &href, session, now).await;
            assert_eq!(status, StatusCode::OK, "{href}: {body}");
            let sent_as = headers[CONTENT_DISPOSITION].to_str().unwrap();
            assert!(sent_as.starts_with("attachment; filename="), "{sent_as}");
            assert_eq!(headers[CONTENT_TYPE], "text/csv; charset=utf-8");

            let (status, _, body) = export(&app, &href, &collaborator, now).await;
            assert_eq!((status, body.as_str()), (StatusCode::FORBIDDEN, DENIED));
            let (status, _, _) = get(&app, &href, None, Some(now)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{href}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_controls_show_for_admin_and_leader_and_never_for_a_collaborator(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin@control.test").await;
    let leader = login(&app, "lidia@control.test").await;
    let collaborator = login(&app, "ana@control.test").await;

    let body = page(&app, "/panel/control-horario", &admin).await;
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert!(body.contains(">Generar reportes<"), "{body}");
    assert!(
        body.contains(r#"href="/panel/control-horario/reportes""#),
        "{body}"
    );
    assert!(body.contains(r#"aria-label="Descargar reporte""#), "{body}");
    assert!(
        body.contains(r#"href="/panel/control-horario?descargar=1""#),
        "{body}"
    );

    // The leader's links keep the period and filters the table is on.
    let filtered = format!(
        "/panel/control-horario?periodo=semanal&fecha=2026-12-07&personas={}",
        c.ana
    );
    let body = page(&app, &filtered, &leader).await;
    let reports = format!(
        r#"href="/panel/control-horario/reportes?periodo=semanal&amp;fecha=2026-12-07&amp;personas={}""#,
        c.ana
    );
    assert!(body.contains(&reports), "{reports}: {body}");
    let direct = format!(
        r#"href="/panel/control-horario?periodo=semanal&amp;fecha=2026-12-07&amp;personas={}&amp;descargar=1""#,
        c.ana
    );
    assert!(body.contains(&direct), "{direct}: {body}");

    // A collaborator is refused and has no report control.
    let body = page(&app, "/panel/control-horario", &collaborator).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("Generar reportes"), "{body}");
    assert!(
        !body.contains(r#"aria-label="Descargar reporte""#),
        "{body}"
    );
    assert!(!body.contains("reportes.csv"), "{body}");

    // The Approvals tab carries no period or filter for a report, so it
    // offers no report action that would silently use the defaults.
    let body = page(&app, "/panel/control-horario/aprobaciones", &admin).await;
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert!(!body.contains("Generar reportes"), "{body}");
    assert!(!body.contains("/panel/control-horario/reportes"), "{body}");
    let body = page(&app, "/panel/control-horario/aprobaciones", &collaborator).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("Generar reportes"), "{body}");

    // The download button opens the "Descargar reporte" drawer, whose form
    // is a plain GET to the route with the listing's filters. Without the
    // parameter the drawer is closed; with it, a reload opens it.
    let closed = page(&app, "/panel/control-horario", &admin).await;
    assert!(
        !closed.contains(r#"id="control-reporte-descargar""#),
        "{closed}"
    );
    let drawer_path = format!(
        "/panel/control-horario?periodo=semanal&fecha=2026-12-07&personas={}&descargar=1",
        c.ana
    );
    let body = page(&app, &drawer_path, &admin).await;
    let drawer = &body[body.find(r#"role="dialog""#).expect("the drawer")..];
    for text in [
        "Descargar reporte",
        "Configurar reporte",
        "Tipo de reporte",
        "Reporte consolidado",
        "Reporte detallado",
        "Descargar CSV",
        "Cancelar",
    ] {
        assert!(drawer.contains(text), "{text}: {drawer}");
    }
    assert!(
        drawer.contains(r#"action="/panel/control-horario/reportes.csv""#),
        "{drawer}"
    );
    assert!(drawer.contains(r#"method="get""#), "{drawer}");
    assert!(drawer.contains(r#"name="tipo""#), "{drawer}");
    assert!(drawer.contains(r#"name="periodo""#), "{drawer}");
    assert!(drawer.contains(r#"value="semanal""#), "{drawer}");
    assert!(drawer.contains(r#"name="personas""#), "{drawer}");

    // A refused reader gets the module's denial, not the drawer.
    let refused = page(&app, &drawer_path, &collaborator).await;
    assert!(refused.contains(DENIED), "{refused}");
    for absent in [
        r#"role="dialog""#,
        r#"id="control-reporte-descargar""#,
        "Descargar CSV",
        "Configurar reporte",
        "reportes.csv",
    ] {
        assert!(!refused.contains(absent), "{absent}: {refused}");
    }

    // "Generar reportes" opens the reports page with the same filters and a
    // plain link per report kind.
    let reports_path = format!(
        "/panel/control-horario/reportes?periodo=semanal&fecha=2026-12-07&personas={}",
        c.ana
    );
    let body = page(&app, &reports_path, &admin).await;
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    for text in [
        ">Reportes</h1>",
        "Reportes de horas",
        "El reporte usa el período y los filtros elegidos en Control horario.",
        "Volver a Control horario",
        "Reporte consolidado",
        "Reporte detallado",
        ">Generar<",
    ] {
        assert!(body.contains(text), "{text}: {body}");
    }
    assert!(
        !body.contains("Elegí el período y los colaboradores, y descargalo en CSV."),
        "{body}"
    );
    for kind in ReportKind::ALL {
        let query = Query {
            period: Period::Weekly,
            date: "2026-12-07".into(),
            people: vec![c.ana],
            ..Query::default()
        };
        let href = export::export_href(&query, kind).replace('&', "&amp;");
        let expected = format!(r#"href="{href}""#);
        assert!(body.contains(&expected), "{expected}: {body}");
    }
    assert!(
        body.contains(&format!(
            r#"href="/panel/control-horario?periodo=semanal&amp;fecha=2026-12-07&amp;personas={}""#,
            c.ana
        )),
        "{body}"
    );

    // A refused reader gets the module's denial on the reports page too,
    // with no report links.
    let refused = page(&app, &reports_path, &collaborator).await;
    assert!(refused.contains(DENIED), "{refused}");
    assert_eq!(refused.matches("<h1").count(), 1, "one title");
    for absent in [
        ">Generar<",
        "Reportes de horas",
        "Reporte consolidado",
        "Reporte detallado",
        "reportes.csv",
    ] {
        assert!(!refused.contains(absent), "{absent}: {refused}");
    }
}

//! Absences calendar tests (#46, S6): the privacy matrix of both server
//! fns over HTTP (what the serialized payload carries), the month bounds,
//! and both Calendario tabs through the real router.

use super::absences::{
    clip, ssr, Absence, AbsenceCalendar, AbsenceDetail, AbsentPerson, CompanyAbsences,
    TeamAbsenceCalendar,
};
use super::tests::{
    app, form_body, insert_request, login, org_b, page, post, region, resolved_resources,
    suspense_boundaries, type_id, user_with_legajo,
};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, nesting_violations, open_tags};
use axum::http::StatusCode;
use chrono::{Datelike, Local, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

const DENIED: &str = "No tenés permisos para esta acción.";

/// Demo organization: admin Ada; leader Lidia with reports Rita and Raúl;
/// leader Otto with report Olga; Pablo, an employee with no reports.
struct Org {
    rita: Uuid,
    raul: Uuid,
    olga: Uuid,
    pablo: Uuid,
}

async fn set_manager(pool: &sqlx::PgPool, employee: Uuid, manager: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
}

async fn org(pool: &sqlx::PgPool) -> Org {
    let admin = user_with_legajo(pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let lidia = user_with_legajo(pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    let rita = user_with_legajo(pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let raul = user_with_legajo(pool, "raul@nexo.test", "Raúl", Role::Employee).await;
    let otto = user_with_legajo(pool, "otto@nexo.test", "Otto", Role::Leader).await;
    let olga = user_with_legajo(pool, "olga@nexo.test", "Olga", Role::Employee).await;
    let pablo = user_with_legajo(pool, "pablo@nexo.test", "Pablo", Role::Employee).await;
    for (report, manager) in [(rita, lidia), (raul, lidia), (olga, otto), (lidia, admin)] {
        set_manager(pool, report, manager).await;
    }
    Org {
        rita,
        raul,
        olga,
        pablo,
    }
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// Requests of March 2030 (plus neighbours); returns their ids.
struct March {
    rita_sick: Uuid,
    rita_pending: Uuid,
    raul_rejected: Uuid,
    olga_before: Uuid,
    olga_after: Uuid,
    olga_april: Uuid,
    pablo_pending: Uuid,
}

async fn request(
    pool: &sqlx::PgPool,
    employee: Uuid,
    code: &str,
    (start, end): (NaiveDate, NaiveDate),
    status: &str,
    reason: Option<&str>,
) -> Uuid {
    let leave_type = type_id(pool, DEMO_ORG_ID, code).await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        employee,
        leave_type,
        (start, end),
        status,
        reason,
    )
    .await
}

async fn march(pool: &sqlx::PgPool, o: &Org) -> March {
    let m = |d| date(2030, 3, d);
    let rita_sick = request(
        pool,
        o.rita,
        "enfermedad",
        (m(2), m(4)),
        "approved",
        Some("rita-secreto"),
    )
    .await;
    let rita_pending = request(pool, o.rita, "vacaciones", (m(20), m(22)), "pending", None).await;
    let raul_rejected = request(pool, o.raul, "vacaciones", (m(10), m(11)), "rejected", None).await;
    let olga_before = request(
        pool,
        o.olga,
        "permiso",
        (date(2030, 2, 26), m(2)),
        "approved",
        Some("olga-secreto"),
    )
    .await;
    let olga_after = request(
        pool,
        o.olga,
        "vacaciones",
        (m(30), date(2030, 4, 3)),
        "approved",
        None,
    )
    .await;
    let olga_april = request(
        pool,
        o.olga,
        "vacaciones",
        (date(2030, 4, 10), date(2030, 4, 12)),
        "approved",
        None,
    )
    .await;
    let pablo_pending = request(pool, o.pablo, "permiso", (m(15), m(15)), "pending", None).await;
    // Another organization's approved absence the same month.
    let (tenant, vacation, _) = org_b(pool).await;
    let bruno: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.test', 'Ventas', '2023-01-02') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    insert_request(
        pool,
        tenant,
        bruno,
        vacation,
        (m(5), m(6)),
        "approved",
        None,
    )
    .await;
    March {
        rita_sick,
        rita_pending,
        raul_rejected,
        olga_before,
        olga_after,
        olga_april,
        pablo_pending,
    }
}

/// The `AuthUser` the session of `email` resolves to.
async fn auth(pool: &sqlx::PgPool, email: &str) -> AuthUser {
    let (id, role, employee_id): (Uuid, String, Option<Uuid>) =
        sqlx::query_as("SELECT id, role, employee_id FROM users WHERE email = $1")
            .bind(email)
            .fetch_one(pool)
            .await
            .unwrap();
    AuthUser {
        id,
        tenant_id: DEMO_ORG_ID,
        email: email.to_owned(),
        role: match role.as_str() {
            "admin" => Role::Admin,
            "leader" => Role::Leader,
            _ => Role::Employee,
        },
        employee_id,
        employee_full_name: None,
    }
}

fn detail(code: &str, name: &str, pending: bool) -> Option<AbsenceDetail> {
    Some(AbsenceDetail {
        code: code.into(),
        name: name.into(),
        pending,
    })
}

fn absence(start: NaiveDate, end: NaiveDate, detail: Option<AbsenceDetail>) -> Absence {
    Absence { start, end, detail }
}

/// The absences of `id` in `calendar`.
fn of(calendar: &AbsenceCalendar, id: Uuid) -> Vec<Absence> {
    person(calendar, id).absences.clone()
}

fn person(calendar: &AbsenceCalendar, id: Uuid) -> &AbsentPerson {
    calendar
        .people
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("{id} not listed"))
}

fn names(calendar: &AbsenceCalendar) -> Vec<&str> {
    calendar.people.iter().map(|p| p.name.as_str()).collect()
}

// ---------------------------------------------------------------------------
// Privacy matrix
// ---------------------------------------------------------------------------

/// The serialized company calendar of March 2030 for `email`.
async fn company_over_http(app: &axum::Router, email: &str) -> String {
    let session = login(app, email).await;
    let body = form_body(&[("month", "2030-03")]);
    let (status, _, text) = post(app, CompanyAbsences::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{email}: {text}");
    text
}

#[sqlx::test(migrations = "./migrations")]
async fn colleagues_only_receive_ausente_in_the_payload(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    let r = march(&pool, &o).await;
    let app = app(pool.clone());

    let text = company_over_http(&app, "pablo@nexo.test").await;
    // No leave type, status, comment or request id of anyone else.
    for leaked in [
        "Enfermedad",
        "enfermedad",
        "Vacaciones",
        "vacaciones",
        "rita-secreto",
        "olga-secreto",
        "approved",
        "status",
        "reason",
    ] {
        assert!(!text.contains(leaked), "{leaked} leaked: {text}");
    }
    for id in [
        r.rita_sick,
        r.rita_pending,
        r.olga_before,
        r.olga_after,
        r.pablo_pending,
    ] {
        assert!(!text.contains(&id.to_string()), "request id leaked: {text}");
    }
    // Rita's approved absence and Olga's two as bare ranges; Pablo's own
    // request with its type and status.
    assert_eq!(text.matches(r#""detail":null"#).count(), 3, "{text}");
    assert_eq!(text.matches(r#""pending":true"#).count(), 1, "{text}");
    assert!(
        text.contains(r#""name":"Permiso especial""#),
        "own type: {text}"
    );
    assert!(
        text.contains("2030-03-02") && text.contains("2030-02-26"),
        "{text}"
    );
    assert!(
        !text.contains("2030-03-20"),
        "a colleague's pending request: {text}"
    );
    assert!(!text.contains("Bruno"), "another tenant: {text}");

    let calendar = ssr::calendar(
        &pool,
        &auth(&pool, "pablo@nexo.test").await,
        ssr::Scope::Company,
        "2030-03",
        date(2030, 3, 9),
    )
    .await
    .unwrap();
    assert_eq!(
        of(&calendar, o.rita),
        [absence(date(2030, 3, 2), date(2030, 3, 4), None)]
    );
    assert_eq!(of(&calendar, o.raul), [], "rejected requests never show");
    assert_eq!(
        of(&calendar, o.olga),
        [
            absence(date(2030, 2, 26), date(2030, 3, 2), None),
            absence(date(2030, 3, 30), date(2030, 4, 3), None),
        ]
    );
    assert_eq!(
        of(&calendar, o.pablo),
        [absence(
            date(2030, 3, 15),
            date(2030, 3, 15),
            detail("permiso", "Permiso especial", true)
        )]
    );
    assert_eq!(person(&calendar, o.rita).area, "Analista");
    assert_eq!(
        names(&calendar),
        [
            "Ada Prueba",
            "Lidia Prueba",
            "Olga Prueba",
            "Otto Prueba",
            "Pablo Prueba",
            "Raúl Prueba",
            "Rita Prueba",
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn leaders_see_types_of_their_reports_only(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let app = app(pool.clone());

    let text = company_over_http(&app, "lidia@nexo.test").await;
    assert!(
        text.contains(r#""name":"Enfermedad""#),
        "a report's type: {text}"
    );
    assert!(
        !text.contains("olga-secreto") && !text.contains("rita-secreto"),
        "{text}"
    );
    assert!(
        !text.contains(r#""code":"permiso""#),
        "Olga's and Pablo's types: {text}"
    );

    let lidia = auth(&pool, "lidia@nexo.test").await;
    let calendar = ssr::calendar(
        &pool,
        &lidia,
        ssr::Scope::Company,
        "2030-03",
        date(2030, 3, 9),
    )
    .await
    .unwrap();
    assert_eq!(
        of(&calendar, o.rita),
        [
            absence(
                date(2030, 3, 2),
                date(2030, 3, 4),
                detail("enfermedad", "Enfermedad", false)
            ),
            absence(
                date(2030, 3, 20),
                date(2030, 3, 22),
                detail("vacaciones", "Vacaciones", true)
            ),
        ]
    );
    assert!(
        of(&calendar, o.olga).iter().all(|a| a.detail.is_none()),
        "another team"
    );
    assert_eq!(
        of(&calendar, o.pablo),
        [],
        "not a report: no pending requests"
    );

    // Gestión: the reports only, with every detail.
    let team = ssr::calendar(&pool, &lidia, ssr::Scope::Team, "2030-03", date(2030, 3, 9))
        .await
        .unwrap();
    assert_eq!(names(&team), ["Raúl Prueba", "Rita Prueba"]);
    assert_eq!(of(&team, o.rita), of(&calendar, o.rita));
    assert_eq!(of(&team, o.raul), []);
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_see_every_type_and_other_tenants_nothing(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let app = app(pool.clone());

    let text = company_over_http(&app, "admin@nexo.test").await;
    assert!(!text.contains(r#""detail":null"#), "{text}");
    assert!(
        !text.contains("Bruno") && !text.contains("Vacaciones B"),
        "{text}"
    );
    assert!(!text.contains("secreto"), "comments never travel: {text}");

    let admin = auth(&pool, "admin@nexo.test").await;
    for scope in [ssr::Scope::Company, ssr::Scope::Team] {
        let calendar = ssr::calendar(&pool, &admin, scope, "2030-03", date(2030, 3, 9))
            .await
            .unwrap();
        assert_eq!(calendar.people.len(), 7, "{scope:?}: the tenant");
        assert_eq!(
            of(&calendar, o.olga),
            [
                absence(
                    date(2030, 2, 26),
                    date(2030, 3, 2),
                    detail("permiso", "Permiso especial", false)
                ),
                absence(
                    date(2030, 3, 30),
                    date(2030, 4, 3),
                    detail("vacaciones", "Vacaciones", false)
                ),
            ]
        );
        assert_eq!(
            of(&calendar, o.pablo),
            [absence(
                date(2030, 3, 15),
                date(2030, 3, 15),
                detail("permiso", "Permiso especial", true)
            )]
        );
    }

    // Team calendar over HTTP: leaders and admins only.
    let session = login(&app, "pablo@nexo.test").await;
    let body = form_body(&[("month", "2030-03")]);
    let (status, _, text) = post(&app, TeamAbsenceCalendar::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");
    let session = login(&app, "lidia@nexo.test").await;
    let (status, _, text) = post(&app, TeamAbsenceCalendar::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(
        text.contains("Rita Prueba") && !text.contains("Olga"),
        "{text}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn month_bounds_keep_crossing_absences_and_clip_them(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    let r = march(&pool, &o).await;
    let _ = (r.raul_rejected, r.olga_april, r.rita_pending);
    let admin = auth(&pool, "admin@nexo.test").await;

    let calendar = ssr::calendar(
        &pool,
        &admin,
        ssr::Scope::Team,
        "2030-03",
        date(2026, 12, 7),
    )
    .await
    .unwrap();
    assert_eq!(calendar.first, date(2030, 3, 1));
    assert_eq!(calendar.today, date(2026, 12, 7));
    let (first, last) = (date(2030, 3, 1), date(2030, 3, 31));
    let clipped: Vec<_> = of(&calendar, o.olga)
        .iter()
        .map(|a| clip(a, first, last))
        .collect();
    assert_eq!(
        clipped,
        [
            Some((date(2030, 3, 1), date(2030, 3, 2))),
            Some((date(2030, 3, 30), date(2030, 3, 31))),
        ],
        "April's request is not listed"
    );
    assert_eq!(
        clip(
            &absence(date(2030, 4, 1), date(2030, 4, 2), None),
            first,
            last
        ),
        None
    );

    // April: the crossing request again, clipped at the other edge.
    let april = ssr::calendar(
        &pool,
        &admin,
        ssr::Scope::Team,
        "2030-04",
        date(2026, 12, 7),
    )
    .await
    .unwrap();
    let olga = of(&april, o.olga);
    assert_eq!(olga.len(), 2, "{olga:?}");
    assert_eq!(
        clip(&olga[0], date(2030, 4, 1), date(2030, 4, 30)),
        Some((date(2030, 4, 1), date(2030, 4, 3)))
    );

    // Empty or malformed: the month of `today`.
    for month in ["", "marzo", "2030-13"] {
        let calendar = ssr::calendar(&pool, &admin, ssr::Scope::Team, month, date(2026, 12, 7))
            .await
            .unwrap();
        assert_eq!(calendar.first, date(2026, 12, 1), "{month:?}");
        assert!(
            calendar.people.iter().all(|p| p.absences.is_empty()),
            "{month:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// A day of the server's current month.
fn this(n: u32) -> NaiveDate {
    Local::now().date_naive().with_day(n).unwrap()
}

/// Requests of the current month: Rita sick 2–4 (approved) and on
/// vacation 20–22 (pending), Olga on leave the 10th, Pablo the 15th
/// (pending).
async fn this_month(pool: &sqlx::PgPool) -> Org {
    let o = org(pool).await;
    request(
        pool,
        o.rita,
        "enfermedad",
        (this(2), this(4)),
        "approved",
        Some("rita-secreto"),
    )
    .await;
    request(
        pool,
        o.rita,
        "vacaciones",
        (this(20), this(22)),
        "pending",
        None,
    )
    .await;
    request(
        pool,
        o.olga,
        "permiso",
        (this(10), this(10)),
        "approved",
        None,
    )
    .await;
    request(
        pool,
        o.pablo,
        "permiso",
        (this(15), this(15)),
        "pending",
        None,
    )
    .await;
    o
}

/// The grid row of `name`.
fn row<'a>(grid: &'a str, name: &str) -> &'a str {
    grid.split("<tr")
        .find(|row| row.contains(&format!(">{name}</p>")))
        .unwrap_or_else(|| panic!("no row for {name}"))
}

/// `(tone, part, pending)` of every bar day of a row.
fn bars(row: &str) -> Vec<(&str, &str, bool)> {
    open_tags(row, "data-bar=")
        .into_iter()
        .map(|bar| {
            (
                attr(bar, "data-tone").unwrap(),
                attr(bar, "data-bar").unwrap(),
                attr(bar, "data-pending").is_some(),
            )
        })
        .collect()
}

fn month_name() -> String {
    crate::ui::calendar::period_label(crate::ui::CalendarPeriod::Month, this(1))
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

#[sqlx::test(migrations = "./migrations")]
async fn colleagues_calendar_tab_shows_ausente_and_their_own_types(pool: sqlx::PgPool) {
    this_month(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "pablo@nexo.test").await;

    let (status, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let tabs = open_tags(&body, r#"role="tab""#);
    assert_eq!(attr(tabs[1], "aria-selected"), Some("true"));
    assert!(!body.contains("Mis saldos"), "only the active panel");
    // Neither the HTML nor the streamed data carry a colleague's type.
    for leaked in ["Enfermedad", "enfermedad", "rita-secreto", "Feriado"] {
        assert!(!body.contains(leaked), "{leaked} in the page");
    }

    let panel = region(&body, r#"data-vacaciones="calendario""#);
    assert!(panel.contains(">Calendario de ausencias</h2>"), "{panel}");
    let grid = region(&body, r#"data-calendario="grid""#);
    let search = open_tags(grid, r#"id="vac-cal-buscar""#);
    assert_eq!(attr(search[0], "placeholder"), Some("Buscar persona"));
    assert!(grid.contains(">Todas las áreas</option>") && grid.contains(">Analista</option>"));
    assert!(grid.contains(">(7)</small>"), "everyone in the tenant");
    assert_eq!(open_tags(grid, r#"scope="colgroup""#).len(), 1);
    assert_eq!(open_tags(grid, "aria-current=\"date\"").len(), 1, "today");

    // Rita: her approved absence as "Ausente"; her pending one is not sent.
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("neutral", "first", false),
            ("neutral", "middle", false),
            ("neutral", "last", false)
        ]
    );
    assert!(rita.contains(">Ausente</span>"), "{rita}");
    let spoken = format!("Ausente, {}", super::format::date_range(this(2), this(4)));
    assert!(
        rita.contains(&format!(r#"<span class="sr-only">{spoken}</span>"#)),
        "{rita}"
    );
    let olga = row(grid, "Olga Prueba");
    assert_eq!(bars(olga), [("neutral", "single", false)]);
    assert!(olga.contains(">AUS</span>"), "{olga}");
    // Pablo's own request: its type, in process.
    let pablo = row(grid, "Pablo Prueba");
    assert_eq!(bars(pablo), [("warning", "single", true)]);
    assert!(pablo.contains(">PE</span>"), "{pablo}");
    let own = format!(
        "Permiso especial, en proceso, {}",
        super::format::date_range(this(15), this(15))
    );
    assert!(pablo.contains(&own), "{pablo}");

    // The legend lists only what is on screen.
    let legend = region(&body, r#"data-calendario="leyenda""#);
    assert!(legend.contains(">Permiso especial</span>") && legend.contains(">PE</small>"));
    assert!(legend.contains(">En proceso</span>") && legend.contains(">Ausente</span>"));
    assert!(
        !legend.contains(">Aprobada</span>") && !legend.contains("Vacaciones"),
        "{legend}"
    );
    assert!(
        legend.contains(&format!(">3 ausencias en {}</p>", month_name())),
        "{legend}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn gestion_calendar_tab_shows_the_team_with_every_type(pool: sqlx::PgPool) {
    this_month(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    let (status, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let tabs = open_tags(&body, r#"role="tab""#);
    assert!(attr(tabs[2], "aria-selected") == Some("true"), "{body}");
    let panel = region(&body, r#"data-gestion="calendario""#);
    assert!(panel.contains(">Calendario de ausencias</h2>"), "{panel}");
    assert_eq!(open_tags(&body, r#"data-gestion="por-alguien""#).len(), 1);
    assert!(
        !body.contains("Ausencias del equipo"),
        "the old month list is gone"
    );

    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(grid.contains(">(2)</small>"), "Lidia's reports: {grid}");
    assert!(!grid.contains("Olga") && !grid.contains("Pablo"), "{grid}");
    assert!(has_class(
        open_tags(grid, r#"id="gestion-cal-buscar""#)[0],
        "w-full"
    ));
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("danger", "first", false),
            ("danger", "middle", false),
            ("danger", "last", false),
            ("info", "first", true),
            ("info", "middle", true),
            ("info", "last", true),
        ]
    );
    assert!(rita.contains(">Enfermedad</span>") && rita.contains(">Vacaciones</span>"));
    assert!(!rita.contains("rita-secreto"), "{rita}");
    assert_eq!(bars(row(grid, "Raúl Prueba")), []);

    let legend = region(&body, r#"data-calendario="leyenda""#);
    for item in [
        ">Enfermedad</span>",
        ">ENF</small>",
        ">Vacaciones</span>",
        ">VAC</small>",
    ] {
        assert!(legend.contains(item), "{item}: {legend}");
    }
    assert!(legend.contains(">Aprobada</span>") && legend.contains(">En proceso</span>"));
    assert!(!legend.contains(">Ausente</span>"), "{legend}");
    assert!(
        legend.contains(&format!(">2 solicitudes en {}</p>", month_name())),
        "{legend}"
    );

    // Employees get the guard's error and no data.
    let session = login(&app, "rita@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(
        !body.contains("Raúl Prueba") && !body.contains("data-bar="),
        "{body}"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn both_calendars_stream_the_data_of_every_suspense(pool: sqlx::PgPool) {
    this_month(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    for (path, marker) in [
        ("/panel/vacaciones?tab=calendario", "Olga Prueba"),
        ("/panel/aprobaciones?tab=calendario", "Enfermedad"),
    ] {
        let (_, body) = page(&app, path, &session).await;
        let boundaries = suspense_boundaries(&body);
        let resources = resolved_resources(&body);
        assert!(boundaries >= 1, "{path}");
        assert!(
            resources.len() > boundaries,
            "{path}: {boundaries} boundaries, {} resources",
            resources.len()
        );
        assert!(
            resources.iter().any(|data| data.contains(marker)),
            "{path}: {marker} not streamed"
        );
    }
}

#[test]
fn bars_are_cut_at_the_month_edges() {
    use super::calendar::absence_cell;
    let (first, last) = (date(2030, 3, 1), date(2030, 3, 31));
    let absences = [
        absence(
            date(2030, 2, 26),
            date(2030, 3, 2),
            detail("permiso", "Permiso especial", false),
        ),
        absence(date(2030, 3, 30), date(2030, 4, 3), None),
    ];
    let cell = |d: u32| absence_cell(&absences, date(2030, 3, d), first, last);
    let ends = |d: u32| cell(d).and_then(|c| c.bar).map(|b| (b.first, b.last));

    assert_eq!(ends(1), Some((true, false)), "starts on the 1st on screen");
    assert_eq!(ends(2), Some((false, true)));
    assert_eq!(ends(3), None);
    assert_eq!(ends(30), Some((true, false)));
    assert_eq!(ends(31), Some((false, true)), "ends on the 31st on screen");
    // Two days on screen: the short code; the spoken text keeps the real dates.
    let start = cell(1).unwrap();
    assert_eq!(start.label, "PE");
    assert_eq!(
        start.description.as_deref(),
        Some("Permiso especial, aprobada, 26 feb – 2 mar 2030")
    );
    assert!(!start.pending);
    let away = cell(30).unwrap();
    assert_eq!(
        (away.label.as_str(), away.tone),
        ("AUS", crate::ui::StatusTone::Neutral)
    );
    assert_eq!(
        away.description.as_deref(),
        Some("Ausente, 30 mar – 3 abr 2030")
    );
    assert_eq!(super::absences::short_code("Vacaciones"), "VAC");
    assert_eq!(super::absences::short_code("Días de examen"), "DE");
}

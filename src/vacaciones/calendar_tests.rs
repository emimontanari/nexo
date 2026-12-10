//! Absences calendar tests (#46, S6, S7): the área scope and privacy
//! matrix of both server fns over HTTP (what the serialized payload
//! carries), the área overlaps of the request drawer, the month bounds,
//! and both Calendario tabs through the real router.

use super::absences::{
    clip, ssr, Absence, AbsenceCalendar, AbsentPerson, AreaAbsences, AreaOverlaps, LeaveKind,
    OverlapSummary, TeamAbsenceCalendar,
};
use super::tests::{
    app, form_body, insert_request, login, org_b, page, post, region, resolved_resources,
    suspense_boundaries, type_id, user_with_legajo,
};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, nesting_violations, open_tags};
use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

const DENIED: &str = "No tenés permisos para esta acción.";

/// Demo organization: admin Ada (no área); leader Lidia with reports Rita
/// and Raúl; leader Otto with report Olga; Pablo, an employee with no
/// reports. Áreas: Ventas (Lidia, Rita, Raúl, Pablo) and Compras (Otto,
/// Olga).
pub(super) struct Org {
    pub rita: Uuid,
    pub raul: Uuid,
    pub olga: Uuid,
    pub pablo: Uuid,
}

async fn set_manager(pool: &sqlx::PgPool, employee: Uuid, manager: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
}

/// A new department `name` of `tenant`; returns its id.
pub(super) async fn department(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn set_department(pool: &sqlx::PgPool, employee: Uuid, department: Uuid) {
    sqlx::query("UPDATE employees SET department_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(department)
        .execute(pool)
        .await
        .unwrap();
}

pub(super) async fn org(pool: &sqlx::PgPool) -> Org {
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
    let ventas = department(pool, DEMO_ORG_ID, "Ventas").await;
    let compras = department(pool, DEMO_ORG_ID, "Compras").await;
    for (employee, area) in [
        (lidia, ventas),
        (rita, ventas),
        (raul, ventas),
        (pablo, ventas),
        (otto, compras),
        (olga, compras),
    ] {
        set_department(pool, employee, area).await;
    }
    Org {
        rita,
        raul,
        olga,
        pablo,
    }
}

pub(super) fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// Requests of March 2030 (plus neighbours); returns their ids.
pub(super) struct March {
    pub rita_sick: Uuid,
    pub rita_pending: Uuid,
    pub raul_rejected: Uuid,
    pub olga_before: Uuid,
    pub olga_after: Uuid,
    pub olga_april: Uuid,
    pub pablo_pending: Uuid,
}

pub(super) async fn request(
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

pub(super) async fn march(pool: &sqlx::PgPool, o: &Org) -> March {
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
    // Another organization's approved absence the same month, in an área
    // of the same name.
    let (tenant, vacation, _) = org_b(pool).await;
    let ventas_b = department(pool, tenant, "Ventas").await;
    let bruno: Uuid = sqlx::query_scalar(
        "INSERT INTO employees \
         (tenant_id, first_name, last_name, email, position, department_id, hire_date) \
         VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.test', 'Ventas', $2, '2023-01-02') \
         RETURNING id",
    )
    .bind(tenant)
    .bind(ventas_b)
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
pub(super) async fn auth(pool: &sqlx::PgPool, email: &str) -> AuthUser {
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

fn kind(code: &str, name: &str) -> Option<LeaveKind> {
    Some(LeaveKind {
        code: code.into(),
        name: name.into(),
    })
}

fn absence(start: NaiveDate, end: NaiveDate, pending: bool, kind: Option<LeaveKind>) -> Absence {
    Absence {
        start,
        end,
        pending,
        kind,
        request: None,
    }
}

/// The absences of `id` in `calendar`, without their request ids (which
/// travel only where the detail opens: `calendar_timeline_tests`).
fn of(calendar: &AbsenceCalendar, id: Uuid) -> Vec<Absence> {
    let mut absences = person(calendar, id).absences.clone();
    for absence in &mut absences {
        absence.request = None;
    }
    absences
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
// Área scope and privacy matrix
// ---------------------------------------------------------------------------

/// The serialized área calendar of March 2030 for `email`.
async fn area_over_http(app: &axum::Router, email: &str) -> String {
    let session = login(app, email).await;
    let body = form_body(&[("month", "2030-03")]);
    let (status, _, text) = post(app, AreaAbsences::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{email}: {text}");
    text
}

/// The área calendar of March 2030 for `email`.
async fn area_calendar(pool: &sqlx::PgPool, email: &str) -> AbsenceCalendar {
    let user = auth(pool, email).await;
    ssr::calendar(pool, &user, ssr::Scope::Area, "2030-03", date(2030, 3, 9))
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn colleagues_see_their_area_with_status_but_no_type(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    let r = march(&pool, &o).await;
    let app = app(pool.clone());

    let text = area_over_http(&app, "pablo@nexo.test").await;
    // No leave type, comment or request id of anyone else (his own id
    // travels: it opens his detail), and nobody of another área or tenant
    // (Bruno's área has the same name).
    for leaked in [
        "Enfermedad",
        "enfermedad",
        "Vacaciones",
        "vacaciones",
        "rita-secreto",
        "olga-secreto",
        "approved",
        "rejected",
        "status",
        "reason",
        "Olga",
        "Otto",
        "Ada Prueba",
        "Compras",
        "Bruno",
    ] {
        assert!(!text.contains(leaked), "{leaked} leaked: {text}");
    }
    for id in [
        r.rita_sick,
        r.rita_pending,
        r.raul_rejected,
        r.olga_before,
        r.olga_after,
        r.olga_april,
    ] {
        assert!(!text.contains(&id.to_string()), "request id leaked: {text}");
    }
    // Rita's two absences without type but with their status; Pablo's
    // own request with its type.
    assert_eq!(text.matches(r#""kind":null"#).count(), 2, "{text}");
    assert_eq!(text.matches(r#""pending":true"#).count(), 2, "{text}");
    assert_eq!(text.matches(r#""pending":false"#).count(), 1, "{text}");
    assert!(
        text.contains(r#""name":"Permiso especial""#),
        "own type: {text}"
    );
    assert!(
        text.contains("2030-03-20"),
        "a colleague's pending request: {text}"
    );

    let calendar = area_calendar(&pool, "pablo@nexo.test").await;
    assert_eq!(calendar.area.as_deref(), Some("Ventas"));
    assert_eq!(
        names(&calendar),
        ["Lidia Prueba", "Pablo Prueba", "Raúl Prueba", "Rita Prueba"]
    );
    assert_eq!(
        of(&calendar, o.rita),
        [
            absence(date(2030, 3, 2), date(2030, 3, 4), false, None),
            absence(date(2030, 3, 20), date(2030, 3, 22), true, None),
        ]
    );
    assert_eq!(of(&calendar, o.raul), [], "rejected requests never show");
    assert_eq!(
        of(&calendar, o.pablo),
        [absence(
            date(2030, 3, 15),
            date(2030, 3, 15),
            true,
            kind("permiso", "Permiso especial")
        )]
    );
    assert_eq!(person(&calendar, o.rita).area, "Ventas");
}

#[sqlx::test(migrations = "./migrations")]
async fn viewers_without_area_see_only_themselves(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let app = app(pool.clone());

    // Ada (admin) has no área: in Mis vacaciones she sees only herself.
    let text = area_over_http(&app, "admin@nexo.test").await;
    for leaked in ["Rita", "Olga", "Pablo", "Bruno", "Enfermedad"] {
        assert!(!text.contains(leaked), "{leaked} leaked: {text}");
    }
    let calendar = area_calendar(&pool, "admin@nexo.test").await;
    assert_eq!(calendar.area, None);
    assert_eq!(names(&calendar), ["Ada Prueba"]);

    // Otto's área is Compras: his report Olga, with her types.
    let calendar = area_calendar(&pool, "otto@nexo.test").await;
    assert_eq!(calendar.area.as_deref(), Some("Compras"));
    assert_eq!(names(&calendar), ["Olga Prueba", "Otto Prueba"]);
    assert_eq!(
        of(&calendar, o.olga),
        [
            absence(
                date(2030, 2, 26),
                date(2030, 3, 2),
                false,
                kind("permiso", "Permiso especial")
            ),
            absence(
                date(2030, 3, 30),
                date(2030, 4, 3),
                false,
                kind("vacaciones", "Vacaciones")
            ),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn leaders_see_types_of_their_reports_only(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let app = app(pool.clone());

    let text = area_over_http(&app, "lidia@nexo.test").await;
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
        "Pablo's type: {text}"
    );
    assert!(!text.contains("Olga"), "another área: {text}");

    let calendar = area_calendar(&pool, "lidia@nexo.test").await;
    assert_eq!(
        of(&calendar, o.rita),
        [
            absence(
                date(2030, 3, 2),
                date(2030, 3, 4),
                false,
                kind("enfermedad", "Enfermedad")
            ),
            absence(
                date(2030, 3, 20),
                date(2030, 3, 22),
                true,
                kind("vacaciones", "Vacaciones")
            ),
        ]
    );
    assert_eq!(
        of(&calendar, o.pablo),
        [absence(date(2030, 3, 15), date(2030, 3, 15), true, None)],
        "not a report: the status, not the type"
    );

    // Gestión: the reports only, with every detail.
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let team = ssr::calendar(&pool, &lidia, ssr::Scope::Team, "2030-03", date(2030, 3, 9))
        .await
        .unwrap();
    assert_eq!(team.area, None);
    assert_eq!(names(&team), ["Raúl Prueba", "Rita Prueba"]);
    assert_eq!(of(&team, o.rita), of(&calendar, o.rita));
    assert_eq!(of(&team, o.raul), []);
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_see_every_type_of_the_tenant_in_gestion(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let app = app(pool.clone());

    let session = login(&app, "admin@nexo.test").await;
    let body = form_body(&[("month", "2030-03")]);
    let (status, _, text) = post(&app, TeamAbsenceCalendar::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains(r#""kind":null"#), "{text}");
    assert!(
        !text.contains("Bruno") && !text.contains("Vacaciones B"),
        "{text}"
    );
    assert!(!text.contains("secreto"), "comments never travel: {text}");

    let admin = auth(&pool, "admin@nexo.test").await;
    let calendar = ssr::calendar(&pool, &admin, ssr::Scope::Team, "2030-03", date(2030, 3, 9))
        .await
        .unwrap();
    assert_eq!(calendar.people.len(), 7, "the tenant");
    assert_eq!(
        of(&calendar, o.olga),
        [
            absence(
                date(2030, 2, 26),
                date(2030, 3, 2),
                false,
                kind("permiso", "Permiso especial")
            ),
            absence(
                date(2030, 3, 30),
                date(2030, 4, 3),
                false,
                kind("vacaciones", "Vacaciones")
            ),
        ]
    );
    assert_eq!(
        of(&calendar, o.pablo),
        [absence(
            date(2030, 3, 15),
            date(2030, 3, 15),
            true,
            kind("permiso", "Permiso especial")
        )]
    );
    assert_eq!(of(&calendar, o.raul), [], "rejected requests never show");

    // Team calendar over HTTP: leaders and admins only.
    let session = login(&app, "pablo@nexo.test").await;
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
            &absence(date(2030, 4, 1), date(2030, 4, 2), false, None),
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
// Área overlaps (request drawer)
// ---------------------------------------------------------------------------

/// `(names, approved, pending)` of an overlap summary.
fn counts(summary: &OverlapSummary) -> (Vec<&str>, u32, u32) {
    (
        summary.names.iter().map(String::as_str).collect(),
        summary.approved,
        summary.pending,
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn area_overlaps_count_the_area_with_inclusive_bounds(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let pablo = auth(&pool, "pablo@nexo.test").await;
    let ask = |start: &'static str, end: &'static str| {
        let (pool, pablo) = (pool.clone(), pablo.clone());
        async move { ssr::overlaps(&pool, &pablo, "", start, end).await.unwrap() }
    };

    // The whole month: Rita's approved and pending requests; his own
    // request, Raúl's rejected one, Olga (Compras) and Bruno (another
    // tenant) are not counted.
    let month = ask("2030-03-01", "2030-03-31").await;
    assert_eq!(counts(&month), (vec!["Rita Prueba"], 1, 1));
    assert_eq!(
        (month.start, month.end, month.person.as_str()),
        (date(2030, 3, 1), date(2030, 3, 31), "")
    );
    // Bounds are inclusive: the last day of one, the first of the other.
    assert_eq!(
        counts(&ask("2030-03-04", "2030-03-04").await),
        (vec!["Rita Prueba"], 1, 0)
    );
    assert_eq!(
        counts(&ask("2030-03-20", "2030-03-20").await),
        (vec!["Rita Prueba"], 0, 1)
    );
    assert_eq!(
        counts(&ask("2030-03-05", "2030-03-19").await),
        (vec![], 0, 0)
    );
    // Nobody of Ventas but Pablo the 15th; Raúl's rejected days are free.
    assert_eq!(
        counts(&ask("2030-03-10", "2030-03-15").await),
        (vec![], 0, 0)
    );

    // Rita sees Pablo's pending request.
    let rita = auth(&pool, "rita@nexo.test").await;
    let summary = ssr::overlaps(&pool, &rita, "", "2030-03-01", "2030-03-31")
        .await
        .unwrap();
    assert_eq!(counts(&summary), (vec!["Pablo Prueba"], 0, 1));

    // No área: nobody to collide with.
    let ada = auth(&pool, "admin@nexo.test").await;
    let summary = ssr::overlaps(&pool, &ada, "", "2030-03-01", "2030-03-31")
        .await
        .unwrap();
    assert_eq!(counts(&summary), (vec![], 0, 0));

    // Malformed or inverted dates are refused.
    for (start, end) in [("2030-03-10", "2030-03-01"), ("marzo", "2030-03-01")] {
        assert!(ssr::overlaps(&pool, &pablo, "", start, end).await.is_err());
    }

    // Over HTTP: names and counts only.
    let app = app(pool.clone());
    let session = login(&app, "pablo@nexo.test").await;
    let body = form_body(&[
        ("start", "2030-03-01"),
        ("end", "2030-03-31"),
        ("employee_id", ""),
    ]);
    let (status, _, text) = post(&app, AreaOverlaps::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("Rita Prueba"), "{text}");
    for leaked in [
        "Enfermedad",
        "enfermedad",
        "acaciones",
        "secreto",
        "Olga",
        "Bruno",
        "status",
    ] {
        assert!(!text.contains(leaked), "{leaked} leaked: {text}");
    }
    assert!(!text.contains(&o.rita.to_string()), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn area_overlaps_on_behalf_use_the_persons_area(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let (rita, olga) = (o.rita.to_string(), o.olga.to_string());
    let ask = |email: &'static str, person: String| {
        let pool = pool.clone();
        async move {
            let user = auth(&pool, email).await;
            ssr::overlaps(&pool, &user, &person, "2030-03-01", "2030-03-31").await
        }
    };

    // Lidia for Rita: Rita's área without Rita.
    let summary = ask("lidia@nexo.test", rita.clone()).await.unwrap();
    assert_eq!(counts(&summary), (vec!["Pablo Prueba"], 0, 1));
    assert_eq!(summary.person, rita);
    // The admin for Olga: Compras, where nobody else asked.
    let summary = ask("admin@nexo.test", olga.clone()).await.unwrap();
    assert_eq!(counts(&summary), (vec![], 0, 0));

    // Someone the viewer does not manage, or an employee asking for
    // someone else: the permission error.
    for (email, person) in [
        ("lidia@nexo.test", olga.clone()),
        ("pablo@nexo.test", rita.clone()),
        ("lidia@nexo.test", "no-es-un-id".to_owned()),
    ] {
        let err = ask(email, person).await.unwrap_err();
        assert!(err.to_string().contains(DENIED), "{email}: {err}");
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// A day of the current month in the demo company's zone.
pub(super) fn this(n: u32) -> NaiveDate {
    crate::leaves::clock_tests::demo_today()
        .with_day(n)
        .unwrap()
}

/// Requests of the current month: Rita sick 2–4 (approved) and on
/// vacation 20–22 (pending), Olga on leave the 10th, Pablo the 15th
/// (pending).
pub(super) async fn this_month(pool: &sqlx::PgPool) -> Org {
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

/// The timeline row of `name`.
fn row<'a>(grid: &'a str, name: &str) -> &'a str {
    region(grid, &format!(r#"data-persona="{name}""#))
}

/// `(state, first day, span, pending dashed)` of every bar of a row.
fn bars(row: &str) -> Vec<(&str, String, &str, bool)> {
    open_tags(row, "data-bar=")
        .into_iter()
        .map(|cell| {
            let at = row.find(cell).unwrap() + cell.len();
            let face = open_tags(&row[at..], "class=")[0];
            (
                attr(cell, "data-bar").unwrap(),
                attr(cell, "data-from").unwrap().to_owned(),
                attr(cell, "data-span").unwrap(),
                has_class(face, "border-dashed"),
            )
        })
        .collect()
}

fn month_name() -> String {
    super::format::month_long(this(1)).to_owned()
}

#[sqlx::test(migrations = "./migrations")]
async fn colleagues_calendar_tab_shows_their_area_by_status(pool: sqlx::PgPool) {
    this_month(&pool).await;
    // A month without holidays (S8 of `odd/tasks/politicas-empresa.md`
    // preloads the national ones): the calendar draws none.
    sqlx::query("DELETE FROM company_holidays")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "pablo@nexo.test").await;

    let (status, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let tabs = open_tags(&body, r#"role="tab""#);
    assert_eq!(attr(tabs[1], "aria-selected"), Some("true"));
    assert!(!body.contains("Mis saldos"), "only the active panel");
    // Neither the HTML nor the streamed data carry a colleague's type or
    // anyone of another área.
    for leaked in [
        "Enfermedad",
        "enfermedad",
        r#""code":"vacaciones""#,
        "rita-secreto",
        "Olga",
        "Compras",
        "Feriado:",
    ] {
        assert!(!body.contains(leaked), "{leaked} in the page");
    }

    let panel = region(&body, r#"data-vacaciones="calendario""#);
    assert!(panel.contains(">Calendario de tu área</h2>"), "{panel}");
    assert!(
        panel.contains(">Consultá las ausencias de tu área y planificá tus días.</p>"),
        "{panel}"
    );
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    let search = open_tags(toolbar, r#"id="vac-cal-buscar""#);
    assert_eq!(attr(search[0], "placeholder"), Some("Buscar persona"));
    assert!(toolbar.contains(">Tu área: Ventas</p>"), "{toolbar}");
    assert!(
        open_tags(toolbar, r#"id="vac-cal-area""#).is_empty(),
        "no área filter"
    );
    // "Solo con ausencias", off by default: everyone of Ventas, Lidia and
    // Raúl (only a rejected request) too.
    let chip = open_tags(toolbar, "aria-pressed=");
    assert_eq!(attr(chip[0], "aria-pressed"), Some("false"));
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(grid.contains(">4 de 4 · Ventas</small>"), "{grid}");
    assert!(grid.contains(r#"data-persona="Lidia Prueba""#), "{grid}");
    assert!(grid.contains(r#"data-persona="Raúl Prueba""#), "{grid}");
    assert_eq!(open_tags(grid, "aria-current=\"date\"").len(), 1, "today");

    // Rita: approved in green, requested in blue and dashed; no type.
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("aprobada", this(2).to_string(), "3", false),
            ("solicitada", this(20).to_string(), "3", true),
        ]
    );
    let month = month_name();
    for spoken in [
        format!("Rita Prueba, ausente del 2 al 4 de {month}, aprobada"),
        format!("Rita Prueba, ausente del 20 al 22 de {month}, solicitada"),
    ] {
        assert!(
            rita.contains(&format!(r#"aria-label="{spoken}""#)),
            "{spoken}: {rita}"
        );
    }
    assert!(rita.contains(">Ausente</span>"), "the label of a wide bar");
    // Pablo's own request: its type, blue because requested.
    let pablo = row(grid, "Pablo Prueba");
    assert_eq!(
        bars(pablo),
        [("solicitada", this(15).to_string(), "1", true)]
    );
    let own = format!("Pablo Prueba, Permiso especial el 15 de {month}, solicitada");
    assert!(pablo.contains(&own), "{pablo}");
    assert!(pablo.contains(">Permiso especial · "), "{pablo}");

    // The legend: both states, by color, shape and icon.
    let legend = region(&body, r#"data-calendario="leyenda""#);
    let states: Vec<_> = open_tags(legend, "data-estado=")
        .iter()
        .map(|s| attr(s, "data-estado").unwrap())
        .collect();
    assert_eq!(states, ["aprobada", "solicitada"]);
    assert!(legend.contains("Aprobada</li>") && legend.contains("Solicitada, sin aprobar</li>"));
    assert!(!legend.contains("Vacaciones"), "{legend}");

    // Without an área: only oneself, and why.
    let session = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    assert!(
        toolbar.contains(">No tenés un área asignada: ves solo tus ausencias.</p>"),
        "{toolbar}"
    );
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(grid.contains(">1 de 1 · Sin área</small>"), "{grid}");
    assert!(
        grid.contains(&format!(">Sin ausencias en {month}</small>")) && !grid.contains("Rita"),
        "{grid}"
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
    assert!(
        grid.contains(">2 de 2 · Tu equipo</small>"),
        "Lidia's reports: {grid}"
    );
    assert!(!grid.contains("Olga") && !grid.contains("Pablo"), "{grid}");
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    assert!(has_class(
        open_tags(toolbar, r#"id="gestion-cal-buscar""#)[0],
        "w-full"
    ));
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("aprobada", this(2).to_string(), "3", false),
            ("solicitada", this(20).to_string(), "3", true),
        ]
    );
    let month = month_name();
    assert!(rita.contains(&format!(
        "Rita Prueba, Enfermedad del 2 al 4 de {month}, aprobada"
    )));
    assert!(rita.contains(&format!(
        "Rita Prueba, Vacaciones del 20 al 22 de {month}, solicitada"
    )));
    assert!(!rita.contains("rita-secreto"), "{rita}");
    assert_eq!(bars(row(grid, "Raúl Prueba")), []);
    assert!(row(grid, "Raúl Prueba").contains(&format!(">Sin ausencias en {month}</small>")));

    // The admin: the tenant, with the área selector.
    let session = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(grid.contains(">7 de 7 · Toda la empresa</small>"), "{grid}");
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    assert_eq!(open_tags(toolbar, r#"id="gestion-cal-area""#).len(), 1);
    assert!(toolbar.contains(">Ventas · 4 personas</option>"));
    assert!(toolbar.contains(">Compras · 2 personas</option>"));
    assert_eq!(
        bars(row(grid, "Olga Prueba")),
        [("aprobada", this(10).to_string(), "1", false)]
    );
    assert!(!toolbar.contains("Tu área"), "{toolbar}");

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
        ("/panel/vacaciones?tab=calendario", "Pablo Prueba"),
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
    use super::timeline::bar;
    let (first, last) = (date(2030, 3, 1), date(2030, 3, 31));
    let before = absence(
        date(2030, 2, 26),
        date(2030, 3, 2),
        false,
        kind("permiso", "Permiso especial"),
    );
    let after = absence(date(2030, 3, 30), date(2030, 4, 3), true, None);

    // One bar per range, from the 1st or up to the 31st on screen.
    let start = bar("Olga", &before, first, last).unwrap();
    assert_eq!((start.from, start.to), (first, date(2030, 3, 2)));
    let end = bar("Olga", &after, first, last).unwrap();
    assert_eq!((end.from, end.to), (date(2030, 3, 30), last));
    // The spoken text keeps the real dates; approved green, requested
    // blue and dashed (the view draws `pending`).
    assert_eq!(
        start.spoken,
        "Olga, Permiso especial del 26 de febrero al 2 de marzo, aprobada"
    );
    assert!(!start.pending && end.pending);
    assert_eq!(
        end.spoken,
        "Olga, ausente del 30 de marzo al 3 de abril, solicitada"
    );
    assert_eq!(
        bar(
            "Olga",
            &absence(date(2030, 4, 1), date(2030, 4, 2), false, None),
            first,
            last
        ),
        None
    );
}

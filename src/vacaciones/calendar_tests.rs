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

/// A new department `name` of `tenant`; returns its id.
async fn department(pool: &sqlx::PgPool, tenant: Uuid, name: &str) -> Uuid {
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
    }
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
    // No leave type, comment or request id of anyone else, and nobody of
    // another área or tenant (Bruno's área has the same name).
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
        r.pablo_pending,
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
fn this(n: u32) -> NaiveDate {
    crate::leaves::clock_tests::demo_today()
        .with_day(n)
        .unwrap()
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
async fn colleagues_calendar_tab_shows_their_area_by_status(pool: sqlx::PgPool) {
    this_month(&pool).await;
    // A month without holidays (S8 of `odd/tasks/politicas-empresa.md`
    // preloads the national ones): the calendar draws none and its legend
    // keeps the markup it had before them.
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
        "Feriado",
    ] {
        assert!(!body.contains(leaked), "{leaked} in the page");
    }

    let panel = region(&body, r#"data-vacaciones="calendario""#);
    assert!(panel.contains(">Calendario de tu área</h2>"), "{panel}");
    assert!(
        panel.contains(">Consultá las ausencias de tu área y planificá tus días.</p>"),
        "{panel}"
    );
    let grid = region(&body, r#"data-calendario="grid""#);
    let search = open_tags(grid, r#"id="vac-cal-buscar""#);
    assert_eq!(attr(search[0], "placeholder"), Some("Buscar persona"));
    assert!(grid.contains(">Tu área: Ventas</p>"), "{grid}");
    assert!(
        open_tags(grid, r#"id="vac-cal-area""#).is_empty(),
        "no área filter"
    );
    // "Mostrar solo personas con solicitudes", on by default: Lidia and
    // Raúl (only a rejected request) are hidden.
    let switch = open_tags(grid, r#"role="switch""#);
    assert_eq!(switch.len(), 1, "{grid}");
    assert_eq!(attr(switch[0], "id"), Some("vac-cal-activas"));
    assert_eq!(attr(switch[0], "aria-checked"), Some("true"));
    assert!(grid.contains(">Mostrar solo personas con solicitudes</label>"));
    assert!(grid.contains(">(2)</small>"), "Rita and Pablo: {grid}");
    assert!(
        !grid.contains(">Lidia Prueba</p>") && !grid.contains(">Raúl Prueba</p>"),
        "{grid}"
    );
    assert_eq!(open_tags(grid, r#"scope="colgroup""#).len(), 1);
    assert_eq!(open_tags(grid, "aria-current=\"date\"").len(), 1, "today");

    // Rita: approved in green, requested in blue and dashed; no type.
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("success", "first", false),
            ("success", "middle", false),
            ("success", "last", false),
            ("info", "first", true),
            ("info", "middle", true),
            ("info", "last", true),
        ]
    );
    assert_eq!(rita.matches(">Ausente</span>").count(), 2, "{rita}");
    let range = super::format::date_range;
    for spoken in [
        format!("Ausente, aprobada, {}", range(this(2), this(4))),
        format!("Ausente, solicitada, {}", range(this(20), this(22))),
    ] {
        assert!(
            rita.contains(&format!(r#"<span class="sr-only">{spoken}</span>"#)),
            "{spoken}: {rita}"
        );
    }
    // Pablo's own request: its type as the label, blue because requested.
    let pablo = row(grid, "Pablo Prueba");
    assert_eq!(bars(pablo), [("info", "single", true)]);
    assert!(pablo.contains(">PE</span>"), "{pablo}");
    let own = format!(
        "Permiso especial, solicitada, {}",
        range(this(15), this(15))
    );
    assert!(pablo.contains(&own), "{pablo}");

    // The legend: both states, and only the types the viewer was sent.
    let legend = region(&body, r#"data-calendario="leyenda""#);
    let states = open_tags(legend, "data-estado=");
    let states: Vec<_> = states
        .iter()
        .map(|s| {
            (
                attr(s, "data-estado").unwrap(),
                attr(s, "data-tone").unwrap(),
            )
        })
        .collect();
    assert_eq!(states, [("solicitada", "info"), ("aprobada", "success")]);
    assert!(legend.contains(">Solicitada</span>") && legend.contains(">Aprobada</span>"));
    assert!(legend.contains(">Permiso especial</span>") && legend.contains(">PE</small>"));
    assert!(!legend.contains("Vacaciones"), "{legend}");
    assert!(
        legend.contains(&format!(">3 ausencias en {}</p>", month_name())),
        "{legend}"
    );
    // No blocked dates: nothing at all between the types and the total,
    // not even an empty marker (the markup of the legend before S7).
    assert!(!legend.contains("bloqueadas"), "{legend}");
    assert!(
        legend.contains(r#"</ul><p data-calendario="total""#),
        "{legend}"
    );

    // Without an área: only oneself, and why.
    let session = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(
        grid.contains(">No tenés un área asignada: ves solo tus ausencias.</p>"),
        "{grid}"
    );
    assert!(
        grid.contains(">(0)</small>") && !grid.contains("Rita"),
        "{grid}"
    );
    assert!(grid.contains("No hay solicitudes en este mes. "), "{grid}");
    assert!(
        grid.contains("Mostrar a todas las personas</button>"),
        "{grid}"
    );
    let legend = region(&body, r#"data-calendario="leyenda""#);
    assert!(
        !legend.contains(r#"aria-label="Tipos de licencia""#),
        "no types to show: {legend}"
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
    assert!(
        open_tags(grid, r#"role="switch""#).is_empty(),
        "Gestión lists everyone: {grid}"
    );
    assert!(!grid.contains("Olga") && !grid.contains("Pablo"), "{grid}");
    assert!(has_class(
        open_tags(grid, r#"id="gestion-cal-buscar""#)[0],
        "w-full"
    ));
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("success", "first", false),
            ("success", "middle", false),
            ("success", "last", false),
            ("info", "first", true),
            ("info", "middle", true),
            ("info", "last", true),
        ]
    );
    assert!(rita.contains(">Enfermedad</span>") && rita.contains(">Vacaciones</span>"));
    let range = super::format::date_range;
    assert!(rita.contains(&format!(
        "Enfermedad, aprobada, {}",
        range(this(2), this(4))
    )));
    assert!(rita.contains(&format!(
        "Vacaciones, solicitada, {}",
        range(this(20), this(22))
    )));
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
    assert!(legend.contains(">Solicitada</span>") && legend.contains(">Aprobada</span>"));
    assert!(
        !legend.contains(">Ausente</span>") && !legend.contains("En proceso"),
        "{legend}"
    );
    assert!(
        legend.contains(&format!(">2 solicitudes en {}</p>", month_name())),
        "{legend}"
    );

    // The admin: the tenant, with the área filter.
    let session = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(grid.contains(">(7)</small>"), "{grid}");
    assert_eq!(open_tags(grid, r#"id="gestion-cal-area""#).len(), 1);
    assert!(grid.contains(">Ventas</option>") && grid.contains(">Compras</option>"));
    assert_eq!(
        bars(row(grid, "Olga Prueba")),
        [("success", "single", false)]
    );
    assert!(!grid.contains("Tu área"), "{grid}");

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
    use super::calendar::absence_cell;
    let (first, last) = (date(2030, 3, 1), date(2030, 3, 31));
    let absences = [
        absence(
            date(2030, 2, 26),
            date(2030, 3, 2),
            false,
            kind("permiso", "Permiso especial"),
        ),
        absence(date(2030, 3, 30), date(2030, 4, 3), true, None),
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
    assert_eq!(
        start.tone,
        crate::ui::StatusTone::Success,
        "approved: green"
    );
    let away = cell(30).unwrap();
    assert_eq!(
        (away.label.as_str(), away.tone, away.pending),
        ("AUS", crate::ui::StatusTone::Info, true),
        "requested: blue and dashed"
    );
    assert_eq!(
        away.description.as_deref(),
        Some("Ausente, solicitada, 30 mar – 3 abr 2030")
    );
    assert_eq!(super::absences::short_code("Vacaciones"), "VAC");
    assert_eq!(super::absences::short_code("Días de examen"), "DE");
}

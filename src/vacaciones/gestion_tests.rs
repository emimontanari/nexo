//! "Gestión" tests: the permission matrix of every server fn (list,
//! export, bulk, on behalf), bulk decisions against the balance, the CSV,
//! and the page through the real router.

use std::collections::BTreeSet;

use super::team::{
    self, ssr, BulkDecideLeaves, CreateLeaveRequestFor, TeamLeaveRequests, TeamRequestsCsv,
};
use super::tests::{
    app, day, form_body, insert_request, login, org_b, page, pday, period, post, region,
    resolved_resources, suspense_boundaries, type_id, user_with_legajo,
};
use crate::auth::{AuthUser, Role};
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, nesting_violations, open_tags};
use axum::http::StatusCode;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

const DENIED: &str = "No tenés permisos para esta acción.";
use crate::leaves::NO_BALANCE;

/// Demo organization: an admin, leader Lidia with reports Rita and Raúl,
/// leader Otto with report Olga. Legajo ids.
pub(super) struct Team {
    pub admin: Uuid,
    pub lidia: Uuid,
    pub rita: Uuid,
    pub raul: Uuid,
    pub otto: Uuid,
    pub olga: Uuid,
}

async fn set_manager(pool: &sqlx::PgPool, employee: Uuid, manager: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
}

pub(super) async fn team(pool: &sqlx::PgPool) -> Team {
    let admin = user_with_legajo(pool, "admin@nexo.test", "Ada", Role::Admin).await;
    let lidia = user_with_legajo(pool, "lidia@nexo.test", "Lidia", Role::Leader).await;
    let rita = user_with_legajo(pool, "rita@nexo.test", "Rita", Role::Employee).await;
    let raul = user_with_legajo(pool, "raul@nexo.test", "Raúl", Role::Employee).await;
    let otto = user_with_legajo(pool, "otto@nexo.test", "Otto", Role::Leader).await;
    let olga = user_with_legajo(pool, "olga@nexo.test", "Olga", Role::Employee).await;
    for (report, manager) in [(rita, lidia), (raul, lidia), (olga, otto), (lidia, admin)] {
        set_manager(pool, report, manager).await;
    }
    Team {
        admin,
        lidia,
        rita,
        raul,
        otto,
        olga,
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

/// Org B with one employee and a pending request; `(employee, request)`.
pub(super) async fn org_b_request(pool: &sqlx::PgPool) -> (Uuid, Uuid) {
    let (tenant, vacation, _) = org_b(pool).await;
    let employee: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.test', 'Ventas', '2023-01-02') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    let request = insert_request(
        pool,
        tenant,
        employee,
        vacation,
        (day(3, 2), day(3, 2)),
        "pending",
        None,
    )
    .await;
    (employee, request)
}

pub(super) async fn pending(pool: &sqlx::PgPool, employee: Uuid, (from, to): (u32, u32)) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        pool,
        DEMO_ORG_ID,
        employee,
        vacation,
        (day(from, 1), day(to, 1)),
        "pending",
        None,
    )
    .await
}

pub(super) async fn status_of(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn request_count(pool: &sqlx::PgPool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(pool)
        .await
        .unwrap()
}

fn short(date: chrono::NaiveDate) -> String {
    super::format::short_date(date)
}

fn set(ids: &[Uuid]) -> BTreeSet<Uuid> {
    ids.iter().copied().collect()
}

/// Three days from a month from today: a leader loads no past dates (S2
/// of `odd/tasks/vacaciones-cierre.md`).
fn input(code: &str) -> LeaveRequestInput {
    let start = crate::leaves::clock_tests::demo_today() + chrono::Days::new(30);
    LeaveRequestInput {
        hours: None,
        leave_type_code: code.into(),
        start_date: start.to_string(),
        end_date: (start + chrono::Days::new(2)).to_string(),
        reason: Some("Cargada por su líder".into()),
    }
}

/// The last element marked `marker`: the streamed content of a
/// Suspense comes after its fallback.
fn last<'a>(html: &'a str, marker: &str) -> &'a str {
    let at = html.rfind(marker).expect(marker);
    let open = html[..at].rfind('<').unwrap();
    region(&html[open..], marker)
}

fn outcome<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

// ---------------------------------------------------------------------------
// Permission matrix
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn list_shows_reports_to_leaders_and_the_tenant_to_admins(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let rita = pending(&pool, t.rita, (2, 2)).await;
    let raul = pending(&pool, t.raul, (3, 3)).await;
    let olga = pending(&pool, t.olga, (4, 4)).await;
    let lidia = pending(&pool, t.lidia, (5, 5)).await;
    let admin = pending(&pool, t.admin, (6, 6)).await;
    org_b_request(&pool).await;

    let leader = auth(&pool, "lidia@nexo.test").await;
    let rows = ssr::requests(&pool, &leader).await.unwrap();
    let ids: Vec<Uuid> = rows.iter().map(|r| r.request.id).collect();
    assert_eq!(set(&ids), set(&[rita, raul]), "direct reports only");
    assert!(rows.iter().all(|r| r.can_decide), "pending reports");
    assert!(rows[0].email.ends_with("@nexo.test"));
    assert_eq!(rows[0].area, "Analista", "position without a department");

    let admin_user = auth(&pool, "admin@nexo.test").await;
    let rows = ssr::requests(&pool, &admin_user).await.unwrap();
    let ids: Vec<Uuid> = rows.iter().map(|r| r.request.id).collect();
    assert_eq!(
        set(&ids),
        set(&[rita, raul, olga, lidia, admin]),
        "tenant only"
    );
    let own = rows.iter().find(|r| r.request.id == admin).unwrap();
    assert!(!own.can_decide, "never one's own request");
    assert!(rows
        .iter()
        .filter(|r| r.request.id != admin)
        .all(|r| r.can_decide));

    // A resolved request is listed but not decidable.
    sqlx::query("UPDATE leave_requests SET status = 'approved' WHERE id = $1")
        .bind(rita)
        .execute(&pool)
        .await
        .unwrap();
    let rows = ssr::requests(&pool, &leader).await.unwrap();
    let resolved = rows.iter().find(|r| r.request.id == rita).unwrap();
    assert!(!resolved.can_decide);
}

#[sqlx::test(migrations = "./migrations")]
async fn employees_are_denied_every_gestion_endpoint(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let raul = pending(&pool, t.raul, (2, 2)).await;
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;
    let before = request_count(&pool).await;

    let id = raul.to_string();
    let rita = t.rita.to_string();
    let calls = [
        (TeamLeaveRequests::PATH, String::new()),
        (
            TeamRequestsCsv::PATH,
            form_body(&[("query[search]", ""), ("query[status]", "")]),
        ),
        (
            BulkDecideLeaves::PATH,
            form_body(&[("ids[0]", &id), ("approve", "true")]),
        ),
        (team::TeamLeaveBalances::PATH, String::new()),
        (
            CreateLeaveRequestFor::PATH,
            form_body(&[
                ("employee_id", &rita),
                ("input[leave_type_code]", "vacaciones"),
                ("input[start_date]", "2030-03-04"),
                ("input[end_date]", "2030-03-05"),
            ]),
        ),
    ];
    for (path, body) in calls {
        let (status, _, text) = post(&app, path, &body, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {text}");
        assert!(text.contains(DENIED), "{path}: {text}");
    }
    assert_eq!(status_of(&pool, raul).await, "pending");
    assert_eq!(request_count(&pool).await, before, "nothing created");
}

#[sqlx::test(migrations = "./migrations")]
async fn csv_exports_the_filtered_rows_of_the_viewer(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (day(2, 2), day(2, 4)),
        "pending",
        Some("Viaje, \"largo\""),
    )
    .await;
    pending(&pool, t.raul, (3, 3)).await;
    pending(&pool, t.olga, (4, 4)).await;
    org_b_request(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    let csv = |search: &str, status: &str| {
        form_body(&[
            ("query[search]", search),
            ("query[status]", status),
            ("query[sort]", "estado"),
            ("query[descending]", "false"),
        ])
    };
    let (status, _, body) = post(&app, TeamRequestsCsv::PATH, &csv("", ""), Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text: String = leptos::serde_json::from_str(&body).unwrap();
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 3, "header + Lidia's two reports: {text}");
    // A BOM first, and the legajo's state after the área (S6, S10 of
    // `odd/tasks/vacaciones-cierre.md`).
    assert!(lines[0].starts_with("\u{FEFF}Nombre,Correo,Área,Legajo,Tipo de licencia,Estado"));
    assert!(!text.contains("Olga") && !text.contains("Bruno"), "{text}");
    let y = day(1, 1).format("%Y").to_string();
    assert!(
        text.contains("Rita Prueba,rita@nexo.test,Analista,Activo,Vacaciones,Pendiente,"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            ",{y}-02-02,{y}-02-04,3 días,\"Viaje, \"\"largo\"\"\""
        )),
        "{text}"
    );

    // The search narrows the export exactly as the table.
    let (_, _, body) = post(
        &app,
        TeamRequestsCsv::PATH,
        &csv("RAÚL", ""),
        Some(&session),
    )
    .await;
    let text: String = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(
        text.split("\r\n").filter(|l| !l.is_empty()).count(),
        2,
        "{text}"
    );
    assert!(text.contains("Raúl Prueba"), "{text}");
    let (_, _, body) = post(
        &app,
        TeamRequestsCsv::PATH,
        &csv("", "approved"),
        Some(&session),
    )
    .await;
    let text: String = leptos::serde_json::from_str(&body).unwrap();
    assert_eq!(
        text.split("\r\n").filter(|l| !l.is_empty()).count(),
        1,
        "{text}"
    );
}

#[test]
fn csv_fields_are_quoted_and_formulas_neutralized() {
    assert_eq!(team::csv_field("Ana"), "Ana");
    assert_eq!(team::csv_field("Ríos, Ana"), "\"Ríos, Ana\"");
    assert_eq!(team::csv_field("dijo \"hola\""), "\"dijo \"\"hola\"\"\"");
    assert_eq!(team::csv_field("línea\nnueva"), "\"línea\nnueva\"");
    assert_eq!(team::csv_field("=SUM(A1)"), "'=SUM(A1)");
    assert_eq!(team::csv_field("+54 11"), "'+54 11");
    assert_eq!(team::csv_field("@x, y"), "\"'@x, y\"");
    assert_eq!(team::csv_field(""), "");
}

#[sqlx::test(migrations = "./migrations")]
async fn on_behalf_follows_the_reporting_line(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let (bruno, _) = org_b_request(&pool).await;
    let leader = auth(&pool, "lidia@nexo.test").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let before = request_count(&pool).await;

    for (who, target, expected) in [
        (&leader, t.olga, DENIED),
        (&leader, t.lidia, DENIED),
        (&leader, bruno, DENIED),
        (&admin, bruno, DENIED),
    ] {
        let result = ssr::create_for(&pool, who, &target.to_string(), &input("vacaciones")).await;
        assert_eq!(outcome(result), expected, "{} for {target}", who.email);
    }
    let result = ssr::create_for(&pool, &leader, "no-es-un-id", &input("vacaciones")).await;
    assert_eq!(outcome(result), DENIED);
    assert_eq!(request_count(&pool).await, before, "denials create nothing");

    // Same validation as one's own request.
    let mut bad = input("vacaciones");
    let start = chrono::NaiveDate::parse_from_str(&bad.start_date, "%Y-%m-%d").unwrap();
    bad.end_date = (start - chrono::Days::new(3)).to_string();
    let result = ssr::create_for(&pool, &leader, &t.rita.to_string(), &bad).await;
    assert_eq!(
        outcome(result),
        "La fecha de fin no puede ser anterior a la de inicio."
    );
    let result = ssr::create_for(&pool, &leader, &t.rita.to_string(), &input("nada")).await;
    assert_eq!(outcome(result), "Ese tipo de permiso no existe.");

    // A direct report (leader) and anyone in the tenant (admin): pending.
    let mine = ssr::create_for(&pool, &leader, &t.rita.to_string(), &input("vacaciones"))
        .await
        .unwrap();
    let other = ssr::create_for(&pool, &admin, &t.olga.to_string(), &input("enfermedad"))
        .await
        .unwrap();
    for (id, employee) in [(mine, t.rita), (other, t.olga)] {
        let (owner, status): (Uuid, String) =
            sqlx::query_as("SELECT employee_id, status FROM leave_requests WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((owner, status.as_str()), (employee, "pending"));
    }
    let _ = (t.raul, t.otto);
}

// ---------------------------------------------------------------------------
// Bulk decisions
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn bulk_approve_decides_each_row_and_never_overdraws(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    // Rita: 12 of her 14 days of the period in force used.
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (pday(1, 2), pday(1, 13)),
        "approved",
        None,
    )
    .await;
    let mut rows = Vec::new();
    for (employee, kind, (from, to), status) in [
        (t.rita, vacation, (pday(3, 2), pday(3, 3)), "pending"), // 14: fits
        (t.rita, vacation, (pday(4, 6), pday(4, 6)), "pending"), // 15: over
        (t.rita, permiso, (pday(4, 7), pday(4, 7)), "pending"),  // no balance
        (t.raul, vacation, (pday(5, 4), pday(5, 5)), "pending"),
        (t.raul, vacation, (pday(6, 1), pday(6, 1)), "approved"), // resolved
        (t.olga, vacation, (pday(6, 2), pday(6, 2)), "pending"),  // not hers
        (t.lidia, vacation, (pday(6, 3), pday(6, 3)), "pending"), // her own
    ] {
        rows.push(
            insert_request(&pool, DEMO_ORG_ID, employee, kind, (from, to), status, None).await,
        );
    }
    let leader = auth(&pool, "lidia@nexo.test").await;
    let mut ids: Vec<String> = rows.iter().map(Uuid::to_string).collect();
    ids.push("no-es-un-id".into());

    let result = ssr::bulk_decide(&pool, &leader, &ids, true).await.unwrap();

    let errors: Vec<Option<&str>> = result.rows.iter().map(|r| r.error.as_deref()).collect();
    assert_eq!(
        errors,
        [
            None,
            Some(NO_BALANCE),
            None,
            None,
            Some("La solicitud ya fue resuelta."),
            Some(DENIED),
            Some("No podés resolver tu propia solicitud."),
            Some("Id inválido."),
        ]
    );
    assert_eq!(
        result.summary(),
        format!(
            "3 aprobadas · 1 sin aprobar: {NO_BALANCE} · 1 sin aprobar: La solicitud ya fue resuelta. \
             · 1 sin aprobar: {DENIED} · 1 sin aprobar: No podés resolver tu propia solicitud. \
             · 1 sin aprobar: Id inválido."
        )
    );
    let statuses = [
        "approved", "pending", "approved", "approved", "approved", "pending", "pending",
    ];
    for (id, expected) in rows.iter().zip(statuses) {
        assert_eq!(status_of(&pool, *id).await, expected);
    }
    let summary = crate::leaves::ssr::summary(&pool, DEMO_ORG_ID, t.rita, period())
        .await
        .unwrap();
    assert_eq!((summary.used_days, summary.remaining_days), (14, 0));

    // Rejecting in bulk: the same rules, no balance involved (and a
    // reason, S4 of `vacaciones-cierre`).
    let result = ssr::bulk_decide_with(&pool, &leader, &ids[1..2], false, Some("Sin saldo"))
        .await
        .unwrap();
    assert_eq!(result.summary(), "1 rechazada");
    assert_eq!(status_of(&pool, rows[1]).await, "rejected");
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_decide_over_http_reports_each_row(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let rita = pending(&pool, t.rita, (2, 2)).await;
    let olga = pending(&pool, t.olga, (3, 3)).await;
    let (_, foreign) = org_b_request(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    let body = form_body(&[
        ("ids[0]", &rita.to_string()),
        ("ids[1]", &olga.to_string()),
        ("ids[2]", &foreign.to_string()),
        ("approve", "false"),
        ("reason", "Cierre de mes"),
    ]);
    let (status, _, text) = post(&app, BulkDecideLeaves::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let decided: team::BulkOutcome = leptos::serde_json::from_str(&text).unwrap();
    assert_eq!(
        decided.summary(),
        format!("1 rechazada · 1 sin rechazar: {DENIED} · 1 sin rechazar: La solicitud no existe.")
    );
    assert_eq!(status_of(&pool, rita).await, "rejected");
    assert_eq!(status_of(&pool, olga).await, "pending");
    assert_eq!(status_of(&pool, foreign).await, "pending");

    // Too many at once: nothing is decided.
    let many: Vec<String> = (0..=team::BULK_MAX).map(|_| olga.to_string()).collect();
    let leader = auth(&pool, "lidia@nexo.test").await;
    let result = ssr::bulk_decide(&pool, &leader, &many, true).await;
    assert_eq!(outcome(result), "Elegí hasta 200 solicitudes.");
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

/// Lidia's team with two pending requests and a resolved one, plus Olga's
/// (another team); returns the ids `(rita, raul pending, raul approved)`.
async fn seeded(pool: &sqlx::PgPool) -> (Team, [Uuid; 3]) {
    let t = team(pool).await;
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    let rita = insert_request(
        pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (pday(2, 2), pday(2, 4)),
        "pending",
        Some("gestion-stream"),
    )
    .await;
    let raul = pending(pool, t.raul, (3, 3)).await;
    let done = insert_request(
        pool,
        DEMO_ORG_ID,
        t.raul,
        vacation,
        (pday(1, 5), pday(1, 6)),
        "approved",
        None,
    )
    .await;
    pending(pool, t.olga, (4, 4)).await;
    (t, [rita, raul, done])
}

#[sqlx::test(migrations = "./migrations")]
async fn solicitudes_tab_lists_the_team_with_its_controls(pool: sqlx::PgPool) {
    let (_, [rita, _, done]) = seeded(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    let (status, body) = page(&app, "/panel/aprobaciones", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert!(has_class(open_tags(&body, "<h1")[0], "sr-only"));
    assert!(body.contains(">Gestión de vacaciones y permisos</h1>"));

    // Tabs: Solicitudes (2 pending), Saldos, Calendario.
    let tablist = last(&body, r#"role="tablist""#);
    let tabs = open_tags(tablist, r#"role="tab""#);
    let hrefs: Vec<&str> = tabs.iter().map(|tab| attr(tab, "href").unwrap()).collect();
    assert_eq!(
        hrefs,
        [
            "/panel/aprobaciones?tab=solicitudes",
            "/panel/aprobaciones?tab=saldos",
            "/panel/aprobaciones?tab=calendario",
        ]
    );
    assert_eq!(attr(tabs[0], "aria-selected"), Some("true"));
    assert!(region(tablist, r#"id="tab-tab-solicitudes""#).contains(">2</span>"));

    // Header with "Solicitar por alguien" (drawer closed).
    assert!(body.contains(">Solicitudes de tu equipo</h2>"));
    let behalf = open_tags(&body, r#"data-gestion="por-alguien""#);
    assert_eq!(behalf.len(), 1, "{body}");
    assert_eq!(attr(behalf[0], "aria-haspopup"), Some("dialog"));
    assert!(body.contains("Solicitar por alguien</button>"));
    assert!(!body.contains(r#"role="dialog""#), "drawer closed");

    // Toolbar, then the table: Lidia's reports only, pending first.
    let list = region(&body, r#"data-gestion="lista""#);
    assert_eq!(open_tags(list, r#"id="gestion-buscar""#).len(), 1);
    assert_eq!(
        attr(open_tags(list, r#"id="gestion-buscar""#)[0], "placeholder"),
        Some("Buscar por nombre o correo")
    );
    assert!(list.contains(">Todos los estados</option>"), "{list}");
    assert!(list.contains("Descargar CSV</button>"), "{list}");
    assert!(
        !list.contains(r#"role="toolbar""#),
        "no bulk bar without selection"
    );
    let keys: Vec<&str> = open_tags(list, "data-row-key=")
        .iter()
        .map(|row| attr(row, "data-row-key").unwrap())
        .collect();
    assert_eq!(keys.len(), 3, "{list}");
    assert_eq!(keys[2], done.to_string(), "resolved last");
    assert!(!list.contains("Olga"), "another team");
    for header in [
        "Nombre",
        "Tipo de licencia",
        "Estado",
        "Solicitada el",
        "Fechas",
        "Duración",
    ] {
        assert!(list.contains(header), "{header}");
    }
    assert!(list.contains(">Rita Prueba</p>") && list.contains(">rita@nexo.test · Analista</p>"));
    assert!(list.contains(r#"aria-label="Seleccionar la solicitud de Rita Prueba""#));
    // Every row has its menu ("Ver detalle"; decisions only if pending).
    let menus = open_tags(list, r#"aria-haspopup="menu""#);
    assert_eq!(menus.len(), 3, "{list}");
    let row = |id: Uuid| region(list, &format!(r#"data-row-key="{id}""#));
    assert!(row(rita).contains(r#"aria-label="Acciones de la solicitud de Rita Prueba""#));
    assert!(
        row(done).contains(r#"aria-haspopup="menu""#),
        "resolved: still the detail"
    );
    // "Fechas": start → end.
    let rita_row = row(rita);
    let start = rita_row
        .find(&format!(">{}<", short(pday(2, 2))))
        .expect("start");
    let arrow = rita_row.find(r#"data-icon="arrow-right""#).expect("arrow");
    let end = rita_row
        .find(&format!(">{}<", short(pday(2, 4))))
        .expect("end");
    assert!(start < arrow && arrow < end, "{rita_row}");
    assert!(!body.contains(r#"role="dialog""#), "detail closed");
    assert!(body.contains(">3 de 3<"), "footer");
}

#[sqlx::test(migrations = "./migrations")]
async fn saldos_and_calendario_tabs_show_the_team(pool: sqlx::PgPool) {
    let (t, _) = seeded(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    let (_, body) = page(&app, "/panel/aprobaciones?tab=saldos", &session).await;
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    assert!(body.contains(">Saldos de tu equipo</h2>"));
    assert_eq!(open_tags(&body, r#"data-gestion="por-alguien""#).len(), 1);
    let table = region(&body, r#"data-gestion="saldos""#);
    let rows = open_tags(table, "data-row-key=");
    assert_eq!(rows.len(), 6, "two people × three types: {table}");
    assert!(!table.contains("Olga"));
    let rita = region(table, &format!(r#"data-row-key="{}-vacaciones""#, t.rita));
    // 14 for the period, none approved, 3 pending (pending never deducts).
    let cells: Vec<&str> = rita.split("<td").skip(1).collect();
    assert!(cells[2].contains(">0 días<"), "{rita}");
    assert!(cells[3].contains(">14 días<"), "{rita}");
    assert!(cells[4].contains(">3 días<"), "{rita}");
    let raul = region(table, &format!(r#"data-row-key="{}-vacaciones""#, t.raul));
    assert!(
        raul.contains(">2 días<") && raul.contains(">12 días<"),
        "{raul}"
    );
    let sick = region(table, &format!(r#"data-row-key="{}-enfermedad""#, t.rita));
    assert!(sick.contains(">Sin tope<"), "{sick}");

    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    assert_eq!(open_tags(&body, r#"data-gestion="calendario""#).len(), 1);
    assert!(body.contains(">Calendario de ausencias</h2>"), "{body}");
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(
        grid.contains(r#"data-persona="Rita Prueba""#) && !grid.contains("Olga"),
        "{grid}"
    );
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn employees_get_the_guard_error_on_the_page(pool: sqlx::PgPool) {
    seeded(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "rita@nexo.test").await;

    for tab in ["solicitudes", "saldos"] {
        let (status, body) = page(&app, &format!("/panel/aprobaciones?tab={tab}"), &session).await;
        assert_eq!(status, StatusCode::OK);
        let error = last(&body, r#"role="alert""#);
        assert!(error.contains(DENIED), "{tab}: {error}");
        assert!(!body.contains("data-row-key"), "{tab}");
        assert!(!body.contains("Solicitar por alguien"), "{tab}");
        assert!(!body.contains("Raúl Prueba"), "{tab}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn gestion_streams_the_data_of_every_suspense(pool: sqlx::PgPool) {
    let (t, _) = seeded(&pool).await;
    let today = crate::leaves::clock_tests::demo_today();
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (today, today),
        "approved",
        None,
    )
    .await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;

    for (path, marker) in [
        ("/panel/aprobaciones", "gestion-stream"),
        ("/panel/aprobaciones?tab=saldos", "rita@nexo.test"),
        ("/panel/aprobaciones?tab=calendario", "Rita Prueba"),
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

pub(super) fn row(name: &str, status: &str, can_decide: bool) -> team::TeamRequest {
    team::TeamRequest {
        request: crate::leaves::LeaveRequestView {
            leave_type_unit: "days".to_owned(),
            hours: None,
            id: Uuid::new_v4(),
            leave_type_code: "vacaciones".into(),
            leave_type_name: "Vacaciones".into(),
            deducts_balance: true,
            start_date: day(2, 2),
            end_date: day(2, 3),
            days: 2,
            reason: None,
            status: status.into(),
            requested_on: day(1, 20),
            requester_id: Uuid::new_v4(),
            requester_name: name.into(),
            rejection_reason: None,
        },
        email: "x@nexo.test".into(),
        area: "Ventas".into(),
        can_decide,
        can_cancel: false,
        exception: None,
        inactive: false,
        can_annul: false,
        annulment: None,
    }
}

#[test]
fn selected_rows_show_the_bulk_bar() {
    use super::team_requests::{ListState, TeamRequestsList};
    use leptos::prelude::*;

    let rows = vec![
        row("Ana Ríos", "pending", true),
        row("Beto Soto", "pending", true),
        row("Ciro Paz", "approved", false),
    ];
    let html = Owner::new().with(|| {
        let state = ListState::new();
        // Two decidable rows (a resolved one would be pruned, S2 of
        // `gestion-aprobaciones-fixes.md`).
        state.selection.toggle(&rows[0].request.id.to_string());
        state.selection.toggle(&rows[1].request.id.to_string());
        let refresh = RwSignal::new(0);
        view! { <TeamRequestsList rows=rows.clone() state refresh/> }
            .into_view()
            .to_html()
    });

    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let bar = region(&html, r#"role="toolbar""#);
    assert_eq!(
        attr(open_tags(bar, "role=")[0], "aria-label"),
        Some("Acciones masivas")
    );
    assert!(bar.contains(">2 solicitudes seleccionadas</p>"), "{bar}");
    for label in [
        "Aprobar</button>",
        "Rechazar</button>",
        "Limpiar selección</button>",
    ] {
        assert!(bar.contains(label), "{label} in {bar}");
    }
    let selected = open_tags(&html, "data-selected");
    assert_eq!(selected.len(), 2, "{html}");
    assert!(selected.iter().all(|tag| has_class(tag, "bg-brand-50")));
    assert_eq!(open_tags(&html, r#"aria-haspopup="menu""#).len(), 3);
    assert!(html.contains(">3 de 3<"), "{html}");
    assert_eq!(
        super::team_requests::selected_requests(1),
        "1 solicitud seleccionada"
    );
}

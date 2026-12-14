//! The weekly grid of `/panel/turnos` (S9, S11, S13 and S14 of
//! `odd/tasks/asistencia.md`, T5a; artboards `01-grilla-semanal`,
//! `03-menus-de-celda` and `04-detalle-y-edicion`), over the HTML the server
//! renders for each profile and through the real endpoints its actions call.
//!
//! - RR.HH. sees every person, the drafts, the header counters and every
//!   writing control; a leader sees their own team read-only; a
//!   collaborator sees only their own published week, and nothing of a
//!   draft ever reaches their page.
//! - Each kind of cell (shift, split shift, overnight shift, holiday, rest,
//!   empty, conflict, pending removal) renders as designed, with the hours
//!   scheduled per person.
//! - The week lives in the URL (`?semana=`), any date opens its Monday to
//!   Sunday, and the default week comes from the company's clock.
//! - Every action the page wires (assign a rest day with its repetition,
//!   publish one change or all of them, delete an entry, clear a pattern's
//!   day, discard a change) is a real endpoint whose effect the page shows.
//!
//! No test depends on the machine's date: the week is a fixed one of 2026
//! (07/12 to 13/12, with the seeded non-working day of the 7th and holiday
//! of the 8th) and the default week is compared with the company's clock.

use axum::body::{to_bytes, Body};
use axum::http::{
    header::{ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use chrono::NaiveDate;
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

use super::assignment::ssr;
use super::assignment::{
    AssignRestDay, ClearScheduledDay, DeleteShiftEntry, DiscardScheduleChange, PublishSchedule,
    PublishScheduleChange,
};
use super::schedule::{
    PatternAssignmentDetails, PatternAssignmentInput, ShiftEntryDetails, ShiftEntryInput,
    DATE_INVALID,
};
use super::server::ssr as catalog;
use super::types::{PatternDayInput, PatternInput, RangeInput, ShiftInput};
use crate::auth::Role;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

const PASSWORD: &str = "turnos-pass-123";
/// The week every test shows: Monday 07/12/2026 to Sunday 13/12/2026.
const WEEK: &str = "/panel/turnos?semana=2026-12-07";

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

/// A legajo of the demo organization; returns its id.
async fn employee(pool: &sqlx::PgPool, email: &str, first: &str, manager: Option<Uuid>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, \
                                manager_id) \
         VALUES ($1, $2, 'Prueba', $3, 'Analista', '2024-03-01', $4) RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(first)
    .bind(email)
    .bind(manager)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A user of the demo organization signed in with `email`, for legajo
/// `employee_id`.
async fn user(pool: &sqlx::PgPool, email: &str, role: Role, employee_id: Uuid) {
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .bind(employee_id)
    .execute(pool)
    .await
    .unwrap();
}

/// The id of the seeded shift `name`.
async fn shift_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM shifts WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A repository shift with these ranges.
async fn new_shift(pool: &sqlx::PgPool, name: &str, color: &str, ranges: &[(&str, &str)]) -> Uuid {
    catalog::create(
        pool,
        DEMO_ORG_ID,
        &ShiftInput {
            name: name.into(),
            color: color.into(),
            ranges: ranges
                .iter()
                .map(|(start, end)| RangeInput::new(*start, *end))
                .collect(),
            description: String::new(),
        },
    )
    .await
    .unwrap()
}

/// Assigns `shift` to `employee_id` on `day`, once.
async fn assign(pool: &sqlx::PgPool, employee_id: Uuid, shift: Uuid, day: &str, holidays: bool) {
    ssr::assign_shift(
        pool,
        DEMO_ORG_ID,
        &ShiftEntryInput {
            employee_ids: vec![employee_id.to_string()],
            details: ShiftEntryDetails {
                date: day.into(),
                shift_id: shift.to_string(),
                new_shift: None,
                frequency: String::new(),
                until: String::new(),
                include_holidays: holidays,
            },
        },
    )
    .await
    .unwrap();
}

/// The people and the stored schedule of the fixed week.
struct Company {
    /// RR.HH.'s own legajo: a repeating pattern, published.
    paula: Uuid,
    /// The leader of Ana and Bruno.
    leo: Uuid,
    /// One shift, a split shift, a draft overnight shift, a rest day, the
    /// holiday and two empty days.
    ana: Uuid,
    /// A shift on the holiday and two overlapping shifts on Wednesday.
    bruno: Uuid,
    /// Nobody's report: one draft shift.
    carla: Uuid,
}

/// Seeds the company of the fixed week and signs nobody in yet.
///
/// Monday 07 and Tuesday 08 are seeded company holidays ("Puente turístico"
/// and "Inmaculada Concepción de María").
///
/// | person | Mon 07 | Tue 08 | Wed 09 | Thu 10 | Fri 11 | Sat 12 | Sun 13 |
/// |--------|--------|--------|--------|--------|--------|--------|--------|
/// | Ana    | Mañana (with holidays) | Feriado | Partido | Noche larga (draft) | – | rest | – |
/// | Bruno  | – (holiday) | Mañana (with holidays) | Mañana + Tarde (conflict) | – | – | – | – |
/// | Carla  | Mañana (draft, with holidays) | Feriado | – | – | – | – | – |
/// | Paula  | a three-day pattern from Monday that skips holidays: Feriado, Feriado, Mañana, Mañana, rest, Mañana, Mañana |
async fn company(pool: &sqlx::PgPool) -> Company {
    let paula = employee(pool, "rrhh@nexo.test", "Paula", None).await;
    user(pool, "rrhh@nexo.test", Role::Admin, paula).await;
    let leo = employee(pool, "lider@nexo.test", "Leo", None).await;
    user(pool, "lider@nexo.test", Role::Leader, leo).await;
    let ana = employee(pool, "ana@nexo.test", "Ana", Some(leo)).await;
    user(pool, "ana@nexo.test", Role::Employee, ana).await;
    let bruno = employee(pool, "bruno@nexo.test", "Bruno", Some(leo)).await;
    let carla = employee(pool, "carla@nexo.test", "Carla", None).await;

    let manana = shift_id(pool, "Mañana").await;
    let tarde = shift_id(pool, "Tarde").await;
    let partido = new_shift(
        pool,
        "Partido",
        "success",
        &[("09:00", "13:00"), ("14:00", "18:00")],
    )
    .await;
    let noche = new_shift(pool, "Noche larga", "done", &[("22:00", "06:00")]).await;
    let rotativa = catalog::create_pattern(
        pool,
        DEMO_ORG_ID,
        &PatternInput {
            name: "Rotativa".into(),
            description: String::new(),
            days: vec![
                PatternDayInput::of(manana),
                PatternDayInput::rest(),
                PatternDayInput::of(manana),
            ],
        },
    )
    .await
    .unwrap();

    // What is already published…
    assign(pool, ana, manana, "2026-12-07", true).await;
    assign(pool, ana, partido, "2026-12-09", false).await;
    ssr::assign_rest(
        pool,
        DEMO_ORG_ID,
        &super::schedule::RestDayInput {
            employee_ids: vec![ana.to_string()],
            date: "2026-12-12".into(),
            frequency: String::new(),
            until: String::new(),
        },
    )
    .await
    .unwrap();
    assign(pool, bruno, manana, "2026-12-08", true).await;
    assign(pool, bruno, manana, "2026-12-09", false).await;
    assign(pool, bruno, tarde, "2026-12-09", false).await;
    ssr::assign_pattern(
        pool,
        DEMO_ORG_ID,
        &PatternAssignmentInput {
            employee_ids: vec![paula.to_string()],
            details: PatternAssignmentDetails {
                pattern_id: rotativa.to_string(),
                start_date: "2026-12-07".into(),
                repeat: true,
                until: String::new(),
                include_holidays: false,
            },
        },
    )
    .await
    .unwrap();
    ssr::publish(pool, DEMO_ORG_ID).await.unwrap();

    // …and the two drafts.
    assign(pool, ana, noche, "2026-12-10", false).await;
    assign(pool, carla, manana, "2026-12-07", true).await;

    Company {
        paula,
        leo,
        ana,
        bruno,
        carla,
    }
}

/// The draft entry of `employee_id` on `day`.
async fn draft_entry(pool: &sqlx::PgPool, employee_id: Uuid, day: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM shift_entry_rules \
         WHERE tenant_id = $1 AND employee_id = $2 AND start_date = $3 \
           AND published_at IS NULL",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee_id)
    .bind(date(day))
    .fetch_one(pool)
    .await
    .unwrap()
}

// ---------------------------------------------------------------------------
// HTTP helpers
// ---------------------------------------------------------------------------

fn app(pool: sqlx::PgPool) -> axum::Router {
    crate::router::build_router(pool, get_configuration(None).unwrap().leptos_options)
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            let encode = |text: &str| -> String {
                text.bytes()
                    .map(|b| match b {
                        b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                            char::from(b).to_string()
                        }
                        b' ' => "+".to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect()
            };
            format!("{}={}", encode(key), encode(value))
        })
        .collect::<Vec<_>>()
        .join("&")
}

async fn text(response: axum::http::Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn post(
    app: &axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, Option<String>, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let session_cookie = response
        .headers()
        .get(SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_string());
    (status, session_cookie, text(response).await)
}

async fn login(app: &axum::Router, email: &str) -> String {
    let body = form_body(&[("email", email), ("password", PASSWORD)]);
    let (status, cookie, body) = post(app, crate::auth::Login::PATH, &body, None).await;
    assert_eq!(status, StatusCode::OK, "login for {email}: {body}");
    cookie
        .expect("login sets the session cookie")
        .strip_prefix("nexo_session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no session cookie: {body}"))
        .to_string()
}

/// The page at `path` as the browser receives it.
async fn page(app: &axum::Router, path: &str, session: &str) -> String {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(ACCEPT, "text/html")
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    text(response).await
}

/// The page's own section as it streams in: its header, its toolbar and
/// the grid (it holds no other `<section>`).
fn grid(body: &str) -> &str {
    let at = body
        .find(r#"data-turnos="grilla""#)
        .unwrap_or_else(|| panic!("no grid in the page: {body}"));
    let end = body[at..]
        .find("</section>")
        .unwrap_or_else(|| panic!("the grid does not close: {body}"));
    &body[at..at + end]
}

/// The cell of `employee_id` on `day`: its element up to the next cell or
/// row.
fn cell<'a>(body: &'a str, employee_id: Uuid, day: &str) -> &'a str {
    let marker = format!(r#"data-cell="{employee_id}:{day}""#);
    let start = body
        .find(&marker)
        .unwrap_or_else(|| panic!("no cell {marker}: {body}"));
    let open = body[..start].rfind('<').unwrap();
    let after = start + marker.len();
    let rest = &body[after..];
    let end = [r#"data-cell=""#, r#"data-person=""#, "</section>"]
        .iter()
        .filter_map(|next| rest.find(next))
        .min()
        .unwrap_or(rest.len());
    // Up to the opening `<` of the next cell or row.
    let end = rest[..end].rfind('<').unwrap_or(end);
    &body[open..after + end]
}

/// The person cell of `employee_id`.
fn person(body: &str, employee_id: Uuid) -> &str {
    let marker = format!(r#"data-person="{employee_id}""#);
    let start = body
        .find(&marker)
        .unwrap_or_else(|| panic!("no person {marker}: {body}"));
    let rest = &body[start..];
    let end = rest.find(r#"data-cell=""#).unwrap_or(rest.len());
    &rest[..end]
}

/// The opening tag of the cell's element.
fn cell_tag(cell: &str) -> &str {
    &cell[..=cell.find('>').unwrap()]
}

// ---------------------------------------------------------------------------
// What each profile sees
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_sees_everybody_the_drafts_the_counters_and_every_control(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "rrhh@nexo.test").await;
    let body = page(&app, WEEK, &session).await;
    let grid = grid(&body);

    // The header: title, draft chip and the two counters.
    assert!(body.contains(">Turnos laborales</h1>"), "{body}");
    assert!(grid.contains(r#"data-turnos="borrador""#), "{grid}");
    let conflicts = open_tags(grid, r#"data-turnos="conflictos""#);
    assert_eq!(conflicts.len(), 1, "{grid}");
    assert!(grid.contains(">Conflictos (1)<"), "{grid}");
    let publish = open_tags(grid, r#"data-turnos="publicar""#);
    assert_eq!(publish.len(), 1, "{grid}");
    assert!(publish[0].starts_with("<button"), "{}", publish[0]);
    assert!(!publish[0].contains(" disabled"), "{}", publish[0]);
    assert!(grid.contains(">Publicar (2)<"), "{grid}");

    // The toolbar: the weekly view, the range with its arrows, the assign
    // menu, the repository and full screen; the batch menu belongs to a
    // later unit and is not offered.
    assert!(grid.contains(r#"data-turnos="vista""#), "{grid}");
    assert!(grid.contains(">Semanal<"), "{grid}");
    assert!(
        !grid.contains(">Mensual<"),
        "no dead monthly option: {grid}"
    );
    assert!(grid.contains(">07/12/2026 al 13/12/2026<"), "{grid}");
    let previous = open_tags(grid, r#"aria-label="Semana anterior""#);
    assert_eq!(previous.len(), 1, "{grid}");
    assert_eq!(
        attr(previous[0], "href"),
        Some("/panel/turnos?semana=2026-11-30")
    );
    let next = open_tags(grid, r#"aria-label="Semana siguiente""#);
    assert_eq!(next.len(), 1, "{grid}");
    assert_eq!(
        attr(next[0], "href"),
        Some("/panel/turnos?semana=2026-12-14")
    );
    let add = open_tags(grid, r#"aria-label="Asignar""#);
    assert_eq!(add.len(), 1, "{grid}");
    assert_eq!(attr(add[0], "aria-haspopup"), Some("menu"));
    assert!(!grid.contains(r#"aria-label="Más acciones""#), "{grid}");
    for omitted in [
        "Pegar",
        "Seleccionar todo",
        "Duplicar planificación",
        "Copiar",
    ] {
        assert!(!grid.contains(omitted), "{omitted} is a later unit: {grid}");
    }
    let repository = open_tags(grid, ">Repositorio de turnos");
    assert!(
        grid.contains(r#"href="/admin/turnos""#),
        "the repository link: {repository:?}"
    );
    let full = open_tags(grid, r#"aria-label="Pantalla completa""#);
    assert_eq!(full.len(), 1, "{grid}");
    assert_eq!(attr(full[0], "aria-pressed"), Some("false"));
    assert!(
        grid.contains(r#"placeholder="Buscar colaborador o turno…""#),
        "{grid}"
    );
    for omitted in ["Sedes", "Ubicación"] {
        assert!(!grid.contains(omitted), "{omitted} is out of scope: {grid}");
    }

    // Everybody, in order, with the week's days as columns.
    assert!(grid.contains(">Colaborador (5/5)<"), "{grid}");
    for (index, label) in [
        "Lun, 07", "Mar, 08", "Mié, 09", "Jue, 10", "Vie, 11", "Sáb, 12", "Dom, 13",
    ]
    .iter()
    .enumerate()
    {
        assert!(grid.contains(&format!(">{label}<")), "{index}: {grid}");
    }
    let order: Vec<usize> = [c.ana, c.bruno, c.carla, c.leo, c.paula]
        .iter()
        .map(|id| grid.find(&format!(r#"data-person="{id}""#)).unwrap())
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");

    // The hours scheduled per person, drafts included for RR.HH.
    for (id, hours) in [
        (c.ana, "24h"),
        (c.bruno, "24h"),
        (c.carla, "08h"),
        (c.leo, "00h"),
        (c.paula, "32h"),
    ] {
        let row = person(grid, id);
        assert!(
            row.contains(&format!(">Horas programadas: {hours}<")),
            "{id}: {row}"
        );
    }

    // Every filled cell opens its menu; an empty one opens the assign
    // panel; a holiday is no control.
    let monday = cell(grid, c.ana, "2026-12-07");
    assert_eq!(attr(cell_tag(monday), "data-kind"), Some("shift"));
    let trigger = open_tags(monday, r#"aria-haspopup="menu""#);
    assert_eq!(trigger.len(), 1, "{monday}");
    assert_eq!(
        attr(trigger[0], "aria-label"),
        Some("Ana Prueba, lunes 7: Mañana, 09:00 - 17:00")
    );
    let empty = cell(grid, c.ana, "2026-12-11");
    assert_eq!(attr(cell_tag(empty), "data-kind"), Some("empty"));
    let trigger = open_tags(empty, "<button");
    assert_eq!(trigger.len(), 1, "{empty}");
    assert_eq!(attr(trigger[0], "aria-haspopup"), Some("dialog"));
    assert_eq!(
        attr(trigger[0], "aria-label"),
        Some("Ana Prueba, viernes 11: sin turno. Asignar")
    );
    let rest = cell(grid, c.ana, "2026-12-12");
    assert_eq!(
        open_tags(rest, r#"aria-haspopup="menu""#).len(),
        1,
        "{rest}"
    );
    let holiday = cell(grid, c.ana, "2026-12-08");
    assert!(open_tags(holiday, "<button").is_empty(), "{holiday}");

    // RR.HH. sees the drafts, marked as such.
    let draft = cell(grid, c.ana, "2026-12-10");
    assert_eq!(attr(cell_tag(draft), "data-draft"), Some("true"), "{draft}");
    assert!(draft.contains("Noche larga"), "{draft}");
    let published = cell(grid, c.ana, "2026-12-07");
    assert_eq!(attr(cell_tag(published), "data-draft"), None, "{published}");
    assert!(cell(grid, c.carla, "2026-12-07").contains("Mañana"));

    // No second main and no aside in the page itself.
    assert!(!grid.contains("<main"), "{grid}");
    assert!(!grid.contains("<aside"), "{grid}");
}

#[sqlx::test(migrations = "./migrations")]
async fn every_kind_of_cell_renders_as_designed(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "rrhh@nexo.test").await;
    let body = page(&app, WEEK, &session).await;
    let grid = grid(&body);

    // A shift: its colour, its name and its range.
    let shift = cell(grid, c.ana, "2026-12-07");
    let button = open_tags(shift, "<button")[0];
    for class in ["bg-brand-50", "border-brand-600", "text-brand-700"] {
        assert!(
            crate::test_support::has_class(button, class),
            "{class}: {button}"
        );
    }
    assert!(shift.contains(">Mañana<"), "{shift}");
    assert!(shift.contains(">09:00 - 17:00<"), "{shift}");

    // A split shift shows every range, in its own colour.
    let split = cell(grid, c.ana, "2026-12-09");
    let button = open_tags(split, "<button")[0];
    assert!(
        crate::test_support::has_class(button, "bg-success-subtle"),
        "{button}"
    );
    assert!(split.contains(">Partido<"), "{split}");
    assert!(split.contains(">09:00 - 13:00 · 14:00 - 18:00<"), "{split}");

    // An overnight shift keeps its range across midnight.
    let night = cell(grid, c.ana, "2026-12-10");
    assert!(night.contains(">22:00 - 06:00<"), "{night}");
    assert!(
        crate::test_support::has_class(open_tags(night, "<button")[0], "bg-done-subtle"),
        "{night}"
    );

    // A holiday names itself; a shift assigned with holidays wins over it.
    let holiday = cell(grid, c.ana, "2026-12-08");
    assert_eq!(attr(cell_tag(holiday), "data-kind"), Some("holiday"));
    assert!(holiday.contains(">Feriado<"), "{holiday}");
    assert_eq!(
        attr(cell_tag(holiday), "title"),
        Some("Inmaculada Concepción de María")
    );
    let worked = cell(grid, c.bruno, "2026-12-08");
    assert_eq!(attr(cell_tag(worked), "data-kind"), Some("shift"));
    assert!(worked.contains(">Mañana<"), "{worked}");

    // A rest day is the bed icon, named for the screen reader.
    let rest = cell(grid, c.ana, "2026-12-12");
    assert_eq!(attr(cell_tag(rest), "data-kind"), Some("rest"));
    assert!(rest.contains(r#"data-icon="bed""#), "{rest}");
    assert_eq!(
        attr(open_tags(rest, "<button")[0], "aria-label"),
        Some("Ana Prueba, sábado 12: día de descanso")
    );

    // A pattern's day off on a holiday it skips is the holiday.
    let skipped = cell(grid, c.paula, "2026-12-08");
    assert_eq!(attr(cell_tag(skipped), "data-kind"), Some("holiday"));

    // Two overlapping shifts are a conflict, and both are named.
    let conflict = cell(grid, c.bruno, "2026-12-09");
    assert_eq!(attr(cell_tag(conflict), "data-conflict"), Some("true"));
    assert!(conflict.contains("Mañana"), "{conflict}");
    assert!(conflict.contains("Tarde"), "{conflict}");
    assert!(conflict.contains("Turnos superpuestos."), "{conflict}");
    assert!(
        conflict.contains(r#"data-icon="triangle-alert""#),
        "{conflict}"
    );

    // A pattern's day on the non-working Monday is the holiday too.
    assert_eq!(
        attr(cell_tag(cell(grid, c.paula, "2026-12-07")), "title"),
        Some("Puente turístico")
    );

    // An empty day.
    let empty = cell(grid, c.bruno, "2026-12-13");
    assert_eq!(attr(cell_tag(empty), "data-kind"), Some("empty"));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_leader_sees_their_team_read_only(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lider@nexo.test").await;
    let body = page(&app, WEEK, &session).await;
    let grid = grid(&body);

    // Only the team, drafts included, with its counters.
    assert!(grid.contains(">Colaborador (2/2)<"), "{grid}");
    assert!(grid.contains(&format!(r#"data-person="{}""#, c.ana)));
    assert!(grid.contains(&format!(r#"data-person="{}""#, c.bruno)));
    for outside in [c.carla, c.paula] {
        assert!(
            !body.contains(&outside.to_string()),
            "{outside} is not in the team"
        );
    }
    assert!(!body.contains("Carla"), "{body}");
    assert!(grid.contains(r#"data-turnos="borrador""#), "{grid}");
    assert!(grid.contains(">Conflictos (1)<"), "{grid}");
    assert!(cell(grid, c.ana, "2026-12-10").contains("Noche larga"));
    assert!(person(grid, c.ana).contains(">Horas programadas: 24h<"));

    // No control that writes: no publish, no assign, no cell menus, no
    // empty-cell panel, no repository.
    assert!(!grid.contains(r#"data-turnos="publicar""#), "{grid}");
    assert!(!grid.contains("Publicar ("), "{grid}");
    assert!(!grid.contains(r#"aria-label="Asignar""#), "{grid}");
    assert!(!grid.contains(r#"aria-haspopup="menu""#), "{grid}");
    assert!(!grid.contains(r#"aria-haspopup="dialog""#), "{grid}");
    assert!(!grid.contains(r#"href="/admin/turnos""#), "{grid}");
    let monday = cell(grid, c.ana, "2026-12-07");
    assert!(open_tags(monday, "<button").is_empty(), "{monday}");
    assert!(monday.contains(">Mañana<"), "{monday}");

    // The week is still navigable.
    assert_eq!(
        attr(
            open_tags(grid, r#"aria-label="Semana siguiente""#)[0],
            "href"
        ),
        Some("/panel/turnos?semana=2026-12-14")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_collaborator_sees_only_their_own_published_week(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;
    let body = page(&app, WEEK, &session).await;
    let grid = grid(&body);

    // Only their own row, with what is published.
    assert!(grid.contains(">Colaborador (1/1)<"), "{grid}");
    for other in [c.bruno, c.carla, c.paula] {
        assert!(!body.contains(&other.to_string()), "{other}");
    }
    assert!(cell(grid, c.ana, "2026-12-07").contains(">Mañana<"));
    assert!(cell(grid, c.ana, "2026-12-09").contains(">Partido<"));
    assert_eq!(
        attr(cell_tag(cell(grid, c.ana, "2026-12-12")), "data-kind"),
        Some("rest")
    );
    assert_eq!(
        attr(cell_tag(cell(grid, c.ana, "2026-12-08")), "data-kind"),
        Some("holiday")
    );
    // The draft never reaches the page, not even its data.
    assert_eq!(
        attr(cell_tag(cell(grid, c.ana, "2026-12-10")), "data-kind"),
        Some("empty")
    );
    assert!(!body.contains("Noche larga"), "a draft reached the person");
    assert!(person(grid, c.ana).contains(">Horas programadas: 16h<"));

    // No draft marker, no counters, no menus, no controls that write.
    assert!(!grid.contains(r#"data-draft="true""#), "{grid}");
    assert!(!grid.contains(r#"data-turnos="borrador""#), "{grid}");
    assert!(!grid.contains("Borrador"), "{grid}");
    assert!(!grid.contains("Conflictos ("), "{grid}");
    assert!(!grid.contains("Publicar ("), "{grid}");
    assert!(!grid.contains(r#"aria-haspopup="menu""#), "{grid}");
    assert!(!grid.contains(r#"aria-haspopup="dialog""#), "{grid}");
    assert!(!grid.contains(r#"aria-label="Asignar""#), "{grid}");
    assert!(!grid.contains(r#"href="/admin/turnos""#), "{grid}");
    assert!(
        open_tags(cell(grid, c.ana, "2026-12-11"), "<button").is_empty(),
        "an empty day is no control"
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_week_lives_in_the_url_and_defaults_to_the_company_week(pool: sqlx::PgPool) {
    company(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "rrhh@nexo.test").await;

    // Any day opens its Monday to Sunday.
    let body = page(&app, "/panel/turnos?semana=2026-12-10", &session).await;
    let shown = grid_of(&body);
    assert!(shown.contains(">07/12/2026 al 13/12/2026<"), "{shown}");
    assert_eq!(
        attr(
            open_tags(shown, r#"aria-label="Semana anterior""#)[0],
            "href"
        ),
        Some("/panel/turnos?semana=2026-11-30")
    );

    // A week that crosses the year.
    let body = page(&app, "/panel/turnos?semana=2026-12-31", &session).await;
    let shown = grid_of(&body);
    assert!(shown.contains(">28/12/2026 al 03/01/2027<"), "{shown}");
    assert!(shown.contains(">Lun, 28<"), "{shown}");
    assert!(shown.contains(">Dom, 03<"), "{shown}");
    assert_eq!(
        attr(
            open_tags(shown, r#"aria-label="Semana siguiente""#)[0],
            "href"
        ),
        Some("/panel/turnos?semana=2027-01-04")
    );

    // Without a week, the company's own (never the machine's date).
    let today = crate::leaves::clock::today(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let (monday, sunday) = super::schedule::week_of(today);
    let body = page(&app, "/panel/turnos", &session).await;
    let shown = grid_of(&body);
    let label = format!(
        ">{} al {}<",
        monday.format("%d/%m/%Y"),
        sunday.format("%d/%m/%Y")
    );
    assert!(shown.contains(&label), "{label}: {shown}");

    // A week that is not a date says so.
    let body = page(&app, "/panel/turnos?semana=diciembre", &session).await;
    assert!(body.contains(DATE_INVALID), "{body}");
}

// ---------------------------------------------------------------------------
// The actions the page wires, through the real endpoints
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_rest_day_is_assigned_with_its_repetition_as_a_draft(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;

    // "Asignar descanso" of Ana's empty Friday, repeating every week.
    let body = form_body(&[
        ("input[employee_ids][0]", &c.ana.to_string()),
        ("input[employee_ids][1]", &c.bruno.to_string()),
        ("input[date]", "2026-12-11"),
        ("input[frequency]", "weekly"),
        ("input[until]", ""),
    ]);
    let (status, _, said) = post(&app, AssignRestDay::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "2"), "{said}");

    let body = page(&app, WEEK, &admin).await;
    let grid = grid(&body);
    for id in [c.ana, c.bruno] {
        let friday = cell(grid, id, "2026-12-11");
        assert_eq!(
            attr(cell_tag(friday), "data-kind"),
            Some("rest"),
            "{friday}"
        );
        assert_eq!(
            attr(cell_tag(friday), "data-draft"),
            Some("true"),
            "{friday}"
        );
    }
    assert!(grid.contains(">Publicar (4)<"), "{grid}");
    // The repetition reaches the next week.
    let body = page(&app, "/panel/turnos?semana=2026-12-14", &admin).await;
    assert_eq!(
        attr(
            cell_tag(cell(grid_of(&body), c.ana, "2026-12-18")),
            "data-kind"
        ),
        Some("rest")
    );
    // The person does not see it yet.
    let ana = login(&app, "ana@nexo.test").await;
    let body = page(&app, WEEK, &ana).await;
    assert_eq!(
        attr(
            cell_tag(cell(grid_of(&body), c.ana, "2026-12-11")),
            "data-kind"
        ),
        Some("empty")
    );
}

/// [`grid`] of a page held in another binding.
fn grid_of(body: &str) -> &str {
    grid(body)
}

#[sqlx::test(migrations = "./migrations")]
async fn publishing_one_change_or_all_of_them_reaches_the_person(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;
    let ana = login(&app, "ana@nexo.test").await;

    // "Publicar turno" of Ana's Thursday: only that change goes out.
    let night = draft_entry(&pool, c.ana, "2026-12-10").await;
    let body = form_body(&[("id", &night.to_string())]);
    let (status, _, said) = post(&app, PublishScheduleChange::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"));
    let body = page(&app, WEEK, &ana).await;
    assert!(cell(grid(&body), c.ana, "2026-12-10").contains(">Noche larga<"));
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    assert!(grid_admin.contains(">Publicar (1)<"), "{grid_admin}");
    assert_eq!(
        attr(
            cell_tag(cell(grid_admin, c.ana, "2026-12-10")),
            "data-draft"
        ),
        None
    );

    // "Publicar (n)": everything goes out, and the button turns off.
    let (status, _, said) = post(&app, PublishSchedule::PATH, "", Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"));
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    assert!(grid_admin.contains(">Publicar (0)<"), "{grid_admin}");
    let publish = open_tags(grid_admin, r#"data-turnos="publicar""#)[0];
    assert!(publish.contains(" disabled"), "{publish}");
    assert!(
        !grid_admin.contains(r#"data-turnos="borrador""#),
        "{grid_admin}"
    );
    assert!(!grid_admin.contains(r#"data-draft="true""#), "{grid_admin}");
}

#[sqlx::test(migrations = "./migrations")]
async fn deleting_an_entry_and_clearing_a_pattern_day_then_discarding(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;

    // "Eliminar" of a draft entry: it goes away, and the non-working
    // Monday under it shows again.
    let carla = draft_entry(&pool, c.carla, "2026-12-07").await;
    let body = form_body(&[("id", &carla.to_string())]);
    let (status, _, said) = post(&app, DeleteShiftEntry::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    let monday = cell(grid_admin, c.carla, "2026-12-07");
    assert_eq!(attr(cell_tag(monday), "data-kind"), Some("holiday"));
    assert!(!monday.contains("Mañana"), "{monday}");
    assert!(person(grid_admin, c.carla).contains(">Horas programadas: 00h<"));
    assert!(grid_admin.contains(">Publicar (1)<"), "{grid_admin}");

    // "Eliminar" of a published day: a pending removal, still offered.
    let monday: Uuid = sqlx::query_scalar(
        "SELECT id FROM shift_entry_rules WHERE employee_id = $1 AND start_date = $2",
    )
    .bind(c.ana)
    .bind(date("2026-12-07"))
    .fetch_one(&pool)
    .await
    .unwrap();
    let body = form_body(&[("id", &monday.to_string())]);
    let (status, _, said) = post(&app, DeleteShiftEntry::PATH, &body, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let body = page(&app, WEEK, &admin).await;
    let removing = cell(grid(&body), c.ana, "2026-12-07");
    assert_eq!(attr(cell_tag(removing), "data-kind"), Some("removing"));
    assert_eq!(attr(cell_tag(removing), "data-draft"), Some("true"));
    assert!(removing.contains("Se quita al publicar"), "{removing}");
    assert_eq!(open_tags(removing, r#"aria-haspopup="menu""#).len(), 1);
    // The person keeps it until it is published.
    let ana = login(&app, "ana@nexo.test").await;
    let body = page(&app, WEEK, &ana).await;
    assert!(cell(grid(&body), c.ana, "2026-12-07").contains(">Mañana<"));

    // "Eliminar" of a pattern's day: that day is cleared.
    let body = form_body(&[
        ("input[employee_ids][0]", &c.paula.to_string()),
        ("input[date]", "2026-12-09"),
    ]);
    let (status, _, said) = post(&app, ClearScheduledDay::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"), "{said}");
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    let cleared = cell(grid_admin, c.paula, "2026-12-09");
    assert_eq!(
        attr(cell_tag(cleared), "data-kind"),
        Some("empty"),
        "{cleared}"
    );
    assert!(person(grid_admin, c.paula).contains(">Horas programadas: 24h<"));
    // The rest of the pattern is untouched.
    assert!(cell(grid_admin, c.paula, "2026-12-10").contains(">Mañana<"));

    // Discarding that change brings the pattern's day back.
    let clear = draft_entry(&pool, c.paula, "2026-12-09").await;
    let body = form_body(&[("id", &clear.to_string())]);
    let (status, _, said) = post(&app, DiscardScheduleChange::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"));
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    assert!(cell(grid_admin, c.paula, "2026-12-09").contains(">Mañana<"));
    assert!(person(grid_admin, c.paula).contains(">Horas programadas: 32h<"));
}

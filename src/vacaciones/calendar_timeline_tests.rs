//! The timeline calendar (S6 of `odd/tasks/licencias-referencia.md`,
//! artboard `design/calendario-ausencias/02-linea-de-tiempo.html`): the
//! server's additions (request ids only where the detail opens, the
//! admin's área choice, the per-day count against the área cap, the
//! summary by the company's clock) and both Calendario tabs rendered
//! through the real router. Fixed dates are of 2030; page tests use days
//! 1–28 of the current month only.

use axum::http::StatusCode;
use chrono::NaiveDate;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::absences::{
    ssr, Absence, AbsenceCalendar, AreaChoice, LeaveKind, TeamAbsenceCalendar, TypeVisibility,
};
use super::calendar_tests::{auth, date, march, org, request, this, this_month};
use super::format::{day_short_month, month_long, short_span};
use super::tests::{app, form_body, login, page, post, region};
use super::timeline::{
    bar, empty_text, label_runs, names_text, over_days, over_text, row_summary, weeks, Way,
};
use crate::auth::AuthUser;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

const DENIED: &str = "No tenés permisos para esta acción.";

async fn department_id(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM departments WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn cap(pool: &sqlx::PgPool, name: &str, max: i32) {
    sqlx::query("UPDATE departments SET max_absent = $3 WHERE tenant_id = $1 AND name = $2")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .bind(max)
        .execute(pool)
        .await
        .unwrap();
}

async fn month_of(
    pool: &sqlx::PgPool,
    user: &AuthUser,
    scope: ssr::Scope,
    today: NaiveDate,
    area: &str,
) -> Result<AbsenceCalendar, leptos::prelude::ServerFnError> {
    ssr::calendar_in(pool, user, scope, "2030-03", today, area).await
}

fn names(calendar: &AbsenceCalendar) -> Vec<&str> {
    calendar.people.iter().map(|p| p.name.as_str()).collect()
}

fn requests(calendar: &AbsenceCalendar, id: Uuid) -> Vec<Option<Uuid>> {
    calendar
        .people
        .iter()
        .find(|p| p.id == id)
        .unwrap()
        .absences
        .iter()
        .map(|a| a.request)
        .collect()
}

// ---------------------------------------------------------------------------
// Server
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn request_ids_travel_only_where_the_detail_opens(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    let r = march(&pool, &o).await;
    let today = date(2030, 3, 9);
    let (pablo, lidia) = (
        auth(&pool, "pablo@nexo.test").await,
        auth(&pool, "lidia@nexo.test").await,
    );
    let (otto, admin) = (
        auth(&pool, "otto@nexo.test").await,
        auth(&pool, "admin@nexo.test").await,
    );
    let area = ssr::Scope::Area;
    let team = ssr::Scope::Team;

    // A colleague: neither type nor id; one's own: both.
    let mine = month_of(&pool, &pablo, area, today, "").await.unwrap();
    assert_eq!(requests(&mine, o.pablo), [Some(r.pablo_pending)]);
    assert_eq!(requests(&mine, o.rita), [None, None]);
    // A leader: their reports' in both calendars, not a colleague's.
    let lidia_area = month_of(&pool, &lidia, area, today, "").await.unwrap();
    assert_eq!(
        requests(&lidia_area, o.rita),
        [Some(r.rita_sick), Some(r.rita_pending)]
    );
    assert_eq!(requests(&lidia_area, o.pablo), [None]);
    let lidia_team = month_of(&pool, &lidia, team, today, "").await.unwrap();
    assert_eq!(
        requests(&lidia_team, o.rita),
        [Some(r.rita_sick), Some(r.rita_pending)]
    );
    // Otto leads Olga; the admin sees everyone's.
    let otto_area = month_of(&pool, &otto, area, today, "").await.unwrap();
    assert_eq!(
        requests(&otto_area, o.olga),
        [Some(r.olga_before), Some(r.olga_after)]
    );
    let everyone = month_of(&pool, &admin, team, today, "").await.unwrap();
    assert_eq!(requests(&everyone, o.pablo), [Some(r.pablo_pending)]);

    // The privacy line follows the same rule.
    let seen: Vec<TypeVisibility> = [&mine, &lidia_area, &lidia_team, &otto_area, &everyone]
        .iter()
        .map(|c| c.visibility)
        .collect();
    assert_eq!(
        seen,
        [
            TypeVisibility::Own,
            TypeVisibility::OwnAndReports,
            TypeVisibility::Everyone,
            TypeVisibility::OwnAndReports,
            TypeVisibility::Everyone,
        ]
    );

    // Every id that travels opens its detail for that viewer.
    for (user, calendar) in [
        (&pablo, &mine),
        (&lidia, &lidia_area),
        (&lidia, &lidia_team),
        (&otto, &otto_area),
        (&admin, &everyone),
    ] {
        for absence in calendar.people.iter().flat_map(|p| p.absences.iter()) {
            if let Some(id) = absence.request {
                let detail = super::detail::ssr::detail(&pool, user, &id.to_string()).await;
                assert!(detail.is_ok(), "{}: {id}", user.email);
            }
        }
    }

    // Over HTTP: Pablo's own id is in the payload, nobody else's.
    let app = app(pool.clone());
    let session = login(&app, "pablo@nexo.test").await;
    let body = form_body(&[("month", "2030-03")]);
    let (status, _, text) = post(
        &app,
        super::absences::AreaAbsences::PATH,
        &body,
        Some(&session),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains(&r.pablo_pending.to_string()), "{text}");
    for id in [r.rita_sick, r.rita_pending, r.olga_before] {
        assert!(!text.contains(&id.to_string()), "{text}");
    }
    assert_eq!(text.matches(r#""request":null"#).count(), 2, "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_pick_an_area_and_leaders_choice_is_ignored(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let today = date(2030, 3, 9);
    let compras = department_id(&pool, "Compras").await;
    let ventas = department_id(&pool, "Ventas").await;
    let admin = auth(&pool, "admin@nexo.test").await;
    let team = ssr::Scope::Team;

    let company = month_of(&pool, &admin, team, today, "").await.unwrap();
    assert_eq!(company.people.len(), 7);
    assert_eq!((company.area.as_deref(), company.area_id), (None, None));
    let choice = |id: Option<Uuid>, name: &str, people: u32| AreaChoice {
        id,
        name: name.into(),
        people,
    };
    assert_eq!(
        company.areas,
        [
            choice(None, "Toda la empresa", 7),
            choice(Some(compras), "Compras", 2),
            choice(Some(ventas), "Ventas", 4),
        ]
    );

    let picked = month_of(&pool, &admin, team, today, &compras.to_string())
        .await
        .unwrap();
    assert_eq!(names(&picked), ["Olga Prueba", "Otto Prueba"]);
    assert_eq!(picked.area.as_deref(), Some("Compras"));
    assert_eq!(picked.area_id, Some(compras));
    assert_eq!(picked.areas, company.areas, "the options stay");
    assert!(picked
        .people
        .iter()
        .flat_map(|p| p.absences.iter())
        .all(|a| a.kind.is_some()));

    // Malformed, unknown or another company's área: refused.
    // `march` made the other company.
    let other: Uuid = sqlx::query_scalar("SELECT id FROM organizations WHERE slug = 'org-b'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let foreign = super::calendar_tests::department(&pool, other, "Logística").await;
    for raw in [
        "compras".to_owned(),
        Uuid::new_v4().to_string(),
        foreign.to_string(),
    ] {
        let err = month_of(&pool, &admin, team, today, &raw)
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("No encontramos esa área."),
            "{raw}: {err}"
        );
    }

    // A leader's choice is ignored: their reports, no options.
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let led = month_of(&pool, &lidia, team, today, &compras.to_string())
        .await
        .unwrap();
    assert_eq!(names(&led), ["Raúl Prueba", "Rita Prueba"]);
    assert!(led.areas.is_empty() && led.area_id.is_none());

    // Over HTTP, the same; employees keep the guard's error.
    let app = app(pool.clone());
    let body = form_body(&[("month", "2030-03"), ("area", &compras.to_string())]);
    for (email, expected, absent) in [
        ("admin@nexo.test", "Olga Prueba", "Rita Prueba"),
        ("lidia@nexo.test", "Rita Prueba", "Olga Prueba"),
    ] {
        let session = login(&app, email).await;
        let (status, _, text) = post(&app, TeamAbsenceCalendar::PATH, &body, Some(&session)).await;
        assert_eq!(status, StatusCode::OK, "{email}: {text}");
        assert!(
            text.contains(expected) && !text.contains(absent),
            "{email}: {text}"
        );
    }
    let session = login(&app, "pablo@nexo.test").await;
    let (status, _, text) = post(&app, TeamAbsenceCalendar::PATH, &body, Some(&session)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(DENIED), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn daily_counts_go_against_the_area_cap(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let m = |d| date(2030, 3, d);
    request(&pool, o.raul, "vacaciones", (m(3), m(3)), "approved", None).await;
    let today = m(9);
    let pablo = auth(&pool, "pablo@nexo.test").await;
    let area = ssr::Scope::Area;

    // No cap yet: no count.
    let calendar = month_of(&pool, &pablo, area, today, "").await.unwrap();
    assert_eq!(calendar.quota, None);

    cap(&pool, "Ventas", 1).await;
    let calendar = month_of(&pool, &pablo, area, today, "").await.unwrap();
    let quota = calendar.quota.clone().unwrap();
    assert_eq!(quota.max, 1);
    assert_eq!(quota.daily.len(), 31);
    // Pending and approved count, once per person; rejected ones never.
    let at = |d: usize| quota.daily[d - 1];
    assert_eq!((at(1), at(2), at(3), at(4), at(5)), (0, 1, 2, 1, 0));
    assert_eq!(
        (at(10), at(11), at(15), at(20), at(22), at(23)),
        (0, 0, 1, 1, 1, 0)
    );
    assert_eq!(over_days(m(1), &quota), [(m(3), 2)]);
    assert_eq!(
        over_text(&over_days(m(1), &quota), quota.max).as_deref(),
        Some("3 mar: 2 ausentes, máximo 1")
    );

    // The admin's pick of Ventas counts the same; no área, no count.
    let admin = auth(&pool, "admin@nexo.test").await;
    let ventas = department_id(&pool, "Ventas").await.to_string();
    let picked = month_of(&pool, &admin, ssr::Scope::Team, today, &ventas)
        .await
        .unwrap();
    assert_eq!(picked.quota, Some(quota));
    for (email, scope) in [
        ("admin@nexo.test", ssr::Scope::Team),
        ("lidia@nexo.test", ssr::Scope::Team),
        ("otto@nexo.test", ssr::Scope::Area),
    ] {
        let user = auth(&pool, email).await;
        let calendar = month_of(&pool, &user, scope, today, "").await.unwrap();
        assert_eq!(calendar.quota, None, "{email}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_summary_counts_today_and_its_week(pool: sqlx::PgPool) {
    let o = org(&pool).await;
    march(&pool, &o).await;
    let pablo = auth(&pool, "pablo@nexo.test").await;
    let away = |today: NaiveDate, month: &'static str| {
        let (pool, pablo) = (pool.clone(), pablo.clone());
        async move {
            let calendar = ssr::calendar(&pool, &pablo, ssr::Scope::Area, month, today)
                .await
                .unwrap();
            (calendar.away.today, calendar.away.week)
        }
    };
    let rita = vec!["Rita Prueba".to_owned()];
    // Monday 4 March 2030: Rita (2–4); Raúl's rejected 10–11 never counts.
    assert_eq!(
        away(date(2030, 3, 4), "2030-03").await,
        (rita.clone(), rita.clone())
    );
    // Thursday 14: nobody today, Pablo's pending 15th this week.
    assert_eq!(
        away(date(2030, 3, 14), "2030-03").await,
        (vec![], vec!["Pablo Prueba".to_owned()])
    );
    // Another month on screen: still about today. Olga (Compras) never.
    assert_eq!(
        away(date(2030, 3, 4), "2030-04").await,
        (rita.clone(), rita)
    );
    assert_eq!(away(date(2030, 3, 31), "2030-03").await, (vec![], vec![]));
}

// ---------------------------------------------------------------------------
// Pure pieces
// ---------------------------------------------------------------------------

fn absence(start: NaiveDate, end: NaiveDate, pending: bool, kind: Option<&str>) -> Absence {
    Absence {
        start,
        end,
        pending,
        kind: kind.map(|name| LeaveKind {
            code: name.to_lowercase(),
            name: name.into(),
        }),
        request: None,
    }
}

#[test]
fn bars_are_clipped_to_the_month_and_say_their_real_dates() {
    let (first, last) = (date(2030, 3, 1), date(2030, 3, 31));
    let before = absence(
        date(2030, 2, 26),
        date(2030, 3, 2),
        false,
        Some("Permiso especial"),
    );
    let b = bar("Olga Prueba", &before, first, last).unwrap();
    assert_eq!((b.from, b.to, b.pending), (first, date(2030, 3, 2), false));
    assert_eq!(
        b.spoken,
        "Olga Prueba, Permiso especial del 26 de febrero al 2 de marzo, aprobada"
    );
    assert_eq!(b.label, None, "two days: the icon only");
    let after = absence(date(2030, 3, 30), date(2030, 4, 3), true, None);
    let b = bar("Olga Prueba", &after, first, last).unwrap();
    assert_eq!((b.from, b.to), (date(2030, 3, 30), last));
    assert_eq!(
        b.spoken,
        "Olga Prueba, ausente del 30 de marzo al 3 de abril, solicitada"
    );
    let april = absence(date(2030, 4, 1), date(2030, 4, 2), false, None);
    assert_eq!(bar("Olga Prueba", &april, first, last), None);
    // Long enough for the type, or for everything.
    let week = absence(
        date(2030, 3, 11),
        date(2030, 3, 15),
        false,
        Some("Vacaciones"),
    );
    assert_eq!(
        bar("Ana", &week, first, last).unwrap().label.as_deref(),
        Some("Vacaciones")
    );
    let month = absence(
        date(2030, 3, 4),
        date(2030, 3, 28),
        false,
        Some("Vacaciones"),
    );
    assert_eq!(
        bar("Ana", &month, first, last).unwrap().label.as_deref(),
        Some("Vacaciones · Aprobada · 25 días")
    );
    let one = absence(date(2030, 3, 15), date(2030, 3, 15), true, Some("Estudio"));
    assert_eq!(
        bar("Ana", &one, first, last).unwrap().spoken,
        "Ana, Estudio el 15 de marzo, solicitada"
    );
    let years = absence(date(2030, 12, 30), date(2031, 1, 3), false, None);
    assert_eq!(
        bar("Ana", &years, date(2030, 12, 1), date(2030, 12, 31))
            .unwrap()
            .spoken,
        "Ana, ausente del 30 de diciembre de 2030 al 3 de enero de 2031, aprobada"
    );

    // The row in words.
    assert_eq!(
        row_summary(&[before, after, april], first, last),
        "Permiso especial · 26 feb al 2 mar · Ausente · 30 mar al 3 abr"
    );
    assert_eq!(row_summary(&[], first, last), "Sin ausencias en marzo");
    assert_eq!(
        short_span(date(2030, 3, 14), date(2030, 3, 15)),
        "14 y 15 mar"
    );
}

#[test]
fn weeks_labels_and_messages() {
    let (first, last) = (date(2030, 3, 1), date(2030, 3, 31));
    let blocked = crate::leaves::blocked::BlockedRange {
        name: "Inventario".into(),
        start: date(2030, 3, 9),
        end: date(2030, 3, 10),
        blocks: false,
    };
    let holiday = crate::leaves::holidays::Holiday {
        day: date(2030, 3, 24),
        name: "Memoria".into(),
        kind: crate::leaves::holidays::HolidayKind::Holiday,
    };
    let columns = super::timeline::columns(first, last, date(2030, 3, 4), &[holiday], &[blocked]);
    assert_eq!(columns.len(), 31);
    let labels: Vec<String> = weeks(&columns).into_iter().map(|w| w.label).collect();
    assert_eq!(
        labels,
        [
            "Semana del 25 feb",
            "Semana del 4",
            "Semana del 11",
            "Semana del 18",
            "Semana del 25"
        ]
    );
    let runs: Vec<(usize, usize, String)> = label_runs(&columns)
        .into_iter()
        .map(|run| (run.first, run.last, run.label))
        .collect();
    assert_eq!(
        runs,
        [
            (8, 9, "Inventario".to_owned()),
            (23, 23, "Memoria".to_owned())
        ]
    );
    assert_eq!(
        columns[8].title().as_deref(),
        Some("Inventario (del 9/3 al 10/3)")
    );
    assert_eq!(columns[3].spoken(), "Hoy, lunes 4 de marzo");
    assert_eq!(
        columns[9].spoken(),
        "domingo 10 de marzo, Fecha bloqueada: Inventario (del 9/3 al 10/3), avisa"
    );
    // The 24th, a Sunday, is a holiday first; the 2nd a plain Saturday.
    assert!(columns[23].holiday() && columns[23].weekend);
    assert!(columns[1].weekend && !columns[1].holiday());
    assert!(!columns[3].weekend && !columns[3].holiday());

    let none: [String; 0] = [];
    let ana = ["Ana Ríos".to_owned()];
    let month = month_long(first);
    assert_eq!(
        empty_text(0, "", &none, "", month),
        ("No hay personas para mostrar.".into(), Way::Nothing)
    );
    assert_eq!(
        empty_text(8, "zoe", &none, " de Ventas", month),
        (
            "Nadie de Ventas coincide con “zoe”.".into(),
            Way::ClearSearch
        )
    );
    assert_eq!(
        empty_text(8, "ana", &ana, " de Ventas", month),
        ("Ana Ríos no tiene ausencias en marzo.".into(), Way::ShowAll)
    );
    assert_eq!(
        empty_text(8, "", &none, " de Ventas", month),
        ("Nadie tiene ausencias en marzo.".into(), Way::ShowAll)
    );
    let three = ["Ana".to_owned(), "Bruno".to_owned(), "Ciro".to_owned()];
    assert_eq!(names_text(&three[..1]), "Ana");
    assert_eq!(names_text(&three[..2]), "Ana y Bruno");
    assert_eq!(names_text(&three), "Ana, Bruno y 1 más");
    assert_eq!(super::timeline::fold("Raúl ÑANDÚ"), "raul nandu");
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// The row of `name` in a timeline.
fn row<'a>(grid: &'a str, name: &str) -> &'a str {
    region(grid, &format!(r#"data-persona="{name}""#))
}

/// `(state, first day, span, column)` of every bar of a row.
fn bars(row: &str) -> Vec<(&str, &str, &str, &str)> {
    open_tags(row, "data-bar=")
        .into_iter()
        .map(|cell| {
            (
                attr(cell, "data-bar").unwrap(),
                attr(cell, "data-from").unwrap(),
                attr(cell, "data-span").unwrap(),
                attr(cell, "aria-colindex").unwrap(),
            )
        })
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_area_timeline_lists_everyone_with_one_bar_per_range(pool: sqlx::PgPool) {
    this_month(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "pablo@nexo.test").await;
    let (status, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let month = month_long(this(1));
    let days = super::absences::month_last(this(1))
        .format("%d")
        .to_string();

    // Toolbar: the área as text, the search and the chip, off.
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    assert_eq!(attr(open_tags(toolbar, "<div")[0], "role"), Some("toolbar"));
    assert!(toolbar.contains(">Tu área: Ventas</p>"), "{toolbar}");
    assert!(open_tags(toolbar, "<select").is_empty(), "no selector");
    let chip = open_tags(toolbar, "aria-pressed=");
    assert_eq!(chip.len(), 1, "{toolbar}");
    assert_eq!(attr(chip[0], "aria-pressed"), Some("false"));
    assert!(toolbar.contains("Solo con ausencias</button>"), "{toolbar}");
    let search = open_tags(toolbar, r#"id="vac-cal-buscar""#);
    assert_eq!(attr(search[0], "placeholder"), Some("Buscar persona"));
    assert!(body.contains("Solo ves el tipo de licencia en tus propias ausencias."));
    let summary = region(&body, r#"data-calendario="resumen""#);
    assert!(
        summary.contains(">Hoy ") && summary.contains(">Esta semana "),
        "{summary}"
    );

    // Everyone of Ventas, with or without absences.
    let grid = region(&body, r#"data-calendario="grid""#);
    let rows: Vec<_> = open_tags(grid, "data-persona=")
        .into_iter()
        .map(|tag| attr(tag, "data-persona").unwrap())
        .collect();
    assert_eq!(
        rows,
        ["Lidia Prueba", "Pablo Prueba", "Raúl Prueba", "Rita Prueba"]
    );
    assert!(grid.contains(">4 de 4 · Ventas</small>"), "{grid}");
    for name in ["Lidia Prueba", "Raúl Prueba"] {
        assert!(row(grid, name).contains(&format!(">Sin ausencias en {month}</small>")));
        assert!(bars(row(grid, name)).is_empty());
    }
    assert_eq!(
        open_tags(grid, r#"role="columnheader""#).len(),
        days.parse::<usize>().unwrap() + 1
    );
    assert_eq!(open_tags(grid, r#"aria-current="date""#).len(), 1, "today");

    // Rita: one bar per range, at its columns, without its type.
    let rita = row(grid, "Rita Prueba");
    assert_eq!(
        bars(rita),
        [
            ("aprobada", this(2).to_string().as_str(), "3", "3"),
            ("solicitada", this(20).to_string().as_str(), "3", "21"),
        ]
    );
    let summary = format!(
        ">Ausente · {} · Ausente · {}</small>",
        short_span(this(2), this(4)),
        short_span(this(20), this(22))
    );
    assert!(rita.contains(&summary), "{rita}");
    assert!(!rita.contains("<button"), "a colleague's bars do not open");
    let images = open_tags(rita, r#"role="img""#);
    assert_eq!(images.len(), 2);
    assert_eq!(
        attr(images[0], "aria-label"),
        Some(format!("Rita Prueba, ausente del 2 al 4 de {month}, aprobada").as_str())
    );
    assert_eq!(attr(images[0], "tabindex"), Some("0"));
    // Pablo's own request opens its detail.
    let pablo = row(grid, "Pablo Prueba");
    let open = open_tags(pablo, "<button");
    assert_eq!(open.len(), 1, "{pablo}");
    assert_eq!(attr(open[0], "aria-haspopup"), Some("dialog"));
    assert_eq!(
        attr(open[0], "aria-label"),
        Some(format!("Pablo Prueba, Permiso especial el 15 de {month}, solicitada").as_str())
    );

    // No cap: no per-day row; the legend in the card.
    assert!(!grid.contains(r#"data-calendario="por-dia""#));
    let legend = region(grid, r#"data-calendario="leyenda""#);
    for item in [
        "Aprobada",
        "Solicitada, sin aprobar",
        "Fin de semana",
        "Feriado",
        "Fecha bloqueada",
        "Hoy",
    ] {
        assert!(legend.contains(&format!("{item}</li>")), "{item}: {legend}");
    }
    assert!(!legend.contains("Más de"), "{legend}");
}

#[sqlx::test(migrations = "./migrations")]
async fn only_admins_get_the_area_selector(pool: sqlx::PgPool) {
    this_month(&pool).await;
    let app = app(pool.clone());

    let session = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    let select = region(toolbar, r#"id="gestion-cal-area""#);
    for option in [
        "Toda la empresa · 7 personas",
        "Compras · 2 personas",
        "Ventas · 4 personas",
    ] {
        assert!(select.contains(&format!(">{option}</option>")), "{select}");
    }
    let grid = region(&body, r#"data-calendario="grid""#);
    assert!(grid.contains(">7 de 7 · Toda la empresa</small>"), "{grid}");
    assert!(body.contains("Ves el tipo de licencia de todas las personas de la lista."));

    // The leader: their team as text, their reports' bars open.
    let session = login(&app, "lidia@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    assert!(open_tags(toolbar, "<select").is_empty(), "{toolbar}");
    assert!(toolbar.contains(">Tu equipo: las personas a tu cargo</p>"));
    let grid = region(&body, r#"data-calendario="grid""#);
    let rita = row(grid, "Rita Prueba");
    let open = open_tags(rita, "<button");
    assert_eq!(open.len(), 2, "{rita}");
    assert!(attr(open[0], "aria-label")
        .unwrap()
        .contains("Enfermedad del 2 al 4"));

    // In Mis vacaciones, a leader sees their área as text.
    let (_, body) = page(&app, "/panel/vacaciones?tab=calendario", &session).await;
    let toolbar = region(&body, r#"data-calendario="toolbar""#);
    assert!(open_tags(toolbar, "<select").is_empty(), "{toolbar}");
    assert!(body
        .contains("Ves el tipo de licencia en tus ausencias y en las de las personas a tu cargo."));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_per_day_row_shows_only_with_a_cap(pool: sqlx::PgPool) {
    let o = this_month(&pool).await;
    request(
        &pool,
        o.raul,
        "vacaciones",
        (this(3), this(3)),
        "approved",
        None,
    )
    .await;
    let app = app(pool.clone());
    let pablo = login(&app, "pablo@nexo.test").await;
    let (_, body) = page(&app, "/panel/vacaciones?tab=calendario", &pablo).await;
    assert!(!body.contains(r#"data-calendario="por-dia""#), "no cap yet");
    assert!(!body.contains(r#"data-calendario="tope""#));

    cap(&pool, "Ventas", 1).await;
    let (_, body) = page(&app, "/panel/vacaciones?tab=calendario", &pablo).await;
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
    let row = region(&body, r#"data-calendario="por-dia""#);
    assert!(row.contains(">Ausentes por día</b>") && row.contains(">Máximo 1 a la vez</small>"));
    let third = open_tags(row, &format!(r#"data-day="{}""#, this(3)))[0];
    assert_eq!(attr(third, "data-over"), Some(""), "{row}");
    assert!(row.contains(">, supera el máximo</span>"), "{row}");
    assert_eq!(open_tags(row, "data-over").len(), 1, "only the 3rd: {row}");
    let warning = region(&body, r#"data-calendario="tope""#);
    assert!(
        warning.contains(&format!(
            "{}: 2 ausentes, máximo 1",
            day_short_month(this(3))
        )),
        "{warning}"
    );
    assert_eq!(
        attr(open_tags(warning, "<button")[0], "aria-pressed"),
        Some("false")
    );
    let legend = region(&body, r#"data-calendario="leyenda""#);
    assert!(legend.contains("Más de 1 ausentes</li>"), "{legend}");

    // Gestión of a leader lists a team, not an área: no row.
    let lidia = login(&app, "lidia@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &lidia).await;
    assert!(!body.contains(r#"data-calendario="por-dia""#));
}

// ---------------------------------------------------------------------------
// Narrow screens and wording (browser findings; the real 390 px layout is
// confirmed only in a browser: these pin the class contract it relies on)
// ---------------------------------------------------------------------------

/// The summary strip of `today` and `week`, rendered alone.
fn summary_html(today: &[&str], week: &[&str]) -> String {
    use leptos::prelude::*;
    let away = super::absences::AwaySummary {
        today: today.iter().map(|n| (*n).to_owned()).collect(),
        week: week.iter().map(|n| (*n).to_owned()).collect(),
    };
    Owner::new().with(move || {
        let flash = RwSignal::new(false);
        super::calendar::summary(&away, None, date(2030, 3, 1), flash)
            .into_view()
            .to_html()
    })
}

#[test]
fn the_summary_says_nobody_is_away_without_repeating_itself() {
    let html = summary_html(&[], &[]);
    assert!(html.contains(">Hoy no falta nadie</b>"), "{html}");
    assert!(html.contains(">Esta semana no falta nadie</b>"), "{html}");
    assert!(!html.contains("está todo el equipo"), "{html}");
    assert!(
        !html.contains("falta 0") && !html.contains("faltan 0"),
        "{html}"
    );

    let html = summary_html(&["Ana Ríos"], &["Ana Ríos", "Bruno Paz", "Ciro Gil"]);
    assert!(html.contains(">Hoy falta 1</b>"), "{html}");
    assert!(html.contains(">Ana Ríos</span>"), "{html}");
    assert!(html.contains(">Esta semana faltan 3</b>"), "{html}");
    assert!(
        html.contains(">Ana Ríos, Bruno Paz y 1 más</span>"),
        "{html}"
    );
}

/// A holiday of 2030 named `name` on `day`.
fn holiday_on(day: NaiveDate, name: &str) -> crate::leaves::holidays::Holiday {
    crate::leaves::holidays::Holiday {
        day,
        name: name.into(),
        kind: crate::leaves::holidays::HolidayKind::Holiday,
    }
}

/// The timeline of the month of `first` with `rows` people and
/// `holidays`.
fn timeline_html(
    first: NaiveDate,
    rows: usize,
    holidays: Vec<crate::leaves::holidays::Holiday>,
) -> String {
    use leptos::prelude::*;
    let last = super::absences::month_last(first);
    let columns = super::timeline::columns(first, last, first, &holidays, &[]);
    let people: Vec<super::absences::AbsentPerson> = (0..rows)
        .map(|at| super::absences::AbsentPerson {
            id: Uuid::nil(),
            name: format!("Persona {at}"),
            area: "Ventas".into(),
            absences: Vec::new(),
        })
        .collect();
    Owner::new().with(move || {
        let people = std::sync::Arc::new(people);
        let shown = Signal::derive(move || (0..rows).collect::<Vec<_>>());
        let count = Signal::derive(|| "1 de 1 · Ventas".to_owned());
        view! {
            <super::timeline_view::Timeline
                id="vac-cal"
                columns
                people
                shown
                count
                quota=None
                flash=RwSignal::new(false)
                detail=None
                caption="Ausencias"
                region="Línea de tiempo"
            />
        }
        .into_view()
        .to_html()
    })
}

/// The timeline of January 2030 (Año Nuevo on the 1st) with `rows` people.
fn january(rows: usize) -> String {
    let first = date(2030, 1, 1);
    timeline_html(first, rows, vec![holiday_on(first, "Año Nuevo")])
}

/// The style of the people's rows.
fn rows_style(html: &str) -> &str {
    attr(open_tags(html, r#"role="rowgroup""#)[1], "style").unwrap()
}

#[test]
fn column_names_fit_or_end_in_an_ellipsis_with_one_row() {
    let html = january(1);
    // The people's rows keep their height; the area under them is tall
    // enough for a column's name even with one row (S8).
    let style = rows_style(&html);
    assert!(style.contains("min-height: 12rem"), "{style}");
    assert!(
        style.contains("grid-template-rows: repeat(1, 2.75rem) 1fr"),
        "{style}"
    );
    // The name runs the whole height and ends in an ellipsis.
    let mark = region(&html, r#"data-calendario="marca""#);
    let cell = open_tags(mark, r#"data-calendario="marca""#)[0];
    assert!(
        attr(cell, "style")
            .unwrap()
            .starts_with("grid-row: 1 / -1;"),
        "{cell}"
    );
    // Positioned in its column (never taller than the area), clipped with
    // an ellipsis.
    assert!(crate::test_support::has_class(cell, "relative"), "{cell}");
    let name = open_tags(mark, "<span")[0];
    for class in [
        "absolute",
        "max-h-full",
        "overflow-hidden",
        "text-ellipsis",
        "whitespace-nowrap",
    ] {
        assert!(
            crate::test_support::has_class(name, class),
            "{class}: {name}"
        );
    }
    assert!(mark.contains(">Año Nuevo</span>"), "{mark}");
    // Its full name stays in the column header.
    let header = open_tags(&html, r#"data-day="2030-01-01""#)[0];
    assert_eq!(attr(header, "title"), Some("Año Nuevo"));
}

#[test]
fn few_people_get_a_standard_height_that_fits_the_longest_name() {
    let first = date(2030, 12, 1);
    let long = "Inmaculada Concepción de María";
    let holidays = || {
        vec![
            holiday_on(date(2030, 12, 7), "Puente turístico"),
            holiday_on(date(2030, 12, 8), long),
            holiday_on(date(2030, 12, 25), "Navidad"),
        ]
    };
    // 30 characters: 30 × 6.6 px + 24 px = 222 px, 13.875rem, rounded up
    // to a quarter: taller than the 12rem floor.
    let columns = super::timeline::columns(first, date(2030, 12, 31), first, &holidays(), &[]);
    assert_eq!(super::timeline::body_min_rem(&columns), 14.0);
    for rows in [1, 2, 3] {
        let html = timeline_html(first, rows, holidays());
        let style = rows_style(&html);
        assert!(style.contains("min-height: 14rem"), "{rows}: {style}");
        assert!(
            style.contains(&format!("grid-template-rows: repeat({rows}, 2.75rem) 1fr")),
            "{rows}: {style}"
        );
        // The name column goes on below the rows, so the days never show
        // through it.
        let filler = open_tags(&html, r#"data-calendario="relleno""#);
        assert_eq!(filler.len(), 1, "{html}");
        let place = attr(filler[0], "style").unwrap();
        assert!(
            place.starts_with(&format!("grid-row: {}; grid-column: 1", rows + 1)),
            "{place}"
        );
        assert!(html.contains(&format!(">{long}</span>")), "{html}");
    }
    // Without names, the floor; a very long one, the ceiling (24rem).
    let plain = super::timeline::columns(first, date(2030, 12, 31), first, &[], &[]);
    assert_eq!(super::timeline::body_min_rem(&plain), 12.0);
    let huge = super::timeline::columns(
        first,
        date(2030, 12, 31),
        first,
        &[holiday_on(date(2030, 12, 3), &"x".repeat(100))],
        &[],
    );
    assert_eq!(super::timeline::body_min_rem(&huge), 24.0);
}

#[test]
fn the_months_holidays_are_listed_in_words() {
    let first = date(2030, 12, 1);
    let columns = super::timeline::columns(
        first,
        date(2030, 12, 31),
        first,
        &[
            holiday_on(date(2030, 12, 7), "Puente turístico"),
            holiday_on(date(2030, 12, 8), "Inmaculada Concepción de María"),
            holiday_on(date(2030, 12, 25), "Navidad"),
        ],
        &[],
    );
    assert_eq!(
        super::timeline::holiday_list(&columns).as_deref(),
        Some(
            "Feriados de diciembre: sáb 7 Puente turístico · dom 8 Inmaculada Concepción de \
             María · mié 25 Navidad"
        )
    );
    let plain = super::timeline::columns(first, date(2030, 12, 31), first, &[], &[]);
    assert_eq!(super::timeline::holiday_list(&plain), None);
}

#[test]
fn holidays_look_different_from_weekends() {
    use crate::test_support::has_class;
    // December 2030: the 7th and the 8th are a weekend, both holidays;
    // the 14th a plain Saturday, the 25th a Wednesday holiday.
    let first = date(2030, 12, 1);
    let html = timeline_html(
        first,
        1,
        vec![
            holiday_on(date(2030, 12, 8), "Inmaculada Concepción de María"),
            holiday_on(date(2030, 12, 25), "Navidad"),
        ],
    );
    let header = |day: &str| open_tags(&html, &format!(r#"data-day="2030-12-{day}""#))[0];
    let saturday = header("14");
    assert!(has_class(saturday, "bg-surface-muted"), "{saturday}");
    assert!(!has_class(saturday, "bg-holiday-subtle"), "{saturday}");
    for day in ["08", "25"] {
        let holiday = header(day);
        assert!(has_class(holiday, "bg-holiday-subtle"), "{holiday}");
        assert!(!has_class(holiday, "bg-surface-muted"), "{holiday}");
        // Never colour alone: its name in the title and a mark.
        assert!(attr(holiday, "title").is_some(), "{holiday}");
    }
    // A holiday on a Sunday is a holiday (and still a weekend day).
    let sunday = header("08");
    assert_eq!(attr(sunday, "data-weekend"), Some(""));
    assert_eq!(attr(sunday, "data-tinted"), Some(""));
    // One mark per holiday header, none on the others.
    assert_eq!(
        open_tags(&html, r#"data-calendario="feriado""#).len(),
        2,
        "{html}"
    );
    // The column under it too.
    let column = open_tags(&html, r#"data-day="2030-12-25""#)[1];
    assert!(has_class(column, "bg-holiday-subtle"), "{column}");
    let column = open_tags(&html, r#"data-day="2030-12-14""#)[1];
    assert!(has_class(column, "bg-surface-muted"), "{column}");
}

#[sqlx::test(migrations = "./migrations")]
async fn narrow_screens_scroll_only_the_timeline(pool: sqlx::PgPool) {
    use crate::test_support::has_class;
    this_month(&pool).await;
    let app = app(pool.clone());
    for (email, path, id) in [
        (
            "pablo@nexo.test",
            "/panel/vacaciones?tab=calendario",
            "vac-cal",
        ),
        (
            "admin@nexo.test",
            "/panel/aprobaciones?tab=calendario",
            "gestion-cal",
        ),
    ] {
        let session = login(&app, email).await;
        let (_, body) = page(&app, path, &session).await;
        // The toolbar wraps.
        let toolbar = open_tags(&body, r#"data-calendario="toolbar""#)[0];
        assert!(has_class(toolbar, "flex-wrap"), "{toolbar}");
        // The scroller is the containing block of its screen-reader text
        // (absolutely positioned), so the days never widen the page.
        let scroll = open_tags(&body, &format!(r#"id="{id}-scroll""#))[0];
        for class in ["relative", "overflow-x-auto"] {
            assert!(has_class(scroll, class), "{class}: {scroll}");
        }
        let card = open_tags(&body, r#"data-calendario="grid""#)[0];
        for class in ["max-w-full", "overflow-hidden"] {
            assert!(has_class(card, class), "{class}: {card}");
        }
    }

    // The admin's área selector sizes to its text: no fixed width.
    let session = login(&app, "admin@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones?tab=calendario", &session).await;
    let area = region(&body, r#"data-calendario="area""#);
    assert_eq!(open_tags(area, "<select").len(), 1, "{area}");
    for tag in open_tags(area, "<div") {
        let fixed = attr(tag, "class")
            .unwrap_or_default()
            .split_whitespace()
            .any(|c| c.starts_with("w-") && c != "w-full");
        assert!(!fixed, "{tag}");
    }
}

//! What the day editor (`04-editar-dia.html`) and the timesheet
//! (`05-hoja-de-marcaje.html`) render on the server, and what each profile
//! gets through HTTP: the punches with the voided ones marked, the forms of
//! a new record, a new time and a void, the record of changes, and the
//! timesheet's card, days and controls.

use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use leptos_router::components::Router;
use leptos_router::hooks::use_query_map;
use leptos_router::location::RequestUrl;
use uuid::Uuid;

use super::corrections::{ChangeAction, ChangeLine, DayEditor, EditorPunch};
use super::editor::{EditorBody, EditorForm, Mode};
use super::filters::Query;
use super::page::Ui;
use super::sheet_page::Sheet;
use super::tests::{app, company, login, mark, page};
use super::timesheet::Timesheet;
use super::{DayLine, DayTotal, Incident, Period, RunLine, ScheduledShift, Window, DENIED};
use crate::attendance::marks::MarkKind;
use crate::turnos::schedule::SchedulePerson;

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn at(day: &str, time: &str) -> NaiveDateTime {
    date(day).and_time(chrono::NaiveTime::parse_from_str(time, "%H:%M").unwrap())
}

const D: &str = "2026-12-09";

fn ana() -> SchedulePerson {
    SchedulePerson {
        id: Uuid::from_u128(1),
        name: "Ana Prueba".into(),
        area_id: None,
        area: None,
    }
}

/// A morning day of `D`: 8 hours scheduled.
fn day_line(shifts: bool, holiday: Option<&str>, leave: bool) -> DayLine {
    DayLine {
        date: date(D),
        shifts: if shifts {
            vec![ScheduledShift {
                name: "Mañana".into(),
                ranges: "09:00 a 17:00".into(),
                minutes: 480,
                pattern: None,
            }]
        } else {
            Vec::new()
        },
        rest: false,
        holiday: holiday.map(str::to_owned),
        leave,
        runs: Vec::new(),
    }
}

fn punch(id: u128, time: &str, kind: MarkKind, voided: bool) -> EditorPunch {
    EditorPunch {
        id: Uuid::from_u128(id),
        at: at(D, time),
        kind,
        voided,
    }
}

/// Ana's Wednesday: the entry moved from 09:10 to 09:00, out at 16:30.
fn corrected() -> DayEditor {
    DayEditor {
        person: ana(),
        date: date(D),
        today: date("2026-12-10"),
        total: DayTotal {
            scheduled_minutes: 480,
            worked_minutes: 450,
            incidents: vec![Incident::Shortfall],
            day: day_line(true, None, false),
        },
        punches: vec![
            punch(11, "09:00", MarkKind::In, false),
            punch(12, "09:10", MarkKind::In, true),
            punch(13, "16:30", MarkKind::Out, false),
        ],
        changes: vec![ChangeLine {
            when: at("2026-12-10", "12:00"),
            author: "Paula Prueba".into(),
            action: ChangeAction::Retime,
            kind: MarkKind::In,
            before: Some(at(D, "09:10")),
            after: Some(at(D, "09:00")),
            reason: "Falló el lector".into(),
        }],
    }
}

fn render_editor(editor: DayEditor, mode: Mode) -> String {
    Owner::new().with(move || {
        let form = EditorForm::new();
        form.mode.set(mode);
        view! { <EditorBody editor form/> }.to_html()
    })
}

/// Asserts that `texts` appear in `html` in this order.
fn in_order(html: &str, texts: &[&str]) {
    let mut at = 0;
    for text in texts {
        let found = html[at..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
        at += found + text.len();
    }
}

#[test]
fn the_editor_lists_the_punches_marks_the_voided_ones_and_shows_the_record() {
    let html = render_editor(corrected(), Mode::Viewing);
    in_order(
        &html,
        &[
            "07h 30m",
            r#"aria-label="94% de lo programado""#,
            "08h 00m programadas",
            ">Mañana<",
            "09:00 a 17:00",
            ">Listado de marcajes</h3>",
            ">Nuevo registro<",
            ">Entrada<",
            ">09:00<",
            r#"aria-label="Acciones de la entrada de las 09:00""#,
            ">Entrada<",
            ">09:10<",
            ">Anulado<",
            ">Salida<",
            ">16:30<",
            r#"aria-label="Acciones de la salida de las 16:30""#,
            ">Registro de cambios</h3>",
            "Paula Prueba",
            "10/12/2026 12:00",
            "Cambió la hora de la entrada: 09:10 → 09:00",
            "Motivo: Falló el lector",
        ],
    );
    // A voided punch is listed and has nothing left to change.
    assert!(
        !html.contains("Acciones de la entrada de las 09:10"),
        "{html}"
    );
    assert!(html.contains("line-through"), "{html}");
    // Closed forms.
    for absent in [
        "Crear registro",
        "Nueva hora",
        "Anular marcaje",
        "<h1",
        "<aside",
        "<main",
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_editor_forms_ask_for_the_times_and_the_reason() {
    let adding = render_editor(corrected(), Mode::Adding);
    in_order(
        &adding,
        &[
            ">Listado de marcajes</h3>",
            ">Nuevo registro</h4>",
            ">Entrada<",
            r#"type="time""#,
            ">Salida<",
            r#"type="time""#,
            ">Motivo<",
            r#"maxlength="250""#,
            "0/250",
            ">Cancelar<",
            ">Crear registro<",
        ],
    );
    // Nothing typed yet: the button is not usable.
    let button = &adding[adding.find(">Crear registro<").unwrap().saturating_sub(400)..];
    assert!(button.contains("disabled"), "{button}");

    // "Cambiar hora" starts from the punch's own time.
    let prefilled = Owner::new().with(|| {
        let editor = corrected();
        let form = EditorForm::new();
        form.retime(&editor.punches[0]);
        view! { <EditorBody editor form/> }.to_html()
    });
    in_order(
        &prefilled,
        &[
            "Cambiar la hora de la entrada de las 09:00",
            r#"type="time""#,
            r#"value="09:00""#,
        ],
    );
    let retiming = render_editor(corrected(), Mode::Retiming(Uuid::from_u128(11)));
    in_order(
        &retiming,
        &[
            ">09:00<",
            "Cambiar la hora de la entrada de las 09:00",
            ">Nueva hora<",
            r#"type="time""#,
            ">Motivo<",
            ">Cancelar<",
            ">Guardar<",
            ">16:30<",
        ],
    );
    let voiding = render_editor(corrected(), Mode::Voiding(Uuid::from_u128(13)));
    in_order(
        &voiding,
        &[
            ">16:30<",
            "Anular la salida de las 16:30",
            "El marcaje queda guardado y anulado: deja de contar.",
            ">Motivo<",
            ">Cancelar<",
            ">Anular marcaje<",
            ">Registro de cambios</h3>",
        ],
    );
}

#[test]
fn a_holiday_and_a_leave_show_their_block_and_an_empty_day_says_so() {
    let mut holiday = corrected();
    holiday.total = DayTotal {
        scheduled_minutes: 0,
        worked_minutes: 0,
        incidents: Vec::new(),
        day: day_line(false, Some("Feriado puente"), false),
    };
    holiday.punches.clear();
    holiday.changes.clear();
    let html = render_editor(holiday.clone(), Mode::Viewing);
    in_order(
        &html,
        &[
            "00h 00m",
            r#"aria-label="0% de lo programado""#,
            "Feriado no laborable",
            ">Vacaciones, permisos y feriados</h3>",
            ">Feriado<",
            ">Feriado puente<",
            ">No laborable<",
            ">Listado de marcajes</h3>",
            "Todavía no hay marcajes en este día.",
            ">Registro de cambios</h3>",
            "Sin cambios registrados.",
        ],
    );
    let mut leave = holiday;
    leave.total.day = day_line(true, None, true);
    let html = render_editor(leave, Mode::Viewing);
    in_order(
        &html,
        &[
            "Permiso aprobado",
            ">Vacaciones, permisos y feriados</h3>",
            ">Permiso aprobado<",
        ],
    );
}

// ---------------------------------------------------------------------------
// The timesheet
// ---------------------------------------------------------------------------

fn sheet_day(day: &str, total: (i64, i64), incidents: Vec<Incident>, line: DayLine) -> DayTotal {
    DayTotal {
        scheduled_minutes: total.0,
        worked_minutes: total.1,
        incidents,
        day: DayLine {
            date: date(day),
            ..line
        },
    }
}

fn ana_sheet() -> Timesheet {
    let mut worked = day_line(true, None, false);
    worked.runs = vec![RunLine {
        times: vec![at(D, "09:00"), at(D, "16:30")],
        open: false,
    }];
    let rest = DayLine {
        rest: true,
        ..day_line(false, None, false)
    };
    Timesheet {
        window: Window {
            period: Period::Monthly,
            start: date("2026-12-01"),
            end: date("2026-12-31"),
            today: date("2026-12-10"),
        },
        person: ana(),
        email: "ana@control.test".into(),
        scheduled_minutes: 960,
        worked_minutes: 930,
        days: vec![
            sheet_day(
                "2026-12-10",
                (480, 480),
                Vec::new(),
                day_line(true, None, false),
            ),
            sheet_day("2026-12-09", (480, 450), vec![Incident::Shortfall], worked),
            sheet_day(
                "2026-12-08",
                (0, 0),
                Vec::new(),
                day_line(false, Some("Inmaculada"), false),
            ),
            sheet_day("2026-12-06", (0, 0), Vec::new(), rest),
        ],
    }
}

#[component]
fn SheetHarness(sheet: Timesheet) -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(Query::from_params));
    let ui = Ui::new(String::new());
    view! { <Sheet sheet url ui/> }
}

fn render_sheet(sheet: Timesheet, path: &str) -> String {
    let path = path.to_owned();
    Owner::new().with(move || {
        provide_context(RequestUrl::new(&path));
        // RR.HH.'s screens: every permission, as the shell brings it.
        provide_context(crate::permissions::Held::of(
            crate::permissions::Permission::all(),
        ));
        view! {
            <Router>
                <SheetHarness sheet/>
            </Router>
        }
        .to_html()
    })
}

#[test]
fn the_timesheet_reads_as_the_artboard() {
    let ana = Uuid::from_u128(1);
    let html = render_sheet(
        ana_sheet(),
        &format!("/panel/control-horario/hoja?persona={ana}&periodo=mensual&fecha=2026-12-01"),
    );
    in_order(
        &html,
        &[
            ">Historial</h2>",
            ">Incidencias<",
            ">Mensual<",
            r#"aria-label="Mes anterior""#,
            "Diciembre 2026",
            r#"aria-label="Mes siguiente""#,
            "ana@control.test",
            "Ana Prueba",
            ">Trabajado<",
            "15h 30m",
            ">Programado<",
            "16h 00m",
            ">Balance<",
            "-0h 30m",
            ">Fecha<",
            ">Programado<",
            ">Trabajado<",
            ">Marcajes<",
            ">Incidencias<",
            "Diciembre, 10",
            "Jueves",
            "08h 00m",
            r#"aria-label="Abrir el 10 de diciembre""#,
            "Diciembre, 9",
            "Miércoles",
            "07h 30m",
            "(-0h 30m)",
            "09:00 - 16:30",
            "Incumplimiento",
            "Diciembre, 8",
            "Feriado: Inmaculada",
            "Diciembre, 6",
            "Día de descanso",
        ],
    );
    assert!(
        html.contains(&format!(
            r#"href="/panel/control-horario/hoja?persona={ana}&amp;periodo=mensual&amp;fecha=2026-11-01""#
        )),
        "{html}"
    );
    for absent in ["<h1", "<aside", "<main", "Descargar", "Aprobaciones"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }

    // The incidents of the URL narrow the days.
    let filtered = render_sheet(
        ana_sheet(),
        &format!(
            "/panel/control-horario/hoja?persona={ana}&periodo=mensual&incidencias=incumplimiento"
        ),
    );
    assert!(filtered.contains(">Incidencias (1)<"), "{filtered}");
    assert!(filtered.contains("Diciembre, 9"), "{filtered}");
    assert!(!filtered.contains("Diciembre, 10"), "{filtered}");
}

// ---------------------------------------------------------------------------
// Each profile, through HTTP
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn each_profile_gets_the_row_actions_and_the_timesheet_of_its_people(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    mark(&pool, c.ana, D, "09:00", "in").await;
    let app = app(pool.clone());
    let sheet = |person: Uuid| {
        format!("/panel/control-horario/hoja?persona={person}&periodo=semanal&fecha={D}")
    };

    let admin = login(&app, "admin@control.test").await;
    let body = page(&app, &format!("/panel/control-horario?fecha={D}"), &admin).await;
    for name in ["Ana Prueba", "Dani Prueba", "Lidia Prueba"] {
        assert!(
            body.contains(&format!(r#"aria-label="Acciones de {name}""#)),
            "{name}: {body}"
        );
    }
    let body = page(&app, &sheet(c.dani), &admin).await;
    assert!(body.contains(">Hoja de marcaje</h1>"), "{body}");
    assert_eq!(body.matches("<h1").count(), 1, "one title");
    assert!(
        body.contains("Dani Prueba") && body.contains("dani@control.test"),
        "{body}"
    );
    assert!(
        body.contains(r#"aria-label="Volver a control horario""#),
        "{body}"
    );
    assert!(
        body.contains(r#"aria-current="page""#) && body.contains("Control horario"),
        "{body}"
    );

    let leader = login(&app, "lidia@control.test").await;
    let body = page(&app, &format!("/panel/control-horario?fecha={D}"), &leader).await;
    assert!(
        body.contains(r#"aria-label="Acciones de Ana Prueba""#),
        "{body}"
    );
    assert!(!body.contains("Acciones de Dani Prueba"), "{body}");
    let body = page(&app, &sheet(c.ana), &leader).await;
    assert!(
        body.contains("ana@control.test") && body.contains("09:00"),
        "{body}"
    );
    let body = page(&app, &sheet(c.dani), &leader).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("dani@control.test"), "{body}");

    let collaborator = login(&app, "ana@control.test").await;
    let body = page(&app, &sheet(c.ana), &collaborator).await;
    assert!(body.contains(DENIED), "{body}");
    assert!(!body.contains("ana@control.test</"), "{body}");
}

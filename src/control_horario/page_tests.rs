//! What `/panel/control-horario` renders on the server for a report (the
//! artboards `01-colaboradores-diario`, `02-filtros` and `03-semanal`):
//! the daily table and its open row, each period, the dropdowns and "Filtrar
//! por", and the controls of T7 and T8 left out. What each profile is sent
//! is proven through HTTP in [`super::tests`].
//!
//! Browser regression (R3-002): run this Bash function in an `agent-browser`
//! session already signed in to a hydrated local app. Pass the session, an
//! explicit daily URL ending in `&buscar=Ana` (or `?buscar=Ana`), the two
//! unique search terms, and an incident slug both demo people have that day.
//! For example: `control_back demo 'http://127.0.0.1:3050/panel/control-horario?fecha=2026-12-11&buscar=Ana' Ana Beto tardanza`.
//! The second part goes Back right after typing, before the 300 ms
//! debounce: both history entries say the first name, so the input and the
//! rows must return to it, and the pending write must not touch the URL.
//!
//! ```bash
//! control_back() (
//!   set -eu
//!   session=$1 url=$2 first=$3 second=$4 incident=$5
//!   ab() { agent-browser --session "$session" "$@"; }
//!   search='[role="searchbox"][aria-label="Buscar colaborador"]'
//!   rows='[data-control="fila"]'
//!   expect_person() {
//!     [ "$(ab get value "$search")" = "$1" ] || { echo "Wrong search: expected $1" >&2; return 1; }
//!     [ "$(ab get count "$rows")" = 1 ] && [[ $(ab get text "$rows") == *"$1"* ]]
//!   }
//!   ab open "$url"
//!   ab wait "$rows"
//!   original=$(ab get url)
//!   expect_person "$first"
//!   ab click '#control-incidencias-boton'
//!   ab check "#control-incidencias-$incident"
//!   ab find role button click --name Aplicar
//!   ab wait --fn "new URLSearchParams(location.search).has('incidencias')"
//!   expect_person "$first"
//!   ab fill "$search" "$second"
//!   ab wait --fn "new URLSearchParams(location.search).get('buscar') === document.querySelector('[role=searchbox]').value"
//!   expect_person "$second"
//!   ab back
//!   ab wait --fn "!new URLSearchParams(location.search).has('incidencias')"
//!   [ "$(ab get url)" = "$original" ]
//!   expect_person "$first"
//!   ab click '#control-incidencias-boton'
//!   ab check "#control-incidencias-$incident"
//!   ab find role button click --name Aplicar
//!   ab wait --fn "new URLSearchParams(location.search).has('incidencias')"
//!   ab find role searchbox fill "$second" --name "Buscar colaborador"
//!   ab back
//!   ab wait --fn "!new URLSearchParams(location.search).has('incidencias')"
//!   [ "$(ab get url)" = "$original" ]
//!   expect_person "$first"
//!   ab wait 1000
//!   [ "$(ab get url)" = "$original" ]
//!   expect_person "$first"
//! )
//! ```
//!
//! Browser regression (T7, a correction leaves the screen stale): run this
//! Bash function in an `agent-browser` session signed in as RR.HH. to a
//! hydrated local app. Pass the session, a daily URL of a past day ending in
//! `&buscar=<name>` where that person has an entry at `from`, the person's
//! name, the entry's time `from` and a new time `to` (`hh:mm`). For example:
//! `control_correction demo 'http://127.0.0.1:3050/panel/control-horario?fecha=2026-12-04&buscar=Ana' 'Ana Ríos' 09:00 09:30`.
//! It asserts, in order: moving to the next day and back rebuilds the table
//! without any panic in the console (the old table's search restore used to
//! write on every rebuild and panic on its disposed values, which stopped
//! every later update of the page); the editor opens from the row menu; the
//! "Cambiar hora" field starts with the punch's own time; after "Guardar"
//! the toast says so, the drawer lists the old entry as "Anulado" and the
//! new one, its record has the line `from → to` with the reason, the row
//! behind shows the new time first; and the console still has no panic.
//! A control inside the drawer must be scrolled into view before it is
//! clicked, menu items take a DOM click, the day arrows are links found by
//! their `aria-label` (`find role link` does not match them), and the time
//! input is filled through its value setter (a native time field ignores
//! typed text).
//!
//! ```bash
//! control_correction() (
//!   set -eu
//!   session=$1 url=$2 person=$3 from=$4 to=$5
//!   ab() { agent-browser --session "$session" "$@"; }
//!   editor='[data-control="editor"]'
//!   no_panic() { ! ab console | grep -q 'panicked'; }
//!   menu_item() { ab eval "[...document.querySelectorAll('[role=menuitem]')].find(item => item.textContent.trim() === '$1').click()"; }
//!   ab open "$url"
//!   ab wait '[data-control="fila"]'
//!   ab console --clear
//!   original=$(ab get url)
//!   ab click 'a[aria-label="Día siguiente"]'
//!   ab wait --fn "location.href !== '$original'"
//!   ab click 'a[aria-label="Día anterior"]'
//!   ab wait --fn "location.href === '$original'"
//!   ab wait '[data-control="fila"]'
//!   no_panic
//!   ab find role button click --name "Acciones de $person"
//!   menu_item "Editar"
//!   ab wait "$editor"
//!   actions="Acciones de la entrada de las $from"
//!   ab scrollintoview "[aria-label=\"$actions\"]"
//!   ab find role button click --name "$actions"
//!   menu_item "Cambiar hora"
//!   ab wait '#control-editor-hora'
//!   [ "$(ab get value '#control-editor-hora')" = "$from" ]
//!   ab eval "(() => { const input = document.getElementById('control-editor-hora'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, '$to'); input.dispatchEvent(new Event('input', { bubbles: true })); })()"
//!   ab fill '#control-editor-motivo' 'Prueba del navegador'
//!   ab scrollintoview "$editor button[type=submit]"
//!   ab find role button click --name "Guardar"
//!   ab wait --text "Cambiaste la hora del marcaje"
//!   ab wait --fn "document.querySelector('$editor').textContent.includes('$from → $to')"
//!   ab wait --fn "[...document.querySelectorAll('$editor [data-control=\"marcaje\"][data-anulado=\"true\"]')].some(li => li.textContent.includes('$from'))"
//!   ab wait --fn "[...document.querySelectorAll('$editor [data-control=\"marcaje\"]:not([data-anulado])')].some(li => li.textContent.includes('$to'))"
//!   ab wait --text "Motivo: Prueba del navegador"
//!   ab wait --fn "document.querySelector('[data-control=\"fila\"] [data-control=\"marcajes\"]').textContent.startsWith('$to')"
//!   no_panic
//! )
//! ```
//!
//! Browser regression (T8, the download drawer only opened on reload): run
//! this Bash function in an `agent-browser` session signed in as RR.HH. to a
//! hydrated local app. Pass the session and a daily URL of a past day
//! (without `descargar`), for example
//! `control_download demo 'http://127.0.0.1:3050/panel/control-horario?fecha=2026-12-04'`.
//! It asserts, in order: the drawer starts closed; clicking "Descargar
//! reporte" in the toolbar opens it immediately and adds `descargar=1` to
//! the URL without a reload; "Cancelar" closes it and removes the
//! parameter; Back reopens it; a hard load of the URL with `descargar=1`
//! opens it as well. Controls inside the drawer must be scrolled into view
//! before they are clicked (L41).
//!
//! ```bash
//! control_download() (
//!   set -eu
//!   session=$1 url=$2
//!   ab() { agent-browser --session "$session" "$@"; }
//!   drawer='#control-reporte-descargar'
//!   ab open "$url"
//!   ab wait '[data-control="fila"]'
//!   [ "$(ab get count "$drawer")" = 0 ]
//!   ab scrollintoview 'a[aria-label="Descargar reporte"]'
//!   ab find role link click --name "Descargar reporte"
//!   ab wait "$drawer"
//!   ab wait --fn "new URLSearchParams(location.search).get('descargar') === '1'"
//!   ab scrollintoview "$drawer"
//!   ab find role link click --name "Cancelar"
//!   ab wait --fn "!new URLSearchParams(location.search).has('descargar')"
//!   ab wait --fn "document.querySelector('$drawer') === null"
//!   ab back
//!   ab wait "$drawer"
//!   ab wait --fn "new URLSearchParams(location.search).get('descargar') === '1'"
//!   case "$url" in *\?*) sep='&' ;; *) sep='?' ;; esac
//!   ab open "$url${sep}descargar=1"
//!   ab wait '[data-control="fila"]'
//!   ab wait "$drawer"
//! )
//! ```

use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use leptos_router::components::Router;
use leptos_router::hooks::use_query_map;
use leptos_router::location::RequestUrl;
use uuid::Uuid;

use super::filters::Query;
use super::page::{Board, Popup, Ui};
use super::{
    ControlReport, DayLine, Incident, IncidentCount, Period, PersonLine, Presence, RunLine,
    ScheduledShift,
};
use crate::turnos::schedule::SchedulePerson;

fn date(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn at(day: &str, time: &str) -> NaiveDateTime {
    date(day).and_time(chrono::NaiveTime::parse_from_str(time, "%H:%M").unwrap())
}

const AREA: Uuid = Uuid::from_u128(7);

fn person(id: u128, name: &str) -> SchedulePerson {
    SchedulePerson {
        id: Uuid::from_u128(id),
        name: name.into(),
        area_id: (id == 1).then_some(AREA),
        area: (id == 1).then(|| "Ventas".to_owned()),
    }
}

/// Ana: a pattern's morning shift, late a minute and out a minute early.
fn ana(period: Period) -> PersonLine {
    let days = if period == Period::Daily { 1 } else { 2 };
    PersonLine {
        person: person(1, "Ana Prueba"),
        scheduled_minutes: 480,
        worked_minutes: 478,
        incidents: vec![IncidentCount {
            incident: Incident::Late,
            days,
        }],
        state: Some(Presence::Inactive),
        day: (period == Period::Daily).then(|| DayLine {
            date: date("2026-12-09"),
            shifts: vec![ScheduledShift {
                name: "Mañana".into(),
                ranges: "09:00 a 17:00".into(),
                minutes: 480,
                pattern: Some("Fija oficina".into()),
            }],
            rest: false,
            holiday: None,
            leave: false,
            runs: vec![RunLine {
                times: vec![at("2026-12-09", "09:01"), at("2026-12-09", "16:59")],
                open: false,
            }],
        }),
    }
}

/// Beto: on leave.
fn beto(period: Period) -> PersonLine {
    PersonLine {
        person: person(2, "Beto Prueba"),
        scheduled_minutes: 0,
        worked_minutes: 0,
        incidents: vec![IncidentCount {
            incident: Incident::Leave,
            days: 1,
        }],
        state: Some(Presence::Working),
        day: (period == Period::Daily).then(|| DayLine {
            date: date("2026-12-09"),
            shifts: Vec::new(),
            rest: false,
            holiday: None,
            leave: true,
            runs: Vec::new(),
        }),
    }
}

fn report(period: Period, start: &str, end: &str, today: &str) -> ControlReport {
    let mut rows = vec![ana(period), beto(period)];
    if start != today || period != Period::Daily {
        for row in &mut rows {
            row.state = None;
        }
    }
    ControlReport {
        period,
        start: date(start),
        end: date(end),
        today: date(today),
        scope: rows.iter().map(|row| row.person.clone()).collect(),
        rows,
    }
}

/// The board as the server renders it at `path`, with `expanded` rows open
/// and `popup` open.
#[component]
fn Harness(report: ControlReport, expanded: Vec<Uuid>, popup: Option<Popup>) -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(Query::from_params));
    let ui = Ui::new(url.with_untracked(|url| url.search.clone()));
    ui.expanded.set(expanded);
    if popup == Some(Popup::Filters) {
        url.with_untracked(|url| ui.open_filters(url));
    } else {
        ui.popup.set(popup);
    }
    view! { <Board report url ui/> }
}

fn render(report: ControlReport, path: &str, expanded: Vec<Uuid>, popup: Option<Popup>) -> String {
    let path = path.to_owned();
    Owner::new().with(move || {
        provide_context(RequestUrl::new(&path));
        // RR.HH.'s screens: every permission, as the shell brings it.
        provide_context(crate::permissions::Held::of(
            crate::permissions::Permission::all(),
        ));
        view! {
            <Router>
                <Harness report expanded popup/>
            </Router>
        }
        .to_html()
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

/// Nothing of the next unit is on screen: overtime and the artboard's dead
/// filters. The "Aprobaciones" tab is a link to its own page
/// ([`super::approvals`]) and the download button opens the report drawer.
fn no_later_controls(html: &str) {
    assert!(
        html.contains(r#"href="/panel/control-horario/aprobaciones""#),
        "{html}"
    );
    assert!(html.contains(r#"aria-label="Descargar reporte""#), "{html}");
    for absent in ["Solicitar", "Horas extra", "Ubicación", "Sedes", "Festivo"] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn the_daily_view_of_today_reads_as_the_artboard() {
    let html = render(
        report(Period::Daily, "2026-12-09", "2026-12-09", "2026-12-09"),
        "/panel/control-horario",
        Vec::new(),
        None,
    );
    in_order(
        &html,
        &[
            r#"aria-current="page""#,
            ">Colaboradores<",
            ">Estados<",
            ">Incidencias<",
            r#"aria-label="Filtrar""#,
            ">Diario<",
            r#"aria-label="Día anterior""#,
            "Hoy, 09/12/2026",
            r#"aria-label="Día siguiente""#,
            r#"placeholder="Buscar colaborador""#,
            ">Colaboradores (2/2)<",
            ">Programado<",
            ">Trabajado<",
            ">Marcajes<",
            "Incidencias",
            r#"aria-label="Sobre las incidencias""#,
            "Ver el detalle de Ana Prueba",
            "Ana Prueba",
            "08h 00m",
            "07h 58m",
            "(-0h 02m)",
            "09:01 - 16:59",
            "Tardanza",
            r#"aria-label="Acciones de Ana Prueba""#,
            "Beto Prueba",
            "Permiso aprobado",
            "00h 00m",
            "Día con permiso",
            r#"aria-label="Acciones de Beto Prueba""#,
        ],
    );
    // The page's only <h1> is outside the board (see `super::tests`).
    assert!(!html.contains("<h1"), "{html}");
    assert!(!html.contains("<aside"), "{html}");
    assert!(!html.contains("<main"), "{html}");
    assert!(
        html.contains(r#"href="/panel/control-horario?fecha=2026-12-08""#),
        "{html}"
    );
    // Closed: no open row, no dropdown, no panel.
    assert!(!html.contains(r#"data-control="detalle""#), "{html}");
    assert!(!html.contains(r#"role="dialog""#), "{html}");
    no_later_controls(&html);
}

#[test]
fn the_download_control_opens_the_drawer_and_its_url() {
    use super::page::{download_in_url, open_download};
    use leptos_router::params::ParamsMap;

    Owner::new().with(|| {
        let download = RwSignal::new(false);
        let query = Query {
            date: "2026-12-04".into(),
            ..Query::default()
        };
        assert!(!download.get_untracked());
        assert_eq!(
            open_download(download, &query),
            "/panel/control-horario?fecha=2026-12-04&descargar=1"
        );
        assert!(
            download.get_untracked(),
            "the click opens the drawer signal"
        );
        let with = ParamsMap::from_iter([("descargar".to_owned(), "1".to_owned())]);
        assert!(download_in_url(&with));
        assert!(!download_in_url(&ParamsMap::new()));
        let zero = ParamsMap::from_iter([("descargar".to_owned(), "0".to_owned())]);
        assert!(!download_in_url(&zero));
    });
}

#[test]
fn the_url_search_is_written_only_when_it_differs() {
    // A table built again after a refetch must not write the search it
    // already has: the write woke the old table, whose values were gone,
    // and its panic stopped every later update of the page.
    use super::page::search_to_restore;
    assert_eq!(search_to_restore("Ana", "Ana"), None);
    assert_eq!(search_to_restore("", ""), None);
    assert_eq!(search_to_restore("Ana", "Beto"), Some("Beto".to_owned()));
    assert_eq!(search_to_restore("Ana", ""), Some(String::new()));
}

#[test]
fn a_row_offers_editing_its_day_and_its_timesheet() {
    let keys = |corrects: bool| {
        super::page::row_actions(corrects)
            .iter()
            .map(|item| (item.key.clone(), item.label.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        keys(true),
        [
            ("editar".to_owned(), "Editar".to_owned()),
            ("hoja".to_owned(), "Ver hoja de marcaje".to_owned())
        ]
    );
    // Without `control_horario.corregir` the day is not edited from here.
    assert_eq!(
        keys(false),
        [("hoja".to_owned(), "Ver hoja de marcaje".to_owned())]
    );
}

#[test]
fn a_day_that_is_not_today_has_no_state_filter() {
    let html = render(
        report(Period::Daily, "2026-12-08", "2026-12-08", "2026-12-09"),
        "/panel/control-horario?fecha=2026-12-08",
        Vec::new(),
        None,
    );
    assert!(html.contains("Ayer, 08/12/2026"), "{html}");
    assert!(!html.contains(">Estados<"), "{html}");
    assert!(html.contains(">Incidencias<"), "{html}");
}

#[test]
fn an_open_row_shows_the_scheduled_shift_with_its_pattern_and_ranges() {
    let html = render(
        report(Period::Daily, "2026-12-09", "2026-12-09", "2026-12-09"),
        "/panel/control-horario",
        vec![Uuid::from_u128(1), Uuid::from_u128(2)],
        None,
    );
    let detail = html
        .find(r#"data-control="detalle""#)
        .map(|at| &html[at..])
        .unwrap_or_else(|| panic!("no open row: {html}"));
    in_order(
        detail,
        &[
            "08h 00m programadas",
            ">Mañana<",
            "09:00 a 17:00",
            "Plantilla: Fija oficina",
            "07h 58m",
            r#"data-control="detalle""#,
            "Permiso aprobado",
        ],
    );
    assert_eq!(html.matches(r#"aria-expanded="true""#).count(), 2, "{html}");
    assert!(html.contains(&format!(
        r#"aria-controls="control-detalle-{}""#,
        Uuid::from_u128(1)
    )));
}

#[test]
fn the_weekly_monthly_and_custom_views_show_totals_and_counted_incidents() {
    let weekly = render(
        report(Period::Weekly, "2026-12-07", "2026-12-13", "2026-12-09"),
        "/panel/control-horario?periodo=semanal&fecha=2026-12-07",
        Vec::new(),
        None,
    );
    in_order(
        &weekly,
        &[
            ">Semanal<",
            r#"aria-label="Semana anterior""#,
            "07/12/2026 al 13/12/2026",
            ">Colaboradores (2/2)<",
            ">Programado<",
            ">Trabajado<",
            "Incidencias",
            "Ana Prueba",
            "08h 00m",
            "07h 58m",
            "Tardanza (2 días)",
            r#"aria-label="Ver la hoja de marcaje de Ana Prueba""#,
            "Beto Prueba",
            "Día con permiso (1 día)",
            r#"aria-label="Ver la hoja de marcaje de Beto Prueba""#,
        ],
    );
    assert!(
        weekly.contains(&format!(
            r#"href="/panel/control-horario/hoja?persona={}&amp;periodo=semanal&amp;fecha=2026-12-07""#,
            Uuid::from_u128(1)
        )),
        "{weekly}"
    );
    for absent in [">Marcajes<", "Ver el detalle", ">Estados<", "Acciones de"] {
        assert!(!weekly.contains(absent), "{absent}: {weekly}");
    }
    assert!(
        weekly.contains("periodo=semanal&amp;fecha=2026-11-30"),
        "{weekly}"
    );
    no_later_controls(&weekly);

    let monthly = render(
        report(Period::Monthly, "2026-12-01", "2026-12-31", "2026-12-09"),
        "/panel/control-horario?periodo=mensual",
        Vec::new(),
        None,
    );
    in_order(
        &monthly,
        &[
            ">Mensual<",
            r#"aria-label="Mes anterior""#,
            "Diciembre 2026",
            "Tardanza (2 días)",
        ],
    );

    let custom = render(
        report(Period::Custom, "2026-12-01", "2026-12-10", "2026-12-09"),
        "/panel/control-horario?periodo=personalizado&desde=2026-12-01&hasta=2026-12-10",
        Vec::new(),
        None,
    );
    in_order(
        &custom,
        &[
            ">Personalizado<",
            r#"aria-label="Período anterior""#,
            "01/12/2026 al 10/12/2026",
            ">Desde<",
            r#"value="2026-12-01""#,
            ">Hasta<",
            r#"value="2026-12-10""#,
            ">Aplicar<",
            "Hasta 31 días.",
        ],
    );
}

#[test]
fn the_states_and_incidents_dropdowns_list_what_the_reference_lists() {
    let path = "/panel/control-horario?estados=inactivo&incidencias=tardanza";
    let today = report(Period::Daily, "2026-12-09", "2026-12-09", "2026-12-09");
    let states = render(today.clone(), path, Vec::new(), Some(Popup::States));
    in_order(
        &states,
        &[
            ">Estados (1)<",
            r#"role="dialog""#,
            ">Trabajando<",
            ">Aún no marcó<",
            ">Inactivo<",
            ">Limpiar<",
            ">Aplicar<",
        ],
    );
    let incidents = render(today.clone(), path, Vec::new(), Some(Popup::Incidents));
    in_order(
        &incidents,
        &[
            ">Incidencias (1)<",
            r#"role="dialog""#,
            ">Tardanza<",
            ">Ausente<",
            ">Día con permiso<",
            ">Olvido de marcaje<",
            ">Incumplimiento<",
            ">Tiempo extra diario<",
            ">Limpiar<",
            ">Aplicar<",
        ],
    );
    assert!(!incidents.contains("Ubicación"), "{incidents}");
    // The filters of the URL narrow the rows: Ana is inactive and late.
    assert!(states.contains(">Colaboradores (1/2)<"), "{states}");
    assert!(!states.contains("Beto Prueba</p>"), "{states}");

    let help = render(
        today,
        "/panel/control-horario",
        Vec::new(),
        Some(Popup::Help),
    );
    in_order(
        &help,
        &[
            r#"aria-label="Sobre las incidencias""#,
            ">Tardanza<",
            Incident::Late.rule(),
            ">Tiempo extra diario<",
            Incident::Overtime.rule(),
        ],
    );
}

#[test]
fn filtrar_por_offers_the_readers_people_and_areas_and_the_search_narrows() {
    let today = report(Period::Daily, "2026-12-09", "2026-12-09", "2026-12-09");
    let path = format!("/panel/control-horario?personas={}", Uuid::from_u128(1));
    let html = render(today.clone(), &path, Vec::new(), Some(Popup::Filters));
    let panel = &html[html.find(r#"role="dialog""#).expect("the panel")..];
    in_order(
        panel,
        &[
            ">Filtrar por</h2>",
            ">Colaboradores</h3>",
            "Ana Prueba",
            "Beto Prueba",
            ">Segmentaciones</h3>",
            ">Área (0/1)<",
            ">Ventas<",
            ">Limpiar selección<",
            ">Aplicar<",
        ],
    );
    assert!(
        html.contains(r#"aria-label="Filtrar, 1 filtro activo""#),
        "{html}"
    );
    for absent in ["Sedes", "Mostrar colaboradores deshabilitados", "Jerarquía"] {
        assert!(!panel.contains(absent), "{absent}");
    }

    let searched = render(
        today,
        "/panel/control-horario?buscar=beto",
        Vec::new(),
        None,
    );
    assert!(searched.contains(">Colaboradores (1/2)<"), "{searched}");
    assert!(searched.contains(r#"value="beto""#), "{searched}");
    assert!(
        !searched.contains("Ver el detalle de Ana Prueba"),
        "{searched}"
    );
}

//! CSV reports of the time control (S8 and S16 of `odd/tasks/asistencia.md`,
//! T8; `design/control-horario/07-reportes.html`): the "Generar reportes"
//! action of the header, the download button of the toolbar and its
//! "Descargar reporte" drawer, the reports page and the CSV route
//! ([`EXPORT_PATH`]).
//!
//! Both reports read the listing's own period and filters (people, área,
//! incidents, states and search) and come from the SAME computation as the
//! page ([`super::ssr::evaluate_at`]): consolidated, one row per person
//! with the period totals and the days of each incident; detailed, one row
//! per person and day with the scheduled shifts, minutes, punches,
//! incidents and the leave/holiday mark.
//!
//! The file is UTF-8 with a BOM for Excel, comma separated like the other
//! exports of the product, CRLF line ends, and every field goes through the
//! existing CSV helper ([`crate::vacaciones::team::csv_field`]): RFC 4180
//! quotes and formula injection neutralized with a leading `'`. Durations
//! are `hh:mm`, dates `dd/mm/aaaa`, and the filename names the report kind
//! and its period.
//!
//! Who may download: the same reader who sees the time control (RR.HH. the
//! whole company, a leader their direct reports, a collaborator refused).
//! The route is a plain GET so the links and the drawer's form work without
//! wasm.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use super::filters::{self, Query};
use super::{ControlReport, DayLine, DayTotal, Incident, Period, PersonLine};
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Drawer, DrawerFooter, DrawerSection, IconButton,
    IconName, RadioCardGroup, RadioCardOption,
};

/// The CSV download route.
pub const EXPORT_PATH: &str = "/panel/control-horario/reportes.csv";
/// The reports page opened by "Generar reportes".
pub const REPORTS_HREF: &str = "/panel/control-horario/reportes";
/// Query parameter that opens the download drawer on the control page.
pub const DOWNLOAD_PARAM: &str = "descargar";
/// Query parameter that picks the report kind.
pub const KIND_PARAM: &str = "tipo";
/// Id of the GET form of the download drawer.
const FORM_ID: &str = "control-reporte-form";
/// A report kind that is not one of [`ReportKind::ALL`].
pub const UNKNOWN_KIND: &str = "El tipo de reporte no existe.";
/// A filter key repeated in the CSV route's URL.
pub const REPEATED_FILTER: &str = "No podés repetir un filtro en la URL.";

/// Which of the two reports is downloaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportKind {
    /// One row per person with the period totals.
    #[default]
    Consolidated,
    /// One row per person and day.
    Detailed,
}

impl ReportKind {
    /// Both kinds, in the artboard's order.
    pub const ALL: [ReportKind; 2] = [ReportKind::Consolidated, ReportKind::Detailed];

    /// Its value in the query and the filename.
    pub const fn slug(self) -> &'static str {
        match self {
            ReportKind::Consolidated => "consolidado",
            ReportKind::Detailed => "detallado",
        }
    }

    /// Its title in the drawer and the reports page.
    pub const fn label(self) -> &'static str {
        match self {
            ReportKind::Consolidated => "Reporte consolidado",
            ReportKind::Detailed => "Reporte detallado",
        }
    }

    /// The explanation in the "Descargar reporte" drawer.
    pub const fn drawer_description(self) -> &'static str {
        match self {
            ReportKind::Consolidated => {
                "La suma de los registros de cada colaborador en el período."
            }
            ReportKind::Detailed => "Un registro por cada día laboral de cada colaborador.",
        }
    }

    /// The explanation on the reports page.
    pub const fn page_description(self) -> &'static str {
        match self {
            ReportKind::Consolidated => {
                "Las horas de cada colaborador sumadas en el período: programadas, \
                 trabajadas e incidencias."
            }
            ReportKind::Detailed => {
                "Un registro por cada día laboral: marcajes, horario programado e \
                 incidencias."
            }
        }
    }

    /// The kind of a canonical slug, if it is one of [`ReportKind::ALL`].
    pub fn from_slug(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        Self::ALL.into_iter().find(|kind| kind.slug() == raw)
    }

    /// The query value: the default consolidated report when absent, or
    /// `None` when a value was given that is not one of [`ReportKind::ALL`].
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() {
            Some(Self::default())
        } else {
            Self::from_slug(raw)
        }
    }
}

/// The pairs of `query` plus `extra`, as a URL query string (defaults left
/// out as [`Query::pairs`] does).
fn query_string(query: &Query, extra: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = query
        .pairs()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    for (key, value) in extra {
        // Replace an existing key instead of appending a duplicate (for
        // example, `tipo` already present in the query).
        pairs.retain(|(seen, _)| seen != key);
        pairs.push(((*key).to_owned(), (*value).to_owned()));
    }
    if pairs.is_empty() {
        return String::new();
    }
    let text = pairs
        .into_iter()
        .map(|(key, value)| format!("{key}={}", filters::encoded(&value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("?{text}")
}

/// The reports page with the listing's filters.
pub fn reports_href(query: &Query) -> String {
    format!("{REPORTS_HREF}{}", query_string(query, &[]))
}

/// The control page with the download drawer open, keeping its filters.
pub fn download_drawer_href(query: &Query) -> String {
    format!(
        "{}{}",
        filters::PAGE_HREF,
        query_string(query, &[(DOWNLOAD_PARAM, "1")])
    )
}

/// The CSV route for `kind` with the listing's filters.
pub fn export_href(query: &Query, kind: ReportKind) -> String {
    format!(
        "{EXPORT_PATH}{}",
        query_string(query, &[(KIND_PARAM, kind.slug())])
    )
}

/// A duration as `hh:mm`, with a leading `-` when negative.
pub fn duration(minutes: i64) -> String {
    let sign = if minutes < 0 { "-" } else { "" };
    let minutes = minutes.unsigned_abs();
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The downloaded filename: report kind and period.
pub fn filename(kind: ReportKind, period: Period, start: NaiveDate, end: NaiveDate) -> String {
    let range = if start == end {
        start.format("%Y-%m-%d").to_string()
    } else {
        format!("{}_{}", start.format("%Y-%m-%d"), end.format("%Y-%m-%d"))
    };
    format!(
        "control-horario-{}-{}-{range}.csv",
        kind.slug(),
        period.slug()
    )
}

/// One CSV row, every field escaped and guarded by the product's existing
/// helper ([`crate::vacaciones::team::csv_field`]), CRLF ended.
fn push_row(out: &mut String, fields: &[String]) {
    let line: Vec<String> = fields
        .iter()
        .map(|field| crate::vacaciones::team::csv_field(field))
        .collect();
    out.push_str(&line.join(","));
    out.push_str("\r\n");
}

/// How many days of the period carry `incident`.
fn incident_days(line: &PersonLine, incident: Incident) -> String {
    line.incidents
        .iter()
        .find(|count| count.incident == incident)
        .map_or(0, |count| count.days)
        .to_string()
}

/// The incidents of one day, in display order.
fn incident_list(incidents: &[Incident]) -> String {
    incidents
        .iter()
        .map(|incident| incident.label())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The leave/holiday/rest mark of one day, as the table shows it.
fn mark_text(day: &DayLine) -> String {
    if day.leave {
        "Permiso aprobado".to_owned()
    } else if let Some(name) = &day.holiday {
        format!("Feriado: {name}")
    } else if day.rest {
        "Día de descanso".to_owned()
    } else {
        String::new()
    }
}

/// The CSV of `kind` for the rows the page shows with `query`, from the
/// evaluated report and its days (never a second computation).
pub fn csv(
    kind: ReportKind,
    query: &Query,
    report: &ControlReport,
    days: &BTreeMap<Uuid, Vec<DayTotal>>,
) -> String {
    let mut out = String::from("\u{FEFF}");
    let visible: Vec<&PersonLine> = report
        .rows
        .iter()
        .filter(|line| query.keeps(line))
        .collect();
    match kind {
        ReportKind::Consolidated => {
            let header: Vec<String> = ["Nombre", "Área", "Programado", "Trabajado", "Diferencia"]
                .into_iter()
                .map(str::to_owned)
                .chain(
                    Incident::ALL
                        .into_iter()
                        .map(|incident| format!("{} (días)", incident.label())),
                )
                .collect();
            push_row(&mut out, &header);
            for line in visible {
                let mut fields = vec![
                    line.person.name.clone(),
                    line.person.area.clone().unwrap_or_default(),
                    duration(line.scheduled_minutes),
                    duration(line.worked_minutes),
                    duration(line.difference()),
                ];
                for incident in Incident::ALL {
                    fields.push(incident_days(line, incident));
                }
                push_row(&mut out, &fields);
            }
        }
        ReportKind::Detailed => {
            let header: Vec<String> = [
                "Nombre",
                "Área",
                "Fecha",
                "Turnos programados",
                "Programado",
                "Trabajado",
                "Diferencia",
                "Marcajes",
                "Incidencias",
                "Permiso o feriado",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect();
            push_row(&mut out, &header);
            for line in visible {
                let person_days = days
                    .get(&line.person.id)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                for total in person_days {
                    let shifts = total
                        .day
                        .shifts
                        .iter()
                        .map(|shift| format!("{} ({})", shift.name, shift.ranges))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    let fields = vec![
                        line.person.name.clone(),
                        line.person.area.clone().unwrap_or_default(),
                        total.day.date.format("%d/%m/%Y").to_string(),
                        shifts,
                        duration(total.scheduled_minutes),
                        duration(total.worked_minutes),
                        duration(total.difference()),
                        filters::punches(&total.day),
                        incident_list(&total.incidents),
                        mark_text(&total.day),
                    ];
                    push_row(&mut out, &fields);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// The reports page and the download drawer
// ---------------------------------------------------------------------------

const TH: &str =
    "h-15 bg-surface-muted px-4 text-left font-semibold whitespace-nowrap text-ink-muted";
const TD: &str = "h-17 border-t border-line px-4 py-2 align-middle text-ink";

/// `/panel/control-horario/reportes`: the page "Generar reportes" opens.
#[component]
pub fn ReportesPage() -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(Query::from_params));
    let input = Memo::new(move |_| url.with(Query::input));
    // The same data call as the listing decides whether the reader may see
    // the reports at all, and they are `control_horario.exportar`'s.
    let exports = crate::permissions::held().has(crate::permissions::Permission::TimeControlExport);
    let data = Resource::new(move || input.get(), super::time_control);
    view! {
        <div data-control="reportes" class="pb-6">
            <header class="mb-6 flex items-center gap-2">
                {move || {
                    let href = url.get().href();
                    view! {
                        <IconButton
                            icon=IconName::X
                            label="Cerrar"
                            variant=ButtonVariant::Text
                            href=href
                        />
                    }
                }}
                <h1 class="text-lg font-semibold text-ink">"Reportes"</h1>
            </header>
            <Transition fallback=|| ().into_view()>
                {move || Suspend::new(async move {
                    let refusal = match data.await {
                        Ok(_) if exports => return view! { <ReportsBody url/> }.into_any(),
                        Ok(_) => super::DENIED.to_owned(),
                        Err(err) => crate::attendance::clock::refusal_text(&err),
                    };
                    view! {
                        <p role="alert" class="mx-auto mt-4 w-full max-w-250 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                            {refusal}
                        </p>
                    }
                    .into_any()
                })}
            </Transition>
        </div>
    }
}

/// The reports table, once the reader was allowed in.
#[component]
fn ReportsBody(url: Memo<Query>) -> impl IntoView {
    let rows = ReportKind::ALL.into_iter().map(|kind| {
        view! {
            <tr data-control="reporte" data-tipo=kind.slug() class="border-t border-line">
                <td class=TD>
                    <b class="block font-semibold text-ink">{kind.label()}</b>
                    <small class="block text-sm text-ink-muted">{kind.page_description()}</small>
                </td>
                <td class="border-t border-line px-4 py-2 text-right align-middle">
                    {move || {
                        let href = export_href(&url.get(), kind);
                        view! {
                            // `download`: the client router would take the link
                            // for one of a page.
                            <Button variant=ButtonVariant::Outline href=href attr:download="">
                                "Generar"
                            </Button>
                        }
                    }}
                </td>
            </tr>
        }
    });
    view! {
        <section class="mx-auto w-full max-w-250">
            <div class="mb-4">
                <h2 class="text-xl font-semibold text-ink">"Reportes de horas"</h2>
                <p class="mt-1 text-sm text-ink-muted">
                    "El reporte usa el período y los filtros elegidos en Control horario."
                </p>
                {move || {
                    let href = url.get().href();
                    view! {
                        <Button variant=ButtonVariant::Text href=href class="mt-2">
                            "Volver a Control horario"
                        </Button>
                    }
                }}
            </div>
            <div class="overflow-hidden rounded-card border border-line bg-surface shadow-card">
                <table class="w-full border-collapse text-base">
                    <colgroup>
                        <col/>
                        <col class="w-36"/>
                    </colgroup>
                    <thead>
                        <tr>
                            <th scope="col" class=TH>"Reporte"</th>
                            <th scope="col" class=TH><span class="sr-only">"Acción"</span></th>
                        </tr>
                    </thead>
                    <tbody>{rows.collect_view()}</tbody>
                </table>
            </div>
        </section>
    }
}

fn drawer_options() -> Vec<RadioCardOption> {
    ReportKind::ALL
        .into_iter()
        .map(|kind| {
            RadioCardOption::new(kind.slug(), kind.label())
                .with_description(kind.drawer_description())
        })
        .collect()
}

/// "Descargar reporte": the drawer the toolbar's download button opens.
#[component]
pub fn DownloadDrawer(
    url: Memo<Query>,
    open: Signal<bool>,
    on_close: Callback<()>,
) -> impl IntoView {
    let kind = RwSignal::new(ReportKind::Consolidated.slug().to_owned());
    view! {
        <Drawer
            open=open
            on_close=on_close
            title="Descargar reporte"
            id="control-reporte-descargar"
        >
            <DrawerSection
                title="Configurar reporte"
                help="Sale con los colaboradores del listado, según los filtros y el período que tenés elegidos."
                id="control-reporte-config"
            >
                <form
                    id=FORM_ID
                    method="get"
                    action=EXPORT_PATH
                    class="flex flex-col gap-1"
                >
                    {move || {
                        url.get()
                            .pairs()
                            .into_iter()
                            .map(|(key, value)| view! {
                                <input type="hidden" name=key value=value/>
                            })
                            .collect_view()
                    }}
                    <RadioCardGroup
                        legend="Tipo de reporte"
                        help="Elegí qué reporte querés descargar."
                        value=kind
                        options=drawer_options()
                        name=KIND_PARAM
                    />
                </form>
            </DrawerSection>
            <DrawerFooter slot>
                <div class="flex gap-4">
                    {move || {
                        let href = url.get().href();
                        view! {
                            <Button
                                variant=ButtonVariant::Text
                                size=ButtonSize::Lg
                                class="flex-1"
                                href=href
                            >
                                "Cancelar"
                            </Button>
                        }
                    }}
                    <Button
                        kind=ButtonType::Submit
                        size=ButtonSize::Lg
                        class="flex-1"
                        icon=IconName::Download
                        attr:form=FORM_ID
                    >
                        "Descargar CSV"
                    </Button>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

// ---------------------------------------------------------------------------
// The server side and the HTTP route
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use std::collections::HashMap;

    use axum::body::Body;
    use axum::http::{
        header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE},
        HeaderMap, StatusCode,
    };
    use axum::response::Response;
    use axum_extra::extract::CookieJar;
    use chrono::{DateTime, Utc};
    use leptos::prelude::*;
    use leptos_router::location::Url;
    use leptos_router::params::ParamsMap;
    use sqlx::PgPool;

    use super::{csv, filename, ReportKind, KIND_PARAM, REPEATED_FILTER, UNKNOWN_KIND};
    use crate::attendance::clock::refusal_text;
    use crate::auth::ssr::{session_user_by_token, SESSION_COOKIE};
    use crate::auth::AuthUser;
    use crate::control_horario::filters::Query;
    use crate::control_horario::ssr::evaluate_at;
    use crate::control_horario::{
        DENIED, RANGE_BACKWARDS, RANGE_TOO_LONG, TOO_MANY_AREAS, TOO_MANY_PEOPLE,
    };
    use crate::leaves::failures::{masked, UNEXPECTED_FAILURE};
    use crate::turnos::schedule::DATE_INVALID;

    /// A rendered report ready to send.
    pub struct CsvReport {
        pub filename: String,
        pub body: String,
    }

    /// The report of `query` for `user` as of `now`: the page's own
    /// computation ([`evaluate_at`]) and the CSV built from it.
    pub async fn export_at(
        pool: &PgPool,
        user: &AuthUser,
        query: &Query,
        kind: ReportKind,
        now: DateTime<Utc>,
    ) -> Result<CsvReport, ServerFnError> {
        let evaluated = evaluate_at(
            pool,
            user,
            crate::permissions::Permission::TimeControlExport,
            &query.input(),
            now,
        )
        .await?;
        let report = &evaluated.report;
        Ok(CsvReport {
            filename: filename(kind, report.period, report.start, report.end),
            body: csv(kind, query, report, &evaluated.days),
        })
    }

    /// The instant of the request: in test builds a fixed `x-test-now`
    /// header can inject it; production always reads the server's clock.
    fn request_now(headers: &HeaderMap) -> DateTime<Utc> {
        #[cfg(test)]
        if let Some(raw) = headers
            .get("x-test-now")
            .and_then(|value| value.to_str().ok())
        {
            if let Ok(now) = DateTime::parse_from_rfc3339(raw) {
                return now.with_timezone(&Utc);
            }
        }
        let _ = headers;
        Utc::now()
    }

    fn text_response(status: StatusCode, message: &str) -> Response {
        Response::builder()
            .status(status)
            .header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Body::from(message.to_owned()))
            .unwrap()
    }

    fn refusal_status(message: &str) -> StatusCode {
        if message == DENIED {
            StatusCode::FORBIDDEN
        } else if message == RANGE_TOO_LONG
            || message == RANGE_BACKWARDS
            || message == DATE_INVALID
            || message == TOO_MANY_PEOPLE
            || message == TOO_MANY_AREAS
        {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }

    /// The query parameters of a raw query string, decoded once each; a
    /// key repeated in the URL is refused instead of silently keeping the
    /// last value.
    fn query_params(raw: Option<&str>) -> Result<HashMap<String, String>, &'static str> {
        let mut params = HashMap::new();
        for pair in raw
            .unwrap_or_default()
            .split('&')
            .filter(|pair| !pair.is_empty())
        {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = Url::unescape(&key.replace('+', " "));
            let value = Url::unescape(&value.replace('+', " "));
            if params.contains_key(&key) {
                return Err(REPEATED_FILTER);
            }
            params.insert(key, value);
        }
        Ok(params)
    }

    /// The HTTP handler of the CSV route: a plain GET with the session
    /// cookie, the listing's filters and the report kind.
    pub async fn download(
        pool: PgPool,
        headers: HeaderMap,
        jar: CookieJar,
        raw_query: Option<String>,
    ) -> Response {
        let Some(token) = jar
            .get(SESSION_COOKIE)
            .map(|cookie| cookie.value().to_owned())
        else {
            return text_response(StatusCode::UNAUTHORIZED, "Necesitás iniciar sesión.");
        };
        let user = match session_user_by_token(&pool, &token).await {
            Ok(Some(user)) => user,
            Ok(None) => {
                return text_response(StatusCode::UNAUTHORIZED, "Necesitás iniciar sesión.")
            }
            Err(_) => return text_response(StatusCode::INTERNAL_SERVER_ERROR, UNEXPECTED_FAILURE),
        };
        let params = match query_params(raw_query.as_deref()) {
            Ok(params) => params,
            Err(message) => return text_response(StatusCode::BAD_REQUEST, message),
        };
        let kind = match ReportKind::parse(
            params
                .get(KIND_PARAM)
                .map(String::as_str)
                .unwrap_or_default(),
        ) {
            Some(kind) => kind,
            None => return text_response(StatusCode::BAD_REQUEST, UNKNOWN_KIND),
        };
        let params_map = ParamsMap::from_iter(params);
        let query = Query::from_params(&params_map);
        let now = request_now(&headers);
        let result = masked(
            "control_horario_csv",
            user.tenant_id,
            export_at(&pool, &user, &query, kind, now).await,
        );
        match result {
            Ok(report) => Response::builder()
                .status(StatusCode::OK)
                .header(CONTENT_TYPE, "text/csv; charset=utf-8")
                .header(
                    CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{}\"", report.filename),
                )
                .header(CACHE_CONTROL, "no-store")
                .body(Body::from(report.body))
                .unwrap(),
            Err(err) => {
                let message = refusal_text(&err);
                text_response(refusal_status(&message), &message)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_parses_from_its_canonical_slug() {
        for kind in ReportKind::ALL {
            assert_eq!(ReportKind::from_slug(kind.slug()), Some(kind));
        }
        assert_eq!(ReportKind::parse(""), Some(ReportKind::Consolidated));
        assert_eq!(
            ReportKind::parse("consolidado"),
            Some(ReportKind::Consolidated)
        );
        assert_eq!(ReportKind::parse("detallado"), Some(ReportKind::Detailed));
        assert_eq!(ReportKind::parse("otro"), None);
        assert_eq!(ReportKind::parse("DETALLADO"), None);
        assert_eq!(ReportKind::Consolidated.slug(), "consolidado");
        assert_eq!(ReportKind::Detailed.label(), "Reporte detallado");
    }

    #[test]
    fn the_kind_link_replaces_an_existing_tipo() {
        let query = Query::default();
        assert_eq!(
            export_href(&query, ReportKind::Detailed),
            format!("{EXPORT_PATH}?tipo=detallado")
        );
        let href = query_string(
            &query,
            &[(KIND_PARAM, "consolidado"), (KIND_PARAM, "detallado")],
        );
        assert_eq!(href.matches("tipo=").count(), 1, "{href}");
        assert_eq!(href, "?tipo=detallado");
    }
}

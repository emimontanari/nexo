//! `/panel/control-horario/aprobaciones`: the "Aprobaciones" tab of the time
//! control (`design/control-horario/06-aprobaciones.html`, S7 and S15 of
//! `odd/tasks/asistencia.md`, T7), built with [`crate::ui`]: the section
//! tabs with the pending count, the search, "Pendientes" / "Procesadas", and
//! the table of the requests the reader decides ([`super::requests`]).
//!
//! A pending row shows who asked, the type, the day and "Rechazar" /
//! "Aprobar"; its arrow opens the requested changes (from → to) and the
//! reason. A processed row shows who decided and when, and the state; its
//! arrow opens the changes, the reason and the decider's note. "Aprobar"
//! and "Rechazar" open a side panel with the request and the note
//! (mandatory to reject); the decision goes through
//! [`super::requests::decide_request`] and the list is read again.
//!
//! The artboard's selection checkboxes, filter button and sortable header
//! are not here: no bulk action, no second type of request and no other
//! order exist yet, so they would do nothing. "Generar reportes" is the
//! next unit's.
//!
//! The URL holds the list and the search ([`ApprovalQuery`]), so a reload
//! shows the same one.

use chrono::{NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;
use uuid::Uuid;

use super::corrections::{ChangeAction, REASON_MAX};
use super::editor::{of_the, the, time_on, title};
use super::filters::{encoded, PAGE_HREF};
use super::requests::{
    approvals, decide_request, ApprovalList, Decision, RequestLine, RequestStatus, RequestedChange,
};
use crate::attendance::clock::refusal_text;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, Drawer, DrawerFooter, Icon, IconName, PageActions,
    PageHeader, PersonCell, SearchInput, Skeleton, SkeletonKind, StatusPill, StatusTone,
    TextAreaField, ToastRegion, Toasts,
};

/// The tab's page.
pub const APPROVALS_HREF: &str = "/panel/control-horario/aprobaciones";
const STATE: &str = "estado";
const PROCESSED: &str = "procesadas";
const SEARCH: &str = "buscar";
/// The only type of request there is.
pub const CORRECTION_TYPE: &str = "Corrección de marcaje";

/// Everything the tab's URL says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApprovalQuery {
    /// "Procesadas" (`estado=procesadas`); "Pendientes" without it.
    pub processed: bool,
    pub search: String,
}

impl ApprovalQuery {
    pub fn from_params(query: &ParamsMap) -> Self {
        Self {
            processed: query.get_str(STATE).map(str::trim) == Some(PROCESSED),
            search: query.get_str(SEARCH).unwrap_or_default().to_owned(),
        }
    }

    /// The tab with this query; the defaults left out.
    pub fn href(&self) -> String {
        let mut pairs = Vec::new();
        if self.processed {
            pairs.push(format!("{STATE}={PROCESSED}"));
        }
        if !self.search.trim().is_empty() {
            pairs.push(format!("{SEARCH}={}", encoded(self.search.trim())));
        }
        if pairs.is_empty() {
            APPROVALS_HREF.to_owned()
        } else {
            format!("{APPROVALS_HREF}?{}", pairs.join("&"))
        }
    }

    /// Whether `line` matches the search (by the name of who asked).
    pub fn keeps(&self, line: &RequestLine) -> bool {
        let search = self.search.trim().to_lowercase();
        search.is_empty() || line.name.to_lowercase().contains(&search)
    }
}

// ---------------------------------------------------------------------------
// Text (pure: the server and the browser render the same)
// ---------------------------------------------------------------------------

/// "09/12/2026".
pub fn day_text(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

/// "09/12/2026 a las 12:00".
pub fn instant_text(at: NaiveDateTime) -> String {
    format!("{} a las {}", day_text(at.date()), at.format("%H:%M"))
}

/// What one requested change of a request about `date` does.
pub fn change_text(change: &RequestedChange, date: NaiveDate) -> String {
    let at = |value: Option<NaiveDateTime>| value.map(|at| time_on(at, date)).unwrap_or_default();
    match change.action {
        ChangeAction::Add => format!("Agregar {} de las {}", the(change.kind), at(change.after)),
        ChangeAction::Retime => format!(
            "Cambiar la hora {}: {} → {}",
            of_the(change.kind),
            at(change.before),
            at(change.after)
        ),
        ChangeAction::Void => format!("Anular {} de las {}", the(change.kind), at(change.before)),
    }
}

/// Who decided and when: "Aprobada por Lidia Prueba el 10/12/2026 a las
/// 12:00"; `None` while pending.
pub fn resolution_text(line: &RequestLine) -> Option<String> {
    let by = line.decided_by.as_deref().unwrap_or_default();
    let at = line.decided_at.map(instant_text).unwrap_or_default();
    match line.status {
        RequestStatus::Pending => None,
        status => Some(format!("{} por {by} el {at}", status.label())),
    }
}

/// The tone of a state's pill.
pub fn status_tone(status: RequestStatus) -> StatusTone {
    match status {
        RequestStatus::Pending => StatusTone::Warning,
        RequestStatus::Approved => StatusTone::Success,
        RequestStatus::Rejected => StatusTone::Danger,
        RequestStatus::Cancelled => StatusTone::Neutral,
    }
}

/// The changes of `line`, one item each; while pending, a change whose
/// punch was voided since says so.
pub fn change_items(line: &RequestLine) -> impl IntoView {
    let pending = line.status == RequestStatus::Pending;
    line.changes
        .iter()
        .map(|change| {
            let gone = (pending && change.punch_voided).then(|| {
                view! { <StatusPill tone=StatusTone::Neutral>"Ya anulado"</StatusPill> }
            });
            view! {
                <li data-control="cambio" class="flex flex-wrap items-center gap-2 tabular-nums">
                    <Icon name=change.kind.icon() size=16 class="text-ink-muted"/>
                    {change_text(change, line.date)}
                    {gone}
                </li>
            }
        })
        .collect_view()
}

// ---------------------------------------------------------------------------
// The tabs of the time control
// ---------------------------------------------------------------------------

/// Which tab of the time control is on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Collaborators,
    Approvals,
}

const TAB_ON: &str = "-mb-px inline-flex h-10 items-center gap-2 rounded-t-control border-b-2 border-brand-600 bg-brand-50 px-2 text-sm font-semibold text-brand-700";
const TAB_OFF: &str = "-mb-px inline-flex h-10 items-center gap-2 rounded-t-control border-b-2 border-transparent px-2 text-sm font-semibold text-ink-muted transition-colors hover:text-ink";

/// "Colaboradores" and "Aprobaciones" with the number of pending requests
/// (when there are).
#[component]
pub fn SectionNav(
    active: Section,
    /// The requests waiting for the reader (`None` while not known).
    #[prop(default = None)]
    pending: Option<u32>,
) -> impl IntoView {
    let tab = move |section: Section,
                    href: &'static str,
                    label: &'static str,
                    count: Option<u32>| {
        let on = section == active;
        let badge = count.filter(|count| *count > 0).map(|count| {
            view! {
                <span
                    aria-hidden="true"
                    data-control="pendientes"
                    class="inline-flex min-w-5 justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold tabular-nums text-on-brand"
                >
                    {count}
                </span>
                <span class="sr-only">
                    {if count == 1 { ", 1 pendiente".to_owned() } else { format!(", {count} pendientes") }}
                </span>
            }
        });
        view! {
            <a href=href aria-current=on.then_some("page") class=if on { TAB_ON } else { TAB_OFF }>
                {label}
                {badge}
            </a>
        }
    };
    view! {
        <nav aria-label="Secciones de control horario" class="flex gap-1 border-b border-line">
            {tab(Section::Collaborators, PAGE_HREF, "Colaboradores", None)}
            {tab(Section::Approvals, APPROVALS_HREF, "Aprobaciones", pending)}
        </nav>
    }
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// The request a decision is being taken on.
#[derive(Clone, Debug, PartialEq)]
pub struct Deciding {
    pub line: RequestLine,
    pub approve: bool,
}

/// What the tab remembers while it is on screen (created once, above the
/// list a refetch rebuilds).
#[derive(Clone, Copy)]
pub struct ApprovalUi {
    /// The search as it is typed (the URL follows it).
    pub search: RwSignal<String>,
    /// The rows open.
    pub expanded: RwSignal<Vec<Uuid>>,
    /// The decision panel's request.
    pub deciding: RwSignal<Option<Deciding>>,
    pub note: RwSignal<String>,
    /// A decision is on its way.
    pub busy: RwSignal<bool>,
    /// The refusal of the last decision.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every decision: only the latest one's answer is used.
    generation: RwSignal<u64>,
    /// Bumped after a decision: the list is read again.
    pub refresh: RwSignal<u64>,
    pub toasts: Toasts,
}

impl ApprovalUi {
    pub fn new(search: String) -> Self {
        Self {
            search: RwSignal::new(search),
            expanded: RwSignal::new(Vec::new()),
            deciding: RwSignal::new(None),
            note: RwSignal::new(String::new()),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            refresh: RwSignal::new(0),
            toasts: Toasts::new(),
        }
    }

    /// Opens the decision panel on `line`.
    pub fn open(self, line: RequestLine, approve: bool) {
        self.generation.update(|n| *n += 1);
        self.busy.set(false);
        self.note.set(String::new());
        self.notice.set(None);
        self.deciding.set(Some(Deciding { line, approve }));
    }

    /// Closes it; a decision on its way is not waited for.
    pub fn close(self) {
        self.generation.update(|n| *n += 1);
        self.busy.set(false);
        self.deciding.set(None);
    }

    fn toggle(self, id: Uuid) {
        self.expanded.update(|open| {
            if let Some(at) = open.iter().position(|seen| *seen == id) {
                open.remove(at);
            } else {
                open.push(id);
            }
        });
    }

    /// Sends the decision of the panel; once taken, closes it, reads the
    /// list again and says so. A refusal stays in the panel (and the list
    /// is read again: the request may have changed).
    fn send(self) {
        if self.busy.get_untracked() {
            return;
        }
        let Some(deciding) = self.deciding.get_untracked() else {
            return;
        };
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        let approve = deciding.approve;
        let name = deciding.line.name.clone();
        let decision = Decision {
            request: deciding.line.id.to_string(),
            approve,
            note: self.note.get_untracked(),
        };
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let result = decide_request(decision).await;
            // The page may be gone, or a newer decision started.
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.busy.set(false);
            self.refresh.update(|n| *n += 1);
            match result {
                Ok(()) => {
                    self.deciding.set(None);
                    let (title, help) = if approve {
                        (
                            "Aprobaste la solicitud",
                            format!("Los marcajes de {name} quedaron corregidos."),
                        )
                    } else {
                        (
                            "Rechazaste la solicitud",
                            format!("{name} va a ver el motivo del rechazo."),
                        )
                    };
                    self.toasts.push(title, Some(help));
                }
                Err(err) => self.notice.set(Some(refusal_text(&err))),
            }
        });
    }
}

/// `/panel/control-horario/aprobaciones`.
#[component]
pub fn ApprovalsPage() -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(ApprovalQuery::from_params));
    let ui = ApprovalUi::new(url.with_untracked(|url| url.search.clone()));
    super::page::follow_search(move || url.with(|url| url.search.clone()), ui.search);
    let data = Resource::new(move || ui.refresh.get(), |_| approvals());
    let header_data = data;
    view! {
        <div data-control="aprobaciones" class="pb-6">
            <PageHeader title="Control horario">
                <PageActions slot>
                    <Transition fallback=|| ().into_view()>
                        {move || Suspend::new(async move {
                            match header_data.await {
                                Ok(_) => view! {
                                    <Button
                                        variant=ButtonVariant::Outline
                                        icon=IconName::FileText
                                        href=super::export::reports_href(&super::filters::Query::default())
                                    >
                                        "Generar reportes"
                                    </Button>
                                }
                                .into_any(),
                                Err(_) => ().into_any(),
                            }
                        })}
                    </Transition>
                </PageActions>
            </PageHeader>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Table rows=6/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(list) => view! { <ApprovalsBoard list url ui/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
            <DecisionPanel ui/>
            <ToastRegion toasts=ui.toasts/>
        </div>
    }
}

/// Classes of a header cell and of a body cell.
const TH: &str =
    "h-15 bg-surface-muted px-4 text-left font-semibold whitespace-nowrap text-ink-muted";
const TD: &str = "h-16 border-t border-line px-4 py-2 align-middle text-ink";

/// The tabs, the toolbar and the list of the URL.
#[component]
pub fn ApprovalsBoard(
    list: ApprovalList,
    url: Memo<ApprovalQuery>,
    ui: ApprovalUi,
) -> impl IntoView {
    let pending_count = u32::try_from(list.pending.len()).unwrap_or(u32::MAX);
    let list = StoredValue::new(list);
    let navigate = use_navigate();
    let on_search = Callback::new(move |text: String| {
        // Typed over or restored by Back/Forward: this write is stale.
        if ui.search.with_untracked(|current| *current != text) {
            return;
        }
        let query = ApprovalQuery {
            search: text,
            ..url.get_untracked()
        };
        navigate(
            &query.href(),
            NavigateOptions {
                scroll: false,
                replace: true,
                ..Default::default()
            },
        );
    });
    let state = move |processed: bool, label: &'static str| {
        move || {
            let on = url.with(|url| url.processed == processed);
            let href = ApprovalQuery {
                processed,
                ..url.get()
            }
            .href();
            view! {
                <a
                    href=href
                    aria-current=on.then_some("true")
                    class=if on {
                        "inline-flex min-w-34 items-center justify-center gap-1.5 bg-brand-50 px-4 text-sm font-semibold text-brand-700"
                    } else {
                        "inline-flex min-w-34 items-center justify-center gap-1.5 px-4 text-sm font-semibold text-brand-600 hover:bg-brand-50"
                    }
                >
                    {on.then(|| view! { <Icon name=IconName::Check size=16/> })}
                    {label}
                </a>
            }
        }
    };
    let shown = move |processed: bool| {
        let query = ApprovalQuery {
            search: ui.search.get(),
            ..url.get()
        };
        list.with_value(|list| {
            let lines = if processed {
                &list.processed
            } else {
                &list.pending
            };
            lines
                .iter()
                .filter(|line| query.keeps(line))
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    let empty = move |processed: bool| {
        let search = ui.search.get();
        if !search.trim().is_empty() {
            format!("Ninguna solicitud de «{}».", search.trim())
        } else if processed {
            "Todavía no hay solicitudes procesadas.".to_owned()
        } else {
            "No hay solicitudes pendientes.".to_owned()
        }
    };
    let table = move || {
        let processed = url.with(|url| url.processed);
        let lines = shown(processed);
        let empty = lines.is_empty().then(|| empty(processed));
        if processed {
            view! { <ProcessedTable lines empty ui/> }.into_any()
        } else {
            view! { <PendingTable lines empty ui/> }.into_any()
        }
    };
    view! {
        <section data-control="solicitudes" aria-label="Aprobaciones">
            <SectionNav active=Section::Approvals pending=Some(pending_count)/>
            <div class="mt-4 flex flex-wrap items-center gap-2">
                <SearchInput
                    value=ui.search
                    label="Buscar solicitud"
                    placeholder="Buscar solicitud"
                    on_search
                    debounce_ms=300
                    class="min-w-60 flex-1"
                />
                <div
                    role="group"
                    aria-label="Estado de las solicitudes"
                    class="inline-flex h-10 divide-x divide-brand-600 overflow-hidden rounded-control border border-brand-600 bg-surface"
                >
                    {state(false, "Pendientes")}
                    {state(true, "Procesadas")}
                </div>
            </div>
            {table}
        </section>
    }
}

/// The "Solicitante" and "Tipo de solicitud" cells.
fn who_and_type(line: &RequestLine) -> impl IntoView {
    view! {
        <td class=TD><PersonCell name=line.name.clone()/></td>
        <td class=TD>
            <span class="flex items-center gap-2 text-sm">
                <span class="inline-flex size-8 shrink-0 items-center justify-center rounded-pill border border-line bg-surface-muted" aria-hidden="true">
                    <Icon name=IconName::SquarePen size=16/>
                </span>
                {CORRECTION_TYPE}
            </span>
        </td>
        <td class=format!("{TD} tabular-nums")>{day_text(line.date)}</td>
    }
}

/// The arrow that opens a row, in the last cell.
fn opener(line: &RequestLine, ui: ApprovalUi) -> impl IntoView {
    let id = line.id;
    let open = Signal::derive(move || ui.expanded.with(|open| open.contains(&id)));
    view! {
        <td class=format!("{TD} px-2 text-center")>
            <button
                type="button"
                aria-label=format!("Ver la solicitud de {}", line.name)
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls=format!("solicitud-{id}")
                class="inline-flex size-8 items-center justify-center rounded-control text-ink hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                on:click=move |_| ui.toggle(id)
            >
                <span class="inline-flex" class:rotate-90=move || open.get()>
                    <Icon name=IconName::ChevronRight size=16/>
                </span>
            </button>
        </td>
    }
}

/// The open part of a row: the changes, the reason, when it was asked and,
/// once decided, by whom and the note.
fn detail(line: &RequestLine, columns: u32, ui: ApprovalUi) -> impl IntoView {
    let id = line.id;
    let line = line.clone();
    move || {
        ui.expanded.with(|open| open.contains(&id)).then(|| {
            view! {
                <tr id=format!("solicitud-{id}") data-control="solicitud-detalle" class="bg-surface">
                    <td colspan=columns class="border-t border-line px-6 py-4">
                        <RequestSummary line=line.clone()/>
                    </td>
                </tr>
            }
        })
    }
}

/// The changes, the reason and the decision of `line`.
#[component]
pub fn RequestSummary(line: RequestLine) -> impl IntoView {
    let resolution = resolution_text(&line);
    let note = line.note.clone();
    view! {
        <div class="flex flex-col gap-2 text-sm text-ink">
            <ul class="flex flex-col gap-1">{change_items(&line)}</ul>
            <p>{format!("Motivo: {}", line.reason)}</p>
            <p class="text-ink-muted">{format!("Pedida el {}", instant_text(line.asked_at))}</p>
            {resolution.map(|text| view! { <p class="text-ink-muted">{text}</p> })}
            {note.map(|note| view! { <p>{format!("Nota: {note}")}</p> })}
        </div>
    }
}

/// The table and its header row (`columns` cells).
fn table_frame(header: impl IntoView, body: impl IntoView) -> impl IntoView {
    view! {
        <div class="mt-4 overflow-x-auto rounded-card border border-line bg-surface shadow-card">
            <table class="w-full min-w-200 table-fixed border-collapse text-base">
                {header}
                <tbody>{body}</tbody>
            </table>
        </div>
    }
}

/// The row that says there is nothing to show.
fn empty_row(text: String, columns: u32) -> impl IntoView {
    view! {
        <tr><td colspan=columns class="px-6 py-8 text-center text-sm text-ink-muted">{text}</td></tr>
    }
}

/// "Pendientes": who, type, day, "Rechazar" / "Aprobar", and the arrow.
#[component]
fn PendingTable(lines: Vec<RequestLine>, empty: Option<String>, ui: ApprovalUi) -> impl IntoView {
    let header = view! {
        <colgroup>
            <col class="w-66"/>
            <col class="w-60"/>
            <col class="w-46"/>
            <col/>
            <col class="w-14"/>
        </colgroup>
        <thead>
            <tr>
                <th scope="col" class=TH>"Solicitante"</th>
                <th scope="col" class=TH>"Tipo de solicitud"</th>
                <th scope="col" class=TH>"Día de solicitud"</th>
                <th scope="col" class=TH>"Acciones"</th>
                <th scope="col" class=format!("{TH} px-2")><span class="sr-only">"Ver detalle"</span></th>
            </tr>
        </thead>
    };
    let body = match empty {
        Some(text) => empty_row(text, 5).into_any(),
        None => lines
            .into_iter()
            .map(|line| {
                let (reject, approve) = (line.clone(), line.clone());
                view! {
                    <tr data-control="solicitud" data-solicitud=line.id.to_string() class="bg-surface hover:bg-canvas">
                        {who_and_type(&line)}
                        <td class=TD>
                            <span class="flex flex-wrap gap-2">
                                <Button
                                    variant=ButtonVariant::Outline
                                    size=ButtonSize::Sm
                                    icon=IconName::X
                                    on:click=move |_| ui.open(reject.clone(), false)
                                >
                                    "Rechazar"
                                </Button>
                                <Button
                                    size=ButtonSize::Sm
                                    icon=IconName::Check
                                    on:click=move |_| ui.open(approve.clone(), true)
                                >
                                    "Aprobar"
                                </Button>
                            </span>
                        </td>
                        {opener(&line, ui)}
                    </tr>
                    {detail(&line, 5, ui)}
                }
            })
            .collect_view()
            .into_any(),
    };
    table_frame(header, body)
}

/// "Procesadas": who, type, day, who decided and when, the state, and the
/// arrow.
#[component]
fn ProcessedTable(lines: Vec<RequestLine>, empty: Option<String>, ui: ApprovalUi) -> impl IntoView {
    let header = view! {
        <colgroup>
            <col class="w-66"/>
            <col class="w-60"/>
            <col class="w-46"/>
            <col/>
            <col class="w-36"/>
            <col class="w-14"/>
        </colgroup>
        <thead>
            <tr>
                <th scope="col" class=TH>"Solicitante"</th>
                <th scope="col" class=TH>"Tipo de solicitud"</th>
                <th scope="col" class=TH>"Día de solicitud"</th>
                <th scope="col" class=TH>"Resolución"</th>
                <th scope="col" class=TH>"Estado"</th>
                <th scope="col" class=format!("{TH} px-2")><span class="sr-only">"Ver detalle"</span></th>
            </tr>
        </thead>
    };
    let body = match empty {
        Some(text) => empty_row(text, 6).into_any(),
        None => lines
            .into_iter()
            .map(|line| {
                let by = line.decided_by.clone().unwrap_or_default();
                let at = line.decided_at.map(instant_text).unwrap_or_default();
                view! {
                    <tr data-control="solicitud" data-solicitud=line.id.to_string() class="bg-surface hover:bg-canvas">
                        {who_and_type(&line)}
                        <td class=TD>
                            <span class="flex flex-col text-sm">
                                <b class="truncate font-semibold">{by}</b>
                                <small class="text-ink-muted tabular-nums">{at}</small>
                            </span>
                        </td>
                        <td class=TD>
                            <StatusPill tone=status_tone(line.status)>{line.status.label()}</StatusPill>
                        </td>
                        {opener(&line, ui)}
                    </tr>
                    {detail(&line, 6, ui)}
                }
            })
            .collect_view()
            .into_any(),
    };
    table_frame(header, body)
}

/// The side panel of "Aprobar" / "Rechazar": the request, the note and the
/// confirmation.
#[component]
pub fn DecisionPanel(ui: ApprovalUi) -> impl IntoView {
    let open = Signal::derive(move || ui.deciding.with(Option::is_some));
    move || {
        let deciding = ui.deciding.get();
        let approve = deciding.as_ref().is_some_and(|deciding| deciding.approve);
        let heading = if approve {
            "Aprobar la solicitud"
        } else {
            "Rechazar la solicitud"
        };
        let disabled = Signal::derive(move || {
            ui.busy.get() || (!approve && ui.note.with(|note| note.trim().is_empty()))
        });
        view! {
            <Drawer open on_close=move |_| ui.close() title=heading id="aprobaciones-decision">
                {deciding.clone().map(|deciding| view! { <DecisionBody deciding ui/> })}
                <DrawerFooter slot>
                    <div class="flex gap-4">
                        <Button
                            variant=ButtonVariant::Text
                            size=ButtonSize::Lg
                            class="flex-1"
                            on:click=move |_| ui.close()
                        >
                            "Cancelar"
                        </Button>
                        <Button
                            variant=if approve { ButtonVariant::Primary } else { ButtonVariant::Danger }
                            size=ButtonSize::Lg
                            class="flex-1"
                            disabled
                            on:click=move |_| ui.send()
                        >
                            {if approve { "Aprobar" } else { "Rechazar" }}
                        </Button>
                    </div>
                </DrawerFooter>
            </Drawer>
        }
    }
}

/// What the decision panel shows of the request, and the note.
#[component]
fn DecisionBody(deciding: Deciding, ui: ApprovalUi) -> impl IntoView {
    let line = deciding.line;
    let (label, help) = if deciding.approve {
        (
            "Nota (opcional)",
            "Los cambios se aplican a los marcajes y quedan registrados a tu nombre.",
        )
    } else {
        (
            "Motivo del rechazo",
            "La persona va a ver este motivo en su solicitud.",
        )
    };
    view! {
        <div data-control="decision" class="flex flex-col gap-4">
            <div class="flex flex-col gap-3 rounded-card bg-surface-muted p-4">
                <PersonCell name=line.name.clone() subtitle=CORRECTION_TYPE/>
                <p class="font-semibold text-ink">{title(line.date)}</p>
                <RequestSummary line=line.clone()/>
            </div>
            {move || ui.notice.get().map(|notice| view! {
                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">{notice}</p>
            })}
            <TextAreaField
                label=label
                value=ui.note
                max_length=REASON_MAX
                rows=3
                required=!deciding.approve
                help=help
                id="aprobaciones-nota"
            />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attendance::marks::MarkKind;

    fn at(day: &str, time: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn the_query_goes_to_the_url_and_comes_back_the_same() {
        let query = ApprovalQuery {
            processed: true,
            search: "ana ríos".into(),
        };
        let href = query.href();
        assert_eq!(
            href,
            "/panel/control-horario/aprobaciones?estado=procesadas&buscar=ana%20r%C3%ADos"
        );
        let params = ParamsMap::from_iter([
            ("estado".to_owned(), "procesadas".to_owned()),
            ("buscar".to_owned(), "ana ríos".to_owned()),
        ]);
        assert_eq!(ApprovalQuery::from_params(&params), query);
        assert_eq!(ApprovalQuery::default().href(), APPROVALS_HREF);
        let garbage = ParamsMap::from_iter([("estado".to_owned(), "otras".to_owned())]);
        assert_eq!(
            ApprovalQuery::from_params(&garbage),
            ApprovalQuery::default()
        );
    }

    #[test]
    fn each_change_reads_from_and_to() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let change =
            |action, kind, before: Option<&str>, after: Option<(&str, &str)>| RequestedChange {
                action,
                kind,
                before: before.map(|time| at("2026-12-09", time)),
                after: after.map(|(day, time)| at(day, time)),
                punch_voided: false,
            };
        assert_eq!(
            change_text(
                &change(
                    ChangeAction::Add,
                    MarkKind::In,
                    None,
                    Some(("2026-12-09", "09:00"))
                ),
                date
            ),
            "Agregar la entrada de las 09:00"
        );
        assert_eq!(
            change_text(
                &change(
                    ChangeAction::Retime,
                    MarkKind::Out,
                    Some("17:00"),
                    Some(("2026-12-10", "06:00"))
                ),
                date
            ),
            "Cambiar la hora de la salida: 17:00 → 06:00 (día siguiente)"
        );
        assert_eq!(
            change_text(
                &change(ChangeAction::Void, MarkKind::Resume, Some("14:00"), None),
                date
            ),
            "Anular el regreso de las 14:00"
        );
    }
}

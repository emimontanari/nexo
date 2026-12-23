//! `/panel/personas`: the directory (T2 of `odd/tasks/personas.md`), after
//! `design/personas/01-directorio.html` and built with [`crate::ui`]: the
//! tabs "Directorio" and "Organigrama" ([`PeopleTabs`], shared with the
//! organigrama's page), the search, the count, the table (cards on a
//! narrow screen, with the "Ordenar por" select), the e-mail's copy button,
//! the link to the person in the organigrama and "Cargar más".
//!
//! Everything comes from [`super::list_people`]; the URL holds the search
//! (`q`) and the sort (`orden`), so a reload, Back and Forward or a shared
//! link show the same list. The page owns what a refetch must not rebuild
//! (the search input, the copied row and the messages); the listing of
//! each answer owns its rows and what "Cargar más" appends to them
//! ([`Paging`]), so another query starts afresh, and writes nothing when it
//! mounts. The list ends when the server says there is no next page; a page
//! "Cargar más" could not bring keeps the rows shown and offers
//! "Reintentar" for that same page.
//!
//! Each name leads to the person's public profile (T3, [`super::profile_page`]).

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;
use uuid::Uuid;

use super::profile::profile_href;
use super::{
    list_people, PeopleCursor, PeopleInput, PeoplePage, PeopleQuery, PersonRow, Sort, NO_POSITION,
};
use crate::attendance::clock::refusal_text;
use crate::permissions::roles::DENIED;
use crate::permissions::{held, Permission};
use crate::shell::nav::{DIRECTORY_ROUTE, ORG_CHART_ROUTE};
use crate::ui::{
    copy_text, Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconButton,
    IconName, LoadMoreFooter, PageHeader, SearchInput, Skeleton, SkeletonKind,
};

/// The id of the search input (its visible label points at it).
const SEARCH_ID: &str = "personas-buscar";

/// The tab of Personas a page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeopleTab {
    Directory,
    OrgChart,
}

const TAB_ON: &str = "-mb-px inline-flex h-10 flex-1 items-center justify-center gap-2 rounded-t-control border-b-2 border-brand-600 bg-brand-50 px-2 text-sm font-semibold text-brand-700 sm:flex-none";
const TAB_OFF: &str = "-mb-px inline-flex h-10 flex-1 items-center justify-center gap-2 rounded-t-control border-b-2 border-transparent px-2 text-sm font-semibold text-ink-muted transition-colors hover:bg-surface-muted hover:text-ink sm:flex-none";

/// "Directorio" and "Organigrama", each for who holds its page's
/// permission.
#[component]
pub fn PeopleTabs(active: PeopleTab) -> impl IntoView {
    let held = held();
    let tab = move |which: PeopleTab, href: &'static str, label: &'static str, icon: IconName| {
        let on = which == active;
        view! {
            <a href=href aria-current=on.then_some("page") class=if on { TAB_ON } else { TAB_OFF }>
                <Icon name=icon size=16/>
                {label}
            </a>
        }
    };
    view! {
        <nav aria-label="Vistas de Personas" class="mt-4 flex gap-1 border-b border-line">
            {held.has(Permission::Directory).then(|| {
                tab(PeopleTab::Directory, DIRECTORY_ROUTE, "Directorio", IconName::Users)
            })}
            {held.has(Permission::OrgChart).then(|| {
                tab(PeopleTab::OrgChart, ORG_CHART_ROUTE, "Organigrama", IconName::Network)
            })}
        </nav>
    }
}

/// What the directory remembers while it is on screen, above the table a
/// refetch rebuilds.
#[derive(Clone, Copy)]
struct Ui {
    /// What the server is asked for (from the URL).
    input: Memo<PeopleInput>,
    /// The search as it is typed (the URL follows it).
    search: RwSignal<String>,
    /// The person whose e-mail was copied last.
    copied: RwSignal<Option<Uuid>>,
    /// What the copy status region says (defect F of L15).
    copy_note: RwSignal<CopyNote>,
    /// Whether the reader sees the organigrama (the row's link to it).
    org_chart: bool,
}

/// The search input `search` follows the URL's search when it changes,
/// and on every Back or Forward even when it did not (text typed before
/// the debounce is in no history entry); never an equal write
/// ([`crate::control_horario::page::search_to_restore`]).
fn follow_search(url: Memo<PeopleQuery>, search: RwSignal<String>) {
    let wanted = move || url.with(|query| query.search.clone());
    let restore = move |wanted: String| {
        if let Some(text) = search.with_untracked(|current| {
            crate::control_horario::page::search_to_restore(current, &wanted)
        }) {
            search.set(text);
        }
    };
    let url_search = Memo::new(move |_| wanted());
    Effect::new(move |_| restore(url_search.get()));
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::popstate, move |_| {
            restore(untrack(wanted));
        });
        on_cleanup(move || listener.remove());
    });
}

/// Navigates to `query` without scrolling.
fn go(navigate: &impl Fn(&str, NavigateOptions), query: &PeopleQuery, replace: bool) {
    navigate(
        &query.href(),
        NavigateOptions {
            scroll: false,
            replace,
            ..Default::default()
        },
    );
}

/// The page: title, tabs, search, sort, count, table and footer; without
/// the permission, its refusal.
#[component]
pub fn PersonasPage() -> impl IntoView {
    let allowed = held().has(Permission::Directory);
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(PeopleQuery::from_params));
    let input = Memo::new(move |_| url.with(PeopleQuery::input));
    let ui = Ui {
        input,
        search: RwSignal::new(url.with_untracked(|url| url.search.clone())),
        copied: RwSignal::new(None),
        copy_note: RwSignal::new(CopyNote::default()),
        org_chart: held().has(Permission::OrgChart),
    };
    follow_search(url, ui.search);
    // Who does not hold the directory is not asked about it.
    let data = Resource::new(
        move || input.get(),
        move |input| async move {
            if allowed {
                list_people(input, None).await
            } else {
                Err(ServerFnError::new(DENIED))
            }
        },
    );
    let navigate = use_navigate();
    let on_search = {
        let navigate = navigate.clone();
        Callback::new(move |text: String| {
            // Typed over or restored by Back/Forward: this write is stale.
            if ui.search.with_untracked(|current| *current != text) {
                return;
            }
            let query = PeopleQuery {
                search: text,
                ..url.get_untracked()
            };
            go(&navigate, &query, true);
        })
    };
    let on_sort = Callback::new(move |sort: Sort| {
        go(&navigate, &url.get_untracked().sorted(sort), false);
    });
    let body = move || {
        if !allowed {
            return view! {
                <p role="alert" class="mt-6 rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {DENIED}
                </p>
            }
            .into_any();
        }
        view! {
            <PeopleTabs active=PeopleTab::Directory/>
            <form role="search" class="mt-6 flex flex-col gap-1.5" on:submit=|ev| ev.prevent_default()>
                <label for=SEARCH_ID class="text-sm font-medium text-ink">"Búsqueda"</label>
                <SearchInput
                    value=ui.search
                    id=SEARCH_ID
                    label="Búsqueda"
                    placeholder="Buscar por nombre o email de la persona"
                    on_search
                    debounce_ms=300
                />
            </form>
            <SortSelect url on_sort/>
            <Transition fallback=|| view! {
                <p role="status" aria-live="polite" class="mt-4 mb-3 text-sm text-ink-muted">"Buscando personas…"</p>
                <Skeleton kind=SkeletonKind::Table rows=6 columns=4/>
            }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(page) => view! { <Listing page url ui on_sort/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="mt-4 rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        }
        .into_any()
    };
    view! {
        <div data-personas="directorio" class="pb-6">
            <PageHeader title="Personas"/>
            {body()}
            <CopyStatus note=ui.copy_note/>
        </div>
    }
}

/// "Ordenar por" (a narrow screen, where the table has no header).
#[component]
fn SortSelect(url: Memo<PeopleQuery>, on_sort: Callback<Sort>) -> impl IntoView {
    let current = move || url.with(PeopleQuery::sort);
    view! {
        <div class="mt-3 flex items-center justify-between gap-3 sm:hidden">
            <label for="personas-orden" class="shrink-0 text-sm font-medium text-ink">"Ordenar por"</label>
            <select
                id="personas-orden"
                class="h-10 min-w-0 flex-1 rounded-control border border-line-strong bg-surface px-3 text-sm text-ink focus-visible:outline-2 focus-visible:outline-brand-600"
                on:change=move |ev| {
                    if let Some(sort) = Sort::parse(&event_target_value(&ev)) {
                        on_sort.run(sort);
                    }
                }
            >
                {Sort::ALL.into_iter().map(|sort| view! {
                    <option value=sort.slug() selected=move || current() == Some(sort)>
                        {sort.label()}
                    </option>
                }).collect_view()}
            </select>
        </div>
    }
}

/// "N personas encontradas", with the search and the sort by date.
pub fn count_text(total: u64, search: &str, sort: Option<Sort>) -> String {
    let noun = if total == 1 {
        "persona encontrada"
    } else {
        "personas encontradas"
    };
    let search = search.trim();
    let mut text = format!(" {noun}");
    if !search.is_empty() {
        text.push_str(&format!(" para «{search}»"));
    }
    match sort {
        Some(Sort::HiredFirst) => {
            text.push_str(" · ordenadas por fecha de ingreso, de la más antigua a la más nueva");
        }
        Some(Sort::HiredLast) => {
            text.push_str(" · ordenadas por fecha de ingreso, de la más nueva a la más antigua");
        }
        _ => {}
    }
    text
}

/// What the directory shows of one query and what "Cargar más" does with
/// it, without the browser: the rows (each once), the latest total, where
/// the next page starts (the server's cursor: the only thing that ends the
/// list), the page on its way and the one that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paging {
    input: PeopleInput,
    rows: Vec<PersonRow>,
    total: u64,
    next: Option<PeopleCursor>,
    /// The page on its way: where it starts.
    loading: Option<PeopleCursor>,
    /// The page that could not be read: where it starts and why.
    failed: Option<(PeopleCursor, String)>,
}

impl Paging {
    /// The first page of `input`.
    pub fn new(input: PeopleInput, first: PeoplePage) -> Self {
        Self {
            input,
            rows: first.rows,
            total: first.total,
            next: first.next,
            loading: None,
            failed: None,
        }
    }

    /// The query these rows belong to.
    pub fn input(&self) -> &PeopleInput {
        &self.input
    }

    /// The rows shown, in order.
    pub fn rows(&self) -> &[PersonRow] {
        &self.rows
    }

    /// The total of the latest answer.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Whether the server said a next page exists.
    pub fn has_more(&self) -> bool {
        self.next.is_some()
    }

    /// Whether a page is on its way.
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Why the last page could not be read, until it is read.
    pub fn failed(&self) -> Option<&str> {
        self.failed.as_ref().map(|(_, text)| text.as_str())
    }

    /// "Cargar más" (or "Reintentar" after a failure): where the page to
    /// ask for starts — the failed one again, or the next one — now on its
    /// way. `None` while one is on its way, or when there is nothing to ask.
    pub fn ask(&mut self) -> Option<PeopleCursor> {
        if self.loading.is_some() {
            return None;
        }
        let after = match &self.failed {
            Some((after, _)) => after.clone(),
            None => self.next.clone()?,
        };
        self.loading = Some(after.clone());
        Some(after)
    }

    /// The answer to the page asked after `after`, arriving while the page
    /// shows the query `current`: an answer nobody waits for changes
    /// nothing; one for a query that changed meanwhile only ends the
    /// request; a page appends the rows not shown yet and brings the total
    /// and the next page; a refusal keeps every row and the same page to
    /// retry.
    pub fn answered(
        &mut self,
        after: &PeopleCursor,
        current: &PeopleInput,
        answer: Result<PeoplePage, String>,
    ) {
        if self.loading.as_ref() != Some(after) {
            return;
        }
        self.loading = None;
        if *current != self.input {
            return;
        }
        match answer {
            Ok(page) => {
                for row in page.rows {
                    if !self.rows.iter().any(|seen| seen.id == row.id) {
                        self.rows.push(row);
                    }
                }
                self.total = page.total;
                self.next = page.next;
                self.failed = None;
            }
            Err(text) => self.failed = Some((after.clone(), text)),
        }
    }
}

/// The count, the table and its footer for one answer of the server.
#[component]
fn Listing(
    page: PeoplePage,
    url: Memo<PeopleQuery>,
    ui: Ui,
    on_sort: Callback<Sort>,
) -> impl IntoView {
    // The rows of this query, "Cargar más" appending to them: owned by
    // this answer's listing, so another query starts from a new one (its
    // rows, its total and no page on its way).
    let first_total = page.total;
    let paging = RwSignal::new(Paging::new(ui.input.get_untracked(), page));
    let rows = Signal::derive(move || paging.with(|paging| paging.rows().to_vec()));
    let shown = Signal::derive(move || paging.with(|paging| paging.rows().len()));
    let total = Signal::derive(move || paging.with(Paging::total));
    let more = Signal::derive(move || paging.with(Paging::has_more));
    let loading = Signal::derive(move || paging.with(Paging::loading));
    let (search, sort) = url.with_untracked(|url| (url.search.trim().to_owned(), url.sort()));
    let on_more = Callback::new(move |()| load_more(ui, paging));
    let needle = StoredValue::new(search.clone());
    let empty = (first_total == 0).then(|| empty_state(&url.get_untracked()));
    let footer = move || {
        match paging.with(|paging| paging.failed().map(str::to_owned)) {
        Some(message) => view! {
            <div role="alert" class="mt-4 flex flex-wrap items-center gap-3 rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                <span class="flex-1">{message}</span>
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    disabled=loading
                    on:click=move |_| load_more(ui, paging)
                >
                    "Reintentar"
                </Button>
            </div>
        }
        .into_any(),
        None => view! {
            <LoadMoreFooter
                shown=shown
                total=Signal::derive(move || total.get() as usize)
                more=more
                on_load_more=on_more
                loading=loading
                end_message="Llegaste al final de la lista."
            />
        }
        .into_any(),
    }
    };
    let count = {
        let search = search.clone();
        move || count_text(total.get(), &search, sort)
    };
    view! {
        <p role="status" aria-live="polite" class="mt-4 mb-3 text-sm text-ink-muted" data-personas="total">
            <b class="font-semibold tabular-nums text-ink">{total}</b>
            {count}
        </p>
        <div class="overflow-hidden rounded-card border border-line bg-surface shadow-card">
            {match empty {
                Some(empty) => empty,
                None => view! {
                    <table class="block w-full border-collapse text-base sm:table">
                        <caption class="sr-only">"Personas"</caption>
                        <thead class="hidden sm:table-header-group">
                            <tr class="bg-surface-muted">
                                <SortHeader column=SortColumn::Name sort on_sort/>
                                <th scope="col" class=TH>"Email"</th>
                                <th scope="col" class=TH>"Área"</th>
                                <SortHeader column=SortColumn::Hired sort on_sort/>
                                <th scope="col" class="h-15 w-14 px-2">
                                    <span class="sr-only">"Organigrama"</span>
                                </th>
                            </tr>
                        </thead>
                        <tbody class="block sm:table-row-group">
                            <For
                                each=move || rows.get()
                                key=|row| row.id
                                children=move |row| view! { <PersonLine row ui needle/> }
                            />
                        </tbody>
                    </table>
                }
                .into_any(),
            }}
        </div>
        {move || loading.get().then(|| view! {
            <Skeleton kind=SkeletonKind::List rows=3 label="Cargando más personas…" class="mt-2"/>
        })}
        {(first_total > 0).then_some(footer)}
    }
}

/// Classes of a header cell.
const TH: &str = "h-15 px-4 text-left text-base font-semibold whitespace-nowrap text-ink-muted";
/// Classes of a cell on a wide screen (a narrow one stacks them).
const TD: &str =
    "block border-line p-0 align-middle text-ink sm:table-cell sm:h-16 sm:border-t sm:px-4 sm:py-2";
/// Classes of a cell only a wide screen shows (the card says it its way).
const TD_WIDE: &str =
    "hidden border-line align-middle text-ink sm:table-cell sm:h-16 sm:border-t sm:px-4 sm:py-2";

/// A column the table sorts by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortColumn {
    /// "Nombre": A to Z.
    Name,
    /// "Fecha de ingreso": the oldest first, then, pressed again, the
    /// newest first.
    Hired,
}

impl SortColumn {
    const fn label(self) -> &'static str {
        match self {
            SortColumn::Name => "Nombre",
            SortColumn::Hired => "Fecha de ingreso",
        }
    }
}

/// The header of `column`: whether the table is sorted by it (and how)
/// and the sort pressing it asks for.
#[component]
fn SortHeader(column: SortColumn, sort: Option<Sort>, on_sort: Callback<Sort>) -> impl IntoView {
    let label = column.label();
    let (aria, icon, next) = match (column, sort) {
        (SortColumn::Name, Some(Sort::Name)) => {
            (Some("ascending"), IconName::ChevronUp, Sort::Name)
        }
        (SortColumn::Name, _) => (None, IconName::ArrowUpDown, Sort::Name),
        (SortColumn::Hired, Some(Sort::HiredFirst)) => {
            (Some("ascending"), IconName::ChevronUp, Sort::HiredLast)
        }
        (SortColumn::Hired, Some(Sort::HiredLast)) => {
            (Some("descending"), IconName::ChevronDown, Sort::HiredFirst)
        }
        (SortColumn::Hired, _) => (None, IconName::ArrowUpDown, Sort::HiredFirst),
    };
    view! {
        <th scope="col" class=TH aria-sort=aria>
            <button
                type="button"
                class="-ml-2 inline-flex h-8 items-center gap-1.5 rounded-control px-2 font-semibold hover:bg-line hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                class:text-ink=aria.is_some()
                on:click=move |_| on_sort.run(next)
            >
                {label}
                <Icon
                    name=icon
                    size=16
                    class=if aria.is_some() { "shrink-0 text-brand-600" } else { "shrink-0 text-ink-subtle" }
                />
            </button>
        </th>
    }
}

/// "dd/mm/aaaa".
fn date(day: chrono::NaiveDate) -> String {
    day.format("%d/%m/%Y").to_string()
}

/// `text` with the first match of `needle` (ignoring case) marked.
pub fn highlight(text: &str, needle: &str) -> AnyView {
    match find_ignoring_case(text, needle) {
        Some((start, end)) => view! {
            {text[..start].to_owned()}
            <mark class="rounded-sm bg-brand-100 px-px text-inherit">{text[start..end].to_owned()}</mark>
            {text[end..].to_owned()}
        }
        .into_any(),
        None => text.to_owned().into_any(),
    }
}

/// The byte range of the first match of `needle` in `text`, comparing
/// characters ignoring case; `None` for an empty needle or no match.
pub fn find_ignoring_case(text: &str, needle: &str) -> Option<(usize, usize)> {
    let needle: Vec<char> = needle.trim().chars().collect();
    if needle.is_empty() {
        return None;
    }
    let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    (0..chars.len()).find_map(|from| {
        let window = chars.get(from..from + needle.len())?;
        window
            .iter()
            .zip(&needle)
            .all(|((_, a), b)| same(*a, *b))
            .then(|| {
                let end = chars
                    .get(from + needle.len())
                    .map_or(text.len(), |(at, _)| *at);
                (window[0].0, end)
            })
    })
}

/// One person: a table row on a wide screen, a card on a narrow one.
#[component]
fn PersonLine(row: PersonRow, ui: Ui, needle: StoredValue<String>) -> impl IntoView {
    let name = row.full_name();
    let id = row.id;
    let search = needle.get_value();
    let position = if row.position.trim().is_empty() {
        view! { <span class="text-ink-muted">{NO_POSITION}</span> }.into_any()
    } else {
        row.position.clone().into_any()
    };
    let area = row.area.clone();
    let area_cell = match area.clone() {
        Some(area) => area.into_any(),
        None => view! { <span class="text-ink-muted">"Sin área"</span> }.into_any(),
    };
    let hired = date(row.hire_date);
    let email = StoredValue::new(row.email.clone());
    let email_node = NodeRef::<leptos::html::Span>::new();
    let copied = move || ui.copied.get() == Some(id);
    let copy_name = name.clone();
    let on_copy = move |_| {
        let name = copy_name.clone();
        copy_text(email.get_value(), move |done| {
            if done {
                ui.copied.try_set(Some(id));
                say(ui, NoteKind::Copied(name));
            } else {
                select_text(email_node);
                say(ui, NoteKind::Failed);
            }
        });
    };
    let label_name = name.clone();
    let copy_label = move || {
        if copied() {
            format!("Email de {label_name} copiado")
        } else {
            format!("Copiar el email de {label_name}")
        }
    };
    let org_chart = ui.org_chart.then(|| {
        view! {
            <IconButton
                icon=IconName::Network
                label=format!("Ver a {name} en el organigrama")
                variant=ButtonVariant::Text
                href=format!("{ORG_CHART_ROUTE}?persona={id}")
            />
        }
    });
    view! {
        <tr
            data-person=id.to_string()
            class="grid grid-cols-[1fr_auto] gap-x-2 gap-y-1 border-t border-line py-3.5 pr-3 pl-4 first:border-t-0 hover:bg-canvas sm:table-row sm:border-0 sm:p-0"
        >
            <td class=format!("{TD} col-start-1")>
                <div class="flex min-w-0 items-center gap-3">
                    <Avatar name=name.clone() size=AvatarSize::Md decorative=true/>
                    <div class="flex min-w-0 flex-col leading-5">
                        <a
                            href=profile_href(id)
                            class="font-semibold text-ink hover:text-brand-700 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                        >
                            {highlight(&name, &search)}
                        </a>
                        <small class="text-sm text-ink-muted">
                            {position}
                            <span class="sm:hidden">{area.map(|area| format!(" · {area}"))}</span>
                        </small>
                    </div>
                </div>
            </td>
            <td class=format!("{TD} col-span-2 pl-13 text-sm sm:text-base")>
                <div class="-my-1.5 flex min-w-0 items-center gap-1 sm:my-0">
                    <span node_ref=email_node class="min-w-0 [overflow-wrap:anywhere] sm:truncate">
                        {highlight(&row.email, &search)}
                    </span>
                    <button
                        type="button"
                        aria-label=copy_label.clone()
                        title=move || if copied() { "Email copiado" } else { "Copiar email" }
                        class=move || if copied() {
                            "inline-flex size-11 shrink-0 items-center justify-center rounded-control bg-success-subtle text-success-fg sm:size-8"
                        } else {
                            "inline-flex size-11 shrink-0 items-center justify-center rounded-control text-ink-muted hover:bg-surface-muted hover:text-ink focus-visible:outline-2 focus-visible:outline-brand-600 sm:size-8"
                        }
                        on:click=on_copy
                    >
                        {move || {
                            let icon = if copied() { IconName::Check } else { IconName::Copy };
                            view! { <Icon name=icon size=16/> }
                        }}
                    </button>
                </div>
            </td>
            <td class=TD_WIDE>{area_cell}</td>
            <td class=format!("{TD_WIDE} whitespace-nowrap tabular-nums")>{hired.clone()}</td>
            <td class="col-span-2 block pl-13 text-sm text-ink-muted sm:hidden">
                {format!("Ingresó el {hired}")}
            </td>
            <td class="col-start-2 row-start-1 block w-auto sm:table-cell sm:h-16 sm:w-14 sm:border-t sm:border-line sm:px-2 sm:py-2">
                {org_chart}
            </td>
        </tr>
    }
}

/// The empty table: nothing matches the search, or the company has
/// nobody active.
fn empty_state(query: &PeopleQuery) -> AnyView {
    let search = query.search.trim();
    if search.is_empty() {
        return view! {
            <EmptyState icon=IconName::Users title="Todavía no hay personas en el directorio."/>
        }
        .into_any();
    }
    let cleared = PeopleQuery {
        search: String::new(),
        ..query.clone()
    };
    view! {
        <EmptyState
            icon=IconName::Search
            title=format!("No encontramos personas para «{search}»")
            description="Revisá cómo está escrito o probá con una parte del nombre o del email."
            action_label="Limpiar búsqueda"
            action_href=cleared.href()
        />
    }
    .into_any()
}

/// "Cargar más" or "Reintentar": asks for the page [`Paging::ask`] says,
/// and hands the answer to [`Paging::answered`] with the query the page
/// shows by then.
fn load_more(ui: Ui, paging: RwSignal<Paging>) {
    let Some(asked) = paging
        .try_update(|paging| paging.ask().map(|after| (paging.input().clone(), after)))
        .flatten()
    else {
        return;
    };
    leptos::task::spawn_local(async move {
        let (input, after) = asked;
        let answer = list_people(input, Some(after.clone()))
            .await
            .map_err(|err| refusal_text(&err));
        let Some(current) = ui.input.try_get_untracked() else {
            return;
        };
        paging.try_update(|paging| paging.answered(&after, &current, answer));
    });
}

/// Selects the text of `node` (a copy the browser refused: it is to be
/// copied by hand).
#[cfg(feature = "hydrate")]
fn select_text(node: NodeRef<leptos::html::Span>) {
    use leptos::wasm_bindgen::{JsCast, JsValue};
    use leptos::web_sys::js_sys::{Function, Reflect};

    let Some(element) = node.get_untracked() else {
        return;
    };
    // `getSelection().selectAllChildren(element)`, read by name.
    let selection = Reflect::get(&window(), &JsValue::from_str("getSelection"))
        .ok()
        .and_then(|get| get.dyn_into::<Function>().ok())
        .and_then(|get| get.call0(&window()).ok());
    let Some(selection) = selection.filter(|s| !s.is_null() && !s.is_undefined()) else {
        return;
    };
    if let Some(select) = Reflect::get(&selection, &JsValue::from_str("selectAllChildren"))
        .ok()
        .and_then(|select| select.dyn_into::<Function>().ok())
    {
        let _ = select.call1(&selection, &element);
    }
}

/// Nothing to select on the server.
#[cfg(not(feature = "hydrate"))]
fn select_text(node: NodeRef<leptos::html::Span>) {
    let _ = node;
}

/// How long the copy's message stays on screen, as a toast.
const NOTE_MS: u64 = 4000;

/// Says `kind` in the copy status region: it first goes quiet, so the
/// text changes even when it repeats (a second copy of the same e-mail is
/// announced again), and after [`NOTE_MS`] that note, unless a newer one
/// replaced it, leaves the screen and the copy button goes back to idle.
fn say(ui: Ui, kind: NoteKind) {
    ui.copy_note.try_update(CopyNote::hush);
    set_timeout(
        move || {
            let Some(generation) = ui.copy_note.try_update(|note| note.say(kind)) else {
                return;
            };
            set_timeout(
                move || {
                    if ui.copy_note.try_update(|note| note.expire(generation)) == Some(true) {
                        ui.copied.try_set(None);
                    }
                },
                std::time::Duration::from_millis(NOTE_MS),
            );
        },
        std::time::Duration::ZERO,
    );
}

/// The status region of the copy (defect F of L15): always on the page,
/// like `CopyField`'s, so a copy is announced as a change of its text;
/// while it says something it shows as the artboard's toast.
#[component]
fn CopyStatus(note: RwSignal<CopyNote>) -> impl IntoView {
    let text = move || note.with(CopyNote::text);
    view! {
        <p
            role="status"
            data-personas="copiado"
            class=move || if note.with(|note| note.text().is_empty()) {
                "sr-only"
            } else {
                "fixed bottom-6 left-1/2 z-40 flex max-w-[calc(100%-2rem)] -translate-x-1/2 items-center gap-2 rounded-control bg-ink px-4 py-3 text-sm font-medium text-white shadow-overlay"
            }
        >
            {move || {
                let (shown, failed) = note.with(|note| (!note.text().is_empty(), note.failed()));
                shown.then(|| {
                    let (icon, tone) = if failed {
                        (IconName::CircleAlert, "shrink-0 text-danger-subtle")
                    } else {
                        (IconName::CircleCheck, "shrink-0 text-success-subtle")
                    };
                    view! { <Icon name=icon size=16 class=tone/> }
                })
            }}
            {text}
        </p>
    }
}

/// What the copy's status region says (defect F of L15; R3-copy-same-text
/// and R3-copy-failure-icon of the 7867dba review): each copy is a new
/// note, numbered, so its timer only clears that note and a second copy of
/// the same e-mail is announced again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyNote {
    generation: u64,
    kind: Option<NoteKind>,
}

/// What a copy said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteKind {
    /// The e-mail of this person is on the clipboard.
    Copied(String),
    /// The browser refused: the e-mail is selected, to copy by hand.
    Failed,
}

impl CopyNote {
    /// A new note; returns its number.
    pub fn say(&mut self, kind: NoteKind) -> u64 {
        self.generation += 1;
        self.kind = Some(kind);
        self.generation
    }

    /// Says nothing (a new copy first empties the region, so its text
    /// changes even when it repeats).
    pub fn hush(&mut self) {
        self.kind = None;
    }

    /// Clears note `generation` when it is still the one shown; whether
    /// it did.
    pub fn expire(&mut self, generation: u64) -> bool {
        let current = self.generation == generation && self.kind.is_some();
        if current {
            self.kind = None;
        }
        current
    }

    /// Whether the note is a failure.
    pub fn failed(&self) -> bool {
        self.kind == Some(NoteKind::Failed)
    }

    /// The text of the region.
    pub fn text(&self) -> String {
        match &self.kind {
            None => String::new(),
            Some(NoteKind::Copied(name)) => format!("Copiaste el email de {name}."),
            Some(NoteKind::Failed) => {
                "No se pudo copiar el email. Seleccionalo y copialo.".to_owned()
            }
        }
    }
}

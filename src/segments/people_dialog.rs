//! The people of a value, over `/admin/segmentacion` (T4 of
//! `odd/tasks/segmentacion.md`; S1, S4 and S8), after
//! `design/segmentacion/02-personas-de-un-valor.html`: who has it, with a
//! search and "Cargar más"; adding somebody (whoever has another value of
//! the axis is asked first, then moved: one value per person, S4); and
//! taking it away. A value of the system is only read: each person leads to
//! their profile, where it changes.
//!
//! The URL holds what is on screen ([`PeopleView`]): `?ver=<value>`,
//! `&agregar=si` and `&buscar=<text>`, so a reload, Back and Forward and a
//! shared link show the same. The page owns the resources
//! ([`PeopleAnswers`]); this dialog owns what its lists must not rebuild
//! (what is being asked and its answer), and each list the rows "Cargar
//! más" appends ([`HoldersPaging`]).

use std::future::Future;

use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::page::{deactivated, NoticeRegion, PageUi, PAGE_HREF};
use super::{
    assign_person, remove_person, value_people, Assignment, Axis, AxisKey, AxisValue, Candidate,
    Candidates, Holder, HolderCursor, HoldersPage, NamedValue, ValueKey, VALUE_ARCHIVED,
    VALUE_NOT_FOUND,
};
use crate::attendance::clock::refusal_text;
use crate::employees::profile_page::{profile_href, Section};
use crate::employees::users::encoded;
use crate::people::page::highlight;
use crate::permissions::page::people_count;
use crate::ui::{
    Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, Dialog, DialogFooter, DialogPanel,
    EmptyState, Icon, IconButton, IconName, LoadMoreFooter, SearchInput, Skeleton, SkeletonKind,
    StatusPill, StatusTone,
};

/// The keys of the URL: the value, adding somebody to it, the search.
const VALUE_KEY: &str = "ver";
const ADD_KEY: &str = "agregar";
const SEARCH_KEY: &str = "buscar";
const ADD_ON: &str = "si";

const TITLE_ID: &str = "seg-personas-titulo";
const LIST_ID: &str = "seg-personas-lista";
const LIST_SEARCH_ID: &str = "seg-personas-buscar";
const ADD_SEARCH_ID: &str = "seg-agregar-buscar";
const ADD_LINK_ID: &str = "seg-agregar";

const ALERT: &str = "rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg";
const TITLE: &str = "text-lg font-semibold text-ink [overflow-wrap:anywhere]";

/// What the URL opens over the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeopleView {
    pub value: ValueKey,
    /// Looking for somebody to add, instead of the people who have it.
    pub adding: bool,
    /// As typed (the server trims it).
    pub search: String,
}

impl PeopleView {
    /// The people of `value`.
    pub fn list(value: ValueKey) -> Self {
        Self {
            value,
            adding: false,
            search: String::new(),
        }
    }

    /// What the page's `query` opens; nobody is added to a value of the
    /// system, so that opens its people.
    pub fn from_params(query: &ParamsMap) -> Option<Self> {
        let value = ValueKey::parse(query.get_str(VALUE_KEY)?)?;
        Some(Self {
            value,
            adding: matches!(value.axis, AxisKey::Custom(_))
                && query.get_str(ADD_KEY) == Some(ADD_ON),
            search: query.get_str(SEARCH_KEY).unwrap_or_default().to_owned(),
        })
    }

    /// The page with it open.
    pub fn href(&self) -> String {
        let mut href = format!("{PAGE_HREF}?{VALUE_KEY}={}", self.value.slug());
        if self.adding {
            href.push_str(&format!("&{ADD_KEY}={ADD_ON}"));
        }
        if !self.search.trim().is_empty() {
            href.push_str(&format!("&{SEARCH_KEY}={}", encoded(&self.search)));
        }
        href
    }
}

/// The search input `search` follows the URL's when it changes, and on
/// every Back or Forward even when it did not (text typed before the
/// debounce is in no history entry); never an equal write
/// ([`crate::control_horario::page::search_to_restore`]).
pub(super) fn follow_search(view: Memo<Option<PeopleView>>, search: RwSignal<String>) {
    let wanted = move || {
        view.with(|view| {
            view.as_ref()
                .map(|view| view.search.clone())
                .unwrap_or_default()
        })
    };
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

/// Focuses the first of the elements `ids` on screen, once the change being
/// rendered is there.
pub(super) fn focus_first(ids: Vec<String>) {
    request_animation_frame(move || focus_now(&ids));
}

/// [`focus_first`], only if nothing has the focus by then (what had it is
/// gone): whoever moved on stays where they are.
pub(super) fn focus_if_lost(ids: Vec<String>) {
    request_animation_frame(move || {
        let active = document().active_element();
        if active.is_none_or(|active| active.tag_name() == "BODY") {
            focus_now(&ids);
        }
    });
}

fn focus_now(ids: &[String]) {
    use leptos::wasm_bindgen::JsCast;
    let found = ids
        .iter()
        .find_map(|id| document().get_element_by_id(id))
        .and_then(|found| found.dyn_into::<leptos::web_sys::HtmlElement>().ok());
    if let Some(found) = found {
        let _ = found.focus();
    }
}

/// What the page reads for the dialog, each answer with the view it was
/// asked for (`None` while the URL opens nothing of the kind).
#[derive(Clone, Copy)]
pub struct PeopleAnswers {
    pub axes: Resource<Result<Vec<Axis>, ServerFnError>>,
    pub people: Resource<Option<(PeopleView, Result<HoldersPage, ServerFnError>)>>,
    pub candidates: Resource<Option<(PeopleView, Result<Candidates, ServerFnError>)>>,
}

// ---------------------------------------------------------------------------
// "Cargar más"
// ---------------------------------------------------------------------------

/// What the list shows of one view and what "Cargar más" does with it.
pub type HoldersPaging = crate::ui::Paging<PeopleView, HoldersPage>;

impl crate::ui::Page for HoldersPage {
    type Row = Holder;
    type Cursor = HolderCursor;

    fn row_id(row: &Holder) -> Uuid {
        row.id
    }

    fn into_parts(self) -> (Vec<Holder>, u64, Option<HolderCursor>) {
        (self.rows, self.total, self.next)
    }
}

// ---------------------------------------------------------------------------
// What it writes
// ---------------------------------------------------------------------------

fn full_name(first: &str, last: &str) -> String {
    format!("{first} {last}")
}

/// What became of giving a value to somebody the search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Given {
    /// What it did, as the message says it.
    Done(String),
    /// Nobody was moved: the person, with what they have now.
    Changed(Candidate),
}

/// Gives `value` (called `name`) to `person`, moving them from the one the
/// search found them with, if they still have it.
pub async fn give(value: ValueKey, name: &str, person: &Candidate) -> Result<Given, ServerFnError> {
    let expected = person.current.as_ref().map(|value| value.key.id);
    let answer = assign_person(value, person.id, expected).await?;
    let who = full_name(&person.first_name, &person.last_name);
    Ok(match (answer, &person.current) {
        (Assignment::Changed { current }, _) => Given::Changed(Candidate {
            current,
            ..person.clone()
        }),
        (Assignment::Done, Some(_)) => Given::Done(format!("{who} pasó a {name}.")),
        (Assignment::Done, None) => Given::Done(format!("Agregaste a {who} a {name}.")),
    })
}

/// Takes `value` (called `name`) from the legajo `person`, `who`, and
/// answers what it did.
pub async fn take(
    value: ValueKey,
    name: &str,
    person: Uuid,
    who: &str,
) -> Result<String, ServerFnError> {
    remove_person(value, person).await?;
    Ok(format!("Quitaste a {who} de {name}."))
}

/// A change that is asked first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Confirm {
    /// Somebody who has another value, `from`, of the axis.
    Move {
        head: Head,
        person: Candidate,
        from: String,
        /// They got it after the search: nobody was moved, and it is asked
        /// again.
        again: bool,
    },
    /// Taking the value from somebody.
    Take { head: Head, id: Uuid, who: String },
}

/// What follows when nobody was moved because `person` changed meanwhile:
/// with another value now, the change is asked again (S4); with none, what
/// to say.
pub(super) fn asked_again(head: Head, person: Candidate) -> Result<Confirm, String> {
    match &person.current {
        Some(current) => Ok(Confirm::Move {
            from: current.name.clone(),
            head,
            person,
            again: true,
        }),
        None => Err(left_without(&head, &person)),
    }
}

/// What to say of `person`, who no longer has the other value they had.
fn left_without(head: &Head, person: &Candidate) -> String {
    format!(
        "{} ya no tiene otro valor de {}: agregalo de nuevo desde la búsqueda.",
        full_name(&person.first_name, &person.last_name),
        head.axis_name,
    )
}

/// What the page says of a change about `head` answered with its dialog
/// closed; nothing if it was made.
fn not_made(head: &Head, answer: Result<Given, ServerFnError>) -> Option<String> {
    let why = match answer {
        Ok(Given::Done(_)) => return None,
        Ok(Given::Changed(person)) => match &person.current {
            Some(current) => format!(
                "{} hoy tiene {}.",
                full_name(&person.first_name, &person.last_name),
                current.name
            ),
            None => left_without(head, &person),
        },
        Err(err) => refusal_text(&err),
    };
    Some(format!(
        "No se guardó el último cambio en las personas de {}. {why}",
        head.value.name
    ))
}

/// The value the dialog is about, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Head {
    pub axis_name: String,
    pub value: AxisValue,
}

/// The value `key` of `axes`, if it is there.
fn head(axes: &[Axis], key: ValueKey) -> Option<Head> {
    let axis = axes.iter().find(|axis| axis.key == key.axis)?;
    let value = axis.values.iter().find(|value| value.key == key)?;
    Some(Head {
        axis_name: axis.name.clone(),
        value: value.clone(),
    })
}

/// What the dialog remembers above its lists.
#[derive(Clone, Copy)]
pub(super) struct DialogUi {
    page: PageUi,
    view: Memo<Option<PeopleView>>,
    /// As typed (the URL follows it).
    search: RwSignal<String>,
    confirm: RwSignal<Option<Confirm>>,
    busy: RwSignal<bool>,
    /// Why the last change did not go through.
    failed: RwSignal<Option<String>>,
}

impl DialogUi {
    pub(super) fn new(
        page: PageUi,
        view: Memo<Option<PeopleView>>,
        search: RwSignal<String>,
    ) -> Self {
        Self {
            page,
            view,
            search,
            confirm: RwSignal::new(None),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
        }
    }

    fn ask(self, confirm: Confirm) {
        self.failed.set(None);
        self.confirm.set(Some(confirm));
    }

    fn close_confirm(self) {
        if !self.busy.get_untracked() {
            self.failed.set(None);
            self.confirm.set(None);
        }
    }

    /// Sends `change` about the value `head`, unless one is on its way:
    /// done, everything is read again, the message says it and `then` runs;
    /// if the person changed meanwhile, it is asked again ([`asked_again`]);
    /// refused, what was asked stays open and says why. With the dialog
    /// closed by then, the page says what was not made ([`not_made`]).
    pub(super) fn run(
        self,
        head: Head,
        change: impl Future<Output = Result<Given, ServerFnError>> + 'static,
        then: Callback<()>,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.failed.set(None);
        self.page.notice.set(None);
        self.page.alert.set(None);
        leptos::task::spawn_local(async move {
            let answer = change.await;
            // The dialog may be closed when the answer arrives; what the
            // page shows changed all the same.
            if answer.is_ok() {
                self.page.refresh.try_update(|n| *n += 1);
            }
            if self.busy.is_disposed() {
                if let Some(why) = not_made(&head, answer) {
                    self.page.alert.try_set(Some(why));
                }
                return;
            }
            self.busy.set(false);
            match answer {
                Ok(Given::Done(done)) => {
                    self.confirm.set(None);
                    self.page.notice.set(Some(done));
                    then.run(());
                }
                Ok(Given::Changed(person)) => match asked_again(head, person) {
                    Ok(confirm) => self.confirm.set(Some(confirm)),
                    Err(text) => {
                        self.confirm.set(None);
                        self.failed.set(Some(text));
                    }
                },
                Err(err) => self.failed.set(Some(refusal_text(&err))),
            }
        });
    }
}

// ---------------------------------------------------------------------------
// The dialog
// ---------------------------------------------------------------------------

/// The dialog of `value`: its people, or somebody to add.
#[component]
pub(super) fn PeopleDialog(
    value: ValueKey,
    view: Memo<Option<PeopleView>>,
    search: RwSignal<String>,
    answers: PeopleAnswers,
    ui: PageUi,
) -> impl IntoView {
    let adding = Memo::new(move |_| view.with(|view| view.as_ref().is_some_and(|v| v.adding)));
    let ui = DialogUi::new(ui, view, search);
    let navigate = use_navigate();
    let go = Callback::new(move |(href, replace): (String, bool)| {
        navigate(
            &href,
            NavigateOptions {
                scroll: false,
                replace,
                ..Default::default()
            },
        );
    });
    let on_close = Callback::new(move |()| go.run((PAGE_HREF.to_owned(), false)));
    let to_list = Callback::new(move |()| go.run((PeopleView::list(value).href(), false)));
    let on_search = Callback::new(move |text: String| {
        // Typed over or restored by Back/Forward: this write is stale.
        if search.with_untracked(|current| *current != text) {
            return;
        }
        if let Some(view) = view.get_untracked() {
            let view = PeopleView {
                search: text,
                ..view
            };
            go.run((view.href(), true));
        }
    });
    // From one side to the other, the focus goes to where it goes on.
    Effect::new(move |before: Option<bool>| {
        let now = adding.get();
        if before.is_some_and(|before| before != now) {
            focus_first(if now {
                vec![ADD_SEARCH_ID.to_owned()]
            } else {
                vec![ADD_LINK_ID.to_owned(), LIST_SEARCH_ID.to_owned()]
            });
        }
        now
    });
    let body = move || {
        if adding.get() {
            view! { <AddSide value answers ui on_search to_list/> }.into_any()
        } else {
            view! { <ListSide value answers ui on_search/> }.into_any()
        }
    };
    view! {
        <DialogPanel on_close id="seg-personas" labelledby=TITLE_ID>
            {body}
            // Beside both sides: adding somebody goes back to the list, and
            // the region must be there before its message is.
            <NoticeRegion notice=ui.page.notice class="mx-4 mb-4 sm:mx-6"/>
        </DialogPanel>
        <ConfirmDialog value adding ui to_list/>
    }
}

/// "Convenio · 12 personas, 1 desactivada".
fn count_line(head: &Head) -> String {
    format!(
        "{} · {}{}",
        head.axis_name,
        people_count(head.value.people_total),
        deactivated(&head.value)
    )
}

/// The close button of the dialog.
fn close_button() -> AnyView {
    view! {
        <IconButton icon=IconName::X label="Cerrar" variant=ButtonVariant::Text href=PAGE_HREF/>
    }
    .into_any()
}

const HEADER: &str = "flex shrink-0 items-start gap-2 border-b border-line py-4 pr-4 pl-4 sm:pl-6";

/// The people who have the value.
#[component]
fn ListSide(
    value: ValueKey,
    answers: PeopleAnswers,
    ui: DialogUi,
    on_search: Callback<String>,
) -> impl IntoView {
    let note = match value.axis {
        AxisKey::Area => Some("El área de cada persona se cambia desde su perfil."),
        AxisKey::Position => Some("El puesto de cada persona se cambia desde su perfil."),
        AxisKey::Location => Some("La sede de cada persona se cambia desde su perfil."),
        AxisKey::Custom(_) => None,
    };
    let own = note.is_none();
    let title = move || {
        view! {
            <div class="flex min-w-0 flex-1 items-start gap-2">
                <Transition fallback=|| view! {
                    <h2 id=TITLE_ID class=TITLE>"Personas de un valor"</h2>
                }>
                    {move || Suspend::new(async move {
                        let head = answers.axes.await.ok().and_then(|axes| head(&axes, value));
                        match head {
                            Some(head) => {
                                let archived = head.value.archived;
                                let line = count_line(&head);
                                view! {
                                    <div class="min-w-0 flex-1">
                                        <h2 id=TITLE_ID class=TITLE>{format!("Personas de {}", head.value.name)}</h2>
                                        <p class="flex flex-wrap items-center gap-2 text-sm text-ink-muted">
                                            {line}
                                            {archived.then(|| view! {
                                                <StatusPill tone=StatusTone::Neutral>"Archivado"</StatusPill>
                                            })}
                                        </p>
                                    </div>
                                    // Nobody has it: the empty list offers it.
                                    {(own && !archived && head.value.people_total > 0).then(|| view! {
                                        <Button
                                            variant=ButtonVariant::Outline
                                            icon=IconName::UserPlus
                                            href=PeopleView { adding: true, ..PeopleView::list(value) }.href()
                                            attr:id=ADD_LINK_ID
                                        >
                                            <span class="sr-only sm:not-sr-only">"Agregar persona"</span>
                                        </Button>
                                    })}
                                }
                                .into_any()
                            }
                            None => view! {
                                <h2 id=TITLE_ID class=TITLE>"Personas de un valor"</h2>
                            }
                            .into_any(),
                        }
                    })}
                </Transition>
            </div>
        }
    };
    let list = move || {
        Suspend::new(async move {
            let head = answers.axes.await.ok().and_then(|axes| head(&axes, value));
            match answers.people.await {
                Some((view, Ok(page))) if view.value == value => {
                    view! { <Listing view page head ui on_search/> }.into_any()
                }
                Some((view, Err(err))) if view.value == value => {
                    view! { <p role="alert" class=ALERT>{refusal_text(&err)}</p> }.into_any()
                }
                // The answer is still the one of what was open before.
                _ => loading(),
            }
        })
    };
    view! {
        <header class=HEADER>{title()} {close_button()}</header>
        <div class="flex shrink-0 flex-col gap-3 px-4 pt-4 pb-3 sm:px-6">
            {note.map(|note| view! {
                <p class="flex items-start gap-2 rounded-control bg-info-subtle px-4 py-3 text-sm text-info-fg">
                    <Icon name=IconName::Info size=16 class="mt-0.5 shrink-0"/>
                    <span>{format!("Esta lista es solo para consultar. {note}")}</span>
                </p>
            })}
            <SearchInput
                value=ui.search
                id=LIST_SEARCH_ID
                label="Buscar por nombre o email"
                placeholder="Buscar por nombre o email"
                on_search
                debounce_ms=300
            />
        </div>
        <div id=LIST_ID class="min-h-0 flex-1 overflow-y-auto px-4 pb-5 sm:px-6">
            <Transition fallback=loading>{list}</Transition>
        </div>
    }
}

/// Where a search that finds nobody looked, among the `whole` people of the
/// value (`None`: not known).
pub(super) fn searched_text(whole: Option<u64>) -> String {
    let looked = match whole {
        Some(1) => "en la única persona".to_owned(),
        Some(n) if n > 1 => format!("entre las {n} personas"),
        _ => "entre las personas".to_owned(),
    };
    format!("Buscamos {looked} de este valor. Probá con otro nombre o con el email.")
}

fn loading() -> AnyView {
    view! { <Skeleton kind=SkeletonKind::List rows=4 label="Buscando personas…"/> }.into_any()
}

/// One page of people and what "Cargar más" adds, or why there is nobody.
#[component]
fn Listing(
    view: PeopleView,
    page: HoldersPage,
    head: Option<Head>,
    ui: DialogUi,
    on_search: Callback<String>,
) -> impl IntoView {
    let value = view.value;
    let own = matches!(value.axis, AxisKey::Custom(_));
    let search = view.search.trim().to_owned();
    if page.total == 0 {
        if search.is_empty() {
            let title = "Nadie tiene este valor todavía";
            let addable = own && head.is_some_and(|head| !head.value.archived);
            return if addable {
                view! {
                    <EmptyState
                        icon=IconName::Users
                        title
                        description="Agregá personas desde acá o desde el perfil de cada una."
                        action_label="Agregar persona"
                        action_icon=IconName::UserPlus
                        action_href=PeopleView { adding: true, ..PeopleView::list(value) }.href()
                    />
                }
                .into_any()
            } else {
                view! { <EmptyState icon=IconName::Users title/> }.into_any()
            };
        }
        let whole = head.map(|head| head.value.people_total);
        return view! {
            <EmptyState
                icon=IconName::Search
                title=format!("No encontramos a nadie con «{search}»")
                description=searched_text(whole)
                action_label="Borrar búsqueda"
                on_action=Callback::new(move |()| {
                    ui.search.set(String::new());
                    on_search.run(String::new());
                })
            />
        }
        .into_any();
    }
    let paging = RwSignal::new(HoldersPaging::new(view, page));
    let rows = Signal::derive(move || paging.with(|paging| paging.rows().to_vec()));
    let shown = Signal::derive(move || paging.with(|paging| paging.rows().len()));
    let total = Signal::derive(move || paging.with(|paging| paging.total() as usize));
    let more = Signal::derive(move || paging.with(HoldersPaging::has_more));
    let loading = Signal::derive(move || paging.with(HoldersPaging::loading));
    let load_more = Callback::new(move |()| load_more(ui, paging));
    let head = StoredValue::new(head);
    let footer = move || match paging.with(|paging| paging.failed().map(str::to_owned)) {
        Some(message) => view! {
            <div role="alert" class=format!("{ALERT} mt-4 flex flex-wrap items-center gap-3")>
                <span class="flex-1">{message}</span>
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    disabled=loading
                    on:click=move |_| load_more.run(())
                >
                    "Reintentar"
                </Button>
            </div>
        }
        .into_any(),
        None => view! {
            <LoadMoreFooter
                shown
                total
                more
                on_load_more=load_more
                loading
                end_message="Llegaste al final de la lista."
                top_id=LIST_ID
            />
        }
        .into_any(),
    };
    view! {
        <p class="sticky top-0 z-10 flex h-10 items-center rounded-control bg-surface-muted px-4 text-sm font-semibold text-ink-muted">
            "Persona"
        </p>
        <ul aria-label="Personas">
            <For
                each=move || rows.get()
                key=|row| row.id
                children=move |row| {
                    let end = if own {
                        take_button(&row, head, ui)
                    } else {
                        profile_link(&row)
                    };
                    let off = !row.active;
                    person_line(row.first_name, row.last_name, row.email, &search, off, None, end)
                }
            />
        </ul>
        {footer}
    }
    .into_any()
}

/// Asks for the next page of `paging`.
fn load_more(ui: DialogUi, paging: RwSignal<HoldersPaging>) {
    let Some(after) = paging.try_update(HoldersPaging::ask).flatten() else {
        return;
    };
    let asked = paging.with_untracked(|paging| paging.query().clone());
    leptos::task::spawn_local(async move {
        let answer = value_people(asked.value, asked.search, Some(after.clone()))
            .await
            .map_err(|err| refusal_text(&err));
        let current = ui.view.try_get_untracked().flatten();
        paging.try_update(|paging| paging.answered(&after, current.as_ref(), answer));
    });
}

/// One person: avatar, name (what the search found, marked), e-mail,
/// whether they are deactivated, a line of `detail` and what can be done.
fn person_line(
    first: String,
    last: String,
    email: String,
    search: &str,
    off: bool,
    detail: Option<String>,
    end: AnyView,
) -> AnyView {
    let name = full_name(&first, &last);
    view! {
        <li class="flex min-h-16 items-center gap-3 border-b border-line py-2 pr-1 pl-1 sm:pl-4">
            <Avatar name=name.clone() size=AvatarSize::Md decorative=true/>
            <div class="min-w-0 flex-1">
                <p class="flex flex-wrap items-center gap-x-2 gap-y-0.5 font-semibold text-ink">
                    <span class="min-w-0 [overflow-wrap:anywhere]">{highlight(&name, search)}</span>
                    {off.then(|| view! {
                        <StatusPill tone=StatusTone::Neutral>"Desactivado"</StatusPill>
                    })}
                </p>
                <p class="text-sm text-ink-muted [overflow-wrap:anywhere]">{highlight(&email, search)}</p>
                {detail.map(|detail| view! { <p class="text-sm text-ink-muted">{detail}</p> })}
            </div>
            {end}
        </li>
    }
    .into_any()
}

/// "Quitar", asked first.
fn take_button(row: &Holder, head: StoredValue<Option<Head>>, ui: DialogUi) -> AnyView {
    let who = full_name(&row.first_name, &row.last_name);
    let id = row.id;
    let label = format!("Quitar a {who}");
    view! {
        <IconButton
            icon=IconName::X
            label=label
            variant=ButtonVariant::Text
            on:click=move |_| {
                if let Some(head) = head.get_value() {
                    ui.ask(Confirm::Take { head, id, who: who.clone() });
                }
            }
        />
    }
    .into_any()
}

/// The person's profile in the console, where a value of the system
/// changes.
fn profile_link(row: &Holder) -> AnyView {
    let who = full_name(&row.first_name, &row.last_name);
    view! {
        <Button
            variant=ButtonVariant::Text
            size=ButtonSize::Sm
            href=profile_href(&ParamsMap::new(), row.id, Section::Work, None)
            attr:aria-label=format!("Ver el perfil de {who}")
        >
            "Ver perfil"
        </Button>
    }
    .into_any()
}

/// Looking for somebody to give the value to.
#[component]
fn AddSide(
    value: ValueKey,
    answers: PeopleAnswers,
    ui: DialogUi,
    on_search: Callback<String>,
    to_list: Callback<()>,
) -> impl IntoView {
    let subtitle = move || {
        Suspend::new(async move {
            let head = answers.axes.await.ok().and_then(|axes| head(&axes, value));
            head.map(|head| {
                view! {
                    <p class="text-sm text-ink-muted [overflow-wrap:anywhere]">
                        {format!("{} · {}", head.axis_name, head.value.name)}
                    </p>
                }
            })
        })
    };
    let results = move || {
        Suspend::new(async move {
            let head = answers.axes.await.ok().and_then(|axes| head(&axes, value));
            let Some(head) = head else {
                return view! { <p role="alert" class=ALERT>{VALUE_NOT_FOUND}</p> }.into_any();
            };
            if head.value.archived {
                return view! { <p role="alert" class=ALERT>{VALUE_ARCHIVED}</p> }.into_any();
            }
            match answers.candidates.await {
                Some((view, Ok(found))) if view.value == value => {
                    view! { <Found search=view.search found head ui to_list/> }.into_any()
                }
                Some((view, Err(err))) if view.value == value => {
                    view! { <p role="alert" class=ALERT>{refusal_text(&err)}</p> }.into_any()
                }
                _ => loading(),
            }
        })
    };
    // A refusal of "Agregar", which asks nothing first.
    let failure = move || {
        ui.failed
            .get()
            .filter(|_| ui.confirm.with(Option::is_none))
            .map(|message| view! { <p role="alert" class=ALERT>{message}</p> })
    };
    view! {
        <header class=HEADER>
            <IconButton
                icon=IconName::ArrowLeft
                label="Volver a la lista"
                variant=ButtonVariant::Text
                href=PeopleView::list(value).href()
            />
            <div class="min-w-0 flex-1">
                <h2 id=TITLE_ID class=TITLE>"Agregar persona"</h2>
                <Transition fallback=|| ()>{subtitle}</Transition>
            </div>
            {close_button()}
        </header>
        <div class="flex shrink-0 flex-col gap-3 px-4 pt-4 pb-3 sm:px-6">
            {failure}
            <div data-autofocus="">
                <SearchInput
                    value=ui.search
                    id=ADD_SEARCH_ID
                    label="Buscar a quién agregar por nombre o email"
                    placeholder="Buscar por nombre o email"
                    on_search
                    debounce_ms=300
                />
            </div>
        </div>
        <div class="min-h-0 flex-1 overflow-y-auto px-4 pb-5 sm:px-6">
            <Transition fallback=loading>{results}</Transition>
        </div>
    }
}

/// Whom the search found: each with the value they have now.
#[component]
fn Found(
    search: String,
    found: Candidates,
    head: Head,
    ui: DialogUi,
    to_list: Callback<()>,
) -> impl IntoView {
    let search = search.trim().to_owned();
    let axis = head.axis_name.clone();
    if search.is_empty() {
        return view! {
            <EmptyState
                icon=IconName::UserPlus
                title="Buscá a quién agregar"
                description=format!(
                    "Aparecen las personas activas. Cada persona tiene un solo valor de {axis}."
                )
            />
        }
        .into_any();
    }
    if found.rows.is_empty() {
        return view! {
            <EmptyState
                icon=IconName::Search
                title=format!("No hay personas activas con «{search}»")
                description="Probá con otro nombre o con el email."
            />
        }
        .into_any();
    }
    let more = found.more.then(|| {
        view! {
            <p class="pt-4 text-center text-sm text-ink-muted">
                "Hay más personas: escribí más del nombre o el email."
            </p>
        }
    });
    let rows = found
        .rows
        .into_iter()
        .map(|person| {
            let (detail, end) = candidate_end(&person, &head, ui, to_list);
            person_line(
                person.first_name,
                person.last_name,
                person.email,
                &search,
                false,
                detail,
                end,
            )
        })
        .collect_view();
    view! {
        <ul aria-label="Resultados">{rows}</ul>
        {more}
    }
    .into_any()
}

/// The value `person` has now and what can be done: nothing for who already
/// has it, moving (asked first) for who has another, or adding.
fn candidate_end(
    person: &Candidate,
    head: &Head,
    ui: DialogUi,
    to_list: Callback<()>,
) -> (Option<String>, AnyView) {
    let who = full_name(&person.first_name, &person.last_name);
    let (person, head) = (person.clone(), head.clone());
    match person.current.clone() {
        Some(NamedValue { key, .. }) if key == head.value.key => (
            None,
            view! { <span class="shrink-0 pr-3 text-sm text-ink-muted">"Ya lo tiene"</span> }
                .into_any(),
        ),
        Some(NamedValue { name: from, .. }) => (
            Some(format!("Hoy: {from}")),
            view! {
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    disabled=ui.busy
                    attr:aria-label=format!("Cambiar el valor de {who}")
                    on:click=move |_| ui.ask(Confirm::Move {
                        head: head.clone(),
                        person: person.clone(),
                        from: from.clone(),
                        again: false,
                    })
                >
                    "Cambiar"
                </Button>
            }
            .into_any(),
        ),
        None => (
            Some(format!("Sin valor de {}", head.axis_name)),
            view! {
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    disabled=ui.busy
                    attr:aria-label=format!("Agregar a {who}")
                    on:click=move |_| {
                        let (value, person) = (head.value.clone(), person.clone());
                        ui.run(
                            head.clone(),
                            async move { give(value.key, &value.name, &person).await },
                            to_list,
                        );
                    }
                >
                    "Agregar"
                </Button>
            }
            .into_any(),
        ),
    }
}

/// "¿Cambiar …?" and "¿Quitar a …?", over the dialog.
#[component]
fn ConfirmDialog(
    value: ValueKey,
    adding: Memo<bool>,
    ui: DialogUi,
    to_list: Callback<()>,
) -> impl IntoView {
    // Back or Forward may leave the side that asked it.
    let asked = Memo::new(move |_| {
        ui.confirm
            .get()
            .filter(|confirm| matches!(confirm, Confirm::Move { .. }) == adding.get())
    });
    let title = Signal::derive(move || match asked.get() {
        Some(Confirm::Move { head, person, .. }) => format!(
            "¿Cambiar el valor de {} de {}?",
            head.axis_name,
            full_name(&person.first_name, &person.last_name)
        ),
        Some(Confirm::Take { who, .. }) => format!("¿Quitar a {who}?"),
        None => String::new(),
    });
    // Who was taken away takes their button with them: the focus goes to the
    // search, which the list being read again does not rebuild.
    let stay = Callback::new(|()| focus_first(vec![LIST_SEARCH_ID.to_owned()]));
    let on_yes = move |_| match asked.get_untracked() {
        Some(Confirm::Move { head, person, .. }) => {
            let name = head.value.name.clone();
            ui.run(
                head,
                async move { give(value, &name, &person).await },
                to_list,
            );
        }
        Some(Confirm::Take { head, id, who }) => {
            let name = head.value.name.clone();
            ui.run(
                head,
                async move { take(value, &name, id, &who).await.map(Given::Done) },
                stay,
            );
        }
        None => {}
    };
    let body = move || {
        asked.get().map(|confirm| match confirm {
            Confirm::Move {
                head, from, again, ..
            } => {
                let Head { axis_name, value } = head;
                view! {
                    {again.then(|| view! {
                        <p role="alert" class="mb-3 text-sm font-medium text-warning-fg">
                            "Su valor cambió recién y todavía no se lo cambiaste."
                        </p>
                    })}
                    <p>
                        "Hoy tiene "
                        <b class="font-semibold text-ink">{from}</b>
                        {format!(
                            ". Como cada persona tiene un solo valor de {axis_name}, sale de ahí y pasa a "
                        )}
                        <b class="font-semibold text-ink">{value.name}</b>
                        "."
                    </p>
                    <p class="mt-3 text-sm">
                        "Desde ese momento ve las publicaciones dirigidas al valor nuevo y deja de \
                         ver las del anterior."
                    </p>
                }
                .into_any()
            }
            Confirm::Take { head, .. } => view! {
                <p>
                    {format!(
                        "Queda sin valor de {} y deja de ver las publicaciones dirigidas a {}. La \
                         podés volver a agregar cuando quieras.",
                        head.axis_name,
                        head.value.name,
                    )}
                </p>
            }
            .into_any(),
        })
    };
    let failure = move || {
        ui.failed.get().map(
            |message| view! { <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p> },
        )
    };
    let answers = move || {
        let (variant, label) = match asked.get()? {
            Confirm::Move { .. } => (ButtonVariant::Primary, "Cambiar valor"),
            Confirm::Take { .. } => (ButtonVariant::Danger, "Quitar"),
        };
        Some(view! {
            <Button
                variant=ButtonVariant::Text
                disabled=ui.busy
                attr:data-autofocus=""
                on:click=move |_| ui.close_confirm()
            >
                "Cancelar"
            </Button>
            <Button variant disabled=ui.busy on:click=on_yes>{label}</Button>
        })
    };
    view! {
        <Dialog
            open=Signal::derive(move || asked.with(Option::is_some))
            on_close=move |()| ui.close_confirm()
            title=title
            id="seg-confirmar"
        >
            {body}
            {failure}
            <DialogFooter slot>{answers}</DialogFooter>
        </Dialog>
    }
}

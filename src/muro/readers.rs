//! «Visto por N» of a card, in the Muro and in Noticias (T9 of
//! `odd/tasks/muro-interaccion.md`; S4 and S9; after
//! `design/muro-interaccion/03-visto-por.html`): the number, for everybody
//! ([`SeenBy`]); and, for the author and whoever moderates, who they are, in
//! a dialog with a search and «Cargar más» ([`ReadersDialog`]). Who may ask
//! is the server's answer ([`PostView::readers`] and
//! [`crate::comms::post_readers`]); here, only what is offered.
//!
//! The page holds [`ReadersUi`], outside the feed: a card that is built
//! again, or that leaves, does not touch the dialog. Nothing is read until
//! somebody opens it, so there is no resource for the page to come with.

use leptos::prelude::*;
use uuid::Uuid;

use super::delete::DeleteUi;
use super::feed::FeedUi;
use super::focus::{focus, focus_back, focus_still, held, next, Awaited, Focus};
use super::refusal::why;
use super::target::{card_id, Target};
use crate::comms::{post_readers, PostView, Reader, ReadersPage};
use crate::people::NO_POSITION;
use crate::ui::{
    Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, DialogPanel, EmptyState, Icon,
    IconButton, IconName, LoadMoreFooter, Paging, SearchInput, Skeleton, SkeletonKind, StatusPill,
    StatusTone,
};

const DIALOG_ID: &str = "publicacion-lectores";
const TITLE_ID: &str = "publicacion-lectores-titulo";
const SEARCH_ID: &str = "publicacion-lectores-buscar";
const LIST_ID: &str = "publicacion-lectores-lista";
/// Id of the «Reintentar» of a page that could not be read.
const RETRY_ID: &str = "publicacion-lectores-reintentar";

/// What a legajo without an área says.
const NO_AREA: &str = "Sin área";

/// The people the dialog shows, of those a search finds.
type ReadersPaging = Paging<String, ReadersPage>;

/// What there is of the list.
#[derive(Clone, PartialEq)]
enum List {
    /// The first answer is on its way.
    Loading,
    /// No search could be read, and why the last one was not.
    Failed(String),
    Read(ReadersPaging),
}

/// The open dialog: whose readers, the search and the list.
#[derive(Clone, Copy)]
pub(crate) struct ReadersUi {
    /// The publication it is about.
    of: RwSignal<Option<Target>>,
    /// As it is typed.
    search: RwSignal<String>,
    /// How many viewed it, whatever is searched: as its card said, until the
    /// list says.
    everyone: RwSignal<u64>,
    list: RwSignal<List>,
    /// Whether a search is on its way: what is on screen is of the one
    /// before.
    searching: RwSignal<bool>,
    /// Why the last search could not be read, over the names of the one
    /// before, until one is.
    unread: RwSignal<Option<String>>,
    /// How many searches were asked for: only the answers to the last one,
    /// of the publication it was asked for, are taken.
    asked: RwSignal<u32>,
    /// Re-reads the feed when the publication is not there any more.
    page: DeleteUi,
}

/// What is asked of the server.
#[derive(Clone, Debug, PartialEq)]
struct Ask {
    /// The search it belongs to ([`ReadersUi::asked`]).
    number: u32,
    post: Uuid,
    search: String,
    /// Where the page starts; none, the first one.
    after: Option<i64>,
}

impl ReadersUi {
    /// Closed, on the page of `page`.
    pub fn new(page: DeleteUi) -> Self {
        Self {
            of: RwSignal::new(None),
            search: RwSignal::new(String::new()),
            everyone: RwSignal::new(0),
            list: RwSignal::new(List::Loading),
            searching: RwSignal::new(false),
            unread: RwSignal::new(None),
            asked: RwSignal::new(0),
            page,
        }
    }

    /// Opens it for `post`, which `views` people viewed: what to ask.
    fn open(self, post: Target, views: i64) -> Option<Ask> {
        self.of.set(Some(post));
        self.search.set(String::new());
        self.everyone.set(views.max(0) as u64);
        self.list.set(List::Loading);
        self.unread.set(None);
        self.first()
    }

    /// Closes it: what is on its way is nothing.
    fn close(self) -> Option<Uuid> {
        let post = self.of.get_untracked()?.id();
        self.asked.update(|asked| *asked += 1);
        self.of.set(None);
        Some(post)
    }

    /// Closes it, and the focus goes back to the button that opened it.
    fn dismiss(self) {
        if let Some(post) = self.close() {
            // Once it is not over the page.
            request_animation_frame(move || {
                focus(&button_id(post));
                focus_back(&card_id(post));
            });
        }
    }

    /// Asks for the first page of what is typed.
    fn first(self) -> Option<Ask> {
        let post = self.of.get_untracked()?.id();
        self.asked.update(|asked| *asked += 1);
        self.searching.set(true);
        Some(Ask {
            number: self.asked.get_untracked(),
            post,
            search: self.search.get_untracked().trim().to_owned(),
            after: None,
        })
    }

    /// «Reintentar», when a search could not be read: nothing while it, or
    /// another one, is on its way.
    fn retry(self) -> Option<Ask> {
        if self.searching.get_untracked() {
            return None;
        }
        self.first()
    }

    /// «Cargar más», or its «Reintentar»: nothing while a page or another
    /// search is on its way, nor when the last one could not be read.
    fn more(self) -> Option<Ask> {
        let post = self.of.get_untracked()?.id();
        if self.searching.get_untracked() || self.unread.with_untracked(Option::is_some) {
            return None;
        }
        let ask = |list: &mut List| match list {
            List::Read(paging) => paging.ask().map(|after| (paging.query().clone(), after)),
            _ => None,
        };
        let (search, after) = self.list.try_update(ask).flatten()?;
        Some(Ask {
            number: self.asked.get_untracked(),
            post,
            search,
            after: Some(after),
        })
    }

    fn send(self, ask: Option<Ask>) {
        let Some(ask) = ask else {
            return;
        };
        leptos::task::spawn_local(async move {
            let post = ask.post.to_string();
            let answer = post_readers(post, ask.search.clone(), ask.after).await;
            // The page may be gone when the answer arrives.
            if self.of.try_with_untracked(|_| ()).is_none() {
                return;
            }
            let held = held();
            let awaited = self.answered(&ask, answer);
            // Once it is in the dialog.
            leptos::task::tick().await;
            let id = match next(awaited, held) {
                Some(Focus::Goes(id)) => Some(id),
                // The same one, which may have been built again.
                Some(Focus::Returns(held)) => held.id,
                _ => None,
            };
            if let Some(id) = id {
                focus_still(&id);
            }
        });
    }

    /// Takes the answer to `ask`; nothing when another search was asked for
    /// since, or it was closed. What takes the focus, if nothing else has it:
    /// the button that was pressed left, or was disabled.
    fn answered(self, ask: &Ask, answer: Result<ReadersPage, ServerFnError>) -> Option<Awaited> {
        if self.asked.get_untracked() != ask.number {
            return None;
        }
        // «Reintentar» is not disabled: it has it until it leaves.
        let awaited = |id: String| Awaited {
            id,
            from: Some(RETRY_ID.to_owned()),
        };
        let post = self.of.get_untracked()?;
        if answer.as_ref().is_err_and(|err| post.is_gone(err)) {
            self.close();
            self.page.gone(&post, true);
            return None;
        }
        if let Ok(page) = &answer {
            self.everyone.set(page.everyone);
        }
        let answer = answer.map_err(|err| why(&err));
        let Some(after) = ask.after else {
            self.searching.set(false);
            let read = |list: &List| matches!(list, List::Read(_));
            let names = self.list.with_untracked(read);
            let (list, unread, id) = match answer {
                Ok(page) => {
                    let paging = Paging::new(ask.search.clone(), page);
                    (Some(List::Read(paging)), None, TITLE_ID)
                }
                Err(why) if names => (None, Some(why), RETRY_ID),
                Err(why) => (Some(List::Failed(why)), None, RETRY_ID),
            };
            self.unread.set(unread);
            if let Some(list) = list {
                self.list.set(list);
            }
            return Some(awaited(id.to_owned()));
        };
        let id = self.list.try_update(|list| {
            let List::Read(paging) = list else {
                return None;
            };
            let (failed, shown) = (answer.is_err(), paging.rows().len());
            paging.answered(&after, &ask.search, answer);
            if failed {
                return Some(RETRY_ID.to_owned());
            }
            // The first one it brought, where the button was; or the last.
            let rows = paging.rows();
            let row = rows.get(shown).or(rows.last());
            row.map(|row| reader_id(row.id))
        })?;
        id.map(awaited)
    }

    /// Without anything searched, with the focus in the search.
    fn clear(self) {
        self.search.set(String::new());
        self.send(self.first());
        focus(SEARCH_ID);
    }

    /// Reads `list` when it was read.
    fn read<T>(self, what: impl Fn(&ReadersPaging) -> T) -> Option<T> {
        self.list.with(|list| match list {
            List::Read(paging) => Some(what(paging)),
            _ => None,
        })
    }
}

/// Id of «Visto por N» of `post`, when it is a button.
fn button_id(post: Uuid) -> String {
    format!("post-{post}-visto-por")
}

/// Id of `reader` in the list, which may take the focus.
fn reader_id(reader: Uuid) -> String {
    format!("lector-{reader}")
}

/// "1 persona", "N personas".
fn people(count: u64) -> String {
    match count {
        1 => "1 persona".to_owned(),
        n => format!("{n} personas"),
    }
}

/// «Visto por N» of the card of `post`: a button that opens the list for
/// whoever may see it, and text for the rest. The number changes without the
/// card being built again ([`super::pages::Pages::views`]).
#[component]
pub(super) fn SeenBy(post: PostView, ui: FeedUi) -> impl IntoView {
    const LINE: &str = "ml-auto inline-flex min-h-8 items-center gap-1.5 whitespace-nowrap \
        text-sm tabular-nums max-sm:min-h-11";
    let (id, said) = (post.id, post.views);
    // Not in the arena of its card, as [`super::edit::EditUi::card`].
    let views = ArcMemo::new(move |_| ui.pages.views(id).unwrap_or(said));
    let text = {
        let views = views.clone();
        move || format!("Visto por {}", views.get())
    };
    let icon = || view! { <Icon name=IconName::Eye size=16 class="shrink-0"/> };
    if !post.readers {
        return view! {
            <span class=format!("{LINE} font-medium text-ink-muted")>{icon()} <span>{text}</span></span>
        }
        .into_any();
    }
    let post = Target::from(post);
    let label = {
        let views = views.clone();
        move || format!("Visto por {}. Ver quiénes", views.get())
    };
    view! {
        <button
            type="button"
            id=button_id(id)
            aria-haspopup="dialog"
            aria-label=label
            class=format!(
                "{LINE} -mr-2 rounded-control px-2 font-semibold text-brand-700 transition-colors hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600",
            )
            on:click=move |_| {
                // It is in the group of the picker: a press on it is not
                // outside.
                ui.reacting.close();
                let readers = ui.readers;
                readers.send(readers.open(post.clone(), views.get_untracked()));
            }
        >
            {icon()}
            <span>{text}</span>
        </button>
    }
    .into_any()
}

/// What the publication is called under the title: its title, or its first
/// line.
fn subject(post: &Target) -> String {
    let title = match post {
        Target::Post(post) => post.title.as_deref(),
        Target::Comment { .. } => None,
    };
    let first = || post.body().lines().next();
    title.or_else(first).unwrap_or_default().to_owned()
}

/// Who viewed the publication, while it is open: on a phone, the whole
/// screen.
#[component]
pub(crate) fn ReadersDialog(ui: ReadersUi) -> impl IntoView {
    let open = Memo::new(move |_| ui.of.with(Option::is_some));
    move || {
        open.get().then(|| {
            view! {
                // The size of the design: the kit has it bigger.
                <div class="contents sm:[&_#publicacion-lectores]:h-160 sm:[&_#publicacion-lectores]:max-h-[calc(100dvh-4rem)] sm:[&_#publicacion-lectores]:max-w-120">
                    <DialogPanel on_close=move |()| ui.dismiss() id=DIALOG_ID labelledby=TITLE_ID>
                        <Contents ui/>
                    </DialogPanel>
                </div>
            }
        })
    }
}

/// What shows under the title.
#[derive(Clone, PartialEq)]
enum Shows {
    Loading,
    Failed(String),
    /// Nobody viewed it.
    Nobody,
    /// Nobody has what was searched in their name.
    NoneNamed(String),
    People,
}

#[component]
fn Contents(ui: ReadersUi) -> impl IntoView {
    let subject = move || ui.of.with(|post| post.as_ref().map(subject));
    let anybody = Memo::new(move |_| ui.everyone.get() > 0);
    let shows = Memo::new(move |_| {
        ui.list.with(|list| match list {
            List::Loading => Shows::Loading,
            List::Failed(why) => Shows::Failed(why.clone()),
            List::Read(_) if !anybody.get() => Shows::Nobody,
            List::Read(paging) if paging.rows().is_empty() => {
                Shows::NoneNamed(paging.query().clone())
            }
            List::Read(_) => Shows::People,
        })
    });
    let on_search = Callback::new(move |text: String| {
        // Closed, or typed over since: this one is stale.
        if ui.search.with_untracked(|now| *now == text) {
            ui.send(ui.first());
        }
    });
    let retry = Callback::new(move |()| ui.send(ui.retry()));
    let searching = Signal::derive(move || ui.searching.get());
    // Over the names of the search before it.
    let unread = move || {
        let why = ui.unread.get();
        why.map(|why| refused(why, retry, searching))
    };
    let body = move || match shows.get() {
        Shows::Loading => {
            view! { <Skeleton kind=SkeletonKind::List rows=4 label="Buscando personas…"/> }
                .into_any()
        }
        Shows::Failed(message) => refused(message, retry, searching).into_any(),
        Shows::Nobody => view! {
            <EmptyState
                icon=IconName::Eye
                title="Todavía nadie la vio"
                description="Acá van a aparecer las personas a medida que la vean."
            />
        }
        .into_any(),
        Shows::NoneNamed(search) => {
            let among = match ui.everyone.get_untracked() {
                1 => "la única persona que la vio".to_owned(),
                n => format!("las {} que la vieron", people(n)),
            };
            view! {
                <EmptyState
                    icon=IconName::Search
                    title="Nadie con ese nombre la vio"
                    description=format!("Buscaste «{search}» entre {among}.")
                    action_label="Borrar la búsqueda"
                    on_action=Callback::new(move |()| ui.clear())
                />
            }
            .into_any()
        }
        Shows::People => view! { <People ui/> }.into_any(),
    };
    view! {
        <header class="flex min-h-16 shrink-0 items-center gap-3 border-b border-line py-3 pr-4 pl-4 sm:pl-6">
            <div class="min-w-0 flex-1">
                <h2
                    id=TITLE_ID
                    tabindex="-1"
                    data-autofocus=""
                    class="text-base font-semibold text-ink outline-none"
                >
                    {move || format!("Visto por {}", people(ui.everyone.get()))}
                </h2>
                <p class="truncate text-sm text-ink-muted">{subject}</p>
            </div>
            <IconButton
                icon=IconName::X
                label="Cerrar"
                variant=ButtonVariant::Text
                class="max-sm:size-11"
                on:click=move |_| ui.dismiss()
            />
        </header>
        {move || anybody.get().then(|| view! {
            // On a phone, as big as a finger.
            <div class="shrink-0 px-4 pt-4 pb-2 max-sm:[&_button]:right-0 max-sm:[&_button]:size-11 max-sm:[&_input]:h-11 max-sm:[&_input]:pr-11 sm:px-6">
                <SearchInput
                    value=ui.search
                    id=SEARCH_ID
                    label="Buscar por nombre"
                    placeholder="Buscar por nombre"
                    on_search
                    debounce_ms=300
                />
            </div>
        })}
        <div
            id=LIST_ID
            tabindex="0"
            role="group"
            aria-label="Personas que la vieron"
            aria-busy=move || ui.searching.get().then_some("true")
            class="min-h-0 flex-1 overflow-y-auto px-4 pb-4 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600 max-sm:[&_button]:h-11 sm:px-6 sm:pb-5"
        >
            {unread}
            {body}
        </div>
    }
}

/// Why it could not be read, and «Reintentar»: while it is `waiting` for the
/// answer it says so, and `retry` does nothing. It is not disabled, which
/// would take the focus from it.
fn refused(message: String, retry: Callback<()>, waiting: Signal<bool>) -> impl IntoView {
    view! {
        <div
            role="alert"
            class="mt-4 flex flex-wrap items-center gap-3 rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg"
        >
            <span class="flex-1">{message}</span>
            <Button
                variant=ButtonVariant::Outline
                size=ButtonSize::Sm
                class="aria-disabled:cursor-default aria-disabled:opacity-60"
                attr:id=RETRY_ID
                attr:aria-disabled=move || waiting.get().then_some("true")
                on:click=move |_| retry.run(())
            >
                {move || if waiting.get() { "Cargando…" } else { "Reintentar" }}
            </Button>
        </div>
    }
}

/// The people found, how many of them there are, and «Cargar más».
#[component]
fn People(ui: ReadersUi) -> impl IntoView {
    let rows = move || ui.read(|paging| paging.rows().to_vec()).unwrap_or_default();
    let shown = Signal::derive(move || ui.read(|paging| paging.rows().len()).unwrap_or_default());
    let total = Signal::derive(move || ui.read(|paging| paging.total() as usize).unwrap_or(0));
    let more = Signal::derive(move || ui.read(Paging::has_more).unwrap_or_default());
    let loading =
        Signal::derive(move || ui.searching.get() || ui.read(Paging::loading).unwrap_or_default());
    let failed = Memo::new(move |_| {
        ui.read(|paging| paging.failed().map(str::to_owned))
            .flatten()
    });
    let load_more = Callback::new(move |()| ui.send(ui.more()));
    // They are not those of the last search: there are no more to bring.
    let of_before = Memo::new(move |_| ui.unread.with(Option::is_some));
    let end = move || match failed.get() {
        _ if of_before.get() => None,
        Some(message) => Some(refused(message, load_more, loading).into_any()),
        // Once everybody is there, the count says it.
        None => more.get().then(|| {
            view! {
                <LoadMoreFooter shown total more on_load_more=load_more loading brief=true/>
            }
            .into_any()
        }),
    };
    view! {
        <ul>
            <For each=rows key=|row| row.id let:row>
                {person(row)}
            </For>
        </ul>
        <p role="status" class="pt-4 text-center text-sm tabular-nums text-ink-muted">
            {move || format!("{} de {}", shown.get().min(total.get()), total.get())}
        </p>
        {end}
    }
}

/// One person: their name, whether they are deactivated, their position and
/// their área.
fn person(row: Reader) -> impl IntoView {
    let position = Some(row.position).filter(|position| !position.trim().is_empty());
    let position = position.as_deref().unwrap_or(NO_POSITION);
    let area = row.area.as_deref().unwrap_or(NO_AREA);
    let place = format!("{position} · {area}");
    view! {
        // It takes the focus when «Cargar más» brought it.
        <li
            id=reader_id(row.id)
            tabindex="-1"
            class="flex items-center gap-3 rounded-control py-2.5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600"
        >
            <Avatar name=row.name.clone() size=AvatarSize::Md decorative=true/>
            <div class="min-w-0 flex-1">
                <p class="flex flex-wrap items-center gap-x-2 gap-y-0.5 leading-5 font-semibold text-ink">
                    <span class="min-w-0 [overflow-wrap:anywhere]">{row.name}</span>
                    {(!row.active).then(|| view! {
                        <StatusPill tone=StatusTone::Neutral>"Desactivado"</StatusPill>
                    })}
                </p>
                <p class="text-sm text-ink-muted [overflow-wrap:anywhere]">{place}</p>
            </div>
        </li>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{FeedPage, Thread, NOT_FOUND};
    use crate::muro::delete::DeleteDialog;
    use crate::muro::focus::Held;
    use crate::muro::PostCard;
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    /// A publication of `kind` that `views` people viewed; its reader may ask
    /// who when `readers` says so.
    fn post(kind: &str, readers: bool, views: i64) -> PostView {
        PostView {
            id: Uuid::from_u128(7),
            kind: kind.into(),
            title: (kind == "news").then(|| "Horarios de enero".into()),
            body: "Hola a todos.\nEso es todo.".into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: AudienceLabel::Everyone,
            own: false,
            editable: false,
            pinned: false,
            created_label: "hoy".into(),
            edited: false,
            reactions: Vec::new(),
            my_reaction: None,
            comment_count: 0,
            views,
            readers,
            unseen: false,
            poll: None,
            comments: Thread::default(),
        }
    }

    fn html(view: impl IntoView) -> String {
        let html = view.into_view().to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// Runs `test` on a page of the wall.
    fn on_page(test: impl FnOnce(FeedUi)) {
        Owner::new().with(|| test(FeedUi::new(false, RwSignal::new(0))));
    }

    fn dialog(ui: FeedUi) -> String {
        html(view! { <ReadersDialog ui=ui.readers/> })
    }

    /// The people `rows`, of `total` a search finds and `everyone`.
    fn page(
        rows: impl IntoIterator<Item = u128>,
        total: u64,
        everyone: u64,
        next: Option<i64>,
    ) -> ReadersPage {
        let reader = |n: u128| Reader {
            id: Uuid::from_u128(n),
            name: format!("Persona {n}"),
            position: "Chofer de reparto".into(),
            area: Some("Reparto".into()),
            active: true,
        };
        ReadersPage {
            rows: rows.into_iter().map(reader).collect(),
            everyone,
            total,
            next,
        }
    }

    /// Read again, the number of a card that is on the page changes in it.
    #[test]
    fn the_number_changes_in_its_card() {
        on_page(|ui| {
            let feed = |views: i64| FeedPage {
                rows: vec![post("post", true, views)],
                total: 1,
                next: None,
            };
            ui.pages.show(feed(1));
            let card = view! { <PostCard post=post("post", true, 1) ui/> }.into_any();
            ui.deleting.reload();
            ui.pages.answered(1, Ok(feed(2)));
            let html = card.to_html();
            assert!(html.contains(">Visto por 2<"), "{html}");
            assert!(html.contains("Visto por 2. Ver quiénes"), "{html}");
        });
    }

    /// Closed, nothing; open, how many as the card says while the names come,
    /// then ten of them and «Cargar más», which brings the rest once.
    #[test]
    fn it_shows_who_viewed_it_page_after_page() {
        on_page(|ui| {
            assert!(!dialog(ui).contains("dialog"), "{}", dialog(ui));
            let first = ui.readers.open(post("post", true, 11).into(), 11);
            let first = first.expect("it asks");
            assert_eq!((first.search.as_str(), first.after), ("", None));
            let html = dialog(ui);
            let tag = open_tags(&html, r#"role="dialog""#)[0];
            assert_eq!(attr(tag, "aria-modal"), Some("true"));
            assert_eq!(attr(tag, "aria-labelledby"), Some(TITLE_ID));
            assert!(html.contains(">Visto por 11 personas<"), "{html}");
            assert!(html.contains(">Hola a todos.<"), "its first line: {html}");
            assert!(html.contains("Buscando personas…"), "{html}");

            let answer = page(1..=10, 12, 12, Some(10));
            let awaited = ui.readers.answered(&first, Ok(answer));
            assert_eq!(focused(awaited, None).as_deref(), Some(TITLE_ID));
            let html = dialog(ui);
            assert!(html.contains(">Visto por 12 personas<"), "{html}");
            assert_eq!(html.matches("<li").count(), 10, "{html}");
            assert!(html.contains(">Persona 1<"), "{html}");
            assert!(html.contains(">Chofer de reparto · Reparto<"), "{html}");
            assert!(html.contains(">10 de 12<"), "{html}");
            assert!(html.contains(">Cargar más</button>"), "{html}");

            let more = ui.readers.more().expect("it asks");
            assert_eq!(more.after, Some(10));
            assert_eq!(ui.readers.more(), None, "once");
            assert!(dialog(ui).contains(">Cargando…</button>"));
            let answer = page(10..=12, 12, 12, None);
            let awaited = ui.readers.answered(&more, Ok(answer));
            let first_new = reader_id(Uuid::from_u128(11));
            assert_eq!(focused(awaited, None), Some(first_new));
            let html = dialog(ui);
            assert_eq!(html.matches("<li").count(), 12, "{html}");
            assert!(html.contains(">12 de 12<"), "{html}");
            assert!(!html.contains("Cargar más"), "{html}");
            assert_eq!(ui.readers.more(), None);
        });
    }

    /// Nobody viewed it: it says so, and there is nothing to search.
    #[test]
    fn when_nobody_viewed_it_there_is_nothing_to_search() {
        on_page(|ui| {
            let ask = ui.readers.open(post("news", true, 0).into(), 0).unwrap();
            ui.readers.answered(&ask, Ok(page([], 0, 0, None)));
            let html = dialog(ui);
            assert!(html.contains(">Visto por 0 personas<"), "{html}");
            assert!(html.contains(">Horarios de enero<"), "its title: {html}");
            assert!(html.contains(">Todavía nadie la vio<"), "{html}");
            let help = "Acá van a aparecer las personas a medida que la vean.";
            assert!(html.contains(help), "{html}");
            assert!(!html.contains("<input"), "{html}");
            assert!(!html.contains(" de 0"), "{html}");
        });
    }

    /// A search that finds nobody says among how many, and can be taken away.
    #[test]
    fn a_search_that_finds_nobody_says_among_how_many() {
        for (everyone, title, among) in [
            (
                43,
                ">Visto por 43 personas<",
                "entre las 43 personas que la vieron.",
            ),
            (
                1,
                ">Visto por 1 persona<",
                "entre la única persona que la vio.",
            ),
        ] {
            on_page(|ui| {
                let ask = ui.readers.open(post("post", true, 1).into(), 1).unwrap();
                ui.readers
                    .answered(&ask, Ok(page([1], everyone, everyone, None)));
                ui.readers.search.set(" Ramiro Paz ".into());
                let ask = ui.readers.first().expect("it asks");
                assert_eq!((ask.search.as_str(), ask.after), ("Ramiro Paz", None));
                // Those of before stay until it answers.
                assert!(dialog(ui).contains(">Persona 1<"), "{}", dialog(ui));
                assert_eq!(ui.readers.more(), None, "while it searches");
                let awaited = ui.readers.answered(&ask, Ok(page([], 0, everyone, None)));
                assert_eq!(focused(awaited, Some(SEARCH_ID)), None, "typing");
                let html = dialog(ui);
                assert!(html.contains(title), "{html}");
                assert!(html.contains(">Nadie con ese nombre la vio<"), "{html}");
                let said = format!("Buscaste «Ramiro Paz» {among}");
                assert!(html.contains(&said), "{html}");
                assert!(html.contains("Borrar la búsqueda</button>"), "{html}");
                assert_eq!(open_tags(&html, "<input").len(), 1, "{html}");
            });
        }
    }

    /// What cannot be read says why, with «Reintentar», which gives the focus
    /// to what takes its place; a page that fails keeps the names.
    #[test]
    fn what_cannot_be_read_is_asked_again() {
        let unreached = || Err(ServerFnError::Request("TypeError: Failed to fetch".into()));
        let said = |ui: FeedUi| {
            let html = dialog(ui);
            assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
            assert!(html.contains(">No pudimos conectarnos. "), "{html}");
            assert!(!html.contains("fetch"), "{html}");
            let button = open_tags(&html, RETRY_ID)[0];
            assert!(button.starts_with("<button"), "{button}");
            html
        };
        on_page(|ui| {
            let ask = ui.readers.open(post("post", true, 12).into(), 12).unwrap();
            ui.readers.answered(&ask, unreached());
            assert!(!said(ui).contains("<li"));
            let again = ui.readers.first().expect("it asks");
            let awaited = ui.readers.answered(&again, unreached());
            assert_eq!(focused(awaited, Some(RETRY_ID)), None, "it stays");
            let again = ui.readers.first().expect("it asks");
            let answer = page(1..=10, 12, 12, Some(10));
            let awaited = ui.readers.answered(&again, Ok(answer));
            assert_eq!(focused(awaited, Some(RETRY_ID)).as_deref(), Some(TITLE_ID));

            let more = ui.readers.more().expect("it asks");
            let awaited = ui.readers.answered(&more, unreached());
            assert_eq!(focused(awaited, None).as_deref(), Some(RETRY_ID));
            let html = said(ui);
            assert_eq!(html.matches("<li").count(), 10, "{html}");
            assert!(!html.contains("Cargar más"), "{html}");
            let more = ui.readers.more().expect("it asks");
            assert_eq!(more.after, Some(10));
            let awaited = ui.readers.answered(&more, Ok(page([11, 12], 12, 12, None)));
            let first_new = reader_id(Uuid::from_u128(11));
            assert_eq!(focused(awaited, Some(RETRY_ID)), Some(first_new));
            assert!(!dialog(ui).contains("alert"), "{}", dialog(ui));
        });
    }

    /// While it is asked again, «Reintentar» says so and does nothing more,
    /// without losing the focus: of the first names as of a search.
    #[test]
    fn asked_again_it_waits_for_the_answer() {
        let unreached = || Err(ServerFnError::Request("TypeError: Failed to fetch".into()));
        for loaded in [false, true] {
            on_page(|ui| {
                let ask = ui.readers.open(post("post", true, 12).into(), 12).unwrap();
                if loaded {
                    let answer = page(1..=10, 12, 12, Some(10));
                    ui.readers.answered(&ask, Ok(answer));
                }
                let ask = ui.readers.first().unwrap();
                ui.readers.answered(&ask, unreached());
                for _ in 0..2 {
                    let button = open_tags(&dialog(ui), RETRY_ID)[0].to_owned();
                    assert_eq!(attr(&button, "aria-disabled"), None, "{button}");
                    let again = ui.readers.retry().expect("it asks");
                    assert_eq!(ui.readers.retry(), None, "once");
                    let html = dialog(ui);
                    let button = open_tags(&html, RETRY_ID)[0];
                    assert_eq!(attr(button, "aria-disabled"), Some("true"), "{html}");
                    assert!(!button.contains(" disabled"), "it keeps the focus");
                    assert!(html.contains("Cargando…</button>"), "{html}");
                    assert!(!html.contains("Reintentar"), "{html}");
                    ui.readers.answered(&again, unreached());
                }
                assert!(dialog(ui).contains("Reintentar</button>"), "{}", dialog(ui));
            });
        }
    }

    /// A search that fails keeps the names of before, which are not what was
    /// asked for: there are no more of them to bring; read, its own take
    /// their place.
    #[test]
    fn a_search_that_fails_keeps_the_names_of_before() {
        on_page(|ui| {
            let ask = ui.readers.open(post("post", true, 12).into(), 12).unwrap();
            let first = || page(1..=10, 12, 12, Some(10));
            ui.readers.answered(&ask, Ok(first()));
            ui.readers.search.set("ana".into());
            let ask = ui.readers.first().expect("it asks");
            let failed = Err(ServerFnError::Request("TypeError: Failed to fetch".into()));
            let awaited = ui.readers.answered(&ask, failed);
            assert_eq!(focused(awaited.clone(), Some(SEARCH_ID)), None, "typing");
            assert_eq!(focused(awaited, None).as_deref(), Some(RETRY_ID));
            let html = dialog(ui);
            assert_eq!(html.matches("<li").count(), 10, "{html}");
            assert!(html.contains(">10 de 12<"), "{html}");
            assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
            assert!(html.find("alert") < html.find("<li"), "over them: {html}");
            assert!(html.contains(">No pudimos conectarnos. "), "{html}");
            assert!(!html.contains("Cargar más"), "{html}");
            assert_eq!(ui.readers.more(), None);

            let again = ui.readers.retry().expect("it asks");
            assert_eq!(again.search, "ana");
            let awaited = ui.readers.answered(&again, Ok(page([20], 1, 12, None)));
            assert_eq!(focused(awaited, Some(RETRY_ID)).as_deref(), Some(TITLE_ID));
            let html = dialog(ui);
            assert_eq!(html.matches("<li").count(), 1, "{html}");
            assert!(!html.contains("alert"), "{html}");
            // Closed with one that failed, it opens without it.
            let ask = ui.readers.first().unwrap();
            ui.readers.answered(&ask, Err(ServerFnError::new("No.")));
            ui.readers.close();
            let ask = ui.readers.open(post("post", true, 12).into(), 12).unwrap();
            ui.readers.answered(&ask, Ok(first()));
            assert!(!dialog(ui).contains("alert"), "{}", dialog(ui));
        });
    }

    /// An answer that nobody waits for is nothing: to a search typed over
    /// since, to one that was closed, or to that of another publication.
    #[test]
    fn an_answer_to_another_question_is_nothing() {
        on_page(|ui| {
            let readers = ui.readers;
            let old = readers.open(post("post", true, 3).into(), 3).unwrap();
            readers.search.set("ana".into());
            let last = readers.first().unwrap();
            readers.answered(&last, Ok(page([2], 1, 3, None)));
            assert_eq!(readers.answered(&old, Ok(page([1], 3, 3, None))), None);
            let html = dialog(ui);
            assert!(html.contains(">Persona 2<"), "{html}");
            assert!(!html.contains(">Persona 1<"), "{html}");

            assert_eq!(readers.close(), Some(Uuid::from_u128(7)));
            assert_eq!(
                readers.answered(&last, Err(ServerFnError::new(NOT_FOUND))),
                None
            );
            assert!(!dialog(ui).contains("dialog"), "{}", dialog(ui));
            // Open again, it starts again.
            readers.open(post("post", true, 3).into(), 3).unwrap();
            readers.answered(&last, Ok(page([2], 1, 3, None)));
            let html = dialog(ui);
            assert!(html.contains("Buscando personas…"), "{html}");
            assert!(!html.contains("ana"), "{html}");
        });
    }

    /// Deleted meanwhile, it closes, its card leaves with the feed read again
    /// and it is said.
    #[test]
    fn of_a_publication_that_is_gone_it_closes_and_says_so() {
        on_page(|ui| {
            let ask = ui.readers.open(post("post", true, 3).into(), 3).unwrap();
            let gone = Err(ServerFnError::new(NOT_FOUND));
            assert_eq!(ui.readers.answered(&ask, gone), None);
            assert!(!dialog(ui).contains("dialog"), "{}", dialog(ui));
            assert_eq!(ui.deleting.refresh.get_untracked(), 1, "read again");
            let said = html(view! { <DeleteDialog ui=ui.deleting/> });
            let gone = "La publicación ya había sido eliminada.";
            assert!(said.contains(gone), "{said}");
        });
    }

    /// What a legajo does not have, and that it is not active any more.
    #[test]
    fn each_person_says_what_their_legajo_has() {
        on_page(|ui| {
            let ask = ui.readers.open(post("post", true, 2).into(), 2).unwrap();
            let mut two = page([1, 2], 2, 2, None);
            two.rows[1].position = String::new();
            two.rows[1].area = None;
            two.rows[1].active = false;
            ui.readers.answered(&ask, Ok(two));
            let html = dialog(ui);
            assert!(html.contains(">Sin puesto · Sin área<"), "{html}");
            assert_eq!(html.matches("Desactivado").count(), 1, "{html}");
            assert!(
                html.find("Desactivado") > html.find(">Persona 2<"),
                "{html}"
            );
        });
    }

    /// On a phone it is the whole screen, and what is pressed is as big as a
    /// finger.
    #[test]
    fn on_a_phone_it_is_the_whole_screen() {
        on_page(|ui| {
            let ask = ui.readers.open(post("post", true, 12).into(), 12).unwrap();
            ui.readers
                .answered(&ask, Ok(page(1..=10, 12, 12, Some(10))));
            let html = dialog(ui);
            let panel = open_tags(&html, r#"role="dialog""#)[0];
            for class in ["w-full", "h-full", "sm:h-auto"] {
                assert!(has_class(panel, class), "{panel}");
            }
            assert!(has_class(
                open_tags(&html, r#""Cerrar""#)[0],
                "max-sm:size-11"
            ));
            let list = open_tags(&html, LIST_ID)[0];
            assert!(list.contains("_button]:h-11"), "{list}");
            assert!(has_class(list, "overflow-y-auto"), "{list}");
        });
    }

    /// What takes the focus after an answer, when `held` has it.
    fn focused(awaited: Option<Awaited>, held: Option<&str>) -> Option<String> {
        let held = held.map(|id| Held {
            id: Some(id.to_owned()),
            within: vec![DIALOG_ID.to_owned()],
            selected: None,
        });
        match next(awaited, held) {
            Some(Focus::Goes(id)) => Some(id),
            _ => None,
        }
    }

    /// The number is there for everybody, in the row of the reactions: a
    /// button for whoever may ask who, and text, which takes no focus, for
    /// the rest; on the wall and in the news, whether one reacts or not.
    #[test]
    fn the_number_is_a_button_only_for_whoever_may_ask_who() {
        for (kind, reacts) in [
            ("post", true),
            ("post", false),
            ("news", true),
            ("news", false),
        ] {
            for (readers, views) in [(true, 0), (true, 1), (true, 43), (false, 0), (false, 43)] {
                on_page(|mut ui| {
                    ui.reacts = reacts;
                    let post = post(kind, readers, views);
                    let html = html(view! { <PostCard post ui/> });
                    let text = format!(">Visto por {views}<");
                    let at = html.find(&text).expect("the number");
                    assert_eq!(html.matches("Visto por ").count(), 1 + usize::from(readers));
                    assert!(
                        at < html.find("0 comentarios").expect("the count"),
                        "{html}"
                    );
                    let row = &html[..at];
                    let row = &row[row
                        .rfind("ml-auto inline-flex min-h-8")
                        .expect("at the end")..];
                    assert!(row.contains("max-sm:min-h-11"), "{html}");
                    let buttons = open_tags(&html, "-visto-por\"");
                    assert_eq!(buttons.len(), usize::from(readers), "{html}");
                    for button in buttons {
                        assert!(button.starts_with("<button"), "{button}");
                        assert_eq!(attr(button, "aria-haspopup"), Some("dialog"));
                        let label = format!("Visto por {views}. Ver quiénes");
                        assert_eq!(attr(button, "aria-label"), Some(label.as_str()));
                    }
                });
            }
        }
    }
}

//! The feed of the Muro and of Noticias in pages (T6 of
//! `odd/tasks/muro-interaccion.md`; after the end of the feed of
//! `design/muro-interaccion/02-reacciones-y-respuestas.html`): what is on
//! screen, «Cargar más» and what follows a change.
//!
//! The page brings the first one, with every pinned publication
//! ([`crate::comms::FeedPage`]), and «Cargar más» the next ones
//! ([`Paging`]). After a change (published, deleted, edited, pinned,
//! commented, reacted, voted) the feed is read again, in one request, from the top
//! down to where it was loaded ([`crate::comms::feed_again`]): what changed
//! is as the server says, nothing is there twice, no page loaded is lost and
//! «Cargar más» goes on from there. Only the cards of what changed are built
//! again ([`Pages::key`]). Loaded further than the server brings at once, it
//! is the first page again. One that was unpinned goes back to its place,
//! which may be below: then it leaves the screen until its page is loaded. When it cannot be read again, what is on screen stays, with what
//! was saved of it ([`super::edit`], [`super::reactions`],
//! [`super::comment`], [`super::poll`]), and [`FeedStale`] says why. The reader stays where
//! they were ([`super::focus`]).

use std::collections::HashMap;
use std::future::Future;

use leptos::prelude::*;
use uuid::Uuid;

use super::comment::CommentUi;
use super::delete::DeleteUi;
use super::edit::EditUi;
use super::focus::{first_in_sight, focus_still, give, held, next, Awaited, Focus, Held};
use super::poll::PollUi;
use super::reactions::ReactUi;
use super::refusal::{refused, why};
use super::target::card_id;
use crate::comms::{feed_again, news_feed, wall_feed, FeedPage, Opened, PostView};
use crate::people::PAGE_SIZE;
use crate::ui::{
    Button, ButtonSize, ButtonVariant, LoadMoreFooter, Page, Paging, Skeleton, SkeletonKind,
};

impl Page for FeedPage {
    type Row = PostView;
    type Cursor = i64;

    fn row_id(row: &PostView) -> Uuid {
        row.id
    }

    fn into_parts(self) -> (Vec<PostView>, u64, Option<i64>) {
        (self.rows, self.total, self.next)
    }
}

/// The feed of a page as it was last read again, and how far down it is
/// loaded: held by the page, outside what reading the feed again rebuilds.
#[derive(Clone, Copy)]
pub(crate) struct Pages {
    /// Whether it is that of Noticias.
    news: bool,
    /// Bumped by every change: the feed is read again.
    refresh: RwSignal<i64>,
    /// The feed as it was read again when nothing was on screen: the first
    /// time, it could not be read.
    latest: RwSignal<Option<FeedPage>>,
    /// What is on screen: that of the last [`Listing`], gone with it.
    showing: RwSignal<Option<RwSignal<Paging<(), FeedPage>>>>,
    /// How many times each publication changed while it was on screen
    /// ([`Self::key`]).
    changes: StoredValue<HashMap<Uuid, u32>>,
    /// What was saved, which may not be read again.
    editing: EditUi,
    reacting: ReactUi,
    /// What is written and not sent, and what was published and may not be
    /// read again.
    commenting: CommentUi,
    /// The votes saved, which may not be read again.
    voting: PollUi,
    /// What takes the focus once the cards are built again.
    page: DeleteUi,
    /// That it could not be read again, and why, until it is.
    stale: RwSignal<Option<String>>,
    /// The lowest place loaded: [`NOT_LOADED`], [`TO_THE_END`] or where the
    /// next page starts.
    floor: RwSignal<i64>,
}

/// Nothing is loaded yet: the first page is enough.
const NOT_LOADED: i64 = i64::MAX;
/// There is nothing below what is loaded.
const TO_THE_END: i64 = i64::MIN;

/// Id of the «Reintentar» of a page that could not be read.
const RETRY_ID: &str = "publicaciones-reintentar";
/// Id of that of the feed that could not be read again.
const AGAIN_ID: &str = "publicaciones-actualizar";

/// What is on screen of one reading of the feed, and what «Cargar más» adds.
#[derive(Clone, Copy)]
pub(crate) struct Listing {
    pages: Pages,
    paging: RwSignal<Paging<(), FeedPage>>,
}

impl Pages {
    /// Nothing loaded, of Noticias or of the Muro, where `page` deletes and
    /// the others edit, react, comment and vote; each time `page` asks for it
    /// ([`DeleteUi::reload`]), it is read again.
    pub fn new(
        news: bool,
        page: DeleteUi,
        editing: EditUi,
        reacting: ReactUi,
        commenting: CommentUi,
        voting: PollUi,
    ) -> Self {
        let refresh = page.refresh;
        let pages = Self {
            news,
            refresh,
            latest: RwSignal::new(None),
            showing: RwSignal::new(None),
            changes: StoredValue::new(HashMap::new()),
            editing,
            reacting,
            commenting,
            voting,
            page,
            stale: RwSignal::new(None),
            floor: RwSignal::new(NOT_LOADED),
        };
        Effect::new(move |before: Option<()>| {
            let asked = refresh.get();
            if before.is_some() {
                pages.read_again(asked);
            }
        });
        pages
    }

    /// Reads the first page, for the page to come with it.
    pub async fn first(self) -> Result<FeedPage, ServerFnError> {
        self.ask(None).await
    }

    /// The feed to show instead of the first page, when that one could not be
    /// read. Once there is one on screen, it changes in its place.
    pub fn latest(self) -> Option<FeedPage> {
        self.latest.get()
    }

    /// «Reintentar», once it could not be read again: the notice leaves with
    /// its button, so the focus goes to what was acted on, or else to the
    /// card of `seen`.
    fn retry(self, seen: Option<Uuid>) {
        self.page.awaits_again(seen, AGAIN_ID);
        self.refresh.update(|n| *n += 1);
    }

    /// Reads the feed again, down to where it is loaded, for the change
    /// number `asked`.
    fn read_again(self, asked: i64) {
        leptos::task::spawn_local(async move {
            let answer = read_down(
                // The page may be gone meanwhile.
                move || self.floor.try_get_untracked().unwrap_or(NOT_LOADED),
                move |down_to| {
                    read_opened(
                        move || self.commenting.threads.opened(),
                        move |opened| feed_again(self.news, down_to, opened),
                    )
                },
            )
            .await;
            let focus = self.taken(asked, answer, held());
            // Once the cards that changed are on the page, and before
            // anything else is typed.
            leptos::task::tick().await;
            give(focus);
        });
    }

    /// Takes the feed read again ([`Self::answered`]) while `held` had the
    /// focus: who has it since.
    fn taken(
        self,
        asked: i64,
        answer: Result<FeedPage, ServerFnError>,
        held: Option<Held>,
    ) -> Option<Focus> {
        if self.refresh.try_get_untracked() != Some(asked) {
            return None;
        }
        let before = self.cards();
        self.answered(asked, answer);
        self.page.settled(&before, &self.cards(), held)
    }

    /// Takes the feed read again for the change number `asked`; nothing when
    /// there was another one since, whose answer is on its way, or the page
    /// left. A failure changes nothing of what is on screen, but what was
    /// saved: it says so.
    pub(super) fn answered(self, asked: i64, answer: Result<FeedPage, ServerFnError>) {
        if self.refresh.try_get_untracked() != Some(asked) {
            return;
        }
        match answer {
            Ok(feed) => {
                self.stale.set(None);
                self.editing.read();
                self.reacting.read();
                self.voting.read();
                self.commenting.read(&feed, &self.page.take_gone());
                self.put(feed);
            }
            Err(err) => {
                self.page.awaits_no_more(AGAIN_ID);
                let what = self.what();
                self.stale.set(Some(match refused(&err) {
                    Some(why) => format!("No pudimos actualizar {what}. {why}"),
                    None => format!("No pudimos actualizar {what}."),
                }));
                let (edited, reacted) = (self.editing.take_unread(), self.reacting.take_unread());
                let commented = self.commenting.take_unread();
                let voted = self.voting.take_unread();
                if edited.is_empty()
                    && reacted.is_empty()
                    && commented.is_empty()
                    && voted.is_empty()
                {
                    return;
                }
                if let Some(mut feed) = self.on_screen() {
                    for item in edited {
                        item.write_in(&mut feed.rows);
                    }
                    for one in reacted {
                        one.write_in(&mut feed.rows);
                    }
                    for one in commented {
                        one.write_in(&mut feed.rows);
                    }
                    for one in voted {
                        one.write_in(&mut feed.rows);
                    }
                    self.put(feed);
                }
            }
        }
    }

    /// Puts `feed` on screen, in the place of what is there, and closes the
    /// editor of what was saved, which it says already.
    fn put(self, feed: FeedPage) {
        let there = |paging: &RwSignal<_>| paging.try_with_untracked(|_| ()).is_some();
        let Some(paging) = self.showing.get_untracked().filter(there) else {
            self.latest.set(Some(feed));
            return;
        };
        let before = self.on_screen().map_or_else(Vec::new, |page| page.rows);
        let same = |post: &PostView| {
            let now = feed.rows.iter().find(|row| row.id == post.id);
            now.is_some_and(|now| same_card(post, now))
        };
        for post in before.iter().filter(|post| !same(post)) {
            self.changes
                .update_value(|all| *all.entry(post.id).or_default() += 1);
            self.commenting.threads.leave(post);
        }
        self.reached(feed.next);
        paging.set(Paging::new((), feed));
        self.editing.settled();
    }

    /// What tells the card of `post` from the others, and from that of what
    /// it said before ([`same_card`]): the same one is left as it is, with
    /// what is open or being written in it.
    pub fn key(self, post: Uuid) -> (Uuid, u32) {
        let changes = |all: &HashMap<_, _>| all.get(&post).copied();
        (post, self.changes.with_value(changes).unwrap_or_default())
    }

    /// How many viewed `post`, as the feed on screen says it now: it changes
    /// without its card being built again ([`Self::key`]). None when it is
    /// not there.
    pub fn views(self, post: Uuid) -> Option<i64> {
        let paging = self.showing.get()?;
        let views = |paging: &Paging<(), FeedPage>| {
            let row = paging.rows().iter().find(|row| row.id == post);
            row.map(|row| row.views)
        };
        paging.try_with(views).flatten()
    }

    /// What it is a feed of.
    fn what(self) -> &'static str {
        if self.news {
            "las noticias"
        } else {
            "las publicaciones"
        }
    }

    /// Those of `rows` whose cards show, in order: the Muro may hide every
    /// pinned one but the first.
    fn shown(self, rows: &[PostView]) -> Vec<Uuid> {
        let every_pinned = self.news || self.editing.show_all_pinned.get_untracked();
        let shows = |(at, post): &(usize, &PostView)| every_pinned || *at == 0 || !post.pinned;
        let cards = rows.iter().enumerate().filter(shows);
        cards.map(|(_, post)| post.id).collect()
    }

    /// Those whose cards show on screen.
    fn cards(self) -> Vec<Uuid> {
        let page = self.on_screen();
        page.map_or_else(Vec::new, |page| self.shown(&page.rows))
    }

    /// Everything on screen, as one page.
    pub(super) fn on_screen(self) -> Option<FeedPage> {
        let paging = self.showing.get_untracked()?;
        let floor = self.floor.get_untracked();
        let mut page = paging.try_with_untracked(|paging| FeedPage {
            rows: paging.rows().to_vec(),
            total: paging.total(),
            next: (floor != TO_THE_END).then_some(floor),
        })?;
        self.commenting.threads.write_in(&mut page.rows);
        Some(page)
    }

    /// Asks for the page after `after`.
    async fn ask(self, after: Option<i64>) -> Result<FeedPage, ServerFnError> {
        if self.news {
            news_feed(after).await
        } else {
            wall_feed(after).await
        }
    }

    /// Shows `feed`, just read.
    pub fn show(self, feed: FeedPage) -> Listing {
        self.reached(feed.next);
        let paging = RwSignal::new(Paging::new((), feed));
        self.showing.set(Some(paging));
        Listing {
            pages: self,
            paging,
        }
    }

    /// What is on screen goes down to where `next` starts.
    fn reached(self, next: Option<i64>) {
        self.floor.set(next.unwrap_or(TO_THE_END));
    }
}

/// Whether the card built with `before` says what `now` does: how many viewed
/// it changes in it ([`Pages::views`]), and that its reader did is not said.
fn same_card(before: &PostView, now: &PostView) -> bool {
    let viewed = PostView {
        views: now.views,
        unseen: now.unseen,
        ..before.clone()
    };
    viewed == *now
}

/// The feed `read` brings down to `floor`: once more when another page was
/// loaded meanwhile, which would be lost.
async fn read_down<F>(
    floor: impl Fn() -> i64,
    read: impl Fn(i64) -> F,
) -> Result<FeedPage, ServerFnError>
where
    F: Future<Output = Result<FeedPage, ServerFnError>>,
{
    loop {
        let down_to = floor();
        let feed = read(down_to).await?;
        if floor() >= down_to {
            return Ok(feed);
        }
    }
}

/// The feed `read` brings with each thread down to where `opened` says;
/// once more when more of one came meanwhile, which would be lost. Nothing is
/// open once the page left.
async fn read_opened<F>(
    opened: impl Fn() -> Option<Vec<Opened>>,
    read: impl Fn(Vec<Opened>) -> F,
) -> Result<FeedPage, ServerFnError>
where
    F: Future<Output = Result<FeedPage, ServerFnError>>,
{
    loop {
        let before = opened();
        let feed = read(before.clone().unwrap_or_default()).await?;
        let now = opened();
        if now.is_none() || now == before {
            return Ok(feed);
        }
    }
}

impl Listing {
    /// The publications on screen: the pinned ones and then the rest.
    pub fn rows(self) -> Vec<PostView> {
        self.paging.with(|paging| paging.rows().to_vec())
    }

    /// Whether there is any of those `which` says.
    pub fn any(self, which: impl Fn(&PostView) -> bool) -> bool {
        self.paging.with(|paging| paging.rows().iter().any(which))
    }

    /// «Cargar más», or «Reintentar».
    fn load_more(self) {
        let Some(after) = self.paging.try_update(Paging::ask).flatten() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let answer = self.pages.ask(Some(after)).await;
            let held = held();
            let id = self.answered(after, answer.map_err(|err| why(&err)));
            let awaited = id.map(|id| Awaited { id, from: None });
            // Once it is on the page.
            leptos::task::tick().await;
            if let Some(Focus::Goes(id)) = next(awaited, held) {
                focus_still(&id);
            }
        });
    }

    /// Takes the answer to the page after `after`; nothing when that is not
    /// the one on its way, since the feed was read again meanwhile, or when
    /// the page left. The id of what takes the focus, which the button that
    /// was pressed lost: it was disabled, and it may leave.
    fn answered(self, after: i64, answer: Result<FeedPage, String>) -> Option<String> {
        let next = answer.as_ref().ok().map(|page| page.next);
        let before = |paging: &Paging<_, _>| (paging.loading(), paging.rows().len());
        let (waiting, shown) = self.paging.try_with_untracked(before)?;
        if !waiting {
            return None;
        }
        // One to another page leaves that one on its way.
        let taken = self.paging.try_update(|paging| {
            paging.answered(&after, &(), answer);
            !paging.loading()
        })?;
        if !taken {
            return None;
        }
        let Some(next) = next else {
            // «Reintentar» takes the place of «Cargar más», or stays.
            return Some(RETRY_ID.to_owned());
        };
        self.pages.reached(next);
        // The first card it brought, where the button was; or the last one.
        self.paging.with_untracked(|paging| {
            let rows = paging.rows();
            let card = rows.get(shown).or(rows.last());
            card.map(|post| card_id(post.id))
        })
    }
}

/// Why the feed could not be read again, over what is on screen and in
/// sight wherever it was scrolled to, and «Reintentar»; nothing otherwise.
#[component]
pub(crate) fn FeedStale(pages: Pages) -> impl IntoView {
    move || {
        pages.stale.get().map(|message| {
            view! {
                <Refused
                    message
                    retry=move |()| pages.retry(first_in_sight(&pages.cards()))
                    class="sticky top-22 z-20"
                    id=AGAIN_ID
                />
            }
        })
    }
}

/// Something that could not be read, why, and «Reintentar».
#[component]
fn Refused(
    message: String,
    #[prop(into)] retry: Callback<()>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional)] class: &'static str,
    /// Id of «Reintentar».
    #[prop(optional)]
    id: Option<&'static str>,
) -> impl IntoView {
    view! {
        <div
            role="alert"
            class=format!(
                "mt-4 flex flex-wrap items-center gap-3 rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg {class}",
            )
        >
            <span class="flex-1">{message}</span>
            <Button
                variant=ButtonVariant::Outline
                size=ButtonSize::Sm
                disabled
                class="max-sm:h-11"
                attr:id=id
                on:click=move |_| retry.run(())
            >
                "Reintentar"
            </Button>
        </div>
    }
}

/// The end of the feed: «Cargar más», the page on its way, why it could not
/// be read, or that there are no more. Nothing when it has only one page.
#[component]
pub(crate) fn FeedEnd(listing: Listing) -> impl IntoView {
    let Listing { pages, paging } = listing;
    let (loading_label, end_message) = if pages.news {
        ("Cargando más noticias…", "No hay más noticias.")
    } else {
        ("Cargando más publicaciones…", "No hay más publicaciones.")
    };
    let more = Signal::derive(move || paging.with(Paging::has_more));
    let loading = Signal::derive(move || paging.with(Paging::loading));
    let shown = Signal::derive(move || paging.with(|paging| paging.rows().len()));
    let total = Signal::derive(move || paging.with(|paging| paging.total() as usize));
    let failed = Memo::new(move |_| paging.with(|paging| paging.failed().map(str::to_owned)));
    let paged = Memo::new(move |_| {
        paging.with(|paging| {
            let rest = paging.rows().iter().filter(|post| !post.pinned).count();
            paging.has_more() || rest > PAGE_SIZE as usize
        })
    });
    let end = move || match failed.get() {
        Some(message) => view! {
            <Refused
                message
                retry=move |()| listing.load_more()
                disabled=loading
                id=RETRY_ID
            />
        }
        .into_any(),
        None => view! {
            <LoadMoreFooter
                shown
                total
                more
                on_load_more=move |()| listing.load_more()
                loading
                end_message
                brief=true
            />
        }
        .into_any(),
    };
    view! {
        {move || loading.get().then(|| view! {
            <Skeleton kind=SkeletonKind::Card label=loading_label class="mt-4"/>
        })}
        {move || paged.get().then_some(end)}
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{Reaction, ReactionCount, Thread};
    use crate::muro::FeedUi;
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    /// The publication `n`: its id and its place.
    fn post(n: i64, pinned: bool) -> PostView {
        PostView {
            id: Uuid::from_u128(n as u128),
            kind: "post".into(),
            title: None,
            body: "Hola".into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: AudienceLabel::Everyone,
            own: false,
            editable: false,
            pinned,
            created_label: "hoy".into(),
            edited: false,
            reactions: Vec::new(),
            my_reaction: None,
            comment_count: 0,
            views: 0,
            readers: false,
            unseen: false,
            poll: None,
            comments: Thread::default(),
        }
    }

    /// A page with the publications `rows`, of `total`.
    fn page(rows: impl IntoIterator<Item = i64>, total: u64, next: Option<i64>) -> FeedPage {
        FeedPage {
            rows: rows.into_iter().map(|n| post(n, false)).collect(),
            total,
            next,
        }
    }

    fn places(rows: &[PostView]) -> Vec<i64> {
        rows.iter().map(|row| row.id.as_u128() as i64).collect()
    }

    /// However far down it is loaded, it is read again with one request;
    /// with another one when a page was loaded meanwhile. A failure ends it.
    #[tokio::test]
    async fn read_again_it_asks_once_down_to_where_it_is_loaded() {
        use std::cell::{Cell, RefCell};
        // Where it is loaded down to, before and after each request.
        for (floors, expected) in [
            (vec![4, 4], vec![4]),
            (vec![NOT_LOADED, NOT_LOADED], vec![NOT_LOADED]),
            (vec![4, 2, 2], vec![4, 2]),
            (vec![4, TO_THE_END, TO_THE_END], vec![4, TO_THE_END]),
            // The page left.
            (vec![4, NOT_LOADED], vec![4]),
        ] {
            let (done, asked) = (Cell::new(0), RefCell::new(Vec::new()));
            let read = |down_to: i64| {
                asked.borrow_mut().push(down_to);
                done.set(done.get() + 1);
                async move { Ok(page([9], 1, Some(down_to))) }
            };
            let feed = read_down(|| floors[done.get()], read).await.unwrap();
            assert_eq!(*asked.borrow(), expected, "{floors:?}");
            assert_eq!(feed.next, expected.last().copied(), "{floors:?}");
        }
        let refused = |_| async { Err(ServerFnError::new("Sin conexión")) };
        let failed = read_down(|| 4, refused).await.unwrap_err();
        assert!(failed.to_string().contains("Sin conexión"), "{failed}");
    }

    /// It asks for each thread down to where it is open; once more when more
    /// of one came meanwhile.
    #[tokio::test]
    async fn read_again_it_asks_for_what_is_open() {
        use std::cell::{Cell, RefCell};
        let down_to = |through: i64| {
            Some(vec![Opened {
                thread: Uuid::from_u128(7),
                through,
            }])
        };
        let none = || Some(Vec::new());
        // What is open, before and after each request.
        for (states, expected) in [
            (vec![none(), none()], vec![none()]),
            (vec![down_to(5), down_to(5)], vec![down_to(5)]),
            (
                vec![none(), down_to(5), down_to(5)],
                vec![none(), down_to(5)],
            ),
            // The page left.
            (vec![down_to(5), None], vec![down_to(5)]),
        ] {
            let (done, asked) = (Cell::new(0), RefCell::new(Vec::new()));
            let read = |opened: Vec<Opened>| {
                asked.borrow_mut().push(Some(opened));
                done.set(done.get() + 1);
                async { Ok(page([9], 1, None)) }
            };
            let feed = read_opened(|| states[done.get()].clone(), read).await;
            assert_eq!(places(&feed.unwrap().rows), [9]);
            assert_eq!(*asked.borrow(), expected);
        }
    }

    /// When it cannot be read again, what is on screen stays, with its next
    /// page, and it is said, with a way to ask again; read again, it takes
    /// its place and nothing is said.
    #[test]
    fn what_is_on_screen_stays_when_it_cannot_be_read_again() {
        for (news, said) in [
            (
                false,
                "No pudimos actualizar las publicaciones. Sin conexión",
            ),
            (true, "No pudimos actualizar las noticias. Sin conexión"),
        ] {
            listing(news, page(21..=30, 25, Some(21)), |listing| {
                let pages = listing.pages;
                let stale = || {
                    let html = view! { <FeedStale pages/> }.to_html();
                    assert_eq!(nesting_violations(&html), Vec::<String>::new());
                    html
                };
                let refused = || Err(ServerFnError::new("Sin conexión"));
                assert!(!stale().contains("alert"), "{}", stale());
                pages.refresh.set(1);
                pages.answered(1, refused());
                let html = stale();
                assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
                assert!(html.contains(said), "{html}");
                assert!(html.contains(">Reintentar</button>"), "{html}");
                // Its cards are not built again.
                let it = post(30, false).id;
                assert_eq!(pages.key(it), (it, 0));
                assert_eq!(places(&listing.rows()), Vec::from_iter(21..=30));
                assert_eq!(pages.floor.get_untracked(), 21);
                assert!(end(listing).contains(">Cargar más</button>"));

                pages.refresh.set(2);
                pages.answered(2, Ok(page([31, 30], 26, Some(30))));
                assert!(!stale().contains("alert"), "{}", stale());
                assert_eq!(places(&listing.rows()), [31, 30]);
                // Nor does it go away with a failure that comes later.
                pages.refresh.set(3);
                pages.answered(3, refused());
                assert_eq!(places(&listing.rows()), [31, 30]);
            });
        }
    }

    /// Read again, the card of a publication that says the same is not built
    /// again: what is being written in it, or open, is left alone. One that
    /// says something else is, and so when only what was saved is known.
    #[test]
    fn a_card_that_says_the_same_is_not_built_again() {
        listing(false, page([30, 29, 28], 3, None), |listing| {
            let pages = listing.pages;
            let keys = || [30, 29, 28].map(|n| pages.key(post(n, false).id));
            let before = keys();
            // Somebody published another one, and reacted to the 29.
            let mut feed = page([31, 30, 29, 28], 4, None);
            feed.rows[2].reactions = vec![ReactionCount {
                kind: Reaction::Like,
                count: 1,
            }];
            pages.refresh.set(1);
            pages.answered(1, Ok(feed.clone()));
            let after = keys();
            assert_eq!(before.map(|key| key.0), after.map(|key| key.0));
            assert_eq!((after[0], after[2]), (before[0], before[2]));
            assert_ne!(after[1], before[1]);
            // Nothing changed.
            pages.refresh.set(2);
            pages.answered(2, Ok(feed));
            assert_eq!(keys(), after);
        });
    }

    /// Viewed since, by its reader or by others, a card is not built again:
    /// what is being written in it is left alone. Its number changes in it.
    #[test]
    fn a_card_that_was_viewed_since_is_not_built_again() {
        let mut first = page([30, 29], 2, None);
        first.rows[0].unseen = true;
        for news in [false, true] {
            listing(news, first.clone(), |listing| {
                let pages = listing.pages;
                let keys = || [30, 29].map(|n| pages.key(post(n, false).id));
                let before = keys();
                let mut feed = page([30, 29], 2, None);
                feed.rows[0].views = 1;
                feed.rows[1].views = 4;
                pages.refresh.set(1);
                pages.answered(1, Ok(feed.clone()));
                assert_eq!(keys(), before);
                let said = listing.rows().iter().map(|row| row.views).sum::<i64>();
                assert_eq!(said, 5);
                // Now asked who, it is another card.
                feed.rows[1].readers = true;
                pages.refresh.set(2);
                pages.answered(2, Ok(feed));
                assert_eq!(keys()[0], before[0]);
                assert_ne!(keys()[1], before[1]);
            });
        }
    }

    /// Of two changes, one after the other, the feed is as the last one left
    /// it, whichever answer comes last.
    #[test]
    fn an_answer_to_a_change_before_the_last_one_is_nothing() {
        listing(false, page([30], 1, None), |listing| {
            let pages = listing.pages;
            pages.refresh.set(2);
            pages.answered(2, Ok(page([32, 31, 30], 3, None)));
            pages.answered(1, Ok(page([31, 30], 2, None)));
            pages.answered(1, Err(ServerFnError::new("Sin conexión")));
            assert_eq!(places(&listing.rows()), [32, 31, 30]);
            assert!(pages.stale.with_untracked(Option::is_none));
        });
    }

    /// Runs `test` with what is on screen after `first`.
    fn listing(news: bool, first: FeedPage, test: impl FnOnce(Listing)) {
        Owner::new().with(|| {
            let ui = FeedUi::new(news, RwSignal::new(0));
            test(ui.pages.show(first));
        });
    }

    /// Without a connection, the notice is a sentence in Spanish and nothing
    /// else.
    #[test]
    fn without_a_connection_the_notice_says_only_that() {
        for (news, said) in [
            (false, ">No pudimos actualizar las publicaciones.<"),
            (true, ">No pudimos actualizar las noticias.<"),
        ] {
            listing(news, page([30], 1, None), |listing| {
                let pages = listing.pages;
                pages.refresh.set(1);
                let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
                pages.answered(1, Err(unreached));
                let html = view! { <FeedStale pages/> }.to_html();
                assert!(html.contains(said), "{html}");
                assert!(!html.contains("fetch"), "{html}");
            });
        }
    }

    /// Deleted in the third page, the card below it takes the focus, not the
    /// title: the reader stays where they were. Of the last one, the card
    /// above; and on the wall never one of the pinned that are hidden.
    #[test]
    fn what_is_deleted_gives_the_focus_to_the_card_next_to_it() {
        let all: Vec<i64> = (1..=30).rev().collect();
        for (deleted, next) in [(5, 4), (1, 2)] {
            listing(false, page(all.clone(), 30, None), |listing| {
                let pages = listing.pages;
                pages.page.gone(&post(deleted, false).into(), false);
                let left = all.iter().copied().filter(|n| *n != deleted);
                let focus = pages.taken(1, Ok(page(left, 29, None)), None);
                let next = card_id(post(next, false).id);
                assert_eq!(focus, Some(Focus::Goes(next)), "{deleted}");
            });
        }
        for (news, open, next) in [(false, false, 13), (false, true, 11), (true, false, 11)] {
            let pinned = |rows: &[i64]| FeedPage {
                rows: rows.iter().map(|n| post(*n, *n > 10)).collect(),
                total: rows.len() as u64,
                next: None,
            };
            listing(news, pinned(&[13, 12, 11, 7]), |listing| {
                let pages = listing.pages;
                pages.editing.show_all_pinned.set(open);
                pages.page.gone(&post(7, false).into(), false);
                let focus = pages.taken(1, Ok(pinned(&[13, 12, 11])), None);
                let next = card_id(post(next, true).id);
                assert_eq!(focus, Some(Focus::Goes(next)), "{news} {open}");
            });
        }
    }

    /// Reacting on a card while a comment is written on another one: once the
    /// feed is read again, or cannot be, the field keeps the focus with its
    /// caret; and an answer that is not the last one moves nothing.
    #[test]
    fn what_is_being_written_keeps_the_focus_when_the_feed_is_read_again() {
        listing(false, page([31, 30], 2, None), |listing| {
            let pages = listing.pages;
            let (written, reacted) = (post(31, false).id, post(30, false).id);
            let field = Held {
                id: Some("campo".into()),
                within: vec![card_id(written)],
                selected: Some((3, 3)),
            };
            let stays = || Some(Focus::Stays(field.clone()));
            for (asked, read) in [(1, true), (2, false)] {
                pages.page.awaits_in(reacted, "reaccionar".into(), None);
                pages.refresh.set(asked);
                let answer = || match read {
                    true => Ok(page([31, 30], 2, None)),
                    false => Err(ServerFnError::new("Sin conexión")),
                };
                let before = pages.taken(asked - 1, answer(), Some(field.clone()));
                assert_eq!(before, None);
                let focus = pages.taken(asked, answer(), Some(field.clone()));
                assert_eq!(focus, stays(), "{read}");
                // What the action gave it to does not take it later either.
                pages.refresh.set(asked + 1);
                assert_eq!(pages.taken(asked + 1, answer(), None), None);
            }
            // Of a page that left, nothing.
            pages.refresh.dispose();
            assert_eq!(pages.taken(3, Err(ServerFnError::new("No")), None), None);
        });
    }

    /// The feed read again while «Cargar más» was on its way: its answer is
    /// nothing, and it can be asked for again.
    #[test]
    fn a_page_on_its_way_when_the_feed_is_read_again_is_nothing() {
        listing(false, page(21..=30, 25, Some(21)), |listing| {
            assert_eq!(asks(listing), Some(21));
            listing.pages.refresh.set(1);
            listing.pages.answered(1, Ok(page(21..=31, 26, Some(21))));
            let late = listing.answered(21, Ok(page([20, 19], 26, None)));
            assert_eq!(late, None);
            assert_eq!(places(&listing.rows()), Vec::from_iter(21..=31));
            assert_eq!(listing.pages.floor.get_untracked(), 21);
            assert_eq!(asks(listing), Some(21));
        });
    }

    /// «Cargar más», the feed read again down to somewhere else and «Cargar
    /// más» once more: the late answer to the first one is nothing, whether it
    /// brings a page or fails, and the second one is still on its way.
    #[test]
    fn an_answer_to_a_page_that_is_not_the_one_on_its_way_is_nothing() {
        for fails in [false, true] {
            listing(false, page(21..=30, 25, Some(21)), |listing| {
                let pages = listing.pages;
                assert_eq!(asks(listing), Some(21));
                pages.refresh.set(1);
                pages.answered(1, Ok(page(23..=31, 26, Some(23))));
                assert_eq!(asks(listing), Some(23));

                let late = if fails {
                    Err("Sin conexión".to_owned())
                } else {
                    Ok(page([20, 19], 26, Some(19)))
                };
                assert_eq!(listing.answered(21, late), None, "{fails}");
                assert_eq!(places(&listing.rows()), Vec::from_iter(23..=31));
                assert_eq!(pages.floor.get_untracked(), 23, "{fails}");
                assert!(end(listing).contains(">Cargando…</button>"));

                let focused = listing.answered(23, Ok(page([22, 21], 26, Some(21))));
                assert_eq!(focused, Some(card_id(post(22, false).id)));
                assert_eq!(pages.floor.get_untracked(), 21);
            });
        }
    }

    /// «Reintentar» after a publication could not be shown: the card in sight
    /// takes the focus of the button, which leaves.
    #[test]
    fn asked_again_the_card_in_sight_takes_the_focus() {
        listing(false, page([31, 30], 2, None), |listing| {
            let pages = listing.pages;
            pages.refresh.set(1);
            pages.answered(1, Err(ServerFnError::new("Sin conexión")));
            let seen = post(30, false).id;
            pages.retry(Some(seen));
            assert_eq!(pages.refresh.get_untracked(), 2);
            let button = Held {
                id: Some(AGAIN_ID.into()),
                within: Vec::new(),
                selected: None,
            };
            let feed = Ok(page([32, 31, 30], 3, None));
            let focus = pages.taken(2, feed, Some(button));
            assert_eq!(focus, Some(Focus::Goes(card_id(seen))));
        });
    }

    /// The end of the feed.
    fn end(listing: Listing) -> String {
        let html = view! { <FeedEnd listing/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// Presses the only button.
    fn asks(listing: Listing) -> Option<i64> {
        listing.paging.try_update(Paging::ask).flatten()
    }

    /// «Cargar más» while there is more, each page after the other; at the
    /// end, it says so.
    #[test]
    fn it_loads_page_after_page_to_the_end() {
        for (news, last) in [
            (false, "No hay más publicaciones."),
            (true, "No hay más noticias."),
        ] {
            listing(news, page(21..=30, 25, Some(21)), |listing| {
                let floor = listing.pages.floor;
                assert_eq!(floor.get_untracked(), 21);
                let html = end(listing);
                assert!(html.contains(">Cargar más</button>"), "{html}");
                assert!(!html.contains(" de 25"), "{html}");
                assert!(!html.contains("Volver arriba"), "{html}");
                assert!(!html.contains(last), "{html}");
                assert!(!html.contains("data-skeleton"), "{html}");

                // On its way: once.
                assert_eq!(asks(listing), Some(21));
                assert_eq!(asks(listing), None);
                let html = end(listing);
                assert_eq!(open_tags(&html, r#"data-skeleton="card""#).len(), 1);
                let button = open_tags(&html, "<button")[0];
                assert!(has_class(button, "cursor-not-allowed"), "{button}");
                assert!(html.contains(">Cargando…</button>"), "{html}");
                assert!(!html.contains("Cargar más"), "{html}");

                // It brings again one that is there: it was unpinned.
                let focused = listing.answered(21, Ok(page([20, 30, 19], 24, Some(19))));
                let first_new = Some(card_id(post(20, false).id));
                assert_eq!(focused, first_new, "the button lost it");
                let mut expected: Vec<i64> = (21..=30).collect();
                expected.extend([20, 19]);
                assert_eq!(places(&listing.rows()), expected);
                assert_eq!(floor.get_untracked(), 19);
                assert!(end(listing).contains(">Cargar más</button>"));
                // What a saved edit is put in, when it cannot be read again.
                let all = listing.pages.on_screen().expect("on screen");
                assert_eq!(places(&all.rows), expected);
                assert_eq!((all.total, all.next), (24, Some(19)));

                assert_eq!(asks(listing), Some(19));
                let focused = listing.answered(19, Ok(page([3], 13, None)));
                let first_new = Some(card_id(post(3, false).id));
                assert_eq!(focused, first_new, "the button leaves");
                assert_eq!(floor.get_untracked(), i64::MIN);
                let all = listing.pages.on_screen().expect("on screen");
                assert_eq!((all.rows.len(), all.next), (13, None));
                let html = end(listing);
                assert!(html.contains(last), "{html}");
                assert!(!html.contains("Cargar más"), "{html}");
                assert_eq!(asks(listing), None);
            });
        }
    }

    /// The last page may bring nothing that is not there: the last card takes
    /// the focus of the button, which leaves.
    #[test]
    fn a_last_page_with_nothing_new_gives_the_focus_to_the_last_card() {
        listing(false, page((21..=30).rev(), 25, Some(21)), |listing| {
            asks(listing);
            let focused = listing.answered(21, Ok(page([], 10, None)));
            assert_eq!(focused, Some(card_id(post(21, false).id)));
        });
    }

    /// On a phone, what asks for more is as big as a finger.
    #[test]
    fn what_asks_for_more_is_as_big_as_a_finger_on_a_phone() {
        listing(false, page(21..=30, 25, Some(21)), |listing| {
            let more = end(listing);
            asks(listing);
            listing.answered(21, Err("Sin conexión".into()));
            let again = end(listing);
            let pages = listing.pages;
            pages.refresh.set(1);
            pages.answered(1, Err(ServerFnError::new("Sin conexión")));
            let stale = view! { <FeedStale pages/> }.to_html();
            for html in [more, again, stale] {
                let buttons = open_tags(&html, "<button");
                assert_eq!(buttons.len(), 1, "{html}");
                assert!(has_class(buttons[0], "max-sm:h-11"), "{html}");
            }
        });
    }

    /// A page that fails keeps what is loaded, says why and is asked again.
    /// Its button takes the place, and the focus, of «Cargar más», and gives
    /// it to the first card it brings.
    #[test]
    fn a_page_that_fails_is_asked_again() {
        listing(false, page(21..=30, 25, Some(21)), |listing| {
            asks(listing);
            let focused = listing.answered(21, Err("Sin conexión".into()));
            let html = end(listing);
            assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
            assert!(html.contains("Sin conexión"), "{html}");
            assert!(html.contains(">Reintentar</button>"), "{html}");
            assert!(!html.contains("Cargar más"), "{html}");
            let button = open_tags(&html, "<button")[0];
            assert_eq!(focused.as_deref(), attr(button, "id"), "{button}");
            assert!(focused.is_some(), "{button}");
            assert_eq!(listing.rows().len(), 10);
            assert_eq!(listing.pages.floor.get_untracked(), 21);

            // Failed again, it is the same one, which lost it meanwhile.
            assert_eq!(asks(listing), Some(21));
            let again = listing.answered(21, Err("Sin conexión".into()));
            assert_eq!(again, focused);
            assert_eq!(asks(listing), Some(21));
            let focused = listing.answered(21, Ok(page([20, 19], 13, Some(19))));
            assert_eq!(focused, Some(card_id(post(20, false).id)));
            assert!(end(listing).contains(">Cargar más</button>"));
            assert_eq!(asks(listing), Some(19));
            listing.answered(19, Ok(page([18], 13, None)));
            assert_eq!(listing.rows().len(), 13);
            let html = end(listing);
            assert!(!html.contains("Sin conexión"), "{html}");
            assert!(html.contains("No hay más publicaciones."), "{html}");
        });
    }

    /// With only one page, or none, the feed ends without saying anything,
    /// however many are pinned.
    #[test]
    fn one_page_has_no_end_to_say() {
        let mut full = page(1..=10, 13, None);
        full.rows.splice(0..0, (11..=13).map(|n| post(n, true)));
        for first in [page([], 0, None), page([1], 1, None), full] {
            listing(false, first, |listing| {
                let html = end(listing);
                for text in ["Cargar más", "No hay más", " de ", "<button"] {
                    assert!(!html.contains(text), "{text}: {html}");
                }
            });
        }
    }
}

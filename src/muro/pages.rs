//! The feed of the Muro and of Noticias in pages (T6 of
//! `odd/tasks/muro-interaccion.md`; after the end of the feed of
//! `design/muro-interaccion/02-reacciones-y-respuestas.html`): what is on
//! screen, «Cargar más» and what follows a change.
//!
//! The page brings the first one, with every pinned publication
//! ([`crate::comms::FeedPage`]), and «Cargar más» the next ones
//! ([`Paging`]). After a change (published, deleted, edited, pinned,
//! commented, reacted) the feed is read again, in one request, from the top
//! down to where it was loaded ([`crate::comms::feed_again`]): what changed
//! is as the server says, nothing is there twice, no page loaded is lost and
//! «Cargar más» goes on from there. Loaded further than the server brings at
//! once, it is the first page again. One that was unpinned goes back to its
//! place, which may be below: then it leaves the screen until its page is
//! loaded. When it cannot be read again, what is on screen stays, with what
//! was saved of it ([`super::edit`]), and [`FeedStale`] says why.

use std::future::Future;

use leptos::prelude::*;
use uuid::Uuid;

use super::delete::{focus, DeleteUi};
use super::edit::EditUi;
use crate::attendance::clock::refusal_text;
use crate::comms::{feed_again, news_feed, wall_feed, FeedPage, PostView};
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
    /// The feed as it was last read again, or as it was on screen with what
    /// was saved since (`None`: as it was read the first time).
    latest: RwSignal<Option<FeedPage>>,
    /// What is on screen: that of the last [`Listing`], gone with it.
    showing: RwSignal<Option<RwSignal<Paging<(), FeedPage>>>>,
    /// What was saved, which may not be read again.
    editing: EditUi,
    /// Why it could not be read again, until it is.
    stale: RwSignal<Option<String>>,
    /// The lowest place loaded: [`NOT_LOADED`], [`TO_THE_END`] or where the
    /// next page starts.
    floor: RwSignal<i64>,
}

/// Nothing is loaded yet: the first page is enough.
const NOT_LOADED: i64 = i64::MAX;
/// There is nothing below what is loaded.
const TO_THE_END: i64 = i64::MIN;

/// What is on screen of one reading of the feed, and what «Cargar más» adds.
#[derive(Clone, Copy)]
pub(crate) struct Listing {
    pages: Pages,
    paging: RwSignal<Paging<(), FeedPage>>,
}

impl Pages {
    /// Nothing loaded, of Noticias or of the Muro, where `editing` edits;
    /// each time `refresh` is bumped, it is read again.
    pub fn new(news: bool, refresh: RwSignal<i64>, editing: EditUi) -> Self {
        let pages = Self {
            news,
            refresh,
            latest: RwSignal::new(None),
            showing: RwSignal::new(None),
            editing,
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

    /// The feed to show instead of the first page, once there is another.
    pub fn latest(self) -> Option<FeedPage> {
        self.latest.get()
    }

    /// Reads the feed again, down to where it is loaded, for the change
    /// number `asked`.
    fn read_again(self, asked: i64) {
        leptos::task::spawn_local(async move {
            let answer = read_down(
                // The page may be gone meanwhile.
                move || self.floor.try_get_untracked().unwrap_or(NOT_LOADED),
                move |down_to| feed_again(self.news, down_to),
            )
            .await;
            self.answered(asked, answer);
        });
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
                self.latest.set(Some(feed));
            }
            Err(err) => {
                self.stale.set(Some(refusal_text(&err)));
                let saved = self.editing.not_read();
                if saved.is_empty() {
                    return;
                }
                if let Some(mut feed) = self.on_screen() {
                    for item in saved {
                        item.write_in(&mut feed.rows);
                    }
                    self.latest.set(Some(feed));
                }
            }
        }
    }

    /// Everything on screen, as one page.
    fn on_screen(self) -> Option<FeedPage> {
        let paging = self.showing.get_untracked()?;
        let floor = self.floor.get_untracked();
        paging.try_with_untracked(|paging| FeedPage {
            rows: paging.rows().to_vec(),
            total: paging.total(),
            next: (floor != TO_THE_END).then_some(floor),
        })
    }

    /// Asks for the page after `after`.
    async fn ask(self, after: Option<i64>) -> Result<FeedPage, ServerFnError> {
        if self.news {
            news_feed(after).await
        } else {
            wall_feed(after).await
        }
    }

    /// Shows `feed`, just read, whose cards `deleting` acts on.
    pub fn show(self, feed: FeedPage, deleting: DeleteUi) -> Listing {
        self.reached(feed.next);
        let focused = deleting.not_back(&feed.rows);
        Effect::new(move |_| {
            if let Some(id) = focused {
                request_animation_frame(move || focus(id));
            }
        });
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

impl Listing {
    /// The publications on screen: the pinned ones and then the rest.
    pub fn rows(self) -> Vec<PostView> {
        self.paging.with(|paging| paging.rows().to_vec())
    }

    /// «Cargar más», or «Reintentar».
    fn load_more(self) {
        let Some(after) = self.paging.try_update(Paging::ask).flatten() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let answer = self.pages.ask(Some(after)).await;
            self.answered(after, answer.map_err(|err| refusal_text(&err)));
        });
    }

    /// Takes the answer to the page after `after`; nothing when the feed was
    /// read again meanwhile, or the page left: this listing is gone.
    fn answered(self, after: i64, answer: Result<FeedPage, String>) {
        let next = answer.as_ref().ok().map(|page| page.next);
        let here = self
            .paging
            .try_update(|paging| paging.answered(&after, &(), answer));
        if let (Some(()), Some(next)) = (here, next) {
            self.pages.reached(next);
        }
    }
}

/// Why the feed could not be read again, over what is on screen and in
/// sight wherever it was scrolled to, and «Reintentar»; nothing otherwise.
#[component]
pub(crate) fn FeedStale(pages: Pages) -> impl IntoView {
    let what = if pages.news {
        "las noticias"
    } else {
        "las publicaciones"
    };
    move || {
        pages.stale.get().map(|why| {
            view! {
                <Refused
                    message=format!("No pudimos actualizar {what}. {why}")
                    retry=move |()| pages.refresh.update(|n| *n += 1)
                    class="sticky top-22 z-20"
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
            <Refused message retry=move |()| listing.load_more() disabled=loading/>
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
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{has_class, nesting_violations, open_tags};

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
            comments: Vec::new(),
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
                // The feed is not another one: its cards are not built again.
                assert!(pages.latest.with_untracked(Option::is_none));
                assert_eq!(places(&listing.rows()), Vec::from_iter(21..=30));
                assert_eq!(pages.floor.get_untracked(), 21);
                assert!(end(listing).contains(">Cargar más</button>"));

                pages.refresh.set(2);
                pages.answered(2, Ok(page([31, 30], 26, Some(30))));
                assert!(!stale().contains("alert"), "{}", stale());
                let shown = pages.latest.get_untracked().expect("read again");
                assert_eq!(places(&shown.rows), [31, 30]);
                // Nor does it go away with a failure that comes later.
                pages.refresh.set(3);
                pages.answered(3, refused());
                let shown = pages.latest.get_untracked().expect("still there");
                assert_eq!(places(&shown.rows), [31, 30]);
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
            let shown = pages.latest.get_untracked().expect("read again");
            assert_eq!(places(&shown.rows), [32, 31, 30]);
            assert!(pages.stale.with_untracked(Option::is_none));
        });
    }

    /// Runs `test` with what is on screen after `first`.
    fn listing(news: bool, first: FeedPage, test: impl FnOnce(Listing)) {
        Owner::new().with(|| {
            let refresh = RwSignal::new(0);
            let deleting = DeleteUi::new(refresh);
            let editing = EditUi::new(deleting);
            test(Pages::new(news, refresh, editing).show(first, deleting));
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
                listing.answered(21, Ok(page([20, 30, 19], 24, Some(19))));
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
                listing.answered(19, Ok(page([3], 13, None)));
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

    /// A page that fails keeps what is loaded, says why and is asked again.
    #[test]
    fn a_page_that_fails_is_asked_again() {
        listing(false, page(21..=30, 25, Some(21)), |listing| {
            asks(listing);
            listing.answered(21, Err("Sin conexión".into()));
            let html = end(listing);
            assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
            assert!(html.contains("Sin conexión"), "{html}");
            assert!(html.contains(">Reintentar</button>"), "{html}");
            assert!(!html.contains("Cargar más"), "{html}");
            assert_eq!(listing.rows().len(), 10);
            assert_eq!(listing.pages.floor.get_untracked(), 21);

            assert_eq!(asks(listing), Some(21));
            listing.answered(21, Ok(page([20], 11, None)));
            assert_eq!(listing.rows().len(), 11);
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

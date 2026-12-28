//! The feed of the Muro and of Noticias in pages (T6 of
//! `odd/tasks/muro-interaccion.md`; after the end of the feed of
//! `design/muro-interaccion/02-reacciones-y-respuestas.html`): what is on
//! screen, «Cargar más» and what follows a change.
//!
//! The page brings the first one, with every pinned publication
//! ([`crate::comms::FeedPage`]), and «Cargar más» the next ones
//! ([`Paging`]). After a change (published, deleted, edited, pinned,
//! commented, reacted) the feed is read again from the top down to where it
//! was loaded ([`Pages::read`]): what changed is as the server says, nothing
//! is there twice, no page loaded is lost and «Cargar más» goes on from
//! there. One that was unpinned goes back to its place, which may be below:
//! then it leaves the screen until its page is loaded.

use std::future::Future;

use leptos::prelude::*;
use uuid::Uuid;

use super::delete::{focus, DeleteUi};
use crate::attendance::clock::refusal_text;
use crate::comms::{news_feed, wall_feed, FeedPage, PostView};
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

/// How far down the feed of a page is loaded: held by the page, outside what
/// reading the feed again rebuilds.
#[derive(Clone, Copy)]
pub(crate) struct Pages {
    /// Whether it is that of Noticias.
    news: bool,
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
    /// Nothing loaded, of Noticias or of the Muro.
    pub fn new(news: bool) -> Self {
        Self {
            news,
            floor: RwSignal::new(NOT_LOADED),
        }
    }

    /// Reads the feed from the top: its first page, and down to where it was
    /// loaded when it is read again.
    pub async fn read(self) -> Result<FeedPage, ServerFnError> {
        read_down_to(
            // The page may be gone meanwhile.
            move || self.floor.try_get_untracked().unwrap_or(NOT_LOADED),
            move |after| self.ask(after),
        )
        .await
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
        Listing {
            pages: self,
            paging: RwSignal::new(Paging::new((), feed)),
        }
    }

    /// What is on screen goes down to where `next` starts.
    fn reached(self, next: Option<i64>) {
        self.floor.set(next.unwrap_or(TO_THE_END));
    }
}

/// The pages `read` brings, one after the other, as only one that goes down
/// to `floor`; each publication once.
async fn read_down_to<F>(
    floor: impl Fn() -> i64,
    read: impl Fn(Option<i64>) -> F,
) -> Result<FeedPage, ServerFnError>
where
    F: Future<Output = Result<FeedPage, ServerFnError>>,
{
    let mut feed = read(None).await?;
    while let Some(after) = feed.next.filter(|next| *next > floor()) {
        let more = read(Some(after)).await?;
        for row in more.rows {
            if feed.rows.iter().all(|seen| seen.id != row.id) {
                feed.rows.push(row);
            }
        }
        feed.total = more.total;
        feed.next = more.next;
    }
    Ok(feed)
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
    let end = move || {
        match failed.get() {
        Some(message) => view! {
            <div
                role="alert"
                class="mt-4 flex flex-wrap items-center gap-3 rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg"
            >
                <span class="flex-1">{message}</span>
                <Button
                    variant=ButtonVariant::Outline
                    size=ButtonSize::Sm
                    disabled=loading
                    on:click=move |_| listing.load_more()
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
                on_load_more=move |()| listing.load_more()
                loading
                end_message
                brief=true
            />
        }
        .into_any(),
    }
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
            reaction_count: 0,
            reacted_by_me: false,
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

    /// The feed with `stored`, the first one first, read down to `floor` in
    /// pages of two: its places, and where the next page starts.
    async fn reads(stored: &[i64], floor: i64) -> (Vec<i64>, Option<i64>) {
        let read = |after: Option<i64>| {
            let below: Vec<i64> = stored
                .iter()
                .copied()
                .filter(|n| after.is_none_or(|after| *n < after))
                .collect();
            let shown: Vec<i64> = below.iter().copied().take(2).collect();
            let next = shown.last().copied().filter(|_| below.len() > 2);
            let total = stored.len() as u64;
            async move { Ok(page(shown, total, next)) }
        };
        let page = read_down_to(|| floor, read).await.unwrap();
        assert_eq!(page.total, stored.len() as u64);
        (places(&page.rows), page.next)
    }

    /// The first time, a page; again, down to where it was loaded, whatever
    /// was published above or deleted; at its end, whole.
    #[tokio::test]
    async fn read_again_it_goes_down_to_where_it_was_loaded() {
        let stored = [9, 8, 7, 5, 4, 3, 1];
        for (floor, expected, next) in [
            (i64::MAX, vec![9, 8], Some(8)),
            (8, vec![9, 8], Some(8)),
            // Loaded down to a place whose publication is gone (6).
            (6, vec![9, 8, 7, 5], Some(5)),
            (5, vec![9, 8, 7, 5], Some(5)),
            (4, vec![9, 8, 7, 5, 4, 3], Some(3)),
            (i64::MIN, stored.to_vec(), None),
        ] {
            assert_eq!(reads(&stored, floor).await, (expected, next), "{floor}");
        }
        assert_eq!(reads(&[], i64::MIN).await, (vec![], None));
    }

    /// Whatever moves between two of its pages is there once, and a page
    /// that cannot be read is said, not hidden.
    #[tokio::test]
    async fn read_again_nothing_is_there_twice() {
        let read = |after: Option<i64>| async move {
            match after {
                None => {
                    let mut first = page([7, 9, 8], 5, Some(8));
                    first.rows[0].pinned = true;
                    Ok(first)
                }
                // Unpinned meanwhile.
                Some(8) => Ok(page([7, 6], 4, Some(6))),
                _ => Err(ServerFnError::new("Sin conexión")),
            }
        };
        let again = read_down_to(|| 6, read).await.unwrap();
        assert_eq!(places(&again.rows), [7, 9, 8, 6]);
        assert_eq!((again.total, again.next), (4, Some(6)));
        let failed = read_down_to(|| 5, read).await.unwrap_err();
        assert!(failed.to_string().contains("Sin conexión"), "{failed}");
    }

    /// Runs `test` with what is on screen after `first`.
    fn listing(news: bool, first: FeedPage, test: impl FnOnce(Listing)) {
        Owner::new().with(|| {
            let deleting = DeleteUi::new(RwSignal::new(0));
            test(Pages::new(news).show(first, deleting));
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

                assert_eq!(asks(listing), Some(19));
                listing.answered(19, Ok(page([3], 13, None)));
                assert_eq!(floor.get_untracked(), i64::MIN);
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

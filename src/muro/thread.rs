//! The threads of a card (T8 of `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/02-reacciones-y-respuestas.html`): the comments
//! of a publication, and the replies to each. The feed brings the first ones
//! ([`crate::comms::Thread`]), and «Mostrar N … más», under them, those that
//! come after ([`ShowMore`]).
//!
//! The page holds [`ThreadUi`], how far down each one is open, outside the
//! feed: read again, it brings them down to there. What a card shows is not
//! in the arena of the card, which a re-fetch clears while the card is still
//! on the page.

use std::collections::HashMap;

use leptos::prelude::*;
use uuid::Uuid;

use super::focus::focus_back;
use super::refusal::why;
use super::target::comment_id;
use crate::comms::{more_comments, CommentView, FeedPage, Opened, PostView, Thread, MORE_COMMENTS};

/// What a comment is written under: a publication, or, for a reply, a
/// comment of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Under {
    pub post: Uuid,
    pub comment: Option<Uuid>,
}

impl From<Uuid> for Under {
    /// Under the publication `post`.
    fn from(post: Uuid) -> Self {
        Self {
            post,
            comment: None,
        }
    }
}

impl Under {
    /// Its thread ([`Opened::thread`]).
    pub fn id(self) -> Uuid {
        self.comment.unwrap_or(self.post)
    }

    /// Its thread among `posts`, when it is there.
    pub fn thread_in(self, posts: &mut [PostView]) -> Option<&mut Thread> {
        let post = posts.iter_mut().find(|post| post.id == self.post)?;
        let Some(id) = self.comment else {
            return Some(&mut post.comments);
        };
        let mut comments = post.comments.rows.iter_mut();
        let comment = comments.find(|comment| comment.id == id)?;
        Some(&mut comment.replies)
    }

    /// Whether it is known not to be there any more, once `feed` was read
    /// again: it is one of `gone`, or it is not where everything there is
    /// was brought. What may only be further down is not gone.
    pub fn is_gone(self, feed: &FeedPage, gone: &[Uuid]) -> bool {
        if self.comment.is_some_and(|id| gone.contains(&id)) {
            return true;
        }
        let Some(post) = feed.rows.iter().find(|post| post.id == self.post) else {
            return feed.next.is_none() || gone.contains(&self.post);
        };
        let Thread { rows, next, .. } = &post.comments;
        self.comment
            .is_some_and(|id| next.is_none() && rows.iter().all(|of| of.id != id))
    }
}

/// How far down each thread of the page is open.
#[derive(Clone, Copy)]
pub(crate) struct ThreadUi {
    /// The place of the last one that was asked for, or written here, of
    /// each thread that shows more than its first ones.
    opened: StoredValue<HashMap<Under, i64>>,
    /// What the card on the page shows of each.
    shown: StoredValue<HashMap<Uuid, ArcRwSignal<Thread>>>,
    /// Those whose next ones were asked for and did not come yet.
    asked: RwSignal<HashMap<Uuid, Asked>>,
}

/// How asking for the next ones of a thread went.
#[derive(Clone)]
enum Asked {
    OnItsWay,
    /// Why they did not come.
    Failed(String),
}

impl ThreadUi {
    /// Only the first ones of each.
    pub fn new() -> Self {
        Self {
            opened: StoredValue::new(HashMap::new()),
            shown: StoredValue::new(HashMap::new()),
            asked: RwSignal::new(HashMap::new()),
        }
    }

    /// For the card that shows `thread`, as it is built.
    pub fn show(self, under: Under, thread: Thread) -> ArcRwSignal<Thread> {
        let thread = ArcRwSignal::new(thread);
        self.shown
            .update_value(|all| drop(all.insert(under.id(), thread.clone())));
        thread
    }

    /// The card of `post` leaves the page, or is about to be built again.
    pub fn leave(self, post: &PostView) {
        self.shown.update_value(|all| {
            all.remove(&post.id);
            for comment in &post.comments.rows {
                all.remove(&comment.id);
            }
        });
    }

    /// Puts in `posts` what their cards show of each thread.
    pub fn write_in(self, posts: &mut [PostView]) {
        self.shown.with_value(|all| {
            let now = |id: Uuid, thread: &mut Thread| {
                if let Some(shown) = all.get(&id) {
                    *thread = shown.get_untracked();
                }
            };
            for post in posts {
                now(post.id, &mut post.comments);
                for comment in &mut post.comments.rows {
                    now(comment.id, &mut comment.replies);
                }
            }
        });
    }

    /// How far down each thread is open; `None` once the page left.
    pub fn opened(self) -> Option<Vec<Opened>> {
        self.opened.try_with_value(|all| {
            all.iter()
                .map(|(under, through)| Opened {
                    thread: under.id(),
                    through: *through,
                })
                .collect()
        })
    }

    /// Opens the thread down to the place `through`, for the next time the
    /// feed is read.
    pub fn open_to(self, under: Under, through: i64) {
        self.opened.update_value(|all| {
            let place = all.entry(under).or_insert(through);
            *place = through.max(*place);
        });
    }

    /// The feed was read again, with every thread down to where it was open:
    /// forgets those that are known to be gone ([`Under::is_gone`]).
    pub fn read(self, feed: &FeedPage, gone: &[Uuid]) {
        self.opened
            .update_value(|all| all.retain(|under, _| !under.is_gone(feed, gone)));
        self.asked
            .update(|all| all.retain(|_, asked| matches!(asked, Asked::OnItsWay)));
    }

    /// Where the next ones of the thread start, now asked for; nothing while
    /// they are on their way, nor without any.
    fn asks(self, under: Under) -> Option<i64> {
        if untrack(move || self.on_its_way(under)) {
            return None;
        }
        let after = self.shown_of(under)?.with_untracked(|thread| thread.next)?;
        self.asked
            .update(|all| drop(all.insert(under.id(), Asked::OnItsWay)));
        Some(after)
    }

    fn on_its_way(self, under: Under) -> bool {
        self.asked
            .with(|all| matches!(all.get(&under.id()), Some(Asked::OnItsWay)))
    }

    fn failed(self, under: Under) -> Option<String> {
        self.asked.with(|all| match all.get(&under.id()) {
            Some(Asked::Failed(why)) => Some(why.clone()),
            _ => None,
        })
    }

    /// The one beside `gone` in the thread, as its card shows it ([`beside`]).
    pub fn beside(self, under: Under, gone: Uuid) -> Option<Uuid> {
        self.shown_of(under)?
            .with_untracked(|thread| beside(thread, gone))
    }

    /// What the card on the page shows of the thread.
    fn shown_of(self, under: Under) -> Option<ArcRwSignal<Thread>> {
        self.shown.with_value(|all| all.get(&under.id()).cloned())
    }

    /// «Mostrar N … más».
    fn load(self, under: Under) {
        let Some(after) = self.asks(under) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let comment = under.comment.map(|id| id.to_string());
            let answer = more_comments(under.post.to_string(), comment, after).await;
            // The page may be gone when the answer arrives.
            if self.asked.try_with_untracked(|_| ()).is_none() {
                return;
            }
            if let Some(id) = self.answered(under, after, answer) {
                request_animation_frame(move || focus_back(&id));
            }
        });
    }

    /// Takes the answer to those after the place `after`; nothing when the
    /// card of now does not go on from there: the feed was read again
    /// meanwhile. The id of what takes the focus if the button leaves: the
    /// first one it brought.
    fn answered(
        self,
        under: Under,
        after: i64,
        answer: Result<Thread, ServerFnError>,
    ) -> Option<String> {
        let failed = answer.as_ref().err().map(why);
        self.asked.update(|all| {
            all.remove(&under.id());
            all.extend(failed.map(|why| (under.id(), Asked::Failed(why))));
        });
        let page = answer.ok()?;
        let shown = self.shown_of(under)?;
        if shown.with_untracked(|thread| thread.next) != Some(after) {
            return None;
        }
        if let Some(last) = page.rows.last() {
            self.open_to(under, last.seq);
        }
        let first = page.rows.first().map(|first| comment_id(first.id));
        shown.update(|thread| go_on(thread, page));
        first
    }
}

/// The one that takes the place of `gone` among those that `thread` shows:
/// the next one, or else the one before it; none when it is alone, or does
/// not show.
fn beside(thread: &Thread, gone: Uuid) -> Option<Uuid> {
    let rows = &thread.rows;
    let at = rows.iter().position(|of| of.id == gone)?;
    let before = at.checked_sub(1).and_then(|at| rows.get(at));
    rows.get(at + 1).or(before).map(|of| of.id)
}

/// Puts `page`, the next ones, in `thread`. One published here may already
/// show below them ([`super::comment::Published::write_in`]).
fn go_on(thread: &mut Thread, page: Thread) {
    let Thread { rows, more, next } = page;
    let below = |of: &CommentView| next.is_some_and(|next| of.seq > next);
    let already = thread.rows.iter().filter(|of| below(of)).count() as i64;
    for new in rows {
        if thread.rows.iter().all(|of| of.id != new.id) {
            thread.rows.push(new);
        }
    }
    thread.rows.sort_by_key(|of| of.seq);
    thread.more = more - already;
    thread.next = next;
}

/// What «Mostrar N … más» and «Responder» look like: as big as a finger on a
/// phone.
pub(super) const LINK: &str = "inline-flex min-h-7 items-center rounded-control px-3 \
    text-[0.8125rem] leading-5 font-semibold text-brand-700 transition-colors \
    hover:bg-brand-50 max-sm:min-h-11 focus-visible:outline-2 \
    focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// "Mostrar 1 comentario más", "Mostrar N respuestas más".
fn label(under: Under, count: i64) -> String {
    let what = match (under.comment, count) {
        (None, 1) => "comentario",
        (None, _) => "comentarios",
        (Some(_), 1) => "respuesta",
        (Some(_), _) => "respuestas",
    };
    format!("Mostrar {count} {what} más")
}

/// «Mostrar N comentarios más», or «respuestas», under those that `thread`
/// shows, while there are more, and why they did not come.
#[component]
pub(super) fn ShowMore(under: Under, thread: ArcRwSignal<Thread>, ui: ThreadUi) -> impl IntoView {
    // As many as it brings; not in the arena of the card (see the module).
    let count = ArcMemo::new(move |_| thread.with(|thread| thread.more.min(MORE_COMMENTS)));
    let any = ArcMemo::new({
        let count = count.clone();
        move |_| count.get() > 0
    });
    move || {
        any.get().then(|| {
            let count = count.clone();
            view! {
                <div>
                    <button
                        type="button"
                        id=format!("hilo-{}-mostrar-mas", under.id())
                        data-muro="mostrar-mas"
                        aria-busy=move || if ui.on_its_way(under) { "true" } else { "false" }
                        class=LINK
                        on:click=move |_| ui.load(under)
                    >
                        {move || label(under, count.get())}
                    </button>
                    {move || ui.failed(under).map(|why| view! {
                        <p role="alert" class="px-3 text-sm text-danger-fg">{why}</p>
                    })}
                </div>
            }
        })
    }
}

#[cfg(all(test, feature = "ssr"))]
impl ThreadUi {
    /// «Mostrar N … más» of the thread of `under`, and `more` arrives.
    pub(super) fn arrives(self, under: Under, more: Thread) -> Option<String> {
        let after = self.asks(under).expect("there are more");
        self.answered(under, after, Ok(more))
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::muro::comment::CommentList;
    use crate::muro::FeedUi;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    /// The comment of the place `n`.
    fn comment(n: i64) -> CommentView {
        CommentView {
            id: Uuid::from_u128(n as u128),
            seq: n,
            parent: None,
            author_name: "Ana Prueba".into(),
            body: format!("Texto {n}"),
            created_label: "hoy".into(),
            own: false,
            editable: false,
            edited: false,
            replies: Thread::default(),
        }
    }

    /// Those of the places `rows`, and `more` after the last one.
    fn thread(rows: impl IntoIterator<Item = i64>, more: i64) -> Thread {
        let rows: Vec<_> = rows.into_iter().map(comment).collect();
        Thread {
            next: rows.last().map(|last| last.seq).filter(|_| more > 0),
            rows,
            more,
        }
    }

    const POST: Uuid = Uuid::from_u128(1000);

    /// Runs `test` with the state of the page.
    fn page(test: impl FnOnce(FeedUi)) {
        Owner::new().with(|| test(FeedUi::new(false, RwSignal::new(0))));
    }

    /// The comments of [`POST`], built with `comments`, after `happens`.
    fn list(ui: FeedUi, comments: Thread, happens: impl FnOnce(ThreadUi)) -> String {
        let list = view! { <CommentList comments post=POST pinned=false ui/> }.into_any();
        happens(ui.commenting.threads);
        let html = list.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// The places of those in `html`, in order.
    fn places(html: &str) -> Vec<i64> {
        html.match_indices(">Texto ")
            .map(|(at, start)| {
                let text = &html[at + start.len()..];
                text[..text.find('<').unwrap()].parse().unwrap()
            })
            .collect()
    }

    /// What the button in `html` says, if there is one.
    fn button(html: &str) -> Option<String> {
        let at = html.find(">Mostrar ")? + 1;
        Some(html[at..at + html[at..].find('<').unwrap()].to_owned())
    }

    /// It says how many it brings: the rest, or a page of them.
    #[test]
    fn it_says_how_many_it_brings() {
        for (more, says) in [
            (0, None),
            (1, Some(("1 comentario", "1 respuesta"))),
            (2, Some(("2 comentarios", "2 respuestas"))),
            (10, Some(("10 comentarios", "10 respuestas"))),
            (43, Some(("10 comentarios", "10 respuestas"))),
        ] {
            page(|ui| {
                let html = list(ui, thread([1, 2, 3], more), |_| {});
                let comments = says.map(|(of, _)| format!("Mostrar {of} más"));
                assert_eq!(button(&html), comments, "{html}");
                let mut whole = thread([1], 0);
                whole.rows[0].replies = thread([2, 3], more);
                let html = list(ui, whole, |_| {});
                let replies = says.map(|(_, of)| format!("Mostrar {of} más"));
                assert_eq!(button(&html), replies, "{html}");
            });
        }
    }

    /// Asked for once at a time, they go after those that show, and the first
    /// one takes the focus of the button once there are no more.
    #[test]
    fn the_next_ones_go_after_those_that_show() {
        page(|ui| {
            let under = Under::from(POST);
            let busy = |html: &str| {
                let tag = open_tags(html, "mostrar-mas")[0];
                attr(tag, "aria-busy").map(str::to_owned)
            };
            let html = list(ui, thread([1, 2, 3], 12), |threads| {
                assert_eq!(threads.asks(under), Some(3));
                assert_eq!(threads.asks(under), None, "on its way");
            });
            assert_eq!(busy(&html).as_deref(), Some("true"), "{html}");

            let html = list(ui, thread([1, 2, 3], 12), |threads| {
                let focused = threads.answered(under, 3, Ok(thread(4..=13, 2)));
                assert_eq!(focused, Some(comment_id(Uuid::from_u128(4))));
            });
            assert_eq!(places(&html), Vec::from_iter(1..=13));
            assert_eq!(button(&html).as_deref(), Some("Mostrar 2 comentarios más"));
            assert_eq!(busy(&html).as_deref(), Some("false"), "{html}");
            for n in 1..=13 {
                let id = format!(r#"id="{}""#, comment_id(Uuid::from_u128(n)));
                let item = open_tags(&html, &id)[0];
                assert_eq!(attr(item, "tabindex"), Some("-1"), "{item}");
                assert!(has_class(item, "focus-visible:outline-2"), "{item}");
            }

            // To the end, from where it was left.
            let html = list(ui, thread(1..=13, 2), |threads| {
                threads.arrives(under, thread([14, 15], 0));
                assert_eq!(threads.asks(under), None, "no more");
            });
            assert_eq!(places(&html), Vec::from_iter(1..=15));
            assert_eq!(button(&html), None);
            // The page remembers how far down.
            let through = Opened {
                thread: POST,
                through: 15,
            };
            assert_eq!(ui.commenting.threads.opened(), Some(vec![through]));
        });
    }

    /// One published here shows after those not brought yet: they go before
    /// it, it is there once, and only what is missing is still to come.
    #[test]
    fn one_published_here_stays_after_those_that_come() {
        page(|ui| {
            let under = Under::from(POST);
            // 4 to 16 are not brought; 17 was published here.
            let mut shown = thread([1, 2, 3], 13);
            shown.rows.push(comment(17));
            let html = list(ui, shown.clone(), |threads| {
                threads.arrives(under, thread(4..=13, 4));
            });
            let mut expected = Vec::from_iter(1..=13);
            expected.push(17);
            assert_eq!(places(&html), expected);
            assert_eq!(button(&html).as_deref(), Some("Mostrar 3 comentarios más"));
            let html = list(ui, shown, |threads| {
                threads.arrives(under, thread(4..=13, 4));
                threads.arrives(under, thread(14..=17, 0));
            });
            assert_eq!(places(&html), Vec::from_iter(1..=17));
            assert_eq!(button(&html), None);
        });
    }

    /// The feed read again meanwhile: the answer goes in the card of now when
    /// it goes on from there, and otherwise nowhere.
    #[test]
    fn an_answer_that_does_not_go_on_from_there_is_nothing() {
        page(|ui| {
            let under = Under::from(POST);
            for (now, expected) in [
                (thread([1, 2, 3], 2), vec![1, 2, 3, 4, 5]),
                (thread(1..=5, 0), vec![1, 2, 3, 4, 5]),
                (thread([1, 2], 0), vec![1, 2]),
            ] {
                list(ui, thread([1, 2, 3], 2), |threads| {
                    assert_eq!(threads.asks(under), Some(3));
                });
                let html = list(ui, now, |threads| {
                    threads.answered(under, 3, Ok(thread([4, 5], 0)));
                });
                assert_eq!(places(&html), expected);
                assert_eq!(button(&html), None);
            }
            // Of a card that is not there, nothing either.
            let elsewhere = Under::from(Uuid::from_u128(8));
            let threads = ui.commenting.threads;
            assert_eq!(threads.asks(elsewhere), None);
            assert_eq!(threads.answered(elsewhere, 3, Ok(thread([4], 0))), None);
        });
    }

    /// When they do not come, it says why there and can be asked again.
    #[test]
    fn those_that_do_not_come_are_asked_for_again() {
        page(|ui| {
            let under = Under::from(POST);
            let html = list(ui, thread([1, 2, 3], 2), |threads| {
                threads.asks(under);
                let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
                assert_eq!(threads.answered(under, 3, Err(unreached)), None);
            });
            assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
            let why = ">No pudimos conectarnos. Revisá tu conexión y volvé a intentar.</p>";
            assert!(html.contains(why), "{html}");
            assert_eq!(button(&html).as_deref(), Some("Mostrar 2 comentarios más"));
            assert_eq!(places(&html), [1, 2, 3]);
            let html = list(ui, thread([1, 2, 3], 2), |threads| {
                threads.arrives(under, thread([4, 5], 0));
            });
            assert!(!html.contains("alert"), "{html}");
            assert_eq!(places(&html), [1, 2, 3, 4, 5]);
        });
    }

    /// What takes the focus of one that was deleted: the next one of its
    /// thread, or else the one before it; with neither, none.
    #[test]
    fn the_one_beside_it_is_the_next_or_else_the_one_before() {
        let id = |n: i64| Uuid::from_u128(n as u128);
        for (rows, gone, expected) in [
            (vec![1, 2, 3], 1, Some(2)),
            (vec![1, 2, 3], 2, Some(3)),
            (vec![1, 2, 3], 3, Some(2)),
            (vec![1], 1, None),
            // It does not show: nothing is beside it.
            (vec![1, 2], 9, None),
            (vec![], 1, None),
        ] {
            let shown = thread(rows.iter().copied(), 0);
            let found = beside(&shown, id(gone));
            assert_eq!(found, expected.map(id), "{rows:?}: {gone}");
        }
    }

    /// How far down each thread is open lasts while it is there.
    #[test]
    fn how_far_down_it_is_open_goes_with_the_thread() {
        let of = |threads: ThreadUi| {
            let all = threads.opened().expect("the page is there").into_iter();
            let mut all: Vec<_> = all.map(|of| (of.thread, of.through)).collect();
            all.sort();
            all
        };
        page(|ui| {
            let threads = ui.commenting.threads;
            assert_eq!(of(threads), []);
            let one = Uuid::from_u128(1);
            let reply = Under {
                post: POST,
                comment: Some(one),
            };
            for (under, through) in [(Under::from(POST), 15), (reply, 30), (reply, 20)] {
                threads.open_to(under, through);
            }
            // Never less than it was.
            assert_eq!(of(threads), [(one, 30), (POST, 15)]);
            // Below what is loaded of the feed, it may come back.
            let mut feed = FeedPage {
                rows: Vec::new(),
                total: 9,
                next: Some(3),
            };
            threads.read(&feed, &[]);
            assert_eq!(of(threads), [(one, 30), (POST, 15)]);
            threads.read(&feed, &[one]);
            assert_eq!(of(threads), [(POST, 15)]);
            feed.next = None;
            threads.read(&feed, &[]);
            assert_eq!(of(threads), []);
        });
        // Once the page left there is nothing to ask for.
        let owner = Owner::new();
        let threads = owner.with(ThreadUi::new);
        owner.cleanup();
        assert_eq!(threads.opened(), None);
    }
}

//! The poll of a card of the Muro (T10 and T11 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/04-encuesta.html`): its options to vote one, and,
//! once voted or closed, how many voted each ([`Poll`]). Writing or editing
//! one is [`super::poll_form`]'s, and what each reader may know, the server's
//! ([`crate::comms::vote_poll`]).
//!
//! The page holds [`PollUi`], what is chosen and not sent and which vote is
//! being changed, outside the feed: a re-fetch rebuilds the cards that
//! changed and loses none of it. When the feed cannot be read again after
//! voting, the vote goes on screen all the same ([`PollUi::take_unread`]).

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::delete::DeleteUi;
use super::focus::focus;
use super::refusal::{refused, why};
use super::target::{card_id, POST_ALREADY_GONE};
use crate::comms::{
    vote_poll, PollView, PostView, VotePoll, NOT_FOUND, POLL_CLOSED, POLL_NO_OPTION,
};
use crate::ui::{Button, ButtonVariant, Icon, IconName};

/// What the viewer is voting on the page.
#[derive(Clone, Copy)]
pub(crate) struct PollUi {
    /// The option chosen and not sent in each publication.
    chosen: RwSignal<HashMap<Uuid, Uuid>>,
    /// Those whose vote is being changed: their options show again.
    changing: RwSignal<HashSet<Uuid>>,
    /// Those whose vote is on its way.
    sending: RwSignal<HashSet<Uuid>>,
    /// The votes saved since the feed was last read.
    unread: RwSignal<Vec<Voted>>,
    /// Why the last vote of each did not go through.
    failed: RwSignal<HashMap<Uuid, String>>,
    /// Re-reads the feed and says what happened.
    page: DeleteUi,
}

/// The poll of a publication once the viewer voted, as the server says it.
#[derive(Clone)]
pub(super) struct Voted {
    post: Uuid,
    poll: PollView,
}

impl Voted {
    /// Puts it in its place among `posts`; nothing when it is not there.
    pub fn write_in(self, posts: &mut [PostView]) {
        if let Some(post) = posts.iter_mut().find(|post| post.id == self.post) {
            post.poll = Some(self.poll);
        }
    }
}

impl PollUi {
    /// Nothing chosen, on the page of `page`.
    pub fn new(page: DeleteUi) -> Self {
        Self {
            chosen: RwSignal::new(HashMap::new()),
            changing: RwSignal::new(HashSet::new()),
            sending: RwSignal::new(HashSet::new()),
            unread: RwSignal::new(Vec::new()),
            failed: RwSignal::new(HashMap::new()),
            page,
        }
    }

    /// The option marked in `post`, whose viewer voted `mine`: the one they
    /// chose since, or theirs.
    fn marked(self, post: Uuid, mine: Option<Uuid>) -> Option<Uuid> {
        self.chosen.with(|all| all.get(&post).copied()).or(mine)
    }

    fn choose(self, post: Uuid, option: Uuid) {
        self.chosen.update(|all| {
            all.insert(post, option);
        });
    }

    /// «Cambiar voto»: the options again, with theirs marked and focused.
    fn change(self, post: Uuid, mine: Uuid) {
        self.changing.update(|all| {
            all.insert(post);
        });
        // Once they are in the card.
        request_animation_frame(move || focus(&option_id(mine)));
    }

    /// Forgets what was chosen in `post`, whose results show again.
    fn close(self, post: Uuid) {
        self.changing.update(|all| {
            all.remove(&post);
        });
        self.chosen.update(|all| {
            all.remove(&post);
        });
        self.fails(post, None);
    }

    /// Why the last vote in `post` did not go through; none: it did, or it is
    /// on its way.
    fn fails(self, post: Uuid, why: Option<String>) {
        self.failed.update(|all| {
            all.remove(&post);
            all.extend(why.map(|why| (post, why)));
        });
    }

    /// «Cancelar»: the focus goes back to «Cambiar voto».
    fn cancel(self, post: Uuid) {
        self.close(post);
        request_animation_frame(move || focus(&change_id(post)));
    }

    /// Votes what is marked in `post`, whose viewer had voted `mine`.
    fn vote(self, post: Uuid, mine: Option<Uuid>) {
        let Some(option) = self.begins(post, mine) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let result = vote_poll(post.to_string(), option.to_string()).await;
            // The page may be gone when the answer arrives.
            if self.sending.try_with_untracked(|_| ()).is_some() {
                self.answered(post, result);
            }
        });
    }

    /// The option to vote in `post`, now on its way: nothing when it is the
    /// one they had voted, nor while the vote before it is not on screen yet.
    fn begins(self, post: Uuid, mine: Option<Uuid>) -> Option<Uuid> {
        let marked = untrack(move || self.marked(post, mine)).filter(|of| Some(*of) != mine)?;
        let saved = |all: &Vec<Voted>| all.iter().any(|one| one.post == post);
        if self.sending.with_untracked(|all| all.contains(&post))
            || self.unread.with_untracked(saved)
        {
            return None;
        }
        self.fails(post, None);
        self.sending.update(|all| {
            all.insert(post);
        });
        Some(marked)
    }

    /// Takes the answer to voting in `post`. Voted, the feed is read again
    /// and «Cambiar voto» takes the focus once the card is back; closed
    /// meanwhile, it is said and its results come; edited, what was chosen is
    /// not one of its options any more, and the new ones come; and the card of
    /// one that is not there any more leaves.
    fn answered(self, post: Uuid, result: Result<PollView, ServerFnError>) {
        self.sending.update(|all| {
            all.remove(&post);
        });
        let err = match result {
            Ok(poll) => {
                self.unread.update(|all| all.push(Voted { post, poll }));
                self.reload(post, change_id(post), "Voto registrado.");
                return;
            }
            Err(err) => err,
        };
        match refused(&err).as_deref() {
            Some(POLL_CLOSED) => {
                self.close(post);
                self.reload(post, card_id(post), POLL_CLOSED);
            }
            Some(POLL_NO_OPTION) => {
                self.close(post);
                self.reload(post, card_id(post), POLL_CHANGED);
            }
            Some(NOT_FOUND) => {
                self.page.is_gone(post);
                self.reload(post, card_id(post), POST_ALREADY_GONE);
            }
            _ => self.fails(post, Some(why(&err))),
        }
    }

    /// Says `message` and reads the feed again, which gives the focus of the
    /// button that voted in `post` to the element `id`.
    fn reload(self, post: Uuid, id: String, message: &str) {
        self.page.awaits_in(post, id, Some(send_id(post)));
        self.page.reload();
        self.page.say(message);
    }

    /// The feed was read again: it has every vote saved.
    pub(super) fn read(self) {
        self.take_unread();
    }

    /// The feed could not be read again: takes the votes saved since it was,
    /// once, for its cards to be built with them. Either way they are not
    /// being changed any more.
    pub(super) fn take_unread(self) -> Vec<Voted> {
        let voted = self.unread.get_untracked();
        self.unread.set(Vec::new());
        for one in &voted {
            self.close(one.post);
        }
        voted
    }
}

/// What whoever voted an option that is not there any more is told.
const POLL_CHANGED: &str = "La encuesta cambió. Elegí de nuevo.";

/// Id of the radio button of an option.
fn option_id(option: Uuid) -> String {
    format!("opcion-{option}")
}

/// Id of the button that votes in `post`.
fn send_id(post: Uuid) -> String {
    format!("post-{post}-votar")
}

/// Id of its «Cambiar voto».
fn change_id(post: Uuid) -> String {
    format!("post-{post}-cambiar-voto")
}

/// "1 voto", "N votos".
pub(super) fn votes_label(count: i64) -> String {
    if count == 1 {
        "1 voto".to_owned()
    } else {
        format!("{count} votos")
    }
}

/// How many voted in all, and when it closes or closed.
fn summary(poll: &PollView) -> String {
    let closing = match &poll.closes {
        Some(at) if poll.closed => format!("Cerró el {at}"),
        Some(at) => format!("Cierra el {at}"),
        None => "Sin fecha de cierre".to_owned(),
    };
    format!("{} · {closing}", votes_label(poll.total))
}

/// What each of `votes` is of all of them, in whole percents that add up to
/// 100: each rounded down, and what is missing goes, one by one, to those
/// that lost the most, the first ones first. Without any vote, all zeros.
fn percents(votes: &[i64]) -> Vec<i64> {
    let total: i64 = votes.iter().sum();
    if total == 0 {
        return vec![0; votes.len()];
    }
    let mut whole: Vec<i64> = votes.iter().map(|of| of * 100 / total).collect();
    let missing = 100 - whole.iter().sum::<i64>();
    let mut lost: Vec<usize> = (0..votes.len()).collect();
    lost.sort_by_key(|at| std::cmp::Reverse(votes[*at] * 100 % total));
    for at in lost.into_iter().take(missing as usize) {
        whole[at] += 1;
    }
    whole
}

/// The poll `poll` of `post`: its options to vote one, for who `votes` and
/// did not yet, or is changing it; the results, once they voted or it closed;
/// and for anybody else, what its options are.
#[component]
pub(super) fn Poll(
    post: Uuid,
    poll: PollView,
    ui: PollUi,
    /// Whether the viewer may vote.
    votes: bool,
) -> impl IntoView {
    let mine = poll.mine;
    let open = votes && !poll.closed;
    // Not in the arena of the card, as `super::edit::EditUi::card`.
    let voting = ArcMemo::new(move |_| {
        open && (mine.is_none() || ui.changing.with(|all| all.contains(&post)))
    });
    view! {
        <div data-encuesta="" class="mx-4 mt-4 rounded-card border border-line p-4">
            {move || if voting.get() {
                ballot(post, &poll, ui).into_any()
            } else {
                results(post, &poll, ui, open).into_any()
            }}
        </div>
    }
}

/// How many voted each option of `poll`, when the server said it, and
/// «Cambiar voto» while it is `open` to the viewer; the options alone for who
/// may not vote and is not told yet.
fn results(post: Uuid, poll: &PollView, ui: PollUi, open: bool) -> impl IntoView {
    let counts: Option<Vec<i64>> = poll.options.iter().map(|option| option.votes).collect();
    let shares = counts.as_deref().map(percents);
    let options = poll.options.clone().into_iter().enumerate();
    let options = options.map(|(at, option)| {
        let mine = poll.mine == Some(option.id);
        let bar = if mine { "bg-brand-600" } else { "bg-ink-subtle" };
        let told = shares.as_ref().map(|all| all[at]).zip(option.votes);
        view! {
            <li>
                <div class="flex items-baseline gap-2">
                    <span class="min-w-0 flex-1 text-ink [overflow-wrap:anywhere]">
                        {option.text}
                        {mine.then(|| view! {
                            " "
                            <span class="inline-flex items-center gap-1 whitespace-nowrap rounded-pill bg-brand-50 px-2.5 py-0.5 text-xs font-semibold text-brand-700">
                                <Icon name=IconName::Check size=14 class="shrink-0"/>
                                <span>"Tu voto"</span>
                            </span>
                        })}
                    </span>
                    {told.map(|(share, votes)| view! {
                        " "
                        <b class="font-semibold text-ink tabular-nums">{format!("{share} %")}</b>
                        " "
                        <small class="text-sm text-ink-muted tabular-nums">
                            {votes_label(votes)}
                        </small>
                    })}
                </div>
                {told.map(|(share, _)| view! {
                    <div
                        aria-hidden="true"
                        class="mt-1.5 h-2 overflow-hidden rounded-pill bg-surface-muted"
                    >
                        <div
                            class=format!("h-full rounded-pill {bar}")
                            style=format!("width:{share}%")
                        ></div>
                    </div>
                })}
            </li>
        }
    });
    let changes = poll.mine.filter(|_| open);
    let title_id = format!("post-{post}-encuesta");
    let labelled = title_id.clone();
    view! {
        <section aria-labelledby=labelled>
            <h3 id=title_id class="font-semibold text-ink [overflow-wrap:anywhere]">
                {poll.question.clone()}
            </h3>
            <ul class="mt-3 flex flex-col gap-3">{options.collect_view()}</ul>
            <div class="mt-3 flex flex-wrap items-center gap-2">
                <p class="flex-[1_1_12rem] text-sm text-ink-muted tabular-nums max-sm:basis-full">
                    {summary(poll)}
                </p>
                {poll.closed.then(|| view! {
                    <span class="inline-flex items-center rounded-pill bg-neutral-subtle px-2.5 py-0.5 text-xs font-semibold text-neutral-fg">
                        "Encuesta cerrada"
                    </span>
                })}
                {changes.map(|mine| view! {
                    <Button
                        variant=ButtonVariant::Text
                        class="max-sm:h-11"
                        attr:id=change_id(post)
                        on:click=move |_| ui.change(post, mine)
                    >
                        "Cambiar voto"
                    </Button>
                })}
            </div>
        </section>
    }
}

/// One option to vote: the whole of it is pressed, and is as big as a finger.
const CHOICE: &str = "flex min-h-11 cursor-pointer items-center gap-3 rounded-control border \
    border-line-strong px-3 py-2 text-base text-ink transition-colors hover:bg-canvas \
    has-checked:border-brand-600 has-checked:bg-brand-50 \
    has-focus-visible:outline-2 has-focus-visible:outline-offset-2 \
    has-focus-visible:outline-brand-600";

/// The button that votes: that of the kit, but its state is not of the card.
const SEND: &str = "inline-flex h-10 shrink-0 items-center justify-center rounded-control \
    border border-transparent bg-brand-600 px-4 text-sm font-semibold text-on-brand \
    transition-colors hover:bg-brand-700 focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600 disabled:cursor-not-allowed disabled:bg-surface-muted \
    disabled:text-ink-subtle max-sm:h-11";

/// The options of `poll`, to vote one or to change the vote.
fn ballot(post: Uuid, poll: &PollView, ui: PollUi) -> impl IntoView {
    let mine = poll.mine;
    // One chosen before the poll was edited is not there any more.
    let ids: Vec<Uuid> = poll.options.iter().map(|option| option.id).collect();
    let marks_other = move || {
        let marked = ui.marked(post, mine).filter(|id| ids.contains(id));
        marked.is_some() && marked != mine
    };
    let options = poll.options.clone().into_iter().map(|option| {
        let id = option.id;
        let marked = move || ui.marked(post, mine) == Some(id);
        view! {
            <label class=CHOICE>
                <input
                    type="radio"
                    id=option_id(id)
                    name="option_id"
                    value=id.to_string()
                    checked=untrack(marked)
                    prop:checked=marked
                    on:change=move |_| ui.choose(post, id)
                    class="size-4.5 shrink-0 accent-brand-600 outline-none"
                />
                <span class="min-w-0 [overflow-wrap:anywhere]">{option.text}</span>
            </label>
        }
    });
    let send = if mine.is_some() {
        "Guardar voto"
    } else {
        "Votar"
    };
    let after = if mine.is_some() {
        ""
    } else {
        " Los resultados se ven después de votar."
    };
    view! {
        // Before the page is awake, the browser sends it by itself.
        <form
            action=VotePoll::url()
            method="post"
            on:submit=move |ev| {
                ev.prevent_default();
                ui.vote(post, mine);
            }
        >
            <input type="hidden" name="post_id" value=post.to_string()/>
            <fieldset class="min-w-0">
                <legend class="mb-3 font-semibold text-ink [overflow-wrap:anywhere]">
                    {poll.question.clone()}
                </legend>
                <div class="flex flex-col gap-2">{options.collect_view()}</div>
            </fieldset>
            <div class="mt-3 flex flex-wrap items-center gap-2">
                <button
                    type="submit"
                    id=send_id(post)
                    disabled=move || !marks_other()
                    class=SEND
                >
                    {send}
                </button>
                {mine.is_some().then(|| view! {
                    <Button
                        variant=ButtonVariant::Text
                        class="max-sm:h-11"
                        on:click=move |_| ui.cancel(post)
                    >
                        "Cancelar"
                    </Button>
                })}
                <p class="flex-[1_1_12rem] text-sm text-ink-muted tabular-nums max-sm:basis-full">
                    {format!("{}.{after}", summary(poll))}
                </p>
            </div>
            {move || {
                let failed = ui.failed.with(|all| all.get(&post).cloned());
                failed.map(|why| view! {
                    <p role="alert" class="mt-2 text-sm text-danger-fg">{why}</p>
                })
            }}
        </form>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{FeedPage, PollOption, Thread};
    use crate::muro::delete::DeleteDialog;
    use crate::muro::feed::{Feed, FeedUi};
    use crate::muro::pages::FeedStale;
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    const POST: Uuid = Uuid::from_u128(7);
    const NAMES: [&str; 3] = [
        "Terraza de Casa central",
        "Parrilla en Avellaneda",
        "Bar frente al Parque",
    ];

    /// The option `n` of the poll, from 1.
    fn id(n: u128) -> Uuid {
        Uuid::from_u128(100 + n)
    }

    /// The poll of the design, as whoever voted `mine` reads it.
    fn poll(votes: Option<[i64; 3]>, total: i64, mine: Option<u128>) -> PollView {
        let option = |(at, text): (usize, &str)| PollOption {
            id: id(at as u128 + 1),
            text: text.to_owned(),
            votes: votes.map(|votes| votes[at]),
        };
        PollView {
            question: "¿Dónde hacemos el brindis?".into(),
            options: NAMES.into_iter().enumerate().map(option).collect(),
            closes: Some("29/12 a las 18:00".into()),
            closed: false,
            mine: mine.map(id),
            total,
            editing: None,
        }
    }

    /// The feed with that poll in the publication 7, and `others`.
    fn feed(others: &[u128], poll: PollView) -> FeedPage {
        let of = |n: u128, poll: Option<PollView>| PostView {
            id: Uuid::from_u128(n),
            kind: "post".into(),
            title: None,
            body: String::new(),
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
            views: 0,
            readers: false,
            unseen: false,
            poll,
            comments: Thread::default(),
        };
        let mut rows: Vec<PostView> = others.iter().map(|n| of(*n, None)).collect();
        rows.push(of(7, Some(poll)));
        FeedPage {
            total: rows.len() as u64,
            rows,
            next: None,
        }
    }

    /// Runs `test` with the state of the page of who votes, or does not.
    fn page(votes: bool, test: impl FnOnce(FeedUi)) {
        Owner::new().with(|| {
            let mut ui = FeedUi::new(false, RwSignal::new(0));
            ui.reacts = votes;
            test(ui);
        });
    }

    /// The cards built with `feed`.
    fn cards(ui: FeedUi, feed: FeedPage) -> String {
        let html = view! { <Feed page=feed ui/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// `poll` as the card of the publication 7 shows it.
    fn shown(ui: FeedUi, poll: PollView) -> String {
        let html = view! { <Poll post=POST poll ui=ui.voting votes=ui.reacts/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// Whether each radio button of `html` is marked, in order.
    fn marked(html: &str) -> Vec<bool> {
        let all = open_tags(html, r#"type="radio""#).into_iter();
        all.map(|tag| tag.contains(" checked")).collect()
    }

    /// The button of `html` that says `label`, if there is one.
    fn button<'a>(html: &'a str, label: &str) -> Option<&'a str> {
        let at = html.find(&format!("{label}</button>"))?;
        let start = html[..at].rfind("<button")?;
        open_tags(&html[start..], "<button").first().copied()
    }

    fn disabled(html: &str, label: &str) -> bool {
        let button = button(html, label).unwrap_or_else(|| panic!("no {label}: {html}"));
        // Not its classes for when it is.
        button.replace(" disabled:", "").contains(" disabled")
    }

    /// The text of `html`, with one space between its words and its parts.
    fn text(html: &str) -> String {
        let mut out = String::new();
        let mut inside = false;
        for c in html.chars() {
            match c {
                '<' => {
                    inside = true;
                    out.push(' ');
                }
                '>' => inside = false,
                c if !inside => out.push(c),
                _ => {}
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// In whole percents that add up to 100, whatever is lost in rounding.
    #[test]
    fn the_percents_add_up() {
        for (votes, expected) in [
            (vec![11, 8, 5], vec![46, 33, 21]),
            (vec![12, 14, 4, 10], vec![30, 35, 10, 25]),
            (vec![1, 1, 1], vec![34, 33, 33]),
            (vec![1, 1, 1, 1, 1, 1], vec![17, 17, 17, 17, 16, 16]),
            (vec![999, 1], vec![100, 0]),
            (vec![0, 3], vec![0, 100]),
            (vec![0, 0], vec![0, 0]),
        ] {
            let percents = percents(&votes);
            assert_eq!(percents, expected, "{votes:?}");
            let total: i64 = percents.iter().sum();
            assert!(total == 100 || votes.iter().sum::<i64>() == 0, "{votes:?}");
        }
    }

    /// Before voting: a group of radio buttons named by the question, none
    /// marked, how many voted and nothing of how many each; and «Votar» once
    /// one is chosen, which stays though the feed is read again.
    #[test]
    fn before_voting_it_offers_its_options() {
        page(true, |ui| {
            let whole = || poll(None, 24, None);
            let html = shown(ui, whole());
            let legend = html.find("<legend").expect("the question names it");
            assert!(html.find("<fieldset") < Some(legend), "{html}");
            assert!(
                text(&html).starts_with("¿Dónde hacemos el brindis?"),
                "{html}"
            );
            let radios = open_tags(&html, r#"type="radio""#);
            let names: HashSet<_> = radios.iter().map(|tag| attr(tag, "name")).collect();
            assert_eq!((radios.len(), names.len()), (3, 1), "{html}");
            // Before the page is awake, it posts by itself what it would send.
            let form = open_tags(&html, "<form")[0];
            assert_eq!(attr(form, "method"), Some("post"), "{form}");
            assert_eq!(attr(form, "action"), Some(VotePoll::url()), "{form}");
            assert!(names.contains(&Some("option_id")), "{html}");
            assert_eq!(attr(radios[1], "value"), Some(&*id(2).to_string()));
            let post = open_tags(&html, r#"name="post_id""#)[0];
            assert_eq!(attr(post, "value"), Some(&*POST.to_string()), "{post}");
            assert_eq!(marked(&html), [false; 3]);
            for name in NAMES {
                assert!(html.contains(&format!(">{name}</span>")), "{name}: {html}");
            }
            assert!(disabled(&html, "Votar"), "{html}");
            let said = "24 votos · Cierra el 29/12 a las 18:00. \
                        Los resultados se ven después de votar.";
            assert!(text(&html).ends_with(said), "{html}");
            for told in ["%", "Tu voto", "Cambiar voto", "Cancelar"] {
                assert!(!html.contains(told), "{told}: {html}");
            }

            cards(ui, feed(&[], whole()));
            ui.voting.choose(POST, id(2));
            // Somebody else voted, and there is another publication.
            ui.deleting.reload();
            ui.pages.answered(1, Ok(feed(&[9], poll(None, 25, None))));
            let html = cards(ui, ui.pages.on_screen().unwrap());
            assert_eq!(marked(&html), [false, true, false]);
            assert!(html.contains("25 votos"), "{html}");
            assert!(!disabled(&html, "Votar"), "{html}");
        });
    }

    /// Once voted, or closed: what each got, in text and in a bar that only
    /// repeats it, which one is the viewer's, and «Cambiar voto» until it
    /// closes.
    #[test]
    fn the_results_say_what_each_option_got() {
        let voted = poll(Some([12, 8, 5]), 25, Some(1));
        let mut last = poll(Some([1, 0, 0]), 1, Some(1));
        last.closes = None;
        let mut closed = voted.clone();
        closed.closed = true;
        let mut without = closed.clone();
        without.mine = None;
        for (poll, mine, said, changes) in [
            (
                voted,
                true,
                "25 votos · Cierra el 29/12 a las 18:00 Cambiar voto",
                true,
            ),
            (
                last,
                true,
                "1 voto · Sin fecha de cierre Cambiar voto",
                true,
            ),
            (
                closed,
                true,
                "25 votos · Cerró el 29/12 a las 18:00 Encuesta cerrada",
                false,
            ),
            (
                without,
                false,
                "25 votos · Cerró el 29/12 a las 18:00 Encuesta cerrada",
                false,
            ),
        ] {
            page(true, |ui| {
                let one = poll.total == 1;
                let html = shown(ui, poll);
                let all = text(&html);
                let first = if mine {
                    "Terraza de Casa central Tu voto"
                } else {
                    NAMES[0]
                };
                let rows = if one {
                    format!(
                        "{first} 100 % 1 voto {} 0 % 0 votos {} 0 % 0 votos",
                        NAMES[1], NAMES[2]
                    )
                } else {
                    format!(
                        "{first} 48 % 12 votos {} 32 % 8 votos {} 20 % 5 votos",
                        NAMES[1], NAMES[2]
                    )
                };
                assert_eq!(all, format!("¿Dónde hacemos el brindis? {rows} {said}"));
                assert_eq!(marked(&html), [false; 0], "{html}");
                assert_eq!(button(&html, "Cambiar voto").is_some(), changes, "{html}");
                let bars = open_tags(&html, "style=\"width:");
                assert_eq!(bars.len(), 3, "{html}");
                for bar in open_tags(&html, "mt-1.5 h-2") {
                    assert_eq!(attr(bar, "aria-hidden"), Some("true"), "{bar}");
                }
                assert_eq!(has_class(bars[0], "bg-brand-600"), mine, "{html}");
                assert!(has_class(bars[1], "bg-ink-subtle"), "{html}");
                let section = open_tags(&html, "aria-labelledby")[0];
                let title = attr(section, "aria-labelledby").unwrap();
                let title = open_tags(&html, &format!(r#"<h3 id="{title}""#));
                assert_eq!(title.len(), 1, "{html}");
            });
        }
    }

    /// «Cambiar voto» brings the options back with the viewer's marked: there
    /// is nothing to save until another one is, it stays though the feed is
    /// read again, and «Cancelar» leaves the vote as it was.
    #[test]
    fn a_vote_is_changed_in_its_place() {
        page(true, |ui| {
            let voted = || poll(Some([12, 8, 5]), 25, Some(1));
            cards(ui, feed(&[], voted()));
            ui.voting.changing.update(|all| {
                all.insert(POST);
            });
            let html = shown(ui, voted());
            assert_eq!(marked(&html), [true, false, false]);
            assert!(disabled(&html, "Guardar voto"), "{html}");
            assert!(!disabled(&html, "Cancelar"), "{html}");
            assert!(!html.contains("Los resultados se ven"), "{html}");
            assert!(!html.contains('%'), "{html}");
            assert_eq!(ui.voting.begins(POST, Some(id(1))), None, "the same one");

            ui.voting.choose(POST, id(3));
            ui.deleting.reload();
            ui.pages.answered(1, Ok(feed(&[9], voted())));
            let html = cards(ui, ui.pages.on_screen().unwrap());
            assert_eq!(marked(&html), [false, false, true]);
            assert!(!disabled(&html, "Guardar voto"), "{html}");

            ui.voting.close(POST);
            let html = shown(ui, voted());
            assert!(html.contains("48 %"), "{html}");
            assert_eq!(ui.voting.marked(POST, Some(id(1))), Some(id(1)));
        });
    }

    /// Edited since one of its options was chosen, that one is not there any
    /// more: nothing is marked, nor is there anything to vote.
    #[test]
    fn an_option_that_was_edited_is_not_chosen_any_more() {
        page(true, |ui| {
            ui.voting.choose(POST, id(2));
            let mut edited = poll(None, 0, None);
            assert!(!disabled(&shown(ui, edited.clone()), "Votar"));
            for (at, option) in edited.options.iter_mut().enumerate() {
                option.id = id(10 + at as u128);
            }
            let html = shown(ui, edited);
            assert_eq!(marked(&html), [false; 3]);
            assert!(disabled(&html, "Votar"), "{html}");
        });
    }

    /// How many times the page says `what`.
    fn said(ui: FeedUi, what: &str) -> usize {
        let html = view! { <DeleteDialog ui=ui.deleting/> }.to_html();
        html.matches(what).count()
    }

    /// Voted, it is asked once, the feed is read again once, it is said, and
    /// «Cambiar voto» takes the focus; and the vote shows though the feed
    /// cannot be read again.
    #[test]
    fn a_saved_vote_shows_whether_or_not_the_feed_is_read_again() {
        for read in [true, false] {
            page(true, |ui| {
                cards(ui, feed(&[9], poll(None, 24, None)));
                ui.voting.choose(POST, id(2));
                // As if it were a change: it is not one any more afterwards.
                ui.voting.changing.update(|all| {
                    all.insert(POST);
                });
                assert_eq!(ui.voting.begins(POST, None), Some(id(2)));
                assert_eq!(ui.voting.begins(POST, None), None, "on its way");
                let now = || poll(Some([11, 9, 5]), 25, Some(2));
                ui.voting.answered(POST, Ok(now()));
                assert_eq!(ui.voting.begins(POST, None), None, "not on screen yet");
                assert_eq!(ui.deleting.refresh.get_untracked(), 1);
                assert_eq!(said(ui, "Voto registrado."), 1);
                let cards_of = [9, 7].map(Uuid::from_u128);
                assert_eq!(ui.deleting.focused(&cards_of), Some(change_id(POST)));
                let answer = if read {
                    Ok(feed(&[9], now()))
                } else {
                    Err(ServerFnError::Request("TypeError: Failed to fetch".into()))
                };
                ui.pages.answered(1, answer);
                let stale = view! { <FeedStale pages=ui.pages/> }.to_html();
                assert_eq!(stale.contains("Reintentar"), !read, "{stale}");
                let html = cards(ui, ui.pages.on_screen().unwrap());
                assert!(text(&html).contains("Tu voto 36 % 9 votos"), "{html}");
                let button = button(&html, "Cambiar voto").expect("until it closes");
                assert_eq!(attr(button, "id"), Some(&*change_id(POST)));
                // Changed again, from what is on screen.
                ui.voting.choose(POST, id(1));
                assert_eq!(ui.voting.begins(POST, Some(id(2))), Some(id(1)));
            });
        }
    }

    /// Not voted: why is said in its card, in Spanish, and what was chosen
    /// stays; closed or deleted meanwhile, it is said, once, and the feed is
    /// read again.
    #[test]
    fn a_vote_that_did_not_go_through_says_why() {
        for (err, in_card, in_page) in [
            (
                ServerFnError::Request("TypeError: Failed to fetch".into()),
                Some("No pudimos conectarnos. Revisá tu conexión y volvé a intentar."),
                None,
            ),
            (
                ServerFnError::new("No tenés permisos para esta acción."),
                Some("No tenés permisos para esta acción."),
                None,
            ),
            (
                ServerFnError::new(POLL_CLOSED),
                None,
                Some("La encuesta ya cerró."),
            ),
            (
                ServerFnError::new("Esa opción no es de la encuesta."),
                None,
                Some("La encuesta cambió. Elegí de nuevo."),
            ),
            (
                ServerFnError::new(NOT_FOUND),
                None,
                Some("La publicación ya había sido eliminada."),
            ),
        ] {
            page(true, |ui| {
                let whole = || poll(None, 24, None);
                cards(ui, feed(&[9], whole()));
                ui.voting.choose(POST, id(2));
                ui.voting.begins(POST, None);
                ui.voting.answered(POST, Err(err));
                let again = i64::from(in_page.is_some());
                assert_eq!(ui.deleting.refresh.get_untracked(), again);
                let html = shown(ui, whole());
                let alerts = open_tags(&html, r#"role="alert""#).len();
                assert_eq!(alerts, usize::from(in_card.is_some()), "{html}");
                if let Some(why) = in_card {
                    assert!(html.contains(&format!(">{why}</p>")), "{html}");
                    assert_eq!(marked(&html), [false, true, false]);
                    assert_eq!(ui.voting.begins(POST, None), Some(id(2)));
                    assert!(!shown(ui, whole()).contains(why), "asked again");
                }
                if let Some(message) = in_page {
                    assert_eq!(said(ui, message), 1);
                    let cards_of = [9, 7].map(Uuid::from_u128);
                    assert_eq!(ui.deleting.focused(&cards_of), Some(card_id(POST)));
                }
            });
        }
    }

    /// Who may not vote reads the options, without anything to press, and the
    /// results once they are told.
    #[test]
    fn who_may_not_vote_only_reads() {
        page(false, |ui| {
            for (poll, said) in [
                (
                    poll(None, 24, None),
                    "24 votos · Cierra el 29/12 a las 18:00",
                ),
                (
                    poll(Some([12, 8, 5]), 25, Some(1)),
                    "25 votos · Cierra el 29/12 a las 18:00",
                ),
            ] {
                let told = poll.mine.is_some();
                let html = shown(ui, poll);
                for control in ["<input", "<button", "<form"] {
                    assert!(!html.contains(control), "{control}: {html}");
                }
                for name in NAMES {
                    assert!(html.contains(name), "{name}: {html}");
                }
                assert_eq!(html.contains('%'), told, "{html}");
                assert!(text(&html).ends_with(said), "{html}");
            }
        });
    }

    /// On a phone, everything that is pressed is as big as a finger; and
    /// nothing written without spaces is wider than the card.
    #[test]
    fn on_a_phone_it_is_as_big_as_a_finger_and_nothing_overflows() {
        page(true, |ui| {
            let whole = || poll(Some([12, 8, 5]), 25, Some(1));
            let results = shown(ui, whole());
            ui.voting.changing.update(|all| {
                all.insert(POST);
            });
            let ballot = shown(ui, whole());
            for (html, pressed) in [(&results, 1), (&ballot, 2)] {
                let buttons = open_tags(html, "<button");
                assert_eq!(buttons.len(), pressed, "{html}");
                for button in buttons {
                    assert!(has_class(button, "max-sm:h-11"), "{button}");
                }
                // The question and each option.
                let wraps = open_tags(html, "[overflow-wrap:anywhere]");
                assert_eq!(wraps.len(), 4, "{html}");
            }
            let options = open_tags(&ballot, "<label");
            assert_eq!(options.len(), 3, "{ballot}");
            for option in options {
                assert!(has_class(option, "min-h-11"), "{option}");
            }
        });
    }

    /// The feed is read again while it is being voted: the card of before
    /// loses what it owns while it is still on the page, and still reads what
    /// changes there.
    #[test]
    fn a_card_left_by_a_refresh_still_reads_what_changes() {
        page(true, |ui| {
            let (poll, voting) = (poll(Some([12, 8, 5]), 25, Some(1)), ui.voting);
            let card = Owner::current().unwrap().child();
            let left =
                card.with(|| view! { <Poll post=POST poll ui=voting votes=true/> }.into_any());
            card.cleanup();
            voting.changing.update(|all| {
                all.insert(POST);
            });
            voting.choose(POST, id(2));
            let html = left.to_html();
            assert_eq!(marked(&html), [false, true, false]);
            assert!(!disabled(&html, "Guardar voto"), "{html}");
        });
    }
}

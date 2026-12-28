//! The reactions of a card, in the Muro and in Noticias (T7 of
//! `odd/tasks/muro-interaccion.md`; after
//! `design/muro-interaccion/02-reacciones-y-respuestas.html`): a counter per
//! emoji, which sets that one or removes it when it is the viewer's, and the
//! button that opens the picker with the six ([`Reaction`]). One per person:
//! another one replaces it, which is the server's doing
//! ([`crate::comms::toggle_reaction`]).
//!
//! The page holds [`ReactUi`], which picker is open and how it went, outside
//! the feed: a re-fetch rebuilds the cards that changed, and nothing here is
//! of a card that is gone. When the feed cannot be read again after reacting,
//! the reaction goes on screen all the same ([`ReactUi::take_unread`]).

use std::sync::Arc;

use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;
use uuid::Uuid;

use super::delete::DeleteUi;
use super::focus::{focus, opens_over};
use super::refusal::why;
use super::target::Target;
use crate::comms::{toggle_reaction, PostView, Reaction, ReactionCount};
use crate::ui::{Icon, IconName};

/// The open picker and how the last reaction went.
#[derive(Clone, Copy)]
pub(crate) struct ReactUi {
    /// The publication whose picker is open.
    picking: RwSignal<Option<Uuid>>,
    /// Whether it opened over its button: there was no room under it.
    over: RwSignal<bool>,
    /// The one the picker names: that under the pointer or with the focus;
    /// as it opens, the viewer's.
    named: RwSignal<Option<Reaction>>,
    /// The publication whose last reaction did not go through, and why.
    failed: RwSignal<Option<(Uuid, String)>>,
    /// Those the feed does not say yet, in either [`Stage`]: until it does,
    /// another press on their publications is nothing.
    pending: RwSignal<Vec<Reacted>>,
    /// Whether the last thing pressed was an emoji of the picker, which
    /// closed it ([`Self::swallows`]).
    picked: RwSignal<bool>,
    /// Re-reads the feed and says what happened.
    page: DeleteUi,
}

/// What the viewer did to a publication.
#[derive(Clone, Copy)]
pub(super) struct Reacted {
    post: Uuid,
    /// The emoji they pressed.
    pressed: Reaction,
    /// Their reaction since; none when they removed it.
    now: Option<Reaction>,
    stage: Stage,
}

/// How far a reaction that the feed does not say yet has got.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// Asked of the server, which has not answered.
    OnItsWay,
    /// Saved by the server; the feed was not read again since.
    SavedNotRead,
}

impl Reacted {
    /// Puts it in its place among `posts`; nothing when it is not there.
    pub fn write_in(self, posts: &mut [PostView]) {
        let Some(post) = posts.iter_mut().find(|post| post.id == self.post) else {
            return;
        };
        let before = std::mem::replace(&mut post.my_reaction, self.now);
        let count = |kind| {
            let of = post.reactions.iter().find(|of| of.kind == kind);
            of.map_or(0, |of| of.count) + i64::from(self.now == Some(kind))
                - i64::from(before == Some(kind))
        };
        post.reactions = Reaction::ALL
            .into_iter()
            .map(|kind| ReactionCount {
                kind,
                count: count(kind),
            })
            .filter(|of| of.count > 0)
            .collect();
    }
}

impl ReactUi {
    /// Nothing open, on the page of `page`.
    pub fn new(page: DeleteUi) -> Self {
        let ui = Self {
            picking: RwSignal::new(None),
            over: RwSignal::new(false),
            named: RwSignal::new(None),
            failed: RwSignal::new(None),
            pending: RwSignal::new(Vec::new()),
            picked: RwSignal::new(false),
            page,
        };
        ui.close_on_outside_click();
        ui
    }

    /// Closes the picker: something else opens.
    pub(super) fn close(self) {
        self.picking.set(None);
    }

    fn is_picking(self, post: Uuid) -> bool {
        self.picking.get() == Some(post)
    }

    /// Opens the picker of `post`, to which the viewer reacted with `mine`,
    /// or closes it. Whether it is open.
    fn toggle(self, post: Uuid, mine: Option<Reaction>) -> bool {
        let opens = self.picking.get_untracked() != Some(post);
        self.named.set(mine);
        self.picking.set(opens.then_some(post));
        opens
    }

    /// The button of the picker of `post`: opens it on the side where it
    /// fits, with the focus in the viewer's, or in the first one, or closes
    /// it.
    fn press(self, post: Uuid, mine: Option<Reaction>) {
        self.over.set(opens_over(&group_id(post), PICKER_HEIGHT));
        if !self.toggle(post, mine) {
            return;
        }
        // Once it is in the card.
        request_animation_frame(move || {
            focus(&option_id(post, mine.unwrap_or(Reaction::ALL[0])));
            // It says what to do until the reader moves in it.
            let _ = self.named.try_set(mine);
        });
    }

    /// Closes the picker on a press outside the reactions of its card.
    /// Installed from an effect, so it only runs in the browser.
    fn close_on_outside_click(self) {
        Effect::new(move |_| {
            let handle = window_event_listener(leptos::ev::pointerdown, move |ev| {
                let Some(post) = self.picking.get_untracked() else {
                    return;
                };
                let inside = ev
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    .and_then(|target| target.closest(&format!("#{}", group_id(post))).ok())
                    .flatten();
                if inside.is_none() {
                    self.picking.set(None);
                }
            });
            on_cleanup(move || handle.remove());
        });
    }

    /// Reacts to `post` with `kind`, or stops when it is theirs, as `mine`
    /// says.
    fn react(self, post: Arc<Target>, kind: Reaction, mine: Option<Reaction>) {
        self.picking.set(None);
        if !self.begins(post.id(), kind, mine) {
            return;
        }
        leptos::task::spawn_local(async move {
            let result = toggle_reaction(post.id().to_string(), kind.key().to_owned()).await;
            // The page may be gone when the answer arrives.
            if self.failed.try_get_untracked().is_some() {
                self.answered(&post, result);
            }
        });
    }

    /// Whether a press on `kind` in the card of `post`, which says `mine`, is
    /// to be asked: not while the one before it is not on screen yet.
    fn begins(self, post: Uuid, kind: Reaction, mine: Option<Reaction>) -> bool {
        if self
            .pending
            .with_untracked(|all| all.iter().any(|one| one.post == post))
        {
            return false;
        }
        self.failed.set(None);
        self.pending.update(|all| {
            all.push(Reacted {
                post,
                pressed: kind,
                now: (mine != Some(kind)).then_some(kind),
                stage: Stage::OnItsWay,
            });
        });
        true
    }

    /// Takes the answer to reacting to `post`.
    fn answered(self, post: &Target, result: Result<(), ServerFnError>) {
        let id = post.id();
        match result {
            Ok(()) => {
                let mut from = None;
                self.pending.update(|all| {
                    for one in all.iter_mut().filter(|one| one.post == id) {
                        one.stage = Stage::SavedNotRead;
                        from = Some(counter_id(id, one.pressed));
                    }
                });
                self.page.awaits_in(id, button_id(id), from);
                self.page.reload();
            }
            Err(err) => {
                self.pending.update(|all| all.retain(|one| one.post != id));
                if post.is_gone(&err) {
                    self.page.gone(post, true);
                } else {
                    self.failed.set(Some((id, why(&err))));
                }
            }
        }
    }

    /// For every press on the page, before what is under it gets it: the
    /// second one of a double click on an emoji does not reach it, nor gives
    /// it the focus.
    pub(crate) fn on_press(self, ev: &web_sys::MouseEvent) {
        if self.swallows(ev.detail()) {
            ev.prevent_default();
            ev.stop_propagation();
        }
    }

    /// Whether a press, the `clicks`-th in a row in its place, is nothing:
    /// the first one was on an emoji, and closed the picker.
    fn swallows(self, clicks: i32) -> bool {
        if clicks <= 1 {
            self.picked.set(false);
        }
        self.picked.get_untracked()
    }

    /// The feed was read again: it has every one saved.
    pub(super) fn read(self) {
        self.pending
            .update(|all| all.retain(|one| one.stage == Stage::OnItsWay));
    }

    /// The feed could not be read again: takes those saved since it was,
    /// once, for its cards to be built with them.
    pub(super) fn take_unread(self) -> Vec<Reacted> {
        let (saved, sent) = self
            .pending
            .get_untracked()
            .into_iter()
            .partition(|one| one.stage == Stage::SavedNotRead);
        self.pending.set(sent);
        saved
    }
}

/// Id of the counters, the button and the picker of `post`.
fn group_id(post: Uuid) -> String {
    format!("post-{post}-reacciones")
}

/// Id of the button that opens the picker of `post`.
fn button_id(post: Uuid) -> String {
    format!("post-{post}-reaccionar")
}

/// Id of the counter of `kind` of `post`.
fn counter_id(post: Uuid, kind: Reaction) -> String {
    format!("{}-{}", group_id(post), kind.key())
}

/// Id of `kind` in the picker of `post`.
fn option_id(post: Uuid, kind: Reaction) -> String {
    format!("post-{post}-reaccion-{}", kind.key())
}

/// Where `key` moves the focus from `kind` in the picker, going round.
fn moved(key: &str, kind: Reaction) -> Option<Reaction> {
    let all = Reaction::ALL;
    let at = all.iter().position(|other| *other == kind)?;
    let to = match key {
        "ArrowRight" | "ArrowDown" => at + 1,
        "ArrowLeft" | "ArrowUp" => at + all.len() - 1,
        "Home" => 0,
        "End" => all.len() - 1,
        _ => return None,
    };
    Some(all[to % all.len()])
}

/// "1 reacción", "N reacciones".
fn total_label(count: i64) -> String {
    if count == 1 {
        "1 reacción".to_string()
    } else {
        format!("{count} reacciones")
    }
}

fn pressed(yes: bool) -> &'static str {
    if yes {
        "true"
    } else {
        "false"
    }
}

/// How tall the picker is, with the space between it and its button, in
/// pixels.
const PICKER_HEIGHT: f64 = 84.0;

/// A counter or the button: a pill, as big as a finger on a phone.
const PILL: &str = "inline-flex h-8 min-w-8 items-center justify-center gap-1.5 rounded-pill \
    border px-2.5 text-sm font-semibold tabular-nums max-sm:h-11 max-sm:min-w-11";

/// What is pressed, with the focus ring of the kit.
const PRESSABLE: &str = "transition-colors focus-visible:outline-2 \
    focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// The counters of `post`, one per emoji it has, and the button with its
/// picker; the counters alone for who does not react. At the end of the row,
/// `children`.
#[component]
pub(super) fn Reactions(
    post: PostView,
    ui: ReactUi,
    /// Whether the viewer reacts.
    reacts: bool,
    children: Children,
) -> impl IntoView {
    let id = post.id;
    let mine = post.my_reaction;
    let total = total_label(post.reaction_count());
    let counts = post.reactions.clone();
    if !reacts {
        // Without any, it is the row of `children` only.
        let any = !counts.is_empty();
        return view! {
            <div
                role=any.then_some("group")
                aria-label=any.then_some(total)
                class="flex flex-wrap items-center gap-2"
            >
                {counts
                    .into_iter()
                    .map(|of| {
                        let name = of.kind.label();
                        view! {
                            <span
                                role="img"
                                aria-label=format!("{name}, {}", of.count)
                                title=name
                                class=format!("{PILL} border-line-strong text-ink-muted")
                            >
                                <span aria-hidden="true">{of.kind.emoji()}</span>
                                <span aria-hidden="true">{of.count}</span>
                            </span>
                        }
                    })
                    .collect_view()}
                {children()}
            </div>
        }
        .into_any();
    }
    let item = Arc::new(Target::from(post));
    let of_counters = item.clone();
    let none = counts.is_empty();
    let button_label = match mine {
        Some(kind) => format!("Cambiar tu reacción, {}", kind.label()),
        None => "Reaccionar".to_string(),
    };
    // Only that of this card closes, not whatever it is in.
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" && ui.picking.get_untracked() == Some(id) {
            ev.prevent_default();
            ev.stop_propagation();
            ui.picking.set(None);
            focus(&button_id(id));
        }
    };
    view! {
        <div
            id=group_id(id)
            role="group"
            aria-label=total
            class="relative flex flex-wrap items-center gap-2"
            on:keydown=on_keydown
        >
            {counts
                .into_iter()
                .map(|of| {
                    let (kind, name) = (of.kind, of.kind.label());
                    let own = mine == Some(kind);
                    let label = if own {
                        format!("{name}, {}. Es tu reacción: tocá para quitarla", of.count)
                    } else {
                        format!("{name}, {}", of.count)
                    };
                    let colors = if own {
                        "border-brand-600 bg-brand-50 text-brand-700"
                    } else {
                        "border-line-strong bg-surface text-ink-muted hover:bg-surface-muted"
                    };
                    let item = of_counters.clone();
                    view! {
                        <button
                            type="button"
                            id=counter_id(id, kind)
                            aria-pressed=pressed(own)
                            aria-label=label
                            title=name
                            class=format!("{PILL} {PRESSABLE} {colors}")
                            on:click=move |ev| {
                                // Of a double click, only the first.
                                if ev.detail() <= 1 {
                                    ui.react(item.clone(), kind, mine);
                                }
                            }
                        >
                            <span aria-hidden="true">{kind.emoji()}</span>
                            <span aria-hidden="true">{of.count}</span>
                        </button>
                    }
                })
                .collect_view()}
            <button
                type="button"
                id=button_id(id)
                aria-haspopup="true"
                aria-expanded=move || pressed(ui.is_picking(id))
                aria-label=button_label
                class=format!(
                    "{PILL} {PRESSABLE} border-line-strong bg-surface text-ink hover:bg-surface-muted aria-expanded:bg-surface-muted",
                )
                on:click=move |_| ui.press(id, mine)
            >
                <Icon name=IconName::SmilePlus size=16 class="shrink-0"/>
                {none.then(|| view! { <span aria-hidden="true">"Reaccionar"</span> })}
            </button>
            {children()}
            {move || ui.is_picking(id).then(|| view! { <Picker item=item.clone() mine ui/> })}
        </div>
        {move || {
            let failed = ui.failed.get().filter(|(of, _)| *of == id);
            failed.map(|(_, why)| view! {
                <p role="alert" class="mt-2 text-sm text-danger-fg">{why}</p>
            })
        }}
    }
    .into_any()
}

/// The six, under the button, or over it when they do not fit there, and the
/// name of the one being looked at. The arrows move the focus, Escape closes
/// and so does Tab. In a very narrow window they take two lines: it goes no
/// further than the sides of the card and of the page.
#[component]
fn Picker(item: Arc<Target>, mine: Option<Reaction>, ui: ReactUi) -> impl IntoView {
    let id = item.id();
    let side = if ui.over.get_untracked() {
        "bottom-full mb-1"
    } else {
        "top-full mt-1"
    };
    view! {
        <div
            role="group"
            aria-label="Elegí una reacción"
            class=format!(
                "absolute left-0 z-40 w-max max-w-[calc(100%+2rem)] rounded-card border border-line bg-surface px-2 py-1.5 shadow-overlay {side}",
            )
        >
            <div class="flex flex-wrap">
                {Reaction::ALL
                    .into_iter()
                    .map(|kind| {
                        let own = mine == Some(kind);
                        let colors = if own {
                            "border-brand-600 bg-brand-50"
                        } else {
                            "border-transparent hover:bg-surface-muted focus-visible:bg-surface-muted"
                        };
                        let item = item.clone();
                        view! {
                            <button
                                type="button"
                                id=option_id(id, kind)
                                tabindex="-1"
                                aria-label=kind.label()
                                title=kind.label()
                                aria-pressed=pressed(own)
                                class=format!(
                                    "inline-flex size-11 shrink-0 items-center justify-center rounded-pill border-2 text-2xl leading-none {PRESSABLE} {colors}",
                                )
                                on:click=move |_| {
                                    ui.picked.set(true);
                                    focus(&button_id(id));
                                    ui.react(item.clone(), kind, mine);
                                }
                                on:focus=move |_| ui.named.set(Some(kind))
                                on:mouseenter=move |_| ui.named.set(Some(kind))
                                on:keydown=move |ev| {
                                    let key = ev.key();
                                    if key == "Tab" {
                                        ui.picking.set(None);
                                    } else if let Some(to) = moved(&key, kind) {
                                        ev.prevent_default();
                                        focus(&option_id(id, to));
                                    }
                                }
                            >
                                <span aria-hidden="true">{kind.emoji()}</span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <p
                aria-hidden="true"
                class="pt-0.5 pb-1 text-center text-xs font-semibold text-ink-muted"
            >
                {move || ui.named.get().map_or("Elegí una reacción", Reaction::label)}
            </p>
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{FeedPage, ReactionCount, Thread, NOT_FOUND};
    use crate::muro::feed::{Feed, FeedUi};
    use crate::muro::focus::{Focus, Held};
    use crate::segments::audience::AudienceLabel;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    /// A publication with 14 👍 and 9 👏, one of them the viewer's when it is
    /// `mine`.
    fn post(n: u128, kind: &str, mine: Option<Reaction>) -> PostView {
        PostView {
            id: Uuid::from_u128(n),
            kind: kind.into(),
            title: None,
            body: "Hola".into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: AudienceLabel::Everyone,
            own: false,
            editable: false,
            pinned: false,
            created_label: "hoy".into(),
            edited: false,
            reactions: [(Reaction::Like, 14), (Reaction::Clap, 9)]
                .map(|(kind, count)| ReactionCount { kind, count })
                .into(),
            my_reaction: mine,
            comment_count: 0,
            views: 0,
            readers: false,
            unseen: false,
            poll: None,
            comments: Thread::default(),
        }
    }

    /// The page with those `posts`, as `ui` has it.
    fn feed(ui: FeedUi, posts: &[PostView]) -> String {
        let page = FeedPage {
            rows: posts.to_vec(),
            total: posts.len() as u64,
            next: None,
        };
        let html = view! { <Feed page ui/> }.to_html();
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        html
    }

    /// The page state of who reacts.
    fn page(news: bool) -> FeedUi {
        let mut ui = FeedUi::new(news, RwSignal::new(0));
        ui.reacts = true;
        ui
    }

    /// What the picker offers in `html`: the name of each and whether it is
    /// pressed.
    fn options(html: &str) -> Vec<(&str, &str)> {
        open_tags(html, "-reaccion-")
            .into_iter()
            .map(|tag| {
                assert!(tag.starts_with("<button"), "{tag}");
                assert!(has_class(tag, "size-11"), "{tag}");
                let of = |name| attr(tag, name).unwrap();
                (of("aria-label"), of("aria-pressed"))
            })
            .collect()
    }

    const NAMES: [&str; 6] = [
        "Me gusta",
        "Me encanta",
        "Aplausos",
        "Festejo",
        "Me divierte",
        "Me asombra",
    ];

    /// The picker of one card, in the wall and in the news: the six with
    /// their names, the viewer's pressed, and the card built again by a
    /// re-fetch keeps it open.
    #[test]
    fn the_button_opens_the_six_in_its_card() {
        for (kind, mine, says) in [
            ("post", None, "Elegí una reacción"),
            ("news", Some(Reaction::Clap), "Aplausos"),
        ] {
            Owner::new().with(|| {
                let ui = page(kind == "news");
                let posts = [post(7, kind, mine), post(8, kind, None)];
                let (it, other) = (posts[0].id, posts[1].id);
                assert_eq!(options(&feed(ui, &posts)), []);

                ui.reacting.toggle(it, mine);
                for _ in 0..2 {
                    let html = feed(ui, &posts);
                    let expected = NAMES.map(|name| {
                        let own = mine.is_some_and(|mine| mine.label() == name);
                        (name, if own { "true" } else { "false" })
                    });
                    assert_eq!(options(&html), expected, "{kind}");
                    for emoji in ["👍", "❤️", "👏", "🎉", "😂", "😮"] {
                        let shown = format!(r#"<span aria-hidden="true">{emoji}</span>"#);
                        assert!(html.contains(&shown), "{emoji}: {html}");
                    }
                    let group = open_tags(&html, r#"aria-label="Elegí una reacción""#);
                    assert_eq!(group.len(), 1, "{html}");
                    assert_eq!(attr(group[0], "role"), Some("group"));
                    assert!(html.contains(&format!(">{says}</p>")), "{html}");
                    for (post, open) in [(it, "true"), (other, "false")] {
                        let button = open_tags(&html, &button_id(post))[0];
                        assert_eq!(attr(button, "aria-expanded"), Some(open), "{button}");
                        assert!(has_class(button, "max-sm:h-11"), "{button}");
                        assert!(has_class(button, "max-sm:min-w-11"), "{button}");
                    }
                }
                // One at a time, and the button closes it.
                ui.reacting.toggle(other, None);
                let html = feed(ui, &posts);
                assert_eq!(options(&html).len(), 6);
                assert!(html.contains(&option_id(other, Reaction::Wow)), "{html}");
                ui.reacting.toggle(other, None);
                assert_eq!(options(&feed(ui, &posts)), []);
            });
        }
    }

    /// It opens under its button, or over it when it does not fit there, and
    /// never goes out of the window by its side.
    #[test]
    fn the_picker_opens_where_it_fits() {
        Owner::new().with(|| {
            let ui = page(false);
            let posts = [post(7, "post", None)];
            ui.reacting.toggle(posts[0].id, None);
            for (over, sides) in [
                (false, ["top-full", "mt-1"]),
                (true, ["bottom-full", "mb-1"]),
            ] {
                ui.reacting.over.set(over);
                let html = feed(ui, &posts);
                let picker = open_tags(&html, r#"aria-label="Elegí una reacción""#)[0];
                for class in ["left-0", "max-w-[calc(100%+2rem)]"].iter().chain(&sides) {
                    assert!(has_class(picker, class), "{class}: {picker}");
                }
                assert_eq!(picker.matches("-full").count(), 1, "{picker}");
            }
        });
    }

    /// Of a double click on an emoji, the second one finds the picker closed:
    /// what is under it gets nothing. The next press does.
    #[test]
    fn a_double_click_on_an_emoji_does_not_reach_what_is_under_it() {
        Owner::new().with(|| {
            let ui = page(false).reacting;
            assert!(!ui.swallows(1) && !ui.swallows(2), "of anything else");
            ui.picked.set(true);
            assert!(ui.swallows(2) && ui.swallows(2) && ui.swallows(3));
            for pressed in [1, 0] {
                ui.picked.set(true);
                assert!(!ui.swallows(pressed), "{pressed}");
                assert!(!ui.swallows(2), "a double click there");
            }
        });
    }

    /// The arrows go round the six; Home and End, to the ends.
    #[test]
    fn the_arrows_move_in_the_picker() {
        use Reaction::{Clap, Laugh, Like, Love, Wow};
        for (key, from, to) in [
            ("ArrowRight", Like, Some(Love)),
            ("ArrowRight", Wow, Some(Like)),
            ("ArrowDown", Love, Some(Clap)),
            ("ArrowLeft", Like, Some(Wow)),
            ("ArrowUp", Wow, Some(Laugh)),
            ("Home", Laugh, Some(Like)),
            ("End", Love, Some(Wow)),
            ("Enter", Love, None),
            ("a", Love, None),
        ] {
            assert_eq!(moved(key, from), to, "{key}");
        }
    }

    /// Saved, the feed is read again once and the button of the card takes
    /// the focus; refused, its card says why and nothing is read; and one
    /// that was deleted leaves.
    #[test]
    fn what_follows_a_reaction() {
        Owner::new().with(|| {
            let ui = page(false);
            let posts = [post(7, "post", None), post(8, "post", None)];
            let item = Target::from(posts[0].clone());
            let read = || ui.deleting.refresh.get_untracked();

            assert!(ui.reacting.begins(item.id(), Reaction::Clap, None));
            ui.reacting.answered(&item, Ok(()));
            assert_eq!(read(), 1);
            // Pressed in its counter, which has the focus.
            let cards = posts.each_ref().map(|post| post.id);
            let counter = Held {
                id: Some(counter_id(item.id(), Reaction::Clap)),
                within: Vec::new(),
                selected: None,
            };
            let focus = ui.deleting.settled(&cards, &cards, Some(counter));
            assert_eq!(focus, Some(Focus::Goes(button_id(item.id()))));
            assert!(!feed(ui, &posts).contains(r#"role="alert""#));

            let refused = Err(ServerFnError::new("Sin conexión."));
            ui.reacting.answered(&item, refused);
            assert_eq!(read(), 1);
            let html = feed(ui, &posts);
            assert_eq!(html.matches(">Sin conexión.</p>").count(), 1, "{html}");
            let (said, next) = (
                html.find("Sin conexión."),
                html.find(&posts[1].id.to_string()),
            );
            assert!(said < next, "in its card: {html}");

            let gone = Err(ServerFnError::new(NOT_FOUND));
            ui.reacting.answered(&item, gone);
            assert_eq!(read(), 2);
            // Its card does not come back.
            let title = Some(crate::muro::delete::TITLE_ID);
            assert_eq!(ui.deleting.focused(&[]).as_deref(), title);
        });
    }

    /// Without a connection, the card says it in Spanish, in the wall and in
    /// the news.
    #[test]
    fn a_reaction_without_a_connection_says_so_in_its_card() {
        for kind in ["post", "news"] {
            Owner::new().with(|| {
                let ui = page(kind == "news");
                let posts = [post(7, kind, None), post(8, kind, None)];
                let unreached = ServerFnError::Request("TypeError: Failed to fetch".into());
                ui.reacting
                    .answered(&posts[1].clone().into(), Err(unreached));
                let html = feed(ui, &posts);
                let said = ">No pudimos conectarnos. Revisá tu conexión y volvé a intentar.</p>";
                assert_eq!(html.matches(said).count(), 1, "{kind}: {html}");
                let card = html.find(&posts[1].id.to_string());
                assert!(card < html.find(said), "in its card: {html}");
                assert!(!html.contains("fetch"), "{kind}: {html}");
            });
        }
    }

    /// Saved, but the feed cannot be read again: the card has the reaction,
    /// as the server left it, so the same emoji again is not a surprise.
    #[test]
    fn one_saved_is_on_screen_though_the_feed_cannot_be_read_again() {
        use Reaction::{Clap, Like, Love, Party};
        for (mine, pressed, now, counts) in [
            (None, Like, Some(Like), vec![(Like, 15), (Clap, 9)]),
            (
                None,
                Love,
                Some(Love),
                vec![(Like, 14), (Love, 1), (Clap, 9)],
            ),
            (Some(Clap), Clap, None, vec![(Like, 14), (Clap, 8)]),
            (Some(Clap), Like, Some(Like), vec![(Like, 15), (Clap, 8)]),
        ] {
            Owner::new().with(|| {
                let ui = page(false);
                let posts = [post(8, "post", None), post(7, "post", mine)];
                feed(ui, &posts);
                assert!(ui.reacting.begins(posts[1].id, pressed, mine));
                ui.reacting.answered(&posts[1].clone().into(), Ok(()));
                let refused = || Err(ServerFnError::new("Sin conexión"));
                ui.pages.answered(1, refused());
                let shown = ui.pages.on_screen().expect("with what was saved").rows;
                let told = |post: &PostView| {
                    let all = post.reactions.iter().map(|of| (of.kind, of.count));
                    (post.my_reaction, all.collect::<Vec<_>>())
                };
                assert_eq!(told(&shown[0]), told(&posts[0]), "the other one");
                assert_eq!(told(&shown[1]), (now, counts), "{mine:?} {pressed:?}");

                // Once: asked again without luck, it is not counted twice.
                feed(ui, &shown);
                ui.deleting.refresh.set(2);
                ui.pages.answered(2, refused());
                let again = ui.pages.on_screen().unwrap().rows;
                assert_eq!(told(&again[1]), told(&shown[1]));
                // And the card can be pressed.
                assert!(ui.reacting.begins(posts[1].id, Party, now));
            });
        }
    }

    /// The last one of somebody leaves no counter.
    #[test]
    fn a_reaction_removed_leaves_no_empty_counter() {
        let mut alone = post(7, "post", Some(Reaction::Love));
        alone.reactions = vec![ReactionCount {
            kind: Reaction::Love,
            count: 1,
        }];
        let mut posts = [alone];
        let removed = Reacted {
            post: posts[0].id,
            pressed: Reaction::Love,
            now: None,
            stage: Stage::SavedNotRead,
        };
        removed.write_in(&mut posts);
        assert_eq!(posts[0].reactions, []);
        assert_eq!(posts[0].my_reaction, None);
    }

    /// A second press before the first one is on screen is nothing: neither
    /// while it is on its way nor until the feed says it. Refused, or read,
    /// it can be pressed again; the other cards always.
    #[test]
    fn a_second_press_before_the_first_is_on_screen_is_nothing() {
        use Reaction::{Like, Love};
        Owner::new().with(|| {
            let ui = page(false);
            let posts = [post(7, "post", None), post(8, "post", None)];
            let (it, other) = (posts[0].id, posts[1].id);
            let item = Target::from(posts[0].clone());
            let reacting = ui.reacting;
            assert!(reacting.begins(it, Like, None));
            assert!(!reacting.begins(it, Like, None), "on its way");
            assert!(!reacting.begins(it, Love, None));
            assert!(reacting.begins(other, Like, None));

            reacting.answered(&item, Err(ServerFnError::new("Probá de nuevo.")));
            assert!(feed(ui, &posts).contains("Probá de nuevo."));
            assert!(reacting.begins(it, Like, None), "refused");
            assert!(!feed(ui, &posts).contains("Probá de nuevo."));

            reacting.answered(&item, Ok(()));
            assert!(!reacting.begins(it, Like, None), "not on screen yet");
            let read = FeedPage {
                rows: posts.to_vec(),
                total: 2,
                next: None,
            };
            ui.pages.answered(1, Ok(read));
            assert!(reacting.begins(it, Like, Some(Like)));
            assert!(!reacting.begins(other, Like, None), "still on its way");
        });
    }
}

//! The wall feed: the pinned-posts card and one card per post, with its
//! menu ([`super::delete`]), its editor ([`super::edit`]), its reactions
//! ([`super::reactions`]), how many viewed it ([`super::readers`]) and the
//! comments ([`super::comment`]). Noticias has the same card ([`PostCard`])
//! and state ([`FeedUi`]), in its own list.

use std::collections::HashSet;

use leptos::prelude::*;
use uuid::Uuid;

use super::comment::{CommentForm, CommentList, CommentUi};
use super::delete::{actions_menu, DeleteUi};
use super::edit::{EditUi, PostEditor};
use super::pages::{FeedEnd, Pages};
use super::poll::{Poll, PollUi};
use super::reactions::{ReactUi, Reactions};
use super::readers::{ReadersUi, SeenBy};
use super::seen::SeenUi;
use super::target::{card_id, comments_button_id, Target};
use crate::comms::{FeedPage, PostView};
use crate::ui::{Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, EmptyState};
use crate::ui::{Icon, IconName};

/// Bodies longer than this (characters) or than [`LONG_LINES`] lines are
/// clamped with a "Ver más" toggle.
const LONG_CHARS: usize = 280;
const LONG_LINES: usize = 5;

/// Page-level feed state: which posts have their comments open or their
/// body expanded, and whether the pinned card shows every pinned post (all
/// kept across re-fetches; the first and the last are those of the editor,
/// which opens them to be seen). Of the Muro or of Noticias.
#[derive(Clone, Copy)]
pub(crate) struct FeedUi {
    /// The feed read again, and how far down it is loaded.
    pub pages: Pages,
    pub open_comments: RwSignal<HashSet<Uuid>>,
    pub expanded: RwSignal<HashSet<Uuid>>,
    pub show_all_pinned: RwSignal<bool>,
    /// Whether the viewer reacts, comments and votes
    /// (`comunicacion.reaccionar_y_comentar`, as the shell brought it).
    pub reacts: bool,
    /// The post or the comment being deleted.
    pub deleting: DeleteUi,
    /// The post or the comment being edited, and what is written of it.
    pub editing: EditUi,
    /// The open picker of reactions, and how the last one went.
    pub reacting: ReactUi,
    /// The comments written and not sent.
    pub commenting: CommentUi,
    /// The options chosen and not sent, and the votes being changed.
    pub voting: PollUi,
    /// What was on screen since the page was opened.
    pub seen: SeenUi,
    /// The open list of who viewed a post.
    pub readers: ReadersUi,
}

impl FeedUi {
    /// Everything collapsed, of Noticias (`news`) or of the Muro; `refresh`
    /// re-fetches the feed.
    pub fn new(news: bool, refresh: RwSignal<i64>) -> Self {
        let deleting = DeleteUi::new(refresh);
        let editing = EditUi::new(deleting);
        let reacting = ReactUi::new(deleting);
        let commenting = CommentUi::new(deleting);
        let voting = PollUi::new(deleting);
        Self {
            pages: Pages::new(news, deleting, editing, reacting, commenting, voting),
            open_comments: editing.open_comments,
            expanded: RwSignal::new(HashSet::new()),
            show_all_pinned: editing.show_all_pinned,
            reacts: crate::permissions::held().has(crate::permissions::Permission::WallReact),
            deleting,
            editing,
            reacting,
            commenting,
            voting,
            seen: SeenUi::new(),
            readers: ReadersUi::new(deleting),
        }
    }
}

/// Whether a body is long enough to clamp.
fn is_long(body: &str) -> bool {
    body.chars().count() > LONG_CHARS || body.lines().count() > LONG_LINES
}

/// Adds or removes `id` from a set signal.
fn toggle(set: RwSignal<HashSet<Uuid>>, id: Uuid) {
    set.update(|set| {
        if !set.remove(&id) {
            set.insert(id);
        }
    });
}

/// "1 comentario", "N comentarios".
fn comments_label(count: i64) -> String {
    if count == 1 {
        "1 comentario".to_string()
    } else {
        format!("{count} comentarios")
    }
}

/// The pinned card (when any post is pinned), the rest of `page` and those
/// «Cargar más» adds; read again, it changes in its place
/// ([`super::pages`]).
#[component]
pub(super) fn Feed(page: FeedPage, ui: FeedUi) -> impl IntoView {
    let listing = ui.pages.show(page);
    let rows = move |pinned: bool| {
        let mut rows = listing.rows();
        rows.retain(|post| post.pinned == pinned);
        rows
    };
    let posts = Signal::derive(move || rows(true));
    let any = Memo::new(move |_| listing.any(|_| true));
    let any_pinned = Memo::new(move |_| listing.any(|post| post.pinned));
    view! {
        {move || any_pinned.get().then(|| view! { <PinnedCard posts ui/> })}
        <section data-muro="feed" aria-label="Publicaciones" class="flex flex-col">
            {move || if !any.get() {
                view! {
                    <div class="mt-4 rounded-card border border-line bg-surface">
                        <EmptyState
                            icon=IconName::Newspaper
                            title="Todavía no hay publicaciones"
                            description="Compartí la primera con tu comunidad."
                        />
                    </div>
                }
                .into_any()
            } else {
                view! {
                    <For each=move || rows(false) key=move |post| ui.pages.key(post.id) let:post>
                        <PostCard post ui class="mt-4"/>
                    </For>
                }
                .into_any()
            }}
        </section>
        <FeedEnd listing/>
    }
}

/// "Publicaciones fijadas": count badge, the first pinned post and "Ver
/// todas" to expand the rest (only when there are more; the choice lives
/// in `ui`).
#[component]
fn PinnedCard(#[prop(into)] posts: Signal<Vec<PostView>>, ui: FeedUi) -> impl IntoView {
    // Not in the arena of this block, which leaves with the last one pinned.
    let count = ArcMemo::new(move |_| posts.with(Vec::len));
    let badge = {
        let count = count.clone();
        move || match count.get() {
            1 => "1 fijada".to_string(),
            count => format!("{count} fijadas"),
        }
    };
    let has_more = ArcMemo::new({
        let count = count.clone();
        move |_| count.get() > 1
    });
    let has_rest = has_more.clone();
    let show_all = ui.show_all_pinned;
    let first = move || posts.get().into_iter().take(1);
    let rest = move || posts.get().into_iter().skip(1);
    let key = move |post: &PostView| ui.pages.key(post.id);

    view! {
        <section
            data-muro="pinned"
            aria-labelledby="muro-fijadas"
            class="mt-4 rounded-card border border-line bg-surface p-4"
        >
            <div class="flex min-h-11.5 items-center gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-canvas text-ink">
                    <Icon name=IconName::Pin/>
                </span>
                <h2 id="muro-fijadas" class="flex items-center gap-2 text-base font-semibold text-ink">
                    "Publicaciones fijadas"
                    <span
                        aria-label=badge
                        class="inline-flex h-5 min-w-5 items-center justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold text-on-brand tabular-nums"
                    >
                        {move || count.get()}
                    </span>
                </h2>
                {move || has_more.get().then(|| view! {
                    <Button
                        variant=ButtonVariant::Text
                        class="ml-auto max-sm:h-11"
                        attr:data-muro="ver-todas"
                        attr:aria-expanded=move || if show_all.get() { "true" } else { "false" }
                        attr:aria-controls="muro-fijadas-resto"
                        on:click=move |_| show_all.update(|all| *all = !*all)
                    >
                        {move || if show_all.get() { "Ver menos" } else { "Ver todas" }}
                    </Button>
                })}
            </div>
            <For each=first key=key let:post>
                <PostCard post ui class="mt-4"/>
            </For>
            {move || has_rest.get().then(|| view! {
                <div id="muro-fijadas-resto" hidden=move || !show_all.get()>
                    <For each=rest key=key let:post>
                        <PostCard post ui class="mt-4"/>
                    </For>
                </div>
            })}
        </section>
    }
}

/// Whom a post is addressed to, under its author.
#[component]
pub(super) fn PostAudience(text: String) -> impl IntoView {
    view! {
        <p
            data-audience=""
            class="mt-1 flex items-start gap-1.5 text-xs leading-4.5 font-semibold text-ink-muted"
        >
            <Icon name=IconName::Users size=14 class="mt-0.5 shrink-0"/>
            <span class="min-w-0 [overflow-wrap:anywhere]">
                <span class="sr-only">"Audiencia. "</span>
                {text}
            </span>
        </p>
    }
}

/// One post, of the wall or of Noticias: author, date, audience and its
/// menu; the body (clamped when long) and its poll, or its editor; its
/// reactions and how many viewed it; the collapsible comments with their form. A news item has a
/// blue rule and, pinned, says so beside its date: it has no block of its
/// own.
#[component]
pub(crate) fn PostCard(
    post: PostView,
    ui: FeedUi,
    #[prop(optional, into)] class: String,
) -> impl IntoView {
    let id = post.id;
    let news = post.kind == "news";
    let rule = if news {
        "border-l-4 border-l-brand-600"
    } else {
        ""
    };
    let open = ui.editing.card(id);
    let editing = open.clone();
    let shown = post.clone();
    let viewed = post.clone();
    let card = ui.seen.follow(&post);
    let menu_of = Target::from(post.clone());
    let long = is_long(&post.body);
    let expanded = move || ui.expanded.with(|set| set.contains(&id));
    let comments_open = move || ui.open_comments.with(|set| set.contains(&id));
    let body_id = format!("post-{id}-cuerpo");
    let comments_id = format!("post-{id}-comentarios");
    let audience = post.audience.text();
    let comment_count = post.comment_count;
    let comments_controls = comments_id.clone();
    let comments_controls_count = comments_id.clone();

    view! {
        <article
            node_ref=card
            id=card_id(id)
            data-post=id.to_string()
            // It takes the focus when what had it is gone.
            tabindex="-1"
            class=format!(
                "rounded-card border border-line bg-surface focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 {rule} {class}",
            )
        >
            <div class="flex items-start gap-2 px-4 pt-4">
                <Avatar name=post.author_name.clone() size=AvatarSize::Md decorative=true/>
                <div class="min-w-0 flex-1">
                    <p class="text-base leading-5 font-semibold text-ink">{post.author_name.clone()}</p>
                    <p class="mt-0.5 text-sm text-ink-muted">
                        {post.dated()}
                        {(news && post.pinned).then(|| view! {
                            " · "
                            <span class="inline-flex items-center gap-1 whitespace-nowrap rounded-pill bg-brand-50 px-2.5 py-0.5 text-xs font-semibold text-brand-700">
                                <Icon name=IconName::Pin size=14 class="shrink-0"/>
                                <span>"Fijada"</span>
                            </span>
                        })}
                    </p>
                    <PostAudience text=audience/>
                </div>
                {move || (!open.get()).then(|| actions_menu(&menu_of, ui.deleting, ui.editing))}
            </div>
            {move || if editing.get() {
                view! { <div class="px-4 pt-4"><PostEditor ui=ui.editing/></div> }.into_any()
            } else {
                view! {
                    {shown.title.clone().map(|title| view! {
                        <h3 class="px-4 pt-4 text-base font-semibold text-ink">{title}</h3>
                    })}
                    // Only one with a poll may have none.
                    {(!shown.body.is_empty()).then(|| view! {
                        <p
                            id=body_id.clone()
                            class=move || {
                                if long && !expanded() {
                                    "line-clamp-5 whitespace-pre-line px-4 pt-4 text-base text-ink"
                                } else {
                                    "whitespace-pre-line px-4 pt-4 text-base text-ink"
                                }
                            }
                        >
                            {shown.body.clone()}
                        </p>
                    })}
                    {long.then(|| view! {
                        <div class="flex justify-end px-2 pt-1">
                            <Button
                                variant=ButtonVariant::Text
                                size=ButtonSize::Sm
                                class="max-sm:h-11"
                                attr:id=format!("post-{id}-ver-mas")
                                attr:data-muro="ver-mas"
                                attr:aria-expanded=move || if expanded() { "true" } else { "false" }
                                attr:aria-controls=body_id.clone()
                                on:click=move |_| toggle(ui.expanded, id)
                            >
                                {move || if expanded() { "Ver menos" } else { "Ver más" }}
                            </Button>
                        </div>
                    })}
                    {shown.poll.clone().map(|poll| view! {
                        <Poll post=id poll ui=ui.voting votes=ui.reacts/>
                    })}
                }
                .into_any()
            }}
            <div class="px-4 pt-3 pb-4">
                <Reactions post=post.clone() ui=ui.reacting reacts=ui.reacts>
                    <SeenBy post=viewed ui/>
                </Reactions>
                <div class="mt-3 flex items-center gap-2 border-t border-line pt-2">
                    {ui.reacts.then(|| view! {
                        <Button
                            variant=ButtonVariant::Text
                            class="max-sm:h-11"
                            attr:id=format!("post-{id}-comentar")
                            attr:aria-expanded=move || if comments_open() { "true" } else { "false" }
                            attr:aria-controls=comments_controls
                            on:click=move |_| toggle(ui.open_comments, id)
                        >
                            "Comentar"
                        </Button>
                    })}
                    <button
                        type="button"
                        id=comments_button_id(id)
                        data-muro="comentarios"
                        aria-expanded=move || if comments_open() { "true" } else { "false" }
                        aria-controls=comments_controls_count
                        on:click=move |_| toggle(ui.open_comments, id)
                        class="ml-auto inline-flex h-10 items-center rounded-control px-3 text-sm font-medium text-ink-muted transition-colors hover:bg-surface-muted hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 max-sm:h-11"
                    >
                        {comments_label(comment_count)}
                    </button>
                </div>
                <div id=comments_id hidden=move || !comments_open() class="mt-2 flex flex-col gap-3">
                    <CommentList
                        comments=post.comments
                        post=id
                        pinned=post.pinned
                        ui
                    />
                    {ui.reacts.then(|| view! {
                        <CommentForm post=id author=post.author_name ui=ui.commenting/>
                    })}
                </div>
            </div>
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::{CommentView, Thread};
    use crate::test_support::{attr, has_class, open_tags};

    fn pinned_post(body: &str) -> PostView {
        PostView {
            id: Uuid::new_v4(),
            kind: "post".into(),
            title: None,
            body: body.into(),
            author_name: "Paula Prueba".into(),
            author_department: None,
            audience_id: None,
            audience: crate::segments::audience::AudienceLabel::Everyone,
            own: false,
            editable: false,
            pinned: true,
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

    /// The card while its author edits it: the editor takes the place of the
    /// text, «Ver más» and the menu; the rest stays. The other cards, too.
    #[test]
    fn a_post_is_edited_in_its_card() {
        let mut post = pinned_post(&"Hola a todos. ".repeat(30));
        post.own = true;
        post.edited = true;
        let other = pinned_post("De otra persona");
        for open in [false, true] {
            let html = Owner::new().with(|| {
                let ui = FeedUi::new(false, RwSignal::new(0));
                if open {
                    ui.editing.open(post.clone());
                }
                view! { <PinnedCard posts=vec![post.clone(), other.clone()] ui/> }.to_html()
            });
            assert_eq!(
                crate::test_support::nesting_violations(&html),
                Vec::<String>::new()
            );
            assert_eq!(html.matches(">hoy · editada<").count(), 1, "{html}");
            assert_eq!(html.matches(">hoy<").count(), 1, "{html}");
            assert_eq!(html.contains("<textarea"), open, "{html}");
            assert_eq!(html.contains(r#"data-muro="ver-mas""#), !open, "{html}");
            let menus = open_tags(&html, r#"aria-haspopup="menu""#).len();
            assert_eq!(menus, usize::from(!open), "{html}");
            assert!(html.contains(">De otra persona<"), "{html}");
            assert_eq!(html.matches("0 comentarios").count(), 2, "{html}");
        }
    }

    /// A comment while its author edits it: the editor takes the place of its
    /// text and its menu; the others and the card stay.
    #[test]
    fn a_comment_is_edited_in_its_place() {
        let comment = |body: &str, own: bool| CommentView {
            id: Uuid::new_v4(),
            seq: 1,
            parent: None,
            author_name: if own { "Ana Ríos" } else { "Beto Soto" }.into(),
            body: body.into(),
            created_label: "hoy".into(),
            own,
            editable: own,
            edited: own,
            replies: Thread::default(),
        };
        let mut post = pinned_post("Hola a todos");
        post.comments.rows = vec![comment("Muy bien", true), comment("Gracias", false)];
        post.comment_count = 2;
        let render = |setup: &dyn Fn(FeedUi)| {
            let html = Owner::new().with(|| {
                let ui = FeedUi::new(false, RwSignal::new(0));
                setup(ui);
                view! { <PinnedCard posts=vec![post.clone()] ui/> }.to_html()
            });
            let violations = crate::test_support::nesting_violations(&html);
            assert_eq!(violations, Vec::<String>::new());
            assert!(html.contains(">Hola a todos<"), "{html}");
            assert!(html.contains(">Gracias<"), "{html}");
            assert!(html.contains("2 comentarios"), "{html}");
            html
        };
        let html = render(&|_| {});
        assert!(html.contains(">Muy bien<"), "{html}");
        assert!(html.contains(">hoy · editado<"), "{html}");
        assert_eq!(html.matches(">hoy<").count(), 2, "{html}");
        assert_eq!(open_tags(&html, r#"aria-haspopup="menu""#).len(), 1);
        assert!(!html.contains("<textarea"), "{html}");

        let edited = Target::Comment {
            comment: post.comments.rows[0].clone(),
            post: post.id,
            pinned: true,
        };
        let html = render(&|ui| ui.editing.open(edited.clone()));
        assert!(html.contains("Muy bien</textarea>"), "{html}");
        assert!(!html.contains("hoy · editado"), "{html}");
        assert_eq!(open_tags(&html, r#"aria-haspopup="menu""#).len(), 0);
        assert!(html.contains("Editar tu comentario"), "{html}");
        let text = open_tags(&html, "<textarea")[0];
        assert_eq!(attr(text, "maxlength"), Some("2000"), "{text}");
        let (save, cancel) = (">Guardar</button>", ">Cancelar</button>");
        let (save, cancel) = (html.find(save).unwrap(), html.find(cancel).unwrap());
        assert!(save < cancel, "{html}");
        // Its own words, not those of a publication.
        for other in ["Guardar cambios", "audiencia no se puede", "/ 2000"] {
            assert!(!html.contains(other), "{other}: {html}");
        }
    }

    /// Read again, the feed that is on the page changes in its place: the
    /// first publications come, one is not pinned any more and all leave.
    #[test]
    fn the_feed_on_the_page_changes_in_its_place() {
        const EMPTY: &str = "Todavía no hay publicaciones";
        let (one, two) = (pinned_post("fijada-uno"), pinned_post("fijada-dos"));
        let mut loose = pinned_post("fijada-dos");
        loose.pinned = false;
        let cases = [
            (vec![], vec![one.clone(), two.clone()], Some("2 fijadas"), 0),
            (
                vec![one.clone(), two],
                vec![one, loose.clone()],
                Some("1 fijada"),
                1,
            ),
            (vec![loose.clone()], vec![loose], None, 1),
            (vec![pinned_post("Otra")], vec![], None, 0),
        ];
        for (first, then, badge, below) in cases {
            Owner::new().with(|| {
                let page = |rows: Vec<PostView>| FeedPage {
                    total: rows.len() as u64,
                    rows,
                    next: None,
                };
                let refresh = RwSignal::new(0);
                let ui = FeedUi::new(false, refresh);
                let feed = view! { <Feed page=page(first) ui/> }.into_any();
                refresh.set(1);
                ui.pages.answered(1, Ok(page(then.clone())));
                let html = feed.to_html();
                assert_eq!(open_tags(&html, "data-post").len(), then.len(), "{html}");
                assert_eq!(html.contains(EMPTY), then.is_empty(), "{html}");
                let pinned = open_tags(&html, "-label=\"").into_iter();
                let pinned: Vec<_> = pinned
                    .filter_map(|tag| attr(tag, "aria-label"))
                    .filter(|label| label.contains("fijada"))
                    .collect();
                assert_eq!(pinned, Vec::from_iter(badge), "{html}");
                let at = html.find(r#"data-muro="feed""#).expect("the feed");
                assert_eq!(open_tags(&html[at..], "data-post").len(), below, "{html}");
            });
        }
    }

    /// On a phone, what shows more is as big as a finger; on a desktop, as
    /// the kit has it.
    #[test]
    fn what_shows_more_is_as_big_as_a_finger_on_a_phone() {
        let html = Owner::new().with(|| {
            let ui = FeedUi::new(false, RwSignal::new(0));
            let posts = vec![pinned_post(&"Hola. ".repeat(60)), pinned_post("Otra")];
            view! { <PinnedCard posts ui/> }.to_html()
        });
        for (what, desktop) in [("ver-mas", "h-8"), ("ver-todas", "h-10")] {
            let button = open_tags(&html, what)[0];
            assert!(has_class(button, desktop), "{button}");
            assert!(has_class(button, "max-sm:h-11"), "{button}");
        }
    }

    /// `aria-expanded` of "Ver todas" and whether the rest is hidden.
    fn ver_todas_state(ui: FeedUi, posts: Vec<PostView>) -> (String, bool) {
        let html = view! { <PinnedCard posts ui/> }.into_view().to_html();
        let toggle = open_tags(&html, r#"data-muro="ver-todas""#)[0];
        let rest = open_tags(&html, r#"id="muro-fijadas-resto""#)[0];
        (
            attr(toggle, "aria-expanded").unwrap().to_string(),
            rest.contains(" hidden"),
        )
    }

    #[test]
    fn ver_todas_state_lives_in_feed_ui_and_survives_a_refresh() {
        Owner::new().with(|| {
            let ui = FeedUi::new(false, RwSignal::new(0));
            let posts = vec![pinned_post("fijada-uno"), pinned_post("fijada-dos")];

            assert_eq!(
                ver_todas_state(ui, posts.clone()),
                ("false".to_string(), true),
                "collapsed by default"
            );
            // Expanded, then the feed re-fetches: the card remounts with
            // the new data and keeps the rest open.
            ui.show_all_pinned.set(true);
            assert_eq!(
                ver_todas_state(ui, posts),
                ("true".to_string(), false),
                "still expanded after the refresh"
            );
        });
    }
}

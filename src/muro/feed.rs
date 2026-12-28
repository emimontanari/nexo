//! The wall feed: the pinned-posts card and one card per post, with its
//! menu ([`super::delete`]), its editor ([`super::edit`]), the reaction
//! toggle and the comments ([`super::comment`]). Noticias has the same card
//! ([`PostCard`]) and state ([`FeedUi`]), in its own list.
//!
//! No stats button: posts have no such action in Nexo today (S5 of
//! `odd/tasks/muro-humand.md`).

use std::collections::HashSet;

use leptos::prelude::*;
use uuid::Uuid;

use super::comment::CommentList;
use super::delete::{actions_menu, DeleteUi};
use super::edit::{EditUi, PostEditor};
use super::pages::{FeedEnd, Pages};
use super::target::{comments_button_id, Target};
use crate::comms::{AddComment, FeedPage, PostView, ToggleReaction};
use crate::ui::{Avatar, AvatarSize, Button, ButtonSize, ButtonType, ButtonVariant, EmptyState};
use crate::ui::{Icon, IconName};

/// Bodies longer than this (characters) or than [`LONG_LINES`] lines are
/// clamped with a "Ver más" toggle.
const LONG_CHARS: usize = 280;
const LONG_LINES: usize = 5;

/// Page-level feed state: the refresh trigger, which posts have their
/// comments open or their body expanded, and whether the pinned card
/// shows every pinned post (all kept across re-fetches; the first and the
/// last are those of the editor, which opens them to be seen). Of the Muro
/// or of Noticias.
#[derive(Clone, Copy)]
pub(crate) struct FeedUi {
    pub refresh: RwSignal<i64>,
    /// The feed read again, and how far down it is loaded.
    pub pages: Pages,
    pub open_comments: RwSignal<HashSet<Uuid>>,
    pub expanded: RwSignal<HashSet<Uuid>>,
    pub show_all_pinned: RwSignal<bool>,
    /// Whether the viewer reacts and comments
    /// (`comunicacion.reaccionar_y_comentar`, as the shell brought it).
    pub reacts: bool,
    /// The post or the comment being deleted.
    pub deleting: DeleteUi,
    /// The post or the comment being edited, and what is written of it.
    pub editing: EditUi,
}

impl FeedUi {
    /// Everything collapsed, of Noticias (`news`) or of the Muro; `refresh`
    /// re-fetches the feed.
    pub fn new(news: bool, refresh: RwSignal<i64>) -> Self {
        let deleting = DeleteUi::new(refresh);
        let editing = EditUi::new(deleting);
        Self {
            refresh,
            pages: Pages::new(news, refresh, editing),
            open_comments: editing.open_comments,
            expanded: RwSignal::new(HashSet::new()),
            show_all_pinned: editing.show_all_pinned,
            reacts: crate::permissions::held().has(crate::permissions::Permission::WallReact),
            deleting,
            editing,
        }
    }

    /// Re-fetches the feed.
    fn bump(self) {
        self.refresh.set(self.refresh.get_untracked() + 1);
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
fn comments_label(count: usize) -> String {
    if count == 1 {
        "1 comentario".to_string()
    } else {
        format!("{count} comentarios")
    }
}

/// The pinned card (when any post is pinned), the rest of `page` and those
/// «Cargar más» adds.
#[component]
pub(super) fn Feed(page: FeedPage, ui: FeedUi) -> impl IntoView {
    let empty = page.rows.is_empty();
    let pinned: Vec<PostView> = page
        .rows
        .iter()
        .filter(|post| post.pinned)
        .cloned()
        .collect();
    let listing = ui.pages.show(page, ui.deleting);
    let rest = move || {
        let mut rows = listing.rows();
        rows.retain(|post| !post.pinned);
        rows
    };
    view! {
        {(!pinned.is_empty()).then(|| view! { <PinnedCard posts=pinned ui/> })}
        <section data-muro="feed" aria-label="Publicaciones" class="flex flex-col">
            {if empty {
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
                    <For each=rest key=|post| post.id let:post>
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
/// in `ui`, so a feed re-fetch keeps it).
#[component]
fn PinnedCard(posts: Vec<PostView>, ui: FeedUi) -> impl IntoView {
    let count = posts.len();
    let badge = if count == 1 {
        "1 fijada".to_string()
    } else {
        format!("{count} fijadas")
    };
    let show_all = ui.show_all_pinned;
    let mut posts = posts.into_iter();
    let first = posts.next();
    let more: Vec<PostView> = posts.collect();
    let has_more = !more.is_empty();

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
                        {count}
                    </span>
                </h2>
                {has_more.then(|| view! {
                    <Button
                        variant=ButtonVariant::Text
                        class="ml-auto"
                        attr:data-muro="ver-todas"
                        attr:aria-expanded=move || if show_all.get() { "true" } else { "false" }
                        attr:aria-controls="muro-fijadas-resto"
                        on:click=move |_| show_all.update(|all| *all = !*all)
                    >
                        {move || if show_all.get() { "Ver menos" } else { "Ver todas" }}
                    </Button>
                })}
            </div>
            {first.map(|post| view! { <PostCard post ui class="mt-4"/> })}
            {has_more.then(|| view! {
                <div id="muro-fijadas-resto" hidden=move || !show_all.get()>
                    {more
                        .into_iter()
                        .map(|post| view! { <PostCard post ui class="mt-4"/> })
                        .collect_view()}
                </div>
            })}
        </section>
    }
}

/// Whom a post is addressed to, under its author.
#[component]
fn PostAudience(text: String) -> impl IntoView {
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
/// menu; the body (clamped when long) or its editor; the reaction toggle; the
/// collapsible comments with their form. A news item has a blue rule and,
/// pinned, says so beside its date: it has no block of its own.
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
    let react = ServerAction::<ToggleReaction>::new();
    let react_value = react.value();
    let comment = ServerAction::<AddComment>::new();
    let comment_value = comment.value();
    // A successful write re-fetches the feed (the card remounts with the
    // new data; open and expanded states live in `ui`).
    Effect::new(move |_| {
        if let Some(Ok(_)) = react_value.get() {
            react_value.set(None);
            ui.bump();
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(_)) = comment_value.get() {
            comment_value.set(None);
            ui.bump();
        }
    });

    let open = ui.editing.card(id);
    let editing = open.clone();
    let shown = post.clone();
    let menu_of = Target::from(post.clone());
    let long = is_long(&post.body);
    let expanded = move || ui.expanded.with(|set| set.contains(&id));
    let comments_open = move || ui.open_comments.with(|set| set.contains(&id));
    let body_id = format!("post-{id}-cuerpo");
    let comments_id = format!("post-{id}-comentarios");
    let audience = post.audience.text();
    let reaction_label = if post.reacted_by_me {
        format!("Me gusta, {}. Reaccionaste", post.reaction_count)
    } else {
        format!("Me gusta, {}", post.reaction_count)
    };
    let pressed = if post.reacted_by_me { "true" } else { "false" };
    let reaction_class = if post.reacted_by_me {
        "border-brand-600 bg-brand-50 text-brand-700"
    } else {
        "border-line-strong bg-surface text-ink-muted hover:bg-surface-muted"
    };
    let comment_count = post.comments.len();
    let post_id = id.to_string();
    let comment_post_id = id.to_string();
    let comment_input_id = format!("post-{id}-comentario");
    let comments_controls = comments_id.clone();
    let comments_controls_count = comments_id.clone();

    view! {
        <article
            data-post=id.to_string()
            class=format!("rounded-card border border-line bg-surface {rule} {class}")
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
                    {long.then(|| view! {
                        <div class="flex justify-end px-2 pt-1">
                            <Button
                                variant=ButtonVariant::Text
                                size=ButtonSize::Sm
                                attr:data-muro="ver-mas"
                                attr:aria-expanded=move || if expanded() { "true" } else { "false" }
                                attr:aria-controls=body_id.clone()
                                on:click=move |_| toggle(ui.expanded, id)
                            >
                                {move || if expanded() { "Ver menos" } else { "Ver más" }}
                            </Button>
                        </div>
                    })}
                }
                .into_any()
            }}
            <div class="px-4 pt-3 pb-4">
                <div class="flex items-center gap-2">
                    {if ui.reacts {
                        view! {
                    <ActionForm action=react>
                        <input type="hidden" name="post_id" value=post_id/>
                        <button
                            type="submit"
                            aria-pressed=pressed
                            aria-label=reaction_label
                            class=format!(
                                "inline-flex h-8 items-center gap-1.5 rounded-pill border px-2.5 text-sm font-semibold tabular-nums transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 {reaction_class}",
                            )
                        >
                            <Icon name=IconName::ThumbsUp size=16 class="shrink-0"/>
                            <span aria-hidden="true">{post.reaction_count}</span>
                        </button>
                    </ActionForm>
                        }
                        .into_any()
                    } else {
                        // The count alone, for who does not react.
                        view! {
                            <span
                                aria-label=reaction_label.clone()
                                class="inline-flex h-8 items-center gap-1.5 px-2.5 text-sm font-semibold tabular-nums text-ink-muted"
                            >
                                <Icon name=IconName::ThumbsUp size=16 class="shrink-0"/>
                                <span aria-hidden="true">{post.reaction_count}</span>
                            </span>
                        }
                        .into_any()
                    }}
                    {move || match react_value.get() {
                        Some(Err(err)) => view! {
                            <span role="alert" class="text-sm text-danger-fg">{err.to_string()}</span>
                        }
                        .into_any(),
                        _ => ().into_any(),
                    }}
                </div>
                <div class="mt-3 flex items-center gap-2 border-t border-line pt-2">
                    {ui.reacts.then(|| view! {
                        <Button
                            variant=ButtonVariant::Text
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
                        class="ml-auto inline-flex h-10 items-center rounded-control px-3 text-sm font-medium text-ink-muted transition-colors hover:bg-surface-muted hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                    >
                        {comments_label(comment_count)}
                    </button>
                </div>
                <div id=comments_id hidden=move || !comments_open() class="mt-2 flex flex-col gap-3">
                    <CommentList
                        comments=post.comments
                        post=id
                        pinned=post.pinned
                        deleting=ui.deleting
                        editing=ui.editing
                    />
                    {ui.reacts.then(|| view! {
                    <ActionForm action=comment>
                        <input type="hidden" name="post_id" value=comment_post_id/>
                        <div class="flex items-center gap-2">
                            <label for=comment_input_id.clone() class="sr-only">
                                {format!("Escribí un comentario para {}", post.author_name)}
                            </label>
                            <input
                                id=comment_input_id
                                name="body"
                                required=true
                                maxlength="2000"
                                autocomplete="off"
                                placeholder="Escribí un comentario…"
                                class="h-10 min-w-0 flex-1 rounded-pill border border-line-strong bg-surface px-4 text-sm text-ink placeholder:text-ink-subtle focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
                            />
                            <Button kind=ButtonType::Submit variant=ButtonVariant::Outline size=ButtonSize::Sm>
                                "Enviar"
                            </Button>
                        </div>
                    </ActionForm>
                    })}
                    {move || match comment_value.get() {
                        Some(Err(err)) => view! {
                            <p role="alert" class="text-sm text-danger-fg">{err.to_string()}</p>
                        }
                        .into_any(),
                        _ => ().into_any(),
                    }}
                </div>
            </div>
        </article>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use crate::comms::CommentView;
    use crate::test_support::{attr, open_tags};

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
            reaction_count: 0,
            reacted_by_me: false,
            comments: Vec::new(),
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
            author_name: if own { "Ana Ríos" } else { "Beto Soto" }.into(),
            body: body.into(),
            created_label: "hoy".into(),
            own,
            editable: own,
            edited: own,
        };
        let mut post = pinned_post("Hola a todos");
        post.comments = vec![comment("Muy bien", true), comment("Gracias", false)];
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
            comment: post.comments[0].clone(),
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
            ui.bump();
            assert_eq!(
                ver_todas_state(ui, posts),
                ("true".to_string(), false),
                "still expanded after the refresh"
            );
        });
    }
}

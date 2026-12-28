//! The Muro page: the two-column layout and the data it loads.
//!
//! Every Suspense awaits Resources (never a server fn directly): the
//! server streams their values with the HTML so the client hydrates the
//! same content (L17 of `odd/tasks/ui-foundation.md`).

use leptos::prelude::*;

use super::aside::{CelebrationsCard, QuickAccessCard};
use super::composer::Composer;
use super::data::muro_viewer;
use super::delete::{DeleteDialog, TITLE_ID};
use super::feed::{Feed, FeedUi};
use super::pages::FeedStale;
use super::readers::ReadersDialog;
use super::refusal::why;
use super::schedule::ScheduledEntry;
use crate::comms::{news_feed, scheduled_posts, PostView};
use crate::culture::upcoming_celebrations;
use crate::permissions::Permission;
use crate::segments::audience::{audience_options, audience_reach, Audience, AudienceAxis};
use crate::ui::{Icon, IconName, Skeleton, SkeletonKind};

/// Whom a post may be addressed to besides the whole company (`None`: it
/// could not be read), and the reach of the whole company, or why it is not
/// known.
pub(super) type Offered = (Option<Vec<AudienceAxis>>, Result<u64, String>);

/// What choosing an audience needs, for who publishes (`posts`); neither
/// failure takes it away: a post can still go to the whole company.
pub(super) async fn offered_to(posts: bool) -> Option<Offered> {
    if !posts {
        return None;
    }
    let everyone = audience_reach(Audience::Everyone)
        .await
        .map_err(|err| why(&err));
    Some((audience_options().await.ok(), everyone))
}

/// The Muro (`/panel` and `/panel/muro`): a 600 px main column (banner of
/// pinned news, title, composer, pinned posts, feed) and a 400 px aside
/// (celebrations, quick access), 24 px apart from `xl`; below it the aside
/// goes under the main column.
#[component]
pub fn MuroPage() -> impl IntoView {
    // Bumped by every successful write: the feed re-fetches.
    let refresh = RwSignal::new(0i64);

    // Each part for who holds its permission (what the shell brought): the
    // pinned news `comunicacion.ver_noticias`, the composer
    // `comunicacion.publicar`, the celebrations
    // `reconocimientos.ver_celebraciones`. The feed answers for itself
    // (`comunicacion.ver_muro`): without it, the page says why.
    let held = crate::permissions::held();
    let reads_news = held.has(Permission::NewsView);
    let posts = held.has(Permission::WallPost);
    let celebrates = held.has(Permission::Celebrations);

    // Every resource is created unconditionally (hooks never sit behind a
    // conditional); what the user does not hold is not asked or rendered.
    let viewer = Resource::new(|| (), |_| muro_viewer());
    // What the composer needs, where it starts.
    let audiences = Resource::new(|| (), move |_| offered_to(posts));
    // How many the viewer scheduled; read again once they schedule another.
    let scheduled = Resource::new(
        || (),
        |_| async { scheduled_posts().await.map(|listed| listed.rows.len()) },
    );
    let news = Resource::new(
        || (),
        move |_| async move {
            if reads_news {
                // Every pinned one comes with the first page.
                news_feed(None).await.map(|page| Some(page.rows))
            } else {
                Ok(None)
            }
        },
    );
    let celebrations = Resource::new(
        || (),
        move |_| async move {
            if celebrates {
                upcoming_celebrations().await.map(Some)
            } else {
                Ok(None)
            }
        },
    );
    // Open comment lists, expanded bodies, "Ver todas" and how far down it is
    // loaded survive the feed re-fetch, which `ui.pages` does: this is only
    // its first page.
    let ui = FeedUi::new(false, refresh);
    let feed = Resource::new(|| (), move |_| ui.pages.first());

    view! {
        <div
            data-muro="columns"
            class="flex flex-col items-center gap-6 pt-6 pb-10 xl:flex-row xl:items-start xl:justify-center"
        >
            <div
                data-muro="main"
                class="flex w-full min-w-0 max-w-150 flex-col xl:w-150"
                on:mousedown:capture=move |ev| ui.reacting.on_press(&ev)
                on:click:capture=move |ev| ui.reacting.on_press(&ev)
            >
                {reads_news.then(|| view! {
                    <Suspense fallback=|| ()>
                        {move || Suspend::new(async move {
                            match news.await {
                                Ok(Some(posts)) => view! { <NoticeBanner posts/> }.into_any(),
                                // The banner is a shortcut: Noticias shows the error.
                                _ => ().into_any(),
                            }
                        })}
                    </Suspense>
                })}
                <div class="flex items-center justify-between gap-3 max-sm:min-h-11">
                    <h1
                        id=TITLE_ID
                        tabindex="-1"
                        class="text-[2rem] leading-[2.6rem] font-semibold text-ink outline-none"
                    >
                        "Muro"
                    </h1>
                    // Read again, the number of before stays until it is known.
                    <Transition fallback=|| ()>
                        {move || Suspend::new(async move {
                            // Not known, the way in stays: that page says why.
                            let count = scheduled.await.unwrap_or_default();
                            view! { <ScheduledEntry count posts/> }
                        })}
                    </Transition>
                </div>
                {posts.then(|| view! {
                    <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="mt-6"/> }>
                        {move || Suspend::new(async move {
                            match (viewer.await, audiences.await) {
                                (Ok(viewer), Some((axes, everyone))) => view! {
                                    <Composer
                                        viewer
                                        axes
                                        everyone
                                        refresh
                                        page=ui.deleting
                                        on_scheduled=move |()| scheduled.refetch()
                                    />
                                }
                                .into_any(),
                                (Err(err), _) => load_error(err).into_any(),
                                (_, None) => ().into_any(),
                            }
                        })}
                    </Suspense>
                })}
                <FeedStale pages=ui.pages/>
                <Transition fallback=|| view! { <Skeleton class="mt-4"/> }>
                    {move || {
                        let latest = ui.pages.latest();
                        Suspend::new(async move {
                            let page = match latest {
                                Some(page) => Ok(page),
                                None => feed.await,
                            };
                            match page {
                                Ok(page) => view! { <Feed page ui/> }.into_any(),
                                Err(err) => load_error(err).into_any(),
                            }
                        })
                    }}
                </Transition>
            </div>
            <div
                data-muro="aside"
                role="complementary"
                aria-label="Celebraciones y accesos rápidos"
                class="flex w-full min-w-0 max-w-150 flex-col gap-4 xl:w-aside xl:max-w-none xl:shrink-0"
            >
                <Suspense fallback=|| view! { <Skeleton kind=SkeletonKind::Card/> }>
                    {move || Suspend::new(async move {
                        let viewer = match viewer.await {
                            Ok(viewer) => viewer,
                            Err(err) => return load_error(err).into_any(),
                        };
                        let celebrations = match celebrations.await {
                            Ok(Some(celebrations)) => Some(celebrations),
                            Ok(None) => None,
                            Err(err) => return load_error(err).into_any(),
                        };
                        view! {
                            {celebrations.map(|celebrations| view! {
                                <CelebrationsCard
                                    celebrations
                                    today_label=viewer.today_label.clone()
                                />
                            })}
                            <QuickAccessCard role=viewer.role/>
                        }
                        .into_any()
                    })}
                </Suspense>
            </div>
        </div>
        <DeleteDialog ui=ui.deleting/>
        <ReadersDialog ui=ui.readers/>
    }
}

/// "Comunicados importantes": the pinned news, collapsed by default, each
/// linking to Noticias. Nothing at all when no news is pinned.
#[component]
fn NoticeBanner(posts: Vec<PostView>) -> impl IntoView {
    let pinned: Vec<PostView> = posts.into_iter().filter(|post| post.pinned).collect();
    if pinned.is_empty() {
        return ().into_any();
    }
    let open = RwSignal::new(false);
    view! {
        <section
            aria-label="Comunicados importantes"
            class="mb-6 rounded-card border border-line bg-surface"
        >
            <button
                type="button"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls="muro-comunicados"
                on:click=move |_| open.update(|open| *open = !*open)
                class="flex w-full items-center gap-2 rounded-card p-4 text-left transition-colors hover:bg-canvas focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
            >
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-brand-100 bg-brand-50 text-brand-700">
                    <Icon name=IconName::Megaphone/>
                </span>
                <span class="flex-1 text-base font-semibold text-ink">"Comunicados importantes"</span>
                <span class=move || {
                    if open.get() {
                        "inline-flex rotate-180 motion-safe:transition-transform"
                    } else {
                        "inline-flex motion-safe:transition-transform"
                    }
                }>
                    <Icon name=IconName::ChevronDown/>
                </span>
            </button>
            <div
                id="muro-comunicados"
                hidden=move || !open.get()
                class="border-t border-line px-4 pt-2 pb-4"
            >
                <ul class="divide-y divide-line">
                    {pinned
                        .into_iter()
                        .map(|post| {
                            let title = post.title.clone().unwrap_or_else(|| post.body.clone());
                            view! {
                                <li>
                                    <a
                                        href="/panel/noticias"
                                        class="flex gap-3 rounded-control py-3 hover:bg-canvas focus-visible:outline-2 focus-visible:outline-brand-600"
                                    >
                                        <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill border border-line bg-canvas text-ink">
                                            <Icon name=IconName::Newspaper/>
                                        </span>
                                        <span class="flex min-w-0 flex-col">
                                            <span class="font-semibold text-ink">{title}</span>
                                            <span class="text-sm text-ink-muted">
                                                {format!("{} · {}", post.author_name, post.created_label)}
                                            </span>
                                        </span>
                                    </a>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </div>
        </section>
    }
    .into_any()
}

/// A load failure inside a column.
pub(super) fn load_error(err: ServerFnError) -> impl IntoView {
    view! {
        <p class="mt-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
            {why(&err)}
        </p>
    }
}

//! The bell of the top bar (S7 of `odd/tasks/vacaciones-cierre.md`): a
//! button named "Avisos" ("Avisos, 3 sin leer" with unread ones, also shown
//! as a badge) that opens the list of the user's notifications in a
//! [`Drawer`] (full width on mobile).
//!
//! The count is a `Resource` the server streams with the page (so every
//! page hydrates with it), awaited inside the button by a `Transition`, so
//! the button itself is never replaced. It is fetched again on every
//! navigation, when the panel opens and after the user acts in it. The
//! list is only fetched while the panel is open. Every piece of state the
//! panel touches after a server answer (`acted`) is owned by the bell, which
//! the persistent shell keeps, and is written with `try_update`.

use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_navigate;

use super::{
    bell_label, is_local_link, mark_all_notifications_read, mark_notification_read,
    my_notifications, unread_notification_count, Notification,
};
use crate::shell::shell_route;
use crate::ui::drawer::Drawer;
use crate::ui::{Button, ButtonSize, ButtonVariant, Icon, IconName, Skeleton};

/// Id of the panel (its dialog).
pub const PANEL_ID: &str = "avisos";

/// Classes of the bell (a 40 px text icon button, holding the badge).
const BELL: &str = "relative inline-flex size-10 shrink-0 items-center justify-center \
    rounded-control border border-transparent text-brand-600 transition-colors \
    hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600";

/// Classes of the unread badge.
const BADGE: &str = "absolute -top-0.5 -right-0.5 inline-flex h-5 min-w-5 items-center \
    justify-center rounded-pill bg-danger px-1 text-xs font-semibold text-white";

/// Classes of one notification (a link).
const ITEM: &str = "flex w-full items-start gap-3 rounded-control px-3 py-3 text-left \
    hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600";

/// The badge's text: the count, "99+" above 99.
fn badge_text(count: i64) -> String {
    if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    }
}

/// Bumps `acted` (the bell's own signal), if it still exists.
fn bump(acted: RwSignal<u32>) {
    acted.try_update(|n| *n = n.wrapping_add(1));
}

/// The bell and its panel, for the signed-in user.
#[component]
pub fn NotificationBell() -> impl IntoView {
    let pathname = shell_route();
    // Bumped when the panel opens and after the user acts in it.
    let acted = RwSignal::new(0u32);
    let open = RwSignal::new(false);
    let unread = Resource::new(
        move || (pathname.get(), acted.get()),
        |_| unread_notification_count(),
    );
    // Close on navigation (runs in the browser only).
    Effect::new(move |previous: Option<String>| {
        let path = pathname.get();
        if previous.is_some_and(|previous| previous != path) {
            open.set(false);
        }
        path
    });
    let close = Callback::new(move |()| open.set(false));

    view! {
        <button
            type="button"
            data-notifications="bell"
            title="Avisos"
            class=BELL
            aria-haspopup="dialog"
            aria-expanded=move || if open.get() { "true" } else { "false" }
            aria-controls=move || open.get().then_some(PANEL_ID)
            on:click=move |_| {
                open.set(true);
                bump(acted);
            }
        >
            <Icon name=IconName::Bell size=20 class="shrink-0"/>
            <Transition fallback=|| view! { <span class="sr-only">{bell_label(0)}</span> }>
                {move || Suspend::new(async move {
                    let count = unread.await.unwrap_or(0);
                    view! {
                        <span class="sr-only" data-notifications="label">{bell_label(count)}</span>
                        {(count > 0).then(|| view! {
                            <span aria-hidden="true" data-notifications="count" class=BADGE>
                                {badge_text(count)}
                            </span>
                        })}
                    }
                })}
            </Transition>
        </button>
        <Drawer open on_close=close title="Avisos" id=PANEL_ID>
            <NotificationList acted close/>
        </Drawer>
    }
}

/// The panel's content: "Marcar todos como leídos" while some are unread,
/// and the list (or "No tenés avisos.").
#[component]
fn NotificationList(acted: RwSignal<u32>, close: Callback<()>) -> impl IntoView {
    let items = Resource::new(move || acted.get(), |_| my_notifications());
    let mark_all = move |_| {
        spawn_local(async move {
            let _ = mark_all_notifications_read().await;
            bump(acted);
        });
    };
    view! {
        <Transition fallback=|| view! { <Skeleton/> }>
            {move || Suspend::new(async move {
                match items.await {
                    Ok(items) if items.is_empty() => view! {
                        <p data-notifications="empty" class="py-8 text-center text-ink-muted">
                            "No tenés avisos."
                        </p>
                    }
                    .into_any(),
                    Ok(items) => {
                        let any_unread = items.iter().any(|item| item.unread);
                        view! {
                            {any_unread.then(|| view! {
                                <div class="flex justify-end">
                                    <Button
                                        variant=ButtonVariant::Text
                                        size=ButtonSize::Sm
                                        on:click=mark_all
                                    >
                                        "Marcar todos como leídos"
                                    </Button>
                                </div>
                            })}
                            <ul data-notifications="list" class="-mx-3 flex flex-col divide-y divide-line">
                                {items
                                    .into_iter()
                                    .map(|item| view! { <NotificationItem item acted close/> })
                                    .collect_view()}
                            </ul>
                        }
                        .into_any()
                    }
                    Err(_) => view! {
                        <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                            "No pudimos cargar tus avisos."
                        </p>
                    }
                    .into_any(),
                }
            })}
        </Transition>
    }
}

/// One notification: a link that marks it read, then goes to its page.
/// A click with a modifier (new tab, new window) is left to the browser.
#[component]
fn NotificationItem(
    item: Notification,
    acted: RwSignal<u32>,
    close: Callback<()>,
) -> impl IntoView {
    let navigate = use_navigate();
    let href = if is_local_link(&item.link) {
        item.link.clone()
    } else {
        "/panel".to_owned()
    };
    let id = item.id.to_string();
    let target = href.clone();
    let on_click = move |ev: leptos::ev::MouseEvent| {
        if ev.button() != 0 || ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.alt_key() {
            return;
        }
        ev.prevent_default();
        close.run(());
        let (id, target, navigate) = (id.clone(), target.clone(), navigate.clone());
        spawn_local(async move {
            let _ = mark_notification_read(id).await;
            navigate(&target, Default::default());
            bump(acted);
        });
    };
    let unread = item.unread;
    view! {
        <li>
            <a
                href=href
                class=ITEM
                data-notification=item.id.to_string()
                data-unread=unread.then_some("")
                on:click=on_click
            >
                <span
                    aria-hidden="true"
                    class=if unread {
                        "mt-1.5 size-2 shrink-0 rounded-pill bg-brand-600"
                    } else {
                        "mt-1.5 size-2 shrink-0"
                    }
                ></span>
                <span class="flex min-w-0 flex-col gap-0.5">
                    <span class=if unread { "font-semibold text-ink" } else { "font-medium text-ink" }>
                        {item.title}
                    </span>
                    <span class="text-sm text-ink-muted">{item.body}</span>
                    <span class="text-xs text-ink-muted">
                        {item.when}
                        {unread.then(|| view! { <span class="sr-only">" · Sin leer"</span> })}
                    </span>
                </span>
            </a>
        </li>
    }
}

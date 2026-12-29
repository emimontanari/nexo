//! Empty states, loading skeletons and transient messages (F0-11,
//! issue #28).
//!
//! - [`EmptyState`]: icon in a soft circle, a short title, one help line
//!   and an optional outlined call to action (README §2.6).
//! - [`Skeleton`]: grey blocks shaped like the table, card or list that is
//!   loading. The wrapper is a polite `role="status"` region with
//!   `aria-busy="true"` and a visually hidden "Cargando…"; the blocks are
//!   `aria-hidden`. The pulse only runs when the user allows motion.
//! - [`ToastRegion`] and [`Toasts`]: the transient message an action leaves
//!   behind ("Arrancaste el reloj"), shown bottom-right in a region that is
//!   always mounted so a new message is announced: polite
//!   (`aria-live="polite"`, not an alert), dismissible with a labelled
//!   button, and hidden on its own after a few seconds. It never moves:
//!   nothing animates in or out, so there is no motion to reduce, and the
//!   only transition (the close button's hover) stays as in the rest of the
//!   kit. The list itself belongs to the page, above whatever re-renders,
//!   so a message outlives the refresh it reports.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use std::time::Duration;

use leptos::either::Either;
use leptos::prelude::*;

use super::button::{Button, ButtonVariant};
use super::icon::{Icon, IconName};

/// Placeholder for a list or section with nothing to show yet.
#[component]
pub fn EmptyState(
    /// Icon drawn in the circle.
    icon: IconName,
    /// Short title ("Todavía no hay solicitudes").
    #[prop(into)]
    title: String,
    /// One help line under the title.
    #[prop(optional, into)]
    description: Option<String>,
    /// Text of the call to action; without it there is no button.
    #[prop(optional, into)]
    action_label: Option<String>,
    /// The call to action is a link to this URL.
    #[prop(optional, into)]
    action_href: Option<String>,
    /// Called when the call to action (a button) is pressed.
    #[prop(optional, into)]
    on_action: Option<Callback<()>>,
    /// Icon before the call to action's text.
    #[prop(optional)]
    action_icon: Option<IconName>,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let action = action_label
        .filter(|label| !label.trim().is_empty())
        .map(|label| {
            let icon = action_icon.map(|name| view! { <Icon name=name size=18 class="shrink-0"/> });
            match action_href {
                Some(href) => Either::Left(view! {
                    <Button variant=ButtonVariant::Outline href=href>{icon}{label}</Button>
                }),
                None => Either::Right(view! {
                    <Button
                        variant=ButtonVariant::Outline
                        on:click=move |_| {
                            if let Some(on_action) = on_action {
                                on_action.run(());
                            }
                        }
                    >
                        {icon}
                        {label}
                    </Button>
                }),
            }
        });
    let description = description.filter(|text| !text.trim().is_empty());
    view! {
        <div class=join_classes(
            "flex flex-col items-center px-6 py-12 text-center",
            class.as_deref(),
        )>
            <span class="mb-4 inline-flex size-14 items-center justify-center rounded-pill bg-brand-50 text-brand-600">
                <Icon name=icon size=28/>
            </span>
            <p class="text-base font-semibold text-ink">{title}</p>
            {description.map(|text| view! { <p class="mt-1 max-w-sm text-sm text-ink-muted">{text}</p> })}
            {action.map(|action| view! { <div class="mt-5">{action}</div> })}
        </div>
    }
}

/// `base` plus the caller's extra classes, if any.
fn join_classes(base: &str, extra: Option<&str>) -> String {
    match extra.map(str::trim).filter(|e| !e.is_empty()) {
        Some(extra) => format!("{base} {extra}"),
        None => base.to_owned(),
    }
}

/// Shape of a [`Skeleton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkeletonKind {
    /// Rows with an avatar and two lines of text.
    #[default]
    List,
    /// A table: grey header and rows of cells.
    Table,
    /// One card: icon circle, title and text lines.
    Card,
}

impl SkeletonKind {
    /// Value of `data-skeleton`.
    pub const fn slug(self) -> &'static str {
        match self {
            SkeletonKind::List => "list",
            SkeletonKind::Table => "table",
            SkeletonKind::Card => "card",
        }
    }
}

/// Loading placeholder shaped like the content that is on its way.
#[component]
pub fn Skeleton(
    /// Which shape.
    #[prop(optional)]
    kind: SkeletonKind,
    /// Rows of a list or table (default 3 for a list, 5 for a table;
    /// ignored by a card).
    #[prop(optional)]
    rows: Option<usize>,
    /// Columns of a table.
    #[prop(default = 4)]
    columns: usize,
    /// Text read by screen readers (default "Cargando…").
    #[prop(optional, into)]
    label: Option<String>,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let rows = rows.unwrap_or(match kind {
        SkeletonKind::Table => 5,
        SkeletonKind::List | SkeletonKind::Card => 3,
    });
    let label = label
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| "Cargando…".to_owned());
    let class = class.filter(|class| !class.trim().is_empty());
    let shape = match kind {
        SkeletonKind::List => view! {
            <div aria-hidden="true" class="motion-safe:animate-pulse divide-y divide-line">
                {(0..rows)
                    .map(|_| view! {
                        <div data-skeleton-row="" class="flex items-center gap-3 py-3">
                            <span class="size-10 shrink-0 rounded-pill bg-surface-muted"></span>
                            <span class="flex min-w-0 flex-1 flex-col gap-2">
                                <span class="h-3 w-1/3 rounded-pill bg-surface-muted"></span>
                                <span class="h-3 w-2/3 rounded-pill bg-surface-muted"></span>
                            </span>
                        </div>
                    })
                    .collect_view()}
            </div>
        }
        .into_any(),
        SkeletonKind::Table => view! {
            <div
                aria-hidden="true"
                class="motion-safe:animate-pulse overflow-hidden rounded-card border border-line bg-surface"
            >
                <div class="flex gap-4 bg-surface-muted px-5 py-3.5">{cells(columns, "bg-line")}</div>
                {(0..rows)
                    .map(|_| view! {
                        <div data-skeleton-row="" class="flex h-14 items-center gap-4 border-t border-line px-5">
                            {cells(columns, "bg-surface-muted")}
                        </div>
                    })
                    .collect_view()}
            </div>
        }
        .into_any(),
        SkeletonKind::Card => view! {
            <div
                aria-hidden="true"
                class="motion-safe:animate-pulse rounded-card border border-line bg-surface p-5 shadow-card"
            >
                <span class="mb-4 block size-10 rounded-pill bg-surface-muted"></span>
                <span class="mb-3 block h-4 w-1/2 rounded-pill bg-surface-muted"></span>
                <span class="mb-2 block h-3 w-full rounded-pill bg-surface-muted"></span>
                <span class="block h-3 w-3/4 rounded-pill bg-surface-muted"></span>
            </div>
        }
        .into_any(),
    };
    view! {
        <div role="status" aria-busy="true" data-skeleton=kind.slug() class=class>
            <span class="sr-only">{label}</span>
            {shape}
        </div>
    }
}

/// `columns` grey bars of a table row (`bg` is a literal token class).
fn cells(columns: usize, bg: &'static str) -> impl IntoView {
    (0..columns)
        .map(|_| view! { <span data-skeleton-cell="" class=format!("h-3 flex-1 rounded-pill {bg}")></span> })
        .collect_view()
}

/// One transient message: what an action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    /// Unique id, used as the list's key and to dismiss it.
    pub id: u64,
    /// What happened ("Arrancaste el reloj").
    pub title: String,
    /// One help line under the title ("Tu marcaje se registró.").
    pub help: Option<String>,
    /// Where to see what it says; most have none.
    pub link: Option<ToastLink>,
}

/// The link of a [`Toast`] ("Ver programadas"): followed, it also hides the
/// message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastLink {
    pub label: String,
    pub href: String,
}

/// How long a message stays on screen before it hides itself.
pub const TOAST_SECONDS: u64 = 6;

/// The transient messages of a page.
///
/// It lives in the page, above whatever a refresh rebuilds, so a message
/// outlives the re-render it reports and the next action can replace it.
#[derive(Clone, Copy, Debug)]
pub struct Toasts {
    list: RwSignal<Vec<Toast>>,
    next_id: RwSignal<u64>,
}

impl Default for Toasts {
    fn default() -> Self {
        Self::new()
    }
}

impl Toasts {
    /// No messages yet.
    pub fn new() -> Self {
        Self {
            list: RwSignal::new(Vec::new()),
            next_id: RwSignal::new(1),
        }
    }

    /// Shows a new message: `title` with an optional `help` line. Only the
    /// last one is kept on screen, since it is the one that just happened.
    pub fn push(self, title: impl Into<String>, help: Option<String>) {
        self.show(title.into(), help, None);
    }

    /// Shows a new message, `title`, with a `link`.
    pub fn push_with_link(self, title: impl Into<String>, link: ToastLink) {
        self.show(title.into(), None, Some(link));
    }

    fn show(self, title: String, help: Option<String>, link: Option<ToastLink>) {
        let id = self.next_id.get_untracked();
        self.next_id.set(id + 1);
        self.list.set(vec![Toast {
            id,
            title,
            help,
            link,
        }]);
    }

    /// Hides the message `id` (its time is up or it was closed).
    pub fn dismiss(self, id: u64) {
        self.list.update(|list| list.retain(|toast| toast.id != id));
    }

    /// The messages on screen.
    pub fn get(self) -> Vec<Toast> {
        self.list.get()
    }

    /// The messages on screen, read without tracking.
    pub fn get_untracked(self) -> Vec<Toast> {
        self.list.get_untracked()
    }
}

/// Bottom-right stack of the page's transient messages. It is mounted even
/// with nothing to show: a live region added together with its message is
/// not announced.
#[component]
pub fn ToastRegion(
    /// The page's messages.
    toasts: Toasts,
) -> impl IntoView {
    view! {
        <div
            role="region"
            aria-label="Avisos"
            data-toasts="region"
            class="pointer-events-none fixed inset-x-4 bottom-4 z-40 flex flex-col items-end gap-3 sm:inset-x-auto sm:right-6 sm:bottom-6"
        >
            <ul
                aria-live="polite"
                aria-relevant="additions text"
                class="flex w-full flex-col gap-3 sm:w-84"
            >
                <For each=move || toasts.get() key=|toast| toast.id let:toast>
                    <ToastItem toasts toast/>
                </For>
            </ul>
        </div>
    }
}

/// One message: a dark card with its title, its help line and a close
/// button. It hides itself after [`TOAST_SECONDS`]; the timer only starts
/// in the browser (it lives in an effect), so the server render simply
/// carries the message.
#[component]
fn ToastItem(toasts: Toasts, toast: Toast) -> impl IntoView {
    let id = toast.id;
    let help = toast.help.clone().filter(|help| !help.trim().is_empty());
    let title = toast.title.clone();
    let link = toast.link.clone();
    Effect::new(move |_| {
        let Ok(handle) = set_timeout_with_handle(
            move || toasts.dismiss(id),
            Duration::from_secs(TOAST_SECONDS),
        ) else {
            return;
        };
        on_cleanup(move || handle.clear());
    });
    view! {
        <li
            data-toast=id
            class="pointer-events-auto flex w-full items-start gap-3 rounded-card bg-ink p-4 text-surface shadow-overlay"
        >
            <span
                aria-hidden="true"
                class="mt-0.5 inline-flex size-6 shrink-0 items-center justify-center rounded-pill bg-success text-surface"
            >
                <Icon name=IconName::Check size=16/>
            </span>
            <div class="min-w-0 flex-1">
                <p class="text-sm font-semibold text-surface">{title}</p>
                {help.map(|help| view! { <p class="text-sm text-line-strong">{help}</p> })}
                {link.map(|link| view! {
                    <a
                        href=link.href
                        class="mt-1 inline-flex min-h-8 items-center rounded-control text-sm font-semibold text-surface underline max-sm:min-h-11 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-surface"
                        on:click=move |_| toasts.dismiss(id)
                    >
                        {link.label}
                    </a>
                })}
            </div>
            <button
                type="button"
                aria-label="Cerrar el aviso"
                class="inline-flex size-6 shrink-0 items-center justify-center rounded-control text-line-strong transition-colors hover:bg-ink-muted hover:text-surface focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-surface"
                on:click=move |_| toasts.dismiss(id)
            >
                <Icon name=IconName::X size=16/>
            </button>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// Opening tags that contain `marker`, in document order.
    fn tags_with<'a>(html: &'a str, marker: &str) -> Vec<&'a str> {
        html.match_indices('<')
            .map(|(at, _)| &html[at..=at + html[at..].find('>').unwrap()])
            .filter(|tag| tag.contains(marker))
            .collect()
    }

    fn attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
        let needle = format!(r#" {attr}=""#);
        let start = tag.find(&needle)? + needle.len();
        let len = tag[start..].find('"').unwrap();
        Some(&tag[start..start + len])
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    #[test]
    fn empty_state_without_action() {
        let html = render(|| {
            view! {
                <EmptyState icon=IconName::CalendarDays title="Todavía no hay solicitudes"
                    description="Cuando pidas vacaciones las vas a ver acá"/>
            }
        });

        let svg = tags_with(&html, "<svg")[0];
        assert_eq!(attr(svg, "data-icon"), Some("calendar-days"));
        assert_eq!(attr(svg, "aria-hidden"), Some("true"));
        let circle = &html[..html.find("<svg").unwrap()];
        let circle = &circle[circle.rfind('<').unwrap()..];
        assert_has_classes(
            attr(circle, "class").unwrap(),
            "inline-flex size-14 items-center justify-center rounded-pill bg-brand-50 text-brand-600",
        );
        assert!(html.contains(">Todavía no hay solicitudes<"), "{html}");
        assert!(
            html.contains(">Cuando pidas vacaciones las vas a ver acá<"),
            "{html}"
        );
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("<a"), "{html}");
        assert_has_classes(
            attr(tags_with(&html, "<div")[0], "class").unwrap(),
            "flex flex-col items-center text-center",
        );
    }

    #[test]
    fn empty_state_link_action_is_an_outlined_button() {
        let html = render(|| {
            view! {
                <EmptyState icon=IconName::Users title="No hay personas"
                    action_label="Invitar personas" action_href="/panel/personas/nueva"
                    action_icon=IconName::UserPlus/>
            }
        });

        let link = tags_with(&html, "<a")[0];
        assert_eq!(attr(link, "href"), Some("/panel/personas/nueva"));
        assert_has_classes(
            attr(link, "class").unwrap(),
            "border-brand-600 bg-surface text-brand-600",
        );
        assert!(html.contains("Invitar personas</a>"), "{html}");
        assert!(html.contains(r#"data-icon="user-plus""#), "{html}");
        assert!(!html.contains("<button"), "{html}");
    }

    #[test]
    fn empty_state_callback_action_is_a_button() {
        let html = render(|| {
            view! {
                <EmptyState icon=IconName::Search title="Sin resultados"
                    action_label="Limpiar filtros" on_action=Callback::new(|()| {})/>
            }
        });

        let button = tags_with(&html, "<button")[0];
        assert_eq!(attr(button, "type"), Some("button"));
        assert!(html.contains(">Limpiar filtros</button>"), "{html}");
        // Only the title: no description line.
        assert_eq!(html.matches("<p ").count(), 1, "{html}");
    }

    #[test]
    fn the_toast_region_is_mounted_and_polite_even_when_empty() {
        let html = render(|| view! { <ToastRegion toasts=Toasts::new()/> });

        let region = tags_with(&html, r#"data-toasts="region""#)[0];
        assert_eq!(attr(region, "role"), Some("region"));
        assert_eq!(attr(region, "aria-label"), Some("Avisos"));
        let live = tags_with(&html, "aria-live")[0];
        assert_eq!(attr(live, "aria-live"), Some("polite"));
        assert_eq!(attr(live, "aria-relevant"), Some("additions text"));
        assert!(!html.contains("data-toast="), "nothing to show: {html}");
    }

    #[test]
    fn a_message_shows_its_title_its_help_and_a_close_button() {
        let html = render(|| {
            let toasts = Toasts::new();
            toasts.push(
                "Arrancaste el reloj",
                Some("Tu marcaje se registró.".to_owned()),
            );
            view! { <ToastRegion toasts/> }
        });

        assert!(html.contains(">Arrancaste el reloj<"), "{html}");
        assert!(html.contains(">Tu marcaje se registró.<"), "{html}");
        assert!(html.contains(r#"data-toast="1""#), "{html}");
        let close = tags_with(&html, r#"aria-label="Cerrar el aviso""#)[0];
        assert_eq!(attr(close, "type"), Some("button"));
        assert!(html.contains(r#"data-icon="check""#), "{html}");
    }

    #[test]
    fn a_message_without_help_has_one_line() {
        let html = render(|| {
            let toasts = Toasts::new();
            toasts.push("Detuviste el reloj", None);
            view! { <ToastRegion toasts/> }
        });

        assert_eq!(html.matches("<p ").count(), 1, "{html}");
        assert!(html.contains(">Detuviste el reloj<"), "{html}");
    }

    #[test]
    fn dismissing_a_message_leaves_the_region_empty() {
        let html = render(|| {
            let toasts = Toasts::new();
            toasts.push("Detuviste el reloj", None);
            toasts.dismiss(1);
            view! { <ToastRegion toasts/> }
        });

        assert!(!html.contains("Detuviste el reloj"), "{html}");
        assert!(html.contains(r#"data-toasts="region""#), "{html}");
    }

    /// What a message without a link has always been, tag by tag.
    #[test]
    fn a_message_without_a_link_is_as_it_was() {
        let html = render(|| {
            let toasts = Toasts::new();
            toasts.push("Detuviste el reloj", Some("Quedó guardado.".to_owned()));
            view! { <ToastRegion toasts/> }
        });
        let start = html.find("<li").expect("the message");
        let message = &html[start..html.find("</li>").expect("it closes")];
        let text = r#"<div class="min-w-0 flex-1"><p class="text-sm font-semibold text-surface">Detuviste el reloj</p><p class="text-sm text-line-strong">Quedó guardado.</p>"#;
        assert!(message.replace("<!>", "").contains(text), "{message}");
        assert!(!message.contains("<a"), "{message}");
        assert_eq!(tags_with(message, "<button").len(), 1, "{message}");
    }

    #[test]
    fn a_message_may_have_a_link() {
        let html = render(|| {
            let toasts = Toasts::new();
            let link = ToastLink {
                label: "Ver programadas".to_owned(),
                href: "?ver=programadas".to_owned(),
            };
            toasts.push_with_link("Programada para el martes.", link);
            view! { <ToastRegion toasts/> }
        });
        assert!(html.contains(">Programada para el martes.</p>"), "{html}");
        let links = tags_with(&html, "<a");
        assert_eq!(links.len(), 1, "{html}");
        assert_eq!(attr(links[0], "href"), Some("?ver=programadas"));
        // As big as a finger on a phone.
        assert_has_classes(
            attr(links[0], "class").unwrap(),
            "underline max-sm:min-h-11",
        );
        assert!(html.contains(">Ver programadas</a>"), "{html}");
        assert_eq!(tags_with(&html, "<button").len(), 1, "{html}");
    }

    #[test]
    fn a_new_message_replaces_the_one_on_screen() {
        let html = render(|| {
            let toasts = Toasts::new();
            toasts.push("Arrancaste el reloj", None);
            toasts.push(
                "Detuviste el reloj",
                Some("El total del día quedó guardado.".to_owned()),
            );
            view! { <ToastRegion toasts/> }
        });

        assert!(!html.contains("Arrancaste el reloj"), "{html}");
        assert!(html.contains(">Detuviste el reloj<"), "{html}");
        assert!(
            html.contains(">El total del día quedó guardado.<"),
            "{html}"
        );
    }

    #[test]
    fn skeleton_is_a_busy_status_with_hidden_text() {
        let html = render(|| view! { <Skeleton/> });

        let root = tags_with(&html, "<div")[0];
        assert!(html.starts_with(root), "{html}");
        assert_eq!(attr(root, "role"), Some("status"));
        assert_eq!(attr(root, "aria-busy"), Some("true"));
        assert_eq!(attr(root, "data-skeleton"), Some("list"));
        assert!(
            html.contains(r#"<span class="sr-only">Cargando…</span>"#),
            "{html}"
        );
        let blocks = tags_with(&html, r#"aria-hidden="true""#);
        assert_eq!(blocks.len(), 1, "{html}");
        assert_has_classes(
            attr(blocks[0], "class").unwrap(),
            "motion-safe:animate-pulse",
        );
        assert_eq!(html.matches("data-skeleton-row").count(), 3, "{html}");
        assert!(html.contains("bg-surface-muted"), "{html}");
    }

    #[test]
    fn table_skeleton_has_header_rows_and_cells() {
        let html = render(|| view! { <Skeleton kind=SkeletonKind::Table columns=3/> });

        assert_eq!(
            attr(tags_with(&html, "<div")[0], "data-skeleton"),
            Some("table")
        );
        assert_eq!(html.matches("data-skeleton-row").count(), 5, "{html}");
        assert_eq!(html.matches("data-skeleton-cell").count(), 3 * 6, "{html}");
        assert_has_classes(
            attr(tags_with(&html, r#"aria-hidden="true""#)[0], "class").unwrap(),
            "rounded-card border border-line bg-surface",
        );

        let html = render(|| view! { <Skeleton kind=SkeletonKind::Table rows=2 columns=2/> });
        assert_eq!(html.matches("data-skeleton-row").count(), 2, "{html}");
        assert_eq!(html.matches("data-skeleton-cell").count(), 2 * 3, "{html}");
    }

    #[test]
    fn card_skeleton_and_custom_label() {
        let html = render(|| {
            view! { <Skeleton kind=SkeletonKind::Card label="Cargando saldos…" class="w-80"/> }
        });

        let root = tags_with(&html, "<div")[0];
        assert_eq!(attr(root, "data-skeleton"), Some("card"));
        assert_eq!(attr(root, "aria-busy"), Some("true"));
        assert_has_classes(attr(root, "class").unwrap(), "w-80");
        assert!(
            html.contains(r#"<span class="sr-only">Cargando saldos…</span>"#),
            "{html}"
        );
        assert!(!html.contains("Cargando…"), "{html}");
        assert_has_classes(
            attr(tags_with(&html, r#"aria-hidden="true""#)[0], "class").unwrap(),
            "rounded-card border border-line bg-surface shadow-card",
        );
    }
}

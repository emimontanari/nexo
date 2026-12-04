//! Page header and tabs (F0-06, issue #23).
//!
//! - [`PageHeader`]: the page title (`<h1>`), an optional subtitle and the
//!   page actions ([`PageActions`] slot) at the right.
//! - [`Tabs`]: underlined tabs with an optional counter. The active tab
//!   lives in the URL query (`?tab=<key>` by default), so it survives a
//!   reload, can be shared and works without JavaScript: every tab is a
//!   link. Arrow keys, Home and End move between tabs (WAI-ARIA tabs
//!   pattern, automatic activation). Must be rendered inside the
//!   `leptos_router` `<Router>`; read the active key with
//!   [`use_active_tab`] to render the matching panel.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;

/// Actions shown at the right of a [`PageHeader`]:
/// `<PageActions slot>…</PageActions>`.
#[slot]
pub struct PageActions {
    children: Children,
}

/// Title row of a page.
#[component]
pub fn PageHeader(
    /// Page title (`<h1>`).
    #[prop(into)]
    title: String,
    /// Grey line under the title.
    #[prop(optional, into)]
    subtitle: Option<String>,
    /// Actions at the right of the title.
    #[prop(optional)]
    page_actions: Option<PageActions>,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let class = match class.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(extra) => format!("{HEADER} {extra}"),
        None => HEADER.to_owned(),
    };
    view! {
        <header class=class>
            <div class="min-w-0">
                <h1 class="text-3xl font-bold text-ink">{title}</h1>
                {subtitle.map(|text| view! { <p class="mt-1 text-base text-ink-muted">{text}</p> })}
            </div>
            {page_actions.map(|actions| view! {
                <div class="flex shrink-0 flex-wrap items-center gap-2">{(actions.children)()}</div>
            })}
        </header>
    }
}

const HEADER: &str = "mb-6 flex flex-wrap items-start justify-between gap-4";

/// One tab of [`Tabs`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    /// Value of the query parameter when this tab is active.
    pub key: String,
    /// Visible text.
    pub label: String,
    /// Counter shown next to the label.
    pub count: Option<u32>,
}

impl Tab {
    /// A tab with its key (in the URL) and visible text.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            count: None,
        }
    }

    /// Adds the counter badge.
    pub fn with_count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }
}

/// Key of the active tab: the query parameter `param` when it names one
/// of `tabs`, the first tab otherwise (empty when there are no tabs).
pub fn use_active_tab(param: &str, tabs: &[Tab]) -> Memo<String> {
    let query = use_query_map();
    let param = param.to_owned();
    let keys: Vec<String> = tabs.iter().map(|tab| tab.key.clone()).collect();
    Memo::new(move |_| query.with(|q| resolve_active(q.get_str(&param), &keys)))
}

fn resolve_active(requested: Option<&str>, keys: &[String]) -> String {
    requested
        .and_then(|requested| keys.iter().find(|key| *key == requested))
        .or_else(|| keys.first())
        .cloned()
        .unwrap_or_default()
}

/// Underlined tabs whose active tab is a URL query parameter.
#[component]
pub fn Tabs(
    /// The tabs, in order.
    tabs: Vec<Tab>,
    /// Accessible name of the tab list.
    #[prop(into)]
    label: String,
    /// Query parameter that holds the active tab.
    #[prop(default = "tab".into(), into)]
    param: String,
    /// Id of the panel the tabs control (`aria-controls`).
    #[prop(optional, into)]
    panel_id: Option<String>,
) -> impl IntoView {
    let location = use_location();
    let navigate = use_navigate();
    let active = use_active_tab(&param, &tabs);
    let keys: Vec<String> = tabs.iter().map(|tab| tab.key.clone()).collect();
    let refs: Vec<NodeRef<leptos::html::A>> = tabs.iter().map(|_| NodeRef::new()).collect();

    let on_keydown = {
        let (keys, refs, param) = (keys.clone(), refs.clone(), param.clone());
        let location = location.clone();
        move |ev: leptos::ev::KeyboardEvent| {
            let current = active
                .with_untracked(|active| keys.iter().position(|key| key == active))
                .unwrap_or(0);
            let Some(next) = arrow_target(keys.len(), current, &ev.key()) else {
                return;
            };
            ev.prevent_default();
            let href = location.query.with_untracked(|query| {
                tab_href(
                    &location.pathname.get_untracked(),
                    query,
                    &param,
                    &keys[next],
                )
            });
            navigate(
                &href,
                NavigateOptions {
                    scroll: false,
                    ..Default::default()
                },
            );
            if let Some(tab) = refs[next].get_untracked() {
                let _ = tab.focus();
            }
        }
    };

    let items = tabs
        .into_iter()
        .zip(refs)
        .map(|(tab, node_ref)| {
            let is_active = {
                let key = tab.key.clone();
                move || active.with(|active| *active == key)
            };
            let href = {
                let (key, param) = (tab.key.clone(), param.clone());
                let location = location.clone();
                move || {
                    location
                        .query
                        .with(|query| tab_href(&location.pathname.get(), query, &param, &key))
                }
            };
            let selected = is_active.clone();
            let tabindex = is_active.clone();
            let class = is_active.clone();
            let badge = tab.count.map(|count| {
                view! { <span class=move || badge_class(is_active())>{count}</span> }
            });
            view! {
                <a
                    node_ref=node_ref
                    role="tab"
                    id=format!("{param}-tab-{}", tab.key)
                    href=href
                    data-noscroll=""
                    aria-selected=move || if selected() { "true" } else { "false" }
                    aria-controls=panel_id.clone()
                    tabindex=move || if tabindex() { "0" } else { "-1" }
                    class=move || tab_class(class())
                >
                    {tab.label}
                    {badge}
                </a>
            }
        })
        .collect_view();

    view! {
        <div
            role="tablist"
            aria-label=label
            class="flex gap-1 overflow-x-auto border-b border-line"
            on:keydown=on_keydown
        >
            {items}
        </div>
    }
}

/// Classes of a tab: semibold text; the active one on the soft brand
/// background with the brand underline (README §2.6).
fn tab_class(active: bool) -> String {
    let state = if active {
        "border-brand-600 bg-brand-50 text-brand-700"
    } else {
        "border-transparent text-ink-muted hover:bg-surface-muted hover:text-ink"
    };
    format!(
        "-mb-px inline-flex h-10 items-center gap-2 whitespace-nowrap rounded-t-control border-b-2 \
         px-2 text-sm font-semibold transition-colors \
         focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-brand-600 {state}"
    )
}

fn badge_class(active: bool) -> String {
    let state = if active {
        "bg-brand-600 text-on-brand"
    } else {
        "bg-surface-muted text-ink-muted"
    };
    format!(
        "inline-flex min-w-5 justify-center rounded-pill px-1.5 text-xs font-semibold tabular-nums {state}"
    )
}

/// Index of the tab a key moves to (arrows wrap around), if any.
fn arrow_target(len: usize, current: usize, key: &str) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let current = current.min(last);
    match key {
        "ArrowRight" => Some(if current == last { 0 } else { current + 1 }),
        "ArrowLeft" => Some(if current == 0 { last } else { current - 1 }),
        "Home" => Some(0),
        "End" => Some(last),
        _ => None,
    }
}

/// Current path and query with `param` set to `key`.
fn tab_href(path: &str, query: &ParamsMap, param: &str, key: &str) -> String {
    let mut query = query.clone();
    query.replace(param.to_owned(), key.to_owned());
    format!("{path}{}", query.to_query_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos_router::components::Router;
    use leptos_router::location::RequestUrl;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// Renders inside a `<Router>` whose request URL is `url`.
    fn render_at<V: IntoView + 'static>(
        url: &str,
        view: impl FnOnce() -> V + Send + 'static,
    ) -> String {
        let url = url.to_owned();
        Owner::new().with(move || {
            provide_context(RequestUrl::new(&url));
            view! { <Router>{view()}</Router> }.to_html()
        })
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

    fn vacaciones() -> Vec<Tab> {
        vec![
            Tab::new("mias", "Mis solicitudes"),
            Tab::new("equipo", "Mi equipo").with_count(3),
            Tab::new("calendario", "Calendario"),
        ]
    }

    #[test]
    fn page_header_has_title_subtitle_and_actions() {
        let html = render(|| {
            view! {
                <PageHeader title="Vacaciones" subtitle="Pedí y seguí tus licencias">
                    <PageActions slot>
                        <button type="button">"Nueva solicitud"</button>
                    </PageActions>
                </PageHeader>
            }
        });

        assert!(html.starts_with("<header"), "{html}");
        let h1 = tags_with(&html, "<h1")[0];
        assert_has_classes(attr(h1, "class").unwrap(), "text-3xl font-bold text-ink");
        assert!(html.contains(">Vacaciones</h1>"), "{html}");
        assert!(html.contains(">Pedí y seguí tus licencias</p>"), "{html}");
        let h1_at = html.find("<h1").unwrap();
        let action_at = html.find("Nueva solicitud").unwrap();
        assert!(h1_at < action_at, "{html}");
    }

    #[test]
    fn page_header_with_only_a_title() {
        let html = render(|| view! { <PageHeader title="Personas" class="mb-8"/> });

        assert!(html.contains(">Personas</h1>"), "{html}");
        assert!(!html.contains("<p"), "{html}");
        assert_eq!(html.matches("<div").count(), 1, "{html}");
        assert_has_classes(
            attr(tags_with(&html, "<header")[0], "class").unwrap(),
            "mb-8",
        );
    }

    #[test]
    fn first_tab_is_active_without_a_query_param() {
        let html = render_at("/panel/vacaciones", || {
            view! { <Tabs tabs=vacaciones() label="Vacaciones"/> }
        });

        let list = tags_with(&html, r#"role="tablist""#);
        assert_eq!(list.len(), 1, "{html}");
        assert_eq!(attr(list[0], "aria-label"), Some("Vacaciones"));
        assert_has_classes(attr(list[0], "class").unwrap(), "flex border-b border-line");
        let tabs = tags_with(&html, r#"role="tab""#);
        assert_eq!(tabs.len(), 3, "{html}");
        let hrefs: Vec<_> = tabs.iter().map(|t| attr(t, "href").unwrap()).collect();
        assert_eq!(
            hrefs,
            [
                "/panel/vacaciones?tab=mias",
                "/panel/vacaciones?tab=equipo",
                "/panel/vacaciones?tab=calendario",
            ]
        );
        for (i, tab) in tabs.iter().enumerate() {
            assert!(tab.starts_with("<a"), "{tab}");
            let active = i == 0;
            assert_eq!(
                attr(tab, "aria-selected"),
                Some(if active { "true" } else { "false" }),
                "{tab}"
            );
            assert_eq!(
                attr(tab, "tabindex"),
                Some(if active { "0" } else { "-1" }),
                "{tab}"
            );
            assert!(tab.contains(" data-noscroll"), "{tab}");
        }
        assert_has_classes(
            attr(tabs[0], "class").unwrap(),
            "border-b-2 border-brand-600 bg-brand-50 text-brand-700 font-semibold",
        );
        assert_has_classes(
            attr(tabs[1], "class").unwrap(),
            "border-b-2 border-transparent text-ink-muted",
        );
    }

    #[test]
    fn tabs_are_40px_tall() {
        let html = render_at("/panel/vacaciones", || {
            view! { <Tabs tabs=vacaciones() label="Vacaciones"/> }
        });

        for tab in tags_with(&html, r#"role="tab""#) {
            let class = attr(tab, "class").unwrap();
            assert_has_classes(class, "h-10 px-2 text-sm font-semibold");
            assert!(!class.split_whitespace().any(|c| c == "py-3"), "{class}");
        }
    }

    #[test]
    fn active_tab_comes_from_the_url() {
        let html = render_at("/panel/vacaciones?tab=equipo", || {
            view! { <Tabs tabs=vacaciones() label="Vacaciones"/> }
        });

        let selected: Vec<_> = tags_with(&html, r#"role="tab""#)
            .into_iter()
            .map(|t| attr(t, "aria-selected").unwrap())
            .collect();
        assert_eq!(selected, ["false", "true", "false"], "{html}");
    }

    #[test]
    fn unknown_tab_in_the_url_falls_back_to_the_first() {
        let html = render_at("/panel/vacaciones?tab=otra", || {
            view! { <Tabs tabs=vacaciones() label="Vacaciones"/> }
        });

        let selected: Vec<_> = tags_with(&html, r#"role="tab""#)
            .into_iter()
            .map(|t| attr(t, "aria-selected").unwrap())
            .collect();
        assert_eq!(selected, ["true", "false", "false"], "{html}");
    }

    #[test]
    fn tab_links_keep_the_other_query_params() {
        let html = render_at("/panel/personas?q=ana&tab=activos", || {
            view! {
                <Tabs
                    tabs=vec![Tab::new("activos", "Activos"), Tab::new("inactivos", "Inactivos")]
                    label="Estado"
                />
            }
        });

        let tabs = tags_with(&html, r#"role="tab""#);
        assert_eq!(
            attr(tabs[0], "href"),
            Some("/panel/personas?q=ana&amp;tab=activos")
        );
        assert_eq!(
            attr(tabs[1], "href"),
            Some("/panel/personas?q=ana&amp;tab=inactivos")
        );
    }

    #[test]
    fn counter_badge_follows_the_label() {
        let html = render_at("/panel/vacaciones?tab=equipo", || {
            view! { <Tabs tabs=vacaciones() label="Vacaciones"/> }
        });

        let label_at = html.find("Mi equipo").unwrap();
        let badge = tags_with(&html, "rounded-pill");
        assert_eq!(badge.len(), 1, "{html}");
        let badge_at = html.find(badge[0]).unwrap();
        assert!(label_at < badge_at, "{html}");
        assert!(
            html[badge_at..].starts_with(&format!("{}3</span>", badge[0])),
            "{html}"
        );
        assert_has_classes(
            attr(badge[0], "class").unwrap(),
            "bg-brand-600 text-on-brand text-xs",
        );
    }

    #[test]
    fn custom_param_ids_and_panel() {
        let html = render_at("/panel/turnos?vista=semana", || {
            view! {
                <Tabs
                    tabs=vec![Tab::new("dia", "Día"), Tab::new("semana", "Semana")]
                    label="Vista"
                    param="vista"
                    panel_id="turnos-panel"
                />
            }
        });

        let tabs = tags_with(&html, r#"role="tab""#);
        assert_eq!(attr(tabs[0], "href"), Some("/panel/turnos?vista=dia"));
        assert_eq!(attr(tabs[1], "aria-selected"), Some("true"));
        assert_eq!(attr(tabs[0], "id"), Some("vista-tab-dia"));
        assert_eq!(attr(tabs[1], "id"), Some("vista-tab-semana"));
        for tab in tabs {
            assert_eq!(attr(tab, "aria-controls"), Some("turnos-panel"), "{tab}");
        }
    }

    #[test]
    fn use_active_tab_reads_the_url() {
        #[component]
        fn Panel() -> impl IntoView {
            let active = use_active_tab("tab", &vacaciones());
            view! { <p>{move || active.get()}</p> }
        }

        let html = render_at("/panel/vacaciones?tab=calendario", || view! { <Panel/> });
        assert!(html.contains(">calendario<"), "{html}");
        let html = render_at("/panel/vacaciones", || view! { <Panel/> });
        assert!(html.contains(">mias<"), "{html}");
    }

    #[test]
    fn arrow_keys_move_and_wrap() {
        assert_eq!(arrow_target(3, 0, "ArrowRight"), Some(1));
        assert_eq!(arrow_target(3, 2, "ArrowRight"), Some(0));
        assert_eq!(arrow_target(3, 0, "ArrowLeft"), Some(2));
        assert_eq!(arrow_target(3, 2, "ArrowLeft"), Some(1));
        assert_eq!(arrow_target(3, 1, "Home"), Some(0));
        assert_eq!(arrow_target(3, 1, "End"), Some(2));
        assert_eq!(arrow_target(3, 1, "Enter"), None);
        assert_eq!(arrow_target(0, 0, "ArrowRight"), None);
    }

    #[test]
    fn tab_href_replaces_only_its_param() {
        let mut query = ParamsMap::new();
        query.insert("q", "ana pérez".to_owned());
        query.insert("tab", "a".to_owned());
        assert_eq!(
            tab_href("/panel/personas", &query, "tab", "b"),
            "/panel/personas?q=ana%20p%C3%A9rez&tab=b"
        );
        assert_eq!(
            tab_href("/panel", &ParamsMap::new(), "tab", "x"),
            "/panel?tab=x"
        );
    }
}

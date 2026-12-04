//! Light sidebar of the collaborator app (F0-20) with collapsible groups
//! and a rail mode (F0-21).

use super::nav::{active_route, items_for, NavGroup, NavItem};
use super::prefs::ShellPrefs;
use crate::auth::Role;
use crate::ui::{ButtonVariant, Icon, IconButton, IconName};
use leptos::prelude::*;
use leptos_router::hooks::use_location;

/// Id of the desktop sidebar (`<aside>`), controlled by [`RailToggle`].
pub const SIDEBAR_ID: &str = "menu-lateral";

/// Classes shared by every entry.
const ENTRY: &str = "flex items-center gap-3 h-11 rounded-xl px-3 text-sm transition-colors";
/// The current entry: full-width soft pill, no side bar or colored text.
const ENTRY_CURRENT: &str = "bg-sidebar-collab-active text-sidebar-collab-ink-active font-semibold";
/// Any other entry.
const ENTRY_IDLE: &str = "font-medium hover:bg-surface-muted hover:text-ink";
/// Header of a group: its title plus the collapse chevron.
const GROUP_TOGGLE: &str =
    "flex w-full items-center justify-between gap-2 rounded-control px-3 py-1 \
    text-xs font-semibold uppercase tracking-wide text-ink-subtle hover:text-ink \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// Route of the entry the current URL belongs to, among `items`; follows
/// client-side navigation.
pub(crate) fn use_active_entry(items: Vec<NavItem>) -> Memo<Option<&'static str>> {
    let pathname = use_location().pathname;
    Memo::new(move |_| active_route(&items, &pathname.get()))
}

/// Desktop sidebar of the collaborator app: 280 px (`w-sidebar`), light
/// surface, the entries `role` sees grouped under collapsible headers, each
/// an icon + label row. The entry of the current URL wears the pill and
/// `aria-current="page"`; it follows client-side navigation, since the shell
/// persists across pages. In rail mode ([`ShellPrefs`]) it narrows to 72 px
/// (`w-rail`) and shows only the icons, each entry keeping its label for
/// assistive technology and as a tooltip.
#[component]
pub fn Sidebar(role: Role) -> impl IntoView {
    let prefs = ShellPrefs::get();
    let items = items_for(role);
    let active = use_active_entry(items.clone());
    let rail = Signal::derive(move || prefs.rail());

    view! {
        <aside
            id=SIDEBAR_ID
            class=move || {
                format!(
                    "hidden lg:flex lg:flex-col lg:sticky lg:top-0 {} shrink-0 h-screen bg-sidebar-collab text-sidebar-collab-ink border-r border-line transition-[width]",
                    if rail.get() { "w-rail" } else { "w-sidebar" },
                )
            }
        >
            <div class=move || {
                format!(
                    "flex items-center h-topbar shrink-0 border-b border-line {}",
                    if rail.get() { "justify-center" } else { "px-6" },
                )
            }>
                <span class="text-xl font-bold text-ink">
                    <span aria-hidden="true" class=move || if rail.get() { "" } else { "hidden" }>
                        "N"
                    </span>
                    <span class=move || if rail.get() { "sr-only" } else { "" }>"Nexo"</span>
                </span>
            </div>
            <SidebarNav items active rail id_prefix="nav"/>
        </aside>
    }
}

/// The grouped entries, shared by the desktop sidebar and the mobile
/// drawer. Each group header is a disclosure button (`aria-expanded`,
/// `aria-controls` its list) whose state lives in [`ShellPrefs`]. In rail
/// mode the headers are hidden and every list is shown. `id_prefix` keeps
/// the ids unique when both copies are in the page.
#[component]
pub(crate) fn SidebarNav(
    /// The entries, in display order.
    items: Vec<NavItem>,
    /// Route of the current entry.
    active: Memo<Option<&'static str>>,
    /// Icons-only mode.
    #[prop(into)]
    rail: Signal<bool>,
    /// Prefix of the group ids (`<prefix>-grupo-<slug>`).
    id_prefix: &'static str,
    /// Called when an entry is followed (closes the mobile drawer).
    #[prop(optional, into)]
    on_navigate: Option<Callback<()>>,
) -> impl IntoView {
    let prefs = ShellPrefs::get();
    let groups = NavGroup::ALL
        .into_iter()
        .filter_map(|group| {
            let entries: Vec<NavItem> = items
                .iter()
                .filter(|item| item.group == group)
                .copied()
                .collect();
            (!entries.is_empty()).then(|| {
                let header_id = format!("{id_prefix}-grupo-{}", group.slug());
                let list_id = format!("{header_id}-lista");
                let collapsed = move || prefs.is_collapsed(group);
                view! {
                    <div class=move || {
                        if rail.get() {
                            "mt-3 first:mt-0 border-t border-line pt-3 first:border-t-0 first:pt-0"
                        } else {
                            "mt-5 first:mt-0"
                        }
                    }>
                        <button
                            type="button"
                            id=header_id.clone()
                            aria-expanded=move || if collapsed() { "false" } else { "true" }
                            aria-controls=list_id.clone()
                            class=move || {
                                format!("{GROUP_TOGGLE}{}", if rail.get() { " hidden" } else { "" })
                            }
                            on:click=move |_| prefs.toggle_group(group)
                        >
                            <span class="truncate">{group.label()}</span>
                            <span class=move || {
                                if collapsed() {
                                    "inline-flex shrink-0 transition-transform -rotate-90"
                                } else {
                                    "inline-flex shrink-0 transition-transform"
                                }
                            }>
                                <Icon name=IconName::ChevronDown size=16/>
                            </span>
                        </button>
                        <ul
                            id=list_id
                            aria-labelledby=header_id
                            hidden=move || collapsed() && !rail.get()
                            class="mt-1 space-y-1"
                        >
                            {entries
                                .into_iter()
                                .map(|item| view! { <SidebarEntry item active rail on_navigate/> })
                                .collect_view()}
                        </ul>
                    </div>
                }
            })
        })
        .collect_view();

    view! {
        <nav aria-label="Navegación principal" class="flex-1 overflow-y-auto px-3 py-4">
            {groups}
        </nav>
    }
}

/// One icon + label row; current when its route is the active one. In rail
/// mode the label is visually hidden and doubles as the tooltip.
#[component]
fn SidebarEntry(
    item: NavItem,
    active: Memo<Option<&'static str>>,
    rail: Signal<bool>,
    on_navigate: Option<Callback<()>>,
) -> impl IntoView {
    let route = item.route;
    let label = item.label;
    let icon: IconName = item.icon;
    let current = move || active.get() == Some(route);
    view! {
        <li>
            <a
                href=route
                aria-current=move || current().then_some("page")
                title=move || rail.get().then_some(label)
                class=move || {
                    format!(
                        "{ENTRY} {}{}",
                        if current() { ENTRY_CURRENT } else { ENTRY_IDLE },
                        if rail.get() { " justify-center" } else { "" },
                    )
                }
                on:click=move |_| {
                    if let Some(on_navigate) = on_navigate {
                        on_navigate.run(());
                    }
                }
            >
                <Icon name=icon class="shrink-0"/>
                <span class=move || if rail.get() { "sr-only" } else { "truncate" }>{label}</span>
            </a>
        </li>
    }
}

/// Hamburger of the top bar on desktop: switches the sidebar between full
/// width and rail mode, and remembers the choice ([`ShellPrefs`]).
#[component]
pub fn RailToggle() -> impl IntoView {
    let prefs = ShellPrefs::get();
    view! {
        <div class="hidden lg:block">
            <IconButton
                icon=IconName::Menu
                label="Menú lateral"
                variant=ButtonVariant::Text
                attr:aria-controls=SIDEBAR_ID
                attr:aria-expanded=move || if prefs.rail() { "false" } else { "true" }
                on:click=move |_| prefs.toggle_rail()
            />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::nav::COLLAB_NAV;

    /// Renders the admin navigation (every entry) with the given
    /// preferences, on `/panel/noticias`.
    fn render_nav(rail: bool, collapsed: Vec<NavGroup>, id_prefix: &'static str) -> String {
        Owner::new().with(|| {
            provide_context(ShellPrefs::new(rail, collapsed));
            let active = Memo::new(|_| Some("/panel/noticias"));
            view! { <SidebarNav items=items_for(Role::Admin) active rail id_prefix/> }
                .into_view()
                .to_html()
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

    fn has_class(tag: &str, class: &str) -> bool {
        attr(tag, "class").is_some_and(|c| c.split_whitespace().any(|c| c == class))
    }

    #[test]
    fn expanded_groups_are_open_disclosures() {
        let html = render_nav(false, Vec::new(), "nav");

        for group in NavGroup::ALL {
            let header = tags_with(&html, &format!(r#"id="nav-grupo-{}""#, group.slug()))[0];
            assert!(header.starts_with(r#"<button type="button""#), "{header}");
            assert_eq!(attr(header, "aria-expanded"), Some("true"), "{header}");
            let list_id = format!("nav-grupo-{}-lista", group.slug());
            assert_eq!(attr(header, "aria-controls"), Some(list_id.as_str()));
            assert!(!has_class(header, "hidden"), "{header}");
            let list = tags_with(&html, &format!(r#"id="{list_id}""#))[0];
            assert!(!list.contains(" hidden"), "{list}");
        }
        assert_eq!(
            html.matches(r#"data-icon="chevron-down""#).count(),
            NavGroup::ALL.len()
        );
        for link in tags_with(&html, "<a ") {
            assert_eq!(
                attr(link, "title"),
                None,
                "no tooltip when expanded: {link}"
            );
        }
        assert_eq!(
            html.matches(r#"<span class="truncate">"#).count(),
            NavGroup::ALL.len() + COLLAB_NAV.len()
        );
        assert!(!html.contains("sr-only"), "{html}");
    }

    #[test]
    fn collapsed_group_hides_its_list_only() {
        let html = render_nav(false, vec![NavGroup::MiTrabajo], "nav");

        let header = tags_with(&html, r#"id="nav-grupo-mi-trabajo""#)[0];
        assert_eq!(attr(header, "aria-expanded"), Some("false"), "{header}");
        let list = tags_with(&html, r#"id="nav-grupo-mi-trabajo-lista""#)[0];
        assert!(list.contains(" hidden"), "{list}");
        assert_eq!(html.matches("-rotate-90").count(), 1, "one turned chevron");
        for open in ["comunicacion", "personas"] {
            let header = tags_with(&html, &format!(r#"id="nav-grupo-{open}""#))[0];
            assert_eq!(attr(header, "aria-expanded"), Some("true"), "{header}");
            let list = tags_with(&html, &format!(r#"id="nav-grupo-{open}-lista""#))[0];
            assert!(!list.contains(" hidden"), "{list}");
        }
    }

    #[test]
    fn rail_shows_icons_with_labels_for_assistive_tech_and_tooltips() {
        let html = render_nav(true, vec![NavGroup::MiTrabajo], "nav");

        let links = tags_with(&html, "<a ");
        assert_eq!(links.len(), COLLAB_NAV.len(), "{html}");
        for (link, item) in links.iter().zip(COLLAB_NAV) {
            assert_eq!(attr(link, "title"), Some(item.label), "{link}");
            assert!(has_class(link, "justify-center"), "{link}");
            assert!(
                html.contains(&format!(r#"<span class="sr-only">{}</span>"#, item.label)),
                "{} keeps its accessible name: {html}",
                item.label
            );
        }
        // Headers are hidden and every list is shown, even a collapsed one.
        for header in tags_with(&html, "aria-controls=") {
            assert!(has_class(header, "hidden"), "{header}");
        }
        for list in tags_with(&html, "<ul") {
            assert!(!list.contains(" hidden"), "{list}");
        }
        // Only the (hidden) group titles keep the truncating label.
        assert_eq!(
            html.matches(r#"<span class="truncate">"#).count(),
            NavGroup::ALL.len()
        );
    }

    #[test]
    fn id_prefix_keeps_two_copies_apart() {
        let html = render_nav(false, Vec::new(), "nav-movil");

        let header = tags_with(&html, r#"id="nav-movil-grupo-personas""#)[0];
        assert_eq!(
            attr(header, "aria-controls"),
            Some("nav-movil-grupo-personas-lista")
        );
        assert!(!html.contains(r#"id="nav-grupo-"#), "{html}");
    }

    #[test]
    fn current_entry_keeps_the_pill() {
        let html = render_nav(false, Vec::new(), "nav");

        let current = tags_with(&html, r#"aria-current="page""#);
        assert_eq!(current.len(), 1, "{html}");
        assert_eq!(attr(current[0], "href"), Some("/panel/noticias"));
        assert!(has_class(current[0], "bg-sidebar-collab-active"));
    }

    #[test]
    fn rail_toggle_reports_the_sidebar_state() {
        for (rail, expanded) in [(false, "true"), (true, "false")] {
            let html = Owner::new().with(|| {
                provide_context(ShellPrefs::new(rail, Vec::new()));
                view! { <RailToggle/> }.into_view().to_html()
            });
            let button = tags_with(&html, "<button")[0];
            assert_eq!(attr(button, "aria-controls"), Some(SIDEBAR_ID), "{button}");
            assert_eq!(attr(button, "aria-expanded"), Some(expanded), "{button}");
            assert_eq!(attr(button, "aria-label"), Some("Menú lateral"));
            assert!(html.contains(r#"data-icon="menu""#), "{html}");
        }
    }
}

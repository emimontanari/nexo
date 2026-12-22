//! Sidebar of both shells: light in the collaborator app (F0-20), dark in
//! the admin console (F0-24), with collapsible groups and a rail mode
//! (F0-21). It sits below the full-width top bar (muro-humand S3, artboard
//! `design/muro-humand/01-muro-desktop.html`): 280 px, 16 px inset, 48 px
//! rows with radius 16 and 16/600 text, the 24 px icon at x = 24 and the
//! label at x = 56.

use super::nav::{active_route, NavGroup, NavItem, ShellKind};
use super::prefs::ShellPrefs;
use crate::auth::Role;
use crate::permissions::Held;
use crate::ui::{ButtonVariant, Icon, IconButton, IconName};
use leptos::prelude::*;
use leptos_router::hooks::use_location;

/// Id of the desktop sidebar (`<aside>`), controlled by [`RailToggle`].
pub const SIDEBAR_ID: &str = "menu-lateral";

/// Size of the entry icons (px).
const ENTRY_ICON: u32 = 24;
/// Classes shared by every entry: 48 px row, radius 16 (`rounded-card`),
/// 16/600 text; with the nav's 16 px inset, `px-2` puts the 24 px icon at
/// x = 24 and `gap-2` the label at x = 56.
const ENTRY: &str = "flex h-12 items-center gap-2 rounded-card px-2 text-base font-semibold \
    transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600";
/// Header of a group: its title plus the collapse chevron (32 px tall).
const GROUP_TOGGLE: &str = "flex h-8 w-full items-center justify-between gap-2 rounded-control \
    px-2.5 text-xs font-semibold uppercase tracking-wide \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// Colors of one sidebar tone (the `sidebar-collab` / `sidebar-admin`
/// tokens), written as whole class names so Tailwind finds them.
struct Tone {
    /// The `<aside>`: surface, ink and its right border.
    aside: &'static str,
    /// The current entry: soft pill, dark ink and (light tone) a brand icon.
    current: &'static str,
    /// Any other entry.
    idle: &'static str,
    /// The group headers.
    group: &'static str,
}

/// Light tone of the collaborator app.
const COLLAB_TONE: Tone = Tone {
    aside: "bg-sidebar-collab text-sidebar-collab-ink border-r border-line",
    current: "bg-sidebar-collab-active text-sidebar-collab-ink-active [&>svg]:text-brand-600",
    idle: "text-ink-muted hover:bg-surface-muted hover:text-ink",
    // `ink-muted` (slate-600, ~7.6:1 on white) instead of `ink-subtle`
    // (slate-400, ~2.5:1): the titles must pass AA.
    group: "text-ink-muted hover:text-ink",
};

/// Dark tone of the admin console.
const ADMIN_TONE: Tone = Tone {
    aside: "bg-sidebar-admin text-sidebar-admin-ink border-r border-sidebar-admin-active",
    current: "bg-sidebar-admin-active text-white",
    idle: "text-sidebar-admin-ink-muted hover:bg-sidebar-admin-active hover:text-sidebar-admin-ink",
    group: "text-sidebar-admin-ink-muted hover:text-sidebar-admin-ink",
};

fn tone(kind: ShellKind) -> &'static Tone {
    match kind {
        ShellKind::Collab => &COLLAB_TONE,
        ShellKind::Admin => &ADMIN_TONE,
    }
}

/// Route of the entry the current URL belongs to, among `items`; follows
/// client-side navigation.
pub(crate) fn use_active_entry(items: Vec<NavItem>) -> Memo<Option<&'static str>> {
    let pathname = use_location().pathname;
    Memo::new(move |_| active_route(&items, &pathname.get()))
}

/// Desktop sidebar of a shell, below the top bar (sticky at
/// `top-topbar`, as tall as the viewport minus the top bar, its own
/// scroll): 280 px (`w-sidebar`), the entries of the
/// `kind` shell that `role` sees grouped under collapsible headers, each an
/// icon + label row; light in the collaborator app, dark in the admin
/// console. The entry of the current URL wears the pill and
/// `aria-current="page"`; it follows client-side navigation, since the shell
/// persists across pages. In rail mode ([`ShellPrefs`]) it narrows to 72 px
/// (`w-rail`) and shows only the icons, each entry keeping its label for
/// assistive technology and as a tooltip.
#[component]
pub fn Sidebar(
    /// Role of the signed-in user.
    role: Role,
    /// What the signed-in user holds.
    held: Held,
    /// The shell (collaborator app by default).
    #[prop(optional)]
    kind: ShellKind,
) -> impl IntoView {
    let prefs = ShellPrefs::get();
    let items = kind.items_for(role, &held);
    let active = use_active_entry(items.clone());
    let rail = Signal::derive(move || prefs.rail());
    let colors = tone(kind);

    view! {
        <aside
            id=SIDEBAR_ID
            class=move || {
                format!(
                    "hidden lg:flex lg:flex-col lg:sticky lg:top-topbar {} shrink-0 \
                    h-[calc(100vh_-_var(--spacing-topbar))] {} transition-[width]",
                    if rail.get() { "w-rail" } else { "w-sidebar" },
                    colors.aside,
                )
            }
        >
            <SidebarNav items active rail id_prefix="nav" tone=kind/>
        </aside>
    }
}

/// The grouped entries, shared by the desktop sidebar and the mobile
/// drawer. Each group header is a disclosure button (`aria-expanded`,
/// `aria-controls` its list) whose state lives in [`ShellPrefs`]. In rail
/// mode the headers are hidden and every list is shown. `id_prefix` keeps
/// the ids unique when both copies are in the page; `tone` picks the light
/// (default, also used in the mobile drawer) or the dark colors.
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
    /// Colors: the shell whose sidebar tone to use.
    #[prop(optional)]
    tone: ShellKind,
) -> impl IntoView {
    let prefs = ShellPrefs::get();
    let colors = self::tone(tone);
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
                            "mt-4 first:mt-0"
                        }
                    }>
                        <button
                            type="button"
                            id=header_id.clone()
                            aria-expanded=move || if collapsed() { "false" } else { "true" }
                            aria-controls=list_id.clone()
                            class=move || {
                                format!(
                                    "{GROUP_TOGGLE} {}{}",
                                    colors.group,
                                    if rail.get() { " hidden" } else { "" },
                                )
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
                            class="mt-1 space-y-3.25"
                        >
                            {entries
                                .into_iter()
                                .map(|item| {
                                    view! { <SidebarEntry item active rail on_navigate colors/> }
                                })
                                .collect_view()}
                        </ul>
                    </div>
                }
            })
        })
        .collect_view();

    // 16 px inset (12 px in the 72 px rail, so the 48 px rows stay centered).
    view! {
        <nav
            aria-label="Navegación principal"
            class=move || {
                if rail.get() {
                    "flex-1 overflow-y-auto px-3 pt-3 pb-6"
                } else {
                    "flex-1 overflow-y-auto px-4 pt-3 pb-6"
                }
            }
        >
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
    colors: &'static Tone,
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
                        if current() { colors.current } else { colors.idle },
                        if rail.get() { " justify-center" } else { "" },
                    )
                }
                on:click=move |_| {
                    if let Some(on_navigate) = on_navigate {
                        on_navigate.run(());
                    }
                }
            >
                <Icon name=icon size=ENTRY_ICON class="shrink-0"/>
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
    use crate::shell::nav::{items_for, ADMIN_NAV, COLLAB_NAV};
    use crate::test_support::{attr, has_class, open_tags as tags_with};

    /// The groups the collaborator navigation uses, in sidebar order (the
    /// admin-only ones never render there).
    fn collab_groups() -> Vec<NavGroup> {
        NavGroup::ALL
            .into_iter()
            .filter(|group| COLLAB_NAV.iter().any(|item| item.group == *group))
            .collect()
    }

    /// Renders the admin navigation (every entry) with the given
    /// preferences, on `/panel/noticias`.
    fn render_nav(rail: bool, collapsed: Vec<NavGroup>, id_prefix: &'static str) -> String {
        Owner::new().with(|| {
            provide_context(ShellPrefs::new(rail, collapsed));
            let active = Memo::new(|_| Some("/panel/noticias"));
            view! { <SidebarNav items=items_for(Role::Admin, &Held::of(crate::permissions::Permission::all())) active rail id_prefix/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn expanded_groups_are_open_disclosures() {
        let html = render_nav(false, Vec::new(), "nav");

        for group in collab_groups() {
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
            collab_groups().len()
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
            collab_groups().len() + COLLAB_NAV.len()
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
            collab_groups().len()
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
    fn admin_tone_is_dark_and_keeps_the_pill() {
        let html = Owner::new().with(|| {
            provide_context(ShellPrefs::new(false, Vec::new()));
            let active = Memo::new(|_| Some(ADMIN_NAV[0].route));
            view! {
                <SidebarNav
                    items=ShellKind::Admin.items_for(Role::Admin, &Held::of(crate::permissions::Permission::all()))
                    active
                    rail=false
                    id_prefix="nav"
                    tone=ShellKind::Admin
                />
            }
            .into_view()
            .to_html()
        });

        let current = tags_with(&html, r#"aria-current="page""#);
        assert_eq!(current.len(), 1, "{html}");
        assert_eq!(attr(current[0], "href"), Some(ADMIN_NAV[0].route));
        assert!(has_class(current[0], "bg-sidebar-admin-active"), "{html}");
        assert!(!html.contains("sidebar-collab"), "{html}");
        let header = tags_with(&html, r#"id="nav-grupo-personas""#)[0];
        assert!(
            has_class(header, "text-sidebar-admin-ink-muted"),
            "{header}"
        );
    }

    #[test]
    fn entries_and_group_titles_follow_the_artboard_measurements() {
        let html = render_nav(false, Vec::new(), "nav");

        // 16 px inset (the pill's margin), 48 px rows, radius 16, 16/600,
        // a 24 px icon at x = 16 + 8 and its label at x = 24 + 24 + 8.
        let nav = tags_with(&html, "<nav")[0];
        assert!(has_class(nav, "px-4"), "{nav}");
        for link in tags_with(&html, "<a ") {
            for class in [
                "h-12",
                "rounded-card",
                "px-2",
                "gap-2",
                "text-base",
                "font-semibold",
            ] {
                assert!(has_class(link, class), "{class}: {link}");
            }
        }
        assert_eq!(
            html.matches(r#"width="24" height="24""#).count(),
            COLLAB_NAV.len(),
            "24 px entry icons: {html}"
        );
        // Group titles: AA-contrast ink (ink-muted, not ink-subtle).
        for group in collab_groups() {
            let header = tags_with(&html, &format!(r#"id="nav-grupo-{}""#, group.slug()))[0];
            assert!(has_class(header, "text-ink-muted"), "{header}");
            assert!(!has_class(header, "text-ink-subtle"), "{header}");
            assert!(has_class(header, "h-8"), "{header}");
        }
        // The current entry: pill, dark ink, brand-colored icon.
        let current = tags_with(&html, r#"aria-current="page""#)[0];
        assert!(
            has_class(current, "text-sidebar-collab-ink-active"),
            "{current}"
        );
        // `[&>svg]:text-brand-600`, escaped in the attribute.
        assert!(
            has_class(current, "[&amp;&gt;svg]:text-brand-600"),
            "{current}"
        );

        // Rail: 72 px wide, 12 px inset, so the 48 px rows stay centered.
        let rail = render_nav(true, Vec::new(), "nav");
        let nav = tags_with(&rail, "<nav")[0];
        assert!(has_class(nav, "px-3"), "{nav}");
        assert!(!has_class(nav, "px-4"), "{nav}");
    }

    #[test]
    fn sidebar_sits_below_the_top_bar_without_a_logo_block() {
        use leptos_router::components::Router;
        use leptos_router::location::RequestUrl;

        let html = Owner::new().with(|| {
            provide_context(RequestUrl::new("/panel/noticias"));
            provide_context(ShellPrefs::new(false, Vec::new()));
            view! {
                <Router>
                    <Sidebar role=Role::Employee held=Held::default()/>
                </Router>
            }
            .to_html()
        });

        let aside = tags_with(&html, "<aside")[0];
        for class in ["lg:sticky", "lg:top-topbar", "w-sidebar"] {
            assert!(has_class(aside, class), "{class}: {aside}");
        }
        assert!(!html.contains("h-topbar"), "no logo block: {html}");
        assert!(!html.contains(">Nexo<"), "no product name: {html}");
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

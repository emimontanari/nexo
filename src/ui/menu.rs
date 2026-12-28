//! Menus (F0-04, issue #21).
//!
//! - [`KebabMenu`]: a three-dots [`IconButton`] that opens a menu of actions
//!   (end of a table row, a card or a page header; README §2.6 "Kebab").
//! - [`SplitButton`]: a main action plus a chevron that opens the same menu
//!   with its variants (README §2.7 "Alta en varias vías").
//! - [`MenuButton`]: the same menu behind any content as its trigger (a
//!   cell of a grid, an icon of a toolbar).
//!
//! An item may carry a line under its label that says what it does
//! ([`MenuItem::with_detail`]).
//!
//! Both follow the WAI-ARIA menu button pattern. The trigger has
//! `aria-haspopup="menu"`, `aria-expanded` and, while open,
//! `aria-controls`; the menu is `role="menu"`, labelled by the trigger, and
//! its items are `role="menuitem"` buttons with roving focus. Clicking the
//! trigger opens the menu on its first item; ArrowDown/ArrowUp on the
//! trigger open it on the first/last item. Inside the menu ArrowDown and
//! ArrowUp move (wrapping and skipping disabled items), Home/End jump to
//! the ends, Escape closes it and returns focus to the trigger, Tab closes
//! it. A click outside closes it; choosing an item closes it, returns focus
//! to the trigger and calls `on_select` with the item's key.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::either::Either;
use leptos::html;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

use super::button::{Button, ButtonSize, ButtonVariant, IconButton};
use super::form::field_id;
use super::icon::{Icon, IconName};

/// One action of a [`KebabMenu`] or [`SplitButton`] menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    /// Passed to `on_select` when the item is chosen.
    pub key: String,
    /// Visible text.
    pub label: String,
    /// Decorative icon before the label.
    pub icon: Option<IconName>,
    /// Destructive action (red text).
    pub danger: bool,
    /// Shown but not selectable (skipped by the keyboard).
    pub disabled: bool,
    /// A line under the label that says what the item does.
    pub detail: Option<String>,
}

impl MenuItem {
    /// An enabled item with its key and visible text.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon: None,
            danger: false,
            disabled: false,
            detail: None,
        }
    }

    /// Adds a line under the label that says what the item does.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Adds a decorative icon before the label.
    pub fn with_icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Marks the item as destructive.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Marks the item as not selectable.
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

/// Three-dots button that opens a menu of actions.
#[component]
pub fn KebabMenu(
    /// The actions, in order.
    items: Vec<MenuItem>,
    /// Called with the key of the chosen item.
    #[prop(into)]
    on_select: Callback<String>,
    /// Accessible name of the trigger (also its tooltip).
    #[prop(default = "Más acciones".into(), into)]
    label: String,
    /// Side of the trigger.
    #[prop(optional)]
    size: ButtonSize,
    /// Base of the trigger and menu ids (`<id>-trigger`, `<id>-menu`);
    /// generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
) -> impl IntoView {
    let menu = Menu::new(id, &items);
    menu.close_on_outside_click();
    view! {
        <div node_ref=menu.root class="relative inline-flex">
            <IconButton
                icon=IconName::EllipsisVertical
                label=label
                variant=ButtonVariant::Text
                size=size
                attr:id=menu.trigger_id()
                attr:aria-haspopup="menu"
                attr:aria-expanded=move || menu.expanded()
                attr:aria-controls=move || menu.controls()
                on:click=move |_| menu.toggle()
                on:keydown=move |ev| menu.on_trigger_keydown(&ev)
            />
            {move || menu.open.get().then(|| menu_list(menu, items.clone(), on_select))}
        </div>
    }
}

/// Main action plus a chevron that opens a menu with its variants.
#[component]
pub fn SplitButton(
    /// The variants in the menu, in order.
    items: Vec<MenuItem>,
    /// Called with the key of the chosen variant.
    #[prop(into)]
    on_select: Callback<String>,
    /// Called when the main action is pressed.
    #[prop(optional, into)]
    on_click: Option<Callback<()>>,
    /// Accessible name of the chevron (also its tooltip).
    #[prop(default = "Más opciones".into(), into)]
    menu_label: String,
    /// Visual style of both parts.
    #[prop(optional)]
    variant: ButtonVariant,
    /// Height of both parts.
    #[prop(optional)]
    size: ButtonSize,
    /// Icon before the main label.
    #[prop(optional)]
    icon: Option<IconName>,
    /// Disables both parts.
    #[prop(optional, into)]
    disabled: Signal<bool>,
    /// Base of the trigger and menu ids; generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// Label of the main action.
    children: Children,
) -> impl IntoView {
    let menu = Menu::new(id, &items);
    menu.close_on_outside_click();
    // Filled halves get a light divider; outlined ones share one border.
    let divider = match variant {
        ButtonVariant::Primary | ButtonVariant::Danger => "rounded-l-none border-l-on-brand/40",
        ButtonVariant::Outline | ButtonVariant::Text => "-ml-px rounded-l-none",
    };
    // Same icon sizes as `Button` (`Option` cannot feed its optional prop).
    let icon_px = match size {
        ButtonSize::Sm => 16,
        ButtonSize::Md => 18,
        ButtonSize::Lg => 20,
    };
    let icon = icon.map(|name| view! { <Icon name=name size=icon_px class="shrink-0"/> });
    view! {
        <div node_ref=menu.root class="relative inline-flex">
            <Button
                variant=variant
                size=size
                disabled=disabled
                class="rounded-r-none"
                on:click=move |_| {
                    if let Some(on_click) = on_click {
                        on_click.run(());
                    }
                }
            >
                {icon}
                {children()}
            </Button>
            <IconButton
                icon=IconName::ChevronDown
                label=menu_label
                variant=variant
                size=size
                disabled=disabled
                class=divider
                attr:id=menu.trigger_id()
                attr:aria-haspopup="menu"
                attr:aria-expanded=move || menu.expanded()
                attr:aria-controls=move || menu.controls()
                on:click=move |_| menu.toggle()
                on:keydown=move |ev| menu.on_trigger_keydown(&ev)
            />
            {move || menu.open.get().then(|| menu_list(menu, items.clone(), on_select))}
        </div>
    }
}

/// A menu whose trigger is the given content: a grid cell, a toolbar icon.
/// Same pattern, keyboard and outside click as [`KebabMenu`].
#[component]
pub fn MenuButton(
    /// The actions, in order.
    items: Vec<MenuItem>,
    /// Called with the key of the chosen item.
    #[prop(into)]
    on_select: Callback<String>,
    /// Accessible name of the trigger (it also names the menu).
    #[prop(into)]
    label: String,
    /// Classes of the trigger.
    #[prop(optional, into)]
    class: Option<String>,
    /// Layout of the wrapper of trigger and menu (`inline-flex` by
    /// default); it is always `relative`, the menu's anchor.
    #[prop(optional, into)]
    wrapper_class: Option<String>,
    /// Base of the trigger and menu ids; generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// Content of the trigger.
    children: Children,
) -> impl IntoView {
    let menu = Menu::new(id, &items);
    menu.close_on_outside_click();
    let wrapper = format!(
        "relative {}",
        wrapper_class.as_deref().unwrap_or("inline-flex")
    );
    view! {
        <div node_ref=menu.root class=wrapper>
            <button
                type="button"
                id=menu.trigger_id()
                class=class
                aria-label=label
                aria-haspopup="menu"
                aria-expanded=move || menu.expanded()
                aria-controls=move || menu.controls()
                on:click=move |_| menu.toggle()
                on:keydown=move |ev| menu.on_trigger_keydown(&ev)
            >
                {children()}
            </button>
            {move || menu.open.get().then(|| menu_list(menu, items.clone(), on_select))}
        </div>
    }
}

/// Which item gets the focus when the menu opens.
#[derive(Clone, Copy)]
enum Edge {
    First,
    Last,
}

/// State shared by a trigger and its menu.
#[derive(Clone, Copy)]
struct Menu {
    open: RwSignal<bool>,
    /// (trigger id, menu id).
    ids: StoredValue<(String, String)>,
    /// Wrapper of trigger and menu: presses inside it are not "outside".
    root: NodeRef<html::Div>,
    items: StoredValue<Vec<NodeRef<html::Button>>>,
    enabled: StoredValue<Vec<bool>>,
    /// Index of the focused item.
    current: StoredValue<Option<usize>>,
}

impl Menu {
    fn new(id: Option<String>, items: &[MenuItem]) -> Self {
        let base = field_id(id);
        Self {
            open: RwSignal::new(false),
            ids: StoredValue::new((format!("{base}-trigger"), format!("{base}-menu"))),
            root: NodeRef::new(),
            items: StoredValue::new(items.iter().map(|_| NodeRef::new()).collect()),
            enabled: StoredValue::new(items.iter().map(|item| !item.disabled).collect()),
            current: StoredValue::new(None),
        }
    }

    fn trigger_id(self) -> String {
        self.ids.with_value(|(trigger, _)| trigger.clone())
    }

    fn menu_id(self) -> String {
        self.ids.with_value(|(_, menu)| menu.clone())
    }

    fn expanded(self) -> &'static str {
        if self.open.get() {
            "true"
        } else {
            "false"
        }
    }

    fn controls(self) -> Option<String> {
        self.open.get().then(|| self.menu_id())
    }

    fn toggle(self) {
        if self.open.get_untracked() {
            self.close(false);
        } else {
            self.open_at(Edge::First);
        }
    }

    /// Opens the menu and, once it is rendered, focuses its first or last
    /// enabled item.
    fn open_at(self, edge: Edge) {
        self.open.set(true);
        let target = self.enabled.with_value(|enabled| match edge {
            Edge::First => enabled.iter().position(|&e| e),
            Edge::Last => enabled.iter().rposition(|&e| e),
        });
        request_animation_frame(move || self.focus_item(target));
    }

    fn focus_item(self, index: Option<usize>) {
        let item = index.and_then(|i| {
            self.items
                .with_value(|items| items.get(i).and_then(NodeRef::get_untracked))
        });
        if let Some(item) = item {
            let _ = item.focus();
        }
    }

    fn close(self, restore_focus: bool) {
        self.open.set(false);
        self.current.set_value(None);
        if restore_focus {
            let trigger = document()
                .get_element_by_id(&self.trigger_id())
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
            if let Some(trigger) = trigger {
                let _ = trigger.focus();
            }
        }
    }

    fn on_trigger_keydown(self, ev: &web_sys::KeyboardEvent) {
        // Enter and Space reach the trigger as a click.
        let edge = match ev.key().as_str() {
            "ArrowDown" => Edge::First,
            "ArrowUp" => Edge::Last,
            _ => return,
        };
        ev.prevent_default();
        self.open_at(edge);
    }

    fn on_menu_keydown(self, ev: &web_sys::KeyboardEvent) {
        let key = ev.key();
        match key.as_str() {
            "Escape" => {
                // Only this menu closes, not an enclosing drawer.
                ev.prevent_default();
                ev.stop_propagation();
                self.close(true);
            }
            "Tab" => self.close(false),
            _ => {
                let current = self.current.get_value();
                let target = self
                    .enabled
                    .with_value(|enabled| menu_target(enabled, current, &key));
                if target.is_some() {
                    ev.prevent_default();
                    self.focus_item(target);
                }
            }
        }
    }

    /// Closes the menu on a pointer press outside the trigger and menu.
    /// Installed from an effect, so it only runs in the browser.
    fn close_on_outside_click(self) {
        Effect::new(move |_| {
            let handle = window_event_listener(leptos::ev::pointerdown, move |ev| {
                if !self.open.get_untracked() {
                    return;
                }
                let Some(root) = self.root.get_untracked() else {
                    return;
                };
                let target = ev.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
                if !root.contains(target.as_ref()) {
                    self.close(false);
                }
            });
            on_cleanup(move || handle.remove());
        });
    }
}

/// Classes of the menu panel (below the trigger, right-aligned).
const MENU: &str = "absolute top-full right-0 z-40 mt-1 flex min-w-48 flex-col \
    rounded-control border border-line bg-surface py-1 shadow-overlay";

fn item_class(item: &MenuItem) -> String {
    let colors = if item.disabled {
        "cursor-not-allowed text-ink-subtle"
    } else if item.danger {
        "text-danger-fg hover:bg-danger-subtle focus-visible:bg-danger-subtle"
    } else {
        "text-ink hover:bg-surface-muted focus-visible:bg-surface-muted"
    };
    // As big as a finger on a phone.
    format!(
        "flex w-full items-center gap-2 px-3 py-2 max-sm:min-h-11 text-left text-sm font-medium \
         whitespace-nowrap outline-none {colors}"
    )
}

/// The open menu.
fn menu_list(menu: Menu, items: Vec<MenuItem>, on_select: Callback<String>) -> impl IntoView {
    let refs = menu.items.get_value();
    let entries = items
        .into_iter()
        .zip(refs)
        .enumerate()
        .map(|(index, (item, node_ref))| {
            let class = item_class(&item);
            let key = item.key;
            view! {
                <button
                    type="button"
                    role="menuitem"
                    tabindex="-1"
                    node_ref=node_ref
                    disabled=item.disabled
                    class=class
                    on:focus=move |_| menu.current.set_value(Some(index))
                    on:click=move |_| {
                        menu.close(true);
                        on_select.run(key.clone());
                    }
                >
                    {item.icon.map(|name| view! { <Icon name=name size=16 class="shrink-0"/> })}
                    {match item.detail {
                        None => Either::Left(item.label),
                        Some(detail) => Either::Right(view! {
                            <span class="flex flex-col">
                                <span>{item.label}</span>
                                <small class="text-xs font-normal whitespace-normal text-ink-muted">
                                    {detail}
                                </small>
                            </span>
                        }),
                    }}
                </button>
            }
        })
        .collect_view();
    view! {
        <div
            role="menu"
            id=menu.menu_id()
            aria-labelledby=menu.trigger_id()
            aria-orientation="vertical"
            class=MENU
            on:keydown=move |ev| menu.on_menu_keydown(&ev)
        >
            {entries}
        </div>
    }
}

/// Index of the item a key moves the focus to, if any: arrows wrap and
/// skip disabled items, Home/End jump to the first/last enabled item.
fn menu_target(enabled: &[bool], current: Option<usize>, key: &str) -> Option<usize> {
    let first = enabled.iter().position(|&e| e)?;
    let last = enabled.iter().rposition(|&e| e)?;
    let len = enabled.len();
    let step = |forward: bool| {
        let Some(current) = current.map(|c| c.min(len - 1)) else {
            return if forward { first } else { last };
        };
        (1..=len)
            .map(|offset| {
                if forward {
                    (current + offset) % len
                } else {
                    (current + len - offset) % len
                }
            })
            .find(|&i| enabled[i])
            .unwrap_or(first)
    };
    match key {
        "ArrowDown" => Some(step(true)),
        "ArrowUp" => Some(step(false)),
        "Home" | "PageUp" => Some(first),
        "End" | "PageDown" => Some(last),
        _ => None,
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

    fn has_flag(tag: &str, name: &str) -> bool {
        tag.split(|c: char| c.is_whitespace() || c == '>')
            .any(|part| part == name || part.starts_with(&format!("{name}=")))
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    fn acciones() -> Vec<MenuItem> {
        vec![
            MenuItem::new("editar", "Editar").with_icon(IconName::Pencil),
            MenuItem::new("archivar", "Archivar").disabled(),
            MenuItem::new("eliminar", "Eliminar")
                .with_icon(IconName::Trash)
                .danger(),
        ]
    }

    #[test]
    fn kebab_trigger_is_a_closed_menu_button() {
        let html = render(|| {
            view! { <KebabMenu items=acciones() on_select=|_: String| {} id="fila-1"/> }
        });

        let triggers = tags_with(&html, "aria-haspopup");
        assert_eq!(triggers.len(), 1, "{html}");
        let trigger = triggers[0];
        assert!(trigger.starts_with("<button"), "{trigger}");
        assert_eq!(attr(trigger, "aria-haspopup"), Some("menu"));
        assert_eq!(attr(trigger, "aria-expanded"), Some("false"));
        assert_eq!(attr(trigger, "aria-label"), Some("Más acciones"));
        assert_eq!(attr(trigger, "id"), Some("fila-1-trigger"));
        assert_eq!(attr(trigger, "aria-controls"), None, "{trigger}");
        assert!(html.contains(r#"data-icon="ellipsis-vertical""#), "{html}");
        assert!(!html.contains(r#"role="menu""#), "{html}");
        assert!(
            !html.contains("Editar"),
            "closed menu renders no items: {html}"
        );
    }

    #[test]
    fn kebab_label_names_the_trigger() {
        let html = render(|| {
            view! { <KebabMenu items=acciones() on_select=|_: String| {} label="Acciones de Ana"/> }
        });

        let trigger = tags_with(&html, "aria-haspopup")[0];
        assert_eq!(attr(trigger, "aria-label"), Some("Acciones de Ana"));
        assert_eq!(attr(trigger, "title"), Some("Acciones de Ana"));
    }

    #[test]
    fn open_menu_lists_menuitems_labelled_by_the_trigger() {
        let html = render(|| {
            let menu = Menu::new(Some("fila-1".into()), &acciones());
            menu_list(menu, acciones(), Callback::new(|_: String| {}))
        });

        let menu = tags_with(&html, r#"role="menu""#);
        assert_eq!(menu.len(), 1, "{html}");
        assert_eq!(attr(menu[0], "id"), Some("fila-1-menu"));
        assert_eq!(attr(menu[0], "aria-labelledby"), Some("fila-1-trigger"));
        assert_eq!(attr(menu[0], "aria-orientation"), Some("vertical"));
        assert_has_classes(
            attr(menu[0], "class").unwrap(),
            "absolute rounded-control border border-line bg-surface shadow-overlay",
        );
        let items = tags_with(&html, r#"role="menuitem""#);
        assert_eq!(items.len(), 3, "{html}");
        for item in &items {
            // As big as a finger on a phone.
            assert_has_classes(attr(item, "class").unwrap(), "py-2 max-sm:min-h-11");
            assert!(item.starts_with(r#"<button type="button""#), "{item}");
            assert_eq!(attr(item, "tabindex"), Some("-1"), "{item}");
        }
        assert!(!has_flag(items[0], "disabled"), "{}", items[0]);
        assert!(has_flag(items[1], "disabled"), "{}", items[1]);
        assert_has_classes(attr(items[2], "class").unwrap(), "text-danger-fg");
        assert_has_classes(attr(items[0], "class").unwrap(), "text-ink");
        let editar = html.find("Editar").unwrap();
        let archivar = html.find("Archivar").unwrap();
        let eliminar = html.find("Eliminar").unwrap();
        assert!(editar < archivar && archivar < eliminar, "{html}");
        assert!(html.contains(r#"data-icon="pencil""#), "{html}");
        assert!(html.contains(r#"data-icon="trash-2""#), "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
    }

    #[test]
    fn split_button_has_a_main_action_and_a_menu_trigger() {
        let html = render(|| {
            view! {
                <SplitButton items=acciones() on_select=|_: String| {} icon=IconName::Plus id="alta">
                    "Nuevo colaborador"
                </SplitButton>
            }
        });

        let buttons = tags_with(&html, "<button");
        assert_eq!(buttons.len(), 2, "{html}");
        let (main, trigger) = (buttons[0], buttons[1]);
        assert_eq!(attr(main, "aria-haspopup"), None, "{main}");
        assert!(html.find("Nuevo colaborador").unwrap() < html.find(trigger).unwrap());
        assert_has_classes(attr(main, "class").unwrap(), "bg-brand-600 rounded-r-none");
        assert_eq!(attr(trigger, "aria-haspopup"), Some("menu"));
        assert_eq!(attr(trigger, "aria-expanded"), Some("false"));
        assert_eq!(attr(trigger, "aria-label"), Some("Más opciones"));
        assert_eq!(attr(trigger, "id"), Some("alta-trigger"));
        assert_has_classes(
            attr(trigger, "class").unwrap(),
            "bg-brand-600 rounded-l-none",
        );
        assert!(html.contains(r#"data-icon="chevron-down""#), "{html}");
        assert!(html.contains(r#"data-icon="plus""#), "{html}");
        assert!(!html.contains(r#"role="menu""#), "{html}");
    }

    #[test]
    fn disabled_split_button_disables_both_parts() {
        let html = render(|| {
            view! {
                <SplitButton
                    items=acciones()
                    on_select=|_: String| {}
                    menu_label="Otras formas de alta"
                    variant=ButtonVariant::Outline
                    disabled=true
                >
                    "Nuevo"
                </SplitButton>
            }
        });

        let buttons = tags_with(&html, "<button");
        assert_eq!(buttons.len(), 2, "{html}");
        for button in &buttons {
            assert!(has_flag(button, "disabled"), "{button}");
        }
        assert_eq!(attr(buttons[1], "aria-label"), Some("Otras formas de alta"));
    }

    #[test]
    fn menu_button_wraps_any_content_in_a_closed_menu_button() {
        let html = render(|| {
            view! {
                <MenuButton
                    items=acciones()
                    on_select=|_: String| {}
                    label="Ana, lunes 7: Mañana"
                    class="h-13 w-full"
                    wrapper_class="flex w-full"
                    id="celda-1"
                >
                    <span>"Mañana"</span>
                </MenuButton>
            }
        });

        let wrapper = tags_with(&html, "<div")[0];
        assert_has_classes(attr(wrapper, "class").unwrap(), "relative flex w-full");
        let triggers = tags_with(&html, "aria-haspopup");
        assert_eq!(triggers.len(), 1, "{html}");
        let trigger = triggers[0];
        assert!(trigger.starts_with(r#"<button type="button""#), "{trigger}");
        assert_eq!(attr(trigger, "id"), Some("celda-1-trigger"));
        assert_eq!(attr(trigger, "aria-label"), Some("Ana, lunes 7: Mañana"));
        assert_eq!(attr(trigger, "aria-haspopup"), Some("menu"));
        assert_eq!(attr(trigger, "aria-expanded"), Some("false"));
        assert_eq!(attr(trigger, "aria-controls"), None, "{trigger}");
        assert_has_classes(attr(trigger, "class").unwrap(), "h-13 w-full");
        assert!(html.contains("<span>Mañana</span></button>"), "{html}");
        assert!(!html.contains(r#"role="menu""#), "{html}");

        // Without a layout the wrapper is inline, like the kebab's.
        let html = render(|| {
            view! {
                <MenuButton items=acciones() on_select=|_: String| {} label="Asignar">
                    "+"
                </MenuButton>
            }
        });
        let wrapper = tags_with(&html, "<div")[0];
        assert_has_classes(attr(wrapper, "class").unwrap(), "relative inline-flex");
    }

    #[test]
    fn an_item_may_explain_itself_under_its_label() {
        let items = vec![
            MenuItem::new("invitar", "Invitar usuario")
                .with_icon(IconName::Link)
                .with_detail("Generás un enlace para que elija su contraseña."),
            MenuItem::new("perfil", "Ver perfil"),
        ];
        assert_eq!(
            items[0].detail.as_deref(),
            Some("Generás un enlace para que elija su contraseña.")
        );
        assert_eq!(items[1].detail, None);
        let html = render(move || {
            let menu = Menu::new(Some("nuevo".into()), &items);
            menu_list(menu, items.clone(), Callback::new(|_: String| {}))
        });
        let entries = tags_with(&html, r#"role="menuitem""#);
        assert_eq!(entries.len(), 2, "{html}");
        let label = html.find("Invitar usuario").unwrap();
        let detail = html
            .find("<small")
            .unwrap_or_else(|| panic!("no detail: {html}"));
        assert!(label < detail, "{html}");
        assert!(
            html[detail..].starts_with("<small")
                && html[detail..]
                    .contains(">Generás un enlace para que elija su contraseña.</small>"),
            "{html}"
        );
        assert_eq!(html.matches("<small").count(), 1, "{html}");
    }

    #[test]
    fn keyboard_moves_wrap_and_skip_disabled_items() {
        let enabled = [true, false, true, true];
        assert_eq!(menu_target(&enabled, Some(0), "ArrowDown"), Some(2));
        assert_eq!(menu_target(&enabled, Some(3), "ArrowDown"), Some(0));
        assert_eq!(menu_target(&enabled, Some(2), "ArrowUp"), Some(0));
        assert_eq!(menu_target(&enabled, Some(0), "ArrowUp"), Some(3));
        assert_eq!(menu_target(&enabled, None, "ArrowDown"), Some(0));
        assert_eq!(menu_target(&enabled, None, "ArrowUp"), Some(3));
        assert_eq!(menu_target(&enabled, Some(2), "Home"), Some(0));
        assert_eq!(menu_target(&enabled, Some(0), "End"), Some(3));
        assert_eq!(menu_target(&enabled, Some(0), "Enter"), None);
        assert_eq!(menu_target(&[false, false], None, "ArrowDown"), None);
        assert_eq!(menu_target(&[], None, "Home"), None);
    }
}

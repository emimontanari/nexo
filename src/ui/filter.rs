//! Search input and filter bar (F0-07, issue #24).
//!
//! - [`SearchInput`]: a wide input with a magnifier at its left, an
//!   accessible name (`aria-label`) and a clear button while it has text
//!   (README §2.6 "Buscador"). The value is a signal the caller owns;
//!   `on_search` runs on Enter, on clear and, with `debounce_ms`, after the
//!   user stops typing.
//! - [`FilterBar`]: the listing toolbar: an optional slot at the left (the
//!   search), a "Filtrar" button with a badge counting the active filters,
//!   and, when there are filters, a row of removable [`Chip`]s plus a
//!   "Limpiar" action (README §2.6 "Chips / filtros").
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use std::time::Duration;

use leptos::html;
use leptos::prelude::*;

use super::button::{Button, ButtonSize, ButtonVariant};
use super::card::Chip;
use super::form::field_id;
use super::icon::{Icon, IconName};

/// A filter currently applied to a listing, shown as a removable chip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedFilter {
    /// Passed to `on_remove`.
    pub key: String,
    /// Visible text of the chip ("Área: Ventas").
    pub label: String,
}

impl AppliedFilter {
    /// A filter with its key and chip text.
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
        }
    }
}

/// Search box with a magnifier and a clear button.
#[component]
pub fn SearchInput(
    /// The text, read and written by the input.
    value: RwSignal<String>,
    /// Accessible name ("Buscar personas"): there is no visible label.
    #[prop(into)]
    label: String,
    /// Placeholder.
    #[prop(default = "Buscar".into(), into)]
    placeholder: String,
    /// Called with the text on Enter, on clear and (with `debounce_ms`)
    /// after typing stops.
    #[prop(optional, into)]
    on_search: Option<Callback<String>>,
    /// Also call `on_search` this many ms after the last keystroke.
    #[prop(optional)]
    debounce_ms: Option<u64>,
    /// Id of the input (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
    /// `name` (for native form submission).
    #[prop(optional, into)]
    name: Option<String>,
    /// Extra classes for the root element (width).
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let id = field_id(id);
    let input = NodeRef::<html::Input>::new();
    let search = move |text: String| {
        if let Some(on_search) = on_search {
            on_search.run(text);
        }
    };
    let mut debounced = debounce_ms.map(|ms| debounce(Duration::from_millis(ms), search));
    let on_input = move |ev| {
        let text = event_target_value(&ev);
        value.set(text.clone());
        if let Some(debounced) = debounced.as_mut() {
            debounced(text);
        }
    };
    let clear = move || {
        value.set(String::new());
        search(String::new());
        if let Some(input) = input.get_untracked() {
            let _ = input.focus();
        }
    };
    let on_keydown = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Enter" if on_search.is_some() => {
            // Search here instead of submitting an enclosing form.
            ev.prevent_default();
            search(value.get_untracked());
        }
        "Escape" if !value.with_untracked(String::is_empty) => {
            ev.prevent_default();
            clear();
        }
        _ => {}
    };
    let clear_button = move || {
        (!value.with(String::is_empty)).then(|| {
            view! {
                <button
                    type="button"
                    aria-label="Limpiar búsqueda"
                    title="Limpiar búsqueda"
                    class="absolute top-1/2 right-2 inline-flex size-6 -translate-y-1/2 items-center justify-center rounded-pill text-ink-muted transition-colors hover:bg-surface-muted hover:text-ink focus-visible:outline-2 focus-visible:outline-brand-600"
                    on:click=move |_| clear()
                >
                    <Icon name=IconName::X size=16/>
                </button>
            }
        })
    };
    let root = match class.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(extra) => format!("relative {extra}"),
        None => "relative".to_owned(),
    };
    view! {
        <div class=root>
            <Icon
                name=IconName::Search
                size=18
                class="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-ink-muted"
            />
            <input
                type="text"
                role="searchbox"
                id=id
                name=name
                node_ref=input
                aria-label=label
                placeholder=placeholder
                autocomplete="off"
                enterkeyhint="search"
                value=value.get_untracked()
                prop:value=move || value.get()
                on:input=on_input
                on:keydown=on_keydown
                class=SEARCH
            />
            {clear_button}
        </div>
    }
}

const SEARCH: &str =
    "h-10 w-full rounded-control border border-line-strong bg-surface pr-10 pl-10 \
    text-sm text-ink placeholder:text-ink-subtle transition-colors \
    focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600";

/// Listing toolbar: search slot, "Filtrar" with its counter and the chips
/// of the applied filters.
#[component]
pub fn FilterBar(
    /// Filters currently applied, in display order.
    #[prop(into)]
    filters: Signal<Vec<AppliedFilter>>,
    /// Called when "Filtrar" is pressed (open the filter panel).
    #[prop(into)]
    on_filter: Callback<()>,
    /// Called with the key of the filter whose chip was removed.
    #[prop(into)]
    on_remove: Callback<String>,
    /// Called when "Limpiar" is pressed (remove every filter).
    #[prop(into)]
    on_clear: Callback<()>,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
    /// Left side of the toolbar (usually a [`SearchInput`]).
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let badge = move || {
        let count = filters.with(Vec::len);
        let noun = if count == 1 {
            " filtro activo"
        } else {
            " filtros activos"
        };
        (count > 0).then(|| {
            view! {
                <span class="inline-flex min-w-5 justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold tabular-nums text-on-brand">
                    {count}
                    <span class="sr-only">{noun}</span>
                </span>
            }
        })
    };
    let chips = move || {
        let applied = filters.get();
        (!applied.is_empty()).then(|| {
            let items = applied
                .into_iter()
                .map(|filter| {
                    let key = filter.key;
                    let remove = Callback::new(move |()| on_remove.run(key.clone()));
                    view! { <li><Chip label=filter.label on_remove=remove/></li> }
                })
                .collect_view();
            view! {
                <div class="flex flex-wrap items-center gap-2">
                    <ul aria-label="Filtros aplicados" class="flex flex-wrap items-center gap-2">
                        {items}
                    </ul>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        on:click=move |_| on_clear.run(())
                    >
                        "Limpiar"
                    </Button>
                </div>
            }
        })
    };
    let root = match class.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(extra) => format!("flex flex-col gap-3 {extra}"),
        None => "flex flex-col gap-3".to_owned(),
    };
    view! {
        <div class=root>
            <div class="flex flex-wrap items-center gap-3">
                {children.map(|children| view! { <div class="min-w-0 flex-1">{children()}</div> })}
                <Button
                    variant=ButtonVariant::Outline
                    icon=IconName::Funnel
                    on:click=move |_| on_filter.run(())
                >
                    "Filtrar"
                    {badge}
                </Button>
            </div>
            {chips}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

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
    fn empty_search_input_has_icon_label_and_no_clear_button() {
        let html = render(|| {
            let value = RwSignal::new(String::new());
            view! { <SearchInput value=value label="Buscar personas" id="buscar"/> }
        });

        let inputs = tags_with(&html, "<input");
        assert_eq!(inputs.len(), 1, "{html}");
        let input = inputs[0];
        assert_eq!(attr(input, "role"), Some("searchbox"));
        assert_eq!(attr(input, "id"), Some("buscar"));
        assert_eq!(attr(input, "aria-label"), Some("Buscar personas"));
        assert_eq!(attr(input, "placeholder"), Some("Buscar"));
        assert_eq!(attr(input, "autocomplete"), Some("off"));
        assert_has_classes(
            attr(input, "class").unwrap(),
            "h-10 w-full rounded-control border border-line-strong bg-surface pl-10 text-ink",
        );
        let icon = html.find(r#"data-icon="search""#).expect("search icon");
        assert!(icon < html.find("<input").unwrap(), "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
        assert!(
            !html.contains("<button"),
            "no clear button when empty: {html}"
        );
    }

    #[test]
    fn search_input_with_text_shows_a_labelled_clear_button() {
        let html = render(|| {
            let value = RwSignal::new("ana".to_owned());
            view! {
                <SearchInput value=value label="Buscar personas" placeholder="Nombre o legajo"/>
            }
        });

        let input = tags_with(&html, "<input")[0];
        assert_eq!(attr(input, "value"), Some("ana"));
        assert_eq!(attr(input, "placeholder"), Some("Nombre o legajo"));
        let buttons = tags_with(&html, "<button");
        assert_eq!(buttons.len(), 1, "{html}");
        assert!(buttons[0].starts_with(r#"<button type="button""#), "{html}");
        assert_eq!(attr(buttons[0], "aria-label"), Some("Limpiar búsqueda"));
        assert!(html.contains(r#"data-icon="x""#), "{html}");
    }

    #[test]
    fn filter_bar_without_filters_has_only_the_filter_button() {
        let html = render(|| {
            let none: Vec<AppliedFilter> = Vec::new();
            view! {
                <FilterBar
                    filters=none
                    on_filter=|()| {}
                    on_remove=|_: String| {}
                    on_clear=|()| {}
                />
            }
        });

        let buttons = tags_with(&html, "<button");
        assert_eq!(buttons.len(), 1, "{html}");
        assert!(html.contains("Filtrar"), "{html}");
        assert!(html.contains(r#"data-icon="funnel""#), "{html}");
        assert!(!html.contains("rounded-pill"), "no badge: {html}");
        assert!(!html.contains("Filtros aplicados"), "{html}");
        assert!(!html.contains("Limpiar"), "{html}");
    }

    #[test]
    fn filter_bar_counts_and_lists_applied_filters() {
        let html = render(|| {
            let filters = vec![
                AppliedFilter::new("area", "Área: Ventas"),
                AppliedFilter::new("estado", "Estado: Activo"),
            ];
            view! {
                <FilterBar
                    filters=filters
                    on_filter=|()| {}
                    on_remove=|_: String| {}
                    on_clear=|()| {}
                >
                    <input aria-label="buscar"/>
                </FilterBar>
            }
        });

        let search = html.find(r#"aria-label="buscar""#).unwrap();
        let filtrar = html.find("Filtrar").unwrap();
        assert!(search < filtrar, "search slot before the button: {html}");
        let badge = tags_with(&html, "bg-brand-600 px-1.5");
        assert_eq!(badge.len(), 1, "{html}");
        assert!(
            html.contains(r#"2<span class="sr-only"> filtros activos</span>"#),
            "{html}"
        );
        assert_has_classes(
            attr(badge[0], "class").unwrap(),
            "rounded-pill bg-brand-600 text-on-brand text-xs",
        );
        let list = tags_with(&html, "<ul");
        assert_eq!(list.len(), 1, "{html}");
        assert_eq!(attr(list[0], "aria-label"), Some("Filtros aplicados"));
        assert_eq!(html.matches("<li").count(), 2, "{html}");
        assert!(
            html.contains(r#"aria-label="Quitar Área: Ventas""#),
            "{html}"
        );
        assert!(
            html.contains(r#"aria-label="Quitar Estado: Activo""#),
            "{html}"
        );
        let limpiar = html.find(">Limpiar</button>").expect("Limpiar action");
        assert!(html.find("Estado: Activo").unwrap() < limpiar, "{html}");
    }

    #[test]
    fn a_single_filter_is_announced_in_singular() {
        let html = render(|| {
            view! {
                <FilterBar
                    filters=vec![AppliedFilter::new("area", "Área: Ventas")]
                    on_filter=|()| {}
                    on_remove=|_: String| {}
                    on_clear=|()| {}
                />
            }
        });

        assert!(
            html.contains(r#"1<span class="sr-only"> filtro activo</span>"#),
            "{html}"
        );
    }
}

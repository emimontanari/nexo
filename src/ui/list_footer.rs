//! List footers (F0-10, issue #27).
//!
//! - [`Pagination`]: classic pagination: rows-per-page select, the
//!   "desde–hasta de total" range and previous/next arrows, disabled at the
//!   ends (README §2.6 "Pie de listado"). Page (1-based) and page size are
//!   signals the caller owns; changing the size goes back to page 1.
//! - [`LoadMoreFooter`]: infinite list footer: "N de M", a "Cargar más"
//!   button while rows remain, an end-of-list bar when they do not, and a
//!   link back to the top of the list; `brief`, only the button and the end.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;

use super::button::{Button, ButtonSize, ButtonVariant, IconButton};
use super::form::field_id;
use super::icon::{Icon, IconName};

/// Number of pages (at least 1, so an empty list has one empty page).
fn page_count(per_page: usize, total: usize) -> usize {
    if per_page == 0 {
        1
    } else {
        total.div_ceil(per_page).max(1)
    }
}

/// "desde–hasta de total" for `page` (clamped to the valid pages).
fn range_text(page: usize, per_page: usize, total: usize) -> String {
    if total == 0 || per_page == 0 {
        return format!("0 de {total}");
    }
    let page = page.clamp(1, page_count(per_page, total));
    let from = (page - 1) * per_page + 1;
    let to = (page * per_page).min(total);
    format!("{from}–{to} de {total}")
}

/// Classic pagination with rows per page and range.
#[component]
pub fn Pagination(
    /// Current page, 1-based.
    page: RwSignal<usize>,
    /// Rows per page.
    per_page: RwSignal<usize>,
    /// Total rows of the listing.
    #[prop(into)]
    total: Signal<usize>,
    /// Choices of the rows-per-page select (the current size is added if
    /// missing).
    #[prop(default = vec![10, 25, 50])]
    per_page_options: Vec<usize>,
    /// Accessible name of the `<nav>`.
    #[prop(default = "Paginación".into(), into)]
    label: String,
    /// Id of the rows-per-page select (generated when absent).
    #[prop(optional, into)]
    id: Option<String>,
) -> impl IntoView {
    let id = field_id(id);
    let mut sizes = per_page_options;
    let current = per_page.get_untracked();
    if !sizes.contains(&current) {
        sizes.push(current);
        sizes.sort_unstable();
    }
    let options = sizes
        .into_iter()
        .map(|size| {
            view! {
                <option value=size.to_string() selected=move || per_page.get() == size>
                    {size}
                </option>
            }
        })
        .collect_view();
    let last = move || page_count(per_page.get(), total.get());
    let at_first = Signal::derive(move || page.get() <= 1);
    let at_last = Signal::derive(move || page.get() >= last());
    view! {
        <nav
            aria-label=label
            class="flex flex-wrap items-center justify-end gap-x-6 gap-y-2 py-3 text-sm text-ink-muted"
        >
            <div class="flex items-center gap-2">
                <label for=id.clone()>"Filas por página"</label>
                <div class="relative">
                    <select
                        id=id
                        prop:value=move || per_page.get().to_string()
                        on:change=move |ev| {
                            if let Ok(size) = event_target_value(&ev).parse::<usize>() {
                                per_page.set(size);
                                page.set(1);
                            }
                        }
                        class="h-8 appearance-none rounded-control border border-line-strong bg-surface pr-8 pl-3 text-sm text-ink focus-visible:outline-2 focus-visible:outline-brand-600"
                    >
                        {options}
                    </select>
                    <Icon
                        name=IconName::ChevronDown
                        size=14
                        class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-ink-muted"
                    />
                </div>
            </div>
            <p aria-live="polite" class="tabular-nums text-ink">
                {move || range_text(page.get(), per_page.get(), total.get())}
            </p>
            <div class="flex items-center gap-1">
                <IconButton
                    icon=IconName::ChevronLeft
                    label="Página anterior"
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    disabled=at_first
                    on:click=move |_| page.update(|p| *p = p.saturating_sub(1).max(1))
                />
                <IconButton
                    icon=IconName::ChevronRight
                    label="Página siguiente"
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    disabled=at_last
                    on:click=move |_| {
                        let last = page_count(per_page.get_untracked(), total.get_untracked());
                        page.update(|p| *p = (*p + 1).min(last));
                    }
                />
            </div>
        </nav>
    }
}

/// Footer of an infinite list: "Cargar más", "N de M", end of list and
/// back to top.
#[component]
pub fn LoadMoreFooter(
    /// Rows loaded so far.
    #[prop(into)]
    shown: Signal<usize>,
    /// Total rows of the listing.
    #[prop(into)]
    total: Signal<usize>,
    /// Whether a next page exists, when the server says so (a cursor):
    /// it then decides "Cargar más" and the end of the list instead of
    /// `shown < total`, which a count read earlier can get wrong.
    #[prop(optional, into)]
    more: Option<Signal<bool>>,
    /// Called when "Cargar más" is pressed.
    #[prop(into)]
    on_load_more: Callback<()>,
    /// A page is loading: the button is disabled and the footer busy.
    #[prop(optional, into)]
    loading: Signal<bool>,
    /// Text of the end-of-list bar.
    #[prop(default = "No hay más resultados".into(), into)]
    end_message: String,
    /// Id of the element "Volver arriba" scrolls to (the top of the page
    /// when absent).
    #[prop(optional, into)]
    top_id: Option<String>,
    /// Only the button, which says "Cargando…" while a page is loading and is
    /// as big as a finger on a phone, and the end of the list: neither "N de
    /// M" nor "Volver arriba".
    #[prop(optional)]
    brief: bool,
) -> impl IntoView {
    let has_more = move || match more {
        Some(more) => more.get(),
        None => shown.get() < total.get(),
    };
    let load_more = move || {
        has_more().then(|| {
            view! {
                <Button
                    variant=ButtonVariant::Outline
                    disabled=loading
                    class=if brief { "max-sm:h-11" } else { "" }
                    on:click=move |_| on_load_more.run(())
                >
                    {move || if brief && loading.get() { "Cargando…" } else { "Cargar más" }}
                </Button>
            }
        })
    };
    let end_of_list = move || {
        (!has_more()).then(|| {
            let message = end_message.clone();
            view! {
                <p class="flex w-full items-center gap-3 text-ink-muted">
                    <span class="h-px flex-1 bg-line" aria-hidden="true"></span>
                    {message}
                    <span class="h-px flex-1 bg-line" aria-hidden="true"></span>
                </p>
            }
        })
    };
    let href = top_id
        .as_ref()
        .map_or_else(|| "#".to_owned(), |id| format!("#{id}"));
    let back_to_top = move |ev: leptos::ev::MouseEvent| {
        ev.prevent_default();
        scroll_to_top(top_id.as_deref());
    };
    view! {
        <div
            class="flex flex-col items-center gap-3 py-4 text-sm"
            aria-busy=move || loading.get().then_some("true")
        >
            {load_more}
            {end_of_list}
            {(!brief).then(|| view! {
                <div class="flex items-center gap-4">
                    <p aria-live="polite" class="tabular-nums text-ink-muted">
                        {move || format!("{} de {}", shown.get().min(total.get()), total.get())}
                    </p>
                    <a
                        href=href
                        on:click=back_to_top
                        class="inline-flex items-center gap-1 rounded-control font-semibold text-brand-600 hover:text-brand-700 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                    >
                        <Icon name=IconName::ChevronUp size=16/>
                        "Volver arriba"
                    </a>
                </div>
            })}
        </div>
    }
}

/// Scrolls to the element `id` (and focuses it when it can take focus),
/// or to the top of the window.
fn scroll_to_top(id: Option<&str>) {
    match id.and_then(|id| document().get_element_by_id(id)) {
        Some(target) => {
            target.scroll_into_view();
            if let Ok(target) = target.dyn_into::<web_sys::HtmlElement>() {
                let _ = target.focus();
            }
        }
        None => window().scroll_to_with_x_and_y(0.0, 0.0),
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

    fn has_flag(tag: &str, name: &str) -> bool {
        tag.split(|c: char| c.is_whitespace() || c == '>')
            .any(|part| part == name || part.starts_with(&format!("{name}=")))
    }

    /// Renders a pagination at `page` of `total` rows, 10 per page.
    fn pagination(page: usize, total: usize) -> String {
        render(move || {
            let page = RwSignal::new(page);
            let per_page = RwSignal::new(10);
            view! { <Pagination page=page per_page=per_page total=total id="filas"/> }
        })
    }

    /// (previous, next) buttons' disabled flags.
    fn arrows_disabled(html: &str) -> (bool, bool) {
        let prev = tags_with(html, r#"aria-label="Página anterior""#);
        let next = tags_with(html, r#"aria-label="Página siguiente""#);
        assert_eq!((prev.len(), next.len()), (1, 1), "{html}");
        (has_flag(prev[0], "disabled"), has_flag(next[0], "disabled"))
    }

    #[test]
    fn first_page_shows_its_range_and_disables_previous() {
        let html = pagination(1, 57);

        let nav = tags_with(&html, "<nav");
        assert_eq!(nav.len(), 1, "{html}");
        assert_eq!(attr(nav[0], "aria-label"), Some("Paginación"));
        assert!(html.contains("1–10 de 57"), "{html}");
        assert_eq!(arrows_disabled(&html), (true, false));
        assert!(html.contains(r#"data-icon="chevron-left""#), "{html}");
        assert!(html.contains(r#"data-icon="chevron-right""#), "{html}");
        let live = tags_with(&html, "aria-live");
        assert_eq!(attr(live[0], "aria-live"), Some("polite"));
    }

    #[test]
    fn rows_per_page_select_is_labelled_and_marks_the_current_size() {
        let html = pagination(1, 57);

        let label = tags_with(&html, "<label");
        assert_eq!(attr(label[0], "for"), Some("filas"), "{html}");
        assert!(html.contains(">Filas por página</label>"), "{html}");
        let select = tags_with(&html, "<select");
        assert_eq!(attr(select[0], "id"), Some("filas"));
        let options = tags_with(&html, "<option");
        let values: Vec<_> = options.iter().map(|o| attr(o, "value").unwrap()).collect();
        assert_eq!(values, ["10", "25", "50"]);
        assert!(has_flag(options[0], "selected"), "{}", options[0]);
        assert!(!has_flag(options[1], "selected"), "{}", options[1]);
    }

    #[test]
    fn middle_page_enables_both_arrows() {
        let html = pagination(3, 57);
        assert!(html.contains("21–30 de 57"), "{html}");
        assert_eq!(arrows_disabled(&html), (false, false));
    }

    #[test]
    fn last_page_is_partial_and_disables_next() {
        let html = pagination(6, 57);
        assert!(html.contains("51–57 de 57"), "{html}");
        assert_eq!(arrows_disabled(&html), (false, true));
    }

    #[test]
    fn empty_list_disables_both_arrows() {
        let html = pagination(1, 0);
        assert!(html.contains("0 de 0"), "{html}");
        assert_eq!(arrows_disabled(&html), (true, true));
    }

    #[test]
    fn current_size_outside_the_options_is_added() {
        let html = render(|| {
            let page = RwSignal::new(1);
            let per_page = RwSignal::new(20);
            view! { <Pagination page=page per_page=per_page total=100/> }
        });

        let values: Vec<_> = tags_with(&html, "<option")
            .iter()
            .map(|o| attr(o, "value").unwrap())
            .collect();
        assert_eq!(values, ["10", "20", "25", "50"]);
    }

    #[test]
    fn page_math() {
        assert_eq!(page_count(10, 57), 6);
        assert_eq!(page_count(10, 60), 6);
        assert_eq!(page_count(10, 0), 1);
        assert_eq!(page_count(0, 57), 1);
        assert_eq!(range_text(1, 10, 57), "1–10 de 57");
        assert_eq!(range_text(6, 10, 57), "51–57 de 57");
        assert_eq!(
            range_text(9, 10, 57),
            "51–57 de 57",
            "clamped to the last page"
        );
        assert_eq!(
            range_text(0, 10, 57),
            "1–10 de 57",
            "clamped to the first page"
        );
        assert_eq!(range_text(1, 10, 0), "0 de 0");
    }

    #[test]
    fn load_more_shows_progress_and_the_button_while_rows_remain() {
        let html = render(|| {
            view! { <LoadMoreFooter shown=20usize total=57usize on_load_more=|()| {}/> }
        });

        assert!(html.contains("20 de 57"), "{html}");
        let buttons = tags_with(&html, "<button");
        assert_eq!(buttons.len(), 1, "{html}");
        assert!(!has_flag(buttons[0], "disabled"), "{html}");
        assert!(html.contains(">Cargar más</button>"), "{html}");
        assert!(!html.contains("No hay más resultados"), "{html}");
        assert!(!html.contains("aria-busy"), "{html}");
        let top = tags_with(&html, "<a");
        assert_eq!(top.len(), 1, "{html}");
        assert_eq!(attr(top[0], "href"), Some("#"));
        assert!(html.contains("Volver arriba</a>"), "{html}");
        assert!(html.contains(r#"data-icon="chevron-up""#), "{html}");
    }

    #[test]
    fn load_more_at_the_end_shows_the_end_of_list_bar() {
        let html = render(|| {
            view! {
                <LoadMoreFooter shown=57usize total=57usize on_load_more=|()| {} top_id="personas"/>
            }
        });

        assert!(html.contains("57 de 57"), "{html}");
        assert!(!html.contains("<button"), "{html}");
        assert!(html.contains("No hay más resultados"), "{html}");
        assert_eq!(attr(tags_with(&html, "<a")[0], "href"), Some("#personas"));
    }

    #[test]
    fn loading_disables_the_button_and_marks_the_footer_busy() {
        let html = render(|| {
            view! {
                <LoadMoreFooter shown=20usize total=57usize on_load_more=|()| {} loading=true/>
            }
        });

        assert!(
            has_flag(tags_with(&html, "<button")[0], "disabled"),
            "{html}"
        );
        assert!(html.contains(r#"aria-busy="true""#), "{html}");
        assert!(html.contains(">Cargar más</button>"), "{html}");
        assert!(html.contains("20 de 57"), "{html}");
    }

    /// A brief footer says neither how many there are nor how to go back to
    /// the top, and its button says that a page is loading.
    #[test]
    fn a_brief_footer_is_only_its_button_and_its_end() {
        let brief = |shown: usize, loading: bool| {
            render(move || {
                view! {
                    <LoadMoreFooter
                        shown
                        total=57usize
                        on_load_more=|()| {}
                        loading
                        brief=true
                    />
                }
            })
        };
        for (html, says) in [
            (brief(20, false), ">Cargar más</button>"),
            (brief(20, true), ">Cargando…</button>"),
            (brief(57, false), "No hay más resultados"),
        ] {
            assert!(html.contains(says), "{says}: {html}");
            assert!(!html.contains(" de 57"), "{html}");
            assert!(!html.contains("Volver arriba"), "{html}");
        }
        assert!(!brief(20, true).contains("Cargar más"));
        // As big as a finger on a phone; the other lists keep theirs.
        let other = render(|| {
            view! { <LoadMoreFooter shown=20usize total=57usize on_load_more=|()| {}/> }
        });
        for (html, big) in [(brief(20, false), true), (other, false)] {
            let button = tags_with(&html, "<button")[0];
            assert_eq!(button.contains("max-sm:h-11"), big, "{button}");
        }
    }

    /// A list whose server says whether a next page exists: that decides
    /// "Cargar más" and the end of the list, whatever the count says.
    #[test]
    fn the_servers_next_page_decides_the_button_over_the_count() {
        let over = render(|| {
            view! {
                <LoadMoreFooter shown=10usize total=11usize more=false on_load_more=|()| {}/>
            }
        });
        assert!(!over.contains("<button"), "{over}");
        assert!(over.contains("No hay más resultados"), "{over}");
        assert!(over.contains("10 de 11"), "{over}");
        let under = render(|| {
            view! {
                <LoadMoreFooter shown=10usize total=10usize more=true on_load_more=|()| {}/>
            }
        });
        assert!(under.contains(">Cargar más</button>"), "{under}");
        assert!(!under.contains("No hay más resultados"), "{under}");
        assert!(under.contains("10 de 10"), "{under}");
    }
}

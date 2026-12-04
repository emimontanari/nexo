//! Cards, status pills and chips (F0-05, issue #22).
//!
//! - [`Card`]: white surface with the card radius, a 1 px line border and
//!   the minimal card shadow (README §2.3); optional title and actions
//!   ([`CardActions`] slot) in its header.
//! - [`StatusPill`]: small semibold text on the soft background of a
//!   semantic state (README §2.5, "Estados (pills)").
//! - [`Chip`]: selectable filter pill (check icon + `aria-pressed`) or, with
//!   `on_remove`, an applied-filter chip with a labelled remove button.
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::either::Either;
use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Actions shown at the right of a [`Card`] header:
/// `<CardActions slot>…</CardActions>`.
#[slot]
pub struct CardActions {
    children: Children,
}

/// Content container.
#[component]
pub fn Card(
    /// Heading of the card (`<h2>`), top left.
    #[prop(optional, into)]
    title: Option<String>,
    /// Actions at the right of the header.
    #[prop(optional)]
    card_actions: Option<CardActions>,
    /// No inner padding (tables and lists that run edge to edge).
    #[prop(optional)]
    flush: bool,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
    /// Body.
    children: Children,
) -> impl IntoView {
    let header = (title.is_some() || card_actions.is_some()).then(|| {
        let header_class = if flush {
            "flex items-center justify-between gap-3 px-5 pt-5 pb-4"
        } else {
            "mb-4 flex items-center justify-between gap-3"
        };
        view! {
            <div class=header_class>
                {title.map(|t| view! { <h2 class="text-base font-semibold text-ink">{t}</h2> })}
                {card_actions
                    .map(|a| view! { <div class="ml-auto flex items-center gap-2">{(a.children)()}</div> })}
            </div>
        }
    });
    let padding = if flush { "overflow-hidden" } else { "p-5" };
    let class = join_classes(
        &format!("rounded-card border border-line bg-surface shadow-card {padding}"),
        class.as_deref(),
    );
    view! { <div class=class>{header} {children()}</div> }
}

/// Semantic state of a [`StatusPill`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    /// Activo, aprobado, publicado.
    Success,
    /// En uso, en proceso, pendiente.
    Warning,
    /// Error, rechazado.
    Danger,
    /// En progreso.
    Info,
    /// Borrador, desactivado.
    Neutral,
    /// Finalizado.
    Done,
}

/// Pill with the soft background and dark text of a semantic state.
#[component]
pub fn StatusPill(
    /// Which state.
    tone: StatusTone,
    /// The text (always visible: color is never the only cue).
    children: Children,
) -> impl IntoView {
    view! {
        <span
            class=format!(
                "inline-flex items-center whitespace-nowrap rounded-pill px-2.5 py-0.5 text-xs font-semibold {}",
                tone.classes(),
            )
            data-status=tone.slug()
        >
            {children()}
        </span>
    }
}

impl StatusTone {
    /// Name of the state, as in its tokens (`--color-<slug>-subtle`).
    pub const fn slug(self) -> &'static str {
        match self {
            StatusTone::Success => "success",
            StatusTone::Warning => "warning",
            StatusTone::Danger => "danger",
            StatusTone::Info => "info",
            StatusTone::Neutral => "neutral",
            StatusTone::Done => "done",
        }
    }

    /// Background and text colors (literal, so Tailwind finds them).
    const fn classes(self) -> &'static str {
        match self {
            StatusTone::Success => "bg-success-subtle text-success-fg",
            StatusTone::Warning => "bg-warning-subtle text-warning-fg",
            StatusTone::Danger => "bg-danger-subtle text-danger-fg",
            StatusTone::Info => "bg-info-subtle text-info-fg",
            StatusTone::Neutral => "bg-neutral-subtle text-neutral-fg",
            StatusTone::Done => "bg-done-subtle text-done-fg",
        }
    }
}

/// Filter chip.
///
/// Without `on_remove` it is a toggle button (`aria-pressed`, check icon
/// while selected); handle clicks with `on:click`. With `on_remove` it is an
/// applied-filter chip: the label plus a remove button whose accessible
/// name is `remove_label` (default "Quitar {label}").
#[component]
pub fn Chip(
    /// Visible text.
    #[prop(into)]
    label: String,
    /// Whether the (selectable) chip is active.
    #[prop(optional, into)]
    selected: Signal<bool>,
    /// Makes it a removable chip; called when the remove button is pressed.
    #[prop(optional, into)]
    on_remove: Option<Callback<()>>,
    /// Accessible name of the remove button.
    #[prop(optional, into)]
    remove_label: Option<String>,
) -> impl IntoView {
    match on_remove {
        Some(on_remove) => {
            let remove_label = remove_label.unwrap_or_else(|| format!("Quitar {label}"));
            Either::Left(view! {
                <span class="inline-flex items-center gap-1 rounded-pill border border-brand-600 bg-brand-50 py-1 pr-1 pl-3 text-sm font-medium text-brand-700">
                    {label}
                    <button
                        type="button"
                        aria-label=remove_label
                        class="inline-flex size-5 items-center justify-center rounded-pill transition-colors hover:bg-brand-100 focus-visible:outline-2 focus-visible:outline-brand-600"
                        on:click=move |_| on_remove.run(())
                    >
                        <Icon name=IconName::X size=14/>
                    </button>
                </span>
            })
        }
        None => Either::Right(view! {
            <button
                type="button"
                aria-pressed=move || if selected.get() { "true" } else { "false" }
                class=move || {
                    let colors = if selected.get() {
                        "border-brand-600 bg-brand-50 text-brand-700"
                    } else {
                        "border-line-strong bg-surface text-ink-muted hover:bg-surface-muted"
                    };
                    format!(
                        "inline-flex items-center gap-1.5 whitespace-nowrap rounded-pill border px-3 py-1 text-sm font-medium transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 {colors}"
                    )
                }
            >
                {move || selected.get().then(|| view! { <Icon name=IconName::Check size=14/> })}
                {label}
            </button>
        }),
    }
}

/// `base` plus the caller's extra classes, if any.
fn join_classes(base: &str, extra: Option<&str>) -> String {
    match extra.map(str::trim).filter(|e| !e.is_empty()) {
        Some(extra) => format!("{base} {extra}"),
        None => base.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds and renders inside a reactive owner, as SSR does.
    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// Value of the first `class` attribute (the root element's).
    fn root_class(html: &str) -> &str {
        let start = html
            .find(r#"class=""#)
            .unwrap_or_else(|| panic!("no class in {html}"))
            + r#"class=""#.len();
        let len = html[start..].find('"').unwrap();
        &html[start..start + len]
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    #[test]
    fn plain_card_is_a_padded_token_surface() {
        let html = render(|| view! { <Card>"Contenido"</Card> });

        assert!(html.starts_with("<div"), "{html}");
        assert!(html.contains(">Contenido</div>"), "{html}");
        assert!(!html.contains("<h2"), "{html}");
        let class = root_class(&html);
        assert_has_classes(
            class,
            "rounded-card border border-line bg-surface shadow-card p-5",
        );
        assert!(!class.contains('#') && !class.contains('['), "{class}");
    }

    #[test]
    fn card_title_and_actions_render_in_the_header_before_the_body() {
        let html = render(|| {
            view! {
                <Card title="Próximos cumpleaños">
                    <CardActions slot>
                        <a href="/panel/personas">"Ver todos"</a>
                    </CardActions>
                    <p>"Cuerpo"</p>
                </Card>
            }
        });

        let title = html
            .find(r#"<h2 class="text-base font-semibold text-ink">Próximos cumpleaños</h2>"#)
            .unwrap_or_else(|| panic!("missing title in {html}"));
        let actions = html.find("Ver todos").unwrap();
        let body = html.find("<p>Cuerpo</p>").unwrap();
        assert!(title < actions && actions < body, "{html}");
    }

    #[test]
    fn card_with_only_actions_has_no_heading() {
        let html = render(|| {
            view! {
                <Card>
                    <CardActions slot>"Acción"</CardActions>
                    "Cuerpo"
                </Card>
            }
        });

        assert!(!html.contains("<h2"), "{html}");
        assert!(
            html.find("Acción").unwrap() < html.find("Cuerpo").unwrap(),
            "{html}"
        );
    }

    #[test]
    fn flush_card_has_no_padding_and_clips_its_content() {
        let html = render(|| view! { <Card flush=true class="mt-4">"Tabla"</Card> });

        let class = root_class(&html);
        assert_has_classes(class, "rounded-card overflow-hidden mt-4");
        assert!(!class.split_whitespace().any(|c| c == "p-5"), "{class}");
    }

    #[test]
    fn status_pill_uses_the_subtle_and_fg_tokens_of_each_state() {
        for (tone, slug) in [
            (StatusTone::Success, "success"),
            (StatusTone::Warning, "warning"),
            (StatusTone::Danger, "danger"),
            (StatusTone::Info, "info"),
            (StatusTone::Neutral, "neutral"),
            (StatusTone::Done, "done"),
        ] {
            let html = render(|| view! { <StatusPill tone=tone>"Estado"</StatusPill> });

            assert!(html.starts_with("<span"), "{html}");
            assert!(html.contains(">Estado</span>"), "{html}");
            assert!(html.contains(&format!(r#"data-status="{slug}""#)), "{html}");
            let class = root_class(&html);
            assert_has_classes(
                class,
                &format!(
                    "inline-flex rounded-pill px-2.5 py-0.5 text-xs font-semibold \
                     bg-{slug}-subtle text-{slug}-fg"
                ),
            );
            assert!(!class.contains('#') && !class.contains('['), "{class}");
        }
    }

    #[test]
    fn unselected_chip_is_an_unpressed_toggle_without_check() {
        let html = render(|| view! { <Chip label="Ventas"/> });

        assert!(html.starts_with(r#"<button type="button""#), "{html}");
        assert!(html.contains(r#"aria-pressed="false""#), "{html}");
        assert!(html.contains("Ventas</button>"), "{html}");
        assert!(!html.contains("data-icon"), "{html}");
        assert_has_classes(
            root_class(&html),
            "rounded-pill border border-line-strong bg-surface text-ink-muted",
        );
    }

    #[test]
    fn selected_chip_is_pressed_with_a_decorative_check() {
        let html = render(|| view! { <Chip label="Ventas" selected=true/> });

        assert!(html.contains(r#"aria-pressed="true""#), "{html}");
        let check = html
            .find(r#"data-icon="check""#)
            .unwrap_or_else(|| panic!("missing check in {html}"));
        assert!(check < html.find("Ventas").unwrap(), "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
        assert_has_classes(
            root_class(&html),
            "rounded-pill border border-brand-600 bg-brand-50 text-brand-700",
        );
    }

    #[test]
    fn selected_chip_follows_its_signal() {
        let html = render(|| {
            let (selected, set_selected) = signal(false);
            set_selected.set(true);
            view! { <Chip label="Ventas" selected=selected/> }
        });

        assert!(html.contains(r#"aria-pressed="true""#), "{html}");
    }

    #[test]
    fn removable_chip_has_a_labelled_remove_button() {
        let html = render(|| view! { <Chip label="Área: Ventas" on_remove=|()| {}/> });

        assert!(html.starts_with("<span"), "{html}");
        assert!(!html.contains("aria-pressed"), "{html}");
        let label = html.find("Área: Ventas").unwrap();
        let button = html
            .find(r#"<button type="button" aria-label="Quitar Área: Ventas""#)
            .unwrap_or_else(|| panic!("missing remove button in {html}"));
        assert!(label < button, "{html}");
        assert!(html.contains(r#"data-icon="x""#), "{html}");
        assert_has_classes(root_class(&html), "rounded-pill bg-brand-50 text-brand-700");
    }

    #[test]
    fn removable_chip_accepts_a_custom_remove_label() {
        let html = render(|| {
            view! { <Chip label="Ventas" on_remove=|()| {} remove_label="Quitar filtro de área"/> }
        });

        assert!(
            html.contains(r#"aria-label="Quitar filtro de área""#),
            "{html}"
        );
        assert!(!html.contains("Quitar Ventas"), "{html}");
    }
}

//! KPI and hub cards (F0-15, issue #32).
//!
//! - [`StatCard`]: icon in a soft circle, a small label and a big number,
//!   optionally a delta ("+12 % vs. mes anterior") and a help line. Label
//!   and values are a description list (`<dl>`), so they read as pairs.
//! - [`HubCard`]: a card that links to a sub-screen (settings hubs): icon
//!   in a circle, title, description and a chevron. The whole card is one
//!   link, so it has one tab stop and its text is the accessible name.
//!
//! Same surface as [`Card`](super::card::Card): card radius, 1 px line
//! border, minimal shadow; only design tokens from `style/tailwind.css`.

use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Meaning of a [`StatCard`] delta (color only reinforces its text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeltaTone {
    /// Good news (green).
    Positive,
    /// Bad news (red).
    Negative,
    /// Neither (grey).
    #[default]
    Neutral,
}

/// KPI card.
#[component]
pub fn StatCard(
    /// Icon drawn in the circle.
    icon: IconName,
    /// What is measured ("Personas activas").
    #[prop(into)]
    label: String,
    /// The number, already formatted ("1.284", "92 %").
    #[prop(into)]
    value: String,
    /// Change against a previous period ("+12 % vs. mes anterior").
    #[prop(optional, into)]
    delta: Option<String>,
    /// Color of the delta.
    #[prop(optional)]
    tone: DeltaTone,
    /// Grey line under the value.
    #[prop(optional, into)]
    help: Option<String>,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let delta = delta.filter(|text| !text.trim().is_empty());
    let help = help.filter(|text| !text.trim().is_empty());
    view! {
        <div class=join_classes(
            "flex items-start gap-4 rounded-card border border-line bg-surface p-5 shadow-card",
            class.as_deref(),
        )>
            {icon_circle(icon)}
            <dl class="min-w-0">
                <dt class="text-sm text-ink-muted">{label}</dt>
                <dd class="mt-1 text-3xl font-bold tabular-nums text-ink">{value}</dd>
                {delta.map(|text| view! {
                    <dd class=format!("mt-1 text-sm font-medium {}", tone.class())>{text}</dd>
                })}
                {help.map(|text| view! { <dd class="mt-1 text-sm text-ink-muted">{text}</dd> })}
            </dl>
        </div>
    }
}

impl DeltaTone {
    /// Text color (literal, so Tailwind finds it).
    const fn class(self) -> &'static str {
        match self {
            DeltaTone::Positive => "text-success-fg",
            DeltaTone::Negative => "text-danger-fg",
            DeltaTone::Neutral => "text-ink-muted",
        }
    }
}

/// Card that links to a sub-screen.
#[component]
pub fn HubCard(
    /// Icon drawn in the circle.
    icon: IconName,
    /// Title ("Tipos de licencia").
    #[prop(into)]
    title: String,
    /// One line about what is inside.
    #[prop(optional, into)]
    description: Option<String>,
    /// Where the card leads.
    #[prop(into)]
    href: String,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let description = description.filter(|text| !text.trim().is_empty());
    view! {
        <a
            href=href
            class=join_classes(
                "group flex items-center gap-4 rounded-card border border-line bg-surface p-5 shadow-card \
                 transition-colors hover:border-brand-600 hover:bg-brand-50 \
                 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600",
                class.as_deref(),
            )
        >
            {icon_circle(icon)}
            <span class="min-w-0 flex-1">
                <span class="block text-base font-semibold text-ink">{title}</span>
                {description.map(|text| view! {
                    <span class="mt-0.5 block text-sm text-ink-muted">{text}</span>
                })}
            </span>
            <Icon
                name=IconName::ChevronRight
                size=20
                class="shrink-0 text-ink-subtle transition-transform group-hover:translate-x-0.5"
            />
        </a>
    }
}

/// Decorative icon in a soft brand circle.
fn icon_circle(icon: IconName) -> impl IntoView {
    view! {
        <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-brand-50 text-brand-600">
            <Icon name=icon size=20/>
        </span>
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

    /// Class of the element whose text starts right after its opening tag
    /// with `text`.
    fn class_before(html: &str, text: &str) -> String {
        let at = html
            .find(&format!(">{text}"))
            .unwrap_or_else(|| panic!("no {text} in {html}"));
        let open = html[..at].rfind('<').unwrap();
        attr(&html[open..=at], "class").unwrap().to_owned()
    }

    #[test]
    fn stat_card_pairs_label_and_value() {
        let html = render(|| {
            view! { <StatCard icon=IconName::Users label="Personas activas" value="1.284"/> }
        });

        assert_has_classes(
            attr(tags_with(&html, "<div")[0], "class").unwrap(),
            "rounded-card border border-line bg-surface shadow-card",
        );
        let svg = tags_with(&html, "<svg")[0];
        assert_eq!(attr(svg, "data-icon"), Some("users"));
        assert_eq!(attr(svg, "aria-hidden"), Some("true"));
        assert!(html.contains("<dl"), "{html}");
        assert!(html.contains(">Personas activas</dt>"), "{html}");
        assert!(html.contains(">1.284</dd>"), "{html}");
        assert_has_classes(&class_before(&html, "1.284"), "text-3xl font-bold text-ink");
        assert_has_classes(
            &class_before(&html, "Personas activas"),
            "text-sm text-ink-muted",
        );
        assert_eq!(html.matches("<dd").count(), 1, "{html}");
        let circle = &html[..html.find("<svg").unwrap()];
        let circle = &circle[circle.rfind('<').unwrap()..];
        assert_has_classes(
            attr(circle, "class").unwrap(),
            "inline-flex size-10 items-center justify-center rounded-pill bg-brand-50 text-brand-600",
        );
    }

    #[test]
    fn stat_card_delta_tones_and_help() {
        for (tone, color) in [
            (DeltaTone::Positive, "text-success-fg"),
            (DeltaTone::Negative, "text-danger-fg"),
            (DeltaTone::Neutral, "text-ink-muted"),
        ] {
            let html = render(|| {
                view! {
                    <StatCard icon=IconName::Clock label="Horas extra" value="42"
                        delta="+12 % vs. mes anterior" tone=tone help="Últimos 30 días" class="h-full"/>
                }
            });
            assert!(html.contains(">+12 % vs. mes anterior</dd>"), "{html}");
            assert_has_classes(&class_before(&html, "+12 %"), color);
            assert!(html.contains(">Últimos 30 días</dd>"), "{html}");
            assert_has_classes(
                attr(tags_with(&html, "<div")[0], "class").unwrap(),
                "h-full",
            );
        }
    }

    #[test]
    fn hub_card_is_a_single_link() {
        let html = render(|| {
            view! {
                <HubCard icon=IconName::Calendar title="Tipos de licencia"
                    description="Vacaciones, estudio y otras ausencias" href="/admin/licencias/tipos"/>
            }
        });

        assert!(html.starts_with("<a "), "{html}");
        assert!(html.ends_with("</a>"), "{html}");
        assert_eq!(html.matches("<a ").count(), 1, "{html}");
        assert!(!html.contains("<button"), "{html}");
        let link = tags_with(&html, "<a ")[0];
        assert_eq!(attr(link, "href"), Some("/admin/licencias/tipos"));
        assert_eq!(attr(link, "aria-label"), None, "the text is its name");
        assert_has_classes(
            attr(link, "class").unwrap(),
            "group flex items-center rounded-card border border-line bg-surface shadow-card \
             focus-visible:outline-2 focus-visible:outline-brand-600",
        );
        let title_at = html.find(">Tipos de licencia<").unwrap();
        let description_at = html
            .find(">Vacaciones, estudio y otras ausencias<")
            .unwrap();
        assert!(title_at < description_at, "{html}");
        let icons: Vec<_> = tags_with(&html, "<svg")
            .into_iter()
            .map(|svg| (attr(svg, "data-icon").unwrap(), attr(svg, "aria-hidden")))
            .collect();
        assert_eq!(
            icons,
            [("calendar", Some("true")), ("chevron-right", Some("true"))],
            "{html}"
        );
    }

    #[test]
    fn hub_card_without_description() {
        let html = render(|| {
            view! { <HubCard icon=IconName::Settings title="Ajustes" href="/admin/ajustes" class="h-full"/> }
        });

        assert!(html.contains(">Ajustes<"), "{html}");
        assert_eq!(html.matches("text-ink-muted").count(), 0, "{html}");
        assert_has_classes(attr(tags_with(&html, "<a ")[0], "class").unwrap(), "h-full");
    }
}

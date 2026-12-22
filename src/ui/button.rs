//! Buttons (F0-03, issue #20).
//!
//! - [`Button`]: an action with a visible label. Variants primary, outline,
//!   text and danger; three sizes; optional leading [`Icon`]; disabled.
//! - [`IconButton`]: a square, icon-only action. Its accessible `label` is a
//!   required prop (omitting it does not compile) and must not be blank.
//!
//! Both render `<button type=…>`, or `<a href=…>` when given `href`.
//! Styling only uses the design tokens in `style/tailwind.css` (README §2.6:
//! radius ~8 px, height ~40 px, icon on the left, grey when disabled).
//! Leptos forwards event handlers and extra attributes to the root element:
//! `<Button on:click=…>`, `<Button attr:form="perfil">`.

use leptos::either::Either;
use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Visual style of a [`Button`] or [`IconButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// Filled with the brand color: the main action of a screen.
    #[default]
    Primary,
    /// Brand border on the surface: secondary actions (filtrar, descargar).
    Outline,
    /// No border or fill, brand text: link-like actions (cancelar).
    Text,
    /// Filled red: destructive actions (eliminar).
    Danger,
}

/// Height (and padding) of a [`Button`]; side of an [`IconButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// 32 px.
    Sm,
    /// 40 px.
    #[default]
    Md,
    /// 48 px.
    Lg,
}

/// `type` attribute of a `<button>` (ignored when rendering a link).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonType {
    /// `type="button"`: never submits a form by accident.
    #[default]
    Button,
    /// `type="submit"`.
    Submit,
    /// `type="reset"`.
    Reset,
}

/// Action with a visible label.
#[component]
pub fn Button(
    /// Visual style.
    #[prop(optional)]
    variant: ButtonVariant,
    /// Height and padding.
    #[prop(optional)]
    size: ButtonSize,
    /// `type` of the `<button>`.
    #[prop(optional)]
    kind: ButtonType,
    /// Disables the action (grey, not clickable; a link loses its `href`).
    #[prop(optional, into)]
    disabled: Signal<bool>,
    /// Render a link to this URL instead of a `<button>`.
    #[prop(optional, into)]
    href: Option<String>,
    /// Icon drawn before the label.
    #[prop(optional)]
    icon: Option<IconName>,
    /// Extra classes for the root element (layout: `w-full`, margins…).
    #[prop(optional, into)]
    class: Option<String>,
    /// The label.
    children: Children,
) -> impl IntoView {
    let icon = icon.map(|name| view! { <Icon name=name size=size.icon_px() class="shrink-0"/> });
    let content = view! { {icon} {children()} };
    let class = move || classes(variant, size.padding(), disabled.get(), class.as_deref());
    render_root(href, kind, disabled, class, None, content)
}

/// Square, icon-only action with a required accessible label.
///
/// ```compile_fail
/// use leptos::prelude::*;
/// use nexo::ui::{IconButton, IconName};
/// // Missing `label`: an icon-only button without an accessible name.
/// let _ = view! { <IconButton icon=IconName::Download/> };
/// ```
///
/// ```
/// use leptos::prelude::*;
/// use nexo::ui::{IconButton, IconName};
/// let html = Owner::new().with(|| {
///     view! { <IconButton icon=IconName::Download label="Descargar"/> }.to_html()
/// });
/// assert!(html.contains(r#"aria-label="Descargar""#));
/// ```
///
/// # Panics
///
/// If `label` is blank: that is a programming error, not user input.
#[component]
pub fn IconButton(
    /// The icon.
    icon: IconName,
    /// Accessible name (`aria-label`), also shown as a tooltip (`title`).
    #[prop(into)]
    label: String,
    /// Visual style; icon-only buttons are outlined by default.
    #[prop(default = ButtonVariant::Outline)]
    variant: ButtonVariant,
    /// Side of the square.
    #[prop(optional)]
    size: ButtonSize,
    /// `type` of the `<button>`.
    #[prop(optional)]
    kind: ButtonType,
    /// Disables the action (grey, not clickable; a link loses its `href`).
    #[prop(optional, into)]
    disabled: Signal<bool>,
    /// Render a link to this URL instead of a `<button>`.
    #[prop(optional, into)]
    href: Option<String>,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    assert!(
        !label.trim().is_empty(),
        "IconButton needs a non-blank accessible label"
    );
    let content = view! { <Icon name=icon size=size.icon_px()/> };
    let class = move || classes(variant, size.square(), disabled.get(), class.as_deref());
    render_root(href, kind, disabled, class, Some(label), content)
}

/// Classes shared by every button: layout, shape, type and focus ring.
const BASE: &str = "inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap \
    rounded-control font-semibold transition-colors \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

impl ButtonVariant {
    /// Colors of the enabled state (Tailwind scans these literals).
    const fn enabled(self) -> &'static str {
        match self {
            ButtonVariant::Primary => {
                "border border-transparent bg-brand-600 text-on-brand hover:bg-brand-700"
            }
            ButtonVariant::Outline => {
                "border border-brand-600 bg-surface text-brand-600 hover:bg-brand-50"
            }
            ButtonVariant::Text => {
                "border border-transparent bg-transparent text-brand-600 hover:bg-brand-50"
            }
            // White, not `on-brand`: an organization may recolor the brand
            // (and its foreground) but danger stays red.
            ButtonVariant::Danger => {
                "border border-transparent bg-danger text-white hover:bg-danger-fg"
            }
        }
    }

    /// Colors of the disabled state: grey, no hover.
    const fn disabled(self) -> &'static str {
        match self {
            ButtonVariant::Text => {
                "cursor-not-allowed border border-transparent bg-transparent text-ink-subtle"
            }
            _ => "cursor-not-allowed border border-transparent bg-surface-muted text-ink-subtle",
        }
    }
}

impl ButtonSize {
    /// Height, padding and text size of a [`Button`].
    const fn padding(self) -> &'static str {
        match self {
            ButtonSize::Sm => "h-8 px-3 text-sm",
            ButtonSize::Md => "h-10 px-4 text-sm",
            ButtonSize::Lg => "h-12 px-5 text-base",
        }
    }

    /// Side of an [`IconButton`].
    const fn square(self) -> &'static str {
        match self {
            ButtonSize::Sm => "size-8",
            ButtonSize::Md => "size-10",
            ButtonSize::Lg => "size-12",
        }
    }

    /// Icon size in px.
    const fn icon_px(self) -> u32 {
        match self {
            ButtonSize::Sm => 16,
            ButtonSize::Md => 18,
            ButtonSize::Lg => 20,
        }
    }
}

impl ButtonType {
    /// Value of the `type` attribute.
    pub const fn as_str(self) -> &'static str {
        match self {
            ButtonType::Button => "button",
            ButtonType::Submit => "submit",
            ButtonType::Reset => "reset",
        }
    }
}

/// The classes of an enabled [`Button`] of `variant` and `size`, for a
/// trigger the kit renders itself (a [`super::MenuButton`] that looks like
/// a button: "Nuevo usuario").
pub fn button_class(variant: ButtonVariant, size: ButtonSize) -> String {
    classes(variant, size.padding(), false, None)
}

fn classes(variant: ButtonVariant, size: &str, disabled: bool, extra: Option<&str>) -> String {
    let colors = if disabled {
        variant.disabled()
    } else {
        variant.enabled()
    };
    let mut class = format!("{BASE} {size} {colors}");
    if let Some(extra) = extra.filter(|e| !e.trim().is_empty()) {
        class.push(' ');
        class.push_str(extra);
    }
    class
}

/// `<a>` when there is an `href`, `<button>` otherwise. A disabled link
/// loses its `href` (so it cannot be followed or focused) and announces
/// itself as a disabled link.
fn render_root(
    href: Option<String>,
    kind: ButtonType,
    disabled: Signal<bool>,
    class: impl Fn() -> String + Send + Sync + 'static,
    label: Option<String>,
    content: impl IntoView + 'static,
) -> impl IntoView {
    let title = label.clone();
    match href {
        Some(href) => Either::Left(view! {
            <a
                href=move || (!disabled.get()).then(|| href.clone())
                role=move || disabled.get().then_some("link")
                aria-disabled=move || disabled.get().then_some("true")
                class=class
                aria-label=label
                title=title
            >
                {content}
            </a>
        }),
        None => Either::Right(view! {
            <button
                type=kind.as_str()
                disabled=move || disabled.get()
                class=class
                aria-label=label
                title=title
            >
                {content}
            </button>
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds and renders inside a reactive owner, as SSR does (props like
    /// `disabled` are signals, which need one).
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
    fn default_button_is_a_primary_md_button() {
        let html = render(|| view! { <Button>"Guardar"</Button> });

        assert!(html.starts_with(r#"<button type="button""#), "{html}");
        assert!(html.contains(">Guardar</button>"), "{html}");
        assert!(!html.contains("disabled"), "{html}");
        let class = root_class(&html);
        assert_has_classes(
            class,
            "inline-flex items-center gap-2 rounded-control font-semibold \
             bg-brand-600 text-on-brand hover:bg-brand-700 h-10 px-4 text-sm \
             focus-visible:outline-2 focus-visible:outline-brand-600",
        );
        assert!(!class.contains('#') && !class.contains('['), "{class}");
    }

    #[test]
    fn each_variant_uses_its_token_classes() {
        for (variant, expected) in [
            (
                ButtonVariant::Primary,
                "bg-brand-600 text-on-brand hover:bg-brand-700",
            ),
            (
                ButtonVariant::Outline,
                "border border-brand-600 bg-surface text-brand-600 hover:bg-brand-50",
            ),
            (
                ButtonVariant::Text,
                "bg-transparent text-brand-600 hover:bg-brand-50",
            ),
            (
                ButtonVariant::Danger,
                "bg-danger text-white hover:bg-danger-fg",
            ),
        ] {
            let html = render(|| view! { <Button variant=variant>"Acción"</Button> });
            let class = root_class(&html);
            assert_has_classes(class, expected);
            assert_has_classes(class, "rounded-control");
            assert!(!class.contains('#') && !class.contains('['), "{class}");
        }
    }

    #[test]
    fn sizes_set_height_and_padding() {
        for (size, expected) in [
            (ButtonSize::Sm, "h-8 px-3 text-sm"),
            (ButtonSize::Md, "h-10 px-4 text-sm"),
            (ButtonSize::Lg, "h-12 px-5 text-base"),
        ] {
            let html = render(|| view! { <Button size=size>"Acción"</Button> });
            assert_has_classes(root_class(&html), expected);
        }
    }

    #[test]
    fn kind_sets_the_button_type() {
        let html = render(|| view! { <Button kind=ButtonType::Submit>"Enviar"</Button> });
        assert!(html.starts_with(r#"<button type="submit""#), "{html}");
        let html = render(|| view! { <Button kind=ButtonType::Reset>"Limpiar"</Button> });
        assert!(html.starts_with(r#"<button type="reset""#), "{html}");
    }

    #[test]
    fn disabled_button_is_grey_and_has_the_disabled_attribute() {
        for variant in [
            ButtonVariant::Primary,
            ButtonVariant::Outline,
            ButtonVariant::Danger,
        ] {
            let html =
                render(|| view! { <Button variant=variant disabled=true>"Guardar"</Button> });
            assert!(html.contains(" disabled"), "{html}");
            let class = root_class(&html);
            assert_has_classes(class, "cursor-not-allowed bg-surface-muted text-ink-subtle");
            assert!(
                !class.contains("hover:"),
                "disabled must not react: {class}"
            );
        }
        let html = render(
            || view! { <Button variant=ButtonVariant::Text disabled=true>"Cancelar"</Button> },
        );
        assert!(html.contains(" disabled"), "{html}");
        let class = root_class(&html);
        assert_has_classes(class, "cursor-not-allowed bg-transparent text-ink-subtle");
        assert!(!class.contains("hover:"), "{class}");
    }

    #[test]
    fn leading_icon_is_decorative_and_before_the_label() {
        let html = render(|| view! { <Button icon=IconName::Plus>"Nuevo"</Button> });

        let icon = html
            .find(r#"data-icon="plus""#)
            .unwrap_or_else(|| panic!("{html}"));
        let label = html.find("Nuevo").unwrap();
        assert!(icon < label, "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
        assert!(html.contains(r#"width="18""#), "{html}");
        assert!(!html.contains("aria-label"), "{html}");
    }

    #[test]
    fn href_renders_a_link_instead_of_a_button() {
        let html = render(
            || view! { <Button href="/panel/personas" variant=ButtonVariant::Outline>"Ver todos"</Button> },
        );

        assert!(html.starts_with("<a "), "{html}");
        assert!(html.contains(r#"href="/panel/personas""#), "{html}");
        assert!(html.trim_end().ends_with("</a>"), "{html}");
        assert!(!html.contains("<button"), "{html}");
        assert!(!html.contains("type="), "{html}");
        assert!(!html.contains("aria-disabled"), "{html}");
        assert_has_classes(root_class(&html), "border-brand-600 rounded-control");
    }

    #[test]
    fn disabled_link_drops_href_and_is_aria_disabled() {
        let html = render(|| view! { <Button href="/panel" disabled=true>"Ir"</Button> });

        assert!(html.starts_with("<a "), "{html}");
        assert!(!html.contains("href="), "{html}");
        assert!(html.contains(r#"aria-disabled="true""#), "{html}");
        assert!(html.contains(r#"role="link""#), "{html}");
        assert_has_classes(root_class(&html), "cursor-not-allowed text-ink-subtle");
    }

    #[test]
    fn icon_button_is_square_labelled_and_outlined_by_default() {
        let html = render(|| view! { <IconButton icon=IconName::Download label="Descargar"/> });

        assert!(html.starts_with(r#"<button type="button""#), "{html}");
        assert!(html.contains(r#"aria-label="Descargar""#), "{html}");
        assert!(html.contains(r#"title="Descargar""#), "{html}");
        assert!(html.contains(r#"data-icon="download""#), "{html}");
        assert!(html.contains(r#"aria-hidden="true""#), "{html}");
        let class = root_class(&html);
        assert_has_classes(class, "size-10 rounded-control border-brand-600 bg-surface");
        assert!(!class.split_whitespace().any(|c| c == "px-4"), "{class}");
        // The only text is the accessible name: no visible label.
        assert!(!html.contains(">Descargar<"), "{html}");
    }

    #[test]
    fn icon_button_sizes_and_link() {
        let html = render(|| {
            view! {
                <IconButton icon=IconName::Settings label="Ajustes" size=ButtonSize::Sm href="/panel/ajustes"/>
            }
        });

        assert!(html.starts_with("<a "), "{html}");
        assert!(html.contains(r#"href="/panel/ajustes""#), "{html}");
        assert!(html.contains(r#"aria-label="Ajustes""#), "{html}");
        assert!(html.contains(r#"width="16""#), "{html}");
        assert_has_classes(root_class(&html), "size-8");
    }

    #[test]
    fn disabled_icon_button() {
        let html = render(|| {
            view! {
                <IconButton icon=IconName::Trash label="Eliminar" variant=ButtonVariant::Danger disabled=true/>
            }
        });

        assert!(html.contains(" disabled"), "{html}");
        assert!(html.contains(r#"aria-label="Eliminar""#), "{html}");
        assert_has_classes(
            root_class(&html),
            "size-10 cursor-not-allowed bg-surface-muted",
        );
    }

    #[test]
    #[should_panic(expected = "IconButton needs a non-blank accessible label")]
    fn icon_button_rejects_a_blank_label() {
        let _ = render(|| view! { <IconButton icon=IconName::X label="  "/> });
    }

    #[test]
    fn extra_class_is_appended() {
        let html = render(|| view! { <Button class="w-full">"Continuar"</Button> });
        assert_has_classes(root_class(&html), "w-full bg-brand-600");
    }
}

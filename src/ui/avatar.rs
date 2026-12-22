//! Avatars (F0-12, issue #29).
//!
//! - [`Avatar`]: circle with a photo or the person's initials (see
//!   [`initials`]), five sizes, optional presence dot in the corner.
//! - [`AvatarStack`]: overlapping avatars, at most `max`, then a "+K"
//!   bubble; the group's accessible name is the total ("12 personas").
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use leptos::either::EitherOf3;
use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Diameter of an [`Avatar`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AvatarSize {
    /// 24 px.
    Xs,
    /// 32 px.
    Sm,
    /// 40 px.
    #[default]
    Md,
    /// 48 px.
    Lg,
    /// 64 px.
    Xl,
    /// 96 px (the header of a public profile).
    Xxl,
}

/// Presence shown as a dot in the corner of an [`Avatar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// "En línea".
    Online,
    /// "Ausente".
    Away,
    /// "Ocupado".
    Busy,
    /// "Desconectado".
    Offline,
}

/// Initials of a name: the first letter of its first and last words,
/// uppercased ("ana maría pérez" → "AP"; one word → one letter).
///
/// Accent-safe: works on characters, not bytes, and keeps combining marks
/// that follow the letter, so a decomposed "N" + U+0303 stays "Ñ". Words
/// without letters or digits are ignored and leading punctuation is
/// skipped ("(Ana)" → "A"). Returns an empty string when there is nothing
/// to take.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let picked: &[&str] = match words.as_slice() {
        [] => &[],
        [only] => &[*only],
        [first, .., last] => &[*first, *last],
    };
    let mut out = String::new();
    for word in picked {
        let mut chars = word.chars().skip_while(|c| !c.is_alphanumeric());
        if let Some(letter) = chars.next() {
            out.extend(letter.to_uppercase());
            out.extend(chars.take_while(|&c| is_combining_mark(c)));
        }
    }
    out
}

/// Combining diacritical marks (the blocks used by Latin scripts), which
/// belong to the preceding letter in decomposed text.
fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

impl AvatarSize {
    /// Diameter and initials text size.
    const fn classes(self) -> &'static str {
        match self {
            AvatarSize::Xs => "size-6 text-xs",
            AvatarSize::Sm => "size-8 text-xs",
            AvatarSize::Md => "size-10 text-sm",
            AvatarSize::Lg => "size-12 text-base",
            AvatarSize::Xl => "size-16 text-xl",
            AvatarSize::Xxl => "size-24 text-[2rem]",
        }
    }

    /// Diameter of the presence dot.
    const fn dot(self) -> &'static str {
        match self {
            AvatarSize::Xs | AvatarSize::Sm => "size-2",
            AvatarSize::Md | AvatarSize::Lg => "size-2.5",
            AvatarSize::Xl => "size-3.5",
            AvatarSize::Xxl => "size-4",
        }
    }

    /// Size of the fallback icon, in px.
    const fn icon_px(self) -> u32 {
        match self {
            AvatarSize::Xs => 14,
            AvatarSize::Sm => 16,
            AvatarSize::Md => 20,
            AvatarSize::Lg => 24,
            AvatarSize::Xl => 32,
            AvatarSize::Xxl => 48,
        }
    }
}

impl Presence {
    /// Accessible name of the dot.
    pub const fn label(self) -> &'static str {
        match self {
            Presence::Online => "En línea",
            Presence::Away => "Ausente",
            Presence::Busy => "Ocupado",
            Presence::Offline => "Desconectado",
        }
    }

    const fn color(self) -> &'static str {
        match self {
            Presence::Online => "bg-success",
            Presence::Away => "bg-warning",
            Presence::Busy => "bg-danger",
            Presence::Offline => "bg-neutral",
        }
    }
}

/// Circle with a photo or initials.
#[component]
pub fn Avatar(
    /// Full name: source of the initials and accessible name.
    #[prop(into)]
    name: String,
    /// Photo URL; initials are shown when absent or blank.
    #[prop(optional, into)]
    src: Option<String>,
    /// Diameter.
    #[prop(optional)]
    size: AvatarSize,
    /// Presence dot.
    #[prop(optional)]
    presence: Option<Presence>,
    /// Hidden from assistive technology (the name is already shown next to
    /// it, e.g. in a table cell).
    #[prop(optional)]
    decorative: bool,
    /// Extra classes for the root element.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView {
    let src = src.filter(|s| !s.trim().is_empty());
    let face = match src {
        Some(src) => {
            let alt = if decorative { String::new() } else { name };
            EitherOf3::A(view! {
                <img
                    src=src
                    alt=alt
                    class=format!("{} rounded-pill object-cover", size.classes())
                />
            })
        }
        None => {
            let class = format!(
                "{} inline-flex items-center justify-center rounded-pill bg-brand-100 font-semibold text-brand-700 select-none",
                size.classes(),
            );
            let role = (!decorative).then_some("img");
            let initials = initials(&name);
            let label = (!decorative).then_some(name);
            if initials.is_empty() {
                EitherOf3::B(view! {
                    <span role=role aria-label=label class=class>
                        <Icon name=IconName::User size=size.icon_px()/>
                    </span>
                })
            } else {
                EitherOf3::C(view! {
                    <span role=role aria-label=label class=class>
                        {initials}
                    </span>
                })
            }
        }
    };
    let dot = presence.map(|p| {
        view! {
            <span
                role=(!decorative).then_some("img")
                aria-label=(!decorative).then_some(p.label())
                title=(!decorative).then_some(p.label())
                class=format!(
                    "absolute right-0 bottom-0 block {} rounded-pill ring-2 ring-surface {}",
                    size.dot(),
                    p.color(),
                )
            ></span>
        }
    });
    let class = match class.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(extra) => format!("relative inline-flex shrink-0 rounded-pill {extra}"),
        None => "relative inline-flex shrink-0 rounded-pill".to_owned(),
    };
    view! {
        <span aria-hidden=decorative.then_some("true") class=class>
            {face}
            {dot}
        </span>
    }
}

/// One person in an [`AvatarStack`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvatarItem {
    /// Full name.
    pub name: String,
    /// Photo URL.
    pub src: Option<String>,
}

impl AvatarItem {
    /// A person shown with initials.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            src: None,
        }
    }

    /// The same person with a photo.
    pub fn with_photo(mut self, src: impl Into<String>) -> Self {
        self.src = Some(src.into());
        self
    }
}

/// Overlapping avatars: the first `max`, then "+K" for the rest.
/// Renders nothing when `avatars` is empty.
#[component]
pub fn AvatarStack(
    /// People, in display order.
    avatars: Vec<AvatarItem>,
    /// Avatars shown before the "+K" bubble.
    #[prop(default = 4)]
    max: usize,
    /// Diameter of every avatar.
    #[prop(default = AvatarSize::Sm)]
    size: AvatarSize,
    /// Accessible name of the group (default "N personas").
    #[prop(optional, into)]
    label: Option<String>,
) -> impl IntoView {
    let total = avatars.len();
    if total == 0 {
        return None;
    }
    let label = label.unwrap_or_else(|| personas(total));
    let hidden = total.saturating_sub(max);
    let shown: Vec<_> = avatars
        .into_iter()
        .take(max)
        .map(|item| {
            view! {
                <Avatar
                    name=item.name
                    src=item.src.unwrap_or_default()
                    size=size
                    class="ring-2 ring-surface"
                />
            }
        })
        .collect();
    let overflow = (hidden > 0).then(|| {
        let more = format!("{} más", personas(hidden));
        view! {
            <span
                role="img"
                aria-label=more.clone()
                title=more
                class=format!(
                    "{} relative inline-flex shrink-0 items-center justify-center rounded-pill bg-surface-muted font-semibold text-ink-muted ring-2 ring-surface",
                    size.classes(),
                )
            >
                {format!("+{hidden}")}
            </span>
        }
    });
    Some(view! {
        <div role="group" aria-label=label class="flex items-center -space-x-2">
            {shown}
            {overflow}
        </div>
    })
}

/// "1 persona", "N personas".
fn personas(n: usize) -> String {
    if n == 1 {
        "1 persona".to_owned()
    } else {
        format!("{n} personas")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds and renders inside a reactive owner, as SSR does.
    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    /// Value of the `class` attribute of the element whose markup contains
    /// `marker` (searched backwards to its opening `<`, unless `marker` is
    /// itself an opening tag).
    fn class_of<'a>(html: &'a str, marker: &str) -> &'a str {
        let at = html
            .find(marker)
            .unwrap_or_else(|| panic!("no {marker} in {html}"));
        let open = if marker.starts_with('<') {
            at
        } else {
            html[..at].rfind('<').unwrap()
        };
        let tag_end = open + html[open..].find('>').unwrap();
        let tag = &html[open..tag_end];
        let start = tag
            .find(r#"class=""#)
            .unwrap_or_else(|| panic!("no class in {tag}"))
            + r#"class=""#.len();
        let len = tag[start..].find('"').unwrap();
        &tag[start..start + len]
    }

    #[test]
    fn initials_take_first_and_last_word() {
        assert_eq!(initials("Ana Pérez"), "AP");
        assert_eq!(initials("ana maría pérez"), "AP");
        assert_eq!(initials("  Ana \t  Pérez  "), "AP");
        assert_eq!(initials("Émilie-Anne Dubois"), "ÉD");
    }

    #[test]
    fn initials_of_a_single_word_are_one_letter() {
        assert_eq!(initials("Óscar"), "Ó");
        assert_eq!(initials("nexo"), "N");
    }

    #[test]
    fn initials_are_accent_safe() {
        assert_eq!(initials("ángela núñez"), "ÁN");
        assert_eq!(initials("Ñandú Ibáñez"), "ÑI");
        // Decomposed (NFD): the combining mark stays with its letter.
        assert_eq!(
            initials("a\u{301}ngela n\u{303}u\u{301}n\u{303}ez"),
            "A\u{301}N\u{303}"
        );
    }

    #[test]
    fn initials_skip_punctuation_and_empty_names() {
        assert_eq!(initials("(Ana) Pérez"), "AP");
        assert_eq!(initials("Ana -"), "A");
        assert_eq!(initials(""), "");
        assert_eq!(initials("  "), "");
        assert_eq!(initials("- ·"), "");
    }

    #[test]
    fn initials_avatar_is_a_labelled_circle() {
        let html = render(|| view! { <Avatar name="Ana Pérez"/> });

        assert!(html.starts_with("<span"), "{html}");
        assert!(html.contains(r#"role="img""#), "{html}");
        assert!(html.contains(r#"aria-label="Ana Pérez""#), "{html}");
        assert!(html.contains(">AP</span>"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert_has_classes(
            class_of(&html, ">AP<"),
            "size-10 text-sm rounded-pill bg-brand-100 font-semibold text-brand-700",
        );
        assert_has_classes(
            class_of(&html, "<span"),
            "relative inline-flex rounded-pill",
        );
    }

    #[test]
    fn photo_avatar_renders_an_img_with_the_name_as_alt() {
        let html = render(
            || view! { <Avatar name="Ana Pérez" src="/fotos/ana.jpg" size=AvatarSize::Lg/> },
        );

        assert!(html.contains(r#"src="/fotos/ana.jpg""#), "{html}");
        assert!(html.contains(r#"alt="Ana Pérez""#), "{html}");
        assert!(!html.contains(">AP<"), "{html}");
        assert_has_classes(class_of(&html, "<img"), "size-12 rounded-pill object-cover");
    }

    #[test]
    fn blank_photo_falls_back_to_initials() {
        let html = render(|| view! { <Avatar name="Ana Pérez" src=" "/> });

        assert!(!html.contains("<img"), "{html}");
        assert!(html.contains(">AP</span>"), "{html}");
    }

    #[test]
    fn sizes_set_the_diameter() {
        for (size, expected) in [
            (AvatarSize::Xs, "size-6"),
            (AvatarSize::Sm, "size-8"),
            (AvatarSize::Md, "size-10"),
            (AvatarSize::Lg, "size-12"),
            (AvatarSize::Xl, "size-16"),
            (AvatarSize::Xxl, "size-24"),
        ] {
            let html = render(|| view! { <Avatar name="Ana Pérez" size=size/> });
            assert_has_classes(class_of(&html, ">AP<"), expected);
        }
    }

    #[test]
    fn name_without_initials_shows_a_user_icon() {
        let html = render(|| view! { <Avatar name="-"/> });

        assert!(html.contains(r#"data-icon="user""#), "{html}");
        assert!(html.contains(r#"aria-label="-""#), "{html}");
    }

    #[test]
    fn presence_dot_is_labelled_and_colored() {
        for (presence, label, color) in [
            (Presence::Online, "En línea", "bg-success"),
            (Presence::Away, "Ausente", "bg-warning"),
            (Presence::Busy, "Ocupado", "bg-danger"),
            (Presence::Offline, "Desconectado", "bg-neutral"),
        ] {
            let html = render(|| view! { <Avatar name="Ana Pérez" presence=presence/> });
            let marker = format!(r#"aria-label="{label}""#);
            assert!(html.contains(&marker), "{html}");
            assert_has_classes(
                class_of(&html, &marker),
                &format!("absolute right-0 bottom-0 rounded-pill ring-2 ring-surface {color}"),
            );
        }
        let html = render(|| view! { <Avatar name="Ana Pérez"/> });
        assert!(!html.contains("absolute"), "{html}");
    }

    #[test]
    fn decorative_avatar_is_hidden_from_assistive_technology() {
        let html = render(|| {
            view! { <Avatar name="Ana Pérez" presence=Presence::Online decorative=true/> }
        });
        assert!(html.starts_with(r#"<span aria-hidden="true""#), "{html}");
        assert!(!html.contains("role="), "{html}");
        assert!(!html.contains("aria-label"), "{html}");

        let html = render(|| view! { <Avatar name="Ana Pérez" src="/a.jpg" decorative=true/> });
        assert!(html.contains(r#"alt="""#), "{html}");
    }

    fn people(n: usize) -> Vec<AvatarItem> {
        (1..=n)
            .map(|i| AvatarItem::new(format!("Persona {i}")))
            .collect()
    }

    #[test]
    fn stack_within_max_shows_everyone_without_overflow() {
        let html = render(|| view! { <AvatarStack avatars=people(3) max=3/> });

        assert!(
            html.starts_with(r#"<div role="group" aria-label="3 personas""#),
            "{html}"
        );
        assert_eq!(html.matches(r#"aria-label="Persona "#).count(), 3, "{html}");
        assert!(!html.contains('+'), "{html}");
        assert_has_classes(
            class_of(&html, "role=\"group\""),
            "flex items-center -space-x-2",
        );
        assert_has_classes(class_of(&html, ">P1<"), "size-8");
        // Each avatar is ringed with the surface color so overlaps read.
        assert_eq!(html.matches("ring-2 ring-surface").count(), 3, "{html}");
    }

    #[test]
    fn stack_over_max_shows_plus_k() {
        let html = render(|| view! { <AvatarStack avatars=people(12)/> });

        assert!(html.contains(r#"aria-label="12 personas""#), "{html}");
        assert_eq!(html.matches(r#"aria-label="Persona "#).count(), 4, "{html}");
        assert!(html.contains(r#"aria-label="Persona 4""#), "{html}");
        assert!(!html.contains(r#"aria-label="Persona 5""#), "{html}");
        assert!(html.contains(r#"aria-label="8 personas más""#), "{html}");
        assert!(html.contains(">+8</span>"), "{html}");
        assert_has_classes(
            class_of(&html, ">+8<"),
            "size-8 rounded-pill bg-surface-muted text-ink-muted ring-2 ring-surface",
        );
    }

    #[test]
    fn stack_one_over_max_and_singular_labels() {
        let html = render(|| view! { <AvatarStack avatars=people(3) max=2/> });
        assert!(html.contains(r#"aria-label="1 persona más""#), "{html}");
        assert!(html.contains(">+1</span>"), "{html}");

        let html = render(|| view! { <AvatarStack avatars=people(1)/> });
        assert!(html.contains(r#"aria-label="1 persona""#), "{html}");
    }

    #[test]
    fn stack_custom_label_photos_and_empty() {
        let html = render(|| {
            view! {
                <AvatarStack
                    avatars=vec![AvatarItem::new("Ana Pérez").with_photo("/a.jpg")]
                    label="Participantes: 1"
                />
            }
        });
        assert!(html.contains(r#"aria-label="Participantes: 1""#), "{html}");
        assert!(html.contains(r#"src="/a.jpg""#), "{html}");

        let html = render(|| view! { <AvatarStack avatars=vec![]/> });
        assert!(!html.contains("<div"), "{html}");
    }
}

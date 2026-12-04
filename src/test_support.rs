//! HTML-scanning helpers shared by the server-render tests (the HTTP tests
//! of [`crate::router`] and the component tests of [`crate::shell`]).
//!
//! They read the HTML Leptos renders, which always quotes attribute values
//! with `"` and writes each opening tag on one line, so plain string
//! scanning is enough: no HTML parser dependency.

/// Opening tags of `html` that contain `marker`, in document order.
pub fn open_tags<'a>(html: &'a str, marker: &str) -> Vec<&'a str> {
    html.match_indices('<')
        .map(|(at, _)| &html[at..=at + html[at..].find('>').unwrap()])
        .filter(|tag| tag.contains(marker))
        .collect()
}

/// Value of attribute `name` in the opening tag `tag`.
pub fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(r#" {name}=""#);
    let start = tag.find(&needle)? + needle.len();
    let len = tag[start..].find('"').unwrap();
    Some(&tag[start..start + len])
}

/// Whether the opening tag `tag` lists `class` in its `class` attribute.
pub fn has_class(tag: &str, class: &str) -> bool {
    attr(tag, "class").is_some_and(|c| c.split_whitespace().any(|c| c == class))
}

/// `(href, is_current_page)` of every link in `html`, in document order.
pub fn links(html: &str) -> Vec<(String, bool)> {
    html.split("<a ")
        .skip(1)
        .map(|rest| {
            let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
            let href = tag
                .split("href=\"")
                .nth(1)
                .and_then(|value| value.split('"').next())
                .unwrap_or_default()
                .to_string();
            (href, tag.contains(r#"aria-current="page""#))
        })
        .collect()
}

/// The first `<tag …>…</tag>` element of `html` (not nesting-aware: the
/// element must not contain another `<tag`).
pub fn element<'a>(html: &'a str, tag: &str) -> &'a str {
    let start = html
        .find(&format!("<{tag}"))
        .unwrap_or_else(|| panic!("no <{tag}> in the page"));
    let close = format!("</{tag}>");
    let end = start
        + html[start..]
            .find(&close)
            .unwrap_or_else(|| panic!("<{tag}> does not close"))
        + close.len();
    &html[start..end]
}

/// The desktop sidebar of a rendered shell page (`<aside …>…</aside>`).
pub fn sidebar(body: &str) -> &str {
    element(body, "aside")
}

/// The top bar of a rendered shell page (first `<header …>…</header>`).
pub fn top_bar(body: &str) -> &str {
    element(body, "header")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_read_tags_attributes_and_links() {
        let html =
            r#"<div class="a b"><a href="/x" aria-current="page">X</a><a href="/y">Y</a></div>"#;
        let div = open_tags(html, "<div")[0];
        assert!(has_class(div, "b") && !has_class(div, "c"));
        assert_eq!(attr(div, "class"), Some("a b"));
        assert_eq!(attr(div, "id"), None);
        assert_eq!(
            links(html),
            [("/x".to_string(), true), ("/y".to_string(), false)]
        );
        assert_eq!(
            element(html, "a"),
            r#"<a href="/x" aria-current="page">X</a>"#
        );
    }
}

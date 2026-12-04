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

/// Elements that never have a closing tag.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elements whose content is raw text: nothing inside them is markup.
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title"];

/// Flow (block-level) elements. A browser closes an open `<p>` when one
/// of them starts, and none of them belongs inside phrasing-only parents.
const BLOCK: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "details",
    "dialog",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "ul",
];

/// Parents whose content model is phrasing only.
const PHRASING_ONLY: &[&str] = &["span", "label", "strong", "em", "b", "i", "small"];

/// Interactive content: never inside `<a>` or `<button>`.
const INTERACTIVE: &[&str] = &[
    "a", "button", "details", "embed", "iframe", "input", "label", "select", "textarea",
];

/// Headings: a heading start tag closes an open heading.
const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];

/// Required direct parent of the table-structure and list elements.
fn required_parents(tag: &str) -> Option<&'static [&'static str]> {
    Some(match tag {
        "tr" => &["thead", "tbody", "tfoot"],
        "td" | "th" => &["tr"],
        "thead" | "tbody" | "tfoot" | "caption" | "colgroup" => &["table"],
        "li" => &["ul", "ol", "menu"],
        "option" => &["select", "optgroup", "datalist"],
        "optgroup" => &["select"],
        _ => return None,
    })
}

/// Required direct children of the table and select elements (the parser
/// moves anything else out of them, "foster parenting").
fn allowed_children(parent: &str) -> Option<&'static [&'static str]> {
    Some(match parent {
        "table" => &["caption", "colgroup", "thead", "tbody", "tfoot"],
        "thead" | "tbody" | "tfoot" => &["tr"],
        "tr" => &["td", "th"],
        "select" => &["option", "optgroup", "hr"],
        _ => return None,
    })
}

/// Nesting the HTML parser of a browser does not keep as written, plus
/// the invalid nesting rules the UI promises to follow; empty when `html`
/// is clean.
///
/// A server-rendered page is hydrated against the DOM the browser built
/// from its HTML: when the parser rewrites the markup (closes a `<p>`
/// before a `<div>`, drops a nested `<form>`, adds a `<tbody>`, moves
/// text out of a `<table>`), that DOM no longer matches what the client
/// expects and hydration panics. Comments (Leptos' hydration markers)
/// are allowed anywhere; SVG content is not checked.
pub fn nesting_violations(html: &str) -> Vec<String> {
    let mut violations = Vec::new();
    // Open elements, outermost first.
    let mut stack: Vec<String> = Vec::new();
    let mut at = 0;
    while at < html.len() {
        let rest = &html[at..];
        let Some(lt) = rest.find('<') else {
            check_text(rest, &stack, &mut violations);
            break;
        };
        check_text(&rest[..lt], &stack, &mut violations);
        at += lt;
        let rest = &html[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            at += 4 + comment.find("-->").map_or(comment.len(), |end| end + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            at += rest.find('>').map_or(rest.len(), |end| end + 1);
            continue;
        }
        let tag_end = tag_end(rest);
        let tag = &rest[..tag_end];
        at += tag_end;
        if let Some(closing) = tag.strip_prefix("</") {
            let name = tag_name(closing);
            match stack.iter().rposition(|open| *open == name) {
                Some(index) if index + 1 == stack.len() => {
                    stack.pop();
                }
                Some(index) => {
                    violations.push(format!(
                        "</{name}> closes over unclosed <{}>",
                        stack[index + 1..].join("> <")
                    ));
                    stack.truncate(index);
                }
                None => violations.push(format!("stray </{name}>")),
            }
            continue;
        }
        let name = tag_name(&tag[1..]);
        if name.is_empty() {
            continue;
        }
        let in_svg = stack.iter().any(|open| open == "svg");
        if !in_svg {
            check_open(&name, tag, &stack, &mut violations);
        }
        if VOID.contains(&name.as_str()) || tag.ends_with("/>") {
            continue;
        }
        if RAW_TEXT.contains(&name.as_str()) {
            let close = format!("</{name}");
            at += html[at..].find(&close).unwrap_or(html.len() - at);
        }
        stack.push(name);
    }
    if !stack.is_empty() {
        violations.push(format!("unclosed <{}>", stack.join("> <")));
    }
    violations
}

/// Length of the tag starting at `rest[0] == '<'`, through its `>`
/// (quoted attribute values may contain `>`).
fn tag_end(rest: &str) -> usize {
    let mut quote = None;
    for (index, byte) in rest.bytes().enumerate() {
        match (quote, byte) {
            (None, b'"' | b'\'') => quote = Some(byte),
            (Some(open), _) if open == byte => quote = None,
            (None, b'>') => return index + 1,
            _ => {}
        }
    }
    rest.len()
}

/// The lowercase element name at the start of `tag` (after `<` or `</`).
fn tag_name(tag: &str) -> String {
    tag.chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Rules for the element `name` (opening tag `tag`) starting inside
/// `stack`.
fn check_open(name: &str, tag: &str, stack: &[String], violations: &mut Vec<String>) {
    let parent = stack.last().map(String::as_str);
    let inside = |ancestors: &[&str]| {
        stack
            .iter()
            .rev()
            .find(|open| ancestors.contains(&open.as_str()))
            .cloned()
    };
    let mut violation =
        |what: String| violations.push(format!("{what} (in <{}>)", stack.join("> <")));

    if BLOCK.contains(&name) && stack.iter().any(|open| open == "p") {
        violation(format!("<{name}> inside <p>"));
    }
    if name == "form" && stack.iter().any(|open| open == "form") {
        violation("<form> inside <form>".to_string());
    }
    let hidden_input = name == "input" && attr(tag, "type") == Some("hidden");
    if INTERACTIVE.contains(&name) && !hidden_input {
        if let Some(host) = inside(&["a", "button"]) {
            violation(format!("<{name}> inside <{host}>"));
        }
    }
    if BLOCK.contains(&name) {
        if let Some(host) = inside(PHRASING_ONLY) {
            violation(format!("<{name}> inside <{host}>"));
        }
    }
    if HEADINGS.contains(&name) {
        if let Some(host) = inside(HEADINGS) {
            violation(format!("<{name}> inside <{host}>"));
        }
    }
    if let Some(parents) = required_parents(name) {
        if !parent.is_some_and(|parent| parents.contains(&parent)) {
            violation(format!("<{name}> outside <{}>", parents.join(">/<")));
        }
    }
    if let Some(parent) = parent {
        if let Some(children) = allowed_children(parent) {
            if !children.contains(&name) {
                violation(format!("<{name}> directly inside <{parent}>"));
            }
        }
    }
}

/// Text is not allowed directly inside the table structure or a select.
fn check_text(text: &str, stack: &[String], violations: &mut Vec<String>) {
    let Some(parent) = stack.last() else { return };
    if allowed_children(parent).is_some() && !text.trim().is_empty() {
        violations.push(format!(
            "text {:?} directly inside <{parent}> (in <{}>)",
            text.trim(),
            stack.join("> <")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nesting_checker_accepts_valid_markup() {
        let html = concat!(
            "<!DOCTYPE html><html><head><title>a<b</title>",
            r#"<script>if (a < b) { x("</div>"); }</script></head><body>"#,
            r#"<main><div class="[&>svg]:x"><p>Hola <span>ok</span><!><!--<() />--></p>"#,
            r#"<form><input type="hidden" name="id"><button>Ir <span>x</span></button></form>"#,
            "<table><thead><tr><th>A</th></tr></thead><tbody><!><tr><td><div>1</div></td></tr></tbody></table>",
            "<ul><li><a href=\"/x\"><div>card</div></a></li></ul>",
            "<select><option>1</option><!></select><br>",
            r#"<svg viewBox="0 0 1 1"><title>t</title><g><path d="M0"/></g></svg>"#,
            "<textarea><div></textarea></div></main></body></html>",
        );
        assert_eq!(nesting_violations(html), Vec::<String>::new());
    }

    #[test]
    fn nesting_checker_reports_what_browsers_rewrite() {
        let cases = [
            ("<p><div>x</div></p>", "<div> inside <p>"),
            ("<p><span><ul></ul></span></p>", "<ul> inside <p>"),
            (
                "<form><div><form></form></div></form>",
                "<form> inside <form>",
            ),
            (
                "<a href=\"/\"><button>x</button></a>",
                "<button> inside <a>",
            ),
            (
                "<button><a href=\"/\">x</a></button>",
                "<a> inside <button>",
            ),
            (
                "<button><input name=\"q\"></button>",
                "<input> inside <button>",
            ),
            (
                "<table><tr><td>x</td></tr></table>",
                "<tr> outside <thead>/<tbody>/<tfoot>",
            ),
            (
                "<table><tbody><tr><div>x</div></tr></tbody></table>",
                "<div> directly inside <tr>",
            ),
            (
                "<table>texto<tbody></tbody></table>",
                "text \"texto\" directly inside <table>",
            ),
            ("<div><li>x</li></div>", "<li> outside <ul>/<ol>/<menu>"),
            ("<span><div>x</div></span>", "<div> inside <span>"),
            ("<label><div>x</div></label>", "<div> inside <label>"),
            ("<h2><h3>x</h3></h2>", "<h3> inside <h2>"),
            (
                "<select><span>x</span></select>",
                "<span> directly inside <select>",
            ),
            (
                "<div><span></div></span>",
                "</div> closes over unclosed <span>",
            ),
            ("<div></div></p>", "stray </p>"),
            ("<div><p>x</p>", "unclosed <div>"),
        ];
        for (html, expected) in cases {
            let violations = nesting_violations(html);
            assert!(
                violations.iter().any(|found| found.starts_with(expected)),
                "{html}: expected {expected:?}, got {violations:?}"
            );
        }
    }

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

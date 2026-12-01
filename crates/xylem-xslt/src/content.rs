//! Comparing two HTML pages by what a reader sees, not by their markup.
//!
//! When a stylesheet is rewritten to make HTML directly instead of going
//! through XSL-FO and an FO-to-HTML stylesheet, the new page is meant to say
//! the same things, but its markup is bound to differ: different elements,
//! classes instead of inline styles, fewer nested `div`s. A byte comparison
//! then reports everything. This one reduces each page to its readable
//! content first:
//!
//! - the text of the `body`, in document order, with entities decoded and
//!   runs of white space (non-breaking spaces included) made one space;
//! - split into lines wherever a block starts or ends (paragraphs,
//!   headings, list items, table cells, `div`s and the like, and `br`), so
//!   text that moves to another paragraph or cell still counts as a change,
//!   while nesting depth and the choice of block element do not;
//! - images as `[image name.png]`, by file name, so a lost figure shows.
//!
//! Left out: the `head` (title, styles, scripts), comments, attributes
//! other than an image's source, and inline markup (`span`, `b`, `a`): bold
//! text that becomes plain, or a link that loses its target, is not seen.
//! Numbers a browser draws for an `ol` are not text either, so a list whose
//! labels were text in the old page differs by those labels.
//!
//! The parser is forgiving: it reads HTML as browsers write it (unclosed
//! `p` and `li`, `<br>` without a slash, upper-case names) as well as XHTML.

/// One line of readable content.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    /// Element path where the line starts, such as `html/body/div/p`.
    pub path: String,
    /// The `id` of the nearest enclosing element that has one.
    pub near_id: Option<String>,
}

/// Elements whose start and end break a line.
const BLOCKS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "br",
    "caption",
    "center",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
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
    "hr",
    "html",
    "legend",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

/// Elements that never have content.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elements whose content is not shown.
const HIDDEN: &[&str] = &["head", "script", "style", "template", "noscript", "title"];

struct Open {
    name: String,
    id: Option<String>,
}

/// The readable content of an HTML (or XHTML) page, as lines.
pub fn lines(html: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut hidden = 0usize;
    let mut current = String::new();
    let mut at: Option<(String, Option<String>)> = None;
    let s = html;
    let b = s.as_bytes();
    let mut i = 0;
    // Pages without a `body` (a fragment) are read whole.
    let whole = !s.to_ascii_lowercase().contains("<body");

    let place = |stack: &[Open]| {
        let path = stack
            .iter()
            .map(|o| o.name.as_str())
            .collect::<Vec<_>>()
            .join("/");
        let id = stack.iter().rev().find_map(|o| o.id.clone());
        (path, id)
    };
    let flush =
        |current: &mut String, at: &mut Option<(String, Option<String>)>, out: &mut Vec<Line>| {
            let text = current.trim();
            if !text.is_empty() {
                let (path, near_id) = at.take().unwrap_or_default();
                out.push(Line {
                    text: text.to_string(),
                    path,
                    near_id,
                });
            }
            current.clear();
            *at = None;
        };

    while i < b.len() {
        if b[i] != b'<' {
            let end = s[i..].find('<').map_or(s.len(), |n| i + n);
            if hidden == 0 && (whole || stack.iter().any(|o| o.name == "body")) {
                let text = decode_entities(&s[i..end]);
                push_text(&mut current, &text);
                if at.is_none() && !current.trim().is_empty() {
                    at = Some(place(&stack));
                }
            }
            i = end;
            continue;
        }
        let rest = &s[i..];
        if rest.starts_with("<!--") {
            i += rest.find("-->").map_or(rest.len(), |n| n + 3);
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let end = rest.find("]]>").unwrap_or(rest.len());
            if hidden == 0 {
                push_text(&mut current, &rest[9..end.max(9)]);
                if at.is_none() && !current.trim().is_empty() {
                    at = Some(place(&stack));
                }
            }
            i += (end + 3).min(rest.len());
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            i += rest.find('>').map_or(rest.len(), |n| n + 1);
            continue;
        }
        let Some(close) = tag_end(rest) else {
            // A lone `<` in text.
            if hidden == 0 {
                push_text(&mut current, "<");
            }
            i += 1;
            continue;
        };
        let tag = &rest[..close + 1];
        i += close + 1;
        let end_tag = tag.starts_with("</");
        let name = local_name(tag);
        if name.is_empty() {
            continue;
        }
        if end_tag {
            if HIDDEN.contains(&name.as_str()) {
                hidden = hidden.saturating_sub(1);
            }
            if BLOCKS.contains(&name.as_str()) {
                flush(&mut current, &mut at, &mut out);
            }
            // Close up to the matching element; an end tag with no match
            // (stray markup) is ignored.
            if let Some(pos) = stack.iter().rposition(|o| o.name == name) {
                stack.truncate(pos);
            }
            continue;
        }
        let self_closing = tag.ends_with("/>") || VOID.contains(&name.as_str());
        // A new `p` or `li` closes an open one, as browsers read HTML.
        if matches!(name.as_str(), "p" | "li" | "dt" | "dd" | "tr" | "td" | "th") {
            implied_close(&mut stack, &name);
        }
        if BLOCKS.contains(&name.as_str()) {
            flush(&mut current, &mut at, &mut out);
        }
        if name == "img"
            && hidden == 0
            && let Some(src) = attribute(tag, "src")
        {
            let file = src
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&src)
                .trim_end_matches(['\'', '"', ')'])
                .to_string();
            push_text(&mut current, &format!(" [image {file}] "));
            if at.is_none() {
                at = Some(place(&stack));
            }
        }
        if self_closing {
            continue;
        }
        if HIDDEN.contains(&name.as_str()) {
            hidden += 1;
            if matches!(name.as_str(), "script" | "style") {
                // Raw text: skip to the end tag.
                let lower = s[i..].to_ascii_lowercase();
                let close = format!("</{name}");
                let skip = lower.find(&close).unwrap_or(lower.len());
                i += skip;
            }
        }
        stack.push(Open {
            name,
            id: attribute(tag, "id"),
        });
    }
    flush(&mut current, &mut at, &mut out);
    out
}

fn implied_close(stack: &mut Vec<Open>, name: &str) {
    let closes: &[&str] = match name {
        "p" => &["p"],
        "li" => &["li", "p"],
        "dt" | "dd" => &["dt", "dd", "p"],
        "tr" => &["tr", "td", "th", "p"],
        "td" | "th" => &["td", "th", "p"],
        _ => &[],
    };
    // Only the innermost element, and not past a list or table boundary.
    while let Some(top) = stack.last() {
        if closes.contains(&top.name.as_str()) {
            stack.pop();
        } else {
            break;
        }
    }
}

/// Appends text, making runs of white space one space.
fn push_text(current: &mut String, text: &str) {
    for c in text.chars() {
        let space = c.is_whitespace() || c == '\u{a0}';
        if space {
            if !current.ends_with(' ') && !current.is_empty() {
                current.push(' ');
            }
        } else {
            current.push(c);
        }
    }
}

/// Where a tag ends (index of its `>`), skipping `>` inside quoted values.
fn tag_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() < 2 || !(b[1].is_ascii_alphabetic() || b[1] == b'/') {
        return None;
    }
    let mut quote = 0u8;
    for (i, &c) in b.iter().enumerate().skip(1) {
        match c {
            b'"' | b'\'' if quote == 0 => quote = c,
            c if c == quote => quote = 0,
            b'>' if quote == 0 => return Some(i),
            b'<' if quote == 0 => return None,
            _ => {}
        }
    }
    None
}

/// The tag's element name, lower-case, without a namespace prefix.
fn local_name(tag: &str) -> String {
    let inner = tag.trim_start_matches('<').trim_start_matches('/');
    let end = inner
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(inner.len());
    let name = &inner[..end];
    let local = name.rsplit(':').next().unwrap_or(name);
    local.to_ascii_lowercase()
}

/// An attribute's value (entities decoded), matched case-insensitively.
fn attribute(tag: &str, wanted: &str) -> Option<String> {
    let b = tag.as_bytes();
    let mut i = tag.find(|c: char| c.is_whitespace())?;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'>' {
            i += 1;
        }
        let name = &tag[start..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = None;
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let vs = i + 1;
                let ve = tag[vs..].find(q as char).map_or(tag.len(), |n| vs + n);
                value = Some(&tag[vs..ve]);
                i = ve + 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                    i += 1;
                }
                value = Some(&tag[vs..i]);
            }
        }
        if name.is_empty() {
            i += 1;
            continue;
        }
        let local = name.rsplit(':').next().unwrap_or(name);
        if local.eq_ignore_ascii_case(wanted) && !name.eq_ignore_ascii_case("xmlns") {
            return value.map(decode_entities);
        }
    }
    None
}

/// Decodes character references and the common named entities. Unknown
/// names are left as they are.
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';').filter(|&n| n <= 10);
        let decoded = semi.and_then(|n| {
            let name = &after[..n];
            let c = if let Some(num) = name.strip_prefix("#x").or(name.strip_prefix("#X")) {
                u32::from_str_radix(num, 16).ok().and_then(char::from_u32)
            } else if let Some(num) = name.strip_prefix('#') {
                num.parse::<u32>().ok().and_then(char::from_u32)
            } else {
                named(name)
            };
            c.map(|c| (c, n))
        });
        match decoded {
            Some((c, n)) => {
                out.push(c);
                rest = &after[n + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn named(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "shy" => '\u{ad}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        "middot" => '·',
        "times" => '×',
        "deg" => '°',
        "plusmn" => '±',
        "micro" => 'µ',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "sect" => '§',
        "para" => '¶',
        "frac12" => '½',
        "frac14" => '¼',
        "frac34" => '¾',
        "sup2" => '²',
        "sup3" => '³',
        "le" => '≤',
        "ge" => '≥',
        "ne" => '≠',
        "rarr" => '→',
        "larr" => '←',
        "euro" => '€',
        "pound" => '£',
        _ => return None,
    })
}

/// The content lines joined into one text, one line per content line: the
/// form differences are reported against.
pub fn text(lines: &[Line]) -> String {
    let mut s = String::new();
    for l in lines {
        s.push_str(&l.text);
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(html: &str) -> Vec<String> {
        lines(html).into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn nesting_and_block_choice_do_not_matter() {
        let old = r#"<html><head><title>T</title><style>p{}</style></head><body>
            <div style="font-size:14pt"><div>Safety</div></div>
            <div style="margin:4pt">Never   stand <span style="font-weight:bold">under</span>&#160;a load.</div>
            </body></html>"#;
        let new = r#"<!DOCTYPE html><html><body><section id="s"><h2>Safety</h2>
            <p>Never stand <b>under</b> a load.</p></section></body></html>"#;
        assert_eq!(texts(old), texts(new));
        assert_eq!(texts(new), ["Safety", "Never stand under a load."]);
    }

    #[test]
    fn text_moved_to_another_block_is_a_change() {
        let a = "<body><p>One two</p></body>";
        let b = "<body><p>One</p><p>two</p></body>";
        assert_ne!(texts(a), texts(b));
    }

    #[test]
    fn html_as_browsers_read_it() {
        let html =
            "<BODY><P>First<P>Second<br>third<UL><LI>a<LI>b</UL><img src='fig/pump.png'></BODY>";
        assert_eq!(
            texts(html),
            ["First", "Second", "third", "a", "b", "[image pump.png]"]
        );
    }

    #[test]
    fn entities_and_cells() {
        let html = "<body><table><tr><td>A &amp; B</td><td>10&nbsp;&deg;C &#x2192; &unknown;</td></tr></table></body>";
        assert_eq!(texts(html), ["A & B", "10 °C → &unknown;"]);
    }

    #[test]
    fn lines_know_where_they_are() {
        let l = lines(r#"<html><body><div id="c1"><p>Text</p></div></body></html>"#);
        assert_eq!(l[0].path, "html/body/div/p");
        assert_eq!(l[0].near_id.as_deref(), Some("c1"));
    }

    #[test]
    fn xhtml_with_prefixes_and_a_fragment() {
        let x = r#"<h:html xmlns:h="http://www.w3.org/1999/xhtml"><h:body><h:p>Hi</h:p></h:body></h:html>"#;
        assert_eq!(texts(x), ["Hi"]);
        assert_eq!(texts("<p>Just a <i>fragment</i></p>"), ["Just a fragment"]);
    }
}

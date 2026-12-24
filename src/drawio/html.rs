//! Plain text and overall style of an HTML label.
//!
//! draw.io keeps rich labels as HTML. LinkCraft labels have one style, so a
//! style is only taken over when it covers all of the visible text.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlLabel {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<u32>,
    pub size: Option<f32>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    color: Option<u32>,
    size: Option<f32>,
}

const BLOCKS: &[&str] = &[
    "div",
    "p",
    "li",
    "ul",
    "ol",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "tr",
    "table",
    "pre",
    "blockquote",
    "section",
];

pub fn parse(src: &str) -> HtmlLabel {
    let mut out = String::new();
    let mut stack: Vec<(String, Style)> = Vec::new();
    // Styles seen on visible characters; more than one means a mixed label.
    let mut seen: Vec<Style> = Vec::new();
    let mut rest = src;
    let mut pre = 0usize;
    // A block boundary only becomes a line break once more text follows.
    let mut pending = false;
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            if let Some(end) = rest.find('>') {
                let tag = &rest[1..end];
                if tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
                    rest = &rest[end + 1..];
                    let closing = tag.starts_with('/');
                    let name: String = tag
                        .trim_start_matches('/')
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric())
                        .collect::<String>()
                        .to_ascii_lowercase();
                    let block = BLOCKS.contains(&name.as_str());
                    match name.as_str() {
                        "br" => {
                            if pending && !out.is_empty() {
                                out.push('\n');
                            }
                            pending = false;
                            out.push('\n');
                            continue;
                        }
                        "hr" => pending = true,
                        "td" | "th" if closing => out.push(' '),
                        _ => {}
                    }
                    if name == "pre" {
                        pre = if closing {
                            pre.saturating_sub(1)
                        } else {
                            pre + 1
                        };
                    }
                    if block && !out.is_empty() && !out.ends_with('\n') {
                        pending = true;
                    }
                    if closing {
                        if let Some(i) = stack.iter().rposition(|(n, _)| *n == name) {
                            stack.truncate(i);
                        }
                    } else if !tag.ends_with('/') && name != "hr" && stack.len() < 256 {
                        let base = stack.last().map(|s| s.1).unwrap_or_default();
                        stack.push((name.clone(), styled(&name, tag, base)));
                        if name == "li" {
                            if pending {
                                out.push('\n');
                                pending = false;
                            }
                            out.push_str("• ");
                        }
                    }
                    continue;
                }
            }
        }
        let (ch, len) = entity(rest).unwrap_or((c, c.len_utf8()));
        let literal = len == c.len_utf8();
        rest = &rest[len..];
        // HTML folds white space, except where it was written as an entity.
        if literal && ch.is_whitespace() && ch != '\u{a0}' && pre == 0 {
            if !pending && !out.is_empty() && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
            continue;
        }
        if pending {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
            pending = false;
        }
        out.push(if ch == '\u{a0}' { ' ' } else { ch });
        if !ch.is_whitespace() {
            let s = stack.last().map(|s| s.1).unwrap_or_default();
            if seen.len() < 8 && !seen.contains(&s) {
                seen.push(s);
            }
        }
    }
    let first = seen.first().copied().unwrap_or_default();
    HtmlLabel {
        text: out.trim_end().to_string(),
        bold: !seen.is_empty() && seen.iter().all(|s| s.bold),
        italic: !seen.is_empty() && seen.iter().all(|s| s.italic),
        color: first
            .color
            .filter(|_| seen.iter().all(|s| s.color == first.color)),
        size: first
            .size
            .filter(|_| seen.iter().all(|s| s.size == first.size)),
    }
}

fn styled(name: &str, tag: &str, base: Style) -> Style {
    let mut s = base;
    match name {
        "b" | "strong" => s.bold = true,
        "i" | "em" => s.italic = true,
        "h1" | "h2" | "h3" | "h4" => {
            s.bold = true;
            s.size = Some(match name {
                "h1" => 24.,
                "h2" => 18.,
                "h3" => 14.,
                _ => 12.,
            });
        }
        "font" => {
            if let Some(c) = attribute(tag, "color").and_then(color) {
                s.color = Some(c);
            }
        }
        _ => {}
    }
    for rule in attribute(tag, "style").unwrap_or("").split(';') {
        let Some((k, v)) = rule.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "font-weight" => {
                s.bold = v.starts_with("bold") || v.parse::<f32>().is_ok_and(|w| w >= 600.)
            }
            "font-style" => s.italic = v == "italic",
            "color" => s.color = color(v).or(s.color),
            "font-size" => {
                let px = v
                    .strip_suffix("px")
                    .and_then(|n| n.trim().parse::<f32>().ok())
                    .or_else(|| Some(v.strip_suffix("pt")?.trim().parse::<f32>().ok()? * 4. / 3.));
                s.size = px.filter(|n| (1. ..=400.).contains(n)).or(s.size);
            }
            _ => {}
        }
    }
    s
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    loop {
        let at = from + lower.get(from..)?.find(name)?;
        from = at + name.len();
        let before_ok = lower[..at].ends_with(|c: char| c.is_whitespace() || c == '"');
        let after = tag[from..].trim_start();
        let (true, Some(v)) = (before_ok, after.strip_prefix('=')) else {
            continue;
        };
        let v = v.trim_start();
        let quote = v.chars().next()?;
        return if quote == '"' || quote == '\'' {
            v[1..].split(quote).next()
        } else {
            v.split_whitespace().next()
        };
    }
}

/// `#abc`, `#aabbcc`, `rgb(1, 2, 3)`, the light half of `light-dark(...)`, and
/// the few colour names draw.io files use.
pub fn color(v: &str) -> Option<u32> {
    let v = v.trim();
    if let Some(inner) = v
        .strip_prefix("light-dark(")
        .and_then(|r| r.strip_suffix(')'))
    {
        // The first comma outside parentheses ends the light colour.
        let mut depth = 0;
        let end = inner.find(|c| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            c == ',' && depth == 0
        });
        return color(&inner[..end.unwrap_or(inner.len())]);
    }
    if let Some(rgb) = v
        .strip_prefix("rgba(")
        .or_else(|| v.strip_prefix("rgb("))
        .and_then(|r| r.strip_suffix(')'))
    {
        let mut it = rgb.split([',', ' ']).filter(|p| !p.is_empty());
        let mut next = || {
            let n = it.next()?.trim().parse::<f32>().ok()?;
            Some(n.clamp(0., 255.) as u32)
        };
        return Some(next()? << 16 | next()? << 8 | next()?);
    }
    let hex = v.strip_prefix('#').unwrap_or(v);
    if hex.is_ascii() && v.len() != hex.len() && hex.len() == 3 {
        let n = u32::from_str_radix(hex, 16).ok()?;
        return Some((n >> 8 & 15) * 0x110000 + (n >> 4 & 15) * 0x1100 + (n & 15) * 0x11);
    }
    if hex.len() == 6 {
        if let Ok(n) = u32::from_str_radix(hex, 16) {
            return Some(n);
        }
    }
    Some(match v.to_ascii_lowercase().as_str() {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "gray" | "grey" => 0x808080,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "purple" => 0x800080,
        _ => return None,
    })
}

/// The character an entity at the start of `s` stands for, and its length.
fn entity(s: &str) -> Option<(char, usize)> {
    let body = s.strip_prefix('&')?;
    let end = body.bytes().take(12).position(|b| b == b';')?;
    let name = &body[..end];
    let c = if let Some(n) = name.strip_prefix('#') {
        let code = match n.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => n.parse().ok()?,
        };
        char::from_u32(code).filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))?
    } else {
        match name {
            "nbsp" => '\u{a0}',
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "ndash" => '–',
            "mdash" => '—',
            "bull" => '•',
            "middot" => '·',
            "hellip" => '…',
            "rarr" => '→',
            "larr" => '←',
            "times" => '×',
            "deg" => '°',
            "copy" => '©',
            "reg" => '®',
            "trade" => '™',
            "euro" => '€',
            "laquo" => '«',
            "raquo" => '»',
            "lsquo" => '‘',
            "rsquo" => '’',
            "ldquo" => '“',
            "rdquo" => '”',
            _ => return None,
        }
    };
    Some((c, end + 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_breaks_lists_and_entities_become_lines() {
        for (html, want) in [
            ("Hi<br>there", "Hi\nthere"),
            ("a<div>b</div><div>c</div>", "a\nb\nc"),
            ("<div>a</div><div><br></div><div>b</div>", "a\n\nb"),
            ("<p>one</p>\n  <p>two</p>", "one\ntwo"),
            ("<ul><li>x</li><li>y</li></ul>", "• x\n• y"),
            ("a &amp; b&nbsp;&#8364; &lt;i&gt;", "a & b € <i>"),
            ("1 < 2 and 3 > 2", "1 < 2 and 3 > 2"),
            ("fold\n   this", "fold this"),
            ("<h1>Title</h1>text", "Title\ntext"),
        ] {
            assert_eq!(parse(html).text, want, "{html}");
        }
    }

    #[test]
    fn a_style_counts_only_when_it_covers_everything() {
        let all = parse(r##"<font color="#ff0000" style="font-size: 18px"><b>Big</b></font>"##);
        assert_eq!(
            (all.bold, all.color, all.size),
            (true, Some(0xff0000), Some(18.))
        );
        let part = parse("<b>Name</b> and more");
        assert!(!part.bold && part.color.is_none());
        let span = parse(r#"<span style="color: rgb(1, 2, 3); font-weight: 700">x</span>"#);
        assert_eq!((span.bold, span.color), (true, Some(0x010203)));
    }

    #[test]
    fn colour_forms() {
        assert_eq!(color("#abc"), Some(0xaabbcc));
        assert_eq!(color("light-dark(rgb(1, 2, 3), #fff)"), Some(0x010203));
        assert_eq!(color("White"), Some(0xffffff));
        assert_eq!(color("none"), None);
        assert_eq!(color("é#ab"), None);
    }
}

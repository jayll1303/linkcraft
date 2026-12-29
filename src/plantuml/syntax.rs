//! What every PlantUML diagram shares: lines, comments, commands that only change
//! the look, names, texts, colours and the marks behind a shape.

use crate::text_import::{color, Notes};

/// Containers or blocks inside each other. Deeper text is refused.
pub(super) const MAX_DEPTH: usize = 64;

/// Why a text cannot be read as one type of diagram.
#[derive(Debug)]
pub(super) struct Fail {
    pub line: usize,
    pub what: String,
    /// The line belongs to this type of diagram, so no other type has to be tried.
    pub known: bool,
}
pub(super) type Res<T> = Result<T, Fail>;

/// The line is understood and is not supported, or wrong.
pub(super) fn refuse<T>(line: usize, what: impl Into<String>) -> Res<T> {
    let what = what.into();
    Err(Fail {
        line,
        what,
        known: true,
    })
}
/// The line may belong to another type of diagram.
pub(super) fn unknown<T>(line: usize, text: &str) -> Res<T> {
    Err(Fail {
        line,
        what: other_diagram(text),
        known: false,
    })
}

fn other_diagram(text: &str) -> String {
    let word = first_word(text).0.to_ascii_lowercase();
    let kind = match word.as_str() {
        _ if text.contains("[*]") => "state",
        "state" => "state",
        "start" | "stop" | "if" | "while" | "repeat" | "fork" | "split" | "switch" | "kill"
        | "detach" => "activity",
        _ if text.starts_with(':') && text.ends_with(';') || text.contains("(*)") => "activity",
        "robust" | "concise" | "clock" | "binary" | "analog" => "timing",
        _ => return format!("LinkCraft does not know `{}`", short(text)),
    };
    format!("{kind} diagrams are not supported (`{}`)", short(text))
}

/// The start of a text, to show in a message.
pub(super) fn short(text: &str) -> String {
    match text.char_indices().nth(40) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_string(),
    }
}

/// Letters, digits and `_` at the start, and the rest without leading spaces.
pub(super) fn first_word(text: &str) -> (&str, &str) {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    let (word, rest) = text.split_at(end.unwrap_or(text.len()));
    (word, rest.trim_start())
}
/// What follows `word`, when the text starts with it.
pub(super) fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let (first, rest) = first_word(text);
    first.eq_ignore_ascii_case(word).then_some(rest)
}

#[derive(Clone)]
pub(super) struct Source {
    lines: Vec<(usize, String)>,
    at: usize,
    pub title: String,
    pub notes: Notes,
}

impl Source {
    /// The lines of the diagram, without comments and the preprocessor.
    pub fn new(text: &str) -> Res<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let is_start = |l: &str| l.trim_start().starts_with("@start");
        let mut out = Self {
            lines: vec![],
            at: 0,
            title: String::new(),
            notes: Notes::default(),
        };
        // 0 before the diagram, 1 inside of it, 2 after it.
        let mut place = if text.lines().any(is_start) { 0 } else { 1 };
        let mut comment = false;
        let mut open = false;
        for (i, line) in text.lines().enumerate() {
            let (line, i) = (line.trim(), i + 1);
            if is_start(line) && !comment {
                let word = first_word(&line[1..]).0;
                if word != "startuml" {
                    return refuse(i, format!("`@{word}` diagrams are not supported"));
                }
                if place > 0 {
                    return refuse(i, "a file with more than one diagram is not supported");
                }
                place = 1;
                continue;
            }
            if line.starts_with("@enduml") && !comment {
                place = 2;
            }
            if place != 1 {
                continue;
            }
            let line = uncomment(line, &mut comment);
            let line = line.trim();
            if line.is_empty() || line.starts_with('\'') {
                open = false;
                continue;
            }
            if let Some(command) = line.strip_prefix('!') {
                let word = first_word(command).0;
                match word {
                    "theme" | "pragma" | "option" => {
                        out.notes.add(i, format!("`!{word}` is left out"))
                    }
                    _ => {
                        let what = format!("the preprocessor (`{}`) is not supported", short(line));
                        return refuse(i, what);
                    }
                }
                continue;
            }
            // `\` joins the next line to this one.
            let (line, more) = match line.strip_suffix('\\') {
                Some(l) if !l.ends_with('\\') => (l, true),
                _ => (line, false),
            };
            match out.lines.last_mut().filter(|_| open) {
                Some(last) => last.1 += line,
                None => out.lines.push((i, line.to_string())),
            }
            open = more;
        }
        if comment {
            let last = text.lines().count();
            return refuse(last, "a comment `/'` has no `'/`");
        }
        Ok(out)
    }

    /// The next line that is not about the look of the page. `own` lines belong to the
    /// diagram even when they start like a command, such as `Title --> A`.
    pub fn next(&mut self, own: impl Fn(&str) -> bool) -> Res<Option<(usize, String)>> {
        while let Some((line, text)) = self.raw() {
            if own(&text) || !self.common(line, &text)? {
                return Ok(Some((line, text)));
            }
        }
        Ok(None)
    }
    fn raw(&mut self) -> Option<(usize, String)> {
        let next = self.lines.get_mut(self.at)?;
        self.at += 1;
        Some((next.0, std::mem::take(&mut next.1)))
    }

    /// Lines up to the one that is `end`, ignoring case and spaces.
    pub fn block(&mut self, line: usize, ends: &[&str]) -> Res<Vec<String>> {
        let lines = self.numbered_block(line, ends)?;
        Ok(lines.into_iter().map(|(_, text)| text).collect())
    }
    pub fn numbered_block(&mut self, line: usize, ends: &[&str]) -> Res<Vec<(usize, String)>> {
        let mut out = vec![];
        while let Some((at, text)) = self.raw() {
            if text.len() < 40 {
                let word: String = text.to_ascii_lowercase().split_whitespace().collect();
                if ends.contains(&word.as_str()) {
                    return Ok(out);
                }
            }
            out.push((at, text));
        }
        refuse(line, format!("the end (`{}`) is missing", ends[0]))
    }
    /// Lines up to one that ends with `close`, which is taken off.
    pub fn text_until(&mut self, line: usize, close: char) -> Res<String> {
        let mut out: Vec<String> = vec![];
        while let Some((_, text)) = self.raw() {
            if let Some(last) = text.strip_suffix(close) {
                out.push(last.to_string());
                return Ok(out.join("\n").trim().to_string());
            }
            out.push(text);
        }
        refuse(line, format!("the closing `{close}` is missing"))
    }
    /// Skip a `{ }` block that starts at the end of the last line.
    fn braces(&mut self, line: usize) -> Res<()> {
        let mut depth = 1usize;
        while let Some((_, text)) = self.raw() {
            if text.ends_with('{') {
                depth += 1;
            } else if text.starts_with('}') {
                depth -= 1;
            }
            if depth == 0 {
                return Ok(());
            }
        }
        refuse(line, "this `{` has no `}`")
    }

    /// Take a line that means the same in every diagram.
    fn common(&mut self, line: usize, text: &str) -> Res<bool> {
        if text.to_ascii_lowercase().starts_with("<style") {
            self.block(line, &["</style>"])?;
            self.notes.add(line, "`<style>` is left out");
            return Ok(true);
        }
        let (mut first, mut rest) = first_word(text);
        if ["left", "right", "center"].contains(&first) {
            let (word, more) = first_word(rest);
            if ["header", "footer", "legend"].contains(&word) {
                (first, rest) = (word, more);
            }
        }
        let word = first.to_ascii_lowercase();
        match word.as_str() {
            "title" => {
                let text = match rest {
                    "" => self.block(line, &["endtitle"])?.join(" "),
                    _ => rest.to_string(),
                };
                self.title = plain(&text).replace('\n', " ");
                return Ok(true);
            }
            "skinparam" | "sprite" => {
                if rest.ends_with('{') {
                    self.braces(line)?;
                }
            }
            "legend" => {
                self.block(line, &["endlegend"])?;
            }
            "header" | "footer" if rest.is_empty() => {
                self.block(line, &[&format!("end{word}")])?;
            }
            "header" | "footer" | "caption" | "mainframe" | "scale" | "skin" | "hide" | "show" => {}
            "remove" | "restore" => {
                return refuse(line, format!("`{word}` is not supported"));
            }
            _ => return Ok(false),
        }
        self.notes.add(line, format!("`{word}` is left out"));
        Ok(true)
    }
}

/// Take `/' ... '/` out of a line. `inside` says whether one is open.
fn uncomment(line: &str, inside: &mut bool) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        if *inside {
            let Some(end) = rest.find("'/") else {
                return out;
            };
            *inside = false;
            rest = &rest[end + 2..];
        }
        let Some(start) = rest.find("/'") else { break };
        // In the middle of a line only a whole comment counts.
        let whole = rest[start + 2..].contains("'/");
        if !whole && !(out.trim().is_empty() && rest[..start].trim().is_empty()) {
            break;
        }
        out += &rest[..start];
        rest = &rest[start + 2..];
        *inside = true;
    }
    out + rest
}

/// A text without its markup, with real line ends.
pub(super) fn plain(text: &str) -> String {
    const TAGS: [&str; 13] = [
        "b", "i", "u", "s", "w", "color", "size", "font", "back", "plain", "sub", "sup", "img",
    ];
    // Marks for bold come in pairs.
    let marks = text.matches("**").count() / 2 * 2;
    let mut seen = 0;
    let mut links = text.contains("[[");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let mut taken = c.len_utf8();
        let next = rest[taken..].chars().next();
        match c {
            '\\' if matches!(next, Some('n' | 'l' | 'r')) => {
                out.push('\n');
                taken += 1;
            }
            '\\' if next == Some('t') => {
                out.push(' ');
                taken += 1;
            }
            '*' if next == Some('*') && seen < marks => {
                seen += 1;
                taken += 1;
            }
            '[' if links && next == Some('[') => match rest.find("]]") {
                Some(end) => {
                    let link = rest[2..end].trim();
                    out += link.split_once(char::is_whitespace).map_or(link, |l| l.1);
                    taken = end + 2;
                }
                None => {
                    links = false;
                    out.push(c);
                }
            },
            '<' => {
                let end = rest.char_indices().take(80).find(|(_, c)| *c == '>');
                let tag = end.map_or("", |(end, _)| &rest[1..end]);
                let name = tag.trim_start_matches('/');
                let name = name.split([':', '=', ' ', '/']).next().unwrap_or("");
                let name = name.to_ascii_lowercase();
                let code = name.strip_prefix("u+");
                let code = code.and_then(|hex| char::from_u32(u32::from_str_radix(hex, 16).ok()?));
                if let Some(code) = code.filter(|c| !c.is_control()) {
                    out.push(code);
                } else if name == "br" {
                    out.push('\n');
                } else if !TAGS.contains(&name.as_str()) && !name.starts_with(['&', '$']) {
                    out.push(c);
                    rest = &rest[1..];
                    continue;
                }
                taken = tag.len() + 2;
            }
            '\n' => out.push(c),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
        rest = &rest[taken..];
    }
    out.trim().to_string()
}

/// A text between two quotes, and what follows it.
pub(super) fn quoted(text: &str) -> Option<(&str, &str)> {
    let (inside, rest) = text.strip_prefix('"')?.split_once('"')?;
    Some((inside, rest.trim_start()))
}
/// A name as it is written in a connection: `A`, `shop.A` or `"Long name"`.
pub(super) fn name(text: &str) -> Option<(&str, &str)> {
    if let Some((name, rest)) = quoted(text) {
        return (!name.trim().is_empty()).then_some((name, rest));
    }
    let end = text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '@' | '$')));
    let mut end = end.unwrap_or(text.len());
    // `A..B` is a dashed line, `A.B` a name.
    if let Some(dots) = text[..end].find("..") {
        end = dots;
    }
    let found = text[..end].trim_end_matches('.');
    (!found.is_empty()).then(|| (found, text[found.len()..].trim_start()))
}

/// Marks behind a shape: `<<stereotype>>`, `$tag`, `[[link]]`, `#colour`.
#[derive(Debug, Default)]
pub(super) struct Marks {
    pub stereotypes: Vec<String>,
    pub fill: Option<u32>,
    pub stroke: Option<u32>,
    pub ink: Option<u32>,
    pub dashed: bool,
}

/// `red`, `FF0000` or the first colour of `red/blue`.
pub(super) fn paint(text: &str, line: usize, notes: &mut Notes) -> Option<u32> {
    let mut parts = text.split(['/', '|', '\\', '-']);
    let first = parts.next().unwrap_or("");
    if parts.next().is_some() {
        notes.add(line, "the second colour of a gradient is left out");
    }
    let found = color(first).or_else(|| color(&format!("#{first}")));
    if found.is_none() {
        let what = format!("the colour `{}` is not known", short(first));
        notes.add(line, what);
    }
    found
}

impl Marks {
    /// Read the marks at the start of `text`. The rest comes back.
    pub fn take<'a>(&mut self, text: &'a str, line: usize, notes: &mut Notes) -> &'a str {
        let mut rest = text.trim_start();
        loop {
            let before = rest;
            if let Some(end) = rest.starts_with("<<").then(|| rest.find(">>")).flatten() {
                let mut name = rest[2..end].trim();
                // `(S,#FF7700) Service` has a letter for the circle in front.
                if let Some((_, after)) = name.strip_prefix('(').and_then(|n| n.split_once(')')) {
                    name = after.trim();
                }
                if !name.is_empty() {
                    self.stereotypes.push(plain(name).replace('\n', " "));
                }
                rest = &rest[end + 2..];
            } else if let Some(end) = rest.starts_with("[[").then(|| rest.find("]]")).flatten() {
                notes.add(line, "a link is left out");
                rest = &rest[end + 2..];
            } else if let Some(tag) = rest.strip_prefix('$') {
                notes.add(line, "a tag is left out");
                rest = first_word(tag).1;
            } else if let Some(border) = rest.strip_prefix("##") {
                rest = border;
                if let Some((style, after)) =
                    border.strip_prefix('[').and_then(|b| b.split_once(']'))
                {
                    self.dashed = matches!(style, "dashed" | "dotted");
                    rest = after;
                }
                let (word, after) = first_word(rest);
                if !word.is_empty() {
                    self.stroke = paint(word, line, notes).or(self.stroke);
                }
                rest = after;
            } else if let Some(fill) = rest.strip_prefix('#') {
                rest = self.colors(fill, line, notes);
            }
            rest = rest.trim_start();
            if rest.len() == before.len() {
                return rest;
            }
        }
    }

    /// `red`, `red/blue`, or `back:red;line:blue;line.dashed;text:green`.
    fn colors<'a>(&mut self, text: &'a str, line: usize, notes: &mut Notes) -> &'a str {
        let (word, _) = first_word(text);
        let next = &text[word.len()..];
        let keys = ["back", "line", "text", "header", "shadow", "shadowing"];
        let long = keys.contains(&word) && next.starts_with([':', '.', ';'])
            || next.starts_with(';') && !word.is_empty();
        let end = match long {
            true => text.find(|c: char| c.is_whitespace() || c == '{'),
            false => text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '/' | '|' | '\\'))),
        };
        let (all, rest) = text.split_at(end.unwrap_or(text.len()));
        for part in all.split(';').filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once(':').unwrap_or(("back", part));
            let slot = match key {
                "back" if matches!(value, "line.dashed" | "line.dotted") => {
                    self.dashed = true;
                    continue;
                }
                "back" if !value.contains('.') => &mut self.fill,
                "line" => &mut self.stroke,
                "text" => &mut self.ink,
                _ => {
                    notes.add(
                        line,
                        format!("the colour setting `{}` is left out", short(part)),
                    );
                    continue;
                }
            };
            let value = value.trim_start_matches('#');
            if let Some(found) = paint(value, line, notes) {
                *slot = Some(found);
            }
        }
        rest
    }
}

/// `[#red,dashed,thickness=2]` in an arrow.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct LineStyle {
    pub color: Option<u32>,
    pub dashed: bool,
    pub width: Option<f32>,
    pub hidden: bool,
}

impl LineStyle {
    /// Read the style at the start of `text`, if there is one. In `A <-[Web]` the
    /// brackets are a component.
    pub fn take<'a>(&mut self, text: &'a str, line: usize, notes: &mut Notes) -> &'a str {
        let found = text.strip_prefix('[').and_then(|t| t.split_once(']'));
        let Some((all, rest)) = found else {
            return text;
        };
        let parts = || all.split([',', ';']).map(str::trim);
        let thickness = |part: &str| part.strip_prefix("thickness=")?.parse::<u32>().ok();
        let is_style = |part: &str| {
            let words = [
                "dashed", "dotted", "bold", "hidden", "plain", "norank", "single", "node", "nonode",
            ];
            words.contains(&part) || part.starts_with('#') || thickness(part).is_some()
        };
        if !parts().all(is_style) {
            return text;
        }
        for part in parts() {
            match part {
                "dashed" | "dotted" => self.dashed = true,
                "bold" => self.width = Some(3.),
                "hidden" => self.hidden = true,
                _ => {
                    if let Some(name) = part.strip_prefix('#') {
                        self.color = paint(name, line, notes).or(self.color);
                    } else if let Some(n) = thickness(part) {
                        self.width = Some(n.clamp(1, 15) as f32);
                    }
                }
            }
        }
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_taken_off() {
        for (text, want) in [
            (r"one\ntwo<br>three", "one\ntwo\nthree"),
            ("**bold** and 2 ** 3", "bold and 2 ** 3"),
            ("<b>x</b> <color:red>y</color> <size:18>z", "x y z"),
            ("List<String> a < b", "List<String> a < b"),
            ("<&key> <U+0041> <u+0000>", "A <u+0000>"),
            ("see [[http://x.y the docs]] [[z]] [[", "see the docs z [["),
            ("http://x.y/z", "http://x.y/z"),
        ] {
            assert_eq!(plain(text), want);
        }
    }

    #[test]
    fn marks_come_in_any_order() {
        let mut notes = Notes::default();
        let mut m = Marks::default();
        let rest = m.take(
            "<<(S,red) Hot>> $t #back:F00;line:blue ##[dashed]green {",
            1,
            &mut notes,
        );
        assert_eq!(rest, "{");
        assert_eq!(m.stereotypes, ["Hot"]);
        assert_eq!((m.fill, m.stroke), (Some(0xff0000), Some(0x008000)));
        assert!(m.dashed);
        assert_eq!(Marks::default().take("#red: text", 1, &mut notes), ": text");
        assert_eq!(notes.finish(), ["Line 1: a tag is left out."]);
    }

    #[test]
    fn comments_are_taken_out() {
        let text = "@startuml\nA /' x '/ B\n/' one\ntwo '/ C\n' D\nit/'s E\nF\\\nG\n@enduml\nH";
        let mut s = Source::new(text).unwrap_or_else(|e| panic!("{}", e.what));
        let mut lines = vec![];
        while let Some(l) = s.raw() {
            lines.push(l);
        }
        let want = [(2, "A  B"), (4, "C"), (6, "it/'s E"), (7, "FG")];
        assert_eq!(lines, want.map(|(n, l)| (n, l.to_string())));
    }
}

//! Lexer for flowchart statements. Everything it returns is a slice of the input,
//! so callers can turn it into source ranges.

use super::decode_label;
use crate::model::Kind;

/// `KEY`, `KEY[Label]` or `KEY[Label]:::css`.
#[derive(Clone, Debug)]
pub(super) struct NodeExpr<'a> {
    pub expr: &'a str,
    pub key: &'a str,
    /// The identifier; differs from `key` only for a bare `[Label]`.
    pub name: String,
    pub kind: Option<Kind>,
    pub shape: Option<&'a str>,
    pub label: Option<&'a str>,
}

impl NodeExpr<'_> {
    pub fn text(&self) -> Option<String> {
        self.label.map(decode_label)
    }
}

#[derive(Clone, Debug)]
pub(super) struct EdgeExpr<'a> {
    /// Operator and label.
    pub token: &'a str,
    pub op: &'a str,
    pub label: Option<&'a str>,
    pub dashed: bool,
    pub start_arrow: bool,
    pub end_arrow: bool,
    /// `~~~` affects layout only.
    pub invisible: bool,
}

pub(super) struct Chain<'a> {
    pub groups: Vec<Vec<NodeExpr<'a>>>,
    /// `hops[i]` joins `groups[i]` and `groups[i + 1]`.
    pub hops: Vec<EdgeExpr<'a>>,
}

/// Bracket pairs, longest first.
const SHAPES: &[(&str, &str, Kind)] = &[
    ("(((", ")))", Kind::Ellipse),
    ("([", "])", Kind::Terminal),
    ("[(", ")]", Kind::Store),
    ("((", "))", Kind::Ellipse),
    ("[[", "]]", Kind::Step),
    ("{{", "}}", Kind::Hexagon),
    ("[/", "/]", Kind::Data),
    ("[\\", "\\]", Kind::Data),
    ("[/", "\\]", Kind::Data),
    ("[\\", "/]", Kind::Data),
    ("{", "}", Kind::Decision),
    ("(", ")", Kind::Round),
    ("[", "]", Kind::Process),
    (">", "]", Kind::Process),
];

/// Tracks quotes and brackets so that operators inside labels are text.
#[derive(Default)]
struct Depth {
    quoted: bool,
    open: [i32; 3],
}

impl Depth {
    /// Feed one character; `true` when it is outside every label.
    fn outside(&mut self, c: char) -> bool {
        if c == '"' {
            self.quoted = !self.quoted;
            return false;
        }
        if self.quoted {
            return false;
        }
        for (slot, (open, close)) in self
            .open
            .iter_mut()
            .zip([('[', ']'), ('(', ')'), ('{', '}')])
        {
            if c == open {
                *slot += 1;
            } else if c == close {
                *slot = (*slot - 1).max(0);
            }
        }
        self.open == [0; 3]
    }
}

/// Split a line at `;` outside labels. Free-text directives stay whole.
pub(super) fn statements(line: &str) -> Vec<&str> {
    let lower = line.trim_start().to_ascii_lowercase();
    if ["click ", "acctitle", "accdescr"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return vec![line.trim().trim_end_matches(';').trim()];
    }
    let mut out = Vec::new();
    let (mut depth, mut piped, mut from) = (Depth::default(), false, 0);
    for (i, c) in line.char_indices() {
        if !depth.outside(c) {
            continue;
        }
        match c {
            '|' => piped = !piped,
            ';' if !piped => {
                out.push(line[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(line[from..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// Split `A[Start] -->|Yes| B & C -.-> D` into groups and hops. `None` when the
/// statement has no edge.
pub(super) fn chain(stmt: &str) -> Option<Chain<'_>> {
    let mut groups: Vec<Vec<NodeExpr>> = Vec::new();
    let mut hops: Vec<EdgeExpr> = Vec::new();
    let mut rest = stmt;
    let closers = Closers::of(stmt);
    while let Some((left, edge, right)) = next_edge(rest, &closers) {
        let group = node_group(left);
        if !group.is_empty() {
            groups.push(group);
        }
        if !groups.is_empty() {
            hops.truncate(groups.len() - 1);
            hops.push(edge);
        }
        rest = right;
    }
    if hops.is_empty() {
        return None;
    }
    let tail = node_group(rest);
    if tail.is_empty() {
        hops.pop();
    } else {
        groups.push(tail);
    }
    (groups.len() >= 2).then_some(Chain { groups, hops })
}

/// Can `c` be part of a node name? Mermaid takes letters of any script and most
/// punctuation: `Đơn`, `api-gw`, `v1.2`.
fn is_name_char(c: char) -> bool {
    starts_name(c) || "-.!#$%&'*+?/\\`".contains(c)
}

fn starts_name(c: char) -> bool {
    match c.is_ascii() {
        true => c.is_ascii_alphanumeric() || c == '_',
        false => !c.is_whitespace() && !c.is_control(),
    }
}

/// Is `s` read as one name, wherever a name can stand?
pub(super) fn is_name(s: &str) -> bool {
    // Part of an arrow or a comment.
    let taken = ["--", "-.", "%%"].iter().any(|p| s.contains(p)) || s.ends_with('-');
    s.starts_with(starts_name) && !taken && s.chars().all(is_name_char)
}

/// Nodes of a statement without edges: `A[Label]`, a bare `A`, or `A & B`.
pub(super) fn declaration(stmt: &str) -> Option<Vec<NodeExpr<'_>>> {
    let group = node_group(stmt);
    let ok = |n: &NodeExpr| {
        n.expr.starts_with(starts_name)
            && (n.shape.is_some() || (is_name(n.key) && !n.expr.contains(' ')))
    };
    (!group.is_empty() && group.iter().all(ok)).then_some(group)
}

/// The brackets of `[Label]`, `(((Label)))` and so on.
pub(super) fn brackets(shape: &str) -> (&'static str, &'static str) {
    let pair = |s: &&(&str, &str, Kind)| {
        let inner = shape.strip_prefix(s.0);
        inner.is_some_and(|i| i.ends_with(s.1))
    };
    SHAPES.iter().find(pair).map_or(("", ""), |s| (s.0, s.1))
}

/// `A@{ shape: ... }`: its label lives in the attributes, not in brackets.
pub(super) fn is_attributed(mention: &str) -> bool {
    mention.contains("@{")
}

fn node_group(s: &str) -> Vec<NodeExpr<'_>> {
    let mut out = Vec::new();
    let (mut depth, mut from) = (Depth::default(), 0);
    let bytes = s.as_bytes();
    for (i, c) in s.char_indices() {
        if depth.outside(c)
            && c == '&'
            && i > 0
            && bytes[i - 1].is_ascii_whitespace()
            && bytes.get(i + 1).is_some_and(u8::is_ascii_whitespace)
        {
            out.push(&s[from..i]);
            from = i + 1;
        }
    }
    out.push(&s[from..]);
    out.into_iter()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(node_expr)
        .collect()
}

/// `A` and ` e1@` of `A e1@--> B`: the second part names the edge.
pub(super) fn split_edge_id(mention: &str) -> (&str, &str) {
    let at = mention
        .rfind(char::is_whitespace)
        .filter(|_| mention.ends_with('@'));
    mention.split_at(at.map_or(mention.len(), |i| mention[..i].trim_end().len()))
}

fn node_expr(expr: &str) -> NodeExpr<'_> {
    // `:::css` is styling that the canvas does not show; it stays in the text.
    let mut depth = Depth::default();
    let core = expr
        .char_indices()
        .find(|&(i, c)| depth.outside(c) && expr[i..].starts_with(":::"))
        .map_or(expr, |(i, _)| expr[..i].trim_end());
    let core = split_edge_id(core).0;
    let bare = |s: &'_ str| s.split_whitespace().next().unwrap_or(s).len();
    // `A@{ shape: ... }` is kept as written and read as a plain `A`.
    if let Some(at) = core.find("@{") {
        let key = &core[..at];
        return NodeExpr {
            expr,
            key,
            name: key.to_string(),
            kind: None,
            shape: None,
            label: None,
        };
    }
    let Some(at) = core.find(['[', '(', '{', '>']) else {
        let key = &core[..bare(core)];
        return NodeExpr {
            expr,
            key,
            name: key.to_string(),
            kind: None,
            shape: None,
            label: None,
        };
    };
    let key = core[..at].trim();
    let shape = core[at..].trim();
    let (kind, label) = SHAPES
        .iter()
        .find_map(|&(open, close, kind)| {
            let inner = shape.strip_prefix(open)?.strip_suffix(close)?;
            Some((kind, inner.trim()))
        })
        .unwrap_or((Kind::Round, shape));
    let name = if key.is_empty() {
        decode_label(label)
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    } else {
        key.to_string()
    };
    NodeExpr {
        expr,
        key,
        name,
        kind: Some(kind),
        shape: Some(shape),
        label: Some(label),
    }
}

/// Where the edge around byte `at` of a statement ends, label included. `closers`
/// are of the statement or of a longer one with the same end.
pub(super) fn edge_around(stmt: &str, at: usize, closers: &Closers) -> Option<usize> {
    let mut rest = stmt;
    while let Some((left, edge, right)) = next_edge(rest, closers) {
        let start = stmt.len() - rest.len() + left.len();
        if start > at {
            break;
        }
        if at < start + edge.token.len() {
            return Some(start + edge.token.len());
        }
        rest = right;
    }
    None
}

/// The last places where `-- text -->`, `== text ==>` and `-. text .->` can end,
/// counted from the end of the statement. Without them every `--` in a long line
/// would search the rest of it.
pub(super) struct Closers([Option<usize>; 3]);

impl Closers {
    pub fn of(s: &str) -> Self {
        let b = s.as_bytes();
        let last = |c: u8| {
            let found = (0..b.len()).rev().find(|&k| {
                b[k] == c
                    && match c {
                        b'.' => b.get(k + 1) == Some(&b'-'),
                        _ => body(b, k).is_some(),
                    }
            });
            found.map(|k| b.len() - k)
        };
        Self([last(b'-'), last(b'='), last(b'.')])
    }

    /// Can a label that opens with `c`, `left` bytes before the end, be closed?
    fn has(&self, c: u8, left: usize) -> bool {
        let at = match c {
            b'-' => self.0[0],
            b'=' => self.0[1],
            _ => self.0[2],
        };
        at.is_some_and(|at| at < left)
    }
}

/// The first edge outside labels: text before it, the edge, text after it. `s` is
/// the end of the statement that `closers` are of.
fn next_edge<'a>(s: &'a str, closers: &Closers) -> Option<(&'a str, EdgeExpr<'a>, &'a str)> {
    let mut depth = Depth::default();
    for (i, c) in s.char_indices() {
        if !depth.outside(c) || !matches!(c, '-' | '=' | '<' | '~' | 'x' | 'o') {
            continue;
        }
        if let Some((edge, end)) = edge_at(s, i, closers) {
            return Some((&s[..i], edge, &s[end..]));
        }
    }
    None
}

/// End of an arrow head at `j`: `>`, or `x` / `o` standing on its own.
fn head(b: &[u8], j: usize) -> Option<usize> {
    match b.get(j)? {
        b'>' => Some(j + 1),
        b'x' | b'o'
            if b.get(j + 1)
                .is_none_or(|c| c.is_ascii_whitespace() || *c == b'|') =>
        {
            Some(j + 1)
        }
        _ => None,
    }
}

fn run(b: &[u8], from: usize, c: u8) -> usize {
    b[from.min(b.len())..]
        .iter()
        .take_while(|v| **v == c)
        .count()
}

/// The end of an operator body starting at `j`: `-->`, `---`, `==>`, `-.->`, ...
/// Returns the end offset and whether it carries a head.
fn body(b: &[u8], j: usize) -> Option<(usize, bool)> {
    let c = *b.get(j)?;
    let end = match c {
        b'-' if b.get(j + 1) == Some(&b'.') => {
            let dots = run(b, j + 1, b'.');
            (b.get(j + 1 + dots) == Some(&b'-')).then_some(j + 2 + dots)?
        }
        b'-' | b'=' => {
            let n = run(b, j, c);
            if n < 2 || (n == 2 && head(b, j + n).is_none()) {
                return None;
            }
            j + n
        }
        _ => return None,
    };
    Some(head(b, end).map_or((end, false), |e| (e, true)))
}

fn edge_at<'a>(s: &'a str, i: usize, closers: &Closers) -> Option<(EdgeExpr<'a>, usize)> {
    let b = s.as_bytes();
    let left = s[..i].trim_end();
    let start_arrow = match b[i] {
        b'<' => true,
        // `A o--o B`, but not the node in `o-->B`.
        b'x' | b'o' => {
            let alone = i > 0 && b[i - 1].is_ascii_whitespace() && !left.is_empty();
            if !alone || left.ends_with('&') || !matches!(b.get(i + 1), Some(b'-' | b'=')) {
                return None;
            }
            true
        }
        _ => false,
    };
    let j = i + usize::from(start_arrow);
    let mut edge = EdgeExpr {
        token: "",
        op: "",
        label: None,
        dashed: b.get(j) == Some(&b'-') && b.get(j + 1) == Some(&b'.'),
        start_arrow,
        end_arrow: false,
        invisible: false,
    };
    let end = if b.get(j) == Some(&b'~') {
        let n = run(b, j, b'~');
        edge.invisible = true;
        (n >= 3 && !start_arrow).then_some(j + n)?
    } else if let Some((end, arrow)) = body(b, j) {
        edge.end_arrow = arrow;
        end
    } else {
        let (label, end, arrow) = inline_label(s, j, closers)?;
        edge.label = Some(label);
        edge.end_arrow = arrow;
        end
    };
    edge.op = &s[i..end];
    edge.token = edge.op;
    let after = s[end..].trim_start();
    if let Some(inner) = after.strip_prefix('|').filter(|_| edge.label.is_none()) {
        // A quoted label may contain the `|` delimiter.
        let skip = inner
            .trim_start()
            .strip_prefix('"')
            .and_then(|q| q.find('"'))
            .map_or(0, |q| inner.len() - inner.trim_start().len() + q + 2);
        let close = inner[skip..]
            .find('|')
            .map(|p| p + skip)
            .or_else(|| inner.find('|'));
        if let Some(close) = close {
            edge.label = Some(inner[..close].trim());
            let stop = s.len() - inner.len() + close + 1;
            edge.token = &s[i..stop];
            return Some((edge, stop));
        }
    }
    Some((edge, end))
}

/// `-- text -->`, `== text ==>`, `-. text .->` with the opening at `j`.
fn inline_label<'a>(s: &'a str, j: usize, closers: &Closers) -> Option<(&'a str, usize, bool)> {
    let b = s.as_bytes();
    let c = *b.get(j)?;
    let open = match c {
        b'-' if b.get(j + 1) == Some(&b'.') => 2,
        b'-' | b'=' if run(b, j, c) == 2 => 2,
        _ => return None,
    };
    let dotted = b[j + 1] == b'.';
    if !closers.has(if dotted { b'.' } else { c }, b.len() - j) {
        return None;
    }
    let mut quoted = false;
    let mut k = j + open;
    while k < b.len() {
        if b[k] == b'"' {
            quoted = !quoted;
        }
        if !quoted {
            let close = if dotted && b[k] == b'.' {
                let dots = run(b, k, b'.');
                if b.get(k + dots) != Some(&b'-') {
                    k += dots;
                    continue;
                }
                (b.get(k + dots) == Some(&b'-')).then(|| {
                    let end = k + dots + 1;
                    head(b, end).map_or((end, false), |e| (e, true))
                })
            } else if !dotted && b[k] == c {
                body(b, k)
            } else {
                None
            };
            if let Some((end, arrow)) = close {
                let label = s[j + open..k].trim();
                return (!label.is_empty()).then_some((label, end, arrow));
            }
        }
        k += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges(s: &str) -> Vec<(String, bool, bool, bool)> {
        chain(s)
            .map(|c| {
                c.hops
                    .iter()
                    .map(|h| {
                        (
                            h.label.unwrap_or("").to_string(),
                            h.dashed,
                            h.start_arrow,
                            h.end_arrow,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn keys(s: &str) -> Vec<Vec<String>> {
        chain(s)
            .unwrap()
            .groups
            .iter()
            .map(|g| g.iter().map(|n| n.name.clone()).collect())
            .collect()
    }

    #[test]
    fn reads_every_operator_form() {
        for (src, label, dashed, start, end) in [
            ("A --> B", "", false, false, true),
            ("A ----> B", "", false, false, true),
            ("A --- B", "", false, false, false),
            ("A ===B", "", false, false, false),
            ("A ==> B", "", false, false, true),
            ("A -.- B", "", true, false, false),
            ("A -..-> B", "", true, false, true),
            ("A <--> B", "", false, true, true),
            ("A <-.-> B", "", true, true, true),
            ("A o--o B", "", false, true, true),
            ("A --x B", "", false, false, true),
            ("A -->|yes| B", "yes", false, false, true),
            ("A --> |\"a|b\"| B", "\"a|b\"", false, false, true),
            ("A -- yes --> B", "yes", false, false, true),
            ("A -- \"a --> b\" --- B", "\"a --> b\"", false, false, false),
            ("A == big ==> B", "big", false, false, true),
            ("A -. maybe .-> B", "maybe", true, false, true),
        ] {
            assert_eq!(
                edges(src),
                [(label.to_string(), dashed, start, end)],
                "{src}"
            );
            assert_eq!(keys(src), [["A"], ["B"]], "{src}");
        }
        assert!(chain("A -- B").is_none());
        assert_eq!(keys("o-->x"), [["o"], ["x"]]);
        assert_eq!(keys("A---order"), [["A"], ["order"]]);
    }

    #[test]
    fn groups_classes_and_shapes_are_separated() {
        assert_eq!(
            keys("A[\"x & y\"]:::hot & B:::cold --> C & D"),
            [["A", "B"], ["C", "D"]]
        );
        let c = chain("A[Label]:::hot --> B:::cold").unwrap();
        assert_eq!(c.groups[0][0].label, Some("Label"));
        assert_eq!(c.groups[0][0].expr, "A[Label]:::hot");
        assert_eq!(c.groups[1][0].key, "B");
        let c = chain("A[Label] e1@--> B").unwrap();
        assert_eq!(c.groups[0][0].label, Some("Label"));
        assert_eq!(c.groups[0][0].expr, "A[Label] e1@");
        assert_eq!(
            statements("A[a;b] --> B; B -->|x;y| C ;"),
            ["A[a;b] --> B", "B -->|x;y| C"]
        );
        assert!(declaration("some free text").is_none());
        for name in ["Đơn", "客户", "api-gw", "v1.2", "a/b"] {
            assert_eq!(declaration(name).unwrap()[0].name, name);
            assert_eq!(keys(&format!("{name} --> {name}")), [[name], [name]]);
        }
        for text in ["a--b", "-a", "a-", "50%%", "-->", "a:b"] {
            assert!(!is_name(text), "{text}");
        }
        assert!(declaration("A & B[Two]").is_some_and(|d| d.len() == 2));
    }
}

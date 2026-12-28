//! A Mermaid text as the lines its parsers read.
//!
//! Usually that is one line of the file. A quoted label, an `accDescr { ... }` block
//! and a `%%{ ... }%%` directive can run over several, which then count as one.

use super::{flow_syntax, header_flavor, Flavor};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TextLine {
    /// Everything up to the line ending.
    pub range: Range<usize>,
    /// The statements, without indentation and comments; may be empty.
    pub code: Range<usize>,
    /// Number of its first line in the file, from 1.
    pub number: usize,
    /// Part of the YAML front matter.
    pub front: bool,
}

impl TextLine {
    /// What is left of the line without its code: comments and directives.
    pub fn note(&self, source: &str) -> String {
        let before = source[self.range.start..self.code.start].trim();
        let after = source[self.code.end..self.range.end].trim();
        match (before.is_empty(), after.is_empty()) {
            (false, false) => format!("{before} {after}"),
            _ => format!("{before}{after}"),
        }
    }
}

/// End of the file line that `at` is in, without its line ending.
fn line_end(source: &str, at: usize) -> usize {
    match source[at..].find('\n') {
        Some(i) if source[at..at + i].ends_with('\r') => at + i - 1,
        Some(i) => at + i,
        None => source.len(),
    }
}

/// Where the line after the one that ends at `end` starts.
fn next_start(source: &str, end: usize) -> usize {
    source[end..]
        .find('\n')
        .map_or(source.len(), |i| end + i + 1)
}

pub(super) fn read(source: &str) -> Vec<TextLine> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut number = 1;
    let bom = source.len() - source.trim_start_matches('\u{feff}').len();
    let mut front = source[bom..line_end(source, bom)].trim() == "---";
    // Until the header is read; a `%% @type` line stands in for a missing one.
    let mut flavor = None;
    // Looked up once: many blocks that are never closed would each search the file.
    let last_brace = source.rfind('}');
    while at < source.len() {
        let end = line_end(source, at);
        let mut line = TextLine {
            range: at..end,
            code: end..end,
            number,
            front,
        };
        if front {
            front = at == 0 || source[at..end].trim() != "---";
        } else {
            let from = if at == 0 { bom } else { at };
            line = match flavor {
                Some(flavor) => split(source, line, from, flavor, last_brace),
                None => {
                    let first = split(source, line.clone(), from, Flavor::Flowchart, last_brace);
                    let code = &source[first.code.clone()];
                    if code.is_empty() {
                        first
                    } else {
                        let own = header_flavor(code).or_else(|| typed(source));
                        let own = *flavor.insert(own.unwrap_or(Flavor::Flowchart));
                        split(source, line, from, own, last_brace)
                    }
                }
            };
        }
        let next = next_start(source, line.range.end);
        number += source[at..next].matches('\n').count();
        at = next;
        out.push(line);
    }
    out
}

/// The type a `%% @type` line gives.
pub(super) fn typed(source: &str) -> Option<Flavor> {
    let words = |l: &'_ str| -> Option<Flavor> {
        let mut words = l.trim().strip_prefix("%%")?.split_whitespace();
        (words.next()? == "@type").then(|| words.next().and_then(Flavor::parse))?
    };
    source.lines().filter_map(words).next_back()
}

/// Find the code of `line`, which starts at `from`, and the lines it runs on to.
fn split(
    source: &str,
    mut line: TextLine,
    from: usize,
    flavor: Flavor,
    last_brace: Option<usize>,
) -> TextLine {
    let mut at = from;
    loop {
        let rest = &source[at..line.range.end];
        at += rest.len() - rest.trim_start().len();
        let Some(end) = directive_end(source, at) else {
            break;
        };
        at = end;
        line.range.end = line_end(source, end);
    }
    let closed = last_brace.is_some_and(|last| last >= at);
    let block_end = (closed && starts_block(source, at, line.range.end))
        .then(|| source[at..].find('}').map(|i| at + i + 1));
    let (code_end, end) = match block_end.flatten() {
        Some(end) => (end, line_end(source, end)),
        None => scan(source, at, flavor),
    };
    let code = source[at..code_end].trim_end();
    line.code = at..at + code.len();
    line.range.end = end;
    line
}

/// End of the `%%{ ... }%%` that starts at `at`.
fn directive_end(source: &str, at: usize) -> Option<usize> {
    let inner = source[at..].strip_prefix("%%{")?;
    // One that is not closed before the next one ends with its line, like any comment.
    let end = (0..inner.len()).find(|&i| {
        let rest = &inner.as_bytes()[i..];
        rest.starts_with(b"}%%") || rest.starts_with(b"%%{")
    })?;
    inner[end..].starts_with('}').then_some(at + 3 + end + 3)
}

/// Does an `accDescr { ... }` start at `at`, on a line up to `end`?
fn starts_block(source: &str, at: usize, end: usize) -> bool {
    let word = "accdescr".len();
    let line = &source[at..end];
    line.get(..word)
        .is_some_and(|w| w.eq_ignore_ascii_case("accdescr"))
        && line[word..].trim_start().starts_with('{')
}

/// `accTitle: ...`, `accDescr: ...` and `accDescr { ... }` are for screen readers.
pub(super) fn is_description(stmt: &str) -> bool {
    ["acctitle", "accdescr"].iter().any(|word| {
        stmt.get(..word.len())
            .is_some_and(|w| w.eq_ignore_ascii_case(word))
            && stmt[word.len()..].trim_start().starts_with([':', '{'])
    })
}

/// May a label that opens at `open` and closes at `close` run over several lines?
/// Only where a label can stand, so that a stray quote does not swallow the text.
fn is_label(source: &str, from: usize, open: usize, close: usize, flavor: Flavor) -> bool {
    let before = source[from..open].trim_end();
    let after = &source[close + 1..line_end(source, close + 1)];
    let after = after.trim_start();
    if flavor == Flavor::Flowchart {
        return before.ends_with(['[', '(', '{', '>', '/', '\\', '|', '-', '=', '.'])
            && after.starts_with([']', ')', '}', '/', '\\', '|', '-', '=', '.']);
    }
    let note = before
        .get(..4)
        .is_some_and(|w| w.eq_ignore_ascii_case("note"));
    match before.ends_with('[') {
        true => after.starts_with(']'),
        false => {
            (before.ends_with(':') || note) && (after.is_empty() || after.starts_with(['%', ';']))
        }
    }
}

/// End of the code that starts at `from`, and of the line it ends on.
fn scan(source: &str, from: usize, flavor: Flavor) -> (usize, usize) {
    let bytes = source.as_bytes();
    let flow = flavor == Flavor::Flowchart;
    let quotes = flavor != Flavor::Sequence;
    let mut end = line_end(source, from);
    let mut depth = 0usize;
    let mut piped = false;
    // A comment, if the label around it turns out not to be one.
    let mut maybe = None;
    // `%%` up to here is in the label of an edge.
    let mut edge = from;
    // Of the text up to `end`, which can move.
    let mut closers: Option<(usize, flow_syntax::Closers)> = None;
    let mut i = from;
    while i < end {
        match bytes[i] {
            b'"' if quotes => {
                if let Some(close) = source[i + 1..].find('"').map(|n| i + 1 + n) {
                    if close < end {
                        i = close;
                    } else if is_label(source, from, i, close, flavor) {
                        i = close;
                        end = line_end(source, close);
                    }
                }
            }
            b'`' if flavor == Flavor::Class => {
                if let Some(n) = source[i + 1..end].find('`') {
                    i += 1 + n;
                }
            }
            b'[' if quotes => depth += 1,
            b']' if quotes => depth = depth.saturating_sub(1),
            b'(' | b'{' if flow => depth += 1,
            b')' | b'}' if flow => depth = depth.saturating_sub(1),
            // `A>text]`, but not an arrow.
            b'>' if flow && depth == 0 && i > from && is_word(bytes[i - 1]) => depth += 1,
            b'|' if flow && depth == 0 => piped = !piped,
            b'%' if bytes.get(i + 1) == Some(&b'%') => {
                let own = i == from || bytes[i - 1].is_ascii_whitespace();
                if depth > 0 || piped {
                    maybe = maybe.or(Some(i));
                } else if flow {
                    if i >= edge {
                        let stmt = &source[edge..end];
                        let (_, closers) = match closers.take().filter(|c| c.0 == end) {
                            Some(known) => closers.insert(known),
                            None => closers.insert((end, flow_syntax::Closers::of(stmt))),
                        };
                        edge = flow_syntax::edge_around(stmt, i - edge, closers)
                            .map_or(i, |e| edge + e);
                    }
                    if i >= edge {
                        return (i, end);
                    }
                } else if own {
                    // In `A->>B: 50%% off` it belongs to the text.
                    return (i, end);
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    match maybe.filter(|_| depth > 0 || piped) {
        Some(at) => (at, end),
        None => (end, end),
    }
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(source: &str) -> Vec<&str> {
        (read(source).iter())
            .map(|l| &source[l.code.clone()])
            .filter(|c| !c.is_empty())
            .collect()
    }

    #[test]
    fn comments_end_the_code_only_outside_labels() {
        for (line, code) in [
            ("A[50%% off] --> B %% why", "A[50%% off] --> B"),
            ("A -->|50%%| B%% why [1]", "A -->|50%%| B"),
            ("A -- 50%% --> B", "A -- 50%% --> B"),
            ("A --> B %% was -- x --> C", "A --> B"),
            ("A>50%% off] %% why", "A>50%% off]"),
            ("A[never closed %% why", "A[never closed"),
            ("A[\"a ] %% b\"]", "A[\"a ] %% b\"]"),
            ("%%{init: {}}%% A %% why", "A"),
        ] {
            assert_eq!(codes(&format!("flowchart LR\n  {line}\n"))[1..], [code]);
        }
        for (line, code) in [
            ("A->>B: 50%% off", "A->>B: 50%% off"),
            ("A->>B: hi %% why", "A->>B: hi"),
        ] {
            assert_eq!(codes(&format!("sequenceDiagram\n{line}"))[1..], [code]);
        }
    }

    #[test]
    fn labels_blocks_and_directives_can_run_over_lines() {
        let text = "%%{init: {\n  'theme': 'dark'\n}}%%\r\nflowchart LR\n  A[\"one\r\n  two\"] --> B %% why\n  accDescr {\n    A --> X\n  }\n  C\n";
        assert_eq!(
            codes(text),
            [
                "flowchart LR",
                "A[\"one\r\n  two\"] --> B",
                "accDescr {\n    A --> X\n  }",
                "C"
            ]
        );
        let numbers: Vec<usize> = read(text).iter().map(|l| l.number).collect();
        assert_eq!(numbers, [1, 4, 5, 7, 10]);
        // A stray quote ends with its line.
        assert_eq!(
            codes("flowchart LR\nA[5\" pipe]\nB[\"x\"]\nC[\"y\nD[\"z\"]"),
            [
                "flowchart LR",
                "A[5\" pipe]",
                "B[\"x\"]",
                "C[\"y",
                "D[\"z\"]"
            ]
        );
    }
}

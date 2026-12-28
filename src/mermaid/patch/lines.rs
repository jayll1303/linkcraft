//! A text as editable lines that keeps line endings and the final newline.

use crate::mermaid::text_lines::{self, TextLine};
use std::ops::Range;

/// One [`TextLine`]: a label over several lines is not split.
pub(super) struct Line {
    /// Byte range in the original text, without the line ending; empty for new lines.
    pub range: Range<usize>,
    read: Option<TextLine>,
    pub text: String,
    eol: &'static str,
    pub removed: bool,
}

impl Line {
    /// Remove the statements of this line but keep its trailing comment.
    pub fn drop_code(&mut self, source: &str) {
        let note = self.read.as_ref().map_or(String::new(), |r| r.note(source));
        if note.is_empty() {
            self.removed = true;
            return;
        }
        let line = &source[self.range.clone()];
        let indent = &line[..line.len() - line.trim_start().len()];
        self.text = format!("{indent}{note}");
    }
}

pub(super) struct Lines {
    pub lines: Vec<Line>,
    final_newline: bool,
    eol: &'static str,
}

impl Lines {
    pub fn new(source: &str) -> Self {
        let lines: Vec<Line> = (text_lines::read(source).into_iter())
            .map(|read| Line {
                range: read.range.clone(),
                text: source[read.range.clone()].to_string(),
                eol: match &source[read.range.end..] {
                    rest if rest.starts_with("\r\n") => "\r\n",
                    "" => "",
                    _ => "\n",
                },
                removed: false,
                read: Some(read),
            })
            .collect();
        let eol = lines
            .first()
            .map(|l| l.eol)
            .filter(|e| !e.is_empty())
            .unwrap_or("\n");
        Self {
            final_newline: source.is_empty() || source.ends_with('\n'),
            lines,
            eol,
        }
    }

    /// Insert new lines before index `at`, using the line ending found there.
    pub fn insert(&mut self, at: usize, new: Vec<String>) {
        let at = at.min(self.lines.len());
        let eol = at
            .checked_sub(1)
            .and_then(|i| self.lines.get(i))
            .map(|l| l.eol)
            .filter(|e| !e.is_empty())
            .unwrap_or(self.eol);
        let new = new.into_iter().map(|text| Line {
            range: 0..0,
            read: None,
            text,
            eol,
            removed: false,
        });
        self.lines.splice(at..at, new);
    }

    pub fn join(self) -> String {
        let mut out = String::new();
        let mut kept = self.lines.iter().filter(|l| !l.removed).peekable();
        while let Some(l) = kept.next() {
            out.push_str(&l.text);
            let last = kept.peek().is_none();
            if !last || self.final_newline {
                out.push_str(if l.eol.is_empty() { self.eol } else { l.eol });
            }
        }
        out
    }
}

//! A text as editable lines that keeps line endings and the final newline.

use std::ops::Range;

pub(super) struct Line {
    /// Byte range in the original text, without the line ending; empty for new lines.
    pub range: Range<usize>,
    pub text: String,
    eol: &'static str,
    pub removed: bool,
}

impl Line {
    /// Remove the statements of this line but keep its trailing comment.
    pub fn drop_code(&mut self, source: &str) {
        let line = &source[self.range.clone()];
        match line.find("%%") {
            Some(at) => {
                let indent = &line[..line.len() - line.trim_start().len()];
                self.text = format!("{indent}{}", &line[at..]);
            }
            None => self.removed = true,
        }
    }
}

pub(super) struct Lines {
    pub lines: Vec<Line>,
    final_newline: bool,
    eol: &'static str,
}

impl Lines {
    pub fn new(source: &str) -> Self {
        let mut lines = Vec::new();
        let mut at = 0;
        for raw in source.split_inclusive('\n') {
            let (text, eol) = match raw.strip_suffix('\n') {
                Some(t) => match t.strip_suffix('\r') {
                    Some(t) => (t, "\r\n"),
                    None => (t, "\n"),
                },
                None => (raw, ""),
            };
            lines.push(Line {
                range: at..at + text.len(),
                text: text.to_string(),
                eol,
                removed: false,
            });
            at += raw.len();
        }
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

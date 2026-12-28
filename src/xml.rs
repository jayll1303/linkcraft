//! XML from files nobody has checked.

use roxmltree::Document;

/// The parser calls itself for every level, and a diagram needs only a few.
const MAX_DEPTH: usize = 256;

pub(crate) fn parse(text: &str) -> Result<Document<'_>, String> {
    if is_too_deep(text) {
        return Err(format!(
            "This file has more than {MAX_DEPTH} XML elements inside each other."
        ));
    }
    Document::parse(text).map_err(|e| e.to_string())
}

fn is_too_deep(text: &str) -> bool {
    let mut depth = 0usize;
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        let special = [
            ("<!--", "-->"),
            ("<![CDATA[", "]]>"),
            ("<?", "?>"),
            ("</", ">"),
        ];
        let found = special.iter().find(|(open, _)| rest.starts_with(open));
        let end = match found {
            Some((open, close)) => {
                if *open == "</" {
                    depth = depth.saturating_sub(1);
                }
                rest[open.len()..]
                    .find(close)
                    .map(|i| open.len() + i + close.len())
            }
            None => tag_end(rest).inspect(|&end| {
                if !rest[..end].ends_with("/>") {
                    depth += 1;
                }
            }),
        };
        if depth > MAX_DEPTH {
            return true;
        }
        // What is cut off is an error the parser reports.
        let Some(end) = end else { break };
        rest = &rest[end..];
    }
    false
}

/// End of the start tag at the beginning of `s`; a value can hold a `>`.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match quote {
            Some(q) if q == b => quote = None,
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i + 1),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_nesting_counts() {
        let wide = "<a b='>'/><b><!-- <c> --><![CDATA[<d>]]></b>".repeat(1000);
        assert!(parse(&format!("<?xml version='1.0'?><r>{wide}</r>")).is_ok());
        let nested = |n: usize| format!("{}{}", "<a>".repeat(n), "</a>".repeat(n));
        assert!(parse(&nested(MAX_DEPTH)).is_ok());
        assert!(parse(&nested(MAX_DEPTH + 1)).is_err());
        // Without the closing tags as well.
        assert!(parse(&"<a>".repeat(1_000_000)).is_err());
    }
}

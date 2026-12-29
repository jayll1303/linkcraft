//! What a diagram drawn from a repository remembers about itself.
//!
//! Each generated box carries the name of what it stands for in [`Node::mark`],
//! each generated arrow has [`Link::mark`] set, and the page keeps a [`Record`] of
//! everything that was generated. Something in the record that has no shape any
//! more was deleted by hand; a shape without a mark was drawn by hand.
//!
//! [`Node::mark`]: crate::model::Node::mark
//! [`Link::mark`]: crate::model::Link::mark

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// How much of the repository one box is.
    pub view: String,
    /// The part of the repository that is drawn.
    pub only: Vec<String>,
    pub exclude: Vec<String>,
    /// Generated boxes, with the generated group each was put in.
    pub boxes: BTreeMap<String, Option<String>>,
    pub arrows: BTreeSet<(String, String)>,
}

/// One statement of a [`Record`]: a word that says what it is, and its values.
pub(crate) type Entry = (&'static str, Vec<String>);

impl Record {
    pub(crate) fn entries(&self) -> Vec<Entry> {
        let mut out = vec![("view", vec![self.view.clone()])];
        out.extend(self.only.iter().map(|f| ("only", vec![f.clone()])));
        out.extend(self.exclude.iter().map(|f| ("exclude", vec![f.clone()])));
        for (key, group) in &self.boxes {
            let mut values = vec![key.clone()];
            values.extend(group.clone());
            out.push(("box", values));
        }
        for (a, b) in &self.arrows {
            out.push(("arrow", vec![a.clone(), b.clone()]));
        }
        out
    }

    /// Take over one statement. Unknown ones are passed over.
    pub(crate) fn add(&mut self, word: &str, values: &[String]) {
        match (word, values) {
            ("view", [view]) => self.view = view.clone(),
            ("only", [folder]) => self.only.push(folder.clone()),
            ("exclude", [folder]) => self.exclude.push(folder.clone()),
            ("box", [key, group @ ..]) => {
                self.boxes.insert(key.clone(), group.first().cloned());
            }
            ("arrow", [a, b, ..]) => {
                self.arrows.insert((a.clone(), b.clone()));
            }
            _ => {}
        }
    }

    /// On one line, as draw.io keeps it in a style.
    pub(crate) fn to_line(&self) -> String {
        let entries = self.entries().into_iter().map(|(word, values)| {
            let values: Vec<String> = values.iter().map(|v| escape(v)).collect();
            format!("{word} {}", values.join(" "))
        });
        entries.collect::<Vec<_>>().join("|")
    }

    pub(crate) fn from_line(line: &str) -> Self {
        let mut out = Self::default();
        for entry in line.split('|') {
            let mut words = entry.split_whitespace();
            if let Some(word) = words.next() {
                out.add(word, &words.map(unescape).collect::<Vec<_>>());
            }
        }
        out
    }
}

/// `s` as one word that can stand in a draw.io style and in a Mermaid comment.
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_whitespace() || c.is_control() || "%;|=\"'<>&{}".contains(c) {
            for b in c.to_string().bytes() {
                out += &format!("%{b:02X}");
            }
        } else {
            out.push(c);
        }
    }
    // An empty value would disappear between the spaces.
    if out.is_empty() {
        out.push_str("%00");
    }
    out
}

pub(crate) fn unescape(s: &str) -> String {
    let text = percent_encoding::percent_decode_str(s).decode_utf8_lossy();
    text.replace('\0', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_survives_one_line() {
        let mut r = Record {
            view: "folders:a b".into(),
            only: vec!["x;y".into(), "".into()],
            exclude: vec!["50%|z=\"<&>'é".into()],
            ..Record::default()
        };
        r.boxes.insert("cargo:a#b".into(), None);
        r.boxes
            .insert("cargo:a/c#c".into(), Some("folder:a#a".into()));
        r.arrows.insert(("cargo:a#b".into(), "cargo:a/c#c".into()));
        let line = r.to_line();
        assert!(!line.contains([';', '"', '<', '&', '\n']), "{line}");
        assert_eq!(Record::from_line(&line), r);
    }
}

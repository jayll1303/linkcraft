//! Diagram languages that are only read: each becomes one page of shapes that
//! LinkCraft arranges itself.

use crate::{
    d2,
    drawio::Loaded,
    export,
    layout::{self, Direction},
    mermaid::default_color_for_kind,
    model::{Kind, Node, Sheet},
    plantuml,
};
use eframe::egui::{vec2, Rect};
use std::collections::BTreeMap;

/// File extensions of these languages.
pub const EXTENSIONS: [&str; 6] = ["d2", "puml", "plantuml", "pu", "iuml", "wsd"];
/// Shapes and connections one file can have.
pub(crate) const MAX_ITEMS: usize = 3000;
/// Bytes of names and labels one file can turn into. The path to a shape repeats the
/// names of its containers, so a short file could ask for a lot of memory.
pub(crate) const MAX_TEXT: usize = 4 << 20;

pub struct Import {
    pub sheet: Sheet,
    /// What the text says and the page does not show, for the user.
    pub notes: Vec<String>,
}

/// Is a file with this extension, in lower case, in one of the languages?
pub fn reads(extension: &str) -> bool {
    EXTENSIONS.contains(&extension)
}

/// Read a file with this extension.
pub fn decode(extension: &str, bytes: &[u8]) -> Result<Loaded, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("The file is not UTF-8: {e}"))?;
    let read = match extension {
        "d2" => d2::decode(text)?,
        "puml" | "plantuml" | "pu" | "iuml" | "wsd" => plantuml::decode(text)?,
        other => return Err(format!("Cannot read .{other} files")),
    };
    Ok(Loaded {
        pages: vec![read.sheet],
        imported: true,
        skipped: 0,
        unread: vec![],
        notes: Some(read.notes),
    })
}

/// Lines that are left out, by reason.
#[derive(Clone, Default)]
pub(crate) struct Notes(BTreeMap<String, Vec<usize>>);

impl Notes {
    pub fn add(&mut self, line: usize, what: impl Into<String>) {
        let lines = self.0.entry(what.into()).or_default();
        if lines.last() != Some(&line) {
            lines.push(line);
        }
    }
    /// Add the lines of `other`, which come after those here.
    pub fn join(&mut self, other: Self) {
        for (what, lines) in other.0 {
            for line in lines {
                self.add(line, what.clone());
            }
        }
    }
    /// One sentence per reason, in the order of the text.
    pub fn finish(self) -> Vec<String> {
        let mut all: Vec<_> = self.0.into_iter().collect();
        all.sort_by_key(|(_, lines)| lines[0]);
        all.into_iter()
            .map(|(what, lines)| {
                let word = if lines.len() == 1 { "Line" } else { "Lines" };
                let shown: Vec<String> = lines.iter().take(5).map(usize::to_string).collect();
                let more = if lines.len() > 5 { ", ..." } else { "" };
                format!("{word} {}{more}: {what}.", shown.join(", "))
            })
            .collect()
    }
}

/// A shape in the colours of LinkCraft.
pub(crate) fn shape(id: u64, kind: Kind, key: &str, label: &str) -> Node {
    let mut n = Node::new(id, kind, Default::default(), default_color_for_kind(kind));
    n.key = key.to_string();
    n.text = label.to_string();
    n.bold = kind != Kind::Text;
    n
}

/// Make room for the label of a shape that is not a class box or container.
pub(crate) fn fit(n: &mut Node) {
    let longest = n.text.split_whitespace().map(|w| w.chars().count()).max();
    let word = longest.unwrap_or(0) as f32 * n.size * 0.62 + 24.;
    let mut size = n.rect.size();
    size.x = size.x.max(word.min(600.));
    n.rect = Rect::from_min_size(n.rect.min, size);
    if !n.below() {
        let rows = export::lines(n).len() as f32 * n.size * 1.3;
        let share = match n.kind {
            Kind::Decision | Kind::Cloud | Kind::Ellipse => 0.55,
            Kind::Store | Kind::Document => 0.65,
            Kind::Actor => 0.3,
            _ => 0.85,
        };
        // One line always fits the usual size.
        if rows > n.size * 1.5 {
            size.y = size.y.max(rows / share).min(4000.);
        }
    }
    n.rect = Rect::from_min_size(n.rect.min, vec2(size.x, size.y));
}

/// Arrange the page.
pub(crate) fn finish(mut sheet: Sheet, dir: Direction, notes: Notes) -> Import {
    layout::apply(&mut sheet, dir);
    Import {
        sheet,
        notes: notes.finish(),
    }
}

/// `#rgb`, `#rrggbb` or a common CSS colour name.
pub(crate) fn color(text: &str) -> Option<u32> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            6 => Some(n),
            3 => Some((n >> 8 & 15) * 0x110000 + (n >> 4 & 15) * 0x1100 + (n & 15) * 0x11),
            _ => None,
        };
    }
    NAMES.iter().find(|(name, _)| *name == text).map(|n| n.1)
}

const NAMES: [(&str, u32); 52] = [
    ("aqua", 0x00ffff),
    ("beige", 0xf5f5dc),
    ("black", 0x000000),
    ("blue", 0x0000ff),
    ("brown", 0xa52a2a),
    ("coral", 0xff7f50),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkorange", 0xff8c00),
    ("darkred", 0x8b0000),
    ("deepskyblue", 0x00bfff),
    ("dodgerblue", 0x1e90ff),
    ("fuchsia", 0xff00ff),
    ("gold", 0xffd700),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightskyblue", 0x87cefa),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("navy", 0x000080),
    ("olive", 0x808000),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("pink", 0xffc0cb),
    ("purple", 0x800080),
    ("red", 0xff0000),
    ("royalblue", 0x4169e1),
    ("salmon", 0xfa8072),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("steelblue", 0x4682b4),
    ("teal", 0x008080),
    ("white", 0xffffff),
    ("yellow", 0xffff00),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(color("#FfA500"), Some(0xffa500));
        assert_eq!(color("#fa0"), Some(0xffaa00));
        assert_eq!(color(" Orange "), Some(0xffa500));
        for bad in ["", "#", "#12", "#+12345", "#1234567", "no such colour"] {
            assert_eq!(color(bad), None, "{bad}");
        }
    }

    #[test]
    fn notes_are_grouped_and_in_reading_order() {
        let mut notes = Notes::default();
        notes.add(4, "b");
        for line in 5..12 {
            notes.add(line, "a");
        }
        notes.add(4, "b");
        let want = ["Line 4: b.", "Lines 5, 6, 7, 8, 9, ...: a."];
        assert_eq!(notes.finish(), want);
    }
}

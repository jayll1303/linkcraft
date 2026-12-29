//! Cells of a draw.io page that the canvas does not show: hidden layers, shapes
//! and connectors, and the few things LinkCraft cannot draw. Each is kept as the
//! XML it was, so that writing the file again leaves it in place, still hidden.

use super::{escape, number, Xml};
use crate::model::{Id, Sheet};
use eframe::egui::Vec2;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

/// One such cell, with references to the ids the page is written with.
#[derive(Clone, Debug, PartialEq)]
pub struct Unread {
    id: String,
    pub(super) xml: String,
    /// Not a shape or connector: a layer.
    pub(super) layer: bool,
    /// Shapes and connectors of the page it is inside or attached to.
    items: Vec<Id>,
    /// The same, for other unread cells.
    cells: Vec<String>,
}

impl Unread {
    /// Is it inside or attached to this shape or connector?
    pub fn is_at(&self, id: Id) -> bool {
        self.items.contains(&id)
    }
}

/// Those of `list` that still have everything they are attached to.
pub(super) fn still_attached<'a>(list: &'a [Unread], page: &Sheet) -> Vec<&'a Unread> {
    let nodes = page.nodes.iter().map(|n| n.id);
    let items: HashSet<Id> = nodes.chain(page.links.iter().map(|l| l.id)).collect();
    let mut left: Vec<&Unread> = (list.iter())
        .filter(|u| u.items.iter().all(|i| items.contains(i)))
        .collect();
    loop {
        let ids: HashSet<&str> = left.iter().map(|u| u.id.as_str()).collect();
        let before = left.len();
        left.retain(|u| u.cells.iter().all(|c| ids.contains(c.as_str())));
        if left.len() == before {
            return left;
        }
    }
}

/// Where the parent of a cell went.
enum Up<'a> {
    Item(Id),
    Cell(&'a str),
    Page,
}

/// Every cell of `model` that is not `shown`. `drawn` gives the id of what is on
/// the canvas; `shift` the way from the origin of the first cell to that of the
/// second, which is where the page has it now.
pub(super) fn collect<'a>(
    model: Xml<'a, 'a>,
    key_of: &dyn Fn(Xml<'a, 'a>) -> Option<&'a str>,
    shown: &dyn Fn(Xml<'a, 'a>) -> bool,
    drawn: &dyn Fn(&str) -> Option<Id>,
    hidden: &dyn Fn(Xml<'a, 'a>) -> bool,
    shift: &dyn Fn(Option<&str>, Option<Id>) -> Vec2,
) -> Vec<Unread> {
    let all: Vec<(&str, Xml<'a, 'a>)> = (model.descendants())
        .filter(|n| n.has_tag_name("mxCell"))
        .filter_map(|c| Some((key_of(c)?, c)))
        .collect();
    let by_key: HashMap<&str, Xml<'a, 'a>> = all.iter().copied().collect();
    let is_cell =
        |c: Xml<'_, '_>| c.attribute("vertex") == Some("1") || c.attribute("edge") == Some("1");
    // The root of all layers is written by the page itself.
    let mut seen = HashSet::new();
    let rest: Vec<(&str, Xml<'a, 'a>)> = (all.iter().copied())
        .filter(|(_, c)| (is_cell(*c) || c.attribute("parent").is_some()) && !shown(*c))
        .filter(|(key, _)| seen.insert(*key))
        .collect();
    if rest.is_empty() {
        return vec![];
    }
    // The page numbers its shapes, so other ids must not be numbers.
    let mut names: HashMap<&str, String> = HashMap::new();
    let mut used: HashSet<String> = by_key.keys().map(|k| k.to_string()).collect();
    for (key, _) in &rest {
        let mut name = key.to_string();
        if key.is_empty() || key.parse::<u64>().is_ok() {
            name = format!("hidden-{key}");
            while !used.insert(name.clone()) {
                name.push('_');
            }
        }
        names.insert(key, name);
    }
    let up = |c: Xml<'a, 'a>| {
        let mut cur = c.attribute("parent");
        for _ in 0..32 {
            let Some(key) = cur else { break };
            if names.contains_key(key) {
                return Up::Cell(key);
            }
            if let Some(id) = drawn(key) {
                return Up::Item(id);
            }
            cur = by_key.get(key).and_then(|c| c.attribute("parent"));
        }
        Up::Page
    };
    let mut out = Vec::new();
    for (key, c) in &rest {
        let mut set: Vec<(&str, Option<String>)> = Vec::new();
        let (mut items, mut cells) = (vec![], vec![]);
        let mut add = |up: Up<'_>| match up {
            Up::Item(id) => {
                items.push(id);
                id.to_string()
            }
            Up::Cell(key) => {
                cells.push(names[key].clone());
                names[key].clone()
            }
            Up::Page if is_cell(*c) => "1".into(),
            Up::Page => "0".into(),
        };
        let parent = up(*c);
        let by = match parent {
            Up::Cell(_) => Vec2::ZERO,
            Up::Item(id) => shift(c.attribute("parent"), Some(id)),
            Up::Page => shift(c.attribute("parent"), None),
        };
        set.push(("parent", Some(add(parent))));
        for end in ["source", "target"] {
            let Some(at) = c.attribute(end) else { continue };
            let to = match drawn(at) {
                Some(id) => Some(Up::Item(id)),
                None => names.contains_key(at).then_some(Up::Cell(at)),
            };
            set.push((end, to.map(&mut add)));
        }
        // What hides it may be the root, which is written anew.
        let mut cur = Some(*c);
        let mut says_so = false;
        for _ in 0..32 {
            let Some(at) = cur else { break };
            says_so |= at.attribute("visible") == Some("0");
            let parent = at.attribute("parent").filter(|p| names.contains_key(p));
            cur = parent.and_then(|p| by_key.get(p).copied());
        }
        if hidden(*c) && !says_so {
            set.push(("visible", Some("0".into())));
        }
        out.push(Unread {
            id: names[key].clone(),
            xml: write(*c, &names[key], &set, by),
            layer: !is_cell(*c),
            items,
            cells,
        });
    }
    out
}

type Set<'a> = [(&'a str, Option<String>)];

/// The cell `c`, with the object around it that carries its data.
fn write(c: Xml<'_, '_>, id: &str, set: &Set, by: Vec2) -> String {
    let outer = c.parent_element().filter(|p| {
        let name = p.tag_name().name();
        !matches!(name, "root" | "mxGraphModel" | "mxCell")
    });
    let own = |id: &str| ("id", Some(id.to_string()));
    let mut out = String::new();
    match outer {
        Some(p) => {
            open(&mut out, p, &[own(id)]);
            let mut cell = set.to_vec();
            cell.push(("id", None));
            element(&mut out, c, &cell, by);
            close(&mut out, p);
        }
        None => {
            let mut cell = vec![own(id)];
            cell.extend_from_slice(set);
            element(&mut out, c, &cell, by);
        }
    }
    out
}

/// Start tag with some attributes changed, added or (with `None`) left out.
fn open(out: &mut String, n: Xml<'_, '_>, set: &Set) {
    write!(out, "<{}", n.tag_name().name()).unwrap();
    for (name, value) in set {
        if let Some(v) = value {
            write!(out, r#" {name}="{}""#, escape(v)).unwrap();
        }
    }
    for a in n.attributes() {
        if a.namespace().is_none() && !set.iter().any(|(name, _)| *name == a.name()) {
            write!(out, r#" {}="{}""#, a.name(), escape(a.value())).unwrap();
        }
    }
    out.push('>');
}

fn close(out: &mut String, n: Xml<'_, '_>) {
    write!(out, "</{}>", n.tag_name().name()).unwrap();
}

/// `c` and everything in it; its geometry moves `by`.
fn element(out: &mut String, c: Xml<'_, '_>, set: &Set, by: Vec2) {
    let vertex = c.attribute("vertex") == Some("1");
    let moved = |n: Xml<'_, '_>| -> Vec<(&str, Option<String>)> {
        let name = n.tag_name().name();
        let relative = n.attribute("relative") == Some("1");
        let place = match name {
            "mxGeometry" => vertex && !relative && n.parent_element() == Some(c),
            // Corners and loose ends of a connector.
            "mxPoint" => !vertex && n.attribute("as") != Some("offset"),
            _ => false,
        };
        if by == Vec2::ZERO || !place {
            return vec![];
        }
        let at = |name: &str, by: f32| (number(n.attribute(name), 0.) + by).to_string();
        vec![("x", Some(at("x", by.x))), ("y", Some(at("y", by.y)))]
    };
    // Without recursion: a file can nest as deep as it likes.
    enum Todo<'a, 'b> {
        Open(Xml<'a, 'b>),
        Close(Xml<'a, 'b>),
    }
    let mut todo = vec![Todo::Open(c)];
    while let Some(next) = todo.pop() {
        match next {
            Todo::Open(n) if n.is_element() => {
                if n == c {
                    open(out, n, set);
                } else {
                    open(out, n, &moved(n));
                }
                if !n.has_children() {
                    out.truncate(out.len() - 1);
                    out.push_str("/>");
                    continue;
                }
                todo.push(Todo::Close(n));
                todo.extend(n.children().rev().map(Todo::Open));
            }
            Todo::Open(n) if n.is_text() => out.push_str(&escape(n.text().unwrap_or(""))),
            Todo::Open(_) => {}
            Todo::Close(n) => close(out, n),
        }
    }
}

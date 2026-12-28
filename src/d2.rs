//! Import of D2 (<https://d2lang.com>), one way. The part of the language that is
//! read is written down in `docs/d2-import.md`: what only changes the look is left
//! out with a note, what would change the shapes or connections is an error.

mod syntax;

use crate::{
    layout::Direction,
    mermaid::class_box,
    model::{Head, Kind, Link, Sheet},
    text_import::{color, finish, fit, shape, Import, Notes, MAX_ITEMS, MAX_TEXT},
};
use eframe::egui::{vec2, Rect};
use std::collections::HashMap;
use syntax::{at, Edge, Name, Stmt, Value, MAX_DEPTH};

type Res<T> = Result<T, String>;

pub fn decode(source: &str) -> Result<Import, String> {
    let stmts = syntax::parse(source)?;
    let mut doc = Doc::default();
    doc.shapes.push(Shape::default());
    doc.classes(&stmts)?;
    doc.walk(&stmts, ROOT)?;
    doc.build()
}

const ROOT: usize = 0;

/// Unquoted names that are never a shape, besides those of [`STYLES`].
const KEYWORDS: [&str; 30] = [
    "annotation",
    "class",
    "classes",
    "constraint",
    "direction",
    "elk-layer-constraint",
    "grid-columns",
    "grid-gap",
    "grid-map",
    "grid-rows",
    "height",
    "horizontal-gap",
    "icon",
    "label",
    "layers",
    "layout",
    "left",
    "link",
    "near",
    "scenarios",
    "shape",
    "source-arrowhead",
    "steps",
    "style",
    "target-arrowhead",
    "tooltip",
    "top",
    "vars",
    "vertical-gap",
    "width",
];
const STYLES: [&str; 19] = [
    "3d",
    "animated",
    "bold",
    "border-radius",
    "double-border",
    "fill",
    "fill-pattern",
    "filled",
    "font",
    "font-color",
    "font-size",
    "italic",
    "multiple",
    "opacity",
    "shadow",
    "stroke",
    "stroke-dash",
    "stroke-width",
    "text-transform",
];

/// The keyword a name stands for.
fn keyword(name: &Name) -> Option<String> {
    let word = name.text.to_ascii_lowercase();
    let known =
        word == "underline" || KEYWORDS.contains(&word.as_str()) || STYLES.contains(&word.as_str());
    (known && !name.quoted).then_some(word)
}

#[derive(Clone, Debug, Default)]
struct Arrow {
    label: Option<String>,
    shape: Option<String>,
    filled: Option<bool>,
}

/// What the text says about a shape, a connection or a class.
#[derive(Clone, Debug, Default)]
struct Attrs {
    label: Option<String>,
    /// The label was a block of text, which makes a shape plain text.
    block: bool,
    shape: Option<String>,
    size: [Option<f32>; 2],
    fill: Option<u32>,
    stroke: Option<u32>,
    ink: Option<u32>,
    width: Option<f32>,
    dashed: Option<bool>,
    radius: Option<f32>,
    font: Option<f32>,
    bold: Option<bool>,
    italic: Option<bool>,
    arrows: [Arrow; 2],
    classes: Vec<String>,
    constraint: Vec<String>,
}

impl Attrs {
    /// Take what is not said here from `base`.
    fn or(self, base: &Attrs) -> Attrs {
        let [a, b] = self.arrows;
        let arrow = |own: Arrow, base: &Arrow| Arrow {
            label: own.label.or_else(|| base.label.clone()),
            shape: own.shape.or_else(|| base.shape.clone()),
            filled: own.filled.or(base.filled),
        };
        Attrs {
            block: if self.label.is_some() {
                self.block
            } else {
                base.block
            },
            label: self.label.or_else(|| base.label.clone()),
            shape: self.shape.or_else(|| base.shape.clone()),
            size: [0, 1].map(|i| self.size[i].or(base.size[i])),
            fill: self.fill.or(base.fill),
            stroke: self.stroke.or(base.stroke),
            ink: self.ink.or(base.ink),
            width: self.width.or(base.width),
            dashed: self.dashed.or(base.dashed),
            radius: self.radius.or(base.radius),
            font: self.font.or(base.font),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            arrows: [arrow(a, &base.arrows[0]), arrow(b, &base.arrows[1])],
            classes: self.classes,
            constraint: self.constraint,
        }
    }
}

impl Attrs {
    /// Bytes of the labels.
    fn text(&self) -> usize {
        let labels = self.arrows.iter().map(|a| &a.label).chain([&self.label]);
        labels.flatten().map(String::len).sum()
    }
}

#[derive(Default)]
struct Shape {
    name: String,
    line: usize,
    parent: usize,
    depth: usize,
    /// Length of the names from the outermost container on.
    path: usize,
    /// By name in lower case.
    inside: HashMap<String, usize>,
    /// In the order of the text.
    order: Vec<usize>,
    attrs: Attrs,
}

struct Wire {
    line: usize,
    ends: [usize; 2],
    arrows: [bool; 2],
    attrs: Attrs,
}

#[derive(Default)]
struct Doc {
    /// The first one stands for the file.
    shapes: Vec<Shape>,
    wires: Vec<Wire>,
    /// Connections by ends and arrows, for `(a -> b)[0]`.
    by_ends: HashMap<([usize; 2], [bool; 2]), Vec<usize>>,
    classes: HashMap<String, Attrs>,
    dir: Option<Direction>,
    notes: Notes,
    /// Bytes of names and labels so far.
    text: usize,
}

/// A class can repeat a label, and a path the names of the containers.
fn fits(line: usize, text: usize) -> Res<()> {
    match text > MAX_TEXT {
        true => Err(at(line, "the names and labels are too long")),
        false => Ok(()),
    }
}
fn number(line: usize, what: &str, text: &str) -> Res<f32> {
    match text.trim().parse::<f32>() {
        Ok(n) if n.is_finite() && n >= 0. => Ok(n),
        _ => Err(at(
            line,
            format!("`{what}` needs a number, not `{}`", short(text)),
        )),
    }
}
fn yes(line: usize, what: &str, text: &str) -> Res<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(at(line, format!("`{what}` needs `true` or `false`"))),
    }
}
/// The start of a text, to show in a message.
fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or("");
    match line.char_indices().nth(40) {
        Some((end, _)) => format!("{}...", &line[..end]),
        None => line.to_string(),
    }
}
/// `sql_table` and `sql-table` are the same.
fn normal(shape: &str) -> String {
    shape.trim().to_ascii_lowercase().replace('_', "-")
}

fn kind_of(shape: &str) -> Option<Kind> {
    Some(match shape {
        "rectangle" | "square" | "package" | "image" => Kind::Process,
        "page" | "document" => Kind::Document,
        "parallelogram" | "stored-data" => Kind::Data,
        "cylinder" | "queue" => Kind::Store,
        "step" => Kind::Step,
        "callout" | "code" => Kind::Note,
        "person" | "c4-person" => Kind::Actor,
        "diamond" => Kind::Decision,
        "oval" | "circle" => Kind::Ellipse,
        "hexagon" => Kind::Hexagon,
        "cloud" => Kind::Cloud,
        "text" => Kind::Text,
        "sql-table" | "class" => Kind::Class,
        _ => return None,
    })
}

impl Doc {
    /// Read `classes` before the shapes that use them.
    fn classes(&mut self, stmts: &[Stmt]) -> Res<()> {
        for s in stmts {
            if s.path.first().and_then(keyword).as_deref() == Some("classes") {
                self.class(s, &s.path[1..])?;
            }
        }
        Ok(())
    }
    /// `rest` is what follows `classes` in the path of `s`.
    fn class(&mut self, s: &Stmt, rest: &[Name]) -> Res<()> {
        let Some((name, words)) = rest.split_first() else {
            for inner in s.block.iter().flatten() {
                self.no_edges(inner)?;
                self.class(inner, &inner.path)?;
            }
            return Ok(());
        };
        let key = name.text.to_lowercase();
        let mut attrs = self.classes.remove(&key).unwrap_or_default();
        let mut words: Vec<String> = words.iter().map(|w| w.text.to_ascii_lowercase()).collect();
        self.apply(&mut attrs, &mut words, s)?;
        self.classes.insert(key, attrs);
        Ok(())
    }
    fn no_edges(&self, s: &Stmt) -> Res<()> {
        match s.edges.is_empty() {
            true => Ok(()),
            false => Err(at(s.line, "a connection cannot be here")),
        }
    }

    fn walk(&mut self, stmts: &[Stmt], scope: usize) -> Res<()> {
        for s in stmts {
            if s.edges.is_empty() {
                self.shape(s, scope)?;
            } else {
                self.connect(s, scope)?;
            }
        }
        Ok(())
    }

    fn child(&mut self, parent: usize, name: &str, line: usize) -> Res<usize> {
        let key = name.to_lowercase();
        if let Some(&found) = self.shapes[parent].inside.get(&key) {
            return Ok(found);
        }
        let depth = self.shapes[parent].depth + 1;
        if depth > MAX_DEPTH {
            let what = format!("containers are nested more than {MAX_DEPTH} deep");
            return Err(at(line, what));
        }
        self.room(line)?;
        let path = self.shapes[parent].path + name.len() + 1;
        self.count_text(line, path)?;
        let id = self.shapes.len();
        self.shapes.push(Shape {
            name: name.to_string(),
            line,
            parent,
            depth,
            path,
            ..Default::default()
        });
        self.shapes[parent].inside.insert(key, id);
        self.shapes[parent].order.push(id);
        Ok(id)
    }
    fn room(&self, line: usize) -> Res<()> {
        if self.shapes.len() + self.wires.len() > MAX_ITEMS {
            let what = format!("the file has more than {MAX_ITEMS} shapes and connections");
            return Err(at(line, what));
        }
        Ok(())
    }

    fn count_text(&mut self, line: usize, bytes: usize) -> Res<()> {
        self.text += bytes;
        fits(line, self.text)
    }

    /// Follow `path` from `scope`, adding shapes on the way. What comes back with
    /// the shape is the rest of the path, from the first keyword on.
    fn follow<'a>(
        &mut self,
        path: &'a [Name],
        scope: usize,
        line: usize,
    ) -> Res<(usize, &'a [Name])> {
        let mut here = scope;
        for (i, name) in path.iter().enumerate() {
            if name.text == "_" && !name.quoted {
                if here == ROOT {
                    return Err(at(line, "`_` is used outside of any container"));
                }
                here = self.shapes[here].parent;
            } else if keyword(name).is_some() {
                return Ok((here, &path[i..]));
            } else {
                here = self.child(here, &name.text, line)?;
            }
        }
        Ok((here, &[]))
    }

    fn shape(&mut self, s: &Stmt, scope: usize) -> Res<()> {
        let (id, words) = self.follow(&s.path, scope, s.line)?;
        if !words.is_empty() {
            let mut words: Vec<String> =
                words.iter().map(|w| w.text.to_ascii_lowercase()).collect();
            if id == ROOT {
                return self.file(s, &words);
            }
            if words[0] == "direction" {
                self.notes
                    .add(s.line, "`direction` only works for the whole file");
                return Ok(());
            }
            let mut attrs = std::mem::take(&mut self.shapes[id].attrs);
            self.apply(&mut attrs, &mut words, s)?;
            self.shapes[id].attrs = attrs;
            return Ok(());
        }
        if let Some(value) = &s.value {
            if id == ROOT {
                return Err(at(s.line, "`_` cannot have a label here"));
            }
            let mut attrs = std::mem::take(&mut self.shapes[id].attrs);
            self.set(&mut attrs, &[], value, s.line)?;
            self.shapes[id].attrs = attrs;
        }
        self.walk(s.block.as_deref().unwrap_or(&[]), id)
    }

    /// A keyword outside of any shape.
    fn file(&mut self, s: &Stmt, words: &[String]) -> Res<()> {
        let value = match &s.value {
            Some(Value::Text(t)) => t.trim().to_ascii_lowercase(),
            _ => String::new(),
        };
        match words[0].as_str() {
            "classes" => {}
            "direction" => {
                self.dir = Some(match value.as_str() {
                    "down" | "up" => Direction::TopDown,
                    "right" | "left" => Direction::LeftRight,
                    _ => {
                        let what = "`direction` is `up`, `down`, `left` or `right`";
                        return Err(at(s.line, what));
                    }
                })
            }
            "vars" => {
                let is_config =
                    |n: Option<&Name>| n.is_some_and(|n| n.text.eq_ignore_ascii_case("d2-config"));
                let only_config = match words.get(1) {
                    Some(name) => name == "d2-config",
                    None => {
                        s.value.is_none()
                            && s.block
                                .iter()
                                .flatten()
                                .all(|s| s.edges.is_empty() && is_config(s.path.first()))
                    }
                };
                if !only_config {
                    return Err(at(s.line, "variables (`vars`) are not supported"));
                }
                self.notes.add(s.line, "`d2-config` is left out");
            }
            "layers" | "scenarios" | "steps" => {
                let what = format!(
                    "`{}` is not supported; a file is read as one board",
                    words[0]
                );
                return Err(at(s.line, what));
            }
            "shape" => return Err(self.no_shape(s.line, &value)),
            "source-arrowhead" | "target-arrowhead" | "class" | "constraint" => {
                let what = format!("`{}` belongs in a shape or a connection", words[0]);
                return Err(at(s.line, what));
            }
            word => self.notes.add(s.line, format!("`{word}` is left out")),
        }
        Ok(())
    }

    fn connect(&mut self, s: &Stmt, scope: usize) -> Res<()> {
        let (base, words) = self.follow(&s.path, scope, s.line)?;
        if !words.is_empty() {
            return Err(at(s.line, "a connection cannot be here"));
        }
        let mut made = vec![];
        for Edge { ends, arrows } in &s.edges {
            let mut ids = [ROOT; 2];
            for (id, path) in ids.iter_mut().zip(ends) {
                let (end, words) = self.follow(path, base, s.line)?;
                if let Some(word) = words.first() {
                    let what = format!(
                        "`{}` is a keyword; quote it to connect a shape with that name",
                        word.text
                    );
                    return Err(at(s.line, what));
                }
                if end == ROOT {
                    return Err(at(s.line, "a connection needs a shape at both ends"));
                }
                *id = end;
            }
            let same = self.by_ends.entry((ids, *arrows)).or_default();
            if let Some(index) = s.index {
                let Some(&found) = same.get(index) else {
                    let what = format!("there is no connection number {index} like this yet");
                    return Err(at(s.line, what));
                };
                made.push(found);
                continue;
            }
            same.push(self.wires.len());
            self.room(s.line)?;
            made.push(self.wires.len());
            self.wires.push(Wire {
                line: s.line,
                ends: ids,
                arrows: *arrows,
                attrs: Attrs::default(),
            });
        }
        for id in made {
            let mut attrs = std::mem::take(&mut self.wires[id].attrs);
            let mut words: Vec<String> = (s.field.iter())
                .map(|w| w.text.to_ascii_lowercase())
                .collect();
            self.apply(&mut attrs, &mut words, s)?;
            self.wires[id].attrs = attrs;
        }
        Ok(())
    }

    /// Apply the value and the block of `s` to the property `words`.
    fn apply(&mut self, attrs: &mut Attrs, words: &mut Vec<String>, s: &Stmt) -> Res<()> {
        if let Some(what) = left_out(words) {
            self.notes.add(s.line, format!("`{what}` is left out"));
            return Ok(());
        }
        if let Some(value) = &s.value {
            self.set(attrs, words, value, s.line)?;
        }
        for inner in s.block.iter().flatten() {
            self.no_edges(inner)?;
            let before = words.len();
            words.extend(inner.path.iter().map(|w| w.text.to_ascii_lowercase()));
            self.apply(attrs, words, inner)?;
            words.truncate(before);
        }
        Ok(())
    }

    fn set(&mut self, attrs: &mut Attrs, words: &[String], value: &Value, line: usize) -> Res<()> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let name = words.join(".");
        if let Value::List(list) = value {
            match words[..] {
                ["class"] => attrs.classes = list.clone(),
                ["constraint"] => attrs.constraint = list.clone(),
                _ => return Err(at(line, format!("`{name}` cannot be a list"))),
            }
            return Ok(());
        }
        let (Value::Text(text) | Value::Block(text)) = value else {
            return Ok(());
        };
        let arrow = match words.first() {
            Some(&"source-arrowhead") => 0,
            _ => 1,
        };
        match words[..] {
            [] | ["label"] => {
                attrs.label = Some(text.clone());
                attrs.block = matches!(value, Value::Block(_));
            }
            ["shape"] => {
                let shape = normal(text);
                if kind_of(&shape).is_none() {
                    return Err(self.no_shape(line, &shape));
                }
                if shape == "image" {
                    self.notes
                        .add(line, "the picture of an `image` is left out");
                }
                attrs.shape = Some(shape);
            }
            ["width"] => attrs.size[0] = Some(number(line, &name, text)?.clamp(20., 4000.)),
            ["height"] => attrs.size[1] = Some(number(line, &name, text)?.clamp(20., 4000.)),
            ["class"] => attrs.classes = vec![text.clone()],
            ["constraint"] => attrs.constraint = vec![text.clone()],
            ["source-arrowhead" | "target-arrowhead"]
            | ["source-arrowhead" | "target-arrowhead", "label"] => {
                attrs.arrows[arrow].label = Some(text.clone())
            }
            ["source-arrowhead" | "target-arrowhead", "shape"] => {
                let shape = normal(text);
                match shape.as_str() {
                    "circle" | "box" => {
                        let what = format!("a `{shape}` arrowhead is drawn as a plain arrow");
                        self.notes.add(line, what)
                    }
                    "triangle" | "arrow" | "diamond" | "cross" | "none" | "cf-one"
                    | "cf-one-required" | "cf-many" | "cf-many-required" => {}
                    _ => {
                        let what = format!("unknown arrowhead `{}`", short(text));
                        return Err(at(line, what));
                    }
                }
                attrs.arrows[arrow].shape = Some(shape);
            }
            ["source-arrowhead" | "target-arrowhead", "style", "filled"] => {
                attrs.arrows[arrow].filled = Some(yes(line, &name, text)?)
            }
            ["style", key @ ("fill" | "stroke" | "font-color")] => {
                let Some(c) = color(text) else {
                    let what = format!("the colour `{}` is not known", short(text));
                    self.notes.add(line, what);
                    return Ok(());
                };
                *match key {
                    "fill" => &mut attrs.fill,
                    "stroke" => &mut attrs.stroke,
                    _ => &mut attrs.ink,
                } = Some(c);
            }
            ["style", "stroke-width"] => {
                attrs.width = Some(number(line, &name, text)?.min(15.));
            }
            ["style", "stroke-dash"] => attrs.dashed = Some(number(line, &name, text)? > 0.),
            ["style", "border-radius"] => {
                attrs.radius = Some(number(line, &name, text)?.min(1000.))
            }
            ["style", "font-size"] => {
                attrs.font = Some(number(line, &name, text)?.clamp(8., 100.));
            }
            ["style", "bold"] => attrs.bold = Some(yes(line, &name, text)?),
            ["style", "italic"] => attrs.italic = Some(yes(line, &name, text)?),
            [key] if STYLES.contains(&key) => {
                return Err(at(line, format!("write `style.{key}` instead of `{key}`")));
            }
            _ => {
                let what = format!("the property `{}` is not supported", short(&name));
                return Err(at(line, what));
            }
        }
        Ok(())
    }

    fn no_shape(&self, line: usize, shape: &str) -> String {
        at(
            line,
            format!("the shape `{}` is not supported", short(shape)),
        )
    }

    /// The attributes of something, with those of its classes behind them.
    fn resolved(&self, own: &Attrs) -> Attrs {
        // The last class wins.
        let classes = own.classes.iter().rev();
        classes
            .filter_map(|c| self.classes.get(&c.to_lowercase()))
            .fold(own.clone(), |a, class| a.or(class))
    }

    /// `name: type PK, FK` in a table, `name: type` in a class.
    fn member(&self, id: usize) -> String {
        let s = &self.shapes[id];
        let mut out = s.name.replace('\n', " ");
        if let Some(label) = s.attrs.label.as_ref().filter(|l| !l.is_empty()) {
            out += &format!(": {}", label.replace('\n', " "));
        }
        let keys: Vec<String> = (s.attrs.constraint.iter())
            .map(|c| match normal(c).as_str() {
                "primary-key" => "PK".to_string(),
                "foreign-key" => "FK".to_string(),
                "unique" => "UK".to_string(),
                other => other.replace('\n', " "),
            })
            .collect();
        if !keys.is_empty() {
            out += &format!(" {}", keys.join(", "));
        }
        out
    }

    fn build(mut self) -> Res<Import> {
        if self.shapes.len() == 1 {
            return Err(
                "No D2 shapes found. Example:\nstart -> check: go\ncheck.shape: diamond".into(),
            );
        }
        let mut sheet = Sheet::blank("D2 Diagram");
        // The node that stands for each shape: a column stands for its table.
        let mut nodes = vec![0; self.shapes.len()];
        let mut keys = vec![String::new(); self.shapes.len()];
        let mut is_table = vec![false; self.shapes.len()];
        for id in 1..self.shapes.len() {
            let s = &self.shapes[id];
            let parent = s.parent;
            if is_table[parent] {
                if is_table[self.shapes[parent].parent] {
                    let what = "what is inside of a column or field is left out";
                    self.notes.add(s.line, what);
                }
                nodes[id] = nodes[parent];
                is_table[id] = true;
                continue;
            }
            keys[id] = match parent {
                ROOT => s.name.clone(),
                _ => format!("{}.{}", keys[parent], s.name),
            };
            let attrs = self.resolved(&s.attrs);
            self.text += attrs.text();
            fits(s.line, self.text)?;
            let said = attrs.shape.as_deref();
            let mut kind = match said {
                Some(shape) => kind_of(shape).unwrap_or(Kind::Process),
                None if attrs.block => Kind::Text,
                None => Kind::Process,
            };
            is_table[id] = kind == Kind::Class;
            if !is_table[id] && !s.order.is_empty() {
                kind = Kind::Container;
            }
            if kind == Kind::Process && attrs.radius.is_some_and(|r| r > 0.) {
                kind = Kind::Round;
            }
            let label = attrs.label.as_deref().unwrap_or(&s.name);
            let mut n = shape(id as u64 + 1, kind, &keys[id], label);
            n.parent = (parent != ROOT).then(|| nodes[parent]);
            n.fill = attrs.fill.unwrap_or(n.fill);
            n.stroke = attrs.stroke.unwrap_or(n.stroke);
            n.ink = attrs.ink.unwrap_or(n.ink);
            n.width = attrs.width.unwrap_or(n.width);
            n.size = attrs.font.unwrap_or(n.size);
            n.bold = attrs.bold.unwrap_or(n.bold);
            n.look.italic = attrs.italic.unwrap_or(false);
            n.look.dashed = attrs.dashed.unwrap_or(false);
            if kind == Kind::Round {
                n.look.radius = attrs.radius;
            }
            if kind == Kind::Class {
                n.text = n.text.replace('\n', " ");
                let members: Vec<String> = s.order.iter().map(|m| self.member(*m)).collect();
                class_box(&mut n, &members);
            } else if kind != Kind::Container {
                let mut size = n.rect.size();
                if matches!(said, Some("circle" | "square")) {
                    size = vec2(size.y, size.y) * 1.4;
                }
                let [w, h] = attrs.size;
                size = vec2(
                    w.or(h.filter(|_| size.x == size.y)).unwrap_or(size.x),
                    size.y,
                );
                n.rect = Rect::from_min_size(n.rect.min, size);
                fit(&mut n);
                if let Some(h) = h {
                    n.rect.max.y = n.rect.min.y + h;
                } else if size.x == size.y {
                    let side = n.rect.width().max(n.rect.height());
                    n.rect = Rect::from_min_size(n.rect.min, vec2(side, side));
                }
            }
            nodes[id] = n.id;
            sheet.nodes.push(n);
        }
        for (i, w) in self.wires.iter().enumerate() {
            let [from, to] = w.ends.map(|e| nodes[e]);
            if from == to {
                let what = "a connection from a shape to itself is left out";
                self.notes.add(w.line, what);
                continue;
            }
            let attrs = self.resolved(&w.attrs);
            self.text += attrs.text();
            fits(w.line, self.text)?;
            let mut l = Link::new((self.shapes.len() + 1 + i) as u64, from, to);
            l.text = attrs.label.unwrap_or_default();
            l.color = attrs.stroke.unwrap_or(l.color);
            l.width = attrs.width.unwrap_or(l.width);
            l.dashed = attrs.dashed.unwrap_or(false);
            l.font.size = attrs.font.unwrap_or(l.font.size);
            l.font.ink = attrs.ink.unwrap_or(l.font.ink);
            l.font.bold = attrs.bold.unwrap_or(l.font.bold);
            let mut on = w.arrows;
            for (i, arrow) in attrs.arrows.into_iter().enumerate() {
                if on[i] {
                    let filled = arrow.filled;
                    (on[i], l.heads[i]) = match arrow.shape.as_deref() {
                        Some("none") => (false, Head::Auto),
                        Some("diamond") if filled == Some(true) => (true, Head::FilledDiamond),
                        Some("diamond") => (true, Head::Diamond),
                        Some("cross") => (true, Head::Cross),
                        Some("cf-one") => (true, Head::ZeroOrOne),
                        Some("cf-one-required") => (true, Head::One),
                        Some("cf-many") => (true, Head::ZeroOrMany),
                        Some("cf-many-required") => (true, Head::OneOrMany),
                        Some("circle" | "box" | "arrow") => (true, Head::Auto),
                        _ if filled == Some(false) => (true, Head::Triangle),
                        _ => (true, Head::Auto),
                    };
                }
                l.end_labels[i] = arrow.label.unwrap_or_default();
            }
            [l.start_arrow, l.arrow] = [0, 1].map(|i| on[i] && l.heads[i] == Head::Auto);
            sheet.links.push(l);
        }
        let dir = self.dir.unwrap_or(Direction::TopDown);
        Ok(finish(sheet, dir, self.notes))
    }
}

/// Is this a property that only changes the look? Gives its name.
fn left_out(words: &[String]) -> Option<String> {
    let first = words.first()?.as_str();
    let words_left_out = matches!(
        first,
        "icon"
            | "tooltip"
            | "link"
            | "annotation"
            | "near"
            | "top"
            | "left"
            | "layout"
            | "elk-layer-constraint"
            | "vertical-gap"
            | "horizontal-gap"
            | "direction"
    ) || first.starts_with("grid-");
    let look = |s: &str| {
        matches!(
            s,
            "opacity"
                | "shadow"
                | "3d"
                | "multiple"
                | "double-border"
                | "animated"
                | "fill-pattern"
                | "font"
                | "underline"
                | "text-transform"
        )
    };
    let second = words.get(1).map(String::as_str);
    let left_out = words_left_out
        || matches!(first, "label" | "shape") && second.is_some()
        || first == "style" && second.is_some_and(look)
        || first.ends_with("-arrowhead")
            && second == Some("style")
            && words.get(2).is_some_and(|w| w != "filled");
    left_out.then(|| match words_left_out {
        true => first.to_string(),
        false => words.join("."),
    })
}

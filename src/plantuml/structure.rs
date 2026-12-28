//! PlantUML diagrams made of shapes and connections: classes and objects, and
//! components, deployments and use cases.

use super::syntax::*;
use crate::{
    layout::Direction,
    mermaid::class_box,
    model::{Head, Kind, Link, Sheet, COLORS},
    text_import::{fit, shape, Import, MAX_ITEMS, MAX_TEXT},
};
use std::collections::{HashMap, HashSet};

/// Keywords of a class box, and how its kind is written above the name.
const CLASSES: [(&str, &str); 14] = [
    ("class", ""),
    ("entity", ""),
    ("object", ""),
    ("abstract", "abstract"),
    ("interface", "interface"),
    ("enum", "enumeration"),
    ("annotation", "annotation"),
    ("exception", "exception"),
    ("metaclass", "metaclass"),
    ("protocol", "protocol"),
    ("record", "record"),
    ("dataclass", "dataclass"),
    ("stereotype", "stereotype"),
    ("struct", "struct"),
];

fn shape_of(word: &str) -> Option<Kind> {
    Some(match word {
        "component" | "rectangle" | "agent" | "card" | "node" | "folder" | "frame" | "package"
        | "process" | "action" | "collections" => Kind::Process,
        "artifact" | "file" => Kind::Document,
        "database" | "storage" | "queue" | "stack" => Kind::Store,
        "actor" | "person" => Kind::Actor,
        "usecase" | "interface" | "circle" | "boundary" | "control" | "entity" | "port"
        | "portin" | "portout" => Kind::Ellipse,
        "cloud" => Kind::Cloud,
        "hexagon" => Kind::Hexagon,
        "label" => Kind::Text,
        _ => return None,
    })
}

const ROOT: usize = 0;

#[derive(Default)]
struct Item {
    name: String,
    parent: usize,
    depth: usize,
    /// Length of the names from the outermost package on.
    path: usize,
    kind: Option<Kind>,
    text: String,
    /// `<<interface>>` lines above the name of a class.
    above: Vec<String>,
    members: Vec<String>,
    marks: Marks,
    inside: HashMap<String, usize>,
}

struct Wire {
    line: usize,
    ends: [usize; 2],
    heads: [Tip; 2],
    text: String,
    end_labels: [String; 2],
    dashed: bool,
    style: LineStyle,
}

/// An end of a connection.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tip {
    None,
    Head(Head),
    /// Known, and drawn without a mark.
    Plain,
}

struct Doc {
    src: Source,
    /// Classes rather than components.
    classes: bool,
    /// `allowmixing`: both kinds of shapes in a class diagram.
    mixed: bool,
    separator: Option<String>,
    /// The first one stands for the page.
    items: Vec<Item>,
    by_name: HashMap<String, Vec<usize>>,
    wires: Vec<Wire>,
    /// Open containers with the line of their `{`.
    open: Vec<(usize, usize)>,
    /// What a `note left` without a name is about.
    last: Option<usize>,
    dir: Direction,
    /// Bytes of the paths so far.
    paths: usize,
}

pub(super) fn read(src: Source, classes: bool) -> Res<Import> {
    let mut d = Doc {
        src,
        classes,
        mixed: false,
        separator: classes.then(|| ".".to_string()),
        items: vec![Item::default()],
        by_name: HashMap::new(),
        wires: vec![],
        open: vec![],
        last: None,
        dir: Direction::TopDown,
        paths: 0,
    };
    while let Some((line, text)) = d.src.next(|text| classes && is_class_line(text))? {
        d.statement(line, &text)?;
        if d.items.len() + d.wires.len() > MAX_ITEMS {
            return super::too_many(line);
        }
    }
    if let Some((_, line)) = d.open.last() {
        return refuse(*line, "this `{` has no `}`");
    }
    d.build()
}

/// A name with the brackets around it taken off.
struct Term<'a> {
    text: &'a str,
    /// The shape its brackets stand for.
    kind: Option<Kind>,
    quoted: bool,
}
impl Term<'_> {
    fn bracketed(&self) -> bool {
        self.quoted || self.kind.is_some()
    }
}

impl Doc {
    fn here(&self) -> usize {
        self.open.last().map_or(ROOT, |o| o.0)
    }

    /// `[A]`, `(A)`, `:A:`, `() A`, `"A"` or, with `bare`, what `bare` finds.
    fn term<'a>(
        &self,
        text: &'a str,
        bare: fn(&str) -> Option<(&str, &str)>,
    ) -> Option<(Term<'a>, &'a str)> {
        let term = |text, kind, quoted| Term { text, kind, quoted };
        if let Some(rest) = text.strip_prefix("()") {
            let rest = rest.trim_start();
            let (name, after) = name(rest)?;
            return Some((term(name, Some(Kind::Ellipse), false), after));
        }
        if let Some((name, after)) = quoted(text) {
            return (!name.trim().is_empty()).then(|| (term(name, None, true), after));
        }
        let (close, kind) = match text.chars().next()? {
            '[' => (']', Kind::Process),
            '(' => (')', Kind::Ellipse),
            ':' => (':', Kind::Actor),
            _ => return bare(text).map(|(name, after)| (term(name, None, false), after)),
        };
        if self.classes && !self.mixed {
            return None;
        }
        let (name, after) = text[1..].split_once(close)?;
        let name = name.trim();
        // `(*)` and `[*]` are the ends of other diagrams.
        if name.is_empty() || name == "*" {
            return None;
        }
        // `:A:/` and `(A)/` are the same in a business model.
        let after = after.strip_prefix('/').unwrap_or(after);
        Some((term(name, Some(kind), false), after.trim_start()))
    }

    fn unique_named(&self, name: &str) -> Option<usize> {
        match self.by_name.get(name).map(Vec::as_slice) {
            Some([one]) => Some(*one),
            _ => None,
        }
    }

    fn child(&mut self, parent: usize, name: &str, line: usize) -> Res<usize> {
        if let Some(&found) = self.items[parent].inside.get(name) {
            return Ok(found);
        }
        let depth = self.items[parent].depth + 1;
        if depth > MAX_DEPTH {
            let what = format!("containers are nested more than {MAX_DEPTH} deep");
            return refuse(line, what);
        }
        if self.items.len() > MAX_ITEMS {
            return super::too_many(line);
        }
        let path = match self.classes {
            true => self.items[parent].path + name.len() + 1,
            false => name.len(),
        };
        self.paths += path;
        if self.paths > MAX_TEXT {
            return refuse(line, "the names are too long");
        }
        let id = self.items.len();
        self.items.push(Item {
            name: name.to_string(),
            parent,
            depth,
            path,
            text: plain(name),
            ..Default::default()
        });
        self.items[parent].inside.insert(name.to_string(), id);
        self.by_name.entry(name.to_string()).or_default().push(id);
        Ok(id)
    }

    /// The shape with a name, added when there is none. `declared` is for a line
    /// that says what the shape is; other lines may mean one in another package.
    fn find(&mut self, term: &Term, declared: bool, line: usize) -> Res<usize> {
        let mut here = self.here();
        let separator = self.separator.clone().filter(|_| !term.quoted);
        let id = match separator {
            // Names are the same everywhere among components.
            None if !self.classes => match self.by_name.get(term.text) {
                Some(found) => found[0],
                None => self.child(here, term.text, line)?,
            },
            Some(sep) if term.text.contains(&sep) => {
                let mut parts = term.text.split(&sep).filter(|p| !p.is_empty()).peekable();
                let first = parts.peek().copied().unwrap_or("");
                if self.items[ROOT].inside.contains_key(first) || term.text.starts_with(&sep) {
                    here = ROOT;
                }
                while let Some(part) = parts.next() {
                    here = self.child(here, part, line)?;
                    if parts.peek().is_some() {
                        self.items[here].kind = Some(Kind::Container);
                    }
                }
                here
            }
            _ => match self.unique_named(term.text).filter(|_| !declared) {
                Some(found) => found,
                None => self.child(here, term.text, line)?,
            },
        };
        if id == ROOT {
            return unknown(line, term.text);
        }
        if self.items[id].kind.is_none() {
            self.items[id].kind = term.kind;
        }
        Ok(id)
    }

    fn statement(&mut self, line: usize, text: &str) -> Res<()> {
        if text == "}" {
            return match self.open.pop() {
                Some(_) => Ok(()),
                None => unknown(line, text),
            };
        }
        let (first, rest) = first_word(text);
        let word = first.to_ascii_lowercase();
        let squeezed: String = match text.len() < 60 {
            true => text.to_ascii_lowercase().split_whitespace().collect(),
            false => String::new(),
        };
        match squeezed.as_str() {
            "lefttorightdirection" => self.dir = Direction::LeftRight,
            "toptobottomdirection" => self.dir = Direction::TopDown,
            "allowmixing" | "allow_mixing" => self.mixed = true,
            "together{" => return self.enter(self.here(), line),
            "newpage" => return refuse(line, "`newpage` is not supported here"),
            _ => return self.other(line, text, &word, rest),
        }
        Ok(())
    }

    fn enter(&mut self, id: usize, line: usize) -> Res<()> {
        if self.open.len() == MAX_DEPTH {
            let what = format!("containers are nested more than {MAX_DEPTH} deep");
            return refuse(line, what);
        }
        self.open.push((id, line));
        Ok(())
    }

    fn other(&mut self, line: usize, text: &str, word: &str, rest: &str) -> Res<()> {
        // A shape can have the name of a command.
        let used = first_word(text).0.len();
        let named = arrow_ahead(rest)
            || self.classes && rest.starts_with(':')
            || text[used..].starts_with('.');
        if named || word.is_empty() {
            return self.connect(line, text);
        }
        if word == "note" {
            return self.remark(line, text, rest);
        }
        if word == "set" {
            let (what, value) = first_word(rest);
            if ["separator", "namespaceSeparator"].contains(&what) && !value.is_empty() {
                self.separator = (value != "none").then(|| value.to_string());
                return Ok(());
            }
        }
        if self.classes {
            if matches!(word, "map" | "json") {
                return refuse(line, format!("a `{word}` box is not supported"));
            }
            if matches!(word, "package" | "namespace") {
                return self.container(line, text, rest);
            }
            if let Some((_, above)) = CLASSES.iter().find(|c| c.0 == word) {
                let rest = match word {
                    "abstract" => after(rest, "class").unwrap_or(rest),
                    _ => rest,
                };
                return self.class(line, text, above, rest);
            }
            if let ("static", Some(rest)) = (word, after(rest, "class")) {
                return self.class(line, text, "static", rest);
            }
            if word == "circle" {
                return self.component(line, text, Kind::Ellipse, rest);
            }
        }
        if !self.classes || self.mixed {
            if let Some(kind) = shape_of(word) {
                return self.component(line, text, kind, rest);
            }
        }
        self.connect(line, text)
    }

    /// `Name`, `"Label" as Name` or `Name as "Label"`: the shape, and the rest.
    fn declared<'a>(&mut self, line: usize, text: &'a str) -> Res<Option<(usize, &'a str)>> {
        fn bare(text: &str) -> Option<(&str, &str)> {
            let end = text.find(|c: char| c.is_whitespace() || "{<#\"[(".contains(c));
            let (name, rest) = text.split_at(end.unwrap_or(text.len()));
            (!name.is_empty()).then(|| (name, rest.trim_start()))
        }
        let Some((first, rest)) = self.term(text, bare) else {
            return Ok(None);
        };
        // `List<T>`
        let generic = |rest: &'a str| {
            let inside = rest.strip_prefix('<').filter(|r| !r.starts_with('<'))?;
            let mut depth = 1;
            let end = inside.find(|c| {
                depth += i32::from(c == '<') - i32::from(c == '>');
                depth == 0
            })?;
            let (type_, after) = (&rest[..end + 2], &rest[end + 2..]);
            Some((type_, after.trim_start()))
        };
        let (type_, rest) = generic(rest).unwrap_or(("", rest));
        let mut rest = rest;
        // A stereotype can stand before `as`.
        let mut marks = Marks::default();
        if rest.starts_with("<<") {
            rest = marks.take(rest, line, &mut self.src.notes);
        }
        let Some((second, after_name)) = after(rest, "as").and_then(|r| self.term(r, bare)) else {
            let id = self.find(&first, true, line)?;
            if first.kind.is_some() {
                self.items[id].kind = first.kind;
            }
            if !type_.is_empty() {
                self.items[id].text = format!("{}{type_}", plain(first.text));
            }
            self.mark(id, marks);
            return Ok(Some((id, rest)));
        };
        let (key, label) = match second.bracketed() && !first.bracketed() {
            true => (&first, &second),
            false => (&second, &first),
        };
        let kind = label.kind.or(key.kind);
        let id = self.find(key, true, line)?;
        let item = &mut self.items[id];
        item.text = format!("{}{type_}", plain(label.text));
        item.kind = kind.or(item.kind);
        self.mark(id, marks);
        Ok(Some((id, after_name)))
    }
    fn mark(&mut self, id: usize, marks: Marks) {
        let own = &mut self.items[id].marks;
        own.stereotypes.extend(marks.stereotypes);
        own.fill = marks.fill.or(own.fill);
        own.stroke = marks.stroke.or(own.stroke);
        own.ink = marks.ink.or(own.ink);
        own.dashed |= marks.dashed;
    }
    fn marks<'a>(&mut self, id: usize, text: &'a str, line: usize) -> &'a str {
        let mut marks = Marks::default();
        let rest = marks.take(text, line, &mut self.src.notes);
        self.mark(id, marks);
        rest
    }
    /// The same for a shape that has no place for a stereotype.
    fn plain_marks<'a>(&mut self, id: usize, text: &'a str, line: usize) -> &'a str {
        let rest = self.marks(id, text, line);
        if !std::mem::take(&mut self.items[id].marks.stereotypes).is_empty() {
            self.src.notes.add(line, "a stereotype is left out");
        }
        rest
    }

    fn container(&mut self, line: usize, text: &str, rest: &str) -> Res<()> {
        let empty = rest == "{" || rest == "{}";
        let (id, rest) = match empty {
            true => {
                let name = format!("package {}", self.items.len());
                let id = self.child(self.here(), &name, line)?;
                self.items[id].text.clear();
                (id, rest)
            }
            false => match self.declared(line, rest)? {
                Some(found) => found,
                None => return unknown(line, text),
            },
        };
        let rest = self.plain_marks(id, rest, line);
        self.items[id].kind = Some(Kind::Container);
        match rest.replace(' ', "").as_str() {
            "{" => self.enter(id, line),
            "" | "{}" => Ok(()),
            _ => unknown(line, text),
        }
    }

    fn component(&mut self, line: usize, text: &str, kind: Kind, rest: &str) -> Res<()> {
        // A label in quotes can go over several lines.
        let mut joined = String::new();
        if text.matches('"').count() % 2 == 1 {
            joined = format!("{rest}\n{}\"", self.src.text_until(line, '"')?);
        }
        let rest = if joined.is_empty() { rest } else { &joined };
        if rest == "{" {
            return self.container(line, text, rest);
        }
        let Some((id, rest)) = self.declared(line, rest)? else {
            return unknown(line, text);
        };
        let rest = self.plain_marks(id, rest, line);
        let own = &mut self.items[id].kind;
        // The brackets of `usecase (A)` have said it; a container stays one.
        if !matches!(own, Some(Kind::Ellipse | Kind::Actor | Kind::Container)) {
            *own = Some(kind);
        }
        self.last = Some(id);
        match rest.replace(' ', "").as_str() {
            "" => Ok(()),
            "{" | "{}" => {
                self.items[id].kind = Some(Kind::Container);
                match rest.ends_with('{') {
                    true => self.enter(id, line),
                    false => Ok(()),
                }
            }
            "[" => {
                self.items[id].text = plain(&self.src.text_until(line, ']')?);
                Ok(())
            }
            _ => unknown(line, text),
        }
    }

    fn class(&mut self, line: usize, text: &str, above: &str, rest: &str) -> Res<()> {
        let Some((id, rest)) = self.declared(line, rest)? else {
            return unknown(line, text);
        };
        self.last = Some(id);
        if self.items[id].kind != Some(Kind::Container) {
            self.items[id].kind = Some(Kind::Class);
        }
        if !above.is_empty() && self.items[id].above.is_empty() {
            self.items[id].above.push(above.to_string());
        }
        let mut rest = self.marks(id, rest, line);
        for (word, dashed) in [("extends", false), ("implements", true)] {
            let Some(mut names) = after(rest, word) else {
                continue;
            };
            loop {
                let Some((parent, mut after)) = self.term(names, name) else {
                    return unknown(line, text);
                };
                let parent = self.find(&parent, false, line)?;
                if after.starts_with('<') && !after.starts_with("<<") {
                    after = skip_type(after);
                }
                self.wires.push(Wire {
                    line,
                    ends: [parent, id],
                    heads: [Tip::Head(Head::Triangle), Tip::None],
                    text: String::new(),
                    end_labels: Default::default(),
                    dashed,
                    style: LineStyle::default(),
                });
                match after.strip_prefix(',') {
                    Some(more) => names = more.trim_start(),
                    None => {
                        rest = self.marks(id, after, line);
                        break;
                    }
                }
            }
        }
        let Some(body) = rest.strip_prefix('{') else {
            return match rest {
                "" => Ok(()),
                _ => unknown(line, text),
            };
        };
        match body.trim() {
            "" => {
                for (line, text) in self.src.numbered_block(line, &["}"])? {
                    self.member(id, &text, line);
                }
            }
            one => match one.strip_suffix('}') {
                Some(one) => self.member(id, one, line),
                None => return unknown(line, text),
            },
        }
        Ok(())
    }

    fn member(&mut self, id: usize, text: &str, line: usize) {
        let mut text = text.trim().to_string();
        let is_rule = ["--", "..", "==", "__"].iter().any(|r| text.starts_with(r));
        if is_rule {
            self.src
                .notes
                .add(line, "a line between members is left out");
            let title = plain(text.trim_matches(['-', '.', '=', '_', ' ']));
            if title.is_empty() {
                return;
            }
            text = title;
        }
        for word in [
            "{field}",
            "{method}",
            "{static}",
            "{classifier}",
            "{abstract}",
        ] {
            if text.contains(word) {
                text = text.replace(&format!("{word} "), "").replace(word, "");
            }
        }
        let text = plain(&text).replace('\n', " ");
        if !text.is_empty() {
            self.items[id].members.push(text);
        }
    }

    fn remark(&mut self, line: usize, text: &str, rest: &str) -> Res<()> {
        let ends = ["endnote"];
        // `note "text" as N` and `note as N`
        if let Some((body, more)) = quoted(rest) {
            let Some((name, more)) = after(more, "as").and_then(name) else {
                return unknown(line, text);
            };
            let id = self.add_note(name, plain(body), line)?;
            return match self.plain_marks(id, more, line) {
                "" => Ok(()),
                _ => unknown(line, text),
            };
        }
        if let Some((name, more)) = after(rest, "as").and_then(name) {
            let id = self.add_note(name, String::new(), line)?;
            if !self.plain_marks(id, more, line).is_empty() {
                return unknown(line, text);
            }
            self.items[id].text = plain(&self.src.block(line, &ends)?.join("\n"));
            return Ok(());
        }
        let (side, mut rest) = first_word(rest);
        if !["left", "right", "top", "bottom", "on"].contains(&side) {
            return unknown(line, text);
        }
        let on_link = match side {
            "on" => after(rest, "link"),
            _ => after(rest, "on").and_then(|r| after(r, "link")),
        };
        let target = if let Some(more) = on_link {
            rest = more;
            None
        } else if let Some(of) = after(rest, "of") {
            let Some((target, more)) = self.term(of, name) else {
                return unknown(line, text);
            };
            let target = self.find(&target, false, line)?;
            rest = self.skip_member(more, line);
            Some(target)
        } else if self.last.is_some() {
            self.last
        } else {
            return unknown(line, text);
        };
        let mut marks = Marks::default();
        rest = marks.take(rest, line, &mut self.src.notes);
        let body = match rest.strip_prefix(':') {
            Some(body) => body.to_string(),
            None if rest.is_empty() => self.src.block(line, &ends)?.join("\n"),
            None if rest == "{" => self.src.block(line, &["}"])?.join("\n"),
            None => return unknown(line, text),
        };
        let Some(target) = target else {
            self.src
                .notes
                .add(line, "a note on a connection is left out");
            return Ok(());
        };
        let name = format!("note {}", self.items.len());
        let parent = self.items[target].parent;
        let id = self.child(parent, &name, line)?;
        self.items[id].kind = Some(Kind::Note);
        self.items[id].text = plain(&body);
        marks.stereotypes.clear();
        self.mark(id, marks);
        let ends = match side {
            "top" => [id, target],
            _ => [target, id],
        };
        self.wires.push(Wire {
            line,
            ends,
            heads: [Tip::None; 2],
            text: String::new(),
            end_labels: Default::default(),
            dashed: true,
            style: LineStyle::default(),
        });
        Ok(())
    }
    fn add_note(&mut self, name: &str, text: String, line: usize) -> Res<usize> {
        let term = Term {
            text: name,
            kind: None,
            quoted: true,
        };
        let id = self.find(&term, true, line)?;
        self.items[id].kind = Some(Kind::Note);
        self.items[id].text = text;
        Ok(id)
    }

    fn skip_member<'a>(&mut self, text: &'a str, line: usize) -> &'a str {
        let rest = skip_member(text);
        if rest.len() < text.len() {
            let what = "the member at the end of a connection is left out";
            self.src.notes.add(line, what);
        }
        rest
    }

    /// A connection, a shape in brackets, or `Class : member`.
    fn connect(&mut self, line: usize, text: &str) -> Res<()> {
        if self.classes && text.starts_with('(') && !text.starts_with("()") {
            let couple = text.split_once(')').map(|c| c.0);
            if couple.is_some_and(|c| c.contains(',')) {
                return refuse(line, "an association class `(A, B)` is not supported");
            }
        }
        let Some((first, after_first)) = self.term(text, name) else {
            return unknown(line, text);
        };
        // `Class::member`
        let mut rest = self.skip_member(after_first, line);
        let mut end_labels: [String; 2] = Default::default();
        if self.classes {
            rest = qualifier(rest, &mut end_labels[0]);
        }
        if let Some((label, after)) = quoted(rest) {
            add_label(&mut end_labels[0], label);
            rest = after;
        }
        let Some((link, target)) = arrow(rest, line, &mut self.src.notes) else {
            let member = rest.strip_prefix(':').filter(|_| rest == after_first);
            // `actor :Name:` is no member of a class `actor`.
            let known = shape_of(first.text).is_none() || self.by_name.contains_key(first.text);
            if let (true, Some(member)) = (self.classes && known, member) {
                let id = self.find(&first, false, line)?;
                self.member(id, member, line);
                return Ok(());
            }
            // `[A]`, `(A) as B`, `:A: <<x>>`
            if first.kind.is_some() {
                let Some((id, rest)) = self.declared(line, text)? else {
                    return unknown(line, text);
                };
                self.last = Some(id);
                return match self.plain_marks(id, rest, line) {
                    "" => Ok(()),
                    _ => unknown(line, text),
                };
            }
            return unknown(line, text);
        };
        if link.interface {
            return refuse(line, "an interface on a connection is not supported");
        }
        let mut rest = target;
        if self.classes {
            if rest.starts_with('(') && !rest.starts_with("()") && rest.contains(',') {
                return refuse(line, "an association class `(A, B)` is not supported");
            }
            rest = qualifier(rest, &mut end_labels[1]);
        }
        // In `A -- "1" B` the text is a label, in `A -- "B"` the name.
        let label = quoted(rest).filter(|(_, r)| self.term(r, name).is_some() && !is_label(r));
        if let Some((label, after)) = label {
            add_label(&mut end_labels[1], label);
            rest = after;
        }
        let Some((second, rest)) = self.term(rest, name) else {
            return unknown(line, text);
        };
        let mut marks = Marks::default();
        let rest = self.skip_member(rest, line);
        let rest = marks.take(rest, line, &mut self.src.notes);
        if !rest.is_empty() && !rest.starts_with(':') {
            return unknown(line, text);
        }
        if !marks.stereotypes.is_empty() {
            self.src.notes.add(line, "a stereotype is left out");
        }
        let from = self.find(&first, false, line)?;
        let to = self.find(&second, false, line)?;
        if link.style.hidden {
            self.src.notes.add(line, "a hidden connection is left out");
            return Ok(());
        }
        // `has >` says how to read the label.
        let label = rest.strip_prefix(':').unwrap_or("").trim();
        let label = label.strip_suffix(" >").or(label.strip_suffix(" <"));
        let label = label.unwrap_or(rest.strip_prefix(':').unwrap_or("").trim());
        let label = label
            .strip_prefix("> ")
            .or(label.strip_prefix("< "))
            .unwrap_or(label);
        let mut style = link.style;
        style.color = marks.fill.or(style.color);
        self.wires.push(Wire {
            line,
            ends: [from, to],
            heads: link.heads,
            text: plain(label),
            end_labels,
            dashed: link.dashed,
            style,
        });
        Ok(())
    }

    fn build(mut self) -> Res<Import> {
        if self.items.len() == 1 {
            return super::nothing();
        }
        let mut sheet = Sheet::blank("PlantUML Diagram");
        let mut keys = HashSet::new();
        let mut paths = vec![String::new(); self.items.len()];
        for id in 1..self.items.len() {
            let has_children = !self.items[id].inside.is_empty();
            let i = &self.items[id];
            let kind = match i.kind {
                _ if has_children => Kind::Container,
                Some(kind) => kind,
                None if self.classes => Kind::Class,
                None => Kind::Process,
            };
            let path = match (i.parent, self.classes) {
                (ROOT, _) | (_, false) => i.name.clone(),
                (parent, true) => format!("{}.{}", paths[parent], i.name),
            };
            let key = super::unique(&mut keys, &path);
            paths[id] = key.clone();
            let mut n = shape(id as u64 + 1, kind, &key, &i.text);
            n.parent = (i.parent != ROOT).then_some(i.parent as u64 + 1);
            if kind == Kind::Note {
                n.bold = false;
                (n.fill, n.stroke) = COLORS[5];
            }
            super::paint_node(&mut n, &i.marks);
            if kind == Kind::Class {
                let above = i.above.iter().chain(&i.marks.stereotypes);
                let above: String = above.map(|s| format!("<<{s}>>\n")).collect();
                n.text = format!("{above}{}", i.text.replace('\n', " "));
                class_box(&mut n, &i.members);
            } else {
                if kind != Kind::Container {
                    fit(&mut n);
                }
            }
            sheet.nodes.push(n);
        }
        for (i, w) in self.wires.into_iter().enumerate() {
            let [from, to] = w.ends;
            if from == to {
                let what = "a connection from a shape to itself is left out";
                self.src.notes.add(w.line, what);
                continue;
            }
            let id = (self.items.len() + 1 + i) as u64;
            let mut l = Link::new(id, from as u64 + 1, to as u64 + 1);
            l.text = w.text;
            l.end_labels = w.end_labels;
            l.dashed = w.dashed || w.style.dashed;
            l.color = w.style.color.unwrap_or(l.color);
            l.width = w.style.width.unwrap_or(l.width);
            for (head, tip) in l.heads.iter_mut().zip(w.heads) {
                if let Tip::Head(h) = tip {
                    *head = h;
                }
            }
            [l.start_arrow, l.arrow] = w.heads.map(|t| t == Tip::Head(Head::Auto));
            sheet.links.push(l);
        }
        crate::layout::apply(&mut sheet, self.dir);
        Ok(super::done(sheet, self.src))
    }
}

/// Does a text go on after a name, rather than name something?
fn is_label(text: &str) -> bool {
    text.is_empty() || text.starts_with(':') && !text[1..].contains(':')
}

/// `<T, U<V>>` behind the name of a parent class.
fn skip_type(text: &str) -> &str {
    let mut depth = 0;
    let end = text.find(|c| {
        depth += i32::from(c == '<') - i32::from(c == '>');
        depth == 0
    });
    end.map_or(text, |end| text[end + 1..].trim_start())
}
/// `::member` behind the name of a class.
fn skip_member(text: &str) -> &str {
    let Some(member) = text.strip_prefix("::") else {
        return text;
    };
    match quoted(member) {
        Some((_, rest)) => rest,
        None => first_word(member).1,
    }
}
/// Put how many there are behind the `[id]` of an end.
fn add_label(label: &mut String, text: &str) {
    *label = format!("{label} {}", plain(text)).trim_start().to_string();
}

/// Is this a connection or a `Class : member`? In a class diagram these come before
/// commands such as `title`, so that a class can have the name of one.
fn is_class_line(text: &str) -> bool {
    let whole = || {
        let (_, rest) = name(text)?;
        if rest.starts_with(':') && !rest.starts_with("::") {
            return Some(());
        }
        let mut label = String::new();
        let mut notes = Default::default();
        let rest = qualifier(skip_member(rest), &mut label);
        let rest = quoted(rest).map_or(rest, |(_, rest)| rest);
        let (_, rest) = arrow(rest, 0, &mut notes)?;
        let rest = qualifier(rest, &mut label);
        let (_, after) = name(rest)?;
        // The first text in quotes is a label when a name follows.
        let after = match rest.starts_with('"') {
            true => name(after).map_or(after, |(_, rest)| rest),
            false => after,
        };
        let rest = Marks::default().take(skip_member(after), 0, &mut notes);
        (rest.is_empty() || rest.starts_with(':')).then_some(())
    };
    whole().is_some()
}

/// `[id]` between a class and its connection.
fn qualifier<'a>(text: &'a str, label: &mut String) -> &'a str {
    match text.strip_prefix('[').and_then(|t| t.split_once(']')) {
        Some((inside, rest)) => {
            *label = format!("[{}]", plain(inside));
            rest.trim_start()
        }
        None => text,
    }
}

struct Arrow {
    heads: [Tip; 2],
    dashed: bool,
    style: LineStyle,
    /// `-(0-` or `--()`: a circle that stands for an interface.
    interface: bool,
}

/// Is there a connection at the start of the text?
fn arrow_ahead(text: &str) -> bool {
    arrow(text, 0, &mut Default::default()).is_some()
}

/// Read a connection such as `*-[#red]left-|>` and give back what follows it.
fn arrow<'a>(
    text: &'a str,
    line: usize,
    notes: &mut crate::text_import::Notes,
) -> Option<(Arrow, &'a str)> {
    use Head::{Auto, Cross, Diamond, FilledDiamond, OneOrMany, Triangle, ZeroOrMany, ZeroOrOne};
    // Longer ones first. `None` is an interface.
    const STARTS: [(&str, Option<Tip>); 25] = [
        ("<|:", Some(Tip::Head(Triangle))),
        ("<||", Some(Tip::Head(Triangle))),
        ("<|", Some(Tip::Head(Triangle))),
        ("^", Some(Tip::Head(Triangle))),
        ("<<", Some(Tip::Head(Auto))),
        ("<_", Some(Tip::Head(Auto))),
        ("<", Some(Tip::Head(Auto))),
        ("*", Some(Tip::Head(FilledDiamond))),
        ("}o", Some(Tip::Head(ZeroOrMany))),
        ("}|", Some(Tip::Head(OneOrMany))),
        ("|o", Some(Tip::Head(ZeroOrOne))),
        ("||", Some(Tip::Head(Head::One))),
        ("o", Some(Tip::Head(Diamond))),
        ("x", Some(Tip::Head(Cross))),
        ("}", Some(Tip::Plain)),
        ("+", Some(Tip::Plain)),
        ("#", Some(Tip::Plain)),
        ("@", Some(Tip::Plain)),
        ("0)", None),
        ("()", None),
        (")", None),
        ("0", Some(Tip::Plain)),
        ("\\\\", Some(Tip::Head(Auto))),
        ("//", Some(Tip::Head(Auto))),
        ("", Some(Tip::None)),
    ];
    const ENDS: [(&str, Option<Tip>); 23] = [
        (":|>", Some(Tip::Head(Triangle))),
        ("||>", Some(Tip::Head(Triangle))),
        ("|>", Some(Tip::Head(Triangle))),
        ("^", Some(Tip::Head(Triangle))),
        (">>", Some(Tip::Head(Auto))),
        ("_>", Some(Tip::Head(Auto))),
        (">", Some(Tip::Head(Auto))),
        ("*", Some(Tip::Head(FilledDiamond))),
        ("o{", Some(Tip::Head(ZeroOrMany))),
        ("|{", Some(Tip::Head(OneOrMany))),
        ("o|", Some(Tip::Head(ZeroOrOne))),
        ("||", Some(Tip::Head(Head::One))),
        ("{", Some(Tip::Plain)),
        ("+", Some(Tip::Plain)),
        ("#", Some(Tip::Plain)),
        ("@", Some(Tip::Plain)),
        ("(0", None),
        ("()", None),
        ("o", Some(Tip::Head(Diamond))),
        ("x", Some(Tip::Head(Cross))),
        ("0", Some(Tip::Plain)),
        ("\\\\", Some(Tip::Head(Auto))),
        ("", Some(Tip::None)),
    ];
    let is_body = |c: char| matches!(c, '-' | '.' | '=' | '~');
    let body = |rest: &'a str| {
        let end = rest.trim_start_matches(is_body);
        (&rest[..rest.len() - end.len()], end)
    };
    let (mark, start) = STARTS
        .iter()
        .find(|(mark, _)| text.starts_with(mark) && text[mark.len()..].starts_with(is_body))?;
    let (one, mut rest) = body(&text[mark.len()..]);
    let mut style = LineStyle::default();
    let mut said = crate::text_import::Notes::default();
    rest = style.take(rest, line, &mut said);
    let goes_on = |r: &str| r.starts_with(|c| is_body(c) || c == '[' || c == '(' || c == '0');
    let directions = [
        "left", "right", "up", "down", "le", "ri", "do", "l", "r", "u", "d",
    ];
    let turn = directions
        .iter()
        .filter_map(|d| rest.strip_prefix(d))
        .find(|r| goes_on(r));
    if let Some(after) = turn {
        said.add(line, "the direction in an arrow is left out");
        rest = after;
    }
    let mut interface = start.is_none();
    for middle in ["(0)", "(0", "0)", "0"] {
        if let Some(after) = rest.strip_prefix(middle).filter(|r| r.starts_with(is_body)) {
            interface = true;
            rest = after;
            break;
        }
    }
    if rest.starts_with('[') {
        rest = style.take(rest, line, &mut said);
    }
    let (two, rest) = body(rest);
    let (mark, end) = ENDS.iter().find(|(mark, _)| {
        let word = matches!(*mark, "o" | "x" | "0");
        // `--order` goes to `order`.
        let joined = |r: &str| r.starts_with(|c: char| c.is_alphanumeric() || c == '_');
        rest.strip_prefix(mark)
            .is_some_and(|r| !(word && joined(r)))
    })?;
    interface |= end.is_none();
    let heads = [start.unwrap_or(Tip::None), end.unwrap_or(Tip::None)];
    if heads.contains(&Tip::Plain) {
        said.add(line, "the mark at the end of a line is left out");
    }
    notes.join(said);
    let drawn = format!("{one}{two}");
    if drawn.contains('=') {
        style.width = style.width.or(Some(3.));
    }
    let arrow = Arrow {
        heads,
        dashed: drawn.contains(['.', '~']),
        style,
        interface,
    };
    Some((arrow, rest[mark.len()..].trim_start()))
}

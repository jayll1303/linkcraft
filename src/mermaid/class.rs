//! Mermaid `classDiagram`.
//!
//! Each class becomes a [`Kind::Class`] box whose label holds any
//! `<<annotation>>` lines, then the class name, then one line per member.
//! Relations become links whose UML ends (hollow triangle, diamonds) are kept
//! in [`Link::heads`] and whose multiplicities (`"1" --> "*"`) are kept in
//! [`Link::end_labels`]. `namespace` blocks become containers.

use super::{
    assign_keys, class_box, clean_label, content_lines, decode_label, next_id, parse_direction,
    simplify_keys,
    source_map::{reference_kind, SourceMap, StmtKind},
    text_lines::is_description,
};
use crate::{
    layout::Direction,
    model::{Head, Id, Kind, Link, Node, Sheet},
};
use eframe::egui::pos2;
use std::collections::{HashMap, HashSet};

const RESERVED: &[&str] = &[
    "class",
    "classdiagram",
    "namespace",
    "note",
    "direction",
    "style",
    "classdef",
    "cssclass",
    "callback",
    "click",
    "link",
    "end",
];

pub(super) fn is_valid_key(k: &str) -> bool {
    let edge = |c: char| c == '-' || c == '.';
    valid_name(k)
        && !k.starts_with(|c: char| c.is_ascii_digit() || edge(c))
        && !k.ends_with(edge)
        // Either would read as a relation line.
        && !k.contains("--")
        && !k.contains("..")
        && !RESERVED.contains(&k.to_ascii_lowercase().as_str())
}

#[derive(Default)]
struct Classes {
    by_key: HashMap<String, Id>,
    /// Classes with a name in backticks, which can hold anything.
    quoted: HashSet<Id>,
    annotations: HashMap<Id, Vec<String>>,
    members: HashMap<Id, Vec<String>>,
}

impl Classes {
    fn upsert(&mut self, sheet: &mut Sheet, expr: &str, parent: Option<Id>) -> Option<Id> {
        let (key, title) = parse_class_name(expr)?;
        let quoted = expr.trim_start().starts_with('`');
        if let Some(&id) = self.by_key.get(&key) {
            if quoted {
                self.quoted.insert(id);
            }
            if let Some(n) = sheet.nodes.iter_mut().find(|n| n.id == id) {
                if let Some(t) = title {
                    n.text = t;
                }
                // A relation may name the class before its namespace declares it.
                n.parent = n.parent.or(parent);
            }
            return Some(id);
        }
        let id = next_id(sheet);
        let mut n = Node::new(id, Kind::Class, pos2(60., 60.), 1);
        n.text = title.unwrap_or_else(|| key.clone());
        n.bold = true;
        n.key = key.clone();
        n.parent = parent;
        sheet.nodes.push(n);
        self.by_key.insert(key, id);
        if quoted {
            self.quoted.insert(id);
        }
        Some(id)
    }
}

/// `(key, explicit title)` from `Name`, `Name~T~`, `Name["Title"]` or `Name:::css`,
/// where the name can also be written `` `Any name` ``.
fn parse_class_name(expr: &str) -> Option<(String, Option<String>)> {
    if let Some((name, rest)) = expr
        .trim()
        .strip_prefix('`')
        .and_then(|r| r.split_once('`'))
    {
        let rest = rest.split(":::").next().unwrap_or("").trim();
        let title = match rest.strip_prefix('[') {
            Some(title) => Some(decode_label(title.strip_suffix(']')?)),
            None if rest.is_empty() => None,
            None if rest.starts_with('~') => Some(format!("{name}{rest}")),
            None => return None,
        };
        return (!name.trim().is_empty()).then(|| (name.to_string(), title));
    }
    let expr = expr.split(":::").next().unwrap_or(expr).trim();
    if let Some((key, rest)) = expr.split_once('[') {
        let title = decode_label(rest.trim().strip_suffix(']')?);
        let key = key.trim();
        return valid_name(key).then(|| (key.to_string(), Some(title)));
    }
    if let Some((key, _)) = expr.split_once('~') {
        let key = key.trim();
        return valid_name(key).then(|| (key.to_string(), Some(expr.to_string())));
    }
    valid_name(expr).then(|| (expr.to_string(), None))
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.')
}

/// The lines of a class diagram, with a body on one line (`class A { +run() }`)
/// taken apart into its opening, its member and its end.
fn statements(source: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut in_body = false;
    for line in content_lines(source) {
        let mut rest = line.trim_end_matches(';').trim();
        while !rest.is_empty() {
            let end = rest.find('}').map(|i| i + 1);
            let is_class = rest
                .get(..6)
                .is_some_and(|w| w.eq_ignore_ascii_case("class "));
            let mut cut = rest.len();
            if in_body {
                if let Some(end) = end {
                    in_body = false;
                    out.push(rest[..end - 1].trim());
                    out.push(&rest[end - 1..end]);
                    cut = end;
                } else {
                    out.push(rest);
                }
            } else if let Some(open) = body_start(rest).filter(|_| is_class) {
                match end
                    .filter(|end| rest[open + 1..].trim_start().starts_with('}') && *end > open)
                {
                    Some(end) => cut = end,
                    None => {
                        cut = open + 1;
                        in_body = true;
                    }
                }
                out.push(&rest[..cut]);
            } else {
                out.push(rest);
            }
            rest = rest[cut..].trim_start();
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// The `{` that opens a class body, outside names and labels.
fn body_start(line: &str) -> Option<usize> {
    let mut quote = None;
    line.char_indices().find_map(|(i, c)| {
        match quote {
            Some(q) if q == c => quote = None,
            None if c == '"' || c == '`' => quote = Some(c),
            None if c == '{' => return Some(i),
            _ => {}
        }
        None
    })
}

pub(super) fn parse(source: &str, map: &mut SourceMap) -> (Sheet, Direction) {
    let mut sheet = Sheet::blank("Mermaid Diagram");
    let mut dir = Direction::TopDown;
    let mut classes = Classes::default();
    let mut open: Option<Id> = None;
    let mut namespaces: Vec<Id> = Vec::new();

    for line in statements(source) {
        let lower = line.to_ascii_lowercase();
        let parent = namespaces.last().copied();
        if lower.starts_with("classdiagram") {
            map.push(line, parent, StmtKind::Header);
            continue;
        }
        if let Some(id) = open {
            let kind = if line == "}" {
                open = None;
                StmtKind::Close(id)
            } else {
                let list = if is_annotation(line) {
                    &mut classes.annotations
                } else {
                    &mut classes.members
                };
                list.entry(id).or_default().push(line.into());
                StmtKind::Member {
                    node: id,
                    text: map.span(line),
                }
            };
            map.push(line, parent, kind);
            continue;
        }
        if let Some(d) = parse_direction(line) {
            dir = d;
            map.push(line, parent, StmtKind::Direction);
            continue;
        }
        if [
            "style ",
            "classdef ",
            "cssclass ",
            "callback ",
            "click ",
            "link ",
            "note ",
            "note\t",
        ]
        .iter()
        .any(|p| lower.starts_with(p))
            || lower == "note"
            || is_description(line)
        {
            let kind = reference_kind(map, line).unwrap_or(StmtKind::Other);
            map.push(line, parent, kind);
            continue;
        }
        if line == "}" {
            let kind = namespaces.pop().map_or(StmtKind::Other, StmtKind::Close);
            map.push(line, parent, kind);
            continue;
        }
        if lower.starts_with("namespace ") {
            let name = line[10..].trim().trim_end_matches('{').trim();
            if !name.is_empty() {
                let id = next_id(&sheet);
                let mut ns = Node::new(id, Kind::Container, pos2(60., 60.), 1);
                ns.text = name.to_string();
                ns.bold = true;
                ns.key = name.to_string();
                ns.parent = parent;
                sheet.nodes.push(ns);
                namespaces.push(id);
                let mention = map.mention(id, line, name, None, None);
                map.push(line, parent, StmtKind::Open(mention));
            } else {
                map.push(line, parent, StmtKind::Other);
            }
            continue;
        }
        if lower.starts_with("class ") {
            let rest = line[6..].trim();
            let (decl, block) = match rest.strip_suffix('{') {
                Some(d) => (d.trim(), true),
                None => match rest.strip_suffix('}') {
                    // `class A { }` / `class A {}`: no members.
                    Some(d) => (d.trim_end().trim_end_matches('{').trim(), false),
                    None => (rest, false),
                },
            };
            let id = classes.upsert(&mut sheet, decl, parent);
            match id {
                Some(id) => map.push_decl(line, parent, id, decl, block),
                None => map.push(line, parent, StmtKind::Other),
            }
            if block {
                open = id;
            }
            continue;
        }
        if is_annotation_prefix(line) {
            let end = line.find(">>").map_or(line.len(), |i| i + 2);
            if let Some(id) = classes.upsert(&mut sheet, line[end..].trim(), parent) {
                classes
                    .annotations
                    .entry(id)
                    .or_default()
                    .push(line[..end].to_string());
                let text = map.span(&line[..end]);
                map.push(line, parent, StmtKind::Member { node: id, text });
            } else {
                map.push(line, parent, StmtKind::Other);
            }
            continue;
        }
        if let Some(rel) = parse_relation(line) {
            // A line that is only half understood names no class, so that taking
            // the class away does not leave a line that draws it again.
            if [rel.from, rel.to]
                .iter()
                .any(|name| parse_class_name(name).is_none())
            {
                map.push(line, parent, StmtKind::Other);
                continue;
            }
            let a = classes.upsert(&mut sheet, rel.from, parent);
            let b = classes.upsert(&mut sheet, rel.to, parent);
            if let (Some(a), Some(b)) = (a, b) {
                let mut id = None;
                if a != b {
                    let mut link = Link::new(next_id(&sheet), a, b);
                    id = Some(link.id);
                    link.text = rel.label;
                    link.dashed = rel.dashed;
                    link.start_arrow = rel.arrows[0];
                    link.arrow = rel.arrows[1];
                    link.heads = rel.heads;
                    link.end_labels = rel.ends;
                    sheet.links.push(link);
                }
                map.push_relation(
                    line,
                    parent,
                    [(a, rel.from), (b, rel.to)],
                    rel.op,
                    rel.raw_label,
                    id,
                );
            } else {
                map.push(line, parent, StmtKind::Other);
            }
            continue;
        }
        if let (name, Some(member)) = split_outside_quotes(line, ':') {
            // `Animal : +int age`
            if let Some(id) = classes.upsert(&mut sheet, name.trim(), parent) {
                let member = member.trim();
                if member.is_empty() {
                    map.push_decl(line, parent, id, name.trim(), false);
                } else {
                    classes.members.entry(id).or_default().push(member.into());
                    let text = map.span(member);
                    map.push(line, parent, StmtKind::Member { node: id, text });
                }
            } else {
                map.push(line, parent, StmtKind::Other);
            }
            continue;
        }
        match classes.upsert(&mut sheet, line, parent) {
            Some(id) => map.push_decl(line, parent, id, line, false),
            None => map.push(line, parent, StmtKind::Other),
        }
    }

    let keeps = |n: &Node| !classes.quoted.contains(&n.id) || is_valid_key(&n.key);
    simplify_keys(&mut sheet, &keeps, is_valid_key, "class");
    for n in sheet.nodes.iter_mut().filter(|n| n.kind == Kind::Class) {
        if let Some(notes) = classes.annotations.remove(&n.id) {
            n.text = format!("{}\n{}", notes.join("\n"), n.text);
        }
        let members = classes.members.remove(&n.id).unwrap_or_default();
        class_box(n, &members);
    }
    sheet.ensure_parent_order();
    (sheet, dir)
}

fn is_annotation(line: &str) -> bool {
    line.starts_with("<<") && line.ends_with(">>")
}

fn is_annotation_prefix(line: &str) -> bool {
    line.starts_with("<<") && line.contains(">>") && !line.ends_with(">>")
}

struct Relation<'a> {
    from: &'a str,
    to: &'a str,
    /// Everything between the two names: multiplicities and operator.
    op: &'a str,
    raw_label: Option<&'a str>,
    heads: [Head; 2],
    arrows: [bool; 2],
    dashed: bool,
    label: String,
    ends: [String; 2],
}

/// `A "1" <|-- "*" B : label`, every part but the two names optional.
fn parse_relation(line: &str) -> Option<Relation<'_>> {
    let (left, label) = split_outside_quotes(line, ':');
    let bytes = left.as_bytes();
    let mut quoted = false;
    let mut at = None;
    for i in 0..bytes.len().saturating_sub(1) {
        match bytes[i] {
            b'"' | b'`' => quoted = !quoted,
            b'-' | b'.' if !quoted && bytes[i + 1] == bytes[i] => {
                at = Some(i);
                break;
            }
            _ => {}
        }
    }
    let at = at?;
    let dashed = bytes[at] == b'.';
    let (mut before, mut after) = (&left[..at], &left[at + 2..]);
    let boundary = |c: Option<char>| c.is_none_or(|c| c.is_whitespace() || c == '"');

    let mut heads = [Head::Auto; 2];
    let mut arrows = [false; 2];
    if let Some(b) = before.strip_suffix("<|") {
        heads[0] = Head::Triangle;
        before = b;
    } else if let Some(b) = before.strip_suffix('*') {
        heads[0] = Head::FilledDiamond;
        before = b;
    } else if let Some(b) = before.strip_suffix('<') {
        arrows[0] = true;
        before = b;
    } else if let Some(b) = before
        .strip_suffix('o')
        .filter(|b| boundary(b.chars().next_back()))
    {
        heads[0] = Head::Diamond;
        before = b;
    }
    if let Some(a) = after.strip_prefix("|>") {
        heads[1] = Head::Triangle;
        after = a;
    } else if let Some(a) = after.strip_prefix('*') {
        heads[1] = Head::FilledDiamond;
        after = a;
    } else if let Some(a) = after.strip_prefix('>') {
        arrows[1] = true;
        after = a;
    } else if let Some(a) = after
        .strip_prefix('o')
        .filter(|a| boundary(a.chars().next()))
    {
        heads[1] = Head::Diamond;
        after = a;
    }

    let (from, from_end) = trailing_quote(before.trim());
    let (to_end, to) = leading_quote(after.trim());
    let (from, to) = (from.trim(), to.trim());
    let one_name = |s: &str| !s.is_empty() && (s.starts_with('`') || !s.contains(' '));
    if !one_name(from) || !one_name(to) {
        return None;
    }
    Some(Relation {
        from,
        to,
        op: left[from.len()..left.len() - to.len()].trim(),
        raw_label: label,
        heads,
        arrows,
        dashed,
        label: label.map(decode_label).unwrap_or_default(),
        ends: [from_end.into(), to_end.into()],
    })
}

fn split_outside_quotes(line: &str, sep: char) -> (&str, Option<&str>) {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        if c == '"' || c == '`' {
            quoted = !quoted;
        } else if c == sep && !quoted {
            return (line[..i].trim(), Some(line[i + 1..].trim()));
        }
    }
    (line.trim(), None)
}

/// `A "1"` → (`A`, `1`).
fn trailing_quote(s: &str) -> (&str, &str) {
    if let Some(inner) = s.strip_suffix('"') {
        if let Some(open) = inner.rfind('"') {
            return (&inner[..open], &inner[open + 1..]);
        }
    }
    (s, "")
}

/// `"*" B` → (`*`, `B`).
fn leading_quote(s: &str) -> (&str, &str) {
    if let Some(inner) = s.strip_prefix('"') {
        if let Some(close) = inner.find('"') {
            return (&inner[..close], &inner[close + 1..]);
        }
    }
    ("", s)
}

fn end_text(s: &str) -> String {
    s.replace(['"', '\n'], " ").trim().to_string()
}

/// Write the `classDiagram` body; returns the key of every node written.
pub(super) fn encode(
    sheet: &Sheet,
    dir: Direction,
    order: &mut Vec<Id>,
    out: &mut String,
) -> HashMap<Id, String> {
    let keys = assign_keys(sheet, is_valid_key);
    out.push_str("classDiagram\n");
    out.push_str(match dir {
        Direction::LeftRight => "    direction LR\n",
        Direction::TopDown => "    direction TB\n",
    });
    let has_kids: HashSet<Id> = sheet.nodes.iter().filter_map(|n| n.parent).collect();
    let is_ns = |n: &Node| n.kind == Kind::Container || has_kids.contains(&n.id);
    // Mermaid namespaces do not nest: classes go into their outermost namespace.
    let outer = |n: &Node| {
        let mut ns = None;
        let mut cur = n.parent;
        let mut guard = 0;
        while let Some(p) = cur.and_then(|p| sheet.node(p)) {
            ns = Some(p.id);
            cur = p.parent;
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        ns
    };
    for n in &sheet.nodes {
        if n.parent.and_then(|p| sheet.node(p)).is_some() {
            continue;
        }
        if is_ns(n) {
            order.push(n.id);
            out.push_str(&format!("    namespace {} {{\n", keys[&n.id]));
            for c in sheet
                .nodes
                .iter()
                .filter(|c| !is_ns(c) && outer(c) == Some(n.id))
            {
                write_class(c, &keys[&c.id], "        ", order, out);
            }
            out.push_str("    }\n");
        } else {
            write_class(n, &keys[&n.id], "    ", order, out);
        }
    }
    // Relations join classes; a link to a namespace has no class-diagram form.
    let written: HashSet<Id> = order
        .iter()
        .copied()
        .filter(|&id| sheet.node(id).is_some_and(|n| !is_ns(n)))
        .collect();
    for l in &sheet.links {
        if l.from == l.to || !written.contains(&l.from) || !written.contains(&l.to) {
            continue;
        }
        out.push_str(&format!(
            "    {}\n",
            format_link(l, &keys[&l.from], &keys[&l.to])
        ));
    }
    keys
}

/// Operator with its multiplicities, e.g. `"1" --> "*"`.
pub(super) fn format_op(l: &Link) -> String {
    let start = match l.heads[0] {
        Head::Triangle => "<|",
        Head::FilledDiamond => "*",
        Head::Diamond => "o",
        _ if l.start_arrow => "<",
        _ => "",
    };
    let end = match l.heads[1] {
        Head::Triangle => "|>",
        Head::FilledDiamond => "*",
        Head::Diamond => "o",
        _ if l.arrow => ">",
        _ => "",
    };
    let mut op = format!("{start}{}{end}", if l.dashed { ".." } else { "--" });
    let [a, b] = [end_text(&l.end_labels[0]), end_text(&l.end_labels[1])];
    if !a.is_empty() {
        op = format!("\"{a}\" {op}");
    }
    if !b.is_empty() {
        op = format!("{op} \"{b}\"");
    }
    op
}

pub(super) fn format_link(l: &Link, a: &str, b: &str) -> String {
    let label = clean_label(&l.text);
    let label = if label.is_empty() {
        label
    } else {
        format!(" : {label}")
    };
    format!("{a} {} {b}{label}", format_op(l))
}

fn write_class(n: &Node, key: &str, indent: &str, order: &mut Vec<Id>, out: &mut String) {
    order.push(n.id);
    for line in class_lines(n, key) {
        out.push_str(&format!("{indent}{line}\n"));
    }
}

/// Declaration of a class, one string per line. `key` is written as it is, with its
/// backticks if it has them.
pub(super) fn class_lines(n: &Node, key: &str) -> Vec<String> {
    let mut lines = n.text.lines().map(str::trim).peekable();
    let mut notes = Vec::new();
    while let Some(l) = lines.next_if(|l| is_annotation(l)) {
        notes.push(l);
    }
    let title = lines.next().unwrap_or("");
    let members: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
    let generic = title.strip_prefix(key).is_some_and(|g| {
        g.len() > 2 && g.starts_with('~') && g.ends_with('~') && !g.contains([' ', '"'])
    });
    let head = if title == key.trim_matches('`') {
        format!("class {key}")
    } else if generic {
        format!("class {title}")
    } else {
        format!("class {key}[\"{}\"]", clean_label(title))
    };
    if notes.is_empty() && members.is_empty() {
        return vec![head];
    }
    let mut out = vec![format!("{head} {{")];
    out.extend(
        notes
            .into_iter()
            .chain(members)
            .map(|l| format!("    {}", l.replace(['{', '}'], ""))),
    );
    out.push("}".into());
    out
}

#[cfg(test)]
mod tests {
    use super::super::{decode, encode, encode_as, flavor_of, Flavor};
    use crate::{layout::validate_sheet, model::*};

    /// Based on the examples in the Mermaid class-diagram docs.
    const ANIMALS: &str = r#"classDiagram
    note "From Duck till Zebra"
    Animal <|-- Duck
    note for Duck "can fly\ncan swim"
    Animal <|-- Fish
    Animal <|-- Zebra
    Animal : +int age
    Animal : +String gender
    Animal: +isMammal()
    Animal: +mate()
    class Duck{
        +String beakColor
        +swim()
        +quack()
    }
    class Fish{
        -int sizeInFeet
        -canEat()
    }
    class Zebra{
        +bool is_wild
        +run()
    }
    %% annotations and generics
    class Shape~T~
    <<interface>> Shape
    class Bank["Bank of Rust"] {
        <<service>>
        +deposit(amount: Money) bool
    }
    Customer "1" --> "*" Ticket : buys
    Student "1" --o "1..*" Course
    Galaxy *-- Star : contains
    Plugin ..|> Shape
    Client ..> Bank : uses
    A -- B
    C .. D
    namespace Shop {
        class Cart
        class Item
    }
    Cart o-- Item
"#;

    fn node<'a>(s: &'a Sheet, key: &str) -> &'a Node {
        s.nodes.iter().find(|n| n.key == key).unwrap()
    }

    fn link<'a>(s: &'a Sheet, a: &str, b: &str) -> &'a Link {
        let (a, b) = (node(s, a).id, node(s, b).id);
        s.links.iter().find(|l| l.from == a && l.to == b).unwrap()
    }

    #[test]
    fn parses_members_annotations_relations_and_namespaces() {
        let s = decode(ANIMALS).unwrap();
        assert_eq!(
            node(&s, "Animal").text,
            "Animal\n+int age\n+String gender\n+isMammal()\n+mate()"
        );
        assert_eq!(
            node(&s, "Duck").text,
            "Duck\n+String beakColor\n+swim()\n+quack()"
        );
        assert_eq!(node(&s, "Shape").text, "<<interface>>\nShape~T~");
        assert_eq!(
            node(&s, "Bank").text,
            "<<service>>\nBank of Rust\n+deposit(amount: Money) bool"
        );
        let bank = class_layout(node(&s, "Bank")).unwrap();
        assert_eq!(bank.title, ["<<service>>", "Bank of Rust"]);
        assert_eq!(bank.methods, ["+deposit(amount: Money) bool"]);
        let animal = class_layout(node(&s, "Animal")).unwrap();
        assert_eq!(animal.attrs.len(), 2);
        assert_eq!(animal.methods.len(), 2);

        let inherit = link(&s, "Animal", "Duck");
        assert_eq!(inherit.heads, [Head::Triangle, Head::Auto]);
        assert!(!inherit.dashed && !inherit.arrow);
        let buys = link(&s, "Customer", "Ticket");
        assert_eq!(buys.heads, [Head::Auto; 2]);
        assert!(buys.arrow && !buys.start_arrow);
        assert_eq!(buys.end_labels, ["1".to_string(), "*".to_string()]);
        assert_eq!(buys.text, "buys");
        let course = link(&s, "Student", "Course");
        assert_eq!(course.heads, [Head::Auto, Head::Diamond]);
        assert_eq!(course.end_labels, ["1".to_string(), "1..*".to_string()]);
        assert_eq!(link(&s, "Galaxy", "Star").heads[0], Head::FilledDiamond);
        let plugin = link(&s, "Plugin", "Shape");
        assert_eq!(plugin.heads, [Head::Auto, Head::Triangle]);
        assert!(plugin.dashed);
        let uses = link(&s, "Client", "Bank");
        assert!(uses.dashed && uses.arrow);
        assert!(!link(&s, "A", "B").dashed && link(&s, "C", "D").dashed);
        assert_eq!(link(&s, "Cart", "Item").heads[0], Head::Diamond);

        let shop = node(&s, "Shop");
        assert_eq!(shop.kind, Kind::Container);
        assert_eq!(node(&s, "Cart").parent, Some(shop.id));
        assert_eq!(node(&s, "Item").parent, Some(shop.id));
        assert!(!s.nodes.iter().any(|n| n.text.contains("note")));
        assert!(validate_sheet(&s).overlapping_pairs.is_empty());
    }

    #[test]
    fn class_round_trip_keeps_members_relations_multiplicities_and_layout() {
        let s = decode(ANIMALS).unwrap();
        assert_eq!(flavor_of(&s), Flavor::Class);
        let text = encode(&s);
        assert!(text.starts_with("classDiagram\n"));
        assert!(text.contains("%% @type class\n"));
        assert!(text.contains("    class Shape~T~ {\n        <<interface>>\n    }\n"));
        assert!(text.contains("    class Bank[\"Bank of Rust\"] {\n"));
        assert!(text.contains("    Customer \"1\" --> \"*\" Ticket : buys\n"));
        assert!(text.contains("    Plugin ..|> Shape\n"));
        assert!(
            text.contains("    namespace Shop {\n        class Cart\n        class Item\n    }\n")
        );

        let back = decode(&text).unwrap();
        assert_eq!(back.nodes.len(), s.nodes.len());
        for n in &s.nodes {
            let b = node(&back, &n.key);
            assert_eq!((&b.text, b.kind), (&n.text, n.kind), "{}", n.key);
            assert!((b.rect.min - n.rect.min).length() < 0.11, "{}", n.key);
            assert!((b.rect.size() - n.rect.size()).length() < 0.11, "{}", n.key);
            let parent = |s: &Sheet, n: &Node| n.parent.map(|p| s.node(p).unwrap().key.clone());
            assert_eq!(parent(&back, b), parent(&s, n));
        }
        assert_eq!(back.links.len(), s.links.len());
        for (a, b) in s.links.iter().zip(&back.links) {
            assert_eq!(
                (
                    a.heads,
                    a.arrow,
                    a.start_arrow,
                    a.dashed,
                    &a.text,
                    &a.end_labels
                ),
                (
                    b.heads,
                    b.arrow,
                    b.start_arrow,
                    b.dashed,
                    &b.text,
                    &b.end_labels
                )
            );
        }
        assert_eq!(encode(&back), text, "re-encoding must be stable");
    }

    #[test]
    fn flowcharts_keep_their_flavor_and_can_be_forced() {
        let flow = decode("flowchart LR\n  A[Start] --> B{Ok?}").unwrap();
        assert_eq!(flavor_of(&flow), Flavor::Flowchart);
        assert!(encode(&flow).starts_with("flowchart LR\n"));
        assert!(!encode(&flow).contains("@type"));

        let classes = decode("classDiagram\n  Animal <|-- Duck").unwrap();
        let forced = encode_as(&classes, Flavor::Flowchart);
        assert!(forced.starts_with("flowchart"));
        let back = decode(&forced).unwrap();
        assert_eq!(back.nodes.len(), 2);
        // Flowcharts have no class box; the names survive, the members become label lines.
        assert_eq!(back.nodes[0].text, "Animal");
        assert_eq!(back.links.len(), 1);
    }

    #[test]
    fn layout_comment_picks_the_type_when_the_header_is_missing() {
        let s = decode("Animal <|-- Duck\n%% @type class").unwrap();
        assert_eq!(s.links[0].heads[0], Head::Triangle);
        let s = decode("A ||--o{ B : has\n%% @type er").unwrap();
        assert_eq!(s.links[0].heads, [Head::One, Head::ZeroOrMany]);
    }
}

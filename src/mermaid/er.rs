//! Mermaid `erDiagram`.
//!
//! Each entity becomes a [`Kind::Class`] box whose label holds the entity name
//! on the first line and one `name: type KEYS "comment"` line per attribute.
//! A relationship becomes a link with the two cardinalities in [`Link::heads`]
//! (drawn as crow's feet) and its label as link text; non-identifying (`..`)
//! relationships are dashed.

use super::{
    assign_keys, class_box, clean_label, content_lines, decode_label, next_id, parse_direction,
    source_map::{reference_kind, split_name, SourceMap, StmtKind},
};
use crate::{
    layout::Direction,
    model::{Head, Id, Kind, Link, Node, Sheet},
};
use std::collections::{HashMap, HashSet};

const RESERVED: &[&str] = &["erdiagram", "direction", "style", "classdef", "class", "to"];

pub(super) fn is_valid_key(k: &str) -> bool {
    k.chars().all(is_name_char)
        && k.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii())
        // `--` would read as a relationship line.
        && !k.contains("--")
        && !k.ends_with('-')
        && !RESERVED.contains(&k.to_ascii_lowercase().as_str())
}

/// What Mermaid takes in a name without quotes.
fn is_name_char(c: char) -> bool {
    match c.is_ascii() {
        true => c.is_ascii_alphanumeric() || c == '_' || c == '-',
        false => !c.is_whitespace() && !c.is_control(),
    }
}

/// `NAME` or `"NAME"` without its quotes.
pub(super) fn unquoted(name: &str) -> &str {
    let inner = name.strip_prefix('"').and_then(|r| r.strip_suffix('"'));
    inner.unwrap_or(name)
}

pub(super) fn parse(source: &str, map: &mut SourceMap) -> (Sheet, Direction) {
    let mut sheet = Sheet::blank("Mermaid Diagram");
    let mut dir = Direction::TopDown;
    let mut entities = Entities::default();
    let mut open: Option<Id> = None;

    for line in content_lines(source) {
        let line = line.trim_end_matches(';').trim();
        if line.is_empty() {
            continue;
        }
        if line.to_ascii_lowercase().starts_with("erdiagram") {
            map.push(line, None, StmtKind::Header);
            continue;
        }
        if let Some(id) = open {
            let kind = if line == "}" {
                open = None;
                StmtKind::Close(id)
            } else if let Some(attr) = parse_attribute(line) {
                entities.attrs.entry(id).or_default().push(attr);
                StmtKind::Member {
                    node: id,
                    text: map.span(line),
                }
            } else {
                StmtKind::Other
            };
            map.push(line, None, kind);
            continue;
        }
        if let Some(d) = parse_direction(line) {
            dir = d;
            map.push(line, None, StmtKind::Direction);
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if ["style ", "classdef ", "class "]
            .iter()
            .any(|p| lower.starts_with(p))
        {
            let kind = reference_kind(map, line).unwrap_or(StmtKind::Other);
            map.push(line, None, kind);
            continue;
        }
        if let Some(rel) = parse_relationship(line) {
            let a = entities.upsert(&mut sheet, rel.from);
            let b = entities.upsert(&mut sheet, rel.to);
            if let (Some(a), Some(b)) = (a, b) {
                let mut id = None;
                if a != b {
                    let mut link = Link::new(next_id(&sheet), a, b);
                    id = Some(link.id);
                    link.text = rel.label;
                    link.dashed = rel.dashed;
                    link.start_arrow = false;
                    link.arrow = false;
                    link.heads = rel.heads;
                    sheet.links.push(link);
                }
                map.push_relation(
                    line,
                    None,
                    [(a, rel.from), (b, rel.to)],
                    rel.op,
                    rel.raw_label,
                    id,
                );
            } else {
                map.push(line, None, StmtKind::Other);
            }
            continue;
        }
        if let Some(head) = line.strip_suffix('{') {
            open = entities.upsert(&mut sheet, head.trim());
            match open {
                Some(id) => map.push_decl(line, None, id, head.trim(), true),
                None => map.push(line, None, StmtKind::Other),
            }
            continue;
        }
        // `NAME { }` or `NAME {}`: an entity without attributes.
        let head = match line.strip_suffix('}') {
            Some(head) => head.trim_end().strip_suffix('{').map(str::trim),
            None => Some(line),
        };
        match head.and_then(|h| Some((entities.upsert(&mut sheet, h)?, h))) {
            Some((id, head)) => map.push_decl(line, None, id, head, false),
            None => map.push(line, None, StmtKind::Other),
        }
    }

    entities.name_nodes(&mut sheet);
    for n in &mut sheet.nodes {
        let attrs = entities.attrs.remove(&n.id).unwrap_or_default();
        class_box(n, &attrs);
    }
    (sheet, dir)
}

#[derive(Default)]
struct Entities {
    /// By name, without quotes.
    by_name: HashMap<String, Id>,
    /// Entities whose name is written without quotes somewhere.
    plain: HashSet<Id>,
    attrs: HashMap<Id, Vec<String>>,
}

impl Entities {
    /// Find or create the entity named by `expr` (`NAME`, `key[Label]`,
    /// `key["Label"]` or `"Quoted name"`). The label is kept on the node text.
    fn upsert(&mut self, sheet: &mut Sheet, expr: &str) -> Option<Id> {
        let (written, label) = parse_entity(expr)?;
        let name = unquoted(written);
        let plain = name == written;
        if let Some(&id) = self.by_name.get(name) {
            if plain {
                self.plain.insert(id);
            }
            if let (Some(label), Some(n)) = (label, sheet.nodes.iter_mut().find(|n| n.id == id)) {
                n.text = label;
            }
            return Some(id);
        }
        let id = next_id(sheet);
        let mut n = crate::model::Node::new(id, Kind::Class, eframe::egui::pos2(60., 60.), 1);
        n.text = label.unwrap_or_else(|| name.to_string());
        n.bold = true;
        n.key = name.to_string();
        sheet.nodes.push(n);
        self.by_name.insert(name.to_string(), id);
        if plain {
            self.plain.insert(id);
        }
        Some(id)
    }

    /// Keys stand in `%% @pos` and `style` lines, which take no quotes: a name that
    /// needs them gets a key without spaces that no other entity has.
    fn name_nodes(&self, sheet: &mut Sheet) {
        let keeps = |n: &Node| self.plain.contains(&n.id) || is_valid_key(&n.key);
        let mut taken: HashSet<String> = (sheet.nodes.iter())
            .filter(|n| keeps(n))
            .map(|n| n.key.clone())
            .collect();
        for n in sheet.nodes.iter_mut().filter(|n| !keeps(n)) {
            let words: Vec<&str> = (n.key.split(|c: char| !is_name_char(c)))
                .filter(|w| !w.is_empty())
                .collect();
            let mut base = words.join("_").replace("--", "-");
            if !is_valid_key(&base) {
                base = format!("entity_{base}").trim_end_matches(['_', '-']).into();
            }
            let mut key = base.clone();
            let mut i = 2;
            while !taken.insert(key.clone()) {
                key = format!("{base}_{i}");
                i += 1;
            }
            n.key = key;
        }
    }
}

/// The name as it is written and its explicit label; `None` for a plain `NAME`.
fn parse_entity(expr: &str) -> Option<(&str, Option<String>)> {
    let (name, shape) = split_name(expr);
    let label = match shape {
        Some(s) => Some(decode_label(s[1..].trim().strip_suffix(']')?)),
        None => None,
    };
    let quoted = unquoted(name) != name;
    let ok = !unquoted(name).trim().is_empty() && (quoted || !name.contains(char::is_whitespace));
    ok.then_some((name, label))
}

/// `type name [PK, FK] ["comment"]` → `name: type PK, FK "comment"`.
fn parse_attribute(line: &str) -> Option<String> {
    let (body, comment) = split_comment(line);
    let mut tokens = body.split_whitespace();
    let ty = tokens.next()?;
    let name = tokens.next()?;
    let keys = normalize_keys(&tokens.collect::<Vec<_>>().join(" "));
    let mut out = format!("{name}: {ty}");
    if !keys.is_empty() {
        out.push(' ');
        out.push_str(&keys);
    }
    if let Some(c) = comment {
        out.push_str(&format!(" \"{c}\""));
    }
    Some(out)
}

/// Splits a trailing `"comment"` off an attribute line.
fn split_comment(line: &str) -> (&str, Option<&str>) {
    let line = line.trim();
    if let Some(inner) = line.strip_suffix('"') {
        if let Some(open) = inner.rfind('"') {
            return (inner[..open].trim_end(), Some(&inner[open + 1..]));
        }
    }
    (line, None)
}

fn normalize_keys(keys: &str) -> String {
    keys.split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_ascii_uppercase)
        .collect::<Vec<_>>()
        .join(", ")
}

/// True for a member line written by [`parse_attribute`]: `name: type`, then
/// optional `PK`/`FK`/`UK` keys and a quoted comment.
pub(super) fn is_attribute_line(line: &str) -> bool {
    let (body, _) = split_comment(line);
    let Some((name, rest)) = body.split_once(": ") else {
        return false;
    };
    let mut tokens = rest.split_whitespace();
    let ty_ok = tokens.next().is_some_and(|t| !t.contains('"'));
    let keys = tokens.collect::<Vec<_>>().join(" ");
    let keys_ok = keys.is_empty()
        || keys
            .split(',')
            .all(|k| matches!(k.trim(), "PK" | "FK" | "UK"));
    is_valid_name(name) && ty_ok && keys_ok
}

fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '*')
}

/// A member line back in Mermaid order (`type name KEYS "comment"`). Lines an
/// editor typed freely are kept readable: `type name` passes through, anything
/// else becomes a `string` attribute.
pub(super) fn attribute_to_mermaid(line: &str) -> String {
    let (body, comment) = split_comment(line);
    let comment = comment.map(|c| format!(" \"{}\"", c.replace('"', "'")));
    if let Some((name, rest)) = body.split_once(": ").filter(|_| is_attribute_line(line)) {
        let mut tokens = rest.split_whitespace();
        let ty = tokens.next().unwrap_or("string");
        let keys = tokens.collect::<Vec<_>>().join(" ");
        let keys = if keys.is_empty() {
            String::new()
        } else {
            format!(" {keys}")
        };
        return format!("{ty} {name}{keys}{}", comment.unwrap_or_default());
    }
    let words: Vec<String> = body
        .split_whitespace()
        .map(|w| {
            w.chars()
                .map(|c| {
                    if c.is_alphanumeric() || "_-*()[],".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .collect()
        })
        .collect();
    let text = match words.len() {
        0 => "string attribute".to_string(),
        1 => format!("string {}", words[0]),
        _ => format!("{} {}", words[0], words[1..].join("_")),
    };
    format!("{text}{}", comment.unwrap_or_default())
}

struct Relationship<'a> {
    from: &'a str,
    to: &'a str,
    /// Everything between the two names.
    op: &'a str,
    raw_label: Option<&'a str>,
    heads: [Head; 2],
    dashed: bool,
    label: String,
}

fn parse_relationship(line: &str) -> Option<Relationship<'_>> {
    let (left, raw_label) = match split_label(line) {
        Some((l, r)) => (l, Some(r)),
        None => (line, None),
    };
    symbolic(left)
        .or_else(|| worded(left))
        .map(|(from, heads, dashed, to)| Relationship {
            from,
            to,
            op: left[from.len()..left.len() - to.len()].trim(),
            raw_label,
            heads,
            dashed,
            label: raw_label.map(decode_label).unwrap_or_default(),
        })
}

/// Split at the first `:` outside quotes and brackets.
fn split_label(line: &str) -> Option<(&str, &str)> {
    let (mut quoted, mut depth) = (false, 0i32);
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth -= 1,
            ':' if !quoted && depth == 0 && !line[i..].starts_with(":::") => {
                return Some((line[..i].trim(), line[i + 1..].trim()));
            }
            _ => {}
        }
    }
    None
}

type Parsed<'a> = (&'a str, [Head; 2], bool, &'a str);

/// `A ||--o{ B` (spaces optional).
fn symbolic(left: &str) -> Option<Parsed<'_>> {
    let outside = |op: &str| {
        let mut at = left.match_indices(op).map(|(i, _)| i);
        at.find(|i| left[..*i].matches('"').count().is_multiple_of(2))
    };
    let at = outside("--").or_else(|| outside(".."))?;
    let dashed = left[at..].starts_with("..");
    let a_card = left.get(at.checked_sub(2)?..at)?;
    let b_card = left.get(at + 2..at + 4)?;
    let start = match a_card {
        "||" => Head::One,
        "|o" => Head::ZeroOrOne,
        "}|" => Head::OneOrMany,
        "}o" => Head::ZeroOrMany,
        _ => return None,
    };
    let end = match b_card {
        "||" => Head::One,
        "o|" => Head::ZeroOrOne,
        "|{" => Head::OneOrMany,
        "o{" => Head::ZeroOrMany,
        _ => return None,
    };
    let from = left[..at - 2].trim();
    let to = left[at + 4..].trim();
    (!from.is_empty() && !to.is_empty()).then_some((from, [start, end], dashed, to))
}

/// `A one or more to zero or many B`, `A 1 optionally to 0+ B`.
fn worded(left: &str) -> Option<Parsed<'_>> {
    let mut quoted = false;
    let words: Vec<&str> = left
        .split(|c: char| {
            quoted ^= c == '"';
            !quoted && c.is_whitespace()
        })
        .filter(|w| !w.is_empty())
        .collect();
    let to = words.iter().position(|w| w.eq_ignore_ascii_case("to"))?;
    let dashed = to > 0 && words[to - 1].eq_ignore_ascii_case("optionally");
    let a_end = if dashed { to - 1 } else { to };
    if a_end < 2 || to + 2 >= words.len() {
        return None;
    }
    let start = word_card(&words[1..a_end].join(" "))?;
    let end = word_card(&words[to + 1..words.len() - 1].join(" "))?;
    Some((words[0], [start, end], dashed, words[words.len() - 1]))
}

fn word_card(s: &str) -> Option<Head> {
    Some(match s.to_ascii_lowercase().as_str() {
        "only one" | "one" | "1" => Head::One,
        "zero or one" | "one or zero" => Head::ZeroOrOne,
        "one or more" | "one or many" | "many(1)" | "1+" => Head::OneOrMany,
        "zero or more" | "zero or many" | "many(0)" | "0+" => Head::ZeroOrMany,
        _ => return None,
    })
}

fn card(head: Head, at_start: bool) -> &'static str {
    match (head, at_start) {
        (Head::ZeroOrOne, true) => "|o",
        (Head::ZeroOrOne, false) => "o|",
        (Head::OneOrMany, true) => "}|",
        (Head::OneOrMany, false) => "|{",
        (Head::ZeroOrMany, true) => "}o",
        (Head::ZeroOrMany, false) => "o{",
        _ => "||",
    }
}

/// Write the `erDiagram` body; returns the key of every node written.
pub(super) fn encode(
    sheet: &Sheet,
    dir: Direction,
    order: &mut Vec<Id>,
    out: &mut String,
) -> HashMap<Id, String> {
    let keys = assign_keys(sheet, is_valid_key);
    out.push_str("erDiagram\n");
    out.push_str(match dir {
        Direction::LeftRight => "    direction LR\n",
        Direction::TopDown => "    direction TB\n",
    });
    // ER has no grouping, so containers are left out.
    for n in sheet.nodes.iter().filter(|n| n.kind != Kind::Container) {
        order.push(n.id);
        for line in entity_lines(n, &keys[&n.id]) {
            out.push_str(&format!("    {line}\n"));
        }
    }
    let written: HashSet<Id> = order.iter().copied().collect();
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

/// Declaration of an entity, one string per line. `name` is written as it is,
/// with its quotes if it has them.
pub(super) fn entity_lines(n: &Node, name: &str) -> Vec<String> {
    let mut lines = n.text.lines();
    let title = lines.next().unwrap_or("").trim();
    let head = if title == unquoted(name) {
        name.to_string()
    } else {
        format!("{name}[\"{}\"]", clean_label(title))
    };
    let attrs: Vec<&str> = lines.filter(|l| !l.trim().is_empty()).collect();
    if attrs.is_empty() {
        return vec![head];
    }
    let mut out = vec![format!("{head} {{")];
    out.extend(
        attrs
            .iter()
            .map(|a| format!("    {}", attribute_to_mermaid(a))),
    );
    out.push("}".into());
    out
}

pub(super) fn format_op(l: &Link) -> String {
    format!(
        "{}{}{}",
        card(l.heads[0], true),
        if l.dashed { ".." } else { "--" },
        card(l.heads[1], false)
    )
}

pub(super) fn format_link(l: &Link, a: &str, b: &str) -> String {
    format!("{a} {} {b} : \"{}\"", format_op(l), clean_label(&l.text))
}

#[cfg(test)]
mod tests {
    use super::super::{decode, encode, flavor_of, Flavor};
    use crate::{layout::validate_sheet, model::*};

    /// Based on the examples in the Mermaid entity-relationship docs.
    const ORDERS: &str = r#"---
title: Order example
---
erDiagram
    %% customers place orders
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ LINE-ITEM : contains
    CUSTOMER }|..|{ DELIVERY-ADDRESS : uses
    CUSTOMER {
        string name
        string custNumber PK "unique id"
        string sector
    }
    ORDER {
        int orderNumber PK
        string deliveryAddress FK "ref, see address"
    }
    LINE-ITEM {
        string productCode PK, FK
        int quantity
        decimal(10,2) pricePerUnit
    }
    p[Person] {
        string firstName
    }
    CAR 1 to zero or more NAMED-DRIVER : allows
    p }o..o| CAR : "drives sometimes"
"#;

    fn node<'a>(s: &'a Sheet, key: &str) -> &'a Node {
        s.nodes.iter().find(|n| n.key == key).unwrap()
    }

    fn link<'a>(s: &'a Sheet, a: &str, b: &str) -> &'a Link {
        let (a, b) = (node(s, a).id, node(s, b).id);
        s.links.iter().find(|l| l.from == a && l.to == b).unwrap()
    }

    #[test]
    fn parses_entities_attributes_and_cardinalities() {
        let s = decode(ORDERS).unwrap();
        assert_eq!(s.nodes.len(), 7);
        assert!(s.nodes.iter().all(|n| n.kind == Kind::Class));
        assert_eq!(
            node(&s, "CUSTOMER").text,
            "CUSTOMER\nname: string\ncustNumber: string PK \"unique id\"\nsector: string"
        );
        assert_eq!(
            node(&s, "ORDER").text,
            "ORDER\norderNumber: int PK\ndeliveryAddress: string FK \"ref, see address\""
        );
        assert_eq!(
            node(&s, "LINE-ITEM").text,
            "LINE-ITEM\nproductCode: string PK, FK\nquantity: int\npricePerUnit: decimal(10,2)"
        );
        assert_eq!(node(&s, "p").text, "Person\nfirstName: string");

        let places = link(&s, "CUSTOMER", "ORDER");
        assert_eq!(places.text, "places");
        assert_eq!(places.heads, [Head::One, Head::ZeroOrMany]);
        assert!(!places.dashed && !places.arrow && !places.start_arrow);
        let uses = link(&s, "CUSTOMER", "DELIVERY-ADDRESS");
        assert_eq!(uses.heads, [Head::OneOrMany, Head::OneOrMany]);
        assert!(uses.dashed);
        assert_eq!(link(&s, "ORDER", "LINE-ITEM").heads[1], Head::OneOrMany);
        let allows = link(&s, "CAR", "NAMED-DRIVER");
        assert_eq!(allows.heads, [Head::One, Head::ZeroOrMany]);
        assert_eq!(allows.text, "allows");
        let drives = link(&s, "p", "CAR");
        assert_eq!(drives.heads, [Head::ZeroOrMany, Head::ZeroOrOne]);
        assert_eq!(drives.text, "drives sometimes");
        assert!(drives.dashed);

        // Boxes grow to fit their attribute lines and never overlap after auto-layout.
        assert!(node(&s, "CUSTOMER").rect.height() > node(&s, "CAR").rect.height() - 40.);
        assert!(validate_sheet(&s).overlapping_pairs.is_empty());
        assert!(class_layout(node(&s, "CUSTOMER")).is_some_and(|c| c.attrs.len() == 3));
    }

    #[test]
    fn er_round_trip_keeps_entities_relations_and_layout() {
        let mut s = decode(ORDERS).unwrap();
        // Move one entity by hand: the text must remember it.
        let moved = s.nodes.iter_mut().find(|n| n.key == "ORDER").unwrap();
        moved.rect = moved.rect.translate(eframe::egui::vec2(333.3, -41.7));
        let moved_rect = moved.rect;
        assert_eq!(flavor_of(&s), Flavor::Er);

        let text = encode(&s);
        assert!(text.starts_with("erDiagram\n"));
        assert!(text.contains("%% @type er\n"));
        assert!(text.contains("    CUSTOMER ||--o{ ORDER : \"places\"\n"));
        assert!(text.contains("        string custNumber PK \"unique id\"\n"));
        assert!(text.contains("    p[\"Person\"] {\n"));
        assert!(text.contains("    p }o..o| CAR : \"drives sometimes\"\n"));

        let back = decode(&text).unwrap();
        assert_eq!(back.nodes.len(), s.nodes.len());
        for n in &s.nodes {
            let b = node(&back, &n.key);
            assert_eq!(b.text, n.text, "{}", n.key);
            assert_eq!(b.kind, Kind::Class);
            assert!((b.rect.min - n.rect.min).length() < 0.11, "{}", n.key);
            assert!((b.rect.size() - n.rect.size()).length() < 0.11, "{}", n.key);
        }
        assert!((node(&back, "ORDER").rect.min - moved_rect.min).length() < 0.11);
        assert_eq!(back.links.len(), s.links.len());
        for (a, b) in s.links.iter().zip(&back.links) {
            assert_eq!((a.heads, a.dashed, &a.text), (b.heads, b.dashed, &b.text));
            assert_eq!(s.node(a.from).unwrap().key, back.node(b.from).unwrap().key);
            assert_eq!(s.node(a.to).unwrap().key, back.node(b.to).unwrap().key);
        }
        assert_eq!(encode(&back), text, "re-encoding must be stable");
    }

    #[test]
    fn free_text_members_still_encode_as_valid_attributes() {
        let mut s =
            decode("erDiagram\n  USER {\n    int id PK\n  }\n  USER ||--o{ POST : writes").unwrap();
        let user = s.nodes.iter_mut().find(|n| n.key == "USER").unwrap();
        user.text.push_str("\nemail address\nnickname");
        let text = encode(&s);
        assert!(text.contains("        int id PK\n"));
        assert!(text.contains("        email address\n"));
        assert!(text.contains("        string nickname\n"));
        let back = decode(&text).unwrap();
        assert_eq!(
            node(&back, "USER").text,
            "USER\nid: int PK\naddress: email\nnickname: string"
        );
        assert_eq!(encode(&back), encode(&decode(&encode(&back)).unwrap()));
    }

    #[test]
    fn entity_only_sheets_and_hyphenated_keys_stay_er() {
        let s = decode("erDiagram\n  NAMED-DRIVER {\n    string licence\n  }").unwrap();
        assert_eq!(flavor_of(&s), Flavor::Er);
        let text = encode(&s);
        assert!(text.contains("    NAMED-DRIVER {\n        string licence\n    }\n"));
        assert!(text.contains("%% @pos NAMED-DRIVER "));
    }
}

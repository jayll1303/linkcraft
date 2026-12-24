//! `style KEY fill:#...` and `linkStyle N stroke:#...` lines: colours, line
//! widths and font of single shapes and links. Other properties, named colours
//! and `classDef` are left alone in the text and not shown on the canvas.

use super::source_map::{SourceMap, StmtKind};
use crate::model::{Id, Link, Node, Sheet};
use std::collections::HashMap;

/// Style properties as `(css name, value)`.
pub(super) type Props = Vec<(&'static str, String)>;

pub(super) fn node_props(n: &Node) -> Props {
    vec![
        ("fill", hex(n.fill)),
        ("stroke", hex(n.stroke)),
        ("stroke-width", px(n.width)),
        ("color", hex(n.ink)),
        ("font-size", px(n.size)),
        ("font-weight", if n.bold { "bold" } else { "normal" }.into()),
    ]
}

pub(super) fn link_props(l: &Link) -> Props {
    vec![("stroke", hex(l.color)), ("stroke-width", px(l.width))]
}

/// Names of the properties the canvas shows, of links or of nodes.
pub(super) fn shown(links: bool) -> &'static [&'static str] {
    match links {
        true => &["stroke", "stroke-width"],
        false => &[
            "fill",
            "stroke",
            "stroke-width",
            "color",
            "font-size",
            "font-weight",
        ],
    }
}

/// The properties of `now` that differ from `before`.
pub(super) fn changed(before: Props, now: Props) -> Props {
    now.into_iter()
        .zip(before)
        .filter(|(n, b)| n != b)
        .map(|(n, _)| n)
        .collect()
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

fn px(v: f32) -> String {
    format!("{}px", (v * 100.).round() / 100.)
}

fn parse_hex(v: &str) -> Option<u32> {
    let digits = v.strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        3 => {
            let v = u32::from_str_radix(digits, 16).ok()?;
            let (r, g, b) = (v >> 8, (v >> 4) & 15, v & 15);
            Some((r * 17) << 16 | (g * 17) << 8 | (b * 17))
        }
        6 => u32::from_str_radix(digits, 16).ok(),
        _ => None,
    }
}

fn parse_px(v: &str, lo: f32, hi: f32) -> Option<f32> {
    let n: f32 = v.trim_end_matches("px").trim().parse().ok()?;
    n.is_finite().then(|| n.clamp(lo, hi))
}

/// `(name, value)` pairs after the first two words of a style statement.
fn pairs(stmt: &str) -> impl Iterator<Item = (&str, &str)> {
    split_head(stmt)
        .1
        .split(',')
        .filter_map(|p| p.split_once(':'))
        .map(|(k, v)| (k.trim(), v.trim()))
}

/// `style A fill:#fff` → (`style A `, `fill:#fff`).
fn split_head(stmt: &str) -> (&str, &str) {
    let mut words = 0;
    let mut in_word = false;
    for (i, c) in stmt.char_indices() {
        if !c.is_whitespace() && !in_word {
            words += 1;
            if words == 3 {
                return stmt.split_at(i);
            }
        }
        in_word = !c.is_whitespace();
    }
    (stmt, "")
}

/// A style statement with `props` set, every other property untouched.
pub(super) fn with_props(stmt: &str, props: &Props) -> String {
    let (head, rest) = split_head(stmt);
    let mut parts: Vec<String> = rest
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .map(str::to_string)
        .collect();
    for (name, value) in props {
        let slot = parts.iter_mut().rev().find(|p| {
            p.split_once(':')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        });
        match slot {
            Some(p) => {
                let old = p.split_once(':').map_or("", |(_, v)| v.trim()).to_string();
                *p = if old.is_empty() {
                    format!("{name}:{value}")
                } else {
                    let at = p.rfind(&old).unwrap_or(0);
                    format!("{}{value}{}", &p[..at], &p[at + old.len()..])
                };
            }
            None => parts.push(format!("{name}:{value}")),
        }
    }
    let gap = if head.ends_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    format!("{head}{gap}{}", parts.join(","))
}

pub(super) fn is_style(stmt: &str) -> bool {
    stmt.split_whitespace()
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case("style"))
}

/// Give nodes and links the colours their style lines ask for.
pub(super) fn apply(source: &str, map: &SourceMap, sheet: &mut Sheet) {
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut by_link: HashMap<Id, usize> = HashMap::new();
    let order: Vec<Option<Id>> = map.links().map(|l| l.id).collect();
    for stmt in &map.stmts {
        let text = &source[stmt.range.clone()];
        match &stmt.kind {
            StmtKind::Refs(names) if is_style(text) => {
                if by_key.is_empty() {
                    by_key = (sheet.nodes.iter().enumerate())
                        .map(|(i, n)| (n.key.clone(), i))
                        .collect();
                }
                for name in names {
                    if let Some(&i) = by_key.get(&source[name.clone()]) {
                        style_node(&mut sheet.nodes[i], text);
                    }
                }
            }
            StmtKind::LinkRefs(list) => {
                if by_link.is_empty() {
                    by_link = (sheet.links.iter().enumerate())
                        .map(|(i, l)| (l.id, i))
                        .collect();
                }
                for n in source[list.clone()].split(',') {
                    let id = n.trim().parse().ok().and_then(|n: usize| *order.get(n)?);
                    if let Some(&i) = id.and_then(|id| by_link.get(&id)) {
                        style_link(&mut sheet.links[i], text);
                    }
                }
            }
            _ => {}
        }
    }
}

fn style_node(n: &mut Node, stmt: &str) {
    for (k, v) in pairs(stmt) {
        match k {
            "fill" => n.fill = parse_hex(v).unwrap_or(n.fill),
            "stroke" => n.stroke = parse_hex(v).unwrap_or(n.stroke),
            "stroke-width" => n.width = parse_px(v, 0.25, 16.).unwrap_or(n.width),
            "color" => n.ink = parse_hex(v).unwrap_or(n.ink),
            "font-size" => n.size = parse_px(v, 6., 96.).unwrap_or(n.size),
            "font-weight" => n.bold = !matches!(v, "normal" | "lighter" | "400"),
            _ => {}
        }
    }
}

fn style_link(l: &mut Link, stmt: &str) {
    for (k, v) in pairs(stmt) {
        match k {
            "stroke" => l.color = parse_hex(v).unwrap_or(l.color),
            "stroke-width" => l.width = parse_px(v, 0.25, 16.).unwrap_or(l.width),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid::decode;

    #[test]
    fn style_lines_colour_nodes_and_links() {
        let s = decode(
            "flowchart LR\n A --> A\n A --> B --> C\n style A,B fill:#f9f,stroke:red,stroke-width:4px\n linkStyle 2 stroke:#ff0000,stroke-width:3px\n",
        )
        .unwrap();
        assert_eq!((s.nodes[0].fill, s.nodes[0].width), (0xff99ff, 4.));
        assert_eq!(s.nodes[1].fill, 0xff99ff);
        assert_eq!(
            s.nodes[0].stroke, s.nodes[2].stroke,
            "named colours are ignored"
        );
        // The self-loop is not drawn but still counts.
        assert_eq!((s.links[1].color, s.links[1].width), (0xff0000, 3.));
        assert_ne!(s.links[0].color, 0xff0000);
    }

    #[test]
    fn with_props_only_touches_the_named_property() {
        let set = vec![("fill", "#000000".to_string())];
        assert_eq!(
            with_props("style A  fill: #fff , rx:5", &set),
            "style A  fill: #000000 , rx:5"
        );
        assert_eq!(
            with_props("style A rx:5", &set),
            "style A rx:5,fill:#000000"
        );
        assert_eq!(with_props("style A", &set), "style A fill:#000000");
    }
}

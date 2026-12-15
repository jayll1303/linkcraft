//! Two-way Mermaid (`flowchart` / `graph`) code-to-diagram parser and serializer.
//! Supports `TD`/`TB`/`LR`/`RL`/`BT`, common node shapes, `subgraph ... end`
//! containers, edge labels/styles, and automatic hierarchical layout on import.

use crate::{
    layout::{self, Direction},
    model::{Id, Kind, Link, Node, Sheet},
};
use eframe::egui::pos2;
use std::collections::HashMap;

/// Parse Mermaid `flowchart` or `graph` syntax into a laid-out `Sheet`.
pub fn decode(source: &str) -> Result<Sheet, String> {
    let mut sheet = Sheet::blank("Mermaid Diagram");
    let mut dir = Direction::TopDown;
    let mut key_to_id: HashMap<String, Id> = HashMap::new();
    let mut container_stack: Vec<Id> = Vec::new();
    let mut saw_header = false;

    for raw_line in source.lines() {
        // Strip Mermaid `%%` comments and trailing semicolons.
        let line = raw_line.split("%%").next().unwrap_or("").trim();
        let line = line.trim_end_matches(';').trim();
        if line.is_empty() {
            continue;
        }

        let lower = line.to_ascii_lowercase();
        if !saw_header && (lower.starts_with("flowchart") || lower.starts_with("graph")) {
            saw_header = true;
            if let Some(tok) = line.split_whitespace().nth(1) {
                dir = Direction::parse(tok);
            }
            continue;
        }

        // Skip non-structural directives gracefully.
        if lower.starts_with("classdef ")
            || lower.starts_with("class ")
            || lower.starts_with("style ")
            || lower.starts_with("linkstyle ")
            || lower.starts_with("click ")
            || lower.starts_with("direction ")
        {
            if lower.starts_with("direction ") {
                if let Some(tok) = line.split_whitespace().nth(1) {
                    dir = Direction::parse(tok);
                }
            }
            continue;
        }

        if lower.starts_with("subgraph ") || lower == "subgraph" {
            let rest = line[8..].trim();
            let (sg_key, sg_title) = parse_subgraph_header(rest);
            let cid = sheet.next();
            let mut cont = Node::new(cid, Kind::Container, pos2(60., 60.), 1);
            cont.text = sg_title;
            cont.bold = true;
            cont.parent = container_stack.last().copied();
            sheet.nodes.push(cont);
            if !sg_key.is_empty() {
                key_to_id.insert(sg_key, cid);
            }
            container_stack.push(cid);
            continue;
        }

        if lower == "end" {
            container_stack.pop();
            continue;
        }

        // Try parsing an edge statement (supports chained `A --> B --> C`).
        if let Some(chain) = split_edge_chain(line) {
            let mut prev_id: Option<Id> = None;
            for (node_expr, outgoing) in chain {
                let id = upsert_node(
                    &mut sheet,
                    &mut key_to_id,
                    &node_expr,
                    container_stack.last().copied(),
                )?;
                if let Some((from_id, edge_meta)) = prev_id.zip(outgoing.prev_edge) {
                    if from_id != id {
                        let mut link = Link::new(sheet.next(), from_id, id);
                        link.text = edge_meta.label;
                        link.dashed = edge_meta.dashed;
                        link.start_arrow = edge_meta.start_arrow;
                        link.arrow = edge_meta.end_arrow;
                        sheet.links.push(link);
                    }
                }
                prev_id = Some(id);
            }
            continue;
        }

        // Otherwise, standalone node declaration like `A[Start]`.
        if looks_like_node_decl(line) {
            let _ = upsert_node(
                &mut sheet,
                &mut key_to_id,
                line,
                container_stack.last().copied(),
            )?;
        }
    }

    if sheet.nodes.is_empty() {
        return Err(
            "No Mermaid flowchart nodes found. Example:\nflowchart LR\n  A([Start]) --> B[Process] --> C{Approved?}"
                .into(),
        );
    }

    layout::apply(&mut sheet, dir);
    Ok(sheet)
}

/// Serialize a LinkCraft `Sheet` into clean Mermaid `flowchart` syntax.
pub fn encode(sheet: &Sheet) -> String {
    let mut out = String::new();
    // Infer LR vs TD from bounding box aspect ratio.
    let dir = infer_direction(sheet);
    out.push_str(match dir {
        Direction::LeftRight => "flowchart LR\n",
        Direction::TopDown => "flowchart TD\n",
    });

    let mut id_to_key: HashMap<Id, String> = HashMap::new();
    for (idx, n) in sheet.nodes.iter().enumerate() {
        id_to_key.insert(n.id, format!("N{}", idx + 1));
    }

    let mut children_by_parent: HashMap<Id, Vec<&Node>> = HashMap::new();
    let mut top_nodes: Vec<&Node> = Vec::new();
    for n in &sheet.nodes {
        match n.parent {
            Some(pid) if sheet.node(pid).is_some() => {
                children_by_parent.entry(pid).or_default().push(n);
            }
            _ => top_nodes.push(n),
        }
    }

    let mut visited: std::collections::HashSet<Id> = std::collections::HashSet::new();
    for n in &top_nodes {
        emit_node(
            n,
            1,
            &id_to_key,
            &children_by_parent,
            &mut visited,
            &mut out,
        );
    }
    // Emit any remaining nodes (e.g. if a malformed parent cycle existed).
    for n in &sheet.nodes {
        if !visited.contains(&n.id) {
            emit_node(
                n,
                1,
                &id_to_key,
                &children_by_parent,
                &mut visited,
                &mut out,
            );
        }
    }

    for l in &sheet.links {
        let (Some(a), Some(b)) = (id_to_key.get(&l.from), id_to_key.get(&l.to)) else {
            continue;
        };
        let op = match (l.start_arrow, l.dashed, l.arrow) {
            (true, false, true) => "<-->",
            (true, true, true) => "<-.->",
            (false, true, true) => "-.->",
            (false, true, false) => "-.-",
            (false, false, false) => "---",
            _ => "-->",
        };
        let lbl = clean_label(&l.text).replace('|', "/");
        if lbl.is_empty() {
            out.push_str(&format!("    {a} {op} {b}\n"));
        } else {
            out.push_str(&format!("    {a} {op}|\"{lbl}\"| {b}\n"));
        }
    }

    out
}

fn emit_node(
    n: &Node,
    depth: usize,
    id_to_key: &HashMap<Id, String>,
    children_by_parent: &HashMap<Id, Vec<&Node>>,
    visited: &mut std::collections::HashSet<Id>,
    out: &mut String,
) {
    if !visited.insert(n.id) {
        return;
    }
    let indent = "    ".repeat(depth);
    let key = &id_to_key[&n.id];
    if n.kind == Kind::Container || children_by_parent.contains_key(&n.id) {
        let title = clean_label(&n.text);
        out.push_str(&format!("{indent}subgraph {key}[\"{title}\"]\n"));
        if let Some(kids) = children_by_parent.get(&n.id) {
            for kid in kids {
                emit_node(kid, depth + 1, id_to_key, children_by_parent, visited, out);
            }
        }
        out.push_str(&format!("{indent}end\n"));
    } else {
        out.push_str(&indent);
        out.push_str(&format_node(key, n));
        out.push('\n');
    }
}

fn infer_direction(sheet: &Sheet) -> Direction {
    if sheet.nodes.len() < 2 {
        return Direction::LeftRight;
    }
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for n in &sheet.nodes {
        min_x = min_x.min(n.rect.left());
        max_x = max_x.max(n.rect.right());
        min_y = min_y.min(n.rect.top());
        max_y = max_y.max(n.rect.bottom());
    }
    if (max_x - min_x) >= (max_y - min_y) * 1.15 {
        Direction::LeftRight
    } else {
        Direction::TopDown
    }
}

fn clean_label(s: &str) -> String {
    s.replace('"', "'").replace('\n', " ").trim().to_string()
}

fn format_node(key: &str, n: &Node) -> String {
    let lbl = clean_label(&n.text);
    let text = if lbl.is_empty() { key } else { &lbl };
    match n.kind {
        Kind::Terminal => format!("{key}([\"{text}\"])"),
        Kind::Round => format!("{key}(\"{text}\")"),
        Kind::Decision => format!("{key}{{\"{text}\"}}"),
        Kind::Store => format!("{key}[(\"{text}\")]"),
        Kind::Hexagon => format!("{key}{{{{\"{text}\"}}}}"),
        Kind::Data => format!("{key}[/\"{text}\"/]"),
        Kind::Ellipse => format!("{key}((\"{text}\"))"),
        Kind::Step => format!("{key}[[\"{text}\"]]"),
        _ => format!("{key}[\"{text}\"]"),
    }
}

fn parse_subgraph_header(rest: &str) -> (String, String) {
    if rest.is_empty() {
        return (String::new(), "Group".into());
    }
    if let Some((key, bracket)) = rest.split_once('[') {
        let key = key.trim().to_string();
        let title = bracket
            .trim()
            .trim_end_matches(']')
            .trim()
            .trim_matches('"')
            .to_string();
        let title = if title.is_empty() { key.clone() } else { title };
        return (key, title);
    }
    let cleaned = rest.trim_matches('"').to_string();
    let key = cleaned
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (key, cleaned)
}

#[derive(Clone, Debug)]
struct EdgeMeta {
    label: String,
    dashed: bool,
    start_arrow: bool,
    end_arrow: bool,
}

#[derive(Clone, Debug)]
struct ChainStep {
    prev_edge: Option<EdgeMeta>,
}

/// Split a Mermaid line like `A[Start] -->|Yes| B{Check} -.-> C([Done])` into
/// `(node_expr, incoming_edge)` segments. Returns `None` if no edge operator exists.
fn split_edge_chain(line: &str) -> Option<Vec<(String, ChainStep)>> {
    let mut parts: Vec<(String, ChainStep)> = Vec::new();
    let mut rest = line;
    let mut pending_edge: Option<EdgeMeta> = None;
    let mut found_any = false;

    while let Some((left, meta, right)) = find_next_edge(rest) {
        found_any = true;
        let left = left.trim();
        if !left.is_empty() {
            parts.push((
                left.to_string(),
                ChainStep {
                    prev_edge: pending_edge.take(),
                },
            ));
        }
        pending_edge = Some(meta);
        rest = right.trim();
    }

    if !found_any {
        return None;
    }
    let tail = rest.trim();
    if !tail.is_empty() {
        parts.push((
            tail.to_string(),
            ChainStep {
                prev_edge: pending_edge.take(),
            },
        ));
    }
    (parts.len() >= 2).then_some(parts)
}

fn find_next_edge(s: &str) -> Option<(&str, EdgeMeta, &str)> {
    const OPS: &[(&str, bool, bool, bool)] = &[
        ("<-.->", true, true, true),
        ("<-->", false, true, true),
        ("-.->", true, false, true),
        ("==>", false, false, true),
        ("-->", false, false, true),
        ("-.-", true, false, false),
        ("---", false, false, false),
    ];

    let mut depth_sq = 0i32;
    let mut depth_paren = 0i32;
    let mut depth_brace = 0i32;
    let mut in_quote = false;

    for (i, ch) in s.char_indices() {
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if !in_quote {
            match ch {
                '[' => depth_sq += 1,
                ']' => depth_sq = (depth_sq - 1).max(0),
                '(' => depth_paren += 1,
                ')' => depth_paren = (depth_paren - 1).max(0),
                '{' => depth_brace += 1,
                '}' => depth_brace = (depth_brace - 1).max(0),
                _ => {}
            }
            if depth_sq == 0 && depth_paren == 0 && depth_brace == 0 {
                let tail = &s[i..];
                for &(op, dashed, start_arrow, end_arrow) in OPS {
                    if let Some(after_op) = tail.strip_prefix(op) {
                        let after_trim = after_op.trim_start();
                        let (label, remainder) =
                            if let Some(after_pipe) = after_trim.strip_prefix('|') {
                                if let Some(end_pipe) = after_pipe.find('|') {
                                    let lbl = after_pipe[..end_pipe].trim().trim_matches('"');
                                    (lbl.to_string(), &after_pipe[end_pipe + 1..])
                                } else {
                                    (String::new(), after_op)
                                }
                            } else {
                                (String::new(), after_op)
                            };
                        return Some((
                            &s[..i],
                            EdgeMeta {
                                label,
                                dashed,
                                start_arrow,
                                end_arrow,
                            },
                            remainder,
                        ));
                    }
                }
            }
        }
    }
    None
}

fn looks_like_node_decl(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && (s.contains('[') || s.contains('(') || s.contains('{'))
}

fn upsert_node(
    sheet: &mut Sheet,
    key_to_id: &mut HashMap<String, Id>,
    expr: &str,
    parent: Option<Id>,
) -> Result<Id, String> {
    let (key, parsed_kind, parsed_label) = parse_node_expr(expr)?;
    if let Some(&existing) = key_to_id.get(&key) {
        if let Some(node) = sheet.nodes.iter_mut().find(|n| n.id == existing) {
            if let Some(k) = parsed_kind {
                node.kind = k;
                node.rect = eframe::egui::Rect::from_min_size(node.rect.min, k.size());
            }
            if let Some(lbl) = parsed_label {
                node.text = lbl;
            }
            if node.parent.is_none() && parent.is_some() && parent != Some(existing) {
                node.parent = parent;
            }
        }
        return Ok(existing);
    }

    let kind = parsed_kind.unwrap_or(Kind::Round);
    let color = default_color_for_kind(kind);
    let id = sheet.next();
    let mut node = Node::new(id, kind, pos2(60., 60.), color);
    node.text = parsed_label.unwrap_or_else(|| key.clone());
    node.bold = true;
    node.parent = parent;
    sheet.nodes.push(node);
    key_to_id.insert(key, id);
    Ok(id)
}

fn default_color_for_kind(kind: Kind) -> usize {
    match kind {
        Kind::Terminal => 6,
        Kind::Decision => 5,
        Kind::Store => 7,
        Kind::Container => 1,
        Kind::Data | Kind::Hexagon => 2,
        _ => 1,
    }
}

fn parse_node_expr(expr: &str) -> Result<(String, Option<Kind>, Option<String>), String> {
    let s = expr.trim();
    if s.is_empty() {
        return Err("Empty Mermaid node expression".into());
    }
    let delim_pos = s.find(['[', '(', '{']);
    let Some(idx) = delim_pos else {
        let key = s.split_whitespace().next().unwrap_or(s).to_string();
        return Ok((key, None, None));
    };

    let key = s[..idx].trim().to_string();
    let rest = s[idx..].trim();
    let (kind, raw_label) = if let Some(inner) = strip_pair(rest, "([", "])") {
        (Kind::Terminal, inner)
    } else if let Some(inner) = strip_pair(rest, "[(", ")]") {
        (Kind::Store, inner)
    } else if let Some(inner) = strip_pair(rest, "((", "))") {
        (Kind::Ellipse, inner)
    } else if let Some(inner) = strip_pair(rest, "[[", "]]") {
        (Kind::Step, inner)
    } else if let Some(inner) = strip_pair(rest, "{{", "}}") {
        (Kind::Hexagon, inner)
    } else if let Some(inner) = strip_pair(rest, "[/", "/]") {
        (Kind::Data, inner)
    } else if let Some(inner) = strip_pair(rest, "{", "}") {
        (Kind::Decision, inner)
    } else if let Some(inner) = strip_pair(rest, "(", ")") {
        (Kind::Round, inner)
    } else if let Some(inner) = strip_pair(rest, "[", "]") {
        (Kind::Process, inner)
    } else {
        (Kind::Round, rest)
    };

    let label = raw_label
        .trim()
        .trim_matches('"')
        .replace("<br/>", "\n")
        .replace("<br>", "\n");
    let key = if key.is_empty() {
        label
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    } else {
        key
    };
    Ok((key, Some(kind), Some(label)))
}

fn strip_pair<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    s.strip_prefix(open).and_then(|r| r.strip_suffix(close))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::validate_sheet;

    #[test]
    fn mermaid_import_with_subgraph_shapes_and_roundtrip() {
        let src = r#"
flowchart LR
    U([User]) -->|HTTPS| GW[API Gateway]
    subgraph Core["Core Services"]
        AUTH(Auth Service)
        API[Diagram Engine]
    end
    GW -->|JWT| AUTH
    GW -->|REST| API
    API -.->|Cache| DB[(PostgreSQL)]
    API --> CHK{Valid?}
"#;
        let sheet = decode(src).expect("decode mermaid");
        assert!(sheet.nodes.len() >= 7);
        assert_eq!(sheet.links.len(), 5);
        assert!(
            sheet
                .nodes
                .iter()
                .any(|n| n.kind == Kind::Container && n.text == "Core Services"),
            "subgraph should map to Container"
        );
        assert!(
            sheet
                .nodes
                .iter()
                .any(|n| n.kind == Kind::Store && n.text == "PostgreSQL"),
            "[(...)] should map to Store"
        );
        assert!(
            sheet
                .nodes
                .iter()
                .any(|n| n.kind == Kind::Decision && n.text == "Valid?"),
            "{{...}} should map to Decision"
        );
        assert!(
            validate_sheet(&sheet).overlapping_pairs.is_empty(),
            "imported Mermaid should be auto-laid out with zero overlaps"
        );

        let exported = encode(&sheet);
        assert!(exported.starts_with("flowchart "));
        assert!(exported.contains("subgraph "));
        assert!(exported.contains("PostgreSQL"));
        assert!(exported.contains("-.->"));

        let redecoded = decode(&exported).expect("re-decode exported mermaid");
        assert_eq!(redecoded.links.len(), sheet.links.len());
    }

    #[test]
    fn mermaid_handles_multibyte_unicode_labels() {
        let src =
            "flowchart TD\n  A([Đăng nhập]) -->|Hợp lệ| B[Trang chủ]\n  B -.->|Lỗi| C{Thử lại?}\n";
        let sheet = decode(src).expect("decode Vietnamese mermaid");
        assert_eq!(sheet.nodes.len(), 3);
        assert_eq!(sheet.links.len(), 2);
        assert!(sheet.nodes.iter().any(|n| n.text == "Đăng nhập"));
        assert!(sheet.links.iter().any(|l| l.text == "Hợp lệ"));
    }

    #[test]
    fn mermaid_nested_subgraphs_roundtrip_cleanly() {
        let src = r#"
flowchart LR
    Client([Browser]) --> API
    subgraph Cloud["Cloud Platform"]
        subgraph Core["Core Cluster"]
            API[API Server]
            Worker[Export Worker]
        end
        DB[(PostgreSQL)]
    end
    API --> Worker
    API --> DB
"#;
        let sheet = decode(src).expect("decode nested subgraphs");
        let report = validate_sheet(&sheet);
        assert!(
            report.is_clean(),
            "nested subgraph layout should be clean, got {report:?}"
        );

        let cloud = sheet
            .nodes
            .iter()
            .find(|n| n.text == "Cloud Platform")
            .unwrap();
        let core = sheet
            .nodes
            .iter()
            .find(|n| n.text == "Core Cluster")
            .unwrap();
        let api = sheet.nodes.iter().find(|n| n.text == "API Server").unwrap();
        let worker = sheet
            .nodes
            .iter()
            .find(|n| n.text == "Export Worker")
            .unwrap();
        assert!(cloud.rect.contains_rect(core.rect));
        assert!(core.rect.contains_rect(api.rect));
        assert!(core.rect.contains_rect(worker.rect));

        let exported = encode(&sheet);
        assert!(exported.contains("Cloud Platform"));
        assert!(exported.contains("Core Cluster"));
        assert!(exported.contains("API Server"));
        assert!(exported.contains("Export Worker"));

        let redecoded = decode(&exported).expect("re-decode nested subgraphs");
        assert_eq!(redecoded.nodes.len(), sheet.nodes.len());
        assert_eq!(redecoded.links.len(), sheet.links.len());
    }
}

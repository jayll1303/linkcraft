//! Two-way Mermaid code-to-diagram parser and serializer for `flowchart` /
//! `graph`, `erDiagram` (see [`er`]), `classDiagram` (see [`class`]) and
//! `sequenceDiagram` (see [`mod@sequence`]).
//! Supports `TD`/`TB`/`LR`/`RL`/`BT`, common node shapes, `subgraph ... end`
//! containers, edge labels/styles, and automatic hierarchical layout on import.
//!
//! Manual layout survives text round-trips: `encode` appends `%% @pos` and
//! `%% @route` comment lines (ignored by Mermaid renderers), and `decode`
//! restores them. Nodes without a saved position are placed next to their
//! neighbours, so editing the text never scrambles a hand-tuned diagram.

mod class;
mod er;
mod sequence;

use crate::{
    layout::{self, Direction},
    model::{Id, Kind, Link, Node, Sheet, MAX_EXTENT},
};
use eframe::egui::{pos2, vec2, Pos2, Rect};
use std::collections::{HashMap, HashSet};

const LAYOUT_NOTE: &str =
    "%% linkcraft layout: restores manual positions on import; safe to delete";
const PLACE_GAP: f32 = 70.0;

/// Parse Mermaid `flowchart` or `graph` syntax into a laid-out `Sheet`.
pub fn decode(source: &str) -> Result<Sheet, String> {
    decode_with_prior(source, None)
}

/// Like [`decode`], but nodes whose key also exists in `prior` keep their
/// position from `prior` unless the text carries its own `%% @pos` line.
/// Used by live sync and repeated AI imports so edits never reset the layout.
pub fn decode_with_prior(source: &str, prior: Option<&Sheet>) -> Result<Sheet, String> {
    let mut saved = SavedLayout::default();
    for line in source.lines() {
        if let Some(directive) = line.trim().strip_prefix("%%") {
            saved.parse_line(directive.trim());
        }
    }
    let flavor = header_flavor(source)
        .or(saved.flavor)
        .unwrap_or(Flavor::Flowchart);
    let (mut sheet, dir) = match flavor {
        Flavor::Flowchart => parse_flowchart(source)?,
        Flavor::Er => er::parse(source)?,
        Flavor::Class => class::parse(source)?,
        // Order is position here, so it restores its own layout.
        Flavor::Sequence => return sequence::decode(source, saved, prior),
    };
    if let Some(prior) = prior {
        saved.merge_prior(prior);
    }
    if !restore_layout(&mut sheet, &saved, dir) {
        layout::apply(&mut sheet, dir);
    }
    Ok(sheet)
}

/// Kind of Mermaid diagram. `encode` picks one from the sheet; `decode` reads
/// it from the header line (or a `%% @type` line when the header is missing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    Flowchart,
    Er,
    Class,
    Sequence,
}

impl Flavor {
    pub fn as_str(self) -> &'static str {
        match self {
            Flavor::Flowchart => "flowchart",
            Flavor::Er => "er",
            Flavor::Class => "class",
            Flavor::Sequence => "sequence",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "flowchart" | "graph" => Some(Flavor::Flowchart),
            "er" | "erdiagram" => Some(Flavor::Er),
            "class" | "classdiagram" => Some(Flavor::Class),
            "sequence" | "sequencediagram" => Some(Flavor::Sequence),
            _ => None,
        }
    }
}

/// Lines that carry diagram content: YAML front matter, blank lines and
/// whole-line `%%` comments are dropped, trailing `%%` comments are cut.
fn content_lines(source: &str) -> impl Iterator<Item = &str> {
    let mut lines = source.lines().peekable();
    if lines.peek().is_some_and(|l| l.trim() == "---") {
        lines.next();
        for l in lines.by_ref() {
            if l.trim() == "---" {
                break;
            }
        }
    }
    lines.filter_map(|raw| {
        let line = raw.split("%%").next().unwrap_or("").trim();
        (!line.is_empty()).then_some(line)
    })
}

fn header_flavor(source: &str) -> Option<Flavor> {
    let first = content_lines(source).next()?.to_ascii_lowercase();
    if first.starts_with("erdiagram") {
        Some(Flavor::Er)
    } else if first.starts_with("classdiagram") {
        Some(Flavor::Class)
    } else if first.starts_with("sequencediagram") {
        Some(Flavor::Sequence)
    } else if first.starts_with("flowchart") || first.starts_with("graph") {
        Some(Flavor::Flowchart)
    } else {
        None
    }
}

/// `direction TB|LR|...` lines, shared by every diagram type.
fn parse_direction(line: &str) -> Option<Direction> {
    let mut parts = line.split_whitespace();
    parts
        .next()
        .filter(|w| w.eq_ignore_ascii_case("direction"))
        .and(parts.next())
        .map(Direction::parse)
}

fn parse_flowchart(source: &str) -> Result<(Sheet, Direction), String> {
    let mut sheet = Sheet::blank("Mermaid Diagram");
    let mut dir = Direction::TopDown;
    let mut key_to_id: HashMap<String, Id> = HashMap::new();
    let mut container_stack: Vec<Id> = Vec::new();
    let mut saw_header = false;

    for raw_line in source.lines() {
        if raw_line.trim().starts_with("%%") {
            continue;
        }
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
            cont.key = sg_key.clone();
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
    Ok((sheet, dir))
}

/// Positions and routes recovered from `%% @pos` / `%% @route` lines or a prior sheet.
#[derive(Default)]
struct SavedLayout {
    flavor: Option<Flavor>,
    pos: HashMap<String, Rect>,
    routes: Vec<(String, String, Vec<Pos2>)>,
}

impl SavedLayout {
    fn parse_line(&mut self, line: &str) {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("@type") => self.flavor = parts.next().and_then(Flavor::parse),
            Some("@pos") => {
                let Some(key) = parts.next() else { return };
                let nums: Vec<f32> = parts.filter_map(parse_finite).collect();
                if let [x, y, w, h] = nums[..] {
                    if w > 0. && h > 0. {
                        let r = Rect::from_min_size(
                            pos2(x, y),
                            vec2(w.min(MAX_EXTENT), h.min(MAX_EXTENT)),
                        );
                        self.pos.insert(key.to_owned(), r);
                    }
                }
            }
            Some("@route") => {
                let (Some(a), Some(b)) = (parts.next(), parts.next()) else {
                    return;
                };
                let pts: Vec<Pos2> = parts
                    .filter_map(|p| {
                        let (x, y) = p.split_once(',')?;
                        Some(pos2(parse_finite(x)?, parse_finite(y)?))
                    })
                    .collect();
                // An empty route keeps the order of parallel links between the same pair.
                self.routes.push((a.to_owned(), b.to_owned(), pts));
            }
            _ => {}
        }
    }

    /// Fill in anything the text did not specify from the diagram already on screen.
    fn merge_prior(&mut self, prior: &Sheet) {
        let text_routes: HashSet<(String, String)> = self
            .routes
            .iter()
            .map(|(a, b, _)| (a.clone(), b.clone()))
            .collect();
        for n in prior.nodes.iter().filter(|n| !n.key.is_empty()) {
            self.pos.entry(n.key.clone()).or_insert(n.rect);
        }
        let routed = routed_pairs(&prior.links);
        for l in prior
            .links
            .iter()
            .filter(|l| routed.contains(&(l.from, l.to)))
        {
            let (Some(a), Some(b)) = (prior.node(l.from), prior.node(l.to)) else {
                continue;
            };
            if a.key.is_empty() || b.key.is_empty() {
                continue;
            }
            let pair = (a.key.clone(), b.key.clone());
            if !text_routes.contains(&pair) {
                self.routes.push((pair.0, pair.1, l.waypoints.clone()));
            }
        }
    }
}

fn parse_finite(s: &str) -> Option<f32> {
    s.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() < 1_000_000.)
}

/// Apply saved positions; place unsaved nodes beside their neighbours and fit
/// containers around their children. Returns `false` when nothing was saved,
/// so the caller falls back to a full auto-layout.
fn restore_layout(sheet: &mut Sheet, saved: &SavedLayout, dir: Direction) -> bool {
    let mut fixed: HashSet<Id> = HashSet::new();
    for n in &mut sheet.nodes {
        if let Some(r) = saved.pos.get(&n.key).filter(|_| !n.key.is_empty()) {
            n.rect = *r;
            fixed.insert(n.id);
        }
    }
    if fixed.is_empty() {
        return false;
    }
    let restored = fixed.clone();

    let parents: HashSet<Id> = sheet.nodes.iter().filter_map(|n| n.parent).collect();
    let pending: Vec<Id> = sheet
        .nodes
        .iter()
        .filter(|n| !fixed.contains(&n.id) && !parents.contains(&n.id))
        .map(|n| n.id)
        .collect();
    for id in pending {
        let rect = place_new_node(sheet, id, &fixed, dir);
        if let Some(n) = sheet.nodes.iter_mut().find(|n| n.id == id) {
            n.rect = rect;
        }
        fixed.insert(id);
    }

    fit_containers(sheet, &restored);

    // Waypoints only make sense when both endpoints kept their saved positions.
    let mut used = vec![false; saved.routes.len()];
    let key_of: HashMap<Id, &str> = sheet.nodes.iter().map(|n| (n.id, n.key.as_str())).collect();
    for l in &mut sheet.links {
        if !restored.contains(&l.from) || !restored.contains(&l.to) {
            continue;
        }
        let (Some(&a), Some(&b)) = (key_of.get(&l.from), key_of.get(&l.to)) else {
            continue;
        };
        if let Some(i) = (0..saved.routes.len())
            .find(|&i| !used[i] && saved.routes[i].0 == a && saved.routes[i].1 == b)
        {
            used[i] = true;
            l.waypoints = saved.routes[i].2.clone();
        }
    }
    true
}

fn place_new_node(sheet: &Sheet, id: Id, fixed: &HashSet<Id>, dir: Direction) -> Rect {
    let size = sheet.node(id).map_or(vec2(156., 68.), |n| n.rect.size());
    // Prefer the node it comes from, then the node it leads to.
    let neighbour = sheet
        .links
        .iter()
        .filter(|l| l.to == id && fixed.contains(&l.from))
        .map(|l| (l.from, true))
        .chain(
            sheet
                .links
                .iter()
                .filter(|l| l.from == id && fixed.contains(&l.to))
                .map(|l| (l.to, false)),
        )
        .find_map(|(nid, after)| sheet.node(nid).map(|n| (n.rect, after)));

    let mut r = match neighbour {
        Some((a, after)) => {
            let min = match (dir, after) {
                (Direction::LeftRight, true) => {
                    pos2(a.max.x + PLACE_GAP, a.center().y - size.y / 2.)
                }
                (Direction::LeftRight, false) => {
                    pos2(a.min.x - PLACE_GAP - size.x, a.center().y - size.y / 2.)
                }
                (Direction::TopDown, true) => pos2(a.center().x - size.x / 2., a.max.y + PLACE_GAP),
                (Direction::TopDown, false) => {
                    pos2(a.center().x - size.x / 2., a.min.y - PLACE_GAP - size.y)
                }
            };
            Rect::from_min_size(min, size)
        }
        None => {
            let bounds = sheet
                .nodes
                .iter()
                .filter(|n| fixed.contains(&n.id))
                .fold(Rect::NOTHING, |b, n| b.union(n.rect));
            Rect::from_min_size(pos2(bounds.min.x, bounds.max.y + PLACE_GAP), size)
        }
    };

    // Slide along the cross axis until the new node no longer covers anything.
    for _ in 0..256 {
        let hit = sheet
            .nodes
            .iter()
            .filter(|n| fixed.contains(&n.id) && n.id != id && !sheet.is_ancestor(n.id, id))
            .find(|n| n.rect.expand(PLACE_GAP / 3.).intersects(r))
            .map(|n| n.rect);
        let Some(hit) = hit else { break };
        r = match dir {
            Direction::TopDown => r.translate(vec2(hit.max.x + PLACE_GAP / 2. - r.min.x, 0.)),
            Direction::LeftRight => r.translate(vec2(0., hit.max.y + PLACE_GAP / 2. - r.min.y)),
        };
    }
    Rect::from_min_size(pos2(snap(r.min.x), snap(r.min.y)), size)
}

/// Grow (or create) container rectangles so they enclose their children,
/// deepest containers first. Saved container sizes are kept when they fit.
fn fit_containers(sheet: &mut Sheet, restored: &HashSet<Id>) {
    let mut containers: Vec<(usize, Id)> = sheet
        .nodes
        .iter()
        .filter(|n| sheet.nodes.iter().any(|c| c.parent == Some(n.id)))
        .map(|n| {
            let mut depth = 0;
            let mut cur = n.id;
            while let Some(p) = sheet.node(cur).and_then(|c| c.parent) {
                depth += 1;
                cur = p;
                if depth > 64 {
                    break;
                }
            }
            (depth, n.id)
        })
        .collect();
    containers.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, cid) in containers {
        let kids = sheet
            .nodes
            .iter()
            .filter(|n| n.parent == Some(cid))
            .fold(Rect::NOTHING, |b, n| b.union(n.rect));
        if !kids.is_finite() {
            continue;
        }
        let needed = Rect::from_min_max(kids.min - vec2(28., 52.), kids.max + vec2(28., 26.));
        if let Some(c) = sheet.nodes.iter_mut().find(|n| n.id == cid) {
            c.rect = if restored.contains(&cid) {
                c.rect.union(needed)
            } else {
                needed
            };
        }
    }
}

/// Append member lines to a class / entity box and size it to fit them.
fn class_box(n: &mut Node, members: &[String]) {
    for m in members {
        n.text.push('\n');
        n.text.push_str(m);
    }
    let fit = crate::model::class_size(&n.text, n.size);
    let size = if n.text.contains('\n') {
        fit
    } else {
        // A bare name keeps the classic three-band box, widened to fit the name.
        let classic = Kind::Class.size();
        vec2(classic.x.max(fit.x), classic.y)
    };
    n.rect = Rect::from_min_size(n.rect.min, size);
}

fn snap(v: f32) -> f32 {
    (v / 10.0).round() * 10.0
}

/// Serialize a LinkCraft `Sheet` into Mermaid, followed by `%% @pos` /
/// `%% @route` lines that preserve the manual layout. The diagram type comes
/// from [`flavor_of`]; use [`encode_as`] to force one.
pub fn encode(sheet: &Sheet) -> String {
    encode_as(sheet, flavor_of(sheet))
}

/// The diagram type a sheet reads best as: `sequenceDiagram` when it is made of
/// life lines, `erDiagram` when it has crow's-foot
/// ends or entity attribute lines (and no groups), `classDiagram` when it has
/// UML ends or every shape is a class box (and no link touches a group),
/// otherwise `flowchart`.
pub fn flavor_of(sheet: &Sheet) -> Flavor {
    if crate::sequence::is_sequence(sheet) {
        return Flavor::Sequence;
    }
    // ER has no grouping and class diagrams cannot link to a namespace, so a
    // sheet only takes those forms when nothing would be dropped.
    let groups: HashSet<Id> = sheet
        .nodes
        .iter()
        .filter(|n| n.kind == Kind::Container)
        .map(|n| n.id)
        .chain(sheet.nodes.iter().filter_map(|n| n.parent))
        .collect();
    let er_ok = groups.is_empty();
    let class_ok = !sheet
        .links
        .iter()
        .any(|l| groups.contains(&l.from) || groups.contains(&l.to));
    if er_ok
        && sheet
            .links
            .iter()
            .any(|l| l.heads.iter().any(|h| h.is_er()))
    {
        return Flavor::Er;
    }
    if !class_ok {
        return Flavor::Flowchart;
    }
    if sheet
        .links
        .iter()
        .any(|l| l.heads.iter().any(|h| h.is_uml()))
    {
        return Flavor::Class;
    }
    let mut boxes = sheet.nodes.iter().filter(|n| n.kind != Kind::Container);
    let all_class = boxes.clone().next().is_some() && boxes.all(|n| n.kind == Kind::Class);
    if !all_class {
        return Flavor::Flowchart;
    }
    let members: Vec<&str> = sheet
        .nodes
        .iter()
        .filter(|n| n.kind == Kind::Class)
        .flat_map(|n| n.text.lines().skip(1))
        .collect();
    if er_ok && !members.is_empty() && members.iter().all(|m| er::is_attribute_line(m)) {
        Flavor::Er
    } else {
        Flavor::Class
    }
}

/// [`encode`] with a chosen diagram type.
pub fn encode_as(sheet: &Sheet, flavor: Flavor) -> String {
    if flavor == Flavor::Sequence {
        return sequence::encode(sheet);
    }
    let mut out = String::new();
    let dir = infer_direction(sheet);
    // Nodes in the order they appear in the text, which is also the order `decode`
    // creates them in; `%% @pos` follows it so re-encoding is stable.
    let mut order: Vec<Id> = Vec::with_capacity(sheet.nodes.len());
    let id_to_key = match flavor {
        Flavor::Flowchart => {
            let keys = assign_keys(sheet, is_valid_key);
            encode_flowchart(sheet, dir, &keys, &mut order, &mut out);
            keys
        }
        Flavor::Er => er::encode(sheet, dir, &mut order, &mut out),
        Flavor::Class => class::encode(sheet, dir, &mut order, &mut out),
        Flavor::Sequence => unreachable!("written above"),
    };
    if order.is_empty() {
        return out;
    }
    out.push('\n');
    out.push_str(LAYOUT_NOTE);
    out.push('\n');
    if flavor != Flavor::Flowchart {
        out.push_str(&format!("%% @type {}\n", flavor.as_str()));
    }
    for n in order.iter().filter_map(|&id| sheet.node(id)) {
        let r = n.rect;
        out.push_str(&format!(
            "%% @pos {} {} {} {} {}\n",
            id_to_key[&n.id],
            fmt_num(r.min.x),
            fmt_num(r.min.y),
            fmt_num(r.width()),
            fmt_num(r.height())
        ));
    }
    let emitted: HashSet<Id> = order.iter().copied().collect();
    let routed = routed_pairs(&sheet.links);
    for l in sheet
        .links
        .iter()
        .filter(|l| routed.contains(&(l.from, l.to)))
    {
        let (Some(a), Some(b)) = (id_to_key.get(&l.from), id_to_key.get(&l.to)) else {
            continue;
        };
        if !emitted.contains(&l.from) || !emitted.contains(&l.to) {
            continue;
        }
        let mut line = format!("%% @route {a} {b}");
        for p in &l.waypoints {
            line.push_str(&format!(" {},{}", fmt_num(p.x), fmt_num(p.y)));
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn encode_flowchart(
    sheet: &Sheet,
    dir: Direction,
    id_to_key: &HashMap<Id, String>,
    order: &mut Vec<Id>,
    out: &mut String,
) {
    out.push_str(match dir {
        Direction::LeftRight => "flowchart LR\n",
        Direction::TopDown => "flowchart TD\n",
    });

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

    let mut visited: HashSet<Id> = HashSet::new();
    for n in &top_nodes {
        emit_node(
            n,
            1,
            id_to_key,
            &children_by_parent,
            &mut visited,
            order,
            out,
        );
    }
    // Emit any remaining nodes (e.g. if a malformed parent cycle existed).
    for n in &sheet.nodes {
        if !visited.contains(&n.id) {
            emit_node(
                n,
                1,
                id_to_key,
                &children_by_parent,
                &mut visited,
                order,
                out,
            );
        }
    }

    for l in &sheet.links {
        let (Some(a), Some(b)) = (id_to_key.get(&l.from), id_to_key.get(&l.to)) else {
            continue;
        };
        // Mermaid has no start-only arrow; it becomes a plain arrow but keeps its dash style.
        let both = l.start_arrow && l.arrow;
        let head = l.start_arrow || l.arrow;
        let op = match (both, l.dashed, head) {
            (true, false, _) => "<-->",
            (true, true, _) => "<-.->",
            (false, true, true) => "-.->",
            (false, true, false) => "-.-",
            (false, false, true) => "-->",
            (false, false, false) => "---",
        };
        let lbl = clean_label(&l.text).replace('|', "/");
        if lbl.is_empty() {
            out.push_str(&format!("    {a} {op} {b}\n"));
        } else {
            out.push_str(&format!("    {a} {op}|\"{lbl}\"| {b}\n"));
        }
    }
}

/// Endpoint pairs with at least one routed link. Every link of such a pair gets a
/// `%% @route` line (possibly empty) so parallel links keep their own waypoints.
fn routed_pairs(links: &[Link]) -> HashSet<(Id, Id)> {
    links
        .iter()
        .filter(|l| !l.waypoints.is_empty())
        .map(|l| (l.from, l.to))
        .collect()
}

fn fmt_num(v: f32) -> String {
    let r = (v * 10.).round() / 10.;
    if r.fract() == 0. {
        format!("{}", r as i64)
    } else {
        format!("{r:.1}")
    }
}

const RESERVED_KEYS: &[&str] = &[
    "end",
    "subgraph",
    "graph",
    "flowchart",
    "style",
    "class",
    "classdef",
    "click",
    "direction",
    "linkstyle",
    "default",
];

fn is_valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !RESERVED_KEYS.contains(&k.to_ascii_lowercase().as_str())
}

/// Give every node a unique Mermaid key: its stored key when usable, else a
/// slug of its label, else `N<index>`. Stable keys keep text diffs small.
fn assign_keys(sheet: &Sheet, valid: fn(&str) -> bool) -> HashMap<Id, String> {
    let mut taken: HashSet<String> = HashSet::new();
    let mut out = HashMap::new();
    // Stored keys win first so they never get displaced by a slug.
    for n in &sheet.nodes {
        if valid(&n.key) && taken.insert(n.key.clone()) {
            out.insert(n.id, n.key.clone());
        }
    }
    for (idx, n) in sheet.nodes.iter().enumerate() {
        if out.contains_key(&n.id) {
            continue;
        }
        let slug: String = n
            .text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .take(4)
            .collect::<Vec<_>>()
            .join("_");
        let base = if valid(&slug) && !slug.starts_with(|c: char| c.is_ascii_digit()) {
            slug
        } else {
            format!("N{}", idx + 1)
        };
        let mut key = base.clone();
        let mut i = 2;
        while !taken.insert(key.clone()) {
            key = format!("{base}_{i}");
            i += 1;
        }
        out.insert(n.id, key);
    }
    out
}

fn emit_node(
    n: &Node,
    depth: usize,
    id_to_key: &HashMap<Id, String>,
    children_by_parent: &HashMap<Id, Vec<&Node>>,
    visited: &mut HashSet<Id>,
    order: &mut Vec<Id>,
    out: &mut String,
) {
    if !visited.insert(n.id) {
        return;
    }
    order.push(n.id);
    let indent = "    ".repeat(depth);
    let key = &id_to_key[&n.id];
    if n.kind == Kind::Container || children_by_parent.contains_key(&n.id) {
        let title = clean_label(&n.text);
        out.push_str(&format!("{indent}subgraph {key}[\"{title}\"]\n"));
        if let Some(kids) = children_by_parent.get(&n.id) {
            for kid in kids {
                emit_node(
                    kid,
                    depth + 1,
                    id_to_key,
                    children_by_parent,
                    visited,
                    order,
                    out,
                );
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

/// Mermaid label text: no `"` (Mermaid has no escape for it inside quotes),
/// line breaks spelled `<br>` and `%%` spelled `#37;#37;`; `decode` reverses both.
fn clean_label(s: &str) -> String {
    s.replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace('"', "'")
        .trim()
        .replace('\n', "<br>")
        // `%%` starts a comment that would cut the line; spell it as entities.
        .replace("%%", "#37;#37;")
}

fn decode_label(s: &str) -> String {
    s.trim()
        .trim_matches('"')
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace("#37;", "%")
        .trim()
        .to_string()
}

fn format_node(key: &str, n: &Node) -> String {
    // An empty label stays empty (`A[""]`) instead of turning into the key.
    let text = clean_label(&n.text);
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
        let raw = bracket.trim().trim_end_matches(']').trim();
        let title = decode_label(raw);
        // `K[""]` is an intentionally empty title; a bare `K[]` falls back to the key.
        let title = if title.is_empty() && raw.is_empty() {
            key.clone()
        } else {
            title
        };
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
                                    let lbl = decode_label(&after_pipe[..end_pipe]);
                                    (lbl, &after_pipe[end_pipe + 1..])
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

/// `A[Label]`, `A(Label)`, `A{Label}` or a bare node id such as `A`.
fn looks_like_node_decl(s: &str) -> bool {
    let starts_ok = s
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let bare_id = s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    starts_ok && (bare_id || s.contains('[') || s.contains('(') || s.contains('{'))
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
    node.key = key.clone();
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

    let label = decode_label(raw_label);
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

    fn node_by_text<'a>(s: &'a Sheet, text: &str) -> &'a Node {
        s.nodes.iter().find(|n| n.text == text).unwrap()
    }

    #[test]
    fn manual_layout_survives_text_roundtrip() {
        let mut sheet = decode("flowchart LR\n  A[Start] --> B[Work] --> C[Done]\n").unwrap();
        // Simulate the user dragging B far away and bending the A->B connector.
        let b = sheet.nodes.iter_mut().find(|n| n.text == "Work").unwrap();
        b.rect = Rect::from_min_size(pos2(900., 420.), vec2(200., 90.));
        let bid = b.id;
        let link = sheet.links.iter_mut().find(|l| l.to == bid).unwrap();
        link.waypoints = vec![pos2(500., 120.), pos2(500., 460.)];

        let text = encode(&sheet);
        assert!(
            text.contains("A[\"Start\"]"),
            "original keys are kept: {text}"
        );
        assert!(text.contains("%% @pos B 900 420 200 90"), "{text}");
        assert!(text.contains("%% @route A B 500,120 500,460"), "{text}");

        let back = decode(&text).unwrap();
        for n in &sheet.nodes {
            let m = node_by_text(&back, &n.text);
            assert_eq!(m.rect, n.rect, "{} moved after round-trip", n.text);
            assert_eq!(m.key, n.key);
        }
        let l = back
            .links
            .iter()
            .find(|l| l.to == node_by_text(&back, "Work").id)
            .unwrap();
        assert_eq!(l.waypoints, vec![pos2(500., 120.), pos2(500., 460.)]);
        // Encoding again is byte-for-byte stable.
        assert_eq!(encode(&back), text);
    }

    #[test]
    fn new_node_added_in_text_keeps_existing_layout() {
        let sheet = decode("flowchart TD\n  A[Start] --> B[Review]\n  B --> C[Ship]\n").unwrap();
        let mut text = encode(&sheet);
        // An AI agent appends a branch without touching the layout comments.
        text = text.replacen("    A --> B\n", "    A --> B\n    B --> D[Rework]\n", 1);
        assert!(text.contains("D[Rework]"), "{text}");

        let back = decode(&text).unwrap();
        for label in ["Start", "Review", "Ship"] {
            assert_eq!(
                node_by_text(&back, label).rect,
                node_by_text(&sheet, label).rect
            );
        }
        let rework = node_by_text(&back, "Rework");
        let review = node_by_text(&back, "Review");
        assert!(
            rework.rect.min.y > review.rect.max.y,
            "placed after its source (TD)"
        );
        assert!(
            validate_sheet(&back).overlapping_pairs.is_empty(),
            "new node must not cover existing ones"
        );
    }

    #[test]
    fn live_sync_uses_prior_positions_without_layout_comments() {
        let mut prior = decode("flowchart LR\n  A[One] --> B[Two]\n").unwrap();
        let a = prior.nodes.iter_mut().find(|n| n.key == "A").unwrap();
        a.rect = a.rect.translate(vec2(0., 300.));
        let moved = a.rect;

        let next = decode_with_prior(
            "flowchart LR\n  A[One renamed] --> B[Two]\n  B --> C[Three]\n",
            Some(&prior),
        )
        .unwrap();
        assert_eq!(node_by_text(&next, "One renamed").rect, moved);
        assert_eq!(
            node_by_text(&next, "Two").rect,
            node_by_text(&prior, "Two").rect
        );
        assert!(validate_sheet(&next).overlapping_pairs.is_empty());
    }

    #[test]
    fn subgraph_grows_around_restored_children() {
        let src = "flowchart LR\n  subgraph Core[\"Core\"]\n    A[Api]\n    W[Worker]\n  end\n  A --> W\n";
        let mut sheet = decode(src).unwrap();
        let w = sheet.nodes.iter_mut().find(|n| n.key == "W").unwrap();
        w.rect = w.rect.translate(vec2(400., 0.));
        let back = decode(&encode(&sheet)).unwrap();
        let core = back.nodes.iter().find(|n| n.key == "Core").unwrap();
        for k in ["A", "W"] {
            let kid = back.nodes.iter().find(|n| n.key == k).unwrap();
            assert!(
                core.rect.contains_rect(kid.rect),
                "{k} escaped its container"
            );
        }
    }

    #[test]
    fn generated_keys_are_unique_valid_and_readable() {
        let mut s = Sheet::blank("Keys");
        for (i, label) in [
            "API Gateway",
            "API Gateway",
            "end",
            "Đăng nhập",
            "2nd step",
            "",
        ]
        .iter()
        .enumerate()
        {
            let mut n = Node::new(s.next(), Kind::Process, pos2(200. * i as f32, 0.), 1);
            n.text = (*label).into();
            s.nodes.push(n);
        }
        let keys = assign_keys(&s, is_valid_key);
        let vals: HashSet<&String> = keys.values().collect();
        assert_eq!(vals.len(), s.nodes.len(), "keys must be unique: {keys:?}");
        assert!(vals.contains(&"API_Gateway".to_string()));
        assert!(vals.contains(&"API_Gateway_2".to_string()));
        assert!(keys.values().all(|k| is_valid_key(k)), "{keys:?}");
        // The reserved word `end` must never become a node key.
        assert!(!vals.contains(&"end".to_string()));
        assert!(decode(&encode(&s)).is_ok());
    }

    #[test]
    fn keys_survive_drawio_save_and_reload() {
        let sheet = decode("flowchart LR\n  Gateway[GW] --> Db[(Store)]\n").unwrap();
        let xml = crate::drawio::encode(std::slice::from_ref(&sheet));
        let loaded = crate::drawio::decode(&xml).unwrap();
        let keys: HashSet<String> = loaded.pages[0]
            .nodes
            .iter()
            .map(|n| n.key.clone())
            .collect();
        assert!(keys.contains("Gateway") && keys.contains("Db"), "{keys:?}");
        assert!(encode(&loaded.pages[0]).contains("Gateway --> Db"));
    }

    #[test]
    fn malformed_layout_comments_are_ignored() {
        let src = "flowchart TD\n  A --> B\n%% @pos A nan 1 2 3\n%% @pos B 1 2\n%% @pos\n%% @route A\n%% @route A B x,y\n%% @pos A 1e30 0 10 10\n";
        let sheet = decode(src).unwrap();
        assert_eq!(sheet.nodes.len(), 2);
        assert!(validate_sheet(&sheet).overlapping_pairs.is_empty());
    }

    fn two_nodes(a: &str, b: &str) -> Sheet {
        let mut s = Sheet::blank("P");
        for (i, t) in [a, b].iter().enumerate() {
            let mut n = Node::new(
                i as Id + 1,
                Kind::Process,
                pos2(100. + 300. * i as f32, 100.),
                1,
            );
            n.text = (*t).into();
            n.key = format!("K{i}");
            s.nodes.push(n);
        }
        s
    }

    #[test]
    fn empty_labels_stay_empty() {
        let mut s = two_nodes("", "");
        s.nodes[1].kind = Kind::Container;
        let text = encode(&s);
        assert!(text.contains("K0[\"\"]"), "{text}");
        assert!(text.contains("subgraph K1[\"\"]"), "{text}");
        let back = decode(&text).unwrap();
        assert!(back.nodes.iter().all(|n| n.text.is_empty()));
        // A bare `subgraph K[]` still falls back to its key.
        let bare = decode("flowchart LR\n subgraph G[]\n A\n end\n").unwrap();
        assert_eq!(bare.nodes[0].text, "G");
    }

    #[test]
    fn multi_line_labels_round_trip_through_br() {
        let mut s = two_nodes("line one\nline two", "<br>lead");
        s.links.push(Link::new(9, 1, 2));
        s.links[0].text = "yes\nno".into();
        let text = encode(&s);
        assert!(text.contains("line one<br>line two"), "{text}");
        let back = decode(&text).unwrap();
        assert_eq!(back.nodes[0].text, "line one\nline two");
        assert_eq!(back.nodes[1].text, "lead");
        assert_eq!(back.links[0].text, "yes\nno");
        assert_eq!(encode(&back), text);
    }

    #[test]
    fn dashed_start_only_arrow_keeps_its_dash() {
        let mut s = two_nodes("a", "b");
        let mut l = Link::new(9, 1, 2);
        l.dashed = true;
        l.start_arrow = true;
        l.arrow = false;
        s.links.push(l);
        let text = encode(&s);
        assert!(text.contains("K0 -.-> K1"), "{text}");
        assert!(decode(&text).unwrap().links[0].dashed);
    }

    #[test]
    fn parallel_links_keep_their_own_waypoints() {
        let mut s = two_nodes("a", "b");
        s.links.push(Link::new(9, 1, 2));
        let mut routed = Link::new(10, 1, 2);
        routed.waypoints = vec![pos2(250., 300.)];
        s.links.push(routed);
        let text = encode(&s);
        assert!(text.contains("%% @route K0 K1\n"), "{text}");
        let back = decode(&text).unwrap();
        assert!(back.links[0].waypoints.is_empty());
        assert_eq!(back.links[1].waypoints, vec![pos2(250., 300.)]);
        // Same through a prior sheet when the text lost its layout comments.
        let bare: String = text
            .lines()
            .filter(|l| !l.starts_with("%%"))
            .map(|l| format!("{l}\n"))
            .collect();
        let again = decode_with_prior(&bare, Some(&back)).unwrap();
        assert!(again.links[0].waypoints.is_empty());
        assert_eq!(again.links[1].waypoints, vec![pos2(250., 300.)]);
    }

    #[test]
    fn layout_lines_follow_text_order_so_reencoding_is_stable() {
        let mut s = Sheet::blank("P");
        let mut group = Node::new(1, Kind::Container, pos2(0., 0.), 1);
        group.key = "G".into();
        group.rect = Rect::from_min_max(pos2(-100., -100.), pos2(400., 300.));
        let mut top = Node::new(2, Kind::Process, pos2(800., 0.), 1);
        top.key = "Top".into();
        let mut kid = Node::new(3, Kind::Process, pos2(100., 100.), 1);
        kid.key = "Kid".into();
        kid.parent = Some(1);
        s.nodes = vec![group, top, kid];
        let text = encode(&s);
        let order: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("%% @pos "))
            .map(|l| l.split(' ').next().unwrap())
            .collect();
        assert_eq!(order, ["G", "Kid", "Top"]);
        assert_eq!(encode(&decode(&text).unwrap()), text);
    }

    #[test]
    fn double_percent_in_labels_is_not_read_as_a_comment() {
        let mut s = two_nodes("50%% done", "100% sure");
        s.links.push(Link::new(9, 1, 2));
        s.links[0].text = "%%x".into();
        let text = encode(&s);
        assert!(text.contains("K0[\"50#37;#37; done\"]"), "{text}");
        assert!(text.contains("100% sure"), "single percent stays readable");
        let back = decode(&text).unwrap();
        assert_eq!(back.nodes[0].text, "50%% done");
        assert_eq!(back.nodes[1].text, "100% sure");
        assert_eq!(back.links[0].text, "%%x");
    }
}

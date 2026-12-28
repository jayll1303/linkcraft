//! Deterministic, pure-Rust hierarchical Auto-Layout (`TopDown` / `LeftRight`)
//! and diagram validation for AI agents and interactive cleanup.

use crate::model::{End, Id, Kind, Sheet};
use eframe::egui::{pos2, vec2, Rect};
use std::collections::{hash_map::Entry, BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    TopDown,
    LeftRight,
}

impl Direction {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "lr" | "rl" | "left_right" | "left-right" | "horizontal" => Self::LeftRight,
            _ => Self::TopDown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopDown => "top_down",
            Self::LeftRight => "left_right",
        }
    }
}

const GAP_X: f32 = 84.0;
const GAP_Y: f32 = 76.0;
const ORIGIN_X: f32 = 72.0;
const ORIGIN_Y: f32 = 68.0;
const CONTAINER_PAD_X: f32 = 28.0;
const CONTAINER_PAD_TOP: f32 = 52.0;
const CONTAINER_PAD_BOTTOM: f32 = 26.0;

/// Arrange all nodes on `sheet` using a cycle-safe layered layout.
/// Children of `Container` nodes are laid out inside their parent first, and
/// each container is resized to cleanly enclose its children before top-level
/// nodes and containers are positioned.
pub fn apply(sheet: &mut Sheet, dir: Direction) {
    arrange(sheet, dir, None);
}

/// The same from top to bottom for a diagram that nobody has arranged yet, with room
/// for its connectors: groups run the same way as the page, gaps grow with the number
/// of connectors in them, and shapes are near what they are connected to.
pub fn apply_with_room(sheet: &mut Sheet) {
    // Wider gaps only when the connectors are too close together otherwise.
    let mut best: Option<(usize, Sheet)> = None;
    for room in [1., 1.5, 2., 3.] {
        let mut wider = sheet.clone();
        arrange(&mut wider, Direction::TopDown, Some(room));
        let tight = crate::routing::tight_pairs(&wider);
        if best.as_ref().is_none_or(|(least, _)| tight < *least) {
            best = Some((tight, wider));
        }
        if tight == 0 {
            break;
        }
    }
    if let Some((_, arranged)) = best {
        *sheet = arranged;
    }
}

/// `room`: how wide the gaps are for connectors, or `None` for even gaps.
fn arrange(sheet: &mut Sheet, dir: Direction, room: Option<f32>) {
    if sheet.nodes.is_empty() {
        return;
    }
    if crate::sequence::is_sequence(sheet) {
        return crate::sequence::arrange(sheet);
    }

    // Clear stale manual waypoints so connectors route cleanly around new positions.
    for link in &mut sheet.links {
        link.waypoints.clear();
        for end in &mut link.ends {
            if matches!(end, End::Port { .. }) {
                *end = End::Auto;
            }
        }
    }

    let existing_ids: HashSet<Id> = sheet.nodes.iter().map(|n| n.id).collect();
    let raw_parent: HashMap<Id, Option<Id>> =
        sheet.nodes.iter().map(|n| (n.id, n.parent)).collect();

    // Build an acyclic parent map (breaking any malformed parent cycles deterministically).
    let mut parent_of: HashMap<Id, Option<Id>> = HashMap::with_capacity(sheet.nodes.len());
    for n in &sheet.nodes {
        let mut valid_parent = n.parent.filter(|p| *p != n.id && existing_ids.contains(p));
        if let Some(p) = valid_parent {
            let mut cur = Some(p);
            let mut seen = HashSet::from([n.id]);
            while let Some(c) = cur {
                if !seen.insert(c) {
                    // Cycle detected: detach this edge so both nodes remain reachable.
                    valid_parent = None;
                    break;
                }
                cur = raw_parent
                    .get(&c)
                    .copied()
                    .flatten()
                    .filter(|gp| existing_ids.contains(gp));
            }
        }
        parent_of.insert(n.id, valid_parent);
    }

    let mut children_by_parent: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let mut top_level: Vec<Id> = Vec::new();
    for n in &sheet.nodes {
        match parent_of.get(&n.id).copied().flatten() {
            Some(pid) => children_by_parent.entry(pid).or_default().push(n.id),
            None => top_level.push(n.id),
        }
    }

    // Compute depth for each container and process in descending depth order (true bottom-up).
    let depth_of = |mut id: Id| -> usize {
        let mut d = 0;
        let mut seen = HashSet::from([id]);
        while let Some(p) = parent_of.get(&id).copied().flatten() {
            if !seen.insert(p) {
                break;
            }
            d += 1;
            id = p;
        }
        d
    };
    let mut container_ids: Vec<Id> = children_by_parent.keys().copied().collect();
    container_ids.sort_by_cached_key(|&id| (std::cmp::Reverse(depth_of(id)), id));
    let slot: HashMap<Id, usize> = (sheet.nodes.iter().enumerate())
        .rev()
        .map(|(i, n)| (n.id, i))
        .collect();

    // Lines run between a group's shapes and its edge too.
    let [pad_x, pad_top, pad_bottom] =
        [CONTAINER_PAD_X, CONTAINER_PAD_TOP, CONTAINER_PAD_BOTTOM].map(|p| p * room.unwrap_or(1.));

    // 1. Lay out children inside each container bottom-up, resizing each container around its children.
    for cid in container_ids {
        let kids = children_by_parent.get(&cid).cloned().unwrap_or_default();
        if kids.is_empty() {
            continue;
        }
        let kid_set: HashSet<Id> = kids.iter().copied().collect();
        let internal_edges: Vec<(Id, Id)> = sheet
            .links
            .iter()
            .filter(|l| kid_set.contains(&l.from) && kid_set.contains(&l.to) && l.from != l.to)
            .map(|l| (l.from, l.to))
            .collect();

        let inner_dir = match dir {
            Direction::LeftRight => Direction::TopDown,
            Direction::TopDown => Direction::LeftRight,
        };
        let sizes = collect_sizes(sheet, &kids);
        let placed = if let Some(room) = room {
            let wires = wires(sheet, &kids, &parent_of);
            rows(&kids, &wires, &sizes, 48.0 * room, 44.0 * room)
        } else {
            layout_subset(&kids, &internal_edges, &sizes, inner_dir, 48.0, 44.0)
        };

        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (&id, &rect) in &placed {
            if let Some(node) = slot.get(&id).map(|&i| &mut sheet.nodes[i]) {
                let delta = rect.min - node.rect.min;
                node.rect = rect;
                translate_descendants(sheet, &slot, &children_by_parent, id, delta);
            }
            min_x = min_x.min(rect.left());
            min_y = min_y.min(rect.top());
            max_x = max_x.max(rect.right());
            max_y = max_y.max(rect.bottom());
        }
        let inner_w = (max_x - min_x).max(160.0);
        let inner_h = (max_y - min_y).max(80.0);
        let cw = inner_w + pad_x * 2.0;
        let ch = inner_h + pad_top + pad_bottom;

        if let Some(container) = sheet.nodes.iter_mut().find(|n| n.id == cid) {
            let origin = container.rect.min;
            container.rect = Rect::from_min_size(origin, vec2(cw, ch));
            let delta = vec2(origin.x + pad_x - min_x, origin.y + pad_top - min_y);
            translate_descendants(sheet, &slot, &children_by_parent, cid, delta);
        }
    }

    // 2. Build top-level edges by lifting child endpoints to their top-level ancestor container.
    let root_ancestor = |mut id: Id| -> Id {
        let mut seen = HashSet::from([id]);
        while let Some(p) = parent_of.get(&id).copied().flatten() {
            if !seen.insert(p) {
                break;
            }
            id = p;
        }
        id
    };

    let top_set: HashSet<Id> = top_level.iter().copied().collect();
    let mut top_edges: Vec<(Id, Id)> = Vec::new();
    let mut seen_edges: HashSet<(Id, Id)> = HashSet::new();
    for l in &sheet.links {
        let a = root_ancestor(l.from);
        let b = root_ancestor(l.to);
        if a != b && top_set.contains(&a) && top_set.contains(&b) && seen_edges.insert((a, b)) {
            top_edges.push((a, b));
        }
    }

    let sizes = collect_sizes(sheet, &top_level);
    let placed = if let Some(room) = room {
        let wires = wires(sheet, &top_level, &parent_of);
        rows(&top_level, &wires, &sizes, GAP_X * room, GAP_Y * room)
    } else {
        layout_subset(&top_level, &top_edges, &sizes, dir, GAP_X, GAP_Y)
    };

    // Move each top-level node and translate its entire descendant subtree by the same delta.
    for (&id, &new_rect) in &placed {
        let Some(node) = slot.get(&id).map(|&i| &mut sheet.nodes[i]) else {
            continue;
        };
        let delta = new_rect.min - node.rect.min;
        node.rect = new_rect;
        translate_descendants(sheet, &slot, &children_by_parent, id, delta);
    }
}

fn translate_descendants(
    sheet: &mut Sheet,
    slot: &HashMap<Id, usize>,
    children_by_parent: &BTreeMap<Id, Vec<Id>>,
    root: Id,
    delta: eframe::egui::Vec2,
) {
    let mut queue = VecDeque::new();
    let mut visited = HashSet::from([root]);
    if let Some(kids) = children_by_parent.get(&root) {
        for &k in kids {
            if visited.insert(k) {
                queue.push_back(k);
            }
        }
    }
    while let Some(id) = queue.pop_front() {
        if let Some(node) = slot.get(&id).map(|&i| &mut sheet.nodes[i]) {
            node.rect = node.rect.translate(delta);
        }
        if let Some(kids) = children_by_parent.get(&id) {
            for &k in kids {
                if visited.insert(k) {
                    queue.push_back(k);
                }
            }
        }
    }
}

fn collect_sizes(sheet: &Sheet, ids: &[Id]) -> HashMap<Id, (f32, f32)> {
    let mut out = HashMap::new();
    for &id in ids {
        if let Some(n) = sheet.node(id) {
            out.insert(id, (n.rect.width().max(64.0), n.rect.height().max(40.0)));
        }
    }
    out
}

/// Rows (or columns) of shapes, so that connectors lead from one to a later one, with
/// back edges of cycles left out (Kahn's algorithm, longest paths).
fn layers_of(ids: &[Id], edges: &[(Id, Id)]) -> Vec<Vec<Id>> {
    let mut adj: HashMap<Id, Vec<Id>> = ids.iter().map(|&id| (id, Vec::new())).collect();
    let mut indeg: HashMap<Id, usize> = ids.iter().map(|&id| (id, 0)).collect();

    for &(u, v) in edges {
        if u != v && adj.contains_key(&u) && adj.contains_key(&v) {
            adj.get_mut(&u).unwrap().push(v);
            *indeg.get_mut(&v).unwrap() += 1;
        }
    }

    // Cycle-safe topological order + longest-path layer assignment.
    let mut layer: HashMap<Id, usize> = ids.iter().map(|&id| (id, 0)).collect();
    let mut visited: HashSet<Id> = HashSet::new();
    let mut queue: VecDeque<Id> = ids.iter().copied().filter(|id| indeg[id] == 0).collect();

    while visited.len() < ids.len() {
        if queue.is_empty() {
            // Break cycle deterministically by picking the unvisited node with smallest indegree.
            if let Some(&next) = ids
                .iter()
                .filter(|id| !visited.contains(id))
                .min_by_key(|id| indeg[id])
            {
                queue.push_back(next);
            } else {
                break;
            }
        }
        while let Some(u) = queue.pop_front() {
            if !visited.insert(u) {
                continue;
            }
            let u_layer = layer[&u];
            for &v in &adj[&u] {
                if !visited.contains(&v) {
                    let entry = layer.get_mut(&v).unwrap();
                    if u_layer + 1 > *entry {
                        *entry = u_layer + 1;
                    }
                    let d = indeg.get_mut(&v).unwrap();
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        queue.push_back(v);
                    }
                }
            }
        }
    }

    // Group into layers preserving deterministic input order initially.
    let max_layer = layer.values().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<Id>> = vec![Vec::new(); max_layer + 1];
    for &id in ids {
        layers[layer[&id]].push(id);
    }
    layers
}

/// Layered Sugiyama-style layout on a subset of nodes:
/// 1. Cycle-safe layers.
/// 2. One-pass barycenter ordering within layers to reduce edge crossings.
/// 3. Non-overlapping coordinate assignment snapped to a 10px grid.
fn layout_subset(
    ids: &[Id],
    edges: &[(Id, Id)],
    sizes: &HashMap<Id, (f32, f32)>,
    dir: Direction,
    gap_x: f32,
    gap_y: f32,
) -> HashMap<Id, Rect> {
    let mut layers = layers_of(ids, edges);
    let mut rev: HashMap<Id, Vec<Id>> = ids.iter().map(|&id| (id, Vec::new())).collect();
    for &(u, v) in edges {
        if u != v && rev.contains_key(&u) && rev.contains_key(&v) {
            rev.get_mut(&v).unwrap().push(u);
        }
    }

    // Barycenter crossing reduction (2 sweeps).
    for _ in 0..2 {
        for l in 1..layers.len() {
            let prev_pos: HashMap<Id, f32> = layers[l - 1]
                .iter()
                .enumerate()
                .map(|(i, &id)| (id, i as f32))
                .collect();
            layers[l].sort_by(|a, b| {
                let avg = |id: Id| -> f32 {
                    let preds: Vec<f32> = rev[&id]
                        .iter()
                        .filter_map(|p| prev_pos.get(p).copied())
                        .collect();
                    if preds.is_empty() {
                        f32::MAX
                    } else {
                        preds.iter().sum::<f32>() / preds.len() as f32
                    }
                };
                avg(*a)
                    .partial_cmp(&avg(*b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
    }

    // Compute per-layer thickness and total cross-axis spans so layers center neatly.
    let mut placed = HashMap::new();
    match dir {
        Direction::TopDown => {
            let row_widths: Vec<f32> = layers
                .iter()
                .map(|row| {
                    let sum_w: f32 = row.iter().map(|id| sizes[id].0).sum();
                    sum_w + gap_x * row.len().saturating_sub(1) as f32
                })
                .collect();
            let max_w = row_widths.iter().copied().fold(0.0_f32, f32::max);
            let mut y = ORIGIN_Y;
            for (row, &row_w) in layers.iter().zip(&row_widths) {
                let row_h = row.iter().map(|id| sizes[id].1).fold(0.0_f32, f32::max);
                let mut x = ORIGIN_X + ((max_w - row_w) * 0.5).max(0.0);
                for &id in row {
                    let (w, h) = sizes[&id];
                    let cy = y + (row_h - h) * 0.5;
                    placed.insert(
                        id,
                        Rect::from_min_size(pos2(snap10(x), snap10(cy)), vec2(w, h)),
                    );
                    x += w + gap_x;
                }
                y += row_h + gap_y;
            }
        }
        Direction::LeftRight => {
            let col_heights: Vec<f32> = layers
                .iter()
                .map(|col| {
                    let sum_h: f32 = col.iter().map(|id| sizes[id].1).sum();
                    sum_h + gap_y * col.len().saturating_sub(1) as f32
                })
                .collect();
            let max_h = col_heights.iter().copied().fold(0.0_f32, f32::max);
            let mut x = ORIGIN_X;
            for (col, &col_h) in layers.iter().zip(&col_heights) {
                let col_w = col.iter().map(|id| sizes[id].0).fold(0.0_f32, f32::max);
                let mut y = ORIGIN_Y + ((max_h - col_h) * 0.5).max(0.0);
                for &id in col {
                    let (w, h) = sizes[&id];
                    let cx = x + (col_w - w) * 0.5;
                    placed.insert(
                        id,
                        Rect::from_min_size(pos2(snap10(cx), snap10(y)), vec2(w, h)),
                    );
                    y += h + gap_y;
                }
                x += col_w + gap_x;
            }
        }
    }

    placed
}

/// A connector between two of the shapes that are arranged. Its real ends can be
/// inside of them, that far from their middle.
struct Wire {
    from: usize,
    to: usize,
    off: [f32; 2],
}

/// The connectors between different ones of `ids`, or between what is inside of them.
fn wires(sheet: &Sheet, ids: &[Id], parent_of: &HashMap<Id, Option<Id>>) -> Vec<Wire> {
    let index: HashMap<Id, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let middle = |id: Id| sheet.node(id).map_or(0., |n| n.rect.center().x);
    let end = |id: Id| {
        let mut at = id;
        while !index.contains_key(&at) {
            at = parent_of.get(&at).copied().flatten()?;
        }
        Some((index[&at], middle(id) - middle(at)))
    };
    let mut out = vec![];
    for l in &sheet.links {
        if let (Some((from, a)), Some((to, b))) = (end(l.from), end(l.to)) {
            if from != to {
                out.push(Wire {
                    from,
                    to,
                    off: [a, b],
                });
            }
        }
    }
    out
}

/// Rows from top to bottom with room for `wires`.
fn rows(
    ids: &[Id],
    wires: &[Wire],
    sizes: &HashMap<Id, (f32, f32)>,
    gap_x: f32,
    gap_y: f32,
) -> HashMap<Id, Rect> {
    let edges: Vec<(Id, Id)> = wires.iter().map(|w| (ids[w.from], ids[w.to])).collect();
    let index: HashMap<Id, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut row = vec![0; ids.len()];
    for (r, layer) in layers_of(ids, &edges).iter().enumerate() {
        for id in layer {
            row[index[id]] = r;
        }
    }
    // Close to what it leads to, when nothing leads to it.
    for i in 0..ids.len() {
        let next = wires
            .iter()
            .filter(|w| w.from == i)
            .map(|w| row[w.to])
            .min();
        if let Some(next) = next.filter(|n| *n > 0 && wires.iter().all(|w| w.to != i)) {
            row[i] = next - 1;
        }
    }
    let count = row.iter().max().map_or(0, |m| m + 1);
    let mut rows: Vec<Vec<usize>> = vec![vec![]; count];
    for (i, r) in row.iter().enumerate() {
        rows[*r].push(i);
    }
    let size = |i: usize| sizes[&ids[i]];
    // Order: from the middle of what each is connected to, in turns from above and from
    // below. The best of all rounds is taken.
    let mut best: Option<(usize, Vec<Vec<usize>>, Vec<f32>)> = None;
    let mut x = vec![0.; ids.len()];
    for r in &rows {
        pack(r, &mut x, None, &size, gap_x);
    }
    for round in 0..16 {
        let cost = crossings(wires, &row, &x);
        if best.as_ref().is_none_or(|(c, ..)| cost < *c) {
            best = Some((cost, rows.clone(), x.clone()));
        }
        let down = round % 2 == 0;
        let order: Vec<usize> = if down {
            (0..count).collect()
        } else {
            (0..count).rev().collect()
        };
        for r in order {
            let wish = wishes(&rows[r], wires, &x, |o| (row[o] < r) == down && row[o] != r);
            let mut sorted: Vec<(f32, usize)> =
                wish.into_iter().zip(rows[r].iter().copied()).collect();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[r] = sorted.iter().map(|(_, i)| *i).collect();
            let wish: Vec<f32> = sorted.iter().map(|(w, _)| *w).collect();
            pack(&rows[r], &mut x, Some(&wish), &size, gap_x);
        }
    }
    if let Some((_, order, at)) = best {
        (rows, x) = (order, at);
    }
    // Straight connectors: closer to both sides without changing the order.
    for round in 0..8 {
        for k in 0..count {
            let r = if round % 2 == 0 { k } else { count - 1 - k };
            let wish = wishes(&rows[r], wires, &x, |o| row[o] != r);
            pack(&rows[r], &mut x, Some(&wish), &size, gap_x);
        }
    }
    let left = (0..ids.len())
        .map(|i| x[i] - size(i).0 / 2.)
        .fold(f32::INFINITY, f32::min);
    let mut placed = HashMap::new();
    let mut y = ORIGIN_Y;
    for (r, items) in rows.iter().enumerate() {
        let tall = items.iter().map(|i| size(*i).1).fold(0., f32::max);
        for &i in items {
            let (w, h) = size(i);
            let at = pos2(
                snap10(ORIGIN_X + x[i] - w / 2. - left),
                snap10(y + (tall - h) / 2.),
            );
            placed.insert(ids[i], Rect::from_min_size(at, vec2(w, h)));
        }
        let through = |w: &&Wire| {
            let (a, b) = (row[w.from].min(row[w.to]), row[w.from].max(row[w.to]));
            a <= r && r < b
        };
        let lanes = wires.iter().filter(through).count() as f32;
        y += tall + gap_y.max((gap_y + lanes * 8.).min(gap_y * 4.));
    }
    placed
}

/// Where each of `items` would be right under or over what it is connected to.
fn wishes(items: &[usize], wires: &[Wire], x: &[f32], counts: impl Fn(usize) -> bool) -> Vec<f32> {
    let of = |i: &usize| {
        let mut all: Vec<f32> = vec![];
        for w in wires {
            if w.from == *i && counts(w.to) {
                all.push(x[w.to] + w.off[1] - w.off[0]);
            } else if w.to == *i && counts(w.from) {
                all.push(x[w.from] + w.off[0] - w.off[1]);
            }
        }
        match all.len() {
            0 => x[*i],
            n => all.iter().sum::<f32>() / n as f32,
        }
    };
    items.iter().map(of).collect()
}

/// Place a row in its order, everything as close to its wish as the others allow.
fn pack(
    items: &[usize],
    x: &mut [f32],
    wish: Option<&[f32]>,
    size: &impl Fn(usize) -> (f32, f32),
    gap: f32,
) {
    let n = items.len();
    let wish: Vec<f32> = wish.map_or(vec![0.; n], <[f32]>::to_vec);
    let apart = |k: usize| (size(items[k - 1]).0 + size(items[k]).0) / 2. + gap;
    let (mut right, mut left) = (wish.clone(), wish);
    for k in 1..n {
        right[k] = right[k].max(right[k - 1] + apart(k));
    }
    for k in (1..n).rev() {
        left[k - 1] = left[k - 1].min(left[k] - apart(k));
    }
    for k in 0..n {
        x[items[k]] = (right[k] + left[k]) / 2.;
    }
}

/// How often straight connectors would cross.
fn crossings(wires: &[Wire], row: &[usize], x: &[f32]) -> usize {
    let line = |w: &Wire| {
        let a = (row[w.from] as f32, x[w.from] + w.off[0]);
        let b = (row[w.to] as f32, x[w.to] + w.off[1]);
        if a.0 <= b.0 {
            (a, b)
        } else {
            (b, a)
        }
    };
    let lines: Vec<_> = wires.iter().map(line).collect();
    let at = |((r0, x0), (r1, x1)): &((f32, f32), (f32, f32)), r: f32| {
        x0 + (x1 - x0) * (r - r0) / (r1 - r0).max(0.5)
    };
    let mut out = 0;
    for (i, a) in lines.iter().enumerate() {
        for b in &lines[i + 1..] {
            let (from, to) = (a.0 .0.max(b.0 .0), a.1 .0.min(b.1 .0));
            if from < to {
                let (u, v) = (at(a, from) - at(b, from), at(a, to) - at(b, to));
                out += (u * v < -1.) as usize;
            }
        }
    }
    out
}

fn snap10(v: f32) -> f32 {
    (v / 10.0).round() * 10.0
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidationReport {
    pub overlapping_pairs: Vec<(Id, Id)>,
    pub isolated_nodes: Vec<Id>,
    pub empty_labels: Vec<Id>,
    pub out_of_bounds: Vec<Id>,
}

impl ValidationReport {
    pub fn is_clean(&self) -> bool {
        self.overlapping_pairs.is_empty()
            && self.isolated_nodes.is_empty()
            && self.empty_labels.is_empty()
            && self.out_of_bounds.is_empty()
    }
}

fn is_overlay(k: Kind) -> bool {
    matches!(k, Kind::Activation | Kind::Frame | Kind::Section)
}

/// Who is inside whom, without walking up from every pair of shapes.
struct Family {
    /// First and last number in the subtree of each shape.
    span: HashMap<Id, (usize, usize)>,
}

impl Family {
    fn of(sheet: &Sheet) -> Self {
        let ids: HashSet<Id> = sheet.nodes.iter().map(|n| n.id).collect();
        let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
        let mut roots = Vec::new();
        for n in &sheet.nodes {
            match n.parent.filter(|p| ids.contains(p)) {
                Some(p) => children.entry(p).or_default().push(n.id),
                None => roots.push(n.id),
            }
        }
        // Shapes that are inside each other in a circle have no root.
        roots.extend(sheet.nodes.iter().map(|n| n.id));
        let mut span: HashMap<Id, (usize, usize)> = HashMap::new();
        for root in roots {
            let mut todo = vec![(root, false)];
            while let Some((id, done)) = todo.pop() {
                let count = span.len();
                if done {
                    if let Some(s) = span.get_mut(&id) {
                        s.1 = count;
                    }
                } else if let Entry::Vacant(slot) = span.entry(id) {
                    slot.insert((count, count));
                    todo.push((id, true));
                    let inside = children.get(&id).into_iter().flatten();
                    todo.extend(inside.map(|c| (*c, false)));
                }
            }
        }
        Self { span }
    }

    fn related(&self, a: Id, b: Id) -> bool {
        let (Some(a), Some(b)) = (self.span.get(&a), self.span.get(&b)) else {
            return false;
        };
        (a.0 < b.0 && b.0 < a.1) || (b.0 < a.0 && a.0 < b.1)
    }
}

/// Inspect a diagram sheet for common visual/structural issues so AI agents
/// can self-check and run `auto_layout` or fix labels automatically.
pub fn validate_sheet(sheet: &Sheet) -> ValidationReport {
    let mut report = ValidationReport::default();

    let mut connected: HashSet<Id> = HashSet::new();
    for l in &sheet.links {
        connected.insert(l.from);
        connected.insert(l.to);
    }
    let has_children: HashSet<Id> = sheet.nodes.iter().filter_map(|n| n.parent).collect();
    let family = Family::of(sheet);

    for (i, a) in sheet.nodes.iter().enumerate() {
        if a.text.trim().is_empty() && a.kind != Kind::Activation {
            report.empty_labels.push(a.id);
        }
        if a.rect.left() < 0.0 || a.rect.top() < 0.0 {
            report.out_of_bounds.push(a.id);
        }
        if sheet.nodes.len() > 1
            && a.kind != Kind::Container
            && a.kind != Kind::Note
            && !a.kind.is_lifeline()
            && !is_overlay(a.kind)
            && !connected.contains(&a.id)
            && !has_children.contains(&a.id)
        {
            report.isolated_nodes.push(a.id);
        }
        for b in sheet.nodes.iter().skip(i + 1) {
            // Sequence blocks, bars and notes are meant to sit on the life lines.
            if is_overlay(a.kind)
                || is_overlay(b.kind)
                || (a.kind.is_lifeline() && b.kind == Kind::Note)
                || (b.kind.is_lifeline() && a.kind == Kind::Note)
            {
                continue;
            }
            // Containers intentionally enclose their descendants.
            if a.rect.intersects(b.rect) && !family.related(a.id, b.id) {
                report.overlapping_pairs.push((a.id, b.id));
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Link, Node};

    #[test]
    fn auto_layout_removes_overlaps_on_cyclic_graph_and_fits_containers() {
        let mut s = Sheet::blank("Test");
        let c = s.next();
        let mut container = Node::new(c, Kind::Container, pos2(10., 10.), 1);
        container.text = "Services".into();
        s.nodes.push(container);

        // Place all nodes stacked at the exact same spot (guaranteed overlaps).
        let mut ids = Vec::new();
        for (label, parent) in [
            ("Client", None),
            ("API", Some(c)),
            ("Worker", Some(c)),
            ("DB", None),
        ] {
            let id = s.next();
            let mut n = Node::new(id, Kind::Round, pos2(10., 10.), 0);
            n.text = label.into();
            n.parent = parent;
            s.nodes.push(n);
            ids.push(id);
        }
        // Include a cycle (API <-> Worker) to verify cycle safety.
        for (a, b) in [
            (ids[0], ids[1]),
            (ids[1], ids[2]),
            (ids[2], ids[1]),
            (ids[2], ids[3]),
        ] {
            s.links.push(Link::new(s.next(), a, b));
        }

        assert!(!validate_sheet(&s).overlapping_pairs.is_empty());

        for dir in [Direction::TopDown, Direction::LeftRight] {
            apply(&mut s, dir);
            let report = validate_sheet(&s);
            assert!(
                report.is_clean(),
                "expected clean layout for {dir:?}, got {report:?}"
            );
            let cont_rect = s.node(c).unwrap().rect;
            for &kid in &[ids[1], ids[2]] {
                let kr = s.node(kid).unwrap().rect;
                assert!(
                    cont_rect.contains_rect(kr),
                    "container {cont_rect:?} should enclose child {kr:?}"
                );
            }
        }
    }
}

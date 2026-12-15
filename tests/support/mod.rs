//! Shared generators for the round-trip property tests.
#![allow(dead_code)]

use eframe::egui::{pos2, vec2, Pos2, Rect};
use linkcraft::model::{Id, Kind, Link, Node, Sheet, KINDS};
use proptest::prelude::*;

/// Container margins `mermaid::decode` keeps around children (left/top, right/bottom).
pub const PAD_MIN: (f32, f32) = (28., 52.);
pub const PAD_MAX: (f32, f32) = (28., 26.);

pub fn tenth(lo: i32, hi: i32) -> impl Strategy<Value = f32> {
    (lo * 10..=hi * 10).prop_map(|v| v as f32 / 10.)
}

pub fn label() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        3 => "[A-Za-z0-9 ]{1,8}",
        2 => Just("Đăng nhập".to_string()),
        1 => Just("Hợp lệ?".to_string()),
        1 => Just("\"quoted\"".to_string()),
        1 => Just("a|b".to_string()),
        1 => Just("<br>".to_string()),
        1 => Just("line\nbreak".to_string()),
        1 => Just("end".to_string()),
        1 => Just("x --> y".to_string()),
        1 => Just("50%% done".to_string()),
        1 => Just("(paren) [sq] {br}".to_string()),
        1 => Just("ünïcödé 日本 🚀".to_string()),
        1 => Just(String::new()),
    ];
    prop::collection::vec(piece, 0..3).prop_map(|v| v.concat())
}

pub fn key() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => "[A-Za-z_][A-Za-z0-9_]{0,5}",
        1 => Just("end".to_string()),
        1 => Just("End".to_string()),
        1 => Just("subgraph".to_string()),
        1 => Just("dup".to_string()),
        1 => Just("1abc".to_string()),
        1 => Just("a-b".to_string()),
        1 => Just("we;ird=k\"&".to_string()),
        1 => Just(String::new()),
    ]
}

#[derive(Clone, Debug)]
pub struct NodeSpec {
    pub kind: Kind,
    pub label: String,
    pub key: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Index into the earlier node list; resolved to a container with depth < 3.
    pub parent: Option<usize>,
}

pub fn node_spec() -> impl Strategy<Value = NodeSpec> {
    (
        prop::sample::select(KINDS.to_vec()),
        label(),
        key(),
        tenth(-1500, 1500),
        tenth(-1500, 1500),
        tenth(20, 300),
        tenth(20, 200),
        prop::option::weighted(0.4, any::<usize>()),
    )
        .prop_map(|(kind, label, key, x, y, w, h, parent)| NodeSpec {
            kind,
            label,
            key,
            x,
            y,
            w,
            h,
            parent,
        })
}

#[derive(Clone, Debug)]
pub struct LinkSpec {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub dashed: bool,
    pub start_arrow: bool,
    pub arrow: bool,
    pub waypoints: Vec<(f32, f32)>,
}

pub fn link_spec() -> impl Strategy<Value = LinkSpec> {
    (
        any::<usize>(),
        any::<usize>(),
        label(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::collection::vec((tenth(-2000, 2000), tenth(-2000, 2000)), 0..4),
    )
        .prop_map(
            |(from, to, label, dashed, start_arrow, arrow, waypoints)| LinkSpec {
                from,
                to,
                label,
                dashed,
                start_arrow,
                arrow,
                waypoints,
            },
        )
}

/// Build a valid sheet: parents are containers (at most 3 levels deep) listed
/// before their children, and every container encloses its children with the
/// margins the Mermaid importer uses.
pub fn build(nodes: &[NodeSpec], links: &[LinkSpec]) -> Sheet {
    let mut sheet = Sheet::blank("Page 1");
    let mut depth: Vec<usize> = Vec::new();
    for (i, spec) in nodes.iter().enumerate() {
        let id = (i + 2) as Id;
        let mut n = Node::new(id, spec.kind, pos2(0., 0.), i % 8);
        n.rect = Rect::from_min_size(pos2(spec.x, spec.y), vec2(spec.w, spec.h));
        n.text = spec.label.clone();
        n.key = spec.key.clone();
        let candidates: Vec<usize> = (0..i)
            .filter(|&j| sheet.nodes[j].kind == Kind::Container && depth[j] < 3)
            .collect();
        let mut d = 0;
        if let (Some(pick), false) = (spec.parent, candidates.is_empty()) {
            let j = candidates[pick % candidates.len()];
            n.parent = Some(sheet.nodes[j].id);
            d = depth[j] + 1;
        }
        depth.push(d);
        sheet.nodes.push(n);
    }
    fit_containers(&mut sheet, &depth);
    let count = sheet.nodes.len();
    // Self-loops are rejected by every importer and editor path, so a valid sheet has none.
    for (i, spec) in links.iter().enumerate().filter(|_| count > 1) {
        let from = spec.from % count;
        let mut to = spec.to % count;
        if to == from {
            to = (to + 1) % count;
        }
        let mut l = Link::new(
            (count + 2 + i) as Id,
            sheet.nodes[from].id,
            sheet.nodes[to].id,
        );
        l.text = spec.label.clone();
        l.dashed = spec.dashed;
        l.start_arrow = spec.start_arrow;
        l.arrow = spec.arrow;
        l.waypoints = spec.waypoints.iter().map(|&(x, y)| pos2(x, y)).collect();
        sheet.links.push(l);
    }
    sheet
}

fn fit_containers(sheet: &mut Sheet, depth: &[usize]) {
    let mut order: Vec<usize> = (0..sheet.nodes.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(depth[i]));
    for i in order {
        let id = sheet.nodes[i].id;
        let kids = sheet
            .nodes
            .iter()
            .filter(|n| n.parent == Some(id))
            .fold(Rect::NOTHING, |b, n| b.union(n.rect));
        if !kids.is_finite() {
            continue;
        }
        let min = pos2(
            snap_down(kids.min.x - PAD_MIN.0),
            snap_down(kids.min.y - PAD_MIN.1),
        );
        let max = pos2(
            snap_up(kids.max.x + PAD_MAX.0),
            snap_up(kids.max.y + PAD_MAX.1),
        );
        sheet.nodes[i].rect = Rect::from_min_max(min, max);
    }
}

fn snap_down(v: f32) -> f32 {
    ((v * 10.).floor() - 1.) / 10.
}
fn snap_up(v: f32) -> f32 {
    ((v * 10.).ceil() + 1.) / 10.
}

pub fn sheet() -> impl Strategy<Value = Sheet> {
    (
        prop::collection::vec(node_spec(), 1..=40),
        prop::collection::vec(link_spec(), 0..=50),
    )
        .prop_map(|(n, l)| build(&n, &l))
}

pub fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.1 + 1e-3
}

pub fn rect_close(a: Rect, b: Rect) -> bool {
    close(a.min.x, b.min.x)
        && close(a.min.y, b.min.y)
        && close(a.max.x, b.max.x)
        && close(a.max.y, b.max.y)
}

pub fn pts_close(a: &[Pos2], b: &[Pos2]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| close(p.x, q.x) && close(p.y, q.y))
}

//! Shared generators for the round-trip property tests.
#![allow(dead_code)]

use eframe::egui::{pos2, vec2, Pos2, Rect};
use linkcraft::model::{
    End, Head, Id, Kind, LabelSide, Lane, Link, LinkFont, Look, Node, Place, Sheet, HEADS, KINDS,
};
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

/// Shapes for flowchart-like sheets; sequence shapes have their own generator.
fn flow_kinds() -> Vec<Kind> {
    KINDS
        .into_iter()
        .filter(|k| {
            !k.is_lifeline() && !matches!(k, Kind::Activation | Kind::Frame | Kind::Section)
        })
        .collect()
}

pub fn node_spec() -> impl Strategy<Value = NodeSpec> {
    (
        prop::sample::select(flow_kinds()),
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

/// Link ends for `.drawio` round-trips: any marker and short multiplicity text,
/// including the `,` / `%` / `;` that the style attribute has to escape.
pub fn link_end() -> impl Strategy<Value = (Head, String)> {
    (
        prop::sample::select(HEADS.to_vec()),
        prop_oneof![
            3 => Just(String::new()),
            1 => Just("1".to_string()),
            1 => Just("0..*".to_string()),
            1 => Just("a,b;c=50%".to_string()),
            1 => "[a-z0-9*.]{1,4}",
        ],
    )
}

fn align() -> impl Strategy<Value = Place> {
    prop::sample::select(vec![Place::Middle, Place::Start, Place::End])
}

/// Any styling a draw.io file can bring in; often LinkCraft's own default.
pub fn look() -> impl Strategy<Value = Look> {
    let lane = (
        tenth(0, 60),
        any::<bool>(),
        prop::option::of(0u32..0x1000000),
    )
        .prop_map(|(size, left, body)| Lane { size, left, body });
    prop_oneof![
        1 => Just(Look::default()),
        3 => (
            any::<[bool; 7]>(),
            (align(), align()),
            prop::sample::select(vec![
                LabelSide::Inside,
                LabelSide::Above,
                LabelSide::Left,
                LabelSide::Right,
            ]),
            [tenth(-20, 60), tenth(-20, 60), tenth(-20, 60), tenth(-20, 60)],
            prop::option::of(lane),
            (0u8..16, 0u8..4, prop::option::of(tenth(0, 40))),
        )
            .prop_map(|(f, (align, valign), side, inset, lane, (open_sides, turn, radius))| Look {
                no_fill: f[0],
                no_stroke: f[1],
                dashed: f[2],
                italic: f[3],
                nowrap: f[4],
                align,
                valign,
                side,
                inset,
                lane,
                bare: f[5],
                sideways: f[6],
                open_sides,
                turn,
                radius,
            }),
    ]
}

/// One end of a connector: floating, on a port, or on nothing.
pub fn end() -> impl Strategy<Value = End> {
    let at = |lo, hi| (tenth(lo, hi), tenth(lo, hi));
    prop_oneof![
        2 => Just(End::Auto),
        2 => (0..=20, 0..=20, at(-30, 30), any::<bool>()).prop_map(|(x, y, d, snap)| End::Port {
            at: vec2(x as f32 / 20., y as f32 / 20.),
            offset: d.into(),
            snap,
        }),
        1 => at(-1500, 1500).prop_map(|p| End::Free(p.into())),
    ]
}

pub fn link_font() -> impl Strategy<Value = LinkFont> {
    prop_oneof![
        1 => Just(LinkFont::default()),
        1 => (6u8..=60, any::<bool>(), 0u32..0x1000000).prop_map(|(size, bold, ink)| LinkFont {
            size: size as f32,
            bold,
            ink,
        }),
    ]
}

/// One-line titles for class / entity boxes (no line breaks, no `<<`).
pub fn title() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => "[A-Za-z0-9 ]{1,10}",
        1 => Just("Đăng ký".to_string()),
        1 => Just("\"quoted\" name".to_string()),
        1 => Just("50%% off".to_string()),
        1 => Just("ünïcödé 日本 🚀".to_string()),
        1 => Just("(paren) [sq]".to_string()),
        1 => Just(String::new()),
    ]
}

fn er_attribute() -> impl Strategy<Value = String> {
    (
        "[a-z][a-zA-Z0-9_]{0,6}",
        prop::sample::select(vec!["string", "int", "uuid", "decimal(10,2)", "string[]"]),
        prop::sample::select(vec!["", " PK", " FK", " UK", " PK, FK"]),
        prop_oneof![2 => Just(String::new()), 1 => "[a-zA-Z0-9 ,.]{1,10}".prop_map(|c| format!(" \"{c}\""))],
    )
        .prop_map(|(name, ty, keys, comment)| format!("{name}: {ty}{keys}{comment}"))
}

fn rect() -> impl Strategy<Value = Rect> {
    (
        tenth(-1500, 1500),
        tenth(-1500, 1500),
        tenth(40, 400),
        tenth(30, 300),
    )
        .prop_map(|(x, y, w, h)| Rect::from_min_size(pos2(x, y), vec2(w, h)))
}

/// Random relation endpoints (never a self-loop) over `count` nodes.
fn pairs(count: usize, raw: &[(usize, usize)]) -> Vec<(usize, usize)> {
    raw.iter()
        .filter(|_| count > 1)
        .map(|&(a, b)| {
            let a = a % count;
            let b = if b % count == a {
                (a + 1) % count
            } else {
                b % count
            };
            (a, b)
        })
        .collect()
}

/// A valid `erDiagram` sheet: entity boxes with attribute lines, linked by
/// crow's-foot relationships.
pub fn er_sheet() -> impl Strategy<Value = Sheet> {
    let entity = (
        "[A-Z][A-Z0-9]{0,3}(-[A-Z0-9]{1,3})?",
        prop_oneof![2 => Just(None), 1 => title().prop_map(Some)],
        prop::collection::vec(er_attribute(), 0..5),
        rect(),
    );
    let card = prop::sample::select(vec![
        Head::One,
        Head::ZeroOrOne,
        Head::OneOrMany,
        Head::ZeroOrMany,
    ]);
    let rel = (
        (any::<usize>(), any::<usize>()),
        card.clone(),
        card,
        any::<bool>(),
        "[a-z0-9 ]{0,10}",
    );
    (
        prop::collection::vec(entity, 1..=12),
        prop::collection::vec(rel, 0..=16),
    )
        .prop_map(|(entities, rels)| {
            let mut s = Sheet::blank("Page 1");
            for (i, (base, title, attrs, rect)) in entities.into_iter().enumerate() {
                let mut n = Node::new(i as Id + 2, Kind::Class, pos2(0., 0.), 1);
                n.key = format!("{base}_{i}");
                n.text = title.unwrap_or_else(|| n.key.clone());
                for a in attrs {
                    n.text.push('\n');
                    n.text.push_str(&a);
                }
                n.rect = rect;
                s.nodes.push(n);
            }
            let raw: Vec<(usize, usize)> = rels.iter().map(|r| r.0).collect();
            let count = s.nodes.len();
            for (i, ((a, b), r)) in pairs(count, &raw).into_iter().zip(rels).enumerate() {
                let mut l = Link::new((count + 2 + i) as Id, s.nodes[a].id, s.nodes[b].id);
                l.heads = [r.1, r.2];
                l.dashed = r.3;
                l.text = r.4;
                l.arrow = false;
                s.links.push(l);
            }
            s
        })
}

/// A valid `classDiagram` sheet: classes with annotations and members, some
/// inside namespaces, linked by UML relations with multiplicities.
pub fn class_sheet() -> impl Strategy<Value = Sheet> {
    let class = (
        "[A-Z][a-zA-Z0-9]{0,6}",
        prop_oneof![
            3 => Just(0u8),
            1 => Just(1u8),
            1 => Just(2u8),
        ],
        title(),
        prop::sample::select(vec![None, Some("<<interface>>"), Some("<<abstract>>")]),
        prop::collection::vec(
            prop::sample::select(vec![
                "+String name",
                "-int count",
                "#List~int~ ids",
                "+run()",
                "+eat(food: Food) bool",
                "+total()$ int",
                "~speed: float",
            ]),
            0..5,
        ),
        rect(),
        prop::option::of(any::<usize>()),
    );
    let end = (
        prop::sample::select(vec![
            Head::Auto,
            Head::Triangle,
            Head::Diamond,
            Head::FilledDiamond,
        ]),
        any::<bool>(),
        prop::sample::select(vec!["", "1", "*", "0..1", "1..*", "many"]),
    );
    let rel = (
        (any::<usize>(), any::<usize>()),
        end.clone(),
        end,
        any::<bool>(),
        "[a-zA-Z0-9 ]{0,8}",
    );
    (
        0..3usize,
        prop::collection::vec(class, 1..=12),
        prop::collection::vec(rel, 0..=16),
    )
        .prop_map(|(spaces, classes, rels)| {
            let mut s = Sheet::blank("Page 1");
            for i in 0..spaces {
                let mut ns = Node::new(i as Id + 2, Kind::Container, pos2(0., 0.), 1);
                ns.key = format!("Pkg_{i}");
                ns.text = ns.key.clone();
                ns.rect = Rect::from_min_size(pos2(i as f32 * 2000., -3000.), vec2(200., 120.));
                s.nodes.push(ns);
            }
            for (i, (base, title_kind, title, note, members, rect, ns)) in
                classes.into_iter().enumerate()
            {
                let mut n = Node::new((spaces + i) as Id + 2, Kind::Class, pos2(0., 0.), 1);
                n.key = format!("{base}{i}");
                let title = match title_kind {
                    0 => n.key.clone(),
                    1 => format!("{}~T~", n.key),
                    _ => title,
                };
                n.text = note.map(|a| format!("{a}\n")).unwrap_or_default() + &title;
                for m in members {
                    n.text.push('\n');
                    n.text.push_str(m);
                }
                n.rect = rect;
                n.parent = ns.filter(|_| spaces > 0).map(|p| s.nodes[p % spaces].id);
                s.nodes.push(n);
            }
            // Namespaces enclose their classes with the margins the importer keeps.
            for i in 0..spaces {
                let id = s.nodes[i].id;
                let kids = s
                    .nodes
                    .iter()
                    .filter(|n| n.parent == Some(id))
                    .fold(Rect::NOTHING, |r, n| r.union(n.rect));
                if kids.is_finite() {
                    s.nodes[i].rect = Rect::from_min_max(
                        kids.min - vec2(PAD_MIN.0, PAD_MIN.1),
                        kids.max + vec2(PAD_MAX.0, PAD_MAX.1),
                    );
                }
            }
            // Relations join classes only, never namespaces.
            let classes: Vec<Id> = s.nodes[spaces..].iter().map(|n| n.id).collect();
            let raw: Vec<(usize, usize)> = rels.iter().map(|r| r.0).collect();
            let base = s.nodes.len() + 2;
            for (i, ((a, b), r)) in pairs(classes.len(), &raw).into_iter().zip(rels).enumerate() {
                let mut l = Link::new((base + i) as Id, classes[a], classes[b]);
                let ((h0, a0, e0), (h1, a1, e1)) = (r.1, r.2);
                l.heads = [h0, h1];
                l.start_arrow = a0 && h0 == Head::Auto;
                l.arrow = a1 && h1 == Head::Auto;
                l.end_labels = [e0.to_string(), e1.to_string()];
                l.dashed = r.3;
                l.text = r.4;
                s.links.push(l);
            }
            s
        })
}

/// One random step of a sequence diagram; indices wrap around the participants.
#[derive(Clone, Debug)]
pub enum Step {
    Message(usize, usize, &'static str, String),
    Activate(usize),
    Deactivate(usize),
    Note(u8, usize, usize, String),
    Open(&'static str, String),
    Section(String),
    Close,
}

fn sequence_text() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => "[A-Za-z0-9 ,.()?]{0,14}",
        1 => Just("Đặt hàng #35;12".to_string()),
        1 => Just("a#59; b".to_string()),
        1 => Just("two<br>lines".to_string()),
        1 => Just("x ->> y: z".to_string()),
        1 => Just("50#37;#37; \"off\" 🚀".to_string()),
    ]
}

fn sequence_step() -> impl Strategy<Value = Step> {
    let i = || any::<usize>();
    prop_oneof![
        6 => (i(), i(), prop::sample::select(vec![
            "->", "-->", "->>", "-->>", "<<->>", "<<-->>", "-x", "--x", "-)", "--)",
        ]), sequence_text()).prop_map(|(a, b, op, t)| Step::Message(a, b, op, t)),
        2 => i().prop_map(Step::Activate),
        2 => i().prop_map(Step::Deactivate),
        2 => (0u8..3, i(), i(), sequence_text()).prop_map(|(k, a, b, t)| Step::Note(k, a, b, t)),
        2 => (prop::sample::select(vec![
            "loop", "alt", "opt", "par", "critical", "break", "rect",
        ]), "[a-z0-9 ]{0,10}").prop_map(|(w, t)| Step::Open(w, t)),
        2 => "[a-z0-9 ]{0,10}".prop_map(Step::Section),
        2 => Just(Step::Close),
    ]
}

/// Valid `sequenceDiagram` text: activations balance and blocks nest.
pub fn sequence_source() -> impl Strategy<Value = String> {
    (
        1..6usize,
        prop::collection::vec(sequence_step(), 0..30),
        prop::collection::vec((any::<bool>(), sequence_text()), 6),
    )
        .prop_map(|(count, steps, people)| {
            let mut out = String::from("sequenceDiagram\n");
            for (i, (actor, label)) in people.iter().take(count).enumerate() {
                let word = if *actor { "actor" } else { "participant" };
                out.push_str(&format!("  {word} P{i} as {label}\n"));
            }
            let mut active = vec![0; count];
            let mut blocks: Vec<&str> = vec![];
            for s in steps {
                match s {
                    Step::Message(a, b, op, t) => {
                        out.push_str(&format!("  P{}{op}P{}: {t}\n", a % count, b % count))
                    }
                    Step::Activate(a) => {
                        active[a % count] += 1;
                        out.push_str(&format!("  activate P{}\n", a % count));
                    }
                    Step::Deactivate(a) if active[a % count] > 0 => {
                        active[a % count] -= 1;
                        out.push_str(&format!("  deactivate P{}\n", a % count));
                    }
                    Step::Note(k, a, b, t) => {
                        let (a, b) = (a % count, b % count);
                        let place = match k {
                            0 => format!("left of P{a}"),
                            1 => format!("right of P{a}"),
                            _ => format!("over P{a},P{b}"),
                        };
                        out.push_str(&format!("  Note {place}: {t}\n"));
                    }
                    Step::Open(w, t) => {
                        blocks.push(w);
                        out.push_str(&format!("  {w} {t}\n"));
                    }
                    Step::Section(t) => {
                        let word = match blocks.last() {
                            Some(&"alt") => "else",
                            Some(&"par") => "and",
                            Some(&"critical") => "option",
                            _ => continue,
                        };
                        out.push_str(&format!("  {word} {t}\n"));
                    }
                    Step::Close if blocks.pop().is_some() => out.push_str("  end\n"),
                    _ => {}
                }
            }
            for _ in blocks {
                out.push_str("  end\n");
            }
            out
        })
}

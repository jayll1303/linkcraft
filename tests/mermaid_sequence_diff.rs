//! Canvas edits written back into `sequenceDiagram` text: the exact line diff of
//! every kind of edit, and a randomized check that nothing else changes.

#[path = "support/line_diff.rs"]
mod line_diff;

use eframe::egui::{pos2, vec2, Rect};
use line_diff::line_diff;
use linkcraft::{
    cloud,
    mermaid::{self, source_map::StmtKind, Scope, Source},
    model::{Head, Id, Kind, Link, Node, Sheet},
    sequence::{self, Event},
};
use proptest::prelude::*;
use std::collections::HashSet;

/// What a hand-written file contains.
const SHOP: &str = "---
title: Checkout
---
%%{init: {'theme': 'neutral'}}%%
sequenceDiagram
  %% people first
  actor U as Khách hàng
  participant Shop   %% the web shop
  U ->>+ Shop: Place order

  %% only once
  Shop->>Shop:wrap: Check stock
  loop Every item
      Shop->>Payment: Charge #35;1; Payment-->>Shop: Result
      Note right of Payment : slow
  end
  alt paid
    Shop-->>-U: Receipt
  else declined
    Shop--xU: Sorry
  end
  Note over U,Shop: Done
";

fn patched(src: &str, edit: impl FnOnce(&mut Sheet)) -> String {
    let mut sheet = mermaid::decode(src).unwrap();
    let source = Source::new(src, &sheet);
    let same = source.patch(&sheet);
    assert_eq!((same.text.as_str(), same.scope), (src, Scope::Unchanged));
    let before = sheet.clone();
    edit(&mut sheet);
    let out = source.patch(&sheet);
    assert_ne!(out.scope, Scope::Rewritten, "{}", out.text);
    assert_eq!(source.patch(&before).text, src, "undo");
    out.text
}

/// Diff of an edit, without the layout block a first hand placement adds.
#[track_caller]
fn check(src: &str, edit: impl FnOnce(&mut Sheet), want: &[&str]) {
    let out = patched(src, edit);
    let mut diff = line_diff(src, &out);
    if !src.contains("%% @pos") {
        if let Some(i) = diff
            .iter()
            .position(|l| l.starts_with("+%% linkcraft layout"))
        {
            diff.truncate(i);
            assert_eq!(diff.pop().as_deref(), Some("+"));
        }
    }
    assert_eq!(diff, want, "\n{out}");
}

fn person(s: &Sheet, key: &str) -> Id {
    s.nodes.iter().find(|n| n.key == key).unwrap().id
}
fn shape<'a>(s: &'a mut Sheet, text: &str) -> &'a mut Node {
    s.nodes.iter_mut().find(|n| n.text == text).unwrap()
}
fn message<'a>(s: &'a mut Sheet, text: &str) -> &'a mut Link {
    s.links.iter_mut().find(|l| l.text == text).unwrap()
}
fn height(s: &mut Sheet, text: &str) -> f32 {
    message(s, text).waypoints[0].y
}
fn send(s: &mut Sheet, from: &str, to: &str, text: &str, y: f32) {
    let mut l = Link::new(s.next(), person(s, from), person(s, to));
    l.waypoints = vec![pos2(0., y)];
    l.text = text.into();
    s.links.push(l);
}
fn add(s: &mut Sheet, kind: Kind, text: &str, rect: Rect) {
    let mut n = Node::new(s.next(), kind, rect.center(), 1);
    n.rect = rect;
    n.text = text.into();
    s.nodes.push(n);
}

#[test]
fn content_changes_only_its_line() {
    check(
        SHOP,
        |s| message(s, "Place order").text = "Order; #2\nnow".into(),
        &[
            "-  U ->>+ Shop: Place order",
            "+  U ->>+ Shop: Order#59; #35;2<br>now",
        ],
    );
    check(
        SHOP,
        |s| message(s, "Check stock").text = "Đếm hàng".into(),
        &[
            "-  Shop->>Shop:wrap: Check stock",
            "+  Shop->>Shop:wrap: Đếm hàng",
        ],
    );
    check(
        SHOP,
        |s| shape(s, "Khách hàng").text = "Buyer".into(),
        &["-  actor U as Khách hàng", "+  actor U as Buyer"],
    );
    check(
        SHOP,
        |s| shape(s, "Shop").text = "Web shop".into(),
        &[
            "-  participant Shop   %% the web shop",
            "+  participant Shop as Web shop   %% the web shop",
        ],
    );
    // Never declared: it gets a line of its own.
    check(
        SHOP,
        |s| shape(s, "Payment").text = "Bank".into(),
        &["+      participant Payment as Bank"],
    );
    check(
        SHOP,
        |s| shape(s, "loop Every item").text = "opt Any item".into(),
        &["-  loop Every item", "+  opt Any item"],
    );
    check(
        SHOP,
        |s| shape(s, "else declined").text = "else".into(),
        &["-  else declined", "+  else"],
    );
    check(
        SHOP,
        |s| shape(s, "slow").text = "fast".into(),
        &[
            "-      Note right of Payment : slow",
            "+      Note right of Payment : fast",
        ],
    );
    check(
        SHOP,
        |s| shape(s, "Shop").kind = Kind::ActorLifeline,
        &[
            "-  participant Shop   %% the web shop",
            "+  actor Shop   %% the web shop",
        ],
    );
}

#[test]
fn arrows_and_ends_change_in_place() {
    check(
        SHOP,
        |s| {
            let l = message(s, "Charge #1");
            l.dashed = true;
            l.heads[1] = Head::Cross;
        },
        &[
            "-      Shop->>Payment: Charge #35;1; Payment-->>Shop: Result",
            "+      Shop--xPayment: Charge #35;1; Payment-->>Shop: Result",
        ],
    );
    check(
        SHOP,
        |s| {
            let l = message(s, "Sorry");
            std::mem::swap(&mut l.from, &mut l.to);
        },
        &["-    Shop--xU: Sorry", "+    U--xShop: Sorry"],
    );
}

#[test]
fn messages_come_and_go() {
    check(
        SHOP,
        |s| {
            let y = height(s, "Result") + 6.;
            send(s, "U", "Payment", "Ping", y);
        },
        &["+      U->>Payment: Ping"],
    );
    check(
        SHOP,
        |s| send(s, "U", "Shop", "Bye", 5000.),
        &["+  U->>Shop: Bye"],
    );
    check(
        SHOP,
        |s| s.links.retain(|l| l.text != "Check stock"),
        &["-  Shop->>Shop:wrap: Check stock"],
    );
    // The bar stays when its message goes.
    check(
        SHOP,
        |s| s.links.retain(|l| l.text != "Place order"),
        &["-  U ->>+ Shop: Place order", "+  activate Shop"],
    );
    check(
        SHOP,
        |s| s.links.retain(|l| l.text != "Charge #1"),
        &[
            "-      Shop->>Payment: Charge #35;1; Payment-->>Shop: Result",
            "+      Payment-->>Shop: Result",
        ],
    );
}

#[test]
fn a_moved_message_takes_its_line_along() {
    check(
        SHOP,
        |s| {
            message(s, "Check stock")
                .waypoints
                .iter_mut()
                .for_each(|p| p.y += 4000.)
        },
        &[
            "-  Shop->>Shop:wrap: Check stock",
            "+  Shop->>Shop:wrap: Check stock",
        ],
    );
    let src = "sequenceDiagram\n  A->>B: one\n  B->>A: two\n  loop x\n    A->>B: three\n  end\n";
    check(
        src,
        |s| {
            let y = height(s, "three");
            message(s, "one").waypoints[0].y = y + 4.;
        },
        &["-  A->>B: one", "+  participant A", "+    A->>B: one"],
    );
}

#[test]
fn bars_notes_and_blocks() {
    check(
        SHOP,
        |s| s.nodes.retain(|n| n.kind != Kind::Activation),
        &[
            "-  U ->>+ Shop: Place order",
            "+  U ->> Shop: Place order",
            "-    Shop-->>-U: Receipt",
            "+    Shop-->>U: Receipt",
        ],
    );
    check(
        SHOP,
        |s| {
            let r = shape(s, "Payment").rect;
            let y = height(s, "Result");
            let bar = Rect::from_min_max(
                pos2(r.center().x - 6., y + 3.),
                pos2(r.center().x + 6., y + 60.),
            );
            add(s, Kind::Activation, "", bar);
        },
        &["+      activate Payment", "+      deactivate Payment"],
    );
    check(
        SHOP,
        |s| {
            let at = shape(s, "Shop").rect.center().x;
            let n = shape(s, "slow");
            n.rect = n.rect.translate(vec2(at - n.rect.center().x, 0.));
        },
        &[
            "-      Note right of Payment : slow",
            "+      Note over Shop : slow",
        ],
    );
    check(
        SHOP,
        |s| {
            let id = shape(s, "loop Every item").id;
            s.remove(&[id]);
        },
        &["-  loop Every item", "-  end"],
    );
    check(
        SHOP,
        |s| {
            let id = shape(s, "else declined").id;
            s.remove(&[id]);
        },
        &["-  else declined"],
    );
    check(
        SHOP,
        |s| {
            let y = height(s, "Check stock");
            let r = Rect::from_min_max(pos2(0., y - 8.), pos2(600., y + 30.));
            add(s, Kind::Frame, "opt in stock", r);
        },
        &["+  opt in stock", "+  end"],
    );
}

#[test]
fn participants_come_go_and_change_places() {
    check(
        SHOP,
        |s| {
            add(
                s,
                Kind::Lifeline,
                "Audit log",
                Rect::from_min_size(pos2(4000., 60.), vec2(140., 300.)),
            )
        },
        &["+      participant Audit_log as Audit log"],
    );
    check(
        SHOP,
        |s| {
            add(
                s,
                Kind::ActorLifeline,
                "First",
                Rect::from_min_size(pos2(-900., 60.), vec2(140., 300.)),
            )
        },
        &["+  actor First"],
    );
    check(
        SHOP,
        |s| {
            let id = person(s, "Payment");
            s.remove(&[id]);
            shape(s, "slow").text = "gone".into();
        },
        &[
            "-      Shop->>Payment: Charge #35;1; Payment-->>Shop: Result",
            "-      Note right of Payment : slow",
            "+      Note right of Shop : gone",
        ],
    );
    let src = "sequenceDiagram\n  participant A as Ann\n  participant B %% bee\n  A->>B: hi\n";
    check(
        src,
        |s| {
            let (a, b) = (person(s, "A"), person(s, "B"));
            let (ra, rb) = (s.node(a).unwrap().rect, s.node(b).unwrap().rect);
            shape(s, "Ann").rect = rb;
            shape(s, "B").rect = ra;
        },
        &["+  participant B", "-  participant B %% bee", "+  %% bee"],
    );
}

#[test]
fn layout_comments_change_line_by_line() {
    let s = mermaid::decode(SHOP).unwrap();
    let full = mermaid::encode(&s);
    let src = format!(
        "{SHOP}\n{}",
        &full[full.find("%% linkcraft layout").unwrap()..]
    );
    let out = patched(&src, |s| {
        shape(s, "slow").rect = shape(s, "slow").rect.translate(vec2(3., 0.))
    });
    let diff = line_diff(&src, &out);
    assert_eq!(diff.len(), 2, "{diff:#?}");
    assert!(diff.iter().all(|l| l[1..].starts_with("%% @pos note.1 ")));
    let out = patched(&src, |s| message(s, "Sorry").waypoints[0].y += 2.);
    let diff = line_diff(&src, &out);
    assert_eq!(diff.len(), 2, "{diff:#?}");
    assert!(diff.iter().all(|l| l[1..].starts_with("%% @route Shop U ")));
    let out = patched(&src, |s| message(s, "Sorry").text = "No".into());
    assert_eq!(line_diff(&src, &out).len(), 2);
}

#[test]
fn line_endings_and_one_line_files() {
    let crlf = SHOP.replace('\n', "\r\n");
    let out = patched(crlf.trim_end(), |s| send(s, "U", "Shop", "Bye", 5000.));
    assert_eq!(out, format!("{}\r\n  U->>Shop: Bye", crlf.trim_end()));
    let one = "sequenceDiagram; A->>B: x; B->>A: y";
    let out = patched(one, |s| {
        let y = height(s, "x") + 5.;
        send(s, "A", "B", "z", y);
    });
    assert_eq!(out, "sequenceDiagram; A->>B: x; A->>B: z; B->>A: y");
}

#[test]
fn a_new_diagram_and_other_shapes() {
    let mut s = mermaid::decode(SHOP).unwrap();
    let source = Source::encode(&s);
    assert_eq!(source.patch(&s).text, mermaid::encode(&s));
    message(&mut s, "Sorry").text = "No".into();
    let out = source.patch(&s);
    assert_eq!(
        line_diff(source.text(), &out.text),
        ["-        Shop--xU: Sorry", "+        Shop--xU: No"]
    );

    // A shape without a place in a sequence diagram leaves the text alone and is
    // reported as not written.
    let before = s.clone();
    let service = cloud::find("aws/lambda")
        .unwrap()
        .node(s.next(), pos2(0., 0.));
    let id = service.id;
    s.nodes.push(service);
    let with = source.patch(&s);
    assert_eq!(with.text, source.patch(&before).text);
    assert_eq!(with.ids.len(), before.nodes.len() + before.links.len());
    assert!(!with.ids.contains_key(&id));

    s.nodes.clear();
    s.links.clear();
    let empty = Source::new(SHOP, &before).patch(&s).text;
    for kept in [
        "title: Checkout",
        "%%{init",
        "%% people first",
        "%% only once",
        "sequenceDiagram",
    ] {
        assert!(empty.contains(kept), "{empty}");
    }
    assert!(!empty.contains("Shop:"));
}

// ---------------------------------------------------------------------------
// Randomized
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Part {
    Message(usize, usize, usize, u8),
    Bar(usize, Vec<Part>),
    Note(usize, usize, u8),
    Block(usize, Vec<Vec<Part>>),
    Declare(usize, bool, bool),
    Comment,
}

fn part(depth: u32) -> BoxedStrategy<Part> {
    let leaf = prop_oneof![
        6 => (0..5usize, 0..5usize, 0..10usize, any::<u8>()).prop_map(|(a, b, o, s)| Part::Message(a, b, o, s)),
        1 => (0..5usize, 0..5usize, 0..3u8).prop_map(|(a, b, p)| Part::Note(a, b, p)),
        1 => (0..5usize, any::<bool>(), any::<bool>()).prop_map(|(a, l, k)| Part::Declare(a, l, k)),
        1 => Just(Part::Comment),
    ];
    if depth == 0 {
        return leaf.boxed();
    }
    prop_oneof![
        4 => leaf,
        1 => (0..5usize, prop::collection::vec(part(depth - 1), 1..4)).prop_map(|(a, p)| Part::Bar(a, p)),
        1 => (0..5usize, prop::collection::vec(prop::collection::vec(part(depth - 1), 0..4), 1..3))
            .prop_map(|(w, p)| Part::Block(w, p)),
    ]
    .boxed()
}

const ARROWS: [&str; 10] = [
    "->>", "-->>", "->", "-->", "-x", "--x", "-)", "--)", "<<->>", "<<-->>",
];

/// `n` makes every text different, so that lines can be told apart.
fn write(parts: &[Part], indent: &str, n: &mut usize, out: &mut Vec<String>) {
    for p in parts {
        *n += 1;
        let k = *n;
        match p {
            Part::Message(a, b, op, style) => {
                let gap = if style & 1 == 0 { "" } else { " " };
                let line = format!("p{a}{gap}{}{gap}p{b}: text {k}", ARROWS[*op]);
                match out.last_mut() {
                    Some(last)
                        if style % 7 == 0 && !last.contains("%%") && !last.contains("Diagram") =>
                    {
                        last.push_str(&format!("; {line}"))
                    }
                    _ if style % 5 == 0 => out.push(format!("{indent}{line} %% about {k}")),
                    _ => out.push(format!("{indent}{line}")),
                }
            }
            Part::Bar(a, inner) => {
                if k.is_multiple_of(2) {
                    out.push(format!("{indent}p0->>+p{a}: call {k}"));
                } else {
                    out.push(format!("{indent}activate p{a}"));
                }
                write(inner, indent, n, out);
                match k % 3 {
                    0 => out.push(format!("{indent}p{a}-->>-p1: back {k}")),
                    _ => out.push(format!("{indent}deactivate p{a}")),
                }
            }
            Part::Note(a, b, place) => out.push(match place {
                0 => format!("{indent}Note left of p{a}: note {k}"),
                1 => format!("{indent}note right of p{a}: note {k}"),
                _ => format!("{indent}Note over p{a},p{b}: note {k}"),
            }),
            Part::Block(word, sections) => {
                let (word, more) = [
                    ("alt", "else"),
                    ("par", "and"),
                    ("critical", "option"),
                    ("loop", ""),
                    ("opt", ""),
                ][*word];
                out.push(format!("{indent}{word} block {k}"));
                for (i, s) in sections.iter().enumerate() {
                    if i > 0 && more.is_empty() {
                        break;
                    }
                    if i > 0 {
                        out.push(format!("{indent}{more} case {k}.{i}"));
                    }
                    write(s, &format!("{indent}  "), n, out);
                }
                out.push(format!("{indent}end"));
            }
            Part::Declare(a, label, actor) => {
                let word = if *actor { "actor" } else { "participant" };
                let alias = if *label {
                    format!(" as Person {k}")
                } else {
                    String::new()
                };
                out.push(format!("{indent}{word} p{a}{alias}"));
            }
            Part::Comment => out.push(format!("{indent}%% comment {k}")),
        }
    }
}

fn pick(s: &Sheet, i: usize, want: impl Fn(&Node) -> bool) -> Option<Id> {
    let all: Vec<Id> = s.nodes.iter().filter(|n| want(n)).map(|n| n.id).collect();
    all.get(i % all.len().max(1)).copied()
}

fn edit(s: &mut Sheet, what: usize, a: usize, b: usize) {
    let life = |n: &Node| n.kind.is_lifeline();
    let dy = (b % 400) as f32 - 200.;
    let at = (!s.links.is_empty()).then(|| a % s.links.len());
    let node = |s: &mut Sheet, id: Id, f: &dyn Fn(&mut Node)| {
        s.nodes.iter_mut().filter(|n| n.id == id).for_each(f)
    };
    match (what, at) {
        (0, Some(i)) => s.links[i].text = ["", "Đọc; #1", "a : b %% c", "x\ny"][b % 4].into(),
        (1, Some(i)) => s.links[i].waypoints.iter_mut().for_each(|p| p.y += dy),
        (2, Some(i)) => drop(s.links.remove(i)),
        (3, Some(i)) => {
            let l = &mut s.links[i];
            (l.dashed, l.arrow, l.start_arrow) = (
                b.is_multiple_of(2),
                !b.is_multiple_of(3),
                b.is_multiple_of(5),
            );
            l.heads = [Head::Auto; 2];
        }
        (4, Some(i)) => {
            let l = &mut s.links[i];
            std::mem::swap(&mut l.from, &mut l.to);
        }
        (5, _) => {
            let (Some(x), Some(y)) = (pick(s, a, life), pick(s, b, life)) else {
                return;
            };
            let top = s.node(x).unwrap().rect.min.y;
            let mut l = Link::new(s.next(), x, y);
            l.text = "new".into();
            l.waypoints = vec![pos2(0., top + 70. + (b % 700) as f32)];
            s.links.push(l);
        }
        (6, _) => {
            if let Some(id) = pick(s, a, life) {
                // A new participant without a label would show the key it gets.
                let names = ["Zoë", "", "Two words", "p1"];
                node(s, id, &|n| {
                    n.text = names[if n.key.is_empty() { 0 } else { b % 4 }].into()
                });
            }
        }
        (7, _) => {
            if let Some(id) = pick(s, a, |n| !n.kind.is_lifeline()) {
                node(s, id, &|n| n.rect = n.rect.translate(vec2(0., dy)));
            }
        }
        (8, _) => {
            if let Some(id) = pick(s, a, |_| true) {
                s.remove(&[id]);
            }
        }
        (9, _) => {
            // A column goes elsewhere with its bars, as on the canvas.
            if let Some(id) = pick(s, a, life) {
                let ids = s.descendants(&[id]);
                let d = vec2((b % 900) as f32 - 450. + 0.3, 0.);
                for n in s.nodes.iter_mut().filter(|n| ids.contains(&n.id)) {
                    n.rect = n.rect.translate(d);
                }
            }
        }
        (10, _) => {
            let mut n = Node::new(
                s.next(),
                Kind::Lifeline,
                pos2((b % 1500) as f32 + 0.7, 200.),
                1,
            );
            n.text = "Newcomer".into();
            s.nodes.push(n);
        }
        (11, _) => {
            let kind = [Kind::Frame, Kind::Note, Kind::Activation][a % 3];
            let Some(owner) = pick(s, b, life) else {
                return;
            };
            let c = s.node(owner).unwrap().rect.center().x;
            let mut n = Node::new(s.next(), kind, pos2(c, 150. + (a % 600) as f32), 1);
            n.text = ["loop again", "remark", ""][a % 3].into();
            n.parent = (kind == Kind::Activation).then_some(owner);
            s.nodes.push(n);
        }
        (12, _) => {
            if let Some(id) = pick(s, a, |n| matches!(n.kind, Kind::Frame | Kind::Activation)) {
                node(s, id, &|n| {
                    n.rect.max.y = (n.rect.max.y + dy).max(n.rect.min.y + 12.)
                });
            }
        }
        (13, _) => {
            if let Some(id) = pick(s, a, |n| {
                matches!(n.kind, Kind::Frame | Kind::Section | Kind::Note)
            }) {
                node(s, id, &|n| {
                    n.text = ["alt yes", "loop #1", "maybe"][b % 3].into()
                });
            }
        }
        _ => {}
    }
}

/// The statements a sheet stands for, whatever its participants are called.
fn drawn(s: &Sheet) -> String {
    let order: Vec<Id> = sequence::participants(s).iter().map(|n| n.id).collect();
    let mut s = s.clone();
    for n in &mut s.nodes {
        if let Some(i) = order.iter().position(|id| *id == n.id) {
            // Without a label the name is shown.
            if n.text.is_empty() {
                n.text.clone_from(&n.key);
            }
            n.key = format!("k{i}");
        }
    }
    let text = mermaid::encode_as(&s, mermaid::Flavor::Sequence);
    text.split("\n%% linkcraft").next().unwrap().to_string()
}

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(384),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn random_edits_touch_nothing_else(
        parts in prop::collection::vec(part(2), 1..9),
        edits in prop::collection::vec((0..14usize, any::<usize>(), any::<usize>()), 1..4),
        crlf in any::<bool>(),
        final_newline in any::<bool>(),
        with_layout in any::<bool>(),
    ) {
        let mut out = vec!["sequenceDiagram".to_string()];
        write(&parts, "    ", &mut 0, &mut out);
        let mut src = out.join("\n");
        prop_assume!(mermaid::decode(&src).is_ok());
        if with_layout {
            let full = mermaid::encode(&mermaid::decode(&src).unwrap());
            src = format!("{src}\n{}", full[full.find("%% linkcraft").unwrap()..].trim_end());
        }
        if final_newline {
            src.push('\n');
        }
        if crlf {
            src = src.replace('\n', "\r\n");
        }
        let before = mermaid::decode(&src).unwrap();
        let source = Source::new(&src, &before);
        let mut sheet = before.clone();
        for (what, a, b) in &edits {
            edit(&mut sheet, *what, *a, *b);
        }
        let patched = source.patch(&sheet);
        let text = &patched.text;
        prop_assert_ne!(patched.scope, Scope::Rewritten, "{:?}\n{}\n----\n{}\n----\n{}", edits, src, text, drawn(&sheet));
        prop_assert_eq!(text.ends_with('\n'), final_newline);
        let bare = text.replace("\r\n", "").matches('\n').count();
        let endings_kept = if crlf { bare == 0 } else { !text.contains('\r') };
        prop_assert!(endings_kept, "line endings changed");

        // Lines nobody touched are still there, wherever they went.
        let same_people = {
            let order = |s: &Sheet| -> Vec<Id> { sequence::participants(s).iter().map(|n| n.id).collect() };
            order(&before) == order(&sheet)
        };
        let columns = |s: &Sheet| -> Vec<String> {
            sequence::participants(s).iter().map(|n| n.rect.center().x.to_string()).collect()
        };
        let same_columns = same_people && columns(&before) == columns(&sheet);
        // Sections take the keyword of the block they lie in.
        let blocks = |s: &Sheet| -> Vec<Node> {
            let part = |n: &&Node| matches!(n.kind, Kind::Frame | Kind::Section);
            s.nodes.iter().filter(part).cloned().collect()
        };
        let same_blocks = blocks(&before) == blocks(&sheet);
        // A section whose block another one cuts short is reported as not written.
        let kept = |id: Id| patched.ids.contains_key(&id) && match (before.node(id), sheet.node(id)) {
            (Some(a), Some(b)) => {
                (a.kind, &a.text, a.parent) == (b.kind, &b.text, b.parent)
                    // A section uses the keyword of its block.
                    && (a.kind != Kind::Section || same_blocks)
                    && (a.kind != Kind::Note || same_columns && a.rect.x_range() == b.rect.x_range())
            }
            _ => before.link(id).zip(sheet.link(id)).is_some_and(|(a, b)| {
                (a.from, a.to, &a.text, a.dashed, a.arrow, a.start_arrow, a.heads)
                    == (b.from, b.to, &b.text, b.dashed, b.arrow, b.start_arrow, b.heads)
            }),
        };
        let (_, map) = mermaid::locate(&src).unwrap();
        let mut left: Vec<&str> = text.lines().map(str::trim).collect();
        let mut start = 0;
        for l in src.split_inclusive('\n') {
            let range = start..start + l.len();
            start = range.end;
            let mut free = l.contains("%% @") || l.trim() == "end";
            for s in map.stmts.iter().filter(|s| range.contains(&s.range.start)) {
                if let StmtKind::Step(step) = &s.kind {
                    let who = step.events.is_empty() && !same_people;
                    free |= who || step.mark.is_some()
                        || step.who.iter().any(|(id, _)| step.events.is_empty() && !kept(*id))
                        || step.events.iter().any(|e| !matches!(e, Event::End(_)) && !kept(e.id()));
                }
                // A move can part statements that share a line.
                free |= l.contains("; ");
            }
            if !free {
                let at = left.iter().position(|t| *t == l.trim());
                prop_assert!(
                    at.is_some()
                        || !l.trim_start().starts_with("%%") && l.contains("%%")
                        // Moved next to statements that share a line.
                        || text.lines().any(|t| t.contains("; ") && t.contains(l.trim())),
                    "lost {l:?}\n{edits:?}\n{src}\n----\n{text}"
                );
                at.map(|i| left.remove(i));
            }
            if let Some((_, c)) = l.split_once("%% ").filter(|_| !l.contains("%% @")) {
                prop_assert!(text.contains(c.trim_end()), "lost {c:?}\n{src}\n----\n{text}");
            }
        }

        // The text draws the canvas.
        if sequence::participants(&sheet).is_empty() {
            return Ok(());
        }
        let back = mermaid::decode(text).unwrap();
        prop_assert_eq!(drawn(&back), drawn(&sheet), "{:?}\n{}\n----\n{}", edits, src, text);
        let want: HashSet<Id> = sheet.links.iter().map(|l| l.id).collect();
        prop_assert!(want.iter().all(|id| patched.ids.contains_key(id)));
        for l in &sheet.links {
            let there = back.link(patched.ids[&l.id]).unwrap();
            prop_assert_eq!(&there.text.replace('\n', " "), &l.text.replace('\n', " "));
        }
        if with_layout {
            for n in sheet.nodes.iter().filter(|n| patched.ids.contains_key(&n.id)) {
                let r = back.node(patched.ids[&n.id]).unwrap().rect;
                if n.kind != Kind::Activation {
                    prop_assert!((r.min - n.rect.min).length() < 0.2, "{:?} {} moved\n{}\n----\n{}", n.kind, n.text, src, text);
                }
            }
        }
        prop_assert_eq!(&source.patch(&sheet).text, text);
        prop_assert_eq!(source.patch(&before).text, src);
        prop_assert_eq!(&Source::new(text, &back).patch(&back).text, text);
    }
}

//! Canvas edits written back into Mermaid text: the exact line diff of every kind
//! of edit, and a randomized check that nothing else in the text changes.

#[path = "support/line_diff.rs"]
mod line_diff;

use eframe::egui::{pos2, vec2};
use line_diff::line_diff;
use linkcraft::{
    cloud,
    mermaid::{self, Scope, Source},
    model::{Head, Id, Kind, Link, Node, Sheet},
};
use proptest::prelude::*;
use std::collections::{HashMap, HashSet};

fn patch(src: &str, edit: impl FnOnce(&mut Sheet)) -> String {
    let mut sheet = mermaid::decode(src).unwrap();
    let source = Source::new(src, &sheet);
    assert_eq!(source.patch(&sheet).text, src, "no edit, no change");
    edit(&mut sheet);
    let out = source.patch(&sheet);
    assert_ne!(out.scope, Scope::Rewritten, "{}", out.text);
    out.text
}

#[track_caller]
fn check(src: &str, edit: impl FnOnce(&mut Sheet), want: &[&str]) {
    let out = patch(src, edit);
    assert_eq!(line_diff(src, &out), want, "\n{out}");
}

fn id(s: &Sheet, key: &str) -> Id {
    s.nodes.iter().find(|n| n.key == key).unwrap().id
}
fn node<'a>(s: &'a mut Sheet, key: &str) -> &'a mut Node {
    s.nodes.iter_mut().find(|n| n.key == key).unwrap()
}
fn link<'a>(s: &'a mut Sheet, a: &str, b: &str) -> &'a mut Link {
    let (a, b) = (id(s, a), id(s, b));
    s.links
        .iter_mut()
        .find(|l| l.from == a && l.to == b)
        .unwrap()
}
fn rename(s: &mut Sheet, key: &str, text: &str) {
    node(s, key).text = text.into();
}
fn delete(s: &mut Sheet, key: &str) {
    let id = id(s, key);
    s.remove(&[id]);
}
fn connect(s: &mut Sheet, a: &str, b: &str) {
    let l = Link::new(s.next(), id(s, a), id(s, b));
    s.links.push(l);
}
fn add(s: &mut Sheet, kind: Kind, text: &str) -> Id {
    let mut n = Node::new(s.next(), kind, pos2(900., 900.), 1);
    n.text = text.into();
    s.nodes.push(n);
    s.nodes.last().unwrap().id
}
fn reverse(l: &mut Link) {
    std::mem::swap(&mut l.from, &mut l.to);
    std::mem::swap(&mut l.start_arrow, &mut l.arrow);
}

/// A bit of everything a hand-written file contains.
const FLOW: &str = r##"---
title: Checkout
---
%%{init: {"theme": "neutral"}}%%
flowchart LR
  %% entry point
  A([Start]) --> B[Validate order]:::hot --> C{Paid?}

  C -->|Yes| D["Ship \ pack"]; C -- No --> E(Refund)   %% money back
  subgraph wh [Warehouse]
    direction TB
    %% robots live here
    D --> P[(Stock)]
    F[Pick]
  end
  E & F ==> G[/Report/]

  classDef hot fill:#f96,stroke:#333;
  class A,E cold
  style D fill:#fff,rx:5
  linkStyle 0,3 stroke:#f00
  click B "https://example.com/a;b" "Open"
  accDescr: how an order moves
"##;

/// `FLOW` with layout lines for every node.
fn flow_with_layout() -> String {
    let s = mermaid::decode(FLOW).unwrap();
    let full = mermaid::encode(&s);
    let at = full.find("%% linkcraft layout").unwrap();
    format!("{FLOW}\n{}", &full[at..])
}

#[test]
fn fixture_reads_as_intended() {
    let mut s = mermaid::decode(FLOW).unwrap();
    let keys: HashSet<&str> = s.nodes.iter().map(|n| n.key.as_str()).collect();
    let all = ["A", "B", "C", "D", "E", "F", "G", "P", "wh"];
    assert_eq!(keys, HashSet::from(all));
    assert_eq!(s.links.len(), 7);
    assert_eq!(link(&mut s, "C", "E").text, "No");
    assert_eq!(node(&mut s, "B").text, "Validate order");
}

#[test]
fn rename_changes_only_the_defining_line() {
    check(
        FLOW,
        |s| rename(s, "B", "Check order"),
        &[
            "-  A([Start]) --> B[Validate order]:::hot --> C{Paid?}",
            "+  A([Start]) --> B[Check order]:::hot --> C{Paid?}",
        ],
    );
    // Quotes appear only when the text needs them or already had them.
    check(
        FLOW,
        |s| rename(s, "F", "Đóng gói (nhanh) \"50%%\" 日本 🚀\nsau đó gửi"),
        &[
            "-    F[Pick]",
            "+    F[\"Đóng gói (nhanh) '50#37;#37;' 日本 🚀<br>sau đó gửi\"]",
        ],
    );
    check(
        FLOW,
        |s| rename(s, "D", "Ship"),
        &[
            "-  C -->|Yes| D[\"Ship \\ pack\"]; C -- No --> E(Refund)   %% money back",
            "+  C -->|Yes| D[\"Ship\"]; C -- No --> E(Refund)   %% money back",
        ],
    );
    check(
        FLOW,
        |s| rename(s, "wh", "Depot"),
        &["-  subgraph wh [Warehouse]", "+  subgraph wh [Depot]"],
    );
}

#[test]
fn rename_a_node_that_only_has_an_id() {
    check(
        "graph TD\nA --> B\nB --> C\n",
        |s| rename(s, "B", "Middle"),
        &["-A --> B", "+A --> B(\"Middle\")"],
    );
    check(
        "graph TD\nA --> B\nB\n",
        |s| rename(s, "B", "Middle"),
        &["-B", "+B(\"Middle\")"],
    );
    check(
        "graph TD\nsubgraph My Group\nA\nend\n",
        |s| rename(s, "MyGroup", "Yours"),
        &["-subgraph My Group", "+subgraph MyGroup[\"Yours\"]"],
    );
    check(
        "graph TD\nA@{ shape: docs } --> B\n",
        |s| rename(s, "A", "Papers"),
        &["+A(\"Papers\")"],
    );
}

#[test]
fn add_a_node_and_connect_it() {
    check(FLOW, |s| connect(s, "G", "A"), &["+  G --> A"]);
    let text = flow_with_layout();
    check(
        &text,
        |s| {
            let n = add(s, Kind::Decision, "Fraud check");
            let from = id(s, "A");
            let l = Link::new(s.next(), from, n);
            s.links.push(l);
        },
        &[
            "+  Fraud_check{\"Fraud check\"}",
            "+  A --> Fraud_check",
            "+%% @pos Fraud_check 822 848 156 104",
        ],
    );
}

#[test]
fn add_a_node_inside_a_subgraph() {
    let text = flow_with_layout();
    let out = patch(&text, |s| {
        let n = add(s, Kind::Process, "Pack");
        let wh = id(s, "wh");
        let r = node(s, "F").rect;
        s.set_parent(n, Some(wh));
        s.nodes.iter_mut().find(|v| v.id == n).unwrap().rect = r.translate(vec2(5., 5.));
    });
    let diff = line_diff(&text, &out);
    assert_eq!(diff.len(), 2, "{diff:?}");
    assert_eq!(diff[0], "+    Pack[\"Pack\"]");
    assert!(out.contains("    F[Pick]\n    Pack[\"Pack\"]\n  end\n"));
}

#[test]
fn delete_a_node_and_every_reference_to_it() {
    check(
        FLOW,
        |s| delete(s, "B"),
        &[
            "-  A([Start]) --> B[Validate order]:::hot --> C{Paid?}",
            "+  A([Start])",
            "+  C{Paid?}",
            "-  linkStyle 0,3 stroke:#f00",
            "-  click B \"https://example.com/a;b\" \"Open\"",
            "+  linkStyle 1 stroke:#f00",
        ],
    );
    check(
        FLOW,
        |s| delete(s, "E"),
        &[
            "-  C -->|Yes| D[\"Ship \\ pack\"]; C -- No --> E(Refund)   %% money back",
            "+  C -->|Yes| D[\"Ship \\ pack\"]   %% money back",
            "-  E & F ==> G[/Report/]",
            "+  F ==> G[/Report/]",
            "-  class A,E cold",
            "+  class A cold",
            "-  linkStyle 0,3 stroke:#f00",
            "+  linkStyle 0 stroke:#f00",
        ],
    );
    check(
        "flowchart TD\n  A --> B\n  B --> C  %% keep me\n  C --> A\n",
        |s| delete(s, "B"),
        &["-  A --> B", "-  B --> C  %% keep me", "+  %% keep me"],
    );
}

#[test]
fn delete_a_subgraph_with_its_nodes() {
    check(
        FLOW,
        |s| delete(s, "wh"),
        &[
            "-  C -->|Yes| D[\"Ship \\ pack\"]; C -- No --> E(Refund)   %% money back",
            "-  subgraph wh [Warehouse]",
            "-    direction TB",
            "+  C -- No --> E(Refund)   %% money back",
            "-    D --> P[(Stock)]",
            "-    F[Pick]",
            "-  end",
            "-  E & F ==> G[/Report/]",
            "+  E ==> G[/Report/]",
            "-  style D fill:#fff,rx:5",
            "-  linkStyle 0,3 stroke:#f00",
            "+  linkStyle 0,2 stroke:#f00",
        ],
    );
}

#[test]
fn disconnect_keeps_both_nodes() {
    let cut = |a: &'static str, b: &'static str| {
        move |s: &mut Sheet| {
            let l = link(s, a, b).id;
            s.remove(&[l]);
        }
    };
    check(
        FLOW,
        cut("B", "C"),
        &[
            "-  A([Start]) --> B[Validate order]:::hot --> C{Paid?}",
            "+  A([Start]) --> B[Validate order]:::hot",
            "+  C{Paid?}",
            "-  linkStyle 0,3 stroke:#f00",
            "+  linkStyle 0,2 stroke:#f00",
        ],
    );
    // One of the links that `&` draws at once.
    check(
        FLOW,
        cut("E", "G"),
        &["-  E & F ==> G[/Report/]", "+  G[/Report/]", "+  F ==> G"],
    );
    check(
        "graph LR\nA[One]\nB[Two]\nA --> B\nB --> A\n",
        cut("A", "B"),
        &["-A --> B"],
    );
    check(
        "graph LR\nA --> B\n",
        cut("A", "B"),
        &["-A --> B", "+A", "+B"],
    );
}

#[test]
fn restyle_links() {
    check(
        FLOW,
        |s| link(s, "C", "D").text = "Đã trả".into(),
        &[
            "-  C -->|Yes| D[\"Ship \\ pack\"]; C -- No --> E(Refund)   %% money back",
            "+  C -->|Đã trả| D[\"Ship \\ pack\"]; C -- No --> E(Refund)   %% money back",
        ],
    );
    check(
        FLOW,
        |s| link(s, "C", "E").dashed = true,
        &[
            "-  C -->|Yes| D[\"Ship \\ pack\"]; C -- No --> E(Refund)   %% money back",
            "+  C -->|Yes| D[\"Ship \\ pack\"]; C -.->|\"No\"| E(Refund)   %% money back",
        ],
    );
    check(
        FLOW,
        |s| link(s, "A", "B").text = "a|b".into(),
        &[
            "-  A([Start]) --> B[Validate order]:::hot --> C{Paid?}",
            "+  A([Start]) -->|\"a/b\"| B[Validate order]:::hot --> C{Paid?}",
        ],
    );
    check(
        FLOW,
        |s| reverse(link(s, "D", "P")),
        // Mermaid has no start-only arrow, so the arrow follows the new direction.
        &["-    D --> P[(Stock)]", "+    P[(Stock)] --> D"],
    );
    check(
        FLOW,
        |s| {
            let l = link(s, "D", "P");
            (l.color, l.width) = (0x00aa00, 3.);
        },
        &["+  linkStyle 4 stroke:#00aa00,stroke-width:3px"],
    );
}

#[test]
fn restyle_nodes() {
    check(
        FLOW,
        |s| node(s, "D").fill = 0xffe6de,
        &["-  style D fill:#fff,rx:5", "+  style D fill:#ffe6de,rx:5"],
    );
    check(
        FLOW,
        |s| {
            let n = node(s, "G");
            (n.fill, n.bold, n.size) = (0xd9f5ea, false, 20.);
        },
        &["+  style G fill:#d9f5ea,font-size:20px,font-weight:normal"],
    );
    check(
        FLOW,
        |s| node(s, "F").kind = Kind::Hexagon,
        &["-    F[Pick]", "+    F{{\"Pick\"}}"],
    );
}

#[test]
fn regroup_nodes() {
    // Into a subgraph: naming the node there is enough.
    check(
        FLOW,
        |s| {
            let (g, wh) = (id(s, "G"), id(s, "wh"));
            s.set_parent(g, Some(wh));
        },
        &["+    G"],
    );
    // Out of one: its line moves.
    let out = patch(FLOW, |s| {
        let f = id(s, "F");
        s.set_parent(f, None);
    });
    assert_eq!(line_diff(FLOW, &out), ["-    F[Pick]", "+  F[Pick]"]);
    // An edge that puts its nodes in the subgraph has to leave with the node.
    check(
        "flowchart TD\n subgraph g\n  A --> B\n end\n",
        |s| {
            let a = id(s, "A");
            s.set_parent(a, None);
        },
        &["-  A --> B", "+  B", "+ A --> B"],
    );
    check(
        FLOW,
        |s| {
            let ids = [id(s, "A"), id(s, "G")];
            s.group_selection(&ids, 1).unwrap();
        },
        &["+  subgraph Group[\"Group\"]", "+    A", "+    G", "+  end"],
    );
    check(
        FLOW,
        |s| {
            let wh = id(s, "wh");
            s.ungroup_selection(&[wh]);
        },
        &["-  subgraph wh [Warehouse]", "-    direction TB", "-  end"],
    );
}

#[test]
fn nest_a_subgraph_with_its_content() {
    let src = "flowchart TD\n  subgraph a\n    X\n  end\n  subgraph b\n    %% about Y\n    Y[y] --> Z\n  end\n  X --> Y\n";
    let out = patch(src, |s| {
        let (a, b) = (id(s, "a"), id(s, "b"));
        s.set_parent(b, Some(a));
    });
    assert_eq!(
        out,
        "flowchart TD\n  subgraph a\n    X\n  subgraph b\n    %% about Y\n    Y[y] --> Z\n  end\n  end\n  X --> Y\n"
    );
}

#[test]
fn turn_nested_subgraphs_inside_out() {
    let src =
        "flowchart TD\n  subgraph a\n    x\n    subgraph b\n      y %% note\n    end\n  end\n";
    let out = patch(src, |s| {
        let (a, b) = (id(s, "a"), id(s, "b"));
        s.set_parent(b, None);
        s.set_parent(a, Some(b));
    });
    let back = mermaid::decode(&out).unwrap();
    let parent = |key: &str| {
        let n = back.nodes.iter().find(|n| n.key == key).unwrap();
        n.parent.map(|p| back.node(p).unwrap().key.clone())
    };
    assert_eq!(
        ["x", "y", "a", "b"].map(parent),
        [Some("a".into()), Some("b".into()), Some("b".into()), None]
    );
    assert!(out.contains("      y %% note\n"), "{out}");
}

#[test]
fn move_changes_one_layout_line() {
    let text = flow_with_layout();
    let mut old = String::new();
    let out = patch(&text, |s| {
        let n = node(s, "A");
        old = format!("-%% @pos A {} {} 144 52", n.rect.min.x, n.rect.min.y);
        n.rect = n.rect.translate(vec2(-40., -200.));
    });
    let diff = line_diff(&text, &out);
    assert_eq!(diff.len(), 2, "{diff:?}");
    assert_eq!(diff[0], old);
    assert!(diff[1].starts_with("+%% @pos A "));

    // The first move in a file without layout lines appends them all.
    let out = patch(FLOW, |s| {
        let n = node(s, "A");
        n.rect = n.rect.translate(vec2(-40., -200.));
    });
    assert!(out.starts_with(FLOW));
    assert_eq!(
        out[FLOW.len()..]
            .lines()
            .filter(|l| l.contains("@pos"))
            .count(),
        9
    );
}

#[test]
fn bend_and_straighten_a_connector() {
    let text = flow_with_layout();
    let bent = patch(&text, |s| {
        link(s, "C", "D").waypoints = vec![pos2(10., 20.), pos2(30.5, 40.)];
    });
    assert_eq!(line_diff(&text, &bent), ["+%% @route C D 10,20 30.5,40"]);
    let straight = patch(&bent, |s| link(s, "C", "D").waypoints.clear());
    assert_eq!(straight, text);
}

#[test]
fn undo_and_redo_give_the_same_bytes_back() {
    let text = flow_with_layout();
    let before = mermaid::decode(&text).unwrap();
    let source = Source::new(&text, &before);
    let mut after = before.clone();
    delete(&mut after, "C");
    rename(&mut after, "A", "Begin");
    let edited = source.patch(&after).text;
    assert_ne!(edited, text);
    assert_eq!(source.patch(&before).text, text, "undo");
    assert_eq!(source.patch(&before).scope, Scope::Unchanged);
    assert_eq!(source.patch(&after).text, edited, "redo");
}

#[test]
fn line_endings_tabs_and_missing_final_newline_survive() {
    let src = "flowchart TD\r\n\tA[One] --> B\r\n\r\n\t%% note\r\n\tB --> C[Three]";
    assert_eq!(
        patch(src, |s| {
            connect(s, "C", "A");
            rename(s, "A", "Uno");
        }),
        "flowchart TD\r\n\tA[Uno] --> B\r\n\r\n\t%% note\r\n\tB --> C[Three]\r\n\tC --> A"
    );
    assert_eq!(
        patch(src, |s| delete(s, "C")),
        "flowchart TD\r\n\tA[One] --> B\r\n\r\n\t%% note"
    );
    // Mixed endings: every line keeps its own.
    let mixed = "flowchart TD\n  A --> B\r\n  B --> C\n";
    assert_eq!(
        patch(mixed, |s| rename(s, "A", "x")),
        "flowchart TD\n  A(\"x\") --> B\r\n  B --> C\n"
    );
}

#[test]
fn everything_on_one_line() {
    let src = "graph LR; A[a]-->B; subgraph g; C; end; B-->C;";
    assert_eq!(
        patch(src, |s| delete(s, "B")),
        "graph LR; A[a]; subgraph g; C; end;"
    );
    assert_eq!(
        patch(src, |s| {
            let (a, g) = (id(s, "A"), id(s, "g"));
            s.set_parent(a, Some(g));
        }),
        "graph LR; A[a]-->B; subgraph g; C; A; end; B-->C;"
    );
}

#[test]
fn copies_get_their_own_key() {
    check(
        "flowchart LR\n  A[One] --> B[Two]\n",
        |s| {
            let mut copy = node(s, "A").clone();
            copy.id = s.next();
            s.nodes.insert(0, copy);
        },
        &[
            "+  One[\"One\"]",
            "+",
            "+%% linkcraft layout: restores manual positions on import; safe to delete",
            "+%% @pos A 70 70 156 68",
            "+%% @pos B 310 70 156 68",
            "+%% @pos One 70 70 156 68",
        ],
    );
}

#[test]
fn deleting_everything_leaves_the_header_and_comments() {
    let out = patch("flowchart LR\n  %% why\n  A --> B\n", |s| {
        s.nodes.clear();
        s.links.clear();
    });
    assert_eq!(out, "flowchart LR\n  %% why\n");
}

const ER: &str = r#"erDiagram
    %% people
    CUSTOMER ||--o{ ORDER : places
    CUSTOMER {
        string name
        string email UK "login"   %% unique
    }
    ORDER 1 to 1+ LINE : "has many"
    p[Person]
    style p fill:#fff
"#;

#[test]
fn er_edits() {
    check(
        ER,
        |s| {
            rename(
                s,
                "CUSTOMER",
                "CUSTOMER\nname: text\nemail: string UK \"login\"\nage: int",
            )
        },
        &[
            "-        string name",
            "+        text name",
            "+        int age",
        ],
    );
    check(
        ER,
        |s| rename(s, "p", "Human\nid: int PK"),
        &[
            "-    p[Person]",
            "+    p[Human] {",
            "+        int id PK",
            "+    }",
        ],
    );
    check(
        ER,
        |s| rename(s, "ORDER", "Order\nid: int"),
        &["+    ORDER[\"Order\"] {", "+        int id", "+    }"],
    );
    check(
        ER,
        |s| {
            let l = link(s, "ORDER", "LINE");
            l.heads = [Head::One, Head::ZeroOrMany];
            l.text = "lists".into();
        },
        &[
            "-    ORDER 1 to 1+ LINE : \"has many\"",
            "+    ORDER ||--o{ LINE : \"lists\"",
        ],
    );
    check(
        ER,
        |s| delete(s, "CUSTOMER"),
        &[
            "-    CUSTOMER ||--o{ ORDER : places",
            "-    CUSTOMER {",
            "-        string name",
            "-        string email UK \"login\"   %% unique",
            "-    }",
            "+        %% unique",
        ],
    );
    check(
        ER,
        |s| {
            let l = link(s, "CUSTOMER", "ORDER");
            std::mem::swap(&mut l.from, &mut l.to);
        },
        &[
            "-    CUSTOMER ||--o{ ORDER : places",
            "+    ORDER ||--o{ CUSTOMER : places",
        ],
    );
}

const CLASS: &str = r#"classDiagram
    direction LR
    Animal <|-- Duck : is a
    Animal : +int age
    Animal: +run()
    class Duck{
        <<bird>>
        +swim()
    }
    note for Duck "can fly"
    namespace Zoo {
        class Cage~T~
        class Keeper {
            +feed()
        }
    }
    Keeper "1" --> "*" Cage : opens
"#;

#[test]
fn class_edits() {
    check(
        CLASS,
        |s| rename(s, "Animal", "Animal\n+int age\n+String name\n+walk()"),
        &[
            "-    Animal: +run()",
            "+    Animal: +String name",
            "+    Animal : +walk()",
        ],
    );
    check(
        CLASS,
        |s| rename(s, "Duck", "<<bird>>\n<<wild>>\nMallard\n+swim()\n+quack()"),
        &[
            "-    class Duck{",
            "+    class Duck[\"Mallard\"]{",
            "+        <<wild>>",
            "+        +quack()",
        ],
    );
    check(
        CLASS,
        |s| {
            let l = link(s, "Keeper", "Cage");
            l.end_labels[1] = "1..*".into();
            l.text = String::new();
        },
        &[
            "-    Keeper \"1\" --> \"*\" Cage : opens",
            "+    Keeper \"1\" --> \"1..*\" Cage",
        ],
    );
    check(
        CLASS,
        |s| delete(s, "Duck"),
        &[
            "-    Animal <|-- Duck : is a",
            "-    class Duck{",
            "-        <<bird>>",
            "-        +swim()",
            "-    }",
            "-    note for Duck \"can fly\"",
        ],
    );
    check(
        CLASS,
        |s| {
            let k = id(s, "Keeper");
            s.set_parent(k, None);
        },
        &[
            "+    }",
            "+    Keeper \"1\" --> \"*\" Cage : opens",
            "-    }",
            "-    Keeper \"1\" --> \"*\" Cage : opens",
        ],
    );
    check(
        CLASS,
        |s| rename(s, "Zoo", "Park"),
        &["-    namespace Zoo {", "+    namespace Park {"],
    );
    check(
        CLASS,
        |s| node(s, "Animal").fill = 0xffffff,
        &["+    style Animal fill:#ffffff"],
    );
}

#[test]
fn a_fresh_text_can_be_patched_too() {
    let mut s = Sheet::demo();
    let source = Source::encode(&s);
    assert_eq!(source.text(), mermaid::encode(&s));
    s.nodes[1].text = "Peer review".into();
    let out = source.patch(&s);
    assert_eq!(
        line_diff(source.text(), &out.text),
        [
            "-    Editorial_review(\"Editorial review\")",
            "+    Editorial_review(\"Peer review\")"
        ],
        "the key made from the old label stays"
    );
}

// ---------------------------------------------------------------------------
// Randomized edits
// ---------------------------------------------------------------------------

const COUNT: usize = 9;

#[derive(Clone, Debug)]
enum Line {
    Decl(usize, usize),
    Edge(Vec<usize>, usize, usize),
    Multi(usize, usize, usize),
    Fan(usize, usize, usize),
    Group(Vec<Line>),
    Fixed(usize),
}

const FIXED: [&str; 8] = [
    "",
    "%% a comment with n1 --> n2",
    "\t",
    "classDef hot fill:#f96,stroke:#333;",
    "accTitle: words LinkCraft skips",
    "   %%odd comment",
    "linkStyle default stroke:#aaa",
    "???",
];

fn line(depth: u32) -> BoxedStrategy<Line> {
    let n = 0..COUNT;
    let flat = prop_oneof![
        3 => (n.clone(), 0..8usize).prop_map(|(a, s)| Line::Decl(a, s)),
        4 => (prop::collection::vec(n.clone(), 2..5), 0..9usize, 0..8usize)
            .prop_map(|(v, op, s)| Line::Edge(v, op, s)),
        1 => (n.clone(), n.clone(), n.clone()).prop_map(|(a, b, c)| Line::Multi(a, b, c)),
        1 => (n.clone(), n.clone(), n).prop_map(|(a, b, c)| Line::Fan(a, b, c)),
        3 => (0..FIXED.len()).prop_map(Line::Fixed),
    ];
    if depth == 0 {
        return flat.boxed();
    }
    prop_oneof![
        5 => flat,
        1 => prop::collection::vec(line(depth - 1), 0..5).prop_map(Line::Group),
    ]
    .boxed()
}

fn write(lines: &[Line], indent: &str, groups: &mut usize, out: &mut Vec<String>) {
    const SHAPES: [(&str, &str); 8] = [
        ("[Label ", "]"),
        ("[\"Quoted (label) ", "\"]"),
        ("(Round ", ")"),
        ("{Is it ", "}:::hot"),
        ("([Nhãn ", "])"),
        ("[(\"a --> b; ", "\")]"),
        ("", ""),
        ("", ":::cold"),
    ];
    const OPS: [&str; 9] = [
        "-->",
        "---",
        "-.->",
        "==>",
        "-->|yes|",
        "-->|\"no; way\"|",
        "-- text -->",
        "----->",
        "<-->",
    ];
    let shaped = |n: usize, s: usize| match SHAPES[s] {
        ("", tail) => format!("n{n}{tail}"),
        (open, close) => format!("n{n}{open}{n}{close}"),
    };
    for l in lines {
        let text = match l {
            Line::Decl(a, s) => shaped(*a, if *s == 7 { 0 } else { *s }),
            Line::Edge(v, op, s) => {
                let mut t = shaped(v[0], *s);
                for (i, n) in v[1..].iter().enumerate() {
                    t += &format!(
                        " {} {}",
                        OPS[(op + i) % OPS.len()],
                        shaped(*n, (s + i + 5) % 8)
                    );
                }
                t
            }
            Line::Multi(a, b, c) => format!("n{a} --> n{b}; n{b} -.-> n{c};  %% two"),
            Line::Fan(a, b, c) => format!("n{a} & n{b} --> n{c}"),
            Line::Fixed(i) => FIXED[*i].to_string(),
            Line::Group(inner) => {
                let k = *groups;
                *groups += 1;
                out.push(format!("{indent}subgraph g{k} [Group {k}]"));
                write(inner, &format!("{indent}  "), groups, out);
                "end".into()
            }
        };
        out.push(format!("{indent}{text}"));
    }
}

#[derive(Clone, Debug)]
enum Edit {
    Rename(usize, usize),
    Delete(usize),
    Add(usize),
    Connect(usize, usize),
    Disconnect(usize),
    Relabel(usize, usize),
    Dash(usize),
    Reverse(usize),
    Shape(usize, usize),
    Fill(usize, u32),
    LinkColor(usize, u32),
    Parent(usize, usize),
    Group(usize, usize),
    Ungroup(usize),
    Move(usize),
    Bend(usize),
}

fn edit() -> impl Strategy<Value = Edit> {
    let i = any::<usize>;
    prop_oneof![
        2 => (i(), i()).prop_map(|(a, b)| Edit::Rename(a, b)),
        2 => i().prop_map(Edit::Delete),
        1 => i().prop_map(Edit::Add),
        2 => (i(), i()).prop_map(|(a, b)| Edit::Connect(a, b)),
        2 => i().prop_map(Edit::Disconnect),
        1 => (i(), i()).prop_map(|(a, b)| Edit::Relabel(a, b)),
        1 => i().prop_map(Edit::Dash),
        1 => i().prop_map(Edit::Reverse),
        1 => (i(), i()).prop_map(|(a, b)| Edit::Shape(a, b)),
        1 => (i(), 0..0xffffffu32).prop_map(|(a, b)| Edit::Fill(a, b)),
        1 => (i(), 0..0xffffffu32).prop_map(|(a, b)| Edit::LinkColor(a, b)),
        2 => (i(), i()).prop_map(|(a, b)| Edit::Parent(a, b)),
        1 => (i(), i()).prop_map(|(a, b)| Edit::Group(a, b)),
        1 => i().prop_map(Edit::Ungroup),
        1 => i().prop_map(Edit::Move),
        1 => i().prop_map(Edit::Bend),
    ]
}

const LABELS: [&str; 7] = [
    "Plain",
    "Đăng nhập",
    "a [b] (c) {d}",
    "x --> y; z",
    "50%% & \"more\"",
    "end",
    "",
];

/// Apply one edit the way the editor does; returns the keys it touches.
fn apply(s: &mut Sheet, e: &Edit) -> Vec<String> {
    let key = |s: &Sheet, id: Id| s.node(id).map_or(String::new(), |n| n.key.clone());
    let ends = |s: &Sheet, l: usize| vec![key(s, s.links[l].from), key(s, s.links[l].to)];
    if s.nodes.is_empty() {
        return vec![];
    }
    let n = |i: &usize| i % s.nodes.len();
    let l = |i: &usize| (!s.links.is_empty()).then(|| i % s.links.len());
    match e {
        Edit::Rename(i, t) => {
            let i = n(i);
            s.nodes[i].text = LABELS[t % LABELS.len()].into();
            vec![s.nodes[i].key.clone()]
        }
        Edit::Delete(i) => {
            let id = s.nodes[n(i)].id;
            let all = s.descendants(&[id]);
            // A cut chain names the neighbours again.
            let touched = (s.links.iter())
                .filter(|l| all.contains(&l.from) || all.contains(&l.to))
                .flat_map(|l| [l.from, l.to])
                .chain(all.iter().copied())
                .map(|id| key(s, id))
                .collect();
            s.remove(&[id]);
            touched
        }
        Edit::Add(k) => {
            add(s, Kind::Process, &format!("New {k}"));
            vec![]
        }
        Edit::Connect(a, b) => {
            let (a, b) = (s.nodes[n(a)].id, s.nodes[n(b)].id);
            if a != b {
                let l = Link::new(s.next(), a, b);
                s.links.push(l);
            }
            vec![]
        }
        Edit::Disconnect(i) => l(i).map_or(vec![], |i| {
            let touched = ends(s, i);
            s.links.remove(i);
            touched
        }),
        Edit::Relabel(i, t) => l(i).map_or(vec![], |i| {
            s.links[i].text = LABELS[t % LABELS.len()].into();
            ends(s, i)
        }),
        Edit::Dash(i) => l(i).map_or(vec![], |i| {
            s.links[i].dashed ^= true;
            ends(s, i)
        }),
        Edit::Reverse(i) => l(i).map_or(vec![], |i| {
            reverse(&mut s.links[i]);
            ends(s, i)
        }),
        Edit::Shape(i, k) => {
            const KINDS: [Kind; 5] = [
                Kind::Process,
                Kind::Decision,
                Kind::Store,
                Kind::Hexagon,
                Kind::Cloud,
            ];
            let i = n(i);
            if s.nodes[i].kind != Kind::Container {
                s.nodes[i].kind = KINDS[k % KINDS.len()];
            }
            vec![s.nodes[i].key.clone()]
        }
        Edit::Fill(i, c) => {
            let i = n(i);
            s.nodes[i].fill = *c;
            vec![s.nodes[i].key.clone()]
        }
        Edit::LinkColor(i, c) => {
            if let Some(i) = l(i) {
                s.links[i].color = *c;
            }
            vec![]
        }
        Edit::Parent(i, p) => {
            let groups: Vec<Id> = (s.nodes.iter())
                .filter(|n| n.kind == Kind::Container)
                .map(|n| n.id)
                .collect();
            let node = &s.nodes[n(i)];
            let id = node.id;
            let to = (p % (groups.len() + 1)).checked_sub(1).map(|g| groups[g]);
            // An edge written in the old container leaves with the node, and one in
            // a moved container leaves when it would now claim the other end.
            let moved = s.descendants(&[id]);
            let mut touched: Vec<String> = (s.links.iter())
                .filter(|l| moved.contains(&l.from) || moved.contains(&l.to))
                .flat_map(|l| [l.from, l.to])
                .map(|id| key(s, id))
                .collect();
            touched.push(key(s, id));
            s.set_parent(id, to);
            touched
        }
        Edit::Group(a, b) => {
            let ids = [s.nodes[n(a)].id, s.nodes[n(b)].id];
            let moved = s.descendants(&ids);
            let touched: Vec<String> = (s.links.iter())
                .filter(|l| moved.contains(&l.from) || moved.contains(&l.to))
                .flat_map(|l| [l.from, l.to])
                .chain(ids)
                .map(|id| key(s, id))
                .collect();
            if ids[0] != ids[1] {
                s.group_selection(&ids, 1);
            }
            touched
        }
        Edit::Ungroup(i) => {
            let id = s.nodes[n(i)].id;
            if s.node(id).unwrap().kind != Kind::Container || s.children(id).is_empty() {
                return vec![];
            }
            // A freed node may not be claimed by another container that names it.
            let mut freed = s.children(id);
            freed.push(id);
            let touched = (s.links.iter())
                .filter(|l| freed.contains(&l.from) || freed.contains(&l.to))
                .flat_map(|l| [l.from, l.to])
                .chain(freed.iter().copied())
                .map(|id| key(s, id))
                .collect();
            s.ungroup_selection(&[id]);
            touched
        }
        Edit::Move(i) => {
            let i = n(i);
            s.nodes[i].rect = s.nodes[i].rect.translate(vec2(-333., 77.));
            vec![s.nodes[i].key.clone()]
        }
        Edit::Bend(i) => {
            if let Some(i) = l(i) {
                s.links[i].waypoints = vec![pos2(1., 2.)];
            }
            vec![]
        }
    }
}

fn label(s: &str) -> String {
    s.replace("<br>", "\n").replace('"', "'").trim().to_string()
}

fn shown_kind(s: &Sheet, n: &Node) -> Kind {
    if s.nodes.iter().any(|c| c.parent == Some(n.id)) {
        Kind::Container
    } else if n.kind == Kind::Cloud {
        Kind::Process
    } else {
        n.kind
    }
}

type Shown = (String, Kind, Option<String>, u32);

/// Nodes by a name that survives the trip, and links as a sorted list.
fn shown(s: &Sheet, name: &dyn Fn(&Node) -> String) -> (HashMap<String, Shown>, Vec<String>) {
    let names: HashMap<Id, String> = s.nodes.iter().map(|n| (n.id, name(n))).collect();
    let nodes = (s.nodes.iter())
        .map(|n| {
            let parent = n.parent.map(|p| names[&p].clone());
            (
                names[&n.id].clone(),
                (label(&n.text), shown_kind(s, n), parent, n.fill),
            )
        })
        .collect();
    let mut links: Vec<String> = (s.links.iter())
        .map(|l| {
            // Mermaid has no start-only arrow.
            let heads = (l.start_arrow && l.arrow, l.start_arrow || l.arrow);
            format!(
                "{} {} {:?} {} {heads:?} {:x}",
                names[&l.from],
                names[&l.to],
                label(&l.text.replace('|', "/")),
                l.dashed,
                l.color
            )
        })
        .collect();
    links.sort();
    (nodes, links)
}

fn has_word(line: &str, word: &str) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|w| w == word)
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
        lines in prop::collection::vec(line(2), 1..14),
        edits in prop::collection::vec(edit(), 1..5),
        crlf in any::<bool>(),
        final_newline in any::<bool>(),
        with_layout in any::<bool>(),
        styled in 0..COUNT,
    ) {
        let mut out = vec!["flowchart TD".to_string()];
        let mut groups = 0;
        write(&lines, "  ", &mut groups, &mut out);
        out.push(format!("  style n{styled} fill:#abc,rx:3"));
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
        let mut touched: HashSet<String> = HashSet::new();
        for e in &edits {
            touched.extend(apply(&mut sheet, e));
        }
        let patched = source.patch(&sheet);
        prop_assert_ne!(patched.scope, Scope::Rewritten, "{}\n----\n{}", src, patched.text);
        let text = &patched.text;

        // Line endings and the final newline.
        if !text.is_empty() {
            prop_assert_eq!(text.ends_with('\n'), final_newline, "{:?}", text);
            let bare = text.replace("\r\n", "").matches('\n').count();
            let endings_kept = if crlf { bare == 0 } else { !text.contains('\r') };
            prop_assert!(endings_kept, "line endings changed");
        }

        // Lines that name no edited shape are still there, in order. Only a
        // container that changes its parent carries its lines elsewhere, and every
        // node named in it can then belong to another container.
        let parent = |s: &Sheet, n: &Node| n.parent.and_then(|p| s.node(p)).map(|p| p.key.clone());
        let carried: HashSet<Id> = (before.nodes.iter())
            .filter(|n| n.kind == Kind::Container)
            .filter(|n| {
                (sheet.node(n.id)).is_some_and(|now| parent(&sheet, now) != parent(&before, n))
            })
            .map(|n| n.id)
            .collect();
        for stmt in mermaid::locate(&src).unwrap().1.stmts {
            let mut around = std::iter::successors(stmt.parent, |p| before.node(*p)?.parent);
            if around.any(|p| carried.contains(&p)) {
                touched.extend(stmt.mentions().map(|m| src[m.key.clone()].to_string()));
            }
        }
        let carried = !carried.is_empty();
        let mut rest = text.lines();
        for l in src.lines() {
            let code = l.split("%%").next().unwrap();
            let layout = l.contains("%% @");
            let free = l.contains("linkStyle") && !l.contains("default")
                || touched.iter().any(|k| has_word(if layout { l } else { code }, k))
                || code.trim() == "end"
                || code.trim_start().starts_with("subgraph");
            if !free {
                let kept = if carried {
                    let count = |t: &str| t.lines().filter(|r| *r == l).count();
                    count(text) >= count(&src)
                } else {
                    rest.any(|r| r == l)
                };
                prop_assert!(kept, "lost {l:?}\n{src}\n----\n{text}");
            }
        }

        // The text draws the canvas.
        if sheet.nodes.is_empty() {
            return Ok(());
        }
        let back = mermaid::decode(text).unwrap();
        let old: HashSet<&str> = before.nodes.iter().map(|n| n.key.as_str()).collect();
        let name = |n: &Node| if old.contains(n.key.as_str()) {
            n.key.clone()
        } else {
            format!("new {}", label(&n.text))
        };
        // New containers all read "Group"; compare them by count only.
        let unique = sheet.nodes.iter().filter(|n| !old.contains(n.key.as_str())).count() < 2;
        prop_assert_eq!(back.nodes.len(), sheet.nodes.len(), "{}\n----\n{}", src, text);
        prop_assert_eq!(back.links.len(), sheet.links.len(), "{}\n----\n{}", src, text);
        if unique {
            let (want, want_links) = shown(&sheet, &name);
            let (got, got_links) = shown(&back, &name);
            for (k, w) in &want {
                let g = got.get(k);
                prop_assert!(g.is_some(), "{} missing\n{}\n----\n{}", k, src, text);
                let g = g.unwrap();
                prop_assert_eq!((&g.0, g.1, &g.2), (&w.0, w.1, &w.2), "{}\n{}\n----\n{}", k, src, text);
                if old.contains(k.as_str()) && before.nodes.iter().any(|n| n.key == *k && n.fill != w.3) {
                    prop_assert_eq!(g.3, w.3, "fill of {}\n{}", k, text);
                }
            }
            prop_assert_eq!(got_links, want_links, "{}\n----\n{}", src, text);
        }
        if with_layout && back.nodes.iter().all(|n| n.parent.is_none()) {
            for n in &sheet.nodes {
                let m = back.nodes.iter().find(|m| name(m) == name(n)).unwrap();
                prop_assert!(!unique || (m.rect.min - n.rect.min).length() < 0.2, "{} moved\n{}", n.key, text);
            }
        }

        // Patching is repeatable, and undo restores the bytes.
        prop_assert_eq!(&source.patch(&sheet).text, text);
        prop_assert_eq!(source.patch(&before).text, src);
        let again = Source::new(text, &back);
        prop_assert_eq!(&again.patch(&back).text, text);
    }
}

#[test]
fn cloud_services_are_remembered_in_a_comment() {
    let src = "flowchart LR\n  A[Start] --> B[(Stock)] %% why\n";
    let place = |s: &mut Sheet, icon: &str| {
        let service = cloud::find(icon).unwrap();
        let n = service.node(s.next(), pos2(900., 900.));
        s.nodes.push(n);
    };
    // Nobody chose a position: only the service itself is new.
    let mut sheet = mermaid::decode(src).unwrap();
    let source = Source::new(src, &sheet);
    place(&mut sheet, "aws/lambda");
    place(&mut sheet, "aws/s3");
    let new: HashSet<Id> = sheet.nodes[2..].iter().map(|n| n.id).collect();
    let out = source.patch_unplaced(&sheet, &new);
    assert_eq!(out.scope, Scope::Minimal);
    assert_eq!(
        line_diff(src, &out.text),
        [
            "+  Lambda(\"Lambda\")",
            "+  Simple_Storage_Service_S3[(\"Simple Storage Service (S3)\")]",
            "+%% @icon Lambda aws/lambda",
            "+%% @icon Simple_Storage_Service_S3 aws/s3",
        ]
    );
    let back = mermaid::decode(&out.text).unwrap();
    for (a, b) in sheet.nodes[2..].iter().zip(&back.nodes[2..]) {
        assert_eq!(
            (&a.icon, a.kind, a.fill, &a.look),
            (&b.icon, b.kind, b.fill, &b.look)
        );
        assert_eq!(
            (&a.text, a.rect.size(), a.below()),
            (&b.text, b.rect.size(), b.below())
        );
    }

    // Another service, no service, another shape in the text, and gone.
    let src = &out.text;
    check(
        src,
        |s| cloud::find("aws/s3").unwrap().apply(node(s, "Lambda")),
        &[
            "-  Lambda(\"Lambda\")",
            "+  Lambda[(\"Lambda\")]",
            "-%% @icon Lambda aws/lambda",
            "+  style Lambda fill:#7aa116",
            "+%% @icon Lambda aws/s3",
        ],
    );
    let plain = src.replace("Lambda(\"Lambda\")", "Lambda{Really?}");
    let back = mermaid::decode(&plain).unwrap();
    assert!(!back.nodes[2].is_icon() && back.nodes[3].is_icon());
    check(
        src,
        |s| delete(s, "Lambda"),
        &["-  Lambda(\"Lambda\")", "-%% @icon Lambda aws/lambda"],
    );
    check(
        src,
        |s| rename(s, "Lambda", "Resize"),
        &["-  Lambda(\"Lambda\")", "+  Lambda(\"Resize\")"],
    );
    // The same in entity and class diagrams, and in a text written anew.
    for src in [ER, CLASS] {
        let mut sheet = mermaid::decode(src).unwrap();
        let source = Source::new(src, &sheet);
        place(&mut sheet, "aws/lambda");
        let out = source.patch(&sheet);
        assert_ne!(out.scope, Scope::Rewritten, "{}", out.text);
        let back = mermaid::decode(&out.text).unwrap();
        assert!(
            back.nodes.iter().any(|n| n.icon == "aws/lambda"),
            "{}",
            out.text
        );
    }
    let again = mermaid::decode(&mermaid::encode(&sheet)).unwrap();
    assert_eq!(again.nodes[2].icon, "aws/lambda");
    let actor = "flowchart LR\n  U[\"User\"]\n%% @icon U aws-shape/user\n";
    let read = mermaid::decode(actor).unwrap();
    assert!(read.nodes[0].is_icon());
    check(
        actor,
        |s| rename(s, "U", "Buyer"),
        &["-  U[\"User\"]", "+  U[\"Buyer\"]"],
    );
    let bad = mermaid::decode("flowchart LR\n  U\n%% @icon U ../../x\n").unwrap();
    assert!(!bad.nodes[0].is_icon());
}

/// Nodes by key and links by ends, as the diagram type itself would write them.
fn drawn(s: &Sheet) -> (Vec<String>, Vec<String>) {
    let key = |id: Id| s.node(id).map_or("", |n| n.key.as_str());
    let mut nodes: Vec<String> = (s.nodes.iter())
        .map(|n| format!("{} in {:?}: {:?}", n.key, n.parent.map(key), n.text))
        .collect();
    let mut links: Vec<String> = (s.links.iter())
        .map(|l| {
            let look = (l.dashed, l.start_arrow, l.arrow, l.heads, &l.end_labels);
            format!("{} {} {:?} {look:?}", key(l.from), key(l.to), l.text)
        })
        .collect();
    nodes.sort();
    links.sort();
    (nodes, links)
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn random_er_and_class_edits_draw_the_canvas(
        class in any::<bool>(),
        with_layout in any::<bool>(),
        edits in prop::collection::vec((0..7usize, any::<usize>(), any::<usize>()), 1..6),
    ) {
        let mut src = if class { CLASS } else { ER }.to_string();
        if with_layout {
            let full = mermaid::encode(&mermaid::decode(&src).unwrap());
            src = format!("{src}\n{}", &full[full.find("%% linkcraft").unwrap()..]);
        }
        let before = mermaid::decode(&src).unwrap();
        let source = Source::new(&src, &before);
        let mut s = before.clone();
        for (what, a, b) in edits {
            if s.nodes.is_empty() {
                break;
            }
            let shapes: Vec<Id> =
                s.nodes.iter().filter(|n| n.kind != Kind::Container).map(|n| n.id).collect();
            if shapes.is_empty() {
                break;
            }
            let (x, y) = (shapes[a % shapes.len()], shapes[b % shapes.len()]);
            let at = (!s.links.is_empty()).then(|| b % s.links.len());
            match (what, at) {
                (0, _) => {
                    let extra = if class { "\n+more()" } else { "\nmore: int" };
                    s.nodes.iter_mut().find(|n| n.id == x).unwrap().text += extra;
                }
                (1, _) => s.remove(&[x]),
                (2, _) if x != y => {
                    let l = Link::new(s.next(), x, y);
                    s.links.push(l);
                }
                (3, Some(i)) => drop(s.links.remove(i)),
                (4, Some(i)) => s.links[i].text = ["", "Đọc", "a : b"][a % 3].into(),
                (5, Some(i)) => {
                    let l = &mut s.links[i];
                    std::mem::swap(&mut l.from, &mut l.to);
                }
                (6, _) if class => {
                    let zoo = s.nodes.iter().find(|n| n.kind == Kind::Container).map(|n| n.id);
                    s.set_parent(x, zoo.filter(|_| b % 2 == 0));
                }
                _ => {}
            }
        }
        let text = source.patch(&s).text;
        if s.nodes.iter().any(|n| n.kind != Kind::Container) {
            let flavor = if class { mermaid::Flavor::Class } else { mermaid::Flavor::Er };
            let want = mermaid::decode(&mermaid::encode_as(&s, flavor)).unwrap();
            prop_assert_eq!(drawn(&mermaid::decode(&text).unwrap()), drawn(&want), "{}", text);
        }
        for l in src.lines().filter(|l| l.contains("%% people") || l.contains("direction")) {
            prop_assert!(text.lines().any(|t| t == l), "lost {l:?}\n{text}");
        }
        prop_assert_eq!(source.patch(&before).text, src);
    }
}

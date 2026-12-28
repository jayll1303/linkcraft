//! Mermaid statements that run over several lines or hold what looks like other
//! syntax: they are read as Mermaid reads them, and edits leave them alone.

use linkcraft::{
    mermaid::{self, decode, Flavor, Scope, Source},
    model::{Kind, Sheet},
};
use std::time::{Duration, Instant};

fn text_of<'a>(s: &'a Sheet, key: &str) -> &'a str {
    let node = s.nodes.iter().find(|n| n.key == key);
    &node
        .unwrap_or_else(|| panic!("no {key} in {:?}", keys(s)))
        .text
}

fn keys(s: &Sheet) -> Vec<&str> {
    s.nodes.iter().map(|n| n.key.as_str()).collect()
}

/// The text after `edit` on the canvas; it must be a small change.
fn patch(src: &str, edit: impl FnOnce(&mut Sheet)) -> String {
    let mut sheet = decode(src).unwrap();
    let source = Source::new(src, &sheet);
    assert_eq!(source.patch(&sheet).text, src);
    edit(&mut sheet);
    let new = source.patch(&sheet);
    assert_eq!(new.scope, Scope::Minimal, "{:?}\n{}", new.lost, new.text);
    new.text
}

fn rename(s: &mut Sheet, key: &str, text: &str) {
    s.nodes.iter_mut().find(|n| n.key == key).unwrap().text = text.into();
}

fn remove(s: &mut Sheet, key: &str) {
    let id = s.nodes.iter().find(|n| n.key == key).unwrap().id;
    s.remove(&[id]);
}

#[test]
fn edge_ids_survive_renaming_and_are_not_nodes() {
    let src = "flowchart LR\n  A[One] e1@--> B e2@==>|x| C\n  e1@{ animate: true }\n  e2@{ curve: linear }\n";
    let sheet = decode(src).unwrap();
    assert_eq!(keys(&sheet), ["A", "B", "C"]);
    for (key, old, new) in [
        ("A", "A[One]", "A[New name]"),
        ("B", " B e2", " B(\"New name\") e2"),
        ("C", " C\n", " C(\"New name\")\n"),
    ] {
        let out = patch(src, |s| rename(s, key, "New name"));
        assert_eq!(out, src.replacen(old, new, 1));
    }
    let tight = src.replace("{ ", "{").replace(" }", "}").replace(": ", ":");
    assert_eq!(keys(&decode(&tight).unwrap()), ["A", "B", "C"]);
    // The attributes of an edge go with it.
    let out = patch(src, |s| remove(s, "C"));
    assert_eq!(
        out,
        "flowchart LR\n  A[One] e1@--> B\n  e1@{ animate: true }\n"
    );
}

#[test]
fn double_percent_inside_a_label_is_text() {
    let src = "flowchart LR\n  A[50%% off] -->|10%%| B(\"%% all\") %% why\n  B -- 5%% --> C\n";
    let s = decode(src).unwrap();
    assert_eq!(text_of(&s, "A"), "50%% off");
    assert_eq!(text_of(&s, "B"), "%% all");
    let links: Vec<&str> = s.links.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(links, ["10%%", "5%%"]);
    let out = patch(src, |s| rename(s, "B", "none"));
    assert_eq!(out, src.replace("%% all", "none"));

    let s = decode("sequenceDiagram\n  A->>B: 50%% off\n  B->>A: ok %% why\n").unwrap();
    let links: Vec<&str> = s.links.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(links, ["50%% off", "ok"]);
    let s = decode("classDiagram\n  A --> B : 50%% off\n  class C[\"%% c\"]\n").unwrap();
    assert_eq!(s.links[0].text, "50%% off");
    assert_eq!(text_of(&s, "C"), "%% c");
    let s = decode("erDiagram\n  A ||--|| B : \"50 %% off\"\n").unwrap();
    assert_eq!(s.links[0].text, "50 %% off");
}

#[test]
fn quoted_labels_can_run_over_several_lines() {
    for eol in ["\n", "\r\n"] {
        let src = "flowchart LR\n  A[\"one\n    two\"] -->|\"yes\n  no\"| B %% why\n  B --> C\n"
            .replace('\n', eol);
        let s = decode(&src).unwrap();
        assert_eq!(keys(&s), ["A", "B", "C"]);
        assert_eq!(text_of(&s, "A"), "one\ntwo");
        assert_eq!(s.links[0].text, "yes\nno");
        assert_eq!(s.links.len(), 2);

        let out = patch(&src, |s| rename(s, "B", "Bee"));
        assert_eq!(out, src.replacen("| B %%", "| B(\"Bee\") %%", 1));
        let out = patch(&src, |s| rename(s, "A", "three\nfour"));
        let old = "one\n    two".replace('\n', eol);
        assert_eq!(out, src.replace(&old, "three<br>four"));
        let out = patch(&src, |s| remove(s, "A"));
        assert_eq!(
            out,
            "flowchart LR\n  %% why\n  B --> C\n".replace('\n', eol)
        );
    }
    let s = decode("erDiagram\n  A ||--|| B : \"one\n  two\"\n  A[\"x\n  y\"]\n").unwrap();
    assert_eq!(s.links[0].text, "one\ntwo");
    assert_eq!(text_of(&s, "A"), "x\ny");
    let s = decode("classDiagram\n  class A[\"x\n  y\"]\n  note \"a\n  b\"\n  A --> B\n").unwrap();
    assert_eq!(keys(&s), ["A", "B"]);
}

#[test]
fn a_directive_over_several_lines_leaves_the_type_alone() {
    let init = "%%{init: {\n  'theme': 'base',\n  'themeVariables': { 'x': '#fff' }\n}}%%\n";
    for (body, flavor) in [
        ("sequenceDiagram\n  A->>B: hi\n", Flavor::Sequence),
        ("classDiagram\n  A --> B\n", Flavor::Class),
        ("erDiagram\n  A ||--|| B : has\n", Flavor::Er),
        ("flowchart LR\n  A --> B\n", Flavor::Flowchart),
    ] {
        let src = format!("{init}{body}");
        let sheet = decode(&src).unwrap();
        assert_eq!(sheet.nodes.len(), 2, "{src}");
        let source = Source::new(&src, &sheet);
        assert_eq!(source.flavor(), flavor);
        let mut edited = sheet.clone();
        edited.links[0].text = "new".into();
        let new = source.patch(&edited);
        assert_eq!(new.scope, Scope::Minimal);
        assert!(new.text.starts_with(init), "{}", new.text);
    }
    // Errors still point at the line in the file.
    let err = decode(&format!("{init}sequenceDiagram\n  what\n")).unwrap_err();
    assert!(err.starts_with("Line 6:"), "{err}");
}

#[test]
fn accessibility_descriptions_are_not_drawn() {
    for (header, body) in [
        ("flowchart LR", "A --> B"),
        ("classDiagram", "A --> B"),
        ("erDiagram", "A ||--|| B : x"),
    ] {
        for block in [
            "accDescr { Some words }",
            "accDescr {\n    A --> X\n    more words\n  }",
            "accDescr: words",
            "accTitle: words",
        ] {
            let src = format!("{header}\n  {block}\n  {body}\n");
            let s = decode(&src).unwrap();
            assert_eq!(keys(&s), ["A", "B"], "{src}");
            let out = patch(&src, |s| remove(s, "B"));
            assert!(out.contains(block), "{out}");
        }
    }
}

const CLASSES: &str = "classDiagram
  class Duck { +swim() }
  class `Wild Duck!` { <<bird>> } %% why
  `Wild Duck!` --|> Duck : is a
  `Wild Duck!` : +int age
  class `a b`[\"Title\"]
  note for `Wild Duck!` \"flies\"
  class Open { +int x
    +run() }
";

#[test]
fn one_line_class_bodies_and_backtick_names_are_shown() {
    let s = decode(CLASSES).unwrap();
    assert_eq!(keys(&s), ["Duck", "Wild_Duck", "a_b", "Open"]);
    assert_eq!(text_of(&s, "Duck"), "Duck\n+swim()");
    assert_eq!(text_of(&s, "Wild_Duck"), "<<bird>>\nWild Duck!\n+int age");
    assert_eq!(text_of(&s, "a_b"), "Title");
    assert_eq!(text_of(&s, "Open"), "Open\n+int x\n+run()");
    assert_eq!((s.links.len(), &s.links[0].text[..]), (1, "is a"));
    // A new text says the same.
    let back = decode(&mermaid::encode(&s)).unwrap();
    for key in keys(&s) {
        assert_eq!(text_of(&back, key), text_of(&s, key));
    }
}

#[test]
fn one_line_class_bodies_and_backtick_names_can_be_edited() {
    let out = patch(CLASSES, |s| rename(s, "Duck", "Duck\n+dive()"));
    assert_eq!(out, CLASSES.replace("+swim()", "+dive()"));
    let out = patch(CLASSES, |s| rename(s, "Duck", "Duck\n+swim()\n+dive()"));
    let body = "class Duck {\n    +swim()\n    +dive()\n  }";
    assert_eq!(out, CLASSES.replace("class Duck { +swim() }", body));
    let out = patch(CLASSES, |s| remove(s, "Duck"));
    assert!(!out.replace("Wild Duck!", "").contains("Duck"), "{out}");
    assert!(out.contains("`Wild Duck!` : +int age"), "{out}");
    let out = patch(CLASSES, |s| remove(s, "Wild_Duck"));
    assert!(!out.contains("Wild"), "{out}");
    // A new connector uses the name as the text writes it.
    let out = patch(CLASSES, |s| {
        let id = |key: &str| s.nodes.iter().find(|n| n.key == key).unwrap().id;
        let link = linkcraft::model::Link::new(s.next(), id("a_b"), id("Wild_Duck"));
        s.links.push(link);
    });
    assert!(out.contains("`a b` --> `Wild Duck!`"), "{out}");
    let out = patch(CLASSES, |s| {
        rename(s, "Wild_Duck", "<<bird>>\nMallard\n+int age")
    });
    assert!(out.contains("class `Wild Duck!`[\"Mallard\"]"), "{out}");
}

#[test]
fn deleting_every_shape_leaves_a_text_that_opens() {
    for (src, header) in [
        ("flowchart LR\n  A --> B\n  classDef x fill:#fff\n", None),
        ("A --> B\n", Some("flowchart TD\n")),
        (
            "---\ntitle: T\n---\nA --> B\n",
            Some("---\ntitle: T\n---\nflowchart TD\n"),
        ),
        ("classDiagram\n  A --> B\n", None),
        ("A --> B\n%% @type class\n", None),
        ("erDiagram\n  A ||--|| B : x\n", None),
        ("sequenceDiagram\n  A->>+B: hi\n  Note over A: x\n", None),
        (
            "flowchart LR\n  subgraph S\n    A[\"x\n  y\"]\n  end\n",
            None,
        ),
    ] {
        let mut sheet = decode(src).unwrap();
        let source = Source::new(src, &sheet);
        let ids: Vec<_> = sheet.nodes.iter().map(|n| n.id).collect();
        sheet.remove(&ids);
        let text = source.patch(&sheet).text;
        if let Some(header) = header {
            assert_eq!(text, header);
        }
        let empty = mermaid::decode_file(&text, None).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert!(empty.nodes.is_empty(), "{text}");
        assert_eq!(Source::new(&text, &empty).flavor(), source.flavor());
    }
    // A file of something else is still refused.
    for src in ["", "what is this\n", "%% only a comment"] {
        assert!(mermaid::decode_file(src, None).is_err(), "{src:?}");
    }
}

/// Far more than it takes, far less than a search that starts over each time.
const PATIENCE: Duration = Duration::from_secs(10);

#[test]
fn a_thousand_nested_subgraphs_are_handled_in_reasonable_time() {
    let run = || {
        let n = 1000;
        let open: String = (0..n).map(|i| format!("subgraph S{i}\n")).collect();
        let src = format!("flowchart TD\n{open}A --> B\n{}", "end\n".repeat(n));
        let start = Instant::now();
        let mut sheet = decode(&src).unwrap();
        assert_eq!(sheet.nodes.len(), n + 2);
        let containers = sheet.nodes.iter().filter(|n| n.kind == Kind::Container);
        assert_eq!(containers.count(), n);
        assert!(linkcraft::layout::validate_sheet(&sheet)
            .overlapping_pairs
            .is_empty());
        let source = Source::new(&src, &sheet);
        rename(&mut sheet, "A", "New");
        assert!(source.patch(&sheet).text.contains("A(\"New\") --> B"));
        assert!(decode(&mermaid::encode(&sheet)).is_ok());
        assert!(start.elapsed() < PATIENCE, "{:?}", start.elapsed());
    };
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    thread.spawn(run).unwrap().join().unwrap();
}

#[test]
fn a_label_of_one_megabyte_is_handled_in_reasonable_time() {
    let words = "lorem -- 5%% == x.. ".repeat(50_000);
    let start = Instant::now();
    for src in [
        format!("flowchart TD\n  A[\"{words}\"] --> B\n"),
        format!("flowchart TD\n  A[{words}] --> B\n"),
        format!("flowchart TD\n  A -->|{words}| B\n"),
        format!("flowchart TD\n  A --> B\n  C {words}\n"),
        format!(
            "flowchart TD\n  A[\"{}\"] --> B\n",
            words.replace("lorem", "\n")
        ),
        format!("sequenceDiagram\n  A->>B: {words}\n"),
        format!("classDiagram\n  A --> B : {words}\n"),
        format!("erDiagram\n  A ||--|| B : \"{words}\"\n"),
    ] {
        let mut sheet = decode(&src).unwrap();
        let source = Source::new(&src, &sheet);
        rename(&mut sheet, "B", "New");
        assert!(source.patch(&sheet).text.contains("New"));
    }
    assert!(start.elapsed() < PATIENCE, "{:?}", start.elapsed());
}

#[test]
fn many_unclosed_blocks_and_labels_are_read_quickly() {
    let start = std::time::Instant::now();
    for text in [
        "%%{\n".repeat(100_000),
        format!("flowchart LR\nA --> B\n{}", "accDescr {\n".repeat(40_000)),
        format!("flowchart LR\nA{}", " -- 50%% --> B".repeat(20_000)),
        format!("flowchart LR\nA{}", " -->|50%%| B".repeat(20_000)),
    ] {
        let _ = mermaid::decode(&text);
    }
    assert!(start.elapsed().as_secs() < 15, "{:?}", start.elapsed());
}

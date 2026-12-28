//! PlantUML files read as `docs/plantuml-import.md` says.

use linkcraft::{
    drawio, export,
    layout::validate_sheet,
    mcp, mermaid,
    model::{Head, Kind, Link, Node, Sheet},
    plantuml, sequence,
};

const CHECKOUT: &str = include_str!("plantuml-files/checkout.puml");
const ZOO: &str = include_str!("plantuml-files/zoo.plantuml");
const DEPLOYMENT: &str = include_str!("plantuml-files/deployment.pu");

fn read(source: &str) -> Sheet {
    let read = plantuml::decode(source);
    read.unwrap_or_else(|e| panic!("{source}: {e}")).sheet
}
fn notes(source: &str) -> String {
    let read = plantuml::decode(source);
    let notes = read.unwrap_or_else(|e| panic!("{source}: {e}")).notes;
    notes.join("\n")
}
fn error(source: &str) -> String {
    let read = plantuml::decode(source);
    read.err().unwrap_or_else(|| panic!("{source} is read"))
}
fn node<'a>(s: &'a Sheet, key: &str) -> &'a Node {
    let found = s.nodes.iter().find(|n| n.key == key);
    found.unwrap_or_else(|| panic!("no {key}"))
}
fn links(s: &Sheet) -> Vec<String> {
    let key = |id| s.node(id).unwrap().key.clone();
    s.links
        .iter()
        .map(|l| format!("{} > {}: {}", key(l.from), key(l.to), l.text))
        .collect()
}
fn link<'a>(s: &'a Sheet, text: &str) -> &'a Link {
    let found = s.links.iter().find(|l| l.text == text);
    found.unwrap_or_else(|| panic!("no {text}"))
}
/// The statements of a sequence diagram, as Mermaid writes them.
fn steps(source: &str) -> Vec<String> {
    let sheet = read(source);
    assert!(sequence::is_sequence(&sheet), "{source}");
    let text = mermaid::encode(&sheet);
    let lines = text.lines().skip(1).map(str::trim);
    lines
        .filter(|l| !l.is_empty() && !l.starts_with("%%"))
        .map(str::to_string)
        .collect()
}

#[test]
fn a_sequence_file_keeps_its_order_blocks_and_notes() {
    assert_eq!(
        steps(CHECKOUT),
        [
            "actor C as Customer",
            "participant Web as Web shop",
            "participant DB as Orders<br>DB",
            "participant Pay",
            "C->>Web: Check out",
            "activate Web",
            "Note right of Web: The cart is<br>not empty",
            "Web->>Pay: Charge card",
            "activate Pay",
            "alt Card is valid",
            "Pay->>Pay: Verify",
            "Pay-->>Web: OK",
            "deactivate Pay",
            "else Card is refused",
            "Pay--xWeb: Error",
            "end",
            "Note over C,Pay: After payment",
            "Web-)DB: Save order",
            "activate DB",
            "DB--)Web: id",
            "deactivate DB",
            "Note over C,Pay: 5 minutes later",
            "opt Mail [optional]",
            "loop 3 times",
            "Web->>C: Mail",
            "end",
            "end",
            "Note over Web,DB: Saved for<br>ten years",
            "Note over C,Web: ref<br>Delivery",
            "Web-->>C: Thanks",
            "deactivate Web",
        ]
    );
    let s = read(CHECKOUT);
    assert_eq!(s.name, "Checkout");
    assert_eq!(node(&s, "C").fill, 0xadd8e6);
    assert_eq!(link(&s, "Charge card").color, 0xff0000);
    assert_eq!(
        plantuml::decode(CHECKOUT).unwrap().notes,
        [
            "Line 3: `!theme` is left out.",
            "Line 4: `skinparam` is left out.",
            "Line 7: `autonumber` is left out.",
            "Line 11: a stereotype is left out.",
            "Line 12: `box` is left out.",
            "Line 32: half of an arrow head is drawn as a whole one.",
        ]
    );
}

#[test]
fn every_message_arrow_says_who_sends_and_how() {
    for (arrow, want) in [
        ("->", "A->>B: x"),
        ("-->", "A-->>B: x"),
        ("->>", "A-)B: x"),
        ("-->>", "A--)B: x"),
        ("<-", "B->>A: x"),
        ("<--", "B-->>A: x"),
        ("<<-", "B-)A: x"),
        ("<->", "A<<->>B: x"),
        ("<-->", "A<<-->>B: x"),
        ("->x", "A-xB: x"),
        ("-x", "A-xB: x"),
        ("x<-", "B-xA: x"),
        ("-[#red]>", "A->>B: x"),
        ("-[#red,dashed]>", "A-->>B: x"),
        ("-[#blue]->", "A-->>B: x"),
        ("->o", "A->>B: x"),
        ("-\\", "A->>B: x"),
        ("//--", "B--)A: x"),
    ] {
        let source = format!("participant A\nparticipant B\nA {arrow} B : x");
        assert_eq!(steps(&source)[2], want, "{arrow}");
    }
    // Without spaces, and with names that start like a mark.
    let s = steps("A->order:x\norder->x:y");
    assert_eq!(s[3..], ["A->>order: x", "order->>x: y"]);
    let s = read("\"Long name\" as L -> B\nB -> C as \"See\\nme\"");
    assert_eq!(node(&s, "L").text, "Long name");
    assert_eq!(node(&s, "C").text, "See\nme");
}

#[test]
fn life_lines_are_active_as_the_arrows_say() {
    let s = steps("A -> B ++\nB -> C ++\nC --> B --++ : one\nreturn two\nreturn three");
    let want = [
        "A->>B:",
        "activate B",
        "B->>C:",
        "activate C",
        "C-->>B: one",
        "activate B",
        "deactivate C",
    ];
    for step in want {
        assert!(s.iter().any(|l| l == step), "{step}: {s:?}");
    }
    let s = steps("autoactivate on\nA -> B : x\nB --> A : y");
    assert_eq!(
        s[2..],
        ["A->>B: x", "activate B", "B-->>A: y", "deactivate B"]
    );
    let s = steps("A -> B\nactivate B\nB -> A\ndestroy B\nA -> B : again");
    assert!(s.contains(&"deactivate B".to_string()));
    // What is still active at the end ends there.
    let s = steps("A -> B ++");
    assert_eq!(s.last().unwrap(), "deactivate B");
    let s = steps("A -> B : ask\nreturn answer");
    assert_eq!(s.last().unwrap(), "B-->>A: answer");
}

#[test]
fn a_class_file_keeps_members_packages_and_relations() {
    let s = read(ZOO);
    assert_eq!(
        node(&s, "living.Animal").text,
        "<<abstract>>\nAnimal<T>\n+name : String\n-count : int\n#eat(food : Food) : bool"
    );
    assert_eq!(
        node(&s, "living.Pet").text,
        "<<interface>>\n<<public>>\nPet"
    );
    assert_eq!(node(&s, "Size").text, "<<enumeration>>\nSize\nSMALL\nLARGE");
    assert_eq!(node(&s, "Pond").text, "Pond in the park\n+depth : int");
    assert_eq!(node(&s, "Pond").stroke, 0x008000);
    let item = node(&s, "shop.stock.Item");
    let stock = node(&s, "shop.stock");
    assert_eq!((item.parent, stock.kind), (Some(stock.id), Kind::Container));
    assert_eq!(
        links(&s),
        [
            "living.Animal > living.Duck: ",
            "living.Pet > living.Duck: ",
            "Pond > living.Duck: has",
            "living.Duck > Size: ",
            "shop.stock.Item > Size: ",
            "Pond > lake: ",
            "living.Animal > shop.stock.Item: ",
            "note 11 > Pond: ",
            "N1 > Size: ",
        ]
    );
    let heads: Vec<_> = s.links.iter().map(|l| (l.heads, l.dashed)).collect();
    use Head::{Auto, Diamond, FilledDiamond, One, Triangle, ZeroOrMany};
    assert_eq!(
        heads[..7],
        [
            ([Triangle, Auto], false),
            ([Triangle, Auto], true),
            ([FilledDiamond, Auto], false),
            ([Auto, Auto], true),
            ([Auto, Auto], false),
            ([Diamond, Auto], true),
            ([ZeroOrMany, One], false),
        ]
    );
    assert!(s.links[3].arrow && !s.links[2].arrow && !s.links[8].arrow);
    assert_eq!(s.links[2].end_labels, ["1", "0..*"]);
    assert_eq!(s.links[5].color, 0x0000ff);
}

#[test]
fn class_names_follow_the_packages() {
    let s = read("package a {\nclass X\n}\npackage b {\nclass X\nX -- Y\n}\na.X -- b.X");
    assert_eq!(links(&s), ["b.X > b.Y: ", "a.X > b.X: "]);
    // A name used once is found in its package.
    let s = read("package a {\nclass X\n}\nX -- Z");
    assert_eq!(links(&s), ["a.X > Z: "]);
    let s = read("set separator none\nclass a.b");
    assert_eq!((s.nodes.len(), s.nodes[0].text.as_str()), (1, "a.b"));
    let s = read("set separator ::\nclass a::b");
    assert_eq!(node(&s, "a.b").text, "b");
}

#[test]
fn a_deployment_file_keeps_its_shapes_containers_and_connections() {
    let s = read(DEPLOYMENT);
    let kinds: Vec<_> = (s.nodes.iter())
        .map(|n| (n.text.as_str(), n.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Main user", Kind::Actor),
            ("Read news", Kind::Ellipse),
            ("Internet", Kind::Cloud),
            ("Web server", Kind::Container),
            ("Front end", Kind::Process),
            ("Public\nAPI", Kind::Process),
            ("", Kind::Container),
            ("HTTP", Kind::Ellipse),
            ("News", Kind::Container),
            ("articles", Kind::Process),
            ("a.txt", Kind::Document),
            ("jobs", Kind::Store),
            ("worker", Kind::Hexagon),
            ("Print\nthe page", Kind::Ellipse),
            ("Runs on Friday", Kind::Note),
        ]
    );
    assert_eq!(node(&s, "front").parent, Some(node(&s, "web").id));
    assert_eq!(node(&s, "front").fill, 0xffc0cb);
    // The one that is hidden is not among them.
    assert_eq!(s.links.len(), 10);
    assert_eq!(links(&s)[2], "Internet > front: \"GET /\"");
    assert!(link(&s, "reads").dashed);
}

#[test]
fn every_shape_of_the_documentation_is_read() {
    // A checkout on Windows has other line ends.
    let doc = include_str!("../docs/plantuml-import.md").replace("\r\n", "\n");
    let section = |title: &str| {
        let text = doc.split(&format!("## Drawn in {title}\n")).nth(1).unwrap();
        let text = text.split("\n## ").next().unwrap();
        let words: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("| `"))
            .flat_map(|l| l.split('|').nth(1).unwrap().split(','))
            .filter_map(|w| w.trim().strip_prefix('`')?.strip_suffix('`'))
            .filter(|w| w.chars().all(|c| c.is_ascii_lowercase() || c == ' '))
            .collect();
        words
    };
    let shapes = section("component, deployment and use case diagrams");
    assert_eq!(shapes.len(), 31);
    for word in shapes {
        let s = read(&format!(
            "node other\n{word} \"Some label\" as x\n[y] --> x"
        ));
        assert_eq!(node(&s, "x").text, "Some label", "{word}");
        let s = read(&format!("node other\n{word} x {{\n[y]\n}}"));
        assert_eq!(node(&s, "x").kind, Kind::Container, "{word}");
    }
    let classes = section("class and object diagrams");
    let is_box = |w: &&&str| {
        ![
            "extends",
            "implements",
            "package",
            "namespace",
            "set separator none",
        ]
        .contains(*w)
    };
    let classes: Vec<_> = classes.iter().filter(is_box).collect();
    assert_eq!(classes.len(), 15);
    for word in classes {
        let s = read(&format!("class other\n{word} x {{\none\n}}"));
        assert_eq!(node(&s, "x").kind, Kind::Class, "{word}");
        assert!(node(&s, "x").text.ends_with("x\none"), "{word}");
    }
}

#[test]
fn a_class_can_have_the_name_of_a_command() {
    for word in [
        "Title", "Header", "Show", "Scale", "Legend", "Hide", "Caption",
    ] {
        let s = read(&format!("class A\n{word} --> A : uses\n{word} : +text"));
        assert_eq!(links(&s), [format!("{word} > A: uses")]);
        assert_eq!(node(&s, word).text, format!("{word}\n+text"));
        assert_eq!(s.name, "PlantUML Diagram");
        let s = read(&format!(
            "class A\nA \"1\" --> \"2\" {word}\n{word} \"3\" -- A"
        ));
        assert_eq!(s.links.len(), 2, "{word}");
        assert_eq!(s.links[1].end_labels[0], "3");
    }
    // These stay commands.
    for title in [
        "title My classes",
        "title A --> the rest of it",
        "title -- Shop --",
    ] {
        let s = read(&format!("class A\n{title}"));
        assert_eq!((s.nodes.len(), s.links.len()), (1, 0), "{title}");
        assert_eq!(s.name, title[6..]);
    }
    let s = read("class A\nlegend\nTitle --> A\nend legend\nscale 1.5\nhide A");
    assert_eq!((s.nodes.len(), s.links.len()), (1, 0));
    // In the other diagrams the command comes first.
    assert_eq!(read("Title -> B\nA -> B").name, "-> B");
}

#[test]
fn components_can_follow_people_and_queues() {
    for (source, want) in [
        ("actor User\nUser --> [Web]", "User > Web: "),
        ("database DB\nDB <-- [Web]", "DB > Web: "),
        ("queue Q\nQ -> [Worker] : job", "Q > Worker: job"),
        ("actor User\n[Web] --> User", "Web > User: "),
        ("actor User\nUser --> [Web] #red", "User > Web: "),
        ("actor User\nUser <-[Web]", "User > Web: "),
    ] {
        assert_eq!(links(&read(source)), [want], "{source}");
    }
    let edge = "a message from or to the edge of the page is not supported";
    for line in [
        "A ->]",
        "A ->] : x",
        "A -->]++ : x",
        "A ->] ++ #red",
        "A ->?",
        "A <-[ : x",
        "[-> A",
        "[-> A : x",
        "[<- A ++",
        "?-> A : x",
    ] {
        let e = error(&format!("participant A\n{line}"));
        assert_eq!(e, format!("Line 2: {edge}."), "{line}");
    }
}

#[test]
fn both_labels_of_an_end_are_kept() {
    let s = read("HashMap [id: Long] \"1\" --> \"0..*\" Customer\nA [k] -- [l] B");
    assert_eq!(s.links[0].end_labels, ["[id: Long] 1", "0..*"]);
    assert_eq!(s.links[1].end_labels, ["[k]", "[l]"]);
}

#[test]
fn the_type_of_diagram_follows_from_the_lines() {
    let kinds = |source: &str| -> Vec<Kind> { read(source).nodes.iter().map(|n| n.kind).collect() };
    assert_eq!(kinds("A -> B"), [Kind::Lifeline; 2]);
    assert_eq!(kinds("A -- B"), [Kind::Class; 2]);
    assert_eq!(kinds("[A] -> B"), [Kind::Process; 2]);
    assert_eq!(kinds("actor A\nA --> (B)"), [Kind::Actor, Kind::Ellipse]);
    assert_eq!(kinds("actor :A:"), [Kind::Actor]);
    assert_eq!(
        kinds("allowmixing\nclass A\nactor B"),
        [Kind::Class, Kind::Actor]
    );
    // Text around the diagram is not part of it.
    assert_eq!(
        kinds("# Title\n@startuml x\nclass A\n@enduml\nmore"),
        [Kind::Class]
    );
}

#[test]
fn files_are_laid_out_without_overlaps() {
    for source in [ZOO, DEPLOYMENT] {
        let s = read(source);
        assert!(validate_sheet(&s).overlapping_pairs.is_empty(), "{source}");
        for n in &s.nodes {
            let Some(parent) = n.parent.and_then(|p| s.node(p)) else {
                continue;
            };
            assert!(parent.rect.contains_rect(n.rect), "{}", n.key);
        }
    }
    let wide = read("left to right direction\n[a] --> [b]\n[b] --> [c]");
    let tall = read("[a] --> [b]\n[b] --> [c]");
    assert!(wide.bounds().width() > wide.bounds().height());
    assert!(tall.bounds().height() > tall.bounds().width());
}

#[test]
fn what_is_left_out_is_told() {
    for (source, want) in [
        (
            "<style>\na { b }\n</style>\nA -> B",
            "Line 1: `<style>` is left out.",
        ),
        (
            "legend right\nx\nend legend\nA -> B",
            "`legend` is left out.",
        ),
        ("center header x\nA -> B", "`header` is left out."),
        ("hide footbox\nA -> B", "`hide` is left out."),
        ("class A #nope", "the colour `nope` is not known."),
        (
            "class A #red/blue",
            "the second colour of a gradient is left out.",
        ),
        (
            "class A [[http://x.y]] $t",
            "a link is left out.\nLine 1: a tag is left out.",
        ),
        ("[A] -left-> [B]", "the direction in an arrow is left out."),
        (
            "class A\nA -[hidden]- B",
            "a hidden connection is left out.",
        ),
        (
            "class A {\none\n--\ntwo\n}",
            "Line 3: a line between members is left out.",
        ),
        (
            "class Order\nOrder::customerId --> Customer::id",
            "Line 2: the member at the end of a connection is left out.",
        ),
        ("A +-- B", "the mark at the end of a line is left out."),
        (
            "[A] --> [A]",
            "a connection from a shape to itself is left out.",
        ),
        (
            "A -- B\nnote on link\nx\nend note",
            "a note on a connection is left out.",
        ),
        ("A -> B\n...", "a delay (`...`) is left out."),
        ("A -> B\n||45||", "a space (`|||`) is left out."),
        ("A -> B\nnewpage", "`newpage` is left out."),
        ("A -> B\n& B -> C", "`&` is left out"),
        ("A ->o B", "the circle at an arrow is left out."),
        ("A ->(10) B", "the slope of an arrow is left out."),
        (
            "A -> B\ndeactivate B",
            "an end without an `activate` is left out.",
        ),
        ("create participant B\nA -> B", "`create` is left out"),
        (
            "A -> B ++\nB -> A !!",
            "the cross where a life line ends is left out.",
        ),
    ] {
        let told = notes(source);
        assert!(told.contains(want), "{source}: {told}");
    }
    assert_eq!(notes("A -> B : hi"), "");
}

#[test]
fn what_would_change_the_diagram_is_refused() {
    for (source, want) in [
        (
            "@startmindmap\n* a\n@endmindmap",
            "Line 1: `@startmindmap` diagrams are not supported.",
        ),
        (
            "@startuml\nA -> B\n@enduml\n@startuml\n",
            "Line 4: a file with more than one diagram",
        ),
        (
            "A -> B\n!include x.puml",
            "Line 2: the preprocessor (`!include x.puml`) is not supported.",
        ),
        ("!$x = 1\nA -> B", "Line 1: the preprocessor"),
        (
            "start\n:Work;\nstop",
            "Line 1: activity diagrams are not supported",
        ),
        ("A -> B\n:Work;", "Line 2: activity diagrams"),
        ("[*] --> Idle", "Line 1: state diagrams are not supported"),
        ("state A", "Line 1: state diagrams"),
        ("robust \"x\" as y", "Line 1: timing diagrams"),
        ("class A\nremove A", "Line 2: `remove` is not supported."),
        (
            "map M {\na => b\n}",
            "Line 1: a `map` box is not supported.",
        ),
        (
            "class A\n(A, B) .. C",
            "Line 2: an association class `(A, B)`",
        ),
        (
            "class A\nC .. (A, B)",
            "Line 2: an association class `(A, B)`",
        ),
        ("[A] -(0- [B]", "Line 1: an interface on a connection"),
        ("class A\nA --() B", "Line 2: an interface on a connection"),
        (
            "[-> A : x",
            "Line 1: a message from or to the edge of the page",
        ),
        (
            "A ->] : x",
            "Line 1: a message from or to the edge of the page",
        ),
        ("A -> B & C", "Line 1: a message to several participants"),
        (
            "A -> B\nopt x\nelse y\nend",
            "Line 3: `else` in `opt` is not supported.",
        ),
        ("A -> B\nelse", "Line 2: `else` is used outside of a block."),
        ("A -> B\nend", "Line 2: `end` is used outside of a block."),
        ("A -> B\nloop\nA -> B", "Line 2: this `loop` has no `end`."),
        (
            "A -> B\nnote left\nx",
            "Line 2: the end (`endnote`) is missing.",
        ),
        (
            "return x\nA -> B",
            "Line 1: there is no message to `return` from.",
        ),
        ("node A {\n[B]", "Line 1: this `{` has no `}`."),
        ("class A {\nx", "Line 1: the end (`}`) is missing."),
        ("[A]\nnewpage", "Line 2: `newpage` is not supported here."),
        ("/' open\nA -> B", "Line 2: a comment `/'` has no `'/`."),
        (
            "class A\nwhat is this",
            "Line 2: LinkCraft does not know `what is this`.",
        ),
        ("node A\n}", "Line 2: LinkCraft does not know `}`."),
        ("@startuml\n' nothing\n@enduml", "No PlantUML shapes found."),
        ("", "No PlantUML shapes found."),
    ] {
        let e = error(source);
        assert!(e.starts_with(want), "{source}: {e}");
    }
}

#[test]
fn large_and_deep_files_are_refused_quickly() {
    let start = std::time::Instant::now();
    let chain = |arrow: &str, n: usize| {
        (0..n)
            .map(|i| format!("n{i} {arrow} n{}\n", i + 1))
            .collect::<String>()
    };
    for arrow in ["->", "--"] {
        assert!(plantuml::decode(&chain(arrow, 1_400)).is_ok(), "{arrow}");
        assert!(error(&chain(arrow, 100_000)).contains("3000 shapes"));
    }
    let nested = |line: &str| format!("[x]\n{}", line.repeat(70));
    assert!(error(&nested("together {\n")).contains("64 deep"));
    assert!(error(&nested("package {\n")).contains("64 deep"));
    assert!(error(&"loop\n".repeat(70)).contains("64 deep"));
    let dotted = format!("class {}x", "a.".repeat(70));
    assert!(error(&dotted).contains("64 deep"));
    let long = "x".repeat(100_000);
    let inside: String = (0..1_000).map(|i| format!("class n{i}\n")).collect();
    let e = error(&format!("package {long} {{\n{inside}}}"));
    assert!(e.contains("the names are too long"), "{e}");
    for flood in [
        "[", "(", ":", "\"", "'", "/'", "/'x'/", "<", "<<", "[[", "**", "-", ".", "a.", "#", "$",
        "\\", "\\\n", "{", "{\n", "<b>", "A -> B ", "=", "|", "note ", "}\n", "\"a\" ",
    ] {
        let many = flood.repeat(100_000);
        for before in [
            "",
            "A -> B : ",
            "class A ",
            "class A {\n",
            "[A] --> ",
            "note left of A ",
        ] {
            let _ = plantuml::decode(&format!("{before}{many}"));
        }
    }
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn an_import_survives_saving_and_exporting() {
    for source in [CHECKOUT, ZOO, DEPLOYMENT] {
        let s = read(source);
        let back = drawio::decode(&drawio::encode(std::slice::from_ref(&s))).unwrap();
        assert_eq!(back.pages[0].nodes.len(), s.nodes.len());
        assert_eq!(back.pages[0].links.len(), s.links.len());
        assert!(export::svg(&s).unwrap().starts_with("<svg"));
        let text = mermaid::decode(&mermaid::encode(&s)).unwrap();
        // Mermaid has no package inside a package of classes.
        let shapes = |s: &Sheet| {
            let shapes = s.nodes.iter().filter(|n| n.kind != Kind::Container);
            shapes.count()
        };
        assert_eq!(shapes(&text), shapes(&s));
        assert_eq!(text.links.len(), s.links.len());
    }
}

#[test]
fn the_command_line_reads_plantuml_but_never_writes_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let input = path("checkout.puml");
    std::fs::write(&input, CHECKOUT).unwrap();
    let done = mcp::export_file(&input, &path("checkout.mmd"), None).unwrap();
    assert!(done.contains("Not shown:\n  Line 3: `!theme`"), "{done}");
    let json = mcp::inspect_file(&input).unwrap().stringify();
    assert!(json.contains("\"not_shown\":[\"Line 3:"), "{json}");
    let down = linkcraft::layout::Direction::TopDown;
    let e = mcp::layout_file(&input, &input, down, None).unwrap_err();
    assert!(e.contains("can only be read"), "{e}");
    assert_eq!(std::fs::read_to_string(&input).unwrap(), CHECKOUT);
}

//! D2 files read as `docs/d2-import.md` says.

use linkcraft::{
    d2, drawio, export,
    layout::validate_sheet,
    mcp, mermaid,
    model::{Head, Kind, Link, Node, Sheet},
    text_import,
};

const ARCHITECTURE: &str = include_str!("d2-files/architecture.d2");
const TABLES: &str = include_str!("d2-files/tables.d2");
const CLASSES: &str = include_str!("d2-files/classes.d2");

fn read(source: &str) -> Sheet {
    d2::decode(source).unwrap_or_else(|e| panic!("{e}")).sheet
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
    s.links.iter().find(|l| l.text == text).unwrap()
}

#[test]
fn an_architecture_file_keeps_its_shapes_containers_and_connections() {
    let read = d2::decode(ARCHITECTURE).unwrap();
    let s = &read.sheet;
    let kinds: Vec<_> = (s.nodes.iter()).map(|n| (n.key.as_str(), n.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("title", Kind::Text),
            ("customer", Kind::Actor),
            ("shop", Kind::Container),
            ("shop.web", Kind::Round),
            ("shop.api", Kind::Round),
            ("data", Kind::Container),
            ("data.orders", Kind::Store),
            ("data.queue", Kind::Store),
            ("stock?", Kind::Decision),
        ]
    );
    assert_eq!(
        links(s),
        [
            "shop.web > shop.api: HTTPS",
            "shop.api > data.orders: writes",
            "customer > shop.web: visits",
            "shop.web > data.queue: enqueues",
            "shop.api > data.queue: jobs",
            "data.orders > stock?: ",
        ]
    );
    let web = node(s, "shop.web");
    assert_eq!(web.parent, Some(node(s, "shop").id));
    assert_eq!((web.fill, web.stroke), (0xe1edff, 0x4169e1));
    assert_eq!(web.look.radius, Some(8.));
    assert_eq!(node(s, "data").text, "Data tier");
    assert_eq!(node(s, "stock?").text, "In stock\n(per item)");
    assert_eq!(node(s, "title").text, "# Web shop");

    let writes = link(s, "writes");
    assert_eq!((writes.color, writes.width), (0xcc0000, 3.));
    let jobs = link(s, "jobs");
    assert!(jobs.dashed && jobs.arrow && jobs.start_arrow);
    let plain = link(s, "");
    assert!(!plain.arrow && !plain.start_arrow);

    assert_eq!(
        read.notes,
        [
            "Line 2: `d2-config` is left out.",
            "Line 23: `near` is left out.",
            "Line 28: `tooltip` is left out.",
            "Line 40: `style.shadow` is left out.",
        ]
    );
}

#[test]
fn files_are_laid_out_without_overlaps() {
    for source in [ARCHITECTURE, TABLES, CLASSES] {
        let s = read(source);
        let report = validate_sheet(&s);
        assert!(report.overlapping_pairs.is_empty(), "{source}");
        for n in &s.nodes {
            let Some(parent) = n.parent.and_then(|p| s.node(p)) else {
                continue;
            };
            assert!(parent.rect.contains_rect(n.rect), "{}", n.key);
        }
    }
    let wide = read("direction: right\na -> b -> c");
    let tall = read("a -> b -> c");
    assert!(wide.bounds().width() > wide.bounds().height());
    assert!(tall.bounds().height() > tall.bounds().width());
}

#[test]
fn tables_become_entities_with_crows_feet() {
    let s = read(TABLES);
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(
        node(&s, "orders").text,
        "orders\nid: int PK\ncustomer_id: int FK, UK\ntotal: decimal"
    );
    assert_eq!(links(&s), ["orders > customers: placed by"]);
    let l = &s.links[0];
    // The start has no arrow, so it has no head, as in D2.
    assert_eq!(l.heads, [Head::Auto, Head::One]);
    assert!(!l.arrow && !l.start_arrow);
    assert_eq!(l.end_labels[1], "1");
    let both = read(
        "a <-> b: {source-arrowhead.shape: cf-many; target-arrowhead.shape: cf-many-required}",
    );
    assert_eq!(both.links[0].heads, [Head::ZeroOrMany, Head::OneOrMany]);
    // The whole way to another text format.
    let text = mermaid::encode(&s);
    assert!(text.starts_with("erDiagram"), "{text}");
    assert!(text.contains("int customer_id FK, UK"), "{text}");
}

#[test]
fn classes_keep_their_members() {
    let s = read(CLASSES);
    assert_eq!(
        node(&s, "Animal").text,
        "Animal\n+name: string\n-age: int\neat(food Food): bool"
    );
    assert_eq!(node(&s, "Duck").text, "Duck\n#quack(): void");
    assert_eq!(link(&s, "is a").heads, [Head::Auto, Head::Triangle]);
    let l = link(&s, "");
    assert_eq!(l.heads, [Head::FilledDiamond, Head::Auto]);
    assert_eq!(l.end_labels, ["1", "*"]);
    assert!(!l.arrow && !l.start_arrow);
}

#[test]
fn every_shape_of_the_documentation_is_read() {
    let doc = include_str!("../docs/d2-import.md");
    let table = doc.split("### Shapes").nth(1).unwrap();
    let table = table.split("### Arrowheads").next().unwrap();
    let rows = table.lines().filter(|l| l.starts_with("| `"));
    let mut seen = 0;
    for name in rows.flat_map(|l| l.split('|').nth(1).unwrap().split(',')) {
        let name = name.trim().trim_matches('`');
        let s = read(&format!("x: Some label {{shape: {name}}}"));
        assert!(s.nodes[0].text.starts_with("Some label"), "{name}");
        seen += 1;
    }
    assert_eq!(seen, 23);
    let s = read("x.shape: circle; y: {shape: rectangle; width: 300; height: 90}");
    assert_eq!(s.nodes[0].rect.width(), s.nodes[0].rect.height());
    assert_eq!(s.nodes[1].rect.size(), (300., 90.).into());
}

#[test]
fn names_ignore_case_and_quotes_make_keywords_names() {
    let s = read("Web: Site\nweb -> 'label'\n\"a.b\" -> WEB");
    assert_eq!(s.nodes.len(), 3);
    assert_eq!(links(&s), ["Web > label: ", "a.b > Web: "]);
    // The first declaration does not have to come first.
    let s = read("a -> b\nb: Beta\nb.shape: cloud\na: { c }\na.c -> b");
    assert_eq!(node(&s, "a").kind, Kind::Container);
    assert_eq!(
        (node(&s, "b").text.as_str(), node(&s, "b").kind),
        ("Beta", Kind::Cloud)
    );
}

#[test]
fn a_class_gives_way_to_the_shape_itself() {
    let s = read(
        "x: {class: [one; two]; style.fill: red}\n\
         classes: { one: {style.fill: blue; style.bold: false}; two: {label: Two; style.font-size: 20} }",
    );
    let n = &s.nodes[0];
    assert_eq!((n.fill, n.bold, n.size), (0xff0000, false, 20.));
    assert_eq!(n.text, "Two");
}

#[test]
fn what_is_left_out_is_told() {
    for (source, want) in [
        (
            "a: {icon: https://x.y/z.svg}",
            "Line 1: `icon` is left out.",
        ),
        (
            "a.style.fill: 'linear-gradient(red, blue)'",
            "the colour `linear-gradient(red, blue)`",
        ),
        (
            "a: {\n grid-rows: 2\n b\n}",
            "Line 2: `grid-rows` is left out.",
        ),
        (
            "t: {\n shape: sql_table\n addr: json {\n  street: string\n }\n}",
            "Line 4: what is inside of a column or field is left out.",
        ),
        ("grid-columns: 2\na", "`grid-columns` is left out."),
        (
            "a: {direction: up; b}",
            "`direction` only works for the whole file.",
        ),
        ("a -> a", "a connection from a shape to itself is left out."),
        (
            "a -> b: {target-arrowhead.shape: circle}",
            "drawn as a plain arrow.",
        ),
        (
            "a -> b: {style.animated: true}",
            "`style.animated` is left out.",
        ),
        (
            "a: {shape: image; icon: x}",
            "the picture of an `image` is left out.",
        ),
    ] {
        let read = d2::decode(source).unwrap();
        let notes = read.notes.join("\n");
        assert!(notes.contains(want), "{source}: {notes}");
    }
    assert!(d2::decode("a -> b: hi").unwrap().notes.is_empty());
}

#[test]
fn what_would_change_the_diagram_is_refused() {
    for (source, want) in [
        ("...@base\na", "Line 1: imports are not supported."),
        (
            "vars: {\n x: 1\n}\na",
            "Line 1: variables (`vars`) are not supported.",
        ),
        (
            "a\nb: ${x}",
            "Line 2: variables (`${...}`) are not supported.",
        ),
        (
            "a\n*.style.fill: red",
            "Line 2: globs (`*`) are not supported",
        ),
        (
            "a\nlayers: { x: { b } }",
            "Line 2: `layers` is not supported",
        ),
        ("a: null", "Line 1: `null` is not supported"),
        (
            "a\nshape: sequence_diagram",
            "Line 2: the shape `sequence_diagram` is not supported.",
        ),
        (
            "a.shape: blob",
            "Line 1: the shape `blob` is not supported.",
        ),
        ("[a; b] -> c", "Line 1: lists of names are not supported."),
        (
            "a.fill: red",
            "Line 1: write `style.fill` instead of `fill`.",
        ),
        (
            "a.style.colour: red",
            "Line 1: the property `style.colour` is not supported.",
        ),
        (
            "a.style.bold: maybe",
            "`style.bold` needs `true` or `false`.",
        ),
        ("a.width: wide", "`width` needs a number, not `wide`."),
        (
            "(a -> b)[0].label: x",
            "there is no connection number 0 like this yet.",
        ),
        (
            "a -> b\n(a -> b)[1].label: x",
            "Line 2: there is no connection number 1",
        ),
        (
            "a -> b: {target-arrowhead.shape: heart}",
            "unknown arrowhead `heart`.",
        ),
        ("_.a", "`_` is used outside of any container."),
        ("a -> label", "`label` is a keyword; quote it"),
        ("a: {", "Line 1: this `{` has no `}`."),
        ("# only a comment", "No D2 shapes found."),
    ] {
        let e = d2::decode(source)
            .err()
            .unwrap_or_else(|| panic!("{source}"));
        assert!(e.contains(want), "{source}: {e}");
    }
}

#[test]
fn large_and_deep_files_are_refused_quickly() {
    let start = std::time::Instant::now();
    let chain = |n: usize| {
        (0..n)
            .map(|i| format!("n{i} -> n{}\n", i + 1))
            .collect::<String>()
    };
    assert!(d2::decode(&chain(1_400)).is_ok());
    assert!(d2::decode(&chain(100_000))
        .err()
        .unwrap()
        .contains("3000 shapes"));
    let mut nested = String::new();
    for _ in 0..40 {
        nested += "a.b: {";
    }
    assert!(d2::decode(&nested).is_err());
    nested += &"}".repeat(40);
    assert!(d2::decode(&nested).err().unwrap().contains("64 deep"));
    for flood in [
        "|", "(", "[", "\\", "'", "-", "<-", "a.", "a: {", "\"\"\"", "#", "a;", "\\\n",
    ] {
        let _ = d2::decode(&flood.repeat(200_000));
        let _ = d2::decode(&format!("a: {}", flood.repeat(200_000)));
        let _ = d2::decode(&format!("(a -> {}", flood.repeat(200_000)));
    }
    // A name that every shape inside of it repeats, and a label that a class repeats.
    let long = "x".repeat(100_000);
    let inside: String = (0..1_000).map(|i| format!("n{i}\n")).collect();
    let shared: String = (0..1_000).map(|i| format!("n{i}.class: c\n")).collect();
    for text in [
        format!("{long}: {{\n{inside}}}"),
        format!("classes: {{ c: {{ label: {long} }} }}\n{shared}"),
    ] {
        let e = d2::decode(&text).err().unwrap();
        assert!(e.contains("names and labels are too long"), "{e}");
    }
    let label = format!("a: {}", "word ".repeat(200_000));
    assert!(d2::decode(&label).is_ok());
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
fn an_import_survives_saving_and_exporting() {
    for source in [ARCHITECTURE, TABLES, CLASSES] {
        let s = read(source);
        let back = drawio::decode(&drawio::encode(std::slice::from_ref(&s))).unwrap();
        assert_eq!(back.pages[0].nodes.len(), s.nodes.len());
        assert_eq!(back.pages[0].links.len(), s.links.len());
        assert!(export::svg(&s).unwrap().starts_with("<svg"));
        let text = mermaid::decode(&mermaid::encode(&s)).unwrap();
        assert_eq!(text.nodes.len(), s.nodes.len());
        assert_eq!(text.links.len(), s.links.len());
    }
}

#[test]
fn the_command_line_reads_d2_but_never_writes_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let input = path("shop.d2");
    std::fs::write(&input, ARCHITECTURE).unwrap();
    let done = mcp::export_file(&input, &path("shop.mmd"), None).unwrap();
    assert!(done.contains("Not shown:\n  Line 2: `d2-config`"), "{done}");
    assert!(mcp::export_file(&input, &path("shop.drawio"), None).is_ok());
    let json = mcp::inspect_file(&input).unwrap().stringify();
    assert!(json.contains("\"not_shown\":[\"Line 2:"), "{json}");
    // The same file and its .drawio copy are the same diagram.
    let (_, _, d) = mcp::diff_files(&input, &path("shop.drawio"), None).unwrap();
    assert!(d.added_nodes.is_empty() && d.removed_nodes.is_empty());

    let e = mcp::export_file(&path("shop.mmd"), &path("new.d2"), None).unwrap_err();
    assert!(e.contains("Unsupported export format"), "{e}");
    let down = linkcraft::layout::Direction::TopDown;
    let done = mcp::layout_file(&input, &path("down.drawio"), down, None).unwrap();
    assert!(done.contains("Not shown:"), "{done}");
    let e = mcp::layout_file(&input, &input, down, None).unwrap_err();
    assert!(e.contains("can only be read"), "{e}");
    assert_eq!(std::fs::read_to_string(&input).unwrap(), ARCHITECTURE);

    let e = text_import::decode("d2", &[0xff, 0xfe]).err().unwrap();
    assert!(e.contains("not UTF-8"), "{e}");
}

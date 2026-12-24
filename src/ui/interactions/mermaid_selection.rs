//! Selection follows between the Mermaid code panel and the canvas, checked on
//! what is painted and with real pointer and keyboard events.

use super::*;
use std::sync::Arc;

const FLOW: &str = "flowchart LR
    %% entry
    A[Start] --> B{Ready?}
    subgraph Ops
        C[Ship] --> D[Watch]
    end

    B -->|yes| C
    style B fill:#ffeeaa
    A & B --> D
";

fn panel(text: &str) -> Window {
    let mut w = Window::new(1200., 750.);
    let sheet = mermaid::decode(text).unwrap();
    w.e.replace(vec![sheet], "flow", None);
    let source = mermaid::Source::new(text, w.e.sheet());
    w.e.book.set_source(0, source);
    w.e.open_mermaid_modal();
    w.e.mermaid_live = true;
    w.frame(vec![]);
    w.frame(vec![]);
    assert_eq!(w.e.mermaid_text, text);
    w
}

fn id_of(w: &Window, key: &str) -> Item {
    let found = w.e.sheet().nodes.iter().find(|n| n.key == key);
    found.unwrap_or_else(|| panic!("no shape {key}")).id
}

fn flat<'a>(shape: &'a Shape, out: &mut Vec<&'a Shape>) {
    match shape {
        Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
        s => out.push(s),
    }
}

/// The code field as painted: position, clip and text layout.
struct Code {
    at: Pos2,
    clip: Rect,
    galley: Arc<Galley>,
    markers: Vec<Rect>,
}

fn code(w: &mut Window) -> Code {
    let out = w.run(vec![]);
    let (fill, _) = mermaid_select::marker_colors(w.ctx.style().visuals.dark_mode);
    let mut found = None;
    let mut markers = vec![];
    for s in &out.shapes {
        let mut parts = vec![];
        flat(&s.shape, &mut parts);
        for part in parts {
            match part {
                Shape::Text(t) if t.galley.text() == w.e.mermaid_text => {
                    found = Some((t.pos, s.clip_rect, t.galley.clone()));
                }
                Shape::Rect(r) if r.fill == fill && r.rect.width() > 250. => markers.push(r.rect),
                _ => {}
            }
        }
    }
    let (at, clip, galley) = found.expect("the code field is painted");
    Code {
        at,
        clip,
        galley,
        markers,
    }
}

/// Lines of text behind which a marker is painted.
fn marked(w: &mut Window) -> Vec<String> {
    let c = code(w);
    (c.galley.rows.iter())
        .filter(|row| {
            let y = c.at.y + row.rect.center().y;
            c.markers.iter().any(|m| m.y_range().contains(y))
        })
        .map(|row| row.glyphs.iter().map(|g| g.chr).collect())
        .collect()
}

/// Screen position just inside `part` on the line that contains `line`.
fn place(w: &mut Window, line: &str, part: &str) -> Pos2 {
    let c = code(w);
    let text = c.galley.text();
    let at = text.find(line).unwrap() + line.find(part).unwrap();
    let index = text[..at].chars().count() + 1;
    let cursor = c.galley.from_ccursor(eg::text::CCursor::new(index));
    c.at + c.galley.pos_from_cursor(&cursor).center().to_vec2()
}

fn click(w: &mut Window, line: &str, part: &str) -> Vec<Item> {
    let at = place(w, line, part);
    w.click(at);
    let mut ids = w.e.selected.clone();
    ids.sort_unstable();
    ids
}

fn link_id(w: &Window, a: &str, b: &str) -> Item {
    let (a, b) = (id_of(w, a), id_of(w, b));
    let found = (w.e.sheet().links.iter()).find(|l| (l.from, l.to) == (a, b));
    found.unwrap().id
}

#[test]
fn selecting_shapes_marks_their_lines() {
    let mut w = panel(FLOW);
    assert!(marked(&mut w).is_empty());

    // A real click on the canvas.
    let b = id_of(&w, "B");
    let at = w.e.screen(w.e.sheet().node(b).unwrap().rect.center());
    w.click(at);
    assert_eq!(w.e.selected, [b]);
    let lines_of_b = [
        "    A[Start] --> B{Ready?}",
        "    B -->|yes| C",
        "    style B fill:#ffeeaa",
        "    A & B --> D",
    ];
    assert_eq!(marked(&mut w), lines_of_b);

    let c = id_of(&w, "C");
    w.e.selected = vec![b, c];
    let mut both = lines_of_b.to_vec();
    both.insert(1, "        C[Ship] --> D[Watch]");
    assert_eq!(marked(&mut w), both);

    w.e.selected = vec![id_of(&w, "Ops")];
    assert_eq!(marked(&mut w), ["    subgraph Ops", "    end"]);
    w.e.selected = vec![link_id(&w, "B", "C")];
    assert_eq!(marked(&mut w), ["    B -->|yes| C"]);
    w.e.selected.clear();
    assert!(marked(&mut w).is_empty());
}

#[test]
fn the_cursor_selects_what_it_is_on() {
    let mut w = panel(FLOW);
    let ids =
        |w: &Window, keys: &[&str]| -> Vec<Item> { keys.iter().map(|k| id_of(w, k)).collect() };
    let first = "A[Start] --> B{Ready?}";
    assert_eq!(click(&mut w, first, "Start"), ids(&w, &["A"]));
    assert_eq!(click(&mut w, first, "Ready"), ids(&w, &["B"]));
    let link = link_id(&w, "A", "B");
    assert_eq!(click(&mut w, first, "->"), [link]);
    assert_eq!(click(&mut w, "    style B", "style"), ids(&w, &["B"]));
    let link = link_id(&w, "B", "C");
    assert_eq!(click(&mut w, "B -->|yes| C", "yes"), [link]);
    assert_eq!(click(&mut w, "subgraph Ops", "graph"), ids(&w, &["Ops"]));
    assert_eq!(click(&mut w, "    end", "end"), ids(&w, &["Ops"]));
    let mut fan = vec![link_id(&w, "A", "D"), link_id(&w, "B", "D")];
    fan.sort_unstable();
    assert_eq!(click(&mut w, "A & B --> D", "->"), fan);

    // Nothing to select here: the selection stays.
    assert_eq!(click(&mut w, "%% entry", "entry"), fan);
    assert_eq!(click(&mut w, "flowchart LR", "chart"), fan);
    let end = place(&mut w, "    end", "end");
    let row = code(&mut w).galley.rows[0].rect.height();
    w.click(end + vec2(0., row));
    let mut kept = w.e.selected.clone();
    kept.sort_unstable();
    assert_eq!(kept, fan, "an empty line");
}

#[test]
fn entities_classes_and_unicode_are_found_too() {
    let mut w = panel(
        "erDiagram
    KHÁCH ||--o{ ORDER : \"đặt hàng\"
    ORDER {
        int id PK
    }
",
    );
    let order = id_of(&w, "ORDER");
    assert_eq!(click(&mut w, "        int id PK", "id"), [order]);
    let whole = marked(&mut w);
    assert_eq!(whole.len(), 4, "{whole:?}");
    let link = w.e.sheet().links[0].id;
    assert_eq!(click(&mut w, "đặt hàng", "hàng"), [link]);

    let mut w = panel(
        "classDiagram
    namespace Zoo {
        class Duck {
            +swim()
        }
    }
    Animal <|-- Duck
    note for Duck \"can fly\"
",
    );
    let duck = id_of(&w, "Duck");
    assert_eq!(click(&mut w, "+swim()", "swim"), [duck]);
    assert_eq!(marked(&mut w).len(), 5);
    assert_eq!(click(&mut w, "note for Duck", "note"), [duck]);
    let zoo = id_of(&w, "Zoo");
    assert_eq!(click(&mut w, "namespace Zoo", "name"), [zoo]);
    assert_eq!(marked(&mut w).len(), 2);
}

const CALLS: &str = "sequenceDiagram
    actor U as Khách
    %% the order
    U->>+Shop: Order
    Note over U,Shop: Slow
    loop Every item
        Shop->>Shop: Count
        Shop->>Shop: Pack
    end
    Shop-->>-U: Done
";

fn shape_of(w: &Window, kind: Kind) -> Item {
    w.e.sheet()
        .nodes
        .iter()
        .find(|n| n.kind == kind)
        .unwrap()
        .id
}
fn message_of(w: &Window, text: &str) -> Item {
    w.e.sheet()
        .links
        .iter()
        .find(|l| l.text == text)
        .unwrap()
        .id
}

#[test]
fn sequence_statements_and_shapes_select_each_other() {
    let mut w = panel(CALLS);
    let (u, bar) = (id_of(&w, "U"), shape_of(&w, Kind::Activation));
    let (note, block) = (shape_of(&w, Kind::Note), shape_of(&w, Kind::Frame));
    let pack = message_of(&w, "Pack");
    for (id, lines) in [
        (
            u,
            &[
                "    actor U as Khách",
                "    U->>+Shop: Order",
                "    Note over U,Shop: Slow",
                "    Shop-->>-U: Done",
            ][..],
        ),
        (bar, &["    U->>+Shop: Order", "    Shop-->>-U: Done"]),
        (note, &["    Note over U,Shop: Slow"]),
        (block, &["    loop Every item", "    end"]),
        (pack, &["        Shop->>Shop: Pack"]),
    ] {
        w.e.selected = vec![id];
        assert_eq!(marked(&mut w), lines);
    }
    assert_eq!(click(&mut w, "actor U as Khách", "Khách"), [u]);
    assert_eq!(
        click(&mut w, "Shop: Order", "Order"),
        [message_of(&w, "Order")]
    );
    assert_eq!(click(&mut w, "Shop->>Shop: Pack", "->>"), [pack]);
    assert_eq!(click(&mut w, "Note over U,Shop: Slow", "Slow"), [note]);
    assert_eq!(click(&mut w, "Note over U", "U"), [u]);
    assert_eq!(click(&mut w, "loop Every", "Every"), [block]);
    assert_eq!(
        click(&mut w, "%% the order", "order"),
        [block],
        "a comment changes nothing"
    );
    assert_eq!(click(&mut w, "    end", "end"), [block]);
}

#[test]
fn a_live_sequence_edit_keeps_the_selection_and_other_shapes() {
    let mut w = panel(CALLS);
    let service = linkcraft::cloud::find("aws/lambda").unwrap();
    let cloud = service.node(w.e.sheet().next(), pos2(900., 100.));
    w.e.begin();
    w.e.sheet_mut().nodes.push(cloud);
    w.e.commit();
    w.frame(vec![]);
    assert_eq!(w.e.mermaid_text, CALLS, "a sequence has no place for it");
    let new = w.e.page_mermaid();
    let told = Editor::mermaid_notice("Done", w.e.sheet(), &new);
    assert_eq!(told, "Done. 1 item has no Mermaid form and was left out");

    w.e.selected = vec![message_of(&w, "Pack")];
    w.e.mermaid_text = CALLS
        .replace("Shop: Count", "Shop: Count\n        Shop->>Shop: Check")
        .replace("Pack", "Wrap");
    w.frame(vec![]);
    let draft = marked(&mut w);
    assert!(
        draft.is_empty() || draft == ["        Shop->>Shop: Wrap"],
        "{draft:?}"
    );
    w.e.import_mermaid_live();
    assert_eq!(w.e.mermaid_error, None);
    assert_eq!(
        w.e.sheet()
            .nodes
            .iter()
            .filter(|n| n.icon == "aws/lambda")
            .count(),
        1
    );
    assert_eq!(w.e.sheet().links.len(), 5);
    let text = w.e.mermaid_text.replace("Order", "Buy");
    w.e.selected = vec![message_of(&w, "Order")];
    w.e.mermaid_text = text;
    w.e.import_mermaid_live();
    assert_eq!(w.e.selected, [message_of(&w, "Buy")]);
}

#[test]
fn arrow_keys_select_without_moving_the_canvas() {
    let mut w = panel(FLOW);
    click(&mut w, "A[Start]", "Start");
    let (pan, zoom, undo) = (w.e.pan, w.e.zoom, w.e.undo.len());
    w.key(Key::ArrowDown, false);
    assert_eq!(w.e.selected, [id_of(&w, "Ops")]);
    w.key(Key::ArrowDown, false);
    assert!(w.e.selected == [id_of(&w, "C")]);
    assert_eq!((w.e.pan, w.e.zoom, w.e.undo.len()), (pan, zoom, undo));
}

#[test]
fn typing_keeps_focus_selection_and_view() {
    let mut w = panel(FLOW);
    let c = id_of(&w, "C");
    assert_eq!(click(&mut w, "C[Ship]", "Ship"), [c]);
    let focus = w.ctx.memory(|m| m.focused());
    let (pan, zoom) = (w.e.pan, w.e.zoom);
    for letter in ["x", "y", "z"] {
        w.frame(vec![Event::Text(letter.into())]);
        assert_eq!(w.e.selected, [c], "typing does not select");
    }
    for _ in 0..12 {
        w.frame(vec![]);
    }
    // Imported by Live, and still the same shape.
    let c = id_of(&w, "C");
    assert!(w.e.sheet().node(c).unwrap().text.contains("xyz"));
    assert_eq!(w.e.selected, [c]);
    assert_eq!(w.ctx.memory(|m| m.focused()), focus);
    assert_eq!((w.e.pan, w.e.zoom), (pan, zoom));
    assert_eq!(marked(&mut w).len(), 2);
    let undo = w.e.undo.len();
    for _ in 0..20 {
        w.frame(vec![]);
    }
    assert_eq!(w.e.undo.len(), undo, "nothing keeps firing");
}

#[test]
fn text_that_does_not_parse_marks_nothing_and_keeps_the_selection() {
    let mut w = panel(FLOW);
    let b = id_of(&w, "B");
    w.e.selected = vec![b];
    assert!(!marked(&mut w).is_empty());
    w.e.mermaid_text = "flowchart LR\n    %% rewriting\n".into();
    w.e.mermaid_dirty_at = Some(0.);
    assert!(marked(&mut w).is_empty());
    assert!(w.e.mermaid_error.is_some());
    assert_eq!(w.e.selected, [b]);
    assert_eq!(w.e.sheet().nodes.len(), 5, "the last good diagram stays");

    // Half an edit: the other lines still belong to their shapes.
    w.e.mermaid_text = FLOW.replace("A[Start] --> B{Ready?}", "A[Start] --> ");
    assert_eq!(marked(&mut w).len(), 3);
}

#[test]
fn a_reused_id_marks_nothing() {
    let mut w = panel(FLOW);
    w.e.mermaid_live = false;
    w.e.selected = vec![id_of(&w, "B")];
    // Another diagram on the same page, the panel text not refreshed.
    let other = mermaid::decode("flowchart LR\n  X --> Y --> Z --> Q --> R\n").unwrap();
    *w.e.sheet_mut() = other;
    assert!(marked(&mut w).is_empty());
}

/// `count` nodes in chains of ten, one edge per line.
fn large(count: usize) -> String {
    let mut text = String::from("flowchart TD\n");
    for i in 0..count {
        text += &format!("    n{i}[\"Step number {i}\"]\n");
        if i % 10 > 0 {
            text += &format!("    n{} --> n{i}\n", i - 1);
        }
    }
    text
}

#[test]
fn the_editor_scrolls_to_the_first_marked_line_when_needed() {
    let mut w = panel(&large(200));
    let shown = |w: &mut Window, line: &str| {
        let at = place(w, line, line);
        code(w).clip.contains(at)
    };
    assert!(!shown(&mut w, "n150[\"Step"));
    w.e.selected = vec![id_of(&w, "n150")];
    for _ in 0..30 {
        w.frame(vec![]);
    }
    assert!(shown(&mut w, "n150[\"Step"));
    let before = code(&mut w).at;
    // Already visible: stay.
    w.e.selected = vec![id_of(&w, "n151")];
    for _ in 0..10 {
        w.frame(vec![]);
    }
    assert_eq!(code(&mut w).at, before);
}

#[test]
fn clicking_code_brings_a_far_shape_into_view_once() {
    let mut w = panel(FLOW);
    let d = id_of(&w, "D");
    w.e.zoom = 1.;
    w.e.follow_page = false;
    w.e.pan = vec2(-9000., -9000.);
    w.frame(vec![]);
    click(&mut w, "D[Watch]", "Watch");
    let node = w.e.sheet().node(d).unwrap().rect.center();
    let at = w.e.screen(node);
    assert!(w.e.last_view.contains(at));
    assert_eq!(w.e.zoom, 1.);
}

/// `cargo test --release --bin linkcraft -- --ignored --nocapture selection_speed`
#[test]
#[ignore = "prints timings"]
fn selection_speed() {
    for count in [100, 1000] {
        let mut w = panel(&large(count));
        let time = |name: &str, w: &mut Window, step: &mut dyn FnMut(&mut Window, usize)| {
            let mut all: Vec<f64> = (0..20)
                .map(|i| {
                    step(w, i);
                    let start = std::time::Instant::now();
                    w.frame(vec![]);
                    start.elapsed().as_secs_f64() * 1000.
                })
                .collect();
            all.sort_by(f64::total_cmp);
            println!(
                "{count} nodes, {name}: median {:.2} ms, worst {:.2} ms",
                all[10], all[19]
            );
        };
        w.e.mermaid_open = false;
        time("panel closed", &mut w, &mut |_, _| {});
        w.e.mermaid_open = true;
        time("panel open, idle", &mut w, &mut |_, _| {});
        let ids: Vec<Item> = w.e.sheet().nodes.iter().map(|n| n.id).collect();
        time("selection changes", &mut w, &mut |w, i| {
            w.e.selected = vec![ids[i * 7 % ids.len()]]
        });
        time("all selected", &mut w, &mut |w, _| {
            w.e.selected = ids.clone()
        });
        time("a character typed", &mut w, &mut |w, _| {
            w.e.mermaid_text.push(' ');
            w.e.mermaid_dirty_at = Some(f64::MAX);
        });
        w.e.mermaid_dirty_at = None;
        w.e.mermaid_from_canvas();
        time("canvas edit patched into the text", &mut w, &mut |w, i| {
            w.e.begin();
            w.e.sheet_mut().nodes[i].text = format!("Renamed {i}");
            w.e.commit();
        });
    }
}

/// Paints the panel with two selected shapes to `target/mermaid-selection`.
/// `cargo test --bin linkcraft -- --ignored render_marked_lines`
#[test]
#[ignore = "writes pictures"]
fn render_marked_lines() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/mermaid-selection");
    std::fs::create_dir_all(&dir).unwrap();
    for dark in [false, true] {
        let mut w = panel(FLOW);
        if dark {
            // The app itself is light only; this shows the code field in a dark theme.
            w.ctx.set_visuals(Visuals::dark());
        }
        let mut raster = agent_demo::Raster::default();
        // The font texture is only sent once, so start painting from a new context.
        let ctx = Context::default();
        widgets::setup(&ctx);
        if dark {
            ctx.set_visuals(Visuals::dark());
        }
        w.ctx = ctx;
        w.e.selected = vec![id_of(&w, "B"), id_of(&w, "C")];
        let mut image = vec![];
        for _ in 0..4 {
            let out = w.run(vec![]);
            image = raster.paint(&w.ctx, out, w.size);
        }
        let name = if dark { "dark.png" } else { "light.png" };
        let file = std::fs::File::create(dir.join(name)).unwrap();
        let mut png = png::Encoder::new(file, w.size.x as u32, w.size.y as u32);
        png.set_color(png::ColorType::Rgb);
        png.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = image.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
        png.write_header()
            .unwrap()
            .write_image_data(&bytes)
            .unwrap();
    }
}

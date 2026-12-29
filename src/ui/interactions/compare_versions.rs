//! The marks on the canvas against the file `linkcraft diff --svg` writes, for the
//! pairs in `tests/diff-pairs/`.
use super::*;
use linkcraft::{diff, mcp, routing};

fn pair(name: &str, ext: &str) -> [PathBuf; 2] {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/diff-pairs");
    ["old", "new"].map(|v| dir.join(format!("{name}.{v}.{ext}")))
}
fn open(w: &mut Window, path: &Path) {
    let (doc, _) = Editor::load_path(path, None).unwrap();
    w.e.replace(doc.pages, &stem(path), None);
}
/// The new version of a pair, compared with the old one.
fn compared(name: &str, ext: &str) -> Window {
    let [old, new] = pair(name, ext);
    let mut w = Window::new(1310., 752.);
    open(&mut w, &new);
    let ctx = w.ctx.clone();
    w.e.compare_file(&ctx, &old);
    w.frame(vec![]);
    w
}

/// What is marked: colour, and the corners or bends in diagram units.
type Marks = Vec<(u32, Vec<[i32; 2]>)>;

fn round(pts: impl IntoIterator<Item = Pos2>) -> Vec<[i32; 2]> {
    pts.into_iter()
        .map(|p| [p.x.round() as i32, p.y.round() as i32])
        .collect()
}
/// The attribute `name` of an SVG element.
fn attr<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = element.split_once(&format!(" {name}=\""))?;
    rest.split('"').next()
}
/// What the picture written by `linkcraft diff --svg` marks as added or changed,
/// and the bounds of what it marks as removed.
fn command_marks([old, new]: &[PathBuf; 2], page: usize) -> (Marks, Rect) {
    let dir = tempfile::tempdir().unwrap();
    let svg = dir.path().join("diff.svg");
    let args = ["diff", "--page", &page.to_string(), "--svg"].map(String::from);
    let paths = [&svg, old, new].map(|p| p.display().to_string());
    assert_eq!(mcp::run_cli(&[&args[..], &paths[..]].concat()), Some(0));
    let (mut marks, mut removed) = (Marks::new(), Rect::NOTHING);
    let svg = std::fs::read_to_string(svg).unwrap();
    for e in svg.split('<').filter(|e| e.contains("data-diff=")) {
        let num = |name: &str| attr(e, name).unwrap().parse::<f32>().unwrap();
        let pts: Vec<Pos2> = match attr(e, "points") {
            Some(list) => list
                .split_whitespace()
                .map(|p| p.split_once(',').unwrap())
                .map(|(x, y)| pos2(x.parse().unwrap(), y.parse().unwrap()))
                .collect(),
            None => {
                let min = pos2(num("x"), num("y"));
                vec![min, min + vec2(num("width"), num("height"))]
            }
        };
        if attr(e, "data-diff") == Some("removed") {
            pts.iter().for_each(|p| removed.extend_with(*p));
        } else {
            let color = attr(e, "stroke").unwrap().trim_start_matches('#');
            marks.push((u32::from_str_radix(color, 16).unwrap(), round(pts)));
        }
    }
    marks.sort();
    (marks, removed)
}

fn flat(shape: Shape, out: &mut Vec<Shape>) {
    match shape {
        Shape::Vec(list) => list.into_iter().for_each(|s| flat(s, out)),
        s => out.push(s),
    }
}
/// The same, from what the editor paints.
fn canvas_marks(w: &mut Window) -> (Marks, Rect) {
    let mut shapes = vec![];
    for s in w.run(vec![]).shapes {
        flat(s.shape, &mut shapes);
    }
    let known = |c: Color32| {
        [diff::ADDED, diff::CHANGED]
            .into_iter()
            .find(|k| rgb(*k) == c)
    };
    let ghost = rgb(diff::REMOVED).gamma_multiply(0.75);
    let (mut marks, mut removed) = (Marks::new(), Rect::NOTHING);
    for s in shapes {
        match s {
            // The small squares are the legend.
            Shape::Rect(r) if r.rect.size() != Vec2::splat(12.) => {
                if let Some(c) = known(r.stroke.color) {
                    let corners = [r.rect.min, r.rect.max].map(|p| w.e.world(p));
                    marks.push((c, round(corners)));
                }
            }
            Shape::Path(p) if !p.closed => {
                if let eg::epaint::ColorMode::Solid(c) = p.stroke.color {
                    if let Some(c) = known(c) {
                        marks.push((c, round(p.points.iter().map(|p| w.e.world(*p)))));
                    }
                }
            }
            Shape::LineSegment { points, stroke } if stroke.color == ghost => {
                points
                    .iter()
                    .for_each(|p| removed.extend_with(w.e.world(*p)));
            }
            _ => {}
        }
    }
    marks.sort();
    (marks, removed)
}
fn assert_same(w: &mut Window, files: &[PathBuf; 2], page: usize) {
    let ((want, gone), (got, ghosts)) = (command_marks(files, page), canvas_marks(w));
    assert_eq!(got, want, "{files:?} page {page}");
    assert_eq!(gone.is_finite(), ghosts.is_finite());
    if gone.is_finite() {
        // A dashed line can stop up to one gap before its end.
        let slack = 6. / w.e.zoom;
        let off = (gone.min - ghosts.min)
            .abs()
            .max((gone.max - ghosts.max).abs());
        assert!(off.max_elem() <= slack, "{gone:?} {ghosts:?}");
    }
}

#[test]
fn canvas_marks_are_those_of_the_diff_command() {
    for (name, ext, marked) in [
        ("orders", "mmd", 4),
        ("animals", "mmd", 4),
        ("two-pages", "drawio", 3),
    ] {
        let files = pair(name, ext);
        let mut w = compared(name, ext);
        assert_same(&mut w, &files, 0);
        assert_eq!(canvas_marks(&mut w).0.len(), marked, "{name}");
        // The names behind the marks, as the command lists them.
        let (old, new, d) = mcp::diff_files(&files[0], &files[1], None).unwrap();
        let shown = diff::diff(&old, w.e.sheet());
        assert_eq!(
            diff::to_json(&old, w.e.sheet(), &shown).stringify(),
            diff::to_json(&old, &new, &d).stringify()
        );
    }
}

#[test]
fn every_page_is_compared_with_the_same_page_of_the_other_file() {
    let files = pair("two-pages", "drawio");
    let mut w = compared("two-pages", "drawio");
    w.e.book.active = 1;
    w.e.reset_view();
    w.frame(vec![]);
    assert_same(&mut w, &files, 1);
    // A page the other version does not have is all new.
    w.e.book.insert_page(2, Sheet::demo(), None);
    w.e.book.active = 2;
    w.e.reset_view();
    w.frame(vec![]);
    // Dashed connectors are painted in pieces.
    let mut demo = Sheet::demo();
    demo.links.retain(|l| !l.dashed);
    assert_eq!(
        canvas_marks(&mut w).0.len(),
        demo.nodes.len() + demo.links.len()
    );
}

#[test]
fn equal_versions_have_no_marks() {
    let [_, new] = pair("orders", "mmd");
    let mut w = Window::new(1310., 752.);
    open(&mut w, &new);
    let ctx = w.ctx.clone();
    w.e.compare_file(&ctx, &new);
    w.frame(vec![]);
    assert_eq!(canvas_marks(&mut w), (vec![], Rect::NOTHING));
}

#[test]
fn marks_follow_edits_and_leave_the_diagram_alone() {
    let mut w = compared("orders", "mmd");
    assert!(!w.e.dirty() && w.e.undo.is_empty());
    // The legend takes its own room, so it covers no shape.
    let full = Window::new(1310., 752.).e.last_view.height();
    assert_eq!(w.e.last_view.height(), full - compare::BAR);
    let plain = export::svg(w.e.sheet()).unwrap();
    assert!(!plain.contains("data-diff"));

    let ghosts = |w: &Window| -> Vec<String> {
        let marks = w.e.compare.as_ref().unwrap().marks().unwrap();
        marks.ghost_nodes.iter().map(|n| n.key.clone()).collect()
    };
    assert_eq!(ghosts(&w), ["mail"]);
    let web = w.e.sheet().nodes.iter().find(|n| n.key == "web").unwrap();
    w.e.selected = vec![web.id];
    w.e.delete();
    w.frame(vec![]);
    assert_eq!(ghosts(&w), ["web", "mail"]);
    w.key(Key::Z, true);
    assert_eq!(ghosts(&w), ["mail"]);

    // The ghosts of an emptied page stay in view.
    w.key(Key::A, true);
    w.e.delete();
    w.e.fit = true;
    w.frame(vec![]);
    assert_eq!(ghosts(&w).len(), 6);
    let left = w.e.compare.as_ref().unwrap().bounds();
    let on_screen = Rect::from_min_max(w.e.screen(left.min), w.e.screen(left.max));
    assert!(w.e.last_view.contains_rect(on_screen));
}

#[test]
fn the_view_tab_stops_a_comparison_at_minimum_size() {
    let mut w = compared("orders", "mmd");
    w.size = vec2(940., 620.);
    w.frame(vec![]);
    w.click(pos2(289., 51.));
    assert_eq!(w.e.tab, Tab::View);
    // The last group of the ribbon ends inside its card.
    w.click(pos2(780., 100.));
    assert!(w.e.compare.is_none());
    assert_eq!(canvas_marks(&mut w), (vec![], Rect::NOTHING));

    let ctx = w.ctx.clone();
    w.e.compare_file(&ctx, &pair("orders", "mmd")[0]);
    assert!(w.e.compare.is_some());
    // Another diagram has other versions.
    w.e.replace(vec![Sheet::demo()], "Other", None);
    assert!(w.e.compare.is_none());
    // A file that cannot be read compares nothing.
    w.e.compare_file(&ctx, Path::new("no-such-file.drawio"));
    assert!(w.e.compare.is_none());
}

/// Paints each pair to `target/compare`.
/// `cargo test --bin linkcraft -- --ignored render_compared_versions`
#[test]
#[ignore = "writes pictures"]
fn render_compared_versions() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/compare");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, ext) in [
        ("orders", "mmd"),
        ("animals", "mmd"),
        ("two-pages", "drawio"),
    ] {
        let mut w = compared(name, ext);
        w.size = vec2(940., 620.);
        w.e.tab = Tab::View;
        w.e.fit = true;
        // The font texture is only sent once, so start painting from a new context.
        w.ctx = Context::default();
        widgets::setup(&w.ctx);
        let mut raster = agent_demo::Raster::default();
        let mut image = vec![];
        for _ in 0..4 {
            let out = w.run(vec![]);
            image = raster.paint(&w.ctx, out, w.size);
        }
        let file = std::fs::File::create(dir.join(format!("{name}.png"))).unwrap();
        let mut png = png::Encoder::new(file, w.size.x as u32, w.size.y as u32);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = image.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
        png.write_header()
            .unwrap()
            .write_image_data(&bytes)
            .unwrap();
    }
}

/// One box with arrows to three others, which share the side they start at.
fn fan() -> Sheet {
    let mut s = Sheet::blank("Fan");
    for (text, at) in [
        ("top", pos2(400., 100.)),
        ("left", pos2(100., 400.)),
        ("middle", pos2(401., 400.)),
        ("right", pos2(700., 400.)),
    ] {
        let mut n = Node::new(s.next(), Kind::Process, at, 1);
        n.text = text.into();
        s.nodes.push(n);
    }
    for to in 1..4 {
        let l = Link::new(s.next(), s.nodes[0].id, s.nodes[to].id);
        s.links.push(l);
    }
    s
}

#[test]
fn arrows_that_only_run_differently_are_no_difference() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old.drawio");
    std::fs::write(&old, drawio::encode(&[fan()])).unwrap();
    let mut w = Window::new(1310., 752.);
    open(&mut w, &old);
    let ctx = w.ctx.clone();
    w.e.compare_file(&ctx, &old);
    w.frame(vec![]);
    assert_eq!(canvas_marks(&mut w), (vec![], Rect::NOTHING));

    // The box goes to the other side, so all arrows change places.
    let before = routing::routes(w.e.sheet());
    let left = w.e.sheet().nodes[1].id;
    w.e.sheet_mut().nodes[1].rect = Rect::from_center_size(pos2(1000., 400.), vec2(120., 60.));
    w.frame(vec![]);
    let after = routing::routes(w.e.sheet());
    assert!(
        (0..3).all(|i| before[i] != after[i]),
        "{before:?} {after:?}"
    );
    let marks = w.e.compare.as_ref().unwrap().marks().unwrap();
    assert_eq!(marks.node_marks.keys().collect::<Vec<_>>(), [&left]);
    assert!(marks.link_marks.is_empty() && marks.ghost_links.is_empty());
}

#[test]
fn marked_arrows_follow_the_line_that_is_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let [old, new] = ["old", "new"].map(|n| dir.path().join(format!("{n}.drawio")));
    let first = fan();
    std::fs::write(&old, drawio::encode(std::slice::from_ref(&first))).unwrap();
    // One arrow is changed, one is removed and one is new.
    let mut s = first.clone();
    s.links[0].width = 4.;
    s.links.remove(1);
    s.links
        .push(Link::new(s.next(), s.nodes[1].id, s.nodes[3].id));
    std::fs::write(&new, drawio::encode(std::slice::from_ref(&s))).unwrap();

    let mut w = Window::new(1310., 752.);
    open(&mut w, &new);
    let ctx = w.ctx.clone();
    w.e.compare_file(&ctx, &old);
    w.frame(vec![]);
    let paths = routing::routes(w.e.sheet());
    let mut want = vec![
        (diff::CHANGED, round(paths[0].iter().copied())),
        (diff::ADDED, round(paths[2].iter().copied())),
    ];
    want.sort();
    assert_eq!(canvas_marks(&mut w).0, want);
    let marks = w.e.compare.as_ref().unwrap().marks().unwrap();
    assert_eq!(marks.ghost_links, [routing::routes(&first)[1].clone()]);
    // The command draws the same lines.
    assert_same(&mut w, &[old, new], 0);
}

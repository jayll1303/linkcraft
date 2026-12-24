//! Real draw.io files: nothing is dropped on opening, and saving them again
//! keeps everything that was read. See `drawio-files/README.md` for the source.

use linkcraft::{
    drawio, export,
    model::{End, Kind, LabelSide, Node, Place, Sheet},
};
use std::path::{Path, PathBuf};

fn files() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drawio-files");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "drawio"))
        .collect();
    v.sort();
    assert!(v.len() >= 19);
    v
}
fn open(name: &str) -> Sheet {
    let path = files()
        .into_iter()
        .find(|p| p.file_stem().unwrap() == name)
        .unwrap();
    drawio::load(&path).unwrap().pages.remove(0)
}
fn named<'a>(s: &'a Sheet, text: &str) -> &'a Node {
    s.nodes
        .iter()
        .find(|n| n.text == text)
        .unwrap_or_else(|| panic!("no shape says {text:?}"))
}

#[test]
fn saving_an_opened_file_keeps_everything_that_was_read() {
    for path in files() {
        let first = drawio::load(&path).unwrap();
        let again = drawio::decode(&drawio::encode(&first.pages)).unwrap();
        assert_eq!(again.pages, first.pages, "{}", path.display());
        for page in &first.pages {
            export::svg(page).unwrap();
        }
    }
}

#[test]
fn opening_a_file_drops_nothing_it_can_draw() {
    for path in files() {
        let got = drawio::load(&path).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        // These have a connector from a shape to itself, without a route.
        let loops = matches!(name.as_str(), "mind-map" | "network" | "uml-use-case") as usize;
        assert_eq!(got.skipped, loops, "{name}");
        for page in &got.pages {
            for l in &page.links {
                let pts = l.path(page);
                assert!(pts.len() >= 2, "{name}: connector {} has no path", l.id);
                assert!(pts.iter().all(|p| p.is_finite()), "{name}");
            }
        }
    }
}

#[test]
fn connectors_attached_to_nothing_are_kept() {
    let s = open("fishbone");
    let free = |e: &End| matches!(e, End::Free(_));
    assert!(s.links.iter().filter(|l| l.ends.iter().any(free)).count() > 40);
    // They count for the size of the picture and never point at a shape.
    for l in s.links.iter().filter(|l| free(&l.ends[0])) {
        assert_eq!(l.from, 0);
    }
}

#[test]
fn lanes_keep_their_title_band_and_side() {
    let s = open("bpmn");
    let lane = named(&s, "Accounts").look.lane.unwrap();
    assert!(lane.left && lane.size > 0.);
    assert_eq!(lane.body, None, "only the band is filled");
    let s = open("swimlanes");
    let lane = named(&s, "Inside Sales Rep").look.lane.unwrap();
    assert!(!lane.left);
    assert_eq!(lane.body, Some(0xdde4e9), "half see-through blue-grey");
}

#[test]
fn text_is_placed_like_in_draw_io() {
    let s = open("uml-class");
    let fields = s
        .nodes
        .iter()
        .find(|n| n.text.starts_with("+ ID: int"))
        .unwrap();
    assert_eq!(fields.look.align, Place::Start);
    assert_eq!(fields.look.valign, Place::Start);
    assert!(fields.look.no_stroke && fields.look.no_fill);
    let s = open("cloud-azure");
    assert_eq!(named(&s, "Firewall").look.side, LabelSide::Right);
}

#[test]
fn connectors_stay_visible_on_top_of_a_backdrop() {
    let s = open("org-chart");
    let behind = |n: &&Node| n.kind == Kind::Container && n.look.lane.is_some();
    assert!(s.nodes.iter().filter(behind).count() >= 5);
}

#[test]
fn labels_come_from_the_data_of_the_shape() {
    let s = open("c4");
    assert!(s
        .nodes
        .iter()
        .any(|n| n.text.starts_with("Support Staff\n[Person]")));
    assert!(s.nodes.iter().all(|n| !n.text.contains("%c4")));
}

#[test]
fn right_angled_connectors_have_only_right_angles() {
    for name in [
        "database-tables",
        "org-chart",
        "data-flow",
        "entity-relationship",
    ] {
        let s = open(name);
        for l in s.links.iter().filter(|l| l.elbow) {
            for w in l.path(&s).windows(2) {
                let d = w[1] - w[0];
                assert!(d.x.abs() < 1. || d.y.abs() < 1., "{name} {}: {w:?}", l.id);
            }
        }
    }
}

/// A page with one layer, as draw.io saves it.
fn page(cells: &str) -> Sheet {
    let xml = format!(
        r#"<mxfile host="app.diagrams.net"><diagram name="P"><mxGraphModel><root>
        <mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel></diagram></mxfile>"#
    );
    drawio::decode(&xml).unwrap().pages.remove(0)
}
fn shape(style: &str) -> Node {
    page(&format!(
        r#"<mxCell id="a" value="Hello" style="{style}" vertex="1" parent="1"><mxGeometry x="10" y="20" width="100" height="40" as="geometry"/></mxCell>"#
    ))
    .nodes
    .remove(0)
}

#[test]
fn shape_styles_are_read_like_draw_io_does() {
    let plain = shape("html=1;");
    assert!(plain.look.nowrap, "text wraps only when asked to");
    assert_eq!((plain.size, plain.width, plain.stroke), (12., 1., 0));
    assert!(!shape("whiteSpace=wrap;").look.nowrap);
    assert!(shape("fillColor=none;").look.no_fill);
    assert!(shape("strokeColor=none;").look.no_stroke);
    assert_eq!(shape("fillColor=#000000;opacity=50;").fill, 0x808080);
    assert_eq!(shape("line;").kind, Kind::Line);
    assert_eq!(shape("text;").look.align, Place::Start);
    assert_eq!(shape("rounded=1;arcSize=20;").look.radius, Some(8.));
    let absolute = shape("rounded=1;absoluteArcSize=1;arcSize=10;");
    assert_eq!(absolute.look.radius, Some(5.));
    let above = shape("verticalLabelPosition=top;verticalAlign=bottom;");
    assert_eq!(above.look.side, LabelSide::Above);
    assert!(above.label_spot().at.y < above.rect.min.y);
    let cell = shape("shape=partialRectangle;top=0;left=0;bottom=0;");
    assert_eq!(cell.sides().unwrap().len(), 1, "only the right border");
    // A quarter turn swaps the sides; `direction` turns inside the same box.
    let turned = shape("triangle;rotation=270;");
    assert_eq!((turned.rect.width(), turned.rect.height()), (40., 100.));
    assert_eq!(turned.rect.center(), plain.rect.center());
    assert_eq!(turned.look.turn, 3);
    let north = shape("triangle;direction=north;");
    assert!(north.contains(north.rect.center_bottom() - eframe::egui::vec2(0., 1.)));
}

#[test]
fn children_and_hidden_layers_are_placed_like_in_draw_io() {
    let s = page(
        r#"<mxCell id="off" parent="0" visible="0"/>
        <mxCell id="h" value="hidden" vertex="1" parent="off"><mxGeometry width="9" height="9" as="geometry"/></mxCell>
        <mxCell id="p" vertex="1" parent="1"><mxGeometry x="100" y="100" width="200" height="100" as="geometry"/></mxCell>
        <mxCell id="c" value="child" vertex="1" parent="p"><mxGeometry x="1" y="0.5" width="20" height="20" relative="1" as="geometry"><mxPoint x="-10" y="-10" as="offset"/></mxGeometry></mxCell>"#,
    );
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(
        named(&s, "child").rect.center(),
        eframe::egui::pos2(300., 150.)
    );
}

#[test]
fn connector_labels_and_ports_are_read_like_draw_io_does() {
    let s = page(
        r#"<mxCell id="a" vertex="1" parent="1"><mxGeometry width="100" height="40" as="geometry"/></mxCell>
        <mxCell id="b" vertex="1" parent="1"><mxGeometry x="300" width="100" height="40" as="geometry"/></mxCell>
        <mxCell id="e" edge="1" source="a" target="b" parent="1" style="exitX=1;exitY=0.25;entryX=0;entryY=0.25;"><mxGeometry relative="1" as="geometry"/></mxCell>
        <mxCell id="m" value="middle" style="edgeLabel;" vertex="1" parent="e"><mxGeometry x="0.2" y="7" relative="1" as="geometry"/></mxCell>
        <mxCell id="t" value="0..*" style="edgeLabel;" vertex="1" parent="e"><mxGeometry x="0.9" relative="1" as="geometry"/></mxCell>"#,
    );
    assert_eq!(s.nodes.len(), 2, "labels are not shapes");
    let l = &s.links[0];
    assert_eq!(
        (l.text.as_str(), l.end_labels[1].as_str()),
        ("middle", "0..*")
    );
    assert_eq!((l.font.size, l.font.bold), (11., false));
    let path = l.path(&s);
    assert!(path[0].distance(eframe::egui::pos2(100., 10.)) < 0.01);
    let at = l.label_point(&path);
    assert!(
        (at.x - 220.).abs() < 0.01 && (at.y - 3.).abs() < 0.01,
        "{at:?}"
    );
}

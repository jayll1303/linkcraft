//! Cloud services keep their identity through every way a diagram is saved,
//! and no vendor artwork ends up in what LinkCraft writes.

use eframe::egui::pos2;
use linkcraft::{
    cloud, drawio, export,
    mcp::{self, Json},
    mermaid,
    model::{Kind, Sheet},
};
use std::path::Path;

/// One page with every service that can be searched.
fn everything() -> Vec<Sheet> {
    cloud::services()
        .chunks(500)
        .enumerate()
        .map(|(page, part)| {
            let mut s = Sheet::blank(&format!("Page {page}"));
            for (i, service) in part.iter().enumerate() {
                let at = pos2((i % 25) as f32 * 160., (i / 25) as f32 * 120.);
                s.nodes.push(service.node(i as u64 + 2, at));
            }
            s
        })
        .collect()
}
fn call(name: &str, args: &str) -> Json {
    let request = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#
    );
    mcp::parse_json(&mcp::handle_rpc(&request).unwrap()).unwrap()
}

#[test]
fn every_service_survives_a_drawio_round_trip() {
    let pages = everything();
    let xml = drawio::encode(&pages);
    assert_eq!(drawio::decode(&xml).unwrap().pages, pages);

    // draw.io writes its own host when it saves; the icons must still be known.
    let saved = xml.replace("host=\"LinkCraft\"", "host=\"app.diagrams.net\"");
    let back = drawio::decode(&saved).unwrap();
    assert!(back.imported);
    for (a, b) in pages
        .iter()
        .flat_map(|p| &p.nodes)
        .zip(back.pages.iter().flat_map(|p| &p.nodes))
    {
        assert_eq!((&a.icon, a.kind, a.fill), (&b.icon, b.kind, b.fill));
        assert_eq!((&a.text, a.rect, a.below()), (&b.text, b.rect, b.below()));
    }
}

#[test]
fn icons_use_the_styles_draw_io_knows() {
    let xml = drawio::encode(&everything());
    for style in [
        "shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.lambda;",
        "shape=mxgraph.gcp2.hexIcon;prIcon=compute_engine;",
        "image;aspect=fixed;image=img/lib/azure2/compute/Virtual_Machine.svg;",
    ] {
        assert!(xml.contains(style), "{style}");
    }
}

#[test]
fn icons_of_draw_io_files_are_kept() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drawio-files");
    for (file, prefix) in [
        ("cloud-aws", "aws"),
        ("cloud-azure", "azure"),
        ("cloud-gcp", "gcp"),
    ] {
        let first = drawio::load(&dir.join(format!("{file}.drawio"))).unwrap();
        let icons: Vec<_> = first.pages[0]
            .nodes
            .iter()
            .filter(|n| n.is_icon())
            .collect();
        assert!(!icons.is_empty(), "{file}");
        assert!(icons.iter().all(|n| n.icon.starts_with(prefix)), "{file}");
        let again = drawio::decode(&drawio::encode(&first.pages)).unwrap();
        assert_eq!(again.pages, first.pages, "{file}");
    }
}

#[test]
fn a_service_is_drawn_as_a_tile_with_its_initials() {
    let mut s = Sheet::blank("P");
    s.nodes
        .push(cloud::find("aws/s3").unwrap().node(2, pos2(0., 0.)));
    let svg = export::svg(&s).unwrap();
    assert!(svg.contains(">S3</text>"), "{svg}");
    assert!(svg.contains("Simple Storage Service (S3)"));
    assert!(!svg.contains("<image") && !svg.contains("<path"));
}

#[test]
fn a_service_without_icons_falls_back_to_a_fitting_shape() {
    let mut s = Sheet::blank("P");
    s.nodes
        .push(cloud::find("aws/rds").unwrap().node(2, pos2(0., 0.)));
    let back = mermaid::decode(&mermaid::encode(&s)).unwrap();
    assert_eq!(back.nodes[0].kind, Kind::Store);
    assert_eq!(back.nodes[0].text, "RDS");
}

#[test]
fn agents_place_services_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cloud.drawio");
    let file = Json::Str(path.display().to_string()).stringify();
    let failed = |r: &Json| r.stringify().contains(r#""isError":true"#);

    let made = call(
        "create_diagram",
        &format!(
            r#"{{"path":{file},"nodes":[{{"id":2,"icon":"AWS Lambda","text":"Resize"}},{{"id":3,"kind":"process","text":"Keep"}}]}}"#
        ),
    );
    assert!(!failed(&made), "{}", made.stringify());
    call(
        "update_node",
        &format!(r#"{{"path":{file},"id":3,"icon":"gcp/cloud_storage"}}"#),
    );
    let s = &drawio::load(&path).unwrap().pages[0];
    let icons: Vec<_> = s.nodes.iter().map(|n| (&n.icon[..], &n.text[..])).collect();
    assert_eq!(
        icons,
        [("aws/lambda", "Resize"), ("gcp/cloud_storage", "Keep")]
    );
    let seen = call("inspect_diagram", &format!(r#"{{"path":{file}}}"#)).stringify();
    assert!(seen.contains("aws/lambda"), "{seen}");

    // Naming a shape takes the service away again.
    call(
        "update_node",
        &format!(r#"{{"path":{file},"id":3,"kind":"note"}}"#),
    );
    let s = &drawio::load(&path).unwrap().pages[0];
    assert_eq!((s.nodes[1].kind, s.nodes[1].is_icon()), (Kind::Note, false));

    // A wrong name changes nothing and says what would fit.
    let wrong = call(
        "add_nodes",
        &format!(r#"{{"path":{file},"nodes":[{{"icon":"cloud stor"}}]}}"#),
    );
    assert!(failed(&wrong));
    assert!(wrong.stringify().contains("gcp/cloud_storage"));
    assert_eq!(drawio::load(&path).unwrap().pages[0].nodes.len(), 2);
}

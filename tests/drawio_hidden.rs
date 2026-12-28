//! What the author of a draw.io file hid stays in the file, hidden, when an agent
//! tool or the command line edits it.

use linkcraft::{
    drawio,
    layout::Direction,
    mcp::{handle_rpc, layout_file},
};
use std::path::Path;

/// A hidden layer, a hidden shape in a visible group, and connectors to both.
const FILE: &str = r##"<mxfile host="app.diagrams.net"><diagram name="P" id="p"><mxGraphModel><root>
<mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="5" value="Drafts &amp; notes" visible="0" parent="0"/>
<mxCell id="a" value="Start" style="rounded=0;html=1;" vertex="1" parent="1"><mxGeometry x="40" y="40" width="120" height="60" as="geometry"/></mxCell>
<mxCell id="b" value="End" style="rounded=0;html=1;" vertex="1" parent="1"><mxGeometry x="340" y="40" width="120" height="60" as="geometry"/></mxCell>
<mxCell id="ab" style="edgeStyle=none;" edge="1" parent="1" source="a" target="b"><mxGeometry relative="1" as="geometry"/></mxCell>
<mxCell id="h" value="Hidden step" style="ellipse;html=1;" vertex="1" parent="5"><mxGeometry x="200" y="200" width="80" height="50" as="geometry"/></mxCell>
<mxCell id="ah" value="secret" style="html=1;" edge="1" parent="5" source="a" target="h"><mxGeometry relative="1" as="geometry"><Array as="points"><mxPoint x="100" y="225"/></Array></mxGeometry></mxCell>
<mxCell id="g" value="" style="group" vertex="1" parent="1"><mxGeometry x="100" y="300" width="200" height="100" as="geometry"/></mxCell>
<mxCell id="in" value="Seen" style="html=1;" vertex="1" parent="g"><mxGeometry x="10" y="10" width="60" height="30" as="geometry"/></mxCell>
<UserObject label="Budget" owner="x &lt; y" id="obj"><mxCell style="html=1;" vertex="1" visible="0" parent="g"><mxGeometry x="100" y="10" width="60" height="30" as="geometry"/></mxCell></UserObject>
</root></mxGraphModel></diagram></mxfile>"##;

fn call(tool: &str, path: &Path, args: &str) -> String {
    let path = path.display().to_string().replace('\\', "/");
    handle_rpc(&format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{{"path":"{path}"{args}}}}}}}"#
    ))
    .unwrap()
}

/// Start tag of the cell or object that has `text` in it.
fn tag<'a>(xml: &'a str, text: &str) -> &'a str {
    let at = xml
        .find(text)
        .unwrap_or_else(|| panic!("no {text} in {xml}"));
    let from = xml[..at].rfind('<').unwrap();
    &xml[from..at + xml[at..].find('>').unwrap() + 1]
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let from = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(&tag[from..from + tag[from..].find('"')?])
}

fn check(xml: &str) {
    let layer = tag(xml, "Drafts &amp; notes");
    assert_eq!(attr(layer, "visible"), Some("0"), "{layer}");
    assert_eq!(attr(layer, "parent"), Some("0"));
    let step = tag(xml, "Hidden step");
    assert_eq!(attr(step, "parent"), attr(layer, "id"));
    let line = tag(xml, "\"secret\"");
    assert_eq!(attr(line, "source"), attr(tag(xml, "\"Start\""), "id"));
    assert_eq!(attr(line, "target"), attr(step, "id"));
    assert!(xml.contains("<mxPoint x=\"100\" y=\"225\"/>"));
    let budget = tag(xml, "\"Budget\"");
    assert_eq!(attr(budget, "owner"), Some("x &lt; y"));
    let cell = &xml[xml.find(budget).unwrap() + budget.len()..];
    let cell = &cell[..cell.find("</UserObject>").unwrap()];
    assert_eq!(attr(cell, "visible"), Some("0"));
    // The group itself is not a shape here, so the place is that on the page.
    assert_eq!(
        (attr(cell, "x"), attr(cell, "y")),
        (Some("200"), Some("310"))
    );
    // Ids are unique, and nothing hidden is drawn.
    let doc = roxmltree::Document::parse(xml).unwrap();
    let mut ids: Vec<&str> = (doc.descendants())
        .filter(|n| !n.has_tag_name("diagram"))
        .filter_map(|n| n.attribute("id"))
        .collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count);
    let sheet = &drawio::decode(xml).unwrap().pages[0];
    let texts: Vec<&str> = sheet.nodes.iter().map(|n| n.text.as_str()).collect();
    assert!(!texts.contains(&"Hidden step") && !texts.contains(&"Budget"));
    assert!(texts.contains(&"Start"));
}

#[test]
fn hidden_content_stays_in_the_file_and_stays_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.drawio");
    std::fs::write(&path, FILE).unwrap();
    // Several saves in a row, each reading what the last one wrote.
    for k in 0..3 {
        let args = format!(r#","nodes":[{{"text":"New {k}"}}]"#);
        let reply = call("add_nodes", &path, &args);
        assert!(!reply.contains("\"isError\":true"), "{reply}");
        let xml = std::fs::read_to_string(&path).unwrap();
        check(&xml);
        assert!(xml.contains(&format!("New {k}")));
        assert_eq!(xml.matches("Hidden step").count(), 1);
    }
    layout_file(&path, &path, Direction::TopDown, None).unwrap();
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains("Hidden step") && xml.contains("Drafts &amp; notes"));
}

#[test]
fn a_hidden_connector_goes_with_the_shape_it_hangs_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.drawio");
    std::fs::write(&path, FILE).unwrap();
    let sheet = drawio::load(&path).unwrap().pages.remove(0);
    let start = sheet.nodes.iter().find(|n| n.text == "Start").unwrap().id;
    let reply = call("delete_items", &path, &format!(r#","ids":[{start}]"#));
    assert!(!reply.contains("\"isError\":true"), "{reply}");
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(!xml.contains("secret") && xml.contains("Hidden step"));
}

#[test]
fn a_page_of_hidden_shapes_opens_and_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.drawio");
    std::fs::write(&path, FILE).unwrap();
    let sheet = drawio::load(&path).unwrap().pages.remove(0);
    let ids: Vec<String> = sheet.nodes.iter().map(|n| n.id.to_string()).collect();
    let args = format!(r#","ids":[{}]"#, ids.join(","));
    let reply = call("delete_items", &path, &args);
    assert!(!reply.contains("\"isError\":true"), "{reply}");
    // Only hidden shapes are left, and an agent can go on from there.
    for _ in 0..2 {
        let xml = std::fs::read_to_string(&path).unwrap();
        assert!(xml.contains("Hidden step") && !xml.contains("\"Start\""));
        assert!(drawio::load(&path).unwrap().pages[0].nodes.is_empty());
        layout_file(&path, &path, Direction::TopDown, None).unwrap();
    }
    let reply = call("add_nodes", &path, r#","nodes":[{"text":"New"}]"#);
    assert!(!reply.contains("\"isError\":true"), "{reply}");
    let xml = std::fs::read_to_string(&path).unwrap();
    assert!(xml.contains("\"New\"") && xml.contains("Hidden step"));
    // The same next to an ordinary page.
    let hidden = r#"<diagram name="H"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0" visible="0"/><mxCell id="a" vertex="1" parent="1"><mxGeometry width="9" height="9"/></mxCell></root></mxGraphModel></diagram></mxfile>"#;
    let two = drawio::decode(&FILE.replace("</mxfile>", hidden)).unwrap();
    assert_eq!((two.pages.len(), two.pages[1].nodes.len()), (2, 0));
}

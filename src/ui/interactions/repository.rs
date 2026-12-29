//! A repository diagram that is open in the editor while a tool brings it up to date.
use super::*;
use linkcraft::{
    mcp::{handle_rpc_in, parse_json, Json},
    sandbox::Sandbox,
};

fn package(root: &Path, name: &str, deps: &str) {
    std::fs::create_dir_all(root.join(name)).unwrap();
    let text = format!("[package]\nname = \"{name}\"\n[dependencies]\n{deps}");
    std::fs::write(root.join(name).join("Cargo.toml"), text).unwrap();
}

fn field<'a>(json: &'a Json, key: &str) -> &'a Json {
    match json {
        Json::Obj(m) => &m[key],
        other => panic!("no {key} in {other:?}"),
    }
}

fn text(json: &Json) -> &str {
    match json {
        Json::Str(s) => s,
        other => panic!("{other:?}"),
    }
}

/// Preview and save the diagram `file` of `root` as an agent does.
fn update(root: &Path, file: &str) {
    let sandbox = Sandbox::with_roots(&[root.to_path_buf()]).unwrap();
    let call = |more: &str| -> Json {
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"diagram_repository","arguments":{{"repo":".","path":"{file}"{more}}}}}}}"#
        );
        let reply = parse_json(&handle_rpc_in(&line, &sandbox).unwrap()).unwrap();
        let Json::Arr(content) = field(field(&reply, "result"), "content") else {
            panic!("{reply:?}");
        };
        parse_json(text(field(&content[0], "text"))).unwrap()
    };
    let preview = call("");
    let id = text(field(&preview, "preview_id"));
    let saved = call(&format!(r#","write":true,"preview_id":"{id}""#));
    assert_eq!(text(field(&saved, "message")), "Saved.");
}

#[test]
fn an_open_diagram_shows_an_update_and_what_it_changed() {
    for file in ["a.drawio", "a.mmd"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        package(root, "app", "core = { path = \"../core\" }");
        package(root, "core", "");
        package(root, "old", "core = { path = \"../core\" }");
        update(root, file);
        let path = root.join(file);
        let before = root.join(format!("before-{file}"));
        std::fs::copy(&path, &before).unwrap();

        let mut w = Window::new(1310., 752.);
        w.e.open(path);
        w.frame(vec![]);
        let place = |w: &Window, text: &str| {
            let found = w.e.sheet().nodes.iter().find(|n| n.text == text);
            found.map(|n| n.rect)
        };
        let (app, core) = (place(&w, "app"), place(&w, "core"));
        assert!(app.is_some() && place(&w, "old").is_some());

        std::fs::remove_dir_all(root.join("old")).unwrap();
        package(root, "extra", "");
        update(root, file);
        let ctx = w.ctx.clone();
        assert!(w.e.reload_from_disk(&ctx, true));
        w.frame(vec![]);
        assert_eq!((place(&w, "app"), place(&w, "core")), (app, core));
        assert!(place(&w, "extra").is_some() && place(&w, "old").is_none());

        w.e.compare_file(&ctx, &before);
        let marks = w.e.compare.as_ref().unwrap().marks().unwrap();
        assert_eq!(marks.node_marks.len(), 1, "{file}: only the new box");
        assert!(marks.link_marks.is_empty());
        let gone: Vec<&str> = marks.ghost_nodes.iter().map(|n| &n.text[..]).collect();
        assert_eq!((gone, marks.ghost_links.len()), (vec!["old"], 1));
    }
}

#[test]
fn boxes_with_equal_names_are_no_difference() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["a", "b", "c"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
        let text = "[package]\nname = \"same\"\n";
        std::fs::write(root.join(folder).join("Cargo.toml"), text).unwrap();
    }
    update(root, "a.drawio");
    let path = root.join("a.drawio");
    // As in files written before every box had its own key.
    let mut pages = drawio::load(&path).unwrap().pages;
    for n in &mut pages[0].nodes {
        n.key = "same".into();
    }
    std::fs::write(&path, drawio::encode(&pages)).unwrap();
    let mut w = Window::new(1310., 752.);
    w.e.open(path.clone());
    w.frame(vec![]);
    let ctx = w.ctx.clone();
    w.e.compare_file(&ctx, &path);
    let marks = w.e.compare.as_ref().unwrap().marks().unwrap();
    assert!(marks.node_marks.is_empty() && marks.ghost_nodes.is_empty());
}

//! Comparing diagrams that were drawn from a repository.

use linkcraft::{
    diff::{diff, MatchedBy},
    drawio,
    mcp::{handle_rpc_in, parse_json, Json},
    mermaid,
    model::{Node, Sheet},
    repo::{Detail, Options, Part, Plan, Request},
    sandbox::Sandbox,
};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Packages with the same name in two languages, and three circles of modules.
fn repository(root: &Path) {
    put(root, "a/Cargo.toml", "[package]\nname = \"same\"\n");
    let web = "{\"name\":\"same\",\"scripts\":{},\"dependencies\":{\"pg\":\"1\"}}";
    put(root, "b/package.json", web);
    put(root, "c/package.json", "{\"name\":\"đồ\",\"scripts\":{}}");
    put(root, "m/Cargo.toml", "[package]\nname = \"m\"\n");
    put(root, "m/src/lib.rs", "");
    for (one, two) in [("a", "b"), ("c", "d"), ("e", "f")] {
        put(
            root,
            &format!("m/src/{one}.rs"),
            &format!("use crate::{two};"),
        );
        put(
            root,
            &format!("m/src/{two}.rs"),
            &format!("use crate::{one};"),
        );
    }
}

fn draw(root: &Path, file: PathBuf, modules: bool) -> PathBuf {
    let mut options = Options::default();
    if modules {
        options.detail = Some(Detail::Modules);
        options.part = Some(Part {
            only: vec!["m".into()],
            ..Part::default()
        });
    }
    let plan = Plan::new(Request {
        root: root.into(),
        output: file.clone(),
        options,
        ..Request::default()
    });
    plan.unwrap().write().unwrap();
    file
}

fn load(file: &Path) -> Sheet {
    if file.extension().unwrap() == "mmd" {
        mermaid::decode(&fs::read_to_string(file).unwrap()).unwrap()
    } else {
        drawio::load(file).unwrap().pages.remove(0)
    }
}

fn save(file: &Path, sheet: &Sheet) {
    fs::write(file, drawio::encode(std::slice::from_ref(sheet))).unwrap();
}

/// Is there no difference, by the command (which the GitHub action runs) and by the tool?
fn is_same(dir: &Path, old: &Path, new: &Path) -> bool {
    let command = Command::new(env!("CARGO_BIN_EXE_linkcraft"))
        .arg("diff")
        .args([old, new])
        .arg("--json")
        .output()
        .unwrap();
    let command = parse_json(&String::from_utf8(command.stdout).unwrap()).unwrap();
    let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_string();
    let line = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"diff_diagrams","arguments":{{"old_path":"{}","new_path":"{}"}}}}}}"#,
        name(old),
        name(new)
    );
    let sandbox = Sandbox::with_roots(&[dir.to_path_buf()]).unwrap();
    let reply = parse_json(&handle_rpc_in(&line, &sandbox).unwrap()).unwrap();
    let Json::Arr(content) = field(field(&reply, "result"), "content") else {
        panic!("{reply:?}");
    };
    let Json::Str(tool) = field(&content[0], "text") else {
        panic!("{reply:?}");
    };
    let tool = parse_json(tool).unwrap();
    let [a, b] = [&command, &tool].map(|r| {
        let Json::Bool(same) = field(r, "identical") else {
            panic!("{r:?}");
        };
        *same
    });
    assert_eq!(a, b);
    a
}

fn field<'a>(json: &'a Json, key: &str) -> &'a Json {
    match json {
        Json::Obj(m) => m.get(key).unwrap_or(&Json::Null),
        _ => &Json::Null,
    }
}

#[test]
fn a_file_is_the_same_as_itself() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    repository(&root);
    for file in ["d.drawio", "d.mmd"] {
        for modules in [false, true] {
            let file = dir.path().join(format!("{modules}-{file}"));
            draw(&root, file.clone(), modules);
            let sheet = load(&file);
            let keys: BTreeSet<&String> = sheet.nodes.iter().map(|n| &n.key).collect();
            assert_eq!(keys.len(), sheet.nodes.len(), "every box has its own key");
            assert!(!keys.contains(&String::new()));
            assert!(is_same(dir.path(), &file, &file), "{file:?}");

            // An update does not change the keys, also when names come before others.
            let key = |s: &Sheet, mark: &str| {
                let node = s.nodes.iter().find(|n| n.mark == mark);
                node.unwrap_or_else(|| panic!("{mark}")).key.clone()
            };
            let new = ["0/Cargo.toml", "m/src/aa.rs"].map(|f| root.join(f));
            put(&root, "0/Cargo.toml", "[package]\nname = \"same\"\n");
            put(&root, "m/src/aa.rs", "");
            draw(&root, file.clone(), modules);
            let after = load(&file);
            assert_eq!(after.nodes.len(), sheet.nodes.len() + 1);
            for n in &sheet.nodes {
                assert_eq!(key(&after, &n.mark), n.key);
            }
            for file in new {
                fs::remove_file(file).unwrap();
            }
        }
    }
}

#[test]
fn files_with_equal_keys_are_compared_by_what_boxes_stand_for() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    repository(&root);
    let old = draw(&root, dir.path().join("old.drawio"), true);
    let mut sheet = load(&old);
    // As they were written before every box had its own key.
    for n in &mut sheet.nodes {
        n.key = n.text.replace(' ', "_");
    }
    // Copies of a box, one of them with another text.
    let group = sheet.nodes.iter().find(|n| n.text == "use each other");
    let copy = group.unwrap().clone();
    for i in 0..2 {
        let id = sheet.next();
        sheet.nodes.push(Node { id, ..copy.clone() });
        sheet.nodes.last_mut().unwrap().text += &"!".repeat(i);
    }
    save(&old, &sheet);
    assert!(is_same(dir.path(), &old, &old));

    // The order in the file and the cells say nothing.
    let mut other = sheet.clone();
    other.nodes.truncate(sheet.nodes.len() - 2);
    let first = Sheet {
        nodes: other.nodes.clone(),
        ..sheet.clone()
    };
    let far = other.next();
    for n in &mut other.nodes {
        n.id = 2 * far - n.id;
        n.parent = n.parent.map(|p| 2 * far - p);
    }
    for l in &mut other.links {
        (l.from, l.to) = (2 * far - l.from, 2 * far - l.to);
    }
    let d = diff(&first, &other);
    assert!(d.is_empty(), "{d:?}");
    // A real change is still one, on the right box.
    let group = |n: &&mut Node| n.text == "use each other";
    let changed = other.nodes.iter_mut().filter(group).nth(1).unwrap();
    changed.fill = 0x123456;
    let (id, mark) = (changed.id, changed.mark.clone());
    let d = diff(&first, &other);
    assert_eq!(d.changed_nodes.len(), 1, "{d:?}");
    let change = &d.changed_nodes[0];
    assert_eq!((change.new, change.matched_by), (id, MatchedBy::Mark));
    assert_eq!(first.node(change.old).unwrap().mark, mark);
    assert!(d.added_nodes.is_empty() && d.removed_nodes.is_empty());
    assert!(d.added_links.is_empty() && d.removed_links.is_empty());
}

#[test]
fn diagrams_without_marks_are_compared_as_before() {
    let mut old = Sheet::demo();
    for n in &mut old.nodes {
        (n.key, n.text) = ("same".into(), "same".into());
    }
    let d = diff(&old, &old.clone());
    assert_eq!(d.added_nodes.len(), old.nodes.len());
    assert_eq!(d.removed_nodes.len(), old.nodes.len());
}

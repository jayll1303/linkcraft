//! Agents draw a repository with the tool `diagram_repository`.

use linkcraft::{
    mcp::{handle_rpc_in, parse_json, Json},
    sandbox::Sandbox,
};
use std::{fs, path::Path};

fn package(root: &Path, name: &str, deps: &str) {
    fs::create_dir_all(root.join(name)).unwrap();
    let text = format!("[package]\nname = \"{name}\"\n[dependencies]\n{deps}");
    fs::write(root.join(name).join("Cargo.toml"), text).unwrap();
}

/// Call the tool from a server that may only use `root`.
fn call(root: &Path, args: &str) -> Result<Json, String> {
    let sandbox = Sandbox::with_roots(&[root.to_path_buf()]).unwrap();
    let line = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"diagram_repository","arguments":{{{args}}}}}}}"#
    );
    let reply = parse_json(&handle_rpc_in(&line, &sandbox).unwrap()).unwrap();
    let result = field(&reply, "result");
    let Json::Arr(content) = field(result, "content") else {
        panic!("{reply:?}");
    };
    let text = text(field(&content[0], "text"));
    if field(result, "isError") == &Json::Bool(true) {
        return Err(text);
    }
    Ok(parse_json(&text).unwrap())
}

fn field<'a>(json: &'a Json, key: &str) -> &'a Json {
    match json {
        Json::Obj(m) => m.get(key).unwrap_or(&Json::Null),
        _ => &Json::Null,
    }
}

fn text(json: &Json) -> String {
    match json {
        Json::Str(s) => s.clone(),
        other => panic!("{other:?}"),
    }
}

fn texts(json: &Json) -> Vec<String> {
    match json {
        Json::Arr(all) => all.iter().map(text).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_change_is_shown_first_and_then_saved() {
    for file in ["a.drawio", "a.mmd"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        package(root, "app", "core = { path = \"../core\" }");
        package(root, "core", "");
        let args = format!(r#""repo":".","path":"{file}""#);
        let first = call(root, &args).unwrap();
        assert_eq!(field(&first, "written"), &Json::Bool(false));
        assert_eq!(
            texts(field(&first, "added")),
            ["box app", "box core", "arrow app -> core"]
        );
        assert!(!root.join(file).exists());

        // Without the preview, or with an old one, only a new preview comes back.
        let old = text(field(&first, "preview_id"));
        package(root, "extra", "");
        for id in ["", &format!(r#","preview_id":"{old}""#)] {
            let again = call(root, &format!(r#"{args},"write":true{id}"#)).unwrap();
            assert_eq!(field(&again, "written"), &Json::Bool(false));
            assert_ne!(text(field(&again, "preview_id")), old);
            assert!(!root.join(file).exists());
        }
        let save = || {
            let id = text(field(&call(root, &args).unwrap(), "preview_id"));
            call(root, &format!(r#"{args},"write":true,"preview_id":"{id}""#)).unwrap()
        };
        assert_eq!(field(&save(), "written"), &Json::Bool(true));
        let same = call(root, &args).unwrap();
        assert_eq!(text(field(&same, "message")), "The diagram is up to date.");
        assert_eq!(field(&same, "preview_id"), &Json::Null);

        fs::remove_dir_all(root.join("extra")).unwrap();
        assert_eq!(texts(field(&save(), "removed")), ["box extra"]);
    }
}

#[test]
fn both_paths_stay_in_the_allowed_folder() {
    let outside = tempfile::tempdir().unwrap();
    package(outside.path(), "secret", "");
    let dir = tempfile::tempdir().unwrap();
    package(dir.path(), "app", "");
    let far = outside.path().display().to_string().replace('\\', "/");
    for args in [
        format!(r#""repo":"{far}","path":"a.mmd""#),
        format!(r#""repo":".","path":"{far}/a.mmd""#),
        r#""repo":"..","path":"a.mmd""#.to_string(),
        r#""repo":".","path":"../a.mmd""#.to_string(),
    ] {
        let e = call(dir.path(), &args).unwrap_err();
        assert!(e.contains("outside the allowed root"), "{e}");
    }
    // Neither do the folders of the part.
    let e = call(dir.path(), r#""repo":".","path":"a.mmd","only":["../x"]"#);
    assert!(e.unwrap_err().contains("written from its root"));
}

#[test]
fn wrong_arguments_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    package(dir.path(), "app", "");
    for (args, part) in [
        (r#""path":"a.mmd""#, "Missing 'repo'"),
        (r#""repo":".""#, "Missing 'path'"),
        (r#""repo":".","path":"a.txt""#, "must be a .drawio or .mmd"),
        (r#""repo":".","path":"a.mmd","only":"x""#, "'only' must be"),
        (
            r#""repo":".","path":"a.mmd","write":"yes""#,
            "'write' must be",
        ),
        (
            r#""repo":".","path":"a.mmd","detail":"all""#,
            "Unknown detail",
        ),
        (r#""repo":".","path":"a.mmd","rename":["x"]"#, "<old>=<new>"),
    ] {
        let e = call(dir.path(), args).unwrap_err();
        assert!(e.contains(part), "{e}");
    }
}

#[test]
fn the_bundle_names_every_tool() {
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let reply = parse_json(&handle_rpc_in(list, &Sandbox::open()).unwrap()).unwrap();
    let bundle = parse_json(include_str!("../mcpb/manifest.json")).unwrap();
    let names = |tools: &Json| {
        let Json::Arr(tools) = tools else {
            panic!("{tools:?}")
        };
        let mut names: Vec<String> = tools.iter().map(|t| text(field(t, "name"))).collect();
        names.sort();
        names
    };
    assert_eq!(
        names(field(field(&reply, "result"), "tools")),
        names(field(&bundle, "tools"))
    );
}

#[test]
fn a_file_that_can_only_be_read_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    package(dir.path(), "app", "");
    for name in ["a.d2", "a.puml", "a.vsdx"] {
        let file = dir.path().join(name);
        fs::write(&file, "a -> b").unwrap();
        let args = format!(r#""repo":".","path":"{name}","write":true"#);
        let e = call(dir.path(), &args).unwrap_err();
        assert!(e.contains("must be a .drawio or .mmd"), "{e}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "a -> b");
    }
}

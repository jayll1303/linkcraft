//! Agents draw a repository with the tool `diagram_repository`.

use linkcraft::{
    drawio,
    mcp::{handle_rpc_in, parse_json, Json},
    repo::{Plan, Request},
    repo_marks::Record,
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

/// A repository `work/repo` with one package, and packages beside `work`.
fn with_neighbours() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work/repo");
    package(&root, "app", "");
    package(
        dir.path(),
        "outside",
        "private = { path = \"../private\" }\nrusqlite = \"1\"\n",
    );
    package(dir.path(), "private", "");
    fs::write(
        dir.path().join("outside/package.json"),
        "{\"name\":\"outside\",\"scripts\":{},\"dependencies\":{\"pg\":\"1\"}}",
    )
    .unwrap();
    fs::create_dir(dir.path().join("outside/src")).unwrap();
    fs::write(dir.path().join("outside/src/hidden.rs"), "").unwrap();
    dir
}

/// A diagram file with this record, whose one box has the first `mark` of it.
fn with_record(root: &Path, file: &str, lines: &[String]) {
    let mark = lines.iter().find_map(|l| l.strip_prefix("box "));
    let mark = mark.map_or("cargo:app#app", |m| m.split(' ').next().unwrap());
    let text = if file.ends_with("mmd") {
        let lines: String = lines.iter().map(|l| format!("%% @repo {l}\n")).collect();
        format!("flowchart TD\n    x[\"x\"]\n{lines}")
    } else {
        // As LinkCraft writes it, with another record in place of its own.
        let plan = Plan::new(Request {
            root: root.join("repo"),
            output: root.join(file),
            ..Request::default()
        });
        plan.unwrap().write().unwrap();
        let mut doc = drawio::load(&root.join(file)).unwrap();
        doc.pages[0].nodes[0].mark = mark.into();
        let mut record = Record::default();
        for line in lines {
            let mut words = line.split(' ').map(|w| w.replace("%20", " "));
            let word = words.next().unwrap();
            let mut next = || words.next().unwrap();
            match &word[..] {
                "view" => record.view = next(),
                "only" => record.only.push(next()),
                "exclude" => record.exclude.push(next()),
                "box" => {
                    let key = next();
                    record.boxes.insert(key, words.next());
                }
                _ => {
                    record.arrows.insert((next(), next()));
                }
            }
        }
        doc.pages[0].repo = Some(Box::new(record));
        drawio::encode(&doc.pages)
    };
    fs::write(root.join(file), text).unwrap();
}

#[test]
fn a_diagram_cannot_name_folders_outside_the_repository() {
    let dir = with_neighbours();
    let work = dir.path().join("work");
    let there = dir.path().join("outside").display().to_string();
    let slashes = there.replace('\\', "/");
    let mut folders = vec![
        "../../outside".to_string(),
        "../../nothing-here".into(),
        "app/../../../outside".into(),
        "/outside".into(),
        "//host/share".into(),
        "\\\\host\\share".into(),
        "..\\..\\outside".into(),
        "C:/Windows".into(),
        "app/C:/Windows".into(),
        ".. /outside".into(),
    ];
    folders.extend([there, slashes]);
    for file in ["d.mmd", "d.drawio"] {
        for folder in &folders {
            let f = folder.replace(' ', "%20");
            let packages = "view packages".to_string();
            let records = [
                vec![packages.clone(), format!("box cargo:{f}#x")],
                vec![packages.clone(), format!("box npm:{f}#x")],
                vec![packages.clone(), format!("box rust:{f}#x")],
                vec![packages.clone(), format!("box area:{f}#x")],
                vec![packages.clone(), format!("box cargo:app#app folder:{f}#x")],
                vec![packages.clone(), format!("arrow cargo:app#app cargo:{f}#x")],
                vec![packages.clone(), format!("only {f}")],
                vec![packages.clone(), format!("exclude {f}")],
                vec![format!("view folders:{f}")],
                vec![format!("view modules:{f}#x"), "box rust:app/src/a#a".into()],
            ];
            for mut lines in records {
                let _ = fs::remove_file(work.join(file));
                with_record(&work, file, &lines);
                if file == "d.mmd" {
                    // The text also says which of its boxes the entry is about.
                    for l in &mut lines {
                        *l = l.replacen("box ", "box x ", 1);
                    }
                    with_record(&work, file, &lines);
                }
                let before = fs::read(work.join(file)).unwrap();
                let by_tool = call(&work, &format!(r#""repo":"repo","path":"{file}""#));
                let by_command = Plan::new(Request {
                    root: work.join("repo"),
                    output: work.join(file),
                    ..Request::default()
                });
                // The same words whether or not anything is there.
                for e in [by_tool.unwrap_err(), by_command.err().unwrap()] {
                    let wanted = format!(
                        "The diagram names the folder '{folder}', which is not a plain folder \
                         inside the repository or is reached through a link. It was not read. \
                         Nothing was written."
                    );
                    assert_eq!(e, wanted, "{file} {lines:?}");
                }
                assert_eq!(fs::read(work.join(file)).unwrap(), before);
            }
        }
    }
}

#[test]
fn marks_that_are_taken_up_again_stay_in_the_repository_too() {
    let dir = with_neighbours();
    let work = dir.path().join("work");
    with_record(&work, "d.drawio", &["box cargo:../../outside#x".into()]);
    let mut doc = drawio::load(&work.join("d.drawio")).unwrap();
    doc.pages[0].repo = None;
    fs::write(work.join("d.drawio"), drawio::encode(&doc.pages)).unwrap();
    let e = call(&work, r#""repo":"repo","path":"d.drawio","adopt":true"#).unwrap_err();
    assert!(
        e.contains("not a plain folder inside the repository"),
        "{e}"
    );
}

/// Let `link` lead to the folder `to`.
fn lead(link: &Path, to: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, link).unwrap();
    // A junction needs no rights that a user does not have.
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("cmd");
        let link = link.display().to_string().replace('/', "\\");
        let made = c.args(["/C", "mklink", "/J"]).arg(link).arg(to).output();
        assert!(made.unwrap().status.success());
    }
}

#[test]
fn a_link_in_the_place_of_a_folder_is_not_followed() {
    for file in ["d.mmd", "d.drawio"] {
        for (folder, to) in [
            ("libs", "outside"),
            ("libs/core", "outside"),
            ("libs", "gone"),
        ] {
            let dir = with_neighbours();
            let work = dir.path().join("work");
            let repo = work.join("repo");
            package(&repo, "libs/core", "");
            fs::create_dir(dir.path().join("gone")).unwrap();
            let plan = Plan::new(Request {
                root: repo.clone(),
                output: work.join(file),
                ..Request::default()
            });
            plan.unwrap().write().unwrap();
            let before = fs::read(work.join(file)).unwrap();
            fs::remove_dir_all(repo.join("libs")).unwrap();
            if folder != "libs" {
                fs::create_dir(repo.join("libs")).unwrap();
            }
            lead(&repo.join(folder), &dir.path().join(to));
            if to == "gone" {
                fs::remove_dir(dir.path().join(to)).unwrap();
            } else {
                package(dir.path(), "outside/core", "");
            }
            let e = call(&work, &format!(r#""repo":"repo","path":"{file}""#)).unwrap_err();
            assert!(
                e.contains("'libs/core'") && e.contains("through a link"),
                "{e}"
            );
            assert_eq!(fs::read(work.join(file)).unwrap(), before);
        }
    }
}

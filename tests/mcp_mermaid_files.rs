//! Agent tools and the command line edit `.mmd` files in place, as Mermaid.

use linkcraft::mcp::{export_file, handle_rpc, layout_file, parse_json, Json};
use std::path::{Path, PathBuf};

const FLOW: &str = "%% owner: platform team
flowchart LR
    A[Start] --> B{Ready?}   %% gate

    B -->|yes| C[Ship]
    click A \"https://example.com\"
";

fn file(dir: &tempfile::TempDir, name: &str, text: &str) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// Run a tool; `Err` holds the message of a failed call.
fn call(tool: &str, path: &Path, args: &str) -> Result<Json, String> {
    let path = path.display().to_string().replace('\\', "/");
    let line = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{{"path":"{path}"{args}}}}}}}"#
    );
    let reply = parse_json(&handle_rpc(&line).unwrap()).unwrap();
    let result = field(&reply, "result");
    let Json::Arr(content) = field(result, "content") else {
        panic!("{reply:?}");
    };
    let Json::Str(text) = field(&content[0], "text") else {
        panic!("{reply:?}");
    };
    if field(result, "isError") == &Json::Bool(true) {
        return Err(text.clone());
    }
    Ok(parse_json(text).unwrap())
}

fn field<'a>(json: &'a Json, key: &str) -> &'a Json {
    match json {
        Json::Obj(m) => m.get(key).unwrap_or(&Json::Null),
        _ => &Json::Null,
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// Id of the shape with this text, as `inspect_diagram` reports it.
fn id_of(path: &Path, text: &str) -> f64 {
    let doc = call("inspect_diagram", path, "").unwrap();
    let Json::Arr(pages) = field(&doc, "pages") else {
        panic!("{doc:?}");
    };
    let Json::Arr(nodes) = field(&pages[0], "nodes") else {
        panic!("{doc:?}");
    };
    let node = nodes
        .iter()
        .find(|n| field(n, "text") == &Json::Str(text.into()));
    match node.map(|n| field(n, "id")) {
        Some(Json::Num(id)) => *id,
        _ => panic!("no shape '{text}' in {doc:?}"),
    }
}

#[test]
fn update_node_changes_one_line_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, "flow.mmd", FLOW);
    let id = id_of(&path, "Ship");
    call(
        "update_node",
        &path,
        &format!(r#","id":{id},"text":"Deploy""#),
    )
    .unwrap();
    assert_eq!(read(&path), FLOW.replace("C[Ship]", "C[Deploy]"));
}

#[test]
fn returned_ids_name_the_new_items_in_the_saved_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, "flow.mmd", FLOW);
    let made = call("add_nodes", &path, r#","nodes":[{"text":"Archive"}]"#).unwrap();
    let new = id_of(&path, "Archive");
    assert_eq!(field(&made, "node_ids"), &Json::Arr(vec![Json::Num(new)]));

    let ship = id_of(&path, "Ship");
    let links = format!(r#","links":[{{"from":{ship},"to":{new}}}]"#);
    call("add_links", &path, &links).unwrap();
    let text = read(&path);
    let kept: Vec<&str> = text.lines().filter(|l| FLOW.contains(l)).collect();
    assert_eq!(kept.join("\n") + "\n", FLOW, "old lines stay in place");
    assert!(!text.contains("@pos"), "nobody chose a position:\n{text}");

    let ids = format!(
        r#","ids":[{},{}],"label":"Release""#,
        id_of(&path, "Ship"),
        new
    );
    let group = call("group_nodes", &path, &ids).unwrap();
    assert_eq!(
        field(&group, "group_id"),
        &Json::Num(id_of(&path, "Release"))
    );
}

#[test]
fn deleting_and_layout_keep_the_rest_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, "flow.mmd", FLOW);
    let id = id_of(&path, "Ship");
    call("delete_items", &path, &format!(r#","ids":[{id}]"#)).unwrap();
    assert_eq!(read(&path), FLOW.replace("    B -->|yes| C[Ship]\n", ""));

    let path = file(&dir, "other.mmd", FLOW);
    call("auto_layout", &path, r#","direction":"td""#).unwrap();
    let text = read(&path);
    assert!(text.starts_with(FLOW), "{text}");
    assert_eq!(text.matches("@pos").count(), 3);
}

#[test]
fn an_edit_the_diagram_type_cannot_hold_leaves_the_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let er = "erDiagram\n    A ||--o{ B : has\n";
    let path = file(&dir, "data.mmd", er);
    let ids = format!(r#","ids":[{},{}]"#, id_of(&path, "A"), id_of(&path, "B"));
    let err = call("group_nodes", &path, &ids).unwrap_err();
    assert!(err.contains("cannot be written"), "{err}");
    assert_eq!(read(&path), er);
}

#[test]
fn from_mermaid_and_export_keep_the_given_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.mmd");
    let source = Json::Str(FLOW.into()).stringify();
    call("from_mermaid", &path, &format!(r#","mermaid":{source}"#)).unwrap();
    assert_eq!(read(&path), FLOW);

    let copy = dir.path().join("copy.mmd");
    export_file(&path, &copy, None).unwrap();
    assert_eq!(read(&copy), FLOW);
    let text = call("to_mermaid", &path, "").unwrap();
    assert_eq!(field(&text, "mermaid"), &Json::Str(FLOW.into()));
}

#[test]
fn new_files_and_layout_output_are_written_as_mermaid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("made.mmd");
    let nodes = r#","nodes":[{"text":"One"},{"text":"Two"}]"#;
    call("create_diagram", &path, nodes).unwrap();
    assert!(read(&path).starts_with("flowchart "), "{}", read(&path));
    id_of(&path, "Two");

    let drawio = dir.path().join("made.drawio");
    export_file(&path, &drawio, None).unwrap();
    let out = dir.path().join("laid-out.mmd");
    layout_file(&drawio, &out, linkcraft::layout::Direction::LeftRight, None).unwrap();
    assert!(read(&out).starts_with("flowchart "), "{}", read(&out));
}

const CALLS: &str = "sequenceDiagram
    %% people first
    participant A as Ann

    A->>+B: Ask   %% politely
    B-->>-A: Answer
";

#[test]
fn sequence_files_are_edited_line_by_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, "calls.mmd", CALLS);
    let ann = id_of(&path, "Ann");
    call(
        "update_node",
        &path,
        &format!(r#","id":{ann},"text":"Anna""#),
    )
    .unwrap();
    assert_eq!(read(&path), CALLS.replace("as Ann", "as Anna"));

    let path = file(&dir, "more.mmd", CALLS);
    let (a, b) = (id_of(&path, "Ann"), id_of(&path, "B"));
    let args = format!(r#","links":[{{"from":{b},"to":{a},"text":"Bye"}}]"#);
    let made = call("add_links", &path, &args).unwrap();
    assert_eq!(read(&path), format!("{CALLS}    B->>A: Bye\n"));
    let Json::Arr(ids) = field(&made, "link_ids") else {
        panic!("{made:?}");
    };
    let Json::Num(id) = ids[0] else { panic!() };
    call("delete_items", &path, &format!(r#","ids":[{id}]"#)).unwrap();
    assert_eq!(read(&path), CALLS);
    let text = call("to_mermaid", &path, "").unwrap();
    assert_eq!(field(&text, "mermaid"), &Json::Str(CALLS.into()));

    // It is laid out like this whenever it is read.
    call("auto_layout", &path, "").unwrap();
    assert_eq!(read(&path), CALLS);
    call(
        "add_nodes",
        &path,
        r#","nodes":[{"kind":"participant","text":"Carl","x":900,"y":100}]"#,
    )
    .unwrap();
    assert!(
        read(&path).contains("participant Carl\n"),
        "{}",
        read(&path)
    );
    let saved = read(&path);
    assert!(saved.contains("%% @type sequence"));
    call(
        "from_mermaid",
        &path,
        r#","mermaid":"sequenceDiagram\n  X->>Y: hi""#,
    )
    .unwrap();
    assert_ne!(read(&path), saved);
    assert!(read(&path).starts_with("sequenceDiagram\n  X->>Y: hi"));
}

#[test]
fn a_sequence_file_refuses_what_it_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, "calls.mmd", CALLS);
    let ids = format!(r#","ids":[{},{}]"#, id_of(&path, "Ann"), id_of(&path, "B"));
    let edits = [
        (
            "add_nodes",
            r#","nodes":[{"icon":"AWS Lambda"}]"#.to_string(),
        ),
        (
            "add_nodes",
            r#","nodes":[{"kind":"process","text":"Box"}]"#.to_string(),
        ),
        ("group_nodes", ids),
    ];
    for (tool, args) in edits {
        let err = call(tool, &path, &args).unwrap_err();
        assert!(
            err.contains("cannot be written as a Mermaid sequence"),
            "{err}"
        );
        assert_eq!(read(&path), CALLS, "{tool}");
    }
    let bad = file(
        &dir,
        "bad.mmd",
        "sequenceDiagram\n  autonumber\n  A->>B: hi\n",
    );
    let err = call("add_links", &bad, r#","links":[]"#).unwrap_err();
    assert!(
        err.contains("Line 2") && err.contains("autonumber"),
        "{err}"
    );
    assert!(read(&bad).contains("autonumber"));
}

#[test]
fn a_cloud_service_in_a_file_keeps_its_identity() {
    let dir = tempfile::tempdir().unwrap();
    let path = file(&dir, "flow.mmd", FLOW);
    call(
        "add_nodes",
        &path,
        r#","nodes":[{"icon":"AWS Lambda","text":"Resize"}]"#,
    )
    .unwrap();
    let text = read(&path);
    let kept: Vec<&str> = text.lines().filter(|l| FLOW.contains(l)).collect();
    assert_eq!(kept.join("\n") + "\n", FLOW);
    assert!(text.contains("%% @icon Resize aws/lambda"), "{text}");
    let seen = call("inspect_diagram", &path, "").unwrap().stringify();
    assert!(seen.contains(r#""icon":"aws/lambda""#), "{seen}");
}

#[test]
fn accents_dashes_and_links_the_canvas_hides_survive_edits() {
    let dir = tempfile::tempdir().unwrap();
    let src = "flowchart LR
    api-gw[Gateway]:::hot ==> auth-svc[Auth]
    auth-svc --> auth-svc
    auth-svc ~~~ db[(DB)]
    api-gw & auth-svc ---> db
    classDef hot fill:#f00
";
    let path = file(&dir, "flow.mmd", src);
    let ids = format!(
        r#","ids":[{},{}]"#,
        id_of(&path, "Gateway"),
        id_of(&path, "Auth")
    );
    call("group_nodes", &path, &ids).unwrap();
    let text = read(&path);
    for l in src.lines() {
        assert!(text.lines().any(|t| t == l), "lost {l:?}\n{text}");
    }

    let path = file(&dir, "icon.mmd", src);
    let id = id_of(&path, "Auth");
    call(
        "update_node",
        &path,
        &format!(r#","id":{id},"icon":"AWS Lambda""#),
    )
    .unwrap();
    let text = read(&path);
    for l in src.lines().skip(2) {
        assert!(text.lines().any(|t| t == l), "lost {l:?}\n{text}");
    }
    assert!(text.contains("%% @icon auth-svc aws/lambda"), "{text}");
    assert!(!text.contains("@pos"), "{text}");
}

#[test]
fn a_sequence_file_with_a_byte_order_mark_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let src = "\u{feff}sequenceDiagram\r\n  A->>B: hi\r\n";
    let path = file(&dir, "bom.mmd", src);
    let id = id_of(&path, "A");
    call("update_node", &path, &format!(r#","id":{id},"text":"Ann""#)).unwrap();
    let text = read(&path);
    assert!(text.starts_with("\u{feff}sequenceDiagram\r\n"), "{text:?}");
    assert!(
        text.contains("Ann") && text.contains("A->>B: hi"),
        "{text:?}"
    );
}

#[test]
fn an_edit_that_would_lose_something_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    // One id for two edges, of which only one goes.
    let src = "flowchart LR\n  A[One] e1@--> B[Two] & C[Three]\n  A ~~~ C\n";
    let path = file(&dir, "ids.mmd", src);
    let link = linkcraft::mermaid::decode(src).unwrap().links[0].id;
    let told = call("delete_items", &path, &format!(r#","ids":[{link}]"#)).unwrap_err();
    assert!(told.contains("e1@"), "{told}");
    assert!(told.contains("The file was not changed"), "{told}");
    assert_eq!(read(&path), src);

    let src = "erDiagram\n  \"LINE ITEM\" ||--|| B : is\n";
    let path = file(&dir, "er.mmd", src);
    let id = id_of(&path, "LINE ITEM");
    let told = call("update_node", &path, &format!(r#","id":{id},"color":2"#)).unwrap_err();
    assert!(
        told.contains("LINE ITEM") && told.contains("quotes"),
        "{told}"
    );
    assert_eq!(read(&path), src);
}

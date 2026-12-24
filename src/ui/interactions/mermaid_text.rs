//! Canvas edits and the Mermaid text they came from.

use super::*;

const FLOW: &str = "%% owner: platform team
flowchart LR
    A[Start] --> B{Ready?}   %% gate

    B -->|yes| C[Ship]
    click A \"https://example.com\"
";

fn opened(text: &str) -> (tempfile::TempDir, PathBuf, Window) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flow.mmd");
    std::fs::write(&path, text).unwrap();
    let mut w = Window::new(1200., 750.);
    // As `open` does, without the notice about importing a copy.
    let (doc, text) = Editor::load_path(&path, None).unwrap();
    w.e.replace(doc.pages, "flow", None);
    let source = mermaid::Source::new(&text.unwrap(), w.e.sheet());
    w.e.book.set_source(0, source);
    w.e.watch_stamp = file_stamp(&path);
    w.e.watch_file = Some(path.clone());
    (dir, path, w)
}

fn id_of(w: &Window, key: &str) -> Item {
    let found = w.e.sheet().nodes.iter().find(|n| n.key == key);
    found.unwrap_or_else(|| panic!("no shape {key}")).id
}

fn rename(w: &mut Window, key: &str, text: &str) {
    w.e.edit_label(id_of(w, key));
    w.e.edit.as_mut().unwrap().value = text.into();
    w.e.finish_edit();
}

#[test]
fn opened_file_is_exported_unchanged_until_it_is_edited() {
    let (_dir, path, mut w) = opened(FLOW);
    assert_eq!(w.e.page_mermaid().text, FLOW);
    assert_eq!(w.e.opened_mermaid_file(), Some(path.as_path()));

    rename(&mut w, "C", "Deploy");
    let renamed = FLOW.replace("C[Ship]", "C[Deploy]");
    assert_eq!(w.e.page_mermaid().text, renamed);
    let ship = id_of(&w, "C");
    w.e.selected = vec![ship];
    w.e.delete();
    let cut = FLOW.replace("    B -->|yes| C[Ship]\n", "");
    assert_eq!(w.e.page_mermaid().text, cut);

    w.e.history(false);
    assert_eq!(w.e.page_mermaid().text, renamed);
    w.e.history(false);
    assert_eq!(w.e.page_mermaid().text, FLOW);
    w.e.history(true);
    assert_eq!(w.e.page_mermaid().text, renamed);
}

#[test]
fn live_panel_follows_finished_canvas_edits_only() {
    let (_dir, _path, mut w) = opened(FLOW);
    w.e.open_mermaid_modal();
    assert_eq!(w.e.mermaid_text, FLOW);
    w.e.mermaid_live = true;
    w.frame(vec![]);

    // A drag in progress does not touch the text.
    w.e.begin();
    let c = id_of(&w, "C");
    let node = w.e.sheet_mut().nodes.iter_mut().find(|n| n.id == c);
    node.unwrap().text = "Deploy".into();
    w.frame(vec![]);
    assert_eq!(w.e.mermaid_text, FLOW);
    w.e.commit();
    w.frame(vec![]);
    let renamed = FLOW.replace("C[Ship]", "C[Deploy]");
    assert_eq!(w.e.mermaid_text, renamed);

    let undo_steps = w.e.undo.len();
    for _ in 0..20 {
        w.frame(vec![]);
    }
    assert_eq!(
        w.e.undo.len(),
        undo_steps,
        "the new text is not re-imported"
    );

    w.e.history(false);
    w.frame(vec![]);
    assert_eq!(w.e.mermaid_text, FLOW);
}

#[test]
fn live_panel_keeps_text_that_does_not_parse() {
    let (_dir, _path, mut w) = opened(FLOW);
    w.e.open_mermaid_modal();
    w.e.mermaid_live = true;
    w.frame(vec![]);
    w.e.mermaid_text = "flowchart LR\n".into();
    w.e.mermaid_dirty_at = Some(0.);
    w.frame(vec![]);
    assert!(w.e.mermaid_error.is_some());
    assert_eq!(w.e.sheet().nodes.len(), 3);
    rename(&mut w, "C", "Deploy");
    w.frame(vec![]);
    assert_eq!(w.e.mermaid_text, "flowchart LR\n");
}

#[test]
fn undoing_an_import_brings_the_old_text_back() {
    let (_dir, _path, mut w) = opened(FLOW);
    w.e.open_mermaid_modal();
    let ctx = w.ctx.clone();
    w.e.mermaid_text = "graph TD\n  X --> Y %% new\n".into();
    w.e.import_mermaid(&ctx);
    assert_eq!(w.e.page_mermaid().text, "graph TD\n  X --> Y %% new\n");
    w.e.history(false);
    assert_eq!(w.e.page_mermaid().text, FLOW);
    w.e.history(true);
    assert_eq!(w.e.page_mermaid().text, "graph TD\n  X --> Y %% new\n");
}

#[test]
fn every_page_keeps_its_own_text() {
    let (_dir, _path, mut w) = opened(FLOW);
    w.e.add_page();
    w.e.insert(Kind::Process, pos2(100., 100.));
    assert!(!w.e.page_mermaid().text.contains("owner"));
    w.e.duplicate_page(0);
    assert_eq!(w.e.page_mermaid().text, FLOW);
    rename(&mut w, "C", "Deploy");
    w.e.book.active = 0;
    assert_eq!(w.e.page_mermaid().text, FLOW);
    w.e.delete_page(0);
    assert!(w.e.page_mermaid().text.contains("Deploy"));
    w.e.history(false);
    assert_eq!(w.e.page_mermaid().text, FLOW);
}

/// An edge id goes with the arrow; a new arrow on the canvas would lose it.
const NAMED_EDGE: &str = "flowchart LR
    A e1@--> B & C
    A ~~~ C
    A --> A
";

#[test]
fn an_edit_the_text_cannot_take_stays_on_the_canvas() {
    let (_dir, _path, mut w) = opened(NAMED_EDGE);
    w.e.open_mermaid_modal();
    w.e.mermaid_live = true;
    w.frame(vec![]);
    let undo_steps = w.e.undo.len();
    // Only one of the two links the statement draws.
    w.e.begin();
    w.e.sheet_mut().links[0].dashed = true;
    w.e.commit();
    for _ in 0..3 {
        w.frame(vec![]);
    }
    let new = w.e.page_mermaid();
    assert_eq!(new.scope, mermaid::Scope::Kept, "{}", new.text);
    assert_eq!(w.e.mermaid_text, NAMED_EDGE);
    let told = w.e.mermaid_error.clone().unwrap();
    assert!(
        told.contains("e1@") && told.contains("left as it was"),
        "{told}"
    );
    assert!(w.e.sheet().links[0].dashed, "the canvas keeps the edit");
    assert!(w.e.finished_mermaid().is_err());
    assert_eq!(w.e.undo.len(), undo_steps + 1);

    // Copying gives no text without the edit, and says why.
    w.e.mermaid_open = false;
    let ctx = w.ctx.clone();
    w.e.selected.clear();
    w.e.copy_mermaid(&ctx);
    assert!(w.e.mermaid_open && w.e.mermaid_error.is_some());

    w.e.history(false);
    w.frame(vec![]);
    assert_eq!(w.e.mermaid_error, None);
    assert!(!w.e.sheet().links[0].dashed);
    assert_eq!(w.e.finished_mermaid().unwrap().text, NAMED_EDGE);
    // The next edit that fits is written again.
    rename(&mut w, "B", "Bee");
    w.frame(vec![]);
    assert!(w.e.mermaid_text.contains("Bee") && w.e.mermaid_error.is_none());
}

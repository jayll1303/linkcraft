//! Files in languages LinkCraft only reads, opened in the editor.
use super::*;

const D2: &str = include_str!("../../../tests/d2-files/architecture.d2");

#[test]
fn a_d2_file_opens_as_an_arranged_copy_and_follows_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Shop.D2");
    std::fs::write(&path, D2).unwrap();
    let mut w = Window::new(1310., 752.);
    w.e.open(path.clone());
    w.frame(vec![]);
    assert_eq!((w.e.name.as_str(), &w.e.file), ("Shop - copy", &None));
    assert_eq!(w.e.sheet().nodes.len(), 9);
    assert!(!w.e.dirty());
    // Everything is in view.
    for n in &w.e.sheet().nodes {
        assert!(
            w.e.last_view.contains(w.e.screen(n.rect.center())),
            "{}",
            n.key
        );
    }
    // Editing works, and undo gives the import back.
    let first = w.e.sheet().nodes[1].id;
    w.e.selected = vec![first];
    w.e.delete();
    assert_eq!(w.e.sheet().nodes.len(), 8);
    w.key(Key::Z, true);
    assert!(!w.e.dirty());

    // A tool that writes the file shows up on the canvas.
    std::fs::write(&path, format!("{D2}\nnew one")).unwrap();
    let ctx = w.ctx.clone();
    assert!(w.e.reload_from_disk(&ctx, true));
    assert_eq!(w.e.sheet().nodes.len(), 10);
    // While it is not valid, the last good version stays.
    std::fs::write(&path, "a: {").unwrap();
    assert!(!w.e.reload_from_disk(&ctx, true));
    assert_eq!(w.e.sheet().nodes.len(), 10);
}

#[test]
fn a_browser_upload_reads_d2_too() {
    let mut w = Window::new(1310., 752.);
    w.e.open_bytes("shop.d2", D2.as_bytes());
    assert_eq!(w.e.sheet().nodes.len(), 9);
    // A file that cannot be read leaves the diagram alone.
    w.e.open_bytes("other.d2", b"a: ${b}");
    assert_eq!(w.e.name, "shop - copy");
}

#[test]
fn a_plantuml_file_opens_as_an_arranged_copy() {
    let text = include_str!("../../../tests/plantuml-files/checkout.puml");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Checkout.puml");
    std::fs::write(&path, text).unwrap();
    let mut w = Window::new(1310., 752.);
    w.e.open(path);
    w.frame(vec![]);
    assert_eq!((w.e.name.as_str(), &w.e.file), ("Checkout - copy", &None));
    assert!(sequence::is_sequence(w.e.sheet()));
    // Every extension works in the browser too; a bad file changes nothing.
    for extension in ["puml", "plantuml", "pu", "iuml", "wsd"] {
        w.e.open_bytes(&format!("{extension}.{extension}"), b"class A\nclass B");
        assert_eq!(w.e.name, format!("{extension} - copy"));
        assert_eq!(w.e.sheet().nodes.len(), 2);
    }
    w.e.open_bytes("bad.puml", b"!include x");
    assert_eq!(w.e.name, "wsd - copy");
}

#[test]
fn the_message_names_what_is_not_shown() {
    let notes: Vec<String> = (1..=10).map(|i| format!("Line {i}: x.")).collect();
    let text = imported_text(&notes);
    assert!(text.contains("\nLine 8: x.\nand 2 more."), "{text}");
    assert!(!imported_text(&[]).contains("not shown"));
}
